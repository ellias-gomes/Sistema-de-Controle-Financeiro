from fastapi import APIRouter, Depends, HTTPException, Query, status
from sqlalchemy.orm import Session
from datetime import datetime, date
from typing import List, Optional, Dict, Any
from ..database import get_db
from ..models import RecurringItem, RecurringSkip, Transaction, Category
from ..schemas import (
    RecurringItemCreate,
    RecurringItemUpdate,
    RecurringItemOut,
    RecurrencesMonthOverview,
    RecurrenceConfirmRequest,
    RecurrenceSkipRequest,
    TransactionOut,
)
from ..services.recurrences import (
    compute_equivalent_amounts,
    get_recurrences_month_summary,
    detect_recurring_candidates,
)
from ..services.categorizer import clean_bank_description

router = APIRouter(prefix="/recurrences", tags=["Recurrences"])


def _enrich_item_out(item: RecurringItem) -> RecurringItemOut:
    m_eq, a_eq = compute_equivalent_amounts(item.amount, item.frequency)
    out = RecurringItemOut.model_validate(item)
    out.monthly_equivalent = m_eq
    out.annualized_amount = a_eq
    return out


@router.get("/", response_model=List[RecurringItemOut])
def list_recurrences(
    type: Optional[str] = Query(None, description="EXPENSE or INCOME"),
    active_only: bool = Query(False),
    db: Session = Depends(get_db)
):
    query = db.query(RecurringItem)
    if type:
        query = query.filter(RecurringItem.type == type.upper())
    if active_only:
        query = query.filter(RecurringItem.is_active == True)

    items = query.order_by(RecurringItem.is_active.desc(), RecurringItem.day_of_month.asc(), RecurringItem.title.asc()).all()
    return [_enrich_item_out(i) for i in items]


@router.get("/month-overview", response_model=RecurrencesMonthOverview)
def get_month_overview(
    month: Optional[str] = Query(None, description="Target month YYYY-MM"),
    db: Session = Depends(get_db)
):
    if not month:
        today = date.today()
        month = today.strftime("%Y-%m")
    summary = get_recurrences_month_summary(db, month)
    return RecurrencesMonthOverview(**summary)


@router.get("/candidates")
def get_candidates(db: Session = Depends(get_db)) -> List[Dict[str, Any]]:
    return detect_recurring_candidates(db)


@router.post("/", response_model=RecurringItemOut, status_code=status.HTTP_201_CREATED)
def create_recurrence(payload: RecurringItemCreate, db: Session = Depends(get_db)):
    if payload.category_id:
        cat = db.query(Category).filter(Category.id == payload.category_id).first()
        if not cat:
            raise HTTPException(status_code=400, detail="Categoria informada não existe.")

    item = RecurringItem(
        title=payload.title.strip(),
        description=(payload.description or payload.title).strip(),
        match_keywords=payload.match_keywords.strip() if payload.match_keywords else None,
        amount=round(float(payload.amount), 2),
        is_variable_amount=payload.is_variable_amount,
        type=payload.type.upper(),
        sub_type=(payload.sub_type or "REGULAR").upper(),
        category_id=payload.category_id,
        payment_method=payload.payment_method or "PIX",
        kind=payload.kind.upper(),
        frequency=payload.frequency.upper(),
        day_of_month=payload.day_of_month,
        day_of_week=payload.day_of_week,
        month_of_year=payload.month_of_year,
        start_date=payload.start_date,
        end_date=payload.end_date or None,
        total_installments=payload.total_installments,
        auto_create_transaction=payload.auto_create_transaction,
        is_active=payload.is_active,
        notes=payload.notes,
    )
    db.add(item)
    db.commit()
    db.refresh(item)
    return _enrich_item_out(item)


@router.put("/{rec_id}", response_model=RecurringItemOut)
def update_recurrence(rec_id: int, payload: RecurringItemUpdate, db: Session = Depends(get_db)):
    item = db.query(RecurringItem).filter(RecurringItem.id == rec_id).first()
    if not item:
        raise HTTPException(status_code=404, detail="Recorrência não encontrada.")

    data = payload.model_dump(exclude_unset=True)
    if "title" in data and data["title"]:
        data["title"] = data["title"].strip()
    if "description" in data and data["description"]:
        data["description"] = data["description"].strip()
    if "amount" in data and data["amount"] is not None:
        data["amount"] = round(float(data["amount"]), 2)
    if "type" in data and data["type"]:
        data["type"] = data["type"].upper()
    if "sub_type" in data and data["sub_type"]:
        data["sub_type"] = data["sub_type"].upper()
    if "kind" in data and data["kind"]:
        data["kind"] = data["kind"].upper()
    if "frequency" in data and data["frequency"]:
        data["frequency"] = data["frequency"].upper()

    for k, v in data.items():
        setattr(item, k, v)

    item.updated_at = datetime.utcnow()
    db.commit()
    db.refresh(item)
    return _enrich_item_out(item)


@router.delete("/{rec_id}", status_code=status.HTTP_204_NO_CONTENT)
def delete_recurrence(rec_id: int, db: Session = Depends(get_db)):
    item = db.query(RecurringItem).filter(RecurringItem.id == rec_id).first()
    if not item:
        raise HTTPException(status_code=404, detail="Recorrência não encontrada.")
    db.delete(item)
    db.commit()
    return None


@router.post("/{rec_id}/confirm", response_model=TransactionOut)
def confirm_recurrence_occurrence(
    rec_id: int,
    payload: RecurrenceConfirmRequest,
    db: Session = Depends(get_db)
):
    """
    Confirms payment or receipt of a recurring occurrence for a given period,
    generating the linked Transaction in the database.
    """
    item = db.query(RecurringItem).filter(RecurringItem.id == rec_id).first()
    if not item:
        raise HTTPException(status_code=404, detail="Recorrência não encontrada.")

    # Check if already confirmed for this period
    existing_tx = (
        db.query(Transaction)
        .filter(
            Transaction.recurring_id == rec_id,
            Transaction.recurring_period == payload.period
        )
        .first()
    )
    if existing_tx:
        raise HTTPException(status_code=400, detail="Esta ocorrência já foi confirmada neste período.")

    # Remove skip if it was previously skipped
    db.query(RecurringSkip).filter(
        RecurringSkip.recurring_id == rec_id,
        RecurringSkip.period == payload.period
    ).delete()

    tx_date = payload.date
    if not tx_date:
        today_str = date.today().strftime("%Y-%m-%d")
        if len(payload.period) == 7:
            day = item.day_of_month or 15
            tx_date = f"{payload.period}-{min(28, int(day)):02d}"
        else:
            tx_date = today_str

    final_amount = round(float(payload.actual_amount if payload.actual_amount is not None else item.amount), 2)
    desc_text = item.description or item.title

    tx = Transaction(
        description=desc_text,
        normalized_description=clean_bank_description(desc_text),
        amount=final_amount,
        date=tx_date,
        type=item.type,
        sub_type=item.sub_type or "REGULAR",
        category_id=item.category_id,
        payment_method=payload.payment_method or item.payment_method or "PIX",
        notes=payload.notes or f"Recorrência confirmada: {item.title} ({payload.period})",
        categorization_source="RECURRING",
        categorization_confidence=1.0,
        recurring_id=item.id,
        recurring_period=payload.period,
    )
    db.add(tx)
    db.commit()
    db.refresh(tx)
    return tx


@router.post("/{rec_id}/skip")
def skip_recurrence_occurrence(
    rec_id: int,
    payload: RecurrenceSkipRequest,
    db: Session = Depends(get_db)
):
    item = db.query(RecurringItem).filter(RecurringItem.id == rec_id).first()
    if not item:
        raise HTTPException(status_code=404, detail="Recorrência não encontrada.")

    existing = (
        db.query(RecurringSkip)
        .filter(
            RecurringSkip.recurring_id == rec_id,
            RecurringSkip.period == payload.period
        )
        .first()
    )
    if existing:
        existing.reason = payload.reason
    else:
        skip = RecurringSkip(
            recurring_id=rec_id,
            period=payload.period,
            reason=payload.reason or "Pulado pelo usuário"
        )
        db.add(skip)

    db.commit()
    return {"status": "skipped", "recurring_id": rec_id, "period": payload.period}


@router.delete("/{rec_id}/skip/{period}", status_code=status.HTTP_204_NO_CONTENT)
def unskip_recurrence_occurrence(
    rec_id: int,
    period: str,
    db: Session = Depends(get_db)
):
    db.query(RecurringSkip).filter(
        RecurringSkip.recurring_id == rec_id,
        RecurringSkip.period == period
    ).delete()
    db.commit()
    return None

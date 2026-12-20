from datetime import datetime, date
from flask import Blueprint, jsonify, request
from sqlalchemy.orm import Session
from ..database import db_session
from ..models import RecurringItem, RecurringSkip, Transaction, Category
from ..schemas import (
    RecurringItemCreate,
    RecurringItemUpdate,
    RecurringItemOut,
    RecurrenceConfirmRequest,
    RecurrenceSkipRequest,
    serialize_orm,
)
from ..services.recurrences import (
    compute_equivalent_amounts,
    get_recurrences_month_summary,
    detect_recurring_candidates,
    reconcile_unlinked_transactions_for_item,
    sync_recurring_amount_from_tx,
)
from ..services.categorizer import clean_bank_description

bp = Blueprint("recurrences", __name__, url_prefix="/api/recurrences")


def _enrich_item_out(item: RecurringItem) -> RecurringItemOut:
    m_eq, a_eq = compute_equivalent_amounts(item.amount, item.frequency)
    out = RecurringItemOut.model_validate(item)
    out.monthly_equivalent = m_eq
    out.annualized_amount = a_eq
    return out


# Reusable service-level functions (also imported by backend/tests/test_finflow_v2.py)
def create_recurrence(payload: RecurringItemCreate, db: Session) -> RecurringItemOut:
    if payload.category_id:
        cat = db.query(Category).filter(Category.id == payload.category_id).first()
        if not cat:
            raise ValueError("Categoria informada não existe.")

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
    db.flush()
    reconcile_unlinked_transactions_for_item(
        db,
        item,
        source_transaction_id=getattr(payload, "source_transaction_id", None),
    )
    db.commit()
    db.refresh(item)
    return _enrich_item_out(item)


def confirm_recurrence_occurrence(
    rec_id: int,
    payload: RecurrenceConfirmRequest,
    db: Session,
) -> Transaction:
    item = db.query(RecurringItem).filter(RecurringItem.id == rec_id).first()
    if not item:
        raise LookupError("Recorrência não encontrada.")

    existing_tx = (
        db.query(Transaction)
        .filter(
            Transaction.recurring_id == rec_id,
            Transaction.recurring_period == payload.period,
        )
        .first()
    )
    if existing_tx:
        raise ValueError("Esta ocorrência já foi confirmada neste período.")

    db.query(RecurringSkip).filter(
        RecurringSkip.recurring_id == rec_id,
        RecurringSkip.period == payload.period,
    ).delete()

    tx_date = payload.date
    if not tx_date:
        today_str = date.today().strftime("%Y-%m-%d")
        if len(payload.period) == 7:
            day = item.day_of_month or 15
            tx_date = f"{payload.period}-{min(28, int(day)):02d}"
        else:
            tx_date = today_str

    final_amount = round(
        float(payload.actual_amount if payload.actual_amount is not None else item.amount),
        2,
    )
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
    db.flush()
    if payload.actual_amount is not None:
        sync_recurring_amount_from_tx(
            db, item.id, tx_date, final_amount, exclude_tx_id=tx.id
        )
    db.commit()
    db.refresh(tx)
    return tx


def skip_recurrence_occurrence(
    rec_id: int,
    payload: RecurrenceSkipRequest,
    db: Session,
):
    item = db.query(RecurringItem).filter(RecurringItem.id == rec_id).first()
    if not item:
        raise LookupError("Recorrência não encontrada.")

    existing = (
        db.query(RecurringSkip)
        .filter(
            RecurringSkip.recurring_id == rec_id,
            RecurringSkip.period == payload.period,
        )
        .first()
    )
    if existing:
        existing.reason = payload.reason
    else:
        skip = RecurringSkip(
            recurring_id=rec_id,
            period=payload.period,
            reason=payload.reason or "Pulado pelo usuário",
        )
        db.add(skip)

    db.commit()
    return {"status": "skipped", "recurring_id": rec_id, "period": payload.period}


# Flask Routes
@bp.get("/")
def list_recurrences_route():
    rec_type = request.args.get("type") or None
    active_only = str(request.args.get("active_only", "")).lower() in ("true", "1", "yes")

    with db_session() as db:
        query = db.query(RecurringItem)
        if rec_type:
            query = query.filter(RecurringItem.type == rec_type.upper())
        if active_only:
            query = query.filter(RecurringItem.is_active == True)

        items = query.order_by(
            RecurringItem.is_active.desc(),
            RecurringItem.day_of_month.asc(),
            RecurringItem.title.asc(),
        ).all()
        return jsonify(serialize_orm([_enrich_item_out(i) for i in items]))


@bp.get("/month-overview")
def get_month_overview_route():
    month = request.args.get("month") or None
    if not month:
        month = date.today().strftime("%Y-%m")
    with db_session() as db:
        summary = get_recurrences_month_summary(db, month)
        return jsonify(serialize_orm(summary))


@bp.get("/candidates")
def get_candidates_route():
    with db_session() as db:
        return jsonify(detect_recurring_candidates(db))


@bp.post("/")
def create_recurrence_route():
    try:
        payload = RecurringItemCreate.from_dict(request.get_json(silent=True))
    except ValueError as e:
        return jsonify({"detail": str(e)}), 400

    with db_session() as db:
        try:
            res = create_recurrence(payload, db)
            return jsonify(serialize_orm(res)), 201
        except ValueError as e:
            return jsonify({"detail": str(e)}), 400


@bp.put("/<int:rec_id>")
def update_recurrence_route(rec_id: int):
    try:
        payload = RecurringItemUpdate.from_dict(request.get_json(silent=True))
    except ValueError as e:
        return jsonify({"detail": str(e)}), 400

    with db_session() as db:
        item = db.query(RecurringItem).filter(RecurringItem.id == rec_id).first()
        if not item:
            return jsonify({"detail": "Recorrência não encontrada."}), 404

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
        db.flush()
        reconcile_unlinked_transactions_for_item(db, item, source_transaction_id=None)
        db.commit()
        db.refresh(item)
        return jsonify(serialize_orm(_enrich_item_out(item)))


@bp.delete("/<int:rec_id>")
def delete_recurrence_route(rec_id: int):
    with db_session() as db:
        item = db.query(RecurringItem).filter(RecurringItem.id == rec_id).first()
        if not item:
            return jsonify({"detail": "Recorrência não encontrada."}), 404
        db.delete(item)
        db.commit()
        return "", 204


@bp.post("/<int:rec_id>/confirm")
def confirm_recurrence_occurrence_route(rec_id: int):
    try:
        payload = RecurrenceConfirmRequest.from_dict(request.get_json(silent=True))
    except ValueError as e:
        return jsonify({"detail": str(e)}), 400

    with db_session() as db:
        try:
            tx = confirm_recurrence_occurrence(rec_id, payload, db)
            return jsonify(serialize_orm(tx))
        except LookupError as e:
            return jsonify({"detail": str(e)}), 404
        except ValueError as e:
            return jsonify({"detail": str(e)}), 400


@bp.post("/<int:rec_id>/skip")
def skip_recurrence_occurrence_route(rec_id: int):
    try:
        payload = RecurrenceSkipRequest.from_dict(request.get_json(silent=True))
    except ValueError as e:
        return jsonify({"detail": str(e)}), 400

    with db_session() as db:
        try:
            res = skip_recurrence_occurrence(rec_id, payload, db)
            return jsonify(res)
        except LookupError as e:
            return jsonify({"detail": str(e)}), 404


@bp.delete("/<int:rec_id>/skip/<period>")
def unskip_recurrence_occurrence_route(rec_id: int, period: str):
    with db_session() as db:
        db.query(RecurringSkip).filter(
            RecurringSkip.recurring_id == rec_id,
            RecurringSkip.period == period,
        ).delete()
        db.commit()
        return "", 204

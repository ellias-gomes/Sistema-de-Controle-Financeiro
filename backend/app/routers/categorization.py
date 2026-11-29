from fastapi import APIRouter, Depends, HTTPException, status
from sqlalchemy.orm import Session
from typing import List, Dict, Any
from ..database import get_db
from ..models import CategorizationRule, Category, Transaction
from ..schemas import (
    CategorizationRuleCreate,
    CategorizationRuleUpdate,
    CategorizationRuleOut,
    CategorizationSuggestionRequest,
    CategorizationSuggestionOut,
    SimilarTransactionsRequest,
    BulkCategorizeRequest,
)
from ..services.categorizer import (
    CategorizationEngine,
    clean_bank_description,
    normalize_text,
    match_rule,
    find_similar_existing_transactions,
    learn_or_update_rule,
)

router = APIRouter(prefix="/categorization", tags=["Categorization & Similarity"])


@router.get("/rules", response_model=List[CategorizationRuleOut])
def list_rules(db: Session = Depends(get_db)):
    return (
        db.query(CategorizationRule)
        .order_by(CategorizationRule.priority.desc(), CategorizationRule.hits_count.desc(), CategorizationRule.id.desc())
        .all()
    )


@router.post("/rules", response_model=CategorizationRuleOut, status_code=status.HTTP_201_CREATED)
def create_rule(payload: CategorizationRuleCreate, db: Session = Depends(get_db)):
    cat = db.query(Category).filter(Category.id == payload.category_id).first()
    if not cat:
        raise HTTPException(status_code=404, detail="Categoria informada não encontrada.")

    norm_pattern = normalize_text(payload.pattern)
    if not norm_pattern:
        raise HTTPException(status_code=400, detail="O padrão da regra não pode ser vazio.")

    tx_type = payload.transaction_type.upper()
    existing = (
        db.query(CategorizationRule)
        .filter(
            CategorizationRule.pattern == norm_pattern,
            CategorizationRule.transaction_type == tx_type,
        )
        .first()
    )

    if existing:
        existing.category_id = payload.category_id
        existing.match_type = payload.match_type.upper()
        existing.raw_example = payload.raw_example or existing.raw_example
        existing.min_amount = payload.min_amount
        existing.max_amount = payload.max_amount
        existing.priority = payload.priority
        existing.is_active = payload.is_active
        rule = existing
    else:
        rule = CategorizationRule(
            pattern=norm_pattern,
            raw_example=payload.raw_example or payload.pattern,
            match_type=payload.match_type.upper(),
            transaction_type=tx_type,
            category_id=payload.category_id,
            min_amount=payload.min_amount,
            max_amount=payload.max_amount,
            priority=payload.priority,
            is_active=payload.is_active,
            hits_count=0,
        )
        db.add(rule)

    db.flush()

    if payload.apply_to_existing:
        txs = db.query(Transaction).filter(Transaction.type == tx_type).all()
        applied = 0
        for tx in txs:
            raw_norm = normalize_text(tx.description)
            clean_d = tx.normalized_description or clean_bank_description(tx.description)
            if match_rule(rule, raw_norm, clean_d, tx.amount):
                tx.category_id = rule.category_id
                tx.categorization_source = "RULE"
                tx.categorization_confidence = 1.0
                applied += 1
        rule.hits_count = (rule.hits_count or 0) + applied

    db.commit()
    db.refresh(rule)
    return rule


@router.put("/rules/{rule_id}", response_model=CategorizationRuleOut)
def update_rule(rule_id: int, payload: CategorizationRuleUpdate, db: Session = Depends(get_db)):
    rule = db.query(CategorizationRule).filter(CategorizationRule.id == rule_id).first()
    if not rule:
        raise HTTPException(status_code=404, detail="Regra não encontrada.")

    data = payload.model_dump(exclude_unset=True)
    if "pattern" in data and data["pattern"]:
        data["pattern"] = normalize_text(data["pattern"])
    if "match_type" in data and data["match_type"]:
        data["match_type"] = data["match_type"].upper()
    if "transaction_type" in data and data["transaction_type"]:
        data["transaction_type"] = data["transaction_type"].upper()

    for k, v in data.items():
        setattr(rule, k, v)

    db.commit()
    db.refresh(rule)
    return rule


@router.delete("/rules/{rule_id}", status_code=status.HTTP_204_NO_CONTENT)
def delete_rule(rule_id: int, db: Session = Depends(get_db)):
    rule = db.query(CategorizationRule).filter(CategorizationRule.id == rule_id).first()
    if not rule:
        raise HTTPException(status_code=404, detail="Regra não encontrada.")
    db.delete(rule)
    db.commit()
    return None


@router.post("/suggest", response_model=CategorizationSuggestionOut)
def suggest_for_description(payload: CategorizationSuggestionRequest, db: Session = Depends(get_db)):
    engine = CategorizationEngine(db)
    pred = engine.predict(payload.description, payload.type, payload.amount)
    return CategorizationSuggestionOut(**pred)


@router.post("/similar-existing")
def find_similar_existing(payload: SimilarTransactionsRequest, db: Session = Depends(get_db)) -> Dict[str, Any]:
    matches = find_similar_existing_transactions(
        db=db,
        description=payload.description,
        tx_type=payload.type,
        exclude_tx_id=payload.exclude_tx_id,
        only_uncategorized=payload.only_uncategorized,
        threshold=payload.threshold,
    )
    items = []
    for m in matches:
        tx = m["transaction"]
        items.append({
            "id": tx.id,
            "description": tx.description,
            "date": tx.date,
            "amount": tx.amount,
            "type": tx.type,
            "category_id": tx.category_id,
            "category_name": tx.category.name if tx.category else "Sem categoria",
            "similarity": m["similarity"],
        })

    return {
        "count": len(items),
        "cleaned_pattern": clean_bank_description(payload.description),
        "items": items,
    }


@router.post("/apply-bulk")
def apply_bulk_categorization(payload: BulkCategorizeRequest, db: Session = Depends(get_db)):
    cat = db.query(Category).filter(Category.id == payload.category_id).first()
    if not cat:
        raise HTTPException(status_code=404, detail="Categoria informada não existe.")

    updated_count = 0
    if payload.transaction_ids:
        txs = db.query(Transaction).filter(Transaction.id.in_(payload.transaction_ids)).all()
        for tx in txs:
            tx.category_id = payload.category_id
            tx.categorization_source = "BULK"
            tx.categorization_confidence = 1.0
            updated_count += 1

    rule_created = None
    if payload.save_rule and (payload.rule_pattern or payload.description_for_rule):
        rule_created = learn_or_update_rule(
            db=db,
            description=payload.description_for_rule or payload.rule_pattern or "",
            tx_type=payload.transaction_type or cat.type,
            category_id=payload.category_id,
            custom_pattern=payload.rule_pattern,
        )

    db.commit()
    return {
        "status": "success",
        "updated_count": updated_count,
        "rule_id": rule_created.id if rule_created else None,
        "message": f"{updated_count} lançamento(s) atualizado(s) com a categoria '{cat.name}'."
    }


@router.post("/reprocess-uncategorized")
def reprocess_uncategorized_transactions(db: Session = Depends(get_db)):
    """
    Runs the CategorizationEngine over all uncategorized transactions in the database
    and assigns categories where confidence >= 0.68.
    """
    uncategorized = db.query(Transaction).filter(Transaction.category_id.is_(None)).all()
    total_before = len(uncategorized)
    if total_before == 0:
        return {
            "total_uncategorized_before": 0,
            "categorized_count": 0,
            "remaining_uncategorized": 0,
            "message": "Não há transações sem categoria no momento."
        }

    engine = CategorizationEngine(db)
    categorized_count = 0

    for tx in uncategorized:
        pred = engine.predict(tx.description, tx.type, tx.amount)
        if pred["category_id"] and pred["confidence"] >= 0.68:
            tx.category_id = pred["category_id"]
            tx.normalized_description = pred["normalized_description"]
            tx.categorization_source = pred["source"]
            tx.categorization_confidence = pred["confidence"]
            categorized_count += 1

    db.commit()
    remaining = total_before - categorized_count
    return {
        "total_uncategorized_before": total_before,
        "categorized_count": categorized_count,
        "remaining_uncategorized": remaining,
        "message": f"{categorized_count} de {total_before} transações foram categorizadas automaticamente!"
    }

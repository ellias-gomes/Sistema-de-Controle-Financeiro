from fastapi import APIRouter, Depends, HTTPException, UploadFile, File
from sqlalchemy.orm import Session
from typing import List, Optional
from pydantic import BaseModel
from ..database import get_db
from ..models import Transaction, Category
from ..services.statement_parser import process_statement_file
from ..services.categorizer import clean_bank_description, learn_or_update_rule

router = APIRouter(prefix="/import", tags=["import"])


class TransactionImportItem(BaseModel):
    date: str
    description: str
    amount: float
    type: str  # 'INCOME' | 'EXPENSE'
    sub_type: str = "REGULAR"
    category_id: Optional[int] = None
    payment_method: str = "PIX"
    notes: Optional[str] = None
    external_id: Optional[str] = None
    categorization_source: Optional[str] = "IMPORT"
    categorization_confidence: Optional[float] = None
    recurring_id: Optional[int] = None
    recurring_period: Optional[str] = None
    learn_rule: bool = False


class ImportConfirmRequest(BaseModel):
    transactions: List[TransactionImportItem]
    learn_rules_from_manual: bool = True


@router.post("/parse")
async def parse_statement(
    file: UploadFile = File(...),
    db: Session = Depends(get_db)
):
    """
    Receives an .ofx or .csv bank statement file, parses all transactions,
    suggests categories via multi-tier similarity & rule matching, reconciles recurrences,
    and flags duplicates.
    """
    filename = file.filename or "statement.csv"
    file_bytes = await file.read()

    if not file_bytes:
        raise HTTPException(status_code=400, detail="O arquivo enviado está vazio.")

    try:
        transactions = process_statement_file(file_bytes, filename, db)
        return {
            "filename": filename,
            "total_found": len(transactions),
            "transactions": transactions
        }
    except ValueError as e:
        raise HTTPException(status_code=400, detail=str(e))
    except Exception as e:
        raise HTTPException(status_code=500, detail=f"Erro ao processar extrato: {str(e)}")


@router.post("/confirm")
def confirm_import(
    payload: ImportConfirmRequest,
    db: Session = Depends(get_db)
):
    """
    Saves confirmed transactions into the database in batch and optionally learns
    categorization rules from user-assigned categories.
    """
    if not payload.transactions:
        raise HTTPException(status_code=400, detail="Nenhuma transação selecionada para importação.")

    created_count = 0
    learned_rules_count = 0
    reconciled_count = 0

    try:
        for item in payload.transactions:
            clean_desc = clean_bank_description(item.description)
            tx = Transaction(
                date=item.date,
                description=item.description.strip(),
                normalized_description=clean_desc,
                external_id=item.external_id,
                amount=round(float(item.amount), 2),
                type=item.type.upper(),
                sub_type=(item.sub_type or "REGULAR").upper(),
                category_id=item.category_id,
                payment_method=item.payment_method or "PIX",
                notes=item.notes or "Importado via Extrato Bancário",
                categorization_source=item.categorization_source or "IMPORT",
                categorization_confidence=item.categorization_confidence,
                recurring_id=item.recurring_id,
                recurring_period=item.recurring_period,
            )
            db.add(tx)
            created_count += 1
            if item.recurring_id:
                reconciled_count += 1

            # If user explicitly changed/assigned category or requested rule learning
            if item.category_id and (
                item.learn_rule
                or (payload.learn_rules_from_manual and item.categorization_source in ("MANUAL", "BULK"))
            ):
                rule = learn_or_update_rule(
                    db=db,
                    description=item.description,
                    tx_type=item.type.upper(),
                    category_id=item.category_id,
                )
                if rule:
                    learned_rules_count += 1

        db.commit()
        return {
            "status": "success",
            "imported_count": created_count,
            "reconciled_count": reconciled_count,
            "learned_rules_count": learned_rules_count,
            "message": f"{created_count} transações importadas com sucesso!"
        }
    except Exception as e:
        db.rollback()
        raise HTTPException(status_code=500, detail=f"Erro ao salvar transações: {str(e)}")

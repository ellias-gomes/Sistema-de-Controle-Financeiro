from flask import Blueprint, jsonify, request
from ..database import db_session
from ..models import Transaction
from ..services.statement_parser import process_statement_file
from ..services.categorizer import clean_bank_description, learn_or_update_rule
from ..services.recurrences import (
    find_matching_unpaid_occurrence,
    remove_auto_generated_placeholder_for_period,
    sync_recurring_amount_from_tx,
)

bp = Blueprint("import_statements", __name__, url_prefix="/api/import")


@bp.post("/parse")
def parse_statement():
    """
    Receives an .ofx or .csv bank statement file, parses all transactions,
    suggests categories via multi-tier similarity & rule matching, reconciles recurrences,
    and flags duplicates.
    """
    file_storage = request.files.get("file")
    if not file_storage:
        return jsonify({"detail": "Nenhum arquivo enviado."}), 400

    filename = file_storage.filename or "statement.csv"
    file_bytes = file_storage.read()

    if not file_bytes:
        return jsonify({"detail": "O arquivo enviado está vazio."}), 400

    with db_session() as db:
        try:
            parsed = process_statement_file(file_bytes, filename, db, return_metadata=True)
            transactions = parsed["transactions"]
            return jsonify(
                {
                    "filename": filename,
                    "total_found": len(transactions),
                    "is_credit_card_invoice": parsed["is_credit_card_invoice"],
                    "invoice_metadata": parsed["invoice_metadata"],
                    "transactions": transactions,
                }
            )
        except ValueError as e:
            return jsonify({"detail": str(e)}), 400
        except Exception as e:
            return jsonify({"detail": f"Erro ao processar extrato: {str(e)}"}), 500


@bp.post("/confirm")
def confirm_import():
    """
    Saves confirmed transactions into the database in batch, optionally learns
    categorization rules from user-assigned categories, and optionally deducts
    imported expenses from a target credit card invoice transaction.
    """
    payload = request.get_json(silent=True) or {}
    items = payload.get("transactions") or []
    learn_rules_from_manual = bool(payload.get("learn_rules_from_manual", True))
    deduct_raw = payload.get("deduct_from_invoice_id")
    deduct_from_invoice_id = int(deduct_raw) if deduct_raw not in (None, "") else None

    if not items:
        return jsonify({"detail": "Nenhuma transação selecionada para importação."}), 400

    created_count = 0
    learned_rules_count = 0
    reconciled_count = 0
    total_expense_imported = 0.0

    with db_session() as db:
        try:
            invoice_tx = None
            if deduct_from_invoice_id is not None:
                invoice_tx = (
                    db.query(Transaction)
                    .filter(Transaction.id == deduct_from_invoice_id, Transaction.type == "EXPENSE")
                    .first()
                )
                if not invoice_tx:
                    return jsonify({"detail": "Fatura selecionada para abatimento não encontrada."}), 400

            for item in items:
                description = str(item.get("description") or "").strip()
                tx_type = str(item.get("type") or "EXPENSE").upper()
                sub_type = str(item.get("sub_type") or "REGULAR").upper()
                category_id = item.get("category_id")
                category_id = int(category_id) if category_id not in (None, "") else None
                recurring_id = item.get("recurring_id")
                recurring_id = int(recurring_id) if recurring_id not in (None, "") else None
                recurring_period = item.get("recurring_period") or None
                cat_source = item.get("categorization_source") or "IMPORT"
                amount = round(float(item.get("amount") or 0), 2)
                date_str = str(item.get("date") or "")

                if recurring_id is None and date_str:
                    matched_rec = find_matching_unpaid_occurrence(
                        db,
                        tx_date=date_str,
                        tx_desc=description,
                        tx_amount=amount,
                        tx_type=tx_type,
                    )
                    if matched_rec:
                        recurring_id, recurring_period = matched_rec

                if recurring_id is not None and recurring_period:
                    remove_auto_generated_placeholder_for_period(db, recurring_id, recurring_period)

                clean_desc = clean_bank_description(description)
                tx = Transaction(
                    date=date_str,
                    description=description,
                    normalized_description=clean_desc,
                    external_id=item.get("external_id"),
                    amount=amount,
                    type=tx_type,
                    sub_type=sub_type,
                    category_id=category_id,
                    payment_method=item.get("payment_method") or "PIX",
                    notes=item.get("notes") or "Importado via Extrato Bancário",
                    categorization_source=cat_source,
                    categorization_confidence=item.get("categorization_confidence"),
                    recurring_id=recurring_id,
                    recurring_period=recurring_period,
                )
                db.add(tx)
                db.flush()
                if recurring_id is not None:
                    sync_recurring_amount_from_tx(
                        db, recurring_id, date_str, amount, exclude_tx_id=tx.id
                    )
                created_count += 1
                if tx_type == "EXPENSE" and amount > 0:
                    total_expense_imported = round(total_expense_imported + amount, 2)
                if recurring_id:
                    reconciled_count += 1

                if category_id and (
                    bool(item.get("learn_rule", False))
                    or (learn_rules_from_manual and cat_source in ("MANUAL", "BULK"))
                ):
                    rule = learn_or_update_rule(
                        db=db,
                        description=description,
                        tx_type=tx_type,
                        category_id=category_id,
                    )
                    if rule:
                        learned_rules_count += 1

            deducted_amount = 0.0
            invoice_remaining = None
            invoice_removed = False
            if invoice_tx is not None and total_expense_imported > 0:
                deducted_amount = total_expense_imported
                remaining = round(float(invoice_tx.amount) - total_expense_imported, 2)
                if remaining <= 0.009:
                    db.delete(invoice_tx)
                    invoice_remaining = 0.0
                    invoice_removed = True
                else:
                    invoice_tx.amount = remaining
                    invoice_remaining = remaining

            db.commit()

            if deducted_amount > 0:
                if invoice_removed:
                    message = f"{created_count} transações importadas e fatura totalmente abatida (R$ {deducted_amount:.2f})!"
                else:
                    message = f"{created_count} transações importadas com abatimento de R$ {deducted_amount:.2f} na fatura!"
            else:
                message = f"{created_count} transações importadas com sucesso!"

            return jsonify(
                {
                    "status": "success",
                    "imported_count": created_count,
                    "reconciled_count": reconciled_count,
                    "learned_rules_count": learned_rules_count,
                    "deducted_amount": deducted_amount,
                    "invoice_remaining": invoice_remaining,
                    "invoice_removed": invoice_removed,
                    "message": message,
                }
            )
        except Exception as e:
            db.rollback()
            return jsonify({"detail": f"Erro ao salvar transações: {str(e)}"}), 500

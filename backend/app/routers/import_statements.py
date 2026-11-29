from flask import Blueprint, jsonify, request
from ..database import db_session
from ..models import Transaction
from ..services.statement_parser import process_statement_file
from ..services.categorizer import clean_bank_description, learn_or_update_rule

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
            transactions = process_statement_file(file_bytes, filename, db)
            return jsonify(
                {
                    "filename": filename,
                    "total_found": len(transactions),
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
    Saves confirmed transactions into the database in batch and optionally learns
    categorization rules from user-assigned categories.
    """
    payload = request.get_json(silent=True) or {}
    items = payload.get("transactions") or []
    learn_rules_from_manual = bool(payload.get("learn_rules_from_manual", True))

    if not items:
        return jsonify({"detail": "Nenhuma transação selecionada para importação."}), 400

    created_count = 0
    learned_rules_count = 0
    reconciled_count = 0

    with db_session() as db:
        try:
            for item in items:
                description = str(item.get("description") or "").strip()
                tx_type = str(item.get("type") or "EXPENSE").upper()
                sub_type = str(item.get("sub_type") or "REGULAR").upper()
                category_id = item.get("category_id")
                category_id = int(category_id) if category_id not in (None, "") else None
                recurring_id = item.get("recurring_id")
                recurring_id = int(recurring_id) if recurring_id not in (None, "") else None
                cat_source = item.get("categorization_source") or "IMPORT"

                clean_desc = clean_bank_description(description)
                tx = Transaction(
                    date=str(item.get("date") or ""),
                    description=description,
                    normalized_description=clean_desc,
                    external_id=item.get("external_id"),
                    amount=round(float(item.get("amount") or 0), 2),
                    type=tx_type,
                    sub_type=sub_type,
                    category_id=category_id,
                    payment_method=item.get("payment_method") or "PIX",
                    notes=item.get("notes") or "Importado via Extrato Bancário",
                    categorization_source=cat_source,
                    categorization_confidence=item.get("categorization_confidence"),
                    recurring_id=recurring_id,
                    recurring_period=item.get("recurring_period"),
                )
                db.add(tx)
                created_count += 1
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

            db.commit()
            return jsonify(
                {
                    "status": "success",
                    "imported_count": created_count,
                    "reconciled_count": reconciled_count,
                    "learned_rules_count": learned_rules_count,
                    "message": f"{created_count} transações importadas com sucesso!",
                }
            )
        except Exception as e:
            db.rollback()
            return jsonify({"detail": f"Erro ao salvar transações: {str(e)}"}), 500

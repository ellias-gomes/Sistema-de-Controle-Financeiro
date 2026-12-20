from flask import Blueprint, jsonify, request
from .. import schemas, crud
from ..database import db_session
from ..schemas import serialize_orm
from ..services.recurrences import cleanup_auto_generated_duplicates

bp = Blueprint("transactions", __name__, url_prefix="/api/transactions")


def _parse_bool(val):
    if val is None:
        return None
    if isinstance(val, bool):
        return val
    s = str(val).strip().lower()
    if s in ("true", "1", "yes"):
        return True
    if s in ("false", "0", "no"):
        return False
    return None


@bp.get("/")
def list_transactions():
    month = request.args.get("month") or None
    start_date = request.args.get("start_date") or None
    end_date = request.args.get("end_date") or None
    tx_type = request.args.get("type") or None
    sub_type = request.args.get("sub_type") or None
    cat_id_raw = request.args.get("category_id")
    category_id = int(cat_id_raw) if cat_id_raw and cat_id_raw.isdigit() else None
    uncategorized = _parse_bool(request.args.get("uncategorized"))
    search = request.args.get("search") or None

    try:
        limit = max(1, min(1000, int(request.args.get("limit", 200))))
    except ValueError:
        limit = 200
    try:
        offset = max(0, int(request.args.get("offset", 0)))
    except ValueError:
        offset = 0

    with db_session() as db:
        cleanup_auto_generated_duplicates(db, target_month=month)
        items = crud.get_transactions(
            db=db,
            month=month,
            start_date=start_date,
            end_date=end_date,
            type=tx_type,
            sub_type=sub_type,
            category_id=category_id,
            uncategorized=uncategorized,
            search=search,
            limit=limit,
            offset=offset,
        )
        return jsonify(serialize_orm(items))


@bp.get("/invoice-candidates")
def list_invoice_candidates():
    month = request.args.get("month") or None
    with db_session() as db:
        items = crud.get_invoice_candidates(db, month=month)
        return jsonify(serialize_orm(items))


@bp.delete("/clear/all")
def clear_all_transactions():
    """Deletes all transactions to allow starting with a clean/empty database."""
    with db_session() as db:
        count = crud.clear_all_transactions(db)
        return jsonify({"message": f"{count} transações removidas com sucesso", "count": count})


@bp.post("/bulk-delete")
def bulk_delete_transactions():
    data = request.get_json(silent=True) or {}
    ids = [int(x) for x in (data.get("transaction_ids") or [])]
    with db_session() as db:
        count = crud.delete_transactions_bulk(db, ids)
        return jsonify({"message": f"{count} transações removidas com sucesso", "count": count})


@bp.get("/<int:tx_id>")
def read_transaction(tx_id: int):
    with db_session() as db:
        tx = crud.get_transaction(db, tx_id)
        if not tx:
            return jsonify({"detail": "Transação não encontrada"}), 404
        return jsonify(serialize_orm(tx))


@bp.post("/")
def create_transaction():
    try:
        payload = schemas.TransactionCreate.from_dict(request.get_json(silent=True))
    except ValueError as e:
        return jsonify({"detail": str(e)}), 400

    with db_session() as db:
        if payload.category_id:
            cat = crud.get_category(db, payload.category_id)
            if not cat:
                return jsonify({"detail": "Categoria informada não existe"}), 400
        try:
            tx = crud.create_transaction(db, payload)
        except ValueError as e:
            return jsonify({"detail": str(e)}), 400
        return jsonify(serialize_orm(tx)), 201


@bp.put("/<int:tx_id>")
def update_transaction(tx_id: int):
    try:
        payload = schemas.TransactionUpdate.from_dict(request.get_json(silent=True))
    except ValueError as e:
        return jsonify({"detail": str(e)}), 400

    with db_session() as db:
        if payload.category_id:
            cat = crud.get_category(db, payload.category_id)
            if not cat:
                return jsonify({"detail": "Categoria informada não existe"}), 400
        updated = crud.update_transaction(db, tx_id, payload)
        if not updated:
            return jsonify({"detail": "Transação não encontrada"}), 404
        return jsonify(serialize_orm(updated))


@bp.delete("/<int:tx_id>")
def delete_transaction(tx_id: int):
    with db_session() as db:
        success = crud.delete_transaction(db, tx_id)
        if not success:
            return jsonify({"detail": "Transação não encontrada"}), 404
        return "", 204

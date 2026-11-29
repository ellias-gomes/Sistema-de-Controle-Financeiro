from flask import Blueprint, jsonify, request
from .. import schemas, crud
from ..database import db_session
from ..schemas import serialize_orm

bp = Blueprint("categories", __name__, url_prefix="/api/categories")


@bp.get("/")
def list_categories():
    cat_type = request.args.get("type") or None
    with db_session() as db:
        items = crud.get_categories(db, type=cat_type)
        return jsonify(serialize_orm(items))


@bp.get("/<int:category_id>")
def read_category(category_id: int):
    with db_session() as db:
        cat = crud.get_category(db, category_id)
        if not cat:
            return jsonify({"detail": "Categoria não encontrada"}), 404
        return jsonify(serialize_orm(cat))


@bp.post("/")
def create_category():
    try:
        payload = schemas.CategoryCreate.from_dict(request.get_json(silent=True))
    except ValueError as e:
        return jsonify({"detail": str(e)}), 400

    with db_session() as db:
        existing = crud.get_category_by_name(db, payload.name)
        if existing:
            return jsonify({"detail": "Já existe uma categoria com este nome"}), 400
        created = crud.create_category(db, payload)
        return jsonify(serialize_orm(created)), 201


@bp.put("/<int:category_id>")
def update_category(category_id: int):
    try:
        payload = schemas.CategoryUpdate.from_dict(request.get_json(silent=True))
    except ValueError as e:
        return jsonify({"detail": str(e)}), 400

    with db_session() as db:
        updated = crud.update_category(db, category_id, payload)
        if not updated:
            return jsonify({"detail": "Categoria não encontrada"}), 404
        return jsonify(serialize_orm(updated))


@bp.delete("/<int:category_id>")
def delete_category(category_id: int):
    with db_session() as db:
        success = crud.delete_category(db, category_id)
        if not success:
            return jsonify({"detail": "Categoria não encontrada"}), 404
        return "", 204

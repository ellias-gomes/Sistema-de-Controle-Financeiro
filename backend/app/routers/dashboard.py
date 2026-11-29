from flask import Blueprint, jsonify, request
from .. import crud
from ..database import db_session
from ..schemas import serialize_orm

bp = Blueprint("dashboard", __name__, url_prefix="/api/dashboard")


@bp.get("/overview")
def get_overview():
    month = request.args.get("month") or None
    with db_session() as db:
        overview = crud.get_dashboard_overview(db, target_month=month)
        return jsonify(serialize_orm(overview))

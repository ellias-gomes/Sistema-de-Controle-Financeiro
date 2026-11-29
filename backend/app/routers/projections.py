from flask import Blueprint, jsonify, request
from .. import schemas, crud
from ..database import db_session
from ..schemas import serialize_orm

bp = Blueprint("projections", __name__, url_prefix="/api/projections")


def _parse_bool(val, default=False):
    if val is None:
        return default
    if isinstance(val, bool):
        return val
    return str(val).strip().lower() in ("true", "1", "yes")


@bp.post("/inflation")
def project_inflation_post():
    try:
        req = schemas.InflationProjectionRequest.from_dict(request.get_json(silent=True) or {})
    except ValueError as e:
        return jsonify({"detail": str(e)}), 400

    with db_session() as db:
        res = crud.calculate_inflation_projection(db, req)
        return jsonify(serialize_orm(res))


@bp.get("/inflation")
def project_inflation_get():
    try:
        req = schemas.InflationProjectionRequest(
            annual_rate=float(request.args.get("annual_rate", 4.5)),
            months_ahead=int(request.args.get("months_ahead", 12)),
            lookback_months=int(request.args.get("lookback_months", 3)),
            include_discretionary=_parse_bool(request.args.get("include_discretionary"), True),
            baseline_mode=request.args.get("baseline_mode", "average_months"),
            exclude_current_month=_parse_bool(request.args.get("exclude_current_month"), False),
        )
    except ValueError as e:
        return jsonify({"detail": str(e)}), 400

    with db_session() as db:
        res = crud.calculate_inflation_projection(db, req)
        return jsonify(serialize_orm(res))


@bp.get("/emergency-fund")
def get_emergency_fund_overview():
    try:
        lookback_months = max(1, min(60, int(request.args.get("lookback_months", 3))))
        annual_rate = max(0.0, min(100.0, float(request.args.get("annual_rate", 4.5))))
        custom_raw = request.args.get("custom_liquid_assets")
        custom_liquid_assets = (
            float(custom_raw) if custom_raw is not None and custom_raw != "" else None
        )
    except ValueError as e:
        return jsonify({"detail": str(e)}), 400

    with db_session() as db:
        res = crud.calculate_emergency_fund(
            db=db,
            lookback_months=lookback_months,
            annual_inflation_rate=annual_rate,
            custom_liquid_assets=custom_liquid_assets,
        )
        return jsonify(serialize_orm(res))

from datetime import datetime
from typing import Dict, Any, List, Optional
from flask import Blueprint, jsonify, request
from sqlalchemy import desc, or_
from sqlalchemy.orm import Session
from ..database import db_session
from ..models import Investment
from ..schemas import DATE_RE, serialize_orm

bp = Blueprint("investments", __name__, url_prefix="/api/investments")

VALID_ASSET_CLASSES = {
    "FIXED_INCOME",
    "STOCKS",
    "FIIS",
    "ETFS",
    "CRYPTO",
    "FUNDS",
    "OTHER",
}

VALID_OPERATION_TYPES = {"BUY", "SELL", "DIVIDEND"}


def _clean_opt_str(val: Any, max_len: int = 120) -> Optional[str]:
    if val is None:
        return None
    s = str(val).strip()
    if not s:
        return None
    return s[:max_len]


def _clean_opt_float(val: Any) -> Optional[float]:
    if val is None or val == "":
        return None
    return float(val)


def _validate_asset_class(val: Any) -> str:
    ac = str(val or "FIXED_INCOME").strip().upper()
    if ac not in VALID_ASSET_CLASSES:
        raise ValueError(
            "Classe de ativo inválida. Use: FIXED_INCOME, STOCKS, FIIS, ETFS, CRYPTO, FUNDS ou OTHER."
        )
    return ac


def _validate_operation_type(val: Any) -> str:
    op = str(val or "BUY").strip().upper()
    if op not in VALID_OPERATION_TYPES:
        raise ValueError("Tipo de operação inválido. Use: BUY, SELL ou DIVIDEND.")
    return op


def get_investments_summary(db: Session) -> Dict[str, Any]:
    items: List[Investment] = db.query(Investment).order_by(desc(Investment.date), desc(Investment.id)).all()

    total_invested = 0.0
    total_redeemed = 0.0
    total_dividends = 0.0
    gross_current_value = 0.0
    has_current_values = False

    by_class: Dict[str, Dict[str, float]] = {}
    by_institution: Dict[str, Dict[str, float]] = {}

    for it in items:
        amt = float(it.amount or 0.0)
        op = (it.operation_type or "BUY").upper()
        ac = (it.asset_class or "OTHER").upper()
        inst = (it.institution or "Não informada").strip() or "Não informada"

        class_acc = by_class.setdefault(
            ac, {"invested": 0.0, "redeemed": 0.0, "dividends": 0.0, "current_gross": 0.0}
        )
        inst_acc = by_institution.setdefault(
            inst, {"invested": 0.0, "redeemed": 0.0, "dividends": 0.0, "current_gross": 0.0}
        )

        if op == "BUY":
            total_invested += amt
            est_val = float(it.current_value) if it.current_value is not None else amt
            if it.current_value is not None:
                has_current_values = True
            gross_current_value += est_val
            class_acc["invested"] += amt
            class_acc["current_gross"] += est_val
            inst_acc["invested"] += amt
            inst_acc["current_gross"] += est_val
        elif op == "SELL":
            total_redeemed += amt
            class_acc["redeemed"] += amt
            inst_acc["redeemed"] += amt
        elif op == "DIVIDEND":
            total_dividends += amt
            class_acc["dividends"] += amt
            inst_acc["dividends"] += amt

    net_invested = round(total_invested - total_redeemed, 2)
    current_portfolio_value = round(max(0.0, gross_current_value - total_redeemed), 2)
    total_return_amount = round(current_portfolio_value - net_invested, 2)
    total_return_pct = (
        round((total_return_amount / net_invested) * 100.0, 2) if net_invested > 0 else 0.0
    )

    total_for_pct = current_portfolio_value if current_portfolio_value > 0 else 1.0

    allocation_by_class = []
    for ac, acc in by_class.items():
        ac_net = round(acc["invested"] - acc["redeemed"], 2)
        ac_curr = round(max(0.0, acc["current_gross"] - acc["redeemed"]), 2)
        pct = round((ac_curr / total_for_pct) * 100.0, 1) if current_portfolio_value > 0 else 0.0
        allocation_by_class.append(
            {
                "asset_class": ac,
                "invested": round(acc["invested"], 2),
                "redeemed": round(acc["redeemed"], 2),
                "dividends": round(acc["dividends"], 2),
                "net_invested": ac_net,
                "current_value": ac_curr,
                "percentage": pct,
            }
        )
    allocation_by_class.sort(key=lambda x: (-x["current_value"], -x["net_invested"]))

    allocation_by_institution = []
    for inst, acc in by_institution.items():
        i_net = round(acc["invested"] - acc["redeemed"], 2)
        i_curr = round(max(0.0, acc["current_gross"] - acc["redeemed"]), 2)
        pct = round((i_curr / total_for_pct) * 100.0, 1) if current_portfolio_value > 0 else 0.0
        allocation_by_institution.append(
            {
                "institution": inst,
                "net_invested": i_net,
                "current_value": i_curr,
                "dividends": round(acc["dividends"], 2),
                "percentage": pct,
            }
        )
    allocation_by_institution.sort(key=lambda x: (-x["current_value"], -x["net_invested"]))

    return {
        "total_invested": round(total_invested, 2),
        "total_redeemed": round(total_redeemed, 2),
        "total_dividends": round(total_dividends, 2),
        "net_invested": net_invested,
        "current_portfolio_value": current_portfolio_value,
        "has_current_values": has_current_values,
        "total_return_amount": total_return_amount,
        "total_return_pct": total_return_pct,
        "entries_count": len(items),
        "classes_count": len([c for c in allocation_by_class if c["current_value"] > 0 or c["net_invested"] > 0]),
        "allocation_by_class": allocation_by_class,
        "allocation_by_institution": allocation_by_institution,
    }


@bp.get("/")
def list_investments():
    asset_class = (request.args.get("asset_class") or "").strip().upper() or None
    operation_type = (request.args.get("operation_type") or "").strip().upper() or None
    institution = (request.args.get("institution") or "").strip() or None
    month = (request.args.get("month") or "").strip() or None
    search = (request.args.get("search") or "").strip() or None

    with db_session() as db:
        q = db.query(Investment)
        if asset_class:
            q = q.filter(Investment.asset_class == asset_class)
        if operation_type:
            q = q.filter(Investment.operation_type == operation_type)
        if institution:
            q = q.filter(Investment.institution.ilike(f"%{institution}%"))
        if month:
            q = q.filter(Investment.date.startswith(month))
        if search:
            pat = f"%{search}%"
            q = q.filter(
                or_(
                    Investment.name.ilike(pat),
                    Investment.ticker.ilike(pat),
                    Investment.institution.ilike(pat),
                    Investment.indexer.ilike(pat),
                    Investment.notes.ilike(pat),
                )
            )
        items = q.order_by(desc(Investment.date), desc(Investment.id)).all()
        return jsonify(serialize_orm(items))


@bp.get("/summary")
def investments_summary_route():
    with db_session() as db:
        return jsonify(get_investments_summary(db))


@bp.get("/<int:inv_id>")
def get_investment_route(inv_id: int):
    with db_session() as db:
        item = db.query(Investment).filter(Investment.id == inv_id).first()
        if not item:
            return jsonify({"detail": "Investimento não encontrado."}), 404
        return jsonify(serialize_orm(item))


@bp.post("/")
def create_investment():
    data = request.get_json(silent=True) or {}
    try:
        name = str(data.get("name") or "").strip()[:120]
        if not name:
            raise ValueError("Informe o nome do ativo / investimento.")

        date_str = str(data.get("date") or "").strip()
        if not DATE_RE.match(date_str):
            raise ValueError("A data deve estar no formato YYYY-MM-DD.")

        amount = round(float(data.get("amount") or 0), 2)
        if amount <= 0:
            raise ValueError("O valor do lançamento deve ser maior que zero.")

        asset_class = _validate_asset_class(data.get("asset_class"))
        operation_type = _validate_operation_type(data.get("operation_type"))

        quantity = _clean_opt_float(data.get("quantity"))
        if quantity is not None and quantity < 0:
            raise ValueError("A quantidade não pode ser negativa.")

        unit_price = _clean_opt_float(data.get("unit_price"))
        if unit_price is not None and unit_price < 0:
            raise ValueError("O preço unitário não pode ser negativo.")

        current_value = _clean_opt_float(data.get("current_value"))
        if current_value is not None:
            if current_value < 0:
                raise ValueError("O valor atual não pode ser negativo.")
            current_value = round(current_value, 2)

        maturity_date = _clean_opt_str(data.get("maturity_date"), 10)
        if maturity_date and not DATE_RE.match(maturity_date):
            raise ValueError("A data de vencimento deve estar no formato YYYY-MM-DD.")

        ticker = _clean_opt_str(data.get("ticker"), 30)
        if ticker:
            ticker = ticker.upper()
    except (ValueError, TypeError) as e:
        return jsonify({"detail": str(e)}), 400

    with db_session() as db:
        item = Investment(
            name=name,
            ticker=ticker,
            asset_class=asset_class,
            institution=_clean_opt_str(data.get("institution"), 100),
            operation_type=operation_type,
            date=date_str,
            quantity=quantity,
            unit_price=unit_price,
            amount=amount,
            current_value=current_value,
            indexer=_clean_opt_str(data.get("indexer"), 60),
            maturity_date=maturity_date,
            is_emergency_fund=bool(data.get("is_emergency_fund", False)),
            notes=_clean_opt_str(data.get("notes"), 2000),
        )
        db.add(item)
        db.commit()
        db.refresh(item)
        return jsonify(serialize_orm(item)), 201


@bp.put("/<int:inv_id>")
def update_investment(inv_id: int):
    data = request.get_json(silent=True) or {}
    with db_session() as db:
        item = db.query(Investment).filter(Investment.id == inv_id).first()
        if not item:
            return jsonify({"detail": "Investimento não encontrado."}), 404

        try:
            if "name" in data:
                name = str(data.get("name") or "").strip()[:120]
                if not name:
                    raise ValueError("Informe o nome do ativo / investimento.")
                item.name = name

            if "ticker" in data:
                tk = _clean_opt_str(data.get("ticker"), 30)
                item.ticker = tk.upper() if tk else None

            if "asset_class" in data:
                item.asset_class = _validate_asset_class(data.get("asset_class"))

            if "institution" in data:
                item.institution = _clean_opt_str(data.get("institution"), 100)

            if "operation_type" in data:
                item.operation_type = _validate_operation_type(data.get("operation_type"))

            if "date" in data:
                date_str = str(data.get("date") or "").strip()
                if not DATE_RE.match(date_str):
                    raise ValueError("A data deve estar no formato YYYY-MM-DD.")
                item.date = date_str

            if "quantity" in data:
                qty = _clean_opt_float(data.get("quantity"))
                if qty is not None and qty < 0:
                    raise ValueError("A quantidade não pode ser negativa.")
                item.quantity = qty

            if "unit_price" in data:
                up = _clean_opt_float(data.get("unit_price"))
                if up is not None and up < 0:
                    raise ValueError("O preço unitário não pode ser negativo.")
                item.unit_price = up

            if "amount" in data:
                amt = round(float(data.get("amount") or 0), 2)
                if amt <= 0:
                    raise ValueError("O valor do lançamento deve ser maior que zero.")
                item.amount = amt

            if "current_value" in data:
                cv = _clean_opt_float(data.get("current_value"))
                if cv is not None:
                    if cv < 0:
                        raise ValueError("O valor atual não pode ser negativo.")
                    cv = round(cv, 2)
                item.current_value = cv

            if "indexer" in data:
                item.indexer = _clean_opt_str(data.get("indexer"), 60)

            if "maturity_date" in data:
                md = _clean_opt_str(data.get("maturity_date"), 10)
                if md and not DATE_RE.match(md):
                    raise ValueError("A data de vencimento deve estar no formato YYYY-MM-DD.")
                item.maturity_date = md

            if "is_emergency_fund" in data:
                item.is_emergency_fund = bool(data.get("is_emergency_fund"))

            if "notes" in data:
                item.notes = _clean_opt_str(data.get("notes"), 2000)
        except (ValueError, TypeError) as e:
            return jsonify({"detail": str(e)}), 400

        item.updated_at = datetime.utcnow()
        db.commit()
        db.refresh(item)
        return jsonify(serialize_orm(item))


@bp.delete("/<int:inv_id>")
def delete_investment(inv_id: int):
    with db_session() as db:
        item = db.query(Investment).filter(Investment.id == inv_id).first()
        if not item:
            return jsonify({"detail": "Investimento não encontrado."}), 404
        db.delete(item)
        db.commit()
        return "", 204

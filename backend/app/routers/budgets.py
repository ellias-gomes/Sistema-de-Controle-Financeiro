from datetime import datetime
from flask import Blueprint, jsonify, request
from ..database import db_session
from ..models import Category, Transaction, CategoryBudget
from ..schemas import (
    CategoryBudgetCreate,
    BudgetOverview,
    BudgetCategoryProgress,
    serialize_orm,
)
from ..services.recurrences import get_month_occurrences

bp = Blueprint("budgets", __name__, url_prefix="/api/budgets")


@bp.get("/summary")
def get_budgets_summary():
    month = request.args.get("month") or None
    if not month:
        now = datetime.now()
        month = f"{now.year}-{str(now.month).zfill(2)}"

    with db_session() as db:
        categories = (
            db.query(Category)
            .filter(Category.type == "EXPENSE")
            .order_by(Category.name)
            .all()
        )

        txs = (
            db.query(Transaction)
            .filter(Transaction.date.startswith(month), Transaction.type == "EXPENSE")
            .all()
        )

        spent_by_category = {}
        for tx in txs:
            cat_id = tx.category_id or 0
            spent_by_category[cat_id] = spent_by_category.get(cat_id, 0.0) + tx.amount

        occurrences = get_month_occurrences(db, month)
        pending_recurring_by_cat = {}
        for occ in occurrences:
            if occ["type"] == "EXPENSE" and occ["status"] in ("UPCOMING", "DUE_SOON", "OVERDUE"):
                c_id = occ["category_id"] or 0
                pending_recurring_by_cat[c_id] = (
                    pending_recurring_by_cat.get(c_id, 0.0) + occ["expected_amount"]
                )

        items = []
        total_budgeted = 0.0
        total_spent_budgeted = 0.0
        total_committed_recurring = 0.0
        categories_with_budget = 0
        categories_exceeded = 0
        categories_warning = 0

        for cat in categories:
            limit = cat.budget.monthly_limit if cat.budget else 0.0
            spent = round(spent_by_category.get(cat.id, 0.0), 2)
            pending_rec = round(pending_recurring_by_cat.get(cat.id, 0.0), 2)
            projected_spent = round(spent + pending_rec, 2)
            has_budget = limit > 0

            if has_budget:
                total_budgeted += limit
                total_spent_budgeted += spent
                total_committed_recurring += pending_rec
                categories_with_budget += 1
                remaining = round(limit - spent, 2)
                pct = round((spent / limit) * 100, 1)

                if spent >= limit:
                    status = "exceeded"
                    categories_exceeded += 1
                elif spent >= 0.8 * limit or projected_spent > limit:
                    status = "warning"
                    categories_warning += 1
                else:
                    status = "ok"
            else:
                remaining = 0.0
                pct = 0.0
                status = "no_budget"

            items.append(
                BudgetCategoryProgress(
                    category_id=cat.id,
                    category_name=cat.name,
                    category_type=cat.type,
                    color=cat.color or "#6366F1",
                    icon=cat.icon or "Tag",
                    is_essential=bool(cat.is_essential),
                    monthly_limit=limit,
                    current_spent=spent,
                    committed_recurring=pending_rec,
                    projected_spent=projected_spent,
                    remaining_amount=remaining,
                    percentage_used=pct,
                    status=status,
                    is_budget_set=has_budget,
                )
            )

        items.sort(key=lambda x: (not x.is_budget_set, -x.percentage_used, x.category_name))

        total_remaining_budgeted = round(total_budgeted - total_spent_budgeted, 2)
        overall_percentage = (
            round((total_spent_budgeted / total_budgeted * 100), 1)
            if total_budgeted > 0
            else 0.0
        )

        overview = BudgetOverview(
            month=month,
            total_budgeted=round(total_budgeted, 2),
            total_spent_budgeted=round(total_spent_budgeted, 2),
            total_committed_recurring=round(total_committed_recurring, 2),
            total_remaining_budgeted=total_remaining_budgeted,
            overall_percentage=overall_percentage,
            categories_with_budget=categories_with_budget,
            categories_exceeded=categories_exceeded,
            categories_warning=categories_warning,
            items=items,
        )
        return jsonify(serialize_orm(overview))


@bp.post("/")
def set_category_budget():
    try:
        budget_in = CategoryBudgetCreate.from_dict(request.get_json(silent=True))
    except ValueError as e:
        return jsonify({"detail": str(e)}), 400

    with db_session() as db:
        cat = db.query(Category).filter(Category.id == budget_in.category_id).first()
        if not cat:
            return jsonify({"detail": "Categoria não encontrada."}), 404
        if cat.type != "EXPENSE":
            return (
                jsonify(
                    {
                        "detail": "Limites de orçamento só podem ser aplicados a categorias de DESPESA."
                    }
                ),
                400,
            )

        existing = (
            db.query(CategoryBudget)
            .filter(CategoryBudget.category_id == budget_in.category_id)
            .first()
        )
        if existing:
            existing.monthly_limit = budget_in.monthly_limit
            existing.updated_at = datetime.utcnow()
            db.commit()
            db.refresh(existing)
            return jsonify(serialize_orm(existing))
        else:
            new_budget = CategoryBudget(
                category_id=budget_in.category_id,
                monthly_limit=budget_in.monthly_limit,
            )
            db.add(new_budget)
            db.commit()
            db.refresh(new_budget)
            return jsonify(serialize_orm(new_budget))


@bp.delete("/<int:category_id>")
def delete_category_budget(category_id: int):
    with db_session() as db:
        existing = (
            db.query(CategoryBudget)
            .filter(CategoryBudget.category_id == category_id)
            .first()
        )
        if not existing:
            return jsonify({"detail": "Orçamento não encontrado para esta categoria."}), 404
        db.delete(existing)
        db.commit()
        return "", 204

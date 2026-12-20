from sqlalchemy.orm import Session
from sqlalchemy import func, desc, and_, or_
from datetime import datetime, date
from dateutil.relativedelta import relativedelta
from typing import Optional, List, Dict, Any
from . import models, schemas
from .services.categorizer import clean_bank_description, learn_or_update_rule
from .services.recurrences import (
    get_recurrences_month_summary,
    compute_equivalent_amounts,
    find_matching_unpaid_occurrence,
    remove_auto_generated_placeholder_for_period,
    sync_recurring_amount_from_tx,
)


# ==========================================
# CATEGORIES CRUD
# ==========================================

def get_category(db: Session, category_id: int):
    return db.query(models.Category).filter(models.Category.id == category_id).first()

def get_category_by_name(db: Session, name: str):
    return db.query(models.Category).filter(func.lower(models.Category.name) == func.lower(name)).first()

def get_categories(db: Session, type: Optional[str] = None):
    query = db.query(models.Category)
    if type:
        query = query.filter(models.Category.type == type.upper())
    return query.order_by(models.Category.name.asc()).all()

def create_category(db: Session, category: schemas.CategoryCreate):
    cat_type = category.type.upper()
    db_cat = models.Category(
        name=category.name.strip(),
        type=cat_type,
        color=category.color,
        icon=category.icon or "Tag",
        is_essential=category.is_essential,
        is_invoice=bool(getattr(category, "is_invoice", False)) if cat_type == "EXPENSE" else False,
    )
    db.add(db_cat)
    db.commit()
    db.refresh(db_cat)
    return db_cat

def update_category(db: Session, category_id: int, category_data: schemas.CategoryUpdate):
    db_cat = get_category(db, category_id)
    if not db_cat:
        return None
    data = category_data.model_dump(exclude_unset=True)
    if "type" in data and data["type"]:
        data["type"] = data["type"].upper()
        if data["type"] == "INCOME":
            data["is_invoice"] = False
    if "name" in data and data["name"]:
        data["name"] = data["name"].strip()
    for key, value in data.items():
        setattr(db_cat, key, value)
    db.commit()
    db.refresh(db_cat)
    return db_cat

def delete_category(db: Session, category_id: int):
    db_cat = get_category(db, category_id)
    if not db_cat:
        return False
    # Detach transactions explicitly so SQLite + SQLAlchemy always preserve them with category_id=None
    db.query(models.Transaction).filter(models.Transaction.category_id == category_id).update(
        {models.Transaction.category_id: None}, synchronize_session=False
    )
    db.delete(db_cat)
    db.commit()
    return True


# ==========================================
# TRANSACTIONS CRUD
# ==========================================

def get_transaction(db: Session, transaction_id: int):
    return db.query(models.Transaction).filter(models.Transaction.id == transaction_id).first()

def get_transactions(
    db: Session,
    month: Optional[str] = None,  # YYYY-MM
    start_date: Optional[str] = None,
    end_date: Optional[str] = None,
    type: Optional[str] = None,
    sub_type: Optional[str] = None,
    category_id: Optional[int] = None,
    uncategorized: Optional[bool] = None,
    search: Optional[str] = None,
    limit: int = 200,
    offset: int = 0
):
    query = db.query(models.Transaction)

    if month:
        query = query.filter(models.Transaction.date.startswith(month))
    if start_date:
        query = query.filter(models.Transaction.date >= start_date)
    if end_date:
        query = query.filter(models.Transaction.date <= end_date)
    if type:
        query = query.filter(models.Transaction.type == type.upper())
    if sub_type:
        query = query.filter(models.Transaction.sub_type == sub_type.upper())
    if uncategorized is True:
        query = query.filter(models.Transaction.category_id.is_(None))
    elif category_id:
        query = query.filter(models.Transaction.category_id == category_id)
    if search:
        search_filter = f"%{search}%"
        query = query.filter(
            or_(
                models.Transaction.description.ilike(search_filter),
                models.Transaction.notes.ilike(search_filter)
            )
        )

    return query.order_by(desc(models.Transaction.date), desc(models.Transaction.id)).offset(offset).limit(limit).all()

def get_invoice_candidates(db: Session, month: Optional[str] = None):
    query = (
        db.query(models.Transaction)
        .join(models.Category, models.Transaction.category_id == models.Category.id)
        .filter(
            models.Category.is_invoice == True,
            models.Transaction.type == "EXPENSE",
        )
    )
    if month:
        query = query.filter(models.Transaction.date.startswith(month))
    return query.order_by(desc(models.Transaction.date), desc(models.Transaction.id)).all()


def create_transaction(db: Session, tx: schemas.TransactionCreate):
    desc_clean = tx.description.strip()
    tx_type = tx.type.upper()
    tx_amount = round(float(tx.amount), 2)

    deduct_id = getattr(tx, "deduct_from_invoice_id", None)
    if deduct_id and tx_type == "EXPENSE":
        invoice_tx = (
            db.query(models.Transaction)
            .filter(models.Transaction.id == deduct_id, models.Transaction.type == "EXPENSE")
            .first()
        )
        if not invoice_tx:
            raise ValueError("Fatura selecionada para abatimento não encontrada.")
        remaining = round(float(invoice_tx.amount) - tx_amount, 2)
        if remaining <= 0.009:
            db.delete(invoice_tx)
        else:
            invoice_tx.amount = remaining

    recurring_id = tx.recurring_id
    recurring_period = tx.recurring_period
    if recurring_id is None and tx.date:
        matched_rec = find_matching_unpaid_occurrence(
            db,
            tx_date=tx.date,
            tx_desc=desc_clean,
            tx_amount=tx_amount,
            tx_type=tx_type,
        )
        if matched_rec:
            recurring_id, recurring_period = matched_rec

    if recurring_id is not None and recurring_period:
        remove_auto_generated_placeholder_for_period(db, recurring_id, recurring_period)

    db_tx = models.Transaction(
        description=desc_clean,
        normalized_description=clean_bank_description(desc_clean),
        external_id=tx.external_id,
        amount=tx_amount,
        date=tx.date,
        type=tx_type,
        sub_type=tx.sub_type.upper() if tx.sub_type else "REGULAR",
        category_id=tx.category_id,
        payment_method=tx.payment_method or "PIX",
        notes=tx.notes,
        categorization_source=tx.categorization_source or "MANUAL",
        categorization_confidence=tx.categorization_confidence,
        recurring_id=recurring_id,
        recurring_period=recurring_period,
    )
    db.add(db_tx)
    db.flush()
    if recurring_id is not None:
        sync_recurring_amount_from_tx(
            db, recurring_id, db_tx.date, float(db_tx.amount), exclude_tx_id=db_tx.id
        )
    db.commit()
    db.refresh(db_tx)

    if tx.learn_rule and tx.category_id:
        learn_or_update_rule(db, desc_clean, tx_type, tx.category_id)

    return db_tx

def update_transaction(db: Session, tx_id: int, tx_data: schemas.TransactionUpdate):
    db_tx = get_transaction(db, tx_id)
    if not db_tx:
        return None
    data = tx_data.model_dump(exclude_unset=True)
    learn_rule_flag = data.pop("learn_rule", False)

    if "type" in data and data["type"]:
        data["type"] = data["type"].upper()
    if "sub_type" in data and data["sub_type"]:
        data["sub_type"] = data["sub_type"].upper()
    if "amount" in data and data["amount"] is not None:
        data["amount"] = round(float(data["amount"]), 2)
    if "description" in data and data["description"]:
        data["description"] = data["description"].strip()
        data["normalized_description"] = clean_bank_description(data["description"])

    for key, value in data.items():
        setattr(db_tx, key, value)

    if not db_tx.normalized_description:
        db_tx.normalized_description = clean_bank_description(db_tx.description)

    db.flush()
    if db_tx.recurring_id is not None and ("amount" in data or "date" in data or "recurring_id" in data):
        sync_recurring_amount_from_tx(
            db, db_tx.recurring_id, db_tx.date, float(db_tx.amount), exclude_tx_id=db_tx.id
        )
    db.commit()
    db.refresh(db_tx)

    if learn_rule_flag and db_tx.category_id:
        learn_or_update_rule(db, db_tx.description, db_tx.type, db_tx.category_id)

    return db_tx

def delete_transaction(db: Session, tx_id: int):
    db_tx = get_transaction(db, tx_id)
    if not db_tx:
        return False
    db.delete(db_tx)
    db.commit()
    return True

def delete_transactions_bulk(db: Session, tx_ids: List[int]) -> int:
    if not tx_ids:
        return 0
    deleted = db.query(models.Transaction).filter(models.Transaction.id.in_(tx_ids)).delete(synchronize_session=False)
    db.commit()
    return deleted

def clear_all_transactions(db: Session) -> int:
    deleted_count = db.query(models.Transaction).delete()
    db.commit()
    return deleted_count


# ==========================================
# DASHBOARD CALCULATIONS
# ==========================================

def get_dashboard_overview(db: Session, target_month: Optional[str] = None) -> schemas.DashboardOverview:
    today = date.today()
    if not target_month:
        target_month = today.strftime("%Y-%m")

    try:
        curr_year, curr_m = map(int, target_month.split("-"))
        ref_date = date(curr_year, curr_m, 1)
    except Exception:
        ref_date = date.today().replace(day=1)

    prev_month_str = (ref_date - relativedelta(months=1)).strftime("%Y-%m")

    # 0. Reconcile recurrences first so auto-created entries or deduplicated placeholders
    #    are reflected immediately in balance, income, expense, and safe-to-spend totals.
    rec_summary = get_recurrences_month_summary(db, target_month)

    # 1. Total Balance all time
    all_income = db.query(func.coalesce(func.sum(models.Transaction.amount), 0.0))\
        .filter(models.Transaction.type == "INCOME").scalar()
    all_expense = db.query(func.coalesce(func.sum(models.Transaction.amount), 0.0))\
        .filter(models.Transaction.type == "EXPENSE").scalar()
    total_balance = round(float(all_income) - float(all_expense), 2)

    # 2. Month Income and breakdown
    month_income_txs = db.query(models.Transaction)\
        .filter(models.Transaction.type == "INCOME", models.Transaction.date.startswith(target_month))\
        .all()
    month_income = sum(t.amount for t in month_income_txs)

    income_breakdown = schemas.IncomeBreakdown(
        salary=round(sum(t.amount for t in month_income_txs if t.sub_type == "SALARY"), 2),
        advance=round(sum(t.amount for t in month_income_txs if t.sub_type == "ADVANCE"), 2),
        extra=round(sum(t.amount for t in month_income_txs if t.sub_type == "EXTRA"), 2),
        regular=round(sum(t.amount for t in month_income_txs if t.sub_type == "REGULAR"), 2)
    )

    # 3. Month Expense and breakdown
    month_expense_txs = db.query(models.Transaction)\
        .outerjoin(models.Category, models.Transaction.category_id == models.Category.id)\
        .filter(models.Transaction.type == "EXPENSE", models.Transaction.date.startswith(target_month))\
        .all()
    month_expense = sum(t.amount for t in month_expense_txs)

    essential_expense_total = sum(
        t.amount for t in month_expense_txs if t.category and t.category.is_essential
    )
    lifestyle_expense_total = month_expense - essential_expense_total

    # 3b. Previous Month comparison deltas
    prev_income = float(
        db.query(func.coalesce(func.sum(models.Transaction.amount), 0.0))
        .filter(models.Transaction.type == "INCOME", models.Transaction.date.startswith(prev_month_str))
        .scalar() or 0.0
    )
    prev_expense = float(
        db.query(func.coalesce(func.sum(models.Transaction.amount), 0.0))
        .filter(models.Transaction.type == "EXPENSE", models.Transaction.date.startswith(prev_month_str))
        .scalar() or 0.0
    )

    income_delta_pct = round(((month_income - prev_income) / prev_income) * 100, 1) if prev_income > 0 else None
    expense_delta_pct = round(((month_expense - prev_expense) / prev_expense) * 100, 1) if prev_expense > 0 else None

    # 4. Month Net & Savings Rate
    month_net = round(month_income - month_expense, 2)
    savings_rate = round((month_net / month_income * 100), 1) if month_income > 0 else 0.0

    # 4b. Recurring Forecast & Safe-to-Spend
    pending_rec_exp = rec_summary["pending_expenses"]
    pending_rec_inc = rec_summary["pending_income"]
    committed_rec_total = rec_summary["total_fixed_expenses"]
    fixed_commitment_rate = rec_summary["income_commitment_pct"]

    projected_month_net = round((month_income + pending_rec_inc) - (month_expense + pending_rec_exp), 2)
    if (month_income + pending_rec_inc) > 0:
        safe_to_spend = projected_month_net
    else:
        safe_to_spend = round(total_balance - pending_rec_exp, 2)

    # Sort upcoming recurrences (unpaid first by due date, then paid)
    status_priority = {"OVERDUE": 0, "DUE_SOON": 1, "UPCOMING": 2, "PAID": 3, "SKIPPED": 4}
    sorted_occs = sorted(
        rec_summary["occurrences"],
        key=lambda o: (status_priority.get(o["status"], 9), o["due_date"])
    )
    upcoming_recurrences = [schemas.RecurringOccurrenceOut(**o) for o in sorted_occs[:6]]

    # 4c. 50 / 30 / 20 Breakdown
    savings_amount = max(0.0, month_income - month_expense)
    base_for_503020 = month_income if month_income > 0 else (month_expense if month_expense > 0 else 1.0)
    rule_50_30_20 = schemas.Rule503020Breakdown(
        essential_amount=round(essential_expense_total, 2),
        essential_pct=round((essential_expense_total / base_for_503020) * 100, 1) if (month_income > 0 or month_expense > 0) else 0.0,
        lifestyle_amount=round(lifestyle_expense_total, 2),
        lifestyle_pct=round((lifestyle_expense_total / base_for_503020) * 100, 1) if (month_income > 0 or month_expense > 0) else 0.0,
        savings_amount=round(savings_amount, 2),
        savings_pct=round((savings_amount / month_income) * 100, 1) if month_income > 0 else 0.0,
    )

    # Uncategorized count
    uncategorized_count = (
        db.query(func.count(models.Transaction.id))
        .filter(models.Transaction.category_id.is_(None))
        .scalar() or 0
    )

    # 5. Category Breakdown for current month
    cat_totals: Dict[Any, Dict[str, Any]] = {}
    for t in month_expense_txs:
        cat_id = t.category_id
        cat_name = t.category.name if t.category else "Sem Categoria"
        color = t.category.color if t.category else "#94A3B8"
        icon = t.category.icon if t.category else "Tag"
        is_ess = t.category.is_essential if t.category else False

        if cat_name not in cat_totals:
            cat_totals[cat_name] = {
                "category_id": cat_id,
                "category_name": cat_name,
                "color": color,
                "icon": icon,
                "total_amount": 0.0,
                "is_essential": is_ess
            }
        cat_totals[cat_name]["total_amount"] += t.amount

    categories_breakdown = []
    for item in sorted(cat_totals.values(), key=lambda x: x["total_amount"], reverse=True):
        pct = round((item["total_amount"] / month_expense * 100), 1) if month_expense > 0 else 0.0
        categories_breakdown.append(schemas.CategoryExpenseSummary(
            category_id=item["category_id"],
            category_name=item["category_name"],
            color=item["color"],
            icon=item["icon"],
            total_amount=round(item["total_amount"], 2),
            percentage=pct,
            is_essential=item["is_essential"]
        ))

    # 6. Monthly Trend (last 6 months up to target_month)
    monthly_trend = []
    for i in range(5, -1, -1):
        m_date = ref_date - relativedelta(months=i)
        m_str = m_date.strftime("%Y-%m")

        txs = db.query(models.Transaction).filter(models.Transaction.date.startswith(m_str)).all()
        inc = sum(t.amount for t in txs if t.type == "INCOME")
        exp = sum(t.amount for t in txs if t.type == "EXPENSE")
        sal = sum(t.amount for t in txs if t.type == "INCOME" and t.sub_type == "SALARY")
        adv = sum(t.amount for t in txs if t.type == "INCOME" and t.sub_type == "ADVANCE")
        ext = sum(t.amount for t in txs if t.type == "INCOME" and t.sub_type == "EXTRA")

        monthly_trend.append(schemas.MonthlySummaryItem(
            month=m_str,
            income=round(inc, 2),
            expense=round(exp, 2),
            net=round(inc - exp, 2),
            salary=round(sal, 2),
            advance=round(adv, 2),
            extra=round(ext, 2)
        ))

    # 7. Recent transactions (last 8)
    recent_transactions = db.query(models.Transaction)\
        .order_by(desc(models.Transaction.date), desc(models.Transaction.id))\
        .limit(8)\
        .all()

    return schemas.DashboardOverview(
        current_month=target_month,
        total_balance=total_balance,
        month_income=round(month_income, 2),
        month_expense=round(month_expense, 2),
        month_net=month_net,
        savings_rate=savings_rate,
        previous_month_income=round(prev_income, 2),
        previous_month_expense=round(prev_expense, 2),
        income_delta_pct=income_delta_pct,
        expense_delta_pct=expense_delta_pct,
        pending_recurring_expenses=pending_rec_exp,
        pending_recurring_income=pending_rec_inc,
        committed_recurring_total=committed_rec_total,
        safe_to_spend=safe_to_spend,
        projected_month_net=projected_month_net,
        fixed_commitment_rate=fixed_commitment_rate,
        uncategorized_count=uncategorized_count,
        rule_50_30_20=rule_50_30_20,
        upcoming_recurrences=upcoming_recurrences,
        income_breakdown=income_breakdown,
        essential_expense_total=round(essential_expense_total, 2),
        lifestyle_expense_total=round(lifestyle_expense_total, 2),
        categories_breakdown=categories_breakdown,
        monthly_trend=monthly_trend,
        recent_transactions=recent_transactions
    )


# ==========================================
# INFLATION & PROJECTION ENGINE
# ==========================================

def calculate_inflation_projection(
    db: Session,
    request: schemas.InflationProjectionRequest
) -> schemas.InflationProjectionResponse:
    today = date.today()
    annual_rate = request.annual_rate
    months_ahead = request.months_ahead

    if annual_rate > 0:
        monthly_effective_rate = ((1.0 + (annual_rate / 100.0)) ** (1.0 / 12.0)) - 1.0
    else:
        monthly_effective_rate = 0.0

    distinct_months = [
        row[0] for row in db.query(func.distinct(func.substr(models.Transaction.date, 1, 7)))
        .filter(models.Transaction.type == "EXPENSE")
        .order_by(desc(func.substr(models.Transaction.date, 1, 7)))
        .all()
    ]

    current_month_str = today.strftime("%Y-%m")
    target_months: List[str] = []
    mode = request.baseline_mode or ("latest_month" if request.lookback_months == 1 else "average_months")

    if request.custom_baseline and request.custom_baseline > 0:
        mode = "custom"
        target_months = []
    elif mode == "selected_month" and request.selected_month:
        target_months = [request.selected_month]
    elif mode == "latest_month" or (request.lookback_months == 1 and mode != "average_months"):
        mode = "latest_month"
        candidates = distinct_months
        if request.exclude_current_month and current_month_str in candidates and len(candidates) > 1:
            candidates = [m for m in candidates if m != current_month_str]
        target_months = [candidates[0]] if candidates else []
    else:
        mode = "average_months"
        candidates = distinct_months
        if request.exclude_current_month and current_month_str in candidates and len(candidates) > 1:
            candidates = [m for m in candidates if m != current_month_str]

        if request.lookback_months == 0:
            target_months = candidates
        else:
            target_months = candidates[:max(1, request.lookback_months)]

    cat_data: Dict[str, Dict[str, Any]] = {}
    monthly_totals: Dict[str, float] = {m: 0.0 for m in target_months}
    total_past_expense = 0.0
    essential_past_expense = 0.0

    num_months = max(1, len(target_months))

    if target_months:
        expense_txs = db.query(models.Transaction)\
            .outerjoin(models.Category, models.Transaction.category_id == models.Category.id)\
            .filter(
                models.Transaction.type == "EXPENSE",
                or_(*[models.Transaction.date.startswith(m) for m in target_months])
            ).all()

        for tx in expense_txs:
            tx_month = tx.date[:7]
            c_name = tx.category.name if tx.category else "Outros Gastos"
            c_color = tx.category.color if tx.category else "#94A3B8"
            c_essential = tx.category.is_essential if tx.category else False

            if c_name not in cat_data:
                cat_data[c_name] = {
                    "name": c_name,
                    "color": c_color,
                    "is_essential": c_essential,
                    "total": 0.0,
                    "monthly_sums": {m: 0.0 for m in target_months}
                }

            if tx_month in cat_data[c_name]["monthly_sums"]:
                cat_data[c_name]["monthly_sums"][tx_month] += tx.amount

            cat_data[c_name]["total"] += tx.amount
            total_past_expense += tx.amount

            if tx_month in monthly_totals:
                monthly_totals[tx_month] += tx.amount

            if c_essential:
                essential_past_expense += tx.amount

        baseline_total_avg = total_past_expense / num_months
        baseline_essential_avg = essential_past_expense / num_months
    elif mode == "custom":
        baseline_total_avg = float(request.custom_baseline or 0.0)
        baseline_essential_avg = float(request.custom_baseline or 0.0)
    else:
        # Fallback to active recurring items if no historical transactions yet
        active_recs = db.query(models.RecurringItem).filter(
            models.RecurringItem.is_active == True,
            models.RecurringItem.type == "EXPENSE"
        ).all()
        baseline_total_avg = sum(compute_equivalent_amounts(r.amount, r.frequency)[0] for r in active_recs)
        baseline_essential_avg = sum(
            compute_equivalent_amounts(r.amount, r.frequency)[0]
            for r in active_recs
            if (r.category and r.category.is_essential) or r.kind == "FIXED_BILL"
        )

    if mode == "custom":
        baseline_cost_used = baseline_total_avg
    else:
        baseline_cost_used = baseline_total_avg if request.include_discretionary else baseline_essential_avg

    projected_months = []
    total_extra_cost = 0.0

    for m in range(1, months_ahead + 1):
        compound_factor = (1.0 + monthly_effective_rate) ** m
        fut_date = today.replace(day=1) + relativedelta(months=m)
        month_label = fut_date.strftime("%b/%y").capitalize()

        proj_essential = baseline_essential_avg * compound_factor
        proj_total = baseline_total_avg * compound_factor

        chosen_baseline = baseline_cost_used
        chosen_projected = proj_total if request.include_discretionary else proj_essential
        extra_this_month = max(0.0, chosen_projected - chosen_baseline)
        total_extra_cost += extra_this_month

        projected_months.append(schemas.ProjectionMonth(
            month_index=m,
            month_label=month_label,
            projected_essential_cost=round(proj_essential, 2),
            projected_total_cost=round(proj_total, 2),
            inflation_impact=round(extra_this_month, 2)
        ))

    category_projections = []
    final_compound = (1.0 + monthly_effective_rate) ** months_ahead

    for cat in cat_data.values():
        c_avg = cat["total"] / num_months
        c_final = c_avg * final_compound
        c_increase = c_final - c_avg
        c_pct = round(((final_compound - 1.0) * 100), 2)

        category_projections.append(schemas.CategoryProjection(
            category_name=cat["name"],
            color=cat["color"],
            is_essential=cat["is_essential"],
            baseline_average=round(c_avg, 2),
            projected_final_cost=round(c_final, 2),
            increase_amount=round(c_increase, 2),
            increase_percentage=c_pct,
            total_period_amount=round(cat["total"], 2),
            monthly_sums={m: round(v, 2) for m, v in cat["monthly_sums"].items()}
        ))

    category_projections.sort(key=lambda x: x.baseline_average, reverse=True)

    return schemas.InflationProjectionResponse(
        annual_rate=annual_rate,
        monthly_effective_rate=round(monthly_effective_rate * 100, 4),
        lookback_months=request.lookback_months,
        months_ahead=months_ahead,
        baseline_mode=mode,
        baseline_essential_avg=round(baseline_essential_avg, 2),
        baseline_total_avg=round(baseline_total_avg, 2),
        baseline_cost_used=round(baseline_cost_used, 2),
        months_analyzed=target_months if target_months else ([f"Manual (R$ {request.custom_baseline})"] if mode == "custom" else []),
        months_count=len(target_months),
        monthly_totals={m: round(v, 2) for m, v in monthly_totals.items()} if monthly_totals else {},
        projected_months=projected_months,
        categories_projections=category_projections,
        total_extra_cost_period=round(total_extra_cost, 2)
    )


# ==========================================
# EMERGENCY FUND CALCULATOR
# ==========================================

def calculate_emergency_fund(
    db: Session,
    lookback_months: int = 3,
    annual_inflation_rate: float = 4.5,
    custom_liquid_assets: Optional[float] = None
) -> schemas.EmergencyFundOverview:
    all_income = db.query(func.coalesce(func.sum(models.Transaction.amount), 0.0))\
        .filter(models.Transaction.type == "INCOME").scalar()
    all_expense = db.query(func.coalesce(func.sum(models.Transaction.amount), 0.0))\
        .filter(models.Transaction.type == "EXPENSE").scalar()
    cash_balance = round(max(0.0, float(all_income) - float(all_expense)), 2)

    reserve_investments = db.query(models.Investment).filter(
        models.Investment.is_emergency_fund == True
    ).all()
    inv_buy_total = 0.0
    inv_sell_total = 0.0
    emergency_investments_count = 0
    for inv in reserve_investments:
        op = (inv.operation_type or "BUY").upper()
        if op == "BUY":
            inv_buy_total += float(inv.current_value) if inv.current_value is not None else float(inv.amount or 0.0)
            emergency_investments_count += 1
        elif op == "SELL":
            inv_sell_total += float(inv.amount or 0.0)
    emergency_investments_total = round(max(0.0, inv_buy_total - inv_sell_total), 2)

    if custom_liquid_assets is not None and custom_liquid_assets >= 0:
        liquid_assets = float(custom_liquid_assets)
        reserve_source = "custom"
    elif emergency_investments_count > 0:
        liquid_assets = emergency_investments_total
        reserve_source = "investments"
    else:
        liquid_assets = cash_balance
        reserve_source = "cash"

    distinct_months = [
        row[0] for row in db.query(func.distinct(func.substr(models.Transaction.date, 1, 7)))
        .filter(models.Transaction.type == "EXPENSE")
        .order_by(desc(func.substr(models.Transaction.date, 1, 7)))
        .all()
    ]

    target_months = distinct_months[:lookback_months] if lookback_months > 0 else distinct_months
    num_months = max(1, len(target_months))

    monthly_essential_avg = 0.0
    monthly_total_avg = 0.0

    if target_months:
        txs = db.query(models.Transaction)\
            .outerjoin(models.Category, models.Transaction.category_id == models.Category.id)\
            .filter(
                models.Transaction.type == "EXPENSE",
                or_(*[models.Transaction.date.startswith(m) for m in target_months])
            ).all()

        total_spent = sum(t.amount for t in txs)
        essential_spent = sum(t.amount for t in txs if t.category and t.category.is_essential)

        monthly_total_avg = total_spent / num_months
        monthly_essential_avg = essential_spent / num_months

    # Calculate active recurring essential commitments
    active_recs = db.query(models.RecurringItem).filter(
        models.RecurringItem.is_active == True,
        models.RecurringItem.type == "EXPENSE"
    ).all()
    recurring_essential_monthly = round(
        sum(
            compute_equivalent_amounts(r.amount, r.frequency)[0]
            for r in active_recs
            if (r.category and r.category.is_essential) or r.kind == "FIXED_BILL"
        ),
        2
    )
    recurring_total_monthly = round(
        sum(compute_equivalent_amounts(r.amount, r.frequency)[0] for r in active_recs),
        2
    )

    if monthly_essential_avg == 0.0 and recurring_essential_monthly > 0:
        monthly_essential_avg = recurring_essential_monthly
    if monthly_total_avg == 0.0 and recurring_total_monthly > 0:
        monthly_total_avg = recurring_total_monthly

    if monthly_essential_avg == 0.0 and monthly_total_avg > 0:
        monthly_essential_avg = monthly_total_avg * 0.70

    safe_essential = monthly_essential_avg if monthly_essential_avg > 0 else 1.0
    safe_total = monthly_total_avg if monthly_total_avg > 0 else 1.0

    months_covered_essential = round(liquid_assets / safe_essential, 1) if monthly_essential_avg > 0 else 0.0
    months_covered_total = round(liquid_assets / safe_total, 1) if monthly_total_avg > 0 else 0.0

    profiles = [
        (3, "3 Meses • Estabilidade (Servidor Público / CLT Estável)"),
        (6, "6 Meses • Padrão Ouro (Recomendado para CLT / Família)"),
        (12, "12 Meses • Alta Segurança (Autônomo / PJ / Empreendedor)")
    ]

    targets = []
    inf_factor_1y = 1.0 + (annual_inflation_rate / 100.0)
    inf_factor_2y = (1.0 + (annual_inflation_rate / 100.0)) ** 2

    for months_count, label in profiles:
        target_val = round(monthly_essential_avg * months_count, 2)
        gap = max(0.0, round(target_val - liquid_assets, 2))
        is_reached = liquid_assets >= target_val
        proj_12m = round(target_val * inf_factor_1y, 2)
        proj_24m = round(target_val * inf_factor_2y, 2)

        targets.append(schemas.EmergencyFundTarget(
            months=months_count,
            profile_label=label,
            target_amount=target_val,
            coverage_gap=gap,
            is_reached=is_reached,
            projected_12m=proj_12m,
            projected_24m=proj_24m
        ))

    return schemas.EmergencyFundOverview(
        lookback_months=num_months,
        monthly_essential_avg=round(monthly_essential_avg, 2),
        monthly_total_avg=round(monthly_total_avg, 2),
        recurring_essential_monthly=recurring_essential_monthly,
        current_liquid_assets=round(liquid_assets, 2),
        months_covered_essential=months_covered_essential,
        months_covered_total=months_covered_total,
        annual_inflation_rate=annual_inflation_rate,
        targets=targets,
        cash_balance=cash_balance,
        emergency_investments_total=emergency_investments_total,
        emergency_investments_count=emergency_investments_count,
        reserve_source=reserve_source,
    )

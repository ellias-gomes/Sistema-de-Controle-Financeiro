import calendar
from datetime import date, datetime, timedelta
from statistics import median
from typing import List, Dict, Any, Optional, Tuple
from sqlalchemy.orm import Session
from ..models import RecurringItem, RecurringSkip, Transaction, Category
from .categorizer import clean_bank_description, normalize_text, compute_similarity


def compute_equivalent_amounts(amount: float, frequency: str) -> Tuple[float, float]:
    """
    Returns (monthly_equivalent, annualized_amount) for a given recurring amount and frequency.
    """
    freq = (frequency or "MONTHLY").upper()
    val = float(amount or 0.0)
    if freq == "WEEKLY":
        return round(val * 4.3333, 2), round(val * 52.0, 2)
    elif freq == "BIWEEKLY":
        return round(val * 2.0, 2), round(val * 24.0, 2)
    elif freq == "YEARLY":
        return round(val / 12.0, 2), round(val, 2)
    else:  # MONTHLY
        return round(val, 2), round(val * 12.0, 2)


def _months_diff(ym_start: str, ym_target: str) -> int:
    y1, m1 = map(int, ym_start[:7].split("-"))
    y2, m2 = map(int, ym_target[:7].split("-"))
    return (y2 - y1) * 12 + (m2 - m1)


def generate_item_occurrences_for_month(
    item: RecurringItem,
    target_month: str
) -> List[Dict[str, Any]]:
    """
    Generates expected occurrence dicts ({ due_date, period, installment_number, installment_label })
    for a single RecurringItem in the given YYYY-MM month.
    """
    if not item.is_active:
        return []

    try:
        year, month = map(int, target_month.split("-"))
        last_day = calendar.monthrange(year, month)[1]
    except Exception:
        return []

    month_start_str = f"{year:04d}-{month:02d}-01"
    month_end_str = f"{year:04d}-{month:02d}-{last_day:02d}"

    start_date_str = item.start_date or month_start_str
    start_ym = start_date_str[:7]

    if target_month < start_ym:
        return []
    if item.end_date and target_month > item.end_date[:7]:
        return []

    m_diff = _months_diff(start_ym, target_month)
    installment_num = m_diff + 1 if item.total_installments else None
    if item.total_installments and item.total_installments > 0:
        if installment_num < 1 or installment_num > item.total_installments:
            return []

    installment_label = (
        f"{installment_num}/{item.total_installments}"
        if (installment_num and item.total_installments)
        else None
    )

    freq = (item.frequency or "MONTHLY").upper()
    default_day = 15
    if start_date_str and len(start_date_str) >= 10:
        try:
            default_day = int(start_date_str[8:10])
        except ValueError:
            default_day = 15

    occurrences = []

    if freq == "MONTHLY":
        desired_day = item.day_of_month or default_day
        actual_day = max(1, min(int(desired_day), last_day))
        due_date = f"{year:04d}-{month:02d}-{actual_day:02d}"
        if item.end_date and due_date > item.end_date:
            return []
        occurrences.append({
            "due_date": due_date,
            "period": target_month,
            "installment_number": installment_num,
            "installment_label": installment_label,
        })

    elif freq == "YEARLY":
        target_m = item.month_of_year
        if not target_m and len(start_date_str) >= 7:
            try:
                target_m = int(start_date_str[5:7])
            except ValueError:
                target_m = 1
        if month != target_m:
            return []
        desired_day = item.day_of_month or default_day
        actual_day = max(1, min(int(desired_day), last_day))
        due_date = f"{year:04d}-{month:02d}-{actual_day:02d}"
        if item.end_date and due_date > item.end_date:
            return []
        occurrences.append({
            "due_date": due_date,
            "period": target_month,
            "installment_number": installment_num,
            "installment_label": installment_label,
        })

    elif freq == "BIWEEKLY":
        base_day = max(1, min(int(item.day_of_month or min(default_day, 15)), 15))
        second_day = min(base_day + 15, last_day)
        for idx, d in enumerate([base_day, second_day], start=1):
            due_date = f"{year:04d}-{month:02d}-{d:02d}"
            if due_date < start_date_str and target_month == start_ym:
                continue
            if item.end_date and due_date > item.end_date:
                continue
            occurrences.append({
                "due_date": due_date,
                "period": f"{target_month}-Q{idx}",
                "installment_number": installment_num,
                "installment_label": f"Quinzena {idx}",
            })

    elif freq == "WEEKLY":
        target_weekday = item.day_of_week if item.day_of_week is not None else 0
        for d in range(1, last_day + 1):
            dt = date(year, month, d)
            if dt.weekday() == target_weekday:
                due_date = dt.strftime("%Y-%m-%d")
                if due_date < start_date_str and target_month == start_ym:
                    continue
                if item.end_date and due_date > item.end_date:
                    continue
                occurrences.append({
                    "due_date": due_date,
                    "period": due_date,
                    "installment_number": None,
                    "installment_label": f"Semanal ({dt.strftime('%d/%m')})",
                })

    return occurrences


def get_month_occurrences(
    db: Session,
    target_month: str,
    include_paused: bool = False
) -> List[Dict[str, Any]]:
    """
    Computes all recurring occurrences for `target_month` (YYYY-MM), resolves their
    payment/skip status against `Transaction` and `RecurringSkip`, and optionally
    auto-creates due transactions when `auto_create_transaction=True`.
    """
    today = date.today()
    today_str = today.strftime("%Y-%m-%d")
    current_month_str = today.strftime("%Y-%m")
    soon_str = (today + timedelta(days=5)).strftime("%Y-%m-%d")

    query = db.query(RecurringItem)
    if not include_paused:
        query = query.filter(RecurringItem.is_active == True)
    items = query.order_by(RecurringItem.day_of_month.asc(), RecurringItem.id.asc()).all()

    # Load transactions linked to recurrences in this month
    linked_txs = (
        db.query(Transaction)
        .filter(
            Transaction.recurring_id.isnot(None),
            (Transaction.date.startswith(target_month)) | (Transaction.recurring_period.startswith(target_month))
        )
        .all()
    )
    tx_by_rec_period: Dict[Tuple[int, str], Transaction] = {}
    tx_by_rec_month: Dict[int, List[Transaction]] = {}
    for tx in linked_txs:
        if tx.recurring_period:
            tx_by_rec_period[(tx.recurring_id, tx.recurring_period)] = tx
        tx_by_rec_month.setdefault(tx.recurring_id, []).append(tx)

    # Load unlinked transactions in this month for fallback reconciliation
    unlinked_txs = (
        db.query(Transaction)
        .filter(
            Transaction.recurring_id.is_(None),
            Transaction.date.startswith(target_month),
        )
        .order_by(Transaction.date.asc(), Transaction.id.asc())
        .all()
    )
    claimed_unlinked_ids = set()
    items_by_id = {it.id: it for it in items}

    # Load skips for this month
    skips = (
        db.query(RecurringSkip)
        .filter(RecurringSkip.period.startswith(target_month))
        .all()
    )
    skip_by_rec_period: Dict[Tuple[int, str], RecurringSkip] = {
        (s.recurring_id, s.period): s for s in skips
    }

    results: List[Dict[str, Any]] = []
    auto_created_any = False

    for item in items:
        raw_occs = generate_item_occurrences_for_month(item, target_month)
        monthly_eq, annual_eq = compute_equivalent_amounts(item.amount, item.frequency)

        for occ in raw_occs:
            period = occ["period"]
            due_date = occ["due_date"]

            matched_tx = tx_by_rec_period.get((item.id, period))
            if not matched_tx and item.frequency in ("MONTHLY", "YEARLY"):
                month_txs = tx_by_rec_month.get(item.id, [])
                if month_txs:
                    matched_tx = month_txs[0]

            matched_skip = skip_by_rec_period.get((item.id, period))

            # Fallback reconciliation against existing unlinked transactions in the same month
            if not matched_tx and not matched_skip and unlinked_txs:
                candidate_occ = [{
                    "recurring_id": item.id,
                    "type": item.type,
                    "status": "UPCOMING",
                    "expected_amount": round(float(item.amount), 2),
                    "is_variable_amount": bool(item.is_variable_amount),
                    "due_date": due_date,
                    "period": period,
                }]
                for utx in unlinked_txs:
                    if utx.id in claimed_unlinked_ids or utx.type != item.type:
                        continue
                    if match_statement_tx_to_recurring(
                        utx.date,
                        utx.description,
                        float(utx.amount),
                        utx.type,
                        candidate_occ,
                        items_by_id,
                    ):
                        matched_tx = utx
                        claimed_unlinked_ids.add(utx.id)
                        break

            # Auto-create transaction if enabled, due date has arrived in current/past month, and not paid/skipped
            if (
                not matched_tx
                and not matched_skip
                and item.auto_create_transaction
                and due_date <= today_str
                and target_month <= current_month_str
            ):
                desc_text = item.description or item.title
                new_tx = Transaction(
                    description=desc_text,
                    normalized_description=clean_bank_description(desc_text),
                    amount=round(float(item.amount), 2),
                    date=due_date,
                    type=item.type,
                    sub_type=item.sub_type or "REGULAR",
                    category_id=item.category_id,
                    payment_method=item.payment_method or "PIX",
                    notes=f"Gerado automaticamente pela recorrência: {item.title}",
                    categorization_source="RECURRING",
                    categorization_confidence=1.0,
                    recurring_id=item.id,
                    recurring_period=period,
                )
                db.add(new_tx)
                db.flush()
                matched_tx = new_tx
                auto_created_any = True

            # Determine status
            if matched_tx:
                status = "PAID"
            elif matched_skip:
                status = "SKIPPED"
            elif due_date < today_str:
                status = "OVERDUE"
            elif due_date <= soon_str:
                status = "DUE_SOON"
            else:
                status = "UPCOMING"

            days_until_due = (datetime.strptime(due_date, "%Y-%m-%d").date() - today).days

            results.append({
                "recurring_id": item.id,
                "title": item.title,
                "description": item.description or item.title,
                "type": item.type,
                "sub_type": item.sub_type,
                "kind": item.kind,
                "frequency": item.frequency,
                "expected_amount": round(float(item.amount), 2),
                "actual_amount": round(float(matched_tx.amount), 2) if matched_tx else None,
                "is_variable_amount": bool(item.is_variable_amount),
                "payment_method": item.payment_method or "PIX",
                "due_date": due_date,
                "period": period,
                "days_until_due": days_until_due,
                "status": status,
                "transaction_id": matched_tx.id if matched_tx else None,
                "paid_date": matched_tx.date if matched_tx else None,
                "skip_reason": matched_skip.reason if matched_skip else None,
                "installment_label": occ["installment_label"],
                "category_id": item.category_id,
                "category_name": item.category.name if item.category else "Sem Categoria",
                "category_color": item.category.color if item.category else "#94A3B8",
                "category_icon": item.category.icon if item.category else "Repeat",
                "is_essential": bool(item.category.is_essential) if item.category else False,
                "monthly_equivalent": monthly_eq,
                "annualized_amount": annual_eq,
                "auto_create_transaction": bool(item.auto_create_transaction),
            })

    if auto_created_any:
        db.commit()

    results.sort(key=lambda x: (x["due_date"], x["title"]))
    return results


def get_recurrences_month_summary(db: Session, target_month: str) -> Dict[str, Any]:
    """
    Computes the full monthly recurring overview including KPIs and occurrences list.
    """
    occurrences = get_month_occurrences(db, target_month)

    # Also calculate monthly income (actual or recurring) for commitment rate
    month_income_txs = (
        db.query(Transaction)
        .filter(Transaction.type == "INCOME", Transaction.date.startswith(target_month))
        .all()
    )
    actual_month_income = sum(t.amount for t in month_income_txs)

    exp_occs = [o for o in occurrences if o["type"] == "EXPENSE" and o["status"] != "SKIPPED"]
    inc_occs = [o for o in occurrences if o["type"] == "INCOME" and o["status"] != "SKIPPED"]

    paid_expenses = round(
        sum((o["actual_amount"] if o["actual_amount"] is not None else o["expected_amount"]) for o in exp_occs if o["status"] == "PAID"),
        2
    )
    pending_expenses = round(
        sum(o["expected_amount"] for o in exp_occs if o["status"] in ("UPCOMING", "DUE_SOON", "OVERDUE")),
        2
    )
    total_fixed_expenses = round(paid_expenses + pending_expenses, 2)

    paid_income = round(
        sum((o["actual_amount"] if o["actual_amount"] is not None else o["expected_amount"]) for o in inc_occs if o["status"] == "PAID"),
        2
    )
    pending_income = round(
        sum(o["expected_amount"] for o in inc_occs if o["status"] in ("UPCOMING", "DUE_SOON", "OVERDUE")),
        2
    )
    total_fixed_income = round(paid_income + pending_income, 2)

    effective_income_base = max(actual_month_income, total_fixed_income, actual_month_income + pending_income)
    income_commitment_pct = (
        round((total_fixed_expenses / effective_income_base) * 100, 1)
        if effective_income_base > 0
        else 0.0
    )

    # Annualized active expense recurrences
    active_expense_items = (
        db.query(RecurringItem)
        .filter(RecurringItem.is_active == True, RecurringItem.type == "EXPENSE")
        .all()
    )
    annualized_total = round(
        sum(compute_equivalent_amounts(i.amount, i.frequency)[1] for i in active_expense_items),
        2
    )

    overdue_count = sum(1 for o in occurrences if o["status"] == "OVERDUE")
    due_soon_count = sum(1 for o in occurrences if o["status"] == "DUE_SOON")

    return {
        "month": target_month,
        "total_fixed_expenses": total_fixed_expenses,
        "paid_expenses": paid_expenses,
        "pending_expenses": pending_expenses,
        "total_fixed_income": total_fixed_income,
        "paid_income": paid_income,
        "pending_income": pending_income,
        "income_commitment_pct": income_commitment_pct,
        "annualized_expenses_total": annualized_total,
        "overdue_count": overdue_count,
        "due_soon_count": due_soon_count,
        "occurrences": occurrences,
    }


def match_statement_tx_to_recurring(
    tx_date: str,
    tx_desc: str,
    tx_amount: float,
    tx_type: str,
    unpaid_occurrences: List[Dict[str, Any]],
    recurring_items_by_id: Dict[int, RecurringItem]
) -> Optional[Dict[str, Any]]:
    """
    Checks if a parsed bank statement transaction matches an expected unpaid recurring occurrence.
    Prevents duplicate budgeting when importing statements.
    """
    clean_tx = clean_bank_description(tx_desc)
    norm_tx = normalize_text(tx_desc)
    if not tx_date or len(tx_date) < 10:
        return None

    try:
        dt_tx = datetime.strptime(tx_date[:10], "%Y-%m-%d").date()
    except ValueError:
        return None

    best_occ = None
    best_score = 0.0

    for occ in unpaid_occurrences:
        if occ["type"] != tx_type or occ["status"] in ("PAID", "SKIPPED"):
            continue

        item = recurring_items_by_id.get(occ["recurring_id"])
        if not item:
            continue

        # 1. Amount check
        expected_amt = occ["expected_amount"]
        if expected_amt <= 0:
            continue
        amt_diff_ratio = abs(tx_amount - expected_amt) / max(tx_amount, expected_amt)
        max_tolerance = 0.35 if occ["is_variable_amount"] else 0.08
        if amt_diff_ratio > max_tolerance and abs(tx_amount - expected_amt) > 2.50:
            continue

        # 2. Date proximity check
        try:
            dt_due = datetime.strptime(occ["due_date"], "%Y-%m-%d").date()
            days_diff = abs((dt_tx - dt_due).days)
        except ValueError:
            days_diff = 99

        if days_diff > 10:
            continue

        # 3. Text & keyword similarity check
        candidate_texts = [item.title, item.description or ""]
        if item.match_keywords:
            candidate_texts.extend([k.strip() for k in item.match_keywords.split(",") if k.strip()])

        text_sim = 0.0
        for cand in candidate_texts:
            if not cand:
                continue
            cand_clean = clean_bank_description(cand)
            cand_norm = normalize_text(cand)
            if cand_norm and cand_norm in norm_tx:
                text_sim = max(text_sim, 0.90)
            elif cand_clean:
                text_sim = max(text_sim, compute_similarity(clean_tx, cand_clean, tx_amount, expected_amt))

        # Combine text similarity + date proximity + exact amount bonus
        date_bonus = 0.12 if days_diff <= 2 else (0.06 if days_diff <= 5 else 0.0)
        amt_bonus = 0.12 if amt_diff_ratio <= 0.01 else 0.04
        total_score = text_sim + date_bonus + amt_bonus

        if text_sim >= 0.45 and total_score >= 0.65 and total_score > best_score:
            best_score = total_score
            best_occ = occ

    return best_occ


def find_matching_period_for_transaction(item: RecurringItem, tx_date: str) -> Optional[str]:
    """
    Finds the expected occurrence period of `item` in `tx_date`'s month that best matches `tx_date`.
    """
    if not tx_date or len(tx_date) < 7:
        return None
    tx_month = tx_date[:7]
    raw_occs = generate_item_occurrences_for_month(item, tx_month)
    if not raw_occs:
        return None
    if len(raw_occs) == 1:
        return raw_occs[0]["period"]
    try:
        dt_tx = datetime.strptime(tx_date[:10], "%Y-%m-%d").date()
    except ValueError:
        return raw_occs[0]["period"]
    best = min(
        raw_occs,
        key=lambda o: abs((dt_tx - datetime.strptime(o["due_date"], "%Y-%m-%d").date()).days),
    )
    return best["period"]


def reconcile_unlinked_transactions_for_item(
    db: Session,
    item: RecurringItem,
    source_transaction_id: Optional[int] = None,
) -> int:
    """
    Links the originating transaction (when converted from an existing transaction) and any
    matching unlinked transactions from `item.start_date`'s month onward to `item`, preventing
    the same income or expense from being counted twice (realized + pending recurring).
    """
    linked_count = 0
    claimed_periods = set()

    if source_transaction_id:
        src_tx = db.query(Transaction).filter(Transaction.id == source_transaction_id).first()
        if src_tx and src_tx.recurring_id is None and src_tx.type == item.type and src_tx.date:
            period = find_matching_period_for_transaction(item, src_tx.date)
            if period:
                src_tx.recurring_id = item.id
                src_tx.recurring_period = period
                claimed_periods.add(period)
                linked_count += 1

    start_ym = (item.start_date or "")[:7]
    if not start_ym or len(start_ym) < 7:
        return linked_count

    unlinked_query = db.query(Transaction).filter(
        Transaction.recurring_id.is_(None),
        Transaction.type == item.type,
        Transaction.date >= f"{start_ym}-01",
    )
    if item.end_date:
        unlinked_query = unlinked_query.filter(Transaction.date <= item.end_date)

    unlinked_txs = unlinked_query.order_by(Transaction.date.asc(), Transaction.id.asc()).all()
    if not unlinked_txs:
        return linked_count

    txs_by_month: Dict[str, List[Transaction]] = {}
    for utx in unlinked_txs:
        if utx.date and len(utx.date) >= 7:
            txs_by_month.setdefault(utx.date[:7], []).append(utx)

    items_by_id = {item.id: item}
    for ym, month_txs in txs_by_month.items():
        raw_occs = generate_item_occurrences_for_month(item, ym)
        unpaid_occs = [
            {
                "recurring_id": item.id,
                "type": item.type,
                "status": "UPCOMING",
                "expected_amount": round(float(item.amount), 2),
                "is_variable_amount": bool(item.is_variable_amount),
                "due_date": o["due_date"],
                "period": o["period"],
            }
            for o in raw_occs
            if o["period"] not in claimed_periods
        ]
        if not unpaid_occs:
            continue
        for utx in month_txs:
            matched = match_statement_tx_to_recurring(
                utx.date,
                utx.description,
                float(utx.amount),
                utx.type,
                unpaid_occs,
                items_by_id,
            )
            if matched:
                utx.recurring_id = item.id
                utx.recurring_period = matched["period"]
                claimed_periods.add(matched["period"])
                unpaid_occs = [o for o in unpaid_occs if o["period"] != matched["period"]]
                linked_count += 1
                if not unpaid_occs:
                    break

    return linked_count


def find_matching_unpaid_occurrence(
    db: Session,
    tx_date: str,
    tx_desc: str,
    tx_amount: float,
    tx_type: str,
) -> Optional[Tuple[int, str]]:
    """
    Read-only lookup to check whether a newly created manual transaction matches an unpaid
    recurring occurrence in the same month.
    """
    if not tx_date or len(tx_date) < 7:
        return None
    target_month = tx_date[:7]

    items = (
        db.query(RecurringItem)
        .filter(RecurringItem.is_active == True, RecurringItem.type == tx_type)
        .all()
    )
    if not items:
        return None

    linked_txs = (
        db.query(Transaction)
        .filter(
            Transaction.recurring_id.isnot(None),
            (Transaction.date.startswith(target_month)) | (Transaction.recurring_period.startswith(target_month)),
        )
        .all()
    )
    linked_pairs = {
        (t.recurring_id, t.recurring_period)
        for t in linked_txs
        if t.recurring_id and t.recurring_period
    }
    linked_rec_ids_in_month = {t.recurring_id for t in linked_txs if t.recurring_id}

    skips = (
        db.query(RecurringSkip)
        .filter(RecurringSkip.period.startswith(target_month))
        .all()
    )
    skipped_pairs = {(s.recurring_id, s.period) for s in skips}

    unpaid_occs: List[Dict[str, Any]] = []
    items_by_id: Dict[int, RecurringItem] = {}
    for item in items:
        items_by_id[item.id] = item
        for occ in generate_item_occurrences_for_month(item, target_month):
            period = occ["period"]
            if (item.id, period) in linked_pairs or (item.id, period) in skipped_pairs:
                continue
            if item.frequency in ("MONTHLY", "YEARLY") and item.id in linked_rec_ids_in_month:
                continue
            unpaid_occs.append({
                "recurring_id": item.id,
                "type": item.type,
                "status": "UPCOMING",
                "expected_amount": round(float(item.amount), 2),
                "is_variable_amount": bool(item.is_variable_amount),
                "due_date": occ["due_date"],
                "period": period,
            })

    if not unpaid_occs:
        return None

    matched = match_statement_tx_to_recurring(
        tx_date,
        tx_desc,
        tx_amount,
        tx_type,
        unpaid_occs,
        items_by_id,
    )
    if matched:
        return matched["recurring_id"], matched["period"]
    return None


def detect_recurring_candidates(db: Session) -> List[Dict[str, Any]]:
    """
    Analyzes historical transactions to suggest potential recurring expenses/incomes
    that haven't been registered as RecurringItem yet.
    """
    txs = (
        db.query(Transaction)
        .filter(Transaction.recurring_id.is_(None))
        .order_by(Transaction.date.desc())
        .limit(1500)
        .all()
    )

    existing_items = db.query(RecurringItem).all()
    existing_norms = [
        clean_bank_description(f"{i.title} {i.description or ''} {i.match_keywords or ''}")
        for i in existing_items
    ]

    groups: Dict[Tuple[str, str], List[Transaction]] = {}
    for tx in txs:
        clean = tx.normalized_description or clean_bank_description(tx.description)
        if not clean or len(clean) < 3:
            continue
        key = (clean, tx.type)
        groups.setdefault(key, []).append(tx)

    candidates = []
    for (clean_desc, tx_type), group_txs in groups.items():
        distinct_months = sorted({t.date[:7] for t in group_txs if t.date and len(t.date) >= 7})
        if len(distinct_months) < 2:
            continue

        # Skip if already registered in RecurringItem
        if any(compute_similarity(clean_desc, ex) >= 0.70 for ex in existing_norms if ex):
            continue

        # Check if amounts are relatively consistent (coefficient of variation or range)
        amounts = [t.amount for t in group_txs]
        avg_amt = sum(amounts) / len(amounts)
        if avg_amt <= 0:
            continue

        max_dev = max(abs(a - avg_amt) / avg_amt for a in amounts)
        if max_dev > 0.35:
            continue

        days = []
        for t in group_txs:
            try:
                days.append(int(t.date[8:10]))
            except ValueError:
                pass
        typical_day = int(round(median(days))) if days else 10

        sample_tx = group_txs[0]
        candidates.append({
            "suggested_title": sample_tx.description[:80],
            "normalized_description": clean_desc,
            "type": tx_type,
            "average_amount": round(avg_amt, 2),
            "is_variable_amount": max_dev > 0.05,
            "typical_day_of_month": typical_day,
            "occurrences_found": len(group_txs),
            "months_count": len(distinct_months),
            "category_id": sample_tx.category_id,
            "category_name": sample_tx.category.name if sample_tx.category else "Sem Categoria",
            "category_color": sample_tx.category.color if sample_tx.category else "#94A3B8",
            "payment_method": sample_tx.payment_method or "PIX",
        })

    candidates.sort(key=lambda x: (-x["months_count"], -x["average_amount"]))
    return candidates[:12]

use std::collections::{BTreeSet, HashMap, HashSet};

use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::{params, Connection};

use crate::db::{
    get_transaction_by_id, load_category_map, map_recurring_item, map_transaction, REC_COLS,
    TX_COLS,
};
use crate::error::AppResult;
use crate::models::{
    RecurringCandidate, RecurringItemOut, RecurringOccurrenceOut, RecurringSkip,
    RecurrencesMonthSummary, Transaction,
};
use crate::services::categorizer::{clean_bank_description, compute_similarity, normalize_text};
use crate::utils::{
    last_day_of_month, months_diff, parse_year_month, round1, round2, today_local, truncate_chars,
    utc_now_db,
};

#[derive(Debug, Clone)]
pub struct RawOccurrence {
    pub due_date: String,
    pub period: String,
    pub installment_number: Option<i64>,
    pub installment_label: Option<String>,
}

/// Returns `(monthly_equivalent, annualized_amount)` for a recurring amount and frequency.
pub fn compute_equivalent_amounts(amount: f64, frequency: &str) -> (f64, f64) {
    let freq = if frequency.is_empty() {
        "MONTHLY"
    } else {
        frequency
    };
    if freq.eq_ignore_ascii_case("WEEKLY") {
        (round2(amount * 4.3333), round2(amount * 52.0))
    } else if freq.eq_ignore_ascii_case("BIWEEKLY") {
        (round2(amount * 2.0), round2(amount * 24.0))
    } else if freq.eq_ignore_ascii_case("YEARLY") {
        (round2(amount / 12.0), round2(amount))
    } else {
        (round2(amount), round2(amount * 12.0))
    }
}

pub fn generate_item_occurrences_for_month(
    item: &RecurringItemOut,
    target_month: &str,
) -> Vec<RawOccurrence> {
    if !item.is_active {
        return Vec::new();
    }

    let Some((year, month)) = parse_year_month(target_month) else {
        return Vec::new();
    };
    let last_day = last_day_of_month(year, month);
    let month_start_str = format!("{:04}-{:02}-01", year, month);

    let start_date_str = if item.start_date.is_empty() {
        month_start_str.as_str()
    } else {
        item.start_date.as_str()
    };
    let start_ym = &start_date_str[..start_date_str.len().min(7)];

    if target_month < start_ym {
        return Vec::new();
    }
    if let Some(ref end_d) = item.end_date
        && !end_d.is_empty()
    {
        let end_ym = &end_d[..end_d.len().min(7)];
        if target_month > end_ym {
            return Vec::new();
        }
    }

    let m_diff = months_diff(start_ym, target_month).unwrap_or(0) as i64;
    let installment_num = if item.total_installments.is_some_and(|t| t > 0) {
        Some(m_diff + 1)
    } else {
        None
    };

    if let (Some(total), Some(num)) = (item.total_installments, installment_num)
        && total > 0
        && (num < 1 || num > total)
    {
        return Vec::new();
    }

    let installment_label = match (installment_num, item.total_installments) {
        (Some(num), Some(total)) if total > 0 => Some(format!("{}/{}", num, total)),
        _ => None,
    };

    let freq = item.frequency.to_uppercase();
    let default_day: i64 = if start_date_str.len() >= 10 {
        start_date_str[8..10].parse::<i64>().unwrap_or(15)
    } else {
        15
    };

    let mut occurrences = Vec::new();

    match freq.as_str() {
        "MONTHLY" => {
            let desired_day = item.day_of_month.filter(|d| *d > 0).unwrap_or(default_day);
            let actual_day = desired_day.clamp(1, last_day as i64) as u32;
            let due_date = format!("{:04}-{:02}-{:02}", year, month, actual_day);
            if let Some(ref end_d) = item.end_date
                && !end_d.is_empty()
                && due_date.as_str() > end_d.as_str()
            {
                return Vec::new();
            }
            occurrences.push(RawOccurrence {
                due_date,
                period: target_month.to_string(),
                installment_number: installment_num,
                installment_label,
            });
        }
        "YEARLY" => {
            let target_m = item.month_of_year.filter(|m| *m > 0).unwrap_or_else(|| {
                if start_date_str.len() >= 7 {
                    start_date_str[5..7].parse::<i64>().unwrap_or(1)
                } else {
                    1
                }
            });
            if month as i64 != target_m {
                return Vec::new();
            }
            let desired_day = item.day_of_month.filter(|d| *d > 0).unwrap_or(default_day);
            let actual_day = desired_day.clamp(1, last_day as i64) as u32;
            let due_date = format!("{:04}-{:02}-{:02}", year, month, actual_day);
            if let Some(ref end_d) = item.end_date
                && !end_d.is_empty()
                && due_date.as_str() > end_d.as_str()
            {
                return Vec::new();
            }
            occurrences.push(RawOccurrence {
                due_date,
                period: target_month.to_string(),
                installment_number: installment_num,
                installment_label,
            });
        }
        "BIWEEKLY" => {
            let base_raw = item
                .day_of_month
                .filter(|d| *d > 0)
                .unwrap_or_else(|| default_day.min(15));
            let base_day = base_raw.clamp(1, 15) as u32;
            let second_day = (base_day + 15).min(last_day);
            for (idx, d) in [base_day, second_day].into_iter().enumerate() {
                let q_num = idx + 1;
                let due_date = format!("{:04}-{:02}-{:02}", year, month, d);
                if target_month == start_ym && due_date.as_str() < start_date_str {
                    continue;
                }
                if let Some(ref end_d) = item.end_date
                    && !end_d.is_empty()
                    && due_date.as_str() > end_d.as_str()
                {
                    continue;
                }
                occurrences.push(RawOccurrence {
                    due_date,
                    period: format!("{}-Q{}", target_month, q_num),
                    installment_number: installment_num,
                    installment_label: Some(format!("Quinzena {}", q_num)),
                });
            }
        }
        "WEEKLY" => {
            let target_weekday = item.day_of_week.unwrap_or(0);
            for d in 1..=last_day {
                if let Some(dt) = NaiveDate::from_ymd_opt(year, month, d)
                    && dt.weekday().num_days_from_monday() as i64 == target_weekday
                {
                    let due_date = dt.format("%Y-%m-%d").to_string();
                    if target_month == start_ym && due_date.as_str() < start_date_str {
                        continue;
                    }
                    if let Some(ref end_d) = item.end_date
                        && !end_d.is_empty()
                        && due_date.as_str() > end_d.as_str()
                    {
                        continue;
                    }
                    occurrences.push(RawOccurrence {
                        due_date: due_date.clone(),
                        period: due_date,
                        installment_number: None,
                        installment_label: Some(format!("Semanal ({})", dt.format("%d/%m"))),
                    });
                }
            }
        }
        _ => {}
    }

    occurrences
}

pub fn get_month_occurrences(
    conn: &Connection,
    target_month: &str,
    include_paused: bool,
) -> AppResult<Vec<RecurringOccurrenceOut>> {
    let today = today_local();
    let today_str = today.format("%Y-%m-%d").to_string();
    let current_month_str = today.format("%Y-%m").to_string();
    let soon_str = (today + Duration::days(5)).format("%Y-%m-%d").to_string();

    let cat_map = load_category_map(conn)?;

    let mut items = Vec::new();
    {
        let sql = if include_paused {
            format!(
                "SELECT {} FROM recurring_items ORDER BY day_of_month ASC, id ASC",
                REC_COLS
            )
        } else {
            format!(
                "SELECT {} FROM recurring_items WHERE is_active = 1 ORDER BY day_of_month ASC, id ASC",
                REC_COLS
            )
        };
        let mut stmt = conn.prepare_cached(&sql)?;
        let rows = stmt.query_map([], |r| map_recurring_item(r, &cat_map))?;
        for r in rows {
            items.push(r?);
        }
    }

    // Load transactions linked to recurrences in this month
    let month_prefix = format!("{}%", target_month);
    let mut tx_by_rec_period: HashMap<(i64, String), Transaction> = HashMap::new();
    let mut tx_by_rec_month: HashMap<i64, Vec<Transaction>> = HashMap::new();
    {
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT {} FROM transactions
             WHERE recurring_id IS NOT NULL
               AND (date LIKE ?1 OR recurring_period LIKE ?1)",
            TX_COLS
        ))?;
        let rows = stmt.query_map(params![month_prefix], |r| map_transaction(r, &cat_map))?;
        for r in rows {
            let tx = r?;
            if let Some(rec_id) = tx.recurring_id {
                if let Some(ref rp) = tx.recurring_period
                    && !rp.is_empty()
                {
                    tx_by_rec_period.insert((rec_id, rp.clone()), tx.clone());
                }
                tx_by_rec_month.entry(rec_id).or_default().push(tx);
            }
        }
    }

    // Load unlinked transactions in this month for fallback reconciliation
    let mut unlinked_txs: Vec<Transaction> = Vec::new();
    {
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT {} FROM transactions
             WHERE recurring_id IS NULL AND date LIKE ?1
             ORDER BY date ASC, id ASC",
            TX_COLS
        ))?;
        let rows = stmt.query_map(params![month_prefix], |r| map_transaction(r, &cat_map))?;
        for r in rows {
            unlinked_txs.push(r?);
        }
    }
    let mut claimed_unlinked_ids: HashSet<i64> = HashSet::new();
    let items_by_id: HashMap<i64, RecurringItemOut> =
        items.iter().map(|it| (it.id, it.clone())).collect();

    // Load skips for this month
    let mut skip_by_rec_period: HashMap<(i64, String), RecurringSkip> = HashMap::new();
    {
        let mut stmt = conn.prepare_cached(
            "SELECT id, recurring_id, period, reason FROM recurring_skips WHERE period LIKE ?1",
        )?;
        let rows = stmt.query_map(params![month_prefix], |r| {
            Ok(RecurringSkip {
                id: r.get(0)?,
                recurring_id: r.get(1)?,
                period: r.get(2)?,
                reason: r.get(3)?,
            })
        })?;
        for r in rows {
            let skip = r?;
            skip_by_rec_period.insert((skip.recurring_id, skip.period.clone()), skip);
        }
    }

    let mut results = Vec::new();

    for item in &items {
        let raw_occs = generate_item_occurrences_for_month(item, target_month);
        let (monthly_eq, annual_eq) = compute_equivalent_amounts(item.amount, &item.frequency);

        for occ in raw_occs {
            let period = occ.period;
            let due_date = occ.due_date;

            let mut matched_tx = tx_by_rec_period.get(&(item.id, period.clone())).cloned();
            if matched_tx.is_none()
                && (item.frequency == "MONTHLY" || item.frequency == "YEARLY")
                && let Some(list) = tx_by_rec_month.get(&item.id)
                && let Some(first) = list.first()
            {
                matched_tx = Some(first.clone());
            }

            let matched_skip = skip_by_rec_period.get(&(item.id, period.clone()));

            // Fallback reconciliation against existing unlinked transactions in the same month
            if matched_tx.is_none() && matched_skip.is_none() && !unlinked_txs.is_empty() {
                let candidate_occ = [make_candidate_occ(item, &due_date, &period)];
                for utx in &unlinked_txs {
                    if claimed_unlinked_ids.contains(&utx.id) || utx.tx_type != item.rec_type {
                        continue;
                    }
                    if match_statement_tx_to_recurring(
                        &utx.date,
                        &utx.description,
                        utx.amount,
                        &utx.tx_type,
                        &candidate_occ,
                        &items_by_id,
                    )
                    .is_some()
                    {
                        matched_tx = Some(utx.clone());
                        claimed_unlinked_ids.insert(utx.id);
                        break;
                    }
                }
            }

            // Auto-create transaction when enabled and due date has arrived
            if matched_tx.is_none()
                && matched_skip.is_none()
                && item.auto_create_transaction
                && due_date.as_str() <= today_str.as_str()
                && target_month <= current_month_str.as_str()
            {
                let desc_text = item
                    .description
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&item.title);
                let norm_desc = clean_bank_description(desc_text);
                let amt = round2(item.amount);
                let sub_type = if item.sub_type.is_empty() {
                    "REGULAR"
                } else {
                    &item.sub_type
                };
                let pay_method = item
                    .payment_method
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("PIX");
                let notes = format!("Gerado automaticamente pela recorrência: {}", item.title);
                let now = utc_now_db();

                conn.execute(
                    "INSERT INTO transactions
                     (description, normalized_description, amount, date, type, sub_type, category_id,
                      payment_method, notes, categorization_source, categorization_confidence,
                      recurring_id, recurring_period, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'RECURRING', 1.0, ?10, ?11, ?12)",
                    params![
                        desc_text,
                        norm_desc,
                        amt,
                        due_date,
                        item.rec_type,
                        sub_type,
                        item.category_id,
                        pay_method,
                        notes,
                        item.id,
                        period,
                        now
                    ],
                )?;
                let new_id = conn.last_insert_rowid();
                matched_tx = Some(Transaction {
                    id: new_id,
                    description: desc_text.to_string(),
                    normalized_description: Some(norm_desc),
                    external_id: None,
                    amount: amt,
                    date: due_date.clone(),
                    tx_type: item.rec_type.clone(),
                    sub_type: sub_type.to_string(),
                    category_id: item.category_id,
                    payment_method: Some(pay_method.to_string()),
                    notes: Some(notes),
                    categorization_source: Some("RECURRING".to_string()),
                    categorization_confidence: Some(1.0),
                    recurring_id: Some(item.id),
                    recurring_period: Some(period.clone()),
                    created_at: Some(now),
                    category: item.category.clone(),
                });
            }

            let status = if matched_tx.is_some() {
                "PAID"
            } else if matched_skip.is_some() {
                "SKIPPED"
            } else if due_date.as_str() < today_str.as_str() {
                "OVERDUE"
            } else if due_date.as_str() <= soon_str.as_str() {
                "DUE_SOON"
            } else {
                "UPCOMING"
            };

            let days_until_due = NaiveDate::parse_from_str(&due_date, "%Y-%m-%d")
                .map(|d| (d - today).num_days())
                .unwrap_or(0);

            let (cat_name, cat_color, cat_icon, is_essential) = match &item.category {
                Some(c) => (
                    c.name.clone(),
                    c.color.clone(),
                    c.icon.clone(),
                    c.is_essential,
                ),
                None => (
                    "Sem Categoria".to_string(),
                    "#94A3B8".to_string(),
                    "Repeat".to_string(),
                    false,
                ),
            };

            results.push(RecurringOccurrenceOut {
                recurring_id: item.id,
                title: item.title.clone(),
                description: item
                    .description
                    .clone()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| item.title.clone()),
                rec_type: item.rec_type.clone(),
                sub_type: item.sub_type.clone(),
                kind: item.kind.clone(),
                frequency: item.frequency.clone(),
                expected_amount: round2(item.amount),
                actual_amount: matched_tx.as_ref().map(|t| round2(t.amount)),
                is_variable_amount: item.is_variable_amount,
                payment_method: item
                    .payment_method
                    .clone()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "PIX".to_string()),
                due_date,
                period,
                days_until_due,
                status: status.to_string(),
                transaction_id: matched_tx.as_ref().map(|t| t.id),
                paid_date: matched_tx.as_ref().map(|t| t.date.clone()),
                skip_reason: matched_skip.and_then(|s| s.reason.clone()),
                installment_label: occ.installment_label,
                category_id: item.category_id,
                category_name: cat_name,
                category_color: cat_color,
                category_icon: cat_icon,
                is_essential,
                monthly_equivalent: monthly_eq,
                annualized_amount: annual_eq,
                auto_create_transaction: item.auto_create_transaction,
            });
        }
    }

    results.sort_by(|a, b| {
        a.due_date
            .cmp(&b.due_date)
            .then_with(|| a.title.cmp(&b.title))
    });
    Ok(results)
}

pub fn get_recurrences_month_summary(
    conn: &Connection,
    target_month: &str,
) -> AppResult<RecurrencesMonthSummary> {
    let occurrences = get_month_occurrences(conn, target_month, false)?;

    let month_prefix = format!("{}%", target_month);
    let actual_month_income: f64 = conn.query_row(
        "SELECT COALESCE(SUM(amount), 0.0) FROM transactions WHERE type = 'INCOME' AND date LIKE ?1",
        params![month_prefix],
        |r| r.get(0),
    )?;

    let mut paid_expenses = 0.0;
    let mut pending_expenses = 0.0;
    let mut paid_income = 0.0;
    let mut pending_income = 0.0;
    let mut overdue_count = 0usize;
    let mut due_soon_count = 0usize;

    for o in &occurrences {
        if o.status == "OVERDUE" {
            overdue_count += 1;
        } else if o.status == "DUE_SOON" {
            due_soon_count += 1;
        }
        if o.status == "SKIPPED" {
            continue;
        }
        if o.rec_type == "EXPENSE" {
            if o.status == "PAID" {
                paid_expenses += o.actual_amount.unwrap_or(o.expected_amount);
            } else {
                pending_expenses += o.expected_amount;
            }
        } else if o.rec_type == "INCOME" {
            if o.status == "PAID" {
                paid_income += o.actual_amount.unwrap_or(o.expected_amount);
            } else {
                pending_income += o.expected_amount;
            }
        }
    }

    paid_expenses = round2(paid_expenses);
    pending_expenses = round2(pending_expenses);
    let total_fixed_expenses = round2(paid_expenses + pending_expenses);

    paid_income = round2(paid_income);
    pending_income = round2(pending_income);
    let total_fixed_income = round2(paid_income + pending_income);

    let effective_income_base = actual_month_income
        .max(total_fixed_income)
        .max(actual_month_income + pending_income);
    let income_commitment_pct = if effective_income_base > 0.0 {
        round1((total_fixed_expenses / effective_income_base) * 100.0)
    } else {
        0.0
    };

    let annualized_expenses_total = {
        let mut stmt = conn.prepare_cached(
            "SELECT amount, frequency FROM recurring_items WHERE is_active = 1 AND type = 'EXPENSE'",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, String>(1)?)))?;
        let mut sum = 0.0;
        for row in rows {
            let (amt, freq) = row?;
            sum += compute_equivalent_amounts(amt, &freq).1;
        }
        round2(sum)
    };

    Ok(RecurrencesMonthSummary {
        month: target_month.to_string(),
        total_fixed_expenses,
        paid_expenses,
        pending_expenses,
        total_fixed_income,
        paid_income,
        pending_income,
        income_commitment_pct,
        annualized_expenses_total,
        overdue_count,
        due_soon_count,
        occurrences,
    })
}

pub fn match_statement_tx_to_recurring<'a>(
    tx_date: &str,
    tx_desc: &str,
    tx_amount: f64,
    tx_type: &str,
    unpaid_occurrences: &'a [RecurringOccurrenceOut],
    recurring_items_by_id: &HashMap<i64, RecurringItemOut>,
) -> Option<&'a RecurringOccurrenceOut> {
    if tx_date.len() < 10 {
        return None;
    }
    let dt_tx = NaiveDate::parse_from_str(&tx_date[..10], "%Y-%m-%d").ok()?;
    let clean_tx = clean_bank_description(tx_desc);
    let norm_tx = normalize_text(tx_desc);

    let mut best_occ: Option<&'a RecurringOccurrenceOut> = None;
    let mut best_score = 0.0f64;

    for occ in unpaid_occurrences {
        if occ.rec_type != tx_type || occ.status == "PAID" || occ.status == "SKIPPED" {
            continue;
        }
        let Some(item) = recurring_items_by_id.get(&occ.recurring_id) else {
            continue;
        };

        let expected_amt = occ.expected_amount;
        if expected_amt <= 0.0 {
            continue;
        }

        let amt_diff_ratio = (tx_amount - expected_amt).abs() / tx_amount.max(expected_amt);
        let max_tolerance = if occ.is_variable_amount { 0.35 } else { 0.08 };
        if amt_diff_ratio > max_tolerance && (tx_amount - expected_amt).abs() > 2.50 {
            continue;
        }

        let days_diff = NaiveDate::parse_from_str(&occ.due_date, "%Y-%m-%d")
            .map(|dt_due| (dt_tx - dt_due).num_days().abs())
            .unwrap_or(99);
        if days_diff > 10 {
            continue;
        }

        let mut candidate_texts: Vec<&str> = vec![&item.title];
        if let Some(ref d) = item.description
            && !d.is_empty()
        {
            candidate_texts.push(d);
        }
        if let Some(ref kw) = item.match_keywords {
            for part in kw.split(',') {
                let trimmed = part.trim();
                if !trimmed.is_empty() {
                    candidate_texts.push(trimmed);
                }
            }
        }

        let mut text_sim = 0.0f64;
        for cand in candidate_texts {
            if cand.is_empty() {
                continue;
            }
            let cand_norm = normalize_text(cand);
            if !cand_norm.is_empty() && norm_tx.contains(&cand_norm) {
                text_sim = text_sim.max(0.90);
            } else {
                let cand_clean = clean_bank_description(cand);
                if !cand_clean.is_empty() {
                    text_sim = text_sim.max(compute_similarity(
                        &clean_tx,
                        &cand_clean,
                        Some(tx_amount),
                        Some(expected_amt),
                    ));
                }
            }
        }

        let date_bonus = if days_diff <= 2 {
            0.12
        } else if days_diff <= 5 {
            0.06
        } else {
            0.0
        };
        let amt_bonus = if amt_diff_ratio <= 0.01 { 0.12 } else { 0.04 };
        let total_score = text_sim + date_bonus + amt_bonus;

        if text_sim >= 0.45 && total_score >= 0.65 && total_score > best_score {
            best_score = total_score;
            best_occ = Some(occ);
        }
    }

    best_occ
}

fn make_candidate_occ(
    item: &RecurringItemOut,
    due_date: &str,
    period: &str,
) -> RecurringOccurrenceOut {
    RecurringOccurrenceOut {
        recurring_id: item.id,
        title: item.title.clone(),
        description: item
            .description
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| item.title.clone()),
        rec_type: item.rec_type.clone(),
        sub_type: item.sub_type.clone(),
        kind: item.kind.clone(),
        frequency: item.frequency.clone(),
        expected_amount: round2(item.amount),
        actual_amount: None,
        is_variable_amount: item.is_variable_amount,
        payment_method: item
            .payment_method
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "PIX".to_string()),
        due_date: due_date.to_string(),
        period: period.to_string(),
        days_until_due: 0,
        status: "UPCOMING".to_string(),
        transaction_id: None,
        paid_date: None,
        skip_reason: None,
        installment_label: None,
        category_id: item.category_id,
        category_name: String::new(),
        category_color: String::new(),
        category_icon: String::new(),
        is_essential: false,
        monthly_equivalent: 0.0,
        annualized_amount: 0.0,
        auto_create_transaction: item.auto_create_transaction,
    }
}

pub fn find_matching_period_for_transaction(
    item: &RecurringItemOut,
    tx_date: &str,
) -> Option<String> {
    if tx_date.len() < 7 {
        return None;
    }
    let tx_month = &tx_date[..7];
    let raw_occs = generate_item_occurrences_for_month(item, tx_month);
    if raw_occs.is_empty() {
        return None;
    }
    if raw_occs.len() == 1 {
        return Some(raw_occs[0].period.clone());
    }
    let Some(dt_tx) = (tx_date.len() >= 10)
        .then(|| NaiveDate::parse_from_str(&tx_date[..10], "%Y-%m-%d").ok())
        .flatten()
    else {
        return Some(raw_occs[0].period.clone());
    };
    raw_occs
        .into_iter()
        .min_by_key(|o| {
            NaiveDate::parse_from_str(&o.due_date, "%Y-%m-%d")
                .map(|dt_due| (dt_tx - dt_due).num_days().abs())
                .unwrap_or(999)
        })
        .map(|o| o.period)
}

pub fn reconcile_unlinked_transactions_for_item(
    conn: &Connection,
    item: &RecurringItemOut,
    source_transaction_id: Option<i64>,
) -> AppResult<usize> {
    let mut linked_count = 0usize;
    let mut claimed_periods: HashSet<String> = HashSet::new();

    if let Some(src_id) = source_transaction_id
        && let Some(src_tx) = get_transaction_by_id(conn, src_id)?
        && src_tx.recurring_id.is_none()
        && src_tx.tx_type == item.rec_type
        && let Some(period) = find_matching_period_for_transaction(item, &src_tx.date)
    {
        conn.execute(
            "UPDATE transactions SET recurring_id = ?1, recurring_period = ?2 WHERE id = ?3",
            params![item.id, period, src_tx.id],
        )?;
        claimed_periods.insert(period);
        linked_count += 1;
    }

    if item.start_date.len() < 7 {
        return Ok(linked_count);
    }
    let start_ym = &item.start_date[..7];
    let start_floor = format!("{}-01", start_ym);
    let cat_map = load_category_map(conn)?;

    let mut unlinked_txs: Vec<Transaction> = Vec::new();
    {
        let mut sql = format!(
            "SELECT {} FROM transactions
             WHERE recurring_id IS NULL AND type = ?1 AND date >= ?2",
            TX_COLS
        );
        let mut bind_params: Vec<rusqlite::types::Value> =
            vec![item.rec_type.clone().into(), start_floor.into()];
        if let Some(ref end_d) = item.end_date
            && !end_d.is_empty()
        {
            bind_params.push(end_d.clone().into());
            sql.push_str(&format!(" AND date <= ?{}", bind_params.len()));
        }
        sql.push_str(" ORDER BY date ASC, id ASC");

        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(bind_params.iter()), |r| {
            map_transaction(r, &cat_map)
        })?;
        for r in rows {
            unlinked_txs.push(r?);
        }
    }

    if unlinked_txs.is_empty() {
        return Ok(linked_count);
    }

    let mut txs_by_month: HashMap<String, Vec<Transaction>> = HashMap::new();
    for utx in unlinked_txs {
        if utx.date.len() >= 7 {
            txs_by_month
                .entry(utx.date[..7].to_string())
                .or_default()
                .push(utx);
        }
    }

    let mut items_by_id: HashMap<i64, RecurringItemOut> = HashMap::new();
    items_by_id.insert(item.id, item.clone());

    for (ym, month_txs) in txs_by_month {
        let raw_occs = generate_item_occurrences_for_month(item, &ym);
        let mut unpaid_occs: Vec<RecurringOccurrenceOut> = raw_occs
            .iter()
            .filter(|o| !claimed_periods.contains(&o.period))
            .map(|o| make_candidate_occ(item, &o.due_date, &o.period))
            .collect();
        if unpaid_occs.is_empty() {
            continue;
        }

        for utx in &month_txs {
            let matched_period = match_statement_tx_to_recurring(
                &utx.date,
                &utx.description,
                utx.amount,
                &utx.tx_type,
                &unpaid_occs,
                &items_by_id,
            )
            .map(|m| m.period.clone());

            if let Some(period) = matched_period {
                conn.execute(
                    "UPDATE transactions SET recurring_id = ?1, recurring_period = ?2 WHERE id = ?3",
                    params![item.id, period, utx.id],
                )?;
                claimed_periods.insert(period.clone());
                unpaid_occs.retain(|o| o.period != period);
                linked_count += 1;
                if unpaid_occs.is_empty() {
                    break;
                }
            }
        }
    }

    Ok(linked_count)
}

pub fn find_matching_unpaid_occurrence(
    conn: &Connection,
    tx_date: &str,
    tx_desc: &str,
    tx_amount: f64,
    tx_type: &str,
) -> AppResult<Option<(i64, String)>> {
    if tx_date.len() < 7 {
        return Ok(None);
    }
    let target_month = &tx_date[..7];
    let cat_map = load_category_map(conn)?;

    let mut items: Vec<RecurringItemOut> = Vec::new();
    {
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT {} FROM recurring_items WHERE is_active = 1 AND type = ?1",
            REC_COLS
        ))?;
        let rows = stmt.query_map(params![tx_type], |r| map_recurring_item(r, &cat_map))?;
        for r in rows {
            items.push(r?);
        }
    }
    if items.is_empty() {
        return Ok(None);
    }

    let month_prefix = format!("{}%", target_month);
    let mut linked_pairs: HashSet<(i64, String)> = HashSet::new();
    let mut linked_rec_ids_in_month: HashSet<i64> = HashSet::new();
    {
        let mut stmt = conn.prepare_cached(
            "SELECT recurring_id, recurring_period FROM transactions
             WHERE recurring_id IS NOT NULL
               AND (date LIKE ?1 OR recurring_period LIKE ?1)",
        )?;
        let rows = stmt.query_map(params![month_prefix], |r| {
            Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<String>>(1)?))
        })?;
        for r in rows {
            let (rec_id_opt, period_opt) = r?;
            if let Some(rec_id) = rec_id_opt {
                linked_rec_ids_in_month.insert(rec_id);
                if let Some(p) = period_opt
                    && !p.is_empty()
                {
                    linked_pairs.insert((rec_id, p));
                }
            }
        }
    }

    let mut skipped_pairs: HashSet<(i64, String)> = HashSet::new();
    {
        let mut stmt = conn.prepare_cached(
            "SELECT recurring_id, period FROM recurring_skips WHERE period LIKE ?1",
        )?;
        let rows = stmt.query_map(params![month_prefix], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?;
        for r in rows {
            skipped_pairs.insert(r?);
        }
    }

    let mut unpaid_occs: Vec<RecurringOccurrenceOut> = Vec::new();
    let mut items_by_id: HashMap<i64, RecurringItemOut> = HashMap::new();
    for item in items {
        let raw_occs = generate_item_occurrences_for_month(&item, target_month);
        for occ in raw_occs {
            if linked_pairs.contains(&(item.id, occ.period.clone()))
                || skipped_pairs.contains(&(item.id, occ.period.clone()))
            {
                continue;
            }
            if (item.frequency == "MONTHLY" || item.frequency == "YEARLY")
                && linked_rec_ids_in_month.contains(&item.id)
            {
                continue;
            }
            unpaid_occs.push(make_candidate_occ(&item, &occ.due_date, &occ.period));
        }
        items_by_id.insert(item.id, item);
    }

    if unpaid_occs.is_empty() {
        return Ok(None);
    }

    let matched = match_statement_tx_to_recurring(
        tx_date,
        tx_desc,
        tx_amount,
        tx_type,
        &unpaid_occs,
        &items_by_id,
    )
    .map(|m| (m.recurring_id, m.period.clone()));

    Ok(matched)
}

pub fn detect_recurring_candidates(conn: &Connection) -> AppResult<Vec<RecurringCandidate>> {
    let cat_map = load_category_map(conn)?;

    let mut txs = Vec::new();
    {
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT {} FROM transactions WHERE recurring_id IS NULL ORDER BY date DESC LIMIT 1500",
            TX_COLS
        ))?;
        let rows = stmt.query_map([], |r| map_transaction(r, &cat_map))?;
        for r in rows {
            txs.push(r?);
        }
    }

    let mut existing_norms: Vec<String> = Vec::new();
    {
        let mut stmt = conn.prepare_cached(
            "SELECT title, description, match_keywords FROM recurring_items",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })?;
        for row in rows {
            let (title, desc, kw) = row?;
            let combined = format!(
                "{} {} {}",
                title,
                desc.as_deref().unwrap_or(""),
                kw.as_deref().unwrap_or("")
            );
            let norm = clean_bank_description(&combined);
            if !norm.is_empty() {
                existing_norms.push(norm);
            }
        }
    }

    let mut groups: HashMap<(String, String), Vec<Transaction>> = HashMap::new();
    for tx in txs {
        let clean = match &tx.normalized_description {
            Some(n) if !n.is_empty() => n.clone(),
            _ => clean_bank_description(&tx.description),
        };
        if clean.len() < 3 {
            continue;
        }
        groups.entry((clean, tx.tx_type.clone())).or_default().push(tx);
    }

    let mut candidates: Vec<RecurringCandidate> = Vec::new();

    for ((clean_desc, tx_type), group_txs) in groups {
        let distinct_months: BTreeSet<&str> = group_txs
            .iter()
            .filter_map(|t| (t.date.len() >= 7).then_some(&t.date[..7]))
            .collect();
        if distinct_months.len() < 2 {
            continue;
        }

        if existing_norms
            .iter()
            .any(|ex| compute_similarity(&clean_desc, ex, None, None) >= 0.70)
        {
            continue;
        }

        let avg_amt = group_txs.iter().map(|t| t.amount).sum::<f64>() / (group_txs.len() as f64);
        if avg_amt <= 0.0 {
            continue;
        }

        let max_dev = group_txs
            .iter()
            .map(|t| (t.amount - avg_amt).abs() / avg_amt)
            .fold(0.0f64, f64::max);
        if max_dev > 0.35 {
            continue;
        }

        let mut days: Vec<i64> = group_txs
            .iter()
            .filter_map(|t| (t.date.len() >= 10).then(|| t.date[8..10].parse::<i64>().ok())?)
            .collect();
        let typical_day = if days.is_empty() {
            10
        } else {
            days.sort_unstable();
            let mid = days.len() / 2;
            let med = if days.len() % 2 == 1 {
                days[mid] as f64
            } else {
                (days[mid - 1] + days[mid]) as f64 / 2.0
            };
            med.round_ties_even() as i64
        };

        let sample = &group_txs[0];
        let (cat_name, cat_color) = match &sample.category {
            Some(c) => (c.name.clone(), c.color.clone()),
            None => ("Sem Categoria".to_string(), "#94A3B8".to_string()),
        };

        candidates.push(RecurringCandidate {
            suggested_title: truncate_chars(&sample.description, 80),
            normalized_description: clean_desc,
            tx_type,
            average_amount: round2(avg_amt),
            is_variable_amount: max_dev > 0.05,
            typical_day_of_month: typical_day,
            occurrences_found: group_txs.len(),
            months_count: distinct_months.len(),
            category_id: sample.category_id,
            category_name: cat_name,
            category_color: cat_color,
            payment_method: sample
                .payment_method
                .clone()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "PIX".to_string()),
        });
    }

    candidates.sort_by(|a, b| {
        b.months_count.cmp(&a.months_count).then_with(|| {
            b.average_amount
                .partial_cmp(&a.average_amount)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    });
    candidates.truncate(12);
    Ok(candidates)
}

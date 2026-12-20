use std::collections::{BTreeMap, HashMap};

use chrono::Datelike;
use rusqlite::{params, Connection};

use crate::db::{
    load_all_categories, load_category_map, map_recurring_item, map_transaction, REC_COLS, TX_COLS,
};
use crate::error::AppResult;
use crate::models::{
    BudgetCategoryProgress, BudgetOverview, CategoryExpenseSummary, CategoryProjection,
    DashboardOverview, EmergencyFundOverview, EmergencyFundTarget, IncomeBreakdown,
    InflationProjectionReq, InflationProjectionResponse, MonthlySummaryItem, ProjectionMonth,
    Rule503020Breakdown,
};
use crate::services::recurrences::{
    compute_equivalent_amounts, get_month_occurrences, get_recurrences_month_summary,
};
use crate::utils::{
    add_months, current_month_str, format_month_label, parse_year_month, round1, round2, round4,
    today_local,
};

fn status_priority(status: &str) -> u8 {
    match status {
        "OVERDUE" => 0,
        "DUE_SOON" => 1,
        "UPCOMING" => 2,
        "PAID" => 3,
        "SKIPPED" => 4,
        _ => 9,
    }
}

// ==========================================
// DASHBOARD OVERVIEW
// ==========================================

pub fn get_dashboard_overview(
    conn: &Connection,
    target_month_opt: Option<&str>,
) -> AppResult<DashboardOverview> {
    let today = today_local();
    let target_month = match target_month_opt {
        Some(m) if !m.is_empty() => m.to_string(),
        _ => today.format("%Y-%m").to_string(),
    };

    let (ref_year, ref_month) =
        parse_year_month(&target_month).unwrap_or((today.year(), today.month()));
    let (prev_y, prev_m) = add_months(ref_year, ref_month, -1);
    let prev_month_str = format!("{:04}-{:02}", prev_y, prev_m);

    // 0. Reconcile recurrences first so auto-created entries or deduplicated placeholders
    //    are reflected immediately in balance, income, expense, and safe-to-spend totals.
    let rec_summary = get_recurrences_month_summary(conn, &target_month)?;

    let cat_map = load_category_map(conn)?;

    // 1. All-time balance in a single SQL aggregation
    let (all_income, all_expense): (f64, f64) = conn.query_row(
        "SELECT
            COALESCE(SUM(CASE WHEN type = 'INCOME' THEN amount ELSE 0.0 END), 0.0),
            COALESCE(SUM(CASE WHEN type = 'EXPENSE' THEN amount ELSE 0.0 END), 0.0)
         FROM transactions",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let total_balance = round2(all_income - all_expense);

    // 2. Month Income & breakdown in a single SQL aggregation
    let target_prefix = format!("{}%", target_month);
    let (month_income, inc_salary, inc_advance, inc_extra, inc_regular): (f64, f64, f64, f64, f64) =
        conn.query_row(
            "SELECT
                COALESCE(SUM(amount), 0.0),
                COALESCE(SUM(CASE WHEN sub_type = 'SALARY' THEN amount ELSE 0.0 END), 0.0),
                COALESCE(SUM(CASE WHEN sub_type = 'ADVANCE' THEN amount ELSE 0.0 END), 0.0),
                COALESCE(SUM(CASE WHEN sub_type = 'EXTRA' THEN amount ELSE 0.0 END), 0.0),
                COALESCE(SUM(CASE WHEN sub_type = 'REGULAR' THEN amount ELSE 0.0 END), 0.0)
             FROM transactions
             WHERE type = 'INCOME' AND date LIKE ?1",
            params![target_prefix],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )?;

    let income_breakdown = IncomeBreakdown {
        salary: round2(inc_salary),
        advance: round2(inc_advance),
        extra: round2(inc_extra),
        regular: round2(inc_regular),
    };

    // 3. Month Expenses & Category Breakdown
    struct CatAcc {
        category_id: Option<i64>,
        category_name: String,
        color: String,
        icon: String,
        total_amount: f64,
        is_essential: bool,
    }
    let mut month_expense = 0.0;
    let mut essential_expense_total = 0.0;
    let mut cat_totals: HashMap<String, CatAcc> = HashMap::new();
    {
        let mut stmt = conn.prepare_cached(
            "SELECT category_id, amount FROM transactions WHERE type = 'EXPENSE' AND date LIKE ?1",
        )?;
        let rows = stmt.query_map(params![target_prefix], |r| {
            Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, f64>(1)?))
        })?;
        for row in rows {
            let (cat_id, amount) = row?;
            month_expense += amount;
            let cat = cat_id.and_then(|cid| cat_map.get(&cid));
            let (cat_name, color, icon, is_ess) = match cat {
                Some(c) => (
                    c.name.clone(),
                    c.color.clone(),
                    c.icon.clone(),
                    c.is_essential,
                ),
                None => (
                    "Sem Categoria".to_string(),
                    "#94A3B8".to_string(),
                    "Tag".to_string(),
                    false,
                ),
            };
            if is_ess {
                essential_expense_total += amount;
            }
            cat_totals
                .entry(cat_name.clone())
                .and_modify(|acc| acc.total_amount += amount)
                .or_insert(CatAcc {
                    category_id: cat_id,
                    category_name: cat_name,
                    color,
                    icon,
                    total_amount: amount,
                    is_essential: is_ess,
                });
        }
    }
    let lifestyle_expense_total = month_expense - essential_expense_total;

    // 3b. Previous month income & expense in a single SQL query
    let prev_prefix = format!("{}%", prev_month_str);
    let (prev_income, prev_expense): (f64, f64) = conn.query_row(
        "SELECT
            COALESCE(SUM(CASE WHEN type = 'INCOME' THEN amount ELSE 0.0 END), 0.0),
            COALESCE(SUM(CASE WHEN type = 'EXPENSE' THEN amount ELSE 0.0 END), 0.0)
         FROM transactions
         WHERE date LIKE ?1",
        params![prev_prefix],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;

    let income_delta_pct = if prev_income > 0.0 {
        Some(round1(((month_income - prev_income) / prev_income) * 100.0))
    } else {
        None
    };
    let expense_delta_pct = if prev_expense > 0.0 {
        Some(round1(((month_expense - prev_expense) / prev_expense) * 100.0))
    } else {
        None
    };

    // 4. Month Net & Savings Rate
    let month_net = round2(month_income - month_expense);
    let savings_rate = if month_income > 0.0 {
        round1((month_net / month_income) * 100.0)
    } else {
        0.0
    };

    // 4b. Recurring Forecast & Safe-to-Spend
    let pending_rec_exp = rec_summary.pending_expenses;
    let pending_rec_inc = rec_summary.pending_income;
    let committed_rec_total = rec_summary.total_fixed_expenses;
    let fixed_commitment_rate = rec_summary.income_commitment_pct;

    let projected_month_net =
        round2((month_income + pending_rec_inc) - (month_expense + pending_rec_exp));
    let safe_to_spend = if (month_income + pending_rec_inc) > 0.0 {
        projected_month_net
    } else {
        round2(total_balance - pending_rec_exp)
    };

    let mut sorted_occs = rec_summary.occurrences;
    sorted_occs.sort_by(|a, b| {
        status_priority(&a.status)
            .cmp(&status_priority(&b.status))
            .then_with(|| a.due_date.cmp(&b.due_date))
    });
    sorted_occs.truncate(6);

    // 4c. 50 / 30 / 20 Breakdown
    let savings_amount = (month_income - month_expense).max(0.0);
    let has_flow = month_income > 0.0 || month_expense > 0.0;
    let base_for_503020 = if month_income > 0.0 {
        month_income
    } else if month_expense > 0.0 {
        month_expense
    } else {
        1.0
    };
    let rule_50_30_20 = Rule503020Breakdown {
        essential_amount: round2(essential_expense_total),
        essential_pct: if has_flow {
            round1((essential_expense_total / base_for_503020) * 100.0)
        } else {
            0.0
        },
        lifestyle_amount: round2(lifestyle_expense_total),
        lifestyle_pct: if has_flow {
            round1((lifestyle_expense_total / base_for_503020) * 100.0)
        } else {
            0.0
        },
        savings_amount: round2(savings_amount),
        savings_pct: if month_income > 0.0 {
            round1((savings_amount / month_income) * 100.0)
        } else {
            0.0
        },
    };

    // Uncategorized count
    let uncategorized_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM transactions WHERE category_id IS NULL",
        [],
        |r| r.get(0),
    )?;

    // 5. Categories Breakdown sorted descending by total_amount
    let mut cat_vec: Vec<CatAcc> = cat_totals.into_values().collect();
    cat_vec.sort_by(|a, b| {
        b.total_amount
            .partial_cmp(&a.total_amount)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let categories_breakdown: Vec<CategoryExpenseSummary> = cat_vec
        .into_iter()
        .map(|item| {
            let pct = if month_expense > 0.0 {
                round1((item.total_amount / month_expense) * 100.0)
            } else {
                0.0
            };
            CategoryExpenseSummary {
                category_id: item.category_id,
                category_name: item.category_name,
                color: item.color,
                icon: item.icon,
                total_amount: round2(item.total_amount),
                percentage: pct,
                is_essential: item.is_essential,
            }
        })
        .collect();

    // 6. Monthly Trend (last 6 months up to target_month) in ONE SQL GROUP BY query
    let mut trend_months: Vec<String> = Vec::with_capacity(6);
    for i in (0..=5).rev() {
        let (my, mm) = add_months(ref_year, ref_month, -i);
        trend_months.push(format!("{:04}-{:02}", my, mm));
    }
    let min_m = trend_months.first().cloned().unwrap_or_default();
    let max_m = trend_months.last().cloned().unwrap_or_default();

    let mut trend_map: HashMap<String, (f64, f64, f64, f64, f64)> = HashMap::new();
    {
        let mut stmt = conn.prepare_cached(
            "SELECT
                substr(date, 1, 7) AS ym,
                COALESCE(SUM(CASE WHEN type = 'INCOME' THEN amount ELSE 0.0 END), 0.0),
                COALESCE(SUM(CASE WHEN type = 'EXPENSE' THEN amount ELSE 0.0 END), 0.0),
                COALESCE(SUM(CASE WHEN type = 'INCOME' AND sub_type = 'SALARY' THEN amount ELSE 0.0 END), 0.0),
                COALESCE(SUM(CASE WHEN type = 'INCOME' AND sub_type = 'ADVANCE' THEN amount ELSE 0.0 END), 0.0),
                COALESCE(SUM(CASE WHEN type = 'INCOME' AND sub_type = 'EXTRA' THEN amount ELSE 0.0 END), 0.0)
             FROM transactions
             WHERE substr(date, 1, 7) >= ?1 AND substr(date, 1, 7) <= ?2
             GROUP BY ym",
        )?;
        let rows = stmt.query_map(params![min_m, max_m], |r| {
            Ok((
                r.get::<_, String>(0)?,
                (
                    r.get::<_, f64>(1)?,
                    r.get::<_, f64>(2)?,
                    r.get::<_, f64>(3)?,
                    r.get::<_, f64>(4)?,
                    r.get::<_, f64>(5)?,
                ),
            ))
        })?;
        for r in rows {
            let (ym, vals) = r?;
            trend_map.insert(ym, vals);
        }
    }

    let monthly_trend: Vec<MonthlySummaryItem> = trend_months
        .into_iter()
        .map(|m_str| {
            let (inc, exp, sal, adv, ext) = trend_map.get(&m_str).copied().unwrap_or_default();
            MonthlySummaryItem {
                month: m_str,
                income: round2(inc),
                expense: round2(exp),
                net: round2(inc - exp),
                salary: round2(sal),
                advance: round2(adv),
                extra: round2(ext),
            }
        })
        .collect();

    // 7. Recent transactions (last 8)
    let mut recent_transactions = Vec::with_capacity(8);
    {
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT {} FROM transactions ORDER BY date DESC, id DESC LIMIT 8",
            TX_COLS
        ))?;
        let rows = stmt.query_map([], |r| map_transaction(r, &cat_map))?;
        for r in rows {
            recent_transactions.push(r?);
        }
    }

    Ok(DashboardOverview {
        current_month: target_month,
        total_balance,
        month_income: round2(month_income),
        month_expense: round2(month_expense),
        month_net,
        savings_rate,
        income_breakdown,
        essential_expense_total: round2(essential_expense_total),
        lifestyle_expense_total: round2(lifestyle_expense_total),
        categories_breakdown,
        monthly_trend,
        recent_transactions,
        previous_month_income: round2(prev_income),
        previous_month_expense: round2(prev_expense),
        income_delta_pct,
        expense_delta_pct,
        pending_recurring_expenses: pending_rec_exp,
        pending_recurring_income: pending_rec_inc,
        committed_recurring_total: committed_rec_total,
        safe_to_spend,
        projected_month_net,
        fixed_commitment_rate,
        uncategorized_count,
        rule_50_30_20,
        upcoming_recurrences: sorted_occs,
    })
}

// ==========================================
// INFLATION PROJECTION ENGINE
// ==========================================

pub fn calculate_inflation_projection(
    conn: &Connection,
    req: &InflationProjectionReq,
) -> AppResult<InflationProjectionResponse> {
    let today = today_local();
    let annual_rate = req.annual_rate.clamp(0.0, 100.0);
    let months_ahead = req.months_ahead.clamp(1, 60) as usize;
    let lookback_months = req.lookback_months.clamp(0, 60);

    let monthly_effective_rate = if annual_rate > 0.0 {
        (1.0 + (annual_rate / 100.0)).powf(1.0 / 12.0) - 1.0
    } else {
        0.0
    };

    let mut distinct_months: Vec<String> = Vec::new();
    {
        let mut stmt = conn.prepare_cached(
            "SELECT DISTINCT substr(date, 1, 7) AS ym
             FROM transactions
             WHERE type = 'EXPENSE'
             ORDER BY ym DESC",
        )?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        for r in rows {
            distinct_months.push(r?);
        }
    }

    let current_month_str = today.format("%Y-%m").to_string();
    let mut mode = req
        .baseline_mode
        .clone()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if lookback_months == 1 {
                "latest_month".to_string()
            } else {
                "average_months".to_string()
            }
        });

    let target_months: Vec<String> = if req.custom_baseline.is_some_and(|v| v > 0.0) {
        mode = "custom".to_string();
        Vec::new()
    } else if mode == "selected_month"
        && let Some(ref sm) = req.selected_month
        && !sm.is_empty()
    {
        vec![sm.clone()]
    } else if mode == "latest_month" || (lookback_months == 1 && mode != "average_months") {
        mode = "latest_month".to_string();
        let mut candidates = distinct_months;
        if req.exclude_current_month
            && candidates.iter().any(|m| m == &current_month_str)
            && candidates.len() > 1
        {
            candidates.retain(|m| m != &current_month_str);
        }
        candidates.into_iter().take(1).collect()
    } else {
        mode = "average_months".to_string();
        let mut candidates = distinct_months;
        if req.exclude_current_month
            && candidates.iter().any(|m| m == &current_month_str)
            && candidates.len() > 1
        {
            candidates.retain(|m| m != &current_month_str);
        }
        if lookback_months == 0 {
            candidates
        } else {
            candidates
                .into_iter()
                .take(lookback_months.max(1) as usize)
                .collect()
        }
    };

    struct CatInfAcc {
        name: String,
        color: String,
        is_essential: bool,
        total: f64,
        monthly_sums: BTreeMap<String, f64>,
    }

    let mut cat_data: HashMap<String, CatInfAcc> = HashMap::new();
    let mut monthly_totals: BTreeMap<String, f64> =
        target_months.iter().map(|m| (m.clone(), 0.0)).collect();
    let mut total_past_expense = 0.0;
    let mut essential_past_expense = 0.0;
    let num_months = target_months.len().max(1) as f64;
    let cat_map = load_category_map(conn)?;

    let (baseline_total_avg, baseline_essential_avg) = if !target_months.is_empty() {
        let placeholders: Vec<String> = (1..=target_months.len())
            .map(|i| format!("?{}", i))
            .collect();
        let sql = format!(
            "SELECT date, amount, category_id FROM transactions
             WHERE type = 'EXPENSE' AND substr(date, 1, 7) IN ({})",
            placeholders.join(",")
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(target_months.iter()), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, f64>(1)?,
                r.get::<_, Option<i64>>(2)?,
            ))
        })?;

        for row in rows {
            let (tx_date, amount, cat_id) = row?;
            let tx_month = &tx_date[..tx_date.len().min(7)];
            let cat = cat_id.and_then(|cid| cat_map.get(&cid));
            let (c_name, c_color, c_essential) = match cat {
                Some(c) => (c.name.clone(), c.color.clone(), c.is_essential),
                None => ("Outros Gastos".to_string(), "#94A3B8".to_string(), false),
            };

            let entry = cat_data.entry(c_name.clone()).or_insert_with(|| CatInfAcc {
                name: c_name,
                color: c_color,
                is_essential: c_essential,
                total: 0.0,
                monthly_sums: target_months.iter().map(|m| (m.clone(), 0.0)).collect(),
            });

            if let Some(m_val) = entry.monthly_sums.get_mut(tx_month) {
                *m_val += amount;
            }
            entry.total += amount;
            total_past_expense += amount;
            if let Some(mt) = monthly_totals.get_mut(tx_month) {
                *mt += amount;
            }
            if c_essential {
                essential_past_expense += amount;
            }
        }

        (
            total_past_expense / num_months,
            essential_past_expense / num_months,
        )
    } else if mode == "custom" {
        let val = req.custom_baseline.unwrap_or(0.0);
        (val, val)
    } else {
        // Fallback to active recurring expense items
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT {} FROM recurring_items WHERE is_active = 1 AND type = 'EXPENSE'",
            REC_COLS
        ))?;
        let rows = stmt.query_map([], |r| map_recurring_item(r, &cat_map))?;
        let mut total_eq = 0.0;
        let mut ess_eq = 0.0;
        for r in rows {
            let rec = r?;
            let m_eq = compute_equivalent_amounts(rec.amount, &rec.frequency).0;
            total_eq += m_eq;
            let is_ess = rec
                .category
                .as_ref()
                .is_some_and(|c| c.is_essential)
                || rec.kind == "FIXED_BILL";
            if is_ess {
                ess_eq += m_eq;
            }
        }
        (total_eq, ess_eq)
    };

    let baseline_cost_used = if mode == "custom" || req.include_discretionary {
        baseline_total_avg
    } else {
        baseline_essential_avg
    };

    let mut projected_months = Vec::with_capacity(months_ahead);
    let mut total_extra_cost = 0.0;

    for m in 1..=months_ahead {
        let compound_factor = (1.0 + monthly_effective_rate).powi(m as i32);
        let (fy, fm) = add_months(today.year(), today.month(), m as i32);
        let month_label = format_month_label(fy, fm);

        let proj_essential = baseline_essential_avg * compound_factor;
        let proj_total = baseline_total_avg * compound_factor;

        let chosen_projected = if req.include_discretionary {
            proj_total
        } else {
            proj_essential
        };
        let extra_this_month = (chosen_projected - baseline_cost_used).max(0.0);
        total_extra_cost += extra_this_month;

        projected_months.push(ProjectionMonth {
            month_index: m,
            month_label,
            projected_essential_cost: round2(proj_essential),
            projected_total_cost: round2(proj_total),
            inflation_impact: round2(extra_this_month),
        });
    }

    let final_compound = (1.0 + monthly_effective_rate).powi(months_ahead as i32);
    let c_pct = round2((final_compound - 1.0) * 100.0);
    let mut categories_projections: Vec<CategoryProjection> = cat_data
        .into_values()
        .map(|cat| {
            let c_avg = cat.total / num_months;
            let c_final = c_avg * final_compound;
            let c_increase = c_final - c_avg;
            let rounded_sums: BTreeMap<String, f64> = cat
                .monthly_sums
                .into_iter()
                .map(|(k, v)| (k, round2(v)))
                .collect();
            CategoryProjection {
                category_name: cat.name,
                color: cat.color,
                is_essential: cat.is_essential,
                baseline_average: round2(c_avg),
                projected_final_cost: round2(c_final),
                increase_amount: round2(c_increase),
                increase_percentage: c_pct,
                total_period_amount: Some(round2(cat.total)),
                monthly_sums: Some(rounded_sums),
            }
        })
        .collect();

    categories_projections.sort_by(|a, b| {
        b.baseline_average
            .partial_cmp(&a.baseline_average)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let months_count = target_months.len();
    let months_analyzed = if !target_months.is_empty() {
        target_months
    } else if mode == "custom" {
        vec![format!("Manual (R$ {})", req.custom_baseline.unwrap_or(0.0))]
    } else {
        Vec::new()
    };

    let rounded_monthly_totals: BTreeMap<String, f64> = monthly_totals
        .into_iter()
        .map(|(k, v)| (k, round2(v)))
        .collect();

    Ok(InflationProjectionResponse {
        annual_rate,
        monthly_effective_rate: round4(monthly_effective_rate * 100.0),
        lookback_months,
        months_ahead,
        baseline_mode: mode,
        baseline_essential_avg: round2(baseline_essential_avg),
        baseline_total_avg: round2(baseline_total_avg),
        baseline_cost_used: round2(baseline_cost_used),
        months_analyzed,
        projected_months,
        categories_projections,
        total_extra_cost_period: round2(total_extra_cost),
        months_count,
        monthly_totals: rounded_monthly_totals,
    })
}

// ==========================================
// EMERGENCY FUND CALCULATOR
// ==========================================

pub fn calculate_emergency_fund(
    conn: &Connection,
    lookback_months: usize,
    annual_inflation_rate: f64,
    custom_liquid_assets: Option<f64>,
) -> AppResult<EmergencyFundOverview> {
    let (all_income, all_expense): (f64, f64) = conn.query_row(
        "SELECT
            COALESCE(SUM(CASE WHEN type = 'INCOME' THEN amount ELSE 0.0 END), 0.0),
            COALESCE(SUM(CASE WHEN type = 'EXPENSE' THEN amount ELSE 0.0 END), 0.0)
         FROM transactions",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let cash_balance = round2((all_income - all_expense).max(0.0));

    let (inv_buy_total, inv_sell_total, emergency_investments_count): (f64, f64, usize) = {
        let mut stmt = conn.prepare_cached(
            "SELECT operation_type, amount, current_value FROM investments WHERE is_emergency_fund = 1",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, f64>(1)?,
                r.get::<_, Option<f64>>(2)?,
            ))
        })?;
        let mut buys = 0.0f64;
        let mut sells = 0.0f64;
        let mut count = 0usize;
        for row in rows {
            let (op, amt, curr) = row?;
            if op.eq_ignore_ascii_case("BUY") {
                buys += curr.unwrap_or(amt);
                count += 1;
            } else if op.eq_ignore_ascii_case("SELL") {
                sells += amt;
            }
        }
        (buys, sells, count)
    };
    let emergency_investments_total = round2((inv_buy_total - inv_sell_total).max(0.0));

    let (liquid_assets, reserve_source) = if let Some(val) = custom_liquid_assets
        && val >= 0.0
    {
        (val, "custom".to_string())
    } else if emergency_investments_count > 0 {
        (emergency_investments_total, "investments".to_string())
    } else {
        (cash_balance, "cash".to_string())
    };

    let mut distinct_months: Vec<String> = Vec::new();
    {
        let mut stmt = conn.prepare_cached(
            "SELECT DISTINCT substr(date, 1, 7) AS ym
             FROM transactions
             WHERE type = 'EXPENSE'
             ORDER BY ym DESC",
        )?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        for r in rows {
            distinct_months.push(r?);
        }
    }

    let target_months: Vec<String> = if lookback_months > 0 {
        distinct_months.into_iter().take(lookback_months).collect()
    } else {
        distinct_months
    };
    let num_months = target_months.len().max(1);
    let cat_map = load_category_map(conn)?;

    let mut monthly_essential_avg = 0.0;
    let mut monthly_total_avg = 0.0;

    if !target_months.is_empty() {
        let placeholders: Vec<String> = (1..=target_months.len())
            .map(|i| format!("?{}", i))
            .collect();
        let sql = format!(
            "SELECT amount, category_id FROM transactions
             WHERE type = 'EXPENSE' AND substr(date, 1, 7) IN ({})",
            placeholders.join(",")
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(target_months.iter()), |r| {
            Ok((r.get::<_, f64>(0)?, r.get::<_, Option<i64>>(1)?))
        })?;
        let mut total_spent = 0.0;
        let mut essential_spent = 0.0;
        for row in rows {
            let (amt, cat_id) = row?;
            total_spent += amt;
            if cat_id
                .and_then(|cid| cat_map.get(&cid))
                .is_some_and(|c| c.is_essential)
            {
                essential_spent += amt;
            }
        }
        monthly_total_avg = total_spent / (num_months as f64);
        monthly_essential_avg = essential_spent / (num_months as f64);
    }

    // Active recurring essential commitments
    let (recurring_essential_monthly, recurring_total_monthly) = {
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT {} FROM recurring_items WHERE is_active = 1 AND type = 'EXPENSE'",
            REC_COLS
        ))?;
        let rows = stmt.query_map([], |r| map_recurring_item(r, &cat_map))?;
        let mut ess = 0.0;
        let mut tot = 0.0;
        for r in rows {
            let rec = r?;
            let m_eq = compute_equivalent_amounts(rec.amount, &rec.frequency).0;
            tot += m_eq;
            let is_ess = rec
                .category
                .as_ref()
                .is_some_and(|c| c.is_essential)
                || rec.kind == "FIXED_BILL";
            if is_ess {
                ess += m_eq;
            }
        }
        (round2(ess), round2(tot))
    };

    if monthly_essential_avg == 0.0 && recurring_essential_monthly > 0.0 {
        monthly_essential_avg = recurring_essential_monthly;
    }
    if monthly_total_avg == 0.0 && recurring_total_monthly > 0.0 {
        monthly_total_avg = recurring_total_monthly;
    }
    if monthly_essential_avg == 0.0 && monthly_total_avg > 0.0 {
        monthly_essential_avg = monthly_total_avg * 0.70;
    }

    let safe_essential = if monthly_essential_avg > 0.0 {
        monthly_essential_avg
    } else {
        1.0
    };
    let safe_total = if monthly_total_avg > 0.0 {
        monthly_total_avg
    } else {
        1.0
    };

    let months_covered_essential = if monthly_essential_avg > 0.0 {
        round1(liquid_assets / safe_essential)
    } else {
        0.0
    };
    let months_covered_total = if monthly_total_avg > 0.0 {
        round1(liquid_assets / safe_total)
    } else {
        0.0
    };

    let profiles: [(i64, &str); 3] = [
        (3, "3 Meses • Estabilidade (Servidor Público / CLT Estável)"),
        (6, "6 Meses • Padrão Ouro (Recomendado para CLT / Família)"),
        (12, "12 Meses • Alta Segurança (Autônomo / PJ / Empreendedor)"),
    ];

    let inf_factor_1y = 1.0 + (annual_inflation_rate / 100.0);
    let inf_factor_2y = inf_factor_1y.powi(2);

    let targets: Vec<EmergencyFundTarget> = profiles
        .into_iter()
        .map(|(months_count, label)| {
            let target_val = round2(monthly_essential_avg * (months_count as f64));
            let gap = round2(target_val - liquid_assets).max(0.0);
            EmergencyFundTarget {
                months: months_count,
                profile_label: label.to_string(),
                target_amount: target_val,
                coverage_gap: gap,
                is_reached: liquid_assets >= target_val,
                projected_12m: round2(target_val * inf_factor_1y),
                projected_24m: round2(target_val * inf_factor_2y),
            }
        })
        .collect();

    Ok(EmergencyFundOverview {
        lookback_months: num_months,
        monthly_essential_avg: round2(monthly_essential_avg),
        monthly_total_avg: round2(monthly_total_avg),
        current_liquid_assets: round2(liquid_assets),
        months_covered_essential,
        months_covered_total,
        annual_inflation_rate,
        targets,
        recurring_essential_monthly,
        cash_balance,
        emergency_investments_total,
        emergency_investments_count,
        reserve_source,
    })
}

// ==========================================
// BUDGETING SUMMARY
// ==========================================

pub fn get_budgets_summary(
    conn: &Connection,
    month_opt: Option<&str>,
) -> AppResult<BudgetOverview> {
    let month = match month_opt {
        Some(m) if !m.is_empty() => m.to_string(),
        _ => current_month_str(),
    };

    let categories = load_all_categories(conn, Some("EXPENSE"))?;

    // Load budget limits mapped by category_id
    let mut budgets_by_cat: HashMap<i64, f64> = HashMap::new();
    {
        let mut stmt = conn.prepare_cached(
            "SELECT category_id, monthly_limit FROM category_budgets",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?)))?;
        for r in rows {
            let (cid, lim) = r?;
            budgets_by_cat.insert(cid, lim);
        }
    }

    // Aggregate spent by category in a single SQL query
    let month_prefix = format!("{}%", month);
    let mut spent_by_cat: HashMap<i64, f64> = HashMap::new();
    {
        let mut stmt = conn.prepare_cached(
            "SELECT COALESCE(category_id, 0), COALESCE(SUM(amount), 0.0)
             FROM transactions
             WHERE date LIKE ?1 AND type = 'EXPENSE'
             GROUP BY COALESCE(category_id, 0)",
        )?;
        let rows = stmt.query_map(params![month_prefix], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?))
        })?;
        for r in rows {
            let (cid, sum) = r?;
            spent_by_cat.insert(cid, sum);
        }
    }

    let occurrences = get_month_occurrences(conn, &month, false)?;
    let mut pending_recurring_by_cat: HashMap<i64, f64> = HashMap::new();
    for occ in occurrences {
        if occ.rec_type == "EXPENSE"
            && matches!(occ.status.as_str(), "UPCOMING" | "DUE_SOON" | "OVERDUE")
        {
            let cid = occ.category_id.unwrap_or(0);
            *pending_recurring_by_cat.entry(cid).or_insert(0.0) += occ.expected_amount;
        }
    }

    let mut items = Vec::with_capacity(categories.len());
    let mut total_budgeted = 0.0;
    let mut total_spent_budgeted = 0.0;
    let mut total_committed_recurring = 0.0;
    let mut categories_with_budget = 0usize;
    let mut categories_exceeded = 0usize;
    let mut categories_warning = 0usize;

    for cat in categories {
        let limit = budgets_by_cat.get(&cat.id).copied().unwrap_or(0.0);
        let spent = round2(spent_by_cat.get(&cat.id).copied().unwrap_or(0.0));
        let pending_rec = round2(pending_recurring_by_cat.get(&cat.id).copied().unwrap_or(0.0));
        let projected_spent = round2(spent + pending_rec);
        let has_budget = limit > 0.0;

        let (remaining, pct, status) = if has_budget {
            total_budgeted += limit;
            total_spent_budgeted += spent;
            total_committed_recurring += pending_rec;
            categories_with_budget += 1;
            let rem = round2(limit - spent);
            let p = round1((spent / limit) * 100.0);
            let st = if spent >= limit {
                categories_exceeded += 1;
                "exceeded"
            } else if spent >= 0.8 * limit || projected_spent > limit {
                categories_warning += 1;
                "warning"
            } else {
                "ok"
            };
            (rem, p, st)
        } else {
            (0.0, 0.0, "no_budget")
        };

        items.push(BudgetCategoryProgress {
            category_id: cat.id,
            category_name: cat.name,
            category_type: cat.cat_type,
            color: if cat.color.is_empty() {
                "#6366F1".to_string()
            } else {
                cat.color
            },
            icon: if cat.icon.is_empty() {
                "Tag".to_string()
            } else {
                cat.icon
            },
            is_essential: cat.is_essential,
            monthly_limit: limit,
            current_spent: spent,
            committed_recurring: pending_rec,
            projected_spent,
            remaining_amount: remaining,
            percentage_used: pct,
            status: status.to_string(),
            is_budget_set: has_budget,
        });
    }

    items.sort_by(|a, b| {
        (!a.is_budget_set)
            .cmp(&(!b.is_budget_set))
            .then_with(|| {
                b.percentage_used
                    .partial_cmp(&a.percentage_used)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.category_name.cmp(&b.category_name))
    });

    let total_remaining_budgeted = round2(total_budgeted - total_spent_budgeted);
    let overall_percentage = if total_budgeted > 0.0 {
        round1((total_spent_budgeted / total_budgeted) * 100.0)
    } else {
        0.0
    };

    Ok(BudgetOverview {
        month,
        total_budgeted: round2(total_budgeted),
        total_spent_budgeted: round2(total_spent_budgeted),
        total_committed_recurring: round2(total_committed_recurring),
        total_remaining_budgeted,
        overall_percentage,
        categories_with_budget,
        categories_exceeded,
        categories_warning,
        items,
    })
}

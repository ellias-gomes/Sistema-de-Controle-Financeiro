use std::collections::HashMap;

use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};
use rusqlite::{params, types::Value as SqlValue};
use serde::Deserialize;

use crate::db::{get_investment_by_id, map_investment, INVESTMENT_COLS};
use crate::error::{AppError, AppResult};
use crate::models::{
    Investment, InvestmentClassAllocation, InvestmentCreateReq, InvestmentInstitutionAllocation,
    InvestmentUpdateReq, InvestmentsSummary,
};
use crate::routes::{parse_json, AppState};
use crate::serde_helpers::Patch;
use crate::utils::{is_valid_date_format, round1, round2, truncate_chars, utc_now_db};

const VALID_ASSET_CLASSES: &[&str] = &[
    "FIXED_INCOME",
    "STOCKS",
    "FIIS",
    "ETFS",
    "CRYPTO",
    "FUNDS",
    "OTHER",
];

const VALID_OPERATION_TYPES: &[&str] = &["BUY", "SELL", "DIVIDEND"];

#[derive(Debug, Deserialize)]
pub struct InvestmentListQuery {
    pub asset_class: Option<String>,
    pub operation_type: Option<String>,
    pub institution: Option<String>,
    pub month: Option<String>,
    pub search: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_investments).post(create_investment))
        .route("/summary", get(investments_summary))
        .route(
            "/{inv_id}",
            get(get_investment)
                .put(update_investment)
                .delete(delete_investment),
        )
}

fn validate_asset_class(raw: &str) -> AppResult<String> {
    let ac = if raw.trim().is_empty() {
        "FIXED_INCOME".to_string()
    } else {
        raw.trim().to_uppercase()
    };
    if !VALID_ASSET_CLASSES.contains(&ac.as_str()) {
        return Err(AppError::bad_request(
            "Classe de ativo inválida. Use: FIXED_INCOME, STOCKS, FIIS, ETFS, CRYPTO, FUNDS ou OTHER.",
        ));
    }
    Ok(ac)
}

fn validate_operation_type(raw: &str) -> AppResult<String> {
    let op = if raw.trim().is_empty() {
        "BUY".to_string()
    } else {
        raw.trim().to_uppercase()
    };
    if !VALID_OPERATION_TYPES.contains(&op.as_str()) {
        return Err(AppError::bad_request(
            "Tipo de operação inválido. Use: BUY, SELL ou DIVIDEND.",
        ));
    }
    Ok(op)
}

fn clean_opt(opt: Option<String>, max_len: usize) -> Option<String> {
    opt.and_then(|s| {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(truncate_chars(trimmed, max_len))
        }
    })
}

async fn list_investments(
    State(state): State<AppState>,
    Query(q): Query<InvestmentListQuery>,
) -> AppResult<Json<Vec<Investment>>> {
    let asset_class = q
        .asset_class
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_uppercase());
    let operation_type = q
        .operation_type
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_uppercase());
    let institution = q
        .institution
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_lowercase());
    let month = q.month.filter(|s| !s.trim().is_empty());
    let search = q
        .search
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_lowercase());

    let items = state
        .run_db(move |conn| {
            let mut sql = format!("SELECT {} FROM investments WHERE 1=1", INVESTMENT_COLS);
            let mut bind_params: Vec<SqlValue> = Vec::new();

            if let Some(ac) = asset_class {
                bind_params.push(ac.into());
                sql.push_str(&format!(" AND asset_class = ?{}", bind_params.len()));
            }
            if let Some(op) = operation_type {
                bind_params.push(op.into());
                sql.push_str(&format!(" AND operation_type = ?{}", bind_params.len()));
            }
            if let Some(inst) = institution {
                bind_params.push(format!("%{}%", inst).into());
                sql.push_str(&format!(
                    " AND lower(COALESCE(institution, '')) LIKE ?{}",
                    bind_params.len()
                ));
            }
            if let Some(m) = month {
                bind_params.push(format!("{}%", m).into());
                sql.push_str(&format!(" AND date LIKE ?{}", bind_params.len()));
            }
            if let Some(s) = search {
                let pat = format!("%{}%", s);
                bind_params.push(pat.into());
                let idx = bind_params.len();
                sql.push_str(&format!(
                    " AND (lower(name) LIKE ?{idx} OR lower(COALESCE(ticker, '')) LIKE ?{idx} \
                     OR lower(COALESCE(institution, '')) LIKE ?{idx} OR lower(COALESCE(indexer, '')) LIKE ?{idx} \
                     OR lower(COALESCE(notes, '')) LIKE ?{idx})"
                ));
            }

            sql.push_str(" ORDER BY date DESC, id DESC");
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(
                rusqlite::params_from_iter(bind_params.iter()),
                map_investment,
            )?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
        .await?;

    Ok(Json(items))
}

async fn investments_summary(State(state): State<AppState>) -> AppResult<Json<InvestmentsSummary>> {
    let summary = state
        .run_db(|conn| {
            let mut stmt = conn.prepare_cached(&format!(
                "SELECT {} FROM investments ORDER BY date DESC, id DESC",
                INVESTMENT_COLS
            ))?;
            let rows = stmt.query_map([], map_investment)?;

            let mut total_invested = 0.0f64;
            let mut total_redeemed = 0.0f64;
            let mut total_dividends = 0.0f64;
            let mut gross_current_value = 0.0f64;
            let mut has_current_values = false;
            let mut entries_count = 0usize;

            // (invested, redeemed, dividends, current_gross)
            let mut by_class: HashMap<String, (f64, f64, f64, f64)> = HashMap::new();
            let mut by_inst: HashMap<String, (f64, f64, f64, f64)> = HashMap::new();

            for r in rows {
                let it = r?;
                entries_count += 1;
                let amt = it.amount;
                let op = it.operation_type.to_uppercase();
                let ac = if it.asset_class.is_empty() {
                    "OTHER".to_string()
                } else {
                    it.asset_class.to_uppercase()
                };
                let inst = it
                    .institution
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Não informada")
                    .to_string();

                let c_acc = by_class.entry(ac).or_insert((0.0, 0.0, 0.0, 0.0));
                let i_acc = by_inst.entry(inst).or_insert((0.0, 0.0, 0.0, 0.0));

                match op.as_str() {
                    "BUY" => {
                        total_invested += amt;
                        let est = it.current_value.unwrap_or(amt);
                        if it.current_value.is_some() {
                            has_current_values = true;
                        }
                        gross_current_value += est;
                        c_acc.0 += amt;
                        c_acc.3 += est;
                        i_acc.0 += amt;
                        i_acc.3 += est;
                    }
                    "SELL" => {
                        total_redeemed += amt;
                        c_acc.1 += amt;
                        i_acc.1 += amt;
                    }
                    "DIVIDEND" => {
                        total_dividends += amt;
                        c_acc.2 += amt;
                        i_acc.2 += amt;
                    }
                    _ => {}
                }
            }

            let net_invested = round2(total_invested - total_redeemed);
            let current_portfolio_value = round2((gross_current_value - total_redeemed).max(0.0));
            let total_return_amount = round2(current_portfolio_value - net_invested);
            let total_return_pct = if net_invested > 0.0 {
                round2((total_return_amount / net_invested) * 100.0)
            } else {
                0.0
            };
            let total_for_pct = if current_portfolio_value > 0.0 {
                current_portfolio_value
            } else {
                1.0
            };

            let mut allocation_by_class: Vec<InvestmentClassAllocation> = by_class
                .into_iter()
                .map(|(asset_class, (inv, red, div, curr_gross))| {
                    let ac_net = round2(inv - red);
                    let ac_curr = round2((curr_gross - red).max(0.0));
                    let pct = if current_portfolio_value > 0.0 {
                        round1((ac_curr / total_for_pct) * 100.0)
                    } else {
                        0.0
                    };
                    InvestmentClassAllocation {
                        asset_class,
                        invested: round2(inv),
                        redeemed: round2(red),
                        dividends: round2(div),
                        net_invested: ac_net,
                        current_value: ac_curr,
                        percentage: pct,
                    }
                })
                .collect();
            allocation_by_class.sort_by(|a, b| {
                b.current_value
                    .partial_cmp(&a.current_value)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| {
                        b.net_invested
                            .partial_cmp(&a.net_invested)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
            });

            let mut allocation_by_institution: Vec<InvestmentInstitutionAllocation> = by_inst
                .into_iter()
                .map(|(institution, (inv, red, div, curr_gross))| {
                    let i_net = round2(inv - red);
                    let i_curr = round2((curr_gross - red).max(0.0));
                    let pct = if current_portfolio_value > 0.0 {
                        round1((i_curr / total_for_pct) * 100.0)
                    } else {
                        0.0
                    };
                    InvestmentInstitutionAllocation {
                        institution,
                        net_invested: i_net,
                        current_value: i_curr,
                        dividends: round2(div),
                        percentage: pct,
                    }
                })
                .collect();
            allocation_by_institution.sort_by(|a, b| {
                b.current_value
                    .partial_cmp(&a.current_value)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| {
                        b.net_invested
                            .partial_cmp(&a.net_invested)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
            });

            let classes_count = allocation_by_class
                .iter()
                .filter(|c| c.current_value > 0.0 || c.net_invested > 0.0)
                .count();

            Ok(InvestmentsSummary {
                total_invested: round2(total_invested),
                total_redeemed: round2(total_redeemed),
                total_dividends: round2(total_dividends),
                net_invested,
                current_portfolio_value,
                has_current_values,
                total_return_amount,
                total_return_pct,
                entries_count,
                classes_count,
                allocation_by_class,
                allocation_by_institution,
            })
        })
        .await?;

    Ok(Json(summary))
}

async fn get_investment(
    State(state): State<AppState>,
    Path(inv_id): Path<i64>,
) -> AppResult<Json<Investment>> {
    let item = state
        .run_db(move |conn| get_investment_by_id(conn, inv_id))
        .await?
        .ok_or_else(|| AppError::not_found("Investimento não encontrado."))?;
    Ok(Json(item))
}

async fn create_investment(
    State(state): State<AppState>,
    body: Bytes,
) -> AppResult<(StatusCode, Json<Investment>)> {
    let payload: InvestmentCreateReq = parse_json(&body)?;

    let name = truncate_chars(payload.name.trim(), 120);
    if name.is_empty() {
        return Err(AppError::bad_request(
            "Informe o nome do ativo / investimento.",
        ));
    }
    if !is_valid_date_format(&payload.date) {
        return Err(AppError::bad_request(
            "A data deve estar no formato YYYY-MM-DD.",
        ));
    }
    let amount = round2(payload.amount);
    if amount <= 0.0 {
        return Err(AppError::bad_request(
            "O valor do lançamento deve ser maior que zero.",
        ));
    }
    let asset_class = validate_asset_class(&payload.asset_class)?;
    let operation_type = validate_operation_type(&payload.operation_type)?;

    if payload.quantity.is_some_and(|v| v < 0.0) {
        return Err(AppError::bad_request("A quantidade não pode ser negativa."));
    }
    if payload.unit_price.is_some_and(|v| v < 0.0) {
        return Err(AppError::bad_request(
            "O preço unitário não pode ser negativo.",
        ));
    }
    let current_value = match payload.current_value {
        Some(v) if v < 0.0 => {
            return Err(AppError::bad_request("O valor atual não pode ser negativo."));
        }
        Some(v) => Some(round2(v)),
        None => None,
    };
    let maturity_date = clean_opt(payload.maturity_date, 10);
    if let Some(ref md) = maturity_date
        && !is_valid_date_format(md)
    {
        return Err(AppError::bad_request(
            "A data de vencimento deve estar no formato YYYY-MM-DD.",
        ));
    }
    let ticker = clean_opt(payload.ticker, 30).map(|t| t.to_uppercase());
    let institution = clean_opt(payload.institution, 100);
    let indexer = clean_opt(payload.indexer, 60);
    let notes = clean_opt(payload.notes, 2000);

    let created = state
        .run_db(move |conn| {
            let now = utc_now_db();
            conn.execute(
                "INSERT INTO investments
                 (name, ticker, asset_class, institution, operation_type, date,
                  quantity, unit_price, amount, current_value, indexer, maturity_date,
                  is_emergency_fund, notes, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15)",
                params![
                    name,
                    ticker,
                    asset_class,
                    institution,
                    operation_type,
                    payload.date,
                    payload.quantity,
                    payload.unit_price,
                    amount,
                    current_value,
                    indexer,
                    maturity_date,
                    payload.is_emergency_fund,
                    notes,
                    now
                ],
            )?;
            let id = conn.last_insert_rowid();
            get_investment_by_id(conn, id)?
                .ok_or_else(|| AppError::internal("Falha ao recuperar investimento criado."))
        })
        .await?;

    Ok((StatusCode::CREATED, Json(created)))
}

async fn update_investment(
    State(state): State<AppState>,
    Path(inv_id): Path<i64>,
    body: Bytes,
) -> AppResult<Json<Investment>> {
    let payload: InvestmentUpdateReq = parse_json(&body)?;

    let updated = state
        .run_db(move |conn| {
            let Some(existing) = get_investment_by_id(conn, inv_id)? else {
                return Err(AppError::not_found("Investimento não encontrado."));
            };

            let final_name = match payload.name {
                Patch::Value(v) => {
                    let t = truncate_chars(v.trim(), 120);
                    if t.is_empty() {
                        return Err(AppError::bad_request(
                            "Informe o nome do ativo / investimento.",
                        ));
                    }
                    t
                }
                _ => existing.name,
            };
            let final_ticker = match payload.ticker {
                Patch::Missing => existing.ticker,
                Patch::Null => None,
                Patch::Value(v) => clean_opt(Some(v), 30).map(|t| t.to_uppercase()),
            };
            let final_asset_class = match payload.asset_class {
                Patch::Value(v) => validate_asset_class(&v)?,
                _ => existing.asset_class,
            };
            let final_institution = match payload.institution {
                Patch::Missing => existing.institution,
                Patch::Null => None,
                Patch::Value(v) => clean_opt(Some(v), 100),
            };
            let final_op_type = match payload.operation_type {
                Patch::Value(v) => validate_operation_type(&v)?,
                _ => existing.operation_type,
            };
            let final_date = match payload.date {
                Patch::Value(v) => {
                    if !is_valid_date_format(&v) {
                        return Err(AppError::bad_request(
                            "A data deve estar no formato YYYY-MM-DD.",
                        ));
                    }
                    v
                }
                _ => existing.date,
            };
            let final_qty = match payload.quantity {
                Patch::Missing => existing.quantity,
                Patch::Null => None,
                Patch::Value(v) => {
                    if v < 0.0 {
                        return Err(AppError::bad_request("A quantidade não pode ser negativa."));
                    }
                    Some(v)
                }
            };
            let final_unit_price = match payload.unit_price {
                Patch::Missing => existing.unit_price,
                Patch::Null => None,
                Patch::Value(v) => {
                    if v < 0.0 {
                        return Err(AppError::bad_request(
                            "O preço unitário não pode ser negativo.",
                        ));
                    }
                    Some(v)
                }
            };
            let final_amount = match payload.amount {
                Patch::Value(v) => {
                    let r = round2(v);
                    if r <= 0.0 {
                        return Err(AppError::bad_request(
                            "O valor do lançamento deve ser maior que zero.",
                        ));
                    }
                    r
                }
                _ => existing.amount,
            };
            let final_current_value = match payload.current_value {
                Patch::Missing => existing.current_value,
                Patch::Null => None,
                Patch::Value(v) => {
                    if v < 0.0 {
                        return Err(AppError::bad_request("O valor atual não pode ser negativo."));
                    }
                    Some(round2(v))
                }
            };
            let final_indexer = match payload.indexer {
                Patch::Missing => existing.indexer,
                Patch::Null => None,
                Patch::Value(v) => clean_opt(Some(v), 60),
            };
            let final_maturity_date = match payload.maturity_date {
                Patch::Missing => existing.maturity_date,
                Patch::Null => None,
                Patch::Value(v) => {
                    let md = clean_opt(Some(v), 10);
                    if let Some(ref s) = md
                        && !is_valid_date_format(s)
                    {
                        return Err(AppError::bad_request(
                            "A data de vencimento deve estar no formato YYYY-MM-DD.",
                        ));
                    }
                    md
                }
            };
            let final_is_emergency_fund = match payload.is_emergency_fund {
                Patch::Value(b) => b,
                _ => existing.is_emergency_fund,
            };
            let final_notes = match payload.notes {
                Patch::Missing => existing.notes,
                Patch::Null => None,
                Patch::Value(v) => clean_opt(Some(v), 2000),
            };

            let now = utc_now_db();
            conn.execute(
                "UPDATE investments
                 SET name = ?1, ticker = ?2, asset_class = ?3, institution = ?4,
                     operation_type = ?5, date = ?6, quantity = ?7, unit_price = ?8,
                     amount = ?9, current_value = ?10, indexer = ?11, maturity_date = ?12,
                     is_emergency_fund = ?13, notes = ?14, updated_at = ?15
                 WHERE id = ?16",
                params![
                    final_name,
                    final_ticker,
                    final_asset_class,
                    final_institution,
                    final_op_type,
                    final_date,
                    final_qty,
                    final_unit_price,
                    final_amount,
                    final_current_value,
                    final_indexer,
                    final_maturity_date,
                    final_is_emergency_fund,
                    final_notes,
                    now,
                    inv_id
                ],
            )?;

            get_investment_by_id(conn, inv_id)?
                .ok_or_else(|| AppError::not_found("Investimento não encontrado."))
        })
        .await?;

    Ok(Json(updated))
}

async fn delete_investment(
    State(state): State<AppState>,
    Path(inv_id): Path<i64>,
) -> AppResult<StatusCode> {
    state
        .run_db(move |conn| {
            let affected = conn.execute("DELETE FROM investments WHERE id = ?1", params![inv_id])?;
            if affected == 0 {
                return Err(AppError::not_found("Investimento não encontrado."));
            }
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

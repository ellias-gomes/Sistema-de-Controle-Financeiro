use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{delete, get, post},
    Json, Router,
};
use rusqlite::{params, types::Value as SqlValue};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::db::{
    get_category_by_id, get_transaction_by_id, load_category_map, map_transaction, TX_COLS,
};
use crate::error::{AppError, AppResult};
use crate::models::{BulkDeleteReq, Transaction, TransactionCreateReq, TransactionUpdateReq};
use crate::routes::{parse_json, parse_json_or_default, AppState};
use crate::serde_helpers::Patch;
use crate::services::categorizer::{clean_bank_description, learn_or_update_rule};
use crate::services::recurrences::{
    cleanup_auto_generated_duplicates, find_matching_unpaid_occurrence,
    remove_auto_generated_placeholder_for_period, sync_recurring_amount_from_tx,
};
use crate::utils::{is_valid_date_format, parse_bool_query, round2, truncate_chars, utc_now_db};

#[derive(Debug, Deserialize)]
pub struct TxListQuery {
    pub month: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    #[serde(rename = "type")]
    pub tx_type: Option<String>,
    pub sub_type: Option<String>,
    pub category_id: Option<String>,
    pub uncategorized: Option<String>,
    pub search: Option<String>,
    pub limit: Option<String>,
    pub offset: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MonthQuery {
    pub month: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_transactions).post(create_transaction))
        .route("/invoice-candidates", get(list_invoice_candidates))
        .route("/clear/all", delete(clear_all_transactions))
        .route("/bulk-delete", post(bulk_delete_transactions))
        .route(
            "/{tx_id}",
            get(read_transaction)
                .put(update_transaction)
                .delete(delete_transaction),
        )
}

async fn list_transactions(
    State(state): State<AppState>,
    Query(q): Query<TxListQuery>,
) -> AppResult<Json<Vec<Transaction>>> {
    let month = q.month.filter(|s| !s.is_empty());
    let start_date = q.start_date.filter(|s| !s.is_empty());
    let end_date = q.end_date.filter(|s| !s.is_empty());
    let tx_type = q.tx_type.filter(|s| !s.is_empty());
    let sub_type = q.sub_type.filter(|s| !s.is_empty());
    let category_id = q
        .category_id
        .as_deref()
        .and_then(|s| s.parse::<i64>().ok());
    let uncategorized = parse_bool_query(q.uncategorized.as_deref());
    let search = q.search.filter(|s| !s.is_empty());
    let limit = q
        .limit
        .as_deref()
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(200)
        .clamp(1, 1000);
    let offset = q
        .offset
        .as_deref()
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0)
        .max(0);

    let items = state
        .run_db(move |conn| {
            cleanup_auto_generated_duplicates(conn, month.as_deref())?;
            let cat_map = load_category_map(conn)?;
            let mut sql = format!("SELECT {} FROM transactions WHERE 1=1", TX_COLS);
            let mut bind_params: Vec<SqlValue> = Vec::new();

            if let Some(m) = month {
                bind_params.push(format!("{}%", m).into());
                sql.push_str(&format!(" AND date LIKE ?{}", bind_params.len()));
            }
            if let Some(sd) = start_date {
                bind_params.push(sd.into());
                sql.push_str(&format!(" AND date >= ?{}", bind_params.len()));
            }
            if let Some(ed) = end_date {
                bind_params.push(ed.into());
                sql.push_str(&format!(" AND date <= ?{}", bind_params.len()));
            }
            if let Some(t) = tx_type {
                bind_params.push(t.to_uppercase().into());
                sql.push_str(&format!(" AND type = ?{}", bind_params.len()));
            }
            if let Some(st) = sub_type {
                bind_params.push(st.to_uppercase().into());
                sql.push_str(&format!(" AND sub_type = ?{}", bind_params.len()));
            }
            if uncategorized == Some(true) {
                sql.push_str(" AND category_id IS NULL");
            } else if let Some(cid) = category_id {
                bind_params.push(cid.into());
                sql.push_str(&format!(" AND category_id = ?{}", bind_params.len()));
            }
            if let Some(s) = search {
                let pat = format!("%{}%", s.to_lowercase());
                bind_params.push(pat.into());
                let idx = bind_params.len();
                sql.push_str(&format!(
                    " AND (lower(description) LIKE ?{idx} OR lower(COALESCE(notes, '')) LIKE ?{idx})"
                ));
            }

            bind_params.push(limit.into());
            let lim_idx = bind_params.len();
            bind_params.push(offset.into());
            let off_idx = bind_params.len();
            sql.push_str(&format!(
                " ORDER BY date DESC, id DESC LIMIT ?{} OFFSET ?{}",
                lim_idx, off_idx
            ));

            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(bind_params.iter()), |r| {
                map_transaction(r, &cat_map)
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
        .await?;

    Ok(Json(items))
}

async fn list_invoice_candidates(
    State(state): State<AppState>,
    Query(q): Query<MonthQuery>,
) -> AppResult<Json<Vec<Transaction>>> {
    let month = q.month.filter(|s| !s.is_empty());
    let items = state
        .run_db(move |conn| {
            let cat_map = load_category_map(conn)?;
            let prefixed_cols = TX_COLS
                .split(", ")
                .map(|c| format!("t.{}", c))
                .collect::<Vec<_>>()
                .join(", ");

            let mut out = Vec::new();
            if let Some(m) = month {
                let sql = format!(
                    "SELECT {} FROM transactions t
                     INNER JOIN categories c ON t.category_id = c.id
                     WHERE c.is_invoice = 1 AND t.type = 'EXPENSE' AND t.date LIKE ?1
                     ORDER BY t.date DESC, t.id DESC",
                    prefixed_cols
                );
                let mut stmt = conn.prepare(&sql)?;
                let rows = stmt.query_map(params![format!("{}%", m)], |r| {
                    map_transaction(r, &cat_map)
                })?;
                for r in rows {
                    out.push(r?);
                }
            } else {
                let sql = format!(
                    "SELECT {} FROM transactions t
                     INNER JOIN categories c ON t.category_id = c.id
                     WHERE c.is_invoice = 1 AND t.type = 'EXPENSE'
                     ORDER BY t.date DESC, t.id DESC",
                    prefixed_cols
                );
                let mut stmt = conn.prepare(&sql)?;
                let rows = stmt.query_map([], |r| map_transaction(r, &cat_map))?;
                for r in rows {
                    out.push(r?);
                }
            }
            Ok(out)
        })
        .await?;

    Ok(Json(items))
}

async fn clear_all_transactions(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let count = state
        .run_db(|conn| {
            let deleted = conn.execute("DELETE FROM transactions", [])?;
            Ok(deleted)
        })
        .await?;

    Ok(Json(json!({
        "message": format!("{} transações removidas com sucesso", count),
        "count": count
    })))
}

async fn bulk_delete_transactions(
    State(state): State<AppState>,
    body: Bytes,
) -> AppResult<Json<Value>> {
    let req: BulkDeleteReq = parse_json_or_default(&body)?;
    let ids = req.transaction_ids;

    let count = state
        .run_db(move |conn| {
            if ids.is_empty() {
                return Ok(0usize);
            }
            let placeholders: Vec<String> = (1..=ids.len()).map(|i| format!("?{}", i)).collect();
            let sql = format!(
                "DELETE FROM transactions WHERE id IN ({})",
                placeholders.join(",")
            );
            let deleted = conn.execute(&sql, rusqlite::params_from_iter(ids.iter()))?;
            Ok(deleted)
        })
        .await?;

    Ok(Json(json!({
        "message": format!("{} transações removidas com sucesso", count),
        "count": count
    })))
}

impl Default for BulkDeleteReq {
    fn default() -> Self {
        Self {
            transaction_ids: Vec::new(),
        }
    }
}

async fn read_transaction(
    State(state): State<AppState>,
    Path(tx_id): Path<i64>,
) -> AppResult<Json<Transaction>> {
    let tx = state
        .run_db(move |conn| get_transaction_by_id(conn, tx_id))
        .await?
        .ok_or_else(|| AppError::not_found("Transação não encontrada"))?;
    Ok(Json(tx))
}

async fn create_transaction(
    State(state): State<AppState>,
    body: Bytes,
) -> AppResult<(StatusCode, Json<Transaction>)> {
    let payload: TransactionCreateReq = parse_json(&body)?;

    let desc_clean = truncate_chars(payload.description.trim(), 255);
    if desc_clean.is_empty() {
        return Err(AppError::bad_request("Informe a descrição da transação."));
    }
    let tx_amount = round2(payload.amount);
    if tx_amount <= 0.0 {
        return Err(AppError::bad_request(
            "O valor da transação deve ser maior que zero.",
        ));
    }
    if !is_valid_date_format(&payload.date) {
        return Err(AppError::bad_request(
            "A data deve estar no formato YYYY-MM-DD.",
        ));
    }
    let tx_type = payload.tx_type.trim().to_uppercase();
    if tx_type != "INCOME" && tx_type != "EXPENSE" {
        return Err(AppError::bad_request("Tipo deve ser INCOME ou EXPENSE."));
    }
    let sub_type = if payload.sub_type.trim().is_empty() {
        "REGULAR".to_string()
    } else {
        payload.sub_type.trim().to_uppercase()
    };
    let payment_method = payload
        .payment_method
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "PIX".to_string());
    let cat_source = payload
        .categorization_source
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "MANUAL".to_string());

    let created = state
        .run_db(move |conn| {
            if let Some(cid) = payload.category_id
                && get_category_by_id(conn, cid)?.is_none()
            {
                return Err(AppError::bad_request("Categoria informada não existe"));
            }

            let db_tx = conn.unchecked_transaction()?;

            if let Some(deduct_id) = payload.deduct_from_invoice_id
                && tx_type == "EXPENSE"
            {
                let inv_amount: Option<f64> = {
                    let mut stmt = db_tx.prepare(
                        "SELECT amount FROM transactions WHERE id = ?1 AND type = 'EXPENSE' LIMIT 1",
                    )?;
                    let mut rows = stmt.query_map(params![deduct_id], |r| r.get(0))?;
                    match rows.next() {
                        Some(r) => Some(r?),
                        None => None,
                    }
                };
                let Some(current_inv_amt) = inv_amount else {
                    return Err(AppError::bad_request(
                        "Fatura selecionada para abatimento não encontrada.",
                    ));
                };
                let remaining = round2(current_inv_amt - tx_amount);
                if remaining <= 0.009 {
                    db_tx.execute("DELETE FROM transactions WHERE id = ?1", params![deduct_id])?;
                } else {
                    db_tx.execute(
                        "UPDATE transactions SET amount = ?1 WHERE id = ?2",
                        params![remaining, deduct_id],
                    )?;
                }
            }

            let (final_rec_id, final_rec_period) = if payload.recurring_id.is_some() {
                (payload.recurring_id, payload.recurring_period)
            } else if let Some((rid, rperiod)) = find_matching_unpaid_occurrence(
                &db_tx,
                &payload.date,
                &desc_clean,
                tx_amount,
                &tx_type,
            )? {
                (Some(rid), Some(rperiod))
            } else {
                (None, None)
            };

            if let (Some(rid), Some(rperiod)) = (final_rec_id, &final_rec_period) {
                remove_auto_generated_placeholder_for_period(&db_tx, rid, rperiod, None)?;
            }

            let norm_desc = clean_bank_description(&desc_clean);
            let now = utc_now_db();

            db_tx.execute(
                "INSERT INTO transactions
                 (description, normalized_description, external_id, amount, date, type, sub_type,
                  category_id, payment_method, notes, categorization_source, categorization_confidence,
                  recurring_id, recurring_period, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    desc_clean,
                    norm_desc,
                    payload.external_id,
                    tx_amount,
                    payload.date,
                    tx_type,
                    sub_type,
                    payload.category_id,
                    payment_method,
                    payload.notes,
                    cat_source,
                    payload.categorization_confidence,
                    final_rec_id,
                    final_rec_period,
                    now
                ],
            )?;
            let new_id = db_tx.last_insert_rowid();
            if let Some(rid) = final_rec_id {
                let _ = sync_recurring_amount_from_tx(
                    &db_tx,
                    rid,
                    &payload.date,
                    tx_amount,
                    Some(new_id),
                )?;
            }
            db_tx.commit()?;

            if payload.learn_rule
                && let Some(cid) = payload.category_id
            {
                let _ = learn_or_update_rule(conn, &desc_clean, &tx_type, cid, None, "CONTAINS")?;
            }

            get_transaction_by_id(conn, new_id)?
                .ok_or_else(|| AppError::internal("Falha ao recuperar transação criada"))
        })
        .await?;

    Ok((StatusCode::CREATED, Json(created)))
}

async fn update_transaction(
    State(state): State<AppState>,
    Path(tx_id): Path<i64>,
    body: Bytes,
) -> AppResult<Json<Transaction>> {
    let payload: TransactionUpdateReq = parse_json(&body)?;

    if let Patch::Value(amt) = payload.amount
        && amt <= 0.0
    {
        return Err(AppError::bad_request(
            "O valor da transação deve ser maior que zero.",
        ));
    }
    if let Patch::Value(ref d) = payload.date
        && !is_valid_date_format(d)
    {
        return Err(AppError::bad_request(
            "A data deve estar no formato YYYY-MM-DD.",
        ));
    }

    let updated = state
        .run_db(move |conn| {
            if let Patch::Value(cid) = payload.category_id
                && get_category_by_id(conn, cid)?.is_none()
            {
                return Err(AppError::bad_request("Categoria informada não existe"));
            }

            let Some(existing) = get_transaction_by_id(conn, tx_id)? else {
                return Err(AppError::not_found("Transação não encontrada"));
            };

            let (final_desc, desc_changed) = match payload.description {
                Patch::Value(d) if !d.trim().is_empty() => {
                    (truncate_chars(d.trim(), 255), true)
                }
                _ => (existing.description.clone(), false),
            };
            let final_amount = match payload.amount {
                Patch::Value(a) => round2(a),
                _ => existing.amount,
            };
            let final_date = match payload.date {
                Patch::Value(d) => d,
                _ => existing.date,
            };
            let final_type = match payload.tx_type {
                Patch::Value(t) if !t.is_empty() => t.to_uppercase(),
                _ => existing.tx_type,
            };
            let final_sub_type = match payload.sub_type {
                Patch::Value(st) if !st.is_empty() => st.to_uppercase(),
                _ => existing.sub_type,
            };
            let final_category_id = match payload.category_id {
                Patch::Missing => existing.category_id,
                Patch::Null => None,
                Patch::Value(cid) => Some(cid),
            };
            let final_payment_method = match payload.payment_method {
                Patch::Missing => existing.payment_method,
                Patch::Null => None,
                Patch::Value(pm) => Some(pm),
            };
            let final_notes = match payload.notes {
                Patch::Missing => existing.notes,
                Patch::Null => None,
                Patch::Value(n) => Some(n),
            };
            let final_recurring_id = match payload.recurring_id {
                Patch::Missing => existing.recurring_id,
                Patch::Null => None,
                Patch::Value(rid) => Some(rid),
            };
            let final_recurring_period = match payload.recurring_period {
                Patch::Missing => existing.recurring_period,
                Patch::Null => None,
                Patch::Value(rp) => Some(rp),
            };

            let final_norm = if desc_changed
                || existing
                    .normalized_description
                    .as_deref()
                    .is_none_or(str::is_empty)
            {
                clean_bank_description(&final_desc)
            } else {
                existing.normalized_description.unwrap_or_default()
            };

            conn.execute(
                "UPDATE transactions
                 SET description = ?1, normalized_description = ?2, amount = ?3, date = ?4,
                     type = ?5, sub_type = ?6, category_id = ?7, payment_method = ?8,
                     notes = ?9, recurring_id = ?10, recurring_period = ?11
                 WHERE id = ?12",
                params![
                    final_desc,
                    final_norm,
                    final_amount,
                    final_date,
                    final_type,
                    final_sub_type,
                    final_category_id,
                    final_payment_method,
                    final_notes,
                    final_recurring_id,
                    final_recurring_period,
                    tx_id
                ],
            )?;

            if let Some(rid) = final_recurring_id {
                let _ = sync_recurring_amount_from_tx(
                    conn,
                    rid,
                    &final_date,
                    final_amount,
                    Some(tx_id),
                )?;
            }

            if payload.learn_rule
                && let Some(cid) = final_category_id
            {
                let _ = learn_or_update_rule(conn, &final_desc, &final_type, cid, None, "CONTAINS")?;
            }

            get_transaction_by_id(conn, tx_id)?
                .ok_or_else(|| AppError::not_found("Transação não encontrada"))
        })
        .await?;

    Ok(Json(updated))
}

async fn delete_transaction(
    State(state): State<AppState>,
    Path(tx_id): Path<i64>,
) -> AppResult<StatusCode> {
    state
        .run_db(move |conn| {
            let affected = conn.execute("DELETE FROM transactions WHERE id = ?1", params![tx_id])?;
            if affected == 0 {
                return Err(AppError::not_found("Transação não encontrada"));
            }
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

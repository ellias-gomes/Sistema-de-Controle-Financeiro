use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{delete, get, post, put},
    Json, Router,
};
use rusqlite::params;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::db::{
    get_category_by_id, get_recurring_by_id, get_transaction_by_id, load_category_map,
    map_recurring_item, REC_COLS,
};
use crate::error::{AppError, AppResult};
use crate::models::{
    RecurrenceConfirmReq, RecurrenceSkipReq, RecurringCandidate, RecurringItemCreateReq,
    RecurringItemOut, RecurringItemUpdateReq, RecurrencesMonthSummary, Transaction,
};
use crate::routes::{parse_json, AppState};
use crate::serde_helpers::Patch;
use crate::services::categorizer::clean_bank_description;
use crate::services::recurrences::{
    detect_recurring_candidates, get_recurrences_month_summary,
    reconcile_unlinked_transactions_for_item, sync_recurring_amount_from_tx,
};
use crate::utils::{
    current_month_str, is_valid_date_format, parse_bool_query, round2, today_local, truncate_chars,
    utc_now_db,
};

#[derive(Debug, Deserialize)]
pub struct RecurrenceListQuery {
    #[serde(rename = "type")]
    pub rec_type: Option<String>,
    pub active_only: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MonthQuery {
    pub month: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_recurrences).post(create_recurrence))
        .route("/month-overview", get(get_month_overview))
        .route("/candidates", get(get_candidates))
        .route("/{rec_id}", put(update_recurrence).delete(delete_recurrence))
        .route("/{rec_id}/confirm", post(confirm_recurrence_occurrence))
        .route("/{rec_id}/skip", post(skip_recurrence_occurrence))
        .route("/{rec_id}/skip/{period}", delete(unskip_recurrence_occurrence))
}

async fn list_recurrences(
    State(state): State<AppState>,
    Query(q): Query<RecurrenceListQuery>,
) -> AppResult<Json<Vec<RecurringItemOut>>> {
    let rec_type = q.rec_type.filter(|s| !s.is_empty());
    let active_only = parse_bool_query(q.active_only.as_deref()).unwrap_or(false);

    let items = state
        .run_db(move |conn| {
            let cat_map = load_category_map(conn)?;
            let mut sql = format!("SELECT {} FROM recurring_items WHERE 1=1", REC_COLS);
            let mut bind_params: Vec<rusqlite::types::Value> = Vec::new();
            if let Some(t) = rec_type {
                bind_params.push(t.to_uppercase().into());
                sql.push_str(&format!(" AND type = ?{}", bind_params.len()));
            }
            if active_only {
                sql.push_str(" AND is_active = 1");
            }
            sql.push_str(" ORDER BY is_active DESC, day_of_month ASC, title ASC");

            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params_from_iter(bind_params.iter()), |r| {
                map_recurring_item(r, &cat_map)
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

async fn get_month_overview(
    State(state): State<AppState>,
    Query(q): Query<MonthQuery>,
) -> AppResult<Json<RecurrencesMonthSummary>> {
    let month = q
        .month
        .filter(|s| !s.is_empty())
        .unwrap_or_else(current_month_str);

    let summary = state
        .run_db(move |conn| get_recurrences_month_summary(conn, &month))
        .await?;
    Ok(Json(summary))
}

async fn get_candidates(State(state): State<AppState>) -> AppResult<Json<Vec<RecurringCandidate>>> {
    let items = state.run_db(detect_recurring_candidates).await?;
    Ok(Json(items))
}

async fn create_recurrence(
    State(state): State<AppState>,
    body: Bytes,
) -> AppResult<(StatusCode, Json<RecurringItemOut>)> {
    let payload: RecurringItemCreateReq = parse_json(&body)?;

    let title = truncate_chars(payload.title.trim(), 255);
    if title.is_empty() {
        return Err(AppError::bad_request("Informe o título da recorrência."));
    }
    let amount = round2(payload.amount);
    if amount <= 0.0 {
        return Err(AppError::bad_request(
            "O valor da recorrência deve ser maior que zero.",
        ));
    }
    if !is_valid_date_format(&payload.start_date) {
        return Err(AppError::bad_request(
            "start_date deve estar no formato YYYY-MM-DD.",
        ));
    }

    let description = payload
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&title)
        .to_string();
    let match_keywords = payload
        .match_keywords
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let rec_type = payload.rec_type.trim().to_uppercase();
    let sub_type = if payload.sub_type.trim().is_empty() {
        "REGULAR".to_string()
    } else {
        payload.sub_type.trim().to_uppercase()
    };
    let payment_method = payload
        .payment_method
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "PIX".to_string());
    let kind = if payload.kind.trim().is_empty() {
        "FIXED_PERSONAL".to_string()
    } else {
        payload.kind.trim().to_uppercase()
    };
    let frequency = if payload.frequency.trim().is_empty() {
        "MONTHLY".to_string()
    } else {
        payload.frequency.trim().to_uppercase()
    };

    let created = state
        .run_db(move |conn| {
            if let Some(cid) = payload.category_id
                && get_category_by_id(conn, cid)?.is_none()
            {
                return Err(AppError::bad_request("Categoria informada não existe."));
            }
            let now = utc_now_db();
            conn.execute(
                "INSERT INTO recurring_items
                 (title, description, match_keywords, amount, is_variable_amount, type, sub_type,
                  category_id, payment_method, kind, frequency, day_of_month, day_of_week,
                  month_of_year, start_date, end_date, total_installments, auto_create_transaction,
                  is_active, notes, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?21)",
                params![
                    title,
                    description,
                    match_keywords,
                    amount,
                    payload.is_variable_amount,
                    rec_type,
                    sub_type,
                    payload.category_id,
                    payment_method,
                    kind,
                    frequency,
                    payload.day_of_month,
                    payload.day_of_week,
                    payload.month_of_year,
                    payload.start_date,
                    payload.end_date,
                    payload.total_installments,
                    payload.auto_create_transaction,
                    payload.is_active,
                    payload.notes,
                    now
                ],
            )?;
            let id = conn.last_insert_rowid();
            let item = get_recurring_by_id(conn, id)?
                .ok_or_else(|| AppError::internal("Falha ao recuperar recorrência criada"))?;
            reconcile_unlinked_transactions_for_item(conn, &item, payload.source_transaction_id)?;
            Ok(item)
        })
        .await?;

    Ok((StatusCode::CREATED, Json(created)))
}

async fn update_recurrence(
    State(state): State<AppState>,
    Path(rec_id): Path<i64>,
    body: Bytes,
) -> AppResult<Json<RecurringItemOut>> {
    let payload: RecurringItemUpdateReq = parse_json(&body)?;

    if let Patch::Value(amt) = payload.amount
        && amt <= 0.0
    {
        return Err(AppError::bad_request(
            "O valor da recorrência deve ser maior que zero.",
        ));
    }

    let updated = state
        .run_db(move |conn| {
            let Some(existing) = get_recurring_by_id(conn, rec_id)? else {
                return Err(AppError::not_found("Recorrência não encontrada."));
            };

            let final_title = match payload.title {
                Patch::Value(v) if !v.trim().is_empty() => truncate_chars(v.trim(), 255),
                _ => existing.title,
            };
            let final_description = match payload.description {
                Patch::Missing => existing.description,
                Patch::Null => None,
                Patch::Value(v) => Some(v.trim().to_string()),
            };
            let final_match_keywords = match payload.match_keywords {
                Patch::Missing => existing.match_keywords,
                Patch::Null => None,
                Patch::Value(v) => Some(v.trim().to_string()),
            };
            let final_amount = match payload.amount {
                Patch::Value(a) => round2(a),
                _ => existing.amount,
            };
            let final_is_var = match payload.is_variable_amount {
                Patch::Value(b) => b,
                _ => existing.is_variable_amount,
            };
            let final_type = match payload.rec_type {
                Patch::Value(v) if !v.is_empty() => v.to_uppercase(),
                _ => existing.rec_type,
            };
            let final_sub_type = match payload.sub_type {
                Patch::Value(v) if !v.is_empty() => v.to_uppercase(),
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
                Patch::Value(v) => Some(v),
            };
            let final_kind = match payload.kind {
                Patch::Value(v) if !v.is_empty() => v.to_uppercase(),
                _ => existing.kind,
            };
            let final_frequency = match payload.frequency {
                Patch::Value(v) if !v.is_empty() => v.to_uppercase(),
                _ => existing.frequency,
            };
            let final_day_of_month = match payload.day_of_month {
                Patch::Missing => existing.day_of_month,
                Patch::Null => None,
                Patch::Value(v) => Some(v),
            };
            let final_day_of_week = match payload.day_of_week {
                Patch::Missing => existing.day_of_week,
                Patch::Null => None,
                Patch::Value(v) => Some(v),
            };
            let final_month_of_year = match payload.month_of_year {
                Patch::Missing => existing.month_of_year,
                Patch::Null => None,
                Patch::Value(v) => Some(v),
            };
            let final_start_date = match payload.start_date {
                Patch::Value(v) if !v.is_empty() => v,
                _ => existing.start_date,
            };
            let final_end_date = match payload.end_date {
                Patch::Missing => existing.end_date,
                Patch::Null => None,
                Patch::Value(v) => Some(v),
            };
            let final_total_installments = match payload.total_installments {
                Patch::Missing => existing.total_installments,
                Patch::Null => None,
                Patch::Value(v) => Some(v),
            };
            let final_auto_create = match payload.auto_create_transaction {
                Patch::Value(b) => b,
                _ => existing.auto_create_transaction,
            };
            let final_is_active = match payload.is_active {
                Patch::Value(b) => b,
                _ => existing.is_active,
            };
            let final_notes = match payload.notes {
                Patch::Missing => existing.notes,
                Patch::Null => None,
                Patch::Value(v) => Some(v),
            };

            let now = utc_now_db();
            conn.execute(
                "UPDATE recurring_items
                 SET title = ?1, description = ?2, match_keywords = ?3, amount = ?4,
                     is_variable_amount = ?5, type = ?6, sub_type = ?7, category_id = ?8,
                     payment_method = ?9, kind = ?10, frequency = ?11, day_of_month = ?12,
                     day_of_week = ?13, month_of_year = ?14, start_date = ?15, end_date = ?16,
                     total_installments = ?17, auto_create_transaction = ?18, is_active = ?19,
                     notes = ?20, updated_at = ?21
                 WHERE id = ?22",
                params![
                    final_title,
                    final_description,
                    final_match_keywords,
                    final_amount,
                    final_is_var,
                    final_type,
                    final_sub_type,
                    final_category_id,
                    final_payment_method,
                    final_kind,
                    final_frequency,
                    final_day_of_month,
                    final_day_of_week,
                    final_month_of_year,
                    final_start_date,
                    final_end_date,
                    final_total_installments,
                    final_auto_create,
                    final_is_active,
                    final_notes,
                    now,
                    rec_id
                ],
            )?;

            let item = get_recurring_by_id(conn, rec_id)?
                .ok_or_else(|| AppError::not_found("Recorrência não encontrada."))?;
            reconcile_unlinked_transactions_for_item(conn, &item, None)?;
            Ok(item)
        })
        .await?;

    Ok(Json(updated))
}

async fn delete_recurrence(
    State(state): State<AppState>,
    Path(rec_id): Path<i64>,
) -> AppResult<StatusCode> {
    state
        .run_db(move |conn| {
            let affected =
                conn.execute("DELETE FROM recurring_items WHERE id = ?1", params![rec_id])?;
            if affected == 0 {
                return Err(AppError::not_found("Recorrência não encontrada."));
            }
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn confirm_recurrence_occurrence(
    State(state): State<AppState>,
    Path(rec_id): Path<i64>,
    body: Bytes,
) -> AppResult<Json<Transaction>> {
    let payload: RecurrenceConfirmReq = parse_json(&body)?;

    let tx = state
        .run_db(move |conn| {
            let Some(item) = get_recurring_by_id(conn, rec_id)? else {
                return Err(AppError::not_found("Recorrência não encontrada."));
            };

            let already_exists: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM transactions WHERE recurring_id = ?1 AND recurring_period = ?2)",
                params![rec_id, payload.period],
                |r| r.get(0),
            )?;
            if already_exists {
                return Err(AppError::bad_request(
                    "Esta ocorrência já foi confirmada neste período.",
                ));
            }

            let db_tx = conn.unchecked_transaction()?;
            db_tx.execute(
                "DELETE FROM recurring_skips WHERE recurring_id = ?1 AND period = ?2",
                params![rec_id, payload.period],
            )?;

            let tx_date = match payload.date {
                Some(d) if !d.is_empty() => d,
                _ => {
                    if payload.period.len() == 7 {
                        let day = item.day_of_month.unwrap_or(15).clamp(1, 28);
                        format!("{}-{:02}", payload.period, day)
                    } else {
                        today_local().format("%Y-%m-%d").to_string()
                    }
                }
            };

            let final_amount = round2(payload.actual_amount.unwrap_or(item.amount));
            let desc_text = item
                .description
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or(&item.title);
            let norm_desc = clean_bank_description(desc_text);
            let sub_type = if item.sub_type.is_empty() {
                "REGULAR"
            } else {
                &item.sub_type
            };
            let payment_method = payload
                .payment_method
                .or(item.payment_method)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "PIX".to_string());
            let notes = payload
                .notes
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("Recorrência confirmada: {} ({})", item.title, payload.period));
            let now = utc_now_db();

            db_tx.execute(
                "INSERT INTO transactions
                 (description, normalized_description, amount, date, type, sub_type, category_id,
                  payment_method, notes, categorization_source, categorization_confidence,
                  recurring_id, recurring_period, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'RECURRING', 1.0, ?10, ?11, ?12)",
                params![
                    desc_text,
                    norm_desc,
                    final_amount,
                    tx_date,
                    item.rec_type,
                    sub_type,
                    item.category_id,
                    payment_method,
                    notes,
                    item.id,
                    payload.period,
                    now
                ],
            )?;
            let new_id = db_tx.last_insert_rowid();
            if payload.actual_amount.is_some() {
                let _ = sync_recurring_amount_from_tx(
                    &db_tx,
                    item.id,
                    &tx_date,
                    final_amount,
                    Some(new_id),
                )?;
            }
            db_tx.commit()?;

            get_transaction_by_id(conn, new_id)?
                .ok_or_else(|| AppError::internal("Falha ao recuperar transação confirmada"))
        })
        .await?;

    Ok(Json(tx))
}

async fn skip_recurrence_occurrence(
    State(state): State<AppState>,
    Path(rec_id): Path<i64>,
    body: Bytes,
) -> AppResult<Json<Value>> {
    let payload: RecurrenceSkipReq = parse_json(&body)?;
    let period = payload.period;
    let reason = payload
        .reason
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Pulado pelo usuário".to_string());

    let period_resp = period.clone();
    state
        .run_db(move |conn| {
            let exists: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM recurring_items WHERE id = ?1)",
                params![rec_id],
                |r| r.get(0),
            )?;
            if !exists {
                return Err(AppError::not_found("Recorrência não encontrada."));
            }

            let existing_skip_id: Option<i64> = {
                let mut stmt = conn.prepare_cached(
                    "SELECT id FROM recurring_skips WHERE recurring_id = ?1 AND period = ?2 LIMIT 1",
                )?;
                let mut rows = stmt.query_map(params![rec_id, period], |r| r.get(0))?;
                match rows.next() {
                    Some(r) => Some(r?),
                    None => None,
                }
            };

            if let Some(sid) = existing_skip_id {
                conn.execute(
                    "UPDATE recurring_skips SET reason = ?1 WHERE id = ?2",
                    params![reason, sid],
                )?;
            } else {
                let now = utc_now_db();
                conn.execute(
                    "INSERT INTO recurring_skips (recurring_id, period, reason, created_at)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![rec_id, period, reason, now],
                )?;
            }
            Ok(())
        })
        .await?;

    Ok(Json(json!({
        "status": "skipped",
        "recurring_id": rec_id,
        "period": period_resp
    })))
}

async fn unskip_recurrence_occurrence(
    State(state): State<AppState>,
    Path((rec_id, period)): Path<(i64, String)>,
) -> AppResult<StatusCode> {
    state
        .run_db(move |conn| {
            conn.execute(
                "DELETE FROM recurring_skips WHERE recurring_id = ?1 AND period = ?2",
                params![rec_id, period],
            )?;
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

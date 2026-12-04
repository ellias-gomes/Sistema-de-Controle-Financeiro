use axum::{
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post, put},
    Json, Router,
};
use rusqlite::params;
use serde_json::{json, Value};

use crate::db::{get_category_by_id, get_rule_by_id, load_category_map, map_rule, RULE_COLS};
use crate::error::{AppError, AppResult};
use crate::models::{
    BulkCategorizeReq, CategorizationPrediction, CategorizationRule, CategorizationRuleCreateReq,
    CategorizationRuleUpdateReq, CategorizationSuggestReq, SimilarTransactionItem,
    SimilarTransactionsReq,
};
use crate::routes::{parse_json, parse_json_or_default, AppState};
use crate::serde_helpers::Patch;
use crate::services::categorizer::{
    clean_bank_description, find_similar_existing_transactions, learn_or_update_rule, match_rule,
    normalize_text, CategorizationEngine,
};
use crate::utils::{truncate_chars, utc_now_db};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/rules", get(list_rules).post(create_rule))
        .route("/rules/{rule_id}", put(update_rule).delete(delete_rule))
        .route("/suggest", post(suggest_for_description))
        .route("/similar-existing", post(find_similar_existing))
        .route("/apply-bulk", post(apply_bulk_categorization))
        .route(
            "/reprocess-uncategorized",
            post(reprocess_uncategorized_transactions),
        )
}

async fn list_rules(State(state): State<AppState>) -> AppResult<Json<Vec<CategorizationRule>>> {
    let rules = state
        .run_db(|conn| {
            let cat_map = load_category_map(conn)?;
            let mut stmt = conn.prepare_cached(&format!(
                "SELECT {} FROM categorization_rules ORDER BY priority DESC, hits_count DESC, id DESC",
                RULE_COLS
            ))?;
            let rows = stmt.query_map([], |r| map_rule(r, &cat_map))?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
        .await?;
    Ok(Json(rules))
}

async fn create_rule(
    State(state): State<AppState>,
    body: Bytes,
) -> AppResult<(StatusCode, Json<CategorizationRule>)> {
    let payload: CategorizationRuleCreateReq = parse_json(&body)?;

    let raw_pat = truncate_chars(payload.pattern.trim(), 255);
    if raw_pat.is_empty() {
        return Err(AppError::bad_request(
            "O padrão da regra não pode ser vazio.",
        ));
    }
    let match_type = payload.match_type.trim().to_uppercase();
    if !matches!(
        match_type.as_str(),
        "CONTAINS" | "EXACT" | "STARTS_WITH" | "REGEX"
    ) {
        return Err(AppError::bad_request("match_type inválido."));
    }
    let tx_type = payload.transaction_type.trim().to_uppercase();
    if tx_type != "INCOME" && tx_type != "EXPENSE" {
        return Err(AppError::bad_request(
            "transaction_type deve ser INCOME ou EXPENSE.",
        ));
    }

    let norm_pattern = normalize_text(&raw_pat);
    if norm_pattern.is_empty() {
        return Err(AppError::bad_request(
            "O padrão da regra não pode ser vazio.",
        ));
    }

    let created = state
        .run_db(move |conn| {
            if get_category_by_id(conn, payload.category_id)?.is_none() {
                return Err(AppError::not_found("Categoria informada não encontrada."));
            }

            let existing: Option<(i64, Option<String>)> = {
                let mut stmt = conn.prepare_cached(
                    "SELECT id, raw_example FROM categorization_rules
                     WHERE pattern = ?1 AND transaction_type = ?2 LIMIT 1",
                )?;
                let mut rows = stmt.query_map(params![norm_pattern, tx_type], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?;
                match rows.next() {
                    Some(r) => Some(r?),
                    None => None,
                }
            };

            let db_tx = conn.unchecked_transaction()?;
            let rule_id = if let Some((id, old_example)) = existing {
                let final_example = payload.raw_example.or(old_example);
                db_tx.execute(
                    "UPDATE categorization_rules
                     SET category_id = ?1, match_type = ?2, raw_example = ?3,
                         min_amount = ?4, max_amount = ?5, priority = ?6, is_active = ?7
                     WHERE id = ?8",
                    params![
                        payload.category_id,
                        match_type,
                        final_example,
                        payload.min_amount,
                        payload.max_amount,
                        payload.priority,
                        payload.is_active,
                        id
                    ],
                )?;
                id
            } else {
                let now = utc_now_db();
                let raw_example = payload.raw_example.unwrap_or(raw_pat);
                db_tx.execute(
                    "INSERT INTO categorization_rules
                     (pattern, raw_example, match_type, transaction_type, category_id,
                      min_amount, max_amount, priority, is_active, hits_count, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10)",
                    params![
                        norm_pattern,
                        raw_example,
                        match_type,
                        tx_type,
                        payload.category_id,
                        payload.min_amount,
                        payload.max_amount,
                        payload.priority,
                        payload.is_active,
                        now
                    ],
                )?;
                db_tx.last_insert_rowid()
            };

            if payload.apply_to_existing {
                let cat_map = load_category_map(&db_tx)?;
                let rule = {
                    let mut stmt = db_tx.prepare(&format!(
                        "SELECT {} FROM categorization_rules WHERE id = ?1",
                        RULE_COLS
                    ))?;
                    stmt.query_row(params![rule_id], |r| map_rule(r, &cat_map))?
                };

                let mut txs_to_update: Vec<i64> = Vec::new();
                {
                    let mut stmt = db_tx.prepare(
                        "SELECT id, description, normalized_description, amount
                         FROM transactions WHERE type = ?1",
                    )?;
                    let rows = stmt.query_map(params![tx_type], |r| {
                        Ok((
                            r.get::<_, i64>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, Option<String>>(2)?,
                            r.get::<_, f64>(3)?,
                        ))
                    })?;
                    for row in rows {
                        let (tid, desc, norm_opt, amount) = row?;
                        let raw_norm = normalize_text(&desc);
                        let clean_d = match norm_opt {
                            Some(n) if !n.is_empty() => n,
                            _ => clean_bank_description(&desc),
                        };
                        if match_rule(&rule, &raw_norm, &clean_d, Some(amount)) {
                            txs_to_update.push(tid);
                        }
                    }
                }

                let applied = txs_to_update.len() as i64;
                if applied > 0 {
                    let mut up_stmt = db_tx.prepare(
                        "UPDATE transactions
                         SET category_id = ?1, categorization_source = 'RULE', categorization_confidence = 1.0
                         WHERE id = ?2",
                    )?;
                    for tid in txs_to_update {
                        up_stmt.execute(params![rule.category_id, tid])?;
                    }
                    db_tx.execute(
                        "UPDATE categorization_rules SET hits_count = COALESCE(hits_count, 0) + ?1 WHERE id = ?2",
                        params![applied, rule_id],
                    )?;
                }
            }

            db_tx.commit()?;
            get_rule_by_id(conn, rule_id)?
                .ok_or_else(|| AppError::internal("Falha ao recuperar regra criada"))
        })
        .await?;

    Ok((StatusCode::CREATED, Json(created)))
}

async fn update_rule(
    State(state): State<AppState>,
    Path(rule_id): Path<i64>,
    body: Bytes,
) -> AppResult<Json<CategorizationRule>> {
    let payload: CategorizationRuleUpdateReq = parse_json(&body)?;

    let updated = state
        .run_db(move |conn| {
            let Some(existing) = get_rule_by_id(conn, rule_id)? else {
                return Err(AppError::not_found("Regra não encontrada."));
            };

            let final_pattern = match payload.pattern {
                Patch::Value(p) if !p.is_empty() => normalize_text(&p),
                _ => existing.pattern,
            };
            let final_raw_example = match payload.raw_example {
                Patch::Missing => existing.raw_example,
                Patch::Null => None,
                Patch::Value(v) => Some(v),
            };
            let final_match_type = match payload.match_type {
                Patch::Value(m) if !m.is_empty() => m.to_uppercase(),
                _ => existing.match_type,
            };
            let final_tx_type = match payload.transaction_type {
                Patch::Value(t) if !t.is_empty() => t.to_uppercase(),
                _ => existing.transaction_type,
            };
            let final_category_id = match payload.category_id {
                Patch::Value(cid) => cid,
                _ => existing.category_id,
            };
            let final_min_amount = match payload.min_amount {
                Patch::Missing => existing.min_amount,
                Patch::Null => None,
                Patch::Value(v) => Some(v),
            };
            let final_max_amount = match payload.max_amount {
                Patch::Missing => existing.max_amount,
                Patch::Null => None,
                Patch::Value(v) => Some(v),
            };
            let final_priority = match payload.priority {
                Patch::Value(p) => p,
                _ => existing.priority,
            };
            let final_is_active = match payload.is_active {
                Patch::Value(b) => b,
                _ => existing.is_active,
            };

            conn.execute(
                "UPDATE categorization_rules
                 SET pattern = ?1, raw_example = ?2, match_type = ?3, transaction_type = ?4,
                     category_id = ?5, min_amount = ?6, max_amount = ?7, priority = ?8, is_active = ?9
                 WHERE id = ?10",
                params![
                    final_pattern,
                    final_raw_example,
                    final_match_type,
                    final_tx_type,
                    final_category_id,
                    final_min_amount,
                    final_max_amount,
                    final_priority,
                    final_is_active,
                    rule_id
                ],
            )?;

            get_rule_by_id(conn, rule_id)?
                .ok_or_else(|| AppError::not_found("Regra não encontrada."))
        })
        .await?;

    Ok(Json(updated))
}

async fn delete_rule(
    State(state): State<AppState>,
    Path(rule_id): Path<i64>,
) -> AppResult<StatusCode> {
    state
        .run_db(move |conn| {
            let affected = conn.execute(
                "DELETE FROM categorization_rules WHERE id = ?1",
                params![rule_id],
            )?;
            if affected == 0 {
                return Err(AppError::not_found("Regra não encontrada."));
            }
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn suggest_for_description(
    State(state): State<AppState>,
    body: Bytes,
) -> AppResult<Json<CategorizationPrediction>> {
    let payload: CategorizationSuggestReq = parse_json_or_default(&body)?;
    let pred = state
        .run_db(move |conn| {
            let engine = CategorizationEngine::new(conn)?;
            Ok(engine.predict(&payload.description, &payload.tx_type, payload.amount))
        })
        .await?;
    Ok(Json(pred))
}

async fn find_similar_existing(
    State(state): State<AppState>,
    body: Bytes,
) -> AppResult<Json<Value>> {
    let payload: SimilarTransactionsReq = parse_json_or_default(&body)?;
    let threshold = if payload.threshold == 0.0 {
        0.72
    } else {
        payload.threshold.clamp(0.4, 1.0)
    };
    let cleaned_pattern = clean_bank_description(&payload.description);

    let items: Vec<SimilarTransactionItem> = state
        .run_db(move |conn| {
            let matches = find_similar_existing_transactions(
                conn,
                &payload.description,
                &payload.tx_type,
                payload.exclude_tx_id,
                payload.only_uncategorized,
                threshold,
            )?;
            Ok(matches
                .into_iter()
                .map(|(tx, similarity)| SimilarTransactionItem {
                    id: tx.id,
                    description: tx.description,
                    date: tx.date,
                    amount: tx.amount,
                    tx_type: tx.tx_type,
                    category_id: tx.category_id,
                    category_name: tx
                        .category
                        .map(|c| c.name)
                        .unwrap_or_else(|| "Sem categoria".to_string()),
                    similarity,
                })
                .collect())
        })
        .await?;

    Ok(Json(json!({
        "count": items.len(),
        "cleaned_pattern": cleaned_pattern,
        "items": items
    })))
}

async fn apply_bulk_categorization(
    State(state): State<AppState>,
    body: Bytes,
) -> AppResult<Json<Value>> {
    let payload: BulkCategorizeReq = parse_json_or_default(&body)?;

    let res = state
        .run_db(move |conn| {
            let Some(cat) = get_category_by_id(conn, payload.category_id)? else {
                return Err(AppError::not_found("Categoria informada não existe."));
            };

            let updated_count = if !payload.transaction_ids.is_empty() {
                let mut bind_params: Vec<rusqlite::types::Value> =
                    Vec::with_capacity(payload.transaction_ids.len() + 1);
                bind_params.push(payload.category_id.into());
                let placeholders: Vec<String> = payload
                    .transaction_ids
                    .iter()
                    .enumerate()
                    .map(|(i, id)| {
                        bind_params.push((*id).into());
                        format!("?{}", i + 2)
                    })
                    .collect();
                let sql = format!(
                    "UPDATE transactions
                     SET category_id = ?1, categorization_source = 'BULK', categorization_confidence = 1.0
                     WHERE id IN ({})",
                    placeholders.join(",")
                );
                conn.execute(&sql, rusqlite::params_from_iter(bind_params.iter()))?
            } else {
                0
            };

            let mut rule_id: Option<i64> = None;
            if payload.save_rule
                && (payload.rule_pattern.as_deref().is_some_and(|s| !s.is_empty())
                    || payload
                        .description_for_rule
                        .as_deref()
                        .is_some_and(|s| !s.is_empty()))
            {
                let desc = payload
                    .description_for_rule
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .or(payload.rule_pattern.as_deref())
                    .unwrap_or("");
                let tx_type = if payload.transaction_type.is_empty() {
                    cat.cat_type.as_str()
                } else {
                    payload.transaction_type.as_str()
                };
                if let Some(rule) = learn_or_update_rule(
                    conn,
                    desc,
                    tx_type,
                    payload.category_id,
                    payload.rule_pattern.as_deref(),
                    "CONTAINS",
                )? {
                    rule_id = Some(rule.id);
                }
            }

            Ok(json!({
                "status": "success",
                "updated_count": updated_count,
                "rule_id": rule_id,
                "message": format!(
                    "{} lançamento(s) atualizado(s) com a categoria '{}'.",
                    updated_count, cat.name
                )
            }))
        })
        .await?;

    Ok(Json(res))
}

async fn reprocess_uncategorized_transactions(
    State(state): State<AppState>,
) -> AppResult<Json<Value>> {
    let res = state
        .run_db(|conn| {
            let mut uncategorized: Vec<(i64, String, String, f64)> = Vec::new();
            {
                let mut stmt = conn.prepare_cached(
                    "SELECT id, description, type, amount FROM transactions WHERE category_id IS NULL",
                )?;
                let rows = stmt.query_map([], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })?;
                for r in rows {
                    uncategorized.push(r?);
                }
            }

            let total_before = uncategorized.len();
            if total_before == 0 {
                return Ok(json!({
                    "total_uncategorized_before": 0,
                    "categorized_count": 0,
                    "remaining_uncategorized": 0,
                    "message": "Não há transações sem categoria no momento."
                }));
            }

            let engine = CategorizationEngine::new(conn)?;
            let db_tx = conn.unchecked_transaction()?;
            let mut categorized_count = 0usize;

            {
                let mut up_stmt = db_tx.prepare(
                    "UPDATE transactions
                     SET category_id = ?1, normalized_description = ?2,
                         categorization_source = ?3, categorization_confidence = ?4
                     WHERE id = ?5",
                )?;
                for (id, desc, tx_type, amount) in uncategorized {
                    let pred = engine.predict(&desc, &tx_type, Some(amount));
                    if let Some(cid) = pred.category_id
                        && pred.confidence >= 0.68
                    {
                        up_stmt.execute(params![
                            cid,
                            pred.normalized_description,
                            pred.source,
                            pred.confidence,
                            id
                        ])?;
                        categorized_count += 1;
                    }
                }
            }
            db_tx.commit()?;

            let remaining = total_before - categorized_count;
            Ok(json!({
                "total_uncategorized_before": total_before,
                "categorized_count": categorized_count,
                "remaining_uncategorized": remaining,
                "message": format!(
                    "{} de {} transações foram categorizadas automaticamente!",
                    categorized_count, total_before
                )
            }))
        })
        .await?;

    Ok(Json(res))
}

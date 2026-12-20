use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Multipart, State},
    routing::post,
    Json, Router,
};
use rusqlite::params;
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};
use crate::models::ConfirmImportReq;
use crate::routes::{parse_json_or_default, AppState};
use crate::services::categorizer::{clean_bank_description, learn_or_update_rule};
use crate::services::recurrences::{
    find_matching_unpaid_occurrence, remove_auto_generated_placeholder_for_period,
    sync_recurring_amount_from_tx,
};
use crate::services::statement_parser::process_statement_file;
use crate::utils::{round2, utc_now_db};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/parse", post(parse_statement))
        .route("/confirm", post(confirm_import))
        // Allow bank statements up to 50 MB
        .layer(DefaultBodyLimit::max(50 * 1024 * 1024))
}

async fn parse_statement(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> AppResult<Json<Value>> {
    let mut filename = "statement.csv".to_string();
    let mut file_bytes: Option<Vec<u8>> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::bad_request(format!("Erro ao ler upload: {}", e)))?
    {
        if field.name() == Some("file") {
            if let Some(fname) = field.file_name()
                && !fname.is_empty()
            {
                filename = fname.to_string();
            }
            let data = field
                .bytes()
                .await
                .map_err(|e| AppError::bad_request(format!("Erro ao ler arquivo: {}", e)))?;
            file_bytes = Some(data.to_vec());
            break;
        }
    }

    let Some(bytes) = file_bytes else {
        return Err(AppError::bad_request("Nenhum arquivo enviado."));
    };
    if bytes.is_empty() {
        return Err(AppError::bad_request("O arquivo enviado está vazio."));
    }

    let fname_clone = filename.clone();
    let parsed = state
        .run_db(move |conn| process_statement_file(&bytes, &fname_clone, conn))
        .await?;

    Ok(Json(json!({
        "filename": filename,
        "total_found": parsed.transactions.len(),
        "is_credit_card_invoice": parsed.is_credit_card_invoice,
        "invoice_metadata": parsed.invoice_metadata,
        "transactions": parsed.transactions
    })))
}

async fn confirm_import(
    State(state): State<AppState>,
    body: Bytes,
) -> AppResult<Json<Value>> {
    let payload: ConfirmImportReq = parse_json_or_default(&body)?;
    if payload.transactions.is_empty() {
        return Err(AppError::bad_request(
            "Nenhuma transação selecionada para importação.",
        ));
    }

    let learn_rules_from_manual = payload.learn_rules_from_manual;
    let deduct_from_invoice_id = payload.deduct_from_invoice_id;
    let items = payload.transactions;

    let (created_count, reconciled_count, learned_rules_count, deducted_amount, invoice_remaining, invoice_removed) = state
        .run_db(move |conn| {
            let db_tx = conn.unchecked_transaction()?;

            let invoice_current_amount: Option<f64> = if let Some(deduct_id) = deduct_from_invoice_id {
                let mut stmt = db_tx.prepare(
                    "SELECT amount FROM transactions WHERE id = ?1 AND type = 'EXPENSE' LIMIT 1",
                )?;
                let mut rows = stmt.query_map(params![deduct_id], |r| r.get(0))?;
                match rows.next() {
                    Some(r) => Some(r?),
                    None => {
                        return Err(AppError::bad_request(
                            "Fatura selecionada para abatimento não encontrada.",
                        ));
                    }
                }
            } else {
                None
            };

            let mut created = 0usize;
            let mut reconciled = 0usize;
            let mut learned = 0usize;
            let mut total_expense_imported = 0.0f64;
            let now = utc_now_db();

            let mut rules_to_learn: Vec<(String, String, i64)> = Vec::new();

            {
                let mut stmt = db_tx.prepare(
                    "INSERT INTO transactions
                     (date, description, normalized_description, external_id, amount, type, sub_type,
                      category_id, payment_method, notes, categorization_source,
                      categorization_confidence, recurring_id, recurring_period, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                )?;

                for item in items {
                    let description = item
                        .description
                        .as_deref()
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let tx_type = item
                        .tx_type
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .unwrap_or("EXPENSE")
                        .to_uppercase();
                    let sub_type = item
                        .sub_type
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .unwrap_or("REGULAR")
                        .to_uppercase();
                    let cat_source = item
                        .categorization_source
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "IMPORT".to_string());
                    let clean_desc = clean_bank_description(&description);
                    let date_str = item.date.unwrap_or_default();
                    let amount = round2(item.amount.unwrap_or(0.0));
                    let payment_method = item
                        .payment_method
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "PIX".to_string());
                    let notes = item
                        .notes
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "Importado via Extrato Bancário".to_string());

                    let (final_rec_id, final_rec_period) = if item.recurring_id.is_some() {
                        (item.recurring_id, item.recurring_period)
                    } else if !date_str.is_empty()
                        && let Some((rid, rperiod)) = find_matching_unpaid_occurrence(
                            &db_tx,
                            &date_str,
                            &description,
                            amount,
                            &tx_type,
                        )?
                    {
                        (Some(rid), Some(rperiod))
                    } else {
                        (None, None)
                    };

                    if let (Some(rid), Some(rperiod)) = (final_rec_id, &final_rec_period) {
                        remove_auto_generated_placeholder_for_period(&db_tx, rid, rperiod, None)?;
                    }

                    stmt.execute(params![
                        date_str,
                        description,
                        clean_desc,
                        item.external_id,
                        amount,
                        tx_type,
                        sub_type,
                        item.category_id,
                        payment_method,
                        notes,
                        cat_source,
                        item.categorization_confidence,
                        final_rec_id,
                        final_rec_period,
                        now
                    ])?;
                    let inserted_id = db_tx.last_insert_rowid();
                    if let Some(rid) = final_rec_id {
                        let _ = sync_recurring_amount_from_tx(
                            &db_tx,
                            rid,
                            &date_str,
                            amount,
                            Some(inserted_id),
                        )?;
                    }

                    created += 1;
                    if tx_type == "EXPENSE" && amount > 0.0 {
                        total_expense_imported = round2(total_expense_imported + amount);
                    }
                    if final_rec_id.is_some() {
                        reconciled += 1;
                    }

                    if let Some(cid) = item.category_id
                        && (item.learn_rule
                            || (learn_rules_from_manual
                                && (cat_source == "MANUAL" || cat_source == "BULK")))
                    {
                        rules_to_learn.push((description, tx_type, cid));
                    }
                }
            }

            let mut deducted = 0.0f64;
            let mut inv_remaining: Option<f64> = None;
            let mut inv_removed = false;

            if let (Some(deduct_id), Some(current_inv_amt)) =
                (deduct_from_invoice_id, invoice_current_amount)
                && total_expense_imported > 0.0
            {
                deducted = total_expense_imported;
                let remaining = round2(current_inv_amt - total_expense_imported);
                if remaining <= 0.009 {
                    db_tx.execute("DELETE FROM transactions WHERE id = ?1", params![deduct_id])?;
                    inv_remaining = Some(0.0);
                    inv_removed = true;
                } else {
                    db_tx.execute(
                        "UPDATE transactions SET amount = ?1 WHERE id = ?2",
                        params![remaining, deduct_id],
                    )?;
                    inv_remaining = Some(remaining);
                }
            }

            for (desc, tx_type, cid) in rules_to_learn {
                if learn_or_update_rule(&db_tx, &desc, &tx_type, cid, None, "CONTAINS")?.is_some() {
                    learned += 1;
                }
            }

            db_tx.commit()?;
            Ok((
                created,
                reconciled,
                learned,
                deducted,
                inv_remaining,
                inv_removed,
            ))
        })
        .await?;

    let message = if deducted_amount > 0.0 {
        if invoice_removed {
            format!(
                "{} transações importadas e fatura totalmente abatida (R$ {:.2})!",
                created_count, deducted_amount
            )
        } else {
            format!(
                "{} transações importadas com abatimento de R$ {:.2} na fatura!",
                created_count, deducted_amount
            )
        }
    } else {
        format!("{} transações importadas com sucesso!", created_count)
    };

    Ok(Json(json!({
        "status": "success",
        "imported_count": created_count,
        "reconciled_count": reconciled_count,
        "learned_rules_count": learned_rules_count,
        "deducted_amount": deducted_amount,
        "invoice_remaining": invoice_remaining,
        "invoice_removed": invoice_removed,
        "message": message
    })))
}

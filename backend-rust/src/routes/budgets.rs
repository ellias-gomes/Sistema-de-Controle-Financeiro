use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{delete, get, post},
    Json, Router,
};
use rusqlite::params;
use serde::Deserialize;

use crate::db::{get_category_by_id, map_budget};
use crate::error::{AppError, AppResult};
use crate::models::{BudgetOverview, CategoryBudget, CategoryBudgetCreateReq};
use crate::routes::{parse_json, AppState};
use crate::services::analytics::get_budgets_summary;
use crate::utils::utc_now_db;

#[derive(Debug, Deserialize)]
pub struct BudgetQuery {
    pub month: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/summary", get(summary))
        .route("/", post(set_category_budget))
        .route("/{category_id}", delete(delete_category_budget))
}

async fn summary(
    State(state): State<AppState>,
    Query(q): Query<BudgetQuery>,
) -> AppResult<Json<BudgetOverview>> {
    let month = q.month.filter(|s| !s.is_empty());
    let overview = state
        .run_db(move |conn| get_budgets_summary(conn, month.as_deref()))
        .await?;
    Ok(Json(overview))
}

async fn set_category_budget(
    State(state): State<AppState>,
    body: Bytes,
) -> AppResult<Json<CategoryBudget>> {
    let payload: CategoryBudgetCreateReq = parse_json(&body)?;
    if payload.monthly_limit <= 0.0 {
        return Err(AppError::bad_request(
            "O limite mensal deve ser maior que zero.",
        ));
    }

    let budget = state
        .run_db(move |conn| {
            let Some(cat) = get_category_by_id(conn, payload.category_id)? else {
                return Err(AppError::not_found("Categoria não encontrada."));
            };
            if cat.cat_type != "EXPENSE" {
                return Err(AppError::bad_request(
                    "Limites de orçamento só podem ser aplicados a categorias de DESPESA.",
                ));
            }

            let existing_id: Option<i64> = {
                let mut stmt = conn.prepare_cached(
                    "SELECT id FROM category_budgets WHERE category_id = ?1 LIMIT 1",
                )?;
                let mut rows = stmt.query_map(params![payload.category_id], |r| r.get(0))?;
                match rows.next() {
                    Some(r) => Some(r?),
                    None => None,
                }
            };

            let now = utc_now_db();
            let id = if let Some(eid) = existing_id {
                conn.execute(
                    "UPDATE category_budgets SET monthly_limit = ?1, updated_at = ?2 WHERE id = ?3",
                    params![payload.monthly_limit, now, eid],
                )?;
                eid
            } else {
                conn.execute(
                    "INSERT INTO category_budgets (category_id, monthly_limit, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?3)",
                    params![payload.category_id, payload.monthly_limit, now],
                )?;
                conn.last_insert_rowid()
            };

            let b = conn.query_row(
                "SELECT id, category_id, monthly_limit, created_at, updated_at FROM category_budgets WHERE id = ?1",
                params![id],
                map_budget,
            )?;
            Ok(b)
        })
        .await?;

    Ok(Json(budget))
}

async fn delete_category_budget(
    State(state): State<AppState>,
    Path(category_id): Path<i64>,
) -> AppResult<StatusCode> {
    state
        .run_db(move |conn| {
            let affected = conn.execute(
                "DELETE FROM category_budgets WHERE category_id = ?1",
                params![category_id],
            )?;
            if affected == 0 {
                return Err(AppError::not_found(
                    "Orçamento não encontrado para esta categoria.",
                ));
            }
            Ok(())
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};
use rusqlite::params;
use serde::Deserialize;

use crate::db::{get_category_by_id, load_all_categories};
use crate::error::{AppError, AppResult};
use crate::models::{Category, CategoryCreateReq, CategoryUpdateReq};
use crate::routes::{parse_json, AppState};
use crate::serde_helpers::Patch;
use crate::utils::{truncate_chars, utc_now_db};

#[derive(Debug, Deserialize)]
pub struct CategoryListQuery {
    #[serde(rename = "type")]
    pub cat_type: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_categories).post(create_category))
        .route(
            "/{category_id}",
            get(read_category)
                .put(update_category)
                .delete(delete_category),
        )
}

async fn list_categories(
    State(state): State<AppState>,
    Query(query): Query<CategoryListQuery>,
) -> AppResult<Json<Vec<Category>>> {
    let cat_type = query.cat_type.filter(|t| !t.is_empty());
    let items = state
        .run_db(move |conn| load_all_categories(conn, cat_type.as_deref()))
        .await?;
    Ok(Json(items))
}

async fn read_category(
    State(state): State<AppState>,
    Path(category_id): Path<i64>,
) -> AppResult<Json<Category>> {
    let cat = state
        .run_db(move |conn| get_category_by_id(conn, category_id))
        .await?
        .ok_or_else(|| AppError::not_found("Categoria não encontrada"))?;
    Ok(Json(cat))
}

async fn create_category(
    State(state): State<AppState>,
    body: Bytes,
) -> AppResult<(StatusCode, Json<Category>)> {
    let payload: CategoryCreateReq = parse_json(&body)?;

    let name = truncate_chars(payload.name.trim(), 100);
    if name.is_empty() {
        return Err(AppError::bad_request("Informe o nome da categoria."));
    }
    let cat_type = payload.cat_type.trim().to_uppercase();
    if cat_type != "INCOME" && cat_type != "EXPENSE" {
        return Err(AppError::bad_request(
            "Tipo de categoria deve ser INCOME ou EXPENSE.",
        ));
    }
    let color = if payload.color.is_empty() {
        "#6366F1".to_string()
    } else {
        payload.color
    };
    let icon = if payload.icon.is_empty() {
        "Tag".to_string()
    } else {
        payload.icon
    };
    let is_essential = payload.is_essential;
    let is_invoice = if cat_type == "EXPENSE" {
        payload.is_invoice
    } else {
        false
    };

    let created = state
        .run_db(move |conn| {
            let exists: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM categories WHERE lower(name) = lower(?1))",
                params![name],
                |r| r.get(0),
            )?;
            if exists {
                return Err(AppError::bad_request(
                    "Já existe uma categoria com este nome",
                ));
            }
            let now = utc_now_db();
            conn.execute(
                "INSERT INTO categories (name, type, color, icon, is_essential, is_invoice, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![name, cat_type, color, icon, is_essential, is_invoice, now],
            )?;
            let id = conn.last_insert_rowid();
            get_category_by_id(conn, id)?
                .ok_or_else(|| AppError::internal("Falha ao recuperar categoria criada"))
        })
        .await?;

    Ok((StatusCode::CREATED, Json(created)))
}

async fn update_category(
    State(state): State<AppState>,
    Path(category_id): Path<i64>,
    body: Bytes,
) -> AppResult<Json<Category>> {
    let payload: CategoryUpdateReq = parse_json(&body)?;

    // Validate before touching DB
    let new_name = match payload.name {
        Patch::Missing => None,
        Patch::Null => return Err(AppError::bad_request("O nome da categoria não pode ser vazio.")),
        Patch::Value(v) => {
            let trimmed = truncate_chars(v.trim(), 100);
            if trimmed.is_empty() {
                return Err(AppError::bad_request(
                    "O nome da categoria não pode ser vazio.",
                ));
            }
            Some(trimmed)
        }
    };
    let new_type = match payload.cat_type {
        Patch::Missing => None,
        Patch::Null => {
            return Err(AppError::bad_request(
                "Tipo de categoria deve ser INCOME ou EXPENSE.",
            ))
        }
        Patch::Value(v) => {
            let up = v.trim().to_uppercase();
            if up != "INCOME" && up != "EXPENSE" {
                return Err(AppError::bad_request(
                    "Tipo de categoria deve ser INCOME ou EXPENSE.",
                ));
            }
            Some(up)
        }
    };
    let new_color = match payload.color {
        Patch::Value(v) => Some(v),
        _ => None,
    };
    let new_icon = match payload.icon {
        Patch::Value(v) => Some(v),
        _ => None,
    };
    let new_is_essential = match payload.is_essential {
        Patch::Value(v) => Some(v),
        _ => None,
    };
    let new_is_invoice = match payload.is_invoice {
        Patch::Value(v) => Some(v),
        _ => None,
    };

    let updated = state
        .run_db(move |conn| {
            let Some(existing) = get_category_by_id(conn, category_id)? else {
                return Err(AppError::not_found("Categoria não encontrada"));
            };

            let final_name = new_name.unwrap_or(existing.name);
            let final_type = new_type.unwrap_or(existing.cat_type);
            let final_color = new_color.unwrap_or(existing.color);
            let final_icon = new_icon.unwrap_or(existing.icon);
            let final_is_essential = new_is_essential.unwrap_or(existing.is_essential);
            let final_is_invoice = if final_type == "INCOME" {
                false
            } else {
                new_is_invoice.unwrap_or(existing.is_invoice)
            };

            let dup: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM categories WHERE lower(name) = lower(?1) AND id != ?2)",
                params![final_name, category_id],
                |r| r.get(0),
            )?;
            if dup {
                return Err(AppError::bad_request(
                    "Já existe uma categoria com este nome",
                ));
            }

            conn.execute(
                "UPDATE categories
                 SET name = ?1, type = ?2, color = ?3, icon = ?4, is_essential = ?5, is_invoice = ?6
                 WHERE id = ?7",
                params![
                    final_name,
                    final_type,
                    final_color,
                    final_icon,
                    final_is_essential,
                    final_is_invoice,
                    category_id
                ],
            )?;

            get_category_by_id(conn, category_id)?
                .ok_or_else(|| AppError::not_found("Categoria não encontrada"))
        })
        .await?;

    Ok(Json(updated))
}

async fn delete_category(
    State(state): State<AppState>,
    Path(category_id): Path<i64>,
) -> AppResult<StatusCode> {
    state
        .run_db(move |conn| {
            let exists: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM categories WHERE id = ?1)",
                params![category_id],
                |r| r.get(0),
            )?;
            if !exists {
                return Err(AppError::not_found("Categoria não encontrada"));
            }

            let tx = conn.unchecked_transaction()?;
            // Explicitly detach transactions so they survive with category_id = NULL
            tx.execute(
                "UPDATE transactions SET category_id = NULL WHERE category_id = ?1",
                params![category_id],
            )?;
            tx.execute(
                "DELETE FROM categories WHERE id = ?1",
                params![category_id],
            )?;
            tx.commit()?;
            Ok(())
        })
        .await?;

    Ok(StatusCode::NO_CONTENT)
}

pub mod budgets;
pub mod categories;
pub mod categorization;
pub mod dashboard;
pub mod import_statements;
pub mod investments;
pub mod projections;
pub mod recurrences;
pub mod transactions;

use std::path::PathBuf;

use axum::{
    body::Bytes,
    extract::{Path, Request, State},
    http::{header, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde::de::DeserializeOwned;
use serde_json::json;
use tower_http::{compression::CompressionLayer, normalize_path::NormalizePath};

use crate::db::DbPool;
use crate::error::{AppError, AppResult};

#[derive(Clone)]
pub struct AppState {
    pub pool: DbPool,
    pub frontend_dist: PathBuf,
}

impl AppState {
    pub async fn run_db<F, T>(&self, f: F) -> AppResult<T>
    where
        F: FnOnce(&rusqlite::Connection) -> AppResult<T> + Send + 'static,
        T: Send + 'static,
    {
        let pool = self.pool.clone();
        tokio::task::spawn_blocking(move || {
            let conn = pool.get()?;
            f(&conn)
        })
        .await?
    }
}

pub fn parse_json<T: DeserializeOwned>(body: &Bytes) -> AppResult<T> {
    if body.is_empty() {
        return Err(AppError::bad_request("Corpo JSON inválido."));
    }
    serde_json::from_slice(body)
        .map_err(|e| AppError::bad_request(format!("Corpo JSON inválido: {}", e)))
}

pub fn parse_json_or_default<T: DeserializeOwned + Default>(body: &Bytes) -> AppResult<T> {
    if body.is_empty() || body.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok(T::default());
    }
    serde_json::from_slice(body)
        .map_err(|e| AppError::bad_request(format!("Corpo JSON inválido: {}", e)))
}

pub fn build_router(state: AppState) -> Router {
    let api_router = Router::new()
        .route("/health", get(health_check))
        .nest("/dashboard", dashboard::router())
        .nest("/transactions", transactions::router())
        .nest("/categories", categories::router())
        .nest("/projections", projections::router())
        .nest("/import", import_statements::router())
        .nest("/budgets", budgets::router())
        .nest("/categorization", categorization::router())
        .nest("/recurrences", recurrences::router())
        .nest("/investments", investments::router())
        .fallback(api_not_found);

    Router::new()
        .nest("/api", api_router)
        .route("/", get(serve_spa_root))
        .route("/{*full_path}", get(serve_spa_path))
        .layer(CompressionLayer::new())
        .layer(middleware::from_fn(cors_and_cache_headers))
        .with_state(state)
}

/// Wraps the Axum router with `NormalizePath::trim_trailing_slash` so both
/// `/api/transactions` and `/api/transactions/` route identically (like Flask's `strict_slashes = False`).
pub fn build_app(state: AppState) -> NormalizePath<Router> {
    NormalizePath::trim_trailing_slash(build_router(state))
}

async fn health_check() -> Json<serde_json::Value> {
    Json(json!({
        "status": "ok",
        "app": "Controle Financeiro Pessoal",
        "version": "2.0.0",
        "engine": "rust"
    }))
}

async fn api_not_found() -> Response {
    (StatusCode::NOT_FOUND, Json(json!({ "detail": "Not Found" }))).into_response()
}

async fn cors_and_cache_headers(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();

    if req.method() == Method::OPTIONS {
        let req_headers = req
            .headers()
            .get(header::ACCESS_CONTROL_REQUEST_HEADERS)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("Content-Type, Cache-Control, Pragma")
            .to_string();

        let mut resp = StatusCode::OK.into_response();
        let headers = resp.headers_mut();
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static("GET, POST, PUT, DELETE, OPTIONS"),
        );
        if let Ok(val) = HeaderValue::from_str(&req_headers) {
            headers.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, val);
        }
        return resp;
    }

    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, PUT, DELETE, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Content-Type, Cache-Control, Pragma"),
    );

    if path.starts_with("/api") || !path.starts_with("/assets") {
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-cache, no-store, must-revalidate, max-age=0"),
        );
        headers.insert(header::PRAGMA, HeaderValue::from_static("no-cache"));
        headers.insert(header::EXPIRES, HeaderValue::from_static("0"));
    } else {
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=31536000, immutable"),
        );
    }

    resp
}

async fn serve_spa_root(State(state): State<AppState>) -> Response {
    serve_spa_internal(&state.frontend_dist, "").await
}

async fn serve_spa_path(
    State(state): State<AppState>,
    Path(full_path): Path<String>,
) -> Response {
    serve_spa_internal(&state.frontend_dist, &full_path).await
}

async fn serve_spa_internal(frontend_dist: &PathBuf, full_path: &str) -> Response {
    if full_path == "api" || full_path.starts_with("api/") {
        return api_not_found().await;
    }

    let Ok(dist_root) = tokio::fs::canonicalize(frontend_dist).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "detail": "Frontend build not found" })),
        )
            .into_response();
    };
    if !dist_root.is_dir() {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "detail": "Frontend build not found" })),
        )
            .into_response();
    }

    let clean_rel = full_path.trim_start_matches('/');
    if !clean_rel.is_empty() {
        let candidate_raw = dist_root.join(clean_rel);
        if let Ok(candidate) = tokio::fs::canonicalize(&candidate_raw).await
            && candidate.starts_with(&dist_root)
            && candidate.is_file()
            && let Ok(bytes) = tokio::fs::read(&candidate).await
        {
            let mime = mime_guess::from_path(&candidate).first_or_octet_stream();
            return (
                StatusCode::OK,
                [(header::CONTENT_TYPE, mime.as_ref().to_string())],
                bytes,
            )
                .into_response();
        }
    }

    let index_file = dist_root.join("index.html");
    if let Ok(bytes) = tokio::fs::read(&index_file).await {
        return (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
            bytes,
        )
            .into_response();
    }

    (
        StatusCode::NOT_FOUND,
        Json(json!({ "detail": "Frontend build not found" })),
    )
        .into_response()
}

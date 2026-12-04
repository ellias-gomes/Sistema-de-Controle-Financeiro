use axum::{
    extract::{Query, State},
    routing::get,
    Json, Router,
};
use serde::Deserialize;

use crate::error::AppResult;
use crate::models::DashboardOverview;
use crate::routes::AppState;
use crate::services::analytics::get_dashboard_overview;

#[derive(Debug, Deserialize)]
pub struct DashboardQuery {
    pub month: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new().route("/overview", get(get_overview))
}

async fn get_overview(
    State(state): State<AppState>,
    Query(query): Query<DashboardQuery>,
) -> AppResult<Json<DashboardOverview>> {
    let month = query.month.filter(|m| !m.is_empty());
    let overview = state
        .run_db(move |conn| get_dashboard_overview(conn, month.as_deref()))
        .await?;
    Ok(Json(overview))
}

use axum::{
    body::Bytes,
    extract::{Query, State},
    routing::get,
    Json, Router,
};
use serde::Deserialize;

use crate::error::{AppError, AppResult};
use crate::models::{
    EmergencyFundOverview, InflationProjectionReq, InflationProjectionResponse,
};
use crate::routes::{parse_json_or_default, AppState};
use crate::services::analytics::{calculate_emergency_fund, calculate_inflation_projection};
use crate::utils::parse_bool_query;

#[derive(Debug, Deserialize)]
pub struct InflationQuery {
    pub annual_rate: Option<String>,
    pub months_ahead: Option<String>,
    pub lookback_months: Option<String>,
    pub include_discretionary: Option<String>,
    pub baseline_mode: Option<String>,
    pub exclude_current_month: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct EmergencyFundQuery {
    pub lookback_months: Option<String>,
    pub annual_rate: Option<String>,
    pub custom_liquid_assets: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/inflation",
            get(project_inflation_get).post(project_inflation_post),
        )
        .route("/emergency-fund", get(get_emergency_fund_overview))
}

async fn project_inflation_post(
    State(state): State<AppState>,
    body: Bytes,
) -> AppResult<Json<InflationProjectionResponse>> {
    let req: InflationProjectionReq = parse_json_or_default(&body)?;
    let res = state
        .run_db(move |conn| calculate_inflation_projection(conn, &req))
        .await?;
    Ok(Json(res))
}

async fn project_inflation_get(
    State(state): State<AppState>,
    Query(q): Query<InflationQuery>,
) -> AppResult<Json<InflationProjectionResponse>> {
    let annual_rate = match q.annual_rate.as_deref().filter(|s| !s.is_empty()) {
        Some(v) => v
            .parse::<f64>()
            .map_err(|_| AppError::bad_request("annual_rate inválido"))?,
        None => 4.5,
    };
    let months_ahead = match q.months_ahead.as_deref().filter(|s| !s.is_empty()) {
        Some(v) => v
            .parse::<i64>()
            .map_err(|_| AppError::bad_request("months_ahead inválido"))?,
        None => 12,
    };
    let lookback_months = match q.lookback_months.as_deref().filter(|s| !s.is_empty()) {
        Some(v) => v
            .parse::<i64>()
            .map_err(|_| AppError::bad_request("lookback_months inválido"))?,
        None => 3,
    };
    let include_discretionary =
        parse_bool_query(q.include_discretionary.as_deref()).unwrap_or(true);
    let exclude_current_month =
        parse_bool_query(q.exclude_current_month.as_deref()).unwrap_or(false);
    let baseline_mode = q
        .baseline_mode
        .filter(|s| !s.is_empty())
        .or_else(|| Some("average_months".to_string()));

    let req = InflationProjectionReq {
        annual_rate,
        months_ahead,
        lookback_months,
        include_discretionary,
        baseline_mode,
        selected_month: None,
        custom_baseline: None,
        exclude_current_month,
    };

    let res = state
        .run_db(move |conn| calculate_inflation_projection(conn, &req))
        .await?;
    Ok(Json(res))
}

async fn get_emergency_fund_overview(
    State(state): State<AppState>,
    Query(q): Query<EmergencyFundQuery>,
) -> AppResult<Json<EmergencyFundOverview>> {
    let lookback_months = match q.lookback_months.as_deref().filter(|s| !s.is_empty()) {
        Some(v) => v
            .parse::<i64>()
            .map_err(|_| AppError::bad_request("lookback_months inválido"))?
            .clamp(1, 60) as usize,
        None => 3,
    };
    let annual_rate = match q.annual_rate.as_deref().filter(|s| !s.is_empty()) {
        Some(v) => v
            .parse::<f64>()
            .map_err(|_| AppError::bad_request("annual_rate inválido"))?
            .clamp(0.0, 100.0),
        None => 4.5,
    };
    let custom_liquid_assets = match q.custom_liquid_assets.as_deref().filter(|s| !s.is_empty()) {
        Some(v) => Some(
            v.parse::<f64>()
                .map_err(|_| AppError::bad_request("custom_liquid_assets inválido"))?,
        ),
        None => None,
    };

    let res = state
        .run_db(move |conn| {
            calculate_emergency_fund(conn, lookback_months, annual_rate, custom_liquid_assets)
        })
        .await?;
    Ok(Json(res))
}

use std::path::PathBuf;

use axum::{
    body::Body,
    http::{header, Method, Request, StatusCode},
};
use finflow_backend::db::{ensure_schema_migrations, init_in_memory_pool};
use finflow_backend::routes::{build_app, AppState};
use finflow_backend::services::categorizer::{
    clean_bank_description, compute_similarity, learn_or_update_rule, sequence_matcher_ratio,
    CategorizationEngine,
};
use finflow_backend::services::statement_parser::process_statement_file;
use http_body_util::BodyExt;
use rusqlite::Connection;
use serde_json::{json, Value};
use tower::ServiceExt;

fn test_app() -> (
    tower_http::normalize_path::NormalizePath<axum::Router>,
    finflow_backend::db::DbPool,
) {
    let pool = init_in_memory_pool().expect("in-memory pool");
    let state = AppState {
        pool: pool.clone(),
        frontend_dist: PathBuf::from("../frontend/dist"),
    };
    (build_app(state), pool)
}

async fn send_json(
    app: &tower_http::normalize_path::NormalizePath<axum::Router>,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let req_builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");

    let req = match body {
        Some(v) => req_builder
            .body(Body::from(serde_json::to_vec(&v).unwrap()))
            .unwrap(),
        None => req_builder.body(Body::empty()).unwrap(),
    };

    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json_val = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::String(
            String::from_utf8_lossy(&bytes).to_string(),
        ))
    };
    (status, json_val)
}

async fn get_cat_id(
    app: &tower_http::normalize_path::NormalizePath<axum::Router>,
    name: &str,
) -> i64 {
    let (status, cats) = send_json(app, Method::GET, "/api/categories/", None).await;
    assert_eq!(status, StatusCode::OK);
    cats.as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == name)
        .unwrap_or_else(|| panic!("Category '{}' not found", name))["id"]
        .as_i64()
        .unwrap()
}

#[tokio::test]
async fn test_01_legacy_migration_and_category_delete_preserves_transactions() {
    // Test idempotent migration on a legacy schema missing new columns
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE categories (
            id INTEGER PRIMARY KEY,
            name VARCHAR(100) NOT NULL,
            type VARCHAR(20) NOT NULL,
            color VARCHAR(20),
            icon VARCHAR(50),
            is_essential BOOLEAN,
            created_at DATETIME
        );
        CREATE TABLE transactions (
            id INTEGER PRIMARY KEY,
            description VARCHAR(255) NOT NULL,
            amount FLOAT NOT NULL,
            date VARCHAR(10) NOT NULL,
            type VARCHAR(20) NOT NULL,
            sub_type VARCHAR(30) NOT NULL,
            payment_method VARCHAR(50),
            notes TEXT,
            created_at DATETIME,
            category_id INTEGER
        );
        INSERT INTO transactions (description, amount, date, type, sub_type)
        VALUES ('PIX ENVIADO - DROGASIL 05/10', 45.0, '2026-10-05', 'EXPENSE', 'REGULAR');",
    )
    .unwrap();
    ensure_schema_migrations(&conn).unwrap();

    let norm: String = conn
        .query_row(
            "SELECT normalized_description FROM transactions WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(norm, "drogasil");

    // HTTP test: create category + transaction, delete category -> transaction survives with category_id = null
    let (app, _) = test_app();
    let (st, cat) = send_json(
        &app,
        Method::POST,
        "/api/categories/",
        Some(json!({
            "name": "Temp Categoria",
            "type": "EXPENSE",
            "color": "#123456",
            "icon": "Tag",
            "is_essential": false
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let cat_id = cat["id"].as_i64().unwrap();

    let (st, tx) = send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "Compra Teste",
            "amount": 50.0,
            "date": "2026-11-10",
            "type": "EXPENSE",
            "category_id": cat_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(tx["category_id"], cat_id);
    assert_eq!(tx["normalized_description"], "compra teste");
    let tx_id = tx["id"].as_i64().unwrap();

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/categories/{}", cat_id),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    let (st, surviving_tx) = send_json(
        &app,
        Method::GET,
        &format!("/api/transactions/{}", tx_id),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(surviving_tx["category_id"].is_null());
}

#[tokio::test]
async fn test_02_bank_description_cleaning_and_similarity_engine() {
    let cleaned = clean_bank_description("PIX ENVIADO - Maria Clara Maquiagem 15/10 *4829");
    assert!(
        cleaned.contains("maria clara maquiagem"),
        "cleaned was: {}",
        cleaned
    );

    let cleaned_drogasil = clean_bank_description("COMPRA CARTAO *1234 DROGASIL 05/10");
    assert_eq!(cleaned_drogasil, "drogasil");

    // Verify SequenceMatcher parity
    let ratio = sequence_matcher_ratio("drogasil", "drogasil");
    assert!((ratio - 1.0).abs() < 1e-9);
    assert!(compute_similarity("drogasil", "drogasil", Some(92.0), Some(89.90)) >= 0.99);

    let (app, pool) = test_app();
    let saude_id = get_cat_id(&app, "Saúde & Farmácia").await;
    let compras_id = get_cat_id(&app, "Compras Pessoais").await;

    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/transactions",
        Some(json!({
            "description": "Drogasil Filial 42",
            "amount": 89.90,
            "date": "2026-10-05",
            "type": "EXPENSE",
            "category_id": saude_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (st, pred) = send_json(
        &app,
        Method::POST,
        "/api/categorization/suggest",
        Some(json!({
            "description": "COMPRA NO DEBITO *9912 DROGASIL 12/11",
            "type": "EXPENSE",
            "amount": 92.00
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(pred["category_id"], saude_id);
    assert_eq!(pred["source"], "SIMILARITY");
    assert!(pred["confidence"].as_f64().unwrap() >= 0.85);

    // Learn user rule and verify Tier-1 priority
    {
        let conn = pool.get().unwrap();
        learn_or_update_rule(
            &conn,
            "PIX ENVIADO ANA BEATRIZ",
            "EXPENSE",
            compras_id,
            None,
            "CONTAINS",
        )
        .unwrap();
        let engine = CategorizationEngine::new(&conn).unwrap();
        let pred_rule = engine.predict("PIX ENVIADO - ANA BEATRIZ 15/11", "EXPENSE", Some(100.0));
        assert_eq!(pred_rule.category_id, Some(compras_id));
        assert_eq!(pred_rule.source, "RULE");
        assert_eq!(pred_rule.confidence, 1.0);
    }
}

#[tokio::test]
async fn test_03_duplicate_detection_avoids_pix_prefix_false_positives_and_ofx() {
    let (app, pool) = test_app();
    let outros_id = get_cat_id(&app, "Outros Gastos").await;

    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "PIX ENVIADO - JOAO SILVA",
            "amount": 100.0,
            "date": "2026-11-10",
            "type": "EXPENSE",
            "category_id": outros_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let csv_content = "Data;Descricao;Valor\n\
         10/11/2026;PIX ENVIADO - JOAO SILVA;-100,00\n\
         10/11/2026;PIX ENVIADO - MARIA CLARA;-100,00\n";

    let conn = pool.get().unwrap();
    let parsed = process_statement_file(csv_content.as_bytes(), "extrato.csv", &conn).unwrap();
    assert_eq!(parsed.len(), 2);
    assert!(parsed[0].is_duplicate);
    assert!(!parsed[1].is_duplicate);

    // Also test OFX parsing
    let ofx_content = "<OFX><BANKMSGSRSV1><STMTTRNRS><STMTRS><BANKTRANLIST>\
        <STMTTRN><TRNTYPE>DEBIT<DTPOSTED>20261112120000<TRNAMT>-49.90<FITID>FIT999<MEMO>NETFLIX ASSINATURA\
        <STMTTRN><TRNTYPE>CREDIT<DTPOSTED>20261105120000<TRNAMT>5000.00<FITID>FIT1000<NAME>SALARIO EMPRESA\
        </BANKTRANLIST></STMTRS></STMTTRNRS></BANKMSGSRSV1></OFX>";
    let ofx_parsed = process_statement_file(ofx_content.as_bytes(), "banco.ofx", &conn).unwrap();
    assert_eq!(ofx_parsed.len(), 2);
    assert_eq!(ofx_parsed[0].tx_type, "EXPENSE");
    assert_eq!(ofx_parsed[0].amount, 49.90);
    assert_eq!(ofx_parsed[0].date, "2026-11-12");
    assert_eq!(ofx_parsed[0].external_id.as_deref(), Some("FIT999"));
    assert_eq!(ofx_parsed[1].tx_type, "INCOME");
    assert_eq!(ofx_parsed[1].sub_type, "SALARY");
}

#[tokio::test]
async fn test_04_recurring_cost_day_15_lifecycle_and_statement_reconciliation() {
    let (app, pool) = test_app();
    let compras_id = get_cat_id(&app, "Compras Pessoais").await;

    let (st, rec_out) = send_json(
        &app,
        Method::POST,
        "/api/recurrences/",
        Some(json!({
            "title": "Maquiagem da Namorada",
            "description": "PIX Namorada Maquiagem",
            "match_keywords": "maria clara, maquiagem, namorada",
            "amount": 100.0,
            "is_variable_amount": false,
            "type": "EXPENSE",
            "sub_type": "REGULAR",
            "category_id": compras_id,
            "payment_method": "PIX",
            "kind": "FIXED_PERSONAL",
            "frequency": "MONTHLY",
            "day_of_month": 15,
            "start_date": "2026-01-01"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(rec_out["monthly_equivalent"], 100.0);
    assert_eq!(rec_out["annualized_amount"], 1200.0);
    let rec_id = rec_out["id"].as_i64().unwrap();

    // Month overview 2026-11
    let (st, summary_nov) = send_json(
        &app,
        Method::GET,
        "/api/recurrences/month-overview?month=2026-11",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(summary_nov["total_fixed_expenses"], 100.0);
    assert_eq!(summary_nov["pending_expenses"], 100.0);
    assert_eq!(summary_nov["occurrences"].as_array().unwrap().len(), 1);
    assert_eq!(summary_nov["occurrences"][0]["due_date"], "2026-11-15");

    // Confirm 2026-11
    let (st, tx_confirmed) = send_json(
        &app,
        Method::POST,
        &format!("/api/recurrences/{}/confirm", rec_id),
        Some(json!({
            "period": "2026-11",
            "date": "2026-11-15",
            "actual_amount": 100.0
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(tx_confirmed["recurring_id"], rec_id);
    assert_eq!(tx_confirmed["amount"], 100.0);

    let (_, summary_nov_after) = send_json(
        &app,
        Method::GET,
        "/api/recurrences/month-overview?month=2026-11",
        None,
    )
    .await;
    assert_eq!(summary_nov_after["paid_expenses"], 100.0);
    assert_eq!(summary_nov_after["pending_expenses"], 0.0);
    assert_eq!(summary_nov_after["occurrences"][0]["status"], "PAID");

    // Skip 2026-12
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/recurrences/{}/skip", rec_id),
        Some(json!({
            "period": "2026-12",
            "reason": "Presente de Natal antecipado"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (_, summary_dec) = send_json(
        &app,
        Method::GET,
        "/api/recurrences/month-overview?month=2026-12",
        None,
    )
    .await;
    assert_eq!(summary_dec["occurrences"][0]["status"], "SKIPPED");
    assert_eq!(summary_dec["pending_expenses"], 0.0);

    // Unskip 2026-12
    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/recurrences/{}/skip/2026-12", rec_id),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // Statement reconciliation for 2026-10
    let csv_oct = "Data;Descricao;Valor\n\
         15/10/2026;PIX ENVIADO - MARIA CLARA MAQUIAGEM;-100,00\n";
    let conn = pool.get().unwrap();
    let parsed_oct = process_statement_file(csv_oct.as_bytes(), "outubro.csv", &conn).unwrap();
    assert_eq!(parsed_oct.len(), 1);
    assert_eq!(parsed_oct[0].recurring_id, Some(rec_id));
    assert_eq!(parsed_oct[0].recurring_period.as_deref(), Some("2026-10"));
    assert_eq!(parsed_oct[0].category_id, Some(compras_id));
    assert_eq!(parsed_oct[0].categorization_source, "RECURRING");
}

#[tokio::test]
async fn test_05_dashboard_overview_safe_to_spend_and_50_30_20() {
    let (app, _) = test_app();
    let sal_id = get_cat_id(&app, "Salário Mensal").await;
    let moradia_id = get_cat_id(&app, "Moradia & Contas").await;
    let compras_id = get_cat_id(&app, "Compras Pessoais").await;

    send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "Salário Mensal",
            "amount": 5000.0,
            "date": "2026-11-05",
            "type": "INCOME",
            "sub_type": "SALARY",
            "category_id": sal_id
        })),
    )
    .await;

    send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "Aluguel",
            "amount": 2000.0,
            "date": "2026-11-06",
            "type": "EXPENSE",
            "category_id": moradia_id
        })),
    )
    .await;

    send_json(
        &app,
        Method::POST,
        "/api/recurrences/",
        Some(json!({
            "title": "Maquiagem Namorada",
            "amount": 100.0,
            "type": "EXPENSE",
            "category_id": compras_id,
            "kind": "FIXED_PERSONAL",
            "frequency": "MONTHLY",
            "day_of_month": 15,
            "start_date": "2026-01-01"
        })),
    )
    .await;

    let (st, overview) = send_json(
        &app,
        Method::GET,
        "/api/dashboard/overview?month=2026-11",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(overview["month_income"], 5000.0);
    assert_eq!(overview["month_expense"], 2000.0);
    assert_eq!(overview["month_net"], 3000.0);
    assert_eq!(overview["pending_recurring_expenses"], 100.0);
    assert_eq!(overview["safe_to_spend"], 2900.0);
    assert_eq!(overview["projected_month_net"], 2900.0);
    assert_eq!(overview["rule_50_30_20"]["essential_pct"], 40.0);
    assert_eq!(overview["upcoming_recurrences"].as_array().unwrap().len(), 1);
    assert_eq!(overview["monthly_trend"].as_array().unwrap().len(), 6);
}

#[tokio::test]
async fn test_06_invoice_category_and_deduct_from_invoice() {
    let (app, _) = test_app();
    let saude_id = get_cat_id(&app, "Saúde & Farmácia").await;
    let mercado_id = get_cat_id(&app, "Alimentação & Mercado").await;

    let (st, invoice_cat) = send_json(
        &app,
        Method::POST,
        "/api/categories/",
        Some(json!({
            "name": "Fatura Nubank",
            "type": "EXPENSE",
            "color": "#4F46E5",
            "icon": "CreditCard",
            "is_essential": false,
            "is_invoice": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(invoice_cat["is_invoice"], true);
    let invoice_cat_id = invoice_cat["id"].as_i64().unwrap();

    let (st, invoice_tx) = send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "Pagamento Fatura Nubank",
            "amount": 500.0,
            "date": "2026-12-05",
            "type": "EXPENSE",
            "category_id": invoice_cat_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let invoice_tx_id = invoice_tx["id"].as_i64().unwrap();

    let (st, candidates) = send_json(
        &app,
        Method::GET,
        "/api/transactions/invoice-candidates?month=2026-12",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(candidates.as_array().unwrap().len(), 1);
    assert_eq!(candidates[0]["id"], invoice_tx_id);

    // Deduct R$ 150 -> invoice drops to R$ 350
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "Drogasil",
            "amount": 150.0,
            "date": "2026-12-06",
            "type": "EXPENSE",
            "category_id": saude_id,
            "deduct_from_invoice_id": invoice_tx_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (st, refreshed) = send_json(
        &app,
        Method::GET,
        &format!("/api/transactions/{}", invoice_tx_id),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(refreshed["amount"], 350.0);

    // Deduct remaining R$ 350 -> invoice is deleted
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "Supermercado",
            "amount": 350.0,
            "date": "2026-12-07",
            "type": "EXPENSE",
            "category_id": mercado_id,
            "deduct_from_invoice_id": invoice_tx_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (st, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/transactions/{}", invoice_tx_id),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    let (_, candidates_after) = send_json(
        &app,
        Method::GET,
        "/api/transactions/invoice-candidates?month=2026-12",
        None,
    )
    .await;
    assert_eq!(candidates_after.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn test_07_budgets_projections_rules_and_bulk_api_parity() {
    let (app, _) = test_app();
    let mercado_id = get_cat_id(&app, "Alimentação & Mercado").await;
    let moradia_id = get_cat_id(&app, "Moradia & Contas").await;
    let sal_id = get_cat_id(&app, "Salário Mensal").await;

    // Health + CORS + Cache headers check
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get(header::ACCESS_CONTROL_ALLOW_ORIGIN).unwrap(),
        "*"
    );
    assert!(resp.headers().get(header::CACHE_CONTROL).is_some());

    // OPTIONS preflight
    let opt_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::OPTIONS)
                .uri("/api/transactions/")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(opt_resp.status(), StatusCode::OK);

    // Create income & expenses across 2 months
    send_json(
        &app,
        Method::POST,
        "/api/transactions",
        Some(json!({
            "description": "Salário",
            "amount": 6000.0,
            "date": "2026-11-05",
            "type": "INCOME",
            "sub_type": "SALARY",
            "category_id": sal_id
        })),
    )
    .await;
    let (_, tx_m) = send_json(
        &app,
        Method::POST,
        "/api/transactions",
        Some(json!({
            "description": "Supermercado Assai",
            "amount": 900.0,
            "date": "2026-11-10",
            "type": "EXPENSE",
            "category_id": mercado_id
        })),
    )
    .await;
    send_json(
        &app,
        Method::POST,
        "/api/transactions",
        Some(json!({
            "description": "Aluguel Apartamento",
            "amount": 2000.0,
            "date": "2026-10-05",
            "type": "EXPENSE",
            "category_id": moradia_id
        })),
    )
    .await;

    // Set budget on Mercado (R$ 1000 -> spent 900 -> 90% -> warning)
    let (st, b) = send_json(
        &app,
        Method::POST,
        "/api/budgets/",
        Some(json!({ "category_id": mercado_id, "monthly_limit": 1000.0 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(b["monthly_limit"], 1000.0);

    let (st, b_sum) = send_json(
        &app,
        Method::GET,
        "/api/budgets/summary?month=2026-11",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(b_sum["categories_with_budget"], 1);
    assert_eq!(b_sum["categories_warning"], 1);
    assert_eq!(b_sum["overall_percentage"], 90.0);

    // Delete budget
    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/budgets/{}", mercado_id),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // Inflation projection (POST & GET)
    let (st, inf_post) = send_json(
        &app,
        Method::POST,
        "/api/projections/inflation",
        Some(json!({
            "annual_rate": 6.0,
            "months_ahead": 12,
            "lookback_months": 3,
            "include_discretionary": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(inf_post["projected_months"].as_array().unwrap().len(), 12);
    assert!(inf_post["total_extra_cost_period"].as_f64().unwrap() > 0.0);

    let (st, inf_get) = send_json(
        &app,
        Method::GET,
        "/api/projections/inflation?annual_rate=6&months_ahead=6",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(inf_get["projected_months"].as_array().unwrap().len(), 6);

    // Emergency fund
    let (st, ef) = send_json(
        &app,
        Method::GET,
        "/api/projections/emergency-fund?lookback_months=3&annual_rate=4.5&custom_liquid_assets=10000",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(ef["current_liquid_assets"], 10000.0);
    assert_eq!(ef["targets"].as_array().unwrap().len(), 3);

    // Create categorization rule with apply_to_existing + uncategorized tx
    let (_, uncat_tx) = send_json(
        &app,
        Method::POST,
        "/api/transactions",
        Some(json!({
            "description": "UBER *TRIP 12345",
            "amount": 32.5,
            "date": "2026-11-15",
            "type": "EXPENSE"
        })),
    )
    .await;
    assert!(uncat_tx["category_id"].is_null());

    // Reprocess uncategorized -> should auto-categorize UBER via KEYWORD
    let (st, reproc) = send_json(
        &app,
        Method::POST,
        "/api/categorization/reprocess-uncategorized",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(reproc["categorized_count"], 1);

    // Partial PUT update clearing category_id explicitly to null
    let tx_m_id = tx_m["id"].as_i64().unwrap();
    let (st, updated_tx) = send_json(
        &app,
        Method::PUT,
        &format!("/api/transactions/{}", tx_m_id),
        Some(json!({ "category_id": null })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(updated_tx["category_id"].is_null());
    assert_eq!(updated_tx["description"], "Supermercado Assai");

    // Bulk categorize + save rule
    let (st, bulk_res) = send_json(
        &app,
        Method::POST,
        "/api/categorization/apply-bulk",
        Some(json!({
            "transaction_ids": [tx_m_id],
            "category_id": mercado_id,
            "save_rule": true,
            "description_for_rule": "Supermercado Assai",
            "transaction_type": "EXPENSE"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(bulk_res["updated_count"], 1);
    assert!(bulk_res["rule_id"].as_i64().is_some());

    // Multipart upload /api/import/parse + /api/import/confirm
    let boundary = "----FinFlowTestBoundary";
    let body_str = format!(
        "--{b}\r\n\
         Content-Disposition: form-data; name=\"file\"; filename=\"extrato.csv\"\r\n\
         Content-Type: text/csv\r\n\r\n\
         Data;Descricao;Valor\n\
         18/11/2026;IFOOD *PEDIDO 8821;-65,50\r\n\
         --{b}--\r\n",
        b = boundary
    );
    let mp_req = Request::builder()
        .method(Method::POST)
        .uri("/api/import/parse")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={}", boundary),
        )
        .body(Body::from(body_str))
        .unwrap();
    let mp_resp = app.clone().oneshot(mp_req).await.unwrap();
    assert_eq!(mp_resp.status(), StatusCode::OK);
    let mp_bytes = mp_resp.into_body().collect().await.unwrap().to_bytes();
    let mp_json: Value = serde_json::from_slice(&mp_bytes).unwrap();
    assert_eq!(mp_json["total_found"], 1);
    assert_eq!(mp_json["transactions"][0]["amount"], 65.5);

    let (st, conf_res) = send_json(
        &app,
        Method::POST,
        "/api/import/confirm",
        Some(json!({
            "transactions": mp_json["transactions"],
            "learn_rules_from_manual": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(conf_res["imported_count"], 1);

    // Unknown API route returns 404 JSON
    let (st, nf) = send_json(&app, Method::GET, "/api/does-not-exist", None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    assert_eq!(nf["detail"], "Not Found");
}

#[tokio::test]
async fn test_08_recurrence_frequencies_installments_and_candidates() {
    let (app, _) = test_app();
    let assinaturas_id = get_cat_id(&app, "Assinaturas & Serviços").await;
    let moradia_id = get_cat_id(&app, "Moradia & Contas").await;

    // Installment recurrence (3 installments starting 2026-10)
    let (st, inst) = send_json(
        &app,
        Method::POST,
        "/api/recurrences/",
        Some(json!({
            "title": "Parcela Notebook",
            "amount": 500.0,
            "type": "EXPENSE",
            "category_id": assinaturas_id,
            "kind": "INSTALLMENT",
            "frequency": "MONTHLY",
            "day_of_month": 10,
            "start_date": "2026-10-01",
            "total_installments": 3
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let inst_id = inst["id"].as_i64().unwrap();

    // Biweekly recurrence
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/recurrences",
        Some(json!({
            "title": "Quinzenal",
            "amount": 200.0,
            "type": "EXPENSE",
            "category_id": moradia_id,
            "frequency": "BIWEEKLY",
            "day_of_month": 5,
            "start_date": "2026-01-01"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    // Month 2026-12 should be installment 3/3 + 2 biweekly occurrences = 3 occurrences
    let (st, ov_dec) = send_json(
        &app,
        Method::GET,
        "/api/recurrences/month-overview?month=2026-12",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let occs = ov_dec["occurrences"].as_array().unwrap();
    assert_eq!(occs.len(), 3);
    let inst_occ = occs.iter().find(|o| o["recurring_id"] == inst_id).unwrap();
    assert_eq!(inst_occ["installment_label"], "3/3");

    // Month 2027-01 -> installment finished (only 2 biweekly occurrences)
    let (_, ov_jan) = send_json(
        &app,
        Method::GET,
        "/api/recurrences/month-overview?month=2027-01",
        None,
    )
    .await;
    assert_eq!(ov_jan["occurrences"].as_array().unwrap().len(), 2);

    // Update recurrence (pause) and verify active_only filter
    let (st, paused) = send_json(
        &app,
        Method::PUT,
        &format!("/api/recurrences/{}", inst_id),
        Some(json!({ "is_active": false })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(paused["is_active"], false);

    let (_, active_list) = send_json(
        &app,
        Method::GET,
        "/api/recurrences/?active_only=true",
        None,
    )
    .await;
    assert_eq!(active_list.as_array().unwrap().len(), 1);

    // Candidate detection across 2 months
    for (d, amt) in [("2026-09-12", 55.90), ("2026-10-12", 55.90), ("2026-11-12", 55.90)] {
        send_json(
            &app,
            Method::POST,
            "/api/transactions/",
            Some(json!({
                "description": "SPOTIFY PREMIUM FAMILIA",
                "amount": amt,
                "date": d,
                "type": "EXPENSE",
                "category_id": assinaturas_id
            })),
        )
        .await;
    }
    let (st, cands) = send_json(&app, Method::GET, "/api/recurrences/candidates", None).await;
    assert_eq!(st, StatusCode::OK);
    let arr = cands.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["months_count"], 3);
    assert_eq!(arr[0]["typical_day_of_month"], 12);
}

#[tokio::test]
async fn test_09_rules_crud_apply_to_existing_similar_and_bulk_delete() {
    let (app, _) = test_app();
    let lazer_id = get_cat_id(&app, "Lazer & Restaurantes").await;

    let (_, tx1) = send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "CINEMARK SHOPPING 10/11",
            "amount": 48.0,
            "date": "2026-11-10",
            "type": "EXPENSE"
        })),
    )
    .await;
    let (_, tx2) = send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "CINEMARK SHOPPING 20/11",
            "amount": 52.0,
            "date": "2026-11-20",
            "type": "EXPENSE"
        })),
    )
    .await;
    let tx1_id = tx1["id"].as_i64().unwrap();
    let tx2_id = tx2["id"].as_i64().unwrap();

    // Find similar existing
    let (st, sim) = send_json(
        &app,
        Method::POST,
        "/api/categorization/similar-existing",
        Some(json!({
            "description": "CINEMARK SHOPPING 10/11",
            "type": "EXPENSE",
            "exclude_tx_id": tx1_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(sim["count"], 1);
    assert_eq!(sim["items"][0]["id"], tx2_id);

    // Create rule with apply_to_existing = true
    let (st, rule) = send_json(
        &app,
        Method::POST,
        "/api/categorization/rules",
        Some(json!({
            "pattern": "cinemark",
            "category_id": lazer_id,
            "match_type": "CONTAINS",
            "transaction_type": "EXPENSE",
            "apply_to_existing": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(rule["hits_count"], 2);
    assert_eq!(rule["usage_count"], 2);
    let rule_id = rule["id"].as_i64().unwrap();

    // Update & delete rule
    let (st, rule_upd) = send_json(
        &app,
        Method::PUT,
        &format!("/api/categorization/rules/{}", rule_id),
        Some(json!({ "is_active": false })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(rule_upd["is_active"], false);

    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/categorization/rules/{}", rule_id),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // Search + bulk-delete + clear/all
    let (st, found) = send_json(
        &app,
        Method::GET,
        "/api/transactions/?search=cinemark&month=2026-11",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(found.as_array().unwrap().len(), 2);

    let (st, bdel) = send_json(
        &app,
        Method::POST,
        "/api/transactions/bulk-delete",
        Some(json!({ "transaction_ids": [tx1_id] })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(bdel["count"], 1);

    let (st, clr) = send_json(&app, Method::DELETE, "/api/transactions/clear/all", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(clr["count"], 1);
}

#[tokio::test]
async fn test_10_spa_static_serving() {
    let (app, _) = test_app();
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let ct = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(ct.contains("text/html"));
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8_lossy(&body);
    assert!(html.contains("<html") || html.contains("<!doctype html") || html.contains("<!DOCTYPE html"));
}

/// Builds a minimal valid uncompressed (STORE) ZIP archive in memory for XLSX testing.
fn build_minimal_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central_dir = Vec::new();

    for (name, data) in files {
        let name_bytes = name.as_bytes();
        let offset = out.len() as u32;
        let len = data.len() as u32;

        // Local file header
        out.extend_from_slice(&[0x50, 0x4B, 0x03, 0x04]);
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&0u16.to_le_bytes()); // method = STORE
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0u16.to_le_bytes()); // mod date
        out.extend_from_slice(&0u32.to_le_bytes()); // crc32 (unchecked by reader)
        out.extend_from_slice(&len.to_le_bytes()); // compressed size
        out.extend_from_slice(&len.to_le_bytes()); // uncompressed size
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);

        // Central directory header
        central_dir.extend_from_slice(&[0x50, 0x4B, 0x01, 0x02]);
        central_dir.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central_dir.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // flags
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // method = STORE
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // mod time
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // mod date
        central_dir.extend_from_slice(&0u32.to_le_bytes()); // crc32
        central_dir.extend_from_slice(&len.to_le_bytes());
        central_dir.extend_from_slice(&len.to_le_bytes());
        central_dir.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // extra len
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // comment len
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // disk start
        central_dir.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central_dir.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central_dir.extend_from_slice(&offset.to_le_bytes());
        central_dir.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central_dir.len() as u32;
    out.extend_from_slice(&central_dir);

    // End of central directory
    out.extend_from_slice(&[0x50, 0x4B, 0x05, 0x06]);
    out.extend_from_slice(&0u16.to_le_bytes()); // disk num
    out.extend_from_slice(&0u16.to_le_bytes()); // cd disk
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len

    out
}

#[tokio::test]
async fn test_11_itau_xlsx_invoice_parse_and_batch_deduction() {
    let (app, _) = test_app();
    let saude_id = get_cat_id(&app, "Saúde & Farmácia").await;

    // 1. Create an invoice category & a R$ 1,558.00 invoice payment transaction
    let (st, inv_cat) = send_json(
        &app,
        Method::POST,
        "/api/categories/",
        Some(json!({
            "name": "Fatura Itaú",
            "type": "EXPENSE",
            "color": "#EA580C",
            "icon": "CreditCard",
            "is_essential": false,
            "is_invoice": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let inv_cat_id = inv_cat["id"].as_i64().unwrap();

    let (st, inv_tx) = send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "Pagamento Fatura Itaú Dez/2026",
            "amount": 1558.0,
            "date": "2026-12-16",
            "type": "EXPENSE",
            "category_id": inv_cat_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let inv_tx_id = inv_tx["id"].as_i64().unwrap();

    // 2. Build a synthetic Itaú XLSX matching the real Itaú format
    let sheet_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    <row r="4"><c r="F4" t="inlineStr"><is><t>Importante: Este arquivo é editável...</t></is></c></row>
    <row r="10"><c r="B10" t="inlineStr"><is><t>Demonstrativo de Lançamentos</t></is></c></row>
    <row r="11"><c r="B11" t="inlineStr"><is><t>Fatura fechada - Dezembro/2026</t></is></c></row>
    <row r="12">
      <c r="F12" t="inlineStr"><is><t>Valor total</t></is></c>
      <c r="I12" t="inlineStr"><is><t>Vencimento</t></is></c>
    </row>
    <row r="13">
      <c r="F13" t="inlineStr"><is><t>R$ 1,558.00</t></is></c>
      <c r="I13" t="inlineStr"><is><t>16/12/2026</t></is></c>
    </row>
    <row r="16"><c r="B16" t="inlineStr"><is><t>Lançamentos</t></is></c></row>
    <row r="17">
      <c r="B17" t="inlineStr"><is><t>Data</t></is></c>
      <c r="C17" t="inlineStr"><is><t>Lançamento</t></is></c>
      <c r="D17" t="inlineStr"><is><t>Parcelamento</t></is></c>
      <c r="E17" t="inlineStr"><is><t>Valor</t></is></c>
      <c r="F17" t="inlineStr"><is><t>Titularidade</t></is></c>
      <c r="G17" t="inlineStr"><is><t>Nome</t></is></c>
      <c r="H17" t="inlineStr"><is><t>Tipo do cartão</t></is></c>
      <c r="I17" t="inlineStr"><is><t>Número final</t></is></c>
    </row>
    <row r="18">
      <c r="C18" t="inlineStr"><is><t>Valor da fatura anterior</t></is></c>
      <c r="E18" t="inlineStr"><is><t>R$ 1,621.64</t></is></c>
    </row>
    <row r="19">
      <c r="B19" t="inlineStr"><is><t>07/12/2026</t></is></c>
      <c r="C19" t="inlineStr"><is><t>LOJAS AMERICANAS 157RIO DE JANEIRBRA</t></is></c>
      <c r="E19" t="inlineStr"><is><t>R$ 32.99</t></is></c>
      <c r="F19" t="inlineStr"><is><t>Titular</t></is></c>
      <c r="H19" t="inlineStr"><is><t>Cartão físico</t></is></c>
      <c r="I19" t="inlineStr"><is><t>****1234</t></is></c>
    </row>
    <row r="20">
      <c r="B20" t="inlineStr"><is><t>08/12/2026</t></is></c>
      <c r="C20" t="inlineStr"><is><t>DROGASIL</t></is></c>
      <c r="D20" t="inlineStr"><is><t>02/03</t></is></c>
      <c r="E20"><v>125.01</v></c>
      <c r="F20" t="inlineStr"><is><t>Titular</t></is></c>
      <c r="H20" t="inlineStr"><is><t>Cartão virtual</t></is></c>
      <c r="I20" t="inlineStr"><is><t>****5678</t></is></c>
    </row>
  </sheetData>
</worksheet>"#;

    let xlsx_bytes = build_minimal_zip(&[("xl/worksheets/sheet1.xml", sheet_xml.as_bytes())]);

    let boundary = "----FinFlowXlsxBoundary";
    let mut multipart_body = Vec::new();
    multipart_body.extend_from_slice(
        format!(
            "--{b}\r\n\
             Content-Disposition: form-data; name=\"file\"; filename=\"fatura_itau.xlsx\"\r\n\
             Content-Type: application/vnd.openxmlformats-officedocument.spreadsheetml.sheet\r\n\r\n",
            b = boundary
        )
        .as_bytes(),
    );
    multipart_body.extend_from_slice(&xlsx_bytes);
    multipart_body.extend_from_slice(format!("\r\n--{}--\r\n", boundary).as_bytes());

    let mp_req = Request::builder()
        .method(Method::POST)
        .uri("/api/import/parse")
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={}", boundary),
        )
        .body(Body::from(multipart_body))
        .unwrap();
    let mp_resp = app.clone().oneshot(mp_req).await.unwrap();
    assert_eq!(mp_resp.status(), StatusCode::OK);
    let mp_bytes = mp_resp.into_body().collect().await.unwrap().to_bytes();
    let mp_json: Value = serde_json::from_slice(&mp_bytes).unwrap();

    assert_eq!(mp_json["is_credit_card_invoice"], true);
    assert_eq!(mp_json["invoice_metadata"]["period_label"], "Fatura fechada - Dezembro/2026");
    assert_eq!(mp_json["invoice_metadata"]["total_amount"], 1558.0);
    assert_eq!(mp_json["invoice_metadata"]["due_date"], "2026-12-16");
    assert_eq!(mp_json["invoice_metadata"]["due_month"], "2026-12");

    let txs = mp_json["transactions"].as_array().unwrap();
    assert_eq!(txs.len(), 2);
    assert_eq!(txs[0]["date"], "2026-12-07");
    assert_eq!(txs[0]["amount"], 32.99);
    assert_eq!(txs[0]["type"], "EXPENSE");
    assert_eq!(txs[0]["payment_method"], "Cartão de Crédito");
    assert_eq!(txs[1]["description"], "DROGASIL (02/03)");
    assert_eq!(txs[1]["amount"], 125.01);

    // 3. Confirm import with deduct_from_invoice_id -> R$ 1558.00 - (32.99 + 125.01) = R$ 1400.00
    let (st, confirm_res) = send_json(
        &app,
        Method::POST,
        "/api/import/confirm",
        Some(json!({
            "transactions": [
                {
                    "date": "2026-12-07",
                    "description": "LOJAS AMERICANAS 157RIO DE JANEIRBRA",
                    "amount": 32.99,
                    "type": "EXPENSE",
                    "payment_method": "Cartão de Crédito"
                },
                {
                    "date": "2026-12-08",
                    "description": "DROGASIL (02/03)",
                    "amount": 125.01,
                    "type": "EXPENSE",
                    "category_id": saude_id,
                    "payment_method": "Cartão de Crédito"
                }
            ],
            "learn_rules_from_manual": false,
            "deduct_from_invoice_id": inv_tx_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(confirm_res["imported_count"], 2);
    assert_eq!(confirm_res["deducted_amount"], 158.0);
    assert_eq!(confirm_res["invoice_remaining"], 1400.0);
    assert_eq!(confirm_res["invoice_removed"], false);

    let (st, updated_inv) = send_json(
        &app,
        Method::GET,
        &format!("/api/transactions/{}", inv_tx_id),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(updated_inv["amount"], 1400.0);
}

#[tokio::test]
async fn test_12_convert_income_transaction_to_recurring_does_not_double_count() {
    let (app, pool) = test_app();
    let sal_id = get_cat_id(&app, "Salário Mensal").await;

    // 1. User creates an income transaction in 2026-12
    let (st, tx) = send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "Salário Empresa X",
            "amount": 5000.0,
            "date": "2026-12-05",
            "type": "INCOME",
            "sub_type": "SALARY",
            "category_id": sal_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let tx_id = tx["id"].as_i64().unwrap();

    // 2. User converts that transaction to a recurring income (passing source_transaction_id)
    let (st, rec) = send_json(
        &app,
        Method::POST,
        "/api/recurrences/",
        Some(json!({
            "title": "Renda Principal",
            "description": "Salário Empresa X",
            "amount": 5000.0,
            "type": "INCOME",
            "sub_type": "SALARY",
            "category_id": sal_id,
            "kind": "RECURRING_INCOME",
            "frequency": "MONTHLY",
            "day_of_month": 5,
            "start_date": "2026-12-05",
            "source_transaction_id": tx_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let rec_id = rec["id"].as_i64().unwrap();

    let (st, refreshed_tx) = send_json(
        &app,
        Method::GET,
        &format!("/api/transactions/{}", tx_id),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(refreshed_tx["recurring_id"], rec_id);
    assert_eq!(refreshed_tx["recurring_period"], "2026-12");

    let (st, overview) = send_json(
        &app,
        Method::GET,
        "/api/dashboard/overview?month=2026-12",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(overview["month_income"], 5000.0);
    assert_eq!(overview["pending_recurring_income"], 0.0);
    assert_eq!(overview["safe_to_spend"], 5000.0);
    assert_eq!(overview["projected_month_net"], 5000.0);

    // 3. Next month (2027-01): no transaction yet -> pending_recurring_income = 5000
    let (st, overview_next) = send_json(
        &app,
        Method::GET,
        "/api/dashboard/overview?month=2027-01",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(overview_next["month_income"], 0.0);
    assert_eq!(overview_next["pending_recurring_income"], 5000.0);
    assert_eq!(overview_next["safe_to_spend"], 5000.0);

    // 4. Manual transaction in 2027-01 auto-reconciles and does not double-count
    let (st, tx_jan) = send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "Salário Empresa X",
            "amount": 5000.0,
            "date": "2027-01-05",
            "type": "INCOME",
            "sub_type": "SALARY",
            "category_id": sal_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(tx_jan["recurring_id"], rec_id);
    assert_eq!(tx_jan["recurring_period"], "2027-01");

    let (st, overview_next_after) = send_json(
        &app,
        Method::GET,
        "/api/dashboard/overview?month=2027-01",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(overview_next_after["month_income"], 5000.0);
    assert_eq!(overview_next_after["pending_recurring_income"], 0.0);
    assert_eq!(overview_next_after["safe_to_spend"], 5000.0);

    // 5. Legacy unlinked transaction already in DB (recurring_id = NULL) does not double-count
    {
        let conn = pool.get().unwrap();
        conn.execute(
            "INSERT INTO transactions
             (description, normalized_description, amount, date, type, sub_type, category_id, payment_method, recurring_id, recurring_period)
             VALUES ('Salário Empresa X', 'salario empresa x', 5000.0, '2027-02-05', 'INCOME', 'SALARY', ?1, 'PIX', NULL, NULL)",
            rusqlite::params![sal_id],
        )
        .unwrap();
    }
    let (st, overview_feb) = send_json(
        &app,
        Method::GET,
        "/api/dashboard/overview?month=2027-02",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(overview_feb["month_income"], 5000.0);
    assert_eq!(overview_feb["pending_recurring_income"], 0.0);
    assert_eq!(overview_feb["safe_to_spend"], 5000.0);
}

#[tokio::test]
async fn test_13_auto_generated_recurring_tx_replaced_by_real_ofx_without_double_counting() {
    let (app, pool) = test_app();
    let sal_id = get_cat_id(&app, "Salário Mensal").await;

    // 1. Create recurring salary on day 15 with auto_create_transaction = true
    let (st, rec) = send_json(
        &app,
        Method::POST,
        "/api/recurrences/",
        Some(json!({
            "title": "REMUNERACAO SALARIO",
            "description": "REMUNERACAO SALARIO",
            "amount": 1865.76,
            "type": "INCOME",
            "sub_type": "SALARY",
            "category_id": sal_id,
            "kind": "RECURRING_INCOME",
            "frequency": "MONTHLY",
            "day_of_month": 15,
            "start_date": "2026-11-01",
            "auto_create_transaction": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let rec_id = rec["id"].as_i64().unwrap();

    // 2. Dashboard overview triggers auto-generation of 2026-11-15 placeholder
    let (st, ov1) = send_json(
        &app,
        Method::GET,
        "/api/dashboard/overview?month=2026-11",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(ov1["month_income"], 1865.76);
    assert_eq!(ov1["pending_recurring_income"], 0.0);

    // 3. Parsing an OFX/CSV statement with real credit on 13/11/2026 reconciles & is not blocked as duplicate
    {
        let conn = pool.get().unwrap();
        let csv_nov = "Data;Descricao;Valor\n13/11/2026;REMUNERACAO SALARIO;1865,76\n";
        let parsed = process_statement_file(csv_nov.as_bytes(), "extrato.csv", &conn).unwrap();
        assert_eq!(parsed.transactions.len(), 1);
        assert!(!parsed.transactions[0].is_duplicate);
        assert_eq!(parsed.transactions[0].recurring_id, Some(rec_id));
        assert_eq!(
            parsed.transactions[0].recurring_period.as_deref(),
            Some("2026-11")
        );
    }

    // 4. Simulate already-existing stale duplicate pair in DB (auto-created 15/11 + unlinked OFX 13/11)
    {
        let conn = pool.get().unwrap();
        conn.execute(
            "INSERT INTO transactions
             (description, normalized_description, external_id, amount, date, type, sub_type,
              category_id, payment_method, notes, categorization_source, recurring_id, recurring_period)
             VALUES ('REMUNERACAO SALARIO', 'remuneracao salario', 'OFX-20261113-1', 1865.76,
                     '2026-11-13', 'INCOME', 'SALARY', ?1, 'Outros',
                     'Importado de Extrato Conta Corrente.ofx', 'SIMILARITY', NULL, NULL)",
            rusqlite::params![sal_id],
        )
        .unwrap();
    }

    // 5. Loading dashboard overview for 2026-11 replaces the 15/11 auto-generated placeholder with 13/11
    let (st, ov2) = send_json(
        &app,
        Method::GET,
        "/api/dashboard/overview?month=2026-11",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(ov2["month_income"], 1865.76);
    assert_eq!(ov2["pending_recurring_income"], 0.0);
    assert_eq!(ov2["safe_to_spend"], 1865.76);

    let (st, nov_txs) = send_json(
        &app,
        Method::GET,
        "/api/transactions/?month=2026-11",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let arr = nov_txs.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["date"], "2026-11-13");
    assert_eq!(arr[0]["recurring_id"], rec_id);
    assert_eq!(arr[0]["recurring_period"], "2026-11");
}

#[tokio::test]
async fn test_14_monthly_salary_due_day_30_matches_earlier_same_month_without_source_id() {
    let (app, _) = test_app();
    let sal_id = get_cat_id(&app, "Salário Mensal").await;

    // 1. Existing November salary paid on 13/11/2026 (17 days before day 30)
    let (st, tx_nov) = send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "REMUNERACAO SALARIO",
            "amount": 1865.76,
            "date": "2026-11-13",
            "type": "INCOME",
            "sub_type": "SALARY",
            "category_id": sal_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let tx_nov_id = tx_nov["id"].as_i64().unwrap();

    // 2. User creates recurring salary on day 30 starting in Nov WITHOUT source_transaction_id
    let (st, rec) = send_json(
        &app,
        Method::POST,
        "/api/recurrences/",
        Some(json!({
            "title": "REMUNERACAO SALARIO",
            "description": "REMUNERACAO SALARIO",
            "amount": 1865.76,
            "type": "INCOME",
            "sub_type": "SALARY",
            "category_id": sal_id,
            "kind": "RECURRING_INCOME",
            "frequency": "MONTHLY",
            "day_of_month": 30,
            "start_date": "2026-11-01",
            "auto_create_transaction": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let rec_id = rec["id"].as_i64().unwrap();

    // 3. Dashboard overview for 2026-11 must NOT auto-create a duplicate on 2026-11-30
    let (st, ov) = send_json(
        &app,
        Method::GET,
        "/api/dashboard/overview?month=2026-11",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(ov["month_income"], 1865.76);
    assert_eq!(ov["pending_recurring_income"], 0.0);
    assert_eq!(ov["safe_to_spend"], 1865.76);

    let (st, nov_txs) = send_json(
        &app,
        Method::GET,
        "/api/transactions/?month=2026-11",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let arr = nov_txs.as_array().unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["id"], tx_nov_id);
    assert_eq!(arr[0]["recurring_id"], rec_id);
    assert_eq!(arr[0]["recurring_period"], "2026-11");
}

#[tokio::test]
async fn test_15_dual_advance_day_15_and_salary_day_30_match_closest_tx_without_duplicating() {
    let (app, _) = test_app();
    let sal_id = get_cat_id(&app, "Salário Mensal").await;

    // November has both advance (13/11) and salary (28/11) with identical description & amount
    let (st, tx_adv_nov) = send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "REMUNERACAO SALARIO",
            "amount": 1865.76,
            "date": "2026-11-13",
            "type": "INCOME",
            "sub_type": "ADVANCE",
            "category_id": sal_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let tx_adv_id = tx_adv_nov["id"].as_i64().unwrap();

    let (st, tx_sal_nov) = send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "REMUNERACAO SALARIO",
            "amount": 1865.76,
            "date": "2026-11-28",
            "type": "INCOME",
            "sub_type": "SALARY",
            "category_id": sal_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let tx_sal_id = tx_sal_nov["id"].as_i64().unwrap();

    // User already added December's advance (day 15, starting in Dec)
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/recurrences/",
        Some(json!({
            "title": "REMUNERACAO SALARIO",
            "description": "REMUNERACAO SALARIO",
            "amount": 1865.76,
            "type": "INCOME",
            "sub_type": "ADVANCE",
            "category_id": sal_id,
            "kind": "RECURRING_INCOME",
            "frequency": "MONTHLY",
            "day_of_month": 15,
            "start_date": "2026-12-15",
            "auto_create_transaction": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    // User adds salary (day 30) starting from November without source_transaction_id
    let (st, rec_sal) = send_json(
        &app,
        Method::POST,
        "/api/recurrences/",
        Some(json!({
            "title": "REMUNERACAO SALARIO",
            "description": "REMUNERACAO SALARIO",
            "amount": 1865.76,
            "type": "INCOME",
            "sub_type": "SALARY",
            "category_id": sal_id,
            "kind": "RECURRING_INCOME",
            "frequency": "MONTHLY",
            "day_of_month": 30,
            "start_date": "2026-11-01",
            "auto_create_transaction": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let rec_sal_id = rec_sal["id"].as_i64().unwrap();

    let (st, ov_nov) = send_json(
        &app,
        Method::GET,
        "/api/dashboard/overview?month=2026-11",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(ov_nov["month_income"], 3731.52);
    assert_eq!(ov_nov["pending_recurring_income"], 0.0);
    assert_eq!(ov_nov["safe_to_spend"], 3731.52);

    let (st, nov_txs) = send_json(
        &app,
        Method::GET,
        "/api/transactions/?month=2026-11",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let arr = nov_txs.as_array().unwrap();
    assert_eq!(arr.len(), 2);

    let (st, refreshed_adv) = send_json(
        &app,
        Method::GET,
        &format!("/api/transactions/{}", tx_adv_id),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(refreshed_adv["recurring_id"].is_null());

    let (st, refreshed_sal) = send_json(
        &app,
        Method::GET,
        &format!("/api/transactions/{}", tx_sal_id),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(refreshed_sal["recurring_id"], rec_sal_id);
    assert_eq!(refreshed_sal["recurring_period"], "2026-11");
}

#[tokio::test]
async fn test_16_recurring_amount_adapts_to_latest_real_transaction() {
    let (app, _) = test_app();
    let moradia_id = get_cat_id(&app, "Moradia & Contas").await;

    // 1. Create fixed electricity bill at R$ 150 (even with is_variable_amount = false)
    let (st, rec) = send_json(
        &app,
        Method::POST,
        "/api/recurrences/",
        Some(json!({
            "title": "Conta de Luz",
            "description": "CONTA DE LUZ ENEL",
            "amount": 150.0,
            "is_variable_amount": false,
            "type": "EXPENSE",
            "category_id": moradia_id,
            "kind": "FIXED_BILL",
            "frequency": "MONTHLY",
            "day_of_month": 10,
            "start_date": "2026-10-01",
            "auto_create_transaction": false
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let rec_id = rec["id"].as_i64().unwrap();

    // 2. October paid at R$ 150
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "CONTA DE LUZ ENEL",
            "amount": 150.0,
            "date": "2026-10-10",
            "type": "EXPENSE",
            "category_id": moradia_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    // 3. November jumps to R$ 200 (amt_diff_ratio = 0.25) -> matches and adapts rule to 200
    let (st, tx_nov) = send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "CONTA DE LUZ ENEL",
            "amount": 200.0,
            "date": "2026-11-10",
            "type": "EXPENSE",
            "category_id": moradia_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(tx_nov["recurring_id"], rec_id);
    assert_eq!(tx_nov["recurring_period"], "2026-11");

    // 4. December forecast uses R$ 200, not R$ 150
    let (st, dec_ov) = send_json(
        &app,
        Method::GET,
        "/api/recurrences/month-overview?month=2026-12",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(dec_ov["pending_expenses"], 200.0);

    // 5. Backfilling September (older) at R$ 140 must NOT downgrade from 200 to 140
    send_json(
        &app,
        Method::PUT,
        &format!("/api/recurrences/{}", rec_id),
        Some(json!({ "start_date": "2026-09-01" })),
    )
    .await;
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "CONTA DE LUZ ENEL",
            "amount": 140.0,
            "date": "2026-09-10",
            "type": "EXPENSE",
            "category_id": moradia_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (st, dec_ov2) = send_json(
        &app,
        Method::GET,
        "/api/recurrences/month-overview?month=2026-12",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(dec_ov2["pending_expenses"], 200.0);

    // 6. Confirming December with actual_amount = 220 updates the rule to 220
    let (st, _) = send_json(
        &app,
        Method::POST,
        &format!("/api/recurrences/{}/confirm", rec_id),
        Some(json!({
            "period": "2026-12",
            "date": "2026-12-10",
            "actual_amount": 220.0
        })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, jan_ov) = send_json(
        &app,
        Method::GET,
        "/api/recurrences/month-overview?month=2027-01",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(jan_ov["pending_expenses"], 220.0);

    // 7. Manual edit via PUT to 250 is preserved (not overwritten back to 220)
    let (st, updated_rec) = send_json(
        &app,
        Method::PUT,
        &format!("/api/recurrences/{}", rec_id),
        Some(json!({ "amount": 250.0 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(updated_rec["amount"], 250.0);
}

#[tokio::test]
async fn test_17_investments_crud_filters_and_summary() {
    let (app, _) = test_app();

    // Create BUY Fixed Income with current_value
    let (st, rf) = send_json(
        &app,
        Method::POST,
        "/api/investments/",
        Some(json!({
            "name": "Tesouro Selic 2029",
            "ticker": "selic29",
            "asset_class": "FIXED_INCOME",
            "institution": "Nubank",
            "operation_type": "BUY",
            "date": "2026-11-10",
            "amount": 1000.0,
            "current_value": 1080.0,
            "indexer": "100% SELIC"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    assert_eq!(rf["ticker"], "SELIC29");
    let rf_id = rf["id"].as_i64().unwrap();

    // Create BUY FII
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/investments/",
        Some(json!({
            "name": "CSHG Logística",
            "ticker": "HGLG11",
            "asset_class": "FIIS",
            "institution": "XP",
            "operation_type": "BUY",
            "date": "2026-11-15",
            "quantity": 10.0,
            "unit_price": 160.0,
            "amount": 1600.0
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    // Create SELL & DIVIDEND
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/investments/",
        Some(json!({
            "name": "Tesouro Selic 2029",
            "ticker": "SELIC29",
            "asset_class": "FIXED_INCOME",
            "institution": "Nubank",
            "operation_type": "SELL",
            "date": "2026-12-01",
            "amount": 200.0
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/investments/",
        Some(json!({
            "name": "CSHG Logística",
            "ticker": "HGLG11",
            "asset_class": "FIIS",
            "institution": "XP",
            "operation_type": "DIVIDEND",
            "date": "2026-12-15",
            "amount": 11.0
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    // Summary check
    let (st, sum) = send_json(&app, Method::GET, "/api/investments/summary", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(sum["total_invested"], 2600.0);
    assert_eq!(sum["total_redeemed"], 200.0);
    assert_eq!(sum["total_dividends"], 11.0);
    assert_eq!(sum["net_invested"], 2400.0);
    assert_eq!(sum["current_portfolio_value"], 2480.0);
    assert_eq!(sum["has_current_values"], true);
    assert_eq!(sum["total_return_amount"], 80.0);
    assert_eq!(sum["classes_count"], 2);
    assert_eq!(sum["entries_count"], 4);

    // Filter check
    let (st, filtered) = send_json(
        &app,
        Method::GET,
        "/api/investments/?asset_class=FIIS&operation_type=BUY",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(filtered.as_array().unwrap().len(), 1);

    // Update current_value
    let (st, updated) = send_json(
        &app,
        Method::PUT,
        &format!("/api/investments/{}", rf_id),
        Some(json!({ "current_value": 1100.0 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(updated["current_value"], 1100.0);

    // Delete & verify
    let (st, _) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/investments/{}", rf_id),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    let (st, _) = send_json(
        &app,
        Method::GET,
        &format!("/api/investments/{}", rf_id),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn test_18_emergency_fund_uses_selected_investments() {
    let (app, _) = test_app();
    let moradia_id = get_cat_id(&app, "Moradia & Contas").await;

    // Essential expense of R$ 1000/month
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/transactions/",
        Some(json!({
            "description": "Aluguel",
            "amount": 1000.0,
            "date": "2026-12-05",
            "type": "EXPENSE",
            "category_id": moradia_id
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    // Reserve investment (current_value = 6200)
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/investments/",
        Some(json!({
            "name": "Tesouro Selic 2029",
            "asset_class": "FIXED_INCOME",
            "operation_type": "BUY",
            "date": "2026-12-01",
            "amount": 6000.0,
            "current_value": 6200.0,
            "is_emergency_fund": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    // Non-reserve stock (5000) must NOT be counted
    let (st, stock) = send_json(
        &app,
        Method::POST,
        "/api/investments/",
        Some(json!({
            "name": "Ação XPTO",
            "asset_class": "STOCKS",
            "operation_type": "BUY",
            "date": "2026-12-02",
            "amount": 5000.0,
            "is_emergency_fund": false
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    let stock_id = stock["id"].as_i64().unwrap();

    // Reserve redemption (-200)
    let (st, _) = send_json(
        &app,
        Method::POST,
        "/api/investments/",
        Some(json!({
            "name": "Tesouro Selic 2029",
            "asset_class": "FIXED_INCOME",
            "operation_type": "SELL",
            "date": "2026-12-10",
            "amount": 200.0,
            "is_emergency_fund": true
        })),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);

    let (st, ef) = send_json(
        &app,
        Method::GET,
        "/api/projections/emergency-fund?lookback_months=3&annual_rate=4.5",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(ef["reserve_source"], "investments");
    assert_eq!(ef["emergency_investments_count"], 1);
    assert_eq!(ef["emergency_investments_total"], 6000.0);
    assert_eq!(ef["current_liquid_assets"], 6000.0);
    assert_eq!(ef["months_covered_essential"], 6.0);
    assert_eq!(ef["targets"][1]["is_reached"], true);

    // Toggle stock into reserve via PUT -> total becomes 11000
    let (st, _) = send_json(
        &app,
        Method::PUT,
        &format!("/api/investments/{}", stock_id),
        Some(json!({ "is_emergency_fund": true })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, ef2) = send_json(
        &app,
        Method::GET,
        "/api/projections/emergency-fund?lookback_months=3&annual_rate=4.5",
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(ef2["emergency_investments_count"], 2);
    assert_eq!(ef2["current_liquid_assets"], 11000.0);
}

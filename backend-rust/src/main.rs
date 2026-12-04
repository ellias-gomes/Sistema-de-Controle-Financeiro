use std::net::SocketAddr;

use axum::extract::Request;
use axum::ServiceExt;
use finflow_backend::config::AppConfig;
use finflow_backend::db::init_pool;
use finflow_backend::routes::{build_app, AppState};
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cfg = AppConfig::from_env();
    let pool = init_pool(&cfg.db_path)?;

    let state = AppState {
        pool,
        frontend_dist: cfg.frontend_dist.clone(),
    };
    let app = build_app(state);

    let addr_str = format!("{}:{}", cfg.host, cfg.port);
    let addr: SocketAddr = addr_str.parse()?;
    let listener = TcpListener::bind(addr).await?;

    println!("=====================================================");
    println!("   FinFlow - Livro-Razão Pessoal (Rust / Axum)       ");
    println!("=====================================================");
    println!("Servidor iniciado em: http://{}", addr);
    println!("Banco de dados:       {}", cfg.db_path.display());
    println!("Frontend estático:    {}", cfg.frontend_dist.display());
    println!("=====================================================");

    axum::serve(
        listener,
        ServiceExt::<Request>::into_make_service(app),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;

    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    println!("\nEncerrando FinFlow (Rust) com segurança...");
}

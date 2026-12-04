use std::env;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub db_path: PathBuf,
    pub frontend_dist: PathBuf,
}

impl AppConfig {
    pub fn from_env() -> Self {
        let host = env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
        let port = env::var("PORT")
            .ok()
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(8080);

        let db_path = env::var("DB_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|_| resolve_default_path("backend/financeiro.db"));

        let frontend_dist = env::var("FRONTEND_DIST")
            .map(PathBuf::from)
            .unwrap_or_else(|_| resolve_default_path("frontend/dist"));

        Self {
            host,
            port,
            db_path,
            frontend_dist,
        }
    }
}

/// Resolves a path relative to the workspace root whether started from the repo root,
/// from `backend-rust/`, or from `backend-rust/target/release/`.
fn resolve_default_path(rel: &str) -> PathBuf {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    // 1. Direct relative to CWD (e.g. running from workspace root)
    let direct = cwd.join(rel);
    if direct.exists() || direct.parent().is_some_and(|p| p.exists()) {
        return direct;
    }

    // 2. Relative to parent directory (e.g. running from backend-rust/)
    if let Some(parent) = cwd.parent() {
        let from_parent = parent.join(rel);
        if from_parent.exists() || from_parent.parent().is_some_and(|p| p.exists()) {
            return from_parent;
        }
    }

    // 3. Walk up from current executable path (e.g. backend-rust/target/release/finflow-backend)
    if let Ok(exe) = env::current_exe() {
        let mut dir = exe.parent();
        for _ in 0..5 {
            if let Some(d) = dir {
                let candidate = d.join(rel);
                if candidate.exists() || candidate.parent().is_some_and(|p| p.exists()) {
                    return candidate;
                }
                dir = d.parent();
            } else {
                break;
            }
        }
    }

    direct
}

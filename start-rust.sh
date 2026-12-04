#!/usr/bin/env bash
set -euo pipefail

# FinFlow - Inicialização em processo único (Backend Rust / Axum + Frontend estático)
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

export HOST="${HOST:-0.0.0.0}"
export PORT="${PORT:-8080}"
export DB_PATH="${DB_PATH:-$SCRIPT_DIR/backend/financeiro.db}"
export FRONTEND_DIST="${FRONTEND_DIST:-$SCRIPT_DIR/frontend/dist}"

BIN="$SCRIPT_DIR/backend-rust/target/release/finflow-backend"

needs_build=0
if [ ! -x "$BIN" ]; then
    needs_build=1
elif [ -n "$(find "$SCRIPT_DIR/backend-rust/src" "$SCRIPT_DIR/backend-rust/Cargo.toml" -newer "$BIN" 2>/dev/null)" ]; then
    needs_build=1
fi

if [ "$needs_build" -eq 1 ]; then
    echo "Compilando FinFlow Rust em modo release (--release)..."
    cargo build --release --manifest-path "$SCRIPT_DIR/backend-rust/Cargo.toml"
fi

exec "$BIN"

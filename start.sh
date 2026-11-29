#!/usr/bin/env bash
set -euo pipefail

# FinFlow - Inicialização em processo único (compatível com Termux / Linux ARM e reverse proxy)
HOST="${HOST:-0.0.0.0}"
PORT="${PORT:-8080}"

echo "====================================================="
echo "   FinFlow - Livro-Razão Pessoal (Processo Único)    "
echo "====================================================="

# Cria venv localmente apenas se ainda não existir na máquina destino
if [ ! -d "venv" ]; then
    echo "Criando ambiente virtual Python..."
    python3 -m venv venv
    ./venv/bin/pip install --upgrade pip
    ./venv/bin/pip install -r backend/requirements.txt
fi

echo "Iniciando servidor em http://${HOST}:${PORT}"
echo "Banco de dados: backend/financeiro.db"
echo "====================================================="

exec ./venv/bin/python -m uvicorn backend.app.main:app --host "$HOST" --port "$PORT"

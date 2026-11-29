#!/usr/bin/env bash
set -euo pipefail

# FinFlow - Inicialização em processo único (Flask + Waitress, 100% Python puro para Termux / ARM)
HOST="${HOST:-0.0.0.0}"
PORT="${PORT:-8080}"

echo "====================================================="
echo "   FinFlow - Livro-Razão Pessoal (Flask + Waitress)  "
echo "====================================================="

# Cria venv localmente apenas se ainda não existir na máquina destino
if [ ! -d "venv" ]; then
    echo "Criando ambiente virtual Python..."
    python3 -m venv venv
    ./venv/bin/python -m pip install --upgrade pip
    ./venv/bin/python -m pip install -r backend/requirements.txt
fi

echo "Iniciando servidor em http://${HOST}:${PORT}"
echo "Banco de dados: backend/financeiro.db"
echo "====================================================="

exec ./venv/bin/python -m waitress --host="$HOST" --port="$PORT" backend.app.main:app

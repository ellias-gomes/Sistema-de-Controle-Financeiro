@echo off
setlocal
cd /d "%~dp0"

if "%HOST%"=="" set HOST=0.0.0.0
if "%PORT%"=="" set PORT=8080
if "%DB_PATH%"=="" set DB_PATH=%cd%\backend\financeiro.db
if "%FRONTEND_DIST%"=="" set FRONTEND_DIST=%cd%\frontend\dist

set BIN=%cd%\backend-rust\target\release\finflow-backend.exe

if not exist "%BIN%" (
    echo Compilando FinFlow Rust em modo release...
    cargo build --release --manifest-path "%cd%\backend-rust\Cargo.toml"
    if errorlevel 1 (
        echo Erro ao compilar o backend Rust. Verifique se o Cargo/Rust esta instalado.
        pause
        exit /b 1
    )
)

"%BIN%"

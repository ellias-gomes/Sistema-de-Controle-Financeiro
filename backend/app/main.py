from pathlib import Path
from contextlib import asynccontextmanager
from fastapi import FastAPI, HTTPException
from fastapi.middleware.cors import CORSMiddleware
from fastapi.responses import FileResponse
from fastapi.staticfiles import StaticFiles
from .database import engine, Base, ensure_schema_migrations
from .routers import (
    categories,
    transactions,
    dashboard,
    projections,
    import_statements,
    budgets,
    categorization,
    recurrences,
)
from .seed import seed_database

FRONTEND_DIST = Path(__file__).resolve().parent.parent.parent / "frontend" / "dist"


@asynccontextmanager
async def lifespan(app: FastAPI):
    # Ensure tables and incremental column migrations exist
    Base.metadata.create_all(bind=engine)
    ensure_schema_migrations(engine)
    # Seed default data if database is fresh
    seed_database()
    yield


app = FastAPI(
    title="Controle Financeiro Pessoal API",
    description="API local e rápida com SQLite para gestão financeira, categorização por similaridade, recorrências e projeção de inflação",
    version="2.0.0",
    lifespan=lifespan,
)

# Enable CORS for local frontend development
app.add_middleware(
    CORSMiddleware,
    allow_origins=["*"],
    allow_credentials=True,
    allow_methods=["*"],
    allow_headers=["*"],
)


# Prevent browser/client caching of API responses and HTML shell
@app.middleware("http")
async def add_no_cache_header(request, call_next):
    response = await call_next(request)
    if request.url.path.startswith("/api") or not request.url.path.startswith("/assets"):
        response.headers["Cache-Control"] = "no-cache, no-store, must-revalidate, max-age=0"
        response.headers["Pragma"] = "no-cache"
        response.headers["Expires"] = "0"
    return response


# Register API routers
app.include_router(dashboard.router, prefix="/api")
app.include_router(transactions.router, prefix="/api")
app.include_router(categories.router, prefix="/api")
app.include_router(projections.router, prefix="/api")
app.include_router(import_statements.router, prefix="/api")
app.include_router(budgets.router, prefix="/api")
app.include_router(categorization.router, prefix="/api")
app.include_router(recurrences.router, prefix="/api")


@app.get("/api/health")
def health_check():
    return {"status": "ok", "app": "Controle Financeiro Pessoal", "version": "2.0.0"}


# Serve built React frontend (frontend/dist) in single-process production mode
if FRONTEND_DIST.is_dir():
    assets_dir = FRONTEND_DIST / "assets"
    if assets_dir.is_dir():
        app.mount("/assets", StaticFiles(directory=str(assets_dir)), name="frontend-assets")

    @app.get("/{full_path:path}", include_in_schema=False)
    async def serve_spa(full_path: str):
        if full_path == "api" or full_path.startswith("api/"):
            raise HTTPException(status_code=404, detail="Not Found")

        if full_path:
            candidate = (FRONTEND_DIST / full_path).resolve()
            if candidate.is_relative_to(FRONTEND_DIST.resolve()) and candidate.is_file():
                return FileResponse(candidate)

        index_file = FRONTEND_DIST / "index.html"
        if index_file.is_file():
            return FileResponse(index_file)
        raise HTTPException(status_code=404, detail="Frontend build not found")

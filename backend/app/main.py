from pathlib import Path
from flask import Flask, jsonify, request, send_from_directory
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
    investments,
)
from .seed import seed_database

FRONTEND_DIST = Path(__file__).resolve().parent.parent.parent / "frontend" / "dist"


def create_app() -> Flask:
    app = Flask(__name__, static_folder=None)
    app.url_map.strict_slashes = False
    app.json.sort_keys = False

    # Initialize database, incremental migrations, and seed data
    Base.metadata.create_all(bind=engine)
    ensure_schema_migrations(engine)
    seed_database()

    # CORS + No-cache headers for API and SPA HTML shell
    @app.before_request
    def handle_preflight():
        if request.method == "OPTIONS":
            resp = app.make_default_options_response()
            resp.headers["Access-Control-Allow-Origin"] = "*"
            resp.headers["Access-Control-Allow-Methods"] = "GET, POST, PUT, DELETE, OPTIONS"
            resp.headers["Access-Control-Allow-Headers"] = (
                request.headers.get("Access-Control-Request-Headers") or "Content-Type, Cache-Control, Pragma"
            )
            return resp

    @app.after_request
    def add_headers(response):
        response.headers["Access-Control-Allow-Origin"] = "*"
        response.headers["Access-Control-Allow-Methods"] = "GET, POST, PUT, DELETE, OPTIONS"
        response.headers["Access-Control-Allow-Headers"] = "Content-Type, Cache-Control, Pragma"

        if request.path.startswith("/api") or not request.path.startswith("/assets"):
            response.headers["Cache-Control"] = "no-cache, no-store, must-revalidate, max-age=0"
            response.headers["Pragma"] = "no-cache"
            response.headers["Expires"] = "0"
        return response

    # Register API blueprints
    app.register_blueprint(dashboard.bp)
    app.register_blueprint(transactions.bp)
    app.register_blueprint(categories.bp)
    app.register_blueprint(projections.bp)
    app.register_blueprint(import_statements.bp)
    app.register_blueprint(budgets.bp)
    app.register_blueprint(categorization.bp)
    app.register_blueprint(recurrences.bp)
    app.register_blueprint(investments.bp)

    @app.get("/api/health")
    def health_check():
        return jsonify({"status": "ok", "app": "Controle Financeiro Pessoal", "version": "2.0.0"})

    # Serve built React frontend (frontend/dist) with SPA fallback
    @app.get("/")
    @app.get("/<path:full_path>")
    def serve_spa(full_path: str = ""):
        if full_path == "api" or full_path.startswith("api/"):
            return jsonify({"detail": "Not Found"}), 404

        if not FRONTEND_DIST.is_dir():
            return jsonify({"detail": "Frontend build not found"}), 404

        if full_path:
            dist_root = FRONTEND_DIST.resolve()
            candidate = (FRONTEND_DIST / full_path).resolve()
            if candidate.is_relative_to(dist_root) and candidate.is_file():
                rel = candidate.relative_to(dist_root)
                return send_from_directory(str(dist_root), str(rel))

        index_file = FRONTEND_DIST / "index.html"
        if index_file.is_file():
            return send_from_directory(str(FRONTEND_DIST.resolve()), "index.html")
        return jsonify({"detail": "Frontend build not found"}), 404

    return app


app = create_app()

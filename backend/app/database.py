from contextlib import contextmanager
from sqlalchemy import create_engine, event, text
from sqlalchemy.orm import declarative_base, sessionmaker
import os

# SQLite database stored locally in backend/financeiro.db
DB_PATH = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "financeiro.db")
SQLALCHEMY_DATABASE_URL = f"sqlite:///{DB_PATH}"

engine = create_engine(
    SQLALCHEMY_DATABASE_URL,
    connect_args={"check_same_thread": False}
)

# Enable foreign keys for SQLite
@event.listens_for(engine, "connect")
def set_sqlite_pragma(dbapi_connection, connection_record):
    cursor = dbapi_connection.cursor()
    cursor.execute("PRAGMA foreign_keys=ON")
    cursor.close()

SessionLocal = sessionmaker(autocommit=False, autoflush=False, bind=engine)

Base = declarative_base()


def get_db():
    db = SessionLocal()
    try:
        yield db
    finally:
        db.close()


@contextmanager
def db_session():
    db = SessionLocal()
    try:
        yield db
    finally:
        db.close()


def ensure_schema_migrations(target_engine=None):
    """
    Idempotent schema migration helper for SQLite.
    Ensures new columns added to existing tables (such as `transactions`) are created
    without losing existing data in `financeiro.db`, and backfills `normalized_description`.
    """
    eng = target_engine or engine
    Base.metadata.create_all(bind=eng)

    with eng.begin() as conn:
        # Inspect columns of `transactions`
        rows = conn.execute(text("PRAGMA table_info(transactions)")).fetchall()
        existing_cols = {row[1] for row in rows}

        migrations = [
            ("normalized_description", "VARCHAR(255)"),
            ("external_id", "VARCHAR(120)"),
            ("categorization_source", "VARCHAR(30) DEFAULT 'MANUAL'"),
            ("categorization_confidence", "FLOAT"),
            ("recurring_id", "INTEGER REFERENCES recurring_items(id) ON DELETE SET NULL"),
            ("recurring_period", "VARCHAR(20)"),
        ]

        for col_name, col_def in migrations:
            if col_name not in existing_cols:
                conn.execute(text(f"ALTER TABLE transactions ADD COLUMN {col_name} {col_def}"))

        # Create helpful indexes if not present
        conn.execute(text("CREATE INDEX IF NOT EXISTS ix_transactions_normalized_description ON transactions (normalized_description)"))
        conn.execute(text("CREATE INDEX IF NOT EXISTS ix_transactions_recurring_id ON transactions (recurring_id)"))
        conn.execute(text("CREATE INDEX IF NOT EXISTS ix_transactions_external_id ON transactions (external_id)"))

        # Inspect columns of `categories`
        cat_rows = conn.execute(text("PRAGMA table_info(categories)")).fetchall()
        cat_existing_cols = {row[1] for row in cat_rows}
        if "is_invoice" not in cat_existing_cols:
            conn.execute(text("ALTER TABLE categories ADD COLUMN is_invoice BOOLEAN DEFAULT 0"))

        # Ensure `investments` table indexes and incremental columns exist
        inv_rows = conn.execute(text("PRAGMA table_info(investments)")).fetchall()
        inv_existing_cols = {row[1] for row in inv_rows}
        if "is_emergency_fund" not in inv_existing_cols:
            conn.execute(text("ALTER TABLE investments ADD COLUMN is_emergency_fund BOOLEAN DEFAULT 0"))
        conn.execute(text("CREATE INDEX IF NOT EXISTS ix_investments_date ON investments (date)"))
        conn.execute(text("CREATE INDEX IF NOT EXISTS ix_investments_asset_class ON investments (asset_class)"))

    # Backfill normalized_description for existing transactions where it is NULL
    from .services.categorizer import clean_bank_description
    from .models import Transaction

    SessionTesting = sessionmaker(autocommit=False, autoflush=False, bind=eng)
    db = SessionTesting()
    try:
        unnormalized = db.query(Transaction).filter(Transaction.normalized_description.is_(None)).all()
        if unnormalized:
            for tx in unnormalized:
                tx.normalized_description = clean_bank_description(tx.description)
                if not tx.categorization_source:
                    tx.categorization_source = "MANUAL"
            db.commit()
    finally:
        db.close()

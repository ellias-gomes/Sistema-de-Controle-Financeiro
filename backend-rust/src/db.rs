use std::collections::{HashMap, HashSet};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};

use rusqlite::{params, Connection, Row};

use crate::error::AppResult;
use crate::models::{
    CategorizationRule, Category, CategoryBudget, Investment, RecurringItemOut, Transaction,
};
use crate::services::categorizer::clean_bank_description;
use crate::services::recurrences::compute_equivalent_amounts;
use crate::utils::{to_iso_timestamp, utc_now_db};

struct PoolInner {
    db_path: Option<PathBuf>,
    enable_wal: bool,
    max_size: usize,
    created: usize,
    idle: Vec<Connection>,
}

/// Lightweight, `std`-only SQLite connection pool (avoids `r2d2` / `parking_lot`
/// which invoke `futex_time64` on 32-bit ARMv7 Android and trigger `SIGSYS`).
#[derive(Clone)]
pub struct DbPool {
    state: Arc<(Mutex<PoolInner>, Condvar)>,
}

pub struct DbConn {
    conn: Option<Connection>,
    pool: DbPool,
}

impl Deref for DbConn {
    type Target = Connection;
    fn deref(&self) -> &Self::Target {
        self.conn.as_ref().expect("DbConn already returned to pool")
    }
}

impl DerefMut for DbConn {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.conn.as_mut().expect("DbConn already returned to pool")
    }
}

impl Drop for DbConn {
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take() {
            let (lock, cvar) = &*self.pool.state;
            if let Ok(mut guard) = lock.lock() {
                guard.idle.push(conn);
                cvar.notify_one();
            }
        }
    }
}

impl DbPool {
    fn open_connection(db_path: Option<&Path>, enable_wal: bool) -> AppResult<Connection> {
        let conn = match db_path {
            Some(path) => Connection::open(path)?,
            None => Connection::open_in_memory()?,
        };
        let mut pragmas = String::from(
            "PRAGMA foreign_keys = ON;\
             PRAGMA busy_timeout = 5000;\
             PRAGMA synchronous = NORMAL;\
             PRAGMA temp_store = MEMORY;\
             PRAGMA cache_size = -16000;",
        );
        if enable_wal {
            pragmas.push_str("PRAGMA journal_mode = WAL;");
        }
        conn.execute_batch(&pragmas)?;
        Ok(conn)
    }

    pub fn get(&self) -> AppResult<DbConn> {
        let (lock, cvar) = &*self.state;
        let mut guard = lock
            .lock()
            .map_err(|_| crate::error::AppError::internal("Pool de conexões corrompido"))?;

        loop {
            if let Some(conn) = guard.idle.pop() {
                return Ok(DbConn {
                    conn: Some(conn),
                    pool: self.clone(),
                });
            }
            if guard.created < guard.max_size {
                let path = guard.db_path.clone();
                let wal = guard.enable_wal;
                guard.created += 1;
                drop(guard);
                match Self::open_connection(path.as_deref(), wal) {
                    Ok(conn) => {
                        return Ok(DbConn {
                            conn: Some(conn),
                            pool: self.clone(),
                        });
                    }
                    Err(e) => {
                        if let Ok(mut g) = lock.lock() {
                            g.created = g.created.saturating_sub(1);
                            cvar.notify_one();
                        }
                        return Err(e);
                    }
                }
            }
            guard = cvar
                .wait(guard)
                .map_err(|_| crate::error::AppError::internal("Pool de conexões corrompido"))?;
        }
    }
}

pub fn init_pool(db_path: &Path) -> AppResult<DbPool> {
    if let Some(parent) = db_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| {
            crate::error::AppError::internal(format!("Não foi possível criar pasta do banco: {}", e))
        })?;
    }

    let pool = DbPool {
        state: Arc::new((
            Mutex::new(PoolInner {
                db_path: Some(db_path.to_path_buf()),
                enable_wal: true,
                max_size: 16,
                created: 0,
                idle: Vec::with_capacity(4),
            }),
            Condvar::new(),
        )),
    };

    {
        let conn = pool.get()?;
        ensure_schema_migrations(&conn)?;
        seed_default_categories(&conn)?;
    }

    Ok(pool)
}

pub fn init_in_memory_pool() -> AppResult<DbPool> {
    // Single connection so all callers share the exact same in-memory SQLite database.
    let pool = DbPool {
        state: Arc::new((
            Mutex::new(PoolInner {
                db_path: None,
                enable_wal: false,
                max_size: 1,
                created: 0,
                idle: Vec::with_capacity(1),
            }),
            Condvar::new(),
        )),
    };

    {
        let conn = pool.get()?;
        ensure_schema_migrations(&conn)?;
        seed_default_categories(&conn)?;
    }

    Ok(pool)
}

/// Idempotent schema creation + incremental migrations + backfill of `normalized_description`.
/// Maintains 100% compatibility with existing `backend/financeiro.db` files created by SQLAlchemy.
pub fn ensure_schema_migrations(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS categories (
            id INTEGER NOT NULL PRIMARY KEY,
            name VARCHAR(100) NOT NULL,
            type VARCHAR(20) NOT NULL DEFAULT 'EXPENSE',
            color VARCHAR(20) DEFAULT '#6366F1',
            icon VARCHAR(50) DEFAULT 'Tag',
            is_essential BOOLEAN DEFAULT 0,
            is_invoice BOOLEAN DEFAULT 0,
            created_at DATETIME
        );
        CREATE UNIQUE INDEX IF NOT EXISTS ix_categories_name ON categories (name);
        CREATE INDEX IF NOT EXISTS ix_categories_id ON categories (id);

        CREATE TABLE IF NOT EXISTS category_budgets (
            id INTEGER NOT NULL PRIMARY KEY,
            category_id INTEGER NOT NULL,
            monthly_limit FLOAT NOT NULL DEFAULT 0.0,
            created_at DATETIME,
            updated_at DATETIME,
            FOREIGN KEY(category_id) REFERENCES categories (id) ON DELETE CASCADE
        );
        CREATE UNIQUE INDEX IF NOT EXISTS ix_category_budgets_category_id ON category_budgets (category_id);
        CREATE INDEX IF NOT EXISTS ix_category_budgets_id ON category_budgets (id);

        CREATE TABLE IF NOT EXISTS categorization_rules (
            id INTEGER NOT NULL PRIMARY KEY,
            pattern VARCHAR(255) NOT NULL,
            raw_example VARCHAR(255),
            match_type VARCHAR(20) NOT NULL DEFAULT 'CONTAINS',
            transaction_type VARCHAR(20) NOT NULL DEFAULT 'EXPENSE',
            category_id INTEGER NOT NULL,
            min_amount FLOAT,
            max_amount FLOAT,
            priority INTEGER DEFAULT 100,
            hits_count INTEGER DEFAULT 0,
            is_active BOOLEAN DEFAULT 1,
            created_at DATETIME,
            FOREIGN KEY(category_id) REFERENCES categories (id) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS ix_categorization_rules_category_id ON categorization_rules (category_id);
        CREATE INDEX IF NOT EXISTS ix_categorization_rules_id ON categorization_rules (id);
        CREATE INDEX IF NOT EXISTS ix_categorization_rules_pattern ON categorization_rules (pattern);

        CREATE TABLE IF NOT EXISTS recurring_items (
            id INTEGER NOT NULL PRIMARY KEY,
            title VARCHAR(255) NOT NULL,
            description VARCHAR(255),
            match_keywords VARCHAR(255),
            amount FLOAT NOT NULL,
            is_variable_amount BOOLEAN DEFAULT 0,
            type VARCHAR(20) NOT NULL DEFAULT 'EXPENSE',
            sub_type VARCHAR(30) NOT NULL DEFAULT 'REGULAR',
            category_id INTEGER,
            payment_method VARCHAR(50) DEFAULT 'PIX',
            kind VARCHAR(30) NOT NULL DEFAULT 'FIXED_PERSONAL',
            frequency VARCHAR(20) NOT NULL DEFAULT 'MONTHLY',
            day_of_month INTEGER,
            day_of_week INTEGER,
            month_of_year INTEGER,
            start_date VARCHAR(10) NOT NULL,
            end_date VARCHAR(10),
            total_installments INTEGER,
            auto_create_transaction BOOLEAN DEFAULT 0,
            is_active BOOLEAN DEFAULT 1,
            notes TEXT,
            created_at DATETIME,
            updated_at DATETIME,
            FOREIGN KEY(category_id) REFERENCES categories (id) ON DELETE SET NULL
        );
        CREATE INDEX IF NOT EXISTS ix_recurring_items_id ON recurring_items (id);

        CREATE TABLE IF NOT EXISTS recurring_skips (
            id INTEGER NOT NULL PRIMARY KEY,
            recurring_id INTEGER NOT NULL,
            period VARCHAR(20) NOT NULL,
            reason VARCHAR(255),
            created_at DATETIME,
            FOREIGN KEY(recurring_id) REFERENCES recurring_items (id) ON DELETE CASCADE
        );
        CREATE INDEX IF NOT EXISTS ix_recurring_skips_period ON recurring_skips (period);
        CREATE INDEX IF NOT EXISTS ix_recurring_skips_recurring_id ON recurring_skips (recurring_id);
        CREATE INDEX IF NOT EXISTS ix_recurring_skips_id ON recurring_skips (id);

        CREATE TABLE IF NOT EXISTS transactions (
            id INTEGER NOT NULL PRIMARY KEY,
            description VARCHAR(255) NOT NULL,
            normalized_description VARCHAR(255),
            external_id VARCHAR(120),
            amount FLOAT NOT NULL,
            date VARCHAR(10) NOT NULL,
            type VARCHAR(20) NOT NULL,
            sub_type VARCHAR(30) NOT NULL DEFAULT 'REGULAR',
            payment_method VARCHAR(50) DEFAULT 'PIX',
            notes TEXT,
            categorization_source VARCHAR(30) DEFAULT 'MANUAL',
            categorization_confidence FLOAT,
            created_at DATETIME,
            category_id INTEGER,
            recurring_id INTEGER,
            recurring_period VARCHAR(20),
            FOREIGN KEY(category_id) REFERENCES categories (id) ON DELETE SET NULL,
            FOREIGN KEY(recurring_id) REFERENCES recurring_items (id) ON DELETE SET NULL
        );
        CREATE INDEX IF NOT EXISTS ix_transactions_id ON transactions (id);
        CREATE INDEX IF NOT EXISTS ix_transactions_date ON transactions (date);

        CREATE TABLE IF NOT EXISTS investments (
            id INTEGER NOT NULL PRIMARY KEY,
            name VARCHAR(120) NOT NULL,
            ticker VARCHAR(30),
            asset_class VARCHAR(40) NOT NULL DEFAULT 'FIXED_INCOME',
            institution VARCHAR(100),
            operation_type VARCHAR(20) NOT NULL DEFAULT 'BUY',
            date VARCHAR(10) NOT NULL,
            quantity FLOAT,
            unit_price FLOAT,
            amount FLOAT NOT NULL,
            current_value FLOAT,
            indexer VARCHAR(60),
            maturity_date VARCHAR(10),
            is_emergency_fund BOOLEAN DEFAULT 0,
            notes TEXT,
            created_at DATETIME,
            updated_at DATETIME
        );
        CREATE INDEX IF NOT EXISTS ix_investments_id ON investments (id);
        CREATE INDEX IF NOT EXISTS ix_investments_date ON investments (date);
        CREATE INDEX IF NOT EXISTS ix_investments_asset_class ON investments (asset_class);
        ",
    )?;

    // Incremental migration for existing `investments` tables
    let inv_cols = get_table_columns(conn, "investments")?;
    if !inv_cols.contains("is_emergency_fund") {
        conn.execute(
            "ALTER TABLE investments ADD COLUMN is_emergency_fund BOOLEAN DEFAULT 0",
            [],
        )?;
    }

    // Inspect existing columns of `transactions` for incremental migrations on older DBs
    let tx_cols = get_table_columns(conn, "transactions")?;
    let tx_migrations: [(&str, &str); 6] = [
        ("normalized_description", "VARCHAR(255)"),
        ("external_id", "VARCHAR(120)"),
        ("categorization_source", "VARCHAR(30) DEFAULT 'MANUAL'"),
        ("categorization_confidence", "FLOAT"),
        (
            "recurring_id",
            "INTEGER REFERENCES recurring_items(id) ON DELETE SET NULL",
        ),
        ("recurring_period", "VARCHAR(20)"),
    ];
    for (col_name, col_def) in tx_migrations {
        if !tx_cols.contains(col_name) {
            conn.execute(
                &format!("ALTER TABLE transactions ADD COLUMN {} {}", col_name, col_def),
                [],
            )?;
        }
    }

    conn.execute_batch(
        "
        CREATE INDEX IF NOT EXISTS ix_transactions_normalized_description ON transactions (normalized_description);
        CREATE INDEX IF NOT EXISTS ix_transactions_recurring_id ON transactions (recurring_id);
        CREATE INDEX IF NOT EXISTS ix_transactions_external_id ON transactions (external_id);
        ",
    )?;

    // Inspect existing columns of `categories`
    let cat_cols = get_table_columns(conn, "categories")?;
    if !cat_cols.contains("is_invoice") {
        conn.execute(
            "ALTER TABLE categories ADD COLUMN is_invoice BOOLEAN DEFAULT 0",
            [],
        )?;
    }

    // Backfill normalized_description where NULL
    let mut to_backfill: Vec<(i64, String, Option<String>)> = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT id, description, categorization_source FROM transactions WHERE normalized_description IS NULL",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        for row in rows {
            to_backfill.push(row?);
        }
    }
    if !to_backfill.is_empty() {
        let mut update_stmt = conn.prepare(
            "UPDATE transactions SET normalized_description = ?1, categorization_source = ?2 WHERE id = ?3",
        )?;
        for (id, desc, src) in to_backfill {
            let clean = clean_bank_description(&desc);
            let final_src = match src {
                Some(ref s) if !s.is_empty() => s.clone(),
                _ => "MANUAL".to_string(),
            };
            update_stmt.execute(params![clean, final_src, id])?;
        }
    }

    Ok(())
}

fn get_table_columns(conn: &Connection, table: &str) -> AppResult<HashSet<String>> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({})", table))?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(1))?;
    let mut cols = HashSet::new();
    for r in rows {
        cols.insert(r?);
    }
    Ok(cols)
}

pub struct DefaultCategorySpec {
    pub name: &'static str,
    pub cat_type: &'static str,
    pub color: &'static str,
    pub icon: &'static str,
    pub is_essential: bool,
    pub is_invoice: bool,
}

pub const DEFAULT_CATEGORIES: &[DefaultCategorySpec] = &[
    // Despesas Essenciais
    DefaultCategorySpec { name: "Moradia & Contas", cat_type: "EXPENSE", color: "#3B82F6", icon: "Home", is_essential: true, is_invoice: false },
    DefaultCategorySpec { name: "Alimentação & Mercado", cat_type: "EXPENSE", color: "#10B981", icon: "ShoppingCart", is_essential: true, is_invoice: false },
    DefaultCategorySpec { name: "Transporte & Combustível", cat_type: "EXPENSE", color: "#F59E0B", icon: "Car", is_essential: true, is_invoice: false },
    DefaultCategorySpec { name: "Saúde & Farmácia", cat_type: "EXPENSE", color: "#EF4444", icon: "HeartPulse", is_essential: true, is_invoice: false },
    DefaultCategorySpec { name: "Educação & Cursos", cat_type: "EXPENSE", color: "#8B5CF6", icon: "GraduationCap", is_essential: true, is_invoice: false },
    // Despesas Estilo de Vida / Lazer
    DefaultCategorySpec { name: "Lazer & Restaurantes", cat_type: "EXPENSE", color: "#EC4899", icon: "Utensils", is_essential: false, is_invoice: false },
    DefaultCategorySpec { name: "Assinaturas & Serviços", cat_type: "EXPENSE", color: "#06B6D4", icon: "Tv", is_essential: false, is_invoice: false },
    DefaultCategorySpec { name: "Compras Pessoais", cat_type: "EXPENSE", color: "#F97316", icon: "ShoppingBag", is_essential: false, is_invoice: false },
    DefaultCategorySpec { name: "Fatura do Cartão", cat_type: "EXPENSE", color: "#4F46E5", icon: "CreditCard", is_essential: false, is_invoice: true },
    DefaultCategorySpec { name: "Outros Gastos", cat_type: "EXPENSE", color: "#64748B", icon: "MoreHorizontal", is_essential: false, is_invoice: false },
    // Receitas
    DefaultCategorySpec { name: "Salário Mensal", cat_type: "INCOME", color: "#10B981", icon: "Briefcase", is_essential: false, is_invoice: false },
    DefaultCategorySpec { name: "Adiantamento Salarial", cat_type: "INCOME", color: "#14B8A6", icon: "Coins", is_essential: false, is_invoice: false },
    DefaultCategorySpec { name: "Renda Extra & Freelance", cat_type: "INCOME", color: "#6366F1", icon: "Zap", is_essential: false, is_invoice: false },
    DefaultCategorySpec { name: "Rendimentos & Investimentos", cat_type: "INCOME", color: "#84CC16", icon: "TrendingUp", is_essential: false, is_invoice: false },
];

pub fn seed_default_categories(conn: &Connection) -> AppResult<()> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM categories", [], |r| r.get(0))?;
    if count > 0 {
        return Ok(());
    }

    let now = utc_now_db();
    let mut stmt = conn.prepare(
        "INSERT INTO categories (name, type, color, icon, is_essential, is_invoice, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    for cat in DEFAULT_CATEGORIES {
        stmt.execute(params![
            cat.name,
            cat.cat_type,
            cat.color,
            cat.icon,
            cat.is_essential,
            cat.is_invoice,
            now
        ])?;
    }
    Ok(())
}

// ==========================================
// SHARED ROW MAPPERS & BATCH HELPERS
// ==========================================

pub const CATEGORY_COLS: &str =
    "id, name, type, color, icon, is_essential, is_invoice, created_at";

pub fn map_category(row: &Row<'_>) -> rusqlite::Result<Category> {
    Ok(Category {
        id: row.get(0)?,
        name: row.get(1)?,
        cat_type: row.get(2)?,
        color: row
            .get::<_, Option<String>>(3)?
            .unwrap_or_else(|| "#6366F1".to_string()),
        icon: row
            .get::<_, Option<String>>(4)?
            .unwrap_or_else(|| "Tag".to_string()),
        is_essential: row.get::<_, Option<bool>>(5)?.unwrap_or(false),
        is_invoice: row.get::<_, Option<bool>>(6)?.unwrap_or(false),
        created_at: to_iso_timestamp(row.get(7)?),
    })
}

pub fn load_category_map(conn: &Connection) -> AppResult<HashMap<i64, Category>> {
    let mut stmt = conn.prepare_cached(&format!("SELECT {} FROM categories", CATEGORY_COLS))?;
    let rows = stmt.query_map([], map_category)?;
    let mut map = HashMap::new();
    for r in rows {
        let cat = r?;
        map.insert(cat.id, cat);
    }
    Ok(map)
}

pub fn load_all_categories(
    conn: &Connection,
    cat_type: Option<&str>,
) -> AppResult<Vec<Category>> {
    let mut out = Vec::new();
    if let Some(t) = cat_type {
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT {} FROM categories WHERE type = ?1 ORDER BY name ASC",
            CATEGORY_COLS
        ))?;
        let rows = stmt.query_map(params![t.to_uppercase()], map_category)?;
        for r in rows {
            out.push(r?);
        }
    } else {
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT {} FROM categories ORDER BY name ASC",
            CATEGORY_COLS
        ))?;
        let rows = stmt.query_map([], map_category)?;
        for r in rows {
            out.push(r?);
        }
    }
    Ok(out)
}

pub fn get_category_by_id(conn: &Connection, id: i64) -> AppResult<Option<Category>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {} FROM categories WHERE id = ?1",
        CATEGORY_COLS
    ))?;
    let mut rows = stmt.query_map(params![id], map_category)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub const TX_COLS: &str = "id, description, normalized_description, external_id, amount, date, type, sub_type, category_id, payment_method, notes, categorization_source, categorization_confidence, recurring_id, recurring_period, created_at";

pub fn map_transaction(
    row: &Row<'_>,
    cat_map: &HashMap<i64, Category>,
) -> rusqlite::Result<Transaction> {
    let category_id: Option<i64> = row.get(8)?;
    let category = category_id.and_then(|cid| cat_map.get(&cid).cloned());
    Ok(Transaction {
        id: row.get(0)?,
        description: row.get(1)?,
        normalized_description: row.get(2)?,
        external_id: row.get(3)?,
        amount: row.get(4)?,
        date: row.get(5)?,
        tx_type: row.get(6)?,
        sub_type: row.get(7)?,
        category_id,
        payment_method: row.get(9)?,
        notes: row.get(10)?,
        categorization_source: row.get(11)?,
        categorization_confidence: row.get(12)?,
        recurring_id: row.get(13)?,
        recurring_period: row.get(14)?,
        created_at: to_iso_timestamp(row.get(15)?),
        category,
    })
}

pub fn get_transaction_by_id(conn: &Connection, id: i64) -> AppResult<Option<Transaction>> {
    let cat_map = load_category_map(conn)?;
    let mut stmt =
        conn.prepare_cached(&format!("SELECT {} FROM transactions WHERE id = ?1", TX_COLS))?;
    let mut rows = stmt.query_map(params![id], |r| map_transaction(r, &cat_map))?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub const RULE_COLS: &str = "id, pattern, raw_example, match_type, transaction_type, category_id, min_amount, max_amount, priority, hits_count, is_active, created_at";

pub fn map_rule(
    row: &Row<'_>,
    cat_map: &HashMap<i64, Category>,
) -> rusqlite::Result<CategorizationRule> {
    let category_id: i64 = row.get(5)?;
    let category = cat_map.get(&category_id).cloned();
    let hits: i64 = row.get::<_, Option<i64>>(9)?.unwrap_or(0);
    let (cat_name, cat_color, cat_icon) = match &category {
        Some(c) => (c.name.clone(), c.color.clone(), c.icon.clone()),
        None => (
            "Categoria".to_string(),
            "#8A867E".to_string(),
            "Tag".to_string(),
        ),
    };
    Ok(CategorizationRule {
        id: row.get(0)?,
        pattern: row.get(1)?,
        raw_example: row.get(2)?,
        match_type: row.get(3)?,
        transaction_type: row.get(4)?,
        category_id,
        min_amount: row.get(6)?,
        max_amount: row.get(7)?,
        priority: row.get::<_, Option<i64>>(8)?.unwrap_or(100),
        hits_count: hits,
        usage_count: hits,
        is_active: row.get::<_, Option<bool>>(10)?.unwrap_or(true),
        created_at: to_iso_timestamp(row.get(11)?),
        category,
        category_name: cat_name,
        category_color: cat_color,
        category_icon: cat_icon,
    })
}

pub fn get_rule_by_id(conn: &Connection, id: i64) -> AppResult<Option<CategorizationRule>> {
    let cat_map = load_category_map(conn)?;
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {} FROM categorization_rules WHERE id = ?1",
        RULE_COLS
    ))?;
    let mut rows = stmt.query_map(params![id], |r| map_rule(r, &cat_map))?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub const REC_COLS: &str = "id, title, description, match_keywords, amount, is_variable_amount, type, sub_type, category_id, payment_method, kind, frequency, day_of_month, day_of_week, month_of_year, start_date, end_date, total_installments, auto_create_transaction, is_active, notes, created_at, updated_at";

pub fn map_recurring_item(
    row: &Row<'_>,
    cat_map: &HashMap<i64, Category>,
) -> rusqlite::Result<RecurringItemOut> {
    let amount: f64 = row.get(4)?;
    let frequency: String = row.get(11)?;
    let (monthly_equivalent, annualized_amount) = compute_equivalent_amounts(amount, &frequency);
    let category_id: Option<i64> = row.get(8)?;
    let category = category_id.and_then(|cid| cat_map.get(&cid).cloned());

    Ok(RecurringItemOut {
        id: row.get(0)?,
        title: row.get(1)?,
        description: row.get(2)?,
        match_keywords: row.get(3)?,
        amount,
        is_variable_amount: row.get::<_, Option<bool>>(5)?.unwrap_or(false),
        rec_type: row.get(6)?,
        sub_type: row.get(7)?,
        category_id,
        payment_method: row.get(9)?,
        kind: row.get(10)?,
        frequency,
        day_of_month: row.get(12)?,
        day_of_week: row.get(13)?,
        month_of_year: row.get(14)?,
        start_date: row.get(15)?,
        end_date: row.get(16)?,
        total_installments: row.get(17)?,
        auto_create_transaction: row.get::<_, Option<bool>>(18)?.unwrap_or(false),
        is_active: row.get::<_, Option<bool>>(19)?.unwrap_or(true),
        notes: row.get(20)?,
        monthly_equivalent,
        annualized_amount,
        created_at: to_iso_timestamp(row.get(21)?),
        updated_at: to_iso_timestamp(row.get(22)?),
        category,
    })
}

pub fn get_recurring_by_id(conn: &Connection, id: i64) -> AppResult<Option<RecurringItemOut>> {
    let cat_map = load_category_map(conn)?;
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {} FROM recurring_items WHERE id = ?1",
        REC_COLS
    ))?;
    let mut rows = stmt.query_map(params![id], |r| map_recurring_item(r, &cat_map))?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn map_budget(row: &Row<'_>) -> rusqlite::Result<CategoryBudget> {
    Ok(CategoryBudget {
        id: row.get(0)?,
        category_id: row.get(1)?,
        monthly_limit: row.get(2)?,
        created_at: to_iso_timestamp(row.get(3)?),
        updated_at: to_iso_timestamp(row.get(4)?),
    })
}

pub const INVESTMENT_COLS: &str = "id, name, ticker, asset_class, institution, operation_type, date, quantity, unit_price, amount, current_value, indexer, maturity_date, is_emergency_fund, notes, created_at, updated_at";

pub fn map_investment(row: &Row<'_>) -> rusqlite::Result<Investment> {
    Ok(Investment {
        id: row.get(0)?,
        name: row.get(1)?,
        ticker: row.get(2)?,
        asset_class: row.get(3)?,
        institution: row.get(4)?,
        operation_type: row.get(5)?,
        date: row.get(6)?,
        quantity: row.get(7)?,
        unit_price: row.get(8)?,
        amount: row.get(9)?,
        current_value: row.get(10)?,
        indexer: row.get(11)?,
        maturity_date: row.get(12)?,
        is_emergency_fund: row.get::<_, Option<bool>>(13)?.unwrap_or(false),
        notes: row.get(14)?,
        created_at: to_iso_timestamp(row.get(15)?),
        updated_at: to_iso_timestamp(row.get(16)?),
    })
}

pub fn get_investment_by_id(conn: &Connection, id: i64) -> AppResult<Option<Investment>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {} FROM investments WHERE id = ?1",
        INVESTMENT_COLS
    ))?;
    let mut rows = stmt.query_map(params![id], map_investment)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

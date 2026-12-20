from dataclasses import dataclass, field, fields, is_dataclass
from datetime import datetime, date
import re
from typing import Optional, List, Dict, Any


DATE_RE = re.compile(r"^\d{4}-\d{2}-\d{2}$")


def _to_iso(val: Any) -> Any:
    if isinstance(val, (datetime, date)):
        return val.isoformat()
    return val


def _opt_int(val: Any) -> Optional[int]:
    if val is None or val == "":
        return None
    return int(val)


def _opt_float(val: Any) -> Optional[float]:
    if val is None or val == "":
        return None
    return float(val)


def _opt_str(val: Any) -> Optional[str]:
    if val is None:
        return None
    s = str(val)
    return s if s != "" else None


def serialize_orm(obj: Any) -> Any:
    """Recursively converts dataclasses, SQLAlchemy models, lists and dicts to JSON-safe primitives."""
    if obj is None:
        return None
    if isinstance(obj, (str, int, float, bool)):
        return obj
    if isinstance(obj, (datetime, date)):
        return obj.isoformat()
    if isinstance(obj, list):
        return [serialize_orm(item) for item in obj]
    if isinstance(obj, dict):
        return {k: serialize_orm(v) for k, v in obj.items()}
    if hasattr(obj, "to_dict") and callable(obj.to_dict):
        return obj.to_dict()
    if is_dataclass(obj):
        return {
            f.name: serialize_orm(getattr(obj, f.name))
            for f in fields(obj)
            if not f.name.startswith("_")
        }

    # SQLAlchemy ORM models
    cls_name = obj.__class__.__name__
    if cls_name == "Category":
        return {
            "id": obj.id,
            "name": obj.name,
            "type": obj.type,
            "color": obj.color,
            "icon": obj.icon,
            "is_essential": bool(obj.is_essential),
            "is_invoice": bool(getattr(obj, "is_invoice", False)),
            "created_at": _to_iso(obj.created_at),
        }
    if cls_name == "Transaction":
        return {
            "id": obj.id,
            "description": obj.description,
            "normalized_description": obj.normalized_description,
            "external_id": obj.external_id,
            "amount": float(obj.amount),
            "date": obj.date,
            "type": obj.type,
            "sub_type": obj.sub_type,
            "category_id": obj.category_id,
            "payment_method": obj.payment_method,
            "notes": obj.notes,
            "categorization_source": obj.categorization_source,
            "categorization_confidence": obj.categorization_confidence,
            "recurring_id": obj.recurring_id,
            "recurring_period": obj.recurring_period,
            "created_at": _to_iso(obj.created_at),
            "category": serialize_orm(obj.category) if getattr(obj, "category", None) else None,
        }
    if cls_name == "CategorizationRule":
        cat = getattr(obj, "category", None)
        return {
            "id": obj.id,
            "pattern": obj.pattern,
            "raw_example": obj.raw_example,
            "match_type": obj.match_type,
            "transaction_type": obj.transaction_type,
            "category_id": obj.category_id,
            "min_amount": obj.min_amount,
            "max_amount": obj.max_amount,
            "priority": obj.priority,
            "hits_count": obj.hits_count or 0,
            "usage_count": obj.hits_count or 0,
            "is_active": bool(obj.is_active),
            "created_at": _to_iso(obj.created_at),
            "category": serialize_orm(cat) if cat else None,
            "category_name": cat.name if cat else "Categoria",
            "category_color": cat.color if cat else "#8A867E",
            "category_icon": cat.icon if cat else "Tag",
        }
    if cls_name == "CategoryBudget":
        return {
            "id": obj.id,
            "category_id": obj.category_id,
            "monthly_limit": float(obj.monthly_limit),
            "created_at": _to_iso(obj.created_at),
            "updated_at": _to_iso(obj.updated_at),
        }
    if cls_name == "Investment":
        return {
            "id": obj.id,
            "name": obj.name,
            "ticker": obj.ticker,
            "asset_class": obj.asset_class,
            "institution": obj.institution,
            "operation_type": obj.operation_type,
            "date": obj.date,
            "quantity": float(obj.quantity) if obj.quantity is not None else None,
            "unit_price": float(obj.unit_price) if obj.unit_price is not None else None,
            "amount": float(obj.amount),
            "current_value": float(obj.current_value) if obj.current_value is not None else None,
            "indexer": obj.indexer,
            "maturity_date": obj.maturity_date,
            "is_emergency_fund": bool(getattr(obj, "is_emergency_fund", False)),
            "notes": obj.notes,
            "created_at": _to_iso(obj.created_at),
            "updated_at": _to_iso(obj.updated_at),
        }
    if cls_name == "RecurringItem":
        cat = getattr(obj, "category", None)
        return {
            "id": obj.id,
            "title": obj.title,
            "description": obj.description,
            "match_keywords": obj.match_keywords,
            "amount": float(obj.amount),
            "is_variable_amount": bool(obj.is_variable_amount),
            "type": obj.type,
            "sub_type": obj.sub_type,
            "category_id": obj.category_id,
            "payment_method": obj.payment_method,
            "kind": obj.kind,
            "frequency": obj.frequency,
            "day_of_month": obj.day_of_month,
            "day_of_week": obj.day_of_week,
            "month_of_year": obj.month_of_year,
            "start_date": obj.start_date,
            "end_date": obj.end_date,
            "total_installments": obj.total_installments,
            "auto_create_transaction": bool(obj.auto_create_transaction),
            "is_active": bool(obj.is_active),
            "notes": obj.notes,
            "created_at": _to_iso(obj.created_at),
            "updated_at": _to_iso(obj.updated_at),
            "category": serialize_orm(cat) if cat else None,
        }
    return obj


class SchemaMixin:
    def model_dump(self, exclude_unset: bool = False) -> Dict[str, Any]:
        fields_set = getattr(self, "_fields_set", None)
        out = {}
        for f in fields(self):
            if f.name.startswith("_"):
                continue
            if exclude_unset and fields_set is not None and f.name not in fields_set:
                continue
            out[f.name] = getattr(self, f.name)
        return out

    def to_dict(self) -> Dict[str, Any]:
        return {
            f.name: serialize_orm(getattr(self, f.name))
            for f in fields(self)
            if not f.name.startswith("_")
        }

    @classmethod
    def from_dict(cls, data: Optional[Dict[str, Any]]):
        if not isinstance(data, dict):
            raise ValueError("Corpo JSON inválido.")
        valid_names = {f.name for f in fields(cls) if not f.name.startswith("_")}
        kwargs = {k: v for k, v in data.items() if k in valid_names}
        inst = cls(**kwargs)
        inst._fields_set = set(kwargs.keys())
        return inst


# --- Categories ---
@dataclass
class CategoryCreate(SchemaMixin):
    name: str
    type: str
    color: str = "#6366F1"
    icon: str = "Tag"
    is_essential: bool = False
    is_invoice: bool = False

    def __post_init__(self):
        if not self.name or not str(self.name).strip():
            raise ValueError("Informe o nome da categoria.")
        self.name = str(self.name).strip()[:100]
        self.type = str(self.type).upper()
        if self.type not in ("INCOME", "EXPENSE"):
            raise ValueError("Tipo de categoria deve ser INCOME ou EXPENSE.")
        self.color = str(self.color or "#6366F1")
        self.icon = str(self.icon or "Tag")
        self.is_essential = bool(self.is_essential)
        self.is_invoice = bool(self.is_invoice) if self.type == "EXPENSE" else False


@dataclass
class CategoryUpdate(SchemaMixin):
    name: Optional[str] = None
    type: Optional[str] = None
    color: Optional[str] = None
    icon: Optional[str] = None
    is_essential: Optional[bool] = None
    is_invoice: Optional[bool] = None

    def __post_init__(self):
        if self.type is not None:
            self.type = str(self.type).upper()
            if self.type not in ("INCOME", "EXPENSE"):
                raise ValueError("Tipo de categoria deve ser INCOME ou EXPENSE.")
        if self.name is not None:
            self.name = str(self.name).strip()[:100]
            if not self.name:
                raise ValueError("O nome da categoria não pode ser vazio.")
        if self.is_invoice is not None:
            self.is_invoice = bool(self.is_invoice)


# --- Categorization Rules ---
@dataclass
class CategorizationRuleCreate(SchemaMixin):
    pattern: str
    category_id: int
    raw_example: Optional[str] = None
    match_type: str = "CONTAINS"
    transaction_type: str = "EXPENSE"
    min_amount: Optional[float] = None
    max_amount: Optional[float] = None
    priority: int = 100
    is_active: bool = True
    apply_to_existing: bool = False

    def __post_init__(self):
        if not self.pattern or not str(self.pattern).strip():
            raise ValueError("O padrão da regra não pode ser vazio.")
        self.pattern = str(self.pattern).strip()[:255]
        self.category_id = int(self.category_id)
        self.match_type = str(self.match_type or "CONTAINS").upper()
        if self.match_type not in ("CONTAINS", "EXACT", "STARTS_WITH", "REGEX"):
            raise ValueError("match_type inválido.")
        self.transaction_type = str(self.transaction_type or "EXPENSE").upper()
        if self.transaction_type not in ("INCOME", "EXPENSE"):
            raise ValueError("transaction_type deve ser INCOME ou EXPENSE.")
        self.min_amount = _opt_float(self.min_amount)
        self.max_amount = _opt_float(self.max_amount)
        self.priority = int(self.priority if self.priority is not None else 100)
        self.is_active = bool(self.is_active)
        self.apply_to_existing = bool(self.apply_to_existing)


@dataclass
class CategorizationRuleUpdate(SchemaMixin):
    pattern: Optional[str] = None
    raw_example: Optional[str] = None
    match_type: Optional[str] = None
    transaction_type: Optional[str] = None
    category_id: Optional[int] = None
    min_amount: Optional[float] = None
    max_amount: Optional[float] = None
    priority: Optional[int] = None
    is_active: Optional[bool] = None

    def __post_init__(self):
        if self.category_id is not None:
            self.category_id = int(self.category_id)
        if self.priority is not None:
            self.priority = int(self.priority)
        self.min_amount = _opt_float(self.min_amount)
        self.max_amount = _opt_float(self.max_amount)


@dataclass
class CategorizationSuggestionRequest(SchemaMixin):
    description: str = ""
    type: str = "EXPENSE"
    amount: Optional[float] = None

    def __post_init__(self):
        self.description = str(self.description or "")
        self.type = str(self.type or "EXPENSE").upper()
        self.amount = _opt_float(self.amount)


@dataclass
class SimilarTransactionsRequest(SchemaMixin):
    description: str = ""
    type: str = "EXPENSE"
    exclude_tx_id: Optional[int] = None
    only_uncategorized: bool = False
    threshold: float = 0.72

    def __post_init__(self):
        self.description = str(self.description or "")
        self.type = str(self.type or "EXPENSE").upper()
        self.exclude_tx_id = _opt_int(self.exclude_tx_id)
        self.only_uncategorized = bool(self.only_uncategorized)
        self.threshold = max(0.4, min(1.0, float(self.threshold or 0.72)))


@dataclass
class BulkCategorizeRequest(SchemaMixin):
    transaction_ids: List[int] = field(default_factory=list)
    category_id: int = 0
    save_rule: bool = False
    description_for_rule: Optional[str] = None
    rule_pattern: Optional[str] = None
    transaction_type: str = "EXPENSE"

    def __post_init__(self):
        self.transaction_ids = [int(x) for x in (self.transaction_ids or [])]
        self.category_id = int(self.category_id)
        self.save_rule = bool(self.save_rule)
        self.transaction_type = str(self.transaction_type or "EXPENSE").upper()


# --- Recurring Items & Occurrences ---
@dataclass
class RecurringItemCreate(SchemaMixin):
    title: str
    amount: float
    start_date: str
    description: Optional[str] = None
    match_keywords: Optional[str] = None
    is_variable_amount: bool = False
    type: str = "EXPENSE"
    sub_type: str = "REGULAR"
    category_id: Optional[int] = None
    payment_method: Optional[str] = "PIX"
    kind: str = "FIXED_PERSONAL"
    frequency: str = "MONTHLY"
    day_of_month: Optional[int] = 15
    day_of_week: Optional[int] = None
    month_of_year: Optional[int] = None
    end_date: Optional[str] = None
    total_installments: Optional[int] = None
    auto_create_transaction: bool = False
    is_active: bool = True
    notes: Optional[str] = None
    source_transaction_id: Optional[int] = None

    def __post_init__(self):
        if not self.title or not str(self.title).strip():
            raise ValueError("Informe o título da recorrência.")
        self.title = str(self.title).strip()[:255]
        self.amount = float(self.amount)
        if self.amount <= 0:
            raise ValueError("O valor da recorrência deve ser maior que zero.")
        if not DATE_RE.match(str(self.start_date or "")):
            raise ValueError("start_date deve estar no formato YYYY-MM-DD.")
        self.type = str(self.type or "EXPENSE").upper()
        self.sub_type = str(self.sub_type or "REGULAR").upper()
        self.kind = str(self.kind or "FIXED_PERSONAL").upper()
        self.frequency = str(self.frequency or "MONTHLY").upper()
        self.category_id = _opt_int(self.category_id)
        self.day_of_month = _opt_int(self.day_of_month)
        self.day_of_week = _opt_int(self.day_of_week)
        self.month_of_year = _opt_int(self.month_of_year)
        self.end_date = _opt_str(self.end_date)
        self.total_installments = _opt_int(self.total_installments)
        self.is_variable_amount = bool(self.is_variable_amount)
        self.auto_create_transaction = bool(self.auto_create_transaction)
        self.is_active = bool(self.is_active)
        self.source_transaction_id = _opt_int(self.source_transaction_id)


@dataclass
class RecurringItemUpdate(SchemaMixin):
    title: Optional[str] = None
    description: Optional[str] = None
    match_keywords: Optional[str] = None
    amount: Optional[float] = None
    is_variable_amount: Optional[bool] = None
    type: Optional[str] = None
    sub_type: Optional[str] = None
    category_id: Optional[int] = None
    payment_method: Optional[str] = None
    kind: Optional[str] = None
    frequency: Optional[str] = None
    day_of_month: Optional[int] = None
    day_of_week: Optional[int] = None
    month_of_year: Optional[int] = None
    start_date: Optional[str] = None
    end_date: Optional[str] = None
    total_installments: Optional[int] = None
    auto_create_transaction: Optional[bool] = None
    is_active: Optional[bool] = None
    notes: Optional[str] = None

    def __post_init__(self):
        if self.amount is not None:
            self.amount = float(self.amount)
            if self.amount <= 0:
                raise ValueError("O valor da recorrência deve ser maior que zero.")
        self.category_id = _opt_int(self.category_id)
        self.day_of_month = _opt_int(self.day_of_month)
        self.day_of_week = _opt_int(self.day_of_week)
        self.month_of_year = _opt_int(self.month_of_year)
        self.total_installments = _opt_int(self.total_installments)


@dataclass
class RecurringItemOut(SchemaMixin):
    id: int
    title: str
    description: Optional[str] = None
    match_keywords: Optional[str] = None
    amount: float = 0.0
    is_variable_amount: bool = False
    type: str = "EXPENSE"
    sub_type: str = "REGULAR"
    category_id: Optional[int] = None
    payment_method: Optional[str] = "PIX"
    kind: str = "FIXED_PERSONAL"
    frequency: str = "MONTHLY"
    day_of_month: Optional[int] = 15
    day_of_week: Optional[int] = None
    month_of_year: Optional[int] = None
    start_date: str = ""
    end_date: Optional[str] = None
    total_installments: Optional[int] = None
    auto_create_transaction: bool = False
    is_active: bool = True
    notes: Optional[str] = None
    monthly_equivalent: float = 0.0
    annualized_amount: float = 0.0
    created_at: Optional[Any] = None
    updated_at: Optional[Any] = None
    category: Optional[Any] = None

    @classmethod
    def model_validate(cls, item: Any):
        d = serialize_orm(item)
        return cls(**d)


@dataclass
class RecurringOccurrenceOut(SchemaMixin):
    recurring_id: int
    title: str
    description: str
    type: str
    sub_type: str = "REGULAR"
    kind: str = "FIXED_PERSONAL"
    frequency: str = "MONTHLY"
    expected_amount: float = 0.0
    actual_amount: Optional[float] = None
    is_variable_amount: bool = False
    payment_method: str = "PIX"
    due_date: str = ""
    period: str = ""
    days_until_due: int = 0
    status: str = "UPCOMING"
    transaction_id: Optional[int] = None
    paid_date: Optional[str] = None
    skip_reason: Optional[str] = None
    installment_label: Optional[str] = None
    category_id: Optional[int] = None
    category_name: str = "Sem Categoria"
    category_color: str = "#94A3B8"
    category_icon: str = "Repeat"
    is_essential: bool = False
    monthly_equivalent: float = 0.0
    annualized_amount: float = 0.0
    auto_create_transaction: bool = False


@dataclass
class RecurrenceConfirmRequest(SchemaMixin):
    period: str
    date: Optional[str] = None
    actual_amount: Optional[float] = None
    payment_method: Optional[str] = None
    notes: Optional[str] = None

    def __post_init__(self):
        self.period = str(self.period)
        self.date = _opt_str(self.date)
        self.actual_amount = _opt_float(self.actual_amount)
        self.payment_method = _opt_str(self.payment_method)


@dataclass
class RecurrenceSkipRequest(SchemaMixin):
    period: str
    reason: Optional[str] = "Pulado pelo usuário"


# --- Transactions ---
@dataclass
class TransactionCreate(SchemaMixin):
    description: str
    amount: float
    date: str
    type: str
    sub_type: str = "REGULAR"
    category_id: Optional[int] = None
    payment_method: Optional[str] = "PIX"
    notes: Optional[str] = None
    recurring_id: Optional[int] = None
    recurring_period: Optional[str] = None
    external_id: Optional[str] = None
    categorization_source: Optional[str] = "MANUAL"
    categorization_confidence: Optional[float] = None
    learn_rule: bool = False
    deduct_from_invoice_id: Optional[int] = None

    def __post_init__(self):
        if not self.description or not str(self.description).strip():
            raise ValueError("Informe a descrição da transação.")
        self.description = str(self.description).strip()[:255]
        self.amount = float(self.amount)
        if self.amount <= 0:
            raise ValueError("O valor da transação deve ser maior que zero.")
        if not DATE_RE.match(str(self.date or "")):
            raise ValueError("A data deve estar no formato YYYY-MM-DD.")
        self.type = str(self.type).upper()
        if self.type not in ("INCOME", "EXPENSE"):
            raise ValueError("Tipo deve ser INCOME ou EXPENSE.")
        self.sub_type = str(self.sub_type or "REGULAR").upper()
        self.category_id = _opt_int(self.category_id)
        self.recurring_id = _opt_int(self.recurring_id)
        self.categorization_confidence = _opt_float(self.categorization_confidence)
        self.learn_rule = bool(self.learn_rule)
        self.deduct_from_invoice_id = _opt_int(self.deduct_from_invoice_id)


@dataclass
class TransactionUpdate(SchemaMixin):
    description: Optional[str] = None
    amount: Optional[float] = None
    date: Optional[str] = None
    type: Optional[str] = None
    sub_type: Optional[str] = None
    category_id: Optional[int] = None
    payment_method: Optional[str] = None
    notes: Optional[str] = None
    recurring_id: Optional[int] = None
    recurring_period: Optional[str] = None
    learn_rule: bool = False

    def __post_init__(self):
        if self.amount is not None:
            self.amount = float(self.amount)
            if self.amount <= 0:
                raise ValueError("O valor da transação deve ser maior que zero.")
        if self.date is not None and not DATE_RE.match(str(self.date)):
            raise ValueError("A data deve estar no formato YYYY-MM-DD.")
        self.category_id = _opt_int(self.category_id)
        self.recurring_id = _opt_int(self.recurring_id)
        self.learn_rule = bool(self.learn_rule)


# --- Dashboard Schemas ---
@dataclass
class IncomeBreakdown(SchemaMixin):
    salary: float = 0.0
    advance: float = 0.0
    extra: float = 0.0
    regular: float = 0.0


@dataclass
class CategoryExpenseSummary(SchemaMixin):
    category_id: Optional[int] = None
    category_name: str = ""
    color: str = "#6366F1"
    icon: str = "Tag"
    total_amount: float = 0.0
    percentage: float = 0.0
    is_essential: bool = False


@dataclass
class MonthlySummaryItem(SchemaMixin):
    month: str
    income: float
    expense: float
    net: float
    salary: float
    advance: float
    extra: float


@dataclass
class Rule503020Breakdown(SchemaMixin):
    essential_amount: float = 0.0
    essential_pct: float = 0.0
    lifestyle_amount: float = 0.0
    lifestyle_pct: float = 0.0
    savings_amount: float = 0.0
    savings_pct: float = 0.0


@dataclass
class DashboardOverview(SchemaMixin):
    current_month: str
    total_balance: float
    month_income: float
    month_expense: float
    month_net: float
    savings_rate: float
    income_breakdown: IncomeBreakdown
    essential_expense_total: float
    lifestyle_expense_total: float
    categories_breakdown: List[CategoryExpenseSummary]
    monthly_trend: List[MonthlySummaryItem]
    recent_transactions: List[Any]
    previous_month_income: float = 0.0
    previous_month_expense: float = 0.0
    income_delta_pct: Optional[float] = None
    expense_delta_pct: Optional[float] = None
    pending_recurring_expenses: float = 0.0
    pending_recurring_income: float = 0.0
    committed_recurring_total: float = 0.0
    safe_to_spend: float = 0.0
    projected_month_net: float = 0.0
    fixed_commitment_rate: float = 0.0
    uncategorized_count: int = 0
    rule_50_30_20: Rule503020Breakdown = field(default_factory=Rule503020Breakdown)
    upcoming_recurrences: List[RecurringOccurrenceOut] = field(default_factory=list)


# --- Inflation Projection Schemas ---
@dataclass
class InflationProjectionRequest(SchemaMixin):
    annual_rate: float = 4.5
    months_ahead: int = 12
    lookback_months: int = 3
    include_discretionary: bool = True
    baseline_mode: Optional[str] = "average_months"
    selected_month: Optional[str] = None
    custom_baseline: Optional[float] = None
    exclude_current_month: bool = False

    def __post_init__(self):
        self.annual_rate = max(0.0, min(100.0, float(self.annual_rate)))
        self.months_ahead = max(1, min(60, int(self.months_ahead or 12)))
        self.lookback_months = max(0, min(60, int(self.lookback_months if self.lookback_months is not None else 3)))
        self.include_discretionary = bool(self.include_discretionary)
        self.exclude_current_month = bool(self.exclude_current_month)
        self.custom_baseline = _opt_float(self.custom_baseline)


@dataclass
class ProjectionMonth(SchemaMixin):
    month_index: int
    month_label: str
    projected_essential_cost: float
    projected_total_cost: float
    inflation_impact: float


@dataclass
class CategoryProjection(SchemaMixin):
    category_name: str
    color: str
    is_essential: bool
    baseline_average: float
    projected_final_cost: float
    increase_amount: float
    increase_percentage: float
    total_period_amount: Optional[float] = None
    monthly_sums: Optional[Dict[str, float]] = None


@dataclass
class InflationProjectionResponse(SchemaMixin):
    annual_rate: float
    monthly_effective_rate: float
    lookback_months: int
    months_ahead: int
    baseline_mode: str
    baseline_essential_avg: float
    baseline_total_avg: float
    baseline_cost_used: float
    months_analyzed: List[str]
    projected_months: List[ProjectionMonth]
    categories_projections: List[CategoryProjection]
    total_extra_cost_period: float
    months_count: int = 1
    monthly_totals: Optional[Dict[str, float]] = None


# --- Budgeting Schemas ---
@dataclass
class CategoryBudgetCreate(SchemaMixin):
    category_id: int
    monthly_limit: float

    def __post_init__(self):
        self.category_id = int(self.category_id)
        self.monthly_limit = float(self.monthly_limit)
        if self.monthly_limit <= 0:
            raise ValueError("O limite mensal deve ser maior que zero.")


@dataclass
class BudgetCategoryProgress(SchemaMixin):
    category_id: int
    category_name: str
    category_type: str
    color: str
    icon: str
    is_essential: bool
    monthly_limit: float
    current_spent: float
    committed_recurring: float
    projected_spent: float
    remaining_amount: float
    percentage_used: float
    status: str
    is_budget_set: bool


@dataclass
class BudgetOverview(SchemaMixin):
    month: str
    total_budgeted: float
    total_spent_budgeted: float
    total_committed_recurring: float
    total_remaining_budgeted: float
    overall_percentage: float
    categories_with_budget: int
    categories_exceeded: int
    categories_warning: int
    items: List[BudgetCategoryProgress]


# --- Emergency Fund Schemas ---
@dataclass
class EmergencyFundTarget(SchemaMixin):
    months: int
    profile_label: str
    target_amount: float
    coverage_gap: float
    is_reached: bool
    projected_12m: float
    projected_24m: float


@dataclass
class EmergencyFundOverview(SchemaMixin):
    lookback_months: int
    monthly_essential_avg: float
    monthly_total_avg: float
    current_liquid_assets: float
    months_covered_essential: float
    months_covered_total: float
    annual_inflation_rate: float
    targets: List[EmergencyFundTarget]
    recurring_essential_monthly: float = 0.0
    cash_balance: float = 0.0
    emergency_investments_total: float = 0.0
    emergency_investments_count: int = 0
    reserve_source: str = "cash"  # 'investments' | 'cash' | 'custom'

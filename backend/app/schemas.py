from pydantic import BaseModel, Field, ConfigDict
from typing import Optional, List, Dict, Any
from datetime import datetime


# --- Categories ---
class CategoryBase(BaseModel):
    name: str = Field(..., min_length=1, max_length=100)
    type: str = Field(..., pattern="^(INCOME|EXPENSE)$")
    color: str = Field(default="#6366F1")
    icon: str = Field(default="Tag")
    is_essential: bool = Field(default=False)


class CategoryCreate(CategoryBase):
    pass


class CategoryUpdate(BaseModel):
    name: Optional[str] = Field(None, min_length=1, max_length=100)
    type: Optional[str] = Field(None, pattern="^(INCOME|EXPENSE)$")
    color: Optional[str] = None
    icon: Optional[str] = None
    is_essential: Optional[bool] = None


class CategoryOut(CategoryBase):
    model_config = ConfigDict(from_attributes=True)

    id: int
    created_at: Optional[datetime] = None


# --- Categorization Rules ---
class CategorizationRuleBase(BaseModel):
    pattern: str = Field(..., min_length=1, max_length=255)
    raw_example: Optional[str] = Field(None, max_length=255)
    match_type: str = Field(default="CONTAINS", pattern="^(CONTAINS|EXACT|STARTS_WITH|REGEX)$")
    transaction_type: str = Field(default="EXPENSE", pattern="^(INCOME|EXPENSE)$")
    category_id: int
    min_amount: Optional[float] = None
    max_amount: Optional[float] = None
    priority: int = Field(default=100)
    is_active: bool = Field(default=True)


class CategorizationRuleCreate(CategorizationRuleBase):
    apply_to_existing: bool = Field(default=False)


class CategorizationRuleUpdate(BaseModel):
    pattern: Optional[str] = Field(None, min_length=1, max_length=255)
    raw_example: Optional[str] = None
    match_type: Optional[str] = Field(None, pattern="^(CONTAINS|EXACT|STARTS_WITH|REGEX)$")
    transaction_type: Optional[str] = Field(None, pattern="^(INCOME|EXPENSE)$")
    category_id: Optional[int] = None
    min_amount: Optional[float] = None
    max_amount: Optional[float] = None
    priority: Optional[int] = None
    is_active: Optional[bool] = None


class CategorizationRuleOut(CategorizationRuleBase):
    model_config = ConfigDict(from_attributes=True)

    id: int
    hits_count: int = 0
    created_at: Optional[datetime] = None
    category: Optional[CategoryOut] = None


class CategorizationSuggestionRequest(BaseModel):
    description: str
    type: str = "EXPENSE"
    amount: Optional[float] = None


class CategorizationSuggestionOut(BaseModel):
    category_id: Optional[int] = None
    category_name: str = "Sem categoria"
    category_color: str = "#94A3B8"
    category_icon: str = "Tag"
    source: str = "NONE"
    confidence: float = 0.0
    reason: str = ""
    matched_example: Optional[str] = None
    rule_id: Optional[int] = None
    normalized_description: str = ""


class SimilarTransactionsRequest(BaseModel):
    description: str
    type: str = "EXPENSE"
    exclude_tx_id: Optional[int] = None
    only_uncategorized: bool = False
    threshold: float = Field(default=0.72, ge=0.4, le=1.0)


class BulkCategorizeRequest(BaseModel):
    transaction_ids: List[int]
    category_id: int
    save_rule: bool = False
    description_for_rule: Optional[str] = None
    rule_pattern: Optional[str] = None
    transaction_type: str = "EXPENSE"


# --- Recurring Items & Occurrences ---
class RecurringItemBase(BaseModel):
    title: str = Field(..., min_length=1, max_length=255)
    description: Optional[str] = Field(None, max_length=255)
    match_keywords: Optional[str] = Field(None, max_length=255)
    amount: float = Field(..., gt=0)
    is_variable_amount: bool = False
    type: str = Field(default="EXPENSE", pattern="^(INCOME|EXPENSE)$")
    sub_type: str = Field(default="REGULAR", pattern="^(REGULAR|SALARY|ADVANCE|EXTRA)$")
    category_id: Optional[int] = None
    payment_method: Optional[str] = "PIX"
    kind: str = Field(
        default="FIXED_PERSONAL",
        pattern="^(FIXED_BILL|SUBSCRIPTION|FIXED_PERSONAL|INSTALLMENT|RECURRING_INCOME)$"
    )
    frequency: str = Field(default="MONTHLY", pattern="^(MONTHLY|BIWEEKLY|WEEKLY|YEARLY)$")
    day_of_month: Optional[int] = Field(default=15, ge=1, le=31)
    day_of_week: Optional[int] = Field(default=None, ge=0, le=6)
    month_of_year: Optional[int] = Field(default=None, ge=1, le=12)
    start_date: str = Field(..., pattern=r"^\d{4}-\d{2}-\d{2}$")
    end_date: Optional[str] = Field(default=None)
    total_installments: Optional[int] = Field(default=None, ge=1, le=360)
    auto_create_transaction: bool = False
    is_active: bool = True
    notes: Optional[str] = None


class RecurringItemCreate(RecurringItemBase):
    pass


class RecurringItemUpdate(BaseModel):
    title: Optional[str] = Field(None, min_length=1, max_length=255)
    description: Optional[str] = None
    match_keywords: Optional[str] = None
    amount: Optional[float] = Field(None, gt=0)
    is_variable_amount: Optional[bool] = None
    type: Optional[str] = Field(None, pattern="^(INCOME|EXPENSE)$")
    sub_type: Optional[str] = Field(None, pattern="^(REGULAR|SALARY|ADVANCE|EXTRA)$")
    category_id: Optional[int] = None
    payment_method: Optional[str] = None
    kind: Optional[str] = Field(
        None,
        pattern="^(FIXED_BILL|SUBSCRIPTION|FIXED_PERSONAL|INSTALLMENT|RECURRING_INCOME)$"
    )
    frequency: Optional[str] = Field(None, pattern="^(MONTHLY|BIWEEKLY|WEEKLY|YEARLY)$")
    day_of_month: Optional[int] = Field(None, ge=1, le=31)
    day_of_week: Optional[int] = Field(None, ge=0, le=6)
    month_of_year: Optional[int] = Field(None, ge=1, le=12)
    start_date: Optional[str] = None
    end_date: Optional[str] = None
    total_installments: Optional[int] = None
    auto_create_transaction: Optional[bool] = None
    is_active: Optional[bool] = None
    notes: Optional[str] = None


class RecurringItemOut(RecurringItemBase):
    model_config = ConfigDict(from_attributes=True)

    id: int
    monthly_equivalent: float = 0.0
    annualized_amount: float = 0.0
    created_at: Optional[datetime] = None
    updated_at: Optional[datetime] = None
    category: Optional[CategoryOut] = None


class RecurringOccurrenceOut(BaseModel):
    recurring_id: int
    title: str
    description: str
    type: str
    sub_type: str = "REGULAR"
    kind: str = "FIXED_PERSONAL"
    frequency: str = "MONTHLY"
    expected_amount: float
    actual_amount: Optional[float] = None
    is_variable_amount: bool = False
    payment_method: str = "PIX"
    due_date: str
    period: str
    days_until_due: int = 0
    status: str  # 'PAID', 'SKIPPED', 'OVERDUE', 'DUE_SOON', 'UPCOMING'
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


class RecurrenceConfirmRequest(BaseModel):
    period: str
    date: Optional[str] = None
    actual_amount: Optional[float] = None
    payment_method: Optional[str] = None
    notes: Optional[str] = None


class RecurrenceSkipRequest(BaseModel):
    period: str
    reason: Optional[str] = "Pulado pelo usuário"


class RecurrencesMonthOverview(BaseModel):
    month: str
    total_fixed_expenses: float
    paid_expenses: float
    pending_expenses: float
    total_fixed_income: float
    paid_income: float
    pending_income: float
    income_commitment_pct: float
    annualized_expenses_total: float
    overdue_count: int
    due_soon_count: int
    occurrences: List[RecurringOccurrenceOut]


# --- Transactions ---
class TransactionBase(BaseModel):
    description: str = Field(..., min_length=1, max_length=255)
    amount: float = Field(..., gt=0)
    date: str = Field(..., pattern=r"^\d{4}-\d{2}-\d{2}$")  # YYYY-MM-DD
    type: str = Field(..., pattern="^(INCOME|EXPENSE)$")
    sub_type: str = Field(default="REGULAR", pattern="^(REGULAR|SALARY|ADVANCE|EXTRA)$")
    category_id: Optional[int] = None
    payment_method: Optional[str] = "PIX"
    notes: Optional[str] = None
    recurring_id: Optional[int] = None
    recurring_period: Optional[str] = None
    external_id: Optional[str] = None
    categorization_source: Optional[str] = "MANUAL"
    categorization_confidence: Optional[float] = None


class TransactionCreate(TransactionBase):
    learn_rule: bool = False


class TransactionUpdate(BaseModel):
    description: Optional[str] = Field(None, min_length=1, max_length=255)
    amount: Optional[float] = Field(None, gt=0)
    date: Optional[str] = Field(None, pattern=r"^\d{4}-\d{2}-\d{2}$")
    type: Optional[str] = Field(None, pattern="^(INCOME|EXPENSE)$")
    sub_type: Optional[str] = Field(None, pattern="^(REGULAR|SALARY|ADVANCE|EXTRA)$")
    category_id: Optional[int] = None
    payment_method: Optional[str] = None
    notes: Optional[str] = None
    recurring_id: Optional[int] = None
    recurring_period: Optional[str] = None
    learn_rule: bool = False


class TransactionOut(TransactionBase):
    model_config = ConfigDict(from_attributes=True)

    id: int
    normalized_description: Optional[str] = None
    created_at: Optional[datetime] = None
    category: Optional[CategoryOut] = None


# --- Dashboard Schemas ---
class IncomeBreakdown(BaseModel):
    salary: float = 0.0
    advance: float = 0.0
    extra: float = 0.0
    regular: float = 0.0


class CategoryExpenseSummary(BaseModel):
    category_id: Optional[int] = None
    category_name: str
    color: str
    icon: str = "Tag"
    total_amount: float
    percentage: float
    is_essential: bool


class MonthlySummaryItem(BaseModel):
    month: str  # YYYY-MM
    income: float
    expense: float
    net: float
    salary: float
    advance: float
    extra: float


class Rule503020Breakdown(BaseModel):
    essential_amount: float = 0.0
    essential_pct: float = 0.0
    lifestyle_amount: float = 0.0
    lifestyle_pct: float = 0.0
    savings_amount: float = 0.0
    savings_pct: float = 0.0


class DashboardOverview(BaseModel):
    current_month: str
    total_balance: float
    month_income: float
    month_expense: float
    month_net: float
    savings_rate: float
    # Deltas vs Previous Month
    previous_month_income: float = 0.0
    previous_month_expense: float = 0.0
    income_delta_pct: Optional[float] = None
    expense_delta_pct: Optional[float] = None
    # Personal Finance & Recurring Forecast Metrics
    pending_recurring_expenses: float = 0.0
    pending_recurring_income: float = 0.0
    committed_recurring_total: float = 0.0
    safe_to_spend: float = 0.0
    projected_month_net: float = 0.0
    fixed_commitment_rate: float = 0.0
    uncategorized_count: int = 0
    rule_50_30_20: Rule503020Breakdown = Field(default_factory=Rule503020Breakdown)
    upcoming_recurrences: List[RecurringOccurrenceOut] = Field(default_factory=list)
    # Existing Breakdowns
    income_breakdown: IncomeBreakdown
    essential_expense_total: float
    lifestyle_expense_total: float
    categories_breakdown: List[CategoryExpenseSummary]
    monthly_trend: List[MonthlySummaryItem]
    recent_transactions: List[TransactionOut]


# --- Inflation Projection Schemas ---
class InflationProjectionRequest(BaseModel):
    annual_rate: float = Field(..., ge=0, le=100, description="Annual inflation rate in percentage, e.g. 4.5")
    months_ahead: int = Field(default=12, ge=1, le=60)
    lookback_months: int = Field(default=3, ge=0, le=60)
    include_discretionary: bool = Field(default=True)
    baseline_mode: Optional[str] = Field(default="average_months")
    selected_month: Optional[str] = None
    custom_baseline: Optional[float] = None
    exclude_current_month: bool = Field(default=False)


class ProjectionMonth(BaseModel):
    month_index: int
    month_label: str
    projected_essential_cost: float
    projected_total_cost: float
    inflation_impact: float


class CategoryProjection(BaseModel):
    category_name: str
    color: str
    is_essential: bool
    baseline_average: float
    projected_final_cost: float
    increase_amount: float
    increase_percentage: float
    total_period_amount: Optional[float] = None
    monthly_sums: Optional[Dict[str, float]] = None


class InflationProjectionResponse(BaseModel):
    annual_rate: float
    monthly_effective_rate: float
    lookback_months: int
    months_ahead: int
    baseline_mode: str
    baseline_essential_avg: float
    baseline_total_avg: float
    baseline_cost_used: float
    months_analyzed: List[str]
    months_count: int = 1
    monthly_totals: Optional[Dict[str, float]] = None
    projected_months: List[ProjectionMonth]
    categories_projections: List[CategoryProjection]
    total_extra_cost_period: float


# --- Budgeting Schemas ---
class CategoryBudgetBase(BaseModel):
    category_id: int
    monthly_limit: float = Field(..., gt=0, description="Monthly spending limit in BRL")


class CategoryBudgetCreate(CategoryBudgetBase):
    pass


class CategoryBudgetOut(CategoryBudgetBase):
    model_config = ConfigDict(from_attributes=True)

    id: int
    created_at: Optional[datetime] = None
    updated_at: Optional[datetime] = None


class BudgetCategoryProgress(BaseModel):
    category_id: int
    category_name: str
    category_type: str
    color: str
    icon: str
    is_essential: bool
    monthly_limit: float
    current_spent: float
    committed_recurring: float = 0.0
    projected_spent: float = 0.0
    remaining_amount: float
    percentage_used: float
    status: str  # 'ok' (< 80%), 'warning' (80-99.9%), 'exceeded' (>= 100%)
    is_budget_set: bool


class BudgetOverview(BaseModel):
    month: str
    total_budgeted: float
    total_spent_budgeted: float
    total_committed_recurring: float = 0.0
    total_remaining_budgeted: float
    overall_percentage: float
    categories_with_budget: int
    categories_exceeded: int
    categories_warning: int
    items: List[BudgetCategoryProgress]


# --- Emergency Fund Schemas ---
class EmergencyFundTarget(BaseModel):
    months: int
    profile_label: str
    target_amount: float
    coverage_gap: float
    is_reached: bool
    projected_12m: float
    projected_24m: float


class EmergencyFundOverview(BaseModel):
    lookback_months: int
    monthly_essential_avg: float
    monthly_total_avg: float
    recurring_essential_monthly: float = 0.0
    current_liquid_assets: float
    months_covered_essential: float
    months_covered_total: float
    annual_inflation_rate: float
    targets: List[EmergencyFundTarget]

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::serde_helpers::*;

// ==========================================
// DOMAIN MODELS & OUTPUT DTOs
// ==========================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category {
    pub id: i64,
    pub name: String,
    #[serde(rename = "type")]
    pub cat_type: String,
    pub color: String,
    pub icon: String,
    pub is_essential: bool,
    pub is_invoice: bool,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryBudget {
    pub id: i64,
    pub category_id: i64,
    pub monthly_limit: f64,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transaction {
    pub id: i64,
    pub description: String,
    pub normalized_description: Option<String>,
    pub external_id: Option<String>,
    pub amount: f64,
    pub date: String,
    #[serde(rename = "type")]
    pub tx_type: String,
    pub sub_type: String,
    pub category_id: Option<i64>,
    pub payment_method: Option<String>,
    pub notes: Option<String>,
    pub categorization_source: Option<String>,
    pub categorization_confidence: Option<f64>,
    pub recurring_id: Option<i64>,
    pub recurring_period: Option<String>,
    pub created_at: Option<String>,
    pub category: Option<Category>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategorizationRule {
    pub id: i64,
    pub pattern: String,
    pub raw_example: Option<String>,
    pub match_type: String,
    pub transaction_type: String,
    pub category_id: i64,
    pub min_amount: Option<f64>,
    pub max_amount: Option<f64>,
    pub priority: i64,
    pub hits_count: i64,
    pub usage_count: i64,
    pub is_active: bool,
    pub created_at: Option<String>,
    pub category: Option<Category>,
    pub category_name: String,
    pub category_color: String,
    pub category_icon: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecurringItemOut {
    pub id: i64,
    pub title: String,
    pub description: Option<String>,
    pub match_keywords: Option<String>,
    pub amount: f64,
    pub is_variable_amount: bool,
    #[serde(rename = "type")]
    pub rec_type: String,
    pub sub_type: String,
    pub category_id: Option<i64>,
    pub payment_method: Option<String>,
    pub kind: String,
    pub frequency: String,
    pub day_of_month: Option<i64>,
    pub day_of_week: Option<i64>,
    pub month_of_year: Option<i64>,
    pub start_date: String,
    pub end_date: Option<String>,
    pub total_installments: Option<i64>,
    pub auto_create_transaction: bool,
    pub is_active: bool,
    pub notes: Option<String>,
    pub monthly_equivalent: f64,
    pub annualized_amount: f64,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub category: Option<Category>,
}

#[derive(Debug, Clone)]
pub struct RecurringSkip {
    pub id: i64,
    pub recurring_id: i64,
    pub period: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecurringOccurrenceOut {
    pub recurring_id: i64,
    pub title: String,
    pub description: String,
    #[serde(rename = "type")]
    pub rec_type: String,
    pub sub_type: String,
    pub kind: String,
    pub frequency: String,
    pub expected_amount: f64,
    pub actual_amount: Option<f64>,
    pub is_variable_amount: bool,
    pub payment_method: String,
    pub due_date: String,
    pub period: String,
    pub days_until_due: i64,
    pub status: String,
    pub transaction_id: Option<i64>,
    pub paid_date: Option<String>,
    pub skip_reason: Option<String>,
    pub installment_label: Option<String>,
    pub category_id: Option<i64>,
    pub category_name: String,
    pub category_color: String,
    pub category_icon: String,
    pub is_essential: bool,
    pub monthly_equivalent: f64,
    pub annualized_amount: f64,
    pub auto_create_transaction: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecurrencesMonthSummary {
    pub month: String,
    pub total_fixed_expenses: f64,
    pub paid_expenses: f64,
    pub pending_expenses: f64,
    pub total_fixed_income: f64,
    pub paid_income: f64,
    pub pending_income: f64,
    pub income_commitment_pct: f64,
    pub annualized_expenses_total: f64,
    pub overdue_count: usize,
    pub due_soon_count: usize,
    pub occurrences: Vec<RecurringOccurrenceOut>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecurringCandidate {
    pub suggested_title: String,
    pub normalized_description: String,
    #[serde(rename = "type")]
    pub tx_type: String,
    pub average_amount: f64,
    pub is_variable_amount: bool,
    pub typical_day_of_month: i64,
    pub occurrences_found: usize,
    pub months_count: usize,
    pub category_id: Option<i64>,
    pub category_name: String,
    pub category_color: String,
    pub payment_method: String,
}

// ==========================================
// DASHBOARD DTOs
// ==========================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IncomeBreakdown {
    pub salary: f64,
    pub advance: f64,
    pub extra: f64,
    pub regular: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryExpenseSummary {
    pub category_id: Option<i64>,
    pub category_name: String,
    pub color: String,
    pub icon: String,
    pub total_amount: f64,
    pub percentage: f64,
    pub is_essential: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonthlySummaryItem {
    pub month: String,
    pub income: f64,
    pub expense: f64,
    pub net: f64,
    pub salary: f64,
    pub advance: f64,
    pub extra: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule503020Breakdown {
    pub essential_amount: f64,
    pub essential_pct: f64,
    pub lifestyle_amount: f64,
    pub lifestyle_pct: f64,
    pub savings_amount: f64,
    pub savings_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardOverview {
    pub current_month: String,
    pub total_balance: f64,
    pub month_income: f64,
    pub month_expense: f64,
    pub month_net: f64,
    pub savings_rate: f64,
    pub income_breakdown: IncomeBreakdown,
    pub essential_expense_total: f64,
    pub lifestyle_expense_total: f64,
    pub categories_breakdown: Vec<CategoryExpenseSummary>,
    pub monthly_trend: Vec<MonthlySummaryItem>,
    pub recent_transactions: Vec<Transaction>,
    pub previous_month_income: f64,
    pub previous_month_expense: f64,
    pub income_delta_pct: Option<f64>,
    pub expense_delta_pct: Option<f64>,
    pub pending_recurring_expenses: f64,
    pub pending_recurring_income: f64,
    pub committed_recurring_total: f64,
    pub safe_to_spend: f64,
    pub projected_month_net: f64,
    pub fixed_commitment_rate: f64,
    pub uncategorized_count: i64,
    pub rule_50_30_20: Rule503020Breakdown,
    pub upcoming_recurrences: Vec<RecurringOccurrenceOut>,
}

// ==========================================
// INFLATION & EMERGENCY FUND DTOs
// ==========================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectionMonth {
    pub month_index: usize,
    pub month_label: String,
    pub projected_essential_cost: f64,
    pub projected_total_cost: f64,
    pub inflation_impact: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryProjection {
    pub category_name: String,
    pub color: String,
    pub is_essential: bool,
    pub baseline_average: f64,
    pub projected_final_cost: f64,
    pub increase_amount: f64,
    pub increase_percentage: f64,
    pub total_period_amount: Option<f64>,
    pub monthly_sums: Option<BTreeMap<String, f64>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InflationProjectionResponse {
    pub annual_rate: f64,
    pub monthly_effective_rate: f64,
    pub lookback_months: i64,
    pub months_ahead: usize,
    pub baseline_mode: String,
    pub baseline_essential_avg: f64,
    pub baseline_total_avg: f64,
    pub baseline_cost_used: f64,
    pub months_analyzed: Vec<String>,
    pub projected_months: Vec<ProjectionMonth>,
    pub categories_projections: Vec<CategoryProjection>,
    pub total_extra_cost_period: f64,
    pub months_count: usize,
    pub monthly_totals: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmergencyFundTarget {
    pub months: i64,
    pub profile_label: String,
    pub target_amount: f64,
    pub coverage_gap: f64,
    pub is_reached: bool,
    pub projected_12m: f64,
    pub projected_24m: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmergencyFundOverview {
    pub lookback_months: usize,
    pub monthly_essential_avg: f64,
    pub monthly_total_avg: f64,
    pub current_liquid_assets: f64,
    pub months_covered_essential: f64,
    pub months_covered_total: f64,
    pub annual_inflation_rate: f64,
    pub targets: Vec<EmergencyFundTarget>,
    pub recurring_essential_monthly: f64,
    pub cash_balance: f64,
    pub emergency_investments_total: f64,
    pub emergency_investments_count: usize,
    pub reserve_source: String,
}

// ==========================================
// BUDGETING DTOs
// ==========================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetCategoryProgress {
    pub category_id: i64,
    pub category_name: String,
    pub category_type: String,
    pub color: String,
    pub icon: String,
    pub is_essential: bool,
    pub monthly_limit: f64,
    pub current_spent: f64,
    pub committed_recurring: f64,
    pub projected_spent: f64,
    pub remaining_amount: f64,
    pub percentage_used: f64,
    pub status: String,
    pub is_budget_set: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetOverview {
    pub month: String,
    pub total_budgeted: f64,
    pub total_spent_budgeted: f64,
    pub total_committed_recurring: f64,
    pub total_remaining_budgeted: f64,
    pub overall_percentage: f64,
    pub categories_with_budget: usize,
    pub categories_exceeded: usize,
    pub categories_warning: usize,
    pub items: Vec<BudgetCategoryProgress>,
}

// ==========================================
// CATEGORIZATION & STATEMENT IMPORT DTOs
// ==========================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategorizationPrediction {
    pub category_id: Option<i64>,
    pub category_name: String,
    pub category_color: String,
    pub category_icon: String,
    pub source: String,
    pub confidence: f64,
    pub reason: String,
    pub matched_example: Option<String>,
    pub rule_id: Option<i64>,
    pub normalized_description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimilarTransactionItem {
    pub id: i64,
    pub description: String,
    pub date: String,
    pub amount: f64,
    #[serde(rename = "type")]
    pub tx_type: String,
    pub category_id: Option<i64>,
    pub category_name: String,
    pub similarity: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceMetadata {
    pub period_label: Option<String>,
    pub total_amount: Option<f64>,
    pub due_date: Option<String>,
    pub due_month: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedStatementTransaction {
    pub id: String,
    pub external_id: Option<String>,
    pub date: String,
    pub description: String,
    pub normalized_description: String,
    pub amount: f64,
    #[serde(rename = "type")]
    pub tx_type: String,
    pub sub_type: String,
    pub payment_method: String,
    pub notes: Option<String>,
    pub category_id: Option<i64>,
    pub category_name: String,
    pub category_color: String,
    pub category_icon: String,
    pub categorization_source: String,
    pub categorization_confidence: f64,
    pub categorization_reason: String,
    pub matched_example: Option<String>,
    pub recurring_id: Option<i64>,
    pub recurring_period: Option<String>,
    pub recurring_title: Option<String>,
    pub is_duplicate: bool,
    pub selected: bool,
    pub similarity_group: String,
    pub similar_peers_count: usize,
}

// ==========================================
// REQUEST PAYLOAD SCHEMAS
// ==========================================

fn default_color() -> String {
    "#6366F1".to_string()
}
fn default_icon() -> String {
    "Tag".to_string()
}
fn default_contains() -> String {
    "CONTAINS".to_string()
}
fn default_expense() -> String {
    "EXPENSE".to_string()
}
fn default_regular() -> String {
    "REGULAR".to_string()
}
fn default_pix() -> Option<String> {
    Some("PIX".to_string())
}
fn default_fixed_personal() -> String {
    "FIXED_PERSONAL".to_string()
}
fn default_monthly() -> String {
    "MONTHLY".to_string()
}
fn default_priority() -> i64 {
    100
}
fn default_true() -> bool {
    true
}
fn default_day_15() -> Option<i64> {
    Some(15)
}
fn default_threshold() -> f64 {
    0.72
}
fn default_manual_opt() -> Option<String> {
    Some("MANUAL".to_string())
}
fn default_annual_rate() -> f64 {
    4.5
}
fn default_months_ahead() -> i64 {
    12
}
fn default_lookback() -> i64 {
    3
}
fn default_skip_reason() -> Option<String> {
    Some("Pulado pelo usuário".to_string())
}

#[derive(Debug, Deserialize)]
pub struct CategoryCreateReq {
    #[serde(default)]
    pub name: String,
    #[serde(rename = "type", default)]
    pub cat_type: String,
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default = "default_icon")]
    pub icon: String,
    #[serde(default, deserialize_with = "de_flex_bool")]
    pub is_essential: bool,
    #[serde(default, deserialize_with = "de_flex_bool")]
    pub is_invoice: bool,
}

#[derive(Debug, Default, Deserialize)]
pub struct CategoryUpdateReq {
    #[serde(default, deserialize_with = "de_patch_string")]
    pub name: Patch<String>,
    #[serde(rename = "type", default, deserialize_with = "de_patch_string")]
    pub cat_type: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub color: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub icon: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_bool")]
    pub is_essential: Patch<bool>,
    #[serde(default, deserialize_with = "de_patch_bool")]
    pub is_invoice: Patch<bool>,
}

#[derive(Debug, Deserialize)]
pub struct TransactionCreateReq {
    #[serde(default)]
    pub description: String,
    #[serde(deserialize_with = "de_flex_f64")]
    pub amount: f64,
    #[serde(default)]
    pub date: String,
    #[serde(rename = "type", default)]
    pub tx_type: String,
    #[serde(default = "default_regular")]
    pub sub_type: String,
    #[serde(default, deserialize_with = "de_opt_i64")]
    pub category_id: Option<i64>,
    #[serde(default = "default_pix")]
    pub payment_method: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default, deserialize_with = "de_opt_i64")]
    pub recurring_id: Option<i64>,
    #[serde(default)]
    pub recurring_period: Option<String>,
    #[serde(default)]
    pub external_id: Option<String>,
    #[serde(default = "default_manual_opt")]
    pub categorization_source: Option<String>,
    #[serde(default, deserialize_with = "de_opt_f64")]
    pub categorization_confidence: Option<f64>,
    #[serde(default, deserialize_with = "de_flex_bool")]
    pub learn_rule: bool,
    #[serde(default, deserialize_with = "de_opt_i64")]
    pub deduct_from_invoice_id: Option<i64>,
}

#[derive(Debug, Default, Deserialize)]
pub struct TransactionUpdateReq {
    #[serde(default, deserialize_with = "de_patch_string")]
    pub description: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_f64")]
    pub amount: Patch<f64>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub date: Patch<String>,
    #[serde(rename = "type", default, deserialize_with = "de_patch_string")]
    pub tx_type: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub sub_type: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_i64")]
    pub category_id: Patch<i64>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub payment_method: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub notes: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_i64")]
    pub recurring_id: Patch<i64>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub recurring_period: Patch<String>,
    #[serde(default, deserialize_with = "de_flex_bool")]
    pub learn_rule: bool,
}

#[derive(Debug, Deserialize)]
pub struct BulkDeleteReq {
    #[serde(default, deserialize_with = "de_flex_vec_i64")]
    pub transaction_ids: Vec<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CategorizationRuleCreateReq {
    #[serde(default)]
    pub pattern: String,
    #[serde(deserialize_with = "de_flex_i64")]
    pub category_id: i64,
    #[serde(default)]
    pub raw_example: Option<String>,
    #[serde(default = "default_contains")]
    pub match_type: String,
    #[serde(default = "default_expense")]
    pub transaction_type: String,
    #[serde(default, deserialize_with = "de_opt_f64")]
    pub min_amount: Option<f64>,
    #[serde(default, deserialize_with = "de_opt_f64")]
    pub max_amount: Option<f64>,
    #[serde(default = "default_priority", deserialize_with = "de_flex_i64")]
    pub priority: i64,
    #[serde(default = "default_true", deserialize_with = "de_flex_bool")]
    pub is_active: bool,
    #[serde(default, deserialize_with = "de_flex_bool")]
    pub apply_to_existing: bool,
}

#[derive(Debug, Default, Deserialize)]
pub struct CategorizationRuleUpdateReq {
    #[serde(default, deserialize_with = "de_patch_string")]
    pub pattern: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub raw_example: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub match_type: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub transaction_type: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_i64")]
    pub category_id: Patch<i64>,
    #[serde(default, deserialize_with = "de_patch_f64")]
    pub min_amount: Patch<f64>,
    #[serde(default, deserialize_with = "de_patch_f64")]
    pub max_amount: Patch<f64>,
    #[serde(default, deserialize_with = "de_patch_i64")]
    pub priority: Patch<i64>,
    #[serde(default, deserialize_with = "de_patch_bool")]
    pub is_active: Patch<bool>,
}

#[derive(Debug, Default, Deserialize)]
pub struct CategorizationSuggestReq {
    #[serde(default)]
    pub description: String,
    #[serde(rename = "type", default = "default_expense")]
    pub tx_type: String,
    #[serde(default, deserialize_with = "de_opt_f64")]
    pub amount: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
pub struct SimilarTransactionsReq {
    #[serde(default)]
    pub description: String,
    #[serde(rename = "type", default = "default_expense")]
    pub tx_type: String,
    #[serde(default, deserialize_with = "de_opt_i64")]
    pub exclude_tx_id: Option<i64>,
    #[serde(default, deserialize_with = "de_flex_bool")]
    pub only_uncategorized: bool,
    #[serde(default = "default_threshold", deserialize_with = "de_flex_f64")]
    pub threshold: f64,
}

#[derive(Debug, Default, Deserialize)]
pub struct BulkCategorizeReq {
    #[serde(default, deserialize_with = "de_flex_vec_i64")]
    pub transaction_ids: Vec<i64>,
    #[serde(default, deserialize_with = "de_flex_i64")]
    pub category_id: i64,
    #[serde(default, deserialize_with = "de_flex_bool")]
    pub save_rule: bool,
    #[serde(default)]
    pub description_for_rule: Option<String>,
    #[serde(default)]
    pub rule_pattern: Option<String>,
    #[serde(default = "default_expense")]
    pub transaction_type: String,
}

#[derive(Debug, Deserialize)]
pub struct RecurringItemCreateReq {
    #[serde(default)]
    pub title: String,
    #[serde(deserialize_with = "de_flex_f64")]
    pub amount: f64,
    #[serde(default)]
    pub start_date: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub match_keywords: Option<String>,
    #[serde(default, deserialize_with = "de_flex_bool")]
    pub is_variable_amount: bool,
    #[serde(rename = "type", default = "default_expense")]
    pub rec_type: String,
    #[serde(default = "default_regular")]
    pub sub_type: String,
    #[serde(default, deserialize_with = "de_opt_i64")]
    pub category_id: Option<i64>,
    #[serde(default = "default_pix")]
    pub payment_method: Option<String>,
    #[serde(default = "default_fixed_personal")]
    pub kind: String,
    #[serde(default = "default_monthly")]
    pub frequency: String,
    #[serde(default = "default_day_15", deserialize_with = "de_opt_i64")]
    pub day_of_month: Option<i64>,
    #[serde(default, deserialize_with = "de_opt_i64")]
    pub day_of_week: Option<i64>,
    #[serde(default, deserialize_with = "de_opt_i64")]
    pub month_of_year: Option<i64>,
    #[serde(default, deserialize_with = "de_opt_str_nonempty")]
    pub end_date: Option<String>,
    #[serde(default, deserialize_with = "de_opt_i64")]
    pub total_installments: Option<i64>,
    #[serde(default, deserialize_with = "de_flex_bool")]
    pub auto_create_transaction: bool,
    #[serde(default = "default_true", deserialize_with = "de_flex_bool")]
    pub is_active: bool,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default, deserialize_with = "de_opt_i64")]
    pub source_transaction_id: Option<i64>,
}

#[derive(Debug, Default, Deserialize)]
pub struct RecurringItemUpdateReq {
    #[serde(default, deserialize_with = "de_patch_string")]
    pub title: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub description: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_opt_string")]
    pub match_keywords: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_f64")]
    pub amount: Patch<f64>,
    #[serde(default, deserialize_with = "de_patch_bool")]
    pub is_variable_amount: Patch<bool>,
    #[serde(rename = "type", default, deserialize_with = "de_patch_string")]
    pub rec_type: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub sub_type: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_i64")]
    pub category_id: Patch<i64>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub payment_method: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub kind: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub frequency: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_i64")]
    pub day_of_month: Patch<i64>,
    #[serde(default, deserialize_with = "de_patch_i64")]
    pub day_of_week: Patch<i64>,
    #[serde(default, deserialize_with = "de_patch_i64")]
    pub month_of_year: Patch<i64>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub start_date: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_opt_string")]
    pub end_date: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_i64")]
    pub total_installments: Patch<i64>,
    #[serde(default, deserialize_with = "de_patch_bool")]
    pub auto_create_transaction: Patch<bool>,
    #[serde(default, deserialize_with = "de_patch_bool")]
    pub is_active: Patch<bool>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub notes: Patch<String>,
}

#[derive(Debug, Deserialize)]
pub struct RecurrenceConfirmReq {
    pub period: String,
    #[serde(default, deserialize_with = "de_opt_str_nonempty")]
    pub date: Option<String>,
    #[serde(default, deserialize_with = "de_opt_f64")]
    pub actual_amount: Option<f64>,
    #[serde(default, deserialize_with = "de_opt_str_nonempty")]
    pub payment_method: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RecurrenceSkipReq {
    pub period: String,
    #[serde(default = "default_skip_reason")]
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CategoryBudgetCreateReq {
    #[serde(deserialize_with = "de_flex_i64")]
    pub category_id: i64,
    #[serde(deserialize_with = "de_flex_f64")]
    pub monthly_limit: f64,
}

#[derive(Debug, Deserialize)]
pub struct InflationProjectionReq {
    #[serde(default = "default_annual_rate", deserialize_with = "de_flex_f64")]
    pub annual_rate: f64,
    #[serde(default = "default_months_ahead", deserialize_with = "de_flex_i64")]
    pub months_ahead: i64,
    #[serde(default = "default_lookback", deserialize_with = "de_flex_i64")]
    pub lookback_months: i64,
    #[serde(default = "default_true", deserialize_with = "de_flex_bool")]
    pub include_discretionary: bool,
    #[serde(default)]
    pub baseline_mode: Option<String>,
    #[serde(default, deserialize_with = "de_opt_str_nonempty")]
    pub selected_month: Option<String>,
    #[serde(default, deserialize_with = "de_opt_f64")]
    pub custom_baseline: Option<f64>,
    #[serde(default, deserialize_with = "de_flex_bool")]
    pub exclude_current_month: bool,
}

impl Default for InflationProjectionReq {
    fn default() -> Self {
        Self {
            annual_rate: 4.5,
            months_ahead: 12,
            lookback_months: 3,
            include_discretionary: true,
            baseline_mode: Some("average_months".to_string()),
            selected_month: None,
            custom_baseline: None,
            exclude_current_month: false,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct ConfirmImportItemReq {
    #[serde(default)]
    pub description: Option<String>,
    #[serde(rename = "type", default)]
    pub tx_type: Option<String>,
    #[serde(default)]
    pub sub_type: Option<String>,
    #[serde(default, deserialize_with = "de_opt_i64")]
    pub category_id: Option<i64>,
    #[serde(default, deserialize_with = "de_opt_i64")]
    pub recurring_id: Option<i64>,
    #[serde(default)]
    pub recurring_period: Option<String>,
    #[serde(default)]
    pub categorization_source: Option<String>,
    #[serde(default, deserialize_with = "de_opt_f64")]
    pub categorization_confidence: Option<f64>,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub external_id: Option<String>,
    #[serde(default, deserialize_with = "de_opt_f64")]
    pub amount: Option<f64>,
    #[serde(default)]
    pub payment_method: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default, deserialize_with = "de_flex_bool")]
    pub learn_rule: bool,
}

#[derive(Debug, Default, Deserialize)]
pub struct ConfirmImportReq {
    #[serde(default)]
    pub transactions: Vec<ConfirmImportItemReq>,
    #[serde(default = "default_true", deserialize_with = "de_flex_bool")]
    pub learn_rules_from_manual: bool,
    #[serde(default, deserialize_with = "de_opt_i64")]
    pub deduct_from_invoice_id: Option<i64>,
}

// ==========================================
// INVESTMENTS DTOs
// ==========================================

fn default_fixed_income() -> String {
    "FIXED_INCOME".to_string()
}

fn default_buy() -> String {
    "BUY".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Investment {
    pub id: i64,
    pub name: String,
    pub ticker: Option<String>,
    pub asset_class: String,
    pub institution: Option<String>,
    pub operation_type: String,
    pub date: String,
    pub quantity: Option<f64>,
    pub unit_price: Option<f64>,
    pub amount: f64,
    pub current_value: Option<f64>,
    pub indexer: Option<String>,
    pub maturity_date: Option<String>,
    pub is_emergency_fund: bool,
    pub notes: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvestmentClassAllocation {
    pub asset_class: String,
    pub invested: f64,
    pub redeemed: f64,
    pub dividends: f64,
    pub net_invested: f64,
    pub current_value: f64,
    pub percentage: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvestmentInstitutionAllocation {
    pub institution: String,
    pub net_invested: f64,
    pub current_value: f64,
    pub dividends: f64,
    pub percentage: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvestmentsSummary {
    pub total_invested: f64,
    pub total_redeemed: f64,
    pub total_dividends: f64,
    pub net_invested: f64,
    pub current_portfolio_value: f64,
    pub has_current_values: bool,
    pub total_return_amount: f64,
    pub total_return_pct: f64,
    pub entries_count: usize,
    pub classes_count: usize,
    pub allocation_by_class: Vec<InvestmentClassAllocation>,
    pub allocation_by_institution: Vec<InvestmentInstitutionAllocation>,
}

#[derive(Debug, Deserialize)]
pub struct InvestmentCreateReq {
    #[serde(default)]
    pub name: String,
    #[serde(default, deserialize_with = "de_opt_str_nonempty")]
    pub ticker: Option<String>,
    #[serde(default = "default_fixed_income")]
    pub asset_class: String,
    #[serde(default, deserialize_with = "de_opt_str_nonempty")]
    pub institution: Option<String>,
    #[serde(default = "default_buy")]
    pub operation_type: String,
    #[serde(default)]
    pub date: String,
    #[serde(default, deserialize_with = "de_opt_f64")]
    pub quantity: Option<f64>,
    #[serde(default, deserialize_with = "de_opt_f64")]
    pub unit_price: Option<f64>,
    #[serde(deserialize_with = "de_flex_f64")]
    pub amount: f64,
    #[serde(default, deserialize_with = "de_opt_f64")]
    pub current_value: Option<f64>,
    #[serde(default, deserialize_with = "de_opt_str_nonempty")]
    pub indexer: Option<String>,
    #[serde(default, deserialize_with = "de_opt_str_nonempty")]
    pub maturity_date: Option<String>,
    #[serde(default, deserialize_with = "de_flex_bool")]
    pub is_emergency_fund: bool,
    #[serde(default, deserialize_with = "de_opt_str_nonempty")]
    pub notes: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct InvestmentUpdateReq {
    #[serde(default, deserialize_with = "de_patch_string")]
    pub name: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_opt_string")]
    pub ticker: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub asset_class: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_opt_string")]
    pub institution: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub operation_type: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_string")]
    pub date: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_f64")]
    pub quantity: Patch<f64>,
    #[serde(default, deserialize_with = "de_patch_f64")]
    pub unit_price: Patch<f64>,
    #[serde(default, deserialize_with = "de_patch_f64")]
    pub amount: Patch<f64>,
    #[serde(default, deserialize_with = "de_patch_f64")]
    pub current_value: Patch<f64>,
    #[serde(default, deserialize_with = "de_patch_opt_string")]
    pub indexer: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_opt_string")]
    pub maturity_date: Patch<String>,
    #[serde(default, deserialize_with = "de_patch_bool")]
    pub is_emergency_fund: Patch<bool>,
    #[serde(default, deserialize_with = "de_patch_opt_string")]
    pub notes: Patch<String>,
}

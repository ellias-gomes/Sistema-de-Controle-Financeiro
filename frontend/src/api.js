const API_BASE_URL = './api';

async function request(endpoint, options = {}) {
  const method = (options.method || 'GET').toUpperCase();
  const sep = endpoint.includes('?') ? '&' : '?';
  const finalEndpoint = method === 'GET' ? `${endpoint}${sep}_t=${Date.now()}` : endpoint;
  const url = `${API_BASE_URL}${finalEndpoint}`;

  const headers = {
    'Content-Type': 'application/json',
    'Cache-Control': 'no-cache, no-store',
    'Pragma': 'no-cache',
    ...(options.headers || {}),
  };

  try {
    const response = await fetch(url, {
      ...options,
      cache: 'no-store',
      headers,
    });
    if (!response.ok) {
      const errorData = await response.json().catch(() => ({ detail: 'Erro na requisição' }));
      throw new Error(errorData.detail || `HTTP Error ${response.status}`);
    }
    if (response.status === 204) return null;
    return await response.json();
  } catch (err) {
    console.error(`API Error on [${options.method || 'GET'}] ${url}:`, err);
    throw err;
  }
}

export const api = {
  // Dashboard
  getDashboardOverview: (month) => {
    const query = month ? `?month=${encodeURIComponent(month)}` : '';
    return request(`/dashboard/overview${query}`);
  },

  // Transactions
  getTransactions: (filters = {}) => {
    const params = new URLSearchParams();
    if (filters.month) params.append('month', filters.month);
    if (filters.type) params.append('type', filters.type);
    if (filters.sub_type) params.append('sub_type', filters.sub_type);
    if (filters.category_id === 'uncategorized' || filters.uncategorized) {
      params.append('uncategorized', 'true');
    } else if (filters.category_id) {
      params.append('category_id', filters.category_id);
    }
    if (filters.search) params.append('search', filters.search);
    if (filters.limit) params.append('limit', filters.limit);
    if (filters.offset) params.append('offset', filters.offset);
    const qs = params.toString();
    return request(`/transactions/${qs ? '?' + qs : ''}`);
  },

  getInvoiceCandidates: (month) => {
    const query = month ? `?month=${encodeURIComponent(month)}` : '';
    return request(`/transactions/invoice-candidates${query}`);
  },

  createTransaction: (data) => {
    return request('/transactions/', {
      method: 'POST',
      body: JSON.stringify(data),
    });
  },

  updateTransaction: (id, data) => {
    return request(`/transactions/${id}`, {
      method: 'PUT',
      body: JSON.stringify(data),
    });
  },

  deleteTransaction: (id) => {
    return request(`/transactions/${id}`, {
      method: 'DELETE',
    });
  },

  bulkDeleteTransactions: (transactionIds) => {
    return request('/transactions/bulk-delete', {
      method: 'POST',
      body: JSON.stringify({ transaction_ids: transactionIds }),
    });
  },

  clearAllTransactions: () => {
    return request('/transactions/clear/all', {
      method: 'DELETE',
    });
  },

  // Categories
  getCategories: (type) => {
    const query = type ? `?type=${encodeURIComponent(type)}` : '';
    return request(`/categories/${query}`);
  },

  createCategory: (data) => {
    return request('/categories/', {
      method: 'POST',
      body: JSON.stringify(data),
    });
  },

  updateCategory: (id, data) => {
    return request(`/categories/${id}`, {
      method: 'PUT',
      body: JSON.stringify(data),
    });
  },

  deleteCategory: (id) => {
    return request(`/categories/${id}`, {
      method: 'DELETE',
    });
  },

  // Categorization & Similarity Engine
  getCategorizationRules: () => {
    return request('/categorization/rules');
  },

  createCategorizationRule: (data) => {
    return request('/categorization/rules', {
      method: 'POST',
      body: JSON.stringify(data),
    });
  },

  updateCategorizationRule: (id, data) => {
    return request(`/categorization/rules/${id}`, {
      method: 'PUT',
      body: JSON.stringify(data),
    });
  },

  deleteCategorizationRule: (id) => {
    return request(`/categorization/rules/${id}`, {
      method: 'DELETE',
    });
  },

  suggestCategory: ({ description, type = 'EXPENSE', amount = null }) => {
    return request('/categorization/suggest', {
      method: 'POST',
      body: JSON.stringify({ description, type, amount }),
    });
  },

  findSimilarExistingTransactions: ({ description, type = 'EXPENSE', excludeTxId = null, onlyUncategorized = false, threshold = 0.72 }) => {
    return request('/categorization/similar-existing', {
      method: 'POST',
      body: JSON.stringify({
        description,
        type,
        exclude_tx_id: excludeTxId,
        only_uncategorized: onlyUncategorized,
        threshold,
      }),
    });
  },

  applyBulkCategorization: ({ transactionIds, categoryId, saveRule = false, descriptionForRule = null, rulePattern = null, transactionType = 'EXPENSE' }) => {
    return request('/categorization/apply-bulk', {
      method: 'POST',
      body: JSON.stringify({
        transaction_ids: transactionIds,
        category_id: Number(categoryId),
        save_rule: Boolean(saveRule),
        description_for_rule: descriptionForRule,
        rule_pattern: rulePattern,
        transaction_type: transactionType,
      }),
    });
  },

  reprocessUncategorized: () => {
    return request('/categorization/reprocess-uncategorized', {
      method: 'POST',
    });
  },

  // Recurrences (Custos & Receitas Recorrentes)
  getRecurrences: ({ type = null, activeOnly = false } = {}) => {
    const params = new URLSearchParams();
    if (type) params.append('type', type);
    if (activeOnly) params.append('active_only', 'true');
    const qs = params.toString();
    return request(`/recurrences/${qs ? '?' + qs : ''}`);
  },

  getRecurrencesMonthOverview: (month) => {
    const query = month ? `?month=${encodeURIComponent(month)}` : '';
    return request(`/recurrences/month-overview${query}`);
  },

  getRecurringCandidates: () => {
    return request('/recurrences/candidates');
  },

  createRecurrence: (data) => {
    return request('/recurrences/', {
      method: 'POST',
      body: JSON.stringify(data),
    });
  },

  updateRecurrence: (id, data) => {
    return request(`/recurrences/${id}`, {
      method: 'PUT',
      body: JSON.stringify(data),
    });
  },

  deleteRecurrence: (id) => {
    return request(`/recurrences/${id}`, {
      method: 'DELETE',
    });
  },

  confirmRecurrenceOccurrence: (id, { period, date = null, actualAmount = null, paymentMethod = null, notes = null }) => {
    return request(`/recurrences/${id}/confirm`, {
      method: 'POST',
      body: JSON.stringify({
        period,
        date,
        actual_amount: actualAmount,
        payment_method: paymentMethod,
        notes,
      }),
    });
  },

  skipRecurrenceOccurrence: (id, { period, reason = 'Pulado pelo usuário' }) => {
    return request(`/recurrences/${id}/skip`, {
      method: 'POST',
      body: JSON.stringify({ period, reason }),
    });
  },

  unskipRecurrenceOccurrence: (id, period) => {
    return request(`/recurrences/${id}/skip/${encodeURIComponent(period)}`, {
      method: 'DELETE',
    });
  },

  // Projections
  getInflationProjection: ({ annualRate, monthsAhead, lookbackMonths, includeDiscretionary, excludeCurrentMonth = false }) => {
    return request('/projections/inflation', {
      method: 'POST',
      body: JSON.stringify({
        annual_rate: Number(annualRate),
        months_ahead: Number(monthsAhead),
        lookback_months: Number(lookbackMonths),
        include_discretionary: Boolean(includeDiscretionary),
        exclude_current_month: Boolean(excludeCurrentMonth),
        baseline_mode: Number(lookbackMonths) === 1 ? 'latest_month' : 'average_months',
      }),
    });
  },

  getEmergencyFundOverview: ({ lookbackMonths = 3, annualRate = 4.5, customLiquidAssets = null }) => {
    const params = new URLSearchParams();
    if (lookbackMonths) params.append('lookback_months', lookbackMonths);
    if (annualRate !== undefined && annualRate !== null) params.append('annual_rate', annualRate);
    if (customLiquidAssets !== null && customLiquidAssets !== undefined && customLiquidAssets !== '') {
      params.append('custom_liquid_assets', customLiquidAssets);
    }
    const qs = params.toString();
    return request(`/projections/emergency-fund${qs ? '?' + qs : ''}`);
  },

  // Bank Statement & Credit Card Invoice Import (OFX, CSV & XLSX)
  parseStatement: async (file) => {
    const formData = new FormData();
    formData.append('file', file);
    const url = `${API_BASE_URL}/import/parse`;
    const response = await fetch(url, {
      method: 'POST',
      body: formData,
    });
    if (!response.ok) {
      const errorData = await response.json().catch(() => ({ detail: 'Erro ao processar extrato' }));
      throw new Error(errorData.detail || `Erro ${response.status}`);
    }
    return await response.json();
  },

  confirmImport: (transactions, learnRulesFromManual = true, deductFromInvoiceId = null) => {
    return request('/import/confirm', {
      method: 'POST',
      body: JSON.stringify({
        transactions,
        learn_rules_from_manual: learnRulesFromManual,
        deduct_from_invoice_id: deductFromInvoiceId ? Number(deductFromInvoiceId) : null,
      }),
    });
  },

  // Category Budgets
  getBudgetsSummary: (month) => {
    const query = month ? `?month=${encodeURIComponent(month)}` : '';
    return request(`/budgets/summary${query}`);
  },

  setCategoryBudget: (categoryId, monthlyLimit) => {
    return request('/budgets/', {
      method: 'POST',
      body: JSON.stringify({
        category_id: categoryId,
        monthly_limit: Number(monthlyLimit),
      }),
    });
  },

  deleteCategoryBudget: (categoryId) => {
    return request(`/budgets/${categoryId}`, {
      method: 'DELETE',
    });
  },

  // Investments (Lançamentos manuais de carteira)
  getInvestments: (filters = {}) => {
    const params = new URLSearchParams();
    if (filters.asset_class) params.append('asset_class', filters.asset_class);
    if (filters.operation_type) params.append('operation_type', filters.operation_type);
    if (filters.institution) params.append('institution', filters.institution);
    if (filters.month) params.append('month', filters.month);
    if (filters.search) params.append('search', filters.search);
    const qs = params.toString();
    return request(`/investments/${qs ? '?' + qs : ''}`);
  },

  getInvestmentsSummary: () => {
    return request('/investments/summary');
  },

  createInvestment: (data) => {
    return request('/investments/', {
      method: 'POST',
      body: JSON.stringify(data),
    });
  },

  updateInvestment: (id, data) => {
    return request(`/investments/${id}`, {
      method: 'PUT',
      body: JSON.stringify(data),
    });
  },

  deleteInvestment: (id) => {
    return request(`/investments/${id}`, {
      method: 'DELETE',
    });
  },
};

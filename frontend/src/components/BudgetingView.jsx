import React, { useState, useEffect } from 'react';
import {
  Target,
  AlertTriangle,
  CheckCircle2,
  Plus,
  Edit3,
  Trash2,
  Search,
  Repeat,
  X,
} from 'lucide-react';
import { formatCurrency } from '../utils/formatters';
import { api } from '../api';
import { CategoryMark } from '../utils/categoryIcons';
import { useUIFeedback } from './ToastProvider';

export default function BudgetingView({ selectedMonth, categories, onRefreshNeeded }) {
  const { toast, confirm } = useUIFeedback();
  const [budgetOverview, setBudgetOverview] = useState(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState(null);
  const [search, setSearch] = useState('');
  const [filterMode, setFilterMode] = useState('all'); // 'all', 'budgeted', 'warning', 'exceeded'

  // Edit limit modal state
  const [editingCategory, setEditingCategory] = useState(null);
  const [inputLimit, setInputLimit] = useState('');
  const [savingLimit, setSavingLimit] = useState(false);

  const loadBudgetSummary = async () => {
    setLoading(true);
    setError(null);
    try {
      const data = await api.getBudgetsSummary(selectedMonth);
      setBudgetOverview(data);
    } catch (err) {
      console.error('Erro ao carregar orçamentos:', err);
      setError(err.message || 'Falha ao buscar tetos de gastos.');
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    loadBudgetSummary();
  }, [selectedMonth]);

  const handleOpenEdit = (item) => {
    setEditingCategory(item);
    setInputLimit(item.monthly_limit > 0 ? String(item.monthly_limit) : '');
  };

  const handleSaveBudget = async () => {
    if (!editingCategory) return;
    const num = parseFloat(inputLimit.replace(',', '.'));
    if (isNaN(num) || num <= 0) {
      toast.warning('Por favor, informe um valor de teto mensal positivo.');
      return;
    }

    setSavingLimit(true);
    try {
      await api.setCategoryBudget(editingCategory.category_id, num);
      toast.success(`Teto de ${editingCategory.category_name} salvo com sucesso!`);
      setEditingCategory(null);
      await loadBudgetSummary();
      if (onRefreshNeeded) onRefreshNeeded();
    } catch (err) {
      toast.error('Erro ao salvar orçamento: ' + err.message);
    } finally {
      setSavingLimit(false);
    }
  };

  const handleDeleteBudget = async (item) => {
    const ok = await confirm({
      title: 'Remover teto orçamentário?',
      message: `Deseja realmente remover o limite mensal de gastos da categoria "${item.category_name}"?`,
      confirmLabel: 'Remover Teto',
      variant: 'danger',
    });
    if (!ok) return;

    try {
      await api.deleteCategoryBudget(item.category_id);
      toast.info(`Teto removido de ${item.category_name}.`);
      await loadBudgetSummary();
      if (onRefreshNeeded) onRefreshNeeded();
    } catch (err) {
      toast.error('Erro ao remover orçamento: ' + err.message);
    }
  };

  const items = budgetOverview?.items || [];

  const filteredItems = items.filter((item) => {
    const matchSearch = item.category_name.toLowerCase().includes(search.toLowerCase());
    if (!matchSearch) return false;

    if (filterMode === 'budgeted') return item.is_budget_set;
    if (filterMode === 'warning') return item.is_budget_set && item.status === 'warning';
    if (filterMode === 'exceeded') return item.is_budget_set && item.status === 'exceeded';
    return true;
  });

  return (
    <div className="space-y-5">
      {error && (
        <div className="border border-danger/40 bg-danger-soft text-danger rounded-md px-4 py-3 text-xs flex items-center gap-2">
          <AlertTriangle className="w-4 h-4 flex-shrink-0" />
          <span>{error}</span>
        </div>
      )}

      {/* 4-Cell Swiss Summary Strip */}
      {budgetOverview && (
        <div className="ledger-strip grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4">
          <div className="p-4 sm:p-5 border-b lg:border-b-0 sm:border-r border-line flex flex-col justify-between">
            <div>
              <span className="ledger-label block mb-2">01 / TETO ESTIPULADO</span>
              <div className="font-mono text-2xl font-semibold text-ink tabular-nums">
                {formatCurrency(budgetOverview.total_budgeted)}
              </div>
            </div>
            <span className="font-mono text-[10px] text-ink-muted mt-3 pt-2.5 border-t border-line block uppercase tracking-wider">
              {budgetOverview.categories_with_budget} categorias com limite
            </span>
          </div>

          <div className="p-4 sm:p-5 border-b lg:border-b-0 lg:border-r border-line flex flex-col justify-between">
            <div>
              <span className="ledger-label block mb-2">02 / CONSUMIDO + PREVISTO</span>
              <div className="font-mono text-2xl font-semibold text-ink tabular-nums">
                {formatCurrency(budgetOverview.total_spent_budgeted)}
              </div>
            </div>
            <div className="mt-3 pt-2.5 border-t border-line font-mono text-[10px] tabular-nums flex items-center justify-between gap-2">
              <span
                className={
                  budgetOverview.overall_percentage >= 100
                    ? 'text-danger font-semibold'
                    : 'text-ink-muted'
                }
              >
                {budgetOverview.overall_percentage}% DO TETO
              </span>
              {budgetOverview.total_committed_recurring > 0 && (
                <span className="text-ink-secondary">
                  +{formatCurrency(budgetOverview.total_committed_recurring)} fixo
                </span>
              )}
            </div>
          </div>

          <div className="p-4 sm:p-5 border-b sm:border-b-0 sm:border-r border-line flex flex-col justify-between">
            <div>
              <span className="ledger-label block mb-2">03 / MARGEM DISPONÍVEL</span>
              <div
                className={`font-mono text-2xl font-semibold tabular-nums ${
                  budgetOverview.total_remaining_budgeted >= 0 ? 'text-ledger' : 'text-danger'
                }`}
              >
                {formatCurrency(budgetOverview.total_remaining_budgeted)}
              </div>
            </div>
            <span className="font-mono text-[10px] uppercase tracking-wider text-ink-muted mt-3 pt-2.5 border-t border-line block">
              {budgetOverview.total_remaining_budgeted >= 0
                ? 'Dentro do planejado'
                : 'Estouro orçamentário'}
            </span>
          </div>

          <div className="p-4 sm:p-5 flex flex-col justify-between">
            <div>
              <span className="ledger-label block mb-2">04 / SITUAÇÃO DOS TETOS</span>
              <div className="flex flex-wrap items-center gap-1.5 mt-1">
                {budgetOverview.categories_exceeded > 0 && (
                  <span className="stamp border-danger/40 bg-danger-soft text-danger tabular-nums">
                    {budgetOverview.categories_exceeded} ESTOURADA(S)
                  </span>
                )}
                {budgetOverview.categories_warning > 0 && (
                  <span className="stamp border-warn/40 bg-warn-soft text-warn tabular-nums">
                    {budgetOverview.categories_warning} ATENÇÃO
                  </span>
                )}
                {budgetOverview.categories_exceeded === 0 &&
                  budgetOverview.categories_warning === 0 && (
                    <span className="stamp border-ledger/40 bg-ledger-soft text-ledger">
                      <CheckCircle2 className="w-3 h-3" /> 100% CONTROLADO
                    </span>
                  )}
              </div>
            </div>
            <span className="font-mono text-[10px] uppercase tracking-wider text-ink-muted mt-3 pt-2.5 border-t border-line block">
              Monitoramento do mês
            </span>
          </div>
        </div>
      )}

      {/* Filter & Search Bar */}
      <div className="ledger-panel p-3 flex flex-col sm:flex-row items-center justify-between gap-3">
        <div className="relative w-full sm:w-72">
          <Search className="w-3.5 h-3.5 absolute left-3 top-1/2 -translate-y-1/2 text-ink-muted" />
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Filtrar categoria..."
            className="ledger-input w-full pl-8"
          />
        </div>

        <div className="flex items-center gap-1.5 w-full sm:w-auto overflow-x-auto pb-1 sm:pb-0 no-scrollbar">
          {[
            { id: 'all', label: `Todas (${items.length})` },
            { id: 'budgeted', label: `Com Teto (${items.filter((i) => i.is_budget_set).length})` },
            {
              id: 'warning',
              label: `Atenção ≥80% (${items.filter((i) => i.status === 'warning').length})`,
            },
            {
              id: 'exceeded',
              label: `Estouradas (${items.filter((i) => i.status === 'exceeded').length})`,
            },
          ].map((tab) => (
            <button
              key={tab.id}
              type="button"
              onClick={() => setFilterMode(tab.id)}
              className={`h-7 px-2.5 rounded-[5px] text-xs font-medium whitespace-nowrap border transition-colors ${
                filterMode === tab.id
                  ? 'bg-ink text-ink-inverse border-ink font-semibold'
                  : 'bg-surface text-ink-secondary border-line hover:bg-subtle hover:text-ink'
              }`}
            >
              {tab.label}
            </button>
          ))}
        </div>
      </div>

      {/* Categories Budget Cards Grid */}
      {loading ? (
        <div className="ledger-panel p-12 text-center space-y-2">
          <div className="w-5 h-5 border-2 border-line border-t-ink rounded-full animate-spin mx-auto" />
          <p className="font-mono text-[11px] uppercase tracking-wider text-ink-muted">
            Carregando tetos orçamentários...
          </p>
        </div>
      ) : filteredItems.length === 0 ? (
        <div className="ledger-panel p-12 text-center space-y-2">
          <Target className="w-8 h-8 text-ink-muted mx-auto" />
          <p className="font-serif text-base font-medium text-ink">Nenhuma categoria encontrada</p>
          <p className="text-xs text-ink-muted">
            Ajuste os filtros ou defina um teto mensal para suas categorias.
          </p>
        </div>
      ) : (
        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          {filteredItems.map((item) => {
            const hasBudget = item.is_budget_set;
            const pct = item.percentage_used;
            const isExceeded = item.status === 'exceeded';
            const isWarning = item.status === 'warning';
            const committed = item.committed_recurring || 0;

            let barColor = 'bg-ledger';
            let stampStyle = 'border-ledger/40 bg-ledger-soft text-ledger';
            let statusText = 'NORMAL';

            if (isExceeded) {
              barColor = 'bg-danger';
              stampStyle = 'border-danger/40 bg-danger-soft text-danger';
              statusText = 'EXCEDIDO';
            } else if (isWarning) {
              barColor = 'bg-warn';
              stampStyle = 'border-warn/40 bg-warn-soft text-warn';
              statusText = 'ATENÇÃO';
            }

            return (
              <div
                key={item.category_id}
                className={`ledger-panel p-4 transition-colors ${
                  isExceeded
                    ? 'border-danger/50'
                    : isWarning
                    ? 'border-warn/50'
                    : ''
                }`}
              >
                {/* Header */}
                <div className="flex items-start justify-between gap-3 mb-3">
                  <div className="flex items-center gap-2.5 min-w-0">
                    <CategoryMark name={item.icon} color={item.color} />
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5">
                        <h3 className="text-sm font-semibold text-ink truncate">
                          {item.category_name}
                        </h3>
                        {item.is_essential && (
                          <span className="stamp border-line bg-subtle text-ink-muted">
                            ESSENCIAL
                          </span>
                        )}
                      </div>
                      <span className="font-mono text-[10px] text-ink-muted block mt-0.5 tabular-nums">
                        {hasBudget
                          ? `TETO ${formatCurrency(item.monthly_limit)}/MÊS`
                          : 'SEM TETO DEFINIDO'}
                      </span>
                    </div>
                  </div>

                  <div className="flex items-center gap-1 flex-shrink-0">
                    <button
                      type="button"
                      onClick={() => handleOpenEdit(item)}
                      title={hasBudget ? 'Alterar Teto' : 'Definir Teto'}
                      className="p-1.5 rounded-[4px] text-ink-muted hover:text-ink hover:bg-subtle transition-colors"
                    >
                      <Edit3 className="w-3.5 h-3.5" />
                    </button>
                    {hasBudget && (
                      <button
                        type="button"
                        onClick={() => handleDeleteBudget(item)}
                        title="Remover Teto"
                        className="p-1.5 rounded-[4px] text-ink-muted hover:text-danger hover:bg-danger-soft transition-colors"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    )}
                  </div>
                </div>

                {hasBudget ? (
                  <>
                    {/* Spending Metrics */}
                    <div className="flex items-baseline justify-between mb-2">
                      <div className="flex items-baseline gap-1.5 font-mono tabular-nums">
                        <span className="text-base font-semibold text-ink">
                          {formatCurrency(item.current_spent)}
                        </span>
                        <span className="text-xs text-ink-muted">
                          / {formatCurrency(item.monthly_limit)}
                        </span>
                      </div>

                      <span className={`stamp tabular-nums ${stampStyle}`}>
                        {statusText} ({pct}%)
                      </span>
                    </div>

                    {/* Precision Progress Bar */}
                    <div className="w-full h-2 rounded-[2px] bg-subtle overflow-hidden mb-2.5 flex">
                      <div
                        className={`h-full transition-all duration-300 ${barColor}`}
                        style={{ width: `${Math.min(pct, 100)}%` }}
                      />
                    </div>

                    {/* Footer Info */}
                    <div className="flex items-center justify-between font-mono text-[11px] text-ink-secondary tabular-nums">
                      <span>
                        {isExceeded ? (
                          <span className="text-danger font-semibold">
                            EXCEDIDO EM {formatCurrency(Math.abs(item.remaining_amount))}
                          </span>
                        ) : (
                          <span>
                            RESTA <strong className="text-ink">{formatCurrency(item.remaining_amount)}</strong>
                          </span>
                        )}
                      </span>
                      {committed > 0 ? (
                        <span className="inline-flex items-center gap-1 text-ink-secondary font-medium">
                          <Repeat className="w-3 h-3" />
                          +{formatCurrency(committed)} FIXO PREVISTO
                        </span>
                      ) : (
                        <span className="text-ink-muted">{pct}% utilizado</span>
                      )}
                    </div>
                  </>
                ) : (
                  <div className="pt-2.5 border-t border-line flex items-center justify-between gap-2">
                    <div className="font-mono text-[11px] text-ink-muted tabular-nums">
                      GASTO NO MÊS: <strong className="text-ink">{formatCurrency(item.current_spent)}</strong>
                      {committed > 0 && (
                        <span className="ml-2 text-ink-secondary">
                          (+{formatCurrency(committed)} fixo)
                        </span>
                      )}
                    </div>
                    <button
                      type="button"
                      onClick={() => handleOpenEdit(item)}
                      className="btn-hairline h-7 px-2.5 text-[11px]"
                    >
                      <Plus className="w-3 h-3" />
                      <span>Definir Teto</span>
                    </button>
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}

      {/* Edit/Create Limit Modal */}
      {editingCategory && (
        <div className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/50 backdrop-blur-[2px]">
          <div className="bg-surface border border-line-strong rounded-lg w-full max-w-sm p-5 shadow-2xl space-y-4">
            <div className="flex items-start justify-between pb-3 border-b border-line">
              <div>
                <span className="ledger-label block">LIMITE ORÇAMENTÁRIO</span>
                <h3 className="font-serif text-lg font-medium text-ink mt-0.5">
                  Definir Teto Mensal
                </h3>
              </div>
              <button
                type="button"
                onClick={() => setEditingCategory(null)}
                className="p-1 rounded-[4px] text-ink-muted hover:text-ink hover:bg-subtle"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <div className="space-y-2">
              <p className="text-xs text-ink-secondary">
                Categoria: <strong className="text-ink">{editingCategory.category_name}</strong>
              </p>
              <label className="ledger-label block pt-1">
                Teto Máximo Mensal (R$)
              </label>
              <div className="relative">
                <span className="absolute left-3 top-1/2 -translate-y-1/2 font-mono text-xs font-semibold text-ink-muted">
                  R$
                </span>
                <input
                  type="number"
                  step="0.01"
                  min="1"
                  value={inputLimit}
                  onChange={(e) => setInputLimit(e.target.value)}
                  placeholder="800.00"
                  autoFocus
                  className="ledger-input w-full pl-9 font-mono font-semibold tabular-nums"
                />
              </div>
              <p className="text-[11px] text-ink-muted leading-relaxed">
                O painel sinalizará visualmente ao atingir 80% e 100% deste teto.
              </p>
            </div>

            <div className="flex items-center justify-end gap-2 pt-3 border-t border-line">
              <button
                type="button"
                onClick={() => setEditingCategory(null)}
                className="btn-hairline"
              >
                Cancelar
              </button>
              <button
                type="button"
                onClick={handleSaveBudget}
                disabled={savingLimit}
                className="btn-ink"
              >
                {savingLimit ? 'Salvando...' : 'Salvar Teto'}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

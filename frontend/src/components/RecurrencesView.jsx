import React, { useState, useEffect } from 'react';
import {
  Repeat,
  Plus,
  Calendar as CalendarIcon,
  ListTodo,
  CheckCircle2,
  Clock,
  AlertTriangle,
  SkipForward,
  RotateCcw,
  Edit3,
  Trash2,
  PauseCircle,
  PlayCircle,
} from 'lucide-react';
import { formatCurrency, formatDateBR } from '../utils/formatters';
import { CategoryMark } from '../utils/categoryIcons';
import { api } from '../api';
import { useUIFeedback } from './ToastProvider';

const KIND_LABELS = {
  FIXED_PERSONAL: 'Compromisso Pessoal',
  FIXED_BILL: 'Conta Fixa Essencial',
  SUBSCRIPTION: 'Assinatura / Serviço',
  INSTALLMENT: 'Parcelamento',
  RECURRING_INCOME: 'Receita Fixa',
};

const FREQ_LABELS = {
  MONTHLY: 'Mensal',
  BIWEEKLY: 'Quinzenal',
  WEEKLY: 'Semanal',
  YEARLY: 'Anual',
};

export default function RecurrencesView({
  selectedMonth,
  categories,
  onOpenNewRecurrence,
  onEditRecurrence,
  onRefreshGlobal,
}) {
  const { toast, confirm } = useUIFeedback();

  const [overview, setOverview] = useState(null);
  const [rules, setRules] = useState([]);
  const [candidates, setCandidates] = useState([]);
  const [loading, setLoading] = useState(true);

  const [viewMode, setViewMode] = useState('timeline'); // 'timeline' | 'calendar' | 'rules'
  const [annualizedView, setAnnualizedView] = useState(false);
  const [kindFilter, setKindFilter] = useState('ALL');
  const [confirmingId, setConfirmingId] = useState(null);

  const loadData = async () => {
    setLoading(true);
    try {
      const [ovData, rulesData, candData] = await Promise.all([
        api.getRecurrencesMonthOverview(selectedMonth),
        api.getRecurrences(),
        api.getRecurringCandidates().catch(() => []),
      ]);
      setOverview(ovData);
      setRules(rulesData || []);
      setCandidates(candData || []);
    } catch (err) {
      toast.error(err.message || 'Erro ao carregar compromissos fixos.');
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    loadData();
  }, [selectedMonth]);

  const handleConfirmPayment = async (occ) => {
    setConfirmingId(`${occ.recurring_id}-${occ.period}`);
    try {
      await api.confirmRecurrenceOccurrence(occ.recurring_id, {
        period: occ.period,
        date: occ.due_date,
        actualAmount: occ.expected_amount,
        paymentMethod: occ.payment_method,
      });
      toast.success(`"${occ.title}" confirmado e lançado no livro-razão!`);
      await loadData();
      if (onRefreshGlobal) await onRefreshGlobal();
    } catch (err) {
      toast.error(err.message || 'Não foi possível confirmar o lançamento.');
    } finally {
      setConfirmingId(null);
    }
  };

  const handleSkipOccurrence = async (occ) => {
    try {
      await api.skipRecurrenceOccurrence(occ.recurring_id, {
        period: occ.period,
        reason: 'Pulado na agenda mensal',
      });
      toast.info(`"${occ.title}" pulado neste mês (${selectedMonth}).`);
      await loadData();
      if (onRefreshGlobal) await onRefreshGlobal();
    } catch (err) {
      toast.error(err.message || 'Erro ao pular ocorrência.');
    }
  };

  const handleUnskipOccurrence = async (occ) => {
    try {
      await api.unskipRecurrenceOccurrence(occ.recurring_id, occ.period);
      toast.info(`"${occ.title}" reativado para este mês.`);
      await loadData();
      if (onRefreshGlobal) await onRefreshGlobal();
    } catch (err) {
      toast.error(err.message || 'Erro ao reativar ocorrência.');
    }
  };

  const handleToggleRuleActive = async (rule) => {
    try {
      await api.updateRecurrence(rule.id, { is_active: !rule.is_active });
      toast.info(rule.is_active ? `"${rule.title}" foi pausado.` : `"${rule.title}" foi reativado!`);
      await loadData();
      if (onRefreshGlobal) await onRefreshGlobal();
    } catch (err) {
      toast.error(err.message || 'Erro ao alterar status da recorrência.');
    }
  };

  const handleDeleteRule = async (rule) => {
    const ok = await confirm({
      title: 'Excluir compromisso recorrente?',
      message: `Deseja remover a regra "${rule.title}"?\nOs lançamentos passados já confirmados continuarão preservados no livro-razão.`,
      confirmText: 'Sim, excluir regra',
      variant: 'danger',
    });
    if (!ok) return;

    try {
      await api.deleteRecurrence(rule.id);
      toast.success(`Regra "${rule.title}" removida.`);
      await loadData();
      if (onRefreshGlobal) await onRefreshGlobal();
    } catch (err) {
      toast.error(err.message || 'Erro ao excluir recorrência.');
    }
  };

  const handleQuickAddCandidate = (cand) => {
    onOpenNewRecurrence({
      title: cand.suggested_title,
      description: cand.suggested_title,
      match_keywords: cand.normalized_description,
      amount: cand.average_amount,
      is_variable_amount: cand.is_variable_amount,
      type: cand.type,
      category_id: cand.category_id || '',
      payment_method: cand.payment_method || 'PIX',
      day_of_month: cand.typical_day_of_month || 15,
    });
  };

  const occurrences = overview?.occurrences || [];
  const filteredOccurrences = occurrences.filter((o) => {
    if (kindFilter === 'ALL') return true;
    if (kindFilter === 'PENDING') return o.status in { UPCOMING: 1, DUE_SOON: 1, OVERDUE: 1 };
    return o.kind === kindFilter;
  });

  // Collapsed Swiss Calendar Grid
  const renderCalendarGrid = () => {
    const [year, month] = selectedMonth.split('-').map(Number);
    const firstDayWeekday = new Date(year, month - 1, 1).getDay();
    const daysInMonth = new Date(year, month, 0).getDate();

    const byDay = {};
    occurrences.forEach((o) => {
      const d = parseInt(o.due_date.split('-')[2], 10);
      if (!byDay[d]) byDay[d] = [];
      byDay[d].push(o);
    });

    const blanks = Array.from({ length: firstDayWeekday }, (_, i) => i);
    const days = Array.from({ length: daysInMonth }, (_, i) => i + 1);
    const totalCells = blanks.length + days.length;
    const trailingCount = (7 - (totalCells % 7)) % 7;
    const trailing = Array.from({ length: trailingCount }, (_, i) => i);

    return (
      <div className="ledger-strip">
        <div className="grid grid-cols-7 border-b border-line bg-subtle font-mono text-[10px] font-medium uppercase tracking-[0.12em] text-ink-muted text-center">
          {['Dom', 'Seg', 'Ter', 'Qua', 'Qui', 'Sex', 'Sáb'].map((wd) => (
            <div key={wd} className="py-2">
              {wd}
            </div>
          ))}
        </div>

        <div className="grid grid-cols-7 gap-px bg-line">
          {blanks.map((b) => (
            <div key={`blank-${b}`} className="min-h-[104px] bg-subtle/40" />
          ))}
          {days.map((d) => {
            const dayItems = byDay[d] || [];

            return (
              <div
                key={d}
                className="min-h-[104px] p-2 bg-surface flex flex-col justify-between"
              >
                <div className="flex items-center justify-between">
                  <span className="font-mono text-[11px] font-semibold tabular-nums text-ink-secondary">
                    {String(d).padStart(2, '0')}
                  </span>
                  {dayItems.length > 0 && (
                    <span className="font-mono text-[9px] px-1 rounded-[2px] bg-subtle border border-line text-ink-muted tabular-nums">
                      {dayItems.length}
                    </span>
                  )}
                </div>

                <div className="space-y-1 mt-1.5 overflow-y-auto max-h-16">
                  {dayItems.map((it, idx) => (
                    <div
                      key={`${it.recurring_id}-${idx}`}
                      onClick={() => {
                        const r = rules.find((ru) => ru.id === it.recurring_id);
                        if (r) onEditRecurrence(r);
                      }}
                      className={`px-1.5 py-0.5 rounded-[3px] border font-mono text-[10px] truncate cursor-pointer transition-colors ${
                        it.status === 'PAID'
                          ? 'border-ledger/30 bg-ledger-soft text-ledger line-through opacity-75'
                          : it.status === 'OVERDUE'
                          ? 'border-danger/40 bg-danger-soft text-danger font-medium'
                          : it.status === 'DUE_SOON'
                          ? 'border-warn/40 bg-warn-soft text-warn font-medium'
                          : 'border-line bg-subtle text-ink hover:border-line-strong'
                      }`}
                      title={`${it.title}: ${formatCurrency(it.expected_amount)} (${it.status})`}
                    >
                      {it.title} · {formatCurrency(it.expected_amount)}
                    </div>
                  ))}
                </div>
              </div>
            );
          })}
          {trailing.map((t) => (
            <div key={`trail-${t}`} className="min-h-[104px] bg-subtle/40" />
          ))}
        </div>
      </div>
    );
  };

  const paidPct =
    overview && overview.total_fixed_expenses > 0
      ? Math.min(100, Math.round((overview.paid_expenses / overview.total_fixed_expenses) * 100))
      : 0;

  return (
    <div className="space-y-5">
      {/* Top Control Strip */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
        {/* Segmented View Switcher */}
        <div className="inline-flex items-center bg-subtle p-0.5 rounded-[6px] border border-line w-fit">
          <button
            type="button"
            onClick={() => setViewMode('timeline')}
            className={`inline-flex items-center gap-1.5 h-7 px-3 rounded-[4px] text-xs transition-colors border ${
              viewMode === 'timeline'
                ? 'bg-surface text-ink border-line shadow-sm font-semibold'
                : 'border-transparent text-ink-secondary hover:text-ink font-medium'
            }`}
          >
            <ListTodo className="w-3.5 h-3.5" />
            <span>Agenda Cronológica</span>
          </button>
          <button
            type="button"
            onClick={() => setViewMode('calendar')}
            className={`inline-flex items-center gap-1.5 h-7 px-3 rounded-[4px] text-xs transition-colors border ${
              viewMode === 'calendar'
                ? 'bg-surface text-ink border-line shadow-sm font-semibold'
                : 'border-transparent text-ink-secondary hover:text-ink font-medium'
            }`}
          >
            <CalendarIcon className="w-3.5 h-3.5" />
            <span>Calendário</span>
          </button>
          <button
            type="button"
            onClick={() => setViewMode('rules')}
            className={`inline-flex items-center gap-1.5 h-7 px-3 rounded-[4px] text-xs transition-colors border ${
              viewMode === 'rules'
                ? 'bg-surface text-ink border-line shadow-sm font-semibold'
                : 'border-transparent text-ink-secondary hover:text-ink font-medium'
            }`}
          >
            <Repeat className="w-3.5 h-3.5" />
            <span>Regras ({rules.length})</span>
          </button>
        </div>

        {/* Mechanical Annualizer + New CTA */}
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => setAnnualizedView(!annualizedView)}
            className={`btn-hairline font-mono text-[11px] uppercase tracking-wider ${
              annualizedView ? 'border-ink bg-subtle font-semibold' : ''
            }`}
            title="Alternar entre impacto mensal e acumulado em 12 meses"
          >
            {annualizedView ? '12x Anualizado' : '1x Mensal'}
          </button>

          <button
            type="button"
            onClick={() => onOpenNewRecurrence(null)}
            className="btn-ink"
          >
            <Plus className="w-3.5 h-3.5" />
            <span>Novo Recorrente</span>
          </button>
        </div>
      </div>

      {/* 4-Cell Swiss KPI Strip */}
      {overview && (
        <div className="ledger-strip grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4">
          {/* 01 / Monthly Fixed Burn */}
          <div className="p-4 sm:p-5 border-b lg:border-b-0 sm:border-r border-line flex flex-col justify-between">
            <div>
              <span className="ledger-label block mb-2">01 / COMPROMETIDO NO MÊS</span>
              <p className="font-mono text-2xl font-semibold tabular-nums text-ink">
                {formatCurrency(
                  annualizedView
                    ? overview.annualized_expenses_total
                    : overview.total_fixed_expenses
                )}
              </p>
            </div>
            <div className="mt-3 pt-2.5 border-t border-line flex items-center justify-between text-[11px]">
              <span className="text-ink-muted">
                {annualizedView ? 'Projeção 12 meses' : 'Saídas programadas'}
              </span>
              <span
                className={`stamp tabular-nums ${
                  overview.income_commitment_pct > 50
                    ? 'border-warn/40 bg-warn-soft text-warn'
                    : 'border-ledger/40 bg-ledger-soft text-ledger'
                }`}
              >
                {overview.income_commitment_pct}% DA RENDA
              </span>
            </div>
          </div>

          {/* 02 / Pending Payment */}
          <div className="p-4 sm:p-5 border-b lg:border-b-0 lg:border-r border-line flex flex-col justify-between">
            <div>
              <span className="ledger-label block mb-2">02 / PENDENTE DE QUITAÇÃO</span>
              <p className="font-mono text-2xl font-semibold tabular-nums text-ink">
                {formatCurrency(overview.pending_expenses)}
              </p>
              <div className="w-full h-1.5 rounded-[1px] bg-subtle overflow-hidden mt-3">
                <div
                  className="h-full bg-ledger transition-all duration-300"
                  style={{ width: `${paidPct}%` }}
                />
              </div>
            </div>
            <div className="mt-2.5 flex justify-between font-mono text-[10px] text-ink-muted tabular-nums">
              <span>QUITADO {formatCurrency(overview.paid_expenses)}</span>
              <span>{paidPct}%</span>
            </div>
          </div>

          {/* 03 / Recurring Income */}
          <div className="p-4 sm:p-5 border-b sm:border-b-0 sm:border-r border-line flex flex-col justify-between">
            <div>
              <span className="ledger-label block mb-2">03 / ENTRADAS RECORRENTES</span>
              <p className="font-mono text-2xl font-semibold tabular-nums text-ledger">
                {formatCurrency(
                  annualizedView ? overview.total_fixed_income * 12 : overview.total_fixed_income
                )}
              </p>
            </div>
            <div className="mt-3 pt-2.5 border-t border-line font-mono text-[10px] text-ink-muted tabular-nums flex items-center justify-between">
              <span>REC {formatCurrency(overview.paid_income)}</span>
              <span>PEND {formatCurrency(overview.pending_income)}</span>
            </div>
          </div>

          {/* 04 / Annual Impact */}
          <div className="p-4 sm:p-5 flex flex-col justify-between">
            <div>
              <span className="ledger-label block mb-2">04 / IMPACTO ANUAL (12M)</span>
              <p className="font-mono text-2xl font-semibold tabular-nums text-ink">
                {formatCurrency(overview.annualized_expenses_total)}
              </p>
            </div>
            <div className="mt-3 pt-2.5 border-t border-line font-mono text-[10px] uppercase tracking-wider">
              {overview.overdue_count > 0 ? (
                <span className="text-danger font-semibold">
                  {overview.overdue_count} VENCIMENTO(S) EM ATRASO
                </span>
              ) : overview.due_soon_count > 0 ? (
                <span className="text-warn font-semibold">
                  {overview.due_soon_count} VENCE EM ATÉ 5 DIAS
                </span>
              ) : (
                <span className="text-ink-muted">Compromissos em dia</span>
              )}
            </div>
          </div>
        </div>
      )}

      {/* Auto-detected Recurring Candidates */}
      {candidates.length > 0 && (
        <div className="ledger-panel p-4 border-l-2 border-l-ink space-y-3">
          <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-1">
            <span className="ledger-label text-ink">
              PADRÕES RECORRENTES IDENTIFICADOS NO EXTRATO ({candidates.length})
            </span>
            <span className="text-[11px] text-ink-muted">
              Selecione para fixar na agenda mensal
            </span>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2.5">
            {candidates.slice(0, 6).map((c, idx) => (
              <div
                key={idx}
                className="flex items-center justify-between p-2.5 rounded-[5px] bg-elevated border border-line gap-2"
              >
                <div className="min-w-0">
                  <p className="text-xs font-semibold text-ink truncate">{c.suggested_title}</p>
                  <p className="font-mono text-[11px] text-ink-secondary tabular-nums mt-0.5">
                    ~DIA {String(c.typical_day_of_month).padStart(2, '0')} ·{' '}
                    {formatCurrency(c.average_amount)} ({c.months_count}m)
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => handleQuickAddCandidate(c)}
                  className="btn-hairline h-7 px-2.5 text-[11px] flex-shrink-0"
                >
                  + Fixar
                </button>
              </div>
            ))}
          </div>
        </div>
      )}

      {/* Kind Filter Pills */}
      {viewMode !== 'rules' && (
        <div className="flex items-center gap-1.5 overflow-x-auto pb-1 no-scrollbar">
          {[
            { id: 'ALL', label: `Todos (${occurrences.length})` },
            { id: 'PENDING', label: 'Pendentes' },
            { id: 'FIXED_PERSONAL', label: 'Pessoais / Mesadas' },
            { id: 'FIXED_BILL', label: 'Contas Fixas' },
            { id: 'SUBSCRIPTION', label: 'Assinaturas' },
            { id: 'INSTALLMENT', label: 'Parcelamentos' },
            { id: 'RECURRING_INCOME', label: 'Receitas Fixas' },
          ].map((f) => (
            <button
              key={f.id}
              type="button"
              onClick={() => setKindFilter(f.id)}
              className={`h-7 px-2.5 rounded-[5px] text-xs font-medium whitespace-nowrap border transition-colors ${
                kindFilter === f.id
                  ? 'bg-ink text-ink-inverse border-ink font-semibold'
                  : 'bg-surface text-ink-secondary border-line hover:bg-subtle hover:text-ink'
              }`}
            >
              {f.label}
            </button>
          ))}
        </div>
      )}

      {/* Main Content Area */}
      {loading ? (
        <div className="ledger-panel p-12 text-center space-y-2">
          <div className="w-5 h-5 border-2 border-line border-t-ink rounded-full animate-spin mx-auto" />
          <p className="font-mono text-[11px] uppercase tracking-wider text-ink-muted">
            Calculando agenda recorrente...
          </p>
        </div>
      ) : viewMode === 'calendar' ? (
        renderCalendarGrid()
      ) : viewMode === 'rules' ? (
        /* Rules Management List */
        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          {rules.length === 0 ? (
            <div className="md:col-span-2 ledger-panel p-10 text-center">
              <p className="font-serif text-base font-medium text-ink">
                Nenhuma regra recorrente cadastrada
              </p>
            </div>
          ) : (
            rules.map((r) => (
              <div
                key={r.id}
                className={`ledger-panel p-4 flex items-center justify-between gap-4 ${
                  !r.is_active ? 'opacity-55' : ''
                }`}
              >
                <div className="flex items-center gap-3 min-w-0">
                  <CategoryMark
                    name={r.category?.icon || 'Repeat'}
                    color={r.category?.color || '#8A867E'}
                  />
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <h4 className="text-xs sm:text-sm font-semibold text-ink truncate">
                        {r.title}
                      </h4>
                      {!r.is_active && (
                        <span className="stamp border-line bg-subtle text-ink-muted">
                          PAUSADO
                        </span>
                      )}
                    </div>
                    <p className="text-[11px] text-ink-secondary mt-0.5 truncate">
                      {FREQ_LABELS[r.frequency] || r.frequency} · Dia {r.day_of_month || 15} ·{' '}
                      {KIND_LABELS[r.kind] || r.kind}
                    </p>
                    <p className="font-mono text-[11px] font-medium text-ink-muted tabular-nums mt-0.5">
                      {formatCurrency(r.amount)}/ocorrência · {formatCurrency(r.annualized_amount)}/ano
                    </p>
                  </div>
                </div>

                <div className="flex items-center gap-1 flex-shrink-0">
                  <button
                    type="button"
                    onClick={() => handleToggleRuleActive(r)}
                    title={r.is_active ? 'Pausar recorrência' : 'Retomar recorrência'}
                    className="p-1.5 rounded-[4px] text-ink-muted hover:text-ink hover:bg-subtle transition-colors"
                  >
                    {r.is_active ? (
                      <PauseCircle className="w-4 h-4" />
                    ) : (
                      <PlayCircle className="w-4 h-4 text-ledger" />
                    )}
                  </button>
                  <button
                    type="button"
                    onClick={() => onEditRecurrence(r)}
                    title="Editar"
                    className="p-1.5 rounded-[4px] text-ink-muted hover:text-ink hover:bg-subtle transition-colors"
                  >
                    <Edit3 className="w-4 h-4" />
                  </button>
                  <button
                    type="button"
                    onClick={() => handleDeleteRule(r)}
                    title="Excluir"
                    className="p-1.5 rounded-[4px] text-ink-muted hover:text-danger hover:bg-danger-soft transition-colors"
                  >
                    <Trash2 className="w-4 h-4" />
                  </button>
                </div>
              </div>
            ))
          )}
        </div>
      ) : filteredOccurrences.length === 0 ? (
        /* Empty State */
        <div className="ledger-panel p-12 text-center space-y-3">
          <div className="w-10 h-10 rounded-md bg-subtle border border-line text-ink-secondary flex items-center justify-center mx-auto">
            <Repeat className="w-5 h-5" />
          </div>
          <h3 className="font-serif text-lg font-medium text-ink">
            Nenhum compromisso programado nesta visão
          </h3>
          <p className="text-xs text-ink-muted max-w-md mx-auto leading-relaxed">
            Cadastre seus pagamentos com data certa — como enviar R$ 100 todo dia 15, aluguel, internet ou assinaturas — para que o livro-razão reserve esse valor automaticamente.
          </p>
          <button
            type="button"
            onClick={() => onOpenNewRecurrence(null)}
            className="btn-ink"
          >
            <Plus className="w-3.5 h-3.5" />
            <span>Criar Primeiro Compromisso Fixo</span>
          </button>
        </div>
      ) : (
        /* Timeline / Chronological Ledger Strip */
        <div className="ledger-strip divide-y divide-line">
          {filteredOccurrences.map((occ) => {
            const isExpense = occ.type === 'EXPENSE';
            const isPaid = occ.status === 'PAID';
            const isSkipped = occ.status === 'SKIPPED';
            const isOverdue = occ.status === 'OVERDUE';
            const isDueSoon = occ.status === 'DUE_SOON';
            const dayNum = occ.due_date.split('-')[2];
            const displayAmount = annualizedView
              ? occ.annualized_amount
              : occ.actual_amount ?? occ.expected_amount;

            return (
              <div
                key={`${occ.recurring_id}-${occ.period}`}
                className={`p-4 flex flex-col sm:flex-row sm:items-center justify-between gap-4 transition-colors ${
                  isSkipped
                    ? 'opacity-55 bg-subtle/20'
                    : isPaid
                    ? 'bg-subtle/20'
                    : 'hover:bg-subtle/40'
                }`}
              >
                {/* Left: Day Stamp + Category Mark + Info */}
                <div className="flex items-center gap-3 min-w-0">
                  <div className="w-12 h-11 rounded-[4px] bg-subtle border border-line flex flex-col items-center justify-center flex-shrink-0 font-mono">
                    <span className="text-[8px] uppercase tracking-wider text-ink-muted leading-none">
                      DIA
                    </span>
                    <span className="text-sm font-semibold tabular-nums text-ink leading-tight mt-0.5">
                      {dayNum}
                    </span>
                  </div>

                  <CategoryMark
                    name={occ.category_icon || 'Repeat'}
                    color={occ.category_color || '#8A867E'}
                  />

                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-2">
                      <h4
                        className={`text-xs sm:text-sm font-semibold truncate ${
                          isPaid ? 'line-through text-ink-muted' : 'text-ink'
                        }`}
                      >
                        {occ.title}
                      </h4>

                      {isPaid && (
                        <span className="stamp border-ledger/40 bg-ledger-soft text-ledger">
                          <CheckCircle2 className="w-3 h-3" /> PAGO {formatDateBR(occ.paid_date)}
                        </span>
                      )}
                      {isOverdue && (
                        <span className="stamp border-danger/40 bg-danger-soft text-danger">
                          <AlertTriangle className="w-3 h-3" /> VENCIDO ({Math.abs(occ.days_until_due)}D)
                        </span>
                      )}
                      {isDueSoon && (
                        <span className="stamp border-warn/40 bg-warn-soft text-warn">
                          <Clock className="w-3 h-3" />{' '}
                          {occ.days_until_due === 0 ? 'VENCE HOJE' : `VENCE EM ${occ.days_until_due}D`}
                        </span>
                      )}
                      {occ.status === 'UPCOMING' && (
                        <span className="stamp border-line bg-subtle text-ink-secondary">
                          PROGRAMADO ({formatDateBR(occ.due_date)})
                        </span>
                      )}
                      {isSkipped && (
                        <span className="stamp border-line bg-subtle text-ink-muted">
                          PULADO
                        </span>
                      )}
                      {occ.installment_label && (
                        <span className="stamp border-line-strong bg-surface text-ink">
                          {occ.installment_label}
                        </span>
                      )}
                    </div>

                    <div className="flex flex-wrap items-center gap-1.5 text-[11px] text-ink-muted mt-1">
                      <span>{occ.category_name}</span>
                      <span>·</span>
                      <span>{KIND_LABELS[occ.kind] || occ.kind}</span>
                      <span>·</span>
                      <span className="font-mono text-[10px] uppercase">{occ.payment_method}</span>
                    </div>
                  </div>
                </div>

                {/* Right: Amount + Action Buttons */}
                <div className="flex items-center justify-between sm:justify-end gap-4 pt-2 sm:pt-0 border-t sm:border-t-0 border-line">
                  <div className="text-left sm:text-right">
                    <p
                      className={`font-mono text-sm font-semibold tabular-nums ${
                        !isExpense
                          ? 'text-ledger'
                          : isOverdue
                          ? 'text-danger'
                          : 'text-ink'
                      }`}
                    >
                      {isExpense ? '-' : '+'}
                      {formatCurrency(displayAmount)}
                      {annualizedView && (
                        <span className="text-[10px] font-normal text-ink-muted">/ano</span>
                      )}
                    </p>
                    {!annualizedView && (
                      <span className="font-mono text-[10px] text-ink-muted tabular-nums block">
                        Anual: {formatCurrency(occ.annualized_amount)}
                      </span>
                    )}
                  </div>

                  <div className="flex items-center gap-1.5">
                    {!isPaid && !isSkipped && (
                      <>
                        <button
                          type="button"
                          disabled={confirmingId === `${occ.recurring_id}-${occ.period}`}
                          onClick={() => handleConfirmPayment(occ)}
                          className="btn-ink h-7 px-2.5 text-[11px]"
                          title="Confirmar e lançar no livro-razão"
                        >
                          <CheckCircle2 className="w-3 h-3" />
                          <span>{isExpense ? 'Confirmar' : 'Recebido'}</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => handleSkipOccurrence(occ)}
                          title="Pular este mês sem apagar a recorrência"
                          className="btn-hairline h-7 px-2"
                        >
                          <SkipForward className="w-3.5 h-3.5 text-ink-secondary" />
                        </button>
                      </>
                    )}

                    {isSkipped && (
                      <button
                        type="button"
                        onClick={() => handleUnskipOccurrence(occ)}
                        className="btn-hairline h-7 px-2.5 text-[11px]"
                      >
                        <RotateCcw className="w-3 h-3" />
                        <span>Reativar</span>
                      </button>
                    )}

                    <button
                      type="button"
                      onClick={() => {
                        const ruleObj = rules.find((ru) => ru.id === occ.recurring_id);
                        if (ruleObj) onEditRecurrence(ruleObj);
                      }}
                      title="Editar programação recorrente"
                      className="btn-hairline h-7 px-2"
                    >
                      <Edit3 className="w-3.5 h-3.5 text-ink-secondary" />
                    </button>
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

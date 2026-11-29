import React from 'react';
import { formatCurrency, formatPercent } from '../utils/formatters';
import { ArrowRight, TrendingUp, TrendingDown } from 'lucide-react';

export default function SummaryCards({ data, onNavigateTab, onAutoCategorize }) {
  if (!data) return null;

  const isNetPositive = data.month_net >= 0;
  const isSafePositive = (data.safe_to_spend ?? data.month_net) >= 0;
  const isProjectedPositive = (data.projected_month_net ?? data.month_net) >= 0;

  const r50 = data.rule_50_30_20 || {
    essential_amount: data.essential_expense_total || 0,
    essential_pct: 0,
    lifestyle_amount: data.lifestyle_expense_total || 0,
    lifestyle_pct: 0,
    savings_amount: Math.max(0, data.month_net || 0),
    savings_pct: Math.max(0, data.savings_rate || 0),
  };

  const totalPctSum =
    Math.max(0, r50.essential_pct || 0) +
    Math.max(0, r50.lifestyle_pct || 0) +
    Math.max(0, r50.savings_pct || 0);
  const pctScale = totalPctSum > 100 ? 100 / totalPctSum : 1;

  return (
    <div className="space-y-4">
      {/* Uncategorized Exception Bar */}
      {data.uncategorized_count > 0 && (
        <div className="border border-warn/40 bg-warn-soft rounded-md px-4 py-2.5 flex flex-col sm:flex-row sm:items-center justify-between gap-3">
          <div className="flex items-center gap-2.5 text-xs text-ink">
            <span className="stamp border-warn/40 bg-surface text-warn">
              PENDÊNCIA · {data.uncategorized_count}
            </span>
            <span className="text-ink-secondary">
              <strong className="text-ink font-semibold">{data.uncategorized_count} lançamento(s)</strong> sem categoria atribuída no livro-razão.
            </span>
          </div>

          <div className="flex items-center gap-2 flex-shrink-0">
            {onAutoCategorize && (
              <button type="button" onClick={onAutoCategorize} className="btn-ink h-7 px-3">
                Classificar por Histórico
              </button>
            )}
            {onNavigateTab && (
              <button
                type="button"
                onClick={() => onNavigateTab('transactions', { uncategorized: true })}
                className="btn-hairline h-7 px-3"
              >
                <span>Revisar Linhas</span>
                <ArrowRight className="w-3 h-3" />
              </button>
            )}
          </div>
        </div>
      )}

      {/* Swiss 4-Cell Verdict Strip */}
      <div className="ledger-strip grid grid-cols-1 md:grid-cols-2 lg:grid-cols-12">
        {/* Cell 1: Hero Verdict (Safe-to-Spend) */}
        <div className="lg:col-span-4 p-5 flex flex-col justify-between border-b lg:border-b-0 md:border-r border-line">
          <div>
            <div className="flex items-center justify-between">
              <span className="ledger-label">01 / LIVRE PARA GASTAR (MÊS)</span>
              {!isSafePositive && (
                <span className="stamp border-danger/40 bg-danger-soft text-danger">
                  DÉFICIT
                </span>
              )}
            </div>

            <div className="mt-2.5">
              <h3
                className={`font-mono text-2xl sm:text-[28px] font-semibold tracking-tight tabular-nums leading-tight ${
                  isSafePositive ? 'text-ink' : 'text-danger'
                }`}
              >
                {formatCurrency(data.safe_to_spend ?? data.month_net)}
              </h3>
              <p className="mt-1.5 text-xs text-ink-secondary leading-snug">
                {data.pending_recurring_expenses > 0 ? (
                  <>
                    Já descontando{' '}
                    <span className="font-mono font-semibold text-ink tabular-nums">
                      {formatCurrency(data.pending_recurring_expenses)}
                    </span>{' '}
                    de fixos pendentes
                  </>
                ) : (
                  'Disponível após compromissos programados do mês'
                )}
              </p>
            </div>
          </div>

          <div className="mt-4 pt-3 border-t border-line flex items-center justify-between text-[11px]">
            <span className="font-mono text-[10px] uppercase tracking-wider text-ink-muted">
              Saldo em Conta
            </span>
            <strong className="font-mono font-semibold text-ink tabular-nums">
              {formatCurrency(data.total_balance)}
            </strong>
          </div>
        </div>

        {/* Cell 2: Inflows */}
        <div className="lg:col-span-3 p-5 flex flex-col justify-between border-b lg:border-b-0 lg:border-r border-line">
          <div>
            <div className="flex items-center justify-between gap-2">
              <span className="ledger-label">02 / ENTRADAS</span>
              {data.income_delta_pct !== null && data.income_delta_pct !== undefined && (
                <span
                  className={`stamp tabular-nums ${
                    data.income_delta_pct >= 0
                      ? 'border-ledger/40 bg-ledger-soft text-ledger'
                      : 'border-danger/40 bg-danger-soft text-danger'
                  }`}
                  title="Variação vs mês anterior"
                >
                  {data.income_delta_pct >= 0 ? (
                    <TrendingUp className="w-2.5 h-2.5" />
                  ) : (
                    <TrendingDown className="w-2.5 h-2.5" />
                  )}
                  {data.income_delta_pct > 0 ? '+' : ''}
                  {data.income_delta_pct}%
                </span>
              )}
            </div>

            <div className="mt-2.5">
              <h3 className="font-mono text-2xl font-semibold tracking-tight tabular-nums text-ledger leading-tight">
                +{formatCurrency(data.month_income)}
              </h3>

              <div className="mt-2 flex flex-wrap items-center gap-x-2 gap-y-1 font-mono text-[10px] text-ink-secondary tabular-nums">
                {data.income_breakdown?.salary > 0 && (
                  <span>SAL {formatCurrency(data.income_breakdown.salary)}</span>
                )}
                {data.income_breakdown?.advance > 0 && (
                  <span>· ADIANT {formatCurrency(data.income_breakdown.advance)}</span>
                )}
                {data.income_breakdown?.extra > 0 && (
                  <span>· EXTRA {formatCurrency(data.income_breakdown.extra)}</span>
                )}
                {!(
                  data.income_breakdown?.salary > 0 ||
                  data.income_breakdown?.advance > 0 ||
                  data.income_breakdown?.extra > 0
                ) && <span className="text-ink-muted">Sem desdobramento no mês</span>}
              </div>
            </div>
          </div>

          <div className="mt-4 pt-3 border-t border-line flex items-center justify-between text-[11px]">
            <span className="font-mono text-[10px] uppercase tracking-wider text-ink-muted">
              Fixo a Receber
            </span>
            <strong className="font-mono font-medium text-ledger tabular-nums">
              +{formatCurrency(data.pending_recurring_income || 0)}
            </strong>
          </div>
        </div>

        {/* Cell 3: Outflows */}
        <div className="lg:col-span-3 p-5 flex flex-col justify-between border-b md:border-b-0 md:border-r border-line">
          <div>
            <div className="flex items-center justify-between gap-2">
              <span className="ledger-label">03 / SAÍDAS REALIZADAS</span>
              {data.expense_delta_pct !== null && data.expense_delta_pct !== undefined && (
                <span
                  className={`stamp tabular-nums ${
                    data.expense_delta_pct <= 0
                      ? 'border-ledger/40 bg-ledger-soft text-ledger'
                      : 'border-warn/40 bg-warn-soft text-warn'
                  }`}
                  title="Variação de gastos vs mês anterior"
                >
                  {data.expense_delta_pct > 0 ? (
                    <TrendingUp className="w-2.5 h-2.5" />
                  ) : (
                    <TrendingDown className="w-2.5 h-2.5" />
                  )}
                  {data.expense_delta_pct > 0 ? '+' : ''}
                  {data.expense_delta_pct}%
                </span>
              )}
            </div>

            <div className="mt-2.5">
              <h3 className="font-mono text-2xl font-semibold tracking-tight tabular-nums text-ink leading-tight">
                -{formatCurrency(data.month_expense)}
              </h3>

              <div className="mt-2 flex flex-wrap items-center gap-x-2 gap-y-1 font-mono text-[10px] text-ink-secondary tabular-nums">
                <span>ESSENCIAL {formatCurrency(data.essential_expense_total)}</span>
                <span>·</span>
                <span>LIVRE {formatCurrency(data.lifestyle_expense_total)}</span>
              </div>
            </div>
          </div>

          <div className="mt-4 pt-3 border-t border-line flex items-center justify-between text-[11px]">
            <span className="font-mono text-[10px] uppercase tracking-wider text-ink-muted">
              Rigidez Fixa
            </span>
            <strong className="font-mono font-semibold text-ink tabular-nums">
              {formatPercent(data.fixed_commitment_rate || 0)}
            </strong>
          </div>
        </div>

        {/* Cell 4: Net & Closing */}
        <div className="lg:col-span-2 p-5 flex flex-col justify-between">
          <div>
            <span className="ledger-label block">04 / BALANÇO</span>

            <div className="mt-2.5 space-y-1.5">
              <h3
                className={`font-mono text-xl font-semibold tracking-tight tabular-nums leading-tight ${
                  isNetPositive ? 'text-ledger' : 'text-danger'
                }`}
              >
                {isNetPositive ? '+' : ''}
                {formatCurrency(data.month_net)}
              </h3>
              <div>
                <span
                  className={`stamp tabular-nums ${
                    isNetPositive
                      ? 'border-ledger/40 bg-ledger-soft text-ledger'
                      : 'border-danger/40 bg-danger-soft text-danger'
                  }`}
                >
                  {formatPercent(data.savings_rate)} POUPADO
                </span>
              </div>
              <p className="text-[11px] text-ink-muted">
                {isNetPositive ? 'Superávit parcial' : 'Saídas acima da renda'}
              </p>
            </div>
          </div>

          <div className="mt-4 pt-3 border-t border-line flex items-center justify-between text-[11px]">
            <span className="font-mono text-[10px] uppercase tracking-wider text-ink-muted">
              Projeção Fim
            </span>
            <strong
              className={`font-mono font-semibold tabular-nums ${
                isProjectedPositive ? 'text-ledger' : 'text-danger'
              }`}
            >
              {isProjectedPositive ? '+' : ''}
              {formatCurrency(data.projected_month_net ?? data.month_net)}
            </strong>
          </div>
        </div>
      </div>

      {/* 50 / 30 / 20 Allocation Ruler */}
      {(data.month_income > 0 || data.month_expense > 0) && (
        <div className="ledger-panel px-5 py-3.5">
          <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-2 mb-3">
            <span className="ledger-label">
              ALOCAÇÃO DE RENDA · REGRA 50 / 30 / 20
            </span>

            <div className="flex flex-wrap items-center gap-4 font-mono text-[11px] tabular-nums">
              <span className="inline-flex items-center gap-1.5">
                <span className="w-2 h-2 rounded-[2px] bg-ink" />
                <span className="text-ink-muted">ESSENCIAL</span>
                <strong className="text-ink">{r50.essential_pct}%</strong>
              </span>
              <span className="inline-flex items-center gap-1.5">
                <span className="w-2 h-2 rounded-[2px] bg-warn" />
                <span className="text-ink-muted">ESTILO DE VIDA</span>
                <strong className="text-ink">{r50.lifestyle_pct}%</strong>
              </span>
              <span className="inline-flex items-center gap-1.5">
                <span className="w-2 h-2 rounded-[2px] bg-ledger" />
                <span className="text-ink-muted">POUPANÇA</span>
                <strong className="text-ledger">{r50.savings_pct}%</strong>
              </span>
            </div>
          </div>

          <div className="relative pt-1">
            <div className="w-full h-2 rounded-[2px] bg-subtle overflow-hidden flex">
              <div
                className="h-full bg-ink transition-all duration-300"
                style={{ width: `${Math.max(0, (r50.essential_pct || 0) * pctScale)}%` }}
                title={`Essenciais: ${formatCurrency(r50.essential_amount)} (${r50.essential_pct}%)`}
              />
              <div
                className="h-full bg-warn transition-all duration-300"
                style={{ width: `${Math.max(0, (r50.lifestyle_pct || 0) * pctScale)}%` }}
                title={`Estilo de Vida: ${formatCurrency(r50.lifestyle_amount)} (${r50.lifestyle_pct}%)`}
              />
              <div
                className="h-full bg-ledger transition-all duration-300"
                style={{ width: `${Math.max(0, (r50.savings_pct || 0) * pctScale)}%` }}
                title={`Poupança: ${formatCurrency(r50.savings_amount)} (${r50.savings_pct}%)`}
              />
            </div>

            {/* Reference Tick Marks at 50% and 80% */}
            <div className="relative h-4 mt-1 font-mono text-[9px] text-ink-muted select-none">
              <span className="absolute left-0 top-0">0%</span>
              <span
                className="absolute left-[50%] -translate-x-1/2 top-0 flex flex-col items-center"
                title="Referência ideal: até 50% essenciais"
              >
                <span className="w-px h-1.5 bg-line-strong -mt-1.5 mb-0.5" />
                50%
              </span>
              <span
                className="absolute left-[80%] -translate-x-1/2 top-0 flex flex-col items-center"
                title="Referência ideal: 50% + 30% estilo de vida = 80%"
              >
                <span className="w-px h-1.5 bg-line-strong -mt-1.5 mb-0.5" />
                80%
              </span>
              <span className="absolute right-0 top-0">100%</span>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

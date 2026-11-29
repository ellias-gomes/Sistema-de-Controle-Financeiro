import React, { useState, useEffect } from 'react';
import {
  ResponsiveContainer,
  AreaChart,
  Area,
  XAxis,
  YAxis,
  CartesianGrid,
  Tooltip as RechartsTooltip,
} from 'recharts';
import { Calendar, AlertTriangle } from 'lucide-react';
import { formatCurrency, formatPercent } from '../utils/formatters';
import { CategoryDot } from '../utils/categoryIcons';
import { api } from '../api';

export default function InflationModule() {
  const [annualRate, setAnnualRate] = useState(4.5);
  const [monthsAhead, setMonthsAhead] = useState(12);
  const [lookbackMonths, setLookbackMonths] = useState(3);
  const [includeDiscretionary, setIncludeDiscretionary] = useState(false);
  const [excludeCurrentMonth, setExcludeCurrentMonth] = useState(false);

  const [loading, setLoading] = useState(false);
  const [projectionData, setProjectionData] = useState(null);
  const [error, setError] = useState(null);

  const fetchProjection = async () => {
    try {
      setLoading(true);
      setError(null);
      const res = await api.getInflationProjection({
        annualRate,
        monthsAhead,
        lookbackMonths,
        includeDiscretionary,
        excludeCurrentMonth,
      });
      setProjectionData(res);
    } catch (err) {
      console.error(err);
      setError('Não foi possível calcular a projeção. Verifique a conexão com o servidor.');
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    fetchProjection();
  }, [annualRate, monthsAhead, lookbackMonths, includeDiscretionary, excludeCurrentMonth]);

  const presetRates = [3.5, 4.5, 5.5, 7.0];

  const CustomTooltip = ({ active, payload, label }) => {
    if (active && payload && payload.length) {
      return (
        <div className="bg-surface border border-line-strong rounded-md p-3 shadow-lg font-mono text-xs text-ink tabular-nums space-y-1">
          <p className="text-[10px] uppercase tracking-wider text-ink-muted border-b border-line pb-1 mb-1">
            {label}
          </p>
          {payload.map((entry, index) => (
            <div key={`item-${index}`} className="flex items-center justify-between gap-4">
              <span className="font-sans text-ink-secondary">{entry.name}</span>
              <span
                className={`font-semibold ${
                  entry.dataKey === 'projected_essential_cost' ? 'text-ledger' : 'text-ink'
                }`}
              >
                {formatCurrency(entry.value)}
              </span>
            </div>
          ))}
          {payload[0]?.payload?.inflation_impact > 0 && (
            <p className="text-warn font-semibold pt-1.5 mt-1.5 border-t border-line text-[11px]">
              IMPACTO INFLAÇÃO: +{formatCurrency(payload[0].payload.inflation_impact)}/mês
            </p>
          )}
        </div>
      );
    }
    return null;
  };

  const baselineCost = projectionData
    ? includeDiscretionary
      ? projectionData.baseline_total_avg
      : projectionData.baseline_essential_avg
    : 0;

  const finalMonthObj =
    projectionData?.projected_months?.[projectionData.projected_months.length - 1];
  const finalProjectedCost = finalMonthObj
    ? includeDiscretionary
      ? finalMonthObj.projected_total_cost
      : finalMonthObj.projected_essential_cost
    : 0;

  const totalMonthlyIncrease = finalProjectedCost - baselineCost;

  return (
    <div className="space-y-5">
      {error && (
        <div className="border border-danger/40 bg-danger-soft text-danger rounded-md px-4 py-3 text-xs flex items-center gap-2">
          <AlertTriangle className="w-4 h-4 flex-shrink-0" />
          <span>{error}</span>
        </div>
      )}

      {/* Top 3-Column Parameter Strip */}
      <div className="ledger-strip grid grid-cols-1 md:grid-cols-12">
        {/* Col 1: Scope & Annual Rate */}
        <div className="md:col-span-4 p-4 sm:p-5 border-b md:border-b-0 md:border-r border-line space-y-3">
          <div className="flex items-center justify-between gap-2">
            <span className="ledger-label">ESCOPO & TAXA ANUAL</span>
          </div>

          <div className="grid grid-cols-2 p-0.5 bg-subtle border border-line rounded-[6px]">
            <button
              type="button"
              onClick={() => setIncludeDiscretionary(false)}
              className={`h-7 rounded-[4px] text-xs font-medium transition-colors ${
                !includeDiscretionary
                  ? 'bg-surface text-ink border border-line shadow-sm font-semibold'
                  : 'text-ink-secondary hover:text-ink'
              }`}
            >
              Apenas Essenciais
            </button>
            <button
              type="button"
              onClick={() => setIncludeDiscretionary(true)}
              className={`h-7 rounded-[4px] text-xs font-medium transition-colors ${
                includeDiscretionary
                  ? 'bg-surface text-ink border border-line shadow-sm font-semibold'
                  : 'text-ink-secondary hover:text-ink'
              }`}
            >
              Custo Integral
            </button>
          </div>

          <div className="space-y-2">
            <div className="relative">
              <input
                type="number"
                step="0.1"
                min="0"
                max="50"
                value={annualRate}
                onChange={(e) => setAnnualRate(parseFloat(e.target.value) || 0)}
                className="ledger-input w-full pr-12 font-mono font-semibold tabular-nums"
              />
              <span className="absolute right-3 top-1/2 -translate-y-1/2 font-mono text-[11px] text-ink-muted">
                % a.a.
              </span>
            </div>

            <div className="flex items-center gap-1.5 flex-wrap">
              {presetRates.map((rate) => (
                <button
                  key={rate}
                  type="button"
                  onClick={() => setAnnualRate(rate)}
                  className={`font-mono text-[11px] px-2 py-0.5 rounded-[4px] border transition-colors ${
                    annualRate === rate
                      ? 'bg-ink text-ink-inverse border-ink font-semibold'
                      : 'bg-surface text-ink-secondary border-line hover:bg-subtle hover:text-ink'
                  }`}
                >
                  {rate}%
                </button>
              ))}
            </div>
          </div>
        </div>

        {/* Col 2: Horizon Slider */}
        <div className="md:col-span-4 p-4 sm:p-5 border-b md:border-b-0 md:border-r border-line flex flex-col justify-between space-y-3">
          <div className="flex items-center justify-between">
            <span className="ledger-label">HORIZONTE DA PROJEÇÃO</span>
            <span className="font-mono text-xs font-semibold text-ink tabular-nums">
              {monthsAhead} MESES
            </span>
          </div>

          <div className="space-y-2 my-auto">
            <input
              type="range"
              min="3"
              max="24"
              step="3"
              value={monthsAhead}
              onChange={(e) => setMonthsAhead(Number(e.target.value))}
              className="w-full h-1.5 bg-subtle rounded-[2px] appearance-none cursor-pointer accent-[var(--ink-primary)]"
            />
            <div className="flex justify-between font-mono text-[10px] text-ink-muted tabular-nums">
              <span>3m</span>
              <span>6m</span>
              <span>12m (1a)</span>
              <span>24m (2a)</span>
            </div>
          </div>

          <p className="text-[11px] text-ink-muted">
            Capitalização composta mensal equivalente à taxa anual definida.
          </p>
        </div>

        {/* Col 3: Historical Lookback */}
        <div className="md:col-span-4 p-4 sm:p-5 space-y-3 flex flex-col justify-between">
          <div className="space-y-2">
            <span className="ledger-label block">BASE HISTÓRICA REAL</span>
            <select
              value={lookbackMonths}
              onChange={(e) => setLookbackMonths(Number(e.target.value))}
              className="ledger-input w-full"
            >
              <option value={1}>Último mês registrado</option>
              <option value={3}>Média dos últimos 3 meses (Recomendado)</option>
              <option value={6}>Média dos últimos 6 meses</option>
              <option value={12}>Média dos últimos 12 meses</option>
              <option value={0}>Todo o histórico registrado</option>
            </select>

            <label className="flex items-center gap-2 cursor-pointer select-none text-xs text-ink-secondary hover:text-ink pt-0.5">
              <input
                type="checkbox"
                checked={excludeCurrentMonth}
                onChange={(e) => setExcludeCurrentMonth(e.target.checked)}
                className="rounded accent-[var(--ink-primary)] w-3.5 h-3.5"
              />
              <span>Excluir mês atual incompleto</span>
            </label>
          </div>

          {projectionData?.months_analyzed?.length > 0 && (
            <div className="pt-2.5 border-t border-line flex items-center gap-1.5 font-mono text-[10px] text-ink-muted">
              <Calendar className="w-3 h-3 flex-shrink-0" />
              <span className="truncate">
                ANALISADO ({projectionData.months_count}M): {projectionData.months_analyzed.join(', ')}
              </span>
            </div>
          )}
        </div>
      </div>

      {/* 4-Cell Swiss KPI Strip */}
      <div className="ledger-strip grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4">
        <div className="p-4 sm:p-5 border-b lg:border-b-0 sm:border-r border-line flex flex-col justify-between">
          <div>
            <span className="ledger-label block mb-2">01 / CUSTO MÉDIO ATUAL</span>
            <h3 className="font-mono text-2xl font-semibold text-ink tabular-nums">
              {formatCurrency(baselineCost)}
              <span className="text-xs font-normal text-ink-muted">/mês</span>
            </h3>
          </div>
          <p className="text-[11px] text-ink-muted mt-3 pt-2.5 border-t border-line">
            {includeDiscretionary ? 'Todas as despesas' : 'Apenas gastos essenciais'}
          </p>
        </div>

        <div className="p-4 sm:p-5 border-b lg:border-b-0 lg:border-r border-line flex flex-col justify-between">
          <div>
            <span className="ledger-label block mb-2">02 / PROJEÇÃO EM {monthsAhead}M</span>
            <h3 className="font-mono text-2xl font-semibold text-danger tabular-nums">
              {formatCurrency(finalProjectedCost)}
              <span className="text-xs font-normal text-ink-muted">/mês</span>
            </h3>
          </div>
          <p className="font-mono text-[11px] text-danger mt-3 pt-2.5 border-t border-line tabular-nums">
            +{formatCurrency(totalMonthlyIncrease)}/mês (+
            {formatPercent((totalMonthlyIncrease / (baselineCost || 1)) * 100)})
          </p>
        </div>

        <div className="p-4 sm:p-5 border-b sm:border-b-0 sm:border-r border-line flex flex-col justify-between">
          <div>
            <span className="ledger-label block mb-2">03 / INFLAÇÃO EFETIVA MENSAL</span>
            <h3 className="font-mono text-2xl font-semibold text-warn tabular-nums">
              {projectionData ? `${projectionData.monthly_effective_rate}%` : '0.0%'}
              <span className="text-xs font-normal text-ink-muted">/mês</span>
            </h3>
          </div>
          <p className="text-[11px] text-ink-muted mt-3 pt-2.5 border-t border-line tabular-nums">
            Equivalente composto a {annualRate}% a.a.
          </p>
        </div>

        <div className="p-4 sm:p-5 flex flex-col justify-between">
          <div>
            <span className="ledger-label block mb-2">04 / DESEMBOLSO EXTRA ({monthsAhead}M)</span>
            <h3 className="font-mono text-2xl font-semibold text-ink tabular-nums">
              +{formatCurrency(projectionData?.total_extra_cost_period || 0)}
            </h3>
          </div>
          <p className="text-[11px] text-ink-muted mt-3 pt-2.5 border-t border-line">
            Custo adicional acumulado no horizonte
          </p>
        </div>
      </div>

      {/* Projection AreaChart */}
      <div className="ledger-panel p-5">
        <div className="flex flex-col sm:flex-row sm:items-end justify-between gap-2 mb-4">
          <div>
            <span className="ledger-label block">PROJEÇÃO COMPOSTA</span>
            <h3 className="font-serif text-lg font-medium text-ink leading-tight mt-0.5">
              Curva de Custo de Vida Projetada
            </h3>
          </div>

          <div className="flex items-center gap-4 font-mono text-[11px] text-ink-secondary">
            <span className="inline-flex items-center gap-1.5">
              <span
                className="w-2.5 h-2.5 rounded-[2px]"
                style={{ backgroundColor: 'var(--accent-ledger)' }}
              />
              <span>Custo Essencial</span>
            </span>
            {includeDiscretionary && (
              <span className="inline-flex items-center gap-1.5">
                <span
                  className="w-2.5 h-2.5 rounded-[2px]"
                  style={{ backgroundColor: 'var(--ink-primary)' }}
                />
                <span>Custo Total</span>
              </span>
            )}
          </div>
        </div>

        <div className="h-72 w-full">
          {projectionData?.projected_months?.length > 0 ? (
            <ResponsiveContainer width="100%" height="100%">
              <AreaChart
                data={projectionData.projected_months}
                margin={{ top: 10, right: 10, left: -10, bottom: 0 }}
              >
                <CartesianGrid
                  strokeDasharray="2 2"
                  vertical={false}
                  stroke="var(--border-hairline)"
                />
                <XAxis
                  dataKey="month_label"
                  tick={{ fill: 'var(--ink-muted)', fontSize: 11, fontFamily: 'JetBrains Mono' }}
                  axisLine={false}
                  tickLine={false}
                />
                <YAxis
                  tick={{ fill: 'var(--ink-muted)', fontSize: 11, fontFamily: 'JetBrains Mono' }}
                  axisLine={false}
                  tickLine={false}
                  tickFormatter={(val) =>
                    `R$${val >= 1000 ? `${(val / 1000).toFixed(1)}k` : val}`
                  }
                />
                <RechartsTooltip content={<CustomTooltip />} />
                <Area
                  type="monotone"
                  dataKey="projected_essential_cost"
                  name="Custo Essencial"
                  stroke="var(--accent-ledger)"
                  strokeWidth={2}
                  fill="var(--accent-ledger)"
                  fillOpacity={0.12}
                />
                {includeDiscretionary && (
                  <Area
                    type="monotone"
                    dataKey="projected_total_cost"
                    name="Custo Total"
                    stroke="var(--ink-primary)"
                    strokeWidth={2}
                    fill="var(--ink-primary)"
                    fillOpacity={0.10}
                  />
                )}
              </AreaChart>
            </ResponsiveContainer>
          ) : (
            <div className="h-full flex items-center justify-center font-mono text-xs text-ink-muted">
              {loading ? 'Calculando projeções...' : 'Nenhum dado disponível'}
            </div>
          )}
        </div>
      </div>

      {/* Category Impact Ledger Table */}
      <div className="ledger-strip">
        <div className="px-5 py-4 border-b border-line flex flex-col sm:flex-row sm:items-center justify-between gap-1">
          <div>
            <span className="ledger-label block">DESAGREGAÇÃO POR RUBRICA</span>
            <h3 className="font-serif text-lg font-medium text-ink mt-0.5">
              Impacto da Inflação por Categoria
            </h3>
          </div>
          <span className="font-mono text-[10px] text-ink-muted uppercase tracking-wider">
            Base: {projectionData?.months_count || 1}{' '}
            {projectionData?.months_count === 1 ? 'mês' : 'meses'} → +{monthsAhead}m
          </span>
        </div>

        <div className="overflow-x-auto">
          <table className="w-full text-left border-collapse">
            <thead>
              <tr className="border-b border-line bg-subtle font-mono text-[10px] font-medium text-ink-muted uppercase tracking-[0.12em]">
                <th className="py-2.5 px-4">Categoria</th>
                <th className="py-2.5 px-4">Classificação</th>
                {projectionData?.months_count > 1 && (
                  <th className="py-2.5 px-4 text-right">
                    Total Período ({projectionData.months_count}m)
                  </th>
                )}
                <th className="py-2.5 px-4 text-right">Média Mensal</th>
                <th className="py-2.5 px-4 text-right">Projeção ({monthsAhead}m)</th>
                <th className="py-2.5 px-4 text-right">Variação Estimada</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-line text-xs">
              {projectionData?.categories_projections?.map((cat, idx) => (
                <tr key={idx} className="hover:bg-subtle/60 transition-colors">
                  <td className="py-3 px-4 font-medium text-ink">
                    <div className="flex items-center gap-2">
                      <CategoryDot color={cat.color} />
                      <span>{cat.category_name}</span>
                    </div>
                  </td>
                  <td className="py-3 px-4">
                    {cat.is_essential ? (
                      <span className="stamp border-line bg-subtle text-ink">ESSENCIAL</span>
                    ) : (
                      <span className="font-mono text-[10px] uppercase text-ink-muted">
                        Estilo de Vida
                      </span>
                    )}
                  </td>
                  {projectionData?.months_count > 1 && (
                    <td className="py-3 px-4 text-right font-mono text-ink-secondary tabular-nums">
                      {formatCurrency(cat.total_period_amount || 0)}
                    </td>
                  )}
                  <td className="py-3 px-4 text-right font-mono text-ink tabular-nums">
                    {formatCurrency(cat.baseline_average)}
                    <span className="text-[10px] text-ink-muted">/mês</span>
                  </td>
                  <td className="py-3 px-4 text-right font-mono font-semibold text-ink tabular-nums">
                    {formatCurrency(cat.projected_final_cost)}
                  </td>
                  <td className="py-3 px-4 text-right font-mono font-semibold text-danger tabular-nums">
                    +{formatCurrency(cat.increase_amount)} (+{cat.increase_percentage}%)
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
}

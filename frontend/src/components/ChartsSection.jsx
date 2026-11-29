import React from 'react';
import {
  PieChart,
  Pie,
  Cell,
  ResponsiveContainer,
  Tooltip as RechartsTooltip,
  BarChart,
  Bar,
  XAxis,
  YAxis,
  CartesianGrid,
} from 'recharts';
import { formatCurrency, formatShortDateBR } from '../utils/formatters';
import { CategoryDot } from '../utils/categoryIcons';
import { CheckCircle2, Clock, AlertTriangle, Plus, ArrowRight } from 'lucide-react';

export default function ChartsSection({
  data,
  onSelectTab,
  onEditTransaction,
  onConfirmRecurrence,
  onOpenNewRecurrence,
}) {
  if (!data) return null;

  const categoryData = data.categories_breakdown || [];
  const trendData = data.monthly_trend || [];
  const hasTrendValues = trendData.some((d) => (d.income || 0) > 0 || (d.expense || 0) > 0);
  const recentTransactions = data.recent_transactions || [];
  const upcomingRecurrences = data.upcoming_recurrences || [];

  const CustomPieTooltip = ({ active, payload }) => {
    if (active && payload && payload.length) {
      const item = payload[0].payload;
      return (
        <div className="bg-surface border border-line-strong rounded-md p-3 shadow-lg font-mono text-xs text-ink tabular-nums">
          <div className="flex items-center gap-1.5 mb-1">
            <CategoryDot color={item.color} />
            <span className="font-sans font-semibold text-ink">{item.category_name}</span>
          </div>
          <p className="font-semibold text-ink">{formatCurrency(item.total_amount)}</p>
          <p className="text-[11px] text-ink-muted">{item.percentage}% do total</p>
        </div>
      );
    }
    return null;
  };

  const CustomBarTooltip = ({ active, payload, label }) => {
    if (active && payload && payload.length) {
      return (
        <div className="bg-surface border border-line-strong rounded-md p-3 shadow-lg font-mono text-xs text-ink tabular-nums space-y-1">
          <p className="text-[10px] uppercase tracking-wider text-ink-muted border-b border-line pb-1 mb-1">
            {label}
          </p>
          {payload.map((entry, index) => (
            <div key={`item-${index}`} className="flex items-center justify-between gap-4">
              <span className="text-ink-secondary font-sans">{entry.name}</span>
              <span
                className={`font-semibold ${
                  entry.dataKey === 'income' ? 'text-ledger' : 'text-ink'
                }`}
              >
                {formatCurrency(entry.value)}
              </span>
            </div>
          ))}
        </div>
      );
    }
    return null;
  };

  return (
    <div className="space-y-5">
      <div className="grid grid-cols-1 lg:grid-cols-12 gap-5">
        {/* Cashflow Bar Chart - 7 cols */}
        <div className="lg:col-span-7 ledger-panel p-5 flex flex-col justify-between">
          <div className="flex flex-col sm:flex-row sm:items-end justify-between gap-2 mb-4">
            <div>
              <span className="ledger-label block">HISTÓRICO SEMESTRAL</span>
              <h3 className="font-serif text-lg font-medium text-ink leading-tight mt-0.5">
                Fluxo de Caixa Mensal
              </h3>
            </div>

            <div className="flex items-center gap-4 font-mono text-[11px] text-ink-secondary">
              <span className="inline-flex items-center gap-1.5">
                <span
                  className="w-2.5 h-2.5 rounded-[2px]"
                  style={{ backgroundColor: 'var(--accent-ledger)' }}
                />
                <span>Entradas</span>
              </span>
              <span className="inline-flex items-center gap-1.5">
                <span
                  className="w-2.5 h-2.5 rounded-[2px]"
                  style={{ backgroundColor: 'var(--ink-muted)', opacity: 0.6 }}
                />
                <span>Saídas</span>
              </span>
            </div>
          </div>

          <div className="h-64 sm:h-72 w-full">
            {hasTrendValues ? (
              <ResponsiveContainer width="100%" height="100%">
                <BarChart data={trendData} margin={{ top: 8, right: 8, left: -12, bottom: 0 }}>
                  <CartesianGrid
                    strokeDasharray="2 2"
                    vertical={false}
                    stroke="var(--border-hairline)"
                  />
                  <XAxis
                    dataKey="month"
                    tick={{ fill: 'var(--ink-muted)', fontSize: 11, fontFamily: 'JetBrains Mono' }}
                    axisLine={false}
                    tickLine={false}
                  />
                  <YAxis
                    tick={{ fill: 'var(--ink-muted)', fontSize: 11, fontFamily: 'JetBrains Mono' }}
                    axisLine={false}
                    tickLine={false}
                    tickFormatter={(val) =>
                      `R$${val >= 1000 ? `${(val / 1000).toFixed(0)}k` : val}`
                    }
                  />
                  <RechartsTooltip
                    content={<CustomBarTooltip />}
                    cursor={{ fill: 'var(--bg-subtle)', opacity: 0.5 }}
                  />
                  <Bar
                    dataKey="income"
                    name="Entradas"
                    fill="var(--accent-ledger)"
                    radius={[2, 2, 0, 0]}
                    maxBarSize={20}
                  />
                  <Bar
                    dataKey="expense"
                    name="Saídas"
                    fill="var(--ink-muted)"
                    fillOpacity={0.55}
                    radius={[2, 2, 0, 0]}
                    maxBarSize={20}
                  />
                </BarChart>
              </ResponsiveContainer>
            ) : (
              <div className="h-full flex items-center justify-center font-mono text-xs text-ink-muted">
                Nenhum dado histórico registrado
              </div>
            )}
          </div>
        </div>

        {/* Category Composition Donut - 5 cols */}
        <div className="lg:col-span-5 ledger-panel p-5 flex flex-col justify-between">
          <div>
            <span className="ledger-label block">DISTRIBUIÇÃO</span>
            <h3 className="font-serif text-lg font-medium text-ink leading-tight mt-0.5">
              Despesas por Categoria
            </h3>
          </div>

          <div className="h-48 w-full my-2 relative flex items-center justify-center">
            {categoryData.length > 0 ? (
              <>
                <ResponsiveContainer width="100%" height="100%">
                  <PieChart>
                    <RechartsTooltip content={<CustomPieTooltip />} />
                    <Pie
                      data={categoryData}
                      dataKey="total_amount"
                      nameKey="category_name"
                      cx="50%"
                      cy="50%"
                      innerRadius={60}
                      outerRadius={78}
                      paddingAngle={2}
                      stroke="none"
                    >
                      {categoryData.map((entry, index) => (
                        <Cell key={`cell-${index}`} fill={entry.color || '#6E6B65'} />
                      ))}
                    </Pie>
                  </PieChart>
                </ResponsiveContainer>
                <div className="absolute inset-0 flex flex-col items-center justify-center pointer-events-none">
                  <span className="ledger-label">TOTAL</span>
                  <span className="font-mono text-sm font-semibold tabular-nums text-ink mt-0.5">
                    {formatCurrency(data.month_expense)}
                  </span>
                </div>
              </>
            ) : (
              <div className="font-mono text-xs text-ink-muted text-center py-8">
                Nenhuma despesa registrada neste mês
              </div>
            )}
          </div>

          {/* Categories Breakdown List */}
          {categoryData.length > 0 && (
            <div className="max-h-36 overflow-y-auto divide-y divide-line border-t border-line mt-2">
              {categoryData.slice(0, 6).map((cat, idx) => (
                <div
                  key={idx}
                  className="py-2 flex items-center justify-between text-xs tabular-nums"
                >
                  <div className="flex items-center gap-2 min-w-0 pr-2">
                    <CategoryDot color={cat.color} />
                    <span className="truncate text-ink font-medium">{cat.category_name}</span>
                    {cat.is_essential && (
                      <span
                        className="font-mono text-[9px] uppercase tracking-wider text-ink-muted border border-line px-1 rounded-[2px] flex-shrink-0"
                        title="Despesa Essencial"
                      >
                        ESS
                      </span>
                    )}
                  </div>
                  <div className="flex items-center gap-3 flex-shrink-0 font-mono">
                    <span className="text-[11px] text-ink-muted">{cat.percentage}%</span>
                    <span className="text-xs font-semibold text-ink">
                      {formatCurrency(cat.total_amount)}
                    </span>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>

      {/* Bottom Row: Upcoming Recurrences (5 cols) + Recent Ledger (7 cols) */}
      <div className="grid grid-cols-1 lg:grid-cols-12 gap-5">
        {/* Upcoming Recurrings */}
        <div className="lg:col-span-5 ledger-panel flex flex-col justify-between overflow-hidden">
          <div>
            <div className="px-5 py-4 border-b border-line flex items-center justify-between gap-2">
              <div>
                <span className="ledger-label block">COMPROMISSOS DO MÊS</span>
                <h3 className="font-serif text-lg font-medium text-ink leading-tight mt-0.5">
                  Agenda de Compromissos
                </h3>
              </div>
              <button
                type="button"
                onClick={() => onSelectTab('recurrences')}
                className="inline-flex items-center gap-1 font-mono text-[11px] text-ink-secondary hover:text-ink transition-colors"
              >
                <span>Ver todos</span>
                <ArrowRight className="w-3 h-3" />
              </button>
            </div>

            {upcomingRecurrences.length > 0 ? (
              <div className="divide-y divide-line">
                {upcomingRecurrences.map((occ) => {
                  const dayStr = occ.due_date.split('-')[2];
                  const isPaid = occ.status === 'PAID';
                  const isOverdue = occ.status === 'OVERDUE';
                  const isDueSoon = occ.status === 'DUE_SOON';

                  return (
                    <div
                      key={`${occ.recurring_id}-${occ.period}`}
                      className={`px-5 py-3 flex items-center justify-between gap-3 transition-colors ${
                        isPaid ? 'opacity-65 bg-subtle/30' : 'hover:bg-subtle/50'
                      }`}
                    >
                      <div className="flex items-center gap-3 min-w-0">
                        <div className="w-10 h-9 rounded-[4px] bg-subtle border border-line flex flex-col items-center justify-center flex-shrink-0 font-mono">
                          <span className="text-[8px] uppercase tracking-wider text-ink-muted leading-none">
                            DIA
                          </span>
                          <span className="text-xs font-semibold tabular-nums text-ink leading-tight mt-0.5">
                            {dayStr}
                          </span>
                        </div>

                        <div className="min-w-0">
                          <p
                            className={`text-xs font-semibold truncate ${
                              isPaid ? 'line-through text-ink-muted' : 'text-ink'
                            }`}
                          >
                            {occ.title}
                          </p>
                          <div className="flex items-center gap-1.5 font-mono text-[10px] mt-0.5">
                            {isPaid ? (
                              <span className="text-ledger font-medium inline-flex items-center gap-1">
                                <CheckCircle2 className="w-3 h-3" /> PAGO
                              </span>
                            ) : isOverdue ? (
                              <span className="text-danger font-semibold inline-flex items-center gap-1">
                                <AlertTriangle className="w-3 h-3" /> VENCIDO
                              </span>
                            ) : isDueSoon ? (
                              <span className="text-warn font-semibold inline-flex items-center gap-1">
                                <Clock className="w-3 h-3" /> EM BREVE
                              </span>
                            ) : (
                              <span className="text-ink-muted truncate">{occ.category_name}</span>
                            )}
                          </div>
                        </div>
                      </div>

                      <div className="flex items-center gap-2.5 flex-shrink-0">
                        <span
                          className={`font-mono text-xs font-semibold tabular-nums ${
                            occ.type === 'INCOME'
                              ? 'text-ledger'
                              : isOverdue
                              ? 'text-danger'
                              : 'text-ink'
                          }`}
                        >
                          {occ.type === 'EXPENSE' ? '-' : '+'}
                          {formatCurrency(occ.expected_amount)}
                        </span>

                        {!isPaid && occ.status !== 'SKIPPED' && onConfirmRecurrence && (
                          <button
                            type="button"
                            onClick={() => onConfirmRecurrence(occ)}
                            title="Confirmar pagamento/recebimento agora"
                            className="btn-hairline h-7 px-2 text-[11px]"
                          >
                            Confirmar
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            ) : (
              <div className="py-10 px-5 text-center space-y-1.5">
                <p className="text-xs font-semibold text-ink">
                  Nenhum custo recorrente programado
                </p>
                <p className="text-xs text-ink-muted">
                  Cadastre compromissos com dia fixo, aluguel ou assinaturas.
                </p>
              </div>
            )}
          </div>

          {onOpenNewRecurrence && (
            <div className="p-3 border-t border-line bg-elevated/40">
              <button
                type="button"
                onClick={() => onOpenNewRecurrence(null)}
                className="btn-hairline w-full"
              >
                <Plus className="w-3.5 h-3.5" />
                <span>Programar Compromisso Fixo</span>
              </button>
            </div>
          )}
        </div>

        {/* Recent Ledger - 7 cols */}
        <div className="lg:col-span-7 ledger-panel overflow-hidden flex flex-col justify-between">
          <div>
            <div className="px-5 py-4 border-b border-line flex items-center justify-between gap-2">
              <div>
                <span className="ledger-label block">ÚLTIMAS MOVIMENTAÇÕES</span>
                <h3 className="font-serif text-lg font-medium text-ink leading-tight mt-0.5">
                  Últimos Lançamentos
                </h3>
              </div>
              <button
                type="button"
                onClick={() => onSelectTab('transactions')}
                className="inline-flex items-center gap-1 font-mono text-[11px] text-ink-secondary hover:text-ink transition-colors"
              >
                <span>Livro completo</span>
                <ArrowRight className="w-3 h-3" />
              </button>
            </div>

            <div className="divide-y divide-line">
              {recentTransactions.length > 0 ? (
                recentTransactions.map((tx) => {
                  const isIncome = tx.type === 'INCOME';
                  return (
                    <div
                      key={tx.id}
                      onClick={() => onEditTransaction && onEditTransaction(tx)}
                      className="px-5 py-3 flex items-center justify-between gap-3 hover:bg-subtle/60 transition-colors cursor-pointer"
                    >
                      <div className="flex items-center gap-3 min-w-0">
                        <span className="font-mono text-[11px] text-ink-muted w-12 flex-shrink-0 tabular-nums">
                          {formatShortDateBR(tx.date)}
                        </span>

                        <CategoryDot
                          color={tx.category?.color || (isIncome ? '#0F6A4B' : '#8A867E')}
                        />

                        <div className="min-w-0">
                          <div className="flex items-center gap-2 min-w-0">
                            <p className="text-xs font-semibold text-ink truncate">
                              {tx.description}
                            </p>
                            {tx.recurring_id && (
                              <span className="stamp border-line bg-subtle text-ink-muted flex-shrink-0">
                                FIXO
                              </span>
                            )}
                          </div>
                          <div className="flex items-center gap-2 text-[11px] text-ink-muted mt-0.5 truncate">
                            <span>{tx.category ? tx.category.name : 'Sem Categoria'}</span>
                            {tx.payment_method && (
                              <>
                                <span>·</span>
                                <span className="font-mono text-[10px] uppercase">
                                  {tx.payment_method}
                                </span>
                              </>
                            )}
                          </div>
                        </div>
                      </div>

                      <div className="text-right flex-shrink-0 ml-3 tabular-nums">
                        <p
                          className={`font-mono text-xs font-semibold ${
                            isIncome ? 'text-ledger' : 'text-ink'
                          }`}
                        >
                          {isIncome ? '+' : '-'}
                          {formatCurrency(tx.amount)}
                        </p>
                        {isIncome && tx.sub_type !== 'REGULAR' && (
                          <span className="font-mono text-[9px] uppercase tracking-wider text-ledger">
                            {tx.sub_type === 'SALARY'
                              ? 'Salário'
                              : tx.sub_type === 'ADVANCE'
                              ? 'Adiantamento'
                              : 'Extra'}
                          </span>
                        )}
                      </div>
                    </div>
                  );
                })
              ) : (
                <div className="py-12 px-5 text-center font-mono text-xs text-ink-muted">
                  Nenhuma movimentação registrada neste período.
                </div>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

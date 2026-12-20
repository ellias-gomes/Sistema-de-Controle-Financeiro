import React, { useState, useEffect } from 'react';
import {
  Plus,
  Search,
  Edit3,
  Trash2,
  X,
  Briefcase,
  TrendingUp,
  TrendingDown,
} from 'lucide-react';
import { formatCurrency, formatDateBR, formatPercent } from '../utils/formatters';
import { api } from '../api';
import { useUIFeedback } from './ToastProvider';
import InvestmentModal, { ASSET_CLASS_OPTIONS } from './InvestmentModal';

const CLASS_META = Object.fromEntries(ASSET_CLASS_OPTIONS.map((c) => [c.id, c]));

const OP_LABELS = {
  BUY: { label: 'APORTE', style: 'border-ledger/40 bg-ledger-soft text-ledger' },
  SELL: { label: 'RESGATE', style: 'border-line-strong bg-subtle text-ink' },
  DIVIDEND: { label: 'PROVENTO', style: 'border-warn/40 bg-warn-soft text-warn' },
};

export default function InvestmentsView() {
  const { toast, confirm } = useUIFeedback();

  const [items, setItems] = useState([]);
  const [summary, setSummary] = useState(null);
  const [loading, setLoading] = useState(true);
  const [filters, setFilters] = useState({
    search: '',
    asset_class: '',
    operation_type: '',
  });

  const [isModalOpen, setIsModalOpen] = useState(false);
  const [editingItem, setEditingItem] = useState(null);

  const loadData = async (activeFilters = filters) => {
    try {
      setLoading(true);
      const [listRes, summaryRes] = await Promise.all([
        api.getInvestments(activeFilters),
        api.getInvestmentsSummary(),
      ]);
      setItems(Array.isArray(listRes) ? listRes : []);
      setSummary(summaryRes || null);
    } catch (err) {
      console.error('Erro ao carregar investimentos:', err);
      toast.error(err.message || 'Erro ao carregar carteira de investimentos.');
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    loadData(filters);
  }, [filters.asset_class, filters.operation_type, filters.search]);

  const handleSave = async (payload, id) => {
    if (id) {
      await api.updateInvestment(id, payload);
      toast.success('Lançamento de investimento atualizado!');
    } else {
      await api.createInvestment(payload);
      toast.success('Investimento registrado e armazenado!');
    }
    await loadData(filters);
  };

  const handleDelete = async (id) => {
    const ok = await confirm({
      title: 'Excluir lançamento de investimento?',
      message: 'Esta ação removerá o registro permanentemente do histórico da carteira.',
      confirmLabel: 'Excluir',
      variant: 'danger',
    });
    if (!ok) return false;

    try {
      await api.deleteInvestment(id);
      toast.success('Lançamento de investimento excluído.');
      await loadData(filters);
      return true;
    } catch (err) {
      toast.error(err.message || 'Erro ao excluir investimento.');
      return false;
    }
  };

  const hasActiveFilters = Boolean(filters.search || filters.asset_class || filters.operation_type);
  const returnPositive = (summary?.total_return_amount || 0) >= 0;

  return (
    <div className="space-y-5">
      {/* Swiss 4-Cell Portfolio Verdict Strip */}
      <div className="ledger-strip grid grid-cols-1 md:grid-cols-2 lg:grid-cols-12">
        <div className="lg:col-span-4 p-5 flex flex-col justify-between border-b lg:border-b-0 md:border-r border-line">
          <div>
            <span className="ledger-label block">01 / TOTAL APLICADO LÍQUIDO</span>
            <h3 className="mt-2.5 font-mono text-2xl sm:text-[28px] font-semibold tracking-tight tabular-nums text-ink leading-tight">
              {formatCurrency(summary?.net_invested || 0)}
            </h3>
            <p className="mt-1.5 font-mono text-[11px] text-ink-secondary tabular-nums">
              APORTES +{formatCurrency(summary?.total_invested || 0)} · RESGATES -{formatCurrency(summary?.total_redeemed || 0)}
            </p>
          </div>
          <div className="mt-4 pt-3 border-t border-line flex items-center justify-between text-[11px]">
            <span className="font-mono text-[10px] uppercase tracking-wider text-ink-muted">
              Patrimônio Registrado
            </span>
            <strong className="font-mono font-semibold text-ink tabular-nums">
              {summary?.entries_count || 0} lançamento(s)
            </strong>
          </div>
        </div>

        <div className="lg:col-span-3 p-5 flex flex-col justify-between border-b lg:border-b-0 lg:border-r border-line">
          <div>
            <div className="flex items-center justify-between gap-2">
              <span className="ledger-label">02 / POSIÇÃO ATUAL</span>
              {summary?.has_current_values && (
                <span
                  className={`stamp tabular-nums ${
                    returnPositive
                      ? 'border-ledger/40 bg-ledger-soft text-ledger'
                      : 'border-danger/40 bg-danger-soft text-danger'
                  }`}
                >
                  {returnPositive ? (
                    <TrendingUp className="w-2.5 h-2.5" />
                  ) : (
                    <TrendingDown className="w-2.5 h-2.5" />
                  )}
                  {summary.total_return_pct > 0 ? '+' : ''}
                  {summary.total_return_pct}%
                </span>
              )}
            </div>
            <h3 className="mt-2.5 font-mono text-2xl font-semibold tracking-tight tabular-nums text-ledger leading-tight">
              {formatCurrency(summary?.current_portfolio_value || 0)}
            </h3>
            <p className="mt-1.5 text-xs text-ink-muted leading-snug">
              {summary?.has_current_values ? (
                <>
                  Resultado:{' '}
                  <strong className={`font-mono tabular-nums ${returnPositive ? 'text-ledger' : 'text-danger'}`}>
                    {returnPositive ? '+' : ''}
                    {formatCurrency(summary.total_return_amount)}
                  </strong>
                </>
              ) : (
                'Preencha "Valor Atual" nos aportes para medir variação'
              )}
            </p>
          </div>
          <div className="mt-4 pt-3 border-t border-line flex items-center justify-between text-[11px]">
            <span className="font-mono text-[10px] uppercase tracking-wider text-ink-muted">
              Marcação Manual
            </span>
            <strong className="font-mono font-medium text-ink-secondary">
              {summary?.has_current_values ? 'Ativa' : 'Custo'}
            </strong>
          </div>
        </div>

        <div className="lg:col-span-3 p-5 flex flex-col justify-between border-b md:border-b-0 md:border-r border-line">
          <div>
            <span className="ledger-label block">03 / PROVENTOS &amp; RENDIMENTOS</span>
            <h3 className="mt-2.5 font-mono text-2xl font-semibold tracking-tight tabular-nums text-warn leading-tight">
              +{formatCurrency(summary?.total_dividends || 0)}
            </h3>
            <p className="mt-1.5 text-xs text-ink-muted leading-snug">
              Dividendos, JCP, aluguéis de FIIs e cupons acumulados
            </p>
          </div>
          <div className="mt-4 pt-3 border-t border-line flex items-center justify-between text-[11px]">
            <span className="font-mono text-[10px] uppercase tracking-wider text-ink-muted">
              Yield s/ Aplicado
            </span>
            <strong className="font-mono font-semibold text-ink tabular-nums">
              {summary && summary.net_invested > 0
                ? formatPercent((summary.total_dividends / summary.net_invested) * 100)
                : '0.0%'}
            </strong>
          </div>
        </div>

        <div className="lg:col-span-2 p-5 flex flex-col justify-between">
          <div>
            <span className="ledger-label block">04 / DIVERSIFICAÇÃO</span>
            <h3 className="mt-2.5 font-mono text-2xl font-semibold tracking-tight tabular-nums text-ink leading-tight">
              {summary?.classes_count || 0}
            </h3>
            <p className="mt-1 text-xs text-ink-muted">
              {summary?.classes_count === 1 ? 'classe ativa' : 'classes ativas'}
            </p>
          </div>
          <div className="mt-4 pt-3 border-t border-line flex items-center justify-between text-[11px]">
            <span className="font-mono text-[10px] uppercase tracking-wider text-ink-muted">
              Instituições
            </span>
            <strong className="font-mono font-semibold text-ink tabular-nums">
              {summary?.allocation_by_institution?.filter((i) => i.current_value > 0 || i.net_invested > 0).length || 0}
            </strong>
          </div>
        </div>
      </div>

      {/* Allocation Bar by Asset Class */}
      {summary && summary.allocation_by_class?.length > 0 && summary.current_portfolio_value > 0 && (
        <div className="ledger-panel px-5 py-4 space-y-3">
          <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-2">
            <span className="ledger-label">ALOCAÇÃO POR CLASSE DE ATIVO</span>
            <span className="font-mono text-[10px] uppercase tracking-wider text-ink-muted tabular-nums">
              BASE: {formatCurrency(summary.current_portfolio_value)}
            </span>
          </div>

          <div className="w-full h-2.5 rounded-[2px] bg-subtle overflow-hidden flex">
            {summary.allocation_by_class
              .filter((c) => c.current_value > 0)
              .map((c) => {
                const meta = CLASS_META[c.asset_class] || CLASS_META.OTHER;
                return (
                  <div
                    key={c.asset_class}
                    className="h-full transition-all duration-300"
                    style={{ width: `${Math.max(1, c.percentage)}%`, backgroundColor: meta.color }}
                    title={`${meta.label}: ${formatCurrency(c.current_value)} (${c.percentage}%)`}
                  />
                );
              })}
          </div>

          <div className="flex flex-wrap items-center gap-x-4 gap-y-2 font-mono text-[11px] tabular-nums">
            {summary.allocation_by_class
              .filter((c) => c.current_value > 0)
              .map((c) => {
                const meta = CLASS_META[c.asset_class] || CLASS_META.OTHER;
                return (
                  <span key={c.asset_class} className="inline-flex items-center gap-1.5">
                    <span
                      className="w-2 h-2 rounded-[2px] flex-shrink-0"
                      style={{ backgroundColor: meta.color }}
                    />
                    <span className="text-ink-muted uppercase">{meta.label}</span>
                    <strong className="text-ink">{c.percentage}%</strong>
                    <span className="text-ink-secondary">({formatCurrency(c.current_value)})</span>
                  </span>
                );
              })}
          </div>
        </div>
      )}

      {/* Filter & Action Bar */}
      <div className="ledger-panel p-4 space-y-3">
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
          <span className="font-mono text-[11px] uppercase tracking-wider text-ink-muted tabular-nums">
            {items.length} LANÇAMENTO(S) NA CARTEIRA
          </span>

          <button
            type="button"
            onClick={() => {
              setEditingItem(null);
              setIsModalOpen(true);
            }}
            className="btn-ink"
          >
            <Plus className="w-3.5 h-3.5" />
            <span>Novo Investimento</span>
          </button>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-2.5 pt-3 border-t border-line">
          <div className="relative">
            <Search className="w-3.5 h-3.5 text-ink-muted absolute left-3 top-1/2 -translate-y-1/2" />
            <input
              type="text"
              placeholder="Buscar ativo, ticker ou corretora..."
              value={filters.search}
              onChange={(e) => setFilters((prev) => ({ ...prev, search: e.target.value }))}
              className="ledger-input w-full pl-8"
            />
          </div>

          <select
            value={filters.asset_class}
            onChange={(e) => setFilters((prev) => ({ ...prev, asset_class: e.target.value }))}
            className="ledger-input w-full"
          >
            <option value="">Todas as Classes</option>
            {ASSET_CLASS_OPTIONS.map((c) => (
              <option key={c.id} value={c.id}>
                {c.label}
              </option>
            ))}
          </select>

          <select
            value={filters.operation_type}
            onChange={(e) => setFilters((prev) => ({ ...prev, operation_type: e.target.value }))}
            className="ledger-input w-full"
          >
            <option value="">Todas as Operações</option>
            <option value="BUY">Aportes / Compras</option>
            <option value="SELL">Resgates / Vendas</option>
            <option value="DIVIDEND">Proventos / Rendimentos</option>
          </select>

          {hasActiveFilters ? (
            <button
              type="button"
              onClick={() => setFilters({ search: '', asset_class: '', operation_type: '' })}
              className="btn-hairline h-9 justify-center"
            >
              <X className="w-3.5 h-3.5" />
              <span>Limpar Filtros</span>
            </button>
          ) : (
            <div className="flex items-center justify-end font-mono text-[10px] uppercase tracking-wider text-ink-muted px-2">
              Armazenamento local · SQLite
            </div>
          )}
        </div>
      </div>

      {/* Investments Ledger Table */}
      <div className="ledger-strip">
        <div className="overflow-x-auto">
          <table className="w-full text-left border-collapse">
            <thead>
              <tr className="border-b border-line bg-subtle font-mono text-[10px] font-medium text-ink-muted uppercase tracking-[0.12em]">
                <th className="py-2.5 px-4">Data</th>
                <th className="py-2.5 px-4">Ativo / Detalhes</th>
                <th className="py-2.5 px-4">Classe</th>
                <th className="py-2.5 px-4">Operação</th>
                <th className="py-2.5 px-4">Instituição</th>
                <th className="py-2.5 px-4 text-right">Qtd / Unit.</th>
                <th className="py-2.5 px-4 text-right">Valor</th>
                <th className="py-2.5 px-4 text-right">Ações</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-line text-xs">
              {loading && items.length === 0 ? (
                <tr>
                  <td colSpan={8} className="py-12 text-center font-mono text-[11px] text-ink-muted uppercase tracking-wider">
                    Carregando carteira...
                  </td>
                </tr>
              ) : items.length > 0 ? (
                items.map((it) => {
                  const meta = CLASS_META[it.asset_class] || CLASS_META.OTHER;
                  const opMeta = OP_LABELS[it.operation_type] || OP_LABELS.BUY;
                  const hasDiff =
                    it.operation_type === 'BUY' &&
                    it.current_value !== null &&
                    it.current_value !== undefined &&
                    Math.abs(it.current_value - it.amount) >= 0.01;
                  const diffVal = hasDiff ? it.current_value - it.amount : 0;

                  return (
                    <tr key={it.id} className="hover:bg-subtle/60 transition-colors">
                      <td className="py-2.5 px-4 whitespace-nowrap font-mono text-[11px] text-ink-secondary tabular-nums">
                        {formatDateBR(it.date)}
                      </td>

                      <td className="py-2.5 px-4 max-w-xs">
                        <div className="flex items-center gap-2 min-w-0">
                          <span className="font-medium text-ink truncate">{it.name}</span>
                          {it.ticker && (
                            <span className="stamp border-line bg-subtle text-ink-secondary flex-shrink-0">
                              {it.ticker}
                            </span>
                          )}
                          {it.is_emergency_fund && (
                            <span
                              className="stamp border-ledger/40 bg-ledger-soft text-ledger flex-shrink-0"
                              title="Incluído na Reserva de Liquidez"
                            >
                              RESERVA
                            </span>
                          )}
                        </div>
                        {(it.indexer || it.maturity_date || it.notes) && (
                          <div className="text-[11px] text-ink-muted truncate mt-0.5">
                            {[
                              it.indexer,
                              it.maturity_date ? `Venc. ${formatDateBR(it.maturity_date)}` : null,
                              it.notes,
                            ]
                              .filter(Boolean)
                              .join(' · ')}
                          </div>
                        )}
                      </td>

                      <td className="py-2.5 px-4 whitespace-nowrap">
                        <span className="inline-flex items-center gap-1.5 text-ink-secondary">
                          <span
                            className="w-2 h-2 rounded-[2px] flex-shrink-0"
                            style={{ backgroundColor: meta.color }}
                          />
                          <span>{meta.label}</span>
                        </span>
                      </td>

                      <td className="py-2.5 px-4 whitespace-nowrap">
                        <span className={`stamp ${opMeta.style}`}>{opMeta.label}</span>
                      </td>

                      <td className="py-2.5 px-4 whitespace-nowrap font-mono text-[11px] text-ink-muted">
                        {it.institution || '—'}
                      </td>

                      <td className="py-2.5 px-4 whitespace-nowrap text-right font-mono text-[11px] text-ink-secondary tabular-nums">
                        {it.quantity !== null && it.quantity !== undefined ? (
                          <div>
                            <span>{Number(it.quantity).toLocaleString('pt-BR', { maximumFractionDigits: 8 })}</span>
                            {it.unit_price !== null && it.unit_price !== undefined && (
                              <span className="block text-[10px] text-ink-muted">
                                @ {formatCurrency(it.unit_price)}
                              </span>
                            )}
                          </div>
                        ) : (
                          '—'
                        )}
                      </td>

                      <td className="py-2.5 px-4 whitespace-nowrap text-right font-mono tabular-nums">
                        <div
                          className={`font-semibold text-xs ${
                            it.operation_type === 'BUY'
                              ? 'text-ledger'
                              : it.operation_type === 'DIVIDEND'
                              ? 'text-warn'
                              : 'text-ink'
                          }`}
                        >
                          {it.operation_type === 'SELL' ? '-' : '+'}
                          {formatCurrency(it.amount)}
                        </div>
                        {hasDiff && (
                          <div className={`text-[10px] ${diffVal >= 0 ? 'text-ledger' : 'text-danger'}`}>
                            Atual: {formatCurrency(it.current_value)} ({diffVal >= 0 ? '+' : ''}
                            {formatCurrency(diffVal)})
                          </div>
                        )}
                      </td>

                      <td className="py-2.5 px-4 whitespace-nowrap text-right">
                        <div className="inline-flex items-center gap-1">
                          <button
                            type="button"
                            onClick={() => {
                              setEditingItem(it);
                              setIsModalOpen(true);
                            }}
                            title="Editar"
                            className="p-1.5 rounded-[4px] text-ink-muted hover:text-ink hover:bg-subtle transition-colors"
                          >
                            <Edit3 className="w-3.5 h-3.5" />
                          </button>
                          <button
                            type="button"
                            onClick={() => handleDelete(it.id)}
                            title="Excluir"
                            className="p-1.5 rounded-[4px] text-ink-muted hover:text-danger hover:bg-danger-soft transition-colors"
                          >
                            <Trash2 className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      </td>
                    </tr>
                  );
                })
              ) : (
                <tr>
                  <td colSpan={8} className="py-12 px-4 text-center">
                    <div className="flex flex-col items-center justify-center space-y-2.5">
                      <div className="w-10 h-10 rounded-md bg-subtle border border-line text-ink-secondary flex items-center justify-center">
                        <Briefcase className="w-5 h-5" />
                      </div>
                      <p className="font-serif text-base font-medium text-ink">
                        {hasActiveFilters
                          ? 'Nenhum investimento corresponde aos filtros'
                          : 'Nenhum lançamento de investimento registrado ainda'}
                      </p>
                      <p className="text-xs text-ink-muted max-w-sm">
                        {hasActiveFilters
                          ? 'Ajuste ou limpe os filtros acima para visualizar outros ativos.'
                          : 'Registre manualmente seus aportes, resgates e proventos de Renda Fixa, Ações, FIIs, ETFs ou Cripto.'}
                      </p>
                      {!hasActiveFilters && (
                        <button
                          type="button"
                          onClick={() => {
                            setEditingItem(null);
                            setIsModalOpen(true);
                          }}
                          className="btn-ink mt-1"
                        >
                          <Plus className="w-3.5 h-3.5" />
                          <span>Registrar Primeiro Investimento</span>
                        </button>
                      )}
                    </div>
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      </div>

      <InvestmentModal
        isOpen={isModalOpen}
        onClose={() => setIsModalOpen(false)}
        onSave={handleSave}
        onDelete={handleDelete}
        editingItem={editingItem}
      />
    </div>
  );
}

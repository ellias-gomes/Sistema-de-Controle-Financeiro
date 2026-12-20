import React, { useState } from 'react';
import {
  Search,
  Trash2,
  Edit3,
  Plus,
  X,
  UploadCloud,
  FileSpreadsheet,
  Repeat,
  CheckSquare,
  Square,
} from 'lucide-react';
import { formatCurrency, formatDateBR } from '../utils/formatters';
import { CategoryDot } from '../utils/categoryIcons';
import { api } from '../api';
import { useUIFeedback } from './ToastProvider';

export default function TransactionsView({
  transactions,
  categories,
  filters,
  setFilters,
  onEditTransaction,
  onDeleteTransaction,
  onClearAllTransactions,
  onOpenNewTransaction,
  onOpenImport,
  onOpenImportForInvoice,
  onConvertToRecurring,
  onRefreshData,
}) {
  const { toast, confirm } = useUIFeedback();

  const [selectedIds, setSelectedIds] = useState([]);
  const [bulkCategoryId, setBulkCategoryId] = useState('');
  const [reprocessing, setReprocessing] = useState(false);

  const handleClearFilters = () => {
    setFilters((prev) => ({
      search: '',
      type: '',
      sub_type: '',
      category_id: '',
      uncategorized: false,
      month: prev.month || '',
    }));
  };

  const hasActiveFilters = Boolean(
    filters.search || filters.type || filters.sub_type || filters.category_id || filters.uncategorized
  );

  const toggleSelectRow = (id) => {
    setSelectedIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  const toggleSelectAll = () => {
    if (selectedIds.length === transactions.length) {
      setSelectedIds([]);
    } else {
      setSelectedIds(transactions.map((t) => t.id));
    }
  };

  const handleInlineCategoryChange = async (tx, newCategoryId) => {
    const catId = newCategoryId ? Number(newCategoryId) : null;
    try {
      await api.updateTransaction(tx.id, {
        category_id: catId,
        learn_rule: Boolean(catId),
      });
      if (onRefreshData) await onRefreshData();

      if (catId) {
        const catObj = categories.find((c) => c.id === catId);
        const simRes = await api.findSimilarExistingTransactions({
          description: tx.description,
          type: tx.type,
          excludeTxId: tx.id,
          onlyUncategorized: false,
          threshold: 0.74,
        });

        const diffMatches = (simRes?.items || []).filter((item) => item.category_id !== catId);
        if (diffMatches.length > 0) {
          toast.smart(
            `Encontramos +${diffMatches.length} lançamento(s) parecido(s) com "${tx.description}".`,
            {
              title: `Categoria: "${catObj?.name}"`,
              action: {
                label: `Aplicar em todos (${diffMatches.length}) e criar regra`,
                onClick: async () => {
                  await api.applyBulkCategorization({
                    transactionIds: diffMatches.map((m) => m.id),
                    categoryId: catId,
                    saveRule: true,
                    descriptionForRule: tx.description,
                    transactionType: tx.type,
                  });
                  toast.success(`${diffMatches.length} lançamentos parecidos foram categorizados!`);
                  if (onRefreshData) await onRefreshData();
                },
              },
            }
          );
        } else {
          toast.success(`Categoria atualizada e memorizada para "${tx.description}".`);
        }
      }
    } catch (err) {
      toast.error(err.message || 'Erro ao atualizar categoria.');
    }
  };

  const handleBulkCategorize = async () => {
    if (!bulkCategoryId || selectedIds.length === 0) return;
    try {
      const sampleTx = transactions.find((t) => t.id === selectedIds[0]);
      const res = await api.applyBulkCategorization({
        transactionIds: selectedIds,
        categoryId: Number(bulkCategoryId),
        saveRule: selectedIds.length === 1 && Boolean(sampleTx),
        descriptionForRule: sampleTx?.description,
        transactionType: sampleTx?.type || 'EXPENSE',
      });
      toast.success(res.message || 'Lançamentos atualizados em lote!');
      setSelectedIds([]);
      setBulkCategoryId('');
      if (onRefreshData) await onRefreshData();
    } catch (err) {
      toast.error(err.message || 'Erro ao categorizar em lote.');
    }
  };

  const handleBulkDelete = async () => {
    if (selectedIds.length === 0) return;
    const ok = await confirm({
      title: `Excluir ${selectedIds.length} transação(ões)?`,
      message: 'Esta ação removerá os lançamentos selecionados permanentemente.',
      confirmText: 'Sim, excluir selecionadas',
      variant: 'danger',
    });
    if (!ok) return;

    try {
      await api.bulkDeleteTransactions(selectedIds);
      toast.success(`${selectedIds.length} transação(ões) excluída(s).`);
      setSelectedIds([]);
      if (onRefreshData) await onRefreshData();
    } catch (err) {
      toast.error(err.message || 'Erro ao excluir em lote.');
    }
  };

  const handleReprocessUncategorized = async () => {
    setReprocessing(true);
    try {
      const res = await api.reprocessUncategorized();
      toast.smart(res.message);
      if (onRefreshData) await onRefreshData();
    } catch (err) {
      toast.error(err.message || 'Erro ao reprocessar transações.');
    } finally {
      setReprocessing(false);
    }
  };

  const uncategorizedInList = transactions.filter((t) => !t.category_id).length;

  return (
    <div className="space-y-4">
      {/* Editorial Filter & Action Bar */}
      <div className="ledger-panel p-4 space-y-3">
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
          <div className="flex items-center gap-3">
            <span className="font-mono text-[11px] uppercase tracking-wider text-ink-muted tabular-nums">
              {transactions.length} LINHA(S) NO LIVRO
            </span>
            {uncategorizedInList > 0 && (
              <span className="stamp border-warn/40 bg-warn-soft text-warn tabular-nums">
                {uncategorizedInList} SEM CATEGORIA
              </span>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {uncategorizedInList > 0 && (
              <button
                type="button"
                disabled={reprocessing}
                onClick={handleReprocessUncategorized}
                className="btn-hairline"
              >
                <span>
                  {reprocessing
                    ? 'Classificando...'
                    : `Classificar Sem Categoria (${uncategorizedInList})`}
                </span>
              </button>
            )}

            {onClearAllTransactions && transactions.length > 0 && (
              <button
                type="button"
                onClick={onClearAllTransactions}
                title="Esvaziar todas as transações do livro-razão"
                className="btn-danger-ghost"
              >
                <Trash2 className="w-3.5 h-3.5" />
                <span>Zerar Livro</span>
              </button>
            )}

            {onOpenImport && (
              <button type="button" onClick={onOpenImport} className="btn-hairline">
                <UploadCloud className="w-3.5 h-3.5 text-ink-secondary" />
                <span>Importar</span>
              </button>
            )}

            <button type="button" onClick={onOpenNewTransaction} className="btn-ink">
              <Plus className="w-3.5 h-3.5" />
              <span>Lançamento</span>
            </button>
          </div>
        </div>

        {/* Filter Controls */}
        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-5 gap-2.5 pt-3 border-t border-line">
          <div className="relative">
            <Search className="w-3.5 h-3.5 text-ink-muted absolute left-3 top-1/2 -translate-y-1/2" />
            <input
              type="text"
              placeholder="Buscar descrição ou nota..."
              value={filters.search || ''}
              onChange={(e) => setFilters((prev) => ({ ...prev, search: e.target.value }))}
              className="ledger-input w-full pl-8"
            />
          </div>

          <select
            value={filters.type || ''}
            onChange={(e) => setFilters((prev) => ({ ...prev, type: e.target.value }))}
            className="ledger-input w-full"
          >
            <option value="">Todos os Tipos</option>
            <option value="INCOME">Apenas Entradas (+)</option>
            <option value="EXPENSE">Apenas Saídas (-)</option>
          </select>

          <select
            value={filters.uncategorized ? 'uncategorized' : filters.category_id || ''}
            onChange={(e) => {
              const val = e.target.value;
              setFilters((prev) => ({
                ...prev,
                category_id: val,
                uncategorized: val === 'uncategorized',
              }));
            }}
            className="ledger-input w-full"
          >
            <option value="">Todas as Categorias</option>
            <option value="uncategorized">Sem Categoria</option>
            {categories.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name} ({c.type === 'INCOME' ? 'Entrada' : 'Saída'})
              </option>
            ))}
          </select>

          <select
            value={filters.month ? 'CURRENT' : 'ALL'}
            onChange={(e) =>
              setFilters((prev) => ({
                ...prev,
                month: e.target.value === 'ALL' ? '' : prev.month || new Date().toISOString().slice(0, 7),
              }))
            }
            className="ledger-input w-full"
          >
            <option value="CURRENT">Competência Atual</option>
            <option value="ALL">Todo o Histórico</option>
          </select>

          {hasActiveFilters ? (
            <button
              type="button"
              onClick={handleClearFilters}
              className="btn-hairline h-9 justify-center"
            >
              <X className="w-3.5 h-3.5" />
              <span>Limpar Filtros</span>
            </button>
          ) : (
            <div className="flex items-center justify-end font-mono text-[10px] uppercase tracking-wider text-ink-muted px-2">
              {filters.month ? 'Filtro: Mês' : 'Filtro: Completo'}
            </div>
          )}
        </div>
      </div>

      {/* Bulk Selection Action Strip */}
      {selectedIds.length > 0 && (
        <div className="bg-ink text-ink-inverse rounded-md px-4 py-2.5 flex flex-col sm:flex-row sm:items-center justify-between gap-3">
          <div className="flex items-center gap-2 font-mono text-xs tabular-nums">
            <span>[{selectedIds.length} SELECIONADO(S)]</span>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <select
              value={bulkCategoryId}
              onChange={(e) => setBulkCategoryId(e.target.value)}
              className="h-8 px-2.5 rounded-[5px] text-xs bg-surface text-ink border border-line-strong focus:outline-none"
            >
              <option value="">Atribuir categoria em lote...</option>
              {categories.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name} ({c.type === 'INCOME' ? 'Entrada' : 'Saída'})
                </option>
              ))}
            </select>
            <button
              type="button"
              disabled={!bulkCategoryId}
              onClick={handleBulkCategorize}
              className="h-8 px-3 rounded-[5px] text-xs font-semibold bg-ledger text-white hover:opacity-90 disabled:opacity-40 transition-opacity"
            >
              Aplicar
            </button>
            <button
              type="button"
              onClick={handleBulkDelete}
              className="h-8 px-3 rounded-[5px] text-xs font-semibold bg-danger text-white hover:opacity-90 transition-opacity"
            >
              Excluir ({selectedIds.length})
            </button>
            <button
              type="button"
              onClick={() => setSelectedIds([])}
              className="h-8 px-2.5 text-xs text-ink-inverse/80 hover:text-ink-inverse"
            >
              Cancelar
            </button>
          </div>
        </div>
      )}

      {/* Accounting Ledger Table */}
      <div className="ledger-strip">
        <div className="overflow-x-auto">
          <table className="w-full text-left border-collapse">
            <thead>
              <tr className="border-b border-line bg-subtle font-mono text-[10px] font-medium text-ink-muted uppercase tracking-[0.12em]">
                <th className="py-2.5 px-3 w-10 text-center">
                  <button
                    type="button"
                    onClick={toggleSelectAll}
                    className="text-ink-muted hover:text-ink transition-colors"
                    title="Selecionar todos"
                  >
                    {transactions.length > 0 && selectedIds.length === transactions.length ? (
                      <CheckSquare className="w-4 h-4 text-ink" />
                    ) : (
                      <Square className="w-4 h-4" />
                    )}
                  </button>
                </th>
                <th className="py-2.5 px-3">Data</th>
                <th className="py-2.5 px-4">Histórico</th>
                <th className="py-2.5 px-4">Categoria</th>
                <th className="py-2.5 px-4">Origem / Meio</th>
                <th className="py-2.5 px-4 text-right">Valor</th>
                <th className="py-2.5 px-4 text-right">Ações</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-line text-xs">
              {transactions.length > 0 ? (
                transactions.map((tx) => {
                  const isIncome = tx.type === 'INCOME';
                  const isSelected = selectedIds.includes(tx.id);
                  const relevantCategories = categories.filter((c) => c.type === tx.type);

                  return (
                    <tr
                      key={tx.id}
                      className={`hover:bg-subtle/60 transition-colors group ${
                        isSelected ? 'bg-subtle' : ''
                      }`}
                    >
                      {/* Checkbox */}
                      <td className="py-2.5 px-3 text-center">
                        <button
                          type="button"
                          onClick={() => toggleSelectRow(tx.id)}
                          className="text-ink-muted hover:text-ink transition-colors"
                        >
                          {isSelected ? (
                            <CheckSquare className="w-4 h-4 text-ink" />
                          ) : (
                            <Square className="w-4 h-4" />
                          )}
                        </button>
                      </td>

                      {/* Date */}
                      <td className="py-2.5 px-3 whitespace-nowrap font-mono text-[11px] text-ink-secondary tabular-nums">
                        {formatDateBR(tx.date)}
                      </td>

                      {/* Description */}
                      <td className="py-2.5 px-4 max-w-xs">
                        <div className="flex items-center gap-2 min-w-0">
                          <span className="font-medium text-ink truncate">{tx.description}</span>
                          {tx.recurring_id && (
                            <span
                              className="stamp border-line bg-subtle text-ink-muted flex-shrink-0"
                              title="Lançamento conciliado com Compromisso Fixo"
                            >
                              FIXO
                            </span>
                          )}
                        </div>
                        {tx.notes && (
                          <div className="text-[11px] text-ink-muted truncate mt-0.5">
                            {tx.notes}
                          </div>
                        )}
                      </td>

                      {/* Category (Inline Quick Select) */}
                      <td className="py-2.5 px-4 whitespace-nowrap">
                        <div className="flex items-center gap-2">
                          <CategoryDot color={tx.category?.color || '#8A867E'} />

                          <select
                            value={tx.category_id || ''}
                            onChange={(e) => handleInlineCategoryChange(tx, e.target.value)}
                            className={`h-7 px-1.5 rounded-[4px] border text-xs transition-colors focus:outline-none focus:border-ink ${
                              tx.category
                                ? 'bg-transparent hover:bg-surface border-transparent hover:border-line font-medium text-ink'
                                : 'bg-warn-soft border-warn/40 text-warn font-medium'
                            }`}
                          >
                            <option value="">Sem categoria...</option>
                            {relevantCategories.map((c) => (
                              <option key={c.id} value={c.id}>
                                {c.name}
                              </option>
                            ))}
                          </select>

                          {tx.category?.is_essential && (
                            <span
                              className="font-mono text-[9px] uppercase tracking-wider text-ink-muted border border-line px-1 rounded-[2px] flex-shrink-0"
                              title="Despesa Essencial"
                            >
                              ESS
                            </span>
                          )}
                        </div>
                      </td>

                      {/* Payment & Origin */}
                      <td className="py-2.5 px-4 whitespace-nowrap">
                        <div className="flex items-center gap-1.5">
                          <span className="font-mono text-[11px] text-ink-muted">
                            {tx.payment_method || '—'}
                          </span>
                          {tx.categorization_source && tx.categorization_source !== 'MANUAL' && (
                            <span
                              className="stamp border-line bg-subtle text-ink-muted"
                              title={`Categorizado via ${tx.categorization_source}`}
                            >
                              {tx.categorization_source === 'RULE'
                                ? 'REGRA'
                                : tx.categorization_source === 'SIMILARITY'
                                ? 'SIMILAR'
                                : tx.categorization_source === 'RECURRING'
                                ? 'FIXO'
                                : 'AUTO'}
                            </span>
                          )}
                        </div>
                      </td>

                      {/* Amount */}
                      <td
                        className={`py-2.5 px-4 whitespace-nowrap text-right font-mono font-semibold text-xs tabular-nums ${
                          isIncome ? 'text-ledger' : 'text-ink'
                        }`}
                      >
                        {isIncome ? '+' : '-'}
                        {formatCurrency(tx.amount)}
                      </td>

                      {/* Actions */}
                      <td className="py-2.5 px-4 whitespace-nowrap text-right">
                        <div className="inline-flex items-center gap-1">
                          {onOpenImportForInvoice &&
                            tx.category?.is_invoice &&
                            tx.type === 'EXPENSE' && (
                              <button
                                type="button"
                                onClick={() => onOpenImportForInvoice(tx.id)}
                                title="Extrair fatura (.xlsx) e descontar deste lançamento"
                                className="p-1.5 rounded-[4px] text-ink-secondary hover:text-ink hover:bg-subtle transition-colors"
                              >
                                <FileSpreadsheet className="w-3.5 h-3.5" />
                              </button>
                            )}

                          {onConvertToRecurring && !tx.recurring_id && (
                            <button
                              type="button"
                              onClick={() =>
                                onConvertToRecurring({
                                  id: tx.id,
                                  title: tx.description,
                                  description: tx.description,
                                  amount: tx.amount,
                                  type: tx.type,
                                  sub_type: tx.sub_type,
                                  category_id: tx.category_id,
                                  payment_method: tx.payment_method,
                                  date: tx.date,
                                })
                              }
                              title="Transformar em compromisso fixo"
                              className="p-1.5 rounded-[4px] text-ink-muted hover:text-ink hover:bg-subtle transition-colors"
                            >
                              <Repeat className="w-3.5 h-3.5" />
                            </button>
                          )}

                          <button
                            type="button"
                            onClick={() => onEditTransaction(tx)}
                            title="Editar"
                            className="p-1.5 rounded-[4px] text-ink-muted hover:text-ink hover:bg-subtle transition-colors"
                          >
                            <Edit3 className="w-3.5 h-3.5" />
                          </button>

                          <button
                            type="button"
                            onClick={() => onDeleteTransaction(tx.id)}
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
                  <td colSpan={7} className="py-12 px-4 text-center">
                    <div className="flex flex-col items-center justify-center space-y-2.5">
                      <div className="w-10 h-10 rounded-md bg-subtle border border-line text-ink-secondary flex items-center justify-center">
                        <UploadCloud className="w-5 h-5" />
                      </div>
                      <p className="font-serif text-base font-medium text-ink">
                        {hasActiveFilters
                          ? 'Nenhum lançamento corresponde aos filtros'
                          : 'Nenhuma movimentação registrada nesta competência'}
                      </p>
                      <p className="text-xs text-ink-muted max-w-sm">
                        {hasActiveFilters
                          ? 'Limpe ou ajuste os parâmetros de busca acima para visualizar outros lançamentos.'
                          : 'Importe seu extrato bancário (.OFX, .CSV) ou fatura do cartão (.XLSX), ou registre um lançamento manual.'}
                      </p>
                    </div>
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
}

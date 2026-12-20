import React, { useState, useEffect } from 'react';
import {
  X,
  ArrowUpRight,
  ArrowDownLeft,
  Coins,
  Trash2,
} from 'lucide-react';

export const ASSET_CLASS_OPTIONS = [
  { id: 'FIXED_INCOME', label: 'Renda Fixa', hint: 'CDB, Tesouro, LCI/LCA', color: '#0F766E' },
  { id: 'STOCKS', label: 'Ações (BR)', hint: 'Papéis da B3', color: '#1D4ED8' },
  { id: 'FIIS', label: 'FIIs', hint: 'Fundos Imobiliários', color: '#7C3AED' },
  { id: 'ETFS', label: 'ETFs / BDRs', hint: 'Índices e Exterior', color: '#0369A1' },
  { id: 'CRYPTO', label: 'Criptomoedas', hint: 'BTC, ETH, stablecoins', color: '#B45309' },
  { id: 'FUNDS', label: 'Fundos', hint: 'Multimercado, DI, Previdência', color: '#475569' },
  { id: 'OTHER', label: 'Outros', hint: 'Demais ativos', color: '#78716C' },
];

export const OPERATION_OPTIONS = [
  { id: 'BUY', label: 'Aporte / Compra', icon: ArrowUpRight },
  { id: 'SELL', label: 'Resgate / Venda', icon: ArrowDownLeft },
  { id: 'DIVIDEND', label: 'Provento', icon: Coins },
];

export default function InvestmentModal({
  isOpen,
  onClose,
  onSave,
  onDelete,
  editingItem,
}) {
  const today = new Date().toISOString().split('T')[0];

  const [formData, setFormData] = useState({
    name: '',
    ticker: '',
    asset_class: 'FIXED_INCOME',
    institution: '',
    operation_type: 'BUY',
    date: today,
    quantity: '',
    unit_price: '',
    amount: '',
    current_value: '',
    indexer: '',
    maturity_date: '',
    is_emergency_fund: false,
    notes: '',
  });

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');

  useEffect(() => {
    if (!isOpen) return;
    if (editingItem) {
      setFormData({
        name: editingItem.name || '',
        ticker: editingItem.ticker || '',
        asset_class: editingItem.asset_class || 'FIXED_INCOME',
        institution: editingItem.institution || '',
        operation_type: editingItem.operation_type || 'BUY',
        date: editingItem.date || today,
        quantity: editingItem.quantity !== null && editingItem.quantity !== undefined ? String(editingItem.quantity) : '',
        unit_price: editingItem.unit_price !== null && editingItem.unit_price !== undefined ? String(editingItem.unit_price) : '',
        amount: editingItem.amount !== null && editingItem.amount !== undefined ? String(editingItem.amount) : '',
        current_value: editingItem.current_value !== null && editingItem.current_value !== undefined ? String(editingItem.current_value) : '',
        indexer: editingItem.indexer || '',
        maturity_date: editingItem.maturity_date || '',
        is_emergency_fund: Boolean(editingItem.is_emergency_fund),
        notes: editingItem.notes || '',
      });
    } else {
      setFormData({
        name: '',
        ticker: '',
        asset_class: 'FIXED_INCOME',
        institution: '',
        operation_type: 'BUY',
        date: today,
        quantity: '',
        unit_price: '',
        amount: '',
        current_value: '',
        indexer: '',
        maturity_date: '',
        is_emergency_fund: false,
        notes: '',
      });
    }
    setError('');
  }, [editingItem, isOpen]);

  if (!isOpen) return null;

  const updateQtyOrPrice = (field, rawValue) => {
    setFormData((prev) => {
      const next = { ...prev, [field]: rawValue };
      const q = parseFloat(next.quantity);
      const p = parseFloat(next.unit_price);
      if (Number.isFinite(q) && q > 0 && Number.isFinite(p) && p > 0) {
        next.amount = (q * p).toFixed(2);
      }
      return next;
    });
  };

  const handleSubmit = async (e) => {
    e.preventDefault();
    if (!formData.name.trim()) {
      setError('Informe o nome do investimento ou ativo.');
      return;
    }
    const amt = parseFloat(formData.amount);
    if (!Number.isFinite(amt) || amt <= 0) {
      setError('Informe um valor total válido maior que zero.');
      return;
    }
    if (!formData.date) {
      setError('Informe a data da operação.');
      return;
    }

    const payload = {
      name: formData.name.trim(),
      ticker: formData.ticker.trim() ? formData.ticker.trim().toUpperCase() : null,
      asset_class: formData.asset_class,
      institution: formData.institution.trim() || null,
      operation_type: formData.operation_type,
      date: formData.date,
      quantity: formData.quantity !== '' ? parseFloat(formData.quantity) : null,
      unit_price: formData.unit_price !== '' ? parseFloat(formData.unit_price) : null,
      amount: amt,
      current_value:
        formData.operation_type === 'BUY' && formData.current_value !== ''
          ? parseFloat(formData.current_value)
          : null,
      indexer: formData.indexer.trim() || null,
      maturity_date: formData.maturity_date || null,
      is_emergency_fund: formData.operation_type === 'BUY' ? Boolean(formData.is_emergency_fund) : false,
      notes: formData.notes.trim() || null,
    };

    try {
      setLoading(true);
      setError('');
      await onSave(payload, editingItem?.id);
      onClose();
    } catch (err) {
      setError(err.message || 'Erro ao salvar investimento.');
    } finally {
      setLoading(false);
    }
  };

  const isFixedIncomeOrFund =
    formData.asset_class === 'FIXED_INCOME' || formData.asset_class === 'FUNDS';

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/50 backdrop-blur-[2px]">
      <div className="bg-surface border border-line-strong rounded-lg max-w-xl w-full p-5 sm:p-6 shadow-2xl max-h-[92vh] overflow-y-auto">
        {/* Header */}
        <div className="flex items-start justify-between pb-3.5 border-b border-line">
          <div>
            <span className="ledger-label block">CARTEIRA DE INVESTIMENTOS</span>
            <h3 className="font-serif text-xl font-medium text-ink mt-0.5">
              {editingItem ? 'Editar Lançamento de Investimento' : 'Novo Lançamento de Investimento'}
            </h3>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="p-1.5 rounded-[4px] text-ink-muted hover:text-ink hover:bg-subtle transition-colors"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {error && (
          <div className="mt-4 p-3 rounded-[5px] bg-danger-soft border border-danger/30 text-danger text-xs font-medium">
            {error}
          </div>
        )}

        <form onSubmit={handleSubmit} className="mt-4 space-y-4">
          {/* Operation Type Switch */}
          <div>
            <label className="ledger-label block mb-1.5">Tipo de Operação</label>
            <div className="grid grid-cols-3 p-0.5 bg-subtle border border-line rounded-[6px]">
              {OPERATION_OPTIONS.map((op) => {
                const Icon = op.icon;
                const active = formData.operation_type === op.id;
                return (
                  <button
                    key={op.id}
                    type="button"
                    onClick={() => setFormData((prev) => ({ ...prev, operation_type: op.id }))}
                    className={`h-8 flex items-center justify-center gap-1.5 rounded-[4px] text-xs font-semibold transition-colors ${
                      active
                        ? op.id === 'BUY'
                          ? 'bg-ledger text-white'
                          : op.id === 'SELL'
                          ? 'bg-ink text-ink-inverse'
                          : 'bg-warn text-white'
                        : 'text-ink-secondary hover:text-ink'
                    }`}
                  >
                    <Icon className="w-3.5 h-3.5" />
                    <span className="truncate">{op.label}</span>
                  </button>
                );
              })}
            </div>
          </div>

          {/* Name & Ticker */}
          <div className="grid grid-cols-1 sm:grid-cols-12 gap-3">
            <div className="sm:col-span-8">
              <label className="ledger-label block mb-1.5">Nome do Ativo / Aplicação *</label>
              <input
                type="text"
                required
                placeholder="Ex: Tesouro Selic 2029, CDB Nubank, HGLG11..."
                value={formData.name}
                onChange={(e) => setFormData((prev) => ({ ...prev, name: e.target.value }))}
                className="ledger-input w-full"
              />
            </div>

            <div className="sm:col-span-4">
              <label className="ledger-label block mb-1.5">Ticker (Opcional)</label>
              <input
                type="text"
                placeholder="Ex: HGLG11, BTC"
                value={formData.ticker}
                onChange={(e) => setFormData((prev) => ({ ...prev, ticker: e.target.value.toUpperCase() }))}
                className="ledger-input w-full font-mono uppercase"
              />
            </div>
          </div>

          {/* Asset Class & Institution */}
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label className="ledger-label block mb-1.5">Classe do Ativo *</label>
              <select
                value={formData.asset_class}
                onChange={(e) => setFormData((prev) => ({ ...prev, asset_class: e.target.value }))}
                className="ledger-input w-full"
              >
                {ASSET_CLASS_OPTIONS.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.label} — {c.hint}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label className="ledger-label block mb-1.5">Instituição / Corretora</label>
              <input
                type="text"
                placeholder="Ex: Nubank, Itaú, BTG, XP..."
                value={formData.institution}
                onChange={(e) => setFormData((prev) => ({ ...prev, institution: e.target.value }))}
                className="ledger-input w-full"
              />
            </div>
          </div>

          {/* Date, Quantity, Unit Price */}
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
            <div>
              <label className="ledger-label block mb-1.5">Data *</label>
              <input
                type="date"
                required
                value={formData.date}
                onChange={(e) => setFormData((prev) => ({ ...prev, date: e.target.value }))}
                className="ledger-input w-full font-mono tabular-nums"
              />
            </div>

            <div>
              <label className="ledger-label block mb-1.5">Quantidade (Opcional)</label>
              <input
                type="number"
                step="any"
                min="0"
                placeholder="Ex: 10"
                value={formData.quantity}
                onChange={(e) => updateQtyOrPrice('quantity', e.target.value)}
                className="ledger-input w-full font-mono tabular-nums"
              />
            </div>

            <div>
              <label className="ledger-label block mb-1.5">Preço Unit. (R$)</label>
              <input
                type="number"
                step="any"
                min="0"
                placeholder="Ex: 155,40"
                value={formData.unit_price}
                onChange={(e) => updateQtyOrPrice('unit_price', e.target.value)}
                className="ledger-input w-full font-mono tabular-nums"
              />
            </div>
          </div>

          {/* Total Amount & Optional Current Value */}
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label className="ledger-label block mb-1.5">Valor Total (R$) *</label>
              <div className="relative">
                <span className="absolute left-3 top-1/2 -translate-y-1/2 font-mono text-xs font-medium text-ink-muted">
                  R$
                </span>
                <input
                  type="number"
                  step="0.01"
                  min="0.01"
                  required
                  placeholder="0,00"
                  value={formData.amount}
                  onChange={(e) => setFormData((prev) => ({ ...prev, amount: e.target.value }))}
                  className="ledger-input w-full pl-9 font-mono font-semibold tabular-nums"
                />
              </div>
              <p className="mt-1 text-[10px] text-ink-muted">
                Calculado automaticamente se preencher quantidade e preço unitário.
              </p>
            </div>

            {formData.operation_type === 'BUY' && (
              <div>
                <label className="ledger-label block mb-1.5">Valor Atual (Opcional)</label>
                <div className="relative">
                  <span className="absolute left-3 top-1/2 -translate-y-1/2 font-mono text-xs font-medium text-ink-muted">
                    R$
                  </span>
                  <input
                    type="number"
                    step="0.01"
                    min="0"
                    placeholder="Igual ao aplicado se vazio"
                    value={formData.current_value}
                    onChange={(e) => setFormData((prev) => ({ ...prev, current_value: e.target.value }))}
                    className="ledger-input w-full pl-9 font-mono tabular-nums"
                  />
                </div>
                <p className="mt-1 text-[10px] text-ink-muted">
                  Atualize manualmente para acompanhar valorização / prejuízo.
                </p>
              </div>
            )}
          </div>

          {/* Indexer & Maturity Date (highlighted for Fixed Income / Funds) */}
          <div className={`grid grid-cols-1 sm:grid-cols-2 gap-3 ${isFixedIncomeOrFund ? 'p-3 rounded-[5px] bg-subtle/60 border border-line' : ''}`}>
            <div>
              <label className="ledger-label block mb-1.5">Indexador / Taxa (Opcional)</label>
              <input
                type="text"
                placeholder="Ex: 100% CDI, IPCA + 6,2%, 12% a.a."
                value={formData.indexer}
                onChange={(e) => setFormData((prev) => ({ ...prev, indexer: e.target.value }))}
                className="ledger-input w-full"
              />
            </div>

            <div>
              <label className="ledger-label block mb-1.5">Vencimento (Opcional)</label>
              <input
                type="date"
                value={formData.maturity_date}
                onChange={(e) => setFormData((prev) => ({ ...prev, maturity_date: e.target.value }))}
                className="ledger-input w-full font-mono tabular-nums"
              />
            </div>
          </div>

          {/* Emergency Fund Toggle */}
          {formData.operation_type === 'BUY' && (
            <label className="flex items-start gap-2.5 p-3 rounded-[5px] bg-subtle/60 border border-line cursor-pointer">
              <input
                type="checkbox"
                checked={formData.is_emergency_fund}
                onChange={(e) =>
                  setFormData((prev) => ({ ...prev, is_emergency_fund: e.target.checked }))
                }
                className="mt-0.5 rounded accent-[var(--ink-primary)]"
              />
              <span className="text-xs text-ink-secondary leading-relaxed">
                <strong className="text-ink font-semibold block">
                  Incluir na Reserva de Liquidez
                </strong>
                Soma este investimento automaticamente no cálculo de autonomia em meses para cobrir custos essenciais.
              </span>
            </label>
          )}

          {/* Notes */}
          <div>
            <label className="ledger-label block mb-1.5">Notas / Observações</label>
            <textarea
              rows={2}
              placeholder="Ex: Reserva de emergência, liquidez diária, objetivo aposentadoria..."
              value={formData.notes}
              onChange={(e) => setFormData((prev) => ({ ...prev, notes: e.target.value }))}
              className="w-full px-3 py-2 text-xs bg-surface border border-line rounded-[5px] text-ink placeholder:text-ink-muted focus:outline-none focus:border-ink resize-none transition-colors"
            />
          </div>

          {/* Info note */}
          <div className="border-l-2 border-ink bg-subtle px-3 py-2 rounded-r-[4px] text-[11px] text-ink-secondary">
            Os lançamentos de investimento ficam armazenados localmente no SQLite e <strong>não</strong> alteram o saldo de caixa / &quot;Livre para Gastar&quot; do livro de transações.
          </div>

          {/* Footer */}
          <div className="flex items-center justify-between pt-3.5 border-t border-line">
            <div>
              {editingItem && onDelete && (
                <button
                  type="button"
                  disabled={loading}
                  onClick={async () => {
                    const deleted = await onDelete(editingItem.id);
                    if (deleted !== false) onClose();
                  }}
                  className="btn-danger-ghost"
                >
                  <Trash2 className="w-3.5 h-3.5" />
                  <span>Excluir</span>
                </button>
              )}
            </div>

            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={onClose}
                disabled={loading}
                className="btn-hairline"
              >
                Cancelar
              </button>
              <button type="submit" disabled={loading} className="btn-ink">
                {loading
                  ? 'Salvando...'
                  : editingItem
                  ? 'Salvar Alterações'
                  : 'Salvar Investimento'}
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
}

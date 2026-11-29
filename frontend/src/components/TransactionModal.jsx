import React, { useState, useEffect } from 'react';
import {
  X,
  ArrowDownLeft,
  ArrowUpRight,
  Trash2,
  Repeat,
} from 'lucide-react';
import { api } from '../api';

export default function TransactionModal({
  isOpen,
  onClose,
  onSave,
  onDelete,
  onConvertToRecurring,
  categories,
  editingTx,
}) {
  const today = new Date().toISOString().split('T')[0];

  const [formData, setFormData] = useState({
    description: '',
    amount: '',
    date: today,
    type: 'EXPENSE',
    sub_type: 'REGULAR',
    category_id: '',
    payment_method: 'PIX',
    notes: '',
    learn_rule: false,
  });

  const [suggestion, setSuggestion] = useState(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');

  useEffect(() => {
    if (!isOpen) return;
    if (editingTx) {
      setFormData({
        description: editingTx.description || '',
        amount: editingTx.amount || '',
        date: editingTx.date || today,
        type: editingTx.type || 'EXPENSE',
        sub_type: editingTx.sub_type || 'REGULAR',
        category_id: editingTx.category_id || '',
        payment_method: editingTx.payment_method || 'PIX',
        notes: editingTx.notes || '',
        learn_rule: false,
      });
    } else {
      setFormData({
        description: '',
        amount: '',
        date: today,
        type: 'EXPENSE',
        sub_type: 'REGULAR',
        category_id: '',
        payment_method: 'PIX',
        notes: '',
        learn_rule: true,
      });
    }
    setSuggestion(null);
    setError('');
  }, [editingTx, isOpen]);

  // Debounced live category suggestion based on description similarity/rules
  useEffect(() => {
    if (!isOpen) return;
    const desc = formData.description.trim();
    if (!desc || desc.length < 3) {
      setSuggestion(null);
      return;
    }

    const timer = setTimeout(async () => {
      try {
        const res = await api.suggestCategory({
          description: desc,
          type: formData.type,
          amount: formData.amount ? parseFloat(formData.amount) : null,
        });
        if (res && res.category_id && Number(res.category_id) !== Number(formData.category_id)) {
          setSuggestion(res);
        } else {
          setSuggestion(null);
        }
      } catch {
        setSuggestion(null);
      }
    }, 280);

    return () => clearTimeout(timer);
  }, [formData.description, formData.type, formData.amount, isOpen]);

  if (!isOpen) return null;

  const filteredCategories = categories.filter((c) => c.type === formData.type);

  const handleSubmit = async (e) => {
    e.preventDefault();
    if (!formData.description.trim()) {
      setError('Por favor, informe a descrição');
      return;
    }
    if (!formData.amount || Number(formData.amount) <= 0) {
      setError('Por favor, informe um valor válido');
      return;
    }

    try {
      setLoading(true);
      setError('');
      await onSave({
        ...formData,
        amount: parseFloat(formData.amount),
        category_id: formData.category_id ? Number(formData.category_id) : null,
        learn_rule: Boolean(formData.learn_rule && formData.category_id),
      });
      onClose();
    } catch (err) {
      setError(err.message || 'Erro ao salvar lançamento');
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/50 backdrop-blur-[2px]">
      <div className="bg-surface border border-line-strong rounded-lg max-w-lg w-full p-5 sm:p-6 shadow-2xl max-h-[92vh] overflow-y-auto">
        {/* Header */}
        <div className="flex items-start justify-between pb-3.5 border-b border-line">
          <div>
            <span className="ledger-label block">LIVRO-RAZÃO</span>
            <h3 className="font-serif text-xl font-medium text-ink mt-0.5">
              {editingTx ? 'Editar Lançamento' : 'Novo Lançamento'}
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
          {/* Expense vs Income Switch */}
          <div className="grid grid-cols-2 p-0.5 bg-subtle border border-line rounded-[6px]">
            <button
              type="button"
              onClick={() => {
                setFormData((prev) => ({
                  ...prev,
                  type: 'EXPENSE',
                  sub_type: 'REGULAR',
                  category_id: '',
                }));
              }}
              className={`h-8 flex items-center justify-center gap-1.5 rounded-[4px] text-xs font-semibold transition-colors ${
                formData.type === 'EXPENSE'
                  ? 'bg-ink text-ink-inverse'
                  : 'text-ink-secondary hover:text-ink'
              }`}
            >
              <ArrowUpRight className="w-3.5 h-3.5" />
              <span>Saída / Despesa</span>
            </button>
            <button
              type="button"
              onClick={() => {
                setFormData((prev) => ({
                  ...prev,
                  type: 'INCOME',
                  sub_type: 'SALARY',
                  category_id: '',
                }));
              }}
              className={`h-8 flex items-center justify-center gap-1.5 rounded-[4px] text-xs font-semibold transition-colors ${
                formData.type === 'INCOME'
                  ? 'bg-ledger text-white'
                  : 'text-ink-secondary hover:text-ink'
              }`}
            >
              <ArrowDownLeft className="w-3.5 h-3.5" />
              <span>Entrada / Receita</span>
            </button>
          </div>

          {/* Subtype for Income */}
          {formData.type === 'INCOME' && (
            <div>
              <label className="ledger-label block mb-1.5">Tipo de Entrada</label>
              <div className="grid grid-cols-3 gap-2">
                {[
                  { id: 'SALARY', label: 'Salário' },
                  { id: 'ADVANCE', label: 'Adiantamento' },
                  { id: 'EXTRA', label: 'Renda Extra' },
                ].map((item) => (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => setFormData((prev) => ({ ...prev, sub_type: item.id }))}
                    className={`h-8 px-2 rounded-[5px] text-xs border text-center transition-colors ${
                      formData.sub_type === item.id
                        ? 'border-ledger bg-ledger-soft text-ledger font-semibold'
                        : 'border-line bg-surface text-ink-secondary hover:bg-subtle hover:text-ink font-medium'
                    }`}
                  >
                    {item.label}
                  </button>
                ))}
              </div>
            </div>
          )}

          {/* Description & Amount */}
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label className="ledger-label block mb-1.5">Descrição *</label>
              <input
                type="text"
                required
                placeholder="Ex: Mercado semanal, PIX..."
                value={formData.description}
                onChange={(e) => setFormData((prev) => ({ ...prev, description: e.target.value }))}
                className="ledger-input w-full"
              />
            </div>

            <div>
              <label className="ledger-label block mb-1.5">Valor (R$) *</label>
              <div className="relative">
                <span className="absolute left-3 top-1/2 -translate-y-1/2 font-mono text-xs font-medium text-ink-muted">
                  R$
                </span>
                <input
                  type="number"
                  step="0.01"
                  required
                  placeholder="0,00"
                  value={formData.amount}
                  onChange={(e) => setFormData((prev) => ({ ...prev, amount: e.target.value }))}
                  className="ledger-input w-full pl-9 font-mono font-semibold tabular-nums"
                />
              </div>
            </div>
          </div>

          {/* Date & Category */}
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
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
              <label className="ledger-label block mb-1.5">Categoria</label>
              <select
                value={formData.category_id}
                onChange={(e) => {
                  setFormData((prev) => ({ ...prev, category_id: e.target.value }));
                  setSuggestion(null);
                }}
                className="ledger-input w-full"
              >
                <option value="">Selecione uma categoria</option>
                {filteredCategories.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name} {c.is_essential ? '(Essencial)' : ''}
                  </option>
                ))}
              </select>
            </div>
          </div>

          {/* Live Suggestion Strip */}
          {suggestion && (
            <div className="border border-line-strong bg-subtle rounded-[5px] px-3 py-2 flex items-center justify-between gap-2 text-xs">
              <div className="flex items-center gap-2 min-w-0">
                <span className="stamp border-line-strong bg-surface text-ink flex-shrink-0">
                  SUGESTÃO
                </span>
                <span className="text-ink-secondary truncate">
                  <strong className="text-ink font-semibold">{suggestion.category_name}</strong>{' '}
                  <span className="text-ink-muted">({suggestion.reason})</span>
                </span>
              </div>
              <button
                type="button"
                onClick={() => {
                  setFormData((prev) => ({ ...prev, category_id: suggestion.category_id }));
                  setSuggestion(null);
                }}
                className="btn-ink h-7 px-2.5 flex-shrink-0"
              >
                Aplicar
              </button>
            </div>
          )}

          {/* Payment Method */}
          <div>
            <label className="ledger-label block mb-1.5">Meio de Pagamento</label>
            <select
              value={formData.payment_method}
              onChange={(e) => setFormData((prev) => ({ ...prev, payment_method: e.target.value }))}
              className="ledger-input w-full"
            >
              <option value="PIX">PIX</option>
              <option value="Cartão de Crédito">Cartão de Crédito</option>
              <option value="Cartão de Débito">Cartão de Débito</option>
              <option value="Boleto">Boleto Bancário</option>
              <option value="Transferência Bancária">Transferência / TED</option>
              <option value="Dinheiro">Dinheiro Físico</option>
              <option value="Outros">Outros</option>
            </select>
          </div>

          {/* Notes */}
          <div>
            <label className="ledger-label block mb-1.5">Notas / Observações</label>
            <textarea
              rows={2}
              placeholder="Ex: Compra parcelada 2/5, reembolso..."
              value={formData.notes}
              onChange={(e) => setFormData((prev) => ({ ...prev, notes: e.target.value }))}
              className="w-full px-3 py-2 text-xs bg-surface border border-line rounded-[5px] text-ink placeholder:text-ink-muted focus:outline-none focus:border-ink resize-none transition-colors"
            />
          </div>

          {/* Learn Rule & Convert to Recurring */}
          <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-2 pt-1">
            {formData.category_id ? (
              <label className="inline-flex items-center gap-2 text-xs text-ink-secondary cursor-pointer">
                <input
                  type="checkbox"
                  checked={formData.learn_rule}
                  onChange={(e) => setFormData((prev) => ({ ...prev, learn_rule: e.target.checked }))}
                  className="rounded accent-[var(--ink-primary)]"
                />
                <span>Memorizar categoria para descrições parecidas</span>
              </label>
            ) : (
              <span />
            )}

            {onConvertToRecurring && formData.description && (
              <button
                type="button"
                onClick={() => {
                  onClose();
                  onConvertToRecurring({
                    title: formData.description,
                    description: formData.description,
                    amount: formData.amount,
                    type: formData.type,
                    sub_type: formData.sub_type,
                    category_id: formData.category_id,
                    payment_method: formData.payment_method,
                    date: formData.date,
                  });
                }}
                className="inline-flex items-center gap-1.5 font-mono text-[11px] font-medium text-ink-secondary hover:text-ink underline"
              >
                <Repeat className="w-3 h-3" />
                <span>Tornar compromisso fixo →</span>
              </button>
            )}
          </div>

          {/* Footer */}
          <div className="flex items-center justify-between pt-3.5 border-t border-line">
            <div>
              {editingTx && onDelete && (
                <button
                  type="button"
                  disabled={loading}
                  onClick={async () => {
                    setLoading(true);
                    try {
                      const deleted = await onDelete(editingTx.id);
                      if (deleted !== false) onClose();
                    } finally {
                      setLoading(false);
                    }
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
                  : editingTx
                  ? 'Atualizar Lançamento'
                  : 'Salvar Lançamento'}
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
}

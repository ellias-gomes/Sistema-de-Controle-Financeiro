import React, { useState, useEffect } from 'react';
import {
  X,
  HeartHandshake,
  Home,
  Tv,
  CreditCard,
  Briefcase,
  Trash2,
  Check,
} from 'lucide-react';
import { formatCurrency } from '../utils/formatters';
import { useUIFeedback } from './ToastProvider';

const QUICK_TEMPLATES = [
  {
    id: 'personal_transfer',
    label: 'Transferência / Mimo',
    icon: HeartHandshake,
    defaults: {
      title: 'Maquiagem da Namorada',
      description: 'PIX Namorada Maquiagem',
      match_keywords: 'namorada, maquiagem',
      amount: '100',
      type: 'EXPENSE',
      sub_type: 'REGULAR',
      kind: 'FIXED_PERSONAL',
      frequency: 'MONTHLY',
      day_of_month: 15,
      payment_method: 'PIX',
      is_variable_amount: false,
      preferredCatMatch: 'Compras Pessoais',
    },
  },
  {
    id: 'fixed_bill',
    label: 'Conta Fixa / Moradia',
    icon: Home,
    defaults: {
      title: 'Aluguel & Condomínio',
      description: 'Pagamento Aluguel',
      match_keywords: 'aluguel, imobiliaria, condominio',
      amount: '',
      type: 'EXPENSE',
      sub_type: 'REGULAR',
      kind: 'FIXED_BILL',
      frequency: 'MONTHLY',
      day_of_month: 10,
      payment_method: 'Boleto',
      is_variable_amount: false,
      preferredCatMatch: 'Moradia & Contas',
    },
  },
  {
    id: 'subscription',
    label: 'Assinatura / App',
    icon: Tv,
    defaults: {
      title: 'Streaming / Assinatura',
      description: 'Assinatura Mensal',
      match_keywords: 'netflix, spotify, assinatura',
      amount: '',
      type: 'EXPENSE',
      sub_type: 'REGULAR',
      kind: 'SUBSCRIPTION',
      frequency: 'MONTHLY',
      day_of_month: 15,
      payment_method: 'Cartão de Crédito',
      is_variable_amount: false,
      preferredCatMatch: 'Assinaturas & Serviços',
    },
  },
  {
    id: 'installment',
    label: 'Parcelamento',
    icon: CreditCard,
    defaults: {
      title: 'Compra Parcelada',
      description: 'Parcela Cartão',
      match_keywords: 'parcela',
      amount: '',
      type: 'EXPENSE',
      sub_type: 'REGULAR',
      kind: 'INSTALLMENT',
      frequency: 'MONTHLY',
      day_of_month: 10,
      payment_method: 'Cartão de Crédito',
      total_installments: 12,
      is_variable_amount: false,
      preferredCatMatch: 'Compras Pessoais',
    },
  },
  {
    id: 'salary',
    label: 'Salário / Renda Fixa',
    icon: Briefcase,
    defaults: {
      title: 'Salário Mensal',
      description: 'Salário CLT / Pró-labore',
      match_keywords: 'salario, pagamento, proventos',
      amount: '',
      type: 'INCOME',
      sub_type: 'SALARY',
      kind: 'RECURRING_INCOME',
      frequency: 'MONTHLY',
      day_of_month: 5,
      payment_method: 'Transferência Bancária',
      is_variable_amount: false,
      preferredCatMatch: 'Salário Mensal',
    },
  },
];

const QUICK_DAYS = [1, 5, 10, 15, 20, 25, 30];
const WEEKDAYS = [
  { value: 0, label: 'Seg' },
  { value: 1, label: 'Ter' },
  { value: 2, label: 'Qua' },
  { value: 3, label: 'Qui' },
  { value: 4, label: 'Sex' },
  { value: 5, label: 'Sáb' },
  { value: 6, label: 'Dom' },
];

export default function RecurringModal({
  isOpen,
  onClose,
  onSave,
  onDelete,
  categories,
  editingItem,
  initialPrefill = null,
}) {
  const { confirm } = useUIFeedback();
  const today = new Date().toISOString().split('T')[0];

  const [formData, setFormData] = useState({
    title: '',
    description: '',
    match_keywords: '',
    amount: '',
    is_variable_amount: false,
    type: 'EXPENSE',
    sub_type: 'REGULAR',
    category_id: '',
    payment_method: 'PIX',
    kind: 'FIXED_PERSONAL',
    frequency: 'MONTHLY',
    day_of_month: 15,
    day_of_week: 0,
    month_of_year: 1,
    start_date: today,
    end_date: '',
    total_installments: '',
    auto_create_transaction: false,
    is_active: true,
    notes: '',
  });

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');

  useEffect(() => {
    if (!isOpen) return;
    if (editingItem) {
      setFormData({
        title: editingItem.title || '',
        description: editingItem.description || '',
        match_keywords: editingItem.match_keywords || '',
        amount: editingItem.amount || '',
        is_variable_amount: Boolean(editingItem.is_variable_amount),
        type: editingItem.type || 'EXPENSE',
        sub_type: editingItem.sub_type || 'REGULAR',
        category_id: editingItem.category_id || '',
        payment_method: editingItem.payment_method || 'PIX',
        kind: editingItem.kind || 'FIXED_PERSONAL',
        frequency: editingItem.frequency || 'MONTHLY',
        day_of_month: editingItem.day_of_month || 15,
        day_of_week: editingItem.day_of_week ?? 0,
        month_of_year: editingItem.month_of_year || 1,
        start_date: editingItem.start_date || today,
        end_date: editingItem.end_date || '',
        total_installments: editingItem.total_installments || '',
        auto_create_transaction: Boolean(editingItem.auto_create_transaction),
        is_active: editingItem.is_active !== false,
        notes: editingItem.notes || '',
      });
    } else if (initialPrefill) {
      const dayFromDate = initialPrefill.date
        ? parseInt(initialPrefill.date.split('-')[2], 10) || 15
        : 15;
      setFormData({
        title: initialPrefill.title || initialPrefill.description || '',
        description: initialPrefill.description || initialPrefill.title || '',
        match_keywords: initialPrefill.match_keywords || '',
        amount: initialPrefill.amount || '',
        is_variable_amount: Boolean(initialPrefill.is_variable_amount),
        type: initialPrefill.type || 'EXPENSE',
        sub_type: initialPrefill.sub_type || 'REGULAR',
        category_id: initialPrefill.category_id || '',
        payment_method: initialPrefill.payment_method || 'PIX',
        kind: initialPrefill.type === 'INCOME' ? 'RECURRING_INCOME' : 'FIXED_PERSONAL',
        frequency: 'MONTHLY',
        day_of_month: initialPrefill.day_of_month || dayFromDate,
        day_of_week: 0,
        month_of_year: 1,
        start_date: initialPrefill.date || today,
        end_date: '',
        total_installments: '',
        auto_create_transaction: false,
        is_active: true,
        notes: initialPrefill.notes || '',
      });
    } else {
      setFormData({
        title: '',
        description: '',
        match_keywords: '',
        amount: '',
        is_variable_amount: false,
        type: 'EXPENSE',
        sub_type: 'REGULAR',
        category_id: '',
        payment_method: 'PIX',
        kind: 'FIXED_PERSONAL',
        frequency: 'MONTHLY',
        day_of_month: 15,
        day_of_week: 0,
        month_of_year: 1,
        start_date: today,
        end_date: '',
        total_installments: '',
        auto_create_transaction: false,
        is_active: true,
        notes: '',
      });
    }
    setError('');
  }, [editingItem, initialPrefill, isOpen]);

  if (!isOpen) return null;

  const applyTemplate = (tpl) => {
    const def = tpl.defaults;
    const matchedCat = categories.find(
      (c) =>
        c.type === def.type &&
        c.name.toLowerCase().includes((def.preferredCatMatch || '').toLowerCase())
    );
    setFormData((prev) => ({
      ...prev,
      title: def.title,
      description: def.description,
      match_keywords: def.match_keywords,
      amount: def.amount || prev.amount,
      type: def.type,
      sub_type: def.sub_type,
      kind: def.kind,
      frequency: def.frequency,
      day_of_month: def.day_of_month,
      payment_method: def.payment_method,
      total_installments: def.total_installments || '',
      is_variable_amount: def.is_variable_amount,
      category_id: matchedCat ? matchedCat.id : '',
    }));
  };

  const filteredCategories = categories.filter((c) => c.type === formData.type);
  const selectedCategory = categories.find((c) => Number(c.id) === Number(formData.category_id));

  const numAmount = parseFloat(formData.amount) || 0;
  let monthlyEq = numAmount;
  let annualEq = numAmount * 12;
  if (formData.frequency === 'WEEKLY') {
    monthlyEq = numAmount * 4.3333;
    annualEq = numAmount * 52;
  } else if (formData.frequency === 'BIWEEKLY') {
    monthlyEq = numAmount * 2;
    annualEq = numAmount * 24;
  } else if (formData.frequency === 'YEARLY') {
    monthlyEq = numAmount / 12;
    annualEq = numAmount;
  }

  const getSchedulePhrase = () => {
    if (formData.frequency === 'MONTHLY') {
      return `Todo dia ${formData.day_of_month || 15} de cada mês`;
    }
    if (formData.frequency === 'BIWEEKLY') {
      const d1 = Math.min(Number(formData.day_of_month || 5), 15);
      return `Quinzenalmente (dias ${d1} e ${d1 + 15})`;
    }
    if (formData.frequency === 'WEEKLY') {
      const wd =
        WEEKDAYS.find((w) => w.value === Number(formData.day_of_week))?.label || 'Segunda';
      return `Toda semana (${wd})`;
    }
    return `Anualmente no dia ${formData.day_of_month || 15}/${String(
      formData.month_of_year || 1
    ).padStart(2, '0')}`;
  };

  const handleSubmit = async (e) => {
    e.preventDefault();
    if (!formData.title.trim()) {
      setError('Informe um título para identificar a recorrência.');
      return;
    }
    if (!formData.amount || Number(formData.amount) <= 0) {
      setError('Informe um valor válido maior que zero.');
      return;
    }

    try {
      setLoading(true);
      setError('');
      await onSave(
        {
          title: formData.title.trim(),
          description: (formData.description || formData.title).trim(),
          match_keywords: formData.match_keywords ? formData.match_keywords.trim() : null,
          amount: parseFloat(formData.amount),
          is_variable_amount: Boolean(formData.is_variable_amount),
          type: formData.type,
          sub_type: formData.sub_type || 'REGULAR',
          category_id: formData.category_id ? Number(formData.category_id) : null,
          payment_method: formData.payment_method || 'PIX',
          kind: formData.kind,
          frequency: formData.frequency,
          day_of_month: Number(formData.day_of_month) || 15,
          day_of_week: formData.frequency === 'WEEKLY' ? Number(formData.day_of_week) : null,
          month_of_year: formData.frequency === 'YEARLY' ? Number(formData.month_of_year) : null,
          start_date: formData.start_date || today,
          end_date: formData.end_date || null,
          total_installments: formData.total_installments
            ? Number(formData.total_installments)
            : null,
          auto_create_transaction: Boolean(formData.auto_create_transaction),
          is_active: Boolean(formData.is_active),
          notes: formData.notes || null,
          ...(!editingItem && initialPrefill?.source_transaction_id
            ? { source_transaction_id: Number(initialPrefill.source_transaction_id) }
            : {}),
        },
        editingItem?.id
      );
      onClose();
    } catch (err) {
      setError(err.message || 'Erro ao salvar recorrência.');
    } finally {
      setLoading(false);
    }
  };

  const handleDeleteClick = async () => {
    if (!editingItem || !onDelete) return;
    const ok = await confirm({
      title: 'Excluir compromisso recorrente?',
      message: `Deseja remover "${editingItem.title}"?\nOs lançamentos já confirmados no livro-razão serão preservados.`,
      confirmText: 'Excluir Regra',
      variant: 'danger',
    });
    if (!ok) return;

    setLoading(true);
    try {
      await onDelete(editingItem.id);
      onClose();
    } catch (err) {
      setError(err.message || 'Erro ao excluir recorrência.');
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-3 sm:p-4 bg-black/50 backdrop-blur-[2px]">
      <div className="bg-surface border border-line-strong rounded-lg max-w-2xl w-full shadow-2xl flex flex-col max-h-[90vh] overflow-hidden">
        {/* Pinned Header */}
        <div className="flex items-start justify-between px-6 py-4 border-b border-line flex-shrink-0">
          <div>
            <span className="ledger-label block">PROGRAMAÇÃO PERIÓDICA</span>
            <h3 className="font-serif text-xl font-medium text-ink mt-0.5">
              {editingItem ? 'Editar Compromisso Fixo' : 'Novo Compromisso Fixo'}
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

        {/* Scrollable Body */}
        <div className="flex-1 overflow-y-auto px-6 py-4 space-y-4">
          {/* Quick Preset Templates (Architectural Hairline Tiles) */}
          {!editingItem && (
            <div>
              <span className="ledger-label block mb-2">Modelos Rápidos</span>
              <div className="grid grid-cols-2 sm:grid-cols-5 gap-2">
                {QUICK_TEMPLATES.map((tpl) => {
                  const Icon = tpl.icon;
                  return (
                    <button
                      key={tpl.id}
                      type="button"
                      onClick={() => applyTemplate(tpl)}
                      className="p-2.5 rounded-[5px] border border-line bg-surface hover:bg-subtle hover:border-line-strong text-left transition-colors"
                    >
                      <Icon className="w-3.5 h-3.5 text-ink-muted mb-1.5" />
                      <span className="text-[11px] font-semibold leading-tight text-ink block">
                        {tpl.label}
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          {error && (
            <div className="p-3 rounded-[5px] bg-danger-soft border border-danger/30 text-danger text-xs font-medium">
              {error}
            </div>
          )}

          <form id="recurring-modal-form" onSubmit={handleSubmit} className="space-y-4">
          {/* Nature Switch & Kind */}
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label className="ledger-label block mb-1.5">Natureza</label>
              <div className="grid grid-cols-2 p-0.5 bg-subtle border border-line rounded-[6px]">
                <button
                  type="button"
                  onClick={() =>
                    setFormData((prev) => ({
                      ...prev,
                      type: 'EXPENSE',
                      kind: prev.kind === 'RECURRING_INCOME' ? 'FIXED_PERSONAL' : prev.kind,
                      category_id: '',
                    }))
                  }
                  className={`h-8 rounded-[4px] text-xs font-semibold transition-colors ${
                    formData.type === 'EXPENSE'
                      ? 'bg-ink text-ink-inverse'
                      : 'text-ink-secondary hover:text-ink'
                  }`}
                >
                  Custo / Saída (-)
                </button>
                <button
                  type="button"
                  onClick={() =>
                    setFormData((prev) => ({
                      ...prev,
                      type: 'INCOME',
                      kind: 'RECURRING_INCOME',
                      sub_type: 'SALARY',
                      category_id: '',
                    }))
                  }
                  className={`h-8 rounded-[4px] text-xs font-semibold transition-colors ${
                    formData.type === 'INCOME'
                      ? 'bg-ledger text-white'
                      : 'text-ink-secondary hover:text-ink'
                  }`}
                >
                  Receita Fixa (+)
                </button>
              </div>
            </div>

            <div>
              <label className="ledger-label block mb-1.5">Classificação</label>
              <select
                value={formData.kind}
                onChange={(e) => setFormData((prev) => ({ ...prev, kind: e.target.value }))}
                className="ledger-input w-full"
              >
                {formData.type === 'EXPENSE' ? (
                  <>
                    <option value="FIXED_PERSONAL">
                      Compromisso Pessoal / Transferência / Mesada
                    </option>
                    <option value="FIXED_BILL">Conta Fixa Essencial (Aluguel, Luz, Internet)</option>
                    <option value="SUBSCRIPTION">Assinatura / Streaming / Mensalidade</option>
                    <option value="INSTALLMENT">Parcelamento com Prazo Definido</option>
                  </>
                ) : (
                  <option value="RECURRING_INCOME">
                    Receita / Salário / Adiantamento Recorrente
                  </option>
                )}
              </select>
            </div>
          </div>

          {/* Title & Amount */}
          <div className="grid grid-cols-1 sm:grid-cols-12 gap-3">
            <div className="sm:col-span-7">
              <label className="ledger-label block mb-1.5">Nome do Compromisso *</label>
              <input
                type="text"
                required
                placeholder="Ex: Maquiagem da Namorada, Aluguel..."
                value={formData.title}
                onChange={(e) =>
                  setFormData((prev) => ({
                    ...prev,
                    title: e.target.value,
                    description: prev.description || e.target.value,
                  }))
                }
                className="ledger-input w-full"
              />
            </div>

            <div className="sm:col-span-5">
              <label className="ledger-label block mb-1.5">Valor Programado (R$) *</label>
              <div className="relative">
                <span className="absolute left-3 top-1/2 -translate-y-1/2 font-mono text-xs font-medium text-ink-muted">
                  R$
                </span>
                <input
                  type="number"
                  step="0.01"
                  required
                  placeholder="100.00"
                  value={formData.amount}
                  onChange={(e) => setFormData((prev) => ({ ...prev, amount: e.target.value }))}
                  className="ledger-input w-full pl-9 font-mono font-semibold tabular-nums"
                />
              </div>
            </div>
          </div>

          {/* Frequency & Interactive Day Selector */}
          <div className="p-3.5 rounded-md bg-subtle/60 border border-line space-y-3">
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <div>
                <label className="ledger-label block mb-1.5">Frequência</label>
                <select
                  value={formData.frequency}
                  onChange={(e) => setFormData((prev) => ({ ...prev, frequency: e.target.value }))}
                  className="ledger-input w-full"
                >
                  <option value="MONTHLY">Mensal (Todo mês)</option>
                  <option value="BIWEEKLY">Quinzenal (2x por mês)</option>
                  <option value="WEEKLY">Semanal (Toda semana)</option>
                  <option value="YEARLY">Anual (1x por ano)</option>
                </select>
              </div>

              {formData.frequency !== 'WEEKLY' ? (
                <div>
                  <label className="ledger-label block mb-1.5">Dia do Vencimento (1 a 31)</label>
                  <div className="flex items-center gap-1.5">
                    <input
                      type="number"
                      min="1"
                      max="31"
                      value={formData.day_of_month}
                      onChange={(e) =>
                        setFormData((prev) => ({
                          ...prev,
                          day_of_month: Math.max(1, Math.min(31, Number(e.target.value) || 1)),
                        }))
                      }
                      className="ledger-input w-14 px-1.5 text-center font-mono font-semibold tabular-nums flex-shrink-0"
                    />
                    <div className="flex items-center gap-1 flex-wrap sm:flex-nowrap">
                      {QUICK_DAYS.map((d) => (
                        <button
                          key={d}
                          type="button"
                          onClick={() => setFormData((prev) => ({ ...prev, day_of_month: d }))}
                          className={`px-1.5 py-1 rounded-[4px] font-mono text-[10px] font-medium border tabular-nums transition-colors ${
                            Number(formData.day_of_month) === d
                              ? 'bg-ink text-ink-inverse border-ink'
                              : 'bg-surface text-ink-secondary border-line hover:bg-subtle hover:text-ink'
                          }`}
                        >
                          {String(d).padStart(2, '0')}
                        </button>
                      ))}
                    </div>
                  </div>
                </div>
              ) : (
                <div>
                  <label className="ledger-label block mb-1.5">Dia da Semana</label>
                  <div className="flex flex-wrap gap-1">
                    {WEEKDAYS.map((w) => (
                      <button
                        key={w.value}
                        type="button"
                        onClick={() => setFormData((prev) => ({ ...prev, day_of_week: w.value }))}
                        className={`px-2 py-1 rounded-[4px] font-mono text-[11px] border transition-colors ${
                          Number(formData.day_of_week) === w.value
                            ? 'bg-ink text-ink-inverse border-ink font-semibold'
                            : 'bg-surface text-ink-secondary border-line hover:bg-subtle hover:text-ink'
                        }`}
                      >
                        {w.label}
                      </button>
                    ))}
                  </div>
                </div>
              )}
            </div>
          </div>

          {/* Category, Payment Method & Installments */}
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
            <div>
              <label className="ledger-label block mb-1.5">Categoria Associada</label>
              <select
                value={formData.category_id}
                onChange={(e) => setFormData((prev) => ({ ...prev, category_id: e.target.value }))}
                className="ledger-input w-full"
              >
                <option value="">Selecione categoria...</option>
                {filteredCategories.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name} {c.is_essential ? '(Essencial)' : ''}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label className="ledger-label block mb-1.5">Meio de Pagamento</label>
              <select
                value={formData.payment_method}
                onChange={(e) =>
                  setFormData((prev) => ({ ...prev, payment_method: e.target.value }))
                }
                className="ledger-input w-full"
              >
                <option value="PIX">PIX</option>
                <option value="Cartão de Crédito">Cartão de Crédito</option>
                <option value="Débito Automático">Débito Automático</option>
                <option value="Boleto">Boleto Bancário</option>
                <option value="Transferência Bancária">Transferência / TED</option>
                <option value="Dinheiro">Dinheiro</option>
              </select>
            </div>

            <div>
              <label className="ledger-label block mb-1.5">Duração (Parcelas)</label>
              <input
                type="number"
                min="1"
                max="360"
                placeholder="Contínuo (sem fim)"
                value={formData.total_installments}
                onChange={(e) =>
                  setFormData((prev) => ({ ...prev, total_installments: e.target.value }))
                }
                className="ledger-input w-full font-mono tabular-nums"
              />
            </div>
          </div>

          {/* Keywords for Bank Reconciliation & Start Date */}
          <div className="grid grid-cols-1 sm:grid-cols-12 gap-3">
            <div className="sm:col-span-8">
              <label className="ledger-label block mb-1.5">
                Palavras-chave no Extrato (conciliação)
              </label>
              <input
                type="text"
                placeholder="Ex: maria clara, maquiagem, sephora (separadas por vírgula)"
                value={formData.match_keywords}
                onChange={(e) =>
                  setFormData((prev) => ({ ...prev, match_keywords: e.target.value }))
                }
                className="ledger-input w-full"
              />
            </div>
            <div className="sm:col-span-4">
              <label className="ledger-label block mb-1.5">Início da Vigência</label>
              <input
                type="date"
                value={formData.start_date}
                onChange={(e) => setFormData((prev) => ({ ...prev, start_date: e.target.value }))}
                className="ledger-input w-full font-mono tabular-nums"
              />
            </div>
          </div>

          {/* Toggles: Variable amount & Auto-create */}
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
            <label className="flex items-start gap-2.5 p-3 rounded-[5px] bg-subtle/60 border border-line cursor-pointer">
              <input
                type="checkbox"
                checked={formData.is_variable_amount}
                onChange={(e) =>
                  setFormData((prev) => ({ ...prev, is_variable_amount: e.target.checked }))
                }
                className="mt-0.5 rounded accent-[var(--ink-primary)]"
              />
              <span className="text-xs text-ink-secondary leading-relaxed">
                <strong className="text-ink font-semibold block">Valor aproximado / variável</strong>
                Permite variação maior ao conciliar (ex: conta de luz). O valor previsto se adapta automaticamente ao último lançamento real.
              </span>
            </label>

            <label className="flex items-start gap-2.5 p-3 rounded-[5px] bg-subtle/60 border border-line cursor-pointer">
              <input
                type="checkbox"
                checked={formData.auto_create_transaction}
                onChange={(e) =>
                  setFormData((prev) => ({ ...prev, auto_create_transaction: e.target.checked }))
                }
                className="mt-0.5 rounded accent-[var(--ink-primary)]"
              />
              <span className="text-xs text-ink-secondary leading-relaxed">
                <strong className="text-ink font-semibold block">Lançar automaticamente no dia</strong>
                Se desmarcado, fica pendente na agenda para confirmação manual.
              </span>
            </label>
          </div>

          {/* Standing-Order Summary Slip */}
          <div className="border-l-2 border-ink bg-subtle px-4 py-3 rounded-r-[4px] text-xs text-ink-secondary space-y-1 leading-relaxed">
            <span className="ledger-label block text-ink">RESUMO DA ORDEM RECORRENTE</span>
            <p>
              {getSchedulePhrase()}, {formData.type === 'EXPENSE' ? 'saída prevista' : 'entrada prevista'} de{' '}
              <strong className="font-mono text-ink tabular-nums">
                {formatCurrency(numAmount, true)}
              </strong>
              {formData.title ? (
                <>
                  {' '}para <strong className="text-ink">"{formData.title}"</strong>
                </>
              ) : null}{' '}
              via <strong className="text-ink">{formData.payment_method}</strong>
              {selectedCategory ? (
                <>
                  {' '}em <strong className="text-ink">{selectedCategory.name}</strong>
                </>
              ) : null}
              . Impacto:{' '}
              <strong className="font-mono text-ink tabular-nums">
                {formatCurrency(monthlyEq, true)}/mês
              </strong>{' '}
              (<strong className="font-mono text-ink tabular-nums">{formatCurrency(annualEq, true)}/ano</strong>).
            </p>
          </div>

          </form>
        </div>

        {/* Pinned Footer Buttons */}
        <div className="flex items-center justify-between px-6 py-3.5 border-t border-line bg-elevated flex-shrink-0">
          <div>
            {editingItem && onDelete && (
              <button
                type="button"
                disabled={loading}
                onClick={handleDeleteClick}
                className="btn-danger-ghost"
              >
                <Trash2 className="w-3.5 h-3.5" />
                <span>Excluir Regra</span>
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
            <button
              type="submit"
              form="recurring-modal-form"
              disabled={loading}
              className="btn-ink"
            >
              <Check className="w-3.5 h-3.5" />
              <span>
                {loading
                  ? 'Salvando...'
                  : editingItem
                  ? 'Salvar Alterações'
                  : 'Criar Recorrência'}
              </span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

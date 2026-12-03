import React, { useState, useEffect } from 'react';
import {
  Plus,
  Edit3,
  Trash2,
  Check,
  X,
  RefreshCw,
  ToggleLeft,
  ToggleRight,
} from 'lucide-react';
import CategoryIcon, {
  AVAILABLE_CATEGORY_ICONS,
  CategoryDot,
  CategoryMark,
} from '../utils/categoryIcons';
import { api } from '../api';
import { useUIFeedback } from './ToastProvider';

const PRESET_COLORS = [
  '#0F6A4B',
  '#2554C7',
  '#B93829',
  '#B87D1E',
  '#7A3E65',
  '#1F6E7A',
  '#556B2F',
  '#C2593F',
  '#4F46E5',
  '#0D9488',
  '#78716C',
  '#27272A',
];

export default function CategoriesView({
  categories,
  onSaveCategory,
  onDeleteCategory,
  onRefreshNeeded,
}) {
  const { toast, confirm } = useUIFeedback();
  const [section, setSection] = useState('categories'); // 'categories' | 'rules'
  const [activeTab, setActiveTab] = useState('EXPENSE');
  const [modalOpen, setModalOpen] = useState(false);
  const [editingCategory, setEditingCategory] = useState(null);

  const [formData, setFormData] = useState({
    name: '',
    type: 'EXPENSE',
    color: '#0F6A4B',
    icon: 'Tag',
    is_essential: false,
    is_invoice: false,
  });
  const [error, setError] = useState('');

  // Categorization Rules state
  const [rules, setRules] = useState([]);
  const [loadingRules, setLoadingRules] = useState(false);
  const [ruleModalOpen, setRuleModalOpen] = useState(false);
  const [reprocessing, setReprocessing] = useState(false);
  const [ruleForm, setRuleForm] = useState({
    pattern: '',
    match_type: 'CONTAINS',
    category_id: '',
    type_filter: '',
    priority: 15,
  });

  const filtered = categories.filter((c) => c.type === activeTab);

  const loadRules = async () => {
    setLoadingRules(true);
    try {
      const data = await api.getCategorizationRules();
      setRules(data || []);
    } catch (err) {
      toast.error(err.message || 'Erro ao carregar regras de categorização.');
    } finally {
      setLoadingRules(false);
    }
  };

  useEffect(() => {
    if (section === 'rules') {
      loadRules();
    }
  }, [section]);

  const handleOpenModal = (cat = null) => {
    if (cat) {
      setEditingCategory(cat);
      setFormData({
        name: cat.name,
        type: cat.type,
        color: cat.color,
        icon: cat.icon || 'Tag',
        is_essential: Boolean(cat.is_essential),
        is_invoice: Boolean(cat.is_invoice),
      });
    } else {
      setEditingCategory(null);
      setFormData({
        name: '',
        type: activeTab,
        color: PRESET_COLORS[Math.floor(Math.random() * PRESET_COLORS.length)],
        icon: 'Tag',
        is_essential: activeTab === 'EXPENSE',
        is_invoice: false,
      });
    }
    setError('');
    setModalOpen(true);
  };

  const handleSubmit = async (e) => {
    e.preventDefault();
    if (!formData.name.trim()) {
      setError('Informe o nome da categoria');
      return;
    }

    try {
      setError('');
      await onSaveCategory(formData, editingCategory?.id);
      toast.success(editingCategory ? 'Categoria atualizada!' : 'Nova categoria criada!');
      setModalOpen(false);
    } catch (err) {
      setError(err.message || 'Erro ao salvar categoria');
    }
  };

  const handleDeleteCategoryClick = async (cat) => {
    const ok = await confirm({
      title: `Excluir categoria "${cat.name}"?`,
      message:
        'As transações existentes vinculadas a esta categoria serão preservadas e ficarão como "Sem Categoria".',
      confirmLabel: 'Excluir Categoria',
      variant: 'danger',
    });
    if (!ok) return;
    try {
      await onDeleteCategory(cat.id);
      toast.success(`Categoria "${cat.name}" removida.`);
    } catch (err) {
      toast.error(err.message || 'Erro ao excluir categoria.');
    }
  };

  const handleCreateRule = async (e) => {
    e.preventDefault();
    if (!ruleForm.pattern.trim() || !ruleForm.category_id) {
      toast.warning('Informe o padrão de texto e selecione uma categoria.');
      return;
    }
    try {
      await api.createCategorizationRule({
        pattern: ruleForm.pattern.trim(),
        match_type: ruleForm.match_type,
        category_id: Number(ruleForm.category_id),
        type_filter: ruleForm.type_filter || null,
        priority: Number(ruleForm.priority) || 10,
        is_active: true,
      });
      toast.success('Regra automática criada com sucesso!');
      setRuleModalOpen(false);
      setRuleForm({
        pattern: '',
        match_type: 'CONTAINS',
        category_id: '',
        type_filter: '',
        priority: 15,
      });
      await loadRules();
    } catch (err) {
      toast.error(err.message || 'Erro ao criar regra.');
    }
  };

  const handleToggleRule = async (rule) => {
    try {
      await api.updateCategorizationRule(rule.id, { is_active: !rule.is_active });
      await loadRules();
      toast.info(
        !rule.is_active ? `Regra "${rule.pattern}" ativada.` : `Regra "${rule.pattern}" pausada.`
      );
    } catch (err) {
      toast.error(err.message || 'Erro ao atualizar regra.');
    }
  };

  const handleDeleteRule = async (rule) => {
    const ok = await confirm({
      title: 'Remover regra automática?',
      message: `Deseja excluir a regra "${rule.pattern}" → ${rule.category_name}?`,
      confirmLabel: 'Excluir Regra',
      variant: 'danger',
    });
    if (!ok) return;
    try {
      await api.deleteCategorizationRule(rule.id);
      await loadRules();
      toast.success('Regra removida.');
    } catch (err) {
      toast.error(err.message || 'Erro ao remover regra.');
    }
  };

  const handleReprocessUncategorized = async () => {
    setReprocessing(true);
    try {
      const res = await api.reprocessUncategorized(0.6);
      toast.success(
        res.message || `${res.categorized_count} lançamentos categorizados automaticamente!`
      );
      if (onRefreshNeeded) onRefreshNeeded();
    } catch (err) {
      toast.error(err.message || 'Erro ao reprocessar lançamentos.');
    } finally {
      setReprocessing(false);
    }
  };

  return (
    <div className="space-y-5">
      {/* Top Toolbar */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
        {/* Section Switcher */}
        <div className="inline-flex items-center bg-subtle p-0.5 rounded-[6px] border border-line w-fit">
          <button
            type="button"
            onClick={() => setSection('categories')}
            className={`h-7 px-3 rounded-[4px] text-xs transition-colors border ${
              section === 'categories'
                ? 'bg-surface text-ink border-line shadow-sm font-semibold'
                : 'border-transparent text-ink-secondary hover:text-ink font-medium'
            }`}
          >
            Categorias ({categories.length})
          </button>
          <button
            type="button"
            onClick={() => setSection('rules')}
            className={`h-7 px-3 rounded-[4px] text-xs transition-colors border ${
              section === 'rules'
                ? 'bg-surface text-ink border-line shadow-sm font-semibold'
                : 'border-transparent text-ink-secondary hover:text-ink font-medium'
            }`}
          >
            Regras de Classificação
          </button>
        </div>

        {/* Right Controls */}
        {section === 'categories' ? (
          <div className="flex flex-wrap items-center gap-2">
            <div className="inline-flex items-center bg-subtle p-0.5 rounded-[6px] border border-line">
              <button
                type="button"
                onClick={() => setActiveTab('EXPENSE')}
                className={`h-7 px-3 rounded-[4px] text-xs transition-colors border ${
                  activeTab === 'EXPENSE'
                    ? 'bg-surface text-ink border-line shadow-sm font-semibold'
                    : 'border-transparent text-ink-secondary hover:text-ink font-medium'
                }`}
              >
                Saídas ({categories.filter((c) => c.type === 'EXPENSE').length})
              </button>
              <button
                type="button"
                onClick={() => setActiveTab('INCOME')}
                className={`h-7 px-3 rounded-[4px] text-xs transition-colors border ${
                  activeTab === 'INCOME'
                    ? 'bg-surface text-ledger border-line shadow-sm font-semibold'
                    : 'border-transparent text-ink-secondary hover:text-ink font-medium'
                }`}
              >
                Entradas ({categories.filter((c) => c.type === 'INCOME').length})
              </button>
            </div>

            <button type="button" onClick={() => handleOpenModal()} className="btn-ink">
              <Plus className="w-3.5 h-3.5" />
              <span>Nova Categoria</span>
            </button>
          </div>
        ) : (
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={handleReprocessUncategorized}
              disabled={reprocessing}
              className="btn-hairline"
            >
              <RefreshCw
                className={`w-3.5 h-3.5 text-ink-secondary ${reprocessing ? 'animate-spin' : ''}`}
              />
              <span>{reprocessing ? 'Classificando...' : 'Classificar Sem Categoria'}</span>
            </button>
            <button type="button" onClick={() => setRuleModalOpen(true)} className="btn-ink">
              <Plus className="w-3.5 h-3.5" />
              <span>Nova Regra</span>
            </button>
          </div>
        )}
      </div>

      {section === 'categories' ? (
        <>
          {/* Editorial Footnote on Essential Flag */}
          <div className="border-l-2 border-ink bg-subtle/60 px-4 py-2.5 text-xs text-ink-secondary rounded-r-[4px] leading-relaxed">
            <strong className="text-ink font-semibold">Classificação Essencial: </strong>
            Categorias marcadas como <span className="font-mono text-[10px] uppercase border border-line bg-surface px-1 rounded-[2px] text-ink">ESSENCIAL</span> compõem a parcela de necessidades na regra 50/30/20 e calibram sua Reserva de Liquidez e Projeção Inflacionária.
          </div>

          {/* Categories Grid */}
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3.5">
            {filtered.map((cat) => (
              <div
                key={cat.id}
                className="ledger-panel p-3.5 flex items-center justify-between gap-3 hover:border-line-strong transition-colors"
              >
                <div className="flex items-center gap-3 min-w-0">
                  <CategoryMark name={cat.icon} color={cat.color} />
                  <div className="min-w-0">
                    <p className="text-xs sm:text-sm font-semibold text-ink truncate">{cat.name}</p>
                    <div className="flex items-center gap-2 mt-0.5">
                      <span className="font-mono text-[10px] uppercase text-ink-muted">
                        {cat.type === 'INCOME' ? 'Entrada' : 'Saída'}
                      </span>
                      {cat.is_essential && (
                        <span className="font-mono text-[9px] uppercase tracking-wider border border-line bg-subtle px-1 rounded-[2px] text-ink-secondary">
                          ESSENCIAL
                        </span>
                      )}
                      {cat.is_invoice && (
                        <span className="font-mono text-[9px] uppercase tracking-wider border border-line-strong bg-subtle px-1 rounded-[2px] text-ink">
                          FATURA
                        </span>
                      )}
                    </div>
                  </div>
                </div>

                {/* Actions */}
                <div className="flex items-center gap-1 flex-shrink-0">
                  <button
                    type="button"
                    onClick={() => handleOpenModal(cat)}
                    title="Editar Categoria"
                    className="p-1.5 rounded-[4px] text-ink-muted hover:text-ink hover:bg-subtle transition-colors"
                  >
                    <Edit3 className="w-3.5 h-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => handleDeleteCategoryClick(cat)}
                    title="Excluir Categoria"
                    className="p-1.5 rounded-[4px] text-ink-muted hover:text-danger hover:bg-danger-soft transition-colors"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>
            ))}
          </div>
        </>
      ) : (
        /* Deterministic Categorization Rules Section */
        <div className="space-y-4">
          <div className="border-l-2 border-ink bg-subtle/60 px-4 py-2.5 text-xs text-ink-secondary rounded-r-[4px] leading-relaxed">
            <strong className="text-ink font-semibold">Regras Determinísticas & Histórico: </strong>
            Ao categorizar um lançamento ou importar um extrato, o parser normaliza códigos bancários (datas, NSU, prefixos PIX) e registra os padrões abaixo para leitura instantânea.
          </div>

          <div className="ledger-strip">
            {loadingRules ? (
              <div className="p-10 text-center font-mono text-xs text-ink-muted">
                Carregando regras de classificação...
              </div>
            ) : rules.length === 0 ? (
              <div className="p-10 text-center space-y-2">
                <p className="font-serif text-base font-medium text-ink">
                  Nenhuma regra cadastrada
                </p>
                <p className="text-xs text-ink-muted max-w-md mx-auto">
                  Crie uma regra manual (ex.: "UBER" → Transporte) ou categorize seus lançamentos no livro-razão para memorizar automaticamente.
                </p>
              </div>
            ) : (
              <div className="overflow-x-auto">
                <table className="w-full text-left border-collapse">
                  <thead>
                    <tr className="border-b border-line bg-subtle font-mono text-[10px] font-medium text-ink-muted uppercase tracking-[0.12em]">
                      <th className="py-2.5 px-4">Padrão</th>
                      <th className="py-2.5 px-4">Modo de Busca</th>
                      <th className="py-2.5 px-4">Categoria Destino</th>
                      <th className="py-2.5 px-4 text-center">Aplicações</th>
                      <th className="py-2.5 px-4 text-center">Status</th>
                      <th className="py-2.5 px-4 text-right">Ações</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-line text-xs">
                    {rules.map((r) => (
                      <tr key={r.id} className="hover:bg-subtle/60 transition-colors">
                        <td className="py-2.5 px-4">
                          <code className="font-mono text-xs font-medium bg-subtle px-2 py-0.5 rounded-[3px] border border-line text-ink">
                            {r.pattern}
                          </code>
                        </td>
                        <td className="py-2.5 px-4 text-ink-secondary">
                          {r.match_type === 'CONTAINS' && 'Contém texto'}
                          {r.match_type === 'EXACT' && 'Texto exato'}
                          {r.match_type === 'STARTS_WITH' && 'Começa com'}
                          {r.match_type === 'REGEX' && 'Expressão Regular'}
                        </td>
                        <td className="py-2.5 px-4">
                          <div className="inline-flex items-center gap-2 font-medium text-ink">
                            <CategoryDot color={r.category_color || '#8A867E'} />
                            <span>{r.category_name || 'Categoria'}</span>
                          </div>
                        </td>
                        <td className="py-2.5 px-4 text-center font-mono text-ink-secondary tabular-nums">
                          {r.usage_count}x
                        </td>
                        <td className="py-2.5 px-4 text-center">
                          <button
                            type="button"
                            onClick={() => handleToggleRule(r)}
                            className={`stamp cursor-pointer ${
                              r.is_active
                                ? 'border-ledger/40 bg-ledger-soft text-ledger'
                                : 'border-line bg-subtle text-ink-muted'
                            }`}
                          >
                            {r.is_active ? (
                              <>
                                <ToggleRight className="w-3.5 h-3.5" /> ATIVA
                              </>
                            ) : (
                              <>
                                <ToggleLeft className="w-3.5 h-3.5" /> PAUSADA
                              </>
                            )}
                          </button>
                        </td>
                        <td className="py-2.5 px-4 text-right">
                          <button
                            type="button"
                            onClick={() => handleDeleteRule(r)}
                            className="p-1.5 rounded-[4px] text-ink-muted hover:text-danger hover:bg-danger-soft transition-colors"
                            title="Excluir regra"
                          >
                            <Trash2 className="w-3.5 h-3.5" />
                          </button>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </div>
        </div>
      )}

      {/* Modal Add / Edit Category */}
      {modalOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/50 backdrop-blur-[2px]">
          <div className="bg-surface border border-line-strong rounded-lg max-w-md w-full p-5 shadow-2xl max-h-[90vh] overflow-y-auto">
            <div className="flex items-start justify-between pb-3 border-b border-line">
              <div>
                <span className="ledger-label block">PLANO DE CONTAS</span>
                <h3 className="font-serif text-lg font-medium text-ink mt-0.5">
                  {editingCategory ? 'Editar Categoria' : 'Nova Categoria'}
                </h3>
              </div>
              <button
                type="button"
                onClick={() => setModalOpen(false)}
                className="p-1 rounded-[4px] text-ink-muted hover:text-ink hover:bg-subtle"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            {error && (
              <div className="mt-3 p-2.5 rounded-[5px] bg-danger-soft border border-danger/30 text-danger text-xs">
                {error}
              </div>
            )}

            <form onSubmit={handleSubmit} className="mt-4 space-y-4">
              <div>
                <label className="ledger-label block mb-1.5">Nome da Categoria *</label>
                <input
                  type="text"
                  required
                  placeholder="Ex: Farmácia, Combustível, Presentes..."
                  value={formData.name}
                  onChange={(e) => setFormData((prev) => ({ ...prev, name: e.target.value }))}
                  className="ledger-input w-full"
                />
              </div>

              <div>
                <label className="ledger-label block mb-1.5">Natureza</label>
                <div className="grid grid-cols-2 p-0.5 bg-subtle border border-line rounded-[6px]">
                  <button
                    type="button"
                    onClick={() => setFormData((prev) => ({ ...prev, type: 'EXPENSE' }))}
                    className={`h-7 rounded-[4px] text-xs font-semibold transition-colors ${
                      formData.type === 'EXPENSE'
                        ? 'bg-ink text-ink-inverse'
                        : 'text-ink-secondary hover:text-ink'
                    }`}
                  >
                    Despesa
                  </button>
                  <button
                    type="button"
                    onClick={() =>
                      setFormData((prev) => ({
                        ...prev,
                        type: 'INCOME',
                        is_essential: false,
                        is_invoice: false,
                      }))
                    }
                    className={`h-7 rounded-[4px] text-xs font-semibold transition-colors ${
                      formData.type === 'INCOME'
                        ? 'bg-ledger text-white'
                        : 'text-ink-secondary hover:text-ink'
                    }`}
                  >
                    Receita
                  </button>
                </div>
              </div>

              {/* Icon Picker */}
              <div>
                <label className="ledger-label block mb-1.5">Símbolo</label>
                <div className="grid grid-cols-6 gap-1.5 p-2 rounded-[5px] bg-subtle/60 border border-line max-h-36 overflow-y-auto">
                  {AVAILABLE_CATEGORY_ICONS.map((item) => {
                    const selected = formData.icon === item.name;
                    return (
                      <button
                        key={item.name}
                        type="button"
                        onClick={() => setFormData((prev) => ({ ...prev, icon: item.name }))}
                        title={item.label}
                        className={`p-2 rounded-[4px] flex items-center justify-center transition-colors ${
                          selected
                            ? 'bg-ink text-ink-inverse'
                            : 'text-ink-secondary hover:bg-subtle hover:text-ink'
                        }`}
                      >
                        <CategoryIcon name={item.name} className="w-4 h-4" />
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* Color Presets */}
              <div>
                <label className="ledger-label block mb-1.5">Pigmento Identificador</label>
                <div className="flex flex-wrap gap-2">
                  {PRESET_COLORS.map((hex) => (
                    <button
                      key={hex}
                      type="button"
                      onClick={() => setFormData((prev) => ({ ...prev, color: hex }))}
                      className={`w-6 h-6 rounded-[4px] flex items-center justify-center transition-transform hover:scale-105 ${
                        formData.color === hex ? 'ring-2 ring-ink ring-offset-2 ring-offset-surface' : ''
                      }`}
                      style={{ backgroundColor: hex }}
                    >
                      {formData.color === hex && <Check className="w-3.5 h-3.5 text-white" />}
                    </button>
                  ))}
                </div>
              </div>

              {/* Essential & Invoice checkboxes */}
              {formData.type === 'EXPENSE' && (
                <div className="space-y-2">
                  <label className="flex items-start gap-2.5 p-3 rounded-[5px] bg-subtle/60 border border-line cursor-pointer">
                    <input
                      type="checkbox"
                      id="is_essential"
                      checked={formData.is_essential}
                      onChange={(e) =>
                        setFormData((prev) => ({ ...prev, is_essential: e.target.checked }))
                      }
                      className="mt-0.5 rounded accent-[var(--ink-primary)]"
                    />
                    <span className="text-xs text-ink-secondary leading-relaxed">
                      <strong className="text-ink font-semibold">Gasto Essencial</strong> (Moradia, alimentação básica, saúde e contas fixas)
                    </span>
                  </label>

                  <label className="flex items-start gap-2.5 p-3 rounded-[5px] bg-subtle/60 border border-line cursor-pointer">
                    <input
                      type="checkbox"
                      id="is_invoice"
                      checked={formData.is_invoice}
                      onChange={(e) =>
                        setFormData((prev) => ({ ...prev, is_invoice: e.target.checked }))
                      }
                      className="mt-0.5 rounded accent-[var(--ink-primary)]"
                    />
                    <span className="text-xs text-ink-secondary leading-relaxed">
                      <strong className="text-ink font-semibold">Categoria de Fatura de Cartão</strong> (Permite usar "Remover da fatura" ao lançar gastos individuais)
                    </span>
                  </label>
                </div>
              )}

              <div className="flex justify-end gap-2 pt-3 border-t border-line">
                <button
                  type="button"
                  onClick={() => setModalOpen(false)}
                  className="btn-hairline"
                >
                  Cancelar
                </button>
                <button type="submit" className="btn-ink">
                  Salvar Categoria
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {/* Modal Add Rule */}
      {ruleModalOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/50 backdrop-blur-[2px]">
          <div className="bg-surface border border-line-strong rounded-lg max-w-md w-full p-5 shadow-2xl">
            <div className="flex items-start justify-between pb-3 border-b border-line">
              <div>
                <span className="ledger-label block">CLASSIFICAÇÃO DETERMINÍSTICA</span>
                <h3 className="font-serif text-lg font-medium text-ink mt-0.5">
                  Nova Regra de Leitura
                </h3>
              </div>
              <button
                type="button"
                onClick={() => setRuleModalOpen(false)}
                className="p-1 rounded-[4px] text-ink-muted hover:text-ink hover:bg-subtle"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <form onSubmit={handleCreateRule} className="mt-4 space-y-4">
              <div>
                <label className="ledger-label block mb-1.5">Texto ou Padrão no Extrato *</label>
                <input
                  type="text"
                  required
                  placeholder="Ex: DROGASIL, UBER, PIX MAQUIAGEM..."
                  value={ruleForm.pattern}
                  onChange={(e) => setRuleForm((prev) => ({ ...prev, pattern: e.target.value }))}
                  className="ledger-input w-full font-mono"
                />
              </div>

              <div className="grid grid-cols-2 gap-3">
                <div>
                  <label className="ledger-label block mb-1.5">Modo de Busca</label>
                  <select
                    value={ruleForm.match_type}
                    onChange={(e) =>
                      setRuleForm((prev) => ({ ...prev, match_type: e.target.value }))
                    }
                    className="ledger-input w-full"
                  >
                    <option value="CONTAINS">Contém o texto</option>
                    <option value="STARTS_WITH">Começa com</option>
                    <option value="EXACT">Texto exato</option>
                    <option value="REGEX">Regex</option>
                  </select>
                </div>

                <div>
                  <label className="ledger-label block mb-1.5">Categoria Destino *</label>
                  <select
                    required
                    value={ruleForm.category_id}
                    onChange={(e) =>
                      setRuleForm((prev) => ({ ...prev, category_id: e.target.value }))
                    }
                    className="ledger-input w-full"
                  >
                    <option value="">Selecione...</option>
                    {categories.map((c) => (
                      <option key={c.id} value={c.id}>
                        {c.name} ({c.type === 'INCOME' ? 'Entrada' : 'Saída'})
                      </option>
                    ))}
                  </select>
                </div>
              </div>

              <div className="flex justify-end gap-2 pt-3 border-t border-line">
                <button
                  type="button"
                  onClick={() => setRuleModalOpen(false)}
                  className="btn-hairline"
                >
                  Cancelar
                </button>
                <button type="submit" className="btn-ink">
                  Salvar Regra
                </button>
              </div>
            </form>
          </div>
        </div>
      )}
    </div>
  );
}

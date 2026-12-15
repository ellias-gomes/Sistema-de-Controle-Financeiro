import React, { useState, useRef, useEffect } from 'react';
import {
  UploadCloud,
  FileSpreadsheet,
  AlertTriangle,
  CheckCircle2,
  X,
  CheckSquare,
  Square,
  Repeat,
  CreditCard,
} from 'lucide-react';
import { formatCurrency, formatDateBR } from '../utils/formatters';
import { api } from '../api';
import { useUIFeedback } from './ToastProvider';

function pickBestInvoiceCandidate(candidates, preferredId, invoiceMetadata) {
  if (!candidates || candidates.length === 0) return '';
  if (preferredId) {
    const exact = candidates.find((c) => String(c.id) === String(preferredId));
    if (exact) return String(exact.id);
  }
  const dueMonth = invoiceMetadata?.due_month;
  const totalAmount = invoiceMetadata?.total_amount;

  let pool = candidates;
  if (dueMonth) {
    const sameMonth = candidates.filter((c) => (c.date || '').startsWith(dueMonth));
    if (sameMonth.length > 0) pool = sameMonth;
  }

  if (typeof totalAmount === 'number' && totalAmount > 0) {
    const sorted = [...pool].sort(
      (a, b) => Math.abs(a.amount - totalAmount) - Math.abs(b.amount - totalAmount)
    );
    return String(sorted[0].id);
  }

  return String(pool[0].id);
}

export default function ImportStatementModal({
  isOpen,
  onClose,
  categories,
  onSuccess,
  initialInvoiceId = null,
}) {
  const { toast } = useUIFeedback();
  const [file, setFile] = useState(null);
  const [isDragging, setIsDragging] = useState(false);
  const [parsing, setParsing] = useState(false);
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState(null);
  const [parsedData, setParsedData] = useState(null);
  const [learnRules, setLearnRules] = useState(true);
  const [reviewFilter, setReviewFilter] = useState('ALL');
  const [similarPrompt, setSimilarPrompt] = useState(null);

  const [invoiceCandidates, setInvoiceCandidates] = useState([]);
  const [deductFromInvoice, setDeductFromInvoice] = useState(false);
  const [selectedInvoiceId, setSelectedInvoiceId] = useState('');

  const fileInputRef = useRef(null);

  useEffect(() => {
    if (!isOpen) return;
    let active = true;
    api
      .getInvoiceCandidates()
      .then((list) => {
        if (!active) return;
        const candidates = list || [];
        setInvoiceCandidates(candidates);
        if (initialInvoiceId) {
          const picked = pickBestInvoiceCandidate(candidates, initialInvoiceId, null);
          setSelectedInvoiceId(picked);
          setDeductFromInvoice(Boolean(picked));
        } else {
          setSelectedInvoiceId('');
          setDeductFromInvoice(false);
        }
      })
      .catch(() => {
        if (active) setInvoiceCandidates([]);
      });
    return () => {
      active = false;
    };
  }, [isOpen, initialInvoiceId]);

  if (!isOpen) return null;

  const handleDragOver = (e) => {
    e.preventDefault();
    setIsDragging(true);
  };

  const handleDragLeave = () => {
    setIsDragging(false);
  };

  const handleDrop = (e) => {
    e.preventDefault();
    setIsDragging(false);
    if (e.dataTransfer.files && e.dataTransfer.files.length > 0) {
      handleFileSelected(e.dataTransfer.files[0]);
    }
  };

  const handleFileChange = (e) => {
    if (e.target.files && e.target.files.length > 0) {
      handleFileSelected(e.target.files[0]);
    }
  };

  const handleFileSelected = async (selectedFile) => {
    const name = selectedFile.name.toLowerCase();
    if (!name.endsWith('.ofx') && !name.endsWith('.csv') && !name.endsWith('.xlsx')) {
      setError('Formato não suportado. Envie arquivos no formato .ofx, .csv ou .xlsx (fatura Itaú).');
      return;
    }

    setFile(selectedFile);
    setError(null);
    setSimilarPrompt(null);
    setParsing(true);

    try {
      const result = await api.parseStatement(selectedFile);
      setParsedData(result);

      if (result.is_credit_card_invoice || initialInvoiceId) {
        const picked = pickBestInvoiceCandidate(
          invoiceCandidates,
          initialInvoiceId,
          result.invoice_metadata
        );
        if (picked) {
          setSelectedInvoiceId(picked);
          setDeductFromInvoice(true);
        } else {
          setDeductFromInvoice(Boolean(result.is_credit_card_invoice));
        }
      }
    } catch (err) {
      setError(err.message || 'Falha ao processar o arquivo. Verifique se o formato é válido.');
      setParsedData(null);
    } finally {
      setParsing(false);
    }
  };

  const handleToggleSelect = (index) => {
    if (!parsedData) return;
    const updated = [...parsedData.transactions];
    updated[index].selected = !updated[index].selected;
    setParsedData({ ...parsedData, transactions: updated });
  };

  const handleSelectAll = (select) => {
    if (!parsedData) return;
    const updated = parsedData.transactions.map((t) => ({
      ...t,
      selected: Boolean(select),
    }));
    setParsedData({ ...parsedData, transactions: updated });
  };

  const handleDeselectDuplicates = () => {
    if (!parsedData) return;
    const updated = parsedData.transactions.map((t) => ({
      ...t,
      selected: t.is_duplicate ? false : t.selected,
    }));
    setParsedData({ ...parsedData, transactions: updated });
  };

  const handleClearAllCategories = () => {
    if (!parsedData) return;
    const updated = parsedData.transactions.map((t) => ({
      ...t,
      category_id: null,
      category_name: 'Sem categoria',
      category_color: '#8A867E',
      categorization_source: 'NONE',
      categorization_confidence: 0,
    }));
    setParsedData({ ...parsedData, transactions: updated });
    setSimilarPrompt(null);
  };

  const handleCategoryChange = (index, categoryId) => {
    if (!parsedData) return;
    const updated = [...parsedData.transactions];
    const targetTx = updated[index];
    const cat = categories.find((c) => c.id === Number(categoryId));

    targetTx.category_id = cat ? cat.id : null;
    targetTx.category_name = cat ? cat.name : 'Sem categoria';
    targetTx.category_color = cat ? cat.color : '#8A867E';
    targetTx.categorization_source = 'MANUAL';
    targetTx.categorization_confidence = 1.0;
    targetTx.learn_rule = Boolean(cat);

    setParsedData({ ...parsedData, transactions: updated });

    if (cat && targetTx.similarity_group) {
      const peers = updated.filter(
        (t, idx) =>
          idx !== index &&
          t.similarity_group === targetTx.similarity_group &&
          t.category_id !== cat.id
      );
      if (peers.length > 0) {
        setSimilarPrompt({
          groupKey: targetTx.similarity_group,
          categoryId: cat.id,
          categoryName: cat.name,
          categoryColor: cat.color,
          count: peers.length,
          sampleDesc: targetTx.description,
        });
      } else {
        setSimilarPrompt(null);
      }
    }
  };

  const handleApplyToSimilarInBatch = () => {
    if (!parsedData || !similarPrompt) return;
    const updated = parsedData.transactions.map((t) => {
      if (t.similarity_group === similarPrompt.groupKey) {
        return {
          ...t,
          category_id: similarPrompt.categoryId,
          category_name: similarPrompt.categoryName,
          category_color: similarPrompt.categoryColor,
          categorization_source: 'BULK',
          categorization_confidence: 1.0,
          learn_rule: true,
        };
      }
      return t;
    });
    setParsedData({ ...parsedData, transactions: updated });
    toast.success(
      `Categoria "${similarPrompt.categoryName}" aplicada a +${similarPrompt.count} lançamentos parecidos!`
    );
    setSimilarPrompt(null);
  };

  const handleDescriptionChange = (index, value) => {
    if (!parsedData) return;
    const updated = [...parsedData.transactions];
    updated[index].description = value;
    setParsedData({ ...parsedData, transactions: updated });
  };

  const handleConfirmImport = async () => {
    if (!parsedData) return;
    const selectedTxs = parsedData.transactions.filter((t) => t.selected);
    if (selectedTxs.length === 0) {
      toast.error('Selecione ao menos uma transação para importar.');
      return;
    }

    if (deductFromInvoice && !selectedInvoiceId) {
      setError('Selecione a fatura do cartão para descontar os lançamentos ou desmarque a opção de desconto.');
      return;
    }

    setImporting(true);
    setError(null);

    try {
      const payload = selectedTxs.map((t) => ({
        date: t.date,
        description: t.description,
        amount: Number(t.amount),
        type: t.type,
        sub_type: t.sub_type || 'REGULAR',
        category_id: t.category_id || null,
        payment_method: t.payment_method || (parsedData.is_credit_card_invoice ? 'Cartão de Crédito' : 'PIX'),
        notes: t.notes || `Importado de ${parsedData.filename || 'extrato'}`,
        external_id: t.external_id || null,
        categorization_source: t.categorization_source || 'IMPORT',
        categorization_confidence: t.categorization_confidence ?? null,
        recurring_id: t.recurring_id || null,
        recurring_period: t.recurring_period || null,
        learn_rule: Boolean(t.learn_rule),
      }));

      const targetInvoiceId = deductFromInvoice && selectedInvoiceId ? Number(selectedInvoiceId) : null;
      const res = await api.confirmImport(payload, learnRules, targetInvoiceId);
      if (onSuccess) {
        await onSuccess(res);
      }
      handleReset();
      onClose();
    } catch (err) {
      setError(err.message || 'Erro ao salvar transações no banco.');
    } finally {
      setImporting(false);
    }
  };

  const handleReset = () => {
    setFile(null);
    setParsedData(null);
    setError(null);
    setSimilarPrompt(null);
    setReviewFilter('ALL');
    if (!initialInvoiceId) {
      setDeductFromInvoice(false);
      setSelectedInvoiceId('');
    }
    if (fileInputRef.current) {
      fileInputRef.current.value = '';
    }
  };

  const transactions = parsedData?.transactions || [];
  const selectedCount = transactions.filter((t) => t.selected).length;
  const duplicateCount = transactions.filter((t) => t.is_duplicate).length;
  const uncategorizedCount = transactions.filter((t) => !t.category_id).length;
  const recurringMatchedCount = transactions.filter((t) => Boolean(t.recurring_id)).length;
  const autoCategorizedCount = transactions.filter((t) => Boolean(t.category_id)).length;

  const totalIncomeSelected = transactions
    .filter((t) => t.selected && t.type === 'INCOME')
    .reduce((acc, t) => acc + t.amount, 0);
  const totalExpenseSelected = transactions
    .filter((t) => t.selected && t.type === 'EXPENSE')
    .reduce((acc, t) => acc + t.amount, 0);

  const getSourceBadge = (tx) => {
    if (!tx.category_id) {
      return (
        <span className="stamp border-warn/40 bg-warn-soft text-warn">
          SEM SUGESTÃO
        </span>
      );
    }
    const src = tx.categorization_source;
    const pct = tx.categorization_confidence ? Math.round(tx.categorization_confidence * 100) : 100;
    if (src === 'RECURRING') {
      return (
        <span
          className="stamp border-line-strong bg-subtle text-ink"
          title={tx.categorization_reason}
        >
          <Repeat className="w-2.5 h-2.5" /> RECORRÊNCIA: {tx.recurring_title}
        </span>
      );
    }
    if (src === 'RULE') {
      return (
        <span
          className="stamp border-ledger/40 bg-ledger-soft text-ledger"
          title={tx.categorization_reason}
        >
          REGRA
        </span>
      );
    }
    if (src === 'SIMILARITY') {
      return (
        <span
          className="stamp border-line-strong bg-subtle text-ink-secondary"
          title={tx.categorization_reason}
        >
          SIMILAR {pct}%
        </span>
      );
    }
    if (src === 'KEYWORD') {
      return (
        <span
          className="stamp border-line bg-subtle text-ink-muted"
          title={tx.categorization_reason}
        >
          TERMO
        </span>
      );
    }
    if (src === 'MANUAL' || src === 'BULK') {
      return (
        <span className="stamp border-ledger/40 bg-ledger-soft text-ledger">
          MANUAL
        </span>
      );
    }
    return null;
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-3 sm:p-4 bg-black/50 backdrop-blur-[2px] overflow-y-auto">
      <div className="bg-surface border border-line-strong rounded-lg w-full max-w-6xl flex flex-col max-h-[92vh] overflow-hidden shadow-2xl">
        {/* Header */}
        <div className="flex items-start justify-between px-6 py-4 border-b border-line">
          <div>
            <span className="ledger-label block">
              CONCILIAÇÃO BANCÁRIA · OFX / CSV / XLSX (FATURA)
            </span>
            <h2 className="font-serif text-xl font-medium text-ink mt-0.5">
              {initialInvoiceId ? 'Extrair Fatura do Cartão (.XLSX)' : 'Importação de Extrato e Fatura'}
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="p-1.5 rounded-[4px] text-ink-muted hover:text-ink hover:bg-subtle transition-colors"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Content Body */}
        <div className="flex-1 overflow-y-auto p-6 space-y-4">
          {error && (
            <div className="flex items-start gap-2.5 p-3.5 rounded-[5px] bg-danger-soft border border-danger/30 text-danger text-xs">
              <AlertTriangle className="w-4 h-4 mt-0.5 flex-shrink-0" />
              <span>{error}</span>
            </div>
          )}

          {!parsedData ? (
            /* Upload State */
            <div
              onDragOver={handleDragOver}
              onDragLeave={handleDragLeave}
              onDrop={handleDrop}
              onClick={() => fileInputRef.current?.click()}
              className={`border border-dashed rounded-md p-12 text-center cursor-pointer transition-colors ${
                isDragging
                  ? 'border-ink bg-subtle'
                  : 'border-line-strong bg-subtle/40 hover:bg-subtle/80'
              }`}
            >
              <input
                ref={fileInputRef}
                type="file"
                accept=".ofx,.csv,.xlsx"
                onChange={handleFileChange}
                className="hidden"
              />
              <div className="w-12 h-12 rounded-md border border-line bg-surface text-ink-secondary flex items-center justify-center mx-auto mb-4">
                {parsing ? (
                  <UploadCloud className="w-6 h-6 animate-pulse" />
                ) : (
                  <FileSpreadsheet className="w-6 h-6" />
                )}
              </div>
              <h3 className="font-serif text-xl font-medium text-ink mb-1.5">
                {parsing
                  ? 'Processando arquivo e conciliando histórico...'
                  : 'Arraste seu extrato (.OFX / .CSV) ou fatura do cartão (.XLSX) ou clique para selecionar'}
              </h3>
              <p className="font-mono text-[11px] uppercase tracking-wider text-ink-muted mb-5">
                ITAÚ (FATURA XLSX) · NUBANK · INTER · BRADESCO · SANTANDER · BB · C6 · XP
              </p>

              <div className="flex flex-wrap items-center justify-center gap-2 font-mono text-[10px] uppercase tracking-wider text-ink-secondary">
                <span className="px-2.5 py-1 rounded-[4px] border border-line bg-surface">
                  Extração de Fatura Itaú (.XLSX)
                </span>
                <span className="px-2.5 py-1 rounded-[4px] border border-line bg-surface">
                  Desconto Automático na Fatura
                </span>
                <span className="px-2.5 py-1 rounded-[4px] border border-line bg-surface">
                  Matching por Histórico
                </span>
                <span className="px-2.5 py-1 rounded-[4px] border border-line bg-surface">
                  Detecção de Duplicidade
                </span>
              </div>
            </div>
          ) : (
            /* Parsed Review State */
            <div className="space-y-4">
              {/* 5-Cell Swiss Summary Strip */}
              <div className="ledger-strip grid grid-cols-2 sm:grid-cols-5">
                <div className="p-3.5 border-b sm:border-b-0 border-r border-line">
                  <span className="ledger-label block">ARQUIVO</span>
                  <span
                    className="font-mono text-xs font-semibold text-ink truncate block mt-1"
                    title={parsedData.filename}
                  >
                    {parsedData.filename}
                  </span>
                  <span className="font-mono text-[10px] text-ink-muted mt-0.5 block tabular-nums">
                    {autoCategorizedCount}/{parsedData.total_found} classificadas
                  </span>
                </div>

                <div className="p-3.5 border-b sm:border-b-0 sm:border-r border-line">
                  <span className="ledger-label block">ENTRADAS SEL.</span>
                  <span className="font-mono text-sm font-semibold text-ledger mt-1 block tabular-nums">
                    +{formatCurrency(totalIncomeSelected)}
                  </span>
                </div>

                <div className="p-3.5 border-b sm:border-b-0 border-r border-line">
                  <span className="ledger-label block">SAÍDAS SEL.</span>
                  <span className="font-mono text-sm font-semibold text-ink mt-1 block tabular-nums">
                    -{formatCurrency(totalExpenseSelected)}
                  </span>
                </div>

                <div className="p-3.5 border-r border-line">
                  <span className="ledger-label block">RECORRÊNCIAS</span>
                  <span className="font-mono text-sm font-semibold text-ink mt-1 block tabular-nums">
                    {recurringMatchedCount} conciliada(s)
                  </span>
                </div>

                <div className="p-3.5 col-span-2 sm:col-span-1 border-t sm:border-t-0 border-line">
                  <span className="ledger-label block">DUPLICADAS</span>
                  <span
                    className={`font-mono text-sm font-semibold mt-1 block tabular-nums ${
                      duplicateCount > 0 ? 'text-warn' : 'text-ink-muted'
                    }`}
                  >
                    {duplicateCount} detectada(s)
                  </span>
                </div>
              </div>

              {/* Credit Card Invoice Metadata & Deduction Control */}
              {(parsedData.is_credit_card_invoice || invoiceCandidates.length > 0) && (
                <div className="p-3.5 rounded-[6px] bg-subtle/70 border border-line-strong space-y-2.5">
                  {parsedData.invoice_metadata && (
                    <div className="flex flex-wrap items-center justify-between gap-2 pb-2 border-b border-line text-xs">
                      <div className="flex items-center gap-2">
                        <span className="stamp border-ink/30 bg-surface text-ink">
                          <CreditCard className="w-2.5 h-2.5" /> FATURA DETECTADA
                        </span>
                        {parsedData.invoice_metadata.period_label && (
                          <span className="font-medium text-ink">
                            {parsedData.invoice_metadata.period_label}
                          </span>
                        )}
                      </div>
                      <div className="flex flex-wrap items-center gap-3 font-mono text-[11px] text-ink-secondary tabular-nums">
                        {parsedData.invoice_metadata.due_date && (
                          <span>Venc.: {formatDateBR(parsedData.invoice_metadata.due_date)}</span>
                        )}
                        {parsedData.invoice_metadata.total_amount != null && (
                          <span className="font-semibold text-ink">
                            Total Fatura: {formatCurrency(parsedData.invoice_metadata.total_amount)}
                          </span>
                        )}
                      </div>
                    </div>
                  )}

                  <label className="flex items-start gap-2.5 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={deductFromInvoice}
                      onChange={(e) => {
                        const checked = e.target.checked;
                        setDeductFromInvoice(checked);
                        if (checked && !selectedInvoiceId && invoiceCandidates.length > 0) {
                          setSelectedInvoiceId(
                            pickBestInvoiceCandidate(
                              invoiceCandidates,
                              initialInvoiceId,
                              parsedData.invoice_metadata
                            )
                          );
                        }
                      }}
                      className="mt-0.5 rounded accent-[var(--ink-primary)]"
                    />
                    <div className="text-xs leading-relaxed">
                      <span className="font-semibold text-ink inline-flex items-center gap-1.5">
                        <CreditCard className="w-3.5 h-3.5 text-ink-secondary" />
                        Descontar lançamentos selecionados do pagamento da fatura
                      </span>
                      <span className="block text-[11px] text-ink-muted">
                        Abate o valor total das saídas selecionadas diretamente do lançamento marcado como Fatura de Cartão, evitando duplicidade no orçamento.
                      </span>
                    </div>
                  </label>

                  {deductFromInvoice && (
                    invoiceCandidates.length > 0 ? (
                      <div className="space-y-2 pl-6">
                        <select
                          value={selectedInvoiceId}
                          onChange={(e) => setSelectedInvoiceId(e.target.value)}
                          className="ledger-input w-full"
                        >
                          <option value="">Selecione o lançamento da fatura...</option>
                          {invoiceCandidates.map((inv) => (
                            <option key={inv.id} value={inv.id}>
                              {inv.description} · {formatDateBR(inv.date)} · {formatCurrency(inv.amount)}
                            </option>
                          ))}
                        </select>

                        {(() => {
                          const targetInv = invoiceCandidates.find(
                            (i) => String(i.id) === String(selectedInvoiceId)
                          );
                          if (!targetInv) return null;
                          const after = Math.max(
                            0,
                            Math.round((targetInv.amount - totalExpenseSelected) * 100) / 100
                          );
                          const exceeds = totalExpenseSelected - targetInv.amount > 0.009;
                          return (
                            <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[11px] tabular-nums">
                              <span className="text-ink-secondary">
                                {after <= 0.009
                                  ? `Fatura "${targetInv.description}" será totalmente abatida e removida.`
                                  : `Fatura após desconto: ${formatCurrency(targetInv.amount)} → ${formatCurrency(after)}`}
                              </span>
                              <span className={exceeds ? 'text-warn font-semibold' : 'text-ledger font-semibold'}>
                                Abatimento: -{formatCurrency(totalExpenseSelected)}
                                {exceeds ? ' (excede saldo da fatura)' : ''}
                              </span>
                            </div>
                          );
                        })()}
                      </div>
                    ) : (
                      <p className="pl-6 text-[11px] text-warn leading-relaxed">
                        Nenhuma fatura encontrada no livro-razão. Sinalize uma categoria como &quot;Fatura de Cartão&quot; em Categorias &amp; Regras e vincule o lançamento de pagamento da fatura a ela.
                      </p>
                    )
                  )}
                </div>
              )}

              {/* Contextual Batch Similarity Banner */}
              {similarPrompt && (
                <div className="bg-ink text-ink-inverse rounded-md px-4 py-3 flex flex-col sm:flex-row sm:items-center justify-between gap-3">
                  <div className="text-xs">
                    <span className="font-mono text-[10px] uppercase tracking-wider opacity-75 mr-2">
                      AGRUPAMENTO
                    </span>
                    Encontramos mais <strong>{similarPrompt.count} lançamento(s) parecido(s)</strong>{' '}
                    com <em>"{similarPrompt.sampleDesc}"</em> neste extrato.
                  </div>
                  <div className="flex items-center gap-2 flex-shrink-0">
                    <button
                      type="button"
                      onClick={handleApplyToSimilarInBatch}
                      className="h-7 px-3 rounded-[4px] bg-surface text-ink text-xs font-semibold hover:opacity-90 transition-opacity"
                    >
                      Aplicar "{similarPrompt.categoryName}" em todos ({similarPrompt.count})
                    </button>
                    <button
                      type="button"
                      onClick={() => setSimilarPrompt(null)}
                      className="p-1 text-ink-inverse/70 hover:text-ink-inverse"
                    >
                      <X className="w-4 h-4" />
                    </button>
                  </div>
                </div>
              )}

              {/* Action & Filter Toolbar */}
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-1.5 text-xs">
                  {[
                    { id: 'ALL', label: `Todas (${transactions.length})` },
                    { id: 'UNCATEGORIZED', label: `Sem Categoria (${uncategorizedCount})` },
                    { id: 'RECURRING', label: `Recorrentes (${recurringMatchedCount})` },
                    { id: 'DUPLICATES', label: `Duplicadas (${duplicateCount})` },
                  ].map((tab) => (
                    <button
                      key={tab.id}
                      type="button"
                      onClick={() => setReviewFilter(tab.id)}
                      className={`h-7 px-2.5 rounded-[4px] text-xs font-medium border transition-colors ${
                        reviewFilter === tab.id
                          ? 'bg-ink text-ink-inverse border-ink font-semibold'
                          : 'bg-surface text-ink-secondary border-line hover:bg-subtle hover:text-ink'
                      }`}
                    >
                      {tab.label}
                    </button>
                  ))}

                  <span className="mx-1 text-line-strong">|</span>

                  <button
                    type="button"
                    onClick={() => handleSelectAll(true)}
                    className="btn-hairline h-7 px-2.5 text-[11px]"
                  >
                    Marcar Todas
                  </button>
                  <button
                    type="button"
                    onClick={() => handleSelectAll(false)}
                    className="btn-hairline h-7 px-2.5 text-[11px]"
                  >
                    Desmarcar
                  </button>
                  <button
                    type="button"
                    onClick={handleClearAllCategories}
                    className="btn-hairline h-7 px-2.5 text-[11px]"
                  >
                    Limpar Categorias
                  </button>
                  {duplicateCount > 0 && (
                    <button
                      type="button"
                      onClick={handleDeselectDuplicates}
                      className="h-7 px-2.5 rounded-[5px] text-[11px] font-medium border border-warn/40 bg-warn-soft text-warn hover:opacity-90 transition-opacity"
                    >
                      Ignorar Duplicadas ({duplicateCount})
                    </button>
                  )}
                </div>

                <button
                  type="button"
                  onClick={handleReset}
                  className="font-mono text-[11px] text-ink-secondary hover:text-ink underline"
                >
                  Trocar arquivo
                </button>
              </div>

              {/* Review Ledger Table */}
              <div className="ledger-strip max-h-[44vh] overflow-y-auto">
                <table className="w-full text-left text-xs border-collapse">
                  <thead className="bg-subtle font-mono text-[10px] font-medium uppercase tracking-[0.12em] text-ink-muted sticky top-0 z-10 border-b border-line">
                    <tr>
                      <th className="py-2.5 px-3 w-10 text-center">Sel.</th>
                      <th className="py-2.5 px-3 w-24">Data</th>
                      <th className="py-2.5 px-3">Histórico & Classificação</th>
                      <th className="py-2.5 px-3 w-24">Tipo</th>
                      <th className="py-2.5 px-3 w-60">Categoria Atribuída</th>
                      <th className="py-2.5 px-3 text-right w-28">Valor</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-line">
                    {transactions.map((tx, idx) => {
                      if (reviewFilter === 'UNCATEGORIZED' && tx.category_id) return null;
                      if (reviewFilter === 'RECURRING' && !tx.recurring_id) return null;
                      if (reviewFilter === 'DUPLICATES' && !tx.is_duplicate) return null;

                      const isExpense = tx.type === 'EXPENSE';
                      const relevantCategories = categories.filter((c) => c.type === tx.type);

                      return (
                        <tr
                          key={tx.id || idx}
                          className={`hover:bg-subtle/60 transition-colors ${
                            tx.is_duplicate ? 'bg-warn-soft/50' : ''
                          } ${!tx.selected ? 'opacity-50' : ''}`}
                        >
                          <td className="py-2 px-3 text-center">
                            <button
                              type="button"
                              onClick={() => handleToggleSelect(idx)}
                              className="text-ink-muted hover:text-ink"
                            >
                              {tx.selected ? (
                                <CheckSquare className="w-4 h-4 text-ink" />
                              ) : (
                                <Square className="w-4 h-4 text-ink-muted" />
                              )}
                            </button>
                          </td>

                          <td className="py-2 px-3 font-mono text-[11px] text-ink-secondary whitespace-nowrap tabular-nums">
                            {formatDateBR(tx.date)}
                          </td>

                          <td className="py-2 px-3">
                            <div className="flex flex-col">
                              <input
                                type="text"
                                value={tx.description}
                                onChange={(e) => handleDescriptionChange(idx, e.target.value)}
                                className="w-full bg-transparent border-b border-transparent hover:border-line-strong focus:border-ink focus:outline-none text-ink py-0.5 text-xs font-medium"
                              />
                              <div className="flex flex-wrap items-center gap-1.5 mt-1">
                                {getSourceBadge(tx)}
                                {tx.similar_peers_count > 0 && (
                                  <span className="font-mono text-[10px] px-1.5 py-0.5 rounded-[3px] bg-subtle border border-line text-ink-muted">
                                    +{tx.similar_peers_count} parecido(s)
                                  </span>
                                )}
                                {tx.is_duplicate && (
                                  <span className="stamp border-warn/40 bg-warn-soft text-warn">
                                    <AlertTriangle className="w-2.5 h-2.5" /> JÁ NO BANCO
                                  </span>
                                )}
                              </div>
                            </div>
                          </td>

                          <td className="py-2 px-3 whitespace-nowrap">
                            <span
                              className={`stamp ${
                                isExpense
                                  ? 'border-line bg-subtle text-ink-secondary'
                                  : 'border-ledger/40 bg-ledger-soft text-ledger'
                              }`}
                            >
                              {isExpense ? 'SAÍDA' : 'ENTRADA'}
                            </span>
                          </td>

                          <td className="py-2 px-3">
                            <select
                              value={tx.category_id || ''}
                              onChange={(e) => handleCategoryChange(idx, e.target.value)}
                              className={`ledger-input h-8 w-full ${
                                tx.category_id
                                  ? 'font-medium'
                                  : 'border-warn/50 bg-warn-soft text-warn font-medium'
                              }`}
                            >
                              <option value="">Sem categoria (escolher...)</option>
                              {relevantCategories.map((cat) => (
                                <option key={cat.id} value={cat.id}>
                                  {cat.name}
                                </option>
                              ))}
                            </select>
                          </td>

                          <td className="py-2 px-3 text-right font-mono font-semibold whitespace-nowrap tabular-nums">
                            <span className={isExpense ? 'text-ink' : 'text-ledger'}>
                              {isExpense ? '-' : '+'}
                              {formatCurrency(tx.amount)}
                            </span>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            </div>
          )}
        </div>

        {/* Footer */}
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 px-6 py-4 border-t border-line bg-elevated">
          <div className="flex flex-wrap items-center gap-4 text-xs text-ink-secondary">
            {parsedData && (
              <>
                <span className="font-mono tabular-nums">
                  <strong className="text-ink">{selectedCount}</strong>/{parsedData.total_found}{' '}
                  selecionadas
                </span>
                <label className="inline-flex items-center gap-2 cursor-pointer text-ink font-medium">
                  <input
                    type="checkbox"
                    checked={learnRules}
                    onChange={(e) => setLearnRules(e.target.checked)}
                    className="rounded accent-[var(--ink-primary)]"
                  />
                  <span>Aprender regras com minhas correções manuais</span>
                </label>
              </>
            )}
          </div>

          <div className="flex items-center justify-end gap-2">
            <button
              type="button"
              onClick={onClose}
              disabled={importing}
              className="btn-hairline"
            >
              Cancelar
            </button>
            {parsedData && (
              <button
                type="button"
                onClick={handleConfirmImport}
                disabled={importing || selectedCount === 0}
                className="btn-ink"
              >
                <CheckCircle2 className="w-3.5 h-3.5" />
                <span>
                  {importing ? 'Importando...' : `Confirmar Importação (${selectedCount})`}
                </span>
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

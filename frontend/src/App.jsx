import React, { useState, useEffect } from 'react';
import Navbar from './components/Navbar';
import SummaryCards from './components/SummaryCards';
import ChartsSection from './components/ChartsSection';
import TransactionsView from './components/TransactionsView';
import TransactionModal from './components/TransactionModal';
import CategoriesView from './components/CategoriesView';
import InflationModule from './components/InflationModule';
import BudgetingView from './components/BudgetingView';
import EmergencyFundCalculator from './components/EmergencyFundCalculator';
import InvestmentsView from './components/InvestmentsView';
import ImportStatementModal from './components/ImportStatementModal';
import RecurrencesView from './components/RecurrencesView';
import RecurringModal from './components/RecurringModal';
import { UIFeedbackProvider, useUIFeedback } from './components/ToastProvider';
import { setGlobalPrivacyMask } from './utils/formatters';
import { api } from './api';

function AppContent() {
  const { toast, confirm } = useUIFeedback();
  const today = new Date();
  const currentMonthStr = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, '0')}`;

  const [currentTab, setCurrentTab] = useState('dashboard');
  const [selectedMonth, setSelectedMonth] = useState(currentMonthStr);
  const [darkMode, setDarkMode] = useState(() => {
    const saved = localStorage.getItem('finflow_dark_mode');
    if (saved !== null) return saved === 'true';
    return window.matchMedia('(prefers-color-scheme: dark)').matches;
  });

  const [privacyMode, setPrivacyMode] = useState(() => {
    const initial = localStorage.getItem('finflow_privacy_mode') === 'true';
    setGlobalPrivacyMask(initial);
    return initial;
  });

  const [sidebarCollapsed, setSidebarCollapsed] = useState(() => {
    return localStorage.getItem('finflow_sidebar_collapsed') === 'true';
  });

  const [dashboardData, setDashboardData] = useState(null);
  const [transactions, setTransactions] = useState([]);
  const [categories, setCategories] = useState([]);
  const [loading, setLoading] = useState(true);

  // Filters for transactions tab
  const [txFilters, setTxFilters] = useState({
    search: '',
    type: '',
    sub_type: '',
    category_id: '',
    uncategorized: false,
    month: currentMonthStr,
  });

  // Modals state
  const [isModalOpen, setIsModalOpen] = useState(false);
  const [isImportModalOpen, setIsImportModalOpen] = useState(false);
  const [importTargetInvoiceId, setImportTargetInvoiceId] = useState(null);
  const [editingTransaction, setEditingTransaction] = useState(null);

  // Recurring Modal state
  const [isRecurringModalOpen, setIsRecurringModalOpen] = useState(false);
  const [editingRecurrence, setEditingRecurrence] = useState(null);
  const [recurringPrefill, setRecurringPrefill] = useState(null);

  // Apply dark mode class to <html>
  useEffect(() => {
    if (darkMode) {
      document.documentElement.classList.add('dark');
    } else {
      document.documentElement.classList.remove('dark');
    }
    localStorage.setItem('finflow_dark_mode', darkMode);
  }, [darkMode]);

  // Apply privacy mask globally
  const handleTogglePrivacy = (val) => {
    setGlobalPrivacyMask(val);
    setPrivacyMode(val);
    localStorage.setItem('finflow_privacy_mode', String(val));
  };

  // Persist sidebar state
  const handleSetSidebarCollapsed = (updater) => {
    setSidebarCollapsed((prev) => {
      const next = typeof updater === 'function' ? updater(prev) : updater;
      localStorage.setItem('finflow_sidebar_collapsed', String(next));
      return next;
    });
  };

  // Sync selectedMonth with txFilters.month
  useEffect(() => {
    setTxFilters((prev) => ({ ...prev, month: selectedMonth }));
  }, [selectedMonth]);

  // Load Categories
  const loadCategories = async () => {
    try {
      const data = await api.getCategories();
      setCategories(data);
    } catch (err) {
      console.error('Erro ao carregar categorias:', err);
    }
  };

  // Load Dashboard Data
  const loadDashboardData = async () => {
    try {
      const data = await api.getDashboardOverview(selectedMonth);
      setDashboardData(data);
    } catch (err) {
      console.error('Erro ao carregar dashboard:', err);
    }
  };

  // Load Transactions
  const loadTransactions = async () => {
    try {
      const data = await api.getTransactions(txFilters);
      setTransactions(data);
    } catch (err) {
      console.error('Erro ao carregar transações:', err);
    }
  };

  const refreshAllData = async () => {
    await Promise.all([loadCategories(), loadDashboardData(), loadTransactions()]);
  };

  // Initial load
  useEffect(() => {
    const init = async () => {
      setLoading(true);
      await refreshAllData();
      setLoading(false);
    };
    init();
  }, []);

  // When month changes, reload dashboard
  useEffect(() => {
    loadDashboardData();
  }, [selectedMonth]);

  useEffect(() => {
    loadTransactions();
  }, [txFilters]);

  // Refresh data when switching main views
  useEffect(() => {
    if (currentTab === 'dashboard') {
      loadDashboardData();
    } else if (currentTab === 'transactions') {
      loadTransactions();
    }
  }, [currentTab]);

  // Handlers for Transaction CRUD
  const handleSaveTransaction = async (formData) => {
    try {
      if (editingTransaction) {
        await api.updateTransaction(editingTransaction.id, formData);
        toast.success('Lançamento atualizado com sucesso!');
      } else {
        await api.createTransaction(formData);
        toast.success(
          formData.deduct_from_invoice_id
            ? 'Lançamento registrado e abatido da fatura!'
            : 'Novo lançamento registrado!'
        );
      }
      await Promise.all([loadDashboardData(), loadTransactions()]);
    } catch (err) {
      console.error('Erro ao salvar transação:', err);
      throw err;
    }
  };

  const handleDeleteTransaction = async (id) => {
    const ok = await confirm({
      title: 'Excluir lançamento?',
      message: 'Esta ação removerá o lançamento permanentemente do histórico.',
      confirmLabel: 'Excluir',
      variant: 'danger',
    });
    if (!ok) return false;

    try {
      await api.deleteTransaction(id);
      await Promise.all([loadDashboardData(), loadTransactions()]);
      toast.success('Lançamento excluído.');
      return true;
    } catch (err) {
      console.error('Erro ao excluir transação:', err);
      toast.error('Erro ao excluir: ' + (err.message || 'Verifique o servidor'));
      return false;
    }
  };

  const handleClearAllTransactions = async () => {
    const confirmed = await confirm({
      title: 'Esvaziar todas as transações?',
      message:
        'Todas as transações serão apagadas do banco de dados local. Suas categorias e regras determinísticas serão mantidas.',
      confirmLabel: 'Sim, esvaziar livro',
      variant: 'danger',
    });
    if (!confirmed) return;

    try {
      const res = await api.clearAllTransactions();
      await Promise.all([loadDashboardData(), loadTransactions()]);
      toast.success(res?.message || 'Livro-razão esvaziado com sucesso!');
    } catch (err) {
      console.error('Erro ao limpar banco de dados:', err);
      toast.error('Erro ao esvaziar livro-razão: ' + (err.message || 'Verifique o servidor'));
    }
  };

  const handleOpenEdit = (tx) => {
    setEditingTransaction(tx);
    setIsModalOpen(true);
  };

  const handleOpenNew = () => {
    setEditingTransaction(null);
    setIsModalOpen(true);
  };

  // Handlers for Recurrences
  const handleOpenNewRecurrence = (prefill = null) => {
    setEditingRecurrence(null);
    setRecurringPrefill(prefill);
    setIsRecurringModalOpen(true);
  };

  const handleOpenEditRecurrence = (rec) => {
    setEditingRecurrence(rec);
    setRecurringPrefill(null);
    setIsRecurringModalOpen(true);
  };

  const handleSaveRecurrence = async (payload, id) => {
    if (id) {
      await api.updateRecurrence(id, payload);
      toast.success('Compromisso recorrente atualizado!');
    } else {
      await api.createRecurrence(payload);
      toast.success('Compromisso recorrente cadastrado!');
    }
    await Promise.all([loadDashboardData(), loadTransactions()]);
  };

  const handleDeleteRecurrence = async (recOrId) => {
    const targetId = typeof recOrId === 'object' ? recOrId?.id : recOrId;
    if (!targetId) return false;
    await api.deleteRecurrence(targetId);
    toast.success('Compromisso recorrente excluído.');
    await Promise.all([loadDashboardData(), loadTransactions()]);
    return true;
  };

  const handleConfirmUpcomingRecurrence = async (occ) => {
    try {
      await api.confirmRecurrenceOccurrence(occ.recurring_id, {
        period: occ.period,
        actualAmount: occ.expected_amount,
        date: occ.due_date,
        paymentMethod: occ.payment_method,
      });
      toast.success(`"${occ.title}" confirmado e lançado no livro-razão!`);
      await Promise.all([loadDashboardData(), loadTransactions()]);
    } catch (err) {
      toast.error(err.message || 'Erro ao confirmar recorrência.');
    }
  };

  const handleConvertTxToRecurring = (tx) => {
    const dayNum = Number((tx.date || '').split('-')[2]) || 15;
    handleOpenNewRecurrence({
      source_transaction_id: tx.id || null,
      title: tx.description,
      description: tx.description,
      type: tx.type,
      sub_type: tx.sub_type || 'REGULAR',
      amount: tx.amount,
      frequency: 'MONTHLY',
      day_of_month: dayNum,
      category_id: tx.category_id || '',
      payment_method: tx.payment_method || 'PIX',
      date: tx.date,
    });
  };

  const handleFilterUncategorizedFromDashboard = () => {
    setTxFilters((prev) => ({
      ...prev,
      uncategorized: true,
      category_id: 'uncategorized',
      month: selectedMonth,
    }));
    setCurrentTab('transactions');
  };

  const handleAutoCategorizeFromDashboard = async () => {
    try {
      const res = await api.reprocessUncategorized();
      toast.smart(res.message || `${res.categorized_count} lançamento(s) categorizados!`);
      await Promise.all([loadDashboardData(), loadTransactions()]);
    } catch (err) {
      toast.error(err.message || 'Erro ao auto-categorizar lançamentos.');
    }
  };

  // Handlers for Category CRUD
  const handleSaveCategory = async (formData, id) => {
    if (id) {
      await api.updateCategory(id, formData);
    } else {
      await api.createCategory(formData);
    }
    await refreshAllData();
  };

  const handleDeleteCategory = async (id) => {
    await api.deleteCategory(id);
    await refreshAllData();
  };

  const handleImportSuccess = async (result) => {
    await Promise.all([loadDashboardData(), loadTransactions()]);
    toast.success(result?.message || 'Extrato bancário importado com sucesso!');
  };

  const pendingRecurrencesCount = (dashboardData?.upcoming_recurrences || []).filter(
    (o) => o.status !== 'PAID' && o.status !== 'SKIPPED'
  ).length;

  return (
    <div className="min-h-screen bg-canvas text-ink flex flex-col font-sans transition-colors duration-200">
      {/* Sidebar + Sticky Top Editorial Masthead */}
      <Navbar
        currentTab={currentTab}
        setCurrentTab={setCurrentTab}
        darkMode={darkMode}
        setDarkMode={setDarkMode}
        privacyMode={privacyMode}
        setPrivacyMode={handleTogglePrivacy}
        sidebarCollapsed={sidebarCollapsed}
        setSidebarCollapsed={handleSetSidebarCollapsed}
        selectedMonth={selectedMonth}
        setSelectedMonth={setSelectedMonth}
        onOpenNewTransaction={handleOpenNew}
        onOpenNewRecurrence={() => handleOpenNewRecurrence(null)}
        onOpenImport={() => {
          setImportTargetInvoiceId(null);
          setIsImportModalOpen(true);
        }}
        uncategorizedCount={dashboardData?.uncategorized_count || 0}
        pendingRecurrencesCount={pendingRecurrencesCount}
      />

      {/* Main Container aligned with Desktop Sidebar */}
      <div className={`flex-1 flex flex-col transition-all duration-200 ${sidebarCollapsed ? 'lg:pl-16' : 'lg:pl-60'}`}>
        <main className="flex-1 max-w-7xl w-full mx-auto px-4 sm:px-6 lg:px-8 py-6">
          {loading ? (
            <div className="flex flex-col items-center justify-center min-h-[50vh] space-y-3">
              <div className="w-5 h-5 border-2 border-line border-t-ink rounded-full animate-spin" />
              <p className="font-mono text-[11px] uppercase tracking-widest text-ink-muted">
                Carregando livro-razão...
              </p>
            </div>
          ) : (
            <>
              {currentTab === 'dashboard' && (
                <div className="space-y-5">
                  <SummaryCards
                    data={dashboardData}
                    onNavigateTab={(tab, opts) => {
                      if (opts?.uncategorized) {
                        handleFilterUncategorizedFromDashboard();
                      } else {
                        setCurrentTab(tab);
                      }
                    }}
                    onAutoCategorize={handleAutoCategorizeFromDashboard}
                  />
                  <ChartsSection
                    data={dashboardData}
                    onSelectTab={setCurrentTab}
                    onEditTransaction={handleOpenEdit}
                    onConfirmRecurrence={handleConfirmUpcomingRecurrence}
                    onOpenNewRecurrence={() => handleOpenNewRecurrence(null)}
                  />
                </div>
              )}

              {currentTab === 'transactions' && (
                <TransactionsView
                  transactions={transactions}
                  categories={categories}
                  filters={txFilters}
                  setFilters={setTxFilters}
                  onEditTransaction={handleOpenEdit}
                  onDeleteTransaction={handleDeleteTransaction}
                  onClearAllTransactions={handleClearAllTransactions}
                  onOpenNewTransaction={handleOpenNew}
                  onOpenImport={() => {
                    setImportTargetInvoiceId(null);
                    setIsImportModalOpen(true);
                  }}
                  onOpenImportForInvoice={(invoiceId) => {
                    setImportTargetInvoiceId(invoiceId);
                    setIsImportModalOpen(true);
                  }}
                  onConvertToRecurring={handleConvertTxToRecurring}
                  onRefreshData={() => Promise.all([loadDashboardData(), loadTransactions()])}
                />
              )}

              {currentTab === 'recurrences' && (
                <RecurrencesView
                  selectedMonth={selectedMonth}
                  categories={categories}
                  onOpenNewRecurrence={handleOpenNewRecurrence}
                  onEditRecurrence={handleOpenEditRecurrence}
                  onRefreshGlobal={() => Promise.all([loadDashboardData(), loadTransactions()])}
                />
              )}

              {currentTab === 'budgets' && (
                <BudgetingView
                  selectedMonth={selectedMonth}
                  categories={categories}
                  onRefreshNeeded={() => Promise.all([loadDashboardData(), loadTransactions()])}
                />
              )}

              {currentTab === 'categories' && (
                <CategoriesView
                  categories={categories}
                  onSaveCategory={handleSaveCategory}
                  onDeleteCategory={handleDeleteCategory}
                  onRefreshNeeded={() => Promise.all([loadDashboardData(), loadTransactions()])}
                />
              )}

              {currentTab === 'investments' && <InvestmentsView />}

              {currentTab === 'projections' && <InflationModule />}

              {currentTab === 'emergency_fund' && (
                <EmergencyFundCalculator
                  onNavigateInvestments={() => setCurrentTab('investments')}
                />
              )}
            </>
          )}
        </main>

        {/* Architectural Footer */}
        <footer className="border-t border-line py-3 px-6 flex flex-col sm:flex-row items-center justify-between gap-2 font-mono text-[10px] uppercase tracking-wider text-ink-muted">
          <span>FINFLOW · LIVRO-RAZÃO PESSOAL</span>
          <span>ARMAZENAMENTO 100% LOCAL · SQLITE</span>
        </footer>
      </div>

      {/* Modal for Creating/Editing Transactions */}
      <TransactionModal
        isOpen={isModalOpen}
        onClose={() => setIsModalOpen(false)}
        onSave={handleSaveTransaction}
        onDelete={handleDeleteTransaction}
        onConvertToRecurring={handleConvertTxToRecurring}
        categories={categories}
        editingTx={editingTransaction}
      />

      {/* Modal for Creating/Editing Recurrences */}
      <RecurringModal
        isOpen={isRecurringModalOpen}
        onClose={() => setIsRecurringModalOpen(false)}
        onSave={handleSaveRecurrence}
        onDelete={handleDeleteRecurrence}
        categories={categories}
        editingItem={editingRecurrence}
        initialPrefill={recurringPrefill}
      />

      {/* Modal for Importing Bank Statements & Credit Card Invoices (OFX / CSV / XLSX) */}
      <ImportStatementModal
        isOpen={isImportModalOpen}
        onClose={() => {
          setIsImportModalOpen(false);
          setImportTargetInvoiceId(null);
        }}
        categories={categories}
        onSuccess={handleImportSuccess}
        initialInvoiceId={importTargetInvoiceId}
      />
    </div>
  );
}

export default function App() {
  return (
    <UIFeedbackProvider>
      <AppContent />
    </UIFeedbackProvider>
  );
}

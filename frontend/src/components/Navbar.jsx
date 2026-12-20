import React from 'react';
import {
  LayoutDashboard,
  ReceiptText,
  Repeat,
  Tags,
  TrendingUp,
  Sun,
  Moon,
  Plus,
  ChevronLeft,
  ChevronRight,
  Target,
  ShieldCheck,
  UploadCloud,
  Eye,
  EyeOff,
  PanelLeftClose,
  PanelLeftOpen,
  CalendarClock,
  Briefcase,
} from 'lucide-react';

export default function Navbar({
  currentTab,
  setCurrentTab,
  darkMode,
  setDarkMode,
  privacyMode,
  setPrivacyMode,
  sidebarCollapsed,
  setSidebarCollapsed,
  selectedMonth,
  setSelectedMonth,
  onOpenNewTransaction,
  onOpenNewRecurrence,
  onOpenImport,
  uncategorizedCount = 0,
  pendingRecurrencesCount = 0,
}) {
  const navGroups = [
    {
      title: '01 · Visão Geral',
      items: [
        {
          id: 'dashboard',
          code: '01',
          label: 'Visão Executiva',
          icon: LayoutDashboard,
          subtitle: 'Posição de caixa, margem segura de gastos e compromissos do mês',
        },
      ],
    },
    {
      title: '02 · Livro-Razão',
      items: [
        {
          id: 'transactions',
          code: '02',
          label: 'Livro de Transações',
          icon: ReceiptText,
          badge: uncategorizedCount > 0 ? uncategorizedCount : null,
          badgeStyle: 'border-warn/40 bg-warn-soft text-warn',
          badgeTitle: `${uncategorizedCount} sem categoria`,
          subtitle: 'Lançamentos, conciliação e categorização por histórico',
        },
        {
          id: 'recurrences',
          code: '03',
          label: 'Compromissos Fixos',
          icon: Repeat,
          badge: pendingRecurrencesCount > 0 ? pendingRecurrencesCount : null,
          badgeStyle: 'border-line-strong bg-subtle text-ink',
          badgeTitle: `${pendingRecurrencesCount} pendente(s) no mês`,
          subtitle: 'Obrigações recorrentes, mesadas, assinaturas e agenda mensal',
        },
      ],
    },
    {
      title: '03 · Planejamento',
      items: [
        {
          id: 'budgets',
          code: '04',
          label: 'Tetos de Gastos',
          icon: Target,
          subtitle: 'Limites mensais por categoria e comprometimento fixo',
        },
        {
          id: 'categories',
          code: '05',
          label: 'Categorias & Regras',
          icon: Tags,
          subtitle: 'Plano de contas pessoal e regras determinísticas de leitura',
        },
      ],
    },
    {
      title: '04 · Patrimônio',
      items: [
        {
          id: 'investments',
          code: '06',
          label: 'Investimentos',
          icon: Briefcase,
          subtitle: 'Lançamentos manuais, alocação por classe e proventos acumulados',
        },
        {
          id: 'projections',
          code: '07',
          label: 'Projeção Inflacionária',
          icon: TrendingUp,
          subtitle: 'Poder de compra e evolução composta do custo de vida',
        },
        {
          id: 'emergency_fund',
          code: '08',
          label: 'Reserva de Liquidez',
          icon: ShieldCheck,
          subtitle: 'Autonomia financeira em meses e metas de proteção patrimonial',
        },
      ],
    },
  ];

  const allTabs = navGroups.flatMap((g) => g.items);
  const activeTabObj = allTabs.find((t) => t.id === currentTab) || allTabs[0];

  const today = new Date();
  const currentRealMonth = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, '0')}`;
  const isCurrentRealMonth = selectedMonth === currentRealMonth;

  const handlePrevMonth = () => {
    const [year, month] = selectedMonth.split('-').map(Number);
    const date = new Date(year, month - 2, 1);
    const y = date.getFullYear();
    const m = String(date.getMonth() + 1).padStart(2, '0');
    setSelectedMonth(`${y}-${m}`);
  };

  const handleNextMonth = () => {
    const [year, month] = selectedMonth.split('-').map(Number);
    const date = new Date(year, month, 1);
    const y = date.getFullYear();
    const m = String(date.getMonth() + 1).padStart(2, '0');
    setSelectedMonth(`${y}-${m}`);
  };

  const getMonthDisplay = () => {
    const [year, month] = selectedMonth.split('-').map(Number);
    const date = new Date(year, month - 1, 1);
    const monthShort = date.toLocaleDateString('pt-BR', { month: 'short' }).replace('.', '').toUpperCase();
    return `${monthShort} · ${year}`;
  };

  return (
    <>
      {/* Desktop Left Sidebar */}
      <aside
        className={`hidden lg:flex lg:flex-col lg:fixed lg:inset-y-0 lg:left-0 z-40 bg-surface border-r border-line transition-all duration-200 select-none ${
          sidebarCollapsed ? 'lg:w-16' : 'lg:w-60'
        }`}
      >
        {/* Brand Header */}
        <div
          className={`h-14 flex items-center border-b border-line ${
            sidebarCollapsed ? 'px-1.5 justify-between' : 'px-3.5 justify-between'
          }`}
        >
          <div className="flex items-center gap-2.5 overflow-hidden">
            <div
              className="w-7 h-7 rounded-[4px] bg-ink text-ink-inverse flex items-center justify-center font-serif italic text-base font-semibold flex-shrink-0"
              aria-hidden="true"
            >
              F
            </div>
            {!sidebarCollapsed && (
              <div className="truncate">
                <div className="font-serif text-lg font-medium tracking-tight text-ink leading-none">
                  FinFlow
                </div>
                <p className="font-mono text-[9px] uppercase tracking-[0.14em] text-ink-muted mt-0.5 truncate">
                  Livro-Razão Local
                </p>
              </div>
            )}
          </div>

          <button
            type="button"
            onClick={() => setSidebarCollapsed && setSidebarCollapsed(!sidebarCollapsed)}
            title={sidebarCollapsed ? 'Expandir menu' : 'Recolher menu'}
            className="p-1 rounded-[4px] text-ink-muted hover:text-ink hover:bg-subtle transition-colors flex-shrink-0"
          >
            {sidebarCollapsed ? <PanelLeftOpen className="w-4 h-4" /> : <PanelLeftClose className="w-4 h-4" />}
          </button>
        </div>

        {/* Navigation Groups */}
        <div className="flex-1 overflow-y-auto py-4 px-2.5 space-y-5">
          {navGroups.map((group) => (
            <div key={group.title} className="space-y-1">
              {!sidebarCollapsed && (
                <p className="px-2.5 font-mono text-[10px] font-medium uppercase tracking-[0.12em] text-ink-muted mb-1.5">
                  {group.title}
                </p>
              )}
              {group.items.map((tab) => {
                const Icon = tab.icon;
                const isActive = currentTab === tab.id;
                return (
                  <button
                    key={tab.id}
                    type="button"
                    onClick={() => setCurrentTab(tab.id)}
                    title={sidebarCollapsed ? tab.label : undefined}
                    className={`relative w-full h-9 flex items-center justify-between px-2.5 rounded-[5px] text-xs transition-colors ${
                      isActive
                        ? 'bg-subtle text-ink font-semibold'
                        : 'text-ink-secondary hover:bg-subtle/60 hover:text-ink font-medium'
                    }`}
                  >
                    {isActive && (
                      <span
                        className="absolute left-0 top-1.5 bottom-1.5 w-[2px] bg-ink rounded-full"
                        aria-hidden="true"
                      />
                    )}

                    <div className={`flex items-center gap-2.5 min-w-0 ${sidebarCollapsed ? 'mx-auto' : ''}`}>
                      <Icon className={`w-4 h-4 flex-shrink-0 ${isActive ? 'text-ink' : 'text-ink-muted'}`} />
                      {!sidebarCollapsed && <span className="truncate">{tab.label}</span>}
                    </div>

                    {!sidebarCollapsed && tab.badge > 0 && (
                      <span title={tab.badgeTitle} className={`stamp ${tab.badgeStyle}`}>
                        {tab.badge}
                      </span>
                    )}
                  </button>
                );
              })}
            </div>
          ))}
        </div>

        {/* Sidebar Footer */}
        <div className="p-2.5 border-t border-line space-y-2">
          <button
            type="button"
            onClick={onOpenImport}
            title="Importar Extrato (.OFX / .CSV)"
            className={`btn-hairline w-full ${sidebarCollapsed ? 'px-0' : ''}`}
          >
            <UploadCloud className="w-3.5 h-3.5 text-ink-secondary flex-shrink-0" />
            {!sidebarCollapsed && <span className="truncate">Importar .OFX / .CSV</span>}
          </button>

          <div
            className={`flex items-center ${
              sidebarCollapsed ? 'flex-col gap-1.5' : 'justify-between'
            } pt-1`}
          >
            <button
              type="button"
              onClick={() => setDarkMode(!darkMode)}
              title={darkMode ? 'Mudar para Modo Claro' : 'Mudar para Modo Escuro'}
              className="inline-flex items-center gap-1.5 px-2 py-1.5 rounded-[5px] text-xs font-medium text-ink-secondary hover:text-ink hover:bg-subtle transition-colors"
            >
              {darkMode ? <Sun className="w-3.5 h-3.5 text-warn" /> : <Moon className="w-3.5 h-3.5" />}
              {!sidebarCollapsed && <span>{darkMode ? 'Claro' : 'Escuro'}</span>}
            </button>

            {!sidebarCollapsed && (
              <span className="inline-flex items-center gap-1 font-mono text-[9px] uppercase tracking-wider text-ink-muted">
                <span className="w-1.5 h-1.5 rounded-full bg-ledger" aria-hidden="true" />
                SQLite
              </span>
            )}

            <button
              type="button"
              onClick={() => setPrivacyMode && setPrivacyMode(!privacyMode)}
              title={privacyMode ? 'Mostrar valores' : 'Modo Privacidade (Ocultar R$)'}
              className={`p-1.5 rounded-[5px] transition-colors ${
                privacyMode
                  ? 'bg-ink text-ink-inverse'
                  : 'text-ink-muted hover:text-ink hover:bg-subtle'
              }`}
            >
              {privacyMode ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
            </button>
          </div>
        </div>
      </aside>

      {/* Top Sticky Editorial Masthead */}
      <header
        className={`sticky top-0 z-30 bg-canvas/90 backdrop-blur-sm border-b border-line transition-all duration-200 ${
          sidebarCollapsed ? 'lg:pl-16' : 'lg:pl-60'
        }`}
      >
        <div className="max-w-7xl mx-auto px-4 sm:px-6 lg:px-8">
          <div className="flex items-center justify-between h-16 gap-3">
            {/* Left: Mobile Monogram or Desktop Editorial Page Masthead */}
            <div className="flex items-center gap-3 min-w-0">
              <div className="flex lg:hidden items-center gap-2">
                <div className="w-7 h-7 rounded-[4px] bg-ink text-ink-inverse flex items-center justify-center font-serif italic text-base font-semibold">
                  F
                </div>
                <span className="font-serif text-lg font-medium text-ink">FinFlow</span>
              </div>

              <div className="hidden lg:block min-w-0">
                <span className="ledger-label block">
                  SEÇÃO {activeTabObj.code} · COMPETÊNCIA
                </span>
                <div className="flex items-baseline truncate">
                  <h1 className="font-serif text-xl sm:text-[22px] font-medium text-ink tracking-tight leading-tight">
                    {activeTabObj.label}
                  </h1>
                  <span className="hidden xl:inline font-sans text-xs font-normal text-ink-muted ml-2 truncate">
                    — {activeTabObj.subtitle}
                  </span>
                </div>
              </div>
            </div>

            {/* Right Actions: Mechanical Month Stepper, Privacy, Quick Actions */}
            <div className="flex items-center gap-2">
              {/* Mechanical Month Stepper */}
              <div className="inline-flex items-center h-8 border border-line bg-surface rounded-[5px] divide-x divide-line overflow-hidden">
                <button
                  type="button"
                  onClick={handlePrevMonth}
                  title="Mês Anterior"
                  className="h-full px-2 text-ink-secondary hover:text-ink hover:bg-subtle transition-colors"
                >
                  <ChevronLeft className="w-3.5 h-3.5" />
                </button>
                <button
                  type="button"
                  onClick={() => !isCurrentRealMonth && setSelectedMonth(currentRealMonth)}
                  title={isCurrentRealMonth ? 'Mês corrente' : 'Clique para voltar ao mês corrente'}
                  className="h-full px-2.5 font-mono text-[11px] font-medium text-ink uppercase tracking-wider min-w-[96px] inline-flex items-center justify-center gap-1.5 tabular-nums hover:bg-subtle/60 transition-colors"
                >
                  {!isCurrentRealMonth && (
                    <span className="w-1.5 h-1.5 rounded-full bg-ledger flex-shrink-0" aria-hidden="true" />
                  )}
                  <span>{getMonthDisplay()}</span>
                </button>
                <button
                  type="button"
                  onClick={handleNextMonth}
                  title="Próximo Mês"
                  className="h-full px-2 text-ink-secondary hover:text-ink hover:bg-subtle transition-colors"
                >
                  <ChevronRight className="w-3.5 h-3.5" />
                </button>
              </div>

              {/* Privacy Mode Toggle */}
              <button
                type="button"
                onClick={() => setPrivacyMode && setPrivacyMode(!privacyMode)}
                title={privacyMode ? 'Mostrar valores monetários' : 'Ocultar valores (Modo Privacidade)'}
                className={
                  privacyMode
                    ? 'btn-ink px-2'
                    : 'btn-hairline px-2'
                }
              >
                {privacyMode ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
              </button>

              {/* Dark Mode Toggle on Mobile */}
              <button
                type="button"
                onClick={() => setDarkMode(!darkMode)}
                title={darkMode ? 'Modo Claro' : 'Modo Escuro'}
                className="lg:hidden btn-hairline px-2"
              >
                {darkMode ? <Sun className="w-3.5 h-3.5 text-warn" /> : <Moon className="w-3.5 h-3.5" />}
              </button>

              {/* Import Button */}
              <button
                type="button"
                onClick={onOpenImport}
                title="Importar extrato bancário .OFX ou .CSV"
                className="btn-hairline"
              >
                <UploadCloud className="w-3.5 h-3.5 text-ink-secondary" />
                <span className="hidden md:inline">Importar</span>
              </button>

              {/* Quick New Recurrence Button */}
              {onOpenNewRecurrence && (
                <button
                  type="button"
                  onClick={onOpenNewRecurrence}
                  title="Programar custo ou receita recorrente"
                  className="hidden sm:inline-flex btn-hairline"
                >
                  <CalendarClock className="w-3.5 h-3.5 text-ink-secondary" />
                  <span className="hidden xl:inline">+ Fixo</span>
                </button>
              )}

              {/* New Transaction Button */}
              <button
                type="button"
                onClick={onOpenNewTransaction}
                className="btn-ink"
              >
                <Plus className="w-3.5 h-3.5" />
                <span className="hidden sm:inline">Lançamento</span>
              </button>
            </div>
          </div>

          {/* Mobile Horizontal Tab Strip */}
          <div className="flex lg:hidden border-t border-line overflow-x-auto gap-2 no-scrollbar">
            {allTabs.map((tab) => {
              const Icon = tab.icon;
              const isActive = currentTab === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => setCurrentTab(tab.id)}
                  className={`flex items-center gap-1 py-2.5 text-[11px] sm:text-xs whitespace-nowrap border-b-2 transition-colors flex-shrink-0 ${
                    isActive
                      ? 'border-ink text-ink font-semibold'
                      : 'border-transparent text-ink-secondary hover:text-ink font-medium'
                  }`}
                >
                  <Icon className="w-3.5 h-3.5" />
                  <span>{tab.label}</span>
                  {tab.badge > 0 && (
                    <span className={`stamp ${tab.badgeStyle}`}>
                      {tab.badge}
                    </span>
                  )}
                </button>
              );
            })}
          </div>
        </div>
      </header>
    </>
  );
}

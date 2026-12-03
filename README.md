# 💰 FinFlow • Controle Financeiro Pessoal Inteligente (Local-First)

Um sistema completo, moderno e focado em **Gestão Financeira Pessoal**, projetado com estética **Editorial & Swiss Ledger** (Tailwind CSS + React, tipografia *Newsreader* + *Plus Jakarta Sans* + *JetBrains Mono*), gráficos interativos (Recharts), persistência 100% local em **SQLite** (`backend/financeiro.db`), **Motor Inteligente de Similaridade & Categorização Automática de Extratos**, **Gestão Interativa de Custos/Receitas Recorrentes** e **Simuladores de Inflação e Reserva de Emergência**.

---

## ✨ Principais Funcionalidades

### 1. 🧠 Motor de Similaridade e Auto-Categorização de Extratos (OFX / CSV)
- **Normalização Bancária Brasileira:** Remove automaticamente ruídos de extratos (datas `DD/MM`, códigos NSU/DOC, dígitos de cartão `*1234`, prefixos `PIX ENVIADO`, `COMPRA CARTAO DEBITO`, `PAG*`, `MP*`, etc.) e acentuação.
- **Pipeline de Classificação em 4 Camadas:**
  1. **Regras Determinísticas Aprendidas (`RULE`):** Regras salvas pelo usuário ou aprendidas automaticamente ao categorizar lançamentos.
  2. **Similaridade Histórica Híbrida (`SIMILARITY`):** Compara novas descrições com todo o histórico categorizado usando *Jaccard Token Overlap*, *SequenceMatcher* e proximidade de valor.
  3. **Dicionário Semântico Nacional (`KEYWORD`):** Reconhece estabelecimentos, farmácias, mercados, apps de transporte, entregas e serviços recorrentes.
  4. **Agrupamento por Similaridade em Lote (`similarity_group_id`):** Na pré-visualização da importação, agrupa lançamentos parecidos entre si e permite categorizar todos com **1 clique**.
- **Aprendizado Ativo (Feedback Loop):** Ao alterar a categoria de uma transação na tabela, o FinFlow detecta automaticamente se existem outros lançamentos similares e oferece atualizar todos + memorizar a regra para os próximos extratos.
- **Sinalização de Fatura & "Remover da fatura":** Marque categorias de fatura (`is_invoice`) para poder lançar gastos individuais do cartão já categorizados e abatê-los automaticamente do pagamento da fatura no mês sem duplicar despesas.

### 2. 🔁 Gestão Clara e Interativa de Custos e Receitas Recorrentes
- **Criador Interativo com Templates e Preview Natural:** Permite cadastrar facilmente compromissos como *"R$ 100 todo dia 15 para minha namorada comprar maquiagem (PIX)"*, aluguel, assinaturas, parcelamentos ou salário fixo.
- **Agenda Cronológica, Calendário Mensal e Visão Anualizada (12x):** Acompanhe vencimentos por status (*Pago*, *Vence em breve*, *Atrasado*, *Pulado*), alterne entre impacto mensal e anualizado, confirme pagamentos em 1 clique ou pule meses específicos sem apagar a regra.
- **Conciliação Automática na Importação:** Ao importar um extrato OFX/CSV, o sistema cruza data, valor e palavras-chave com as recorrências previstas no mês, vinculando o lançamento (`recurring_id`) sem duplicar o gasto no orçamento.
- **Detector de Candidatos Recorrentes:** Analisa o histórico de transações para sugerir gastos que se repetem mensalmente.

### 3. 📊 Métricas de Gestão Pessoal & Estética "Editorial & Swiss Ledger"
- **Safe-to-Spend (*Livre para Gastar no Mês*):** Mostra o valor real disponível descontando não apenas os gastos já realizados, mas também os compromissos recorrentes pendentes até o fim do mês.
- **Termômetro 50 / 30 / 20:** Distribuição automática da renda entre *Essenciais (50%)*, *Estilo de Vida (30%)* e *Poupança (20%)* com régua de referência visual.
- **Variação Mensal (Deltas MoM):** Comparação percentual automática de receitas e despesas contra o mês anterior.
- **Navegação Desktop Sidebar + Masthead Editorial + Modo Privacidade (`R$ •••••`):** Layout responsivo com temas em papel arquival (Claro) e carbono/obsidiana (Escuro), bordas arquiteturais `1px`, números tabulares (`tabular-nums`), marcadores dinâmicos por categoria (`<CategoryDot />` e `<CategoryMark />`) e notificações não-bloqueantes (`ToastProvider`).

---

## 🛠️ Stack Tecnológico

* **Banco de Dados:** SQLite (`backend/financeiro.db`) com migração automática e não-destrutiva na inicialização.
* **Backend:** Python 3.12+ + Flask + Waitress + SQLAlchemy 2 (100% Python puro, compatível com ARM / Termux).
* **Frontend:** React 18 + Vite + Tailwind CSS + Recharts + Lucide Icons (build estático em `frontend/dist/`).

---

## 📂 Arquitetura de Pastas

```text
controle_financeiro/
├── backend/
│   ├── app/
│   │   ├── main.py                  # Inicialização FastAPI, CORS, Lifespan e migrações
│   │   ├── database.py              # Conexão SQLite e ensure_schema_migrations()
│   │   ├── models.py                # Category, Transaction, CategorizationRule, RecurringItem, RecurringSkip, CategoryBudget
│   │   ├── schemas.py               # Schemas Pydantic v2
│   │   ├── crud.py                  # Consultas, Safe-to-Spend, 50/30/20, inflação e reserva
│   │   ├── seed.py                  # Categorias padrão
│   │   ├── services/
│   │   │   ├── categorizer.py       # Motor de similaridade híbrida, limpeza BR e regras
│   │   │   ├── recurrences.py       # Motor de recorrências, conciliação e detecção de candidatos
│   │   │   └── statement_parser.py  # Parser OFX/CSV integrado com similaridade e recorrências
│   │   └── routers/
│   │       ├── dashboard.py         # /api/dashboard/overview
│   │       ├── transactions.py      # /api/transactions (filtros, bulk-delete, aprendizado)
│   │       ├── categories.py        # /api/categories
│   │       ├── categorization.py    # /api/categorization (rules, suggest, similar-existing, apply-bulk)
│   │       ├── recurrences.py       # /api/recurrences (CRUD, month-overview, confirm, skip, candidates)
│   │       ├── import_statements.py # /api/import (preview e confirm com aprendizado)
│   │       ├── budgets.py           # /api/budgets (com comprometimento recorrente)
│   │       ├── projections.py       # /api/projections/inflation
│   │       └── emergency_fund.py    # /api/emergency-fund/overview
│   ├── tests/
│   │   └── test_finflow_v2.py       # Suíte de testes unitários e de integração
│   ├── financeiro.db                # Banco SQLite local
│   └── requirements.txt
├── frontend/
│   ├── src/
│   │   ├── components/
│   │   │   ├── Navbar.jsx               # Sidebar colapsável + Topbar + Modo Privacidade
│   │   │   ├── ToastProvider.jsx        # Sistema global de Toasts e Modal de Confirmação
│   │   │   ├── SummaryCards.jsx         # Safe-to-Spend, Deltas MoM, Termômetro 50/30/20
│   │   │   ├── ChartsSection.jsx        # Evolução Mensal, Donut com centro KPI e Agenda Rápida
│   │   │   ├── RecurrencesView.jsx      # Hub de Recorrentes (Agenda, Calendário, Anualizado 12x)
│   │   │   ├── RecurringModal.jsx       # Criador interativo com templates e preview natural
│   │   │   ├── TransactionsView.jsx     # Tabela interativa, categoria inline, lote e filtros
│   │   │   ├── TransactionModal.jsx     # Modal com sugestão automática de categoria em tempo real
│   │   │   ├── ImportStatementModal.jsx # Importador OFX/CSV com clusters de similaridade
│   │   │   ├── CategoriesView.jsx       # Categorias com seletor de ícones + Regras Automáticas
│   │   │   ├── BudgetingView.jsx        # Orçamento Teto com gastos previstos recorrentes
│   │   │   ├── InflationModule.jsx      # Simulador de Inflação Composta
│   │   │   └── EmergencyFundCalculator.jsx
│   │   ├── utils/
│   │   │   ├── formatters.js            # Formatação BRL (R$), máscara de privacidade e datas
│   │   │   └── categoryIcons.jsx        # Mapa dinâmico de ícones Lucide
│   │   ├── api.js
│   │   └── App.jsx
├── PLANO_DESENVOLVIMENTO.md         # Especificação técnica e arquitetura detalhada
├── start.sh                         # Inicialização rápida Linux / macOS
├── start.bat                        # Inicialização rápida Windows
└── README.md
```

---

## 🚀 Como Executar Localmente

### Execução Automática com 1 Comando

No terminal Linux / Termux / macOS (processo único servindo backend + `frontend/dist` na porta `$PORT`):
```bash
PORT=8080 ./start.sh
```

No Windows:
```cmd
start.bat
```

- **Interface Web (Processo Único):** [http://localhost:8080](http://localhost:8080) (ou `http://$HOST:$PORT`)
- **Healthcheck da API:** [http://localhost:8080/api/health](http://localhost:8080/api/health)

### Executando os Testes Automatizados

```bash
./venv/bin/python -m unittest discover -s backend/tests -v
```

---

## 🗄️ Estrutura do Banco de Dados SQLite

* **`categories`:** `id`, `name`, `type`, `color`, `icon`, `is_essential`, `created_at`
* **`transactions`:** `id`, `description`, `normalized_description`, `external_id`, `amount`, `date`, `type`, `sub_type`, `category_id`, `payment_method`, `notes`, `categorization_source`, `categorization_confidence`, `recurring_id`, `recurring_period`, `created_at`
* **`categorization_rules`:** `id`, `pattern`, `match_type`, `category_id`, `type_filter`, `min_amount`, `max_amount`, `priority`, `usage_count`, `is_active`, `created_at`, `updated_at`
* **`recurring_items`:** `id`, `title`, `description`, `match_keywords`, `amount`, `is_variable_amount`, `type`, `sub_type`, `category_id`, `payment_method`, `kind`, `frequency`, `day_of_month`, `day_of_week`, `month_of_year`, `start_date`, `end_date`, `total_installments`, `auto_create_transaction`, `is_active`, `notes`, `created_at`, `updated_at`
* **`recurring_skips`:** `id`, `recurring_id`, `period`, `reason`, `created_at`
* **`category_budgets`:** `id`, `category_id`, `monthly_limit`, `updated_at`

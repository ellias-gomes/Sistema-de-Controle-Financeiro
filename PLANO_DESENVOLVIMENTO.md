# Plano Mestre de Evolução — FinFlow (Controle Financeiro Pessoal)

> **Objetivo deste documento:** Servir como especificação técnica, de produto e de design (UI/UX) completa para que um agente ou desenvolvedor possa ler este arquivo e implementar todas as evoluções de forma autônoma, consistente e segura sobre a base atual do projeto.

---

## 1. Diagnóstico do Sistema Atual

### 1.1 Stack e Estrutura Existente
- **Backend:** Python 3.12 + FastAPI + SQLAlchemy 2.0 + Pydantic v2 + SQLite local (`backend/financeiro.db`).
  - Modelos atuais em [models.py](file:///media/elliasgomes/HD_1TB/apps/controle_financeiro/backend/app/models.py): `Category`, `CategoryBudget`, `Transaction`.
  - Routers em `backend/app/routers/`: `dashboard.py`, `transactions.py`, `categories.py`, `projections.py`, `import_statements.py`, `budgets.py`.
  - Parser de extratos em [statement_parser.py](file:///media/elliasgomes/HD_1TB/apps/controle_financeiro/backend/app/services/statement_parser.py) (suporte a `.OFX` e `.CSV`).
- **Frontend:** React 18 + Vite + Tailwind CSS + Recharts + Lucide Icons.
  - Estado mestre em [App.jsx](file:///media/elliasgomes/HD_1TB/apps/controle_financeiro/frontend/src/App.jsx) e cliente HTTP em [api.js](file:///media/elliasgomes/HD_1TB/apps/controle_financeiro/frontend/src/api.js).
  - Componentes em `frontend/src/components/`: `Navbar.jsx`, `SummaryCards.jsx`, `ChartsSection.jsx`, `TransactionsView.jsx`, `TransactionModal.jsx`, `CategoriesView.jsx`, `BudgetingView.jsx`, `InflationModule.jsx`, `EmergencyFundCalculator.jsx`, `ImportStatementModal.jsx`.

### 1.2 Gargalos, Lacunas e Bugs Identificados na Base Atual
1. **Categorização Estática e Sem Memória (`statement_parser.py`):**
   - A função `suggest_category` usa apenas um dicionário fixo (`KEYWORD_MAPPINGS`) e palavras do nome da categoria.
   - **Não aprende** com transações já categorizadas pelo usuário no banco (`Transaction`) nem guarda regras aprendidas.
   - **Não agrupa nem compara lançamentos parecidos** (ex.: duas compras diferentes no extrato com descrições semelhantes como `"PIX ENVIADO MARIA 12/10"` e `"PIX ENVIADO MARIA 15/11"`, ou estabelecimentos com códigos aleatórios).
   - A detecção de duplicidade em `process_statement_file` usa `ex_desc[:10] == norm_desc[:10]`, o que gera **falsos positivos** quando duas transações distintas no mesmo dia e mesmo valor começam com o mesmo prefixo bancário (ex.: `"PIX ENVIADO ..."`).
2. **Ausência Total de Custos e Receitas Recorrentes:**
   - Não existe modelo nem interface para lançamentos recorrentes (ex.: *"transferir R$ 100,00 todo dia 15"*, aluguel, assinaturas, salário fixo).
   - Não há previsão de vencimentos futuros no mês, nem conciliação automática quando o lançamento recorrente aparece no extrato bancário importado.
3. **Bug Crítico de Cascade no SQLAlchemy (`models.py`):**
   - Em `Category.transactions` (`models.py:17`), está definido `cascade="all, delete-orphan"`, enquanto `Transaction.category_id` (`models.py:46`) define `ondelete="SET NULL"`. No SQLAlchemy ORM, `delete-orphan` faz com que excluir uma categoria **apague todas as transações ligadas a ela** em vez de apenas deixá-las sem categoria (`category_id = NULL`). Isso precisa ser corrigido.
4. **Ausência de Migração Incremental no SQLite (`main.py` / `database.py`):**
   - `Base.metadata.create_all(bind=engine)` cria tabelas novas, mas **não adiciona colunas novas** em tabelas já existentes no arquivo `backend/financeiro.db`. Qualquer alteração em `Transaction` ou `Category` exigirá uma rotina idempotente de migração (`ALTER TABLE`) na inicialização.
5. **Limitações de UI/UX e Estética:**
   - **Navegação saturada:** `Navbar.jsx` possui 6 abas em uma barra horizontal superior; adicionar "Recorrências" deixará o topo apertado em telas médias.
   - **Diálogos nativos do navegador:** Uso de `alert()` e `window.confirm()` em `App.jsx`, `TransactionsView.jsx`, `BudgetingView.jsx` e `ImportStatementModal.jsx`, quebrando a imersão visual.
   - **Números sem alinhamento tabular:** Falta `tabular-nums` nos valores monetários (`R$`), causando desalinhamento vertical em tabelas e listas.
   - **Ícones de categoria subutilizados:** `Category.icon` existe no banco e no `seed.py` (`Home`, `ShoppingCart`, `Car`, etc.), mas `CategoriesView.jsx` e `TransactionsView.jsx` renderizam apenas `<Tag />` estático e não há seletor de ícones no cadastro.
   - **Métricas incompletas para uso pessoal:** O Dashboard mostra saldo acumulado histórico, mas não responde às perguntas principais do dia a dia: *"Quanto ainda posso gastar este mês com segurança?"*, *"Quanto já está comprometido com contas fixas/recorrentes?"* e *"Como vou fechar o mês?"*.

---

## 2. Pesquisa de Mercado: Métodos, Métricas e Estética para Gestão de Gastos Pessoais

Esta seção consolida benchmarks de sistemas modernos de Personal Finance Management (PFM) como **Copilot Money**, **Monarch Money**, **Lunch Money** e **YNAB**, adaptados para uso pessoal local.

### 2.1 Estética e Princípios de Design ("Editorial Calm")
Dinheiro carrega peso emocional; interfaces financeiras ruins aumentam a ansiedade através de excesso de informação, cores agressivas e tabelas densas demais.
1. **Editorial Calm & Restraint:**
   - Evitar estética "cripto/neon" ou tabelas pesadas estilo ERP corporativo.
   - Priorizar **tipografia limpa**, **espaçamento generoso**, **bordas sutis (`1px` hairline)** e hierarquia clara entre fundo (canvas) e cartões elevados.
   - **Dark Mode Cinematográfico & Light Mode Editorial:**
     - Dark: Canvas `#090D16`, Superfície primária `#111827`, Superfície elevada `#1E293B`, Bordas `slate-800/70` (`rgba(255,255,255,0.06)`).
     - Light: Canvas `#F8FAFC`, Superfície `#FFFFFF`, Bordas `slate-200/80`.
2. **Cor Estritamente Semântica:**
   - **Esmeralda (`#10B981`)**: Entradas, saldo positivo, metas saudáveis.
   - **Rosa/Coral (`#F43F5E`)**: Saídas, estouro de teto, déficit.
   - **Âmbar (`#F59E0B`)**: Atenção (80%+ do teto), pendências, vencimentos próximos.
   - **Índigo/Violeta (`#6366F1` / `#8B5CF6`)**: Inteligência automática (sugestões por similaridade, regras aprendidas) e previsões.
   - Nunca pintar cartões inteiros com cores saturadas; usar tintas suaves (`bg-emerald-500/10`) e indicadores discretos.
3. **Tipografia Numérica (`tabular-nums`):**
   - Todo valor monetário, percentual e data em tabelas/cards deve usar `tabular-nums` (`font-variant-numeric: tabular-nums`) para alinhamento vertical perfeito de centavos e colunas.
4. **Feedback Humano e Não-Punitivo (*Anxiety-Reducing Microcopy*):**
   - Substituir mensagens alarmistas por orientações construtivas (ex.: em vez de *"Você gastou demais!"*, usar *"Faltam R$ 120,00 para atingir o teto planejado de Alimentação"*).
   - **Human-in-the-Loop para automações:** Quando o sistema sugerir uma categoria por similaridade, exibir de forma transparente **por que** sugeriu e dar opção rápida de confirmar, corrigir ou aplicar a similares.
5. **Empty States Intencionais e Micro-interações:**
   - Estados vazios devem orientar o próximo passo com CTA claro (ex.: importar extrato ou criar primeira recorrência).
   - Substituir `alert()`/`confirm()` por **Toasts** (canto inferior direito, com ação de *Desfazer* quando aplicável) e **Modais de confirmação** consistentes com o Design System.

### 2.2 Métricas Essenciais para Gestão de Gastos Pessoais
Sistemas pessoais devem responder à pergunta *"Estou bem financeiramente hoje e até o fim do mês?"*, priorizando métricas acionáveis em vez de apenas somatórios históricos:

| Métrica | Fórmula / Definição | Por que importa para uso pessoal | Onde exibir |
| :--- | :--- | :--- | :--- |
| **Safe-to-Spend (Livre para Gastar no Mês)** | `(Receitas Realizadas + Receitas Recorrentes Pendentes no Mês) - (Despesas Realizadas + Recorrências Pendentes no Mês)` (com opção de descontar meta de poupança) | Evita a ilusão do "tenho dinheiro na conta hoje" quando ainda faltam contas ou compromissos (ex.: dia 15) a vencer no mês. | Card principal (Verdict Row) no Dashboard |
| **Projeção de Fechamento do Mês** | `Resultado Atual do Mês + (Receitas Recorrentes Pendentes - Despesas Recorrentes Pendentes)` | Mostra se o mês terminará no azul ou no vermelho considerando o que já está programado. | Card secundário / Fluxo de Caixa |
| **Comprometimento Fixo (Burn Rate Fixo)** | `(Total de Despesas Recorrentes Mensais / Renda Mensal Média ou do Mês) * 100` | Indica rigidez do orçamento. Benchmark saudável: **≤ 50%** da renda líquida. | Hub de Recorrências + Dashboard |
| **Distribuição 50 / 30 / 20** | `% Essenciais` (meta ~50%) vs `% Estilo de Vida` (meta ~30%) vs `% Taxa de Poupança` (meta ~20%) | Dá clareza imediata sobre equilíbrio de estilo de vida usando a flag `is_essential` que já existe no sistema. | Novo widget visual no Dashboard |
| **Personal Runway (Autonomia)** | `Saldo Líquido Atual / (Média Mensal de Gastos Essenciais + Recorrentes Essenciais)` | Mede quantos meses o usuário sobrevive se a renda parar hoje (conecta diretamente com a Reserva de Emergência). | Dashboard (resumo) + `EmergencyFundCalculator` |
| **Custo Anualizado de Recorrências** | `Valor Mensal Equivalente * 12` | Efeito psicológico poderoso: ver que R$ 100/mês = **R$ 1.200/ano** ajuda a auditar gastos pequenos recorrentes. | Hub de Recorrências (toggle Mensal / Anual) |
| **Delta vs. Mês Anterior** | `((Atual - Mês Anterior) / Mês Anterior) * 100` | Dá contexto imediato se o gasto do mês está subindo ou caindo sem precisar abrir relatórios. | Cards do Dashboard |

### 2.3 Métodos de Categorização Automática por Similaridade
Extratos bancários brasileiros (OFX/CSV de Nubank, Inter, Itaú, Bradesco, BB, Santander) contêm muito ruído variável: datas, horas, números de autorização, CPF/CNPJ parciais, prefixos genéricos (`PIX ENVIADO`, `COMPRA NO DEBITO`, `TRANSFERENCIA RECEBIDA`) e parcelas (`02/10`).

A abordagem padrão da indústria para ambientes locais (sem dependência de API externa paga e com privacidade 100% local) é um **Pipeline Híbrido em 4 Camadas** com **Aprendizado Ativo**:

1. **Camada 0 — Pré-processamento & Normalização Bancária:**
   - Remover acentos, converter para minúsculas.
   - Extrair/limpar ruídos específicos de extratos BR via regex:
     - Prefixos operacionais para matching de entidade (guardando o original na descrição): `pix enviado`, `pix recebido`, `transf pix`, `transferencia recebida`, `compra cartao`, `compra no debito`, `pagto cobranca`, `debito automatico`, `estorno`.
     - Remover datas embutidas (`\d{2}/\d{2}(/\d{2,4})?`), horários (`\d{2}:\d{2}`), sequências longas de dígitos (`\d{4,}`), máscaras (`\*+\d+`, `x{3,}`), indicadores de parcela (`\b\d{1,2}/\d{1,2}\b`), CNPJ/CPF formatados e palavras genéricas (stopwords bancárias: `ltda`, `eireli`, `me`, `epp`, `sa`, `brasil`, `pagamentos`, `instituicao`, `banco`).
   - Resultado: `merchant_key` / `normalized_description` limpa (ex.: `"PIX ENVIADO - MARIA SILVA 15/10 *4821"` → `"maria silva"`).

2. **Camada 1 — Regras Personalizadas do Usuário (`CategorizationRule`):**
   - Precedência máxima (confiança `1.0`).
   - Suporta modos: `CONTAINS` (contém substring normalizada), `EXACT` (igual à descrição normalizada), `STARTS_WITH`, `REGEX`.
   - Pode filtrar opcionalmente por `transaction_type` (`EXPENSE`/`INCOME`) e faixa de valor (`min_amount`/`max_amount`) — útil quando o mesmo destinatário tem significados diferentes por valor.
   - Criada manualmente pelo usuário OU **automaticamente** quando o usuário corrige uma categoria e aceita lembrar a regra.

3. **Camada 2 — Similaridade com o Histórico do Usuário (Matching Fuzzy + Tokens):**
   - Compara a descrição normalizada do novo lançamento contra transações já categorizadas no banco `Transaction` (agrupadas por `normalized_description` + `category_id` para performance e estabilidade).
   - **Score Composto de Similaridade (`0.0` a `1.0`):**
     - **Similaridade de Tokens (Jaccard / Overlap de palavras significativas):** Excelente quando a ordem das palavras muda ou há palavras extras (peso ~`0.45`).
     - **Similaridade de Sequência (`difflib.SequenceMatcher` + bônus de prefixo estilo Jaro-Winkler):** Captura pequenas variações de grafia/abreviações, ex.: `DROGASIL 142` vs `DROGASIL FILIAL 08` (peso ~`0.45`).
     - **Afinidade de Valor e Tipo (Heurística contextual):** Mesmo `type` (`INCOME`/`EXPENSE`) é obrigatório; se o valor estiver dentro de ±20% do histórico daquele favorecido, ganha bônus `+0.10` (ótimo para recorrências como R$ 100 para namorada ou mensalidades!).
   - **Faixas de Decisão:**
     - `score >= 0.85`: **Alta confiança** — aplica categoria automaticamente com badge `Similar ao histórico (XX%)`.
     - `0.65 <= score < 0.85`: **Sugestão média** — aplica ou sugere com destaque visual âmbar/índigo (`Sugestão (XX%) — confirmar?`) para o usuário validar com 1 clique.
     - `score < 0.65`: passa para Camada 3.

4. **Camada 3 — Dicionário Global de Marcas e Palavras-chave (`KEYWORD_MAPPINGS`):**
   - O motor atual do `statement_parser.py`, expandido e organizado com fronteiras de palavra, usando a descrição normalizada.
   - Confiança marcada como `KEYWORD` (`0.75`).

5. **Camada 4 — Agrupamento de Similares no Lote & Retroalimentação (*Active Learning*):**
   - Durante a importação de um extrato (ex.: 80 linhas), se houver 5 transações sem categoria parecida entre si (ex.: `"PADARIA PAO QUENTE 01/10"`, `"PADARIA PAO QUENTE 08/10"`, ...), o sistema **agrupa por cluster de similaridade**!
   - Quando o usuário escolhe a categoria da primeira na tabela de preview, a UI oferece instantaneamente um botão inline (ou aplica opcionalmente): *"Aplicar 'Alimentação & Mercado' para +4 lançamentos parecidos neste extrato"*.
   - Ao editar a categoria de uma transação já salva em `TransactionsView` (ou `TransactionModal`), o backend verifica quantas outras transações existentes possuem alta similaridade (≥ 0.80) e categoria diferente/vazia, permitindo aplicar em lote retroativamente e criar uma `CategorizationRule`.

---

## 3. Funcionalidades a Alterar e Adicionar (Detalhamento Técnico)

### 3.1 Correções Estruturais Obrigatórias no Backend
1. **Fix de Cascade em `backend/app/models.py`:**
   - Na classe `Category`, alterar `transactions = relationship("Transaction", back_populates="category", cascade="all, delete-orphan")` para `transactions = relationship("Transaction", back_populates="category", passive_deletes=True)`.
   - Isso garante que deletar uma categoria preserve o histórico financeiro das transações com `category_id = None` ("Sem Categoria"), conforme já declarado no `ondelete="SET NULL"`.
2. **Sistema de Migração Automática Idempotente (`backend/app/database.py` + `main.py`):**
   - Criar função `ensure_schema_migrations(engine)` executada no `lifespan` logo após `Base.metadata.create_all(bind=engine)`.
   - Ela inspeciona `PRAGMA table_info(transactions)` (e demais tabelas alteradas) e executa `ALTER TABLE ... ADD COLUMN ...` apenas para colunas ausentes, garantindo 100% de compatibilidade com o `backend/financeiro.db` já existente do usuário.
3. **Otimização e Correção da Detecção de Duplicidade (`statement_parser.py`):**
   - Substituir a checagem ingênua `ex_desc[:10] == norm_desc[:10]` por uma comparação justa: mesma data (`ex.date == item["date"]`), mesmo valor (`abs(ex.amount - item["amount"]) < 0.01`), mesmo `type`, e **similaridade normalizada ≥ 0.85** (ou igualdade após limpeza de ruído) OU mesmo `fitid` (para OFX, caso armazenemos `external_id`/`fitid` opcionalmente na `Transaction`).

---

### 3.2 Módulo 1: Motor de Similaridade & Categorização Inteligente

#### A. Alterações no Banco de Dados (`models.py`)
1. **Novos campos em `Transaction`:**
   - `normalized_description = Column(String(255), nullable=True, index=True)` — texto limpo para matching rápido.
   - `external_id = Column(String(120), nullable=True, index=True)` — armazena `FITID` do OFX para detecção exata de duplicatas.
   - `categorization_source = Column(String(30), nullable=True, default="MANUAL")` — valores: `'MANUAL'`, `'RULE'`, `'SIMILARITY'`, `'KEYWORD'`, `'RECURRING'`, `'BULK'`.
   - `categorization_confidence = Column(Float, nullable=True)` — score `0.0` a `1.0` quando automático.
   - `recurring_id = Column(Integer, ForeignKey("recurring_items.id", ondelete="SET NULL"), nullable=True, index=True)` — vínculo com recorrência (ver Módulo 2).
   - `recurring_period = Column(String(7), nullable=True)` — competência `YYYY-MM` (ou `YYYY-MM-DD` para semanais/quinzenais) da ocorrência conciliada.

2. **Nova tabela `CategorizationRule` (`categorization_rules`):**
   - `id = Column(Integer, primary_key=True, index=True)`
   - `pattern = Column(String(255), nullable=False, index=True)` — padrão normalizado (ex.: `"maquiagem"`, `"maria silva"`, `"uber"`).
   - `raw_example = Column(String(255), nullable=True)` — exemplo original legível para exibir na UI.
   - `match_type = Column(String(20), nullable=False, default="CONTAINS")` — `'CONTAINS'`, `'EXACT'`, `'STARTS_WITH'`, `'REGEX'`.
   - `transaction_type = Column(String(20), nullable=False, default="EXPENSE")` — `'EXPENSE'` ou `'INCOME'`.
   - `category_id = Column(Integer, ForeignKey("categories.id", ondelete="CASCADE"), nullable=False)`
   - `min_amount = Column(Float, nullable=True)` / `max_amount = Column(Float, nullable=True)` — opcional para diferenciar valores.
   - `priority = Column(Integer, default=100)` — menor/maior prioridade configurável.
   - `hits_count = Column(Integer, default=0)` — quantas vezes a regra foi aplicada (útil para ordenação e auditoria).
   - `is_active = Column(Boolean, default=True)`
   - `created_at = Column(DateTime, default=datetime.utcnow)`
   - Relationship `category = relationship("Category")`.

#### B. Novo Serviço `backend/app/services/categorizer.py`
Centraliza toda a inteligência de normalização, similaridade e aprendizado (usado tanto na importação de extratos quanto na criação/edição de transações):
- `clean_bank_description(raw_desc: str) -> str`: remove ruído bancário (prefixos PIX/TED/DOC/cartão, datas, horas, sequências numéricas longas, máscaras `*1234`, parcelas `01/12`, stopwords bancárias) preservando palavras-chave e nome do favorecido/estabelecimento.
- `compute_similarity(norm_a: str, norm_b: str, amount_a: float | None, amount_b: float | None) -> float`:
  - Combina Jaccard de tokens (`len(set_a & set_b) / len(set_a | set_b)`), `SequenceMatcher(None, norm_a, norm_b).ratio()`, bônus de substring/prefixo, e bônus de proximidade de valor (`<= 20%`).
- `CategorizationEngine(db: Session)` (instanciado uma vez por lote para evitar queries N+1!):
  - Carrega em memória `categories`, `categorization_rules` ativas e um índice consolidado do histórico de `Transaction` com `category_id IS NOT NULL` (agrupado por `(normalized_description, category_id, type)` com média de `amount` e contagem).
  - `predict(description: str, tx_type: str, amount: float | None = None) -> PredictionResult`:
    - Retorna `{ category_id, category_name, category_color, source, confidence, reason, matched_example }`.
  - `find_similar_in_list(target_desc: str, target_type: str, items: list, threshold: float = 0.72) -> list[int]`:
    - Usado no frontend/backend para agrupar itens semelhantes dentro de um mesmo extrato importado.
  - `find_similar_existing_transactions(db: Session, description: str, tx_type: str, exclude_tx_id: int | None = None, threshold: float = 0.75) -> list[Transaction]`:
    - Encontra lançamentos já salvos no banco que são parecidos com o lançamento recém-categorizado pelo usuário (priorizando os que estão sem categoria ou com outra categoria).
  - `learn_rule_from_transaction(db: Session, description: str, tx_type: str, category_id: int, match_type: str = "CONTAINS") -> CategorizationRule`:
    - Extrai `clean_bank_description(description)` e cria/atualiza regra se ainda não existir igual.

#### C. Novos Endpoints de Categorização (`backend/app/routers/categorization.py`)
Registrar em `main.py` com prefixo `/api/categorization`:
- `GET /api/categorization/rules` — lista todas as regras aprendidas/manuais com categoria associada e `hits_count`.
- `POST /api/categorization/rules` — cria regra manualmente (opcionalmente com flag `apply_to_existing: bool = False` para categorizar histórico imediatamente).
- `PUT /api/categorization/rules/{rule_id}` — edita padrão, categoria, prioridade ou ativa/desativa.
- `DELETE /api/categorization/rules/{rule_id}` — remove regra.
- `POST /api/categorization/suggest` — recebe `{ description, type, amount }` e retorna sugestão em tempo real (usado no `TransactionModal.jsx` enquanto o usuário digita!).
- `POST /api/categorization/similar-existing` — recebe `{ description, type, category_id, exclude_tx_id, only_uncategorized }` e retorna lista + contagem de transações existentes parecidas no banco.
- `POST /api/categorization/apply-bulk` — recebe `{ transaction_ids: List[int], category_id: int, save_rule: bool, rule_pattern: Optional[str] }` e atualiza todas em lote + opcionalmente salva a regra.
- `POST /api/categorization/reprocess-uncategorized` — roda o motor atual sobre todas as transações do banco com `category_id IS NULL` (preview ou execução) e retorna quantas foram categorizadas automaticamente!

#### D. Fluxo na Interface (Frontend)
1. **No `ImportStatementModal.jsx` (evoluído para experiência mais limpa e poderosa):**
   - Cada linha da tabela mostra a **origem e confiança da sugestão** com um micro-badge discreto:
     - Verde/Índigo: `Regra` (100%) ou `Histórico (92%)` (tooltip mostrando *"Baseado em: [exemplo anterior]"*).
     - Âmbar: `Sugestão (74%)` — destaque visual para revisão rápida.
     - Cinza: `Palavra-chave` ou `Sem categoria`.
   - **Agrupamento Inteligente durante revisão:** Quando o usuário altera manualmente a categoria de uma linha (ex.: `"PIX JOAO PADARIA"` → `Alimentação & Mercado`), o modal detecta localmente (via `cluster_key` ou similaridade retornada no `/import/parse`) outras linhas parecidas no mesmo arquivo e mostra uma barra contextual no topo da tabela:
     - *"Encontramos mais 4 lançamentos parecidos com 'PIX JOAO PADARIA'. [Aplicar a todos nesta importação] [Criar regra automática]"*.
   - Checkbox por linha ou global: *"Aprender regras com minhas correções ao importar"*.
   - Filtro rápido no topo da tabela de revisão: `Todos`, `Sem categoria (X)`, `Baixa confiança (Y)`, `Duplicados (Z)`.
2. **No `TransactionsView.jsx`:**
   - Adicionar filtro de categoria especial: `"Sem Categoria"` (`category_id=uncategorized` no backend) + banner de alerta gentil no topo quando houver transações sem categoria: *"Você tem 12 lançamentos sem categoria. [Categorizar automaticamente por similaridade]"*.
   - **Edição rápida de categoria inline** na tabela (clique na pílula de categoria abre dropdown rápido sem precisar abrir o modal completo).
   - Ao categorizar uma transação (inline ou via modal), chamar `/api/categorization/similar-existing`; se houver similares sem categoria (ou diferentes), exibir um **Banner/Toast interativo**:
     - *"Existem 5 lançamentos parecidos com este sem categoria. [Aplicar em todos] [Criar regra]"*.
   - **Seleção múltipla (Checkboxes)** na tabela de transações para ações em lote (Categorizar em lote / Excluir em lote).
3. **No `TransactionModal.jsx`:**
   - Enquanto o usuário digita `description` (com debounce de 300ms) e `category_id` ainda está vazio, chamar `/api/categorization/suggest` e mostrar um chip clicável abaixo do campo Categoria: *"Sugestão por histórico: Alimentação & Mercado (94%) — Clique para aplicar"*.
4. **Nova sub-aba "Regras Inteligentes" dentro de `CategoriesView.jsx` (ou aba dedicada):**
   - Permite visualizar, testar, editar, pausar ou excluir regras aprendidas, e rodar *"Reprocessar lançamentos sem categoria"*.

---

### 3.3 Módulo 2: Custos e Receitas Recorrentes (Interativo e Preditivo)

Este módulo atende diretamente ao pedido: *"uma forma clara e interativa de adicionar custos recorrentes, como por exemplo, preciso mandar 100 reais todo dia 15 para minha namorada comprar maquiagem"*.

#### A. Alterações no Banco de Dados (`models.py`)
**Nova tabela `RecurringItem` (`recurring_items`):**
- `id = Column(Integer, primary_key=True, index=True)`
- `title = Column(String(255), nullable=False)` — ex.: `"Mesada Maquiagem (Namorada)"`, `"Aluguel"`, `"Spotify"`, `"Salário"`.
- `description = Column(String(255), nullable=True)` — descrição padrão usada ao gerar a `Transaction` e para conciliação no extrato (ex.: `"PIX Namorada Maquiagem"`).
- `match_keywords = Column(String(255), nullable=True)` — palavras-chave extras separadas por vírgula para ajudar a conciliar no extrato bancário (ex.: `"maria, pix maria, maquiagem"`).
- `amount = Column(Float, nullable=False)` — valor esperado (ex.: `100.00`).
- `is_variable_amount = Column(Boolean, default=False)` — `True` para contas que variam todo mês (ex.: conta de luz ~R$ 200), `False` para valor fixo (ex.: R$ 100 todo dia 15).
- `type = Column(String(20), nullable=False, default="EXPENSE")` — `'EXPENSE'` ou `'INCOME'`.
- `sub_type = Column(String(30), nullable=False, default="REGULAR")` — `'REGULAR'`, `'SALARY'`, `'ADVANCE'`, `'EXTRA'`.
- `category_id = Column(Integer, ForeignKey("categories.id", ondelete="SET NULL"), nullable=True)`
- `payment_method = Column(String(50), nullable=True, default="PIX")`
- `kind = Column(String(30), nullable=False, default="FIXED_PERSONAL")` — classificação semântica para auditoria de gastos:
  - `'FIXED_BILL'` (Conta Fixa / Moradia / Essencial)
  - `'SUBSCRIPTION'` (Assinatura / Streaming / Serviço)
  - `'FIXED_PERSONAL'` (Compromisso Pessoal / Transferência / Mesada — caso do exemplo da namorada)
  - `'INSTALLMENT'` (Parcelamento com fim definido)
  - `'RECURRING_INCOME'` (Receita Recorrente: Salário, Adiantamento, etc.)
- `frequency = Column(String(20), nullable=False, default="MONTHLY")` — `'MONTHLY'`, `'BIWEEKLY'`, `'WEEKLY'`, `'YEARLY'`.
- `day_of_month = Column(Integer, nullable=True)` — `1` a `31` (para `MONTHLY` / `YEARLY`; se dia 31 em mês com 28/30 dias, ajusta automaticamente para o último dia do mês).
- `day_of_week = Column(Integer, nullable=True)` — `0` (segunda) a `6` (domingo), para `WEEKLY`/`BIWEEKLY`.
- `month_of_year = Column(Integer, nullable=True)` — `1` a `12`, para `YEARLY` (ex.: IPVA, Seguro).
- `start_date = Column(String(10), nullable=False)` — `YYYY-MM-DD`.
- `end_date = Column(String(10), nullable=True)` — `YYYY-MM-DD` (opcional).
- `total_installments = Column(Integer, nullable=True)` — se for um compromisso temporário (ex.: 12 meses), calcula progresso `3/12`.
- `auto_create_transaction = Column(Boolean, default=False)` — se `True`, ao atingir a data de vencimento no mês atual, gera automaticamente a `Transaction` (com aviso); se `False` (padrão recomendado para controle humano), fica como **Pendente** para confirmação em 1 clique ou conciliação automática via extrato!
- `is_active = Column(Boolean, default=True)` — permite **Pausar** sem perder o histórico.
- `notes = Column(Text, nullable=True)`
- `created_at = Column(DateTime, default=datetime.utcnow)`
- `updated_at = Column(DateTime, default=datetime.utcnow, onupdate=datetime.utcnow)`

**Nova tabela `RecurringSkip` (`recurring_skips`)** (para pular um mês específico sem desativar a regra):
- `id = Column(Integer, primary_key=True, index=True)`
- `recurring_id = Column(Integer, ForeignKey("recurring_items.id", ondelete="CASCADE"), nullable=False, index=True)`
- `period = Column(String(7), nullable=False, index=True)` — `YYYY-MM` (ou `YYYY-MM-DD` da ocorrência)
- `reason = Column(String(255), nullable=True)`
- `created_at = Column(DateTime, default=datetime.utcnow)`

#### B. Lógica de Negócio & Conciliação (`backend/app/services/recurrences.py`)
1. **Cálculo de Ocorrências no Mês (`get_month_occurrences(db, target_month: str)`):**
   - Para cada `RecurringItem` ativo cujo `start_date <= fim_do_mês` e (`end_date is None` ou `end_date >= início_do_mês`):
     - Calcula a(s) data(s) exata(s) esperada(s) naquele mês (tratando dia 29/30/31 em fevereiro/meses de 30 dias com `min(day_of_month, last_day_of_month)`).
     - Verifica se existe `Transaction` vinculada (`Transaction.recurring_id == item.id` e `Transaction.recurring_period == period`).
     - Verifica se existe `RecurringSkip` para aquele período.
     - Define o **status da ocorrência**:
       - `'PAID'`: já confirmada ou conciliada com uma `Transaction` (exibe data e valor real pago).
       - `'SKIPPED'`: pulada neste mês.
       - `'OVERDUE'`: data prevista `< hoje` e ainda não paga/pulada.
       - `'DUE_SOON'`: data prevista entre `hoje` e `hoje + 5 dias`.
       - `'UPCOMING'`: data prevista futura dentro do mês.
2. **Conciliação Automática na Importação de Extratos (`statement_parser.py`):**
   - Durante `/import/parse`, após categorizar, verifica se a transação do extrato casa com alguma ocorrência `UPCOMING`/`DUE_SOON`/`OVERDUE` do mês da transação:
     - Critérios: mesmo `type`, data dentro de `±5 dias` do vencimento esperado, valor exato (ou `±20%` se `is_variable_amount=True`), e similaridade textual entre `item.description`/`title`/`match_keywords` e a descrição do extrato `>= 0.60`.
   - Quando houver match, pré-preenche `suggested_recurring_id`, `suggested_recurring_title` e a categoria da recorrência! Ao confirmar importação (`/import/confirm`), salva `Transaction.recurring_id` e `Transaction.recurring_period`, marcando a recorrência como **Paga/Conciliada** automaticamente (sem duplicar!).
3. **Equivalência Mensal e Anual:**
   - `MONTHLY`: mensal = `amount`, anual = `amount * 12`
   - `WEEKLY`: mensal = `amount * 4.33`, anual = `amount * 52`
   - `BIWEEKLY`: mensal = `amount * 2.16`, anual = `amount * 26`
   - `YEARLY`: mensal = `amount / 12`, anual = `amount`

#### C. Novos Endpoints de Recorrências (`backend/app/routers/recurrences.py`)
Registrar em `main.py` com prefixo `/api/recurrences`:
- `GET /api/recurrences/` — lista todas as regras recorrentes (ativas e pausadas), com equivalente mensal/anual.
- `GET /api/recurrences/month-overview?month=YYYY-MM` — retorna KPIs do mês (`total_fixed_expenses`, `total_fixed_income`, `paid_expenses`, `pending_expenses`, `overdue_count`, `income_commitment_pct`, `annualized_total`) + lista cronológica das ocorrências do mês com seus status.
- `POST /api/recurrences/` — cria nova recorrência.
- `PUT /api/recurrences/{id}` — atualiza recorrência (inclui pausar/reativar via `is_active`).
- `DELETE /api/recurrences/{id}` — exclui regra (mantendo transações históricas já geradas, com `recurring_id = NULL`).
- `POST /api/recurrences/{id}/confirm` — confirma pagamento/recebimento de uma ocorrência (`{ month, date, actual_amount, payment_method, notes }`), criando a `Transaction` vinculada.
- `POST /api/recurrences/{id}/skip` — marca ocorrência de um período como pulada (`{ period, reason }`).
- `DELETE /api/recurrences/{id}/skip/{period}` — desfaz o "pular" de um período.
- `POST /api/recurrences/detect-candidates` — analisa o histórico de `Transaction` dos últimos 3–6 meses (agrupando por `normalized_description` + valor similar + periodicidade ~28–32 dias) e sugere ao usuário: *"Notamos 3 gastos que parecem recorrentes (ex.: Netflix R$ 55,90 todo dia 12). Deseja cadastrar?"*.

#### D. Experiência Interativa na Interface (`RecurrencesView.jsx` + `RecurringModal.jsx`)
1. **Modal/Wizard Interativo de Criação (`RecurringModal.jsx`):**
   - **Templates Rápidos no topo (1 clique para preencher):**
     - `Transferência / Mesada` (ex.: namorada, família)
     - `Conta Fixa` (Aluguel, Luz, Internet)
     - `Assinatura` (Streaming, Academia, App)
     - `Parcelamento` (X vezes)
     - `Salário / Entrada Fixa`
   - **Seletor visual de Dia do Mês:** Em vez de apenas um `<input type="number">`, oferecer mini-grid/pills rápidos (`Dia 1`, `Dia 5`, `Dia 10`, `Dia 15`, `Dia 20`, `Último dia`) + seletor completo `1..31` (e seletor de dia da semana se Semanal/Quinzenal).
   - **Card de Resumo Vivo em Linguagem Natural ("Live Preview")** dentro do modal:
     - Ex.: *"📅 Todo **dia 15** de cada mês, você terá uma saída prevista de **R$ 100,00** em **Compras Pessoais** via **PIX** (equivalente a **R$ 1.200,00/ano**). Próxima ocorrência: **15/12/2026**."*
   - **Modo de Lançamento claro (Toggle visual):**
     - *Acompanhar e confirmar com 1 clique / conciliar no extrato* (padrão seguro — evita saldo falso).
     - *Lançar automaticamente na data* (para débito automático/transferência garantida).
2. **Hub de Recorrências (`RecurrencesView.jsx`):**
   - **Header com Toggle `Visão Mensal` ↔ `Visão Anual`:** Alterna todos os cards para mostrar `R$ 100,00/mês` ou `R$ 1.200,00/ano` instantaneamente.
   - **4 Cards KPI no topo:**
     1. *Compromissos Mensais (Despesas)* + % da renda comprometida.
     2. *Já Pago vs Pendente no Mês* (barra de progresso visual).
     3. *Receitas Recorrentes Esperadas*.
     4. *Impacto Anual Total* (auditória de assinaturas e recorrências pessoais).
   - **Descoberta Inteligente (Banner):** Se `/detect-candidates` encontrar padrões no extrato histórico, exibir card *"Detectamos X possíveis gastos recorrentes no seu histórico — Revisar e adicionar"*.
   - **Duas sub-visões alternáveis:**
     - **Linha do Tempo do Mês (Agenda):** Lista ordenada pelo dia do vencimento (`Dia 05`, `Dia 10`, `Dia 15`...), com status (`Pago`, `Vence em 2 dias`, `Pendente`, `Atrasado`, `Pulado`) e botões de ação rápida: **[Confirmar Pagamento]**, **[Pular Mês]**, **[Editar]**.
     - **Mini Calendário Mensal Visual:** Grid dos dias do mês com badges/pontos coloridos nos dias que possuem compromissos, clicável para ver os detalhes daquele dia.
   - **Abas/Filtros por Natureza:** `Todos`, `Contas Fixas`, `Assinaturas`, `Compromissos Pessoais`, `Receitas Fixas`, `Pausados`.

---

### 3.4 Módulo 3: Métricas Pessoais Avançadas & Evolução do Dashboard

1. **Evolução do Schema `DashboardOverview` (`schemas.py` & `crud.py`):**
   - Adicionar ao retorno de `GET /api/dashboard/overview`:
     - `previous_month_expense: float`, `previous_month_income: float`, `expense_delta_pct: Optional[float]`, `income_delta_pct: Optional[float]`.
     - `pending_recurring_expenses: float` — recorrências de despesa ainda não pagas/puladas neste mês.
     - `pending_recurring_income: float` — recorrências de receita ainda não recebidas neste mês.
     - `committed_recurring_total: float` — total mensal de despesas recorrentes (pagas + pendentes).
     - `safe_to_spend: float` — `month_income + pending_recurring_income - month_expense - pending_recurring_expenses` (ou baseado no saldo líquido mensal disponível descontando compromissos pendentes do mês, claramente explicado em tooltip!).
     - `projected_month_net: float` — projeção de fechamento do mês.
     - `fixed_commitment_rate: float` — `%` da renda comprometida com recorrentes.
     - `uncategorized_count: int` — total de transações no mês (ou geral) sem categoria.
     - `upcoming_recurrences: List[RecurringOccurrenceOut]` — próximas 5 ocorrências pendentes/atrasadas do mês.
     - `rule_50_30_20: { essential_pct, lifestyle_pct, savings_pct }` — percentuais reais em relação à renda do mês.

2. **Integração com Módulos Existentes:**
   - **`InflationModule.jsx` & `EmergencyFundCalculator.jsx`:**
     - Permitir alternar ou combinar a base histórica com o **Baseline de Custos Recorrentes Cadastrados** (útil quando o usuário acabou de começar a usar o app ou acabou de assumir um novo custo fixo recorrente que ainda não aparece na média dos últimos 3 meses!).
   - **`BudgetingView.jsx`:**
     - Nos cards de teto por categoria, exibir quanto do consumo já vem de **compromissos recorrentes previstos** vs gastos variáveis do dia a dia (ex.: *"R$ 100 recorrente já comprometido neste teto"*).

---

### 3.5 Módulo 4: Redesign Estético & Melhorias Transversais de UX

1. **Nova Arquitetura de Navegação (Sidebar + Top Context Bar):**
   - Substituir a barra horizontal apertada de `Navbar.jsx` por um layout moderno de aplicação financeira:
     - **Desktop:** Sidebar esquerda elegante e colapsável (`240px` aberta / `72px` recolhida) com:
       - Logo FinFlow + resumo rápido ou indicador local.
       - Seções agrupadas:
         - *Visão Geral:* `Dashboard`
         - *Movimentações:* `Transações` (com badge de `Sem categoria` se > 0), `Recorrências` (com badge de vencimentos próximos), `Importar Extrato`
         - *Planejamento:* `Metas & Teto`, `Categorias & Regras`
         - *Futuro & Proteção:* `Estimativa Inflação`, `Reserva de Emergência`
       - Toggle de Dark/Light Mode no rodapé da sidebar.
     - **Header Superior Enxuto (Sticky):** Seletor de Mês central/esquerdo + Botão primário `+ Nova Transação` + Botão secundário `Importar Extrato` + Atalho `+ Recorrência`.
     - **Mobile:** Drawer/Bottom bar com os 4 destinos principais (`Dashboard`, `Transações`, `Recorrências`, `Mais`).

2. **Redesign Visual dos Componentes (`SummaryCards.jsx`, `ChartsSection.jsx`, etc.):**
   - **Verdict Row + KPI Grid (`SummaryCards.jsx`):**
     - Destacar **Safe-to-Spend (Livre no Mês)** e **Saldo Total** com tipografia ampla `tabular-nums`, badge de delta vs mês anterior (`+4.2%` / `-3.1%`), e explicação clara por tooltip/subtítulo.
     - Barra de saúde **50 / 30 / 20** (Essenciais / Estilo de Vida / Poupança) integrada de forma limpa abaixo ou ao lado dos cards.
   - **Widget "Próximos Compromissos" no Dashboard:**
     - Lista compacta das próximas recorrências (ex.: *"Dia 15 • Namorada Maquiagem • R$ 100,00"*), com botão **[Confirmar]** direto no Dashboard e link *"Ver agenda completa →"*.
   - **Gráficos Refinados (`ChartsSection.jsx`):**
     - Donut de Despesas por Categoria com **KPI central** (Total gasto no mês) dentro do anel e tooltips elegantes.
     - Gráfico de Evolução Mensal com bordas arredondadas, cores semânticas suaves e linha/marcador de saldo líquido (`net`).
   - **Ícones Reais de Categoria (`frontend/src/utils/categoryIcons.js`):**
     - Criar um mapa centralizado `ICON_MAP` usando `lucide-react` (`Home`, `ShoppingCart`, `Car`, `HeartPulse`, `GraduationCap`, `Utensils`, `Tv`, `ShoppingBag`, `Briefcase`, `Coins`, `Zap`, `TrendingUp`, `Gift`, `Sparkles`, `CreditCard`, `Repeat`, `Tag`, etc.) e um componente reutilizável `<CategoryIcon name={cat.icon} />`.
     - Adicionar seletor visual de ícones no modal de `CategoriesView.jsx`.
   - **Sistema Global de Feedback (`ToastContext.jsx` & `ConfirmDialog.jsx`):**
     - Eliminar **100%** dos `window.alert()` e `window.confirm()` do projeto.
     - Toasts não-bloqueantes com suporte a botão de ação (ex.: *"Categoria atualizada • Aplicar a 4 parecidos?"*).
   - **Botão de Privacidade (Ocultar Valores):**
     - Ícone de "Olho" (`Eye` / `EyeOff`) no header que aplica blur/máscara (`R$ •••••`) em todos os valores monetários (recurso muito valorizado em apps de finanças pessoais ao abrir perto de outras pessoas!).

---

## 4. Plano de Migração e Estrutura de Arquivos

### 4.1 Arquivos a Criar
- **Backend:**
  - `backend/app/services/categorizer.py` — normalização BR, similaridade híbrida, motor `CategorizationEngine`, clustering e aprendizado de regras.
  - `backend/app/services/recurrences.py` — geração de ocorrências mensais, cálculo de equivalência mensal/anual, conciliação com extrato e detecção de candidatos recorrentes no histórico.
  - `backend/app/routers/categorization.py` — endpoints de regras, sugestão, busca de similares e aplicação em lote.
  - `backend/app/routers/recurrences.py` — endpoints CRUD de recorrências, confirmação, skip e agenda mensal.
  - `backend/tests/` — suíte de testes unitários e de integração (`pytest` + `TestClient` com SQLite em memória) cobrindo similaridade, regras, conciliação de recorrências, migração e cascata de categoria.
- **Frontend:**
  - `frontend/src/components/SidebarLayout.jsx` (ou refatoração de `Navbar.jsx` + `Sidebar.jsx`) — shell responsivo com Sidebar colapsável + Header enxuto + Privacy Toggle.
  - `frontend/src/components/ToastProvider.jsx` & `frontend/src/components/ConfirmModal.jsx` — sistema de notificações e confirmações.
  - `frontend/src/components/RecurrencesView.jsx` — Hub de Recorrências (KPIs, toggle mensal/anual, timeline, mini-calendário, detecção automática).
  - `frontend/src/components/RecurringModal.jsx` — Wizard interativo de criação/edição com templates e preview em linguagem natural.
  - `frontend/src/components/RulesManagerModal.jsx` (ou `RulesTab.jsx` em `CategoriesView.jsx`) — gestão de regras de categorização aprendidas.
  - `frontend/src/utils/categoryIcons.js` — registro dinâmico de ícones Lucide + helper `<CategoryIcon />`.

### 4.2 Arquivos Existentes a Modificar
- **Backend:**
  - `backend/app/models.py`: corrigir `cascade` em `Category.transactions`; adicionar colunas em `Transaction`; criar `CategorizationRule`, `RecurringItem`, `RecurringSkip`.
  - `backend/app/database.py` & `backend/app/main.py`: adicionar `ensure_schema_migrations(engine)` no startup e registrar os novos routers `categorization` e `recurrences`.
  - `backend/app/schemas.py`: novos schemas de categorização, recorrências e novos campos em `DashboardOverview` e `TransactionOut`.
  - `backend/app/services/statement_parser.py`: integrar `CategorizationEngine` + matching com `RecurringItem` + correção de falso positivo na detecção de duplicatas (usar `external_id`/FITID + similaridade normalizada).
  - `backend/app/routers/import_statements.py`: no `/confirm`, salvar `normalized_description`, `categorization_source`, `recurring_id`, `recurring_period`, e opcionalmente aprender regras com as edições do usuário.
  - `backend/app/routers/transactions.py` & `backend/app/crud.py`: preencher `normalized_description` automaticamente ao criar/editar transação; adicionar filtro `uncategorized=true` no `GET /transactions/`; atualizar `get_dashboard_overview` com métricas Safe-to-Spend, projeção de fechamento, 50/30/20, deltas e próximas recorrências.
  - `backend/app/routers/budgets.py`: incluir `committed_recurring` por categoria no resumo de orçamento.
  - `backend/app/routers/projections.py` & `crud.py`: suporte opcional a incluir base de recorrências ativas na simulação/reserva.
- **Frontend:**
  - `frontend/tailwind.config.js` & `frontend/src/index.css`: tokens refinados, classe utilitária `.tabular-nums`, animação de entrada/skeleton e scrollbar polida.
  - `frontend/src/api.js`: métodos para `/categorization/*` e `/recurrences/*`, filtro `uncategorized`.
  - `frontend/src/App.jsx`: novo shell com Sidebar, `ToastProvider`, `PrivacyMode`, estado e handlers de recorrências.
  - `frontend/src/components/SummaryCards.jsx`: Safe-to-Spend, deltas vs mês anterior, barra 50/30/20, suporte a Privacy Mode (`••••`).
  - `frontend/src/components/ChartsSection.jsx`: widget de Próximas Recorrências com confirmação em 1 clique + Donut com total central + tooltips refinados.
  - `frontend/src/components/ImportStatementModal.jsx`: badges de confiança/origem, agrupamento de similares em lote, match visual com recorrências esperadas, filtros de revisão.
  - `frontend/src/components/TransactionsView.jsx`: filtro "Sem categoria", banner de auto-categorização, seleção múltipla, troca rápida inline de categoria com oferta de aplicar a parecidos, remoção de `window.confirm`.
  - `frontend/src/components/TransactionModal.jsx`: sugestão de categoria em tempo real enquanto digita + opção rápida *"Tornar este gasto recorrente"* que abre/preenche o `RecurringModal`!
  - `frontend/src/components/CategoriesView.jsx`: seletor de ícones + aba/seção de Regras Inteligentes.
  - `frontend/src/components/BudgetingView.jsx`: indicador de recorrente comprometido + substituição de `alert/confirm`.

---

## 5. Roadmap de Implementação em Fases (Ordem Recomendada)

Para evitar quebrar o sistema durante a implementação, o próximo modelo deve executar exatamente nesta sequência, validando cada fase antes de avançar:

### Fase 1 — Fundação de Dados, Migrações e Correções Críticas (Backend)
1. Corrigir `Category.transactions` (`passive_deletes=True`) em `backend/app/models.py`.
2. Adicionar novos campos em `Transaction` e criar os modelos `CategorizationRule`, `RecurringItem`, `RecurringSkip`.
3. Implementar `ensure_schema_migrations(engine)` em `database.py` e chamar no `lifespan` de `main.py`.
4. Garantir que `crud.create_transaction` e `crud.update_transaction` sempre preencham `normalized_description`.
5. **Verificação:** Subir a API localmente ou rodar script de teste verificando que o `financeiro.db` existente migra sem perda de dados e que excluir uma categoria mantém as transações com `category_id = None`.

### Fase 2 — Motor de Similaridade e Categorização Inteligente (Backend + Testes)
1. Criar `backend/app/services/categorizer.py` com normalização BR, similaridade híbrida, `CategorizationEngine`, agrupamento de similares e aprendizado de regras.
2. Refatorar `backend/app/services/statement_parser.py` para usar `CategorizationEngine` e corrigir detecção de duplicatas (`FITID` + similaridade normalizada).
3. Criar `backend/app/routers/categorization.py` e atualizar `import_statements.py` e `transactions.py` (`uncategorized` filter).
4. Escrever testes em `backend/tests/test_categorizer.py` validando:
   - Matching por regra do usuário (ex.: `"PIX MAQUIAGEM"`).
   - Matching por similaridade histórica com ruído de data/NSU bancário (ex.: `"COMPRA CARTAO *1234 DROGASIL 05/10"` aprende com `"DROGASIL FILIAL 42"`).
   - Não gerar falso positivo de duplicidade para descrições diferentes com mesmo prefixo `"PIX ENVIADO"`.

### Fase 3 — Módulo de Custos e Receitas Recorrentes + Métricas do Dashboard (Backend + Testes)
1. Criar `backend/app/services/recurrences.py` e `backend/app/routers/recurrences.py`.
2. Integrar conciliação automática de recorrências dentro de `statement_parser.py` e `import_statements.py`.
3. Atualizar `schemas.py` (`DashboardOverview`) e `crud.py` (`get_dashboard_overview`) com `safe_to_spend`, `projected_month_net`, `fixed_commitment_rate`, `rule_50_30_20`, deltas e `upcoming_recurrences`.
4. Atualizar `budgets.py` para expor comprometimento recorrente por categoria.
5. Escrever testes em `backend/tests/test_recurrences.py` validando:
   - Criação do cenário *"R$ 100 todo dia 15"*, geração de ocorrência no mês, ajuste de dia 31 em fevereiro, confirmação gerando `Transaction`, skip de mês, cálculo anualizado (`R$ 1.200/ano`) e conciliação na importação sem duplicar.

### Fase 4 — Design System, Layout Shell e Componentes Globais (Frontend)
1. Atualizar `tailwind.config.js` e `index.css` (`tabular-nums`, tokens Editorial Calm).
2. Criar `ToastProvider.jsx`, `ConfirmModal.jsx` e `utils/categoryIcons.js`.
3. Criar `SidebarLayout.jsx` (navegação desktop/mobile + header com seletor de mês, atalhos e toggle de privacidade) e integrar em `App.jsx` eliminando `alert()`/`window.confirm()`.
4. Atualizar `api.js` com todos os novos endpoints.

### Fase 5 — Novas Telas e Fluxos Interativos (Frontend)
1. Implementar `RecurringModal.jsx` (templates + grid de dias + live preview em linguagem natural) e `RecurrencesView.jsx` (KPIs, toggle mensal/anual, agenda, mini-calendário, detecção de candidatos).
2. Atualizar `SummaryCards.jsx` e `ChartsSection.jsx` (Safe-to-Spend, 50/30/20, widget de Próximas Recorrências com confirmação em 1 clique, Donut refinado).
3. Atualizar `ImportStatementModal.jsx` (badges de similaridade/origem, agrupamento *"Aplicar a X parecidos"*, match de recorrência, filtro sem categoria).
4. Atualizar `TransactionsView.jsx` e `TransactionModal.jsx` (sugestão em tempo real, edição inline com prompt para similares, seleção em lote, atalho *"Tornar recorrente"*).
5. Atualizar `CategoriesView.jsx` (seletor de ícones + gestão de Regras Inteligentes) e `BudgetingView.jsx`.
6. **Verificação Final:**
   - Rodar `pytest` no backend (100% passando).
   - Rodar `npm run build` no frontend (sem erros de build/imports).
   - Testar ponta a ponta os fluxos críticos no navegador: criar recorrência dia 15, confirmar ou conciliar via CSV/OFX, importar extrato com descrições parecidas e validar categorização automática e aprendizado.

---

## 6. Critérios de Aceite (Checklist de Conclusão)
- [x] Ao importar um extrato com lançamentos semelhantes a históricos já categorizados ou parecidos entre si, o sistema sugere automaticamente a categoria com indicador de confiança/origem e permite aplicar correções a todos os parecidos em 1 clique.
- [x] Ao corrigir ou categorizar uma transação no sistema, é possível aplicar retroativamente a lançamentos similares existentes e salvar regra automática para futuras importações.
- [x] É possível cadastrar um custo recorrente (ex.: *"R$ 100 todo dia 15 — Namorada / Maquiagem"*) de forma visual e interativa com preview claro, acompanhar na agenda/calendário, confirmar pagamento, pular mês, pausar e ver o impacto anualizado.
- [x] Ao importar um extrato contendo o pagamento de uma recorrência prevista, o sistema reconhece e concilia sem duplicar o custo no orçamento.
- [x] O Dashboard prioriza gestão pessoal exibindo **Safe-to-Spend**, **Projeção de Fechamento**, **Distribuição 50/30/20**, **Próximos Vencimentos** e **Deltas vs mês anterior**.
- [x] Interface visual modernizada ("Editorial Calm"), com Sidebar responsiva, `tabular-nums`, ícones dinâmicos por categoria, modo privacidade, e zero `alert()`/`window.confirm()` nativos.
- [x] Banco SQLite existente (`backend/financeiro.db`) é preservado e migrado automaticamente na inicialização sem erros.

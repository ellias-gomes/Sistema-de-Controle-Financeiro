use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::{Regex, RegexBuilder};
use rusqlite::{params, Connection};
use unicode_normalization::UnicodeNormalization;

use crate::db::{
    get_rule_by_id, load_all_categories, load_category_map, map_rule, map_transaction, RULE_COLS,
    TX_COLS,
};
use crate::error::AppResult;
use crate::models::{
    CategorizationPrediction, CategorizationRule, Category, ParsedStatementTransaction, Transaction,
};
use crate::utils::{round2, round4, truncate_chars, utc_now_db};

/// Removes accents (NFKD -> ASCII), lowercases, collapses whitespace runs, and trims.
/// Matches Python's `unicodedata.normalize("NFKD", text).encode("ASCII", "ignore").decode("ASCII")`.
pub fn normalize_text(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(text.len());
    let mut prev_space = true;
    for ch in text.nfkd() {
        if !ch.is_ascii() {
            continue;
        }
        if ch.is_ascii_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch.to_ascii_lowercase());
            prev_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

static DATE_ISO_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b\d{4}[/-]\d{1,2}[/-]\d{1,2}\b").unwrap());
static DATE_BR_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b\d{1,2}[/-]\d{1,2}(?:[/-]\d{2,4})?\b").unwrap());
static TIME_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b\d{1,2}:\d{2}(?::\d{2})?\b").unwrap());
static CPF_CNPJ_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b\d{2,3}\.?\d{3}\.?\d{3}[/-]?\d{2,4}-?\d{2}\b").unwrap());
static MASKED_STAR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\*+\w*").unwrap());
static MASKED_X_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[x]{3,}\w*\b").unwrap());
static HASH_NUM_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#\s*\d+").unwrap());
static LONG_NUM_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\d{4,}\b").unwrap());
static NON_ALNUM_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^a-z0-9\s]").unwrap());

static BANK_NOISE_REGEXES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    const PATTERNS: &[&str] = &[
        r"\bpix\s+enviado\b",
        r"\bpix\s+recebido\b",
        r"\btransferencia\s+pix\b",
        r"\btransf\.?\s+pix\b",
        r"\bpagamento\s+pix\b",
        r"\bpagto\s+pix\b",
        r"\benvio\s+de\s+pix\b",
        r"\brecebimento\s+de\s+pix\b",
        r"\btransferencia\s+enviada\b",
        r"\btransferencia\s+recebida\b",
        r"\btransf\.?\s+enviada\b",
        r"\btransf\.?\s+recebida\b",
        r"\bcompra\s+no\s+debito\b",
        r"\bcompra\s+cartao\b",
        r"\bcompra\s+no\s+cartao\b",
        r"\bcompra\s+com\s+cartao\b",
        r"\bcompra\s+debito\b",
        r"\bcompra\s+credito\b",
        r"\bpagto\s+cobranca\b",
        r"\bpagamento\s+de\s+boleto\b",
        r"\bpagamento\s+efetuado\b",
        r"\bdebito\s+automatico\b",
        r"\bted\s+enviada\b",
        r"\bted\s+recebida\b",
        r"\bdoc\s+emitido\b",
        r"\bsisdeb\b",
        r"\bremessa\b",
        r"\bfilial\s*\d*\b",
        r"\bloja\s*\d+\b",
        r"\blj\s*\d+\b",
        r"\bunidade\s*\d*\b",
        r"\bparc(?:ela)?\s*\d{1,2}\s*[/de]\s*\d{1,2}\b",
        r"\bnsu\s*\d+\b",
        r"\baut\s*\d+\b",
        r"\bcod\s*\d+\b",
    ];
    PATTERNS.iter().map(|p| Regex::new(p).unwrap()).collect()
});

static BANK_STOPWORDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    [
        "de",
        "da",
        "do",
        "das",
        "dos",
        "em",
        "no",
        "na",
        "nos",
        "nas",
        "para",
        "por",
        "com",
        "ltda",
        "eireli",
        "me",
        "epp",
        "sa",
        "s/a",
        "cia",
        "brasil",
        "br",
        "pagamentos",
        "instituicao",
        "ip",
        "banco",
        "s.a",
        "servicos",
        "comercio",
    ]
    .into_iter()
    .collect()
});

/// Cleans raw Brazilian bank statement descriptions while preserving core merchant/recipient tokens.
pub fn clean_bank_description(raw_desc: &str) -> String {
    let norm = normalize_text(raw_desc);
    if norm.is_empty() {
        return String::new();
    }

    let mut cleaned = DATE_ISO_RE.replace_all(&norm, " ").into_owned();
    cleaned = DATE_BR_RE.replace_all(&cleaned, " ").into_owned();
    cleaned = TIME_RE.replace_all(&cleaned, " ").into_owned();

    cleaned = CPF_CNPJ_RE.replace_all(&cleaned, " ").into_owned();
    cleaned = MASKED_STAR_RE.replace_all(&cleaned, " ").into_owned();
    cleaned = MASKED_X_RE.replace_all(&cleaned, " ").into_owned();

    for re in BANK_NOISE_REGEXES.iter() {
        if re.is_match(&cleaned) {
            cleaned = re.replace_all(&cleaned, " ").into_owned();
        }
    }

    cleaned = HASH_NUM_RE.replace_all(&cleaned, " ").into_owned();
    cleaned = LONG_NUM_RE.replace_all(&cleaned, " ").into_owned();
    cleaned = NON_ALNUM_RE.replace_all(&cleaned, " ").into_owned();

    let meaningful: Vec<&str> = cleaned
        .split_whitespace()
        .filter(|t| {
            !BANK_STOPWORDS.contains(*t)
                && (!t.bytes().all(|b| b.is_ascii_digit()) || *t == "99" || *t == "24")
                && t.len() > 1
        })
        .collect();

    if !meaningful.is_empty() {
        return meaningful.join(" ");
    }

    let fallback_clean = NON_ALNUM_RE.replace_all(&norm, " ");
    let fallback: Vec<&str> = fallback_clean
        .split_whitespace()
        .filter(|t| t.len() > 1 && !t.bytes().all(|b| b.is_ascii_digit()))
        .collect();

    if !fallback.is_empty() {
        fallback.join(" ")
    } else {
        norm
    }
}

/// Exact Ratcliff/Obershelp Gestalt pattern matching ratio matching Python's
/// `difflib.SequenceMatcher(None, a, b).ratio()`.
pub fn sequence_matcher_ratio(a: &str, b: &str) -> f64 {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let total = ab.len() + bb.len();
    if total == 0 {
        return 1.0;
    }
    if ab.is_empty() || bb.is_empty() {
        return 0.0;
    }

    let mut queue: Vec<(usize, usize, usize, usize)> = Vec::with_capacity(16);
    queue.push((0, ab.len(), 0, bb.len()));

    let mut matched = 0usize;
    let mut prev: Vec<usize> = vec![0; bb.len()];
    let mut curr: Vec<usize> = vec![0; bb.len()];

    while let Some((alo, ahi, blo, bhi)) = queue.pop() {
        let mut best_i = alo;
        let mut best_j = blo;
        let mut best_size = 0usize;

        let blen = bhi - blo;
        prev[..blen].fill(0);

        for i in alo..ahi {
            curr[..blen].fill(0);
            let ai = ab[i];
            for j in blo..bhi {
                if ai == bb[j] {
                    let rel_j = j - blo;
                    let k = if rel_j > 0 { prev[rel_j - 1] + 1 } else { 1 };
                    curr[rel_j] = k;
                    if k > best_size {
                        best_i = i + 1 - k;
                        best_j = j + 1 - k;
                        best_size = k;
                    }
                }
            }
            std::mem::swap(&mut prev, &mut curr);
        }

        if best_size > 0 {
            matched += best_size;
            if alo < best_i && blo < best_j {
                queue.push((alo, best_i, blo, best_j));
            }
            if best_i + best_size < ahi && best_j + best_size < bhi {
                queue.push((best_i + best_size, ahi, best_j + best_size, bhi));
            }
        }
    }

    (2.0 * matched as f64) / (total as f64)
}

/// Hybrid similarity score in `[0.0, 1.0]` combining token Jaccard/containment,
/// Gestalt sequence ratio, prefix bonus, and amount proximity.
pub fn compute_similarity(
    norm_a: &str,
    norm_b: &str,
    amount_a: Option<f64>,
    amount_b: Option<f64>,
) -> f64 {
    if norm_a.is_empty() || norm_b.is_empty() {
        return 0.0;
    }

    if norm_a == norm_b {
        if let (Some(aa), Some(ab)) = (amount_a, amount_b)
            && aa > 0.0
            && ab > 0.0
            && (aa - ab).abs() / aa.max(ab) <= 0.20
        {
            return 1.0;
        }
        return 0.96;
    }

    let tokens_a: Vec<&str> = norm_a.split_whitespace().filter(|t| t.len() >= 2).collect();
    let tokens_b: Vec<&str> = norm_b.split_whitespace().filter(|t| t.len() >= 2).collect();
    let set_a: HashSet<&str> = tokens_a.iter().copied().collect();
    let set_b: HashSet<&str> = tokens_b.iter().copied().collect();

    let mut jaccard = 0.0;
    let mut containment = 0.0;
    if !set_a.is_empty() && !set_b.is_empty() {
        let inter = set_a.intersection(&set_b).count();
        let union = set_a.union(&set_b).count();
        jaccard = if union > 0 {
            inter as f64 / union as f64
        } else {
            0.0
        };
        let min_len = set_a.len().min(set_b.len());
        containment = if min_len > 0 {
            inter as f64 / min_len as f64
        } else {
            0.0
        };
    }

    let seq_ratio = sequence_matcher_ratio(norm_a, norm_b);

    let mut prefix_bonus = 0.0;
    let bytes_a = norm_a.as_bytes();
    let bytes_b = norm_b.as_bytes();
    if bytes_a.len() >= 4 && bytes_b.len() >= 4 && bytes_a[..4] == bytes_b[..4] {
        prefix_bonus = 0.07;
    }
    if let (Some(ta0), Some(tb0)) = (tokens_a.first(), tokens_b.first())
        && ta0 == tb0
        && ta0.len() >= 3
        && prefix_bonus < 0.10
    {
        prefix_bonus = 0.10;
    }

    let token_metric = jaccard.max(containment * 0.90);
    let mut score = (0.50 * token_metric) + (0.50 * seq_ratio) + prefix_bonus;

    let shorter_len = norm_a.len().min(norm_b.len());
    if (containment - 1.0).abs() < f64::EPSILON && shorter_len >= 4 {
        score = score.max(0.88);
    }

    if score >= 0.48
        && let (Some(aa), Some(ab)) = (amount_a, amount_b)
        && aa > 0.0
        && ab > 0.0
    {
        let diff_ratio = (aa - ab).abs() / aa.max(ab);
        if diff_ratio <= 0.02 {
            score += 0.08;
        } else if diff_ratio <= 0.20 {
            score += 0.04;
        }
    }

    round4(score.clamp(0.0, 1.0))
}

#[inline]
fn is_kw_boundary(b: u8) -> bool {
    b.is_ascii_whitespace()
        || matches!(b, b'*' | b'-' | b'_' | b'/' | b'.' | b',' | b';' | b':')
}

/// Zero-allocation exact equivalent to `re.search(rf"(^|[\s\*\-_/.,;:]){re.escape(kw)}([\s\*\-_/.,;:]|$)", target)`.
#[inline]
pub fn contains_bounded_keyword(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() || needle.len() > haystack.len() {
        return false;
    }
    let h = haystack.as_bytes();
    let nlen = needle.len();
    let mut offset = 0usize;
    while let Some(pos) = haystack[offset..].find(needle) {
        let start = offset + pos;
        let end = start + nlen;
        let left_ok = start == 0 || is_kw_boundary(h[start - 1]);
        let right_ok = end == h.len() || is_kw_boundary(h[end]);
        if left_ok && right_ok {
            return true;
        }
        offset = start + 1;
        if offset + nlen > h.len() {
            break;
        }
    }
    false
}

pub const KEYWORD_MAPPINGS: &[(&str, &[&str])] = &[
    (
        "Alimentação & Mercado",
        &[
            "ifood", "rappi", "mercado", "supermercado", "pao de acucar", "carrefour", "extra",
            "assai", "atacadao", "bar", "restaurante", "lanchonete", "padaria", "mcdonalds",
            "burger king", "subway", "habibs", "acougue", "hortifruti", "sacolao", "bistro",
            "cafe", "confeitaria", "pizza", "pizzaria", "churrascaria", "sorvete", "chocolat",
            "emporio", "horti fruti", "costela", "doceria", "alimentos", "mercearia", "swift",
            "oxxo", "minuto pao", "sonda", "zaffari", "guanabara", "mundial", "festval",
            "angeloni",
        ],
    ),
    (
        "Transporte & Combustível",
        &[
            "uber", "99app", "99pop", "99 corrida", "99*", "taxi", "combustivel", "gasolina",
            "posto", "ipiranga", "shell", "petrobras", "auto posto", "pedagio", "conectcar",
            "sem parar", "veloe", "bilhete unico", "top sp", "metro", "passagem", "estacionamento",
            "zona azul", "estapar", "combust", "etanol", "gnv", "mecanico", "oficina", "pneu",
            "alinhamento", "localiza", "movida", "unidas", "turbi",
        ],
    ),
    (
        "Moradia & Contas",
        &[
            "aluguel", "condominio", "cond.", "enel", "cpfl", "celesc", "sabesp", "copasa",
            "compesa", "saneago", "luz", "eletropaulo", "agua", "gas", "comgas", "ultragaz",
            "vivo", "claro", "tim", "oi", "internet", "fibra", "telecom", "iptu", "taxa de lixo",
            "energia", "imobiliaria", "quintoandar", "zap", "seguro residencial", "eletricidade",
            "neoenergia", "equatorial", "light", "cemig", "copel", "sanepar",
        ],
    ),
    (
        "Saúde & Farmácia",
        &[
            "farmacia", "drogaria", "drogasil", "raia", "droga raia", "pacheco", "sao paulo",
            "panvel", "dpsp", "pague menos", "consulta", "medico", "clinica", "exame",
            "laboratorio", "hospital", "dentista", "odonto", "remedio", "farm", "psicolog",
            "terapia", "otica", "oftalmo", "vacina", "droga", "manipulacao", "fisioterapia",
            "unimed", "bradesco saude", "amil", "sulamerica", "hapvida", "notredame", "fleury",
            "delboni", "lavoisier", "academia", "smartfit", "smart fit", "bluefit", "gympass",
            "wellhub", "totalpass",
        ],
    ),
    (
        "Educação & Cursos",
        &[
            "faculdade", "universidade", "escola", "colegio", "curso", "udemy", "coursera",
            "alura", "rocketseat", "livros", "livraria", "mensalidade", "idiomas", "ingles",
            "espanhol", "pos gradua", "mba", "treinamento", "workshop", "cultura inglesa",
            "wizard", "kalunga", "papelaria", "saraiva", "leitura",
        ],
    ),
    (
        "Lazer & Restaurantes",
        &[
            "cinema", "cinemark", "cinepolis", "ingresso", "show", "teatro", "evento", "sympla",
            "ingresse", "eventim", "parque", "viagem", "hotel", "airbnb", "booking", "decolar",
            "gol", "latam", "azul linhas", "resort", "passeio", "praia", "balada", "choperia",
            "pub", "boliche", "outback", "madero", "coco bambu", "starbucks",
        ],
    ),
    (
        "Assinaturas & Serviços",
        &[
            "netflix", "spotify", "amazon prime", "prime video", "disney", "hbo", "max", "youtube",
            "steam", "playstation", "xbox", "nintendo", "deezer", "apple.com", "apple bill",
            "google storage", "google one", "cloud", "icloud", "chatgpt", "openai", "claude",
            "github", "microsoft", "notion", "canva", "globoplay", "globo play", "paramount",
            "crunchyroll", "audible", "kindle", "meli+",
        ],
    ),
    (
        "Compras Pessoais",
        &[
            "amazon", "mercado livre", "mercadolivre", "shopee", "shein", "magalu",
            "magazine luiza", "americanas", "zara", "renner", "riachuelo", "c&a", "centauro",
            "netshoes", "nike", "adidas", "aliexpress", "eletronico", "roupa", "calcado", "kabum",
            "terabyte", "pichau", "dafiti", "marisa", "amaro", "leroy merlin", "telhanorte",
            "loja", "maquiagem", "sephora", "boticario", "o boticario", "natura", "eudora",
            "quem disse berenice", "mac cosmetics", "perfumaria", "cosmeticos", "beleza", "salao",
            "cabeleireiro", "barbearia", "manicure", "estetica", "presente", "namorada", "mimo",
            "petz", "cobasi",
        ],
    ),
    (
        "Salário Mensal",
        &[
            "salario",
            "proventos",
            "folha",
            "folha de pagto",
            "remuneracao",
            "pgto salario",
            "deposito de salario",
            "credito de salario",
        ],
    ),
    (
        "Adiantamento Salarial",
        &[
            "adiantamento",
            "vale salarial",
            "antecipacao salarial",
            "quinzena",
        ],
    ),
    (
        "Renda Extra & Freelance",
        &[
            "freelance",
            "freela",
            "consultoria",
            "servico prestado",
            "bico",
            "comissao",
            "bonus",
            "reembolso",
            "cashback",
            "venda",
            "honorarios",
        ],
    ),
    (
        "Rendimentos & Investimentos",
        &[
            "rendimento",
            "dividendo",
            "jcp",
            "juros s/ capital",
            "cdb",
            "lci",
            "lca",
            "tesouro",
            "b3",
            "rico",
            "clear",
            "xp",
            "nu invest",
            "inter dtvm",
            "aplicacao",
            "resgate",
            "fii",
        ],
    ),
];

const BOOSTED_KEYWORDS: &[&str] = &[
    "uber",
    "99app",
    "99pop",
    "99 corrida",
    "ifood",
    "rappi",
    "drogasil",
    "netflix",
    "spotify",
    "maquiagem",
    "sephora",
    "boticario",
];

pub fn match_rule(
    rule: &CategorizationRule,
    raw_norm: &str,
    clean_desc: &str,
    amount: Option<f64>,
) -> bool {
    if !rule.is_active {
        return false;
    }
    if let Some(amt) = amount {
        if let Some(min_a) = rule.min_amount
            && amt < min_a
        {
            return false;
        }
        if let Some(max_a) = rule.max_amount
            && amt > max_a
        {
            return false;
        }
    }

    let pat = normalize_text(&rule.pattern);
    let pat_clean = clean_bank_description(&rule.pattern);
    if pat.is_empty() {
        return false;
    }

    let mtype = rule.match_type.to_uppercase();
    let targets: [&str; 2] = [clean_desc, raw_norm];

    match mtype.as_str() {
        "EXACT" => targets
            .iter()
            .filter(|t| !t.is_empty())
            .any(|t| *t == pat || (!pat_clean.is_empty() && *t == pat_clean)),
        "STARTS_WITH" => targets
            .iter()
            .filter(|t| !t.is_empty())
            .any(|t| t.starts_with(&pat) || (!pat_clean.is_empty() && t.starts_with(&pat_clean))),
        "REGEX" => match RegexBuilder::new(&rule.pattern).case_insensitive(true).build() {
            Ok(re) => targets.iter().filter(|t| !t.is_empty()).any(|t| re.is_match(t)),
            Err(_) => false,
        },
        _ => {
            // CONTAINS
            for t in targets.iter().filter(|t| !t.is_empty()) {
                if t.contains(&pat) || (pat_clean.len() >= 3 && t.contains(&pat_clean)) {
                    return true;
                }
            }
            false
        }
    }
}

#[derive(Debug, Clone)]
struct HistoryProfile {
    norm_desc: String,
    raw_example: String,
    tx_type: String,
    category_id: i64,
    count: usize,
    avg_amount: f64,
}

pub struct CategorizationEngine {
    categories: Vec<Category>,
    cat_by_id: HashMap<i64, Category>,
    rules: Vec<CategorizationRule>,
    history_profiles: Vec<HistoryProfile>,
}

impl CategorizationEngine {
    pub fn new(conn: &Connection) -> AppResult<Self> {
        let categories = load_all_categories(conn, None)?;
        let cat_by_id: HashMap<i64, Category> =
            categories.iter().map(|c| (c.id, c.clone())).collect();

        let mut rules = Vec::new();
        {
            let mut stmt = conn.prepare_cached(&format!(
                "SELECT {} FROM categorization_rules WHERE is_active = 1 ORDER BY priority DESC, id DESC",
                RULE_COLS
            ))?;
            let rows = stmt.query_map([], |r| map_rule(r, &cat_by_id))?;
            for r in rows {
                rules.push(r?);
            }
        }

        // Build consolidated historical profiles from up to 2000 most recent categorized transactions
        let mut grouped: HashMap<(String, String, i64), (String, usize, f64)> = HashMap::new();
        let mut order: Vec<(String, String, i64)> = Vec::new();
        {
            let mut stmt = conn.prepare_cached(
                "SELECT description, normalized_description, type, category_id, amount
                 FROM transactions
                 WHERE category_id IS NOT NULL
                 ORDER BY id DESC
                 LIMIT 2000",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, f64>(4)?,
                ))
            })?;

            for row in rows {
                let (desc, norm_opt, tx_type, category_id, amount) = row?;
                let clean = match norm_opt {
                    Some(n) if !n.is_empty() => n,
                    _ => clean_bank_description(&desc),
                };
                if clean.len() < 2 {
                    continue;
                }
                let key = (clean, tx_type, category_id);
                if let Some(entry) = grouped.get_mut(&key) {
                    entry.1 += 1;
                    entry.2 += amount;
                } else {
                    order.push(key.clone());
                    grouped.insert(key, (desc, 1, amount));
                }
            }
        }

        let mut history_profiles = Vec::with_capacity(order.len());
        for key in order {
            if let Some((raw_example, count, total_amount)) = grouped.remove(&key) {
                let (norm_desc, tx_type, category_id) = key;
                history_profiles.push(HistoryProfile {
                    norm_desc,
                    raw_example,
                    tx_type,
                    category_id,
                    count,
                    avg_amount: total_amount / (count.max(1) as f64),
                });
            }
        }

        Ok(Self {
            categories,
            cat_by_id,
            rules,
            history_profiles,
        })
    }

    fn match_keywords(
        &self,
        raw_norm: &str,
        clean_desc: &str,
        tx_type: &str,
    ) -> Option<(&Category, &'static str, f64, String, String)> {
        let matching_type_cats: Vec<(&Category, String)> = self
            .categories
            .iter()
            .filter(|c| c.cat_type == tx_type)
            .map(|c| (c, normalize_text(&c.name)))
            .collect();
        if matching_type_cats.is_empty() {
            return None;
        }

        let mut best_cat: Option<&Category> = None;
        let mut best_score: usize = 0;
        let mut best_kw = String::new();
        let search_targets = format!("{} {}", raw_norm, clean_desc).trim().to_string();

        for (target_cat_name, keywords) in KEYWORD_MAPPINGS {
            let norm_target_name = normalize_text(target_cat_name);
            let matched_cat = matching_type_cats
                .iter()
                .find(|(_, nc)| *nc == norm_target_name)
                .or_else(|| {
                    matching_type_cats.iter().find(|(_, nc)| {
                        nc.contains(&norm_target_name) || norm_target_name.contains(nc.as_str())
                    })
                })
                .map(|(c, _)| *c);

            if let Some(cat) = matched_cat {
                for kw in *keywords {
                    if contains_bounded_keyword(&search_targets, kw) {
                        let mut score = kw.len() + 10;
                        if BOOSTED_KEYWORDS.contains(kw) {
                            score += 50;
                        }
                        if score > best_score {
                            best_score = score;
                            best_cat = Some(cat);
                            best_kw = (*kw).to_string();
                        }
                    }
                }
            }
        }

        if let Some(cat) = best_cat {
            let reason = format!("Palavra-chave: '{}'", best_kw);
            return Some((cat, "KEYWORD", 0.78, reason, best_kw));
        }

        // Check if any category name word appears directly in description
        for (cat, norm_cat_name) in &matching_type_cats {
            for w in norm_cat_name
                .split(|c: char| c.is_ascii_whitespace() || matches!(c, '&' | '/' | '-'))
                .filter(|w| w.len() >= 4)
            {
                if contains_bounded_keyword(&search_targets, w) {
                    let score = w.len();
                    if score > best_score {
                        best_score = score;
                        best_cat = Some(*cat);
                        best_kw = w.to_string();
                    }
                }
            }
        }

        if let Some(cat) = best_cat {
            let reason = format!("Termo da categoria: '{}'", best_kw);
            return Some((cat, "KEYWORD", 0.72, reason, best_kw));
        }

        None
    }

    pub fn predict(
        &self,
        description: &str,
        tx_type: &str,
        amount: Option<f64>,
    ) -> CategorizationPrediction {
        let tx_type_up = if tx_type.is_empty() {
            "EXPENSE".to_string()
        } else {
            tx_type.to_uppercase()
        };
        let raw_norm = normalize_text(description);
        let clean_desc = clean_bank_description(description);

        if raw_norm.is_empty() {
            return Self::empty_prediction(clean_desc);
        }

        // Tier 1: Deterministic User Rules
        for rule in &self.rules {
            if rule.transaction_type.to_uppercase() != tx_type_up {
                continue;
            }
            if match_rule(rule, &raw_norm, &clean_desc, amount)
                && let Some(cat) = self.cat_by_id.get(&rule.category_id)
            {
                return CategorizationPrediction {
                    category_id: Some(cat.id),
                    category_name: cat.name.clone(),
                    category_color: cat.color.clone(),
                    category_icon: cat.icon.clone(),
                    source: "RULE".to_string(),
                    confidence: 1.0,
                    reason: format!("Regra automática ('{}')", rule.pattern),
                    matched_example: Some(
                        rule.raw_example
                            .clone()
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| rule.pattern.clone()),
                    ),
                    rule_id: Some(rule.id),
                    normalized_description: clean_desc,
                };
            }
        }

        // Tier 2: Historical Similarity Matching
        let mut best_prof: Option<&HistoryProfile> = None;
        let mut best_sim = 0.0f64;

        for prof in &self.history_profiles {
            if prof.tx_type != tx_type_up {
                continue;
            }
            if !self.cat_by_id.contains_key(&prof.category_id) {
                continue;
            }
            let sim = compute_similarity(
                &clean_desc,
                &prof.norm_desc,
                amount,
                Some(prof.avg_amount),
            );
            let effective_sim = if sim >= 0.65 {
                (sim + (prof.count as f64 * 0.004).min(0.02)).min(1.0)
            } else {
                sim
            };
            if effective_sim > best_sim {
                best_sim = effective_sim;
                best_prof = Some(prof);
            }
        }

        if let Some(prof) = best_prof
            && best_sim >= 0.68
            && let Some(cat) = self.cat_by_id.get(&prof.category_id)
        {
            let pct = (best_sim * 100.0).round_ties_even() as i64;
            return CategorizationPrediction {
                category_id: Some(cat.id),
                category_name: cat.name.clone(),
                category_color: cat.color.clone(),
                category_icon: cat.icon.clone(),
                source: "SIMILARITY".to_string(),
                confidence: round2(best_sim),
                reason: format!("Similar ao histórico: '{}' ({}%)", prof.raw_example, pct),
                matched_example: Some(prof.raw_example.clone()),
                rule_id: None,
                normalized_description: clean_desc,
            };
        }

        // Tier 3: Keyword & Brand Dictionary
        if let Some((cat, source, confidence, reason, matched_example)) =
            self.match_keywords(&raw_norm, &clean_desc, &tx_type_up)
        {
            return CategorizationPrediction {
                category_id: Some(cat.id),
                category_name: cat.name.clone(),
                category_color: cat.color.clone(),
                category_icon: cat.icon.clone(),
                source: source.to_string(),
                confidence,
                reason,
                matched_example: Some(matched_example),
                rule_id: None,
                normalized_description: clean_desc,
            };
        }

        // Tier 4: Fallback
        Self::empty_prediction(clean_desc)
    }

    fn empty_prediction(clean_desc: String) -> CategorizationPrediction {
        CategorizationPrediction {
            category_id: None,
            category_name: "Sem categoria".to_string(),
            category_color: "#94A3B8".to_string(),
            category_icon: "Tag".to_string(),
            source: "NONE".to_string(),
            confidence: 0.0,
            reason: "Sem sugestão automática".to_string(),
            matched_example: None,
            rule_id: None,
            normalized_description: clean_desc,
        }
    }
}

/// Groups similar parsed transactions in an imported statement batch.
pub fn assign_similarity_clusters(items: &mut [ParsedStatementTransaction], threshold: f64) {
    struct Cluster {
        key: String,
        norm_desc: String,
        tx_type: String,
        count: usize,
    }

    let mut clusters: Vec<Cluster> = Vec::new();

    for item in items.iter_mut() {
        if item.normalized_description.is_empty() {
            item.normalized_description = clean_bank_description(&item.description);
        }
        let clean = &item.normalized_description;
        let tx_type = &item.tx_type;

        let mut matched_idx: Option<usize> = None;
        for (i, cl) in clusters.iter().enumerate() {
            if cl.tx_type == *tx_type && compute_similarity(clean, &cl.norm_desc, None, None) >= threshold {
                matched_idx = Some(i);
                break;
            }
        }

        if let Some(i) = matched_idx {
            clusters[i].count += 1;
            item.similarity_group = clusters[i].key.clone();
        } else {
            let key = format!("grp-{}", clusters.len() + 1);
            item.similarity_group = key.clone();
            clusters.push(Cluster {
                key,
                norm_desc: clean.clone(),
                tx_type: tx_type.clone(),
                count: 1,
            });
        }
    }

    let cluster_sizes: HashMap<&str, usize> = clusters
        .iter()
        .map(|c| (c.key.as_str(), c.count))
        .collect();
    for item in items.iter_mut() {
        let size = cluster_sizes
            .get(item.similarity_group.as_str())
            .copied()
            .unwrap_or(1);
        item.similar_peers_count = size.saturating_sub(1);
    }
}

/// Finds existing transactions in SQLite similar to the given description.
pub fn find_similar_existing_transactions(
    conn: &Connection,
    description: &str,
    tx_type: &str,
    exclude_tx_id: Option<i64>,
    only_uncategorized: bool,
    threshold: f64,
) -> AppResult<Vec<(Transaction, f64)>> {
    let clean_target = clean_bank_description(description);
    if clean_target.len() < 2 {
        return Ok(Vec::new());
    }

    let cat_map = load_category_map(conn)?;
    let mut sql = format!("SELECT {} FROM transactions WHERE type = ?1", TX_COLS);
    let mut bind_params: Vec<rusqlite::types::Value> = vec![tx_type.to_uppercase().into()];

    if let Some(ex_id) = exclude_tx_id {
        bind_params.push(ex_id.into());
        sql.push_str(&format!(" AND id != ?{}", bind_params.len()));
    }
    if only_uncategorized {
        sql.push_str(" AND category_id IS NULL");
    }
    sql.push_str(" ORDER BY date DESC, id DESC LIMIT 1000");

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(bind_params.iter()), |r| {
        map_transaction(r, &cat_map)
    })?;

    let mut matches: Vec<(Transaction, f64)> = Vec::new();
    for row in rows {
        let tx = row?;
        let tx_clean = match &tx.normalized_description {
            Some(n) if !n.is_empty() => n.clone(),
            _ => clean_bank_description(&tx.description),
        };
        let sim = compute_similarity(&clean_target, &tx_clean, None, None);
        if sim >= threshold {
            matches.push((tx, round2(sim)));
        }
    }

    matches.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.date.cmp(&b.0.date))
    });

    Ok(matches)
}

/// Creates or updates a CategorizationRule from a user categorization decision.
pub fn learn_or_update_rule(
    conn: &Connection,
    description: &str,
    tx_type: &str,
    category_id: i64,
    custom_pattern: Option<&str>,
    match_type: &str,
) -> AppResult<Option<CategorizationRule>> {
    let mut pattern = match custom_pattern {
        Some(cp) if !cp.is_empty() => clean_bank_description(cp),
        _ => clean_bank_description(description),
    };
    if pattern.len() < 2 {
        pattern = normalize_text(custom_pattern.filter(|s| !s.is_empty()).unwrap_or(description));
    }
    if pattern.len() < 2 {
        return Ok(None);
    }

    let pattern_trunc = truncate_chars(&pattern, 255);
    let raw_example_trunc = truncate_chars(description, 255);
    let tx_type_up = tx_type.to_uppercase();

    let existing_id: Option<i64> = {
        let mut stmt = conn.prepare_cached(
            "SELECT id FROM categorization_rules WHERE pattern = ?1 AND transaction_type = ?2 LIMIT 1",
        )?;
        let mut rows = stmt.query_map(params![pattern_trunc, tx_type_up], |r| r.get(0))?;
        match rows.next() {
            Some(r) => Some(r?),
            None => None,
        }
    };

    let rule_id = if let Some(id) = existing_id {
        conn.execute(
            "UPDATE categorization_rules
             SET category_id = ?1, raw_example = ?2, match_type = ?3, is_active = 1, hits_count = COALESCE(hits_count, 0) + 1
             WHERE id = ?4",
            params![category_id, raw_example_trunc, match_type, id],
        )?;
        id
    } else {
        let now = utc_now_db();
        conn.execute(
            "INSERT INTO categorization_rules
             (pattern, raw_example, match_type, transaction_type, category_id, priority, hits_count, is_active, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 100, 1, 1, ?6)",
            params![
                pattern_trunc,
                raw_example_trunc,
                match_type,
                tx_type_up,
                category_id,
                now
            ],
        )?;
        conn.last_insert_rowid()
    };

    get_rule_by_id(conn, rule_id)
}

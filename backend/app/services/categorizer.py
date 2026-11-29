import re
import unicodedata
from difflib import SequenceMatcher
from typing import List, Dict, Any, Optional
from sqlalchemy.orm import Session
from ..models import Category, Transaction, CategorizationRule


def normalize_text(text: str) -> str:
    """Remove accents, convert to lowercase and strip whitespaces."""
    if not text:
        return ""
    text = unicodedata.normalize("NFKD", str(text)).encode("ASCII", "ignore").decode("ASCII")
    return re.sub(r"\s+", " ", text.lower()).strip()


# Noise prefixes commonly added by Brazilian banks in OFX/CSV statements
BANK_NOISE_PATTERNS = [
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
]

BANK_STOPWORDS = {
    "de", "da", "do", "das", "dos", "em", "no", "na", "nos", "nas", "para", "por", "com",
    "ltda", "eireli", "me", "epp", "sa", "s/a", "cia", "brasil", "br",
    "pagamentos", "instituicao", "ip", "banco", "s.a", "servicos", "comercio"
}


def clean_bank_description(raw_desc: str) -> str:
    """
    Cleans raw bank statement descriptions by stripping operational prefixes,
    dates, times, card masks, CPF/CNPJ fragments, installment numbers, and store codes.
    Preserves core entity/merchant/recipient tokens.
    """
    norm = normalize_text(raw_desc)
    if not norm:
        return ""

    cleaned = norm

    # 1. Remove embedded dates (DD/MM/YYYY, DD/MM, YYYY-MM-DD) and times (HH:MM)
    cleaned = re.sub(r"\b\d{4}[/-]\d{1,2}[/-]\d{1,2}\b", " ", cleaned)
    cleaned = re.sub(r"\b\d{1,2}[/-]\d{1,2}(?:[/-]\d{2,4})?\b", " ", cleaned)
    cleaned = re.sub(r"\b\d{1,2}:\d{2}(?::\d{2})?\b", " ", cleaned)

    # 2. Remove CPF/CNPJ patterns and masked numbers (*1234, ***123456**, XXXX)
    cleaned = re.sub(r"\b\d{2,3}\.?\d{3}\.?\d{3}[/-]?\d{2,4}-?\d{2}\b", " ", cleaned)
    cleaned = re.sub(r"\*+\w*", " ", cleaned)
    cleaned = re.sub(r"\b[x]{3,}\w*\b", " ", cleaned)

    # 3. Remove bank operational phrases
    for pat in BANK_NOISE_PATTERNS:
        cleaned = re.sub(pat, " ", cleaned)

    # 4. Remove long numeric codes (4+ digits, e.g., auth codes, store IDs) and standalone 1-3 digit store numbers at end
    cleaned = re.sub(r"#\s*\d+", " ", cleaned)
    cleaned = re.sub(r"\b\d{4,}\b", " ", cleaned)

    # 5. Replace non-alphanumeric characters with space
    cleaned = re.sub(r"[^a-z0-9\s]", " ", cleaned)

    # 6. Filter out noise tokens and standalone numbers (except known brands like '99')
    raw_tokens = [t for t in cleaned.split() if t]
    meaningful_tokens = [
        t for t in raw_tokens
        if t not in BANK_STOPWORDS and (not t.isdigit() or t in {"99", "24"}) and len(t) > 1
    ]

    if meaningful_tokens:
        return " ".join(meaningful_tokens)

    # Fallback if all tokens were stripped (e.g. description was literally "PIX ENVIADO")
    fallback_tokens = [t for t in re.sub(r"[^a-z0-9\s]", " ", norm).split() if len(t) > 1 and not t.isdigit()]
    return " ".join(fallback_tokens) if fallback_tokens else norm


def compute_similarity(
    norm_a: str,
    norm_b: str,
    amount_a: Optional[float] = None,
    amount_b: Optional[float] = None
) -> float:
    """
    Computes a hybrid similarity score in [0.0, 1.0] between two cleaned descriptions,
    combining token Jaccard/containment, sequence ratio, prefix bonus, and amount proximity.
    """
    if not norm_a or not norm_b:
        return 0.0

    if norm_a == norm_b:
        base = 0.96
        if amount_a and amount_b and amount_a > 0 and amount_b > 0:
            if abs(amount_a - amount_b) / max(amount_a, amount_b) <= 0.20:
                return 1.0
        return base

    tokens_a = [t for t in norm_a.split() if len(t) >= 2]
    tokens_b = [t for t in norm_b.split() if len(t) >= 2]
    set_a, set_b = set(tokens_a), set(tokens_b)

    jaccard = 0.0
    containment = 0.0
    if set_a and set_b:
        inter = len(set_a & set_b)
        union = len(set_a | set_b)
        jaccard = inter / union if union else 0.0
        min_len = min(len(set_a), len(set_b))
        containment = inter / min_len if min_len else 0.0

    seq_ratio = SequenceMatcher(None, norm_a, norm_b).ratio()

    # Prefix bonus (Jaro-Winkler style) when first token or first 4+ chars match
    prefix_bonus = 0.0
    if len(norm_a) >= 4 and len(norm_b) >= 4 and norm_a[:4] == norm_b[:4]:
        prefix_bonus = 0.07
    if tokens_a and tokens_b and tokens_a[0] == tokens_b[0] and len(tokens_a[0]) >= 3:
        prefix_bonus = max(prefix_bonus, 0.10)

    token_metric = max(jaccard, containment * 0.90)
    score = (0.50 * token_metric) + (0.50 * seq_ratio) + prefix_bonus

    # Strong boost if one cleaned entity name (with at least 4 chars) is completely contained in the other's tokens
    shorter_len = min(len(norm_a), len(norm_b))
    if containment == 1.0 and shorter_len >= 4:
        score = max(score, 0.88)

    # Amount affinity bonus when text is already moderately similar
    if score >= 0.48 and amount_a and amount_b and amount_a > 0 and amount_b > 0:
        diff_ratio = abs(amount_a - amount_b) / max(amount_a, amount_b)
        if diff_ratio <= 0.02:
            score += 0.08
        elif diff_ratio <= 0.20:
            score += 0.04

    return round(min(1.0, max(0.0, score)), 4)


# Expanded Brazilian merchant & personal finance keyword mappings
KEYWORD_MAPPINGS = {
    "Alimentação & Mercado": [
        "ifood", "rappi", "mercado", "supermercado", "pao de acucar", "carrefour", "extra",
        "assai", "atacadao", "bar", "restaurante", "lanchonete", "padaria", "mcdonalds",
        "burger king", "subway", "habibs", "acougue", "hortifruti", "sacolao", "bistro",
        "cafe", "confeitaria", "pizza", "pizzaria", "churrascaria", "sorvete", "chocolat",
        "emporio", "horti fruti", "costela", "doceria", "alimentos", "mercearia", "swift",
        "oxxo", "minuto pao", "sonda", "zaffari", "guanabara", "mundial", "festval", "angeloni"
    ],
    "Transporte & Combustível": [
        "uber", "99app", "99pop", "99 corrida", "99*", "taxi", "combustivel", "gasolina", "posto",
        "ipiranga", "shell", "petrobras", "auto posto", "pedagio", "conectcar", "sem parar",
        "veloe", "bilhete unico", "top sp", "metro", "passagem", "estacionamento", "zona azul",
        "estapar", "combust", "etanol", "gnv", "mecanico", "oficina", "pneu", "alinhamento",
        "localiza", "movida", "unidas", "turbi"
    ],
    "Moradia & Contas": [
        "aluguel", "condominio", "cond.", "enel", "cpfl", "celesc", "sabesp", "copasa",
        "compesa", "saneago", "luz", "eletropaulo", "agua", "gas", "comgas", "ultragaz",
        "vivo", "claro", "tim", "oi", "internet", "fibra", "telecom", "iptu", "taxa de lixo",
        "energia", "imobiliaria", "quintoandar", "zap", "seguro residencial", "eletricidade",
        "neoenergia", "equatorial", "light", "cemig", "copel", "sanepar"
    ],
    "Saúde & Farmácia": [
        "farmacia", "drogaria", "drogasil", "raia", "droga raia", "pacheco", "sao paulo", "panvel",
        "dpsp", "pague menos", "consulta", "medico", "clinica", "exame", "laboratorio", "hospital",
        "dentista", "odonto", "remedio", "farm", "psicolog", "terapia", "otica", "oftalmo",
        "vacina", "droga", "manipulacao", "fisioterapia", "unimed", "bradesco saude", "amil",
        "sulamerica", "hapvida", "notredame", "fleury", "delboni", "lavoisier", "academia",
        "smartfit", "smart fit", "bluefit", "gympass", "wellhub", "totalpass"
    ],
    "Educação & Cursos": [
        "faculdade", "universidade", "escola", "colegio", "curso", "udemy", "coursera",
        "alura", "rocketseat", "livros", "livraria", "mensalidade", "idiomas", "ingles",
        "espanhol", "pos gradua", "mba", "treinamento", "workshop", "cultura inglesa", "wizard",
        "kalunga", "papelaria", "saraiva", "leitura"
    ],
    "Lazer & Restaurantes": [
        "cinema", "cinemark", "cinepolis", "ingresso", "show", "teatro", "evento", "sympla",
        "ingresse", "eventim", "parque", "viagem", "hotel", "airbnb", "booking", "decolar",
        "gol", "latam", "azul linhas", "resort", "passeio", "praia", "balada", "choperia",
        "pub", "boliche", "outback", "madero", "coco bambu", "starbucks"
    ],
    "Assinaturas & Serviços": [
        "netflix", "spotify", "amazon prime", "prime video", "disney", "hbo", "max", "youtube",
        "steam", "playstation", "xbox", "nintendo", "deezer", "apple.com", "apple bill",
        "google storage", "google one", "cloud", "icloud", "chatgpt", "openai", "claude",
        "github", "microsoft", "notion", "canva", "globoplay", "globo play", "paramount",
        "crunchyroll", "audible", "kindle", "meli+"
    ],
    "Compras Pessoais": [
        "amazon", "mercado livre", "mercadolivre", "shopee", "shein", "magalu", "magazine luiza",
        "americanas", "zara", "renner", "riachuelo", "c&a", "centauro", "netshoes", "nike",
        "adidas", "aliexpress", "eletronico", "roupa", "calcado", "kabum", "terabyte", "pichau",
        "dafiti", "marisa", "amaro", "leroy merlin", "telhanorte", "loja", "maquiagem",
        "sephora", "boticario", "o boticario", "natura", "eudora", "quem disse berenice",
        "mac cosmetics", "perfumaria", "cosmeticos", "beleza", "salao", "cabeleireiro",
        "barbearia", "manicure", "estetica", "presente", "namorada", "mimo", "petz", "cobasi"
    ],
    "Salário Mensal": [
        "salario", "proventos", "folha", "folha de pagto", "remuneracao", "pgto salario",
        "deposito de salario", "credito de salario"
    ],
    "Adiantamento Salarial": [
        "adiantamento", "vale salarial", "antecipacao salarial", "quinzena"
    ],
    "Renda Extra & Freelance": [
        "freelance", "freela", "consultoria", "servico prestado", "bico", "comissao", "bonus",
        "reembolso", "cashback", "venda", "honorarios"
    ],
    "Rendimentos & Investimentos": [
        "rendimento", "dividendo", "jcp", "juros s/ capital", "cdb", "lci", "lca", "tesouro",
        "b3", "rico", "clear", "xp", "nu invest", "inter dtvm", "aplicacao", "resgate", "fii"
    ]
}


def match_rule(rule: CategorizationRule, raw_norm: str, clean_desc: str, amount: Optional[float] = None) -> bool:
    """Checks whether a CategorizationRule matches a transaction description and amount."""
    if not rule.is_active:
        return False

    if amount is not None:
        if rule.min_amount is not None and amount < rule.min_amount:
            return False
        if rule.max_amount is not None and amount > rule.max_amount:
            return False

    pat = normalize_text(rule.pattern)
    pat_clean = clean_bank_description(rule.pattern)
    if not pat:
        return False

    mtype = (rule.match_type or "CONTAINS").upper()
    targets = [t for t in [clean_desc, raw_norm] if t]

    if mtype == "EXACT":
        return any(t == pat or (pat_clean and t == pat_clean) for t in targets)
    elif mtype == "STARTS_WITH":
        return any(t.startswith(pat) or (pat_clean and t.startswith(pat_clean)) for t in targets)
    elif mtype == "REGEX":
        try:
            return any(bool(re.search(rule.pattern, t, re.IGNORECASE)) for t in targets)
        except re.error:
            return False
    else:  # CONTAINS
        for t in targets:
            if pat in t or (pat_clean and len(pat_clean) >= 3 and pat_clean in t):
                return True
        return False


class CategorizationEngine:
    """
    Multi-tiered local categorization engine:
      1. User Deterministic Rules (CategorizationRule)
      2. Historical Transaction Similarity Matching (fuzzy + token + amount affinity)
      3. Keyword & Brand Dictionary (KEYWORD_MAPPINGS)
      4. Fallback (Uncategorized)
    """

    def __init__(self, db: Session):
        self.db = db
        self.categories: List[Category] = db.query(Category).all()
        self.cat_by_id: Dict[int, Category] = {c.id: c for c in self.categories}

        self.rules: List[CategorizationRule] = (
            db.query(CategorizationRule)
            .filter(CategorizationRule.is_active == True)
            .order_by(CategorizationRule.priority.desc(), CategorizationRule.id.desc())
            .all()
        )

        # Build consolidated historical profiles from categorized transactions
        self.history_profiles: List[Dict[str, Any]] = []
        self._build_history_index()

    def _build_history_index(self):
        categorized_txs = (
            self.db.query(Transaction)
            .filter(Transaction.category_id.isnot(None))
            .order_by(Transaction.id.desc())
            .limit(2000)
            .all()
        )

        grouped: Dict[tuple, Dict[str, Any]] = {}
        for tx in categorized_txs:
            clean = tx.normalized_description or clean_bank_description(tx.description)
            if not clean or len(clean) < 2:
                continue
            key = (clean, tx.type, tx.category_id)
            if key not in grouped:
                grouped[key] = {
                    "norm_desc": clean,
                    "raw_example": tx.description,
                    "type": tx.type,
                    "category_id": tx.category_id,
                    "count": 0,
                    "total_amount": 0.0,
                }
            grouped[key]["count"] += 1
            grouped[key]["total_amount"] += float(tx.amount or 0.0)

        for item in grouped.values():
            item["avg_amount"] = item["total_amount"] / max(1, item["count"])
            self.history_profiles.append(item)

    def _match_keywords(self, raw_norm: str, clean_desc: str, tx_type: str) -> Optional[Dict[str, Any]]:
        matching_type_cats = [c for c in self.categories if c.type == tx_type]
        if not matching_type_cats:
            return None

        best_cat = None
        best_score = 0
        best_kw = ""
        search_targets = f"{raw_norm} {clean_desc}".strip()

        for target_cat_name, keywords in KEYWORD_MAPPINGS.items():
            norm_target_name = normalize_text(target_cat_name)
            matched_cat = next((c for c in matching_type_cats if normalize_text(c.name) == norm_target_name), None)
            if not matched_cat:
                matched_cat = next(
                    (c for c in matching_type_cats if norm_target_name in normalize_text(c.name) or normalize_text(c.name) in norm_target_name),
                    None
                )

            if matched_cat:
                for kw in keywords:
                    pattern = rf"(^|[\s\*\-_/.,;:]){re.escape(kw)}([\s\*\-_/.,;:]|$)"
                    if re.search(pattern, search_targets):
                        score = len(kw) + 10
                        if kw in ["uber", "99app", "99pop", "99 corrida", "ifood", "rappi", "drogasil", "netflix", "spotify", "maquiagem", "sephora", "boticario"]:
                            score += 50
                        if score > best_score:
                            best_score = score
                            best_cat = matched_cat
                            best_kw = kw

        if best_cat:
            return {
                "category": best_cat,
                "source": "KEYWORD",
                "confidence": 0.78,
                "reason": f"Palavra-chave: '{best_kw}'",
                "matched_example": best_kw,
                "rule_id": None,
            }

        # Check if any category name word appears directly in description
        for c in matching_type_cats:
            norm_cat_name = normalize_text(c.name)
            words = [w for w in re.split(r"[\s&/\-]+", norm_cat_name) if len(w) >= 4]
            for w in words:
                pattern = rf"(^|[\s\*\-_/.,;:]){re.escape(w)}([\s\*\-_/.,;:]|$)"
                if re.search(pattern, search_targets):
                    score = len(w)
                    if score > best_score:
                        best_score = score
                        best_cat = c
                        best_kw = w

        if best_cat:
            return {
                "category": best_cat,
                "source": "KEYWORD",
                "confidence": 0.72,
                "reason": f"Termo da categoria: '{best_kw}'",
                "matched_example": best_kw,
                "rule_id": None,
            }

        return None

    def predict(
        self,
        description: str,
        tx_type: str = "EXPENSE",
        amount: Optional[float] = None
    ) -> Dict[str, Any]:
        """
        Predicts the best category for a transaction and returns rich metadata:
        category_id, category_name, category_color, source, confidence, reason, matched_example, normalized_description.
        """
        tx_type = (tx_type or "EXPENSE").upper()
        raw_norm = normalize_text(description)
        clean_desc = clean_bank_description(description)

        if not raw_norm:
            return self._empty_prediction(clean_desc)

        # Tier 1: Deterministic User Rules
        for rule in self.rules:
            if rule.transaction_type.upper() != tx_type:
                continue
            if match_rule(rule, raw_norm, clean_desc, amount):
                cat = self.cat_by_id.get(rule.category_id)
                if cat:
                    return {
                        "category_id": cat.id,
                        "category_name": cat.name,
                        "category_color": cat.color,
                        "category_icon": cat.icon,
                        "source": "RULE",
                        "confidence": 1.0,
                        "reason": f"Regra automática ('{rule.pattern}')",
                        "matched_example": rule.raw_example or rule.pattern,
                        "rule_id": rule.id,
                        "normalized_description": clean_desc,
                    }

        # Tier 2: Historical Similarity Matching
        best_prof = None
        best_sim = 0.0
        for prof in self.history_profiles:
            if prof["type"] != tx_type:
                continue
            cat = self.cat_by_id.get(prof["category_id"])
            if not cat:
                continue

            sim = compute_similarity(clean_desc, prof["norm_desc"], amount, prof["avg_amount"])
            # Slight frequency tie-breaker (up to +0.02)
            effective_sim = min(1.0, sim + min(0.02, prof["count"] * 0.004)) if sim >= 0.65 else sim
            if effective_sim > best_sim:
                best_sim = effective_sim
                best_prof = prof

        if best_prof and best_sim >= 0.68:
            cat = self.cat_by_id[best_prof["category_id"]]
            pct = int(round(best_sim * 100))
            return {
                "category_id": cat.id,
                "category_name": cat.name,
                "category_color": cat.color,
                "category_icon": cat.icon,
                "source": "SIMILARITY",
                "confidence": round(best_sim, 2),
                "reason": f"Similar ao histórico: '{best_prof['raw_example']}' ({pct}%)",
                "matched_example": best_prof["raw_example"],
                "rule_id": None,
                "normalized_description": clean_desc,
            }

        # Tier 3: Keyword & Brand Dictionary
        kw_match = self._match_keywords(raw_norm, clean_desc, tx_type)
        if kw_match:
            cat = kw_match["category"]
            return {
                "category_id": cat.id,
                "category_name": cat.name,
                "category_color": cat.color,
                "category_icon": cat.icon,
                "source": kw_match["source"],
                "confidence": kw_match["confidence"],
                "reason": kw_match["reason"],
                "matched_example": kw_match["matched_example"],
                "rule_id": None,
                "normalized_description": clean_desc,
            }

        # Tier 4: Fallback (Uncategorized)
        return self._empty_prediction(clean_desc)

    def _empty_prediction(self, clean_desc: str) -> Dict[str, Any]:
        return {
            "category_id": None,
            "category_name": "Sem categoria",
            "category_color": "#94A3B8",
            "category_icon": "Tag",
            "source": "NONE",
            "confidence": 0.0,
            "reason": "Sem sugestão automática",
            "matched_example": None,
            "rule_id": None,
            "normalized_description": clean_desc,
        }


def assign_similarity_clusters(items: List[Dict[str, Any]], threshold: float = 0.74) -> List[Dict[str, Any]]:
    """
    Groups similar transactions within an imported statement batch so the user can
    categorize one item and apply the choice to all similar items in 1 click.
    """
    clusters: List[Dict[str, Any]] = []  # { key, norm_desc, type, indices }

    for idx, item in enumerate(items):
        clean = item.get("normalized_description") or clean_bank_description(item.get("description", ""))
        item["normalized_description"] = clean
        tx_type = item.get("type", "EXPENSE")

        matched_cluster = None
        for cl in clusters:
            if cl["type"] != tx_type:
                continue
            if compute_similarity(clean, cl["norm_desc"]) >= threshold:
                matched_cluster = cl
                break

        if matched_cluster:
            matched_cluster["indices"].append(idx)
            item["similarity_group"] = matched_cluster["key"]
        else:
            key = f"grp-{len(clusters) + 1}"
            clusters.append({
                "key": key,
                "norm_desc": clean,
                "type": tx_type,
                "indices": [idx]
            })
            item["similarity_group"] = key

    # Annotate each item with how many peers share its cluster
    cluster_sizes = {cl["key"]: len(cl["indices"]) for cl in clusters}
    for item in items:
        grp = item.get("similarity_group")
        item["similar_peers_count"] = max(0, cluster_sizes.get(grp, 1) - 1)

    return items


def find_similar_existing_transactions(
    db: Session,
    description: str,
    tx_type: str,
    exclude_tx_id: Optional[int] = None,
    only_uncategorized: bool = False,
    threshold: float = 0.74
) -> List[Dict[str, Any]]:
    """
    Finds existing transactions in the database that are similar to the given description.
    """
    clean_target = clean_bank_description(description)
    if not clean_target or len(clean_target) < 2:
        return []

    query = db.query(Transaction).filter(Transaction.type == tx_type.upper())
    if exclude_tx_id is not None:
        query = query.filter(Transaction.id != exclude_tx_id)
    if only_uncategorized:
        query = query.filter(Transaction.category_id.is_(None))

    candidates = query.order_by(Transaction.date.desc(), Transaction.id.desc()).limit(1000).all()
    matches = []

    for tx in candidates:
        tx_clean = tx.normalized_description or clean_bank_description(tx.description)
        sim = compute_similarity(clean_target, tx_clean)
        if sim >= threshold:
            matches.append({
                "transaction": tx,
                "similarity": round(sim, 2)
            })

    matches.sort(key=lambda x: (-x["similarity"], x["transaction"].date), reverse=False)
    return matches


def learn_or_update_rule(
    db: Session,
    description: str,
    tx_type: str,
    category_id: int,
    custom_pattern: Optional[str] = None,
    match_type: str = "CONTAINS"
) -> Optional[CategorizationRule]:
    """
    Creates or updates a CategorizationRule from a user categorization decision.
    """
    pattern = clean_bank_description(custom_pattern) if custom_pattern else clean_bank_description(description)
    if not pattern or len(pattern) < 2:
        pattern = normalize_text(custom_pattern or description)
    if not pattern or len(pattern) < 2:
        return None

    tx_type = tx_type.upper()
    existing = (
        db.query(CategorizationRule)
        .filter(
            CategorizationRule.pattern == pattern,
            CategorizationRule.transaction_type == tx_type
        )
        .first()
    )

    if existing:
        existing.category_id = category_id
        existing.raw_example = description[:255]
        existing.match_type = match_type
        existing.is_active = True
        existing.hits_count = (existing.hits_count or 0) + 1
        db.commit()
        db.refresh(existing)
        return existing

    new_rule = CategorizationRule(
        pattern=pattern[:255],
        raw_example=description[:255],
        match_type=match_type,
        transaction_type=tx_type,
        category_id=category_id,
        priority=100,
        hits_count=1,
        is_active=True
    )
    db.add(new_rule)
    db.commit()
    db.refresh(new_rule)
    return new_rule

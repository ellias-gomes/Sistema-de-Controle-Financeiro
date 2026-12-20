import re
import csv
import io
import unicodedata
from datetime import datetime
from typing import List, Dict, Any, Optional
from sqlalchemy.orm import Session
from ..models import Transaction, Category, RecurringItem
from .categorizer import (
    normalize_text,
    clean_bank_description,
    compute_similarity,
    CategorizationEngine,
    assign_similarity_clusters,
    KEYWORD_MAPPINGS,
)
from .recurrences import (
    get_month_occurrences,
    is_auto_generated_recurring_tx,
    match_statement_tx_to_recurring,
)
from .xlsx_parser import is_xlsx_bytes, parse_xlsx_content


def parse_brazilian_number(value_str: str) -> float:
    """Parses numbers in '1.234,56', '1,234.56', '1234.56', with R$, or accounting '(32.99)'."""
    if not value_str:
        return 0.0
    cleaned = (
        str(value_str)
        .strip()
        .replace("R$", "")
        .replace("\u00a0", "")
        .replace(" ", "")
        .replace("Â", "")
    )

    is_negative = False
    if cleaned.startswith("(") and cleaned.endswith(")") and len(cleaned) >= 2:
        is_negative = True
        cleaned = cleaned[1:-1]
    if cleaned.startswith("-"):
        is_negative = True
        cleaned = cleaned[1:]
    elif cleaned.startswith("+"):
        cleaned = cleaned[1:]

    if "," in cleaned and "." in cleaned:
        if cleaned.rfind(".") > cleaned.rfind(","):
            # US / Itaú XLSX format: 1,558.00
            cleaned = cleaned.replace(",", "")
        else:
            # Brazilian format: 1.558,00
            cleaned = cleaned.replace(".", "").replace(",", ".")
    elif "," in cleaned:
        cleaned = cleaned.replace(",", ".")

    try:
        val = float(cleaned)
        return -abs(val) if is_negative else val
    except ValueError:
        return 0.0


def parse_date_str(date_str: str) -> Optional[str]:
    """Parses various date formats to YYYY-MM-DD."""
    if not date_str:
        return None
    cleaned = date_str.strip()

    # YYYYMMDD (typical in OFX DTPOSTED)
    m = re.match(r"^(\d{4})(\d{2})(\d{2})", cleaned)
    if m:
        return f"{m.group(1)}-{m.group(2)}-{m.group(3)}"

    # DD/MM/YYYY or DD-MM-YYYY
    m = re.match(r"^(\d{1,2})[/\-](\d{1,2})[/\-](\d{4})", cleaned)
    if m:
        d, m_val, y = m.group(1).zfill(2), m.group(2).zfill(2), m.group(3)
        return f"{y}-{m_val}-{d}"

    # YYYY/MM/DD or YYYY-MM-DD
    m = re.match(r"^(\d{4})[/\-](\d{1,2})[/\-](\d{1,2})", cleaned)
    if m:
        y, m_val, d = m.group(1), m.group(2).zfill(2), m.group(3).zfill(2)
        return f"{y}-{m_val}-{d}"

    return None


def suggest_category(description: str, tx_type: str, categories: List[Category], db: Optional[Session] = None) -> Optional[Category]:
    """Suggests the best category matching the description and type."""
    if db is not None:
        engine = CategorizationEngine(db)
        pred = engine.predict(description, tx_type)
        if pred["category_id"]:
            return next((c for c in categories if c.id == pred["category_id"]), None)
        return None

    norm_desc = normalize_text(description)
    if not norm_desc:
        return None

    matching_type_cats = [c for c in categories if c.type == tx_type]
    if not matching_type_cats:
        return None

    best_cat = None
    best_score = 0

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
                if re.search(pattern, norm_desc):
                    score = len(kw) + 10
                    if kw in ["uber", "99app", "99pop", "99 corrida", "ifood", "rappi", "drogasil", "netflix", "spotify"]:
                        score += 50
                    if score > best_score:
                        best_score = score
                        best_cat = matched_cat

    if best_cat:
        return best_cat

    for c in matching_type_cats:
        norm_cat_name = normalize_text(c.name)
        words = [w for w in re.split(r"[\s&/\-]+", norm_cat_name) if len(w) >= 4]
        for w in words:
            pattern = rf"(^|[\s\*\-_/.,;:]){re.escape(w)}([\s\*\-_/.,;:]|$)"
            if re.search(pattern, norm_desc):
                score = len(w)
                if score > best_score:
                    best_score = score
                    best_cat = c

    return best_cat


def parse_ofx_content(content: str) -> List[Dict[str, Any]]:
    """Parses OFX text content into raw transaction dictionaries."""
    transactions = []
    pattern = re.compile(r"<STMTTRN>(.*?)(?=(?:<STMTTRN>|</BANKTRANLIST>|\Z))", re.DOTALL | re.IGNORECASE)
    matches = pattern.findall(content)

    for block in matches:
        def get_tag(tag: str) -> str:
            m = re.search(rf"<{tag}>([^<\r\n]+)", block, re.IGNORECASE)
            return m.group(1).strip() if m else ""

        trntype = get_tag("TRNTYPE").upper()
        dtposted = get_tag("DTPOSTED")
        trnamt_raw = get_tag("TRNAMT")
        fitid = get_tag("FITID")
        memo = get_tag("MEMO")
        name = get_tag("NAME")

        desc_parts = [p for p in [name, memo] if p]
        description = " - ".join(desc_parts) if desc_parts else "Transação Bancária"
        description = re.sub(r"\s+", " ", description).strip()

        formatted_date = parse_date_str(dtposted)
        if not formatted_date:
            continue

        amount_val = parse_brazilian_number(trnamt_raw)
        if amount_val < 0 or trntype in ("DEBIT", "PAYMENT", "CHECK"):
            tx_type = "EXPENSE"
            amount = abs(amount_val)
        else:
            tx_type = "INCOME"
            amount = abs(amount_val)

        if amount == 0:
            continue

        norm_d = normalize_text(description)
        transactions.append({
            "fitid": fitid or f"ofx-{formatted_date}-{amount}-{len(transactions)}",
            "external_id": fitid or None,
            "date": formatted_date,
            "description": description,
            "amount": round(amount, 2),
            "type": tx_type,
            "payment_method": "Cartão de Crédito" if "cartao" in norm_d else ("PIX" if "pix" in norm_d else "Outros"),
            "raw_type": trntype
        })

    return transactions


def parse_csv_content(content: str) -> List[Dict[str, Any]]:
    """Parses CSV content with automatic delimiter and column detection."""
    lines = [line.strip() for line in content.splitlines() if line.strip()]
    if not lines:
        return []

    first_few = "\n".join(lines[:5])
    delimiter = ";" if first_few.count(";") > first_few.count(",") else ","

    reader = csv.reader(io.StringIO(content), delimiter=delimiter)
    rows = list(reader)
    if not rows:
        return []

    header_idx = -1
    date_col = -1
    desc_col = -1
    val_col = -1
    type_col = -1

    for idx, row in enumerate(rows[:10]):
        norm_row = [normalize_text(cell) for cell in row]
        d_col = next((i for i, c in enumerate(norm_row) if any(k in c for k in ["data", "date", "dt."])), -1)
        desc_candidates = ["descricao", "historico", "memo", "titulo", "estabelecimento", "detalhe", "description"]
        s_col = next((i for i, c in enumerate(norm_row) if any(k in c for k in desc_candidates)), -1)
        v_col = next((i for i, c in enumerate(norm_row) if any(k in c for k in ["valor", "amount", "montante", "total"]) and "saldo" not in c), -1)
        if v_col == -1:
            v_col = next((i for i, c in enumerate(norm_row) if "valor" in c or "amount" in c), -1)

        if d_col != -1 and s_col != -1 and v_col != -1:
            header_idx = idx
            date_col = d_col
            desc_col = s_col
            val_col = v_col
            type_col = next((i for i, c in enumerate(norm_row) if any(k in c for k in ["tipo", "type", "d/c", "natureza"])), -1)
            break

    if header_idx == -1:
        start_row = 0
        date_col = 0
        desc_col = 1
        val_col = 2
    else:
        start_row = header_idx + 1

    transactions = []
    for row in rows[start_row:]:
        if len(row) <= max(date_col, desc_col, val_col):
            continue

        date_str = parse_date_str(row[date_col])
        if not date_str:
            continue

        description = re.sub(r"\s+", " ", row[desc_col].strip())
        if not description:
            description = "Lançamento Bancário"

        val_str = row[val_col]
        if any(h in normalize_text(val_str) for h in ["valor", "amount"]):
            continue

        amount_num = parse_brazilian_number(val_str)
        if amount_num == 0:
            continue

        is_negative = amount_num < 0 or "-" in val_str
        tx_type = "EXPENSE" if is_negative else "INCOME"

        if type_col != -1 and len(row) > type_col:
            t_cell = normalize_text(row[type_col])
            if any(k in t_cell for k in ["debito", "debit", "d", "saida", "despesa"]):
                tx_type = "EXPENSE"
            elif any(k in t_cell for k in ["credito", "credit", "c", "entrada", "receita"]):
                tx_type = "INCOME"

        amount = abs(amount_num)
        norm_d = normalize_text(description)

        transactions.append({
            "fitid": f"csv-{date_str}-{amount}-{len(transactions)}",
            "external_id": None,
            "date": date_str,
            "description": description,
            "amount": round(amount, 2),
            "type": tx_type,
            "payment_method": "PIX" if "pix" in norm_d else ("Cartão de Crédito" if "cartao" in norm_d else "Outros"),
            "raw_type": tx_type
        })

    return transactions


def is_duplicate_transaction(
    item: Dict[str, Any],
    clean_item_desc: str,
    existing_txs: List[Transaction]
) -> bool:
    """
    Accurate duplicate check:
    1. If external_id (OFX FITID) matches an existing transaction's external_id, it's a duplicate.
    2. Otherwise, requires same date, same amount, same type, AND high normalized similarity (>= 0.85)
       so that two distinct 'PIX ENVIADO ...' on the same day with the same amount are NOT falsely flagged!
    """
    ext_id = item.get("external_id")
    for ex in existing_txs:
        if ext_id and ex.external_id and ext_id == ex.external_id:
            return True
        if ex.date == item["date"] and abs(ex.amount - item["amount"]) < 0.01 and ex.type == item["type"]:
            ex_clean = ex.normalized_description or clean_bank_description(ex.description)
            if clean_item_desc and ex_clean:
                if clean_item_desc == ex_clean or compute_similarity(clean_item_desc, ex_clean) >= 0.85:
                    return True
            else:
                if normalize_text(ex.description) == normalize_text(item["description"]):
                    return True
    return False


def process_statement_file(
    file_bytes: bytes,
    filename: str,
    db: Session,
    return_metadata: bool = False,
):
    """
    Decodes statement file, parses OFX/CSV/XLSX, runs the 4-tier CategorizationEngine,
    reconciles with expected RecurringItems, flags duplicates accurately, and clusters similar items.
    """
    is_xlsx = filename.lower().endswith(".xlsx") or is_xlsx_bytes(file_bytes)
    is_credit_card_invoice = False
    invoice_metadata = None

    if is_xlsx:
        raw_txs, is_credit_card_invoice, invoice_metadata = parse_xlsx_content(
            file_bytes, parse_brazilian_number, parse_date_str
        )
    else:
        content = ""
        for enc in ["utf-8-sig", "utf-8", "latin-1", "iso-8859-1", "cp1252"]:
            try:
                content = file_bytes.decode(enc)
                break
            except UnicodeDecodeError:
                continue

        if not content:
            raise ValueError("Não foi possível decodificar o arquivo. Formato de texto inválido.")

        is_ofx = "<OFX>" in content.upper() or filename.lower().endswith(".ofx")
        raw_txs = parse_ofx_content(content) if is_ofx else parse_csv_content(content)

    if not raw_txs:
        raise ValueError("Nenhuma transação válida encontrada no arquivo. Verifique o formato.")

    # Initialize CategorizationEngine once for the entire batch
    cat_engine = CategorizationEngine(db)
    existing_txs = db.query(Transaction).all()

    # Load active recurring items & occurrences per distinct month in the statement
    # (allow_auto_create=False so parsing a statement never auto-inserts phantom transactions)
    statement_months = sorted({r["date"][:7] for r in raw_txs if r.get("date") and len(r["date"]) >= 7})
    recurring_items = db.query(RecurringItem).filter(RecurringItem.is_active == True).all()
    recurring_by_id = {r.id: r for r in recurring_items}
    existing_tx_by_id = {t.id: t for t in existing_txs}
    auto_placeholder_tx_ids = {t.id for t in existing_txs if is_auto_generated_recurring_tx(t)}
    non_placeholder_existing_txs = [t for t in existing_txs if t.id not in auto_placeholder_tx_ids]

    occurrences_by_month: Dict[str, List[Dict[str, Any]]] = {}
    for m in statement_months:
        occs = get_month_occurrences(db, m, include_paused=False, allow_auto_create=False)
        # Allow real bank statement entries to reconcile and replace auto-generated placeholders
        matchable_occs = []
        for o in occs:
            if o["status"] == "PAID" and o.get("transaction_id") in auto_placeholder_tx_ids:
                occ_copy = dict(o)
                occ_copy["status"] = "UPCOMING"
                matchable_occs.append(occ_copy)
            else:
                matchable_occs.append(o)
        occurrences_by_month[m] = matchable_occs
    used_occurrence_keys = set()

    processed = []
    for item in raw_txs:
        clean_desc = clean_bank_description(item["description"])
        norm_desc = normalize_text(item["description"])

        # 1. Check if it matches an unpaid recurring occurrence in that month
        ym = item["date"][:7]
        month_occs = [
            o for o in occurrences_by_month.get(ym, [])
            if (o["recurring_id"], o["period"]) not in used_occurrence_keys
        ]
        matched_rec = match_statement_tx_to_recurring(
            tx_date=item["date"],
            tx_desc=item["description"],
            tx_amount=item["amount"],
            tx_type=item["type"],
            unpaid_occurrences=month_occs,
            recurring_items_by_id=recurring_by_id
        )

        # 2. Run CategorizationEngine
        pred = cat_engine.predict(item["description"], item["type"], item["amount"])

        # If recurring matched and has a category, recurring takes priority or enriches prediction
        if matched_rec:
            used_occurrence_keys.add((matched_rec["recurring_id"], matched_rec["period"]))
            if matched_rec["category_id"]:
                pred["category_id"] = matched_rec["category_id"]
                pred["category_name"] = matched_rec["category_name"]
                pred["category_color"] = matched_rec["category_color"]
                pred["category_icon"] = matched_rec["category_icon"]
            pred["source"] = "RECURRING"
            pred["confidence"] = 1.0
            pred["reason"] = f"Conciliado com recorrência: {matched_rec['title']}"

        # 3. Accurate duplicate detection (ignore auto-generated recurring placeholders
        #    so real bank entries can cleanly replace them on import)
        is_dup = is_duplicate_transaction(item, clean_desc, non_placeholder_existing_txs)

        processed.append({
            "id": item["fitid"],
            "external_id": item.get("external_id"),
            "date": item["date"],
            "description": item["description"],
            "normalized_description": clean_desc,
            "amount": item["amount"],
            "type": item["type"],
            "sub_type": matched_rec["sub_type"] if matched_rec else ("SALARY" if "salario" in norm_desc else "REGULAR"),
            "payment_method": item["payment_method"],
            "notes": item.get("notes"),
            "category_id": pred["category_id"],
            "category_name": pred["category_name"],
            "category_color": pred["category_color"],
            "category_icon": pred["category_icon"],
            "categorization_source": pred["source"],
            "categorization_confidence": pred["confidence"],
            "categorization_reason": pred["reason"],
            "matched_example": pred["matched_example"],
            "recurring_id": matched_rec["recurring_id"] if matched_rec else None,
            "recurring_period": matched_rec["period"] if matched_rec else None,
            "recurring_title": matched_rec["title"] if matched_rec else None,
            "is_duplicate": is_dup,
            "selected": (not is_dup) and (not is_credit_card_invoice or item["type"] == "EXPENSE"),
        })

    # 4. Group similar items within the batch
    assign_similarity_clusters(processed)

    if return_metadata:
        return {
            "transactions": processed,
            "is_credit_card_invoice": is_credit_card_invoice,
            "invoice_metadata": invoice_metadata,
        }
    return processed

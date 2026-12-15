import io
import re
import zipfile
import xml.etree.ElementTree as ET
from datetime import datetime, timedelta
from typing import Any, Dict, List, Optional, Tuple

from .categorizer import normalize_text


def is_xlsx_bytes(file_bytes: bytes) -> bool:
    return len(file_bytes) >= 4 and file_bytes[:4] == b"PK\x03\x04"


def _col_index_from_ref(cell_ref: str) -> Optional[int]:
    col = 0
    found = False
    for ch in cell_ref:
        if ch.isalpha():
            found = True
            col = col * 26 + (ord(ch.upper()) - ord("A") + 1)
        else:
            break
    return (col - 1) if (found and col > 0) else None


def _strip_ns(tag: str) -> str:
    if "}" in tag:
        return tag.split("}", 1)[1]
    return tag


def _parse_shared_strings(xml_bytes: bytes) -> List[str]:
    strings: List[str] = []
    try:
        root = ET.fromstring(xml_bytes)
    except ET.ParseError:
        return strings

    for si in root:
        if _strip_ns(si.tag) != "si":
            continue
        parts: List[str] = []
        for elem in si.iter():
            if _strip_ns(elem.tag) == "t" and elem.text:
                parts.append(elem.text)
        strings.append("".join(parts))
    return strings


def _parse_sheet_rows(xml_bytes: bytes, shared_strings: List[str]) -> List[List[str]]:
    rows: List[List[str]] = []
    try:
        root = ET.fromstring(xml_bytes)
    except ET.ParseError:
        return rows

    sheet_data = None
    for elem in root:
        if _strip_ns(elem.tag) == "sheetData":
            sheet_data = elem
            break
    if sheet_data is None:
        return rows

    for row_elem in sheet_data:
        if _strip_ns(row_elem.tag) != "row":
            continue
        row_cells: List[str] = []
        next_col = 0

        for c_elem in row_elem:
            if _strip_ns(c_elem.tag) != "c":
                continue
            cell_ref = c_elem.attrib.get("r", "")
            col_idx = _col_index_from_ref(cell_ref)
            if col_idx is None:
                col_idx = next_col
            next_col = col_idx + 1

            cell_type = c_elem.attrib.get("t", "")
            val = ""

            if cell_type == "s":
                v_elem = next((ch for ch in c_elem if _strip_ns(ch.tag) == "v"), None)
                if v_elem is not None and v_elem.text and v_elem.text.strip().isdigit():
                    idx = int(v_elem.text.strip())
                    if 0 <= idx < len(shared_strings):
                        val = shared_strings[idx]
            elif cell_type == "inlineStr":
                parts = [
                    el.text
                    for el in c_elem.iter()
                    if _strip_ns(el.tag) == "t" and el.text
                ]
                val = "".join(parts)
            else:
                v_elem = next((ch for ch in c_elem if _strip_ns(ch.tag) == "v"), None)
                if v_elem is not None and v_elem.text is not None:
                    val = v_elem.text

            if col_idx >= len(row_cells):
                row_cells.extend([""] * (col_idx + 1 - len(row_cells)))
            row_cells[col_idx] = val

        rows.append(row_cells)

    return rows


def _parse_excel_date(cell: str, parse_date_fn) -> Optional[str]:
    trimmed = (cell or "").strip()
    if not trimmed:
        return None
    parsed = parse_date_fn(trimmed)
    if parsed:
        return parsed
    try:
        serial = float(trimmed)
        if 25000.0 <= serial <= 80000.0:
            base = datetime(1899, 12, 30)
            dt = base + timedelta(days=int(serial))
            return dt.strftime("%Y-%m-%d")
    except ValueError:
        pass
    return None


def _should_skip_invoice_row(norm_desc: str) -> bool:
    skip_terms = (
        "valor da fatura anterior",
        "pagamento efetuado",
        "pagamento de fatura",
        "pgto fatura",
        "saldo anterior",
        "total da fatura",
        "subtotal",
        "total lancamentos",
    )
    return any(term in norm_desc for term in skip_terms)


def parse_xlsx_content(
    file_bytes: bytes,
    parse_number_fn,
    parse_date_fn,
) -> Tuple[List[Dict[str, Any]], bool, Optional[Dict[str, Any]]]:
    """
    Parses an Itaú (or generic Brazilian credit card) .xlsx invoice file without external dependencies.
    Returns (raw_transactions, is_credit_card_invoice, invoice_metadata).
    """
    try:
        zf = zipfile.ZipFile(io.BytesIO(file_bytes))
    except zipfile.BadZipFile:
        raise ValueError("Arquivo XLSX inválido ou corrompido.")

    with zf:
        names = zf.namelist()
        shared_strings: List[str] = []
        if "xl/sharedStrings.xml" in names:
            shared_strings = _parse_shared_strings(zf.read("xl/sharedStrings.xml"))

        sheet_name = None
        if "xl/worksheets/sheet1.xml" in names:
            sheet_name = "xl/worksheets/sheet1.xml"
        else:
            candidates = sorted(
                n for n in names if n.startswith("xl/worksheets/sheet") and n.endswith(".xml")
            )
            if candidates:
                sheet_name = candidates[0]

        if not sheet_name:
            raise ValueError("Nenhuma planilha encontrada no arquivo XLSX.")

        rows = _parse_sheet_rows(zf.read(sheet_name), shared_strings)

    if not rows:
        raise ValueError("A planilha XLSX está vazia.")

    # 1. Locate header row
    header_row_idx = None
    date_col = None
    desc_col = None
    amount_col = None
    installment_col = None
    holder_col = None
    card_type_col = None
    card_last4_col = None

    for r_idx, row in enumerate(rows):
        d_col = desc_c = amt_c = inst_c = hold_c = ctype_c = clast_c = None
        for c_idx, cell in enumerate(row):
            norm = normalize_text(cell)
            if not norm:
                continue
            if d_col is None and norm in ("data", "data compra", "data lancamento"):
                d_col = c_idx
            elif desc_c is None and norm in (
                "lancamento",
                "descricao",
                "historico",
                "estabelecimento",
                "title",
            ):
                desc_c = c_idx
            elif amt_c is None and norm in ("valor", "valor r", "amount"):
                amt_c = c_idx
            elif inst_c is None and norm in ("parcelamento", "parcela", "parcelas"):
                inst_c = c_idx
            elif hold_c is None and norm == "titularidade":
                hold_c = c_idx
            elif ctype_c is None and norm in ("tipo do cartao", "tipo cartao"):
                ctype_c = c_idx
            elif clast_c is None and norm in ("numero final", "final cartao"):
                clast_c = c_idx

        if d_col is not None and desc_c is not None and amt_c is not None:
            header_row_idx = r_idx
            date_col = d_col
            desc_col = desc_c
            amount_col = amt_c
            installment_col = inst_c
            holder_col = hold_c
            card_type_col = ctype_c
            card_last4_col = clast_c
            break

    if header_row_idx is None or date_col is None or desc_col is None or amount_col is None:
        raise ValueError(
            "Não foi possível localizar as colunas 'Data', 'Lançamento' e 'Valor' no arquivo XLSX."
        )

    # 2. Extract invoice metadata above the table
    period_label = None
    total_amount = None
    due_date = None
    is_credit_card_invoice = any(
        col is not None for col in (installment_col, card_type_col, card_last4_col, holder_col)
    )

    for r_idx in range(header_row_idx):
        row = rows[r_idx]
        for c_idx, cell in enumerate(row):
            trimmed = (cell or "").strip()
            if not trimmed:
                continue
            norm = normalize_text(trimmed)

            if "fatura" in norm or "demonstrativo de lancamentos" in norm:
                is_credit_card_invoice = True

            if period_label is None and (
                norm.startswith("fatura fechada")
                or norm.startswith("fatura aberta")
                or norm.startswith("fatura -")
            ):
                period_label = trimmed

            if total_amount is None and norm in ("valor total", "total da fatura"):
                if r_idx + 1 < len(rows) and c_idx < len(rows[r_idx + 1]):
                    parsed = parse_number_fn(rows[r_idx + 1][c_idx])
                    if abs(parsed) > 0.005:
                        total_amount = round(abs(parsed), 2)

            if due_date is None and norm in ("vencimento", "data de vencimento"):
                if r_idx + 1 < len(rows) and c_idx < len(rows[r_idx + 1]):
                    parsed_dt = _parse_excel_date(rows[r_idx + 1][c_idx], parse_date_fn)
                    if parsed_dt:
                        due_date = parsed_dt

    # 3. Parse transaction rows
    transactions: List[Dict[str, Any]] = []
    for row in rows[header_row_idx + 1 :]:
        raw_date = row[date_col] if date_col < len(row) else ""
        date_str = _parse_excel_date(raw_date, parse_date_fn)
        if not date_str:
            continue

        raw_desc = (row[desc_col] if desc_col < len(row) else "").strip()
        if not raw_desc:
            continue
        norm_desc = normalize_text(raw_desc)
        if _should_skip_invoice_row(norm_desc):
            continue

        raw_amount_str = row[amount_col] if amount_col < len(row) else ""
        raw_val = parse_number_fn(raw_amount_str)
        if abs(raw_val) < 0.005:
            continue

        description = raw_desc
        if installment_col is not None and installment_col < len(row):
            inst = (row[installment_col] or "").strip()
            norm_inst = normalize_text(inst)
            if inst and inst != "-" and norm_inst != "a vista" and inst not in description:
                description = f"{description} ({inst})"

        note_parts: List[str] = []
        if card_type_col is not None and card_type_col < len(row):
            v = (row[card_type_col] or "").strip()
            if v:
                note_parts.append(v)
        if card_last4_col is not None and card_last4_col < len(row):
            v = (row[card_last4_col] or "").strip()
            if v:
                note_parts.append(f"Final {v}")
        if holder_col is not None and holder_col < len(row):
            v = (row[holder_col] or "").strip()
            if v:
                note_parts.append(v)
        notes = " · ".join(note_parts) if note_parts else None

        if is_credit_card_invoice:
            tx_type = "INCOME" if raw_val < 0 else "EXPENSE"
        else:
            tx_type = "EXPENSE" if raw_val < 0 else "INCOME"

        amount = round(abs(raw_val), 2)
        payment_method = "Cartão de Crédito" if is_credit_card_invoice else "Outros"

        transactions.append(
            {
                "fitid": f"xlsx-{date_str}-{amount:.2f}-{len(transactions)}",
                "external_id": None,
                "date": date_str,
                "description": description,
                "amount": amount,
                "type": tx_type,
                "payment_method": payment_method,
                "notes": notes,
                "raw_type": tx_type,
            }
        )

    due_month = due_date[:7] if (due_date and len(due_date) >= 7) else None
    invoice_metadata = (
        {
            "period_label": period_label,
            "total_amount": total_amount,
            "due_date": due_date,
            "due_month": due_month,
        }
        if is_credit_card_invoice and any((period_label, total_amount, due_date))
        else None
    )

    return transactions, is_credit_card_invoice, invoice_metadata

use std::collections::HashMap;
use std::io::Read;

use chrono::{Duration, NaiveDate};
use flate2::read::DeflateDecoder;

use crate::error::{AppError, AppResult};
use crate::models::InvoiceMetadata;
use crate::services::categorizer::normalize_text;
use crate::services::statement_parser::{
    parse_brazilian_number, parse_date_str, RawStatementTx,
};
use crate::utils::round2;

#[derive(Debug, Clone)]
pub struct XlsxParseResult {
    pub transactions: Vec<RawStatementTx>,
    pub invoice_metadata: Option<InvoiceMetadata>,
    pub is_credit_card_invoice: bool,
}

/// Checks if a byte buffer looks like a ZIP archive (PK\x03\x04) — used to detect `.xlsx`.
pub fn is_xlsx_bytes(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && bytes[0] == 0x50 && bytes[1] == 0x4B && bytes[2] == 0x03 && bytes[3] == 0x04
}

fn read_u16_le(buf: &[u8], offset: usize) -> Option<u16> {
    let slice = buf.get(offset..offset + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(buf: &[u8], offset: usize) -> Option<u32> {
    let slice = buf.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Minimal, zero-extra-dependency ZIP reader supporting Store (0) and Deflate (8).
fn read_zip_entries(bytes: &[u8]) -> AppResult<HashMap<String, Vec<u8>>> {
    if bytes.len() < 22 {
        return Err(AppError::bad_request(
            "Arquivo XLSX inválido ou corrompido.",
        ));
    }

    // Locate End of Central Directory (EOCD) signature: 0x06054b50
    let max_search = bytes.len().min(65535 + 22);
    let search_start = bytes.len() - max_search;
    let mut eocd_pos: Option<usize> = None;
    for i in (search_start..=bytes.len() - 22).rev() {
        if bytes[i..i + 4] == [0x50, 0x4B, 0x05, 0x06] {
            eocd_pos = Some(i);
            break;
        }
    }

    let Some(eocd) = eocd_pos else {
        return Err(AppError::bad_request(
            "Arquivo XLSX inválido (assinatura ZIP não encontrada).",
        ));
    };

    let cd_entries = read_u16_le(bytes, eocd + 10).unwrap_or(0) as usize;
    let cd_size = read_u32_le(bytes, eocd + 12).unwrap_or(0) as usize;
    let cd_offset = read_u32_le(bytes, eocd + 16).unwrap_or(0) as usize;

    if cd_offset + cd_size > bytes.len() {
        return Err(AppError::bad_request(
            "Arquivo XLSX inválido (diretório central fora dos limites).",
        ));
    }

    let mut entries = HashMap::new();
    let mut pos = cd_offset;

    for _ in 0..cd_entries {
        if pos + 46 > bytes.len() || bytes[pos..pos + 4] != [0x50, 0x4B, 0x01, 0x02] {
            break;
        }

        let compression = read_u16_le(bytes, pos + 10).unwrap_or(0);
        let compressed_size = read_u32_le(bytes, pos + 20).unwrap_or(0) as usize;
        let name_len = read_u16_le(bytes, pos + 28).unwrap_or(0) as usize;
        let extra_len = read_u16_le(bytes, pos + 30).unwrap_or(0) as usize;
        let comment_len = read_u16_le(bytes, pos + 32).unwrap_or(0) as usize;
        let local_header_offset = read_u32_le(bytes, pos + 42).unwrap_or(0) as usize;

        let name_start = pos + 46;
        let name_end = name_start + name_len;
        if name_end > bytes.len() {
            break;
        }
        let name = String::from_utf8_lossy(&bytes[name_start..name_end]).to_string();
        pos = name_end + extra_len + comment_len;

        // Only extract XML / rels files we care about
        if !name.ends_with(".xml") && !name.ends_with(".rels") {
            continue;
        }

        if local_header_offset + 30 > bytes.len()
            || bytes[local_header_offset..local_header_offset + 4] != [0x50, 0x4B, 0x03, 0x04]
        {
            continue;
        }

        let lh_name_len = read_u16_le(bytes, local_header_offset + 26).unwrap_or(0) as usize;
        let lh_extra_len = read_u16_le(bytes, local_header_offset + 28).unwrap_or(0) as usize;
        let data_start = local_header_offset + 30 + lh_name_len + lh_extra_len;
        let data_end = data_start + compressed_size;
        if data_end > bytes.len() {
            continue;
        }
        let raw_data = &bytes[data_start..data_end];

        let decoded = match compression {
            0 => raw_data.to_vec(),
            8 => {
                let mut decoder = DeflateDecoder::new(raw_data);
                let mut out = Vec::new();
                if decoder.read_to_end(&mut out).is_err() {
                    continue;
                }
                out
            }
            _ => continue,
        };

        entries.insert(name, decoded);
    }

    Ok(entries)
}

fn unescape_xml(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut chars = input.char_indices().peekable();

    while let Some((i, ch)) = chars.next() {
        if ch == '&' {
            if let Some(semi_rel) = input[i..].find(';') {
                let entity = &input[i + 1..i + semi_rel];
                let replacement = match entity {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                        u32::from_str_radix(&entity[2..], 16)
                            .ok()
                            .and_then(char::from_u32)
                    }
                    _ if entity.starts_with('#') => {
                        entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                    }
                    _ => None,
                };
                if let Some(c) = replacement {
                    out.push(c);
                    let target_end = i + semi_rel;
                    while let Some(&(next_i, _)) = chars.peek() {
                        chars.next();
                        if next_i == target_end {
                            break;
                        }
                    }
                    continue;
                }
            }
        }
        out.push(ch);
    }

    out
}

/// Extracts an attribute value from an XML opening tag slice (e.g. `r="B12"` -> `"B12"`).
fn extract_xml_attr<'a>(tag: &'a str, attr_name: &str) -> Option<&'a str> {
    let double_pat = format!("{}=\"", attr_name);
    if let Some(idx) = tag.find(&double_pat) {
        // Ensure boundary before attribute name
        if idx == 0 || tag.as_bytes()[idx - 1].is_ascii_whitespace() {
            let start = idx + double_pat.len();
            if let Some(end) = tag[start..].find('"') {
                return Some(&tag[start..start + end]);
            }
        }
    }
    let single_pat = format!("{}='", attr_name);
    if let Some(idx) = tag.find(&single_pat) {
        if idx == 0 || tag.as_bytes()[idx - 1].is_ascii_whitespace() {
            let start = idx + single_pat.len();
            if let Some(end) = tag[start..].find('\'') {
                return Some(&tag[start..start + end]);
            }
        }
    }
    None
}

/// Concatenates all `<t ...>...</t>` text nodes inside an XML snippet (used for `<si>` and `<is>`).
fn extract_all_t_text(xml: &str) -> String {
    let mut out = String::new();
    let mut pos = 0;
    while let Some(rel) = xml[pos..].find("<t") {
        let tag_start = pos + rel;
        let after_t = xml.as_bytes().get(tag_start + 2).copied().unwrap_or(0);
        if after_t != b'>' && after_t != b' ' && after_t != b'/' {
            pos = tag_start + 2;
            continue;
        }
        let Some(tag_end_rel) = xml[tag_start..].find('>') else {
            break;
        };
        let tag_end = tag_start + tag_end_rel;
        if xml.as_bytes()[tag_end - 1] == b'/' {
            pos = tag_end + 1;
            continue;
        }
        let content_start = tag_end + 1;
        if let Some(close_rel) = xml[content_start..].find("</t>") {
            out.push_str(&unescape_xml(&xml[content_start..content_start + close_rel]));
            pos = content_start + close_rel + 4;
        } else {
            break;
        }
    }
    out
}

fn parse_shared_strings(xml: &str) -> Vec<String> {
    let mut strings = Vec::new();
    let mut pos = 0;
    while let Some(rel) = xml[pos..].find("<si") {
        let start = pos + rel;
        let after = xml.as_bytes().get(start + 3).copied().unwrap_or(0);
        if after != b'>' && after != b' ' && after != b'/' {
            pos = start + 3;
            continue;
        }
        let Some(open_end_rel) = xml[start..].find('>') else {
            break;
        };
        let open_end = start + open_end_rel;
        if xml.as_bytes()[open_end - 1] == b'/' {
            strings.push(String::new());
            pos = open_end + 1;
            continue;
        }
        let body_start = open_end + 1;
        if let Some(close_rel) = xml[body_start..].find("</si>") {
            let body = &xml[body_start..body_start + close_rel];
            strings.push(extract_all_t_text(body));
            pos = body_start + close_rel + 5;
        } else {
            break;
        }
    }
    strings
}

/// Converts Excel column letters from a cell reference (e.g. `"B12"` -> `1`, `"AA5"` -> `26`).
fn col_index_from_ref(cell_ref: &str) -> Option<usize> {
    let mut col = 0usize;
    let mut found = false;
    for b in cell_ref.bytes() {
        if b.is_ascii_alphabetic() {
            found = true;
            col = col * 26 + ((b.to_ascii_uppercase() - b'A') as usize + 1);
        } else {
            break;
        }
    }
    if found && col > 0 {
        Some(col - 1)
    } else {
        None
    }
}

fn extract_v_text(cell_body: &str) -> Option<String> {
    let start_rel = cell_body.find("<v")?;
    let after = cell_body.as_bytes().get(start_rel + 2).copied().unwrap_or(0);
    if after != b'>' && after != b' ' {
        return None;
    }
    let open_end = start_rel + cell_body[start_rel..].find('>')?;
    let content_start = open_end + 1;
    let close_rel = cell_body[content_start..].find("</v>")?;
    Some(unescape_xml(&cell_body[content_start..content_start + close_rel]))
}

fn parse_sheet_rows(sheet_xml: &str, shared_strings: &[String]) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut pos = 0;

    while let Some(rel) = sheet_xml[pos..].find("<row") {
        let row_start = pos + rel;
        let after = sheet_xml.as_bytes().get(row_start + 4).copied().unwrap_or(0);
        if after != b'>' && after != b' ' && after != b'/' {
            pos = row_start + 4;
            continue;
        }
        let Some(open_end_rel) = sheet_xml[row_start..].find('>') else {
            break;
        };
        let open_end = row_start + open_end_rel;
        if sheet_xml.as_bytes()[open_end - 1] == b'/' {
            rows.push(Vec::new());
            pos = open_end + 1;
            continue;
        }
        let body_start = open_end + 1;
        let Some(close_rel) = sheet_xml[body_start..].find("</row>") else {
            break;
        };
        let row_body = &sheet_xml[body_start..body_start + close_rel];
        pos = body_start + close_rel + 6;

        let mut row_cells: Vec<String> = Vec::new();
        let mut c_pos = 0;
        let mut next_col = 0usize;

        while let Some(c_rel) = row_body[c_pos..].find("<c") {
            let c_start = c_pos + c_rel;
            let c_after = row_body.as_bytes().get(c_start + 2).copied().unwrap_or(0);
            if c_after != b'>' && c_after != b' ' && c_after != b'/' {
                c_pos = c_start + 2;
                continue;
            }
            let Some(c_open_end_rel) = row_body[c_start..].find('>') else {
                break;
            };
            let c_open_end = c_start + c_open_end_rel;
            let open_tag = &row_body[c_start..=c_open_end];
            let self_closing = row_body.as_bytes()[c_open_end - 1] == b'/';

            let col_idx = extract_xml_attr(open_tag, "r")
                .and_then(col_index_from_ref)
                .unwrap_or(next_col);
            next_col = col_idx + 1;

            let cell_type = extract_xml_attr(open_tag, "t").unwrap_or("");

            let cell_body = if self_closing {
                c_pos = c_open_end + 1;
                ""
            } else {
                let cb_start = c_open_end + 1;
                if let Some(c_close_rel) = row_body[cb_start..].find("</c>") {
                    c_pos = cb_start + c_close_rel + 4;
                    &row_body[cb_start..cb_start + c_close_rel]
                } else {
                    c_pos = row_body.len();
                    ""
                }
            };

            let value = if cell_body.is_empty() {
                String::new()
            } else if cell_type == "s" {
                extract_v_text(cell_body)
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .and_then(|idx| shared_strings.get(idx))
                    .cloned()
                    .unwrap_or_default()
            } else if cell_type == "inlineStr" {
                extract_all_t_text(cell_body)
            } else {
                extract_v_text(cell_body).unwrap_or_default()
            };

            if col_idx >= row_cells.len() {
                row_cells.resize(col_idx + 1, String::new());
            }
            row_cells[col_idx] = value;
        }

        rows.push(row_cells);
    }

    rows
}

/// Parses an Excel serial date (days since 1899-12-30) or standard string date to `YYYY-MM-DD`.
fn parse_excel_date(cell: &str) -> Option<String> {
    let trimmed = cell.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(d) = parse_date_str(trimmed) {
        return Some(d);
    }
    if let Ok(serial) = trimmed.parse::<f64>() {
        if (25000.0..=80000.0).contains(&serial) {
            let base = NaiveDate::from_ymd_opt(1899, 12, 30)?;
            let dt = base + Duration::days(serial.floor() as i64);
            return Some(dt.format("%Y-%m-%d").to_string());
        }
    }
    None
}

fn should_skip_invoice_row(norm_desc: &str) -> bool {
    let skip_terms = [
        "valor da fatura anterior",
        "pagamento efetuado",
        "pagamento de fatura",
        "pgto fatura",
        "saldo anterior",
        "total da fatura",
        "subtotal",
        "total lancamentos",
    ];
    skip_terms.iter().any(|t| norm_desc.contains(t))
}

fn find_first_worksheet(entries: &HashMap<String, Vec<u8>>) -> Option<String> {
    if let Some(bytes) = entries.get("xl/worksheets/sheet1.xml") {
        return Some(String::from_utf8_lossy(bytes).into_owned());
    }
    let mut keys: Vec<&String> = entries
        .keys()
        .filter(|k| k.starts_with("xl/worksheets/sheet") && k.ends_with(".xml"))
        .collect();
    keys.sort();
    keys.first()
        .and_then(|k| entries.get(*k))
        .map(|b| String::from_utf8_lossy(b).into_owned())
}

pub fn parse_xlsx_content(file_bytes: &[u8]) -> AppResult<XlsxParseResult> {
    let entries = read_zip_entries(file_bytes)?;

    let shared_strings = entries
        .get("xl/sharedStrings.xml")
        .map(|b| parse_shared_strings(&String::from_utf8_lossy(b)))
        .unwrap_or_default();

    let Some(sheet_xml) = find_first_worksheet(&entries) else {
        return Err(AppError::bad_request(
            "Nenhuma planilha encontrada no arquivo XLSX.",
        ));
    };

    let rows = parse_sheet_rows(&sheet_xml, &shared_strings);
    if rows.is_empty() {
        return Err(AppError::bad_request("A planilha XLSX está vazia."));
    }

    // 1. Find table header row (Data | Lançamento | ... | Valor)
    let mut header_row_idx: Option<usize> = None;
    let mut date_col: Option<usize> = None;
    let mut desc_col: Option<usize> = None;
    let mut amount_col: Option<usize> = None;
    let mut installment_col: Option<usize> = None;
    let mut holder_col: Option<usize> = None;
    let mut card_type_col: Option<usize> = None;
    let mut card_last4_col: Option<usize> = None;

    for (r_idx, row) in rows.iter().enumerate() {
        let mut d_col = None;
        let mut desc_c = None;
        let mut amt_c = None;
        let mut inst_c = None;
        let mut hold_c = None;
        let mut ctype_c = None;
        let mut clast_c = None;

        for (c_idx, cell) in row.iter().enumerate() {
            let norm = normalize_text(cell);
            if norm.is_empty() {
                continue;
            }
            if d_col.is_none() && (norm == "data" || norm == "data compra" || norm == "data lancamento") {
                d_col = Some(c_idx);
            } else if desc_c.is_none()
                && (norm == "lancamento"
                    || norm == "descricao"
                    || norm == "historico"
                    || norm == "estabelecimento"
                    || norm == "title")
            {
                desc_c = Some(c_idx);
            } else if amt_c.is_none() && (norm == "valor" || norm == "valor r" || norm == "amount") {
                amt_c = Some(c_idx);
            } else if inst_c.is_none() && (norm == "parcelamento" || norm == "parcela" || norm == "parcelas") {
                inst_c = Some(c_idx);
            } else if hold_c.is_none() && norm == "titularidade" {
                hold_c = Some(c_idx);
            } else if ctype_c.is_none() && (norm == "tipo do cartao" || norm == "tipo cartao") {
                ctype_c = Some(c_idx);
            } else if clast_c.is_none() && (norm == "numero final" || norm == "final cartao") {
                clast_c = Some(c_idx);
            }
        }

        if d_col.is_some() && desc_c.is_some() && amt_c.is_some() {
            header_row_idx = Some(r_idx);
            date_col = d_col;
            desc_col = desc_c;
            amount_col = amt_c;
            installment_col = inst_c;
            holder_col = hold_c;
            card_type_col = ctype_c;
            card_last4_col = clast_c;
            break;
        }
    }

    let (Some(hdr_idx), Some(d_col), Some(desc_c), Some(amt_c)) =
        (header_row_idx, date_col, desc_col, amount_col)
    else {
        return Err(AppError::bad_request(
            "Não foi possível localizar as colunas 'Data', 'Lançamento' e 'Valor' no arquivo XLSX.",
        ));
    };

    // 2. Extract invoice metadata from rows above the table header
    let mut period_label: Option<String> = None;
    let mut total_amount: Option<f64> = None;
    let mut due_date: Option<String> = None;
    let mut is_credit_card_invoice = installment_col.is_some()
        || card_type_col.is_some()
        || card_last4_col.is_some()
        || holder_col.is_some();

    for r_idx in 0..hdr_idx {
        let row = &rows[r_idx];
        for (c_idx, cell) in row.iter().enumerate() {
            let trimmed = cell.trim();
            if trimmed.is_empty() {
                continue;
            }
            let norm = normalize_text(trimmed);

            if norm.contains("fatura") || norm.contains("demonstrativo de lancamentos") {
                is_credit_card_invoice = true;
            }

            if period_label.is_none()
                && (norm.starts_with("fatura fechada")
                    || norm.starts_with("fatura aberta")
                    || norm.starts_with("fatura -"))
            {
                period_label = Some(trimmed.to_string());
            }

            if total_amount.is_none() && (norm == "valor total" || norm == "total da fatura") {
                // Value is typically in the row below at the same column
                if let Some(next_row) = rows.get(r_idx + 1) {
                    if let Some(val_cell) = next_row.get(c_idx) {
                        let parsed = parse_brazilian_number(val_cell);
                        if parsed.abs() > 0.005 {
                            total_amount = Some(round2(parsed.abs()));
                        }
                    }
                }
            }

            if due_date.is_none() && (norm == "vencimento" || norm == "data de vencimento") {
                if let Some(next_row) = rows.get(r_idx + 1) {
                    if let Some(date_cell) = next_row.get(c_idx) {
                        if let Some(parsed_date) = parse_excel_date(date_cell) {
                            due_date = Some(parsed_date);
                        }
                    }
                }
            }
        }
    }

    // 3. Parse transaction rows
    let mut transactions = Vec::new();

    for row in rows.iter().skip(hdr_idx + 1) {
        let raw_date = row.get(d_col).map(|s| s.as_str()).unwrap_or("");
        let Some(date_str) = parse_excel_date(raw_date) else {
            continue;
        };

        let raw_desc = row.get(desc_c).map(|s| s.trim()).unwrap_or("");
        if raw_desc.is_empty() {
            continue;
        }
        let norm_desc = normalize_text(raw_desc);
        if should_skip_invoice_row(&norm_desc) {
            continue;
        }

        let raw_amount_str = row.get(amt_c).map(|s| s.as_str()).unwrap_or("");
        let raw_val = parse_brazilian_number(raw_amount_str);
        if raw_val.abs() < 0.005 {
            continue;
        }

        // Append installment info if present
        let mut description = raw_desc.to_string();
        if let Some(ic) = installment_col {
            if let Some(inst) = row.get(ic).map(|s| s.trim()) {
                let norm_inst = normalize_text(inst);
                if !inst.is_empty()
                    && inst != "-"
                    && norm_inst != "a vista"
                    && !description.contains(inst)
                {
                    description = format!("{} ({})", description, inst);
                }
            }
        }

        // Build card detail notes
        let mut note_parts: Vec<String> = Vec::new();
        if let Some(ctc) = card_type_col {
            if let Some(v) = row.get(ctc).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                note_parts.push(v.to_string());
            }
        }
        if let Some(clc) = card_last4_col {
            if let Some(v) = row.get(clc).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                note_parts.push(format!("Final {}", v));
            }
        }
        if let Some(hc) = holder_col {
            if let Some(v) = row.get(hc).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                note_parts.push(v.to_string());
            }
        }
        let notes = if note_parts.is_empty() {
            None
        } else {
            Some(note_parts.join(" · "))
        };

        // On credit card invoices, positive amounts are expenses (purchases), negative are refunds/credits.
        let tx_type = if is_credit_card_invoice {
            if raw_val < 0.0 {
                "INCOME".to_string()
            } else {
                "EXPENSE".to_string()
            }
        } else if raw_val < 0.0 {
            "EXPENSE".to_string()
        } else {
            "INCOME".to_string()
        };

        let amount = round2(raw_val.abs());
        let payment_method = if is_credit_card_invoice {
            "Cartão de Crédito".to_string()
        } else {
            "Outros".to_string()
        };

        let fitid = format!("xlsx-{}-{:.2}-{}", date_str, amount, transactions.len());

        transactions.push(RawStatementTx {
            fitid,
            external_id: None,
            date: date_str,
            description,
            amount,
            tx_type,
            payment_method,
            notes,
        });
    }

    let due_month = due_date
        .as_ref()
        .filter(|d| d.len() >= 7)
        .map(|d| d[..7].to_string());

    let invoice_metadata = if is_credit_card_invoice
        && (period_label.is_some() || total_amount.is_some() || due_date.is_some())
    {
        Some(InvoiceMetadata {
            period_label,
            total_amount,
            due_date,
            due_month,
        })
    } else {
        None
    };

    Ok(XlsxParseResult {
        transactions,
        invoice_metadata,
        is_credit_card_invoice,
    })
}

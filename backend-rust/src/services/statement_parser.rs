use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::LazyLock;

use encoding_rs::WINDOWS_1252;
use regex::Regex;
use rusqlite::Connection;

use crate::db::{load_category_map, map_recurring_item, map_transaction, REC_COLS, TX_COLS};
use crate::error::{AppError, AppResult};
use crate::models::{
    InvoiceMetadata, ParsedStatementTransaction, RecurringItemOut, RecurringOccurrenceOut,
    Transaction,
};
use crate::services::categorizer::{
    assign_similarity_clusters, clean_bank_description, compute_similarity, normalize_text,
    CategorizationEngine,
};
use crate::services::recurrences::{
    get_month_occurrences_with_options, is_auto_generated_recurring_tx,
    match_statement_tx_to_recurring,
};
use crate::services::xlsx_parser::{is_xlsx_bytes, parse_xlsx_content};
use crate::utils::round2;

static DATE_YYYYMMDD_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d{4})(\d{2})(\d{2})").unwrap());
static DATE_DMY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d{1,2})[/\-](\d{1,2})[/\-](\d{4})").unwrap());
static DATE_YMD_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d{4})[/\-](\d{1,2})[/\-](\d{1,2})").unwrap());
static WHITESPACE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());

#[derive(Debug, Clone)]
pub struct RawStatementTx {
    pub fitid: String,
    pub external_id: Option<String>,
    pub date: String,
    pub description: String,
    pub amount: f64,
    pub tx_type: String,
    pub payment_method: String,
    pub notes: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ProcessedStatementResult {
    pub transactions: Vec<ParsedStatementTransaction>,
    pub is_credit_card_invoice: bool,
    pub invoice_metadata: Option<InvoiceMetadata>,
}

/// Parses numbers in `'1.234,56'`, `'1,234.56'`, `'1234.56'`, with `'R$'`, or accounting `'(32.99)'`.
pub fn parse_brazilian_number(value_str: &str) -> f64 {
    if value_str.is_empty() {
        return 0.0;
    }
    let mut cleaned = value_str
        .trim()
        .replace("R$", "")
        .replace('\u{00a0}', "")
        .replace(' ', "")
        .replace('Â', "");

    let mut is_negative = false;
    if cleaned.starts_with('(') && cleaned.ends_with(')') && cleaned.len() >= 2 {
        is_negative = true;
        cleaned = cleaned[1..cleaned.len() - 1].to_string();
    }
    if let Some(rest) = cleaned.strip_prefix('-') {
        is_negative = true;
        cleaned = rest.to_string();
    } else if let Some(rest) = cleaned.strip_prefix('+') {
        cleaned = rest.to_string();
    }

    if let (Some(last_comma), Some(last_dot)) = (cleaned.rfind(','), cleaned.rfind('.')) {
        if last_dot > last_comma {
            // US / Itaú XLSX format: 1,558.00
            cleaned = cleaned.replace(',', "");
        } else {
            // Brazilian format: 1.558,00
            cleaned = cleaned.replace('.', "").replace(',', ".");
        }
    } else if cleaned.contains(',') {
        cleaned = cleaned.replace(',', ".");
    }

    let val = cleaned.parse::<f64>().unwrap_or(0.0);
    if is_negative {
        -val.abs()
    } else {
        val
    }
}

/// Parses `YYYYMMDD...`, `DD/MM/YYYY`, `DD-MM-YYYY`, `YYYY/MM/DD`, or `YYYY-MM-DD` to `YYYY-MM-DD`.
pub fn parse_date_str(date_str: &str) -> Option<String> {
    let cleaned = date_str.trim();
    if cleaned.is_empty() {
        return None;
    }

    if let Some(caps) = DATE_YYYYMMDD_RE.captures(cleaned) {
        return Some(format!("{}-{}-{}", &caps[1], &caps[2], &caps[3]));
    }
    if let Some(caps) = DATE_DMY_RE.captures(cleaned) {
        let d: u32 = caps[1].parse().ok()?;
        let m: u32 = caps[2].parse().ok()?;
        let y = &caps[3];
        return Some(format!("{}-{:02}-{:02}", y, m, d));
    }
    if let Some(caps) = DATE_YMD_RE.captures(cleaned) {
        let y = &caps[1];
        let m: u32 = caps[2].parse().ok()?;
        let d: u32 = caps[3].parse().ok()?;
        return Some(format!("{}-{:02}-{:02}", y, m, d));
    }

    None
}

fn extract_ofx_tag(block: &str, block_upper: &str, tag_upper: &str) -> String {
    let needle = format!("<{}>", tag_upper);
    let Some(pos) = block_upper.find(&needle) else {
        return String::new();
    };
    let start = pos + needle.len();
    let rest = &block[start..];
    let end = rest
        .find(|c| matches!(c, '<' | '\r' | '\n'))
        .unwrap_or(rest.len());
    rest[..end].trim().to_string()
}

pub fn parse_ofx_content(content: &str) -> Vec<RawStatementTx> {
    let mut transactions = Vec::new();
    let upper = content.to_ascii_uppercase();

    let open_tag = "<STMTTRN>";
    let mut search_pos = 0usize;

    while let Some(rel_start) = upper[search_pos..].find(open_tag) {
        let block_start = search_pos + rel_start + open_tag.len();
        let remaining_upper = &upper[block_start..];

        // Find earliest terminator: next <STMTTRN>, </STMTTRN>, or </BANKTRANLIST>
        let next_open = remaining_upper.find("<STMTTRN>");
        let close_trn = remaining_upper.find("</STMTTRN>");
        let close_list = remaining_upper.find("</BANKTRANLIST>");
        let block_len = [next_open, close_trn, close_list]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(remaining_upper.len());

        let block = &content[block_start..block_start + block_len];
        let block_upper = &upper[block_start..block_start + block_len];
        search_pos = block_start + block_len;

        let trntype = extract_ofx_tag(block, block_upper, "TRNTYPE").to_uppercase();
        let dtposted = extract_ofx_tag(block, block_upper, "DTPOSTED");
        let trnamt_raw = extract_ofx_tag(block, block_upper, "TRNAMT");
        let fitid = extract_ofx_tag(block, block_upper, "FITID");
        let memo = extract_ofx_tag(block, block_upper, "MEMO");
        let name = extract_ofx_tag(block, block_upper, "NAME");

        let desc_parts: Vec<&str> = [name.as_str(), memo.as_str()]
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect();
        let raw_desc = if desc_parts.is_empty() {
            "Transação Bancária".to_string()
        } else {
            desc_parts.join(" - ")
        };
        let description = WHITESPACE_RE.replace_all(&raw_desc, " ").trim().to_string();

        let Some(formatted_date) = parse_date_str(&dtposted) else {
            continue;
        };

        let amount_val = parse_brazilian_number(&trnamt_raw);
        let tx_type = if amount_val < 0.0 || matches!(trntype.as_str(), "DEBIT" | "PAYMENT" | "CHECK")
        {
            "EXPENSE"
        } else {
            "INCOME"
        };
        let amount = amount_val.abs();
        if amount == 0.0 {
            continue;
        }

        let norm_d = normalize_text(&description);
        let payment_method = if norm_d.contains("cartao") {
            "Cartão de Crédito"
        } else if norm_d.contains("pix") {
            "PIX"
        } else {
            "Outros"
        };

        let external_id = if fitid.is_empty() { None } else { Some(fitid.clone()) };
        let final_fitid = if fitid.is_empty() {
            format!("ofx-{}-{}-{}", formatted_date, amount, transactions.len())
        } else {
            fitid
        };

        transactions.push(RawStatementTx {
            fitid: final_fitid,
            external_id,
            date: formatted_date,
            description,
            amount: round2(amount),
            tx_type: tx_type.to_string(),
            payment_method: payment_method.to_string(),
            notes: None,
        });
    }

    transactions
}

pub fn parse_csv_content(content: &str) -> Vec<RawStatementTx> {
    let non_empty: Vec<&str> = content
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if non_empty.is_empty() {
        return Vec::new();
    }

    let first_few = non_empty[..non_empty.len().min(5)].join("\n");
    let semi_count = first_few.bytes().filter(|&b| b == b';').count();
    let comma_count = first_few.bytes().filter(|&b| b == b',').count();
    let delimiter = if semi_count > comma_count { b';' } else { b',' };

    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(content.as_bytes());

    let mut rows: Vec<Vec<String>> = Vec::new();
    for rec in rdr.records().flatten() {
        rows.push(rec.iter().map(|s| s.to_string()).collect());
    }
    if rows.is_empty() {
        return Vec::new();
    }

    let mut header_idx: Option<usize> = None;
    let mut date_col = 0usize;
    let mut desc_col = 1usize;
    let mut val_col = 2usize;
    let mut type_col: Option<usize> = None;

    const DATE_KEYS: &[&str] = &["data", "date", "dt."];
    const DESC_KEYS: &[&str] = &[
        "descricao",
        "historico",
        "memo",
        "titulo",
        "estabelecimento",
        "detalhe",
        "description",
    ];
    const VAL_KEYS: &[&str] = &["valor", "amount", "montante", "total"];
    const TYPE_KEYS: &[&str] = &["tipo", "type", "d/c", "natureza"];

    for (idx, row) in rows.iter().take(10).enumerate() {
        let norm_row: Vec<String> = row.iter().map(|c| normalize_text(c)).collect();
        let d_col = norm_row
            .iter()
            .position(|c| DATE_KEYS.iter().any(|k| c.contains(k)));
        let s_col = norm_row
            .iter()
            .position(|c| DESC_KEYS.iter().any(|k| c.contains(k)));
        let v_col = norm_row
            .iter()
            .position(|c| VAL_KEYS.iter().any(|k| c.contains(k)) && !c.contains("saldo"))
            .or_else(|| {
                norm_row
                    .iter()
                    .position(|c| c.contains("valor") || c.contains("amount"))
            });

        if let (Some(dc), Some(sc), Some(vc)) = (d_col, s_col, v_col) {
            header_idx = Some(idx);
            date_col = dc;
            desc_col = sc;
            val_col = vc;
            type_col = norm_row
                .iter()
                .position(|c| TYPE_KEYS.iter().any(|k| c.contains(k)));
            break;
        }
    }

    let start_row = header_idx.map(|i| i + 1).unwrap_or(0);
    let min_cols = date_col.max(desc_col).max(val_col);

    let mut transactions = Vec::new();
    for row in rows.iter().skip(start_row) {
        if row.len() <= min_cols {
            continue;
        }
        let Some(date_str) = parse_date_str(&row[date_col]) else {
            continue;
        };

        let mut description = WHITESPACE_RE
            .replace_all(row[desc_col].trim(), " ")
            .trim()
            .to_string();
        if description.is_empty() {
            description = "Lançamento Bancário".to_string();
        }

        let val_str = &row[val_col];
        let val_norm = normalize_text(val_str);
        if val_norm.contains("valor") || val_norm.contains("amount") {
            continue;
        }

        let amount_num = parse_brazilian_number(val_str);
        if amount_num == 0.0 {
            continue;
        }

        let is_negative = amount_num < 0.0 || val_str.contains('-');
        let mut tx_type = if is_negative { "EXPENSE" } else { "INCOME" };

        if let Some(tc) = type_col
            && row.len() > tc
        {
            let t_cell = normalize_text(&row[tc]);
            if ["debito", "debit", "d", "saida", "despesa"]
                .iter()
                .any(|k| t_cell.contains(k))
            {
                tx_type = "EXPENSE";
            } else if ["credito", "credit", "c", "entrada", "receita"]
                .iter()
                .any(|k| t_cell.contains(k))
            {
                tx_type = "INCOME";
            }
        }

        let amount = amount_num.abs();
        let norm_d = normalize_text(&description);
        let payment_method = if norm_d.contains("pix") {
            "PIX"
        } else if norm_d.contains("cartao") {
            "Cartão de Crédito"
        } else {
            "Outros"
        };

        transactions.push(RawStatementTx {
            fitid: format!("csv-{}-{}-{}", date_str, amount, transactions.len()),
            external_id: None,
            date: date_str,
            description,
            amount: round2(amount),
            tx_type: tx_type.to_string(),
            payment_method: payment_method.to_string(),
            notes: None,
        });
    }

    transactions
}

pub fn is_duplicate_transaction(
    item: &RawStatementTx,
    clean_item_desc: &str,
    existing_txs: &[Transaction],
) -> bool {
    for ex in existing_txs {
        if let (Some(ext_id), Some(ex_ext_id)) = (&item.external_id, &ex.external_id)
            && !ext_id.is_empty()
            && ext_id == ex_ext_id
        {
            return true;
        }
        if ex.date == item.date
            && (ex.amount - item.amount).abs() < 0.01
            && ex.tx_type == item.tx_type
        {
            let ex_clean = match &ex.normalized_description {
                Some(n) if !n.is_empty() => n.clone(),
                _ => clean_bank_description(&ex.description),
            };
            if !clean_item_desc.is_empty() && !ex_clean.is_empty() {
                if clean_item_desc == ex_clean
                    || compute_similarity(clean_item_desc, &ex_clean, None, None) >= 0.85
                {
                    return true;
                }
            } else if normalize_text(&ex.description) == normalize_text(&item.description) {
                return true;
            }
        }
    }
    false
}

fn decode_statement_bytes(file_bytes: &[u8]) -> AppResult<String> {
    // Strip UTF-8 BOM if present
    let stripped = file_bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(file_bytes);
    if let Ok(s) = std::str::from_utf8(stripped) {
        if !s.is_empty() {
            return Ok(s.to_string());
        }
    }
    // Fallback to Windows-1252 / ISO-8859-1 / Latin-1
    let (decoded, _, _) = WINDOWS_1252.decode(stripped);
    if decoded.is_empty() {
        return Err(AppError::bad_request(
            "Não foi possível decodificar o arquivo. Formato de texto inválido.",
        ));
    }
    Ok(decoded.into_owned())
}

pub fn process_statement_file(
    file_bytes: &[u8],
    filename: &str,
    conn: &Connection,
) -> AppResult<ProcessedStatementResult> {
    let lower_name = filename.to_ascii_lowercase();
    let is_xlsx = lower_name.ends_with(".xlsx") || is_xlsx_bytes(file_bytes);

    let (raw_txs, is_credit_card_invoice, invoice_metadata) = if is_xlsx {
        let parsed = parse_xlsx_content(file_bytes)?;
        (
            parsed.transactions,
            parsed.is_credit_card_invoice,
            parsed.invoice_metadata,
        )
    } else {
        let content = decode_statement_bytes(file_bytes)?;
        let is_ofx = content.to_ascii_uppercase().contains("<OFX>") || lower_name.ends_with(".ofx");
        let txs = if is_ofx {
            parse_ofx_content(&content)
        } else {
            parse_csv_content(&content)
        };
        (txs, false, None)
    };

    if raw_txs.is_empty() {
        return Err(AppError::bad_request(
            "Nenhuma transação válida encontrada no arquivo. Verifique o formato.",
        ));
    }

    let cat_engine = CategorizationEngine::new(conn)?;
    let cat_map = load_category_map(conn)?;

    let mut existing_txs = Vec::new();
    {
        let mut stmt = conn.prepare_cached(&format!("SELECT {} FROM transactions", TX_COLS))?;
        let rows = stmt.query_map([], |r| map_transaction(r, &cat_map))?;
        for r in rows {
            existing_txs.push(r?);
        }
    }

    let statement_months: BTreeSet<String> = raw_txs
        .iter()
        .filter(|r| r.date.len() >= 7)
        .map(|r| r.date[..7].to_string())
        .collect();

    let mut recurring_by_id: HashMap<i64, RecurringItemOut> = HashMap::new();
    {
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT {} FROM recurring_items WHERE is_active = 1",
            REC_COLS
        ))?;
        let rows = stmt.query_map([], |r| map_recurring_item(r, &cat_map))?;
        for r in rows {
            let item = r?;
            recurring_by_id.insert(item.id, item);
        }
    }

    let auto_placeholder_tx_ids: HashSet<i64> = existing_txs
        .iter()
        .filter(|t| is_auto_generated_recurring_tx(t))
        .map(|t| t.id)
        .collect();
    let non_placeholder_existing_txs: Vec<Transaction> = existing_txs
        .iter()
        .filter(|t| !auto_placeholder_tx_ids.contains(&t.id))
        .cloned()
        .collect();

    let mut occurrences_by_month: HashMap<String, Vec<RecurringOccurrenceOut>> = HashMap::new();
    for m in &statement_months {
        let mut occs = get_month_occurrences_with_options(conn, m, false, false)?;
        for o in &mut occs {
            if o.status == "PAID"
                && o.transaction_id
                    .is_some_and(|tid| auto_placeholder_tx_ids.contains(&tid))
            {
                o.status = "UPCOMING".to_string();
            }
        }
        occurrences_by_month.insert(m.clone(), occs);
    }

    let mut used_occurrence_keys: HashSet<(i64, String)> = HashSet::new();
    let mut processed: Vec<ParsedStatementTransaction> = Vec::with_capacity(raw_txs.len());

    for item in &raw_txs {
        let clean_desc = clean_bank_description(&item.description);
        let norm_desc = normalize_text(&item.description);

        let ym = &item.date[..item.date.len().min(7)];
        let month_occs: Vec<RecurringOccurrenceOut> = occurrences_by_month
            .get(ym)
            .map(|list| {
                list.iter()
                    .filter(|o| !used_occurrence_keys.contains(&(o.recurring_id, o.period.clone())))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();

        let matched_rec = match_statement_tx_to_recurring(
            &item.date,
            &item.description,
            item.amount,
            &item.tx_type,
            &month_occs,
            &recurring_by_id,
        )
        .cloned();

        let mut pred = cat_engine.predict(&item.description, &item.tx_type, Some(item.amount));

        if let Some(ref rec) = matched_rec {
            used_occurrence_keys.insert((rec.recurring_id, rec.period.clone()));
            if rec.category_id.is_some() {
                pred.category_id = rec.category_id;
                pred.category_name = rec.category_name.clone();
                pred.category_color = rec.category_color.clone();
                pred.category_icon = rec.category_icon.clone();
            }
            pred.source = "RECURRING".to_string();
            pred.confidence = 1.0;
            pred.reason = format!("Conciliado com recorrência: {}", rec.title);
        }

        let is_dup = is_duplicate_transaction(item, &clean_desc, &non_placeholder_existing_txs);

        let sub_type = if let Some(ref rec) = matched_rec {
            rec.sub_type.clone()
        } else if norm_desc.contains("salario") {
            "SALARY".to_string()
        } else {
            "REGULAR".to_string()
        };

        processed.push(ParsedStatementTransaction {
            id: item.fitid.clone(),
            external_id: item.external_id.clone(),
            date: item.date.clone(),
            description: item.description.clone(),
            normalized_description: clean_desc,
            amount: item.amount,
            tx_type: item.tx_type.clone(),
            sub_type,
            payment_method: item.payment_method.clone(),
            notes: item.notes.clone(),
            category_id: pred.category_id,
            category_name: pred.category_name,
            category_color: pred.category_color,
            category_icon: pred.category_icon,
            categorization_source: pred.source,
            categorization_confidence: pred.confidence,
            categorization_reason: pred.reason,
            matched_example: pred.matched_example,
            recurring_id: matched_rec.as_ref().map(|r| r.recurring_id),
            recurring_period: matched_rec.as_ref().map(|r| r.period.clone()),
            recurring_title: matched_rec.as_ref().map(|r| r.title.clone()),
            is_duplicate: is_dup,
            selected: !is_dup && (!is_credit_card_invoice || item.tx_type == "EXPENSE"),
            similarity_group: String::new(),
            similar_peers_count: 0,
        });
    }

    assign_similarity_clusters(&mut processed, 0.74);
    Ok(ProcessedStatementResult {
        transactions: processed,
        is_credit_card_invoice,
        invoice_metadata,
    })
}

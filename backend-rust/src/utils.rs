use chrono::{Datelike, Local, NaiveDate, Utc};

#[inline]
pub fn round_to(val: f64, decimals: i32) -> f64 {
    if !val.is_finite() {
        return 0.0;
    }
    let factor = 10_f64.powi(decimals);
    let r = (val * factor).round_ties_even() / factor;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

#[inline]
pub fn round1(val: f64) -> f64 {
    round_to(val, 1)
}

#[inline]
pub fn round2(val: f64) -> f64 {
    round_to(val, 2)
}

#[inline]
pub fn round4(val: f64) -> f64 {
    round_to(val, 4)
}

/// Formats current UTC timestamp identically to SQLAlchemy's SQLite DateTime format
/// (`YYYY-MM-DD HH:MM:SS.ffffff`) so both Python and Rust backends can read/write `financeiro.db`.
pub fn utc_now_db() -> String {
    Utc::now().format("%Y-%m-%d %H:%M:%S%.6f").to_string()
}

/// Converts a SQLite DateTime string (`YYYY-MM-DD HH:MM:SS.ffffff`) into ISO-8601 (`YYYY-MM-DDTHH:MM:SS.ffffff`)
/// matching Python's `datetime.isoformat()`.
pub fn to_iso_timestamp(ts: Option<String>) -> Option<String> {
    ts.map(|s| {
        if s.len() >= 19 && s.as_bytes()[10] == b' ' {
            let mut bytes = s.into_bytes();
            bytes[10] = b'T';
            String::from_utf8(bytes).unwrap_or_default()
        } else {
            s
        }
    })
}

pub fn today_local() -> NaiveDate {
    Local::now().date_naive()
}

pub fn current_month_str() -> String {
    today_local().format("%Y-%m").to_string()
}

/// Parses `YYYY-MM` into `(year, month)`.
pub fn parse_year_month(ym: &str) -> Option<(i32, u32)> {
    if ym.len() < 7 || ym.as_bytes()[4] != b'-' {
        return None;
    }
    let year: i32 = ym[0..4].parse().ok()?;
    let month: u32 = ym[5..7].parse().ok()?;
    if !(1..=12).contains(&month) {
        return None;
    }
    Some((year, month))
}

/// Adds `delta` months (positive or negative) to `(year, month)`.
pub fn add_months(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let total = year * 12 + (month as i32 - 1) + delta;
    let new_year = total.div_euclid(12);
    let new_month = (total.rem_euclid(12) + 1) as u32;
    (new_year, new_month)
}

/// Returns the number of days in `(year, month)`.
pub fn last_day_of_month(year: i32, month: u32) -> u32 {
    let (next_y, next_m) = add_months(year, month, 1);
    NaiveDate::from_ymd_opt(next_y, next_m, 1)
        .and_then(|d| d.pred_opt())
        .map(|d| d.day())
        .unwrap_or(28)
}

pub fn months_diff(ym_start: &str, ym_target: &str) -> Option<i32> {
    let (y1, m1) = parse_year_month(ym_start)?;
    let (y2, m2) = parse_year_month(ym_target)?;
    Some((y2 - y1) * 12 + (m2 as i32 - m1 as i32))
}

/// Matches Python's `fut_date.strftime("%b/%y").capitalize()` in default locale.
pub fn format_month_label(year: i32, month: u32) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let abbr = MONTHS
        .get((month.saturating_sub(1)) as usize)
        .copied()
        .unwrap_or("Jan");
    let yy = year.rem_euclid(100);
    format!("{}/{:02}", abbr, yy)
}

/// Checks `^\d{4}-\d{2}-\d{2}$` matching Python's `DATE_RE`.
pub fn is_valid_date_format(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[0].is_ascii_digit()
        && b[1].is_ascii_digit()
        && b[2].is_ascii_digit()
        && b[3].is_ascii_digit()
        && b[4] == b'-'
        && b[5].is_ascii_digit()
        && b[6].is_ascii_digit()
        && b[7] == b'-'
        && b[8].is_ascii_digit()
        && b[9].is_ascii_digit()
}

/// UTF-8 safe truncation by Unicode scalar value count (matching Python string slicing `s[:max_chars]`).
pub fn truncate_chars(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

pub fn parse_bool_query(val: Option<&str>) -> Option<bool> {
    let s = val?.trim().to_ascii_lowercase();
    match s.as_str() {
        "true" | "1" | "yes" => Some(true),
        "false" | "0" | "no" => Some(false),
        _ => None,
    }
}

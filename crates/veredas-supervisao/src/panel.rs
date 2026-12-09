//! The dashboards' panels, computed from a session's store into exactly what the page draws.
//!
//! Every number a panel shows is computed here, against the windows and pages portal's store
//! serves, so a test asserts it exactly; the page lays the numbers out. A window is the last
//! `minutes` up to `to` on the store's time axis (the plant's clock read as UTC); `to` is the
//! store's now unless the caller names it.

use std::collections::BTreeMap;

use serde_json::{Value as Json, json};
use veredas_core::SeriesRef;
use veredas_portal::serve::lttb;
use veredas_portal::session::Live;
use veredas_portal::store::{MAX_PAGE, RowsQuery};

use crate::binding::{Aggregate, Binding, CELLS_BINS, CELLS_ROWS_MAX, Column, Limit, Object, Panel, PanelKind};
use crate::feed::{ObjectView, Snapshot};
use crate::state::{Reading, StateClass, format_number, full_number};

/// The points a trend line is drawn with, and a sparkline.
pub const TREND_POINTS: usize = 300;
pub const SPARK_POINTS: usize = 60;

const MINUTE_MS: i64 = 60_000;

/// How far before its window a timeline looks for the state holding at the window's start (a
/// state logged on change lasts until the next sample, however long ago it came).
pub const TIMELINE_LOOKBACK_MS: i64 = 24 * 60 * MINUTE_MS;

fn window(minutes: u32, to: i64) -> (i64, i64) {
    (to - minutes as i64 * MINUTE_MS, to)
}

/// An object's samples over a window, each a finite number: a sample that is none (NaN, an
/// infinity, which a plant can send and portal keeps) is no value, left out of every chart and every
/// bucket alike (JSON has no number for it, and drawn as one it would read as 0).
fn points(live: &Live, o: &Object, from: i64, to: i64) -> Vec<(i64, f64)> {
    live.store
        .query_numeric(&SeriesRef::new(&o.value.source, &o.value.series), o.value.key.as_deref(), from, to)
        .into_iter()
        .filter(|p| p.value.is_finite())
        .map(|p| (p.index_ms, p.value))
        .collect()
}

fn pairs(pts: &[(i64, f64)]) -> Json {
    Json::Array(pts.iter().map(|(t, v)| json!([t, v])).collect())
}

fn view_json(o: &Object, v: Option<&ObjectView>) -> Json {
    match v {
        Some(v) => json!({
            "id": o.id, "label": o.label, "unit": o.unit, "text": v.text,
            "state": v.state.name(), "mark": v.state.mark(), "word": v.word, "stale": v.stale,
            "since_ms": v.since_ms, "level": v.level,
        }),
        None => json!({ "id": o.id, "label": o.label, "unit": o.unit, "text": null, "state": "stale", "mark": StateClass::Stale.mark(), "word": "no value", "stale": true }),
    }
}

/// The sub-line of a value tile: how long ago a stale value arrived, the rule that holds, or how
/// far a normal value is from its target.
pub fn tile_sub(o: &Object, v: Option<&ObjectView>, target: Option<f64>, now_ms: i64) -> String {
    let Some(v) = v else { return "no value".to_string() };
    if v.stale {
        return match v.since_ms {
            Some(t) => format!("last value {} s ago", ((now_ms - t).max(0)) / 1000),
            None => "no value".to_string(),
        };
    }
    if v.state != StateClass::Normal {
        // The rule that named the state (the feed's own pick, by its place), described: `below 98 %`.
        if let Some(r) = v.rule.and_then(|i| o.rules.get(i)) {
            return r.describe(&o.value, &o.unit);
        }
        return v.word.clone();
    }
    match (target, v.value.as_ref().and_then(Reading::as_f64)) {
        (Some(t), Some(x)) if t != 0.0 => {
            let pct = (x - t) / t.abs() * 100.0;
            let sign = if pct >= 0.0 { "+" } else { "" };
            format!("{sign}{}% on the {} target", format_number(pct, Some(0)), full_number(t))
        }
        _ => String::new(),
    }
}

/// The state a sample of the object's own series reads as, by the rules over its own value (left
/// to it or written out).
fn state_of(o: &Object, x: f64) -> (StateClass, String) {
    let r = Reading::Num(x);
    match o.rules.iter().filter(|r| r.reads_own(&o.value)).find(|rule| rule.compare.holds(&r)) {
        Some(rule) => (rule.class, rule.word.clone()),
        None => (StateClass::Normal, o.normal.clone()),
    }
}

/// Runs of one state over a window: each sample's state, consecutive equal ones merged, a run
/// lasting until the next sample (the last one until `to`).
pub fn segments(o: &Object, pts: &[(i64, f64)], to: i64) -> Vec<Json> {
    let mut out: Vec<(i64, i64, StateClass, String)> = Vec::new();
    for (i, (t, x)) in pts.iter().enumerate() {
        let (class, word) = state_of(o, *x);
        let end = pts.get(i + 1).map(|p| p.0).unwrap_or(to);
        match out.last_mut() {
            Some(last) if last.2 == class && last.3 == word => last.1 = end,
            _ => out.push((*t, end, class, word)),
        }
    }
    out.into_iter().map(|(from, to, c, w)| json!({ "from": from, "to": to, "state": c.name(), "mark": c.mark(), "word": w })).collect()
}

/// Clock-aligned buckets of `bucket_ms` covering `[from, to]`, each aggregated; the bucket
/// holding `to` is the running one.
pub fn buckets(pts: &[(i64, f64)], from: i64, to: i64, bucket_ms: i64, agg: Aggregate) -> Vec<Json> {
    let first = from.div_euclid(bucket_ms) * bucket_ms;
    let mut out = Vec::new();
    let mut start = first;
    while start <= to {
        let end = start + bucket_ms;
        let vals: Vec<f64> = pts.iter().filter(|(t, _)| *t >= start && *t < end).map(|(_, v)| *v).collect();
        let value = if vals.is_empty() {
            if agg == Aggregate::Count { Some(0.0) } else { None }
        } else {
            Some(match agg {
                Aggregate::Mean => mean(&vals).unwrap_or(0.0),
                Aggregate::Sum => vals.iter().sum(),
                Aggregate::Count => vals.len() as f64,
                Aggregate::Min => vals.iter().cloned().fold(f64::INFINITY, f64::min),
                Aggregate::Max => vals.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
                Aggregate::Last => *vals.last().unwrap_or(&0.0),
            })
        };
        out.push(json!({ "start": start, "end": end, "value": value, "n": vals.len(), "running": to < end }));
        start = end;
    }
    out
}

/// The mean of finite values, a value wherever it is one (none for no values): where their sum
/// passes a double's reach (two samples of the largest double, a "no reading" some controllers
/// write), each is first scaled by the largest magnitude among them.
pub fn mean(vals: &[f64]) -> Option<f64> {
    if vals.is_empty() {
        return None;
    }
    let n = vals.len() as f64;
    let m = vals.iter().sum::<f64>() / n;
    if m.is_finite() {
        return Some(m);
    }
    let s = vals.iter().fold(0.0f64, |a, v| a.max(v.abs()));
    Some(vals.iter().map(|v| v / s).sum::<f64>() / n * s)
}

/// The median of values (the mean of the two middle ones for an even count, halved first where
/// their sum passes a double's reach).
pub fn median(sorted: &[f64]) -> Option<f64> {
    let n = sorted.len();
    if n == 0 {
        return None;
    }
    Some(if n % 2 == 1 {
        sorted[n / 2]
    } else {
        let (a, b) = (sorted[n / 2 - 1], sorted[n / 2]);
        let m = (a + b) / 2.0;
        if m.is_finite() { m } else { a / 2.0 + b / 2.0 }
    })
}

/// The population standard deviation of finite values: where a square or a sum passes a double's
/// reach (values from about 1e154 up), computed on the values scaled by their largest magnitude.
pub fn sigma(vals: &[f64]) -> Option<f64> {
    let m = mean(vals)?;
    let n = vals.len() as f64;
    let s = (vals.iter().map(|v| (v - m).powi(2)).sum::<f64>() / n).sqrt();
    if s.is_finite() {
        return Some(s);
    }
    let k = vals.iter().fold(0.0f64, |a, v| a.max(v.abs()));
    let scaled: Vec<f64> = vals.iter().map(|v| v / k).collect();
    let sm = scaled.iter().sum::<f64>() / n;
    Some((scaled.iter().map(|v| (v - sm).powi(2)).sum::<f64>() / n).sqrt() * k)
}

/// A distribution of values in `bins` equal bins from `center - spread` to `center + spread`
/// (the last bin closed), with the counts that fall below and above it.
pub fn distribution(vals: &[f64], center: f64, spread: f64, bins: usize) -> (Vec<u64>, u64, u64) {
    let (lo, hi) = (center - spread, center + spread);
    let width = (hi - lo) / bins as f64;
    let mut counts = vec![0u64; bins];
    let (mut below, mut above) = (0, 0);
    for v in vals {
        if *v < lo {
            below += 1;
        } else if *v > hi {
            above += 1;
        } else {
            let i = (((v - lo) / width).floor() as usize).min(bins - 1);
            counts[i] += 1;
        }
    }
    (counts, below, above)
}

/// Whether a column's engine type holds numbers: every integer type, signed or not, of any width, a
/// decimal, a float or a double (the engine's NUMERIC category). Portal writes an integer past 64
/// bits of such a column as a string of its digits; in a column of any other type a string is text,
/// whatever its characters.
pub fn numeric(data_type: &str) -> bool {
    let t = data_type.trim().to_ascii_uppercase();
    const NUMBERS: [&str; 12] = ["TINYINT", "SMALLINT", "INTEGER", "BIGINT", "HUGEINT", "UTINYINT", "USMALLINT", "UINTEGER", "UBIGINT", "UHUGEINT", "FLOAT", "DOUBLE"];
    NUMBERS.contains(&t.as_str()) || t == "DECIMAL" || t.starts_with("DECIMAL(")
}

/// A cell of a numeric column (`digits`) as a number: a JSON number, or the digits portal writes for
/// an integer past 64 bits, read as the double nearest it; and a boolean as 1 or 0, as its rules read
/// it (its bar and its sort alike), written `true` or `false`.
fn number_of(v: &Json, digits: bool) -> Option<f64> {
    match v {
        Json::Number(n) => n.as_f64(),
        Json::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Json::String(_) if digits => whole(v, true).map(|x| x as f64),
        _ => None,
    }
}

fn cell_text(v: &Json, decimals: Option<u8>, digits: bool) -> String {
    match v {
        Json::Null => String::new(),
        // The digits portal writes for an integer past 64 bits, in a numeric column: as they are, its
        // places written as zeros when the column asks for some.
        Json::String(s) if whole(v, digits).is_some() => match decimals {
            Some(d) if d > 0 => format!("{s}.{}", "0".repeat(d as usize)),
            _ => s.clone(),
        },
        // An integer a double cannot hold (past 2^53) in its own digits, never rounded; its places
        // written as zeros when the column asks for some.
        Json::Number(n) if n.as_i64().map(|i| i.unsigned_abs()).or(n.as_u64()).is_some_and(|i| i > 1 << 53) => match decimals {
            Some(d) if d > 0 => format!("{n}.{}", "0".repeat(d as usize)),
            _ => n.to_string(),
        },
        Json::Number(n) => n.as_f64().map(|x| format_number(x, decimals)).unwrap_or_else(|| n.to_string()),
        Json::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// The kinds of time portal's store writes as milliseconds (its own conversion: a timestamp of any
/// unit or zone, a date, a time of day with its zone or without), by a column's engine type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clock {
    /// Milliseconds on the store's axis (the plant's clock read as UTC).
    Stamp,
    /// A day: milliseconds of its midnight on that axis.
    Day,
    /// A time of day: milliseconds since midnight.
    Hour,
}

/// The kind of time a column holds, by its engine type (`TIMESTAMP` of any unit or zone, `DATE`,
/// `TIME` with or without its zone), or none.
pub fn clock_of(data_type: &str) -> Option<Clock> {
    let t = data_type.trim().to_ascii_uppercase();
    if t.starts_with("TIMESTAMP") {
        Some(Clock::Stamp)
    } else if t == "DATE" {
        Some(Clock::Day)
    } else if t == "TIME" || t == "TIMETZ" || t.starts_with("TIME WITH") {
        Some(Clock::Hour)
    } else {
        None
    }
}

/// A time as the store holds it, written as the store's clock reads it: a timestamp to the second,
/// a date as its day, a time of day (with its zone or without) to the second, the day's end
/// (`24:00:00`, which the engine holds apart from midnight) as itself.
pub fn time_text(v: &Json, clock: Clock) -> String {
    let at = v.as_i64().and_then(chrono::DateTime::from_timestamp_millis);
    if clock == Clock::Hour && v.as_i64() == Some(24 * 60 * MINUTE_MS) {
        return "24:00:00".to_string();
    }
    match (clock, at) {
        (Clock::Stamp, Some(t)) => t.format("%Y-%m-%d %H:%M:%S").to_string(),
        (Clock::Day, Some(t)) => t.format("%Y-%m-%d").to_string(),
        (Clock::Hour, Some(t)) => t.format("%H:%M:%S").to_string(),
        (_, None) => cell_text(v, None, false),
    }
}

/// A cell as a rule reads it: a number (the digits of an integer past 64 bits too, in a numeric
/// column, through the double nearest it), a text, a boolean as 1 or 0.
fn reading_of(v: &Json, digits: bool) -> Option<Reading> {
    match v {
        Json::Number(_) => number_of(v, digits).map(Reading::Num),
        Json::String(_) if whole(v, digits).is_some() => number_of(v, digits).map(Reading::Num),
        Json::String(s) => Some(Reading::Text(s.clone())),
        Json::Bool(b) => Some(Reading::Num(if *b { 1.0 } else { 0.0 })),
        _ => None,
    }
}

/// The key of a row as text: a number in full (its shortest text, so no two values share a key),
/// text as it is.
fn key_text(v: &Json) -> Option<String> {
    match v {
        Json::Null => None,
        Json::Number(n) if n.is_i64() || n.is_u64() => Some(n.to_string()),
        // Zero one key whatever its sign (-0 and 0 are one value; no number writer writes "-0").
        Json::Number(n) => n.as_f64().map(|x| format!("{}", if x == 0.0 { 0.0 } else { x })),
        Json::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

/// Rows sorted by their column `k`: numbers as numbers (in a numeric column, `digits`, the digits
/// of an integer past 64 bits among them), anything else as its text, and nulls last whichever way
/// the rest goes.
pub fn sort_rows(rows: &mut [Vec<Json>], k: usize, desc: bool, digits: bool) {
    rows.sort_by(|a, b| {
        let o = compare_cells(&a[k], &b[k], digits);
        if desc && !a[k].is_null() && !b[k].is_null() { o.reverse() } else { o }
    });
}

/// A cell as a whole number, exactly: an integer JSON number, or, in a numeric column (`digits`),
/// the digits portal writes for an integer past 64 bits (never a text column's digits).
fn whole(v: &Json, digits: bool) -> Option<i128> {
    match v {
        Json::Number(n) => n.as_i64().map(i128::from).or_else(|| n.as_u64().map(i128::from)),
        Json::String(s) if digits && s.len() > 18 && s.strip_prefix('-').unwrap_or(s).bytes().all(|b| b.is_ascii_digit()) => s.parse().ok(),
        _ => None,
    }
}

/// Two cells in a column's order: whole numbers exactly (never through a double, which merges
/// integers past 2^53), other numbers by their values, anything else as its text (a text column's
/// digits as text: `digits` says the column is numeric).
fn compare_cells(a: &Json, b: &Json, digits: bool) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
        (Json::Null, Json::Null) => Ordering::Equal,
        (Json::Null, _) => Ordering::Greater,
        (_, Json::Null) => Ordering::Less,
        _ => match (whole(a, digits), whole(b, digits)) {
            (Some(x), Some(y)) => x.cmp(&y),
            _ => match (number_of(a, digits), number_of(b, digits)) {
                (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
                _ => cell_text(a, None, digits).cmp(&cell_text(b, None, digits)),
            },
        },
    }
}

fn table_panel(live: &Live, table: &str, columns: &[Column], sort: &Option<(String, bool)>, limit: usize) -> Result<Json, String> {
    let page = live.store.query_rows(table, &RowsQuery { from_ms: None, to_ms: None, limit, offset: 0 }).map_err(|e| e.to_string())?;
    let names: Vec<&str> = page.columns.iter().map(|c| c.name.as_str()).collect();
    let chosen: Vec<Column> = if columns.is_empty() {
        names.iter().map(|n| Column { name: n.to_string(), label: n.to_string(), bar: false, decimals: None, rules: Vec::new() }).collect()
    } else {
        columns.to_vec()
    };
    let mut idx = Vec::new();
    for c in &chosen {
        let i = names.iter().position(|n| *n == c.name).ok_or_else(|| format!("`{table}` has no column `{}` (its columns: {})", c.name, names.join(", ")))?;
        idx.push(i);
    }
    let mut rows: Vec<Vec<Json>> = page.rows.iter().map(|r| idx.iter().map(|i| r.get(*i).cloned().unwrap_or(Json::Null)).collect()).collect();
    // Each column read by its engine type: a numeric one's digits (an integer past 64 bits) are a
    // number for its sort, its places, its bar and its rules; any other's are text.
    let digits: Vec<bool> = idx.iter().map(|i| numeric(&page.columns[*i].data_type)).collect();
    if let Some((col, desc)) = sort {
        let Some(k) = chosen.iter().position(|c| &c.name == col) else {
            return Err(format!("the sort column `{col}` is not shown"));
        };
        sort_rows(&mut rows, k, *desc, digits[k]);
    }
    let maxes: Vec<f64> = (0..chosen.len()).map(|k| rows.iter().filter_map(|r| number_of(&r[k], digits[k])).fold(0.0_f64, |m, v| m.max(v.abs()))).collect();
    // A time column (the store keeps a time as milliseconds on its axis) written as its clock reads it.
    let times: Vec<Option<Clock>> = idx.iter().map(|i| clock_of(&page.columns[*i].data_type)).collect();
    let out_rows: Vec<Json> = rows
        .iter()
        .map(|r| {
            Json::Array(
                chosen
                    .iter()
                    .enumerate()
                    .map(|(k, c)| {
                        let v = &r[k];
                        let text = match times[k] { Some(clock) => time_text(v, clock), None => cell_text(v, c.decimals, digits[k]) };
                        let mut cell = json!({ "text": text, "value": v });
                        if c.bar {
                            cell["bar"] = match number_of(v, digits[k]) {
                                Some(x) if maxes[k] > 0.0 => json!((x.abs() / maxes[k]).clamp(0.0, 1.0)),
                                _ => json!(0.0),
                            };
                        }
                        if !c.rules.is_empty() {
                            let reading = reading_of(v, digits[k]);
                            let hit = reading.as_ref().and_then(|x| c.rules.iter().find(|rule| rule.compare.holds(x)));
                            let (class, word) = match hit {
                                Some(rule) => (rule.class, rule.word.clone()),
                                None => (StateClass::Normal, String::new()),
                            };
                            cell["state"] = json!(class.name());
                            cell["mark"] = json!(class.mark());
                            cell["word"] = json!(word);
                        }
                        cell
                    })
                    .collect(),
            )
        })
        .collect();
    Ok(json!({
        "columns": chosen.iter().map(|c| json!({ "name": c.name, "label": c.label, "bar": c.bar })).collect::<Vec<_>>(),
        "rows": out_rows,
        "total": page.total,
    }))
}

/// Charts in cells over a window: the rows read newest first in pages of `page_rows`, at most `cap` of
/// them (the route reads pages of the store's largest and at most [`CELLS_ROWS_MAX`]).
#[allow(clippy::too_many_arguments)]
pub fn cells(live: &Live, table: &str, key: &str, value: &str, minutes: u32, bucket_minutes: u32, spread: f64, to: i64, page_rows: usize, cap: usize) -> Result<Json, String> {
    let (from, to) = window(minutes, to);
    let mut rows: Vec<Vec<Json>> = Vec::new();
    let mut columns: Vec<String> = Vec::new();
    let mut types: Vec<String> = Vec::new();
    let mut total: Option<u64> = None;
    // Paged newest first by stamp: each page reads the rows at or before the last stamp taken,
    // past those already read at that stamp. A row stored between two reads stamped after the
    // last one taken never shifts a page, where an offset would read one row twice and miss
    // another. One stored at the very stamp a page ended on sorts ahead of the rows read there
    // (the store breaks a tie by arrival, newest first), so the next page starts that many rows
    // early: never past a row not yet read, and the rows read again are known by every column
    // (their source and sequence among them) and taken once, so a view that fans one stored row
    // out into several keeps each. Every base table carries the three columns this needs; a view
    // without one of them is refused, its rows having no order to be read in. (A view's rows alike
    // in every column are one row here.)
    let mut at: Option<(usize, usize, usize)> = None;
    let mut taken: std::collections::HashSet<String> = std::collections::HashSet::new();
    let (mut bound, mut tied) = (to, 0usize);
    loop {
        let q = RowsQuery { from_ms: Some(from), to_ms: Some(bound), limit: page_rows, offset: tied };
        let page = live.store.query_rows(table, &q).map_err(|e| e.to_string())?;
        let (ti, _, _) = match at {
            Some(at) => at,
            None => {
                columns = page.columns.iter().map(|c| c.name.clone()).collect();
                types = page.columns.iter().map(|c| c.data_type.clone()).collect();
                let has = |name: &str| columns.iter().position(|c| c == name);
                match (has("index_ms"), has("source"), has("seq")) {
                    (Some(ti), Some(si), Some(qi)) => *at.insert((ti, si, qi)),
                    _ => {
                        let missing: Vec<String> = ["index_ms", "source", "seq"].into_iter().filter(|n| has(n).is_none()).map(|n| format!("`{n}`")).collect();
                        return Err(format!(
                            "`{table}` has no {} (cells read each row once by `index_ms`, `source` and `seq`; its columns: {})",
                            missing.join(", "),
                            columns.join(", ")
                        ));
                    }
                }
            }
        };
        // The window as it stood at the first read.
        total.get_or_insert(page.total);
        let n = page.rows.len();
        for r in page.rows {
            match r.get(ti).and_then(Json::as_i64) {
                Some(t) if t != bound => (bound, tied) = (t, 1),
                _ => tied += 1,
            }
            if taken.insert(Json::Array(r.clone()).to_string()) {
                rows.push(r);
            }
        }
        // One row past the cap read, so a window holding more than the cap lets in says so.
        if n < page_rows || rows.len() > cap {
            break;
        }
    }
    let total = total.unwrap_or(0);
    let capped = rows.len() > cap;
    rows.truncate(cap);
    let find = |name: &str| columns.iter().position(|c| c == name).ok_or_else(|| format!("`{table}` has no column `{name}` (its columns: {})", columns.join(", ")));
    let (ki, vi) = (find(key)?, find(value)?);
    // The value charted is a number: a column of another type is refused, by its engine type.
    let value_type = types.get(vi).cloned().unwrap_or_default();
    if !numeric(&value_type) {
        return Err(format!("`{table}`'s `{value}` is {value_type}, not a number: cells chart a numeric column"));
    }
    let ti = columns.iter().position(|c| c == "index_ms");
    // A key of a time kind written as the store's clock reads it, as the table writes one.
    let key_clock = types.get(ki).and_then(|t| clock_of(t));
    // A key of the engine's single-precision `FLOAT` written as that float's own shortest text:
    // portal hands it over as the double nearest it (0.1 as 0.10000000149011612).
    let key_single = types.get(ki).is_some_and(|t| t == "FLOAT");
    let key_of = |v: &Json| match key_clock {
        Some(c) if v.as_i64().is_some() => Some(time_text(v, c)),
        _ if key_single => v.as_f64().map(|x| x as f32).map(|f| format!("{}", if f == 0.0 { 0.0 } else { f })).or_else(|| key_text(v)),
        _ => key_text(v),
    };
    // Each key with the value it was first read from, for its order; a row with no key or no value
    // (null) charted in no row and counted, said beside the panel's window.
    /// A key's group: the value it was first read from, and its points.
    type Group = (Json, Vec<(Option<i64>, f64)>);
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    let mut left_out = 0usize;
    for r in &rows {
        let raw = r.get(ki).cloned().unwrap_or(Json::Null);
        let (Some(k), Some(v)) = (key_of(&raw), r.get(vi).and_then(|v| number_of(v, true))) else {
            left_out += 1;
            continue;
        };
        let t = ti.and_then(|i| r.get(i)).and_then(Json::as_i64);
        groups.entry(k).or_insert_with(|| (raw, Vec::new())).1.push((t, v));
    }
    let mut keys: Vec<String> = groups.keys().cloned().collect();
    // Keys in the key column's own order, by its engine type, as a table sorts it: a numeric
    // column's exactly (an integer past 64 bits among them), a time's by its clock, a boolean false
    // before true, any other column's as text (a code's digits as text, whatever its other keys).
    let key_digits = types.get(ki).is_some_and(|t| numeric(t));
    keys.sort_by(|a, b| compare_cells(&groups[a].0, &groups[b].0, key_digits).then_with(|| a.cmp(b)));
    let bucket_ms = bucket_minutes as i64 * MINUTE_MS;
    let out: Vec<Json> = keys
        .iter()
        .map(|k| {
            let g = &groups[k].1;
            let mut vals: Vec<f64> = g.iter().map(|(_, v)| *v).collect();
            vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let med = median(&vals).unwrap_or(0.0);
            let (bins, below, above) = distribution(&vals, med, spread, CELLS_BINS);
            // The median per clock-aligned bucket, for the sparkline.
            let mut per: BTreeMap<i64, Vec<f64>> = BTreeMap::new();
            for (t, v) in g {
                if let Some(t) = t {
                    per.entry(t.div_euclid(bucket_ms) * bucket_ms).or_default().push(*v);
                }
            }
            let spark: Vec<Json> = per
                .into_iter()
                .map(|(start, mut vs)| {
                    vs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                    json!([start, median(&vs)])
                })
                .collect();
            json!({ "key": k, "n": vals.len(), "median": med, "sigma": sigma(&vals), "spark": spark, "bins": bins, "below": below, "above": above })
        })
        .collect();
    // Capped: the window held a row past the cap, which the read stopped before.
    // The spread in full, as the binding writes it, for the page to draw as written.
    Ok(json!({ "from": from, "to": to, "spread": spread, "spread_text": full_number(spread), "rows": out, "read": rows.len(), "left_out": left_out, "total": total, "capped": capped }))
}

fn panel_body(live: &Live, b: &Binding, snap: &Snapshot, p: &Panel, to: i64, now_unix: i64) -> Result<Json, String> {
    let view = |i: usize| snap.objects.get(i).filter(|v| v.id == b.objects[i].id);
    Ok(match &p.kind {
        PanelKind::Value { object, minutes, target } => {
            let o = &b.objects[*object];
            let (from, to) = window(*minutes, to);
            let spark = lttb::downsample(&points(live, o, from, to), SPARK_POINTS);
            let mut j = view_json(o, view(*object));
            j["sub"] = json!(tile_sub(o, view(*object), *target, now_unix));
            j["target"] = json!(target);
            j["spark"] = pairs(&spark);
            j["from"] = json!(from);
            j["to"] = json!(to);
            j
        }
        PanelKind::Trend { object, minutes, limit } => {
            let o = &b.objects[*object];
            let (from, to) = window(*minutes, to);
            let raw = points(live, o, from, to);
            let breaches: Vec<(i64, f64)> = match limit {
                Some(Limit::Above(x)) => raw.iter().filter(|(_, v)| v > x).cloned().collect(),
                Some(Limit::Below(x)) => raw.iter().filter(|(_, v)| v < x).cloned().collect(),
                None => Vec::new(),
            };
            let line = lttb::downsample(&raw, TREND_POINTS);
            json!({
                "object": o.id, "unit": o.unit, "from": from, "to": to, "total": raw.len(),
                "points": pairs(&line), "breaches": pairs(&breaches),
                "limit": match limit { Some(Limit::Above(x)) => json!({ "above": x }), Some(Limit::Below(x)) => json!({ "below": x }), None => Json::Null },
                // The limit in full, as the binding writes it, for the page to say.
                "limit_text": match limit { Some(Limit::Above(x)) | Some(Limit::Below(x)) => json!(full_number(*x)), None => Json::Null },
            })
        }
        PanelKind::Bars { object, minutes, bucket_minutes, aggregate, target } => {
            let o = &b.objects[*object];
            let (from, to) = window(*minutes, to);
            let bucket_ms = *bucket_minutes as i64 * MINUTE_MS;
            let first = from.div_euclid(bucket_ms) * bucket_ms;
            let raw = points(live, o, first, to);
            json!({ "object": o.id, "unit": o.unit, "from": first, "to": to, "buckets": buckets(&raw, from, to, bucket_ms, *aggregate), "target": target, "target_text": target.map(full_number) })
        }
        PanelKind::Timeline { objects, minutes } => {
            let (from, to) = window(*minutes, to);
            let rows: Vec<Json> = objects
                .iter()
                .map(|i| {
                    let o = &b.objects[*i];
                    let mut pts = points(live, o, from, to);
                    // The state holding at the window's start: the last sample of the day before
                    // it, its run opened at `from`.
                    if pts.first().is_none_or(|p| p.0 > from)
                        && let Some(&(_, v)) = points(live, o, from - TIMELINE_LOOKBACK_MS, from - 1).last()
                    {
                        pts.insert(0, (from, v));
                    }
                    json!({ "id": o.id, "label": o.label, "segments": segments(o, &pts, to), "now": view_json(o, view(*i)) })
                })
                .collect();
            json!({ "from": from, "to": to, "rows": rows })
        }
        PanelKind::Grid { objects } => {
            let cells: Vec<Json> = objects.iter().map(|i| view_json(&b.objects[*i], view(*i))).collect();
            // The heading's count, computed here as every figure the page draws: the cells in any
            // state but normal.
            let not_normal = cells.iter().filter(|c| c["state"] != "normal").count();
            json!({ "cells": cells, "not_normal": not_normal })
        }
        PanelKind::Levels { objects, ticks } => {
            let rows: Vec<Json> = objects
                .iter()
                .map(|i| {
                    let o = &b.objects[*i];
                    let mut j = view_json(o, view(*i));
                    let frac = |x: f64| ((x - o.range.0) / (o.range.1 - o.range.0)).clamp(0.0, 1.0);
                    j["fraction"] = json!(view(*i).and_then(|v| v.value.as_ref()).and_then(Reading::as_f64).map(frac));
                    j["ticks"] = json!(ticks.iter().map(|t| frac(*t)).collect::<Vec<_>>());
                    j
                })
                .collect();
            json!({ "rows": rows })
        }
        PanelKind::Table { table, columns, sort, limit } => table_panel(live, table, columns, sort, *limit)?,
        PanelKind::Cells { table, key, value, minutes, bucket_minutes, spread } => cells(live, table, key, value, *minutes, *bucket_minutes, *spread, to, MAX_PAGE, CELLS_ROWS_MAX)?,
    })
}

/// A dashboard's panels computed: every panel's kind, title and span with its numbers, or its
/// error in its place (one panel's failure never hides the others).
pub fn dashboard(live: &Live, b: &Binding, snap: &Snapshot, index: usize, to: i64, now_unix: i64) -> Option<Json> {
    let d = b.dashboards.get(index)?;
    let panels: Vec<Json> = d
        .panels
        .iter()
        .map(|p| {
            let mut head = json!({ "kind": p.kind.name(), "title": p.title, "span": p.span });
            // A panel whose reading panics (a column type the engine's driver cannot read) says so in
            // its own place; the others are drawn.
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| panel_body(live, b, snap, p, to, now_unix))) {
                Ok(Ok(body)) => head["data"] = body,
                Ok(Err(e)) => head["error"] = json!(e),
                Err(cause) => {
                    let why = cause.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| cause.downcast_ref::<String>().cloned()).unwrap_or_default();
                    head["error"] = json!(format!("the panel could not be computed: {}", why.split('\n').next().unwrap_or("")));
                }
            }
            head
        })
        .collect();
    Some(json!({ "name": d.name, "columns": d.columns, "to": to, "panels": panels }))
}


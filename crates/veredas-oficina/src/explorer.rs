//! The store's explorer's model (C-262; docs/oficina-plan.md, "The store's explorer: what the
//! window does"): a cell of portal's rows as the grid draws it and as CSV writes it, what a table of
//! the store says of itself, and what an export asks portal for next. No Qt and no portal: the seam
//! hands portal's JSON values over.
//!
//! A cell drawn is plain text: a text's characters as the trail draws them (terminal escapes as
//! their pictures, entry 34), a number or a boolean as portal sends it, a null apart from any text.
//! A CSV field is RFC 4180's (quoted when it holds a comma, a quote, a carriage return or a line
//! feed, its quotes doubled), and a text that a spreadsheet would read as a formula, beginning with
//! `=`, `+`, `-`, `@`, a tab or a carriage return, is written with a `'` before it (entry 34).

use serde_json::Value;

use crate::trail::drawn;

/// The rows a page of the grid holds, as portal pages a table.
pub const PAGE: usize = 200;
/// The rows asked of portal at once while exporting (portal's cap for a page).
pub const EXPORT_PAGE: usize = 2_000;
/// What a null cell draws.
pub const NULL: &str = "null";

/// A cell of portal's rows, by what it holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Null,
    Text(String),
    /// A number as portal wrote it.
    Number(String),
    Bool(bool),
    /// A list or a record, as portal's JSON.
    Other(String),
}

impl Cell {
    /// The cell portal's value `v` is.
    pub fn of(v: &Value) -> Cell {
        match v {
            Value::Null => Cell::Null,
            Value::String(s) => Cell::Text(s.clone()),
            Value::Number(n) => Cell::Number(n.to_string()),
            Value::Bool(b) => Cell::Bool(*b),
            other => Cell::Other(other.to_string()),
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Cell::Null)
    }

    /// The cell as the grid draws it: plain text, a text's characters as the trail draws them.
    pub fn drawn(&self) -> String {
        match self {
            Cell::Null => NULL.to_string(),
            Cell::Text(t) | Cell::Other(t) => drawn(t),
            Cell::Number(n) => n.clone(),
            Cell::Bool(b) => b.to_string(),
        }
    }

    /// The cell as a CSV field: a null empty; a text neutralised when a spreadsheet would read it
    /// as a formula, then quoted when it must be.
    pub fn csv(&self) -> String {
        match self {
            Cell::Null => String::new(),
            Cell::Number(n) => n.clone(),
            Cell::Bool(b) => b.to_string(),
            Cell::Text(t) | Cell::Other(t) => quoted(&neutralised(t)),
        }
    }
}

/// `text` as a spreadsheet reads it as text: a `'` before a text beginning with `=`, `+`, `-`, `@`,
/// a tab or a carriage return.
pub fn neutralised(text: &str) -> String {
    match text.chars().next() {
        Some('=' | '+' | '-' | '@' | '\t' | '\r') => format!("'{text}"),
        _ => text.to_string(),
    }
}

/// `field` as RFC 4180 writes it: between quotes, its quotes doubled, when it holds a comma, a
/// quote, a carriage return or a line feed; as it is otherwise.
pub fn quoted(field: &str) -> String {
    if field.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

/// A CSV line of `cells`, ended by a line feed.
pub fn csv_line(cells: &[Cell]) -> String {
    let mut line = cells.iter().map(Cell::csv).collect::<Vec<_>>().join(",");
    line.push('\n');
    line
}

/// The CSV header of columns named `names`: each name a text field (neutralised and quoted as one).
pub fn csv_header<S: AsRef<str>>(names: &[S]) -> String {
    let cells: Vec<Cell> = names.iter().map(|n| Cell::Text(n.as_ref().to_string())).collect();
    csv_line(&cells)
}

/// What a table or a view of the store says of itself in the pane's list: its name, its kind, its
/// columns and, for a table, its rows in all.
pub fn table_said(name: &str, kind: &str, columns: usize, rows: Option<u64>) -> String {
    let cols = if columns == 1 { "1 column".to_string() } else { format!("{columns} columns") };
    match rows {
        Some(1) => format!("{name} ({kind}, {cols}, 1 row)"),
        Some(n) => format!("{name} ({kind}, {cols}, {n} rows)"),
        None => format!("{name} ({kind}, {cols})"),
    }
}

/// What a page of the grid says: the rows it shows, of how many when that is known, and whether
/// more follow.
pub fn page_said(first: usize, shown: usize, total: Option<u64>, more: bool) -> String {
    if shown == 0 {
        return match total {
            Some(n) if n > 0 => format!("no row past {first} of {n}"),
            _ => "no row".to_string(),
        };
    }
    let (from, to) = (first + 1, first + shown);
    match (total, more) {
        (Some(n), _) => format!("rows {from} to {to} of {n}"),
        (None, true) => format!("rows {from} to {to}, more follow"),
        (None, false) => format!("rows {from} to {to}, the last"),
    }
}

/// What an export asks portal for next. A table is read newest first by its time column (portal's
/// order: `index_ms`, else `ts`, ties in a fixed order of the other columns) from its newest row
/// when the export begins ([`Ask::Newest`]), then each page from the time of the last row read,
/// inclusive (portal's `to`), past the rows of that time already read ([`Ask::Before`]): a row
/// arriving meanwhile with a later time is outside every page asked, so none shifts a page, where
/// an offset into the whole table would move with each row that arrives. A query, and a table no
/// time column orders, are read by offset ([`Ask::From`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Newest,
    Before { to_ms: i64, skip: usize },
    From(usize),
}

impl Ask {
    /// The rows to pass over and the time bound of the page this asks.
    pub fn page(self) -> (usize, Option<i64>) {
        match self {
            Ask::Newest => (0, None),
            Ask::Before { to_ms, skip } => (skip, Some(to_ms)),
            Ask::From(offset) => (offset, None),
        }
    }

    /// The ask after a page this asked, whose rows' times (newest first; none where a row has no
    /// time) are `times`, `written` rows written in all with it. The last row's time bounds the next
    /// page, past the rows of that time read, counted on from this ask's when the page held that
    /// time alone. A last row of no time (a table no time column orders, or a view's rows of no
    /// time, which portal's engine sorts after the others) goes on by offset from what was written.
    pub fn after(self, times: &[Option<i64>], written: usize) -> Ask {
        if let Ask::From(offset) = self {
            return Ask::From(offset + times.len());
        }
        match times.last().copied().flatten() {
            Some(last) => {
                let same = times.iter().rev().take_while(|t| **t == Some(last)).count();
                let skip = match self {
                    Ask::Before { to_ms, skip } if to_ms == last => skip + same,
                    _ => same,
                };
                Ask::Before { to_ms: last, skip }
            }
            None => Ask::From(written),
        }
    }
}

/// The column a table's page is ordered by, as portal orders it: `index_ms`, else `ts`; its place.
pub fn time_column<S: AsRef<str>>(names: &[S]) -> Option<usize> {
    names.iter().position(|n| n.as_ref() == "index_ms").or_else(|| names.iter().position(|n| n.as_ref() == "ts"))
}

/// Each row's time in milliseconds at `column`, as portal sends a time (an integer); none where the
/// column is absent or the cell holds no integer.
pub fn times(rows: &[Vec<Value>], column: Option<usize>) -> Vec<Option<i64>> {
    rows.iter().map(|r| column.and_then(|c| r.get(c)).and_then(Value::as_i64)).collect()
}

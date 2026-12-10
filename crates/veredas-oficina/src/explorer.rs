//! The store's explorer's model (C-262; docs/oficina-plan.md, "The store's explorer: what the
//! window does"): a cell of portal's rows as the grid draws it and as CSV writes it, and what a
//! table of the store says of itself. No Qt and no portal: the seam hands portal's JSON values over.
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

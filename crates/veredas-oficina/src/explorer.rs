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
/// an offset into the whole table would move with each row that arrives. Its rows of no time (a
/// view's), which portal's engine sorts after the others and a bound by time leaves out, come last
/// ([`Ask::Untimed`]), past the rows that have a time, counted at each ask. A query, and a table no
/// time column orders or whose time column holds no integer, are read by offset ([`Ask::From`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Newest,
    Before { to_ms: i64, skip: usize },
    /// The table's rows of no time, `read` of them read.
    Untimed { read: usize },
    From(usize),
}

impl Ask {
    /// The rows to pass over and the time bound of the page this asks; `timed`, the table's rows
    /// that have a time when it is asked, counts for [`Ask::Untimed`] alone, which reads past them.
    pub fn page(self, timed: usize) -> (usize, Option<i64>) {
        match self {
            Ask::Newest => (0, None),
            Ask::Before { to_ms, skip } => (skip, Some(to_ms)),
            Ask::Untimed { read } => (timed + read, None),
            Ask::From(offset) => (offset, None),
        }
    }

    /// Whether a row of the page this asked, of time `time`, is written: past the rows that have a
    /// time, one that has one came there by a row arriving between the count and the page, and
    /// was read already; any row otherwise.
    pub fn writes(self, time: Option<i64>) -> bool {
        !matches!(self, Ask::Untimed { .. }) || time.is_none()
    }

    /// The ask after a page this asked, of `rows` rows, `written` rows written in all with it, which
    /// portal says more follow. `times` is each row's time, newest first (none where a row has no
    /// time), or none where no time orders the page (a query; a table no time column orders, or
    /// whose time column holds no integer). The last row's time bounds the next page, past the rows
    /// of that time read, counted on from this ask's when the page held that time alone; a last
    /// row of no time starts the rows of no time, the page's read. Pages no time orders go on by
    /// offset.
    pub fn after(self, times: Option<&[Option<i64>]>, rows: usize, written: usize) -> Ask {
        match (self, times) {
            (Ask::From(offset), _) => Ask::From(offset + rows),
            (Ask::Untimed { read }, times) => Ask::Untimed { read: read + times.map_or(rows, |t| t.iter().filter(|t| t.is_none()).count()) },
            (_, None) => Ask::From(written),
            (_, Some(times)) => match times.last().copied().flatten() {
                Some(last) => {
                    let same = times.iter().rev().take_while(|t| **t == Some(last)).count();
                    let skip = match self {
                        Ask::Before { to_ms, skip } if to_ms == last => skip + same,
                        _ => same,
                    };
                    Ask::Before { to_ms: last, skip }
                }
                None => Ask::Untimed { read: times.iter().rev().take_while(|t| t.is_none()).count() },
            },
        }
    }

    /// The ask after a page that ends this ask's rows (portal says none follow): after a walk by
    /// time, the rows of no time, which its bound left out; none otherwise, the export done.
    pub fn at_end(self) -> Option<Ask> {
        match self {
            Ask::Before { .. } => Some(Ask::Untimed { read: 0 }),
            _ => None,
        }
    }
}

/// The column a table's page is ordered by, as portal orders it: `index_ms`, else `ts`; its place.
pub fn time_column<S: AsRef<str>>(names: &[S]) -> Option<usize> {
    names.iter().position(|n| n.as_ref() == "index_ms").or_else(|| names.iter().position(|n| n.as_ref() == "ts"))
}

/// Each row's time in milliseconds at `column`, as portal sends a time (an integer; none where the
/// cell is a null or the row has none there), or none where no time orders the rows: no time
/// column, or one holding a value that is no integer (a view's `index_ms` of floating point or of
/// text, which portal orders by and which no bound of milliseconds reads exactly).
pub fn times(rows: &[Vec<Value>], column: Option<usize>) -> Option<Vec<Option<i64>>> {
    let column = column?;
    rows.iter()
        .map(|r| match r.get(column) {
            None | Some(Value::Null) => Some(None),
            Some(v) => v.as_i64().map(Some),
        })
        .collect()
}

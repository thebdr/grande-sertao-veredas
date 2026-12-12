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

/// Where an export of a table stands, and what it asks portal for next. A table is read newest
/// first, as portal orders it (its time column, `index_ms` else `ts`, descending; rows of no time
/// last): first its newest rows ([`Window::Newest`]), then the rows up to the time of the last row
/// written ([`Window::Below`], portal's `to`, inclusive), then its rows of no time, which a bound by
/// time leaves out ([`Window::Untimed`], past the rows that have a time, counted before each page).
/// A row arriving meanwhile with a later time is outside every page asked by time; any other (one
/// stamped behind the clock, one of the very time a page ended on, one of no time) can move the
/// rows after it, and a count of the rows that have a time can be passed by rows arriving before
/// the page it places. So each page is asked from the row before the last one written, and that
/// row's place in the page, wherever rows arriving have moved it (the anchor), says where the rows
/// not yet written begin: a row is written once, and none is left out. A query, and a table no time
/// orders (no time column, or one holding a value that is no number), are read by offset
/// ([`Window::Offset`]). A page holds two rows at least: the one before the anchor and one past it.
#[derive(Debug, Clone, PartialEq)]
pub struct Walk {
    window: Window,
    /// The offset of the next page, but in [`Window::Untimed`] when [`Walk::counts`].
    next: usize,
    /// Where in the next page the anchor stands if nothing has moved it: it is looked for from
    /// there on, rows arriving only moving it further.
    expect: usize,
    /// The last row written, and how many rows equal to it in every cell were written last, one
    /// after the other (its run).
    last: Option<Vec<Cell>>,
    run: usize,
    /// Of the run, the rows before the next page (a run a page cannot hold with a row each side).
    behind: usize,
    /// The rows of no time written.
    untimed: usize,
    /// The next page is asked at `next` (the anchor not reached yet, or a run longer than a
    /// page), not past a count.
    seeking: bool,
}

/// The rows a [`Walk`] reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Window {
    Newest,
    Below(i64),
    Untimed,
    Offset,
    Done,
}

/// The order of time portal gave a page's rows: each row's time in milliseconds rounded up to a
/// whole one (a bound by time holds a row exactly when it holds that), none where the row has no
/// time; or no order of time (a query's rows, a table's of no time column or of one holding a
/// value that is no number).
#[derive(Debug, Clone, PartialEq)]
pub enum Order {
    Unordered,
    Times(Vec<Option<i64>>),
}

impl Walk {
    /// A table's walk, from its newest rows.
    pub fn table() -> Walk {
        Walk { window: Window::Newest, next: 0, expect: 0, last: None, run: 0, behind: 0, untimed: 0, seeking: false }
    }

    /// A query's walk, by offset.
    pub fn query() -> Walk {
        Walk { window: Window::Offset, ..Walk::table() }
    }

    pub fn window(&self) -> Window {
        self.window
    }

    pub fn done(&self) -> bool {
        self.window == Window::Done
    }

    /// Whether the next page is asked past the rows that have a time, counted first.
    pub fn counts(&self) -> bool {
        self.window == Window::Untimed && !self.seeking
    }

    /// The next page's offset and time bound, `timed` the rows that have a time when
    /// [`Walk::counts`]: the row before the last written, or the last before the first of no time.
    pub fn ask(&mut self, timed: usize) -> (usize, Option<i64>) {
        match self.window {
            Window::Newest | Window::Done => (0, None),
            Window::Below(to) => (self.next, Some(to)),
            Window::Untimed if self.counts() => {
                let first = (timed + self.untimed).saturating_sub(self.run);
                self.expect = usize::from(first > 0);
                (first.saturating_sub(1), None)
            }
            Window::Untimed | Window::Offset => (self.next, None),
        }
    }

    /// Takes the page portal answered to [`Walk::ask`] (at `asked`), `more` when portal says rows
    /// follow: the rows of it to write, and the walk moved on.
    pub fn take(&mut self, rows: &[Vec<Cell>], order: &Order, more: bool, asked: usize) -> std::ops::Range<usize> {
        let len = rows.len();
        if len == 0 {
            self.end();
            return 0..0;
        }
        let times = match order {
            Order::Times(t) => Some(t.as_slice()),
            Order::Unordered => None,
        };
        let time = |j: usize| times.and_then(|t| t.get(j).copied().flatten());
        let anchored = matches!(self.window, Window::Below(_) | Window::Untimed);
        let (at, skip) = if anchored {
            // The anchor: the last row written, the first of its run; before the first row of no
            // time is written, that first row.
            let found = match &self.last {
                Some(last) => rows.iter().skip(self.expect).position(|r| r == last).map(|j| j + self.expect),
                None => times.and_then(|t| t.iter().position(Option::is_none)),
            };
            let Some(at) = found else {
                // Moved past this page by rows arriving before it: on, keeping its last row.
                if more {
                    self.next = asked + (len - 1).max(1);
                    self.expect = 0;
                    self.seeking = true;
                } else {
                    self.end();
                }
                return 0..0;
            };
            (at, if self.last.is_some() { self.run.saturating_sub(self.behind) } else { 0 })
        } else {
            (0, 0)
        };
        let start = (at + skip).min(len);
        if start == len {
            // The page written from the anchor on: on from its last row, still of the run.
            if more {
                self.behind += len - 1 - at;
                self.next = asked + (len - 1).max(1);
                self.expect = 0;
                self.seeking = true;
            } else {
                self.end();
            }
            return start..len;
        }
        self.untimed += (start..len).filter(|&j| times.is_some() && time(j).is_none()).count();
        let last = rows[len - 1].clone();
        let tail = rows[at..].iter().rev().take_while(|r| **r == last).count();
        // A run that reaches back to the anchor goes on the one written before.
        self.run = if anchored && tail == len - at { self.behind + tail } else { tail };
        self.last = Some(last);
        if !more {
            self.end();
            return start..len;
        }
        // Next from the row before the run, or, a page unable to hold the run with a row each
        // side, from its last row (`more` says this page is as long as the next).
        let long = self.run + 1 >= len;
        let (from, behind) = if long { (len - 1, self.run - 1) } else { (len - self.run - 1, 0) };
        self.behind = behind;
        self.expect = usize::from(!long);
        self.seeking = long;
        match (self.window, times.map(|_| time(len - 1))) {
            (Window::Newest, None) | (Window::Offset, _) => {
                self.window = Window::Offset;
                self.next = asked + len;
            }
            (Window::Newest | Window::Below(_), Some(Some(t))) => {
                // The window shut at the last row's time, unless no row of this page is later and
                // rows before it may not be (their place in it unknown): the place kept.
                let later = (0..len).position(|j| time(j).is_some_and(|x| x <= t)).unwrap_or(0);
                match self.window {
                    Window::Below(to) if to == t || later == 0 => self.next = asked + from,
                    _ => {
                        self.window = Window::Below(t);
                        self.next = from.saturating_sub(later);
                        if from < later {
                            self.expect = 0;
                        }
                    }
                }
            }
            (Window::Newest, Some(None)) => {
                self.window = Window::Untimed;
                self.next = asked + from;
            }
            _ => self.next = asked + from,
        }
        start..len
    }

    /// The window read to its end: after the rows by time, the rows of no time; else the end.
    fn end(&mut self) {
        let window = if let Window::Below(_) = self.window { Window::Untimed } else { Window::Done };
        *self = Walk { window, ..Walk::table() };
    }
}

/// The column a table's page is ordered by, as portal orders it: `index_ms`, else `ts`; its place.
pub fn time_column<S: AsRef<str>>(names: &[S]) -> Option<usize> {
    names.iter().position(|n| n.as_ref() == "index_ms").or_else(|| names.iter().position(|n| n.as_ref() == "ts"))
}

/// The order of time portal gave rows of a table ordered by `column` ([`time_column`]): each row's
/// time as portal sends one (an integer as it is, a fraction rounded up; none where the cell is a
/// null or the row has none there), or no order where there is no time column or a cell of it
/// holds a value that is no number (a view's `index_ms` of text).
pub fn order(rows: &[Vec<Value>], column: Option<usize>) -> Order {
    let Some(column) = column else { return Order::Unordered };
    let times: Option<Vec<Option<i64>>> = rows
        .iter()
        .map(|r| match r.get(column) {
            None | Some(Value::Null) => Some(None),
            Some(v) => v.as_i64().or_else(|| v.as_f64().map(ceiling)).map(Some),
        })
        .collect();
    times.map_or(Order::Unordered, Order::Times)
}

/// A time of a fraction of a millisecond rounded up, saturating at the ends of `i64`.
#[allow(clippy::cast_possible_truncation)]
fn ceiling(ms: f64) -> i64 {
    ms.ceil() as i64
}

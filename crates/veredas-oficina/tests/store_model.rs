//! The store's explorer's model (C-262): a cell of portal's rows as the grid draws it and as CSV
//! writes it, formula cells neutralised (entry 34), and the words for a table and a page. No Qt and
//! no portal.

use serde_json::json;
use std::cmp::Ordering;

use veredas_oficina::explorer::{Cell, EXPORT_PAGE, NULL, Order, PAGE, Walk, Window, csv_header, csv_line, neutralised, order, page_said, quoted, table_said, time_column};

#[test]
fn a_cell_is_what_portal_sent_drawn_as_plain_text() {
    assert_eq!(Cell::of(&json!(null)), Cell::Null);
    assert_eq!(Cell::of(&json!("x")), Cell::Text("x".into()));
    assert_eq!(Cell::of(&json!(-1.5)), Cell::Number("-1.5".into()));
    assert_eq!(Cell::of(&json!(42)), Cell::Number("42".into()));
    assert_eq!(Cell::of(&json!(true)), Cell::Bool(true));
    assert_eq!(Cell::of(&json!([1, "a"])), Cell::Other("[1,\"a\"]".into()));
    assert_eq!(Cell::of(&json!({"k": 1})), Cell::Other("{\"k\":1}".into()));
    assert!(Cell::Null.is_null() && !Cell::Text(String::new()).is_null());
    // Drawn: a null apart from any text, a text's escapes as pictures, a tab kept.
    assert_eq!(Cell::Null.drawn(), NULL);
    assert_eq!(Cell::Text(String::new()).drawn(), "");
    assert_eq!(Cell::Text("null".into()).drawn(), "null", "a text that reads null draws so; the grid marks a null by its own flag");
    assert_eq!(Cell::Text("\u{1b}[31mred\u{9b}\tx".into()).drawn(), "\u{241b}[31mred\u{27e8}U+009B\u{27e9}\tx");
    assert_eq!(Cell::Text("<b>bold</b>".into()).drawn(), "<b>bold</b>", "markup is characters");
    assert_eq!(Cell::Number("-3".into()).drawn(), "-3");
    assert_eq!(Cell::Bool(false).drawn(), "false");
    assert_eq!(Cell::Other("[\u{1b}]".into()).drawn(), "[\u{241b}]");
}

#[test]
fn a_text_a_spreadsheet_would_read_as_a_formula_is_written_as_text() {
    for lead in ['=', '+', '-', '@', '\t', '\r'] {
        let t = format!("{lead}SUM(A1)");
        assert_eq!(neutralised(&t), format!("'{t}"), "{lead:?}");
    }
    for plain in ["", "SUM", " =1", "'=1", "a=b", "1-2"] {
        assert_eq!(neutralised(plain), plain, "{plain:?}");
    }
    // Numbers and booleans as portal sends them: a negative number is a number, not a formula.
    assert_eq!(Cell::Number("-12.5".into()).csv(), "-12.5");
    assert_eq!(Cell::Bool(true).csv(), "true");
    assert_eq!(Cell::Null.csv(), "", "a null empty");
    assert_eq!(Cell::Text("-12.5".into()).csv(), "'-12.5", "a text that begins so is a text");
    assert_eq!(Cell::Text("=HYPERLINK(\"http://x\")".into()).csv(), "\"'=HYPERLINK(\"\"http://x\"\")\"", "neutralised, then quoted");
    assert_eq!(Cell::Other("[1,2]".into()).csv(), "\"[1,2]\"");
}

#[test]
fn a_field_is_quoted_when_it_must_be() {
    assert_eq!(quoted("plain text"), "plain text");
    assert_eq!(quoted("a,b"), "\"a,b\"");
    assert_eq!(quoted("say \"hi\""), "\"say \"\"hi\"\"\"");
    assert_eq!(quoted("one\ntwo"), "\"one\ntwo\"");
    assert_eq!(quoted("one\rtwo"), "\"one\rtwo\"");
    assert_eq!(quoted(""), "");
    let line = csv_line(&[Cell::Number("1".into()), Cell::Null, Cell::Text("a,b".into()), Cell::Text("@x".into()), Cell::Bool(false)]);
    assert_eq!(line, "1,,\"a,b\",'@x,false\n");
    assert_eq!(csv_line(&[]), "\n");
    assert_eq!(csv_header(&["time", "temp", "a,b", "-x"]), "time,temp,\"a,b\",'-x\n", "a header's names are texts");
}

#[test]
fn a_table_and_a_page_are_said_in_words() {
    assert_eq!(table_said("readings", "table", 3, Some(12)), "readings (table, 3 columns, 12 rows)");
    assert_eq!(table_said("one", "table", 1, Some(1)), "one (table, 1 column, 1 row)");
    assert_eq!(table_said("v", "view", 2, None), "v (view, 2 columns)");
    assert_eq!(page_said(0, 200, Some(450), true), "rows 1 to 200 of 450");
    assert_eq!(page_said(400, 50, Some(450), false), "rows 401 to 450 of 450");
    assert_eq!(page_said(0, 200, None, true), "rows 1 to 200, more follow");
    assert_eq!(page_said(200, 3, None, false), "rows 201 to 203, the last");
    assert_eq!(page_said(0, 0, Some(0), false), "no row");
    assert_eq!(page_said(0, 0, None, false), "no row");
    assert_eq!(page_said(600, 0, Some(450), false), "no row past 600 of 450");
    assert_eq!((PAGE, EXPORT_PAGE), (200, 2_000));
}

/// An export's next ask (C-262): a table's next page from the time of the last row read, inclusive,
/// past the rows of that time read, counted on while a page holds that time alone; a query, a table
/// no time column orders and a view's rows of no time by offset from what was written.
/// A table as portal pages it: rows of a time (none for a row of no time) and an id, kept in
/// portal's order, newest first, the rows of no time last, a tie broken by the id descending (as
/// portal breaks one today, by the other columns descending) or ascending (in the order written, as
/// portal will); `to` keeps the rows of a time not after it; `more` when rows follow. Or,
/// `unordered`, in the order written with no time (a table no time column orders).
#[derive(Clone, Default)]
struct Fake {
    rows: Vec<(Option<f64>, i64)>,
    written_order: bool,
    unordered: bool,
}

/// Portal's order of two rows, ties broken by the id ascending or descending.
fn before(a: &(Option<f64>, i64), b: &(Option<f64>, i64), ascending: bool) -> Ordering {
    let id = if ascending { a.1.cmp(&b.1) } else { b.1.cmp(&a.1) };
    match (a.0, b.0) {
        (Some(x), Some(y)) => y.partial_cmp(&x).expect("a time").then(id),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => id,
    }
}

impl Fake {
    fn new(rows: &[(Option<f64>, i64)], written_order: bool) -> Fake {
        let mut fake = Fake { rows: rows.to_vec(), written_order, unordered: false };
        fake.rows.sort_by(|a, b| before(a, b, written_order));
        fake
    }

    fn add(&mut self, row: (Option<f64>, i64)) {
        let at = if self.unordered { self.rows.len() } else { self.rows.partition_point(|r| before(r, &row, self.written_order) != Ordering::Greater) };
        self.rows.insert(at, row);
    }

    fn page(&self, offset: usize, to: Option<i64>, limit: usize) -> (Vec<Vec<Cell>>, Order, bool) {
        let (lo, hi) = match to {
            Some(to) => (self.rows.partition_point(|r| r.0.is_some_and(|t| t > to as f64)), self.timed()),
            None => (0, self.rows.len()),
        };
        let window = &self.rows[lo..hi];
        let rows = &window[offset.min(window.len())..(offset + limit).min(window.len())];
        let cells = rows.iter().map(|(t, id)| vec![t.map_or(Cell::Null, |t| Cell::Number(t.to_string())), Cell::Number(id.to_string())]).collect();
        let order = if self.unordered { Order::Unordered } else { Order::Times(rows.iter().map(|r| r.0.map(|t| t.ceil() as i64)).collect()) };
        (cells, order, offset + rows.len() < window.len())
    }

    fn timed(&self) -> usize {
        self.rows.partition_point(|r| r.0.is_some())
    }
}

/// The rows an export of `fake` writes, pages of `limit`, `arrive` adding rows before each ask and
/// again between the count of the rows that have a time and the page it places.
fn export(fake: &mut Fake, limit: usize, mut arrive: impl FnMut(&mut Fake)) -> Vec<(Option<f64>, i64)> {
    let mut walk = Walk::table();
    let mut out = Vec::new();
    for _ in 0..20_000 {
        if walk.done() {
            return out;
        }
        arrive(fake);
        let timed = if walk.counts() { fake.timed() } else { 0 };
        arrive(fake);
        let (offset, to) = walk.ask(timed);
        let (rows, order, more) = fake.page(offset, to, limit);
        for r in &rows[walk.take(&rows, &order, more, offset)] {
            let number = |c: &Cell| match c {
                Cell::Number(n) => n.clone(),
                other => panic!("a number: {other:?}"),
            };
            out.push((if r[0] == Cell::Null { None } else { Some(number(&r[0]).parse().expect("a time")) }, number(&r[1]).parse().expect("an id")));
        }
    }
    panic!("the walk ends");
}

/// What an export wrote of a table whose rows each have an id of their own: each row the table
/// held when it began once, what arrived meanwhile at most once, in portal's order.
fn once_in_order(written: &[(Option<f64>, i64)], held: &[(Option<f64>, i64)], ascending: bool, what: &str) {
    let mut ids: Vec<i64> = written.iter().map(|r| r.1).collect();
    ids.sort_unstable();
    let twice: Vec<&[i64]> = ids.windows(2).filter(|w| w[0] == w[1]).collect();
    assert!(twice.is_empty(), "{what}: {} rows written twice, the first {:?}", twice.len(), twice.first());
    let missing: Vec<i64> = held.iter().map(|r| r.1).filter(|id| ids.binary_search(id).is_err()).collect();
    assert!(missing.is_empty(), "{what}: {} rows left out, the first {:?}", missing.len(), missing.first());
    assert!(written.windows(2).all(|w| before(&w[0], &w[1], ascending) == Ordering::Less), "{what}: in portal's order");
}

/// A stream of numbers below `m`, the same at each run.
fn numbers() -> impl FnMut(u64) -> u64 {
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    move |m| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % m.max(1)
    }
}

/// An export walks the table newest first: its newest page, then pages up to the time of the
/// last row written, then its rows of no time past the rows that have a time; each page asked
/// from a row before the last row written, whose place in the page says where the rows not yet
/// written begin. A query goes by offset.
#[test]
fn an_export_asks_each_page_from_a_row_before_the_last_written() {
    let mut walk = Walk::table();
    assert_eq!((walk.window(), walk.counts(), walk.ask(0)), (Window::Newest, false, (0, None)));
    let row = |t: Option<i64>, id: i64| vec![t.map_or(Cell::Null, |t| Cell::Number(t.to_string())), Cell::Number(id.to_string())];
    let times = |ts: &[Option<i64>]| Order::Times(ts.to_vec());
    // The newest page: all written; the next asked up to its last time, a row before the run of
    // its last row among the rows of that time (two of time 7: the run begins at 1, asked from 0).
    let page = [row(Some(9), 5), row(Some(7), 4), row(Some(7), 3)];
    assert_eq!(walk.take(&page, &times(&[Some(9), Some(7), Some(7)]), true, 0), 0..3);
    assert_eq!((walk.window(), walk.ask(0)), (Window::Below(7), (0, Some(7))));
    // Asked from 0: the last written there at 1, the rows past it new.
    let page = [row(Some(7), 4), row(Some(7), 3), row(Some(7), 2), row(Some(6), 1)];
    assert_eq!(walk.take(&page, &times(&[Some(7), Some(7), Some(7), Some(6)]), true, 0), 2..4);
    assert_eq!(walk.ask(0), (0, Some(6)), "a time earlier: the window from it, the run at 0");
    // A row arrived before the last written: it stands one further, and the page says so.
    let page = [row(Some(6), 9), row(Some(6), 1), row(Some(5), 0)];
    assert_eq!(walk.take(&page, &times(&[Some(6), Some(6), Some(5)]), false, 0), 2..3);
    // The window read: the rows of no time next, past the rows that have a time (40), counted.
    assert_eq!((walk.window(), walk.counts(), walk.ask(40)), (Window::Untimed, true, (39, None)));
    let page = [row(Some(1), 7), row(None, 30), row(None, 20)];
    assert_eq!(walk.take(&page, &times(&[Some(1), None, None]), true, 39), 1..3);
    assert_eq!(walk.ask(41), (41, None), "past the 41 that have a time and one of the two written, less one");
    // A page that does not reach the last written: on past it, uncounted, keeping its last row.
    let page = [row(Some(1), 8), row(Some(1), 7)];
    assert_eq!(walk.take(&page, &times(&[Some(1), Some(1)]), true, 41), 0..0);
    assert_eq!((walk.counts(), walk.ask(99)), (false, (42, None)));
    let page = [row(Some(1), 7), row(None, 30), row(None, 20), row(None, 10)];
    assert_eq!(walk.take(&page, &times(&[Some(1), None, None, None]), false, 42), 3..4);
    assert!(walk.done());
    // A query, and a table no time orders: by offset, every row written.
    let mut walk = Walk::query();
    assert_eq!((walk.window(), walk.ask(0)), (Window::Offset, (0, None)));
    assert_eq!(walk.take(&[row(None, 1), row(None, 1)], &Order::Unordered, true, 0), 0..2);
    assert_eq!(walk.ask(0), (2, None));
    assert_eq!(walk.take(&[row(None, 1)], &Order::Unordered, false, 2), 0..1);
    assert!(walk.done());
    let mut walk = Walk::table();
    assert_eq!(walk.take(&[row(Some(3), 1), row(Some(3), 2)], &Order::Unordered, true, 0), 0..2);
    assert_eq!((walk.window(), walk.ask(0)), (Window::Offset, (2, None)));
    // An empty table: its one page, nothing written.
    let mut walk = Walk::table();
    assert_eq!(walk.take(&[], &Order::Times(vec![]), false, 0), 0..0);
    assert!(walk.done());
}

/// Over a table paged as portal pages it, with rows arriving before every ask and between a count
/// and its page (a later time; the time of a row already there, which sorts before it or after it
/// as portal breaks ties; an earlier time; no time): every row the table held written once, what
/// arrived at most once, in portal's order. With ties of a time, times of a fraction, and pages of
/// two rows to many.
#[test]
fn an_export_writes_each_row_once_whatever_arrives_between_its_asks() {
    for written_order in [false, true] {
        for limit in [2, 3, 7, 50] {
            for (ties, fractions, untimed) in [(1, false, 0), (1, false, 300), (40, false, 300), (40, true, 120), (1000, false, 50)] {
                let what = format!("ties {}, limit {limit}, {ties} a time, fractions {fractions}, {untimed} of no time", if written_order { "as written" } else { "by the other columns" });
                let held: Vec<(Option<f64>, i64)> =
                    (1..=600).map(|id| (Some(if fractions { (id / ties) as f64 / 7.0 } else { (id / ties) as f64 }), id)).chain((601..601 + untimed).map(|id| (None, id))).collect();
                // Nothing arriving: the table as it stood.
                let mut fake = Fake::new(&held, written_order);
                let written = export(&mut fake, limit, |_| {});
                once_in_order(&written, &held, written_order, &what);
                assert_eq!(written.len(), held.len(), "{what}");
                // Two hundred rows arriving along the way.
                let mut fake = Fake::new(&held, written_order);
                let (mut next, mut id) = (numbers(), 10_000);
                let written = export(&mut fake, limit, |f| {
                    for _ in 0..next(3) {
                        if id == 10_200 {
                            return;
                        }
                        id += 1;
                        let any = f.rows[next(f.timed() as u64) as usize].0;
                        let t = match next(4) {
                            0 => f.rows.first().and_then(|r| r.0).map(|t| t + 1.0),
                            1 => any,
                            2 => any.map(|t| t - 0.5),
                            _ => None,
                        };
                        f.add((t, id));
                    }
                });
                once_in_order(&written, &held, written_order, &what);
            }
        }
    }
}

/// Rows equal in every cell (a view's), runs of them longer than a page among them: each written
/// as many times as the table holds it, in portal's order. And a table no time orders, by offset.
#[test]
fn rows_equal_in_every_cell_are_each_written_as_often_as_held() {
    let mut held: Vec<(Option<f64>, i64)> = Vec::new();
    for t in 1..=30 {
        held.extend(std::iter::repeat_n((Some(f64::from(t)), 1), usize::try_from(t % 4 + 1).expect("a count")));
    }
    held.extend(std::iter::repeat_n((Some(5.0), 2), 130));
    held.extend(std::iter::repeat_n((None, 3), 130));
    held.extend(std::iter::repeat_n((None, 1), 3));
    for written_order in [false, true] {
        for limit in [2, 3, 7, 50] {
            let mut fake = Fake::new(&held, written_order);
            let mut written = export(&mut fake, limit, |_| {});
            assert!(written.windows(2).all(|w| before(&w[0], &w[1], written_order) != Ordering::Greater), "limit {limit}: in portal's order");
            written.sort_by(|a, b| before(a, b, written_order));
            assert_eq!(written, fake.rows, "limit {limit}: each row as often as held");
        }
    }
    let held: Vec<(Option<f64>, i64)> = (1..=40).map(|id| (None, id % 3)).collect();
    let mut fake = Fake { rows: held.clone(), written_order: true, unordered: true };
    assert_eq!(export(&mut fake, 7, |_| {}), held, "by offset, in the order written");
}

/// The column a table is ordered by, as portal orders it, and each row's time read from it.
#[test]
fn a_table_s_time_is_its_index_else_its_stamp_as_portal_sends_it() {
    assert_eq!(time_column(&["source", "key", "index_ms", "ts", "n"]), Some(2));
    assert_eq!(time_column(&["ts", "x", "index_ms"]), Some(2));
    assert_eq!(time_column(&["x", "ts"]), Some(1));
    assert_eq!(time_column(&["x", "y"]), None);
    assert_eq!(time_column::<&str>(&[]), None);
    // A number the time (an integer as portal sends a time, exact past 2^53; a fraction as a view
    // may hold one, rounded up), a null or no cell none.
    let rows = vec![
        vec![json!("a"), json!(1_797_000_000_123_i64)],
        vec![json!("b"), json!(null)],
        vec![json!("c"), json!(9_007_199_254_740_993_i64)],
        vec![json!("d"), json!(-5)],
        vec![json!("e")],
        vec![json!("f"), json!(2.5)],
        vec![json!("g"), json!(-2.5)],
    ];
    assert_eq!(order(&rows, Some(1)), Order::Times(vec![Some(1_797_000_000_123), None, Some(9_007_199_254_740_993), Some(-5), None, Some(3), Some(-2)]));
    // No time column, or a cell of it that is no number (a text): no order of time.
    assert_eq!(order(&rows, None), Order::Unordered);
    assert_eq!(order(&[vec![json!(1)], vec![json!("12")]], Some(0)), Order::Unordered);
    assert_eq!(order(&[], Some(0)), Order::Times(vec![]));
}

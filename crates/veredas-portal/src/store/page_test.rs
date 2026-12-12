//! A page and its total are one moment of the store (contract: the store clause, a table's page
//! "with its total"): a row the ingest commits between the count and the rows is in neither. In
//! the crate, since the moment between the two is the store's own.

use veredas_core::{SeriesType, SourceId, Value};

use super::{BaseTableSpec, DuckStore, Residency, RowsQuery, WideRow};

fn row(i: i64) -> WideRow {
    WideRow { source: SourceId::new("s"), key: None, index_ms: i, arrival_ms: i, seq: i as u64, values: vec![Some(Value::Float(i as f64))] }
}

#[test]
fn a_row_committed_between_the_count_and_the_page_is_in_neither() {
    let store = DuckStore::open(&Residency::Ram, &[BaseTableSpec { name: "t".into(), columns: vec![("v".into(), SeriesType::Float)], has_key: false }], &[]).unwrap();
    store.append_wide(0, &(0..100).map(row).collect::<Vec<_>>()).unwrap();
    // The last page: rows 91 to 100 of 100, a row committed after the count.
    let mut next = 100;
    let mut commit = || {
        store.append_wide(0, &[row(next)]).unwrap();
        next += 1;
    };
    let q = RowsQuery { limit: 20, offset: 90, ..RowsQuery::default() };
    let page = store.query_rows_between("t", &q, &mut commit).unwrap();
    assert_eq!((page.total, page.rows.len()), (100, 10), "the page and its total of one moment");
    // An offset past the end: an empty page and the total it was read with.
    let q = RowsQuery { limit: 20, offset: 101, ..RowsQuery::default() };
    let page = store.query_rows_between("t", &q, &mut commit).unwrap();
    assert_eq!((page.total, page.rows.len()), (101, 0));
    // The rows committed meanwhile are there for the next page.
    let page = store.query_rows("t", &RowsQuery { limit: 500, ..RowsQuery::default() }).unwrap();
    assert_eq!((page.total, page.rows.len()), (102, 102));
}

/// A view over a file a logger still writes to: the file is read again at every statement, which
/// the transaction does not freeze, so the view's window is read once for its page, and a line the
/// logger adds between the count and the rows is in neither.
#[test]
fn a_line_a_logger_adds_between_the_count_and_the_page_is_in_neither() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("log.csv");
    let mut body = String::from("t,v\n");
    for i in 0..100 {
        body.push_str(&format!("{i},{i}\n"));
    }
    std::fs::write(&path, body).unwrap();
    let scan = super::csv_scan_sql(&path.display().to_string(), &super::CsvOptions::default());
    let defs = [super::TableDef { name: "logv".into(), sql: format!("SELECT * FROM {scan}") }];
    let store = DuckStore::open(&Residency::Ram, &[], &defs).unwrap();
    let mut next = 100;
    let mut write = || {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        writeln!(f, "{next},{next}").unwrap();
        next += 1;
    };
    let q = RowsQuery { limit: 20, offset: 90, ..RowsQuery::default() };
    let page = store.query_rows_between("logv", &q, &mut write).unwrap();
    assert_eq!((page.total, page.rows.len()), (100, 10), "the page and its total of one read of the file");
    let q = RowsQuery { limit: 20, offset: 101, ..RowsQuery::default() };
    let page = store.query_rows_between("logv", &q, &mut write).unwrap();
    assert_eq!((page.total, page.rows.len()), (101, 0));
    let page = store.query_rows("logv", &RowsQuery { limit: 500, ..RowsQuery::default() }).unwrap();
    assert_eq!((page.total, page.rows.len()), (102, 102));
}

/// A panic inside a page's transaction (here between its count and its rows) rolls it back: the
/// next page on the same connection reads, never "the transaction is aborted".
#[test]
fn a_panic_inside_a_page_leaves_the_connection_usable() {
    let store = DuckStore::open(&Residency::Ram, &[BaseTableSpec { name: "t".into(), columns: vec![("v".into(), SeriesType::Float)], has_key: false }], &[]).unwrap();
    store.append_wide(0, &(0..3).map(row).collect::<Vec<_>>()).unwrap();
    let q = RowsQuery { limit: 10, ..RowsQuery::default() };
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| store.query_rows_between("t", &q, &mut || panic!("between the count and the rows"))));
    assert!(panicked.is_err());
    let page = store.query_rows("t", &q).unwrap();
    assert_eq!((page.total, page.rows.len()), (3, 3));
}

/// A time of day in nanoseconds, a type the engine's wrapper cannot read, panics in it (as it did
/// before the page was a transaction): the panic leaves the page's transaction ended, and the pages
/// after it read on the same connection, the same panic again.
#[test]
fn a_value_the_wrapper_cannot_read_ends_its_transaction_and_the_next_page_reads() {
    let defs = [super::TableDef { name: "times".into(), sql: "SELECT 1::BIGINT AS index_ms, CAST('12:34:56.123456789' AS TIME_NS) AS at".into() }];
    let store = DuckStore::open(&Residency::Ram, &[BaseTableSpec { name: "t".into(), columns: vec![("v".into(), SeriesType::Float)], has_key: false }], &defs).unwrap();
    store.append_wide(0, &[row(1)]).unwrap();
    let q = RowsQuery { limit: 10, ..RowsQuery::default() };
    let why = |r: std::thread::Result<Result<super::RowsPage, super::StoreError>>| {
        let cause = r.expect_err("the wrapper panics on the nanosecond time");
        cause.downcast_ref::<String>().cloned().or_else(|| cause.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()
    };
    let first = why(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| store.query_rows("times", &q))));
    assert!(first.contains("Time64(ns)"), "{first}");
    let page = store.query_rows("t", &q).unwrap();
    assert_eq!((page.total, page.rows.len()), (1, 1));
    let again = why(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| store.query_rows("times", &q))));
    assert_eq!(again, first, "the same panic again, nothing left open");
}

fn written(source: &str, index_ms: i64, arrival_ms: i64, seq: u64, key: Option<&str>, v: f64) -> WideRow {
    WideRow { source: SourceId::new(source), key: key.map(std::sync::Arc::from), index_ms, arrival_ms, seq, values: vec![Some(Value::Float(v))] }
}

fn keyed_table() -> DuckStore {
    let defs = [super::TableDef { name: "tv".into(), sql: "SELECT * FROM t".into() }];
    DuckStore::open(&Residency::Ram, &[BaseTableSpec { name: "t".into(), columns: vec![("v".into(), SeriesType::Float)], has_key: true }], &defs).unwrap()
}

fn values_of(page: &super::RowsPage) -> Vec<f64> {
    let at = page.columns.iter().position(|c| c.name == "v").unwrap();
    page.rows.iter().map(|r| r[at].as_f64().unwrap()).collect()
}

/// A base table's page is newest first in one sense (C-041): rows of one time by their arrival,
/// then their sequence, then their source and key, the latest written first, so the first row is
/// the latest a reader asks for (a batch of a log's lines indexed on their arrival, a burst of a
/// controller's states); a view over it alike, and a view without those columns by its place.
#[test]
fn the_first_row_of_a_newest_first_page_is_the_latest_written() {
    let defs = [super::TableDef { name: "bare".into(), sql: "SELECT index_ms, v FROM t".into() }];
    let store = DuckStore::open(&Residency::Ram, &[BaseTableSpec { name: "t".into(), columns: vec![("v".into(), SeriesType::Float)], has_key: false }], &defs).unwrap();
    // A batch of five lines of one source, one arrival: the last written first.
    store.append_wide(0, &(0..5).map(|i| written("log", 7, 100, i, None, i as f64)).collect::<Vec<_>>()).unwrap();
    // Two sources at one time: the later arrival first, though its source sorts first by name.
    store.append_wide(0, &[written("z", 9, 200, 1, None, 20.0), written("a", 9, 201, 1, None, 21.0)]).unwrap();
    let q = RowsQuery { limit: 100, ..RowsQuery::default() };
    let want = vec![21.0, 20.0, 4.0, 3.0, 2.0, 1.0, 0.0];
    assert_eq!(values_of(&store.query_rows("t", &q).unwrap()), want);
    assert_eq!(values_of(&store.query_rows("bare", &q).unwrap()), want, "a view without the columns, by its place");
    let first = store.query_rows("t", &RowsQuery { limit: 1, ..RowsQuery::default() }).unwrap();
    assert_eq!(first.last_row, Some(super::RowCursor { index_ms: 9, arrival_ms: 201, seq: 1, source: "a".into(), key: None }));
    assert_eq!(store.query_rows("bare", &q).unwrap().last_row, None, "a view gives no cursor");
}

/// A walk by its last row read (C-041) gives every row present at its start, and still held,
/// once: rows written meanwhile at places it has passed are left out, one written ahead of it is
/// given when it gets there, and the window's trim of the oldest arrivals (C-090), of a row read
/// and of rows not yet read, moves nothing its cursor names.
#[test]
fn a_walk_gives_every_row_once_while_rows_arrive_and_the_window_trims() {
    let store = keyed_table();
    let at_start = [
        written("a", 3000, 10, 1, None, 100.0),
        written("x", 3000, 0, 1, None, 200.0),
        written("a", 2000, 11, 2, None, 1.0),
        written("b", 2000, 11, 1, None, 2.0),
        written("c", 2000, 12, 1, None, 3.0),
        written("d", 2000, 12, 1, None, 4.0),
        written("e", 2000, 13, 1, None, 5.0),
        written("y", 2000, 2, 1, None, -50.0),
        written("a", 1000, 14, 3, None, 7.0),
        written("a", 1000, 14, 4, None, 8.0),
        written("z", 900, 1, 1, None, -1.0),
        written("z", 900, 1, 2, None, -2.0),
    ];
    store.append_wide(0, &at_start).unwrap();
    let walk = |last_read: Option<super::RowCursor>| store.walk_rows("t", &super::WalkQuery { from_ms: None, to_ms: None, last_read, limit: 3 }).unwrap();
    let first = walk(None);
    assert_eq!(values_of(&first), vec![100.0, 200.0, 5.0]);
    assert_eq!((first.total, first.last_row.clone()), (12, Some(super::RowCursor { index_ms: 2000, arrival_ms: 13, seq: 1, source: "e".into(), key: None })));
    let paged = store.query_rows("t", &RowsQuery { limit: 3, ..RowsQuery::default() }).unwrap();
    assert_eq!((paged.rows.clone(), paged.last_row.clone()), (first.rows.clone(), first.last_row.clone()), "the walk's first page is the page's");
    // Meanwhile: a row at the time being read arriving later (a place passed), one there arriving
    // earlier than the last read (ahead), a late row at a time ahead; the window trims arrivals
    // before 5 (a row read, a row of the time being read not yet read, the oldest time's).
    store
        .append_wide(0, &[written("f", 2000, 20, 1, None, 60.0), written("a", 2000, 12, 9, None, 6.0), written("g", 1500, 21, 1, None, 15.0)])
        .unwrap();
    assert_eq!(store.evict_before(5).unwrap(), 4);
    super::recover(store.ingest.lock()).execute_batch("FORCE CHECKPOINT").unwrap();
    let mut read = values_of(&first);
    let mut last = first.last_row;
    let mut lefts = Vec::new();
    for step in 0.. {
        assert!(step <= 4, "eight rows left after the first page, three a page, end by the fifth: {read:?}");
        let page = walk(last.clone());
        lefts.push(page.total);
        if page.rows.is_empty() {
            assert_eq!(page.last_row, None, "an empty page names no row");
            break;
        }
        read.extend(values_of(&page));
        last = page.last_row;
    }
    assert_eq!(read, vec![100.0, 200.0, 5.0, 6.0, 4.0, 3.0, 1.0, 2.0, 15.0, 8.0, 7.0]);
    assert_eq!(lefts, vec![8, 5, 2, 0], "the rows past each last read, these included");
}

/// Rows at one place but their key: the key newest first by its text, its absence the oldest;
/// walked one at a time, each once, a cursor with no key going on past the keyed.
#[test]
fn a_walk_past_rows_differing_by_their_key_alone_gives_each_once() {
    let store = keyed_table();
    store
        .append_wide(0, &[written("s", 5, 5, 5, Some("b"), 1.0), written("s", 5, 5, 5, None, 2.0), written("s", 5, 5, 5, Some("a"), 3.0), written("s", 4, 5, 5, None, 4.0)])
        .unwrap();
    assert_eq!(values_of(&store.query_rows("t", &RowsQuery { limit: 10, ..RowsQuery::default() }).unwrap()), vec![1.0, 3.0, 2.0, 4.0]);
    let (mut read, mut last, mut keys) = (Vec::new(), None, Vec::new());
    for step in 0.. {
        assert!(step <= 4, "a walk of four rows one at a time ends at its fifth page: {read:?}");
        let page = store.walk_rows("t", &super::WalkQuery { last_read: last.clone(), limit: 1, ..Default::default() }).unwrap();
        if page.rows.is_empty() {
            break;
        }
        read.extend(values_of(&page));
        keys.push(page.last_row.as_ref().unwrap().key.clone());
        last = page.last_row;
    }
    assert_eq!(read, vec![1.0, 3.0, 2.0, 4.0]);
    assert_eq!(keys, vec![Some("b".to_string()), Some("a".into()), None, None]);
}

/// A view and the samples carry no arrival: a walk over them is refused by name, an unknown
/// table as unknown; a view's page names no cursor.
#[test]
fn a_walk_over_a_view_or_the_samples_is_refused_by_name() {
    let store = keyed_table();
    for table in ["tv", "samples"] {
        let refused = store.walk_rows(table, &super::WalkQuery { limit: 5, ..Default::default() }).unwrap_err();
        assert!(matches!(&refused, super::StoreError::NotWalkable(t) if t == table), "{refused:?}");
        assert_eq!(refused.to_string(), format!("`{table}` is no base table: a view and the samples carry no arrival to walk by, and are paged by offset"));
    }
    assert!(matches!(store.walk_rows("nope", &super::WalkQuery::default()), Err(super::StoreError::UnknownTable(t)) if t == "nope"));
}


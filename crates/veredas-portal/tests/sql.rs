//! The read-only SQL route (contract C-100): one SELECT someone wrote, run over a running session's
//! store and paged, and every other statement refused by the engine before any of it runs, over a
//! real socket through portal's own client.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use common::plant::*;
use serde_json::{Value, json};
use veredas_portal::peer::{PeerClient, PeerError, SqlQuery, TablePage};
use veredas_portal::session::{Live, Session, SessionConfig};
use veredas_portal::store::RowsQuery;

struct Server {
    rt: tokio::runtime::Runtime,
    addr: String,
}

/// The session's interface with the SQL route beside it, on a runtime of its own.
fn serve(live: Arc<Live>, with_sql: bool) -> Server {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let listener = rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let mut app = veredas_portal::serve::router(Arc::clone(&live));
    if with_sql {
        app = app.merge(veredas_portal::serve::sql_router(live));
    }
    rt.spawn(async move { axum::serve(listener, app).await });
    Server { rt, addr }
}

fn total(live: &Live, table: &str) -> u64 {
    live.store.query_rows(table, &RowsQuery { limit: 1, ..RowsQuery::default() }).map(|p| p.total).unwrap_or(0)
}

/// A session reading 40 stamped lines whole: the `readings` table holds them.
fn session(dir: &std::path::Path) -> Session {
    let log = dir.join("plant.log");
    write_lines(&log, 0..40);
    let mut cfg = SessionConfig::new("sql");
    cfg.logs.push(log_source("log", &log));
    cfg.rules.push(readings_rule(None));
    cfg.start = Some(NaiveDate::from_ymd_opt(2026, 7, 19).unwrap().and_hms_opt(0, 0, 0).unwrap());
    let session = Session::start(cfg).unwrap();
    assert!(wait(Duration::from_secs(15), || total(&session.live(), "readings") == 40), "the 40 lines stored");
    session
}

fn q(sql: &str) -> SqlQuery<'_> {
    SqlQuery { sql, ..SqlQuery::default() }
}

fn names(rows: &veredas_portal::peer::PeerRows) -> Vec<(&str, &str)> {
    rows.columns.iter().map(|c| (c.name.as_str(), c.ty.as_str())).collect()
}

#[test]
fn a_select_s_rows_are_paged_typed_and_read_where_the_driver_cannot() {
    let dir = tempfile::tempdir().unwrap();
    let session = session(dir.path());
    let server = serve(session.live(), true);
    let client = PeerClient::new(server.addr.clone());
    let rt = &server.rt;

    // A page, its order the query's, more said to follow; the last page ends it.
    let sql = "SELECT temp, key FROM readings ORDER BY index_ms";
    let first = rt.block_on(client.sql(&SqlQuery { sql, limit: Some(10), ..SqlQuery::default() })).unwrap();
    assert_eq!(names(&first), vec![("temp", "DOUBLE"), ("key", "VARCHAR")]);
    assert_eq!(first.rows, (0..10).map(|i| vec![json!(temp(i)), json!(format!("A{}", i % 3))]).collect::<Vec<_>>());
    assert!(first.truncated);
    let last = rt.block_on(client.sql(&SqlQuery { sql, limit: Some(10), offset: Some(30), ..SqlQuery::default() })).unwrap();
    assert_eq!(last.rows, (30..40).map(|i| vec![json!(temp(i)), json!(format!("A{}", i % 3))]).collect::<Vec<_>>());
    assert!(!last.truncated);
    // 200 rows when none is asked, at most 2 000, at least one.
    let many = "SELECT range AS n FROM range(3000)";
    assert_eq!(rt.block_on(client.sql(&q(many))).unwrap().rows.len(), 200);
    let capped = rt.block_on(client.sql(&SqlQuery { sql: many, limit: Some(5000), ..SqlQuery::default() })).unwrap();
    assert_eq!((capped.rows.len(), capped.truncated, capped.rows[1999][0].clone()), (2000, true, json!(1999)));
    let one = rt.block_on(client.sql(&SqlQuery { sql: many, limit: Some(0), ..SqlQuery::default() })).unwrap();
    assert_eq!((one.rows, one.truncated), (vec![vec![json!(0)]], true));

    // Every form the engine reads as a SELECT: FROM first, a CTE, VALUES, DESCRIBE, SHOW,
    // SUMMARIZE, a trailing semicolon.
    let count = |sql: &str| rt.block_on(client.sql(&q(sql))).unwrap_or_else(|e| panic!("{sql}: {e}"));
    assert_eq!(count("FROM readings").rows.len(), 40);
    assert_eq!(count("WITH warm AS (SELECT * FROM readings WHERE temp > 30) SELECT count(*) AS n FROM warm;").rows, vec![vec![json!(19)]]);
    assert_eq!(count("VALUES (1, 'a'), (2, 'b')").rows, vec![vec![json!(1), json!("a")], vec![json!(2), json!("b")]]);
    assert!(count("DESCRIBE readings").rows.iter().any(|r| r[0] == json!("temp") && r[1] == json!("DOUBLE")));
    assert!(count("SHOW TABLES").rows.iter().any(|r| r[0] == json!("readings")));
    assert_eq!(count("SUMMARIZE SELECT temp FROM readings").rows.len(), 1);

    // The types the driver cannot read as they are: a nanosecond time of day as microseconds
    // (Q130), the others as the engine's own text, a nested nanosecond time too.
    let odd = count(
        "SELECT TIME_NS '12:34:56.123456789' AS t, 340282366920938463463374607431768211455::UHUGEINT AS u, \
         '0101'::BIT AS b, 123456789012345678901234567890::BIGNUM AS g, TIMETZ '12:00:00+02' AS z, \
         [TIME_NS '01:02:03.5'] AS l, 7 AS plain",
    );
    assert_eq!(names(&odd), vec![("t", "TIME"), ("u", "VARCHAR"), ("b", "VARCHAR"), ("g", "VARCHAR"), ("z", "VARCHAR"), ("l", "VARCHAR"), ("plain", "INTEGER")]);
    assert_eq!(odd.rows[0][..5], [json!(45_296_123), json!("340282366920938463463374607431768211455"), json!("0101"), json!("123456789012345678901234567890"), json!("12:00:00+02")]);
    assert!(odd.rows[0][5].as_str().is_some_and(|l| l.contains("01:02:03.5")), "{:?}", odd.rows[0][5]);
    assert_eq!(odd.rows[0][6], json!(7));
    // A nested value as the JSON of its parts, each typed as a cell is: a list, a list of lists,
    // an array, a struct in name order, a map as pairs in its order, a union as its member, a
    // double that is no number as null, times as milliseconds, an interval deep in a struct, an
    // empty list, a null list; a nested type holding one the driver reads wrong as the engine's text.
    let nested = count(
        "SELECT [1, 2] AS l, [[1], []]::INTEGER[][] AS ll, array_value(1, 2, 3) AS a, {'b': 1, 'a': 'x'} AS s, \
         MAP {2: 'two', 1: 'one'} AS m, union_value(n := 5)::UNION(n INTEGER, t VARCHAR) AS u, \
         [1.5, 'NaN'::DOUBLE, NULL] AS f, [TIMESTAMP '2024-01-01 00:00:01', DATE '2024-01-02'] AS ts, []::INTEGER[] AS e, \
         {'x': [{'y': INTERVAL 1 SECOND}]} AS deep, NULL::INTEGER[] AS none, \
         [340282366920938463463374607431768211455::UHUGEINT] AS lu, {'z': TIMETZ '12:00:00+02'} AS sz, ['0101'::BIT] AS lb, \
         [123456789012345678901234567890::BIGNUM] AS lg, {'BITS': 1} AS word",
    );
    assert_eq!(
        names(&nested),
        vec![
            ("l", "INTEGER[]"),
            ("ll", "INTEGER[][]"),
            ("a", "INTEGER[3]"),
            ("s", "STRUCT(b INTEGER, a VARCHAR)"),
            ("m", "MAP(INTEGER, VARCHAR)"),
            ("u", "UNION(n INTEGER, t VARCHAR)"),
            ("f", "DOUBLE[]"),
            ("ts", "TIMESTAMP[]"),
            ("e", "INTEGER[]"),
            ("deep", "STRUCT(x STRUCT(y INTERVAL)[])"),
            ("none", "INTEGER[]"),
            ("lu", "VARCHAR"),
            ("sz", "VARCHAR"),
            ("lb", "VARCHAR"),
            ("lg", "VARCHAR"),
            ("word", "STRUCT(BITS INTEGER)"),
        ]
    );
    assert_eq!(
        nested.rows,
        vec![vec![
            json!([1, 2]),
            json!([[1], []]),
            json!([1, 2, 3]),
            json!({"a": "x", "b": 1}),
            json!([[2, "two"], [1, "one"]]),
            json!(5),
            json!([1.5, null, null]),
            json!([1_704_067_201_000i64, 1_704_153_600_000i64]),
            json!([]),
            json!({"x": [{"y": "P0M0DT1.000000000S"}]}),
            Value::Null,
            json!("[340282366920938463463374607431768211455]"),
            json!("{'z': '12:00:00+02'}"),
            json!("[0101]"),
            json!("[123456789012345678901234567890]"),
            json!({"BITS": 1}),
        ]]
    );
    // A null of the type, and a query yielding no row.
    assert_eq!(count("SELECT NULL::TIME_NS AS t").rows, vec![vec![Value::Null]]);
    let none = count("SELECT temp FROM readings WHERE temp < 0");
    assert_eq!((none.rows.len(), none.truncated, names(&none)), (0, false, vec![("temp", "DOUBLE")]));
    drop(session);
}

#[test]
fn every_statement_but_one_select_is_refused_before_any_of_it_runs() {
    let dir = tempfile::tempdir().unwrap();
    let session = session(dir.path());
    let live = session.live();
    let server = serve(Arc::clone(&live), true);
    let client = PeerClient::new(server.addr.clone());
    let rt = &server.rt;
    let copied = dir.path().join("copied.csv");
    let exported = dir.path().join("exported");
    let attached = dir.path().join("attached.duckdb");
    let threads = |client: &PeerClient| rt.block_on(client.sql(&q("SELECT current_setting('threads') AS t"))).unwrap().rows[0][0].clone();
    let threads_before = threads(&client);
    let statements = [
        "DELETE FROM readings".to_string(),
        "INSERT INTO readings (source) VALUES ('x')".into(),
        "UPDATE readings SET temp = 0".into(),
        "DROP TABLE readings".into(),
        "CREATE TABLE u (a INTEGER)".into(),
        "CREATE VIEW v AS SELECT 1".into(),
        "ALTER TABLE readings ADD COLUMN extra INTEGER".into(),
        format!("COPY readings TO '{}'", copied.display()),
        format!("EXPORT DATABASE '{}'", exported.display()),
        format!("ATTACH '{}' AS other", attached.display()),
        "DETACH memory".into(),
        "SET threads = 1".into(),
        "RESET threads".into(),
        "PRAGMA threads = 1".into(),
        "CALL pragma_version()".into(),
        "INSTALL json".into(),
        "LOAD json".into(),
        "CHECKPOINT".into(),
        "VACUUM".into(),
        "BEGIN TRANSACTION".into(),
        "EXPLAIN SELECT 1".into(),
        "EXPLAIN ANALYZE DELETE FROM readings".into(),
        "SELECT 1; DELETE FROM readings".into(),
        "DELETE FROM readings; SELECT 1".into(),
        "WITH d AS (DELETE FROM readings RETURNING *) SELECT * FROM d".into(),
        "SELECT * FROM query('DELETE FROM readings')".into(),
        format!("SELECT 1'); COPY readings TO '{}'; SELECT ('1", copied.display()),
    ];
    for sql in &statements {
        match rt.block_on(client.sql(&q(sql))) {
            Err(PeerError::Status { code: 400, text }) => assert!(
                text.contains("Expected a single SELECT statement") || text.contains("A CTE needs a SELECT") || text.contains("syntax error"),
                "{sql}: the engine's refusal, said: {text}"
            ),
            other => panic!("{sql}: refused 400, not {other:?}"),
        }
    }
    // Nothing ran: the rows, the catalog, the settings and the drive as they were.
    assert_eq!(total(&live, "readings"), 40);
    let tables: Vec<String> = rt.block_on(client.tables()).unwrap().into_iter().map(|t| t.name).collect();
    assert!(!tables.iter().any(|t| t == "u" || t == "v"), "{tables:?}");
    let columns = rt.block_on(client.sql(&q("SELECT * FROM readings LIMIT 1"))).unwrap().columns;
    assert!(!columns.iter().any(|c| c.name == "extra"));
    assert_eq!(threads(&client), threads_before);
    let databases = rt.block_on(client.sql(&q("SELECT database_name FROM duckdb_databases() WHERE NOT internal"))).unwrap().rows;
    assert_eq!(databases, vec![vec![json!("memory")]]);
    assert!(!copied.exists() && !exported.exists() && !attached.exists());
    // A text that is no SQL is the engine's error, the route answering on.
    assert!(matches!(rt.block_on(client.sql(&q("SELEKT 1"))), Err(PeerError::Status { code: 400, .. })));
    assert!(matches!(rt.block_on(client.sql(&q("SELECT nope FROM readings"))), Err(PeerError::Status { code: 400, .. })));
    assert_eq!(rt.block_on(client.sql(&q("SELECT count(*) FROM readings"))).unwrap().rows, vec![vec![json!(40)]]);
    drop(session);
}

#[test]
fn a_query_past_its_time_is_stopped_and_holds_no_page_behind_it() {
    let dir = tempfile::tempdir().unwrap();
    let session = session(dir.path());
    let server = serve(session.live(), true);
    let client = PeerClient::new(server.addr.clone()).with_timeout(Duration::from_secs(30));
    let rt = &server.rt;
    let endless = "SELECT count(*) FROM range(1000000000000) a, range(1000) b";

    // Stopped at its time, said so, the route answering at once after it.
    let started = Instant::now();
    let r = rt.block_on(client.sql(&SqlQuery { sql: endless, time_limit_ms: Some(300), ..SqlQuery::default() }));
    let took = started.elapsed();
    match r {
        Err(PeerError::Status { code: 504, text }) => assert_eq!(text, "the query ran past 300 ms and was stopped"),
        other => panic!("stopped 504, not {other:?}"),
    }
    assert!(took >= Duration::from_millis(300) && took < Duration::from_secs(10), "{took:?}");
    assert_eq!(rt.block_on(client.sql(&q("SELECT 42 AS n"))).unwrap().rows, vec![vec![json!(42)]]);

    // While one runs, a table's page answers: the query has a connection of its own.
    let heavy = {
        let client = client.clone();
        rt.spawn(async move { client.sql(&SqlQuery { sql: endless, time_limit_ms: Some(4000), ..SqlQuery::default() }).await })
    };
    std::thread::sleep(Duration::from_millis(300));
    let page = rt.block_on(client.table_page(&TablePage { table: "readings", limit: Some(5), ..TablePage::default() })).unwrap();
    assert_eq!(page.rows.len(), 5);
    assert!(!heavy.is_finished(), "the page answered while the query still ran");
    assert!(matches!(rt.block_on(heavy).unwrap(), Err(PeerError::Status { code: 504, .. })));
    drop(session);
}

#[test]
fn the_route_is_its_own_router_and_reads_its_body_bounded() {
    let dir = tempfile::tempdir().unwrap();
    let session = session(dir.path());
    // Not in the router supervisão nests for its page.
    let plain = serve(session.live(), false);
    let r = plain.rt.block_on(PeerClient::new(plain.addr.clone()).sql(&q("SELECT 1")));
    assert!(matches!(r, Err(PeerError::Status { code: 404, .. })), "{r:?}");

    let server = serve(session.live(), true);
    let addr: std::net::SocketAddr = server.addr.parse().unwrap();
    let raw = |body: &str| -> (u16, String) {
        use std::io::{Read, Write};
        let mut s = std::net::TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let head = format!("POST /api/sql HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n", body.len());
        s.write_all(head.as_bytes()).unwrap();
        let _ = s.write_all(body.as_bytes());
        let mut out = Vec::new();
        let _ = s.read_to_end(&mut out);
        let text = String::from_utf8_lossy(&out).into_owned();
        (text.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0), text)
    };
    let (code, text) = raw("not json");
    assert_eq!(code, 400, "{text}");
    assert!(text.contains("the body is not a query"), "{text}");
    let (code, _) = raw(&json!({ "sql": format!("SELECT '{}'", "x".repeat(70_000)) }).to_string());
    assert_eq!(code, 413);
    let (code, text) = raw(&json!({ "sql": "SELECT 1 AS one" }).to_string());
    assert_eq!(code, 200, "{text}");
    drop(session);
}

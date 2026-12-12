//! The store's explorer (C-262), driven through the window as a person drives it, over a real
//! portal instance of the project (its executable beside Oficina's): the store's tables listed, a
//! rule's table paged, a query run and a statement refused, cells drawn as plain text with nulls
//! apart, an earlier answer come late dropped, a failure to join said in portal's words, and CSV
//! exported with formula cells neutralised, a table whole whatever its stamps and whatever arrives
//! meanwhile, a view's rows of no time among them.

use crate::common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{Shell, X};

const PANE: &str = "oficina/storePane";

fn item(name: &str) -> String {
    format!("{PANE}/{name}")
}

const PROJECT: &str = "\
format = \"veredas-project\"
version = 1
name = \"the store\"

[[log]]
id = \"plant\"
file = \"plant.log\"

[[rule]]
name = \"notes\"
pattern = \"^note (?P<n>\\\\d+) (?P<text>.*)$\"
types = { n = \"int\" }
";

/// The same, its log's lines stamped (`2026-12-12 21:00:00.250 note …`), a note's time its stamp
/// read as UTC: a log written in another zone's time stands ahead of the clock or behind it.
const STAMPED: &str = "\
format = \"veredas-project\"
version = 1
name = \"the store\"

[[log]]
id = \"plant\"
file = \"plant.log\"
timestamp = { pattern = \"^(?P<ts>\\\\S+ \\\\S+)\", formats = [\"%Y-%m-%d %H:%M:%S%.3f\"] }

[[rule]]
name = \"notes\"
pattern = \"note (?P<n>\\\\d+) (?P<text>.*)$\"
types = { n = \"int\" }
";

fn portal() {
    let exe = Path::new(env!("CARGO_BIN_EXE_veredas-oficina")).with_file_name(if cfg!(windows) { "veredas-portal.exe" } else { "veredas-portal" });
    assert!(exe.is_file(), "portal's executable is not built beside Oficina's ({}): cargo build -p veredas-portal --bin veredas-portal", exe.display());
}

fn append(log: &Path, lines: &[String]) {
    let mut f = std::fs::OpenOptions::new().append(true).open(log).expect("the log");
    for l in lines {
        f.write_all(l.as_bytes()).expect("a line");
        f.write_all(b"\n").expect("its end");
    }
    f.flush().expect("flushed");
}

struct Store {
    dir: tempfile::TempDir,
    home: tempfile::TempDir,
}

impl Store {
    fn new() -> Store {
        Store::with(PROJECT)
    }

    fn with(project: &str) -> Store {
        portal();
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
        std::fs::write(dir.path().join("project.toml"), project).expect("the project");
        std::fs::write(dir.path().join("plant.log"), "").expect("a log");
        Store { dir, home: tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home") }
    }

    fn start(&self) -> Shell {
        let cache = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache"))).expect("a cache folder");
        let (home, cache) = (self.home.path().display().to_string(), cache.display().to_string());
        let shell = Shell::start(&[self.dir.path().to_str().expect("a UTF-8 path")], &[("HOME", &home), ("XDG_CACHE_HOME", &cache)]);
        shell.invoke("oficina/area", "showStore", &[]);
        shell
    }
}

/// Read the store's list again until `ok` holds for it; the list.
fn listed(shell: &Shell, ok: impl Fn(&[String]) -> bool, what: &str) -> Vec<String> {
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        shell.wait_for(&item("readStore"), "enabled", "true");
        shell.click(&item("readStore"));
        shell.wait_for(&item("readStore"), "enabled", "true");
        let tables: Vec<String> = serde_json::from_str(&shell.invoke(PANE, "tablesJson", &[]).str().to_string()).expect("the list");
        if ok(&tables) {
            return tables;
        }
        assert!(Instant::now() < until, "{what}: {tables:?}; the status: {}", shell.property(&item("storeStatus"), "text"));
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Wait for the next answer after `act`: the pane's count of answers moved on.
fn answered(shell: &Shell, act: impl Fn()) {
    let before: i64 = shell.property(PANE, "answers").parse().expect("a count");
    act();
    shell.wait_until(PANE, "answers", Duration::from_secs(60), |n| n.parse::<i64>().is_ok_and(|n| n > before), "an answer");
}

/// The grid's rows: each row's cells as drawn and which of them are null.
fn grid(shell: &Shell) -> Vec<(Vec<String>, Vec<bool>)> {
    shell.invoke(PANE, "describeAll", &[]);
    serde_json::from_str(&shell.property(PANE, "rowsJson")).expect("the rows")
}

fn columns(shell: &Shell) -> Vec<String> {
    serde_json::from_str(shell.invoke(PANE, "columnsJson", &[]).str()).expect("the columns")
}

/// A file's URL, as a save dialog answers.
fn url(path: &Path) -> String {
    let p = path.display().to_string().replace('\\', "/");
    if p.starts_with('/') { format!("file://{p}") } else { format!("file:///{p}") }
}

/// The notes the test writes: five that try the drawing and the CSV, then plain ones to 450.
fn notes() -> Vec<String> {
    let mut lines = vec![
        "note 1 =SUM(A1)".to_string(),
        "note 2 -12".to_string(),
        "note 3 a,b \"q\"".to_string(),
        "note 4 \u{1b}[31mred".to_string(),
        "note 5 plain".to_string(),
    ];
    lines.extend((6..=450).map(|n| format!("note {n} row {n}")));
    lines
}

/// The window on a store holding the 450 notes, its list read.
fn with_notes(t: &Store) -> (Shell, usize) {
    let shell = t.start();
    listed(&shell, |t| !t.is_empty(), "the store's list");
    append(&t.dir.path().join("plant.log"), &notes());
    let tables = listed(&shell, |t| t.iter().any(|x| x == "notes (base, 8 columns, 450 rows)"), "the notes, all 450");
    assert!(tables.contains(&"samples (samples, 8 columns, 0 rows)".to_string()), "{tables:?}");
    let at = tables.iter().position(|x| x.starts_with("notes ")).expect("the notes");
    (shell, at)
}

fn query(shell: &Shell, sql: &str) {
    shell.retype(&item("queryText"), sql);
    shell.wait_for(&item("queryText"), "text", sql);
    answered(shell, || shell.click(&item("runQuery")));
}

/// The cell of column `c` in each row of the grid.
fn column(rows: &[(Vec<String>, Vec<bool>)], c: usize) -> Vec<String> {
    rows.iter().map(|(cells, _)| cells[c].clone()).collect()
}

#[test]
fn the_store_is_listed_a_table_paged_and_its_cells_drawn_as_plain_text() {
    let t = Store::new();
    let (shell, at) = with_notes(&t);
    shell.expect(&item("storeStatus"), "text", "2 tables and views", "");
    answered(&shell, || {
        shell.invoke(PANE, "pickTable", &[X::Int(at as i64)]);
    });
    shell.expect_value(|| columns(&shell), &["source: VARCHAR", "key: VARCHAR", "index_ms: BIGINT", "ts: TIMESTAMP", "arrival_ms: BIGINT", "seq: UBIGINT", "n: BIGINT", "text: VARCHAR"], "");
    shell.expect(&item("storeColumn6"), "text", "n: BIGINT", "the header drawn");
    shell.expect(&item("pageSaid"), "text", "table notes: rows 1 to 200 of 450", "");
    let rows = grid(&shell);
    assert_eq!(rows.len(), 200);
    let first: Vec<String> = (251..=450).rev().map(|n| n.to_string()).collect();
    assert_eq!(column(&rows, 6), first, "newest first");
    assert_eq!(rows[0].1, [false, true, false, false, false, false, false, false], "the key a null");
    assert_eq!(rows[0].0[1], "null");
    shell.expect(&item("storeRow0/storeCell1"), "drawnNull", "true", "a null drawn apart");
    shell.expect(&item("storeRow0/storeCell7"), "drawnNull", "false", "");
    shell.expect(&item("storeRow0/storeCell7"), "textFormat", "PlainText", "a cell is plain text");
    shell.expect(&item("previousPage"), "enabled", "false", "");
    answered(&shell, || shell.click(&item("nextPage")));
    shell.expect(&item("pageSaid"), "text", "table notes: rows 201 to 400 of 450", "");
    shell.expect_value(|| column(&grid(&shell), 6), &(51..=250).rev().map(|n| n.to_string()).collect::<Vec<_>>(), "");
    answered(&shell, || shell.click(&item("nextPage")));
    shell.expect(&item("pageSaid"), "text", "table notes: rows 401 to 450 of 450", "");
    shell.expect(&item("nextPage"), "enabled", "false", "the last page");
    let rows = grid(&shell);
    assert_eq!(column(&rows, 6), (1..=50).rev().map(|n| n.to_string()).collect::<Vec<_>>());
    let text = column(&rows, 7);
    assert_eq!(text[46..], ["\u{241b}[31mred", "a,b \"q\"", "-12", "=SUM(A1)"], "a text's escapes drawn as pictures");
    answered(&shell, || shell.click(&item("previousPage")));
    shell.expect(&item("pageSaid"), "text", "table notes: rows 201 to 400 of 450", "");
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

#[test]
fn a_query_runs_through_the_read_only_route_and_a_statement_is_refused() {
    let t = Store::new();
    let (shell, _) = with_notes(&t);
    query(&shell, "SELECT n, text FROM notes WHERE n <= 5 ORDER BY n");
    shell.expect_value(|| columns(&shell), &["n: BIGINT", "text: VARCHAR"], "");
    shell.expect(&item("pageSaid"), "text", "the query: rows 1 to 5, the last", "");
    let rows = grid(&shell);
    assert_eq!(column(&rows, 0), ["1", "2", "3", "4", "5"]);
    assert_eq!(column(&rows, 1), ["=SUM(A1)", "-12", "a,b \"q\"", "\u{241b}[31mred", "plain"]);
    // A null apart from an empty text.
    query(&shell, "SELECT NULL AS nothing, '' AS empty, -1.5 AS neg, true AS yes");
    shell.expect_value(|| grid(&shell), &[(vec!["null".to_string(), String::new(), "-1.5".to_string(), "true".to_string()], vec![true, false, false, false])], "");
    // A list and a record as portal sends them: the JSON of their parts (portal's C-041, C-100),
    // drawn as its text.
    query(&shell, "SELECT [1, 2] AS l, {'a': 1} AS r");
    shell.expect_value(|| columns(&shell), &["l: INTEGER[]", "r: STRUCT(a INTEGER)"], "");
    shell.expect_value(|| grid(&shell), &[(vec!["[1,2]".to_string(), "{\"a\":1}".to_string()], vec![false, false])], "as portal sends them");
    // Next disabled on a last page that is full, by portal's word that nothing follows.
    query(&shell, "SELECT n FROM notes WHERE n <= 400 ORDER BY n");
    shell.expect(&item("pageSaid"), "text", "the query: rows 1 to 200, more follow", "");
    answered(&shell, || shell.click(&item("nextPage")));
    shell.expect(&item("pageSaid"), "text", "the query: rows 201 to 400, the last", "");
    shell.expect(&item("nextPage"), "enabled", "false", "the last page, full");
    // Paged by offset.
    query(&shell, "SELECT n FROM notes ORDER BY n");
    shell.expect(&item("pageSaid"), "text", "the query: rows 1 to 200, more follow", "");
    answered(&shell, || shell.click(&item("nextPage")));
    shell.expect(&item("pageSaid"), "text", "the query: rows 201 to 400, more follow", "");
    answered(&shell, || shell.click(&item("nextPage")));
    shell.expect(&item("pageSaid"), "text", "the query: rows 401 to 450, the last", "");
    shell.expect_value(|| column(&grid(&shell), 0), &(401..=450).map(|n| n.to_string()).collect::<Vec<_>>(), "");
    shell.expect(&item("nextPage"), "enabled", "false", "");
    // Anything but one SELECT refused in portal's words, the grid as it was, the table whole; the
    // refusal said until the next answer, a page's among them.
    query(&shell, "DELETE FROM notes");
    let refusal = "the portal answered 400: Parser Error: Expected a single SELECT statement\n\nLINE 1: DESCRIBE SELECT * FROM query('DELETE FROM notes')\n                               ^";
    shell.expect(&item("storeRefusal"), "text", refusal, "portal's refusal, in its words");
    shell.expect_shown(&item("storeRefusal"), true, "");
    shell.expect(&item("pageSaid"), "text", "the query: rows 401 to 450, the last", "the grid as it was");
    answered(&shell, || shell.click(&item("previousPage")));
    shell.expect(&item("pageSaid"), "text", "the query: rows 201 to 400, more follow", "the page before");
    shell.expect_shown(&item("storeRefusal"), false, "the refusal gone with the page's answer");
    query(&shell, "DELETE FROM notes");
    shell.expect_shown(&item("storeRefusal"), true, "refused again");
    query(&shell, "SELECT count(*) AS c FROM notes");
    shell.expect_value(|| column(&grid(&shell), 0), &["450"], "nothing deleted");
    shell.expect_shown(&item("storeRefusal"), false, "the refusal gone with the next answer");
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

#[test]
fn what_the_grid_shows_is_exported_as_csv_its_formula_cells_neutralised() {
    let t = Store::new();
    let (shell, at) = with_notes(&t);
    let out = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder");
    // The export's end, in its words.
    let export = |file: &Path| -> String {
        let before = shell.property(&item("exportStatus"), "text");
        assert_eq!(shell.act(PANE, "exportAt", &[X::Str(url(file))]), X::Bool(true));
        shell.wait_until(&item("exportStatus"), "text", Duration::from_secs(60), |s| s != before && !s.starts_with("exporting"), "the export's end")
    };
    // A query's rows: neutralised, quoted, a null empty, numbers and booleans as portal sends them.
    query(&shell, "SELECT n, text FROM notes WHERE n <= 5 ORDER BY n");
    let file = out.path().join("notes.csv");
    let said = export(&file);
    assert_eq!(said, format!("5 rows written to {}", file.display()));
    assert_eq!(std::fs::read_to_string(&file).expect("the CSV"), "n,text\n1,'=SUM(A1)\n2,'-12\n3,\"a,b \"\"q\"\"\"\n4,\u{1b}[31mred\n5,plain\n");
    query(&shell, "SELECT -12 AS neg, NULL AS nothing, true AS yes, '@x' AS at");
    let file = out.path().join("one.csv");
    let said = export(&file);
    assert_eq!(said, format!("1 row written to {}", file.display()));
    assert_eq!(std::fs::read_to_string(&file).expect("the CSV"), "neg,nothing,yes,at\n-12,,true,'@x\n");
    // A table, every row of it read past the grid's page.
    answered(&shell, || {
        shell.invoke(PANE, "pickTable", &[X::Int(at as i64)]);
    });
    let file = out.path().join("table.csv");
    let said = export(&file);
    assert_eq!(said, format!("450 rows written to {}", file.display()));
    let text = std::fs::read_to_string(&file).expect("the CSV");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 451);
    assert_eq!(lines[0], "source,key,index_ms,ts,arrival_ms,seq,n,text");
    let ns: Vec<String> = lines[1..].iter().map(|l| l.split(',').nth(6).expect("n").to_string()).collect();
    assert_eq!(ns, (1..=450).rev().map(|n| n.to_string()).collect::<Vec<_>>(), "every row, newest first");
    // Past one of portal's pages: 4 500 rows of a query, read 2 000 at a time, byte for byte.
    query(&shell, "SELECT i FROM range(4500) t(i) ORDER BY i");
    let file = out.path().join("many.csv");
    let said = export(&file);
    assert_eq!(said, format!("4500 rows written to {}", file.display()));
    let want: String = std::iter::once("i\n".to_string()).chain((0..4500).map(|i| format!("{i}\n"))).collect();
    assert!(std::fs::read_to_string(&file).expect("the CSV") == want, "the 4 500 rows, each once, in order");
    // A file written whole but not moved over its place (a folder stands there): said, its part
    // file removed.
    let file = out.path().join("taken.csv");
    std::fs::create_dir(&file).expect("a folder in the way");
    let said = export(&file);
    assert!(said.starts_with(&format!("not exported to {}: ", file.display())), "{said}");
    assert!(!file.with_extension("csv.part").exists(), "the part file removed");
    std::fs::remove_dir(&file).expect("the folder taken away");
    // A file that cannot be written: said, nothing left behind.
    let file = out.path().join("missing").join("x.csv");
    let said = export(&file);
    assert!(said.starts_with(&format!("not exported to {}: ", file.display())), "{said}");
    assert!(!file.exists() && !file.with_extension("csv.part").exists());
    assert!(std::fs::read_dir(out.path()).expect("the folder").all(|e| !e.expect("an entry").path().to_string_lossy().ends_with(".part")), "no part file left");
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

/// An answer to an earlier ask, come after a later one's, is dropped: a slow query asked, then a
/// table picked before it answers; the table's page stays when the query's answer comes.
#[test]
fn an_answer_to_an_earlier_ask_come_late_is_dropped() {
    let t = Store::new();
    let (shell, at) = with_notes(&t);
    let slow = "SELECT count(*) AS c FROM range(300000000) t(i) WHERE i % 7 = 3";
    let began = Instant::now();
    answered(&shell, || shell.retype(&item("queryText"), slow));
    let took = began.elapsed();
    shell.expect(&item("pageSaid"), "text", "the query: rows 1 to 1, the last", "the slow query's answer");
    assert!(took >= Duration::from_millis(500), "a query slow enough to answer after a table's page: {took:?}");
    shell.retype(&item("queryText"), slow);
    answered(&shell, || {
        shell.invoke(PANE, "pickTable", &[X::Int(at as i64)]);
    });
    shell.expect(&item("pageSaid"), "text", "table notes: rows 1 to 200 of 450", "the later ask's answer");
    // The query's answer comes in about the time it took; it is not drawn.
    std::thread::sleep(took + Duration::from_secs(2));
    shell.expect(&item("pageSaid"), "text", "table notes: rows 1 to 200 of 450", "the earlier answer dropped");
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

/// A failure to join the instance is said in portal's words: a rule whose pattern portal refuses
/// stops the project's reading, the status saying the project file and portal's own refusal.
#[test]
fn a_failure_to_join_is_said_in_portal_s_words() {
    let text = PROJECT.replace("^note (?P<n>\\\\d+) (?P<text>.*)$", "(unclosed");
    assert_ne!(text, PROJECT, "the pattern replaced");
    let t = Store::with(&text);
    let project = t.dir.path().join("project.toml");
    let Err(refused) = veredas_portal::project::load(&text, t.dir.path()) else { panic!("a rule portal refuses") };
    let shell = t.start();
    shell.wait_for(&item("readStore"), "enabled", "true");
    shell.click(&item("readStore"));
    shell.expect(&item("storeStatus"), "text", &format!("cannot join the portal instance: {}: {refused}", project.display()), "portal's words");
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

fn now_ms() -> i64 {
    i64::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("after 1970").as_millis()).expect("in range")
}

/// `ms` as `%Y-%m-%d %H:%M:%S%.3f` in UTC.
fn stamp(ms: i64) -> String {
    let (secs, milli) = (ms.div_euclid(1000), ms.rem_euclid(1000));
    let (days, of_day) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}.{milli:03}", of_day / 3600, of_day % 3600 / 60, of_day % 60)
}

/// The export of what the grid shows to `file`; its end, in its words.
fn export_to(shell: &Shell, file: &Path) -> String {
    let before = shell.property(&item("exportStatus"), "text");
    assert_eq!(shell.act(PANE, "exportAt", &[X::Str(url(file))]), X::Bool(true));
    shell.wait_until(&item("exportStatus"), "text", Duration::from_secs(120), |s| s != before && !s.starts_with("exporting"), "the export's end")
}

/// The window on `t`'s store, `lines` written once its list is read, the notes table shown with its
/// `rows` rows listed and its first page drawn.
fn notes_shown(t: &Store, lines: &[String], rows: usize) -> Shell {
    let shell = t.start();
    listed(&shell, |t| !t.is_empty(), "the store's list");
    append(&t.dir.path().join("plant.log"), lines);
    let listed_as = format!("notes (base, 8 columns, {rows} rows)");
    let tables = listed(&shell, |t| t.contains(&listed_as), "the notes");
    let at = tables.iter().position(|x| *x == listed_as).expect("the notes");
    answered(&shell, || {
        shell.invoke(PANE, "pickTable", &[X::Int(i64::try_from(at).expect("a place"))]);
    });
    shell.expect(&item("pageSaid"), "text", &format!("table notes: rows 1 to 200 of {rows}"), "the table shown");
    shell
}

/// The `n` of each row of an exported table's CSV, in the file's order.
fn notes_written(file: &Path) -> Vec<i64> {
    std::fs::read_to_string(file).expect("the CSV").lines().skip(1).map(|l| l.split(',').nth(6).expect("n").parse().expect("a number")).collect()
}

/// A table whose notes are stamped an hour ahead of the clock (a log written in local time east of
/// UTC, read as UTC) is exported whole, newest first: no bound of the machine's clock cuts it.
#[test]
fn a_table_stamped_ahead_of_the_clock_is_exported_whole() {
    let t = Store::with(STAMPED);
    let ahead = now_ms() + 3_600_000;
    let lines: Vec<String> = (1..=450).map(|n| format!("{} note {n} row {n}", stamp(ahead + n))).collect();
    let shell = notes_shown(&t, &lines, 450);
    let out = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder");
    let file = out.path().join("ahead.csv");
    let said = export_to(&shell, &file);
    assert_eq!(said, format!("450 rows written to {}", file.display()));
    assert_eq!(notes_written(&file), (1..=450).rev().collect::<Vec<_>>(), "every note, newest first");
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

/// A table of `n0` notes (`line(n)` the n-th) exported while notes keep arriving, 20 every 5 ms
/// from 300 ms before the export to its end: the `n` of each row written, and the last note written
/// to the log.
fn export_while_notes_arrive(t: &Store, line: impl Fn(i64) -> String + Send + Sync + 'static, n0: i64) -> (Vec<i64>, i64) {
    let lines: Vec<String> = (1..=n0).map(&line).collect();
    let shell = notes_shown(t, &lines, usize::try_from(n0).expect("a count"));
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let log = t.dir.path().join("plant.log");
    let writer = {
        let stop = std::sync::Arc::clone(&stop);
        std::thread::spawn(move || {
            let mut n = n0 + 1;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                append(&log, &(n..n + 20).map(&line).collect::<Vec<_>>());
                n += 20;
                std::thread::sleep(Duration::from_millis(5));
            }
            n - 1
        })
    };
    std::thread::sleep(Duration::from_millis(300));
    let out = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder");
    let file = out.path().join("moving.csv");
    let said = export_to(&shell, &file);
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let last = writer.join().expect("the writer");
    let written = notes_written(&file);
    assert_eq!(said, format!("{} rows written to {}", written.len(), file.display()));
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
    (written, last)
}

/// What an export of notes arriving meanwhile wrote: each note at most once, the table as it
/// stood (every note from 1 to `n0`), newest first, and what arrived later only as a run of the
/// newest notes, with no gap below it.
fn written_once_newest_first(written: &[i64], n0: i64, last: i64) {
    let mut seen = std::collections::BTreeSet::new();
    let twice: Vec<i64> = written.iter().filter(|n| !seen.insert(**n)).copied().collect();
    assert!(twice.is_empty(), "{} notes written twice, the first {:?}", twice.len(), &twice[..twice.len().min(10)]);
    assert!(written.windows(2).all(|w| w[0] > w[1]), "newest first");
    assert!((1..=n0).all(|n| seen.contains(&n)), "every note the table held when the export began");
    let newest = written.first().copied().unwrap_or_default();
    assert!(newest <= last && written.len() == usize::try_from(newest).expect("a count"), "notes 1 to {newest} and no other ({} rows; the log reached {last})", written.len());
}

/// Notes arriving while a table is exported (a log of no stamps: each note's time its arrival)
/// shift no page: none written twice, none of the table's left out.
#[test]
fn notes_arriving_while_a_table_is_exported_shift_no_page() {
    let t = Store::new();
    let (written, last) = export_while_notes_arrive(&t, |n| format!("note {n} row {n}"), 30_000);
    written_once_newest_first(&written, 30_000, last);
}

/// So too where the log's stamps stand a day behind the clock (a log read from a day back, its
/// lines' times their stamps).
#[test]
fn notes_stamped_behind_the_clock_arriving_while_a_table_is_exported_shift_no_page() {
    let t = Store::with(STAMPED);
    let base = now_ms() - 86_400_000;
    let (written, last) = export_while_notes_arrive(&t, move |n| format!("{} note {n} row {n}", stamp(base + n)), 30_000);
    written_once_newest_first(&written, 30_000, last);
}

/// A view whose time is missing on some rows, every third note's, is exported whole: its 3 000 rows
/// that have a time newest first, read by time past one of portal's pages, then its 1 500 of no
/// time, which portal's engine sorts after them and a bound by time leaves out. A view whose time
/// column holds no integer (floating point) is read by offset, whole too.
#[test]
fn a_view_s_rows_of_no_time_are_exported_after_the_others() {
    let views = format!(
        "{PROJECT}\n[[table]]\nname = \"gaps\"\nsql = \"SELECT CASE WHEN n % 3 = 0 THEN NULL ELSE index_ms END AS index_ms, n, text FROM notes\"\n\n[[table]]\nname = \"floats\"\nsql = \"SELECT CAST(index_ms AS DOUBLE) AS index_ms, n, text FROM notes\"\n"
    );
    let t = Store::with(&views);
    let lines: Vec<String> = (1..=4500).map(|n| format!("note {n} row {n}")).collect();
    let shell = notes_shown(&t, &lines, 4500);
    let tables = listed(&shell, |t| t.iter().any(|x| x.starts_with("gaps (")) && t.iter().any(|x| x.starts_with("floats (")), "the views");
    let out = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder");
    let timed = (1..=4500).rev().filter(|n| n % 3 != 0);
    let untimed = (1..=4500).rev().filter(|n| n % 3 == 0);
    for (view, want) in [("gaps", timed.chain(untimed).collect::<Vec<i64>>()), ("floats", (1..=4500).rev().collect())] {
        let at = tables.iter().position(|x| x.starts_with(&format!("{view} ("))).expect("the view");
        answered(&shell, || {
            shell.invoke(PANE, "pickTable", &[X::Int(i64::try_from(at).expect("a place"))]);
        });
        shell.expect(&item("pageSaid"), "text", &format!("table {view}: rows 1 to 200 of 4500"), "the view shown");
        let file = out.path().join(format!("{view}.csv"));
        let said = export_to(&shell, &file);
        assert_eq!(said, format!("4500 rows written to {}", file.display()));
        let text = std::fs::read_to_string(&file).expect("the CSV");
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some("index_ms,n,text"), "{view}");
        let rows: Vec<(bool, i64)> = lines.map(|l| (l.starts_with(','), l.split(',').nth(1).expect("n").parse().expect("a number"))).collect();
        assert_eq!(rows.iter().map(|(_, n)| *n).collect::<Vec<_>>(), want, "{view}: every row once, in portal's order");
        assert!(rows.iter().all(|(untimed, n)| *untimed == (view == "gaps" && n % 3 == 0)), "{view}: a time where the view has one");
    }
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}


/// A view's rows of no time, six pages of them, exported while notes with a time arrive
/// (each moving the rows of no time one further, between the count that places a page and the
/// page too): each row the view held when the export began written once, what arrived at most
/// once, the rows that have a time newest first and before the rows of no time.
#[test]
fn a_view_s_rows_of_no_time_exported_while_notes_arrive_are_each_written_once() {
    let views = format!("{PROJECT}\n[[table]]\nname = \"old\"\nsql = \"SELECT CASE WHEN n <= 12000 THEN NULL ELSE index_ms END AS index_ms, n, text FROM notes\"\n");
    let t = Store::with(&views);
    let n0: i64 = 12_500;
    let line = |n: i64| format!("note {n} row {n}");
    let shell = notes_shown(&t, &(1..=n0).map(line).collect::<Vec<_>>(), 12_500);
    let tables = listed(&shell, |t| t.iter().any(|x| x.starts_with("old (")), "the view");
    let at = tables.iter().position(|x| x.starts_with("old (")).expect("the view");
    answered(&shell, || {
        shell.invoke(PANE, "pickTable", &[X::Int(i64::try_from(at).expect("a place"))]);
    });
    shell.expect(&item("pageSaid"), "text", "table old: rows 1 to 200 of 12500", "the view shown");
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let log = t.dir.path().join("plant.log");
    let writer = {
        let stop = std::sync::Arc::clone(&stop);
        std::thread::spawn(move || {
            let mut n = n0 + 1;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                append(&log, &(n..n + 50).map(line).collect::<Vec<_>>());
                n += 50;
                std::thread::sleep(Duration::from_millis(5));
            }
            n - 1
        })
    };
    std::thread::sleep(Duration::from_millis(300));
    let out = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder");
    let file = out.path().join("old.csv");
    let said = export_to(&shell, &file);
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let last = writer.join().expect("the writer");
    let text = std::fs::read_to_string(&file).expect("the CSV");
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("index_ms,n,text"));
    let rows: Vec<(Option<i64>, i64)> = lines
        .map(|l| {
            let mut cells = l.split(',');
            let time = cells.next().filter(|c| !c.is_empty()).map(|c| c.parse().expect("a time"));
            (time, cells.next().expect("n").parse().expect("a number"))
        })
        .collect();
    assert_eq!(said, format!("{} rows written to {}", rows.len(), file.display()));
    let mut seen = std::collections::BTreeMap::<i64, usize>::new();
    for (_, n) in &rows {
        *seen.entry(*n).or_default() += 1;
    }
    let twice: Vec<i64> = seen.iter().filter(|(_, c)| **c > 1).map(|(n, _)| *n).collect();
    assert!(twice.is_empty(), "{} rows written twice, the first {:?}", twice.len(), &twice[..twice.len().min(10)]);
    let missing: Vec<i64> = (1..=n0).filter(|n| !seen.contains_key(n)).collect();
    assert!(missing.is_empty(), "{} rows left out, the first {:?}", missing.len(), &missing[..missing.len().min(10)]);
    assert!(seen.keys().all(|n| *n <= last), "no row but the notes ({last} in the log)");
    assert!(rows.iter().all(|(time, n)| time.is_none() == (*n <= 12_000)), "a time where the view has one");
    let timed = rows.iter().take_while(|(time, _)| time.is_some()).count();
    assert_eq!(rows[timed..].iter().filter(|(time, _)| time.is_some()).count(), 0, "the rows of no time after the others");
    assert!(rows[..timed].windows(2).all(|w| w[0].0 >= w[1].0), "newest first");
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

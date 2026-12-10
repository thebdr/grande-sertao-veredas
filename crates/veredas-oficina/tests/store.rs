//! The store's explorer (C-262), driven through the window as a person drives it, over a real
//! portal instance of the project (its executable beside Oficina's): the store's tables listed, a
//! rule's table paged, a query run and a statement refused, cells drawn as plain text with nulls
//! apart, and CSV exported with formula cells neutralised.

mod common;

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
        portal();
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
        std::fs::write(dir.path().join("project.toml"), PROJECT).expect("the project");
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
    // Paged by offset.
    query(&shell, "SELECT n FROM notes ORDER BY n");
    shell.expect(&item("pageSaid"), "text", "the query: rows 1 to 200, more follow", "");
    answered(&shell, || shell.click(&item("nextPage")));
    shell.expect(&item("pageSaid"), "text", "the query: rows 201 to 400, more follow", "");
    answered(&shell, || shell.click(&item("nextPage")));
    shell.expect(&item("pageSaid"), "text", "the query: rows 401 to 450, the last", "");
    shell.expect_value(|| column(&grid(&shell), 0), &(401..=450).map(|n| n.to_string()).collect::<Vec<_>>(), "");
    shell.expect(&item("nextPage"), "enabled", "false", "");
    // Anything but one SELECT refused in portal's words, the grid as it was, the table whole.
    query(&shell, "DELETE FROM notes");
    let said = shell.wait_until(&item("storeRefusal"), "text", Duration::from_secs(10), |t| !t.is_empty(), "portal's refusal");
    shell.expect_shown(&item("storeRefusal"), true, "");
    shell.expect(&item("pageSaid"), "text", "the query: rows 401 to 450, the last", "the grid as it was");
    query(&shell, "SELECT count(*) AS c FROM notes");
    shell.expect_value(|| column(&grid(&shell), 0), &["450"], &format!("nothing deleted ({said})"));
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
    // A file that cannot be written: said, nothing left behind.
    let file = out.path().join("missing").join("x.csv");
    let said = export(&file);
    assert!(said.starts_with(&format!("not exported to {}: ", file.display())), "{said}");
    assert!(!file.exists() && !file.with_extension("csv.part").exists());
    assert!(std::fs::read_dir(out.path()).expect("the folder").all(|e| !e.expect("an entry").path().to_string_lossy().ends_with(".part")), "no part file left");
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

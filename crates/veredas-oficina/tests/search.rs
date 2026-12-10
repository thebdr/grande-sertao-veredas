//! Grep over logs at rest (C-261), driven through the window as a person drives it: the project's
//! logs listed as portal's reader reads the project file, searched where they lie by portal's
//! search (a file, and a family resolved at each search in portal's rotation order), the hits drawn
//! under their files with their numbers and their matches marked, context and breaks as grep draws
//! them, the query shaped by the form, refusals and unreadable files said, the caps, a stop, and the
//! copy exactly or as grep prints it.

mod common;

use std::path::Path;
use std::time::Duration;

use common::{CONTROL, KEY_A, KEY_BACKSPACE, Shell, X};
use veredas_portal::{ActiveMode, FamilySpec};

const PANE: &str = "oficina/searchPane";

fn item(name: &str) -> String {
    format!("{PANE}/{name}")
}

/// A row of the search as the model holds it: kind, file, number, matching, pieces (each text and
/// whether a match), characters more, why, a file's matches (-1 until done).
#[derive(Debug, PartialEq)]
struct Row {
    kind: String,
    file: String,
    number: String,
    matching: bool,
    pieces: Vec<(String, bool)>,
    more: i64,
    why: String,
    matches: i64,
}

fn rows(shell: &Shell) -> Vec<Row> {
    shell.invoke(PANE, "describeAll", &[]);
    let v: Vec<serde_json::Value> = serde_json::from_str(&shell.property(PANE, "allRowsJson")).expect("the rows");
    v.iter()
        .map(|r| Row {
            kind: r[0].as_str().expect("a kind").to_string(),
            file: r[1].as_str().expect("a file").to_string(),
            number: r[2].as_str().expect("a number").to_string(),
            matching: r[3].as_bool().expect("matching"),
            pieces: serde_json::from_str(r[4].as_str().expect("pieces")).expect("pieces read"),
            more: r[5].as_i64().expect("more"),
            why: r[6].as_str().expect("why").to_string(),
            matches: r[7].as_i64().expect("matches"),
        })
        .collect()
}

/// The numbers of the matching lines of `file` among the rows.
fn matched(rows: &[Row], file: &str) -> Vec<u64> {
    rows.iter().filter(|r| r.kind == "line" && r.matching && r.file == file).map(|r| r.number.parse().expect("a number")).collect()
}

fn head(file: &str, matches: i64) -> Row {
    Row { kind: "file".into(), file: file.into(), number: String::new(), matching: false, pieces: vec![], more: 0, why: String::new(), matches }
}

fn line(file: &str, number: u64, matching: bool, pieces: &[(&str, bool)]) -> Row {
    Row {
        kind: "line".into(),
        file: file.into(),
        number: number.to_string(),
        matching,
        pieces: pieces.iter().map(|(t, m)| (t.to_string(), *m)).collect(),
        more: 0,
        why: String::new(),
        matches: -1,
    }
}

fn gap(file: &str) -> Row {
    Row { kind: "break".into(), file: file.into(), number: String::new(), matching: false, pieces: vec![], more: 0, why: String::new(), matches: -1 }
}

/// A project folder with `project.toml` naming `logs` (each a `[[log]]` table's body) and the
/// files written.
fn project(logs: &[&str], files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
    let mut text = String::from("format = \"veredas-project\"\nversion = 1\nname = \"the search\"\n");
    for l in logs {
        text.push_str(&format!("\n[[log]]\n{l}\n"));
    }
    std::fs::write(dir.path().join("project.toml"), text).expect("the project file");
    for (name, bytes) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("its folder");
        std::fs::write(path, bytes).expect("a file");
    }
    dir
}

/// The window on `dir`, its Search pane in front, its logs listed.
fn start(dir: &Path, home: &Path) -> Shell {
    let home = home.display().to_string();
    let shell = Shell::start(&[dir.to_str().expect("a UTF-8 path")], &[("HOME", &home)]);
    shell.invoke("oficina/area", "showSearch", &[]);
    shell.wait_until(&item("log0"), "text", Duration::from_secs(10), |t| !t.is_empty(), "the logs listed");
    shell
}

/// Whether `path`'s property `name` reads `expected` within `within`.
fn becomes(shell: &Shell, path: &str, name: &str, expected: &str, within: Duration) -> bool {
    let until = std::time::Instant::now() + within;
    loop {
        if shell.try_call("getStringProperty", &[X::Str(path.into()), X::Str(name.into())]) == Ok(X::Str(expected.into())) {
            return true;
        }
        if std::time::Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Type `text` as pattern `i` as a person does, its field emptied first, without Return (which
/// starts a search). A field just added may not be laid out yet: clicked again until it has focus.
fn pattern(shell: &Shell, i: usize, text: &str) {
    let field = item(&format!("pattern{i}"));
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !shell.visible(&field) {
        assert!(std::time::Instant::now() < until, "{field} never shown");
        std::thread::sleep(Duration::from_millis(20));
    }
    loop {
        shell.click(&field);
        if becomes(shell, &field, "activeFocus", "true", Duration::from_millis(500)) {
            break;
        }
        assert!(std::time::Instant::now() < until, "{field} never took the focus");
    }
    shell.key(&field, KEY_A, CONTROL);
    if text.is_empty() {
        shell.key(&field, KEY_BACKSPACE, 0);
    } else {
        shell.type_text(&field, text);
    }
    shell.wait_for(&field, "text", text);
}

/// Click Search and wait for the search to end; its status.
fn search(shell: &Shell) -> String {
    let before: i64 = shell.property(PANE, "searchesEnded").parse().expect("a count");
    shell.click(&item("searchButton"));
    shell.wait_until(PANE, "searchesEnded", Duration::from_secs(60), |n| n.parse::<i64>().is_ok_and(|n| n > before), "the search's end");
    shell.property(&item("searchStatus"), "text")
}

/// A family's members in portal's rotation order, each shown from `dir`.
fn members(dir: &Path, folder: &str, pattern: &str) -> Vec<String> {
    let spec = FamilySpec::new(dir.join(folder), pattern, None, ActiveMode::NewestByOrder).expect("a family");
    spec.resolve().expect("its members").into_iter().map(|f| f.path.strip_prefix(dir).expect("inside").display().to_string()).collect()
}

const PLANT: &str = "2026-12-10 10:00:00 start\n2026-12-10 10:00:01 ERROR pump 3 tripped\n2026-12-10 10:00:02 ok\n2026-12-10 10:00:03 ok\n2026-12-10 10:00:04 ok\n2026-12-10 10:00:05 ERROR valve stuck ERROR\n";

#[test]
fn the_project_s_logs_are_searched_where_they_lie_and_the_hits_drawn_as_found() {
    let dir = project(
        &["id = \"plant\"\nfile = \"plant.log\"", "id = \"scanner\"\ndisplay_name = \"the scanner\"\ndir = \"scan\"\npattern = \"scanner(?P<idx>\\\\d+)\\\\.log\""],
        &[("plant.log", PLANT.as_bytes()), ("scan/scanner1.log", b"a\nERROR one\n"), ("scan/scanner2.log", b"ERROR two\nb\n"), ("scan/other.txt", b"ERROR not a member\n")],
    );
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let shell = start(dir.path(), home.path());
    assert_eq!(shell.property(&item("log0"), "text"), "plant: plant.log");
    assert_eq!(shell.property(&item("log1"), "text"), format!("the scanner: scan / scanner(?P<idx>\\d+)\\.log"));
    assert_eq!(shell.property(&item("log0"), "checked"), "true", "every log searched at first");
    assert_eq!(shell.property(&item("log1"), "checked"), "true");
    let order = members(dir.path(), "scan", "scanner(?P<idx>\\d+)\\.log");
    assert_eq!(order.len(), 2);

    pattern(&shell, 0, "ERROR");
    let status = search(&shell);
    assert!(status.starts_with("4 matching lines in 3 of 3 files searched: done in ") && status.ends_with(" s"), "{status}");
    let one = |f: &str| if f.ends_with("1.log") { (2, "ERROR one") } else { (1, "ERROR two") };
    let mut expected = vec![
        head("plant.log", 2),
        line("plant.log", 2, true, &[("2026-12-10 10:00:01 ", false), ("ERROR", true), (" pump 3 tripped", false)]),
        line("plant.log", 6, true, &[("2026-12-10 10:00:05 ", false), ("ERROR", true), (" valve stuck ", false), ("ERROR", true)]),
    ];
    for f in &order {
        let (n, text) = one(f);
        expected.push(head(f, 1));
        expected.push(line(f, n, true, &[("ERROR", true), (&text[5..], false)]));
    }
    assert_eq!(rows(&shell), expected, "the files in the logs' order, a family's in portal's rotation order, its folder's other files not searched");
    assert_eq!(shell.property(PANE, "searching"), "false");

    // Drawn: a head with its count, a line's number and its text as rich text, its match marked.
    shell.invoke(PANE, "describe", &[]);
    let drawn: Vec<serde_json::Value> = serde_json::from_str(&shell.property(PANE, "rowsJson")).expect("the drawn rows");
    assert_eq!(drawn[0][1], "plant.log: 2 matching lines");
    assert_eq!(drawn[1][2], "2:");
    assert_eq!(
        drawn[1][3],
        "<span style=\"white-space: pre-wrap\">2026-12-10 10:00:01 <span style=\"color: #1A1A1C; background-color: #E8C55A\">ERROR</span> pump 3 tripped</span>"
    );
    assert_eq!(drawn[1][4], 1, "rich text (Text.RichText)");

    // Context around the matches, a break between blocks; a member added since, searched.
    std::fs::write(dir.path().join("scan/scanner3.log"), "c\nERROR three\n").expect("a new member");
    shell.set_property(&item("before"), "value", "1");
    shell.set_property(&item("after"), "value", "1");
    let status = search(&shell);
    assert!(status.starts_with("5 matching lines in 4 of 4 files searched: done in "), "{status}");
    let got = rows(&shell);
    fn plain(t: &str) -> Vec<(&str, bool)> {
        vec![(t, false)]
    }
    assert_eq!(
        got[..8],
        [
            head("plant.log", 2),
            line("plant.log", 1, false, &plain("2026-12-10 10:00:00 start")),
            line("plant.log", 2, true, &[("2026-12-10 10:00:01 ", false), ("ERROR", true), (" pump 3 tripped", false)]),
            line("plant.log", 3, false, &plain("2026-12-10 10:00:02 ok")),
            gap("plant.log"),
            line("plant.log", 5, false, &plain("2026-12-10 10:00:04 ok")),
            line("plant.log", 6, true, &[("2026-12-10 10:00:05 ", false), ("ERROR", true), (" valve stuck ", false), ("ERROR", true)]),
            head(&members(dir.path(), "scan", "scanner(?P<idx>\\d+)\\.log")[0], 1),
        ]
    );
    let order = members(dir.path(), "scan", "scanner(?P<idx>\\d+)\\.log");
    assert_eq!(order.len(), 3);
    let heads: Vec<&str> = got.iter().filter(|r| r.kind == "file").map(|r| r.file.as_str()).collect();
    assert_eq!(heads[1..], order.iter().map(String::as_str).collect::<Vec<_>>()[..], "the family as it stands at the search");

    // Copied: every row selected, exactly and as grep prints them.
    let last = got.len() - 1;
    shell.invoke(PANE, "select", &[X::Int(0), X::Int(last as i64)]);
    shell.click(&item("copyGrep"));
    let mut grep = String::from(
        "plant.log-1-2026-12-10 10:00:00 start\nplant.log:2:2026-12-10 10:00:01 ERROR pump 3 tripped\nplant.log-3-2026-12-10 10:00:02 ok\n--\nplant.log-5-2026-12-10 10:00:04 ok\nplant.log:6:2026-12-10 10:00:05 ERROR valve stuck ERROR\n",
    );
    let mut exact = String::from("2026-12-10 10:00:00 start\n2026-12-10 10:00:01 ERROR pump 3 tripped\n2026-12-10 10:00:02 ok\n2026-12-10 10:00:04 ok\n2026-12-10 10:00:05 ERROR valve stuck ERROR\n");
    for f in &order {
        let body = std::fs::read_to_string(dir.path().join(f)).expect("a member");
        for (i, l) in body.lines().enumerate() {
            let sep = if l.starts_with("ERROR") { ':' } else { '-' };
            grep.push_str(&format!("{f}{sep}{}{sep}{l}\n", i + 1));
            exact.push_str(l);
            exact.push('\n');
        }
    }
    shell.wait_for(PANE, "lastCopied", &grep);
    shell.click(&item("copyExact"));
    shell.wait_for(PANE, "lastCopied", &exact);
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

#[test]
fn the_query_is_shaped_by_the_form() {
    let q = "alpha beta\nalpha gamma\nBeta only\na.c literal\nabc regex\n\u{1b}[31mred alert\u{1b}[0m\nbetamax\n";
    let dir = project(
        &["id = \"q\"\nfile = \"q.log\"", "id = \"bin\"\nfile = \"data.bin\"", "id = \"other\"\nfile = \"other.log\""],
        &[("q.log", q.as_bytes()), ("data.bin", b"alpha\0\x01\x02 binary\n"), ("other.log", b"alpha other\n")],
    );
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let shell = start(dir.path(), home.path());
    // One log left out.
    shell.click(&item("log2"));
    shell.wait_for(&item("log2"), "checked", "false");
    pattern(&shell, 0, "alpha");
    shell.click(&item("addPattern"));
    pattern(&shell, 1, "beta");
    let lines = |shell: &Shell| matched(&rows(shell), "q.log");
    search(&shell);
    assert_eq!(lines(&shell), [1], "every pattern holds (case aside)");
    assert!(rows(&shell).iter().all(|r| r.file != "other.log"), "the log left out not searched");
    shell.set_property(&item("combine"), "currentIndex", "1");
    search(&shell);
    assert_eq!(lines(&shell), [1, 2, 3, 7], "any pattern holds");
    shell.set_property(&item("combine"), "currentIndex", "2");
    search(&shell);
    assert_eq!(lines(&shell), [2, 3, 7], "an odd number hold");
    shell.set_property(&item("combine"), "currentIndex", "0");
    shell.click(&item("negate1"));
    search(&shell);
    assert_eq!(lines(&shell), [2], "alpha and not beta");
    shell.click(&item("removePattern0"));
    shell.wait_for(&item("pattern0"), "text", "beta");
    shell.click(&item("negate0"));
    shell.wait_for(&item("negate0"), "checked", "false");
    shell.click(&item("wordsBox"));
    search(&shell);
    assert_eq!(lines(&shell), [1, 3], "whole words, case aside");
    shell.click(&item("caseBox"));
    search(&shell);
    assert_eq!(lines(&shell), [1], "whole words, case matched");
    shell.click(&item("wordsBox"));
    shell.click(&item("caseBox"));
    pattern(&shell, 0, "a.c");
    search(&shell);
    assert_eq!(lines(&shell), [4, 5], "a regular expression");
    shell.click(&item("literal"));
    search(&shell);
    assert_eq!(lines(&shell), [4], "literal text");
    shell.click(&item("literal"));
    // A terminal's escapes drawn as their pictures.
    pattern(&shell, 0, "red");
    search(&shell);
    let got = rows(&shell);
    let red = got.iter().find(|r| r.kind == "line" && r.number == "6").expect("line 6");
    assert_eq!(red.pieces, [("\u{241b}[31m".to_string(), false), ("red".to_string(), true), (" alert\u{241b}[0m".to_string(), false)]);
    // A binary file passed over, and searched when asked.
    pattern(&shell, 0, "alpha");
    let status = search(&shell);
    assert!(status.contains("; 1 binary passed over"), "{status}");
    assert!(matched(&rows(&shell), "data.bin").is_empty());
    shell.click(&item("binaryBox"));
    let status = search(&shell);
    assert!(!status.contains("binary"), "{status}");
    assert_eq!(matched(&rows(&shell), "data.bin"), [1]);
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

#[test]
fn refusals_and_what_cannot_be_read_are_said() {
    let dir = project(
        &["id = \"plant\"\nfile = \"plant.log\"", "id = \"gone\"\ndir = \"nowhere\"\npattern = \"x\\\\.log\"", "id = \"missing\"\nfile = \"missing.log\""],
        &[("plant.log", PLANT.as_bytes())],
    );
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let shell = start(dir.path(), home.path());
    pattern(&shell, 0, "ERROR");
    let status = search(&shell);
    // A file that cannot be read is not counted searched (portal's count).
    assert!(status.starts_with("2 matching lines in 1 of 1 file searched; 1 could not be read: done in "), "{status}");
    let got = rows(&shell);
    assert_eq!(got[0].kind, "unread", "a family whose folder cannot be listed, said first");
    assert_eq!(got[0].file, "log gone");
    assert!(got[0].why.contains("nowhere"), "{:?}", got[0]);
    let missing = got.iter().find(|r| r.kind == "unread" && r.file == "missing.log").expect("the missing file said");
    assert!(!missing.why.is_empty());
    assert_eq!(matched(&got, "plant.log"), [2, 6], "the rest searched");
    let held = got.len();

    // Refused before anything is read, the rows kept: a pattern that does not compile, none, no log.
    pattern(&shell, 0, "(");
    shell.click(&item("searchButton"));
    let said = shell.wait_until(&item("searchStatus"), "text", Duration::from_secs(10), |s| s.starts_with("pattern: "), "the pattern refused");
    assert!(said.len() > "pattern: ".len(), "{said}");
    assert_eq!(rows(&shell).len(), held, "the rows kept");
    pattern(&shell, 0, "");
    shell.click(&item("searchButton"));
    shell.wait_for(&item("searchStatus"), "text", "no pattern to search for");
    pattern(&shell, 0, "ERROR");
    for i in 0..3 {
        shell.click(&item(&format!("log{i}")));
    }
    shell.click(&item("searchButton"));
    shell.wait_for(&item("searchStatus"), "text", "no log chosen");
    for i in 0..3 {
        shell.click(&item(&format!("log{i}")));
    }
    // A project file portal refuses: refused in portal's words, the file named.
    std::fs::write(dir.path().join("project.toml"), "format = \"veredas-project\"\nversion = 1\nname = \"x\"\n\n[[log]]\nid = \"both\"\nfile = \"a.log\"\ndir = \"d\"\npattern = \"p\"\n").expect("a refused project");
    shell.click(&item("searchButton"));
    shell.wait_for(&item("searchStatus"), "text", "project.toml: log `both`: a log is a `file` or a family (`dir` and `pattern`), not both");
    assert_eq!(rows(&shell).len(), held, "the rows kept");
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

#[test]
fn a_search_stops_at_its_caps_and_a_long_line_is_drawn_to_its_first_characters() {
    let many: String = (1..=12_000).map(|n| format!("hit {n}\n")).collect();
    // Lines of 8 000 bytes, 9 000 of them: past 64 MiB before 10 000 matching lines.
    let long_line = format!("{}hit\n", "x".repeat(7_996));
    let long: String = long_line.repeat(9_000);
    let dir = project(&["id = \"many\"\nfile = \"many.log\"", "id = \"long\"\nfile = \"long.log\""], &[("many.log", many.as_bytes()), ("long.log", long.as_bytes())]);
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let shell = start(dir.path(), home.path());
    pattern(&shell, 0, "hit");
    shell.click(&item("log1"));
    let status = search(&shell);
    assert!(status.starts_with("10000 matching lines in 1 of 1 file searched: stopped at 10000 matching lines, after "), "{status}");
    assert_eq!(shell.property(PANE, "searching"), "false");
    let got = rows(&shell);
    assert_eq!(got.len(), 10_001, "a head and the 10 000 lines");
    assert_eq!(got[10_000].number, "10000");
    shell.click(&item("log1"));
    shell.click(&item("log0"));
    let status = search(&shell);
    assert!(status.contains(": stopped at 64 MiB of lines held, after "), "{status}");
    let got = rows(&shell);
    let lines = got.iter().filter(|r| r.kind == "line").count();
    assert!(lines < 10_000 && lines * 8_000 >= 64 * 1024 * 1024, "{lines} lines held");
    let first = &got[1];
    assert_eq!(first.more, 8_000 - 1 - 2_000, "the characters past the first 2 000 counted");
    assert_eq!(first.pieces, [("x".repeat(2_000), false)], "drawn to its first 2 000 characters, the match past them");
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

/// A search stopped by the person: a log that is a pipe the test writes to slowly (Linux), so the
/// search runs until stopped; the end said, the rows found kept.
#[cfg(target_os = "linux")]
#[test]
fn a_search_is_stopped_by_the_person() {
    let dir = project(&["id = \"pipe\"\nfile = \"pipe.log\""], &[]);
    let pipe = dir.path().join("pipe.log");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status().expect("mkfifo");
    assert!(made.success());
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let shell = start(dir.path(), home.path());
    pattern(&shell, 0, "hit");
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer = {
        let (pipe, done) = (pipe.clone(), done.clone());
        std::thread::spawn(move || {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new().write(true).open(&pipe).expect("the pipe opened");
            // Portal scans a file in slices of 64 KiB: lines of a kilobyte, one a millisecond, fill
            // one in a tenth of a second, endlessly until the search ends.
            let pad = "x".repeat(1_000);
            let mut n = 0;
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                n += 1;
                if writeln!(f, "hit {n} {pad}").is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        })
    };
    let before: i64 = shell.property(PANE, "searchesEnded").parse().expect("a count");
    shell.click(&item("searchButton"));
    shell.wait_for(PANE, "searching", "true");
    shell.wait_until(&item("searchStatus"), "text", Duration::from_secs(20), |s| !s.starts_with("0 matching"), "a line found");
    shell.click(&item("stopButton"));
    shell.wait_until(PANE, "searchesEnded", Duration::from_secs(20), |n| n.parse::<i64>().is_ok_and(|n| n > before), "the search's end");
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = writer.join();
    let status = shell.property(&item("searchStatus"), "text");
    assert!(status.contains(": stopped after "), "{status}");
    assert!(!matched(&rows(&shell), "pipe.log").is_empty(), "the lines found kept");
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

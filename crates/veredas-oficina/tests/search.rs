//! Grep over logs at rest (C-261), driven through the window as a person drives it: the project's
//! logs listed as portal's reader reads the project file, searched where they lie by portal's
//! search (a file, and a family resolved at each search in portal's rotation order), the hits drawn
//! under their files with their numbers and their matches marked, context and breaks as grep draws
//! them, the query shaped by the form, refusals and unreadable files said, the caps, a stop, and the
//! copy exactly or as grep prints it.

use crate::common;

use std::path::Path;
use std::time::Duration;

use common::{CONTROL, KEY_A, KEY_BACKSPACE, SHIFT, Shell, X};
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
    write_project(dir.path(), logs);
    for (name, bytes) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("its folder");
        std::fs::write(path, bytes).expect("a file");
    }
    dir
}

/// `dir`'s `project.toml` written anew, naming `logs` (each a `[[log]]` table's body).
fn write_project(dir: &Path, logs: &[&str]) {
    let mut text = String::from("format = \"veredas-project\"\nversion = 1\nname = \"the search\"\n");
    for l in logs {
        text.push_str(&format!("\n[[log]]\n{l}\n"));
    }
    std::fs::write(dir.join("project.toml"), text).expect("the project file");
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
    members_of(dir, &FamilySpec::new(dir.join(folder), pattern, None, ActiveMode::NewestByOrder).expect("a family"))
}

/// The members of the family `spec` in portal's rotation order, each shown from `dir`.
fn members_of(dir: &Path, spec: &FamilySpec) -> Vec<String> {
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
    shell.expect(&item("log0"), "text", &"plant: plant.log", "");
    shell.expect(&item("log1"), "text", &format!("the scanner: scan / scanner(?P<idx>\\d+)\\.log"), "");
    shell.expect(&item("log0"), "checked", &"true", "every log searched at first");
    shell.expect(&item("log1"), "checked", &"true", "");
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
    shell.expect_value(|| rows(&shell), &expected, "the files in the logs' order, a family's in portal's rotation order, its folder's other files not searched");
    shell.expect(PANE, "searching", &"false", "");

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

    // Selected as a person selects: a click, then a shift-click from the row clicked, either way.
    shell.click(&item("searchRow1"));
    shell.wait_for(PANE, "firstSelected", "1");
    shell.click_with(&item("searchRow2"), 1, SHIFT);
    shell.wait_for(PANE, "lastSelected", "2");
    shell.expect(PANE, "firstSelected", &"1", "");
    shell.click(&item("searchRow2"));
    shell.wait_for(PANE, "firstSelected", "2");
    shell.click_with(&item("searchRow1"), 1, SHIFT);
    shell.wait_for(PANE, "firstSelected", "1");
    shell.expect(PANE, "lastSelected", &"2", "from the row clicked first");
    shell.click(&item("copyGrep"));
    shell.wait_for(PANE, "lastCopied", "plant.log-1-2026-12-10 10:00:00 start\nplant.log:2:2026-12-10 10:00:01 ERROR pump 3 tripped\n");
    // On the system's clipboard: one row copied and pasted back into a field.
    shell.click(&item("searchRow1"));
    shell.wait_for(PANE, "lastSelected", "1");
    shell.click(&item("copyExact"));
    shell.wait_for(PANE, "lastCopied", "2026-12-10 10:00:00 start\n");
    let field = item("pattern0");
    shell.click(&field);
    shell.wait_for(&field, "activeFocus", "true");
    shell.key(&field, KEY_A, CONTROL);
    shell.key(&field, 0x56, CONTROL);
    let pasted = shell.wait_until(&field, "text", Duration::from_secs(10), |t| t != "ERROR", "the clipboard pasted");
    assert_eq!(pasted.trim_end_matches(['\n', '\r']), "2026-12-10 10:00:00 start", "the clipboard holds the line");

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

/// The project as it stands at each search: a project file portal refuses at the window's start
/// said, and read again at the next click once put right; a file two logs name (a family's active
/// member named as a log of its own) searched once, where the first log names it; a log added since
/// the list was read searched and shown ticked; a family read in its subfolders and one whose active
/// file has a fixed name, in portal's order.
#[test]
fn the_project_is_read_again_at_each_search_and_each_file_searched_once() {
    let dir = project(
        &[],
        &[
            ("logs/app.log", b"ERROR a\n"),
            ("logs/app_1.log", b"ERROR b\n"),
            ("extra.log", b"ERROR extra\n"),
            ("deep/part1.log", b"ERROR p1\n"),
            ("deep/sub/part2.log", b"ERROR p2\n"),
            ("fixed/current.log", b"ERROR now\n"),
            ("fixed/old1.log", b"ERROR then\n"),
            ("two/app_1.log", b"ERROR one\n"),
            ("two/app_2.log", b"ERROR two\n"),
            ("ctor.log", b"ERROR ctor\n"),
            ("proto.log", b"ERROR proto\n"),
        ],
    );
    std::fs::write(dir.path().join("project.toml"), "format = \"veredas-project\"\nversion = 1\nname = \"x\"\n\n[[log]]\nid = \"both\"\nfile = \"a.log\"\ndir = \"d\"\npattern = \"p\"\n").expect("a refused project");
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let home_s = home.path().display().to_string();
    let shell = Shell::start(&[dir.path().to_str().expect("a UTF-8 path")], &[("HOME", &home_s)]);
    shell.invoke("oficina/area", "showSearch", &[]);
    let refusal = item("searchRefusal");
    shell.wait_for(&refusal, "text", "project.toml: log `both`: a log is a `file` or a family (`dir` and `pattern`), not both");
    shell.expect(&item("searchButton"), "enabled", &"true", "a click reads the project again");
    let app = ["id = \"app\"\nfile = \"logs/app.log\"", "id = \"apps\"\ndir = \"logs\"\npattern = \"app(?:_(?P<idx>\\\\d+))?\\\\.log\""];
    write_project(dir.path(), &app);
    pattern(&shell, 0, "ERROR");
    let status = search(&shell);
    assert!(status.starts_with("2 matching lines in 2 of 2 files searched: done in "), "{status}");
    let heads = |shell: &Shell| -> Vec<(String, i64)> { rows(shell).into_iter().filter(|r| r.kind == "file").map(|r| (r.file, r.matches)).collect() };
    let app_1 = Path::new("logs").join("app_1.log").display().to_string();
    let app_log = Path::new("logs").join("app.log").display().to_string();
    shell.expect_value(|| heads(&shell), &[(app_log.clone(), 1), (app_1.clone(), 1)], "app.log once, where the first log names it");
    shell.expect(&refusal, "visible", &"false", "");
    shell.expect(&item("log1"), "text", &"apps: logs / app(?:_(?P<idx>\\d+))?\\.log", "");
    // A log added since the list was read: searched, its box ticked.
    write_project(dir.path(), &[app[0], app[1], "id = \"extra\"\nfile = \"extra.log\""]);
    let status = search(&shell);
    assert!(status.starts_with("3 matching lines in 3 of 3 files searched: done in "), "{status}");
    shell.expect_value(|| matched(&rows(&shell), "extra.log"), &[1], "");
    shell.expect(&item("log2"), "text", &"extra: extra.log", "");
    shell.expect(&item("log2"), "checked", &"true", "");
    // A family read in its subfolders, and one whose active file has a fixed name.
    let deep = r"(?:\w+/)?part(?P<idx>\d+)\.log";
    let fixed = r"current\.log|old(?P<idx>\d+)\.log";
    write_project(
        dir.path(),
        &[
            &format!("id = \"deep\"\ndir = \"deep\"\npattern = '{deep}'\nrecursive = true"),
            &format!("id = \"fixed\"\ndir = \"fixed\"\npattern = '{fixed}'\nactive = {{ fixed = \"current.log\" }}"),
        ],
    );
    let status = search(&shell);
    assert!(status.starts_with("4 matching lines in 4 of 4 files searched: done in "), "{status}");
    let mut order = members_of(dir.path(), &FamilySpec::new(dir.path().join("deep"), deep, None, ActiveMode::NewestByOrder).expect("a family").with_recursive(true));
    order.extend(members_of(dir.path(), &FamilySpec::new(dir.path().join("fixed"), fixed, None, ActiveMode::Fixed("current.log".into())).expect("a family")));
    assert_eq!(order.len(), 4, "{order:?}");
    shell.expect_value(|| heads(&shell).into_iter().map(|h| h.0).collect::<Vec<_>>(), &order, "every member, in portal's order");
    // A file two logs name searched where it first comes: the file log first, then its family's
    // other member.
    write_project(dir.path(), &["id = \"second\"\nfile = \"two/app_2.log\"", "id = \"twos\"\ndir = \"two\"\npattern = 'app_(?P<idx>\\d+)\\.log'"]);
    search(&shell);
    let two = |f: &str| Path::new("two").join(f).display().to_string();
    shell.expect_value(|| heads(&shell), &[(two("app_2.log"), 1), (two("app_1.log"), 1)], "app_2 where the first log names it");
    // Logs whose ids are names a script's objects inherit: ticked and searched, unticked and not.
    write_project(dir.path(), &["id = \"constructor\"\nfile = \"ctor.log\"", "id = \"__proto__\"\nfile = \"proto.log\""]);
    search(&shell);
    shell.expect(&item("log0"), "checked", &"true", "");
    shell.expect(&item("log1"), "checked", &"true", "");
    shell.expect_value(|| matched(&rows(&shell), "ctor.log"), &[1], "");
    shell.expect_value(|| matched(&rows(&shell), "proto.log"), &[1], "");
    shell.click(&item("log0"));
    shell.wait_for(&item("log0"), "checked", "false");
    shell.click(&item("log1"));
    shell.wait_for(&item("log1"), "checked", "false");
    shell.click(&item("searchButton"));
    shell.wait_for(&refusal, "text", "no log chosen");
    shell.click(&item("log1"));
    search(&shell);
    shell.eventually(|| matched(&rows(&shell), "ctor.log").is_empty(), "constructor left out");
    shell.expect_value(|| matched(&rows(&shell), "proto.log"), &[1], "__proto__ searched");
    // A project that names no log (an OPC UA source alone): said at the click.
    std::fs::write(
        dir.path().join("project.toml"),
        "format = \"veredas-project\"\nversion = 1\nname = \"no logs\"\n\n[[opc]]\nsource_id = \"plc\"\nendpoint_url = \"opc.tcp://127.0.0.1:4840/\"\npoll_ms = 500\nrules = [ { name = \"plc_main\", tags = [ { node_id = \"ns=2;s=speed\", series = \"speed\", type = \"float\" } ] } ]\n",
    )
    .expect("a project without logs");
    shell.click(&item("searchButton"));
    shell.wait_for(&refusal, "text", "the project names no log");
    shell.expect_shown(&item("log0"), false, "no log listed");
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
    shell.expect_value(|| lines(&shell), &[1], "every pattern holds (case aside)");
    shell.eventually(|| rows(&shell).iter().all(|r| r.file != "other.log"), "the log left out not searched");
    shell.set_property(&item("combine"), "currentIndex", "1");
    search(&shell);
    shell.expect_value(|| lines(&shell), &[1, 2, 3, 7], "any pattern holds");
    shell.set_property(&item("combine"), "currentIndex", "2");
    search(&shell);
    shell.expect_value(|| lines(&shell), &[2, 3, 7], "an odd number hold");
    shell.set_property(&item("combine"), "currentIndex", "0");
    shell.click(&item("negate1"));
    search(&shell);
    shell.expect_value(|| lines(&shell), &[2], "alpha and not beta");
    shell.click(&item("removePattern0"));
    shell.wait_for(&item("pattern0"), "text", "beta");
    shell.click(&item("negate0"));
    shell.wait_for(&item("negate0"), "checked", "false");
    shell.click(&item("wordsBox"));
    search(&shell);
    shell.expect_value(|| lines(&shell), &[1, 3], "whole words, case aside");
    shell.click(&item("caseBox"));
    search(&shell);
    shell.expect_value(|| lines(&shell), &[1], "whole words, case matched");
    shell.click(&item("wordsBox"));
    shell.click(&item("caseBox"));
    pattern(&shell, 0, "a.c");
    search(&shell);
    shell.expect_value(|| lines(&shell), &[4, 5], "a regular expression");
    shell.click(&item("literal"));
    search(&shell);
    shell.expect_value(|| lines(&shell), &[4], "literal text");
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
    shell.eventually(|| matched(&rows(&shell), "data.bin").is_empty(), "");
    shell.click(&item("binaryBox"));
    let status = search(&shell);
    assert!(!status.contains("binary"), "{status}");
    shell.expect_value(|| matched(&rows(&shell), "data.bin"), &[1], "");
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

    // Refused before anything is read, in a line of its own, the rows and the status kept: a
    // pattern that does not compile, none, no log.
    let refusal = item("searchRefusal");
    shell.expect(&refusal, "visible", &"false", "no refusal");
    pattern(&shell, 0, "(");
    shell.click(&item("searchButton"));
    let said = shell.wait_until(&refusal, "text", Duration::from_secs(10), |s| s.starts_with("pattern: "), "the pattern refused");
    assert!(said.len() > "pattern: ".len(), "{said}");
    shell.expect(&refusal, "visible", &"true", "");
    shell.expect_value(|| rows(&shell).len(), &held, "the rows kept");
    shell.expect(&item("searchStatus"), "text", &status, "the status kept");
    pattern(&shell, 0, "");
    shell.click(&item("searchButton"));
    shell.wait_for(&refusal, "text", "no pattern to search for");
    pattern(&shell, 0, "ERROR");
    for i in 0..3 {
        shell.click(&item(&format!("log{i}")));
    }
    shell.click(&item("searchButton"));
    shell.wait_for(&refusal, "text", "no log chosen");
    for i in 0..3 {
        shell.click(&item(&format!("log{i}")));
    }
    // Two logs taken out of the project while still ticked: the search takes the project as it now
    // stands, the list read again; a search started, the refusal gone.
    std::fs::write(dir.path().join("project.toml"), "format = \"veredas-project\"\nversion = 1\nname = \"the search\"\n\n[[log]]\nid = \"plant\"\nfile = \"plant.log\"\n").expect("two logs taken away");
    let status = search(&shell);
    assert!(status.starts_with("2 matching lines in 1 of 1 file searched: done in "), "{status}");
    shell.expect_shown(&item("log1"), false, "the list read again");
    shell.expect(&refusal, "visible", &"false", "the refusal gone");
    let held = rows(&shell).len();
    assert_eq!(held, 3, "the plant's head and its two lines");
    // A project file portal refuses: refused in portal's words, the file named.
    std::fs::write(dir.path().join("project.toml"), "format = \"veredas-project\"\nversion = 1\nname = \"x\"\n\n[[log]]\nid = \"both\"\nfile = \"a.log\"\ndir = \"d\"\npattern = \"p\"\n").expect("a refused project");
    shell.click(&item("searchButton"));
    shell.wait_for(&refusal, "text", "project.toml: log `both`: a log is a `file` or a family (`dir` and `pattern`), not both");
    shell.expect_value(|| rows(&shell).len(), &held, "the rows kept");
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

#[test]
fn a_search_stops_at_its_caps_and_a_long_line_is_drawn_to_its_first_characters() {
    let big: String = (1..=5_000).map(|n| format!("hit {n}\n")).collect();
    let many: String = (1..=12_000).map(|n| format!("hit {n}\n")).collect();
    // Blocks of a line before, a hit and a line after, each 7 998 bytes, apart by a line no block
    // holds: with one line of context, 2 800 blocks hold 64 MiB of lines well before their end,
    // and 64 MiB is crossed by the 8 391st line taken, the third of its block.
    let width = 7_998;
    let block = format!("b{}\n{}hit\na{}\ng{}\n", "x".repeat(width - 1), "x".repeat(width - 3), "x".repeat(width - 1), "x".repeat(width - 1));
    let blocks = block.repeat(2_800);
    // 8 390 lines of 7 999 bytes, every one a hit: the last crosses 64 MiB, and no line comes past.
    let exact = format!("{}hit\n", "x".repeat(7_996)).repeat(8_390);
    let dir = project(
        &["id = \"many\"\nfile = \"many.log\"", "id = \"blocks\"\nfile = \"blocks.log\"", "id = \"big\"\nfile = \"big.log\"", "id = \"exact\"\nfile = \"exact.log\""],
        &[("many.log", many.as_bytes()), ("blocks.log", blocks.as_bytes()), ("big.log", big.as_bytes()), ("exact.log", exact.as_bytes())],
    );
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let shell = start(dir.path(), home.path());
    pattern(&shell, 0, "hit");
    let only = |shell: &Shell, keep: usize| {
        for i in 0..4 {
            let want = if i == keep { "true" } else { "false" };
            if shell.property(&item(&format!("log{i}")), "checked") != want {
                shell.click(&item(&format!("log{i}")));
                shell.wait_for(&item(&format!("log{i}")), "checked", want);
            }
        }
    };
    // A file's head drawn with its count when its end comes batches after its head.
    only(&shell, 2);
    let status = search(&shell);
    assert!(status.starts_with("5000 matching lines in 1 of 1 file searched: done in "), "{status}");
    shell.invoke(PANE, "describe", &[]);
    let drawn: Vec<serde_json::Value> = serde_json::from_str(&shell.property(PANE, "rowsJson")).expect("the drawn rows");
    assert_eq!(drawn[0][1], "big.log: 5000 matching lines");
    // Portal's cap.
    only(&shell, 0);
    let status = search(&shell);
    assert!(status.starts_with("10000 matching lines in 1 of 1 file searched: stopped at 10000 matching lines, after "), "{status}");
    shell.expect(PANE, "searching", &"false", "");
    let got = rows(&shell);
    assert_eq!(got.len(), 10_001, "a head and the 10 000 lines");
    assert_eq!(got[10_000].number, "10000");
    // The pane's: lines taken while less than 64 MiB of their text is held, the line that crosses
    // it whole; nothing past it, a break among them. (Portal may have read the whole file before
    // the stop reaches it: that the cut stops the search is held over a pipe without end, below.)
    only(&shell, 1);
    shell.set_property(&item("before"), "value", "1");
    shell.set_property(&item("after"), "value", "1");
    let status = search(&shell);
    assert!(status.contains(": stopped at 64 MiB of lines held, after "), "{status}");
    let got = rows(&shell);
    let lines = got.iter().filter(|r| r.kind == "line").count();
    assert_eq!(lines, (64 * 1024 * 1024usize).div_ceil(width), "the lines held");
    assert_eq!(lines, 8_391);
    let last = got.last().expect("rows");
    assert_eq!((last.kind.as_str(), last.number.as_str(), last.matching), ("line", "11187", false), "the rows end on the crossing line, no break after it");
    assert_eq!(got[0].matches, -1, "the cut file's head says no count: its end is not taken");
    let first = &got[1];
    assert_eq!(first.more, (width - 2_000) as i64, "the characters past the first 2 000 counted");
    assert_eq!(first.pieces, [(format!("b{}", "x".repeat(1_999)), false)], "drawn to its first 2 000 characters");
    shell.invoke(PANE, "describe", &[]);
    let drawn: Vec<serde_json::Value> = serde_json::from_str(&shell.property(PANE, "rowsJson")).expect("the drawn rows");
    let text = drawn[1][3].as_str().expect("a line's text");
    assert!(text.ends_with(&format!("{}</span> … {} more characters", "x".repeat(10), width - 2_000)), "{}", &text[text.len() - 80..]);
    // A file whose last line crosses 64 MiB: every line taken, done, its head's count said.
    shell.set_property(&item("before"), "value", "0");
    shell.set_property(&item("after"), "value", "0");
    only(&shell, 3);
    let status = search(&shell);
    assert!(status.starts_with("8390 matching lines in 1 of 1 file searched: done in "), "{status}");
    let got = rows(&shell);
    assert_eq!(got.len(), 8_391, "its head and its 8 390 lines");
    assert_eq!(got[0].matches, 8_390);
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

/// A pipe made at `pipe` (Linux) and a thread writing lines to it without end until told or until
/// no reader holds the pipe: lines of a kilobyte, one a millisecond, so that portal, which scans a
/// file in slices of 64 KiB, finds a slice each tenth of a second and the search runs until it is
/// stopped; one line in a hundred holds `hit`, so that no cap of matching lines is reached while a
/// test runs (10 000 of them would take a quarter of an hour).
#[cfg(target_os = "linux")]
fn endless(pipe: &Path) -> (std::sync::Arc<std::sync::atomic::AtomicBool>, std::thread::JoinHandle<()>) {
    endless_lines(pipe, |n| format!("{} {n} {}", if n % 100 == 0 { "hit" } else { "pass" }, "x".repeat(1_000)), Duration::from_millis(1))
}

/// [`endless`], each line `line(n)`, `pause` between two.
#[cfg(target_os = "linux")]
fn endless_lines(pipe: &Path, line: fn(u64) -> String, pause: Duration) -> (std::sync::Arc<std::sync::atomic::AtomicBool>, std::thread::JoinHandle<()>) {
    let made = std::process::Command::new("mkfifo").arg(pipe).status().expect("mkfifo");
    assert!(made.success());
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer = {
        let (pipe, done) = (pipe.to_path_buf(), done.clone());
        std::thread::spawn(move || {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new().write(true).open(&pipe).expect("the pipe opened");
            let mut n = 0;
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                n += 1;
                if writeln!(f, "{}", line(n)).is_err() {
                    break;
                }
                if !pause.is_zero() {
                    std::thread::sleep(pause);
                }
            }
        })
    };
    (done, writer)
}

/// The matching lines the status counts.
#[cfg(target_os = "linux")]
fn counted(status: &str) -> u64 {
    status.split(' ').next().and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// A search stopped by the person: a log that is a pipe written to without end (Linux), so the
/// search runs until stopped. Its rows are drawn while it runs; a Search refused meanwhile is said
/// in its own line and stays said while the search goes on; Stop: the end said, the rows kept.
#[cfg(target_os = "linux")]
#[test]
fn a_search_is_stopped_by_the_person() {
    let dir = project(&["id = \"pipe\"\nfile = \"pipe.log\""], &[]);
    let pipe = dir.path().join("pipe.log");
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let (done, writer) = endless(&pipe);
    let shell = start(dir.path(), home.path());
    pattern(&shell, 0, "hit");
    let before: i64 = shell.property(PANE, "searchesEnded").parse().expect("a count");
    shell.click(&item("searchButton"));
    shell.wait_for(PANE, "searching", "true");
    shell.wait_until(&item("searchStatus"), "text", Duration::from_secs(20), |s| !s.starts_with("0 matching"), "a line found");
    // Drawn as found: rows while the search runs.
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while matched(&rows(&shell), "pipe.log").is_empty() {
        assert!(std::time::Instant::now() < until, "no row while the search runs");
        std::thread::sleep(Duration::from_millis(50));
    }
    shell.expect(PANE, "searching", &"true", "");
    // A Search refused meanwhile: said in its own line, which the running search does not write
    // over; the search goes on.
    pattern(&shell, 0, "(");
    shell.click(&item("searchButton"));
    let refusal = item("searchRefusal");
    let said = shell.wait_until(&refusal, "text", Duration::from_secs(10), |s| s.starts_with("pattern: "), "the pattern refused");
    let status = shell.property(&item("searchStatus"), "text");
    std::thread::sleep(Duration::from_secs(1));
    shell.expect(&refusal, "text", &said, "still said");
    shell.expect(PANE, "searching", &"true", "the search goes on");
    shell.wait_until(&item("searchStatus"), "text", Duration::from_secs(10), |t| t != status, "its totals still moving");
    shell.click(&item("stopButton"));
    shell.wait_until(PANE, "searchesEnded", Duration::from_secs(20), |n| n.parse::<i64>().is_ok_and(|n| n > before), "the search's end");
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = writer.join();
    let status = shell.property(&item("searchStatus"), "text");
    assert!(status.contains(": stopped after "), "{status}");
    shell.eventually(|| !matched(&rows(&shell), "pipe.log").is_empty(), "the lines found kept");
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

/// A new search stops the one running, and nothing of the first lands after: a project of a plain
/// file and a pipe written to without end (Linux); the first search, over both, finds lines of the
/// pipe; the second, the pipe left out and another pattern, ends done, its rows its own, and they
/// stay so while the first's worker hears its stop.
#[cfg(target_os = "linux")]
#[test]
fn a_new_search_stops_the_one_running_and_none_of_its_rows_land_after() {
    let dir = project(&["id = \"plain\"\nfile = \"plain.log\"", "id = \"pipe\"\nfile = \"pipe.log\""], &[("plain.log", b"one hit\ntwo\nthree hit\n")]);
    let pipe = dir.path().join("pipe.log");
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let (done, writer) = endless(&pipe);
    let shell = start(dir.path(), home.path());
    pattern(&shell, 0, "hit");
    shell.click(&item("searchButton"));
    shell.wait_until(&item("searchStatus"), "text", Duration::from_secs(20), |s| counted(s) > 2, "lines of the pipe found");
    shell.expect(PANE, "searching", &"true", "");
    shell.click(&item("log1"));
    pattern(&shell, 0, "two");
    let status = search(&shell);
    assert!(status.starts_with("1 matching line in 1 of 1 file searched: done in "), "{status}");
    let expected = vec![head("plain.log", 1), line("plain.log", 2, true, &[("two", true)])];
    shell.expect_value(|| rows(&shell), &expected, "");
    std::thread::sleep(Duration::from_secs(1));
    shell.expect_value(|| rows(&shell), &expected, "nothing of the first search landed after");
    shell.expect(&item("searchStatus"), "text", &status, "");
    // The first search stopped: its reader of the pipe closed, the writer's next line refused.
    let until = std::time::Instant::now() + Duration::from_secs(20);
    while !writer.is_finished() {
        assert!(std::time::Instant::now() < until, "the first search still reads the pipe");
        std::thread::sleep(Duration::from_millis(50));
    }
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = writer.join();
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

/// The 64 MiB cut stops the search: a log that is a pipe written without end (Linux, as fast as
/// portal reads it), lines of 256 KiB, one in 41 a hit, searched with 20 lines of context each side
/// (so every line is taken, and 64 MiB is held after 256 of them, a few hits in, where portal's cap
/// of 10 000 matching lines would take 100 GiB): the search stops at 64 MiB, its end said, its lines
/// exactly those that fit, and the pipe's reader closed.
#[cfg(target_os = "linux")]
#[test]
fn the_cut_at_64_mib_stops_a_search_that_would_not_end() {
    let dir = project(&["id = \"pipe\"\nfile = \"pipe.log\""], &[]);
    let pipe = dir.path().join("pipe.log");
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let (done, writer) = endless_lines(&pipe, |n| if n % 41 == 21 { format!("{}hit", "x".repeat(262_141)) } else { "y".repeat(262_144) }, Duration::ZERO);
    let shell = start(dir.path(), home.path());
    pattern(&shell, 0, "hit");
    shell.set_property(&item("before"), "value", "20");
    shell.set_property(&item("after"), "value", "20");
    let status = search(&shell);
    assert!(status.contains(": stopped at 64 MiB of lines held, after "), "{status}");
    let lines = rows(&shell).iter().filter(|r| r.kind == "line").count();
    assert_eq!(lines, 256, "lines of 256 KiB up to 64 MiB");
    let until = std::time::Instant::now() + Duration::from_secs(20);
    while !writer.is_finished() {
        assert!(std::time::Instant::now() < until, "the search still reads the pipe");
        std::thread::sleep(Duration::from_millis(50));
    }
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = writer.join();
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

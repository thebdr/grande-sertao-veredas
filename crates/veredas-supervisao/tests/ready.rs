//! C-057: the host tells a program where it serves. With `--ready json` the real executable's
//! standard output holds one line, the plan's format to the letter, written once the address
//! answers; the plan's own example is the worked example's line as the code writes it.

use crate::common;

use std::io::{BufRead, BufReader, Read};
use std::net::{SocketAddr, TcpListener};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::*;
use serde_json::{Value, json};
use veredas_supervisao::config;
use veredas_supervisao::host::{READY_FORMAT, READY_VERSION, ready_line};

fn exe() -> Command {
    Command::new(env!("CARGO_BIN_EXE_veredas-supervisao"))
}

/// The executable's usage line, as it says it on a refusal.
const USAGE: &str = "usage: veredas-supervisao <supervisao.toml> [--check | --ready json]";

#[test]
fn the_plan_s_example_is_the_worked_example_s_line() {
    let examples = blocks("supervisao-plan.md", "json");
    assert_eq!(examples.len(), 1, "the plan's one JSON block is the ready line's example");
    let example_line = examples[0].strip_suffix('\n').unwrap();
    assert!(!example_line.contains('\n'), "one line");
    // The worked example (its file binds 127.0.0.1:8902, its one session `loop`) read by the real
    // reader, its line written by the code: the plan's example, character for character.
    let dir = tempfile::tempdir().unwrap();
    let cfg = config::load_file(&write_example(dir.path(), &example())).unwrap();
    let listed: Vec<(String, String)> = cfg.sessions.iter().map(|s| (s.name.clone(), s.binding.title.clone())).collect();
    assert_eq!(example_line, ready_line(cfg.bind, &listed));
    assert_eq!(
        serde_json::from_str::<Value>(example_line).unwrap(),
        json!({ "format": "veredas-supervisao-ready", "version": 1, "address": "http://127.0.0.1:8902/", "sessions": [{ "name": "loop", "title": "The loop", "path": "/s/loop/" }] })
    );
    assert_eq!((READY_FORMAT, READY_VERSION), ("veredas-supervisao-ready", 1));
}

#[test]
fn the_line_is_one_line_whatever_a_title_holds() {
    // An IPv6 address in brackets; a title's quote, backslash, line break, tab, control character
    // and letters beyond ASCII written as JSON writes them, a C1 control (the next line, U+0085, and
    // U+009F) and Unicode's line and paragraph separators escaped too: the line one line by any
    // reader's splitting (Unicode's line boundaries, as Python's `splitlines` takes them), read back
    // whole.
    let title = "The \"hall\" \\ west\nnext\ttab \u{1} ação\u{85}nel\u{9f}\u{2028}ls\u{2029}ps";
    let line = ready_line("[::1]:8902".parse().unwrap(), &[("loop".into(), "The loop".into()), ("hall".into(), title.into())]);
    assert_eq!(
        line,
        "{\"format\":\"veredas-supervisao-ready\",\"version\":1,\"address\":\"http://[::1]:8902/\",\"sessions\":[{\"name\":\"loop\",\"title\":\"The loop\",\"path\":\"/s/loop/\"},{\"name\":\"hall\",\"title\":\"The \\\"hall\\\" \\\\ west\\nnext\\ttab \\u0001 ação\\u0085nel\\u009f\\u2028ls\\u2029ps\",\"path\":\"/s/hall/\"}]}"
    );
    let boundaries = ['\n', '\r', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}', '\u{2029}'];
    assert!(!line.contains(boundaries), "{line}");
    assert!(!line.chars().any(|c| c.is_control()), "{line}");
    let v: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(v["sessions"][1]["title"], json!(title));
}

/// Every character a title can hold, U+0000 to U+10FFFF (a char, so no surrogate), in one title:
/// the line holds no control character (Unicode's own, `char::is_control`: U+0000 to U+001F and
/// U+007F to U+009F) and neither separator, every other character written as it is, and the title
/// read back whole.
#[test]
fn every_character_of_a_title_is_written_as_it_is_or_escaped() {
    let title: String = (0..=0x10FFFFu32).filter_map(char::from_u32).collect();
    let line = ready_line("127.0.0.1:8902".parse().unwrap(), &[("loop".into(), title.clone())]);
    let escaped = |c: char| c.is_control() || c == '\u{2028}' || c == '\u{2029}';
    let mut in_line = vec![false; 0x110000];
    for c in line.chars() {
        assert!(!escaped(c), "U+{:04X} written raw", c as u32);
        in_line[c as usize] = true;
    }
    let raw: Vec<String> = title.chars().filter(|&c| !escaped(c) && c != '"' && c != '\\' && !in_line[c as usize]).map(|c| format!("U+{:04X}", c as u32)).collect();
    assert!(raw.is_empty(), "escaped though no control character: {raw:?}");
    for c in ['"', '\\'] {
        assert!(line.contains(&format!("\\{c}")), "{c} as JSON writes it");
    }
    let v: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(v["sessions"][0]["title"].as_str(), Some(title.as_str()));
}

/// The executable started with the flag: one line on standard output, the line the code writes
/// for its address and sessions, its address answering as it is read, nothing else written there
/// until standard input closes and the host stops.
#[test]
fn the_executable_with_the_flag_writes_the_line_alone_once_it_answers() {
    // The executable's ways of asking for it, each driven here (`main.rs`'s arms).
    let main_rs = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs")).unwrap();
    assert_eq!(main_rs.matches("r == \"--ready\" && j == \"json\"").count(), 2, "the executable's ways of asking for the line, each driven here");
    let dir = tempfile::tempdir().unwrap();
    let a = plant(&dir.path().join("bench-a"));
    let b = plant(&dir.path().join("bench-b"));
    let path = two_plants(dir.path(), &a, &b);
    // The second session's title holds what JSON escapes.
    let hall = dir.path().join("hall/binding.toml");
    let text = std::fs::read_to_string(&hall).unwrap();
    assert!(text.contains("title = \"The hall\""));
    std::fs::write(&hall, text.replace("title = \"The hall\"", "title = \"The \\\"hall\\\"\\nwest, ação\"")).unwrap();
    let hall_title = "The \"hall\"\nwest, ação";
    for args in [vec![path.as_os_str().to_owned(), "--ready".into(), "json".into()], vec!["--ready".into(), "json".into(), path.as_os_str().to_owned()]] {
        let mut child = supervisao(dir.path()).args(&args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        let line = line.strip_suffix('\n').unwrap_or_else(|| panic!("{args:?}: no whole line: {line:?}"));
        let v: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("{args:?}: {e}: {line}"));
        let addr: SocketAddr = v["address"].as_str().and_then(|a| a.strip_prefix("http://")).and_then(|a| a.strip_suffix('/')).and_then(|a| a.parse().ok()).unwrap_or_else(|| panic!("{line}"));
        assert_eq!(addr.ip().to_string(), "127.0.0.1");
        // To the letter: the line the code writes for that address and the file's sessions.
        assert_eq!(line, ready_line(addr, &[("loop".into(), "The loop".into()), ("hall".into(), hall_title.into())]), "{args:?}");
        assert_eq!(v["sessions"][1]["title"], json!(hall_title));
        // Answering as it is read: the sessions the host lists are the line's, each page served, its
        // script, and each view's data under each session's path (the views themselves are proven by
        // their clauses: C-051 the layout and the alarms, C-052 the dashboards, C-053 the tables and
        // the series).
        let (status, listed) = get(addr, "/api/sessions");
        assert_eq!((status, &listed["sessions"]), (200, &v["sessions"]), "{args:?}");
        let (status, head, _) = http(addr, "GET", "/assets/app.js", None);
        assert!(status == 200 && head.to_ascii_lowercase().contains("content-type: text/javascript"), "{args:?}: {status} {head}");
        let reads = page_reads();
        for s in v["sessions"].as_array().unwrap() {
            let path = s["path"].as_str().unwrap();
            let (status, head, body) = http(addr, "GET", path, None);
            assert!(status == 200 && head.to_ascii_lowercase().contains("content-type: text/html") && body.contains("<html"), "{args:?} {s}: {status} {head}");
            let (_, binding) = get(addr, &format!("{path}binding"));
            // A series to ask for, once its first sample has come (the cache fills as they come).
            let mut series = Value::Null;
            assert!(wait(Duration::from_secs(30), || {
                series = get(addr, &format!("{path}portal/api/series")).1["series"][0].clone();
                !series.is_null()
            }), "{args:?}: {path}: no series listed");
            let table = get(addr, &format!("{path}portal/api/tables")).1["tables"][0]["name"].clone();
            for read in &reads {
                // The page asks its drawing only of a binding with a layout.
                if read == "layout.svg" && binding["layout"].is_null() {
                    continue;
                }
                let query = match read.as_str() {
                    "portal/api/series/data" => format!("?source={}&series={}&from=0&to=9999999999999&points=600", enc(series["source"].as_str().unwrap()), enc(series["series"].as_str().unwrap())),
                    "portal/api/table/data" => format!("?name={}&limit=10&offset=0&to=9999999999999", enc(table.as_str().unwrap())),
                    _ => String::new(),
                };
                if read == "objects" {
                    let mut feed = Sse::open(addr, &format!("{path}objects"));
                    assert!(feed.status == 200 && feed.headers.contains("content-type: text/event-stream"), "{args:?}: {path}objects: {} {}", feed.status, feed.headers);
                    assert_eq!(feed.next(Duration::from_secs(10)).map(|e| e.0), Some("snapshot".to_string()), "{args:?}: {path}objects");
                    continue;
                }
                let (status, _, body) = http(addr, "GET", &format!("{path}{read}{query}"), None);
                assert_eq!(status, 200, "{args:?}: {path}{read}{query}: {body}");
            }
        }
        // Nothing else on standard output: standard input closed, the host stops, the stream ends.
        drop(child.stdin.take());
        let closed = Instant::now();
        let status = loop {
            if let Some(s) = child.try_wait().unwrap() {
                break s;
            }
            assert!(closed.elapsed() < Duration::from_secs(10), "{args:?}: it did not stop");
            std::thread::sleep(Duration::from_millis(50));
        };
        assert!(status.success(), "{args:?}: {status}");
        let mut rest = String::new();
        out.read_to_string(&mut rest).unwrap();
        assert_eq!(rest, "", "{args:?}: standard output holds the line alone");
    }
}

/// Every arrangement of the file, `--ready`, `json`, `--check` and a flag the executable does not
/// know (`--ready=json`), one to four of them, repeats among them, is a usage error but the five
/// forms the executable takes (a file alone, with `--check` after it or before it, with `--ready
/// json` after it or before it), a flag being an argument that starts with `--` and any other a
/// file's name (`json` alone among them): exit 64, the usage line alone on standard error, nothing
/// on standard output; and so is no argument at all.
#[test]
fn every_other_arrangement_of_the_arguments_is_a_usage_error() {
    let dir = tempfile::tempdir().unwrap();
    // A file the reader refuses: an arrangement taken as a run would answer 2, never 64.
    let file = dir.path().join("supervisao.toml");
    std::fs::write(&file, "not a supervisão file").unwrap();
    let tokens: [std::ffi::OsString; 5] = [file.as_os_str().to_owned(), "--ready".into(), "json".into(), "--check".into(), "--ready=json".into()];
    let file = |i: usize| i == 0 || i == 2;
    let takes = |a: &[usize]| match *a {
        [f] | [f, 3] | [3, f] | [f, 1, 2] | [1, 2, f] => file(f),
        _ => false,
    };
    let mut arrangements: Vec<Vec<usize>> = vec![vec![]];
    for len in 1..=4u32 {
        for n in 0..5usize.pow(len) {
            arrangements.push((0..len).map(|i| n / 5usize.pow(i) % 5).collect());
        }
    }
    assert_eq!(arrangements.len(), 1 + 5 + 25 + 125 + 625);
    let mut refused = 0;
    for a in &arrangements {
        let args: Vec<&std::ffi::OsString> = a.iter().map(|&i| &tokens[i]).collect();
        let out = supervisao(dir.path()).args(&args).stdin(Stdio::null()).output().unwrap();
        if takes(a) {
            assert_eq!(out.status.code(), Some(2), "{args:?}: taken, the file refused or missing");
            assert!(out.stdout.is_empty(), "{args:?}");
            continue;
        }
        refused += 1;
        assert_eq!(out.status.code(), Some(64), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        assert!(out.stdout.is_empty(), "{args:?}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), format!("{USAGE}\n"), "{args:?}");
    }
    assert_eq!(refused, arrangements.len() - 10, "ten taken: five forms, each with the file or `json` in the file's place");
}

/// A host that does not start writes nothing on standard output, its reason on standard error,
/// exit 2, for each way it does not start: a file missing, a file the reader refuses, its address
/// taken, a session that does not start; a `--ready` with another word, or beside `--check`, is a
/// usage error, exit 64.
#[test]
fn no_line_for_a_host_that_does_not_start_nor_for_another_word() {
    let dir = tempfile::tempdir().unwrap();
    let a = plant(&dir.path().join("bench-a"));
    let b = plant(&dir.path().join("bench-b"));
    let path = two_plants(dir.path(), &a, &b);
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let taken = held.local_addr().unwrap();
    let text = std::fs::read_to_string(&path).unwrap().replace("bind = \"127.0.0.1:0\"", &format!("bind = \"{taken}\""));
    std::fs::write(&path, text).unwrap();
    let no_line = |args: Vec<std::ffi::OsString>, reason: &dyn Fn(&str) -> bool| {
        let out = supervisao(dir.path()).args(&args).stdin(Stdio::null()).output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr).to_string();
        assert_eq!(out.status.code(), Some(2), "{args:?}: {err}");
        assert!(out.stdout.is_empty(), "{args:?}: no line: {}", String::from_utf8_lossy(&out.stdout));
        assert!(reason(&err), "{args:?}: {err}");
    };
    let ready = |p: &std::path::Path| vec![p.as_os_str().to_owned(), "--ready".into(), "json".into()];
    no_line(ready(&path), &|e| e.starts_with(&format!("cannot bind {taken}: ")));
    drop(held);
    // A file missing, a file the reader refuses (its address no address).
    let missing = dir.path().join("none.toml");
    no_line(ready(&missing), &|e| e.starts_with(&format!("{}: ", missing.display())));
    let text = std::fs::read_to_string(&path).unwrap();
    let nowhere = dir.path().join("nowhere.toml");
    std::fs::write(&nowhere, text.replace(&format!("bind = \"{taken}\""), "bind = \"nowhere\"")).unwrap();
    no_line(ready(&nowhere), &|e| e.starts_with(&format!("{}: ", nowhere.display())) && e.contains("bind"));
    // A session that does not start: the second's store pinned to a file that is no database.
    std::fs::write(&path, text.replace(&format!("bind = \"{taken}\""), "bind = \"127.0.0.1:0\"")).unwrap();
    let hall = dir.path().join("hall/project.toml");
    let project = std::fs::read_to_string(&hall).unwrap();
    assert!(project.contains("store = \"ram\""));
    std::fs::write(&hall, project.replace("store = \"ram\"", "store = { disk = \"taken.duckdb\" }")).unwrap();
    std::fs::write(dir.path().join("hall/taken.duckdb"), b"not a database").unwrap();
    no_line(ready(&path), &|e| e.starts_with("session `hall`: its project's instance: ") && e.contains("could not start") && e.contains("taken.duckdb"));
    let p = path.as_os_str().to_owned();
    for args in [
        vec![p.clone(), "--ready".into()],
        vec!["--ready".into(), p.clone()],
        vec![p.clone(), "--ready".into(), "xml".into()],
        vec![p.clone(), "--ready".into(), "JSON".into()],
        vec![p.clone(), "--ready=json".into()],
        vec![p.clone(), "--ready".into(), "json".into(), "--check".into()],
        vec!["--check".into(), p.clone(), "--ready".into(), "json".into()],
        vec![p.clone(), "json".into(), "--ready".into()],
    ] {
        let out = supervisao(dir.path()).args(&args).stdin(Stdio::null()).output().unwrap();
        assert_eq!(out.status.code(), Some(64), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), format!("{USAGE}\n"), "{args:?}");
    }
}

/// The views the plan names are the page's own: its routing's cases (`main.ts`'s `route`), the
/// layout its default, each named as its `#` fragment.
#[test]
fn the_views_the_plan_names_are_the_page_s_routing() {
    let plan = doc("supervisao-plan.md");
    let block = &plan[plan.find("## The ready line for a program").unwrap()..];
    let block = &block[..block[3..].find("\n## ").map(|i| i + 3).unwrap_or(block.len())];
    let said = block.find("its views are its").map(|i| &block[i..]).unwrap();
    let said = &said[..said.find('.').unwrap()];
    let mut plan_views: Vec<String> = said.split('`').filter(|t| t.starts_with('#')).map(|t| t.trim_start_matches('#').split('/').next().unwrap().to_string()).collect();
    plan_views.sort();
    let main_ts = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web/src/main.ts")).unwrap();
    let route = &main_ts[main_ts.find("function route()").unwrap()..];
    let route = &route[..route.find("\n  }\n").unwrap()];
    let default = route.split("switch (view || \"").nth(1).and_then(|r| r.split('"').next()).unwrap().to_string();
    let mut page_views: Vec<String> = route.split("case \"").skip(1).map(|c| c.split('"').next().unwrap().to_string()).chain([default]).collect();
    page_views.sort();
    assert_eq!(plan_views, page_views);
    assert_eq!(page_views, ["alarms", "dashboards", "layout", "series", "tables"]);
}

/// Every address the page reads under a session (`web/src`'s requests on `base(...)`: `getJson`,
/// `EventSource`, the layout's `fetch` of its drawing), its query left off and a number in its
/// path (a dashboard's) set to 0; the page's one write (`opc/write`, a POST, C-054's) left out.
fn page_reads() -> Vec<String> {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web/src");
    let mut reads = std::collections::BTreeSet::new();
    let mut writes = Vec::new();
    for entry in std::fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "ts") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for opener in ["${base(", "${base}/"] {
            for (at, _) in text.match_indices(opener) {
                let rest = &text[at..];
                let Some(slash) = rest.find("}/") else { continue };
                let tail = &rest[slash + 2..];
                let end = tail.find(['`', '?']).unwrap();
                let mut read = tail[..end].to_string();
                while let Some(open) = read.find("${") {
                    let close = read[open..].find('}').unwrap() + open;
                    read.replace_range(open..=close, "0");
                }
                let after = &text[at..(at + 200).min(text.len())];
                if after.contains("method: \"POST\"") {
                    writes.push(read);
                } else {
                    reads.insert(read);
                }
            }
        }
    }
    assert_eq!(writes, ["portal/api/opc/write"], "the page's one write, C-054's");
    for known in ["binding", "layout.svg", "objects", "dashboard/0", "portal/api/tables", "portal/api/table/data", "portal/api/series", "portal/api/series/data"] {
        assert!(reads.contains(known), "the page's reads as read here: {reads:?}");
    }
    reads.into_iter().collect()
}

/// An argument that is no UTF-8: unix's bytes, Windows' wide characters with an unpaired surrogate.
fn not_utf8(prefix: &str) -> std::ffi::OsString {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        let mut bytes = prefix.as_bytes().to_vec();
        bytes.push(0xff);
        std::ffi::OsString::from_vec(bytes)
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        let mut wide: Vec<u16> = prefix.encode_utf16().collect();
        wide.push(0xD800);
        std::ffi::OsString::from_wide(&wide)
    }
}

/// The edges of what a flag is, each in the file's place of the five forms the executable takes: an
/// argument of one dash (`-h`, `-`) or none that is no UTF-8 is a file's name (the run taken, the
/// file missing: exit 2, nothing on standard output); `--` alone and an argument starting with `--`
/// that is no UTF-8 after it are flags (exit 64, the usage line alone on standard error).
#[test]
fn a_flag_is_an_argument_that_starts_with_two_dashes_whatever_follows() {
    let edges: [(std::ffi::OsString, bool); 5] = [("-h".into(), false), ("-".into(), false), (not_utf8("x"), false), ("--".into(), true), (not_utf8("--"), true)];
    for (edge, is_flag) in &edges {
        let forms: [Vec<std::ffi::OsString>; 5] = [
            vec![edge.clone()],
            vec![edge.clone(), "--check".into()],
            vec!["--check".into(), edge.clone()],
            vec![edge.clone(), "--ready".into(), "json".into()],
            vec!["--ready".into(), "json".into(), edge.clone()],
        ];
        for args in forms {
            let out = exe().args(&args).stdin(Stdio::null()).output().unwrap();
            let err = String::from_utf8_lossy(&out.stderr).to_string();
            assert!(out.stdout.is_empty(), "{args:?}");
            if *is_flag {
                assert_eq!((out.status.code(), err.as_str()), (Some(64), format!("{USAGE}\n").as_str()), "{args:?}: a flag");
            } else {
                assert_eq!(out.status.code(), Some(2), "{args:?}: a file's name, missing: {err}");
                assert!(err.contains("cannot read"), "{args:?}: {err}");
            }
        }
    }
}

/// Without the flag, standard output holds the lines a person reads and nothing else, read to its
/// end once standard input closes: the address, each session's, the way to stop it (C-049's lines),
/// no ready line among them.
#[test]
fn without_the_flag_standard_output_holds_the_lines_a_person_reads_alone() {
    let dir = tempfile::tempdir().unwrap();
    let a = plant(&dir.path().join("bench-a"));
    let b = plant(&dir.path().join("bench-b"));
    let path = two_plants(dir.path(), &a, &b);
    let mut child = supervisao(dir.path()).arg(&path).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut first = String::new();
    out.read_line(&mut first).unwrap();
    let addr: SocketAddr = first.trim_end().strip_prefix("serving on http://").and_then(|r| r.strip_suffix('/')).and_then(|a| a.parse().ok()).unwrap_or_else(|| panic!("{first:?}"));
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
    let mut rest = String::new();
    out.read_to_string(&mut rest).unwrap();
    assert_eq!(format!("{first}{rest}"), format!("serving on http://{addr}/\nsession `loop` at http://{addr}/s/loop/\nsession `hall` at http://{addr}/s/hall/\nrunning; close stdin to stop\n"));
}

/// Each literal the executable matches (`--check`, `--ready`, `json`) misspelt, in its place in
/// each form the executable takes: its case changed (all capitals, the first letter a capital) and
/// each one-character deletion, insertion and replacement. Each is a usage error: exit 64, the usage
/// line alone on standard error, nothing on standard output.
#[test]
fn a_misspelt_flag_or_word_is_a_usage_error() {
    let dir = tempfile::tempdir().unwrap();
    // A file the reader refuses: a misspelling taken as a run would answer 2, never 64.
    let file = dir.path().join("supervisao.toml");
    std::fs::write(&file, "not a supervisão file").unwrap();
    let f = file.as_os_str().to_owned();
    let near = |word: &str| -> Vec<String> {
        let chars: Vec<char> = word.chars().collect();
        let mut out = vec![word.to_uppercase()];
        let first = chars.iter().position(|c| c.is_alphabetic()).unwrap();
        out.push(chars.iter().enumerate().map(|(i, c)| if i == first { c.to_ascii_uppercase() } else { *c }).collect());
        for i in 0..chars.len() {
            out.push(chars.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, c)| c).collect());
            let other = if chars[i] == 'x' { 'y' } else { 'x' };
            out.push(chars.iter().enumerate().map(|(j, c)| if j == i { other } else { *c }).collect());
        }
        for i in 0..=chars.len() {
            let mut v = chars.clone();
            v.insert(i, 'x');
            out.push(v.into_iter().collect());
        }
        out.sort();
        out.dedup();
        out.retain(|v| v != word);
        out
    };
    let mut runs = 0;
    let mut check = |args: Vec<std::ffi::OsString>| {
        let out = supervisao(dir.path()).args(&args).stdin(Stdio::null()).output().unwrap();
        assert_eq!(out.status.code(), Some(64), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        assert!(out.stdout.is_empty(), "{args:?}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), format!("{USAGE}\n"), "{args:?}");
        runs += 1;
    };
    for v in near("--check") {
        check(vec![f.clone(), v.clone().into()]);
        check(vec![v.into(), f.clone()]);
    }
    for v in near("--ready") {
        check(vec![f.clone(), v.clone().into(), "json".into()]);
        check(vec![v.into(), "json".into(), f.clone()]);
    }
    for v in near("json") {
        check(vec![f.clone(), "--ready".into(), v.clone().into()]);
        check(vec!["--ready".into(), v.into(), f.clone()]);
    }
    assert!(runs > 100, "{runs} misspellings run");
}

/// The system's own error for a write to a pipe whose reading end is closed: the reason a host says.
fn broken_pipe() -> std::io::Error {
    use std::io::Write;
    let (reader, mut writer) = std::io::pipe().unwrap();
    drop(reader);
    writer.write_all(b"x").unwrap_err()
}

/// A reader gone before the host writes (the pipe's reading end closed): the write fails, the
/// sessions are stopped (the first session's store on disk closed, its write-ahead log gone), the
/// reason on standard error, word for word, exit 74; with the flag, without it, and under `--check`
/// (no host). And with standard error's reader gone too (one pipe for both, as `2>&1` into a reader
/// that left): the same exit and the same stop, the reason lost; a usage error still 64 and a file
/// missing still 2 with standard error's reader gone.
#[test]
fn a_reader_gone_before_the_line_stops_the_host_with_exit_74() {
    let dir = tempfile::tempdir().unwrap();
    let a = plant(&dir.path().join("bench-a"));
    let b = plant(&dir.path().join("bench-b"));
    let path = two_plants(dir.path(), &a, &b);
    let project = dir.path().join("loop/project.toml");
    let text = std::fs::read_to_string(&project).unwrap();
    assert!(text.contains("store = \"ram\""));
    std::fs::write(&project, text.replace("store = \"ram\"", "store = { disk = \"loop.duckdb\" }")).unwrap();
    let store = dir.path().join("loop/loop.duckdb");
    let p = path.as_os_str().to_owned();
    let reason = broken_pipe();
    for (args, serves) in [(vec![p.clone(), "--ready".into(), "json".into()], true), (vec![p.clone()], true), (vec![p.clone(), "--check".into()], false)] {
        for both_gone in [false, true] {
            let _ = std::fs::remove_file(&store);
            let (reader, writer) = std::io::pipe().unwrap();
            drop(reader);
            let errors = if both_gone { Stdio::from(writer.try_clone().unwrap()) } else { Stdio::piped() };
            let out = supervisao(dir.path()).args(&args).stdin(Stdio::null()).stdout(writer).stderr(errors).output().unwrap();
            let err = String::from_utf8_lossy(&out.stderr).to_string();
            assert_eq!(out.status.code(), Some(74), "{args:?}, standard error's reader gone too: {both_gone}: {err}");
            if !both_gone {
                let said = if serves { format!("standard output: {reason}: the host stops\n") } else { format!("standard output: {reason}\n") };
                assert_eq!(err, said, "{args:?}");
            }
            if serves {
                // Its instances left, each stops after its grace, its store closed.
                assert!(wait(Duration::from_secs(20), || !instance_answers(&home_instances(dir.path()), &dir.path().join("loop/project.toml"))), "{args:?}, {both_gone}: the instance, left, still answers");
                assert!(wait(Duration::from_secs(10), || store.exists() && !dir.path().join("loop/loop.duckdb.wal").exists()), "{args:?}, {both_gone}: the sessions were not stopped");
            } else {
                assert!(!store.exists(), "{args:?}: a check started a session");
            }
        }
    }
    // Standard error's reader gone alone: a usage error is still 64, a file missing still 2, a host
    // whose address is taken still 2.
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let taken_file = dir.path().join("taken.toml");
    std::fs::write(&taken_file, std::fs::read_to_string(&path).unwrap().replace("bind = \"127.0.0.1:0\"", &format!("bind = \"{}\"", held.local_addr().unwrap()))).unwrap();
    for (args, code) in [(vec![p.clone(), "--ready".into()], 64), (vec![dir.path().join("none.toml").into_os_string(), "--ready".into(), "json".into()], 2), (vec![taken_file.into_os_string(), "--ready".into(), "json".into()], 2)] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let out = supervisao(dir.path()).args(&args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(writer).output().unwrap();
        assert_eq!(out.status.code(), Some(code), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }
}

/// The stop's reasons. A supervisão file whose source ends in error while the host serves (the
/// worked example's log as a family from midnight, its one file's lines carrying no stamp and its
/// name no date, so the backfill finds no start point): with the flag, once the session's health
/// says the source failed, standard input closed, the reason said at the stop on standard error
/// word for word, standard output holding the line alone, exit 0; the same with standard error's
/// reader gone (the reason lost, the exit 0 all the same); with standard output's reader gone, 74,
/// standard error the 74 reason and, when the source had failed before the stop (no wait being
/// possible there), the stop's reason after it.
#[test]
fn the_stop_says_a_source_s_end_in_error_on_standard_error_alone() {
    let dir = tempfile::tempdir().unwrap();
    let mut ex = example();
    assert!(ex.host.contains("bind = \"127.0.0.1:8902\""));
    ex.host = ex.host.replace("bind = \"127.0.0.1:8902\"", "bind = \"127.0.0.1:0\"");
    for (from, to) in [("store = \"ram\"\n", "store = \"ram\"\nstart = \"midnight\"\n"), ("file = \"sorts.log\"", "dir = \"logs\"\npattern = \"sorts-(?P<idx>\\\\d+)\\\\.log\"")] {
        assert!(ex.project.contains(from), "{from}");
        ex.project = ex.project.replace(from, to);
    }
    let path = write_example(dir.path(), &ex);
    std::fs::create_dir_all(dir.path().join("loop/logs")).unwrap();
    std::fs::write(dir.path().join("loop/logs/sorts-1.log"), "no stamp here SORT outlet=1 travel=1.0 rate=2.0\n").unwrap();
    let said = "session `loop`, sorter: backfill: cannot locate the start point: no line timestamps parse and the file names carry no dates; check the timestamp spec\n";
    // With the flag, standard error read or its reader gone: the line, the source failed, the stop.
    for errors_gone in [false, true] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let errors = if errors_gone { Stdio::from(writer) } else { Stdio::piped() };
        let mut child = supervisao(dir.path()).arg(&path).args(["--ready", "json"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(errors).spawn().unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        let v: Value = serde_json::from_str(line.trim_end()).unwrap_or_else(|e| panic!("{e}: {line:?}"));
        let addr: SocketAddr = v["address"].as_str().unwrap().trim_start_matches("http://").trim_end_matches('/').parse().unwrap();
        assert!(wait(Duration::from_secs(20), || get(addr, "/s/loop/portal/api/session").1["health"]["sorter"]["state"] == json!("failed")), "the source did not fail");
        drop(child.stdin.take());
        let status = child.wait().unwrap();
        let mut rest = String::new();
        out.read_to_string(&mut rest).unwrap();
        assert_eq!((status.code(), rest.as_str()), (Some(0), ""), "standard error's reader gone: {errors_gone}");
        if !errors_gone {
            let mut err = String::new();
            child.stderr.take().unwrap().read_to_string(&mut err).unwrap();
            assert_eq!(err, said);
        }
    }
    // Standard output's reader gone: 74, the 74 reason first, the stop's after it if it came.
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let out = supervisao(dir.path()).arg(&path).args(["--ready", "json"]).stdin(Stdio::null()).stdout(writer).stderr(Stdio::piped()).output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    let first = format!("standard output: {}: the host stops\n", broken_pipe());
    assert_eq!(out.status.code(), Some(74), "{err}");
    assert!(err == first || err == format!("{first}{said}"), "{err}");
}

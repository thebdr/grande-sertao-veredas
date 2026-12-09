//! C-057: the host tells a program where it serves. With `--ready json` the real executable's
//! standard output holds one line, the plan's format to the letter, written once the address
//! answers; the plan's own example is the worked example's line as the code writes it.

mod common;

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
    // and letters beyond ASCII written as JSON writes them, the line one line, read back whole.
    let title = "The \"hall\" \\ west\nnext\ttab \u{1} ação";
    let line = ready_line("[::1]:8902".parse().unwrap(), &[("loop".into(), "The loop".into()), ("hall".into(), title.into())]);
    assert_eq!(
        line,
        "{\"format\":\"veredas-supervisao-ready\",\"version\":1,\"address\":\"http://[::1]:8902/\",\"sessions\":[{\"name\":\"loop\",\"title\":\"The loop\",\"path\":\"/s/loop/\"},{\"name\":\"hall\",\"title\":\"The \\\"hall\\\" \\\\ west\\nnext\\ttab \\u0001 ação\",\"path\":\"/s/hall/\"}]}"
    );
    assert!(!line.contains(['\n', '\r']));
    let v: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(v["sessions"][1]["title"], json!(title));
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
        let mut child = exe().args(&args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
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
        // Answering as it is read: the sessions the host lists are the line's, each page served.
        let (status, listed) = get(addr, "/api/sessions");
        assert_eq!((status, &listed["sessions"]), (200, &v["sessions"]), "{args:?}");
        for s in v["sessions"].as_array().unwrap() {
            let (status, head, body) = http(addr, "GET", s["path"].as_str().unwrap(), None);
            assert!(status == 200 && head.to_ascii_lowercase().contains("content-type: text/html") && body.contains("<html"), "{args:?} {s}: {status} {head}");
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

/// A host that does not start writes nothing on standard output, its reason on standard error,
/// exit 2; a `--ready` with another word, or beside `--check`, is a usage error, exit 64.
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
    let out = exe().arg(&path).args(["--ready", "json"]).stdin(Stdio::null()).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty(), "no line: {}", String::from_utf8_lossy(&out.stdout));
    assert!(String::from_utf8_lossy(&out.stderr).starts_with(&format!("cannot bind {taken}: ")), "{}", String::from_utf8_lossy(&out.stderr));
    drop(held);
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
        let out = exe().args(&args).stdin(Stdio::null()).output().unwrap();
        assert_eq!(out.status.code(), Some(64), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), format!("{USAGE}\n"), "{args:?}");
    }
}

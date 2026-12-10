//! The gated writes listed for a program (contract: C-208): `veredas-comissionador writes <test>
//! --project <project.toml> [--json]`, nothing run, held to `docs/comissionador-output.md`'s blocks.

use crate::common;

use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Output};

use common::*;
use serde_json::Value;

/// The executable in `dir`, its home `dir` too: an instance it started would be that folder's.
fn exe(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_veredas-comissionador")).current_dir(dir).env("HOME", dir).args(args).output().unwrap()
}

fn out(o: &Output) -> (i32, Vec<String>, Vec<String>) {
    let lines = |b: &[u8]| String::from_utf8_lossy(b).lines().map(str::to_string).collect::<Vec<_>>();
    (o.status.code().unwrap_or(-1), lines(&o.stdout), lines(&o.stderr))
}

/// The kind of a JSON value, an object's by its keys and a list's by its first member's.
fn shape(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(_) => "truth".into(),
        Value::Number(_) => "number".into(),
        Value::String(_) => "text".into(),
        Value::Array(a) => format!("[{}]", a.first().map(shape).unwrap_or_default()),
        Value::Object(o) => {
            let fields: BTreeMap<&String, String> = o.iter().map(|(k, v)| (k, shape(v))).collect();
            format!("{fields:?}")
        }
    }
}

/// The page's JSON blocks, the gated writes' first.
fn reference() -> Vec<Value> {
    blocks("comissionador-output.md", "json").iter().map(|b| serde_json::from_str(b).unwrap()).collect()
}

/// The one line `writes --json` printed, read.
fn one(stdout: &[String]) -> Value {
    assert_eq!(stdout.len(), 1, "{stdout:?}");
    serde_json::from_str(&stdout[0]).unwrap()
}

#[test]
fn a_test_s_gated_writes_and_the_session_s_replies_are_listed_with_their_fingerprint_nothing_run() {
    let dir = tempfile::tempdir().unwrap();
    let bench = plant(dir.path());
    std::fs::write(dir.path().join("plant.log"), "").unwrap();
    std::fs::write(dir.path().join("project.toml"), project_text(&bench, false, 4)).unwrap();
    std::fs::write(dir.path().join("armed.toml"), project_text(&bench, true, 4)).unwrap();
    std::fs::write(dir.path().join("w.test"), test_of("  step w write plc_main.run := 1\n  step s send   sorter.command(code: 0)\n")).unwrap();
    let blocks = reference();
    // For a program: one object, the page's to the letter but for the fingerprint's digits.
    let (code, stdout, stderr) = out(&exe(dir.path(), &["writes", "w.test", "--project", "project.toml", "--json"]));
    assert_eq!((code, stderr.len()), (0, 0), "{stderr:?}");
    let got = one(&stdout);
    assert_eq!(shape(&got), shape(&blocks[0]));
    let fp = got["fingerprint"].as_str().unwrap().to_string();
    assert!(fp.len() == 32 && fp.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()), "{fp}");
    let mut want = blocks[0].clone();
    want["fingerprint"] = Value::String(fp.clone());
    assert_eq!(got, want);
    // The fingerprint a refused run names and a confirmed run is held to: the same.
    let (code, _, stderr) = out(&exe(dir.path(), &["run", "w.test", "--project", "project.toml"]));
    assert_eq!(code, 4, "{stderr:?}");
    assert_eq!(stderr[0].split('`').nth(1), Some(fp.as_str()));
    // For a person: the lines a refused run prints, their fingerprint the same.
    let (code, stdout, _) = out(&exe(dir.path(), &["writes", "w.test", "--project", "project.toml"]));
    assert_eq!(code, 0);
    assert_eq!(
        stdout,
        [
            format!("its 2 gated writes and the session's 1 reply, confirmed as `{fp}`"),
            "  write plc_main.run := 1".to_string(),
            "  send sorter.command(code: 0)".to_string(),
            "  sorter: on announce reply answer(item: from item, dest: \"4\", flag: \"1\")".to_string(),
        ]
    );
    assert_eq!(&stderr[1..], &stdout[1..], "the refused run's listing");
    // A project arming the switch itself: said, a run asking for no confirmation.
    let (_, stdout, _) = out(&exe(dir.path(), &["writes", "w.test", "--project", "armed.toml", "--json"]));
    assert_eq!((one(&stdout)["project_arms"].clone(), one(&stdout)["fingerprint"].clone()), (Value::Bool(true), Value::String(fp.clone())));
    let (_, stdout, _) = out(&exe(dir.path(), &["writes", "w.test", "--project", "armed.toml"]));
    assert_eq!(stdout.last().map(String::as_str), Some("the project arms portal's write switch itself: a run asks for no confirmation"));
    // A test that writes nothing: no fingerprint, nothing to confirm.
    std::fs::write(dir.path().join("r.test"), test_of("  step a check plc_main.level < 5\n")).unwrap();
    let (code, stdout, _) = out(&exe(dir.path(), &["writes", "r.test", "--project", "project.toml", "--json"]));
    let got = one(&stdout);
    assert_eq!((code, got["writes"].clone(), got["fingerprint"].clone()), (0, Value::Array(Vec::new()), Value::Null));
    let (_, stdout, _) = out(&exe(dir.path(), &["writes", "r.test", "--project", "project.toml"]));
    assert_eq!(stdout, ["the test writes nothing: a run asks for no confirmation"]);
    // Nothing ran: no run kept, no instance started, no store made.
    assert!(!dir.path().join("runs").exists());
    assert!(!dir.path().join(".local").exists(), "no instance's folder");
    assert_eq!(bench.channel("machine").unwrap().status().peers.len(), 0, "no session at the plant");
}

#[test]
fn problems_a_project_that_does_not_load_and_a_wrong_command_line() {
    let dir = tempfile::tempdir().unwrap();
    let blocks = reference();
    std::fs::write(dir.path().join("t.test"), test_of("  step a stop maybe\n")).unwrap();
    std::fs::write(dir.path().join("good.test"), test_of("  step a stop pass\n")).unwrap();
    std::fs::write(dir.path().join("project.toml"), "format = \"veredas-project\"\nversion = 9\nname = \"x\"\n").unwrap();
    // A test with problems: each with its place, exit 1.
    let (code, stdout, stderr) = out(&exe(dir.path(), &["writes", "t.test", "--project", "project.toml", "--json"]));
    assert_eq!((code, stderr.len()), (1, 0), "{stderr:?}");
    assert_eq!(one(&stdout), blocks[1], "the page's example, made of this test");
    // For a person, on standard error as `check` prints them.
    let (code, stdout, stderr) = out(&exe(dir.path(), &["writes", "t.test", "--project", "project.toml"]));
    assert_eq!((code, stdout.len()), (1, 0));
    assert!(stderr[0].starts_with("t.test:6:"), "{stderr:?}");
    // A project that does not load: refused, its kind `project`, exit 4.
    let (code, stdout, stderr) = out(&exe(dir.path(), &["writes", "good.test", "--project", "project.toml", "--json"]));
    assert_eq!((code, stderr.len()), (4, 0), "{stderr:?}");
    assert_eq!(one(&stdout), blocks[2], "the page's example, made of this project");
    let (code, stdout, stderr) = out(&exe(dir.path(), &["writes", "good.test", "--project", "project.toml"]));
    assert_eq!((code, stdout.len()), (4, 0));
    assert!(stderr[0].starts_with("project.toml: "), "{stderr:?}");
    // A wrong command line: the usage on standard error, nothing on standard output, `--json` or not.
    for args in [
        vec!["writes"],
        vec!["writes", "good.test"],
        vec!["writes", "good.test", "--project"],
        vec!["writes", "good.test", "--project", "project.toml", "--project", "project.toml"],
        vec!["writes", "good.test", "--project", "project.toml", "--json", "--json"],
        vec!["writes", "good.test", "--project", "project.toml", "--arm", "x"],
        vec!["writes", "--json", "--project", "project.toml"],
    ] {
        let (code, stdout, stderr) = out(&exe(dir.path(), &args));
        assert_eq!((code, stdout.len()), (2, 0), "{args:?}");
        assert!(stderr[0].starts_with("usage: "), "{args:?}: {stderr:?}");
    }
}

//! The gate in two passes (contract C-300). Not a law: it has no L-number and judges no manifest.
//! `tools/gate.sh` runs a selection's tests in two passes and holds the machine's lock for the
//! second alone; `.config/nextest.toml` names the tests of that second pass. The script is the
//! repository's own, run by `/bin/sh` with a stand-in `cargo` and a stand-in `flock` first on its
//! PATH: each writes down how it was called, and the stand-in `cargo` ends with the code the test
//! gives the step it was called for. The runner's file is the repository's own too.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The runner's own name for the tests its file puts in no test group.
const QUIET: &str = "group(@global)";
const LOCKED: &str = "not group(@global)";
const LOCK: &str = "/tmp/veredas-suite.lock";

const CARGO: &str = r#"#!/bin/sh
{ echo "== cargo ${GATE_VIA:-free}"; for a in "$@"; do echo "$a"; done; } >> "$GATE_LOG"
for a in "$@"; do
    case "$a" in
        --no-run) exit "${GATE_BUILD:-0}" ;;
        'group(@global)') exit "${GATE_QUIET:-0}" ;;
        'not group(@global)') exit "${GATE_LOCKED:-0}" ;;
    esac
done
exit 99
"#;

const FLOCK: &str = r#"#!/bin/sh
{ echo "== flock"; echo "$1"; } >> "$GATE_LOG"
shift
GATE_VIA=locked exec "$@"
"#;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// One call a stand-in wrote down: who was called (`cargo free`, `cargo locked`, `flock`) and its
/// arguments, one a line.
type Call = (String, Vec<String>);

struct Run {
    code: i32,
    stderr: String,
    calls: Vec<Call>,
}

/// The script run with `args`, the stand-in `cargo` ending its build, its unlocked pass and its
/// locked pass with `codes`. Ended and failed by name if it has not finished in twenty seconds (a
/// stand-in not found would leave the real `flock` waiting for the machine's lock).
fn gate(name: &str, args: &[&str], codes: (i32, i32, i32)) -> Run {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("gate-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("bin")).unwrap();
    for (tool, text) in [("cargo", CARGO), ("flock", FLOCK)] {
        let path = dir.join("bin").join(tool);
        fs::write(&path, text).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let log = dir.join("calls.log");
    let mut child = Command::new("/bin/sh")
        .arg(repo().join("tools/gate.sh"))
        .args(args)
        .env_clear()
        .env("PATH", format!("{}:/usr/bin:/bin", dir.join("bin").display()))
        .env("GATE_LOG", &log)
        .env("GATE_BUILD", codes.0.to_string())
        .env("GATE_QUIET", codes.1.to_string())
        .env("GATE_LOCKED", codes.2.to_string())
        .current_dir(&dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > Duration::from_secs(20) {
            child.kill().unwrap();
            panic!("{name}: tools/gate.sh {args:?} had not ended after twenty seconds");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let out = child.wait_with_output().unwrap();
    let text = fs::read_to_string(&log).unwrap_or_default();
    let mut calls: Vec<Call> = Vec::new();
    for line in text.lines() {
        match line.strip_prefix("== ") {
            Some(who) => calls.push((who.to_string(), Vec::new())),
            None => calls.last_mut().unwrap_or_else(|| panic!("{name}: a line before any call: {line}")).1.push(line.to_string()),
        }
    }
    Run { code: out.status.code().unwrap_or_else(|| panic!("{name}: ended by a signal")), stderr: String::from_utf8_lossy(&out.stderr).into_owned(), calls }
}

fn call(who: &str, args: &[&str]) -> Call {
    (who.to_string(), args.iter().map(|a| a.to_string()).collect())
}

/// The three steps of a green run of `selection`, as the stand-ins write them down.
fn green(selection: &[&str]) -> Vec<Call> {
    let with = |who: &str, tail: &[&str]| -> Call {
        (who.to_string(), ["nextest", "run"].iter().chain(selection).chain(tail).map(|a| a.to_string()).collect())
    };
    vec![
        with("cargo free", &["--no-run"]),
        with("cargo free", &["--no-fail-fast", "--no-tests=pass", "-E", QUIET]),
        call("flock", &[LOCK]),
        with("cargo locked", &["--no-fail-fast", "--no-tests=pass", "-E", LOCKED]),
    ]
}

#[test]
fn the_build_then_the_ungrouped_tests_with_no_lock_then_the_grouped_tests_behind_it() {
    let selection = ["--profile", "no-browser", "-p", "leis", "-p", "veredas-x", "--features", "a b", ""];
    let run = gate("order", &selection, (0, 0, 0));
    assert_eq!(run.code, 0, "{}", run.stderr);
    // The selection reaches each step whole and in order, an argument with a space and an empty one
    // kept; the lock is asked for once, for the last step alone, and it is the machine's.
    assert_eq!(run.calls, green(&selection));
    // The two passes are each other's rest: no test of the selection is run twice or left out.
    assert_eq!(LOCKED, format!("not {QUIET}"));
}

#[test]
fn with_no_argument_the_selection_is_the_runner_s_default() {
    let run = gate("bare", &[], (0, 0, 0));
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert_eq!(run.calls, green(&[]));
}

#[test]
fn a_filter_of_the_caller_s_is_refused_before_anything_runs() {
    let cases: [&[&str]; 8] = [
        &["-E", "test(x)", "-p", "leis"],
        &["-p", "leis", "-E", "test(x)"],
        &["-p", "leis", "-Etest(x)"],
        &["-p", "leis", "--filterset", "test(x)"],
        &["--filterset=test(x)", "-p", "leis"],
        &["-p", "leis", "--filter-expr", "test(x)"],
        &["-p", "leis", "--filter-expr=test(x)"],
        &["-E"],
    ];
    for (i, args) in cases.iter().enumerate() {
        let run = gate(&format!("filter-{i}"), args, (0, 0, 0));
        let named = args.iter().find(|a| a.starts_with("-E") || a.starts_with("--filter")).unwrap();
        assert_eq!(run.code, 2, "{args:?}");
        assert_eq!(run.stderr, format!("tools/gate.sh: no filter of the caller's ({named}): select by package, binary or profile\n"), "{args:?}");
        assert_eq!(run.calls, Vec::<Call>::new(), "{args:?}: nothing is built or run");
    }
    // A package or a feature that only looks like one is the selection's.
    let run = gate("filter-not", &["-p", "E", "--features", "filterset"], (0, 0, 0));
    assert_eq!((run.code, run.calls), (0, green(&["-p", "E", "--features", "filterset"])));
}

#[test]
fn a_build_that_fails_ends_the_run_with_its_code_and_no_test_runs() {
    for code in [101, 1] {
        let run = gate(&format!("build-{code}"), &["-p", "leis"], (code, 0, 0));
        assert_eq!(run.code, code);
        assert_eq!(run.calls, green(&["-p", "leis"])[..1].to_vec());
    }
}

#[test]
fn both_passes_always_run_and_the_run_ends_with_the_first_failing_pass_s_code() {
    for (quiet, locked, want) in [(0, 0, 0), (100, 0, 100), (0, 100, 100), (100, 4, 100), (4, 100, 4), (0, 4, 4)] {
        let run = gate(&format!("codes-{quiet}-{locked}"), &["-p", "leis"], (0, quiet, locked));
        assert_eq!(run.code, want, "the unlocked pass ended {quiet}, the locked {locked}");
        assert_eq!(run.calls, green(&["-p", "leis"]), "the unlocked pass ended {quiet}, the locked {locked}: every step ran");
    }
}

#[test]
fn the_caller_s_own_run_flags_are_dropped_wherever_they_stand() {
    // `--no-run` would end the passes before a test ran and `--fail-fast` would hide the failures
    // after the first; `--no-fail-fast` is refused by the runner beside `--no-run`. Each is the
    // script's to give, once, where it belongs.
    for (i, args) in [
        &["--no-fail-fast", "-p", "leis"][..],
        &["-p", "leis", "--fail-fast"],
        &["--no-run", "-p", "leis", "--no-fail-fast", "--fail-fast", "--no-run"],
    ]
    .iter()
    .enumerate()
    {
        let run = gate(&format!("flags-{i}"), args, (0, 0, 0));
        assert_eq!((run.code, run.calls), (0, green(&["-p", "leis"])), "{args:?}");
    }
}

#[test]
fn every_test_given_every_thread_of_its_run_is_in_the_timed_group_and_no_other_is() {
    let text = fs::read_to_string(repo().join(".config/nextest.toml")).unwrap();
    let file: toml::Table = toml::from_str(&text).unwrap();
    // A test is behind the lock when the file puts it in a group, whichever: the timed group runs a
    // test at a time, and no group is named that the file does not define.
    let groups = file["test-groups"].as_table().unwrap();
    assert_eq!(groups["timed"]["max-threads"].as_integer(), Some(1));
    // Overrides are read from the default profile alone: one in another profile would place a test
    // for that profile's runs only, and the gate runs under more than one.
    let mut timed = 0;
    let mut grouped = Vec::new();
    for (name, profile) in file["profile"].as_table().unwrap() {
        let overrides = profile.get("overrides").and_then(toml::Value::as_array).cloned().unwrap_or_default();
        assert!(name == "default" || overrides.is_empty(), "profile `{name}` has overrides of its own");
        for o in &overrides {
            let filter = o["filter"].as_str().unwrap();
            let every_thread = o.get("threads-required").map(|t| t.as_str() == Some("num-cpus"));
            let group = o.get("test-group").map(|g| g.as_str().unwrap());
            match (every_thread, group) {
                (Some(true), Some("timed")) => timed += 1,
                (None, Some(g)) if g != "timed" => assert!(groups.contains_key(g), "the group `{g}` is not one of the file's: {filter}"),
                (None, None) => {}
                other => panic!("an override that gives every thread without the timed group, or the group without every thread ({other:?}): {filter}"),
            }
            grouped.extend(group.map(|g| (g.to_string(), text.find(filter).unwrap())));
        }
    }
    // The runner places a test by the first override that names a setting: the timed ones stand
    // before every other group's, so a timed test of a browser binary is in the timed group.
    assert!(timed >= 1, "no override names the timed group");
    let last_timed = grouped.iter().filter(|(g, _)| g == "timed").map(|(_, at)| *at).max().unwrap();
    for (g, at) in grouped.iter().filter(|(g, _)| g != "timed") {
        assert!(last_timed < *at, "a timed override after the override of the group `{g}`");
    }
}

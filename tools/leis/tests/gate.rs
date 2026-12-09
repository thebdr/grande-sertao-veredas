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
if [ "$2" = list ]; then
    printf '%s' "$GATE_LIST"
    exit "${GATE_LIST_CODE:-0}"
fi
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
    gate_listing(name, args, codes, ("leis::timed a_grouped_test\n", 0))
}

/// The same, the stand-in `cargo` answering the listing of the grouped tests with `listing`'s text
/// and code.
fn gate_listing(name: &str, args: &[&str], codes: (i32, i32, i32), listing: (&str, i32)) -> Run {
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
        .env("GATE_LIST", listing.0)
        .env("GATE_LIST_CODE", listing.1.to_string())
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

/// The steps of a green run of `selection` that holds a grouped test, as the stand-ins write them
/// down: the build, the unlocked pass, the listing of the grouped tests, the lock, the locked pass.
fn green(selection: &[&str]) -> Vec<Call> {
    let with = |who: &str, tail: &[&str]| -> Call {
        (who.to_string(), ["nextest", "run"].iter().chain(selection).chain(tail).map(|a| a.to_string()).collect())
    };
    vec![
        with("cargo free", &["--no-run"]),
        with("cargo free", &["--no-fail-fast", "--no-tests=pass", "-E", QUIET]),
        listing(selection),
        call("flock", &[LOCK]),
        with("cargo locked", &["--no-fail-fast", "--no-tests=pass", "-E", LOCKED]),
    ]
}

/// The call that asks the runner which of `selection`'s tests are grouped, one a line.
fn listing(selection: &[&str]) -> Call {
    ("cargo free".to_string(), ["nextest", "list"].iter().chain(selection).chain(&["--message-format", "oneline", "-E", LOCKED]).map(|a| a.to_string()).collect())
}

#[test]
fn the_build_then_the_ungrouped_tests_with_no_lock_then_the_grouped_tests_behind_it() {
    // Every kind of argument a selection holds, in both spellings where there are two; what an
    // option names may hold a space (features).
    let selection = [
        "--profile", "no-browser", "-P", "default", "--profile=no-browser", "-p", "leis", "--package", "veredas-x", "--package=veredas-y", "--exclude", "veredas-z", "--exclude=w",
        "--test", "gate", "--test=real_tree", "--bin", "b", "--bin=c", "-F", "a b", "--features", "veredas-oficina/driver", "--features=x,y", "--workspace", "--lib", "--bins",
        "--tests", "--all-targets", "--all-features", "--no-default-features", "--locked", "--offline", "--frozen",
    ];
    let run = gate("order", &selection, (0, 0, 0));
    assert_eq!(run.code, 0, "{}", run.stderr);
    // The selection reaches each step whole and in order; the lock is asked for once, for the last
    // step alone, and it is the machine's.
    assert_eq!(run.calls, green(&selection));
}

#[test]
fn with_no_argument_the_selection_is_the_runner_s_default() {
    let run = gate("bare", &[], (0, 0, 0));
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert_eq!(run.calls, green(&[]));
}

#[test]
fn whatever_is_no_selection_is_refused_before_anything_runs() {
    let no_selection = |a: &str| format!("tools/gate.sh: `{a}` is no selection: packages, test binaries, features, a profile and cargo's lock flags alone\n");
    // An argument that is none of a selection's, first, last and between two that are: a filter of
    // the caller's in every spelling the runner reads (alone, with its expression attached, behind
    // another short flag as `-vE`), a test's name, the run's own flags, another runner's file, a
    // `--` and an argument of the test binaries', an empty argument, a value attached to its short
    // option.
    let strangers = [
        "-E", "-Etest(x)", "--filterset", "--filterset=test(x)", "--filter-expr", "--filter-expr=test(x)", "-vEtest(x)", "-vE", "-rE", "-v", "test(x)", "a_test_s_name",
        "--no-run", "--no-fail-fast", "--fail-fast", "--ff", "--nff", "--max-fail", "--max-fail=1", "--no-tests=fail", "--retries", "--test-threads", "-j", "--run-ignored",
        "--config-file", "--config-file=/dev/null", "--tool-config-file", "--config", "--manifest-path", "--", "--ignored", "", " ", "-pleis", "-Fx", "-Pdefault", "--Package", "--packages",
        "-E=test(x)", "-vE=test(x)", "--tool-config-file=x", "--run-ignored=all", "--test-threads=1", "--retries=1", "--no-capture", "--nocapture", "--release", "--cargo-profile=x",
        "--target=x", "--jobs=1", "--build-jobs=1", "--partition=count:1/2", "--status-level=all", "--failure-output=never", "--archive-file=x", "--workspace-remap=x", "--pack", "--packag",
    ];
    for (i, stranger) in strangers.iter().enumerate() {
        for (place, args) in [vec![*stranger, "-p", "leis"], vec!["-p", "leis", *stranger], vec!["--workspace", *stranger, "--locked"]].iter().enumerate() {
            let run = gate(&format!("stranger-{i}-{place}"), args, (0, 0, 0));
            assert_eq!((run.code, run.stderr.as_str()), (2, no_selection(stranger).as_str()), "{args:?}");
            assert_eq!(run.calls, Vec::<Call>::new(), "{args:?}: nothing is built or run");
        }
    }
    // An option that names something, with nothing after it or with what begins with a dash: the
    // runner would read that as a flag of its own, a filter among them.
    for (i, option) in ["-p", "--package", "--exclude", "--test", "--bin", "-F", "--features", "-P", "--profile"].iter().enumerate() {
        let run = gate(&format!("bare-{i}"), &["--workspace", option], (0, 0, 0));
        assert_eq!((run.code, run.stderr), (2, format!("tools/gate.sh: `{option}` names nothing\n")));
        assert_eq!(run.calls, Vec::<Call>::new());
        for (j, value) in ["-E", "-vEtest(x)", "--no-run", "-", "--"].iter().enumerate() {
            let run = gate(&format!("dash-{i}-{j}"), &[option, value, "test(x)"], (0, 0, 0));
            assert_eq!((run.code, run.stderr), (2, format!("tools/gate.sh: `{option}` names nothing (`{value}` begins with a dash)\n")));
            assert_eq!(run.calls, Vec::<Call>::new());
        }
    }
    for (i, joined) in ["--package=-vEtest(x)", "--exclude=-E", "--test=--no-run", "--bin=-", "--features=-vE", "--profile=--config-file"].iter().enumerate() {
        let run = gate(&format!("joined-{i}"), &["-p", "leis", joined], (0, 0, 0));
        assert_eq!((run.code, run.stderr), (2, format!("tools/gate.sh: `{joined}` names nothing (its value begins with a dash)\n")));
        assert_eq!(run.calls, Vec::<Call>::new());
    }
    // What only looks like one of those is the selection's: a package named `E`, a feature named
    // like a flag without its dashes, a name with a dash inside it.
    let kept = ["-p", "E", "--features", "filterset", "--test", "no-run", "--package=a-b"];
    let run = gate("kept", &kept, (0, 0, 0));
    assert_eq!((run.code, run.calls), (0, green(&kept)));
}

/// The script below its header comment, to the letter. A line added anywhere in it (before the
/// loop, in an arm, after the passes) is a change to what a run does that no list of calls could
/// be sure to show, so the whole text is held: who changes the script changes this copy with it.
const BODY: &str = r#"set -u
refuse() {
    echo "tools/gate.sh: $1" >&2
    exit 2
}
n=$#
while [ "$n" -gt 0 ]; do
    a=$1
    shift
    n=$((n - 1))
    case "$a" in
        -p | --package | --exclude | --test | --bin | -F | --features | -P | --profile)
            [ "$n" -gt 0 ] || refuse "\`$a\` names nothing"
            v=$1
            shift
            n=$((n - 1))
            case "$v" in
                -*) refuse "\`$a\` names nothing (\`$v\` begins with a dash)" ;;
            esac
            set -- "$@" "$a" "$v"
            ;;
        --package=-* | --exclude=-* | --test=-* | --bin=-* | --features=-* | --profile=-*)
            refuse "\`$a\` names nothing (its value begins with a dash)"
            ;;
        --package=* | --exclude=* | --test=* | --bin=* | --features=* | --profile=*)
            set -- "$@" "$a"
            ;;
        --workspace | --lib | --bins | --tests | --all-targets | --all-features | --no-default-features | --locked | --offline | --frozen)
            set -- "$@" "$a"
            ;;
        *)
            refuse "\`$a\` is no selection: packages, test binaries, features, a profile and cargo's lock flags alone"
            ;;
    esac
done
cargo nextest run "$@" --no-run || exit $?
cargo nextest run "$@" --no-fail-fast --no-tests=pass -E 'group(@global)'
quiet=$?
if grouped=$(cargo nextest list "$@" --message-format oneline -E 'not group(@global)') && [ -z "$grouped" ]; then
    exit "$quiet"
fi
flock /tmp/veredas-suite.lock cargo nextest run "$@" --no-fail-fast --no-tests=pass -E 'not group(@global)'
locked=$?
[ "$quiet" -eq 0 ] || exit "$quiet"
exit "$locked"
"#;

#[test]
fn the_script_is_its_header_comment_and_this_body_and_nothing_else() {
    let script = fs::read_to_string(repo().join("tools/gate.sh")).unwrap();
    let mut lines = script.split_inclusive('\n');
    assert_eq!(lines.next(), Some("#!/bin/sh\n"));
    let header: usize = lines.take_while(|l| l.starts_with('#')).map(str::len).sum();
    assert_eq!(&script["#!/bin/sh\n".len() + header..], BODY);
}

/// The script takes what its `case` lists and nothing else, so the list is held to the letter: an
/// entry added or widened lets through an argument no list of strangers could be sure to offer.
#[test]
fn the_arguments_the_script_takes_are_these_and_no_other() {
    let script = fs::read_to_string(repo().join("tools/gate.sh")).unwrap();
    let patterns: Vec<&str> = script.lines().skip_while(|l| !l.starts_with("while ")).take_while(|l| !l.starts_with("done")).map(str::trim).filter(|l| l.ends_with(')') && !l.contains("$(")).collect();
    assert_eq!(patterns, [
        "-p | --package | --exclude | --test | --bin | -F | --features | -P | --profile)",
        "--package=-* | --exclude=-* | --test=-* | --bin=-* | --features=-* | --profile=-*)",
        "--package=* | --exclude=* | --test=* | --bin=* | --features=* | --profile=*)",
        "--workspace | --lib | --bins | --tests | --all-targets | --all-features | --no-default-features | --locked | --offline | --frozen)",
        "*)",
    ]);
    // The one pattern on a line with its action: what an option names, refused when it begins with a dash.
    let inline: Vec<&str> = script.lines().map(str::trim).filter(|l| l.contains(") refuse ") && l.ends_with(";;")).collect();
    assert_eq!(inline, ["-*) refuse \"\\`$a\\` names nothing (\\`$v\\` begins with a dash)\" ;;"]);
    // And one loop over the arguments, one `case` on each, before the first step.
    assert_eq!((script.matches("case \"$a\" in").count(), script.matches("case ").count(), script.matches("while ").count()), (1, 2, 1));
    assert!(script.find("done\n").unwrap() < script.find("cargo nextest run").unwrap());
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

/// A selection with no grouped test never waits on the machine's lock: the release tool's gate
/// queued behind other members' runs to run no test (2026-12-09).
#[test]
fn a_selection_with_no_grouped_test_never_asks_for_the_lock() {
    for (i, quiet) in [0, 7, 100].into_iter().enumerate() {
        let run = gate_listing(&format!("none-{i}"), &["-p", "leis"], (0, quiet, 9), ("", 0));
        assert_eq!(run.code, quiet, "the unlocked pass ended {quiet}");
        assert_eq!(run.calls, green(&["-p", "leis"])[..3], "the build, the unlocked pass, the listing, and no more");
    }
    // A listing of nothing but line ends names no test.
    let run = gate_listing("none-lines", &["-p", "leis"], (0, 0, 9), ("\n\n", 0));
    assert_eq!((run.code, run.calls.len()), (0, 3));
}

/// Only a listing that succeeds and names nothing spares the lock: one that fails, whatever it
/// printed, and one that names anything keep the locked pass, whose code ends the run as before.
#[test]
fn a_listing_that_fails_or_names_anything_keeps_the_locked_pass() {
    for (i, listing) in [("", 1), ("", 101), ("leis::timed a_grouped_test\n", 1), ("leis::timed a_grouped_test\n", 0), (" \n", 0), ("warning: something\n", 0)].into_iter().enumerate() {
        let run = gate_listing(&format!("kept-{i}"), &["-p", "leis"], (0, 0, 5), listing);
        assert_eq!(run.code, 5, "{listing:?}");
        assert_eq!(run.calls, green(&["-p", "leis"]), "{listing:?}");
        let run = gate_listing(&format!("kept-quiet-{i}"), &["-p", "leis"], (0, 3, 5), listing);
        assert_eq!((run.code, run.calls.len()), (3, 5), "{listing:?}");
    }
}

/// What the runner's file must hold for the locked pass to hold every test that needs the machine
/// to itself: one finding a line, none for a file that does.
fn runner_file_faults(text: &str) -> Vec<String> {
    let file: toml::Table = toml::from_str(text).unwrap();
    let mut out = Vec::new();
    let no_groups = toml::Table::new();
    let groups = file.get("test-groups").and_then(toml::Value::as_table).unwrap_or(&no_groups);
    if groups.get("timed").and_then(|g| g.get("max-threads")).and_then(toml::Value::as_integer) != Some(1) {
        out.push("the group `timed` is not one test at a time".to_string());
    }
    let mut timed = 0;
    for (name, profile) in file["profile"].as_table().unwrap() {
        let mut other_group_seen: Option<String> = None;
        // A setting at a profile's own level places every test of its runs, grouped or not.
        for key in ["threads-required", "test-group"] {
            if profile.get(key).is_some() {
                out.push(format!("profile `{name}` sets `{key}` for every test"));
            }
        }
        // Overrides are read from the default profile alone: one in another profile would place a
        // test for that profile's runs only, and the gate runs under more than one.
        let overrides = profile.get("overrides").and_then(toml::Value::as_array).cloned().unwrap_or_default();
        if name != "default" && !overrides.is_empty() {
            out.push(format!("profile `{name}` has overrides of its own"));
        }
        // In the file's order, which is the order the runner reads them in: it places a test by the
        // first override that names a setting.
        for (at, o) in overrides.iter().enumerate() {
            let threads = o.get("threads-required").map(|t| t.as_str() == Some("num-cpus"));
            let group = o.get("test-group").map(|g| g.as_str().unwrap_or("").to_string());
            match (threads, group.as_deref()) {
                (Some(true), Some("timed")) => {
                    timed += 1;
                    if let Some(g) = &other_group_seen {
                        out.push(format!("override {at} of `{name}` is timed and stands after one of the group `{g}`"));
                    }
                }
                (None, None) => {}
                // The runner's own name for no group: an override naming it first keeps its tests
                // out of the timed group, whatever a later override says.
                (_, Some("@global")) => out.push(format!("override {at} of `{name}` names `@global`, which takes its tests out of every group")),
                (None, Some(g)) if g != "timed" => {
                    if !groups.contains_key(g) {
                        out.push(format!("override {at} of `{name}` names the group `{g}`, which the file does not define"));
                    }
                    other_group_seen = Some(g.to_string());
                }
                (threads, group) => out.push(format!("override {at} of `{name}` gives every thread without the group `timed`, or the group without every thread ({threads:?}, {group:?})")),
            }
        }
    }
    if timed == 0 {
        out.push("no override names the group `timed`".to_string());
    }
    out
}

#[test]
fn every_test_given_every_thread_of_its_run_is_in_the_timed_group_and_no_other_is() {
    let text = fs::read_to_string(repo().join(".config/nextest.toml")).unwrap();
    assert_eq!(runner_file_faults(&text), Vec::<String>::new());
}

#[test]
fn a_runner_s_file_that_would_let_a_timed_test_out_of_the_lock_is_named() {
    const GOOD: &str = "[profile.default]\n\
        [[profile.default.overrides]]\nfilter = 'test(a)'\nthreads-required = 'num-cpus'\ntest-group = 'timed'\n\
        [[profile.default.overrides]]\nfilter = 'test(b)'\nslow-timeout = '60s'\n\
        [[profile.default.overrides]]\nfilter = 'binary(w)'\ntest-group = 'window'\n\
        [test-groups]\ntimed = { max-threads = 1 }\nwindow = { max-threads = 2 }\n\
        [profile.other]\ndefault-filter = 'not binary(w)'\n";
    assert_eq!(runner_file_faults(GOOD), Vec::<String>::new());
    let faults = |from: &str, to: &str| {
        assert!(GOOD.contains(from), "{from}");
        runner_file_faults(&GOOD.replacen(from, to, 1))
    };
    assert_eq!(faults("timed = { max-threads = 1 }", "timed = { max-threads = 2 }"), ["the group `timed` is not one test at a time"]);
    assert_eq!(
        faults("timed = { max-threads = 1 }\n", ""),
        ["the group `timed` is not one test at a time"]
    );
    assert_eq!(faults("threads-required = 'num-cpus'\ntest-group = 'timed'\n", "threads-required = 'num-cpus'\n"), [
        "override 0 of `default` gives every thread without the group `timed`, or the group without every thread (Some(true), None)",
        "no override names the group `timed`",
    ]);
    assert_eq!(faults("threads-required = 'num-cpus'\ntest-group = 'timed'\n", "test-group = 'timed'\n"), [
        "override 0 of `default` gives every thread without the group `timed`, or the group without every thread (None, Some(\"timed\"))",
        "no override names the group `timed`",
    ]);
    assert_eq!(faults("threads-required = 'num-cpus'\ntest-group = 'timed'\n", "threads-required = 2\ntest-group = 'timed'\n"), [
        "override 0 of `default` gives every thread without the group `timed`, or the group without every thread (Some(false), Some(\"timed\"))",
        "no override names the group `timed`",
    ]);
    assert_eq!(faults("threads-required = 'num-cpus'\ntest-group = 'timed'\n", "threads-required = 'num-cpus'\ntest-group = 'window'\n"), [
        "override 0 of `default` gives every thread without the group `timed`, or the group without every thread (Some(true), Some(\"window\"))",
        "no override names the group `timed`",
    ]);
    assert_eq!(faults("test-group = 'window'\n", "test-group = 'windows'\n"), ["override 2 of `default` names the group `windows`, which the file does not define"]);
    // A test kept out of every group by an override before its timed one, which still gives it
    // every thread: it would run in the unlocked pass.
    assert_eq!(
        faults("[profile.default]\n", "[profile.default]\n[[profile.default.overrides]]\nfilter = 'test(a)'\ntest-group = '@global'\n"),
        ["override 0 of `default` names `@global`, which takes its tests out of every group"]
    );
    assert_eq!(faults("test-group = 'window'\n", "threads-required = 'num-cpus'\ntest-group = '@global'\n"), ["override 2 of `default` names `@global`, which takes its tests out of every group"]);
    // The timed override after another group's, its filter's text also standing earlier in the file.
    assert_eq!(
        faults("[test-groups]", "[[profile.default.overrides]]\nfilter = 'test(a)'\nthreads-required = 'num-cpus'\ntest-group = 'timed'\n[test-groups]"),
        ["override 3 of `default` is timed and stands after one of the group `window`"]
    );
    assert_eq!(faults("[profile.default]\n", "[profile.default]\nthreads-required = 'num-cpus'\n"), ["profile `default` sets `threads-required` for every test"]);
    assert_eq!(faults("default-filter = 'not binary(w)'\n", "default-filter = 'not binary(w)'\nthreads-required = 'num-cpus'\n"), ["profile `other` sets `threads-required` for every test"]);
    assert_eq!(faults("default-filter = 'not binary(w)'\n", "test-group = 'timed'\n"), ["profile `other` sets `test-group` for every test"]);
    assert_eq!(
        faults("default-filter = 'not binary(w)'\n", "[[profile.other.overrides]]\nfilter = 'test(c)'\nthreads-required = 'num-cpus'\ntest-group = 'timed'\n"),
        ["profile `other` has overrides of its own"]
    );
}

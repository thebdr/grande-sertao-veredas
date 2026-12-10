//! A run told to a program (contract: C-209): `run --json` and `replay --json` print the run's
//! events one JSON object a line, `veredas-run-events` version 1, a refusal with its kind, held to
//! `docs/comissionador-output.md`'s blocks.

use crate::common;

use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Output};

use common::*;
use serde_json::Value;

fn exe(dir: &Path, args: &[&str]) -> Output {
    exe_env(dir, args, &[])
}

/// The executable in `dir`, its home `dir`: the instances it finds or starts are that folder's.
fn exe_env(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_veredas-comissionador")).current_dir(dir).env("HOME", dir).envs(env.iter().copied()).args(args).output().unwrap()
}

/// The exit code, every line of standard output read as JSON, and standard error's lines.
fn events(o: &Output) -> (i32, Vec<Value>, Vec<String>) {
    let text = String::from_utf8_lossy(&o.stdout);
    let lines = text.lines().map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("not JSON ({e}): {l}"))).collect();
    (o.status.code().unwrap_or(-1), lines, String::from_utf8_lossy(&o.stderr).lines().map(str::to_string).collect())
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

/// The page's blocks of the run's events, by their `event`.
fn reference() -> BTreeMap<String, Value> {
    blocks("comissionador-output.md", "json")
        .iter()
        .map(|b| serde_json::from_str::<Value>(b).unwrap())
        .filter(|v| v.get("event").is_some())
        .map(|v| (v["event"].as_str().unwrap().to_string(), v))
        .collect()
}

/// Every line held to its event's block: the same keys, each the same kind of value (a value the
/// block shows as text may be `null` where the page says so: `outcome`, `decided_at`).
fn hold(lines: &[Value]) {
    let page = reference();
    for (i, l) in lines.iter().enumerate() {
        let name = l["event"].as_str().unwrap_or_else(|| panic!("line {i} names no event: {l}"));
        let block = page.get(name).unwrap_or_else(|| panic!("the page has no block for `{name}`"));
        let mut l = l.clone();
        for nullable in ["outcome", "decided_at"] {
            if l.get(nullable).is_some_and(Value::is_null) {
                l[nullable] = block[nullable].clone();
            }
        }
        // An empty list is a list of the block's kind (a criterion that read nothing, a switch held by
        // no member).
        let empty: Vec<String> = l.as_object().unwrap().iter().filter(|(_, v)| v.as_array().is_some_and(Vec::is_empty)).map(|(k, _)| k.clone()).collect();
        for k in empty {
            if let Some(b) = block.get(&k).filter(|b| b.is_array()) {
                l[&k] = b.clone();
            }
        }
        if name == "refused" {
            // Its writes, replies and fingerprint come with a confirmation alone.
            let mut b = block.clone();
            if l.get("fingerprint").is_none() {
                for k in ["writes", "replies", "fingerprint"] {
                    b.as_object_mut().unwrap().remove(k);
                }
            }
            assert_eq!(shape(&l), shape(&b), "{l}");
        } else {
            assert_eq!(shape(&l), shape(block), "{l}");
        }
    }
}

fn names(lines: &[Value]) -> Vec<String> {
    lines.iter().map(|l| l["event"].as_str().unwrap_or("").to_string()).collect()
}

/// The kinds a refused run's last line names.
fn kinds(lines: &[Value]) -> Vec<String> {
    let last = lines.last().unwrap();
    assert_eq!(last["event"], "refused", "{last}");
    last["reasons"].as_array().unwrap().iter().map(|r| r["kind"].as_str().unwrap().to_string()).collect()
}

#[test]
fn a_live_run_through_the_instance_is_told_event_by_event_as_the_person_s_lines() {
    let dir = tempfile::tempdir().unwrap();
    let bench = plant(dir.path());
    std::fs::write(dir.path().join("plant.log"), "").unwrap();
    std::fs::write(dir.path().join("project.toml"), project_text(&bench, false, 4)).unwrap();
    std::fs::write(dir.path().join("w.test"), test_of("  step w write plc_main.run := 1\n  step c check plc_main.level < 5\n  step r report plc_main.level\n")).unwrap();
    // Refused for its confirmation: the format first, then the refusal with the writes, the replies
    // and the fingerprint `writes` gives; nothing on standard error.
    let (code, lines, stderr) = events(&exe(dir.path(), &["run", "w.test", "--project", "project.toml", "--json"]));
    assert_eq!((code, stderr.len(), names(&lines)), (4, 0, vec!["run".to_string(), "refused".to_string()]), "{stderr:?}");
    assert_eq!(lines[0], serde_json::json!({ "format": "veredas-run-events", "version": 1, "event": "run", "file": "w.test", "project": "project.toml", "mode": "live" }));
    hold(&lines);
    assert_eq!(kinds(&lines), ["confirmation"]);
    let fp = lines[1]["fingerprint"].as_str().unwrap().to_string();
    let listed: Value = serde_json::from_slice(&exe(dir.path(), &["writes", "w.test", "--project", "project.toml", "--json"]).stdout).unwrap();
    assert_eq!((lines[1]["writes"].clone(), lines[1]["replies"].clone(), Value::String(fp.clone())), (listed["writes"].clone(), listed["replies"].clone(), listed["fingerprint"].clone()));
    assert!(!dir.path().join("runs").exists());
    // Confirmed: the instance it started, each step begun and ended, the write, the criterion, the
    // value reported, the verdict, the folder; each line the page's block.
    let (code, lines, stderr) = events(&exe(dir.path(), &["run", "w.test", "--project", "project.toml", "--arm", &fp, "--json"]));
    assert_eq!((code, stderr.len()), (0, 0), "{stderr:?}");
    hold(&lines);
    assert_eq!(
        names(&lines),
        ["run", "instance", "step_started", "write", "step_ended", "step_started", "criterion", "step_ended", "step_started", "reported", "step_ended", "ended", "kept"]
    );
    assert_eq!((lines[1]["started_here"].clone(), lines[1]["armed_by_project"].clone(), lines[1]["held_by"].clone()), (Value::Bool(true), Value::Bool(false), serde_json::json!([])));
    assert_eq!(lines[3], serde_json::json!({ "event": "write", "step": "w", "attempt": 1, "text": "plc_main.run := 1", "sent": true, "answer": "Good", "ok": true }));
    assert_eq!((lines[6]["text"].as_str(), lines[6]["measured"].clone(), lines[6]["result"].as_str()), (Some("plc_main.level < 5"), serde_json::json!(["plc_main.level = 0.9"]), Some("pass")));
    assert_eq!((lines[9]["text"].as_str(), lines[9]["note"].clone()), (Some("plc_main.level = 0.9"), Value::Bool(false)));
    assert_eq!((lines[11]["verdict"].as_str(), lines[11]["decided_at"].as_str()), (Some("passed"), Some("r")));
    assert_eq!(lines[12]["folder"].as_str(), Some(Path::new("runs/t/0001").display().to_string().as_str()));
    // A person's run of the same test: its lines are the events' (the steps' details, the verdict,
    // the folder) in the person's words.
    let o = exe(dir.path(), &["run", "w.test", "--project", "project.toml", "--arm", &fp]);
    let person: Vec<String> = String::from_utf8_lossy(&o.stdout).lines().map(str::to_string).collect();
    let told: Vec<String> = lines
        .iter()
        .filter(|l| l["event"] == "step_ended")
        .map(|l| format!("{} #{} {}: {}", l["step"].as_str().unwrap(), l["attempt"], l["outcome"].as_str().unwrap(), l["detail"].as_str().unwrap()))
        .collect();
    let steps: Vec<String> = person.iter().filter(|l| l.contains(" #1 ")).cloned().collect();
    assert_eq!(steps, told, "{person:?}");
}

#[test]
fn a_replay_is_told_with_no_instance_and_each_refusal_by_its_kind() {
    let dir = tempfile::tempdir().unwrap();
    let t = veredas_portal::serve::store_now_ms() - 60_000;
    let stamp = |at: i64, temp: &str| format!("{} temp={temp}\n", chrono::DateTime::from_timestamp_millis(at).unwrap().naive_utc().format("%Y-%m-%d %H:%M:%S%.3f"));
    std::fs::write(dir.path().join("plant.log"), format!("{}{}", stamp(t, "20.0"), stamp(t + 1_000, "30.0"))).unwrap();
    let project = "format = \"veredas-project\"\nversion = 1\nname = \"the log\"\n\n[session]\nstart = { last_hours = 2 }\n\n[[log]]\nid = \"plant\"\nfile = \"plant.log\"\ntimestamp = { pattern = \"^(?P<ts>\\\\S+ \\\\S+)\", formats = [\"%Y-%m-%d %H:%M:%S%.3f\"] }\n\n[[rule]]\nname = \"readings\"\npattern = \"temp=(?P<temp>[0-9.]+)\"\nscope = \"plant\"\ntypes = { temp = \"float\" }\n";
    std::fs::write(dir.path().join("project.toml"), project).unwrap();
    std::fs::write(dir.path().join("t.test"), test_of("  step r report readings.temp\n")).unwrap();
    let (from, to) = (veredas_comissionador::eval::time_text(t + 500), veredas_comissionador::eval::time_text(t + 2_000));
    let replay = |test: &str, project: &str, from: &str, to: &str, more: &[&str]| {
        let mut args = vec!["replay", test, "--project", project, "--from", from, "--to", to, "--json"];
        args.extend_from_slice(more);
        events(&exe(dir.path(), &args))
    };
    // A replay: its own session, no instance; the value read, the verdict, the folder.
    let (code, lines, stderr) = replay("t.test", "project.toml", &from, &to, &[]);
    assert_eq!((code, stderr.len()), (0, 0), "{stderr:?}");
    hold(&lines);
    assert_eq!(names(&lines), ["run", "step_started", "reported", "step_ended", "ended", "kept"]);
    assert_eq!((lines[0]["mode"].as_str(), lines[2]["text"].as_str()), (Some("replay"), Some("readings.temp = 20")));
    // Each refusal by its kind, nothing on standard error, exit 4.
    std::fs::write(dir.path().join("other.test"), test_of("  portal another hall\n  step s stop pass\n")).unwrap();
    std::fs::write(dir.path().join("live.test"), test_of("  modes live\n  step s stop pass\n")).unwrap();
    std::fs::write(dir.path().join("gone.test"), test_of("  step r report nothere.temp\n")).unwrap();
    std::fs::write(dir.path().join("const.test"), test_of("  let x = 1 + \"a\"\n  step r report x\n")).unwrap();
    std::fs::write(dir.path().join("broken.toml"), "format = \"veredas-project\"\nversion = 9\nname = \"x\"\n").unwrap();
    std::fs::write(dir.path().join("window.toml"), project.replacen("start = { last_hours = 2 }\n", "start = { last_hours = 2 }\nstore = { window_s = 2 }\n", 1)).unwrap();
    std::fs::write(dir.path().join("afile"), "").unwrap();
    for (test, project, window, more, kind) in [
        ("t.test", "broken.toml", (from.as_str(), to.as_str()), vec![], "project"),
        ("t.test", "window.toml", (from.as_str(), to.as_str()), vec![], "project"),
        ("other.test", "project.toml", (from.as_str(), to.as_str()), vec![], "session_name"),
        ("live.test", "project.toml", (from.as_str(), to.as_str()), vec![], "mode"),
        ("t.test", "project.toml", (to.as_str(), from.as_str()), vec![], "window"),
        ("gone.test", "project.toml", (from.as_str(), to.as_str()), vec![], "binding"),
        ("const.test", "project.toml", (from.as_str(), to.as_str()), vec![], "constant"),
        ("t.test", "project.toml", (from.as_str(), to.as_str()), vec!["--runs", "afile"], "record"),
    ] {
        let (code, lines, stderr) = replay(test, project, window.0, window.1, &more);
        assert_eq!((code, stderr.len()), (4, 0), "{kind}: {stderr:?}");
        hold(&lines);
        assert_eq!(kinds(&lines), [kind], "{lines:?}");
    }
    // Its history not in the store at the bound: a log of 200 000 lines, no wait given.
    let big = dir.path().join("big");
    std::fs::create_dir(&big).unwrap();
    let mut text = String::with_capacity(200_000 * 36);
    for k in 0..200_000 {
        text.push_str(&stamp(t - 3_600_000 + k * 10, "10.0"));
    }
    std::fs::write(big.join("plant.log"), text).unwrap();
    std::fs::write(big.join("project.toml"), project).unwrap();
    std::fs::write(big.join("t.test"), test_of("  step r report readings.temp\n")).unwrap();
    let o = exe_env(&big, &["replay", "t.test", "--project", "project.toml", "--from", &from, "--to", &to, "--json"], &[("VEREDAS_COMISSIONADOR_READ_IN", "0")]);
    let (code, lines, stderr) = events(&o);
    assert_eq!((code, stderr.len()), (4, 0), "{stderr:?}");
    hold(&lines);
    assert_eq!(kinds(&lines), ["history"]);
    // A store the project names outright that a session already made: the session does not start.
    std::fs::write(dir.path().join("disk.toml"), project.replacen("[session]\n", "[session]\nstore = { disk = \"one.duckdb\" }\n", 1)).unwrap();
    let (code, ..) = replay("t.test", "disk.toml", &from, &to, &[]);
    assert_eq!(code, 0);
    let (code, lines, stderr) = replay("t.test", "disk.toml", &from, &to, &[]);
    assert_eq!((code, kinds(&lines), stderr.len()), (4, vec!["session".to_string()], 0));
    // Round 1: a replay over a project arming its own switch (`project`); two reasons at once, each
    // with its kind, in the order a person reads them.
    std::fs::write(dir.path().join("armed.toml"), project.replacen("[session]\n", "[session]\nwrites_armed = true\n", 1)).unwrap();
    let (code, lines, stderr) = replay("t.test", "armed.toml", &from, &to, &[]);
    assert_eq!((code, kinds(&lines), stderr.len()), (4, vec!["project".to_string()], 0));
    std::fs::write(dir.path().join("two.test"), test_of("  portal another hall\n  modes live\n  step s stop pass\n")).unwrap();
    let (code, lines, stderr) = replay("two.test", "project.toml", &from, &to, &[]);
    assert_eq!((code, kinds(&lines), stderr.len()), (4, vec!["session_name".to_string(), "mode".to_string()], 0));
    let person = String::from_utf8_lossy(&exe(dir.path(), &["replay", "two.test", "--project", "project.toml", "--from", &from, "--to", &to]).stderr).to_string();
    let texts: Vec<&str> = lines.last().unwrap()["reasons"].as_array().unwrap().iter().map(|r| r["text"].as_str().unwrap()).collect();
    assert_eq!(person.trim_end(), format!("the run is refused: {}", texts.join("; ")));
    // Round 2: an arm a branch took as the criterion's result; a report of a value, one that could not
    // be evaluated (`name: why`) and a note; a step ending in `error` and one in `timeout`.
    std::fs::write(
        dir.path().join("several.test"),
        test_of("  let k = 3\n  step b branch readings.temp {\n    >= 25 -> h\n    else -> c\n  }\n  step h script {\n    x = 1\n  }\n  step c report k, readings.temp, x, \"plain\"\n  step t wait readings.temp > 99 timeout 300ms\n    on timeout -> e\n  step e check 1 / 0 > 0\n"),
    )
    .unwrap();
    let (code, lines, stderr) = replay("several.test", "project.toml", &from, &to, &[]);
    assert_eq!(stderr.len(), 0, "{stderr:?}");
    hold(&lines);
    let arm = lines.iter().find(|l| l["event"] == "criterion").unwrap();
    assert_eq!(arm["result"].as_str(), Some("else -> c"), "{arm}");
    let reports: Vec<(String, bool)> = lines.iter().filter(|l| l["event"] == "reported").map(|l| (l["text"].as_str().unwrap().to_string(), l["note"].as_bool().unwrap())).collect();
    assert_eq!(reports[0], ("k = 3".to_string(), false));
    assert_eq!(reports[1], ("readings.temp = 20".to_string(), false));
    assert!(reports[2].0.starts_with("x: ") && !reports[2].1, "{reports:?}");
    assert_eq!(reports[3], ("plain".to_string(), true));
    let outcomes: Vec<&str> = lines.iter().filter(|l| l["event"] == "step_ended").filter_map(|l| l["outcome"].as_str()).collect();
    assert!(outcomes.contains(&"timeout") && outcomes.contains(&"error"), "{outcomes:?}");
    assert_eq!(code, 3, "aborted at its error: {lines:?}");
    // Round 1: a failed run, an aborted one with a step cut short (`null`), a criterion in `error`
    // and a branch with `no arm`, a run of no step decided by none; each the page's shapes.
    let early = veredas_comissionador::eval::time_text(t - 30_000);
    for (name, body, window, code_wanted, last) in [
        ("fail.test", "  step c check readings.temp > 25\n", (from.as_str(), to.as_str()), 1, "failed"),
        ("abort.test", "  step w wait readings.temp > 100\n", (from.as_str(), to.as_str()), 3, "aborted"),
        ("error.test", "  step c check readings.temp > 1\n", (early.as_str(), to.as_str()), 3, "aborted"),
        ("noarm.test", "  step b branch readings.temp {\n    >= 25 -> h\n  }\n  step h stop pass\n", (from.as_str(), to.as_str()), 1, "failed"),
        ("none.test", "", (from.as_str(), to.as_str()), 0, "passed"),
    ] {
        std::fs::write(dir.path().join(name), test_of(body)).unwrap();
        let (code, lines, stderr) = replay(name, "project.toml", window.0, window.1, &[]);
        assert_eq!((code, stderr.len()), (code_wanted, 0), "{name}: {lines:?} {stderr:?}");
        hold(&lines);
        let ended = lines.iter().find(|l| l["event"] == "ended").unwrap();
        assert_eq!(ended["verdict"].as_str(), Some(last), "{name}: {lines:?}");
        match name {
            "abort.test" => assert!(lines.iter().any(|l| l["event"] == "step_ended" && l["outcome"].is_null()), "{lines:?}"),
            "error.test" => {
                let c = lines.iter().find(|l| l["event"] == "criterion").unwrap();
                assert_eq!(c["result"].as_str(), Some("error"), "{c}");
                assert!(c["measured"][0].as_str().unwrap().starts_with("readings.temp: "), "{c}");
            }
            "noarm.test" => assert_eq!(lines.iter().find(|l| l["event"] == "criterion").unwrap()["result"].as_str(), Some("no arm")),
            "fail.test" => assert_eq!(lines.iter().find(|l| l["event"] == "criterion").unwrap()["result"].as_str(), Some("fail")),
            "none.test" => assert!(ended["decided_at"].is_null(), "{ended}"),
            _ => {}
        }
    }
    // A test with problems: the format first, then its problems, exit 1.
    std::fs::write(dir.path().join("bad.test"), test_of("  step a stop maybe\n")).unwrap();
    let (code, lines, stderr) = replay("bad.test", "project.toml", &from, &to, &[]);
    assert_eq!((code, stderr.len(), names(&lines)), (1, 0, vec!["run".to_string(), "problems".to_string()]));
    hold(&lines);
    // A run that ran but was not kept: its events, then `not_kept`, exit 5.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let shut = dir.path().join("shut");
        std::fs::create_dir_all(shut.join("t")).unwrap();
        std::fs::set_permissions(shut.join("t"), std::fs::Permissions::from_mode(0o555)).unwrap();
        let (code, lines, stderr) = replay("t.test", "project.toml", &from, &to, &["--runs", "shut"]);
        std::fs::set_permissions(shut.join("t"), std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!((code, stderr.len()), (5, 0), "{stderr:?}");
        hold(&lines);
        assert_eq!(names(&lines).last().map(String::as_str), Some("not_kept"));
    }
    // `--json` given twice: a wrong command line, nothing on standard output.
    let (code, lines, _) = replay("t.test", "project.toml", &from, &to, &["--json"]);
    assert_eq!((code, lines.len()), (2, 0));
}

#[test]
#[cfg(target_os = "linux")]
fn the_instance_s_refusals_by_their_kind() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("plant.log"), "").unwrap();
    let project = "format = \"veredas-project\"\nversion = 1\nname = \"the log\"\n\n[session]\n\n[[log]]\nid = \"plant\"\nfile = \"plant.log\"\n";
    std::fs::write(dir.path().join("project.toml"), project).unwrap();
    std::fs::write(dir.path().join("t.test"), test_of("  step s stop pass\n")).unwrap();
    // Portal's executable not beside this one (the executable alone in a folder, a hard link).
    let bin = tempfile::Builder::new().prefix("alone").tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let alone = bin.path().join("veredas-comissionador");
    std::fs::hard_link(env!("CARGO_BIN_EXE_veredas-comissionador"), &alone).unwrap();
    let o = Command::new(&alone).current_dir(dir.path()).env("HOME", dir.path()).args(["run", "t.test", "--project", "project.toml", "--json"]).output().unwrap();
    let (code, lines, stderr) = events(&o);
    assert_eq!((code, stderr.len()), (4, 0), "{stderr:?}");
    hold(&lines);
    assert_eq!(kinds(&lines), ["instance"]);
    // An instance running the project as it was before an edit: `edited`, so a screen can offer
    // `--join-edited`.
    let portal = Path::new(env!("CARGO_BIN_EXE_veredas-comissionador")).with_file_name("veredas-portal");
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
    let mut opts = veredas_portal::shared::OpenOptions::new("oficina");
    opts.dir = Some(dir.path().join(".local/state/veredas/portal"));
    let member = runtime.block_on(veredas_portal::shared::open(&dir.path().join("project.toml"), &portal, &opts)).unwrap();
    std::fs::write(dir.path().join("project.toml"), format!("{project}# edited\n")).unwrap();
    let (code, lines, stderr) = events(&exe(dir.path(), &["run", "t.test", "--project", "project.toml", "--json"]));
    assert_eq!((code, stderr.len()), (4, 0), "{stderr:?}");
    hold(&lines);
    assert_eq!(kinds(&lines), ["edited"]);
    // A confirmed run of a test that writes would hold the switch over the replies the instance
    // runs: the project file leaving the switch off, the hold is known before joining, so it is
    // `edited_hold` with `--join-edited` or without, and a screen offers the restart instead.
    std::fs::write(dir.path().join("w.test"), test_of("  step w write plc_main.run := 1\n")).unwrap();
    let o = exe(dir.path(), &["writes", "w.test", "--project", "project.toml", "--json"]);
    let fp = serde_json::from_slice::<Value>(&o.stdout).unwrap()["fingerprint"].as_str().unwrap().to_string();
    for flag in [&["--join-edited"][..], &[]] {
        let mut args = vec!["run", "w.test", "--project", "project.toml", "--arm", &fp, "--json"];
        args.extend(flag);
        let (code, lines, stderr) = events(&exe(dir.path(), &args));
        assert_eq!((code, stderr.len(), lines.len()), (4, 0, 2), "{flag:?} {lines:?} {stderr:?}");
        hold(&lines);
        assert_eq!(kinds(&lines), ["edited_hold"], "{flag:?}");
    }
    // C-207's round 5: the file arming the switch, the instance's project not: the hold shows only
    // once joined, so without the flag portal's `edited` comes first, and with it `edited_hold`.
    std::fs::write(dir.path().join("project.toml"), project.replacen("[session]\n", "[session]\nwrites_armed = true\n", 1)).unwrap();
    for (flag, kind) in [(&[][..], "edited"), (&["--join-edited"][..], "edited_hold")] {
        let mut args = vec!["run", "w.test", "--project", "project.toml", "--arm", &fp, "--json"];
        args.extend(flag);
        let (code, lines, stderr) = events(&exe(dir.path(), &args));
        assert_eq!((code, stderr.len(), lines.len()), (4, 0, 2), "{flag:?} {lines:?} {stderr:?}");
        hold(&lines);
        assert_eq!(kinds(&lines), [kind], "{flag:?}");
    }
    std::fs::write(dir.path().join("project.toml"), format!("{project}# edited\n")).unwrap();
    // Joined by choice: the instance line says so.
    let (code, lines, stderr) = events(&exe(dir.path(), &["run", "t.test", "--project", "project.toml", "--join-edited", "--json"]));
    assert_eq!((code, lines[1]["event"].as_str(), lines[1]["edited"].clone(), lines[1]["started_here"].clone(), stderr.len()), (0, Some("instance"), Value::Bool(true), Value::Bool(false), 0));
    hold(&lines);
    drop(member);
}

#[test]
#[cfg(unix)]
fn a_kept_run_says_where_before_its_session_ends() {
    // Round 3: an ended replay over a log that is a pipe kept its run but never printed `kept`: the
    // folder was told after the session's end, which waits on portal's worker blocked opening the
    // pipe. Where the run is kept now comes first; the process may still not end (portal's, stated
    // among the limits), so the test reads the lines as they come and stops it.
    use std::io::BufRead;
    let dir = tempfile::tempdir().unwrap();
    let t = veredas_portal::serve::store_now_ms() - 60_000;
    let at = chrono::DateTime::from_timestamp_millis(t).unwrap().naive_utc().format("%Y-%m-%d %H:%M:%S%.3f");
    std::fs::write(dir.path().join("plant.log"), format!("{at} temp=20.0\n")).unwrap();
    assert!(Command::new("mkfifo").arg(dir.path().join("raw.fifo")).status().unwrap().success());
    std::fs::write(
        dir.path().join("project.toml"),
        "format = \"veredas-project\"\nversion = 1\nname = \"the log\"\n\n[session]\nstart = { last_hours = 2 }\n\n[[log]]\nid = \"plant\"\nfile = \"plant.log\"\ntimestamp = { pattern = \"^(?P<ts>\\\\S+ \\\\S+)\", formats = [\"%Y-%m-%d %H:%M:%S%.3f\"] }\n\n[[log]]\nid = \"raw\"\nfile = \"raw.fifo\"\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("t.test"), test_of("  step s stop pass\n")).unwrap();
    let (from, to) = (veredas_comissionador::eval::time_text(t + 500), veredas_comissionador::eval::time_text(t + 2_000));
    let mut child = Command::new(env!("CARGO_BIN_EXE_veredas-comissionador"))
        .current_dir(dir.path())
        .env("HOME", dir.path())
        .args(["replay", "t.test", "--project", "project.toml", "--from", &from, "--to", &to, "--json"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::fs::File::create(dir.path().join("stderr.txt")).unwrap())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let mut lines = Vec::new();
    let kept = loop {
        let left = until.saturating_duration_since(std::time::Instant::now());
        match rx.recv_timeout(left) {
            Ok(l) => {
                let v: Value = serde_json::from_str(&l).unwrap();
                lines.push(v.clone());
                if v["event"] == "kept" {
                    break Some(v);
                }
            }
            Err(_) => break None,
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    let kept = kept.unwrap_or_else(|| panic!("no `kept` line within 60 s: {lines:?}"));
    assert_eq!(kept["folder"].as_str(), Some(Path::new("runs/t/0001").display().to_string().as_str()));
    assert!(dir.path().join("runs/t/0001/report.toml").exists());
    assert_eq!(std::fs::read_to_string(dir.path().join("stderr.txt")).unwrap(), "", "nothing on standard error");
    hold(&lines);
}

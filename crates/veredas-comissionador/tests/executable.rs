//! The executable (contract: C-205): `veredas-comissionador check | run | replay` from the command
//! line, against the bench through the project's shared portal instance (a live run, C-207) or a
//! portal session the executable starts from a project file (a replay), the verdict in the exit
//! code, every run kept. Each run's home is its test's folder, so the instances it finds or starts
//! are that folder's, never the user's.

use crate::common;

use std::path::Path;
use std::process::{Command, Output};

use common::*;
use veredas_comissionador::record;

/// The executable in `dir`, its home `dir` too.
fn command(dir: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_veredas-comissionador"));
    c.current_dir(dir).env("HOME", dir);
    c
}

fn exe(dir: &Path, args: &[&str]) -> Output {
    command(dir).args(args).output().unwrap()
}

fn exe_env(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    command(dir).args(args).envs(env.iter().copied()).output().unwrap()
}

/// No instance of `dir`'s home runs any longer (its rendezvous gone): the next project's session
/// is then the only one at the bench.
fn settled(dir: &Path) {
    let folder = dir.join(".local/state/veredas/portal");
    let none = || std::fs::read_dir(&folder).map(|d| d.filter_map(Result::ok).all(|e| e.path().extension().is_none_or(|x| x != "toml"))).unwrap_or(true);
    assert!(wait(std::time::Duration::from_secs(15), none), "an instance of {} still runs", dir.display());
}

/// A project of one log, `plant`, located by `at` (`file = ...`, or a family's `dir` and
/// `pattern`), its `temp=` read into `readings`, its start two hours back.
fn log_project(at: &str) -> String {
    format!(
        "format = \"veredas-project\"\nversion = 1\nname = \"the log\"\n\n[session]\nstart = {{ last_hours = 2 }}\n\n[[log]]\nid = \"plant\"\n{at}\ntimestamp = {{ pattern = \"^(?P<ts>\\\\S+ \\\\S+)\", formats = [\"%Y-%m-%d %H:%M:%S%.3f\"] }}\n\n[[rule]]\nname = \"readings\"\npattern = \"temp=(?P<temp>[0-9.]+)\"\nscope = \"plant\"\ntypes = {{ temp = \"float\" }}\n"
    )
}

/// A log line stamped `at_ms` on the store's axis, carrying `temp`.
fn stamped(at_ms: i64, temp: &str) -> String {
    format!("{} temp={temp}\n", chrono::DateTime::from_timestamp_millis(at_ms).unwrap().naive_utc().format("%Y-%m-%d %H:%M:%S%.3f"))
}

/// The exit code, the run's lines on stdout (the lines a live run prints of the instance it joined
/// first, C-207's to hold, left out) and stderr's.
fn out(o: &Output) -> (i32, Vec<String>, Vec<String>) {
    let lines = |b: &[u8]| String::from_utf8_lossy(b).lines().map(str::to_string).collect::<Vec<_>>();
    let mut stdout = lines(&o.stdout);
    let instance = stdout.iter().take_while(|l| l.starts_with("portal instance ") || l.starts_with("portal's write switch is armed (")).count();
    stdout.drain(..instance);
    (o.status.code().unwrap_or(-1), stdout, lines(&o.stderr))
}

/// The worked example and its function file written into `dir`.
fn example(dir: &Path) {
    std::fs::create_dir_all(dir.join("functions")).unwrap();
    std::fs::write(dir.join("chk-012.test"), blocks("test-schema.md", "test").remove(0)).unwrap();
    std::fs::write(dir.join("functions/routing.fn"), blocks("test-schema.md", "function").remove(0)).unwrap();
}

#[test]
fn check_reads_a_file_and_names_its_problems() {
    let dir = tempfile::tempdir().unwrap();
    example(dir.path());
    let (code, stdout, _) = out(&exe(dir.path(), &["check", "chk-012.test"]));
    assert_eq!((code, stdout), (0, vec!["chk-012.test: 8 steps · 1 branch · 1 function · 3 gated writes".to_string()]));
    let (code, stdout, _) = out(&exe(dir.path(), &["check", "functions/routing.fn"]));
    assert_eq!((code, stdout), (0, vec!["functions/routing.fn: 1 function: ItemRoute(dest: int, items: int) -> (delivered: int, rerouted: int)".to_string()]));
    std::fs::write(dir.path().join("bad.test"), test_of("  step a check ghost == 1\n  step a stop pass\n")).unwrap();
    let (code, _, stderr) = out(&exe(dir.path(), &["check", "bad.test"]));
    // Every problem, in the order the check names them (C-201).
    assert_eq!((code, stderr), (1, vec!["bad.test:7:8: step `a` is defined twice".to_string(), "bad.test:6:16: `ghost` is read but nothing assigns it".to_string()]));
    let (code, _, stderr) = out(&exe(dir.path(), &["check", "none.test"]));
    assert_eq!(code, 1);
    assert!(stderr[0].starts_with("none.test:1:1: cannot be read: "), "{stderr:?}");
    // A command line that is wrong: no command, an unknown one, a missing file or option, an option
    // without its value (the next word another option) or with an empty one, an option given
    // twice, a replay's option to a run.
    let wrong: [&[&str]; 14] = [
        &[],
        &["check"],
        &["check", "a", "b"],
        &["verify", "a"],
        &["run", "chk-012.test"],
        &["replay", "chk-012.test", "--project", "p.toml"],
        &["run", "--project", "p.toml"],
        &["run", "chk-012.test", "--project", "--runs"],
        &["run", "chk-012.test", "--runs", "--from", "--project", "p.toml"],
        &["run", "chk-012.test", "--project", "p.toml", "--project", "p.toml"],
        &["replay", "chk-012.test", "--project", "p.toml", "--from", "2026-11-23 10:00", "--from", "2026-11-23 10:01", "--to", "2026-11-23 10:02"],
        &["run", "chk-012.test", "--project", "p.toml", "--from", "2026-11-23 10:00"],
        &["run", "chk-012.test", "--project", ""],
        &["replay", "chk-012.test", "--project", "p.toml", "--from", "2026-11-23 10:00", "--to", "2026-11-23 10:01", "--runs", ""],
    ];
    for args in wrong {
        let (code, _, stderr) = out(&exe(dir.path(), args));
        assert_eq!(code, 2, "{args:?}");
        assert!(stderr[0].starts_with("usage: veredas-comissionador check"), "{args:?}: {stderr:?}");
    }
}

#[test]
fn run_starts_the_session_runs_live_keeps_the_run_and_answers_by_its_verdict() {
    let dir = tempfile::tempdir().unwrap();
    let bench = plant(dir.path());
    example(dir.path());
    std::fs::write(dir.path().join("plant.log"), "").unwrap();
    // Both projects written while the bench's machine still says where it listens.
    std::fs::write(dir.path().join("project.toml"), project_text(&bench, true, 4)).unwrap();
    std::fs::write(dir.path().join("off.toml"), project_text(&bench, false, 4)).unwrap();
    std::fs::write(dir.path().join("off5.toml"), project_text(&bench, false, 4).replacen("value = 4 }", "value = 5 }", 1)).unwrap();
    // Reply rules that send differently and once listed alike (refute round 5): a field copied
    // against a value naming it, and a value holding the listing's separator.
    let off = project_text(&bench, false, 4);
    let alike = [
        ("from.toml", off.clone()),
        ("text.toml", off.replacen("{ name = \"item\", from = \"item\" }", "{ name = \"item\", value = \"from item\" }", 1)),
        ("comma1.toml", off.replacen("{ name = \"dest\", value = 4 }, { name = \"flag\", value = 1 }", "{ name = \"dest\", value = \"4, flag: 1\" }, { name = \"flag\", value = \"2\" }", 1)),
        ("comma2.toml", off.replacen("{ name = \"dest\", value = 4 }, { name = \"flag\", value = 1 }", "{ name = \"dest\", value = \"4\" }, { name = \"flag\", value = \"1, flag: 2\" }", 1)),
    ];
    for (name, text) in &alike {
        assert!(*name == "from.toml" || *text != off, "{name} is a rule of its own");
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    let (code, stdout, stderr) = out(&exe(dir.path(), &["run", "chk-012.test", "--project", "project.toml"]));
    assert_eq!(code, 0, "{stdout:?} {stderr:?}");
    assert_eq!(stdout[0], "start #1 pass: sorter.command(code: 1): sent");
    assert_eq!(stdout[2], "route #1 pass: delivered 0 · rerouted 20");
    assert_eq!(stdout[7], "passed at summary: `summary` passed the run");
    let folder = dir.path().join("runs/chk-012/0001");
    assert_eq!(stdout[8], format!("kept: {}", Path::new("runs/chk-012/0001").display()));
    assert_eq!(stdout.len(), 9);
    let r = record::read(&folder).unwrap();
    assert_eq!((r.run.mode.as_str(), r.run.verdict.as_str(), r.run.session.as_str()), ("live", "passed", "the press hall"));
    // Elsewhere, under `--runs`.
    let (code, stdout, _) = out(&exe(dir.path(), &["run", "chk-012.test", "--project", "project.toml", "--runs", "kept"]));
    assert_eq!((code, stdout.last().cloned()), (0, Some(format!("kept: {}", Path::new("kept/chk-012/0001").display()))));
    // A failed run, an aborted one, a refused one: each its code, the first two kept.
    std::fs::write(dir.path().join("fail.test"), test_of("  step a check plc_main.level > 5\n")).unwrap();
    let (code, stdout, _) = out(&exe(dir.path(), &["run", "fail.test", "--project", "project.toml"]));
    assert_eq!((code, stdout[1].as_str()), (1, "failed at a: `a` failed: plc_main.level > 5: fail (plc_main.level = 0.9)"));
    std::fs::write(dir.path().join("abort.test"), test_of("  step a wait plc_main.speed >= 9 timeout 300ms\n")).unwrap();
    let (code, stdout, _) = out(&exe(dir.path(), &["run", "abort.test", "--project", "project.toml"]));
    assert_eq!((code, stdout[1].as_str()), (3, "aborted at a: `a` timed out: plc_main.speed >= 9 did not hold within 300ms"));
    assert!(dir.path().join("runs/t/0002/report.toml").exists(), "both runs of `T` kept");
    // With the switch off: refused, the gated writes listed with their fingerprint; confirmed by
    // it, the run arms the switch for itself, passes, and leaves it off (Q314 (b)).
    // The project's own reply goes through the switch as well: listed under the writes and
    // confirmed with them (Q321).
    let c = veredas_comissionador::load_test(&dir.path().join("chk-012.test")).unwrap();
    let writes = veredas_comissionador::run::gated_writes(&c);
    let (code, stdout, stderr) = out(&exe(dir.path(), &["run", "chk-012.test", "--project", "off.toml"]));
    assert_eq!((code, stdout.len()), (4, 0));
    let fp = stderr[0].split('`').nth(1).unwrap().to_string();
    let mut want = vec![format!("the run is refused: the test writes, and portal's write switch is off: its 3 gated writes and the session's 1 reply, confirmed as `{fp}`, arm it for the run")];
    want.extend(writes.iter().map(|w| format!("  {w}")));
    want.push("  sorter: on announce reply answer(item: from item, dest: \"4\", flag: \"1\")".to_string());
    assert_eq!(stderr, want);
    assert_ne!(fp, veredas_comissionador::run::writes_fingerprint(&c, &[]), "the reply counted in the fingerprint");
    // A reply edited in the project asks again.
    let (code, _, stderr) = out(&exe(dir.path(), &["run", "chk-012.test", "--project", "off5.toml", "--arm", &fp]));
    assert_eq!((code, stderr[0].contains("confirms no list of this test's")), (4, true), "{stderr:?}");
    assert_eq!(writes, ["send sorter.command(code: 1)", "send sorter.command(code: 0)", "send sorter.command(code: 0)"]);
    // Two rules that send differently are listed apart and fingerprinted apart: the one's
    // confirmation asks again for the other.
    let refusal = |project: &str, arm: &[&str]| {
        let mut args = vec!["run", "chk-012.test", "--project", project];
        args.extend_from_slice(arm);
        let (code, stdout, stderr) = out(&exe(dir.path(), &args));
        assert_eq!((code, stdout.len()), (4, 0), "{project}: {stderr:?}");
        stderr
    };
    for (a, b, la, lb) in [
        ("from.toml", "text.toml", "(item: from item, dest: \"4\", flag: \"1\")", "(item: \"from item\", dest: \"4\", flag: \"1\")"),
        ("comma1.toml", "comma2.toml", "(item: from item, dest: \"4, flag: 1\", flag: \"2\")", "(item: from item, dest: \"4\", flag: \"1, flag: 2\")"),
    ] {
        let (ea, eb) = (refusal(a, &[]), refusal(b, &[]));
        assert_eq!((ea[4].as_str(), eb[4].as_str()), (format!("  sorter: on announce reply answer{la}").as_str(), format!("  sorter: on announce reply answer{lb}").as_str()));
        let (fa, fb) = (ea[0].split('`').nth(1).unwrap().to_string(), eb[0].split('`').nth(1).unwrap().to_string());
        assert_ne!(fa, fb, "{a} and {b}");
        assert!(refusal(b, &["--arm", &fa])[0].contains(&format!("`{fa}` confirms no list of this test's")), "{b} armed by {a}'s confirmation");
    }
    assert!(!dir.path().join("runs/chk-012/0002").exists(), "a refused run is no run");
    let (code, _, stderr) = out(&exe(dir.path(), &["run", "chk-012.test", "--project", "off.toml", "--arm", "0123456789abcdef"]));
    assert_eq!((code, stderr[0].starts_with("the run is refused: the test writes, and portal's write switch is off: `0123456789abcdef` confirms no list of this test's")), (4, true), "{stderr:?}");
    // One project's instance at the bench's machine at a time.
    settled(dir.path());
    let (code, stdout, stderr) = out(&exe(dir.path(), &["run", "chk-012.test", "--project", "off.toml", "--arm", &fp]));
    assert_eq!((code, stdout[7].as_str()), (0, "passed at summary: `summary` passed the run"), "{stdout:?} {stderr:?}");
    assert_eq!(stdout[8], format!("kept: {}", Path::new("runs/chk-012/0002").display()));
    // `--arm` is a live run's: a replay given it is a wrong command line.
    let (code, ..) = out(&exe(dir.path(), &["replay", "chk-012.test", "--project", "off.toml", "--from", "2026-11-23 10:00", "--to", "2026-11-23 10:01", "--arm", &fp]));
    assert_eq!(code, 2);
    // The folders made for a refused run are removed, those that were there kept.
    let (code, ..) = out(&exe(dir.path(), &["run", "chk-012.test", "--project", "off.toml", "--runs", "fresh/deep"]));
    assert_eq!((code, dir.path().join("fresh").exists()), (4, false));
    assert!(dir.path().join("runs/chk-012/0001").exists());
    // A project that does not load: refused, with the project's own words.
    std::fs::write(dir.path().join("broken.toml"), "format = \"veredas-project\"\nversion = 9\nname = \"x\"\n").unwrap();
    let (code, _, stderr) = out(&exe(dir.path(), &["run", "chk-012.test", "--project", "broken.toml", "--runs", "broke"]));
    assert_eq!((code, dir.path().join("broke").exists()), (4, false));
    assert!(stderr[0].starts_with("broken.toml: "), "{stderr:?}");
}

#[test]
fn replay_reads_the_window_the_project_s_start_fills() {
    let dir = tempfile::tempdir().unwrap();
    // A log of ten lines a second apart, an hour old, read whole by a start two hours back; the
    // lines and the window's ends placed from one moment.
    std::fs::write(dir.path().join("plant.log"), "").unwrap();
    let base = veredas_portal::serve::store_now_ms() - 3_600_000;
    for i in 0..10 {
        log_line_at(dir.path(), base + i * 1000, &format!("{}.0", 20 + i));
    }
    let t0 = veredas_comissionador::eval::time_text(base - 500);
    let t9 = veredas_comissionador::eval::time_text(base + 9_500);
    std::fs::write(
        dir.path().join("project.toml"),
        "format = \"veredas-project\"\nversion = 1\nname = \"the log\"\n\n[session]\nstart = { last_hours = 2 }\n\n[[log]]\nid = \"plant\"\nfile = \"plant.log\"\ntimestamp = { pattern = \"^(?P<ts>\\\\S+ \\\\S+)\", formats = [\"%Y-%m-%d %H:%M:%S%.3f\"] }\n\n[[rule]]\nname = \"readings\"\npattern = \"temp=(?P<temp>[0-9.]+)\"\nscope = \"plant\"\ntypes = { temp = \"float\" }\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("t.test"), test_of("  step w wait readings.temp >= 25.0 timeout 1min\n  step r report readings.temp\n")).unwrap();
    let (code, stdout, stderr) = out(&exe(dir.path(), &["replay", "t.test", "--project", "project.toml", "--from", &t0, "--to", &t9]));
    assert_eq!(code, 0, "{stdout:?} {stderr:?}");
    assert_eq!(stdout[0], "w #1 pass: readings.temp >= 25.0 held after 5500ms", "the sixth line, 5.5 s after the window's start");
    assert_eq!(stdout[2], "passed at r: the run passed its last step");
    let r = record::read(&dir.path().join("runs/t/0001")).unwrap();
    assert_eq!((r.run.mode.as_str(), r.reported[0].text.as_str()), ("replay", "readings.temp = 25"));
    assert_eq!(r.evidence[0].rows, 6, "the lines of the run's window: from its start to the stamp it ended on");
    // A folder the run cannot be kept in: refused before the session starts, nothing run.
    std::fs::write(dir.path().join("afile"), "").unwrap();
    let (code, stdout, stderr) = out(&exe(dir.path(), &["replay", "t.test", "--project", "project.toml", "--from", &t0, "--to", &t9, "--runs", "afile"]));
    assert_eq!((code, stdout.len()), (4, 0), "{stderr:?}");
    assert!(stderr[0].starts_with(&format!("the run cannot be kept: {}: ", Path::new("afile/t").display())), "{stderr:?}");
    // A run that ran but could not be kept: its verdict printed, 5.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let shut = dir.path().join("shut");
        std::fs::create_dir_all(shut.join("t")).unwrap();
        std::fs::set_permissions(shut.join("t"), std::fs::Permissions::from_mode(0o555)).unwrap();
        let (code, stdout, stderr) = out(&exe(dir.path(), &["replay", "t.test", "--project", "project.toml", "--from", &t0, "--to", &t9, "--runs", "shut"]));
        std::fs::set_permissions(shut.join("t"), std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!((code, stdout.last().map(String::as_str)), (5, Some("passed at r: the run passed its last step")), "{stderr:?}");
        assert!(stderr[0].starts_with("the run was not kept: "), "{stderr:?}");
        assert_eq!(std::fs::read_dir(shut.join("t")).unwrap().count(), 0);
    }
    // A moment that is none: the command line's fault.
    let (code, _, stderr) = out(&exe(dir.path(), &["replay", "t.test", "--project", "project.toml", "--from", "yesterday", "--to", &t9]));
    assert_eq!((code, stderr[0].as_str()), (2, "a moment is `YYYY-MM-DD HH:MM[:SS[.mmm]]` on the plant's clock"));
    // A year of anything but four digits is no moment: a run's report holds none other.
    for m in ["+10000-01-01 00:00", "-0001-01-01 00:00", "10000-01-01 00:00", "2026-11-23T10:00", "2026-11-23 10:00:5", "２０２６-11-23 10:00"] {
        let (code, _, stderr) = out(&exe(dir.path(), &["replay", "t.test", "--project", "project.toml", "--from", m, "--to", &t9]));
        assert_eq!((code, stderr[0].as_str()), (2, "a moment is `YYYY-MM-DD HH:MM[:SS[.mmm]]` on the plant's clock"), "{m}");
    }
}

#[test]
fn a_replay_waits_until_the_store_holds_what_the_start_reads() {
    // A log of 200 000 lines 20 ms apart, the last an hour old and the only one at 999: read in
    // over several of portal's refreshes, the window its last five seconds.
    let dir = tempfile::tempdir().unwrap();
    let last = veredas_portal::serve::store_now_ms() - 3_600_000;
    let n = 200_000;
    let mut log = String::with_capacity(n as usize * 34);
    for i in 0..n {
        let at = chrono::DateTime::from_timestamp_millis(last - (n - 1 - i) * 20).unwrap().naive_utc();
        log.push_str(&format!("{} temp={}\n", at.format("%Y-%m-%d %H:%M:%S%.3f"), if i == n - 1 { "999.0" } else { "20.0" }));
    }
    std::fs::write(dir.path().join("plant.log"), log).unwrap();
    std::fs::write(
        dir.path().join("project.toml"),
        "format = \"veredas-project\"\nversion = 1\nname = \"the log\"\n\n[session]\nstart = { last_hours = 2 }\n\n[[log]]\nid = \"plant\"\nfile = \"plant.log\"\ntimestamp = { pattern = \"^(?P<ts>\\\\S+ \\\\S+)\", formats = [\"%Y-%m-%d %H:%M:%S%.3f\"] }\n\n[[rule]]\nname = \"readings\"\npattern = \"temp=(?P<temp>[0-9.]+)\"\nscope = \"plant\"\ntypes = { temp = \"float\" }\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("t.test"), test_of("  step w wait readings.temp >= 999.0 timeout 1min\n  step r report readings.temp\n")).unwrap();
    let from = veredas_comissionador::eval::time_text(last - 5_000);
    let to = veredas_comissionador::eval::time_text(last + 1_000);
    // Twice, the same: the wait met at the last line, its window's 251 lines kept.
    for k in 1..=2 {
        let (code, stdout, stderr) = out(&exe(dir.path(), &["replay", "t.test", "--project", "project.toml", "--from", &from, "--to", &to]));
        assert_eq!(code, 0, "replay {k}: {stdout:?} {stderr:?}");
        let r = record::read(&dir.path().join(format!("runs/t/000{k}"))).unwrap();
        assert_eq!((r.reported[0].text.as_str(), r.evidence[0].rows), ("readings.temp = 999", 251), "replay {k}");
    }
    // Given one second for it (its ten minutes set lower, as a test may), the read-in still moving:
    // refused, nothing run, nothing kept, its folders removed.
    let o = exe_env(dir.path(), &["replay", "t.test", "--project", "project.toml", "--from", &from, "--to", &to, "--runs", "refused"], &[("VEREDAS_COMISSIONADOR_READ_IN", "1")]);
    let (code, stdout, stderr) = out(&o);
    assert_eq!((code, stdout.len(), dir.path().join("refused").exists()), (4, 0, false), "{stderr:?}");
    assert!(stderr[0].starts_with("the history of `plant` was not in the store after 1 s (") && stderr[0].ends_with(" lines read): the replay is refused"), "{stderr:?}");
}

#[test]
fn a_replay_starts_once_its_window_is_read_however_the_plant_keeps_writing() {
    // The replay test's ten lines an hour old, and a line stamped now appended every 100 ms while
    // the replay runs: the log has read past the window once its first live line is read, so the
    // replay starts then, where it waited for the plant to fall silent (minutes on a loaded
    // machine, and refused at ten on a quiet one). Beside it a second log, quiet, whose lines hold
    // still on their own: the live one's lines no longer count. Sixty seconds is far past the
    // seconds it takes, far short of that.
    let dir = tempfile::tempdir().unwrap();
    let base = veredas_portal::serve::store_now_ms() - 3_600_000;
    let ten: String = (0..10).map(|i| stamped(base + i * 1000, &format!("{}.0", 20 + i))).collect();
    std::fs::write(dir.path().join("plant.log"), ten).unwrap();
    std::fs::write(dir.path().join("other.log"), (0..3).map(|i| stamped(base - 1_800_000 + i * 1000, "10.0")).collect::<String>()).unwrap();
    let other = "\n[[log]]\nid = \"other\"\nfile = \"other.log\"\ntimestamp = { pattern = \"^(?P<ts>\\\\S+ \\\\S+)\", formats = [\"%Y-%m-%d %H:%M:%S%.3f\"] }\n";
    std::fs::write(dir.path().join("project.toml"), log_project("file = \"plant.log\"") + other).unwrap();
    std::fs::write(dir.path().join("t.test"), test_of("  step w wait readings.temp >= 25.0 timeout 1min\n  step r report readings.temp\n")).unwrap();
    let (t0, t9) = (veredas_comissionador::eval::time_text(base - 500), veredas_comissionador::eval::time_text(base + 9_500));
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer = {
        let (stop, log) = (stop.clone(), dir.path().join("plant.log"));
        std::thread::spawn(move || {
            use std::io::Write;
            while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                let mut f = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
                f.write_all(stamped(veredas_portal::serve::store_now_ms(), "99.0").as_bytes()).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        })
    };
    let begun = std::time::Instant::now();
    let o = exe_env(dir.path(), &["replay", "t.test", "--project", "project.toml", "--from", &t0, "--to", &t9], &[("VEREDAS_COMISSIONADOR_READ_IN", "120")]);
    let took = begun.elapsed();
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    writer.join().unwrap();
    let (code, stdout, stderr) = out(&o);
    assert_eq!(code, 0, "{stdout:?} {stderr:?}");
    assert_eq!(stdout[0], "w #1 pass: readings.temp >= 25.0 held after 5500ms");
    assert!(took < std::time::Duration::from_secs(60), "{took:?}");
    let r = record::read(&dir.path().join("runs/t/0001")).unwrap();
    assert_eq!((r.reported[0].text.as_str(), r.evidence[0].rows), ("readings.temp = 25", 6));
}


// ---- refute round 3 ------------------------------------------------------------------------

/// The replay test's window, `t.test` waiting for 25.0, and its two moments.
fn window_test(dir: &Path, base: i64) -> (String, String) {
    std::fs::write(dir.join("t.test"), test_of("  step w wait readings.temp >= 25.0 timeout 1min\n  step r report readings.temp\n")).unwrap();
    (veredas_comissionador::eval::time_text(base - 500), veredas_comissionador::eval::time_text(base + 9_500))
}

#[test]
fn a_late_line_in_a_rotated_member_does_not_end_the_read_in() {
    // A family: its oldest member three lines a minute before the window and then a late one 20 s
    // past it, an empty member (half a second of portal's pauses after it, which a refresh falls
    // in), the newest the window's ten lines. A line past the window but before the session's start
    // is history, not the present: the replay waits for the newest member, every time.
    let dir = tempfile::tempdir().unwrap();
    let base = veredas_portal::serve::store_now_ms() - 3_600_000;
    let fam = dir.path().join("fam");
    std::fs::create_dir(&fam).unwrap();
    let mut rotated: String = (0..3).map(|i| stamped(base - 60_000 + i * 1000, "10.0")).collect();
    rotated.push_str(&stamped(base + 20_000, "40.0"));
    std::fs::write(fam.join("plant1.log"), rotated).unwrap();
    std::fs::write(fam.join("plant2.log"), "").unwrap();
    std::fs::write(fam.join("plant3.log"), (0..10).map(|i| stamped(base + i * 1000, &format!("{}.0", 20 + i))).collect::<String>()).unwrap();
    std::fs::write(dir.path().join("project.toml"), log_project("dir = \"fam\"\npattern = \"plant(?P<idx>\\\\d+)\\\\.log\"")).unwrap();
    let (t0, t9) = window_test(dir.path(), base);
    // Twelve replays at once, each its own session and its own runs folder.
    let runs: Vec<(i32, Vec<String>, u64)> = std::thread::scope(|sc| {
        let handles: Vec<_> = (0..12)
            .map(|k| {
                let (dir, t0, t9) = (dir.path(), &t0, &t9);
                sc.spawn(move || {
                    let folder = format!("r{k}");
                    let (code, stdout, _) = out(&exe(dir, &["replay", "t.test", "--project", "project.toml", "--from", t0, "--to", t9, "--runs", &folder]));
                    let rows = record::read(&dir.join(&folder).join("t/0001")).map(|r| r.evidence[0].rows).unwrap_or(0);
                    (code, stdout, rows)
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for (code, stdout, rows) in &runs {
        assert_eq!((code, rows, stdout[0].as_str()), (&0, &6, "w #1 pass: readings.temp >= 25.0 held after 5500ms"), "{runs:?}");
    }
}

#[test]
fn a_log_with_no_stamps_written_live_does_not_hold_a_replay() {
    // Beside the window's log, a console log with no stamps, a line every 100 ms: its lines are
    // indexed on their arrival, none in a window that ended before the session started, so the
    // replay does not wait for it to fall silent (it was refused after its ten minutes).
    let dir = tempfile::tempdir().unwrap();
    let base = veredas_portal::serve::store_now_ms() - 3_600_000;
    std::fs::write(dir.path().join("plant.log"), (0..10).map(|i| stamped(base + i * 1000, &format!("{}.0", 20 + i))).collect::<String>()).unwrap();
    std::fs::write(dir.path().join("console.log"), "started\n").unwrap();
    std::fs::write(dir.path().join("project.toml"), log_project("file = \"plant.log\"") + "\n[[log]]\nid = \"console\"\nfile = \"console.log\"\n").unwrap();
    let (t0, t9) = window_test(dir.path(), base);
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer = {
        let (stop, log) = (stop.clone(), dir.path().join("console.log"));
        std::thread::spawn(move || {
            use std::io::Write;
            while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                std::fs::OpenOptions::new().append(true).open(&log).unwrap().write_all(b"a line with no stamp\n").unwrap();
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        })
    };
    let begun = std::time::Instant::now();
    let o = exe_env(dir.path(), &["replay", "t.test", "--project", "project.toml", "--from", &t0, "--to", &t9], &[("VEREDAS_COMISSIONADOR_READ_IN", "120")]);
    let took = begun.elapsed();
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    writer.join().unwrap();
    let (code, stdout, stderr) = out(&o);
    assert_eq!(code, 0, "{stdout:?} {stderr:?}");
    assert_eq!(stdout[0], "w #1 pass: readings.temp >= 25.0 held after 5500ms");
    assert!(took < std::time::Duration::from_secs(60), "{took:?}");
}

// ---- portal says a log's history is read (Q319 (a), C-096) --------------------------------

#[test]
fn a_replay_waits_for_portal_to_say_each_history_is_read() {
    let base = veredas_portal::serve::store_now_ms() - 3_600_000;
    let window: String = (0..10).map(|i| stamped(base + i * 1000, &format!("{}.0", 20 + i))).collect();
    let family = "dir = \"fam\"\npattern = \"plant(?P<idx>\\\\d+)\\\\.log\"";
    let replay = |dir: &Path| {
        let (t0, t9) = window_test(dir, base);
        out(&exe_env(dir, &["replay", "t.test", "--project", "project.toml", "--from", &t0, "--to", &t9], &[("VEREDAS_COMISSIONADOR_READ_IN", "120")]))
    };
    // A family whose six empty members lie between its history and the window's lines: seconds of
    // portal's pauses with no line read, which lines holding still across two refreshes took for
    // the read-in's end (the replay then aborted at the window's end, its rows not stored yet).
    let dir = tempfile::tempdir().unwrap();
    let fam = dir.path().join("fam");
    std::fs::create_dir(&fam).unwrap();
    std::fs::write(fam.join("plant1.log"), (0..3).map(|i| stamped(base - 60_000 + i * 1000, "10.0")).collect::<String>()).unwrap();
    for k in 2..=7 {
        std::fs::write(fam.join(format!("plant{k}.log")), "").unwrap();
    }
    std::fs::write(fam.join("plant8.log"), &window).unwrap();
    std::fs::write(dir.path().join("project.toml"), log_project(family)).unwrap();
    let (code, stdout, stderr) = replay(dir.path());
    assert_eq!((code, stdout.first().map(String::as_str)), (0, Some("w #1 pass: readings.temp >= 25.0 held after 5500ms")), "{stdout:?} {stderr:?}");
    assert_eq!(record::read(&dir.path().join("runs/t/0001")).unwrap().evidence[0].rows, 6);
    // A family whose oldest member holds a line stamped an hour ahead (a clock ahead), the window's
    // lines in the newest: a line past the session's start was taken for the present.
    let dir = tempfile::tempdir().unwrap();
    let fam = dir.path().join("fam");
    std::fs::create_dir(&fam).unwrap();
    let mut ahead: String = (0..3).map(|i| stamped(base - 60_000 + i * 1000, "10.0")).collect();
    ahead.push_str(&stamped(veredas_portal::serve::store_now_ms() + 3_600_000, "10.0"));
    std::fs::write(fam.join("plant1.log"), ahead).unwrap();
    std::fs::write(fam.join("plant2.log"), &window).unwrap();
    std::fs::write(dir.path().join("project.toml"), log_project(family)).unwrap();
    let (code, stdout, stderr) = replay(dir.path());
    assert_eq!((code, stdout.first().map(String::as_str)), (0, Some("w #1 pass: readings.temp >= 25.0 held after 5500ms")), "{stdout:?} {stderr:?}");
    assert_eq!(record::read(&dir.path().join("runs/t/0001")).unwrap().evidence[0].rows, 6);
    // A log nobody may read, from a start in the past: its history never in the store, the replay
    // refused at its bound with the log named, nothing run and nothing kept (an empty store was
    // replayed, aborted at the window's end).
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("plant.log");
    std::fs::write(&file, &window).unwrap();
    std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap();
    std::fs::write(dir.path().join("project.toml"), log_project("file = \"plant.log\"")).unwrap();
    let (t0, t9) = window_test(dir.path(), base);
    let (code, stdout, stderr) = out(&exe_env(dir.path(), &["replay", "t.test", "--project", "project.toml", "--from", &t0, "--to", &t9], &[("VEREDAS_COMISSIONADOR_READ_IN", "3")]));
    assert_eq!((code, stdout.len(), dir.path().join("runs").exists()), (4, 0, false), "{stderr:?}");
    assert_eq!(stderr, ["the history of `plant` was not in the store after 3 s (0 lines read): the replay is refused"]);
}

// ---- refute round 5 ------------------------------------------------------------------------

#[test]
fn a_window_opening_before_the_session_s_start_is_refused() {
    // A session's store is fresh, holding nothing from before its start's point: a window that
    // opens before it is refused, nothing run and nothing kept, where it was replayed at once over
    // a store without it (aborted at the window's end, kept).
    let base = veredas_portal::serve::store_now_ms() - 3_600_000;
    let window: String = (0..10).map(|i| stamped(base + i * 1000, &format!("{}.0", 20 + i))).collect();
    let two_hours = "start = { last_hours = 2 }";
    let at = veredas_comissionador::eval::time_text(veredas_portal::serve::store_now_ms() - 2_400_000);
    let at = &at[..19];
    // A live start, then a start forty minutes back, a family whose newest member is twenty
    // minutes old.
    for (start, family) in [(String::new(), false), (format!("start = \"{at}\""), true)] {
        let dir = tempfile::tempdir().unwrap();
        let project = if family {
            let fam = dir.path().join("fam");
            std::fs::create_dir(&fam).unwrap();
            std::fs::write(fam.join("plant1.log"), &window).unwrap();
            std::fs::write(fam.join("plant2.log"), stamped(base + 2_400_000, "10.0")).unwrap();
            log_project("dir = \"fam\"\npattern = \"plant(?P<idx>\\\\d+)\\\\.log\"")
        } else {
            std::fs::write(dir.path().join("plant.log"), &window).unwrap();
            log_project("file = \"plant.log\"")
        };
        assert!(project.contains(two_hours));
        std::fs::write(dir.path().join("project.toml"), project.replace(two_hours, &start)).unwrap();
        let (t0, t9) = window_test(dir.path(), base);
        let (code, stdout, stderr) = out(&exe(dir.path(), &["replay", "t.test", "--project", "project.toml", "--from", &t0, "--to", &t9]));
        assert_eq!((code, stdout.len(), dir.path().join("runs").exists(), stderr.len()), (4, 0, false, 1), "{stderr:?}");
        let opens = format!("the run is refused: the window opens at {t0}, before the session's store holds `readings.temp`, from ");
        if family {
            // Held from the first row the family's backfill stored: its newer member's line.
            assert_eq!(stderr[0], format!("{opens}{}", veredas_comissionador::eval::time_text(base + 2_400_000)));
        } else {
            assert!(stderr[0].starts_with(&opens), "{stderr:?}");
        }
    }
    // Refute round 6: the start in the past is the logs' alone. A project of an OPC UA source alone,
    // its start two hours back: its table is held from the session's start, so a window an hour old
    // is refused, the table named (it ran over an empty store and was kept as passed).
    let dir = tempfile::tempdir().unwrap();
    let bench = plant(dir.path());
    let text = project_text(&bench, false, 4);
    let opc_only = text[..text.find("\n[[channel]]").unwrap()].replace("[session]\n", "[session]\nstart = { last_hours = 2 }\n") + "\n";
    std::fs::write(dir.path().join("project.toml"), opc_only).unwrap();
    std::fs::write(dir.path().join("t.test"), test_of("  step c check plc_main.speed == 1.5\n")).unwrap();
    let (t0, t9) = (veredas_comissionador::eval::time_text(base - 500), veredas_comissionador::eval::time_text(base + 9_500));
    let (code, stdout, stderr) = out(&exe(dir.path(), &["replay", "t.test", "--project", "project.toml", "--from", &t0, "--to", &t9]));
    assert_eq!((code, stdout.len(), dir.path().join("runs").exists()), (4, 0, false), "{stderr:?}");
    assert!(stderr[0].starts_with(&format!("the run is refused: the window opens at {t0}, before the session's store holds `plc_main.speed`, from ")), "{stderr:?}");
    // A file log the start reads whole from its first line: a window older than the start is in the
    // store and replays (it was refused, the start taken for every table's).
    let dir = tempfile::tempdir().unwrap();
    let old = base - 7_200_000;
    std::fs::write(dir.path().join("plant.log"), (0..10).map(|i| stamped(old + i * 1000, &format!("{}.0", 20 + i))).collect::<String>()).unwrap();
    std::fs::write(dir.path().join("project.toml"), log_project("file = \"plant.log\"")).unwrap();
    let (t0, t9) = window_test(dir.path(), old);
    let (code, stdout, stderr) = out(&exe(dir.path(), &["replay", "t.test", "--project", "project.toml", "--from", &t0, "--to", &t9]));
    assert_eq!((code, stdout.first().map(String::as_str)), (0, Some("w #1 pass: readings.temp >= 25.0 held after 5500ms")), "{stdout:?} {stderr:?}");
    assert_eq!(record::read(&dir.path().join("runs/t/0001")).unwrap().evidence[0].rows, 6);
}

// ---- refute round 7 ------------------------------------------------------------------------

#[test]
fn a_family_s_backfill_holds_its_table_from_the_first_row_it_stored() {
    // A family backfilled from a start two hours back stores no line stamped before it, so the value
    // at a window opening after the start may lie in a line it never read: its table is held from
    // the first row the family stored. A window before it is refused, the table named (it passed on
    // another log's stale value, or aborted with no value); a window after it replays.
    let t = (veredas_portal::serve::store_now_ms() - 7_200_000) / 1000 * 1000;
    let start = veredas_comissionador::eval::time_text(t);
    let start = &start[..19];
    let timestamp = "timestamp = { pattern = \"^(?P<ts>\\\\S+ \\\\S+)\", formats = [\"%Y-%m-%d %H:%M:%S%.3f\"] }";
    let family = format!("\n[[log]]\nid = \"plant\"\ndir = \"fam\"\npattern = \"plant(?P<idx>\\\\d+)\\\\.log\"\n{timestamp}\n");
    let file = format!("\n[[log]]\nid = \"other\"\nfile = \"a.log\"\n{timestamp}\n");
    let every = "\n[[rule]]\nname = \"readings\"\npattern = \"temp=(?P<temp>[0-9.]+)\"\ntypes = { temp = \"float\" }\n";
    let first = t + 3_600_000;
    let run = |logs: &str, rule: &str, family_lines: String, file_lines: Option<String>, test: &str, from: i64, to: i64| {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("fam")).unwrap();
        std::fs::write(dir.path().join("fam/plant1.log"), family_lines).unwrap();
        if let Some(lines) = file_lines {
            std::fs::write(dir.path().join("a.log"), lines).unwrap();
        }
        let project = format!("format = \"veredas-project\"\nversion = 1\nname = \"the log\"\n\n[session]\nstart = \"{start}\"\n{logs}{rule}");
        std::fs::write(dir.path().join("project.toml"), project).unwrap();
        std::fs::write(dir.path().join("t.test"), test_of(test)).unwrap();
        let (from, to) = (veredas_comissionador::eval::time_text(from), veredas_comissionador::eval::time_text(to));
        let o = out(&exe(dir.path(), &["replay", "t.test", "--project", "project.toml", "--from", &from, "--to", &to]));
        (o, dir.path().join("runs").exists(), from)
    };
    // The family's 30.0 a minute before the start, its next line an hour after; beside it a file read
    // whole whose 10.0 is half an hour before the start: a window a minute after the start.
    let lines = stamped(t - 60_000, "30.0") + &stamped(first, "31.0");
    let ((code, stdout, stderr), kept, from) = run(&(family.clone() + &file), every, lines, Some(stamped(t - 1_800_000, "10.0")), "  step c check readings.temp < 20.0\n  step r report readings.temp\n", t + 60_000, t + 600_000);
    assert_eq!((code, stdout.len(), kept), (4, 0, false), "{stdout:?} {stderr:?}");
    let held = veredas_comissionador::eval::time_text(first);
    assert_eq!(stderr, [format!("the run is refused: the window opens at {from}, before the session's store holds `readings.temp`, from {held}")]);
    // The family alone, a window opening at the start: refused the same (it aborted, no value yet).
    let lines = stamped(t - 60_000, "30.0") + &stamped(first, "10.0");
    let ((code, _, stderr), kept, from) = run(&family, every, lines.clone(), None, "  step c check readings.temp == 30.0\n", t, t + 600_000);
    assert_eq!((code, kept, stderr), (4, false, vec![format!("the run is refused: the window opens at {from}, before the session's store holds `readings.temp`, from {held}")]));
    // A window after the family's first stored row replays, its value the family's.
    let ((code, stdout, stderr), _, _) = run(&family, every, lines, None, "  step c check readings.temp == 10.0\n", first + 1_000, first + 10_000);
    assert_eq!((code, stdout.first().map(String::as_str)), (0, Some("c #1 pass: readings.temp == 10.0: pass")), "{stdout:?} {stderr:?}");
    // Refute round 8: a column is held from the family's first row holding a value of it, not its
    // first row: the family's first stored line a `pres=`, its first `temp=` half an hour later.
    let both = "\n[[rule]]\nname = \"readings\"\npattern = \"(?:temp=(?P<temp>[0-9.]+)|pres=(?P<pres>[0-9.]+))\"\ntypes = { temp = \"float\", pres = \"float\" }\n";
    let later = first + 1_800_000;
    let lines = stamped(t - 60_000, "30.0") + &stamped(first, "x").replace("temp=x", "pres=5.0") + &stamped(later, "31.0");
    let ((code, stdout, stderr), kept, from) = run(&(family.clone() + &file), both, lines, Some(stamped(t - 1_800_000, "10.0")), "  step c check readings.temp < 20.0\n", first + 60_000, first + 600_000);
    assert_eq!((code, stdout.len(), kept), (4, 0, false), "{stdout:?} {stderr:?}");
    assert_eq!(stderr, [format!("the run is refused: the window opens at {from}, before the session's store holds `readings.temp`, from {}", veredas_comissionador::eval::time_text(later))]);
    // A family that stored none of its table's rows, its rule scoped to it: its rows and values held
    // from the start, a window before it refused (it was held from nothing and ran over an empty table).
    let scoped = every.replace("pattern =", "scope = \"plant\"\npattern =");
    let lines = stamped(t - 1_500_000, "30.0") + &stamped(t - 60_000, "30.0");
    let start_text = veredas_comissionador::eval::time_text(t);
    let ((code, _, stderr), kept, from) = run(&family, &scoped, lines.clone(), None, "  step a await readings where r.temp > 25.0 timeout 5min -> r\n    on timeout -> stop pass\n", t - 1_800_000, t - 600_000);
    assert_eq!((code, kept, stderr), (4, false, vec![format!("the run is refused: the window opens at {from}, before the session's store holds `readings`, from {start_text}")]));
    let ((code, _, stderr), kept, from) = run(&family, &scoped, lines, None, "  step c check readings.temp == 30.0\n", t - 1_800_000, t - 600_000);
    assert_eq!((code, kept, stderr), (4, false, vec![format!("the run is refused: the window opens at {from}, before the session's store holds `readings.temp`, from {start_text}")]));
}

// ---- refute round 9 ------------------------------------------------------------------------

#[test]
fn a_family_written_while_its_first_values_are_read_is_still_held_from_them() {
    // The first values were read by offsets from the newest row, so the family's lines written
    // meanwhile shifted the pages and its first `temp` was missed, the column then held from the
    // start: a window between passed on a file's stale value (4 of 10, kept). Each of eight replays,
    // the family written every 10 ms throughout, is refused with `readings.temp` held from it.
    let t = (veredas_portal::serve::store_now_ms() - 7_200_000) / 1000 * 1000;
    let start = veredas_comissionador::eval::time_text(t);
    let start = &start[..19];
    let first = t + 3_600_000;
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("fam")).unwrap();
    let mut family = stamped(t - 60_000, "30.0") + &stamped(first, "31.0");
    for k in 0..50_000 {
        family.push_str(&stamped(first + 1_000 + k * 10, "x").replace("temp=x", "pres=5.0"));
    }
    std::fs::write(dir.path().join("fam/plant1.log"), family).unwrap();
    std::fs::write(dir.path().join("a.log"), stamped(t - 1_800_000, "10.0")).unwrap();
    let timestamp = "timestamp = { pattern = \"^(?P<ts>\\\\S+ \\\\S+)\", formats = [\"%Y-%m-%d %H:%M:%S%.3f\"] }";
    let project = format!(
        "format = \"veredas-project\"\nversion = 1\nname = \"the log\"\n\n[session]\nstart = \"{start}\"\n\n[[log]]\nid = \"plant\"\ndir = \"fam\"\npattern = \"plant(?P<idx>\\\\d+)\\\\.log\"\n{timestamp}\n\n[[log]]\nid = \"other\"\nfile = \"a.log\"\n{timestamp}\n\n[[rule]]\nname = \"readings\"\npattern = \"(?:temp=(?P<temp>[0-9.]+)|pres=(?P<pres>[0-9.]+))\"\ntypes = {{ temp = \"float\", pres = \"float\" }}\n"
    );
    std::fs::write(dir.path().join("project.toml"), project).unwrap();
    std::fs::write(dir.path().join("t.test"), test_of("  step c check readings.temp < 20.0\n")).unwrap();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer = {
        let (stop, log) = (stop.clone(), dir.path().join("fam/plant1.log"));
        std::thread::spawn(move || {
            use std::io::Write;
            while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                let line = stamped(veredas_portal::serve::store_now_ms(), "x").replace("temp=x", "pres=6.0");
                std::fs::OpenOptions::new().append(true).open(&log).unwrap().write_all(line.as_bytes()).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        })
    };
    let (from, to) = (veredas_comissionador::eval::time_text(t + 60_000), veredas_comissionador::eval::time_text(t + 600_000));
    let held = veredas_comissionador::eval::time_text(first);
    let codes: Vec<(i32, Vec<String>)> = (0..8)
        .map(|k| {
            let runs = format!("runs{k}");
            let (code, _, stderr) = out(&exe(dir.path(), &["replay", "t.test", "--project", "project.toml", "--from", &from, "--to", &to, "--runs", &runs]));
            (code, stderr)
        })
        .collect();
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    writer.join().unwrap();
    let refused = format!("the run is refused: the window opens at {from}, before the session's store holds `readings.temp`, from {held}");
    for (code, stderr) in &codes {
        assert_eq!((code, stderr.first()), (&4, Some(&refused)), "{codes:?}");
    }
}

#[test]
fn a_window_past_the_store_s_present_is_refused_and_a_second_of_60_is_no_moment() {
    // A window reaching past the store's present was replayed at once over rows not stored yet,
    // kept as passed; a second of 60 was read as the next minute.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("plant.log"), stamped(veredas_portal::serve::store_now_ms() - 60_000, "10.0")).unwrap();
    std::fs::write(dir.path().join("project.toml"), log_project("file = \"plant.log\"")).unwrap();
    std::fs::write(dir.path().join("t.test"), test_of("  step c check readings.temp < 20.0\n")).unwrap();
    let now = veredas_portal::serve::store_now_ms();
    let (from, to) = (veredas_comissionador::eval::time_text(now + 15_000), veredas_comissionador::eval::time_text(now + 25_000));
    let (code, stdout, stderr) = out(&exe(dir.path(), &["replay", "t.test", "--project", "project.toml", "--from", &from, "--to", &to]));
    assert_eq!((code, stdout.len(), dir.path().join("runs").exists()), (4, 0, false), "{stderr:?}");
    assert_eq!(stderr, [format!("the run is refused: the window ends at {to}, past the store's present")]);
    for m in ["2026-11-27 10:30:60", "2026-11-27 23:59:60.500", "2026-11-27 10:30:99"] {
        let (code, _, stderr) = out(&exe(dir.path(), &["replay", "t.test", "--project", "project.toml", "--from", m, "--to", m]));
        assert_eq!((code, stderr[0].as_str()), (2, "a moment is `YYYY-MM-DD HH:MM[:SS[.mmm]]` on the plant's clock"), "{m}");
    }
}

#[test]
fn a_run_over_a_store_that_keeps_a_window_is_refused_live_or_replayed() {
    // Refute round 10: a store that keeps only its last seconds dropped the history the start read
    // while the replay read it: an await over a line the store had dropped timed out, kept as
    // passed, where the same project without the window failed. Refute round 11: a live run over it
    // kept evidence cut to the window's last second. Refused before the session starts, live or
    // replayed, nothing kept; the same window replays to its verdict over a store that keeps every
    // row.
    let dir = tempfile::tempdir().unwrap();
    let t = veredas_portal::serve::store_now_ms() - 120_000;
    std::fs::write(dir.path().join("plant.log"), format!("{}{}", stamped(t, "20.0"), stamped(t + 1_000, "99.0"))).unwrap();
    let ram = log_project("file = \"plant.log\"");
    let window = ram.replacen("start = { last_hours = 2 }\n", "start = { last_hours = 2 }\nstore = { window_s = 2 }\n", 1);
    assert_ne!(ram, window);
    std::fs::write(dir.path().join("ram.toml"), &ram).unwrap();
    std::fs::write(dir.path().join("window.toml"), &window).unwrap();
    std::fs::write(dir.path().join("t.test"), test_of("  step h await readings where r.temp > 50.0 timeout 1min -> r\n    on timeout -> stop pass\n  step f report r.temp\n    stop fail\n")).unwrap();
    let (from, to) = (veredas_comissionador::eval::time_text(t - 1_000), veredas_comissionador::eval::time_text(t + 30_000));
    let (code, stdout, stderr) = out(&exe(dir.path(), &["replay", "t.test", "--project", "window.toml", "--from", &from, "--to", &to]));
    let refused = ["the run is refused: the project's store keeps only its last 2 s (`[session] store`), so it would drop rows the run reads and keeps: run over a project whose store keeps every row"];
    assert_eq!((code, stdout.len(), dir.path().join("runs").exists()), (4, 0, false), "{stderr:?}");
    assert_eq!(stderr, refused);
    let (code, stdout, stderr) = out(&exe(dir.path(), &["run", "t.test", "--project", "window.toml"]));
    assert_eq!((code, stdout.len(), dir.path().join("runs").exists()), (4, 0, false), "{stderr:?}");
    assert_eq!(stderr, refused);
    let (code, stdout, stderr) = out(&exe(dir.path(), &["replay", "t.test", "--project", "ram.toml", "--from", &from, "--to", &to]));
    assert_eq!(code, 1, "{stdout:?} {stderr:?}");
}

#[test]
fn a_live_run_reads_a_log_s_latest_line_once_its_history_is_read() {
    // Refute round 11: a live run waited for its OPC UA sources alone, so a check right after the
    // start read the newest line of a history half stored, an hour old, where the plant's latest line
    // was in the file before the session started: passed on it and kept, where its own replay
    // aborted. A live run now waits for every log's history as a replay does: it reads the latest
    // line and aborts at the wait's bound.
    let dir = tempfile::tempdir().unwrap();
    let now = veredas_portal::serve::store_now_ms();
    let first = now - 3_600_000 - 200_000 * 20;
    let mut text = String::with_capacity(200_001 * 36);
    for k in 0..200_000 {
        text.push_str(&stamped(first + k * 20, "10.0"));
    }
    text.push_str(&stamped(now - 3_000, "99.0"));
    std::fs::write(dir.path().join("plant.log"), text).unwrap();
    std::fs::write(dir.path().join("project.toml"), log_project("file = \"plant.log\"")).unwrap();
    std::fs::write(dir.path().join("t.test"), test_of("  step w wait readings.temp < 20.0 timeout 2s\n  step r report readings.temp\n")).unwrap();
    let (code, stdout, stderr) = out(&exe(dir.path(), &["run", "t.test", "--project", "project.toml"]));
    assert_eq!((code, stdout.get(1).map(String::as_str)), (3, Some("aborted at w: `w` timed out: readings.temp < 20.0 did not hold within 2s")), "{stdout:?} {stderr:?}");
    // Refute round 12: its history not read within the bound, the live run is refused as a
    // replay is, nothing kept: an instance of its own, started fresh (C-207).
    settled(dir.path());
    let o = exe_env(dir.path(), &["run", "t.test", "--project", "project.toml", "--runs", "refused"], &[("VEREDAS_COMISSIONADOR_READ_IN", "0")]);
    let (code, stdout, stderr) = out(&o);
    assert_eq!((code, stdout.len(), dir.path().join("refused").exists()), (4, 0, false), "{stderr:?}");
    assert!(stderr[0].starts_with("the history of `plant` was not in the store after 0 s (") && stderr[0].ends_with(" lines read): the run is refused"), "{stderr:?}");
    // Refute round 12: a log with no stamps read whole from the start is waited for too, its lines
    // indexed on their arrival: the latest is the file's last.
    let plain = dir.path().join("plain");
    std::fs::create_dir(&plain).unwrap();
    let mut text = "temp=10.0\n".repeat(200_000);
    text.push_str("temp=99.0\n");
    std::fs::write(plain.join("plant.log"), text).unwrap();
    let project = log_project("file = \"plant.log\"");
    let unstamped = project.replacen("timestamp = { pattern = \"^(?P<ts>\\\\S+ \\\\S+)\", formats = [\"%Y-%m-%d %H:%M:%S%.3f\"] }\n", "", 1);
    assert_ne!(project, unstamped);
    std::fs::write(plain.join("project.toml"), unstamped).unwrap();
    std::fs::write(plain.join("t.test"), test_of("  step w wait readings.temp < 20.0 timeout 2s\n  step r report readings.temp\n")).unwrap();
    let (code, stdout, stderr) = out(&exe(&plain, &["run", "t.test", "--project", "project.toml"]));
    assert_eq!((code, stdout.get(1).map(String::as_str)), (3, Some("aborted at w: `w` timed out: readings.temp < 20.0 did not hold within 2s")), "{stdout:?} {stderr:?}");
}

#[test]
fn replays_of_a_project_whose_store_is_named_by_its_second_follow_each_other_and_run_side_by_side() {
    // Refute round 12: a store on the drive named by its session's start, to the second, refused a
    // run started in the second another started (portal refuses a name already taken), and three of
    // four runs started at once. Each takes the next second's name: three in a row and four at once
    // all pass and are kept. A store the project names outright stays refused at its second run.
    // A live run joins its project's instance, whose store is the instance's (C-207): the sessions
    // the executable starts for itself are a replay's, which these runs are.
    let dir = tempfile::tempdir().unwrap();
    let at = veredas_portal::serve::store_now_ms() - 1_000;
    std::fs::write(dir.path().join("plant.log"), stamped(at, "10.0")).unwrap();
    let (from, to) = (veredas_comissionador::eval::time_text(at - 1_000), veredas_comissionador::eval::time_text(at + 500));
    let base = log_project("file = \"plant.log\"");
    std::fs::write(dir.path().join("per.toml"), base.replacen("[session]\n", "[session]\nstore = { dir = \"stores\" }\n", 1)).unwrap();
    std::fs::write(dir.path().join("fixed.toml"), base.replacen("[session]\n", "[session]\nstore = { disk = \"one.duckdb\" }\n", 1)).unwrap();
    std::fs::write(dir.path().join("t.test"), test_of("  step a stop pass\n")).unwrap();
    for _ in 0..3 {
        let (code, stdout, stderr) = out(&exe(dir.path(), &["replay", "t.test", "--project", "per.toml", "--from", &from, "--to", &to]));
        assert_eq!(code, 0, "{stdout:?} {stderr:?}");
    }
    let together: Vec<_> = (0..4).map(|_| command(dir.path()).args(["replay", "t.test", "--project", "per.toml", "--from", &from, "--to", &to]).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap()).collect();
    for child in together {
        let (code, stdout, stderr) = out(&child.wait_with_output().unwrap());
        assert_eq!(code, 0, "{stdout:?} {stderr:?}");
    }
    let kept: Vec<String> = (1..=7).map(|n| format!("runs/t/{n:04}/report.toml")).collect();
    assert!(kept.iter().all(|k| dir.path().join(k).exists()), "{kept:?}");
    assert_eq!(std::fs::read_dir(dir.path().join("stores")).unwrap().count(), 7);
    // Refute round 13: a record on the drive is named by the second too, and the runs go beside the
    // test, wherever the run is started from.
    std::fs::write(dir.path().join("rec.toml"), base.replacen("[session]\n", "[session]\nrecord = { dir = \"records\", max_mb = 64, every_s = 1 }\n", 1)).unwrap();
    std::fs::create_dir(dir.path().join("elsewhere")).unwrap();
    for _ in 0..2 {
        let (code, stdout, stderr) = out(&exe(&dir.path().join("elsewhere"), &["replay", "../t.test", "--project", "../rec.toml", "--from", &from, "--to", &to]));
        assert_eq!(code, 0, "{stdout:?} {stderr:?}");
    }
    let together: Vec<_> = (0..3).map(|_| command(dir.path()).args(["replay", "t.test", "--project", "rec.toml", "--from", &from, "--to", &to]).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap()).collect();
    for child in together {
        let (code, stdout, stderr) = out(&child.wait_with_output().unwrap());
        assert_eq!(code, 0, "{stdout:?} {stderr:?}");
    }
    let records = std::fs::read_dir(dir.path().join("records")).unwrap().filter(|e| e.as_ref().unwrap().path().extension().is_some_and(|x| x == "duckdb")).count();
    assert_eq!(records, 5);
    assert!(dir.path().join("runs/t/0012/report.toml").exists() && !dir.path().join("elsewhere/runs").exists(), "the runs beside the test");
    let (code, _, _) = out(&exe(dir.path(), &["replay", "t.test", "--project", "fixed.toml", "--from", &from, "--to", &to]));
    assert_eq!(code, 0);
    let (code, stdout, stderr) = out(&exe(dir.path(), &["replay", "t.test", "--project", "fixed.toml", "--from", &from, "--to", &to]));
    assert_eq!((code, stdout.len()), (4, 0), "{stderr:?}");
    assert!(stderr[0].starts_with("fixed.toml: the session did not start: the store: open ") && stderr[0].ends_with(": a database already stands there; a session store is fresh, move it or snapshot elsewhere"), "{stderr:?}");
}

/// A library loaded into a run alone (`LD_PRELOAD`): a `.duckdb` file the run makes, opened with
/// `O_CREAT` where none stood, is handed back only after 200 ms. The engine makes a missing database
/// file, then locks it (libduckdb-sys 1.10504.0: `storage/storage_manager.cpp` line 404,
/// `storage/single_file_block_manager.cpp` lines 459-470, `common/local_file_system.cpp` lines 342
/// and 408): this widens that window from a few microseconds to 200 ms.
#[cfg(target_os = "linux")]
const SLOWCREATE: &str = r#"#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <stdarg.h>
#include <string.h>
#include <unistd.h>
typedef int (*open_fn)(const char *, int, ...);
typedef int (*openat_fn)(int, const char *, int, ...);
static int fresh(const char *p, int flags) {
    size_t n = p ? strlen(p) : 0;
    return (flags & O_CREAT) && n > 7 && strcmp(p + n - 7, ".duckdb") == 0 && access(p, F_OK) != 0;
}
#define MODE va_list a; va_start(a, flags); mode_t mode = (flags & (O_CREAT | O_TMPFILE)) ? (mode_t)va_arg(a, int) : 0; va_end(a)
#define OPEN(name) int name(const char *path, int flags, ...) { static open_fn real = 0; if (!real) real = (open_fn)dlsym(RTLD_NEXT, #name); MODE; int f = fresh(path, flags); int fd = real(path, flags, mode); if (fd >= 0 && f) usleep(200000); return fd; }
#define OPENAT(name) int name(int dirfd, const char *path, int flags, ...) { static openat_fn real = 0; if (!real) real = (openat_fn)dlsym(RTLD_NEXT, #name); MODE; int f = fresh(path, flags); int fd = real(dirfd, path, flags, mode); if (fd >= 0 && f) usleep(200000); return fd; }
OPEN(open)
OPEN(open64)
OPENAT(openat)
OPENAT(openat64)
"#;

#[test]
#[cfg(target_os = "linux")]
fn a_store_another_run_is_still_making_is_a_name_taken() {
    // The suite on main at f263af4c: of four runs started at once, one opened its second's store
    // after another run's engine had made the file and before it had locked it, and the engine's
    // refusal of a file that is not yet a database ("not a valid DuckDB database file") was told
    // (4), not read as a name taken. That window is a few microseconds; a library loaded into the
    // runs alone holds it open, so every run started beside another meets it. Each now takes the
    // next second's name: eight runs, four at once twice, all pass, one store each and no other file.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("slowcreate.c"), SLOWCREATE).unwrap();
    let shim = dir.path().join("slowcreate.so");
    let built = Command::new("cc").args(["-shared", "-fPIC", "-O2", "-o"]).arg(&shim).arg(dir.path().join("slowcreate.c")).arg("-ldl").output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let at = veredas_portal::serve::store_now_ms() - 1_000;
    std::fs::write(dir.path().join("plant.log"), stamped(at, "10.0")).unwrap();
    let (from, to) = (veredas_comissionador::eval::time_text(at - 1_000), veredas_comissionador::eval::time_text(at + 500));
    let base = log_project("file = \"plant.log\"");
    std::fs::write(dir.path().join("per.toml"), base.replacen("[session]\n", "[session]\nstore = { dir = \"stores\" }\n", 1)).unwrap();
    std::fs::write(dir.path().join("t.test"), test_of("  step a stop pass\n")).unwrap();
    for _ in 0..2 {
        let together: Vec<_> = (0..4)
            .map(|_| {
                command(dir.path())
                    .env("LD_PRELOAD", &shim)
                    .args(["replay", "t.test", "--project", "per.toml", "--from", &from, "--to", &to])
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .unwrap()
            })
            .collect();
        for child in together {
            let (code, stdout, stderr) = out(&child.wait_with_output().unwrap());
            assert_eq!(code, 0, "{stdout:?} {stderr:?}");
        }
    }
    assert!((1..=8).all(|n| dir.path().join(format!("runs/t/{n:04}/report.toml")).exists()));
    let mut stores: Vec<(String, u64)> = std::fs::read_dir(dir.path().join("stores"))
        .unwrap()
        .map(|e| e.unwrap())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.metadata().unwrap().len()))
        .collect();
    stores.sort();
    assert!(stores.len() == 8 && stores.iter().all(|(name, len)| name.ends_with(".duckdb") && *len > 0), "{stores:?}");
}

#[test]
#[cfg(unix)]
fn a_store_the_drive_refuses_is_told_at_once_by_its_own_cause() {
    // Refute round 14: every refusal of the store was retried, and an open the drive refused left
    // its file behind each time, so a store the project names outright was then refused for the
    // file its own first try left, the drive's refusal never told, and a store per session left ten
    // files. A refusal that is not a name taken is now told at once: a file size limit stands in for
    // a full drive.
    let dir = tempfile::tempdir().unwrap();
    let at = veredas_portal::serve::store_now_ms() - 1_000;
    std::fs::write(dir.path().join("plant.log"), stamped(at, "10.0")).unwrap();
    let (from, to) = (veredas_comissionador::eval::time_text(at - 1_000), veredas_comissionador::eval::time_text(at + 500));
    let base = log_project("file = \"plant.log\"");
    std::fs::write(dir.path().join("fixed.toml"), base.replacen("[session]\n", "[session]\nstore = { disk = \"one.duckdb\" }\n", 1)).unwrap();
    std::fs::write(dir.path().join("per.toml"), base.replacen("[session]\n", "[session]\nstore = { dir = \"stores\" }\n", 1)).unwrap();
    std::fs::write(dir.path().join("t.test"), test_of("  step a stop pass\n")).unwrap();
    let limited = |project: &str| {
        let line = format!("trap '' XFSZ; ulimit -f 8; exec '{}' replay t.test --project {project} --from '{from}' --to '{to}'", env!("CARGO_BIN_EXE_veredas-comissionador"));
        out(&Command::new("sh").current_dir(dir.path()).env("HOME", dir.path()).args(["-c", &line]).output().unwrap())
    };
    let (code, stdout, stderr) = limited("fixed.toml");
    assert_eq!((code, stdout.len(), stderr.len()), (4, 0, 1), "{stderr:?}");
    assert!(stderr[0].starts_with("fixed.toml: the session did not start: the store: ") && !stderr[0].contains("already stands there"), "{stderr:?}");
    let (code, _, stderr) = limited("per.toml");
    assert_eq!(code, 4, "{stderr:?}");
    assert!(std::fs::read_dir(dir.path().join("stores")).map(|d| d.count()).unwrap_or(0) <= 2, "one try, its leftovers at most");
}

#[test]
fn what_needs_no_session_is_refused_before_one_starts() {
    // Refute round 16: a run refused after its session started had made the store a project names
    // outright, so the run its refusal asked to be confirmed was refused for that file, and a project
    // that arms its own switch answered the plant during a replay. The confirmation a test that writes
    // asks for and a window that ends before it starts are refused before any session starts; a
    // replay over a project that arms itself too (docs/questions.md Q323, taken meanwhile).
    let dir = tempfile::tempdir().unwrap();
    let bench = plant(dir.path());
    let outright = |armed: bool| project_text(&bench, armed, 4).replacen("[session]\n", "[session]\nstore = { disk = \"one.duckdb\" }\n", 1);
    std::fs::write(dir.path().join("off.toml"), outright(false)).unwrap();
    std::fs::write(dir.path().join("on.toml"), project_text(&bench, true, 4)).unwrap();
    std::fs::write(dir.path().join("w.test"), test_of("  step w write plc_main.run := 1\n  step s stop pass\n")).unwrap();
    let (code, stdout, stderr) = out(&exe(dir.path(), &["run", "w.test", "--project", "off.toml"]));
    assert_eq!((code, stdout.len(), dir.path().join("one.duckdb").exists()), (4, 0, false), "{stderr:?}");
    assert!(stderr[0].ends_with("arm it for the run") && stderr[1] == "  write plc_main.run := 1", "{stderr:?}");
    let fp = stderr[0].split('`').nth(1).unwrap().to_string();
    let now = veredas_portal::serve::store_now_ms();
    let (from, to) = (veredas_comissionador::eval::time_text(now - 1_000), veredas_comissionador::eval::time_text(now - 60_000));
    let (code, _, stderr) = out(&exe(dir.path(), &["replay", "w.test", "--project", "off.toml", "--from", &from, "--to", &to]));
    assert_eq!((code, stderr.as_slice(), dir.path().join("one.duckdb").exists()), (4, ["the run is refused: the window ends before it starts".to_string()].as_slice(), false));
    let (code, _, stderr) = out(&exe(dir.path(), &["replay", "w.test", "--project", "on.toml", "--from", &to, "--to", &from]));
    assert_eq!(
        (code, stderr),
        (4, vec!["the run is refused: the project arms portal's write switch at its start (its `[session]` table), so a replay's session would answer the plant: replay over a project whose switch is off".to_string()])
    );
    // Refute round 17: a mode the test does not run in and a test written for another session, both
    // refused before the session starts, so neither makes the store.
    std::fs::write(dir.path().join("live.test"), test_of("  modes live\n  step s stop pass\n")).unwrap();
    std::fs::write(dir.path().join("other.test"), test_of("  portal another hall\n  step s stop pass\n")).unwrap();
    let (code, _, stderr) = out(&exe(dir.path(), &["replay", "live.test", "--project", "off.toml", "--from", &to, "--to", &from]));
    assert_eq!((code, stderr.as_slice(), dir.path().join("one.duckdb").exists()), (4, ["the run is refused: the test runs live, not replay".to_string()].as_slice(), false));
    let (code, _, stderr) = out(&exe(dir.path(), &["run", "other.test", "--project", "off.toml"]));
    assert_eq!((code, stderr.as_slice(), dir.path().join("one.duckdb").exists()), (4, ["the run is refused: the test is written for the portal session `another hall`, and this one is `the press hall`".to_string()].as_slice(), false));
    let (code, stdout, stderr) = out(&exe(dir.path(), &["run", "w.test", "--project", "off.toml", "--arm", &fp]));
    assert_eq!(code, 0, "{stdout:?} {stderr:?}");
}

#[test]
fn check_prints_every_function_s_signature() {
    // Refute round 13: a function file of several functions, each signature printed in its order.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("two.fn"),
        "format = \"veredas-functions\"\nversion = 1\n\nfunction A(x: int) -> (y: int) {\n  y = x\n}\n\nfunction B(s: text, n: float) -> (a: int, b: text) {\n  a = 1\n  b = s\n}\n",
    )
    .unwrap();
    let (code, stdout, stderr) = out(&exe(dir.path(), &["check", "two.fn"]));
    assert_eq!((code, stdout), (0, vec!["two.fn: 2 functions: A(x: int) -> (y: int); B(s: text, n: float) -> (a: int, b: text)".to_string()]), "{stderr:?}");
}

#[test]
fn the_folders_made_for_a_refused_run_are_removed_and_no_other() {
    let dir = tempfile::tempdir().unwrap();
    // A run folder that cannot be made, part of the way made: the part made removed.
    let long = "a".repeat(300);
    std::fs::write(dir.path().join("t.test"), test_of("  step a stop pass\n")).unwrap();
    let runs = format!("fresh/deep/{long}");
    let (code, stdout, stderr) = out(&exe(dir.path(), &["run", "t.test", "--project", "nothere.toml", "--runs", &runs]));
    assert_eq!((code, stdout.len(), dir.path().join("fresh").exists()), (4, 0, false), "{stderr:?}");
    assert!(stderr[0].starts_with(&format!("the run cannot be kept: {}", Path::new(&runs).display())), "{stderr:?}");
    // An `id` past what a folder's name takes is the file's problem, named before anything is made.
    std::fs::write(dir.path().join("long.test"), format!("{HEAD}test \"t\" {{\n  id {long}\n  step a stop pass\n}}\n")).unwrap();
    let (code, _, stderr) = out(&exe(dir.path(), &["run", "long.test", "--project", "nothere.toml", "--runs", "fresh"]));
    assert_eq!((code, stderr, dir.path().join("fresh").exists()), (1, vec!["long.test:5:6: `id` is 300 characters long: 64 at most".to_string()], false));
    // A `..` reaching a folder already there: that folder kept, only the ones the run made gone.
    std::fs::write(dir.path().join("t.test"), test_of("  step a stop pass\n")).unwrap();
    std::fs::create_dir(dir.path().join("existing")).unwrap();
    let (code, ..) = out(&exe(dir.path(), &["run", "t.test", "--project", "nothere.toml", "--runs", "new/../existing"]));
    assert_eq!(code, 4);
    assert!(dir.path().join("existing").is_dir(), "the folder already there kept");
    assert_eq!((dir.path().join("new").exists(), dir.path().join("existing/t").exists()), (false, false));
}

// ---- refute round 4 ------------------------------------------------------------------------

#[test]
fn a_stdout_nobody_reads_ends_no_run_and_an_argument_not_utf_8_is_a_wrong_command_line() {
    let dir = tempfile::tempdir().unwrap();
    let bench = plant(dir.path());
    example(dir.path());
    std::fs::write(dir.path().join("plant.log"), "").unwrap();
    std::fs::write(dir.path().join("project.toml"), project_text(&bench, true, 4)).unwrap();
    // stdout a pipe whose reader is gone: the verdict is still the exit code, the run still kept.
    let mut child = command(dir.path())
        .args(["run", "chk-012.test", "--project", "project.toml"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let o = child.wait_with_output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(dir.path().join("runs/chk-012/0001/report.toml").exists());
    // An argument that is not UTF-8.
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let name = std::ffi::OsStr::from_bytes(b"caf\xe9.test");
        let o = Command::new(env!("CARGO_BIN_EXE_veredas-comissionador")).current_dir(dir.path()).arg("check").arg(name).output().unwrap();
        let (code, _, stderr) = out(&o);
        assert_eq!((code, stderr[0].as_str()), (2, "an argument is not UTF-8: caf\u{fffd}.test"));
    }
}

//! A kept run noted and signed from the command line (contract: C-210): `note <folder> <text>` and
//! `sign <folder> --role <role> --name <name>`, for a person or with `--json` for a program, held
//! to `docs/comissionador-output.md`'s blocks.

use crate::common;

use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Output};

use common::*;
use serde_json::Value;
use veredas_comissionador::record;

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

/// The page's blocks of `veredas-record-change`: the report as it stands, then a refusal.
fn reference() -> (Value, Value) {
    let mut found: Vec<Value> = blocks("comissionador-output.md", "json").iter().map(|b| serde_json::from_str::<Value>(b).unwrap()).filter(|v| v["format"] == "veredas-record-change").collect();
    assert_eq!(found.len(), 2);
    let refused = found.pop().unwrap();
    (found.pop().unwrap(), refused)
}

/// The one object a `--json` command printed.
fn one(o: &Output) -> (i32, Value) {
    let (code, stdout, stderr) = out(o);
    assert_eq!((stdout.len(), stderr.len()), (1, 0), "{stdout:?} {stderr:?}");
    (code, serde_json::from_str(&stdout[0]).unwrap())
}

/// Three runs kept in `dir` (replays over a log read whole), of a test naming no role to sign, one
/// naming `tester` and `witness`, and one naming `tester` alone: their folders.
fn kept(dir: &Path) -> (String, String, String) {
    let t = veredas_portal::serve::store_now_ms() - 60_000;
    let at = chrono::DateTime::from_timestamp_millis(t).unwrap().naive_utc().format("%Y-%m-%d %H:%M:%S%.3f");
    std::fs::write(dir.join("plant.log"), format!("{at} temp=20.0\n")).unwrap();
    std::fs::write(
        dir.join("project.toml"),
        "format = \"veredas-project\"\nversion = 1\nname = \"the log\"\n\n[session]\nstart = { last_hours = 2 }\n\n[[log]]\nid = \"plant\"\nfile = \"plant.log\"\ntimestamp = { pattern = \"^(?P<ts>\\\\S+ \\\\S+)\", formats = [\"%Y-%m-%d %H:%M:%S%.3f\"] }\n",
    )
    .unwrap();
    std::fs::write(dir.join("t.test"), test_of("  step s stop pass\n")).unwrap();
    std::fs::write(dir.join("w.test"), format!("{HEAD}test \"w\" {{\n  id W\n  sign tester, witness\n  step s stop pass\n}}\n")).unwrap();
    std::fs::write(dir.join("o.test"), format!("{HEAD}test \"o\" {{\n  id O\n  sign tester\n  step s stop pass\n}}\n")).unwrap();
    let (from, to) = (veredas_comissionador::eval::time_text(t + 500), veredas_comissionador::eval::time_text(t + 2_000));
    for test in ["t.test", "w.test", "o.test"] {
        let (code, _, stderr) = out(&exe(dir, &["replay", test, "--project", "project.toml", "--from", &from, "--to", &to]));
        assert_eq!(code, 0, "{stderr:?}");
    }
    let folder = |id: &str| Path::new("runs").join(id).join("0001").display().to_string();
    (folder("t"), folder("w"), folder("o"))
}

#[test]
fn a_kept_run_is_noted_and_signed_and_then_frozen() {
    let dir = tempfile::tempdir().unwrap();
    let (t, w, _) = kept(dir.path());
    let (stands, refused) = reference();
    // A note, for a person: the folder, then how the report stands.
    let (code, stdout, stderr) = out(&exe(dir.path(), &["note", &t, "first look"]));
    assert_eq!((code, stdout, stderr.len()), (0, vec![format!("noted: {t}"), "unsigned".to_string()], 0));
    assert_eq!(record::read(&dir.path().join(&t)).unwrap().note, "first look");
    // For a program: the report as it stands, the page's block.
    let (code, got) = one(&exe(dir.path(), &["note", &t, "Destination 4 held full throughout.", "--json"]));
    assert_eq!(code, 0);
    let mut want = stands.clone();
    want["folder"] = Value::String(t.clone());
    want["signatures"] = serde_json::json!([]);
    want["awaiting"] = serde_json::json!([]);
    want["standing"] = Value::String("unsigned".into());
    assert_eq!(got, want);
    // Signed: frozen, a further note and signature refused, the report unchanged.
    let (code, got) = one(&exe(dir.path(), &["sign", &t, "--role", "tester", "--name", "Ana Lima", "--json"]));
    assert_eq!((code, got["standing"].as_str(), got["signatures"][0]["name"].as_str()), (0, Some("signed"), Some("Ana Lima")));
    let mut signed = stands.clone();
    signed["awaiting"] = serde_json::json!([]);
    assert_eq!(shape(&got), shape(&signed), "the page's block, no role named to await");
    let before = std::fs::read_to_string(dir.path().join(&t).join("report.toml")).unwrap();
    let (code, got) = one(&exe(dir.path(), &["note", &t, "later", "--json"]));
    let mut want = refused.clone();
    want["refused"]["reasons"] = serde_json::json!([format!("{t}: the report is signed, so it is frozen: a correction is a new run")]);
    assert_eq!((code, got), (4, want));
    let (code, got) = one(&exe(dir.path(), &["sign", &t, "--role", "witness", "--name", "Bo", "--json"]));
    assert_eq!((code, got["refused"]["kind"].as_str()), (4, Some("signed")));
    assert_eq!(std::fs::read_to_string(dir.path().join(&t).join("report.toml")).unwrap(), before, "unchanged");
    let (code, stdout, stderr) = out(&exe(dir.path(), &["note", &t, "later"]));
    assert_eq!((code, stdout.len()), (4, 0));
    assert_eq!(stderr, [format!("{t}: the report is signed, so it is frozen: a correction is a new run")]);
    // The roles a test names: each awaited, each signing once, signed once both have.
    let (code, stdout, _) = out(&exe(dir.path(), &["sign", &w, "--role", "witness", "--name", "Bo"]));
    assert_eq!((code, stdout), (0, vec![format!("signed: {w}"), "awaiting tester".to_string()]));
    let (code, got) = one(&exe(dir.path(), &["sign", &w, "--role", "witness", "--name", "Bo", "--json"]));
    assert_eq!((code, got["refused"]["kind"].as_str()), (4, Some("signed")), "a role signs once");
    let (code, got) = one(&exe(dir.path(), &["note", &w, "between", "--json"]));
    assert_eq!((code, got["refused"]["kind"].as_str()), (4, Some("signed")), "a report anyone signed is frozen to notes: {got}");
    let (code, got) = one(&exe(dir.path(), &["sign", &w, "--role", "tester", "--name", "Ana", "--json"]));
    assert_eq!((code, got["awaiting"].clone(), got["standing"].as_str()), (0, serde_json::json!([]), Some("signed")));
    assert_eq!(got["signatures"].as_array().unwrap().len(), 2);
}

/// A command run with a deadline, so a regression fails rather than hangs.
fn within(dir: &Path, args: &[&str]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_veredas-comissionador"))
        .current_dir(dir)
        .env("HOME", dir)
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() >= until {
            let _ = child.kill();
            panic!("{args:?} still running after 10 s");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    child.wait_with_output().unwrap()
}

/// A folder's names and each file's bytes.
fn as_is(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_file()).map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read(&p).unwrap())).collect()
}

#[test]
fn a_refused_change_leaves_its_folder_as_it_was_and_a_note_says_anything() {
    // C-210's refute round 1: a lock that is a pipe held `note` and `sign` for ever; a refused change
    // made `report.lock` in its folder, a run's or not; a note beginning with `--` could not be set;
    // a folder that could not be opened refused a signature after writing it.
    let dir = tempfile::tempdir().unwrap();
    let (t, w, _) = kept(dir.path());
    // A refusal makes no file: a folder with no report, a role the test does not name.
    std::fs::create_dir(dir.path().join("empty")).unwrap();
    let (code, got) = one(&within(dir.path(), &["note", "empty", "x", "--json"]));
    assert_eq!((code, got["refused"]["kind"].as_str()), (4, Some("record")));
    assert!(as_is(&dir.path().join("empty")).is_empty(), "no lock made in a folder with no report");
    let before = as_is(&dir.path().join(&w));
    let (code, got) = one(&within(dir.path(), &["sign", &w, "--role", "boss", "--name", "Ana", "--json"]));
    assert_eq!((code, got["refused"]["kind"].as_str()), (4, Some("signature")));
    assert_eq!(as_is(&dir.path().join(&w)), before, "the run's folder as it was");
    // Two roles awaited, in the test's order, separated by `, `.
    let (code, got) = one(&within(dir.path(), &["note", &w, "", "--json"]));
    assert_eq!((code, got["awaiting"].clone(), got["standing"].as_str()), (0, serde_json::json!(["tester", "witness"]), Some("awaiting tester, witness")));
    // A lock that is a pipe: refused at once, `record`, the report unchanged.
    let report = std::fs::read(dir.path().join(&t).join("report.toml")).unwrap();
    let _ = std::fs::remove_file(dir.path().join(&t).join("report.lock"));
    assert!(Command::new("mkfifo").arg(dir.path().join(&t).join("report.lock")).status().unwrap().success());
    for args in [vec!["note", t.as_str(), "x", "--json"], vec!["sign", t.as_str(), "--role", "tester", "--name", "Ana", "--json"]] {
        let (code, got) = one(&within(dir.path(), &args));
        assert_eq!((code, got["refused"]["kind"].as_str()), (4, Some("record")), "{args:?}: {got}");
    }
    assert_eq!(std::fs::read(dir.path().join(&t).join("report.toml")).unwrap(), report);
    std::fs::remove_file(dir.path().join(&t).join("report.lock")).unwrap();
    // A note says anything: after `--` one beginning with `--`, and quotes, line ends, a byte-order
    // mark's character and letters past ASCII, each read back as given.
    for text in ["-- see the log", "--json", "a \"quoted\" 'one'\nsecond line\r\nthird", "\u{feff}ü\u{2028}é", ""] {
        let (code, got) = one(&within(dir.path(), &["note", &t, "--json", "--", text]));
        assert_eq!((code, got["note"].as_str()), (0, Some(text)), "{text:?}");
        assert_eq!(record::read(&dir.path().join(&t)).unwrap().note, text);
    }
    // A folder that cannot be opened: refused before the report changes.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let folder = dir.path().join(&t);
        let report = std::fs::read(folder.join("report.toml")).unwrap();
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o300)).unwrap();
        let o = within(dir.path(), &["sign", &t, "--role", "tester", "--name", "Ana", "--json"]);
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
        let (code, got) = one(&o);
        assert_eq!((code, got["refused"]["kind"].as_str()), (4, Some("record")), "{got}");
        assert_eq!(std::fs::read(folder.join("report.toml")).unwrap(), report, "nothing written");
    }
    // Round 2: the report's staging name holding a pipe, a folder or a link: refused `record` at once,
    // never opened nor followed, the report as it was and nothing left but the lock; a drive that
    // refuses the write (a file size limit of 0): the report as it was, no staging file left.
    #[cfg(unix)]
    {
        let folder = dir.path().join(&t);
        let part = folder.join("report.toml.part");
        let outside = dir.path().join("outside.txt");
        std::fs::write(&outside, "kept").unwrap();
        for (what, plant) in [
            ("a pipe", Box::new(|p: &Path| assert!(Command::new("mkfifo").arg(p).status().unwrap().success())) as Box<dyn Fn(&Path)>),
            ("a folder", Box::new(|p: &Path| std::fs::create_dir(p).unwrap())),
            ("a link", Box::new(|p: &Path| std::os::unix::fs::symlink(&outside, p).unwrap())),
        ] {
            plant(&part);
            let report = std::fs::read(folder.join("report.toml")).unwrap();
            let (code, got) = one(&within(dir.path(), &["note", &t, "staged", "--json"]));
            assert_eq!((code, got["refused"]["kind"].as_str()), (4, Some("record")), "{what}: {got}");
            assert_eq!(std::fs::read(folder.join("report.toml")).unwrap(), report, "{what}");
            assert!(!folder.join("report.toml").is_symlink() && std::fs::read_to_string(&outside).unwrap() == "kept", "{what}: nothing followed");
            if std::fs::symlink_metadata(&part).unwrap().is_dir() {
                std::fs::remove_dir(&part).unwrap();
            } else {
                std::fs::remove_file(&part).unwrap();
            }
        }
        let report = std::fs::read(folder.join("report.toml")).unwrap();
        let line = format!("trap '' XFSZ; ulimit -f 0; exec '{}' note '{t}' 'a note' --json", env!("CARGO_BIN_EXE_veredas-comissionador"));
        let o = Command::new("sh").current_dir(dir.path()).env("HOME", dir.path()).args(["-c", &line]).output().unwrap();
        let (code, got) = one(&o);
        assert_eq!((code, got["refused"]["kind"].as_str()), (4, Some("record")), "{got}");
        assert_eq!(std::fs::read(folder.join("report.toml")).unwrap(), report);
        assert!(!part.exists(), "no staging file left");
        // A staging file an earlier change left, cut short: let go, the change made.
        std::fs::write(&part, "half a report").unwrap();
        let (code, got) = one(&within(dir.path(), &["note", &t, "after a cut", "--json"]));
        assert_eq!((code, got["note"].as_str()), (0, Some("after a cut")));
        assert!(!part.exists());
    }
    // The signatures' values: each role and name, a moment of the report's form, in the order made.
    let (code, _) = one(&within(dir.path(), &["sign", &w, "--role", "witness", "--name", "Bo Ek", "--json"]));
    assert_eq!(code, 0);
    let (code, got) = one(&within(dir.path(), &["sign", &w, "--role", "tester", "--name", "Ana Lima", "--json"]));
    assert_eq!(code, 0);
    let signatures = got["signatures"].as_array().unwrap();
    assert_eq!(signatures.iter().map(|g| (g["role"].as_str().unwrap(), g["name"].as_str().unwrap())).collect::<Vec<_>>(), [("witness", "Bo Ek"), ("tester", "Ana Lima")]);
    for g in signatures {
        let at = g["at"].as_str().unwrap();
        assert!(chrono::NaiveDateTime::parse_from_str(at, "%Y-%m-%d %H:%M:%S%.3f").is_ok() && at.len() == 23, "{at}");
    }
    assert!(signatures[0]["at"].as_str() <= signatures[1]["at"].as_str());
}

#[test]
fn a_signature_or_a_folder_the_record_refuses_and_a_wrong_command_line() {
    let dir = tempfile::tempdir().unwrap();
    let (t, w, o) = kept(dir.path());
    // A role that is none, a role the test does not name (round 1: `witness` on a test naming
    // `tester` alone), a name with no letter: `signature`, the folder as it was.
    for (folder, role, name) in [(&t, "boss", "Ana"), (&w, "tester", "--"), (&t, "tester", "..."), (&o, "witness", "Bo")] {
        let before = as_is(&dir.path().join(folder));
        let o = exe(dir.path(), &["sign", folder, "--role", role, "--name", name, "--json"]);
        if name == "--" {
            assert_eq!(o.status.code(), Some(2), "a value that looks like an option");
            continue;
        }
        let (code, got) = one(&o);
        assert_eq!((code, got["refused"]["kind"].as_str()), (4, Some("signature")), "{got}");
        assert_eq!(as_is(&dir.path().join(folder)), before, "{folder}: as it was");
    }
    // A folder that holds no report: `record`.
    std::fs::create_dir(dir.path().join("empty")).unwrap();
    let (code, got) = one(&exe(dir.path(), &["note", "empty", "x", "--json"]));
    assert_eq!((code, got["refused"]["kind"].as_str()), (4, Some("record")), "{got}");
    // A report that is a pipe: refused at once (`record`), never held waiting for a writer.
    #[cfg(unix)]
    {
        std::fs::create_dir(dir.path().join("piped")).unwrap();
        assert!(Command::new("mkfifo").arg(dir.path().join("piped/report.toml")).status().unwrap().success());
        let mut child = Command::new(env!("CARGO_BIN_EXE_veredas-comissionador"))
            .current_dir(dir.path())
            .env("HOME", dir.path())
            .args(["note", "piped", "x", "--json"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while child.try_wait().unwrap().is_none() {
            if std::time::Instant::now() >= until {
                let _ = child.kill();
                panic!("a report that is a pipe still read after 10 s");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let (code, got) = one(&child.wait_with_output().unwrap());
        assert_eq!((code, got["refused"]["kind"].as_str()), (4, Some("record")), "{got}");
        assert!(got["refused"]["reasons"][0].as_str().unwrap().ends_with("not a file (a folder, a pipe or a device)"), "{got}");
    }
    // Wrong command lines: the usage on standard error, nothing on standard output, nothing changed.
    for args in [
        vec!["note"],
        vec!["note", &t],
        vec!["note", &t, "a", "b"],
        vec!["note", &t, "a", "--json", "--json"],
        vec!["note", &t, "a", "--role", "tester"],
        vec!["sign", &t, "--role", "tester"],
        vec!["sign", &t, "--name", "Ana"],
        vec!["sign", &t, "--role", "tester", "--role", "tester", "--name", "Ana"],
        vec!["sign", &t, "--role", "tester", "--name", "Ana", "extra"],
    ] {
        let (code, stdout, stderr) = out(&exe(dir.path(), &args));
        assert_eq!((code, stdout.len()), (2, 0), "{args:?}");
        assert!(stderr[0].starts_with("usage: "), "{args:?}: {stderr:?}");
    }
    let r = record::read(&dir.path().join(&t)).unwrap();
    assert_eq!((r.note.as_str(), r.signatures.len()), ("", 0));
}

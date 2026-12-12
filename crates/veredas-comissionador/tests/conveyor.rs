//! The tester's conveyor (contract: C-206): `docs/comissionador-conveyor.md`'s bench, project,
//! test and function file written into a folder as the page gives them, the bench started on its
//! block, the test run with the executable as a tester runs it: refused with its gated writes and
//! their fingerprint, confirmed by it and passed, kept; its window replayed with the executable
//! refused, as the page says.

use crate::common;

use std::path::Path;
use std::process::{Command, Output};

use common::*;
use veredas_comissionador::record;

fn exe(dir: &Path, args: &[&str]) -> Output {
    // Its home the test's folder: the portal instance it starts is that folder's, never the user's.
    Command::new(env!("CARGO_BIN_EXE_veredas-comissionador")).current_dir(dir).env("HOME", dir).args(args).output().unwrap()
}

/// No portal instance of `dir`'s home runs any longer (its rendezvous gone).
fn settled(dir: &Path) {
    let folder = dir.join(".local/state/veredas/portal");
    let none = || std::fs::read_dir(&folder).map(|d| d.filter_map(Result::ok).all(|e| e.path().extension().is_none_or(|x| x != "toml"))).unwrap_or(true);
    assert!(wait(std::time::Duration::from_secs(15), none), "an instance of {} still runs", dir.display());
}

/// The port of an endpoint url, `opc.tcp://127.0.0.1:<port>/`.
fn port_of(url: &str) -> u16 {
    url.trim_end_matches('/').rsplit(':').next().unwrap().parse().unwrap()
}

fn out(o: &Output) -> (i32, Vec<String>, Vec<String>) {
    let lines = |b: &[u8]| String::from_utf8_lossy(b).lines().map(str::to_string).collect::<Vec<_>>();
    (o.status.code().unwrap_or(-1), lines(&o.stdout), lines(&o.stderr))
}

#[test]
fn the_tester_s_conveyor_runs_as_its_page_says() {
    let dir = tempfile::tempdir().unwrap();
    let toml = blocks("comissionador-conveyor.md", "toml");
    let (test, function) = (blocks("comissionador-conveyor.md", "test").remove(0), blocks("comissionador-conveyor.md", "function").remove(0));
    // The page's port, 4856, is the kernel's choice here, so suites side by side never meet: the
    // bench binds a free one itself and the project is written for the port it got. With no bench
    // the project names a port the test holds and nothing answers on: a port picked free and let
    // go was another test's OPC UA server's once, under the whole suite, and the run with no bench
    // met that server (`BadNodeIdUnknown` for `cmd`, core's gate, 2026-12-10).
    let bench_text = toml[0].replace("port = 4856", "port = 0");
    let at_port = |port: u16| toml[1].replace("127.0.0.1:4856", &format!("127.0.0.1:{port}"));
    let nobody = Closer::anywhere();
    assert!(std::net::TcpListener::bind(("127.0.0.1", nobody.port)).is_err(), "no other server can take the port with no bench");
    let project = at_port(nobody.port);
    assert!(bench_text != toml[0] && project != toml[1], "the page names port 4856 in both");
    // Refute round 1: the page's numbers about the plant are its bench block's, and the bench is a
    // file of its own beside the project, writing its logs under `logs/` beside it.
    let prose = doc("comissionador-conveyor.md").split_whitespace().collect::<Vec<_>>().join(" ");
    for said in ["the trunk runs within 300 ms and a parcel breaks the scanner's barrier at 800 ms for 200 ms", "a line every 200 ms each", "Saved as `bench.toml`"] {
        assert!(prose.contains(said), "the page no longer says: {said}");
    }
    // Refute round 2: held by the bench's own reading of its block, so a line commented out, a
    // second reaction for one tag or a third log cannot stand beside the page's numbers.
    let spec = veredas_maquinar::bench::load(&toml[0], dir.path()).unwrap();
    let (_, line) = spec.servers.iter().find(|(name, _)| name == "transporte").unwrap();
    let mut started: Vec<(String, Vec<(u64, String)>)> = line
        .reactions
        .iter()
        .filter(|r| r.on_write == "cmd" && r.equals.as_deref() == Some("1"))
        .map(|r| (r.tag.clone().unwrap_or_default(), r.then.iter().map(|s| (s.after_ms, s.set.clone())).collect()))
        .collect();
    started.sort();
    let at = |ms: u64, set: &str| (ms, set.to_string());
    assert_eq!(
        started,
        [
            ("pe_scan".to_string(), vec![at(800, "true"), at(1000, "false")]),
            ("state".to_string(), vec![at(100, "1")]),
            ("t1_running".to_string(), vec![at(100, "true")]),
            ("t2_running".to_string(), vec![at(200, "true")]),
            ("t3_running".to_string(), vec![at(300, "true")]),
        ],
        "the bench block no longer does what the page says"
    );
    assert_eq!(spec.emitters.iter().map(|e| (e.name.as_str(), e.interval_ms)).collect::<Vec<_>>(), [("scanner", 200), ("outfeed", 200)], "both logs a line every 200 ms");
    std::fs::write(dir.path().join("bench.toml"), &bench_text).unwrap();
    std::fs::write(dir.path().join("project.toml"), &project).unwrap();
    std::fs::write(dir.path().join("conveyor.test"), &test).unwrap();
    std::fs::create_dir(dir.path().join("functions")).unwrap();
    std::fs::write(dir.path().join("functions/conveyor.fn"), &function).unwrap();
    // Refute round 4: with no bench, the first run is refused at once all the same, and the
    // confirmed run waits for the controller, then is aborted at `start`, not connected, and kept.
    let begun = std::time::Instant::now();
    let (code, stdout, stderr) = out(&exe(dir.path(), &["run", "conveyor.test", "--project", "project.toml", "--runs", "nobench"]));
    assert_eq!((code, stdout.len()), (4, 0), "{stderr:?}");
    assert!(begun.elapsed() < std::time::Duration::from_secs(20), "refused at once, not after the wait for the controller");
    let fp = stderr[0].split('`').nth(1).unwrap().to_string();
    let (code, stdout, stderr) = out(&exe(dir.path(), &["run", "conveyor.test", "--project", "project.toml", "--runs", "nobench", "--arm", &fp]));
    assert_eq!((code, stdout.len()), (3, 4), "{stdout:?} {stderr:?}");
    assert!(stdout[1].starts_with("start #1 error: transporte.cmd := 1: ") && stdout[1].contains("not connected"), "{stdout:?}");
    assert!(stdout[2].starts_with("aborted at start: "), "{stdout:?}");
    assert_eq!(stdout[3], format!("kept: {}", Path::new("nobench/cnv-001/0001").display()));
    settled(dir.path());
    let bench = veredas_maquinar::bench::Bench::start(veredas_maquinar::bench::load_file(&dir.path().join("bench.toml")).unwrap()).unwrap();
    // The project written again for the port the bench got.
    let transporte = bench.server("transporte").unwrap();
    let project = at_port(port_of(&transporte.endpoint_url));
    std::fs::write(dir.path().join("project.toml"), &project).unwrap();
    // The page's node ids are the bench's own.
    for id in ["cmd", "state", "t1_running", "t2_running", "t3_running", "pe_scan"] {
        assert!(project.contains(&format!("node_id = \"{}\"", transporte.node_id_str(id))), "{id}: {}", transporte.node_id_str(id));
    }
    // Refused, nothing sent: the three writes of the command listed with their fingerprint.
    let (code, stdout, stderr) = out(&exe(dir.path(), &["run", "conveyor.test", "--project", "project.toml"]));
    assert_eq!((code, stdout.len()), (4, 0), "{stderr:?}");
    let fp = stderr[0].split('`').nth(1).unwrap().to_string();
    assert_eq!(
        stderr,
        [
            format!("the run is refused: the test writes, and portal's write switch is off: its 3 gated writes, confirmed as `{fp}`, arm it for the run"),
            "  write transporte.cmd := 1".to_string(),
            "  write transporte.cmd := 0".to_string(),
            "  write transporte.cmd := 0".to_string(),
        ]
    );
    assert_eq!(transporte.get("cmd").map(|v| format!("{v:?}")), Some("Int32(0)".to_string()), "nothing written");
    // Confirmed by it: every step printed as it ends and passed, the conveyor running and a parcel at
    // the scanner's barrier each met, passed at `summary`, 20 parcels counted, the switch off again,
    // kept.
    let (code, mut stdout, stderr) = out(&exe(dir.path(), &["run", "conveyor.test", "--project", "project.toml", "--arm", &fp]));
    assert_eq!((code, stdout.len()), (0, 11), "{stdout:?} {stderr:?}");
    // The portal instance the run started for the project, which it joined (C-207), first.
    let joined = stdout.remove(0);
    assert!(joined.starts_with("portal instance ") && joined.ends_with(" (started by this run), joined as `comissionador`"), "{joined}");
    for (line, step) in stdout.iter().zip(["start", "running", "scanned", "out", "enough", "off", "stopped", "summary"]) {
        assert!(line.starts_with(&format!("{step} #1 pass: ")), "{stdout:?}");
    }
    assert!(stdout[1].starts_with("running #1 pass: transporte.state == 1 and transporte.t1_running == 1 and transporte.t2_running == 1 and transporte.t3_running == 1 held after "), "{stdout:?}");
    assert!(stdout[2].starts_with("scanned #1 pass: transporte.pe_scan == 1 held after "), "{stdout:?}");
    assert!(stdout[6].starts_with("stopped #1 pass: transporte.state == 0 held after "), "{stdout:?}");
    assert_eq!(stdout[8], "passed at summary: `summary` passed the run", "{stdout:?}");
    assert_eq!(stdout[9], format!("kept: {}", Path::new("runs/cnv-001/0001").display()));
    let report = record::read(&dir.path().join("runs/cnv-001/0001")).unwrap();
    assert_eq!((report.run.verdict.as_str(), report.reported[0].text.as_str()), ("passed", "counted = 20"));
    assert!(report.evidence.iter().any(|e| e.table == "transporte") && report.evidence.iter().any(|e| e.table == "outs"), "{:?}", report.evidence);
    // The parcel at the barrier is in the evidence the run kept.
    let csv = std::fs::read_to_string(dir.path().join("runs/cnv-001/0001/evidence/transporte.csv")).unwrap();
    let mut rows = csv.lines().map(|l| l.split(',').map(str::to_string).collect::<Vec<_>>());
    let head = rows.next().unwrap();
    let at = head.iter().position(|c| c == "pe_scan").unwrap();
    assert!(rows.any(|r| r.get(at).map(String::as_str) == Some("1")), "no row of `transporte` with `pe_scan` 1: {csv}");
    assert_eq!(transporte.get("cmd").map(|v| format!("{v:?}")), Some("Int32(0)".to_string()), "the conveyor stopped");
    // Its window replayed with the executable: refused, the controller's tags and the outfeed's table
    // held from the new session's start, as the page says.
    let (from, to) = (report.run.from.clone(), report.run.to.clone());
    let (code, _, stderr) = out(&exe(dir.path(), &["replay", "conveyor.test", "--project", "project.toml", "--from", &from, "--to", &to, "--runs", "replays"]));
    assert_eq!(code, 4, "{stderr:?}");
    assert!(stderr[0].starts_with(&format!("the run is refused: the window opens at {from}, before the session's store holds `transporte.")), "{stderr:?}");
    assert!(stderr[0].contains(&format!("; the window opens at {from}, before the session's store holds `outs`, from ")), "{stderr:?}");
}

/// Something other than the bench answering on the project's port and holding none of the page's
/// nodes: another program's server, or a plant's whose program is not loaded yet. Portal reaches
/// it, and the confirmed run's first write is sent and refused there: aborted at `start` with
/// that server's own answer, `BadNodeIdUnknown`, and kept, the write recorded sent and refused.
/// Nothing waits the server out or sends the write again: a gated write goes once, and the
/// tester reads whose answer it was. The server's own tag is as it was.
#[test]
fn a_server_without_the_page_s_nodes_answers_the_run_with_its_own_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let toml = blocks("comissionador-conveyor.md", "toml");
    let (test, function) = (blocks("comissionador-conveyor.md", "test").remove(0), blocks("comissionador-conveyor.md", "function").remove(0));
    let text = "format = \"veredas-bench\"\nversion = 1\nseed = 3\n\n[[opc]]\nname = \"other\"\nport = 0\ntags = [ { id = \"speed\", type = \"int\", value = \"7\", access = \"read-write\" } ]\n";
    let other = veredas_maquinar::bench::Bench::start(veredas_maquinar::bench::load(text, dir.path()).unwrap()).unwrap();
    let server = other.server("other").unwrap();
    let project = toml[1].replace("127.0.0.1:4856", &format!("127.0.0.1:{}", port_of(&server.endpoint_url)));
    std::fs::write(dir.path().join("project.toml"), &project).unwrap();
    std::fs::write(dir.path().join("conveyor.test"), &test).unwrap();
    std::fs::create_dir(dir.path().join("functions")).unwrap();
    std::fs::write(dir.path().join("functions/conveyor.fn"), &function).unwrap();
    let (code, stdout, stderr) = out(&exe(dir.path(), &["run", "conveyor.test", "--project", "project.toml"]));
    assert_eq!((code, stdout.len()), (4, 0), "{stderr:?}");
    let fp = stderr[0].split('`').nth(1).unwrap().to_string();
    let (code, stdout, stderr) = out(&exe(dir.path(), &["run", "conveyor.test", "--project", "project.toml", "--arm", &fp]));
    assert_eq!((code, stdout.len()), (3, 4), "{stdout:?} {stderr:?}");
    assert!(stdout[0].starts_with("portal instance ") && stdout[0].ends_with(" (started by this run), joined as `comissionador`"), "{stdout:?}");
    assert_eq!(stdout[1], "start #1 error: transporte.cmd := 1: the plant answered BadNodeIdUnknown");
    assert_eq!(stdout[2], "aborted at start: `start`: transporte.cmd := 1: the plant answered BadNodeIdUnknown");
    assert_eq!(stdout[3], format!("kept: {}", Path::new("runs/cnv-001/0001").display()));
    let report = record::read(&dir.path().join("runs/cnv-001/0001")).unwrap();
    assert_eq!(report.run.verdict, "aborted");
    let writes = report.writes.iter().map(|w| (w.step.as_str(), w.text.as_str(), w.sent, w.ok, w.answer.as_str())).collect::<Vec<_>>();
    assert_eq!(writes, [("start", "transporte.cmd := 1", true, false, "the plant answered BadNodeIdUnknown")]);
    assert_eq!(server.get("speed").map(|v| format!("{v:?}")), Some("Int32(7)".to_string()), "the server's own tag as it was");
    settled(dir.path());
}

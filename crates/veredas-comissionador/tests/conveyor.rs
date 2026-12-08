//! The tester's conveyor (contract: C-206): `docs/comissionador-conveyor.md`'s bench, project,
//! test and function file written into a folder as the page gives them, the bench started on its
//! block, the test run with the executable as a tester runs it: refused with its gated writes and
//! their fingerprint, confirmed by it and passed, kept; its window replayed with the executable
//! refused, as the page says.

mod common;

use std::path::Path;
use std::process::{Command, Output};

use common::*;
use veredas_comissionador::record;

fn exe(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_veredas-comissionador")).current_dir(dir).args(args).output().unwrap()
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
    // The page's port, 4856, a free one here, so suites side by side never meet.
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let bench_text = toml[0].replace("port = 4856", &format!("port = {port}"));
    let project = toml[1].replace("127.0.0.1:4856", &format!("127.0.0.1:{port}"));
    assert!(bench_text != toml[0] && project != toml[1], "the page names port 4856 in both");
    let bench = veredas_maquinar::bench::Bench::start(veredas_maquinar::bench::load(&bench_text, dir.path()).unwrap()).unwrap();
    // The page's node ids are the bench's own.
    let transporte = bench.server("transporte").unwrap();
    for id in ["cmd", "state", "t1_running", "t2_running", "t3_running", "pe_scan"] {
        assert!(project.contains(&format!("node_id = \"{}\"", transporte.node_id_str(id))), "{id}: {}", transporte.node_id_str(id));
    }
    std::fs::write(dir.path().join("project.toml"), &project).unwrap();
    std::fs::write(dir.path().join("conveyor.test"), &test).unwrap();
    std::fs::create_dir(dir.path().join("functions")).unwrap();
    std::fs::write(dir.path().join("functions/conveyor.fn"), &function).unwrap();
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
    // Confirmed by it: passed at `summary`, 20 parcels counted, the switch off again, kept.
    let (code, stdout, stderr) = out(&exe(dir.path(), &["run", "conveyor.test", "--project", "project.toml", "--arm", &fp]));
    assert_eq!(code, 0, "{stdout:?} {stderr:?}");
    assert_eq!(stdout[stdout.len() - 2], "passed at summary: `summary` passed the run", "{stdout:?}");
    assert_eq!(stdout[stdout.len() - 1], format!("kept: {}", Path::new("runs/cnv-001/0001").display()));
    let report = record::read(&dir.path().join("runs/cnv-001/0001")).unwrap();
    assert_eq!((report.run.verdict.as_str(), report.reported[0].text.as_str()), ("passed", "counted = 20"));
    assert!(report.evidence.iter().any(|e| e.table == "transporte") && report.evidence.iter().any(|e| e.table == "outs"), "{:?}", report.evidence);
    assert_eq!(transporte.get("cmd").map(|v| format!("{v:?}")), Some("Int32(0)".to_string()), "the conveyor stopped");
    // Its window replayed with the executable: refused, the controller's tags held from the new
    // session's start, as the page says.
    let (from, to) = (report.run.from.clone(), report.run.to.clone());
    let (code, _, stderr) = out(&exe(dir.path(), &["replay", "conveyor.test", "--project", "project.toml", "--from", &from, "--to", &to, "--runs", "replays"]));
    assert_eq!(code, 4, "{stderr:?}");
    assert!(stderr[0].starts_with(&format!("the run is refused: the window opens at {from}, before the session's store holds `transporte.")), "{stderr:?}");
}

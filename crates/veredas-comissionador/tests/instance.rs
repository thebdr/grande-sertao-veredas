//! A live run through the project's shared portal instance (contract: C-207): the run joins the
//! instance that runs for its project on the host, or starts it from portal's executable beside its
//! own, as the member `comissionador`; it reads and writes through it, holds the instance's switch
//! for its confirmed writes and releases it, and leaves at its end. Another member here is the test
//! itself, through portal's client, as Oficina's window joins (C-254).

mod common;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use common::*;
use veredas_maquinar::bench::Bench;
use veredas_portal::peer::PeerInstance;
use veredas_portal::shared::{self, Joined, OpenOptions};

/// Portal's executable, built beside comissionador's as a release ships them.
fn portal_exe() -> PathBuf {
    let portal = Path::new(env!("CARGO_BIN_EXE_veredas-comissionador")).with_file_name("veredas-portal");
    assert!(portal.is_file(), "portal's executable is not built beside comissionador's ({}): cargo build -p veredas-portal --bin veredas-portal", portal.display());
    portal
}

/// The folder of instances portal keeps under `home`, as it finds it for a user of that home.
fn instances(home: &Path) -> PathBuf {
    home.join(".local").join("state").join("veredas").join("portal")
}

/// The executable in `dir`, its home `home`: the instances it finds or starts are that home's.
fn command(dir: &Path, home: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_veredas-comissionador"));
    c.current_dir(dir).env("HOME", home).args(args);
    c
}

fn out(o: &Output) -> (i32, Vec<String>, Vec<String>) {
    let lines = |b: &[u8]| String::from_utf8_lossy(b).lines().map(str::to_string).collect::<Vec<_>>();
    (o.status.code().unwrap_or(-1), lines(&o.stdout), lines(&o.stderr))
}

/// A run spawned, killed when the test drops it.
struct Running(Option<Child>);

impl Running {
    fn start(dir: &Path, home: &Path, args: &[&str]) -> Running {
        Running(Some(command(dir, home, args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()))
    }

    /// Its exit within `within`, with its output.
    fn finish(mut self, within: Duration) -> (i32, Vec<String>, Vec<String>) {
        let mut child = self.0.take().unwrap();
        let until = Instant::now() + within;
        while child.try_wait().unwrap().is_none() {
            if Instant::now() >= until {
                let _ = child.kill();
                panic!("the run did not end within {within:?}");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        out(&child.wait_with_output().unwrap())
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(c) = &mut self.0 {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Another member of the project's instance: the test, through portal's client.
struct Member {
    runtime: tokio::runtime::Runtime,
    joined: Option<Joined>,
}

impl Member {
    fn join(project: &Path, home: &Path, name: &str, join_edited: bool) -> Member {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let mut opts = OpenOptions::new(name);
        opts.dir = Some(instances(home));
        opts.join_edited = join_edited;
        let joined = runtime.block_on(shared::open(project, &portal_exe(), &opts)).unwrap();
        Member { runtime, joined: Some(joined) }
    }

    fn instance(&self) -> PeerInstance {
        let j = self.joined.as_ref().unwrap();
        self.runtime.block_on(j.client.instance()).unwrap()
    }

    fn arm(&self, armed: bool) {
        let j = self.joined.as_ref().unwrap();
        self.runtime.block_on(j.client.arm(j.membership.id(), armed)).unwrap();
    }

    /// Leaving, and the instance stopped once it was the last member: its rendezvous gone.
    fn leave(mut self, home: &Path) {
        drop(self.joined.take());
        assert!(wait(Duration::from_secs(15), || no_instance(home)), "the instance did not stop after its last member left");
    }
}

/// The stores in `dir`'s folder of stores (their logs beside them left out).
fn stores(dir: &Path) -> usize {
    std::fs::read_dir(dir.join("stores")).map(|d| d.filter_map(Result::ok).filter(|e| e.path().extension().is_some_and(|x| x == "duckdb")).count()).unwrap_or(0)
}

/// No instance's rendezvous in `home`'s folder: none runs.
fn no_instance(home: &Path) -> bool {
    std::fs::read_dir(instances(home)).map(|d| d.filter_map(Result::ok).all(|e| e.path().extension().is_none_or(|x| x != "toml"))).unwrap_or(true)
}

/// The members of `i` by name, and the names holding its switch.
fn members(i: &PeerInstance) -> (Vec<String>, Vec<String>) {
    let mut names: Vec<String> = i.members.iter().map(|m| m.name.clone()).collect();
    let mut holding: Vec<String> = i.members.iter().filter(|m| m.holds_arm).map(|m| m.name.clone()).collect();
    names.sort();
    holding.sort();
    (names, holding)
}

/// A test that writes `plc_main.run`, waits for the bench's reaction, and holds on a while.
const WRITES: &str = "  step w write plc_main.run := 1\n  step up wait plc_main.speed >= 2 timeout 10s\n  step hold wait plc_main.level > 5 timeout 3s\n    on timeout -> stop pass\n";

/// The bench, a project of it whose switch is off and whose store is a file per session, and the
/// writing test, in `dir`.
fn setup(dir: &Path) -> Bench {
    let bench = plant(dir);
    std::fs::write(dir.join("plant.log"), "").unwrap();
    let project = project_text(&bench, false, 4).replacen("[session]\n", "[session]\nstore = { dir = \"stores\" }\n", 1);
    std::fs::write(dir.join("project.toml"), project).unwrap();
    std::fs::write(dir.join("w.test"), test_of(WRITES)).unwrap();
    bench
}

/// The fingerprint a refused run of `test` names for its confirmation.
fn fingerprint(dir: &Path, home: &Path, test: &str) -> String {
    let (code, _, stderr) = out(&command(dir, home, &["run", test, "--project", "project.toml"]).output().unwrap());
    assert_eq!(code, 4, "{stderr:?}");
    stderr[0].split('`').nth(1).unwrap().to_string()
}

#[test]
fn a_run_is_a_member_beside_another_its_hold_seen_while_it_runs_and_gone_after() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let bench = setup(dir.path());
    let other = Member::join(&dir.path().join("project.toml"), &home, "oficina", false);
    let pid = other.instance().pid;
    // A run that writes asks for its confirmation before it joins anything, whatever another member
    // holds: the project's switch is off.
    let fp = fingerprint(dir.path(), &home, "w.test");
    assert_eq!(members(&other.instance()), (vec!["oficina".to_string()], vec![]));
    let run = Running::start(dir.path(), &home, &["run", "w.test", "--project", "project.toml", "--arm", &fp]);
    // While it runs: two members of one instance, the run's hold on its switch, and one session's
    // connection at the bench's machine.
    let mut seen = false;
    if !wait(Duration::from_secs(20), || {
        let i = other.instance();
        if members(&i) == (vec!["comissionador".to_string(), "oficina".to_string()], vec!["comissionador".to_string()]) && i.writes_armed && !i.base_armed {
            seen = true;
        }
        seen
    }) {
        panic!("never seen: {:?} {:?}", other.instance(), run.finish(Duration::from_secs(30)));
    }
    assert_eq!(bench.channel("machine").unwrap().status().peers.len(), 1, "one session reaches the plant");
    let (code, stdout, stderr) = run.finish(Duration::from_secs(60));
    assert_eq!(code, 0, "{stdout:?} {stderr:?}");
    assert_eq!(stdout[0], format!("portal instance {pid} (running), joined as `comissionador`"));
    assert_eq!(stdout[1], "w #1 pass: plc_main.run := 1: Good");
    assert_eq!(stdout.last().unwrap(), &format!("kept: {}", Path::new("runs/t/0001").display()));
    // After it: the run gone, its hold with it, the switch off; the instance runs on for the other.
    let i = other.instance();
    assert_eq!((members(&i), i.writes_armed, i.pid), ((vec!["oficina".to_string()], vec![]), false, pid));
    // The store is the instance's alone: the run made none of its own.
    assert_eq!(stores(dir.path()), 1);
    other.leave(&home);
}

#[test]
fn a_switch_held_by_another_member_is_said_held_beside_the_run_s_own_and_left_as_found() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let _bench = setup(dir.path());
    let other = Member::join(&dir.path().join("project.toml"), &home, "oficina", false);
    let fp = fingerprint(dir.path(), &home, "w.test");
    other.arm(true);
    // Still asked for: the confirmation is the test's and the project's, never another member's hold.
    let (code, _, stderr) = out(&command(dir.path(), &home, &["run", "w.test", "--project", "project.toml"]).output().unwrap());
    assert_eq!(code, 4, "{stderr:?}");
    assert!(stderr[0].starts_with("the run is refused: the test writes, and portal's write switch is off:"), "{stderr:?}");
    let run = Running::start(dir.path(), &home, &["run", "w.test", "--project", "project.toml", "--arm", &fp]);
    assert!(wait(Duration::from_secs(20), || members(&other.instance()).1 == vec!["comissionador".to_string(), "oficina".to_string()]));
    // The other member lets go mid-run: the run's own hold keeps the switch armed under it.
    other.arm(false);
    let i = other.instance();
    assert_eq!((members(&i).1, i.writes_armed), (vec!["comissionador".to_string()], true));
    other.arm(true);
    let (code, stdout, stderr) = run.finish(Duration::from_secs(60));
    assert_eq!(code, 0, "{stdout:?} {stderr:?}");
    assert_eq!(stdout[1], "portal's write switch is armed (held by `oficina`): left so");
    // Left as found: armed, held by the other alone.
    let i = other.instance();
    assert_eq!((members(&i), i.writes_armed), ((vec!["oficina".to_string()], vec!["oficina".to_string()]), true));
    other.arm(false);
    assert!(!other.instance().writes_armed);
    other.leave(&home);
}

#[test]
fn a_run_killed_mid_run_is_let_go_by_the_instance_its_hold_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let _bench = setup(dir.path());
    std::fs::write(dir.path().join("long.test"), test_of("  step w write plc_main.run := 1\n  step hold wait plc_main.level > 5 timeout 5min\n")).unwrap();
    let other = Member::join(&dir.path().join("project.toml"), &home, "oficina", false);
    let fp = fingerprint(dir.path(), &home, "long.test");
    let run = Running::start(dir.path(), &home, &["run", "long.test", "--project", "project.toml", "--arm", &fp]);
    assert!(wait(Duration::from_secs(20), || other.instance().writes_armed));
    drop(run);
    assert!(wait(Duration::from_secs(10), || {
        let i = other.instance();
        members(&i) == (vec!["oficina".to_string()], vec![]) && !i.writes_armed
    }));
    other.leave(&home);
}

#[test]
fn an_instance_of_an_edited_project_is_refused_by_name_and_joined_by_choice() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let _bench = setup(dir.path());
    std::fs::write(dir.path().join("read.test"), test_of("  step a check plc_main.level < 5\n")).unwrap();
    let other = Member::join(&dir.path().join("project.toml"), &home, "oficina", false);
    let pid = other.instance().pid;
    let path = dir.path().join("project.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{text}# edited\n")).unwrap();
    let (code, stdout, stderr) = out(&command(dir.path(), &home, &["run", "read.test", "--project", "project.toml"]).output().unwrap());
    assert_eq!((code, stdout.len(), stderr.len()), (4, 0, 1), "{stderr:?}");
    assert!(stderr[0].starts_with("project.toml: the run did not join its project's portal instance: ") && stderr[0].contains("was edited since its instance started"), "{stderr:?}");
    assert!(!dir.path().join("runs/t").exists(), "nothing kept");
    let (code, stdout, stderr) = out(&command(dir.path(), &home, &["run", "read.test", "--project", "project.toml", "--join-edited"]).output().unwrap());
    assert_eq!(code, 0, "{stdout:?} {stderr:?}");
    assert_eq!(stdout[0], format!("portal instance {pid} (running, running the project as it was before its last edit (`--join-edited`)), joined as `comissionador`"));
    // `--join-edited` is a live run's, alone.
    let (code, _, _) = out(&command(dir.path(), &home, &["run", "read.test", "--project", "project.toml", "--join-edited", "--join-edited"]).output().unwrap());
    assert_eq!(code, 2);
    let (code, _, _) = out(&command(dir.path(), &home, &["replay", "read.test", "--project", "project.toml", "--from", "2026-01-01 00:00", "--to", "2026-01-01 00:01", "--join-edited"]).output().unwrap());
    assert_eq!(code, 2);
    other.leave(&home);
}

#[test]
fn a_run_with_no_instance_running_starts_one_and_it_stops_after_its_grace() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let bench = setup(dir.path());
    std::fs::write(dir.path().join("read.test"), test_of("  step a check plc_main.level < 5\n")).unwrap();
    let (code, stdout, stderr) = out(&command(dir.path(), &home, &["run", "read.test", "--project", "project.toml"]).output().unwrap());
    assert_eq!(code, 0, "{stdout:?} {stderr:?}");
    assert!(stdout[0].starts_with("portal instance ") && stdout[0].ends_with(" (started by this run), joined as `comissionador`"), "{stdout:?}");
    // The run was its last member: the instance stops after its grace, its session's connection to
    // the bench gone with it.
    assert!(wait(Duration::from_secs(15), || no_instance(&home)));
    assert!(wait(Duration::from_secs(5), || bench.channel("machine").unwrap().status().peers.is_empty()));
    // Two runs at once: two members of one instance, one connection at the plant.
    let a = Running::start(dir.path(), &home, &["run", "read.test", "--project", "project.toml"]);
    let b = Running::start(dir.path(), &home, &["run", "read.test", "--project", "project.toml"]);
    let (ca, oa, ea) = a.finish(Duration::from_secs(60));
    let (cb, ob, eb) = b.finish(Duration::from_secs(60));
    assert_eq!((ca, cb), (0, 0), "{oa:?} {ea:?} {ob:?} {eb:?}");
    let pid = |line: &str| line.split(' ').nth(2).map(str::to_string);
    assert_eq!(pid(&oa[0]), pid(&ob[0]), "one instance: {} / {}", oa[0], ob[0]);
    assert_eq!(stores(dir.path()), 2, "the first instance's store and the second's");
    assert!(wait(Duration::from_secs(15), || no_instance(&home)));
}

//! A live run through the project's shared portal instance (contract: C-207): the run joins the
//! instance that runs for its project on the host, or starts it from portal's executable beside its
//! own, as the member `comissionador`; it reads and writes through it, holds the instance's switch
//! for its confirmed writes and releases it, and leaves at its end. Another member here is the test
//! itself, through portal's client, as Oficina's window joins (C-254).

use crate::common;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use common::*;
use veredas_maquinar::bench::Bench;
use veredas_portal::peer::{PeerInstance, PeerSnapshot};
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

    fn snapshot(&self) -> PeerSnapshot {
        let j = self.joined.as_ref().unwrap();
        self.runtime.block_on(j.client.snapshot()).unwrap()
    }

    fn arm(&self, armed: bool) {
        let j = self.joined.as_ref().unwrap();
        self.runtime.block_on(j.client.arm(j.membership.id(), armed)).unwrap();
    }

    /// Its id in the instance, which numbers its members as they join (`m1`, `m2`, ...).
    fn id(&self) -> String {
        self.joined.as_ref().unwrap().membership.id().to_string()
    }

    /// Leaving, others still members.
    fn quit(mut self) {
        drop(self.joined.take());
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

/// The instance a run started, left by it, stopped: its rendezvous gone within `within`. Measured
/// 5.0 s after the run's leave, its grace, in fifteen runs at a load of 27 to 40 (2026-12-12); a
/// wait of 20 s missed twice at a load near 55, its cause not seen. So the bound guards a hang
/// with room past the first member's wait (30 s), the grace held by its own test, and a miss says
/// what is still there: each rendezvous, its process alive or gone, and the instance's log's last
/// lines, a late stop told from one that never comes.
fn stopped_within(home: &Path, within: Duration) -> Result<(), String> {
    if wait(within, || no_instance(home)) {
        return Ok(());
    }
    let mut seen = Vec::new();
    for e in std::fs::read_dir(instances(home)).into_iter().flatten().flatten() {
        let p = e.path();
        let text = std::fs::read_to_string(&p).unwrap_or_default();
        match p.extension().and_then(|x| x.to_str()) {
            Some("toml") => {
                let pid = text.lines().find_map(|l| l.strip_prefix("pid = ")).unwrap_or("?").to_string();
                let alive = Path::new("/proc").join(&pid).exists();
                seen.push(format!("{}: pid {pid} {}", p.display(), if alive { "alive" } else { "gone" }));
            }
            Some("log") => {
                let lines: Vec<&str> = text.lines().collect();
                seen.push(format!("{}: {}", p.display(), lines[lines.len().saturating_sub(10)..].join(" / ")));
            }
            _ => {}
        }
    }
    Err(seen.join("\n"))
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
    assert_eq!(stdout[0], format!("portal instance {pid} (running, running other files of the project than this run read (`--join-edited`)), joined as `comissionador`"));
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
    // Two runs at once: two members of one instance together, one connection at the plant (round
    // 1: one number in both first lines held no more than a second run joining after the first).
    std::fs::write(dir.path().join("hold.test"), test_of("  step hold wait plc_main.level > 5 timeout 4s\n    on timeout -> stop pass\n")).unwrap();
    let a = Running::start(dir.path(), &home, &["run", "hold.test", "--project", "project.toml"]);
    let b = Running::start(dir.path(), &home, &["run", "hold.test", "--project", "project.toml"]);
    let other = Member::join(&dir.path().join("project.toml"), &home, "oficina", false);
    assert!(wait(Duration::from_secs(20), || members(&other.instance()).0 == ["comissionador", "comissionador", "oficina"]));
    assert_eq!(bench.channel("machine").unwrap().status().peers.len(), 1, "one session reaches the plant");
    let (ca, oa, ea) = a.finish(Duration::from_secs(60));
    let (cb, ob, eb) = b.finish(Duration::from_secs(60));
    assert_eq!((ca, cb), (0, 0), "{oa:?} {ea:?} {ob:?} {eb:?}");
    let pid = |line: &str| line.split(' ').nth(2).map(str::to_string);
    assert_eq!(pid(&oa[0]), pid(&ob[0]), "one instance: {} / {}", oa[0], ob[0]);
    assert_eq!(stores(dir.path()), 2, "the first instance's store and the second's");
    other.leave(&home);
}

#[test]
fn a_write_whose_answer_never_came_through_the_instance_is_kept_sent() {
    // Round 1: the run's client gave up on the instance after 10 s, before the plant's own bound on
    // the write came back as the instance's 504, and kept a write that reached the plant as not
    // sent, in its client's words. A source reached through a relay, polled once a minute so no
    // poll stands on the wire: the relay frozen once the run waits, the write leaves the instance
    // and no answer comes. It may have reached the plant: kept sent and not done, in the
    // instance's words, as a run of its own session keeps it (C-202's live test).
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let bench = setup(dir.path());
    let plc = bench.server("plc").unwrap();
    let relay = plc.relay().unwrap();
    let far = format!(
        "\n[[opc]]\nsource_id = \"far\"\nendpoint_url = \"{}\"\npoll_ms = 60000\nrules = [ {{ name = \"far_main\", tags = [ {{ node_id = \"{}\", series = \"run\", type = \"int\", writable = true }} ] }} ]\n",
        relay.endpoint_url,
        plc.node_id_str("run")
    );
    let project = std::fs::read_to_string(dir.path().join("project.toml")).unwrap() + &far;
    std::fs::write(dir.path().join("project.toml"), project).unwrap();
    std::fs::write(dir.path().join("far.test"), test_of("  step a wait readings.temp > 50 timeout 60s\n  step w write far_main.run := 1\n")).unwrap();
    let other = Member::join(&dir.path().join("project.toml"), &home, "oficina", false);
    let fp = fingerprint(dir.path(), &home, "far.test");
    let run = Running::start(dir.path(), &home, &["run", "far.test", "--project", "project.toml", "--arm", &fp]);
    // Its hold placed: the run is past its binding, waiting on the log.
    assert!(wait(Duration::from_secs(60), || members(&other.instance()).1 == vec!["comissionador".to_string()]));
    assert!(wait(Duration::from_secs(30), || other.snapshot().as_served["health"]["far"]["state"].as_str() == Some("live")));
    relay.freeze();
    log_line(dir.path(), 0, "60.0");
    let (code, stdout, stderr) = run.finish(Duration::from_secs(90));
    relay.thaw();
    assert_eq!(code, 3, "{stdout:?} {stderr:?}");
    let r = veredas_comissionador::record::read(&dir.path().join("runs/t/0001")).unwrap();
    let w = &r.writes[0];
    assert!(w.sent && !w.ok && w.answer.starts_with("the write may have reached the plant: "), "{w:?}");
    // The instance's own answer, its 504, read: not the run's client giving up first.
    assert!(!w.answer.contains("did not answer within"), "{w:?}");
    // Its hold released whichever way the run ended.
    assert_eq!(members(&other.instance()), (vec!["oficina".to_string()], vec![]));
    other.leave(&home);
}

/// The text of a run refused `edited_hold`.
const EDITED_HOLD: &str = "project.toml: the run would hold portal's write switch over an instance running the project as it was before an edit, whose replies are not the ones confirmed: refused before any hold; restart the instance on the saved files (stop its members), or run without a hold";

#[test]
fn under_join_edited_the_switch_is_the_project_s_only_where_file_and_instance_both_arm_it() {
    // Round 1: joined to an edited project by choice, the confirmation followed the instance's own
    // switch, not the file the run read. Round 2: following the file alone, a file arming the
    // switch over an instance whose project does not spared the confirmation, and the run's write
    // reached the plant on another member's hold. The switch is the project's only where the file
    // and the instance both arm it: otherwise the run is asked for its confirmation (before joining
    // when the file does not arm it, after joining when the instance does not), whatever another
    // member holds. Oficina's C-257 round: the confirmed run held the switch over the instance's
    // replies, not the confirmed ones; it is refused `edited_hold` before any hold (before joining
    // when the file does not arm the switch, after joining and leaving when the instance does not).
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let bench = setup(dir.path());
    let path = dir.path().join("project.toml");
    let off = std::fs::read_to_string(&path).unwrap();
    let on = off.replacen("writes_armed = false", "writes_armed = true", 1);
    assert_ne!(off, on);
    std::fs::write(dir.path().join("w1.test"), test_of("  step w write plc_main.run := 1\n")).unwrap();
    // The instance of the project as it was, its switch off, another member holding it; the file
    // then arming it.
    let other = Member::join(&path, &home, "oficina", false);
    other.arm(true);
    std::fs::write(&path, &on).unwrap();
    let (code, stdout, stderr) = out(&command(dir.path(), &home, &["run", "w1.test", "--project", "project.toml", "--join-edited"]).output().unwrap());
    assert_eq!((code, stdout.len()), (4, 2), "{stdout:?} {stderr:?}");
    assert!(stdout[0].contains("running other files of the project than this run read") && stdout[1] == "portal's write switch is armed (held by `oficina`): left so", "{stdout:?}");
    assert!(stderr[0].starts_with("the run is refused: the test writes, and portal's write switch is off:"), "{stderr:?}");
    assert!(!dir.path().join("runs/t").exists(), "nothing kept");
    assert_eq!(tag(&bench, "run"), "Int32(0)", "nothing reached the plant");
    // Confirmed, the run would hold the switch over the instance's replies: it joined to read the
    // instance's switch, and leaves before any hold, refused, nothing kept, the tag untouched, the
    // other's hold left as found.
    std::fs::write(dir.path().join("held.test"), test_of(WRITES)).unwrap();
    let (_, _, stderr) = out(&command(dir.path(), &home, &["run", "held.test", "--project", "project.toml", "--join-edited"]).output().unwrap());
    let fp = stderr[0].split('`').nth(1).unwrap().to_string();
    // Round 5: without the flag the hold is not known before joining (the file arms the switch):
    // portal's own refusal of an edited instance, `edited`, comes first.
    let (code, stdout, stderr) = out(&command(dir.path(), &home, &["run", "held.test", "--project", "project.toml", "--arm", &fp]).output().unwrap());
    assert_eq!((code, stdout.len(), stderr.len()), (4, 0, 1), "{stderr:?}");
    assert!(stderr[0].starts_with("project.toml: the run did not join its project's portal instance: ") && stderr[0].contains("was edited since its instance started"), "{stderr:?}");
    let (code, stdout, stderr) = out(&command(dir.path(), &home, &["run", "held.test", "--project", "project.toml", "--join-edited", "--arm", &fp]).output().unwrap());
    assert_eq!((code, stdout, stderr), (4, vec![], vec![EDITED_HOLD.to_string()]));
    assert!(!dir.path().join("runs/t").exists(), "nothing kept");
    assert_eq!(tag(&bench, "run"), "Int32(0)", "nothing reached the plant");
    assert!(wait(Duration::from_secs(10), || members(&other.instance()) == (vec!["oficina".to_string()], vec!["oficina".to_string()])), "the run left, the other's hold as found");
    other.arm(false);
    assert!(!other.instance().writes_armed);
    other.leave(&home);
    // The instance of the project arming its switch; the file then not: asked before joining, and
    // the confirmed run, whose hold the file alone shows, refused before joining: the next member
    // to join is the instance's second.
    std::fs::write(&path, &on).unwrap();
    let other = Member::join(&path, &home, "oficina", false);
    assert!(other.instance().base_armed);
    assert_eq!(other.id(), "m1");
    std::fs::write(&path, &off).unwrap();
    let (code, stdout, stderr) = out(&command(dir.path(), &home, &["run", "held.test", "--project", "project.toml", "--join-edited"]).output().unwrap());
    assert_eq!((code, stdout.len()), (4, 0), "{stderr:?}");
    assert!(stderr[0].starts_with("the run is refused: the test writes, and portal's write switch is off:"), "{stderr:?}");
    let fp = stderr[0].split('`').nth(1).unwrap().to_string();
    let (code, stdout, stderr) = out(&command(dir.path(), &home, &["run", "held.test", "--project", "project.toml", "--join-edited", "--arm", &fp]).output().unwrap());
    assert_eq!((code, stdout, stderr), (4, vec![], vec![EDITED_HOLD.to_string()]));
    let probe = Member::join(&path, &home, "probe", true);
    assert_eq!(probe.id(), "m2", "the refused run never joined");
    probe.quit();
    assert_eq!(tag(&bench, "run"), "Int32(0)", "nothing reached the plant");
    other.leave(&home);
}

#[test]
fn a_run_that_would_hold_never_runs_through_an_edited_instance_whose_replies_differ() {
    // Oficina's C-257 round: the replies a confirmation lists are the files' as they are now, the
    // ones a held switch lets through the instance's, which an edit may have changed. The project's
    // reply rule answers with destination 4 when the instance starts, then 1 in the file: the
    // confirmed list names 1, the instance runs the files that named 4. A run that would hold the
    // switch is refused `edited_hold` before joining, `--join-edited` or not; a run that holds
    // nothing joins as it runs; restarted on the saved files, the instance takes the confirmed run.
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let bench = setup(dir.path());
    let path = dir.path().join("project.toml");
    let writes = |dir: &Path| -> serde_json::Value {
        let (code, stdout, stderr) = out(&command(dir, &home, &["writes", "w.test", "--project", "project.toml", "--json"]).output().unwrap());
        assert_eq!((code, stdout.len(), stderr.len()), (0, 1, 0), "{stdout:?} {stderr:?}");
        serde_json::from_str(&stdout[0]).unwrap()
    };
    let other = Member::join(&path, &home, "oficina", false);
    assert_eq!(other.id(), "m1");
    let then = writes(dir.path());
    let (_, _, digest_then) = shared::read_project(&path).unwrap();
    assert_eq!(other.instance().digest, digest_then, "the instance runs the files as they were");
    let text = std::fs::read_to_string(&path).unwrap();
    let edited = text.replacen("{ name = \"dest\", value = 4 }", "{ name = \"dest\", value = 1 }", 1);
    assert_ne!(text, edited);
    std::fs::write(&path, &edited).unwrap();
    let now = writes(dir.path());
    assert_eq!(then["replies"], serde_json::json!(["sorter: on announce reply answer(item: from item, dest: \"4\", flag: \"1\")"]));
    assert_eq!(now["replies"], serde_json::json!(["sorter: on announce reply answer(item: from item, dest: \"1\", flag: \"1\")"]));
    assert_ne!(other.instance().digest, shared::read_project(&path).unwrap().2, "the files read now are not what the instance runs");
    let fp = now["fingerprint"].as_str().unwrap().to_string();
    assert_ne!(then["fingerprint"], now["fingerprint"]);
    // Confirmed, with and without `--join-edited`, for a program and for a person: refused, nothing
    // joined, nothing kept, nothing at the plant.
    let o = command(dir.path(), &home, &["run", "w.test", "--project", "project.toml", "--join-edited", "--arm", &fp, "--json"]).output().unwrap();
    let (code, stdout, stderr) = out(&o);
    assert_eq!((code, stdout.len(), stderr.len()), (4, 2, 0), "{stdout:?} {stderr:?}");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&stdout[1]).unwrap(), serde_json::json!({ "event": "refused", "reasons": [{ "kind": "edited_hold", "text": EDITED_HOLD }] }));
    for args in [vec!["--join-edited", "--arm", &fp], vec!["--arm", &fp]] {
        let mut all = vec!["run", "w.test", "--project", "project.toml"];
        all.extend(args.iter().copied());
        let (code, stdout, stderr) = out(&command(dir.path(), &home, &all).output().unwrap());
        assert_eq!((code, stdout, stderr), (4, vec![], vec![EDITED_HOLD.to_string()]), "{args:?}");
    }
    // The instance's list as it was confirms nothing: the confirmation is the files' as they are.
    let was = then["fingerprint"].as_str().unwrap();
    let (code, _, stderr) = out(&command(dir.path(), &home, &["run", "w.test", "--project", "project.toml", "--join-edited", "--arm", was]).output().unwrap());
    assert_eq!(code, 4);
    assert!(stderr[0].starts_with(&format!("the run is refused: the test writes, and portal's write switch is off: `{was}` confirms no list of this test's")), "{stderr:?}");
    assert!(!dir.path().join("runs/t").exists(), "nothing kept");
    assert_eq!(tag(&bench, "run"), "Int32(0)", "nothing reached the plant");
    assert_eq!(members(&other.instance()), (vec!["oficina".to_string()], vec![]));
    let probe = Member::join(&path, &home, "probe", true);
    assert_eq!(probe.id(), "m2", "no refused run joined");
    probe.quit();
    // A run that holds nothing joins the edited instance by choice, as it runs.
    std::fs::write(dir.path().join("read.test"), test_of("  step a check plc_main.level < 5\n")).unwrap();
    let (code, stdout, stderr) = out(&command(dir.path(), &home, &["run", "read.test", "--project", "project.toml", "--join-edited", "--arm", &fp]).output().unwrap());
    assert_eq!(code, 0, "{stdout:?} {stderr:?}");
    assert!(stdout[0].contains("running other files of the project than this run read"), "{stdout:?}");
    // Restarted on the saved files, the instance takes the confirmed run.
    other.leave(&home);
    let (code, stdout, stderr) = out(&command(dir.path(), &home, &["run", "w.test", "--project", "project.toml", "--arm", &fp]).output().unwrap());
    assert_eq!(code, 0, "{stdout:?} {stderr:?}");
    assert!(stdout[0].ends_with(" (started by this run), joined as `comissionador`"), "{stdout:?}");
    assert_eq!(stdout[1], "w #1 pass: plc_main.run := 1: Good");
    assert!(wait(Duration::from_secs(15), || no_instance(&home)), "the instance stops after its grace");
}

/// Comissionador's executable alone in a folder of the build's own (a hard link: the build folder's
/// file system), beside whatever portal the test puts there.
fn alone() -> (tempfile::TempDir, PathBuf) {
    let bin = tempfile::Builder::new().prefix("alone").tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let exe = bin.path().join("veredas-comissionador");
    std::fs::hard_link(env!("CARGO_BIN_EXE_veredas-comissionador"), &exe).unwrap();
    (bin, exe)
}

/// A portal beside it that prints a line and exits with `code`.
fn fake_portal(bin: &Path, code: i32) {
    use std::os::unix::fs::PermissionsExt;
    let p = bin.join("veredas-portal");
    std::fs::write(&p, format!("#!/bin/sh\necho 'fake portal: exits {code}'\nexit {code}\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A project of one log, a test of one wait, in `dir`.
fn log_only(dir: &Path) {
    std::fs::write(dir.join("plant.log"), "").unwrap();
    std::fs::write(
        dir.join("project.toml"),
        "format = \"veredas-project\"\nversion = 1\nname = \"the log\"\n\n[session]\n\n[[log]]\nid = \"plant\"\nfile = \"plant.log\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("t.test"), test_of("  step d wait 1s\n")).unwrap();
}

/// The executable at `exe` run in `dir`, its home `home`.
fn run_at(exe: &Path, dir: &Path, home: &Path) -> (i32, Vec<String>, Vec<String>) {
    out(&Command::new(exe).current_dir(dir).env("HOME", home).args(["run", "t.test", "--project", "project.toml"]).output().unwrap())
}

#[test]
fn files_edited_while_the_run_starts_its_instance_are_an_edit_for_its_hold() {
    // The instance is held to the files as the run read them, not as they read once it joined: an
    // instance the run starts loads them seconds later. Here portal's executable beside the run's
    // (a hard link) is a wrapper that edits the files, then starts the real portal: the run reads a
    // project arming the switch and replying with destination 4; the instance it starts runs one
    // whose switch is off, replying with destination 1. Joined by choice, the run, confirmed for the
    // list it read, would hold the switch over destination 1: refused `edited_hold`, holding
    // nothing, the plant untouched, the instance stopping after its grace.
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let bench = setup(dir.path());
    let text = |armed: bool, dest: u32| project_text(&bench, armed, dest).replacen("[session]\n", "[session]\nstore = { dir = \"stores\" }\n", 1);
    let (read, started) = (text(true, 4), text(false, 1));
    std::fs::write(dir.path().join("project.toml"), &read).unwrap();
    std::fs::write(dir.path().join("next.toml"), &started).unwrap();
    let o = command(dir.path(), &home, &["writes", "w.test", "--project", "project.toml", "--json"]).output().unwrap();
    let listed: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!((listed["project_arms"].as_bool(), listed["replies"][0].as_str()), (Some(true), Some("sorter: on announce reply answer(item: from item, dest: \"4\", flag: \"1\")")));
    let fp = listed["fingerprint"].as_str().unwrap().to_string();
    let (bin, exe) = alone();
    let wrapper = bin.path().join("veredas-portal");
    std::fs::write(&wrapper, format!("#!/bin/sh\ncp '{}' '{}'\nexec '{}' \"$@\"\n", dir.path().join("next.toml").display(), dir.path().join("project.toml").display(), portal_exe().display())).unwrap();
    std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let o = Command::new(&exe).current_dir(dir.path()).env("HOME", &home).args(["run", "w.test", "--project", "project.toml", "--join-edited", "--arm", &fp]).output().unwrap();
    let (code, stdout, stderr) = out(&o);
    assert_eq!((code, stdout, stderr), (4, vec![], vec![EDITED_HOLD.to_string()]));
    assert_eq!(std::fs::read_to_string(dir.path().join("project.toml")).unwrap(), started, "the instance was started on the edited files");
    assert!(!dir.path().join("runs/t").exists(), "nothing kept");
    assert_eq!(tag(&bench, "run"), "Int32(0)", "nothing reached the plant");
    if let Err(left) = stopped_within(&home, Duration::from_secs(45)) {
        panic!("the instance the run started stops after its grace; still there:\n{left}");
    }
    // Round 10: a run that holds nothing, given `--join-edited`, joins the instance it started on
    // the newer files, and says it runs other files than the run read, not older ones.
    std::fs::write(dir.path().join("project.toml"), &read).unwrap();
    std::fs::write(dir.path().join("read.test"), test_of("  step a check plc_main.level < 5\n")).unwrap();
    let o = Command::new(&exe).current_dir(dir.path()).env("HOME", &home).args(["run", "read.test", "--project", "project.toml", "--join-edited"]).output().unwrap();
    let (code, stdout, stderr) = out(&o);
    assert_eq!(code, 0, "{stdout:?} {stderr:?}");
    assert!(
        stdout[0].starts_with("portal instance ") && stdout[0].ends_with(" (started by this run, running other files of the project than this run read (`--join-edited`)), joined as `comissionador`"),
        "{stdout:?}"
    );
    assert_eq!(std::fs::read_to_string(dir.path().join("project.toml")).unwrap(), started, "the instance was started on the newer files");
    if let Err(left) = stopped_within(&home, Duration::from_secs(45)) {
        panic!("the instance the run started stops after its grace; still there:\n{left}");
    }
}

/// A project file that is a pipe, each reader that opens it served the next text queued, or
/// `default` when none is: the files one reader reads and the next differ as the test says, at no
/// moment of their choosing. The writer waits between two readers, so one reader's end is never
/// taken for the next one's.
struct Served {
    path: PathBuf,
    queue: std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<String>>>,
    reads: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    writer: Option<std::thread::JoinHandle<()>>,
}

impl Served {
    fn new(path: &Path, default: String) -> Served {
        use std::io::Write;
        use std::sync::atomic::Ordering;
        assert!(Command::new("mkfifo").arg(path).status().unwrap().success());
        let queue = std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::<String>::new()));
        let reads = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (p, q, r, s) = (path.to_path_buf(), queue.clone(), reads.clone(), stop.clone());
        let writer = std::thread::spawn(move || {
            loop {
                // Waits for a reader.
                let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(&p) else { return };
                if s.load(Ordering::SeqCst) {
                    return;
                }
                let text = q.lock().unwrap().pop_front().unwrap_or_else(|| default.clone());
                match f.write_all(text.as_bytes()) {
                    Ok(()) => {
                        r.fetch_add(1, Ordering::SeqCst);
                    }
                    Err(_) => q.lock().unwrap().push_front(text),
                }
                drop(f);
                std::thread::sleep(Duration::from_millis(150));
            }
        });
        Served { path: path.to_path_buf(), queue, reads, stop, writer: Some(writer) }
    }

    /// The next readers served these texts, in order, once no reader has come for a second.
    fn next(&self, texts: &[&str]) {
        loop {
            let before = self.reads.load(std::sync::atomic::Ordering::SeqCst);
            std::thread::sleep(Duration::from_secs(1));
            if self.reads.load(std::sync::atomic::Ordering::SeqCst) == before {
                break;
            }
        }
        let mut q = self.queue.lock().unwrap();
        assert!(q.is_empty(), "texts queued and not read: {q:?}");
        q.extend(texts.iter().map(|t| t.to_string()));
    }

    fn queued(&self) -> usize {
        self.queue.lock().unwrap().len()
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        use std::os::unix::fs::OpenOptionsExt;
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        // A reader that does not wait lets a writer waiting for one go, until it has seen the stop.
        if let Some(w) = self.writer.take() {
            let until = Instant::now() + Duration::from_secs(5);
            while !w.is_finished() && Instant::now() < until {
                let _ = std::fs::OpenOptions::new().read(true).custom_flags(0o4000).open(&self.path);
                std::thread::sleep(Duration::from_millis(50));
            }
            if w.is_finished() {
                let _ = w.join();
            }
        }
    }
}

#[test]
fn files_changed_between_the_run_s_reading_and_portal_s_are_an_edit() {
    // Round 6: in the window between the run's digest and portal's own read of the files, portal
    // finds the files alike with what the instance runs and joins; the run, which read other files,
    // counts the instance edited. The project file is a pipe: the instance runs B, and the run's
    // five reads (a digest's load and read, the project, a digest's again) are served A, portal's
    // two B.
    // Without `--join-edited`, a run that holds nothing leaves at once, refused `edited` in its
    // words with both digests; one that would hold, its file arming the switch, `edited_hold`; with
    // the flag, the run joins it, said in its first line. Before round 5's answer the run joined
    // without the flag, its first line naming `--join-edited`.
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::write(dir.path().join("plant.log"), "").unwrap();
    let b = "format = \"veredas-project\"\nversion = 1\nname = \"the log\"\n\n[session]\nwrites_armed = false\n\n[[log]]\nid = \"plant\"\nfile = \"plant.log\"\n";
    let a = format!("{b}# a\n");
    let armed = a.replacen("writes_armed = false", "writes_armed = true", 1);
    std::fs::write(dir.path().join("t.test"), test_of("  step s stop pass\n")).unwrap();
    std::fs::write(dir.path().join("w.test"), test_of("  step w write plc_main.run := 1\n")).unwrap();
    let path = dir.path().join("project.toml");
    let served = Served::new(&path, b.to_string());
    let other = Member::join(&path, &home, "oficina", false);
    let theirs = other.instance().digest;
    // Without the flag, for a person and for a program.
    let prefix = format!("project.toml: the run did not join its project's portal instance: the project's files changed while the run joined (the instance runs digest {theirs}, the run read digest ");
    served.next(&[&a, &a, &a, &a, &a]);
    let (code, stdout, stderr) = out(&command(dir.path(), &home, &["run", "t.test", "--project", "project.toml"]).output().unwrap());
    assert_eq!((code, stdout.len(), stderr.len(), served.queued()), (4, 0, 1, 0), "{stdout:?} {stderr:?}");
    let ours = stderr[0].strip_prefix(&prefix).and_then(|s| s.strip_suffix("): run again, or join what runs (`--join-edited`)")).unwrap_or_else(|| panic!("{stderr:?}"));
    assert!(ours.len() == 64 && ours != theirs, "{ours}");
    served.next(&[&a, &a, &a, &a, &a]);
    let (code, stdout, stderr) = out(&command(dir.path(), &home, &["run", "t.test", "--project", "project.toml", "--json"]).output().unwrap());
    assert_eq!((code, stdout.len(), stderr.len()), (4, 2, 0), "{stdout:?} {stderr:?}");
    let refused: serde_json::Value = serde_json::from_str(&stdout[1]).unwrap();
    assert_eq!((refused["event"].as_str(), refused["reasons"][0]["kind"].as_str()), (Some("refused"), Some("edited")), "{refused}");
    assert!(refused["reasons"][0]["text"].as_str().unwrap().starts_with(&prefix), "{refused}");
    assert!(!dir.path().join("runs/t").exists(), "nothing kept");
    // A run that would hold, its file arming the switch: `edited_hold`, the flag not given.
    served.next(&[&armed]);
    let o = command(dir.path(), &home, &["writes", "w.test", "--project", "project.toml", "--json"]).output().unwrap();
    let fp = serde_json::from_slice::<serde_json::Value>(&o.stdout).unwrap()["fingerprint"].as_str().unwrap().to_string();
    served.next(&[&armed, &armed, &armed, &armed, &armed]);
    let (code, stdout, stderr) = out(&command(dir.path(), &home, &["run", "w.test", "--project", "project.toml", "--arm", &fp]).output().unwrap());
    assert_eq!((code, stdout, stderr), (4, vec![], vec![EDITED_HOLD.to_string()]));
    // With the flag, a run that holds nothing joins it as it runs.
    served.next(&[&a, &a, &a, &a, &a]);
    let (code, stdout, stderr) = out(&command(dir.path(), &home, &["run", "t.test", "--project", "project.toml", "--join-edited"]).output().unwrap());
    assert_eq!(code, 0, "{stdout:?} {stderr:?}");
    assert_eq!(stdout[0], format!("portal instance {} (running, running other files of the project than this run read (`--join-edited`)), joined as `comissionador`", other.instance().pid));
    // C-209's round 11, the reverse window: the files change after the run read them, so portal
    // reads A and refuses the instance as edited, while it runs B, what the run read: the run joins
    // it as it runs, without the flag, a run that holds nothing and one that would hold alike (the
    // latter then refused by its binding, the log-only project having no `plc_main`). The edit
    // stays: portal's second open reads A as well (C-207's round 8), so only a join that takes the
    // instance as it runs gets in, never a second look finding the files alike again.
    let pid = other.instance().pid;
    served.next(&[b, b, b, b, b, &a, &a, &a, &a]);
    let (code, stdout, stderr) = out(&command(dir.path(), &home, &["run", "t.test", "--project", "project.toml"]).output().unwrap());
    assert_eq!((code, stdout[0].clone(), served.queued()), (0, format!("portal instance {pid} (running), joined as `comissionador`"), 0), "{stdout:?} {stderr:?}");
    served.next(&[b, b, b, b, b, &a, &a, &a, &a]);
    let (code, stdout, stderr) = out(&command(dir.path(), &home, &["run", "w.test", "--project", "project.toml", "--arm", &fp]).output().unwrap());
    assert_eq!((code, stdout, served.queued()), (4, vec![format!("portal instance {pid} (running), joined as `comissionador`")], 0), "{stderr:?}");
    assert!(stderr[0].starts_with("the run is refused: ") && stderr[0].contains("plc_main"), "{stderr:?}");
    // C-207's round 11, the run's own reads: the files changed between its first digest and its
    // load, or between its load and its second digest, name no one version: refused `project`
    // before it joins anything, to run again, for a person and for a program.
    for reads in [[b, b, &a, &a, &a], [b, b, b, &a, &a]] {
        served.next(&reads);
        let (code, stdout, stderr) = out(&command(dir.path(), &home, &["run", "t.test", "--project", "project.toml"]).output().unwrap());
        assert_eq!((code, stdout, stderr), (4, vec![], vec!["project.toml: the project's files changed while the run read them: run again".to_string()]), "{reads:?}");
    }
    served.next(&[b, b, b, &a, &a]);
    let (code, stdout, stderr) = out(&command(dir.path(), &home, &["run", "t.test", "--project", "project.toml", "--json"]).output().unwrap());
    assert_eq!((code, stdout.len(), stderr.len(), served.queued()), (4, 2, 0, 0), "{stdout:?} {stderr:?}");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&stdout[1]).unwrap()["reasons"][0]["kind"], "project");
    assert_eq!(members(&other.instance()), (vec!["oficina".to_string()], vec![]));
    other.leave(&home);
    drop(served);
}

#[test]
fn a_project_file_that_is_a_link_is_read_from_its_target_s_folder() {
    // Round 12: through a project file that is a link, the run loaded the files it names (its
    // channel's file and catalog) beside the link, while its digests and the instance read them
    // beside the target, as portal does: the run bound against other catalogs than the instance
    // ran. Here the link's folder holds no channel files at all: `writes` and a live run through
    // the link read the target's, and the run joins the instance it starts on them.
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let _bench = setup(dir.path());
    let a = dir.path().join("a");
    std::fs::create_dir(&a).unwrap();
    symlink("../project.toml", a.join("project.toml")).unwrap();
    assert!(!a.join("channel.toml").exists() && !a.join("catalog.toml").exists());
    std::fs::write(a.join("w.test"), test_of(WRITES)).unwrap();
    std::fs::write(a.join("read.test"), test_of("  step a check plc_main.level < 5\n")).unwrap();
    let (code, stdout, stderr) = out(&command(&a, &home, &["writes", "w.test", "--project", "project.toml", "--json"]).output().unwrap());
    assert_eq!((code, stdout.len(), stderr.len()), (0, 1, 0), "{stdout:?} {stderr:?}");
    let (code, stdout, stderr) = out(&command(&a, &home, &["run", "read.test", "--project", "project.toml"]).output().unwrap());
    assert_eq!(code, 0, "{stdout:?} {stderr:?}");
    assert!(stdout[0].starts_with("portal instance ") && stdout[0].ends_with(" (started by this run), joined as `comissionador`"), "{stdout:?}");
    if let Err(left) = stopped_within(&home, Duration::from_secs(45)) {
        panic!("the instance the run started stops after its grace; still there:\n{left}");
    }
}

#[test]
fn a_run_that_cannot_join_is_refused_by_its_cause_nothing_run_and_nothing_kept() {
    // Round 3: of the refusals the statement lists, the edited project's alone was held. Portal's
    // executable not beside the run's, one that cannot start, and an instance of another release:
    // each refused (4) at once by its cause, nothing on stdout, nothing kept.
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    log_only(dir.path());
    let (bin, exe) = alone();
    let (code, stdout, stderr) = run_at(&exe, dir.path(), &home);
    assert_eq!((code, stdout.len(), dir.path().join("runs").exists()), (4, 0, false), "{stderr:?}");
    assert_eq!(
        stderr,
        [format!(
            "project.toml: a live run joins its project's portal instance, which it starts when none runs, and portal's executable is not beside this one ({}): install both of one release",
            bin.path().join("veredas-portal").display()
        )]
    );
    fake_portal(bin.path(), 1);
    let (code, stdout, stderr) = run_at(&exe, dir.path(), &home);
    assert_eq!((code, stdout.len(), dir.path().join("runs").exists()), (4, 0, false), "{stderr:?}");
    assert!(
        stderr[0].starts_with("project.toml: the run did not join its project's portal instance: the instance for ") && stderr[0].ends_with("could not start (exit status: 1): fake portal: exits 1"),
        "{stderr:?}"
    );
    // An instance of another release answering at the project's rendezvous: refused by its release,
    // in portal's words, never joined.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for mut conn in listener.incoming().flatten() {
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") && conn.read(&mut byte).is_ok_and(|n| n == 1) {
                head.push(byte[0]);
            }
            let body = "{\"portal_version\":\"1.0.0\"}";
            let _ = write!(conn, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    let (canonical, _, digest) = shared::read_project(&dir.path().join("project.toml")).unwrap();
    let folder = instances(&home);
    shared::ensure_dir(&folder).unwrap();
    let r = shared::Rendezvous {
        format: shared::FORMAT.into(),
        format_version: shared::VERSION,
        pid: std::process::id(),
        address,
        token: "0".repeat(64),
        project_file: canonical.clone(),
        digest,
        portal_version: "1.0.0".into(),
        started_ms: 0,
    };
    shared::write_rendezvous(&shared::Place::new(&folder, &canonical), &r).unwrap();
    let (code, stdout, stderr) = run_at(&exe, dir.path(), &home);
    assert_eq!((code, stdout.len(), dir.path().join("runs").exists()), (4, 0, false), "{stderr:?}");
    assert_eq!(
        stderr,
        [format!(
            "project.toml: the run did not join its project's portal instance: the instance serving {} is portal 1.0.0, this side is portal {}: one release serves its users",
            canonical.display(),
            shared::PORTAL_VERSION
        )]
    );
}

#[test]
fn a_run_no_instance_answers_for_is_refused_at_portal_s_wait() {
    // Round 3: none answering. A portal that exits as one that found the project's lock held (another
    // instance serves it), and none answers: the run is refused (4) once portal's wait for an
    // answer is over, by its words, nothing kept.
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    log_only(dir.path());
    let (bin, exe) = alone();
    fake_portal(bin.path(), shared::EXIT_HELD);
    let (code, stdout, stderr) = run_at(&exe, dir.path(), &home);
    assert_eq!((code, stdout.len(), dir.path().join("runs").exists()), (4, 0, false), "{stderr:?}");
    let canonical = dir.path().join("project.toml").canonicalize().unwrap();
    assert_eq!(
        stderr,
        [format!(
            "project.toml: the run did not join its project's portal instance: no instance for {} answered within {} ms",
            canonical.display(),
            shared::OPEN_WAIT.as_millis()
        )]
    );
}

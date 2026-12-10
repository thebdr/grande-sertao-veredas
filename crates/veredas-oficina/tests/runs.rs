//! A test run and its report (C-257), driven through the window as a person drives it, over the
//! real executables: comissionador's (the runs), portal's (the instance a live run joins) and the
//! bench's (the plant: an OPC UA server whose `run` a test writes). The Runs pane lists the
//! project's tests, asks for a test's gated writes and has them confirmed by their fingerprint, runs
//! it and follows it step by step, stops it, notes and signs its record; a test with problems, one
//! edited since its writes were listed, one writing a tag the session lacks, and one writing
//! nothing are each told as the executable tells them.
//!
//! The executables must be built in the same build folder as Oficina's: `cargo build -p
//! veredas-comissionador -p veredas-portal -p veredas-maquinar --bins` (under the engine lock):
//! the test says so if one is not.
#![cfg(target_os = "linux")]

mod common;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use common::{Shell, X};

fn beside(name: &str) -> PathBuf {
    let exe = Path::new(env!("CARGO_BIN_EXE_veredas-oficina")).with_file_name(name);
    assert!(exe.is_file(), "{name} is not built beside Oficina's ({}): cargo build -p veredas-comissionador -p veredas-portal -p veredas-maquinar --bins", exe.display());
    exe
}

/// The bench: the OPC UA server `plc` (`speed` set to 2.0 100 ms after `run` is written 1, a level
/// at 0.9), run as its executable runs it; stopped when dropped (its standard input closed).
struct Bench {
    child: Child,
    endpoint: String,
}

impl Bench {
    fn start(dir: &Path) -> Bench {
        let text = "format = \"veredas-bench\"\nversion = 1\nseed = 3\n\n[[opc]]\nname = \"plc\"\nport = 0\ntags = [\n  { id = \"speed\", type = \"float\", value = \"1.5\" },\n  { id = \"run\", type = \"int\", value = \"0\", access = \"read-write\" },\n  { id = \"level\", type = \"float\", value = \"0.9\" },\n]\nreactions = [ { on_write = \"run\", equals = \"1\", tag = \"speed\", then = [ { after_ms = 100, set = \"2.0\" } ] } ]\n";
        std::fs::write(dir.join("bench.toml"), text).expect("the bench file");
        let mut child = Command::new(beside("veredas-maquinar")).arg("bench.toml").current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("the bench starts");
        let out = child.stdout.take().expect("its output");
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(rest) = line.strip_prefix("opc plc: ")
                    && let Some(url) = rest.split_whitespace().next()
                {
                    let _ = tx.send(url.to_string());
                }
            }
        });
        let endpoint = rx.recv_timeout(Duration::from_secs(30)).expect("the bench's OPC UA endpoint");
        Bench { child, endpoint }
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let until = Instant::now() + Duration::from_secs(10);
        while self.child.try_wait().ok().flatten().is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn project(endpoint: &str) -> String {
    format!(
        "format = \"veredas-project\"\nversion = 1\nname = \"the press hall\"\n\n[session]\nwrites_armed = false\n\n[[opc]]\nsource_id = \"plc\"\nendpoint_url = \"{endpoint}\"\npoll_ms = 50\nrules = [ {{ name = \"plc_main\", tags = [\n  {{ node_id = \"ns=2;s=speed\", series = \"speed\", type = \"float\" }},\n  {{ node_id = \"ns=2;s=run\", series = \"run\", type = \"int\", writable = true }},\n  {{ node_id = \"ns=2;s=level\", series = \"level\", type = \"float\" }},\n] }} ]\n"
    )
}

const HEAD: &str = "format = \"veredas-test\"\nversion = 1\n\n";

fn test_of(id: &str, body: &str) -> String {
    format!("{HEAD}test \"{id}\" {{\n  id {id}\n{body}}}\n")
}

const WRITES: &str = "  step w write plc_main.run := 1\n  step c check plc_main.level < 5\n  step r report plc_main.level\n";

struct Plant {
    dir: tempfile::TempDir,
    home: tempfile::TempDir,
    _bench: Bench,
}

impl Plant {
    fn new() -> Plant {
        beside("veredas-comissionador");
        beside("veredas-portal");
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
        let bench = Bench::start(dir.path());
        std::fs::write(dir.path().join("project.toml"), project(&bench.endpoint)).expect("the project");
        std::fs::write(dir.path().join("w.test"), test_of("W", WRITES)).expect("the writing test");
        std::fs::write(dir.path().join("bad.test"), test_of("B", "  step x check plc_main.level <\n")).expect("a test with a problem");
        std::fs::write(dir.path().join("none.test"), test_of("N", "  sign tester, witness\n  step r report plc_main.level\n")).expect("a test writing nothing, naming its signers");
        std::fs::write(dir.path().join("gone.test"), test_of("G", "  step w write plc_main.nothere := 1\n")).expect("a test writing a tag the session lacks");
        std::fs::write(dir.path().join("long.test"), test_of("L", "  step hold wait plc_main.level > 5 timeout 60s\n")).expect("a test that waits");
        // Listed by path from the project's folder; an unstamped `.test`, a run's kept copy and a
        // hidden folder's not.
        std::fs::create_dir_all(dir.path().join("sub")).expect("a folder");
        std::fs::write(dir.path().join("sub/deep.test"), test_of("D", "  step r report plc_main.level\n")).expect("a test in a folder");
        std::fs::write(dir.path().join("plain.test"), "test \"x\" {\n}\n").expect("an unstamped .test");
        for kept in ["runs/X/0001", ".hidden"] {
            std::fs::create_dir_all(dir.path().join(kept)).expect("a folder");
            std::fs::write(dir.path().join(kept).join("test.test"), test_of("X", "  step r report plc_main.level\n")).expect("a stamped test not listed");
        }
        Plant { dir, home: tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home"), _bench: bench }
    }

    /// The project's instance joined by another user named `name` (supervisão's host, say), held
    /// until dropped.
    fn other(&self, name: &str) -> Other {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().expect("a runtime");
        let mut opts = veredas_portal::shared::OpenOptions::new(name);
        opts.dir = Some(self.home.path().join(".local/state/veredas/portal"));
        let joined = rt.block_on(veredas_portal::shared::open(&self.dir.path().join("project.toml"), &beside("veredas-portal"), &opts)).expect("the other user joins");
        Other { joined: Some(joined), rt }
    }

    fn start(&self) -> Shell {
        let home = self.home.path().display().to_string();
        let shell = Shell::start(&[self.dir.path().to_str().expect("a UTF-8 path")], &[("HOME", &home)]);
        shell.invoke("oficina/area", "showRuns", &[]);
        shell
    }
}

/// Another member of the project's instance, its membership held on a runtime of its own.
struct Other {
    joined: Option<veredas_portal::shared::Joined>,
    rt: tokio::runtime::Runtime,
}

impl Other {
    /// Hold the instance's switch armed, as a member may.
    fn arm(&self) {
        let j = self.joined.as_ref().expect("joined");
        assert!(self.rt.block_on(j.client.arm(j.membership.id(), true)).expect("armed").armed);
    }

    fn pid(&self) -> u32 {
        self.joined.as_ref().expect("joined").instance.pid
    }
}

impl Drop for Other {
    fn drop(&mut self) {
        let joined = self.joined.take();
        self.rt.block_on(async move { drop(joined) });
    }
}

const PANE: &str = "oficina/runsPane";

/// Scroll the pane to the item named `name`, as a person does before pressing in it.
fn reveal(shell: &Shell, name: &str) {
    assert_eq!(shell.invoke(PANE, "reveal", &[X::Str(name.into())]), X::Bool(true), "{name}");
    std::thread::sleep(Duration::from_millis(100));
}

fn item(name: &str) -> String {
    format!("{PANE}/{name}")
}

fn phase(shell: &Shell, expected: &str, within: Duration) {
    shell.wait_until(PANE, "phase", within, |p| p == expected, expected);
}

fn check(shell: &Shell, test: &str) {
    shell.invoke(PANE, "checkTest", &[X::Str(test.into())]);
}

/// Wait for the process `pid` (an instance, its last member gone and its grace over) to end.
fn gone(pid: u32) {
    let until = Instant::now() + Duration::from_secs(30);
    while std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| !s.contains(") Z ")) {
        assert!(Instant::now() < until, "the instance {pid} never ended");
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The run's rows as drawn: kind, step, attempt, text, state, detail, moments.
fn rows(shell: &Shell) -> Vec<Vec<String>> {
    shell.invoke(PANE, "describe", &[]);
    let v: Vec<Vec<serde_json::Value>> = serde_json::from_str(&shell.property(PANE, "rowsJson")).expect("the rows");
    v.into_iter().map(|r| r.into_iter().map(|c| c.as_str().map(str::to_string).unwrap_or_else(|| c.to_string())).collect()).collect()
}

#[test]
fn a_test_s_writes_are_confirmed_its_run_followed_and_its_record_noted_and_signed() {
    let t = Plant::new();
    let shell = t.start();
    // The project's tests, by path, in name order.
    shell.wait_for(&item("runStatus"), "text", "6 test file(s)");
    assert_eq!(shell.property(PANE, "testsJson"), r#"["bad.test","gone.test","long.test","none.test","sub/deep.test","w.test"]"#);
    // The writing test, picked in the list and checked as a person does: its gated write listed,
    // its fingerprint, the limit the confirmation states.
    shell.set_property(&item("testPick"), "currentIndex", "5");
    shell.wait_for(&item("testPick"), "currentText", "w.test");
    shell.click(&item("checkRun"));
    phase(&shell, "confirm", Duration::from_secs(30));
    assert_eq!(shell.property(&item("write0"), "text"), "write plc_main.run := 1");
    assert!(!shell.visible(&item("reply0")), "no reply in this project");
    let fp = shell.property(&item("confirmFingerprint"), "text");
    let fp = fp.strip_prefix("confirmed as ").unwrap_or_else(|| panic!("{fp}")).to_string();
    assert!(fp.len() == 32 && fp.bytes().all(|b| b.is_ascii_hexdigit()), "{fp}");
    let limit = shell.property(&item("confirmLimit"), "text");
    assert!(limit.starts_with("While the run holds the instance's write switch, its other members' writes reach the plant too; this list does not name them."), "{limit}");
    assert!(limit.ends_with("no instance of the project runs now: the run starts one"), "{limit}");
    assert!(!shell.visible(&item("startRun")), "a confirmation, not a plain run");
    // Confirmed: the run followed step by step, its verdict and its record.
    reveal(&shell, "confirmRun");
    shell.click(&item("confirmRun"));
    phase(&shell, "ended", Duration::from_secs(90));
    let r = rows(&shell);
    let kinds: Vec<(&str, &str, &str)> = r.iter().map(|r| (r[0].as_str(), r[1].as_str(), r[4].as_str())).collect();
    assert_eq!(
        kinds,
        [("step", "w", "pass"), ("write", "w", "done"), ("step", "c", "pass"), ("criterion", "c", "pass"), ("step", "r", "pass"), ("report", "r", "value")],
        "{r:?}"
    );
    assert_eq!((r[1][3].as_str(), r[1][5].as_str()), ("plc_main.run := 1", "Good"));
    assert_eq!(r[5][3], "plc_main.level = 0.9");
    assert!(r[0][6].contains(" – "), "a step's two moments: {:?}", r[0]);
    assert_eq!(shell.property(&item("runVerdict"), "text"), "passed, decided at r: the run passed its last step");
    let instance = shell.property(&item("runInstance"), "text");
    let pid = instance.strip_prefix("instance process ").and_then(|r| r.strip_suffix(", started by the run")).unwrap_or_else(|| panic!("{instance}"));
    assert!(pid.parse::<u32>().is_ok(), "{instance}");
    assert_eq!(shell.property(PANE, "phase"), "ended");
    let kept = shell.property(&item("runKept"), "text");
    let folder = kept.strip_prefix("kept in ").unwrap_or_else(|| panic!("{kept}")).to_string();
    assert!(t.dir.path().join(&folder).join("report.toml").is_file() || t.dir.path().join(&folder).is_dir(), "{folder}");
    shell.wait_for(&item("recordStanding"), "text", "unsigned");
    // Noted, then signed by a typed name: the standing and the signature as the report has them.
    reveal(&shell, "record");
    shell.set_property(&item("recordNote"), "text", "Held full throughout.");
    shell.click(&item("setNote"));
    shell.wait_for(&item("recordNoteShown"), "text", "Held full throughout.");
    shell.set_property(&item("signName"), "text", "Ana Lima");
    shell.click(&item("signRecord"));
    shell.wait_for(&item("recordStanding"), "text", "signed");
    let signatures = shell.property(&item("recordSignatures"), "text");
    let moment = signatures.strip_prefix("tester: Ana Lima, ").unwrap_or_else(|| panic!("{signatures}"));
    let b = moment.as_bytes();
    assert!(moment.len() == 23 && b[4] == b'-' && b[10] == b' ' && b[13] == b':' && b[19] == b'.' && moment.bytes().filter(u8::is_ascii_digit).count() == 17, "a moment on the plant's clock: {moment}");
    // Signed again in the same role: the report's refusal, with its kind.
    shell.click(&item("signRecord"));
    shell.wait_until(&item("recordError"), "text", Duration::from_secs(20), |e| e.starts_with("signed: "), "the refusal's kind");
}

#[test]
fn problems_an_edited_test_a_missing_tag_a_test_writing_nothing_and_a_stop_are_told_as_the_run_tells_them() {
    let t = Plant::new();
    let shell = t.start();
    shell.wait_for(&item("runStatus"), "text", "6 test file(s)");
    // A test with a problem: told at its place.
    check(&shell, "bad.test");
    phase(&shell, "problems", Duration::from_secs(30));
    assert!(shell.property(&item("runProblems"), "text").starts_with("bad.test:"), "{}", shell.property(&item("runProblems"), "text"));
    // Its writes listed while another member holds the project's instance: the limit names it.
    let other = t.other("supervisao");
    check(&shell, "w.test");
    phase(&shell, "confirm", Duration::from_secs(30));
    let limit = shell.property(&item("confirmLimit"), "text");
    assert!(limit.ends_with("the project's instance runs now; its members: supervisao"), "{limit}");
    // Then the test edited: the run refuses the confirmation and lists them again.
    let before = shell.property(&item("confirmFingerprint"), "text");
    std::fs::write(t.dir.path().join("w.test"), test_of("W", &format!("{WRITES}  step again write plc_main.run := 1\n"))).expect("edited");
    reveal(&shell, "confirmRun");
    shell.click(&item("confirmRun"));
    shell.wait_until(&item("runStatus"), "text", Duration::from_secs(60), |s| s == "the run asks to confirm its writes again", "confirmed again");
    assert_eq!(shell.property(PANE, "phase"), "confirm");
    assert!(shell.property(&item("runRefusals"), "text").starts_with("confirmation: "));
    assert_eq!(shell.property(&item("write1"), "text"), "write plc_main.run := 1", "the edited test's second write");
    assert_ne!(shell.property(&item("confirmFingerprint"), "text"), before);
    // Its project not loading as the run reads it: refused `project`, the same run offered again;
    // the project mended, run again as it was confirmed, its writes done.
    let saved = std::fs::read_to_string(t.dir.path().join("project.toml")).expect("the project");
    std::fs::write(t.dir.path().join("project.toml"), saved.replacen("version = 1", "version = 9", 1)).expect("a project of another version");
    reveal(&shell, "confirmRun");
    shell.click(&item("confirmRun"));
    phase(&shell, "again", Duration::from_secs(60));
    assert_eq!(shell.property(&item("runStatus"), "text"), "the run was refused for its project (exit 4): run it again");
    let refusals = shell.property(&item("runRefusals"), "text");
    assert!(refusals.starts_with("project: ") && refusals.contains("version 9"), "{refusals}");
    assert!(!shell.visible(&item("confirmRun")) && !shell.visible(&item("restartAndRun")) && !shell.visible(&item("runAsItRuns")));
    std::fs::write(t.dir.path().join("project.toml"), &saved).expect("the project mended");
    reveal(&shell, "runAgain");
    shell.click(&item("runAgain"));
    phase(&shell, "ended", Duration::from_secs(90));
    assert!(shell.property(&item("runVerdict"), "text").starts_with("passed"), "{}", shell.property(&item("runVerdict"), "text"));
    assert_eq!(rows(&shell).iter().filter(|r| r[0] == "write" && r[4] == "done").count(), 2, "{:?}", rows(&shell));
    // A test written for another session and for replay alone: refused with each reason, by kind.
    std::fs::write(t.dir.path().join("elsewhere.test"), test_of("E", "  portal \"another hall\"\n  modes replay\n  step r report plc_main.level\n")).expect("a test of another session");
    check(&shell, "elsewhere.test");
    phase(&shell, "ready", Duration::from_secs(30));
    reveal(&shell, "startRun");
    shell.click(&item("startRun"));
    phase(&shell, "refused", Duration::from_secs(60));
    let kinds: Vec<String> = shell.property(&item("runRefusals"), "text").lines().map(|l| l.split(": ").next().unwrap_or("").to_string()).collect();
    assert_eq!(kinds, ["session_name", "mode"], "each reason on its line");
    // A tag the session lacks: refused with its kind, nothing kept.
    check(&shell, "gone.test");
    phase(&shell, "confirm", Duration::from_secs(30));
    reveal(&shell, "confirmRun");
    shell.click(&item("confirmRun"));
    phase(&shell, "refused", Duration::from_secs(60));
    let refusals = shell.property(&item("runRefusals"), "text");
    assert!(refusals.starts_with("binding: "), "{refusals}");
    assert!(!shell.visible(&item("record")), "nothing kept");
    // A test writing nothing, run beside the other member holding the switch armed: no
    // confirmation, a plain run, the instance joined and its holder named; its record awaits the
    // signers the test names.
    other.arm();
    check(&shell, "none.test");
    phase(&shell, "ready", Duration::from_secs(30));
    assert!(!shell.visible(&item("confirmRun")) && !shell.visible(&item("confirmLimit")));
    reveal(&shell, "startRun");
    shell.click(&item("startRun"));
    phase(&shell, "ended", Duration::from_secs(90));
    assert!(shell.property(&item("runVerdict"), "text").starts_with("passed"));
    assert_eq!(shell.property(&item("runInstance"), "text"), format!("instance process {}, joined, its switch held by supervisao", other.pid()));
    shell.wait_for(&item("recordStanding"), "text", "awaiting tester, witness");
    // Noted: the standing as comissionador's own command then prints it, the same.
    reveal(&shell, "record");
    shell.set_property(&item("recordNote"), "text", "Beside another member.");
    shell.click(&item("setNote"));
    shell.wait_for(&item("recordNoteShown"), "text", "Beside another member.");
    assert_eq!(shell.property(&item("recordStanding"), "text"), "awaiting tester, witness");
    // Signed as witness, the role picked: the tester still awaited.
    shell.set_property(&item("signRole"), "currentIndex", "1");
    shell.wait_for(&item("signRole"), "currentText", "witness");
    shell.set_property(&item("signName"), "text", "Rui Costa");
    shell.click(&item("signRecord"));
    shell.wait_for(&item("recordStanding"), "text", "awaiting tester");
    let signatures = shell.property(&item("recordSignatures"), "text");
    assert!(signatures.starts_with("witness: Rui Costa, ") && signatures.len() == "witness: Rui Costa, ".len() + 23, "{signatures}");
    // A wait stopped: the step under way while it waits, then stopped, what the run made kept.
    check(&shell, "long.test");
    phase(&shell, "ready", Duration::from_secs(30));
    reveal(&shell, "startRun");
    shell.click(&item("startRun"));
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        let r = rows(&shell);
        if r.first().is_some_and(|r| r[0] == "step" && r[4] == "under way") {
            break;
        }
        assert!(Instant::now() < until, "the wait never shown under way: {r:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
    reveal(&shell, "stopRun");
    shell.click(&item("stopRun"));
    phase(&shell, "ended", Duration::from_secs(60));
    let r = rows(&shell);
    assert_eq!((r[0][1].as_str(), r[0][4].as_str()), ("hold", "stopped"), "{r:?}");
    let status = shell.property(&item("runStatus"), "text");
    assert!(status.starts_with("the run stopped before its end (exit "), "{status}");
    // The project edited while its instance runs. A test holding no switch: refused `edited`, then
    // run on the instance as it runs, by the person's choice.
    let mut f = std::fs::OpenOptions::new().append(true).open(t.dir.path().join("project.toml")).expect("the project");
    std::io::Write::write_all(&mut f, b"# edited while its instance runs\n").expect("an edit");
    check(&shell, "none.test");
    phase(&shell, "ready", Duration::from_secs(30));
    reveal(&shell, "startRun");
    shell.click(&item("startRun"));
    phase(&shell, "edited", Duration::from_secs(60));
    assert_eq!(shell.property(&item("runStatus"), "text"), "the project's instance runs other files than the run read: run again, run on it as it runs, or wait until it ends");
    assert!(shell.property(&item("runRefusals"), "text").starts_with("edited: "));
    assert!(!shell.visible(&item("restartAndRun")) && shell.visible(&item("runAgain")));
    reveal(&shell, "runAsItRuns");
    shell.click(&item("runAsItRuns"));
    phase(&shell, "ended", Duration::from_secs(90));
    assert!(shell.property(&item("runVerdict"), "text").starts_with("passed"), "{}", shell.property(&item("runVerdict"), "text"));
    assert_eq!(
        shell.property(&item("runInstance"), "text"),
        format!("instance process {}, joined, running other files of the project than the run read, its switch held by supervisao", other.pid())
    );
    // A writing test confirmed: refused `edited_hold` (the switch it would hold lets that version's
    // replies through), no run on it offered but the restart on the saved files; pressed, the pane
    // waits for the instance's other member to leave. The person moving on (another test checked)
    // ends the wait: that instance gone, nothing runs.
    check(&shell, "w.test");
    phase(&shell, "confirm", Duration::from_secs(30));
    reveal(&shell, "confirmRun");
    shell.click(&item("confirmRun"));
    phase(&shell, "held", Duration::from_secs(60));
    assert_eq!(shell.property(&item("runStatus"), "text"), "the run would hold the switch over an instance running other files than it read: restart it on the saved files and run");
    let refusals = shell.property(&item("runRefusals"), "text");
    assert!(refusals.starts_with("edited_hold: "), "{refusals}");
    assert!(!shell.visible(&item("runAsItRuns")) && !shell.visible(&item("runAgain")), "no run on it offered");
    let old = other.pid();
    reveal(&shell, "restartAndRun");
    shell.click(&item("restartAndRun"));
    phase(&shell, "waiting", Duration::from_secs(10));
    shell.wait_until(&item("runStatus"), "text", Duration::from_secs(20), |s| s == "waiting for the instance running the earlier version to end: its members supervisao", "its member named");
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(shell.property(PANE, "phase"), "waiting", "nothing run while the old instance runs");
    check(&shell, "none.test");
    phase(&shell, "ready", Duration::from_secs(30));
    drop(other);
    gone(old);
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(shell.property(PANE, "phase"), "ready", "no run once the wait was left");
    assert_eq!(shell.property(&item("runStatus"), "text"), "no write to confirm: ready to run");
    // Again over another instance running the project as it was: "Stop waiting" ends the wait, and
    // nothing runs once that instance is gone either.
    let other = t.other("supervisao");
    let mut f = std::fs::OpenOptions::new().append(true).open(t.dir.path().join("project.toml")).expect("the project");
    std::io::Write::write_all(&mut f, b"# edited again\n").expect("an edit");
    check(&shell, "w.test");
    phase(&shell, "confirm", Duration::from_secs(30));
    reveal(&shell, "confirmRun");
    shell.click(&item("confirmRun"));
    phase(&shell, "held", Duration::from_secs(60));
    reveal(&shell, "restartAndRun");
    shell.click(&item("restartAndRun"));
    shell.wait_until(&item("runStatus"), "text", Duration::from_secs(20), |s| s == "waiting for the instance running the earlier version to end: its members supervisao", "its member named");
    reveal(&shell, "stopWaiting");
    shell.click(&item("stopWaiting"));
    phase(&shell, "held", Duration::from_secs(10));
    let stopped = "stopped waiting: the run would hold the switch over an instance running other files than it read";
    assert_eq!(shell.property(&item("runStatus"), "text"), stopped);
    // Past the wait's next look (one a second), the instance still running: the line stays.
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!((shell.property(PANE, "phase"), shell.property(&item("runStatus"), "text")), ("held".to_string(), stopped.to_string()), "the wait ended");
    let old = other.pid();
    drop(other);
    gone(old);
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(shell.property(PANE, "phase"), "held", "no run once the wait was stopped");
    // A third time, the restart left alone: it waits while the instance runs the earlier files,
    // and once that instance has ended runs the test, as confirmed, on a fresh one.
    let other = t.other("supervisao");
    let mut f = std::fs::OpenOptions::new().append(true).open(t.dir.path().join("project.toml")).expect("the project");
    std::io::Write::write_all(&mut f, b"# edited a third time\n").expect("an edit");
    check(&shell, "w.test");
    phase(&shell, "confirm", Duration::from_secs(30));
    reveal(&shell, "confirmRun");
    shell.click(&item("confirmRun"));
    phase(&shell, "held", Duration::from_secs(60));
    reveal(&shell, "restartAndRun");
    shell.click(&item("restartAndRun"));
    shell.wait_until(&item("runStatus"), "text", Duration::from_secs(20), |s| s == "waiting for the instance running the earlier version to end: its members supervisao", "its member named");
    let old = other.pid();
    drop(other);
    phase(&shell, "ended", Duration::from_secs(90));
    assert!(shell.property(&item("runVerdict"), "text").starts_with("passed"), "{}", shell.property(&item("runVerdict"), "text"));
    let instance = shell.property(&item("runInstance"), "text");
    assert!(instance.ends_with(", started by the run") && !instance.contains(&old.to_string()), "a fresh instance on the saved files: {instance}");
    assert!(rows(&shell).iter().any(|r| r[0] == "write" && r[4] == "done"), "{:?}", rows(&shell));
}

#[test]
fn an_instance_started_on_files_saved_after_the_run_read_them_is_run_again_without_a_restart() {
    // A stand-in for portal's executable beside copies of Oficina's and comissionador's: at each of
    // the first two starts of an instance it saves an edit of the project file, then runs portal.
    // The instance so runs files saved after the run read them, the current ones.
    let bin = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder of executables");
    let window = bin.path().join("veredas-oficina");
    std::fs::copy(env!("CARGO_BIN_EXE_veredas-oficina"), &window).expect("the window copied");
    std::fs::copy(beside("veredas-comissionador"), bin.path().join("veredas-comissionador")).expect("comissionador copied");
    let log = bin.path().join("calls.log");
    let stand_in = format!(
        "#!/bin/sh\necho \"$$ $*\" >> {log}\nif [ \"$1\" = \"--instance\" ] && [ \"$(grep -c -- --instance {log})\" -le 2 ]; then printf '# saved as its instance started\\n' >> \"$2\"; fi\nexec {portal} \"$@\"\n",
        log = log.display(),
        portal = beside("veredas-portal").display()
    );
    std::fs::write(bin.path().join("veredas-portal"), stand_in).expect("the stand-in");
    std::process::Command::new("chmod").arg("755").arg(bin.path().join("veredas-portal")).status().expect("made executable");
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
    let bench = Bench::start(dir.path());
    std::fs::write(dir.path().join("project.toml"), project(&bench.endpoint)).expect("the project");
    std::fs::write(dir.path().join("n.test"), test_of("N", "  step r report plc_main.level\n")).expect("a test writing nothing");
    std::fs::write(dir.path().join("w.test"), test_of("W", WRITES)).expect("the writing test");
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let home_s = home.path().display().to_string();
    let shell = Shell::start_exe(&window, &[dir.path().to_str().expect("a UTF-8 path")], &[("HOME", &home_s)], &[]);
    shell.invoke("oficina/area", "showRuns", &[]);
    shell.wait_for(&item("runStatus"), "text", "2 test file(s)");
    // A test writing nothing: refused `edited`, told as other files than the run read (not an
    // earlier version), run again offered beside the run on it as it runs; run again, it joins.
    check(&shell, "n.test");
    phase(&shell, "ready", Duration::from_secs(30));
    reveal(&shell, "startRun");
    shell.click(&item("startRun"));
    phase(&shell, "edited", Duration::from_secs(60));
    assert_eq!(shell.property(&item("runStatus"), "text"), "the project's instance runs other files than the run read: run again, run on it as it runs, or wait until it ends");
    assert!(shell.visible(&item("runAgain")) && shell.visible(&item("runAsItRuns")));
    let calls = std::fs::read_to_string(&log).expect("the stand-in's calls");
    let pid: u32 = calls.split_whitespace().next().and_then(|p| p.parse().ok()).unwrap_or_else(|| panic!("{calls}"));
    reveal(&shell, "runAgain");
    shell.click(&item("runAgain"));
    phase(&shell, "ended", Duration::from_secs(90));
    assert!(shell.property(&item("runVerdict"), "text").starts_with("passed"), "{}", shell.property(&item("runVerdict"), "text"));
    assert_eq!(shell.property(&item("runInstance"), "text"), format!("instance process {pid}, joined"));
    // That instance ended (its last member gone, its grace over), a writing test confirmed: refused
    // `edited_hold`; the restart pressed finds the instance on the saved files and runs at once.
    gone(pid);
    check(&shell, "w.test");
    phase(&shell, "confirm", Duration::from_secs(30));
    reveal(&shell, "confirmRun");
    shell.click(&item("confirmRun"));
    phase(&shell, "held", Duration::from_secs(60));
    assert_eq!(shell.property(&item("runStatus"), "text"), "the run would hold the switch over an instance running other files than it read: restart it on the saved files and run");
    let calls = std::fs::read_to_string(&log).expect("the stand-in's calls");
    let second: u32 = calls.lines().nth(1).and_then(|l| l.split_whitespace().next()).and_then(|p| p.parse().ok()).unwrap_or_else(|| panic!("{calls}"));
    reveal(&shell, "restartAndRun");
    shell.click(&item("restartAndRun"));
    phase(&shell, "ended", Duration::from_secs(90));
    assert!(shell.property(&item("runVerdict"), "text").starts_with("passed"), "{}", shell.property(&item("runVerdict"), "text"));
    assert_eq!(shell.property(&item("runInstance"), "text"), format!("instance process {second}, joined"), "the instance on the saved files, not restarted");
    assert!(rows(&shell).iter().any(|r| r[0] == "write" && r[4] == "done"), "{:?}", rows(&shell));
}

/// The TOML blocks of a reference in `docs/`, in order.
fn toml_blocks(name: &str) -> Vec<String> {
    let doc = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs").join(name)).expect("the reference");
    doc.split("```toml\n").skip(1).map(|b| b.split("\n```").next().expect("a block").to_string()).collect()
}

#[test]
fn the_session_s_replies_are_listed_and_a_project_arming_its_switch_runs_with_no_confirmation() {
    beside("veredas-comissionador");
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
    std::fs::write(dir.path().join("channel.toml"), &toml_blocks("channel-schema.md")[0]).expect("the channel");
    std::fs::write(dir.path().join("catalog.toml"), &toml_blocks("controller-schema.md")[0]).expect("the catalog");
    // The project arms its switch itself; its channel answers every announcement. Only checked:
    // `writes` starts no session, so nothing is reached.
    let project = project("opc.tcp://127.0.0.1:1/").replace("writes_armed = false", "writes_armed = true")
        + "\n[[channel]]\nsource_id = \"sorter\"\nrole = \"connect\"\nhost = \"127.0.0.1\"\nport = 1\nchannel = \"channel.toml\"\ncatalog = \"catalog.toml\"\nreplies = [ { on = \"announce\", send = \"answer\", fields = [ { name = \"item\", from = \"item\" }, { name = \"dest\", value = 4 }, { name = \"flag\", value = 1 } ] } ]\n";
    std::fs::write(dir.path().join("project.toml"), project).expect("the project");
    std::fs::write(dir.path().join("w.test"), test_of("W", WRITES)).expect("the writing test");
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let home_s = home.path().display().to_string();
    let shell = Shell::start(&[dir.path().to_str().expect("a UTF-8 path")], &[("HOME", &home_s)]);
    shell.invoke("oficina/area", "showRuns", &[]);
    shell.wait_for(&item("runStatus"), "text", "1 test file(s)");
    check(&shell, "w.test");
    phase(&shell, "ready", Duration::from_secs(30));
    assert_eq!(shell.property(&item("runStatus"), "text"), "the project arms its switch itself: ready to run, no confirmation asked");
    assert_eq!(shell.property(&item("confirmHeading"), "text"), "Its gated writes and the session's replies: the project arms its switch itself, so none is confirmed.");
    assert_eq!(shell.property(&item("write0"), "text"), "write plc_main.run := 1");
    assert_eq!(shell.property(&item("reply0"), "text"), "sorter: on announce reply answer(item: from item, dest: \"4\", flag: \"1\")");
    assert!(shell.visible(&item("startRun")) && !shell.visible(&item("confirmRun")) && !shell.visible(&item("confirmLimit")));
}

#[test]
fn a_run_s_output_out_of_its_reference_is_said_after_it_ends_and_a_record_not_kept_says_why() {
    // A stand-in for comissionador's executable, beside a copy of Oficina's: a run printing a
    // format of another version, and one ending with its record not kept.
    let bin = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder of executables");
    let window = bin.path().join("veredas-oficina");
    std::fs::copy(env!("CARGO_BIN_EXE_veredas-oficina"), &window).expect("the window copied");
    let stand_in = r#"#!/bin/sh
case "$1" in
  note) echo '{"format": "veredas-record-change", "version": 1, "folder": "'"$2"'", "note": "set by the stand-in", "signatures": [], "awaiting": [], "standing": "unsigned"}' ;;
  writes) echo '{"format": "veredas-gated-writes", "version": 1, "test": "T", "session": "s", "writes": [], "replies": [], "fingerprint": null, "project_arms": false}' ;;
  run)
    case "$2" in
      v2.test) echo '{"format": "veredas-run-events", "version": 2, "event": "run", "file": "v2.test", "project": "project.toml", "mode": "live"}'; sleep 1 ;;
      mid.test)
        echo '{"format": "veredas-run-events", "version": 1, "event": "run", "file": "mid.test", "project": "project.toml", "mode": "live"}'
        echo '{"event": "step_ended", "step": "s", "attempt": 1, "outcome": "pass", "detail": "d", "from": "x"}'
        echo '{"event": "kept", "folder": "runs/T/0001"}' ;;
      kept.test)
        echo '{"format": "veredas-run-events", "version": 1, "event": "run", "file": "kept.test", "project": "project.toml", "mode": "live"}'
        echo '{"event": "ended", "verdict": "passed", "decided_at": null, "reason": "nothing to do"}'
        echo '{"event": "kept", "folder": "runs/T/0002"}' ;;
      lost.test)
        echo '{"format": "veredas-run-events", "version": 1, "event": "run", "file": "lost.test", "project": "project.toml", "mode": "live"}'
        echo '{"event": "ended", "verdict": "passed", "decided_at": null, "reason": "nothing to do"}'
        echo '{"event": "not_kept", "reason": "runs/T/0001: Permission denied (os error 13)"}'
        exit 5 ;;
    esac ;;
esac
"#;
    let exe = bin.path().join("veredas-comissionador");
    std::fs::write(&exe, stand_in).expect("the stand-in");
    std::process::Command::new("chmod").arg("755").arg(&exe).status().expect("made executable");
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
    std::fs::write(dir.path().join("project.toml"), "format = \"veredas-project\"\nversion = 1\nname = \"p\"\n").expect("a project");
    for t in ["v2.test", "mid.test", "kept.test", "lost.test"] {
        std::fs::write(dir.path().join(t), test_of("T", "  step r report x\n")).expect("a test");
    }
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let home_s = home.path().display().to_string();
    let shell = Shell::start_exe(&window, &[dir.path().to_str().expect("a UTF-8 path")], &[("HOME", &home_s)], &[]);
    shell.invoke("oficina/area", "showRuns", &[]);
    shell.wait_for(&item("runStatus"), "text", "4 test file(s)");
    // A report the pane cannot read: version 2, kept by the stand-in's run.
    std::fs::create_dir_all(dir.path().join("runs/T/0002")).expect("the kept folder");
    std::fs::write(dir.path().join("runs/T/0002/report.toml"), "format = \"veredas-report\"\nversion = 2\n").expect("a report of another version");
    // Another version of the run's format: refused, and said still once the run has ended.
    check(&shell, "v2.test");
    phase(&shell, "ready", Duration::from_secs(30));
    reveal(&shell, "startRun");
    shell.click(&item("startRun"));
    phase(&shell, "unread", Duration::from_secs(30));
    assert_eq!(
        shell.property(&item("runStatus"), "text"),
        "the run's output is not read past: `veredas-run-events` version 2 is not `veredas-run-events` version 1: this Oficina reads that one alone (exit 0)"
    );
    // A line out of the reference's shape partway: the reading stops there, said after the end,
    // the folder after it never taken.
    check(&shell, "mid.test");
    phase(&shell, "ready", Duration::from_secs(30));
    reveal(&shell, "startRun");
    shell.click(&item("startRun"));
    phase(&shell, "unread", Duration::from_secs(30));
    let status = shell.property(&item("runStatus"), "text");
    assert!(status.starts_with("the run's output is not read past: no text `to` in ") && status.ends_with(" (exit 0)"), "{status}");
    assert!(!shell.visible(&item("record")), "the folder after it not taken");
    // A kept report the pane cannot read: why, no standing and no signature shown; a note made
    // all the same, the engine's answer shown.
    check(&shell, "kept.test");
    phase(&shell, "ready", Duration::from_secs(30));
    reveal(&shell, "startRun");
    shell.click(&item("startRun"));
    phase(&shell, "ended", Duration::from_secs(30));
    shell.wait_for(&item("recordError"), "text", "`veredas-report` version 2 is not `veredas-report` version 1: this Oficina reads that one alone");
    assert_eq!(shell.property(&item("recordStanding"), "text"), "");
    assert!(!shell.visible(&item("recordSignatures")));
    reveal(&shell, "record");
    shell.set_property(&item("recordNote"), "text", "n");
    shell.click(&item("setNote"));
    shell.wait_for(&item("recordNoteShown"), "text", "set by the stand-in");
    assert_eq!(shell.property(&item("recordStanding"), "text"), "unsigned");
    assert_eq!(shell.property(&item("recordError"), "text"), "");
    // A record not kept: why, beside the verdict.
    check(&shell, "lost.test");
    phase(&shell, "ready", Duration::from_secs(30));
    reveal(&shell, "startRun");
    shell.click(&item("startRun"));
    phase(&shell, "ended", Duration::from_secs(30));
    assert_eq!(shell.property(&item("runVerdict"), "text"), "passed: nothing to do");
    assert_eq!(shell.property(&item("runNotKept"), "text"), "not kept: runs/T/0001: Permission denied (os error 13)");
    assert!(!shell.visible(&item("record")), "no record to note or sign");
    assert_eq!(shell.property(&item("runStatus"), "text"), "the run ended passed (exit 5)");
}

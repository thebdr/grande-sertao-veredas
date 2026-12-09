//! Session control and health (C-254), driven through the window as a person drives it, on real
//! portal instances: the session pane starts the project's instance or joins the one that runs,
//! as the window's one member `oficina` that the logs pane reads through too, leaves it, and
//! watches it every second (the instance's process, release, members and switch; the session's
//! sources with their state, count, last arrival, last stamp and history; its counters); an
//! instance running an earlier version of the project's files is joined only by a person's
//! choice, waited out, or restarted from the saved files when the window is its only member.
//!
//! Portal's executable must be built in the same build folder (`cargo build -p veredas-portal
//! --bin veredas-portal`, under the engine lock): the test says so if it is not.
#![cfg(target_os = "linux")]

mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::Shell;
use veredas_portal::shared::{self, OpenOptions};

/// Two logs, one stamped, and a rule.
const PROJECT: &str = "\
format = \"veredas-project\"
version = 1
name = \"the session\"

[[log]]
id = \"plant\"
display_name = \"The plant\"
file = \"plant.log\"
timestamp = { pattern = \"^(?P<ts>\\\\d{4}-\\\\d{2}-\\\\d{2} \\\\d{2}:\\\\d{2}:\\\\d{2})\", formats = [\"%Y-%m-%d %H:%M:%S\"] }

[[log]]
id = \"line\"
file = \"line.log\"

[[rule]]
name = \"readings\"
pattern = \"temp=(?P<temp>[0-9.]+)\"
types = { temp = \"float\" }
";

/// Portal's executable beside Oficina's, where the window looks for it.
fn portal() -> PathBuf {
    let exe = Path::new(env!("CARGO_BIN_EXE_veredas-oficina"));
    let portal = exe.with_file_name("veredas-portal");
    assert!(portal.is_file(), "portal's executable is not built beside Oficina's ({}): cargo build -p veredas-portal --bin veredas-portal", portal.display());
    portal
}

fn append(log: &Path, lines: &[&str]) {
    let mut f = std::fs::OpenOptions::new().append(true).open(log).expect("the log");
    for l in lines {
        f.write_all(l.as_bytes()).expect("a line");
        f.write_all(b"\n").expect("its end");
    }
    f.flush().expect("flushed");
}

/// A project folder with its two logs, empty, and a home of the test's own (the instance's
/// rendezvous lives there, apart from the machine's).
struct Plant {
    dir: tempfile::TempDir,
    home: tempfile::TempDir,
}

/// Another user of the project (supervisão's host, a test run): its membership of the instance,
/// held on a runtime of its own until dropped.
struct Other {
    joined: Option<shared::Joined>,
    rt: tokio::runtime::Runtime,
}

impl Other {
    fn pid(&self) -> u32 {
        self.joined.as_ref().expect("joined").instance.pid
    }

    /// Leave: the membership's connection closed.
    fn leave(&mut self) {
        let joined = self.joined.take();
        self.rt.block_on(async move { drop(joined) });
    }
}

impl Plant {
    fn new() -> Plant {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
        std::fs::write(dir.path().join("project.toml"), PROJECT).expect("the project");
        for log in ["plant.log", "line.log"] {
            std::fs::write(dir.path().join(log), "").expect("a log");
        }
        Plant { dir, home: tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home") }
    }

    fn project(&self) -> PathBuf {
        self.dir.path().join("project.toml")
    }

    fn log(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn start(&self) -> Shell {
        let cache = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache"))).expect("a cache folder");
        let (home, cache) = (self.home.path().display().to_string(), cache.display().to_string());
        let shell = Shell::start(&[self.dir.path().to_str().expect("a UTF-8 path")], &[("HOME", &home), ("XDG_CACHE_HOME", &cache)]);
        shell.invoke("oficina/area", "showSession", &[]);
        shell
    }

    fn instances(&self) -> PathBuf {
        self.home.path().join(".local/state/veredas/portal")
    }

    /// The project's instance joined by another user named `name`, started when none runs.
    fn other(&self, name: &str) -> Other {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().expect("a runtime");
        let mut opts = OpenOptions::new(name);
        opts.dir = Some(self.instances());
        let joined = rt.block_on(shared::open(&self.project(), &portal(), &opts)).expect("the other user joins");
        Other { joined: Some(joined), rt }
    }

    /// A field of the instance's rendezvous file this home holds, as written.
    fn rendezvous(&self, key: &str) -> Option<String> {
        let file = std::fs::read_dir(self.instances()).ok()?.filter_map(Result::ok).map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "toml"))?;
        let text = std::fs::read_to_string(file).ok()?;
        text.lines().find_map(|l| l.strip_prefix(&format!("{key} = "))).map(|v| v.trim().trim_matches('"').to_string())
    }

    fn instance_pid(&self) -> Option<u32> {
        self.rendezvous("pid").and_then(|v| v.parse().ok())
    }

    /// The members the instance lists, by name, asked of the instance itself with its token.
    fn members(&self) -> Vec<String> {
        let (address, token) = (self.rendezvous("address").expect("its address"), self.rendezvous("token").expect("its token"));
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
        let instance = rt.block_on(veredas_portal::peer::PeerClient::new(address).with_token(token).instance()).expect("the instance answers");
        instance.members.into_iter().map(|m| m.name).collect()
    }
}

fn running(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists() && !std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default().contains(") Z ")
}

fn wait_gone(pid: u32, within: Duration) {
    let until = Instant::now() + within;
    while running(pid) {
        assert!(Instant::now() < until, "the instance {pid} still runs");
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The page as the pane draws it: its members (name, joined, holds the switch armed), its sources
/// (each cell's text) and its counters (label, value).
#[derive(Debug)]
struct Page {
    members: Vec<(String, String, bool)>,
    sources: Vec<Vec<String>>,
    counters: Vec<(String, String)>,
}

impl Page {
    fn counter(&self, label: &str) -> &str {
        self.counters.iter().find(|(l, _)| l == label).map(|(_, v)| v.as_str()).unwrap_or_else(|| panic!("no counter {label}: {self:?}"))
    }

    fn source(&self, first_cell: &str) -> &[String] {
        self.sources.iter().find(|s| s[0] == first_cell).map(Vec::as_slice).unwrap_or_else(|| panic!("no source {first_cell}: {self:?}"))
    }

    fn member_names(&self) -> Vec<&str> {
        self.members.iter().map(|m| m.0.as_str()).collect()
    }
}

fn page(shell: &Shell) -> Page {
    shell.invoke("oficina/sessionPane", "describe", &[]);
    let v: serde_json::Value = serde_json::from_str(&shell.property("oficina/sessionPane", "drawnJson")).expect("the page");
    let strings = |r: &serde_json::Value| r.as_array().expect("a row").iter().map(|c| c.as_str().map(str::to_string).unwrap_or_else(|| c.to_string())).collect::<Vec<_>>();
    Page {
        members: v["members"].as_array().expect("members").iter().map(|m| (m[0].as_str().expect("a name").to_string(), m[1].as_str().expect("a time").to_string(), m[2].as_bool().expect("a flag"))).collect(),
        sources: v["sources"].as_array().expect("sources").iter().map(strings).collect(),
        counters: v["counters"].as_array().expect("counters").iter().map(|c| (c[0].as_str().expect("a label").to_string(), c[1].as_str().expect("a value").to_string())).collect(),
    }
}

/// The page once `ok` holds of it, read again as the pane refreshes.
fn wait_page(shell: &Shell, within: Duration, what: &str, ok: impl Fn(&Page) -> bool) -> Page {
    let until = Instant::now() + within;
    loop {
        let p = page(shell);
        if ok(&p) {
            return p;
        }
        assert!(Instant::now() < until, "the page never showed {what}: {p:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn status(shell: &Shell, within: Duration, expected: &str) {
    shell.wait_until("oficina/sessionStatus", "text", within, |s| s == expected, expected);
}

/// A UTC moment to the second, as the pane writes a member's joining and the instance's start.
fn is_moment(s: &str) -> bool {
    let b = s.as_bytes();
    s.len() == 20 && b[4] == b'-' && b[10] == b'T' && b[19] == b'Z' && s[..4].bytes().all(|c| c.is_ascii_digit())
}

#[test]
fn a_session_is_started_watched_and_left_and_the_logs_pane_reads_through_the_same_membership() {
    portal();
    let t = Plant::new();
    let shell = t.start();
    let project = t.project().canonicalize().expect("the project's path").display().to_string();
    let shown = t.project().display().to_string();
    // No instance runs: the pane says so and offers to start one.
    status(&shell, Duration::from_secs(20), &format!("no portal instance of {shown} runs"));
    assert_eq!(shell.property("oficina/sessionJoin", "text"), "Start");
    assert!(!shell.visible("oficina/sessionLeave"), "nothing to leave");
    shell.click("oficina/sessionJoin");
    status(&shell, Duration::from_secs(40), &format!("joined the portal instance of {shown} (started here)"));
    let pid = t.instance_pid().expect("the instance's rendezvous");
    // The instance as it answers: its process, its release, its start, its switch; the window its
    // one member.
    let instance = shell.wait_until("oficina/sessionInstance", "text", Duration::from_secs(10), |s| !s.is_empty(), "the instance");
    let prefix = format!("process {pid}, portal {}, since ", veredas_portal::shared::PORTAL_VERSION);
    assert!(instance.starts_with(&prefix) && instance.ends_with(", writes disarmed"), "{instance}");
    assert!(is_moment(&instance[prefix.len()..prefix.len() + 20]), "{instance}");
    let p = wait_page(&shell, Duration::from_secs(10), "the window as the one member and both sources", |p| p.members.len() == 1 && p.sources.len() == 2);
    assert_eq!(p.member_names(), ["oficina"]);
    assert!(is_moment(&p.members[0].1) && !p.members[0].2, "{p:?}");
    assert_eq!(t.members(), ["oficina"]);
    shell.wait_until("oficina/sessionLine", "text", Duration::from_secs(10), |s| s.starts_with("session the session, running since "), "the session's line");
    // Each source before anything arrived: its name (and id where they differ), kind, waiting,
    // nothing counted, never arrived, no stamp.
    let p = page(&shell);
    assert_eq!(p.source("The plant (plant)")[1..6], ["log", "waiting", "0", "never", ""]);
    assert_eq!(p.source("line")[1..6], ["log", "waiting", "0", "never", ""]);
    // Lines written: each source live with its count and last arrival, the stamped log's last
    // stamp on the plant's clock; the session's counters count them.
    append(&t.log("plant.log"), &["2026-12-09 10:00:00 temp=21.5", "2026-12-09 10:00:07 temp=21.7"]);
    append(&t.log("line.log"), &["hello"]);
    let p = wait_page(&shell, Duration::from_secs(20), "the lines counted", |p| p.source("The plant (plant)")[3] == "2" && p.source("line")[3] == "1" && p.counter("Lines read") == "3");
    let plant = p.source("The plant (plant)");
    assert_eq!(plant[2], "live");
    assert!(plant[4].ends_with(" s ago"), "{plant:?}");
    assert_eq!(plant[5], "2026-12-09 10:00:07");
    let line = p.source("line");
    assert_eq!((line[2].as_str(), line[5].as_str()), ("live", ""));
    for label in ["Polls", "Messages", "Rows stored", "Values refused", "Store errors", "Live frames", "Pump passes", "Rows let go by the window", "Fault copies", "Last fault copy", "Last error", "Samples stored", "Store size", "Type conflicts", "Recording"] {
        p.counter(label);
    }
    assert_eq!(p.counter("Store errors"), "0");
    assert_eq!(p.counter("Last error"), "none");
    // Refreshed every second: the count of refreshes moves while the person watches.
    let before: i64 = shell.property("oficina/sessionPane", "refreshed").parse().expect("a count");
    shell.wait_until("oficina/sessionPane", "refreshed", Duration::from_secs(10), |s| s.parse::<i64>().is_ok_and(|n| n >= before + 2), "two refreshes more");
    // The logs pane trails through the same membership: still one member.
    shell.invoke("oficina/area", "showLogs", &[]);
    shell.click("oficina/trailLogs");
    shell.wait_until("oficina/trailStatus", "text", Duration::from_secs(40), |s| s == format!("trailing 2 logs (plant, line) of {shown} (started here)"), "trailing through the session's membership");
    assert_eq!(t.members(), ["oficina"], "one membership for both panes");
    // Leave: the logs' reading ends with the membership, and the instance, its last member gone,
    // stops after its grace; the pane says none runs.
    shell.invoke("oficina/area", "showSession", &[]);
    shell.click("oficina/sessionLeave");
    shell.wait_for("oficina/sessionNote", "text", "left the portal instance");
    shell.wait_until("oficina/trailStatus", "text", Duration::from_secs(10), |s| s == "left the portal instance", "the trail ended with the membership");
    wait_gone(pid, Duration::from_secs(40));
    status(&shell, Duration::from_secs(20), &format!("no portal instance of {shown} runs"));
    assert!(page(&shell).sources.is_empty(), "no health shown once left");
    // Trailing again from the logs pane joins anew: the session pane shows the membership.
    shell.invoke("oficina/area", "showLogs", &[]);
    shell.click("oficina/trailLogs");
    status(&shell, Duration::from_secs(40), &format!("joined the portal instance of {shown} (started here)"));
    let again = t.instance_pid().expect("a new instance");
    assert_ne!(again, pid);
    assert!(project.ends_with("project.toml"));
    drop(shell);
    wait_gone(again, Duration::from_secs(40));
}

#[test]
fn an_instance_already_running_is_shown_and_joined_beside_its_other_member() {
    portal();
    let t = Plant::new();
    let mut other = t.other("supervisao");
    let pid = other.pid();
    let shell = t.start();
    let shown = t.project().display().to_string();
    status(&shell, Duration::from_secs(20), &format!("a portal instance of {shown} runs"));
    assert_eq!(shell.property("oficina/sessionJoin", "text"), "Join");
    // Not joined, its members as it lists them.
    let p = wait_page(&shell, Duration::from_secs(10), "the other member", |p| p.members.len() == 1);
    assert_eq!(p.member_names(), ["supervisao"]);
    assert!(p.sources.is_empty(), "no health before joining");
    assert!(shell.property("oficina/sessionInstance", "text").starts_with(&format!("process {pid}, ")));
    shell.click("oficina/sessionJoin");
    status(&shell, Duration::from_secs(40), &format!("joined the portal instance of {shown} (joined)"));
    wait_page(&shell, Duration::from_secs(10), "both members", |p| p.member_names() == ["supervisao", "oficina"]);
    assert!(!shell.visible("oficina/restart"), "no restart: it runs the files as they are");
    // Left, the instance runs on for its other member.
    shell.click("oficina/sessionLeave");
    status(&shell, Duration::from_secs(20), &format!("a portal instance of {shown} runs"));
    wait_page(&shell, Duration::from_secs(10), "the other member alone", |p| p.member_names() == ["supervisao"]);
    assert!(running(pid));
    assert_eq!(t.members(), ["supervisao"]);
    // Its last member gone, it stops; the pane says none runs.
    other.leave();
    wait_gone(pid, Duration::from_secs(40));
    status(&shell, Duration::from_secs(20), &format!("no portal instance of {shown} runs"));
}

/// The project's file edited while its instance runs: the instance runs an earlier version.
fn edit(t: &Plant) {
    let mut f = std::fs::OpenOptions::new().append(true).open(t.project()).expect("the project");
    f.write_all(b"# edited while its instance runs\n").expect("an edit");
}

#[test]
fn an_instance_of_an_earlier_version_is_joined_by_choice_and_restarted_from_the_saved_files_when_alone() {
    portal();
    let t = Plant::new();
    let mut other = t.other("comissionador");
    let pid = other.pid();
    edit(&t);
    let shell = t.start();
    let shown = t.project().display().to_string();
    status(&shell, Duration::from_secs(20), &format!("a portal instance of {shown} runs an earlier version of its files"));
    assert!(!shell.visible("oficina/sessionJoin"), "no plain join: a choice");
    assert!(shell.visible("oficina/joinAsItRuns") && shell.visible("oficina/waitUntilItEnds"));
    wait_page(&shell, Duration::from_secs(10), "its member", |p| p.member_names() == ["comissionador"]);
    shell.click("oficina/joinAsItRuns");
    status(&shell, Duration::from_secs(40), &format!("joined the portal instance of {shown} (joined)"));
    // Joined to it: the pane says it runs an earlier version, and no restart while another member
    // uses it.
    shell.wait_until(
        "oficina/earlierNotice",
        "text",
        Duration::from_secs(10),
        |s| s == "It runs an earlier version of the project's files: a saved change takes effect when it restarts. No restart while other members use it.",
        "the notice with others",
    );
    assert!(!shell.visible("oficina/restart"));
    // The other member leaves: the window alone, a restart offered.
    other.leave();
    shell.wait_until("oficina/earlierNotice", "text", Duration::from_secs(20), |s| s == "It runs an earlier version of the project's files: a saved change takes effect when it restarts.", "the notice alone");
    shell.wait_for("oficina/restart", "visible", "true");
    shell.click("oficina/restart");
    shell.wait_for("oficina/sessionNote", "text", "restarting with the saved files");
    // The old instance stops after its grace and one is started from the files on disk.
    wait_gone(pid, Duration::from_secs(40));
    status(&shell, Duration::from_secs(60), &format!("joined the portal instance of {shown} (started here)"));
    let fresh = t.instance_pid().expect("a fresh instance");
    assert_ne!(fresh, pid);
    assert!(!shell.visible("oficina/earlierNotice"), "it runs the saved files");
    assert_eq!(t.members(), ["oficina"]);
    drop(shell);
    wait_gone(fresh, Duration::from_secs(40));
}

#[test]
fn an_instance_of_an_earlier_version_is_waited_out_and_one_started_from_the_files() {
    portal();
    let t = Plant::new();
    let mut other = t.other("comissionador");
    let pid = other.pid();
    edit(&t);
    let shell = t.start();
    let shown = t.project().display().to_string();
    status(&shell, Duration::from_secs(20), &format!("a portal instance of {shown} runs an earlier version of its files"));
    // Waiting, then not: stopping the wait leaves the choice as it was.
    shell.click("oficina/waitUntilItEnds");
    status(&shell, Duration::from_secs(10), &format!("waiting for the portal instance of {shown} to end"));
    assert_eq!(shell.property("oficina/sessionLeave", "text"), "Stop waiting");
    shell.click("oficina/sessionLeave");
    shell.wait_for("oficina/sessionNote", "text", "stopped waiting");
    status(&shell, Duration::from_secs(10), &format!("a portal instance of {shown} runs an earlier version of its files"));
    assert_eq!(t.members(), ["comissionador"], "never joined while waiting");
    shell.click("oficina/waitUntilItEnds");
    status(&shell, Duration::from_secs(10), &format!("waiting for the portal instance of {shown} to end"));
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(t.members(), ["comissionador"], "still waiting, not joined");
    // Its member leaves, it stops, and the window starts one from the files and joins it.
    other.leave();
    wait_gone(pid, Duration::from_secs(40));
    status(&shell, Duration::from_secs(60), &format!("joined the portal instance of {shown} (started here)"));
    let fresh = t.instance_pid().expect("a fresh instance");
    assert_ne!(fresh, pid);
    assert!(!shell.visible("oficina/earlierNotice"));
    drop(shell);
    wait_gone(fresh, Duration::from_secs(40));
}

#[test]
fn a_folder_with_no_project_file_says_so_and_offers_nothing_to_start() {
    portal();
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder");
    std::fs::write(dir.path().join("bench.toml"), "format = \"veredas-bench\"\nversion = 1\n").expect("a TOML file of another format");
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let home_s = home.path().display().to_string();
    let shell = Shell::start(&[dir.path().to_str().expect("a UTF-8 path")], &[("HOME", &home_s)]);
    shell.invoke("oficina/area", "showSession", &[]);
    status(&shell, Duration::from_secs(20), &format!("no project file (a TOML file stamped veredas-project) in {}", dir.path().display()));
    assert_eq!(shell.property("oficina/sessionJoin", "enabled"), "false");
    assert!(!home.path().join(".local/state/veredas/portal").exists(), "no instance started");
}

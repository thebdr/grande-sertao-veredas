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

use crate::common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;

use common::Shell;
use veredas_oficina::session::{moment, size};
use veredas_portal::peer::PeerClient;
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

/// The same project, its sources taken for idle after a second of silence (a state with portal's
/// detail), its session recorded to the drive in files of at most a MiB.
fn idle_project() -> String {
    PROJECT.replace("name = \"the session\"\n", "name = \"the session\"\n\n[session]\nidle_after_ms = 1000\nrecord = { dir = \"rec\", max_mb = 1 }\n")
}

/// The same project, its session started at the start of 2026, so a log's lines stamped since are
/// its history, read before the session is live.
fn history_project() -> String {
    PROJECT.replace("name = \"the session\"\n", "name = \"the session\"\n\n[session]\nstart = \"2026-01-01\"\n")
}

/// Now on the unix clock, in milliseconds.
fn now_ms() -> i64 {
    i64::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("after 1970").as_millis()).expect("a time")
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

    /// Hold the instance's write switch armed, as a member may.
    fn arm(&self) {
        let j = self.joined.as_ref().expect("joined");
        let arming = self.rt.block_on(j.client.arm(j.membership.id(), true)).expect("armed");
        assert!(arming.armed);
    }

    /// Leave: the membership's connection closed.
    fn leave(&mut self) {
        let joined = self.joined.take();
        self.rt.block_on(async move { drop(joined) });
    }
}

impl Plant {
    fn new() -> Plant {
        Plant::with(PROJECT)
    }

    fn with(project: &str) -> Plant {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
        std::fs::write(dir.path().join("project.toml"), project).expect("the project");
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

    /// The window on the project, as it opens.
    fn open(&self) -> Shell {
        let cache = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache"))).expect("a cache folder");
        let (home, cache) = (self.home.path().display().to_string(), cache.display().to_string());
        Shell::start(&[self.dir.path().to_str().expect("a UTF-8 path")], &[("HOME", &home), ("XDG_CACHE_HOME", &cache)])
    }

    /// The window on the project, its session tab brought in front.
    fn start(&self) -> Shell {
        let shell = self.open();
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

    /// The instance's client, with the token its rendezvous holds.
    fn client(&self) -> PeerClient {
        PeerClient::new(self.rendezvous("address").expect("its address")).with_token(self.rendezvous("token").expect("its token"))
    }

    fn block<T>(f: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime").block_on(f)
    }

    /// The members the instance lists, by name, asked of the instance itself with its token.
    fn members(&self) -> Vec<String> {
        let instance = Plant::block(self.client().instance()).expect("the instance answers");
        instance.members.into_iter().map(|m| m.name).collect()
    }

    /// The session's snapshot as the instance serves it.
    fn served(&self) -> serde_json::Value {
        Plant::block(self.client().snapshot()).expect("the session answers").as_served
    }

    /// How many lines the instance keeps of `log`.
    fn kept(&self, log: &str) -> usize {
        Plant::block(self.client().log_lines(log, None, None)).map_or(0, |l| l.lines.len())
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


/// The first cell of a source's row: its display name, with its id where they differ.
fn row_name(source: &Value) -> String {
    let (id, name) = (source["id"].as_str().expect("an id"), source["display_name"].as_str().expect("a name"));
    if id == name { id.to_string() } else { format!("{name} ({id})") }
}

/// What the page draws checked against the session as the instance serves it, read before and
/// after a refresh made after the first read: every count and age lies between the two reads (a
/// count only grows, an age only grows once its source is silent), every word, state, stamp and
/// history is one of the two reads'. Tried again a few times, as a state or the store's size may
/// move between two reads; the page as checked.
fn check_page(shell: &Shell, t: &Plant) -> Page {
    const COUNTS: [(&str, &str); 12] = [
        ("Lines read", "/counters/lines"),
        ("Polls", "/counters/polls"),
        ("Messages", "/counters/messages"),
        ("Rows stored", "/counters/rows"),
        ("Failures", "/counters/failures"),
        ("Store errors", "/counters/store_errors"),
        ("Live frames", "/counters/frames"),
        ("Pump passes", "/counters/passes"),
        ("Rows let go by the window", "/counters/evicted"),
        ("Fault copies", "/counters/fault_copies"),
        ("Samples stored", "/samples"),
        ("Type conflicts", "/type_conflicts"),
    ];
    let mut last = String::new();
    for _ in 0..10 {
        let before = t.served();
        let r: i64 = shell.property("oficina/sessionPane", "refreshed").parse().expect("a count");
        shell.wait_until("oficina/sessionPane", "refreshed", Duration::from_secs(10), |s| s.parse::<i64>().is_ok_and(|n| n >= r + 2), "a refresh after the read");
        let p = page(shell);
        let after = t.served();
        let mut wrong = Vec::new();
        let num = |v: &Value, at: &str| v.pointer(at).and_then(Value::as_u64).unwrap_or_else(|| panic!("{at} served: {v}"));
        let between = |shown: &str, lo: u64, hi: u64| shown.parse::<u64>().is_ok_and(|n| lo <= n && n <= hi);
        for (label, at) in COUNTS {
            let (lo, hi, shown) = (num(&before, at), num(&after, at), p.counter(label));
            if !between(shown, lo, hi) {
                wrong.push(format!("{label}: {shown} not in {lo}..={hi}"));
            }
        }
        for (label, at) in [("Last fault copy", "/counters/last_fault_copy"), ("Last error", "/counters/last_error")] {
            let words: Vec<String> = [&before, &after].iter().map(|v| v.pointer(at).and_then(Value::as_str).unwrap_or("none").to_string()).collect();
            if !words.iter().any(|w| w == p.counter(label)) {
                wrong.push(format!("{label}: {} not {words:?}", p.counter(label)));
            }
        }
        let sizes: Vec<String> = [&before, &after].iter().map(|v| size(num(v, "/store_bytes"))).collect();
        if !sizes.iter().any(|s| s == p.counter("Store size")) {
            wrong.push(format!("Store size: {} not {sizes:?}", p.counter("Store size")));
        }
        let recordings: Vec<String> = [&before, &after]
            .iter()
            .map(|v| match &v["recording"] {
                Value::Null => "none".to_string(),
                r => format!(
                    "{}, {} of {}{}",
                    r["file"].as_str().expect("a file"),
                    size(r["written_bytes"].as_u64().expect("written")),
                    size(r["limit_bytes"].as_u64().expect("a limit")),
                    r["stopped_why"].as_str().map(|w| format!(", stopped: {w}")).unwrap_or_default()
                ),
            })
            .collect();
        if !recordings.iter().any(|r| r == p.counter("Recording")) {
            wrong.push(format!("Recording: {} not {recordings:?}", p.counter("Recording")));
        }
        let sources = after["sources"].as_array().expect("the sources");
        if p.sources.len() != sources.len() {
            wrong.push(format!("{} rows for {} sources", p.sources.len(), sources.len()));
        }
        for src in sources {
            let id = src["id"].as_str().expect("an id");
            let Some(row) = p.sources.iter().find(|r| r[0] == row_name(src)) else {
                wrong.push(format!("no row {}", row_name(src)));
                continue;
            };
            let health = |v: &Value, k: &str| v["health"][id][k].clone();
            if row[1] != src["kind"].as_str().expect("a kind") {
                wrong.push(format!("{id}: kind {}", row[1]));
            }
            let states: Vec<String> = [&before, &after]
                .iter()
                .map(|v| match health(v, "detail").as_str() {
                    Some(d) => format!("{}: {d}", health(v, "state").as_str().expect("a state")),
                    None => health(v, "state").as_str().expect("a state").to_string(),
                })
                .collect();
            if !states.contains(&row[2]) {
                wrong.push(format!("{id}: state {} not {states:?}", row[2]));
            }
            let (lo, hi) = (health(&before, "count").as_u64().expect("a count"), health(&after, "count").as_u64().expect("a count"));
            if !between(&row[3], lo, hi) {
                wrong.push(format!("{id}: count {} not in {lo}..={hi}", row[3]));
            }
            let last = health(&after, "last_arrival_ms").as_i64().expect("an arrival");
            let age_ok = if last == 0 {
                row[4] == "never"
            } else {
                let at = |v: &Value| (v["arrival_now_ms"].as_i64().expect("portal's now") - last).max(0) as u64 / 1000;
                row[4].strip_suffix(" s ago").is_some_and(|n| between(n, at(&before), at(&after)))
            };
            if !age_ok || health(&before, "last_arrival_ms") != health(&after, "last_arrival_ms") {
                wrong.push(format!("{id}: arrival {}", row[4]));
            }
            let stamps: Vec<String> = [&before, &after].iter().map(|v| health(v, "last_ts").as_i64().map(veredas_oficina::session::plant_time).unwrap_or_default()).collect();
            if !stamps.contains(&row[5]) {
                wrong.push(format!("{id}: stamp {} not {stamps:?}", row[5]));
            }
            let histories: Vec<&str> = [&before, &after].iter().map(|v| if health(v, "history_read").as_bool().expect("a flag") { "read" } else { "reading" }).collect();
            if !histories.contains(&row[6].as_str()) {
                wrong.push(format!("{id}: history {} not {histories:?}", row[6]));
            }
        }
        if wrong.is_empty() {
            return p;
        }
        last = wrong.join("; ");
    }
    panic!("the page is not what the instance serves: {last}");
}

impl Plant {
    /// The members the instance lists, if one answers.
    fn try_members(&self) -> Option<Vec<String>> {
        let client = PeerClient::new(self.rendezvous("address")?).with_token(self.rendezvous("token")?).with_timeout(Duration::from_secs(2));
        Plant::block(client.instance()).ok().map(|i| i.members.into_iter().map(|m| m.name).collect())
    }
}

/// The notice of an earlier version, shown, reading `text`.
fn notice(shell: &Shell, text: &str) {
    shell.wait_until("oficina/earlierNotice", "visible", Duration::from_secs(20), |v| v == "true", "the notice shown");
    shell.wait_for("oficina/earlierNotice", "text", text);
}

/// The page holds nothing of a session: no session line, no source, no counter.
fn nothing_of_a_session(shell: &Shell) {
    shell.wait_for("oficina/sessionLine", "text", "");
    let p = page(shell);
    assert!(p.sources.is_empty() && p.counters.is_empty(), "{p:?}");
}

const NOTICE: &str = "It runs an earlier version of the project's files: a saved change takes effect when it restarts.";
const NOTICE_WITH_OTHERS: &str = "It runs an earlier version of the project's files: a saved change takes effect when it restarts. No restart while other members use it.";

#[test]
fn a_session_is_started_watched_and_left_and_the_logs_pane_reads_through_the_same_membership() {
    portal();
    let t = Plant::new();
    let shell = t.open();
    let shown = t.project().display().to_string();
    // The logs in front as the window opens, their pane keeping the room it had alone.
    shell.wait_for("oficina/trailLogs", "enabled", "true");
    shell.expect_shown("oficina/trailPane", true, "the logs in front");
    shell.expect_shown("oficina/sessionPane", false, "the session behind");
    let rect: Vec<f64> = serde_json::from_str(shell.invoke("oficina/area", "paneRect", &[common::X::Str("logs".into())]).str()).expect("the logs pane's place");
    assert!(rect[3] >= 208.0, "the logs pane's height: {rect:?}");
    shell.invoke("oficina/area", "showSession", &[]);
    // No instance runs: the pane says so and offers to start one.
    status(&shell, Duration::from_secs(20), &format!("no portal instance of {shown} runs"));
    shell.expect("oficina/sessionJoin", "text", &"Start", "");
    shell.expect_shown("oficina/sessionLeave", false, "nothing to leave");
    let clicked = moment(now_ms());
    shell.click("oficina/sessionJoin");
    status(&shell, Duration::from_secs(40), &format!("joined the portal instance of {shown} (started here)"));
    let joined = moment(now_ms());
    let pid = t.instance_pid().expect("the instance's rendezvous");
    // The instance as it answers: its process, its release, its start, its switch; the window its
    // one member, joined between the click and the line saying so.
    let started: i64 = t.rendezvous("started_ms").expect("its start").parse().expect("a time");
    let line = format!("process {pid}, portal {}, since {}, writes disarmed", shared::PORTAL_VERSION, moment(started));
    shell.wait_for("oficina/sessionInstance", "text", &line);
    let p = wait_page(&shell, Duration::from_secs(10), "the window as the one member and both sources", |p| p.members.len() == 1 && p.sources.len() == 2);
    assert_eq!(p.member_names(), ["oficina"]);
    assert!(is_moment(&p.members[0].1) && clicked <= p.members[0].1 && p.members[0].1 <= joined && !p.members[0].2, "{p:?}");
    assert_eq!(t.members(), ["oficina"]);
    let session = shell.wait_until("oficina/sessionLine", "text", Duration::from_secs(10), |s| s.starts_with("session the session, running since "), "the session's line");
    let since = &session["session the session, running since ".len()..];
    assert!(is_moment(since) && clicked.as_str() <= since && since <= joined.as_str(), "{session}");
    // Each source before anything arrived: its name (and id where they differ), kind, waiting,
    // nothing counted, never arrived, no stamp.
    let p = page(&shell);
    assert_eq!(p.source("The plant (plant)")[1..6], ["log", "waiting", "0", "never", ""]);
    assert_eq!(p.source("line")[1..6], ["log", "waiting", "0", "never", ""]);
    // Lines written: each source live with its count and last arrival, the stamped log's last
    // stamp on the plant's clock, its history read; the session's counters count them.
    append(&t.log("plant.log"), &["2026-12-09 10:00:00 temp=21.5", "2026-12-09 10:00:07 temp=21.7"]);
    append(&t.log("line.log"), &["hello"]);
    let p = wait_page(&shell, Duration::from_secs(20), "the lines counted", |p| p.source("The plant (plant)")[3] == "2" && p.source("line")[3] == "1" && p.counter("Lines read") == "3");
    assert_eq!(p.source("The plant (plant)")[2], "live");
    assert_eq!(p.source("The plant (plant)")[5], "2026-12-09 10:00:07");
    assert_eq!((p.source("line")[2].as_str(), p.source("line")[5].as_str()), ("live", ""));
    // Every cell and every counter as the instance serves it, the ages growing once the lines stop.
    wait_page(&shell, Duration::from_secs(20), "the plant's age past two seconds", |p| {
        p.source("The plant (plant)")[4].strip_suffix(" s ago").and_then(|n| n.parse::<u64>().ok()).is_some_and(|n| n >= 2)
    });
    let p = check_page(&shell, &t);
    assert_eq!(p.source("The plant (plant)")[6], "read");
    assert_eq!(p.source("line")[6], "read");
    assert!(p.counter("Rows stored") != "0" && p.counter("Failures") == "0", "{p:?}");
    // The logs pane trails through the same membership: still one member.
    shell.invoke("oficina/area", "showLogs", &[]);
    shell.click("oficina/trailLogs");
    shell.wait_until("oficina/trailStatus", "text", Duration::from_secs(40), |s| s == format!("trailing 2 logs (plant, line) of {shown} (started here)"), "trailing through the session's membership");
    assert_eq!(t.members(), ["oficina"], "one membership for both panes");
    // Leave: the logs' reading ends with the membership, nothing of the session stays shown, and
    // the instance, its last member gone, stops after its grace; the pane says none runs.
    shell.invoke("oficina/area", "showSession", &[]);
    shell.click("oficina/sessionLeave");
    shell.wait_for("oficina/sessionNote", "text", "left the portal instance");
    shell.wait_until("oficina/trailStatus", "text", Duration::from_secs(10), |s| s == "left the portal instance", "the trail ended with the membership");
    nothing_of_a_session(&shell);
    wait_gone(pid, Duration::from_secs(40));
    status(&shell, Duration::from_secs(20), &format!("no portal instance of {shown} runs"));
    shell.wait_for("oficina/sessionInstance", "text", "");
    shell.eventually(|| page(&shell).members.is_empty(), "");
    // Trailing again from the logs pane joins anew: the session pane shows the membership, the
    // note of before gone.
    shell.invoke("oficina/area", "showLogs", &[]);
    shell.click("oficina/trailLogs");
    status(&shell, Duration::from_secs(40), &format!("joined the portal instance of {shown} (started here)"));
    shell.wait_for("oficina/sessionNote", "text", "");
    let again = t.instance_pid().expect("a new instance");
    assert_ne!(again, pid);
    drop(shell);
    wait_gone(again, Duration::from_secs(40));
}

#[test]
fn an_instance_already_running_is_shown_and_joined_beside_its_other_member() {
    portal();
    let t = Plant::new();
    let mut other = t.other("supervisao");
    let pid = other.pid();
    other.arm();
    let shell = t.start();
    let shown = t.project().display().to_string();
    status(&shell, Duration::from_secs(20), &format!("a portal instance of {shown} runs"));
    shell.expect("oficina/sessionJoin", "text", &"Join", "");
    // Not joined, the instance as it answers: the switch armed by its member's hold.
    let started: i64 = t.rendezvous("started_ms").expect("its start").parse().expect("a time");
    let line = format!("process {pid}, portal {}, since {}, writes armed", shared::PORTAL_VERSION, moment(started));
    shell.wait_for("oficina/sessionInstance", "text", &line);
    let p = wait_page(&shell, Duration::from_secs(10), "the other member", |p| p.members.len() == 1);
    assert_eq!((p.members[0].0.as_str(), p.members[0].2), ("supervisao", true), "{p:?}");
    assert!(p.sources.is_empty() && p.counters.is_empty(), "no health before joining");
    shell.click("oficina/sessionJoin");
    status(&shell, Duration::from_secs(40), &format!("joined the portal instance of {shown} (joined)"));
    let p = wait_page(&shell, Duration::from_secs(10), "both members", |p| p.member_names() == ["supervisao", "oficina"]);
    assert_eq!((p.members[0].2, p.members[1].2), (true, false), "{p:?}");
    shell.wait_for("oficina/sessionInstance", "text", &line);
    shell.expect_shown("oficina/restart", false, "it runs the files as they are");
    shell.expect_shown("oficina/earlierNotice", false, "it runs the files as they are");
    // The logs pane reads through the membership: a line held.
    shell.invoke("oficina/area", "showLogs", &[]);
    shell.click("oficina/trailLogs");
    shell.wait_until("oficina/trailStatus", "text", Duration::from_secs(40), |s| s == format!("trailing 2 logs (plant, line) of {shown} (joined)"), "trailing");
    append(&t.log("line.log"), &["one"]);
    shell.wait_for("oficina/counts", "text", "1 lines, 0 hidden");
    // The project's file saved while joined: the instance runs an earlier version, and with another
    // member no restart is offered.
    shell.invoke("oficina/area", "showSession", &[]);
    edit(&t);
    notice(&shell, NOTICE_WITH_OTHERS);
    shell.expect_shown("oficina/restart", false, "");
    // Left: the logs' reading ends; the instance runs on for its other member, the files on disk
    // now another version than it runs.
    shell.click("oficina/sessionLeave");
    shell.wait_for("oficina/sessionNote", "text", "left the portal instance");
    shell.wait_until("oficina/trailStatus", "text", Duration::from_secs(10), |s| s == "left the portal instance", "the trail ended");
    status(&shell, Duration::from_secs(20), &format!("a portal instance of {shown} runs an earlier version of its files"));
    wait_page(&shell, Duration::from_secs(10), "the other member alone", |p| p.member_names() == ["supervisao"]);
    assert!(running(pid));
    assert_eq!(t.members(), ["supervisao"]);
    // A line the instance reads after the window left: the logs pane holds nothing more.
    append(&t.log("line.log"), &["two"]);
    let until = Instant::now() + Duration::from_secs(20);
    while t.kept("line") < 2 {
        assert!(Instant::now() < until, "the instance never read the second line");
        std::thread::sleep(Duration::from_millis(100));
    }
    std::thread::sleep(Duration::from_secs(1));
    shell.expect("oficina/counts", "text", &"1 lines, 0 hidden", "no reading after leaving");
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
    shell.expect_shown("oficina/sessionJoin", false, "no plain join: a choice");
    shell.expect_shown("oficina/joinAsItRuns", true, "");
    shell.expect_shown("oficina/waitUntilItEnds", true, "");
    wait_page(&shell, Duration::from_secs(10), "its member", |p| p.member_names() == ["comissionador"]);
    shell.click("oficina/joinAsItRuns");
    status(&shell, Duration::from_secs(40), &format!("joined the portal instance of {shown} (joined)"));
    // Joined to it: the pane says it runs an earlier version, and no restart while another member
    // uses it.
    notice(&shell, NOTICE_WITH_OTHERS);
    shell.expect_shown("oficina/restart", false, "");
    // The other member leaves: the window alone, a restart offered.
    other.leave();
    notice(&shell, NOTICE);
    shell.wait_for("oficina/restart", "visible", "true");
    shell.click("oficina/restart");
    shell.wait_for("oficina/sessionNote", "text", "restarting with the saved files");
    // The old instance stops after its grace and one is started from the files on disk.
    wait_gone(pid, Duration::from_secs(40));
    status(&shell, Duration::from_secs(60), &format!("joined the portal instance of {shown} (started here)"));
    shell.wait_for("oficina/sessionNote", "text", "");
    let fresh = t.instance_pid().expect("a fresh instance");
    assert_ne!(fresh, pid);
    shell.expect_shown("oficina/earlierNotice", false, "it runs the saved files");
    assert_eq!(t.members(), ["oficina"]);
    drop(shell);
    wait_gone(fresh, Duration::from_secs(40));
}

#[test]
fn a_file_saved_while_joined_alone_makes_an_earlier_version_restarted_from_the_saved_files() {
    portal();
    let t = Plant::new();
    let shell = t.start();
    let shown = t.project().display().to_string();
    status(&shell, Duration::from_secs(20), &format!("no portal instance of {shown} runs"));
    shell.click("oficina/sessionJoin");
    status(&shell, Duration::from_secs(40), &format!("joined the portal instance of {shown} (started here)"));
    let pid = t.instance_pid().expect("the instance's rendezvous");
    shell.expect_shown("oficina/earlierNotice", false, "");
    // Saved mid-edit while joined: the note says the files do not load, and goes when they do.
    let whole = std::fs::read_to_string(t.project()).expect("the project");
    std::fs::write(t.project(), whole.replace("name = \"the session\"", "name = ")).expect("saved mid-edit");
    shell.wait_until("oficina/sessionNote", "text", Duration::from_secs(20), |s| s.starts_with("the project's files do not load: ") && s.len() > 40, "the files' refusal noted");
    std::fs::write(t.project(), &whole).expect("saved whole");
    shell.wait_for("oficina/sessionNote", "text", "");
    shell.expect_shown("oficina/earlierNotice", false, "the same files again");
    // Saved while joined: the running instance is now an earlier version, the window alone.
    edit(&t);
    notice(&shell, NOTICE);
    shell.wait_for("oficina/restart", "visible", "true");
    // Saved mid-edit then: no restart while the files do not load (it would stop the instance and
    // start nothing); saved whole, the restart again.
    let edited = std::fs::read_to_string(t.project()).expect("the project");
    std::fs::write(t.project(), edited.replace("name = \"the session\"", "name = ")).expect("saved mid-edit");
    shell.wait_until("oficina/sessionNote", "text", Duration::from_secs(20), |s| s.starts_with("the project's files do not load: "), "the files' refusal noted");
    shell.wait_for("oficina/restart", "visible", "false");
    assert!(running(pid), "the instance kept");
    std::fs::write(t.project(), &edited).expect("saved whole");
    shell.wait_for("oficina/sessionNote", "text", "");
    shell.wait_for("oficina/restart", "visible", "true");
    // Saved mid-edit and the restart pressed at once, before a read withdraws it: the restart
    // checks the files itself, says they do not load, and keeps the instance joined.
    std::fs::write(t.project(), edited.replace("name = \"the session\"", "name = ")).expect("saved mid-edit");
    shell.invoke("oficina/sessionPane", "pressRestart", &[]);
    shell.wait_until("oficina/sessionNote", "text", Duration::from_secs(20), |s| s.starts_with("the project's files do not load: "), "the restart refused");
    status(&shell, Duration::from_secs(1), &format!("joined the portal instance of {shown} (started here)"));
    assert_eq!(t.members(), ["oficina"], "still joined");
    std::fs::write(t.project(), &edited).expect("saved whole");
    shell.wait_for("oficina/sessionNote", "text", "");
    shell.wait_for("oficina/restart", "visible", "true");
    assert!(running(pid), "the instance kept");
    shell.click("oficina/restart");
    shell.wait_for("oficina/sessionNote", "text", "restarting with the saved files");
    wait_gone(pid, Duration::from_secs(40));
    status(&shell, Duration::from_secs(60), &format!("joined the portal instance of {shown} (started here)"));
    shell.wait_for("oficina/sessionNote", "text", "");
    let fresh = t.instance_pid().expect("a fresh instance");
    assert_ne!(fresh, pid);
    shell.expect_shown("oficina/earlierNotice", false, "it runs the saved files");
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
    shell.expect("oficina/sessionLeave", "text", &"Stop waiting", "");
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
    shell.expect_shown("oficina/earlierNotice", false, "");
    drop(shell);
    wait_gone(fresh, Duration::from_secs(40));
}

#[test]
fn a_wait_stopped_while_its_join_is_under_way_joins_nothing() {
    portal();
    let t = Plant::new();
    let mut other = t.other("comissionador");
    let pid = other.pid();
    edit(&t);
    let shell = t.start();
    let shown = t.project().display().to_string();
    status(&shell, Duration::from_secs(20), &format!("a portal instance of {shown} runs an earlier version of its files"));
    shell.click("oficina/waitUntilItEnds");
    status(&shell, Duration::from_secs(10), &format!("waiting for the portal instance of {shown} to end"));
    other.leave();
    // The moment the old instance is gone, the wait starting its successor: Stop waiting.
    let until = Instant::now() + Duration::from_secs(40);
    while running(pid) {
        assert!(Instant::now() < until, "the old instance still runs");
        std::thread::sleep(Duration::from_millis(10));
    }
    shell.click("oficina/sessionLeave");
    shell.wait_for("oficina/sessionNote", "text", "stopped waiting");
    // Never joined: the note stays, the pane never says joined, and no instance lists the window.
    for _ in 0..40 {
        shell.expect("oficina/sessionNote", "text", &"stopped waiting", "");
        let s = shell.property("oficina/sessionStatus", "text");
        assert!(!s.starts_with("joined"), "{s}");
        if let Some(members) = t.try_members() {
            assert!(!members.iter().any(|m| m == "oficina"), "{members:?}");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // An instance the wait started and let go stops after its grace: none runs.
    status(&shell, Duration::from_secs(60), &format!("no portal instance of {shown} runs"));
}

#[test]
fn a_project_file_that_does_not_load_is_said_beside_the_instance_that_runs() {
    portal();
    let t = Plant::new();
    let mut other = t.other("supervisao");
    let pid = other.pid();
    let shell = t.start();
    let shown = t.project().display().to_string();
    status(&shell, Duration::from_secs(20), &format!("a portal instance of {shown} runs"));
    // Saved mid-edit: the instance still found and shown, no join offered.
    let whole = std::fs::read_to_string(t.project()).expect("the project");
    let broken = whole.replace("name = \"the session\"", "name = ");
    std::fs::write(t.project(), &broken).expect("saved mid-edit");
    let prefix = format!("a portal instance of {shown} runs, and the project's files do not load: ");
    shell.wait_until("oficina/sessionStatus", "text", Duration::from_secs(20), |s| s.starts_with(&prefix) && s.len() > prefix.len(), "the file's refusal beside the instance");
    shell.expect_shown("oficina/sessionJoin", false, "nothing to join with");
    shell.expect_shown("oficina/joinAsItRuns", false, "nothing to join with");
    shell.wait_until("oficina/sessionInstance", "text", Duration::from_secs(10), |t| t.starts_with(&format!("process {pid}, ")), &format!("{}({})", "starts_with", &format!("process {pid}, ")));
    shell.expect_value(|| page(&shell).member_names().into_iter().map(String::from).collect::<Vec<String>>(), &["supervisao"], "");
    // Saved whole again: the files the instance runs.
    std::fs::write(t.project(), &whole).expect("saved whole");
    status(&shell, Duration::from_secs(20), &format!("a portal instance of {shown} runs"));
    // Renamed away, as a person renames it in the tree: the instance still found and shown.
    let away = t.dir.path().join("renamed.txt");
    std::fs::rename(t.project(), &away).expect("renamed away");
    shell.wait_until("oficina/sessionStatus", "text", Duration::from_secs(20), |s| s.starts_with(&prefix) && s.len() > prefix.len(), "the file's absence beside the instance");
    shell.wait_until("oficina/sessionInstance", "text", Duration::from_secs(10), |t| t.starts_with(&format!("process {pid}, ")), &format!("{}({})", "starts_with", &format!("process {pid}, ")));
    shell.expect_value(|| page(&shell).member_names().into_iter().map(String::from).collect::<Vec<String>>(), &["supervisao"], "");
    std::fs::rename(&away, t.project()).expect("renamed back");
    status(&shell, Duration::from_secs(20), &format!("a portal instance of {shown} runs"));
    other.leave();
    wait_gone(pid, Duration::from_secs(40));
    status(&shell, Duration::from_secs(20), &format!("no portal instance of {shown} runs"));
    // None running and the file broken: said so too.
    std::fs::write(t.project(), &broken).expect("saved mid-edit");
    let prefix = format!("no portal instance of {shown} runs, and the project's files do not load: ");
    shell.wait_until("oficina/sessionStatus", "text", Duration::from_secs(20), |s| s.starts_with(&prefix) && s.len() > prefix.len(), "the file's refusal");
    shell.expect_shown("oficina/sessionJoin", false, "nothing to start");
}

#[test]
fn an_instance_that_goes_under_a_joined_window_is_said_to_have_ended() {
    portal();
    let t = Plant::new();
    let shell = t.start();
    let shown = t.project().display().to_string();
    status(&shell, Duration::from_secs(20), &format!("no portal instance of {shown} runs"));
    shell.click("oficina/sessionJoin");
    status(&shell, Duration::from_secs(40), &format!("joined the portal instance of {shown} (started here)"));
    let pid = t.instance_pid().expect("the instance's rendezvous");
    wait_page(&shell, Duration::from_secs(10), "its health", |p| p.sources.len() == 2 && !p.counters.is_empty());
    // Stalled past its members' silence: said ended, nothing of the session left shown, and none
    // answering, none said to run.
    let _ = std::process::Command::new("kill").args(["-STOP", &pid.to_string()]).status();
    shell.wait_until("oficina/sessionNote", "text", Duration::from_secs(40), |s| s == "the portal instance ended", "the stalled instance said ended");
    nothing_of_a_session(&shell);
    status(&shell, Duration::from_secs(20), &format!("no portal instance of {shown} runs"));
    let _ = std::process::Command::new("kill").args(["-CONT", &pid.to_string()]).status();
    wait_gone(pid, Duration::from_secs(40));
    // Started again, and killed outright.
    shell.click("oficina/sessionJoin");
    status(&shell, Duration::from_secs(40), &format!("joined the portal instance of {shown} (started here)"));
    shell.wait_for("oficina/sessionNote", "text", "");
    let again = t.instance_pid().expect("another instance");
    wait_page(&shell, Duration::from_secs(10), "its health", |p| p.sources.len() == 2);
    let _ = std::process::Command::new("kill").args(["-KILL", &again.to_string()]).status();
    shell.wait_until("oficina/sessionNote", "text", Duration::from_secs(40), |s| s == "the portal instance ended", "the killed instance said ended");
    nothing_of_a_session(&shell);
    status(&shell, Duration::from_secs(20), &format!("no portal instance of {shown} runs"));
}

#[test]
fn a_source_s_state_carries_portal_s_detail_after_a_colon() {
    portal();
    let t = Plant::with(&idle_project());
    let shell = t.start();
    let shown = t.project().display().to_string();
    status(&shell, Duration::from_secs(20), &format!("no portal instance of {shown} runs"));
    shell.click("oficina/sessionJoin");
    status(&shell, Duration::from_secs(40), &format!("joined the portal instance of {shown} (started here)"));
    let pid = t.instance_pid().expect("the instance's rendezvous");
    append(&t.log("line.log"), &["hello"]);
    // Silent past a second: idle, with portal's detail after a colon.
    let p = wait_page(&shell, Duration::from_secs(20), "the line idle", |p| p.sources.len() == 2 && p.source("line")[2].starts_with("idle: silent for "));
    assert!(p.source("line")[2].ends_with(" s"), "{p:?}");
    // The recording as served: its file, written of its limit.
    let p = check_page(&shell, &t);
    let recording = p.counter("Recording");
    assert!(recording.contains("record") && recording.ends_with(" of 1.0 MiB"), "{recording}");
    drop(shell);
    wait_gone(pid, Duration::from_secs(40));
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
    shell.expect("oficina/sessionJoin", "enabled", &"false", "");
    assert!(!home.path().join(".local/state/veredas/portal").exists(), "no instance started");
}

/// A stand-in for an instance of another release: its rendezvous in the test's home, written as
/// portal writes it, naming a listener that answers `/api/instance` as that release would, with its
/// members or (`readable` false) without, an answer this release's client does not read.
fn other_release(t: &Plant, release: &str, readable: bool) -> std::thread::JoinHandle<()> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = listener.local_addr().expect("its address").to_string();
    let canonical = t.project().canonicalize().expect("the project's path");
    let started = now_ms();
    let mut body = serde_json::json!({
        "pid": std::process::id(),
        "portal_version": release,
        "project_file": canonical,
        "digest": "0".repeat(64),
        "started_ms": started,
        "stopping": false,
        "writes_armed": false,
        "base_armed": false,
        "members": [{"id": "m1", "name": "supervisao", "holds_arm": false, "joined_ms": started}],
    });
    if !readable {
        body.as_object_mut().expect("an object").remove("members");
    }
    let body = body.to_string();
    shared::ensure_dir(&t.instances()).expect("the instances' folder");
    let place = shared::Place::new(&t.instances(), &canonical);
    let r = shared::Rendezvous {
        format: shared::FORMAT.to_string(),
        format_version: shared::VERSION,
        pid: std::process::id(),
        address,
        token: "0".repeat(64),
        project_file: canonical,
        digest: "0".repeat(64),
        portal_version: release.to_string(),
        started_ms: started,
    };
    shared::write_rendezvous(&place, &r).expect("the rendezvous");
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                match std::io::Read::read(&mut stream, &mut byte) {
                    Ok(1) => head.push(byte[0]),
                    _ => break,
                }
            }
            let answer = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            let _ = stream.write_all(answer.as_bytes());
        }
    })
}

#[test]
fn an_instance_of_another_release_is_said_so_and_offers_no_join() {
    portal();
    let t = Plant::new();
    let _listener = other_release(&t, "1.9.9", true);
    let shell = t.start();
    let shown = t.project().display().to_string();
    status(&shell, Duration::from_secs(20), &format!("a portal instance of {shown} runs, of portal 1.9.9: this Oficina joins portal {}'s alone", shared::PORTAL_VERSION));
    shell.expect_shown("oficina/sessionJoin", false, "nothing to join");
    shell.expect_shown("oficina/joinAsItRuns", false, "nothing to join");
    shell.expect_value(|| page(&shell).member_names().into_iter().map(String::from).collect::<Vec<String>>(), &["supervisao"], "");
}

#[test]
fn a_log_s_history_shows_reading_then_read_as_portal_says_it() {
    portal();
    let t = Plant::with(&history_project());
    // A long history: lines stamped this year, before the session starts.
    let mut text = String::with_capacity(16 << 20);
    for i in 0..300_000u32 {
        text.push_str(&format!("2026-12-09 0{}:{:02}:{:02} temp={}.5\n", i / 36_000 % 10, i / 600 % 60, i / 10 % 60, i % 90));
    }
    std::fs::write(t.log("plant.log"), &text).expect("the history");
    let shell = t.start();
    let shown = t.project().display().to_string();
    status(&shell, Duration::from_secs(20), &format!("no portal instance of {shown} runs"));
    shell.click("oficina/sessionJoin");
    status(&shell, Duration::from_secs(60), &format!("joined the portal instance of {shown} (started here)"));
    let pid = t.instance_pid().expect("the instance's rendezvous");
    wait_page(&shell, Duration::from_secs(60), "the plant's history reading", |p| p.sources.len() == 2 && p.source("The plant (plant)")[6] == "reading");
    let p = wait_page(&shell, Duration::from_secs(300), "the plant's history read", |p| p.source("The plant (plant)")[6] == "read");
    assert_eq!(p.source("line")[6], "read", "a log with no history to read");
    check_page(&shell, &t);
    drop(shell);
    wait_gone(pid, Duration::from_secs(40));
}

#[test]
fn of_two_project_files_the_first_by_name_is_watched() {
    portal();
    let t = Plant::new();
    std::fs::write(t.dir.path().join("aa-project.toml"), PROJECT).expect("a second project file");
    let shell = t.start();
    status(&shell, Duration::from_secs(20), &format!("no portal instance of {} runs", t.dir.path().join("aa-project.toml").display()));
}

#[test]
fn of_two_project_files_the_first_by_name_is_watched_whatever_the_folder_lists_first() {
    portal();
    let t = Plant::new();
    // A name after `project.toml`: the folder may list it first, the name's order wins.
    std::fs::write(t.dir.path().join("zz-project.toml"), PROJECT).expect("a second project file");
    let shell = t.start();
    status(&shell, Duration::from_secs(20), &format!("no portal instance of {} runs", t.project().display()));
}

#[test]
fn an_instance_of_another_release_whose_answer_does_not_read_refuses_the_start_with_portal_s_reason() {
    portal();
    let t = Plant::new();
    let _listener = other_release(&t, "1.9.9", false);
    let shell = t.start();
    let shown = t.project().display().to_string();
    // Its answer not this release's shape: none taken to run.
    status(&shell, Duration::from_secs(20), &format!("no portal instance of {shown} runs"));
    // Start: refused by portal for the release, its reason in the note, nothing joined.
    shell.click("oficina/sessionJoin");
    let note = shell.wait_until("oficina/sessionNote", "text", Duration::from_secs(40), |s| s.starts_with("cannot join the portal instance: "), "the refusal noted");
    assert!(note.contains("is portal 1.9.9") && note.contains(shared::PORTAL_VERSION), "{note}");
    status(&shell, Duration::from_secs(10), &format!("no portal instance of {shown} runs"));
}

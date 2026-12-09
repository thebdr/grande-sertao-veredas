//! Log trailing (C-255), driven through the window as a person drives it, on a real portal
//! instance: the project's logs trailed from the logs pane, which joins the project's shared
//! instance (C-099), starting it from portal's executable beside Oficina's when none runs, or
//! joining the one that runs; the lines a test writes to the logs shown as they arrive, matched and
//! unmatched alike, drawn as their characters in plain text; filtered by text, rule and log,
//! paused and followed with the view where a person left it, copied to the clipboard exactly; lines
//! of an instance started again held beside the first one's; and the instance gone once the window
//! is.
//!
//! Portal's executable must be built in the same build folder (`cargo build -p veredas-portal
//! --bin veredas-portal`, under the engine lock): the test says so if it is not.
#![cfg(target_os = "linux")]

mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{CONTROL, KEY_A, Shell, X};
use veredas_oficina::trail::utc;

/// Now, as the rows write an arrival (UTC to the millisecond): strings of one length, so their
/// order is time's.
fn now() -> String {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("after 1970").as_millis();
    utc(i64::try_from(ms).expect("a time"))
}

/// Two logs and two rules: `readings` reads the plant's readings, `alarms` its alarms.
const PROJECT: &str = "\
format = \"veredas-project\"
version = 1
name = \"the trail\"

[[log]]
id = \"plant\"
file = \"plant.log\"
timestamp = { pattern = \"^(?P<ts>\\\\d{4}-\\\\d{2}-\\\\d{2} \\\\d{2}:\\\\d{2}:\\\\d{2})\", formats = [\"%Y-%m-%d %H:%M:%S\"] }

[[log]]
id = \"line\"
file = \"line.log\"

[[rule]]
name = \"readings\"
pattern = \"temp=(?P<temp>[0-9.]+) item=(?P<item>\\\\w+)\"
types = { temp = \"float\" }

[[rule]]
name = \"alarms\"
pattern = \"ALARM (?P<what>\\\\w+)\"

[[rule]]
name = \"unmatched\"
pattern = \"unmatched (?P<code>\\\\w+)\"
";

/// Qt's `Text.PlainText`, as a row's text format reads.
const PLAIN: &str = "0";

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
struct Trail {
    dir: tempfile::TempDir,
    home: tempfile::TempDir,
}

impl Trail {
    fn new(project_name: &str) -> Trail {
        Trail::with_project(project_name, PROJECT)
    }

    fn with_project(project_name: &str, project: &str) -> Trail {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
        std::fs::write(dir.path().join(project_name), project).expect("the project");
        for log in ["plant.log", "line.log"] {
            std::fs::write(dir.path().join(log), "").expect("a log");
        }
        Trail { dir, home: tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home") }
    }

    fn log(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn start(&self) -> Shell {
        let cache = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache"))).expect("a cache folder");
        let (home, cache) = (self.home.path().display().to_string(), cache.display().to_string());
        Shell::start(&[self.dir.path().to_str().expect("a UTF-8 path")], &[("HOME", &home), ("XDG_CACHE_HOME", &cache)])
    }

    fn instances(&self) -> PathBuf {
        self.home.path().join(".local/state/veredas/portal")
    }

    /// A field of the instance's rendezvous file this home holds, as written.
    fn rendezvous(&self, key: &str) -> Option<String> {
        let file = std::fs::read_dir(self.instances()).ok()?.filter_map(Result::ok).map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "toml"))?;
        let text = std::fs::read_to_string(file).ok()?;
        text.lines().find_map(|l| l.strip_prefix(&format!("{key} = "))).map(|v| v.trim().trim_matches('"').to_string())
    }

    /// The instance this home holds: its process, from its rendezvous file.
    fn instance_pid(&self) -> Option<u32> {
        self.rendezvous("pid").and_then(|v| v.parse().ok())
    }

    /// How many lines the instance keeps of `log`, asked of it with its token.
    fn kept(&self, log: &str) -> usize {
        let (address, token) = (self.rendezvous("address").expect("its address"), self.rendezvous("token").expect("its token"));
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime");
        rt.block_on(veredas_portal::peer::PeerClient::new(address).with_token(token).log_lines(log, None, None)).map_or(0, |l| l.lines.len())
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

/// Every row as the pane describes it: kind, log, text, rules, arrival, text format, and what its
/// time, log and rules texts draw.
fn full_rows(shell: &Shell) -> Vec<Vec<String>> {
    shell.invoke("oficina/trailPane", "describe", &[]);
    let v: Vec<Vec<serde_json::Value>> = serde_json::from_str(&shell.property("oficina/trailPane", "rowsJson")).expect("the rows");
    v.into_iter().map(|r| r.into_iter().map(|c| c.as_str().map(str::to_string).unwrap_or_else(|| c.to_string())).collect()).collect()
}

/// The rows the pane draws, once it draws at least `n`: the view lays its rows out at its next
/// frame, after the counts have changed, and later on a busy machine.
fn wait_full_rows(shell: &Shell, n: usize) -> Vec<Vec<String>> {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        let rows = full_rows(shell);
        if rows.len() >= n {
            return rows;
        }
        assert!(Instant::now() < until, "the pane drew {} rows, waited for {n}: {rows:?}", rows.len());
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Click the row `n` once the pane draws it, and wait for the selection to begin there: a click is a
/// posted event, and the view lays its rows out at its next frame, later on a busy machine (a filter
/// lifted just before), where a click sent sooner lands on no row.
fn click_row(shell: &Shell, n: usize) {
    wait_full_rows(shell, n + 1);
    shell.click(&format!("oficina/trailRow{n}"));
    shell.wait_for("oficina/trailPane", "anchorRow", &n.to_string());
}

/// The rows the pane draws: kind, log, the text its row draws, rules (the arrival and format
/// checked apart).
fn rows(shell: &Shell) -> Vec<[String; 4]> {
    full_rows(shell).into_iter().map(|r| [r[0].clone(), r[1].clone(), r[9].clone(), r[3].clone()]).collect()
}

fn wait_rows(shell: &Shell, expected: &[[&str; 4]]) {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        let now = rows(shell);
        if now.iter().map(|r| r.iter().map(String::as_str).collect::<Vec<_>>()).collect::<Vec<_>>() == expected.iter().map(|r| r.to_vec()).collect::<Vec<_>>() {
            return;
        }
        assert!(Instant::now() < until, "the trail's rows: waited for {expected:#?}\nlast read {now:#?}\nthe shell's log:\n{}", shell.log_text());
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Pick the item at `index` of a filter box, as a person does: it becomes current and the box says
/// it was activated.
fn pick(shell: &Shell, box_: &str, index: i64) {
    shell.set_property(&format!("oficina/{box_}"), "currentIndex", &index.to_string());
    shell.invoke(&format!("oficina/{box_}"), "activated", &[X::Int(index)]);
}

fn trail(shell: &Shell) -> String {
    shell.wait_for("oficina/trailLogs", "enabled", "true");
    shell.click("oficina/trailLogs");
    shell.wait_until("oficina/trailStatus", "text", Duration::from_secs(40), |s| s.starts_with("trailing 2 logs (plant, line) of "), "trailing 2 logs")
}

#[test]
fn the_project_s_log_lines_are_trailed_matched_or_not_filtered_paused_and_copied() {
    let portal = portal();
    let t = Trail::new("project.toml");
    let (plant, line) = (t.log("plant.log"), t.log("line.log"));
    let shell = t.start();

    // The logs pane docked across the bottom: open, not floating, inside the workbench, below the
    // project pane, the window's width.
    let place: Vec<serde_json::Value> = serde_json::from_str(shell.invoke("oficina/area", "logsDockPlace", &[]).str()).expect("the dock's place");
    assert_eq!((place[0].as_bool(), place[1].as_bool(), place[2].as_bool()), (Some(true), Some(false), Some(true)), "{place:?}");
    let (top, project_bottom, width, window_width) = (place[3].as_f64().unwrap(), place[4].as_f64().unwrap(), place[5].as_f64().unwrap(), place[6].as_f64().unwrap());
    assert!(top >= project_bottom && width >= window_width - 20.0, "{place:?}");
    // Nothing is trailed until a person asks; asked, the instance is started from portal's
    // executable and the status names the logs, the project and that.
    assert_eq!(t.instance_pid(), None);
    let status = trail(&shell);
    assert!(status.ends_with(&format!("of {} (started here)", t.dir.path().join("project.toml").display())), "{status}");
    assert_eq!(shell.property("oficina/trailLogs", "enabled"), "false", "trailed once");
    let pid = t.instance_pid().expect("the instance's rendezvous");
    assert!(running(pid), "the instance runs");
    assert_eq!(std::fs::read_link(format!("/proc/{pid}/exe")).expect("its executable"), portal.canonicalize().expect("portal's path"), "portal's executable beside Oficina's own");

    // Lines as the logs get them: a reading the rule reads, a stamped line and a plain one no rule
    // reads, a line with a terminal's escapes (C0, and C1's 8-bit CSI), a line holding markup, a
    // no-break space; and another log's line.
    let written_from = now();
    append(&plant, &["2026-12-09 10:00:00 temp=21.5 item=A", "2026-12-09 10:00:01 conveyor started", "heartbeat", "\u{1b}[31mred\u{1b}[0m \u{9b}31mcsi", "<b>bold</b>", "temp\u{a0}21.5"]);
    wait_rows(
        &shell,
        &[
            ["line", "plant", "2026-12-09 10:00:00 temp=21.5 item=A", "readings"],
            ["line", "plant", "2026-12-09 10:00:01 conveyor started", ""],
            ["line", "plant", "heartbeat", ""],
            ["line", "plant", "\u{241b}[31mred\u{241b}[0m \u{27e8}U+009B\u{27e9}31mcsi", ""],
            ["line", "plant", "<b>bold</b>", ""],
            ["line", "plant", "temp\u{a0}21.5", ""],
        ],
    );
    append(&line, &["LINE ok"]);
    shell.wait_for("oficina/counts", "text", "7 lines, 0 hidden");
    let shown_by = now();
    // Each row with its arrival (UTC to the millisecond) and drawn as plain text, markup included.
    // And drawn so: its time of day to the millisecond, its log and its rules.
    for r in wait_full_rows(&shell, 7) {
        let arrival = &r[4];
        assert!(arrival.len() == 24 && arrival.ends_with('Z') && arrival.as_bytes()[10] == b'T', "{r:?}");
        // When the line arrived, not its own stamp: between the first write and the last row shown.
        assert!(written_from.as_str() <= arrival.as_str() && arrival.as_str() <= shown_by.as_str(), "{r:?} not within {written_from} to {shown_by}");
        assert_eq!(r[5], PLAIN, "{r:?}");
        assert_eq!((r[6].as_str(), r[7].as_str(), r[8].as_str(), r[9].as_str()), (&arrival[11..23], r[1].as_str(), r[3].as_str(), r[2].as_str()), "{r:?}");
    }
    // The window joined as `oficina`, the instance's one member, and holds 50 000 lines at most.
    assert_eq!(t.members(), ["oficina"]);
    assert_eq!(shell.property("oficina/trailPane", "capacity"), "50000");

    // Filtered by text, its case aside and with it; by log; by matched or one rule.
    shell.click("oficina/filterText");
    shell.type_text("oficina/filterText", "CONVEYOR");
    wait_rows(&shell, &[["line", "plant", "2026-12-09 10:00:01 conveyor started", ""]]);
    shell.wait_for("oficina/counts", "text", "7 lines, 6 hidden");
    shell.set_property("oficina/caseBox", "checked", "true");
    wait_rows(&shell, &[]);
    shell.set_property("oficina/caseBox", "checked", "false");
    shell.set_property("oficina/filterText", "text", "");
    shell.wait_for("oficina/counts", "text", "7 lines, 0 hidden");
    // The filter lifted, every row back in the trail's order.
    wait_rows(
        &shell,
        &[
            ["line", "plant", "2026-12-09 10:00:00 temp=21.5 item=A", "readings"],
            ["line", "plant", "2026-12-09 10:00:01 conveyor started", ""],
            ["line", "plant", "heartbeat", ""],
            ["line", "plant", "\u{241b}[31mred\u{241b}[0m \u{27e8}U+009B\u{27e9}31mcsi", ""],
            ["line", "plant", "<b>bold</b>", ""],
            ["line", "plant", "temp\u{a0}21.5", ""],
            ["line", "line", "LINE ok", ""],
        ],
    );
    pick(&shell, "sourceBox", 2);
    shell.wait_for("oficina/sourceBox", "currentText", "line");
    wait_rows(&shell, &[["line", "line", "LINE ok", ""]]);
    pick(&shell, "sourceBox", 0);
    shell.wait_for("oficina/counts", "text", "7 lines, 0 hidden");
    pick(&shell, "matchedBox", 1);
    shell.wait_for("oficina/counts", "text", "7 lines, 6 hidden");
    wait_rows(&shell, &[["line", "plant", "2026-12-09 10:00:00 temp=21.5 item=A", "readings"]]);
    pick(&shell, "matchedBox", 2);
    shell.wait_for("oficina/counts", "text", "7 lines, 1 hidden");
    // One rule, chosen; another rule's first line arrives and the box's list grows: the choice
    // stays chosen, in the box and in what shows, a filter applied again keeping it too.
    pick(&shell, "matchedBox", 3);
    shell.wait_for("oficina/matchedBox", "currentText", "readings");
    wait_rows(&shell, &[["line", "plant", "2026-12-09 10:00:00 temp=21.5 item=A", "readings"]]);
    append(&plant, &["ALARM M1"]);
    shell.wait_for("oficina/counts", "text", "8 lines, 7 hidden");
    shell.wait_for("oficina/matchedBox", "count", "5");
    shell.wait_for("oficina/matchedBox", "currentText", "readings");
    shell.set_property("oficina/caseBox", "checked", "true");
    shell.set_property("oficina/caseBox", "checked", "false");
    wait_rows(&shell, &[["line", "plant", "2026-12-09 10:00:00 temp=21.5 item=A", "readings"]]);
    // A line both rules read: drawn with both, in the project's order, shown under either; each
    // rule still offered once.
    append(&plant, &["2026-12-09 10:00:02 temp=22.0 item=B ALARM M2"]);
    shell.wait_for("oficina/counts", "text", "9 lines, 7 hidden");
    wait_rows(
        &shell,
        &[
            ["line", "plant", "2026-12-09 10:00:00 temp=21.5 item=A", "readings"],
            ["line", "plant", "2026-12-09 10:00:02 temp=22.0 item=B ALARM M2", "readings, alarms"],
        ],
    );
    assert_eq!(shell.property("oficina/matchedBox", "count"), "5");
    pick(&shell, "matchedBox", 3);
    shell.wait_for("oficina/matchedBox", "currentText", "alarms");
    wait_rows(&shell, &[["line", "plant", "ALARM M1", "alarms"], ["line", "plant", "2026-12-09 10:00:02 temp=22.0 item=B ALARM M2", "readings, alarms"]]);
    pick(&shell, "matchedBox", 0);
    shell.wait_for("oficina/counts", "text", "9 lines, 0 hidden");

    // Copied to the clipboard exactly (the escapes and the no-break space as the log has them),
    // and with each line's arrival (UTC) and log before it; read back by pasting into a field.
    click_row(&shell, 2);
    shell.invoke("oficina/trailPane", "select", &[X::Int(2), X::Int(3)]);
    shell.click("oficina/copyButton");
    shell.wait_for("oficina/trailPane", "lastCopied", "heartbeat\n\u{1b}[31mred\u{1b}[0m \u{9b}31mcsi\n");
    // On the system's clipboard as the log has them: the escapes' row copied and pasted back.
    shell.invoke("oficina/trailPane", "select", &[X::Int(3), X::Int(3)]);
    shell.wait_for("oficina/trailPane", "anchorRow", "3");
    shell.click("oficina/copyButton");
    shell.wait_for("oficina/trailPane", "lastCopied", "\u{1b}[31mred\u{1b}[0m \u{9b}31mcsi\n");
    shell.click("oficina/filterText");
    shell.wait_for("oficina/filterText", "activeFocus", "true");
    shell.key("oficina/filterText", KEY_A, CONTROL);
    shell.key("oficina/filterText", 0x56, CONTROL);
    shell.wait_for("oficina/filterText", "text", "\u{1b}[31mred\u{1b}[0m \u{9b}31mcsi\n");
    shell.set_property("oficina/filterText", "text", "");
    shell.wait_for("oficina/counts", "text", "9 lines, 0 hidden");
    // The row clicked is the one copied: what the sixth row draws.
    assert_eq!(wait_full_rows(&shell, 9)[5][9], "temp\u{a0}21.5");
    click_row(&shell, 5);
    shell.click("oficina/copyButton");
    shell.wait_for("oficina/trailPane", "lastCopied", "temp\u{a0}21.5\n");
    shell.click("oficina/filterText");
    shell.wait_for("oficina/filterText", "activeFocus", "true");
    shell.key("oficina/filterText", KEY_A, CONTROL);
    shell.key("oficina/filterText", 0x56, CONTROL);
    shell.wait_for("oficina/filterText", "text", "temp\u{a0}21.5\n");
    shell.set_property("oficina/filterText", "text", "");
    // The pasted text as a filter hid every line and so the selection: the row selected again.
    shell.wait_for("oficina/trailPane", "anchorRow", "-1");
    shell.wait_for("oficina/counts", "text", "9 lines, 0 hidden");
    click_row(&shell, 5);
    shell.click("oficina/copyContextButton");
    let copied = shell.wait_until("oficina/trailPane", "lastCopied", Duration::from_secs(10), |c| c.starts_with("20"), "the copy with times");
    let (time, rest) = copied.trim_end_matches('\n').split_once(' ').expect("a time");
    assert!(time.len() == 24 && time.ends_with('Z') && time.as_bytes()[10] == b'T', "{copied:?}");
    assert_eq!(rest, "plant temp\u{a0}21.5");
    // On the clipboard too, pasted back.
    shell.click("oficina/filterText");
    shell.wait_for("oficina/filterText", "activeFocus", "true");
    shell.key("oficina/filterText", KEY_A, CONTROL);
    shell.key("oficina/filterText", 0x56, CONTROL);
    shell.wait_for("oficina/filterText", "text", &copied);
    shell.set_property("oficina/filterText", "text", "");
    shell.wait_for("oficina/counts", "text", "9 lines, 0 hidden");
    // The selection is its lines, not row numbers: rows going away before it leave it on its line;
    // its line hidden, it goes.
    click_row(&shell, 2);
    shell.set_property("oficina/filterText", "text", "heartbeat");
    shell.wait_for("oficina/trailPane", "anchorRow", "0");
    shell.click("oficina/copyButton");
    shell.wait_for("oficina/trailPane", "lastCopied", "heartbeat\n");
    shell.set_property("oficina/filterText", "text", "");
    shell.wait_for("oficina/trailPane", "anchorRow", "2");
    shell.set_property("oficina/filterText", "text", "conveyor");
    shell.wait_for("oficina/trailPane", "anchorRow", "-1");
    assert_eq!(shell.property("oficina/copyButton", "enabled"), "false");
    shell.set_property("oficina/filterText", "text", "");
    shell.wait_for("oficina/counts", "text", "9 lines, 0 hidden");
    // Three lines selected, the middle one hidden: the selection goes, and is no range of rows
    // left to copy what still shows between its ends.
    shell.invoke("oficina/trailPane", "select", &[X::Int(2), X::Int(4)]);
    shell.wait_for("oficina/trailPane", "currentRow", "4");
    shell.click("oficina/copyButton");
    shell.wait_for("oficina/trailPane", "lastCopied", "heartbeat\n\u{1b}[31mred\u{1b}[0m \u{9b}31mcsi\n<b>bold</b>\n");
    shell.set_property("oficina/filterText", "text", "b");
    shell.wait_for("oficina/counts", "text", "9 lines, 6 hidden");
    shell.wait_for("oficina/trailPane", "anchorRow", "-1");
    assert_eq!(shell.property("oficina/copyButton", "enabled"), "false");
    shell.set_property("oficina/filterText", "text", "");
    shell.wait_for("oficina/counts", "text", "9 lines, 0 hidden");
    assert_eq!(shell.property("oficina/trailPane", "anchorRow"), "-1", "gone for good");
    // Two lines selected under a filter, the filter lifted: lines come to show between them, and
    // the selection goes rather than take them in.
    shell.set_property("oficina/filterText", "text", "temp");
    shell.wait_for("oficina/counts", "text", "9 lines, 6 hidden");
    shell.invoke("oficina/trailPane", "select", &[X::Int(0), X::Int(1)]);
    shell.wait_for("oficina/trailPane", "currentRow", "1");
    shell.click("oficina/copyButton");
    shell.wait_for("oficina/trailPane", "lastCopied", "2026-12-09 10:00:00 temp=21.5 item=A\ntemp\u{a0}21.5\n");
    shell.set_property("oficina/filterText", "text", "");
    shell.wait_for("oficina/counts", "text", "9 lines, 0 hidden");
    shell.wait_for("oficina/trailPane", "anchorRow", "-1");
    assert_eq!(shell.property("oficina/copyButton", "enabled"), "false");

    // Following, the newest line stays in view as more arrive than the pane shows; a line
    // selected meanwhile stays selected, on its line, and copies as itself.
    shell.invoke("oficina/trailPane", "select", &[X::Int(1), X::Int(1)]);
    shell.wait_for("oficina/trailPane", "anchorRow", "1");
    let fill: Vec<String> = (0..40).map(|i| format!("fill {i}")).collect();
    append(&plant, &fill.iter().map(String::as_str).collect::<Vec<_>>());
    shell.wait_for("oficina/counts", "text", "49 lines, 0 hidden");
    shell.wait_for("oficina/trailList", "atYEnd", "true");
    assert_eq!((shell.property("oficina/trailPane", "anchorRow"), shell.property("oficina/trailPane", "currentRow")), ("1".to_string(), "1".to_string()));
    shell.click("oficina/copyButton");
    shell.wait_for("oficina/trailPane", "lastCopied", "2026-12-09 10:00:01 conveyor started\n");
    // Following, lines of both logs arriving together, in either order (one log's line may be
    // placed before another's already shown): the newest still in view.
    let mut held = 49;
    for i in 0..6 {
        let (first, second) = if i % 2 == 0 { (&plant, &line) } else { (&line, &plant) };
        append(first, &[&format!("pair {i} a")]);
        append(second, &[&format!("pair {i} b")]);
        held += 2;
        shell.wait_for("oficina/counts", "text", &format!("{held} lines, 0 hidden"));
        shell.wait_for("oficina/trailList", "atYEnd", "true");
    }
    // Paused, arriving lines are held and counted and the view stays where the person left it,
    // whatever log they come from and in whatever order they land.
    shell.click("oficina/followButton");
    shell.wait_for("oficina/followButton", "text", "Follow");
    shell.set_property("oficina/trailList", "contentY", "200");
    shell.wait_for("oficina/trailList", "contentY", "200");
    for i in 0..12 {
        let (first, second) = if i % 2 == 0 { (&plant, &line) } else { (&line, &plant) };
        append(first, &[&format!("paused {i} a")]);
        append(second, &[&format!("paused {i} b")]);
        held += 2;
        shell.wait_for("oficina/counts", "text", &format!("{held} lines, 0 hidden"));
        shell.wait_for("oficina/unseen", "text", &format!("{} new", 2 * (i + 1)));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(shell.property("oficina/trailList", "contentY"), "200", "the view where the person left it, pair {i}");
    }
    // Every pair's lines in the trail's order: each log's in the order it wrote them, the arrivals
    // never going back.
    shell.invoke("oficina/trailPane", "describeAll", &[]);
    let shown: Vec<Vec<String>> = serde_json::from_str(&shell.property("oficina/trailPane", "allRowsJson")).expect("every row");
    assert_eq!(shown.len(), held, "every row");
    for log in ["plant", "line"] {
        let texts: Vec<&str> = shown.iter().filter(|r| r[0] == log && (r[1].starts_with("pair ") || r[1].starts_with("paused "))).map(|r| r[1].as_str()).collect();
        let mut expected = Vec::new();
        for (kind, n) in [("pair", 6), ("paused", 12)] {
            for i in 0..n {
                let plant_first = i % 2 == 0;
                expected.push(format!("{kind} {i} {}", if (log == "plant") == plant_first { "a" } else { "b" }));
            }
        }
        assert_eq!(texts, expected, "{log}'s lines in its order");
    }
    assert!(shown.windows(2).all(|w| w[0][2] <= w[1][2]), "arrivals in order: {:?}", shown.iter().map(|r| &r[2]).collect::<Vec<_>>());
    // Followed again: the count goes and the newest line is in view.
    shell.click("oficina/followButton");
    shell.wait_for("oficina/followButton", "text", "Pause");
    shell.wait_for("oficina/unseen", "text", "");
    shell.wait_for("oficina/trailList", "atYEnd", "true");
    // A flick toward the newest (a negative velocity, pushing past the end) leaves the view at the
    // newest: still following.
    shell.invoke("oficina/trailList", "flick", &[X::Double(0.0), X::Double(-4000.0)]);
    shell.wait_for("oficina/trailList", "moving", "false");
    std::thread::sleep(Duration::from_millis(300));
    shell.wait_for("oficina/trailList", "moving", "false");
    assert_eq!(shell.property("oficina/followButton", "text"), "Pause", "still following");
    // Scrolling away from the newest pauses.
    // A flick toward the oldest lines (a positive velocity; a negative one pushes past the end).
    shell.invoke("oficina/trailList", "flick", &[X::Double(0.0), X::Double(4000.0)]);
    shell.wait_for("oficina/followButton", "text", "Follow");
    shell.click("oficina/followButton");
    shell.wait_for("oficina/followButton", "text", "Pause");
    // A rule named like a filter's mode (`unmatched`) is chosen as that rule: its own line shows,
    // and a line all three rules read, drawn with them in the project's order (which is neither
    // their names' order nor its reverse).
    append(&plant, &["unmatched B123", "2026-12-09 10:00:03 temp=23.0 item=C ALARM M3 unmatched X9"]);
    held += 2;
    shell.wait_for("oficina/counts", "text", &format!("{held} lines, 0 hidden"));
    shell.wait_for("oficina/matchedBox", "count", "6");
    pick(&shell, "matchedBox", 5);
    shell.wait_for("oficina/matchedBox", "currentText", "unmatched");
    wait_rows(
        &shell,
        &[["line", "plant", "unmatched B123", "unmatched"], ["line", "plant", "2026-12-09 10:00:03 temp=23.0 item=C ALARM M3 unmatched X9", "readings, alarms, unmatched"]],
    );
    shell.wait_for("oficina/counts", "text", &format!("{held} lines, {} hidden", held - 2));
    pick(&shell, "matchedBox", 0);
    shell.wait_for("oficina/counts", "text", &format!("{held} lines, 0 hidden"));
    assert_eq!(shell.call("getErrors", &[]), X::Array(vec![]));

    // The instance ended under the window: said, and trailing again starts another, whose lines,
    // numbered from the start again, are each held beside the first one's.
    let _ = Command::new("kill").arg(pid.to_string()).status();
    shell.wait_until("oficina/trailStatus", "text", Duration::from_secs(40), |s| s == "the portal instance ended", "the instance ended");
    let status = trail(&shell);
    assert!(status.ends_with("(started here)"), "{status}");
    let again = t.instance_pid().expect("the new instance's rendezvous");
    assert_ne!(again, pid);
    append(&plant, &["b0", "b1", "b2", "b3", "b4"]);
    shell.wait_for("oficina/counts", "text", &format!("{} lines, 0 hidden", held + 5));
    let texts: Vec<String> = rows(&shell).into_iter().map(|r| r[2].clone()).collect();
    assert_eq!(texts[texts.len() - 5..], ["b0", "b1", "b2", "b3", "b4"]);

    // The window gone, its membership goes, and the instance stops after its grace.
    drop(shell);
    wait_gone(again, Duration::from_secs(40));
}

#[test]
fn an_instance_already_running_is_joined_and_the_project_file_is_found_by_its_stamp() {
    let portal = portal();
    // The project file named last, after a TOML file of another format: found by its stamp.
    let t = Trail::new("zz-project.toml");
    std::fs::write(t.dir.path().join("aa-bench.toml"), "format = \"veredas-bench\"\nversion = 1\n").expect("another TOML file");
    // An instance started first, as another user of the project would (portal's executable with
    // the instances' folder this home holds).
    std::fs::create_dir_all(t.instances()).expect("the instances' folder");
    let mut first = Command::new(&portal)
        .arg("--instance")
        .arg(t.dir.path().join("zz-project.toml"))
        .arg("--instances")
        .arg(t.instances())
        .env("HOME", t.home.path())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("portal starts");
    let until = Instant::now() + Duration::from_secs(20);
    while t.instance_pid().is_none() {
        assert!(Instant::now() < until, "the first instance never wrote its rendezvous");
        std::thread::sleep(Duration::from_millis(100));
    }
    let shell = t.start();
    let status = trail(&shell);
    assert!(status.ends_with(&format!("of {} (joined)", t.dir.path().join("zz-project.toml").display())), "{status}");
    assert_eq!(t.instance_pid(), Some(first.id()));
    assert_eq!(t.members(), ["oficina"], "the window its member, by that name");
    append(&t.log("line.log"), &["joined ok"]);
    wait_rows(&shell, &[["line", "line", "joined ok", ""]]);
    drop(shell);
    // Its only member gone, the instance stops after its grace.
    let until = Instant::now() + Duration::from_secs(40);
    while first.try_wait().expect("its state").is_none() {
        assert!(Instant::now() < until, "the joined instance still runs");
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[test]
fn a_folder_with_no_project_file_says_so_and_trails_nothing() {
    portal();
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder");
    std::fs::write(dir.path().join("bench.toml"), "format = \"veredas-bench\"\nversion = 1\n").expect("a TOML file of another format");
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let home_s = home.path().display().to_string();
    let shell = Shell::start(&[dir.path().to_str().expect("a UTF-8 path")], &[("HOME", &home_s)]);
    shell.wait_for("oficina/trailLogs", "enabled", "true");
    shell.click("oficina/trailLogs");
    shell.wait_for("oficina/trailStatus", "text", &format!("no project file (a TOML file stamped veredas-project) in {}", dir.path().display()));
    assert_eq!(shell.property("oficina/trailLogs", "enabled"), "true", "nothing trailed");
    assert!(!home.path().join(".local/state/veredas/portal").exists(), "no instance started");
}

#[test]
fn an_instance_stalled_and_joined_again_holds_no_line_twice() {
    portal();
    let t = Trail::new("project.toml");
    let plant = t.log("plant.log");
    let shell = t.start();
    trail(&shell);
    let pid = t.instance_pid().expect("the instance's rendezvous");
    append(&plant, &["one", "two", "three"]);
    shell.wait_for("oficina/counts", "text", "3 lines, 0 hidden");
    // Every row in view, a flick toward the oldest bounces back: the newest still in view,
    // still following.
    shell.invoke("oficina/trailList", "flick", &[X::Double(0.0), X::Double(4000.0)]);
    shell.wait_for("oficina/trailList", "moving", "false");
    std::thread::sleep(Duration::from_millis(300));
    shell.wait_for("oficina/trailList", "moving", "false");
    assert_eq!(shell.property("oficina/followButton", "text"), "Pause", "still following");
    // Each log read from its stream's start.
    let until = Instant::now() + Duration::from_secs(20);
    while streams(&shell) != opened(&[("line", "-", "0"), ("plant", "-", "0")]) {
        assert!(Instant::now() < until, "the streams opened: {:?}", streams(&shell));
        std::thread::sleep(Duration::from_millis(100));
    }
    // The instance stalls (a process stopped, swapped out, held by a debugger) past its members'
    // silence: the window says it ended; it goes on.
    let _ = Command::new("kill").args(["-STOP", &pid.to_string()]).status();
    shell.wait_until("oficina/trailStatus", "text", Duration::from_secs(40), |s| s == "the portal instance ended", "the instance taken for ended");
    let _ = Command::new("kill").args(["-CONT", &pid.to_string()]).status();
    // Two lines written while the window counts the instance ended: the instance reads them.
    append(&plant, &["four", "five"]);
    let until = Instant::now() + Duration::from_secs(20);
    while t.kept("plant") < 5 {
        assert!(Instant::now() < until, "the instance kept {} of plant's lines", t.kept("plant"));
        std::thread::sleep(Duration::from_millis(100));
    }
    // Paused, then trailed again at once: the same instance, joined, its lines already held not
    // held twice.
    shell.click("oficina/followButton");
    shell.wait_for("oficina/followButton", "text", "Follow");
    let status = trail(&shell);
    assert!(status.ends_with("(joined)"), "{status}");
    assert_eq!(t.instance_pid(), Some(pid));
    // Each log read on after its last line held (`three`, numbered 2), not from its start: the two
    // lines read meanwhile its kept lines, taken as kept lines and counted as new (C-255's
    // seventeenth refute round); the log that wrote nothing from its start.
    let until = Instant::now() + Duration::from_secs(20);
    while streams(&shell) != opened(&[("line", "-", "0"), ("plant", "2", "2")]) {
        assert!(Instant::now() < until, "the streams opened again: {:?}", streams(&shell));
        std::thread::sleep(Duration::from_millis(100));
    }
    shell.wait_for("oficina/counts", "text", "5 lines, 0 hidden");
    shell.wait_for("oficina/unseen", "text", "2 new");
    shell.click("oficina/followButton");
    shell.wait_for("oficina/followButton", "text", "Pause");
    append(&plant, &["six"]);
    shell.wait_for("oficina/counts", "text", "6 lines, 0 hidden");
    let rows: Vec<[&str; 4]> = ["one", "two", "three", "four", "five", "six"].iter().map(|l| ["line", "plant", l, ""]).collect();
    wait_rows(&shell, &rows);
    drop(shell);
    wait_gone(pid, Duration::from_secs(40));
}

#[test]
fn of_two_project_files_the_first_by_name_is_trailed() {
    portal();
    let t = Trail::new("bb-project.toml");
    std::fs::write(t.dir.path().join("aa-project.toml"), PROJECT).expect("a second project file");
    let shell = t.start();
    let status = trail(&shell);
    assert!(status.ends_with(&format!("of {} (started here)", t.dir.path().join("aa-project.toml").display())), "{status}");
    let pid = t.instance_pid().expect("the instance's rendezvous");
    drop(shell);
    wait_gone(pid, Duration::from_secs(40));
}

/// Where each log's reading last started, by log: the number read on after (`-` for its start),
/// and how many kept lines that read returned before its stream opened.
fn streams(shell: &Shell) -> Vec<(String, String, String)> {
    shell.invoke("oficina/trailPane", "describeStreams", &[]);
    let v: Vec<String> = serde_json::from_str(&shell.property("oficina/trailPane", "streamsJson")).expect("the streams");
    v.into_iter()
        .map(|s| {
            let (after, rest) = s.split_once(' ').expect("a place");
            let (kept, log) = rest.split_once(' ').expect("a count and a log");
            (log.to_string(), after.to_string(), kept.to_string())
        })
        .collect()
}

/// The streams as `(log, after, kept)`, by log.
fn opened(of: &[(&str, &str, &str)]) -> Vec<(String, String, String)> {
    of.iter().map(|(l, a, k)| (l.to_string(), a.to_string(), k.to_string())).collect()
}

/// A log whose id holds a comma, and one that does not.
const COMMA_PROJECT: &str = "\
format = \"veredas-project\"
version = 1
name = \"the commas\"

[[log]]
id = \"plant\"
file = \"plant.log\"

[[log]]
id = \"press 2, infeed\"
file = \"line.log\"
";

#[test]
fn a_long_line_is_drawn_whole_and_a_log_s_id_may_hold_a_comma() {
    portal();
    let t = Trail::with_project("project.toml", COMMA_PROJECT);
    let (plant, press) = (t.log("plant.log"), t.log("line.log"));
    let shell = t.start();
    shell.wait_for("oficina/trailLogs", "enabled", "true");
    shell.click("oficina/trailLogs");
    shell.wait_until("oficina/trailStatus", "text", Duration::from_secs(40), |s| s.starts_with("trailing 2 logs (plant, press 2, infeed) of "), "trailing the two logs");
    let pid = t.instance_pid().expect("the instance's rendezvous");
    append(&press, &["pressed"]);
    shell.wait_for("oficina/counts", "text", "1 lines, 0 hidden");
    let long = format!("{} END-OF-LINE", (0..30).map(|i| format!("word{i:02}x")).collect::<Vec<_>>().join(" ") + &"y".repeat(60));
    assert_eq!(long.chars().count(), 311);
    // And one word of 400 characters (a path, a payload in base64), no space to wrap at.
    let word = format!("{}{}END", "0123456789abcdef".repeat(24), "z".repeat(13));
    assert_eq!(word.chars().count(), 400);
    append(&plant, &[&long, &word]);
    shell.wait_for("oficina/counts", "text", "3 lines, 0 hidden");
    // The log filter offers each log by its whole id, and picks it.
    shell.wait_for("oficina/sourceBox", "count", "3");
    pick(&shell, "sourceBox", 2);
    shell.wait_for("oficina/sourceBox", "currentText", "press 2, infeed");
    wait_rows(&shell, &[["line", "press 2, infeed", "pressed", ""]]);
    shell.wait_for("oficina/counts", "text", "3 lines, 2 hidden");
    pick(&shell, "sourceBox", 1);
    shell.wait_for("oficina/sourceBox", "currentText", "plant");
    shell.wait_for("oficina/counts", "text", "3 lines, 1 hidden");
    // The long line and the long word, wider than the pane, each drawn whole over the lines it
    // needs.
    for (row, text) in [("oficina/trailRow0", &long), ("oficina/trailRow1", &word)] {
        shell.wait_for(row, "drawnText", text);
        assert_eq!(shell.property(row, "truncated"), "false", "{row}");
        assert_eq!(shell.property(row, "fits"), "true", "{row}: every line within the row");
        let lines: i64 = shell.property(row, "drawnLines").parse().expect("a count");
        assert!(lines > 1, "{row}: {lines} lines");
        let height: f64 = shell.property(row, "height").parse().expect("a height");
        assert!(height > 20.0 * (lines - 1) as f64, "{row}: {height} for {lines} lines");
    }
    pick(&shell, "sourceBox", 0);
    shell.wait_for("oficina/counts", "text", "3 lines, 0 hidden");
    drop(shell);
    wait_gone(pid, Duration::from_secs(40));
}

/// Lines written to a log at once, as one write.
fn append_all(log: &Path, text: &str) {
    let mut f = std::fs::OpenOptions::new().append(true).open(log).expect("the log");
    f.write_all(text.as_bytes()).expect("the lines");
    f.flush().expect("flushed");
}

#[test]
fn at_capacity_the_newest_line_still_shows_as_it_arrives() {
    // Timed: run behind the machine's lock (docs/oficina-plan.md, "The crate").
    portal();
    let t = Trail::new("project.toml");
    let plant = t.log("plant.log");
    let shell = t.start();
    trail(&shell);
    let pid = t.instance_pid().expect("the instance's rendezvous");
    // A reading, its rule chosen.
    append(&plant, &["2026-12-09 10:00:00 temp=21.5 item=A"]);
    shell.wait_for("oficina/counts", "text", "1 lines, 0 hidden");
    shell.wait_for("oficina/matchedBox", "count", "4");
    pick(&shell, "matchedBox", 3);
    shell.wait_for("oficina/matchedBox", "currentText", "readings");
    // Fifty thousand lines no rule reads: the reading is let go, and its rule stays chosen, in the
    // box as in what shows.
    append_all(&plant, &(0..50_000).map(|i| format!("fill {i}\n")).collect::<String>());
    shell.wait_until("oficina/counts", "text", Duration::from_secs(120), |c| c == "50000 lines, 50000 hidden, 1 older let go", "the trail full");
    assert_eq!((shell.property("oficina/matchedBox", "currentText"), shell.property("oficina/matchedBox", "currentIndex")), ("readings".to_string(), "3".to_string()));
    // Every line shown, by a filter with case set aside.
    pick(&shell, "matchedBox", 0);
    shell.wait_for("oficina/counts", "text", "50000 lines, 0 hidden, 1 older let go");
    shell.set_property("oficina/filterText", "text", "FILL");
    shell.wait_for("oficina/filterText", "text", "FILL");
    shell.wait_for("oficina/trailList", "atYEnd", "true");
    // Twenty lines at twenty a second, one a write: within two seconds of the last write, all are
    // held and the newest is in view.
    for i in 0..20 {
        append(&plant, &[&format!("fill late {i}")]);
        std::thread::sleep(Duration::from_millis(50));
    }
    let written = Instant::now();
    shell.wait_until("oficina/counts", "text", Duration::from_secs(30), |c| c == "50000 lines, 0 hidden, 21 older let go", "the twenty held");
    let held = written.elapsed();
    shell.wait_for("oficina/trailList", "atYEnd", "true");
    assert!(held < Duration::from_secs(2), "the twenty lines held {held:?} after the last write");
    drop(shell);
    wait_gone(pid, Duration::from_secs(40));
}

/// One log of a long id, and six rules of long names that all read `E42`.
const RULES_PROJECT: &str = "\
format = \"veredas-project\"
version = 1
name = \"the wide rules\"

[[log]]
id = \"plant_conveyor_infeed_and_outfeed_line_two\"
file = \"plant.log\"

[[rule]]
name = \"conveyor_infeed_photo_eye_blocked\"
pattern = \"E(?P<code>\\\\d+)\"

[[rule]]
name = \"motor_overcurrent_warning_level\"
pattern = \"E(?P<code>\\\\d+)\"

[[rule]]
name = \"plc_heartbeat_late_or_missing\"
pattern = \"E(?P<code>\\\\d+)\"

[[rule]]
name = \"sorter_divert_confirmation_lost\"
pattern = \"E(?P<code>\\\\d+)\"

[[rule]]
name = \"emergency_stop_circuit_opened\"
pattern = \"E(?P<code>\\\\d+)\"

[[rule]]
name = \"barcode_reader_no_read_streak\"
pattern = \"E(?P<code>\\\\d+)\"
";

#[test]
fn a_long_log_id_and_wide_rules_wrap_within_the_row_and_leave_the_line_its_room() {
    portal();
    let t = Trail::with_project("project.toml", RULES_PROJECT);
    let plant = t.log("plant.log");
    let shell = t.start();
    shell.wait_for("oficina/trailLogs", "enabled", "true");
    shell.click("oficina/trailLogs");
    shell.wait_until("oficina/trailStatus", "text", Duration::from_secs(40), |s| s.starts_with("trailing 1 log (plant_conveyor_infeed_and_outfeed_line_two) of "), "trailing the log");
    let pid = t.instance_pid().expect("the instance's rendezvous");
    let long = format!("E42 {} END-OF-LINE", (0..30).map(|i| format!("word{i:02}x")).collect::<Vec<_>>().join(" ") + &"y".repeat(60));
    assert_eq!(long.chars().count(), 315);
    append(&plant, &["E42 short line", &long, "a line no rule reads"]);
    shell.wait_for("oficina/counts", "text", "3 lines, 0 hidden");
    let rules = "conveyor_infeed_photo_eye_blocked, motor_overcurrent_warning_level, plc_heartbeat_late_or_missing, sorter_divert_confirmation_lost, emergency_stop_circuit_opened, barcode_reader_no_read_streak";
    // Each row's log, line and rules drawn whole within the row, each wrapped onto lines below as
    // it needs, the line given at least two fifths of the row.
    for (row, text) in [("oficina/trailRow0", "E42 short line"), ("oficina/trailRow1", long.as_str())] {
        shell.wait_for(row, "drawnText", text);
        assert_eq!(shell.property(row, "drawnRules"), rules, "{row}");
        assert_eq!(shell.property(row, "fits"), "true", "{row}: every text within its width and the row's");
        let share: f64 = shell.property(row, "textShare").parse().expect("a share");
        assert!(share >= 0.4, "{row}: the line has {share} of the row");
        let rules_lines: i64 = shell.property(row, "rulesLines").parse().expect("a count");
        assert!(rules_lines > 1, "{row}: the rules over {rules_lines} lines");
    }
    let lines: i64 = shell.property("oficina/trailRow1", "drawnLines").parse().expect("a count");
    assert!(lines > 1, "the long line over {lines} lines");
    // The log's id wrapped onto a second line, not cut, on each row; on the row no rule reads, the
    // row as tall as the log's lines.
    for row in ["oficina/trailRow0", "oficina/trailRow1", "oficina/trailRow2"] {
        let log_lines: i64 = shell.property(row, "logLines").parse().expect("a count");
        assert!(log_lines > 1, "{row}: the log's id over {log_lines} lines");
        assert_eq!(shell.property(row, "logTruncated"), "false", "{row}");
    }
    shell.wait_for("oficina/trailRow2", "drawnText", "a line no rule reads");
    assert_eq!(shell.property("oficina/trailRow2", "drawnRules"), "");
    assert_eq!(shell.property("oficina/trailRow2", "fits"), "true", "the row no rule reads as tall as its log's lines");
    drop(shell);
    wait_gone(pid, Duration::from_secs(40));
}

#[test]
fn a_running_instance_s_kept_lines_are_held_in_arrival_order_when_joined() {
    // Another member keeps the instance (as supervisão or comissionador would) while the logs are
    // written more than `LATE` apart: the window, joining it, takes each log's kept lines by their
    // stamps, the logs' lines interleaved, as if it had read them as they came (C-255's sixteenth
    // refute round).
    let portal = portal();
    let t = Trail::new("project.toml");
    std::fs::create_dir_all(t.instances()).expect("the instances' folder");
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().expect("a runtime");
    let opts = veredas_portal::shared::OpenOptions { dir: Some(t.instances()), ..veredas_portal::shared::OpenOptions::new("keeper") };
    let keeper = rt.block_on(veredas_portal::shared::open(&t.dir.path().join("project.toml"), &portal, &opts)).expect("the instance");
    let pid = t.instance_pid().expect("the instance's rendezvous");
    let gap = Duration::from_millis(veredas_oficina::trail::LATE as u64 + 1_000);
    append(&t.log("plant.log"), &["p0 first"]);
    std::thread::sleep(gap);
    append(&t.log("line.log"), &["l0 second"]);
    std::thread::sleep(gap);
    append(&t.log("plant.log"), &["p1 third"]);
    // Its kept lines read once the instance has read the last.
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        let lines = rt.block_on(keeper.client.log_lines("plant", None, None)).expect("plant's kept lines");
        if lines.lines.len() == 2 {
            break;
        }
        assert!(Instant::now() < until, "the instance read {} of plant's lines", lines.lines.len());
        std::thread::sleep(Duration::from_millis(100));
    }
    let shell = t.start();
    let status = trail(&shell);
    assert!(status.ends_with("(joined)"), "{status}");
    shell.wait_for("oficina/counts", "text", "3 lines, 0 hidden");
    let drawn = wait_full_rows(&shell, 3);
    let texts: Vec<&str> = drawn.iter().map(|r| r[9].as_str()).collect();
    assert_eq!(texts, ["p0 first", "l0 second", "p1 third"]);
    assert!(drawn.windows(2).all(|w| w[0][4] <= w[1][4]), "arrivals in order: {drawn:?}");
    drop(shell);
    drop(keeper);
    drop(rt);
    wait_gone(pid, Duration::from_secs(40));
}

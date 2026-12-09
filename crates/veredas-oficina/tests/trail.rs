//! Log trailing (C-255), driven through the window as a person drives it, on a real portal
//! instance: the project's logs trailed from the logs pane, which joins the project's shared
//! instance (C-099), starting it from portal's executable beside Oficina's when none runs; the
//! lines a test writes to the log shown as they arrive, matched and unmatched alike, drawn as their
//! characters; filtered, paused and followed, copied; and the instance gone once the window is.
//!
//! Portal's executable must be built in the same build folder (`cargo build -p veredas-portal
//! --bin veredas-portal`, under the engine lock): the test says so if it is not.
#![cfg(target_os = "linux")]

mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{Shell, X};

const PROJECT: &str = "\
format = \"veredas-project\"
version = 1
name = \"the trail\"

[[log]]
id = \"plant\"
file = \"plant.log\"
timestamp = { pattern = \"^(?P<ts>\\\\d{4}-\\\\d{2}-\\\\d{2} \\\\d{2}:\\\\d{2}:\\\\d{2})\", formats = [\"%Y-%m-%d %H:%M:%S\"] }

[[rule]]
name = \"readings\"
pattern = \"temp=(?P<temp>[0-9.]+) item=(?P<item>\\\\w+)\"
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

/// The rows the pane draws: kind, log, text as drawn, rules.
fn rows(shell: &Shell) -> Vec<[String; 4]> {
    shell.invoke("oficina/trailPane", "describe", &[]);
    serde_json::from_str(&shell.property("oficina/trailPane", "rowsJson")).expect("the rows")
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

/// The instance this home holds: its process, from its rendezvous file.
fn instance_pid(home: &Path) -> Option<u32> {
    let dir = home.join(".local/state/veredas/portal");
    let file = std::fs::read_dir(dir).ok()?.filter_map(Result::ok).map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "toml"))?;
    let text = std::fs::read_to_string(file).ok()?;
    text.lines().find_map(|l| l.strip_prefix("pid = ")).and_then(|v| v.trim().parse().ok())
}

#[test]
fn the_project_s_log_lines_are_trailed_matched_or_not_filtered_paused_and_copied() {
    let portal = portal();
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
    std::fs::write(dir.path().join("project.toml"), PROJECT).expect("the project");
    let log = dir.path().join("plant.log");
    std::fs::write(&log, "").expect("the log");
    // A home of the test's own: the instance's rendezvous lives there, apart from the machine's.
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let cache = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache"))).expect("a cache folder");
    let (home_s, cache_s) = (home.path().display().to_string(), cache.display().to_string());
    let shell = Shell::start(&[dir.path().to_str().expect("a UTF-8 path")], &[("HOME", &home_s), ("XDG_CACHE_HOME", &cache_s)]);

    // Nothing is trailed until a person asks.
    assert_eq!(instance_pid(home.path()), None);
    shell.wait_for("oficina/trailLogs", "enabled", "true");
    shell.click("oficina/trailLogs");
    shell.wait_until("oficina/trailStatus", "text", Duration::from_secs(40), |s| s.starts_with("trailing 1 log of "), "trailing 1 log");
    assert!(shell.property("oficina/trailStatus", "text").ends_with("(started here)"));
    assert_eq!(shell.property("oficina/trailLogs", "enabled"), "false", "trailed once");
    let pid = instance_pid(home.path()).expect("the instance's rendezvous");
    assert!(Path::new(&format!("/proc/{pid}")).exists(), "the instance runs");
    assert!(std::fs::read_link(format!("/proc/{pid}/exe")).expect("its executable").ends_with("veredas-portal"), "{}", portal.display());

    // Lines as the log gets them: a reading the rule reads, a stamped line and a plain one no rule
    // reads, and a line holding a terminal's escapes, drawn as their pictures.
    append(&log, &["2026-12-09 10:00:00 temp=21.5 item=A", "2026-12-09 10:00:01 conveyor started", "heartbeat", "\u{1b}[31mALARM\u{1b}[0m M1"]);
    wait_rows(
        &shell,
        &[
            ["line", "plant", "2026-12-09 10:00:00 temp=21.5 item=A", "readings"],
            ["line", "plant", "2026-12-09 10:00:01 conveyor started", ""],
            ["line", "plant", "heartbeat", ""],
            ["line", "plant", "\u{241b}[31mALARM\u{241b}[0m M1", ""],
        ],
    );
    shell.wait_for("oficina/counts", "text", "4 lines, 0 hidden");

    // Filtered by text, its case aside, and by the rules: a filter hides and never drops.
    shell.click("oficina/filterText");
    shell.type_text("oficina/filterText", "CONVEYOR");
    wait_rows(&shell, &[["line", "plant", "2026-12-09 10:00:01 conveyor started", ""]]);
    shell.wait_for("oficina/counts", "text", "4 lines, 3 hidden");
    shell.set_property("oficina/caseBox", "checked", "true");
    wait_rows(&shell, &[]);
    shell.set_property("oficina/caseBox", "checked", "false");
    shell.set_property("oficina/filterText", "text", "");
    shell.set_property("oficina/matchedBox", "currentIndex", "2");
    shell.invoke("oficina/trailPane", "applyFilter", &[]);
    wait_rows(
        &shell,
        &[
            ["line", "plant", "2026-12-09 10:00:01 conveyor started", ""],
            ["line", "plant", "heartbeat", ""],
            ["line", "plant", "\u{241b}[31mALARM\u{241b}[0m M1", ""],
        ],
    );
    // The rule itself, offered once a line it read is held.
    shell.set_property("oficina/matchedBox", "currentIndex", "3");
    shell.invoke("oficina/trailPane", "applyFilter", &[]);
    wait_rows(&shell, &[["line", "plant", "2026-12-09 10:00:00 temp=21.5 item=A", "readings"]]);
    shell.set_property("oficina/matchedBox", "currentIndex", "0");
    shell.invoke("oficina/trailPane", "applyFilter", &[]);
    shell.wait_for("oficina/counts", "text", "4 lines, 0 hidden");

    // Paused, arriving lines are held and counted; followed again, the count goes.
    shell.click("oficina/followButton");
    shell.wait_for("oficina/followButton", "text", "Follow");
    append(&log, &["2026-12-09 10:00:02 temp=22.0 item=B", "late"]);
    shell.wait_for("oficina/unseen", "text", "2 new");
    shell.wait_for("oficina/counts", "text", "6 lines, 0 hidden");
    shell.click("oficina/followButton");
    shell.wait_for("oficina/followButton", "text", "Pause");
    shell.wait_for("oficina/unseen", "text", "");

    // Copied: the selected rows' text exactly, the escapes as the log has them; or with each
    // line's arrival (UTC) and log before it.
    // A click on the third row, then the fourth with Shift (Spix clicks without modifiers: the
    // pane's own `select`, which a shift-click calls).
    shell.click("oficina/trailRow2");
    shell.wait_for("oficina/trailPane", "anchorRow", "2");
    shell.invoke("oficina/trailPane", "select", &[X::Int(2), X::Int(3)]);
    shell.click("oficina/copyButton");
    shell.wait_for("oficina/trailPane", "lastCopied", "heartbeat\n\u{1b}[31mALARM\u{1b}[0m M1\n");
    shell.click("oficina/copyContextButton");
    let copied = shell.wait_until("oficina/trailPane", "lastCopied", Duration::from_secs(10), |c| c.starts_with("20"), "the copy with times");
    let lines: Vec<&str> = copied.lines().collect();
    assert_eq!(lines.len(), 2, "{copied:?}");
    for (line, text) in lines.iter().zip(["heartbeat", "\u{1b}[31mALARM\u{1b}[0m M1"]) {
        // `2026-12-09T09:00:00.123Z plant <text>`: a UTC time to the millisecond, the log, the text.
        let (time, rest) = line.split_once(' ').expect("a time");
        assert!(time.len() == 24 && time.ends_with('Z') && time.as_bytes()[10] == b'T', "{line:?}");
        assert_eq!(rest, format!("plant {text}"));
    }
    assert_eq!(shell.call("getErrors", &[]), X::Array(vec![]));

    // The window gone, its membership goes, and the instance stops after its grace.
    drop(shell);
    let until = Instant::now() + Duration::from_secs(40);
    while Path::new(&format!("/proc/{pid}")).exists() && !std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default().contains(") Z ") {
        assert!(Instant::now() < until, "the instance {pid} still runs 40 s after the window went");
        std::thread::sleep(Duration::from_millis(200));
    }
}

//! An earlier run's record opened (C-260), driven through the window as a person drives it, over
//! the real executables (comissionador's runs, portal's instance, the bench's plant): the project's
//! kept records listed, one opened becoming the pane's record, signed by a witness later (in a
//! window started afresh), noted and drawn as a record a run just kept is (C-257, C-259).
//!
//! The executables must be built in the same build folder as Oficina's: `cargo build -p
//! veredas-comissionador -p veredas-portal -p veredas-maquinar --bins` (under the engine lock).
//!
//! The tests over live runs are Linux's alone: a run in the Runs pane joins the project's shared
//! portal instance, which portal serves on Linux only (Windows waits with portal's P-024), and is
//! stopped by Linux's interrupt (C-257). The pick under each style reads records planted by the
//! test and runs everywhere, Windows 11's own style (FluentWinUI3) among them.

mod common;
#[cfg(target_os = "linux")]
mod plant;

use std::path::Path;
use std::time::Duration;

use common::{Shell, X};

const KEY_RETURN: i64 = 0x0100_0004;
#[cfg(target_os = "linux")]
use plant::Plant;

const PANE: &str = "oficina/runsPane";
const KEY_ESCAPE: i64 = 0x0100_0000;

fn item(name: &str) -> String {
    format!("{PANE}/{name}")
}

fn reveal(shell: &Shell, name: &str) {
    assert_eq!(shell.act(PANE, "reveal", &[X::Str(name.into())]), X::Bool(true), "{name}");
    std::thread::sleep(Duration::from_millis(100));
}

#[cfg(target_os = "linux")]
fn phase(shell: &Shell, expected: &str, within: Duration) {
    shell.wait_until(PANE, "phase", within, |p| p == expected, expected);
}

/// Run the test named `name`, writing nothing, to its end: its record's folder.
#[cfg(target_os = "linux")]
fn run(shell: &Shell, name: &str) -> String {
    let tests: Vec<String> = serde_json::from_str(&shell.property(PANE, "testsJson")).expect("the tests");
    let index = tests.iter().position(|t| t == name).unwrap_or_else(|| panic!("{name} in {tests:?}")).to_string();
    shell.set_property(&item("testPick"), "currentIndex", &index);
    shell.wait_for(&item("testPick"), "currentText", name);
    reveal(shell, "checkRun");
    shell.click(&item("checkRun"));
    phase(shell, "ready", Duration::from_secs(30));
    reveal(shell, "startRun");
    shell.click(&item("startRun"));
    phase(shell, "ended", Duration::from_secs(90));
    let kept = shell.wait_until(&item("runKept"), "text", Duration::from_secs(10), |t| t.starts_with("kept in "), "the record's folder");
    kept.strip_prefix("kept in ").expect("its words").to_string()
}

/// The records' list opened as a person opens it (read again then), and closed: what it says.
fn listed(shell: &Shell, before: &str) -> Vec<(String, String, bool)> {
    reveal(shell, "recordPick");
    shell.click(&item("recordPick"));
    shell.wait_for(PANE, "recordsOpen", "true");
    let json = shell.wait_until(PANE, "recordsJson", Duration::from_secs(20), |j| j != before, "the list read again");
    shell.key(&item("recordPick"), KEY_ESCAPE, 0);
    shell.wait_for(PANE, "recordsOpen", "false");
    let v: Vec<serde_json::Value> = serde_json::from_str(&json).expect("the list");
    v.iter().map(|r| (r["folder"].as_str().expect("a folder").to_string(), r["said"].as_str().expect("its words").to_string(), r["read"].as_bool().expect("read"))).collect()
}

/// Open the record at `index` of the list, as a person picks it and presses Open.
#[cfg(target_os = "linux")]
fn open(shell: &Shell, index: usize, folder: &str) {
    shell.invoke(PANE, "pick", &[X::Int(index as i64)]);
    shell.wait_for(PANE, "pickedFolder", folder);
    reveal(shell, "openRecord");
    shell.click(&item("openRecord"));
    shell.wait_for(&item("runKept"), "text", &format!("kept in {folder}"));
}

#[cfg(target_os = "linux")]
fn signed_as(shell: &Shell, role: usize, name: &str) {
    reveal(shell, "record");
    shell.set_property(&item("signRole"), "currentIndex", &role.to_string());
    shell.set_property(&item("signName"), "text", name);
    shell.click(&item("signRecord"));
}

#[cfg(target_os = "linux")]
#[test]
fn an_earlier_run_s_record_is_opened_and_signed_by_a_witness_later() {
    let t = Plant::new();
    // A record of another version kept beside the tests', and a run being kept (no report yet).
    std::fs::create_dir_all(t.dir.path().join("runs/x/0001")).expect("a run's folder");
    std::fs::write(t.dir.path().join("runs/x/0001/report.toml"), "format = \"veredas-report\"\nversion = 2\n").expect("a report");
    std::fs::create_dir_all(t.dir.path().join("runs/x/0002")).expect("a run being kept");
    let shell = t.start();
    shell.wait_for(&item("runStatus"), "text", "6 test file(s)");
    // Two runs of the test naming its signers, the first signed by its tester; one of the test in
    // a folder of its own (its runs beside it).
    let kept = run(&shell, "none.test");
    assert_eq!(kept, "runs/n/0001");
    signed_as(&shell, 0, "Ana Lima");
    shell.wait_for(&item("recordStanding"), "text", "awaiting witness");
    let kept = run(&shell, "none.test");
    assert_eq!(kept, "runs/n/0002");
    let kept = run(&shell, "sub/deep.test");
    assert_eq!(kept, "sub/runs/d/0001");
    let list = listed(&shell, "[]");
    assert_eq!(
        list,
        [
            ("runs/n/0002".to_string(), "N run 2: passed, awaiting tester, witness".to_string(), true),
            ("runs/n/0001".to_string(), "N run 1: passed, awaiting witness".to_string(), true),
            ("runs/x/0001".to_string(), "runs/x/0001: report.toml: `veredas-report` version 2 is not `veredas-report` version 1: this Oficina reads that one alone".to_string(), false),
            ("sub/runs/d/0001".to_string(), "D run 1: passed, unsigned".to_string(), true),
        ]
    );

    // A test checked first (its run offered), then the earlier record opened: the pane's record,
    // the run shown before cleared, the check's offer gone with its phase.
    let tests: Vec<String> = serde_json::from_str(&shell.property(PANE, "testsJson")).expect("the tests");
    shell.set_property(&item("testPick"), "currentIndex", &tests.iter().position(|t| t == "none.test").expect("none.test").to_string());
    reveal(&shell, "checkRun");
    shell.click(&item("checkRun"));
    phase(&shell, "ready", Duration::from_secs(30));
    open(&shell, 1, "runs/n/0001");
    shell.expect(PANE, "phase", &"opened", "");
    shell.expect_shown(&item("startRun"), false, "the check's offer gone");
    shell.expect(&item("recordStanding"), "text", &"awaiting witness", "");
    let signatures = shell.property(&item("recordSignatures"), "text");
    assert!(signatures.starts_with("tester: Ana Lima, "), "{signatures}");
    shell.expect(&item("runVerdict"), "text", &"", "the run shown before cleared");
    shell.expect_value(
        || {
            shell.invoke(PANE, "describe", &[]);
            shell.property(PANE, "rowsJson")
        },
        "[]",
        "its rows cleared",
    );
    shell.expect(&item("runStatus"), "text", &"opened the record kept in runs/n/0001", "");
    // Signed by the witness, noted refused (signed), drawn as a record kept.
    signed_as(&shell, 1, "Rui Costa");
    shell.wait_for(&item("recordStanding"), "text", "signed");
    let signatures = shell.property(&item("recordSignatures"), "text");
    assert!(signatures.contains("\nwitness: Rui Costa, "), "{signatures}");
    reveal(&shell, "record");
    shell.set_property(&item("recordNote"), "text", "late");
    shell.click(&item("setNote"));
    shell.wait_until(&item("recordError"), "text", Duration::from_secs(20), |e| e.starts_with("signed: "), "the note refused once signed");
    let out = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder for the document");
    let pdf = out.path().join("n-1.pdf");
    shell.invoke(PANE, "drawAt", &[X::Str(format!("file://{}", pdf.display()))]);
    shell.wait_until(&item("drawStatus"), "text", Duration::from_secs(60), |s| s.starts_with(&format!("drawn in {}: ", pdf.display())), "drawn");
    let text = pdftotext(&pdf);
    for said in ["N · run 1", "passed · signed", "tester Ana Lima", "witness Rui Costa", "Record runs/n/0001/report.toml"] {
        assert!(flat(&text).contains(&flat(said)), "{said:?} in:\n{text}");
    }
    // The list read again: as the records now stand.
    let now = listed(&shell, &shell.property(PANE, "recordsJson"));
    assert_eq!(now[1].1, "N run 1: passed, signed");
    // The record that cannot be read, opened: why, no standing, nothing said of the drawing before.
    open(&shell, 2, "runs/x/0001");
    shell.expect(&item("drawStatus"), "text", &"", "");
    shell.wait_for(&item("recordError"), "text", "report.toml: `veredas-report` version 2 is not `veredas-report` version 1: this Oficina reads that one alone");
    shell.expect(&item("recordStanding"), "text", &"", "");
    // A folder the list does not name a run's: refused, the record shown kept.
    // Folders the list does not name: refused by their words, the record shown kept.
    for folder in ["runs/n", "runs/q/runs/z/0001", "runs/n/0003"] {
        shell.invoke(PANE, "openRecordAt", &[X::Str(folder.into())]);
        shell.wait_for(&item("recordError"), "text", &format!("{folder} is no record the list names"));
        shell.expect(&item("runKept"), "text", &"kept in runs/x/0001", "");
    }
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
    shell.close_window();
    drop(shell);

    // Later, a window started afresh: the second run's record opened and signed by its tester and
    // its witness, the record as comissionador keeps it.
    let shell = t.start();
    shell.wait_for(&item("runStatus"), "text", "6 test file(s)");
    let list = listed(&shell, "[]");
    assert_eq!(list[0].1, "N run 2: passed, awaiting tester, witness");
    open(&shell, 0, "runs/n/0002");
    // Noted while unsigned: the note set, as for a record kept.
    reveal(&shell, "record");
    shell.set_property(&item("recordNote"), "text", "witnessed the day after");
    shell.click(&item("setNote"));
    shell.wait_for(&item("recordNoteShown"), "text", "witnessed the day after");
    signed_as(&shell, 1, "Rui Costa");
    shell.wait_for(&item("recordStanding"), "text", "awaiting tester");
    signed_as(&shell, 0, "Ana Lima");
    shell.wait_for(&item("recordStanding"), "text", "signed");
    let kept = std::fs::read_to_string(t.dir.path().join("runs/n/0002/report.toml")).expect("the report");
    let r = veredas_oficina::record::parse(&kept).expect("the report reads");
    assert_eq!(r.signatures.iter().map(|g| (g.role.as_str(), g.name.as_str())).collect::<Vec<_>>(), [("witness", "Rui Costa"), ("tester", "Ana Lima")]);
    // While a run is under way, no record opens.
    let tests: Vec<String> = serde_json::from_str(&shell.property(PANE, "testsJson")).expect("the tests");
    let long = tests.iter().position(|t| t == "long.test").expect("long.test").to_string();
    shell.set_property(&item("testPick"), "currentIndex", &long);
    reveal(&shell, "checkRun");
    shell.click(&item("checkRun"));
    phase(&shell, "ready", Duration::from_secs(30));
    reveal(&shell, "startRun");
    shell.click(&item("startRun"));
    phase(&shell, "running", Duration::from_secs(30));
    // Neither the list nor Open answers a person meanwhile, and the pane refuses all the same.
    shell.expect_together(&[(&item("recordPick"), "enabled", "false"), (&item("openRecord"), "enabled", "false")], "");
    shell.invoke(PANE, "openRecordAt", &[X::Str("runs/n/0001".into())]);
    shell.wait_for(&item("recordError"), "text", "a run is under way: a record opens once it ends");
    shell.click(&item("stopRun"));
    phase(&shell, "ended", Duration::from_secs(60));
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

#[cfg(target_os = "linux")]
#[test]
fn a_pick_survives_a_slow_listing_and_an_answer_for_one_record_never_lands_on_another() {
    let t = Plant::new();
    let shell = t.start();
    shell.wait_for(&item("runStatus"), "text", "6 test file(s)");
    let kept = run(&shell, "none.test");
    assert_eq!(kept, "runs/n/0001");
    let kept = run(&shell, "none.test");
    assert_eq!(kept, "runs/n/0002");
    // Three thousand records after them (`zz/…` sorts last), so a listing takes a while.
    let kept = std::fs::read_to_string(t.dir.path().join("runs/n/0001/report.toml")).expect("a report");
    for i in 0..3000 {
        let run = t.dir.path().join(format!("zz/runs/t{i:04}/0001"));
        std::fs::create_dir_all(&run).expect("a run's folder");
        std::fs::write(run.join("report.toml"), &kept).expect("a report");
    }
    let first = listed(&shell, "[]");
    assert_eq!((first[0].0.as_str(), first[1].0.as_str(), first.len()), ("runs/n/0002", "runs/n/0001", 3002));
    // A record kept since, sorting first: the next listing moves every place by one. The person
    // opens the list and picks the second record while the old list still shows.
    std::fs::create_dir_all(t.dir.path().join("runs/a/0001")).expect("a run's folder");
    std::fs::write(t.dir.path().join("runs/a/0001/report.toml"), &kept).expect("a report");
    let before = shell.property(PANE, "recordsJson");
    reveal(&shell, "recordPick");
    shell.click(&item("recordPick"));
    shell.wait_for(PANE, "recordsOpen", "true");
    shell.invoke(PANE, "pick", &[X::Int(1)]);
    shell.expect(PANE, "recordsJson", &before, "picked while the old list showed");
    shell.key(&item("recordPick"), KEY_ESCAPE, 0);
    shell.wait_until(PANE, "recordsJson", Duration::from_secs(60), |j| j != before, "the listing's end");
    // The pick is the record picked, at its new place.
    shell.wait_for(PANE, "pickedFolder", "runs/n/0001");
    shell.wait_for(&item("recordPick"), "currentIndex", "2");
    reveal(&shell, "openRecord");
    shell.click(&item("openRecord"));
    shell.wait_for(&item("runKept"), "text", "kept in runs/n/0001");
    // A record whose signing takes a while (40,000 values reported): signed, and before the answer
    // comes, another opened. The answer is not shown on the record opened after it.
    let slow = t.dir.path().join("runs/s/0001");
    std::fs::create_dir_all(&slow).expect("a run's folder");
    let rows: String = (0..40_000).map(|k| format!("\n[[reported]]\nstep = \"r\"\nattempt = 1\ntext = \"v{k} = 1\"\nnote = false\n")).collect();
    std::fs::write(slow.join("report.toml"), format!("{kept}{rows}")).expect("a long report");
    let list = listed(&shell, &shell.property(PANE, "recordsJson"));
    let at = |folder: &str| list.iter().position(|r| r.0 == folder).unwrap_or_else(|| panic!("{folder}"));
    open(&shell, at("runs/s/0001"), "runs/s/0001");
    signed_as(&shell, 0, "Ana Lima");
    open(&shell, at("runs/n/0002"), "runs/n/0002");
    // Comissionador's answer for the slow record arrives meanwhile: the record shown keeps its own.
    let until = std::time::Instant::now() + Duration::from_secs(30);
    while !std::fs::read_to_string(slow.join("report.toml")).expect("the report").contains("name = \"Ana Lima\"") {
        assert!(std::time::Instant::now() < until, "the slow record never signed");
        std::thread::sleep(Duration::from_millis(200));
    }
    std::thread::sleep(Duration::from_secs(2));
    shell.expect(&item("runKept"), "text", &"kept in runs/n/0002", "");
    shell.expect(&item("recordStanding"), "text", &"awaiting tester, witness", "");
    shell.expect(&item("recordSignatures"), "text", &"", "");
    shell.expect(&item("recordError"), "text", &"", "");
    let second = veredas_oficina::record::parse(&std::fs::read_to_string(t.dir.path().join("runs/n/0002/report.toml")).expect("the report")).expect("reads");
    assert!(second.signatures.is_empty());

    // The slow record opened again and signed by its witness, then opened once more on the same
    // pick before the answer comes: its own answer shown, as the disk holds it.
    open(&shell, at("runs/s/0001"), "runs/s/0001");
    shell.wait_for(&item("recordStanding"), "text", "awaiting witness");
    signed_as(&shell, 1, "Rui Costa");
    reveal(&shell, "openRecord");
    shell.click(&item("openRecord"));
    let until = std::time::Instant::now() + Duration::from_secs(30);
    while !std::fs::read_to_string(slow.join("report.toml")).expect("the report").contains("name = \"Rui Costa\"") {
        assert!(std::time::Instant::now() < until, "the slow record never signed by its witness");
        std::thread::sleep(Duration::from_millis(200));
    }
    shell.wait_for(&item("recordStanding"), "text", "signed");
    shell.wait_until(&item("recordSignatures"), "text", Duration::from_secs(10), |t| t.contains("witness: Rui Costa, "), &format!("{}({})", "contains", "witness: Rui Costa, "));

    // A record reached since through a link (its test's folder moved, a link in its place):
    // refused; then put back.
    std::fs::rename(t.dir.path().join("runs/n"), t.dir.path().join("moved-n")).expect("moved");
    std::os::unix::fs::symlink(t.dir.path().join("moved-n"), t.dir.path().join("runs/n")).expect("a link");
    shell.invoke(PANE, "openRecordAt", &[X::Str("runs/n/0002".into())]);
    shell.wait_for(&item("recordError"), "text", "runs/n/0002 is no record the list names");
    std::fs::remove_file(t.dir.path().join("runs/n")).expect("the link removed");
    std::fs::rename(t.dir.path().join("moved-n"), t.dir.path().join("runs/n")).expect("put back");

    // A record picked, then gone from the disk: its words; the list read again clears the pick.
    shell.invoke(PANE, "pick", &[X::Int(at("runs/a/0001") as i64)]);
    shell.wait_for(PANE, "pickedFolder", "runs/a/0001");
    std::fs::remove_dir_all(t.dir.path().join("runs/a")).expect("removed");
    reveal(&shell, "openRecord");
    shell.click(&item("openRecord"));
    shell.wait_for(&item("recordError"), "text", "the record kept in runs/a/0001 is gone since the list was read: read the list again");
    let gone = listed(&shell, &shell.property(PANE, "recordsJson"));
    assert!(!gone.iter().any(|r| r.0 == "runs/a/0001"));
    shell.wait_for(PANE, "pickedFolder", "");
    shell.expect(&item("openRecord"), "enabled", &"false", "");

    // The list open while a listing replaces it and moves the pick: its highlight follows the pick,
    // and Return keeps it.
    let pick = gone.iter().position(|r| r.0 == "runs/n/0002").expect("runs/n/0002");
    shell.invoke(PANE, "pick", &[X::Int(pick as i64)]);
    shell.wait_for(PANE, "pickedFolder", "runs/n/0002");
    std::fs::create_dir_all(t.dir.path().join("runs/b/0001")).expect("a run's folder");
    std::fs::write(t.dir.path().join("runs/b/0001/report.toml"), &kept).expect("a report sorting first");
    let before = shell.property(PANE, "recordsJson");
    reveal(&shell, "recordPick");
    shell.click(&item("recordPick"));
    shell.wait_for(PANE, "recordsOpen", "true");
    shell.wait_until(PANE, "recordsJson", Duration::from_secs(60), |j| j != before, "the listing's end, the list open");
    shell.wait_for(&item("recordPick"), "currentIndex", &(pick + 1).to_string());
    shell.wait_for(&item("recordPick"), "highlighted", &(pick + 1).to_string());
    shell.wait_for(PANE, "recordsOpen", "true");
    shell.key(&item("recordPick"), KEY_RETURN, 0);
    shell.wait_for(PANE, "recordsOpen", "false");
    shell.expect(PANE, "pickedFolder", &"runs/n/0002", "");
    // The person's next opening reads the list again (the opening that followed the pick was the
    // window's own, which reads nothing): a record kept since is in it.
    std::fs::create_dir_all(t.dir.path().join("runs/c/0001")).expect("a run's folder");
    std::fs::write(t.dir.path().join("runs/c/0001/report.toml"), &kept).expect("a report");
    let again = listed(&shell, &shell.property(PANE, "recordsJson"));
    assert!(again.iter().any(|r| r.0 == "runs/c/0001"), "{again:?}");
    // A record's folder that cannot be read since the listing: said with the system's words, not
    // as gone.
    let pick = again.iter().position(|r| r.0 == "runs/c/0001").expect("runs/c/0001");
    shell.invoke(PANE, "pick", &[X::Int(pick as i64)]);
    shell.wait_for(PANE, "pickedFolder", "runs/c/0001");
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(t.dir.path().join("runs/c"), std::fs::Permissions::from_mode(0o000)).expect("unreadable");
    reveal(&shell, "openRecord");
    shell.click(&item("openRecord"));
    let said = shell.wait_until(&item("recordError"), "text", Duration::from_secs(20), |e| e.starts_with("the record kept in runs/c/0001 cannot be reached since the list was read: "), "unreachable");
    std::fs::set_permissions(t.dir.path().join("runs/c"), std::fs::Permissions::from_mode(0o755)).expect("readable again");
    assert!(said.contains("ermission denied"), "{said}");
    // Its test's folder replaced by a file since: said with the system's words too.
    std::fs::remove_dir_all(t.dir.path().join("runs/c")).expect("removed");
    std::fs::write(t.dir.path().join("runs/c"), "a file").expect("a file in its place");
    shell.click(&item("openRecord"));
    let said = shell.wait_until(&item("recordError"), "text", Duration::from_secs(20), |e| e.contains("Not a directory"), "not a directory");
    assert!(said.starts_with("the record kept in runs/c/0001 cannot be reached since the list was read: "), "{said}");
    std::fs::remove_file(t.dir.path().join("runs/c")).expect("removed");
    assert!(shell.errors().is_empty(), "{:?}", shell.errors());
}

/// The reference's worked example (`docs/report-schema.md`), a whole report.
fn reference() -> String {
    let doc = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/report-schema.md")).expect("the reference");
    let section = doc.split("## The worked example").nth(1).expect("its section");
    section.split("```toml\n").nth(1).and_then(|b| b.split("\n```").next()).expect("its TOML block").to_string() + "\n"
}

/// Under the styles whose list opens over a transition (Windows 11's FluentWinUI3, Material) and
/// one whose list opens at once (Fusion, Linux's): a quick listing that ends while the list is
/// still opening, a record kept since moving the pick by one; Return pressed as soon as the listing
/// ends (the list still opening) and pressed once the list is fully open each keep the pick.
#[test]
fn a_pick_keeps_its_record_when_a_quick_listing_ends_as_the_list_opens_in_each_style() {
    for style in ["FluentWinUI3", "Material", "Fusion"] {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
        let p = dir.path();
        std::fs::write(p.join("project.toml"), "format = \"veredas-project\"\nversion = 1\nname = \"p\"\n").expect("a project");
        let kept = reference();
        for folder in ["runs/b/0001", "runs/c/0001", "runs/d/0001"] {
            std::fs::create_dir_all(p.join(folder)).expect("a run's folder");
            std::fs::write(p.join(folder).join("report.toml"), &kept).expect("a report");
        }
        let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
        let home_s = home.path().display().to_string();
        let shell = Shell::start(&[p.to_str().expect("a UTF-8 path")], &[("HOME", &home_s), ("QT_QUICK_CONTROLS_STYLE", style)]);
        shell.invoke("oficina/area", "showRuns", &[]);
        let first = listed(&shell, "[]");
        let at = first.iter().position(|r| r.0 == "runs/c/0001").expect("runs/c/0001");
        shell.invoke(PANE, "pick", &[X::Int(at as i64)]);
        shell.wait_for(PANE, "pickedFolder", "runs/c/0001");
        // Each time a record kept since, sorting before C (`a`, then `aa`): the quick listing the
        // next opening starts moves C by one.
        for (k, (first_sorting, settle)) in [("runs/a/0001", false), ("runs/aa/0001", true)].into_iter().enumerate() {
            std::fs::create_dir_all(p.join(first_sorting)).expect("a run's folder");
            std::fs::write(p.join(first_sorting).join("report.toml"), &kept).expect("a report");
            let before = shell.property(PANE, "recordsJson");
            reveal(&shell, "recordPick");
            shell.click(&item("recordPick"));
            shell.wait_until(PANE, "recordsJson", Duration::from_secs(20), |j| j != before, "the quick listing's end");
            let now = at + 1 + k;
            if settle {
                // Fully open: the highlight at the pick's new place.
                shell.wait_for(&item("recordPick"), "highlighted", &now.to_string());
                shell.wait_for(PANE, "recordsOpen", "true");
            }
            // Return as soon as the listing ends (the list may still be opening), or once settled.
            shell.key(&item("recordPick"), KEY_RETURN, 0);
            shell.wait_for(PANE, "recordsOpen", "false");
            shell.expect(PANE, "pickedFolder", &"runs/c/0001", &format!("{style}, {}", if settle { "settled" } else { "at once" }));
            shell.wait_for(&item("recordPick"), "currentIndex", &now.to_string());
        }
        reveal(&shell, "openRecord");
        shell.click(&item("openRecord"));
        shell.wait_for(&item("runKept"), "text", "kept in runs/c/0001");
        assert!(shell.errors().is_empty(), "{style}: {:?}", shell.errors());
    }
}

#[cfg(target_os = "linux")]
fn pdftotext(pdf: &Path) -> String {
    let out = std::process::Command::new("pdftotext").args(["-raw"]).arg(pdf).arg("-").output().expect("pdftotext (poppler-utils)");
    assert!(out.status.success());
    String::from_utf8(out.stdout).expect("UTF-8")
}

#[cfg(target_os = "linux")]
fn flat(text: &str) -> String {
    text.split_whitespace().collect()
}

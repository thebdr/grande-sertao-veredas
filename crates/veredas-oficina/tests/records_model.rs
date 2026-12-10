//! An earlier run's record opened (C-260), the model: the records the project keeps, found under its
//! `runs` folders as comissionador keeps them, each read by C-259's reader or said with why not.

use std::path::Path;

use veredas_oficina::record::{Kept, is_run_folder, kept_runs};

/// The reference's worked example, as `docs/report-schema.md` writes it.
fn reference() -> String {
    let doc = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/report-schema.md")).expect("the reference");
    let section = doc.split("## The worked example").nth(1).expect("its section");
    section.split("```toml\n").nth(1).and_then(|b| b.split("\n```").next()).expect("its TOML block").to_string() + "\n"
}

fn scratch() -> tempfile::TempDir {
    tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder")
}

#[test]
fn the_project_s_kept_records_are_listed_by_test_newest_first_and_an_unreadable_one_with_why() {
    let dir = scratch();
    let p = dir.path();
    let report = |folder: &str, id: &str, number: u32| {
        let run = p.join(folder);
        std::fs::create_dir_all(&run).expect("a run's folder");
        let text = reference().replacen("id = \"CHK-012\"", &format!("id = \"{id}\""), 1).replacen("number = 1", &format!("number = {number}"), 1);
        std::fs::write(run.join("report.toml"), text).expect("a report");
    };
    report("runs/n/0001", "N", 1);
    report("runs/n/0002", "N", 2);
    report("sub/runs/d/0001", "D", 1);
    // Past 9999 a run's folder has five digits: newest first all the same.
    report("runs/m/9999", "M", 9999);
    report("runs/m/10000", "M", 10000);
    // A run being kept, or cut short: no report, passed over.
    std::fs::create_dir_all(p.join("runs/n/0003")).expect("a run's folder");
    // Folders comissionador names no run so, hidden folders, a `runs` inside a test's folder: not read.
    for folder in ["runs/n/01", "runs/n/0000", "runs/n/00004", "runs/n/abc", ".hidden/runs/h/0001", "runs/q/runs/z/0001"] {
        report(folder, "Z", 1);
    }
    // A report of another version: listed, with why.
    std::fs::create_dir_all(p.join("runs/x/0001")).expect("a run's folder");
    std::fs::write(p.join("runs/x/0001/report.toml"), "format = \"veredas-report\"\nversion = 2\n").expect("a report");
    // Links not followed: a test's folder, a run's folder and a `runs` folder that are links.
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(p.join("runs/n"), p.join("runs/link")).expect("a link");
        std::os::unix::fs::symlink(p.join("runs/n/0001"), p.join("runs/n/0005")).expect("a link");
        std::fs::create_dir_all(p.join("elsewhere")).expect("a folder");
        std::os::unix::fs::symlink(p.join("runs"), p.join("elsewhere/runs")).expect("a link");
    }
    let listed = kept_runs(p);
    let said: Vec<String> = listed.iter().map(Kept::said).collect();
    assert_eq!(
        said,
        [
            "M run 10000: passed, signed",
            "M run 9999: passed, signed",
            "N run 2: passed, signed",
            "N run 1: passed, signed",
            "runs/x/0001: report.toml: `veredas-report` version 2 is not `veredas-report` version 1: this Oficina reads that one alone",
            "D run 1: passed, signed",
        ]
    );
    assert_eq!(listed.iter().map(|k| k.folder.as_str()).collect::<Vec<_>>(), ["runs/m/10000", "runs/m/9999", "runs/n/0002", "runs/n/0001", "runs/x/0001", "sub/runs/d/0001"]);
    // A run's folder as comissionador names one.
    for (name, is) in [("0001", true), ("9999", true), ("10000", true), ("0000", false), ("01", false), ("00001", false), ("010000", false), ("abc", false), ("", false), ("+001", false)] {
        assert_eq!(is_run_folder(name), is, "{name}");
    }
    // Nothing kept: an empty list.
    assert!(kept_runs(&p.join("sub/runs/d/0001")).is_empty());
}

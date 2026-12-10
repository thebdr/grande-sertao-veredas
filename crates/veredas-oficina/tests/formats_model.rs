//! The tree's table of formats against the suite's TOML texts (C-251): every format a stamped text
//! of the suite states has its row, so no file is shown without its component; a row whose format
//! no text states stands only while marked awaited (`formats::AWAITED`), before its first text or
//! after its last is removed, so that neither order of two pushes turns `main` red; a mark names a
//! row.

use std::path::Path;

use veredas_oficina::document::Document;
use veredas_oficina::formats::{AWAITED, FORMATS, unmatched};

/// The formats every stamped TOML text of the suite states, as the laws read the texts (L7: every
/// TOML file that is not a cargo manifest, and every TOML block of a reference under `docs/`) and
/// as the tree reads a stamp.
fn stated() -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out: Vec<String> = leis::Suite::read(&root)
        .expect("the repository reads")
        .stamped
        .iter()
        .filter_map(|(place, text)| Document::from_bytes(text.as_bytes()).unwrap_or_else(|e| panic!("{place}: {e}")).stamp().ok().map(|s| s.format))
        .collect();
    out.sort();
    out.dedup();
    out
}

#[test]
fn the_table_of_formats_owes_the_suite_s_texts_a_row_each_and_no_row_without_a_text_or_a_mark() {
    let stated = stated();
    let stated: Vec<&str> = stated.iter().map(String::as_str).collect();
    let table: Vec<&str> = FORMATS.iter().map(|(f, _)| *f).collect();
    assert_eq!(unmatched(&stated, &table, AWAITED), Vec::<String>::new());
    // The suite states some formats, and the table names each once.
    assert!(stated.len() > 10, "{stated:?}");
    let mut once = table.clone();
    once.sort();
    once.dedup();
    assert_eq!(once.len(), table.len(), "a format named twice in the table");
}

#[test]
fn a_mark_lets_a_row_stand_before_its_first_text_and_after_its_last_and_nothing_else() {
    let text = |stated: &[&str], table: &[&str], awaited: &[&str]| unmatched(stated, table, awaited);
    // As owed: each stated format with its row, no mark.
    assert!(text(&["veredas-a", "veredas-b"], &["veredas-a", "veredas-b"], &[]).is_empty());
    // A format announced: its row first, marked; then its text; the mark left on until taken off.
    assert!(text(&["veredas-a"], &["veredas-a", "veredas-new"], &["veredas-new"]).is_empty());
    assert!(text(&["veredas-a", "veredas-new"], &["veredas-a", "veredas-new"], &["veredas-new"]).is_empty());
    // A format going: marked, then its last text removed, then its row and the mark.
    assert!(text(&["veredas-a", "veredas-old"], &["veredas-a", "veredas-old"], &["veredas-old"]).is_empty());
    assert!(text(&["veredas-a"], &["veredas-a", "veredas-old"], &["veredas-old"]).is_empty());
    // What still fails, each by name: a text with no row (marked or not), a row with no text and
    // no mark, a mark with no row.
    assert_eq!(text(&["veredas-a", "veredas-new"], &["veredas-a"], &[]), ["`veredas-new` is stated by a text of the suite and has no row"]);
    assert_eq!(
        text(&["veredas-a", "veredas-new"], &["veredas-a"], &["veredas-new"]),
        ["`veredas-new` is stated by a text of the suite and has no row", "`veredas-new` is marked awaited and has no row"]
    );
    assert_eq!(text(&["veredas-a"], &["veredas-a", "veredas-old"], &[]), ["`veredas-old` has a row, no text of the suite states it, and it is not marked awaited"]);
    assert_eq!(text(&["veredas-a"], &["veredas-a"], &["veredas-gone"]), ["`veredas-gone` is marked awaited and has no row"]);
    // By kind (a text with no row, a row with no text and no mark, a mark with no row), each kind in
    // name order: a later name of an earlier kind before an earlier name of a later kind.
    assert_eq!(
        text(&["veredas-z"], &["veredas-a"], &["veredas-m"]),
        [
            "`veredas-z` is stated by a text of the suite and has no row",
            "`veredas-a` has a row, no text of the suite states it, and it is not marked awaited",
            "`veredas-m` is marked awaited and has no row",
        ]
    );
    // Each said once, in name order, whatever the lists' order and repeats.
    assert_eq!(
        text(&["veredas-z", "veredas-y", "veredas-z"], &[], &[]),
        ["`veredas-y` is stated by a text of the suite and has no row", "`veredas-z` is stated by a text of the suite and has no row"]
    );
}

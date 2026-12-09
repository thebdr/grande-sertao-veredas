//! C-055: the binding file's and the supervisão file's descriptions, generated from their readers'
//! own types by core's mechanism (C-075) and kept as `schemas/<format>.v<n>.json` at the
//! repository's root, the files a form (Oficina's) is built from: each regenerated and compared
//! byte for byte, read back whole; the panels' kinds, stated for the form beside the reader that
//! takes a panel by hand on its `kind`, held equal to the reader's both ways; the stated defaults
//! held to the readers' own constants.
//!
//! `VEREDAS_FORMS_WRITE=1` writes the files again from the types; without it they must already
//! hold what the types give.

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use common::{Example, example, write_example};
use veredas_core::describe;
use veredas_core::form::{Description, Kind};
use veredas_supervisao::config::{self, ConfigError};

fn kept(d: &Description) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas").join(format!("{}.v{}.json", d.format, d.version));
    if std::env::var("VEREDAS_FORMS_WRITE").as_deref() == Ok("1") {
        describe::write_file(&path, d).unwrap();
    }
    describe::check_file(&path, d).unwrap();
    let read: Description = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(&read, d, "{} reads back as the description it holds", path.display());
}

#[test]
fn the_binding_description_is_kept_as_its_reader_gives_it() {
    let d = veredas_supervisao::binding::describe().unwrap();
    assert_eq!((d.format.as_str(), d.version), (veredas_supervisao::binding::FORMAT, veredas_supervisao::binding::VERSION));
    kept(&d);
}

#[test]
fn the_supervisao_description_is_kept_as_its_reader_gives_it() {
    let d = config::describe().unwrap();
    assert_eq!((d.format.as_str(), d.version), (config::FORMAT, config::VERSION));
    kept(&d);
    // The address's default is the reader's own; the sessions are required, at least one.
    assert_eq!(d.field(&["bind"]).unwrap().default, Some(toml::Value::String(config::DEFAULT_BIND.into())));
    let s = d.field(&["session"]).unwrap();
    assert!(s.required && s.default.is_none() && matches!(&s.kind, Kind::List { min_items: Some(1), .. }), "the sessions required, at least one: {s:?}");
}

/// The words of the kinds the description gives a panel: each option of `dashboard.panel` a table
/// whose `kind` is one word.
fn described_kinds() -> BTreeSet<String> {
    let d = veredas_supervisao::binding::describe().unwrap();
    let panel = d.field(&["dashboard", "panel"]).unwrap();
    let Kind::List { item, .. } = &panel.kind else { panic!("the panels are a list: {panel:?}") };
    let Kind::OneOf { options } = item.as_ref() else { panic!("a panel is one of several tables: {item:?}") };
    options
        .iter()
        .map(|o| {
            let Kind::Table(t) = o else { panic!("a panel is a table: {o:?}") };
            assert!(t.closed, "a panel's table is closed: {t:?}");
            let kind = t.fields.iter().find(|f| f.key == "kind").unwrap_or_else(|| panic!("a panel states its kind: {t:?}"));
            assert!(kind.required, "a panel's kind is required");
            let Kind::Text { choices, .. } = &kind.kind else { panic!("a kind is a word: {kind:?}") };
            assert_eq!(choices.len(), 1, "a panel's table holds one kind: {choices:?}");
            choices[0].clone()
        })
        .collect()
}

/// The reason the example's binding is refused for with its first panel's kind written `kind`, or
/// none.
fn with_first_panel_of(kind: &str) -> Option<String> {
    let mut ex: Example = example();
    assert!(ex.binding.contains("kind = \"value\""), "the example's first panel is a value tile");
    ex.binding = ex.binding.replacen("kind = \"value\"", &format!("kind = \"{kind}\""), 1);
    let dir = tempfile::tempdir().unwrap();
    match config::load_file(&write_example(dir.path(), &ex)) {
        Err(ConfigError::Binding { reason, .. }) => Some(reason),
        Err(other) => panic!("not a binding refusal: {other}"),
        Ok(_) => None,
    }
}

#[test]
fn the_panels_kinds_the_form_states_are_the_readers() {
    let described = described_kinds();
    // The reader's kinds, as its own refusal of an unknown kind lists them.
    let refusal = with_first_panel_of("gauge").expect("an unknown kind refused");
    let listed = refusal.split("is none of ").nth(1).unwrap_or_else(|| panic!("the refusal lists the kinds: {refusal}"));
    let read: BTreeSet<String> = listed.split(", ").map(|w| w.trim_matches('`').to_string()).collect();
    assert_eq!(described, read, "the kinds the description states and the reader's");
    assert_eq!(described.len(), 8);
    // And each word the description states is read as a kind of its own (refused, if at all, for
    // the panel's other keys, never as an unknown kind).
    for kind in &described {
        if let Some(reason) = with_first_panel_of(kind) {
            assert!(!reason.contains("is none of"), "`{kind}` read as no kind: {reason}");
        }
    }
}

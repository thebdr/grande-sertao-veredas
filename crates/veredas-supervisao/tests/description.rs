//! C-055: the binding file's and the supervisão file's descriptions, generated from their readers'
//! own types by core's mechanism (C-075) and kept as `schemas/<format>.v<n>.json` at the
//! repository's root, the files a form (Oficina's) is built from: each regenerated and compared
//! byte for byte, read back whole; the panels' kinds, stated for the form beside the reader that
//! takes a panel by hand on its `kind`, held equal to the reader's both ways; the stated defaults
//! held to the readers' own constants.
//!
//! `VEREDAS_FORMS_WRITE=1` writes the files again from the types; without it they must already
//! hold what the types give.

use crate::common;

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
    // the panel's other keys, never for its kind), the reader's own list the same.
    for kind in &described {
        if let Some(reason) = with_first_panel_of(kind) {
            assert!(!reason.contains(&format!("the kind `{kind}`")), "`{kind}` refused as a kind: {reason}");
        }
    }
    assert_eq!(described, veredas_supervisao::binding::PANEL_KINDS.iter().map(|k| k.to_string()).collect::<BTreeSet<_>>(), "the reader's one list of kinds");
}

/// A step of a path into a file: a key, any item of a list, or a panel of one kind.
#[derive(Clone, Debug)]
enum Step {
    Key(String),
    Item,
    Kind(String),
}

/// Every field the description holds below the stamp, with its path: through tables, a list's
/// items, and each kind of panel.
fn fields_of(table: &veredas_core::form::Table, path: &mut Vec<Step>, out: &mut Vec<(Vec<Step>, veredas_core::form::Field)>) {
    for f in &table.fields {
        if path.is_empty() && (f.key == "format" || f.key == "version") {
            continue;
        }
        path.push(Step::Key(f.key.clone()));
        out.push((path.clone(), f.clone()));
        inner(&f.kind, path, out);
        path.pop();
    }
}

fn inner(kind: &Kind, path: &mut Vec<Step>, out: &mut Vec<(Vec<Step>, veredas_core::form::Field)>) {
    match kind {
        Kind::Table(t) => fields_of(t, path, out),
        Kind::List { item, .. } => {
            path.push(Step::Item);
            inner(item, path, out);
            path.pop();
        }
        Kind::OneOf { options } => {
            for o in options {
                if let Kind::Table(t) = o
                    && let Some(Kind::Text { choices, .. }) = t.fields.iter().find(|f| f.key == "kind").map(|f| &f.kind)
                    && choices.len() == 1
                {
                    path.push(Step::Kind(choices[0].clone()));
                    fields_of(t, path, out);
                    path.pop();
                }
            }
        }
        _ => {}
    }
}

/// Applies `act` to the table holding the path's last key, at the first place of the file the path
/// reaches (a list's first item that leads on, a panel of the kind named).
fn edit(v: &mut toml::Value, path: &[Step], act: &mut dyn FnMut(&mut toml::value::Table, &str)) -> bool {
    match path {
        [Step::Key(k)] => match v.as_table_mut() {
            Some(t) => {
                act(t, k);
                true
            }
            None => false,
        },
        [Step::Key(k), Step::Item, rest @ ..] => match v.get_mut(k.as_str()).and_then(toml::Value::as_array_mut) {
            Some(items) => items.iter_mut().any(|e| edit(e, rest, &mut *act)),
            None => false,
        },
        [Step::Key(k), rest @ ..] => v.get_mut(k.as_str()).is_some_and(|inner| edit(inner, rest, act)),
        [Step::Kind(w), rest @ ..] => v.get("kind").and_then(toml::Value::as_str) == Some(w.as_str()) && edit(v, rest, act),
        _ => false,
    }
}

/// The example read with its binding or its supervisão file changed: what was read (the binding's
/// objects and dashboards, or the host's address and sessions, as their `Debug` writes them), or the
/// reader's refusal.
fn read_with(host: bool, doc: &toml::Value) -> Result<String, String> {
    let mut ex = example();
    let text = toml::to_string(doc).unwrap();
    if host {
        ex.host = text;
    } else {
        ex.binding = text;
    }
    let dir = tempfile::tempdir().unwrap();
    let aside = |s: String| s.replace(&dir.path().display().to_string(), "<dir>");
    match config::load_file(&write_example(dir.path(), &ex)) {
        Ok(cfg) => Ok(aside(if host {
            format!("{:?} {:?}", cfg.bind, cfg.sessions.iter().map(|s| (&s.name, &s.project_path, &s.binding_path)).collect::<Vec<_>>())
        } else {
            let b = &cfg.sessions[0].binding;
            format!("{:?} {:?} {:?} {:?}", b.title, b.headline, b.objects, b.dashboards)
        })),
        // The folder, a new one each read, aside.
        Err(e) => Err(aside(e.to_string())),
    }
}

fn changed(host: bool, base: &toml::Value, path: &[Step], value: Option<toml::Value>) -> Result<String, String> {
    let mut doc = base.clone();
    let found = edit(&mut doc, path, &mut |t, k| match &value {
        Some(v) => {
            t.insert(k.to_string(), v.clone());
        }
        None => {
            t.remove(k);
        }
    });
    assert!(found, "the example holds no place for {path:?}");
    read_with(host, &doc)
}

/// The values written set aside in a text (the longest first, so none is set aside inside another).
fn aside(text: &str, values: &[String]) -> String {
    let mut values: Vec<&String> = values.iter().filter(|v| !v.is_empty()).collect();
    values.sort_by_key(|v| std::cmp::Reverse(v.len()));
    values.iter().fold(text.to_string(), |e, v| e.replace(v.as_str(), "∗"))
}

/// What a refusal says, the values written aside.
fn said(r: &Result<String, String>, values: &[String]) -> Option<String> {
    r.as_ref().err().map(|e| aside(e, values))
}

/// What a read gave, read or refused, the values written aside.
fn answer(r: &Result<String, String>, values: &[String]) -> Result<String, String> {
    match r {
        Ok(v) => Ok(aside(v, values)),
        Err(e) => Err(aside(e, values)),
    }
}

/// Every default, bound, length, count and word the description states, held to what the reader
/// does: a field left out read as its stated default written out; each stated word taken as one
/// (refused, if at all, otherwise than a word unknown), a foreign word refused; one past each stated
/// bound refused, and the bound itself not refused for the same reason (its refusal, the values
/// aside, another than the one past it).
fn hold_to_reader(host: bool, d: &Description, base: &toml::Value) -> (usize, Vec<String>) {
    let mut all = Vec::new();
    fields_of(&d.body, &mut Vec::new(), &mut all);
    let mut held = 0;
    let mut nowhere = Vec::new();
    for (path, f) in &all {
        if !edit(&mut base.clone(), path, &mut |_, _| {}) {
            nowhere.push(path.iter().map(|s| match s { Step::Key(k) => k.clone(), Step::Item => "[]".into(), Step::Kind(w) => format!("({w})") }).collect::<Vec<_>>().join("."));
            continue;
        }
        if let Some(default) = &f.default {
            let absent = changed(host, base, path, None);
            let written = changed(host, base, path, Some(default.clone()));
            assert_eq!(absent, written, "{path:?}: left out, read as its stated default {default} written out");
            held += 1;
        }
        // A table column's rule names no `source`, `series` or `key`, whatever their value (the plan's
        // list): their stated text holds of an object's rule alone.
        let column_rule = |p: &[Step]| matches!(p.last(), Some(Step::Key(k)) if ["source", "series", "key"].contains(&k.as_str())) && p.iter().any(|s| matches!(s, Step::Kind(w) if w == "table"));
        if column_rule(path) {
            continue;
        }
        // A stated bound held three ways: one past it refused; the bound itself not refused as the one
        // past it is; and the bound answered as the next value inside it is (read alike, or refused
        // alike), the values set aside. Where the place's own rule after reading tells the bound from
        // its neighbour (the plan's list), the last is set aside by name.
        // Two such: a dashboard's columns at 1, the example holding a span of 2; and a span at the
        // type's far bound, past every dashboard's columns (a span within the columns).
        let last_is = |key: &str| matches!(path.last(), Some(Step::Key(k)) if k == key);
        let at_rule = |at: &toml::Value| (last_is("columns") && path.len() == 3 && at == &toml::Value::Integer(1)) || (last_is("span") && at.as_integer().is_some_and(|v| v > 1_000_000_000));
        let bound_pair = |at: toml::Value, past: Option<toml::Value>, inside: toml::Value, repr: Vec<String>| {
            let r_at = changed(host, base, path, Some(at.clone()));
            if let Some(past) = past {
                let r_past = changed(host, base, path, Some(past.clone()));
                assert!(r_past.is_err(), "{path:?}: {past} past its stated bound read: {r_past:?}");
                assert_ne!(said(&r_at, &repr), said(&r_past, &repr), "{path:?}: {at}, its stated bound, refused as {past} past it is: {r_at:?}");
            }
            if !at_rule(&at) {
                let r_inside = changed(host, base, path, Some(inside.clone()));
                assert_eq!(answer(&r_at, &repr), answer(&r_inside, &repr), "{path:?}: {at}, its stated bound, answered otherwise than {inside} inside it");
            }
        };
        // The place's own value, or the stated default: a bound far out is answered as it.
        let mut own: Option<toml::Value> = None;
        edit(&mut base.clone(), path, &mut |t, k| own = t.get(k).cloned());
        let own = own.or_else(|| f.default.clone());
        match &f.kind {
            Kind::Text { choices, min_length, max_length, .. } => {
                if choices.len() > 1 {
                    let foreign = "zz-no-such-word";
                    let r_foreign = changed(host, base, path, Some(toml::Value::String(foreign.into())));
                    assert!(r_foreign.is_err(), "{path:?}: a word none of {choices:?} read");
                    for w in choices {
                        let r = changed(host, base, path, Some(toml::Value::String(w.clone())));
                        // Every stated word read at the place, but `move`, which wants a `path` the
                        // first object has none of (the plan's list: `move` needs a `path` and a
                        // layout), refused then for that and never as a word unknown.
                        if matches!(path.last(), Some(Step::Key(k)) if k == "show") && w == "move" {
                            assert_ne!(said(&r, std::slice::from_ref(w)), said(&r_foreign, &[foreign.to_string()]), "{path:?}: `{w}` refused as a word unknown");
                        } else {
                            assert!(r.is_ok(), "{path:?}: `{w}`, a stated word, refused: {r:?}");
                        }
                    }
                    held += 1;
                }
                let s = |n: u64| "z".repeat(n as usize);
                if let Some(min) = min_length
                    && *min > 0
                {
                    let inside = min + 1;
                    bound_pair(toml::Value::String(s(*min)), Some(toml::Value::String(s(min - 1))), toml::Value::String(s(inside)), vec![s(*min), s(min - 1), s(inside)]);
                    held += 1;
                }
                if let Some(max) = max_length {
                    let inside = max - 1;
                    bound_pair(toml::Value::String(s(*max)), Some(toml::Value::String(s(max + 1))), toml::Value::String(s(inside)), vec![s(*max), s(max + 1), s(inside)]);
                    held += 1;
                }
            }
            Kind::Integer { min, max } => {
                for (at, step) in [(min.map(|m| (m, 1))), (max.map(|m| (m, -1)))].into_iter().flatten() {
                    // A bound of the type's own far out (a `u32`'s; a `u64`'s past what TOML writes),
                    // answered as the place's own value is, none past it written.
                    if at.abs() > 1_000_000_000 {
                        if at.abs() <= i64::MAX / 2
                            && let Some(own) = &own
                        {
                            let mine = own.to_string();
                            bound_pair(toml::Value::Integer(at), None, own.clone(), vec![at.to_string(), mine]);
                            held += 1;
                        }
                        continue;
                    }
                    bound_pair(toml::Value::Integer(at), Some(toml::Value::Integer(at - step)), toml::Value::Integer(at + step), vec![at.to_string(), (at - step).to_string(), (at + step).to_string()]);
                    held += 1;
                }
            }
            Kind::Float { min, max } => {
                for (at, step) in [(min.map(|m| (m, 1.0))), (max.map(|m| (m, -1.0)))].into_iter().flatten() {
                    let v = |x: f64| toml::Value::Float(x);
                    bound_pair(v(at), Some(v(at - step)), v(at + step), vec![format!("{at:?}"), format!("{:?}", at - step), format!("{:?}", at + step)]);
                    held += 1;
                }
            }
            Kind::OneOf { options } if options.iter().all(|o| !matches!(o, Kind::Table(_))) => {
                // A value of several kinds (a rule's `equals`): each kind stated taken (refused, if at
                // all, otherwise than for its kind), each kind not stated refused (an integer taken
                // where a float is, as serde reads one).
                let sample = |k: &str| match k {
                    "bool" => toml::Value::Boolean(true),
                    "integer" => toml::Value::Integer(1),
                    "float" => toml::Value::Float(0.25),
                    _ => toml::Value::String("x".into()),
                };
                let name = |o: &Kind| match o {
                    Kind::Bool => "bool",
                    Kind::Integer { .. } => "integer",
                    Kind::Float { .. } => "float",
                    Kind::Text { .. } => "text",
                    other => panic!("{path:?}: an option of a kind this test does not try: {other:?}"),
                };
                let stated: Vec<&str> = options.iter().map(name).collect();
                let kind_words = |r: &Result<String, String>| r.as_ref().err().map(|e| ["boolean", "string", "integer", "float", "table", "array"].iter().fold(e.clone(), |e, w| e.replace(w, "∗")));
                let foreign: Vec<&str> = ["bool", "integer", "float", "text"].into_iter().filter(|k| !stated.contains(k) && !(*k == "integer" && stated.contains(&"float"))).collect();
                assert!(!foreign.is_empty(), "{path:?}: a kind not stated to try");
                let refused: Vec<Result<String, String>> = foreign.iter().map(|k| changed(host, base, path, Some(sample(k)))).collect();
                for (k, r) in foreign.iter().zip(&refused) {
                    assert!(r.is_err(), "{path:?}: a {k}, which the description does not state, read: {r:?}");
                }
                for k in &stated {
                    let r = changed(host, base, path, Some(sample(k)));
                    assert!(refused.iter().all(|f| kind_words(&r) != kind_words(f)), "{path:?}: a {k}, which the description states, refused for its kind: {r:?}");
                }
                held += 1;
            }
            Kind::List { min_items, max_items, .. } => {
                let mut doc = base.clone();
                let mut now: Option<toml::Value> = None;
                edit(&mut doc, path, &mut |t, k| now = t.get(k).cloned());
                let items: Vec<toml::Value> = now.or_else(|| f.default.clone()).and_then(|v| v.as_array().cloned()).unwrap_or_default();
                let list = |n: u64| toml::Value::Array((0..n as usize).map(|i| items[i % items.len().max(1)].clone()).collect());
                // A list's count keeps the first two checks alone: two items alike may be refused
                // for being alike (two sessions of one name), which its neighbour count is not.
                let counted = |at: toml::Value, past: toml::Value| {
                    let r_at = changed(host, base, path, Some(at.clone()));
                    let r_past = changed(host, base, path, Some(past.clone()));
                    assert!(r_past.is_err(), "{path:?}: {past} past its stated count read: {r_past:?}");
                    assert_ne!(said(&r_at, &[]), said(&r_past, &[]), "{path:?}: {at}, its stated count, refused as {past} past it is: {r_at:?}");
                };
                if let Some(min) = min_items
                    && *min > 0
                    && !items.is_empty()
                {
                    counted(list(*min), list(min - 1));
                    held += 1;
                }
                if let Some(max) = max_items
                    && !items.is_empty()
                {
                    counted(list(*max), list(max + 1));
                    held += 1;
                }
            }
            // Every other kind core's model has, named, so a new one is met here first: a yes or no,
            // a table and a map hold nothing stated beside them; a panel's choice is walked through
            // its tables; any is unstated.
            Kind::Bool | Kind::Table(_) | Kind::Map { .. } | Kind::OneOf { .. } | Kind::Any => {}
        }
    }
    (held, nowhere)
}

#[test]
fn every_default_bound_and_word_the_descriptions_state_is_the_readers() {
    let ex = example();
    let mut binding: toml::Value = toml::from_str(&ex.binding).unwrap();
    // A rule on the table panel's first column, so a column's rules are walked at a place of their
    // own (the reader reads them through a branch of its own).
    let added = edit(&mut binding, &[Step::Key("dashboard".into()), Step::Item, Step::Key("panel".into()), Step::Item, Step::Kind("table".into()), Step::Key("columns".into()), Step::Item, Step::Key("states".into())], &mut |t, k| {
        let mut rule = toml::value::Table::new();
        rule.insert("equals".into(), toml::Value::Integer(0));
        rule.insert("state".into(), toml::Value::String("warn".into()));
        t.insert(k.to_string(), toml::Value::Array(vec![toml::Value::Table(rule)]));
    });
    assert!(added, "the example's table panel has a column");
    let host: toml::Value = toml::from_str(&ex.host).unwrap();
    assert!(read_with(false, &binding).is_ok() && read_with(true, &host).is_ok(), "the example, written again, reads");
    let (b, b_nowhere) = hold_to_reader(false, &veredas_supervisao::binding::describe().unwrap(), &binding);
    let (h, h_nowhere) = hold_to_reader(true, &config::describe().unwrap(), &host);
    assert!(b >= 40 && h >= 3, "the statements held: {b} of the binding's, {h} of the supervisão file's");
    // The example, with its column rule, holds a place for every field.
    assert!(h_nowhere.is_empty() && b_nowhere.is_empty(), "fields the example holds no place for: {h_nowhere:?} {b_nowhere:?}");
}

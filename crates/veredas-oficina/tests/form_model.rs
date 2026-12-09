//! The form shaped by a format's description (C-258), the model alone, with no Qt: the
//! descriptions the build embedded from `schemas/`, which one a file's stamp names, the rows (the
//! file's values with what the description says of them, the keys a table lacks after its rows,
//! the marks), and a missing key added at its table's end. The tests name what they need of a
//! description (a field, its kind, a default), never a whole file's bytes: owners change theirs.

use veredas_oficina::document::{Document, EditError, Kind, KeyPath, Scalar, Segment, Written};
use veredas_oficina::form::{self, Row, Which, descriptions, embedded_files};

fn doc(text: &str) -> Document {
    Document::toml_from_bytes(text.as_bytes()).expect("opens")
}

fn path(text: &str) -> KeyPath {
    let mut out = Vec::new();
    for part in text.split('.') {
        match part.split_once('[') {
            Some((key, index)) => {
                out.push(Segment::Key(key.to_string()));
                out.push(Segment::Index(index.trim_end_matches(']').parse().expect("an index")));
            }
            None => out.push(Segment::Key(part.to_string())),
        }
    }
    KeyPath(out)
}

fn row<'a>(rows: &'a [Row], at: &str) -> &'a Row {
    let p = path(at);
    rows.iter().find(|r| r.path == p).unwrap_or_else(|| panic!("no row {at}: {:#?}", rows.iter().map(|r| r.path.to_string()).collect::<Vec<_>>()))
}

fn index(rows: &[Row], at: &str) -> usize {
    let p = path(at);
    rows.iter().position(|r| r.path == p).unwrap_or_else(|| panic!("no row {at}"))
}

#[test]
fn every_file_of_schemas_is_embedded_read_and_named_for_what_it_states() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas");
    let mut on_disk: Vec<String> = std::fs::read_dir(&folder)
        .expect("schemas/")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".json"))
        .collect();
    on_disk.sort();
    let embedded: Vec<String> = embedded_files().iter().map(|(n, _)| n.to_string()).collect();
    assert_eq!(embedded, on_disk, "every description of the repository, embedded");
    for (name, text) in embedded_files() {
        assert_eq!(&std::fs::read_to_string(folder.join(name)).expect("the file"), text, "{name} embedded as it is");
    }
    assert_eq!(descriptions().len(), embedded_files().len(), "each one read as core's model");
    for d in descriptions() {
        assert!(embedded_files().iter().any(|(n, _)| *n == format!("{}.v{}.json", d.format, d.version)), "{} {}", d.format, d.version);
    }
    // The first owners' descriptions, by their formats.
    for format in ["veredas-bench", "veredas-channel", "veredas-catalog", "veredas-binding", "veredas-supervisao"] {
        assert!(descriptions().iter().any(|d| d.format == format && d.version == 1), "{format} 1 embedded");
    }
}

#[test]
fn a_file_s_stamp_names_its_description_or_says_which_it_lacks() {
    let channel = doc("format = \"veredas-channel\"\nversion = 1\n");
    match Which::of(&channel) {
        Which::Described(d) => assert_eq!((d.format.as_str(), d.version), ("veredas-channel", 1)),
        other => panic!("{other:?}"),
    }
    assert_eq!(Which::of(&channel).line(), "veredas-channel 1, as its reader describes it");
    // Another version of a described format: never the nearby one.
    let later = doc("format = \"veredas-binding\"\nversion = 2\n");
    assert_eq!(Which::of(&later).line(), "veredas-binding 2: this Oficina knows version 1; the form of the file's values");
    assert!(form::rows(&later).iter().all(|r| r.text.is_empty() && r.marks.is_empty() && r.field.is_some()), "the values alone");
    // A format with no description.
    let test = doc("format = \"veredas-test\"\nversion = 1\nname = \"x\"\n");
    assert_eq!(Which::of(&test).line(), "no description of veredas-test 1: the form of the file's values");
    assert_eq!(form::rows(&test).len(), 3);
    // No stamp, or no TOML: nothing said.
    assert_eq!(Which::of(&doc("a = 1\n")), Which::Unstamped);
    assert_eq!(Which::of(&Document::plain_from_bytes(b"text").expect("opens")), Which::Unstamped);
    assert_eq!(Which::of(&doc("a = 1\n")).line(), "");
}

const CHANNEL: &str = "\
format = \"veredas-channel\"
version = 1

[framing]
byte_order = \"middle\"
max_frame = 0 # too small
colour = \"red\"

[[framing.envelope]]
name = \"stx\"
size = 1

[link]
max_peers = 4
";

#[test]
fn a_described_file_s_values_carry_what_the_description_says_and_its_reader_s_marks() {
    let d = doc(CHANNEL);
    let rows = form::rows(&d);
    // The stamp, described.
    let format = row(&rows, "format");
    assert!(format.required && format.choices == ["veredas-channel"] && format.marks.is_empty(), "{format:?}");
    // Words as a choice, a default, and a value not among the words marked.
    let order = row(&rows, "framing.byte_order");
    assert_eq!(order.choices, ["little", "big"]);
    assert_eq!(order.default.as_deref(), Some("\"little\""));
    assert_eq!(order.takes, "one of little, big");
    assert_eq!(order.marks, ["its reader takes one of little, big here"]);
    assert!(!order.text.is_empty() && !order.required);
    // A bound broken; the comment kept as C-253's form keeps it.
    let max = row(&rows, "framing.max_frame");
    assert_eq!(max.takes, "an integer from 1 to 16777216");
    assert_eq!(max.default.as_deref(), Some("65536"));
    assert_eq!(max.marks, ["its reader takes an integer from 1 to 16777216 here"]);
    assert_eq!(max.field.as_ref().and_then(|f| f.comment.as_deref()), Some("too small"));
    // A key a closed table does not name.
    assert_eq!(row(&rows, "framing.colour").marks, ["veredas-channel 1 does not name this key: its reader refuses it"]);
    // An array of tables' entry, read through the list's item.
    let size = row(&rows, "framing.envelope[0].size");
    assert!(size.required && size.marks.is_empty() && size.takes == "an integer from 1 to 8", "{size:?}");
    // Values within their bounds, unmarked.
    assert!(row(&rows, "link.max_peers").marks.is_empty());
}

#[test]
fn the_keys_a_table_lacks_follow_its_rows_with_their_defaults_and_whether_the_form_adds_them() {
    let d = doc(CHANNEL);
    let rows = form::rows(&d);
    // The top's: after its last value, before the next table's rows.
    for k in ["keepalive", "sequence"] {
        let at = index(&rows, k);
        assert!(index(&rows, "version") < at && at < index(&rows, "framing.byte_order"), "{k} after the top's rows");
        let r = &rows[at];
        assert!(r.missing() && r.takes == "a table", "{r:?}");
        assert_eq!(r.fill, Some(Err("a table is written in the text".to_string())));
    }
    assert_eq!(row(&rows, "keepalive").default.as_deref().map(|d| d.contains("idle_ms = 10000")), Some(true));
    // `[framing]`'s: after its last value, a scalar added under its header, a list in the text.
    let start = row(&rows, "framing.start");
    assert!(start.missing() && start.marks.is_empty());
    assert_eq!(start.fill, Some(Ok((path("framing"), Kind::String))));
    assert!(index(&rows, "framing.colour") < index(&rows, "framing.start") && index(&rows, "framing.start") < index(&rows, "framing.envelope[0].name"));
    assert_eq!(row(&rows, "framing.segment").fill, Some(Err("a list of tables is written in the text".to_string())));
    // An entry of an array of tables: its item's keys.
    let role = row(&rows, "framing.envelope[0].role");
    assert_eq!((role.default.as_deref(), role.choices.len()), (Some("\"opaque\""), 4));
    assert_eq!(role.fill, Some(Ok((path("framing.envelope[0]"), Kind::String))));
    // `[link]`'s, with their defaults.
    assert_eq!(row(&rows, "link.write_timeout_ms").default.as_deref(), Some("2000"));
    assert_eq!(row(&rows, "link.write_timeout_ms").fill, Some(Ok((path("link"), Kind::Integer))));
    // A required key missing says so.
    let catalog = doc("format = \"veredas-catalog\"\nversion = 1\n");
    let rows = form::rows(&catalog);
    assert_eq!(row(&rows, "id_field").marks, ["required: its reader refuses the file without it"]);
    assert!(row(&rows, "byte_order").marks.is_empty());
}

#[test]
fn a_float_takes_an_integer_as_its_reader_does() {
    let bench = doc("format = \"veredas-bench\"\nversion = 1\n\n[[emitter]]\nname = \"e\"\n\n[[emitter.values]]\nname = \"v\"\nlow = 1\nhigh = 2.5\n");
    let rows = form::rows(&bench);
    let low = row(&rows, "emitter[0].values[0].low");
    assert!(low.takes.starts_with("a number") && low.marks.is_empty(), "{low:?}");
    assert!(row(&rows, "emitter[0].values[0].high").marks.is_empty());
}

#[test]
fn a_missing_key_is_added_at_its_table_s_end_in_the_file_s_own_writing() {
    let mut d = Document::toml_from_bytes(CHANNEL.replace('\n', "\r\n").as_bytes()).expect("opens");
    d.insert(&path("link"), "write_timeout_ms", Scalar::Integer(500)).expect("added");
    d.insert(&path("framing.envelope[0]"), "role", Scalar::String("length".into())).expect("added");
    d.insert(&path("framing"), "start", Scalar::String("\u{2}".into())).expect("added");
    let text = String::from_utf8(d.to_bytes()).expect("UTF-8");
    assert_eq!(
        text,
        CHANNEL
            .replace("colour = \"red\"\n", "colour = \"red\"\nstart = \"\\u0002\"\n")
            .replace("size = 1\n", "size = 1\nrole = \"length\"\n")
            .replace("max_peers = 4\n", "max_peers = 4\nwrite_timeout_ms = 500\n")
            .replace('\n', "\r\n"),
        "each after its table's last value, CR LF as the file writes it"
    );
    // The form's rows follow: the keys present now.
    let rows = form::rows(&d);
    assert!(!row(&rows, "link.write_timeout_ms").missing());
    // A key the file writes already, the stamp, an inline table, a dotted one, none such.
    let mut d = doc("format = \"veredas-channel\"\nversion = 1\nkeepalive = { idle_ms = 5 }\nsequence.first = 2\n[framing]\nmax_frame = 9");
    assert_eq!(d.insert(&path("framing"), "max_frame", Scalar::Integer(1)), Err(EditError::Present(path("framing.max_frame"))));
    assert_eq!(d.insert(&KeyPath(vec![]), "format", Scalar::String("x".into())), Err(EditError::Stamp(path("format"))));
    assert_eq!(d.insert(&path("keepalive"), "on_connect", Scalar::Boolean(false)), Err(EditError::NotWritable(path("keepalive"), "inline")));
    assert_eq!(d.insert(&path("sequence"), "last", Scalar::Integer(9)), Err(EditError::NotWritable(path("sequence"), "through dotted keys")));
    assert_eq!(d.insert(&path("link"), "max_peers", Scalar::Integer(9)), Err(EditError::NoTable(path("link"))));
    // A file whose last line has no ending: the key on a line of its own.
    d.insert(&path("framing"), "byte_order", Scalar::String("big".into())).expect("added");
    assert!(d.text().ends_with("[framing]\nmax_frame = 9\nbyte_order = \"big\"\n"), "{:?}", d.text());
    // The form says which a table is written as.
    let tables = d.tables();
    let written = |p: &str| tables.iter().find(|t| t.path == if p.is_empty() { KeyPath(vec![]) } else { path(p) }).map(|t| t.written);
    assert_eq!(written(""), Some(Written::Top));
    assert_eq!(written("keepalive"), Some(Written::Inline));
    assert_eq!(written("sequence"), Some(Written::Dotted));
    assert_eq!(written("framing"), Some(Written::Header));
    let rows = form::rows(&d);
    assert_eq!(row(&rows, "keepalive.on_connect").fill, Some(Err("its table is written inline: it is added in the text".to_string())));
    assert_eq!(row(&rows, "sequence.last").fill, Some(Err("its table is written through dotted keys: it is added in the text".to_string())));
}

#[test]
fn each_embedded_file_is_named_for_the_format_and_version_it_states() {
    for (name, text) in embedded_files() {
        let d: veredas_core::form::Description = serde_json::from_str(text).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(*name, format!("{}.v{}.json", d.format, d.version), "{name} states {} {}", d.format, d.version);
    }
}

#[test]
fn versions_known_of_a_format_are_said_together() {
    let line = Which::OtherVersion { format: "veredas-x".into(), version: 3, known: vec![1, 2] }.line();
    assert_eq!(line, "veredas-x 3: this Oficina knows versions 1, 2; the form of the file's values");
}

/// A binding file's panels: one of several tables, each told apart by its `kind`.
const PANELS: &str = "\
format = \"veredas-binding\"
version = 1

[[dashboard]]
name = \"d\"

[[dashboard.panel]]
kind = \"table\"
table = \"t\"

[[dashboard.panel]]
kind = \"trend\"
object = \"o\"
";

#[test]
fn a_table_of_one_of_several_kinds_is_the_one_its_tag_names_for_its_rows_and_its_missing_keys() {
    let d = doc(PANELS);
    let rows = form::rows(&d);
    let keys: Vec<String> = rows.iter().map(|r| r.path.to_string()).collect();
    // A table panel: its tag and its keys unmarked, its own missing keys and no other option's.
    assert!(row(&rows, "dashboard[0].panel[0].kind").marks.is_empty(), "{:?}", row(&rows, "dashboard[0].panel[0].kind"));
    assert!(row(&rows, "dashboard[0].panel[0].table").marks.is_empty());
    for k in ["columns", "limit", "sort", "span", "title"] {
        assert!(row(&rows, &format!("dashboard[0].panel[0].{k}")).missing(), "{k}");
    }
    assert_eq!(row(&rows, "dashboard[0].panel[0].limit").default.as_deref(), Some("50"));
    for k in ["key", "spread", "value", "object", "minutes"] {
        assert!(!keys.contains(&format!("dashboard[0].panel[0].{k}")), "{k} is no table panel's: {keys:?}");
    }
    // A trend panel likewise.
    assert!(row(&rows, "dashboard[0].panel[1].kind").marks.is_empty());
    assert_eq!(row(&rows, "dashboard[0].panel[1].minutes").default.as_deref(), Some("60"));
    for k in ["aggregate", "bucket_minutes", "target", "table"] {
        assert!(!keys.contains(&format!("dashboard[0].panel[1].{k}")), "{k} is no trend panel's: {keys:?}");
    }
    // A tag offers every option's word, whichever option its table is.
    const WORDS: [&str; 8] = ["value", "trend", "bars", "timeline", "grid", "levels", "table", "cells"];
    assert_eq!(row(&rows_of(PANELS), "dashboard[0].panel[0].kind").choices, WORDS);
    // A tag of no option's word: marked with every word its reader takes there; of the options
    // naming as many of its keys, the first (a value panel: `minutes` 30, not a trend's 60).
    let odd = doc(&PANELS.replace("kind = \"trend\"", "kind = \"pie\""));
    let rows = form::rows(&odd);
    let tag = row(&rows, "dashboard[0].panel[1].kind");
    assert_eq!(tag.marks, [format!("its reader takes one of {} here", WORDS.join(", "))]);
    assert_eq!(tag.choices, WORDS);
    assert_eq!(row(&rows, "dashboard[0].panel[1].minutes").default.as_deref(), Some("30"));
    assert!(row(&rows, "dashboard[0].panel[1].target").missing());
    let keys: Vec<String> = rows.iter().map(|r| r.path.to_string()).collect();
    for k in ["limit", "aggregate", "bucket_minutes"] {
        assert!(!keys.contains(&format!("dashboard[0].panel[1].{k}")), "{k}: {keys:?}");
    }
    // A panel that writes no tag: the option naming its keys (a cells panel), its keys unmarked,
    // its tag missing and required, offering every word.
    let cells = doc("format = \"veredas-binding\"\nversion = 1\n\n[[dashboard]]\nname = \"d\"\n\n[[dashboard.panel]]\ntable = \"t\"\nkey = \"k\"\nvalue = \"v\"\nspread = 1.5\n");
    let rows = form::rows(&cells);
    for k in ["table", "key", "value", "spread"] {
        assert!(row(&rows, &format!("dashboard[0].panel[0].{k}")).marks.is_empty(), "{k}");
    }
    let tag = row(&rows, "dashboard[0].panel[0].kind");
    assert!(tag.missing() && tag.choices == WORDS, "{tag:?}");
    assert_eq!(tag.takes, format!("one of {}", WORDS.join(", ")), "every word, pointed at too");
    assert_eq!(tag.marks, ["required: its reader refuses the file without it"]);
    let keys: Vec<String> = rows.iter().map(|r| r.path.to_string()).collect();
    assert!(!keys.contains(&"dashboard[0].panel[0].object".to_string()), "{keys:?}");
}

fn rows_of(text: &str) -> Vec<Row> {
    form::rows(&doc(text))
}

#[test]
fn the_form_keeps_its_shape_while_the_text_does_not_parse() {
    let mut d = doc(CHANNEL);
    let before = form::rows(&d);
    assert!(d.set_text(&CHANNEL.replace("max_peers = 4", "max_peers = = 4")).is_err());
    assert!(matches!(Which::of(&d), Which::Described(_)), "the stamp of the text the form shows");
    assert_eq!(form::rows(&d), before, "the last parsed text's shaped rows");
}

#[test]
fn a_table_written_only_through_its_tables_headers_lists_its_missing_keys_before_them() {
    let d = doc("format = \"veredas-channel\"\nversion = 1\n\n[[framing.envelope]]\nname = \"stx\"\nsize = 1\n");
    let rows = form::rows(&d);
    assert!(index(&rows, "framing.max_frame") < index(&rows, "framing.envelope[0].name"), "before the entry's rows");
    assert_eq!(row(&rows, "framing.max_frame").fill, Some(Err("its table is written only through the headers of its tables: it is added in the text".to_string())));
    assert!(index(&rows, "framing.envelope[0].size") < index(&rows, "framing.envelope[0].role"));
}

#[test]
fn every_mark_is_said_as_the_reader_would_refuse_and_the_texts_are_the_description_s() {
    let channel = descriptions().iter().find(|d| d.format == "veredas-channel").expect("the channel's");
    // Another kind; a key under a value; a length out of bounds; a float out of bounds.
    let d = doc("format = \"veredas-channel\"\nversion = 1\nlink.max_peers.x = 1\n[framing]\nmax_frame = \"big\"\n");
    let rows = form::rows(&d);
    assert_eq!(row(&rows, "framing.max_frame").marks, ["its reader takes an integer from 1 to 16777216 here"]);
    assert_eq!(row(&rows, "link.max_peers.x").marks, ["veredas-channel 1 holds no value here: its reader refuses it"]);
    let order = form::rows(&doc(CHANNEL));
    assert_eq!(row(&order, "framing.byte_order").text, channel.field(&["framing", "byte_order"]).expect("described").text);
    let host = doc(&format!("format = \"veredas-supervisao\"\nversion = 1\n\n[[session]]\nname = \"{}\"\n", "n".repeat(33)));
    let rows = form::rows(&host);
    assert_eq!(row(&rows, "session[0].name").marks, ["its reader takes a text of 1 to 32 characters here"]);
    let bench = doc("format = \"veredas-bench\"\nversion = 1\n\n[[reflexo]]\n\n[[reflexo.conveyor]]\ntolerance = -1.5\n");
    let rows = form::rows(&bench);
    assert_eq!(row(&rows, "reflexo[0].conveyor[0].tolerance").marks, ["its reader takes a number of 0 or more here"]);
}

#[test]
fn a_missing_key_is_filled_as_its_kind_into_a_table_with_or_without_values() {
    // A float, and a boolean (never a text): filled as their kinds.
    let bench = doc("format = \"veredas-bench\"\nversion = 1\n\n[[emitter]]\nname = \"e\"\n\n[[emitter.values]]\nname = \"v\"\nlow = 1\n");
    assert_eq!(row(&form::rows(&bench), "emitter[0].values[0].high").fill, Some(Ok((path("emitter[0].values[0]"), Kind::Float))));
    let mut d = doc("format = \"veredas-channel\"\nversion = 1\n\n[keepalive]\nidle_ms = 5\n\n[link]\n\n[framing]\nmax_frame = 9\n");
    assert_eq!(row(&form::rows(&d), "keepalive.on_connect").fill, Some(Ok((path("keepalive"), Kind::Boolean))));
    d.insert(&path("keepalive"), "on_connect", Scalar::Boolean(false)).expect("added");
    // A table with a header and no value: after its header.
    d.insert(&path("link"), "max_peers", Scalar::Integer(3)).expect("added");
    // A key TOML does not take bare: quoted.
    d.insert(&KeyPath(vec![]), "a b", Scalar::Integer(1)).expect("added");
    assert_eq!(d.text(), "format = \"veredas-channel\"\nversion = 1\n\"a b\" = 1\n\n[keepalive]\nidle_ms = 5\non_connect = false\n\n[link]\nmax_peers = 3\n\n[framing]\nmax_frame = 9\n");
}

#[test]
fn a_missing_value_of_several_kinds_is_added_in_the_text() {
    let d = doc("format = \"veredas-binding\"\nversion = 1\n\n[[object]]\nid = \"o\"\n\n[[object.states]]\nstate = \"on\"\n");
    let rows = form::rows(&d);
    let equals = row(&rows, "object[0].states[0].equals");
    assert!(equals.missing() && equals.takes == "an integer, or a number, or a text", "{equals:?}");
    assert_eq!(equals.fill, Some(Err("an integer, or a number, or a text is written in the text".to_string())));
}

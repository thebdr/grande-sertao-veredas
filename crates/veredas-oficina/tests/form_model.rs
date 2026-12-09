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

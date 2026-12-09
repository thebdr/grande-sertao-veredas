//! A format's description generated from its reader's own types (contract: the forms clause;
//! `docs/core-plan.md`, "Forms"): core's two formats described and kept as files the types are
//! compared with, what a description holds field by field, the kinds Rust's types become, the
//! refusals of what a form could not show truly, and the file's check.
//!
//! `VEREDAS_FORMS_WRITE=1` writes the description files again from the types; without it the
//! files must already hold what the types give.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use veredas_core::describe::{self as generate, Error, FileError};
use veredas_core::form::{Description, FORM, Field, Kind, Table};
use veredas_core::telegram::{catalog, schema};

/// Where the suite keeps its description files: one per format and version, at the repository's
/// root. // DECISION PENDING: where the files live is Oficina's to say (the orchestrator's
/// question of 2026-12-08, its lean `schemas/<format>.v<n>.json` at the root, taken here).
fn schemas() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas")
}

fn kept(description: &Description) {
    let path = schemas().join(format!(
        "{}.v{}.json",
        description.format, description.version
    ));
    if std::env::var("VEREDAS_FORMS_WRITE").as_deref() == Ok("1") {
        generate::write_file(&path, description).unwrap();
    }
    generate::check_file(&path, description).unwrap();
    // The file reads back as the description it holds.
    let read: Description = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(&read, description);
}

fn at<'a>(d: &'a Description, path: &str) -> &'a Field {
    let keys: Vec<&str> = path.split('.').collect();
    d.field(&keys)
        .unwrap_or_else(|| panic!("no field {path} in {}", d.format))
}

fn keys(table: &Table) -> Vec<&str> {
    table.fields.iter().map(|f| f.key.as_str()).collect()
}

fn words(list: &[&str]) -> Kind {
    Kind::Text {
        choices: list.iter().map(|w| w.to_string()).collect(),
        min_length: None,
        max_length: None,
        format: None,
    }
}

fn list(item: Kind) -> Kind {
    Kind::List {
        item: Box::new(item),
        min_items: None,
        max_items: None,
        unique: false,
    }
}

fn integer(min: Option<i64>, max: Option<i64>) -> Kind {
    Kind::Integer { min, max }
}

/// Every field of a table, at any depth, has a text.
fn all_texted(table: &Table, at: &str, out: &mut Vec<String>) {
    for f in &table.fields {
        let here = format!("{at}{}", f.key);
        if f.text.trim().is_empty() {
            out.push(here.clone());
        }
        if let Some(t) = f.kind.table() {
            all_texted(t, &format!("{here}."), out);
        }
    }
}

#[test]
fn the_channel_and_catalog_descriptions_are_kept_as_their_readers_types_give_them() {
    let channel = schema::describe().unwrap();
    let catalog = catalog::describe().unwrap();
    kept(&channel);
    kept(&catalog);
    for d in [&channel, &catalog] {
        assert_eq!(d.form, FORM);
        let mut bare = Vec::new();
        all_texted(&d.body, "", &mut bare);
        assert_eq!(
            bare,
            Vec::<String>::new(),
            "{}: fields with no text",
            d.format
        );
    }
}

#[test]
fn the_channel_file_is_described_key_by_key_with_its_defaults_ranges_words_and_texts() {
    let d = schema::describe().unwrap();
    assert_eq!((d.format.as_str(), d.version), ("veredas-channel", 1));
    assert!(
        d.text
            .starts_with("A channel file: how a TCP telegram stream"),
        "{}",
        d.text
    );
    assert!(d.body.closed);
    assert_eq!(
        keys(&d.body),
        [
            "format",
            "framing",
            "keepalive",
            "link",
            "sequence",
            "version"
        ]
    );
    // The stamp, fixed.
    let format = at(&d, "format");
    assert_eq!(
        (format.required, &format.kind, &format.default),
        (
            true,
            &words(&["veredas-channel"]),
            &Some(toml::Value::String("veredas-channel".into()))
        )
    );
    let version = at(&d, "version");
    assert_eq!(
        (version.required, &version.kind, &version.default),
        (
            true,
            &integer(Some(1), Some(1)),
            &Some(toml::Value::Integer(1))
        )
    );
    // The framing: required, closed; its defaults stated where the reader applies them in code.
    let framing = at(&d, "framing");
    assert!(framing.required && framing.default.is_none());
    assert!(framing.kind.table().unwrap().closed);
    let max_frame = at(&d, "framing.max_frame");
    assert_eq!(
        (max_frame.required, &max_frame.kind, &max_frame.default),
        (
            false,
            &integer(Some(1), Some(16_777_216)),
            &Some(toml::Value::Integer(65536))
        )
    );
    // The stated default and ceiling are the reader's own constants.
    assert_eq!(
        (&max_frame.kind, &max_frame.default),
        (
            &integer(Some(1), Some(schema::MAX_MAX_FRAME as i64)),
            &Some(toml::Value::Integer(schema::DEFAULT_MAX_FRAME as i64))
        )
    );
    assert!(max_frame.text.starts_with("The largest frame in bytes"));
    let order = at(&d, "framing.byte_order");
    assert_eq!(
        (&order.kind, &order.default),
        (
            &words(&["little", "big"]),
            &Some(toml::Value::String("little".into()))
        )
    );
    let start = at(&d, "framing.start");
    assert_eq!(
        (start.required, &start.kind, &start.default),
        (false, &words(&[]), &None)
    );
    // A list of tables: the envelope's fields.
    let envelope = at(&d, "framing.envelope");
    assert!(envelope.required && matches!(envelope.kind, Kind::List { .. }));
    assert_eq!(
        keys(envelope.kind.table().unwrap()),
        ["byte_order", "name", "role", "size", "value"]
    );
    let size = at(&d, "framing.envelope.size");
    assert_eq!(
        (size.required, &size.kind),
        (true, &integer(Some(1), Some(8)))
    );
    let role = at(&d, "framing.envelope.role");
    assert_eq!(
        (role.required, &role.kind, &role.default),
        (
            false,
            &words(&["opaque", "sequence", "length", "count"]),
            &Some(toml::Value::String("opaque".into()))
        )
    );
    let value = at(&d, "framing.envelope.value");
    assert_eq!(
        (value.required, &value.kind, &value.default),
        (false, &integer(Some(0), None), &None)
    );
    let tail = at(&d, "framing.tail");
    assert_eq!(
        (tail.required, &tail.default),
        (false, &Some(toml::Value::Array(Vec::new())))
    );
    // Whole tables with defaults: each field's, and the table's own.
    let idle = at(&d, "keepalive.idle_ms");
    assert_eq!(
        (idle.required, &idle.kind, &idle.default),
        (
            false,
            &integer(Some(0), None),
            &Some(toml::Value::Integer(10000))
        )
    );
    let keepalive = at(&d, "keepalive");
    assert_eq!(
        keepalive.default,
        Some(toml::Value::Table(
            [
                ("idle_ms".to_string(), toml::Value::Integer(10000)),
                ("on_connect".to_string(), toml::Value::Boolean(true)),
            ]
            .into_iter()
            .collect()
        ))
    );
    for (key, min, default) in [
        ("link.write_timeout_ms", 1, 2000),
        ("link.outbox_limit_bytes", 1, 16 * 1024 * 1024),
        ("link.max_peers", 1, 8),
    ] {
        let f = at(&d, key);
        assert_eq!(
            (&f.kind, &f.default),
            (
                &integer(Some(min), None),
                &Some(toml::Value::Integer(default))
            ),
            "{key}"
        );
    }
    // An optional table with no default: absent means no numbering.
    let sequence = at(&d, "sequence");
    assert_eq!((sequence.required, &sequence.default), (false, &None));
    assert_eq!(
        at(&d, "sequence.last").default,
        Some(toml::Value::Integer(255))
    );
    assert_eq!(at(&d, "sequence.skip_duplicates").kind, Kind::Bool);
}

#[test]
fn the_catalog_file_is_described_key_by_key() {
    let d = catalog::describe().unwrap();
    assert_eq!((d.format.as_str(), d.version), ("veredas-catalog", 1));
    assert_eq!(
        keys(&d.body),
        ["byte_order", "format", "id_field", "message", "version"]
    );
    let id_field = at(&d, "id_field");
    assert_eq!((id_field.required, &id_field.kind), (true, &words(&[])));
    assert_eq!(
        at(&d, "byte_order").default,
        Some(toml::Value::String("little".into()))
    );
    let message = at(&d, "message");
    assert_eq!(
        (message.required, &message.default),
        (false, &Some(toml::Value::Array(Vec::new())))
    );
    assert_eq!(
        keys(message.kind.table().unwrap()),
        [
            "fields", "id", "len", "name", "pad", "payload", "repeat", "template"
        ]
    );
    let pad = at(&d, "message.pad");
    assert_eq!(
        (&pad.kind, &pad.default),
        (&integer(Some(0), Some(255)), &Some(toml::Value::Integer(0)))
    );
    assert_eq!(at(&d, "message.id").kind, integer(Some(0), None));
    assert_eq!(
        at(&d, "message.fields.ty").kind,
        words(&["U8", "U16", "U32", "I16", "I32", "Ascii", "Hex"])
    );
    let max = at(&d, "message.repeat.max");
    assert_eq!(
        (&max.kind, &max.default),
        (&integer(Some(1), None), &Some(toml::Value::Integer(16)))
    );
}

/// The kinds Rust's types become, on a reader of the test's own.
#[test]
fn rusts_types_become_the_kinds_a_form_shows() {
    /// A probe of every kind.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    struct Kinds {
        format: String,
        version: u32,
        /// A small integer.
        byte: u8,
        /// A signed one.
        short: i16,
        /// A wide one, stated in a range.
        #[schemars(range(min = 2, max = 9))]
        narrowed: u32,
        /// TOML's own width.
        wide: i64,
        /// A float with stated bounds.
        #[schemars(range(min = 0.5, max = 2.5))]
        ratio: f64,
        /// A switch.
        on: bool,
        /// Text, optional.
        note: Option<String>,
        /// A list of integers.
        many: Vec<u16>,
        /// A table of the file's own keys.
        named: BTreeMap<String, u8>,
        /// Words.
        mode: Mode,
        /// A number or a text.
        either: Either,
        /// Anything at all.
        anything: serde_json::Value,
        /// A 32-bit count: schemars writes its minimum alone, the width its maximum.
        count: u32,
        /// A 32-bit signed number: schemars writes neither end.
        signed: i32,
        /// An 8-bit signed number.
        tiny: i8,
        /// A 64-bit count.
        big: u64,
        /// Perhaps anything.
        maybe: Option<serde_json::Value>,
        /// Anything, none when absent.
        #[serde(default)]
        loose: serde_json::Value,
    }
    /// A mode.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[serde(rename_all = "kebab-case")]
    enum Mode {
        Slow,
        FastLane,
    }
    /// A number or a text.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[serde(untagged)]
    enum Either {
        Number(u64),
        Text(String),
    }
    let d = generate::of::<Kinds>("veredas-kinds", 3).unwrap();
    let kind = |k: &str| at(&d, k).kind.clone();
    assert_eq!(kind("byte"), integer(Some(0), Some(255)));
    assert_eq!(kind("short"), integer(Some(-32768), Some(32767)));
    assert_eq!(kind("narrowed"), integer(Some(2), Some(9)));
    assert_eq!(kind("wide"), integer(None, None));
    assert_eq!(
        kind("ratio"),
        Kind::Float {
            min: Some(0.5),
            max: Some(2.5)
        }
    );
    assert_eq!(kind("on"), Kind::Bool);
    let note = at(&d, "note");
    assert_eq!((note.required, &note.kind), (false, &words(&[])));
    assert_eq!(kind("many"), list(integer(Some(0), Some(65535))));
    assert_eq!(
        kind("named"),
        Kind::Map {
            value: Box::new(integer(Some(0), Some(255)))
        }
    );
    assert_eq!(kind("mode"), words(&["slow", "fast-lane"]));
    assert_eq!(
        kind("either"),
        Kind::OneOf {
            options: vec![integer(Some(0), None), words(&[])]
        }
    );
    assert_eq!(kind("anything"), Kind::Any);
    assert_eq!(kind("count"), integer(Some(0), Some(4_294_967_295)));
    assert_eq!(
        kind("signed"),
        integer(Some(-2_147_483_648), Some(2_147_483_647))
    );
    assert_eq!(kind("tiny"), integer(Some(-128), Some(127)));
    assert_eq!(kind("big"), integer(Some(0), None));
    // Any value includes none, so a field of any value may be left out.
    for key in ["maybe", "loose"] {
        let f = at(&d, key);
        assert_eq!(
            (f.required, &f.kind, &f.default),
            (false, &Kind::Any, &None),
            "{key}"
        );
    }
    assert!(at(&d, "anything").required);
    assert_eq!(at(&d, "version").kind, integer(Some(3), Some(3)));
    assert!(at(&d, "byte").required);
}

#[test]
fn what_a_form_could_not_show_truly_is_refused_by_name() {
    /// Stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct NoText {
        format: String,
        version: u32,
        undocumented: u8,
    }
    assert_eq!(
        generate::of::<NoText>("veredas-x", 1),
        Err(Error::NoText {
            at: "undocumented".into()
        })
    );

    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct Untexted {
        format: String,
        version: u32,
    }
    assert_eq!(
        generate::of::<Untexted>("veredas-x", 1),
        Err(Error::NoText { at: ".".into() })
    );

    /// A table whose default schemars cannot write: its type has no `Serialize`.
    #[derive(Deserialize, JsonSchema, Default)]
    #[allow(dead_code)]
    struct Inner {
        /// A number.
        n: u8,
    }
    /// Stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct DroppedDefault {
        format: String,
        version: u32,
        /// Taken whole when absent.
        #[serde(default)]
        inner: Inner,
    }
    assert_eq!(
        generate::of::<DroppedDefault>("veredas-x", 1),
        Err(Error::NoDefault { at: "inner".into() })
    );

    /// Stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct Tuple {
        format: String,
        version: u32,
        /// Two numbers.
        pair: (u8, u8),
    }
    assert_eq!(
        generate::of::<Tuple>("veredas-x", 1),
        Err(Error::NotDescribable {
            at: "pair".into(),
            what: "`prefixItems`".into()
        })
    );

    /// Not stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct Unstamped {
        /// A name.
        name: String,
    }
    assert_eq!(
        generate::of::<Unstamped>("veredas-x", 1),
        Err(Error::NoStamp("format"))
    );
    assert_eq!(
        Error::NoDefault { at: "inner".into() }.to_string(),
        "inner: it may be left out, but no default is written: schemars writes none when the \
         field's type lacks `Serialize` or its `skip_serializing_if` skips the default; derive \
         `Serialize`, or state the default beside the field"
    );
}

#[test]
fn a_description_file_is_checked_byte_for_byte_and_the_first_differing_line_named() {
    let d = schema::describe().unwrap();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("form-files");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("channel.json");
    generate::write_file(&path, &d).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text, generate::text(&d).unwrap());
    assert!(text.ends_with("}\n") && !text.ends_with("\n\n"));
    generate::check_file(&path, &d).unwrap();
    // One value changed: the line named, as found and as the types give it.
    let changed = text.replacen("65536", "65535", 1);
    let line = text.lines().position(|l| l.contains("65536")).unwrap() + 1;
    std::fs::write(&path, &changed).unwrap();
    match generate::check_file(&path, &d) {
        Err(FileError::Drift {
            line: l,
            found,
            want,
            ..
        }) => {
            assert_eq!(l, line);
            assert!(
                found.contains("65535") && want.contains("65536"),
                "{found} / {want}"
            );
        }
        other => panic!("{other:?}"),
    }
    // A file cut short: the end named.
    std::fs::write(&path, &text[..text.len() / 2]).unwrap();
    assert!(matches!(
        generate::check_file(&path, &d),
        Err(FileError::Drift { .. })
    ));
    // A file whose last line is gone: the end of the file is what was found there.
    std::fs::write(&path, &text[..text.len() - "\n}\n".len()]).unwrap();
    match generate::check_file(&path, &d) {
        Err(FileError::Drift {
            line: l,
            found,
            want,
            ..
        }) => assert_eq!(
            (l, found.as_str(), want.as_str()),
            (text.lines().count(), "(the end of the file)", "}")
        ),
        other => panic!("{other:?}"),
    }
    // No file.
    std::fs::remove_file(&path).unwrap();
    match generate::check_file(&path, &d) {
        Err(FileError::Io { source, .. }) => {
            assert_eq!(source.kind(), std::io::ErrorKind::NotFound)
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_field_is_found_by_its_path_through_tables_lists_and_maps() {
    let d = schema::describe().unwrap();
    assert_eq!(
        d.field(&["framing", "envelope", "size"]).unwrap().key,
        "size"
    );
    assert!(d.field(&["framing", "nothing"]).is_none());
    assert!(d.field(&["format", "inner"]).is_none());
    assert!(d.field(&[]).is_none());
}

/// What a value's type says beside its kind is carried: a list's count and whether it is a set, a
/// text's length and format; empty tables keep whether they are closed; a free table is a map of
/// anything; a heading and the paragraphs of a doc comment stay in its text; a stated range wider
/// than its type keeps the type's, and a fractional one is taken inward.
#[test]
fn a_kind_carries_what_its_type_says_of_counts_lengths_formats_sets_and_empty_tables() {
    /// Stamped.
    ///
    /// Its second paragraph,
    /// on two lines.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[allow(dead_code)]
    struct Shapes {
        format: String,
        version: u32,
        /// Four bytes exactly.
        address: [u8; 4],
        /// One letter.
        letter: char,
        /// An address.
        ip: std::net::IpAddr,
        /// Names, none twice.
        names: std::collections::BTreeSet<String>,
        /// Values of any kind.
        values: Vec<serde_json::Value>,
        /// A table that takes no key.
        shut: Shut,
        /// A table whose other keys its reader sets aside.
        open: Open,
        /// Free values by name.
        free: BTreeMap<String, serde_json::Value>,
        /// Stations by name.
        stations: BTreeMap<String, Station>,
        /// # A heading
        ///
        /// The body under it.
        headed: u8,
        /// A byte stated wider than it is.
        #[schemars(range(min = -5, max = 1000))]
        small: u8,
        /// A byte stated in fractions.
        #[schemars(range(min = 1.5, max = 9.5))]
        frac: u8,
    }
    /// Shut.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    struct Shut {}
    /// Open.
    #[derive(Deserialize, Serialize, JsonSchema)]
    struct Open {}
    /// A station.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    struct Station {
        /// Its address.
        address: std::net::IpAddr,
    }
    let d = generate::of::<Shapes>("veredas-shapes", 1).unwrap();
    /// # A heading
    ///
    /// The body of the top's text.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[allow(dead_code)]
    struct HeadedTop {
        format: String,
        version: u32,
    }
    assert_eq!(
        generate::of::<HeadedTop>("veredas-x", 1).unwrap().text,
        "A heading\n\nThe body of the top's text."
    );
    assert_eq!(d.text, "Stamped.\n\nIts second paragraph, on two lines.");
    assert!(!d.body.closed);
    let kind = |k: &str| at(&d, k).kind.clone();
    assert_eq!(
        kind("address"),
        Kind::List {
            item: Box::new(integer(Some(0), Some(255))),
            min_items: Some(4),
            max_items: Some(4),
            unique: false
        }
    );
    assert_eq!(
        kind("letter"),
        Kind::Text {
            choices: Vec::new(),
            min_length: Some(1),
            max_length: Some(1),
            format: None
        }
    );
    let ip = Kind::Text {
        choices: Vec::new(),
        min_length: None,
        max_length: None,
        format: Some("ip".to_string()),
    };
    assert_eq!(kind("ip"), ip);
    assert_eq!(
        kind("names"),
        Kind::List {
            item: Box::new(words(&[])),
            min_items: None,
            max_items: None,
            unique: true
        }
    );
    assert_eq!(kind("values"), list(Kind::Any));
    assert_eq!(
        kind("shut"),
        Kind::Table(Table {
            fields: Vec::new(),
            closed: true
        })
    );
    assert_eq!(
        kind("open"),
        Kind::Table(Table {
            fields: Vec::new(),
            closed: false
        })
    );
    assert_eq!(
        kind("free"),
        Kind::Map {
            value: Box::new(Kind::Any)
        }
    );
    // Through a map of tables to one of its fields.
    let address = d.field(&["stations", "address"]).unwrap();
    assert_eq!(
        (address.text.as_str(), &address.kind),
        ("Its address.", &ip)
    );
    assert!(at(&d, "stations").kind.table().unwrap().closed);
    assert_eq!(at(&d, "headed").text, "A heading\n\nThe body under it.");
    assert_eq!(kind("small"), integer(Some(0), Some(255)));
    assert_eq!(kind("frac"), integer(Some(2), Some(9)));
}

/// A table's default leaves out a field whose value is none, as a file would.
#[test]
fn a_table_default_leaves_out_what_it_holds_no_value_for() {
    /// Stamped.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[allow(dead_code)]
    struct Outer {
        format: String,
        version: u32,
        /// Taken whole when absent.
        #[serde(default)]
        inner: Inner,
    }
    /// Inner.
    #[derive(Deserialize, Serialize, JsonSchema, Default)]
    #[allow(dead_code)]
    struct Inner {
        /// A number.
        #[serde(default)]
        n: u8,
        /// Perhaps a name.
        name: Option<String>,
    }
    let d = generate::of::<Outer>("veredas-x", 1).unwrap();
    assert_eq!(
        at(&d, "inner").default,
        Some(toml::Value::Table(
            [("n".to_string(), toml::Value::Integer(0))]
                .into_iter()
                .collect()
        ))
    );
    assert_eq!(
        (at(&d, "inner.name").required, &at(&d, "inner.name").default),
        (false, &None)
    );
}

/// A type that holds itself, a choice beside a table's own keys (a flattened enum), a top that is
/// not one table, a word the description does not read, a table whose other keys hold a kind of
/// their own, a field without text deep in the file, and a stamp's version that is optional or
/// missing: each refused by name, where it is.
#[test]
fn what_no_kind_holds_is_refused_by_name_where_it_is() {
    fn not(at: &str, what: &str) -> Result<Description, Error> {
        Err(Error::NotDescribable {
            at: at.into(),
            what: what.into(),
        })
    }

    /// Stamped.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[allow(dead_code)]
    struct Tree {
        format: String,
        version: u32,
        /// The top groups.
        #[serde(default)]
        groups: Vec<Group>,
    }
    /// A group.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[allow(dead_code)]
    struct Group {
        /// Its name.
        name: String,
        /// Its groups.
        #[serde(default)]
        groups: Vec<Group>,
    }
    assert_eq!(
        generate::of::<Tree>("veredas-x", 1),
        not(
            "groups[].groups[]",
            "a type that holds itself (`#/$defs/Group`)"
        )
    );

    /// A disk.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[allow(dead_code)]
    struct Disk {
        format: String,
        version: u32,
        /// Its root folder.
        root: Folder,
    }
    /// A folder.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[allow(dead_code)]
    struct Folder {
        /// Its entries.
        #[serde(default)]
        entries: Vec<Entry>,
    }
    /// An entry.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[allow(dead_code)]
    struct Entry {
        /// A folder inside it, if any.
        folder: Option<Folder>,
    }
    // A type that holds itself through another.
    assert_eq!(
        generate::of::<Disk>("veredas-x", 1),
        not(
            "root.entries[].folder",
            "a type that holds itself (`#/$defs/Folder`)"
        )
    );

    // Any value reached through a reference or as one of a choice's options leaves a default
    // dropped for want of `Serialize` refused, as any other type does.
    /// Settings beyond the file's own.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct Extra(serde_json::Value);
    impl Default for Extra {
        fn default() -> Self {
            Extra(serde_json::json!({ "retries": 3 }))
        }
    }
    /// A number, or anything.
    #[derive(Deserialize, JsonSchema)]
    #[serde(untagged)]
    #[allow(dead_code)]
    enum Setting {
        Number(u64),
        Free(serde_json::Value),
    }
    impl Default for Setting {
        fn default() -> Self {
            Setting::Number(5)
        }
    }
    /// Stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct DroppedAny {
        format: String,
        version: u32,
        /// More settings, three retries when absent.
        #[serde(default)]
        extra: Extra,
    }
    assert_eq!(
        generate::of::<DroppedAny>("veredas-x", 1),
        Err(Error::NoDefault { at: "extra".into() })
    );
    /// Stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct DroppedChoice {
        format: String,
        version: u32,
        /// A setting, five when absent.
        #[serde(default)]
        setting: Setting,
    }
    assert_eq!(
        generate::of::<DroppedChoice>("veredas-x", 1),
        Err(Error::NoDefault {
            at: "setting".into()
        })
    );

    /// Stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct Chain {
        format: String,
        version: u32,
        /// The next link.
        next: Option<Box<Chain>>,
    }
    assert_eq!(
        generate::of::<Chain>("veredas-x", 1),
        not("next", "a type that holds itself (`#`)")
    );

    /// A transport.
    #[derive(Deserialize, JsonSchema)]
    #[serde(tag = "kind", rename_all = "lowercase")]
    #[allow(dead_code)]
    enum Transport {
        /// Over TCP.
        Tcp {
            /// The host.
            host: String,
        },
        /// Over a serial line.
        Serial {
            /// The device.
            path: String,
        },
    }
    /// A pace.
    #[derive(Deserialize, JsonSchema)]
    #[serde(tag = "pace", rename_all = "lowercase")]
    #[allow(dead_code)]
    enum Pace {
        /// Slow.
        Slow {
            /// The interval.
            interval_ms: u32,
        },
        /// As fast as it goes.
        Flat {},
    }
    /// Stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct FlatTop {
        format: String,
        version: u32,
        #[serde(flatten)]
        transport: Transport,
    }
    assert_eq!(
        generate::of::<FlatTop>("veredas-x", 1),
        not(".", "a top that is not one table (`oneOf`)")
    );
    /// Stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct TwoFlat {
        format: String,
        version: u32,
        #[serde(flatten)]
        transport: Transport,
        #[serde(flatten)]
        pace: Pace,
    }
    assert_eq!(generate::of::<TwoFlat>("veredas-x", 1), not(".", "`allOf`"));
    /// A device.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct Device {
        /// Its name.
        name: String,
        #[serde(flatten)]
        transport: Transport,
    }
    /// Stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct Nested {
        format: String,
        version: u32,
        /// The device.
        device: Device,
    }
    assert_eq!(
        generate::of::<Nested>("veredas-x", 1),
        not("device", "`oneOf` beside `properties`")
    );

    /// Stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct Patterned {
        format: String,
        version: u32,
        /// A code.
        #[schemars(extend("pattern" = "^[a-z]+$"))]
        code: String,
    }
    assert_eq!(
        generate::of::<Patterned>("veredas-x", 1),
        not("code", "`pattern`")
    );
    /// A port.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct Port(u16);
    /// Stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct BesideRef {
        format: String,
        version: u32,
        /// A port, stated from 10.
        #[schemars(extend("minimum" = 10))]
        port: Port,
    }
    assert_eq!(
        generate::of::<BesideRef>("veredas-x", 1),
        not("port", "`minimum`")
    );
    /// Stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct Rest {
        format: String,
        version: u32,
        #[serde(flatten)]
        rest: BTreeMap<String, u8>,
    }
    assert_eq!(
        generate::of::<Rest>("veredas-x", 1),
        not(
            ".",
            "`additionalProperties` holding a kind of its own beside the table's fields"
        )
    );

    /// A row.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct Row {
        undocumented: u8,
    }
    /// Stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct Rows {
        format: String,
        version: u32,
        /// The rows.
        rows: Vec<Row>,
    }
    assert_eq!(
        generate::of::<Rows>("veredas-x", 1),
        Err(Error::NoText {
            at: "rows[].undocumented".into()
        })
    );

    /// Stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct OptionalVersion {
        format: String,
        version: Option<u32>,
    }
    assert_eq!(
        generate::of::<OptionalVersion>("veredas-x", 1),
        Err(Error::NoStamp("version"))
    );
    /// Stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct NoVersion {
        format: String,
    }
    assert_eq!(
        generate::of::<NoVersion>("veredas-x", 1),
        Err(Error::NoStamp("version"))
    );
}

/// A text is the doc comment's paragraphs as rustdoc shows them: a line blank but for spaces ends a
/// paragraph, and a block comment's `*` decoration is taken off.
#[test]
fn a_text_is_its_doc_comments_paragraphs_as_rustdoc_shows_them() {
    /**
     * A block doc comment.
     *
     * Its second paragraph,
     * on two lines.
     */
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct Block {
        format: String,
        version: u32,
        #[doc = "First paragraph."]
        #[doc = "    "]
        #[doc = "Second paragraph, after a line of spaces."]
        spaced: u8,
    }
    let d = generate::of::<Block>("veredas-x", 1).unwrap();
    // A `///` comment's text keeps what starts with `*`: a list's items, an emphasis.
    /// Stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct Lists {
        format: String,
        version: u32,
        /// * `little`: the least significant byte first
        /// * `big`: the most significant byte first
        order: String,
        /// *Required* when the link is on.
        peer: String,
        /// The byte order:
        ///  * `little`: the least significant byte first
        ///  * `big`: the most significant byte first
        indented: String,
        /// A note:
        ///   *only* when the envelope has one.
        emphasis: String,
    }
    let lists = generate::of::<Lists>("veredas-x", 1).unwrap();
    assert_eq!(
        at(&lists, "order").text,
        "* `little`: the least significant byte first * `big`: the most significant byte first"
    );
    assert_eq!(at(&lists, "peer").text, "*Required* when the link is on.");
    // A `///` comment whose later lines are indented before a `*` is no block comment.
    assert_eq!(
        at(&lists, "indented").text,
        "The byte order: * `little`: the least significant byte first * `big`: the most \
         significant byte first"
    );
    assert_eq!(
        at(&lists, "emphasis").text,
        "A note: *only* when the envelope has one."
    );
    // A block comment's `#` with no space after it is no heading.
    /**
     * #5 is the default
     * when unset.
     */
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct NoHeading {
        format: String,
        version: u32,
    }
    assert_eq!(
        generate::of::<NoHeading>("veredas-x", 1).unwrap().text,
        "#5 is the default when unset."
    );
    // A block comment's heading, which schemars does not see, is its own paragraph.
    /**
     * # A block heading
     * The body under it.
     */
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct BlockHeading {
        format: String,
        version: u32,
    }
    assert_eq!(
        generate::of::<BlockHeading>("veredas-x", 1).unwrap().text,
        "A block heading\n\nThe body under it."
    );
    // A choice's option of any value (`true`, a variant without a text) is any value.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[serde(untagged)]
    #[allow(dead_code)]
    enum Loose {
        Number(u64),
        Free(serde_json::Value),
    }
    /// Stamped.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[allow(dead_code)]
    struct Choice {
        format: String,
        version: u32,
        /// A number or anything.
        loose: Loose,
    }
    assert_eq!(
        at(&generate::of::<Choice>("veredas-x", 1).unwrap(), "loose").kind,
        Kind::OneOf {
            options: vec![integer(Some(0), None), Kind::Any]
        }
    );
    assert_eq!(
        d.text,
        "A block doc comment.\n\nIts second paragraph, on two lines."
    );
    assert_eq!(
        at(&d, "spaced").text,
        "First paragraph.\n\nSecond paragraph, after a line of spaces."
    );
}

/// What a field's default is, read from what schemars writes: a default written as null is none
/// where the field takes none, through a reference too, and refused where it does not (a float's
/// NaN); with no default written, a field may be left out only if its own schema takes none, so a
/// default schemars dropped behind a reference or on a list stays refused.
#[test]
fn a_default_is_what_schemars_wrote_and_a_dropped_one_is_refused_wherever_it_hides() {
    /// Settings beyond the file's own, none by default.
    #[derive(Deserialize, Serialize, JsonSchema, Default)]
    #[allow(dead_code)]
    struct NullExtra(serde_json::Value);
    /// A port that may be unset.
    #[derive(Deserialize, Serialize, JsonSchema, Default)]
    #[allow(dead_code)]
    struct UnsetPort(Option<u16>);
    /// Stamped.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[allow(dead_code)]
    struct Written {
        format: String,
        version: u32,
        /// More settings, none when absent.
        #[serde(default)]
        extra: NullExtra,
        /// A port, unset when absent.
        #[serde(default)]
        port: UnsetPort,
    }
    let d = generate::of::<Written>("veredas-x", 1).unwrap();
    let extra = at(&d, "extra");
    assert_eq!(
        (extra.required, &extra.kind, &extra.default),
        (false, &Kind::Any, &None)
    );
    let port = at(&d, "port");
    assert_eq!(
        (port.required, &port.kind, &port.default),
        (false, &integer(Some(0), Some(65535)), &None)
    );

    fn nan() -> f64 {
        f64::NAN
    }
    /// Stamped.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[allow(dead_code)]
    struct NotANumber {
        format: String,
        version: u32,
        /// A ratio, not a number when absent.
        #[serde(default = "nan")]
        ratio: f64,
    }
    assert_eq!(
        generate::of::<NotANumber>("veredas-x", 1),
        Err(Error::NullDefault { at: "ratio".into() })
    );

    /// A port that may be unset, 502 by default; no `Serialize`, so schemars drops the default.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct MaybePort(Option<u16>);
    impl Default for MaybePort {
        fn default() -> Self {
            MaybePort(Some(502))
        }
    }
    /// Stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct DroppedBehindNull {
        format: String,
        version: u32,
        /// A port, 502 when absent.
        #[serde(default)]
        port: MaybePort,
    }
    assert_eq!(
        generate::of::<DroppedBehindNull>("veredas-x", 1),
        Err(Error::NoDefault { at: "port".into() })
    );

    /// A message; no `Serialize`.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct Msg {
        /// Its id.
        id: u8,
    }
    fn two() -> Vec<Msg> {
        vec![Msg { id: 1 }, Msg { id: 2 }]
    }
    /// Stamped.
    #[derive(Deserialize, JsonSchema)]
    #[allow(dead_code)]
    struct DroppedList {
        format: String,
        version: u32,
        /// The messages, two when absent.
        #[serde(default = "two")]
        messages: Vec<Msg>,
    }
    assert_eq!(
        generate::of::<DroppedList>("veredas-x", 1),
        Err(Error::NoDefault {
            at: "messages".into()
        })
    );

    // A default serde's `skip_serializing_if` skips is not written either.
    /// Stamped.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[allow(dead_code)]
    struct Skipped {
        format: String,
        version: u32,
        /// The tail's bytes, none when absent.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tail: Vec<u8>,
    }
    assert_eq!(
        generate::of::<Skipped>("veredas-x", 1),
        Err(Error::NoDefault { at: "tail".into() })
    );

    // A default that is no TOML value: an integer past i64's end, a null inside a list.
    fn no_limit() -> u64 {
        u64::MAX
    }
    /// Stamped.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[allow(dead_code)]
    struct Unlimited {
        format: String,
        version: u32,
        /// A limit, none when absent.
        #[serde(default = "no_limit")]
        limit: u64,
    }
    assert_eq!(
        generate::of::<Unlimited>("veredas-x", 1),
        Err(Error::BadDefault {
            at: "limit".into(),
            value: "18446744073709551615".into()
        })
    );
    fn gappy() -> Vec<Option<u8>> {
        vec![Some(1), None, Some(3)]
    }
    /// Stamped.
    #[derive(Deserialize, Serialize, JsonSchema)]
    #[allow(dead_code)]
    struct Gappy {
        format: String,
        version: u32,
        /// Readings, the second missing when absent.
        #[serde(default = "gappy")]
        readings: Vec<Option<u8>>,
    }
    assert_eq!(
        generate::of::<Gappy>("veredas-x", 1),
        Err(Error::BadDefault {
            at: "readings".into(),
            value: "[1,null,3]".into()
        })
    );
}

//! The description of a format: what a form shows of a file of the suite, field by field (its
//! key, its kind, whether it is required, its default, its text), generated from the reader's own
//! types by the format's owner and kept as a file per format and version, so a form is built from
//! what the reader reads without linking the reader's crate (contract: the forms clause;
//! `docs/core-plan.md`, "Forms").
//!
//! This module is the model alone, on serde and toml, so a component that takes core without its
//! default features (Oficina) reads a description. Generating one from a reader's types, and the
//! check that a description file and its reader still agree, are `crate::describe`, with the
//! plant-facing layers (feature `net`), since they stand on schemars.
//!
//! A description says what the types say and what their owner states beside them: the keys, the
//! kinds, ranges and word lists, the defaults, the texts (the fields' doc comments). It cannot say
//! what the reader checks after reading (a rule across fields, a name used twice, a reference to
//! another file): the reader's own refusal stays the judge of a file.

use serde::{Deserialize, Serialize};

/// The layout of a description itself, written into every description file.
pub const FORM: u32 = 1;

/// One format at one version, as a form shows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Description {
    /// The layout of this description, [`FORM`].
    pub form: u32,
    /// The format it describes, as the file's stamp states it (`veredas-channel`).
    pub format: String,
    /// The version of that format.
    pub version: u32,
    /// What a file of the format is, in one paragraph.
    pub text: String,
    /// The file's top table. Its `format` and `version` fields are fixed to the stamp above.
    pub body: Table,
}

/// A table of a file: its fields, in key order. A form shows a document's keys in the document's
/// own order; the description's order is the keys' (the reader's types do not carry another).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    pub fields: Vec<Field>,
    /// Whether a key the table does not name is refused (the reader's `deny_unknown_fields`).
    pub closed: bool,
}

/// One field of a table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub key: String,
    /// What the field means, from its doc comment (or its type's when it has none).
    pub text: String,
    /// Whether a file must state it.
    pub required: bool,
    /// The value the reader takes when a file does not state it, where the types or their owner
    /// say one; absent for a field whose absence means "none".
    pub default: Option<toml::Value>,
    pub kind: Kind,
}

/// What a field holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Kind {
    Bool,
    /// An integer, within its bounds where it has them (its Rust type's, or stated).
    Integer {
        min: Option<i64>,
        max: Option<i64>,
    },
    /// A floating-point number, within its bounds where stated.
    Float {
        min: Option<f64>,
        max: Option<f64>,
    },
    /// Text: one of `choices` when they are given, any text otherwise; its length in characters
    /// within its bounds where it has them (a `char`'s are 1 and 1); `format` the JSON Schema word
    /// for what it spells where its type says one (`ip` for an IP address, `uuid`).
    Text {
        choices: Vec<String>,
        min_length: Option<u64>,
        max_length: Option<u64>,
        format: Option<String>,
    },
    /// A table of named fields.
    Table(Table),
    /// A list (a TOML array, or an array of tables) of one kind, its count within its bounds where
    /// it has them (a fixed array's are equal), `unique` when no two items may be equal (a set).
    List {
        item: Box<Kind>,
        min_items: Option<u64>,
        max_items: Option<u64>,
        unique: bool,
    },
    /// A table whose keys are the file's own, each holding one kind.
    Map {
        value: Box<Kind>,
    },
    /// One of several kinds, told apart by the value's own shape.
    OneOf {
        options: Vec<Kind>,
    },
    /// Any value: the types say nothing of it.
    Any,
}

impl Description {
    /// The field at a path of keys from the top table (`["framing", "max_frame"]`), through tables
    /// and through a list's or a map's tables.
    pub fn field(&self, path: &[&str]) -> Option<&Field> {
        let (last, through) = path.split_last()?;
        let mut table = &self.body;
        for key in through {
            let field = table.fields.iter().find(|f| f.key == *key)?;
            table = field.kind.table()?;
        }
        table.fields.iter().find(|f| f.key == *last)
    }
}

impl Kind {
    /// The table this kind holds: itself, a list's item or a map's value when that is a table.
    pub fn table(&self) -> Option<&Table> {
        match self {
            Kind::Table(t) => Some(t),
            Kind::List { item, .. } => item.table(),
            Kind::Map { value } => value.table(),
            _ => None,
        }
    }
}

//! A format's description generated from its reader's own types, and its file (feature `net`;
//! the model is `crate::form`).
//!
//! The reader's types derive `schemars::JsonSchema` beside `Deserialize`, which reads the same
//! serde attributes the reader does (`deny_unknown_fields`, `default`, `rename_all`); the owner
//! states beside them what serde cannot say: a range (`#[schemars(range(min = 1, max = 8))]`) and
//! a default the reader applies in code to a field that may be absent
//! (`#[schemars(extend("default" = 65536))]`). A field's doc comment is its text.
//!
//! [`of`] turns that schema into a [`Description`], with the suite's stamp in it, and
//! refuses by name what a form could not show truly: a field without a text; a field neither
//! required nor nullable with no default (schemars drops a default whose type has no
//! `Serialize`, so its loss is caught here); a schema word the description does not read (it
//! reads a fixed list, so nothing the types say of a value is dropped on the way); a choice beside
//! a table's own keys (a flattened enum); a type that holds itself; a top that is not one table; a
//! top table without `format` and `version`. [`write_file`] and [`check_file`] keep the
//! description as a file the owner's test regenerates and compares, so a reader and its form
//! cannot part.

use std::cell::RefCell;
use std::path::Path;

use schemars::JsonSchema;
use serde_json::{Map, Value};

use crate::form::{Description, FORM, Field, Kind, Table};

/// Why a reader's types could not be described. `at` is the field's path of keys, dotted (`.`
/// for the file itself).
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum Error {
    #[error("{at}: no text; give the field, or its type, a doc comment")]
    NoText { at: String },
    #[error(
        "{at}: it may be left out, but no default is written: schemars writes none when the \
         field's type lacks `Serialize` or its `skip_serializing_if` skips the default; derive \
         `Serialize`, or state the default beside the field"
    )]
    NoDefault { at: String },
    #[error("{at}: {what} has no kind in a description")]
    NotDescribable { at: String, what: String },
    #[error("{at}: the default {value} is no TOML value")]
    BadDefault { at: String, value: String },
    #[error("{at}: `{reference}` is not defined in the schema")]
    BadReference { at: String, reference: String },
    #[error(
        "the top table has no required `{0}`: a file of the suite states its format and version"
    )]
    NoStamp(&'static str),
    #[error(
        "{at}: its default is written as null, which its kind does not take (a float's NaN or \
         infinity, which JSON cannot write), so a form could not show it"
    )]
    NullDefault { at: String },
}

/// Why a description file could not be written or does not hold what its types give.
#[derive(Debug, thiserror::Error)]
pub enum FileError {
    #[error("{path}: {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },
    #[error("the description cannot be written as JSON: {0}")]
    Json(String),
    #[error(
        "{path} is not what its reader's types give: line {line} reads {found:?} where the types \
         give {want:?}; write it again from the types"
    )]
    Drift {
        path: String,
        line: usize,
        found: String,
        want: String,
    },
}

/// The description of a format whose top table is read by `T`, at `version`. `T` derives
/// `schemars::JsonSchema` and its doc comment is the format's text.
pub fn of<T: JsonSchema>(format: &str, version: u32) -> Result<Description, Error> {
    let schema = schemars::schema_for!(T);
    let top = schema
        .as_value()
        .as_object()
        .ok_or_else(|| not_describable(".", "a schema that is not an object"))?;
    let reader = Reader {
        top,
        defs: top.get("$defs").and_then(Value::as_object),
        expanding: RefCell::new(vec!["#".to_string()]),
    };
    // The top's title is the type's own name unless a heading of its doc comment took its place.
    let name = T::schema_name();
    let heading = top
        .get("title")
        .and_then(Value::as_str)
        .filter(|t| *t != name);
    let text =
        joined(heading, top.get("description").and_then(Value::as_str)).ok_or(Error::NoText {
            at: ".".to_string(),
        })?;
    for word in ["$ref", "anyOf", "oneOf", "enum", "const"] {
        if top.contains_key(word) {
            return Err(not_describable(
                ".",
                &format!("a top that is not one table (`{word}`)"),
            ));
        }
    }
    if top.get("type").and_then(Value::as_str) != Some("object") {
        return Err(not_describable(".", "a top that is not one table"));
    }
    only(top, ".", &[TOP, PLAIN, words_of("object")])?;
    let mut body = reader.table(top, "")?;
    stamp(&mut body, format, version)?;
    Ok(Description {
        form: FORM,
        format: format.to_string(),
        version,
        text,
        body,
    })
}

/// A description as its file holds it: JSON, two spaces deep, one line feed at the end.
pub fn text(description: &Description) -> Result<String, FileError> {
    serde_json::to_string_pretty(description)
        .map(|t| t + "\n")
        .map_err(|e| FileError::Json(e.to_string()))
}

/// Write a description's file.
pub fn write_file(path: &Path, description: &Description) -> Result<(), FileError> {
    let text = text(description)?;
    std::fs::write(path, text).map_err(|source| FileError::Io {
        path: path.display().to_string(),
        source,
    })
}

/// Check that a description's file holds what the types give, byte for byte; the first line that
/// differs is named.
pub fn check_file(path: &Path, description: &Description) -> Result<(), FileError> {
    let want = text(description)?;
    let found = std::fs::read_to_string(path).map_err(|source| FileError::Io {
        path: path.display().to_string(),
        source,
    })?;
    if found == want {
        return Ok(());
    }
    let mut found_lines = found.split('\n');
    let mut want_lines = want.split('\n');
    let mut line = 1;
    loop {
        let (f, w) = (found_lines.next(), want_lines.next());
        if f != w {
            return Err(FileError::Drift {
                path: path.display().to_string(),
                line,
                found: f.unwrap_or("(the end of the file)").to_string(),
                want: w.unwrap_or("(the end of the file)").to_string(),
            });
        }
        line += 1;
    }
}

fn not_describable(at: &str, what: &str) -> Error {
    Error::NotDescribable {
        at: at.to_string(),
        what: what.to_string(),
    }
}

/// The top table's `format` and `version`, fixed to the stamp.
fn stamp(body: &mut Table, format: &str, version: u32) -> Result<(), Error> {
    for (key, kind, default, text) in [
        (
            "format",
            Kind::Text {
                choices: vec![format.to_string()],
                min_length: None,
                max_length: None,
                format: None,
            },
            toml::Value::String(format.to_string()),
            "The format's name, which the header reader checks before the body is read.",
        ),
        (
            "version",
            Kind::Integer {
                min: Some(i64::from(version)),
                max: Some(i64::from(version)),
            },
            toml::Value::Integer(i64::from(version)),
            "The format's version, which the header reader checks before the body is read.",
        ),
    ] {
        let field = body
            .fields
            .iter_mut()
            .find(|f| f.key == key && f.required)
            .ok_or(Error::NoStamp(key))?;
        field.kind = kind;
        field.default = Some(default);
        field.text = text.to_string();
    }
    Ok(())
}

/// The schema words every value may carry beside its kind: its text, its default, its type and
/// the choices it is among.
const PLAIN: &[&str] = &["description", "title", "default", "type", "enum", "const"];

/// Beside a `$ref`, the words that say nothing of what it holds.
const BESIDE_REF: &[&str] = &["$ref", "description", "title", "default"];

/// Beside `anyOf` or `oneOf`.
const BESIDE_CHOICE: &[&str] = &["anyOf", "oneOf", "description", "title", "default"];

/// The top's own words.
const TOP: &[&str] = &["$schema", "$defs"];

/// The words a description reads of a value of one JSON type.
fn words_of(json_type: &str) -> &'static [&'static str] {
    match json_type {
        "integer" | "number" => &["format", "minimum", "maximum"],
        "string" => &["format", "minLength", "maxLength"],
        "array" => &["items", "minItems", "maxItems", "uniqueItems"],
        "object" => &["properties", "required", "additionalProperties"],
        _ => &[],
    }
}

/// Refuse, by name, the first word of `schema` that none of `read` holds: the description says
/// nothing of a word it does not read, so a form would show the value as freer than it is.
fn only(schema: &Map<String, Value>, at: &str, read: &[&[&str]]) -> Result<(), Error> {
    match schema
        .keys()
        .find(|word| !read.iter().any(|words| words.contains(&word.as_str())))
    {
        Some(word) => Err(not_describable(at, &format!("`{word}`"))),
        None => Ok(()),
    }
}

/// A path as an error names it: `.` for the file itself.
fn place(at: &str) -> &str {
    if at.is_empty() { "." } else { at }
}

/// A doc comment's text as a description keeps it: a heading (schemars' `title`) before its body,
/// each paragraph's lines joined, the paragraphs kept apart by a blank line.
fn joined(heading: Option<&str>, body: Option<&str>) -> Option<String> {
    let mut paragraphs = Vec::new();
    for text in [heading, body].into_iter().flatten() {
        paragraphs.extend(paragraphs_of(text));
    }
    if paragraphs.is_empty() {
        return None;
    }
    Some(paragraphs.join("\n\n"))
}

/// A doc comment's paragraphs as rustdoc shows them: a line blank but for spaces ends one, and a
/// block comment's decoration (every line that is not blank starting with `*`) is taken off.
fn paragraphs_of(text: &str) -> Vec<String> {
    let raw: Vec<&str> = text.lines().collect();
    // A block comment's decoration, as rustc takes it off, in the block comment's usual shape: its
    // opening line bare, so every line starts with a `*`, each after the first indented before it.
    // Schemars keeps a block comment's lines as written (the whole text trimmed), and takes one
    // space off each `///` line, so a `///` list's `* ` items start at the line's start and are
    // kept. A block comment with text on its opening line is the same text as a `///` comment
    // whose later lines are indented before a `*`, and is read as the `///` one: its decoration
    // stays (a limit of the clause).
    let decorated = |l: &&str| {
        let t = l.trim_start();
        t.starts_with('*') && t.len() < l.len()
    };
    let block = raw.len() > 1 && raw[0].starts_with('*') && raw[1..].iter().all(decorated);
    let mut lines: Vec<&str> = raw
        .iter()
        .map(|l| {
            let t = l.trim();
            match t.strip_prefix('*') {
                Some(rest) if block => rest.trim(),
                _ => t,
            }
        })
        .collect();
    // A block comment's heading, which schemars does not see behind the decoration: its own
    // paragraph, as a `///` comment's heading is.
    if let Some(at) = lines.iter().position(|l| !l.is_empty()).filter(|_| block) {
        let unmarked = lines[at].trim_start_matches('#');
        if unmarked.len() < lines[at].len() && unmarked.starts_with(' ') {
            lines[at] = unmarked.trim();
            lines.insert(at + 1, "");
        }
    }
    let mut paragraphs = Vec::new();
    let mut words: Vec<&str> = Vec::new();
    for line in lines.into_iter().chain([""]) {
        if line.is_empty() {
            if !words.is_empty() {
                paragraphs.push(words.join(" "));
                words.clear();
            }
        } else {
            words.extend(line.split_whitespace());
        }
    }
    paragraphs
}

/// Whether a field's own schema, not the type it refers to, takes none: a null among its types or
/// among its choice's options, or nothing said of its value (any value, none among it).
fn takes_none(property: &Map<String, Value>) -> bool {
    let null = Value::String("null".to_string());
    let says_nothing = !["$ref", "type", "anyOf", "oneOf", "enum", "const"]
        .iter()
        .any(|word| property.contains_key(*word));
    let null_type = match property.get("type") {
        Some(Value::Array(types)) => types.contains(&null),
        Some(t) => *t == null,
        None => false,
    };
    let null_option = ["anyOf", "oneOf"]
        .iter()
        .filter_map(|word| property.get(*word).and_then(Value::as_array))
        .flatten()
        .any(|option| option.get("type") == Some(&null));
    says_nothing || null_type || null_option
}

/// The text of a schema object: its own, or the one of the type it refers to.
fn text_of(object: &Map<String, Value>, referred: Option<&Map<String, Value>>) -> Option<String> {
    let own = |o: &Map<String, Value>| {
        joined(
            o.get("title").and_then(Value::as_str),
            o.get("description").and_then(Value::as_str),
        )
    };
    own(object).or_else(|| referred.and_then(own))
}

struct Reader<'a> {
    /// The whole schema: `#` refers to it.
    top: &'a Map<String, Value>,
    defs: Option<&'a Map<String, Value>>,
    /// The references being followed, outermost first: one met again is a type that holds itself.
    expanding: RefCell<Vec<String>>,
}

impl<'a> Reader<'a> {
    /// The definition a reference names: `#` (the top) or `#/$defs/<name>`.
    fn definition(&self, reference: &str, at: &str) -> Result<&'a Map<String, Value>, Error> {
        if reference == "#" {
            return Ok(self.top);
        }
        reference
            .strip_prefix("#/$defs/")
            .and_then(|name| self.defs.and_then(|d| d.get(name)))
            .and_then(Value::as_object)
            .ok_or_else(|| Error::BadReference {
                at: place(at).to_string(),
                reference: reference.to_string(),
            })
    }

    /// The definition a schema's `$ref` names, if it has one.
    fn referred(
        &self,
        object: &Map<String, Value>,
        at: &str,
    ) -> Result<Option<&'a Map<String, Value>>, Error> {
        match object.get("$ref") {
            None => Ok(None),
            Some(reference) => {
                let reference = reference
                    .as_str()
                    .ok_or_else(|| not_describable(place(at), "a `$ref` that is not text"))?;
                self.definition(reference, at).map(Some)
            }
        }
    }

    /// A table: its properties as fields, in key order.
    fn table(&self, object: &Map<String, Value>, at: &str) -> Result<Table, Error> {
        let closed = match object.get("additionalProperties") {
            None | Some(Value::Bool(true)) => false,
            Some(Value::Bool(false)) => true,
            Some(Value::Object(o)) if o.is_empty() => false,
            Some(_) => {
                return Err(not_describable(
                    place(at),
                    "`additionalProperties` holding a kind of its own beside the table's fields",
                ));
            }
        };
        let required: Vec<&str> = object
            .get("required")
            .and_then(Value::as_array)
            .map(|r| r.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let mut fields = Vec::new();
        if let Some(properties) = object.get("properties").and_then(Value::as_object) {
            for (key, property) in properties {
                let here = if at.is_empty() {
                    key.clone()
                } else {
                    format!("{at}.{key}")
                };
                // `true` is schemars' schema of a value it knows nothing of: any value.
                let any = Map::new();
                let property = match property {
                    Value::Bool(true) => &any,
                    other => other.as_object().ok_or_else(|| {
                        not_describable(&here, "a field whose schema is not an object")
                    })?,
                };
                fields.push(self.field(key, property, required.contains(&key.as_str()), &here)?);
            }
        }
        Ok(Table { fields, closed })
    }

    fn field(
        &self,
        key: &str,
        property: &Map<String, Value>,
        required: bool,
        at: &str,
    ) -> Result<Field, Error> {
        let referred = self.referred(property, at)?;
        // The stamp's two keys take core's own text (see `stamp`), so a reader need not write one.
        let stamp_key = matches!(at, "format" | "version");
        let text = match text_of(property, referred) {
            Some(text) => text,
            None if stamp_key => String::new(),
            None => return Err(Error::NoText { at: at.to_string() }),
        };
        let (kind, nullable) = self.kind(property, at)?;
        let default = match property.get("default") {
            // Written as null: none, where the field takes none (an `Option`, any value, a type that
            // takes null through its reference); on another kind, a value JSON cannot write.
            Some(Value::Null) if nullable || kind == Kind::Any => None,
            Some(Value::Null) => return Err(Error::NullDefault { at: at.to_string() }),
            Some(value) => to_toml(value, at)?,
            // None written: a field that may be left out says so in its own schema; otherwise
            // schemars dropped its default (its type lacks `Serialize`).
            None if !required && !takes_none(property) => {
                return Err(Error::NoDefault { at: at.to_string() });
            }
            None => None,
        };
        Ok(Field {
            key: key.to_string(),
            text,
            required,
            default,
            kind,
        })
    }

    /// What a schema holds, and whether it also takes null (an `Option`).
    fn kind(&self, schema: &Map<String, Value>, at: &str) -> Result<(Kind, bool), Error> {
        if let Some(reference) = schema.get("$ref") {
            only(schema, place(at), &[BESIDE_REF])?;
            let reference = reference
                .as_str()
                .ok_or_else(|| not_describable(place(at), "a `$ref` that is not text"))?;
            if self.expanding.borrow().iter().any(|r| r == reference) {
                return Err(not_describable(
                    place(at),
                    &format!("a type that holds itself (`{reference}`)"),
                ));
            }
            let def = self.definition(reference, at)?;
            self.expanding.borrow_mut().push(reference.to_string());
            let kind = self.kind(def, at);
            self.expanding.borrow_mut().pop();
            return kind;
        }
        if let Some(choice) = ["anyOf", "oneOf"]
            .into_iter()
            .find(|w| schema.contains_key(*w))
        {
            if let Some(beside) = schema.keys().find(|w| {
                !BESIDE_CHOICE.contains(&w.as_str()) || (w.as_str() != choice && w.ends_with("Of"))
            }) {
                return Err(not_describable(
                    place(at),
                    &format!("`{choice}` beside `{beside}`"),
                ));
            }
            return self.options(&schema[choice], at);
        }
        let (types, nullable) = match schema.get("type") {
            None => (Vec::new(), false),
            Some(Value::String(t)) => (vec![t.as_str()], false),
            Some(Value::Array(ts)) => {
                let ts: Vec<&str> = ts.iter().filter_map(Value::as_str).collect();
                let nullable = ts.contains(&"null");
                (ts.into_iter().filter(|t| *t != "null").collect(), nullable)
            }
            Some(_) => {
                return Err(not_describable(
                    place(at),
                    "a `type` that is neither text nor a list",
                ));
            }
        };
        let one = match types.as_slice() {
            [] => None,
            [one] => Some(*one),
            _ => {
                return Err(not_describable(
                    place(at),
                    &format!("a value of several types {types:?}"),
                ));
            }
        };
        only(
            schema,
            place(at),
            &[PLAIN, one.map_or(&[] as &[&str], words_of)],
        )?;
        if let Some(words) = schema.get("enum") {
            return Ok((text_kind(schema, words_in(words, at)?), false));
        }
        if let Some(word) = schema.get("const") {
            let word = word
                .as_str()
                .ok_or_else(|| not_describable(place(at), "a constant that is not text"))?;
            return Ok((text_kind(schema, vec![word.to_string()]), false));
        }
        let Some(one) = one else {
            return Ok((Kind::Any, false));
        };
        let kind = match one {
            "boolean" => Kind::Bool,
            "integer" => {
                let (min, max) = integer_bounds(schema);
                Kind::Integer { min, max }
            }
            "number" => Kind::Float {
                min: schema.get("minimum").and_then(Value::as_f64),
                max: schema.get("maximum").and_then(Value::as_f64),
            },
            "string" => text_kind(schema, Vec::new()),
            "array" => {
                let item = match schema.get("items") {
                    Some(Value::Bool(true)) => Kind::Any,
                    Some(Value::Object(item)) => self.kind(item, &format!("{at}[]"))?.0,
                    _ => {
                        return Err(not_describable(
                            place(at),
                            "a list without one kind of item",
                        ));
                    }
                };
                Kind::List {
                    item: Box::new(item),
                    min_items: count(schema, "minItems"),
                    max_items: count(schema, "maxItems"),
                    unique: schema.get("uniqueItems") == Some(&Value::Bool(true)),
                }
            }
            "object" => match (
                schema.contains_key("properties"),
                schema.get("additionalProperties"),
            ) {
                (true, _) => Kind::Table(self.table(schema, at)?),
                // A table with no fields: closed, or open to keys its reader sets aside.
                (false, Some(Value::Bool(false))) => Kind::Table(Table {
                    fields: Vec::new(),
                    closed: true,
                }),
                (false, None) => Kind::Table(Table {
                    fields: Vec::new(),
                    closed: false,
                }),
                (false, Some(Value::Bool(true))) => Kind::Map {
                    value: Box::new(Kind::Any),
                },
                (false, Some(Value::Object(value))) => {
                    let (value, _) = self.kind(value, &format!("{at}.*"))?;
                    Kind::Map {
                        value: Box::new(value),
                    }
                }
                (false, Some(_)) => {
                    return Err(not_describable(
                        place(at),
                        "an `additionalProperties` that is no schema",
                    ));
                }
            },
            other => {
                return Err(not_describable(place(at), &format!("the type `{other}`")));
            }
        };
        Ok((kind, nullable))
    }

    /// `anyOf` or `oneOf`: a null among them makes the field nullable; words alone are a text's
    /// choices; anything else is one of several kinds.
    fn options(&self, options: &Value, at: &str) -> Result<(Kind, bool), Error> {
        let options = options
            .as_array()
            .ok_or_else(|| not_describable(place(at), "a choice that is not a list"))?;
        let mut nullable = false;
        let mut kinds = Vec::new();
        // `true` is schemars' schema of a value it knows nothing of: any value.
        let any = Map::new();
        for option in options {
            let option = match option {
                Value::Bool(true) => &any,
                other => other
                    .as_object()
                    .ok_or_else(|| not_describable(place(at), "a choice that is not an object"))?,
            };
            if option.get("type") == Some(&Value::String("null".to_string())) {
                nullable = true;
                continue;
            }
            let (kind, also_null) = self.kind(option, at)?;
            nullable |= also_null;
            kinds.push(kind);
        }
        let bare_words = |k: &Kind| {
            matches!(k, Kind::Text { choices, min_length: None, max_length: None, format: None }
                if !choices.is_empty())
        };
        let all_words = !kinds.is_empty() && kinds.iter().all(bare_words);
        let kind = match kinds.len() {
            0 => return Err(not_describable(place(at), "a choice of null alone")),
            1 => kinds.remove(0),
            _ if all_words => text_words(
                kinds
                    .into_iter()
                    .flat_map(|k| match k {
                        Kind::Text { choices, .. } => choices,
                        _ => Vec::new(),
                    })
                    .collect(),
            ),
            _ => Kind::OneOf { options: kinds },
        };
        Ok((kind, nullable))
    }
}

/// Text among `choices` (any text when there are none), with the length and format its schema
/// states.
fn text_kind(schema: &Map<String, Value>, choices: Vec<String>) -> Kind {
    Kind::Text {
        choices,
        min_length: count(schema, "minLength"),
        max_length: count(schema, "maxLength"),
        format: schema
            .get("format")
            .and_then(Value::as_str)
            .map(str::to_string),
    }
}

fn text_words(choices: Vec<String>) -> Kind {
    Kind::Text {
        choices,
        min_length: None,
        max_length: None,
        format: None,
    }
}

fn count(schema: &Map<String, Value>, word: &str) -> Option<u64> {
    schema.get(word).and_then(Value::as_u64)
}

fn words_in(words: &Value, at: &str) -> Result<Vec<String>, Error> {
    words
        .as_array()
        .and_then(|w| w.iter().map(|w| w.as_str().map(str::to_string)).collect())
        .ok_or_else(|| not_describable(place(at), "a list of values that are not all text"))
}

/// An integer's bounds: its Rust type's (schemars' `format`) narrowed by any stated range, a
/// fractional bound taken inward (1.5 to 9.5 is 2 to 9). TOML's own bound is i64, so a type
/// reaching past it has no bound there.
fn integer_bounds(schema: &Map<String, Value>) -> (Option<i64>, Option<i64>) {
    let (mut min, mut max) = match schema.get("format").and_then(Value::as_str) {
        Some("int8") => (Some(i64::from(i8::MIN)), Some(i64::from(i8::MAX))),
        Some("uint8") => (Some(0), Some(i64::from(u8::MAX))),
        Some("int16") => (Some(i64::from(i16::MIN)), Some(i64::from(i16::MAX))),
        Some("uint16") => (Some(0), Some(i64::from(u16::MAX))),
        Some("int32") => (Some(i64::from(i32::MIN)), Some(i64::from(i32::MAX))),
        Some("uint32") => (Some(0), Some(i64::from(u32::MAX))),
        Some("uint64" | "uint" | "uint128") => (Some(0), None),
        _ => (None, None),
    };
    if let Some(m) = schema.get("minimum").and_then(|v| bound(v, f64::ceil)) {
        min = Some(min.map_or(m, |old| old.max(m)));
    }
    if let Some(m) = schema.get("maximum").and_then(|v| bound(v, f64::floor)) {
        max = Some(max.map_or(m, |old| old.min(m)));
    }
    (min, max)
}

/// A stated bound as an integer: past i64 it is TOML's own end; a fraction is `inward`'s.
fn bound(value: &Value, inward: fn(f64) -> f64) -> Option<i64> {
    if let Some(i) = value.as_i64() {
        return Some(i);
    }
    if value.is_u64() {
        return Some(i64::MAX);
    }
    value
        .as_f64()
        .map(|f| inward(f).clamp(i64::MIN as f64, i64::MAX as f64) as i64)
}

/// A default as TOML has it; null is "none", and a null inside a table is a key left out.
fn to_toml(value: &Value, at: &str) -> Result<Option<toml::Value>, Error> {
    let bad = || Error::BadDefault {
        at: at.to_string(),
        value: value.to_string(),
    };
    Ok(Some(match value {
        Value::Null => return Ok(None),
        Value::Bool(b) => toml::Value::Boolean(*b),
        Value::Number(n) => match (n.as_i64(), n.as_f64()) {
            (Some(i), _) => toml::Value::Integer(i),
            (None, Some(_)) if n.is_u64() => return Err(bad()),
            (None, Some(f)) => toml::Value::Float(f),
            (None, None) => return Err(bad()),
        },
        Value::String(s) => toml::Value::String(s.clone()),
        Value::Array(items) => toml::Value::Array(
            items
                .iter()
                .map(|i| to_toml(i, at)?.ok_or_else(bad))
                .collect::<Result<_, _>>()?,
        ),
        Value::Object(fields) => toml::Value::Table(
            fields
                .iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| Ok((k.clone(), to_toml(v, at)?.ok_or_else(bad)?)))
                .collect::<Result<_, Error>>()?,
        ),
    }))
}

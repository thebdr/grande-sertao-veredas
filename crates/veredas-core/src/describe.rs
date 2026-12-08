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
//! `Serialize`, so its loss is caught here); a construct the description has no kind for; a top
//! table without `format` and `version`. [`write_file`] and [`check_file`] keep the description
//! as a file the owner's test regenerates and compares, so a reader and its form cannot part.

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
        "{at}: neither required nor nullable, and no default: derive `Serialize` on its type so \
         the default shows, or state it beside the field"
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
    let root = schema.as_value();
    let defs = root.get("$defs").and_then(Value::as_object);
    let reader = Reader { defs };
    let top = root
        .as_object()
        .ok_or_else(|| not_describable(".", "a schema that is not an object"))?;
    let text = text_of(top, None).ok_or(Error::NoText {
        at: ".".to_string(),
    })?;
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

/// The text of a schema object: its own description, or the one it refers to; a doc comment's
/// lines joined into its paragraphs, the paragraphs kept apart by a blank line.
fn text_of(object: &Map<String, Value>, referred: Option<&Map<String, Value>>) -> Option<String> {
    let raw = object
        .get("description")
        .or_else(|| referred.and_then(|r| r.get("description")))
        .and_then(Value::as_str)?;
    let paragraphs: Vec<String> = raw
        .split("\n\n")
        .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|p| !p.is_empty())
        .collect();
    Some(paragraphs.join("\n\n"))
}

struct Reader<'a> {
    defs: Option<&'a Map<String, Value>>,
}

impl<'a> Reader<'a> {
    /// The definition a `$ref` names.
    fn referred(
        &self,
        object: &Map<String, Value>,
        at: &str,
    ) -> Result<Option<&'a Map<String, Value>>, Error> {
        let Some(reference) = object.get("$ref") else {
            return Ok(None);
        };
        let reference = reference
            .as_str()
            .ok_or_else(|| not_describable(at, "a `$ref` that is not text"))?;
        let bad = || Error::BadReference {
            at: at.to_string(),
            reference: reference.to_string(),
        };
        let name = reference.strip_prefix("#/$defs/").ok_or_else(bad)?;
        self.defs
            .and_then(|d| d.get(name))
            .and_then(Value::as_object)
            .map(Some)
            .ok_or_else(bad)
    }

    /// A table: its properties as fields, in key order.
    fn table(&self, object: &Map<String, Value>, at: &str) -> Result<Table, Error> {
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
        Ok(Table {
            fields,
            closed: object.get("additionalProperties") == Some(&Value::Bool(false)),
        })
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
        let default = match property.get("default") {
            Some(value) => to_toml(value, at)?,
            None => None,
        };
        let (kind, nullable) = self.kind(property, at)?;
        if !required && !nullable && default.is_none() {
            return Err(Error::NoDefault { at: at.to_string() });
        }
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
        if let Some(def) = self.referred(schema, at)? {
            return self.kind(def, at);
        }
        for word in [
            "allOf",
            "not",
            "if",
            "then",
            "else",
            "prefixItems",
            "patternProperties",
        ] {
            if schema.contains_key(word) {
                return Err(not_describable(at, &format!("`{word}`")));
            }
        }
        if let Some(options) = schema.get("anyOf").or_else(|| schema.get("oneOf")) {
            return self.options(options, at);
        }
        if let Some(words) = schema.get("enum") {
            return Ok((
                Kind::Text {
                    choices: words_of(words, at)?,
                },
                false,
            ));
        }
        if let Some(word) = schema.get("const") {
            let word = word
                .as_str()
                .ok_or_else(|| not_describable(at, "a constant that is not text"))?;
            return Ok((
                Kind::Text {
                    choices: vec![word.to_string()],
                },
                false,
            ));
        }
        let (types, nullable) = match schema.get("type") {
            None => return Ok((Kind::Any, false)),
            Some(Value::String(t)) => (vec![t.as_str()], false),
            Some(Value::Array(ts)) => {
                let ts: Vec<&str> = ts.iter().filter_map(Value::as_str).collect();
                let nullable = ts.contains(&"null");
                (ts.into_iter().filter(|t| *t != "null").collect(), nullable)
            }
            Some(_) => {
                return Err(not_describable(
                    at,
                    "a `type` that is neither text nor a list",
                ));
            }
        };
        let [one] = types.as_slice() else {
            return Err(not_describable(
                at,
                &format!("a value of several types {types:?}"),
            ));
        };
        let kind = match *one {
            "boolean" => Kind::Bool,
            "integer" => {
                let (min, max) = integer_bounds(schema);
                Kind::Integer { min, max }
            }
            "number" => Kind::Float {
                min: schema.get("minimum").and_then(Value::as_f64),
                max: schema.get("maximum").and_then(Value::as_f64),
            },
            "string" => Kind::Text {
                choices: Vec::new(),
            },
            "array" => {
                let item = schema
                    .get("items")
                    .and_then(Value::as_object)
                    .ok_or_else(|| not_describable(at, "a list without one kind of item"))?;
                let (item, _) = self.kind(item, &format!("{at}[]"))?;
                Kind::List {
                    item: Box::new(item),
                }
            }
            "object" => {
                if schema.contains_key("properties") {
                    Kind::Table(self.table(schema, at)?)
                } else {
                    match schema.get("additionalProperties") {
                        Some(Value::Object(value)) => {
                            let (value, _) = self.kind(value, &format!("{at}.*"))?;
                            Kind::Map {
                                value: Box::new(value),
                            }
                        }
                        _ => Kind::Map {
                            value: Box::new(Kind::Any),
                        },
                    }
                }
            }
            other => return Err(not_describable(at, &format!("the type `{other}`"))),
        };
        Ok((kind, nullable))
    }

    /// `anyOf` or `oneOf`: a null among them makes the field nullable; words alone are a text's
    /// choices; anything else is one of several kinds.
    fn options(&self, options: &Value, at: &str) -> Result<(Kind, bool), Error> {
        let options = options
            .as_array()
            .ok_or_else(|| not_describable(at, "a choice that is not a list"))?;
        let mut nullable = false;
        let mut kinds = Vec::new();
        for option in options {
            let option = option
                .as_object()
                .ok_or_else(|| not_describable(at, "a choice that is not an object"))?;
            if option.get("type") == Some(&Value::String("null".to_string())) {
                nullable = true;
                continue;
            }
            let (kind, also_null) = self.kind(option, at)?;
            nullable |= also_null;
            kinds.push(kind);
        }
        let all_words = !kinds.is_empty()
            && kinds
                .iter()
                .all(|k| matches!(k, Kind::Text { choices } if !choices.is_empty()));
        let kind = match kinds.len() {
            0 => return Err(not_describable(at, "a choice of null alone")),
            1 => kinds.remove(0),
            _ if all_words => Kind::Text {
                choices: kinds
                    .into_iter()
                    .flat_map(|k| match k {
                        Kind::Text { choices } => choices,
                        _ => Vec::new(),
                    })
                    .collect(),
            },
            _ => Kind::OneOf { options: kinds },
        };
        Ok((kind, nullable))
    }
}

fn words_of(words: &Value, at: &str) -> Result<Vec<String>, Error> {
    words
        .as_array()
        .and_then(|w| w.iter().map(|w| w.as_str().map(str::to_string)).collect())
        .ok_or_else(|| not_describable(at, "a list of values that are not all text"))
}

/// An integer's bounds: its Rust type's (schemars' `format`) narrowed by any stated range. TOML's
/// own bound is i64, so a type reaching past it has no bound there.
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
    if let Some(m) = schema.get("minimum").and_then(bound) {
        min = Some(min.map_or(m, |old| old.max(m)));
    }
    if let Some(m) = schema.get("maximum").and_then(bound) {
        max = Some(max.map_or(m, |old| old.min(m)));
    }
    (min, max)
}

fn bound(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_u64().map(|_| i64::MAX))
        .or_else(|| {
            value
                .as_f64()
                .map(|f| f.clamp(i64::MIN as f64, i64::MAX as f64) as i64)
        })
}

/// A default as TOML has it; null is "none".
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
                .map(|(k, v)| Ok((k.clone(), to_toml(v, at)?.ok_or_else(bad)?)))
                .collect::<Result<_, Error>>()?,
        ),
    }))
}

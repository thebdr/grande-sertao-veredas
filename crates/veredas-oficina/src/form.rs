//! The form shaped by a format's description (C-258): what the form shows of a TOML file whose
//! stamp names a format and version the build embedded a description of (core's model,
//! `veredas_core::form`, from `schemas/`): the file's own values in the file's order, each with
//! what the description says of it, then each key a table allows and the file lacks, and marks
//! where the file says what its reader would refuse or set aside. A file of a format or version
//! with no description keeps the form of its values alone (C-253). The model alone, with no Qt.

use std::collections::HashMap;
use std::sync::OnceLock;

use veredas_core::form::{Description, Field as Described, Kind as Shape, Table};

use crate::document::{Document, Field, Kind, KeyPath, Scalar, Segment, TableAt, Written};

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/descriptions.rs"));
}

/// Every description file the build embedded: its name (`<format>.v<n>.json`) and its text.
pub fn embedded_files() -> &'static [(&'static str, &'static str)] {
    embedded::EMBEDDED
}

/// Every embedded description, read into core's model; one that does not read is left out, and
/// the model's test refuses it.
pub fn descriptions() -> &'static [Description] {
    static READ: OnceLock<Vec<Description>> = OnceLock::new();
    READ.get_or_init(|| embedded::EMBEDDED.iter().filter_map(|(_, text)| serde_json::from_str(text).ok()).collect())
}

/// Which description shapes a document's form.
#[derive(Clone, Debug, PartialEq)]
pub enum Which {
    /// The file's stamp names a format and version described.
    Described(&'static Description),
    /// Its format is described, at other versions only.
    OtherVersion { format: String, version: u32, known: Vec<u32> },
    /// Its format has no description.
    Undescribed { format: String, version: u32 },
    /// No stamp to name one (not TOML, not stamped, or not parsing).
    Unstamped,
}

impl Which {
    pub fn of(doc: &Document) -> Which {
        if !doc.is_toml() {
            return Which::Unstamped;
        }
        // The stamp of the text the form shows (the last that parsed, while the text does not).
        let Some(stamp) = doc.form_stamp() else { return Which::Unstamped };
        let all = descriptions();
        if let Some(d) = all.iter().find(|d| d.format == stamp.format && d.version == stamp.version) {
            return Which::Described(d);
        }
        let mut known: Vec<u32> = all.iter().filter(|d| d.format == stamp.format).map(|d| d.version).collect();
        known.sort_unstable();
        if known.is_empty() {
            Which::Undescribed { format: stamp.format, version: stamp.version }
        } else {
            Which::OtherVersion { format: stamp.format, version: stamp.version, known }
        }
    }

    /// What the form says of its shape: which description it takes, or which it lacks.
    pub fn line(&self) -> String {
        match self {
            Which::Described(d) => format!("{} {}, as its reader describes it", d.format, d.version),
            Which::OtherVersion { format, version, known } => {
                let known: Vec<String> = known.iter().map(u32::to_string).collect();
                let versions = if known.len() == 1 { format!("version {}", known[0]) } else { format!("versions {}", known.join(", ")) };
                format!("{format} {version}: this Oficina knows {versions}; the form of the file's values")
            }
            Which::Undescribed { format, version } => format!("no description of {format} {version}: the form of the file's values"),
            Which::Unstamped => String::new(),
        }
    }
}

/// One row of the form: a value the file holds, or a key a table allows and the file lacks.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub path: KeyPath,
    /// The file's own value; none for a key the file lacks.
    pub field: Option<Field>,
    /// What the description says it is; empty where none says.
    pub text: String,
    /// The description requires it.
    pub required: bool,
    /// What the reader takes there, in words (`an integer from 1 to 8`); empty where none says.
    pub takes: String,
    /// The words it takes, offered as a choice.
    pub choices: Vec<String>,
    /// The reader's default, as TOML writes it.
    pub default: Option<String>,
    /// Why the reader would refuse it or set it aside, or why a missing required key matters.
    pub marks: Vec<String>,
    /// For a key the file lacks: the table it goes in and the kind it is filled as, or why the
    /// form does not add it.
    pub fill: Option<Result<(KeyPath, Kind), String>>,
    /// Where the row stands among the others: its value's place in the text, or its table's end.
    at: (usize, usize),
}

impl Row {
    pub fn missing(&self) -> bool {
        self.field.is_none()
    }
}

/// Where a path stands in a description.
enum Spot<'d> {
    /// A value of this kind, named by this field (or by the list or map whose item it is).
    Value { field: &'d Described, kind: &'d Shape },
    /// A key a table does not name.
    Unknown { closed: bool },
    /// Under a kind that holds nothing by that name (a key under a list, an index under a table).
    Astray,
    /// Under `Any`: the types say nothing of it.
    Free,
}

/// The kind an index of a list holds: a list's item, or the first list among several kinds.
fn item_of(kind: &Shape) -> Option<&Shape> {
    match kind {
        Shape::List { item, .. } => Some(item),
        Shape::OneOf { options } => options.iter().find_map(item_of),
        _ => None,
    }
}

fn tables_of(options: &[Shape]) -> impl Iterator<Item = &Table> {
    options.iter().filter_map(|o| if let Shape::Table(t) = o { Some(t) } else { None })
}

/// A description read against one file: the file's tables' keys and its scalars, so a table
/// written as one of several tables is the one it is, for its rows and its missing keys alike.
struct Shaper<'d> {
    top: &'d Table,
    keys: HashMap<KeyPath, Vec<String>>,
    values: HashMap<KeyPath, Scalar>,
}

impl<'d> Shaper<'d> {
    fn new(top: &'d Table, doc: &Document) -> Shaper<'d> {
        let keys = doc.tables().into_iter().map(|t| (t.path, t.keys)).collect();
        let values = doc.fields().into_iter().map(|f| (f.path, f.value)).collect();
        Shaper { top, keys, values }
    }

    /// Of several tables, the one the file's table at `at` is: the one whose tag (a key of one
    /// word) the file writes with that word, not one whose tag it writes otherwise; then the one
    /// naming the most of the file's keys and the fewest it does not name; the first among equals.
    fn choose(&self, at: &[Segment], options: &'d [Shape]) -> Option<&'d Table> {
        let at = KeyPath(at.to_vec());
        let keys = self.keys.get(&at).map(Vec::as_slice).unwrap_or(&[]);
        let score = |t: &Table| {
            let mut tag = 0i64;
            for f in &t.fields {
                if let Shape::Text { choices, .. } = &f.kind
                    && choices.len() == 1
                {
                    let mut p = at.clone();
                    p.0.push(Segment::Key(f.key.clone()));
                    match self.values.get(&p) {
                        Some(Scalar::String(s)) if s == &choices[0] => tag += 1,
                        Some(_) => tag -= 1,
                        None => {}
                    }
                }
            }
            let named = keys.iter().filter(|k| t.fields.iter().any(|f| &f.key == *k)).count() as i64;
            (tag, named - (keys.len() as i64 - named), named)
        };
        let mut best: Option<(&'d Table, (i64, i64, i64))> = None;
        for t in tables_of(options) {
            let s = score(t);
            if best.as_ref().is_none_or(|(_, b)| s > *b) {
                best = Some((t, s));
            }
        }
        best.map(|(t, _)| t)
    }

    /// The table a kind holds for the file's table at `at`.
    fn table_of(&self, kind: &'d Shape, at: &[Segment]) -> Option<&'d Table> {
        match kind {
            Shape::Table(t) => Some(t),
            Shape::OneOf { options } => self.choose(at, options),
            _ => None,
        }
    }

    /// Walk `path` down the description from its top table.
    fn spot(&self, path: &[Segment]) -> Spot<'d> {
        let mut here: Option<(&'d Described, &'d Shape)> = None;
        for (i, seg) in path.iter().enumerate() {
            match seg {
                Segment::Key(k) => {
                    // Under a map, any key is the map's value.
                    if let Some((f, Shape::Map { value })) = here {
                        here = Some((f, value));
                        continue;
                    }
                    if let Some((_, Shape::Any)) = here {
                        return Spot::Free;
                    }
                    let t = match here {
                        None => self.top,
                        Some((_, kind)) => match self.table_of(kind, &path[..i]) {
                            Some(t) => t,
                            None => return Spot::Astray,
                        },
                    };
                    match t.fields.iter().find(|f| &f.key == k) {
                        Some(f) => here = Some((f, &f.kind)),
                        None => return Spot::Unknown { closed: t.closed },
                    }
                }
                Segment::Index(_) => match here {
                    Some((_, Shape::Any)) => return Spot::Free,
                    Some((f, kind)) => match item_of(kind) {
                        Some(item) => here = Some((f, item)),
                        None => return Spot::Astray,
                    },
                    None => return Spot::Astray,
                },
            }
        }
        match here {
            Some((field, kind)) => Spot::Value { field, kind },
            None => Spot::Astray,
        }
    }

    /// The words a tag takes where a table of the file is one of several tables: every option's one
    /// word for `key`, in the options' order, when two or more options tag themselves by it; its
    /// reader takes any of them there, whichever option the file's table turns out to be.
    fn tag_words(&self, table: &[Segment], key: &str) -> Option<Vec<String>> {
        if table.is_empty() {
            return None;
        }
        let Spot::Value { kind: Shape::OneOf { options }, .. } = self.spot(table) else { return None };
        let words: Vec<String> = tables_of(options)
            .filter_map(|t| t.fields.iter().find(|f| f.key == key))
            .filter_map(|f| match &f.kind {
                Shape::Text { choices, .. } if choices.len() == 1 => Some(choices[0].clone()),
                _ => None,
            })
            .collect();
        (words.len() > 1).then_some(words)
    }

    /// The table a table of the file is, by its path: the description's top for the file's top.
    fn table_at(&self, path: &[Segment]) -> Option<&'d Table> {
        if path.is_empty() {
            return Some(self.top);
        }
        match self.spot(path) {
            Spot::Value { kind, .. } => self.table_of(kind, path),
            _ => None,
        }
    }
}

/// A number as the form writes a bound.
fn num(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 { format!("{}", n as i64) } else { n.to_string() }
}

fn bounds(min: Option<String>, max: Option<String>) -> String {
    match (min, max) {
        (Some(a), Some(b)) => format!(" from {a} to {b}"),
        (Some(a), None) => format!(" of {a} or more"),
        (None, Some(b)) => format!(" of {b} or less"),
        (None, None) => String::new(),
    }
}

/// What a kind takes, in words.
pub fn takes(kind: &Shape) -> String {
    match kind {
        Shape::Bool => "true or false".to_string(),
        Shape::Integer { min, max } => format!("an integer{}", bounds(min.map(|n| n.to_string()), max.map(|n| n.to_string()))),
        Shape::Float { min, max } => format!("a number{}", bounds(min.map(num), max.map(num))),
        Shape::Text { choices, min_length, max_length, format } => {
            if !choices.is_empty() {
                return format!("one of {}", choices.join(", "));
            }
            let length = match (min_length, max_length) {
                (Some(a), Some(b)) if a == b => format!(" of {a} characters"),
                (Some(a), Some(b)) => format!(" of {a} to {b} characters"),
                (Some(a), None) => format!(" of {a} characters or more"),
                (None, Some(b)) => format!(" of {b} characters or less"),
                (None, None) => String::new(),
            };
            match format {
                Some(f) => format!("a text{length} ({f})"),
                None => format!("a text{length}"),
            }
        }
        Shape::Table(_) => "a table".to_string(),
        Shape::List { item, .. } => format!("a list of {}", plural(item)),
        Shape::Map { value } => format!("a table of {}", plural(value)),
        Shape::OneOf { options } => options.iter().map(takes).collect::<Vec<_>>().join(", or "),
        Shape::Any => "any value".to_string(),
    }
}

fn plural(kind: &Shape) -> String {
    match kind {
        Shape::Bool => "true or false".to_string(),
        Shape::Integer { .. } => "integers".to_string(),
        Shape::Float { .. } => "numbers".to_string(),
        Shape::Text { .. } => "texts".to_string(),
        Shape::Table(_) => "tables".to_string(),
        _ => "values".to_string(),
    }
}

/// Why the reader would not take `value` as `kind`, if it would not.
fn refused(kind: &Shape, value: &Scalar) -> Option<String> {
    let takes = || format!("its reader takes {} here", takes(kind));
    match (kind, value) {
        (Shape::Any, _) | (Shape::Bool, Scalar::Boolean(_)) => None,
        (Shape::OneOf { options }, v) => options.iter().all(|o| refused(o, v).is_some()).then(takes),
        (Shape::Integer { min, max }, Scalar::Integer(i)) => (min.is_some_and(|m| *i < m) || max.is_some_and(|m| *i > m)).then(takes),
        // serde reads an integer as a float.
        (Shape::Float { min, max }, Scalar::Integer(i)) => {
            let f = *i as f64;
            (min.is_some_and(|m| f < m) || max.is_some_and(|m| f > m)).then(takes)
        }
        (Shape::Float { min, max }, Scalar::Float(f)) => (f.is_nan() || min.is_some_and(|m| *f < m) || max.is_some_and(|m| *f > m)).then(takes),
        (Shape::Text { choices, min_length, max_length, .. }, Scalar::String(s)) => {
            let n = s.chars().count() as u64;
            (!choices.is_empty() && !choices.contains(s) || min_length.is_some_and(|m| n < m) || max_length.is_some_and(|m| n > m)).then(takes)
        }
        // A date-time where a text is read: what serde makes of it is the reader's (a limit).
        (Shape::Text { .. }, Scalar::Datetime(_)) => None,
        _ => Some(takes()),
    }
}

/// The form kind a missing key is filled as, if it is a scalar the form writes.
fn fill_kind(kind: &Shape) -> Option<Kind> {
    match kind {
        Shape::Bool => Some(Kind::Boolean),
        Shape::Integer { .. } => Some(Kind::Integer),
        Shape::Float { .. } => Some(Kind::Float),
        Shape::Text { .. } => Some(Kind::String),
        _ => None,
    }
}

/// The form's rows for `doc`: with a description, every value with what it says and every key a
/// table lacks; without, the file's values alone (C-253's form).
pub fn rows(doc: &Document) -> Vec<Row> {
    let Which::Described(d) = Which::of(doc) else {
        return doc.fields().into_iter().enumerate().map(|(i, f)| plain(f, i)).collect();
    };
    let what = format!("{} {}", d.format, d.version);
    let shaper = Shaper::new(&d.body, doc);
    let mut rows: Vec<Row> = Vec::new();
    for (start, f) in doc.fields_placed() {
        let mut row = plain(f, 0);
        row.at = (start, 0);
        let field = row.field.as_ref().map(|f| (f.path.clone(), f.value.clone()));
        if let Some((path, value)) = field {
            match shaper.spot(&path.0) {
                Spot::Value { field, kind } => {
                    describe(&mut row, field, kind);
                    let key = match path.0.last() {
                        Some(Segment::Key(k)) => k.as_str(),
                        _ => "",
                    };
                    let tag = shaper.tag_words(&path.0[..path.0.len() - 1], key);
                    let why = match &tag {
                        Some(words) => tagged(&mut row, words, &value),
                        None => refused(kind, &value),
                    };
                    if let Some(why) = why {
                        row.marks.push(why);
                    }
                }
                Spot::Unknown { closed: true } => row.marks.push(format!("{what} does not name this key: its reader refuses it")),
                Spot::Unknown { closed: false } => row.marks.push(format!("{what} does not name this key: its reader sets it aside")),
                Spot::Astray => row.marks.push(format!("{what} holds no value here: its reader refuses it")),
                Spot::Free => {}
            }
        }
        rows.push(row);
    }
    // Each key a table of the file lacks, after that table's rows.
    for (n, t) in doc.tables().into_iter().enumerate() {
        let Some(table) = shaper.table_at(&t.path.0) else { continue };
        for (k, f) in table.fields.iter().enumerate().filter(|(_, f)| !t.keys.contains(&f.key)) {
            let mut row = missing(&t, f, (t.end, 1 + n * 4096 + k));
            if let Some(words) = shaper.tag_words(&t.path.0, &f.key) {
                row.takes = format!("one of {}", words.join(", "));
                row.choices = words;
            }
            rows.push(row);
        }
    }
    rows.sort_by_key(|r| r.at);
    rows
}

/// A tag's row: every option's word offered, and a value of none of them marked with them all.
fn tagged(row: &mut Row, words: &[String], value: &Scalar) -> Option<String> {
    row.takes = format!("one of {}", words.join(", "));
    row.choices = words.to_vec();
    match value {
        Scalar::String(s) if words.contains(s) => None,
        _ => Some(format!("its reader takes {} here", row.takes)),
    }
}

fn plain(f: Field, i: usize) -> Row {
    Row {
        path: f.path.clone(),
        field: Some(f),
        text: String::new(),
        required: false,
        takes: String::new(),
        choices: Vec::new(),
        default: None,
        marks: Vec::new(),
        fill: None,
        at: (i, 0),
    }
}

fn describe(row: &mut Row, field: &Described, kind: &Shape) {
    row.text = field.text.clone();
    row.required = field.required;
    row.takes = takes(kind);
    if let Shape::Text { choices, .. } = kind {
        row.choices = choices.clone();
    }
    // A list's item has no default of its own.
    if std::ptr::eq(kind, &field.kind) {
        // As TOML writes the value (core's `toml::Value` displays so).
        row.default = field.default.as_ref().map(|v| v.to_string());
    }
}

fn missing(t: &TableAt, f: &Described, at: (usize, usize)) -> Row {
    let mut path = t.path.clone();
    path.0.push(Segment::Key(f.key.clone()));
    let mut row = Row { path, field: None, text: String::new(), required: false, takes: String::new(), choices: Vec::new(), default: None, marks: Vec::new(), fill: None, at };
    describe(&mut row, f, &f.kind);
    if f.required {
        row.marks.push("required: its reader refuses the file without it".to_string());
    }
    row.fill = Some(match (fill_kind(&f.kind), t.written) {
        (Some(kind), Written::Top | Written::Header) => Ok((t.path.clone(), kind)),
        (None, _) => Err(format!("{} is written in the text", takes(&f.kind))),
        (Some(_), w) => Err(format!("its table is written {}: it is added in the text", match w {
            Written::Inline => "inline",
            Written::Dotted => "through dotted keys",
            _ => "only through the headers of its tables",
        })),
    });
    row
}

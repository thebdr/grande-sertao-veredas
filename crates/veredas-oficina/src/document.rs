//! One file of a project as the document behind the editor's views (C-253; docs/oficina-plan.md,
//! "Every TOML file opens as a form and as text"; the own-shell spike's point 2).
//!
//! A TOML file (its name ends in `.toml`) is the one source of two views. The text view replaces
//! the whole text ([`Document::set_text`]), or, as Qt's text view reports it, gives its text and
//! where it changed it ([`Document::set_view_text`]); the form sets one scalar at a key path
//! ([`Document::set`]). The document holds the text as written: a text that does not parse is held
//! too (typed, or read so from the disk), with where it fails, and the form shows the last text
//! that parsed and changes nothing until the text parses again. A form edit writes the new value's
//! text in the old value's place in the text and changes nothing else: every other key, comment,
//! blank line, space and line stays where it was, and the value keeps its quoting and radix where
//! the new value allows it. The text is parsed again and the value read back before the edit is
//! taken. Any other text file (a test in comissionador's language, a note) is the text view's
//! alone.
//!
//! The document works on LF text with no byte-order mark, each line's end in the file (a LF, a CR
//! LF, a lone CR) a LF of the text as the text view draws it, and puts back the mark and each
//! line's own ending when it writes the file's bytes ([`Document::to_bytes`]): a file whose lines
//! end more than one way comes back byte for byte, and an edit changes the endings of no line it
//! does not write.
//!
//! The form here is the form of the document's own values (each scalar a field of its own type).
//! A format's schema gives it its shape later (C-258, the plan's "Answers to portal and core"),
//! on top of these fields; nothing below changes.

use std::collections::BTreeMap;
use std::fmt;
use std::io::Write;
use std::path::Path;
use std::str::FromStr;

use thiserror::Error;
use toml_edit::{Item, Table, Value};
use veredas_core::schema::{self, HeaderError, Stamp};

/// The parsed text, with the spans that say where each value sits.
type Parsed = toml_edit::Document<String>;

/// How one line ends in the file: a LF, a CR LF, or a lone CR (an old Mac's, or a CR left before a
/// CR LF by a file converted twice: `\r\r\n` is a line ended by a CR, then one ended by a CR LF, as
/// Qt's text view and any reader read it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    Lf,
    CrLf,
    Cr,
}

impl Ending {
    fn bytes(self) -> &'static str {
        match self {
            Ending::Lf => "\n",
            Ending::CrLf => "\r\n",
            Ending::Cr => "\r",
        }
    }
}

/// How the file's lines ended when it was read, and so how they are written back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEndings {
    /// Every line ends in LF (a file with one line and no ending reads as LF).
    Lf,
    /// Every line ends in CR LF.
    Crlf,
    /// Every line ends in a lone CR.
    Cr,
    /// More than one kind, counted. Each line keeps its own ending.
    Mixed { lf: usize, crlf: usize, cr: usize },
}

impl LineEndings {
    fn of(ends: &[Ending]) -> LineEndings {
        let count = |kind: Ending| ends.iter().filter(|e| **e == kind).count();
        match (count(Ending::Lf), count(Ending::CrLf), count(Ending::Cr)) {
            (_, 0, 0) => LineEndings::Lf,
            (0, _, 0) => LineEndings::Crlf,
            (0, 0, _) => LineEndings::Cr,
            (lf, crlf, cr) => LineEndings::Mixed { lf, crlf, cr },
        }
    }

    /// The ending most lines were read with (LF on a tie, then CR LF): how a line break typed or
    /// written by the form ends.
    pub fn usual(self) -> Ending {
        match self {
            LineEndings::Lf => Ending::Lf,
            LineEndings::Crlf => Ending::CrLf,
            LineEndings::Cr => Ending::Cr,
            LineEndings::Mixed { lf, crlf, cr } if lf >= crlf && lf >= cr => Ending::Lf,
            LineEndings::Mixed { crlf, cr, .. } if crlf >= cr => Ending::CrLf,
            LineEndings::Mixed { .. } => Ending::Cr,
        }
    }

    /// [`LineEndings::usual`] as written.
    pub fn written(self) -> &'static str {
        self.usual().bytes()
    }
}

/// The type of a value, as the form offers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    String,
    Integer,
    Float,
    Boolean,
    Datetime,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Kind::String => "a string",
            Kind::Integer => "an integer",
            Kind::Float => "a float",
            Kind::Boolean => "a boolean",
            Kind::Datetime => "a date-time",
        })
    }
}

/// One value, decoded: what the form shows in a field and sends back. A date-time travels as its
/// TOML text (`1979-05-27T07:32:00Z`), checked before it is written.
#[derive(Clone, Debug, PartialEq)]
pub enum Scalar {
    String(String),
    Integer(i64),
    Float(f64),
    Boolean(bool),
    Datetime(String),
}

impl Kind {
    /// The kind's name in a form's field.
    pub fn name(self) -> &'static str {
        match self {
            Kind::String => "string",
            Kind::Integer => "integer",
            Kind::Float => "float",
            Kind::Boolean => "boolean",
            Kind::Datetime => "datetime",
        }
    }
}

impl Scalar {
    /// What a form's field holds for this value, as a person types it: a string as its
    /// characters, an integer in decimal, a float as Rust writes it, `true` or `false`, a
    /// date-time as TOML writes it.
    pub fn to_text(&self) -> String {
        match self {
            Scalar::String(s) | Scalar::Datetime(s) => s.clone(),
            Scalar::Integer(n) => n.to_string(),
            Scalar::Float(x) => x.to_string(),
            Scalar::Boolean(b) => b.to_string(),
        }
    }

    /// A field's text read back as a value of `kind`, or why it is not one. A date-time is only
    /// carried here; [`Document::set`] checks it.
    pub fn parse(kind: Kind, text: &str) -> Result<Scalar, String> {
        let t = text.trim();
        match kind {
            Kind::String => Ok(Scalar::String(text.to_string())),
            Kind::Integer => t.parse().map(Scalar::Integer).map_err(|_| format!("`{text}` is not a whole number from -9223372036854775808 to 9223372036854775807")),
            Kind::Float => match t {
                "inf" | "+inf" => Ok(Scalar::Float(f64::INFINITY)),
                "-inf" => Ok(Scalar::Float(f64::NEG_INFINITY)),
                "nan" | "+nan" | "-nan" => Ok(Scalar::Float(f64::NAN)),
                _ if t.chars().all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E')) && !t.is_empty() => {
                    t.parse().map(Scalar::Float).map_err(|_| format!("`{text}` is not a number"))
                }
                _ => Err(format!("`{text}` is not a number")),
            },
            Kind::Boolean => match t {
                "true" => Ok(Scalar::Boolean(true)),
                "false" => Ok(Scalar::Boolean(false)),
                _ => Err(format!("`{text}` is neither `true` nor `false`")),
            },
            Kind::Datetime => Ok(Scalar::Datetime(t.to_string())),
        }
    }

    pub fn kind(&self) -> Kind {
        match self {
            Scalar::String(_) => Kind::String,
            Scalar::Integer(_) => Kind::Integer,
            Scalar::Float(_) => Kind::Float,
            Scalar::Boolean(_) => Kind::Boolean,
            Scalar::Datetime(_) => Kind::Datetime,
        }
    }

    fn of(v: &Value) -> Option<Scalar> {
        Some(match v {
            Value::String(f) => Scalar::String(f.value().clone()),
            Value::Integer(f) => Scalar::Integer(*f.value()),
            Value::Float(f) => Scalar::Float(*f.value()),
            Value::Boolean(f) => Scalar::Boolean(*f.value()),
            Value::Datetime(f) => Scalar::Datetime(f.value().to_string()),
            Value::Array(_) | Value::InlineTable(_) => return None,
        })
    }
}

/// One step of a key path: a key of a table, or the place of an element in an array or of a
/// table in an array of tables.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Segment {
    Key(String),
    Index(usize),
}

/// Where a value sits, from the top of the file: `log[0].timestamp.pattern`. Written as TOML
/// writes keys, a key that is not bare quoted (`"a.b"`), and read back the same way, so a path
/// survives the trip to the interface and back as text.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct KeyPath(pub Vec<Segment>);

impl KeyPath {
    /// A path of keys alone.
    pub fn keys(keys: &[&str]) -> KeyPath {
        KeyPath(keys.iter().map(|k| Segment::Key((*k).to_string())).collect())
    }

    /// The top-level `format` or `version`: the file's stamp, which names its schema.
    fn is_stamp(&self) -> bool {
        matches!(self.0.as_slice(), [Segment::Key(k)] if k == "format" || k == "version")
    }
}

fn is_bare(key: &str) -> bool {
    !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl fmt::Display for KeyPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, s) in self.0.iter().enumerate() {
            match s {
                Segment::Index(n) => write!(f, "[{n}]")?,
                Segment::Key(k) => {
                    if i > 0 {
                        f.write_str(".")?;
                    }
                    if is_bare(k) {
                        f.write_str(k)?;
                    } else {
                        f.write_str("\"")?;
                        for c in k.chars() {
                            match c {
                                '"' => f.write_str("\\\"")?,
                                '\\' => f.write_str("\\\\")?,
                                c if c.is_control() => write!(f, "\\u{:04X}", c as u32)?,
                                c => write!(f, "{c}")?,
                            }
                        }
                        f.write_str("\"")?;
                    }
                }
            }
        }
        Ok(())
    }
}

/// A path that does not read.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[error("not a key path at character {at}: {why}")]
pub struct PathError {
    pub at: usize,
    pub why: &'static str,
}

impl FromStr for KeyPath {
    type Err = PathError;

    fn from_str(s: &str) -> Result<KeyPath, PathError> {
        let chars: Vec<char> = s.chars().collect();
        let mut i = 0;
        let mut out = Vec::new();
        let err = |at, why| Err(PathError { at, why });
        while i < chars.len() {
            match chars[i] {
                '[' => {
                    let start = i + 1;
                    let mut end = start;
                    while end < chars.len() && chars[end].is_ascii_digit() {
                        end += 1;
                    }
                    if end == start || end >= chars.len() || chars[end] != ']' {
                        return err(i, "an index is digits between `[` and `]`");
                    }
                    let digits: String = chars[start..end].iter().collect();
                    let Ok(n) = digits.parse() else { return err(start, "an index too large") };
                    out.push(Segment::Index(n));
                    i = end + 1;
                }
                '.' if !out.is_empty() => {
                    i += 1;
                    if i >= chars.len() {
                        return err(i, "a key after `.`");
                    }
                    let (key, next) = read_key(&chars, i)?;
                    out.push(Segment::Key(key));
                    i = next;
                }
                _ if out.is_empty() => {
                    let (key, next) = read_key(&chars, i)?;
                    out.push(Segment::Key(key));
                    i = next;
                }
                _ => return err(i, "`.` or `[` between the steps"),
            }
        }
        if out.is_empty() {
            return err(0, "an empty path");
        }
        Ok(KeyPath(out))
    }
}

/// A key at `i`: bare, or quoted with the escapes [`KeyPath`]'s text writes.
fn read_key(chars: &[char], mut i: usize) -> Result<(String, usize), PathError> {
    let err = |at, why| Err(PathError { at, why });
    if chars[i] != '"' {
        let start = i;
        while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '-' || chars[i] == '_') {
            i += 1;
        }
        if i == start {
            return err(start, "a bare key is ASCII letters, digits, `-` and `_`; quote any other");
        }
        return Ok((chars[start..i].iter().collect(), i));
    }
    let mut key = String::new();
    i += 1;
    loop {
        match chars.get(i) {
            None => return err(i, "a quoted key closes with `\"`"),
            Some('"') => return Ok((key, i + 1)),
            Some('\\') => match chars.get(i + 1) {
                Some('"') => {
                    key.push('"');
                    i += 2;
                }
                Some('\\') => {
                    key.push('\\');
                    i += 2;
                }
                Some('u') if i + 6 <= chars.len() => {
                    let hex: String = chars[i + 2..i + 6].iter().collect();
                    let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) else {
                        return err(i, "`\\u` takes four hex digits of a character");
                    };
                    key.push(c);
                    i += 6;
                }
                _ => return err(i, "an escape is `\\\"`, `\\\\` or `\\uXXXX`"),
            },
            Some(c) => {
                key.push(*c);
                i += 1;
            }
        }
    }
}

/// One scalar of the file, as the form shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub path: KeyPath,
    pub value: Scalar,
    /// The value exactly as the text writes it: `0x1F`, `'C:\dir'`.
    pub raw: String,
    /// The line it starts on, from 1: where the text view goes when the field is picked.
    pub line: usize,
    /// The comment written after it on its line, without its `#` and outer spaces.
    pub comment: Option<String>,
    /// `format` or `version` at the top: shown, never edited through the form.
    pub stamp: bool,
}

/// Where a text fails to parse. `line` and `column` count from 1, the column in UTF-16 code
/// units as both views count it (a QML text field and Monaco alike): `ã` is one, `😀` two.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[error("line {line}, column {column}: {message}")]
pub struct ParseError {
    pub message: String,
    pub line: usize,
    pub column: usize,
    /// The byte in the document's text (LF, no mark) where it fails.
    pub offset: usize,
}

/// The largest file the editor opens: a text view holds the whole text, and a larger file in a
/// project is a log or data, read by log trailing and the store's explorer.
pub const LARGEST: u64 = 4 * 1024 * 1024;

/// Why a file does not open.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum OpenError {
    /// The editor's text is UTF-8, as TOML is; `offset` is the first byte of the file, its mark
    /// counted, that begins no character.
    #[error("not text in UTF-8: the byte at offset {offset} begins no character")]
    NotUtf8 { offset: usize },
    #[error(transparent)]
    Parse(#[from] ParseError),
    #[error("{size} bytes: a file over 4 MiB (4 194 304 bytes) is not opened in the editor")]
    TooLarge { size: u64 },
    /// A link is shown in the tree and never followed (C-251), here too.
    #[error("a link: the editor opens no link, only the file itself")]
    Link,
    #[error("not a file")]
    NotAFile,
    #[error("it cannot be read: {0}")]
    Read(String),
}

/// Why a save did not write the file; the document is kept as it was, still unsaved.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SaveError {
    /// The disk no longer holds what was read (or last saved): another program changed the file
    /// or removed it. Saving over it is the person's choice ([`Document::save_over`]).
    #[error("the file on disk changed since it was read: overwrite it with this text, or reopen it and lose these changes")]
    Changed,
    /// A TOML text that does not parse is mended before it is written.
    #[error("the text does not parse: mend it before saving")]
    Unparsed,
    #[error("it cannot be written: {0}")]
    Write(String),
}

/// Why a form edit is refused; the document is left as it was.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum EditError {
    #[error("no value at `{0}`")]
    NoValue(KeyPath),
    #[error("`{0}` is no single value: a table or an array is edited as text")]
    NotScalar(KeyPath),
    #[error("`{0}` is the file's stamp: its format and version are not the form's to change")]
    Stamp(KeyPath),
    #[error("`{path}` holds {found}, and the form sets {sent}: a value keeps its type")]
    Kind { path: KeyPath, found: Kind, sent: Kind },
    #[error("`{path}`: {why}")]
    BadValue { path: KeyPath, why: String },
    #[error("the file is not TOML: it is edited as text")]
    NotToml,
    #[error("the text does not parse: it is mended in the text before the form changes a value")]
    Unparsed,
    #[error("`{0}` is in the file already")]
    Present(KeyPath),
    #[error("no table at `{0}`")]
    NoTable(KeyPath),
    #[error("`{0}` is written {1}: a key is added to it in the text")]
    NotWritable(KeyPath, &'static str),
}

/// How the file writes a table: its top, under a header of its own (`[x]`, `[[x]]`), inline
/// (`x = { ... }`), through dotted keys (`x.y = 1`), or only as the parent of tables written under
/// their own headers (`[x.y]` with no `[x]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written {
    Top,
    Header,
    Inline,
    Dotted,
    Implicit,
}

impl Written {
    fn words(self) -> &'static str {
        match self {
            Written::Top => "at the top",
            Written::Header => "under its own header",
            Written::Inline => "inline",
            Written::Dotted => "through dotted keys",
            Written::Implicit => "only through the headers of its tables",
        }
    }
}

/// One table of the file: where it is, the keys the file writes in it (whatever they hold), how it
/// is written, and where its rows end in the text (after its last value, or its header when it has
/// none): where a key the form adds goes, and where the form lists the keys it lacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableAt {
    pub path: KeyPath,
    pub keys: Vec<String>,
    pub written: Written,
    pub end: usize,
    /// Where it begins: its header, or its first value (the top at 0).
    pub start: usize,
}

/// What a file holds: TOML, read as a document both views edit; a TOML text that does not parse,
/// held as written with where it fails and the last text that parsed (the form's); or any other
/// text, which the text view alone edits.
#[derive(Debug, Clone)]
enum Body {
    Toml(Parsed),
    Unparsed { text: String, error: ParseError, last: Option<Parsed> },
    Plain(String),
}

/// One file, held as text as written.
#[derive(Debug, Clone)]
pub struct Document {
    body: Body,
    endings: LineEndings,
    /// Each line's ending, one per line feed of the text: as read, and kept with its line through
    /// every edit.
    ends: Vec<Ending>,
    /// The view's undo steps the document saw begin, by Qt's number: the text (as its hash) and
    /// each line's ending before each began. A step undone back to that text gives those endings
    /// back (C-253's sixth refute round).
    steps: BTreeMap<usize, (u64, Vec<Ending>)>,
    bom: bool,
    revision: u64,
    /// The file's bytes as last read or saved: what a save expects to find on the disk.
    disk: Vec<u8>,
}

const BOM: &str = "\u{feff}";

/// Whether a file of this name is TOML, and so opens as a form too.
pub fn is_toml_name(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("toml"))
}

/// A file's bytes as text: UTF-8 with or without a mark, the mark set aside, each line's end (a LF,
/// a CR LF, a lone CR) read as a LF, and each line's ending as read.
fn decode(bytes: &[u8]) -> Result<(bool, Vec<Ending>, String), OpenError> {
    let text = std::str::from_utf8(bytes).map_err(|e| OpenError::NotUtf8 { offset: e.valid_up_to() })?;
    let (bom, text) = match text.strip_prefix(BOM) {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (lines, ends) = lines_of(text);
    Ok((bom, ends, lines))
}

/// A text with each line's end (a LF, a CR LF, a lone CR) as a LF, and each line's ending.
fn lines_of(text: &str) -> (String, Vec<Ending>) {
    let b = text.as_bytes();
    let (mut out, mut ends) = (String::with_capacity(text.len()), Vec::new());
    let (mut from, mut i) = (0, 0);
    while i < b.len() {
        let (ending, width) = match (b[i], b.get(i + 1)) {
            (b'\r', Some(b'\n')) => (Ending::CrLf, 2),
            (b'\r', _) => (Ending::Cr, 1),
            (b'\n', _) => (Ending::Lf, 1),
            _ => {
                i += 1;
                continue;
            }
        };
        out.push_str(&text[from..i]);
        out.push('\n');
        ends.push(ending);
        i += width;
        from = i;
    }
    out.push_str(&text[from..]);
    (out, ends)
}

impl Document {
    /// A TOML file's bytes that parse, as read from the disk: UTF-8 with or without a mark, its
    /// lines ended in LF, CR LF or both.
    pub fn from_bytes(bytes: &[u8]) -> Result<Document, OpenError> {
        let (bom, ends, text) = decode(bytes)?;
        let parsed = parse(text, &ends)?;
        Ok(Document::new(Body::Toml(parsed), ends, bom, bytes))
    }

    fn new(body: Body, ends: Vec<Ending>, bom: bool, bytes: &[u8]) -> Document {
        Document { body, endings: LineEndings::of(&ends), ends, steps: BTreeMap::new(), bom, revision: 0, disk: bytes.to_vec() }
    }

    /// A TOML file's bytes whether they parse or not: a text that does not parse is held as
    /// written, with where it fails ([`Document::unparsed`]), for its text to be mended.
    pub fn toml_from_bytes(bytes: &[u8]) -> Result<Document, OpenError> {
        let (bom, ends, text) = decode(bytes)?;
        let body = match parse(text.clone(), &ends) {
            Ok(parsed) => Body::Toml(parsed),
            Err(error) => Body::Unparsed { text, error, last: None },
        };
        Ok(Document::new(body, ends, bom, bytes))
    }

    /// Any other text file's bytes: the text view's alone.
    pub fn plain_from_bytes(bytes: &[u8]) -> Result<Document, OpenError> {
        let (bom, ends, text) = decode(bytes)?;
        Ok(Document::new(Body::Plain(text), ends, bom, bytes))
    }

    /// The file at `path`, as TOML if its name ends in `.toml` (a text that does not parse held as
    /// written), as text otherwise. A link is not followed, and a file over [`LARGEST`] is not
    /// read.
    pub fn read(path: &Path) -> Result<Document, OpenError> {
        let meta = std::fs::symlink_metadata(path).map_err(|e| OpenError::Read(e.to_string()))?;
        if meta.file_type().is_symlink() {
            return Err(OpenError::Link);
        }
        if !meta.is_file() {
            return Err(OpenError::NotAFile);
        }
        if meta.len() > LARGEST {
            return Err(OpenError::TooLarge { size: meta.len() });
        }
        let bytes = std::fs::read(path).map_err(|e| OpenError::Read(e.to_string()))?;
        // Read whole, and checked again: a file that grew between the look and the read.
        let size = bytes.len() as u64;
        if size > LARGEST {
            return Err(OpenError::TooLarge { size });
        }
        if is_toml_name(path) { Document::toml_from_bytes(&bytes) } else { Document::plain_from_bytes(&bytes) }
    }

    /// Whether the file is TOML, with a form beside its text.
    pub fn is_toml(&self) -> bool {
        matches!(self.body, Body::Toml(_) | Body::Unparsed { .. })
    }

    /// Where the TOML text held fails to parse, when it does.
    pub fn unparsed(&self) -> Option<&ParseError> {
        match &self.body {
            Body::Unparsed { error, .. } => Some(error),
            _ => None,
        }
    }

    /// Whether the document's bytes differ from the disk's as last read or saved.
    pub fn modified(&self) -> bool {
        self.to_bytes() != self.disk
    }

    /// Save to `path`, the file read: refused, the file left alone, if the disk no longer holds
    /// what was read or last saved.
    pub fn save(&mut self, path: &Path) -> Result<(), SaveError> {
        if self.unparsed().is_some() {
            return Err(SaveError::Unparsed);
        }
        let on_disk = match std::fs::symlink_metadata(path) {
            Ok(m) if m.is_file() => std::fs::read(path).ok(),
            _ => None,
        };
        if on_disk.as_deref() != Some(self.disk.as_slice()) {
            return Err(SaveError::Changed);
        }
        self.save_over(path)
    }

    /// Save to `path` whatever the disk holds now: the person's choice after [`SaveError::Changed`].
    pub fn save_over(&mut self, path: &Path) -> Result<(), SaveError> {
        if self.unparsed().is_some() {
            return Err(SaveError::Unparsed);
        }
        let bytes = self.to_bytes();
        write_whole(path, &bytes).map_err(|e| SaveError::Write(e.to_string()))?;
        self.disk = bytes;
        Ok(())
    }

    /// The file's bytes: the text with its mark put back, and each line with its own ending, as
    /// read for a line read and as most lines were read for a line break written since.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = String::with_capacity(self.text().len() + self.ends.len() + 4);
        if self.bom {
            out.push_str(BOM);
        }
        out.push_str(&self.file_text());
        out.into_bytes()
    }

    /// The file's text as its bytes hold it, each line with its own ending, without the mark. An
    /// empty line ended by a LF after a line ended by a CR is written ending by a CR: written
    /// `\r\n`, the two would read back as one line ended by a CR LF, an empty line lost (C-253's
    /// fourth refute round). Its own ending is kept: once the line holds anything, or the line
    /// before ends otherwise, it is written as its own again (the fifth round).
    fn file_text(&self) -> String {
        let text = self.text();
        let mut out = String::with_capacity(text.len() + self.ends.len());
        let (mut from, mut before) = (0, None);
        for (k, (i, _)) in text.match_indices('\n').enumerate() {
            out.push_str(&text[from..i]);
            let mut ending = self.ends.get(k).copied().unwrap_or(self.written_ending());
            if ending == Ending::Lf && i == from && before == Some(Ending::Cr) {
                ending = Ending::Cr;
            }
            out.push_str(ending.bytes());
            before = Some(ending);
            from = i + 1;
        }
        out.push_str(&text[from..]);
        out
    }

    /// How a line break written now ends: as most lines were read; but never by a lone CR in a TOML
    /// file, which TOML refuses (a file of an old Mac's endings is mended by line breaks written
    /// over them), there by a CR LF if more lines were read so than by a LF, else by a LF.
    fn written_ending(&self) -> Ending {
        match (self.endings.usual(), self.endings) {
            (Ending::Cr, LineEndings::Mixed { lf, crlf, .. }) if self.is_toml() && crlf > lf => Ending::CrLf,
            (Ending::Cr, _) if self.is_toml() => Ending::Lf,
            (usual, _) => usual,
        }
    }

    /// Where a byte of the text falls in a native text view's text, in its UTF-16 units: a piece
    /// the view reads as one character (a CR LF, [`Document::set_view_text`]) counts one.
    pub fn view_offset(&self, byte: usize) -> usize {
        viewed(self.text()).iter().take_while(|u| u.start < byte).map(|u| u.shown.len_utf16()).sum()
    }

    /// The text the views show, as written, whether it parses or not: LF endings, no mark.
    pub fn text(&self) -> &str {
        match &self.body {
            Body::Toml(parsed) => parsed.raw(),
            Body::Unparsed { text, .. } | Body::Plain(text) => text,
        }
    }

    pub fn endings(&self) -> LineEndings {
        self.endings
    }

    pub fn has_bom(&self) -> bool {
        self.bom
    }

    /// Counts the changes made since the file was read, one per accepted edit of either view, so
    /// a view knows the other changed the document.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The file's stamp, read by core's one header reader from the file's own text, each line
    /// with its own ending.
    pub fn stamp(&self) -> Result<Stamp, HeaderError> {
        schema::stamp(&self.file_text(), "a TOML file")
    }

    /// The stamp of the text the form shows: the text's own, or, while it does not parse, the last
    /// parsed text's; none for a file that is not TOML or never parsed, or that states none.
    pub fn form_stamp(&self) -> Option<Stamp> {
        match &self.body {
            Body::Toml(parsed) | Body::Unparsed { last: Some(parsed), .. } => schema::stamp(parsed.raw(), "a TOML file").ok(),
            _ => None,
        }
    }

    /// Every scalar of the file, in the order the text writes them: the form's fields; while the
    /// text does not parse, the last parsed text's. None for a file that is not TOML.
    pub fn fields(&self) -> Vec<Field> {
        self.fields_placed().into_iter().map(|(_, f)| f).collect()
    }

    /// The same, each with the byte its value starts at in the text.
    pub fn fields_placed(&self) -> Vec<(usize, Field)> {
        let parsed = match &self.body {
            Body::Toml(parsed) | Body::Unparsed { last: Some(parsed), .. } => parsed,
            _ => return Vec::new(),
        };
        let raw = parsed.raw();
        let mut out = Vec::new();
        walk_table(raw, parsed.as_table(), &mut Vec::new(), &mut out);
        out.sort_by_key(|(start, _)| *start);
        out
    }

    /// The field at `path`, if it is a scalar.
    pub fn field(&self, path: &KeyPath) -> Option<Field> {
        self.fields().into_iter().find(|f| &f.path == path)
    }

    /// Every table of the file, its top first, then in the order the text writes them; while the
    /// text does not parse, the last parsed text's. None for a file that is not TOML.
    pub fn tables(&self) -> Vec<TableAt> {
        let parsed = match &self.body {
            Body::Toml(parsed) | Body::Unparsed { last: Some(parsed), .. } => parsed,
            _ => return Vec::new(),
        };
        let mut out = Vec::new();
        walk_tables(parsed.as_table(), Written::Top, &mut Vec::new(), &mut out);
        out
    }

    /// The form's addition of a key its table lacks: `key = value` written on a line of its own
    /// after the table's last value (or its header), the line ending the file's own, the key bare
    /// where TOML allows it and quoted otherwise. Only into the file's top or a table under its own
    /// header; a table written inline or through dotted keys is added to in the text. The text is
    /// parsed again and the value read back before the edit is taken.
    pub fn insert(&mut self, table: &KeyPath, key: &str, value: Scalar) -> Result<(), EditError> {
        let parsed = match &self.body {
            Body::Toml(parsed) => parsed,
            Body::Unparsed { .. } => return Err(EditError::Unparsed),
            Body::Plain(_) => return Err(EditError::NotToml),
        };
        let mut path = table.clone();
        path.0.push(Segment::Key(key.to_string()));
        if path.is_stamp() {
            return Err(EditError::Stamp(path));
        }
        let at = self.tables().into_iter().find(|t| &t.path == table).ok_or_else(|| EditError::NoTable(table.clone()))?;
        if at.keys.iter().any(|k| k == key) {
            return Err(EditError::Present(path));
        }
        if !matches!(at.written, Written::Top | Written::Header) {
            return Err(EditError::NotWritable(table.clone(), at.written.words()));
        }
        let raw = parsed.raw();
        let bad = |why: String| EditError::BadValue { path: path.clone(), why };
        // After the line the table's rows end on (its last value's, its comment with it).
        let line_end = if at.end == 0 && at.written == Written::Top { 0 } else { raw.get(at.end..).and_then(|r| r.find('\n')).map_or(raw.len(), |i| at.end + i + 1) };
        let lead = if line_end == raw.len() && !raw.is_empty() && !raw.ends_with('\n') { "\n" } else { "" };
        let new = format!("{lead}{} = {}\n", KeyPath(vec![Segment::Key(key.to_string())]), scalar_text(&value).map_err(bad)?);
        let text = format!("{}{new}{}", &raw[..line_end], &raw[line_end..]);
        let reparsed = parse(text, &self.ends).map_err(|e| bad(format!("the edited text does not parse: {e}")))?;
        let back = value_at(reparsed.as_item(), &path).ok().and_then(Scalar::of);
        if !back.as_ref().is_some_and(|b| same(b, &value)) {
            return Err(bad(format!("the added text `{}` reads back as {back:?}", new.trim())));
        }
        self.ends = endings_replaced(&self.ends, self.written_ending(), raw, line_end, line_end, &new);
        self.steps.clear();
        self.body = Body::Toml(reparsed);
        self.revision += 1;
        Ok(())
    }

    /// The text view's edit: the whole text, held as written, a CR LF and a lone CR read as a line
    /// break. A TOML text that does not parse is held all the same and where it fails returned; the
    /// form keeps the last text that parsed until the text parses again. What changed is taken to
    /// run from the first byte that differs to the last.
    pub fn set_text(&mut self, text: &str) -> Result<(), ParseError> {
        let text = lines_of(text).0;
        let (old, new) = (self.text().as_bytes(), text.as_bytes());
        let mut p = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        while !self.text().is_char_boundary(p) {
            p -= 1;
        }
        let room = old.len().min(new.len()) - p;
        let mut s = old[p..].iter().rev().zip(new[p..].iter().rev()).take(room).take_while(|(a, b)| a == b).count();
        while !self.text().is_char_boundary(old.len() - s) || !text.is_char_boundary(new.len() - s) {
            s -= 1;
        }
        let (end, middle) = (old.len() - s, text[p..new.len() - s].to_string());
        self.steps.clear();
        self.replace(p, end, &middle, false, Step::Same)
    }

    /// The text view's edit as a native text view (Qt's text document) reports it: its whole text,
    /// which reads a no-break space back as a space, a CR LF, a lone CR and a line or paragraph
    /// separator as a line feed; and where the view made the change, when it says
    /// ([`ViewEdit`]). The change is written where the view made it, from the view's text; every
    /// character of the document outside it stays as the file has it, and a line break it writes
    /// (typed over one included) ends as most lines were read; a step of the view's undo stack
    /// undone back to the text it began on gives every line its ending of then ([`Step`]). With no
    /// place said, the change is taken to run from the first character the view reads otherwise
    /// to the last.
    pub fn set_view_text(&mut self, view: &str, edit: Option<ViewEdit>) -> Result<(), ParseError> {
        self.view_edit(view, edit, None)
    }

    /// [`Document::set_view_text`], with the characters the change wrote as Qt holds them
    /// (`held`: a no-break space and a line or paragraph separator kept, a block's end as U+2029),
    /// which the view's text reads otherwise: they are written, a block's end as a line break. A
    /// `held` that does not fit the edit (its length, or the view's reading of it) is not trusted.
    pub fn set_view_text_held(&mut self, view: &str, edit: ViewEdit, held: &str) -> Result<(), ParseError> {
        self.view_edit(view, Some(edit), Some(held))
    }

    /// Forget the view's undo steps: its text is set anew from the document.
    pub fn forget_steps(&mut self) {
        self.steps.clear();
    }

    fn view_edit(&mut self, view: &str, edit: Option<ViewEdit>, held: Option<&str>) -> Result<(), ParseError> {
        let own = self.text();
        let units = viewed(own);
        let placed = edit.and_then(|e| placed(own, &units, view, e));
        let typed = placed.is_some();
        let (start, end, middle) = placed.unwrap_or_else(|| guessed(own, &units, view));
        // Qt's own characters for what the change wrote, when they are what the view reads.
        let held = held.filter(|_| typed).map(|h| h.chars().map(|c| if c == '\u{2029}' { '\n' } else { c }).collect::<String>());
        let middle = match held {
            Some(h) if h.chars().map(as_viewed).eq(middle.chars()) => h,
            _ => middle.to_string(),
        };
        self.replace(start, end, &middle, typed, edit.map_or(Step::Same, |e| e.step))
    }

    /// The document's text with its bytes `start..end` written `middle`, `typed` where the view
    /// said the change was made there (line breaks written over line breaks are then written as
    /// typed): each line's ending kept with its line, and the text parsed again for a TOML file.
    fn replace(&mut self, start: usize, end: usize, middle: &str, typed: bool, step: Step) -> Result<(), ParseError> {
        // A step of the view's undo stack begins here: the text and each line's ending before it.
        if let Step::New(k) = step {
            let snapshot = (hash_of(self.text()), self.ends.clone());
            self.steps.split_off(&k);
            self.steps.insert(k, snapshot);
            while self.steps.len() > MAX_STEPS {
                self.steps.pop_first();
            }
        }
        let old = self.text();
        let unchanged = || self.unparsed().map_or(Ok(()), |e| Err(e.clone()));
        if old[start..end] == *middle && !(typed && middle.contains('\n')) {
            return unchanged();
        }
        let text = format!("{}{middle}{}", &old[..start], &old[end..]);
        let mut ends = endings_replaced(&self.ends, self.written_ending(), old, start, end, middle);
        // A step undone back to the text it began on: each line's ending as it was then.
        if let Step::Undo(k) = step
            && let Some((hash, before)) = self.steps.get(&k)
            && *hash == hash_of(&text)
            && before.len() == ends.len()
        {
            ends = before.clone();
        }
        if text == old && ends == self.ends {
            return unchanged();
        }
        self.ends = ends;
        self.revision += 1;
        let last = match std::mem::replace(&mut self.body, Body::Plain(String::new())) {
            Body::Plain(_) => {
                self.body = Body::Plain(text);
                return Ok(());
            }
            Body::Toml(parsed) => Some(parsed),
            Body::Unparsed { last, .. } => last,
        };
        match parse(text.clone(), &self.ends) {
            Ok(parsed) => {
                self.body = Body::Toml(parsed);
                Ok(())
            }
            Err(error) => {
                self.body = Body::Unparsed { text, error: error.clone(), last };
                Err(error)
            }
        }
    }

    /// The form's edit: the scalar at `path` becomes `value`, of the same type. The new value's
    /// text is written in the old value's place in the text, and nothing else changes: every
    /// other key, comment, blank line and space stays where it was. It keeps the old value's
    /// quoting (a literal, basic or multi-line string stays so where the new text allows it) and
    /// radix (a hexadecimal, octal or binary integer stays so where it is not negative). The text
    /// is parsed again and the value read back before the edit is taken. The stamp is refused, and
    /// so is any edit while the text does not parse.
    pub fn set(&mut self, path: &KeyPath, value: Scalar) -> Result<(), EditError> {
        let parsed = match &self.body {
            Body::Toml(parsed) => parsed,
            Body::Unparsed { .. } => return Err(EditError::Unparsed),
            Body::Plain(_) => return Err(EditError::NotToml),
        };
        if path.is_stamp() {
            return Err(EditError::Stamp(path.clone()));
        }
        let old = match value_at(parsed.as_item(), path) {
            Ok(v) => v,
            Err(Lookup::Nothing) => return Err(EditError::NoValue(path.clone())),
            Err(Lookup::NotAValue) => return Err(EditError::NotScalar(path.clone())),
        };
        let found = Scalar::of(old).ok_or_else(|| EditError::NotScalar(path.clone()))?;
        if found.kind() != value.kind() {
            return Err(EditError::Kind { path: path.clone(), found: found.kind(), sent: value.kind() });
        }
        let bad = |why: String| EditError::BadValue { path: path.clone(), why };
        let raw = parsed.raw();
        let span = old.span().filter(|s| raw.get(s.clone()).is_some()).ok_or_else(|| bad("the value has no place in the text".into()))?;
        let new = written(&raw[span.clone()], &value).map_err(bad)?;
        // The value it holds already, however written (`1e2` for 100.0): the text stays.
        if same(&found, &value) {
            return Ok(());
        }
        let text = format!("{}{new}{}", &raw[..span.start], &raw[span.end..]);
        // The new text parses and holds the value asked for; anything else is this module's bug,
        // said so, and the document is left as it was.
        let reparsed = parse(text, &self.ends).map_err(|e| bad(format!("the edited text does not parse: {e}")))?;
        let back = value_at(reparsed.as_item(), path).ok().and_then(Scalar::of);
        if !back.as_ref().is_some_and(|b| same(b, &value)) {
            return Err(bad(format!("the edited text `{new}` reads back as {back:?}")));
        }
        self.ends = endings_replaced(&self.ends, self.written_ending(), raw, span.start, span.end, &new);
        // The view's text is set anew, and its undo steps with it.
        self.steps.clear();
        self.body = Body::Toml(reparsed);
        self.revision += 1;
        Ok(())
    }
}

/// Where a text view made a change to its text, in UTF-16 units of that text (Qt's count): from
/// `at`, `removed` units gone and `added` come; and what it was to the view's undo stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewEdit {
    pub at: usize,
    pub removed: usize,
    pub added: usize,
    pub step: Step,
}

/// What a change was to the text view's undo stack (Qt's), its steps numbered as Qt counts them
/// (the number of undo steps once a step is the top).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Step {
    /// Part of the step on top (a key typed on), or not on the stack at all.
    #[default]
    Same,
    /// A new step, the `n`th.
    New(usize),
    /// The `n`th step undone.
    Undo(usize),
    /// The `n`th step done again.
    Redo(usize),
}

/// How many of the view's undo steps the document keeps the endings of, the oldest let go first
/// (the clause states it).
pub const MAX_STEPS: usize = 256;

fn hash_of(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

/// One piece of the document's text as a native text view holds it: its bytes, and the one
/// character the view reads back for them.
struct Viewed {
    start: usize,
    end: usize,
    shown: char,
}

/// One character as Qt's text view reads it back: a no-break space as a space, a line or
/// paragraph separator, a lone CR and the two frame marks as a line feed.
fn as_viewed(c: char) -> char {
    match c {
        '\u{a0}' => ' ',
        '\r' | '\u{2028}' | '\u{2029}' | '\u{fdd0}' | '\u{fdd1}' => '\n',
        c => c,
    }
}

/// The document's text as Qt's text document reads it (`QTextCursor::insertText`, then
/// `QTextDocument::toPlainText`): CR LF, a lone CR, a paragraph separator and the two frame marks
/// are a block's end, read back as a line feed, and so is a line separator; a no-break space is
/// read back as a space.
fn viewed(own: &str) -> Vec<Viewed> {
    let mut out = Vec::with_capacity(own.len());
    for (i, c) in own.char_indices() {
        // The LF of a CR LF is the CR's piece.
        if c == '\n' && i > 0 && own.as_bytes()[i - 1] == b'\r' && out.last().is_some_and(|v: &Viewed| v.end == i + 1) {
            continue;
        }
        let (end, shown) = match c {
            '\r' if own[i + 1..].starts_with('\n') => (i + 2, '\n'),
            '\r' | '\u{2028}' | '\u{2029}' | '\u{fdd0}' | '\u{fdd1}' => (i + c.len_utf8(), '\n'),
            '\u{a0}' => (i + 2, ' '),
            c => (i + c.len_utf8(), c),
        };
        out.push(Viewed { start: i, end, shown });
    }
    out
}

/// The document's bytes `start..end` the view's edit replaced and the view's text written in
/// their place, when the edit's place fits the text: its numbers add up, it falls between
/// characters, and outside it the view holds the document's text as the view reads it.
fn placed<'v>(own: &str, units: &[Viewed], view: &'v str, e: ViewEdit) -> Option<(usize, usize, &'v str)> {
    // Where each piece of the document, and each character of the view, begins, in UTF-16 units.
    let starts = |widths: &mut dyn Iterator<Item = usize>| {
        let mut at = vec![0];
        for w in widths {
            at.push(at.last().copied().unwrap_or(0) + w);
        }
        at
    };
    let own16 = starts(&mut units.iter().map(|u| u.shown.len_utf16()));
    let v: Vec<(usize, char)> = view.char_indices().collect();
    let view16 = starts(&mut v.iter().map(|(_, c)| c.len_utf16()));
    let (old_len, new_len) = (own16.last().copied().unwrap_or(0), view16.last().copied().unwrap_or(0));
    let to = e.at.checked_add(e.removed).filter(|to| *to <= old_len)?;
    if old_len - e.removed + e.added != new_len {
        return None;
    }
    let (ua, ub) = (own16.binary_search(&e.at).ok()?, own16.binary_search(&to).ok()?);
    let (va, vb) = (view16.binary_search(&e.at).ok()?, view16.binary_search(&(e.at + e.added)).ok()?);
    let shown = |us: &[Viewed], vs: &[(usize, char)]| us.iter().map(|u| u.shown).eq(vs.iter().map(|(_, c)| *c));
    if !shown(&units[..ua], &v[..va]) || !shown(&units[ub..], &v[vb..]) {
        return None;
    }
    let at = |k: usize| units.get(k).map_or(own.len(), |u| u.start);
    let byte = |k: usize| v.get(k).map_or(view.len(), |(b, _)| *b);
    Some((at(ua), at(ub), &view[byte(va)..byte(vb)]))
}

/// The document's bytes a change replaced and the view's text written in their place, when the
/// view does not say where it made it: from the first character it reads otherwise to the last.
fn guessed<'v>(own: &str, units: &[Viewed], view: &'v str) -> (usize, usize, &'v str) {
    let v: Vec<(usize, char)> = view.char_indices().collect();
    let p = units.iter().zip(&v).take_while(|(u, (_, c))| u.shown == *c).count();
    let s = units[p..].iter().rev().zip(v[p..].iter().rev()).take_while(|(u, (_, c))| u.shown == *c).count();
    let at = |k: usize| units.get(k).map_or(own.len(), |u| u.start);
    let byte = |k: usize| v.get(k).map_or(view.len(), |(b, _)| *b);
    (at(p), at(units.len() - s), &view[byte(p)..byte(v.len() - s)])
}

/// Each line's ending once the bytes `start..end` of `old` are written `middle`: a line the change
/// does not reach keeps its own, a line ending it removes goes, and a line break it writes ends
/// `usual`.
fn endings_replaced(ends: &[Ending], usual: Ending, old: &str, start: usize, end: usize, middle: &str) -> Vec<Ending> {
    let lf = |s: &str| s.bytes().filter(|&b| b == b'\n').count();
    let first = lf(&old[..start]).min(ends.len());
    let to = (first + lf(&old[start..end])).min(ends.len());
    let mut out = ends[..first].to_vec();
    out.extend(std::iter::repeat_n(usual, lf(middle)));
    out.extend_from_slice(&ends[to..]);
    out
}

/// Write `bytes` to `path` whole or not at all: into a new file beside it, given the old file's
/// permissions, flushed to the disk, then renamed over it, so a cut in the middle leaves the old
/// file as it was. The file beside is made new under a name nothing holds: a link or a file left
/// there (a cloned repository may carry one) is never followed, written or removed.
fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let (beside, mut f) = new_beside(path)?;
    let written = (|| {
        f.write_all(bytes)?;
        if let Ok(meta) = std::fs::symlink_metadata(path)
            && meta.is_file()
        {
            f.set_permissions(meta.permissions())?;
        }
        f.sync_all()?;
        drop(f);
        std::fs::rename(&beside, path)
    })();
    // Nothing of this save left beside the file when the write did not go through.
    if written.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    written
}

/// A new file beside `path`, `<name>.oficina-new` or, that name taken, `<name>.oficina-new-<n>`,
/// made by this call alone (never one that was there, a link included).
fn new_beside(path: &Path) -> std::io::Result<(std::path::PathBuf, std::fs::File)> {
    for n in 0..64 {
        let mut name = path.as_os_str().to_owned();
        name.push(if n == 0 { ".oficina-new".to_string() } else { format!(".oficina-new-{n}") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&name) {
            Ok(f) => return Ok((name.into(), f)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "every name beside the file is taken"))
}

/// The text parsed as TOML, its lines ended as `ends` says, or where it fails. A line ended by a
/// lone CR is no TOML (a CR is followed by a LF there; a file converted twice holds one before its
/// CR LF): refused at that line's end, where the CR stands, in TOML's own words, unless the text
/// fails before it.
fn parse(text: String, ends: &[Ending]) -> Result<Parsed, ParseError> {
    let refused = |text: &str, e: toml_edit::TomlError| {
        let offset = e.span().map_or(0, |s| s.start);
        let (line, column) = position(text, offset);
        ParseError { message: e.message().to_string(), line, column, offset }
    };
    let stray = |cr: usize| {
        // What TOML says of the file's own text, the CR where it stands (inside a string written
        // over lines too: C-253's ninth refute round), when it says it of that CR; otherwise what
        // it says of the text up to that line's end, a CR there followed by anything but a LF.
        // Said at the CR itself, where TOML says the character after it.
        // The file's own text: each line with the ending it was read with (a CR LF after the
        // CR included: the tenth round), and the CR's place in it.
        let k = text[..cr].matches('\n').count();
        let lines = text.matches('\n').count();
        let mut own = String::with_capacity(text.len() + ends.len());
        for (i, piece) in text.split('\n').enumerate() {
            own.push_str(piece);
            if i < lines {
                own.push_str(match ends.get(i) {
                    Some(Ending::CrLf) => "\r\n",
                    Some(Ending::Cr) => "\r",
                    _ => "\n",
                });
            }
        }
        let at = cr + ends[..k.min(ends.len())].iter().filter(|e| **e == Ending::CrLf).count();
        let at_cr = match Parsed::parse(own) {
            Err(e) if e.span().is_some_and(|s| s.start == at || s.start == at + 1) => Some(e.message().to_string()),
            _ => None,
        };
        let message = at_cr.unwrap_or_else(|| match Parsed::parse(format!("{}\rx", &text[..cr])) {
            Err(e) => e.message().to_string(),
            Ok(_) => "carriage return must be followed by newline, expected newline".to_string(),
        });
        let (line, column) = position(&text, cr);
        ParseError { message, line, column, offset: cr }
    };
    let cr = ends.iter().position(|e| *e == Ending::Cr).and_then(|k| text.match_indices('\n').nth(k)).map(|(i, _)| i);
    match Parsed::parse(text.clone()) {
        Ok(parsed) => match cr {
            None => Ok(parsed),
            Some(cr) => Err(stray(cr)),
        },
        Err(e) => {
            let e = refused(&text, e);
            match cr {
                Some(cr) if cr < e.offset => Err(stray(cr)),
                _ => Err(e),
            }
        }
    }
}

/// The line and the UTF-16 column, both from 1, of a byte in `text`.
fn position(text: &str, offset: usize) -> (usize, usize) {
    let mut at = offset.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let before = &text[..at];
    let line = before.matches('\n').count() + 1;
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    (line, before[start..].encode_utf16().count() + 1)
}

/// The text of a piece of decoration, whether the parser left it as a span of `raw` or as text.
fn decor_text<'a>(raw: &'a str, r: Option<&'a toml_edit::RawString>) -> &'a str {
    r.and_then(|r| r.as_str().or_else(|| r.span().and_then(|s| raw.get(s)))).unwrap_or("")
}

type Found = (usize, Field);

fn walk_table(raw: &str, t: &Table, path: &mut Vec<Segment>, out: &mut Vec<Found>) {
    for (k, item) in t.iter() {
        path.push(Segment::Key(k.to_string()));
        walk_item(raw, item, path, out);
        path.pop();
    }
}

fn walk_item(raw: &str, item: &Item, path: &mut Vec<Segment>, out: &mut Vec<Found>) {
    match item {
        Item::Value(v) => walk_value(raw, v, path, out),
        Item::Table(t) => walk_table(raw, t, path, out),
        Item::ArrayOfTables(a) => {
            for (i, t) in a.iter().enumerate() {
                path.push(Segment::Index(i));
                walk_table(raw, t, path, out);
                path.pop();
            }
        }
        Item::None => {}
    }
}

fn walk_value(raw: &str, v: &Value, path: &mut Vec<Segment>, out: &mut Vec<Found>) {
    match v {
        Value::Array(a) => {
            for (i, e) in a.iter().enumerate() {
                path.push(Segment::Index(i));
                walk_value(raw, e, path, out);
                path.pop();
            }
        }
        Value::InlineTable(t) => {
            for (k, e) in t.iter() {
                path.push(Segment::Key(k.to_string()));
                walk_value(raw, e, path, out);
                path.pop();
            }
        }
        scalar => {
            let Some(value) = Scalar::of(scalar) else { return };
            let span = scalar.span().unwrap_or(0..0);
            let suffix = decor_text(raw, scalar.decor().suffix());
            // The comment written after it on its line: in its own decoration's first line (an
            // array's last element's runs on to the bracket, over the lines between: C-253's ninth
            // refute round), or, for an element of an array written over lines, after the comma
            // that follows it.
            let on_its_line = suffix.split('\n').next().unwrap_or("");
            let comment = on_its_line.split_once('#').map(|(_, c)| c.trim().to_string()).or_else(|| {
                let line = raw.get(span.end..).unwrap_or("").split('\n').next().unwrap_or("");
                let line = line.trim_start_matches([' ', '\t']);
                let line = line.strip_prefix(',').unwrap_or(line).trim_start_matches([' ', '\t']);
                line.strip_prefix('#').map(|c| c.trim().to_string())
            });
            let path = KeyPath(path.clone());
            let stamp = path.is_stamp();
            let field = Field { raw: raw.get(span.clone()).unwrap_or("").to_string(), line: position(raw, span.start).0, path, value, comment, stamp };
            out.push((span.start, field));
        }
    }
}

/// A new value as TOML writes it: a basic string, a decimal integer, a float with its point, a
/// boolean, a date-time as given.
fn scalar_text(value: &Scalar) -> Result<String, String> {
    let v = match value {
        Scalar::String(s) => toml_edit::Value::from(s.as_str()),
        Scalar::Integer(i) => toml_edit::Value::from(*i),
        Scalar::Float(f) => toml_edit::Value::from(*f),
        Scalar::Boolean(b) => toml_edit::Value::from(*b),
        Scalar::Datetime(t) => toml_edit::Value::from(t.parse::<toml_edit::Datetime>().map_err(|e| format!("`{t}` is no date-time: {e}"))?),
    };
    Ok(v.to_string().trim().to_string())
}

/// The tables under `t` (itself first), each with the keys written in it, how it is written, and
/// where its rows end.
fn walk_tables(t: &Table, written: Written, path: &mut Vec<Segment>, out: &mut Vec<TableAt>) {
    let (header, start) = match written {
        Written::Header => t.span().map_or((0, 0), |s| (s.end, s.start)),
        Written::Dotted => (0, values_start(t)),
        _ => (0, 0),
    };
    let at = out.len();
    out.push(TableAt { path: KeyPath(path.clone()), keys: t.iter().map(|(k, _)| k.to_string()).collect(), written, end: header.max(values_end(t)), start });
    for (k, item) in t.iter() {
        path.push(Segment::Key(k.to_string()));
        match item {
            Item::Table(sub) => {
                let w = if sub.is_dotted() {
                    Written::Dotted
                } else if sub.is_implicit() {
                    Written::Implicit
                } else {
                    Written::Header
                };
                walk_tables(sub, w, path, out);
            }
            Item::ArrayOfTables(a) => {
                for (i, sub) in a.iter().enumerate() {
                    path.push(Segment::Index(i));
                    walk_tables(sub, Written::Header, path, out);
                    path.pop();
                }
            }
            Item::Value(v) => walk_inline(v, path, out),
            Item::None => {}
        }
        path.pop();
    }
    // An implicit table has no rows of its own: where its first table begins.
    if written == Written::Implicit
        && let Some(first) = out[at + 1..].iter().filter(|s| s.start > 0).map(|s| s.start).min()
    {
        out[at].end = first;
        out[at].start = first;
    }
}

/// The inline tables in a value: itself, an array's elements, and theirs.
fn walk_inline(v: &Value, path: &mut Vec<Segment>, out: &mut Vec<TableAt>) {
    match v {
        Value::InlineTable(t) => {
            let start = v.span().map_or(0, |s| s.start);
            let end = t.iter().filter_map(|(_, e)| e.span()).map(|s| s.end).max().unwrap_or(start);
            out.push(TableAt { path: KeyPath(path.clone()), keys: t.iter().map(|(k, _)| k.to_string()).collect(), written: Written::Inline, end, start });
            for (k, e) in t.iter() {
                path.push(Segment::Key(k.to_string()));
                walk_inline(e, path, out);
                path.pop();
            }
        }
        Value::Array(a) => {
            for (i, e) in a.iter().enumerate() {
                path.push(Segment::Index(i));
                walk_inline(e, path, out);
                path.pop();
            }
        }
        _ => {}
    }
}

/// Where a table's own values begin in the text, its dotted tables' with them.
fn values_start(t: &Table) -> usize {
    t.iter()
        .filter_map(|(_, item)| match item {
            Item::Value(v) => v.span().map(|s| s.start),
            Item::Table(sub) if sub.is_dotted() => Some(values_start(sub)),
            _ => None,
        })
        .min()
        .unwrap_or(0)
}

/// Where a table's own values end in the text, its dotted tables' with them (they sit in its body).
fn values_end(t: &Table) -> usize {
    t.iter()
        .map(|(_, item)| match item {
            Item::Value(v) => v.span().map_or(0, |s| s.end),
            Item::Table(sub) if sub.is_dotted() => values_end(sub),
            _ => 0,
        })
        .max()
        .unwrap_or(0)
}

/// What a walk down a path found at its end, when it is no value.
enum Lookup {
    /// A table or an array of tables.
    NotAValue,
    Nothing,
}

/// Where a walk to a value stands.
enum Place<'a> {
    Item(&'a Item),
    Table(&'a Table),
    Value(&'a Value),
}

fn step<'a>(place: Place<'a>, s: &Segment) -> Option<Place<'a>> {
    match (place, s) {
        (Place::Item(Item::Value(v)), s) => step(Place::Value(v), s),
        (Place::Item(Item::Table(t)) | Place::Table(t), Segment::Key(k)) => t.get(k).map(Place::Item),
        (Place::Item(Item::ArrayOfTables(a)), Segment::Index(i)) => a.get(*i).map(Place::Table),
        (Place::Value(Value::InlineTable(t)), Segment::Key(k)) => t.get(k).map(Place::Value),
        (Place::Value(Value::Array(a)), Segment::Index(i)) => a.get(*i).map(Place::Value),
        _ => None,
    }
}

fn value_at<'a>(root: &'a Item, path: &KeyPath) -> Result<&'a Value, Lookup> {
    let mut place = Place::Item(root);
    for s in &path.0 {
        match step(place, s) {
            Some(next) => place = next,
            None => return Err(Lookup::Nothing),
        }
    }
    match place {
        Place::Item(Item::Value(v)) | Place::Value(v) => Ok(v),
        Place::Item(Item::None) => Err(Lookup::Nothing),
        _ => Err(Lookup::NotAValue),
    }
}

/// Whether a value read back is the one written: NaN is NaN, and a date-time the same instant
/// written the same way.
fn same(a: &Scalar, b: &Scalar) -> bool {
    match (a, b) {
        (Scalar::Float(x), Scalar::Float(y)) => (x == y && x.is_sign_negative() == y.is_sign_negative()) || (x.is_nan() && y.is_nan()),
        (Scalar::Datetime(x), Scalar::Datetime(y)) => {
            x.parse::<toml_edit::Datetime>().ok().zip(y.parse::<toml_edit::Datetime>().ok()).is_some_and(|(x, y)| x == y)
        }
        _ => a == b,
    }
}

/// A character TOML lets no string but a basic one hold, and that one only escaped: a control
/// character of ASCII other than a tab (U+0000 to U+0008, U+000A to U+001F, U+007F). A C1 control
/// (U+0080 to U+009F) is any string's.
fn needs_escape(c: char) -> bool {
    (c < ' ' && c != '\t') || c == '\u{7f}'
}

/// A string as the inside of a TOML basic string: `\` and `"` escaped, and each character
/// [`needs_escape`] as its escape; where `multi` (a multi-line string's inside), a line feed kept
/// as it is.
fn basic_escaped(s: &str, multi: bool) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' if multi => out.push('\n'),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if needs_escape(c) => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// The new value's text, written in the style of the old one's (`old`, its text as written)
/// where the new value allows it, as TOML 1.0 does: a literal string stays literal unless it
/// holds `'` or a character [`needs_escape`]; a multi-line string stays multi-line (literal unless
/// it holds `'''` or such a character other than a line feed; ending in one or two `'` is its); a
/// basic string stays basic, escaped; a
/// hexadecimal, octal or binary integer keeps its radix unless negative; a float is written so it
/// reads back as a float.
fn written(old: &str, value: &Scalar) -> Result<String, String> {
    const LIT3: &str = "'''";
    const BAS3: &str = "\"\"\"";
    Ok(match value {
        Scalar::String(s) => {
            let only = |allowed: &[char]| !s.chars().any(|c| needs_escape(c) && !allowed.contains(&c));
            // A line feed right after a multi-line string's opening delimiter is not the string's:
            // kept where the old one had it, and written where the new string itself starts with
            // one, so that one is kept.
            let lead = |delim: &str| if old[delim.len()..].starts_with('\n') || s.starts_with('\n') { "\n" } else { "" };
            if old.starts_with(LIT3) && only(&['\n']) && !s.contains(LIT3) {
                format!("{LIT3}{}{s}{LIT3}", lead(LIT3))
            } else if old.starts_with(LIT3) || old.starts_with(BAS3) {
                let delim = if old.starts_with(LIT3) { LIT3 } else { BAS3 };
                format!("{BAS3}{}{}{BAS3}", lead(delim), basic_escaped(s, true))
            } else if old.starts_with('\'') && only(&[]) && !s.contains('\'') {
                format!("'{s}'")
            } else {
                format!("\"{}\"", basic_escaped(s, false))
            }
        }
        Scalar::Integer(n) => {
            let upper = old.chars().skip(2).any(|c| c.is_ascii_uppercase());
            match (old.get(..2), *n >= 0) {
                (Some("0x"), true) if upper => format!("0x{n:X}"),
                (Some("0x"), true) => format!("0x{n:x}"),
                (Some("0o"), true) => format!("0o{n:o}"),
                (Some("0b"), true) => format!("0b{n:b}"),
                _ => n.to_string(),
            }
        }
        Scalar::Float(x) if x.is_nan() => "nan".to_string(),
        Scalar::Float(x) if x.is_infinite() => if *x > 0.0 { "inf" } else { "-inf" }.to_string(),
        Scalar::Float(x) => {
            let t = format!("{x:?}");
            if t.contains(['.', 'e', 'E']) { t } else { format!("{t}.0") }
        }
        Scalar::Boolean(b) => b.to_string(),
        Scalar::Datetime(t) => {
            let d: toml_edit::Datetime = t.parse().map_err(|_| format!("`{t}` is not a TOML date-time"))?;
            d.to_string()
        }
    })
}

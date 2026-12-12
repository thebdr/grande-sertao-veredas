//! The capture-rule tester (C-263): which lines a rule is tried on and what the Rules pane says of
//! each, with no Qt and no portal. The seam (`src/shell/rules.rs`) has portal compile the rule
//! and apply it, as a session does; what each line yielded comes here as a [`Tried`].

use serde::Serialize;

use crate::trail::{Entry, Line, drawn, utc};

/// How many of the trail's lines a rule is tried on: its newest.
pub const NEWEST: usize = 200;

/// The trail's newest `n` lines, in the trail's order, a gap passed over.
pub fn newest(entries: &[Entry], n: usize) -> Vec<&Line> {
    let mut lines: Vec<&Line> = entries
        .iter()
        .rev()
        .filter_map(|e| match e {
            Entry::Line(l) => Some(l),
            Entry::Gap(_) => None,
        })
        .take(n)
        .collect();
    lines.reverse();
    lines
}

/// Lines typed or pasted, as portal's reader cuts a log's: a line feed ends a line, a last line
/// without its feed is a line, and one carriage return at a line's end goes with it; an empty text
/// holds none.
pub fn typed(text: &str) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    let body = text.strip_suffix('\n').unwrap_or(text);
    body.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).to_string()).collect()
}

/// What one named group of a matching line yielded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Got {
    /// A text value, as the store holds it.
    Text(String),
    /// A number or a time, as portal writes the value the store holds.
    Value(String),
    /// The group's text, which its type refused.
    Refused(String),
    /// An optional group the line does not hold.
    Absent,
}

impl Got {
    /// What a group yielded, from its text on the line (none: absent) and the value portal made of
    /// it (none: refused); a text group's value is its text.
    pub fn of(text: Option<&str>, value: Option<String>, is_text: bool) -> Got {
        match (text, value) {
            (None, _) => Got::Absent,
            (Some(_), Some(v)) if is_text => Got::Text(v),
            (Some(_), Some(v)) => Got::Value(v),
            (Some(t), None) => Got::Refused(t.to_string()),
        }
    }
}

/// A value group of the rule and what the line yielded for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    /// Its type's word: `text`, `int`, `float` or `time`.
    pub kind: String,
    pub got: Got,
}

impl Group {
    /// The group as the pane says it: `name = "text"`, `name = 42`, `name: "4x2" refused as int`,
    /// `name absent`; a text drawn as the trail draws a line (entry 34).
    pub fn said(&self) -> String {
        match &self.got {
            Got::Text(t) => format!("{} = \"{}\"", self.name, drawn(t)),
            Got::Value(v) => format!("{} = {v}", self.name),
            Got::Refused(t) => format!("{}: \"{}\" refused as {}", self.name, drawn(t), self.kind),
            Got::Absent => format!("{} absent", self.name),
        }
    }
}

/// The key a matching line carried.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    /// The rule has no key group.
    NoGroup,
    /// The key group is optional and the line does not hold it.
    Absent,
    Is(String),
}

/// What a rule made of a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Yield {
    /// A line of another log than the rule's scope: not tried.
    PassedOver,
    /// The pattern does not match the line.
    Missed,
    /// The pattern matches: the key and each value group, in the pattern's order.
    Matched { key: Key, groups: Vec<Group> },
}

/// A line tried: its log, its text, its stamp (the plant's clock read as if UTC, in
/// milliseconds) and what the rule made of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tried {
    pub log: String,
    pub text: String,
    pub stamp_ms: Option<i64>,
    pub got: Yield,
}

/// A line as the pane draws it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Row {
    /// The line's characters as the trail draws them.
    pub line: String,
    pub log: String,
    pub stamp: String,
    /// `matched`, `no match` or `passed over`.
    pub verdict: String,
    /// `key <k>`, `key absent`, or empty (no key group, or no match).
    pub key: String,
    /// Each value group said, beside its kind: `value`, `refused` or `absent`.
    pub groups: Vec<(String, String)>,
}

impl Row {
    pub fn of(t: &Tried) -> Row {
        let (verdict, key, groups) = match &t.got {
            Yield::PassedOver => ("passed over", String::new(), Vec::new()),
            Yield::Missed => ("no match", String::new(), Vec::new()),
            Yield::Matched { key, groups } => {
                let key = match key {
                    Key::NoGroup => String::new(),
                    Key::Absent => "key absent".to_string(),
                    Key::Is(k) => format!("key {}", drawn(k)),
                };
                let groups = groups
                    .iter()
                    .map(|g| {
                        let kind = match g.got {
                            Got::Text(_) | Got::Value(_) => "value",
                            Got::Refused(_) => "refused",
                            Got::Absent => "absent",
                        };
                        (g.said(), kind.to_string())
                    })
                    .collect();
                ("matched", key, groups)
            }
        };
        Row { line: drawn(&t.text), log: t.log.clone(), stamp: stamp(t.stamp_ms), verdict: verdict.to_string(), key, groups }
    }
}

/// A line's stamp as the pane writes it, to the millisecond and with no zone (the plant's own
/// clock): `2026-12-10 13:06:00.250`, or `no stamp`.
pub fn stamp(ms: Option<i64>) -> String {
    match ms {
        Some(ms) => {
            let t = utc(ms);
            format!("{} {}", &t[..10], &t[11..23])
        }
        None => "no stamp".to_string(),
    }
}

/// The outcome's totals: `200 lines tried, 12 matched, 3 values refused`, then the lines of other
/// logs a scoped rule passed over, when there are any (`; 40 lines of other logs passed over`), or
/// `no line to try`.
pub fn totals(tried: &[Tried]) -> String {
    if tried.is_empty() {
        return "no line to try".to_string();
    }
    let over = tried.iter().filter(|t| t.got == Yield::PassedOver).count();
    let matched = tried.iter().filter(|t| matches!(t.got, Yield::Matched { .. })).count();
    let refused: usize = tried
        .iter()
        .map(|t| match &t.got {
            Yield::Matched { groups, .. } => groups.iter().filter(|g| matches!(g.got, Got::Refused(_))).count(),
            _ => 0,
        })
        .sum();
    let mut said = format!("{} tried, {matched} matched, {} refused", counted(tried.len() - over, "line"), counted(refused, "value"));
    if over > 0 {
        said.push_str(&format!("; {} of other logs passed over", counted(over, "line")));
    }
    said
}

fn counted(n: usize, noun: &str) -> String {
    if n == 1 { format!("1 {noun}") } else { format!("{n} {noun}s") }
}

/// The rows the pane draws, as JSON.
pub fn rows_json(tried: &[Tried]) -> String {
    let rows: Vec<Row> = tried.iter().map(Row::of).collect();
    serde_json::to_string(&rows).unwrap_or_else(|_| "[]".to_string())
}

//! The bench's status for a program (C-119; `docs/maquinar-plan.md`, "The bench's status for a
//! program"): one JSON object on one line, stamped with its format and version, naming every part
//! with its kind, its name, its state and the addresses it bound. The executable writes it with
//! `--ready json`: once every part has started, once a second, and once every part has stopped.

use serde::Serialize;

/// The line's format, on every line.
pub const FORMAT: &str = "veredas-bench-status";

/// The line's version: any change to the line changes it.
pub const VERSION: u32 = 1;

/// A part's state, or the bench's. A part is `running` while the bench runs and `stopped` on the
/// last line; an emitter whose last write failed is `failed`; a channel's state is its link's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Running,
    Stopped,
    /// A listening channel with no peer.
    Listening,
    /// A dialling channel with no peer yet.
    Connecting,
    /// A channel with a peer or more.
    Connected,
    /// A dialling channel whose dial failed, another to come.
    Retrying,
    /// A part not doing its work, its error saying why: an emitter whose last write failed (a
    /// channel that cannot listen does not start, so no line names one).
    Failed,
}

/// One part as the line names it: its kind (the key `kind`, the word the bench file names its
/// table by), then its name, its state, the keys of its kind and its `error` (its last error, or
/// `None`), in this order.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Part {
    /// `file`: the absolute path of the file it writes now, `None` before its first.
    Emitter { name: String, state: State, file: Option<String>, error: Option<String> },
    /// `endpoint`: the endpoint URL with the port it bound.
    Opc { name: String, state: State, endpoint: String, error: Option<String> },
    /// `address`: the address and port it bound.
    Modbus { name: String, state: State, address: String, error: Option<String> },
    /// `address`: the encapsulation's (TCP and UDP); `io_address`: Class 1's (UDP).
    Ethernetip { name: String, state: State, address: String, io_address: String, error: Option<String> },
    /// `station`: its name of station now, empty while it has none; `mac` as `aa:bb:cc:dd:ee:ff`.
    Profinet { name: String, state: State, interface: String, station: String, mac: String, error: Option<String> },
    Ethercat { name: String, state: State, interface: String, error: Option<String> },
    Fisica { name: String, state: State, error: Option<String> },
    Reflexo { name: String, state: State, error: Option<String> },
    /// `role`: `listen` or `connect`; `address`: where it listens (the port bound) or what it
    /// dials; `peers`: how many are connected.
    Channel { name: String, state: State, role: String, address: String, peers: usize, error: Option<String> },
}

impl Part {
    /// The part as the last line names it: every state `stopped`, the rest as it was.
    pub fn stopped(mut self) -> Part {
        match &mut self {
            Part::Emitter { state, .. }
            | Part::Opc { state, .. }
            | Part::Modbus { state, .. }
            | Part::Ethernetip { state, .. }
            | Part::Profinet { state, .. }
            | Part::Ethercat { state, .. }
            | Part::Fisica { state, .. }
            | Part::Reflexo { state, .. }
            | Part::Channel { state, .. } => *state = State::Stopped,
        }
        self
    }
}

#[derive(Serialize)]
struct Line<'a> {
    format: &'static str,
    version: u32,
    state: State,
    parts: &'a [Part],
}

/// The line for `parts`, the bench running or stopped (`state`), without its line break: one JSON
/// object with its keys in the stated order, holding no control character and neither of
/// Unicode's line or paragraph separators, so it stays one line however a reader splits it.
pub fn line(state: State, parts: &[Part]) -> String {
    let line = Line { format: FORMAT, version: VERSION, state, parts };
    // Strings, numbers and a list of plain structs: serde_json cannot fail on them.
    let text = serde_json::to_string(&line).unwrap_or_default();
    escape_beyond_json(&text)
}

/// DEL, the C1 controls (U+007F to U+009F) and Unicode's line and paragraph separators (U+2028,
/// U+2029), which JSON leaves as they are, escaped as `\u` and four lowercase hex digits, as JSON
/// escapes the controls below U+0020. They occur only inside strings, every key being ASCII.
pub(crate) fn escape_beyond_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{7f}'..='\u{9f}' | '\u{2028}' | '\u{2029}' => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out
}

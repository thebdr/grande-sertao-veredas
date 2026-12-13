//! Portal to portal, the reading side (P-019, C-095): another portal's own HTTP interface (C-044)
//! read over a socket, the way Oficina's portal reads the one embedded in a controller through
//! SSH's tunnel on the controller's loopback. The event stream, the snapshot, the listing and the
//! windowed reads, typed; of the gated surface, its one read (a tag on demand). No command to a
//! controller: what alters one waits for docs/questions.md Q37.
//!
//! The shared instance's users (C-099) reach it through the same client, given the instance's
//! token (C-101): beside the reads, the read-only SQL route (C-100), a tag's write and a message's
//! send through the instance's one switch, the instance's own state, a member's arming hold, and
//! the membership itself ([`PeerClient::join_as`]), a streamed answer held open for as long as the
//! member stays. A host serving a page passes the page's requests through to the instance with
//! [`PeerClient::forward`] (C-105), each answer handed back as it came, a stream as a stream.
//!
//! Every call opens a connection of its own and speaks HTTP/1.1 itself over a tokio socket (a GET
//! closing its connection; an answer framed by its length, by chunks or by the connection's end),
//! bounded in time and in size: a peer that stops answering is a timeout, an answer past
//! [`ANSWER_LIMIT`] is refused, and an event stream silent past [`STREAM_SILENCE`] (its server
//! comments every five seconds) is taken for a dead link. An error answer is the peer's own text.
//! Not hyper's client: turning its client side on moves the build of every crate that shares
//! hyper, the database engine's build script among them (docs/portal-plan.md, the traps).

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Deserializer};

pub use crate::RowCursor;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

mod json;

/// The time a call waits for its answer, whole, unless the client is given another.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);
/// The largest answer read: a page of rows or a window of points is far below it.
pub const ANSWER_LIMIT: usize = 32 * 1024 * 1024;
/// The longest an event stream may stay silent: its server comments every five seconds on an idle
/// stream, so three missed comments mean the link is gone.
pub const STREAM_SILENCE: Duration = Duration::from_secs(15);
/// The largest event read off the stream (a data frame carries a bounded number of samples).
pub const EVENT_LIMIT: usize = 16 * 1024 * 1024;
/// The longest an answer's head (its status line and headers) may be, and any one line in it or
/// a chunk's size line.
pub const HEAD_LIMIT: usize = 64 * 1024;
/// The most read off the socket at once.
const PIECE: usize = 64 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum PeerError {
    #[error("cannot reach the portal at {addr}: {source}")]
    Connect { addr: String, source: std::io::Error },
    #[error("the portal at {addr} did not answer within {ms} ms")]
    Timeout { addr: String, ms: u128 },
    #[error("the link to the portal at {addr} failed: {text}")]
    Link { addr: String, text: String },
    /// The peer's own answer to a call it refused: its status and its error text.
    #[error("the portal answered {code}: {text}")]
    Status { code: u16, text: String },
    #[error("the portal's answer is not in the shape: {0}")]
    Shape(String),
    #[error("the portal's answer is over {limit} bytes")]
    TooLarge { limit: usize },
    /// The event stream ended: the peer stopped serving or closed the connection.
    #[error("the portal's event stream ended")]
    Closed,
    #[error("the portal's event stream was silent for {ms} ms")]
    Silent { ms: u128 },
    /// A request this client will not write as given (a pass-through's method, path or header
    /// that would break its request line or its head); nothing was sent.
    #[error("the request cannot be sent: {0}")]
    Request(String),
}

/// A source of the peer's session, as its snapshot lists it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PeerSource {
    pub id: String,
    pub display_name: String,
    pub kind: String,
    pub has_timestamp: bool,
}

/// The peer's session snapshot (C-044): what it runs, its clocks and its sources, typed; the
/// health, the vitals, the counters and the recording as the peer writes them, in `as_served`.
#[derive(Debug, Clone, PartialEq)]
pub struct PeerSnapshot {
    pub session_name: String,
    pub is_running: bool,
    pub started_ms: i64,
    pub start_ms: Option<i64>,
    pub window_ms: Option<i64>,
    /// The store's axis now, as the peer read it.
    pub store_now_ms: i64,
    pub arrival_now_ms: i64,
    pub writes_armed: bool,
    pub sources: Vec<PeerSource>,
    /// The whole snapshot as the peer served it.
    pub as_served: Value,
}

/// A field the interface always writes, `null` for none: read as none when `null`, refused when
/// the key is missing (an answer out of the shape is refused, never guessed).
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(d)
}

#[derive(Deserialize)]
struct SnapshotShape {
    session_name: String,
    running: bool,
    started_ms: i64,
    #[serde(deserialize_with = "present")]
    start_ms: Option<i64>,
    #[serde(deserialize_with = "present")]
    window_ms: Option<i64>,
    now_ms: i64,
    arrival_now_ms: i64,
    writes_armed: bool,
    sources: Vec<PeerSource>,
}

impl PeerSnapshot {
    fn from_value(raw: Value) -> Result<Self, PeerError> {
        let s: SnapshotShape = serde_json::from_value(raw.clone()).map_err(|e| PeerError::Shape(format!("the snapshot: {e}")))?;
        Ok(PeerSnapshot {
            session_name: s.session_name,
            is_running: s.running,
            started_ms: s.started_ms,
            start_ms: s.start_ms,
            window_ms: s.window_ms,
            store_now_ms: s.now_ms,
            arrival_now_ms: s.arrival_now_ms,
            writes_armed: s.writes_armed,
            sources: s.sources,
            as_served: raw,
        })
    }
}

/// One series of the peer's listing.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PeerSeries {
    pub source: String,
    pub series: String,
    /// `int`, `float`, `text` or `time`.
    #[serde(rename = "type")]
    pub ty: String,
    pub count: u64,
    pub keys: u64,
    pub keys_capped: bool,
    #[serde(deserialize_with = "present")]
    pub last_ms: Option<i64>,
    /// The last value as the suite displays it.
    pub last_value: String,
}

/// A numeric window, downsampled by the peer to the budget asked: each point its time and its
/// value, none where the peer served no finite number (NaN or an infinity, which JSON carries as
/// `null`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PeerWindow {
    pub points: Vec<(i64, Option<f64>)>,
    pub total: u64,
    pub downsampled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PeerColumn {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
}

/// A table or a view of the peer's store, with its exact row count where one is (a table).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PeerTable {
    pub name: String,
    pub kind: String,
    pub columns: Vec<PeerColumn>,
    #[serde(deserialize_with = "present")]
    pub rows: Option<u64>,
}

/// A page of a table's typed rows, newest first.
/// A walk's page: its rows, how many are past its last read in the window (these included), and
/// the cursor of its last row, none once the walk has read the last.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PeerWalk {
    #[serde(rename = "schema")]
    pub columns: Vec<PeerColumn>,
    pub rows: Vec<Vec<Value>>,
    #[serde(rename = "total")]
    pub rows_left: u64,
    pub last_row: Option<RowCursor>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PeerPage {
    #[serde(rename = "schema")]
    pub columns: Vec<PeerColumn>,
    pub rows: Vec<Vec<Value>>,
    pub total: u64,
    pub truncated: bool,
}

/// A tag read on demand by the peer from its plant.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PeerTagRead {
    pub source: String,
    pub tag: String,
    /// The plant's status for the read is good.
    #[serde(rename = "ok")]
    pub good: bool,
    #[serde(deserialize_with = "present")]
    pub value: Option<String>,
    pub status: String,
}

/// One numeric sample of a data event.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PeerSample {
    #[serde(rename = "src")]
    pub source: String,
    #[serde(rename = "ser")]
    pub series: String,
    #[serde(rename = "k", deserialize_with = "present")]
    pub key: Option<String>,
    /// The store's axis: the plant's stamp, else the arrival.
    #[serde(rename = "ms")]
    pub index_ms: i64,
    /// None where the peer served no finite number (NaN or an infinity, which JSON carries as
    /// `null`): the stream goes on.
    #[serde(rename = "v", deserialize_with = "present")]
    pub value: Option<f64>,
    /// The series' count once this sample was taken.
    #[serde(rename = "n")]
    pub count: u64,
}

/// What the peer's event stream carries.
#[derive(Debug, Clone, PartialEq)]
pub enum PeerEvent {
    /// The stream's first event: the snapshot when it opened.
    Hello(PeerSnapshot),
    /// Numeric samples as the peer's store took them.
    Data(Vec<PeerSample>),
    /// Frames the peer dropped for this reader: the cue to read the gap again by window.
    Lag(u64),
}

/// A window of one series: `from_ms` and `to_ms` inclusive, both open when none; the peer
/// downsamples to `points`, clamped by it to 10..=5000, 1000 when none.
#[derive(Debug, Clone, Default)]
pub struct SeriesWindow<'a> {
    pub source: &'a str,
    pub series: &'a str,
    pub key: Option<&'a str>,
    pub from_ms: Option<i64>,
    pub to_ms: Option<i64>,
    pub points: Option<usize>,
}

/// A page of a table: its rows in a window of its time column, newest first, `limit` of them
/// (the peer's default and cap when none) after `offset`.
#[derive(Debug, Clone, Default)]
pub struct TablePage<'a> {
    pub table: &'a str,
    pub from_ms: Option<i64>,
    pub to_ms: Option<i64>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

/// A walk over a base table's rows (C-041), newest first: from the newest when `last_read` is
/// none, else the rows past it; each next page from the last page's `last_row`.
#[derive(Debug, Clone, Default)]
pub struct TableWalk<'a> {
    pub table: &'a str,
    pub from_ms: Option<i64>,
    pub to_ms: Option<i64>,
    pub limit: Option<usize>,
    pub last_read: Option<&'a RowCursor>,
}

/// One numeric column of a table or a view charted against its time column, like a series window.
#[derive(Debug, Clone, Default)]
pub struct TableChart<'a> {
    pub table: &'a str,
    /// The column charted, by name.
    pub y: &'a str,
    pub key: Option<&'a str>,
    pub from_ms: Option<i64>,
    pub to_ms: Option<i64>,
    pub points: Option<usize>,
}

/// A page of the rows a query yields through the SQL route (C-100), in the order the query gives
/// them, with whether more follow.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PeerRows {
    #[serde(rename = "schema")]
    pub columns: Vec<PeerColumn>,
    pub rows: Vec<Vec<Value>>,
    pub truncated: bool,
}

/// A query for the SQL route: one SELECT, a page of its rows (`limit`, the instance's default of
/// 200 and its cap of 2 000, after `offset`), and the time it may run (at most and by default 30 s).
#[derive(Debug, Clone, Default)]
pub struct SqlQuery<'a> {
    pub sql: &'a str,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
    pub time_limit_ms: Option<u64>,
}

/// A tag written through the instance's switch: whether the plant's status for it is good, and
/// the status.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PeerWrite {
    #[serde(rename = "ok")]
    pub good: bool,
    #[serde(deserialize_with = "present")]
    pub status: Option<String>,
}

/// One line of a log as the peer kept it (C-102).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PeerLine {
    /// Its place in its log, from 0 at the session's start, one apart.
    pub seq: u64,
    pub arrival_ms: i64,
    /// The stamp parsed from it, on the store's axis.
    #[serde(deserialize_with = "present")]
    pub stamp_ms: Option<i64>,
    pub text: String,
    /// The capture rules that read it; none for a line no rule matches.
    pub rules: Vec<String>,
}

/// A log's kept lines, oldest first, with the oldest place still kept and the next place.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PeerLogLines {
    pub source: String,
    pub lines: Vec<PeerLine>,
    pub first_seq: u64,
    pub next_seq: u64,
}

/// What a log's line stream carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeerLineEvent {
    /// Lines, in their places' order, each once.
    Lines(Vec<PeerLine>),
    /// Lines the log let go before this reader read them, by count, where they were.
    Lost(u64),
}

/// A member of a shared instance, as the instance lists it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PeerMember {
    pub id: String,
    pub name: String,
    /// The member holds an arm of the switch.
    pub holds_arm: bool,
    pub joined_ms: i64,
}

/// A shared instance's own state (C-099): who serves, at which release, which project as which
/// digest, its members and its switch.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PeerInstance {
    pub pid: u32,
    pub portal_version: String,
    pub project_file: PathBuf,
    pub digest: String,
    pub started_ms: i64,
    /// The instance has decided to stop: it takes no member.
    pub stopping: bool,
    pub writes_armed: bool,
    /// The project's own position of the switch, under the members' holds.
    pub base_armed: bool,
    pub members: Vec<PeerMember>,
}

/// The answer to a member's arming hold: the switch now, the switch before the hold, and the
/// members holding it now.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PeerArming {
    pub armed: bool,
    pub was_armed: bool,
    pub held_by: Vec<String>,
}

/// A reader of another portal at `addr` (`host:port`, the tunnel's end on this machine).
#[derive(Debug, Clone)]
pub struct PeerClient {
    addr: String,
    timeout: Duration,
    token: Option<Arc<str>>,
}

impl PeerClient {
    pub fn new(addr: impl Into<String>) -> Self {
        PeerClient { addr: addr.into(), timeout: DEFAULT_TIMEOUT, token: None }
    }

    /// The time every call waits for its whole answer, and an event stream for its opening.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// The token every request carries (`Authorization: Bearer`), a shared instance's (C-101).
    pub fn with_token(mut self, token: impl Into<String>) -> Self {
        self.token = Some(Arc::from(token.into()));
        self
    }

    pub fn peer_addr(&self) -> &str {
        &self.addr
    }

    pub async fn snapshot(&self) -> Result<PeerSnapshot, PeerError> {
        PeerSnapshot::from_value(self.get_json("/api/session").await?)
    }

    /// The peer's series, sorted by source then series as it lists them.
    pub async fn series(&self) -> Result<Vec<PeerSeries>, PeerError> {
        field(self.get_json("/api/series").await?, "series")
    }

    pub async fn series_window(&self, w: &SeriesWindow<'_>) -> Result<PeerWindow, PeerError> {
        let mut q = Query::new("/api/series/data");
        q.text("source", w.source).text("series", w.series).opt_text("key", w.key);
        q.opt_num("from", w.from_ms).opt_num("to", w.to_ms).opt_num("points", w.points);
        shaped(self.get_json(&q.0).await?, "the window")
    }

    /// The peer's catalog: its base tables, its samples table and its views.
    pub async fn tables(&self) -> Result<Vec<PeerTable>, PeerError> {
        field(self.get_json("/api/tables").await?, "tables")
    }

    pub async fn table_page(&self, p: &TablePage<'_>) -> Result<PeerPage, PeerError> {
        let mut q = Query::new("/api/table/data");
        q.text("name", p.table).opt_num("from", p.from_ms).opt_num("to", p.to_ms);
        q.opt_num("limit", p.limit).opt_num("offset", p.offset);
        shaped(self.get_json(&q.0).await?, "the page")
    }

    /// A walk's page over a base table (C-041): exact while rows arrive and while the peer's
    /// window trims its oldest; a view and the samples are refused by the peer, 400.
    pub async fn table_walk(&self, w: &TableWalk<'_>) -> Result<PeerWalk, PeerError> {
        let mut q = Query::new("/api/table/data");
        q.text("name", w.table).opt_num("from", w.from_ms).opt_num("to", w.to_ms).opt_num("limit", w.limit);
        if let Some(c) = w.last_read {
            q.opt_num("last_ms", Some(c.index_ms)).opt_num("last_arrival", Some(c.arrival_ms)).opt_num("last_seq", Some(c.seq));
            q.text("last_source", &c.source).opt_text("last_key", c.key.as_deref());
        }
        shaped(self.get_json(&q.0).await?, "the walk")
    }

    pub async fn table_chart(&self, c: &TableChart<'_>) -> Result<PeerWindow, PeerError> {
        let mut q = Query::new("/api/table/data");
        q.text("name", c.table).text("y", c.y).opt_text("key", c.key);
        q.opt_num("from", c.from_ms).opt_num("to", c.to_ms).opt_num("points", c.points);
        shaped(self.get_json(&q.0).await?, "the chart")
    }

    /// One polled tag read on demand by the peer: a read, which its switch does not gate.
    pub async fn tag_read(&self, source: &str, tag: &str) -> Result<PeerTagRead, PeerError> {
        let mut q = Query::new("/api/opc/read");
        q.text("source", source).text("tag", tag);
        shaped(self.get_json(&q.0).await?, "the tag read")
    }

    /// One SELECT's page of rows through the read-only SQL route (C-100); a statement that is no
    /// single SELECT is refused by the peer with the engine's text.
    pub async fn sql(&self, q: &SqlQuery<'_>) -> Result<PeerRows, PeerError> {
        let mut body = serde_json::json!({ "sql": q.sql });
        for (name, v) in [("limit", q.limit.map(|v| v as u64)), ("offset", q.offset.map(|v| v as u64)), ("time_limit_ms", q.time_limit_ms)] {
            if let Some(v) = v {
                body[name] = Value::from(v);
            }
        }
        shaped(self.post_json("/api/sql", &body).await?, "the rows")
    }

    /// Write one writable tag through the peer's switch and whitelist, the value as text coerced
    /// to the tag's type by the peer. Refused by the peer (403 the switch off or the tag not
    /// writable, 503 never sent, 504 maybe seen) as its own error.
    pub async fn tag_write(&self, source: &str, tag: &str, value: &str) -> Result<PeerWrite, PeerError> {
        let body = serde_json::json!({ "source": source, "tag": tag, "value": value });
        shaped(self.post_json("/api/opc/write", &body).await?, "the write")
    }

    /// Compose and send one catalog message on a channel through the peer's switch; `to` a peer of
    /// the channel's, none for its one peer.
    pub async fn send(&self, source: &str, to: Option<u64>, message: &str, fields: &HashMap<String, String>) -> Result<(), PeerError> {
        let body = serde_json::json!({ "source": source, "to": to, "message": message, "fields": fields });
        self.post_json("/api/channels/send", &body).await.map(|_| ())
    }

    /// A shared instance's own state (C-099).
    pub async fn instance(&self) -> Result<PeerInstance, PeerError> {
        shaped(self.get_json("/api/instance").await?, "the instance")
    }

    /// A member's arming hold on a shared instance's switch (C-099): placed with `armed`,
    /// released without it. The switch is armed while the project arms it or any member holds.
    pub async fn arm(&self, member: &str, armed: bool) -> Result<PeerArming, PeerError> {
        let body = serde_json::json!({ "member": member, "armed": armed });
        shaped(self.post_json("/api/arming", &body).await?, "the arming")
    }

    /// Join a shared instance as a member named `name` (C-099): the membership is the answer the
    /// instance streams and this side holds open; it ends when the [`Membership`] is dropped, this
    /// process ends, or the instance goes. Needs a tokio runtime, whose task reads the stream.
    pub async fn join_as(&self, name: &str) -> Result<Membership, PeerError> {
        let body = serde_json::json!({ "name": name }).to_string();
        let (id, rest, body) = self
            .bounded(async {
                let mut answer = refused(self.request("POST", "/api/members", "application/x-ndjson", Some(body.as_bytes())).await?).await?;
                // The first line names the member; what came with it stays for the stream.
                let mut held = Vec::new();
                let newline = loop {
                    if let Some(i) = held.iter().position(|&b| b == b'\n') {
                        break i;
                    }
                    if held.len() > HEAD_LIMIT {
                        return Err(PeerError::TooLarge { limit: HEAD_LIMIT });
                    }
                    match answer.body.piece().await? {
                        Some(p) => held.extend_from_slice(&p),
                        None => return Err(PeerError::Closed),
                    }
                };
                let first = read_json(&held[..newline]).map_err(|e| PeerError::Shape(format!("the membership's first line: {e}")))?;
                let id = first.get("member").and_then(Value::as_str).ok_or_else(|| PeerError::Shape("the membership's first line names no member".into()))?.to_string();
                Ok((id, held.split_off(newline + 1), answer.body))
            })
            .await?;
        let (tx, rx) = tokio::sync::watch::channel(true);
        let task = tokio::spawn(async move {
            let mut body = body;
            drop(rest);
            // Every line the instance sends is a beat; silence past the limit, or the end, is the
            // instance gone.
            while let Ok(Ok(Some(_))) = tokio::time::timeout(MEMBER_SILENCE, body.piece()).await {}
            let _ = tx.send(false);
        });
        Ok(Membership { id, held: rx, task })
    }

    /// The peer's event stream, opened: its hello comes first.
    pub async fn event_stream(&self) -> Result<PeerEvents, PeerError> {
        Ok(PeerEvents { raw: self.stream("/events").await? })
    }

    /// A log's kept lines (C-102), matched or not: those after `after`, oldest first and at most
    /// `limit`, or with no `after` the newest `limit` (all kept with no limit).
    pub async fn log_lines(&self, log: &str, after: Option<u64>, limit: Option<usize>) -> Result<PeerLogLines, PeerError> {
        let mut q = Query::new("/api/log/lines");
        q.text("source", log).opt_num("after", after).opt_num("limit", limit);
        shaped(self.get_json(&q.0).await?, "the lines")
    }

    /// A log's lines as they come (C-102): first the kept lines after `after` (all kept with
    /// none), then each batch as the peer takes it.
    pub async fn log_stream(&self, log: &str, after: Option<u64>) -> Result<PeerLineStream, PeerError> {
        let mut q = Query::new("/api/log/events");
        q.text("source", log).opt_num("after", after);
        Ok(PeerLineStream { raw: self.stream(&q.0).await? })
    }

    async fn stream(&self, path: &str) -> Result<RawEvents, PeerError> {
        let answer = self.bounded(async { refused(self.open(path, "text/event-stream").await?).await }).await?;
        if !answer.content_type.as_deref().is_some_and(|t| t.starts_with("text/event-stream")) {
            return Err(PeerError::Shape("the event stream is not `text/event-stream`".into()));
        }
        Ok(RawEvents { body: answer.body, parser: SseParser::default(), ready: VecDeque::new(), silence: STREAM_SILENCE, done: false })
    }

    pub(crate) async fn get_json(&self, path: &str) -> Result<Value, PeerError> {
        self.bounded(async {
            let mut answer = refused(self.open(path, "application/json").await?).await?;
            let bytes = answer.body.whole().await?;
            read_json(&bytes).map_err(|e| PeerError::Shape(format!("{path}: {e}")))
        })
        .await
    }

    async fn post_json(&self, path: &str, body: &Value) -> Result<Value, PeerError> {
        let bytes = body.to_string();
        self.bounded(async {
            let mut answer = refused(self.request("POST", path, "application/json", Some(bytes.as_bytes())).await?).await?;
            let bytes = answer.body.whole().await?;
            read_json(&bytes).map_err(|e| PeerError::Shape(format!("{path}: {e}")))
        })
        .await
    }

    async fn bounded<T>(&self, call: impl std::future::Future<Output = Result<T, PeerError>>) -> Result<T, PeerError> {
        tokio::time::timeout(self.timeout, call).await.map_err(|_| PeerError::Timeout { addr: self.addr.clone(), ms: self.timeout.as_millis() })?
    }

    /// A GET of `path` on a connection of its own, its answer's head read and its body left on
    /// the socket.
    async fn open(&self, path: &str, accept: &str) -> Result<Answer, PeerError> {
        self.request("GET", path, accept, None).await
    }

    /// A request on a connection of its own, a JSON body with it when given, the token when the
    /// client has one; its answer's head read and its body left on the socket.
    async fn request(&self, method: &str, path: &str, accept: &str, body: Option<&[u8]>) -> Result<Answer, PeerError> {
        let mut headers = vec![("Accept".to_string(), accept.to_string())];
        if body.is_some() {
            headers.push(("Content-Type".to_string(), "application/json".to_string()));
        }
        self.send_request(method, path, &headers, body).await
    }

    /// Pass one request through to the peer as it came (C-105): `method`, `path_and_query` (from
    /// its `/`, its query as it was encoded), the caller's `headers` and `body`, the token of
    /// [`PeerClient::with_token`] added. The headers this client writes itself (the host, the
    /// token, the body's length, the connection's framing) are its own, the caller's of those names
    /// dropped; every other is written as given, an `Origin` among them, which a shared instance
    /// refuses (C-101). The answer comes back as it came ([`PeerForward`]), a refusal of the peer's
    /// as an answer like any other, its head within the client's time and its body piece by piece.
    /// Refused before anything is sent: a method that is no token, a path that does not start at
    /// `/` or holds a space or a control character, a header whose name is no token or whose value
    /// holds a line break or a NUL.
    pub async fn forward(&self, method: &str, path_and_query: &str, headers: &[(String, String)], body: &[u8]) -> Result<PeerForward, PeerError> {
        if !is_token(method) {
            return Err(PeerError::Request(format!("the method `{}` is no token", method.escape_debug())));
        }
        if !path_and_query.starts_with('/') || !path_and_query.bytes().all(|b| (0x21..=0x7e).contains(&b)) {
            return Err(PeerError::Request(format!("the path `{}` does not start at `/` or holds a space or a control character", path_and_query.escape_debug())));
        }
        let mut given = Vec::new();
        for (name, value) in headers {
            if !is_token(name) {
                return Err(PeerError::Request(format!("the header name `{}` is no token", name.escape_debug())));
            }
            if value.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0) {
                return Err(PeerError::Request(format!("the header `{name}` holds a line break or a NUL")));
            }
            if !OWN_HEADERS.contains(&name.to_ascii_lowercase().as_str()) {
                given.push((name.clone(), value.clone()));
            }
        }
        // A body's length is written whenever there is a body, or a method that carries one.
        let body = (!body.is_empty() || !matches!(method, "GET" | "HEAD")).then_some(body);
        let answer = self.bounded(self.send_request(method, path_and_query, &given, body)).await?;
        // The length is handed back where it framed the body; a body in chunks has none of its own
        // (a length beside the chunks is no length of the body's).
        let chunked = answer.body.framing == Framing::Chunked;
        let headers = answer
            .headers
            .into_iter()
            .filter(|(n, _)| {
                let n = n.to_ascii_lowercase();
                !FRAMING_HEADERS.contains(&n.as_str()) && !(chunked && n == "content-length")
            })
            .collect();
        Ok(PeerForward { status: answer.status, headers, body: answer.body, silence: STREAM_SILENCE })
    }

    /// A request on a connection of its own: the host, the connection's close, the token when the
    /// client has one, `headers`, and with a body its length; its answer's head read and its body
    /// left on the socket.
    async fn send_request(&self, method: &str, path: &str, headers: &[(String, String)], body: Option<&[u8]>) -> Result<Answer, PeerError> {
        let stream = TcpStream::connect(&self.addr).await.map_err(|source| PeerError::Connect { addr: self.addr.clone(), source })?;
        let _ = stream.set_nodelay(true);
        let (read_half, mut write_half) = stream.into_split();
        let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n", self.addr);
        if let Some(token) = &self.token {
            request.push_str(&format!("Authorization: Bearer {token}\r\n"));
        }
        for (name, value) in headers {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        if let Some(b) = body {
            request.push_str(&format!("Content-Length: {}\r\n", b.len()));
        }
        request.push_str("\r\n");
        write_half.write_all(request.as_bytes()).await.map_err(|e| PeerError::Link { addr: self.addr.clone(), text: e.to_string() })?;
        let payload = body.unwrap_or_default();
        let mut body = Body { addr: self.addr.clone(), reader: BufReader::new(Heard { inner: read_half, last: tokio::time::Instant::now() }), _writer: None, framing: Framing::ToEnd, left: 0, finished: false, line_buf: Vec::new(), crlf_due: false, trailers: false, trailer_len: 0, last_raw: 0 };
        // The body written while the answer is watched for (RFC 9112, 9.5), piece by piece, each
        // write cancel-safe so no byte is lost to a line that comes meanwhile: an interim answer
        // (a 1xx but a 101) is read past and the write goes on, its peer waiting for the body
        // (RFC 9110, 15.2); a refusal (a 4xx, a 5xx: a token, a size) stops it, the rest left
        // unsent; an answer of success that comes first has the body written to its end before
        // it is read, its peer reading it after; a write the peer cut short leaves its answer to
        // read.
        let mut early = None;
        let (mut sent, mut interim) = (0, None::<usize>);
        while sent < payload.len() {
            tokio::select! {
                biased;
                line = body.line() => match line {
                    Err(e) => {
                        early = Some(Err(e));
                        break;
                    }
                    // Inside an interim head, its lines to its blank line, bounded as a head is.
                    Ok(line) if interim.is_some() => interim = interim_line(interim, &line, body.last_raw)?,
                    Ok(line) if status_of(&line).is_some_and(is_interim) => interim = Some(body.last_raw),
                    Ok(line) => {
                        if status_of(&line).is_some_and(|s| s < 400) {
                            let _ = write_half.write_all(&payload[sent..]).await;
                        }
                        early = Some(Ok(line));
                        break;
                    }
                },
                written = write_half.write(&payload[sent..]) => match written {
                    Ok(n) if n > 0 => sent += n,
                    _ => break,
                },
            }
        }
        // An interim head the write's end came inside of: read to its blank line.
        while early.is_none() && interim.is_some() {
            let line = body.line().await?;
            interim = interim_line(interim, &line, body.last_raw)?;
        }
        body._writer = Some(write_half);
        // The silence starts at the request's end at the earliest: while the client wrote, its
        // peer was reading, not silent (a success answered on the head, its body read after).
        body.reader.get_mut().last = tokio::time::Instant::now();
        // An interim answer (a 1xx but a 101's switch) comes before the answer: its head is read
        // past, and the next is the answer's (RFC 9110, 15.2).
        let (status, content_type, length, chunked, all_headers) = loop {
            let status_line = match early.take() {
                Some(line) => line?,
                None => body.line().await?,
            };
            // The status line was the last read, whether during the write or here.
            let status_raw = body.last_raw;
            let Some(status) = status_of(&status_line) else {
                return Err(PeerError::Shape(format!("the status line `{status_line}`")));
            };
            let head = self.read_head(&mut body, status_raw).await?;
            if is_interim(status) {
                continue;
            }
            break (status, head.0, head.1, head.2, head.3);
        };
        // Chunks over a length, as HTTP/1.1 reads a message carrying both; else the length; else
        // the connection's end.
        match (chunked, length) {
            (true, _) => body.framing = Framing::Chunked,
            (false, Some(n)) => {
                body.framing = Framing::Length;
                body.left = n;
            }
            (false, None) => body.framing = Framing::ToEnd,
        }
        // An answer that has no body whatever its head says (RFC 9112, 6.3): to a HEAD, a 101's
        // switch (the only 1xx handed back), a 204 and a 304 end at their blank line.
        // The method as written: HTTP's methods are case-sensitive, and a `head` is not a HEAD.
        if method == "HEAD" || (100..200).contains(&status) || status == 204 || status == 304 {
            body.framing = Framing::Length;
            body.left = 0;
        }
        Ok(Answer { status, content_type, headers: all_headers, body })
    }
}

/// The code of an HTTP/1 status line, none for a line that is no status line.
fn status_of(line: &str) -> Option<u16> {
    let mut parts = line.splitn(3, ' ');
    let version = parts.next().unwrap_or_default();
    parts.next().and_then(|c| c.parse::<u16>().ok()).filter(|c| (100..600).contains(c) && version.starts_with("HTTP/1."))
}

/// An interim answer's code: a 1xx but a 101's switch, which ends the exchange's HTTP.
fn is_interim(status: u16) -> bool {
    (100..200).contains(&status) && status != 101
}

/// An interim head's next line read while the body is written: the head's bytes so far, none
/// once its blank line ends it, refused past the head's limit.
fn interim_line(so_far: Option<usize>, line: &str, raw: usize) -> Result<Option<usize>, PeerError> {
    let total = so_far.unwrap_or(0) + raw;
    if total > HEAD_LIMIT {
        return Err(PeerError::TooLarge { limit: HEAD_LIMIT });
    }
    Ok((!line.is_empty()).then_some(total))
}

impl PeerClient {
    /// One head's header lines after its status line (`head` bytes so far, as the peer wrote
    /// them), to its blank line, bounded by their bytes: its type, its length, whether its body
    /// comes in chunks, and every field as written, a line folded onto the next (obs-fold, RFC
    /// 9112, 5.2) joined to it by a space. Two lengths that differ frame no body (RFC 9112, 6.3)
    /// and are refused; equal ones are one length.
    #[allow(clippy::type_complexity)]
    async fn read_head(&self, body: &mut Body, mut head: usize) -> Result<(Option<String>, Option<u64>, bool, Vec<(String, String)>), PeerError> {
        let mut fields: Vec<(String, String)> = Vec::new();
        loop {
            let line = body.line().await?;
            head += body.last_raw;
            if head > HEAD_LIMIT {
                return Err(PeerError::TooLarge { limit: HEAD_LIMIT });
            }
            if line.is_empty() {
                break;
            }
            if line.starts_with([' ', '\t']) {
                let Some((_, value)) = fields.last_mut() else {
                    return Err(PeerError::Shape(format!("a folded line `{line}` before any field")));
                };
                *value = format!("{value} {}", line.trim()).trim().to_string();
                continue;
            }
            let Some((name, value)) = line.split_once(':') else {
                return Err(PeerError::Shape(format!("a header line `{line}`")));
            };
            fields.push((name.trim().to_string(), value.trim().to_string()));
        }
        let (mut content_type, mut length, mut chunked, mut all_headers) = (None, None, false, Vec::new());
        for (name, value) in fields {
            match name.to_ascii_lowercase().as_str() {
                "content-type" => content_type = Some(value.clone()),
                "content-length" => {
                    let n = value.parse::<u64>().map_err(|_| PeerError::Shape(format!("a content length `{value}`")))?;
                    match length {
                        Some(m) if m != n => return Err(PeerError::Shape(format!("two content lengths, {m} and {n}"))),
                        Some(_) => continue,
                        None => length = Some(n),
                    }
                }
                "transfer-encoding" => chunked = value.to_ascii_lowercase().split(',').any(|t| t.trim() == "chunked"),
                _ => {}
            }
            all_headers.push((name, value));
        }
        Ok((content_type, length, chunked, all_headers))
    }
}

/// The longest a membership's stream may stay silent: the instance beats every second, so five
/// silent seconds mean it is gone.
pub const MEMBER_SILENCE: Duration = Duration::from_secs(5);

/// A member's hold on a shared instance (C-099): the streamed answer held open. Dropping it
/// closes the connection, which is leaving: the instance releases the member's arming hold and,
/// when it was the last member, stops after its grace.
pub struct Membership {
    id: String,
    held: tokio::sync::watch::Receiver<bool>,
    task: tokio::task::JoinHandle<()>,
}

impl Membership {
    /// The member's id, which its arming hold names.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The instance still beats on the membership.
    pub fn is_held(&self) -> bool {
        *self.held.borrow()
    }

    /// Resolves once the instance has gone: its stream ended, broke, or fell silent.
    pub async fn ended(&self) {
        let mut held = self.held.clone();
        let _ = held.wait_for(|h| !*h).await;
    }
}

impl Drop for Membership {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl std::fmt::Debug for Membership {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Membership").field("id", &self.id).field("held", &self.is_held()).finish()
    }
}

/// An answer's head, and its body still on the socket.
struct Answer {
    status: u16,
    content_type: Option<String>,
    /// Every header line of the head, as the peer wrote it (its name's case kept, its value trimmed).
    headers: Vec<(String, String)>,
    body: Body,
}

/// A request's headers this client writes itself, never a caller's: the host it names, its token,
/// the body's length and the connection's framing.
const OWN_HEADERS: &[&str] = &["host", "authorization", "content-length", "transfer-encoding", "connection", "keep-alive", "proxy-connection", "te", "trailer", "upgrade", "expect"];

/// An answer's headers that frame its body on this one connection: not handed back, the body
/// handed over without its framing. `Content-Length` is the body's own length, the same however the
/// body is served again, and is handed back.
const FRAMING_HEADERS: &[&str] = &["transfer-encoding", "connection", "keep-alive", "proxy-connection", "te", "trailer", "upgrade"];

/// A header's name or a method: one token of HTTP's.
fn is_token(t: &str) -> bool {
    !t.is_empty() && t.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

/// An answer the peer gave to a request passed through (C-105), handed back as it came: its status,
/// its headers but those of the connection's framing (its `Content-Length`, the body's own length,
/// kept), and its body as the peer sends it, piece by piece, so a stream stays a stream; an answer
/// with no body whatever its head says (to a `HEAD`; a 1xx, a 204, a 304) ends at its head.
pub struct PeerForward {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    body: Body,
    silence: Duration,
}

impl PeerForward {
    /// The body's next piece as it arrives, none at its end. Cancel-safe: a call dropped while it
    /// waits loses no byte. A body silent past the silence ([`STREAM_SILENCE`] unless set),
    /// counted from its last byte across every call, is `Silent`; an event stream comments every
    /// five seconds.
    pub async fn next_piece(&mut self) -> Result<Option<Vec<u8>>, PeerError> {
        self.body.piece_heard(self.silence).await
    }

    /// The whole body, for an answer that ends, refused past [`ANSWER_LIMIT`].
    pub async fn whole(&mut self) -> Result<Vec<u8>, PeerError> {
        let mut out = Vec::new();
        while let Some(piece) = self.next_piece().await? {
            if out.len() + piece.len() > ANSWER_LIMIT {
                return Err(PeerError::TooLarge { limit: ANSWER_LIMIT });
            }
            out.extend_from_slice(&piece);
        }
        Ok(out)
    }

    /// The silence after which the body is taken for dead.
    pub fn with_silence(mut self, silence: Duration) -> Self {
        self.silence = silence;
        self
    }

    /// The silence after which the body is taken for dead, [`STREAM_SILENCE`] unless set.
    pub fn silence(&self) -> Duration {
        self.silence
    }
}

impl std::fmt::Debug for PeerForward {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PeerForward").field("status", &self.status).field("headers", &self.headers).finish()
    }
}

/// The instant a silence from `since` ends, none past the clock's reach: tokio rounds a deadline up
/// to its next millisecond, so one within a millisecond of the clock's end is none too, never a
/// panic in its timer.
fn silence_end(since: tokio::time::Instant, silence: Duration) -> Option<tokio::time::Instant> {
    let end = since.checked_add(silence)?;
    end.checked_add(Duration::from_millis(1))?;
    Some(end)
}

/// The answer's half of a connection, noting when the peer last gave a byte: the silence runs
/// from there whatever the byte, stamped as the socket gives it, not when a call reading it ends.
struct Heard<R> {
    inner: R,
    last: tokio::time::Instant,
}

impl<R: tokio::io::AsyncRead + Unpin> tokio::io::AsyncRead for Heard<R> {
    fn poll_read(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>, buf: &mut tokio::io::ReadBuf<'_>) -> std::task::Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        let polled = std::pin::Pin::new(&mut self.inner).poll_read(cx, buf);
        if matches!(polled, std::task::Poll::Ready(Ok(()))) && buf.filled().len() > before {
            self.last = tokio::time::Instant::now();
        }
        polled
    }
}

/// How an answer's body is framed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Framing {
    /// `Content-Length`: `left` bytes still to read.
    Length,
    /// `Transfer-Encoding: chunked`: `left` bytes still to read of the current chunk.
    Chunked,
    /// Neither: the body runs to the connection's end.
    ToEnd,
}

/// An answer's body on its socket, read so that a call dropped midway (a caller's timeout, a
/// `select!`) loses nothing: the bytes of a line read so far, a chunk's line end still owed and the
/// trailers being read are kept here, and a chunk's data is handed over before its line end is
/// waited for, so the next call goes on where the dropped one stopped.
struct Body {
    addr: String,
    reader: BufReader<Heard<tokio::net::tcp::OwnedReadHalf>>,
    /// The request's half of the connection, held while the answer is read, so the connection is
    /// never half closed under the peer.
    _writer: Option<tokio::net::tcp::OwnedWriteHalf>,
    framing: Framing,
    left: u64,
    finished: bool,
    line_buf: Vec<u8>,
    crlf_due: bool,
    trailers: bool,
    /// The trailers' bytes read so far, bounded together as a head is.
    trailer_len: usize,
    /// The bytes the last line took off the socket, its line end with them: a head's and the
    /// trailers' bounds count what the peer wrote, not the line's text.
    last_raw: usize,
}

impl Body {
    fn link(&self, text: impl Into<String>) -> PeerError {
        PeerError::Link { addr: self.addr.clone(), text: text.into() }
    }

    /// One line, its CRLF (or LF) dropped, at most [`HEAD_LIMIT`] long.
    async fn line(&mut self) -> Result<String, PeerError> {
        // The line's bytes gather in `line_buf`, which outlives a dropped call.
        let room = (HEAD_LIMIT as u64 + 2).saturating_sub(self.line_buf.len() as u64);
        let read = (&mut self.reader).take(room).read_until(b'\n', &mut self.line_buf).await;
        read.map_err(|e| self.link(e.to_string()))?;
        if !self.line_buf.ends_with(b"\n") {
            let partial = std::mem::take(&mut self.line_buf).len();
            return Err(if partial > HEAD_LIMIT {
                PeerError::TooLarge { limit: HEAD_LIMIT }
            } else if partial == 0 {
                self.link("the connection closed before the answer's end")
            } else {
                self.link("the connection closed inside a line")
            });
        }
        let mut raw = std::mem::take(&mut self.line_buf);
        self.last_raw = raw.len();
        raw.pop();
        if raw.ends_with(b"\r") {
            raw.pop();
        }
        // A byte that is no UTF-8 (obs-text, RFC 9110, 5.5) is U+FFFD in the text handed back: a
        // header's value is text in `PeerForward::headers`. DECISION PENDING (docs/questions.md
        // Q132): the values as the bytes the peer wrote.
        Ok(String::from_utf8_lossy(&raw).into_owned())
    }

    /// The body's next piece of data, none at its end.
    async fn piece(&mut self) -> Result<Option<Vec<u8>>, PeerError> {
        if self.finished {
            return Ok(None);
        }
        // The line end a chunk's data was handed over without.
        if self.crlf_due {
            if !self.line().await?.is_empty() {
                return Err(PeerError::Shape("a chunk not ended by its line end".into()));
            }
            self.crlf_due = false;
        }
        if self.framing == Framing::Chunked && self.left == 0 && !self.trailers {
            let line = self.line().await?;
            let size = line.split(';').next().unwrap_or_default().trim();
            let size = u64::from_str_radix(size, 16).map_err(|_| PeerError::Shape(format!("a chunk's size `{line}`")))?;
            if size == 0 {
                self.trailers = true;
            } else {
                self.left = size;
            }
        }
        if self.trailers {
            // The trailers, then the blank line that ends the message: bounded together as a head
            // is (RFC 9112, 7.1.2), so trailers that never end are refused, not read forever.
            loop {
                let line = self.line().await?;
                if line.is_empty() {
                    break;
                }
                self.trailer_len += self.last_raw;
                if self.trailer_len > HEAD_LIMIT {
                    return Err(PeerError::TooLarge { limit: HEAD_LIMIT });
                }
            }
            self.trailers = false;
            self.finished = true;
            return Ok(None);
        }
        if self.framing == Framing::Length && self.left == 0 {
            self.finished = true;
            return Ok(None);
        }
        let want = match self.framing {
            Framing::ToEnd => PIECE,
            _ => self.left.min(PIECE as u64) as usize,
        };
        let mut buf = vec![0u8; want];
        let n = self.reader.read(&mut buf).await.map_err(|e| self.link(e.to_string()))?;
        if n == 0 {
            if self.framing == Framing::ToEnd {
                self.finished = true;
                return Ok(None);
            }
            return Err(self.link(format!("the connection closed {} bytes short of the answer's end", self.left)));
        }
        buf.truncate(n);
        if self.framing != Framing::ToEnd {
            self.left -= n as u64;
            // The chunk's line end is read by the next call, so its data is never held across a
            // wait.
            self.crlf_due = self.framing == Framing::Chunked && self.left == 0;
        }
        Ok(Some(buf))
    }

    /// The body's next piece, or `Silent` once the peer has sent no byte for `silence`: counted
    /// from its last byte of any kind (a chunk's data, its size line, its line end, a trailer, the
    /// head), whether or not the call that read it finished, so a body whose framing trickles is
    /// heard and a caller dropping its calls more often than the silence still learns the link
    /// is gone. A silence too long to add to the clock is none: the body waits for its peer.
    /// Cancel-safe, as `piece` is.
    async fn piece_heard(&mut self, silence: Duration) -> Result<Option<Vec<u8>>, PeerError> {
        loop {
            let since = self.reader.get_ref().last;
            let Some(deadline) = silence_end(since, silence) else { return self.piece().await };
            match tokio::time::timeout_at(deadline, self.piece()).await {
                Ok(read) => return read,
                // A byte came while the piece was awaited: the silence runs again from it.
                Err(_) if self.reader.get_ref().last > since => continue,
                Err(_) => return Err(PeerError::Silent { ms: silence.as_millis() }),
            }
        }
    }

    /// The whole body, refused past [`ANSWER_LIMIT`] (a length past it before a byte is read).
    async fn whole(&mut self) -> Result<Vec<u8>, PeerError> {
        if self.framing == Framing::Length && self.left > ANSWER_LIMIT as u64 {
            return Err(PeerError::TooLarge { limit: ANSWER_LIMIT });
        }
        let mut out = Vec::new();
        while let Some(piece) = self.piece().await? {
            if out.len() + piece.len() > ANSWER_LIMIT {
                return Err(PeerError::TooLarge { limit: ANSWER_LIMIT });
            }
            out.extend_from_slice(&piece);
        }
        Ok(out)
    }
}

/// An answer that is no success, as the peer's own error: its status and the text of its
/// `{"error": ...}` body, else the body as it came.
async fn refused(mut answer: Answer) -> Result<Answer, PeerError> {
    if (200..300).contains(&answer.status) {
        return Ok(answer);
    }
    let bytes = answer.body.whole().await.unwrap_or_default();
    let text = read_json(&bytes)
        .ok()
        .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
        .unwrap_or_else(|| String::from_utf8_lossy(&bytes).into_owned());
    Err(PeerError::Status { code: answer.status, text })
}

/// An answer's body as JSON, every number read as its text says ([`json`]).
fn read_json(bytes: &[u8]) -> Result<Value, String> {
    json::parse(std::str::from_utf8(bytes).map_err(|_| "the answer is no UTF-8".to_string())?)
}

fn shaped<T: serde::de::DeserializeOwned>(v: Value, what: &str) -> Result<T, PeerError> {
    serde_json::from_value(v).map_err(|e| PeerError::Shape(format!("{what}: {e}")))
}

fn field<T: serde::de::DeserializeOwned>(mut v: Value, name: &str) -> Result<T, PeerError> {
    match v.get_mut(name) {
        Some(inner) => shaped(inner.take(), name),
        None => Err(PeerError::Shape(format!("no `{name}` in the answer"))),
    }
}

/// A path with its query, every value percent-encoded.
struct Query(String);

impl Query {
    fn new(path: &str) -> Self {
        Query(path.to_string())
    }

    fn text(&mut self, name: &str, value: &str) -> &mut Self {
        self.0.push(if self.0.contains('?') { '&' } else { '?' });
        self.0.push_str(name);
        self.0.push('=');
        for b in value.bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
                self.0.push(b as char);
            } else {
                self.0.push_str(&format!("%{b:02X}"));
            }
        }
        self
    }

    fn opt_text(&mut self, name: &str, value: Option<&str>) -> &mut Self {
        if let Some(v) = value {
            self.text(name, v);
        }
        self
    }

    fn opt_num(&mut self, name: &str, value: Option<impl std::fmt::Display>) -> &mut Self {
        if let Some(v) = value {
            self.text(name, &v.to_string());
        }
        self
    }
}

/// An open event stream of a peer.
pub struct PeerEvents {
    raw: RawEvents,
}

impl PeerEvents {
    /// The next event, cancel-safe: a call dropped while it waits (a caller's timeout) loses no
    /// byte of the stream, and the next call returns what was in flight. An error ends the stream (`Closed` when the peer ended it, `Silent` when
    /// nothing came for [`STREAM_SILENCE`], `Link` when the connection broke), and every later
    /// call answers `Closed`: a reader opens a new stream, whose hello says where the peer is, and
    /// reads the gap again by window. An event of a kind this reader does not know is skipped.
    pub async fn next_event(&mut self) -> Result<PeerEvent, PeerError> {
        self.raw.next_of(event_of).await
    }

    /// The silence after which the stream is taken for dead, [`STREAM_SILENCE`] unless set.
    pub fn with_silence(mut self, silence: Duration) -> Self {
        self.raw.silence = silence;
        self
    }
}

/// A log's open line stream (C-102).
pub struct PeerLineStream {
    raw: RawEvents,
}

impl PeerLineStream {
    /// The next lines, or a count of lines lost, cancel-safe, ending as [`PeerEvents`] ends.
    pub async fn next_lines(&mut self) -> Result<PeerLineEvent, PeerError> {
        self.raw.next_of(line_event_of).await
    }

    /// The silence after which the stream is taken for dead, [`STREAM_SILENCE`] unless set.
    pub fn with_silence(mut self, silence: Duration) -> Self {
        self.raw.silence = silence;
        self
    }
}

fn line_event_of(kind: &str, data: &str) -> Result<Option<PeerLineEvent>, PeerError> {
    match kind {
        "lines" => {
            #[derive(Deserialize)]
            struct Batch {
                lines: Vec<PeerLine>,
            }
            let b: Batch = json::parse(data).and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string())).map_err(|e| PeerError::Shape(format!("a lines event: {e}")))?;
            Ok(Some(PeerLineEvent::Lines(b.lines)))
        }
        "lost" => data.trim().parse().map(|n| Some(PeerLineEvent::Lost(n))).map_err(|_| PeerError::Shape(format!("a lost event: `{data}`"))),
        _ => Ok(None),
    }
}

/// An event stream's text read off its socket, its events handed over by kind and data.
struct RawEvents {
    body: Body,
    parser: SseParser,
    ready: VecDeque<(String, String)>,
    silence: Duration,
    done: bool,
}

impl RawEvents {
    /// The next event `of` reads, skipping those it does not know.
    async fn next_of<T>(&mut self, of: fn(&str, &str) -> Result<Option<T>, PeerError>) -> Result<T, PeerError> {
        loop {
            if self.done {
                return Err(PeerError::Closed);
            }
            if let Some((kind, data)) = self.ready.pop_front() {
                match of(&kind, &data) {
                    Ok(Some(e)) => return Ok(e),
                    Ok(None) => continue,
                    Err(e) => return self.end(e),
                }
            }
            let data = match self.body.piece_heard(self.silence).await {
                Ok(None) => return self.end(PeerError::Closed),
                Err(e) => return self.end(e),
                Ok(Some(data)) => data,
            };
            if let Err(e) = self.parser.push(&data, &mut self.ready) {
                return self.end(e);
            }
        }
    }

    fn end<T>(&mut self, e: PeerError) -> Result<T, PeerError> {
        self.done = true;
        Err(e)
    }
}

fn event_of(kind: &str, data: &str) -> Result<Option<PeerEvent>, PeerError> {
    match kind {
        "hello" => {
            let v = json::parse(data).map_err(|e| PeerError::Shape(format!("the hello: {e}")))?;
            PeerSnapshot::from_value(v).map(|s| Some(PeerEvent::Hello(s)))
        }
        "data" => {
            #[derive(Deserialize)]
            struct Frame {
                samples: Vec<PeerSample>,
            }
            let f: Frame = json::parse(data).and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string())).map_err(|e| PeerError::Shape(format!("a data event: {e}")))?;
            Ok(Some(PeerEvent::Data(f.samples)))
        }
        // `frames dropped: N`
        "lag" => data
            .rsplit(' ')
            .next()
            .and_then(|n| n.parse().ok())
            .map(|n| Some(PeerEvent::Lag(n)))
            .ok_or_else(|| PeerError::Shape(format!("a lag event: `{data}`"))),
        _ => Ok(None),
    }
}

/// The event stream's text (the WHATWG rules): lines end at LF, CRLF or a lone CR, even split
/// across reads; `event:` names the event, `data:` lines join with a line feed, one space after
/// the colon dropped; a line starting with `:` is a comment; a blank line dispatches an event
/// that has data, as `message` when unnamed.
#[derive(Default)]
struct SseParser {
    line: Vec<u8>,
    after_cr: bool,
    event: String,
    data: String,
    has_data: bool,
}

impl SseParser {
    fn push(&mut self, chunk: &[u8], out: &mut VecDeque<(String, String)>) -> Result<(), PeerError> {
        for &b in chunk {
            if std::mem::take(&mut self.after_cr) && b == b'\n' {
                continue;
            }
            match b {
                b'\r' => {
                    self.after_cr = true;
                    self.line_end(out);
                }
                b'\n' => self.line_end(out),
                _ => {
                    self.line.push(b);
                    if self.line.len() + self.data.len() > EVENT_LIMIT {
                        return Err(PeerError::TooLarge { limit: EVENT_LIMIT });
                    }
                }
            }
        }
        Ok(())
    }

    fn line_end(&mut self, out: &mut VecDeque<(String, String)>) {
        let raw = std::mem::take(&mut self.line);
        if raw.is_empty() {
            if self.has_data {
                let kind = std::mem::take(&mut self.event);
                out.push_back((if kind.is_empty() { "message".into() } else { kind }, std::mem::take(&mut self.data)));
            }
            self.event.clear();
            self.data.clear();
            self.has_data = false;
            return;
        }
        let line = String::from_utf8_lossy(&raw);
        if line.starts_with(':') {
            return;
        }
        let (name, value) = match line.split_once(':') {
            Some((n, v)) => (n, v.strip_prefix(' ').unwrap_or(v)),
            None => (&*line, ""),
        };
        match name {
            "event" => self.event = value.to_string(),
            "data" => {
                if self.has_data {
                    self.data.push('\n');
                }
                self.data.push_str(value);
                self.has_data = true;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(chunks: &[&[u8]]) -> Vec<(String, String)> {
        let mut p = SseParser::default();
        let mut out = VecDeque::new();
        for c in chunks {
            p.push(c, &mut out).unwrap();
        }
        out.into_iter().collect()
    }

    #[test]
    fn the_stream_s_text_is_read_by_its_rules_whatever_the_reads() {
        let ev = |k: &str, d: &str| (k.to_string(), d.to_string());
        // Every line ending, a comment, an unnamed event, data on two lines, a field without a
        // colon, the one space after the colon.
        let text: &[u8] = b": keep\r\nevent: hello\r\ndata: {\"a\":1}\r\n\r\nevent:lag\rdata:frames dropped: 3\r\rdata: x\ndata:  y\ndata\n\nid: 7\nretry: 5\n\n";
        let want = vec![ev("hello", "{\"a\":1}"), ev("lag", "frames dropped: 3"), ev("message", "x\n y\n")];
        assert_eq!(parse(&[text]), want);
        // Split at every byte, a CRLF and a UTF-8 character cut in two among them.
        let bytes: Vec<&[u8]> = text.chunks(1).collect();
        assert_eq!(parse(&bytes), want);
        let accented = "event: data\r\ndata: Supervisão\r\n\r\n".as_bytes();
        let cut = accented.iter().position(|&b| b == 0xC3).unwrap() + 1;
        assert_eq!(parse(&[&accented[..cut], &accented[cut..]]), vec![ev("data", "Supervisão")]);
        // An event never dispatched without its blank line, nor one with no data.
        assert_eq!(parse(&[b"event: hello\n\ndata: half".as_slice()]), vec![]);
    }

    #[test]
    fn an_event_past_its_limit_is_refused_before_it_ends() {
        let mut p = SseParser::default();
        let mut out = VecDeque::new();
        p.push(b"event: data\ndata: ", &mut out).unwrap();
        let piece = vec![b'x'; 1 << 20];
        let mut refused = None;
        for _ in 0..=(EVENT_LIMIT >> 20) {
            if let Err(e) = p.push(&piece, &mut out) {
                refused = Some(e);
                break;
            }
        }
        assert!(matches!(refused, Some(PeerError::TooLarge { limit: EVENT_LIMIT })), "{refused:?}");
        assert!(out.is_empty());
    }

    /// A silence too long to add to the clock is none, never a panic: the stream reads on and
    /// ends when its peer ends it.
    #[test]
    fn a_silence_past_the_clock_s_reach_is_none() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move {
                let (mut s, _) = listener.accept().await.unwrap();
                let mut head = [0u8; 4096];
                let _ = s.read(&mut head).await;
                let body = "event: data\ndata: {\"samples\":[{\"src\":\"s\",\"ser\":\"t\",\"k\":null,\"ms\":1,\"v\":1.5,\"n\":1}]}\n\n";
                let answer = format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n{body}", body.len());
                let _ = s.write_all(answer.as_bytes()).await;
            });
            let mut events = PeerClient::new(addr.to_string()).event_stream().await.unwrap().with_silence(Duration::MAX);
            assert!(matches!(events.next_event().await, Ok(PeerEvent::Data(s)) if s[0].index_ms == 1));
            assert!(matches!(events.next_event().await, Err(PeerError::Closed)));
        });
    }

    /// A silence ending within a millisecond of the clock's end is none, so the timer is never
    /// handed a deadline it cannot round up; one a millisecond further from it ends where it says,
    /// and a timer set on it waits without a panic.
    #[test]
    fn a_silence_ending_at_the_clock_s_edge_is_none() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let since = tokio::time::Instant::now();
            // The longest silence the clock can add to `since`, to the nanosecond.
            let (mut fits, mut over) = (Duration::ZERO, Duration::MAX);
            while over - fits > Duration::from_nanos(1) {
                let mid = fits + (over - fits) / 2;
                if since.checked_add(mid).is_some() { fits = mid } else { over = mid }
            }
            for edge in [fits, fits - Duration::from_nanos(999_999), fits - Duration::from_nanos(1)] {
                assert_eq!(silence_end(since, edge), None, "{edge:?}");
            }
            assert_eq!(silence_end(since, Duration::MAX), None);
            let near = fits - Duration::from_millis(1);
            assert_eq!(silence_end(since, near), Some(since + near));
            let waited = tokio::time::timeout(Duration::from_millis(50), tokio::time::timeout_at(since + near, std::future::pending::<()>())).await;
            assert!(waited.is_err(), "the far deadline still pending after 50 ms");
            assert_eq!(silence_end(since, Duration::from_millis(800)), Some(since + Duration::from_millis(800)));
        });
    }

    #[test]
    fn a_query_s_values_are_percent_encoded() {
        let mut q = Query::new("/api/series/data");
        q.text("source", "plc main").text("series", "a&b=c/ç").opt_text("key", None).opt_num("from", Some(-5)).opt_num("to", None::<i64>);
        assert_eq!(q.0, "/api/series/data?source=plc%20main&series=a%26b%3Dc%2F%C3%A7&from=-5");
    }

    #[test]
    fn a_lag_event_carries_its_count_and_an_unknown_event_is_skipped() {
        assert_eq!(event_of("lag", "frames dropped: 12").unwrap(), Some(PeerEvent::Lag(12)));
        assert!(matches!(event_of("lag", "frames dropped"), Err(PeerError::Shape(_))));
        assert_eq!(event_of("ping", "{}").unwrap(), None);
        assert!(matches!(event_of("data", "{\"samples\": 3}"), Err(PeerError::Shape(_))));
    }
}

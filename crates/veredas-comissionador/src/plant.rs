//! The engine's one door to portal (`docs/comissionador-plan.md`, "How a run meets the plant").
//!
//! A run asks the plant four things: the catalog of tables, the rows of a table in a window of the
//! store's axis, a write of one OPC UA tag, a send of one catalog message; and it reads the write
//! switch's position, setting it only by the arming its embedder hands it, for a run whose gated
//! writes the person confirmed (`docs/questions.md` Q314 (b)). [`LivePlant`] answers them over a
//! portal session held in this process (Q313 (c): in process first); [`InstancePlant`] answers
//! them through the project's shared portal instance on this host, joined as a member (C-207), the
//! second implementation of [`Plant`].

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

use veredas_portal::SeriesType;
use veredas_portal::peer::{Membership, PeerClient, PeerError, PeerInstance, PeerSnapshot, TablePage};
use veredas_portal::project::Project;
use veredas_portal::session::Live;
use veredas_portal::shared::{OpenOptions, SharedError};
use veredas_portal::store::RowsQuery;

use crate::eval::{Row, Value};

/// The page a row read takes at a time: the store's own cap.
const PAGE: usize = veredas_portal::store::MAX_PAGE;

/// A column of a table, with the type its cells read as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub ty: CellType,
}

/// What a cell reads as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellType {
    Int,
    Float,
    Bool,
    Text,
    Time,
}

/// A table a test may read: one with portal's time column.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub name: String,
    /// The value columns, the fixed ones (`source`, `key`, `index_ms`, `ts`, `arrival_ms`, `seq`)
    /// left out.
    pub columns: Vec<Column>,
}

/// Why the plant did not answer, or refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PlantError {
    /// The store did not answer a read.
    #[error("the store: {0}")]
    Store(String),
    /// A write or a send refused or failed, in portal's words.
    #[error("{0}")]
    Refused(String),
    /// A write that may or may not have reached the plant.
    #[error("{0}")]
    Unconfirmed(String),
    /// A write the plant received and refused, in its words.
    #[error("{0}")]
    Answered(String),
    /// A reading the tester's stop ended between its pages.
    #[error("stopped by the tester")]
    Stopped,
}

pub trait Plant {
    /// The portal session's name.
    fn name(&self) -> String;
    /// The store's axis now: the plant's local clock read as UTC.
    fn now_ms(&self) -> i64;
    /// Every table a test may read, by name.
    fn tables(&self) -> Result<Vec<Table>, PlantError>;
    /// The rows of `table` stamped in `(after, upto]`, oldest first.
    fn rows(&self, table: &Table, after: i64, upto: i64) -> Result<Vec<Row>, PlantError>;
    /// The same, `stop` looked at before each part of the reading (a page of portal's): `None`
    /// once it says to stop, so a long window's reading ends at the tester's word.
    fn rows_until(&self, table: &Table, after: i64, upto: i64, stop: &dyn Fn() -> bool) -> Result<Option<Vec<Row>>, PlantError> {
        if stop() { Ok(None) } else { self.rows(table, after, upto).map(Some) }
    }
    /// The latest value of `column` stamped at or before `at` (a hole read past), with its stamp.
    fn latest(&self, table: &Table, column: &str, at: i64) -> Result<Option<(i64, Value)>, PlantError>;
    /// The same, `stop` looked at before each part of the reading (a page of portal's):
    /// [`PlantError::Stopped`] once it says to stop, so a column empty over a long table is read
    /// back no further than the tester's word.
    fn latest_until(&self, table: &Table, column: &str, at: i64, stop: &dyn Fn() -> bool) -> Result<Option<(i64, Value)>, PlantError> {
        if stop() { Err(PlantError::Stopped) } else { self.latest(table, column, at) }
    }
    /// From which moment the session's store holds `table`'s rows whole, when the embedder said so
    /// (the point its sources' start read from): a replay's window opening before it is refused.
    fn rows_from(&self, _table: &str) -> Option<i64> {
        None
    }
    /// From which moment the session's store holds the latest value of `table.column` whole, when
    /// the embedder said so (a source's first row holding a value of it, past the point its start
    /// read from): a replay's window opening before it, for a value the test reads, is refused.
    fn values_from(&self, _table: &str, _column: &str) -> Option<i64> {
        None
    }
    /// Whether portal's write switch is armed.
    fn armed(&self) -> bool;
    /// Whether a run may arm the switch for itself: the embedder handed the plant the way.
    fn can_arm(&self) -> bool {
        false
    }
    /// Arm or disarm the switch by the way the embedder handed, for a run whose gated writes the
    /// person confirmed (Q314 (b)); nothing when none was handed.
    fn set_armed(&self, _armed: bool) {}
    /// What else the armed switch lets reach the plant, which the person confirms with the test's
    /// writes: the session's own automatic sends (a channel's replies), as the embedder rendered
    /// them (Q321).
    fn also_armed(&self) -> Vec<String> {
        Vec::new()
    }
    /// Whether `table.column` is an OPC UA tag the session marks writable.
    fn writable(&self, table: &str, column: &str) -> bool;
    /// Whether `channel` is a channel of the session with `message` in its catalog.
    fn sendable(&self, channel: &str, message: &str) -> bool;
    /// Write one tag: the plant's answer, as text, on success.
    fn write(&self, table: &str, column: &str, value: &Value) -> Result<String, PlantError>;
    /// Send one catalog message.
    fn send(&self, channel: &str, message: &str, fields: Vec<(String, String)>) -> Result<(), PlantError>;
}

/// A portal session in this process.
pub struct LivePlant {
    live: Arc<Live>,
    runtime: tokio::runtime::Runtime,
    /// The embedder's way to arm and disarm the session's switch, when it handed one.
    arming: Option<Box<dyn Fn(bool)>>,
    /// The session's automatic sends the armed switch lets through, as the embedder rendered them.
    also: Vec<String>,
    /// From which moment the store holds each table's rows whole, by its name in ASCII lower case,
    /// as the embedder said.
    from: BTreeMap<String, i64>,
    /// From which moment it holds each column's latest value whole, by table and column.
    values: BTreeMap<(String, String), i64>,
}

impl LivePlant {
    pub fn new(live: Arc<Live>) -> Result<LivePlant, PlantError> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| PlantError::Store(format!("no runtime for the writes: {e}")))?;
        Ok(LivePlant { live, runtime, arming: None, also: Vec::new(), from: BTreeMap::new(), values: BTreeMap::new() })
    }

    /// The same, with the embedder's way to arm and disarm the session's switch (its session's
    /// own), which a run whose gated writes the person confirmed uses for itself, and the session's
    /// automatic sends the armed switch lets through too, which the person confirms with them.
    pub fn with_arming(live: Arc<Live>, arming: Box<dyn Fn(bool)>, also: Vec<String>) -> Result<LivePlant, PlantError> {
        let mut p = LivePlant::new(live)?;
        p.arming = Some(arming);
        p.also = also;
        Ok(p)
    }

    /// For each column of `table`, the stamp of the oldest row `source` gave holding a value of it,
    /// read from the oldest page up until every column has one; a column it gave no value of left
    /// out.
    ///
    /// The walk keeps to the rows stamped up to the present it began at, which rows written after
    /// do not shift (pages count from the newest), and is walked again when that set's count moved
    /// meanwhile (a late line among it); a set that keeps moving is a fault, never a looser answer.
    pub fn first_values(&self, table: &Table, source: &str) -> Result<BTreeMap<String, i64>, PlantError> {
        let bound = self.now_ms();
        let count = RowsQuery { from_ms: None, to_ms: Some(bound), limit: 1, offset: 0 };
        for _ in 0..3 {
            let mut first = BTreeMap::new();
            let (_, total) = self.page(table, &count)?;
            let mut end = usize::try_from(total).unwrap_or(usize::MAX);
            while end > 0 && first.len() < table.columns.len() {
                let start = end.saturating_sub(PAGE);
                let (rows, _) = self.page(table, &RowsQuery { from_ms: None, to_ms: Some(bound), limit: end - start, offset: start })?;
                // A page newest first: its rows walked from the last, the oldest.
                for r in rows.iter().rev().filter(|r| r.source == source) {
                    for (column, value) in &r.columns {
                        if value.is_some() && !first.contains_key(column) {
                            first.insert(column.clone(), r.time_ms);
                        }
                    }
                }
                end = start;
            }
            if self.page(table, &count)?.1 == total {
                return Ok(first);
            }
        }
        Err(PlantError::Store(format!("`{}` kept changing below the present while its first values were read", table.name)))
    }

    /// The plant told from which moment the session's store holds each table's rows whole (the
    /// point its sources' start read from), so a replay over a window before it is refused.
    pub fn with_rows_from(mut self, from: BTreeMap<String, i64>) -> LivePlant {
        self.from = from.into_iter().map(|(t, at)| (t.to_ascii_lowercase(), at)).collect();
        self
    }

    /// The plant told from which moment the store holds each column's latest value whole.
    pub fn with_values_from(mut self, values: BTreeMap<(String, String), i64>) -> LivePlant {
        self.values = values.into_iter().map(|((t, c), at)| ((t.to_ascii_lowercase(), c), at)).collect();
        self
    }

    /// The OPC UA source and the tag's node id text of a writable column.
    fn tag(&self, table: &str, column: &str) -> Option<(String, String, SeriesType)> {
        for s in &self.live.sources {
            let Some(spec) = self.live.opc_spec(&s.id) else { continue };
            for rule in &spec.rules {
                if rule.name != table {
                    continue;
                }
                if let Some(t) = rule.tags.iter().find(|t| t.series == column && t.writable) {
                    return Some((s.id.clone(), t.raw.clone(), t.ty));
                }
            }
        }
        None
    }
}

/// The fixed columns of every base table.
const FIXED: [&str; 6] = ["source", "key", "index_ms", "ts", "arrival_ms", "seq"];

fn cell_type(data_type: &str) -> Option<CellType> {
    let t = data_type.to_ascii_uppercase();
    Some(if t == "BOOLEAN" {
        CellType::Bool
    } else if t.starts_with("TIMESTAMP") || t == "DATE" {
        CellType::Time
    } else if ["TINYINT", "SMALLINT", "INTEGER", "BIGINT", "HUGEINT", "UTINYINT", "USMALLINT", "UINTEGER", "UBIGINT"].contains(&t.as_str()) {
        CellType::Int
    } else if t == "DOUBLE" || t == "FLOAT" || t.starts_with("DECIMAL") {
        CellType::Float
    } else if t == "VARCHAR" {
        CellType::Text
    } else {
        return None;
    })
}

fn cell(v: &serde_json::Value, ty: CellType) -> Option<Value> {
    match (ty, v) {
        (_, serde_json::Value::Null) => None,
        (CellType::Int, serde_json::Value::Number(n)) => n.as_i64().map(Value::Int),
        (CellType::Float, serde_json::Value::Number(n)) => n.as_f64().map(Value::Float),
        (CellType::Bool, serde_json::Value::Bool(b)) => Some(Value::Bool(*b)),
        (CellType::Time, serde_json::Value::Number(n)) => n.as_i64().map(Value::Time),
        (CellType::Text, serde_json::Value::String(s)) => Some(Value::Text(Arc::from(s.as_str()))),
        (_, other) => Some(Value::Text(Arc::from(other.to_string()))),
    }
}

impl LivePlant {
    /// A page of `table` newest first, as rows.
    fn page(&self, table: &Table, q: &RowsQuery) -> Result<(Vec<Row>, u64), PlantError> {
        let page = self.live.store.query_rows(&table.name, q).map_err(|e| PlantError::Store(e.to_string()))?;
        let names: Vec<&str> = page.columns.iter().map(|c| c.name.as_str()).collect();
        Ok((rows_of(table, &names, &page.rows), page.total))
    }
}

/// A page's rows as the engine reads them: `names` the page's columns in order, `rows` its cells as
/// portal serves them, in process or over its interface alike.
fn rows_of(table: &Table, names: &[&str], rows: &[Vec<serde_json::Value>]) -> Vec<Row> {
    let at = |name: &str| names.iter().position(|c| *c == name);
    let (i_index, i_arr, i_src, i_key, i_seq) = (at("index_ms"), at("arrival_ms"), at("source"), at("key"), at("seq"));
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let get = |i: Option<usize>| i.and_then(|i| r.get(i));
        let num = |i: Option<usize>| get(i).and_then(|v| v.as_i64()).unwrap_or(0);
        let text = |i: Option<usize>| get(i).and_then(|v| v.as_str()).map(str::to_string);
        let mut columns = Vec::with_capacity(table.columns.len());
        for c in &table.columns {
            let v = at(&c.name).and_then(|i| r.get(i)).and_then(|v| cell(v, c.ty));
            columns.push((c.name.clone(), v));
        }
        out.push(Row {
            table: table.name.clone(),
            time_ms: num(i_index),
            arrival_ms: num(i_arr),
            source: text(i_src).unwrap_or_default(),
            key: text(i_key),
            seq: num(i_seq),
            columns,
        });
    }
    out
}

/// The rows of `table` stamped in `(after, upto]`, oldest first, read a page at a time through
/// `page` (newest first), `stop` looked at before each page: `None` once it says to stop.
fn rows_in(page: &dyn Fn(&RowsQuery) -> Result<(Vec<Row>, u64), PlantError>, after: i64, upto: i64, stop: &dyn Fn() -> bool) -> Result<Option<Vec<Row>>, PlantError> {
    if upto <= after {
        return Ok(if stop() { None } else { Some(Vec::new()) });
    }
    let mut out = Vec::new();
    let mut offset = 0;
    loop {
        if stop() {
            return Ok(None);
        }
        let q = RowsQuery { from_ms: Some(after + 1), to_ms: Some(upto), limit: PAGE, offset };
        let (rows, total) = page(&q)?;
        let n = rows.len();
        out.extend(rows);
        offset += n;
        if n == 0 || offset as u64 >= total {
            break;
        }
    }
    out.reverse();
    Ok(Some(out))
}

/// The latest value of `column` stamped at or before `at`, read through `page`: newest first, a
/// page of 64 rows, each next page twice the last up to portal's largest, so a value near the
/// moment is found at once and a column empty over the table is read back in a few pages, each
/// page a query over the table (C-202's trap); `stop` looked at before each.
fn latest_in(page: &dyn Fn(&RowsQuery) -> Result<(Vec<Row>, u64), PlantError>, column: &str, at: i64, stop: &dyn Fn() -> bool) -> Result<Option<(i64, Value)>, PlantError> {
    let (mut offset, mut limit) = (0, 64);
    loop {
        if stop() {
            return Err(PlantError::Stopped);
        }
        let q = RowsQuery { from_ms: None, to_ms: Some(at), limit, offset };
        limit = (limit * 2).min(PAGE);
        let (rows, total) = page(&q)?;
        for r in &rows {
            if let Some(Some(v)) = r.field(column) {
                return Ok(Some((r.time_ms, v)));
            }
        }
        offset += rows.len();
        if rows.is_empty() || offset as u64 >= total {
            return Ok(None);
        }
    }
}

/// A table of the catalog a test may read: not the samples table, and holding portal's time column;
/// its value columns typed, the fixed ones left out.
fn readable(name: String, kind: &str, columns: &[(&str, &str)]) -> Option<Table> {
    (kind != "samples" && columns.iter().any(|(c, _)| *c == "index_ms")).then(|| Table {
        name,
        columns: columns
            .iter()
            .filter(|(c, _)| !FIXED.contains(c))
            .filter_map(|(c, ty)| cell_type(ty).map(|ty| Column { name: c.to_string(), ty }))
            .collect(),
    })
}

/// A value as the text a tag's write carries: a truth as 1 or 0, a whole number for an integer tag
/// as an integer; portal coerces it to the tag's type.
fn write_text(value: &Value, int: bool) -> String {
    match value {
        Value::Bool(b) => (if *b { "1" } else { "0" }).to_string(),
        Value::Float(x) if int && x.fract() == 0.0 => format!("{}", *x as i64),
        v => v.to_string(),
    }
}

impl Plant for LivePlant {
    fn name(&self) -> String {
        self.live.name.clone()
    }

    fn now_ms(&self) -> i64 {
        veredas_portal::serve::store_now_ms()
    }

    fn tables(&self) -> Result<Vec<Table>, PlantError> {
        let infos = self.live.store.list_tables().map_err(|e| PlantError::Store(e.to_string()))?;
        Ok(infos
            .into_iter()
            .filter_map(|t| {
                let columns: Vec<(&str, &str)> = t.columns.iter().map(|c| (c.name.as_str(), c.data_type.as_str())).collect();
                readable(t.name.clone(), t.kind.as_str(), &columns)
            })
            .collect())
    }

    fn rows(&self, table: &Table, after: i64, upto: i64) -> Result<Vec<Row>, PlantError> {
        Ok(self.rows_until(table, after, upto, &|| false)?.unwrap_or_default())
    }

    fn rows_until(&self, table: &Table, after: i64, upto: i64, stop: &dyn Fn() -> bool) -> Result<Option<Vec<Row>>, PlantError> {
        rows_in(&|q| self.page(table, q), after, upto, stop)
    }

    fn latest(&self, table: &Table, column: &str, at: i64) -> Result<Option<(i64, Value)>, PlantError> {
        self.latest_until(table, column, at, &|| false)
    }

    fn latest_until(&self, table: &Table, column: &str, at: i64, stop: &dyn Fn() -> bool) -> Result<Option<(i64, Value)>, PlantError> {
        latest_in(&|q| self.page(table, q), column, at, stop)
    }

    fn armed(&self) -> bool {
        self.live.writes_armed()
    }

    fn rows_from(&self, table: &str) -> Option<i64> {
        self.from.get(&table.to_ascii_lowercase()).copied()
    }

    fn values_from(&self, table: &str, column: &str) -> Option<i64> {
        self.values.get(&(table.to_ascii_lowercase(), column.to_string())).copied()
    }

    fn can_arm(&self) -> bool {
        self.arming.is_some()
    }

    fn set_armed(&self, armed: bool) {
        if let Some(arm) = &self.arming {
            arm(armed);
        }
    }

    fn also_armed(&self) -> Vec<String> {
        self.also.clone()
    }

    fn writable(&self, table: &str, column: &str) -> bool {
        self.tag(table, column).is_some()
    }

    fn sendable(&self, channel: &str, message: &str) -> bool {
        self.live.channel_handle(channel).is_some_and(|h| h.tables().iter().any(|t| t.name == message))
    }

    fn write(&self, table: &str, column: &str, value: &Value) -> Result<String, PlantError> {
        let Some((source, raw, ty)) = self.tag(table, column) else {
            return Err(PlantError::Refused(format!("`{table}.{column}` is not a writable tag in this session")));
        };
        let text = write_text(value, ty == SeriesType::Int);
        let variant = veredas_portal::serve::coerce(&text, ty).map_err(PlantError::Refused)?;
        let handle = self.live.opc_handle(&source).ok_or_else(|| PlantError::Refused(format!("`{source}` is no OPC source of this session")))?;
        let answer = self.runtime.block_on(handle.write_tags(vec![(raw, variant)]));
        match answer {
            Ok(statuses) if statuses.iter().all(|s| s.is_good()) => Ok(statuses.first().map(|s| s.to_string()).unwrap_or_default()),
            Ok(statuses) => Err(PlantError::Answered(format!(
                "the plant answered {}",
                statuses.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ")
            ))),
            // Portal's own reading of a refusal: 504 is a write that may have reached the plant.
            Err(e) if veredas_portal::serve::refused_code(&e) == 504 => Err(PlantError::Unconfirmed(e.to_string())),
            Err(e) => Err(PlantError::Refused(e.to_string())),
        }
    }

    fn send(&self, channel: &str, message: &str, fields: Vec<(String, String)>) -> Result<(), PlantError> {
        let handle = self.live.channel_handle(channel).ok_or_else(|| PlantError::Refused(format!("`{channel}` is no channel of this session")))?;
        let fields: HashMap<String, String> = fields.into_iter().collect();
        handle.send(None, message, fields).map_err(|e| PlantError::Refused(e.to_string()))
    }
}

/// The name a live run joins its project's shared instance as.
pub const MEMBER: &str = "comissionador";

/// How long a run waits for the instance's answer to one call: past the plant's own bound on a
/// write (portal's OPC UA worker gives one 10 s from when it takes it, behind a poll in flight), so
/// the instance's answer to a write that may have reached the plant is read, never cut short.
const CALL_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// A project's shared portal instance on this host, joined for a live run as the member [`MEMBER`]
/// (C-207; `docs/comissionador-plan.md`, "A live run joins the project's shared instance"): the
/// instance running for the project, or one started from portal's executable. The run reads the
/// catalog and the rows through it and writes and sends through its switch, which it arms only by a
/// member's hold of its own; the plant dropped, the run leaves, its hold released with it.
pub struct InstancePlant {
    /// Leaving is dropping it, before the runtime its stream runs on.
    membership: Option<Membership>,
    client: PeerClient,
    /// Its one worker reads the membership's stream while the run waits between its reads.
    runtime: tokio::runtime::Runtime,
    joined: PeerInstance,
    started_here: bool,
    edited: bool,
    name: String,
    /// The switch's position as the project file the run read arms it: what the run's confirmation
    /// is decided on, whatever the instance runs.
    file_armed: bool,
    /// The tags the project marks writable, by table and column: the source, the node id, and
    /// whether the tag is an integer.
    tags: BTreeMap<(String, String), (String, String, bool)>,
    /// Each channel's catalog messages, by channel.
    messages: BTreeSet<(String, String)>,
    also: Vec<String>,
}

/// Why a run did not join its project's instance, in portal's words; `edited`, the digest the
/// instance runs, when portal found the files other than what the instance runs (joined only with
/// `--join-edited`), so a screen can offer that choice (C-209) and the run can tell an instance that
/// runs the files it read itself (C-207).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{text}")]
pub struct JoinRefused {
    pub edited: Option<String>,
    pub text: String,
}

/// A refusal of the instance's, in its own words: a call it answered with a status, its text alone
/// (504, a write that may have reached the plant). A write or a send (`what`) that left for the
/// instance and got no answer (the wait passed, the link broke) may have reached the plant as well;
/// one that never reached the instance did not.
fn instance_error(e: PeerError, what: &str) -> PlantError {
    match e {
        PeerError::Status { code: 504, text } => PlantError::Unconfirmed(text),
        PeerError::Status { text, .. } => PlantError::Refused(text),
        e @ (PeerError::Timeout { .. } | PeerError::Link { .. } | PeerError::Closed) if !what.is_empty() => PlantError::Unconfirmed(format!("the {what} may have reached the plant: {e}")),
        other => PlantError::Refused(other.to_string()),
    }
}

impl InstancePlant {
    /// Join `project_file`'s shared instance as [`MEMBER`], or start it with `portal_exe` (portal's
    /// executable of this release) and join it. `project` is the project as the run read it: the
    /// tags it marks writable and its channels' messages, which the instance does not serve; `read`
    /// the digest of its files as the run read them (`None` when they no longer read), the instance
    /// edited when it runs another or that is unknown. Refused
    /// in portal's words: an instance of another release, one running the project as it was before
    /// an edit unless `join_edited`, one that could not start, none answering, a host with none
    /// (Windows, portal's P-024).
    pub fn join(project_file: &Path, project: &Project, read: Option<&str>, portal_exe: &Path, join_edited: bool, also: Vec<String>) -> Result<InstancePlant, JoinRefused> {
        let refused = |text: String| JoinRefused { edited: None, text };
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("comissionador-portal")
            .enable_all()
            .build()
            .map_err(|e| refused(format!("no runtime for the instance: {e}")))?;
        let mut opts = OpenOptions::new(MEMBER);
        opts.join_edited = join_edited;
        let joined = runtime
            .block_on(veredas_portal::shared::open(project_file, portal_exe, &opts))
            .map_err(|e| JoinRefused { edited: if let SharedError::Edited { theirs, .. } = &e { Some(theirs.clone()) } else { None }, text: e.to_string() })?;
        let name = runtime.block_on(joined.client.snapshot()).map_err(|e| refused(e.to_string()))?.session_name;
        let edited = read.is_none_or(|digest| digest != joined.instance.digest);
        let mut tags = BTreeMap::new();
        for source in &project.opc {
            for rule in &source.rules {
                for tag in rule.tags.iter().filter(|t| t.writable && !t.series.trim().is_empty()) {
                    tags.insert(
                        (rule.name.trim().to_string(), tag.series.trim().to_string()),
                        (source.source_id.trim().to_string(), tag.node_id.trim().to_string(), tag.ty.trim().eq_ignore_ascii_case("int")),
                    );
                }
            }
        }
        let messages = project
            .channels
            .iter()
            .flat_map(|ch| ch.catalog.messages.iter().map(|m| (ch.source_id.trim().to_string(), m.name.clone())))
            .collect();
        Ok(InstancePlant {
            membership: Some(joined.membership),
            client: joined.client.with_timeout(CALL_WAIT),
            runtime,
            joined: joined.instance,
            started_here: joined.started_here,
            edited,
            name,
            file_armed: project.writes_armed(),
            tags,
            messages,
            also,
        })
    }

    /// The instance as it answered when the run joined it.
    pub fn joined(&self) -> &PeerInstance {
        &self.joined
    }

    /// This run started the instance.
    pub fn started_here(&self) -> bool {
        self.started_here
    }

    /// The instance runs the project as it was before an edit, joined by the tester's choice.
    pub fn edited(&self) -> bool {
        self.edited
    }

    /// The instance's state now: its members, its switch and who holds it.
    pub fn instance(&self) -> Result<PeerInstance, PlantError> {
        self.runtime.block_on(self.client.instance()).map_err(|e| instance_error(e, ""))
    }

    /// The instance's session now, its sources' health as served among it.
    pub fn snapshot(&self) -> Result<PeerSnapshot, PlantError> {
        self.runtime.block_on(self.client.snapshot()).map_err(|e| instance_error(e, ""))
    }

    /// The membership still holds: the instance beats on it.
    pub fn is_member(&self) -> bool {
        self.membership.as_ref().is_some_and(Membership::is_held)
    }

    /// A page of `table` newest first, as rows.
    fn page(&self, table: &Table, q: &RowsQuery) -> Result<(Vec<Row>, u64), PlantError> {
        let p = TablePage { table: &table.name, from_ms: q.from_ms, to_ms: q.to_ms, limit: Some(q.limit), offset: Some(q.offset) };
        let page = self.runtime.block_on(self.client.table_page(&p)).map_err(|e| PlantError::Store(e.to_string()))?;
        let names: Vec<&str> = page.columns.iter().map(|c| c.name.as_str()).collect();
        Ok((rows_of(table, &names, &page.rows), page.total))
    }
}

impl Drop for InstancePlant {
    fn drop(&mut self) {
        // Leaving: the membership's connection closed, the instance lets the member go and its hold
        // with it.
        drop(self.membership.take());
    }
}

impl Plant for InstancePlant {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn now_ms(&self) -> i64 {
        // The instance runs on this host: its clock is this one.
        veredas_portal::serve::store_now_ms()
    }

    fn tables(&self) -> Result<Vec<Table>, PlantError> {
        let tables = self.runtime.block_on(self.client.tables()).map_err(|e| PlantError::Store(e.to_string()))?;
        Ok(tables
            .into_iter()
            .filter_map(|t| {
                let columns: Vec<(&str, &str)> = t.columns.iter().map(|c| (c.name.as_str(), c.ty.as_str())).collect();
                readable(t.name.clone(), &t.kind, &columns)
            })
            .collect())
    }

    fn rows(&self, table: &Table, after: i64, upto: i64) -> Result<Vec<Row>, PlantError> {
        Ok(self.rows_until(table, after, upto, &|| false)?.unwrap_or_default())
    }

    fn rows_until(&self, table: &Table, after: i64, upto: i64, stop: &dyn Fn() -> bool) -> Result<Option<Vec<Row>>, PlantError> {
        rows_in(&|q| self.page(table, q), after, upto, stop)
    }

    fn latest(&self, table: &Table, column: &str, at: i64) -> Result<Option<(i64, Value)>, PlantError> {
        self.latest_until(table, column, at, &|| false)
    }

    fn latest_until(&self, table: &Table, column: &str, at: i64, stop: &dyn Fn() -> bool) -> Result<Option<(i64, Value)>, PlantError> {
        latest_in(&|q| self.page(table, q), column, at, stop)
    }

    /// The switch armed by the project: by the file the run read and by the project the instance
    /// runs, both (one and the same unless the run joined an edited project by choice). What a run
    /// must be confirmed for is the test's and the project's alone, never another member's hold,
    /// which may go mid-run: a project's arming that the file and the instance do not share counts
    /// for none, so the run is asked for its confirmation and holds the switch itself.
    fn armed(&self) -> bool {
        self.file_armed && self.joined.base_armed
    }

    fn can_arm(&self) -> bool {
        true
    }

    /// The run's own hold, placed or released through the instance's route behind its token.
    fn set_armed(&self, armed: bool) {
        if let Some(m) = &self.membership {
            let _ = self.runtime.block_on(self.client.arm(m.id(), armed));
        }
    }

    fn also_armed(&self) -> Vec<String> {
        self.also.clone()
    }

    fn writable(&self, table: &str, column: &str) -> bool {
        self.tags.contains_key(&(table.to_string(), column.to_string()))
    }

    fn sendable(&self, channel: &str, message: &str) -> bool {
        self.messages.contains(&(channel.to_string(), message.to_string()))
    }

    fn write(&self, table: &str, column: &str, value: &Value) -> Result<String, PlantError> {
        let Some((source, node, int)) = self.tags.get(&(table.to_string(), column.to_string())) else {
            return Err(PlantError::Refused(format!("`{table}.{column}` is not a writable tag in this session")));
        };
        match self.runtime.block_on(self.client.tag_write(source, node, &write_text(value, *int))) {
            Ok(w) if w.good => Ok(w.status.unwrap_or_default()),
            Ok(w) => Err(PlantError::Answered(format!("the plant answered {}", w.status.unwrap_or_default()))),
            Err(e) => Err(instance_error(e, "write")),
        }
    }

    fn send(&self, channel: &str, message: &str, fields: Vec<(String, String)>) -> Result<(), PlantError> {
        let fields: HashMap<String, String> = fields.into_iter().collect();
        self.runtime.block_on(self.client.send(channel, None, message, &fields)).map_err(|e| instance_error(e, "send"))
    }
}

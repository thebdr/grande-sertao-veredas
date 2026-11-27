//! The engine's one door to portal (`docs/comissionador-plan.md`, "How a run meets the plant").
//!
//! A run asks the plant four things: the catalog of tables, the rows of a table in a window of the
//! store's axis, a write of one OPC UA tag, a send of one catalog message; and it reads the write
//! switch's position, setting it only by the arming its embedder hands it, for a run whose gated
//! writes the person confirmed (`docs/questions.md` Q314 (b)). [`LivePlant`] answers them over a
//! portal session held in this process (Q313 (c): in process first); a reach over portal's HTTP
//! interface would be a second implementation of [`Plant`].

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use veredas_portal::SeriesType;
use veredas_portal::session::Live;
use veredas_portal::store::{RowsQuery, TableKind};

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
        let at = |name: &str| page.columns.iter().position(|c| c.name == name);
        let (i_index, i_arr, i_src, i_key, i_seq) = (at("index_ms"), at("arrival_ms"), at("source"), at("key"), at("seq"));
        let mut out = Vec::with_capacity(page.rows.len());
        for r in &page.rows {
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
        Ok((out, page.total))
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
            .filter(|t| t.kind != TableKind::Samples && t.columns.iter().any(|c| c.name == "index_ms"))
            .map(|t| Table {
                name: t.name,
                columns: t
                    .columns
                    .iter()
                    .filter(|c| !FIXED.contains(&c.name.as_str()))
                    .filter_map(|c| cell_type(&c.data_type).map(|ty| Column { name: c.name.clone(), ty }))
                    .collect(),
            })
            .collect())
    }

    fn rows(&self, table: &Table, after: i64, upto: i64) -> Result<Vec<Row>, PlantError> {
        Ok(self.rows_until(table, after, upto, &|| false)?.unwrap_or_default())
    }

    fn rows_until(&self, table: &Table, after: i64, upto: i64, stop: &dyn Fn() -> bool) -> Result<Option<Vec<Row>>, PlantError> {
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
            let (rows, total) = self.page(table, &q)?;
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

    fn latest(&self, table: &Table, column: &str, at: i64) -> Result<Option<(i64, Value)>, PlantError> {
        self.latest_until(table, column, at, &|| false)
    }

    fn latest_until(&self, table: &Table, column: &str, at: i64, stop: &dyn Fn() -> bool) -> Result<Option<(i64, Value)>, PlantError> {
        // Newest first, a page of 64 rows, each next page twice the last up to portal's largest:
        // a value near the moment found at once, a column empty over the table read back in a
        // few pages, each page a query over the table (C-202's trap).
        let (mut offset, mut limit) = (0, 64);
        loop {
            if stop() {
                return Err(PlantError::Stopped);
            }
            let q = RowsQuery { from_ms: None, to_ms: Some(at), limit, offset };
            limit = (limit * 2).min(PAGE);
            let (rows, total) = self.page(table, &q)?;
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
        let text = match (value, ty) {
            (Value::Bool(b), _) => (if *b { "1" } else { "0" }).to_string(),
            (Value::Float(x), SeriesType::Int) if x.fract() == 0.0 => format!("{}", *x as i64),
            (v, _) => v.to_string(),
        };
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

//! The session store: an embedded DuckDB database holding every protocol's data alike.
//!
//! One wide base table per rule, whatever the rule reads (a capture rule's line, an OPC rule's
//! poll, a telegram message): the fixed identity and axis columns, then one typed column per
//! value the rule yields, one row per line, poll or message. A narrow `samples` table catches
//! bare producers. User-defined tables are SQL views over them, in one namespace, so any table
//! may read any other (a nearest-in-time join across sources, a bucketed statistic, a filter).
//! Windowed numeric queries serve the charts, typed row pages the tables, a snapshot or a CSV
//! export the archive, and a CSV the operator keeps beside the plant is read live through a
//! view, never held open.
//!
//! Threading: one database, four connections behind their own mutexes: `ingest` (the session's
//! appends), `ui` (a shell's snapshot), `api` (the server's queries), `sql` (the queries a person
//! writes, C-100), so a slow query never stalls the ingest, reads never block on the writer, and a
//! heavy query someone wrote holds no page of the server's behind it. The store is `Send + Sync`, shared as
//! an `Arc`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use duckdb::types::{TimeUnit, Value as DuckValue};
use duckdb::{Connection, ToSql};
use thiserror::Error;

use veredas_core::{Sample, SeriesRef, SeriesType, SourceId, Value};

/// The source id of computed series (a clock-skew diagnostic, a derived metric): they belong to
/// a calculation, not to any one plant source.
pub const DERIVED_SOURCE: &str = "derived";

/// The fixed columns every base table carries; a rule's own column may not take one of them.
pub const RESERVED_COLUMNS: [&str; 6] = ["source", "key", "index_ms", "ts", "arrival_ms", "seq"];

/// The narrow table's name; a reserved table name too.
pub const SAMPLES_TABLE: &str = "samples";

/// The most rows one page of a table may hold: the crate's own, which every build carries (C-034).
pub use crate::{MAX_PAGE, RowCursor};

/// The table of a page's own transaction that holds a view's window while the page reads it.
const PAGE_HELD: &str = "\"__veredas_page\"";

/// The longest a query someone wrote (C-100) runs before the engine is told to stop it.
pub const SQL_TIME_LIMIT: Duration = Duration::from_secs(30);

/// Typed store errors: no panic on any SQL or I/O path.
#[derive(Debug, Error)]
pub enum StoreError {
    #[error("duckdb: {0}")]
    Duck(#[from] duckdb::Error),
    #[error("table `{0}`: a duplicate, reserved or empty name")]
    TableName(String),
    #[error("table `{table}`: the column `{column}` collides with a fixed column")]
    ReservedColumn { table: String, column: String },
    #[error("table `{name}`: {message}")]
    Definition { name: String, message: String },
    #[error("unknown table `{0}`")]
    UnknownTable(String),
    #[error("`{0}` is no base table: a view and the samples carry no arrival to walk by, and are paged by offset")]
    NotWalkable(String),
    #[error("{0}")]
    Open(String),
    /// A query someone wrote ran past its time and the engine stopped it (C-100).
    #[error("the query ran past {ms} ms and was stopped")]
    Interrupted { ms: u128 },
}

/// Where the session database lives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Residency {
    /// In memory: the fastest, gone when the session ends unless snapshotted.
    Ram,
    /// A file on disk; the engine pages out of core, bounded by `memory_limit_mb` (0 for the
    /// engine's default); its spill lands beside the file.
    Disk { path: PathBuf, memory_limit_mb: u32 },
}

/// The block size of a record's file (C-091): the least the engine takes, 16 KiB.
pub(crate) const RECORD_BLOCK_BYTES: u64 = 16 * 1024;

/// A base table to create: a rule's name and its value columns in the rule's order (a capture
/// rule's key group is the `key` column, not a value column).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaseTableSpec {
    pub name: String,
    pub columns: Vec<(String, SeriesType)>,
    pub has_key: bool,
}

/// One user-defined table: a name and the SELECT applied as a view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableDef {
    pub name: String,
    pub sql: String,
}

/// One wide row for a base table: the values in the spec's column order, `None` where a value
/// was absent or refused its type.
#[derive(Clone, Debug, PartialEq)]
pub struct WideRow {
    pub source: SourceId,
    pub key: Option<std::sync::Arc<str>>,
    pub index_ms: i64,
    pub arrival_ms: i64,
    pub seq: u64,
    pub values: Vec<Option<Value>>,
}

/// A column of a listed table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnInfo {
    pub name: String,
    pub data_type: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableKind {
    /// A wide base table of a rule.
    Base,
    /// The narrow `samples` table.
    Samples,
    /// A user-defined view.
    View,
}

impl TableKind {
    pub fn as_str(self) -> &'static str {
        match self {
            TableKind::Base => "base",
            TableKind::Samples => "samples",
            TableKind::View => "view",
        }
    }
}

/// A listed table with its columns and, for a table that is not a view, its exact row count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableInfo {
    pub name: String,
    pub kind: TableKind,
    pub columns: Vec<ColumnInfo>,
    pub rows: Option<u64>,
}

/// A windowed page over a table's rows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowsQuery {
    pub from_ms: Option<i64>,
    pub to_ms: Option<i64>,
    pub limit: usize,
    pub offset: usize,
}

/// A page of typed rows, with the schema that positions their cells.
#[derive(Clone, Debug, PartialEq)]
pub struct RowsPage {
    pub columns: Vec<ColumnInfo>,
    pub rows: Vec<Vec<serde_json::Value>>,
    pub total: u64,
    /// The cursor of the page's last row, where a walk goes on from: a base table's alone (a view
    /// and the samples have no arrival), none on an empty page.
    pub last_row: Option<RowCursor>,
}

/// A walk's page over a base table: the rows past `last_read` (from the newest when none), in the
/// page's order, windowed by time; `total` counts the rows past it in the window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WalkQuery {
    pub from_ms: Option<i64>,
    pub to_ms: Option<i64>,
    pub last_read: Option<RowCursor>,
    pub limit: usize,
}

/// A base table's page order (C-041): newest first by the values a row is written with, so the
/// first row of a page is the latest written and a walk's cursor names a row by values that never
/// move. The place of a row breaks what they leave tied (a source's worker started again in the
/// millisecond of its first start).
const WRITTEN_ORDER: &str = "index_ms DESC, arrival_ms DESC, seq DESC, source DESC, key DESC NULLS LAST";

/// The columns a base table's rows are ordered and walked by.
const WRITTEN_COLUMNS: [&str; 5] = ["index_ms", "arrival_ms", "seq", "source", "key"];

/// One point of a numeric window, time-ordered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub index_ms: i64,
    pub seq: u64,
    pub value: f64,
}

/// A series as listed.
#[derive(Clone, Debug, PartialEq)]
pub struct SeriesInfo {
    pub series: SeriesRef,
    pub ty: SeriesType,
    pub count: u64,
    /// Distinct identity keys seen.
    pub keys: usize,
    pub keys_capped: bool,
    pub last_index_ms: i64,
    pub last_value: String,
}

/// The store's vitals, for a shell's snapshot.
#[derive(Clone, Debug, PartialEq)]
pub struct StoreSnapshot {
    pub series: Vec<SeriesInfo>,
    pub total_samples: u64,
    pub approx_bytes: usize,
    pub type_conflicts: u64,
}

/// The SQL type a series type's column takes.
pub fn sql_type(ty: SeriesType) -> &'static str {
    match ty {
        SeriesType::Text => "VARCHAR",
        SeriesType::Int => "BIGINT",
        SeriesType::Float => "DOUBLE",
        SeriesType::Time => "TIMESTAMP",
    }
}

/// Quote an identifier: double-quoted, an embedded quote doubled.
pub fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Escape a string for a single-quoted SQL literal.
pub fn sql_str(s: &str) -> String {
    s.replace('\'', "''")
}

/// A user-defined table's definition as the engine is handed it: one SELECT, passed as a string to
/// the engine's `query()` table function, which parses it and refuses anything but a single SELECT
/// statement. Handed as text, a definition of several statements would have every one but the last
/// run when it is prepared (the crate's `prepare` runs them), so a `COPY ... TO` in a definition
/// would write a file; as a string it is one statement's argument, and nothing in it runs but the
/// SELECT it must be.
fn one_select(sql: &str) -> String {
    format!("SELECT * FROM query('{}')", sql_str(sql))
}

/// A created base table: its name and its value columns.
struct BaseTable {
    name: String,
    columns: Vec<(String, SeriesType)>,
}

/// Where one series name can be read from.
#[derive(Clone)]
struct SeriesSource {
    table: String,
    column: String,
    ty: SeriesType,
}

/// The embedded session store.
pub struct DuckStore {
    ingest: Mutex<Connection>,
    ui: Mutex<Connection>,
    api: Mutex<Connection>,
    sql: Mutex<Connection>,
    bases: Vec<BaseTable>,
    /// A series name to the base-table columns that produce it; the `samples` table is always
    /// consulted too.
    registry: BTreeMap<String, Vec<SeriesSource>>,
    total: AtomicU64,
    conflicts: u64,
    residency: Residency,
}

fn recover<'a, T>(r: Result<MutexGuard<'a, T>, std::sync::PoisonError<MutexGuard<'a, T>>>) -> MutexGuard<'a, T> {
    r.unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod connections_test;
#[cfg(test)]
mod together_test;
#[cfg(test)]
mod page_test;

impl DuckStore {
    /// Open a fresh session database, create the `samples` and base tables, then apply the view
    /// definitions (in any order: a fixpoint resolves the references). Every failure is typed.
    pub fn open(residency: &Residency, specs: &[BaseTableSpec], defs: &[TableDef]) -> Result<DuckStore, StoreError> {
        Self::open_with(residency, specs, defs, None)
    }

    /// A record on the drive (C-091): a fresh store at `path` whose file is made of blocks of
    /// [`RECORD_BLOCK_BYTES`], so a table holding rows takes 16 KiB of it at the least, not the
    /// engine's 256 KiB, and a small limit can be held by letting the oldest go (probed on the
    /// pinned engine, `.zen/evidence/C-091.md`).
    pub(crate) fn open_record(path: &Path, memory_limit_mb: u32, specs: &[BaseTableSpec], defs: &[TableDef]) -> Result<DuckStore, StoreError> {
        Self::open_with(&Residency::Disk { path: path.to_path_buf(), memory_limit_mb }, specs, defs, Some(RECORD_BLOCK_BYTES))
    }

    fn open_with(residency: &Residency, specs: &[BaseTableSpec], defs: &[TableDef], block: Option<u64>) -> Result<DuckStore, StoreError> {
        let conn = match residency {
            Residency::Ram => Connection::open_in_memory()?,
            Residency::Disk { path, .. } => {
                // A session store is fresh: a database already at the path is refused by name,
                // never a second session's rows beside the first's (docs/questions.md Q16).
                fresh_at(path)?;
                if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                    std::fs::create_dir_all(parent).map_err(|e| StoreError::Open(format!("create {}: {e}", parent.display())))?;
                }
                match block {
                    None => Connection::open(path),
                    Some(b) => duckdb::Config::default().with("default_block_size", b.to_string()).and_then(|c| Connection::open_with_flags(path, c)),
                }
                .map_err(|e| StoreError::Open(format!("open {}: {e}", path.display())))?
            }
        };
        let built = Self::build(conn, residency, specs, defs);
        if built.is_err()
            && let Residency::Disk { path, .. } = residency
        {
            // A refused open leaves nothing at its path: the store was fresh there, so the file
            // and its log are its own, and the next open, its cause fixed, is not refused for them.
            let _ = std::fs::remove_file(path);
            let _ = std::fs::remove_file(format!("{}.wal", path.display()));
        }
        built
    }

    /// The store over its fresh connection, which a failure drops (closing the file).
    fn build(conn: Connection, residency: &Residency, specs: &[BaseTableSpec], defs: &[TableDef]) -> Result<DuckStore, StoreError> {
        if let Residency::Disk { path, memory_limit_mb } = residency {
            if *memory_limit_mb > 0 {
                conn.execute_batch(&format!("SET memory_limit='{}MiB';", memory_limit_mb))?;
            }
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                conn.execute_batch(&format!("SET temp_directory='{}';", sql_str(&parent.display().to_string())))?;
            }
        }
        Self::create_samples(&conn)?;
        let bases = Self::create_bases(&conn, specs)?;
        Self::apply_views(&conn, defs)?;
        let (registry, conflicts) = Self::build_registry(specs);

        let ui = conn.try_clone()?;
        let api = conn.try_clone()?;
        let sql = conn.try_clone()?;
        Ok(DuckStore {
            ingest: Mutex::new(conn),
            ui: Mutex::new(ui),
            api: Mutex::new(api),
            sql: Mutex::new(sql),
            bases,
            registry,
            total: AtomicU64::new(0),
            conflicts,
            residency: residency.clone(),
        })
    }

    /// Where this store lives.
    pub fn residency(&self) -> &Residency {
        &self.residency
    }

    fn create_samples(conn: &Connection) -> Result<(), StoreError> {
        conn.execute_batch(
            "CREATE TABLE samples (
                 source   VARCHAR NOT NULL,
                 series   VARCHAR NOT NULL,
                 key      VARCHAR,
                 index_ms BIGINT  NOT NULL,
                 seq      UBIGINT NOT NULL,
                 v_num    DOUBLE,
                 v_disp   VARCHAR NOT NULL,
                 v_kind   VARCHAR NOT NULL
             );",
        )?;
        Ok(())
    }

    fn create_bases(conn: &Connection, specs: &[BaseTableSpec]) -> Result<Vec<BaseTable>, StoreError> {
        let mut seen = std::collections::HashSet::new();
        let mut bases = Vec::new();
        for spec in specs {
            let name = spec.name.trim();
            if name.is_empty()
                || name.contains('"')
                || name.eq_ignore_ascii_case(SAMPLES_TABLE)
                || !seen.insert(name.to_ascii_lowercase())
            {
                return Err(StoreError::TableName(spec.name.clone()));
            }
            let mut cols = String::from(
                "source VARCHAR NOT NULL, key VARCHAR, index_ms BIGINT NOT NULL, \
                 ts TIMESTAMP NOT NULL, arrival_ms BIGINT NOT NULL, seq UBIGINT NOT NULL",
            );
            let mut resolved = Vec::new();
            for (column, ty) in &spec.columns {
                if RESERVED_COLUMNS.iter().any(|r| r.eq_ignore_ascii_case(column)) {
                    return Err(StoreError::ReservedColumn { table: spec.name.clone(), column: column.clone() });
                }
                cols.push_str(&format!(", {} {}", quote_ident(column), sql_type(*ty)));
                resolved.push((column.clone(), *ty));
            }
            conn.execute_batch(&format!("CREATE TABLE {} ({cols});", quote_ident(name)))?;
            bases.push(BaseTable { name: name.to_string(), columns: resolved });
        }
        Ok(bases)
    }

    /// Apply the view definitions with a fixpoint, so a reference resolves whatever the order;
    /// a pass that creates nothing new means the remaining definitions have real binder errors,
    /// and the last of them is the error.
    fn apply_views(conn: &Connection, defs: &[TableDef]) -> Result<(), StoreError> {
        match Self::unresolved_views(conn, defs).pop() {
            None => Ok(()),
            Some((name, message)) => Err(StoreError::Definition { name, message }),
        }
    }

    /// The view definitions the engine refuses over the tables standing in `conn`, in their
    /// order, each with the engine's last reason, after a fixpoint (a view over another view
    /// resolves whatever the order); every view that stands is created along the way.
    fn unresolved_views(conn: &Connection, defs: &[TableDef]) -> Vec<(String, String)> {
        let mut pending: Vec<TableDef> = defs.to_vec();
        loop {
            let before = pending.len();
            let mut still = Vec::new();
            let mut reasons = Vec::new();
            for def in pending {
                let sql = format!("CREATE VIEW {} AS {}", quote_ident(def.name.trim()), one_select(&def.sql));
                match conn.execute_batch(&sql) {
                    Ok(()) => {}
                    Err(e) => {
                        reasons.push((def.name.clone(), e.to_string()));
                        still.push(def);
                    }
                }
            }
            if still.is_empty() || still.len() == before {
                return reasons;
            }
            pending = still;
        }
    }

    /// Judge view definitions over a fresh store that is never kept: the `samples` and base
    /// tables created, every view tried to a fixpoint, and the ones the engine refuses returned
    /// in their order with the engine's reason, all of them at once, so a caller deciding what
    /// to keep sees the whole picture and not the last failure alone. For the project's import
    /// (C-046), which lets the engine that will run a file judge the file before printing it.
    pub fn judge_views(specs: &[BaseTableSpec], defs: &[TableDef]) -> Result<Vec<(String, String)>, StoreError> {
        let conn = Connection::open_in_memory()?;
        Self::create_samples(&conn)?;
        Self::create_bases(&conn, specs)?;
        Ok(Self::unresolved_views(&conn, defs))
    }

    fn build_registry(specs: &[BaseTableSpec]) -> (BTreeMap<String, Vec<SeriesSource>>, u64) {
        let mut registry: BTreeMap<String, Vec<SeriesSource>> = BTreeMap::new();
        let mut types: BTreeMap<String, Vec<SeriesType>> = BTreeMap::new();
        for spec in specs {
            for (col, ty) in &spec.columns {
                registry.entry(col.clone()).or_default().push(SeriesSource {
                    table: spec.name.trim().to_string(),
                    column: col.clone(),
                    ty: *ty,
                });
                let seen = types.entry(col.clone()).or_default();
                if !seen.contains(ty) {
                    seen.push(*ty);
                }
            }
        }
        let conflicts = types.values().filter(|set| set.len() > 1).count() as u64;
        (registry, conflicts)
    }

    // ---- ingest ----------------------------------------------------------------------------

    /// Append wide rows to the base table at `table_index` (its position in the specs passed
    /// to [`open`](Self::open)).
    pub fn append_wide(&self, table_index: usize, rows: &[WideRow]) -> Result<(), StoreError> {
        if rows.is_empty() {
            return Ok(());
        }
        let Some(base) = self.bases.get(table_index) else {
            return Err(StoreError::UnknownTable(format!("#{table_index}")));
        };
        let conn = recover(self.ingest.lock());
        let stored = Self::append_on(&conn, &base.name, rows)?;
        self.total.fetch_add(stored, Ordering::Relaxed);
        Ok(())
    }

    /// Append several base tables' rows in one transaction, so a file database takes them in one
    /// commit, whole or not at all (a record's batch, C-091); a failure rolls the whole back.
    pub(crate) fn append_wide_together(&self, batches: &[(usize, &[WideRow])]) -> Result<(), StoreError> {
        if batches.iter().all(|(_, rows)| rows.is_empty()) {
            return Ok(());
        }
        let conn = recover(self.ingest.lock());
        conn.execute_batch("BEGIN TRANSACTION")?;
        let appended = (|| -> Result<u64, StoreError> {
            let mut stored = 0u64;
            for (index, rows) in batches.iter().filter(|(_, rows)| !rows.is_empty()) {
                let base = self.bases.get(*index).ok_or_else(|| StoreError::UnknownTable(format!("#{index}")))?;
                stored += Self::append_on(&conn, &base.name, rows)?;
            }
            conn.execute_batch("COMMIT")?;
            Ok(stored)
        })();
        match appended {
            Ok(stored) => {
                self.total.fetch_add(stored, Ordering::Relaxed);
                Ok(())
            }
            Err(e) => {
                let _ = conn.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    }

    /// The rows appended to one base table through `conn`, flushed; the values stored counted.
    fn append_on(conn: &Connection, table: &str, rows: &[WideRow]) -> Result<u64, StoreError> {
        let mut app = conn.appender(table)?;
        let mut stored = 0u64;
        for row in rows {
            let ts_us = row.index_ms.saturating_mul(1_000);
            let mut vals: Vec<DuckValue> = Vec::with_capacity(6 + row.values.len());
            vals.push(DuckValue::Text(row.source.as_str().to_string()));
            vals.push(match &row.key {
                Some(k) => DuckValue::Text(k.to_string()),
                None => DuckValue::Null,
            });
            vals.push(DuckValue::BigInt(row.index_ms));
            vals.push(DuckValue::Timestamp(TimeUnit::Microsecond, ts_us));
            vals.push(DuckValue::BigInt(row.arrival_ms));
            vals.push(DuckValue::UBigInt(row.seq));
            for cell in &row.values {
                vals.push(match cell {
                    Some(v) => {
                        stored += 1;
                        to_duck(v)
                    }
                    None => DuckValue::Null,
                });
            }
            let refs: Vec<&dyn ToSql> = vals.iter().map(|v| v as &dyn ToSql).collect();
            app.append_row(refs.as_slice())?;
        }
        app.flush()?;
        Ok(stored)
    }

    /// Append bare samples to the narrow `samples` table.
    pub fn append_samples(&self, samples: &[Sample]) -> Result<(), StoreError> {
        if samples.is_empty() {
            return Ok(());
        }
        let conn = recover(self.ingest.lock());
        let mut app = conn.appender(SAMPLES_TABLE)?;
        for s in samples {
            let vals: [DuckValue; 8] = [
                DuckValue::Text(s.source.as_str().to_string()),
                DuckValue::Text(s.series.to_string()),
                match &s.key {
                    Some(k) => DuckValue::Text(k.to_string()),
                    None => DuckValue::Null,
                },
                DuckValue::BigInt(s.index_ms()),
                DuckValue::UBigInt(s.seq),
                match s.value.as_f64() {
                    Some(f) => DuckValue::Double(f),
                    None => DuckValue::Null,
                },
                DuckValue::Text(s.value.to_string()),
                DuckValue::Text(value_kind(&s.value).to_string()),
            ];
            let refs: Vec<&dyn ToSql> = vals.iter().map(|v| v as &dyn ToSql).collect();
            app.append_row(refs.as_slice())?;
        }
        app.flush()?;
        drop(app);
        self.total.fetch_add(samples.len() as u64, Ordering::Relaxed);
        Ok(())
    }

    /// The store's write-ahead log folded into its file, through the ingest connection: what a
    /// record does as it closes (C-091).
    pub fn checkpoint(&self) -> Result<(), StoreError> {
        let conn = recover(self.ingest.lock());
        conn.execute_batch("CHECKPOINT;")?;
        Ok(())
    }

    /// The bytes of the store's file its data takes: the blocks in use, the free ones left out
    /// (a file hands no space back to the drive after a delete, but reuses it; C-091).
    pub(crate) fn bytes_in_use(&self) -> Result<u64, StoreError> {
        let conn = recover(self.ingest.lock());
        let used: i64 = conn.query_row("SELECT block_size * used_blocks FROM pragma_database_size() WHERE database_name = current_database()", [], |r| r.get(0))?;
        Ok(used.max(0) as u64)
    }

    /// The arrival below which `fraction` of the base tables' rows arrived, all tables together;
    /// none while they hold no row. The cut a record lets go of its oldest at (C-091).
    pub(crate) fn arrival_quantile(&self, fraction: f64) -> Result<Option<i64>, StoreError> {
        if self.bases.is_empty() {
            return Ok(None);
        }
        let union = self.bases.iter().map(|b| format!("SELECT arrival_ms FROM {}", quote_ident(&b.name))).collect::<Vec<_>>().join(" UNION ALL ");
        let conn = recover(self.ingest.lock());
        let cut: Option<i64> = conn.query_row(&format!("SELECT quantile_disc(arrival_ms, {fraction}) FROM ({union})"), [], |r| r.get(0))?;
        Ok(cut)
    }

    /// The oldest arrival the base tables hold; none while they hold no row.
    pub(crate) fn oldest_arrival(&self) -> Result<Option<i64>, StoreError> {
        if self.bases.is_empty() {
            return Ok(None);
        }
        let union = self.bases.iter().map(|b| format!("SELECT arrival_ms FROM {}", quote_ident(&b.name))).collect::<Vec<_>>().join(" UNION ALL ");
        let conn = recover(self.ingest.lock());
        let oldest: Option<i64> = conn.query_row(&format!("SELECT min(arrival_ms) FROM ({union})"), [], |r| r.get(0))?;
        Ok(oldest)
    }

    /// The store's window: every base-table row that arrived before `cutoff_ms` (the arrival
    /// clock, the one health is judged on) and every bare sample indexed before it (the narrow
    /// table carries no arrival) let go, through the ingest connection, the writer's own. Rows at
    /// the cutoff stay. Returns how many rows went. In memory the engine hands their space back
    /// (C-042), so a window of a fixed span holds a bounded store.
    pub fn evict_before(&self, cutoff_ms: i64) -> Result<u64, StoreError> {
        let conn = recover(self.ingest.lock());
        let mut gone = 0u64;
        for base in &self.bases {
            gone += conn.execute(&format!("DELETE FROM {} WHERE arrival_ms < ?", quote_ident(&base.name)), [cutoff_ms])? as u64;
        }
        gone += conn.execute(&format!("DELETE FROM {SAMPLES_TABLE} WHERE index_ms < ?"), [cutoff_ms])? as u64;
        Ok(gone)
    }

    // ---- the narrow surface ----------------------------------------------------------------

    fn list_on(&self, conn: &Connection) -> Vec<SeriesInfo> {
        let mut acc: BTreeMap<SeriesRef, SeriesInfo> = BTreeMap::new();
        // One series per (source, column), whatever the number of tables that hold the column:
        // the later value wins, the counts add up (within one declared type the union below
        // already counts exactly; across a type conflict the merge is the best the listing can
        // say, and the conflict is counted apart).
        fn merge(acc: &mut BTreeMap<SeriesRef, SeriesInfo>, info: SeriesInfo) {
            match acc.entry(info.series.clone()) {
                std::collections::btree_map::Entry::Vacant(v) => {
                    v.insert(info);
                }
                std::collections::btree_map::Entry::Occupied(mut o) => {
                    let e = o.get_mut();
                    e.count += info.count;
                    e.keys = e.keys.max(info.keys);
                    if info.last_index_ms >= e.last_index_ms {
                        e.last_index_ms = info.last_index_ms;
                        e.last_value = info.last_value;
                        e.ty = info.ty;
                    }
                }
            }
        }
        // The base tables, grouped by column name and declared type: a column two tables of one
        // source share is one series, read through one union.
        let mut groups: BTreeMap<(String, u8), (SeriesType, Vec<String>)> = BTreeMap::new();
        for base in &self.bases {
            for (col, ty) in &base.columns {
                groups.entry((col.clone(), *ty as u8)).or_insert_with(|| (*ty, Vec::new())).1.push(base.name.clone());
            }
        }
        for ((col, _), (ty, tables)) in groups {
            let qc = quote_ident(&col);
            let union = tables
                .iter()
                .map(|t| format!("SELECT source, key, index_ms, seq, {qc} AS v FROM {}", quote_ident(t)))
                .collect::<Vec<_>>()
                .join(" UNION ALL ");
            // The last value typed, never cast by the engine: the suite's own display of it. The
            // last by stamp, then by sequence among rows at one stamp, as a window orders them.
            let sql = format!(
                "SELECT source, count(v) AS cnt, \
                 count(DISTINCT key) FILTER (WHERE v IS NOT NULL) AS keys, \
                 max(CASE WHEN v IS NOT NULL THEN index_ms END) AS last_ms, \
                 arg_max(v, (index_ms, seq)) AS last \
                 FROM ({union}) GROUP BY source HAVING count(v) > 0"
            );
            let Ok(mut stmt) = conn.prepare(&sql) else { continue };
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)? as u64,
                    r.get::<_, Option<i64>>(2)?.unwrap_or(0) as usize,
                    r.get::<_, Option<i64>>(3)?.unwrap_or(0),
                    r.get::<_, DuckValue>(4).unwrap_or(DuckValue::Null),
                ))
            });
            if let Ok(rows) = rows {
                for (source, count, keys, last_ms, last) in rows.flatten() {
                    merge(
                        &mut acc,
                        SeriesInfo {
                            series: SeriesRef::new(&source, &col),
                            ty,
                            count,
                            keys,
                            keys_capped: false,
                            last_index_ms: last_ms,
                            last_value: duck_to_value(&last, ty).map(|v| v.to_string()).unwrap_or_default(),
                        },
                    );
                }
            }
        }
        // The last sample's kind and display from one row, the last by stamp then sequence.
        let sql = "SELECT source, series, last.k, cnt, keys, last_ms, last.d FROM ( \
                   SELECT source, series, \
                   arg_max({'k': v_kind, 'd': v_disp}, (index_ms, seq)) AS last, count(*) AS cnt, \
                   count(DISTINCT key) AS keys, max(index_ms) AS last_ms \
                   FROM samples GROUP BY source, series)";
        if let Ok(mut stmt) = conn.prepare(sql) {
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)? as u64,
                    r.get::<_, Option<i64>>(4)?.unwrap_or(0) as usize,
                    r.get::<_, Option<i64>>(5)?.unwrap_or(0),
                    r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                ))
            });
            if let Ok(rows) = rows {
                for (source, series, kind, count, keys, last_ms, last_disp) in rows.flatten() {
                    merge(
                        &mut acc,
                        SeriesInfo {
                            series: SeriesRef::new(&source, &series),
                            ty: kind_series_type(&kind),
                            count,
                            keys,
                            keys_capped: false,
                            last_index_ms: last_ms,
                            last_value: last_disp,
                        },
                    );
                }
            }
        }
        acc.into_values().collect()
    }

    fn query_numeric_on(&self, conn: &Connection, series: &SeriesRef, key: Option<&str>, from_ms: i64, to_ms: i64) -> Vec<Point> {
        let mut out = Vec::new();
        let key_clause = if key.is_some() { " AND coalesce(key,'') = ?" } else { "" };
        if let Some(sources) = self.registry.get(series.series.as_ref()) {
            for s in sources {
                if s.ty == SeriesType::Text {
                    continue;
                }
                let expr = if s.ty == SeriesType::Time {
                    format!("epoch_ms({})", quote_ident(&s.column))
                } else {
                    format!("CAST({} AS DOUBLE)", quote_ident(&s.column))
                };
                let sql = format!(
                    "SELECT index_ms, CAST(seq AS BIGINT), {expr} FROM {tbl} \
                     WHERE source = ? AND {col} IS NOT NULL \
                     AND index_ms BETWEEN ? AND ?{key_clause} \
                     ORDER BY index_ms, seq",
                    tbl = quote_ident(&s.table),
                    col = quote_ident(&s.column),
                );
                let mut params: Vec<DuckValue> =
                    vec![DuckValue::Text(series.source.as_str().to_string()), DuckValue::BigInt(from_ms), DuckValue::BigInt(to_ms)];
                if let Some(k) = key {
                    params.push(DuckValue::Text(k.to_string()));
                }
                push_points(conn, &sql, params, &mut out);
            }
        }
        let sql = format!(
            "SELECT index_ms, CAST(seq AS BIGINT), v_num FROM samples \
             WHERE source = ? AND series = ? AND v_num IS NOT NULL \
             AND index_ms BETWEEN ? AND ?{key_clause} ORDER BY index_ms, seq"
        );
        let mut params: Vec<DuckValue> = vec![
            DuckValue::Text(series.source.as_str().to_string()),
            DuckValue::Text(series.series.to_string()),
            DuckValue::BigInt(from_ms),
            DuckValue::BigInt(to_ms),
        ];
        if let Some(k) = key {
            params.push(DuckValue::Text(k.to_string()));
        }
        push_points(conn, &sql, params, &mut out);
        out.sort_by_key(|p| (p.index_ms, p.seq));
        out
    }

    fn approx_bytes_on(&self, conn: &Connection) -> usize {
        scalar_i64(conn, "SELECT coalesce(sum(memory_usage_bytes), 0) FROM duckdb_memory()")
            .map(|b| b.max(0) as usize)
            .unwrap_or(0)
    }

    /// Every series, in (source, series) order.
    pub fn list(&self) -> Vec<SeriesInfo> {
        let conn = recover(self.api.lock());
        self.list_on(&conn)
    }

    /// The numeric view of `[from_ms, to_ms]` (inclusive), optionally filtered to one key,
    /// time-ordered. A text series yields nothing; a time series its epoch milliseconds.
    pub fn query_numeric(&self, series: &SeriesRef, key: Option<&str>, from_ms: i64, to_ms: i64) -> Vec<Point> {
        let conn = recover(self.api.lock());
        self.query_numeric_on(&conn, series, key, from_ms, to_ms)
    }

    /// Value cells stored so far (a hole counts for nothing).
    pub fn total_samples(&self) -> u64 {
        self.total.load(Ordering::Relaxed)
    }

    /// The engine's own memory figure: a rough footprint. Read through the ingest's connection,
    /// the one the session's pump writes through and nobody else holds, so the pump reading its
    /// vitals never waits behind the server's queries (the figure is the database's, whichever
    /// connection asks).
    pub fn approx_bytes(&self) -> usize {
        let conn = recover(self.ingest.lock());
        self.approx_bytes_on(&conn)
    }

    /// Series names declared with different types by different rules: never silent.
    pub fn type_conflicts(&self) -> u64 {
        self.conflicts
    }

    // ---- the table surface -----------------------------------------------------------------

    /// Every table and view with its columns; a base table and `samples` carry an exact row
    /// count, a view `None`.
    pub fn list_tables(&self) -> Result<Vec<TableInfo>, StoreError> {
        let conn = recover(self.api.lock());
        self.list_tables_on(&conn)
    }

    fn list_tables_on(&self, conn: &Connection) -> Result<Vec<TableInfo>, StoreError> {
        let mut kinds: BTreeMap<String, TableKind> = BTreeMap::new();
        {
            let mut stmt = conn.prepare("SELECT table_name FROM duckdb_tables() WHERE NOT internal AND database_name = current_database()")?;
            for name in stmt.query_map([], |r| r.get::<_, String>(0))?.flatten() {
                let kind = if name == SAMPLES_TABLE { TableKind::Samples } else { TableKind::Base };
                kinds.insert(name, kind);
            }
        }
        {
            let mut stmt = conn.prepare("SELECT view_name FROM duckdb_views() WHERE NOT internal AND database_name = current_database()")?;
            for name in stmt.query_map([], |r| r.get::<_, String>(0))?.flatten() {
                kinds.entry(name).or_insert(TableKind::View);
            }
        }
        let mut out = Vec::new();
        for (name, kind) in kinds {
            // The columns as they read now: a view over a file the operator widened shows the
            // new column, which the catalog's own record of the view does not.
            let cols = match describe_types(conn, &quote_ident(&name)) {
                Ok(cols) => cols.into_iter().map(|(name, data_type)| ColumnInfo { name, data_type }).collect(),
                // A view that cannot be described now (a linked file gone between a removal and
                // its replacement) is listed with no columns; it hides no other table.
                Err(_) if kind == TableKind::View => Vec::new(),
                Err(e) => return Err(e),
            };
            let rows = if kind == TableKind::View {
                None
            } else {
                scalar_i64(conn, &format!("SELECT count(*) FROM {}", quote_ident(&name))).map(|n| n.max(0) as u64)
            };
            out.push(TableInfo { name, kind, columns: cols, rows });
        }
        Ok(out)
    }

    /// A windowed, ordered page of one table's rows as typed JSON cells, newest first by the
    /// time column (`index_ms`, else `ts`); a table with neither is unordered.
    pub fn query_rows(&self, table: &str, q: &RowsQuery) -> Result<RowsPage, StoreError> {
        self.query_rows_between(table, q, &mut || {})
    }

    /// A page and its total read in one transaction, so both see one moment of the store: a row
    /// the ingest commits between the count and the page is in neither, and a line a logger adds
    /// to a file a view reads as well (C-041). `between` runs between the two, for the test that
    /// writes there.
    pub(crate) fn query_rows_between(&self, table: &str, q: &RowsQuery, between: &mut dyn FnMut()) -> Result<RowsPage, StoreError> {
        let conn = recover(self.api.lock());
        // The catalog read first, outside the transaction: describing a view over a file gone is
        // a failure the listing absorbs, and a failure inside a transaction ends it.
        let tables = self.list_tables_on(&conn)?;
        let info = tables.iter().find(|t| t.name == table).ok_or_else(|| StoreError::UnknownTable(table.to_string()))?;
        let columns = info.columns.clone();
        let view = info.kind == TableKind::View;
        conn.execute_batch("BEGIN TRANSACTION")?;
        // A read: the transaction ends with nothing to keep, whatever the page's outcome, a panic
        // inside it included, so the server's connection is never left in a transaction.
        let mut open = ReadTransaction { conn: &conn, open: true };
        let page = if view {
            Self::view_page_on(&conn, table, &columns, q, between)
        } else {
            Self::page_on(&conn, &quote_ident(table), columns, q, between).map(|mut page| {
                if info.kind == TableKind::Base {
                    page.last_row = cursor_of(&page.columns, page.rows.last());
                }
                page
            })
        };
        open.open = false;
        let ended = conn.execute_batch("ROLLBACK");
        let page = page?;
        ended?;
        Ok(page)
    }

    /// A view reads again whatever it reads at every statement, a file a logger still writes to
    /// among them, which a transaction does not freeze: its window is read once, into a table of
    /// the transaction's own that its end drops, and counted and paged from there, its columns as
    /// that one read found them.
    fn view_page_on(conn: &Connection, table: &str, columns: &[ColumnInfo], q: &RowsQuery, between: &mut dyn FnMut()) -> Result<RowsPage, StoreError> {
        let (_, where_sql) = Self::window_of(columns, q);
        conn.execute_batch(&format!("CREATE TEMP TABLE {PAGE_HELD} AS SELECT * FROM {}{where_sql}", quote_ident(table)))?;
        let held = format!("temp.main.{PAGE_HELD}");
        let columns = describe_types(conn, &held)?.into_iter().map(|(name, data_type)| ColumnInfo { name, data_type }).collect();
        Self::page_on(conn, &held, columns, q, between)
    }

    /// A page's time column (`index_ms`, else `ts` as milliseconds) and its window's `WHERE`, the
    /// bounds written as integers.
    fn window_of(columns: &[ColumnInfo], q: &RowsQuery) -> (Option<String>, String) {
        let has = |c: &str| columns.iter().any(|col| col.name == c);
        let time_col = if has("index_ms") {
            Some("index_ms".to_string())
        } else if has("ts") {
            Some("epoch_ms(\"ts\")".to_string())
        } else {
            None
        };
        let mut where_sql = String::new();
        if let Some(tc) = &time_col {
            for (bound, op) in [(q.from_ms, ">="), (q.to_ms, "<=")] {
                if let Some(ms) = bound {
                    where_sql.push_str(if where_sql.is_empty() { " WHERE " } else { " AND " });
                    where_sql.push_str(&format!("{tc} {op} {ms}"));
                }
            }
        }
        (time_col, where_sql)
    }

    /// The page of `source`: a table, quoted, or a view's window held.
    fn page_on(conn: &Connection, source: &str, columns: Vec<ColumnInfo>, q: &RowsQuery, between: &mut dyn FnMut()) -> Result<RowsPage, StoreError> {
        let (time_col, where_sql) = Self::window_of(&columns, q);
        // Newest first in one sense for every reader (C-041): a base table's rows, and a view's
        // carrying its columns, by the values they are written with (`WRITTEN_ORDER`); a view's
        // other rows and the samples by their place in the held window or the table, the latest
        // first. A source naming a column `rowid` hides the place: every column breaks its ties,
        // positionally, as before. With no time column the engine's order.
        let has = |c: &str| columns.iter().any(|col| col.name.eq_ignore_ascii_case(c));
        let place = !has("rowid");
        let order = match &time_col {
            Some(_) if WRITTEN_COLUMNS.iter().all(|c| has(c)) => format!(" ORDER BY {WRITTEN_ORDER}{}", if place { ", rowid DESC" } else { "" }),
            Some(tc) if place => format!(" ORDER BY {tc} DESC, rowid DESC"),
            Some(tc) => {
                let rest: Vec<String> = (1..=columns.len()).map(|i| format!("{i} DESC")).collect();
                format!(" ORDER BY {tc} DESC, {}", rest.join(", "))
            }
            None => String::new(),
        };
        let limit = q.limit.clamp(1, MAX_PAGE);
        let qt = source;

        // A count that fails (a view over a file the reader refuses by its line) is the page's
        // refusal, never a total of nothing beside the rows a LIMIT read before the bad line.
        let total = {
            let sql = format!("SELECT count(*) FROM {qt}{where_sql}");
            let mut stmt = conn.prepare(&sql)?;
            stmt.query_row([], |r| r.get::<_, i64>(0)).map(|n| n.max(0) as u64)?
        };
        between();

        let sql = format!("SELECT * FROM {qt}{where_sql}{order} LIMIT {limit} OFFSET {}", q.offset);
        let mut stmt = conn.prepare(&sql)?;
        let rows_out = cells_of(stmt.query([])?, columns.len())?;
        Ok(RowsPage { columns, rows: rows_out, total, last_row: None })
    }

    /// A walk's page of a base table (C-041): the rows past the last one read, newest first by
    /// the values they are written with, so a row written meanwhile at a place the walk has
    /// passed is left out, one still ahead given when the walk reaches it, and the window's trim
    /// of the oldest rows (C-090) moves no row the cursor names. Its total and its rows are one
    /// moment of the store, as a page's are. A view or the samples, which carry no arrival, are
    /// refused by name: a view is paged by offset.
    pub fn walk_rows(&self, table: &str, q: &WalkQuery) -> Result<RowsPage, StoreError> {
        let conn = recover(self.api.lock());
        let tables = self.list_tables_on(&conn)?;
        let info = tables.iter().find(|t| t.name == table).ok_or_else(|| StoreError::UnknownTable(table.to_string()))?;
        if info.kind != TableKind::Base {
            return Err(StoreError::NotWalkable(table.to_string()));
        }
        let columns = info.columns.clone();
        conn.execute_batch("BEGIN TRANSACTION")?;
        let mut open = ReadTransaction { conn: &conn, open: true };
        let page = Self::walk_on(&conn, &quote_ident(table), columns, q);
        open.open = false;
        let ended = conn.execute_batch("ROLLBACK");
        let page = page?;
        ended?;
        Ok(page)
    }

    fn walk_on(conn: &Connection, source: &str, columns: Vec<ColumnInfo>, q: &WalkQuery) -> Result<RowsPage, StoreError> {
        let (mut conds, mut params): (Vec<String>, Vec<DuckValue>) = (Vec::new(), Vec::new());
        for (bound, op) in [(q.from_ms, ">="), (q.to_ms, "<=")] {
            if let Some(ms) = bound {
                conds.push(format!("index_ms {op} {ms}"));
            }
        }
        if let Some(c) = &q.last_read {
            // Past the cursor in `WRITTEN_ORDER`: each value older, or equal and the next older;
            // a key's absence the oldest of keys, as `NULLS LAST` puts it.
            let (key_past, key) = match &c.key {
                Some(k) => ("(key IS NULL OR key < ?)", Some(DuckValue::Text(k.clone()))),
                None => ("FALSE", None),
            };
            conds.push(format!(
                "(index_ms < ? OR (index_ms = ? AND (arrival_ms < ? OR (arrival_ms = ? AND (seq < ? OR (seq = ? AND (source < ? OR (source = ? AND {key_past}))))))))"
            ));
            params.extend([
                DuckValue::BigInt(c.index_ms),
                DuckValue::BigInt(c.index_ms),
                DuckValue::BigInt(c.arrival_ms),
                DuckValue::BigInt(c.arrival_ms),
                DuckValue::UBigInt(c.seq),
                DuckValue::UBigInt(c.seq),
                DuckValue::Text(c.source.clone()),
                DuckValue::Text(c.source.clone()),
            ]);
            params.extend(key);
        }
        let where_sql = if conds.is_empty() { String::new() } else { format!(" WHERE {}", conds.join(" AND ")) };
        let place = if columns.iter().any(|c| c.name.eq_ignore_ascii_case("rowid")) { "" } else { ", rowid DESC" };
        let total = conn.prepare(&format!("SELECT count(*) FROM {source}{where_sql}"))?.query_row(duckdb::params_from_iter(params.iter()), |r| r.get::<_, i64>(0)).map(|n| n.max(0) as u64)?;
        let limit = q.limit.clamp(1, MAX_PAGE);
        let mut stmt = conn.prepare(&format!("SELECT * FROM {source}{where_sql} ORDER BY {WRITTEN_ORDER}{place} LIMIT {limit}"))?;
        let rows = cells_of(stmt.query(duckdb::params_from_iter(params.iter()))?, columns.len())?;
        let last_row = cursor_of(&columns, rows.last());
        Ok(RowsPage { columns, rows, total, last_row })
    }

    /// One numeric column of a table or view as a time-ordered series (a chart of a table
    /// column). `y` and `key` are checked against the catalog, so no text reaches the SQL
    /// unquoted. Empty when the table has no time column.
    pub fn query_table_series(&self, table: &str, y: &str, key: Option<&str>, from_ms: i64, to_ms: i64) -> Result<Vec<Point>, StoreError> {
        let conn = recover(self.api.lock());
        let info = self
            .list_tables_on(&conn)?
            .into_iter()
            .find(|t| t.name == table)
            .ok_or_else(|| StoreError::UnknownTable(table.to_string()))?;
        let has = |c: &str| info.columns.iter().any(|col| col.name == c);
        if !has(y) {
            return Err(StoreError::UnknownTable(format!("{table}.{y}")));
        }
        let time = if has("index_ms") {
            "index_ms".to_string()
        } else if has("ts") {
            "epoch_ms(\"ts\")".to_string()
        } else {
            return Ok(Vec::new());
        };
        // A key asked of a table with no key column is a name the catalog lacks, refused as one;
        // never a filter silently dropped.
        if key.is_some() && !has("key") {
            return Err(StoreError::UnknownTable(format!("{table}.key")));
        }
        let keyed = key.is_some();
        let key_clause = if keyed { " AND coalesce(key,'') = ?" } else { "" };
        let sql = format!(
            "SELECT {time} AS t, CAST({col} AS DOUBLE) AS v FROM {tbl} \
             WHERE {col} IS NOT NULL AND {time} BETWEEN ? AND ?{key_clause} ORDER BY t",
            col = quote_ident(y),
            tbl = quote_ident(table),
        );
        let mut params: Vec<DuckValue> = vec![DuckValue::BigInt(from_ms), DuckValue::BigInt(to_ms)];
        if keyed {
            params.push(DuckValue::Text(key.unwrap_or("").to_string()));
        }
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(duckdb::params_from_iter(params.iter()), |r| {
            Ok(Point { index_ms: r.get::<_, i64>(0)?, seq: 0, value: r.get::<_, f64>(1)? })
        })?;
        Ok(rows.flatten().collect())
    }

    /// A page of the rows one SELECT someone wrote yields (C-100): `limit` of them (clamped to
    /// 1..=[`MAX_PAGE`]) after `offset`, in the order the query gives them, with whether more
    /// follow. The text goes whole to the engine's `query()` table function as one string, which
    /// parses it and refuses anything but a single SELECT before any of it runs (a second
    /// statement, an `EXPLAIN ANALYZE` that would run what it explains, a `COPY`, an `ATTACH`, a
    /// `SET`, a write of any kind, a CTE around one): the engine's refusal is the `Err`, its text
    /// as it says it. A column the driver cannot read as it is, is read as [`read_as`] says. The
    /// query runs on a connection of its own and is stopped past `time_limit`
    /// ([`StoreError::Interrupted`]). A SELECT reads whatever the engine's table functions reach,
    /// the files the host's user may read and, through its bundled HTTP reader, the network: the
    /// route that serves this is the shared instance's alone, behind its token (C-101), never one
    /// a page reaches.
    pub fn query_sql(&self, sql: &str, limit: usize, offset: usize, time_limit: Duration) -> Result<SqlPage, StoreError> {
        let conn = recover(self.sql.lock());
        let watch = Watch::start(&conn, time_limit);
        let page = Self::sql_page_on(&conn, sql, limit, offset);
        let fired = watch.stop();
        match page {
            Err(_) if fired => Err(StoreError::Interrupted { ms: time_limit.as_millis() }),
            other => other,
        }
    }

    fn sql_page_on(conn: &Connection, sql: &str, limit: usize, offset: usize) -> Result<SqlPage, StoreError> {
        let scan = format!("query('{}')", sql_str(sql));
        let mut casts = Vec::new();
        let columns: Vec<ColumnInfo> = describe_types(conn, &scan)?
            .into_iter()
            .map(|(name, data_type)| match read_as(&data_type) {
                Some(read) => {
                    casts.push(format!("CAST({q} AS {read}) AS {q}", q = quote_ident(&name)));
                    ColumnInfo { name, data_type: read.to_string() }
                }
                None => ColumnInfo { name, data_type },
            })
            .collect();
        let select = if casts.is_empty() { "*".to_string() } else { format!("* REPLACE ({})", casts.join(", ")) };
        let limit = limit.clamp(1, MAX_PAGE);
        // One row past the page says whether more follow, never a count of the whole result.
        let mut stmt = conn.prepare(&format!("SELECT {select} FROM {scan} LIMIT {} OFFSET {offset}", limit + 1))?;
        let mut rows = stmt.query([])?;
        let (mut out, mut truncated) = (Vec::new(), false);
        while let Some(row) = rows.next()? {
            if out.len() == limit {
                truncated = true;
                break;
            }
            out.push((0..columns.len()).map(|i| duck_to_json(&row.get::<_, DuckValue>(i).unwrap_or(DuckValue::Null))).collect());
        }
        Ok(SqlPage { columns, rows: out, truncated })
    }

    /// The column names and types a SELECT would yield, without running it or anything else in its
    /// text (one SELECT, as [`one_select`] hands it): a definition's validation. `Err` carries the
    /// engine's message (a second statement: "Expected a single SELECT statement").
    pub fn validate_definition(&self, sql: &str) -> Result<Vec<ColumnInfo>, String> {
        let conn = recover(self.api.lock());
        let mut stmt = conn.prepare(&format!("DESCRIBE {}", one_select(sql))).map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok(ColumnInfo { name: r.get::<_, String>(0)?, data_type: r.get::<_, String>(1)? }))
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    /// Export one table or view to a CSV file with a header row (a view materialised by the
    /// copy). The name is checked against the catalog.
    pub fn export_table_csv(&self, table: &str, path: &Path) -> Result<(), StoreError> {
        let conn = recover(self.api.lock());
        let known = self.list_tables_on(&conn)?;
        if !known.iter().any(|t| t.name == table) {
            return Err(StoreError::UnknownTable(table.to_string()));
        }
        conn.execute_batch(&format!("COPY {} TO '{}' (HEADER, FORMAT CSV);", quote_ident(table), sql_str(&path.display().to_string())))?;
        Ok(())
    }

    /// Export the whole database to a folder as CSV: a file per base table plus `schema.sql`
    /// and `load.sql` (the views live in the schema).
    pub fn export_all_csv(&self, dir: &Path) -> Result<(), StoreError> {
        std::fs::create_dir_all(dir).map_err(|e| StoreError::Open(format!("create {}: {e}", dir.display())))?;
        let conn = recover(self.api.lock());
        conn.execute_batch(&format!("EXPORT DATABASE '{}' (FORMAT CSV);", sql_str(&dir.display().to_string())))?;
        Ok(())
    }

    /// Snapshot the whole session database to a standalone `.duckdb` file, base tables as data
    /// and views as views, consistent even mid-session. The target must not exist.
    pub fn save_to(&self, path: &Path) -> Result<(), StoreError> {
        // Never over an existing file: refused by name before anything is attached (the engine
        // would attach a foreign database and copy the session into it).
        if path.exists() {
            return Err(StoreError::Open(format!("snapshot {}: a file already stands there; a snapshot never writes over one", path.display())));
        }
        let conn = recover(self.api.lock());
        Self::save_on(&conn, path, "_vsnap")
    }

    /// The same copy through the ingest connection, the session's pump's own, so the pump writing
    /// its window to the drive at a fault waits on no reader (C-043); under an alias of its own,
    /// so a shell's snapshot at the same moment attaches beside it.
    pub(crate) fn copy_to_drive(&self, path: &Path) -> Result<(), StoreError> {
        if path.exists() {
            return Err(StoreError::Open(format!("copy {}: a file already stands there; a copy never writes over one", path.display())));
        }
        let conn = recover(self.ingest.lock());
        Self::save_on(&conn, path, "_vcopy")
    }

    fn save_on(conn: &Connection, path: &Path, alias: &str) -> Result<(), StoreError> {
        let dbname: String = conn.query_row("SELECT current_database()", [], |r| r.get(0))?;
        conn.execute_batch(&format!("ATTACH '{}' AS {alias};", sql_str(&path.display().to_string())))?;
        // The copy may fail; the detach runs regardless, so a refused snapshot leaves nothing
        // attached and the next one writes. A half-written file is removed.
        let copied = conn.execute_batch(&format!("COPY FROM DATABASE {} TO {alias};", quote_ident(&dbname)));
        let detached = conn.execute_batch(&format!("DETACH {alias};"));
        if copied.is_err() {
            let _ = std::fs::remove_file(path);
        }
        copied?;
        detached?;
        Ok(())
    }

    /// A shell's snapshot: the series list and the totals, off the `ui` connection.
    pub fn snapshot(&self) -> StoreSnapshot {
        let conn = recover(self.ui.lock());
        StoreSnapshot {
            series: self.list_on(&conn),
            total_samples: self.total.load(Ordering::Relaxed),
            approx_bytes: self.approx_bytes_on(&conn),
            type_conflicts: self.conflicts,
        }
    }
}

fn to_duck(v: &Value) -> DuckValue {
    match v {
        Value::Int(i) => DuckValue::BigInt(*i),
        Value::Float(f) => DuckValue::Double(*f),
        Value::Text(s) => DuckValue::Text(s.to_string()),
        Value::Time(t) => DuckValue::Timestamp(TimeUnit::Microsecond, t.and_utc().timestamp_micros()),
    }
}

fn value_kind(v: &Value) -> &'static str {
    match v {
        Value::Int(_) => "int",
        Value::Float(_) => "float",
        Value::Text(_) => "text",
        Value::Time(_) => "time",
    }
}

fn kind_series_type(kind: &str) -> SeriesType {
    match kind {
        "int" => SeriesType::Int,
        "float" => SeriesType::Float,
        "time" => SeriesType::Time,
        _ => SeriesType::Text,
    }
}

fn scalar_i64(conn: &Connection, sql: &str) -> Option<i64> {
    conn.query_row(sql, [], |r| r.get::<_, i64>(0)).ok()
}

fn push_points(conn: &Connection, sql: &str, params: Vec<DuckValue>, out: &mut Vec<Point>) {
    let Ok(mut stmt) = conn.prepare(sql) else { return };
    let rows = stmt.query_map(duckdb::params_from_iter(params.iter()), |r| {
        Ok(Point { index_ms: r.get::<_, i64>(0)?, seq: r.get::<_, i64>(1)? as u64, value: r.get::<_, f64>(2)? })
    });
    if let Ok(rows) = rows {
        out.extend(rows.flatten());
    }
}

/// How a linked CSV is read. Nothing set lets the engine sniff it, right for most files; the
/// overrides exist for the ways sniffing goes wrong in the field: a ragged file read by the padded
/// reader in a forced delimiter (with the quote and the escape the sniffer saw, written out), and
/// a decimal comma.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CsvOptions {
    /// Force the field delimiter (`;`, a tab, `|`, `,`) and the padded reader; none sniffs it.
    pub delim: Option<String>,
    /// The quote character; empty for none; unset leaves it to the reader (the sniffer, or a
    /// forced reader's own detection, which a forced read never relies on).
    pub quote_char: Option<String>,
    /// The escape character inside quotes; empty for none; unset as the quote.
    pub escape_char: Option<String>,
    /// Numbers are written with a decimal comma (`4,0`).
    pub decimal_comma: bool,
}

/// The delimiters tried when the sniffer collapses a file to one column.
const CSV_DELIMS: [&str; 4] = [";", "\t", "|", ","];

/// The scan expression of a linked CSV: the one place its read options live, shared by the
/// preview, the sniffer and a view's SQL, so what is previewed is what the session creates.
pub fn csv_scan_sql(path: &str, opts: &CsvOptions) -> String {
    let lit = path.trim().replace('\'', "''");
    let mut args: Vec<String> = Vec::new();
    if let Some(d) = &opts.delim {
        args.push(format!("delim='{}'", d.replace('\'', "''")));
    }
    if let Some(q) = &opts.quote_char {
        args.push(format!("quote='{}'", q.replace('\'', "''")));
    }
    if let Some(e) = &opts.escape_char {
        args.push(format!("escape='{}'", e.replace('\'', "''")));
    }
    if opts.delim.is_some() {
        // A forced delimiter needs null padding: the files that need forcing are the ragged
        // ones, and without padding the engine errors or silently drops the offending row. The
        // padded reader reads a quoted line break only on one thread (C-042).
        args.push("null_padding=true".to_string());
        args.push("parallel=false".to_string());
    }
    if opts.decimal_comma {
        args.push("decimal_separator=','".to_string());
    }
    if args.is_empty() { format!("read_csv_auto('{lit}')") } else { format!("read_csv('{lit}', {})", args.join(", ")) }
}

/// Whether the sniffer gave up: one column whose name still holds a delimiter, the whole line
/// read as one field.
fn looks_unsplit(columns: &[(String, String)]) -> bool {
    columns.len() == 1 && CSV_DELIMS.iter().any(|d| columns[0].0.contains(*d))
}

/// The engine's type names that count as a number for the decimal-comma sniff.
fn is_numeric_type(t: &str) -> bool {
    let t = t.trim().to_ascii_uppercase();
    t.starts_with("DECIMAL")
        || matches!(
            t.as_str(),
            "TINYINT" | "SMALLINT" | "INTEGER" | "BIGINT" | "HUGEINT" | "UTINYINT" | "USMALLINT" | "UINTEGER" | "UBIGINT" | "FLOAT" | "DOUBLE" | "REAL"
        )
}

/// The type a column of the engine's is read as where the driver cannot read it as it is, none
/// where it can: a time of day in nanoseconds, on which the driver panics, as one in microseconds,
/// its last three digits dropped (docs/questions.md Q130, (c)); the types it reads wrong (an
/// unsigned 128-bit integer, wrapped; a bit string and a big number, as their inner bytes; a time
/// with its zone, without the zone) and a nested type holding one of these or a nanosecond time
/// as the engine's own text, so no part of a nested value is sent read wrong.
pub fn read_as(data_type: &str) -> Option<&'static str> {
    match data_type {
        "TIME_NS" => Some("TIME"),
        "UHUGEINT" | "BIT" | "BIGNUM" | "VARINT" | "TIME WITH TIME ZONE" => Some("VARCHAR"),
        t if t.contains("TIME_NS") => Some("VARCHAR"),
        t if MISREAD.iter().any(|inner| names_type(t, inner)) => Some("VARCHAR"),
        _ => None,
    }
}

/// The types the driver reads wrong, which a nested type may hold.
const MISREAD: [&str; 5] = ["UHUGEINT", "BIT", "BIGNUM", "VARINT", "TIME WITH TIME ZONE"];

/// Whether the type `t` names `inner` as a word of its own: a part of a nested type, never a
/// piece of a longer name (`BIT` in `BITSTRING`).
fn names_type(t: &str, inner: &str) -> bool {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    t.match_indices(inner).any(|(i, _)| !word(t[..i].chars().next_back()) && !word(t[i + inner.len()..].chars().next()))
}

/// A page of the rows a query someone wrote yields (C-100).
#[derive(Clone, Debug, PartialEq)]
pub struct SqlPage {
    pub columns: Vec<ColumnInfo>,
    pub rows: Vec<Vec<serde_json::Value>>,
    /// More rows follow this page.
    pub truncated: bool,
}

/// The clock of one query: past its time, the engine is told to stop what its connection runs.
/// An interrupt that lands on an idle connection is lost (probed on the pinned engine), so one
/// fired as the query ended stops nothing after it.
struct Watch {
    done: Arc<(Mutex<bool>, Condvar)>,
    fired: Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Watch {
    fn start(conn: &Connection, limit: Duration) -> Watch {
        let handle = conn.interrupt_handle();
        let done = Arc::new((Mutex::new(false), Condvar::new()));
        let fired = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (d, f) = (Arc::clone(&done), Arc::clone(&fired));
        let thread = std::thread::Builder::new()
            .name("sql-watch".into())
            .spawn(move || {
                let (lock, cv) = &*d;
                let guard = recover(lock.lock());
                let (guard, _) = cv.wait_timeout_while(guard, limit, |done| !*done).unwrap_or_else(|e| e.into_inner());
                if !*guard {
                    f.store(true, Ordering::SeqCst);
                    handle.interrupt();
                }
            })
            .ok();
        Watch { done, fired, thread }
    }

    /// Whether the clock fired, the watcher ended.
    fn stop(mut self) -> bool {
        self.finish();
        self.fired.load(Ordering::SeqCst)
    }

    fn finish(&mut self) {
        let (lock, cv) = &*self.done;
        *recover(lock.lock()) = true;
        cv.notify_all();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Watch {
    /// A query that panicked ends its clock too.
    fn drop(&mut self) {
        self.finish();
    }
}

/// `(name, type)` for every column a scan expression yields.
fn describe_types(conn: &Connection, scan: &str) -> Result<Vec<(String, String)>, StoreError> {
    let mut stmt = conn.prepare(&format!("DESCRIBE SELECT * FROM {scan}"))?;
    let mut out = Vec::new();
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        out.push((row.get::<_, String>(0)?, row.get::<_, String>(1)?));
    }
    Ok(out)
}

/// How a CSV reads: a forced delimiter when the sniffer collapsed it to one column (the one
/// that splits it widest), and a decimal comma only when reading it so strictly improves the
/// typing (a column becomes numeric and none that was numeric regresses), decided by reading
/// the file both ways, never by guessing a locale. A false positive is impossible by
/// construction: forcing the comma on an ordinary `4.0` file would turn a working number
/// column into text.
pub fn sniff_csv_options(path: &str) -> Result<CsvOptions, StoreError> {
    let path = path.trim();
    if path.is_empty() {
        return Err(StoreError::Open("the CSV path is empty".into()));
    }
    let conn = Connection::open_in_memory()?;
    let mut opts = CsvOptions::default();

    // The padded reader for a file the sniffer collapsed to one column, or could not read at all
    // (a long row inside the window with rows after it, a short row past it): in the dialect the
    // sniffer finds when asked to pad (its delimiter, quote and escape), when that splits the
    // file; another delimiter only where the decimal comma is what makes it type more columns as
    // numbers than the sniffed dialect does (a `;` file written with decimal commas splits on `,`
    // too, into nonsense; a list `10,20,30` split on `,` types more numbers too, by splitting a text
    // column, and is no reason); with no sniffed dialect, the delimiter typing the most numbers,
    // then the widest; else nothing splits it.
    let padded = |conn: &Connection| -> Option<CsvOptions> {
        let read = |o: &CsvOptions| describe_types(conn, &csv_scan_sql(path, o)).ok().filter(|cols| cols.len() > 1);
        let numbers = |cols: &[(String, String)]| cols.iter().filter(|(_, t)| is_numeric_type(t)).count();
        // (numbers read plain, numbers read with the decimal comma, width)
        let score = |o: &CsvOptions| {
            read(o).map(|plain| {
                let comma = read(&CsvOptions { decimal_comma: true, ..o.clone() }).map(|cols| numbers(&cols)).unwrap_or(0);
                (numbers(&plain), comma, plain.len())
            })
        };
        let sniffed = sniffed_dialect(conn, path, true)
            .map(|d| with_quote_seen(d, sniffed_dialect(conn, path, false)))
            .and_then(|d| score(&d).map(|s| (s, d)));
        let candidates: Vec<((usize, usize, usize), CsvOptions)> = CSV_DELIMS
            .iter()
            .filter_map(|d| {
                // The reader's own quote, written out, so it detects none of its own.
                let c = CsvOptions { delim: Some(d.to_string()), quote_char: Some("\"".into()), escape_char: Some("\"".into()), decimal_comma: false };
                score(&c).map(|s| (s, c))
            })
            .collect();
        match sniffed {
            Some(((plain, comma, width), d)) => {
                let typed = plain.max(comma);
                // More numbers, or as many with fewer columns left as text (a headerless `;` file
                // of decimal commas splits on `,` into as many numbers, the fractions and the
                // integers, with text between them); a full tie stays the sniffer's.
                let by_comma = candidates
                    .into_iter()
                    .filter(|((p, c, w), _)| c > p && (*c > typed || (*c == typed && w - c < width - typed)))
                    .max_by_key(|((_, c, w), _)| (*c, *w));
                Some(by_comma.map_or(d, |(_, c)| c))
            }
            // The first of the delimiters on a tie, in their order.
            None => candidates
                .into_iter()
                .fold(None::<((usize, usize), CsvOptions)>, |best, ((p, c, w), o)| match best {
                    Some((b, _)) if (p.max(c), w) <= b => best,
                    _ => Some(((p.max(c), w), o)),
                })
                .map(|(_, o)| o),
        }
    };
    match describe_types(&conn, &csv_scan_sql(path, &opts)) {
        Ok(auto) if looks_unsplit(&auto) => {
            if let Some(o) = padded(&conn) {
                opts = fitting(&conn, path, o);
            }
        }
        Ok(_) => {
            // A ragged file of any shape takes the padded reader (docs/questions.md Q17, decided
            // 2026-11-09): where the sniffer kept, dropped or renamed rows on its own terms, the
            // padded reader keeps every row, pads a short one and widens the schema for a long
            // one within its window, refusing the read by its line past it. Raggedness is read
            // off the file itself, the first 2 048 lines counted in the sniffer's delimiter with
            // its quote and escape honoured, whatever the line ending. A ragged file is read in
            // the dialect that fits it, the sniffer's unless its header does not split as its
            // rows do (a `;` file with a comma in a column name, read on `,`, loses its header
            // line to the sniffer and is regular on `;`).
            if let Some(sniffed) = sniffed_dialect(&conn, path, false).map(|d| with_quote_seen(d, sniffed_dialect(&conn, path, true)))
                && csv_is_ragged(path, &sniffed)
            {
                opts = fitting(&conn, path, sniffed);
            }
        }
        // The sniffer refused the file: the padded reader takes it when a delimiter splits it,
        // and the sniffer's own refusal stands when none does (a missing file, a file of one
        // column, a file that is no CSV).
        Err(e) => match padded(&conn) {
            Some(o) => opts = fitting(&conn, path, o),
            None => return Err(e),
        },
    }

    with_decimal_comma(&conn, path, opts)
}

/// `opts` with the decimal comma where reading so strictly improves the typing (a column becomes
/// numeric and none that was numeric regresses), decided by reading the file both ways.
fn with_decimal_comma(conn: &Connection, path: &str, mut opts: CsvOptions) -> Result<CsvOptions, StoreError> {
    let plain = describe_types(conn, &csv_scan_sql(path, &opts))?;
    let comma_opts = CsvOptions { decimal_comma: true, ..opts.clone() };
    let Ok(comma) = describe_types(conn, &csv_scan_sql(path, &comma_opts)) else {
        return Ok(opts);
    };
    if plain.len() != comma.len() {
        return Ok(opts);
    }
    let mut gained = 0usize;
    // By position: on the padded path the engine may take a header for a row in one reading and
    // not in the other, so the names differ while the columns are the same.
    for ((_, t_plain), (_, t_comma)) in plain.iter().zip(comma.iter()) {
        match (is_numeric_type(t_plain), is_numeric_type(t_comma)) {
            (true, false) => return Ok(opts),
            (false, true) => gained += 1,
            _ => {}
        }
    }
    opts.decimal_comma = gained > 0;
    Ok(opts)
}

/// One way a linked CSV reads: a dialect that fits it, and its first rows as the preview reads
/// them in that dialect.
#[derive(Clone, Debug, PartialEq)]
pub struct CsvReading {
    pub dialect: CsvOptions,
    pub first_rows: RowsPage,
}

/// Every way a linked CSV reads, for a person to pick where the weighing's numbers cannot tell
/// (docs/questions.md Q131): the dialect [`sniff_csv_options`] proposes first, then every other
/// delimiter whose header fits the file's rows ([`csv_header_fits`]), each with the decimal comma
/// where reading so strictly improves its typing, each with its first `rows` rows. One reading
/// where only one dialect fits; the pick is written into the view as its `CsvOptions`.
pub fn csv_readings(path: &str, rows: usize) -> Result<Vec<CsvReading>, StoreError> {
    let path = path.trim();
    let proposed = sniff_csv_options(path)?;
    let conn = Connection::open_in_memory()?;
    // The delimiter the proposal reads on: its own, or the engine's sniffer's for a file it
    // reads itself.
    let sniffed = sniffed_dialect(&conn, path, false);
    let taken = proposed.delim.clone().or_else(|| sniffed.as_ref().and_then(|d| d.delim.clone()));
    let quote = proposed.quote_char.clone().or_else(|| sniffed.as_ref().and_then(|d| d.quote_char.clone())).or_else(|| Some("\"".into()));
    let escape = proposed.escape_char.clone().or_else(|| sniffed.as_ref().and_then(|d| d.escape_char.clone())).or_else(|| quote.clone());
    let mut readings = vec![CsvReading { first_rows: preview_csv(path, rows, &proposed)?, dialect: proposed }];
    for d in CSV_DELIMS {
        if taken.as_deref() == Some(d) {
            continue;
        }
        let other = CsvOptions { delim: Some(d.to_string()), quote_char: quote.clone(), escape_char: escape.clone(), decimal_comma: false };
        if !csv_header_fits(path, &other) {
            continue;
        }
        let other = with_decimal_comma(&conn, path, other)?;
        if let Ok(first_rows) = preview_csv(path, rows, &other) {
            readings.push(CsvReading { dialect: other, first_rows });
        }
    }
    Ok(readings)
}

/// The dialect the engine's sniffer settles on for a file, read as it is or asked to pad short
/// rows (`padded`, which finds the dialect of a ragged file it would otherwise collapse), as the
/// padded reader's options: its delimiter, its quote and its escape, none (`''`) for one it did
/// not see (it writes `(empty)`); nothing when it cannot sniff the file.
fn sniffed_dialect(conn: &Connection, path: &str, padded: bool) -> Option<CsvOptions> {
    let lit = path.trim().replace('\'', "''");
    let pad = if padded { ", null_padding=true" } else { "" };
    let mut stmt = conn.prepare(&format!("SELECT Delimiter, Quote, Escape FROM sniff_csv('{lit}'{pad})")).ok()?;
    let (d, q, e): (String, String, String) = stmt.query_row([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).ok()?;
    // Written out always, even the reader's own `"`: a forced reader given no quote detects one
    // of its own and may pick another (C-042). A quote or an escape the sniffer did not see is
    // none (`''`).
    let seen = |s: &str| if s.chars().count() == 1 { s.to_string() } else { String::new() };
    let (quote, escape) = (seen(&q), seen(&e));
    (!d.is_empty() && d != "(empty)").then_some(CsvOptions { delim: Some(d), quote_char: Some(quote), escape_char: Some(escape), decimal_comma: false })
}

/// A dialect with the quote either sniff saw: its own, or, when it saw none, the other's (the
/// sniffer reading a ragged file as it is may see no quote where, asked to pad, it sees one, and
/// the other way round), with that sniff's escape.
fn with_quote_seen(mut dialect: CsvOptions, other: Option<CsvOptions>) -> CsvOptions {
    if dialect.quote_char.as_deref() == Some("")
        && let Some(o) = other
        && o.quote_char.as_deref().is_some_and(|q| !q.is_empty())
    {
        dialect.quote_char = o.quote_char;
        dialect.escape_char = o.escape_char;
    }
    dialect
}

/// The rows the raggedness check reads, the engine's own window for widening the schema.
pub const CSV_RAGGED_WINDOW: usize = 2048;

/// Whether the file's rows, read as `opts` reads them, do not all hold the same number of fields,
/// over its first 2 048 rows (the header among them; a blank line is no row and moves the window
/// by none, as the engine's own window). Its delimiter is `,` when none is set; its quote `"`
/// when none is set and none at all when set empty; its escape the quote when none is set. A
/// quote opens a field only at the field's start, after any leading spaces (elsewhere it is text,
/// as the engine reads it),
/// and inside one a doubled quote or an escaped character is text; a row ends at a line feed, a
/// carriage return and line feed, or a carriage return alone, never inside quotes. A file that
/// cannot be read here is not ragged: its reading is refused elsewhere, by name.
pub fn csv_is_ragged(path: &str, opts: &CsvOptions) -> bool {
    csv_field_counts(path, opts).is_some_and(|counts| counts.windows(2).any(|w| w[0] != w[1]))
}

/// Whether a dialect fits a file: its header splits into at least two fields, into as many as
/// one row at least, and into no fewer than most of its rows do, the smallest of the most common
/// counts where they tie (a `;` file with decimal commas read on `,` splits its header into one
/// field and its rows into several; a header may name a column most rows leave short, never more
/// columns than every row holds, nor fewer than most). A fit by a tie is weighed with the others
/// by the numbers they type ([`csv_fitting_dialect`]).
pub fn csv_header_fits(path: &str, opts: &CsvOptions) -> bool {
    let Some(counts) = csv_field_counts(path, opts) else { return false };
    let Some((&header, rows)) = counts.split_first() else { return false };
    if header < 2 {
        return false;
    }
    if rows.is_empty() {
        return true;
    }
    let mut tally: std::collections::BTreeMap<usize, usize> = std::collections::BTreeMap::new();
    for r in rows {
        *tally.entry(*r).or_default() += 1;
    }
    let most = tally.values().max().copied().unwrap_or(0);
    let usual = tally.iter().filter(|(_, n)| **n == most).map(|(count, _)| *count).min().unwrap_or(0);
    header >= usual && tally.contains_key(&header)
}

/// The dialect a file is read in (C-041), among `opts` and the delimiters with its quote and
/// escape: of those that fit the file (above), the one typing the most columns as numbers, by the
/// decimal comma or not; on equal numbers `opts` itself, then the widest header, then
/// `CSV_DELIMS`' order; never one typing fewer numbers than `opts` unless `opts` leaves the header
/// one field (a `;` file whose header's units hold as many commas as its rows' decimals splits on
/// `,` as it splits on `;`, and on `,` every number is cut in two). Where none fits, `opts`, unless
/// it leaves the header one field and a delimiter splitting the header types more numbers (a `;`
/// file most of whose rows carry a column the header does not name).
pub fn csv_fitting_dialect(path: &str, opts: &CsvOptions) -> CsvOptions {
    match Connection::open_in_memory() {
        Ok(conn) => fitting(&conn, path.trim(), opts.clone()),
        Err(_) => opts.clone(),
    }
}

fn fitting(conn: &Connection, path: &str, opts: CsvOptions) -> CsvOptions {
    let numbers = |o: &CsvOptions| -> usize {
        let typed = |o: &CsvOptions| describe_types(conn, &csv_scan_sql(path, o)).map(|cols| cols.iter().filter(|(_, t)| is_numeric_type(t)).count()).unwrap_or(0);
        typed(o).max(typed(&CsvOptions { decimal_comma: true, ..o.clone() }))
    };
    let header = |o: &CsvOptions| csv_field_counts(path, o).and_then(|v| v.first().copied()).unwrap_or(0);
    let own = numbers(&opts);
    let split = header(&opts) >= 2;
    let others: Vec<CsvOptions> = CSV_DELIMS.iter().map(|d| CsvOptions { delim: Some(d.to_string()), ..opts.clone() }).filter(|c| c.delim != opts.delim).collect();
    // (numbers, `opts` itself, header width, earlier in the order): the largest wins.
    let mut best: Option<((usize, bool, usize, usize), CsvOptions)> = None;
    let mut weigh = |key: (usize, bool, usize, usize), c: CsvOptions| {
        if best.as_ref().is_none_or(|(b, _)| key > *b) {
            best = Some((key, c));
        }
    };
    if csv_header_fits(path, &opts) {
        weigh((own, true, header(&opts), usize::MAX), opts.clone());
    }
    for (i, c) in others.iter().enumerate() {
        if csv_header_fits(path, c) {
            let n = numbers(c);
            if !split || n >= own {
                weigh((n, false, header(c), usize::MAX - 1 - i), c.clone());
            }
        }
    }
    if let Some((_, c)) = best {
        return c;
    }
    if !split {
        let mut alt: Option<((usize, usize, usize), CsvOptions)> = None;
        for (i, c) in others.iter().enumerate() {
            let (n, width) = (numbers(c), header(c));
            if width >= 2 && n > own && alt.as_ref().is_none_or(|(b, _)| (n, width, usize::MAX - i) > *b) {
                alt = Some(((n, width, usize::MAX - i), c.clone()));
            }
        }
        if let Some((_, c)) = alt {
            return c;
        }
    }
    opts
}

/// The fields of each row over the first 2 048 rows, read as [`csv_is_ragged`] says; nothing for
/// a file that cannot be read.
fn csv_field_counts(path: &str, opts: &CsvOptions) -> Option<Vec<usize>> {
    let Ok(text) = std::fs::read(path.trim()) else { return None };
    let text = String::from_utf8_lossy(&text);
    let char_of = |s: &Option<String>, or: Option<char>| match s.as_deref() {
        None => or,
        Some(s) => s.chars().next(),
    };
    let d = char_of(&opts.delim, Some(',')).unwrap_or(',');
    let quote = char_of(&opts.quote_char, Some('"'));
    let escape = char_of(&opts.escape_char, quote);
    let mut counts: Vec<usize> = Vec::new();
    let mut fields = 1usize;
    let mut quoted = false;
    let mut field_start = true;
    let mut lead_space = false;
    let mut at_line_start = true;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if Some(c) == escape && escape != quote {
                // An escaped character inside quotes is text, whatever it is.
                chars.next();
            } else if Some(c) == quote {
                if escape == quote && chars.peek() == Some(&c) {
                    // A doubled quote is one quote, text.
                    chars.next();
                } else {
                    quoted = false;
                }
            }
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            if !at_line_start {
                counts.push(fields);
                if counts.len() >= CSV_RAGGED_WINDOW {
                    break;
                }
            }
            fields = 1;
            field_start = true;
            lead_space = false;
            at_line_start = true;
        } else if c == d {
            fields += 1;
            field_start = true;
            lead_space = false;
            at_line_start = false;
        } else {
            if field_start && Some(c) == quote {
                quoted = true;
                field_start = false;
            } else if field_start && c == ' ' && !lead_space {
                // One leading space keeps a field's start: the engine opens a quote after it, and
                // after two, or after a tab, it opens none (C-042).
                lead_space = true;
            } else {
                field_start = false;
            }
            at_line_start = false;
        }
    }
    if !at_line_start && counts.len() < CSV_RAGGED_WINDOW {
        counts.push(fields);
    }
    Some(counts)
}

/// A page's read transaction, rolled back when it goes out of scope still open (a panic between
/// its start and its end), so the connection it holds is never left inside a transaction.
struct ReadTransaction<'a> {
    conn: &'a Connection,
    open: bool,
}

impl Drop for ReadTransaction<'_> {
    fn drop(&mut self) {
        if self.open {
            let _ = self.conn.execute_batch("ROLLBACK");
        }
    }
}

/// A store on the drive is fresh: a database already at its path is refused by name, never a
/// second session's rows beside the first's (docs/questions.md Q16). Asked before anything opens.
pub(crate) fn fresh_at(path: &Path) -> Result<(), StoreError> {
    if path.exists() {
        return Err(StoreError::Open(format!("open {}: a database already stands there; a session store is fresh, move it or snapshot elsewhere", path.display())));
    }
    Ok(())
}

/// Whether reading `path` with `opts` still yields one unsplit column.
pub fn csv_looks_unsplit(path: &str, opts: &CsvOptions) -> bool {
    let Ok(conn) = Connection::open_in_memory() else { return false };
    describe_types(&conn, &csv_scan_sql(path, opts)).map(|c| looks_unsplit(&c)).unwrap_or(false)
}

/// Preview a CSV with no session: a scratch connection reads the file through the scan, and
/// answers the sniffed columns and the first `limit` rows (at most 500). The scan re-reads the
/// file, so a later preview shows the operator's edits.
pub fn preview_csv(path: &str, limit: usize, opts: &CsvOptions) -> Result<RowsPage, StoreError> {
    let path = path.trim();
    if path.is_empty() {
        return Err(StoreError::Open("the CSV path is empty".into()));
    }
    let scan = csv_scan_sql(path, opts);
    let conn = Connection::open_in_memory()?;
    let mut columns: Vec<ColumnInfo> = Vec::new();
    {
        let mut stmt = conn.prepare(&format!("DESCRIBE SELECT * FROM {scan}"))?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            columns.push(ColumnInfo { name: row.get::<_, String>(0)?, data_type: row.get::<_, String>(1)? });
        }
    }
    // The count reads the whole file: a row the reader refuses (a long one past the window) is
    // refused here by its line, never a total of nothing.
    let total = {
        let mut stmt = conn.prepare(&format!("SELECT count(*) FROM {scan}"))?;
        stmt.query_row([], |r| r.get::<_, i64>(0)).map(|n| n.max(0) as u64)?
    };
    let limit = limit.clamp(1, 500);
    let mut stmt = conn.prepare(&format!("SELECT * FROM {scan} LIMIT {limit}"))?;
    let ncols = columns.len();
    let mut rows_out: Vec<Vec<serde_json::Value>> = Vec::new();
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let mut cells = Vec::with_capacity(ncols);
        for i in 0..ncols {
            let v: DuckValue = row.get(i).unwrap_or(DuckValue::Null);
            cells.push(duck_to_json(&v));
        }
        rows_out.push(cells);
    }
    Ok(RowsPage { columns, rows: rows_out, total, last_row: None })
}

/// A page's rows as typed JSON cells.
fn cells_of(mut rows: duckdb::Rows<'_>, ncols: usize) -> Result<Vec<Vec<serde_json::Value>>, StoreError> {
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        let mut cells = Vec::with_capacity(ncols);
        for i in 0..ncols {
            // A value of a type the wrapper does not know (a time of day in nanoseconds) panics in
            // it, as it did before the page was a transaction: the caller's to catch (C-052's panel
            // says so in its place), the transaction ended by the guard on the way out.
            // DECISION PENDING (docs/questions.md Q130): refused by name instead, once the panel
            // that pins the panic asks for the refusal.
            let v: DuckValue = row.get(i).unwrap_or(DuckValue::Null);
            cells.push(duck_to_json(&v));
        }
        out.push(cells);
    }
    Ok(out)
}

/// The cursor of `row`, a row of a base table's page whose columns are `columns`.
fn cursor_of(columns: &[ColumnInfo], row: Option<&Vec<serde_json::Value>>) -> Option<RowCursor> {
    let row = row?;
    let cell = |name: &str| columns.iter().position(|c| c.name == name).and_then(|i| row.get(i));
    Some(RowCursor {
        index_ms: cell("index_ms")?.as_i64()?,
        arrival_ms: cell("arrival_ms")?.as_i64()?,
        seq: cell("seq")?.as_u64()?,
        source: cell("source")?.as_str()?.to_string(),
        key: cell("key")?.as_str().map(str::to_string),
    })
}

fn duck_to_json(v: &DuckValue) -> serde_json::Value {
    use serde_json::Value as J;
    match v {
        DuckValue::Null => J::Null,
        DuckValue::Boolean(b) => J::Bool(*b),
        DuckValue::TinyInt(i) => J::from(*i),
        DuckValue::SmallInt(i) => J::from(*i),
        DuckValue::Int(i) => J::from(*i),
        DuckValue::BigInt(i) => J::from(*i),
        // A 128-bit integer (a HUGEINT, a whole DECIMAL past 18 digits) as a JSON number where 64
        // bits hold it, else its own digits: never wrapped.
        DuckValue::HugeInt(i) => i64::try_from(*i).map(J::from).or_else(|_| u64::try_from(*i).map(J::from)).unwrap_or_else(|_| J::String(i.to_string())),
        DuckValue::UTinyInt(i) => J::from(*i),
        DuckValue::USmallInt(i) => J::from(*i),
        DuckValue::UInt(i) => J::from(*i),
        DuckValue::UBigInt(i) => J::from(*i),
        DuckValue::Float(f) => serde_json::Number::from_f64(*f as f64).map(J::Number).unwrap_or(J::Null),
        DuckValue::Double(f) => serde_json::Number::from_f64(*f).map(J::Number).unwrap_or(J::Null),
        DuckValue::Timestamp(unit, v) => J::from(unit_to_ms(*unit, *v)),
        DuckValue::Text(s) => J::String(s.clone()),
        DuckValue::Date32(d) => J::from((*d as i64).saturating_mul(86_400_000)),
        DuckValue::Time64(unit, v) => J::from(unit_to_ms(*unit, *v)),
        DuckValue::Decimal(d) => {
            d.to_string().parse::<f64>().ok().and_then(serde_json::Number::from_f64).map(J::Number).unwrap_or_else(|| J::String(d.to_string()))
        }
        DuckValue::Interval { months, days, nanos } => {
            J::String(format!("P{months}M{days}DT{}{}.{:09}S", if *nanos < 0 { "-" } else { "" }, nanos.abs() / 1_000_000_000, nanos.abs() % 1_000_000_000))
        }
        DuckValue::Blob(b) => J::String(b.iter().map(|x| format!("{x:02X}")).collect()),
        DuckValue::Enum(s) => J::String(s.clone()),
        // A nested value as the JSON of its parts, each part by this same rule (C-044, C-100): a
        // list or an array as a JSON array; a struct as an object, its members in name order (JSON
        // gives an object's members no order and the suite's JSON keeps none; the column's type
        // names the declared one); a map as `[key, value]` pairs in its order, since its key may
        // be of any type and an object's is text alone; a union as its member's value.
        DuckValue::List(items) | DuckValue::Array(items) => J::Array(items.iter().map(duck_to_json).collect()),
        DuckValue::Struct(members) => J::Object(members.iter().map(|(name, v)| (name.clone(), duck_to_json(v))).collect()),
        DuckValue::Map(entries) => J::Array(entries.iter().map(|(k, v)| J::Array(vec![duck_to_json(k), duck_to_json(v)])).collect()),
        DuckValue::Union(member) => duck_to_json(member),
    }
}

/// A typed cell as the suite's own value, by the series' declared type: what a last value
/// displays as is the suite's display, never the engine's print.
fn duck_to_value(v: &DuckValue, ty: SeriesType) -> Option<Value> {
    match (ty, v) {
        (_, DuckValue::Null) => None,
        (SeriesType::Int, DuckValue::BigInt(i)) => Some(Value::Int(*i)),
        (SeriesType::Int, DuckValue::Int(i)) => Some(Value::Int(*i as i64)),
        // Past 64 bits no `Int` holds it: no value, never a wrapped one.
        (SeriesType::Int, DuckValue::HugeInt(i)) => i64::try_from(*i).ok().map(Value::Int),
        (SeriesType::Int, DuckValue::Double(f)) => Some(Value::Int(*f as i64)),
        (SeriesType::Float, DuckValue::Double(f)) => Some(Value::Float(*f)),
        (SeriesType::Float, DuckValue::Float(f)) => Some(Value::Float(*f as f64)),
        (SeriesType::Float, DuckValue::BigInt(i)) => Some(Value::Float(*i as f64)),
        (SeriesType::Text, DuckValue::Text(s)) => Some(Value::Text(std::sync::Arc::from(s.as_str()))),
        (SeriesType::Time, DuckValue::Timestamp(unit, t)) => {
            chrono::DateTime::from_timestamp_micros(unit_to_us(*unit, *t)).map(|d| Value::Time(d.naive_utc()))
        }
        (_, other) => Some(Value::Text(std::sync::Arc::from(duck_to_json(other).to_string().trim_matches('"')))),
    }
}

fn unit_to_ms(unit: TimeUnit, v: i64) -> i64 {
    match unit {
        TimeUnit::Second => v.saturating_mul(1_000),
        TimeUnit::Millisecond => v,
        TimeUnit::Microsecond => v / 1_000,
        TimeUnit::Nanosecond => v / 1_000_000,
    }
}

fn unit_to_us(unit: TimeUnit, v: i64) -> i64 {
    match unit {
        TimeUnit::Second => v.saturating_mul(1_000_000),
        TimeUnit::Millisecond => v.saturating_mul(1_000),
        TimeUnit::Microsecond => v,
        TimeUnit::Nanosecond => v / 1_000,
    }
}

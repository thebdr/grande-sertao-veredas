//! The server (feature `serve`): the live stream and windowed REST over a running session, and
//! the write surface, gated.
//!
//! Every query is a pure function of its parameters over the session's store, so the server
//! holds no state per client and N clients with N windows cost nothing. The listing and the
//! vitals come from the caches the ingest keeps ([`Live`]), never a store scan: at a plant's
//! scale a scan runs for minutes holding the store's connection, and every endpoint that
//! touches the store convoys behind it.
//!
//! The write surface is a whitelist, not a passthrough: a request names a source and a tag or a
//! message, and only what a rule marks writable resolves. The gates are the handles' own
//! ([`OpcHandle::write_tags`], [`ChannelHandle::send`]), below every caller; this layer checks
//! early for a better answer and maps a refusal onto a status code. There is no endpoint in
//! [`router`] that arms the switch: the shell or the project does that, in process, and the shared
//! instance through its members' holds (C-099, `crate::instance`).
//!
//! Two pieces stand beside [`router`], for the shared instance: [`sql_router`], the read-only SQL
//! route (C-100), kept out of [`router`] because a SELECT reads what the host's user may read; and
//! [`guarded`], the guard that admits a request only with the instance's token, its loopback as
//! the host and no page's origin (C-101).

use std::convert::Infallible;
use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::routing::{get, post};
use serde::Deserialize;
use serde_json::{Value as Json_, json};
use tokio::net::TcpListener;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};

use veredas_core::opc::{StatusCode as OpcStatus, Variant, WriteError};
use veredas_core::{SeriesRef, SeriesType, now_unix_ms};

use crate::channel::SendError;
use crate::session::{HealthState, Live};
use crate::store::{RowCursor, RowsQuery, SQL_TIME_LIMIT, StoreError, WalkQuery};

/// The downsampling the windows use, a module of every build's (C-034).
pub use crate::lttb;

/// The point budget bounds of a windowed query: fewer than ten points draw nothing, more than
/// five thousand draw nothing a screen can show.
pub const POINTS_MIN: usize = 10;
pub const POINTS_MAX: usize = 5_000;
pub const POINTS_DEFAULT: usize = 1_000;
/// Rows per page when the client names no limit.
pub const ROWS_DEFAULT: usize = 200;

pub(crate) type ApiError = (StatusCode, Json<Json_>);

pub(crate) fn err(status: StatusCode, message: impl Into<String>) -> ApiError {
    (status, Json(json!({ "error": message.into() })))
}

fn store_err(e: StoreError) -> ApiError {
    match e {
        StoreError::UnknownTable(t) => err(StatusCode::NOT_FOUND, format!("unknown table `{t}`")),
        e @ StoreError::NotWalkable(_) => err(StatusCode::BAD_REQUEST, e.to_string()),
        other => err(StatusCode::INTERNAL_SERVER_ERROR, other.to_string()),
    }
}

fn query_failed() -> ApiError {
    err(StatusCode::INTERNAL_SERVER_ERROR, "the store query did not complete")
}

/// Everything the server exposes, over one session. A constructor, so a test and a shell serve
/// the same router.
pub fn router(live: Arc<Live>) -> Router {
    Router::new()
        .route("/events", get(sse_events))
        .route("/api/session", get(session))
        .route("/api/series", get(series))
        .route("/api/series/data", get(series_data))
        .route("/api/tables", get(tables))
        .route("/api/table/data", get(table_data))
        .route("/api/opc/read", get(opc_read))
        .route("/api/opc/write", post(opc_write))
        .route("/api/channels/send", post(channel_send))
        .route("/api/log/lines", get(log_lines))
        .route("/api/log/events", get(log_events))
        .with_state(live)
}

/// Serve on a bound listener until the runtime stops.
pub async fn serve(listener: TcpListener, live: Arc<Live>) -> std::io::Result<()> {
    axum::serve(listener, router(live)).await
}

/// The store's time axis "now": the plant's local clock read as if UTC, the axis a stamped line
/// lands on. A client computes "the last N minutes" against this, never its own clock.
pub fn store_now_ms() -> i64 {
    chrono::Local::now().naive_local().and_utc().timestamp_millis()
}

fn health_label(state: &HealthState) -> (&'static str, Option<String>) {
    match state {
        HealthState::Waiting => ("waiting", None),
        HealthState::Live => ("live", None),
        HealthState::Idle { silence_ms } => ("idle", Some(format!("silent for {} s", silence_ms / 1000))),
        HealthState::Retrying(why) => ("retrying", Some(why.clone())),
        HealthState::Ended => ("ended", None),
        HealthState::Failed(why) => ("failed", Some(why.clone())),
    }
}

/// The `/api/session` body, and the stream's `hello`: what runs, its sources and their health,
/// the store's vitals and the ingest's counters (the rows a window let go among them), the
/// window's span when the store is kept as one, the two clocks' now, the switch's position.
/// Nothing here queries the store: the session endpoint answers while the store grinds a heavy
/// window.
pub fn snapshot(live: &Live) -> Json_ {
    let mut body = json!({
        "running": !live.stopped.load(std::sync::atomic::Ordering::Relaxed),
        "session_name": live.name,
        "started_ms": live.started_ms,
        "start_ms": live.start_ms,
        "window_ms": live.window_ms,
        "now_ms": store_now_ms(),
        "arrival_now_ms": now_unix_ms(),
        "writes_armed": live.writes_armed(),
        "sources": live.sources.iter().map(|s| json!({
            "id": s.id,
            "display_name": s.display_name,
            "kind": s.kind,
            "has_timestamp": s.has_timestamp,
        })).collect::<Vec<_>>(),
    });
    if let Ok(h) = live.health.read() {
        let mut health = serde_json::Map::new();
        for (id, s) in h.iter() {
            let (label, detail) = health_label(&s.state);
            health.insert(
                id.clone(),
                json!({
                    "state": label,
                    "detail": detail,
                    "count": s.count,
                    "last_arrival_ms": s.last_arrival_ms,
                    "last_ts": s.last_ts.map(|t| t.and_utc().timestamp_millis()),
                    "history_read": s.history_read,
                }),
            );
        }
        body["health"] = Json_::Object(health);
    }
    if let Ok(v) = live.vitals.read() {
        body["samples"] = json!(v.samples);
        body["store_bytes"] = json!(v.bytes);
        body["type_conflicts"] = json!(v.type_conflicts);
    }
    if let Ok(r) = live.recording_status.read() {
        body["recording"] = match r.as_ref() {
            None => Json_::Null,
            Some(r) => json!({
                "file": r.file.display().to_string(),
                "limit_bytes": r.limit_bytes,
                "written_bytes": r.written_bytes,
                "recorded_rows": r.recorded_rows,
                "unrecorded_rows": r.unrecorded_rows,
                "let_go_rows": r.let_go_rows,
                "stopped_why": r.stopped_why,
            }),
        };
    }
    if let Ok(c) = live.counters.read() {
        body["counters"] = json!({
            "lines": c.lines,
            "polls": c.polls,
            "messages": c.messages,
            "rows": c.rows,
            "failures": c.failures,
            "store_errors": c.store_errors,
            "frames": c.frames,
            "passes": c.passes,
            "evicted": c.evicted,
            "fault_copies": c.fault_copies,
            "last_fault_copy": c.last_fault_copy,
            "last_error": c.last_error,
        });
    }
    body
}

/// The live stream: a `hello` with the session snapshot on connect, then every data frame the
/// ingest broadcasts; a client that lags gets a `lag` event where its frames were dropped, its
/// cue to re-window over REST. Keep-alive comments hold an idle connection open.
async fn sse_events(State(live): State<Arc<Live>>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = live.subscribe();
    let hello = snapshot(&live).to_string();
    let first = tokio_stream::once(Ok(Event::default().event("hello").data(hello)));
    let data = BroadcastStream::new(rx).map(|msg| {
        Ok(match msg {
            Ok(frame) => Event::default().event("data").data(frame.as_ref()),
            Err(tokio_stream::wrappers::errors::BroadcastStreamRecvError::Lagged(n)) => Event::default().event("lag").data(format!("frames dropped: {n}")),
        })
    });
    Sse::new(first.chain(data)).keep_alive(KeepAlive::new().interval(std::time::Duration::from_secs(5)))
}

async fn session(State(live): State<Arc<Live>>) -> Json<Json_> {
    Json(snapshot(&live))
}

fn type_name(ty: SeriesType) -> &'static str {
    match ty {
        SeriesType::Int => "int",
        SeriesType::Float => "float",
        SeriesType::Text => "text",
        SeriesType::Time => "time",
    }
}

/// Every series the session carries, from the ingest's cache, sorted by source then series.
async fn series(State(live): State<Arc<Live>>) -> Result<Json<Json_>, ApiError> {
    let cache = live.series.read().map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "the series cache is poisoned"))?;
    let mut out: Vec<Json_> = cache
        .values()
        .map(|s| {
            json!({
                "source": s.series.source.as_str(),
                "series": s.series.series.as_ref(),
                "type": type_name(s.ty),
                "count": s.count,
                "keys": s.keys,
                "keys_capped": s.keys_capped,
                "last_ms": s.last_index_ms,
                "last_value": s.last_value,
            })
        })
        .collect();
    out.sort_by(|a, b| (a["source"].as_str(), a["series"].as_str()).cmp(&(b["source"].as_str(), b["series"].as_str())));
    Ok(Json(json!({ "series": out })))
}

#[derive(Debug, Deserialize)]
pub struct SeriesDataParams {
    pub source: String,
    pub series: String,
    pub key: Option<String>,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub points: Option<usize>,
}

/// The point budget a window is sampled to: the default when none is asked, else clamped.
#[doc(hidden)]
pub fn budget(points: Option<usize>) -> usize {
    points.unwrap_or(POINTS_DEFAULT).clamp(POINTS_MIN, POINTS_MAX)
}

fn window_body(raw: Vec<(i64, f64)>, points: Option<usize>) -> Json_ {
    let total = raw.len();
    let shown = lttb::downsample(&raw, budget(points));
    json!({
        "points": shown.iter().map(|(t, v)| json!([t, v])).collect::<Vec<_>>(),
        "total": total,
        "downsampled": shown.len() < total,
    })
}

/// A numeric window of one series, downsampled server-side to the client's point budget so
/// every client sees the same picture for the same window.
async fn series_data(State(live): State<Arc<Live>>, Query(p): Query<SeriesDataParams>) -> Result<Json<Json_>, ApiError> {
    let store = Arc::clone(&live.store);
    let (from, to) = (p.from.unwrap_or(i64::MIN), p.to.unwrap_or(i64::MAX));
    let (source, series, key) = (p.source, p.series, p.key);
    let raw = tokio::task::spawn_blocking(move || {
        store
            .query_numeric(&SeriesRef::new(&source, &series), key.as_deref(), from, to)
            .into_iter()
            .map(|pt| (pt.index_ms, pt.value))
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|_| query_failed())?;
    Ok(Json(window_body(raw, p.points)))
}

/// The store's catalog: every base table, the samples table and every view, with columns and
/// a row count where one is exact.
async fn tables(State(live): State<Arc<Live>>) -> Result<Json<Json_>, ApiError> {
    let store = Arc::clone(&live.store);
    let infos = tokio::task::spawn_blocking(move || store.list_tables()).await.map_err(|_| query_failed())?.map_err(store_err)?;
    let out: Vec<Json_> = infos
        .into_iter()
        .map(|t| {
            json!({
                "name": t.name,
                "kind": t.kind.as_str(),
                "columns": t.columns.iter().map(|c| json!({ "name": c.name, "type": c.data_type })).collect::<Vec<_>>(),
                "rows": t.rows,
            })
        })
        .collect();
    Ok(Json(json!({ "tables": out })))
}

#[derive(Debug, Deserialize)]
pub struct TableDataParams {
    pub name: String,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
    /// A numeric column charted against the time column, shaped like a series window.
    pub y: Option<String>,
    pub key: Option<String>,
    pub points: Option<usize>,
    /// A walk's last row read (C-041): its time, arrival, sequence and source together, its key
    /// when it had one; the page is then the rows past it.
    pub last_ms: Option<i64>,
    pub last_arrival: Option<i64>,
    pub last_seq: Option<u64>,
    pub last_source: Option<String>,
    pub last_key: Option<String>,
}

/// A walk's last row named in part.
const WALK_NAMED_WHOLE: &str = "a walk's last row is named whole: `last_ms`, `last_arrival`, `last_seq` and `last_source` together, `last_key` beside them when it had a key";

/// Typed rows of a table, windowed and paged, or with `y` one column charted; a base table's
/// page gives the cursor of its last row, and with one (`last_*`) it is the rows past it.
async fn table_data(State(live): State<Arc<Live>>, Query(p): Query<TableDataParams>) -> Result<Json<Json_>, ApiError> {
    let store = Arc::clone(&live.store);
    if let Some(y) = p.y {
        let (from, to) = (p.from.unwrap_or(i64::MIN), p.to.unwrap_or(i64::MAX));
        let (name, key) = (p.name, p.key);
        let raw = tokio::task::spawn_blocking(move || store.query_table_series(&name, &y, key.as_deref(), from, to))
            .await
            .map_err(|_| query_failed())?
            .map_err(store_err)?;
        return Ok(Json(window_body(raw.into_iter().map(|pt| (pt.index_ms, pt.value)).collect(), p.points)));
    }
    // A walk goes on from the last row it read, named whole; a page by offset from none.
    let last_read = match (p.last_ms, p.last_arrival, p.last_seq, p.last_source) {
        (None, None, None, None) if p.last_key.is_none() => None,
        (Some(index_ms), Some(arrival_ms), Some(seq), Some(source)) => Some(RowCursor { index_ms, arrival_ms, seq, source, key: p.last_key }),
        _ => return Err(err(StatusCode::BAD_REQUEST, WALK_NAMED_WHOLE)),
    };
    if last_read.is_some() && p.offset.is_some_and(|o| o > 0) {
        return Err(err(StatusCode::BAD_REQUEST, "a walk goes on from its last row read, never from an offset"));
    }
    let limit = p.limit.unwrap_or(ROWS_DEFAULT);
    let offset = p.offset.unwrap_or(0);
    let name = p.name;
    let page = match last_read {
        Some(last_read) => {
            let q = WalkQuery { from_ms: p.from, to_ms: p.to, last_read: Some(last_read), limit };
            tokio::task::spawn_blocking(move || store.walk_rows(&name, &q)).await
        }
        None => {
            let q = RowsQuery { from_ms: p.from, to_ms: p.to, limit, offset };
            tokio::task::spawn_blocking(move || store.query_rows(&name, &q)).await
        }
    }
    .map_err(|_| query_failed())?
    .map_err(store_err)?;
    let truncated = page.total as usize > page.rows.len() + offset;
    Ok(Json(json!({
        "schema": page.columns.iter().map(|c| json!({ "name": c.name, "type": c.data_type })).collect::<Vec<_>>(),
        "rows": page.rows,
        "total": page.total,
        "truncated": truncated,
        "last_row": page.last_row,
    })))
}

// ---- a log's lines (C-102) ---------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct LogLinesParams {
    source: String,
    after: Option<u64>,
    limit: Option<usize>,
}

fn no_log(source: &str) -> ApiError {
    err(StatusCode::NOT_FOUND, format!("`{source}` is no log of this session"))
}

/// A log's kept lines, matched or not: after a place, oldest first, or the newest.
async fn log_lines(State(live): State<Arc<Live>>, Query(p): Query<LogLinesParams>) -> Result<Json<crate::session::KeptLines>, ApiError> {
    live.kept_lines(&p.source, p.after, p.limit).map(Json).ok_or_else(|| no_log(&p.source))
}

#[derive(Debug, Deserialize)]
struct LogEventsParams {
    source: String,
    after: Option<u64>,
}

/// A log's lines as they come: a `lines` event with the kept lines after `after` (all kept with
/// none), then a `lines` event for each batch the pump takes, every line once and in its place's
/// order. A reader that falls behind is filled from the kept lines; lines let go before it read
/// them are a `lost` event with their count, where they were. Keep-alive comments hold an idle
/// stream.
async fn log_events(State(live): State<Arc<Live>>, Query(p): Query<LogEventsParams>) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, ApiError> {
    // Subscribed before the kept lines are read: a batch taken between the two is in one of them,
    // and its place says which.
    let mut rx = live.subscribe_lines();
    let first = live.kept_lines(&p.source, p.after, None).ok_or_else(|| no_log(&p.source))?;
    let source = first.source.clone();
    let (tx, out) = tokio::sync::mpsc::channel::<Event>(16);
    tokio::spawn(async move {
        fn lines_event(lines: &[crate::session::KeptLine]) -> Event {
            Event::default().event("lines").data(json!({ "lines": lines }).to_string())
        }
        // The next place this reader is owed.
        let mut next = p.after.map_or(first.first_seq, |a| a + 1);
        if first.first_seq > next && tx.send(Event::default().event("lost").data((first.first_seq - next).to_string())).await.is_err() {
            return;
        }
        next = next.max(first.first_seq);
        if !first.lines.is_empty() {
            next = first.lines.last().map_or(next, |l| l.seq + 1);
            if tx.send(lines_event(&first.lines)).await.is_err() {
                return;
            }
        }
        loop {
            // A reader gone ends the task, though no line comes to find it gone.
            let got = tokio::select! {
                got = rx.recv() => got,
                _ = tx.closed() => return,
            };
            let events: Vec<Event> = match got {
                Ok(batch) if batch.source == source => {
                    let fresh: Vec<_> = batch.lines.iter().filter(|l| l.seq >= next).cloned().collect();
                    match fresh.last() {
                        Some(last) => {
                            next = last.seq + 1;
                            vec![lines_event(&fresh)]
                        }
                        None => Vec::new(),
                    }
                }
                Ok(_) => Vec::new(),
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    // Behind: the kept lines fill what the dropped batches carried.
                    let Some(kept) = live.kept_lines(&source, Some(next.saturating_sub(1)), None) else { return };
                    let mut out = Vec::new();
                    if kept.first_seq > next {
                        out.push(Event::default().event("lost").data((kept.first_seq - next).to_string()));
                        next = kept.first_seq;
                    }
                    let fresh: Vec<_> = kept.lines.into_iter().filter(|l| l.seq >= next).collect();
                    if let Some(last) = fresh.last() {
                        next = last.seq + 1;
                        out.push(lines_event(&fresh));
                    }
                    out
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
            };
            for e in events {
                if tx.send(e).await.is_err() {
                    return;
                }
            }
        }
    });
    let stream = tokio_stream::wrappers::ReceiverStream::new(out).map(Ok);
    Ok(Sse::new(stream).keep_alive(KeepAlive::new().interval(std::time::Duration::from_secs(5))))
}

// ---- the write surface -------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct TagRef {
    pub source: String,
    pub tag: String,
}

/// The text of a read value, as a plant operator reads it.
fn variant_text(v: &Variant) -> String {
    match v {
        Variant::Boolean(b) => b.to_string(),
        Variant::SByte(x) => x.to_string(),
        Variant::Byte(x) => x.to_string(),
        Variant::Int16(x) => x.to_string(),
        Variant::UInt16(x) => x.to_string(),
        Variant::Int32(x) => x.to_string(),
        Variant::UInt32(x) => x.to_string(),
        Variant::Int64(x) => x.to_string(),
        Variant::UInt64(x) => x.to_string(),
        Variant::Float(x) => x.to_string(),
        Variant::Double(x) => x.to_string(),
        Variant::String(s) => s.value().clone().unwrap_or_default(),
        other => format!("{other:?}"),
    }
}

/// One polled tag read on demand. Reading needs no switch: it shows nothing a chart does not.
async fn opc_read(State(live): State<Arc<Live>>, Query(q): Query<TagRef>) -> Result<Json<Json_>, ApiError> {
    let handle = live.opc_handle(&q.source).ok_or_else(|| err(StatusCode::NOT_FOUND, format!("`{}` is no OPC source of this session", q.source)))?;
    let node = handle
        .spec()
        .tag(&q.tag)
        .ok_or_else(|| err(StatusCode::NOT_FOUND, format!("`{}` / `{}` is not a tag in this session", q.source, q.tag)))?
        .node_id
        .clone();
    let reads = handle.read(vec![node]).await.map_err(|e| err(StatusCode::BAD_GATEWAY, e.to_string()))?;
    let Some(read) = reads.first() else {
        return Err(err(StatusCode::BAD_GATEWAY, "the server returned no value"));
    };
    Ok(Json(json!({
        "source": q.source,
        "tag": q.tag,
        "ok": read.is_good(),
        "value": read.value.as_ref().map(variant_text),
        "status": read.status.to_string(),
    })))
}

/// Coerce the operator's text to the tag's type. Refused rather than guessed: writing 0 because
/// `on` did not parse would be worse than an error.
pub fn coerce(value: &str, ty: SeriesType) -> Result<Variant, String> {
    let v = value.trim();
    match ty {
        SeriesType::Int => match v.to_ascii_lowercase().as_str() {
            "true" | "on" => Ok(Variant::Int32(1)),
            "false" | "off" => Ok(Variant::Int32(0)),
            _ => v.parse::<i32>().map(Variant::Int32).map_err(|_| format!("`{v}` is not a whole number")),
        },
        SeriesType::Float => v.parse::<f64>().map(Variant::Double).map_err(|_| format!("`{v}` is not a number")),
        SeriesType::Text => Ok(Variant::from(v)),
        SeriesType::Time => Err("writing a time-typed tag is not supported".to_string()),
    }
}

/// A refusal on a status code. The switch off and a tag not writable are 403: the capability
/// exists, it is switched off or not granted. A write the plant never saw is 503; one that may
/// have reached it is 504, and the text says so.
fn refused(e: WriteError) -> ApiError {
    err(StatusCode::from_u16(refused_code(&e)).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR), e.to_string())
}

/// The status an OPC write's refusal answers with, for the test that pins the mapping.
#[doc(hidden)]
pub fn refused_code(e: &WriteError) -> u16 {
    match e {
        WriteError::Disarmed | WriteError::NotWritable { .. } => 403,
        WriteError::NotSent(_) => 503,
        WriteError::Unconfirmed(_) => 504,
    }
}

/// The largest body a write or a send carries: a tag's value or a message's fields, never a
/// file. The body is read after the switch, so nothing of a disarmed request's is taken in.
const BODY_LIMIT: usize = 64 * 1024;

/// The body of a write or a send, read after the switch up to the limit and parsed: a body that
/// is no JSON, or not the shape, is 400 in the same error form as every other refusal, one over
/// the limit 413 in it, never the framework's text (its extractor would have answered before
/// the switch, in plain text).
pub(crate) async fn read_body<T: serde::de::DeserializeOwned>(req: axum::extract::Request, what: &str) -> Result<T, ApiError> {
    let bytes = axum::body::to_bytes(req.into_body(), BODY_LIMIT).await.map_err(|e| {
        if over_limit(&e) {
            err(StatusCode::PAYLOAD_TOO_LARGE, format!("the body is not {what}: over {BODY_LIMIT} bytes"))
        } else {
            err(StatusCode::BAD_REQUEST, format!("the body is not {what}: {e}"))
        }
    })?;
    serde_json::from_slice(&bytes).map_err(|e| err(StatusCode::BAD_REQUEST, format!("the body is not {what}: {e}")))
}

/// Whether a body's read failed on the limit, wherever the limit's error sits in the chain.
fn over_limit(e: &axum::Error) -> bool {
    let mut cause: Option<&(dyn std::error::Error + 'static)> = Some(e);
    while let Some(c) = cause {
        if c.is::<http_body_util::LengthLimitError>() {
            return true;
        }
        cause = c.source();
    }
    false
}

#[derive(Debug, Deserialize)]
pub struct TagWrite {
    pub source: String,
    pub tag: String,
    pub value: String,
}

/// Write one writable tag. The switch is checked first, before a byte of the body is read, so a
/// disarmed session answers before anything is coerced; then the tag against the whitelist; the
/// handle checks both again.
async fn opc_write(State(live): State<Arc<Live>>, req: axum::extract::Request) -> Result<Json<Json_>, ApiError> {
    if !live.writes_armed() {
        return Err(refused(WriteError::Disarmed));
    }
    let body: TagWrite = read_body(req, "a tag write (source, tag, value as text)").await?;
    let handle = live.opc_handle(&body.source).ok_or_else(|| {
        err(StatusCode::FORBIDDEN, format!("`{}` / `{}` is not a writable tag in this session", body.source, body.tag))
    })?;
    let ty = handle
        .writable_type(&body.tag)
        .ok_or_else(|| refused(WriteError::NotWritable { source_id: body.source.clone(), tag: body.tag.clone() }))?;
    let variant = coerce(&body.value, ty).map_err(|e| err(StatusCode::BAD_REQUEST, e))?;
    let statuses = handle.write_tags(vec![(body.tag.clone(), variant)]).await.map_err(refused)?;
    let ok = statuses.iter().all(OpcStatus::is_good);
    Ok(Json(json!({ "ok": ok, "status": statuses.first().map(|s| s.to_string()) })))
}

#[derive(Debug, Deserialize)]
pub struct MessageSend {
    pub source: String,
    /// The peer to send to; absent, the channel's one peer (refused when there are several).
    pub to: Option<u64>,
    pub message: String,
    #[serde(default)]
    pub fields: std::collections::HashMap<String, String>,
}

/// A channel send's refusal on a status code: the switch and a peer not there 403 and 503 as a
/// write's; the catalog's refusals 400; a worker gone or silent 503, a channel's wire carrying
/// no confirmation of its own, so no send of it is ever "maybe seen".
fn send_refused(e: SendError) -> ApiError {
    let code = match e {
        SendError::Disarmed => StatusCode::FORBIDDEN,
        SendError::UnknownMessage(_) | SendError::Compose { .. } | SendError::EmptyBody(_) | SendError::Framing { .. } => StatusCode::BAD_REQUEST,
        SendError::NoPeer(_) | SendError::NoPeers | SendError::WorkerGone => StatusCode::SERVICE_UNAVAILABLE,
    };
    err(code, e.to_string())
}

/// Compose and send one catalog message on a channel. The same switch gates it: disarmed, the
/// request is refused before the body is read or the catalog consulted; an unknown channel is
/// refused by name as an unknown OPC source is.
async fn channel_send(State(live): State<Arc<Live>>, req: axum::extract::Request) -> Result<Json<Json_>, ApiError> {
    if !live.writes_armed() {
        return Err(send_refused(SendError::Disarmed));
    }
    let body: MessageSend = read_body(req, "a message send (source, message, fields, an optional peer)").await?;
    let handle = live
        .channel_handle(&body.source)
        .ok_or_else(|| err(StatusCode::FORBIDDEN, format!("`{}` is no channel of this session", body.source)))?
        .clone();
    let (to, message, fields) = (body.to, body.message, body.fields);
    tokio::task::spawn_blocking(move || handle.send(to, &message, fields))
        .await
        .map_err(|_| query_failed())?
        .map_err(send_refused)?;
    Ok(Json(json!({ "ok": true })))
}

// ---- the read-only SQL route (C-100) ----------------------------------------------------------

/// A query someone wrote: one SELECT, a page of its rows (`limit`, 200 when none, at most 2 000,
/// after `offset`), and the time it may run, at most and by default 30 s.
#[derive(Debug, Deserialize)]
pub struct SqlRequest {
    pub sql: String,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
    pub time_limit_ms: Option<u64>,
}

/// The read-only SQL route (C-100), `POST /api/sql`, a router of its own: not in [`router`], which
/// supervisão nests for its page, because a SELECT reads whatever the engine's table functions
/// reach (the host user's files, the network through the engine's HTTP reader). The shared
/// instance serves it behind its guard (C-101).
pub fn sql_router(live: Arc<Live>) -> Router {
    Router::new().route("/api/sql", post(sql_query)).with_state(live)
}

/// A refusal of the SQL route: the engine's own refusal or error 400 in its text (a statement
/// that is no single SELECT among them), a query stopped at its time 504.
fn sql_refused(e: StoreError) -> ApiError {
    match e {
        StoreError::Interrupted { .. } => err(StatusCode::GATEWAY_TIMEOUT, e.to_string()),
        StoreError::Duck(e) => err(StatusCode::BAD_REQUEST, e.to_string()),
        other => err(StatusCode::INTERNAL_SERVER_ERROR, other.to_string()),
    }
}

/// One SELECT's page of rows, typed like a table's page, with whether more follow.
async fn sql_query(State(live): State<Arc<Live>>, req: axum::extract::Request) -> Result<Json<Json_>, ApiError> {
    let body: SqlRequest = read_body(req, "a query (sql, an optional limit, offset and time_limit_ms)").await?;
    let limit = body.limit.unwrap_or(ROWS_DEFAULT);
    let offset = body.offset.unwrap_or(0);
    let time = body.time_limit_ms.map(std::time::Duration::from_millis).unwrap_or(SQL_TIME_LIMIT).min(SQL_TIME_LIMIT);
    let store = Arc::clone(&live.store);
    let page = tokio::task::spawn_blocking(move || store.query_sql(&body.sql, limit, offset, time))
        .await
        .map_err(|_| query_failed())?
        .map_err(sql_refused)?;
    Ok(Json(json!({
        "schema": page.columns.iter().map(|c| json!({ "name": c.name, "type": c.data_type })).collect::<Vec<_>>(),
        "rows": page.rows,
        "truncated": page.truncated,
    })))
}

// ---- the guard (C-101) -------------------------------------------------------------------------

/// What a request to the shared instance must carry: its token, and its loopback address as the
/// host it names.
#[derive(Clone)]
pub struct Guard {
    token: Arc<str>,
    hosts: Arc<[String]>,
}

impl Guard {
    /// A guard for a server on the loopback at `port`: the host a request names is
    /// `127.0.0.1:<port>`, `localhost:<port>` or `[::1]:<port>`, and it carries `token`.
    pub fn loopback(token: impl Into<String>, port: u16) -> Guard {
        let hosts = vec![format!("127.0.0.1:{port}"), format!("localhost:{port}"), format!("[::1]:{port}")];
        Guard { token: Arc::from(token.into()), hosts: Arc::from(hosts) }
    }
}

/// `router` behind the guard (C-101): a request is admitted only when it names one host of the
/// guard's (its one `Host` header, and the authority of a request line in absolute form), carries
/// no `Origin` (the instance serves no page, so a request a page makes is none of its users'), and
/// carries the token as `Authorization: Bearer <token>`, compared in constant time. Refused: a
/// host or an origin 403, the token missing or wrong 401; nothing of the request is read.
pub fn guarded(router: Router, guard: Guard) -> Router {
    router.layer(axum::middleware::from_fn_with_state(guard, admit))
}

async fn admit(State(guard): State<Guard>, req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let headers = req.headers();
    let mut hosts = headers.get_all(axum::http::header::HOST).iter();
    let host = match (hosts.next().map(|h| h.to_str()), hosts.next()) {
        (Some(Ok(h)), None) => h.to_string(),
        _ => return err(StatusCode::FORBIDDEN, "a request names one host, this instance's").into_response(),
    };
    let ours = |h: &str| guard.hosts.iter().any(|ok| ok.eq_ignore_ascii_case(h));
    let authority_ok = req.uri().authority().is_none_or(|a| ours(a.as_str()));
    if !ours(&host) || !authority_ok {
        return err(StatusCode::FORBIDDEN, format!("the host `{host}` is not this instance's")).into_response();
    }
    if headers.contains_key(axum::http::header::ORIGIN) {
        return err(StatusCode::FORBIDDEN, "a request a page makes is refused: the instance serves no page").into_response();
    }
    let presented = headers.get(axum::http::header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    if !presented.is_some_and(|t| same_text(t.as_bytes(), guard.token.as_bytes())) {
        let mut refused = err(StatusCode::UNAUTHORIZED, "the request carries no token of this instance's").into_response();
        refused.headers_mut().insert(axum::http::header::WWW_AUTHENTICATE, axum::http::HeaderValue::from_static("Bearer"));
        return refused;
    }
    next.run(req).await
}

/// Two texts compared in a time that does not depend on where they differ.
fn same_text(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

impl IntoResponse for crate::session::SessionError {
    fn into_response(self) -> axum::response::Response {
        err(StatusCode::INTERNAL_SERVER_ERROR, self.to_string()).into_response()
    }
}

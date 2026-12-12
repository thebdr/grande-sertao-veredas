//! veredas-portal: the gateway of Veredas 2.
//!
//! The one point where the suite exchanges data with the outside world (`docs/portal-plan.md`):
//! it reads the plant's logs, telegrams and OPC UA servers by configuration, stores every
//! protocol's data alike, and serves it, and its gated writes, to every other component.
//!
//! - [`encoding`]: text decoded from a plant's files, the encoding detected lazily.
//! - [`family`]: a rotating file family, resolved in rotation order from its names.
//! - [`timestamp`]: the stamp a line carries, located and parsed by a per-source rule.
//! - [`lttb`]: a window of points downsampled to a budget with its shape kept, in every build: the
//!   server's windows and a reader's of the raw points alike.
//! - [`tail`]: one growing file, or a family through its rotations, followed with no line lost
//!   or duplicated; a start point in the past replayed and handed off live.
//! - [`source`]: the line-producing worker model: a merged, tagged stream of every source.
//! - [`capture`]: a line read into typed series by a regex rule.
//! - [`channel`]: a telegram channel to a device, by a channel file, a catalog and reply rules.
//! - [`opc`]: an OPC UA source compiled into core's poll spec, polled into tables by rules.
//! - [`store`] (feature `store`): the DuckDB session store, every protocol's data stored alike.
//! - [`session`] (feature `store`): a project's sources running, pumped into the store; health,
//!   the series listing and the vitals kept by the ingest.
//! - [`serve`] (feature `serve`): the live stream, windowed REST and the gated write surface over
//!   a session.
//! - [`peer`] (feature `peer`): another portal's HTTP interface read over a socket, and a shared
//!   instance's joined (C-095, C-099); the client, with no store and no engine.
//! - [`shared`] (feature `peer`): a project's shared instance found, started and joined (C-099).
//! - [`instance`] (feature `serve`): the shared instance itself, the one session a host's users
//!   of a project share (C-099), behind its token (C-101), with the read-only SQL route (C-100).
//! - [`project`]: the project file, `veredas-project`, checked whole before anything starts, and
//!   Veredas 1's folder read into it.
//!
//! Nothing here names a device, a vendor or a product: what a plant's files and telegrams mean
//! is configuration (`docs/questions.md` Q8). Reading a plant's file never blocks its writer.

pub mod capture;
pub mod channel;
pub mod encoding;
pub mod family;
pub mod grep;
pub mod lttb;
pub mod opc;
#[cfg(feature = "serve")]
pub mod instance;
#[cfg(feature = "peer")]
pub mod peer;
pub mod source;
pub mod project;
pub mod secrets;
#[cfg(feature = "peer")]
pub mod shared;
#[cfg(feature = "store")]
pub mod session;
#[cfg(feature = "serve")]
pub mod serve;
#[cfg(feature = "store")]
pub mod store;
pub mod tail;
pub mod timestamp;

/// The most rows one page of a table may hold: the store's cap on a table's page and on a query's
/// (C-041, C-100), and the page a reader asks for, so a light build reading another portal's
/// pages (the `peer` client) pages at the cap the store keeps (C-034).
pub const MAX_PAGE: usize = 2_000;

/// A row of a base table by the values that order its page (C-041): its time, its arrival, its
/// sequence, its source and its key, each newest first. A walk passes the last row it read and is
/// given the rows past it, exact while rows arrive and while the window trims the oldest (C-090).
/// In every build, so a reader of another portal's pages walks them too.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RowCursor {
    pub index_ms: i64,
    pub arrival_ms: i64,
    pub seq: u64,
    pub source: String,
    pub key: Option<String>,
}

pub use capture::{CaptureError, CaptureOutcome, CaptureRule, named_groups};
pub use encoding::{DetectedEncoding, detect};
pub use family::{ActiveMode, FamilyFile, FamilySpec, OrderKey};
pub use source::{Disconnected, Emitter, LineEvent, Source, SourceSet, WorkerReport};
pub use tail::{
    FamilyStart, FamilyTailConfig, FamilyTailSource, FileStart, FileTailSource, TailConfig,
};
pub use timestamp::{TimestampExtractor, TimestampSpec};
pub use veredas_core::{
    Quality, Sample, SeriesRef, SeriesType, SourceError, SourceHandle, SourceId, Value,
    now_unix_ms, stop_flag,
};

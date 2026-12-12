//! The shared instance, its own side (C-099; feature `serve`): `veredas-portal --instance
//! <project.toml>` runs a project's session for every user of it on the host, on the loopback,
//! behind its token (C-101), and stops when its last member has left.
//!
//! Its life: the project's lock taken first (held, another instance serves the project: exit
//! [`EXIT_HELD`], no session started); the session started; the server bound on `127.0.0.1` at a
//! port the system picks; the rendezvous written (`crate::shared`); then members join, hold the
//! switch armed, and leave. It stops when no member has joined [`FIRST_MEMBER_WAIT`] after its
//! start, when its last member left and none joined in [`LAST_LEAVE_GRACE`], or on SIGTERM or
//! SIGINT: the rendezvous removed first, so no user finds it stopping, then the server, then the
//! session (its sources joined, its store and recording closed as a standalone stop closes them),
//! the lock released last.
//!
//! **The switch**: armed while the project arms it (its `[session]` `writes`, the base) or any
//! member holds an arm. A member's hold is placed and released by `POST /api/arming`, whose
//! answer says whether the switch was armed before it (docs/questions.md Q320 2 (a): a run that
//! finds it armed leaves it so, and says it found it so); a member that leaves releases its hold,
//! so a run that dies mid-test never leaves the plant armed. The route answers the instance's
//! token alone: a page never arms.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use serde_json::{Value as Json_, json};
use thiserror::Error;
use tokio_stream::StreamExt;

use crate::serve::{self, ApiError, Guard};
use crate::session::{Live, Session, SessionError};
pub use crate::shared::{EXIT_HELD, FIRST_MEMBER_WAIT, HEARTBEAT, LAST_LEAVE_GRACE};
use crate::shared::{self, PORTAL_VERSION, Place, Rendezvous, SharedError};

/// How an instance runs: where its users find it, and its two waits.
#[derive(Debug, Clone)]
pub struct InstanceConfig {
    /// The folder of instances.
    pub dir: PathBuf,
    /// How long it waits for its first member.
    pub first_member: Duration,
    /// How long it waits, its last member gone, for another.
    pub grace: Duration,
}

impl InstanceConfig {
    pub fn new(dir: PathBuf) -> InstanceConfig {
        InstanceConfig { dir, first_member: FIRST_MEMBER_WAIT, grace: LAST_LEAVE_GRACE }
    }
}

#[derive(Debug, Error)]
pub enum InstanceError {
    /// Another instance holds the project's lock: it serves the project.
    #[error("another instance serves {}", .0.display())]
    Held(PathBuf),
    #[error(transparent)]
    Shared(#[from] SharedError),
    #[error("the session did not start: {0}")]
    Session(#[from] SessionError),
    #[error("{what}: {source}")]
    Io { what: String, source: std::io::Error },
}

/// Why an instance stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    /// No member joined within its first wait.
    NoMember,
    /// Its last member left and none joined within the grace.
    LastLeft,
    /// It was asked to (SIGTERM, SIGINT, the caller's stop).
    Asked,
}

struct Member {
    name: String,
    holds: bool,
    joined_ms: i64,
}

#[derive(Default)]
struct Members {
    next: u64,
    by_id: BTreeMap<String, Member>,
    stopping: bool,
}

/// What the instance's routes share.
struct Shared {
    live: Arc<Live>,
    base_armed: bool,
    pid: u32,
    project: PathBuf,
    digest: String,
    started_ms: i64,
    members: Mutex<Members>,
    tally: tokio::sync::watch::Sender<Tally>,
}

/// The members as the stopper reads them: how many are there now, and how many ever joined. The
/// stopper looks only when it runs, and a member can join and leave between two looks (at a
/// machine's full width a joiner that leaves at once does): the count alone would read 0 both
/// times and miss it, the joins never go back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tally {
    now: usize,
    joined: u64,
}

fn lock(m: &Mutex<Members>) -> MutexGuard<'_, Members> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    /// The switch set from the base and the holds.
    fn settle(&self, m: &Members) -> bool {
        let armed = self.base_armed || m.by_id.values().any(|x| x.holds);
        self.live.gate.set(armed);
        armed
    }

    fn join(self: &Arc<Self>, name: String) -> Option<Held> {
        let mut m = lock(&self.members);
        if m.stopping {
            return None;
        }
        m.next += 1;
        let id = format!("m{}", m.next);
        m.by_id.insert(id.clone(), Member { name, holds: false, joined_ms: veredas_core::now_unix_ms() });
        self.tally.send_replace(Tally { now: m.by_id.len(), joined: m.next });
        Some(Held { shared: Arc::clone(self), id })
    }

    fn leave(&self, id: &str) {
        let mut m = lock(&self.members);
        if m.by_id.remove(id).is_some() {
            self.settle(&m);
            self.tally.send_replace(Tally { now: m.by_id.len(), joined: m.next });
        }
    }
}

/// A membership while its answer streams: dropped when the connection closes, which is leaving.
struct Held {
    shared: Arc<Shared>,
    id: String,
}

impl Drop for Held {
    fn drop(&mut self) {
        self.shared.leave(&self.id);
    }
}

fn instance_body(sh: &Shared) -> Json_ {
    let m = lock(&sh.members);
    json!({
        "pid": sh.pid,
        "portal_version": PORTAL_VERSION,
        "project_file": sh.project,
        "digest": sh.digest,
        "started_ms": sh.started_ms,
        "stopping": m.stopping,
        "writes_armed": sh.live.writes_armed(),
        "base_armed": sh.base_armed,
        "members": m.by_id.iter().map(|(id, x)| json!({ "id": id, "name": x.name, "holds_arm": x.holds, "joined_ms": x.joined_ms })).collect::<Vec<_>>(),
    })
}

async fn about(State(sh): State<Arc<Shared>>) -> Json<Json_> {
    Json(instance_body(&sh))
}

#[derive(Deserialize)]
struct JoinBody {
    name: String,
}

/// A membership: the first line names the member, then a beat every second for as long as the
/// connection stays; its end, the client's leaving or its process's, releases the member.
async fn join(State(sh): State<Arc<Shared>>, req: axum::extract::Request) -> Result<Response, ApiError> {
    let body: JoinBody = serve::read_body(req, "a member (its name)").await?;
    let held = sh.join(body.name.trim().to_string()).ok_or_else(|| serve::err(StatusCode::SERVICE_UNAVAILABLE, "the instance is stopping"))?;
    let first = format!("{}\n", json!({ "member": held.id }));
    let (tx, rx) = tokio::sync::mpsc::channel::<axum::body::Bytes>(4);
    let _ = tx.try_send(axum::body::Bytes::from(first));
    tokio::spawn(async move {
        let mut beat = tokio::time::interval(HEARTBEAT);
        beat.tick().await;
        loop {
            beat.tick().await;
            if tx.send(axum::body::Bytes::from_static(b"{}\n")).await.is_err() {
                break;
            }
        }
    });
    let stream = tokio_stream::wrappers::ReceiverStream::new(rx).map(move |b| {
        // The membership lives as long as its stream: the connection's end drops both.
        let _member = &held;
        Ok::<_, Infallible>(b)
    });
    Ok(([(axum::http::header::CONTENT_TYPE, "application/x-ndjson")], axum::body::Body::from_stream(stream)).into_response())
}

#[derive(Deserialize)]
struct ArmBody {
    member: String,
    armed: bool,
}

/// A member's hold placed or released; the switch now, before, and who holds it.
async fn arming(State(sh): State<Arc<Shared>>, req: axum::extract::Request) -> Result<Json<Json_>, ApiError> {
    let body: ArmBody = serve::read_body(req, "an arming hold (member, armed)").await?;
    let mut m = lock(&sh.members);
    let was_armed = sh.live.writes_armed();
    let member = m
        .by_id
        .get_mut(&body.member)
        .ok_or_else(|| serve::err(StatusCode::NOT_FOUND, format!("no member `{}` here: it left, or never joined", body.member)))?;
    member.holds = body.armed;
    let armed = sh.settle(&m);
    let held_by: Vec<&str> = m.by_id.values().filter(|x| x.holds).map(|x| x.name.as_str()).collect();
    Ok(Json(json!({ "armed": armed, "was_armed": was_armed, "held_by": held_by })))
}

/// Everything the instance serves, behind its guard: the session's interface ([`serve::router`]),
/// the read-only SQL route ([`serve::sql_router`]), and the instance's own state, memberships
/// and holds.
fn router(sh: Arc<Shared>, guard: Guard) -> Router {
    let own = Router::new()
        .route("/api/instance", get(about))
        .route("/api/members", post(join))
        .route("/api/arming", post(arming))
        .with_state(Arc::clone(&sh));
    serve::guarded(serve::router(Arc::clone(&sh.live)).merge(serve::sql_router(Arc::clone(&sh.live))).merge(own), guard)
}

/// A fresh token: 32 bytes of the system's randomness in hexadecimal.
fn fresh_token() -> Result<String, InstanceError> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| InstanceError::Io { what: "draw the token".into(), source: std::io::Error::other(e.to_string()) })?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Run `project`'s shared instance until it stops, `stop` resolving being asked to stop. Blocks.
pub fn run(project: &Path, cfg: &InstanceConfig, stop: impl std::future::Future<Output = ()> + Send + 'static) -> Result<Stopped, InstanceError> {
    let (canonical, loaded, digest) = shared::read_project(project)?;
    shared::ensure_dir(&cfg.dir)?;
    let place = Place::new(&cfg.dir, &canonical);
    let io = |what: &str, source| InstanceError::Io { what: format!("{what} {}", place.lock_file().display()), source };
    // The lock before anything starts: a second instance never polls the plant.
    let lock_file = {
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(place.lock_file()).map_err(|e| io("open", e))?
    };
    match lock_file.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => return Err(InstanceError::Held(canonical)),
        Err(std::fs::TryLockError::Error(e)) => return Err(io("lock", e)),
    }
    let token = fresh_token()?;
    let session = Session::start(loaded.session_config(chrono::Local::now().naive_local()))?;
    let base_armed = loaded.writes_armed();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| InstanceError::Io { what: "start the runtime".into(), source: e })?;
    let listener = runtime
        .block_on(tokio::net::TcpListener::bind(("127.0.0.1", 0)))
        .map_err(|e| InstanceError::Io { what: "bind the loopback".into(), source: e })?;
    let address = listener.local_addr().map_err(|e| InstanceError::Io { what: "read the bound address".into(), source: e })?;
    let started_ms = veredas_core::now_unix_ms();
    let (tally, tally_rx) = tokio::sync::watch::channel(Tally::default());
    let sh = Arc::new(Shared {
        live: session.live(),
        base_armed,
        pid: std::process::id(),
        project: canonical.clone(),
        digest: digest.clone(),
        started_ms,
        members: Mutex::new(Members::default()),
        tally,
    });
    sh.settle(&lock(&sh.members));
    let app = router(Arc::clone(&sh), Guard::loopback(token.clone(), address.port()));
    runtime.spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let rendezvous = Rendezvous {
        format: shared::FORMAT.into(),
        format_version: shared::VERSION,
        pid: std::process::id(),
        address: address.to_string(),
        token,
        project_file: canonical.clone(),
        digest,
        portal_version: PORTAL_VERSION.into(),
        started_ms,
    };
    shared::write_rendezvous(&place, &rendezvous)?;
    println!("serving {} on {address}, pid {}", canonical.display(), std::process::id());

    let (first, grace) = (cfg.first_member, cfg.grace);
    let decide = Arc::clone(&sh);
    let why = runtime.block_on(async move {
        let members = until_stop(tally_rx, first, grace, || stopping_if_empty(&decide));
        tokio::select! {
            why = members => why,
            _ = stop => {
                lock(&decide.members).stopping = true;
                Stopped::Asked
            }
        }
    });
    // The rendezvous first, so no user finds a stopping instance; then the server and its
    // connections; then the session; the lock last, with the process.
    if shared::read_rendezvous(&place.rendezvous_file()).ok().flatten().is_some_and(|r| r.pid == std::process::id()) {
        let _ = std::fs::remove_file(place.rendezvous_file());
    }
    runtime.shutdown_timeout(Duration::from_secs(1));
    for (id, r) in session.stop() {
        if let Err(e) = r {
            eprintln!("{id}: {e}");
        }
    }
    println!("stopped: {why:?}");
    drop(lock_file);
    Ok(why)
}

/// When the instance stops for its members: none joined within `first` of its start
/// ([`Stopped::NoMember`]), or its last member left and none joined within `grace` of that
/// ([`Stopped::LastLeft`]), `decide` taking the decision under the members' lock (false while one
/// is there after all). Judged on the tally's joins, so a member that joined and left between two
/// looks counts: it ends the first wait, and it starts the grace again from its leaving.
async fn until_stop(mut tally: tokio::sync::watch::Receiver<Tally>, first: Duration, grace: Duration, decide: impl Fn() -> bool) -> Stopped {
    if tokio::time::timeout(first, tally.wait_for(|t| t.joined > 0)).await.is_err() && decide() {
        return Stopped::NoMember;
    }
    loop {
        // The joins up to the moment none is there: any after it is a member within the grace.
        let Ok(empty) = tally.wait_for(|t| t.now == 0).await.map(|t| *t) else {
            return Stopped::Asked;
        };
        if tokio::time::timeout(grace, tally.wait_for(|t| t.joined > empty.joined)).await.is_err() && decide() {
            return Stopped::LastLeft;
        }
    }
}

/// The instance takes no member from now on, if it has none: the decision to stop, taken under
/// the members' lock so no join slips in after it.
fn stopping_if_empty(sh: &Shared) -> bool {
    let mut m = lock(&sh.members);
    if m.by_id.is_empty() {
        m.stopping = true;
    }
    m.stopping
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
    }

    /// A member that joined and left before the stopper first looked ends the first wait: the
    /// instance stops a grace after it, not at the end of the first wait.
    #[test]
    fn a_member_that_came_and_went_unseen_ends_the_first_wait() {
        let (tx, rx) = tokio::sync::watch::channel(Tally::default());
        tx.send_replace(Tally { now: 1, joined: 1 });
        tx.send_replace(Tally { now: 0, joined: 1 });
        let started = Instant::now();
        let why = rt().block_on(until_stop(rx, Duration::from_secs(5), Duration::from_millis(200), || true));
        assert_eq!(why, Stopped::LastLeft);
        assert!(started.elapsed() >= Duration::from_millis(200) && started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
    }

    /// A member that joined and left within the grace, unseen, starts the grace again from its
    /// leaving: none joined within the grace, counted from the last leaving.
    #[test]
    fn a_member_that_came_and_went_within_the_grace_starts_it_again() {
        let (tx, rx) = tokio::sync::watch::channel(Tally { now: 0, joined: 1 });
        let started = Instant::now();
        let why = rt().block_on(async move {
            let stopper = until_stop(rx, Duration::from_secs(5), Duration::from_millis(400), || true);
            let visitor = async move {
                tokio::time::sleep(Duration::from_millis(250)).await;
                tx.send_replace(Tally { now: 1, joined: 2 });
                tx.send_replace(Tally { now: 0, joined: 2 });
                // The sender kept until the stopper is done.
                tokio::time::sleep(Duration::from_secs(5)).await;
            };
            tokio::select! { why = stopper => why, _ = visitor => Stopped::Asked }
        });
        assert_eq!(why, Stopped::LastLeft);
        // 250 ms, then a whole grace of 400 ms from the second leaving.
        assert!(started.elapsed() >= Duration::from_millis(640) && started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
    }

    /// No member at all: the first wait ends it. One still there when a wait ends (the decision
    /// false): it waits on.
    #[test]
    fn no_member_ends_the_first_wait_and_one_still_there_keeps_it() {
        let (_tx, rx) = tokio::sync::watch::channel(Tally::default());
        let started = Instant::now();
        assert_eq!(rt().block_on(until_stop(rx, Duration::from_millis(200), Duration::from_secs(5), || true)), Stopped::NoMember);
        assert!(started.elapsed() >= Duration::from_millis(200));
        let (tx, rx) = tokio::sync::watch::channel(Tally::default());
        let decided = std::sync::atomic::AtomicUsize::new(0);
        let why = rt().block_on(async {
            let stopper = until_stop(rx, Duration::from_millis(100), Duration::from_millis(100), || decided.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0);
            let later = async {
                tokio::time::sleep(Duration::from_millis(300)).await;
                tx.send_replace(Tally { now: 1, joined: 1 });
                tx.send_replace(Tally { now: 0, joined: 1 });
                tokio::time::sleep(Duration::from_secs(5)).await;
            };
            tokio::select! { why = stopper => why, _ = later => Stopped::Asked }
        });
        // The first decision found one there; the member that came after ended in a grace.
        assert_eq!(why, Stopped::LastLeft);
    }
}


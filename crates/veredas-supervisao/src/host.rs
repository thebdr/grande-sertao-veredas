//! The host: each session of a supervisão file is its project's shared portal instance, joined as
//! the member `supervisao` (C-049, portal's C-099), and the sessions are served side by side on one
//! address, each under `/s/<name>/` with the instance's session interface passed through at
//! `/s/<name>/portal/` (portal's C-105). No session, store or engine runs in the host's process.
//! Supervisão holds no write path: the page posts to the instance's routes, through its one switch,
//! which the host never arms.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::rejection::{BytesRejection, FailedToBufferBody};
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{any, get};
use serde::Deserialize;
use serde_json::json;
use thiserror::Error;
use tokio_stream::{Stream, StreamExt};
use veredas_core::now_unix_ms;
use veredas_portal::peer::{PeerClient, PeerError, PeerForward, PeerInstance};
use veredas_portal::shared::{self, Joined};

use crate::binding::Binding;
use crate::config::HostConfig;
use crate::feed::Feed;
use crate::{panel, web};

#[derive(Debug, Error)]
pub enum HostError {
    #[error("the host's runtime did not start: {0}")]
    Runtime(std::io::Error),
    #[error("cannot bind {addr}: {source}")]
    Bind { addr: SocketAddr, source: std::io::Error },
    #[error("session `{name}`: its project's instance: {reason}")]
    Session { name: String, reason: String },
}

/// The name the host joins every instance as (portal's C-099): how the instance lists it among its
/// members and records its writes.
pub const MEMBER: &str = "supervisao";

/// One session as the host serves it: its instance's client, its binding and its feed.
pub struct SessionApp {
    pub name: String,
    pub client: PeerClient,
    pub binding: Arc<Binding>,
    pub feed: Feed,
}

/// A running host.
pub struct Host {
    addr: SocketAddr,
    runtime: Option<tokio::runtime::Runtime>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
    server: Option<tokio::task::JoinHandle<()>>,
    /// Each session's instance as joined, its membership held for the host's life.
    joined: Vec<(String, Joined)>,
    /// Each session's feed snapshot, by name, as the routes read it.
    snapshots: Vec<(String, Arc<std::sync::RwLock<crate::feed::Snapshot>>)>,
    /// Each session's name and title, in the file's order, as the ready line lists them.
    listed: Vec<(String, String)>,
}

/// The format a program reads to learn where the host serves (`--ready json`, C-057), and the
/// version this host writes: a reader refuses a format or a version it does not know.
pub const READY_FORMAT: &str = "veredas-supervisao-ready";
pub const READY_VERSION: u32 = 1;

/// The ready line's object, its keys in this order.
#[derive(serde::Serialize)]
struct Ready<'a> {
    format: &'static str,
    version: u32,
    address: String,
    sessions: Vec<ReadySession<'a>>,
}

#[derive(serde::Serialize)]
struct ReadySession<'a> {
    name: &'a str,
    title: &'a str,
    path: String,
}

/// The ready line for a host serving `addr` with these sessions (name and title, in the file's
/// order): one JSON object on one line, no line break of its own (`docs/supervisao-plan.md`, "The
/// ready line for a program"). A title's line break, quote, control character or Unicode line
/// separator is escaped, so the line stays one.
pub fn ready_line(addr: SocketAddr, sessions: &[(String, String)]) -> String {
    let ready = Ready {
        format: READY_FORMAT,
        version: READY_VERSION,
        address: format!("http://{addr}/"),
        sessions: sessions.iter().map(|(name, title)| ReadySession { name, title, path: format!("/s/{name}/") }).collect(),
    };
    // A struct of strings and a number: serde_json writes it whatever they hold. It escapes `"`, `\`
    // and U+0000 to U+001F alone; the other control characters (DEL and the C1 controls, U+007F to
    // U+009F) and Unicode's line and paragraph separators, which a reader splitting at Unicode's line
    // boundaries would cut at, are escaped too (they stand only inside a string here), so the line
    // holds no control character and is one line however a reader splits it.
    let text = serde_json::to_string(&ready).unwrap_or_default();
    let mut line = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{7f}'..='\u{9f}' | '\u{2028}' | '\u{2029}' => line.push_str(&format!("\\u{:04x}", c as u32)),
            c => line.push(c),
        }
    }
    line
}

impl Host {
    /// Bind the address, join every session's instance in the file's order (the one running for
    /// its project, or one started with portal's executable), start their feeds, and serve. An
    /// instance that cannot be joined (another release's, one running the project as it was before
    /// an edit, one that could not start) leaves those joined before it, and nothing is served.
    pub fn start(cfg: HostConfig) -> Result<Host, HostError> {
        let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(HostError::Runtime)?;
        let listener = runtime.block_on(tokio::net::TcpListener::bind(cfg.bind)).map_err(|source| HostError::Bind { addr: cfg.bind, source })?;
        let addr = listener.local_addr().map_err(|source| HostError::Bind { addr: cfg.bind, source })?;
        let mut joined: Vec<(String, Joined)> = Vec::new();
        for s in &cfg.sessions {
            let mut opts = shared::OpenOptions::new(MEMBER);
            opts.dir = cfg.portal.instances.clone();
            match runtime.block_on(shared::open(&s.project_path, &cfg.portal.exe, &opts)) {
                Ok(j) => joined.push((s.name.clone(), j)),
                Err(e) => {
                    // Leaving: each membership closed as the runtime ends under it.
                    drop(joined);
                    drop(runtime);
                    return Err(HostError::Session { name: s.name.clone(), reason: e.to_string() });
                }
            }
        }
        let mut apps = Vec::new();
        let mut tasks = Vec::new();
        let mut snapshots = Vec::new();
        for ((name, j), spec) in joined.iter().zip(&cfg.sessions) {
            let binding = Arc::new(spec.binding.clone());
            let (feed, task) = {
                let _enter = runtime.enter();
                runtime.block_on(Feed::start(j.client.clone(), Arc::clone(&binding)))
            };
            tasks.push(task);
            snapshots.push((name.clone(), Arc::clone(&feed.snapshot)));
            apps.push(Arc::new(SessionApp { name: name.clone(), client: j.client.clone(), binding, feed }));
        }
        let app = router(apps);
        let server = runtime.spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let listed = cfg.sessions.iter().map(|s| (s.name.clone(), s.binding.title.clone())).collect();
        Ok(Host { addr, runtime: Some(runtime), tasks, server: Some(server), joined, snapshots, listed })
    }

    /// The address bound (a port of 0 resolved).
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// The ready line of this host: its address and its sessions, the address already answering.
    pub fn ready_line(&self) -> String {
        ready_line(self.addr, &self.listed)
    }

    /// A session's instance's client, with the host's token, for a shell (and a test) reading it.
    pub fn client(&self, name: &str) -> Option<&PeerClient> {
        self.joined.iter().find(|(n, _)| n == name).map(|(_, j)| &j.client)
    }

    /// A session's instance as it answered when the host joined it, and whether the host started it.
    pub fn instance(&self, name: &str) -> Option<(&PeerInstance, bool)> {
        self.joined.iter().find(|(n, _)| n == name).map(|(_, j)| (&j.instance, j.started_here))
    }

    /// What a session's feed holds now (its objects and status, as its routes read them), for a
    /// program (and a test) holding the host.
    pub fn snapshot(&self, name: &str) -> Option<crate::feed::Snapshot> {
        self.snapshots.iter().find(|(n, _)| n == name).and_then(|(_, s)| s.read().ok().map(|s| s.clone()))
    }

    /// Stop serving and leave every instance: an instance whose last member the host was stops on
    /// its own after its grace (portal's C-099). Returns, by session in the file's order, each
    /// source its instance reads as ended in error (its health `failed`, with its reason), as the
    /// instance answers one last read of its state, each within [`STOP_READ`]; an instance that
    /// does not answer says none.
    pub fn stop(mut self) -> Vec<(String, Vec<(String, String)>)> {
        let failed = match &self.runtime {
            Some(rt) => {
                let reads = self.joined.iter().map(|(name, j)| {
                    let client = j.client.clone().with_timeout(STOP_READ);
                    let name = name.clone();
                    async move {
                        let failed = match client.snapshot().await {
                            Ok(s) => crate::feed::health_of(&s).into_iter().filter(|(_, h)| h.state == "failed").map(|(id, h)| (id, h.detail.unwrap_or_default())).collect(),
                            Err(_) => Vec::new(),
                        };
                        (name, failed)
                    }
                });
                // All at once, each on the runtime, read in the file's order.
                let handles: Vec<_> = reads.map(|f| rt.spawn(f)).collect();
                rt.block_on(async {
                    let mut out = Vec::new();
                    for h in handles {
                        if let Ok(v) = h.await {
                            out.push(v);
                        }
                    }
                    out
                })
            }
            None => Vec::new(),
        };
        self.halt();
        failed
    }

    fn halt(&mut self) {
        for t in self.tasks.drain(..) {
            t.abort();
        }
        if let Some(s) = self.server.take() {
            s.abort();
        }
        // Open streams (the page's feed, a stream passed through) never end on their own: the
        // runtime is shut down under them, its tasks dropped where they wait, and each membership's
        // connection with them, which is leaving.
        self.joined.clear();
        drop(self.runtime.take());
    }
}

/// How long the stop waits for an instance's last read of its state.
pub const STOP_READ: Duration = Duration::from_secs(2);

impl Drop for Host {
    fn drop(&mut self) {
        self.halt();
    }
}

fn not_found(what: String) -> Response {
    (StatusCode::NOT_FOUND, Json(json!({ "error": what }))).into_response()
}

fn text(content_type: &'static str, body: &'static str) -> Response {
    ([(header::CONTENT_TYPE, content_type), (header::CACHE_CONTROL, "no-cache")], body).into_response()
}

/// The page's content policy (Q23): the browser loads and runs the page's own files alone. Its
/// bundle the one script (no inline script, no handler written in markup), its own sheet (and a
/// `style` attribute, in which Inkscape writes a drawing's paint), pictures its own or embedded
/// (`data:`), connections to its own address (the feed, the reads, a write) and fonts its own;
/// nothing else of any kind (a frame, an object, a worker, a manifest), no base address moved, a
/// form sent nowhere but here; and no page anywhere may show it inside a frame (the architect's
/// ruling of 2026-11-15: a site open in the same browser cannot lay the page under its own clicks).
/// A page meant to frame supervisão's would have to be named here.
pub const PAGE_POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; style-src-attr 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; font-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

/// The drawing's own route's policy (Q23): opened alone, the drawing is a document that runs
/// nothing and loads nothing but its embedded pictures, sandboxed (an origin of its own, no script),
/// framed by no page either (the page reads the drawing's text, never frames it).
pub const DRAWING_POLICY: &str = "default-src 'none'; style-src-attr 'unsafe-inline'; img-src data:; sandbox; frame-ancestors 'none'";

async fn index() -> Response {
    let mut r = text("text/html; charset=utf-8", web::INDEX_HTML);
    r.headers_mut().insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(PAGE_POLICY));
    r
}

/// Every answer the host gives (portal's nested ones too), its type to be believed: no browser
/// sniffs another (`nosniff`), whatever its status.
pub async fn nosniff(mut r: Response) -> Response {
    r.headers_mut().insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    r
}

/// The instance's session interface passed through under `/s/<name>/portal/`, by method and path
/// (C-049): what the page reads and writes. Everything else there, the instance's own routes among
/// them (its SQL, its state, its members, its arming), is answered 404 by the host and never passed.
pub const PASSED: [(&str, &str); 11] = [
    ("GET", "/events"),
    ("GET", "/api/session"),
    ("GET", "/api/series"),
    ("GET", "/api/series/data"),
    ("GET", "/api/tables"),
    ("GET", "/api/table/data"),
    ("GET", "/api/opc/read"),
    ("GET", "/api/log/lines"),
    ("GET", "/api/log/events"),
    ("POST", "/api/opc/write"),
    ("POST", "/api/channels/send"),
];

/// The request's headers passed with it, those a reader needs: every other is the host's own (an
/// `Origin`, which the instance refuses, portal's C-101; a cookie; the host's address), and the
/// token is the client's.
pub const PASSED_HEADERS: [&str; 4] = ["accept", "content-type", "cache-control", "last-event-id"];

/// How long the pass-through waits for the instance's answer to begin (its head): past what a
/// passed route may take, a write's above all, which the instance answers once the plant confirms
/// it or core's OPC client gives its call up (core's `CALL_TIMEOUT`, 10 s), queued behind one
/// call of the same link at most; so the instance's own answer (a write not confirmed, 504) comes
/// through as it gave it, never the host's 502 in its place. A stream's body is the client's to
/// bound piece by piece, not this.
pub const PASS_WAIT: Duration = Duration::from_secs(30);

/// The largest body the pass-through takes in: four times portal's own limit (a write's or a
/// send's, 64 KiB), so every body the instance may judge reaches it and its own answer comes back,
/// its 413 among them, and a body the instance would not read is never sent (an instance that
/// answers before it reads, a switch off, closes on the rest). One over it is the host's 413, in
/// portal's error form, naming the session; never the framework's plain text.
pub const PASS_BODY: usize = 256 * 1024;

/// Pass one request through to the session's instance as it came (portal's C-105): its method, its
/// path and query under `/portal`, the headers a reader needs, its body; the answer handed back as
/// it came, a stream as a stream. An instance whose answer has not begun within [`PASS_WAIT`], or
/// does not answer, is a 502 naming the session; a body over [`PASS_BODY`] a 413 naming it.
async fn pass(State(app): State<Arc<SessionApp>>, method: Method, uri: Uri, headers: HeaderMap, body: Result<Bytes, BytesRejection>) -> Response {
    let path = uri.path().strip_prefix("/portal").unwrap_or_default();
    if !PASSED.iter().any(|(m, p)| *m == method.as_str() && *p == path) {
        // A path passed with another method: the methods it takes, as a router answers.
        let allowed: Vec<&str> = PASSED.iter().filter(|(_, p)| *p == path).map(|(m, _)| *m).collect();
        if !allowed.is_empty() {
            let allow = HeaderValue::from_str(&allowed.join(",")).unwrap_or(HeaderValue::from_static("GET"));
            return (StatusCode::METHOD_NOT_ALLOWED, [(header::ALLOW, allow)]).into_response();
        }
        return not_found(format!("nothing is served at /s/{}{}", app.name, uri.path()));
    }
    let body = match body {
        Ok(body) => body,
        Err(BytesRejection::FailedToBufferBody(FailedToBufferBody::LengthLimitError(_))) => {
            let said = format!("session `{}`: a body over {PASS_BODY} bytes is not passed to its instance", app.name);
            return (StatusCode::PAYLOAD_TOO_LARGE, Json(json!({ "error": said }))).into_response();
        }
        Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": format!("session `{}`: the request's body was not read: {e}", app.name) }))).into_response(),
    };
    let path_and_query = match uri.query() {
        Some(q) => format!("{path}?{q}"),
        None => path.to_string(),
    };
    let passed: Vec<(String, String)> = headers
        .iter()
        .filter(|(n, _)| PASSED_HEADERS.contains(&n.as_str()))
        .filter_map(|(n, v)| v.to_str().ok().map(|v| (n.as_str().to_string(), v.to_string())))
        .collect();
    match app.client.clone().with_timeout(PASS_WAIT).forward(method.as_str(), &path_and_query, &passed, &body).await {
        Ok(answer) => streamed(answer),
        Err(e) => (StatusCode::BAD_GATEWAY, Json(json!({ "error": format!("session `{}`: its instance did not answer: {e}", app.name) }))).into_response(),
    }
}

/// An instance's answer as the host's: its status and headers, its body piece by piece as it comes,
/// read by a task that ends when the body ends, fails, or the reader leaves.
fn streamed(mut answer: PeerForward) -> Response {
    let status = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::BAD_GATEWAY);
    let mut out = HeaderMap::new();
    for (n, v) in &answer.headers {
        if let (Ok(n), Ok(v)) = (HeaderName::from_bytes(n.as_bytes()), HeaderValue::from_str(v)) {
            out.append(n, v);
        }
    }
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Vec<u8>, PeerError>>(16);
    tokio::spawn(async move {
        loop {
            tokio::select! {
                piece = answer.next_piece() => match piece {
                    Ok(Some(p)) => if tx.send(Ok(p)).await.is_err() { return },
                    Ok(None) => return,
                    Err(e) => { let _ = tx.send(Err(e)).await; return }
                },
                _ = tx.closed() => return,
            }
        }
    });
    let mut r = Response::new(Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(rx)));
    *r.status_mut() = status;
    *r.headers_mut() = out;
    r
}

/// Everything the host serves: the page and its bundle, the sessions' list, and per session its
/// binding, layout, object feed, dashboards and the pass-through to its instance.
pub fn router(apps: Vec<Arc<SessionApp>>) -> Router {
    let list: Arc<Vec<serde_json::Value>> = Arc::new(
        apps.iter().map(|a| json!({ "name": a.name, "title": a.binding.title, "path": format!("/s/{}/", a.name) })).collect(),
    );
    let mut r = Router::new()
        .route("/", get(index))
        .route("/assets/app.js", get(|| async { text("text/javascript; charset=utf-8", web::APP_JS) }))
        .route("/assets/app.css", get(|| async { text("text/css; charset=utf-8", web::APP_CSS) }))
        .route("/api/sessions", get(move || {
            let list = Arc::clone(&list);
            async move { Json(json!({ "sessions": *list })) }
        }));
    for app in apps {
        let base = format!("/s/{}", app.name);
        let session = Router::new()
            .route("/binding", get(binding))
            .route("/layout.svg", get(layout))
            .route("/objects", get(objects))
            .route("/objects.json", get(objects_json))
            .route("/dashboard/{index}", get(dashboard))
            .route("/portal/{*rest}", any(pass).layer(DefaultBodyLimit::max(PASS_BODY)))
            .with_state(Arc::clone(&app));
        r = r.route(&base, get(index)).route(&format!("{base}/"), get(index)).nest(&base, session);
    }
    r.fallback(|uri: axum::http::Uri| async move { not_found(format!("nothing is served at {}", uri.path())) }).layer(axum::middleware::map_response(nosniff))
}

async fn binding(State(app): State<Arc<SessionApp>>) -> Json<serde_json::Value> {
    let mut v = app.binding.page_view();
    v["name"] = json!(app.name);
    Json(v)
}

async fn layout(State(app): State<Arc<SessionApp>>) -> Response {
    match &app.binding.layout {
        Some(l) => ([(header::CONTENT_TYPE, "image/svg+xml"), (header::CACHE_CONTROL, "no-cache"), (header::CONTENT_SECURITY_POLICY, DRAWING_POLICY)], l.text.clone()).into_response(),
        None => not_found(format!("session `{}` has no layout", app.name)),
    }
}

async fn objects_json(State(app): State<Arc<SessionApp>>) -> Json<serde_json::Value> {
    Json(app.feed.snapshot.read().map(|s| s.to_json()).unwrap_or_default())
}

/// The object feed as a stream: a `snapshot` on connect, then `objects` (what changed) and
/// `session` (the status) events; a client that lags gets a fresh `snapshot`.
async fn objects(State(app): State<Arc<SessionApp>>) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = app.feed.events.subscribe();
    let snapshot = Arc::clone(&app.feed.snapshot);
    let events = crate::feed::stream(rx, move || snapshot.read().map(|s| s.to_json().to_string()).unwrap_or_default());
    Sse::new(events.map(|(name, data)| Ok(Event::default().event(name).data(data)))).keep_alive(KeepAlive::new().interval(Duration::from_secs(5)))
}

#[derive(Deserialize)]
struct DashboardParams {
    to: Option<i64>,
}

async fn dashboard(State(app): State<Arc<SessionApp>>, UrlPath(index): UrlPath<String>, Query(p): Query<DashboardParams>) -> Response {
    let Ok(i) = index.parse::<usize>() else {
        return not_found(format!("`{index}` is no dashboard of session `{}`", app.name));
    };
    if i >= app.binding.dashboards.len() {
        return not_found(format!("session `{}` has no dashboard {i}", app.name));
    }
    // The window ends at the instance's store's now unless the caller names it.
    let to = match p.to {
        Some(to) => to,
        None => match app.client.snapshot().await {
            Ok(s) => s.store_now_ms,
            Err(e) => return (StatusCode::BAD_GATEWAY, Json(json!({ "error": format!("session `{}`: its instance did not answer: {e}", app.name) }))).into_response(),
        },
    };
    let snap = app.feed.snapshot.read().map(|s| s.clone()).unwrap_or_default();
    match panel::dashboard(&app.client, &app.binding, &snap, i, to, now_unix_ms()).await {
        Some(v) => Json(v).into_response(),
        None => not_found(format!("session `{}` has no dashboard {i}", app.name)),
    }
}

//! Session control and health (C-254): the session pane's object. It starts the project's shared
//! portal instance or joins the one that runs, through the window's one membership (`link`), leaves
//! it, and watches it as a page: every second while joined, the instance (`/api/instance`) and its
//! session (`/api/session`); not joined, whether an instance of the project runs, asked through its
//! rendezvous without joining.

use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use serde_json::{Value, json};
use veredas_portal::peer::{PeerInstance, PeerSnapshot};
use veredas_portal::shared::SharedError;

use super::link::{self, Gone, MEMBER};
use crate::session::{age, moment, plant_time, size};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, phase)]
        #[qproperty(QString, status)]
        #[qproperty(QString, note)]
        #[qproperty(QString, project)]
        #[qproperty(bool, earlier)]
        #[qproperty(bool, started_here, cxx_name = "startedHere")]
        #[qproperty(bool, alone)]
        #[qproperty(QString, instance)]
        #[qproperty(QString, members_json, cxx_name = "membersJson")]
        #[qproperty(QString, writes)]
        #[qproperty(QString, session)]
        #[qproperty(QString, sources_json, cxx_name = "sourcesJson")]
        #[qproperty(QString, counters_json, cxx_name = "countersJson")]
        #[qproperty(i32, refreshed)]
        type PortalSession = super::PortalSessionRust;

        /// Watch the project in `folder` (its TOML file stamped `veredas-project` at the folder's
        /// root): whether an instance of it runs, and, joined, the instance and its session.
        #[qinvokable]
        fn watch(self: Pin<&mut PortalSession>, folder: &QString) -> bool;
        /// Start the project's instance, or join the one that runs.
        #[qinvokable]
        fn join(self: Pin<&mut PortalSession>);
        /// Join the instance that runs an earlier version of the project's files, as it runs.
        #[qinvokable]
        #[cxx_name = "joinAsItRuns"]
        fn join_as_it_runs(self: Pin<&mut PortalSession>);
        /// Wait until the instance running an earlier version ends, then start one from the files.
        #[qinvokable]
        #[cxx_name = "waitUntilItEnds"]
        fn wait_until_it_ends(self: Pin<&mut PortalSession>);
        /// Leave the instance (or stop waiting): every reading through the membership ends.
        #[qinvokable]
        fn leave(self: Pin<&mut PortalSession>);
        /// Joined alone to an instance running an earlier version: leave it, wait until it ends,
        /// and start one from the saved files.
        #[qinvokable]
        fn restart(self: Pin<&mut PortalSession>);
    }

    impl cxx_qt::Threading for PortalSession {}
}

pub struct PortalSessionRust {
    /// The project file watched, once a folder is.
    file: Option<PathBuf>,
    /// What the last look found running when not joined: the instance, and whether it runs an
    /// earlier version of the files.
    seen: Option<(PeerInstance, bool)>,
    /// Each action's number: a wait started by one action stops when another is taken.
    intent: Arc<AtomicU64>,
    phase: QString,
    status: QString,
    note: QString,
    project: QString,
    earlier: bool,
    started_here: bool,
    alone: bool,
    instance: QString,
    members_json: QString,
    writes: QString,
    session: QString,
    sources_json: QString,
    counters_json: QString,
    refreshed: i32,
}

impl Default for PortalSessionRust {
    fn default() -> PortalSessionRust {
        PortalSessionRust {
            file: None,
            seen: None,
            intent: Arc::default(),
            phase: qs("none"),
            status: qs("no project open"),
            note: QString::default(),
            project: QString::default(),
            earlier: false,
            started_here: false,
            alone: false,
            instance: QString::default(),
            members_json: qs("[]"),
            writes: QString::default(),
            session: QString::default(),
            sources_json: qs("[]"),
            counters_json: qs("[]"),
            refreshed: 0,
        }
    }
}

fn qs(s: &str) -> QString {
    QString::from(s)
}

/// A JSON number or a word for none.
fn number(v: Option<&Value>) -> String {
    match v {
        Some(Value::Number(n)) => n.to_string(),
        _ => "—".to_string(),
    }
}

/// A JSON text, or `none`.
fn text(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).map_or_else(|| "none".to_string(), str::to_string)
}

/// The instance's members as rows: name, when it joined (UTC), whether it holds the switch armed.
fn members_json(i: &PeerInstance) -> String {
    Value::from(i.members.iter().map(|m| json!([m.name, moment(m.joined_ms), m.holds_arm])).collect::<Vec<_>>()).to_string()
}

fn instance_line(i: &PeerInstance) -> String {
    format!("process {}, portal {}, since {}", i.pid, i.portal_version, moment(i.started_ms))
}

fn writes_line(i: &PeerInstance) -> String {
    if i.writes_armed { "writes armed" } else { "writes disarmed" }.to_string()
}

/// Each source of the session with its health as portal serves it (`/api/session`'s `health`,
/// read from the snapshot as served until portal's client types it): its id (`source`), name,
/// kind, state (`health`), the state's detail, count, last arrival as an age on portal's clock, last stamp on the plant's
/// clock, whether its history is read.
fn sources_json(s: &PeerSnapshot) -> String {
    let health = s.as_served.get("health");
    let rows: Vec<Value> = s
        .sources
        .iter()
        .map(|src| {
            let h = health.and_then(|h| h.get(&src.id));
            let field = |k: &str| h.and_then(|h| h.get(k));
            let last_arrival = field("last_arrival_ms").and_then(Value::as_i64);
            json!({
                "source": src.id,
                "name": src.display_name,
                "kind": src.kind,
                "health": field("state").and_then(Value::as_str).unwrap_or("—"),
                "detail": field("detail").and_then(Value::as_str).unwrap_or(""),
                "count": number(field("count")),
                "arrival": last_arrival.map_or_else(|| "—".to_string(), |a| age(a, s.arrival_now_ms)),
                "stamp": field("last_ts").and_then(Value::as_i64).map(plant_time).unwrap_or_default(),
                "history": match field("history_read").and_then(Value::as_bool) {
                    Some(true) => "read",
                    Some(false) => "reading",
                    None => "—",
                },
            })
        })
        .collect();
    Value::from(rows).to_string()
}

/// The session's counters and the store's vitals as label and value, in a fixed order.
fn counters_json(s: &PeerSnapshot) -> String {
    let served = &s.as_served;
    let c = served.get("counters");
    let counter = |k: &str| number(c.and_then(|c| c.get(k)));
    let recording = match served.get("recording") {
        Some(Value::Object(r)) => format!(
            "{}, {} of {}{}",
            text(r.get("file")),
            r.get("written_bytes").and_then(Value::as_u64).map_or_else(|| "—".to_string(), size),
            r.get("limit_bytes").and_then(Value::as_u64).map_or_else(|| "—".to_string(), size),
            r.get("stopped_why").and_then(Value::as_str).map(|w| format!(", stopped: {w}")).unwrap_or_default()
        ),
        _ => "none".to_string(),
    };
    let rows = [
        ("Lines read", counter("lines")),
        ("Polls", counter("polls")),
        ("Messages", counter("messages")),
        ("Rows stored", counter("rows")),
        ("Values refused", counter("failures")),
        ("Store errors", counter("store_errors")),
        ("Live frames", counter("frames")),
        ("Pump passes", counter("passes")),
        ("Rows let go by the window", counter("evicted")),
        ("Fault copies", counter("fault_copies")),
        ("Last fault copy", text(c.and_then(|c| c.get("last_fault_copy")))),
        ("Last error", text(c.and_then(|c| c.get("last_error")))),
        ("Samples stored", number(served.get("samples"))),
        ("Store size", served.get("store_bytes").and_then(Value::as_u64).map_or_else(|| "—".to_string(), size)),
        ("Type conflicts", number(served.get("type_conflicts"))),
        ("Recording", recording),
    ];
    Value::from(rows.iter().map(|(l, v)| json!([l, v])).collect::<Vec<_>>()).to_string()
}

/// What one look at a joined instance read: the session and the instance, or why not.
struct Tick {
    snapshot: Result<PeerSnapshot, String>,
    instance: Result<PeerInstance, String>,
}

impl qobject::PortalSession {
    fn project_text(&self) -> String {
        self.file.as_deref().map(|p| p.display().to_string()).unwrap_or_default()
    }

    /// The phase and its line, from what the last look found when nothing is under way.
    fn settle(mut self: Pin<&mut Self>) {
        let project = self.project_text();
        let (phase, status) = match &self.seen {
            None => ("none", format!("no portal instance of {project} runs")),
            Some((_, false)) => ("runs", format!("a portal instance of {project} runs")),
            Some((_, true)) => ("earlier", format!("a portal instance of {project} runs an earlier version of its files")),
        };
        let (instance, members, writes) = match &self.seen {
            Some((i, _)) => (instance_line(i), members_json(i), writes_line(i)),
            None => (String::new(), "[]".to_string(), String::new()),
        };
        self.as_mut().set_phase(qs(phase));
        self.as_mut().set_status(qs(&status));
        self.as_mut().set_earlier(false);
        self.as_mut().set_started_here(false);
        self.as_mut().set_alone(false);
        self.as_mut().set_instance(qs(&instance));
        self.as_mut().set_members_json(qs(&members));
        self.as_mut().set_writes(qs(&writes));
        self.as_mut().set_session(QString::default());
        self.as_mut().set_sources_json(qs("[]"));
        self.as_mut().set_counters_json(qs("[]"));
    }

    /// A phase under way (joining, waiting): its own line, the last look's instance kept shown.
    fn under_way(mut self: Pin<&mut Self>, phase: &str, status: String) {
        self.as_mut().set_phase(qs(phase));
        self.as_mut().set_status(qs(&status));
    }

    /// Not joined: what the last look found running for the project.
    fn seen(mut self: Pin<&mut Self>, seen: Option<(PeerInstance, bool)>) {
        self.as_mut().rust_mut().seen = seen;
        let phase = self.phase.to_string();
        // A look made while the membership was being taken, read after it: the membership stands
        // until it ends, which the watch says.
        if phase == "joined" && self.file.as_ref().is_some_and(|f| link::held().is_some_and(|l| &l.project == f)) {
            return;
        }
        if phase == "joining" || phase == "waiting" {
            // The instance shown is the one now running, the phase still under way.
            let (instance, members, writes) = match &self.seen {
                Some((i, _)) => (instance_line(i), members_json(i), writes_line(i)),
                None => (String::new(), "[]".to_string(), String::new()),
            };
            self.as_mut().set_instance(qs(&instance));
            self.as_mut().set_members_json(qs(&members));
            self.as_mut().set_writes(qs(&writes));
            return;
        }
        self.settle();
    }

    /// The window's membership taken (by this pane or the logs pane): what it joined.
    fn joined(mut self: Pin<&mut Self>, instance: PeerInstance, started_here: bool, earlier: bool) {
        self.as_mut().rust_mut().intent.fetch_add(1, Ordering::SeqCst);
        let status = format!("joined the portal instance of {} ({})", self.project_text(), if started_here { "started here" } else { "joined" });
        self.as_mut().set_note(QString::default());
        self.as_mut().set_phase(qs("joined"));
        self.as_mut().set_status(qs(&status));
        self.as_mut().set_started_here(started_here);
        self.as_mut().set_earlier(earlier);
        self.as_mut().apply_instance(&instance);
    }

    fn apply_instance(mut self: Pin<&mut Self>, i: &PeerInstance) {
        let alone = i.members.len() == 1 && i.members[0].name == MEMBER;
        self.as_mut().set_alone(alone);
        self.as_mut().set_instance(qs(&instance_line(i)));
        self.as_mut().set_members_json(qs(&members_json(i)));
        self.as_mut().set_writes(qs(&writes_line(i)));
    }

    /// One look at the joined instance: its state and its session's health, or why not.
    fn tick(mut self: Pin<&mut Self>, tick: Tick) {
        if self.phase.to_string() != "joined" {
            return;
        }
        let failed = tick.instance.is_err() || tick.snapshot.is_err();
        if !failed && self.note.to_string().starts_with("cannot read the ") {
            self.as_mut().set_note(QString::default());
        }
        match tick.instance {
            Ok(i) => self.as_mut().apply_instance(&i),
            Err(e) => self.as_mut().set_note(qs(&format!("cannot read the instance: {e}"))),
        }
        match tick.snapshot {
            Ok(s) => {
                let line = format!("session {}, {} since {}", s.session_name, if s.is_running { "running" } else { "stopped" }, moment(s.started_ms));
                self.as_mut().set_session(qs(&line));
                self.as_mut().set_sources_json(qs(&sources_json(&s)));
                self.as_mut().set_counters_json(qs(&counters_json(&s)));
            }
            Err(e) => self.as_mut().set_note(qs(&format!("cannot read the session: {e}"))),
        }
        let n = self.refreshed.wrapping_add(1);
        self.as_mut().set_refreshed(n);
    }

    /// The membership ended: left by a person, or the instance gone.
    fn gone(mut self: Pin<&mut Self>, why: Gone) {
        self.as_mut().set_earlier(false);
        self.as_mut().set_alone(false);
        self.as_mut().set_started_here(false);
        self.as_mut().set_session(QString::default());
        self.as_mut().set_sources_json(qs("[]"));
        self.as_mut().set_counters_json(qs("[]"));
        if self.phase.to_string() == "waiting" {
            return;
        }
        self.as_mut().set_note(qs(match why {
            Gone::Left => "left the portal instance",
            Gone::Ended => "the portal instance ended",
        }));
        // Whether the instance still runs (for other members) is the next look's to say, at once.
        let status = format!("looking for the portal instance of {}", self.project_text());
        self.as_mut().under_way("looking", status);
        self.as_mut().set_instance(QString::default());
        self.as_mut().set_members_json(qs("[]"));
        self.as_mut().set_writes(QString::default());
    }

    fn watch(mut self: Pin<&mut Self>, folder: &QString) -> bool {
        if self.file.is_some() {
            return true;
        }
        let file = match link::project_in(Path::new(&folder.to_string())) {
            Ok(f) => f,
            Err(why) => {
                self.as_mut().set_status(qs(&why));
                return false;
            }
        };
        let runtime = match link::runtime() {
            Ok(r) => r,
            Err(why) => {
                self.as_mut().set_status(qs(&why));
                return false;
            }
        };
        self.as_mut().set_project(qs(&file.display().to_string()));
        self.as_mut().rust_mut().file = Some(file.clone());
        self.as_mut().settle();
        runtime.spawn(watch(self.qt_thread(), file));
        true
    }

    /// Join with `as_it_runs` as portal's choice for an instance running an earlier version.
    fn start_join(mut self: Pin<&mut Self>, as_it_runs: bool) {
        let phase = self.phase.to_string();
        let (Some(file), Ok(runtime)) = (self.file.clone(), link::runtime()) else { return };
        if phase == "joined" || phase == "joining" {
            return;
        }
        let mine = self.intent.fetch_add(1, Ordering::SeqCst) + 1;
        self.as_mut().set_note(QString::default());
        self.as_mut().under_way("joining", format!("joining the portal instance of {}", file.display()));
        let thread = self.qt_thread();
        runtime.spawn(async move {
            let outcome = link::join(&file, as_it_runs).await;
            let _ = thread.queue(move |mut s| {
                // Another action came first (the watch showing the membership taken among them).
                if s.intent.load(Ordering::SeqCst) != mine {
                    return;
                }
                match outcome {
                    Ok(l) => s.joined(l.instance.clone(), l.started_here, l.earlier),
                    Err(e) => {
                        let note = match &e {
                            SharedError::Edited { .. } => "the instance runs an earlier version of the project's files: join it as it runs, or wait until it ends".to_string(),
                            _ => format!("cannot join the portal instance: {e}"),
                        };
                        s.as_mut().set_note(qs(&note));
                        s.settle();
                    }
                }
            });
        });
    }

    fn join(self: Pin<&mut Self>) {
        self.start_join(false);
    }

    fn join_as_it_runs(self: Pin<&mut Self>) {
        self.start_join(true);
    }

    /// Wait for the instance running an earlier version to end, then join the one started from the
    /// files, unless another action comes first.
    fn wait_until_it_ends(mut self: Pin<&mut Self>) {
        let (Some(file), Ok(runtime)) = (self.file.clone(), link::runtime()) else { return };
        let phase = self.phase.to_string();
        if phase == "joining" || phase == "waiting" {
            return;
        }
        let mine = self.intent.fetch_add(1, Ordering::SeqCst) + 1;
        let intent = Arc::clone(&self.intent);
        self.as_mut().set_note(QString::default());
        self.as_mut().under_way("waiting", format!("waiting for the portal instance of {} to end", file.display()));
        let thread = self.qt_thread();
        runtime.spawn(async move {
            loop {
                if intent.load(Ordering::SeqCst) != mine {
                    return;
                }
                match link::join(&file, false).await {
                    // The watch shows the membership taken.
                    Ok(_) => return,
                    Err(SharedError::Edited { .. }) => tokio::time::sleep(Duration::from_secs(1)).await,
                    Err(e) => {
                        let _ = thread.queue(move |mut s| {
                            if s.intent.load(Ordering::SeqCst) == mine {
                                s.as_mut().set_note(qs(&format!("cannot join the portal instance: {e}")));
                                s.settle();
                            }
                        });
                        return;
                    }
                }
            }
        });
    }

    fn leave(mut self: Pin<&mut Self>) {
        self.intent.fetch_add(1, Ordering::SeqCst);
        if self.phase.to_string() == "waiting" {
            self.as_mut().set_note(qs("stopped waiting"));
            self.as_mut().settle();
        }
        link::leave();
    }

    fn restart(mut self: Pin<&mut Self>) {
        if self.phase.to_string() != "joined" || !self.earlier || !self.alone {
            return;
        }
        link::leave();
        // Waiting from now, so the membership's end is the restart's and not a leave to say.
        self.as_mut().wait_until_it_ends();
        self.as_mut().set_note(qs("restarting with the saved files"));
    }
}

/// The watch: joined, the instance and its session every second until the membership ends; not
/// joined, whether an instance of the project runs, looked at every second and at once when a
/// membership is taken or ends. Ends with the pane.
async fn watch(thread: cxx_qt::CxxQtThread<qobject::PortalSession>, project: PathBuf) {
    loop {
        let changed = link::changed().notified();
        tokio::pin!(changed);
        changed.as_mut().enable();
        match link::held().filter(|l| l.project == project) {
            Some(l) => {
                let (instance, started_here, earlier) = (l.instance.clone(), l.started_here, l.earlier);
                if thread.queue(move |s| s.joined(instance, started_here, earlier)).is_err() {
                    return;
                }
                loop {
                    let (snapshot, instance) = tokio::join!(l.client.snapshot(), l.client.instance());
                    let tick = Tick { snapshot: snapshot.map_err(|e| e.to_string()), instance: instance.map_err(|e| e.to_string()) };
                    if thread.queue(move |s| s.tick(tick)).is_err() {
                        return;
                    }
                    tokio::select! {
                        why = l.gone() => {
                            if thread.queue(move |s| s.gone(why)).is_err() {
                                return;
                            }
                            break;
                        }
                        () = tokio::time::sleep(Duration::from_secs(1)) => {}
                    }
                }
            }
            None => {
                let seen = link::peek(&project).await.map(|r| (r.instance, r.earlier));
                if thread.queue(move |s| s.seen(seen)).is_err() {
                    return;
                }
                tokio::select! {
                    () = &mut changed => {}
                    () = tokio::time::sleep(Duration::from_secs(1)) => {}
                }
            }
        }
    }
}

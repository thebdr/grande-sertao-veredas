//! Supervisão's pages as tabs (C-256): the Pages pane's object. It lists the project's supervisão
//! files, starts supervisão's host on the one picked (its executable beside Oficina's own, as a
//! release ships them) with `--ready json`, reads the one line the host writes once it serves
//! (through the model's [`crate::pages`]), and stops it by closing its standard input. It links
//! nothing of supervisão's.

use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::pin::Pin;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QStringList};
use serde_json::{Value, json};

use crate::pages::{Ready, Session, VIEWS, bound, fetch_sessions, page, read_ready, supervisao_files};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, phase)]
        #[qproperty(QString, status)]
        #[qproperty(QStringList, files)]
        #[qproperty(QString, file)]
        #[qproperty(QString, address)]
        #[qproperty(QString, sessions_json, cxx_name = "sessionsJson")]
        #[qproperty(i32, pid)]
        #[qproperty(QString, found)]
        type SupervisaoPages = super::SupervisaoPagesRust;

        /// Watch the project in `folder`: its supervisão files listed.
        #[qinvokable]
        fn watch(self: Pin<&mut SupervisaoPages>, folder: &QString) -> bool;
        /// Start supervisão's host on `file` (a path under the project's folder) and wait for its
        /// ready line.
        #[qinvokable]
        fn start(self: Pin<&mut SupervisaoPages>, file: &QString);
        /// Stop the host: its standard input closed, as when the window closes.
        #[qinvokable]
        fn stop(self: Pin<&mut SupervisaoPages>);
        /// The window's closing: the host, if one runs, told to stop, waited for and killed if it
        /// hangs.
        #[qinvokable]
        fn release(self: &SupervisaoPages);
        /// The address of the session `name`'s page, at `view` (one of the page's views, or empty
        /// for its own); empty for a session or a view the host does not serve.
        #[qinvokable]
        #[cxx_name = "pageAddress"]
        fn page_address(self: &SupervisaoPages, name: &QString, view: &QString) -> QString;
    }

    impl cxx_qt::Threading for SupervisaoPages {}
}

pub struct SupervisaoPagesRust {
    folder: Option<PathBuf>,
    /// What the host's ready line said, while it serves.
    ready: Option<Ready>,
    /// The host's standard input, while it runs: closed, the host stops.
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    /// The host's process, while it runs: waited for by its thread, and by the window's closing.
    child: Arc<Mutex<Option<Child>>>,
    /// Each host's number: what an earlier host's threads report is dropped once another starts.
    hosts: Arc<AtomicU64>,
    phase: QString,
    status: QString,
    files: QStringList,
    file: QString,
    address: QString,
    sessions_json: QString,
    pid: i32,
    /// A host already serving the file's address, not started here: what the pane says of it.
    found: QString,
}

impl Default for SupervisaoPagesRust {
    fn default() -> SupervisaoPagesRust {
        SupervisaoPagesRust {
            folder: None,
            ready: None,
            stdin: Arc::default(),
            child: Arc::default(),
            hosts: Arc::default(),
            phase: qs("idle"),
            status: qs("no project open"),
            files: QStringList::default(),
            file: QString::default(),
            address: QString::default(),
            sessions_json: qs("[]"),
            pid: 0,
            found: QString::default(),
        }
    }
}

/// The window's closing closes the host's standard input: the host stops.
impl Drop for SupervisaoPagesRust {
    fn drop(&mut self) {
        self.release();
    }
}

impl SupervisaoPagesRust {
    /// The window does not leave a host behind: its standard input closed, its end waited for as
    /// its thread waits, and a host still running ten seconds on killed (the window's closing
    /// waits that long for one that hangs, and no longer). Called as the application quits, since
    /// the docking library does not delete the pane at the window's closing, and again at its drop.
    fn release(&self) {
        if let Ok(mut s) = self.stdin.lock() {
            s.take();
        }
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let Ok(mut held) = self.child.lock() else { return };
            let Some(child) = held.as_mut() else { return };
            match child.try_wait() {
                Ok(None) if Instant::now() < until => {}
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return;
                }
                _ => return,
            }
            drop(held);
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn qs(s: &str) -> QString {
    QString::from(s)
}

fn supervisao_exe() -> PathBuf {
    let name = if cfg!(windows) { "veredas-supervisao.exe" } else { "veredas-supervisao" };
    std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(name))).unwrap_or_else(|| PathBuf::from(name))
}

/// The last lines of what the host wrote on standard error, for the pane's line.
fn said(err: &str) -> String {
    let lines: Vec<&str> = err.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.is_empty() { "it said nothing on standard error".to_string() } else { lines[lines.len().saturating_sub(3)..].join(" / ") }
}

impl qobject::SupervisaoPages {
    fn watch(mut self: Pin<&mut Self>, folder: &QString) -> bool {
        let folder = PathBuf::from(folder.to_string());
        if !folder.is_dir() {
            self.as_mut().set_status(qs(&format!("{} is no folder", folder.display())));
            return false;
        }
        let files = supervisao_files(&folder);
        self.as_mut().set_files(files.iter().map(|f| qs(f)).collect());
        // The count is the pane's line only while no host has said anything: a failure's, a found
        // host's or an ended host's line stays when the list is read again.
        if self.phase.to_string() == "idle" {
            let status = if files.is_empty() { "no supervisão file (a file stamped veredas-supervisao) in the project's folder".to_string() } else { format!("{} supervisão file(s)", files.len()) };
            self.as_mut().set_status(qs(&status));
        }
        self.as_mut().rust_mut().folder = Some(folder);
        true
    }

    fn ended(mut self: Pin<&mut Self>, phase: &str, status: String) {
        self.as_mut().set_phase(qs(phase));
        self.as_mut().set_status(qs(&status));
        self.as_mut().set_address(QString::default());
        self.as_mut().set_sessions_json(qs("[]"));
        self.as_mut().set_pid(0);
        self.as_mut().set_found(QString::default());
        self.as_mut().rust_mut().ready = None;
    }

    /// The host did not start, and a supervisão host already serves the file's address: its
    /// sessions shown and its pages offered; it is neither stopped from here nor known to run this
    /// version of the file.
    fn found_host(mut self: Pin<&mut Self>, status: String, address: String, sessions: Vec<Session>) {
        let file = self.file.to_string();
        self.as_mut().ended("found", status);
        let list: Vec<Value> = sessions.iter().map(|s| json!([s.name, s.title, s.path])).collect();
        self.as_mut().set_address(qs(&address));
        self.as_mut().set_sessions_json(qs(&Value::from(list).to_string()));
        let line = format!(
            "A supervisão host already serves {address}, started outside this window: its {} session(s) open here; it is not stopped from here, and which version of {file} it runs is not known here.",
            sessions.len()
        );
        self.as_mut().set_found(qs(&line));
        self.as_mut().rust_mut().ready = Some(Ready { address, sessions });
    }

    fn serving(mut self: Pin<&mut Self>, ready: Ready) {
        let sessions: Vec<Value> = ready.sessions.iter().map(|s| json!([s.name, s.title, s.path])).collect();
        self.as_mut().set_address(qs(&ready.address));
        self.as_mut().set_sessions_json(qs(&Value::from(sessions).to_string()));
        self.as_mut().set_phase(qs("serving"));
        let status = format!("serving on {}: {} session(s)", ready.address, ready.sessions.len());
        self.as_mut().set_status(qs(&status));
        self.as_mut().rust_mut().ready = Some(ready);
    }

    fn release(&self) {
        self.rust().release();
    }

    fn page_address(&self, name: &QString, view: &QString) -> QString {
        let (name, view) = (name.to_string(), view.to_string());
        let Some(ready) = self.ready.as_ref() else { return QString::default() };
        let Some(session) = ready.sessions.iter().find(|s| s.name == name) else { return QString::default() };
        if view.is_empty() {
            return qs(&page(&ready.address, &session.path, None));
        }
        if !VIEWS.iter().any(|(v, _)| *v == view) {
            return QString::default();
        }
        qs(&page(&ready.address, &session.path, Some(&view)))
    }

    fn start(mut self: Pin<&mut Self>, file: &QString) {
        let Some(folder) = self.folder.clone() else { return };
        let phase = self.phase.to_string();
        if phase == "starting" || phase == "serving" || phase == "stopping" {
            return;
        }
        let path = folder.join(file.to_string());
        let mine = self.hosts.fetch_add(1, SeqCst) + 1;
        // What an earlier host offered (one found serving, say) is not this start's.
        self.as_mut().set_address(QString::default());
        self.as_mut().set_sessions_json(qs("[]"));
        self.as_mut().set_found(QString::default());
        self.as_mut().rust_mut().ready = None;
        self.as_mut().set_file(file.clone());
        self.as_mut().set_phase(qs("starting"));
        self.as_mut().set_status(qs(&format!("starting supervisão's host on {file}")));
        let exe = supervisao_exe();
        let spawned = Command::new(&exe).arg(&path).arg("--ready").arg("json").current_dir(&folder).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
        let mut child = match spawned {
            Ok(c) => c,
            Err(e) => {
                self.ended("failed", format!("cannot start {}: {e}", exe.display()));
                return;
            }
        };
        self.as_mut().set_pid(i32::try_from(child.id()).unwrap_or(0));
        if let Ok(mut s) = self.stdin.lock() {
            *s = child.stdin.take();
        }
        let stdin = Arc::clone(&self.stdin);
        let thread = self.qt_thread();
        // What it writes on standard error, kept line by line for the pane's line when it ends
        // (kept as it arrives: a process it started may hold the pipe past its end).
        let err = Arc::new(Mutex::new(String::new()));
        if let Some(e) = child.stderr.take() {
            let err = Arc::clone(&err);
            std::thread::spawn(move || {
                // Read to its end, a line that is no UTF-8 text taken with its bytes replaced, so
                // the pipe is never closed on the host while it writes.
                let mut e = BufReader::new(e);
                let mut bytes = Vec::new();
                while matches!(e.read_until(b'\n', &mut bytes), Ok(n) if n > 0) {
                    if let Ok(mut held) = err.lock() {
                        held.push_str(String::from_utf8_lossy(&bytes).trim_end_matches(['\n', '\r']));
                        held.push('\n');
                    }
                    bytes.clear();
                }
            });
        }
        // Its first line, read on a thread of its own (so its end is waited for, and a host still
        // running ten seconds after being told to stop is killed, whatever its output does): the
        // ready line read, or why not; nothing when it ends with no line. The rest is drained.
        let line: Arc<Mutex<Option<Result<(), String>>>> = Arc::default();
        if let Some(out) = child.stdout.take() {
            let (line, stdin, thread) = (Arc::clone(&line), Arc::clone(&stdin), self.qt_thread());
            std::thread::spawn(move || {
                let mut out = BufReader::new(out);
                let mut bytes = Vec::new();
                if !matches!(out.by_ref().take(1 << 16).read_until(b'\n', &mut bytes), Ok(n) if n > 0) {
                    return;
                }
                let read = String::from_utf8(bytes).map_err(|_| "the ready line is no UTF-8 text".to_string()).and_then(|l| read_ready(&l));
                match read {
                    Ok(ready) => {
                        if let Ok(mut held) = line.lock() {
                            *held = Some(Ok(()));
                        }
                        // Shown only while the pane still starts it: a line arriving after Stop
                        // is not a host serving.
                        let _ = thread.queue(move |s| {
                            if s.hosts.load(SeqCst) == mine && s.phase.to_string() == "starting" {
                                s.serving(ready);
                            }
                        });
                        let _ = std::io::copy(&mut out, &mut std::io::sink());
                    }
                    // A line out of the reference: the host is stopped, the reason said.
                    Err(why) => {
                        if let Ok(mut held) = line.lock() {
                            *held = Some(Err(why));
                        }
                        if let Ok(mut s) = stdin.lock() {
                            s.take();
                        }
                    }
                }
            });
        }
        if let Ok(mut held) = self.child.lock() {
            *held = Some(child);
        }
        let held = Arc::clone(&self.child);
        std::thread::spawn(move || {
            // Its end: waited for, killed when it does not end within ten seconds of being told
            // (its standard input closed).
            let mut told: Option<Instant> = None;
            let mut killed = false;
            let code = loop {
                let state = match held.lock() {
                    Ok(mut c) => match c.as_mut().map(|c| c.try_wait()) {
                        Some(Ok(Some(status))) => Some(status.code().unwrap_or(-1)),
                        Some(Ok(None)) => {
                            if told.is_none() && stdin.lock().map(|s| s.is_none()).unwrap_or(true) {
                                told = Some(Instant::now());
                            }
                            if !killed && told.is_some_and(|t| t.elapsed() > Duration::from_secs(10)) {
                                killed = c.as_mut().is_some_and(|c| c.kill().is_ok());
                            }
                            None
                        }
                        // Gone from the window's hold (its closing waited for it), or not read.
                        _ => Some(-1),
                    },
                    Err(_) => Some(-1),
                };
                if let Some(code) = state {
                    if let Ok(mut c) = held.lock() {
                        c.take();
                    }
                    break code;
                }
                std::thread::sleep(Duration::from_millis(50));
            };
            // What its output and its standard error said, read to their end.
            std::thread::sleep(Duration::from_millis(100));
            let err = err.lock().map(|e| e.clone()).unwrap_or_default();
            let said_line = line.lock().map(|l| l.clone()).unwrap_or_default();
            let (served, refused) = match said_line {
                Some(Ok(())) => (true, None),
                Some(Err(why)) => (false, Some(why)),
                None => (false, None),
            };
            // Started and gone without a line: a supervisão host already serving the file's
            // address (its sessions' list answering there) is offered, Q373 as the orchestrator
            // took it on 2026-12-10.
            let found = if served || refused.is_some() || killed {
                None
            } else {
                std::fs::read_to_string(&path).ok().and_then(|t| bound(&t)).and_then(|a| fetch_sessions(&a).ok().map(|ss| (a, ss)))
            };
            let ending = if killed { "the host did not end within ten seconds of its standard input closing: killed".to_string() } else { format!("the host stopped (exit {code})") };
            let _ = thread.queue(move |mut s| {
                if s.hosts.load(SeqCst) != mine {
                    return;
                }
                if let Ok(mut held) = s.stdin.lock() {
                    held.take();
                }
                let (phase, status) = match (refused, s.phase.to_string().as_str()) {
                    (Some(why), _) => ("failed", format!("the host's ready line is not read: {why}; {ending}")),
                    (None, "stopping") => ("stopped", ending),
                    (None, "starting") => ("failed", format!("the host did not start (exit {code}): {}", said(&err))),
                    (None, _) => ("ended", format!("the host ended (exit {code}): {}", said(&err))),
                };
                if let (Some((address, sessions)), "failed", true) = (found, phase, status.starts_with("the host did not start")) {
                    s.as_mut().found_host(status, address, sessions);
                    return;
                }
                s.as_mut().ended(phase, status);
            });
        });
    }

    fn stop(mut self: Pin<&mut Self>) {
        let phase = self.phase.to_string();
        if phase != "serving" && phase != "starting" {
            return;
        }
        if let Ok(mut s) = self.stdin.lock() {
            s.take();
        }
        self.as_mut().set_phase(qs("stopping"));
        self.as_mut().set_status(qs("stopping the host: its standard input closed"));
    }
}

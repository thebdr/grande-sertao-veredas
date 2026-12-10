//! A test run and its report (C-257): the Runs pane's object. It lists the project's test files,
//! asks comissionador's executable (beside Oficina's own, as a release ships them) for a test's
//! gated writes, runs the test live once the person confirms them (or with none to confirm), follows
//! its events line by line, stops it as a signal does, and notes and signs the record kept. It reads
//! what the executable prints for a program (`docs/comissionador-output.md`) through the model's
//! [`crate::run`]; it links nothing of comissionador's.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QModelIndex, QString, QStringList, QUrl, QVariant};
use serde_json::{Value, json};

use super::link;
use crate::record;
use crate::run::{Change, Run, Writes, read_change, read_writes};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!(<QtCore/QObject>);
        #[cxx_name = "QObject"]
        type QtObject;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
        include!("veredas-oficina/cpp/shell.h");
        /// Draw the document (what `record::document` says) as a PDF at the path: its pages, or
        /// -1 with why in `error` (C-259).
        fn oficina_draw_pdf(document: &QString, path: &QString, error: &mut QString) -> i32;
        /// The folder the person's documents go to, or their home folder.
        fn oficina_documents() -> QString;
        /// Put `name` in Qt Quick's own save dialog's empty file name field, in the window of `item`.
        unsafe fn oficina_offer_file_name(item: *mut QtObject, name: &QString) -> bool;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[base = QAbstractListModel]
        #[qproperty(QString, phase)]
        #[qproperty(QString, status)]
        #[qproperty(QString, project)]
        #[qproperty(QStringList, tests)]
        #[qproperty(QString, test)]
        #[qproperty(QString, writes_json, cxx_name = "writesJson")]
        #[qproperty(QString, replies_json, cxx_name = "repliesJson")]
        #[qproperty(QString, fingerprint)]
        #[qproperty(QString, members)]
        #[qproperty(QString, problems)]
        #[qproperty(QString, refusals_json, cxx_name = "refusalsJson")]
        #[qproperty(QString, instance)]
        #[qproperty(QString, verdict)]
        #[qproperty(QString, kept)]
        #[qproperty(QString, not_kept, cxx_name = "notKept")]
        #[qproperty(i32, exit_code, cxx_name = "exitCode")]
        #[qproperty(QString, note)]
        #[qproperty(QString, signatures_json, cxx_name = "signaturesJson")]
        #[qproperty(QString, awaiting)]
        #[qproperty(QString, standing)]
        #[qproperty(QString, record_error, cxx_name = "recordError")]
        #[qproperty(QString, drawn)]
        #[qproperty(bool, drawing)]
        #[qproperty(QString, records_json, cxx_name = "recordsJson")]
        type TestRuns = super::TestRunsRust;

        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &TestRuns, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn data(self: &TestRuns, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &TestRuns) -> QHash_i32_QByteArray;

        #[inherit]
        #[cxx_name = "beginResetModel"]
        unsafe fn begin_reset_model(self: Pin<&mut TestRuns>);
        #[inherit]
        #[cxx_name = "endResetModel"]
        unsafe fn end_reset_model(self: Pin<&mut TestRuns>);

        /// Watch the project in `folder`: its project file, and its test files listed.
        #[qinvokable]
        fn watch(self: Pin<&mut TestRuns>, folder: &QString) -> bool;
        /// Ask the executable for the gated writes of `test` (a path under the project's folder).
        #[qinvokable]
        fn check(self: Pin<&mut TestRuns>, test: &QString);
        /// Run the test checked: with its writes confirmed by their fingerprint when it asks.
        #[qinvokable]
        fn run(self: Pin<&mut TestRuns>);
        /// Run the test again on the instance as it runs, its project's files edited since it
        /// started: a person's explicit choice after a refusal of kind `edited`.
        #[qinvokable]
        #[cxx_name = "runAsItRuns"]
        fn run_as_it_runs(self: Pin<&mut TestRuns>);
        /// A run refused `edited_hold`: restart the project's instance on the saved files (the
        /// window's own membership left, its other members' leaving waited for) and run again
        /// with the confirmation it was given.
        #[qinvokable]
        #[cxx_name = "restartAndRun"]
        fn restart_and_run(self: Pin<&mut TestRuns>);
        /// A run refused for its project (one that does not load, or files that changed while the
        /// run read them), or `edited` (its instance running other files than the run read, saved
        /// since the run read them among them): the same run again, as it was confirmed.
        #[qinvokable]
        #[cxx_name = "runAgain"]
        fn run_again(self: Pin<&mut TestRuns>);
        /// Stop waiting for the instance to end.
        #[qinvokable]
        #[cxx_name = "stopWaiting"]
        fn stop_waiting(self: Pin<&mut TestRuns>);
        /// Stop the run as a signal does: what it made so far is shown.
        #[qinvokable]
        fn stop(self: Pin<&mut TestRuns>);
        /// Set the tester's note on the record kept.
        #[qinvokable]
        #[cxx_name = "noteRecord"]
        fn note_record(self: Pin<&mut TestRuns>, text: &QString);
        /// Sign the record kept, as `role`, by the name typed.
        #[qinvokable]
        fn sign(self: Pin<&mut TestRuns>, role: &QString, name: &QString);
        /// Where the record kept is drawn unless the person says otherwise: the documents' folder
        /// and the test's id with the run's number (C-259).
        #[qinvokable]
        #[cxx_name = "drawTarget"]
        fn draw_target(self: &TestRuns) -> QUrl;
        /// Draw the record kept as a PDF document at `target` (C-259).
        #[qinvokable]
        fn draw(self: Pin<&mut TestRuns>, target: &QUrl);
        /// Read the project's kept records again, on a thread of its own (C-260).
        #[qinvokable]
        #[cxx_name = "listRecords"]
        fn list_records(self: Pin<&mut TestRuns>);
        /// Open the record kept in `folder` (as the list names it): the pane's record from now on.
        #[qinvokable]
        #[cxx_name = "openRecord"]
        fn open_record(self: Pin<&mut TestRuns>, folder: &QString);
        /// The name offered, shown in Qt Quick's own save dialog, in the window of `item` (C-259).
        #[qinvokable]
        #[cxx_name = "offerName"]
        unsafe fn offer_name(self: &TestRuns, item: *mut QtObject, name: &QString) -> bool;
    }

    impl cxx_qt::Threading for TestRuns {}
}

const KIND: i32 = 256;
const STEP: i32 = 257;
const ATTEMPT: i32 = 258;
const TEXT: i32 = 259;
const STATE: i32 = 260;
const DETAIL: i32 = 261;
const MOMENTS: i32 = 262;

pub struct TestRunsRust {
    folder: Option<PathBuf>,
    /// What the last check found.
    writes: Option<Writes>,
    /// The run as its lines tell it.
    run: Run,
    /// The run's process, while it runs.
    child: Arc<Mutex<Option<u32>>>,
    /// The fingerprint the last run was confirmed with, for the same run on an edited instance.
    armed: Option<String>,
    /// Whether the last run was asked to join an instance running other files than it read.
    as_it_runs: bool,
    /// Each wait's number: a wait stops when another begins or a person stops it.
    waits: Arc<std::sync::atomic::AtomicU64>,
    phase: QString,
    status: QString,
    project: QString,
    tests: QStringList,
    test: QString,
    writes_json: QString,
    replies_json: QString,
    fingerprint: QString,
    members: QString,
    problems: QString,
    refusals_json: QString,
    instance: QString,
    verdict: QString,
    kept: QString,
    not_kept: QString,
    exit_code: i32,
    note: QString,
    signatures_json: QString,
    awaiting: QString,
    standing: QString,
    record_error: QString,
    drawn: QString,
    drawing: bool,
    records_json: QString,
    /// The folders the last listing named: the records a person may open.
    listed: Vec<String>,
    /// Each listing's number: a listing that ends after a later one began says nothing.
    listings: Arc<std::sync::atomic::AtomicU64>,
    /// Each record shown's number: a drawing of an earlier one says nothing of the record shown.
    records: u64,
}

impl Default for TestRunsRust {
    fn default() -> TestRunsRust {
        TestRunsRust {
            folder: None,
            writes: None,
            run: Run::default(),
            child: Arc::default(),
            armed: None,
            as_it_runs: false,
            waits: Arc::default(),
            phase: qs("idle"),
            status: qs("no project open"),
            project: QString::default(),
            tests: QStringList::default(),
            test: QString::default(),
            writes_json: qs("[]"),
            replies_json: qs("[]"),
            fingerprint: QString::default(),
            members: QString::default(),
            problems: QString::default(),
            refusals_json: qs("[]"),
            instance: QString::default(),
            verdict: QString::default(),
            kept: QString::default(),
            not_kept: QString::default(),
            exit_code: -1,
            note: QString::default(),
            signatures_json: qs("[]"),
            awaiting: QString::default(),
            standing: QString::default(),
            record_error: QString::default(),
            drawn: QString::default(),
            drawing: false,
            records_json: qs("[]"),
            listed: Vec::new(),
            listings: Arc::default(),
            records: 0,
        }
    }
}

fn qs(s: &str) -> QString {
    QString::from(s)
}

fn list(items: &[String]) -> QString {
    qs(&Value::from(items.to_vec()).to_string())
}

/// Comissionador's executable: beside Oficina's own, as a release ships them and a build folder
/// holds them.
fn comissionador_exe() -> PathBuf {
    let name = if cfg!(windows) { "veredas-comissionador.exe" } else { "veredas-comissionador" };
    std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(name))).unwrap_or_else(|| PathBuf::from(name))
}

/// The stamp of a test file: its leading lines alone are TOML (the stamp; the body is the test
/// language, `docs/test-schema.md`), read by core's header reader up to the first line that is no
/// key, comment or blank.
fn test_stamp(text: &str) -> Option<veredas_core::schema::Stamp> {
    let head: Vec<&str> = text
        .lines()
        .take_while(|l| {
            let t = l.trim();
            t.is_empty() || t.starts_with('#') || t.split_once('=').is_some_and(|(k, _)| !k.trim().is_empty() && k.trim().bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
        })
        .collect();
    veredas_core::schema::stamp(&head.join("\n"), "a test file").ok()
}

/// The test files under `folder` (stamped `veredas-test`), by their paths from it, in name order; a
/// run's folder (`runs/`) and hidden folders are not read.
fn tests_in(folder: &Path) -> Vec<String> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.filter_map(Result::ok) {
            let path = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if !name.starts_with('.') && name != "runs" {
                    walk(&path, base, out);
                }
            } else if path.extension().is_some_and(|x| x == "test")
                && std::fs::read_to_string(&path).ok().and_then(|t| test_stamp(&t)).is_some_and(|s| s.format == "veredas-test")
                && let Ok(rel) = path.strip_prefix(base)
            {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(folder, folder, &mut out);
    out.sort();
    out
}

/// The executable's run of `args` in `folder`: its exit code, its standard output, its standard
/// error; or why it did not run.
fn output(folder: &Path, args: &[String]) -> Result<(i32, String, String), String> {
    let exe = comissionador_exe();
    let o = Command::new(&exe).args(args).current_dir(folder).stdin(Stdio::null()).output().map_err(|e| format!("cannot start {}: {e}", exe.display()))?;
    Ok((o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned()))
}

impl qobject::TestRuns {
    fn row_count(&self, _parent: &QModelIndex) -> i32 {
        i32::try_from(self.run.rows.len()).unwrap_or(i32::MAX)
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(r) = usize::try_from(index.row()).ok().and_then(|i| self.run.rows.get(i)) else { return QVariant::default() };
        match role {
            0 | KIND => QVariant::from(&qs(r.kind)),
            STEP => QVariant::from(&qs(&r.step)),
            ATTEMPT => QVariant::from(&i32::try_from(r.attempt).unwrap_or(i32::MAX)),
            TEXT => QVariant::from(&qs(&r.text)),
            STATE => QVariant::from(&qs(&r.state)),
            DETAIL => QVariant::from(&qs(&r.detail)),
            MOMENTS => QVariant::from(&qs(&r.moments)),
            _ => QVariant::default(),
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut roles = QHash::<QHashPair_i32_QByteArray>::default();
        for (role, name) in [(KIND, "kind"), (STEP, "step"), (ATTEMPT, "attempt"), (TEXT, "text"), (STATE, "state"), (DETAIL, "detail"), (MOMENTS, "moments")] {
            roles.insert(role, QByteArray::from(name));
        }
        roles
    }

    fn watch(mut self: Pin<&mut Self>, folder: &QString) -> bool {
        let folder = PathBuf::from(folder.to_string());
        let project = match link::project_in(&folder) {
            Ok(p) => p,
            Err(why) => {
                self.as_mut().set_status(qs(&why));
                return false;
            }
        };
        let tests = tests_in(&folder);
        self.as_mut().set_project(qs(&project.display().to_string()));
        self.as_mut().set_tests(tests.iter().map(|t| qs(t)).collect());
        let status = if tests.is_empty() { "no test file (a file stamped veredas-test) in the project's folder".to_string() } else { format!("{} test file(s)", tests.len()) };
        self.as_mut().set_status(qs(&status));
        self.as_mut().rust_mut().folder = Some(folder);
        true
    }

    /// The rows and the run's lines cleared, for a new check or run.
    fn clear_run(mut self: Pin<&mut Self>) {
        // SAFETY: the rows change whole between the two calls.
        unsafe { self.as_mut().begin_reset_model() };
        self.as_mut().rust_mut().run = Run::default();
        unsafe { self.as_mut().end_reset_model() };
        self.as_mut().set_problems(QString::default());
        self.as_mut().set_instance(QString::default());
        self.as_mut().set_verdict(QString::default());
        self.as_mut().set_kept(QString::default());
        self.as_mut().set_not_kept(QString::default());
        self.as_mut().set_note(QString::default());
        self.as_mut().set_awaiting(QString::default());
        self.as_mut().set_standing(QString::default());
        self.as_mut().set_record_error(QString::default());
        self.as_mut().forget_drawing();
        self.as_mut().set_refusals_json(qs("[]"));
        self.as_mut().set_signatures_json(qs("[]"));
        self.as_mut().set_exit_code(-1);
    }

    /// The writes a run asks the person to confirm, or has no need to.
    fn show_writes(mut self: Pin<&mut Self>, writes: Writes) {
        match &writes {
            Writes::Listed { writes: w, replies, fingerprint, .. } => {
                self.as_mut().set_writes_json(list(w));
                self.as_mut().set_replies_json(list(replies));
                self.as_mut().set_fingerprint(qs(fingerprint.as_deref().unwrap_or("")));
                let phase = if writes.asks() { "confirm" } else { "ready" };
                self.as_mut().set_phase(qs(phase));
                let status = if writes.asks() {
                    format!("{} gated write(s) and {} reply(ies) to confirm before the run", w.len(), replies.len())
                } else if fingerprint.is_some() {
                    "the project arms its switch itself: ready to run, no confirmation asked".to_string()
                } else {
                    "no write to confirm: ready to run".to_string()
                };
                self.as_mut().set_status(qs(&status));
            }
            Writes::Problems(ps) => {
                self.as_mut().set_problems(qs(&ps.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("\n")));
                self.as_mut().set_phase(qs("problems"));
                self.as_mut().set_status(qs("the test file has problems"));
            }
            Writes::Refused(rs) => {
                self.as_mut().set_refusals_json(qs(&Value::from(rs.iter().map(|r| json!([r.kind, r.text])).collect::<Vec<_>>()).to_string()));
                self.as_mut().set_phase(qs("refused"));
                self.as_mut().set_status(qs("refused"));
            }
        }
        self.as_mut().rust_mut().writes = Some(writes);
    }

    fn check(mut self: Pin<&mut Self>, test: &QString) {
        let Some(folder) = self.folder.clone() else { return };
        if self.phase.to_string() == "running" {
            return;
        }
        // The person moved on: a wait for an instance to end ends with it.
        self.waits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let project = self.project.to_string();
        self.as_mut().clear_run();
        self.as_mut().set_test(test.clone());
        self.as_mut().set_phase(qs("checking"));
        self.as_mut().set_status(qs(&format!("asking for the gated writes of {test}")));
        let args = vec!["writes".to_string(), test.to_string(), "--project".into(), project.clone(), "--json".into()];
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let answer = output(&folder, &args).and_then(|(code, out, err)| read_writes(&out).map_err(|e| if out.trim().is_empty() { format!("exit {code}: {}", err.trim()) } else { e }));
            // The instance's members as a look finds them now, for the limit the confirmation states.
            let members = link::runtime().ok().map(|rt| rt.block_on(link::peek(Path::new(&project)))).and_then(|l| l.instance).map(|i| i.members.into_iter().map(|m| m.name).collect::<Vec<_>>());
            let _ = thread.queue(move |mut s| {
                let line = match &members {
                    Some(m) if m.is_empty() => "the project's instance runs with no member now".to_string(),
                    Some(m) => format!("the project's instance runs now; its members: {}", m.join(", ")),
                    None => "no instance of the project runs now: the run starts one".to_string(),
                };
                s.as_mut().set_members(qs(&line));
                match answer {
                    Ok(w) => s.show_writes(w),
                    Err(why) => {
                        s.as_mut().set_phase(qs("failed"));
                        s.as_mut().set_status(qs(&format!("cannot list the writes: {why}")));
                    }
                }
            });
        });
    }

    fn run(mut self: Pin<&mut Self>) {
        let phase = self.phase.to_string();
        if phase != "confirm" && phase != "ready" {
            return;
        }
        let armed = (phase == "confirm").then(|| self.fingerprint.to_string());
        self.as_mut().rust_mut().armed = armed.clone();
        self.start_run(armed, false);
    }

    fn run_as_it_runs(self: Pin<&mut Self>) {
        if self.phase.to_string() != "edited" {
            return;
        }
        let armed = self.armed.clone();
        self.start_run(armed, true);
    }

    /// The run started: confirmed with `armed` when it asks, on an instance running other files
    /// than it read when `as_it_runs`.
    fn start_run(mut self: Pin<&mut Self>, armed: Option<String>, as_it_runs: bool) {
        let Some(folder) = self.folder.clone() else { return };
        // One run at a time; a run started ends any wait.
        if self.phase.to_string() == "running" {
            return;
        }
        self.waits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let mut args = vec!["run".to_string(), self.test.to_string(), "--project".into(), self.project.to_string(), "--json".into()];
        if let Some(fp) = armed {
            args.push("--arm".into());
            args.push(fp);
        }
        if as_it_runs {
            args.push("--join-edited".into());
        }
        self.as_mut().rust_mut().as_it_runs = as_it_runs;
        self.as_mut().clear_run();
        self.as_mut().set_phase(qs("running"));
        let status = format!("running {}", self.test);
        self.as_mut().set_status(qs(&status));
        let thread = self.qt_thread();
        let child_at = Arc::clone(&self.child);
        std::thread::spawn(move || {
            let exe = comissionador_exe();
            let spawned = Command::new(&exe).args(&args).current_dir(&folder).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
            let mut child = match spawned {
                Ok(c) => c,
                Err(e) => {
                    let why = format!("cannot start {}: {e}", exe.display());
                    let _ = thread.queue(move |mut s| {
                        s.as_mut().set_phase(qs("failed"));
                        s.as_mut().set_status(qs(&why));
                    });
                    return;
                }
            };
            if let Ok(mut c) = child_at.lock() {
                *c = Some(child.id());
            }
            if let Some(out) = child.stdout.take() {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    if thread.queue(move |s| s.take(line)).is_err() {
                        break;
                    }
                }
            }
            let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
            if let Ok(mut c) = child_at.lock() {
                *c = None;
            }
            let _ = thread.queue(move |s| s.ended(code));
        });
    }

    /// One line of the run's output folded in, and what it changes shown.
    fn take(mut self: Pin<&mut Self>, line: String) {
        // SAFETY: the rows change between the two calls (a row added, or one updated in place).
        unsafe { self.as_mut().begin_reset_model() };
        self.as_mut().rust_mut().run.take(&line);
        unsafe { self.as_mut().end_reset_model() };
        let run = self.run.clone();
        if let Some(i) = &run.instance {
            let line = format!(
                "instance process {}, {}{}{}",
                i.process,
                if i.started_here { "started by the run" } else { "joined" },
                if i.edited { ", running other files of the project than the run read" } else { "" },
                if i.held_by.is_empty() { String::new() } else { format!(", its switch held by {}", i.held_by.join(", ")) }
            );
            self.as_mut().set_instance(qs(&line));
        }
        if let Some((verdict, decided, reason)) = &run.ended {
            let line = match decided {
                Some(step) => format!("{verdict}, decided at {step}: {reason}"),
                None => format!("{verdict}: {reason}"),
            };
            self.as_mut().set_verdict(qs(&line));
        }
        if let Some(k) = &run.kept
            && self.kept.to_string() != *k
        {
            self.as_mut().set_kept(qs(k));
            self.as_mut().forget_drawing();
            // The report as it stands, read in full (C-259): its signers are its test's, its
            // standing the report's own.
            let read = self.folder.as_ref().ok_or_else(|| "no folder".to_string()).and_then(|f| record::report(&f.join(k))).map(|(r, _)| crate::run::changed(k, &r));
            self.as_mut().changed(read);
        }
        if let Some(n) = &run.not_kept {
            self.as_mut().set_not_kept(qs(n));
        }
        if let Some(e) = &run.error {
            self.as_mut().set_status(qs(&format!("the run's output is not read past: {e}")));
        }
    }

    /// The run's process ended with `code`.
    fn ended(mut self: Pin<&mut Self>, code: i32) {
        self.as_mut().set_exit_code(code);
        // SAFETY: the rows change between the two calls (a step under way stopped).
        unsafe { self.as_mut().begin_reset_model() };
        self.as_mut().rust_mut().run.finish();
        unsafe { self.as_mut().end_reset_model() };
        let run = self.run.clone();
        if let Some((reasons, confirm)) = &run.refused {
            self.as_mut().set_refusals_json(qs(&Value::from(reasons.iter().map(|r| json!([r.kind, r.text])).collect::<Vec<_>>()).to_string()));
            // Refused for its instance running other files than the run read (an earlier version, or
            // files saved after the run read them), the run holding no switch: run again, run on it
            // as it runs, as the person chooses, or wait. A run that would hold the switch there is
            // refused `edited_hold`.
            if reasons.iter().any(|r| r.kind == "edited") {
                self.as_mut().set_phase(qs("edited"));
                self.as_mut().set_status(qs("the project's instance runs other files than the run read: run again, run on it as it runs, or wait until it ends"));
                return;
            }
            // Refused because the run would hold the switch over an instance running other files than
            // it read: the restart on the saved files offered, then the run again.
            if reasons.iter().any(|r| r.kind == "edited_hold") {
                self.as_mut().set_phase(qs("held"));
                self.as_mut().set_status(qs("the run would hold the switch over an instance running other files than it read: restart it on the saved files and run"));
                return;
            }
            // Refused for its confirmation (the test edited since, among others): the writes as the
            // run lists them, to confirm again.
            if let Some(w) = confirm.clone() {
                self.as_mut().show_writes(w);
                self.as_mut().set_status(qs("the run asks to confirm its writes again"));
                return;
            }
            // Refused for its project: one that does not load, or files that changed while the run
            // read them. Its reasons say which; the same run is offered again for either.
            if reasons.iter().any(|r| r.kind == "project") {
                self.as_mut().set_phase(qs("again"));
                self.as_mut().set_status(qs(&format!("the run was refused for its project (exit {code}): run it again")));
                return;
            }
            self.as_mut().set_phase(qs("refused"));
            self.as_mut().set_status(qs(&format!("the run was refused (exit {code})")));
            return;
        }
        if !run.problems.is_empty() {
            self.as_mut().set_problems(qs(&run.problems.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("\n")));
            self.as_mut().set_phase(qs("problems"));
            self.as_mut().set_status(qs("the test file has problems"));
            return;
        }
        // Its output refused partway (another format or version, a line out of the reference's
        // shape): the reason stays said, and the run is not taken for one that stopped early.
        if let Some(e) = &run.error {
            self.as_mut().set_phase(qs("unread"));
            self.as_mut().set_status(qs(&format!("the run's output is not read past: {e} (exit {code})")));
            return;
        }
        self.as_mut().set_phase(qs("ended"));
        let status = match &run.ended {
            Some((verdict, _, _)) => format!("the run ended {verdict} (exit {code})"),
            None => format!("the run stopped before its end (exit {code})"),
        };
        self.as_mut().set_status(qs(&status));
    }

    fn run_again(self: Pin<&mut Self>) {
        let phase = self.phase.to_string();
        if phase != "again" && phase != "edited" {
            return;
        }
        let (armed, as_it_runs) = (self.armed.clone(), self.as_it_runs);
        self.start_run(armed, as_it_runs);
    }

    fn restart_and_run(mut self: Pin<&mut Self>) {
        if self.phase.to_string() != "held" {
            return;
        }
        let (Ok(runtime), project) = (link::runtime(), PathBuf::from(self.project.to_string())) else { return };
        let (armed, test) = (self.armed.clone(), self.test.to_string());
        let mine = self.waits.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let waits = Arc::clone(&self.waits);
        // The window's own membership of the project's instance left first when that instance runs
        // other files than the saved ones, as the Session pane's restart does (C-254); the others'
        // leaving waited for. One running the saved files is run on at once.
        if link::held().is_some_and(|l| l.project == project && link::files(&project).is_ok_and(|d| d != l.instance.digest)) {
            link::leave();
        }
        self.as_mut().set_phase(qs("waiting"));
        self.as_mut().set_status(qs("waiting for the instance running the earlier version to end"));
        let thread = self.qt_thread();
        runtime.spawn(async move {
            loop {
                if waits.load(std::sync::atomic::Ordering::SeqCst) != mine {
                    return;
                }
                let look = link::peek(&project).await;
                let earlier = look.instance.as_ref().filter(|i| look.files.as_ref().is_ok_and(|d| d != &i.digest));
                match earlier {
                    // Gone, or running the saved files: the run again, as confirmed, while the pane
                    // still waits for that test (a check, a run or "Stop waiting" ended the wait).
                    None => {
                        let (armed, test) = (armed.clone(), test.clone());
                        let _ = thread.queue(move |mut s| {
                            if s.waits.load(std::sync::atomic::Ordering::SeqCst) == mine && s.phase.to_string() == "waiting" && s.test.to_string() == test {
                                s.as_mut().rust_mut().armed = armed.clone();
                                s.start_run(armed, false);
                            }
                        });
                        return;
                    }
                    Some(i) => {
                        let members: Vec<String> = i.members.iter().map(|m| m.name.clone()).collect();
                        let line = if members.is_empty() {
                            "waiting for the instance running the earlier version to end".to_string()
                        } else {
                            format!("waiting for the instance running the earlier version to end: its members {}", members.join(", "))
                        };
                        let _ = thread.queue(move |mut s| {
                            if s.waits.load(std::sync::atomic::Ordering::SeqCst) == mine {
                                s.as_mut().set_status(qs(&line));
                            }
                        });
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
        });
    }

    fn stop_waiting(mut self: Pin<&mut Self>) {
        if self.phase.to_string() != "waiting" {
            return;
        }
        self.waits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.as_mut().set_phase(qs("held"));
        self.as_mut().set_status(qs("stopped waiting: the run would hold the switch over an instance running other files than it read"));
    }

    fn stop(self: Pin<&mut Self>) {
        let pid = self.child.lock().ok().and_then(|c| *c);
        if let Some(pid) = pid {
            // A signal as a terminal's interrupt sends: the run prints what it made so far.
            let _ = Command::new("kill").args(["-INT", &pid.to_string()]).status();
        }
    }

    /// Apply what `note` or `sign` printed.
    fn changed(mut self: Pin<&mut Self>, answer: Result<Change, String>) {
        match answer {
            Ok(Change::Changed { note, signatures, awaiting, standing, .. }) => {
                // The record as it now stands: what was drawn of it before is no longer said
                // (C-259's first refute round: `drawn in …` beside a standing the file lacks).
                self.as_mut().set_drawn(QString::default());
                self.as_mut().set_record_error(QString::default());
                self.as_mut().set_note(qs(&note));
                self.as_mut().set_signatures_json(qs(&Value::from(signatures.iter().map(|(r, n, at)| json!([r, n, at])).collect::<Vec<_>>()).to_string()));
                self.as_mut().set_awaiting(qs(&awaiting.join(", ")));
                self.as_mut().set_standing(qs(&standing));
            }
            Ok(Change::Refused(rs)) => self.as_mut().set_record_error(qs(&rs.iter().map(|r| format!("{}: {}", r.kind, r.text)).collect::<Vec<_>>().join("\n"))),
            Err(why) => self.as_mut().set_record_error(qs(&why)),
        }
    }

    /// Run a record command (`note` or `sign`) on the record kept, its answer applied while the
    /// pane shows that record's folder, opened again meanwhile or not, and dropped once it shows
    /// another (C-260's refute rounds 1 and 2: an answer for one record shown on the record opened
    /// after it; a record opened again losing its own answer).
    fn record(self: Pin<&mut Self>, args: Vec<String>) {
        let Some(folder) = self.folder.clone() else { return };
        if self.kept.is_empty() {
            return;
        }
        let on = self.kept.to_string();
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let answer = output(&folder, &args).and_then(|(code, out, err)| read_change(&out).map_err(|e| if out.trim().is_empty() { format!("exit {code}: {}", err.trim()) } else { e }));
            let _ = thread.queue(move |s| {
                if s.kept.to_string() == on {
                    s.changed(answer);
                }
            });
        });
    }

    fn note_record(self: Pin<&mut Self>, text: &QString) {
        let args = vec!["note".to_string(), self.kept.to_string(), "--json".into(), "--".into(), text.to_string()];
        self.record(args);
    }

    fn sign(self: Pin<&mut Self>, role: &QString, name: &QString) {
        let args = vec!["sign".to_string(), self.kept.to_string(), "--role".into(), role.to_string(), "--name".into(), name.to_string(), "--json".into()];
        self.record(args);
    }

    /// A new record shown (or none): what was drawn of the one before is no longer said.
    fn forget_drawing(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().records += 1;
        self.as_mut().set_drawn(QString::default());
    }

    fn draw_target(&self) -> QUrl {
        let documents = PathBuf::from(qobject::oficina_documents().to_string());
        let name = self.folder.as_ref().filter(|_| !self.kept.is_empty()).and_then(|f| record::report(&f.join(self.kept.to_string())).ok()).map(|(r, _)| record::document_name(&r));
        QUrl::from_local_file(&qs(&documents.join(name.as_deref().unwrap_or("record.pdf")).display().to_string()))
    }

    /// # Safety
    /// `item` is a live QObject, or null: QML passes the pane itself.
    unsafe fn offer_name(&self, item: *mut qobject::QtObject, name: &QString) -> bool {
        // SAFETY: QML hands over the pane, alive for the call; the C++ side checks it is an item
        // in a window.
        unsafe { qobject::oficina_offer_file_name(item, name) }
    }

    fn list_records(self: Pin<&mut Self>) {
        let Some(folder) = self.folder.clone() else { return };
        let listings = self.listings.clone();
        let mine = listings.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let thread = self.qt_thread();
        std::thread::spawn(move || {
            let kept = record::kept_runs(&folder);
            let listed: Vec<Value> = kept.iter().map(|k| json!({"folder": k.folder, "said": k.said(), "read": k.read.is_ok()})).collect();
            let folders: Vec<String> = kept.into_iter().map(|k| k.folder).collect();
            let text = Value::from(listed).to_string();
            let _ = thread.queue(move |mut s| {
                if s.listings.load(std::sync::atomic::Ordering::SeqCst) == mine {
                    s.as_mut().rust_mut().listed = folders;
                    s.as_mut().set_records_json(qs(&text));
                }
            });
        });
    }

    fn open_record(mut self: Pin<&mut Self>, folder: &QString) {
        let folder = folder.to_string();
        // Never while the pane is busy with a test: its run, the reading of its writes, or a wait
        // for an instance before a run (which would start that run, and clear the record, later).
        let busy = match self.phase.to_string().as_str() {
            _ if self.child.lock().ok().and_then(|c| *c).is_some() => Some("a run is under way: a record opens once it ends"),
            "running" => Some("a run is under way: a record opens once it ends"),
            "checking" => Some("a test's writes are being read: a record opens once they are"),
            "waiting" => Some("a run waits to start: a record opens once it starts, or once the wait is stopped"),
            _ => None,
        };
        if let Some(why) = busy {
            self.as_mut().set_record_error(qs(why));
            return;
        }
        let Some(project) = self.folder.clone() else { return };
        // A record the last listing named, still there, reached through no link (one made since
        // the listing).
        let (mut gone, mut linked, mut unread) = (false, false, None);
        let mut at = project.clone();
        for part in folder.split('/') {
            at.push(part);
            match at.symlink_metadata() {
                Ok(m) if m.file_type().is_symlink() => linked = true,
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => gone = true,
                Err(e) => unread = unread.or(Some(e.to_string())),
            }
        }
        if !self.listed.contains(&folder) || linked {
            self.as_mut().set_record_error(qs(&format!("{folder} is no record the list names")));
            return;
        }
        if gone {
            self.as_mut().set_record_error(qs(&format!("the record kept in {folder} is gone since the list was read: read the list again")));
            return;
        }
        if let Some(why) = unread {
            self.as_mut().set_record_error(qs(&format!("the record kept in {folder} cannot be reached since the list was read: {why}")));
            return;
        }
        // The run shown before cleared, so the two never mix; the record opened shown as a record
        // kept (C-257) and drawn as one (C-259).
        self.as_mut().clear_run();
        self.as_mut().set_phase(qs("opened"));
        self.as_mut().set_status(qs(&format!("opened the record kept in {folder}")));
        self.as_mut().set_kept(qs(&folder));
        self.as_mut().forget_drawing();
        let read = record::report(&project.join(&folder)).map(|(r, _)| crate::run::changed(&folder, &r));
        self.as_mut().changed(read);
    }

    fn draw(mut self: Pin<&mut Self>, target: &QUrl) {
        if self.drawing {
            return;
        }
        let Some(folder) = self.folder.clone().filter(|_| !self.kept.is_empty()) else {
            self.as_mut().set_drawn(qs("not drawn: no record is kept"));
            return;
        };
        let Some(path) = target.to_local_file().map(|p| p.to_string()).filter(|p| !p.is_empty()) else {
            self.as_mut().set_drawn(qs(&format!("not drawn: {target} is no file of this machine")));
            return;
        };
        let kept = self.kept.to_string();
        let mine = self.records;
        self.as_mut().set_drawing(true);
        self.as_mut().set_drawn(qs(&format!("drawing {path}")));
        let thread = self.qt_thread();
        // The record read whole away from the window's thread (its evidence may be long); drawn on
        // the window's own, where Qt's fonts live.
        let dir = folder.join(&kept);
        std::thread::spawn(move || {
            let read = record::read(&dir, &kept).map(|r| (record::document(&r).to_string(), r.sha256));
            let _ = thread.queue(move |mut s| {
                s.as_mut().set_drawing(false);
                if s.records != mine {
                    return;
                }
                // A report changed while the record was read (a note or a signature, here or by
                // comissionador's executable elsewhere): its drawing would not be the record as
                // the pane shows it.
                let now = record::report(&dir).map(|(_, sha)| sha);
                let said = match read {
                    Err(why) => format!("not drawn: {why}"),
                    Ok((_, sha)) if now.as_ref() != Ok(&sha) => "not drawn: the record changed while it was read: draw it again".to_string(),
                    Ok((document, _)) => {
                        let mut error = QString::default();
                        match qobject::oficina_draw_pdf(&qs(&document), &qs(&path), &mut error) {
                            n if n < 0 => format!("not drawn: {error}"),
                            1 => format!("drawn in {path}: 1 page"),
                            n => format!("drawn in {path}: {n} pages"),
                        }
                    }
                };
                s.as_mut().set_drawn(qs(&said));
            });
        });
    }
}

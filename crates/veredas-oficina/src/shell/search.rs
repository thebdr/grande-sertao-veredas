//! Grep over logs at rest (C-261): the model's [`Search`] as a list model the Search pane draws,
//! fed by portal's search over logs at rest (C-094, its worker thread) over the project's logs as
//! portal's own project reader reads them. No session: every file is read where it lies.

use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QList, QModelIndex, QString, QStringList, QVariant};
use veredas_portal::grep::{self, Combine, GrepEvent, GrepHandle, GrepOptions, GrepPattern, GrepQuery, GrepScope, GrepStats, GrepStop};
use veredas_portal::project::{ActiveConfig, LogKind, LogSourceConfig};
use veredas_portal::{ActiveMode, FamilySpec};

use super::link;
use crate::search::{CAP, CONTEXT, End, HELD, Row, Search, Totals, html, pieces, shown};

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
        include!("cxx-qt-lib/qlist.h");
        type QList_i32 = cxx_qt_lib::QList<i32>;
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[base = QAbstractListModel]
        #[qproperty(QString, status)]
        #[qproperty(QString, refusal)]
        #[qproperty(QStringList, logs)]
        #[qproperty(QStringList, log_ids, cxx_name = "logIds")]
        #[qproperty(bool, searching)]
        #[qproperty(i32, matches)]
        #[qproperty(i32, first_selected, cxx_name = "firstSelected")]
        #[qproperty(i32, last_selected, cxx_name = "lastSelected")]
        type LogSearch = super::LogSearchRust;

        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &LogSearch, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn data(self: &LogSearch, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &LogSearch) -> QHash_i32_QByteArray;

        #[inherit]
        #[cxx_name = "beginResetModel"]
        unsafe fn begin_reset_model(self: Pin<&mut LogSearch>);
        #[inherit]
        #[cxx_name = "endResetModel"]
        unsafe fn end_reset_model(self: Pin<&mut LogSearch>);
        #[inherit]
        #[cxx_name = "beginInsertRows"]
        unsafe fn begin_insert_rows(self: Pin<&mut LogSearch>, parent: &QModelIndex, first: i32, last: i32);
        #[inherit]
        #[cxx_name = "endInsertRows"]
        unsafe fn end_insert_rows(self: Pin<&mut LogSearch>);
        #[inherit]
        #[cxx_name = "index"]
        fn index(self: &LogSearch, row: i32, column: i32, parent: &QModelIndex) -> QModelIndex;
        #[qsignal]
        #[inherit]
        #[cxx_name = "dataChanged"]
        fn data_changed(self: Pin<&mut LogSearch>, top_left: &QModelIndex, bottom_right: &QModelIndex, roles: &QList_i32);

        /// Read the logs of the project in `folder` (its TOML file stamped `veredas-project` at
        /// the folder's root) as portal's reader reads them; whether it could (if not, `refusal`
        /// says why).
        #[qinvokable]
        fn open(self: Pin<&mut LogSearch>, folder: &QString) -> bool;
        /// Search the project's logs (the project read again first), but those whose ids
        /// `left_out` names, a file two logs name searched once, for `patterns`,
        /// each negated where `negated` holds `true` at its place, combined by `combine` (`every`,
        /// `any`, `odd`), regular expressions unless `literal`, with or without case, whole words
        /// alone or not, with `before` and `after` lines of context (0 to 20), files that look
        /// binary searched only if `binary`. The search running is stopped first; whether this one
        /// started (if not, `refusal` says why, and the rows and the search running stay).
        #[qinvokable]
        fn search(
            self: Pin<&mut LogSearch>,
            left_out: &QStringList,
            patterns: &QStringList,
            negated: &QStringList,
            combine: &QString,
            literal: bool,
            case_sensitive: bool,
            whole_words: bool,
            before: i32,
            after: i32,
            binary: bool,
        ) -> bool;
        /// Stop the search running.
        #[qinvokable]
        fn stop(self: Pin<&mut LogSearch>);
        /// Select the rows `first` to `last`.
        #[qinvokable]
        fn select(self: Pin<&mut LogSearch>, first: i32, last: i32);
        /// The selected rows' lines put on the clipboard, exactly or as grep prints them; the text
        /// put there.
        #[qinvokable]
        fn copy(self: &LogSearch, as_grep: bool) -> QString;
    }

    impl cxx_qt::Threading for LogSearch {}
}

const KIND: i32 = 256;
const FILE: i32 = 257;
const NUMBER: i32 = 258;
const MATCHING: i32 = 259;
const PIECES: i32 = 260;
const MORE: i32 = 261;
const WHY: i32 = 262;
const MATCHES: i32 = 263;
const HTML: i32 = 264;

/// The most events handed to the window at once, and the longest a batch waits for more.
const BATCH: usize = 2_000;
const BATCH_WAIT: Duration = Duration::from_millis(100);

#[derive(Default)]
pub struct LogSearchRust {
    search: Search,
    /// The rows the view knows: the search's, up to the last batch told.
    known: usize,
    /// The project's folder and its logs as last read.
    folder: PathBuf,
    project_logs: Vec<LogSourceConfig>,
    /// The search running: its handle, its number (a batch of an earlier one is dropped), and what
    /// stopped it when the window did.
    handle: Option<Arc<GrepHandle>>,
    generation: u64,
    stopped_as: Option<End>,
    status: QString,
    refusal: QString,
    logs: QStringList,
    log_ids: QStringList,
    searching: bool,
    matches: i32,
    first_selected: i32,
    last_selected: i32,
}

fn qs(s: &str) -> QString {
    QString::from(s)
}

fn count(n: impl TryInto<i32>) -> i32 {
    n.try_into().unwrap_or(i32::MAX)
}

/// What a log reads, in words: its file, or its family's folder and pattern, each path shown from
/// the project's folder.
fn reads(log: &LogSourceConfig, folder: &Path) -> String {
    match &log.kind {
        LogKind::File { path } => shown(Path::new(path), folder),
        LogKind::Family { dir, pattern, recursive, .. } => {
            format!("{} / {pattern}{}", shown(Path::new(dir), folder), if *recursive { " (and its folders)" } else { "" })
        }
    }
}

/// A log's files as they stand now, in the order the log reads them.
fn files_of(log: &LogSourceConfig) -> Result<Vec<PathBuf>, String> {
    match &log.kind {
        LogKind::File { path } => Ok(vec![PathBuf::from(path)]),
        LogKind::Family { dir, pattern, date_format, active, recursive } => {
            let mode = match active {
                ActiveConfig::Newest => ActiveMode::NewestByOrder,
                ActiveConfig::Fixed(name) => ActiveMode::Fixed(name.clone()),
            };
            let spec = FamilySpec::new(dir, pattern, date_format.as_deref(), mode).map_err(|e| e.to_string())?.with_recursive(*recursive);
            match GrepScope::from_family(&spec).map_err(|e| e.to_string())? {
                GrepScope::Files(files) => Ok(files),
                GrepScope::Tree { .. } => Ok(Vec::new()),
            }
        }
    }
}

fn totals(stats: &GrepStats) -> Totals {
    Totals { searched: stats.files_searched, matched: stats.files_matched, matches: stats.matches, unread: stats.errors, binary: stats.skipped_binary }
}

impl qobject::LogSearch {
    fn row_count(&self, _parent: &QModelIndex) -> i32 {
        count(self.known)
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(row) = usize::try_from(index.row()).ok().filter(|&r| r < self.known).and_then(|r| self.search.rows().get(r)) else {
            return QVariant::default();
        };
        let text = |s: &str| QVariant::from(&qs(s));
        // Every role answered for every row, a row's own or its kind's default.
        let line = match row {
            Row::Line { number, matching, text: t, spans, .. } => Some((number, *matching, pieces(t, spans))),
            _ => None,
        };
        match role {
            KIND => text(match row {
                Row::File { .. } => "file",
                Row::Line { .. } => "line",
                Row::Break { .. } => "break",
                Row::Unread { .. } => "unread",
            }),
            FILE => text(match row {
                Row::File { file, .. } | Row::Line { file, .. } | Row::Break { file } => file,
                Row::Unread { place, .. } => place,
            }),
            NUMBER => text(&line.as_ref().map(|l| l.0.to_string()).unwrap_or_default()),
            MATCHING => QVariant::from(&line.as_ref().is_some_and(|l| l.1)),
            PIECES => text(&line.as_ref().map_or_else(|| "[]".to_string(), |l| serde_json::to_string(&(l.2).0).unwrap_or_default())),
            MORE => QVariant::from(&line.as_ref().map_or(0, |l| count((l.2).1))),
            HTML => text(&line.as_ref().map(|l| html(&(l.2).0)).unwrap_or_default()),
            WHY => text(match row {
                Row::Unread { why, .. } => why,
                _ => "",
            }),
            MATCHES => QVariant::from(&match row {
                Row::File { matches: Some(m), .. } => count(*m),
                _ => -1,
            }),
            _ => QVariant::default(),
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut roles = QHash::<QHashPair_i32_QByteArray>::default();
        for (role, name) in [(KIND, "kind"), (FILE, "file"), (NUMBER, "number"), (MATCHING, "matching"), (PIECES, "pieces"), (MORE, "more"), (WHY, "why"), (MATCHES, "matches"), (HTML, "html")] {
            roles.insert(role, QByteArray::from(name));
        }
        roles
    }

    /// The project's logs read again; why not, said.
    fn read_logs(mut self: Pin<&mut Self>, folder: &Path) -> Result<(), String> {
        let project = link::project_in(folder)?;
        let read = veredas_portal::project::load_file(&project).map_err(|e| format!("{}: {e}", shown(&project, folder)))?;
        let names: QStringList = read.logs.iter().map(|l| qs(&format!("{}: {}", l.display_name, reads(l, folder)))).collect();
        let ids: QStringList = read.logs.iter().map(|l| qs(&l.id)).collect();
        self.as_mut().rust_mut().folder = folder.to_path_buf();
        self.as_mut().rust_mut().project_logs = read.logs;
        self.as_mut().set_logs(names);
        self.as_mut().set_log_ids(ids);
        Ok(())
    }

    fn open(mut self: Pin<&mut Self>, folder: &QString) -> bool {
        // The folder kept whatever the reading says: a project put right is read at the next search.
        self.as_mut().rust_mut().folder = PathBuf::from(folder.to_string());
        match self.as_mut().read_logs(Path::new(&folder.to_string())) {
            Ok(()) => {
                let words = if self.project_logs.is_empty() { "the project names no log" } else { "" };
                self.as_mut().set_refusal(qs(words));
                true
            }
            Err(why) => {
                self.as_mut().set_logs(QStringList::default());
                self.as_mut().set_log_ids(QStringList::default());
                self.as_mut().rust_mut().project_logs = Vec::new();
                self.as_mut().set_refusal(qs(&why));
                false
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn search(
        mut self: Pin<&mut Self>,
        left_out: &QStringList,
        patterns: &QStringList,
        negated: &QStringList,
        combine: &QString,
        literal: bool,
        case_sensitive: bool,
        whole_words: bool,
        before: i32,
        after: i32,
        binary: bool,
    ) -> bool {
        let refuse = |mut this: Pin<&mut Self>, why: &str| {
            this.as_mut().set_refusal(qs(why));
            false
        };
        let folder = self.folder.clone();
        if let Err(why) = self.as_mut().read_logs(&folder) {
            return refuse(self, &why);
        }
        if self.project_logs.is_empty() {
            return refuse(self, "the project names no log");
        }
        // Every log the project names now, but those a person left out: a log added since the
        // list was read is searched, as its box shows it ticked.
        let left_out: Vec<String> = left_out.iter().map(|l| l.to_string()).collect();
        let chosen: Vec<String> = self.project_logs.iter().map(|l| l.id.clone()).filter(|id| !left_out.contains(id)).collect();
        if chosen.is_empty() {
            return refuse(self, "no log chosen");
        }
        let negated: Vec<bool> = negated.iter().map(|n| n.to_string() == "true").collect();
        let query_patterns: Vec<GrepPattern> = patterns
            .iter()
            .enumerate()
            .map(|(i, p)| GrepPattern { pattern: p.to_string(), negated: negated.get(i).copied().unwrap_or(false) })
            .filter(|p| !p.pattern.is_empty())
            .collect();
        if query_patterns.is_empty() {
            return refuse(self, "no pattern to search for");
        }
        let combine = match combine.to_string().as_str() {
            "any" => Combine::Or,
            "odd" => Combine::Xor,
            _ => Combine::And,
        };
        let query = GrepQuery { patterns: query_patterns, combine, literal, case_insensitive: !case_sensitive, whole_word: whole_words };
        let context = |n: i32| usize::try_from(n).unwrap_or(0).min(CONTEXT);
        let options = GrepOptions {
            context_before: context(before),
            context_after: context(after),
            max_file_size: None,
            search_binary: binary,
            max_matches_per_file: None,
            max_total_matches: Some(CAP),
        };
        // The chosen logs' files, in the project's order, each file once (a file two logs name,
        // a family's active member named as a log of its own, searched where it first comes); a
        // log whose files cannot be found said.
        let mut files = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut unfound = Vec::new();
        for log in self.project_logs.iter().filter(|l| chosen.contains(&l.id)) {
            match files_of(log) {
                Ok(f) => files.extend(f.into_iter().filter(|p| seen.insert(std::fs::canonicalize(p).unwrap_or_else(|_| p.clone())))),
                Err(why) => unfound.push((format!("log {}", log.display_name), why)),
            }
        }
        let started = match grep::search(GrepScope::Files(files), &query, options) {
            Ok(s) => s,
            Err(e) => return refuse(self, &e.to_string()),
        };
        // The search before stopped; its batches still on their way dropped by their number.
        if let Some(h) = self.as_mut().rust_mut().handle.take() {
            h.cancel();
        }
        let generation = self.generation + 1;
        let mut fresh = Search::new();
        for (place, why) in &unfound {
            fresh.unread(place, why);
        }
        // SAFETY: the rows change whole between the two calls.
        unsafe { self.as_mut().begin_reset_model() };
        self.as_mut().rust_mut().search = fresh;
        self.as_mut().rust_mut().known = unfound.len();
        unsafe { self.as_mut().end_reset_model() };
        self.as_mut().rust_mut().generation = generation;
        self.as_mut().rust_mut().stopped_as = None;
        self.as_mut().rust_mut().handle = Some(started.handle.clone());
        self.as_mut().set_first_selected(-1);
        self.as_mut().set_last_selected(-1);
        self.as_mut().set_matches(0);
        self.as_mut().set_refusal(QString::default());
        self.as_mut().set_searching(true);
        let said = self.search.said();
        self.as_mut().set_status(qs(&said));

        let thread = self.qt_thread();
        let handle = started.handle;
        let events = started.events;
        let worker = started.worker;
        std::thread::spawn(move || {
            let mut batch: Vec<GrepEvent> = Vec::new();
            let mut since = Instant::now();
            // The bytes of lines passed on; past HELD the search is stopped and nothing of its
            // files passed on but what could not be read and its end.
            let mut held = 0usize;
            let mut cut = false;
            loop {
                let ended = match events.recv_timeout(BATCH_WAIT) {
                    Ok(event) => {
                        let done = matches!(event, GrepEvent::Done(_));
                        // A line comes past HELD bytes already held: none taken from here on, and
                        // the search stopped. (The line that crosses HELD is taken whole.)
                        let keep = match &event {
                            GrepEvent::Line(l) if !cut => {
                                if held >= HELD {
                                    cut = true;
                                    handle.cancel();
                                    false
                                } else {
                                    held += l.text.len();
                                    true
                                }
                            }
                            GrepEvent::Done(_) | GrepEvent::FileError { .. } | GrepEvent::WalkError { .. } => true,
                            // A break opens a block whose lines would not be taken: none past 64 MiB.
                            GrepEvent::Break { .. } => !cut && held < HELD,
                            _ => !cut,
                        };
                        if keep {
                            batch.push(event);
                        }
                        done
                    }
                    Err(RecvTimeoutError::Timeout) => false,
                    Err(RecvTimeoutError::Disconnected) => true,
                };
                if ended || batch.len() >= BATCH || since.elapsed() >= BATCH_WAIT {
                    let taken = std::mem::take(&mut batch);
                    let stats = handle.stats();
                    if thread.queue(move |s| s.take(generation, taken, stats, cut)).is_err() {
                        handle.cancel();
                        break;
                    }
                    since = Instant::now();
                }
                if ended {
                    break;
                }
            }
            let _ = worker.join();
        });
        true
    }

    /// A batch of the search numbered `generation`: its rows told to the view, its totals, and its
    /// end once it came; `cut` once the lines held reached [`HELD`] bytes.
    fn take(mut self: Pin<&mut Self>, generation: u64, batch: Vec<GrepEvent>, stats: GrepStats, cut: bool) {
        if generation != self.generation {
            return;
        }
        let folder = self.folder.clone();
        let known = self.known;
        // Heads the view already knows whose files ended in this batch: told again.
        let mut heads_done = Vec::new();
        let mut ended = None;
        {
            let mut rust = self.as_mut().rust_mut();
            let search = &mut rust.search;
            for event in batch {
                match event {
                    GrepEvent::Line(l) => {
                        let spans = l.spans.iter().map(|s| (s.start, s.end)).collect();
                        search.line(&shown(&l.path, &folder), l.line_number, l.is_match, l.text, spans);
                    }
                    GrepEvent::Break { path } => {
                        search.gap(&shown(&path, &folder));
                    }
                    GrepEvent::FileDone { path, matches, .. } => {
                        if let Some(at) = search.file_done(&shown(&path, &folder), matches)
                            && at < known
                        {
                            heads_done.push(at);
                        }
                    }
                    GrepEvent::FileError { path, error } => search.unread(&shown(&path, &folder), &error),
                    GrepEvent::SkippedLarge { path, size } => search.unread(&shown(&path, &folder), &format!("past the size limit, {size} bytes")),
                    GrepEvent::WalkError { error } => search.unread("a folder", &error),
                    GrepEvent::Done(summary) => ended = Some(summary),
                }
            }
        }
        let total = self.search.rows().len();
        if total > self.known {
            let (first, last) = (count(self.known), count(total - 1));
            // SAFETY: the rows from `known` on are new; the view is told before it counts them.
            unsafe { self.as_mut().begin_insert_rows(&QModelIndex::default(), first, last) };
            self.as_mut().rust_mut().known = total;
            unsafe { self.as_mut().end_insert_rows() };
        }
        // A head the view knew whose file is done shows its count.
        for at in heads_done {
            let index = self.index(count(at), 0, &QModelIndex::default());
            self.as_mut().data_changed(&index, &index, &QList::default());
        }
        let mut totals_now = totals(&stats);
        if let Some(summary) = &ended {
            totals_now = totals(&summary.stats);
        }
        self.as_mut().rust_mut().search.set_totals(totals_now);
        self.as_mut().set_matches(count(totals_now.matches));
        if let Some(summary) = ended {
            let end = match summary.stopped {
                _ if cut => End::Full,
                GrepStop::Completed => End::Done,
                GrepStop::MatchCap => End::Capped,
                GrepStop::Cancelled => self.stopped_as.unwrap_or(End::Stopped),
            };
            self.as_mut().rust_mut().search.set_end(end, summary.elapsed_ms);
            self.as_mut().rust_mut().handle = None;
            self.as_mut().set_searching(false);
        }
        let said = self.search.said();
        self.as_mut().set_status(qs(&said));
    }

    fn stop(mut self: Pin<&mut Self>) {
        if let Some(h) = &self.handle {
            h.cancel();
        }
        if self.handle.is_some() && self.stopped_as.is_none() {
            self.as_mut().rust_mut().stopped_as = Some(End::Stopped);
        }
    }

    fn select(mut self: Pin<&mut Self>, first: i32, last: i32) {
        let (Ok(a), Ok(b)) = (usize::try_from(first), usize::try_from(last)) else {
            return;
        };
        let known = self.known;
        let (a, b) = (a.min(b), a.max(b));
        if a >= known {
            return;
        }
        let b = b.min(known - 1);
        self.as_mut().rust_mut().search.select(a, b);
        self.as_mut().set_first_selected(count(a));
        self.as_mut().set_last_selected(count(b));
    }

    fn copy(&self, as_grep: bool) -> QString {
        let text = qs(&self.search.copy(as_grep));
        if !text.is_empty() {
            // The one declaration of the clipboard's call, the logs' bridge's: two would link twice.
            super::trail::qobject::oficina_set_clipboard(&text);
        }
        text
    }
}

//! Log trailing (C-255): the model's [`Trail`] as a list model the logs pane draws, fed by a thread
//! that joins the project's portal instance (C-099), starting it when none runs, and reads each of
//! its logs' line streams (C-102) through portal's client.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::Duration;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QModelIndex, QString, QStringList, QVariant};
use veredas_portal::peer::{PeerLine, PeerLineEvent};
use veredas_portal::shared::{self, OpenOptions};

use crate::trail::{Entry, Filter, Line, Matched, Trail, drawn, utc};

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
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;
        include!("veredas-oficina/cpp/shell.h");
        /// Put the text on the system's clipboard as it is.
        fn oficina_set_clipboard(text: &QString);
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[base = QAbstractListModel]
        #[qproperty(QString, status)]
        #[qproperty(QStringList, sources)]
        #[qproperty(QStringList, rules)]
        #[qproperty(QStringList, streams)]
        #[qproperty(bool, trailing)]
        #[qproperty(bool, following)]
        #[qproperty(i32, unseen)]
        #[qproperty(i32, held)]
        #[qproperty(i32, hidden)]
        #[qproperty(i32, left)]
        #[qproperty(i32, capacity)]
        #[qproperty(i32, anchor_row, cxx_name = "anchorRow")]
        #[qproperty(i32, current_row, cxx_name = "currentRow")]
        type LogTrail = super::LogTrailRust;

        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &LogTrail, parent: &QModelIndex) -> i32;
        #[cxx_override]
        fn data(self: &LogTrail, index: &QModelIndex, role: i32) -> QVariant;
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &LogTrail) -> QHash_i32_QByteArray;

        #[inherit]
        #[cxx_name = "beginResetModel"]
        unsafe fn begin_reset_model(self: Pin<&mut LogTrail>);
        #[inherit]
        #[cxx_name = "endResetModel"]
        unsafe fn end_reset_model(self: Pin<&mut LogTrail>);
        #[inherit]
        #[cxx_name = "beginInsertRows"]
        unsafe fn begin_insert_rows(self: Pin<&mut LogTrail>, parent: &QModelIndex, first: i32, last: i32);
        #[inherit]
        #[cxx_name = "endInsertRows"]
        unsafe fn end_insert_rows(self: Pin<&mut LogTrail>);
        #[inherit]
        #[cxx_name = "beginRemoveRows"]
        unsafe fn begin_remove_rows(self: Pin<&mut LogTrail>, parent: &QModelIndex, first: i32, last: i32);
        #[inherit]
        #[cxx_name = "endRemoveRows"]
        unsafe fn end_remove_rows(self: Pin<&mut LogTrail>);

        /// Join the portal instance of the project in `folder` (its TOML file stamped
        /// `veredas-project` at the folder's root), starting it when none runs, and trail its logs.
        #[qinvokable]
        fn start(self: Pin<&mut LogTrail>, folder: &QString) -> bool;
        /// Stop following: lines go on arriving, counted.
        #[qinvokable]
        fn pause(self: Pin<&mut LogTrail>);
        /// Follow again from the newest line.
        #[qinvokable]
        fn resume(self: Pin<&mut LogTrail>);
        /// Show what the filter shows: `text` (with its case or not), `matched` (`all`, `matched`,
        /// `unmatched`, or `rule:` and a rule's name, so a rule may be named like a mode), `source`
        /// (a log's id, or empty for all).
        #[qinvokable]
        #[cxx_name = "setFilter"]
        fn set_filter(self: Pin<&mut LogTrail>, text: &QString, case_sensitive: bool, matched: &QString, source: &QString);
        /// Select the shown rows `first` to `last`: the selection is their lines, kept on them as
        /// rows come and go, and dropped when one of them no longer shows or another line comes to
        /// show among them.
        #[qinvokable]
        fn select(self: Pin<&mut LogTrail>, first: i32, last: i32);
        /// The selected lines put on the clipboard, exactly or with each line's arrival (UTC) and
        /// source before it; the text put there.
        #[qinvokable]
        fn copy(self: &LogTrail, context: bool) -> QString;
    }

    impl cxx_qt::Threading for LogTrail {}
}

const KIND: i32 = 256;
const SOURCE: i32 = 257;
const SEQ: i32 = 258;
const ARRIVAL: i32 = 259;
const STAMP: i32 = 260;
const TEXT: i32 = 261;
const RULES: i32 = 262;

/// A shown entry as the view knows it: its log, run, place, and whether it is a gap.
type Key = (String, u32, u64, bool);

fn keys(trail: &Trail) -> Vec<Key> {
    trail
        .shown()
        .map(|e| match e {
            Entry::Line(l) => (l.source.clone(), l.run, l.seq, false),
            Entry::Gap(g) => (g.source.clone(), g.run, g.from, true),
        })
        .collect()
}

/// The instance a trail joined, and the run its lines are.
#[derive(Clone, Debug)]
struct Joined {
    pid: u32,
    started_ms: i64,
    run: u32,
}

/// One change of the rows the view knows: `n` rows removed at a row, or rows inserted at one.
#[derive(Debug, PartialEq)]
enum Step {
    Remove { at: usize, n: usize },
    Insert { at: usize, keys: Vec<Key> },
}

/// How the rows the view knows (`before`) became the rows shown now (`after`), both in the trail's
/// order: runs of rows let go and runs of rows come, each at its place, the rows both hold keeping
/// their order (the trail inserts and lets go, never reorders); `None` if they do not, a filter's
/// change among them answered by a reset.
fn steps(before: &[Key], after: &[Key]) -> Option<Vec<Step>> {
    let in_after: HashSet<&Key> = after.iter().collect();
    let in_before: HashSet<&Key> = before.iter().collect();
    let (mut i, mut j, mut at) = (0, 0, 0);
    let mut out = Vec::new();
    while i < before.len() || j < after.len() {
        if i < before.len() && !in_after.contains(&before[i]) {
            let first = i;
            while i < before.len() && !in_after.contains(&before[i]) {
                i += 1;
            }
            out.push(Step::Remove { at, n: i - first });
        } else if j < after.len() && !in_before.contains(&after[j]) {
            let first = j;
            while j < after.len() && !in_before.contains(&after[j]) {
                j += 1;
            }
            out.push(Step::Insert { at, keys: after[first..j].to_vec() });
            at += j - first;
        } else if i < before.len() && j < after.len() && before[i] == after[j] {
            i += 1;
            j += 1;
            at += 1;
        } else {
            return None;
        }
    }
    Some(out)
}

pub struct LogTrailRust {
    trail: Trail,
    /// The rows the view knows, by key, and so how many it has.
    rows: Vec<Key>,
    /// Where each key sits among the rows shown now: a row's data, while the view is told the
    /// changes one by one (a row about to go has none).
    place: HashMap<Key, usize>,
    /// The instance last joined (its process and its start) and the run its lines came in: an
    /// instance joined again is the same run, read on after the last line held; another is the
    /// next run, its lines numbered from 0 again.
    joined: Option<Joined>,
    status: QString,
    /// The instance's logs, by id, and the rules that matched a line held, by name.
    sources: QStringList,
    rules: QStringList,
    /// Where each log's line stream last opened, for a test to read: the number it read on after
    /// (`-` for the stream's start), a space, the log's id.
    streams: QStringList,
    /// Where each log's line stream last opened.
    opened: std::collections::BTreeMap<String, Option<u64>>,
    trailing: bool,
    following: bool,
    unseen: i32,
    held: i32,
    hidden: i32,
    left: i32,
    /// How many lines the trail holds at most.
    capacity: i32,
    /// The selection: the line it began at, the line it ends at and every line between, by key;
    /// and the rows its ends are on now (-1 for none).
    selected: Option<Selection>,
    anchor_row: i32,
    current_row: i32,
}

impl Default for LogTrailRust {
    fn default() -> LogTrailRust {
        let trail = Trail::default();
        // What the trail itself holds at most, as the window shows it.
        let capacity = count(trail.capacity());
        LogTrailRust {
            trail,
            rows: Vec::new(),
            place: HashMap::new(),
            joined: None,
            status: QString::default(),
            sources: QStringList::default(),
            rules: QStringList::default(),
            streams: QStringList::default(),
            opened: std::collections::BTreeMap::new(),
            trailing: false,
            following: true,
            unseen: 0,
            held: 0,
            hidden: 0,
            left: 0,
            capacity,
            selected: None,
            anchor_row: -1,
            current_row: -1,
        }
    }
}

fn qs(s: &str) -> QString {
    QString::from(s)
}

fn list<'a>(items: impl IntoIterator<Item = &'a String>) -> QStringList {
    items.into_iter().map(|s| qs(s)).collect()
}

/// The lines a person selected: the one the selection began at, the one it ends at, and every
/// line shown from one to the other when it was made.
#[derive(Clone, Debug)]
struct Selection {
    anchor: Key,
    current: Key,
    lines: HashSet<Key>,
}

fn count(n: impl TryInto<i32>) -> i32 {
    n.try_into().unwrap_or(i32::MAX)
}

impl qobject::LogTrail {
    fn row_count(&self, _parent: &QModelIndex) -> i32 {
        count(self.rows.len())
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let entry = usize::try_from(index.row()).ok().and_then(|r| self.rows.get(r)).and_then(|k| self.place.get(k)).and_then(|&i| self.trail.shown_at(i));
        let Some(entry) = entry else { return QVariant::default() };
        match entry {
            Entry::Line(l) => match role {
                KIND => QVariant::from(&qs("line")),
                SOURCE => QVariant::from(&qs(&l.source)),
                SEQ => QVariant::from(&count(l.seq)),
                ARRIVAL => QVariant::from(&qs(&utc(l.arrival_ms))),
                STAMP => QVariant::from(&qs(&l.ts_ms.map(utc).unwrap_or_default())),
                0 | TEXT => QVariant::from(&qs(&drawn(&l.text))),
                RULES => QVariant::from(&qs(&l.rules.join(", "))),
                _ => QVariant::default(),
            },
            Entry::Gap(g) => match role {
                KIND => QVariant::from(&qs("gap")),
                SOURCE => QVariant::from(&qs(&g.source)),
                SEQ => QVariant::from(&count(g.from)),
                0 | TEXT => QVariant::from(&qs(&format!("lines {} to {} not received", g.from, g.to))),
                ARRIVAL | STAMP | RULES => QVariant::from(&QString::default()),
                _ => QVariant::default(),
            },
        }
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut roles = QHash::<QHashPair_i32_QByteArray>::default();
        for (role, name) in [(KIND, "kind"), (SOURCE, "source"), (SEQ, "seq"), (ARRIVAL, "arrival"), (STAMP, "stamp"), (TEXT, "text"), (RULES, "rules")] {
            roles.insert(role, QByteArray::from(name));
        }
        roles
    }

    /// The rows and the counts, from the trail as it now stands: rows let go and rows come
    /// announced at their places, so the view keeps its place and a paused one stays where it was
    /// whatever log a line comes from; any other change (a filter's) resets the rows.
    fn show(mut self: Pin<&mut Self>) {
        let after = keys(&self.trail);
        let root = QModelIndex::default();
        self.as_mut().rust_mut().place = after.iter().cloned().enumerate().map(|(i, k)| (k, i)).collect();
        match steps(&self.rows, &after) {
            Some(steps) => {
                for step in steps {
                    match step {
                        Step::Remove { at, n } => {
                            // SAFETY: the rows are taken away between the two calls.
                            unsafe { self.as_mut().begin_remove_rows(&root, count(at), count(at + n - 1)) };
                            self.as_mut().rust_mut().rows.drain(at..at + n);
                            unsafe { self.as_mut().end_remove_rows() };
                        }
                        Step::Insert { at, keys } => {
                            let n = keys.len();
                            // SAFETY: the rows are added between the two calls.
                            unsafe { self.as_mut().begin_insert_rows(&root, count(at), count(at + n - 1)) };
                            self.as_mut().rust_mut().rows.splice(at..at, keys);
                            unsafe { self.as_mut().end_insert_rows() };
                        }
                    }
                }
            }
            None => {
                // SAFETY: the rows change whole between the two calls.
                unsafe { self.as_mut().begin_reset_model() };
                self.as_mut().rust_mut().rows = after;
                unsafe { self.as_mut().end_reset_model() };
            }
        }
        let (held, hidden) = self.trail.counts();
        let (following, unseen, left) = (self.trail.following(), self.trail.unseen(), self.trail.left());
        let mut rules: Vec<String> = self.trail.entries().iter().filter_map(|e| if let Entry::Line(l) = e { Some(l.rules.clone()) } else { None }).flatten().collect();
        rules.sort();
        rules.dedup();
        self.as_mut().set_rules(list(&rules));
        self.as_mut().set_following(following);
        self.as_mut().set_unseen(count(unseen));
        self.as_mut().set_held(count(held));
        self.as_mut().set_hidden(count(hidden));
        self.as_mut().set_left(count(left));
        self.follow_selection();
    }

    /// Lines from the feed.
    fn arrive(mut self: Pin<&mut Self>, lines: Vec<Line>) {
        self.as_mut().rust_mut().trail.arrive(lines);
        self.show();
    }

    fn start(mut self: Pin<&mut Self>, folder: &QString) -> bool {
        if self.trailing {
            return true;
        }
        // What the trail holds of the instance last joined: the feed tells it from the next.
        let before = self.joined.clone().map(|j| {
            let lasts = self.trail.lasts(j.run);
            (j, lasts)
        });
        let project = match project_in(Path::new(&folder.to_string())) {
            Ok(p) => p,
            Err(why) => {
                self.as_mut().set_status(qs(&why));
                return false;
            }
        };
        self.as_mut().set_trailing(true);
        self.as_mut().set_status(qs(&format!("joining the portal instance of {}", project.display())));
        let thread = self.qt_thread();
        std::thread::spawn(move || feed(thread, project, before));
        true
    }

    fn pause(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().trail.pause();
        self.show();
    }

    fn resume(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().trail.resume();
        self.show();
    }

    fn set_filter(mut self: Pin<&mut Self>, text: &QString, case_sensitive: bool, matched: &QString, source: &QString) {
        let matched = matched.to_string();
        let matched = match (matched.as_str(), matched.strip_prefix("rule:")) {
            (_, Some(rule)) => Matched::Rule(rule.to_string()),
            ("matched", None) => Matched::Matched,
            ("unmatched", None) => Matched::Unmatched,
            _ => Matched::All,
        };
        let source = source.to_string();
        let filter = Filter { sources: if source.is_empty() { Vec::new() } else { vec![source] }, matched, text: text.to_string(), case_sensitive };
        self.as_mut().rust_mut().trail.set_filter(filter);
        self.show();
    }

    /// The selection's rows from where its lines are now; none if a line of it no longer shows,
    /// or a line it did not hold now shows between its ends.
    fn follow_selection(mut self: Pin<&mut Self>) {
        let rows = self.selected.as_ref().and_then(|sel| {
            let (a, b) = (*self.place.get(&sel.anchor)?, *self.place.get(&sel.current)?);
            let (lo, hi) = (a.min(b), a.max(b));
            // Every line of it shows, and nothing else between its ends.
            let whole = sel.lines.iter().all(|k| self.place.get(k).is_some_and(|r| (lo..=hi).contains(r))) && hi - lo + 1 == sel.lines.len();
            whole.then_some((a, b))
        });
        if rows.is_none() {
            self.as_mut().rust_mut().selected = None;
        }
        let (anchor, current) = rows.map_or((-1, -1), |(a, b)| (count(a), count(b)));
        self.as_mut().set_anchor_row(anchor);
        self.as_mut().set_current_row(current);
    }

    fn select(mut self: Pin<&mut Self>, first: i32, last: i32) {
        let row = |r: i32| usize::try_from(r).ok().filter(|&r| r < self.rows.len());
        let selected = row(first).zip(row(last)).map(|(a, b)| Selection {
            anchor: self.rows[a].clone(),
            current: self.rows[b].clone(),
            lines: self.rows[a.min(b)..=a.max(b)].iter().cloned().collect(),
        });
        self.as_mut().rust_mut().selected = selected;
        self.follow_selection();
    }

    /// A log's line stream opened, reading on after `after` (from its start for none).
    fn stream_opened(mut self: Pin<&mut Self>, log: String, after: Option<u64>) {
        self.as_mut().rust_mut().opened.insert(log, after);
        let streams: QStringList = self.opened.iter().map(|(log, after)| qs(&format!("{} {log}", after.map_or("-".to_string(), |a| a.to_string())))).collect();
        self.as_mut().set_streams(streams);
    }

    fn copy(&self, context: bool) -> QString {
        let (Ok(a), Ok(b)) = (usize::try_from(self.anchor_row.min(self.current_row)), usize::try_from(self.anchor_row.max(self.current_row))) else { return QString::default() };
        let rows: Vec<usize> = (a..=b).collect();
        let text = qs(&self.trail.copy(&rows, context));
        qobject::oficina_set_clipboard(&text);
        text
    }
}

/// The project file in `folder`: the TOML files at its root stamped `veredas-project` by core's
/// one header reader, the first by name; or why there is none.
fn project_in(folder: &Path) -> Result<PathBuf, String> {
    let entries = std::fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut found: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("toml")) && p.is_file())
        .filter(|p| {
            std::fs::read_to_string(p).ok().and_then(|t| veredas_core::schema::stamp(&t, "a TOML file").ok()).is_some_and(|s| s.format == "veredas-project")
        })
        .collect();
    found.sort();
    found.into_iter().next().ok_or_else(|| format!("no project file (a TOML file stamped veredas-project) in {}", folder.display()))
}

/// Portal's executable: beside Oficina's own, as a release ships them and a build folder holds them.
fn portal_exe() -> PathBuf {
    let name = if cfg!(windows) { "veredas-portal.exe" } else { "veredas-portal" };
    std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(name))).unwrap_or_else(|| PathBuf::from(name))
}

fn line_of(source: &str, run: u32, l: PeerLine) -> Line {
    Line { source: source.to_string(), run, seq: l.seq, arrival_ms: l.arrival_ms, ts_ms: l.stamp_ms, text: l.text, rules: l.rules }
}

/// The feed: join the instance, then read each log's line stream, opening it again after its
/// last place when it ends, until the instance goes.
fn feed(thread: cxx_qt::CxxQtThread<qobject::LogTrail>, project: PathBuf, before: Option<(Joined, std::collections::BTreeMap<String, u64>)>) {
    let say = {
        let thread = thread.clone();
        move |status: String, trailing: bool| {
            let _ = thread.queue(move |mut t| {
                t.as_mut().set_status(qs(&status));
                t.as_mut().set_trailing(trailing);
            });
        }
    };
    let rt = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
        Ok(rt) => rt,
        Err(e) => return say(format!("cannot start the portal client: {e}"), false),
    };
    rt.block_on(async move {
        let joined = match shared::open(&project, &portal_exe(), &OpenOptions::new("oficina")).await {
            Ok(j) => j,
            Err(e) => return say(format!("cannot join the portal instance: {e}"), false),
        };
        // The instance joined before (stalled, and its end said too soon) is the same run, each
        // log read on after its last line held; any other is the next run.
        let (pid, started_ms) = (joined.instance.pid, joined.instance.started_ms);
        let (run, lasts) = match before {
            Some((j, lasts)) if j.pid == pid && j.started_ms == started_ms => (j.run, lasts),
            Some((j, _)) => (j.run + 1, Default::default()),
            None => (0, Default::default()),
        };
        let _ = thread.queue(move |mut t| t.as_mut().rust_mut().joined = Some(Joined { pid, started_ms, run }));
        let logs: Vec<String> = match joined.client.snapshot().await {
            Ok(s) => s.sources.into_iter().filter(|s| s.kind == "log").map(|s| s.id).collect(),
            Err(e) => return say(format!("cannot read the instance's sources: {e}"), false),
        };
        {
            let ids = list(&logs);
            let _ = thread.queue(move |mut t| t.as_mut().set_sources(ids));
        }
        let named = if logs.is_empty() { String::new() } else { format!(" ({})", logs.join(", ")) };
        say(format!("trailing {}{named} of {} ({})", plural(logs.len()), project.display(), if joined.started_here { "started here" } else { "joined" }), true);
        for log in logs {
            let client = joined.client.clone();
            let thread = thread.clone();
            let mut after: Option<u64> = lasts.get(&log).copied();
            tokio::spawn(async move {
                loop {
                    if let Ok(mut stream) = client.log_stream(&log, after).await {
                        let (id, from) = (log.clone(), after);
                        let _ = thread.queue(move |t| t.stream_opened(id, from));
                        while let Ok(event) = stream.next_lines().await {
                            if let PeerLineEvent::Lines(lines) = event {
                                if let Some(last) = lines.last() {
                                    after = Some(last.seq);
                                }
                                let lines: Vec<Line> = lines.into_iter().map(|l| line_of(&log, run, l)).collect();
                                let _ = thread.queue(move |t| t.arrive(lines));
                            }
                        }
                    }
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            });
        }
        joined.membership.ended().await;
        say("the portal instance ended".to_string(), false);
    });
}

fn plural(n: usize) -> String {
    match n {
        0 => "no logs".to_string(),
        1 => "1 log".to_string(),
        n => format!("{n} logs"),
    }
}

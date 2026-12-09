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

/// A shown entry as the view knows it: its id in the trail.
type Key = u64;

/// Lines the feed left for the window (an instance's kept lines, served as a log's reading starts
/// or starts again, and lines read live), and whether the window is told to take them.
type Pending = std::sync::Arc<std::sync::Mutex<(Vec<Line>, Vec<Line>, bool)>>;

/// How the rows the view knows (`before`) became the rows shown now (`after`) when the trail only
/// let rows go at the front and took rows at the end, the common case: how many rows went, and how
/// many stayed. `None` otherwise (a row came before others, a filter changed), for [`steps`].
fn quick(before: &[Key], after: &[Key]) -> Option<(usize, usize)> {
    let cut = match after.first() {
        None => before.len(),
        Some(first) => before.iter().position(|k| k == first)?,
    };
    let kept = before.len() - cut;
    (after.len() >= kept && before[cut..] == after[..kept]).then_some((cut, kept))
}

/// The instance a trail joined, and the run its lines are.
#[derive(Clone, Debug)]
struct Joined {
    pid: u32,
    started_ms: i64,
    run: u32,
}

/// One change of the rows the view knows: `n` rows removed at a row, or `n` rows inserted at one;
/// with `from`, how many of the rows known before came ahead of it (the rows ahead being the first
/// `at` rows shown now).
#[derive(Debug, PartialEq)]
enum Step {
    Remove { at: usize, from: usize, n: usize },
    Insert { at: usize, from: usize, n: usize },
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
            out.push(Step::Remove { at, from: first, n: i - first });
        } else if j < after.len() && !in_before.contains(&after[j]) {
            let first = j;
            while j < after.len() && !in_before.contains(&after[j]) {
                j += 1;
            }
            out.push(Step::Insert { at, from: i, n: j - first });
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

/// The rows the view knows while it is told the changes one by one: the first `shown` rows shown
/// now, then the rows known before from `from` on (`rows`), whose place among the rows shown now
/// `place` holds (a row about to go has none).
struct Stepping {
    after: Vec<Key>,
    place: HashMap<Key, usize>,
    shown: usize,
    from: usize,
}

pub struct LogTrailRust {
    trail: Trail,
    /// The rows the view knows, by key, and so how many it has.
    rows: Vec<Key>,
    /// Lines from the feed not yet in the trail, and whether the window's thread is told to take
    /// them: batches that arrive while the window is busy are taken as one (the tenth round).
    pending: Pending,
    /// While the view is told the changes one by one, other than rows let go at the front and taken
    /// at the end: the rows as the view knows them at each change, never copied (C-255's thirteenth
    /// refute round). Otherwise a row's place among the rows is its place among the entries shown.
    stepping: Option<Stepping>,
    /// The instance last joined (its process and its start) and the run its lines came in: an
    /// instance joined again is the same run, read on after the last line held; another is the
    /// next run, its lines numbered from 0 again.
    joined: Option<Joined>,
    status: QString,
    /// The instance's logs, by id, and the rules that matched a line held, by name.
    sources: QStringList,
    rules: QStringList,
    /// Where each log's reading last started, for a test to read: the number it read on after
    /// (`-` for the log's start), a space, how many kept lines that read returned, a space, the
    /// log's id.
    streams: QStringList,
    /// Where each log's reading last started, and how many kept lines it read first.
    opened: std::collections::BTreeMap<String, (Option<u64>, usize)>,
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
            pending: Default::default(),
            stepping: None,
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
    /// How many rows the view knows.
    fn known(&self) -> usize {
        match &self.stepping {
            Some(s) => s.shown + self.rows.len().saturating_sub(s.from),
            None => self.rows.len(),
        }
    }

    fn row_count(&self, _parent: &QModelIndex) -> i32 {
        count(self.known())
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let row = usize::try_from(index.row()).ok().filter(|&r| r < self.known());
        let entry = row.and_then(|r| match &self.stepping {
            Some(s) if r < s.shown => Some(r),
            Some(s) => self.rows.get(s.from + r - s.shown).and_then(|k| s.place.get(k)).copied(),
            None => Some(r),
        });
        let entry = entry.and_then(|i| self.trail.shown_at(i));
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
        let after: Vec<Key> = self.trail.shown_ids().collect();
        let root = QModelIndex::default();
        // Rows let go at the front and taken at the end: between the two the rows left are the
        // first rows shown, a row's data its place.
        let fast = quick(&self.rows, &after).filter(|&(cut, _)| cut < self.rows.len() || self.rows.is_empty() || after.is_empty());
        if let Some((cut, kept)) = fast {
            if cut > 0 {
                // SAFETY: the rows are taken away between the two calls.
                unsafe { self.as_mut().begin_remove_rows(&root, 0, count(cut - 1)) };
                self.as_mut().rust_mut().rows.drain(..cut);
                unsafe { self.as_mut().end_remove_rows() };
            }
            if after.len() > kept {
                // SAFETY: the rows are added between the two calls.
                unsafe { self.as_mut().begin_insert_rows(&root, count(kept), count(after.len() - 1)) };
                self.as_mut().rust_mut().rows.extend_from_slice(&after[kept..]);
                unsafe { self.as_mut().end_insert_rows() };
            }
            return self.counted();
        }
        match steps(&self.rows, &after) {
            Some(steps) => {
                // Each change told with the rows as the view knows them then: the rows shown now
                // up to it, the rows known before after it; nothing copied, however many changes.
                let place = after.iter().copied().enumerate().map(|(i, k)| (k, i)).collect();
                self.as_mut().rust_mut().stepping = Some(Stepping { after, place, shown: 0, from: 0 });
                let at_step = |this: Pin<&mut Self>, shown: usize, from: usize| {
                    if let Some(s) = this.rust_mut().stepping.as_mut() {
                        (s.shown, s.from) = (shown, from);
                    }
                };
                for step in steps {
                    match step {
                        Step::Remove { at, from, n } => {
                            at_step(self.as_mut(), at, from);
                            // SAFETY: the rows are taken away between the two calls.
                            unsafe { self.as_mut().begin_remove_rows(&root, count(at), count(at + n - 1)) };
                            at_step(self.as_mut(), at, from + n);
                            unsafe { self.as_mut().end_remove_rows() };
                        }
                        Step::Insert { at, from, n } => {
                            at_step(self.as_mut(), at, from);
                            // SAFETY: the rows are added between the two calls.
                            unsafe { self.as_mut().begin_insert_rows(&root, count(at), count(at + n - 1)) };
                            at_step(self.as_mut(), at + n, from);
                            unsafe { self.as_mut().end_insert_rows() };
                        }
                    }
                }
                // The rows are the entries shown again, in order.
                if let Some(s) = self.as_mut().rust_mut().stepping.take() {
                    self.as_mut().rust_mut().rows = s.after;
                }
            }
            None => {
                // SAFETY: the rows change whole between the two calls.
                unsafe { self.as_mut().begin_reset_model() };
                self.as_mut().rust_mut().rows = after;
                unsafe { self.as_mut().end_reset_model() };
            }
        }
        self.counted();
    }

    /// The counts, the rules offered and the selection, from the trail as it now stands. A rule
    /// chosen stays offered while it is chosen, its lines let go or not (the tenth round).
    fn counted(mut self: Pin<&mut Self>) {
        let (held, hidden) = self.trail.counts();
        let (following, unseen, left) = (self.trail.following(), self.trail.unseen(), self.trail.left());
        let mut rules = self.trail.rules();
        if let Matched::Rule(chosen) = &self.trail.filter().matched
            && !rules.contains(chosen)
        {
            rules.push(chosen.clone());
            rules.sort();
        }
        self.as_mut().set_rules(list(&rules));
        self.as_mut().set_following(following);
        self.as_mut().set_unseen(count(unseen));
        self.as_mut().set_held(count(held));
        self.as_mut().set_hidden(count(hidden));
        self.as_mut().set_left(count(left));
        self.follow_selection();
    }

    /// Every line the feed has left for the window since it was last told: one batch, however many
    /// the feed made meanwhile, the kept lines first.
    fn take_pending(mut self: Pin<&mut Self>) {
        let (kept, live) = match self.pending.lock() {
            Ok(mut p) => {
                p.2 = false;
                (std::mem::take(&mut p.0), std::mem::take(&mut p.1))
            }
            Err(_) => return,
        };
        if kept.is_empty() && live.is_empty() {
            return;
        }
        if !kept.is_empty() {
            self.as_mut().rust_mut().trail.arrive_kept(kept);
        }
        if !live.is_empty() {
            self.as_mut().rust_mut().trail.arrive(live);
        }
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
        let pending = self.pending.clone();
        std::thread::spawn(move || feed(thread, project, before, pending));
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
            let at = |k: &Key| self.rows.iter().position(|r| r == k);
            let (a, b) = (at(&sel.anchor)?, at(&sel.current)?);
            let (lo, hi) = (a.min(b), a.max(b));
            // Every line of it shows, and nothing else between its ends.
            let whole = hi - lo + 1 == sel.lines.len() && self.rows[lo..=hi].iter().all(|k| sel.lines.contains(k));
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
            anchor: self.rows[a],
            current: self.rows[b],
            lines: self.rows[a.min(b)..=a.max(b)].iter().copied().collect(),
        });
        self.as_mut().rust_mut().selected = selected;
        self.follow_selection();
    }

    /// A log's reading started after `after` (from its start for none): `kept` kept lines read,
    /// then its line stream opened after them.
    fn stream_opened(mut self: Pin<&mut Self>, log: String, after: Option<u64>, kept: usize) {
        self.as_mut().rust_mut().opened.insert(log, (after, kept));
        let streams: QStringList = self.opened.iter().map(|(log, (after, kept))| qs(&format!("{} {kept} {log}", after.map_or("-".to_string(), |a| a.to_string())))).collect();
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

/// The feed: join the instance, then read each log: its kept lines after its last place (all of
/// them when it starts), then its line stream after them, read again so when the stream ends, until
/// the instance goes. The kept lines are left as kept, the stream's as live (C-255's sixteenth
/// refute round).
fn feed(thread: cxx_qt::CxxQtThread<qobject::LogTrail>, project: PathBuf, before: Option<(Joined, std::collections::BTreeMap<String, u64>)>, pending: Pending) {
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
            let pending = pending.clone();
            let mut after: Option<u64> = lasts.get(&log).copied();
            tokio::spawn(async move {
                // Left for the window, kept or live, which is told once until it takes them.
                let leave = |lines: Vec<PeerLine>, kept: bool| {
                    let tell = match pending.lock() {
                        Ok(mut p) => {
                            let to = if kept { &mut p.0 } else { &mut p.1 };
                            to.extend(lines.into_iter().map(|l| line_of(&log, run, l)));
                            !std::mem::replace(&mut p.2, true)
                        }
                        Err(_) => false,
                    };
                    if tell {
                        let _ = thread.queue(|t| t.take_pending());
                    }
                };
                loop {
                    let from = after;
                    if let Ok(kept) = client.log_lines(&log, after, None).await {
                        if let Some(last) = kept.lines.last() {
                            after = Some(last.seq);
                        }
                        let read = kept.lines.len();
                        if !kept.lines.is_empty() {
                            leave(kept.lines, true);
                        }
                        if let Ok(mut stream) = client.log_stream(&log, after).await {
                            let id = log.clone();
                            let _ = thread.queue(move |t| t.stream_opened(id, from, read));
                            while let Ok(event) = stream.next_lines().await {
                                if let PeerLineEvent::Lines(lines) = event {
                                    if let Some(last) = lines.last() {
                                        after = Some(last.seq);
                                    }
                                    leave(lines, false);
                                }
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

//! Log trailing's model (C-255; docs/oficina-plan.md, "Log trailing: what it reads"): the lines of a
//! project's log sources as portal serves them, held in arrival order across sources, followed or
//! paused, filtered, copied. No Qt: the window's view reads it through the bridge.
//!
//! A line is what portal reads and serves of it ([`Line`]): its source, portal's number for it in
//! that source (`seq`, dense from 0 at the session's start), when portal read it, the log's own
//! stamp if one parsed, its text, and the names of the rules that matched it (none for an unmatched
//! line); and the run it came in, the window's count of the instances it joined, since a session
//! started again numbers its lines from 0 again. The trail holds
//! at most [`Trail::capacity`] lines across sources, the oldest leaving first while it follows; a
//! stretch of a source's numbers that never arrived is held as a [`Gap`] where it belongs, until its
//! lines are fetched and fill it. A filter hides lines and never drops one.

use std::collections::{BTreeMap, HashMap, HashSet};

/// One line of a log source, as portal serves it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// The log source's id in the project.
    pub source: String,
    /// The run the line came in: the window's count of the instances it joined, from 0.
    pub run: u32,
    /// Portal's number for the line in its source, dense from 0 in its run.
    pub seq: u64,
    /// When portal read it, milliseconds since 1970 (UTC).
    pub arrival_ms: i64,
    /// The time the log's own stamp gives it (C-038), milliseconds since 1970, if one parsed.
    pub ts_ms: Option<i64>,
    /// The line as read and decoded, its line ending gone.
    pub text: String,
    /// The names of the rules that matched it, in the project's order; empty for an unmatched line.
    pub rules: Vec<String>,
}

/// A stretch of a source's lines that never arrived: from `from` to `to`, both included.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gap {
    pub source: String,
    pub run: u32,
    pub from: u64,
    pub to: u64,
}

/// What the trail holds, in order: a line, or where a source's lines are missing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Line(Line),
    Gap(Gap),
}

impl Entry {
    fn source(&self) -> &str {
        match self {
            Entry::Line(l) => &l.source,
            Entry::Gap(g) => &g.source,
        }
    }

    fn run(&self) -> u32 {
        match self {
            Entry::Line(l) => l.run,
            Entry::Gap(g) => g.run,
        }
    }
}

/// Which lines the rules decide to show.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Matched {
    /// Every line.
    #[default]
    All,
    /// Lines some rule matched.
    Matched,
    /// Lines no rule matched.
    Unmatched,
    /// Lines the named rule matched.
    Rule(String),
}

/// What the trail shows of what it holds. A gap shows while its source shows.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Filter {
    /// The sources shown; empty, every source.
    pub sources: Vec<String>,
    pub matched: Matched,
    /// Text a shown line holds; empty, any.
    pub text: String,
    /// Whether the text is matched with its case; otherwise case is set aside ([`folded`]).
    pub case_sensitive: bool,
}

/// Text with its case set aside: each character by itself as Unicode lowers it, and a letter's
/// other forms as that letter (a final sigma as a sigma, the long s as an s, the Greek symbol forms
/// and the micro sign as their letters, the old Cyrillic forms as theirs, a Greek letter with
/// dialytika and tonos and the ligature ſt as their other code points): Unicode's simple case
/// folding, character for character. `İ`, which simple folding leaves alone (only Turkish folds
/// it, to `i`), stays itself rather than lowering to two characters. Character by character, so a text holding another holds it folded too: a
/// filter with case set aside shows every line the same filter with its case shows (a whole
/// string's lower case would write a sigma ending a word as final, and miss `ΟΔΟΣ` in `ΟΔΟΣΚ`).
pub fn folded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c == 'İ' {
            out.push(c);
            continue;
        }
        out.extend(c.to_lowercase().map(letter));
    }
    out
}

/// A lowered character's letter, for the forms Unicode's simple case folding joins to another.
fn letter(c: char) -> char {
    match c {
        'ς' => 'σ',
        'ſ' => 's',
        'ϐ' => 'β',
        'ϑ' => 'θ',
        'ϕ' => 'φ',
        'ϖ' => 'π',
        'ϰ' => 'κ',
        'ϱ' => 'ρ',
        'ϵ' => 'ε',
        'ẛ' => 'ṡ',
        '\u{345}' | '\u{1fbe}' => 'ι',
        'µ' => 'μ',
        '\u{1c80}' => 'в',
        '\u{1c81}' => 'д',
        '\u{1c82}' => 'о',
        '\u{1c83}' => 'с',
        '\u{1c84}' | '\u{1c85}' => 'т',
        '\u{1c86}' => 'ъ',
        '\u{1c87}' => 'ѣ',
        '\u{1c88}' => 'ꙋ',
        '\u{1fd3}' => '\u{390}',
        '\u{1fe3}' => '\u{3b0}',
        '\u{fb05}' => '\u{fb06}',
        c => c,
    }
}

impl Filter {
    fn shows_source(&self, source: &str) -> bool {
        self.sources.is_empty() || self.sources.iter().any(|s| s == source)
    }

    /// Whether the entry shows under this filter.
    pub fn shows(&self, entry: &Entry) -> bool {
        if !self.shows_source(entry.source()) {
            return false;
        }
        let Entry::Line(line) = entry else { return true };
        let rules = match &self.matched {
            Matched::All => true,
            Matched::Matched => !line.rules.is_empty(),
            Matched::Unmatched => line.rules.is_empty(),
            Matched::Rule(r) => line.rules.iter().any(|x| x == r),
        };
        if !rules {
            return false;
        }
        if self.text.is_empty() {
            return true;
        }
        if self.case_sensitive { line.text.contains(&self.text) } else { folded(&line.text).contains(&folded(&self.text)) }
    }
}

/// What the trail keeps beside each entry: its id (the window's rows are known by it), whether the
/// filter shows it, and whether it arrived while paused (a line; a new line counted while shown).
#[derive(Clone, Copy, Debug)]
struct Mark {
    id: u64,
    shown: bool,
    fresh: bool,
}

/// How lines come to the trail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Taken {
    /// Read as they come on a log's stream.
    Live,
    /// An instance's kept lines, served as a log's reading starts or starts again.
    Kept,
    /// Fetched from an instance's kept lines (a page back).
    Fetched,
}

/// How lines sort among each other: by arrival, then log, run and number (a run started again
/// numbers its lines from 0 again, after the last run's).
fn order(l: &Line) -> (i64, &str, u32, u64) {
    (l.arrival_ms, l.source.as_str(), l.run, l.seq)
}

/// The lines of a project's log sources as the window holds them. Each arrival costs work in
/// proportion to what arrived, not to what is held (C-255's tenth refute round): what the filter
/// says of an entry is kept beside it, the filter's text folded once, the lines held indexed, and
/// the rules of the lines held counted.
#[derive(Clone, Debug)]
pub struct Trail {
    entries: Vec<Entry>,
    marks: Vec<Mark>,
    next_id: u64,
    capacity: usize,
    following: bool,
    /// Lines that left the front for the capacity.
    left: u64,
    /// Per source and run, the highest number held or known missing.
    last: BTreeMap<(String, u32), u64>,
    /// Per source, the stamp of its line read last (placed after its others, of any run), held or
    /// let go: a stamp gone back is judged against it (C-255's fourteenth refute round).
    read: HashMap<String, i64>,
    /// The newest stamp of a line read (live or kept) since the clock last stepped back, and the
    /// first id given since: an entry of a lower id was held before the step, and no line read
    /// after it goes before one (the fifteenth round).
    newest: Option<i64>,
    floor: u64,
    filter: Filter,
    /// The filter's text as lines are searched for it: folded unless the case is asked.
    needle: String,
    /// The entries the filter shows, by their place in `entries`.
    shown: Vec<usize>,
    /// The lines held, by log: their runs and numbers.
    held: HashMap<String, HashSet<(u32, u64)>>,
    lines: usize,
    /// The rules that read a line held, and how many lines each read.
    rules: BTreeMap<String, usize>,
}

/// How many lines the window holds across sources (docs/oficina-plan.md).
pub const CAPACITY: usize = 50_000;

/// How far, in milliseconds, a line read live may be stamped before the newest line read from any
/// log and still be placed by its stamp (a batch of one log late behind another's): further back,
/// the clock stepped back, and the line goes last (C-255's fifteenth refute round). An instance's
/// kept lines go by their stamps however far back (the sixteenth).
pub const LATE: i64 = 10_000;

impl Default for Trail {
    fn default() -> Trail {
        Trail::with_capacity(CAPACITY)
    }
}

impl Trail {
    /// A trail holding at most `capacity` lines (at least one).
    pub fn with_capacity(capacity: usize) -> Trail {
        Trail {
            entries: Vec::new(),
            marks: Vec::new(),
            next_id: 0,
            capacity: capacity.max(1),
            following: true,
            left: 0,
            last: BTreeMap::new(),
            read: HashMap::new(),
            newest: None,
            floor: 0,
            filter: Filter::default(),
            needle: String::new(),
            shown: Vec::new(),
            held: HashMap::new(),
            lines: 0,
            rules: BTreeMap::new(),
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Every entry held, in order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The entries the filter shows, in order.
    pub fn shown(&self) -> impl Iterator<Item = &Entry> {
        self.shown.iter().map(|&i| &self.entries[i])
    }

    /// The ids of the entries the filter shows, in order: an entry's id is its own while it is
    /// held, never another's.
    pub fn shown_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.shown.iter().map(|&i| self.marks[i].id)
    }

    /// How many entries the filter shows.
    pub fn shown_count(&self) -> usize {
        self.shown.len()
    }

    /// The shown entry at `row`.
    pub fn shown_at(&self, row: usize) -> Option<&Entry> {
        self.shown.get(row).map(|&i| &self.entries[i])
    }

    /// How many lines are held and how many of them the filter hides.
    pub fn counts(&self) -> (usize, usize) {
        let shown = self.shown.iter().filter(|&&i| matches!(self.entries[i], Entry::Line(_))).count();
        (self.lines, self.lines - shown)
    }

    /// The rules that read a line held, by name.
    pub fn rules(&self) -> Vec<String> {
        self.rules.keys().cloned().collect()
    }

    pub fn following(&self) -> bool {
        self.following
    }

    /// The lines that arrived since the trail was paused, held, that the filter shows now: a
    /// filter changed meanwhile counts them again.
    pub fn unseen(&self) -> u64 {
        let n = self.shown.iter().filter(|&&i| self.marks[i].fresh).count();
        u64::try_from(n).unwrap_or(u64::MAX)
    }

    /// Lines that left the front of the trail for its capacity.
    pub fn left(&self) -> u64 {
        self.left
    }

    /// Stop following: lines go on arriving, counted.
    pub fn pause(&mut self) {
        self.following = false;
    }

    /// Follow again from the newest line.
    pub fn resume(&mut self) {
        self.following = true;
        for m in &mut self.marks {
            m.fresh = false;
        }
        self.trim();
        self.set_shown();
    }

    /// The highest place held or known missing of each log in `run`: where a stream of that run,
    /// opened again, reads on from.
    pub fn lasts(&self, run: u32) -> BTreeMap<String, u64> {
        self.last.iter().filter(|((_, r), _)| *r == run).map(|((source, _), seq)| (source.clone(), *seq)).collect()
    }

    pub fn filter(&self) -> &Filter {
        &self.filter
    }

    /// Show what `filter` shows; nothing held changes.
    pub fn set_filter(&mut self, filter: Filter) {
        self.needle = if filter.case_sensitive { filter.text.clone() } else { folded(&filter.text) };
        self.filter = filter;
        for i in 0..self.entries.len() {
            self.marks[i].shown = self.shows(&self.entries[i]);
        }
        self.set_shown();
    }

    /// Whether the filter shows the entry, its text sought as the filter's folded once.
    fn shows(&self, entry: &Entry) -> bool {
        let f = &self.filter;
        if !f.shows_source(entry.source()) {
            return false;
        }
        let Entry::Line(line) = entry else { return true };
        let rules = match &f.matched {
            Matched::All => true,
            Matched::Matched => !line.rules.is_empty(),
            Matched::Unmatched => line.rules.is_empty(),
            Matched::Rule(r) => line.rules.iter().any(|x| x == r),
        };
        rules && (self.needle.is_empty() || if f.case_sensitive { line.text.contains(&self.needle) } else { folded(&line.text).contains(&self.needle) })
    }

    /// Lines as they arrive from a source's stream. A line already held is not held twice; a
    /// source's numbers that jump leave a gap before the line; a line older than the trail's
    /// newest of its source fills its gap or goes before the source's first line held.
    ///
    /// Each line lands where it would arriving alone, and the lines that go after their log's last
    /// line in its order are placed together ([`Trail::merge`]): one pass from the back over the
    /// rows after the first of them, those rows moved once, however the logs' lines interleave
    /// (C-255's thirteenth refute round). A line whose stamp went back against its log's last line,
    /// or that sorts before that line, and a line older than its log's newest, are placed each by
    /// itself, the lines before it in the arrival placed first.
    pub fn arrive(&mut self, lines: impl IntoIterator<Item = Line>) {
        self.take(lines.into_iter().collect(), Taken::Live);
    }

    /// The lines an instance kept of a log, served as its reading starts or starts again (the
    /// window joining an instance that has been reading, or reading on after its last place):
    /// taken as [`Trail::arrive`] takes lines, but placed by their stamps however far behind
    /// another log's they are, their logs' kept lines coming one log at a time (C-255's sixteenth
    /// refute round).
    pub fn arrive_kept(&mut self, lines: impl IntoIterator<Item = Line>) {
        self.take(lines.into_iter().collect(), Taken::Kept);
    }

    /// Lines fetched from portal's kept lines (newest first or in any order): they fill gaps and
    /// go before what is held of their source; none is counted as unseen.
    pub fn fill(&mut self, lines: impl IntoIterator<Item = Line>) {
        let mut lines: Vec<Line> = lines.into_iter().collect();
        lines.sort_by_key(|l| l.seq);
        self.take(lines, Taken::Fetched);
    }

    /// Lines taken in, in their order, as [`Trail::arrive`] tells.
    fn take(&mut self, lines: Vec<Line>, how: Taken) {
        // A line read while paused counts as unseen; one fetched does not.
        let fresh = how != Taken::Fetched && !self.following;
        let live = how == Taken::Live;
        let mut tails = self.tails(lines.iter().map(|l| l.source.as_str()));
        let mut merged: Vec<(Option<Gap>, Line)> = Vec::new();
        let mut taken: HashSet<(String, u32, u64)> = HashSet::new();
        for line in lines {
            if self.holds(&line) || taken.contains(&(line.source.clone(), line.run, line.seq)) {
                continue;
            }
            let stream = (line.source.clone(), line.run);
            let last = self.last.get(&stream).copied();
            if last.is_some_and(|last| line.seq <= last) {
                self.merge(std::mem::take(&mut merged), fresh);
                taken.clear();
                let source = line.source.clone();
                self.insert_older(line);
                tails.extend(self.tails(std::iter::once(source.as_str())));
                continue;
            }
            let tail = tails.get(&line.source).copied().flatten();
            // A stamp gone back against its own log's last line read (the clock stepped back
            // between two reads), that line held or let go, or one read live further back than
            // `LATE` behind the newest line read from any log (a quiet log's, or one with nothing
            // read yet: the fifteenth round; an instance's kept lines, served a log at a time, go
            // by their stamps: the sixteenth): the line just read goes last; after the latter, no
            // line read goes before the entries held until then.
            let all_back = live && self.newest.is_some_and(|newest| newest - line.arrival_ms > LATE);
            let stepped_back = all_back || self.read.get(&line.source).is_some_and(|&ms| ms > line.arrival_ms);
            if all_back {
                self.merge(std::mem::take(&mut merged), fresh);
                taken.clear();
                self.floor = self.next_id + 1;
                self.newest = Some(line.arrival_ms);
            } else if how != Taken::Fetched {
                self.newest = Some(self.newest.map_or(line.arrival_ms, |n| n.max(line.arrival_ms)));
            }
            let after_its_log = tail.is_none_or(|(ms, run, seq)| (ms, run, seq) < (line.arrival_ms, line.run, line.seq));
            // A source's first line held needs no gap before it: what came before is older than
            // the trail, read back by paging.
            let gap = last.filter(|&last| line.seq > last + 1).map(|last| Gap { source: line.source.clone(), run: line.run, from: last + 1, to: line.seq - 1 });
            tails.insert(line.source.clone(), Some((line.arrival_ms, line.run, line.seq)));
            self.read.insert(line.source.clone(), line.arrival_ms);
            self.last.insert(stream, line.seq);
            if stepped_back || !after_its_log {
                self.merge(std::mem::take(&mut merged), fresh);
                taken.clear();
                let at = if stepped_back { self.entries.len() } else { self.place_newer(&line) };
                let mut new: Vec<Entry> = gap.map(Entry::Gap).into_iter().collect();
                new.push(Entry::Line(line));
                self.put(at..at, new, fresh);
            } else {
                taken.insert((line.source.clone(), line.run, line.seq));
                merged.push((gap, line));
            }
        }
        self.merge(merged, fresh);
        self.trim();
        self.set_shown();
    }

    /// Each named log's last line in the trail's order, of any run: its arrival, run and number;
    /// none for a log with no line held. One pass from the back, ending when every log is found.
    fn tails<'a>(&self, sources: impl Iterator<Item = &'a str>) -> HashMap<String, Option<(i64, u32, u64)>> {
        let mut out: HashMap<String, Option<(i64, u32, u64)>> = HashMap::new();
        for s in sources {
            if !out.contains_key(s) {
                out.insert(s.to_string(), None);
            }
        }
        let mut left = out.len();
        for e in self.entries.iter().rev() {
            if left == 0 {
                break;
            }
            if let Entry::Line(l) = e
                && let Some(t) = out.get_mut(&l.source)
                && t.is_none()
            {
                *t = Some((l.arrival_ms, l.run, l.seq));
                left -= 1;
            }
        }
        out
    }

    /// Lines that each sort after their log's last line, each with the gap before it, placed at
    /// once: each after the last line held that sorts before it (a gap staying with the line after
    /// it), never before an entry held before the clock last stepped back, as
    /// [`Trail::place_newer`] places one, and lines landing at one place in their order.
    /// The places are read in one pass from the back, the lines taken from the newest, and the
    /// rows after the first place moved once.
    fn merge(&mut self, mut lines: Vec<(Option<Gap>, Line)>, fresh: bool) {
        if lines.is_empty() {
            return;
        }
        lines.sort_by(|a, b| order(&a.1).cmp(&order(&b.1)));
        let mut places = vec![0; lines.len()];
        let mut at = self.entries.len();
        for (j, (_, line)) in lines.iter().enumerate().rev() {
            let k = order(line);
            while at > 0 && self.marks[at - 1].id >= self.floor && !matches!(&self.entries[at - 1], Entry::Line(l) if order(l) <= k) {
                at -= 1;
            }
            places[j] = at;
        }
        let first = places[0];
        let mut old = self.entries.split_off(first).into_iter().zip(self.marks.split_off(first));
        let mut i = first;
        for ((gap, line), place) in lines.into_iter().zip(places) {
            for (e, m) in old.by_ref().take(place - i) {
                self.entries.push(e);
                self.marks.push(m);
            }
            i = place;
            for e in gap.map(Entry::Gap).into_iter().chain([Entry::Line(line)]) {
                let m = self.hold(&e, fresh);
                self.entries.push(e);
                self.marks.push(m);
            }
        }
        for (e, m) in old {
            self.entries.push(e);
            self.marks.push(m);
        }
    }

    fn holds(&self, line: &Line) -> bool {
        self.held.get(&line.source).is_some_and(|s| s.contains(&(line.run, line.seq)))
    }

    /// The entries `new` in place of those at `gone`, each marked (a line arrived while paused,
    /// `fresh`), the index of lines held and the rules' counts kept.
    fn put(&mut self, gone: std::ops::Range<usize>, new: Vec<Entry>, fresh: bool) {
        let marks: Vec<Mark> = new.iter().map(|e| self.hold(e, fresh)).collect();
        let removed: Vec<Entry> = self.entries.splice(gone.clone(), new).collect();
        self.marks.splice(gone, marks);
        for e in removed {
            self.forget(e);
        }
    }

    /// An entry about to be held: its mark (a new id; a line arrived while paused, `fresh`), and
    /// a line in the index of lines held and the rules' counts.
    fn hold(&mut self, e: &Entry, fresh: bool) -> Mark {
        self.next_id += 1;
        if let Entry::Line(l) = e {
            self.held.entry(l.source.clone()).or_default().insert((l.run, l.seq));
            self.lines += 1;
            for r in &l.rules {
                *self.rules.entry(r.clone()).or_default() += 1;
            }
        }
        Mark { id: self.next_id, shown: self.shows(e), fresh: fresh && matches!(e, Entry::Line(_)) }
    }

    /// An entry no longer held: out of the index of lines held and the rules' counts.
    fn forget(&mut self, e: Entry) {
        let Entry::Line(l) = e else { return };
        if let Some(s) = self.held.get_mut(&l.source) {
            s.remove(&(l.run, l.seq));
        }
        self.lines -= 1;
        for r in l.rules {
            if let Some(n) = self.rules.get_mut(&r) {
                *n -= 1;
                if *n == 0 {
                    self.rules.remove(&r);
                }
            }
        }
    }

    /// A line numbered at or below the newest held of its source: into its gap (which shrinks or
    /// splits around it), or, older than what is held of its source, after the source's lower
    /// numbers and its earlier runs' entries and before its first higher one and its later runs'
    /// (C-255's fourteenth refute round), among other sources by arrival; the hole between it and
    /// that higher one, if any, held as a gap (the one there grown down to it, or a new one before
    /// that line: C-255's twelfth refute round).
    fn insert_older(&mut self, line: Line) {
        let in_gap = self.entries.iter().position(|e| matches!(e, Entry::Gap(g) if g.source == line.source && g.run == line.run && g.from <= line.seq && line.seq <= g.to));
        if let Some(i) = in_gap {
            let Entry::Gap(g) = self.entries[i].clone() else { return };
            let mut new = Vec::new();
            if g.from < line.seq {
                new.push(Entry::Gap(Gap { source: g.source.clone(), run: g.run, from: g.from, to: line.seq - 1 }));
            }
            let after = line.seq + 1;
            new.push(Entry::Line(line));
            if after <= g.to {
                new.push(Entry::Gap(Gap { source: g.source, run: g.run, from: after, to: g.to }));
            }
            self.put(i..i + 1, new, false);
            return;
        }
        let higher = |e: &Entry| match e {
            Entry::Line(l) => l.source == line.source && l.run == line.run && l.seq > line.seq,
            Entry::Gap(g) => g.source == line.source && g.run == line.run && g.from > line.seq,
        };
        let first = self.entries.iter().position(higher).unwrap_or(self.entries.len());
        // Between its log's entries before it (an earlier run's, its own run's lower numbers) and
        // after it (a later run's, its run's first higher).
        let later = self.entries.iter().position(|e| e.source() == line.source && e.run() > line.run).unwrap_or(self.entries.len());
        let ceiling = first.min(later);
        let before = |e: &Entry| {
            e.source() == line.source
                && match e {
                    Entry::Line(l) => l.run < line.run || (l.run == line.run && l.seq < line.seq),
                    Entry::Gap(g) => g.run < line.run || (g.run == line.run && g.to < line.seq),
                }
        };
        let floor = self.entries[..ceiling].iter().rposition(before).map_or(0, |i| i + 1);
        let k = order(&line);
        let at = self.entries[floor..ceiling].iter().position(|e| matches!(e, Entry::Line(l) if order(l) > k)).map_or(ceiling, |p| floor + p);
        // The places between it and its source's first higher entry: a gap.
        let hole = |to: u64| Gap { source: line.source.clone(), run: line.run, from: line.seq + 1, to };
        let gap = match self.entries.get(first) {
            Some(Entry::Gap(g)) if g.from > line.seq + 1 => Some((first..first + 1, hole(g.to))),
            Some(Entry::Line(l)) if l.seq > line.seq + 1 => Some((first..first, hole(l.seq - 1))),
            _ => None,
        };
        if let Some((there, gap)) = gap {
            self.put(there, vec![Entry::Gap(gap)], false);
        }
        self.put(at..at, vec![Entry::Line(line)], false);
    }

    /// Where a newer line goes: after every line that sorts before it ([`order`]), never before
    /// its own log's lines, of any run, nor before an entry held before the clock last stepped
    /// back, searched from the back (lines mostly arrive in order); a gap stays with the line
    /// after it.
    fn place_newer(&self, line: &Line) -> usize {
        let k = order(line);
        let mut at = self.entries.len();
        while at > 0 && self.marks[at - 1].id >= self.floor {
            match &self.entries[at - 1] {
                Entry::Line(l) if l.source == line.source || order(l) <= k => break,
                _ => at -= 1,
            }
        }
        at
    }

    /// While following, the oldest lines leave until the trail holds its capacity; while paused,
    /// up to twice that, so what a person is reading does not leave under their eyes.
    fn trim(&mut self) {
        let limit = if self.following { self.capacity } else { self.capacity.saturating_mul(2) };
        let mut lines = self.lines;
        let mut cut = 0;
        while lines > limit && cut < self.entries.len() {
            if matches!(self.entries[cut], Entry::Line(_)) {
                lines -= 1;
                self.left += 1;
            }
            cut += 1;
        }
        // A gap left at the front belongs to no line held any more.
        while cut < self.entries.len() && matches!(self.entries[cut], Entry::Gap(_)) {
            cut += 1;
        }
        if cut > 0 {
            self.put(0..cut, Vec::new(), false);
        }
    }

    fn set_shown(&mut self) {
        self.shown = (0..self.entries.len()).filter(|&i| self.marks[i].shown).collect();
    }

    /// The shown lines at `rows` as text to copy: each line's text exactly, one a line, in the
    /// trail's order; with `context`, each preceded by its arrival time (UTC) and its source. A
    /// gap copies as the numbers missing.
    pub fn copy(&self, rows: &[usize], context: bool) -> String {
        let mut rows: Vec<usize> = rows.iter().copied().filter(|&r| r < self.shown.len()).collect();
        rows.sort_unstable();
        rows.dedup();
        let mut out = String::new();
        for r in rows {
            match self.shown_at(r) {
                Some(Entry::Line(l)) if context => out.push_str(&format!("{} {} {}\n", utc(l.arrival_ms), l.source, l.text)),
                Some(Entry::Line(l)) => {
                    out.push_str(&l.text);
                    out.push('\n');
                }
                Some(Entry::Gap(g)) => out.push_str(&format!("[{}: lines {} to {} not received]\n", g.source, g.from, g.to)),
                None => {}
            }
        }
        out
    }
}

/// A line's text as drawn: every character as itself, a C0 control character other than a tab (an
/// escape among them) as its picture (U+2400 and on, `␛` for ESC), DEL as `␡`, a C1 control
/// character (U+0080 to U+009F: NEL, the 8-bit CSI) as its number between angle brackets
/// (`⟨U+009B⟩`, Unicode drawing no picture for them), and a tab kept as a tab, so a terminal's
/// escapes show and act on nothing (the review's entry 34).
pub fn drawn(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\t' => out.push('\t'),
            c if (c as u32) < 0x20 => out.push(char::from_u32(0x2400 + c as u32).unwrap_or('\u{fffd}')),
            '\u{7f}' => out.push('\u{2421}'),
            c if ('\u{80}'..='\u{9f}').contains(&c) => out.push_str(&format!("\u{27e8}U+{:04X}\u{27e9}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Milliseconds since 1970 as UTC, `2026-12-09T10:00:00.123Z`.
pub fn utc(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let milli = ms.rem_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Howard Hinnant's civil-from-days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{milli:03}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

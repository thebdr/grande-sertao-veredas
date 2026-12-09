//! Log trailing's model with no window (C-255's model): lines in the shape the plan asks portal to
//! serve ("Log trailing: what it reads"), recorded in `tests/fixtures/trail-lines.jsonl`, held in
//! arrival order across sources, a source's missing numbers held as a gap and filled, followed and
//! paused, filtered without dropping, copied exactly. These run in every build of the suite, Qt or
//! none; the clause's own test drives the window on a real portal instance.

// With the window built in (`shell`), its generated C++ is linked into this test too, and calls
// into cxx-qt's crates and the bridge: the test links them.
#[cfg(feature = "shell")]
extern crate cxx_qt;
#[cfg(feature = "shell")]
extern crate cxx_qt_lib;

use serde_json::Value;
use veredas_oficina::trail::{CAPACITY, Entry, Filter, Gap, LATE, Line, Matched, Trail, drawn, folded, utc};

fn line(source: &str, seq: u64, arrival_ms: i64, text: &str, rules: &[&str]) -> Line {
    Line { source: source.into(), run: 0, seq, arrival_ms, ts_ms: None, text: text.into(), rules: rules.iter().map(|r| r.to_string()).collect() }
}

/// The recorded events, each a batch of lines as portal's stream would carry them.
fn recorded() -> Vec<Vec<Line>> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/trail-lines.jsonl")).expect("the fixture");
    text.lines()
        .map(|l| {
            let v: Value = serde_json::from_str(l).expect("an event");
            assert_eq!(v["type"], "lines");
            v["lines"]
                .as_array()
                .expect("lines")
                .iter()
                .map(|l| Line {
                    source: l["source"].as_str().expect("source").into(),
                    run: 0,
                    seq: l["seq"].as_u64().expect("seq"),
                    arrival_ms: l["arrival_ms"].as_i64().expect("arrival"),
                    ts_ms: l["ts_ms"].as_i64(),
                    text: l["text"].as_str().expect("text").into(),
                    rules: l["rules"].as_array().expect("rules").iter().map(|r| r.as_str().expect("a rule").into()).collect(),
                })
                .collect()
        })
        .collect()
}

fn texts(t: &Trail) -> Vec<String> {
    t.shown()
        .map(|e| match e {
            Entry::Line(l) => format!("{}#{} {}", l.source, l.seq, l.text),
            Entry::Gap(g) => format!("{} gap {}..{}", g.source, g.from, g.to),
        })
        .collect()
}

#[test]
fn recorded_lines_are_held_in_arrival_order_across_sources() {
    let mut t = Trail::default();
    for batch in recorded() {
        t.arrive(batch);
    }
    assert_eq!(
        texts(&t),
        [
            "sorter#0 2025-12-09 10:00:00 PE3 blocked",
            "plc#0 motor M1 start",
            "sorter#1 heartbeat",
            "sorter#2 2025-12-09 10:00:00 PE3 clear",
            "plc#1 \u{1b}[31mALARM\u{1b}[0m overcurrent M1",
        ]
    );
    assert_eq!(t.counts(), (5, 0));
    // The same lines again are not held twice.
    for batch in recorded() {
        t.arrive(batch);
    }
    assert_eq!(t.counts(), (5, 0));
    let Some(Entry::Line(first)) = t.shown_at(0) else { panic!("a line") };
    assert_eq!((first.ts_ms, first.rules.clone()), (Some(1_765_274_399_950), vec!["events".to_string()]));
}

#[test]
fn a_late_batch_of_one_source_goes_in_its_place() {
    let mut t = Trail::default();
    t.arrive([line("a", 0, 100, "a0", &[]), line("a", 1, 300, "a1", &[])]);
    t.arrive([line("b", 0, 200, "b0", &[])]);
    t.arrive([line("b", 1, 250, "b1", &[]), line("b", 2, 400, "b2", &[])]);
    assert_eq!(texts(&t), ["a#0 a0", "b#0 b0", "b#1 b1", "a#1 a1", "b#2 b2"]);
}

#[test]
fn a_clock_stepped_back_keeps_each_log_in_its_order() {
    // Portal stamps a line's arrival by the wall clock; stepped back between two reads of a log
    // (an NTP step, a virtual machine's clock set on resume), a later line comes with an earlier
    // stamp. It still goes after its log's earlier lines, the newest last.
    let mut t = Trail::default();
    t.arrive([line("plant", 0, 1_000, "first written", &[])]);
    t.arrive([line("line", 0, 995, "other log", &[])]);
    t.arrive([line("plant", 1, 990, "second written", &[])]);
    assert_eq!(texts(&t), ["line#0 other log", "plant#0 first written", "plant#1 second written"]);
    t.arrive([line("plant", 2, 980, "third written", &[])]);
    assert_eq!(texts(&t).last().map(String::as_str), Some("plant#2 third written"));
    // Another log's line stamped between the two reads: the line just read still goes last.
    let mut a = Trail::default();
    a.arrive([line("plant", 0, 1_000, "first", &[])]);
    a.arrive([line("line", 0, 1_005, "other", &[])]);
    a.arrive([line("plant", 1, 990, "second", &[])]);
    assert_eq!(texts(&a), ["plant#0 first", "line#0 other", "plant#1 second"]);
    // Across an instance started again (another run), the clock stepped back before its first
    // read: its line after the log's earlier ones.
    let mut b = Trail::default();
    b.arrive([line("plant", 0, 1_000, "first", &[]), line("plant", 1, 1_010, "second", &[])]);
    b.arrive([Line { run: 1, ..line("plant", 0, 990, "third", &[]) }]);
    assert_eq!(texts(&b), ["plant#0 first", "plant#1 second", "plant#0 third"]);
    // A stepped clock, a run started again and another log's line between, together: the line
    // just read goes last.
    let mut e = Trail::default();
    e.arrive([line("plant", 0, 1_000, "first", &[])]);
    e.arrive([line("line", 0, 1_005, "other", &[])]);
    e.arrive([Line { run: 1, ..line("plant", 0, 990, "again", &[]) }]);
    assert_eq!(texts(&e), ["plant#0 first", "line#0 other", "plant#0 again"]);
    // A late batch whose lines share a stamp (portal stamps the lines it reads together alike) is
    // no clock stepped back: it goes in its place, in its order.
    let mut d = Trail::default();
    d.arrive([line("a", 0, 50, "a0", &[])]);
    d.arrive([line("b", 0, 101, "b0", &[])]);
    d.arrive([line("a", 1, 100, "a1", &[]), line("a", 2, 100, "a2", &[])]);
    assert_eq!(texts(&d), ["a#0 a0", "a#1 a1", "a#2 a2", "b#0 b0"]);
    // A late batch of one log, its stamps rising, still goes in its place among another's.
    let mut c = Trail::default();
    c.arrive([line("a", 0, 100, "a0", &[]), line("a", 1, 300, "a1", &[])]);
    c.arrive([line("b", 0, 200, "b0", &[])]);
    assert_eq!(texts(&c), ["a#0 a0", "b#0 b0", "a#1 a1"]);
    // A quiet log's last line let go for the capacity, then its clock stepped back further than
    // the trail's span: its next line still goes last, held and shown, following or paused
    // (C-255's fourteenth refute round).
    let t0 = 1_000_000_i64;
    for paused in [false, true] {
        let mut q = Trail::default();
        q.arrive([line("line", 0, t0, "first", &[])]);
        q.arrive((0..CAPACITY as u64).map(|n| line("plant", n, t0 + 1 + n as i64, "fill", &[])));
        assert_eq!((q.counts(), q.left()), ((CAPACITY, 0), 1), "the quiet log's line let go");
        if paused {
            q.pause();
        }
        q.arrive([line("line", 1, t0 + CAPACITY as i64 + 1 - 60_000, "after the step", &[])]);
        assert_eq!(texts(&q).last().map(String::as_str), Some("line#1 after the step"), "paused {paused}");
        assert_eq!(q.unseen(), u64::from(paused));
        q.resume();
        assert_eq!((q.counts(), q.left(), texts(&q).last().map(String::as_str)), ((CAPACITY, 0), 2, Some("line#1 after the step")), "paused {paused}");
    }
    let mut small = Trail::with_capacity(2);
    small.arrive([line("a", 0, 10, "a0", &[]), line("b", 0, 20, "b0", &[])]);
    small.arrive([line("b", 1, 30, "b1", &[])]);
    small.arrive([line("a", 1, 5, "a1", &[])]);
    assert_eq!(texts(&small), ["b#1 b1", "a#1 a1"]);
    // A log whose last line read is older than the time the clock stepped back to, or one with
    // nothing read yet: its line read after the step still goes last, held and shown, following
    // or paused (C-255's fifteenth refute round).
    for (quiet, paused) in [(true, false), (true, true), (false, false), (false, true)] {
        let mut q = Trail::default();
        if quiet {
            q.arrive([line("line", 0, t0 - 20_000, "long ago", &[])]);
        }
        q.arrive((0..CAPACITY as u64).map(|n| line("plant", n, t0 + 1 + n as i64, "fill", &[])));
        if paused {
            q.pause();
        }
        let seq = u64::from(quiet);
        q.arrive([line("line", seq, t0 - 9_999, "after the step", &[])]);
        let read = format!("line#{seq} after the step");
        assert_eq!(texts(&q).last(), Some(&read), "quiet {quiet}, paused {paused}");
        assert_eq!(q.unseen(), u64::from(paused));
        q.resume();
        assert_eq!((q.counts(), texts(&q).last()), ((CAPACITY, 0), Some(&read)), "quiet {quiet}, paused {paused}");
    }
    // Below the capacity, a log's first line a minute back: the last row, as following shows it;
    // the lines read after it by their stamps among those read since the step, never above the
    // rows held before it.
    let mut below = Trail::default();
    below.arrive((0..1_000).map(|n| line("plant", n, t0 + n as i64, "fill", &[])));
    below.arrive([line("line", 0, t0 + 1_000 - 60_000, "stepped", &[])]);
    below.arrive([line("plant", 1_000, t0 + 1_000 - 59_990, "next", &[])]);
    below.arrive([line("other", 0, t0 + 1_000 - 59_995, "between", &[])]);
    below.arrive([line("late", 0, t0 + 1_000 - 61_000, "before it", &[])]);
    assert_eq!(texts(&below)[999..], ["plant#999 fill", "late#0 before it", "line#0 stepped", "other#0 between", "plant#1000 next"]);
    // A batch of another log late by up to `LATE` behind the newest line read goes in its place;
    // further back, last.
    for (late, last) in [(LATE, false), (LATE + 1, true)] {
        let mut l = Trail::default();
        l.arrive([line("plant", 0, t0 - 2 * LATE, "p0", &[]), line("plant", 1, t0, "p1", &[])]);
        l.arrive([line("line", 0, t0 - late, "late", &[])]);
        let want = if last { ["plant#0 p0", "plant#1 p1", "line#0 late"] } else { ["plant#0 p0", "line#0 late", "plant#1 p1"] };
        assert_eq!(texts(&l), want, "{late} ms late");
    }
    // An instance's kept lines, served a log at a time as the window joins it, more than `LATE`
    // apart: by their stamps, whichever log's come first, and counted as new while paused (the
    // sixteenth round).
    let at = |log: &str, n: u64, s: i64| line(log, n, t0 + s * 1_000, &format!("{log}{n}"), &[]);
    let plant = || vec![at("plant", 0, 0), at("plant", 1, 30), at("plant", 2, 60)];
    let lines = || vec![at("line", 0, 15), at("line", 1, 45)];
    let joined = ["plant#0 plant0", "line#0 line0", "plant#1 plant1", "line#1 line1", "plant#2 plant2"];
    for (n, batches) in [vec![plant(), lines()], vec![lines(), plant()], vec![[plant(), lines()].concat()]].into_iter().enumerate() {
        let mut j = Trail::default();
        j.pause();
        for b in batches {
            j.arrive_kept(b);
        }
        assert_eq!((texts(&j), j.unseen()), (joined.map(String::from).to_vec(), 5), "{n}");
    }
    // Kept lines count as read: a live line a minute behind the newest of them, its log with
    // nothing read yet, is after a step back, last (the seventeenth round).
    let mut k = Trail::default();
    k.arrive_kept((0..=60).step_by(30).map(|s| at("plant", s as u64 / 30, s)));
    k.arrive([line("new", 0, t0, "a minute back", &[])]);
    assert_eq!(texts(&k), ["plant#0 plant0", "plant#1 plant1", "plant#2 plant2", "new#0 a minute back"]);
    // A page fetched of a log with nothing held, stamped a minute back: by its stamp, no step;
    // another log's line read after it goes in its place.
    let mut f = Trail::default();
    f.arrive((0..5).map(|n| at("plant", n, n as i64)));
    f.fill([at("line", 0, -60)]);
    f.arrive([line("other", 0, t0 + 2_500, "between", &[])]);
    assert_eq!(texts(&f), ["line#0 line0", "plant#0 plant0", "plant#1 plant1", "plant#2 plant2", "other#0 between", "plant#3 plant3", "plant#4 plant4"]);
    // A log's next line after a step back judged against its last line read, not its newest: a
    // line read after the step and before its log's next goes before that next.
    let mut after = Trail::default();
    after.arrive([line("a", 0, 1_000, "a before", &[])]);
    after.arrive([line("b", 0, 1_001, "b before", &[])]);
    after.arrive([line("a", 1, 500, "a step", &[])]);
    after.arrive([line("b", 1, 550, "b step", &[])]);
    after.arrive([line("a", 2, 540, "a next", &[])]);
    assert_eq!(texts(&after), ["a#0 a before", "b#0 b before", "a#1 a step", "a#2 a next", "b#1 b step"]);
}

#[test]
fn missing_numbers_are_a_gap_until_their_lines_fill_it() {
    let mut t = Trail::default();
    t.arrive([line("s", 3, 100, "s3", &[])]);
    // A source's first line held needs no gap before it.
    assert_eq!(texts(&t), ["s#3 s3"]);
    t.arrive([line("s", 7, 200, "s7", &[])]);
    assert_eq!(texts(&t), ["s#3 s3", "s gap 4..6", "s#7 s7"]);
    // The gap's middle arrives from the kept lines: it splits around it.
    t.fill([line("s", 5, 150, "s5", &[])]);
    assert_eq!(texts(&t), ["s#3 s3", "s gap 4..4", "s#5 s5", "s gap 6..6", "s#7 s7"]);
    t.fill([line("s", 6, 160, "s6", &[]), line("s", 4, 140, "s4", &[])]);
    assert_eq!(texts(&t), ["s#3 s3", "s#4 s4", "s#5 s5", "s#6 s6", "s#7 s7"]);
    // Older than everything held of its source: before its first line.
    t.fill([line("s", 1, 50, "s1", &[]), line("s", 2, 60, "s2", &[])]);
    assert_eq!(texts(&t)[..3], ["s#1 s1", "s#2 s2", "s#3 s3"]);
    // A gap copies as the numbers missing.
    let mut g = Trail::default();
    g.arrive([line("s", 0, 1, "x", &[]), line("s", 2, 2, "y", &[])]);
    assert_eq!(g.entries()[1], Entry::Gap(Gap { source: "s".into(), run: 0, from: 1, to: 1 }));
    assert_eq!(g.copy(&[0, 1, 2], false), "x\n[s: lines 1 to 1 not received]\ny\n");
}

#[test]
fn a_filter_hides_and_never_drops() {
    let mut t = Trail::default();
    for batch in recorded() {
        t.arrive(batch);
    }
    let only = |t: &mut Trail, f: Filter| {
        t.set_filter(f);
        texts(t)
    };
    assert_eq!(only(&mut t, Filter { sources: vec!["plc".into()], ..Filter::default() }), ["plc#0 motor M1 start", "plc#1 \u{1b}[31mALARM\u{1b}[0m overcurrent M1"]);
    assert_eq!(t.counts(), (5, 3));
    assert_eq!(only(&mut t, Filter { matched: Matched::Unmatched, ..Filter::default() }), ["sorter#1 heartbeat", "plc#1 \u{1b}[31mALARM\u{1b}[0m overcurrent M1"]);
    assert_eq!(only(&mut t, Filter { matched: Matched::Matched, ..Filter::default() }).len(), 3);
    assert_eq!(only(&mut t, Filter { matched: Matched::Rule("motors".into()), ..Filter::default() }), ["plc#0 motor M1 start"]);
    // Text, its case aside by default, and with it.
    assert_eq!(only(&mut t, Filter { text: "pe3".into(), ..Filter::default() }).len(), 2);
    assert_eq!(only(&mut t, Filter { text: "pe3".into(), case_sensitive: true, ..Filter::default() }).len(), 0);
    assert_eq!(only(&mut t, Filter { text: "alarm".into(), sources: vec!["sorter".into()], ..Filter::default() }).len(), 0);
    // Back to everything: nothing was dropped.
    assert_eq!(only(&mut t, Filter::default()).len(), 5);
    // Lines arriving under a filter are shown or hidden by it.
    t.set_filter(Filter { matched: Matched::Unmatched, ..Filter::default() });
    t.arrive([line("sorter", 3, 1_765_274_400_300, "tick", &[]), line("sorter", 4, 1_765_274_400_301, "PE4 blocked", &["events"])]);
    assert_eq!(t.shown_count(), 3);
    assert_eq!(t.counts(), (7, 4));
}

#[test]
fn paused_lines_are_counted_and_resume_goes_to_the_newest() {
    let mut t = Trail::default();
    t.arrive([line("a", 0, 1, "one", &[])]);
    assert!(t.following());
    t.pause();
    t.set_filter(Filter { text: "keep".into(), ..Filter::default() });
    t.arrive([line("a", 1, 2, "keep me", &[]), line("a", 2, 3, "not this", &[]), line("a", 3, 4, "keep too", &[])]);
    assert!(!t.following());
    assert_eq!(t.unseen(), 2, "only the lines that show are counted");
    // Lines fetched from portal's kept lines are not new.
    t.fill([line("b", 0, 0, "keep old", &[])]);
    assert_eq!(t.unseen(), 2);
    t.resume();
    assert!(t.following());
    assert_eq!(t.unseen(), 0);
}

#[test]
fn a_run_joined_again_numbers_its_lines_anew_and_every_one_is_held() {
    // An instance that started again numbers its lines from 0: they are another run's, never
    // taken for lines already held.
    let mut t = Trail::default();
    t.arrive((0..3).map(|i| line("plant", i, i as i64, &format!("a{i}"), &[])));
    let again = |i: u64| Line { run: 1, ..line("plant", i, 10 + i as i64, &format!("b{i}"), &[]) };
    t.arrive((0..5).map(again));
    assert_eq!(texts(&t), ["plant#0 a0", "plant#1 a1", "plant#2 a2", "plant#0 b0", "plant#1 b1", "plant#2 b2", "plant#3 b3", "plant#4 b4"]);
    // Each run's numbers are its own: a jump in the second leaves a gap of the second's.
    t.arrive([again(7)]);
    assert_eq!(t.entries()[8], Entry::Gap(Gap { source: "plant".into(), run: 1, from: 5, to: 6 }));
    // Where each run's streams read on from: its highest place held or known missing.
    assert_eq!(t.lasts(0), std::collections::BTreeMap::from([("plant".to_string(), 2)]));
    assert_eq!(t.lasts(1), std::collections::BTreeMap::from([("plant".to_string(), 7)]));
    assert_eq!(t.lasts(2), std::collections::BTreeMap::new());
    // A later run's line read in the same millisecond as its log's earlier run's, fetched below
    // its own run's next line: after the earlier run's line all the same, as a later line of its
    // log (C-255's thirteenth refute round).
    let mut s = Trail::default();
    s.arrive([line("plant", 4, 5, "a4", &[])]);
    s.arrive([Line { run: 1, ..line("plant", 2, 6, "b2", &[]) }]);
    s.fill([Line { run: 1, ..line("plant", 1, 5, "b1", &[]) }]);
    assert_eq!(texts(&s), ["plant#4 a4", "plant#1 b1", "plant#2 b2"]);
    // The instance started again after the clock stepped back, a later run's line fetched or
    // arriving below its run's first: after its log's earlier run all the same (the fourteenth
    // round).
    for fetched in [true, false] {
        let mut b = Trail::default();
        b.arrive([line("plant", 4, 10, "a4", &[])]);
        b.arrive([Line { run: 1, ..line("plant", 2, 6, "b2", &[]) }]);
        let older = Line { run: 1, ..line("plant", 1, 5, "b1", &[]) };
        if fetched {
            b.fill([older]);
        } else {
            b.arrive([older]);
        }
        assert_eq!(texts(&b), ["plant#4 a4", "plant#1 b1", "plant#2 b2"], "fetched {fetched}");
    }
    // A later run's line read in the same millisecond as its log's earlier run's last, arriving
    // alone or in one batch with it: after it (the run in the order lines sort by).
    let mut alone = Trail::default();
    alone.arrive([line("plant", 5, 7, "a5", &[])]);
    alone.arrive([Line { run: 1, ..line("plant", 0, 7, "b0", &[]) }]);
    let mut together = Trail::default();
    together.arrive([line("plant", 5, 7, "a5", &[]), Line { run: 1, ..line("plant", 0, 7, "b0", &[]) }]);
    assert_eq!(texts(&alone), ["plant#5 a5", "plant#0 b0"]);
    assert_eq!(texts(&together), ["plant#5 a5", "plant#0 b0"]);
}

/// A small generator of numbers, the same from one run of the tests to the next.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
}

#[test]
fn an_arrival_s_lines_land_where_each_would_arriving_alone() {
    // Two logs read over the same milliseconds, each log's batch on its stream: every line in
    // arrival order, a millisecond's lines by log, each log's in its order.
    let mut t = Trail::default();
    t.arrive((0..6).map(|i| line("plant", i, 100 + i as i64 / 2, &format!("p{i}"), &[])));
    t.arrive((0..6).map(|i| line("line", i, 100 + i as i64 / 2, &format!("l{i}"), &[])));
    let order = ["line#0 l0", "line#1 l1", "plant#0 p0", "plant#1 p1", "line#2 l2", "line#3 l3", "plant#2 p2", "plant#3 p3", "line#4 l4", "line#5 l5", "plant#4 p4", "plant#5 p5"];
    assert_eq!(texts(&t), order);
    // Batches of several logs and runs, numbers that jump (a gap), lines held already or older
    // than their log's newest, stamps gone back, fetches, a pause: the lines of each arrival land
    // as they do arriving one by one (C-255's thirteenth refute round: an arrival's lines are
    // placed together); and with lines let go for the capacity, of lines that arrive newer than
    // their log's (the fourteenth round: a line let go arriving again, which no stream of the
    // window's carries, is held or let go again by when the trim comes).
    assert_eq!(batch_and_alone_differ(1_000, true), Vec::<u64>::new());
    assert_eq!(batch_and_alone_differ(20, false), Vec::<u64>::new());
    assert_eq!(batch_and_alone_differ(5, false), Vec::<u64>::new());
}

/// Generated arrivals and fetches of three logs (runs started again, numbers that jump, stamps gone
/// back, a pause; with `older`, lines held already or older than their log's newest), taken batch
/// by batch by one trail and line by line by another of `capacity` lines: the seeds where what the
/// two hold or count as new differs.
fn batch_and_alone_differ(capacity: usize, older: bool) -> Vec<u64> {
    let logs = ["a", "b", "c"];
    let mut differ = Vec::new();
    for seed in 0..2_000_u64 {
        let mut dice = Dice(seed * 7_919 + 1);
        let (mut whole, mut alone) = (Trail::with_capacity(capacity), Trail::with_capacity(capacity));
        let mut next: std::collections::HashMap<(usize, u32), u64> = Default::default();
        let mut runs = [0_u32; 3];
        let mut ms = 0_i64;
        for _ in 0..12 {
            let mut batch = Vec::new();
            for _ in 0..1 + dice.below(8) {
                let s = dice.below(3) as usize;
                if dice.below(20) == 0 {
                    runs[s] += 1;
                }
                let stream = (s, runs[s]);
                let high = next.get(&stream).copied().unwrap_or(0);
                let seq = if dice.below(10) == 0 && older {
                    // Held already, or older than its log's newest.
                    if high == 0 { 0 } else { dice.below(high) }
                } else {
                    let seq = high + if dice.below(6) == 0 { 1 + dice.below(4) } else { 0 };
                    next.insert(stream, seq + 1);
                    seq
                };
                ms += match dice.below(60) {
                    0 => -2 * LATE,
                    1..=5 => -1 - dice.below(5) as i64,
                    6..=20 => 0,
                    _ => dice.below(3) as i64,
                };
                batch.push(Line { run: runs[s], ..line(logs[s], seq, ms, "", &[]) });
            }
            if dice.below(5) == 0 {
                // A fetch is taken by its numbers.
                whole.fill(batch.clone());
                batch.sort_by_key(|l| l.seq);
                for l in batch {
                    alone.fill([l]);
                }
            } else {
                whole.arrive(batch.clone());
                for l in batch {
                    alone.arrive([l]);
                }
            }
            if dice.below(15) == 0 {
                whole.pause();
                alone.pause();
            }
            if whole.entries() != alone.entries() || whole.unseen() != alone.unseen() || whole.left() != alone.left() {
                differ.push(seed);
                break;
            }
        }
    }
    differ
}

#[test]
fn the_oldest_lines_leave_at_capacity_and_wait_while_paused() {
    assert_eq!(CAPACITY, 50_000);
    assert_eq!(Trail::default().capacity(), CAPACITY, "the window's trail holds the capacity");
    let mut t = Trail::with_capacity(3);
    t.arrive((0..5).map(|i| line("a", i, i as i64, &format!("l{i}"), &[])));
    assert_eq!(texts(&t), ["a#2 l2", "a#3 l3", "a#4 l4"]);
    assert_eq!(t.left(), 2);
    // Paused, up to twice the capacity is held, so what is read does not leave.
    t.pause();
    t.arrive((5..10).map(|i| line("a", i, i as i64, &format!("l{i}"), &[])));
    assert_eq!(t.counts().0, 6);
    assert_eq!(texts(&t)[0], "a#4 l4");
    // Following again, back to the capacity.
    t.resume();
    assert_eq!(texts(&t), ["a#7 l7", "a#8 l8", "a#9 l9"]);
    assert_eq!(t.left(), 7);
    // A gap left at the front with no line of its own goes too.
    let mut g = Trail::with_capacity(1);
    g.arrive([line("s", 0, 1, "x", &[]), line("s", 5, 2, "y", &[])]);
    assert_eq!(texts(&g), ["s#5 y"]);
}

#[test]
fn copy_gives_the_text_exactly_or_with_its_time_and_source() {
    let mut t = Trail::default();
    for batch in recorded() {
        t.arrive(batch);
    }
    // Rows in any order and repeated: copied once each, in the trail's order; text exactly, an
    // escape included.
    assert_eq!(t.copy(&[4, 0, 4], false), "2025-12-09 10:00:00 PE3 blocked\n\u{1b}[31mALARM\u{1b}[0m overcurrent M1\n");
    assert_eq!(
        t.copy(&[0, 1], true),
        "2025-12-09T10:00:00.000Z sorter 2025-12-09 10:00:00 PE3 blocked\n2025-12-09T10:00:00.050Z plc motor M1 start\n"
    );
    assert_eq!(t.copy(&[99], false), "", "a row not shown copies nothing");
}

#[test]
fn a_line_is_drawn_as_its_characters_escapes_shown_not_acted_on() {
    assert_eq!(drawn("\u{1b}[31mALARM\u{1b}[0m\tM1\r\u{7f}"), "\u{241b}[31mALARM\u{241b}[0m\tM1\u{240d}\u{2421}");
    assert_eq!(drawn("ação <b>"), "ação <b>");
    // C1 controls, NEL and the 8-bit CSI among them, which Unicode gives no picture: their number.
    assert_eq!(drawn("\u{85}NEL \u{9b}31mCSI \u{a0}"), "\u{27e8}U+0085\u{27e9}NEL \u{27e8}U+009B\u{27e9}31mCSI \u{a0}");
}

#[test]
fn times_are_written_in_utc_to_the_millisecond() {
    assert_eq!(utc(0), "1970-01-01T00:00:00.000Z");
    assert_eq!(utc(-1), "1969-12-31T23:59:59.999Z");
    assert_eq!(utc(951_782_400_000), "2000-02-29T00:00:00.000Z");
    assert_eq!(utc(1_709_164_800_123), "2024-02-29T00:00:00.123Z");
    assert_eq!(utc(1_765_274_400_050), "2025-12-09T10:00:00.050Z");
}

#[test]
fn a_filter_with_case_set_aside_shows_every_line_the_same_filter_with_case_shows() {
    let lines = ["ΟΔΟΣΚ ΚΛΕΙΣΤΗ", "η οδος κλειστή", "ΟΔΟΣ", "Straße STRASSE", "İSTANBUL istanbul", "ǅemal ǆ", "ſtop", "Motor M1", "θ ϑ Σ ς σ"];
    let mut t = Trail::default();
    t.arrive(lines.iter().enumerate().map(|(i, l)| line("a", i as u64, i as i64, l, &[])));
    let shown = |t: &mut Trail, text: &str, case_sensitive: bool| {
        t.set_filter(Filter { text: text.into(), case_sensitive, ..Filter::default() });
        texts(t)
    };
    // Every word of every line, and some pieces of words, as a filter: case set aside shows what
    // case shows, and more.
    let mut needles: Vec<String> = lines.iter().flat_map(|l| l.split(' ')).map(str::to_string).collect();
    needles.extend(["ΟΔΟΣ", "οδοσ", "ΣΚ", "STR", "ǅ", "İS", "tOp"].map(str::to_string));
    for needle in &needles {
        let with_case = shown(&mut t, needle, true);
        let aside = shown(&mut t, needle, false);
        assert!(with_case.iter().all(|l| aside.contains(l)), "{needle:?}: {with_case:?} not all in {aside:?}");
    }
    // A sigma ending a word is the same letter as one inside it.
    assert_eq!(shown(&mut t, "ΟΔΟΣ", false), ["a#0 ΟΔΟΣΚ ΚΛΕΙΣΤΗ", "a#1 η οδος κλειστή", "a#2 ΟΔΟΣ"]);
    assert_eq!(shown(&mut t, "οδοσ", false), ["a#0 ΟΔΟΣΚ ΚΛΕΙΣΤΗ", "a#1 η οδος κλειστή", "a#2 ΟΔΟΣ"]);
    assert_eq!(shown(&mut t, "stop", false), ["a#6 ſtop"]);
    assert_eq!(shown(&mut t, "Θ", false), ["a#8 θ ϑ Σ ς σ"]);
    assert_eq!(folded("ΟΔΟΣ Σ ς ϑ ſ ǅ"), "οδοσ σ σ θ s ǆ");
    // Each other form of a letter is that letter, as Unicode's simple case folding has it.
    let forms = [
        ('ς', 'σ'),
        ('ſ', 's'),
        ('ϐ', 'β'),
        ('ϑ', 'θ'),
        ('ϕ', 'φ'),
        ('ϖ', 'π'),
        ('ϰ', 'κ'),
        ('ϱ', 'ρ'),
        ('ϵ', 'ε'),
        ('ẛ', 'ṡ'),
        ('\u{345}', 'ι'),
        ('\u{1fbe}', 'ι'),
        ('µ', 'μ'),
        ('\u{1c80}', 'в'),
        ('\u{1c81}', 'д'),
        ('\u{1c82}', 'о'),
        ('\u{1c83}', 'с'),
        ('\u{1c84}', 'т'),
        ('\u{1c85}', 'т'),
        ('\u{1c86}', 'ъ'),
        ('\u{1c87}', 'ѣ'),
        ('\u{1c88}', 'ꙋ'),
    ];
    for (form, letter) in forms {
        assert_eq!(folded(&form.to_string()), letter.to_string(), "{form:?} (U+{:04X})", form as u32);
    }
    // A micro sign (what a Rust duration's debug form, Go and a keyboard's AltGr+m write) is the
    // Greek mu, both ways and in capitals.
    let mut m = Trail::default();
    m.arrive([line("a", 0, 0, "cycle 250 µs", &[]), line("a", 1, 1, "cycle 300 μs", &[])]);
    assert_eq!(shown(&mut m, "μs", false), ["a#0 cycle 250 µs", "a#1 cycle 300 μs"]);
    assert_eq!(shown(&mut m, "ΜS", false), ["a#0 cycle 250 µs", "a#1 cycle 300 μs"]);
    assert_eq!(shown(&mut m, "µs", false), ["a#0 cycle 250 µs", "a#1 cycle 300 μs"]);
    assert_eq!(shown(&mut m, "µs", true), ["a#0 cycle 250 µs"]);
}

#[test]
fn the_new_lines_counted_are_those_the_filter_shows_now() {
    let mut t = Trail::default();
    t.pause();
    t.arrive([line("a", 0, 1, "one", &[]), line("a", 1, 2, "two", &[])]);
    assert_eq!(t.unseen(), 2);
    // A filter hiding them: no line shown is new.
    t.set_filter(Filter { text: "three".into(), ..Filter::default() });
    assert_eq!(t.unseen(), 0);
    t.set_filter(Filter::default());
    assert_eq!(t.unseen(), 2);
    // Lines that arrived hidden, shown once the filter is lifted, are new.
    t.set_filter(Filter { text: "keep".into(), ..Filter::default() });
    t.arrive((2..7).map(|i| line("a", i, i as i64 + 1, &format!("other {i}"), &[])));
    assert_eq!(t.unseen(), 0);
    t.set_filter(Filter::default());
    assert_eq!(t.unseen(), 7);
    // Followed again, none is new; paused again, only what arrives after.
    t.resume();
    assert_eq!(t.unseen(), 0);
    t.pause();
    t.arrive([line("a", 7, 9, "eight", &[])]);
    assert_eq!(t.unseen(), 1);
    // A line let go (twice the capacity held while paused) is no longer counted.
    let mut c = Trail::with_capacity(2);
    c.pause();
    c.arrive((0..6).map(|i| line("a", i, i as i64, &format!("l{i}"), &[])));
    assert_eq!((c.counts().0, c.unseen()), (4, 4));
}

#[test]
fn case_set_aside_folds_every_character_as_unicode_s_simple_case_folding() {
    use regex_syntax::hir::{ClassUnicode, ClassUnicodeRange};
    // Every character against the regex engine's own table of Unicode's simple case folding: the
    // characters it joins to one fold alike, here.
    let mut joined = 0;
    for c in (0..=0x10_FFFF_u32).filter_map(char::from_u32) {
        let mut class = ClassUnicode::new([ClassUnicodeRange::new(c, c)]);
        class.case_fold_simple();
        if class.iter().all(|r| r.start() == c && r.end() == c) {
            continue;
        }
        let mine = folded(&c.to_string());
        for r in class.iter() {
            for d in r.start()..=r.end() {
                assert_eq!(folded(&d.to_string()), mine, "U+{:04X} and U+{:04X}, one letter to Unicode's simple case folding", c as u32, d as u32);
                joined += 1;
            }
        }
    }
    assert!(joined > 2800, "{joined} characters joined to others");
    // The three Round 8's table missed, and `İ`, which simple folding leaves alone.
    for (a, b) in [('\u{1fd3}', '\u{390}'), ('\u{1fe3}', '\u{3b0}'), ('\u{fb05}', '\u{fb06}')] {
        assert_eq!(folded(&a.to_string()), folded(&b.to_string()), "U+{:04X}", a as u32);
    }
    assert_eq!(folded("İSTANBUL"), "İstanbul");
}

#[test]
fn case_set_aside_joins_only_what_unicode_s_simple_case_folding_joins() {
    use regex_syntax::hir::{Class, ClassUnicode, ClassUnicodeRange, HirKind};
    // The other direction (C-255's thirteenth refute round): characters folded alike here are
    // characters the regex engine's table of simple case folding joins (`ı` is not `i`, nor `ß`
    // an `s`). Its table is of an earlier Unicode than Rust's own: a character unassigned in it is
    // left out.
    let unassigned = match regex_syntax::parse(r"\p{Cn}").expect("the class of unassigned characters").kind() {
        HirKind::Class(Class::Unicode(c)) => c.clone(),
        other => panic!("{other:?}"),
    };
    let ranges: Vec<(char, char)> = unassigned.iter().map(|r| (r.start(), r.end())).collect();
    let known = |c: char| {
        let i = ranges.partition_point(|&(_, end)| end < c);
        ranges.get(i).is_none_or(|&(start, _)| c < start)
    };
    let mut alike: std::collections::HashMap<String, Vec<char>> = std::collections::HashMap::new();
    for c in (0..=0x10_FFFF_u32).filter_map(char::from_u32).filter(|&c| known(c)) {
        alike.entry(folded(&c.to_string())).or_default().push(c);
    }
    let mut groups = 0;
    for chars in alike.values().filter(|v| v.len() > 1) {
        let mut class = ClassUnicode::new([ClassUnicodeRange::new(chars[0], chars[0])]);
        class.case_fold_simple();
        for &d in &chars[1..] {
            assert!(class.iter().any(|r| r.start() <= d && d <= r.end()), "U+{:04X} and U+{:04X} folded alike, apart to Unicode's simple case folding", chars[0] as u32, d as u32);
        }
        groups += 1;
    }
    assert!(groups > 1_400, "{groups} groups of characters folded alike");
    assert_ne!(folded("ı"), folded("i"));
    assert_ne!(folded("ß"), folded("s"));
}

#[test]
fn a_log_is_picked_by_its_whole_id() {
    let mut t = Trail::default();
    t.arrive([line("plc", 0, 0, "one", &[]), line("plc-2", 0, 1, "two", &[]), line("pl", 0, 2, "three", &[])]);
    for (log, shown) in [("plc", "plc#0 one"), ("plc-2", "plc-2#0 two"), ("pl", "pl#0 three")] {
        t.set_filter(Filter { sources: vec![log.into()], ..Filter::default() });
        assert_eq!(texts(&t), [shown], "{log}");
    }
}

#[test]
fn at_capacity_an_arrival_reads_no_held_line_again() {
    // The window's trail full, a filter with case set aside showing every line: an arrival of one
    // line costs that line and one pass over the entries held, no held line's text read (folded)
    // again (C-255's tenth and eleventh refute rounds). Timed: run behind the machine's lock
    // (docs/oficina-plan.md, "The crate").
    let mut t = Trail::default();
    t.arrive((0..CAPACITY as u64).map(|i| line("plant", i, i as i64, &format!("fill {i} conveyor"), &[])));
    t.set_filter(Filter { text: "CONVEYOR".into(), ..Filter::default() });
    assert_eq!(t.counts(), (CAPACITY, 0));
    let start = std::time::Instant::now();
    for i in 0..100_u64 {
        let seq = CAPACITY as u64 + i;
        t.arrive([line("plant", seq, seq as i64, &format!("late {i} conveyor"), &[])]);
    }
    let took = start.elapsed();
    assert_eq!((t.counts(), t.left(), t.shown_count()), ((CAPACITY, 0), 100, CAPACITY));
    assert_eq!(texts(&t).last().map(String::as_str), Some("plant#50099 late 99 conveyor"));
    assert!(took < std::time::Duration::from_secs(2), "100 one-line arrivals at capacity took {took:?}");
    // Two logs read over the same milliseconds (written at once), ten thousand lines each, each
    // log's batch on its own stream: the second's lines land among the first's, all placed in one
    // pass over the rows after the first of them, not one a line (C-255's thirteenth round).
    let mut two = Trail::default();
    two.arrive((0..CAPACITY as u64).map(|i| line("old", i, i as i64, "old", &[])));
    let at = |log: &str, i: u64| line(log, i, 1_000_000 + i as i64 / 10, log, &[]);
    two.arrive((0..10_000).map(|i| at("plant", i)));
    let start = std::time::Instant::now();
    two.arrive((0..10_000).map(|i| at("line", i)));
    let took = start.elapsed();
    let arrivals: Vec<(i64, String)> = two.entries().iter().filter_map(|e| if let Entry::Line(l) = e { Some((l.arrival_ms, l.source.clone())) } else { None }).collect();
    assert_eq!(arrivals.len(), CAPACITY);
    assert!(arrivals.windows(2).all(|w| w[0] <= w[1]), "every line in arrival order, a millisecond's by log");
    assert_eq!(arrivals[CAPACITY - 20_000..CAPACITY - 19_980].iter().map(|(_, s)| s.as_str()).collect::<Vec<_>>(), [["line"; 10], ["plant"; 10]].concat());
    assert!(took < std::time::Duration::from_millis(500), "a log's 10 000 lines landing among another's took {took:?}");
    // The rules offered are those of the lines held: a rule whose lines are all let go is none.
    let mut r = Trail::with_capacity(2);
    r.arrive([line("a", 0, 0, "temp=1 item=A", &["readings"]), line("a", 1, 1, "x", &[]), line("a", 2, 2, "y", &[])]);
    assert_eq!(r.rules(), Vec::<String>::new());
    r.arrive([line("a", 3, 3, "ALARM M1", &["alarms"])]);
    assert_eq!(r.rules(), ["alarms"]);
}

#[test]
fn a_line_fetched_below_a_hole_leaves_the_hole_a_gap() {
    // Below a source's first line held, places missing between: a gap before that line.
    let mut t = Trail::default();
    t.arrive([line("s", 3, 100, "s3", &[]), line("s", 7, 200, "s7", &[])]);
    t.fill([line("s", 0, 50, "s0", &[])]);
    assert_eq!(texts(&t), ["s#0 s0", "s gap 1..2", "s#3 s3", "s gap 4..6", "s#7 s7"]);
    assert_eq!(t.copy(&[0, 1, 2], false), "s0\n[s: lines 1 to 2 not received]\ns3\n");
    // Its middle fetched: the gap splits around it.
    t.fill([line("s", 1, 60, "s1", &[])]);
    assert_eq!(texts(&t)[..4], ["s#0 s0", "s#1 s1", "s gap 2..2", "s#3 s3"]);
    // Right below the first line held: no gap.
    let mut n = Trail::default();
    n.arrive([line("s", 3, 100, "s3", &[])]);
    n.fill([line("s", 2, 50, "s2", &[])]);
    assert_eq!(texts(&n), ["s#2 s2", "s#3 s3"]);
    // Below a gap whose line has left for the capacity: the gap grows down to the line fetched.
    let mut g = Trail::with_capacity(4);
    g.arrive([line("x", 0, 1, "x0", &[]), line("s", 3, 2, "s3", &[])]);
    g.arrive([line("x", 1, 3, "x1", &[])]);
    g.arrive([line("s", 7, 4, "s7", &[])]);
    g.arrive([line("x", 2, 5, "x2", &[])]);
    g.arrive([line("x", 3, 6, "x3", &[])]);
    assert_eq!(texts(&g), ["x#1 x1", "s gap 4..6", "s#7 s7", "x#2 x2", "x#3 x3"]);
    g.pause();
    g.fill([line("s", 1, 0, "s1", &[])]);
    assert_eq!(texts(&g), ["s#1 s1", "x#1 x1", "s gap 2..6", "s#7 s7", "x#2 x2", "x#3 x3"]);
}

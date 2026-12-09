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
use veredas_oficina::trail::{CAPACITY, Entry, Filter, Gap, Line, Matched, Trail, drawn, folded, utc};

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

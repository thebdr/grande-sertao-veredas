//! The capture-rule tester's model (C-263), with no Qt and no portal: the trail's newest lines,
//! lines typed cut as a log's reader cuts them, what a group yielded and how the pane says it, a
//! line's row, its stamp, and the outcome's totals.

use veredas_oficina::rules::{Got, Group, Key, NEWEST, Row, Tried, Yield, newest, rows_json, stamp, totals, typed};
use veredas_oficina::trail::{Entry, Gap, Line};

fn line(source: &str, seq: u64, text: &str) -> Entry {
    Entry::Line(Line { source: source.into(), run: 0, seq, arrival_ms: 1_000 + seq as i64, ts_ms: None, text: text.into(), rules: Vec::new() })
}

fn gap(source: &str, from: u64, to: u64) -> Entry {
    Entry::Gap(Gap { source: source.into(), run: 0, from, to })
}

fn texts(lines: &[&Line]) -> Vec<String> {
    lines.iter().map(|l| l.text.clone()).collect()
}

#[test]
fn the_trail_s_newest_lines_are_tried_in_its_order_a_gap_passed_over() {
    assert_eq!(NEWEST, 200);
    let entries = vec![line("a", 1, "one"), line("b", 1, "two"), gap("a", 2, 4), line("a", 5, "three"), gap("b", 2, 2), line("b", 3, "four")];
    assert_eq!(texts(&newest(&entries, 2)), ["three", "four"], "the newest two, the gap between them passed over");
    assert_eq!(texts(&newest(&entries, 3)), ["two", "three", "four"]);
    assert_eq!(texts(&newest(&entries, 200)), ["one", "two", "three", "four"], "fewer lines than asked: every one");
    assert!(newest(&entries, 0).is_empty());
    assert!(newest(&[], 200).is_empty());
    assert!(newest(&[gap("a", 1, 9)], 200).is_empty(), "a gap alone is no line");
    // 250 lines held: the newest 200, from the 51st, in order.
    let many: Vec<Entry> = (1..=250).map(|i| line("a", i, &format!("l{i}"))).collect();
    let tried = newest(&many, NEWEST);
    assert_eq!(tried.len(), 200);
    assert_eq!(tried.first().map(|l| l.seq), Some(51));
    assert_eq!(tried.last().map(|l| l.seq), Some(250));
    assert!(tried.windows(2).all(|w| w[0].seq + 1 == w[1].seq));
}

#[test]
fn lines_typed_are_cut_as_a_log_s_reader_cuts_them() {
    assert!(typed("").is_empty(), "an empty text holds no line");
    assert_eq!(typed("a"), ["a"], "a last line without its feed is a line");
    assert_eq!(typed("a\n"), ["a"], "the last feed ends the last line, and starts none");
    assert_eq!(typed("\n"), [""], "one empty line");
    assert_eq!(typed("a\n\nb\n"), ["a", "", "b"], "an empty line between is a line");
    assert_eq!(typed("a\n\n"), ["a", ""]);
    assert_eq!(typed("a\r\nb\r\n"), ["a", "b"], "a carriage return before the feed goes with it");
    assert_eq!(typed("a\r\n\r\n"), ["a", ""]);
    assert_eq!(typed("a\rb\n"), ["a\rb"], "a carriage return alone is the line's own");
    assert_eq!(typed("a\r"), ["a"], "a last line's carriage return goes too, as portal's reader flushes a last line");
    assert_eq!(typed("a\r\r\n"), ["a\r"], "one carriage return goes with a line's end, no more");
    assert_eq!(typed("\u{1b}[31mred\n\ttab"), ["\u{1b}[31mred", "\ttab"], "an escape and a tab kept as typed");
}

#[test]
fn a_group_yields_its_value_or_its_text_refused_or_nothing() {
    assert_eq!(Got::of(None, None, true), Got::Absent);
    assert_eq!(Got::of(None, None, false), Got::Absent);
    assert_eq!(Got::of(Some("x y"), Some("x y".into()), true), Got::Text("x y".into()));
    assert_eq!(Got::of(Some(""), Some(String::new()), true), Got::Text(String::new()), "an empty text is a value");
    assert_eq!(Got::of(Some(" 42 "), Some("42".into()), false), Got::Value("42".into()), "the value portal made, not the text");
    assert_eq!(Got::of(Some("4x2"), None, false), Got::Refused("4x2".into()));
    assert_eq!(Got::of(Some(""), None, false), Got::Refused(String::new()), "an empty text refused as a number");
}

fn group(name: &str, kind: &str, got: Got) -> Group {
    Group { name: name.into(), kind: kind.into(), got }
}

#[test]
fn a_group_is_said_with_its_value_its_refusal_or_its_absence() {
    assert_eq!(group("msg", "text", Got::Text("hello".into())).said(), "msg = \"hello\"", "a text quoted");
    assert_eq!(group("msg", "text", Got::Text(String::new())).said(), "msg = \"\"");
    assert_eq!(group("msg", "text", Got::Text("\u{1b}[31mred\u{7f}\u{9b}".into())).said(), "msg = \"\u{241b}[31mred\u{2421}\u{27e8}U+009B\u{27e9}\"", "escapes as their pictures (entry 34)");
    assert_eq!(group("count", "int", Got::Value("42".into())).said(), "count = 42", "a number bare");
    assert_eq!(group("ratio", "float", Got::Value("0.5".into())).said(), "ratio = 0.5");
    assert_eq!(group("at", "time", Got::Value("2026-12-10 13:06:00.250".into())).said(), "at = 2026-12-10 13:06:00.250");
    assert_eq!(group("count", "int", Got::Refused("4x2".into())).said(), "count: \"4x2\" refused as int");
    assert_eq!(group("at", "time", Got::Refused("\u{1b}x".into())).said(), "at: \"\u{241b}x\" refused as time");
    assert_eq!(group("count", "int", Got::Refused(String::new())).said(), "count: \"\" refused as int");
    assert_eq!(group("unit", "text", Got::Absent).said(), "unit absent");
}

fn tried(log: &str, text: &str, stamp_ms: Option<i64>, got: Yield) -> Tried {
    Tried { log: log.into(), text: text.into(), stamp_ms, got }
}

#[test]
fn a_line_tried_is_drawn_as_a_row() {
    let over = Row::of(&tried("b", "x\u{1b}y", None, Yield::PassedOver));
    assert_eq!(over, Row { line: "x\u{241b}y".into(), log: "b".into(), stamp: "no stamp".into(), verdict: "passed over".into(), key: String::new(), groups: Vec::new() });
    let missed = Row::of(&tried("a", "nothing", Some(1_796_914_800_250), Yield::Missed));
    assert_eq!(missed, Row { line: "nothing".into(), log: "a".into(), stamp: "2026-12-10 15:00:00.250".into(), verdict: "no match".into(), key: String::new(), groups: Vec::new() });
    let groups = vec![group("count", "int", Got::Value("42".into())), group("ratio", "float", Got::Refused("x".into())), group("unit", "text", Got::Absent), group("msg", "text", Got::Text("ok".into()))];
    let matched = Row::of(&tried("a", "count=42", None, Yield::Matched { key: Key::Is("s\u{1b}1".into()), groups: groups.clone() }));
    assert_eq!(matched.verdict, "matched");
    assert_eq!(matched.key, "key s\u{241b}1", "the key drawn as the trail draws");
    assert_eq!(
        matched.groups,
        [("count = 42", "value"), ("ratio: \"x\" refused as float", "refused"), ("unit absent", "absent"), ("msg = \"ok\"", "value")].map(|(w, k)| (w.to_string(), k.to_string()))
    );
    let absent_key = Row::of(&tried("a", "l", None, Yield::Matched { key: Key::Absent, groups: Vec::new() }));
    assert_eq!((absent_key.verdict.as_str(), absent_key.key.as_str()), ("matched", "key absent"));
    let no_key = Row::of(&tried("a", "l", None, Yield::Matched { key: Key::NoGroup, groups: Vec::new() }));
    assert_eq!((no_key.verdict.as_str(), no_key.key.as_str()), ("matched", ""), "no key group: nothing said of a key");
}

#[test]
fn a_stamp_is_the_plant_s_clock_to_the_millisecond() {
    assert_eq!(stamp(Some(0)), "1970-01-01 00:00:00.000");
    assert_eq!(stamp(Some(1_796_914_800_250)), "2026-12-10 15:00:00.250");
    assert_eq!(stamp(Some(-1)), "1969-12-31 23:59:59.999", "before 1970, a millisecond back");
    assert_eq!(stamp(None), "no stamp");
}

#[test]
fn the_totals_count_lines_tried_matched_and_values_refused_and_lines_passed_over() {
    assert_eq!(totals(&[]), "no line to try");
    let matched = |refused: usize| Yield::Matched { key: Key::NoGroup, groups: (0..refused).map(|i| group(&format!("g{i}"), "int", Got::Refused("x".into()))).chain([group("v", "int", Got::Value("1".into()))]).collect() };
    assert_eq!(totals(&[tried("a", "l", None, matched(1))]), "1 line tried, 1 matched, 1 value refused", "one of each, singular");
    assert_eq!(totals(&[tried("a", "l", None, Yield::Missed)]), "1 line tried, 0 matched, 0 values refused");
    let mixed = [tried("a", "1", None, matched(2)), tried("a", "2", None, Yield::Missed), tried("b", "3", None, Yield::PassedOver), tried("a", "4", None, matched(0)), tried("a", "5", None, matched(1))];
    assert_eq!(totals(&mixed), "4 lines tried, 3 matched, 3 values refused; 1 line of other logs passed over", "a line passed over is not tried");
    let over = [tried("b", "1", None, Yield::PassedOver), tried("b", "2", None, Yield::PassedOver)];
    assert_eq!(totals(&over), "0 lines tried, 0 matched, 0 values refused; 2 lines of other logs passed over");
    // An absent group is no refusal.
    let absent = Yield::Matched { key: Key::Absent, groups: vec![group("u", "int", Got::Absent)] };
    assert_eq!(totals(&[tried("a", "l", None, absent)]), "1 line tried, 1 matched, 0 values refused");
}

#[test]
fn the_rows_go_to_the_pane_as_json() {
    assert_eq!(rows_json(&[]), "[]");
    let rows = [
        tried("a", "n=4x2", Some(0), Yield::Matched { key: Key::Is("k".into()), groups: vec![group("n", "int", Got::Refused("4x2".into()))] }),
        tried("b", "\"q\"", None, Yield::PassedOver),
    ];
    assert_eq!(
        rows_json(&rows),
        r#"[{"line":"n=4x2","log":"a","stamp":"1970-01-01 00:00:00.000","verdict":"matched","key":"key k","groups":[["n: \"4x2\" refused as int","refused"]]},{"line":"\"q\"","log":"b","stamp":"no stamp","verdict":"passed over","key":"","groups":[]}]"#
    );
}

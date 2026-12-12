//! C-050: the object feed. Every object's value, state (a class with a mark and a word, by the
//! first rule that holds), staleness and marker place, exact: first on the fold itself with a
//! clock the test holds, then live, over the snapshot route and the stream, against a session fed
//! by the bench's OPC UA server and a log the test writes.

use crate::common;

use std::time::Duration;

use common::*;
use serde_json::{Value, json};
use std::collections::BTreeSet;

use veredas_supervisao::binding::Binding;
use veredas_supervisao::feed::{Fold, Item};
use veredas_supervisao::state::{Reading, StateClass};
use veredas_supervisao::{Host, config};

/// The example grown by what the reference's plant lacks: a keyed position, a text mode, a rule
/// over another series, a text series only a rule reads, a time, a lighter rule first, ranges not
/// starting at 0, a rule bound to a key, and shorter freshness bounds for a test's clock.
fn grown(mut ex: Example) -> Example {
    ex.project.push_str(r#"
[[rule]]
name = "doors"
pattern = "DOOR (?P<door>\\w+)"
scope = "sorter"

[[rule]]
name = "stamps"
pattern = "DONE at=(?P<done>[0-9: .-]+)$"
scope = "sorter"
types = { done = "time" }
"#);
    ex.project.push_str("\n[[rule]]\nname = \"positions\"\npattern = \"POS item=(?P<item>\\\\w+) at=(?P<at>[0-9.]+)\"\nscope = \"sorter\"\ntypes = { at = \"float\" }\nkey = \"item\"\n\n[[rule]]\nname = \"modes\"\npattern = \"MODE (?P<mode>\\\\w+)\"\nscope = \"sorter\"\n");
    let extra = "\n[[object]]\nid = \"tracked\"\nlabel = \"Tracked\"\nvalue = { source = \"sorter\", series = \"at\" }\nshow = \"move\"\npath = \"loop\"\nstale_after_ms = 1500\n\n[[object]]\nid = \"tracked-default\"\nlabel = \"Tracked, default bound\"\nvalue = { source = \"sorter\", series = \"at\" }\nshow = \"move\"\npath = \"loop\"\n\n[[object]]\nid = \"tracked-a1\"\nlabel = \"A1\"\nvalue = { source = \"sorter\", series = \"at\", key = \"A1\" }\nshow = \"move\"\npath = \"loop\"\n\n[[object]]\nid = \"at-b2\"\nlabel = \"B2 at\"\nvalue = { source = \"sorter\", series = \"at\", key = \"B2\" }\nstates = [ { above = 40, state = \"warn\", word = \"far\" } ]\n\n[[object]]\nid = \"mode\"\nlabel = \"Mode\"\nvalue = { source = \"sorter\", series = \"mode\" }\nstates = [ { equals = \"jam\", state = \"warn\", word = \"jammed\" } ]\nnormal = \"running\"\n\n[[object]]\nid = \"outlet-9\"\nlabel = \"Outlet 9\"\nvalue = { source = \"plc\", series = \"fill1\" }\nstates = [ { equals = 2, series = \"infeed\", state = \"alarm\", word = \"infeed fault\" }, { at_least = 100, state = \"warn\", word = \"full\" } ]\n\n[[dashboard]]";
    let more = r#"
[[object]]
id = "lighter-first"
label = "Lighter first"
value = { source = "plc", series = "fill1" }
states = [ { at_least = 80, state = "near", word = "high" }, { at_least = 100, state = "alarm", word = "over" } ]

[[object]]
id = "tank"
label = "Tank"
value = { source = "plc", series = "fill2" }
show = "level"
range = [50, 150]

[[object]]
id = "swing"
label = "Swing"
value = { source = "plc", series = "p1" }
show = "move"
path = "loop"
range = [-50, 50]

[[object]]
id = "door-text"
label = "Door, as text"
value = { source = "plc", series = "fill1" }
states = [ { equals = "0", source = "sorter", series = "door", state = "warn", word = "door code 0" } ]

[[object]]
id = "door-num"
label = "Door, as a number"
value = { source = "plc", series = "fill1" }
states = [ { equals = 0, source = "sorter", series = "door", state = "warn", word = "door zero" } ]

[[object]]
id = "done"
label = "Done"
value = { source = "sorter", series = "done" }

[[object]]
id = "tracked-tenths"
label = "Tracked, to a tenth"
value = { source = "sorter", series = "at" }
show = "move"
path = "loop"
decimals = 1

[[object]]
id = "near-b2"
label = "Near B2"
value = { source = "plc", series = "fill1" }
states = [ { above = 40, source = "sorter", series = "at", key = "B2", state = "warn", word = "B2 far" } ]

[[dashboard]]"#;
    ex.binding = ex.binding.replacen("\n[[dashboard]]", extra, 1).replacen("\n[[dashboard]]", more, 1).replace("stale_after_ms = 30000", "stale_after_ms = 1500");
    ex
}

/// The samples of a data frame, read as the peer reads the instance's stream.
fn frame(text: &str) -> Vec<veredas_portal::peer::PeerSample> {
    let v: Value = serde_json::from_str(text).unwrap();
    serde_json::from_value(v["samples"].clone()).unwrap()
}

fn binding_of(ex: &Example) -> Binding {
    let dir = tempfile::tempdir().unwrap();
    config::load_file(&write_example(dir.path(), ex)).unwrap().sessions.remove(0).binding
}

#[test]
fn the_fold_reads_every_object_exactly() {
    let b = binding_of(&grown(example()));
    let o = |id: &str| b.object(id).unwrap();
    let mut f = Fold::new(&b);

    // Nothing arrived: no value, read as stale.
    let v = f.view(o("outlet-1"), true, 0);
    assert_eq!((v.value, v.text, v.state, v.word.as_str(), v.stale, v.since_ms, v.level), (None, None, StateClass::Stale, "no value", true, None, None));

    // A level: its fill by the value's place in the range, clamped; its state by the first rule.
    for (i, (x, text, state, word, level)) in [
        (35.0, "35", StateClass::Normal, "ok", 0.35),
        (80.0, "80", StateClass::Near, "near full", 0.8),
        (85.25, "85", StateClass::Near, "near full", 0.8525),
        (100.0, "100", StateClass::Warn, "full", 1.0),
        (120.0, "120", StateClass::Warn, "full", 1.0),
        (-5.0, "-5", StateClass::Normal, "ok", 0.0),
    ]
    .into_iter()
    .enumerate()
    {
        f.sample("plc", "fill1", None, 1_000, x, 1 + i as u64, 5_000);
        let v = f.view(o("outlet-1"), true, 9_000);
        assert_eq!((v.value, v.text.as_deref(), v.state, v.word.as_str(), v.stale, v.since_ms, v.level), (Some(Reading::Num(x)), Some(text), state, word, false, Some(5_000), Some(level)), "{x}");
    }
    // An older sample never replaces a newer one; a later one under an equal index does (the
    // ingest's count orders them), and the same sample read again does not.
    f.sample("plc", "fill1", None, 999, 50.0, 7, 6_000);
    assert_eq!(f.view(o("outlet-1"), true, 9_000).value, Some(Reading::Num(-5.0)));
    f.sample("plc", "fill1", None, 1_000, 60.0, 8, 6_000);
    assert_eq!(f.view(o("outlet-1"), true, 9_000).value, Some(Reading::Num(60.0)));
    f.sample("plc", "fill1", None, 1_000, 60.0, 8, 7_000);
    f.sample("plc", "fill1", None, 1_000, 61.0, 6, 7_000);
    assert_eq!((f.view(o("outlet-1"), true, 9_000).value, f.view(o("outlet-1"), true, 9_000).since_ms), (Some(Reading::Num(60.0)), Some(6_000)), "the same sample again, or an earlier line under the stamp, is no arrival");
    // Its source not live: stale, the last value kept.
    let v = f.view(o("outlet-1"), false, 9_000);
    assert_eq!((v.value, v.text.as_deref(), v.state, v.word.as_str(), v.stale), (Some(Reading::Num(60.0)), Some("60"), StateClass::Stale, "stale", true));

    // A code read by equals; anything no rule names is normal, with the object's word.
    for (i, (x, state, word)) in [(0.0, StateClass::Warn, "stopped"), (2.0, StateClass::Alarm, "fault"), (1.0, StateClass::Normal, "running"), (1.5, StateClass::Normal, "running")].into_iter().enumerate() {
        f.sample("plc", "infeed", None, 2_000, x, 1 + i as u64, 2_000);
        let v = f.view(o("infeed"), true, 2_000);
        assert_eq!((v.state, v.word.as_str()), (state, word), "{x}");
    }
    // A rule over another series: the outlet reads alarm while the infeed reads 2, whatever its fill.
    f.sample("plc", "infeed", None, 3_000, 2.0, 5, 3_000);
    f.sample("plc", "fill1", None, 3_000, 100.0, 9, 3_000);
    assert_eq!((f.view(o("outlet-9"), true, 3_000).state, f.view(o("outlet-9"), true, 3_000).word), (StateClass::Alarm, "infeed fault".to_string()));
    f.sample("plc", "infeed", None, 3_001, 1.0, 6, 3_001);
    assert_eq!((f.view(o("outlet-9"), true, 3_001).state, f.view(o("outlet-9"), true, 3_001).word), (StateClass::Warn, "full".to_string()));

    // Decimals as the object says; the rule below.
    f.sample("plc", "speed", None, 1, 0.44, 1, 1);
    let v = f.view(o("speed"), true, 1);
    assert_eq!((v.text.as_deref(), v.state, v.word.as_str()), (Some("0.4"), StateClass::Warn, "slow"));
    f.sample("plc", "speed", None, 2, 1.5, 2, 2);
    assert_eq!((f.view(o("speed"), true, 2).text.as_deref(), f.view(o("speed"), true, 2).word.as_str()), (Some("1.5"), "running"));

    // A freshness bound: fresh at the bound, stale past it, though the source is live.
    f.sample("sorter", "rate", None, 10, 97.5, 1, 10_000);
    let v = f.view(o("read-rate"), true, 11_500);
    assert_eq!((v.state, v.word.as_str(), v.text.as_deref(), v.stale), (StateClass::Alarm, "under 98 %", Some("97.5"), false));
    let v = f.view(o("read-rate"), true, 11_501);
    assert_eq!((v.state, v.word.as_str(), v.text.as_deref(), v.stale), (StateClass::Stale, "stale", Some("97.5"), true));

    // A marker by its place along the path, from a data event as the instance's stream carries it
    // (the peer's samples, read from the frame's text as the peer reads it); a series no object
    // reads, and a sample with no finite value (NaN or an infinity, `null` on the wire), change
    // nothing. (A frame the peer cannot read never reaches the fold: the peer's to refuse.)
    f.data(&frame(r#"{"type":"data","samples":[{"src":"plc","ser":"p1","k":null,"ms":5,"v":25.0,"n":1},{"src":"plc","ser":"zz","k":null,"ms":5,"v":1.0,"n":1}]}"#), 100);
    f.data(&frame(r#"{"type":"data","samples":[{"src":"plc","ser":"p1","k":null,"ms":6,"v":null,"n":2}]}"#), 100);
    let v = f.view(o("parcel-1"), true, 100);
    assert_eq!((v.place, v.level, v.items.len(), v.state), (Some(0.25), None, 0, StateClass::Normal));
    f.data(&frame(r#"{"type":"data","samples":[{"src":"plc","ser":"p1","k":null,"ms":7,"v":130.0,"n":2}]}"#), 100);
    assert_eq!(f.view(o("parcel-1"), true, 100).place, Some(1.0));
    assert_eq!(f.view(o("parcel-2"), true, 100).place, None, "no value, no place");

    // Markers per key: every key with its place, forgotten past the bound.
    f.data(&frame(r#"{"type":"data","samples":[{"src":"sorter","ser":"at","k":"B2","ms":1,"v":50.0,"n":1},{"src":"sorter","ser":"at","k":"A1","ms":1,"v":10.0,"n":2}]}"#), 20_000);
    let v = f.view(o("tracked"), true, 20_000);
    // The value is the latest sample whatever its key (the frame's last, on an equal index).
    assert_eq!((v.value.clone(), v.text.as_deref(), v.state, v.stale), (Some(Reading::Num(10.0)), Some("10"), StateClass::Normal, false));
    // With no bound of its own, a key is forgotten 10 s after its last sample.
    let ids = |v: &veredas_supervisao::feed::ObjectView| v.items.iter().map(|i| i.key.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&f.view(o("tracked-default"), true, 30_000)), ["A1", "B2"]);
    assert_eq!(ids(&f.view(o("tracked-default"), true, 30_001)), Vec::<String>::new());
    assert_eq!((v.place, v.items.clone()), (None, vec![Item { key: "A1".into(), place: 0.1, text: "10".into() }, Item { key: "B2".into(), place: 0.5, text: "50".into() }]));
    f.sample("sorter", "at", Some("A1"), 2, 20.0, 3, 21_000);
    assert_eq!(f.view(o("tracked"), true, 21_501).items, vec![Item { key: "A1".into(), place: 0.2, text: "20".into() }], "B2 last moved 1501 ms ago");
    assert_eq!(f.view(o("tracked"), true, 22_501).items, vec![], "both forgotten");
    // A key's older sample never replaces its newer one.
    f.sample("sorter", "at", Some("A1"), 1, 90.0, 4, 22_600);
    assert_eq!(f.view(o("tracked"), true, 22_600).items, vec![], "an older sample is not a new arrival");
    // Bound to one key, a marker is one place, that key's; a value is that key's, whatever the
    // other keys did since, and never forgotten while its source is live.
    let v = f.view(o("tracked-a1"), true, 90_000);
    assert_eq!((v.place, v.items.clone(), v.text.as_deref()), (Some(0.2), vec![], Some("20")));
    let v = f.view(o("at-b2"), true, 90_000);
    assert_eq!((v.text.as_deref(), v.state, v.word.as_str(), v.stale), (Some("50"), StateClass::Warn, "far", false));
    f.sample("sorter", "at", Some("C3"), 9, 99.0, 5, 90_000);
    assert_eq!((f.view(o("at-b2"), true, 90_000).text.as_deref(), f.view(o("tracked-a1"), true, 90_000).place), (Some("50"), Some(0.2)));
    assert_eq!(f.view(o("tracked"), true, 90_000).items, vec![Item { key: "C3".into(), place: 0.99, text: "99".into() }]);

    // Text arrives through the ingest's cache: compared as text, exactly; a newer cached value of
    // a numeric series heals a missed frame; an older one is ignored.
    f.cached("sorter", "mode", 5, "jam", 0, 1, 30_000);
    let v = f.view(o("mode"), true, 30_000);
    assert_eq!((v.value, v.text.as_deref(), v.state, v.word.as_str()), (Some(Reading::Text("jam".into())), Some("jam"), StateClass::Warn, "jammed"));
    f.cached("sorter", "mode", 6, "Jam", 0, 2, 30_001);
    assert_eq!(f.view(o("mode"), true, 30_001).state, StateClass::Normal);
    f.cached("plc", "speed", 3, "1.75", 0, 3, 30_002);
    assert_eq!(f.view(o("speed"), true, 30_002).value, Some(Reading::Num(1.75)));
    f.cached("plc", "speed", 2, "9", 0, 4, 30_003);
    assert_eq!(f.view(o("speed"), true, 30_003).value, Some(Reading::Num(1.75)));
    // No sample stored is no value; an empty text is a value, taken with its state.
    let mut t = Fold::new(&b);
    t.cached("sorter", "mode", 0, "", 0, 0, 1_000);
    assert_eq!(t.view(o("mode"), true, 1_000).value, None, "nothing stored yet");
    t.cached("sorter", "mode", 5, "jam", 0, 1, 1_000);
    t.cached("sorter", "mode", 6, "", 0, 2, 2_000);
    let v = t.view(o("mode"), true, 2_000);
    assert_eq!((v.value, v.text.as_deref(), v.state, v.word.as_str(), v.since_ms), (Some(Reading::Text(String::new())), Some(""), StateClass::Normal, "running", Some(2_000)));
    // A new sample under the same stamp (the count moved) is taken; the same entry polled again
    // keeps its arrival.
    t.cached("sorter", "mode", 7, "jam", 0, 3, 3_000);
    t.cached("sorter", "mode", 7, "run", 0, 4, 4_000);
    let v = t.view(o("mode"), true, 4_000);
    assert_eq!((v.text.as_deref(), v.state, v.since_ms), (Some("run"), StateClass::Normal, Some(4_000)));
    t.cached("sorter", "mode", 7, "run", 0, 4, 9_000);
    assert_eq!(t.view(o("mode"), true, 9_000).since_ms, Some(4_000), "polled again, not a new arrival");
    // At an equal stamp the ingest's count orders two lines, whichever way each came. The cache
    // trails the frames (polled while it still holds an earlier line): a count no higher than the
    // frame held neither brings back the older value nor stamps the arrival again; a higher one (a
    // frame lost to a lag) is taken.
    let mut q = Fold::new(&b);
    q.data(&frame(r#"{"type":"data","samples":[{"src":"sorter","ser":"rate","k":null,"ms":1000,"v":97.5,"n":1}]}"#), 10_000);
    q.data(&frame(r#"{"type":"data","samples":[{"src":"sorter","ser":"rate","k":null,"ms":1000,"v":99.0,"n":2}]}"#), 10_050);
    q.cached("sorter", "rate", 1000, "97.5", 0, 1, 10_400);
    let v = q.view(o("read-rate"), true, 10_400);
    assert_eq!((v.text.as_deref(), v.state, v.since_ms), (Some("99.0"), StateClass::Normal, Some(10_050)), "the newer of the two under one stamp");
    q.cached("sorter", "rate", 1000, "99", 0, 2, 10_900);
    assert_eq!(q.view(o("read-rate"), true, 10_900).since_ms, Some(10_050), "its own sample, not a new arrival");
    let v = q.view(o("read-rate"), true, 11_551);
    assert_eq!((v.state, v.stale), (StateClass::Stale, true), "stale past its bound from the frame's arrival");
    q.cached("sorter", "rate", 1000, "97", 0, 3, 12_000);
    let v = q.view(o("read-rate"), true, 12_000);
    assert_eq!((v.text.as_deref(), v.state, v.since_ms), (Some("97.0"), StateClass::Alarm, Some(12_000)), "a sample the frames missed, taken");
    // A lag lost a pass's two frames (99.5 then 97.5, counts 2 and 3) and the next pass's 99
    // (count 4) arrived; the cache, refreshed after the lost pass, still holds 97.5 at count 3.
    let mut p = Fold::new(&b);
    p.data(&frame(r#"{"type":"data","samples":[{"src":"sorter","ser":"rate","k":null,"ms":1000,"v":99.0,"n":4}]}"#), 10_000);
    p.cached("sorter", "rate", 1000, "97.5", 0, 3, 10_100);
    let v = p.view(o("read-rate"), true, 10_100);
    assert_eq!((v.text.as_deref(), v.state, v.since_ms), (Some("99.0"), StateClass::Normal, Some(10_000)), "a cache behind the frames after a lag");
    // The cache polled before its own frame was read (the stream's select picks either): the frame
    // is the same sample, no new arrival; a later line whose frame a lag lost is then taken.
    let mut r = Fold::new(&b);
    r.cached("sorter", "rate", 1000, "97.5", 0, 1, 10_000);
    r.data(&frame(r#"{"type":"data","samples":[{"src":"sorter","ser":"rate","k":null,"ms":1000,"v":97.5,"n":1}]}"#), 10_050);
    assert_eq!(r.view(o("read-rate"), true, 10_050).since_ms, Some(10_000), "its own frame read after the cache");
    r.cached("sorter", "rate", 1000, "99", 0, 2, 10_500);
    let v = r.view(o("read-rate"), true, 10_500);
    assert_eq!((v.text.as_deref(), v.state, v.since_ms), (Some("99.0"), StateClass::Normal, Some(10_500)), "a later line the frames lost");
    // A keyed series counts every key: two keys framed under one stamp, the cache trailing at the
    // first; the value stays the second's, with its frame's arrival.
    let mut kq = Fold::new(&b);
    kq.data(&frame(r#"{"type":"data","samples":[{"src":"sorter","ser":"at","k":"A1","ms":1000,"v":40.0,"n":1}]}"#), 10_000);
    kq.data(&frame(r#"{"type":"data","samples":[{"src":"sorter","ser":"at","k":"B2","ms":1000,"v":60.0,"n":2}]}"#), 10_050);
    kq.cached("sorter", "at", 1000, "40", 2, 1, 10_400);
    let v = kq.view(o("tracked"), true, 10_400);
    assert_eq!((v.text.as_deref(), v.since_ms, v.items.len()), (Some("60"), Some(10_050), 2), "the later key's sample under one stamp");
    // A keyed marker's items each at its decimals, its place clamped.
    let mut k = Fold::new(&b);
    k.sample("sorter", "at", Some("A1"), 1, 10.25, 1, 1_000);
    k.sample("sorter", "at", Some("B2"), 1, 130.0, 2, 1_000);
    assert_eq!(k.view(o("tracked-tenths"), true, 1_000).items, vec![Item { key: "A1".into(), place: 0.1025, text: "10.2".into() }, Item { key: "B2".into(), place: 1.0, text: "130.0".into() }]);
    // A rule over another series that has no value yet holds nothing: never the object's own.
    let mut n = Fold::new(&b);
    n.sample("plc", "fill1", None, 1, 100.0, 1, 1_000);
    let v = n.view(o("near-b2"), true, 1_000);
    assert_eq!((v.state, v.word.as_str()), (StateClass::Normal, "ok"));

    // Away, by the source's health: waiting is away only once the source has delivered (portal
    // reads an OPC source reconnecting, and a channel whose peer left, as waiting).
    // By portal's label for each state, as the instance's snapshot serves it; a label this reader
    // does not know is away.
    use veredas_supervisao::feed::away;
    for (state, before_first, after_first) in [("live", false, false), ("waiting", false, true), ("idle", true, true), ("retrying", true, true), ("ended", true, true), ("failed", true, true), ("unknown", true, true)] {
        assert_eq!((away(state, 0), away(state, 1)), (before_first, after_first), "{state}");
    }

    // A series the ingest counts keys on is keyed before any frame carried one, from its first key:
    // its markers come per key, never one place for the latest sample whatever its key; without
    // keys, one place.
    for keys in [1, 2] {
        let mut g = Fold::new(&b);
        g.cached("sorter", "at", 5, "42", keys, 5, 1_000);
        let v = g.view(o("tracked"), true, 1_000);
        assert_eq!((v.place, v.items.clone(), v.text.as_deref()), (None, vec![], Some("42")), "{keys} key(s)");
        assert_eq!(g.view(o("tracked"), true, 1_000_000).place, None, "never one place, however long ({keys} key(s))");
    }
    let mut g = Fold::new(&b);
    g.cached("sorter", "at", 5, "42", 0, 6, 1_000);
    assert_eq!(g.view(o("tracked"), true, 1_000).place, Some(0.42));

    // A change is anything but the arrival: a value, a level, a place or the markers moving is
    // one; the same reading arriving again is not; a value stuck at NaN is the same as itself.
    let mut g = Fold::new(&b);
    g.sample("plc", "fill2", None, 1, 85.0, 1, 1_000);
    let before = g.view(o("outlet-2"), true, 1_000);
    g.sample("plc", "fill2", None, 2, 85.0, 2, 2_000);
    let again = g.view(o("outlet-2"), true, 2_000);
    assert!(before.same(&again) && before.since_ms != again.since_ms);
    g.sample("plc", "fill2", None, 3, 90.0, 3, 3_000);
    let moved = g.view(o("outlet-2"), true, 3_000);
    assert_eq!((moved.state, moved.word.as_str(), moved.level), (StateClass::Near, "near full", Some(0.9)));
    assert!(!before.same(&moved), "a level moving inside its state is a change");
    g.sample("plc", "p1", None, 1, 25.0, 1, 1_000);
    let at25 = g.view(o("parcel-1"), true, 1_000);
    g.sample("plc", "p1", None, 2, 26.0, 2, 1_000);
    assert!(!at25.same(&g.view(o("parcel-1"), true, 1_000)), "a marker moving is a change");
    g.sample("sorter", "at", Some("A1"), 1, 10.0, 1, 1_000);
    let one = g.view(o("tracked"), true, 1_000);
    g.sample("sorter", "at", Some("B2"), 1, 10.0, 2, 1_000);
    assert!(!one.same(&g.view(o("tracked"), true, 1_000)), "a marker more is a change");
    g.cached("plc", "fill1", 10, "NaN", 0, 7, 1_000);
    let nan = g.view(o("outlet-1"), true, 1_000);
    assert_eq!((nan.to_json()["value"].clone(), nan.text.as_deref()), (Value::Null, Some("NaN")));
    assert!(nan.same(&g.view(o("outlet-1"), true, 5_000)), "NaN is the same as itself");

    // A state alone is a change: the same reading with its source away, past its bound, or with
    // its state flipped by a rule over another series.
    let mut g = Fold::new(&b);
    g.sample("plc", "fill1", None, 1, 35.0, 1, 1_000);
    let here = g.view(o("outlet-1"), true, 1_000);
    assert!(!here.same(&g.view(o("outlet-1"), false, 1_000)), "stale with its source away");
    g.sample("sorter", "rate", None, 1, 99.0, 1, 1_000);
    assert!(!g.view(o("read-rate"), true, 2_500).same(&g.view(o("read-rate"), true, 2_501)), "stale past its bound");
    g.sample("plc", "fill1", None, 2, 100.0, 2, 1_000);
    g.sample("plc", "infeed", None, 2, 2.0, 1, 1_000);
    let alarm = g.view(o("outlet-9"), true, 1_000);
    g.sample("plc", "infeed", None, 3, 1.0, 2, 1_000);
    let warn = g.view(o("outlet-9"), true, 1_000);
    assert_eq!((alarm.state, warn.state, alarm.text.clone(), warn.text.clone()), (StateClass::Alarm, StateClass::Warn, Some("100".to_string()), Some("100".to_string())));
    assert!(!alarm.same(&warn), "a state flipped by another series, the value unchanged");

    // The first rule that holds, never the weightiest: where the lighter comes first, 100 reads it.
    let v = g.view(o("lighter-first"), true, 1_000);
    assert_eq!((v.state, v.word.as_str()), (StateClass::Near, "high"));
    // `below` is strict: at its bound the speed runs.
    g.sample("plc", "speed", None, 1, 0.5, 1, 1_000);
    let v = g.view(o("speed"), true, 1_000);
    assert_eq!((v.state, v.word.as_str()), (StateClass::Normal, "running"));
    // A range not starting at 0: a level and a place by the value's place in it, clamped.
    for (i, (x, at)) in [(50.0, 0.0), (100.0, 0.5), (125.0, 0.75), (150.0, 1.0), (40.0, 0.0), (160.0, 1.0)].into_iter().enumerate() {
        g.sample("plc", "fill2", None, 5, x, 1 + i as u64, 1_000);
        assert_eq!(g.view(o("tank"), true, 1_000).level, Some(at), "{x}");
    }
    for (i, (x, at)) in [(-50.0, 0.0), (0.0, 0.5), (25.0, 0.75), (50.0, 1.0), (-60.0, 0.0)].into_iter().enumerate() {
        g.sample("plc", "p1", None, 5, x, 1 + i as u64, 1_000);
        assert_eq!(g.view(o("swing"), true, 1_000).place, Some(at), "{x}");
    }
    // A rule over a text series no object reads compares as text: "0" is the text "0", never the
    // number 0.
    g.cached("sorter", "door", 5, "0", 0, 8, 1_000);
    let (t, n) = (g.view(o("door-text"), true, 1_000), g.view(o("door-num"), true, 1_000));
    assert_eq!((t.state, t.word.as_str(), n.state), (StateClass::Warn, "door code 0", StateClass::Normal));
    // A time reads as the ingest renders it, whichever way it came: a frame's epoch milliseconds
    // are not taken.
    g.cached("sorter", "done", 5, "2026-11-10 12:00:00", 0, 9, 1_000);
    g.data(&frame(r#"{"type":"data","samples":[{"src":"sorter","ser":"done","k":null,"ms":6,"v":1762776060000.0,"n":10}]}"#), 2_000);
    let v = g.view(o("done"), true, 2_000);
    assert_eq!((v.value, v.text.as_deref()), (Some(Reading::Text("2026-11-10 12:00:00".into())), Some("2026-11-10 12:00:00")));
    // A rule bound to a key reads that key's sample, whatever the other keys did since.
    g.sample("sorter", "at", Some("B2"), 1, 50.0, 1, 1_000);
    g.sample("sorter", "at", Some("A1"), 2, 10.0, 2, 1_000);
    let v = g.view(o("near-b2"), true, 1_000);
    assert_eq!((v.state, v.word.as_str()), (StateClass::Warn, "B2 far"));
    // A key's later sample at an equal index replaces the one before, its arrival the new one;
    // the same sample read again keeps the arrival.
    let mut h = Fold::new(&b);
    h.sample("sorter", "at", Some("A1"), 2, 20.0, 1, 1_000);
    h.sample("sorter", "at", Some("A1"), 2, 30.0, 2, 2_000);
    h.sample("sorter", "at", Some("A1"), 2, 30.0, 2, 3_000);
    assert_eq!(h.view(o("tracked"), true, 3_500).items, vec![Item { key: "A1".into(), place: 0.3, text: "30".into() }]);
    assert_eq!(h.view(o("tracked"), true, 3_501).items, vec![]);

    // The status as the page reads it, from the instance's snapshot: running, the switch, the
    // store's now, and each source's health as the instance labels it, its detail where it has one
    // (its count and its arrivals the feed's own); no snapshot, a session not running, its switch
    // read as off, no health known.
    use veredas_supervisao::feed::status;
    let snap = veredas_portal::peer::PeerSnapshot {
        session_name: "the loop".into(), is_running: true, started_ms: 1, start_ms: Some(1), window_ms: None, store_now_ms: 5_000, arrival_now_ms: 5_000, writes_armed: true, sources: vec![],
        as_served: json!({ "health": {
            "plc": { "state": "idle", "detail": "silent for 25 s", "count": 3, "last_arrival_ms": 1, "last_ts": null, "history_read": null },
            "sorter": { "state": "live", "detail": null, "count": 9, "last_arrival_ms": 2, "last_ts": null, "history_read": null },
        } }),
    };
    assert_eq!(status(Some(&snap)), json!({ "running": true, "writes_armed": true, "now_ms": 5_000, "health": { "plc": { "state": "idle", "detail": "silent for 25 s" }, "sorter": { "state": "live", "detail": null } } }));
    let none = status(None);
    assert_eq!((none["running"].clone(), none["writes_armed"].clone(), none["health"].clone()), (json!(false), json!(false), json!({})));

    // The page's form of a view.
    f.sample("plc", "fill2", None, 1, 85.0, 1, 40_000);
    assert_eq!(f.view(o("outlet-2"), true, 40_000).to_json(), json!({
        "id": "outlet-2", "value": 85.0, "text": "85", "state": "near", "mark": "\u{25A0}", "word": "near full", "stale": false,
        "since_ms": 40_000, "level": 0.85, "place": null, "items": [],
    }));
    assert_eq!(f.view(o("tracked"), true, 100_000).to_json()["items"], json!([]));
    assert_eq!(f.view(o("mode"), true, 30_001).to_json()["value"], json!("Jam"));
    assert_eq!([StateClass::Normal, StateClass::Near, StateClass::Warn, StateClass::Alarm, StateClass::Disabled, StateClass::Stale].map(|c| c.mark()), ["\u{25CF}", "\u{25A0}", "\u{25A0}", "!", "\u{25A8}", "\u{25CC}"]);
}

/// Keys that come and go leave nothing behind (C-056's long run found the fold holding every key it
/// had seen): a key no object or rule names is dropped once no marker of its series would show it
/// (the longest of their bounds), the series weighed at most once a second; a key an object or a
/// rule names is held, and read, whatever its age; a series no marker shows holds no key unnamed.
#[test]
fn keys_that_come_and_go_leave_nothing_behind() {
    let mut ex = grown(example());
    let rule = "key = \"B2\", state = \"warn\", word = \"B2 far\"";
    assert!(ex.binding.contains(rule));
    ex.binding = ex.binding.replace(rule, "key = \"R9\", state = \"warn\", word = \"R9 far\"");
    let b = binding_of(&ex);
    let o = |id: &str| b.objects.iter().find(|x| x.id == id).unwrap();
    let ids = |v: &veredas_supervisao::feed::ObjectView| v.items.iter().map(|i| i.key.clone()).collect::<Vec<_>>();
    let mut f = Fold::new(&b);
    // Keys objects name (A1, B2) and one a rule alone names (R9), each sampled once, first.
    f.sample("sorter", "at", Some("A1"), 1, 20.0, 1, 0);
    f.sample("sorter", "at", Some("B2"), 1, 50.0, 2, 0);
    f.sample("sorter", "at", Some("R9"), 1, 70.0, 3, 0);
    // Ten thousand keys, a new one a second, each said once.
    let at = |i: i64| 1_000 + i * 1_000;
    for i in 0..10_000 {
        f.sample("sorter", "at", Some(&format!("K{i}")), 2 + i, (i % 100) as f64, 4 + i as u64, at(i));
    }
    let now = at(9_999);
    // The longest bound of the series' markers is the default 10 s (`tracked`'s own is 1.5 s): the
    // keys of the last 10 s, the oldest at the bound itself, and the three named.
    let shown: Vec<String> = (9_989..10_000).map(|i| format!("K{i}")).collect();
    assert_eq!(f.keys_held(), shown.len() + 3);
    assert_eq!(ids(&f.view(o("tracked-default"), true, now)), shown);
    assert_eq!(ids(&f.view(o("tracked"), true, now)), ["K9998", "K9999"]);
    // The named keys are read whatever their age: an object's place and value, a rule's value.
    f.sample("plc", "fill1", None, 1, 10.0, 1, now);
    assert_eq!(f.view(o("tracked-a1"), true, now).place, Some(0.2));
    let v = f.view(o("at-b2"), true, now);
    assert_eq!((v.text.as_deref(), v.state, v.word.as_str()), (Some("50"), StateClass::Warn, "far"));
    let v = f.view(o("near-b2"), true, now);
    assert_eq!((v.state, v.word.as_str()), (StateClass::Warn, "R9 far"));
    // Between two weighings new keys are held: the cost of keys that come and go is one bound's
    // keys and one second's; the next weighing past the bound leaves the newest and the named.
    for j in 0..50 {
        f.sample("sorter", "at", Some(&format!("L{j}")), 20_000 + j, 1.0, 20_000 + j as u64, now + 1 + j);
    }
    assert_eq!(f.keys_held(), shown.len() + 3 + 50);
    f.sample("sorter", "at", Some("M"), 30_000, 1.0, 30_000, now + 11_000);
    assert_eq!(f.keys_held(), 1 + 3);
    assert_eq!(ids(&f.view(o("tracked-default"), true, now + 11_000)), ["M"]);
    // A series no marker shows holds no key it is not named by; its value is its latest sample.
    f.sample("plc", "fill1", Some("X1"), 2, 30.0, 2, now + 11_000);
    f.sample("plc", "fill1", Some("X2"), 3, 40.0, 3, now + 13_000);
    assert_eq!(f.keys_held(), 1 + 3);
    assert_eq!(f.view(o("outlet-9"), true, now + 13_000).value, Some(Reading::Num(40.0)));
    // A series gone silent keeps none either: the tick weighs every series, a sample of it or not.
    f.weigh_keys(now + 11_000 + 5_000);
    assert_eq!(f.keys_held(), 1 + 3, "M within the bound");
    f.weigh_keys(now + 11_000 + 10_001);
    assert_eq!(f.keys_held(), 3, "only the named, M past the bound");
    // The clock gone back weighs at once, never waits for it to catch up: a key from before the
    // step (Z, at 200 s) reads as younger and is held, the keys after it weighed each second.
    let mut g = Fold::new(&b);
    g.sample("sorter", "at", Some("Z"), 1, 1.0, 1, 200_000);
    for i in 0..21 {
        g.sample("sorter", "at", Some(&format!("S{i}")), 2 + i, 1.0, 2 + i as u64, 100_000 + i * 1_000);
    }
    assert_eq!(g.keys_held(), 11 + 1, "S10 to S20, and Z");
}

/// Which keys a series holds is set by the markers that show its keys (those bound to no key) and
/// the longest of their bounds, whatever their order: every arrangement of two and of three markers
/// on one keyed series, each bound to no key or to one, its bound under the default, past it or
/// none. A marker bound to one key holds that key, read whatever its age, and no other.
#[test]
fn every_arrangement_of_a_series_markers_holds_the_keys_its_keyless_markers_show() {
    use veredas_supervisao::binding::KEY_FORGET_MS;
    let kinds: Vec<(bool, Option<i64>)> = [false, true].into_iter().flat_map(|keyed| [None, Some(4_000), Some(30_000)].map(|b| (keyed, b))).collect();
    let mut arrangements: Vec<Vec<(bool, Option<i64>)>> = Vec::new();
    for a in &kinds {
        for b in &kinds {
            arrangements.push(vec![*a, *b]);
            for c in &kinds {
                arrangements.push(vec![*a, *b, *c]);
            }
        }
    }
    assert_eq!(arrangements.len(), 36 + 216);
    let bound = |b: &Option<i64>| b.unwrap_or(KEY_FORGET_MS as i64);
    let now = 99_000;
    let within = |w: i64| (0..100i64).filter(|i| now - i * 1_000 <= w).map(|i| format!("K{i}")).collect::<Vec<_>>();
    for arr in &arrangements {
        let mut ex = example();
        ex.project.push_str("\n[[rule]]\nname = \"positions\"\npattern = \"POS item=(?P<item>\\\\w+) at=(?P<at>[0-9.]+)\"\nscope = \"sorter\"\ntypes = { at = \"float\" }\nkey = \"item\"\n");
        let objects: String = arr
            .iter()
            .enumerate()
            .map(|(i, (keyed, b))| {
                let key = if *keyed { ", key = \"K0\"" } else { "" };
                let stale = b.map(|b| format!("stale_after_ms = {b}\n")).unwrap_or_default();
                format!("\n[[object]]\nid = \"m{i}\"\nlabel = \"M{i}\"\nvalue = {{ source = \"sorter\", series = \"at\"{key} }}\nshow = \"move\"\npath = \"loop\"\n{stale}")
            })
            .collect();
        ex.binding = ex.binding.replacen("\n[[dashboard]]", &format!("{objects}\n[[dashboard]]"), 1);
        ex.svg = ex.svg.replacen("</svg>", "  <circle id=\"m0\" r=\"4\" />\n  <circle id=\"m1\" r=\"4\" />\n  <circle id=\"m2\" r=\"4\" />\n</svg>", 1);
        let binding = binding_of(&ex);
        let mut f = Fold::new(&binding);
        // A hundred keys a second apart, K0 the oldest.
        for i in 0..100i64 {
            f.sample("sorter", "at", Some(&format!("K{i}")), 1 + i, i as f64, 1 + i as u64, i * 1_000);
        }
        let longest = arr.iter().filter(|(keyed, _)| !keyed).map(|(_, b)| bound(b)).max();
        let mut held: BTreeSet<String> = longest.map(within).unwrap_or_default().into_iter().collect();
        if arr.iter().any(|(keyed, _)| *keyed) {
            held.insert("K0".to_string());
        }
        assert_eq!(f.keys_held(), held.len(), "{arr:?}");
        for (i, (keyed, b)) in arr.iter().enumerate() {
            let v = f.view(b_obj(&binding, &format!("m{i}")), true, now);
            if *keyed {
                assert_eq!((v.value.clone(), v.items.len()), (Some(Reading::Num(0.0)), 0), "{arr:?}: m{i} reads K0 alone");
            } else {
                assert_eq!(v.items.iter().map(|i| i.key.clone()).collect::<Vec<_>>(), within(bound(b)), "{arr:?}: m{i} shows its own bound's keys");
            }
        }
    }
}

/// Which objects show a series' keys is read from `Show` whole: an object bound to no key shows
/// them only as a marker. Every other `show`, alone on a keyed series, holds no key unnamed, its
/// value the latest sample whatever its key; a marker, alone, holds its bound's keys.
#[test]
fn of_every_show_only_a_marker_holds_a_series_keys() {
    use veredas_supervisao::binding::Show;
    // Every `Show`, by a match the compiler holds whole: a new kind fails to build here.
    let every = [Show::State, Show::Level, Show::Value, Show::Move];
    for show in every {
        match show {
            Show::State | Show::Level | Show::Value | Show::Move => {}
        }
    }
    for show in every {
        let mut ex = example();
        ex.project.push_str("\n[[rule]]\nname = \"positions\"\npattern = \"POS item=(?P<item>\\\\w+) at=(?P<at>[0-9.]+)\"\nscope = \"sorter\"\ntypes = { at = \"float\" }\nkey = \"item\"\n");
        let path = if show == Show::Move { "path = \"loop\"\n" } else { "" };
        ex.binding = ex.binding.replacen("\n[[dashboard]]", &format!("\n[[object]]\nid = \"one\"\nlabel = \"One\"\nvalue = {{ source = \"sorter\", series = \"at\" }}\nshow = \"{}\"\n{path}\n[[dashboard]]", show.name()), 1);
        ex.svg = ex.svg.replacen("</svg>", "  <circle id=\"one\" r=\"4\" />\n</svg>", 1);
        let binding = binding_of(&ex);
        let one = b_obj(&binding, "one");
        assert_eq!(one.show, show);
        let mut f = Fold::new(&binding);
        for i in 0..30i64 {
            f.sample("sorter", "at", Some(&format!("K{i}")), 1 + i, i as f64, 1 + i as u64, i * 1_000);
        }
        let held = if show == Show::Move { 11 } else { 0 };
        assert_eq!(f.keys_held(), held, "{}", show.name());
        assert_eq!(f.view(one, true, 29_000).value, Some(Reading::Num(29.0)), "{}", show.name());
    }
}

/// The weighing comes at most once a second, on the tick and as keys come alike: a key past the
/// bound stays held through every tick of the second after a weighing (`feed::TICK` apart) and a
/// sample at its last millisecond, and goes at the weighing a second after.
#[test]
fn a_series_keys_are_weighed_at_most_once_a_second() {
    use veredas_supervisao::feed::TICK;
    let b = binding_of(&grown(example()));
    let mut f = Fold::new(&b);
    let tick = TICK.as_millis() as i64;
    assert_eq!(tick, 200);
    f.sample("sorter", "at", Some("P"), 1, 1.0, 1, 0);
    // Weighed at 10 s, P at the markers' longest bound: held.
    f.weigh_keys(10_000);
    assert_eq!(f.keys_held(), 1);
    // Past the bound now, but no weighing comes before a second has passed.
    for k in 1..5 {
        f.weigh_keys(10_000 + k * tick);
        assert_eq!(f.keys_held(), 1, "tick {k}");
    }
    f.sample("sorter", "at", Some("Q"), 2, 1.0, 2, 10_999);
    assert_eq!(f.keys_held(), 2, "a sample within the second weighs nothing");
    f.weigh_keys(11_000);
    assert_eq!(f.keys_held(), 1, "the weighing a second after: P gone, Q held");
}

fn b_obj<'a>(b: &'a Binding, id: &str) -> &'a veredas_supervisao::binding::Object {
    b.objects.iter().find(|o| o.id == id).unwrap()
}

fn snapshot(addr: std::net::SocketAddr) -> Value {
    let (status, v) = get(addr, "/s/loop/objects.json");
    assert_eq!(status, 200);
    v
}

#[test]
fn the_feed_follows_the_plant_live_over_the_snapshot_and_the_stream() {
    let dir = tempfile::tempdir().unwrap();
    let bench = plant(&dir.path().join("bench"));
    let path = write_example(dir.path(), &grown(live_example(&bench, false)));
    let log = dir.path().join("loop/sorts.log");
    std::fs::write(&log, "").unwrap();
    let cfg = joined(&path);
    let binding = cfg.sessions[0].binding.clone();
    let host = Host::start(cfg).unwrap();
    let addr = host.addr();
    let inst = Inst::of(&host, "loop");

    // The plant as the bench holds it, every object as the rules read it.
    assert!(wait(Duration::from_secs(20), || {
        let s = snapshot(addr);
        object(&s, "parcel-2")["place"] == json!(0.75) && object(&s, "outlet-3")["text"] == json!("100") && object(&s, "outlet-1")["state"] == json!("normal") && s["session"]["health"]["plc"]["state"] == json!("live")
    }), "{}", snapshot(addr));
    let s = snapshot(addr);
    let pick = |id: &str| { let o = object(&s, id); (o["text"].clone(), o["state"].clone(), o["word"].clone(), o["mark"].clone(), o["stale"].clone()) };
    assert_eq!(pick("outlet-1"), (json!("35"), json!("normal"), json!("ok"), json!("\u{25CF}"), json!(false)));
    assert_eq!(pick("outlet-2"), (json!("85"), json!("near"), json!("near full"), json!("\u{25A0}"), json!(false)));
    assert_eq!(pick("outlet-3"), (json!("100"), json!("warn"), json!("full"), json!("\u{25A0}"), json!(false)));
    assert_eq!(pick("infeed"), (json!("1"), json!("normal"), json!("running"), json!("\u{25CF}"), json!(false)));
    assert_eq!(pick("speed"), (json!("1.5"), json!("normal"), json!("running"), json!("\u{25CF}"), json!(false)));
    assert_eq!(pick("read-rate"), (Value::Null, json!("stale"), json!("no value"), json!("\u{25CC}"), json!(true)));
    assert_eq!((object(&s, "outlet-1")["level"].clone(), object(&s, "outlet-3")["level"].clone(), object(&s, "parcel-1")["place"].clone()), (json!(0.35), json!(1.0), json!(0.25)));
    assert_eq!((s["session"]["running"].clone(), s["session"]["writes_armed"].clone(), s["session"]["health"]["plc"]["state"].clone()), (json!(true), json!(false), json!("live")));
    assert!(s["session"]["now_ms"].as_i64().unwrap() > 0);

    // The stream: a snapshot first, then what changes, and the session's status every second.
    let mut sse = Sse::open(addr, "/s/loop/objects");
    assert_eq!(sse.status, 200);
    assert!(sse.headers.contains("content-type: text/event-stream"), "{}", sse.headers);
    let (name, data) = sse.next(Duration::from_secs(10)).unwrap();
    assert_eq!(name, "snapshot");
    let first: Value = serde_json::from_str(&data).unwrap();
    assert_eq!(first["objects"].as_array().unwrap().len(), 22);
    assert_eq!(object(&first, "outlet-2")["word"], json!("near full"));
    assert_eq!((first["session"]["running"].clone(), first["session"]["writes_armed"].clone(), first["session"]["health"]["plc"]["state"].clone()), (json!(true), json!(false), json!("live")));
    // The status every second: over six seconds at least five (a loaded host's late tick
    // forgiven, a two-second cadence's three refused), never more than 2.5 s apart as read, and
    // one second apart as the feed sent them: by their own clocks (`now_ms`, read when each was
    // evaluated, free of the reader's delays) every interval but one under 1.1 s, one late tick
    // forgiven (a cadence counted from the instant after an evaluation slipped to 1.2 s about half
    // the time).
    let (mut stamps, mut sent) = (Vec::new(), Vec::new());
    let _ = sse.until(Duration::from_secs(6), |n, v| {
        if n == "session" {
            stamps.push(std::time::Instant::now());
            sent.push(v["now_ms"].as_i64().unwrap());
        }
        false
    });
    assert!(stamps.len() >= 5, "{} statuses in 6 s", stamps.len());
    let read: Vec<Duration> = stamps.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(read.iter().all(|g| *g < Duration::from_millis(2_500)), "{read:?}");
    let gaps: Vec<i64> = sent.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(gaps.iter().filter(|g| **g >= 1_100).count() <= 1, "one second apart as sent: {gaps:?} ms");
    let got = sse.until(Duration::from_secs(5), |n, _| n == "session").expect("the next status");
    let (_, st) = got.last().unwrap();
    assert_eq!((st["running"].clone(), st["writes_armed"].clone(), st["health"]["plc"]["state"].clone(), st["health"]["plc"]["detail"].clone()), (json!(true), json!(false), json!("live"), Value::Null));
    assert!((st["now_ms"].as_i64().unwrap() - store_now()).abs() < 5_000, "the store's now: {st}");
    assert!(st["health"].get("sorter").is_some(), "every source's health: {st}");
    // Armed by a member's hold on the instance, the next status says so; released, it says so too.
    let hold = inst.arm();
    assert!(sse.until(Duration::from_secs(5), |n, v| n == "session" && v["writes_armed"] == json!(true)).is_some(), "the switch rides the stream");
    drop(hold);
    assert!(sse.until(Duration::from_secs(5), |n, v| n == "session" && v["writes_armed"] == json!(false)).is_some(), "the switch let go rides the stream");
    bench.server("plc").unwrap().set("infeed", 2);
    let got = sse.until(Duration::from_secs(20), |n, v| n == "objects" && v["objects"].as_array().unwrap().iter().any(|o| o["id"] == "infeed" && o["state"] == "alarm")).expect("the fault arrives as a change");
    let (_, last) = got.last().unwrap();
    let infeed = last["objects"].as_array().unwrap().iter().find(|o| o["id"] == "infeed").unwrap();
    assert_eq!((infeed["word"].clone(), infeed["mark"].clone(), infeed["text"].clone()), (json!("fault"), json!("!"), json!("2")));
    // Only what changed rides a change: the fill did not move.
    assert!(got.iter().filter(|(n, _)| n == "objects").all(|(_, v)| v["objects"].as_array().unwrap().iter().all(|o| o["id"] != "outlet-2")));

    // The log: a rate under its rule, two keyed markers, a text mode.
    let now = store_now();
    append(&log, &[
        format!("{} SORT outlet=1 travel=12.5 rate=97.5", stamp(now)),
        format!("{} POS item=A1 at=10", stamp(now)),
        format!("{} POS item=B2 at=50", stamp(now)),
        format!("{} MODE jam", stamp(now)),
    ]);
    assert!(wait(Duration::from_secs(20), || {
        let s = snapshot(addr);
        object(&s, "mode")["word"] == json!("jammed") && object(&s, "tracked")["items"].as_array().unwrap().len() == 2 && object(&s, "read-rate")["state"] == json!("alarm")
    }), "{}", snapshot(addr));
    let s = snapshot(addr);
    assert_eq!(object(&s, "tracked")["items"], json!([{ "key": "A1", "place": 0.1, "text": "10" }, { "key": "B2", "place": 0.5, "text": "50" }]));
    assert_eq!((object(&s, "read-rate")["text"].clone(), object(&s, "read-rate")["word"].clone()), (json!("97.5"), json!("under 98 %")));
    assert_eq!((object(&s, "mode")["text"].clone(), object(&s, "mode")["state"].clone()), (json!("jam"), json!("warn")));
    // No line for longer than the bound: the rate goes stale with its value kept, while its
    // source still reads live; the markers are forgotten.
    assert!(wait(Duration::from_secs(10), || {
        let s = snapshot(addr);
        object(&s, "read-rate")["state"] == json!("stale") && object(&s, "tracked")["items"] == json!([])
    }), "{}", snapshot(addr));
    let s = snapshot(addr);
    assert_eq!((object(&s, "read-rate")["text"].clone(), object(&s, "read-rate")["word"].clone(), s["session"]["health"]["sorter"]["state"].clone()), (json!("97.5"), json!("stale"), json!("live")));
    // Going stale past its bound, the value unchanged, rides the stream as a change.
    let got = sse.until(Duration::from_secs(10), |n, v| n == "objects" && v["objects"].as_array().unwrap().iter().any(|o| o["id"] == "read-rate" && o["stale"] == json!(true))).expect("staleness past the bound rides the stream");
    let (_, last) = got.last().unwrap();
    let rr = last["objects"].as_array().unwrap().iter().find(|o| o["id"] == "read-rate").unwrap();
    assert_eq!((rr["mark"].clone(), rr["word"].clone(), rr["text"].clone()), (json!("\u{25CC}"), json!("stale"), json!("97.5")));

    // Two lines under one stamp (97.5, then 99): the instance's stream carries each with the
    // series' count with it, the later's one past the earlier's, and its listing, once it holds the
    // later, shows that count. A fold fed those samples and that listing reads the later with its
    // sample's arrival; the listing read again leaves the arrival alone.
    use veredas_portal::peer::{PeerEvent, PeerSample, PeerSeries};
    let mut stream = inst.wait(inst.client.event_stream()).unwrap();
    let at = store_now();
    append(&log, &[format!("{} SORT outlet=1 travel=12.5 rate=97.5", stamp(at)), format!("{} SORT outlet=2 travel=13.5 rate=99", stamp(at))]);
    let mut taken: Vec<PeerSample> = Vec::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while taken.len() < 2 && std::time::Instant::now() < deadline {
        if let Ok(Ok(PeerEvent::Data(samples))) = inst.wait(async { tokio::time::timeout(Duration::from_millis(500), stream.next_event()).await }) {
            taken.extend(samples.into_iter().filter(|s| s.source == "sorter" && s.series == "rate"));
        }
    }
    drop(stream);
    let rate: Vec<(Option<f64>, u64)> = taken.iter().map(|s| (s.value, s.count)).collect();
    assert_eq!((rate.len(), rate.first().map(|r| r.0), rate.get(1).map(|r| r.0)), (2, Some(Some(97.5)), Some(Some(99.0))), "{rate:?}");
    assert_eq!(rate[1].1, rate[0].1 + 1, "{rate:?}");
    let listing = || -> Vec<PeerSeries> { inst.wait(inst.client.series()).unwrap() };
    let listed = || listing().into_iter().find(|s| s.source == "sorter" && s.series == "rate").map(|e| (e.last_value.parse::<f64>().ok(), e.count));
    assert!(wait(Duration::from_secs(5), || listed().is_some_and(|(v, _)| v == Some(99.0))), "{:?}", listed());
    assert_eq!(listed().unwrap().1, rate[1].1, "the listing's count is the later sample's");
    let mut fold = Fold::new(&binding);
    fold.data(&taken, 1_000);
    fold.listing(&listing(), 2_000);
    let rr = binding.objects.iter().find(|o| o.id == "read-rate").unwrap();
    let v = fold.view(rr, true, 2_000);
    assert_eq!((v.text.as_deref(), v.state, v.since_ms), (Some("99.0"), StateClass::Normal, Some(1_000)), "the later line with its sample's arrival");
    fold.listing(&listing(), 2_500);
    assert_eq!(fold.view(rr, true, 2_500).since_ms, Some(1_000), "listed again, no new arrival");
    // The listing's key count crosses the poll too: a fold that saw no sample reads the keyed
    // markers' series as keyed from the listing alone, never one place for the latest sample.
    let mut kc = Fold::new(&binding);
    let l = listing();
    kc.listing(&l, 3_000);
    let tr = binding.objects.iter().find(|o| o.id == "tracked").unwrap();
    let kv = kc.view(tr, true, 3_000);
    assert_eq!((kv.place, kv.items.len(), l.iter().find(|e| e.source == "sorter" && e.series == "at").map(|e| e.keys)), (None, 0, Some(2)));
    // Each listing folded in weighs every series' keys: a key nobody names, its series silent
    // since, is gone once the markers' longest bound (10 s) has passed, at the first listing a
    // second after the last weighing.
    kc.sample("sorter", "at", Some("Z1"), 1, 5.0, 1, 3_000);
    kc.listing(&l, 3_000 + 10_000);
    assert_eq!(kc.keys_held(), 1, "at the bound");
    kc.listing(&l, 3_000 + 11_000);
    assert_eq!(kc.keys_held(), 0, "past it");

    // A feed told its stream lagged (frames the instance dropped for it) reads on: the next sample
    // lands, a sample sent after it lands too, and the statuses keep coming. Its stream is a
    // relay's, the test's own; every read passes to the instance.
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let client = inst.client.clone();
    rt.block_on(async {
        use std::sync::Arc;
        use veredas_supervisao::feed::Feed;
        let (at, tx) = relay(client).await;
        let far = store_now() + 86_400_000;
        let frame = |v: f64, n: u64| ("data".to_string(), format!(r#"{{"samples":[{{"src":"sorter","ser":"rate","k":null,"ms":{far},"v":{v},"n":{n}}}]}}"#));
        let (feed, task) = Feed::start(veredas_portal::peer::PeerClient::new(at.to_string()).with_token("relay"), Arc::new(binding.clone())).await;
        let mut events = feed.events.subscribe();
        tx.send(("lag".into(), "frames dropped: 2".into())).unwrap();
        tx.send(frame(96.5, 3)).unwrap();
        let shown = |feed: &Feed| feed.snapshot.read().unwrap().objects.iter().find(|o| o.id == "read-rate").and_then(|o| o.text.clone());
        let until = |want: &'static str| {
            let feed = &feed;
            async move {
                tokio::time::timeout(Duration::from_secs(5), async {
                    while shown(feed).as_deref() != Some(want) {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                })
                .await
                .is_ok()
            }
        };
        assert!(until("96.5").await, "the sample after the lag: {:?}", shown(&feed));
        tx.send(frame(95.5, 4)).unwrap();
        assert!(until("95.5").await, "a sample after the lag: {:?}", shown(&feed));
        let status = tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if let Ok((name, _)) = events.recv().await
                    && name == "session"
                {
                    break;
                }
            }
        })
        .await;
        assert!(status.is_ok(), "the statuses keep coming");
        // On a busy runtime the statuses still come about a second apart: under a task blocking the
        // feed's thread for 0 to 120 ms every 30 ms, their mean interval by their own clocks under
        // 1.15 s. Statistical, with room for the machine's own load; it does not tell the ticks'
        // kept grid from a grid moved by each late tick (a 0 to 80 ms task and a 1.02 s bound
        // tried to, and read 1.035 s on the kept grid under a virtual machine's load against 1.04
        // to 1.075 s on a moved one): the kept grid is the code's choice, a limit the clause states.
        let noise = tokio::spawn(async {
            let mut seed: u64 = 7;
            loop {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                std::thread::sleep(Duration::from_millis((seed >> 33) % 121));
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
        });
        let mut clocks: Vec<i64> = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                if let Ok((name, data)) = events.recv().await
                    && name == "session"
                {
                    clocks.push(serde_json::from_str::<Value>(&data).unwrap()["now_ms"].as_i64().unwrap());
                }
            }
        })
        .await;
        noise.abort();
        let gaps: Vec<i64> = clocks.windows(2).map(|w| w[1] - w[0]).collect();
        let mean = gaps.iter().sum::<i64>() as f64 / gaps.len().max(1) as f64;
        assert!(gaps.len() >= 5 && mean < 1_150.0, "the second kept under load: {gaps:?}");
        task.abort();
    });

    // The plant away: every object of its source stale, its last value kept.
    // A value moving inside its state reaches the stream.
    bench.server("plc").unwrap().set("fill2", 90.0);
    let got = sse.until(Duration::from_secs(20), |n, v| n == "objects" && v["objects"].as_array().unwrap().iter().any(|o| o["id"] == "outlet-2" && o["level"] == json!(0.9))).expect("the level's move");
    let (_, last) = got.last().unwrap();
    let o2 = last["objects"].as_array().unwrap().iter().find(|o| o["id"] == "outlet-2").unwrap();
    assert_eq!((o2["state"].clone(), o2["word"].clone(), o2["text"].clone()), (json!("near"), json!("near full"), json!("90")));

    bench.stop();
    // Going stale with the plant away, the value unchanged, rides the stream as a change.
    let got = sse.until(Duration::from_secs(30), |n, v| n == "objects" && v["objects"].as_array().unwrap().iter().any(|o| o["id"] == "outlet-1" && o["stale"] == json!(true))).expect("staleness with the source away rides the stream");
    let (_, last) = got.last().unwrap();
    let o1 = last["objects"].as_array().unwrap().iter().find(|o| o["id"] == "outlet-1").unwrap();
    assert_eq!((o1["mark"].clone(), o1["word"].clone(), o1["text"].clone()), (json!("\u{25CC}"), json!("stale"), json!("35")));
    assert!(wait(Duration::from_secs(30), || object(&snapshot(addr), "outlet-1")["stale"] == json!(true)), "{}", snapshot(addr));
    let s = snapshot(addr);
    assert_eq!((object(&s, "outlet-1")["text"].clone(), object(&s, "outlet-1")["word"].clone(), object(&s, "outlet-1")["state"].clone()), (json!("35"), json!("stale"), json!("stale")));
    assert_ne!(s["session"]["health"]["plc"]["state"], json!("live"));
    // And it stays stale while the source tries again, retrying or waiting on a reconnect.
    let mut states = std::collections::BTreeSet::new();
    for _ in 0..16 {
        std::thread::sleep(Duration::from_millis(250));
        let s = snapshot(addr);
        assert_eq!(object(&s, "outlet-1")["stale"], json!(true), "{s}");
        states.insert(s["session"]["health"]["plc"]["state"].as_str().unwrap().to_string());
    }
    assert!(states.iter().all(|x| x == "retrying" || x == "waiting"), "{states:?}");
    // And the stream's status says so.
    assert!(sse.until(Duration::from_secs(10), |n, v| n == "session" && (v["health"]["plc"]["state"] == json!("retrying") || v["health"]["plc"]["state"] == json!("waiting"))).is_some(), "the stream carries the source away");
    host.stop();
}

// ---- the vocabulary alone: numbers as shown, rules over their kind of value (src/state.rs) ----

use veredas_supervisao::state::{Comparand, Compare, format_number};

#[test]
fn numbers_read_as_they_are_shown() {
    assert_eq!(format_number(35.0, None), "35");
    assert_eq!(format_number(2.4, None), "2.4");
    assert_eq!(format_number(1.23456, None), "1.235");
    assert_eq!(format_number(1.5, Some(0)), "2");
    assert_eq!(format_number(97.94, Some(1)), "97.9");
    assert_eq!(format_number(-0.0004, None), "0");
    assert_eq!(format_number(-0.04, Some(1)), "0.0");
    assert_eq!(format_number(-2.5, None), "-2.5");
    assert_eq!(format_number(8640.0, None), "8640");
}

#[test]
fn a_rule_holds_only_over_its_kind_of_value() {
    assert!(Compare::Equals(Comparand::Num(2.0)).holds(&Reading::Num(2.0)));
    assert!(!Compare::Equals(Comparand::Num(2.0)).holds(&Reading::Text("2".into())));
    assert!(Compare::Equals(Comparand::Text("run".into())).holds(&Reading::Text("run".into())));
    assert!(!Compare::Equals(Comparand::Text("run".into())).holds(&Reading::Text("Run".into())));
    assert!(Compare::AtLeast(100.0).holds(&Reading::Num(100.0)));
    assert!(!Compare::Above(100.0).holds(&Reading::Num(100.0)));
    assert!(Compare::Below(98.0).holds(&Reading::Num(97.9)));
    assert!(!Compare::Below(98.0).holds(&Reading::Num(98.0)), "below is strict");
    assert!(Compare::AtMost(0.0).holds(&Reading::Num(0.0)));
    assert!(!Compare::Below(98.0).holds(&Reading::Text("97".into())));
    assert_eq!(Compare::Below(98.0).describe("%"), "below 98 %");
    assert_eq!(Compare::Above(2.0).describe(""), "above 2");
}

// ---- the stream a client reads (src/feed.rs) ----

#[test]
fn a_stream_client_that_lags_gets_a_fresh_snapshot() {
    use std::sync::Arc;
    use tokio_stream::StreamExt;
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let (tx, rx) = tokio::sync::broadcast::channel::<(&'static str, Arc<str>)>(2);
        let mut s = Box::pin(veredas_supervisao::feed::stream(rx, || "SNAP".to_string()));
        // Five events into a channel of two before the client reads: three are lost.
        for i in 0..5 {
            tx.send(("objects", Arc::from(i.to_string()))).unwrap();
        }
        let pair = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        assert_eq!(s.next().await, pair("snapshot", "SNAP"), "a snapshot first");
        assert_eq!(s.next().await, pair("snapshot", "SNAP"), "a fresh snapshot where events were lost");
        assert_eq!(s.next().await, pair("objects", "3"));
        assert_eq!(s.next().await, pair("objects", "4"));
        tx.send(("session", Arc::from("{}"))).unwrap();
        assert_eq!(s.next().await, pair("session", "{}"), "then each event as sent");
    });
}

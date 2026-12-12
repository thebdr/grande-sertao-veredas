//! C-048: the supervisão file and the binding file, as `docs/binding-schema.md` states them: the
//! worked example loaded with every statement checked against what was read, the executable's
//! check on it, and every refusal by its text, each a one-line change to the example.

use crate::common;

use std::path::Path;

use common::{Example, example, write_example};
use veredas_core::SeriesType;
use veredas_supervisao::binding::{Aggregate, Limit, PanelKind, Show, Universe};
use veredas_supervisao::config::{self, ConfigError};
use veredas_supervisao::state::{Comparand, Compare, StateClass};

fn load(dir: &Path, ex: &Example) -> Result<config::HostConfig, ConfigError> {
    config::load_file(&write_example(dir, ex))
}

/// The reason a binding was refused for, the session and the path aside.
fn binding_refusal(ex: &Example) -> String {
    let dir = tempfile::tempdir().unwrap();
    match load(dir.path(), ex) {
        Err(ConfigError::Binding { session, reason, .. }) => {
            assert_eq!(session, "loop");
            reason
        }
        Err(other) => panic!("not a binding refusal: {other}"),
        Ok(_) => panic!("loaded"),
    }
}

fn host_refusal(ex: &Example) -> String {
    let dir = tempfile::tempdir().unwrap();
    match load(dir.path(), ex) {
        Err(e) => e.to_string(),
        Ok(_) => panic!("loaded"),
    }
}

fn with_binding(f: impl FnOnce(&str) -> String) -> Example {
    let mut ex = example();
    let b = f(&ex.binding);
    assert_ne!(b, ex.binding, "the change applies");
    ex.binding = b;
    ex
}

#[test]
fn the_worked_example_loads_as_the_reference_states_it() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = load(dir.path(), &example()).unwrap();
    assert_eq!(cfg.bind.to_string(), "127.0.0.1:8902");
    assert_eq!(cfg.sessions.len(), 1);
    let s = &cfg.sessions[0];
    assert_eq!(s.name, "loop");
    assert!(s.project_path.ends_with("loop/project.toml") && s.binding_path.ends_with("loop/binding.toml"));
    assert_eq!((s.project.name.as_str(), s.project.writes_armed()), ("the loop", false));
    let b = &s.binding;
    assert_eq!(b.title, "The loop");
    let layout = b.layout.as_ref().unwrap();
    assert!(layout.file.ends_with("loop/layout.svg"));
    assert_eq!(layout.ids.keys().cloned().collect::<Vec<_>>(), ["infeed", "loop", "outlet-1", "outlet-2", "outlet-3", "parcel-1", "parcel-2"]);
    let ids: Vec<&str> = b.objects.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(ids, ["speed", "read-rate", "infeed", "outlet-1", "outlet-2", "outlet-3", "parcel-1", "parcel-2"]);
    // Two objects have no element in the layout: they show in the headline and the dashboard.
    let on_layout: Vec<&str> = ids.iter().copied().filter(|i| layout.ids.contains_key(*i)).collect();
    assert_eq!(on_layout, ["infeed", "outlet-1", "outlet-2", "outlet-3", "parcel-1", "parcel-2"]);
    assert_eq!(b.headline.iter().map(|i| b.objects[*i].id.as_str()).collect::<Vec<_>>(), ["speed", "read-rate"]);

    // Every object as written, the defaults filled.
    let speed = b.object("speed").unwrap();
    assert_eq!((speed.label.as_str(), speed.unit.as_str(), speed.decimals, speed.show, speed.range, speed.normal.as_str(), speed.stale_after_ms), ("Loop speed", "m/s", Some(1), Show::State, (0.0, 100.0), "running", None));
    assert_eq!((speed.value.source.as_str(), speed.value.series.as_str(), speed.value.key.as_deref(), speed.ty), ("plc", "speed", None, SeriesType::Float));
    assert_eq!(speed.rules.len(), 1);
    assert_eq!((&speed.rules[0].compare, speed.rules[0].class, speed.rules[0].word.as_str(), &speed.rules[0].series), (&Compare::Below(0.5), StateClass::Warn, "slow", &None));
    let rate = b.object("read-rate").unwrap();
    assert_eq!((rate.value.source.as_str(), rate.value.series.as_str(), rate.ty, rate.unit.as_str(), rate.stale_after_ms, rate.normal.as_str()), ("sorter", "rate", SeriesType::Float, "%", Some(30000), "ok"));
    assert_eq!((&rate.rules[0].compare, rate.rules[0].class, rate.rules[0].word.as_str()), (&Compare::Below(98.0), StateClass::Alarm, "under 98 %"));
    let infeed = b.object("infeed").unwrap();
    assert_eq!((infeed.ty, infeed.unit.as_str(), infeed.decimals, infeed.label.as_str()), (SeriesType::Int, "", None, "Infeed"));
    assert_eq!(infeed.rules.iter().map(|r| (r.compare.clone(), r.class, r.word.clone())).collect::<Vec<_>>(), [
        (Compare::Equals(Comparand::Num(0.0)), StateClass::Warn, "stopped".to_string()),
        (Compare::Equals(Comparand::Num(2.0)), StateClass::Alarm, "fault".to_string()),
    ]);
    for (i, series) in [(1, "fill1"), (2, "fill2"), (3, "fill3")] {
        let o = b.object(&format!("outlet-{i}")).unwrap();
        assert_eq!((o.label.clone(), o.value.series.as_str(), o.show, o.decimals, o.unit.as_str(), o.range), (format!("Outlet {i}"), series, Show::Level, Some(0), "%", (0.0, 100.0)));
        assert_eq!(o.rules.iter().map(|r| (r.compare.clone(), r.class, r.word.clone())).collect::<Vec<_>>(), [
            (Compare::AtLeast(100.0), StateClass::Warn, "full".to_string()),
            (Compare::AtLeast(80.0), StateClass::Near, "near full".to_string()),
        ]);
        assert_eq!(o.actions.len(), if i == 3 { 1 } else { 0 });
    }
    let action = &b.object("outlet-3").unwrap().actions[0];
    assert_eq!((action.label.as_str(), action.source.as_str(), action.tag.as_str(), action.value.as_str()), ("Release", "plc", "ns=2;s=release3", "1"));
    for p in ["parcel-1", "parcel-2"] {
        let o = b.object(p).unwrap();
        assert_eq!((o.show, o.path.as_deref(), o.range, o.rules.len(), o.normal.as_str()), (Show::Move, Some("loop"), (0.0, 100.0), 0, "ok"));
    }

    // The dashboard: eight panels, one of every kind, as written.
    assert_eq!(b.dashboards.len(), 1);
    let d = &b.dashboards[0];
    assert_eq!((d.name.as_str(), d.columns), ("Overview", 4));
    let kinds: Vec<&str> = d.panels.iter().map(|p| p.kind.name()).collect();
    assert_eq!(kinds, ["value", "trend", "bars", "timeline", "grid", "levels", "table", "cells"]);
    let idx = |id: &str| b.objects.iter().position(|o| o.id == id).unwrap();
    assert_eq!(d.panels[0].kind, PanelKind::Value { object: idx("read-rate"), minutes: 30, target: Some(99.0) });
    assert_eq!((d.panels[0].title.as_str(), d.panels[0].span), ("Read rate", 1));
    assert_eq!(d.panels[1].kind, PanelKind::Trend { object: idx("read-rate"), minutes: 60, limit: Some(Limit::Below(98.0)) });
    assert_eq!(d.panels[1].span, 2);
    assert_eq!(d.panels[2].kind, PanelKind::Bars { object: idx("speed"), minutes: 60, bucket_minutes: 5, aggregate: Aggregate::Mean, target: Some(1.5) });
    assert_eq!(d.panels[3].kind, PanelKind::Timeline { objects: vec![idx("infeed")], minutes: 60 });
    assert_eq!(d.panels[3].title, "State over time");
    let outlets = vec![idx("outlet-1"), idx("outlet-2"), idx("outlet-3")];
    assert_eq!(d.panels[4].kind, PanelKind::Grid { objects: outlets.clone() });
    assert_eq!(d.panels[5].kind, PanelKind::Levels { objects: outlets, ticks: vec![80.0, 90.0] });
    match &d.panels[6].kind {
        PanelKind::Table { table, columns, sort, limit } => {
            assert_eq!((table.as_str(), sort.clone(), *limit), ("outlets", Some(("sorted".to_string(), true)), 50));
            let cols: Vec<(&str, &str, bool, Option<u8>)> = columns.iter().map(|c| (c.name.as_str(), c.label.as_str(), c.bar, c.decimals)).collect();
            assert_eq!(cols, [("outlet", "outlet", false, None), ("sorted", "sorted", true, None), ("travel", "travel", false, Some(1))]);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(d.panels[6].title, "outlets");
    assert_eq!(d.panels[7].kind, PanelKind::Cells { table: "sorts".into(), key: "outlet".into(), value: "travel".into(), minutes: 60, bucket_minutes: 5, spread: 10.0 });
    // Every panel's title, written or its default: the object's label, "States", "Levels", the
    // table's name.
    let titles: Vec<&str> = d.panels.iter().map(|p| p.title.as_str()).collect();
    assert_eq!(titles, ["Read rate", "Read rate", "Loop speed", "State over time", "States", "Levels", "outlets", "sorts"]);

    // What the project carries, as the binding sees it.
    let u = Universe::of(&s.project);
    assert_eq!(u.sources.keys().cloned().collect::<Vec<_>>(), ["plc", "sorter"]);
    let sorter = &u.sources["sorter"];
    assert_eq!(sorter.kind, "log");
    assert_eq!(sorter.series.iter().map(|(k, t)| (k.as_str(), *t)).collect::<Vec<_>>(), [("outlet", SeriesType::Int), ("rate", SeriesType::Float), ("travel", SeriesType::Float)]);
    let plc = &u.sources["plc"];
    assert_eq!(plc.kind, "opc");
    assert_eq!(plc.series.keys().cloned().collect::<Vec<_>>(), ["fill1", "fill2", "fill3", "infeed", "p1", "p2", "release3", "speed"]);
    assert_eq!((plc.series["infeed"], plc.series["speed"]), (SeriesType::Int, SeriesType::Float));
    assert_eq!(plc.writable.iter().cloned().collect::<Vec<_>>(), ["ns=2;s=release3"]);
    assert_eq!(u.tables.keys().cloned().collect::<Vec<_>>(), ["outlets", "plc_main", "sorts"]);
    let cols = |t: &str| u.tables[t].as_ref().map(|c| c.iter().map(|(n, ty)| (n.as_str(), *ty)).collect::<Vec<_>>());
    assert_eq!(cols("sorts").unwrap(), [("arrival_ms", SeriesType::Int), ("index_ms", SeriesType::Int), ("key", SeriesType::Text), ("outlet", SeriesType::Int), ("rate", SeriesType::Float), ("seq", SeriesType::Int), ("source", SeriesType::Text), ("travel", SeriesType::Float), ("ts", SeriesType::Time)]);
    assert!(cols("plc_main").unwrap().contains(&("fill3", SeriesType::Float)) && cols("plc_main").unwrap().contains(&("infeed", SeriesType::Int)));
    assert_eq!(cols("outlets"), None, "a view's columns are the engine's, known when the session runs");
}

#[test]
fn the_executable_checks_the_example_and_prints_its_plan() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_example(dir.path(), &example());
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_veredas-supervisao")).arg(&path).arg("--check").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        "supervisão on http://127.0.0.1:8902/\n\
         session `loop` at /s/loop/: \"The loop\", the project \"the loop\"\n  \
         8 object(s), 6 on the layout (layout.svg); 1 write(s) offered; headline: speed, read-rate\n  \
         dashboard `Overview`: 8 panel(s): value, trend, bars, timeline, grid, levels, table, cells\n  \
         writes off; portal's surface at /s/loop/portal/\n"
    );
    // A refused file is named with its reason and exits 2; a call of another shape is a usage error.
    let mut bad = example();
    bad.binding = bad.binding.replace("id = \"speed\"", "id = \"1speed\"");
    let path = write_example(dir.path(), &bad);
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_veredas-supervisao")).arg(&path).arg("--check").output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.trim_end().ends_with("object 0: the id `1speed` does not start with an ASCII letter"), "{err}");
    for args in [vec![], vec!["--check"], vec!["a.toml", "b.toml"], vec!["a.toml", "--chek"]] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_veredas-supervisao")).args(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(64), "{args:?}");
        assert_eq!(String::from_utf8_lossy(&out.stderr).trim_end(), "usage: veredas-supervisao <supervisao.toml> [--check | --ready json]");
    }
}

/// An edit of a file's text, and the refusal it brings, word for word.
type Refusal<'a> = (Box<dyn Fn(&str) -> String>, &'a str);

#[test]
fn a_binding_refuses_what_it_cannot_light_up_by_its_place() {
    let cases: Vec<Refusal<'_>> = vec![
        (Box::new(|b| b.replace("format = \"veredas-binding\"", "format = \"veredas-bindings\"")), "`format` is `veredas-bindings`, not `veredas-binding`"),
        (Box::new(|b| b.replace("version = 1", "version = 2")), "version 2 of `veredas-binding` is not known here (this reader knows 1)"),
        (Box::new(|b| b.replace("id = \"speed\"", "id = \"1speed\"")), "object 0: the id `1speed` does not start with an ASCII letter"),
        (Box::new(|b| b.replace("id = \"speed\"", "id = \"sp eed\"")), "object 0: the id `sp eed` holds ` `: an id is ASCII letters, digits, `-`, `_` and `.`"),
        (Box::new(|b| b.replace("id = \"speed\"", &format!("id = \"s{}\"", "x".repeat(64)))), "object 0: the id `sxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx` is longer than 64"),
        // An id the page names its own (`svg::the_pages_id`), which no drawing holds: the page would
        // find its own element for it.
        (Box::new(|b| b.replace("id = \"speed\"", "id = \"app\"")), "object 0: the id `app` is one the page names its own (`app`, or beginning `sv-`)"),
        (Box::new(|b| b.replace("id = \"speed\"", "id = \"sv-hatch\"")), "object 0: the id `sv-hatch` is one the page names its own (`app`, or beginning `sv-`)"),
        (Box::new(|b| b.replace("id = \"read-rate\"", "id = \"Speed\"").replace("headline = [\"speed\", \"read-rate\"]", "headline = [\"speed\"]").replace("object = \"read-rate\"", "object = \"speed\"")), "object `Speed`: the id is taken by `speed` (ids differ by more than their case)"),
        (Box::new(|b| b.replace("value = { source = \"plc\", series = \"speed\" }", "value = { source = \"plcx\", series = \"speed\" }")), "object `speed`, value: `plcx` is no source of the project (its sources: `plc`, `sorter`)"),
        (Box::new(|b| b.replace("value = { source = \"plc\", series = \"speed\" }", "value = { source = \"plc\", series = \"speeed\" }")), "object `speed`, value: the opc source `plc` carries no series `speeed` (it carries: `fill1`, `fill2`, `fill3`, `infeed`, `p1`, `p2`, `release3`, `speed`)"),
        (Box::new(|b| b.replace("value = { source = \"plc\", series = \"speed\" }", "value = { source = \"plc\", series = \"speed\", key = \"\" }")), "object `speed`, value: the key is empty"),
        (Box::new(|b| b.replace("show = \"level\"\nstates = [ { at_least = 100, state = \"warn\", word = \"full\" }, { at_least = 80, state = \"near\", word = \"near full\" } ]\n\n[[object]]\nid = \"outlet-2\"", "show = \"gauge\"\n\n[[object]]\nid = \"outlet-2\"")), "object `outlet-1`: `show` is `gauge`, none of `state`, `level`, `value`, `move`"),
        (Box::new(|b| b.replace("label = \"Infeed\"", "label = \"Infeed\"\npath = \"loop\"")), "object `infeed`: `path` is for a marker (`show = \"move\"`)"),
        (Box::new(|b| b.replacen("show = \"move\"\npath = \"loop\"", "show = \"move\"", 1)), "object `parcel-1`: a marker needs the `path` it follows"),
        (Box::new(|b| b.replacen("path = \"loop\"", "path = \"lop\"", 1)), "object `parcel-1`: the path `lop` is no element of the layout"),
        (Box::new(|b| b.replacen("path = \"loop\"", "path = \"loop\"\nrange = [100, 0]", 1)), "object `parcel-1`: the range is empty (100 is not below 0)"),
        (Box::new(|b| b.replacen("path = \"loop\"", "path = \"loop\"\nrange = [0, 50, 100]", 1)), "object `parcel-1`: `range` takes a low and a high, not 3 values"),
        (Box::new(|b| b.replacen("path = \"loop\"", "path = \"loop\"\ndecimals = 7", 1)), "object `parcel-1`: `decimals` is 7, past 6"),
        (Box::new(|b| b.replace("{ below = 0.5, state = \"warn\", word = \"slow\" }", "{ state = \"warn\", word = \"slow\" }")), "object `speed`, states[0]: a rule needs one comparison (`equals`, `above`, `below`, `at_least` or `at_most`)"),
        (Box::new(|b| b.replace("{ below = 0.5, state = \"warn\", word = \"slow\" }", "{ below = 0.5, above = 3, state = \"warn\", word = \"slow\" }")), "object `speed`, states[0]: a rule takes one comparison, this one has 2"),
        (Box::new(|b| b.replace("{ below = 0.5, state = \"warn\", word = \"slow\" }", "{ below = 0.5, state = \"full\", word = \"slow\" }")), "object `speed`, states[0]: the state `full` is none of `near`, `warn`, `alarm`, `disabled`"),
        (Box::new(|b| b.replace("{ below = 0.5, state = \"warn\", word = \"slow\" }", "{ below = 0.5, state = \"normal\" }")), "object `speed`, states[0]: the state `normal` is none of `near`, `warn`, `alarm`, `disabled`"),
        (Box::new(|b| b.replace("{ equals = 0, state = \"warn\", word = \"stopped\" }", "{ equals = true, state = \"warn\", word = \"stopped\" }")), "object `infeed`, states[0]: `equals` takes a number or a string, not boolean"),
        (Box::new(|b| b.replace("{ below = 0.5, state = \"warn\", word = \"slow\" }", "{ below = nan, state = \"warn\" }")), "object `speed`, states[0]: `below` is not a finite number"),
        (Box::new(|b| b.replace("{ below = 0.5, state = \"warn\", word = \"slow\" }", "{ equals = 0, series = \"infeed\", source = \"plcx\", state = \"warn\" }")), "object `speed`, states[0]: `plcx` is no source of the project (its sources: `plc`, `sorter`)"),
        (Box::new(|b| b.replace("{ label = \"Release\", source = \"plc\"", "{ label = \"Release\", source = \"sorter\"")), "object `outlet-3`, actions[0]: `sorter` is no OPC source of the project"),
        (Box::new(|b| b.replace("tag = \"ns=2;s=release3\"", "tag = \"ns=2;s=speed\"")), "object `outlet-3`, actions[0]: `ns=2;s=speed` is no tag of `plc` a rule marks writable (its writable tags: `ns=2;s=release3`)"),
        (Box::new(|b| b.replace("tag = \"ns=2;s=release3\"", "tag = \"release3\"")), "object `outlet-3`, actions[0]: `release3` is no tag of `plc` a rule marks writable (its writable tags: `ns=2;s=release3`)"),
        (Box::new(|b| b.replace("label = \"Release\"", "label = \" \"")), "object `outlet-3`, actions[0]: the label is empty"),
        (Box::new(|b| b.replace("stale_after_ms = 30000", "stale_after_ms = 0")), "object `read-rate`: `stale_after_ms` is 0"),
        (Box::new(|b| b.replace("headline = [\"speed\", \"read-rate\"]", "headline = [\"sped\"]")), "headline: `sped` names no object"),
        (Box::new(|b| b.replace("kind = \"grid\"\nobjects = [\"outlet-*\"]", "kind = \"grid\"\nobjects = [\"chute-*\"]")), "dashboard `Overview`, panel[4] (grid): `chute-*` names no object"),
        (Box::new(|b| b.replace("kind = \"grid\"\nobjects = [\"outlet-*\"]", "kind = \"grid\"\nobjects = []")), "dashboard `Overview`, panel[4] (grid): `objects` names no object"),
        (Box::new(|b| b.replace("kind = \"value\"", "kind = \"gauge\"")), "dashboard `Overview`, panel[0] (gauge): the kind `gauge` is none of `value`, `trend`, `bars`, `timeline`, `grid`, `levels`, `table`, `cells`"),
        (Box::new(|b| b.replace("limit = { below = 98.0 }\nspan = 2", "limit = { below = 98.0 }\nspan = 2\nbucket_minutes = 5")), "dashboard `Overview`, panel[1] (trend): unknown field `bucket_minutes`, expected one of `kind`, `title`, `span`, `object`, `minutes`, `limit`"),
        (Box::new(|b| b.replace("limit = { below = 98.0 }\nspan = 2", "limit = { below = 98.0 }\nspan = 5")), "dashboard `Overview`, panel[1] (trend): `span` is 5, not 1 to the dashboard's 4 columns"),
        (Box::new(|b| b.replace("limit = { below = 98.0 }", "limit = { below = 98.0, above = 99.0 }")), "dashboard `Overview`, panel[1] (trend): a limit is `{ above = x }` or `{ below = x }`"),
        (Box::new(|b| b.replace("bucket_minutes = 5\naggregate = \"mean\"", "bucket_minutes = 5\naggregate = \"median\"")), "dashboard `Overview`, panel[2] (bars): `aggregate` is `median`, none of `mean`, `sum`, `count`, `min`, `max`, `last`"),
        (Box::new(|b| b.replace("table = \"outlets\"", "table = \"outletz\"")), "dashboard `Overview`, panel[6] (table): `outletz` is no table of the project"),
        (Box::new(|b| b.replace("sort = { column = \"sorted\", descending = true }", "sort = { column = \"travelled\", descending = true }")), "dashboard `Overview`, panel[6] (table): the sort column `travelled` is none of the panel's columns"),
        (Box::new(|b| b.replace("spread = 10.0", "spread = 0.0")), "dashboard `Overview`, panel[7] (cells): `spread` is not a number above 0"),
        (Box::new(|b| b.replace("columns = 4", "columns = 13")), "dashboard `Overview`: `columns` is 13, not 1 to 12"),
        (Box::new(|b| b.replace("[[dashboard]]\nname = \"Overview\"", "[[dashboard]]\nname = \"Overview\"\n\n[[dashboard]]\nname = \"Overview\"")), "dashboard `Overview`: the name is taken"),
    ];
    for (i, (change, expected)) in cases.iter().enumerate() {
        let got = binding_refusal(&with_binding(|b| change(b)));
        assert_eq!(got, *expected, "case {i}");
    }
    // A misspelled key anywhere is the parser's refusal, with its place.
    for (from, to, key) in [("unit = \"m/s\"", "units = \"m/s\"", "units"), ("{ below = 0.5, state", "{ bellow = 0.5, state", "bellow"), ("title = \"The loop\"", "titel = \"The loop\"", "titel")] {
        let got = binding_refusal(&with_binding(|b| b.replace(from, to)));
        assert!(got.starts_with("not a binding file: TOML parse error at line ") && got.contains(&format!("unknown field `{key}`")), "{got}");
    }
}

#[test]
fn a_binding_is_checked_against_its_project_and_its_layout() {
    // A key group carries no series.
    let mut ex = example();
    ex.project = ex.project.replace("types = { outlet = \"int\", travel = \"float\", rate = \"float\" }", "types = { outlet = \"int\", travel = \"float\", rate = \"float\" }\nkey = \"outlet\"");
    ex.binding = ex.binding.replace("value = { source = \"sorter\", series = \"rate\" }", "value = { source = \"sorter\", series = \"outlet\" }");
    assert_eq!(binding_refusal(&ex), "object `read-rate`, value: the log source `sorter` carries no series `outlet` (it carries: `rate`, `travel`)");
    // A group with no type is text, and a level needs a number.
    let mut ex = example();
    ex.project = ex.project.replace("types = { outlet = \"int\", travel = \"float\", rate = \"float\" }", "types = { outlet = \"int\", travel = \"float\" }");
    ex.binding = ex.binding.replace("value = { source = \"plc\", series = \"fill1\" }", "value = { source = \"sorter\", series = \"rate\" }");
    assert_eq!(binding_refusal(&ex), "object `outlet-1`: a level needs a numeric series, and `rate` is text");
    // The same text series on a trend: the panel charts numbers.
    let mut ex = example();
    ex.project = ex.project.replace("types = { outlet = \"int\", travel = \"float\", rate = \"float\" }", "types = { outlet = \"int\", travel = \"float\" }");
    assert_eq!(binding_refusal(&ex), "dashboard `Overview`, panel[1] (trend): `read-rate` reads `rate`, which is text, and the panel charts numbers");
    // The layout: an element no marker can follow, an object's id on two elements, a document
    // that is not an SVG, a script, a file not there.
    let mut ex = example();
    ex.svg = ex.svg.replace("</svg>", "  <g id=\"group\"/>\n</svg>");
    ex.binding = ex.binding.replacen("path = \"loop\"", "path = \"group\"", 1);
    assert_eq!(binding_refusal(&ex), "object `parcel-1`: the path `group` is a <g>, which no marker can follow (one of path, line, polyline, polygon, rect, circle, ellipse)");
    let mut ex = example();
    ex.svg = ex.svg.replace("</svg>", "  <rect id=\"infeed\"/>\n</svg>");
    assert_eq!(binding_refusal(&ex), "object `infeed`: the layout carries the id on 2 elements");
    let mut ex = example();
    ex.svg = ex.svg.replace("</svg>", "  <rect id=\"loop\"/>\n</svg>");
    assert_eq!(binding_refusal(&ex), "object `parcel-1`: the path `loop` is carried by 2 elements of the layout");
    let mut ex = example();
    ex.svg = "<html/>".into();
    let got = binding_refusal(&ex);
    assert!(got.starts_with("the layout: ") && got.ends_with("layout.svg is not an SVG document: its root is <html>"), "{got}");
    let mut ex = example();
    ex.svg = ex.svg.replace("</svg>", "<script>alert(1)</script></svg>");
    assert!(binding_refusal(&ex).ends_with("layout.svg holds a <script> element: a layout is a drawing, with no script and no foreign content"));
    let mut ex = example();
    ex.svg = ex.svg.replace("<rect id=\"infeed\"", "<rect onmouseover=\"x()\" id=\"infeed\"");
    assert!(binding_refusal(&ex).ends_with("layout.svg holds an event handler (`onmouseover` on <rect>): a layout is a drawing, with no script"));
    let ex = with_binding(|b| b.replace("layout = \"layout.svg\"", "layout = \"missing.svg\""));
    let got = binding_refusal(&ex);
    assert!(got.starts_with("the layout: cannot read ") && got.contains("missing.svg"), "{got}");
    let ex = with_binding(|b| b.replace("layout = \"layout.svg\"", "layout = \" \""));
    assert_eq!(binding_refusal(&ex), "`layout` is empty");
    // Without a layout, a marker has nothing to follow; the rest stands.
    let ex = with_binding(|b| b.replace("layout = \"layout.svg\"\n", ""));
    assert_eq!(binding_refusal(&ex), "object `parcel-1`: a marker follows an element of the layout, and the binding has no `layout`");
    // The title defaults to the project's name.
    let dir = tempfile::tempdir().unwrap();
    let ex = with_binding(|b| b.replace("title = \"The loop\"\n", ""));
    assert_eq!(load(dir.path(), &ex).unwrap().sessions[0].binding.title, "the loop");
}

#[test]
fn a_supervisao_file_refuses_what_it_cannot_serve_by_its_place() {
    let cases: Vec<Refusal<'_>> = vec![
        (Box::new(|h| h.replace("format = \"veredas-supervisao\"", "format = \"veredas-supervisor\"")), "`format` is `veredas-supervisor`, not `veredas-supervisao`"),
        (Box::new(|h| h.replace("version = 1", "version = 3")), "version 3 of `veredas-supervisao` is not known here (this reader knows 1)"),
        (Box::new(|h| h.replace("format = \"veredas-supervisao\"\n", "")), "no `format`: a supervisão file states `format` and `version`"),
        (Box::new(|h| h.replace("bind = \"127.0.0.1:8902\"", "bind = \"localhost\"")), "`bind` is `localhost`, not an address and a port (`127.0.0.1:8902`)"),
        (Box::new(|h| format!("{}session = []\n", &h[..h.find("[[session]]").unwrap()])), "no session: a supervisão file names at least one `[[session]]`"),
        (Box::new(|h| h.replace("name = \"loop\"", "name = \"Loop\"")), "session 0: the name `Loop` does not start with a lowercase ASCII letter or a digit"),
        (Box::new(|h| h.replace("name = \"loop\"", "name = \"lo_op\"")), "session 0: the name `lo_op` holds `_`: a name is lowercase ASCII letters, digits and `-`"),
        (Box::new(|h| h.replace("name = \"loop\"", &format!("name = \"{}\"", "l".repeat(33)))), "session 0: the name `lllllllllllllllllllllllllllllllll` is longer than 32"),
        (Box::new(|h| format!("{h}\n[[session]]\nname = \"loop\"\nproject = \"loop/project.toml\"\nbinding = \"loop/binding.toml\"\n")), "session `loop`: the name is taken"),
        (Box::new(|h| h.replace("binding = \"loop/binding.toml\"", "binding = \"\"")), "session `loop`: `project` and `binding` name files"),
    ];
    for (i, (change, expected)) in cases.iter().enumerate() {
        let mut ex = example();
        ex.host = change(&ex.host);
        assert_eq!(host_refusal(&ex), *expected, "case {i}");
    }
    // A file with no `session` at all: refused as the key it misses (the description states it
    // required, at least one, C-055), its empty list by the reader's own words above.
    let mut ex = example();
    ex.host = ex.host[..ex.host.find("[[session]]").unwrap()].to_string();
    let got = host_refusal(&ex);
    assert!(got.starts_with("not a supervisão file: TOML parse error at line ") && got.contains("missing field `session`"), "{got}");
    let mut ex = example();
    ex.host = ex.host.replace("bind = \"127.0.0.1:8902\"", "bindd = \"127.0.0.1:8902\"");
    let got = host_refusal(&ex);
    assert!(got.starts_with("not a supervisão file: TOML parse error at line ") && got.contains("unknown field `bindd`"), "{got}");
    // The bind's default is the loopback (Q20).
    let dir = tempfile::tempdir().unwrap();
    let mut ex = example();
    ex.host = ex.host.replace("bind = \"127.0.0.1:8902\"\n", "");
    assert_eq!(load(dir.path(), &ex).unwrap().bind.to_string(), "127.0.0.1:8902");
    // A bind written other than the default is the one read; two sessions keep the file's order
    // (a name sorting first written second).
    let dir = tempfile::tempdir().unwrap();
    let mut ex = example();
    // (An address beyond the loopback, and another port: both read as written.)
    ex.host = ex.host.replace("bind = \"127.0.0.1:8902\"", "bind = \"0.0.0.0:9123\"") + "\n[[session]]\nname = \"alpha\"\nproject = \"loop/project.toml\"\nbinding = \"loop/binding.toml\"\n";
    let cfg = load(dir.path(), &ex).unwrap();
    assert_eq!((cfg.bind.to_string(), cfg.sessions.iter().map(|s| s.name.as_str()).collect::<Vec<_>>()), ("0.0.0.0:9123".to_string(), vec!["loop", "alpha"]));
    // A project that is not there, or does not load, is refused with portal's reason.
    let dir = tempfile::tempdir().unwrap();
    let mut ex = example();
    ex.host = ex.host.replace("project = \"loop/project.toml\"", "project = \"loop/nope.toml\"");
    match load(dir.path(), &ex) {
        Err(ConfigError::Project { session, path, reason }) => {
            assert_eq!(session, "loop");
            assert!(path.ends_with("loop/nope.toml"));
            assert!(reason.starts_with("the project file: cannot read "), "{reason}");
        }
        other => panic!("{:?}", other.err()),
    }
    let dir = tempfile::tempdir().unwrap();
    let mut ex = example();
    ex.project = ex.project.replace("format = \"veredas-project\"", "format = \"veredas-projekt\"");
    match load(dir.path(), &ex) {
        Err(ConfigError::Project { reason, .. }) => assert_eq!(reason, "`format` is `veredas-projekt`, not `veredas-project`"),
        other => panic!("{:?}", other.err()),
    }
    let dir = tempfile::tempdir().unwrap();
    let mut ex = example();
    ex.host = ex.host.replace("binding = \"loop/binding.toml\"", "binding = \"loop/nope.toml\"");
    let got = host_refusal_in(dir.path(), &ex);
    assert!(got.starts_with("session `loop`: the binding ") && got.contains("nope.toml: cannot read it: "), "{got}");
}

fn host_refusal_in(dir: &Path, ex: &Example) -> String {
    match load(dir, ex) {
        Err(e) => e.to_string(),
        Ok(_) => panic!("loaded"),
    }
}

// ---- the reference, held here ----

/// A text's paragraphs, each with its whitespace folded: what the reference says, whatever its
/// line breaks.
fn paragraphs(text: &str) -> Vec<String> {
    text.replace("\r\n", "\n").split("\n\n").map(|p| p.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|p| !p.is_empty()).collect()
}

#[test]
fn the_reference_is_the_text_this_test_holds() {
    let actual = paragraphs(&common::doc("binding-schema.md"));
    let expected = paragraphs(REFERENCE);
    for (i, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
        assert_eq!(a, e, "paragraph {i} of docs/binding-schema.md differs from the copy this test holds");
    }
    assert_eq!(actual.len(), expected.len(), "docs/binding-schema.md has {} paragraphs, the copy {}", actual.len(), expected.len());
}

/// Two sessions of one host never open one database file: the host would start the first, and
/// portal refuse the second, finding the first's database standing there (C-049's start), so the
/// reader refuses the file first, naming both sessions, and its check with it. Two projects beside
/// each other, `loop` and `hall`: one store folder under one project name (both a store of each
/// run's own in it), the folder written two ways; one file pinned for both; one record folder under
/// one name; and each beside a load: another name, another folder.
#[test]
fn two_sessions_never_open_one_database_file() {
    // Two projects, `loop` and `hall`, the second's name given; `prepare` given the folder before
    // the file loads (to lay links in it); the supervisão file read by its absolute path, or by one
    // relative to the folder the test runs in.
    // The two projects laid in `root`, the supervisão file's path returned.
    let lay = |root: &std::path::Path, loop_store: &str, hall_store: &str, hall_name: &str| -> std::path::PathBuf {
        let mut ex = example();
        ex.host.push_str("\n[[session]]\nname = \"hall\"\nproject = \"hall/project.toml\"\nbinding = \"hall/binding.toml\"\n");
        let path = write_example(root, &ex);
        assert!(ex.project.contains("\nstore = \"ram\"\n") && ex.project.contains("\nname = \"the loop\"\n"));
        std::fs::write(root.join("loop/project.toml"), ex.project.replace("\nstore = \"ram\"\n", &format!("\n{loop_store}\n"))).unwrap();
        std::fs::create_dir_all(root.join("hall")).unwrap();
        std::fs::write(root.join("hall/project.toml"), ex.project.replace("\nstore = \"ram\"\n", &format!("\n{hall_store}\n")).replace("\nname = \"the loop\"\n", &format!("\nname = \"{hall_name}\"\n"))).unwrap();
        for f in ["binding.toml", "layout.svg"] {
            std::fs::copy(root.join("loop").join(f), root.join("hall").join(f)).unwrap();
        }
        path
    };
    let two_by = |loop_store: &str, hall_store: &str, hall_name: &str, relative: bool, prepare: &dyn Fn(&std::path::Path)| -> Result<config::HostConfig, ConfigError> {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().display().to_string().replace('\\', "/");
        let (loop_store, hall_store) = (loop_store.replace("{dir}", &at), hall_store.replace("{dir}", &at));
        let path = lay(dir.path(), &loop_store, &hall_store, hall_name);
        prepare(dir.path());
        if relative {
            let normal = |p: &std::path::Path| p.components().filter(|c| matches!(c, std::path::Component::Normal(_))).map(|c| c.as_os_str().to_owned()).collect::<Vec<_>>();
            let mut rel = std::path::PathBuf::new();
            for _ in normal(&std::env::current_dir().unwrap()) {
                rel.push("..");
            }
            for c in normal(&path) {
                rel.push(c);
            }
            assert!(rel.is_relative() && std::fs::read_to_string(&rel).is_ok(), "{}", rel.display());
            return config::load_file(&rel);
        }
        config::load_file(&path)
    };
    let none = |_: &std::path::Path| {};
    let two = |loop_store: &str, hall_store: &str, hall_name: &str| two_by(loop_store, hall_store, hall_name, false, &none);
    let refused = |r: Result<config::HostConfig, ConfigError>| r.err().map(|e| e.to_string()).unwrap_or_else(|| "loaded".into());
    let tail = |what: &str| format!(" is the database file session `loop` opens for its {what}: two sessions of one host open no file alike (give one project another folder, or a name portal writes as another file name)");
    // A store of each run's own, in one folder under one name: refused; the folder written as each
    // project's `../stores`, once through another folder's `..`, and once through the `..` of a
    // folder not made (folded where nothing stands).
    for hall in ["store = { dir = \"../stores\" }", "store = { dir = \"../hall/./../stores/\" }", "store = { dir = \"../made/../stores\" }"] {
        let got = refused(two("store = { dir = \"../stores\" }", hall, "the loop"));
        assert!(got.starts_with("session `hall`: its store (a file of each run's own in ") && got.contains(", named from the project's name `the loop` and the start)") && got.ends_with(&tail("store")), "{hall}: {got}");
    }
    assert!(two("store = { dir = \"../stores\" }", "store = { dir = \"../stores\" }", "the hall").is_ok(), "another name, one folder");
    assert!(two("store = { dir = \"../stores\" }", "store = { dir = \"../other\" }", "the loop").is_ok(), "one name, another folder");
    // One file pinned for both, whatever the projects' names.
    let got = refused(two("store = { disk = \"../one.duckdb\" }", "store = { disk = \"../one.duckdb\" }", "the hall"));
    assert!(got.starts_with("session `hall`: its store (") && got.contains("one.duckdb)") && got.ends_with(&tail("store")), "{got}");
    assert!(two("store = { disk = \"../one.duckdb\" }", "store = { disk = \"../two.duckdb\" }", "the hall").is_ok(), "two files");
    // A record of each run's own, in one folder under one name, beside every store portal keeps (its
    // `Store` matched in full): each kept in memory refused; one on the drive refused by portal
    // itself, a record being for a store in memory.
    let mut kinds = std::collections::BTreeSet::new();
    for store in ["store = \"ram\"", "store = { window_s = 60 }", "store = { disk = \"../one.duckdb\" }", "store = { dir = \"../stores\" }"] {
        let alone = two(store, "store = \"ram\"", "the hall").unwrap_or_else(|e| panic!("{store}: {e}"));
        let (kind, memory) = match &alone.sessions[0].project.store {
            veredas_portal::project::Store::Ram => ("ram", true),
            veredas_portal::project::Store::Window { .. } => ("window", true),
            veredas_portal::project::Store::Disk { .. } => ("disk", false),
            veredas_portal::project::Store::PerSession { .. } => ("dir", false),
        };
        kinds.insert(kind);
        let rec = format!("{store}\nrecord = {{ dir = \"../records\", max_mb = 5 }}");
        let got = refused(two(&rec, &rec, "the loop"));
        if memory {
            assert!(got.starts_with("session `hall`: its record (a file of each run's own in ") && got.contains(", named from the project's name `the loop` and the start)") && got.ends_with(&tail("record")), "{store}: {got}");
            assert!(two(&rec, &rec, "the hall").is_ok(), "{store}: another name, one record folder");
        } else {
            assert!(got.contains("a record is for a store in memory"), "{store}: {got}");
        }
    }
    assert_eq!(kinds.len(), 4, "every store portal keeps, beside a record: {kinds:?}");
    // Two names portal writes as one file name (`session_store_file`: letters, digits, `-` and `_`
    // kept, every other character `_`): one file, refused; and a name it writes otherwise loads.
    for name in ["the_loop", "the-loop"] {
        let got = refused(two("store = { dir = \"../stores\" }", "store = { dir = \"../stores\" }", name));
        let one = name == "the_loop";
        assert_eq!(got.ends_with(&tail("store")), one, "`the loop` beside `{name}`: {got}");
    }
    // A place read through its links where it stands (Linux's links; the other drives' alike):
    // the store folder through a link beside the folder itself, refused; a pinned file written
    // through a link and its `..` (the drive's parent of where the link leads), beside the file it
    // is, refused, and beside the file the letters alone would fold it to, loaded; a folder not made
    // yet, under a link to one that stands, beside the same folder under the real one, refused.
    #[cfg(unix)]
    {
        let link = |dir: &std::path::Path, from: &str, to: &str| {
            std::fs::create_dir_all(dir.join(to)).unwrap();
            std::os::unix::fs::symlink(dir.join(to), dir.join(from)).unwrap();
        };
        let got = refused(two_by("store = { dir = \"../stores\" }", "store = { dir = \"../alias\" }", "the loop", false, &|d| link(d, "alias", "stores")));
        assert!(got.ends_with(&tail("store")), "a folder through a link: {got}");
        let got = refused(two_by("store = { disk = \"../elsewhere/one.duckdb\" }", "store = { disk = \"lnk/../one.duckdb\" }", "the hall", false, &|d| link(d, "hall/lnk", "elsewhere/deep")));
        assert!(got.ends_with(&tail("store")), "a file through a link's `..`: {got}");
        assert!(two_by("store = { disk = \"../hall/one.duckdb\" }", "store = { disk = \"lnk/../one.duckdb\" }", "the hall", false, &|d| link(d, "hall/lnk", "elsewhere/deep")).is_ok(), "the file the letters alone would fold it to");
        let got = refused(two_by("store = { dir = \"../real/new\" }", "store = { dir = \"../lnk/new\" }", "the loop", false, &|d| link(d, "lnk", "real")));
        assert!(got.ends_with(&tail("store")), "a folder not made yet, under a link: {got}");
        // A folder that is a link to one not made yet, beside the folder it leads to: a store of each
        // run's own, a pinned file and a record, each refused.
        let to_nothing = |d: &std::path::Path| std::os::unix::fs::symlink("real", d.join("alias")).unwrap();
        for (a, b, what) in [
            ("store = { dir = \"../real\" }", "store = { dir = \"../alias\" }", "store"),
            ("store = { disk = \"../real/one.duckdb\" }", "store = { disk = \"../alias/one.duckdb\" }", "store"),
            ("store = \"ram\"\nrecord = { dir = \"../real\", max_mb = 5 }", "store = \"ram\"\nrecord = { dir = \"../alias\", max_mb = 5 }", "record"),
        ] {
            let got = refused(two_by(a, b, "the loop", false, &to_nothing));
            assert!(got.ends_with(&tail(what)), "{b} beside {a}, the link to a folder not made: {got}");
        }
        // A pinned file reached through two links, beside the one they lead to.
        let got = refused(two_by("store = { disk = \"../stores/a.duckdb\" }", "store = { disk = \"../stores/b.duckdb\" }", "the hall", false, &|d| {
            std::fs::create_dir_all(d.join("stores")).unwrap();
            std::os::unix::fs::symlink("c.duckdb", d.join("stores/b.duckdb")).unwrap();
            std::os::unix::fs::symlink("a.duckdb", d.join("stores/c.duckdb")).unwrap();
        }));
        assert!(got.ends_with(&tail("store")), "a pinned file through two links: {got}");
        // A chain of links to a file not made yet, beside that file: three links and forty refused
        // (the drive follows forty), forty-one loaded (the drive refuses to open it, so no two
        // sessions open one file); and a loop of links loaded, its reading ended.
        // And a chain whose end stands: forty refused beside its end, forty-one and eighty-one loaded
        // (a path through more than forty links opens nowhere: it has no place).
        let chain = |links: usize, stands: bool| move |d: &std::path::Path| {
            std::fs::create_dir_all(d.join("stores")).unwrap();
            for k in 1..=links {
                let to = if k == links { "a.duckdb".to_string() } else { format!("l{}.duckdb", k + 1) };
                std::os::unix::fs::symlink(to, d.join(format!("stores/l{k}.duckdb"))).unwrap();
            }
            if stands {
                std::fs::write(d.join("stores/a.duckdb"), b"").unwrap();
            }
        };
        for (links, stands, refused_too) in [(3, false, true), (40, false, true), (41, false, false), (40, true, true), (41, true, false), (81, true, false)] {
            let got = refused(two_by("store = { disk = \"../stores/a.duckdb\" }", "store = { disk = \"../stores/l1.duckdb\" }", "the hall", false, &chain(links, stands)));
            let end = if stands { "a file that stands" } else { "a file not made" };
            assert_eq!(got.ends_with(&tail("store")), refused_too, "a chain of {links} links to {end}, beside it: {got}");
        }
        let looped = |d: &std::path::Path| {
            std::fs::create_dir_all(d.join("stores")).unwrap();
            std::os::unix::fs::symlink("c.duckdb", d.join("stores/b.duckdb")).unwrap();
            std::os::unix::fs::symlink("b.duckdb", d.join("stores/c.duckdb")).unwrap();
        };
        assert!(two_by("store = { disk = \"../stores/a.duckdb\" }", "store = { disk = \"../stores/b.duckdb\" }", "the hall", false, &looped).is_ok(), "a loop of links loaded");
        // A link whose target holds a link and its `..`, and one whose target holds a `.`, each read
        // as the drive reads it: `stores/b.duckdb` leading to `deep/../a.duckdb`, `stores/deep` to
        // `../x/y`, is `x/a.duckdb`: refused beside it, loaded beside `stores/a.duckdb`, where the
        // target's letters alone would fold it; `stores/c.duckdb` leading to `./a.duckdb` refused
        // beside `stores/a.duckdb`.
        let through = |d: &std::path::Path| {
            std::fs::create_dir_all(d.join("stores")).unwrap();
            std::fs::create_dir_all(d.join("x/y")).unwrap();
            std::os::unix::fs::symlink("../x/y", d.join("stores/deep")).unwrap();
            std::os::unix::fs::symlink("deep/../a.duckdb", d.join("stores/b.duckdb")).unwrap();
            std::os::unix::fs::symlink("./a.duckdb", d.join("stores/c.duckdb")).unwrap();
        };
        let got = refused(two_by("store = { disk = \"../x/a.duckdb\" }", "store = { disk = \"../stores/b.duckdb\" }", "the hall", false, &through));
        assert!(got.ends_with(&tail("store")), "a link's target through a link and its `..`: {got}");
        assert!(two_by("store = { disk = \"../stores/a.duckdb\" }", "store = { disk = \"../stores/b.duckdb\" }", "the hall", false, &through).is_ok(), "where the target's letters alone would fold it");
        let got = refused(two_by("store = { disk = \"../stores/a.duckdb\" }", "store = { disk = \"../stores/c.duckdb\" }", "the hall", false, &through));
        assert!(got.ends_with(&tail("store")), "a link's target holding a `.`: {got}");
        // A pinned file that is itself a link to the other's, neither made yet (a link to nothing).
        let got = refused(two_by("store = { disk = \"../stores/a.duckdb\" }", "store = { disk = \"../stores/b.duckdb\" }", "the hall", false, &|d| {
            std::fs::create_dir_all(d.join("stores")).unwrap();
            std::os::unix::fs::symlink("a.duckdb", d.join("stores/b.duckdb")).unwrap();
        }));
        assert!(got.ends_with(&tail("store")), "a pinned file that is a link to the other's: {got}");
    }
    // Three sessions, the first and the third sharing a store folder under one name, the second
    // between them elsewhere in name: the third refused, naming the first.
    let three = |stores: [&str; 3], names: [&str; 3]| -> Result<config::HostConfig, ConfigError> {
        let dir = tempfile::tempdir().unwrap();
        let mut ex = example();
        for s in ["hall", "yard"] {
            ex.host.push_str(&format!("\n[[session]]\nname = \"{s}\"\nproject = \"{s}/project.toml\"\nbinding = \"{s}/binding.toml\"\n"));
        }
        let path = write_example(dir.path(), &ex);
        for (i, s) in ["loop", "hall", "yard"].into_iter().enumerate() {
            std::fs::create_dir_all(dir.path().join(s)).unwrap();
            if s != "loop" {
                for f in ["binding.toml", "layout.svg"] {
                    std::fs::copy(dir.path().join("loop").join(f), dir.path().join(s).join(f)).unwrap();
                }
            }
            std::fs::write(dir.path().join(s).join("project.toml"), ex.project.replace("\nstore = \"ram\"\n", &format!("\n{}\n", stores[i])).replace("\nname = \"the loop\"\n", &format!("\nname = \"{}\"\n", names[i]))).unwrap();
        }
        config::load_file(&path)
    };
    let shared = "store = { dir = \"../stores\" }";
    let got = refused(three([shared, shared, shared], ["the loop", "the hall", "the loop"]));
    assert!(got.starts_with("session `yard`: ") && got.ends_with(&tail("store")), "the first and the third of three: {got}");
    // And every other pair of the three: the first and the second, the second and the third.
    let got = refused(three([shared, shared, shared], ["the loop", "the loop", "the yard"]));
    assert!(got.starts_with("session `hall`: ") && got.ends_with(&tail("store")), "the first and the second of three: {got}");
    let got = refused(three([shared, shared, shared], ["the loop", "the hall", "the hall"]));
    assert!(got.starts_with("session `yard`: ") && got.contains(" is the database file session `hall` opens for its store"), "the second and the third of three: {got}");
    assert!(three([shared, shared, shared], ["the loop", "the hall", "the yard"]).is_ok(), "three names, one folder");
    #[cfg(unix)]
    {
        // A session with no place (a path through more than forty links, which the drive opens
        // nowhere) beside the others in every arrangement: beside another with none, loaded (no two
        // have a place, none is the other's); ahead of two that share a file, the later refused
        // naming the earlier.
        let chain_in = |d: &std::path::Path, folder: &str, end: &str| {
            std::fs::create_dir_all(d.join(folder)).unwrap();
            for k in 1..=41 {
                let to = if k == 41 { end.to_string() } else { format!("l{}.duckdb", k + 1) };
                std::os::unix::fs::symlink(to, d.join(format!("{folder}/l{k}.duckdb"))).unwrap();
            }
            std::fs::write(d.join(folder).join(end), b"").unwrap();
        };
        assert!(two_by("store = { disk = \"../ca/l1.duckdb\" }", "store = { disk = \"../cb/l1.duckdb\" }", "the hall", false, &|d| { chain_in(d, "ca", "a.duckdb"); chain_in(d, "cb", "b.duckdb"); }).is_ok(), "no place beside no place");
        let dir = tempfile::tempdir().unwrap();
        let mut ex = example();
        for s in ["hall", "yard"] {
            ex.host.push_str(&format!("\n[[session]]\nname = \"{s}\"\nproject = \"{s}/project.toml\"\nbinding = \"{s}/binding.toml\"\n"));
        }
        let path = write_example(dir.path(), &ex);
        for (s, store, name) in [("loop", "store = { disk = \"../stores/l1.duckdb\" }", "the loop"), ("hall", "store = { disk = \"../one.duckdb\" }", "the hall"), ("yard", "store = { disk = \"../one.duckdb\" }", "the yard")] {
            std::fs::create_dir_all(dir.path().join(s)).unwrap();
            if s != "loop" {
                for f in ["binding.toml", "layout.svg"] {
                    std::fs::copy(dir.path().join("loop").join(f), dir.path().join(s).join(f)).unwrap();
                }
            }
            std::fs::write(dir.path().join(s).join("project.toml"), ex.project.replace("\nstore = \"ram\"\n", &format!("\n{store}\n")).replace("\nname = \"the loop\"\n", &format!("\nname = \"{name}\"\n"))).unwrap();
        }
        chain_in(dir.path(), "stores", "a.duckdb");
        let got = refused(config::load_file(&path));
        assert!(got.starts_with("session `yard`: ") && got.contains(" is the database file session `hall` opens for its store"), "no place ahead of two sharing a file: {got}");
        // A path the engine may read otherwise than as a file here (Q190, ruled 2026-11-26), refused
        // by name: the supervisão file given by a path whose first part is a folder named with a colon
        // (a database's type, the engine's own or another's; a file system's or a URL's scheme; one
        // letter before it, no drive on Linux) or beginning with `~` (the home folder), so the
        // project's store under it is at such a path. The executable's own check, run in a folder of
        // its own with a home of its own.
        let check = |cwd: &std::path::Path, home: &std::path::Path, file: &std::ffi::OsStr| {
            let out = std::process::Command::new(env!("CARGO_BIN_EXE_veredas-supervisao")).arg(file).arg("--check").current_dir(cwd).env("HOME", home).output().unwrap();
            (out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned())
        };
        let dir = tempfile::tempdir().unwrap();
        let (cwd, home) = (dir.path().join("cwd"), dir.path().join("home"));
        std::fs::create_dir_all(&home).unwrap();
        let otherwise = "a path whose first part holds a colon, which begins with `~` or which holds a `?`, which the database engine may read otherwise than as a file here (a database's type, another file system, a URL or its query, the home folder): give the supervisão file and the project a plain path";
        // (A first part holding its colon at its end, and in its middle: `sqlite:dbs` is the engine's
        // type `sqlite` and the path `dbs`. And a `?`, alone or inside a part, before which the engine
        // would put the suffix of every file it keeps beside the database.)
        // A colon at every place in a first part: its first byte (`:`, `:x`, `:ab`), inside it (`a:b`)
        // and at its end (`ab:`).
        for first in ["~", "~x", "duckdb:", "DuckDB:", "file:", "sqlite:", "sqlite3:", "my_ext:", "md:", "s3:", "http:", "c:", "sqlite:dbs", "ab:cd", "duckdb:x", ":", ":x", ":ab", "a:b", "ab:", "?", "a?b"] {
            for after in ["", "/b", "//b", "///b"] {
                let given = format!("{first}{after}/supervisao.toml");
                lay(&cwd.join(std::path::Path::new(&format!("{first}{after}"))), "store = { disk = \"../one.duckdb\" }", "store = \"ram\"", "the hall");
                let (code, err) = check(&cwd, &home, std::ffi::OsStr::new(&given));
                assert!(code == Some(2) && err.contains(otherwise), "{given}: {code:?} {err}");
                std::fs::remove_dir_all(cwd.join(first)).unwrap();
            }
        }
        // Every file the engine opens for a session refused so, each named (portal's `Store` matched in
        // full: a store pinned to a file and a store of each run's own, and a record beside each store
        // kept in memory), under a first part with its colon at its end, in its middle, and `~`.
        let mut kinds = std::collections::BTreeSet::new();
        for store in ["store = \"ram\"", "store = { window_s = 60 }", "store = { disk = \"../one.duckdb\" }", "store = { dir = \"../stores\" }"] {
            let kind = match &two(store, "store = \"ram\"", "the hall").unwrap_or_else(|e| panic!("{store}: {e}")).sessions[0].project.store {
                veredas_portal::project::Store::Ram => "ram",
                veredas_portal::project::Store::Window { .. } => "window",
                veredas_portal::project::Store::Disk { .. } => "disk",
                veredas_portal::project::Store::PerSession { .. } => "dir",
            };
            kinds.insert(kind);
            let (text, what) = if matches!(kind, "ram" | "window") { (format!("{store}\nrecord = {{ dir = \"../records\", max_mb = 5 }}"), "its record (") } else { (store.to_string(), "its store (") };
            for first in ["duckdb:", "sqlite:dbs", ":x", "~", "a?b"] {
                let given = format!("{first}/b/supervisao.toml");
                lay(&cwd.join(format!("{first}/b")), &text, "store = \"ram\"", "the hall");
                let (code, err) = check(&cwd, &home, std::ffi::OsStr::new(&given));
                assert!(code == Some(2) && err.contains(&format!("session `loop`: {what}")) && err.contains(otherwise), "{kind} under {given}: {code:?} {err}");
                std::fs::remove_dir_all(cwd.join(first)).unwrap();
            }
        }
        assert_eq!(kinds.len(), 4, "every store portal keeps, its files refused under an odd path: {kinds:?}");
        // A file the walk finds no place for (a chain of links past the drive's forty) under an odd
        // first part, refused by name all the same: the drive's reading of the path is not the
        // engine's (`~` its home folder, `duckdb:` its own type, `sqlite:` another's). Under a plain
        // first part the same files load, the chain's start no place and so not its end's.
        for first in ["b", "~", "duckdb:", "sqlite:dbs", ":x", "a?b"] {
            let root = cwd.join(format!("{first}/b"));
            lay(&root, "store = { disk = \"../chain/l1.duckdb\" }", "store = { disk = \"../chain/a.duckdb\" }", "the hall");
            chain_in(&root, "chain", "a.duckdb");
            let (code, err) = check(&cwd, &home, std::ffi::OsStr::new(&format!("{first}/b/supervisao.toml")));
            if first == "b" {
                assert!(code == Some(0), "no place beside the chain's end, under a plain path: {code:?} {err}");
            } else {
                assert!(code == Some(2) && err.contains("session `loop`: its store (") && err.contains(otherwise), "no place under {first}: {code:?} {err}");
            }
            std::fs::remove_dir_all(cwd.join(first)).unwrap();
        }
        // A plain relative path loads (no colon in its first part, none beginning with `~`, though one
        // stands further on), its store refused beside the file it names.
        let real = dir.path().join("real");
        std::fs::create_dir_all(&real).unwrap();
        lay(&cwd.join("b").join("x:y"), "store = { disk = \"../one.duckdb\" }", &format!("store = {{ disk = \"{}/b/x:y/one.duckdb\" }}", cwd.display()), "the hall");
        let (code, err) = check(&cwd, &home, std::ffi::OsStr::new("b/x:y/supervisao.toml"));
        assert!(code == Some(2) && err.contains(&tail("store")), "a colon past the first part, a plain path: {code:?} {err}");
        // A `?` past the first part is no plain path: refused by name.
        lay(&cwd.join("b").join("x?y"), "store = { disk = \"../one.duckdb\" }", "store = \"ram\"", "the hall");
        let (code, err) = check(&cwd, &home, std::ffi::OsStr::new("b/x?y/supervisao.toml"));
        assert!(code == Some(2) && err.contains("session `loop`: its store (") && err.contains(otherwise), "a `?` past the first part: {code:?} {err}");
        std::fs::remove_dir_all(cwd.join("b").join("x?y")).unwrap();
        // A path that is no UTF-8, read as its bytes: the supervisão file under `\xff/`, a store
        // pinned through a link to that folder, one file for both.
        {
            use std::os::unix::ffi::OsStrExt;
            let odd = std::ffi::OsStr::from_bytes(b"\xff");
            std::os::unix::fs::symlink(cwd.join(odd), real.join("lnk")).unwrap();
            lay(&cwd.join(odd), "store = { disk = \"../one.duckdb\" }", &format!("store = {{ disk = \"{}/lnk/one.duckdb\" }}", real.display()), "the hall");
            let (code, err) = check(&cwd, &home, std::path::Path::new(odd).join("supervisao.toml").as_os_str());
            assert!(code == Some(2) && err.contains(&tail("store")), "a path that is no UTF-8: {code:?} {err}");
        }
        // The files the engine keeps beside each database, by the suffix it puts on the database's
        // path: the bundled engine's (libduckdb-sys 1.10504.0, `StorageManager::GetWALPath` with its
        // default and its two callers' own; the version held below), each with its name. For each, a
        // store pinned to another's refused, either way round, and one pinned to a record's; and
        // every two of them alike through a link (the hall's a link to the loop's, its target not made
        // yet and standing), refused naming both sessions: two engines writing one file, or one
        // removing what the other writes (a checkpoint removes its log as it begins).
        const KEPT: [(&str, &str); 3] = [(".wal", "the write-ahead log"), (".wal.checkpoint", "the checkpoint's write-ahead log"), (".wal.recovery", "the recovery's write-ahead log")];
        let lock = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock")).unwrap();
        let engine = lock.split("[[package]]").find(|p| p.contains("\nname = \"libduckdb-sys\"\n")).and_then(|p| p.lines().find_map(|l| l.strip_prefix("version = \"")).map(|v| v.trim_end_matches('"').to_string()));
        assert_eq!(engine.as_deref(), Some("1.10504.0"), "the bundled engine moved: read again the files it keeps beside a database (`StorageManager::GetWALPath` and its callers, `Path::AddSuffixToPath`) into `ENGINE_KEEPS` and this test");
        let tail_all = ": two sessions of one host open no file alike";
        for (suffix, name) in KEPT {
            let got = refused(two("store = { disk = \"../one.duckdb\" }", &format!("store = {{ disk = \"../one.duckdb{suffix}\" }}"), "the hall"));
            assert!(got.starts_with("session `hall`: its store (") && got.contains(&format!(" is {name} the engine keeps beside the database file session `loop` opens for its store (`{suffix}`){tail_all}")), "a store pinned to another's {suffix}: {got}");
            let got = refused(two(&format!("store = {{ disk = \"../one.duckdb{suffix}\" }}"), "store = { disk = \"../one.duckdb\" }", "the hall"));
            assert!(got.starts_with(&format!("session `hall`: {name} the engine keeps beside its store (")) && got.contains(&format!("(`{suffix}`) is the database file session `loop` opens for its store{tail_all}")), "a store whose {suffix} is another's file: {got}");
            let got = refused(two("store = \"ram\"\nrecord = { dir = \"../records\", max_mb = 5 }", &format!("store = {{ disk = \"../records/the_loop-19700101-000000.record.duckdb{suffix}\" }}"), "the hall"));
            assert!(got.contains(&format!(" is {name} the engine keeps beside the database file session `loop` opens for its record (`{suffix}`){tail_all}")), "a store pinned to a record's {suffix}: {got}");
        }
        for (mine, my_name) in KEPT {
            for (theirs, their_name) in KEPT {
                for made in [false, true] {
                    let link = move |root: &std::path::Path| {
                        let stores = root.join("stores");
                        std::fs::create_dir_all(&stores).unwrap();
                        if made {
                            std::fs::write(stores.join(format!("one.duckdb{theirs}")), b"").unwrap();
                        }
                        std::os::unix::fs::symlink(format!("one.duckdb{theirs}"), stores.join(format!("two.duckdb{mine}"))).unwrap();
                    };
                    let got = refused(two_by("store = { disk = \"../stores/one.duckdb\" }", "store = { disk = \"../stores/two.duckdb\" }", "the hall", false, &link));
                    assert!(
                        got.starts_with(&format!("session `hall`: {my_name} the engine keeps beside its store (")) && got.contains(&format!("(`{mine}`) is {their_name} the engine keeps beside the database file session `loop` opens for its store (`{theirs}`){tail_all}")),
                        "the hall's {mine} a link to the loop's {theirs}, its target {}: {got}",
                        if made { "standing" } else { "not made yet" }
                    );
                }
            }
        }
        // A `?` in a store's own name refused by name, either way round: the engine would keep the
        // loop's log at the hall's file (`q?x.duckdb`'s log is `q.wal?x.duckdb`), never beside it.
        for (a, b) in [("q?x.duckdb", "q.wal?x.duckdb"), ("q.wal?x.duckdb", "q?x.duckdb")] {
            let got = refused(two(&format!("store = {{ disk = \"../{a}\" }}"), &format!("store = {{ disk = \"../{b}\" }}"), "the hall"));
            assert!(got.starts_with("session `loop`: its store (") && got.contains(otherwise), "a `?` in {a} beside {b}: {got}");
        }
    }
    // One file written relative and absolute, the supervisão file read by a path relative to the
    // folder the test runs in: refused.
    let got = refused(two_by("store = { disk = \"../one.duckdb\" }", "store = { disk = \"{dir}/one.duckdb\" }", "the hall", true, &none));
    assert!(got.ends_with(&tail("store")), "relative beside absolute: {got}");
    // The per-run names compared at one instant, the epoch (a limit): a pinned file named as a run's
    // would be then, refused beside that folder.
    let got = refused(two("store = { dir = \"../stores\" }", "store = { disk = \"../stores/the_loop-19700101-000000.duckdb\" }", "the hall"));
    assert!(got.ends_with(&tail("store")), "a pinned file named as a run's at the epoch: {got}");
    // Case: one name on Windows, whose drives compare names without case; Linux's compare it, a
    // drive that folds case mounted there (vfat, exFAT, a share), or a folder that does on a drive
    // that keeps it (ext4's or f2fs's casefold), read as one that keeps it, a limit.
    let cased = two("store = { dir = \"../stores\" }", "store = { dir = \"../Stores\" }", "The Loop");
    if cfg!(windows) {
        assert!(refused(cased).ends_with(&tail("store")), "case on Windows");
    } else {
        assert!(cased.is_ok(), "case on Linux: {}", refused(cased));
    }
}

/// Sessions naming one project file are one instance (C-049: each session is its project's shared
/// instance, portal's C-099), which opens its store and its record once, so they are compared as
/// one and load, however the path is written; a session of another project whose files are that
/// instance's is refused, as two instances would open them.
#[test]
fn sessions_naming_one_project_are_one_instance_and_compared_once() {
    let lay = |root: &std::path::Path, store: &str, hall_project: &str, third: Option<&str>| -> Result<config::HostConfig, ConfigError> {
        let mut ex = example();
        ex.host.push_str(&format!("\n[[session]]\nname = \"hall\"\nproject = \"{hall_project}\"\nbinding = \"hall/binding.toml\"\n"));
        if third.is_some() {
            ex.host.push_str("\n[[session]]\nname = \"yard\"\nproject = \"yard/project.toml\"\nbinding = \"hall/binding.toml\"\n");
        }
        let path = write_example(root, &ex);
        assert!(ex.project.contains("\nstore = \"ram\"\n"));
        std::fs::write(root.join("loop/project.toml"), ex.project.replace("\nstore = \"ram\"\n", &format!("\n{store}\n"))).unwrap();
        std::fs::create_dir_all(root.join("hall")).unwrap();
        for f in ["binding.toml", "layout.svg"] {
            std::fs::copy(root.join("loop").join(f), root.join("hall").join(f)).unwrap();
        }
        if let Some(yard) = third {
            std::fs::create_dir_all(root.join("yard")).unwrap();
            std::fs::write(root.join("yard/project.toml"), ex.project.replace("\nstore = \"ram\"\n", &format!("\n{yard}\n"))).unwrap();
            std::fs::copy(root.join("loop/layout.svg"), root.join("yard/layout.svg")).unwrap();
        }
        config::load_file(&path)
    };
    // One project, a file pinned, a store of each run's own in a folder, a record beside a store in
    // memory: each opened once by the one instance, so the two sessions load, the project's path
    // written as the first session's or another way to the same file.
    for store in ["store = { disk = \"../one.duckdb\" }", "store = { dir = \"../stores\" }", "store = \"ram\"\nrecord = { dir = \"../records\", max_mb = 5 }"] {
        for hall_project in ["loop/project.toml", "./loop/../loop/project.toml", "hall/../loop/project.toml"] {
            let dir = tempfile::tempdir().unwrap();
            let got = lay(dir.path(), store, hall_project, None).unwrap_or_else(|e| panic!("{store}, {hall_project}: {e}"));
            assert_eq!(got.sessions.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["loop", "hall"], "{store}, {hall_project}");
        }
    }
    // A third session, of another project whose store is the one instance's file: refused, naming
    // it and the first session.
    let dir = tempfile::tempdir().unwrap();
    let got = lay(dir.path(), "store = { disk = \"../one.duckdb\" }", "loop/project.toml", Some("store = { disk = \"../one.duckdb\" }")).err().map(|e| e.to_string()).unwrap_or_else(|| "loaded".into());
    assert!(got.starts_with("session `yard`: its store (") && got.contains("one.duckdb)") && got.contains("session `loop` opens for its store"), "{got}");
}

/// The keys a reader takes in a table, from its refusal of a misspelled key there.
fn reader_keys(err: &str) -> std::collections::BTreeSet<String> {
    let at = err.find("expected ").unwrap_or_else(|| panic!("{err}"));
    let line = err[at..].lines().next().unwrap();
    line.split('`').skip(1).step_by(2).map(String::from).collect()
}

/// The keys a section of the reference lists: every backticked word that opens a bullet, or
/// follows one before its parenthesis (`a`, `b` (...)), and the braces of an inline table.
fn listed_keys(section: &str) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    for line in section.lines() {
        let t = line.trim_start();
        let Some(rest) = t.strip_prefix("- ") else { continue };
        let head = rest.split(" (").next().unwrap_or("");
        for k in head.split(',') {
            let k = k.trim();
            if let Some(k) = k.strip_prefix('`').and_then(|k| k.strip_suffix('`')) {
                out.insert(k.to_string());
            }
        }
    }
    out
}

/// The text of the reference between two headings or bold labels.
fn section<'a>(doc: &'a str, from: &str, to: &str) -> &'a str {
    let a = doc.find(from).unwrap_or_else(|| panic!("{from}"));
    let b = doc[a + from.len()..].find(to).map(|b| a + from.len() + b).unwrap_or(doc.len());
    &doc[a..b]
}

fn keys(names: &[&str]) -> std::collections::BTreeSet<String> {
    names.iter().map(|s| s.to_string()).collect()
}

/// The keys written, per table, across the worked example's binding and the keys binding (both
/// read back in full by the tests here): `top`, `object`, `value`, `rule`, `action`, `dashboard`,
/// `panel <kind>`, `column`, `sort`, `limit`.
fn written_keys() -> std::collections::BTreeMap<String, std::collections::BTreeSet<String>> {
    let mut out: std::collections::BTreeMap<String, std::collections::BTreeSet<String>> = std::collections::BTreeMap::new();
    let mut put = |table: &str, v: &toml::Value| {
        if let Some(t) = v.as_table() {
            out.entry(table.to_string()).or_default().extend(t.keys().cloned());
        }
    };
    let items = |v: Option<&toml::Value>| v.and_then(toml::Value::as_array).cloned().unwrap_or_default();
    for text in [example().binding, KEYS.to_string()] {
        let doc: toml::Value = toml::from_str(&text).unwrap();
        put("top", &doc);
        for o in items(doc.get("object")) {
            put("object", &o);
            if let Some(v) = o.get("value") {
                put("value", v);
            }
            for r in items(o.get("states")) {
                put("rule", &r);
            }
            for a in items(o.get("actions")) {
                put("action", &a);
            }
        }
        for d in items(doc.get("dashboard")) {
            put("dashboard", &d);
            for p in items(d.get("panel")) {
                let kind = p.get("kind").and_then(toml::Value::as_str).unwrap_or("").to_string();
                put(&format!("panel {kind}"), &p);
                for c in items(p.get("columns")) {
                    put("column", &c);
                }
                if let Some(s) = p.get("sort") {
                    put("sort", s);
                }
                if let Some(l) = p.get("limit").filter(|l| l.is_table()) {
                    put("limit", l);
                }
            }
        }
    }
    out
}

#[test]
fn every_key_the_reference_lists_is_the_reader_s() {
    let doc = common::doc("binding-schema.md");
    let host_refusal = |text: &str| -> String {
        let dir = tempfile::tempdir().unwrap();
        let mut ex = example();
        ex.host = text.to_string();
        load(dir.path(), &ex).err().map(|e| e.to_string()).unwrap_or_else(|| panic!("loaded: {text}"))
    };
    let ex = example();
    // Every key a reader takes is written, in the worked example or the keys binding, so each is
    // read back by the tests that load them: the class driven from the reader's own list.
    let written = written_keys();
    let written_in = |table: &str| written.get(table).cloned().unwrap_or_default();
    // The supervisão file's two tables.
    let host_top = section(&doc, "## The supervisão file: keys", "**A session**");
    assert_eq!(listed_keys(host_top), keys(&["format", "version", "bind", "session"]));
    assert_eq!(reader_keys(&host_refusal(&ex.host.replace("bind = ", "zz = 1\nbind = "))), listed_keys(host_top));
    let session = section(&doc, "**A session**", "## The binding file: keys");
    assert_eq!(listed_keys(session), keys(&["name", "project", "binding"]));
    assert_eq!(reader_keys(&host_refusal(&ex.host.replace("name = \"loop\"", "name = \"loop\"\nzz = 1"))), listed_keys(session));
    let host: toml::Value = toml::from_str(&ex.host).unwrap();
    let table_keys = |v: &toml::Value| v.as_table().map(|t| t.keys().cloned().collect::<std::collections::BTreeSet<String>>()).unwrap_or_default();
    assert_eq!((table_keys(&host), table_keys(&host["session"][0])), (listed_keys(host_top), listed_keys(session)), "every key of the supervisão file written");
    // The binding file's tables, each with a misspelled key placed in it.
    /// A table's section of the reference (from, to), a misspelled key put in it, its keys.
    type Table<'a> = (&'a str, &'a str, Box<dyn Fn(&str) -> String>, Vec<&'a str>);
    let walk: Vec<Table<'_>> = vec![
        ("**The top level.**", "**An object**", Box::new(|b: &str| b.replace("title = ", "zz = 1\ntitle = ")), vec!["format", "version", "title", "layout", "headline", "object", "dashboard"]),
        ("**An object**", "**A state rule**", Box::new(|b: &str| b.replacen("label = \"Loop speed\"", "label = \"Loop speed\"\nzz = 1", 1)), vec!["id", "label", "value", "unit", "decimals", "show", "range", "path", "states", "normal", "stale_after_ms", "actions"]),
        ("**A state rule**", "**An action**", Box::new(|b: &str| b.replace("{ below = 0.5, state", "{ below = 0.5, zz = 1, state")), vec!["equals", "above", "below", "at_least", "at_most", "state", "word", "source", "series", "key"]),
        ("**An action**", "**A dashboard**", Box::new(|b: &str| b.replace("{ label = \"Release\",", "{ label = \"Release\", zz = 1,")), vec!["label", "source", "tag", "value"]),
        ("**A dashboard**", "**A panel**", Box::new(|b: &str| b.replace("columns = 4", "columns = 4\nzz = 1")), vec!["name", "columns", "panel"]),
    ];
    for (from, to, place, expected) in &walk {
        let listed = listed_keys(section(&doc, from, to));
        // The object's `value` lists its own keys beneath it; they are the series table's.
        let listed: std::collections::BTreeSet<String> = listed.into_iter().filter(|k| !(from.starts_with("**An object") && ["source", "series", "key"].contains(&k.as_str()))).collect();
        assert_eq!(listed, keys(expected), "{from}");
        let err = binding_refusal(&with_binding(|b| place(b)));
        assert_eq!(reader_keys(&err), listed, "{from}: {err}");
        let table = match *from { "**The top level.**" => "top", "**An object**" => "object", "**A state rule**" => "rule", "**An action**" => "action", _ => "dashboard" };
        assert_eq!(written_in(table), listed, "every key of {from} written");
    }
    // The bound series, beneath an object's `value`.
    let err = binding_refusal(&with_binding(|b| b.replace("value = { source = \"plc\", series = \"speed\" }", "value = { source = \"plc\", series = \"speed\", zz = 1 }")));
    assert_eq!(reader_keys(&err), keys(&["source", "series", "key"]));
    assert_eq!(written_in("value"), reader_keys(&err), "every key of a bound series written");
    // Every panel kind: the three every panel has, and the ones its bullet lists.
    let panels = section(&doc, "**A panel**", "## Refusals");
    let common_keys = ["kind", "title", "span"];
    for (kind, place) in [("value", "object = \"read-rate\"\ntarget = 99.0"), ("trend", "limit = { below = 98.0 }"), ("bars", "aggregate = \"mean\""), ("timeline", "objects = [\"infeed\"]"), ("grid", "kind = \"grid\""), ("levels", "ticks = [80, 90]"), ("table", "table = \"outlets\""), ("cells", "spread = 10.0")] {
        let bullet = panels.lines().find(|l| l.starts_with(&format!("- `{kind}`:"))).unwrap_or_else(|| panic!("{kind}"));
        // The bullet runs on in its indented lines.
        let start = panels.find(bullet).unwrap();
        let text: String = panels[start..].lines().take_while(|l| l.starts_with(&format!("- `{kind}`")) || l.starts_with("  ")).collect::<Vec<_>>().join(" ");
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut listed: std::collections::BTreeSet<String> = common_keys.iter().map(|s| s.to_string()).collect();
        let pieces: Vec<&str> = text.split('`').collect();
        for i in (1..pieces.len()).step_by(2) {
            // A key: a plain word followed by its parenthesis (an inline table's braces are not one).
            if pieces[i].chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && pieces.get(i + 1).is_some_and(|after| after.starts_with(" (")) {
                listed.insert(pieces[i].to_string());
            }
        }
        let err = binding_refusal(&with_binding(|b| b.replacen(place, &format!("{place}\nzz = 1"), 1)));
        assert!(err.contains(&format!("({kind}): unknown field `zz`")), "{kind}: {err}");
        assert_eq!(reader_keys(&err), listed, "{kind}: {err}");
        assert_eq!(written_in(&format!("panel {kind}")), listed, "every key a {kind} panel takes written");
    }
    // A table panel's column, its sort and a trend's limit.
    let folded = panels.split_whitespace().collect::<Vec<_>>().join(" ");
    let err = binding_refusal(&with_binding(|b| b.replace("{ name = \"outlet\" }", "{ name = \"outlet\", zz = 1 }")));
    assert_eq!(reader_keys(&err), keys(&["name", "label", "bar", "decimals", "states"]));
    assert_eq!(written_in("column"), reader_keys(&err), "every key of a column written");
    assert!(folded.contains("each `{ name, label, bar, decimals, states }`"));
    let err = binding_refusal(&with_binding(|b| b.replace("sort = { column = \"sorted\", descending = true }", "sort = { column = \"sorted\", descending = true, zz = 1 }")));
    assert_eq!(reader_keys(&err), keys(&["column", "descending"]));
    assert_eq!(written_in("sort"), reader_keys(&err), "every key of a sort written");
    assert!(folded.contains("`{ column, descending }`"));
    let err = binding_refusal(&with_binding(|b| b.replace("limit = { below = 98.0 }", "limit = { below = 98.0, zz = 1 }")));
    assert_eq!(reader_keys(&err), keys(&["above", "below"]));
    assert_eq!(written_in("limit"), reader_keys(&err), "every key of a limit written");
    assert!(folded.contains("`{ above = x }` or `{ below = x }`"));
}

#[test]
fn the_rest_of_the_refusals_name_their_place() {
    let cases: Vec<Refusal<'_>> = vec![
        (Box::new(|b| b.replace("id = \"speed\"", "id = \"\"").replace("headline = [\"speed\", \"read-rate\"]", "headline = [\"read-rate\"]").replace("object = \"speed\"", "object = \"read-rate\"")), "object 0: the id is empty"),
        (Box::new(|b| b.replacen("path = \"loop\"", "path = \"loop\"\nrange = [nan, 1]", 1)), "object `parcel-1`: the range's low is not a finite number"),
        (Box::new(|b| b.replace("[[dashboard.panel]]\nkind = \"value\"", "[[dashboard.panel]]\nkinds = \"value\"")), "dashboard `Overview`, panel[0]: a panel names its `kind`"),
        (Box::new(|b| b.replace("kind = \"trend\"\nobject = \"read-rate\"\nminutes = 60", "kind = \"trend\"\nobject = \"read-rate\"\nminutes = 0")), "dashboard `Overview`, panel[1] (trend): `minutes` is 0"),
        // Every window refused at 0, on every kind that has one.
        (Box::new(|b| b.replace("kind = \"value\"\nobject = \"read-rate\"", "kind = \"value\"\nobject = \"read-rate\"\nminutes = 0")), "dashboard `Overview`, panel[0] (value): `minutes` is 0"),
        (Box::new(|b| b.replace("object = \"speed\"\nminutes = 60", "object = \"speed\"\nminutes = 0")), "dashboard `Overview`, panel[2] (bars): `minutes` is 0"),
        (Box::new(|b| b.replace("objects = [\"infeed\"]\nminutes = 60", "objects = [\"infeed\"]\nminutes = 0")), "dashboard `Overview`, panel[3] (timeline): `minutes` is 0"),
        (Box::new(|b| b.replace("minutes = 60\nspread = 10.0", "minutes = 0\nspread = 10.0")), "dashboard `Overview`, panel[7] (cells): `minutes` is 0"),
        // A panel of one object naming none.
        (Box::new(|b| b.replace("kind = \"value\"\nobject = \"read-rate\"", "kind = \"value\"\nobject = \"sped\"")), "dashboard `Overview`, panel[0] (value): `sped` names no object"),
        (Box::new(|b| b.replace("kind = \"trend\"\nobject = \"read-rate\"", "kind = \"trend\"\nobject = \"sped\"")), "dashboard `Overview`, panel[1] (trend): `sped` names no object"),
        (Box::new(|b| b.replace("kind = \"bars\"\nobject = \"speed\"", "kind = \"bars\"\nobject = \"sped\"")), "dashboard `Overview`, panel[2] (bars): `sped` names no object"),
        (Box::new(|b| b.replace("bucket_minutes = 5\naggregate", "bucket_minutes = 0\naggregate")), "dashboard `Overview`, panel[2] (bars): `bucket_minutes` is 0"),
        (Box::new(|b| b.replace("spread = 10.0", "spread = 10.0\nbucket_minutes = 0")), "dashboard `Overview`, panel[7] (cells): `bucket_minutes` is 0"),
        (Box::new(|b| b.replace("target = 99.0", "target = nan")), "dashboard `Overview`, panel[0] (value): `target` is not a finite number"),
        (Box::new(|b| b.replace("limit = { below = 98.0 }", "limit = { below = inf }")), "dashboard `Overview`, panel[1] (trend): the limit is not a finite number"),
        (Box::new(|b| b.replace("ticks = [80, 90]", "ticks = [80, nan]")), "dashboard `Overview`, panel[5] (levels): a tick is not a finite number"),
        (Box::new(|b| b.replace("sort = { column = \"sorted\", descending = true }", "sort = { column = \"sorted\", descending = true }\nlimit = 0")), "dashboard `Overview`, panel[6] (table): `limit` is 0, not 1 to 1000"),
        (Box::new(|b| b.replace("sort = { column = \"sorted\", descending = true }", "sort = { column = \"sorted\", descending = true }\nlimit = 1001")), "dashboard `Overview`, panel[6] (table): `limit` is 1001, not 1 to 1000"),
        (Box::new(|b| b.replace("{ name = \"travel\", decimals = 1 }", "{ name = \"travel\", decimals = 7 }")), "dashboard `Overview`, panel[6] (table), columns[2]: `decimals` is 7, past 6"),
        (Box::new(|b| b.replace("{ name = \"outlet\" }", "{ name = \" \" }")), "dashboard `Overview`, panel[6] (table), columns[0]: the name is empty"),
        (Box::new(|b| b.replace("{ name = \"outlet\" }", "{ name = \"outlet\", states = [ { equals = 1, series = \"rate\", state = \"warn\" } ] }")), "dashboard `Overview`, panel[6] (table), columns[0], states[0]: a column's rule compares the column's own value"),
        (Box::new(|b| b.replace("{ name = \"outlet\" }", "{ name = \"outlet\", states = [ { equals = 1, state = \"full\" } ] }")), "dashboard `Overview`, panel[6] (table), columns[0], states[0]: the state `full` is none of `near`, `warn`, `alarm`, `disabled`"),
        (Box::new(|b| b.replace("[[dashboard]]\nname = \"Overview\"", "[[dashboard]]\nname = \" \"")), "dashboard 0: the name is empty"),
        (Box::new(|b| b.replace("columns = 4", "columns = 0")), "dashboard `Overview`: `columns` is 0, not 1 to 12"),
        (Box::new(|b| b.replace("limit = { below = 98.0 }\nspan = 2", "limit = { below = 98.0 }\nspan = 0")), "dashboard `Overview`, panel[1] (trend): `span` is 0, not 1 to the dashboard's 4 columns"),
    ];
    for (i, (change, expected)) in cases.iter().enumerate() {
        assert_eq!(binding_refusal(&with_binding(|b| change(b))), *expected, "case {i}");
    }
    // A timeline and levels read numbers, as a trend does.
    let mut ex = example();
    ex.project = ex.project.replace("types = { outlet = \"int\", travel = \"float\", rate = \"float\" }", "types = { outlet = \"int\", travel = \"float\" }");
    ex.binding = ex.binding.replace("kind = \"trend\"\nobject = \"read-rate\"", "kind = \"trend\"\nobject = \"speed\"").replace("objects = [\"infeed\"]", "objects = [\"read-rate\"]").replace("kind = \"value\"\nobject = \"read-rate\"", "kind = \"value\"\nobject = \"speed\"");
    assert_eq!(binding_refusal(&ex), "dashboard `Overview`, panel[3] (timeline): `read-rate` reads `rate`, which is text, and the panel charts numbers");
    let mut ex = example();
    ex.project = ex.project.replace("types = { outlet = \"int\", travel = \"float\", rate = \"float\" }", "types = { outlet = \"int\", travel = \"float\" }");
    ex.binding = ex.binding.replace("kind = \"trend\"\nobject = \"read-rate\"", "kind = \"trend\"\nobject = \"speed\"").replace("kind = \"levels\"\nobjects = [\"outlet-*\"]", "kind = \"levels\"\nobjects = [\"read-rate\"]");
    assert_eq!(binding_refusal(&ex), "dashboard `Overview`, panel[5] (levels): `read-rate` reads `rate`, which is text, and the panel charts numbers");
    // A pattern of a star alone names every object, in the binding's order.
    let dir = tempfile::tempdir().unwrap();
    let ex = with_binding(|b| b.replace("kind = \"grid\"\nobjects = [\"outlet-*\"]", "kind = \"grid\"\nobjects = [\"*\", \"speed\"]"));
    let b = load(dir.path(), &ex).unwrap().sessions.remove(0).binding;
    match &b.dashboards[0].panels[4].kind {
        PanelKind::Grid { objects } => assert_eq!(objects.iter().map(|i| b.objects[*i].id.as_str()).collect::<Vec<_>>(), ["speed", "read-rate", "infeed", "outlet-1", "outlet-2", "outlet-3", "parcel-1", "parcel-2", "speed"]),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_edges_the_types_and_every_kind_of_source_and_column() {
    // At the limits: a 32-letter session name and a 64-character id load; a range of one point
    // and a spread past every number are refused.
    let dir = tempfile::tempdir().unwrap();
    let mut ex = example();
    let long = "l".repeat(32);
    ex.host = ex.host.replace("name = \"loop\"", &format!("name = \"{long}\""));
    ex.binding = ex.binding.replace("id = \"speed\"", &format!("id = \"s{}\"", "x".repeat(63))).replace("headline = [\"speed\", \"read-rate\"]", "headline = [\"read-rate\"]").replace("object = \"speed\"", "object = \"read-rate\"");
    let cfg = load(dir.path(), &ex).unwrap();
    assert_eq!((cfg.sessions[0].name.len(), cfg.sessions[0].binding.objects[0].id.len()), (32, 64));
    assert_eq!(binding_refusal(&with_binding(|b| b.replacen("path = \"loop\"", "path = \"loop\"\nrange = [5, 5]", 1))), "object `parcel-1`: the range is empty (5 is not below 5)");
    assert_eq!(binding_refusal(&with_binding(|b| b.replace("spread = 10.0", "spread = inf"))), "dashboard `Overview`, panel[7] (cells): `spread` is not a number above 0");

    // Types read as portal reads them, in any case: a tag typed TEXT is text, a group FLOAT a float.
    let mut ex = example();
    ex.project = ex.project.replace("series = \"fill1\", type = \"float\"", "series = \"fill1\", type = \"TEXT\"");
    assert_eq!(binding_refusal(&ex), "object `outlet-1`: a level needs a numeric series, and `fill1` is text");
    let dir = tempfile::tempdir().unwrap();
    let mut ex = example();
    ex.project = ex.project.replace("rate = \"float\" }", "rate = \" FLOAT \" }");
    let u = Universe::of(&load(dir.path(), &ex).unwrap().sessions[0].project);
    assert_eq!(u.sources["sorter"].series["rate"], SeriesType::Float);

    // Two logs: a rule scoped to one carries nothing to the other; an unscoped rule reads both.
    let mut ex = example();
    ex.project = ex.project.replacen("[[rule]]", "[[log]]\nid = \"other\"\nfile = \"other.log\"\n\n[[rule]]\nname = \"anywhere\"\npattern = \"LEN (?P<len>\\\\d+)\"\ntypes = { len = \"int\" }\n\n[[rule]]", 1);
    let dir = tempfile::tempdir().unwrap();
    let u = Universe::of(&load(dir.path(), &ex).unwrap().sessions[0].project);
    assert_eq!(u.sources["other"].series.keys().cloned().collect::<Vec<_>>(), ["len"]);
    assert_eq!(u.sources["sorter"].series.keys().cloned().collect::<Vec<_>>(), ["len", "outlet", "rate", "travel"]);
    let mut bad = ex.clone();
    bad.binding = bad.binding.replace("value = { source = \"sorter\", series = \"rate\" }", "value = { source = \"other\", series = \"rate\" }");
    assert_eq!(binding_refusal(&bad), "object `read-rate`, value: the log source `other` carries no series `rate` (it carries: `len`)");

    // A tag's bits: each bit a series, an int, of its source.
    let mut ex = example();
    ex.project = ex.project.replace("{ node_id = \"ns=2;s=infeed\", series = \"infeed\", type = \"int\" },", "{ node_id = \"ns=2;s=infeed\", series = \"infeed\", type = \"int\", bits = [ { bit = 0, series = \"infeed_on\" }, { bit = 1, width = 2, series = \"infeed_mode\" } ] },");
    ex.binding = ex.binding.replace("value = { source = \"plc\", series = \"infeed\" }", "value = { source = \"plc\", series = \"infeed_mode\" }");
    let dir = tempfile::tempdir().unwrap();
    let cfg = load(dir.path(), &ex).unwrap();
    let u = Universe::of(&cfg.sessions[0].project);
    assert_eq!((u.sources["plc"].series["infeed_on"], u.sources["plc"].series["infeed_mode"]), (SeriesType::Int, SeriesType::Int));
    assert_eq!(cfg.sessions[0].binding.object("infeed").unwrap().ty, SeriesType::Int);

    // A channel: its messages' fields are its series, typed by the catalog; each message a table.
    let dir = tempfile::tempdir().unwrap();
    let mut ex = example();
    ex.project.push_str("\n[[channel]]\nsource_id = \"line\"\nrole = \"connect\"\nhost = \"127.0.0.1\"\nport = 5020\nchannel = \"channel.toml\"\ncatalog = \"catalog.toml\"\n");
    ex.binding = ex.binding.replace("value = { source = \"plc\", series = \"speed\" }", "value = { source = \"line\", series = \"weight\" }").replace("table = \"outlets\"", "table = \"announce\"").replace("columns = [ { name = \"outlet\" }, { name = \"sorted\", bar = true }, { name = \"travel\", decimals = 1 } ]\nsort = { column = \"sorted\", descending = true }", "columns = [ { name = \"item\" }, { name = \"code\" } ]");
    write_example(dir.path(), &ex);
    std::fs::write(dir.path().join("loop/channel.toml"), common::blocks("channel-schema.md", "toml")[0].clone()).unwrap();
    std::fs::write(dir.path().join("loop/catalog.toml"), common::blocks("controller-schema.md", "toml")[0].clone()).unwrap();
    let cfg = config::load_file(&dir.path().join("supervisao.toml")).unwrap_or_else(|e| panic!("{e}"));
    let u = Universe::of(&cfg.sessions[0].project);
    let line = &u.sources["line"];
    // A field several messages carry is numeric only where all of them type it so: `item` is a
    // number in two messages and text in the outcome's payload, `code` text then a number.
    assert_eq!((line.kind, line.series["weight"], line.series["lane"], line.series["code"], line.series["item"], line.series["result"]), ("channel", SeriesType::Int, SeriesType::Int, SeriesType::Text, SeriesType::Text, SeriesType::Text));
    let mut item = example();
    item.project = ex.project.clone();
    item.binding = ex.binding.replacen("show = \"level\"", "show = \"value\"", 0).replace("value = { source = \"plc\", series = \"fill1\" }
unit = \"%\"
decimals = 0
show = \"level\"", "value = { source = \"line\", series = \"item\" }
unit = \"%\"
decimals = 0
show = \"level\"");
    let d2 = tempfile::tempdir().unwrap();
    write_example(d2.path(), &item);
    std::fs::write(d2.path().join("loop/channel.toml"), common::blocks("channel-schema.md", "toml")[0].clone()).unwrap();
    std::fs::write(d2.path().join("loop/catalog.toml"), common::blocks("controller-schema.md", "toml")[0].clone()).unwrap();
    match config::load_file(&d2.path().join("supervisao.toml")) {
        Err(ConfigError::Binding { reason, .. }) => assert_eq!(reason, "object `outlet-1`: a level needs a numeric series, and `item` is text"),
        other => panic!("{:?}", other.err()),
    }
    assert!(u.tables.contains_key("announce") && u.tables["announce"].as_ref().unwrap().contains_key("lane"));
    assert_eq!(cfg.sessions[0].binding.object("speed").unwrap().ty, SeriesType::Int);

    // A panel's columns against its table's, where the project states them; a view's when the
    // session runs.
    let cases: Vec<Refusal<'_>> = vec![
        (Box::new(|b| b.replace("{ name = \"outlet\" }", "{ name = \"outlett\" }").replace("table = \"outlets\"", "table = \"sorts\"").replace("{ name = \"sorted\", bar = true }", "{ name = \"travel\", bar = true }").replace("{ name = \"travel\", decimals = 1 }", "{ name = \"rate\", decimals = 1 }").replace("sort = { column = \"sorted\", descending = true }", "sort = { column = \"travel\", descending = true }")),
         "dashboard `Overview`, panel[6] (table), columns[0]: `sorts` has no column `outlett` (its columns: `arrival_ms`, `index_ms`, `key`, `outlet`, `rate`, `seq`, `source`, `travel`, `ts`)"),
        (Box::new(|b| b.replace("table = \"outlets\"\ncolumns = [ { name = \"outlet\" }, { name = \"sorted\", bar = true }, { name = \"travel\", decimals = 1 } ]\nsort = { column = \"sorted\", descending = true }", "table = \"sorts\"\nsort = { column = \"sorted\", descending = true }")),
         "dashboard `Overview`, panel[6] (table): the sort column `sorted` is no column of `sorts` (its columns: `arrival_ms`, `index_ms`, `key`, `outlet`, `rate`, `seq`, `source`, `travel`, `ts`)"),
        (Box::new(|b| b.replace("key = \"outlet\"\nvalue = \"travel\"", "key = \"nokey\"\nvalue = \"travel\"")), "dashboard `Overview`, panel[7] (cells): the key `nokey` is no column of `sorts` (its columns: `arrival_ms`, `index_ms`, `key`, `outlet`, `rate`, `seq`, `source`, `travel`, `ts`)"),
        (Box::new(|b| b.replace("key = \"outlet\"\nvalue = \"travel\"", "key = \"outlet\"\nvalue = \"nope\"")), "dashboard `Overview`, panel[7] (cells): the value `nope` is no column of `sorts` (its columns: `arrival_ms`, `index_ms`, `key`, `outlet`, `rate`, `seq`, `source`, `travel`, `ts`)"),
        (Box::new(|b| b.replace("key = \"outlet\"\nvalue = \"travel\"", "key = \"outlet\"\nvalue = \"source\"")), "dashboard `Overview`, panel[7] (cells): the value `source` of `sorts` is not numeric"),
    ];
    for (i, (change, expected)) in cases.iter().enumerate() {
        assert_eq!(binding_refusal(&with_binding(|b| change(b))), *expected, "case {i}");
    }
    // A view's columns pass the check, to be judged by the engine when the panel is computed.
    let dir = tempfile::tempdir().unwrap();
    assert!(load(dir.path(), &with_binding(|b| b.replace("{ name = \"outlet\" }", "{ name = \"whatever\" }"))).is_ok());
}

#[test]
fn the_ranges_load_at_their_edges_and_a_rule_takes_the_object_s_own() {
    // The reference's ranges at their accepted edges: places 6 (an object's and a column's), 12
    // columns with a panel spanning them all, a table panel's limit of 1000; a session named from
    // a digit with a dash, an id with `_` and `.`.
    let dir = tempfile::tempdir().unwrap();
    let mut ex = example();
    ex.host = ex.host.replace("name = \"loop\"", "name = \"2-line\"");
    ex.binding = ex
        .binding
        .replacen("decimals = 1", "decimals = 6", 1)
        .replace("{ name = \"travel\", decimals = 1 }", "{ name = \"travel\", decimals = 6 }")
        .replace("columns = 4", "columns = 12")
        .replace("span = 2", "span = 12")
        .replace("sort = { column = \"sorted\", descending = true }", "sort = { column = \"sorted\", descending = true }\nlimit = 1000")
        .replace("id = \"infeed\"", "id = \"in_feed.a\"")
        .replace("objects = [\"infeed\"]", "objects = [\"in_feed.a\"]");
    let cfg = load(dir.path(), &ex).unwrap_or_else(|e| panic!("{e}"));
    let (s, b) = (&cfg.sessions[0], &cfg.sessions[0].binding);
    assert_eq!((s.name.as_str(), b.object("speed").unwrap().decimals, b.dashboards[0].columns, b.dashboards[0].panels[1].span), ("2-line", Some(6), 12, 12));
    match &b.dashboards[0].panels[6].kind {
        PanelKind::Table { columns, limit, .. } => assert_eq!((columns[2].decimals, *limit), (Some(6), 1000)),
        other => panic!("{other:?}"),
    }
    assert!(b.object("in_feed.a").is_some());
    // A spread below 0 is not above it.
    assert_eq!(binding_refusal(&with_binding(|b| b.replace("spread = 10.0", "spread = -10.0"))), "dashboard `Overview`, panel[7] (cells): `spread` is not a number above 0");

    // A series typed int by one rule and float by another reads as a float: a trend over it loads.
    let dir = tempfile::tempdir().unwrap();
    let mut ex = example();
    ex.project.push_str("\n[[rule]]\nname = \"rates\"\npattern = 'RATE (?P<rate>\\d+)'\nscope = \"sorter\"\ntypes = { rate = \"int\" }\n");
    let cfg = load(dir.path(), &ex).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(Universe::of(&cfg.sessions[0].project).sources["sorter"].series["rate"], SeriesType::Float);
    assert_eq!(cfg.sessions[0].binding.object("read-rate").unwrap().ty, SeriesType::Float);

    // A rule's `source`, `series` and `key` each the object's own where it names none: a rule
    // naming the source alone compares the object's own series there.
    let dir = tempfile::tempdir().unwrap();
    let ex = with_binding(|b| b.replace("{ below = 0.5, state = \"warn\", word = \"slow\" }", "{ below = 0.5, source = \"plc\", state = \"warn\", word = \"slow\" }"));
    let cfg = load(dir.path(), &ex).unwrap_or_else(|e| panic!("{e}"));
    let rule = &cfg.sessions[0].binding.object("speed").unwrap().rules[0];
    assert_eq!(rule.series.as_ref().map(|s| (s.source.as_str(), s.series.as_str(), s.key.clone())), Some(("plc", "speed", None)));
    // A rule naming another series alone reads it on the object's source.
    let dir = tempfile::tempdir().unwrap();
    let ex = with_binding(|b| b.replace("{ below = 0.5, state = \"warn\", word = \"slow\" }", "{ below = 0.5, series = \"fill1\", state = \"warn\", word = \"slow\" }"));
    let cfg = load(dir.path(), &ex).unwrap_or_else(|e| panic!("{e}"));
    let rule = &cfg.sessions[0].binding.object("speed").unwrap().rules[0];
    assert_eq!(rule.series.as_ref().map(|s| (s.source.as_str(), s.series.as_str())), Some(("plc", "fill1")));
}

/// The reference, `docs/binding-schema.md`, as this test holds it: an edit there is an edit here.
const REFERENCE: &str = r###"# The supervisão file and the binding file: `veredas-supervisao` and `veredas-binding`, version 1

Supervisão (`docs/supervisao-plan.md`) runs one or more plants' portal sessions and shows each
through its objects. Two plain-text files say everything it does. The **supervisão file** names
the address it serves and the sessions it runs, each a portal project file
(`docs/project-schema.md`) and a binding file. The **binding file** names a session's objects by
ID, binds each to a series the session carries, says how its value reads as a state (a mark and a
word) and how the layout shows it, names the writes it offers, points to the SVG layout whose
elements carry the same IDs, and lists the dashboards and their panels. No plant is named
anywhere: a plant's supervisão is a folder of files like the ones below, kept outside the suite's
code, and nothing of a plant's engineering exports is read (`docs/questions.md` Q18).

`veredas_supervisao::config::load` reads the supervisão file, every project and binding file it
points at, and every layout a binding points at, and checks each against the others, so a
supervisão file that loads is a host every session of which can start; the executable
`veredas-supervisao <supervisao.toml>` starts it (`--check` reads, checks and prints the plan
without starting anything).

Every plain-text config and project file of Veredas 2 follows this pattern (`docs/questions.md`
Q10, "TOML, suite-wide"): TOML, a `format` and a `version` first, documented defaults, a
misspelled key refused, an unknown format or version refused rather than guessed, the header read
by core's one reader (`veredas_core::schema`).

## The worked example: a loop with three outlets, two parcels and an infeed

A controller serves the loop's speed, two parcels' places along it, three outlets' fill levels, an
infeed's state and an outlet's release command over OPC UA; the sorter's log records every sort
with its outlet, its travel time and the read rate. The project below reads both; the binding
shows the infeed, the outlets and the parcels on the layout, the speed and the read rate in the
top bar, and one dashboard with a panel of every kind. `crates/veredas-supervisao/tests/files.rs`
writes the four blocks beside each other under the names the files give (`supervisao.toml`,
`loop/project.toml`, `loop/binding.toml`, `loop/layout.svg`), loads them, checks every statement
below against what it read, and runs the executable's check on them; it holds a copy of this text,
so an edit here is an edit there.

The supervisão file:

```toml
format = "veredas-supervisao"
version = 1
bind = "127.0.0.1:8902"

[[session]]
name = "loop"
project = "loop/project.toml"
binding = "loop/binding.toml"
```

The session's project, a portal project file like any other (`docs/project-schema.md`):

```toml
format = "veredas-project"
version = 1
name = "the loop"

[session]
store = "ram"
writes_armed = false

[[log]]
id = "sorter"
file = "sorts.log"
timestamp = { pattern = "^(?P<ts>\\S+ \\S+)", formats = ["%Y-%m-%d %H:%M:%S%.3f"] }

[[rule]]
name = "sorts"
pattern = "SORT outlet=(?P<outlet>\\d+) travel=(?P<travel>[0-9.]+) rate=(?P<rate>[0-9.]+)"
scope = "sorter"
types = { outlet = "int", travel = "float", rate = "float" }

[[opc]]
source_id = "plc"
endpoint_url = "opc.tcp://127.0.0.1:4855/"
poll_ms = 200
rules = [
  { name = "plc_main", tags = [
    { node_id = "ns=2;s=speed", series = "speed", type = "float" },
    { node_id = "ns=2;s=p1", series = "p1", type = "float" },
    { node_id = "ns=2;s=p2", series = "p2", type = "float" },
    { node_id = "ns=2;s=fill1", series = "fill1", type = "float" },
    { node_id = "ns=2;s=fill2", series = "fill2", type = "float" },
    { node_id = "ns=2;s=fill3", series = "fill3", type = "float" },
    { node_id = "ns=2;s=infeed", series = "infeed", type = "int" },
    { node_id = "ns=2;s=release3", series = "release3", type = "int", writable = true },
  ] },
]

[[table]]
name = "outlets"
sql = "SELECT outlet, count(*) AS sorted, avg(travel) AS travel FROM sorts GROUP BY outlet"
```

The binding file:

```toml
format = "veredas-binding"
version = 1
title = "The loop"
layout = "layout.svg"
headline = ["speed", "read-rate"]

[[object]]
id = "speed"
label = "Loop speed"
value = { source = "plc", series = "speed" }
unit = "m/s"
decimals = 1
states = [ { below = 0.5, state = "warn", word = "slow" } ]
normal = "running"

[[object]]
id = "read-rate"
label = "Read rate"
value = { source = "sorter", series = "rate" }
unit = "%"
decimals = 1
states = [ { below = 98.0, state = "alarm", word = "under 98 %" } ]
stale_after_ms = 30000

[[object]]
id = "infeed"
label = "Infeed"
value = { source = "plc", series = "infeed" }
states = [
  { equals = 0, state = "warn", word = "stopped" },
  { equals = 2, state = "alarm", word = "fault" },
]
normal = "running"

[[object]]
id = "outlet-1"
label = "Outlet 1"
value = { source = "plc", series = "fill1" }
unit = "%"
decimals = 0
show = "level"
states = [ { at_least = 100, state = "warn", word = "full" }, { at_least = 80, state = "near", word = "near full" } ]

[[object]]
id = "outlet-2"
label = "Outlet 2"
value = { source = "plc", series = "fill2" }
unit = "%"
decimals = 0
show = "level"
states = [ { at_least = 100, state = "warn", word = "full" }, { at_least = 80, state = "near", word = "near full" } ]

[[object]]
id = "outlet-3"
label = "Outlet 3"
value = { source = "plc", series = "fill3" }
unit = "%"
decimals = 0
show = "level"
states = [ { at_least = 100, state = "warn", word = "full" }, { at_least = 80, state = "near", word = "near full" } ]
actions = [ { label = "Release", source = "plc", tag = "ns=2;s=release3", value = "1" } ]

[[object]]
id = "parcel-1"
label = "Parcel 1"
value = { source = "plc", series = "p1" }
show = "move"
path = "loop"

[[object]]
id = "parcel-2"
label = "Parcel 2"
value = { source = "plc", series = "p2" }
show = "move"
path = "loop"

[[dashboard]]
name = "Overview"
columns = 4

[[dashboard.panel]]
kind = "value"
object = "read-rate"
target = 99.0

[[dashboard.panel]]
kind = "trend"
object = "read-rate"
minutes = 60
limit = { below = 98.0 }
span = 2

[[dashboard.panel]]
kind = "bars"
object = "speed"
minutes = 60
bucket_minutes = 5
aggregate = "mean"
target = 1.5

[[dashboard.panel]]
kind = "timeline"
objects = ["infeed"]
minutes = 60

[[dashboard.panel]]
kind = "grid"
objects = ["outlet-*"]

[[dashboard.panel]]
kind = "levels"
objects = ["outlet-*"]
ticks = [80, 90]

[[dashboard.panel]]
kind = "table"
table = "outlets"
columns = [ { name = "outlet" }, { name = "sorted", bar = true }, { name = "travel", decimals = 1 } ]
sort = { column = "sorted", descending = true }

[[dashboard.panel]]
kind = "cells"
table = "sorts"
key = "outlet"
value = "travel"
minutes = 60
spread = 10.0
```

The layout the binding points at, an SVG whose elements carry the objects' IDs:

```svg
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 220">
  <path id="loop" d="M 80 40 H 320 A 70 70 0 0 1 320 180 H 80 A 70 70 0 0 1 80 40 Z" fill="none" stroke="#26262A" stroke-width="14"/>
  <rect id="infeed" x="20" y="96" width="40" height="28"/>
  <rect id="outlet-1" x="130" y="4" width="24" height="28"/>
  <rect id="outlet-2" x="190" y="4" width="24" height="28"/>
  <rect id="outlet-3" x="250" y="4" width="24" height="28"/>
  <circle id="parcel-1" r="5"/>
  <circle id="parcel-2" r="5"/>
</svg>
```

Loaded, this host serves one session, `loop`, at `/s/loop/` on `127.0.0.1:8902`. Its binding has
eight objects, two of which (`speed`, `read-rate`) have no element in the layout and show in the
headline and the dashboard alone; one dashboard of eight panels; one write, `Release`, offered on
`outlet-3`, posting `1` to the tag `ns=2;s=release3` of `plc` through portal's surface, refused there
while the project leaves its writes off.

## The supervisão file: keys

Each key states in parentheses that it is required, or the value it takes when left out. A path is
relative to the file's folder.

- `format` (required): always `"veredas-supervisao"`.
- `version` (required): this reader knows `1`.
- `bind` (`"127.0.0.1:8902"`): the address and port the host serves, a port of `0` letting the
  system choose. Supervisão has no accounts (Q20): whoever reaches the address sees every session,
  and posts to a session's write routes, which portal refuses unless the project armed its writes;
  an address beyond the loopback opens that to every machine that reaches it.
- `session` (required, at least one): `[[session]]` tables, served in the file's order.

**A session** (`[[session]]`):
- `name` (required): the session's path segment, `/s/<name>/`: a lowercase ASCII letter or digit,
  then lowercase letters, digits and `-`, at most 32; no two sessions share one.
- `project` (required): the path of the session's portal project file, loaded as portal loads it
  (its refusals are portal's, named with the session). The project's own `[server]` address is not
  bound: the session's portal surface is served at `/s/<name>/portal/`.
- `binding` (required): the path of the session's binding file.

No two sessions of one file open one database file: a store pinned to one file, or a store of
each run's own or a record kept in one folder by projects whose names portal writes as one file
name (each file named from the project's name, its letters, digits, `-` and `_` kept and every other
character written `_`, and the host's start, the same instant for every session), is refused when
the file loads, naming both sessions; so is a file the engine keeps beside a database (its
write-ahead logs `<file>.wal`, `<file>.wal.checkpoint` and `<file>.wal.recovery`, the bundled
engine's) that is another session's file or one the engine keeps beside another's. A path the
database engine may read otherwise than as a file here (its first part holding a colon, a one-letter
drive on Windows apart, beginning with `~`, or holding a `?`, before which the engine would put the
names of the files it keeps beside the database) is refused by name, for every file a session opens
(Q190). A place is one however its path is written: made absolute and
read part by part as the drive reads it, a part that is a link followed to where it leads whether
or not that stands yet, and on Windows without case (Unicode's lowercase). Another folder, or a name portal writes as another
file name, for one of them loads. The engine's temporary files are not compared: portal keeps a
database's in the database's own folder, where every engine names them alike, so two sessions whose
databases share a folder share them, two engines writing one file when both spill a query to the
drive and one removing what the other still writes when it closes (Q192); a folder of each
project's own keeps them apart.

## The binding file: keys

A path is relative to the binding file's folder.

**The top level.**
- `format` (required): always `"veredas-binding"`.
- `version` (required): this reader knows `1`.
- `title` (the project's name): the session's name on the screen.
- `layout` (none): the path of the SVG layout, drawn in Inkscape and read as Inkscape saves it
  (Q25): its own elements (`sodipodi:*` and `inkscape:*` as children of the drawing's root or of the
  root's `defs`, `rdf:RDF` in the root's `metadata` with `cc:*` and `dc:*` inside it) dropped on
  read, unread, with all they hold (nothing of them reaches the page); its attributes in those
  namespaces on the drawing's elements read by nothing but the script-link check every attribute
  meets (a `javascript:` value refused there too); an element of the RDF namespace but `rdf:RDF`
  refused. A picture in it is embedded (Q23: an
  image's `href`, plain or `xlink:`, a `data:image/…` URI, Inkscape's "Embed"). Inkscape's script
  beside a mesh gradient or a hatch (a `script` of the root's own with the id `mesh_polyfill` or
  `hatch_polyfill`, writing nothing else but a type) is dropped the same way (Q27), the mesh or the
  hatch then drawn as the browser draws it, which is nothing; any other script is refused. The page
  loads and runs nothing a drawing points to elsewhere: the host serves it under a content policy
  that lets the browser load and run the page's own files alone, and the drawing's own route under
  one that runs and loads nothing but its embedded pictures; neither may be shown inside another
  page's frame. Without one the session has dashboards and no layout view.
- `headline` (none): object IDs shown in the top bar, in order.
- `object` (none): `[[object]]` tables.
- `dashboard` (none): `[[dashboard]]` tables.

**An object** (`[[object]]`): something on the plant with a value.
- `id` (required): an ASCII letter, then ASCII letters, digits, `-`, `_` and `.`, at most 64; no two
  objects share one, whatever the case; never one the page names its own (`app`, or beginning `sv-`). The layout's element with this `id` shows the object: a
  group, a shape or a text (`g`, `rect`, `circle`, `ellipse`, `path`, `polygon`, `polyline`, `line`,
  `text`), inside no other object's element, with nothing but groups (`g`) between it and the
  drawing's root, holding nothing but groups, shapes, texts and their spans, a title or a
  description (`g`, `rect`, `circle`, `ellipse`, `path`, `polygon`, `polyline`, `line`, `text`, `tspan`,
  `title`, `desc`) (Q25), a text or a span holding nothing but its spans, a title or a description
  (`tspan`, `title`, `desc`), a title or a description nothing, and a span standing inside a text
  alone. The state's paint outranks whatever paint the drawing
  writes on it and on a group's shapes and inner groups, as attributes or in `style` (never
  `!important` there, however CSS spells it); a group's text keeps the paint it writes.
- `label` (`id`): the object's name on the screen.
- `value` (required): the series it reads, an inline table:
  - `source` (required): a source of the session's project (a log, an OPC source, a channel).
  - `series` (required): a series that source carries: a capture rule's group (not its key group)
    for a log the rule reads, an OPC tag's or bit's series for an OPC source, a message's field for
    a channel; typed as portal types it (a type's word in any case), and, where several rules or
    messages carry it, numeric only where every one of them types it so.
  - `key` (none): the one key read, not empty, for a numeric series whose samples carry keys (a
    text or a time series has no value per key to read); absent, the latest sample whatever its key,
    or, for a marker, one marker per key.
- `unit` (`""`): shown after the value.
- `decimals` (none): the places a number is shown with, 0 to 6; absent, as it reads, at most three
  places, trailing zeros dropped.
- `show` (`"state"`): how the layout shows the object: `state` (its element takes the state's
  class, and its mark and word when not normal), `level` (as `state`, and its element fills from
  the bottom of the screen by the value's place in `range`, a shape or a text within its outline
  by its own fill rule (a hole `evenodd` leaves stays empty), a group its box, an element with no
  area (a line, a shape whose outline holds none: a straight path or polyline, or a group of them)
  its box widened to its stroke across it, that stroke drawn as the level's track, and a shape drawn
  as a line around an area (below; or a group holding one) along its lines, over the box of its
  lines as painted, those lines its track), `value` (as
  `state`, and the value
  written over its element) or `move` (its element is a marker placed along `path` by the value's
  place in `range`, its own transform kept; it slides to each new place over the time since its
  last, at most a second, and a step of more than half the range either way is taken for a wrap
  around the path and set at once, as is its first place and its return after its value was no
  number). A level and a marker need a numeric
  series.

  A shape drawn as a line (Q30, decided: "Its line, as drawn") shows its state on its line alone: a
  shape whose fill is `none` as the drawing stands (written on it, in its `style` or on a group
  above), and a shape with no area (a line, a straight path or polyline). Its line takes the state's
  colour (a marker's, in normal, the colour a marker's body takes; stale dashed) at the width it was
  drawn with, never thinner than the page's own outline (1.4, 2 in alarm, 2.5 selected); nothing is
  painted inside it, so a click inside it picks what lies there. A level on it runs along its line,
  the line its track. A shape drawn with a fill, of any colour or opacity (zero, or the background's
  colour, included), is a body: its inside takes the state's colour. A group's shapes each go by
  their own fill; a text is a body whatever its fill. An outline meant to be painted as a body needs
  a fill in Inkscape (Fill and Stroke, a flat colour).
- `range` (`[0, 100]`): exactly two numbers, the low and the high of a level or a marker, low below
  high, both finite.
- `path` (required for `move`, refused otherwise): the `id` of the layout element the marker
  follows, a `path`, `line`, `polyline`, `polygon`, `rect`, `circle` or `ellipse`.
- `states` (none): the rules, in order; the first that holds names the state; none holding, the
  state is normal.
- `normal` (`"ok"`): the word of the normal state.
- `stale_after_ms` (none): a freshness bound above 0: with it, the object is stale when no sample of its
  series arrived within that many milliseconds, even while its source is live; for a marker per
  key, a key with no sample within it is no longer shown (absent, after 10000 ms).
- `actions` (none): the writes the object offers, as inline tables.

**A state rule** (an entry of `states`): exactly one comparison, a state and a word.
- `equals`, `above`, `below`, `at_least`, `at_most` (one, required): the value compared; `equals`
  takes a number (compared as numbers) or a string (compared as text, exactly), the others a
  finite number.
- `state` (required): `near`, `warn`, `alarm` or `disabled`; normal is the absence of a rule, and
  stale is no rule's: it is judged on the arrival clock.
- `word` (the state's name): the word shown with the mark.
- `source`, `series`, `key` (the object's): another series the rule compares instead of the
  object's value, by the same rules as `value`'s keys. A rule takes the object's `key` with the
  rest, so on a keyed object a rule over a text series (which carries no key) is refused.

The states read with a mark and a word everywhere: normal ●, near ■, warn ■, alarm !, disabled ▨,
stale ◌, and the page's own selected ◆. Stale overrides the rules: an object with no value yet, whose source is away (idle past the
project's window, retrying, ended or failed, or waiting again once it has delivered: an OPC source
reconnecting, a channel whose peer left), or whose value is older than its `stale_after_ms`, is
stale, a last value kept and greyed.

**An action** (an entry of `actions`): a write the side panel offers, posted to portal's write
surface (`POST /s/<name>/portal/api/opc/write`), never written by supervisão itself.
- `label` (required): the button's text.
- `source` (required): an OPC source of the project.
- `tag` (required): the tag's node id as the project's OPC rule writes it (portal names a tag by it), a tag the rule marks writable.
- `value` (required): the value written, as text, coerced by portal to the tag's type.

The page shows an action gated (the warn colour) and disabled while the session's switch is off;
portal answers a post 403 while it is off, whoever sends it. A press's answer is said under the
object pressed, the last answer of each of its actions in a line of its own, in the actions' order
(two of one label are two actions; an action stays busy while its post is out, that action alone): written, refused (by the switch, a value or a body portal cannot read, or the
plant), not sent (the plant never saw it), not confirmed (it may have reached the plant) or no
answer (portal's answer never came whole, came unreadable, or came in no form of portal's, another
code or a success that says no `ok`: the post may have left and the write landed, the page unable to
tell a post that never left from an answer lost on the way back).

**A dashboard** (`[[dashboard]]`):
- `name` (required): its name on the screen, unique in the file.
- `columns` (`4`): the grid's columns, 1 to 12.
- `panel` (none): `[[dashboard.panel]]` tables, laid out in order. The page asks again for the dashboard
  shown every five seconds, never while its last ask is unanswered, and gives an ask up after ten
  seconds with no answer, saying so in the dashboard's place.

**A panel** (`[[dashboard.panel]]`): every panel has a `kind` (required), a `title` (the object's
label for a panel of one object, the table's name for a table's, else `"State over time"`,
`"States"` or `"Levels"`) and a `span` (`1`: the columns it takes, 1 to the
dashboard's `columns`). An entry of `objects` ending in `*` names every object whose ID starts with
what precedes it, in the binding's order, and must name at least one. A window is the last
`minutes` up to now on the store's time axis; `minutes` and `bucket_minutes` are above 0. A
trend, bars, a timeline and levels chart numbers: their objects read numeric series. A column a
panel names is checked against its table's where the project states them (a capture rule's, an OPC
rule's, a message's, each beside `source`, `key`, `index_ms`, `ts`, `arrival_ms` and `seq`); a
view's are the engine's, judged when the panel is computed. A panel that cannot be computed says why
in its own place and the others are drawn (a view's column of a type the engine's driver cannot read,
`TIME_NS`, is one such cause).
- `value`: a tile with the object's value, unit, state and a sparkline. `object` (required),
  `minutes` (`30`: the sparkline's window), `target` (none: the tile says how far the value is from
  it, in percent of the target's size, signed; a target of 0 says nothing). A tile not normal says
  the rule that named its state (one over another series names that series and its key, its
  comparison bare). A number a person wrote (a rule's, a target, a limit, a cells' spread) is said
  in full, as the binding writes it, never rounded to the screen's three places.
- `trend`: the object's series over a window with a dashed limit and its breaches marked.
  `object` (required), `minutes` (`60`), `limit` (none): `{ above = x }` or `{ below = x }`; a
  breach is a point past it. A sample that is no finite number (NaN, an infinity) is no value: a
  trend, a sparkline and a bucket leave it out.
- `bars`: the object's series in buckets of `bucket_minutes` aligned on the clock (a width that
  divides a day from midnight, another from the epoch: a week from a Thursday), the bucket now
  running marked, against a dashed `target`; a bar runs from 0 up to its value, or down to it below 0. `object` (required), `minutes` (`60`),
  `bucket_minutes` (`5`), `aggregate` (`"mean"`: `mean`, `sum`, `count`, `min`, `max` or `last`),
  `target` (none).
- `timeline`: per object one bar of its state over the window, each state lasting until the next
  sample, the one holding at the window's start (its last sample within the day before) drawn from
  the start. `objects` (required), `minutes` (`60`). The objects' series must be numeric, and their
  rules read their own series alone (Q24).
- `grid`: one small cell per object with its value and state, the heading counting the cells not
  normal. `objects` (required).
- `levels`: one horizontal bar per object, its value's place in the object's `range`, with ticks.
  `objects` (required), `ticks` (none: values in the objects' units).
- `table`: rows of a table of the session, newest first. `table` (required: a capture rule, an OPC
  rule, a channel message or a view of the project), `columns` (none: every column), each
  `{ name, label, bar, decimals, states }` (`name` required; `bar` true draws the value's magnitude as
  a bar against the column's largest in the page; `states` rules as an object's), `sort` (none:
  `{ column, descending }`, `descending` false unless written, applied to the rows shown, a column of the panel's, or of the table's
  when the panel names none), `limit` (`50`, 1 to 1000). A column's `decimals` are 0 to 6; its
  rules compare its own value; a time is written as the store's clock reads it: a timestamp of any
  unit or zone to the second, a date as its day, a time of day, with its zone or without, to the
  second (the day's end, 24:00:00, as itself); an integer in its own digits, however large (a DECIMAL is read as the double nearest it);
  whole numbers sort exactly. A column is read by its engine type: in a numeric one an integer past
  64 bits (which portal writes as its digits) is a number, its places written as zeros (none, with no point, at 0), its bar
  and its rules reading it (a rule through the double nearest it); in any other a string is text,
  sorted as text, whatever its characters; a boolean is 1 or 0 to its rules, its bar and its sort,
  written true or false. A time past the clock's reach (beyond the year 262 143
  either way, the engine's infinities among them) is written as its milliseconds.
- `cells`: charts in cells, one row per value of a key column (a number by its full value, an integer however large, a time as
  the clock reads it), in the key column's own order by its engine type (a number by its value, a time by the clock, a boolean false before true, any other type as text, an ENUM's labels among them, a text column's digits as
  text), of a table over a window, a row with no key or no value left out and counted: the
  median, a sparkline of the median per `bucket_minutes`, the distribution from median − `spread`
  to median + `spread` in 20 bins, σ and n. `table` (required; a view must carry `index_ms`,
  `source` and `seq`, by which its rows are read in order while rows arrive, each once, a row told
  from another by every column), `key` (required), `value`
  (required: a numeric column by its engine type, another refused in the panel's place),
  `minutes` (`60`), `bucket_minutes` (`5`), `spread` (required,
  above 0). It reads at most the newest 50 000 rows of the window, and says so when a row of the
  window was left unread.

## Refusals

A misspelled key anywhere; a header of another format or version; a session name of another shape
or twice; a project or binding file that cannot be read or does not load (with portal's reason
for a project); an object ID of another shape or twice whatever the case; a source the project
lacks; a series its source does not carry (with the series it does carry); a level or a marker on
a series that is not numeric; places past 6; a freshness bound of 0; a `path` on an object that
does not move, a marker without one, or one naming no element of the layout or an element no
marker can follow; a `range` of other than two numbers, empty or not finite; an empty `key`; a rule
with no comparison or two, a state outside
the four, a comparison that is not a finite number; an action whose source is no OPC source of the
project or whose tag no rule marks writable, or whose label is empty; a headline or panel naming no
object, an `objects` pattern matching none; an empty dashboard name, or one twice; columns outside 1
to 12; a panel without a kind, of an unknown kind, or with a key its kind does not take; a span
past the columns; `minutes` or `bucket_minutes` of 0; a target, a limit or a tick that is not a
finite number, a limit naming both sides, an unknown aggregate; a trend, bars, a timeline or levels
over a series that is not numeric; a timeline over an object with a rule over another series; a
table the project lacks; a table panel's limit outside 1 to
1000, a column with an empty name, places past 6 or a rule naming a `source`, a `series` or a `key`
(a column's rule compares its own value), a sort column the
panel or its table lacks; a column, key or value the table lacks where the project states its
columns, a value that is not numeric; a `spread` not above 0; a layout that cannot be read, is not
an SVG document (its root an `svg` in the SVG namespace), or holds (outside Inkscape's own elements, dropped unread) a script, a `<style>` sheet, an animation (`animate`, `animateColor`, `animateMotion`,
`animateTransform`, `discard`, `set`), a `class`, an id the page names its own (`app` and any beginning
`sv-`, its case as written), an attribute beginning `data-`, in any case (the page's own: it
tags what it adds and reads a marker's key by them), CSS that moves, times or unpins what the page
writes (the properties `all`, `transform`, `translate`, `rotate`, `scale`, `transform-origin`, `transform-box`, `transform-style`,
`perspective` and `pointer-events` and every `transition`, `animation` and `offset` property, each by
its name and every longhand of it (the name, a hyphen and more), in a `style`, under any vendor's
prefix (`-webkit-`, `-moz-`, `-ms-`, `-o-`), a name with white space or a comment inside it declaring nothing; the attributes
`transform-origin` and `pointer-events`, an element's own `transform` attribute kept but the root's), a shape's geometry written as CSS (the properties `d`, `x`, `y`, `width`, `height`, `rx`, `ry`, `cx`, `cy` and `r` in a `style`: the page reads a shape by its attributes, as Inkscape writes it), a stroke width written as a percentage, a `calc()` or a `var()` (as an attribute or in a `style`: the page reads a line's width as a length), a path's data the page
cannot read as the browser draws it (anything past the SVG grammar's path data, where the browser
stops drawing: a move first, then the commands `M`, `L`, `H`, `V`, `C`, `S`, `Q`, `T`, `A` and `Z`, in either case, each
with its numbers, white space between and a comma at most between two numbers; a number with a `.`
and no digit after it, an exponent past 38 either way or a number past a float's range; and an
arc's flag not standing alone, `0 1140 0` for `0 1 1 40 0`: Inkscape writes each flag apart), on the root the attributes
`preserveAspectRatio` and `overflow` (the second in its `style` too, and every longhand of it), with
which the drawing would cut what the page writes at its edge or reach past its frame, and on its root
nothing but `width`, `height`, `viewBox`, `version` and `id` and Inkscape's own attributes (in the two namespaces it writes there,
`sodipodi:` and `inkscape:`, an attribute of its RDF, licence or Dublin Core ones refused; and the
XML ones), any other (a `style`, a presentation attribute) the page's to set, a custom
property (a `style` declaration whose name begins `--`, however CSS spells it) anywhere, a
`direction` (an attribute or in a `style`) outside a text and its spans (`text`, `tspan`, `textPath`),
both of which the page's reset leaves to inheritance (the state colours read custom properties),
foreign content (an
element outside the SVG namespace, Inkscape's own apart where Inkscape writes them), an event handler, an image linking its picture rather than embedding it (an `href`, plain or
`xlink:`, other than a `data:image/…` URI), a script link (a `javascript:` URL in any
attribute or any item of a `;`-separated list, read as a browser reads a URL) or a document type
declaring attribute defaults or using a parameter entity (a browser would apply them unchecked), an
entity of it expanding to an element, or a reference (`&`) in it (a browser expands a character
reference in an entity's value to markup; Inkscape writes none; an entity of text alone, as it
reads, is read); an
object's element of another kind than the page draws on (a clone or an image told what to do in
Inkscape), inside another object's element or anything but groups, hidden (`display: none` on it
or on a group around it, as a hidden layer is), holding anything but groups, shapes, texts and their spans (a shape inside a text, anything inside a
title or a description, a span outside a text), or saying `!important` in a `style` on it or inside it, and a
marker's path inside anything but groups or hidden:
each is refused when the file loads, with its place named, before any session starts.
"###;

// ---- the layout alone (src/svg.rs) ----

use std::path::Path as SvgPath;
use veredas_supervisao::svg::parse;

#[test]
fn a_layout_is_an_svg_document_with_no_script() {
    let p = SvgPath::new("l.svg");
    let ok = parse("<svg xmlns=\"http://www.w3.org/2000/svg\"><g id=\"a\"><path id=\"loop\" d=\"M0 0\"/></g><rect id=\"a\"/></svg>", p).unwrap();
    assert_eq!(ok.element("loop"), Some("path"));
    assert_eq!(ok.element("a"), None, "two elements carry it");
    assert_eq!(ok.ids["a"].1, 2);
    assert_eq!(parse("<html/>", p).unwrap_err(), "l.svg is not an SVG document: its root is <html>");
    assert!(parse("<svg>", p).unwrap_err().starts_with("l.svg is not an XML document: "));
    assert_eq!(parse("<svg xmlns=\"http://www.w3.org/2000/svg\"><script>x()</script></svg>", p).unwrap_err(), "l.svg holds a <script> element: a layout is a drawing, with no script and no foreign content");
    assert_eq!(parse("<svg xmlns=\"http://www.w3.org/2000/svg\"><rect onclick=\"x()\"/></svg>", p).unwrap_err(), "l.svg holds an event handler (`onclick` on <rect>): a layout is a drawing, with no script");
    assert_eq!(parse("<svg xmlns=\"http://www.w3.org/2000/svg\"><rect ONLOAD=\"x()\"/></svg>", p).unwrap_err(), "l.svg holds an event handler (`ONLOAD` on <rect>): a layout is a drawing, with no script");
    assert!(parse("<svg xmlns=\"http://www.w3.org/2000/svg\"><rect one=\"1\"/></svg>", p).is_err(), "any on* attribute");
    assert!(parse("<svg xmlns=\"http://www.w3.org/2000/svg\"><rect o=\"1\" on=\"1\"/></svg>", p).is_ok(), "on alone names no event");
    assert!(parse("<svg xmlns=\"http://www.w3.org/2000/svg\"><foreignObject/></svg>", p).is_err());
    // A name with a letter past ASCII is read, never cut inside it.
    assert!(parse("<svg xmlns=\"http://www.w3.org/2000/svg\"><rect o\u{e9}=\"1\" \u{e9}t\u{e9}=\"2\"/></svg>", p).is_ok());
    assert!(parse("<svg xmlns=\"http://www.w3.org/2000/svg\"><rect on\u{e9}=\"1\"/></svg>", p).is_err(), "on followed by anything is an event's");
    // The root in the SVG namespace, or no drawing a browser lays out.
    assert_eq!(parse("<svg/>", p).unwrap_err(), "l.svg is not an SVG document: its root is not in the SVG namespace (http://www.w3.org/2000/svg)");
    assert_eq!(parse("<svg xmlns=\"urn:not-svg\"/>", p).unwrap_err(), "l.svg is not an SVG document: its root is not in the SVG namespace (http://www.w3.org/2000/svg)");
    assert!(parse("<s:svg xmlns:s=\"http://www.w3.org/2000/svg\"><s:rect id=\"r\"/></s:svg>", p).unwrap().element("r") == Some("rect"), "a prefix is a spelling");
    // A link that runs script, in either attribute's spelling, whatever its case and spacing.
    assert_eq!(parse("<svg xmlns=\"http://www.w3.org/2000/svg\"><a href=\" JavaScript:alert(1)\"><rect/></a></svg>", p).unwrap_err(), "l.svg holds a script link (`JavaScript:alert(1)` on <a>): a layout is a drawing, with no script");
    assert!(parse("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"><a xlink:href=\"javascript:x()\"/></svg>", p).is_err());
    assert!(parse("<svg xmlns=\"http://www.w3.org/2000/svg\"><a href=\"#loop\"><rect/></a></svg>", p).is_ok(), "a link within the drawing is a drawing's");
    // As a browser reads a URL: a tab, a line break or a carriage return inside the scheme is
    // dropped, leading controls trimmed; in any attribute, an animation's `to` among them.
    for (spelled, shown) in [("java&#9;script:alert(1)", "java\tscript:alert(1)"), ("java&#10;script:alert(1)", "java\nscript:alert(1)"), ("java&#13;script:alert(1)", "java\rscript:alert(1)"), ("&#9; javascript:alert(1)", "javascript:alert(1)")] {
        let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\"><a href=\"{spelled}\"><rect/></a></svg>");
        assert_eq!(parse(&svg, p).unwrap_err(), format!("l.svg holds a script link (`{}` on <a>): a layout is a drawing, with no script", shown.trim()), "{spelled}");
    }
    assert!(parse("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"><a xlink:href=\"java&#9;script:x()\"/></svg>", p).is_err());
    assert_eq!(parse("<svg xmlns=\"http://www.w3.org/2000/svg\"><a><set attributeName=\"href\" to=\"javascript:alert(1)\"/></a></svg>", p).unwrap_err(), "l.svg holds a script link (`javascript:alert(1)` on <set>): a layout is a drawing, with no script");
    // Any attribute: names cannot be listed, so names no list of them would hold stand for the
    // rest (an animation's `from`, a data attribute of any element).
    for (el, name) in [("<set attributeName=\"href\" from=\"javascript:alert(1)\" to=\"#a\"/>", "set"), ("<rect data-x=\"javascript:alert(1)\"/>", "rect")] {
        assert_eq!(parse(&format!("<svg xmlns=\"http://www.w3.org/2000/svg\"><a>{el}</a></svg>"), p).unwrap_err(), format!("l.svg holds a script link (`javascript:alert(1)` on <{name}>): a layout is a drawing, with no script"), "{el}");
    }
    // The root's own handler, the classic one.
    assert_eq!(parse("<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"x()\"/>", p).unwrap_err(), "l.svg holds an event handler (`onload` on <svg>): a layout is a drawing, with no script");
    // Foreign content of any other form: an element outside the SVG namespace, an XHTML frame, a
    // `path` of another namespace a marker would otherwise follow.
    assert_eq!(parse("<svg xmlns=\"http://www.w3.org/2000/svg\"><iframe xmlns=\"http://www.w3.org/1999/xhtml\" srcdoc=\"x\"/></svg>", p).unwrap_err(), "l.svg holds a <iframe> element of the namespace `http://www.w3.org/1999/xhtml`: a layout is a drawing in the SVG namespace (Inkscape's own elements apart), with no foreign content");
    assert_eq!(parse("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:h=\"http://www.w3.org/1999/xhtml\"><h:object data=\"x\"/></svg>", p).unwrap_err(), "l.svg holds a <object> element of the namespace `http://www.w3.org/1999/xhtml`: a layout is a drawing in the SVG namespace (Inkscape's own elements apart), with no foreign content");
    assert_eq!(parse("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:x=\"urn:not-svg\"><x:path id=\"loop\"/></svg>", p).unwrap_err(), "l.svg holds a <path> element of the namespace `urn:not-svg`: a layout is a drawing in the SVG namespace (Inkscape's own elements apart), with no foreign content");
    assert_eq!(parse("<s:svg xmlns:s=\"http://www.w3.org/2000/svg\"><rect/></s:svg>", p).unwrap_err(), "l.svg holds a <rect> element of the namespace `none`: a layout is a drawing in the SVG namespace (Inkscape's own elements apart), with no foreign content");
    // A list of values (an animation's `values`) is read item by item, as a browser reads each.
    for values in ["#a;javascript:alert(1)", "#a; javascript:alert(1)", "#a;java&#9;script:x()"] {
        let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\"><a><animate attributeName=\"href\" values=\"{values}\" dur=\"1s\"/><rect/></a></svg>");
        assert!(parse(&svg, p).unwrap_err().starts_with("l.svg holds a script link (`#a;"), "{values}");
    }
    // (A list of links within the drawing is no script; the animation carrying it is refused as one.)
    assert_eq!(parse("<svg xmlns=\"http://www.w3.org/2000/svg\"><a><animate attributeName=\"href\" values=\"#a;#b\" dur=\"1s\"/><rect/></a></svg>", p).unwrap_err(), "l.svg holds a <animate> element: a layout is a still drawing, the page drawing its states and moving its markers itself");
    // A document type declaring attribute defaults: a browser adds them (an element's namespace,
    // a link, a handler) and this check would not see them; a parameter entity alike.
    for subset in ["<!ATTLIST iframe xmlns CDATA \"http://www.w3.org/1999/xhtml\">", "<!ATTLIST a href CDATA \"javascript:alert(1)\">", "<!ATTLIST rect onclick CDATA \"alert(1)\">"] {
        let svg = format!("<!DOCTYPE svg [{subset}]><svg xmlns=\"http://www.w3.org/2000/svg\"><iframe srcdoc=\"x\"/><a><rect/></a></svg>");
        assert_eq!(parse(&svg, p).unwrap_err(), "l.svg declares attribute defaults (`<!ATTLIST`) in its document type: a browser would add attributes this check never sees", "{subset}");
    }
    assert!(parse("<!DOCTYPE svg [<!ENTITY % d \"<!ATTLIST rect onclick CDATA 'x()'>\"> %d;]><svg xmlns=\"http://www.w3.org/2000/svg\"><rect/></svg>", p).unwrap_err().starts_with("l.svg is not an XML document: "), "a parameter entity's reference is no XML this reader reads");
    assert!(parse("<!DOCTYPE svg [<!ENTITY w \"40\">]><svg xmlns=\"http://www.w3.org/2000/svg\"><rect id=\"r\" width=\"&w;\"/></svg>", p).unwrap().element("r") == Some("rect"), "a general entity, expanded and checked, is read");
    // A document type, as drawing tools export it, is read.
    assert!(parse("<?xml version=\"1.0\"?>\n<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\">\n<svg xmlns=\"http://www.w3.org/2000/svg\"><rect id=\"x\"/></svg>", p).unwrap().element("x") == Some("rect"));
}

/// What the reader tells an engineer to do in Inkscape for an element the page draws no object on,
/// in the test's own words: a clone unlinked, an image drawn or moved out.
fn hint(kind: &str) -> &'static str {
    match kind {
        "use" => " (a clone: unlink it in Inkscape, Edit › Clone › Unlink Clone)",
        "image" => " (an image: draw it as shapes, or move it out of the object's group)",
        _ => "",
    }
}

/// The drawing the page draws on (Q25), by the reader's own lists: an object on every element of
/// `DRAWN` loads, on any other kind is refused by its kind's name; an object's element and a marker's
/// path with nothing but `AROUND` (groups) between it and the root load, and inside anything else
/// (every element the reference listed before, a shape, a title, a switch, a link, an unknown one)
/// are refused by it; an object's element inside another object's, holding a `use`, or saying
/// `!important` as CSS reads it in a `style` on it or inside it, refused; a sheet and every animation
/// (`ANIMATIONS`) anywhere, refused. Each at every depth (directly, through a group of no id, through
/// one no object names), beside its near miss that loads; a `class`, the page's ids and the moving
/// attributes, and their near misses, at every place (the root, a group around the object, the
/// object's element, inside it and beside it). Every list is held to the reference's own sentence.
#[test]
fn the_reader_refuses_a_drawing_the_page_does_not_draw_by_its_own_lists() {
    use veredas_supervisao::svg::{ANIMATIONS, AROUND, DIRECTED, DRAWN, GEOMETRY, HOLDS, IN_TEXT, MOVING, MOVING_ATTRIBUTES, MOVING_FAMILIES, PATH_COMMANDS, PATH_EXPONENT, ROOT_ATTRIBUTES, ROOT_FRAMED, VENDOR_PREFIXES, declared, moves_the_page, says_important};
    // The lists are the reference's, each member named in its own sentence: the kinds an object is
    // shown on, what may stand around them and inside them, the animations, the properties and
    // attributes that move, time or unpin what the page writes.
    let flat = REFERENCE.replace("\n  ", " ").replace('\n', " ");
    let named = |from: &str, to: &str| -> Vec<String> {
        let at = flat.find(from).unwrap_or_else(|| panic!("{from}")) + from.len();
        flat[at..at + flat[at..].find(to).unwrap()].split('`').skip(1).step_by(2).map(String::from).collect()
    };
    assert_eq!(named("shows the object: a group, a shape or a text (", ")"), DRAWN);
    assert_eq!(named("with nothing but groups (", ")"), AROUND);
    assert_eq!(named("holding nothing but groups, shapes, texts and their spans, a title or a description (", ")"), HOLDS);
    assert_eq!(named("a text or a span holding nothing but its spans, a title or a description (", ")"), IN_TEXT);
    assert_eq!(named("an animation (", ")"), ANIMATIONS);
    assert_eq!(named("CSS that moves, times or unpins what the page writes (the properties ", " and every"), MOVING);
    assert_eq!(named("`pointer-events` and every ", " property, each by"), MOVING_FAMILIES);
    assert_eq!(named("under any vendor's prefix (", ")"), VENDOR_PREFIXES);
    assert_eq!(named("declaring nothing; the attributes ", ", an element's own"), MOVING_ATTRIBUTES);
    assert_eq!(named("a shape's geometry written as CSS (the properties ", " in a `style`"), GEOMETRY);
    const INFEED: &str = "<rect id=\"infeed\" x=\"20\" y=\"96\" width=\"40\" height=\"28\"/>";
    const LOOP: &str = "<path id=\"loop\" d=\"M 80 40 H 320 A 70 70 0 0 1 320 180 H 80 A 70 70 0 0 1 80 40 Z\" fill=\"none\" stroke=\"#26262A\" stroke-width=\"14\"/>";
    let with_svg = |from: &str, to: &str| {
        let mut ex = example();
        assert!(ex.svg.contains(from), "{from}");
        ex.svg = ex.svg.replace(from, to);
        ex
    };
    let depths: [(&str, &str); 3] = [("", ""), ("<g>", "</g>"), ("<g id=\"layer-2\">", "</g>")];
    // Every place an attribute can stand in the drawing, with the element it stands on: the root, a
    // group around the object, the object's element itself (unless the attribute is an id), and an
    // element inside it and beside it at every depth.
    const ROOT: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 400 220\">";
    let places = |attr: &str| -> Vec<(String, &'static str, Example)> {
        let mut out = vec![
            ("the root".to_string(), "svg", with_svg(ROOT, &ROOT.replacen("<svg ", &format!("<svg {attr} "), 1))),
            ("a group around the object".to_string(), "g", with_svg(INFEED, &format!("<g {attr}>{INFEED}</g>"))),
        ];
        if !attr.starts_with("id=") {
            out.push(("the object's element".to_string(), "rect", with_svg(INFEED, &INFEED.replacen("<rect ", &format!("<rect {attr} "), 1))));
        }
        for (open, close) in depths {
            out.push((format!("inside it {open}"), "rect", with_svg(INFEED, &format!("<g id=\"infeed\">{open}<rect {attr}/>{close}</g>"))));
            out.push((format!("beside it {open}"), "rect", with_svg(INFEED, &format!("{INFEED}{open}<rect {attr}/>{close}"))));
        }
        out
    };
    for kind in DRAWN {
        let ex = with_svg(INFEED, &format!("<{kind} id=\"infeed\"/>"));
        assert!(outcome(&ex).is_ok(), "{kind}: {:?}", outcome(&ex).err());
    }
    for kind in ["tspan", "use", "image", "svg", "textPath", "switch", "a", "symbol"] {
        let ex = with_svg(INFEED, &format!("<{kind} id=\"infeed\"/>"));
        assert_eq!(binding_refusal(&ex), format!("object `infeed`: its element is a <{kind}>{}, which the page draws no object on (one of {})", hint(kind), DRAWN.join(", ")), "{kind}");
    }
    // What stands around: groups load at every depth; anything else is refused by its name.
    for (open, close) in depths {
        for g in AROUND {
            assert!(outcome(&with_svg(INFEED, &format!("<{g}>{open}{INFEED}{close}</{g}>"))).is_ok(), "{g} {open}");
            assert!(outcome(&with_svg(LOOP, &format!("<{g}>{open}{LOOP}{close}</{g}>"))).is_ok(), "{g} {open}");
        }
        for outside in ["svg", "defs", "symbol", "marker", "pattern", "mask", "clipPath", "text", "rect", "circle", "title", "desc", "metadata", "linearGradient", "filter", "image", "switch", "a", "foo"] {
            let ex = with_svg(INFEED, &format!("<{outside}>{open}{INFEED}{close}</{outside}>"));
            assert_eq!(binding_refusal(&ex), format!("object `infeed`: its element stands inside a <{outside}> of the layout, where the page cannot measure or paint it as drawn"), "{outside} {open}");
            let ex = with_svg(LOOP, &format!("<{outside}>{open}{LOOP}{close}</{outside}>"));
            assert_eq!(binding_refusal(&ex), format!("object `parcel-1`: the path `loop` stands inside a <{outside}> of the layout, where the page cannot measure it as drawn"), "{outside} {open}");
        }
    }
    // Inside another object's element refused, at every depth; inside a group no object names,
    // loading.
    let outlet = "<rect id=\"outlet-1\" x=\"130\" y=\"4\" width=\"24\" height=\"28\"/>";
    for (open, close) in depths {
        let mut nested = example();
        nested.svg = with_svg(outlet, &format!("<g id=\"outlet-2\">{open}{outlet}{close}</g>")).svg.replacen("<rect id=\"outlet-2\"", "<rect id=\"was-outlet-2\"", 1);
        assert_eq!(binding_refusal(&nested), "object `outlet-1`: its element stands inside `outlet-2`'s, whose state and selection would reach into it", "{open}");
    }
    assert!(outcome(&with_svg(outlet, &format!("<g id=\"layer-1\">{outlet}</g>"))).is_ok());
    // A `use` inside an object's element refused at every depth; one outside any, loading.
    for (open, close) in depths {
        assert_eq!(binding_refusal(&with_svg(INFEED, &format!("<g id=\"infeed\">{open}<use href=\"#loop\"/>{close}</g>"))), "object `infeed`: its element holds a <use> (a clone: unlink it in Inkscape, Edit › Clone › Unlink Clone), which the page does not paint as the object (it holds groups, shapes, texts and their spans alone)", "{open}");
    }
    assert!(outcome(&with_svg(INFEED, &format!("{INFEED}<use href=\"#loop\"/>"))).is_ok());
    // `!important` as CSS reads a declaration (its `!` itself, white space and comments after it, the
    // word in any case, written or escaped, ending there), in a `style` on an object's element or
    // inside it at every depth, refused; a `style` without it, one inside a comment or a longer
    // word, and one outside every object's element, loading. (XML keeps a tab, a line feed or a
    // carriage return written as a reference; form feed is no XML character.)
    let important = "object `infeed`: a `style` attribute on its element or inside it says `!important`, which would outrank the state's paint";
    let spellings = ["fill: red ! IMPORTANT", "fill:red !&#9;important", "fill:red !&#10;important", "fill:red !&#13;important", "fill:red !/**/important", "fill:red !/* x */ important", "fill:red !\\important", "fill:red !\\69 mportant", "fill:red !impor\\tant", "fill:red!important;stroke:#000", "font-family:'/*';fill:red !important;font-weight:'*/'", "fill:url(/*);fill:red !important;stroke:url(*/)", "fill:red !\\69&#13;&#10;mportant"];
    for s in spellings {
        assert_eq!(binding_refusal(&with_svg(INFEED, &format!("<rect id=\"infeed\" style=\"{s}\"/>"))), important, "{s}");
        for (open, close) in depths {
            assert_eq!(binding_refusal(&with_svg(INFEED, &format!("<g id=\"infeed\">{open}<rect style=\"{s}\"/>{close}</g>"))), important, "{s} {open}");
        }
    }
    for s in ["fill: red; stroke: #000", "fill: red /* !important */", "fill: red !importantly", "fill: red ! impor tant", "fill: red !impor/**/tant", "font-family: 'a !important'", "fill: url(#a!important)"] {
        assert!(outcome(&with_svg(INFEED, &format!("<rect id=\"infeed\" style=\"{s}\"/>"))).is_ok(), "{s}");
    }
    assert!(outcome(&with_svg(INFEED, &format!("{INFEED}<rect style=\"fill:#000 !important\"/>"))).is_ok());
    // The CSS reading itself, a form feed and a carriage return among its white space.
    assert!(says_important("fill:red !\x0c important") && says_important("fill:red !\r\nIMPORTANT") && !says_important("fill:red \\21 important"));
    // The drawing's own sheet, at every depth.
    for (open, close) in depths {
        assert!(binding_refusal(&with_svg(INFEED, &format!("{open}<style>.a {{ fill: red }}</style>{close}{INFEED}"))).ends_with("layout.svg holds a <style> sheet, which the page would apply to its own screens too: write the drawing's paint on its elements"), "{open}");
    }
    // What stands inside an object's element: every one of `HOLDS` (a span inside a text) loads at
    // every depth; anything else is refused by its name.
    for (open, close) in depths {
        for inner in HOLDS {
            let el = if inner == "tspan" { "<text><tspan>x</tspan></text>".to_string() } else { format!("<{inner}/>") };
            assert!(outcome(&with_svg(INFEED, &format!("<g id=\"infeed\">{open}{el}{close}</g>"))).is_ok(), "{inner} {open}");
        }
        for other in ["use", "a", "switch", "svg", "image", "foo", "pattern", "clipPath"] {
            assert_eq!(binding_refusal(&with_svg(INFEED, &format!("<g id=\"infeed\">{open}<{other}/>{close}</g>"))), format!("object `infeed`: its element holds a <{other}>{}, which the page does not paint as the object (it holds groups, shapes, texts and their spans alone)", hint(other)), "{other} {open}");
        }
    }
    // What stands inside a text, a span, a title or a description (Inkscape writes an object's title
    // and description inside it, a text's too): inside a text or a span, the object's element itself a
    // text or one inside its group at every depth, each of `IN_TEXT` loads and every other of `HOLDS`
    // is refused with its place; inside a title or a description every one of `HOLDS` is refused; a
    // span outside a text is refused. The browser draws none of them, while the page would read a
    // shape there as drawn (a level's copy pairing its shapes with the wrong originals).
    let held = |inner: &str, within: &str| format!("object `infeed`: its element holds a <{inner}> inside a <{within}>, which the page does not paint as the object (it holds groups, shapes, texts and their spans alone)");
    for inner in HOLDS {
        let el = format!("<{inner}/>");
        let mut cases: Vec<(&str, Example)> = vec![
            ("text", with_svg(INFEED, &format!("<text id=\"infeed\" x=\"20\" y=\"96\">{el}</text>"))),
            ("tspan", with_svg(INFEED, &format!("<text id=\"infeed\" x=\"20\" y=\"96\"><tspan>{el}</tspan></text>"))),
        ];
        for (open, close) in depths {
            for (within, around, after) in [("text", "<text>", "</text>"), ("tspan", "<text><tspan>", "</tspan></text>"), ("title", "<title>", "</title>"), ("desc", "<desc>", "</desc>")] {
                cases.push((within, with_svg(INFEED, &format!("<g id=\"infeed\">{open}{around}{el}{after}{close}</g>"))));
            }
        }
        for (within, ex) in cases {
            if matches!(within, "text" | "tspan") && IN_TEXT.contains(&inner) {
                assert!(outcome(&ex).is_ok(), "a <{inner}> inside a <{within}>");
            } else {
                assert_eq!(binding_refusal(&ex), held(inner, within), "a <{inner}> inside a <{within}>");
            }
        }
    }
    for (open, close) in depths {
        assert_eq!(binding_refusal(&with_svg(INFEED, &format!("<g id=\"infeed\">{open}<tspan>x</tspan>{close}</g>"))), held("tspan", "g"), "{open}");
    }
    // A path's data, read by the SVG grammar as the browser reads it, on the object's own path, on a
    // path inside an object's group and on one beside every object: every command of
    // `PATH_COMMANDS`, in either case, loads with its numbers once and again; each with a number
    // short, each first but a move, a number after a close, refused where the grammar stops; every
    // form of a number the grammar writes loads, every other (and one past the browser's float)
    // refused; white space and commas as the grammar places them; an arc's flags standing alone
    // loading, run together, joined to a number or other than `0` and `1` refused. The browser stops
    // drawing where its grammar stops, and reads `0 1140 0` as two flags and a point, while the page
    // reads the numbers.
    let path_places = |d: &str| -> Vec<(&'static str, Example)> {
        vec![
            ("the object's path", with_svg(LOOP, &LOOP.replacen("d=\"M 80 40 H 320 A 70 70 0 0 1 320 180 H 80 A 70 70 0 0 1 80 40 Z\"", &format!("d=\"{d}\""), 1))),
            ("a path inside an object's group", with_svg(INFEED, &format!("<g id=\"infeed\"><path d=\"{d}\"/></g>"))),
            ("a path beside every object", with_svg(INFEED, &format!("{INFEED}<path d=\"{d}\"/>"))),
        ]
    };
    let reads = |d: &str| {
        for (place, ex) in path_places(d) {
            assert!(outcome(&ex).is_ok(), "{d}, {place}: {:?}", outcome(&ex).err());
        }
    };
    let stops = |d: &str, at: &str| {
        for (place, ex) in path_places(d) {
            let got = binding_refusal(&ex);
            assert!(got.ends_with(&format!("layout.svg holds path data (on <path>) the page cannot read as the browser draws it, {at}: Inkscape writes a path's data by the SVG grammar, a move first, each command with its numbers and each flag of an arc standing alone")), "{d}, {place}: {got}");
        }
    };
    let stop_at = |rest: &str| format!("from `{}`", rest.chars().take(24).collect::<String>());
    assert_eq!(named("then the commands ", ", in either case"), PATH_COMMANDS.map(|(l, _)| l.to_string()));
    assert!(flat.contains(&format!("an exponent past {PATH_EXPONENT} either way")));
    for (letter, args) in PATH_COMMANDS {
        let set = if letter == 'A' { "20 20 0 1 1 40 0".to_string() } else { (1..=args).map(|k| (3 * k).to_string()).collect::<Vec<_>>().join(" ") };
        for x in [letter, letter.to_ascii_lowercase()] {
            reads(&format!("M 10 10 {x} {set}"));
            if letter != 'M' {
                stops(&format!("{x} {set}"), &stop_at(&format!("{x} {set}")));
            }
            if args == 0 {
                reads(&format!("M 10 10 L 20 20 {x} M 5 5 L 9 9 {x}{x}"));
                stops(&format!("M 10 10 L 20 20 {x} 5 5"), &stop_at("5 5"));
                continue;
            }
            reads(&format!("M 10 10 {x} {set} {set}"));
            reads(&format!("M 10 10 {x}{set},{set}"));
            let short = set.rsplit_once(' ').map_or("", |(s, _)| s);
            stops(&format!("M 10 10 {x} {short}"), "at its end");
            stops(&format!("M 10 10 {x} {short} L 5 5"), &stop_at("L 5 5"));
            if !short.is_empty() {
                stops(&format!("M 10 10 {x} {set} {short}"), "at its end");
            }
        }
    }
    for n in ["1", "-1", "+1", ".5", "-.5", "1.5", "01", "1e2", "1E+2", "1.5e-3", "-.5e1", "1e38", "1e-38", "1e0038", "3.4e38"] {
        reads(&format!("M {n} 10 L 20 20"));
    }
    for n in ["1.", "1.e2", ".", "-", "+", "1e", "1e+", "1e39", "1e-39", "1e0039", "4e38", "--1", "- 1", ".e1"] {
        stops(&format!("M {n} 10 L 20 20"), &stop_at(&format!("{n} 10 L 20 20")));
    }
    for d in ["M 10,10 L 20,20", "M10 10L20 20", "M 10-10 L-20-20", "M 10 10,20 20", "M .5.5 L 1 1", "M 10&#9;10&#10;L&#13;20 20", "  M 10 10 L 20 20  ", "", "   "] {
        reads(d);
    }
    for (d, rest) in [("M 10,,10 L 20 20", ",10 L 20 20"), ("M ,10 10", ",10 10"), ("M 10 10, L 5 5", ", L 5 5"), ("M 10 10 L 5 5,", ","), ("M 10 10 B 5 5", "B 5 5"), ("M 10 10 L 5 5 é", "é"), ("none", "none"), ("M 10 10 H 50 V 50 H 10 Z ; M 100 100 H 140", "; M 100 100 H 140")] {
        stops(d, &stop_at(rest));
    }
    for d in ["M 10 10 a 20,20,0,1,1,40,0", "M 10 10 a 20 20 0 0 0 40 0", "M 10 10 A 20 20 0 1 1 40 0 20 20 0 0 1 80 0"] {
        reads(d);
    }
    for (d, rest) in [("M 10 50 a20 20 0 1140 0", "1140 0"), ("M 10 50 a 20 20 0 11 40 0", "11 40 0"), ("M 10 50 a 20 20 0 1 140 0", "140 0"), ("M 10 50 a 20 20 0 1 1-40 0", "1-40 0"), ("M 10 50 a 20 20 0 2 1 40 0", "2 1 40 0"), ("M 10 50 a 20 20 0 1.0 1 40 0", "1.0 1 40 0")] {
        stops(d, &stop_at(rest));
    }
    // A `class` anywhere, at every place: with no sheet of its own a drawing's class meets only the
    // page's rules.
    for (place, el, ex) in places("class=\"mark\"") {
        assert!(binding_refusal(&ex).ends_with(&format!("layout.svg holds a `class` (on <{el}>): with no sheet of its own a drawing's class meets only the page's own rules")), "{place}");
    }
    // The ids the page names its own, read from the page compiled in (its root, the hatch, a level's
    // clip), refused; any other id loading.
    let bundle = veredas_supervisao::web::APP_JS;
    assert!(bundle.contains("getElementById(\"app\")") && bundle.contains("id=\"sv-hatch\"") && bundle.contains("sv-clip-"), "the page's own ids");
    for id in ["app", "sv-hatch", "sv-clip-infeed", "sv-other"] {
        for (place, el, ex) in places(&format!("id=\"{id}\"")) {
            assert!(binding_refusal(&ex).ends_with(&format!("layout.svg holds the id `{id}` (on <{el}>), which the page names its own")), "{id}, {place}");
        }
    }
    // Others load: each of the page's ids changed in case (the page is in standards mode, an id's
    // case its own), prefixed, suffixed past a whole word, or its `sv-` written otherwise.
    for id in ["app", "sv-hatch", "sv-clip-infeed"] {
        let mut near = vec![id.to_uppercase(), format!("{}{}", id[..1].to_uppercase(), &id[1..]), format!("x{id}"), format!("my-{id}")];
        match id.strip_prefix("sv-") {
            Some(rest) => near.extend([format!("sv_{rest}"), format!("sv{rest}"), format!("SV-{rest}")]),
            None => near.extend([format!("{id}x"), format!("{id}-1")]),
        }
        for n in near {
            assert!(outcome(&with_svg(INFEED, &format!("{INFEED}<rect id=\"{n}\"/>"))).is_ok(), "{n}");
        }
    }
    // What moves, times or unpins what the page writes: every property of `MOVING` (`all` among
    // them) by its name and a longhand, and a transition, an animation and a motion offset by their
    // names and their longhands, each in a `style` however CSS writes it (plainly, after another,
    // under every prefix of `VENDOR_PREFIXES`, escaped, after a comment), and
    // the presentation attributes of `MOVING_ATTRIBUTES`, anywhere, refused; a `style` of other
    // properties, a value that only names one, and the element's own `transform` attribute loading.
    let longhand = |f: &str| [("transition", "duration"), ("animation", "name"), ("offset", "path")].iter().find(|(g, _)| *g == f).map(|(_, l)| format!("{f}-{l}")).unwrap_or_else(|| panic!("{f}: a longhand of it"));
    let moving: Vec<String> = MOVING.iter().flat_map(|p| [p.to_string(), format!("{p}-x")]).chain(MOVING_FAMILIES.iter().flat_map(|f| [f.to_string(), longhand(f)])).collect();
    for prop in &moving {
        let escaped = format!("\\{:x} {}", prop.chars().next().unwrap() as u32, &prop[1..]);
        // At every place: the root, a group around the object, the object's element, inside it and
        // beside it at every depth.
        let crlf = format!("\\{:x}&#13;&#10;{}", prop.chars().next().unwrap() as u32, &prop[1..]);
        let styles = [format!("{prop}: x"), format!("fill: red; {prop}: x"), format!("{escaped}: x"), format!("/* note */ {}: x", prop.to_uppercase()), format!("font-family:'/*'; {prop}: x; font-weight:'*/'"), format!("fill:url(/*); {prop}: x; stroke:url(*/)"), format!("{crlf}: x")].into_iter().chain(VENDOR_PREFIXES.iter().map(|v| format!("{v}{prop}: x")));
        for style in styles {
            for (place, el, ex) in places(&format!("style=\"{style}\"")) {
                let got = binding_refusal(&ex);
                assert!(got.ends_with(&format!("layout.svg holds `{prop}` (on <{el}>), which would move, time or unpin what the page writes: the page places, animates and takes the clicks itself")), "{style}, {place}: {got}");
            }
        }
    }
    // A shape's geometry written as CSS: every property of `GEOMETRY` in a `style`, plainly and in
    // capitals, refused at every place; and a stroke width the page cannot read as a length (a
    // percentage, a `calc()`, a `var()`), as an attribute and in a `style`, refused at every place.
    for prop in GEOMETRY {
        for style in [format!("{prop}: 10px"), format!("fill: red; {}: 10px", prop.to_uppercase())] {
            for (place, el, ex) in places(&format!("style=\"{style}\"")) {
                let got = binding_refusal(&ex);
                assert!(got.ends_with(&format!("layout.svg holds `{prop}` in a `style` (on <{el}>), a shape's geometry written as CSS, which the page reads by its attributes: Inkscape writes a shape's geometry as attributes")), "{style}, {place}: {got}");
            }
        }
    }
    for width in ["5%", "calc(1px + 2%)", "var(--w)"] {
        for written in [format!("stroke-width=\"{width}\""), format!("style=\"stroke-width: {width}\"")] {
            for (place, el, ex) in places(&written) {
                let got = binding_refusal(&ex);
                assert!(got.ends_with(&format!("layout.svg holds the stroke width `{width}` (on <{el}>), a percentage, a `calc()` or a `var()`, which the page reads as no width: write it as a number or a length, as Inkscape does")), "{written}, {place}: {got}");
            }
        }
    }
    for attr in MOVING_ATTRIBUTES {
        for (place, el, ex) in places(&format!("{attr}=\"none\"")) {
            assert!(binding_refusal(&ex).ends_with(&format!("layout.svg holds `{attr}` (on <{el}>), which would move, time or unpin what the page writes: the page places, animates and takes the clicks itself")), "{attr}, {place}");
        }
    }
    // The page's own attributes (Q25): every `data-` attribute the page's source names (read off it,
    // so one the page comes to use is driven too), one in capitals and one it has no use for,
    // refused at every place; an attribute that only begins `data` loading (below).
    let data = page_data_attributes();
    assert!(data.contains("data-for") && data.contains("data-key") && data.contains("data-object"), "{data:?}");
    for attr in data.iter().cloned().chain(["DATA-Key".to_string(), "data-x2".to_string()]) {
        for (place, el, ex) in places(&format!("{attr}=\"A1\"")) {
            let got = binding_refusal(&ex);
            assert!(got.ends_with(&format!("layout.svg holds `{attr}` (on <{el}>), a `data-` attribute, which the page names its own: it tags what it adds and reads a marker's key by them")), "{attr}, {place}: {got}");
        }
    }
    // A script and foreign content refused at every depth, beside the object and inside its element;
    // an event handler at every place (the root, a group around the object, the object's element,
    // inside it and beside it at every depth).
    for el in ["script", "foreignObject"] {
        for (open, close) in depths {
            for svg in [format!("{INFEED}{open}<{el}/>{close}"), format!("<g id=\"infeed\">{open}<rect/><{el}/>{close}</g>")] {
                let got = binding_refusal(&with_svg(INFEED, &svg));
                assert!(got.ends_with(&format!("layout.svg holds a <{el}> element: a layout is a drawing, with no script and no foreign content")), "{svg}: {got}");
            }
        }
    }
    for (place, el, ex) in places("onclick=\"alert(1)\"") {
        let got = binding_refusal(&ex);
        assert!(got.ends_with(&format!("layout.svg holds an event handler (`onclick` on <{el}>): a layout is a drawing, with no script")), "{place}: {got}");
    }
    // A script link in any attribute, as a browser reads a URL (a link's own in any case and spacing,
    // another's with a tab in its scheme, an item of a list), at every place alike.
    for (attr, shown) in [("href=\" JavaScript:alert(1)\"", "JavaScript:alert(1)"), ("data-x=\"java&#9;script:alert(1)\"", "java\tscript:alert(1)"), ("values=\"#a;javascript:alert(1)\"", "#a;javascript:alert(1)")] {
        for (place, el, ex) in places(attr) {
            let got = binding_refusal(&ex);
            assert!(got.ends_with(&format!("layout.svg holds a script link (`{shown}` on <{el}>): a layout is a drawing, with no script")), "{attr}, {place}: {got}");
        }
    }
    // Near misses, at every place but the root (whose own list, below, refuses each): a `style` of
    // other properties, one whose value only names a moving one, a name split by a comment or white
    // space (no declaration, as CSS reads it), one held in a string or a url, and the element's own
    // `transform` attribute (which drawing tools write everywhere).
    for ok in ["style=\"font-family:'transform: x; /*'; fill: red\"", "style=\"fill:url(transform:x;--near:y); stroke: red\"", "style=\"display:inline; fill: red; stroke-width: 2\"", "style=\"font-family: transform\"", "style=\"trans/**/form: rotate(9deg)\"", "style=\"trans form: rotate(9deg)\"", "style=\"trans&#10;form: rotate(9deg)\"", "style=\"pointer/**/-events: none\"", "style=\"font-family: all\"", "datakey=\"A1\"", "data=\"A1\"", "transform=\"translate(10 0)\""] {
        for (place, _, ex) in places(ok).into_iter().filter(|(p, _, _)| p != "the root") {
            assert!(outcome(&ex).is_ok(), "{ok}, {place}: {:?}", outcome(&ex).err());
        }
    }
    // The root holds what Inkscape writes there and nothing else (`ROOT_ATTRIBUTES`, the reference's
    // list, with Inkscape's own attributes in its two namespaces and the XML ones): those load (the Inkscape fixture's root
    // writes them all); any other is refused naming it: a `style` placing its box over the page
    // (fixed, the whole window) or hiding it, a presentation attribute hiding the drawing, a position,
    // an attribute of another namespace, and every near miss above.
    assert_eq!(named("on its root nothing but ", " and Inkscape"), ROOT_ATTRIBUTES);
    let rooted = |what: &str| format!("layout.svg writes `{what}` on its root <svg>, which Inkscape writes none of there: the page sets the root's box and how it shows itself (Inkscape's root holds its size, its view, its version and its id, and Inkscape's own attributes)");
    for (attr, name) in [("style=\"position:fixed;inset:0;z-index:1\"", "style"), ("style=\"display:none\"", "style"), ("style=\"margin:-60px\"", "style"), ("visibility=\"hidden\"", "visibility"), ("opacity=\"0\"", "opacity"), ("display=\"none\"", "display"), ("clip-path=\"url(#c)\"", "clip-path"), ("x=\"10\"", "x"), ("xmlns:o=\"urn:other\" o:y=\"1\"", "y"), ("style=\"display:inline; fill: red; stroke-width: 2\"", "style"), ("datakey=\"A1\"", "datakey")] {
        let got = binding_refusal(&with_svg(ROOT, &ROOT.replacen("<svg ", &format!("<svg {attr} "), 1)));
        assert!(got.ends_with(&rooted(name)), "{attr}: {got}");
    }
    for attr in ["width=\"400\" height=\"220\" version=\"1.1\" id=\"svg1\"", "xml:space=\"preserve\"", "xmlns:inkscape=\"http://www.inkscape.org/namespaces/inkscape\" inkscape:label=\"Plant\"", "xmlns:sodipodi=\"http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd\" sodipodi:docname=\"loop.svg\""] {
        let ex = with_svg(ROOT, &ROOT.replacen("<svg ", &format!("<svg {attr} "), 1));
        assert!(outcome(&ex).is_ok(), "{attr}: {:?}", outcome(&ex).err());
    }
    // An attribute of each of the editor's own namespaces (`EDITOR`) on the root: those Inkscape
    // writes there (`ROOT_EDITOR`, its own two) load; one of each other (its RDF's, a licence's,
    // Dublin Core's, which it writes in the metadata alone) refused, naming it.
    use veredas_supervisao::svg::{EDITOR, ROOT_EDITOR};
    assert!(ROOT_EDITOR.len() == 2 && ROOT_EDITOR.iter().all(|r| EDITOR.iter().any(|(e, _)| e == r)), "{ROOT_EDITOR:?}");
    for (ns, _) in EDITOR {
        let ex = with_svg(ROOT, &ROOT.replacen("<svg ", &format!("<svg xmlns:ed=\"{ns}\" ed:mark=\"x\" "), 1));
        if ROOT_EDITOR.contains(&ns) {
            assert!(outcome(&ex).is_ok(), "{ns} on the root: {:?}", outcome(&ex).err());
        } else {
            let got = binding_refusal(&ex);
            assert!(got.ends_with(&rooted("mark")), "{ns} on the root: {got}");
        }
    }
    // A script link in an attribute of each of the editor's own namespaces (`EDITOR`; read by nothing
    // but this check, the reference's sentence), at every place.
    for (ns, _) in veredas_supervisao::svg::EDITOR {
        for (place, el, ex) in places(&format!("xmlns:ed=\"{ns}\" ed:x=\"javascript:alert(1)\"")) {
            let got = binding_refusal(&ex);
            assert!(got.ends_with(&format!("layout.svg holds a script link (`javascript:alert(1)` on <{el}>): a layout is a drawing, with no script")), "{ns}, {place}: {got}");
        }
    }
    // What the page's reset (`all: initial`) leaves to inheritance: a custom property, however CSS
    // spells it (plainly, after another, after a comment, escaped, in capitals), at every place; and
    // `direction`, as an attribute or in a `style` however spelled, at every place but a text and its
    // spans (`DIRECTED`, the reference's list), where it loads (on a text bound as an object too).
    assert_eq!(named("outside a text and its spans (", ")"), DIRECTED);
    for style in ["--near: #30d158", "fill: red; --near: #30d158", "/* c */ --near : x", "\\2d\\2d near: x", "--NEAR: x", "font-family:'/*'; --near: x; font-weight:'*/'", "fill:url(/*); --near: x; stroke:url(*/)", "\\2d&#13;&#10;-near: x"] {
        for (place, el, ex) in places(&format!("style=\"{style}\"")) {
            let got = binding_refusal(&ex);
            assert!(got.ends_with(&format!("layout.svg holds the custom property `--near` (on <{el}>), which the page's own colours would read: write the drawing's paint by its properties")), "{style}, {place}: {got}");
        }
    }
    let directions: Vec<String> = ["direction=\"rtl\"", "style=\"direction: rtl\"", "style=\"fill: red; DIRECTION : rtl\"", "style=\"\\64 irection: rtl\"", "style=\"font-family:'/*'; direction: rtl; font-weight:'*/'\"", "style=\"fill:url(/*); direction: rtl; stroke:url(*/)\"", "style=\"\\64&#13;&#10;irection: rtl\""].into_iter().map(String::from).chain(VENDOR_PREFIXES.iter().map(|v| format!("style=\"{v}direction: rtl\""))).collect();
    for attr in &directions {
        for (place, el, ex) in places(attr) {
            let got = binding_refusal(&ex);
            assert!(got.ends_with(&format!("layout.svg holds `direction` (on <{el}>), which would reach what the page writes beside the drawing: Inkscape writes it on a text and its spans alone")), "{attr}, {place}: {got}");
        }
        let texts = with_svg(INFEED, &format!("{INFEED}<text {attr}>a<tspan {attr}>b</tspan><textPath href=\"#loop\" {attr}>c</textPath></text>"));
        assert!(outcome(&texts).is_ok(), "{attr} on a text and its spans: {:?}", outcome(&texts).err());
        let bound = with_svg(INFEED, &format!("<text id=\"infeed\" x=\"20\" y=\"96\" {attr}>a<tspan {attr}>b</tspan></text>"));
        assert!(outcome(&bound).is_ok(), "{attr} on a bound text: {:?}", outcome(&bound).err());
    }
    // A picture embedded in the drawing (Q23): an image whose `href`, plain or `xlink:`, is anything
    // but a `data:image/…` URI (another host, a scheme-relative or relative path, a file, data of
    // another kind) refused at every depth beside the object, naming the link; one embedded (in any
    // case, after spaces, a tab inside it read through as a browser reads a URL) and one with no
    // picture loading.
    const XLINK: &str = "xmlns:xlink=\"http://www.w3.org/1999/xlink\"";
    let linked = |href: &str| format!("layout.svg holds an <image> linking its picture (`{}`), which the page would load from where it points: embed it in Inkscape (on import, choose \"Embed\"; for a picture already linked, Extensions › Images › Embed Images)", href.trim());
    for href in ["http://other.example/plan.png", "https://other.example/plan.png", "//other.example/plan.png", "plan.png", "file:///C:/plan.png", "data:text/plain,plan"] {
        for attr in [format!("href=\"{href}\""), format!("{XLINK} xlink:href=\"{href}\""), format!("{XLINK} href=\"data:image/png;base64,AAAA\" xlink:href=\"{href}\"")] {
            for (open, close) in depths {
                let got = binding_refusal(&with_svg(INFEED, &format!("{INFEED}{open}<image {attr} width=\"4\" height=\"4\"/>{close}")));
                assert!(got.ends_with(&linked(href)), "{attr} {open}: {got}");
            }
        }
    }
    for attr in ["href=\"data:image/png;base64,AAAA\"", "href=\"DATA:IMAGE/PNG;base64,AAAA\"", "href=\"  data:image/svg+xml;utf8,x\"", "href=\"da&#9;ta:image/png;base64,AAAA\"", &format!("{XLINK} xlink:href=\"data:image/jpeg;base64,AAAA\""), ""] {
        let ex = with_svg(INFEED, &format!("{INFEED}<g><image {attr} width=\"4\" height=\"4\"/></g>"));
        assert!(outcome(&ex).is_ok(), "{attr}: {:?}", outcome(&ex).err());
    }
    // The root's own transform refused, however it is written: the page lays its own frame over the
    // root.
    for t in ["translate(10 0)", "rotate(90 200 110)", "scale(1)", "matrix(1 0 0 1 0 0)"] {
        let ex = with_svg(ROOT, &ROOT.replacen("<svg ", &format!("<svg transform=\"{t}\" "), 1));
        assert!(binding_refusal(&ex).ends_with("layout.svg writes a `transform` on its root <svg>: the page lays its own frame over the drawing's root, which may not move"), "{t}");
    }
    // How the root fits and clips its frame, the page's (`ROOT_FRAMED`, the reference's list): each
    // as an attribute on the root, and `overflow` in its `style` however CSS writes it and by every
    // longhand, refused naming it; each on an element inside loading (Inkscape writes an image's
    // `preserveAspectRatio` and a marker's `overflow`).
    assert_eq!(named("on the root the attributes ", " (the second"), ROOT_FRAMED);
    let framed = |what: &str| format!("layout.svg writes `{what}` on its root <svg>: the page fits the drawing into its frame and keeps it cut there");
    for (attr, value) in ROOT_FRAMED.iter().map(|a| (*a, if *a == "overflow" { "visible" } else { "xMidYMid slice" })) {
        let ex = with_svg(ROOT, &ROOT.replacen("<svg ", &format!("<svg {attr}=\"{value}\" "), 1));
        let got = binding_refusal(&ex);
        assert!(got.ends_with(&framed(attr)), "{attr}: {got}");
        let inside = with_svg(INFEED, &format!("{INFEED}<g {attr}=\"{value}\"><image {attr}=\"{value}\" width=\"4\" height=\"4\"/></g>"));
        assert!(outcome(&inside).is_ok(), "{attr} inside: {:?}", outcome(&inside).err());
    }
    for (style, shown) in [("overflow: visible", "overflow"), ("fill: red; OVERFLOW : visible", "overflow"), ("/* c */ overflow-x: visible", "overflow-x"), ("-webkit-overflow-y: visible", "overflow-y"), ("\\6f verflow: visible", "overflow")] {
        let ex = with_svg(ROOT, &ROOT.replacen("<svg ", &format!("<svg style=\"{style}\" "), 1));
        let got = binding_refusal(&ex);
        assert!(got.ends_with(&framed(shown)), "{style}: {got}");
    }
    let inside = with_svg(INFEED, &format!("{INFEED}<g style=\"overflow:visible\"><rect/></g>"));
    assert!(outcome(&inside).is_ok(), "an inner overflow: {:?}", outcome(&inside).err());
    assert_eq!(declared("fill: red; -WEBKIT-Transform : x; /* c */ \\74 ransition: y"), ["fill", "transform", "transition"]);
    assert_eq!(declared("trans/**/form: x; pointer /* c */-events: y; trans form: z; \\74 rans\\ form: w; opacity : 1"), ["trans form", "opacity"]);
    assert!(moves_the_page("transition-delay") && moves_the_page("offset-rotate") && !moves_the_page("transitions") && !moves_the_page("fill"));
    assert_eq!(declared("-moz-transform: x; -MS-Transition: y; -o-offset-path: z; -webkit-all: w"), ["transform", "transition", "offset-path", "all"]);
    assert!(moves_the_page("all") && moves_the_page("transform-origin-x") && moves_the_page("perspective-origin") && !moves_the_page("allx") && !moves_the_page("scaled"));
    // Every animation, anywhere: on an object's element and beside it, at every depth.
    for anim in ANIMATIONS {
        for (open, close) in depths {
            for svg in [format!("<rect id=\"infeed\">{open}<{anim} attributeName=\"class\" to=\"x\"/>{close}</rect>"), format!("{INFEED}{open}<{anim} href=\"#infeed\" attributeName=\"class\" to=\"x\"/>{close}")] {
                assert!(binding_refusal(&with_svg(INFEED, &svg)).ends_with(&format!("layout.svg holds a <{anim}> element: a layout is a still drawing, the page drawing its states and moving its markers itself")), "{svg}");
            }
        }
    }
}

/// The example with a keyed text series in its log and an object reading it.
fn with_modes() -> Example {
    let mut ex = example();
    ex.project.push_str(MODES_RULE);
    ex.binding = ex.binding.replacen("\n[[dashboard]]", "\n[[object]]\nid = \"mode\"\nlabel = \"Mode\"\nvalue = { source = \"sorter\", series = \"mode\" }\n\n[[dashboard]]", 1);
    ex
}

#[test]
fn the_refusals_of_a_kind_of_series_a_panel_and_a_number_name_their_place() {
    let cases: Vec<Refusal<'_>> = vec![
        (Box::new(|b| b.replace("value = { source = \"plc\", series = \"p1\" }", "value = { source = \"sorter\", series = \"mode\" }")), "object `parcel-1`: a marker needs a numeric series, and `mode` is text"),
        (Box::new(|b| format!("{b}\n[[dashboard.panel]]\nkind = \"bars\"\nobject = \"mode\"\n")), "dashboard `Overview`, panel[8] (bars): `mode` reads `mode`, which is text, and the panel charts numbers"),
        (Box::new(|b| format!("{b}\n[[dashboard.panel]]\nkind = \"cells\"\ntable = \"nothere\"\nkey = \"outlet\"\nvalue = \"travel\"\nspread = 5\n")), "dashboard `Overview`, panel[8] (cells): `nothere` is no table of the project"),
        (Box::new(|b| format!("{b}\n[[dashboard.panel]]\nkind = \"value\"\n")), "dashboard `Overview`, panel[8] (value): missing field `object`"),
        (Box::new(|b| b.replacen("show = \"level\"", "show = \"level\"\nrange = [0, inf]", 1)), "object `outlet-1`: the range's high is not a finite number"),
        (Box::new(|b| format!("{b}\n[[dashboard.panel]]\nkind = \"bars\"\nobject = \"outlet-1\"\ntarget = nan\n")), "dashboard `Overview`, panel[8] (bars): `target` is not a finite number"),
        (Box::new(|b| b.replacen("{ equals = 0, state = \"warn\", word = \"stopped\" }", "{ equals = nan, state = \"warn\", word = \"stopped\" }", 1)), "object `infeed`, states[0]: `equals` is not a finite number"),
        // A key of a text series: portal frames numbers alone and keeps no text per key, so it
        // would never light up; for an object's value and for a rule alike.
        (Box::new(|b| b.replace("value = { source = \"sorter\", series = \"mode\" }", "value = { source = \"sorter\", series = \"mode\", key = \"A1\" }")), "object `mode`, value: a `key` reads one key of a numeric series, and `mode` is text"),
        (Box::new(|b| b.replacen("{ equals = 0, state = \"warn\", word = \"stopped\" }", "{ equals = \"jam\", source = \"sorter\", series = \"mode\", key = \"A1\", state = \"warn\", word = \"stopped\" }", 1)), "object `infeed`, states[0]: a `key` reads one key of a numeric series, and `mode` is text"),
        // A timeline replays an object's own series alone: an object whose rule reads another
        // series is refused on one (Q24).
        (Box::new(|b| format!("{}\n[[dashboard.panel]]\nkind = \"timeline\"\nobjects = [\"speed\"]\n", b.replace("{ below = 0.5, state = \"warn\", word = \"slow\" }", "{ below = 0.5, series = \"fill1\", state = \"warn\", word = \"slow\" }"))), "dashboard `Overview`, panel[8] (timeline): `speed` has a rule over another series (`fill1` of `plc`), which a timeline does not replay"),
    ];
    for (f, expected) in cases {
        let mut ex = with_modes();
        let changed = f(&ex.binding);
        assert_ne!(changed, ex.binding, "the change applies: {expected}");
        ex.binding = changed;
        assert_eq!(binding_refusal(&ex), expected);
    }
}

#[test]
fn every_key_reads_back_as_written_and_every_default_fills() {
    let mut ex = with_modes();
    ex.binding = KEYS.to_string();
    let dir = tempfile::tempdir().unwrap();
    let cfg = load(dir.path(), &ex).unwrap();
    let b = &cfg.sessions[0].binding;
    use veredas_supervisao::binding::{Column, Rule, SeriesBind};
    let bind = |source: &str, series: &str, key: Option<&str>| SeriesBind { source: source.into(), series: series.into(), key: key.map(String::from) };
    // An object: its key, its range, how it shows, its label defaulting to its id; its rules each
    // compared as written, a word defaulting to its state's name.
    let a = b.object("a").unwrap();
    assert_eq!((a.label.as_str(), &a.value, a.range, a.show), ("a", &bind("plc", "fill1", Some("A1")), (10.0, 20.0), Show::Value));
    // A rule naming another series alone takes the object's source and key for the rest.
    assert_eq!(a.rules, vec![
        Rule { compare: Compare::Above(5.0), class: StateClass::Warn, word: "warn".into(), series: None, ty: None },
        Rule { compare: Compare::AtMost(1.0), class: StateClass::Alarm, word: "low".into(), series: None, ty: None },
        Rule { compare: Compare::AtLeast(1.0), class: StateClass::Alarm, word: "alarm".into(), series: Some(bind("plc", "fill2", Some("A1"))), ty: Some(SeriesType::Float) },
        // One writing its own key keeps it.
        Rule { compare: Compare::AtLeast(2.0), class: StateClass::Warn, word: "warn".into(), series: Some(bind("plc", "fill2", Some("B2"))), ty: Some(SeriesType::Float) },
    ]);
    // A number compared by `equals` as written, a fraction too; the fourth state read.
    let c = b.object("c").unwrap();
    assert_eq!(c.rules, vec![
        Rule { compare: Compare::Equals(Comparand::Num(0.5)), class: StateClass::Warn, word: "warn".into(), series: None, ty: None },
        Rule { compare: Compare::AtMost(0.0), class: StateClass::Disabled, word: "disabled".into(), series: None, ty: None },
    ]);
    // Rules over another series: an int one, and a text one compared exactly as written.
    let o = b.object("b").unwrap();
    assert_eq!(o.label, "Bee");
    assert_eq!(o.rules, vec![
        Rule { compare: Compare::Equals(Comparand::Num(2.0)), class: StateClass::Alarm, word: "fault".into(), series: Some(bind("plc", "infeed", None)), ty: Some(SeriesType::Int) },
        Rule { compare: Compare::Equals(Comparand::Text("Jam".into())), class: StateClass::Near, word: "jam".into(), series: Some(bind("sorter", "mode", None)), ty: Some(SeriesType::Text) },
    ]);
    // A dashboard's columns default to 4; every panel's keys as written, its defaults filled.
    let d = &b.dashboards[0];
    assert_eq!(d.columns, 4);
    let kinds: Vec<&PanelKind> = d.panels.iter().map(|p| &p.kind).collect();
    assert_eq!(d.panels[0].title, "Ay");
    assert_eq!(kinds[0], &PanelKind::Value { object: 0, minutes: 30, target: None });
    assert_eq!(kinds[1], &PanelKind::Trend { object: 0, minutes: 60, limit: Some(Limit::Above(3.0)) });
    assert_eq!(kinds[2], &PanelKind::Bars { object: 0, minutes: 60, bucket_minutes: 5, aggregate: Aggregate::Sum, target: None });
    assert_eq!(kinds[3], &PanelKind::Timeline { objects: vec![2], minutes: 60 });
    assert_eq!(kinds[4], &PanelKind::Table {
        table: "outlets".into(),
        columns: vec![Column { name: "outlet".into(), label: "Outlet".into(), bar: false, decimals: None, rules: vec![Rule { compare: Compare::Above(2.0), class: StateClass::Warn, word: "far".into(), series: None, ty: None }] }],
        sort: None,
        limit: 10,
    });
    // A levels panel without ticks, a cells panel leaving its windows to their defaults, a sort
    // leaving `descending` to its: none, 60 and 5 minutes, false; the titles as written, or "Levels".
    assert_eq!(kinds[5], &PanelKind::Levels { objects: vec![0], ticks: vec![] });
    assert_eq!(kinds[6], &PanelKind::Cells { table: "sorts".into(), key: "outlet".into(), value: "travel".into(), minutes: 60, bucket_minutes: 5, spread: 5.0 });
    assert!(matches!(kinds[7], PanelKind::Table { sort, limit: 50, .. } if sort == &Some(("outlet".to_string(), false))), "{:?}", kinds[7]);
    // Windows written other than their defaults, read as written.
    assert_eq!(kinds[8], &PanelKind::Value { object: 0, minutes: 15, target: None });
    assert!(matches!(kinds[9], PanelKind::Bars { minutes: 120, bucket_minutes: 10, .. }), "{:?}", kinds[9]);
    assert_eq!(kinds[10], &PanelKind::Timeline { objects: vec![2], minutes: 120 });
    assert_eq!(kinds[11], &PanelKind::Cells { table: "sorts".into(), key: "outlet".into(), value: "travel".into(), minutes: 90, bucket_minutes: 15, spread: 5.0 });
    // A trend's window as written; a grid over a text series as over a number (only trend, bars,
    // timeline and levels chart numbers); a table's limit at its lowest.
    assert_eq!(kinds[12], &PanelKind::Trend { object: 0, minutes: 45, limit: None });
    assert_eq!(kinds[13], &PanelKind::Timeline { objects: vec![2], minutes: 60 });
    assert_eq!((kinds[14], kinds[15]), (&PanelKind::Grid { objects: vec![0, 3] }, &PanelKind::Grid { objects: vec![3] }));
    assert_eq!(kinds[16], &PanelKind::Levels { objects: vec![0], ticks: vec![] });
    assert!(matches!(kinds[17], PanelKind::Table { table, columns, sort: None, limit: 1 } if table == "outlets" && columns.is_empty()), "{:?}", kinds[17]);
    let titles: Vec<&str> = d.panels.iter().map(|p| p.title.as_str()).collect();
    assert_eq!(titles, ["Ay", "Tee", "Sums", "State over time", "outlets", "Levels", "Cee", "outlets", "a", "a", "State over time", "sorts", "a", "Tl", "States", "Gee", "Lv", "Tab"]);
    // A span written on a panel of every kind, the rest at 1.
    let spans: Vec<u32> = d.panels.iter().map(|p| p.span).collect();
    assert_eq!(spans, [2, 2, 2, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 2, 1, 2, 2, 2]);
    // A dashboard of one column, its panel spanning it.
    let one = &b.dashboards[1];
    assert_eq!((one.name.as_str(), one.columns, one.panels.len(), one.panels[0].span), ("One", 1, 1, 1));
    // Every aggregate word, its kind.
    for (word, agg) in [("mean", Aggregate::Mean), ("sum", Aggregate::Sum), ("count", Aggregate::Count), ("min", Aggregate::Min), ("max", Aggregate::Max), ("last", Aggregate::Last)] {
        let mut e = with_modes();
        e.binding = KEYS.replace("aggregate = \"sum\"", &format!("aggregate = \"{word}\""));
        let dir = tempfile::tempdir().unwrap();
        let cfg = load(dir.path(), &e).unwrap();
        assert!(matches!(&cfg.sessions[0].binding.dashboards[0].panels[2].kind, PanelKind::Bars { aggregate, .. } if *aggregate == agg), "{word}");
    }
}

/// A binding writing the keys the worked example leaves to their defaults, and the defaults it
/// writes left out.
const KEYS: &str = r#"format = "veredas-binding"
version = 1
title = "Keys"

[[object]]
id = "a"
value = { source = "plc", series = "fill1", key = "A1" }
range = [10, 20]
show = "value"
states = [ { above = 5, state = "warn" }, { at_most = 1, state = "alarm", word = "low" }, { at_least = 1, series = "fill2", state = "alarm" }, { at_least = 2, series = "fill2", key = "B2", state = "warn" } ]

[[object]]
id = "b"
label = "Bee"
value = { source = "plc", series = "speed" }
states = [ { equals = 2, series = "infeed", state = "alarm", word = "fault" }, { equals = "Jam", source = "sorter", series = "mode", state = "near", word = "jam" } ]

[[object]]
id = "c"
value = { source = "plc", series = "fill3" }
states = [ { equals = 0.5, state = "warn" }, { at_most = 0, state = "disabled" } ]

[[object]]
id = "m"
value = { source = "sorter", series = "mode" }

[[dashboard]]
name = "Keys"

[[dashboard.panel]]
kind = "value"
object = "a"
title = "Ay"
span = 2

[[dashboard.panel]]
kind = "trend"
object = "a"
limit = { above = 3 }
title = "Tee"
span = 2

[[dashboard.panel]]
kind = "bars"
object = "a"
aggregate = "sum"
title = "Sums"
span = 2

[[dashboard.panel]]
kind = "timeline"
objects = ["c"]

[[dashboard.panel]]
kind = "table"
table = "outlets"
limit = 10
columns = [ { name = "outlet", label = "Outlet", states = [ { above = 2, state = "warn", word = "far" } ] } ]

[[dashboard.panel]]
kind = "levels"
objects = ["a"]

[[dashboard.panel]]
kind = "cells"
table = "sorts"
key = "outlet"
value = "travel"
spread = 5
title = "Cee"
span = 2

[[dashboard.panel]]
kind = "table"
table = "outlets"
sort = { column = "outlet" }

[[dashboard.panel]]
kind = "value"
object = "a"
minutes = 15

[[dashboard.panel]]
kind = "bars"
object = "a"
minutes = 120
bucket_minutes = 10

[[dashboard.panel]]
kind = "timeline"
objects = ["c"]
minutes = 120

[[dashboard.panel]]
kind = "cells"
table = "sorts"
key = "outlet"
value = "travel"
spread = 5
minutes = 90
bucket_minutes = 15

[[dashboard.panel]]
kind = "trend"
object = "a"
minutes = 45

[[dashboard.panel]]
kind = "timeline"
objects = ["c"]
title = "Tl"
span = 2

[[dashboard.panel]]
kind = "grid"
objects = ["a", "m"]

[[dashboard.panel]]
kind = "grid"
objects = ["m"]
title = "Gee"
span = 2

[[dashboard.panel]]
kind = "levels"
objects = ["a"]
title = "Lv"
span = 2

[[dashboard.panel]]
kind = "table"
table = "outlets"
title = "Tab"
span = 2
limit = 1

[[dashboard]]
name = "One"
columns = 1

[[dashboard.panel]]
kind = "value"
object = "a"
span = 1
"#;

/// A keyed text series for the example's log: a mode per item.
const MODES_RULE: &str = r#"
[[rule]]
name = "modes"
pattern = 'MODE (?P<mode>\w+) at (?P<item>\w+)'
scope = "sorter"
key = "item"
"#;

// ---- the classes the reference and the reader own (C-048, the seventh refute round) ----

/// The outcome of loading a binding: `Ok` or the reason it was refused for.
fn outcome(ex: &Example) -> Result<veredas_supervisao::binding::Binding, String> {
    let dir = tempfile::tempdir().unwrap();
    match load(dir.path(), ex) {
        Ok(cfg) => Ok(cfg.sessions[0].binding.clone()),
        Err(ConfigError::Binding { reason, .. }) => Err(reason),
        Err(other) => Err(other.to_string()),
    }
}

/// A default as the reference writes it in its parenthesis: a backticked literal whole, else the
/// words up to the first `:` or `,`.
fn default_of(d: &str) -> String {
    let d = d.trim();
    if let Some(rest) = d.strip_prefix('`') {
        return format!("`{}`", &rest[..rest.find('`').unwrap_or(rest.len())]);
    }
    d.split([':', ',', ';']).next().unwrap().trim().to_string()
}

/// Every `` `key` (default) `` a text names, the parenthesis read to its matching close; a key
/// "required" (or "one, required", "required for ...") has none.
fn defaults_in(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let b = text.as_bytes();
    let mut i = 0;
    while let Some(at) = text[i..].find("` (") {
        let close_tick = i + at;
        let open_tick = text[..close_tick].rfind('`').unwrap();
        let key = &text[open_tick + 1..close_tick];
        let start = close_tick + 3;
        let (mut depth, mut j) = (1, start);
        while j < b.len() && depth > 0 {
            match b[j] {
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
            j += 1;
        }
        let inner = &text[start..j.saturating_sub(1)];
        if key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !key.is_empty() {
            let d = default_of(inner);
            if !d.starts_with("required") && !d.starts_with("one") {
                out.push((key.to_string(), d));
            }
        }
        i = close_tick + 1;
    }
    out
}

/// Every default the reference states, as `(scope, key, default)`: each table's list (an object's
/// bound series as `value`), the keys every panel has, and each panel kind's.
fn reference_defaults() -> std::collections::BTreeSet<(String, String, String)> {
    let doc = common::doc("binding-schema.md");
    let mut out = std::collections::BTreeSet::new();
    for (from, to, scope) in [("**The top level.**", "**An object**", "top"), ("**An object**", "**A state rule**", "object"), ("**A state rule**", "**An action**", "rule"), ("**An action**", "**A dashboard**", "action"), ("**A dashboard**", "**A panel**", "dashboard")] {
        for line in section(&doc, from, to).lines() {
            let nested = line.starts_with("  - ");
            let Some(rest) = line.trim_start().strip_prefix("- ") else { continue };
            let Some(open) = rest.find(" (") else { continue };
            let close = open + rest[open..].find(')').unwrap_or(rest.len() - open);
            let d = default_of(&rest[open + 2..close]);
            if d.starts_with("required") || d.starts_with("one") {
                continue;
            }
            for k in rest[..open].split(',') {
                if let Some(k) = k.trim().strip_prefix('`').and_then(|k| k.strip_suffix('`')) {
                    out.insert((if nested { "value" } else { scope }.to_string(), k.to_string(), d.clone()));
                }
            }
        }
    }
    let panels = section(&doc, "**A panel**", "## Refusals");
    let first = panels.find("\n- `").unwrap();
    for (k, d) in defaults_in(&panels[..first].split_whitespace().collect::<Vec<_>>().join(" ")) {
        out.insert(("panel".to_string(), k, d));
    }
    let lines: Vec<&str> = panels[first + 1..].lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let Some(kind) = lines[i].strip_prefix("- `").and_then(|r| r.split('`').next()) else {
            i += 1;
            continue;
        };
        let mut text = lines[i].to_string();
        i += 1;
        while i < lines.len() && lines[i].starts_with("  ") {
            text.push(' ');
            text.push_str(lines[i].trim());
            i += 1;
        }
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        for (k, d) in defaults_in(&text) {
            out.insert((format!("panel {kind}"), k, d));
        }
    }
    out
}

/// The kinds a panel can be, from the reader's own refusal of a kind it does not know.
fn reader_kinds() -> Vec<String> {
    let err = binding_refusal(&with_binding(|b| b.replacen("kind = \"value\"", "kind = \"nope\"", 1)));
    let at = err.find("is none of ").unwrap_or_else(|| panic!("{err}"));
    err[at..].split('`').skip(1).step_by(2).map(String::from).collect()
}

/// A binding with every table and panel kind written with its required keys alone.
const DEFAULTS: &str = r#"format = "veredas-binding"
version = 1

[[object]]
id = "o"
value = { source = "plc", series = "fill1" }

[[object]]
id = "r"
value = { source = "plc", series = "fill2" }
states = [ { above = 1, state = "warn" } ]

[[dashboard]]
name = "D"

[[dashboard.panel]]
kind = "value"
object = "o"

[[dashboard.panel]]
kind = "trend"
object = "o"

[[dashboard.panel]]
kind = "bars"
object = "o"

[[dashboard.panel]]
kind = "timeline"
objects = ["o"]

[[dashboard.panel]]
kind = "grid"
objects = ["o"]

[[dashboard.panel]]
kind = "levels"
objects = ["o"]

[[dashboard.panel]]
kind = "table"
table = "outlets"

[[dashboard.panel]]
kind = "cells"
table = "sorts"
key = "outlet"
value = "travel"
spread = 5

[[dashboard]]
name = "Empty"
"#;

#[test]
fn every_default_the_reference_states_is_the_reader_s() {
    // The reference's own list of defaults, every one of them checked here: a default added to the
    // reference fails until it is.
    let stated = reference_defaults();
    let mut ex = with_modes();
    ex.binding = DEFAULTS.to_string();
    let b = outcome(&ex).unwrap();
    let mut bare = example();
    bare.binding = "format = \"veredas-binding\"\nversion = 1\n".to_string();
    let none = outcome(&bare).unwrap();
    let o = b.object("o").unwrap();
    let r = b.object("r").unwrap();
    let d = &b.dashboards[0];
    let kind = |i: usize| &d.panels[i].kind;
    let s = |v: &dyn std::fmt::Debug| format!("{v:?}");
    let checks: Vec<((&str, &str, &str), String, String)> = vec![
        // Read from the binding of two objects, so a default naming every object or none differs.
        (("top", "title", "the project's name"), b.title.clone(), "the loop".into()),
        (("top", "layout", "none"), s(&b.layout.is_none()), "true".into()),
        (("top", "headline", "none"), s(&b.headline), "[]".into()),
        (("top", "object", "none"), s(&none.objects.len()), "0".into()),
        (("top", "dashboard", "none"), s(&none.dashboards.len()), "0".into()),
        (("object", "label", "`id`"), o.label.clone(), o.id.clone()),
        (("object", "unit", "`\"\"`"), o.unit.clone(), String::new()),
        (("object", "decimals", "none"), s(&o.decimals), "None".into()),
        (("object", "show", "`\"state\"`"), o.show.name().into(), "state".into()),
        (("object", "range", "`[0, 100]`"), s(&o.range), "(0.0, 100.0)".into()),
        (("object", "states", "none"), s(&o.rules.len()), "0".into()),
        (("object", "normal", "`\"ok\"`"), o.normal.clone(), "ok".into()),
        (("object", "stale_after_ms", "none"), s(&o.stale_after_ms), "None".into()),
        (("object", "actions", "none"), s(&o.actions.len()), "0".into()),
        (("value", "key", "none"), s(&o.value.key), "None".into()),
        (("rule", "word", "the state's name"), r.rules[0].word.clone(), "warn".into()),
        (("rule", "source", "the object's"), s(&r.rules[0].series), "None".into()),
        (("rule", "series", "the object's"), s(&r.rules[0].series), "None".into()),
        (("rule", "key", "the object's"), s(&r.rules[0].series), "None".into()),
        (("dashboard", "columns", "`4`"), s(&d.columns), "4".into()),
        (("dashboard", "panel", "none"), s(&b.dashboards[1].panels.len()), "0".into()),
        (("panel", "title", "the object's label for a panel of one object"), d.panels[0].title.clone(), o.label.clone()),
        (("panel", "span", "`1`"), s(&d.panels.iter().map(|p| p.span).collect::<Vec<_>>()), s(&vec![1u32; 8])),
        (("panel value", "minutes", "`30`"), s(kind(0)), s(&PanelKind::Value { object: 0, minutes: 30, target: None })),
        (("panel value", "target", "none"), s(kind(0)), s(&PanelKind::Value { object: 0, minutes: 30, target: None })),
        (("panel trend", "minutes", "`60`"), s(kind(1)), s(&PanelKind::Trend { object: 0, minutes: 60, limit: None })),
        (("panel trend", "limit", "none"), s(kind(1)), s(&PanelKind::Trend { object: 0, minutes: 60, limit: None })),
        (("panel bars", "minutes", "`60`"), s(kind(2)), s(&PanelKind::Bars { object: 0, minutes: 60, bucket_minutes: 5, aggregate: Aggregate::Mean, target: None })),
        (("panel bars", "bucket_minutes", "`5`"), s(kind(2)), s(&PanelKind::Bars { object: 0, minutes: 60, bucket_minutes: 5, aggregate: Aggregate::Mean, target: None })),
        (("panel bars", "aggregate", "`\"mean\"`"), s(kind(2)), s(&PanelKind::Bars { object: 0, minutes: 60, bucket_minutes: 5, aggregate: Aggregate::Mean, target: None })),
        (("panel bars", "target", "none"), s(kind(2)), s(&PanelKind::Bars { object: 0, minutes: 60, bucket_minutes: 5, aggregate: Aggregate::Mean, target: None })),
        (("panel timeline", "minutes", "`60`"), s(kind(3)), s(&PanelKind::Timeline { objects: vec![0], minutes: 60 })),
        (("panel levels", "ticks", "none"), s(kind(5)), s(&PanelKind::Levels { objects: vec![0], ticks: vec![] })),
        (("panel table", "columns", "none"), s(kind(6)), s(&PanelKind::Table { table: "outlets".into(), columns: vec![], sort: None, limit: 50 })),
        (("panel table", "sort", "none"), s(kind(6)), s(&PanelKind::Table { table: "outlets".into(), columns: vec![], sort: None, limit: 50 })),
        (("panel table", "limit", "`50`"), s(kind(6)), s(&PanelKind::Table { table: "outlets".into(), columns: vec![], sort: None, limit: 50 })),
        (("panel cells", "minutes", "`60`"), s(kind(7)), s(&PanelKind::Cells { table: "sorts".into(), key: "outlet".into(), value: "travel".into(), minutes: 60, bucket_minutes: 5, spread: 5.0 })),
        (("panel cells", "bucket_minutes", "`5`"), s(kind(7)), s(&PanelKind::Cells { table: "sorts".into(), key: "outlet".into(), value: "travel".into(), minutes: 60, bucket_minutes: 5, spread: 5.0 })),
    ];
    let checked: std::collections::BTreeSet<(String, String, String)> = checks.iter().map(|((a, b, c), _, _)| (a.to_string(), b.to_string(), c.to_string())).collect();
    assert_eq!(checked, stated, "every default the reference states, checked here and nothing else");
    for ((scope, key, default), got, want) in &checks {
        assert_eq!(got, want, "{scope} `{key}` ({default})");
    }
    // A sort written without `descending` reads it false (its default stated in prose).
    assert!(binding_kinds_sort_default());
}

fn binding_kinds_sort_default() -> bool {
    let mut ex = with_modes();
    ex.binding = KEYS.to_string();
    let b = outcome(&ex).unwrap();
    matches!(&b.dashboards[0].panels[7].kind, PanelKind::Table { sort: Some((c, false)), .. } if c == "outlet")
}

/// The binding's ways of showing, from the crate's own enum: a way added there stops this match
/// compiling until it is listed.
fn every_show() -> Vec<Show> {
    let all = [Show::State, Show::Level, Show::Value, Show::Move];
    for s in all {
        match s {
            Show::State | Show::Level | Show::Value | Show::Move => {}
        }
    }
    all.to_vec()
}

/// The series types portal knows, from core's own enum, each with a series of that type the
/// example's project carries (the time series a rule added here).
fn every_series_type() -> Vec<(SeriesType, &'static str, &'static str)> {
    let all = [SeriesType::Int, SeriesType::Float, SeriesType::Text, SeriesType::Time];
    all.iter()
        .map(|t| match t {
            SeriesType::Int => (*t, "plc", "infeed"),
            SeriesType::Float => (*t, "plc", "fill1"),
            SeriesType::Text => (*t, "sorter", "mode"),
            SeriesType::Time => (*t, "sorter", "when"),
        })
        .collect()
}

/// A keyed time series for the example's log: a time per item.
const WHENS_RULE: &str = "\n[[rule]]\nname = \"whens\"\npattern = 'WHEN (?P<when>\\S+) at (?P<item>\\w+)'\nscope = \"sorter\"\nkey = \"item\"\ntypes = { when = \"time\" }\n";

#[test]
fn every_way_of_showing_every_kind_of_series_and_every_marker_element_as_the_reader_owns_them() {
    // Every way of showing, written: each read as written on an object of the worked example.
    for show in every_show() {
        let id = match show {
            Show::State => "infeed",
            Show::Level => "outlet-1",
            Show::Value => "speed",
            Show::Move => "parcel-1",
        };
        let ex = with_binding(|b| {
            let at = b.find(&format!("id = \"{id}\"\n")).unwrap();
            let end = b[at..].find("\n[[").map(|e| at + e).unwrap_or(b.len());
            let block: String = b[at..end].lines().filter(|l| !l.starts_with("show = ")).map(|l| format!("{l}\n")).collect();
            format!("{}{}show = \"{}\"\n{}", &b[..at], block, show.name(), &b[end + 1..])
        });
        let b = outcome(&ex).unwrap_or_else(|e| panic!("show = \"{}\": {e}", show.name()));
        assert_eq!(b.object(id).unwrap().show, show, "{id}");
    }
    // Every series type at every place that charts or places a number: each numeric type loads,
    // each other refused, naming the series and its type.
    let probe = |src: &str, ser: &str, extra: &str| format!("\n[[object]]\nid = \"probe\"\nvalue = {{ source = \"{src}\", series = \"{ser}\"{extra} }}\n");
    type Place = (&'static str, fn(&str, &str, &dyn Fn(&str, &str, &str) -> String) -> (String, String));
    let places: Vec<Place> = vec![
        ("a level", |s, x, p| (format!("{}show = \"level\"\n", p(s, x, "")), String::new())),
        ("a marker", |s, x, p| (format!("{}show = \"move\"\npath = \"loop\"\n", p(s, x, "")), String::new())),
        ("a key", |s, x, p| (p(s, x, ", key = \"A1\""), String::new())),
        ("a trend", |s, x, p| (p(s, x, ""), "\n[[dashboard.panel]]\nkind = \"trend\"\nobject = \"probe\"\n".into())),
        ("bars", |s, x, p| (p(s, x, ""), "\n[[dashboard.panel]]\nkind = \"bars\"\nobject = \"probe\"\n".into())),
        ("a timeline", |s, x, p| (p(s, x, ""), "\n[[dashboard.panel]]\nkind = \"timeline\"\nobjects = [\"probe\"]\n".into())),
        ("levels", |s, x, p| (p(s, x, ""), "\n[[dashboard.panel]]\nkind = \"levels\"\nobjects = [\"probe\"]\n".into())),
    ];
    for (ty, src, ser) in every_series_type() {
        for (place, make) in &places {
            let mut ex = with_modes();
            ex.project.push_str(WHENS_RULE);
            let (object, panel) = make(src, ser, &probe);
            ex.binding = format!("{}{panel}", ex.binding.replacen("\n[[dashboard]]", &format!("{object}\n[[dashboard]]"), 1));
            let got = outcome(&ex);
            match ty {
                SeriesType::Int | SeriesType::Float => assert!(got.is_ok(), "{ty} at {place}: {got:?}"),
                SeriesType::Text | SeriesType::Time => {
                    let err = got.err().unwrap_or_else(|| panic!("{ty} at {place} loaded"));
                    assert!(err.contains(&format!("`{ser}`")) && err.contains(&ty.to_string()), "{ty} at {place}: {err}");
                }
            }
        }
    }
    // A cells panel's value: a column of a number type loads, a text or a time column is refused.
    for (column, numeric) in [("outlet", true), ("travel", true), ("source", false), ("ts", false)] {
        let ex = if column == "travel" { example() } else { with_binding(|b| b.replacen("value = \"travel\"", &format!("value = \"{column}\""), 1)) };
        assert_eq!(outcome(&ex).is_ok(), numeric, "cells over `{column}`: {:?}", outcome(&ex).err());
    }
    // Every element a marker can follow, from the reader's own list: a marker on each loads.
    for el in veredas_supervisao::svg::FOLLOWABLE {
        let shape = match el {
            "path" => "<path id=\"loop\" d=\"M 80 40 H 320\"/>",
            "line" => "<line id=\"loop\" x1=\"80\" y1=\"40\" x2=\"320\" y2=\"40\"/>",
            "polyline" => "<polyline id=\"loop\" points=\"80,40 320,40 320,180\"/>",
            "polygon" => "<polygon id=\"loop\" points=\"80,40 320,40 320,180\"/>",
            "rect" => "<rect id=\"loop\" x=\"80\" y=\"40\" width=\"240\" height=\"140\"/>",
            "circle" => "<circle id=\"loop\" cx=\"200\" cy=\"110\" r=\"70\"/>",
            "ellipse" => "<ellipse id=\"loop\" cx=\"200\" cy=\"110\" rx=\"120\" ry=\"70\"/>",
            other => panic!("an element the reader follows that this test cannot draw: {other}"),
        };
        let mut ex = example();
        let at = ex.svg.find("<path id=\"loop\"").unwrap();
        let end = at + ex.svg[at..].find("/>").unwrap() + 2;
        ex.svg = format!("{}{shape}{}", &ex.svg[..at], &ex.svg[end..]);
        assert!(outcome(&ex).is_ok(), "a marker following a `{el}`: {:?}", outcome(&ex).err());
    }
}

#[test]
fn every_range_is_held_at_both_ends_and_every_refusal_on_every_key_it_covers() {
    // The ranges: every integer default the reference states (and the places and the freshness
    // bound, stated in prose) loaded at its lowest and highest accepted value, refused just outside.
    type Edit = Box<dyn Fn(&str, &str) -> String>;
    let set = |from: &'static str, to: &'static str| -> Edit { Box::new(move |b: &str, v: &str| b.replacen(from, &to.replace("{v}", v), 1)) };
    /// A bound's place (table, key), the edit that sets it, the values read and those refused.
    type Row<'a> = ((&'a str, &'a str), Edit, Vec<&'a str>, Vec<&'a str>);
    let rows: Vec<Row<'_>> = vec![
        (("dashboard", "columns"), Box::new(|b: &str, v: &str| b.replacen("columns = 4", &format!("columns = {v}"), 1).replacen("span = 2", "span = 1", 1)), vec!["1", "12"], vec!["0", "13"]),
        (("panel", "span"), set("limit = { below = 98.0 }\nspan = 2", "limit = { below = 98.0 }\nspan = {v}"), vec!["1", "4"], vec!["0", "5"]),
        (("panel value", "minutes"), set("kind = \"value\"\nobject = \"read-rate\"", "kind = \"value\"\nobject = \"read-rate\"\nminutes = {v}"), vec!["1"], vec!["0"]),
        (("panel trend", "minutes"), set("object = \"read-rate\"\nminutes = 60", "object = \"read-rate\"\nminutes = {v}"), vec!["1"], vec!["0"]),
        (("panel bars", "minutes"), set("object = \"speed\"\nminutes = 60", "object = \"speed\"\nminutes = {v}"), vec!["1"], vec!["0"]),
        (("panel bars", "bucket_minutes"), set("bucket_minutes = 5\naggregate", "bucket_minutes = {v}\naggregate"), vec!["1"], vec!["0"]),
        (("panel timeline", "minutes"), set("objects = [\"infeed\"]\nminutes = 60", "objects = [\"infeed\"]\nminutes = {v}"), vec!["1"], vec!["0"]),
        (("panel table", "limit"), set("sort = { column = \"sorted\", descending = true }", "sort = { column = \"sorted\", descending = true }\nlimit = {v}"), vec!["1", "1000"], vec!["0", "1001"]),
        (("panel cells", "minutes"), set("minutes = 60\nspread = 10.0", "minutes = {v}\nspread = 10.0"), vec!["1"], vec!["0"]),
        (("panel cells", "bucket_minutes"), set("spread = 10.0", "spread = 10.0\nbucket_minutes = {v}"), vec!["1"], vec!["0"]),
        (("object", "decimals"), set("decimals = 1", "decimals = {v}"), vec!["0", "6"], vec!["7"]),
        (("column", "decimals"), set("{ name = \"travel\", decimals = 1 }", "{ name = \"travel\", decimals = {v} }"), vec!["0", "6"], vec!["7"]),
        (("object", "stale_after_ms"), set("stale_after_ms = 30000", "stale_after_ms = {v}"), vec!["1"], vec!["0"]),
    ];
    // Every integer default the reference states has its row.
    let ranged: std::collections::BTreeSet<(String, String)> = rows.iter().map(|((s, k), ..)| (s.to_string(), k.to_string())).collect();
    for (scope, key, d) in reference_defaults() {
        if d.trim_matches('`').parse::<u64>().is_ok() {
            assert!(ranged.contains(&(scope.clone(), key.clone())), "the range of {scope} `{key}` (default {d}) is held nowhere");
        }
    }
    // Each accepted value read back from what was read: the panel, column or object the edit
    // writes in, its field by the key's own name (as read: `span: 4`, `decimals: Some(6)`).
    let example_binding = example().binding;
    let owner_of = |written: &str| {
        let at = example_binding.find(written).unwrap_or_else(|| panic!("{written}"));
        let id_at = example_binding[..at].rfind("\nid = \"").unwrap() + 7;
        example_binding[id_at..].split('"').next().unwrap().to_string()
    };
    let (decimals_of, stale_of) = (owner_of("decimals = 1"), owner_of("stale_after_ms = 30000"));
    let read_back = |scope: &str, key: &str, b: &veredas_supervisao::binding::Binding| -> String {
        let d = &b.dashboards[0];
        match scope {
            "dashboard" => format!("{:?}", d.columns),
            "panel" => format!("{:?}", d.panels[1]),
            "panel value" => format!("{:?}", d.panels[0].kind),
            "panel trend" => format!("{:?}", d.panels[1].kind),
            "panel bars" => format!("{:?}", d.panels[2].kind),
            "panel timeline" => format!("{:?}", d.panels[3].kind),
            "panel table" => format!("{:?}", d.panels[6].kind),
            "panel cells" => format!("{:?}", d.panels[7].kind),
            "column" => match &d.panels[6].kind {
                PanelKind::Table { columns, .. } => format!("{:?}", columns.iter().find(|c| c.name == "travel").unwrap()),
                other => panic!("{other:?}"),
            },
            "object" if key == "decimals" => format!("{:?}", b.object(&decimals_of).unwrap()),
            "object" => format!("{:?}", b.object(&stale_of).unwrap()),
            other => panic!("a scope this reading does not know: {other} `{key}`"),
        }
    };
    let holds = |text: &str, key: &str, v: &str| {
        [format!("{key}: {v}"), format!("{key}: Some({v})")].iter().any(|w| text.match_indices(w.as_str()).any(|(i, _)| !text[i + w.len()..].starts_with(|c: char| c.is_ascii_digit())))
    };
    for ((scope, key), edit, accepted, refused) in &rows {
        for v in accepted {
            let ex = with_binding(|b| edit(b, v));
            let b = outcome(&ex).unwrap_or_else(|e| panic!("{scope} `{key}` = {v}: {e}"));
            let text = read_back(scope, key, &b);
            assert!(*scope == "dashboard" && text == *v || holds(&text, key, v), "{scope} `{key}` = {v} read back as {text}");
        }
        for v in refused {
            let ex = with_binding(|b| edit(b, v));
            assert!(outcome(&ex).is_err(), "{scope} `{key}` = {v} loaded");
        }
    }
    // A limit not finite on either of its sides, from the reader's own list of them.
    let sides = reader_keys(&binding_refusal(&with_binding(|b| b.replace("limit = { below = 98.0 }", "limit = { below = 98.0, zz = 1 }"))));
    assert_eq!(sides, keys(&["above", "below"]));
    for side in &sides {
        let ex = with_binding(|b| b.replace("limit = { below = 98.0 }", &format!("limit = {{ {side} = inf }}")));
        assert_eq!(binding_refusal(&ex), "dashboard `Overview`, panel[1] (trend): the limit is not a finite number", "{side}");
    }
    // Every comparison a rule takes, from the reader's own list, refused when not finite.
    let rule_keys = reader_keys(&binding_refusal(&with_binding(|b| b.replace("{ below = 0.5, state", "{ below = 0.5, zz = 1, state"))));
    let comparisons: Vec<&String> = rule_keys.iter().filter(|k| !["state", "word", "source", "series", "key"].contains(&k.as_str())).collect();
    assert_eq!(comparisons.len(), 5, "{rule_keys:?}");
    for k in comparisons {
        let ex = with_binding(|b| b.replace("{ below = 0.5, state", &format!("{{ {k} = inf, state")));
        let err = binding_refusal(&ex);
        assert!(err.ends_with(&format!("`{k}` is not a finite number")), "{k}: {err}");
    }
    // Every panel kind naming its objects (from the reader's own list of kinds and of each kind's
    // keys): an exact id and a pattern naming none each refused by name.
    for kind in reader_kinds() {
        let keys_of = reader_keys(&binding_refusal(&with_binding(|b| format!("{b}\n[[dashboard.panel]]\nkind = \"{kind}\"\nzz = 1\n"))));
        // Alone and after a valid member of the list (each member judged, not the first alone).
        for (key, value, named) in [("objects", "[\"sped\"]", "sped"), ("objects", "[\"chute-*\"]", "chute-*"), ("objects", "[\"outlet-1\", \"sped\"]", "sped"), ("objects", "[\"outlet-*\", \"chute-*\"]", "chute-*"), ("object", "\"sped\"", "sped")] {
            if !keys_of.contains(key) {
                continue;
            }
            let ex = with_binding(|b| format!("{b}\n[[dashboard.panel]]\nkind = \"{kind}\"\n{key} = {value}\n"));
            let err = binding_refusal(&ex);
            assert!(err.ends_with(&format!("`{named}` names no object")), "{kind} {key} = {value}: {err}");
        }
    }
}

// ---- the classes the reference, the reader and portal own (C-048, the eighth refute round) ----

/// The reference read as one line of words.
fn folded_reference() -> String {
    common::doc("binding-schema.md").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The example with its keyed text and time series, a probe object placed before its dashboards
/// and a panel added to its last one.
fn with_probe(object: &str, panel: &str) -> Example {
    let mut ex = with_modes();
    ex.project.push_str(WHENS_RULE);
    ex.binding = format!("{}{panel}", ex.binding.replacen("\n[[dashboard]]", &format!("{object}\n[[dashboard]]"), 1));
    ex
}

/// A channel `line` for the example's project, its channel and catalog the references' own.
const CHANNEL: &str = "\n[[channel]]\nsource_id = \"line\"\nrole = \"connect\"\nhost = \"127.0.0.1\"\nport = 5020\nchannel = \"channel.toml\"\ncatalog = \"catalog.toml\"\n";

/// An example loaded with the channel `line` in its project, its files written beside it.
/// Every `data-` attribute the page's own source names (`web/src`, its TypeScript): one written as
/// an attribute (`"data-for"`) and one read through `dataset` (`dataset.key` is `data-key`).
fn page_data_attributes() -> std::collections::BTreeSet<String> {
    let mut names = std::collections::BTreeSet::new();
    let word = |rest: &str| rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect::<String>();
    for entry in std::fs::read_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web/src")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "ts") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for (at, _) in text.match_indices("data-") {
            let before = text[..at].chars().next_back();
            let rest = word(&text[at + 5..]);
            if before.is_none_or(|c| !c.is_ascii_alphanumeric() && c != '-' && c != '_') && !rest.is_empty() {
                names.insert(format!("data-{rest}"));
            }
        }
        for (at, _) in text.match_indices("dataset.") {
            let camel = word(&text[at + 8..]);
            let kebab: String = camel.chars().flat_map(|c| if c.is_ascii_uppercase() { vec!['-', c.to_ascii_lowercase()] } else { vec![c] }).collect();
            if !kebab.is_empty() {
                names.insert(format!("data-{kebab}"));
            }
        }
    }
    names
}

fn load_with_channel(ex: &Example) -> Result<config::HostConfig, ConfigError> {
    let dir = tempfile::tempdir().unwrap();
    let mut ex = ex.clone();
    ex.project.push_str(CHANNEL);
    write_example(dir.path(), &ex);
    std::fs::write(dir.path().join("loop/channel.toml"), common::blocks("channel-schema.md", "toml")[0].clone()).unwrap();
    std::fs::write(dir.path().join("loop/catalog.toml"), common::blocks("controller-schema.md", "toml")[0].clone()).unwrap();
    config::load_file(&dir.path().join("supervisao.toml"))
}

#[test]
fn every_series_type_under_every_way_of_showing_and_in_every_kind_naming_objects() {
    // What needs a number, in the reference's own words: the ways of showing its refusals name
    // ("a level or a marker on a series that is not numeric"), the kinds its panels' paragraph says
    // chart numbers. Every other way and kind takes every type.
    let doc = folded_reference();
    let showing = "a level or a marker on a series that is not numeric";
    assert!(doc.contains(showing));
    let word = |s: Show| match s {
        Show::State => "a state",
        Show::Level => "a level",
        Show::Value => "a value",
        Show::Move => "a marker",
    };
    let before = doc.split(" chart numbers: their objects read numeric series").next().unwrap();
    let charted: std::collections::BTreeSet<&str> = before[before.rfind(". ").unwrap() + 2..].split(|c: char| !c.is_ascii_alphabetic()).filter(|w| !w.is_empty()).collect();
    assert!(charted.contains("trend") && charted.contains("levels"), "{charted:?}");
    // The kinds that name objects, from the reader's own lists of kinds and of each kind's keys.
    let naming: Vec<(String, &str)> = reader_kinds()
        .into_iter()
        .filter_map(|kind| {
            let keys_of = reader_keys(&binding_refusal(&with_binding(|b| format!("{b}\n[[dashboard.panel]]\nkind = \"{kind}\"\nzz = 1\n"))));
            let names = if keys_of.contains("object") {
                "object = \"probe\""
            } else if keys_of.contains("objects") {
                "objects = [\"probe\"]"
            } else {
                return None;
            };
            Some((kind, names))
        })
        .collect();
    assert_eq!(naming.len(), 6, "{naming:?}");
    for (ty, src, ser) in every_series_type() {
        let numeric = matches!(ty, SeriesType::Int | SeriesType::Float);
        for show in every_show() {
            let path = if show == Show::Move { "path = \"loop\"\n" } else { "" };
            let object = format!("\n[[object]]\nid = \"probe\"\nvalue = {{ source = \"{src}\", series = \"{ser}\" }}\nshow = \"{}\"\n{path}", show.name());
            let got = outcome(&with_probe(&object, ""));
            if numeric || !showing.contains(word(show)) {
                let b = got.unwrap_or_else(|e| panic!("{ty} shown {}: {e}", show.name()));
                let o = b.object("probe").unwrap();
                assert_eq!((o.ty, o.show), (ty, show));
            } else {
                let err = got.err().unwrap_or_else(|| panic!("{ty} shown {} loaded", show.name()));
                assert!(err.starts_with("object `probe`: ") && err.contains(&format!("`{ser}`")) && err.contains(&ty.to_string()), "{ty} shown {}: {err}", show.name());
            }
        }
        let object = format!("\n[[object]]\nid = \"probe\"\nvalue = {{ source = \"{src}\", series = \"{ser}\" }}\n");
        for (kind, names) in &naming {
            // The probe alone, and after a valid member of a list (each member judged).
            let lists = if names.starts_with("objects") { vec![names.to_string(), "objects = [\"outlet-1\", \"probe\"]".to_string()] } else { vec![names.to_string()] };
            for names in lists {
                let got = outcome(&with_probe(&object, &format!("\n[[dashboard.panel]]\nkind = \"{kind}\"\n{names}\n")));
                if numeric || !charted.contains(kind.as_str()) {
                    assert!(got.is_ok(), "{ty} in a {kind} ({names}): {got:?}");
                } else {
                    let err = got.err().unwrap_or_else(|| panic!("{ty} in a {kind} ({names}) loaded"));
                    assert!(err.contains(&format!("({kind}): `probe` reads `{ser}`")) && err.contains(&ty.to_string()), "{ty} in a {kind} ({names}): {err}");
                }
            }
        }
    }
    // 2. Every type at every place a key is read: a rule's written key, and the key a rule over
    // another series takes from a keyed object; numbers load, a text or a time refused by name.
    for (ty, src, ser) in every_series_type() {
        let numeric = matches!(ty, SeriesType::Int | SeriesType::Float);
        for (place, object) in [
            ("a rule's own key", format!("\n[[object]]\nid = \"probe\"\nvalue = {{ source = \"plc\", series = \"fill1\" }}\nstates = [ {{ above = 1, source = \"{src}\", series = \"{ser}\", key = \"A1\", state = \"warn\" }} ]\n")),
            ("a keyed object's key", format!("\n[[object]]\nid = \"probe\"\nvalue = {{ source = \"plc\", series = \"fill1\", key = \"A1\" }}\nstates = [ {{ above = 1, source = \"{src}\", series = \"{ser}\", state = \"warn\" }} ]\n")),
        ] {
            let got = outcome(&with_probe(&object, ""));
            if numeric {
                assert!(got.is_ok(), "{ty} at {place}: {got:?}");
            } else {
                let err = got.err().unwrap_or_else(|| panic!("{ty} at {place} loaded"));
                assert!(err.contains("a `key` reads one key of a numeric series") && err.contains(&format!("`{ser}`")), "{ty} at {place}: {err}");
            }
        }
    }
}

#[test]
fn every_pair_of_types_merges_and_every_base_table_carries_portal_s_reserved_columns() {
    // Every pair of types two rules give one series (a group `mix` of the log): numeric only where
    // both type it so, as the reference says; the same type stays itself, an int with a float
    // reads as a float, anything else as text; a level over it loads only where it is numeric.
    let doc = folded_reference();
    assert!(doc.contains("where several rules or messages carry it, numeric only where every one of them types it so"));
    let types: Vec<SeriesType> = every_series_type().into_iter().map(|(t, ..)| t).collect();
    let is_number = |t: &SeriesType| matches!(t, SeriesType::Int | SeriesType::Float);
    for a in &types {
        for b in &types {
            let mut ex = example();
            ex.project.push_str(&format!(
                "\n[[rule]]\nname = \"mix_a\"\npattern = 'MIXA (?P<mix>\\S+)'\nscope = \"sorter\"\ntypes = {{ mix = \"{a}\" }}\n\n[[rule]]\nname = \"mix_b\"\npattern = 'MIXB (?P<mix>\\S+)'\nscope = \"sorter\"\ntypes = {{ mix = \"{b}\" }}\n"
            ));
            let want = if a == b {
                *a
            } else if is_number(a) && is_number(b) {
                SeriesType::Float
            } else {
                SeriesType::Text
            };
            let dir = tempfile::tempdir().unwrap();
            let cfg = load(dir.path(), &ex).unwrap_or_else(|e| panic!("{a} with {b}: {e}"));
            assert_eq!(Universe::of(&cfg.sessions[0].project).sources["sorter"].series["mix"], want, "{a} with {b}");
            ex.binding = ex.binding.replacen("\n[[dashboard]]", "\n[[object]]\nid = \"mixed\"\nvalue = { source = \"sorter\", series = \"mix\" }\nshow = \"level\"\n\n[[dashboard]]", 1);
            assert_eq!(outcome(&ex).is_ok(), is_number(&want), "a level over {a} with {b}: {:?}", outcome(&ex).err());
        }
    }
    // Every kind of base table the universe compiles (a capture rule's, an OPC rule's, a channel
    // message's) carries portal's reserved columns, by portal's own list (the reference's too),
    // typed as the store keeps them, beside the value columns its source carries. Portal's list is
    // read off its own source (`RESERVED_COLUMNS` in its store.rs): the store is the instance's,
    // outside the `peer` build supervisão links.
    let portal_store = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../veredas-portal/src/store.rs")).unwrap();
    let decl = portal_store.lines().find(|l| l.starts_with("pub const RESERVED_COLUMNS")).expect("portal's reserved columns");
    let portal_reserved: Vec<&str> = decl[decl.find('=').unwrap()..].split('"').skip(1).step_by(2).collect();
    assert!(portal_reserved.len() >= 6, "{decl}");
    let reserved: std::collections::BTreeMap<&str, SeriesType> = portal_reserved
        .iter()
        .map(|c| {
            let t = match *c {
                "source" | "key" => SeriesType::Text,
                "index_ms" | "arrival_ms" | "seq" => SeriesType::Int,
                "ts" => SeriesType::Time,
                other => panic!("a reserved column this test does not know: {other}"),
            };
            (*c, t)
        })
        .collect();
    let beside = doc.split("each beside ").nth(1).unwrap();
    let listed: std::collections::BTreeSet<&str> = beside[..beside.find(')').unwrap()].split('`').skip(1).step_by(2).collect();
    assert_eq!(listed, reserved.keys().copied().collect(), "the reference's reserved columns are portal's");
    let cfg = load_with_channel(&example()).unwrap_or_else(|e| panic!("{e}"));
    let u = Universe::of(&cfg.sessions[0].project);
    for (table, source) in [("sorts", "sorter"), ("plc_main", "plc"), ("announce", "line")] {
        let cols = u.tables[table].as_ref().unwrap();
        for (c, t) in &reserved {
            assert_eq!(cols.get(*c), Some(t), "{table} `{c}`");
        }
        let values: Vec<&String> = cols.keys().filter(|c| !reserved.contains_key(c.as_str())).collect();
        assert!(!values.is_empty() && values.iter().all(|c| u.sources[source].series.contains_key(*c)), "{table}: {values:?}");
    }
}

#[test]
fn every_refusal_over_a_set_runs_on_every_member_of_it() {
    // A `path` on every way of showing but a marker's.
    for show in every_show().into_iter().filter(|s| *s != Show::Move) {
        let object = format!("\n[[object]]\nid = \"probe\"\nvalue = {{ source = \"plc\", series = \"fill1\" }}\nshow = \"{}\"\npath = \"loop\"\n", show.name());
        assert_eq!(outcome(&with_probe(&object, "")).err(), Some("object `probe`: `path` is for a marker (`show = \"move\"`)".to_string()), "{}", show.name());
    }
    // An action on every kind of source the reference names but an OPC one, and on none.
    let doc = folded_reference();
    assert!(doc.contains("a source of the session's project (a log, an OPC source, a channel)"));
    let cfg = load_with_channel(&example()).unwrap_or_else(|e| panic!("{e}"));
    let u = Universe::of(&cfg.sessions[0].project);
    let mut of_kind: std::collections::BTreeMap<&str, String> = std::collections::BTreeMap::new();
    for (id, s) in &u.sources {
        of_kind.entry(s.kind).or_insert_with(|| id.clone());
    }
    assert_eq!(of_kind.keys().copied().collect::<Vec<_>>(), ["channel", "log", "opc"]);
    for source in of_kind.iter().filter(|(k, _)| **k != "opc").map(|(_, s)| s.clone()).chain(["nowhere".to_string()]) {
        let ex = with_binding(|b| b.replacen("{ label = \"Release\", source = \"plc\"", &format!("{{ label = \"Release\", source = \"{source}\""), 1));
        match load_with_channel(&ex) {
            Err(ConfigError::Binding { reason, .. }) => assert_eq!(reason, format!("object `outlet-3`, actions[0]: `{source}` is no OPC source of the project")),
            other => panic!("an action on `{source}`: {:?}", other.err()),
        }
    }
    // A rule's `source`, `series` and `key` (the reader's own rule keys), every subset of them
    // written: each it names read as written, each it leaves out the object's own. Two logs carry
    // `len` and `wid`, so every mix of the object's and the rule's names a series.
    let rule_keys = reader_keys(&binding_refusal(&with_binding(|b| b.replace("{ below = 0.5, state", "{ below = 0.5, zz = 1, state"))));
    let written: Vec<(&str, &str)> = [("source", "other"), ("series", "wid"), ("key", "K")].into_iter().filter(|(k, _)| rule_keys.contains(*k)).collect();
    assert_eq!(written.len(), 3, "{rule_keys:?}");
    let both = "\n[[log]]\nid = \"other\"\nfile = \"other.log\"\n\n[[rule]]\nname = \"lens\"\npattern = 'LEN (?P<len>\\d+) WID (?P<wid>\\d+)'\ntypes = { len = \"int\", wid = \"int\" }\n";
    for mask in 1..(1u32 << written.len()) {
        let chosen: Vec<(&str, &str)> = written.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0).map(|(_, kv)| *kv).collect();
        let fields: String = chosen.iter().map(|(k, v)| format!("{k} = \"{v}\", ")).collect();
        let object = format!("\n[[object]]\nid = \"probe\"\nvalue = {{ source = \"sorter\", series = \"len\" }}\nstates = [ {{ above = 1, {fields}state = \"warn\" }} ]\n");
        let mut ex = with_probe(&object, "");
        ex.project.push_str(both);
        let b = outcome(&ex).unwrap_or_else(|e| panic!("{chosen:?}: {e}"));
        let named = |k: &str| chosen.iter().find(|(c, _)| *c == k).map(|(_, v)| v.to_string());
        let want = (named("source").unwrap_or("sorter".into()), named("series").unwrap_or("len".into()), named("key"));
        let rule = &b.object("probe").unwrap().rules[0];
        assert_eq!(rule.series.as_ref().map(|s| (s.source.clone(), s.series.clone(), s.key.clone())), Some(want.clone()), "{chosen:?}");
        // On a timeline (after another object), a rule over another series is refused by it (Q24).
        let mut tl = with_probe(&object, "\n[[dashboard.panel]]\nkind = \"timeline\"\nobjects = [\"outlet-1\", \"probe\"]\n");
        tl.project.push_str(both);
        let key = want.2.as_deref().map(|k| format!(", key `{k}`")).unwrap_or_default();
        assert_eq!(outcome(&tl).err(), Some(format!("dashboard `Overview`, panel[8] (timeline): `probe` has a rule over another series (`{}` of `{}`{key}), which a timeline does not replay", want.1, want.0)), "{chosen:?}");
    }
    // A rule naming the object's own series (its source, or its source and series) reads what a
    // timeline replays: it loads there.
    for fields in ["source = \"sorter\", ", "source = \"sorter\", series = \"len\", "] {
        let object = format!("\n[[object]]\nid = \"probe\"\nvalue = {{ source = \"sorter\", series = \"len\" }}\nstates = [ {{ above = 1, {fields}state = \"warn\" }} ]\n");
        let mut tl = with_probe(&object, "\n[[dashboard.panel]]\nkind = \"timeline\"\nobjects = [\"probe\"]\n");
        tl.project.push_str(both);
        assert!(outcome(&tl).is_ok(), "{fields}: {:?}", outcome(&tl).err());
    }
    // 5. Both of a session's file keys refused when empty, by the reader's own text.
    for file in ["project", "binding"] {
        let mut ex = example();
        ex.host = ex.host.replace(&format!("{file} = \"loop/{file}.toml\""), &format!("{file} = \" \""));
        assert!(host_refusal(&ex).ends_with("session `loop`: `project` and `binding` name files"), "{file}: {}", host_refusal(&ex));
    }
    // The four shapes a session's name and an object's id are refused for, run on both: empty, a
    // first character outside its set, a character outside it, past its length.
    let name_case = |name: &str| {
        let mut ex = example();
        ex.host = ex.host.replace("name = \"loop\"", &format!("name = \"{name}\""));
        host_refusal(&ex)
    };
    let id_case = |id: &str| outcome(&with_probe(&format!("\n[[object]]\nid = \"{id}\"\nvalue = {{ source = \"plc\", series = \"fill1\" }}\n"), "")).err().unwrap_or_else(|| panic!("`{id}` loaded"));
    let long_name = "a".repeat(config::NAME_MAX + 1);
    let long_id = "a".repeat(veredas_supervisao::binding::ID_MAX + 1);
    for (name, id, name_says, id_says) in [
        ("", "", "the name is empty".to_string(), "the id is empty".to_string()),
        ("-a", "1a", "the name `-a` does not start with a lowercase ASCII letter or a digit".to_string(), "the id `1a` does not start with an ASCII letter".to_string()),
        ("a b", "a b", "the name `a b` holds ` `".to_string(), "the id `a b` holds ` `".to_string()),
        (long_name.as_str(), long_id.as_str(), format!("the name `{long_name}` is longer than {}", config::NAME_MAX), format!("the id `{long_id}` is longer than {}", veredas_supervisao::binding::ID_MAX)),
    ] {
        let (n, i) = (name_case(name), id_case(id));
        assert!(n.contains(&name_says), "name `{name}`: {n}");
        assert!(i.contains(&id_says), "id `{id}`: {i}");
    }
}

#[test]
fn every_state_and_every_kind_of_value_a_rule_meets_by_the_reader_s_own_lists() {
    // Every state of the vocabulary (`StateClass`, matched in full) written as a rule's: the ones
    // the reader's own refusal lists load as that state, every other refused by that text.
    let all = [StateClass::Normal, StateClass::Near, StateClass::Warn, StateClass::Alarm, StateClass::Disabled, StateClass::Stale];
    for s in all {
        match s {
            StateClass::Normal | StateClass::Near | StateClass::Warn | StateClass::Alarm | StateClass::Disabled | StateClass::Stale => {}
        }
    }
    let rule = |state: &str| with_binding(|b| b.replace("{ below = 0.5, state = \"warn\", word = \"slow\" }", &format!("{{ below = 0.5, state = \"{state}\", word = \"w\" }}")));
    let refusal = binding_refusal(&rule("nope"));
    let at = refusal.find("is none of ").unwrap_or_else(|| panic!("{refusal}"));
    let listed: std::collections::BTreeSet<String> = refusal[at..].split('`').skip(1).step_by(2).map(String::from).collect();
    assert_eq!(listed.len(), 4, "the reference's four: {listed:?}");
    let named: Vec<String> = listed.iter().map(|s| format!("`{s}`")).collect();
    for s in all {
        let got = outcome(&rule(s.name()));
        if listed.contains(s.name()) {
            assert_eq!(got.unwrap_or_else(|e| panic!("{e}")).object("speed").unwrap().rules[0].class, s);
        } else {
            let err = got.err().unwrap_or_else(|| panic!("a rule's state `{}` loaded", s.name()));
            assert!(err.starts_with(&format!("object `speed`, states[0]: the state `{}` is none of ", s.name())) && named.iter().all(|n| err.contains(n.as_str())), "{err}");
        }
    }
    // `equals` over every kind of TOML value (`toml::Value`, matched in full): a number or a
    // string loads, every other kind refused by its own name.
    let mut kinds = std::collections::BTreeSet::new();
    for lit in ["\"jam\"", "1", "1.5", "true", "1979-05-27T07:32:00Z", "[1]", "{ a = 1 }"] {
        let v = toml::from_str::<toml::Table>(&format!("v = {lit}")).unwrap()["v"].clone();
        let takes = match &v {
            toml::Value::String(_) | toml::Value::Integer(_) | toml::Value::Float(_) => true,
            toml::Value::Boolean(_) | toml::Value::Datetime(_) | toml::Value::Array(_) | toml::Value::Table(_) => false,
        };
        kinds.insert(v.type_str());
        let ex = with_binding(|b| b.replacen("{ equals = 0, state = \"warn\", word = \"stopped\" }", &format!("{{ equals = {lit}, state = \"warn\", word = \"stopped\" }}"), 1));
        let got = outcome(&ex);
        if takes {
            assert!(got.is_ok(), "equals = {lit}: {:?}", got.err());
        } else {
            assert_eq!(got.err(), Some(format!("object `infeed`, states[0]: `equals` takes a number or a string, not {}", v.type_str())), "equals = {lit}");
        }
    }
    assert_eq!(kinds.len(), 7, "every kind of TOML value: {kinds:?}");
}

/// A drawing as Inkscape saves it (Q25 decided: layouts are drawn in Inkscape): the reference's
/// drawing written by hand to Inkscape 1.3's format (`INKSCAPE_LOOP`; no file saved by Inkscape has
/// gone through this reader, the limit) loads with the reference's binding, Inkscape's own elements
/// dropped (their ids gone) and every drawing element kept. Each namespace of the reader's own list of
/// Inkscape's (`EDITOR`) loads in every place Inkscape writes it and is refused in every other; any
/// other foreign namespace stays refused. An object's element or a marker's path in a hidden layer
/// (`display: none`, in a `style` as Inkscape writes it or as an attribute) is refused, the hiding
/// element named.
/// Every element the reader refuses (a script, foreign content, a sheet, each animation of its own
/// list, an image linking its picture, with an id as Inkscape gives one and without, plain and
/// `xlink:`), at every place a drawing holds one: a child of the root, in the root's `defs` and
/// `metadata`, in a `defs`, a `metadata` and a nested drawing inside a group, and inside each element
/// an object may hold and each container Inkscape writes, alone and inside a group; each refused by its
/// own refusal. And an element an entity of the document type expands to, refused by name wherever the
/// entity is referenced (once, twice, its first reference dropped as Inkscape's own), the refusals
/// above among what it holds; an entity of text alone read.
#[test]
fn every_element_refusal_holds_at_every_place_and_through_no_entity() {
    use veredas_supervisao::svg::{ANIMATIONS, HOLDS, SVG_NS, parse};
    let p = std::path::Path::new("l.svg");
    const XLINK: &str = "http://www.w3.org/1999/xlink";
    let script = "l.svg holds a <script> element: a layout is a drawing, with no script and no foreign content".to_string();
    let linked = |href: &str| format!("l.svg holds an <image> linking its picture (`{href}`), which the page would load from where it points: embed it in Inkscape (on import, choose \"Embed\"; for a picture already linked, Extensions › Images › Embed Images)");
    let mut refusals: Vec<(String, String)> = vec![
        ("<script>x()</script>".into(), script.clone()),
        ("<foreignObject width=\"4\" height=\"4\"/>".into(), "l.svg holds a <foreignObject> element: a layout is a drawing, with no script and no foreign content".into()),
        ("<style>rect { fill: red }</style>".into(), "l.svg holds a <style> sheet, which the page would apply to its own screens too: write the drawing's paint on its elements".into()),
    ];
    for anim in ANIMATIONS {
        refusals.push((format!("<{anim} href=\"#r\" attributeName=\"class\" to=\"x\"/>"), format!("l.svg holds a <{anim}> element: a layout is a still drawing, the page drawing its states and moving its markers itself")));
    }
    for href in ["http://other.example/plan.png", "https://other.example/plan.png", "//other.example/plan.png", "plan.png", "file:///C:/plan.png", "data:text/plain,plan"] {
        for id in ["", " id=\"image1\""] {
            refusals.push((format!("<image{id} href=\"{href}\" width=\"4\" height=\"4\"/>"), linked(href)));
            refusals.push((format!("<image{id} xlink:href=\"{href}\" width=\"4\" height=\"4\"/>"), linked(href)));
            // Its two links in every combination: either linking beside the other embedded, in
            // either order (a browser draws from the plain `href` when both are written).
            for (links, embeds) in [("href", "xlink:href"), ("xlink:href", "href")] {
                refusals.push((format!("<image{id} {links}=\"{href}\" {embeds}=\"data:image/png;base64,AAAA\" width=\"4\" height=\"4\"/>"), linked(href)));
                refusals.push((format!("<image{id} {embeds}=\"data:image/png;base64,AAAA\" {links}=\"{href}\" width=\"4\" height=\"4\"/>"), linked(href)));
            }
        }
    }
    let mut places: Vec<(String, String)> = vec![
        (String::new(), String::new()),
        ("<defs>".into(), "</defs>".into()),
        ("<metadata>".into(), "</metadata>".into()),
        ("<g><defs>".into(), "</defs></g>".into()),
        ("<g><metadata>".into(), "</metadata></g>".into()),
        ("<g><svg>".into(), "</svg></g>".into()),
    ];
    let mut containers: Vec<&str> = HOLDS.into_iter().chain(["symbol", "pattern", "marker", "clipPath", "mask", "switch", "a", "linearGradient"]).collect();
    containers.dedup();
    for c in containers {
        places.push((format!("<{c}>"), format!("</{c}>")));
        places.push((format!("<g><{c}>"), format!("</{c}></g>")));
    }
    for (open, close) in &places {
        for (el, said) in &refusals {
            let svg = format!("<svg xmlns=\"{SVG_NS}\" xmlns:xlink=\"{XLINK}\" viewBox=\"0 0 10 10\">{open}{el}{close}<rect id=\"r\"/></svg>");
            assert_eq!(parse(&svg, p).as_ref().err(), Some(said), "{el} in {open}");
        }
    }
    // Through an entity: the critic's drawing (its first reference at the root, in a prefix bound to
    // Inkscape's sodipodi namespace there, dropped; its second in a group, the prefix the SVG
    // namespace there), the same entity referenced once in a group, an Inkscape element through an
    // entity, and each refusal above through an entity in a group.
    let entity = |text: &str, body: &str| format!("<!DOCTYPE svg [<!ENTITY e \"{text}\">]><svg xmlns=\"{SVG_NS}\" xmlns:xlink=\"{XLINK}\" xmlns:x=\"http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd\" viewBox=\"0 0 400 220\">{body}<rect id=\"r\"/></svg>");
    let from = |name: &str| format!("l.svg draws a <{name}> from an entity of its document type (`<!ENTITY`): Inkscape writes none; write the drawing's elements in the drawing itself");
    let hidden = "<x:g><style>#app{display:none}</style><set attributeName='fill' to='red'/><rect class='c' id='app'/><image href='http://other.example/p.png' width='4' height='4'/><script>alert(1)</script><rect onclick='alert(1)'/></x:g>";
    for body in ["&e;<g id=\"wrap\" xmlns:x=\"http://www.w3.org/2000/svg\">&e;</g>", "<g id=\"wrap\" xmlns:x=\"http://www.w3.org/2000/svg\">&e;</g>", "&e;"] {
        let got = parse(&entity(hidden, body), p).unwrap_err();
        assert_eq!(got, from("g"), "{body}");
    }
    let namedview = "<x:namedview id='nv'/>";
    for body in ["&e;<g id=\"wrap\">&e;</g>", "&e;"] {
        assert_eq!(parse(&entity(namedview, body), p).unwrap_err(), from("namedview"), "{body}");
    }
    for (el, _) in &refusals {
        let text = el.replace('"', "'");
        let name = el[1..].split([' ', '>', '/']).next().unwrap();
        assert_eq!(parse(&entity(&text, "<g>&e;</g>"), p).unwrap_err(), from(name), "{el} through an entity");
    }
    // An entity of text alone, in an attribute and in a text, read.
    let t = parse(&format!("<!DOCTYPE svg [<!ENTITY w \"40\"><!ENTITY t \"Outlet\">]><svg xmlns=\"{SVG_NS}\"><rect id=\"r\" width=\"&w;\"/><text id=\"l\">&t; 1</text></svg>"), p).unwrap();
    assert!(t.element("r") == Some("rect") && t.element("l") == Some("text"), "an entity of text alone read");
    // A reference in the document type, refused there: each refusal above through an entity whose
    // markup is written as character references (decimal and hexadecimal, which XML turns into
    // markup where the entity is declared and this reader's parser reads as characters), and every
    // other reference an entity's value may hold (a character of text, another entity, a predefined
    // one, one escaped), and one in a comment of it (the check reads the document type whole). The
    // drawing's own references stay its own (a script link spelled with one is read, above).
    let amp = "l.svg writes a reference (`&`) in its document type: a browser expands an entity's value holding one otherwise than this reader (a character reference there becomes markup); Inkscape writes none";
    for (el, _) in &refusals {
        let text = el.replace('"', "'");
        for (lt, gt) in [("&#60;", "&#62;"), ("&#x3C;", "&#x3E;"), ("&#x3c;", "&#x3e;")] {
            let written = text.replace('<', lt).replace('>', gt);
            for body in ["<g>&e;</g>", "&e;", "<g id=\"wrap\"><rect id=\"infeed\"/>&e;</g>"] {
                assert_eq!(parse(&entity(&written, body), p).unwrap_err(), amp, "{written} in {body}");
            }
        }
    }
    for subset in ["<!ENTITY deg \"&#176;\">", "<!ENTITY a \"x\"><!ENTITY b \"&a;\">", "<!ENTITY lt2 \"&lt;\">", "<!ENTITY q \"&amp;#60;rect/&amp;#62;\">", "<!ENTITY w \"40\"><!-- &#60; -->"] {
        let svg = format!("<!DOCTYPE svg [{subset}]><svg xmlns=\"{SVG_NS}\"><rect id=\"r\"/></svg>");
        assert_eq!(parse(&svg, p).unwrap_err(), amp, "{subset}");
    }
    // Through the host's load: the worked example with the critic's entity (an animation turning the
    // infeed's fill) referenced beside the infeed, refused before any session starts.
    let mut ex = example();
    let at = ex.svg.find("<svg").unwrap();
    ex.svg.insert_str(at, "<!DOCTYPE svg [<!ENTITY e \"&#60;set href='#infeed' attributeName='fill' to='red'/&#62;\">]>");
    let end = ex.svg.rfind("</svg>").unwrap();
    ex.svg.insert_str(end, "<g>&e;</g>");
    let got = binding_refusal(&ex);
    assert!(got.ends_with(&amp.replacen("l.svg", "layout.svg", 1)), "{got}");
}

/// Q27 (decided 2026-11-15: "Drop the script, load it"): Inkscape's script beside a mesh gradient and
/// beside an SVG2 hatch, as Inkscape writes it (the root's last child, its id, a type, its code in a
/// CDATA section), dropped on read with all it holds, for each id of the reader's own list
/// (`POLYFILLS`), the drawing and its mesh or hatch kept; and loaded through the binding. Any other
/// script stays refused: another id or none, the same id where Inkscape writes none (in `defs`, in a
/// group, in a nested drawing), writing anything else (a source by `href` or `xlink:href`, a handler,
/// an attribute of any other name or namespace), or a `script` of another namespace.
#[test]
fn inkscapes_script_beside_a_mesh_or_a_hatch_is_dropped_and_no_other() {
    use veredas_supervisao::svg::{POLYFILLS, SVG_NS, parse};
    assert_eq!(POLYFILLS, ["mesh_polyfill", "hatch_polyfill"]);
    let p = std::path::Path::new("l.svg");
    let refused = "l.svg holds a <script> element: a layout is a drawing, with no script and no foreign content";
    let code = "<![CDATA[\n// Use Canvas to render a mesh gradient, passing the rendering to an image via a data stream.\n(function () { if (document.querySelector('x') < 1) { return; } })();\n]]>";
    let paint = |id: &str| if id == "mesh_polyfill" {
        ("<meshgradient id=\"mg\" x=\"0\" y=\"0\" gradientUnits=\"userSpaceOnUse\"><meshrow id=\"mr\"><meshpatch id=\"mp\"><stop path=\"c 3,0 7,0 10,0\" style=\"stop-color:#ff0000;stop-opacity:1\" id=\"s1\"/><stop path=\"c 0,3 0,7 0,10\" style=\"stop-color:#00ff00;stop-opacity:1\" id=\"s2\"/></meshpatch></meshrow></meshgradient>", "url(#mg)")
    } else {
        ("<hatch id=\"hg\" hatchUnits=\"userSpaceOnUse\" pitch=\"4\" rotate=\"45\"><hatchpath d=\"L 0,4\" style=\"stroke:#000000;stroke-width:1\" id=\"hp\"/></hatch>", "url(#hg)")
    };
    let drawing = |id: &str, script: &str| {
        let (defs, fill) = paint(id);
        format!("<svg xmlns=\"{SVG_NS}\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" viewBox=\"0 0 10 10\" id=\"svg1\"><defs id=\"defs1\">{defs}</defs><g id=\"layer1\"><rect id=\"r\" width=\"10\" height=\"10\" style=\"fill:{fill}\"/></g>{script}</svg>")
    };
    for id in POLYFILLS {
        let script = format!("<script id=\"{id}\" type=\"text/javascript\">{code}</script>");
        let l = parse(&drawing(id, &script), p).unwrap_or_else(|e| panic!("{id}: {e}"));
        assert!(!l.ids.contains_key(id) && ["svg1", "defs1", "layer1", "r"].iter().all(|k| l.ids.contains_key(*k)), "{id}: dropped, the drawing and its paint kept: {:?}", l.ids.keys().collect::<Vec<_>>());
        assert!(l.ids.contains_key(if id == "mesh_polyfill" { "mg" } else { "hg" }), "{id}: the mesh or the hatch kept, the browser drawing it as it does");
        // Loaded through the binding, an object on the shape it paints.
        let mut ex = example();
        ex.svg = common::INKSCAPE_LOOP.replacen("</svg>", &format!("  {script}\n</svg>"), 1);
        assert!(outcome(&ex).is_ok(), "{id}: Inkscape's drawing with its script: {:?}", outcome(&ex).err());
        // Any other script, refused as before.
        let others = [
            format!("<script id=\"{id}x\" type=\"text/javascript\">{code}</script>"),
            format!("<script id=\"x{id}\" type=\"text/javascript\">{code}</script>"),
            format!("<script id=\"{}\" type=\"text/javascript\">{code}</script>", id.to_uppercase()),
            format!("<script id=\"{}\" type=\"text/javascript\">{code}</script>", id.replacen('_', "-", 1)),
            format!("<script id=\"{id}\" xlink:type=\"simple\">{code}</script>"),
            format!("<script xml:id=\"{id}\" type=\"text/javascript\">{code}</script>"),
            format!("<script type=\"text/javascript\">{code}</script>"),
            format!("<script id=\"{id}\" type=\"text/javascript\" href=\"poly.js\"></script>"),
            format!("<script id=\"{id}\" xlink:href=\"poly.js\"></script>"),
            format!("<script id=\"{id}\" type=\"text/javascript\" onload=\"x()\">{code}</script>"),
            format!("<script id=\"{id}\" type=\"text/javascript\" async=\"\">{code}</script>"),
            format!("<script id=\"{id}\" xml:space=\"preserve\">{code}</script>"),
        ];
        for other in &others {
            assert_eq!(parse(&drawing(id, other), p).unwrap_err(), refused, "{other}");
        }
        for (open, close) in [("<defs>", "</defs>"), ("<g id=\"g9\">", "</g>"), ("<svg id=\"inner\">", "</svg>")] {
            let svg = drawing(id, &format!("{open}{script}{close}"));
            assert_eq!(parse(&svg, p).unwrap_err(), refused, "{id} in {open}");
        }
        let foreign = drawing(id, &format!("<s:script xmlns:s=\"urn:not-svg\" id=\"{id}\">{code}</s:script>"));
        assert_eq!(parse(&foreign, p).unwrap_err(), refused, "{id} of another namespace");
    }
}

#[test]
fn a_drawing_saved_as_inkscape_saves_it_loads_its_editor_dropped() {
    use common::INKSCAPE_LOOP;
    use veredas_supervisao::svg::{EDITOR, RDF_NS, RDF_ROOT, SVG_NS, parse};
    let mut ex = example();
    ex.svg = INKSCAPE_LOOP.to_string();
    assert!(outcome(&ex).is_ok(), "{:?}", outcome(&ex).err());
    let p = std::path::Path::new("l.svg");
    let layout = parse(INKSCAPE_LOOP, p).unwrap();
    for gone in ["namedview1", "grid1", "page1", "guide1", "path-effect1", "perspective1"] {
        assert!(!layout.ids.contains_key(gone), "{gone}: Inkscape's own, dropped");
    }
    for kept in ["svg1", "defs1", "linearGradient1", "stop1", "metadata1", "layer1", "layer2", "layer3", "rect9", "loop", "infeed", "g1", "outlet-1", "outlet-2", "outlet-3", "parcel-1", "parcel-2", "g2", "circle1", "path2", "path1", "text1", "tspan1", "text2", "tspan2"] {
        assert!(layout.ids.contains_key(kept), "{kept}: the drawing's, kept");
    }
    // The reader's list of Inkscape's namespaces is the reference's: its sentence names each by the
    // prefix the drawing declares for it and says where it stands, read here as written (the root
    // itself; the root's own `defs` or `metadata`; inside the metadata block alone).
    let flat = REFERENCE.replace("\n  ", " ");
    let sentence = "(`sodipodi:*` and `inkscape:*` as children of the drawing's root or of the root's `defs`, `rdf:RDF` in the root's `metadata` with `cc:*` and `dc:*` inside it)";
    assert!(flat.contains(sentence), "the reference's sentence on Inkscape's elements");
    let declared = |prefix: &str| {
        let at = INKSCAPE_LOOP.find(&format!("xmlns:{prefix}=\"")).unwrap() + prefix.len() + 8;
        INKSCAPE_LOOP[at..at + INKSCAPE_LOOP[at..].find('"').unwrap()].to_string()
    };
    let read: Vec<(String, Vec<&str>)> = [("sodipodi", vec!["svg", "defs"]), ("inkscape", vec!["svg", "defs"]), ("rdf", vec!["metadata"]), ("cc", vec![]), ("dc", vec![])].into_iter().map(|(prefix, at)| (declared(prefix), at)).collect();
    let listed: Vec<(String, Vec<&str>)> = EDITOR.iter().map(|(ns, at)| (ns.to_string(), at.to_vec())).collect();
    assert_eq!(listed, read, "the reader's list of Inkscape's namespaces, the reference's");
    // Every Inkscape namespace at every place, judged by position: where the reference says it stands
    // dropped with all it holds; anywhere else refused naming it: the same names one level down (a
    // `defs`, a `metadata`, an `svg` inside a group) and every element a drawing may hold.
    let mut places: Vec<(String, String, String, String, Option<&str>)> = vec![
        ("the root".into(), String::new(), String::new(), "svg".into(), Some("svg")),
        ("the root's defs".into(), "<defs id=\"holder\">".into(), "</defs>".into(), "defs".into(), Some("defs")),
        ("the root's metadata".into(), "<metadata id=\"holder\">".into(), "</metadata>".into(), "metadata".into(), Some("metadata")),
    ];
    for c in ["defs", "metadata", "svg"] {
        places.push((format!("a {c} in a group"), format!("<g><{c}>"), format!("</{c}></g>"), c.into(), None));
    }
    let mut held: Vec<&str> = veredas_supervisao::svg::HOLDS.into_iter().chain(["symbol", "pattern", "marker", "clipPath", "mask", "switch", "a", "linearGradient"]).collect();
    held.dedup();
    for c in held {
        places.push((format!("a {c}"), format!("<{c}>"), format!("</{c}>"), c.into(), None));
    }
    // Of the RDF namespace, the one element Inkscape writes there, the reference's own: `rdf:RDF`;
    // any other name of it refused where the namespace stands.
    assert!(sentence.contains(&format!("`rdf:{RDF_ROOT}` in the root's `metadata`")), "the reference names the RDF element");
    for (ns, allowed) in &read {
        let names: Vec<&str> = if ns == RDF_NS { vec![RDF_ROOT, "Description", "li", "thing"] } else { vec!["thing"] };
        for name in names {
            for (label, open, close, parent, at) in &places {
                let svg = format!("<svg xmlns=\"{SVG_NS}\" viewBox=\"0 0 10 10\">{open}<e:{name} xmlns:e=\"{ns}\" id=\"x1\"><e:inner id=\"x2\"/></e:{name}>{close}<rect id=\"r\"/></svg>");
                let placed = at.is_some_and(|a| allowed.contains(&a));
                match (parse(&svg, p), placed && (ns != RDF_NS || name == RDF_ROOT)) {
                    (Ok(l), true) => assert!(!l.ids.contains_key("x1") && !l.ids.contains_key("x2") && l.ids.contains_key("r"), "{ns} {name} in {label}"),
                    (Err(e), false) if !placed => assert_eq!(e, format!("l.svg holds an Inkscape element (<{name}> of `{ns}`) inside a <{parent}>, where Inkscape writes none: its editor's state stands beside the drawing (a child of its root) or in the root's `defs`, its metadata in the root's `metadata`"), "{ns} {name} in {label}"),
                    (Err(e), false) => assert_eq!(e, format!("l.svg holds an Inkscape element (<{name}> of `{ns}`) in the root's <metadata>, where Inkscape writes its <RDF> alone"), "{ns} {name} in {label}"),
                    (other, _) => panic!("{ns} {name} in {label}: {other:?}"),
                }
            }
        }
    }
    // Any other foreign namespace, at every one of those places, refused.
    for (label, open, close, _, _) in &places {
        let svg = format!("<svg xmlns=\"{SVG_NS}\">{open}<x:thing xmlns:x=\"urn:not-inkscape\"/>{close}</svg>");
        assert_eq!(parse(&svg, p).unwrap_err(), "l.svg holds a <thing> element of the namespace `urn:not-inkscape`: a layout is a drawing in the SVG namespace (Inkscape's own elements apart), with no foreign content", "{label}");
    }
    // Hidden, refused naming the hiding element: on the object's element itself (as Inkscape hides an
    // object), on its group, and two groups up (a sublayer under a hidden layer); and a marker's path
    // on itself and in a hidden group, the objects shown. In a `style` however CSS spells it (any
    // case, a priority, a comment, an escape, and among other `display` declarations wherever it
    // stands: the reader fails closed on any `none`), and as an attribute (trimmed, any case).
    let styles = ["display:none", "opacity:1;DISPLAY : None", "display:none !important", "display:none !important;display:inline", "display:none;display:bogus", "display:none;display:", "display:inline;display:none", "display:/* c */none", "display:\\6e one", "font-family:'/*';display:none;font-weight:'*/'", "fill:url(/*);display:none;stroke:url(*/)", "\\64&#13;&#10;isplay:none", "display:\\6e&#13;&#10;one"];
    // As an attribute read as CSS reads it, as a browser reads a presentation attribute: trimmed, in
    // any case, a comment before or after, an escape.
    let attributes = ["display=\"none\"", "display=\" NONE \"", "display=\"/**/none\"", "display=\"none/* hidden */\"", "display=\"\\6e one\"", "display=\"n\\one\"", "display=\"\\6e&#13;&#10;one\""];
    let outlet = "style=\"fill:#cccccc;stroke:#000000;stroke-width:0.264583\"\n         id=\"outlet-1\"";
    let loop_style = "stroke-opacity:1\"\n       d=\"M 80,40";
    let g1_open = "<g\n       id=\"g1\"\n       inkscape:label=\"Outlets\">";
    let g1_at = INKSCAPE_LOOP.find("    <g\n       id=\"g1\"").unwrap();
    let g1_end = INKSCAPE_LOOP[g1_at..].find("    </g>\n").unwrap() + g1_at + "    </g>\n".len();
    let loop_at = INKSCAPE_LOOP.find("    <path\n       style=\"fill:none;stroke:#26262a;stroke-width:14").unwrap();
    let loop_end = INKSCAPE_LOOP[loop_at..].find("sodipodi:nodetypes=\"ccccc\" />\n").unwrap() + loop_at + "sodipodi:nodetypes=\"ccccc\" />\n".len();
    for s in [outlet, loop_style, g1_open] {
        assert!(INKSCAPE_LOOP.contains(s), "{s}");
    }
    let wrap = |at: usize, end: usize, open: &str| format!("{}<g id=\"hid\" {open}>\n{}</g>\n{}", &INKSCAPE_LOOP[..at], &INKSCAPE_LOOP[at..end], &INKSCAPE_LOOP[end..]);
    let element = |h: &str| format!("object `outlet-1`: its element stands hidden ({h} says `display: none`, as a hidden layer does): show it in Inkscape, or move the element out of it");
    let path = |h: &str| format!("object `parcel-1`: the path `loop` stands hidden ({h} says `display: none`, as a hidden layer does): show it in Inkscape, or move the path out of it");
    let mut cases: Vec<(String, String, String)> = Vec::new();
    for s in styles {
        cases.push((format!("its own style {s}"), INKSCAPE_LOOP.replacen(outlet, &format!("style=\"fill:#cccccc;stroke:#000000;stroke-width:0.264583;{s}\"\n         id=\"outlet-1\""), 1), element("<rect> `outlet-1`")));
        cases.push((format!("its group's style {s}"), INKSCAPE_LOOP.replacen(g1_open, &format!("<g\n       id=\"g1\" style=\"{s}\"\n       inkscape:label=\"Outlets\">"), 1), element("<g> `g1`")));
        cases.push((format!("two groups up, style {s}"), wrap(g1_at, g1_end, &format!("style=\"{s}\"")), element("<g> `hid`")));
        cases.push((format!("the path's own style {s}"), INKSCAPE_LOOP.replacen(loop_style, &format!("stroke-opacity:1;{s}\"\n       d=\"M 80,40"), 1), path("<path> `loop`")));
        cases.push((format!("the path's group's style {s}"), wrap(loop_at, loop_end, &format!("style=\"{s}\"")), path("<g> `hid`")));
    }
    for a in attributes {
        cases.push((format!("its own {a}"), INKSCAPE_LOOP.replacen("id=\"outlet-1\"", &format!("id=\"outlet-1\" {a}"), 1), element("<rect> `outlet-1`")));
        cases.push((format!("its group's {a}"), INKSCAPE_LOOP.replacen(g1_open, &format!("<g\n       id=\"g1\" {a}\n       inkscape:label=\"Outlets\">"), 1), element("<g> `g1`")));
        cases.push((format!("two groups up, {a}"), wrap(g1_at, g1_end, a), element("<g> `hid`")));
        cases.push((format!("the path's own {a}"), INKSCAPE_LOOP.replacen("id=\"loop\"", &format!("id=\"loop\" {a}"), 1), path("<path> `loop`")));
        cases.push((format!("the path's group's {a}"), wrap(loop_at, loop_end, a), path("<g> `hid`")));
    }
    for (what, svg, want) in cases {
        let mut hidden = example();
        assert!(svg != INKSCAPE_LOOP, "{what}");
        hidden.svg = svg;
        assert_eq!(binding_refusal(&hidden), want, "{what}");
    }
    // Shown however its style spells it: `display` other than `none` loads.
    for s in ["display:inline", "display:block", "display:none-ish"] {
        let mut shown = example();
        shown.svg = INKSCAPE_LOOP.replacen(g1_open, &format!("<g\n       id=\"g1\" style=\"{s}\"\n       inkscape:label=\"Outlets\">"), 1);
        assert!(outcome(&shown).is_ok(), "{s}: {:?}", outcome(&shown).err());
    }
    // The whole plant layer hidden: the first refusal the loop's (its markers read before the
    // objects' places), exactly.
    let mut lost = example();
    lost.svg = INKSCAPE_LOOP.replacen("id=\"layer1\"\n     transform=\"translate(12.5,-4)\"\n     style=\"display:inline\"", "id=\"layer1\"\n     transform=\"translate(12.5,-4)\"\n     style=\"display:none\"", 1);
    assert!(lost.svg != INKSCAPE_LOOP);
    assert_eq!(binding_refusal(&lost), path("<g> `layer1`"));
}

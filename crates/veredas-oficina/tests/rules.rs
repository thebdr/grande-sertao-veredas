//! The capture-rule tester (C-263), driven through the window as a person drives it: the
//! project's rules listed and one picked, changed or typed anew, judged by portal's own project
//! reader (a refusal in portal's words, the same as its reader gives for the project holding that
//! rule), and tried on lines typed as a log's and on the trail's newest lines as they arrive, over
//! a real portal instance of the project (its executable beside Oficina's).

use crate::common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::{Shell, X};
use serde_json::{Value, json};

const PANE: &str = "oficina/rulesPane";

fn item(name: &str) -> String {
    format!("{PANE}/{name}")
}

/// The project's head and logs: `plant` stamped by its timestamp rule, `other` with none.
const LOGS: &str = r#"format = "veredas-project"
version = 1
name = "the rules"

[[log]]
id = "plant"
file = "plant.log"
timestamp = { pattern = '^(?P<ts>\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}(?:\.\d+)?)', formats = ["%Y-%m-%d %H:%M:%S%.f"] }

[[log]]
id = "other"
file = "other.log"
"#;

/// Two rules: one keyed by its sensor, with an int, an optional float, a time and a text; one
/// scoped to `other`.
const RULES: &str = r#"
[[rule]]
name = "readings"
pattern = '(?P<sensor>s\d+) count=(?P<count>\S+)(?: ratio=(?P<ratio>\S+))? at=(?P<at>\S+ \S+) (?P<msg>.*)$'
key = "sensor"
types = { count = "int", ratio = "float", at = "time" }

[[rule]]
name = "words"
pattern = '^(?P<word>[a-z]+)$'
scope = "other"
"#;

fn portal() {
    let exe = Path::new(env!("CARGO_BIN_EXE_veredas-oficina")).with_file_name(if cfg!(windows) { "veredas-portal.exe" } else { "veredas-portal" });
    assert!(exe.is_file(), "portal's executable is not built beside Oficina's ({}): cargo build -p veredas-portal --bin veredas-portal", exe.display());
}

fn append(log: &Path, lines: &[String]) {
    let mut f = std::fs::OpenOptions::new().append(true).open(log).expect("the log");
    for l in lines {
        f.write_all(l.as_bytes()).expect("a line");
        f.write_all(b"\n").expect("its end");
    }
    f.flush().expect("flushed");
}

struct Project {
    dir: tempfile::TempDir,
    home: tempfile::TempDir,
}

impl Project {
    /// A project folder whose project file is `text` (none if `None`), with its two logs empty.
    fn new(text: Option<&str>) -> Project {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
        if let Some(text) = text {
            std::fs::write(dir.path().join("project.toml"), text).expect("the project");
        }
        std::fs::write(dir.path().join("plant.log"), "").expect("a log");
        std::fs::write(dir.path().join("other.log"), "").expect("a log");
        Project { dir, home: tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home") }
    }

    fn start(&self) -> Shell {
        let cache = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache"))).expect("a cache folder");
        let (home, cache) = (self.home.path().display().to_string(), cache.display().to_string());
        Shell::start(&[self.dir.path().to_str().expect("a UTF-8 path")], &[("HOME", &home), ("XDG_CACHE_HOME", &cache)])
    }

    /// What portal's own project reader says of the project's logs holding `rule` alone.
    fn portal_says(&self, rule: &str) -> String {
        match veredas_portal::project::load(&format!("{LOGS}\n{rule}"), self.dir.path()) {
            Ok(_) => "taken".to_string(),
            Err(e) => e.to_string(),
        }
    }
}

fn lists(shell: &Shell) -> Value {
    serde_json::from_str(shell.invoke(PANE, "listsJson", &[]).str()).expect("the lists")
}

fn outcome(shell: &Shell) -> Value {
    serde_json::from_str(&shell.property(PANE, "outcome")).expect("the outcome")
}

/// The rules shown and read, as a person clicks "Read the rules" in the Rules tab.
fn read_rules(shell: &Shell) {
    shell.invoke("oficina/area", "showRules", &[]);
    shell.click(&item("readRules"));
}

/// The outcome once `ok` holds for its rows, read again for up to a minute (lines reach the trail
/// through portal's instance); the rows.
fn rows_until(shell: &Shell, ok: impl Fn(&[Value]) -> bool, what: &str) -> Vec<Value> {
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        let rows = outcome(shell).as_array().cloned().unwrap_or_default();
        if ok(&rows) {
            return rows;
        }
        assert!(Instant::now() < until, "{what}: {} rows, the totals {:?}", rows.len(), shell.property(&item("ruleTotals"), "text"));
        std::thread::sleep(Duration::from_millis(200));
    }
}

const TYPED: [&str; 3] = [
    "2026-12-10 13:06:00.250 s1 count=42 ratio=0.5 at=2026-12-10 13:05:59 hello <b>x</b>",
    "2026-12-10 13:06:01 s2 count=4x2 at=2026-12-10 99:00:00 bad",
    "no stamp here",
];

fn row(line: &str, log: &str, stamp: &str, verdict: &str, key: &str, groups: &[(&str, &str)]) -> Value {
    json!({ "line": line, "log": log, "stamp": stamp, "verdict": verdict, "key": key, "groups": groups.iter().map(|(w, k)| json!([w, k])).collect::<Vec<_>>() })
}

#[test]
fn a_project_rule_picked_is_tried_on_lines_typed_and_follows_each_change() {
    let project = Project::new(Some(&format!("{LOGS}{RULES}")));
    let shell = project.start();
    read_rules(&shell);
    shell.expect(&item("rulesStatus"), "text", "2 capture rules in project.toml", "the rules counted");
    shell.expect_value(|| lists(&shell), &json!({ "rules": ["readings", "words"], "logs": ["plant", "other"], "groups": [] }), "the rules and the logs listed");

    // Picked: its fields as the file writes them, its groups as the pattern names them.
    shell.act(PANE, "pickRule", &[X::Int(0)]);
    shell.expect(&item("ruleName"), "text", "readings", "the name");
    shell.expect(&item("rulePattern"), "text", r"(?P<sensor>s\d+) count=(?P<count>\S+)(?: ratio=(?P<ratio>\S+))? at=(?P<at>\S+ \S+) (?P<msg>.*)$", "the pattern");
    shell.expect(&item("ruleKey"), "displayText", "sensor", "the key group");
    shell.expect(&item("ruleScope"), "displayText", "every log", "no scope");
    shell.expect_value(|| lists(&shell)["groups"].clone(), &json!(["sensor", "count", "ratio", "at", "msg"]), "the groups in the pattern's order");
    shell.expect(&item("ruleType_count"), "displayText", "int", "a group's type");
    shell.expect(&item("ruleType_msg"), "displayText", "text", "a group with no type: text");
    shell.expect(&item("ruleRefusal"), "text", "", "portal took it");

    // Lines typed, as the plant's: each one's stamp by the plant's timestamp rule, the time group
    // read by its formats.
    shell.act(PANE, "useTyped", &[X::Int(0)]);
    shell.set_property(&item("typedLines"), "text", &TYPED.join("\n"));
    let plant = json!([
        row(TYPED[0], "plant", "2026-12-10 13:06:00.250", "matched", "key s1", &[("count = 42", "value"), ("ratio = 0.5", "value"), ("at = 2026-12-10 13:05:59", "value"), ("msg = \"hello <b>x</b>\"", "value")]),
        row(TYPED[1], "plant", "2026-12-10 13:06:01.000", "matched", "key s2", &[("count: \"4x2\" refused as int", "refused"), ("ratio absent", "absent"), ("at: \"2026-12-10 99:00:00\" refused as time", "refused"), ("msg = \"bad\"", "value")]),
        row(TYPED[2], "plant", "no stamp", "no match", "", &[]),
    ]);
    shell.expect_value(|| outcome(&shell), &plant, "each line's match, key and values");
    shell.expect(&item("ruleTotals"), "text", "3 lines tried, 2 matched, 2 values refused", "the totals");
    // The rows drawn as the outcome says, markup as its characters.
    shell.expect_value(
        || {
            shell.invoke(PANE, "describeRows", &[]);
            serde_json::from_str::<Value>(&shell.property(PANE, "drawnJson")).expect("the rows drawn")
        },
        &json!([
            ["matched", "plant", "2026-12-10 13:06:00.250", TYPED[0], "key s1", "count = 42", "ratio = 0.5", "at = 2026-12-10 13:05:59", "msg = \"hello <b>x</b>\""],
            ["matched", "plant", "2026-12-10 13:06:01.000", TYPED[1], "key s2", "count: \"4x2\" refused as int", "ratio absent", "at: \"2026-12-10 99:00:00\" refused as time", "msg = \"bad\""],
            ["no match", "plant", "no stamp", TYPED[2], ""],
        ]),
        "the rows drawn",
    );

    // The same lines as the other log's, which has no timestamp rule: no stamp, and every time
    // value refused, as portal does.
    shell.act(PANE, "useTyped", &[X::Int(1)]);
    shell.expect_value(
        || outcome(&shell),
        &json!([
            row(TYPED[0], "other", "no stamp", "matched", "key s1", &[("count = 42", "value"), ("ratio = 0.5", "value"), ("at: \"2026-12-10 13:05:59\" refused as time", "refused"), ("msg = \"hello <b>x</b>\"", "value")]),
            row(TYPED[1], "other", "no stamp", "matched", "key s2", &[("count: \"4x2\" refused as int", "refused"), ("ratio absent", "absent"), ("at: \"2026-12-10 99:00:00\" refused as time", "refused"), ("msg = \"bad\"", "value")]),
            row(TYPED[2], "other", "no stamp", "no match", "", &[]),
        ]),
        "the other log's lines",
    );
    shell.expect(&item("ruleTotals"), "text", "3 lines tried, 2 matched, 3 values refused", "a time with no formats refused");

    // Changed and tried at once: a type, the key, the scope.
    shell.act(PANE, "useTyped", &[X::Int(0)]);
    shell.expect_value(|| outcome(&shell), &plant, "the plant's again");
    shell.act(PANE, "setType", &[X::Str("count".into()), X::Str("text".into())]);
    shell.expect_value(|| outcome(&shell)[1]["groups"][0].clone(), &json!(["count = \"4x2\"", "value"]), "count read as text");
    shell.expect(&item("ruleTotals"), "text", "3 lines tried, 2 matched, 1 value refused", "one refusal fewer");
    shell.act(PANE, "setKey", &[X::Str(String::new())]);
    shell.expect_value(
        || outcome(&shell)[0].clone(),
        &row(TYPED[0], "plant", "2026-12-10 13:06:00.250", "matched", "", &[("sensor = \"s1\"", "value"), ("count = \"42\"", "value"), ("ratio = 0.5", "value"), ("at = 2026-12-10 13:05:59", "value"), ("msg = \"hello <b>x</b>\"", "value")]),
        "no key: the sensor a value",
    );
    shell.act(PANE, "setScope", &[X::Str("other".into())]);
    shell.expect_value(
        || outcome(&shell),
        &json!(TYPED.iter().map(|l| row(l, "plant", if l.starts_with("2026") { if l.contains(".250") { "2026-12-10 13:06:00.250" } else { "2026-12-10 13:06:01.000" } } else { "no stamp" }, "passed over", "", &[])).collect::<Vec<_>>()),
        "scoped to the other log, the plant's lines passed over",
    );
    shell.expect(&item("ruleTotals"), "text", "0 lines tried, 0 matched, 0 values refused; 3 lines of other logs passed over", "none tried");

    // The scoped rule of the file, on the other log's lines.
    shell.act(PANE, "pickRule", &[X::Int(1)]);
    shell.expect(&item("ruleScope"), "displayText", "other", "its scope");
    shell.expect(&item("ruleKey"), "displayText", "no key", "no key");
    shell.expect(&item("ruleTotals"), "text", "0 lines tried, 0 matched, 0 values refused; 3 lines of other logs passed over", "the plant's lines passed over");
    shell.act(PANE, "useTyped", &[X::Int(1)]);
    shell.set_property(&item("typedLines"), "text", "alpha\nBeta\ngamma\n");
    shell.expect_value(
        || outcome(&shell),
        &json!([
            row("alpha", "other", "no stamp", "matched", "", &[("word = \"alpha\"", "value")]),
            row("Beta", "other", "no stamp", "no match", "", &[]),
            row("gamma", "other", "no stamp", "matched", "", &[("word = \"gamma\"", "value")]),
        ]),
        "the other log's lines tried",
    );
    shell.expect(&item("ruleTotals"), "text", "3 lines tried, 2 matched, 0 values refused", "two matched");
    // Nothing typed: nothing to try.
    shell.set_property(&item("typedLines"), "text", "");
    shell.expect(&item("ruleTotals"), "text", "no line to try", "an empty text");
    assert_eq!(std::fs::read_to_string(project.dir.path().join("project.toml")).expect("the project"), format!("{LOGS}{RULES}"), "nothing written");
    assert_eq!(shell.errors(), Vec::<String>::new());
}

/// A rule typed anew, field by field as a person types it: name, pattern, then the scope, the key
/// and a type picked.
fn type_rule(shell: &Shell, name: &str, pattern: &str, scope: &str, key: &str, types: &[(&str, &str)]) {
    shell.act(PANE, "newRule", &[]);
    shell.retype(&item("ruleName"), name);
    shell.retype(&item("rulePattern"), pattern);
    shell.act(PANE, "setScope", &[X::Str(scope.into())]);
    shell.act(PANE, "setKey", &[X::Str(key.into())]);
    for (group, kind) in types {
        shell.act(PANE, "setType", &[X::Str((*group).into()), X::Str((*kind).into())]);
    }
}

#[test]
fn a_rule_portal_refuses_is_said_in_portal_s_words_and_nothing_is_tried() {
    let project = Project::new(Some(&format!("{LOGS}{RULES}")));
    let shell = project.start();
    read_rules(&shell);
    shell.expect(&item("rulesStatus"), "text", "2 capture rules in project.toml", "read");
    shell.act(PANE, "useTyped", &[X::Int(0)]);
    shell.set_property(&item("typedLines"), "text", "s1 7 x\ns2 8 y");

    // Each refusal, typed as a person types the rule, equal to what portal's reader says of the
    // project holding it; its words pinned here too, the groups following the pattern all along.
    let cases: [(&str, &str, &str, &str, &[(&str, &str)], &str, &str, Value); 8] = [
        ("Bad", r"(?P<a>s\d) (?P<b>\d)", "", "", &[], "name = \"Bad\"\npattern = '(?P<a>s\\d) (?P<b>\\d)'", "rule `Bad`: the name must start with a lowercase letter or `_`", json!(["a", "b"])),
        ("bad", r"(?P<a>s\d", "", "", &[], "name = \"bad\"\npattern = '(?P<a>s\\d'", "rule `bad`: rule `bad`: regex parse error:", json!([])),
        ("bad", "s1", "", "", &[], "name = \"bad\"\npattern = 's1'", "rule `bad`: rule `bad`: the pattern has no named groups, so nothing to capture", json!([])),
        ("bad", r"(?=s)(?P<a>s\d)", "", "", &[], "name = \"bad\"\npattern = '(?=s)(?P<a>s\\d)'", "rule `bad`: rule `bad`: regex parse error:", json!([])),
        ("bad", r"(?P<a>s\d) (?P<b>\d)", "", "ghost", &[], "name = \"bad\"\npattern = '(?P<a>s\\d) (?P<b>\\d)'\nkey = \"ghost\"", "rule `bad`: rule `bad`: key group `ghost` is not a named group of the pattern", json!(["a", "b"])),
        ("bad", r"(?P<a>s\d) (?P<b>\d)", "nowhere", "", &[], "name = \"bad\"\npattern = '(?P<a>s\\d) (?P<b>\\d)'\nscope = \"nowhere\"", "rule `bad`: the scope `nowhere` is no log of this project", json!(["a", "b"])),
        ("bad", r"(?P<a>s\d) (?P<b>\d)", "", "", &[("b", "integer")], "name = \"bad\"\npattern = '(?P<a>s\\d) (?P<b>\\d)'\ntypes = { b = \"integer\" }", "rule `bad`: group `b`: unknown type `integer` (int, float, text or time)", json!(["a", "b"])),
        ("bad", r"(?P<a>s\d) (?P<Count>\d)", "", "", &[], "name = \"bad\"\npattern = '(?P<a>s\\d) (?P<Count>\\d)'", "rule `bad`: group `Count`: the name must start with a lowercase letter or `_`", json!(["a", "Count"])),
    ];
    for (name, pattern, scope, key, types, file_rule, words, groups) in cases {
        type_rule(&shell, name, pattern, scope, key, types);
        let portal = project.portal_says(&format!("[[rule]]\n{file_rule}\n"));
        assert!(portal.starts_with(words), "portal's own words for {name} {pattern}: {portal}");
        shell.expect(&item("ruleRefusal"), "text", &portal, &format!("{pattern}: portal's words"));
        shell.expect_value(|| outcome(&shell), &json!([]), "nothing tried");
        shell.expect(&item("ruleTotals"), "text", "", "no totals");
        shell.expect_value(|| lists(&shell)["groups"].clone(), &groups, "the groups as the pattern names them");
    }

    // Put right: the refusal gone and the lines tried.
    type_rule(&shell, "fine", r"(?P<a>s\d) (?P<b>\d)", "", "a", &[("b", "int")]);
    assert_eq!(project.portal_says("[[rule]]\nname = \"fine\"\npattern = '(?P<a>s\\d) (?P<b>\\d)'\nkey = \"a\"\ntypes = { b = \"int\" }\n"), "taken");
    shell.expect(&item("ruleRefusal"), "text", "", "taken");
    shell.expect_value(
        || outcome(&shell),
        &json!([
            row("s1 7 x", "plant", "no stamp", "matched", "key s1", &[("b = 7", "value")]),
            row("s2 8 y", "plant", "no stamp", "matched", "key s2", &[("b = 8", "value")]),
        ]),
        "the lines tried",
    );
    assert_eq!(shell.errors(), Vec::<String>::new());
}

#[test]
fn a_project_portal_refuses_or_none_is_said_and_its_rules_still_listed() {
    // A log whose timestamp rule portal refuses: the rules listed all the same, every rule refused
    // with the project's own refusal.
    let broken = format!("{}{RULES}", LOGS.replace(r"(?:\.\d+)?)'", r"(?:\.\d+)?'"));
    let project = Project::new(Some(&broken));
    let Err(refused) = veredas_portal::project::load(&broken, project.dir.path()) else { panic!("portal refuses the project") };
    let portal = refused.to_string();
    assert!(portal.starts_with("log `plant`: timestamp: "), "{portal}");
    let shell = project.start();
    read_rules(&shell);
    shell.expect(&item("rulesStatus"), "text", &format!("project.toml: {portal}"), "portal's words");
    shell.expect_value(|| lists(&shell), &json!({ "rules": ["readings", "words"], "logs": [], "groups": [] }), "the rules listed, no log");
    shell.act(PANE, "pickRule", &[X::Int(0)]);
    shell.expect(&item("ruleRefusal"), "text", &portal, "the rule refused with the project");
    shell.expect_value(|| outcome(&shell), &json!([]), "nothing tried");
    drop(shell);

    // No project file in the folder.
    let none = Project::new(None);
    let shell = none.start();
    read_rules(&shell);
    shell.expect(&item("rulesStatus"), "text", &format!("no project file (a TOML file stamped veredas-project) in {}", none.dir.path().display()), "no project");
    shell.expect_value(|| lists(&shell), &json!({ "rules": [], "logs": [], "groups": [] }), "nothing listed");
    assert_eq!(shell.errors(), Vec::<String>::new());
}

#[test]
fn the_trail_s_newest_lines_are_tried_again_as_they_arrive() {
    portal();
    let project = Project::new(Some(&format!("{LOGS}{RULES}")));
    let shell = project.start();
    shell.wait_for("oficina/trailLogs", "enabled", "true");
    shell.click("oficina/trailLogs");
    read_rules(&shell);
    shell.act(PANE, "pickRule", &[X::Int(0)]);
    shell.expect(&item("ruleRefusal"), "text", "", "taken");

    // 230 lines of the plant: the newest 200 tried, in order, the last drawn with its escape as a
    // picture.
    let mut lines: Vec<String> = (1..=229).map(|n| format!("2026-12-10 13:00:00 s{n} count={n} at=2026-12-10 13:00:00 note {n}")).collect();
    lines.push("2026-12-10 13:00:00 s230 count=230 at=2026-12-10 13:00:00 \u{1b}[31mred".to_string());
    append(&project.dir.path().join("plant.log"), &lines);
    let rows = rows_until(&shell, |rows| rows.len() == 200 && rows.last().is_some_and(|r| r["line"].as_str().is_some_and(|l| l.contains("s230"))), "the newest 200 of the plant");
    let expected: Vec<String> = lines[30..].iter().map(|l| l.replace('\u{1b}', "\u{241b}")).collect();
    assert_eq!(rows.iter().map(|r| r["line"].as_str().unwrap_or_default().to_string()).collect::<Vec<_>>(), expected, "lines 31 to 230, the escape drawn");
    // Every group of the rule said, in the pattern's order: the optional ratio absent said so.
    assert_eq!(rows[0], row(&expected[0], "plant", "2026-12-10 13:00:00.000", "matched", "key s31", &[("count = 31", "value"), ("ratio absent", "absent"), ("at = 2026-12-10 13:00:00", "value"), ("msg = \"note 31\"", "value")]));
    assert_eq!(rows[199]["groups"][3], json!(["msg = \"\u{241b}[31mred\"", "value"]));
    shell.expect(&item("ruleTotals"), "text", "200 lines tried, 200 matched, 0 values refused", "the totals");

    // Three lines of the other log arrive: tried with the plant's newest.
    append(&project.dir.path().join("other.log"), &["alpha".to_string(), "Beta".to_string(), "gamma".to_string()]);
    let rows = rows_until(&shell, |rows| rows.len() == 200 && rows.iter().filter(|r| r["log"] == "other").count() == 3, "the other log's three among the newest");
    assert_eq!(rows.iter().filter(|r| r["log"] == "other").map(|r| (r["line"].clone(), r["verdict"].clone(), r["stamp"].clone())).collect::<Vec<_>>(), [("alpha", "no match", "no stamp"), ("Beta", "no match", "no stamp"), ("gamma", "no match", "no stamp")].map(|(l, v, s)| (json!(l), json!(v), json!(s))));
    shell.expect(&item("ruleTotals"), "text", "200 lines tried, 197 matched, 0 values refused", "the other log's lines tried too");

    // The rule scoped to the other log: the plant's passed over.
    shell.act(PANE, "pickRule", &[X::Int(1)]);
    shell.expect(&item("ruleTotals"), "text", "3 lines tried, 2 matched, 0 values refused; 197 lines of other logs passed over", "scoped");
    assert_eq!(shell.errors(), Vec::<String>::new());
}

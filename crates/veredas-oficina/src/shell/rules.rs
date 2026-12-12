//! The capture-rule tester (C-263): the Rules pane's object. It reads the project's capture rules
//! as its file holds them; it has portal's own project reader judge a rule, picked, changed or
//! typed anew, as the project would hold it (the project's text with that rule in place of its
//! rules), so a refusal is portal's own, in portal's words; and it applies the rule as a session
//! does (portal's `CaptureRule`, each log's time formats) to the trail's newest lines, or to lines
//! typed read as a log's (its stamps by the log's timestamp rule). Nothing is written and no
//! session is started.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::pin::Pin;

use cxx_qt::CxxQtType;
use cxx_qt_lib::{QString, QStringList};
use serde_json::{Value as Json, json};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};
use veredas_portal::opc::parse_type;
use veredas_portal::project::{self, LogSourceConfig, Project};
use veredas_portal::{CaptureRule, LineEvent, SeriesType, SourceId, TimestampExtractor, TimestampSpec, Value, named_groups};

use super::link;
use crate::rules::{Got, Group, Key, NEWEST, Tried, Yield, rows_json, totals, typed};

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, status)]
        #[qproperty(QStringList, rules)]
        #[qproperty(QStringList, logs)]
        #[qproperty(QStringList, groups)]
        #[qproperty(QString, refusal)]
        #[qproperty(QString, totals)]
        #[qproperty(QString, outcome)]
        #[qproperty(i32, tries)]
        type RuleTester = super::RuleTesterRust;

        /// Read the project in `folder` (its TOML file stamped `veredas-project` at the folder's
        /// root): its capture rules as the file holds them, and its logs as portal's reader reads
        /// them; whether it could (if not, `status` says why).
        #[qinvokable]
        fn read(self: Pin<&mut RuleTester>, folder: &QString) -> bool;
        /// The project's rule at `index` as JSON, each field as the file writes it: `{"name",
        /// "pattern", "scope", "key", "types": {group: type}}`; `{}` for no such rule.
        #[qinvokable]
        #[cxx_name = "ruleAt"]
        fn rule_at(self: &RuleTester, index: i32) -> QString;
        /// The rule with these fields (`scope` and `key` empty for none, `types` a JSON object of a
        /// group's name to its type's word), judged by portal's project reader in the project read
        /// last; whether portal took it (if not, `refusal` holds portal's words and nothing is
        /// tried). `groups` follows the pattern either way; the lines held are tried again.
        #[qinvokable]
        fn compile(self: Pin<&mut RuleTester>, name: &QString, pattern: &QString, scope: &QString, key: &QString, types: &QString) -> bool;
        /// Try the rule on the trail's lines, JSON `[[log, text, stamp in ms or null], ...]` in
        /// the trail's order (its newest 200 tried, if more).
        #[qinvokable]
        #[cxx_name = "tryTrail"]
        fn try_trail(self: Pin<&mut RuleTester>, lines: &QString);
        /// Try the rule on `text`'s lines, read as lines of the log `log`: each one's stamp read by
        /// that log's timestamp rule, as portal reads a stream.
        #[qinvokable]
        #[cxx_name = "tryTyped"]
        fn try_typed(self: Pin<&mut RuleTester>, text: &QString, log: &QString);
    }
}

/// A rule's fields as the project file writes them.
#[derive(Clone, Debug, Default)]
struct Fields {
    name: String,
    pattern: String,
    scope: String,
    key: String,
    types: BTreeMap<String, String>,
}

/// A rule portal took: as it applies it, the same rule with every group read as text (a group's
/// text, beside the value its type made of it), and the project's logs as portal read them.
struct Compiled {
    rule: CaptureRule,
    texts: CaptureRule,
    logs: Vec<LogSourceConfig>,
}

/// A line held to be tried.
struct Held {
    log: String,
    text: String,
    stamp_ms: Option<i64>,
}

#[derive(Default)]
pub struct RuleTesterRust {
    status: QString,
    rules: QStringList,
    logs: QStringList,
    groups: QStringList,
    refusal: QString,
    totals: QString,
    outcome: QString,
    tries: i32,
    /// The project's file, its folder and its text, as read last.
    file: Option<(PathBuf, PathBuf, String)>,
    /// The project's rules as its file holds them.
    held: Vec<Fields>,
    /// The project's logs as portal's reader read them, the rules left out.
    project_logs: Vec<LogSourceConfig>,
    compiled: Option<Compiled>,
    lines: Vec<Held>,
}

fn qs(s: &str) -> QString {
    QString::from(s)
}

fn list(items: impl IntoIterator<Item = impl AsRef<str>>) -> QStringList {
    items.into_iter().map(|s| qs(s.as_ref())).collect()
}

/// A TOML value as the pane shows a field: a string as itself, anything else as its TOML text.
fn field(item: Option<&Item>) -> String {
    match item {
        None => String::new(),
        Some(item) => match item.as_str() {
            Some(s) => s.to_string(),
            None => item.to_string().trim().to_string(),
        },
    }
}

/// The project's rules as its file holds them, in order: an array of `[[rule]]` tables, or an
/// inline array of tables.
fn rules_held(doc: &DocumentMut) -> Vec<Fields> {
    let tables: Vec<Table> = match doc.get("rule") {
        Some(Item::ArrayOfTables(a)) => a.iter().cloned().collect(),
        Some(Item::Value(v)) => v.as_array().map(|a| a.iter().filter_map(|t| t.as_inline_table().map(|t| t.clone().into_table())).collect()).unwrap_or_default(),
        _ => Vec::new(),
    };
    tables
        .iter()
        .map(|t| {
            let types = t
                .get("types")
                .and_then(|i| i.as_table_like())
                .map(|types| types.iter().map(|(g, ty)| (g.to_string(), field(Some(ty)))).collect())
                .unwrap_or_default();
            Fields { name: field(t.get("name")), pattern: field(t.get("pattern")), scope: field(t.get("scope")), key: field(t.get("key")), types }
        })
        .collect()
}

/// The project's text with `rule` in place of its rules (none left with `None`), read by portal's
/// project reader: the project portal would hold, or its refusal in portal's words.
fn judged(text: &str, base: &Path, rule: Option<Table>) -> Result<Project, String> {
    let Ok(mut doc) = text.parse::<DocumentMut>() else {
        // Not TOML: portal says so in its own words.
        return project::load(text, base).map_err(|e| e.to_string());
    };
    doc.remove("rule");
    if let Some(rule) = rule {
        let mut rules = ArrayOfTables::new();
        rules.push(rule);
        doc.insert("rule", Item::ArrayOfTables(rules));
    }
    project::load(&doc.to_string(), base).map_err(|e| e.to_string())
}

/// A rule's fields as the project file would write them: the scope and the key left out when
/// empty, and each group's type.
fn rule_table(f: &Fields) -> Table {
    let mut t = Table::new();
    t.insert("name", value(f.name.as_str()));
    t.insert("pattern", value(f.pattern.as_str()));
    if !f.scope.is_empty() {
        t.insert("scope", value(f.scope.as_str()));
    }
    if !f.key.is_empty() {
        t.insert("key", value(f.key.as_str()));
    }
    if !f.types.is_empty() {
        let mut types = Table::new();
        for (group, ty) in &f.types {
            types.insert(group, value(ty.as_str()));
        }
        t.insert("types", Item::Table(types));
    }
    t
}

/// The rule portal's reader took, compiled as a session compiles it: a type left empty is text.
fn compiled(project: Project) -> Result<Compiled, String> {
    let Some(cfg) = project.rules.first() else {
        return Err("portal's reader kept no rule".to_string());
    };
    let mut types: HashMap<String, SeriesType> = HashMap::new();
    for (group, ty) in &cfg.types {
        let t = match ty.trim() {
            "" => SeriesType::Text,
            t => parse_type(t).ok_or_else(|| format!("rule `{}`: group `{group}`: unknown type `{t}`", cfg.name))?,
        };
        types.insert(group.clone(), t);
    }
    let scope = cfg.scope.as_deref().map(SourceId::new);
    let rule = CaptureRule::new(&cfg.name, &cfg.pattern, scope.clone(), &types, cfg.key.as_deref()).map_err(|e| e.to_string())?;
    let texts = CaptureRule::new(&cfg.name, &cfg.pattern, scope, &HashMap::new(), None).map_err(|e| e.to_string())?;
    Ok(Compiled { rule, texts, logs: project.logs })
}

/// A log's formats for its time groups, as a session hands them to a rule: its timestamp rule's,
/// none without one.
fn formats_of(logs: &[LogSourceConfig], log: &str) -> Vec<String> {
    logs.iter().find(|l| l.id == log).and_then(|l| l.timestamp.as_ref()).map(|t| t.formats.iter().map(|f| f.trim().to_string()).collect()).unwrap_or_default()
}

/// What the rule made of one line.
fn tried(c: &Compiled, line: &Held) -> Tried {
    let got = if c.rule.scope().is_some_and(|s| s.as_str() != line.log) {
        Yield::PassedOver
    } else {
        let ev = LineEvent { source: SourceId::new(&line.log), seq: 0, arrival_unix_ms: 0, parsed_ts: None, line: line.text.clone() };
        let out = c.rule.apply(&ev, &formats_of(&c.logs, &line.log));
        if !out.matched {
            Yield::Missed
        } else {
            let texts = c.texts.apply(&ev, &[]);
            let text_of = |group: &str| {
                texts.samples.iter().find(|s| s.series.as_ref() == group).and_then(|s| match &s.value {
                    Value::Text(t) => Some(t.to_string()),
                    _ => None,
                })
            };
            let key = match (c.rule.key_group(), &out.key) {
                (None, _) => Key::NoGroup,
                (Some(_), None) => Key::Absent,
                (Some(_), Some(k)) => Key::Is(k.to_string()),
            };
            let groups = c
                .rule
                .series()
                .map(|(group, ty)| {
                    let made = out.samples.iter().find(|s| s.series.as_ref() == group).map(|s| s.value.to_string());
                    Group { name: group.to_string(), kind: ty.to_string(), got: Got::of(text_of(group).as_deref(), made, ty == SeriesType::Text) }
                })
                .collect();
            Yield::Matched { key, groups }
        }
    };
    Tried { log: line.log.clone(), text: line.text.clone(), stamp_ms: line.stamp_ms, got }
}

impl qobject::RuleTester {
    fn read(mut self: Pin<&mut Self>, folder: &QString) -> bool {
        let folder = PathBuf::from(folder.to_string());
        let read = link::project_in(&folder).and_then(|file| {
            let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            Ok((file, text))
        });
        let (file, text) = match read {
            Ok(read) => read,
            Err(why) => {
                self.as_mut().rust_mut().file = None;
                self.as_mut().rust_mut().held = Vec::new();
                self.as_mut().rust_mut().project_logs = Vec::new();
                self.as_mut().set_rules(QStringList::default());
                self.as_mut().set_logs(QStringList::default());
                self.as_mut().set_status(qs(&why));
                return false;
            }
        };
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let held = text.parse::<DocumentMut>().map(|doc| rules_held(&doc)).unwrap_or_default();
        // The logs as portal reads the project with no rule: a rule portal refuses is still listed,
        // to be picked and tried, its refusal said then.
        let (logs, refused) = match judged(&text, &folder, None) {
            Ok(project) => (project.logs, None),
            Err(why) => (Vec::new(), Some(why)),
        };
        let names: Vec<&str> = held.iter().map(|f| f.name.as_str()).collect();
        self.as_mut().set_rules(list(&names));
        self.as_mut().set_logs(list(logs.iter().map(|l| l.id.as_str())));
        let status = match &refused {
            Some(why) => format!("{name}: {why}"),
            None if held.is_empty() => format!("{name} holds no capture rule"),
            None if held.len() == 1 => format!("1 capture rule in {name}"),
            None => format!("{} capture rules in {name}", held.len()),
        };
        self.as_mut().set_status(qs(&status));
        self.as_mut().rust_mut().held = held;
        self.as_mut().rust_mut().project_logs = logs;
        self.as_mut().rust_mut().file = Some((file, folder, text));
        refused.is_none()
    }

    fn rule_at(&self, index: i32) -> QString {
        let Some(f) = usize::try_from(index).ok().and_then(|i| self.held.get(i)) else {
            return qs("{}");
        };
        let rule = json!({ "name": f.name, "pattern": f.pattern, "scope": f.scope, "key": f.key, "types": f.types });
        qs(&rule.to_string())
    }

    fn compile(mut self: Pin<&mut Self>, name: &QString, pattern: &QString, scope: &QString, key: &QString, types: &QString) -> bool {
        let types: BTreeMap<String, String> = match serde_json::from_str::<Json>(&types.to_string()) {
            Ok(Json::Object(map)) => map.into_iter().filter_map(|(g, t)| t.as_str().map(|t| (g, t.to_string()))).collect(),
            _ => BTreeMap::new(),
        };
        let fields = Fields { name: name.to_string(), pattern: pattern.to_string(), scope: scope.to_string(), key: key.to_string(), types };
        self.as_mut().set_groups(list(named_groups(fields.pattern.trim())));
        let taken = match &self.file {
            None => Err("no project read".to_string()),
            Some((_, folder, text)) => judged(text, folder, Some(rule_table(&fields))).and_then(compiled),
        };
        let ok = taken.is_ok();
        match taken {
            Ok(c) => {
                self.as_mut().set_refusal(QString::default());
                self.as_mut().rust_mut().compiled = Some(c);
            }
            Err(why) => {
                self.as_mut().set_refusal(qs(&why));
                self.as_mut().rust_mut().compiled = None;
            }
        }
        self.retry();
        ok
    }

    fn try_trail(mut self: Pin<&mut Self>, lines: &QString) {
        let rows: Vec<Json> = serde_json::from_str(&lines.to_string()).unwrap_or_default();
        let mut held: Vec<Held> = rows
            .iter()
            .filter_map(|r| {
                let r = r.as_array()?;
                Some(Held { log: r.first()?.as_str()?.to_string(), text: r.get(1)?.as_str()?.to_string(), stamp_ms: r.get(2).and_then(Json::as_i64) })
            })
            .collect();
        if held.len() > NEWEST {
            held.drain(..held.len() - NEWEST);
        }
        self.as_mut().rust_mut().lines = held;
        self.retry();
    }

    fn try_typed(mut self: Pin<&mut Self>, text: &QString, log: &QString) {
        let log = log.to_string();
        let spec = self.project_logs.iter().find(|l| l.id == log).and_then(|l| l.timestamp.as_ref()).and_then(|t| TimestampSpec::new(t.pattern.trim(), t.formats.iter().map(|f| f.trim().to_string())).ok());
        let mut stamps = spec.map(TimestampExtractor::new);
        let held = typed(&text.to_string())
            .into_iter()
            .map(|text| {
                let stamp_ms = stamps.as_mut().and_then(|s| s.extract(&text)).map(|t| t.and_utc().timestamp_millis());
                Held { log: log.clone(), text, stamp_ms }
            })
            .collect();
        self.as_mut().rust_mut().lines = held;
        self.retry();
    }

    /// The lines held tried with the rule portal took last; with none, nothing tried.
    fn retry(mut self: Pin<&mut Self>) {
        let (outcome, said) = match &self.compiled {
            None => ("[]".to_string(), String::new()),
            Some(c) => {
                let tried: Vec<Tried> = self.lines.iter().map(|l| tried(c, l)).collect();
                (rows_json(&tried), totals(&tried))
            }
        };
        self.as_mut().set_outcome(qs(&outcome));
        self.as_mut().set_totals(qs(&said));
        let tries = self.tries.wrapping_add(1);
        self.as_mut().set_tries(tries);
    }
}

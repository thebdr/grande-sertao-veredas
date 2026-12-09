//! The binding file (`veredas-binding` v1, `docs/binding-schema.md`): a session's objects by ID,
//! each bound to a series its project carries, with its state rules, how the layout shows it and
//! the writes it offers; the layout; the headline; the dashboards and their panels.
//!
//! Everything a binding names is checked when it loads, against the project it binds (every
//! source, series, writable tag and table) and against the layout (every marker's path), so a
//! binding that loads lights up: a misspelled series is refused with the series the source does
//! carry, never left dark (Veredas 1's lesson: naming literals shared across components must be
//! pinned, or nothing lights up).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use veredas_core::SeriesType;
use veredas_portal::CaptureRule;
use veredas_portal::project::Project;

use crate::state::{Comparand, Compare, StateClass};
use crate::svg::{self, FOLLOWABLE, Layout};

pub const FORMAT: &str = "veredas-binding";
pub const VERSION: u32 = 1;
/// What the header reader calls this file.
pub const NOUN: &str = "a binding file";

/// The longest object ID.
pub const ID_MAX: usize = 64;
/// How long a key of a keyed marker is shown after its last sample, when the object names no
/// bound of its own.
pub const KEY_FORGET_MS: u64 = 10_000;
/// The most rows a table panel shows, and the most a cells panel reads.
pub const TABLE_LIMIT_MAX: usize = 1_000;
pub const CELLS_ROWS_MAX: usize = 50_000;
/// The bins of a cells panel's distribution.
pub const CELLS_BINS: usize = 20;
/// The kinds of panel the reader takes, every other refused by name before a panel is read: the one
/// list the reader's dispatch, its refusal and the form's description (C-055) are held to.
pub const PANEL_KINDS: [&str; 8] = ["value", "trend", "bars", "timeline", "grid", "levels", "table", "cells"];

// ---- what a project carries ----------------------------------------------------------------------

/// A source of a project as a binding sees it: its kind, the series it carries with their types,
/// and, for an OPC source, the tags a rule marks writable (by node id text, as portal names them).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SourceUniverse {
    pub kind: &'static str,
    pub series: BTreeMap<String, SeriesType>,
    pub writable: BTreeSet<String>,
}

/// Everything a project carries that a binding can name: its sources with their series and
/// writable tags, and its tables with their columns (a view's are the engine's to know when the
/// session runs, so a view's columns are `None`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Universe {
    pub sources: BTreeMap<String, SourceUniverse>,
    pub tables: BTreeMap<String, Option<BTreeMap<String, SeriesType>>>,
}

/// A group's type as the session reads a capture rule's: none is text, the words in any case.
fn capture_type(text: &str) -> SeriesType {
    if text.trim().is_empty() { SeriesType::Text } else { veredas_portal::opc::parse_type(text).unwrap_or(SeriesType::Text) }
}

/// A series several parts carry (two rules, two messages) is numeric only where every one of
/// them types it so: an int and a float read as a float, anything with text or a time as text.
fn merge(series: &mut BTreeMap<String, SeriesType>, name: &str, ty: SeriesType) {
    let merged = match (series.get(name).copied(), ty) {
        (None, t) => t,
        (Some(a), b) if a == b => a,
        (Some(SeriesType::Int | SeriesType::Float), SeriesType::Int | SeriesType::Float) => SeriesType::Float,
        _ => SeriesType::Text,
    };
    series.insert(name.to_string(), merged);
}

/// The columns every base table carries beside its value columns.
fn with_reserved(columns: &[(String, SeriesType)]) -> BTreeMap<String, SeriesType> {
    let mut out: BTreeMap<String, SeriesType> = [
        ("source", SeriesType::Text),
        ("key", SeriesType::Text),
        ("index_ms", SeriesType::Int),
        ("ts", SeriesType::Time),
        ("arrival_ms", SeriesType::Int),
        ("seq", SeriesType::Int),
    ]
    .into_iter()
    .map(|(n, t)| (n.to_string(), t))
    .collect();
    for (n, t) in columns {
        out.insert(n.clone(), *t);
    }
    out
}

impl Universe {
    /// What a loaded project carries, compiled by portal's own readers as its session compiles
    /// it: a log's series are the value groups of every capture rule that reads it (its key group
    /// is no series), typed as the session types them; an OPC source's are its rules' columns
    /// (a tag's series, a bit's), and its writable tags by node id text; a channel's are its
    /// catalog messages' columns. The tables are the capture rules, the OPC rules, the messages
    /// and the views. The project compiled every part when it loaded; a part that does not
    /// compile here carries nothing to bind. No secret is needed: names are compiled, not opened.
    pub fn of(project: &Project) -> Universe {
        let mut u = Universe::default();
        for log in &project.logs {
            u.sources.insert(log.id.clone(), SourceUniverse { kind: "log", ..Default::default() });
        }
        for rule in &project.rules {
            let types: HashMap<String, SeriesType> = rule.types.iter().map(|(k, v)| (k.clone(), capture_type(v))).collect();
            let Ok(c) = CaptureRule::new(&rule.name, rule.pattern.trim(), None, &types, rule.key.as_deref().map(str::trim)) else { continue };
            let columns: Vec<(String, SeriesType)> = c.series().map(|(n, t)| (n.to_string(), t)).collect();
            let scope = rule.scope.as_deref().map(str::trim).filter(|x| !x.is_empty());
            for log in &project.logs {
                if scope.is_some_and(|x| x != log.id) {
                    continue;
                }
                if let Some(src) = u.sources.get_mut(&log.id) {
                    for (n, t) in &columns {
                        merge(&mut src.series, n, *t);
                    }
                }
            }
            u.tables.insert(rule.name.trim().to_string(), Some(with_reserved(&columns)));
        }
        let anything = |_: &str| Some(String::new());
        for opc in &project.opc {
            let mut src = SourceUniverse { kind: "opc", ..Default::default() };
            if let Ok(spec) = veredas_portal::opc::compile(opc, &anything) {
                for rule in &spec.rules {
                    let (name, columns) = veredas_portal::opc::table_of(rule);
                    for (n, t) in &columns {
                        merge(&mut src.series, n, *t);
                    }
                    u.tables.insert(name, Some(with_reserved(&columns)));
                    for tag in rule.tags.iter().filter(|t| t.writable) {
                        src.writable.insert(tag.raw.trim().to_string());
                    }
                }
            }
            u.sources.insert(opc.source_id.clone(), src);
        }
        for ch in &project.channels {
            let mut src = SourceUniverse { kind: "channel", ..Default::default() };
            if let Ok(tables) = veredas_portal::channel::check(ch) {
                for t in tables {
                    for (n, ty) in &t.columns {
                        merge(&mut src.series, n, *ty);
                    }
                    u.tables.insert(t.name.clone(), Some(with_reserved(&t.columns)));
                }
            }
            u.sources.insert(ch.source_id.clone(), src);
        }
        for (name, _) in &project.tables {
            u.tables.insert(name.clone(), None);
        }
        u
    }
}

// ---- the compiled binding ----------------------------------------------------------------------

/// A series bound: a source, a series, and the one key read when given.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SeriesBind {
    pub source: String,
    pub series: String,
    pub key: Option<String>,
}

/// How the layout shows an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    State,
    Level,
    Value,
    Move,
}

impl Show {
    pub fn name(self) -> &'static str {
        match self {
            Show::State => "state",
            Show::Level => "level",
            Show::Value => "value",
            Show::Move => "move",
        }
    }
}

/// A state rule: a comparison over the object's value, or over another series.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub compare: Compare,
    pub class: StateClass,
    pub word: String,
    /// Another series compared instead of the object's value.
    pub series: Option<SeriesBind>,
    /// That series' type, as the project types it: a text or a time is compared as text.
    pub ty: Option<SeriesType>,
}

impl Rule {
    /// The rule as a person reads it: its comparison in the object's unit (`below 98 %`), or, over
    /// another series than the object's own, that series named and its comparison bare, its unit
    /// not the object's (`plc · speed below 0.5`).
    pub fn describe(&self, own: &SeriesBind, unit: &str) -> String {
        match &self.series {
            Some(s) if s != own => format!("{} · {}{} {}", s.source, s.series, s.key.as_deref().map(|k| format!(" · {k}")).unwrap_or_default(), self.compare.describe("")),
            _ => self.compare.describe(unit),
        }
    }

    /// Whether the rule reads the object's own series (written out or left to it).
    pub fn reads_own(&self, own: &SeriesBind) -> bool {
        self.series.as_ref().is_none_or(|s| s == own)
    }
}

/// A write an object offers, posted to portal's surface by the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub label: String,
    pub source: String,
    pub tag: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub id: String,
    pub label: String,
    pub value: SeriesBind,
    pub ty: SeriesType,
    pub unit: String,
    pub decimals: Option<u8>,
    pub show: Show,
    pub range: (f64, f64),
    pub path: Option<String>,
    pub rules: Vec<Rule>,
    pub normal: String,
    pub stale_after_ms: Option<u64>,
    pub actions: Vec<Action>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aggregate {
    Mean,
    Sum,
    Count,
    Min,
    Max,
    Last,
}

impl Aggregate {
    fn parse(s: &str) -> Option<Aggregate> {
        Some(match s {
            "mean" => Aggregate::Mean,
            "sum" => Aggregate::Sum,
            "count" => Aggregate::Count,
            "min" => Aggregate::Min,
            "max" => Aggregate::Max,
            "last" => Aggregate::Last,
            _ => return None,
        })
    }
}

/// A trend's limit: a breach is a point past it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Limit {
    Above(f64),
    Below(f64),
}

/// A column of a table panel.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub name: String,
    pub label: String,
    pub bar: bool,
    pub decimals: Option<u8>,
    pub rules: Vec<Rule>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PanelKind {
    Value { object: usize, minutes: u32, target: Option<f64> },
    Trend { object: usize, minutes: u32, limit: Option<Limit> },
    Bars { object: usize, minutes: u32, bucket_minutes: u32, aggregate: Aggregate, target: Option<f64> },
    Timeline { objects: Vec<usize>, minutes: u32 },
    Grid { objects: Vec<usize> },
    Levels { objects: Vec<usize>, ticks: Vec<f64> },
    Table { table: String, columns: Vec<Column>, sort: Option<(String, bool)>, limit: usize },
    Cells { table: String, key: String, value: String, minutes: u32, bucket_minutes: u32, spread: f64 },
}

impl PanelKind {
    pub fn name(&self) -> &'static str {
        match self {
            PanelKind::Value { .. } => "value",
            PanelKind::Trend { .. } => "trend",
            PanelKind::Bars { .. } => "bars",
            PanelKind::Timeline { .. } => "timeline",
            PanelKind::Grid { .. } => "grid",
            PanelKind::Levels { .. } => "levels",
            PanelKind::Table { .. } => "table",
            PanelKind::Cells { .. } => "cells",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub title: String,
    pub span: u32,
    pub kind: PanelKind,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dashboard {
    pub name: String,
    pub columns: u32,
    pub panels: Vec<Panel>,
}

/// A binding as read and checked.
#[derive(Clone, Debug)]
pub struct Binding {
    pub title: String,
    pub layout: Option<Layout>,
    /// Object indices, in order.
    pub headline: Vec<usize>,
    pub objects: Vec<Object>,
    pub dashboards: Vec<Dashboard>,
}

impl Binding {
    pub fn object(&self, id: &str) -> Option<&Object> {
        self.objects.iter().find(|o| o.id == id)
    }

    /// What the page needs to draw the session: the objects as it shows them, the headline, the
    /// dashboards' shapes (their numbers come from the dashboard route), whether there is a layout.
    pub fn page_view(&self) -> Json {
        json!({
            "title": self.title,
            "layout": self.layout.as_ref().and_then(|l| l.file.file_name()).map(|f| f.to_string_lossy().into_owned()),
            "headline": self.headline.iter().map(|i| self.objects[*i].id.clone()).collect::<Vec<_>>(),
            "objects": self.objects.iter().map(|o| json!({
                "id": o.id,
                "label": o.label,
                "unit": o.unit,
                "show": o.show.name(),
                "range": [o.range.0, o.range.1],
                "path": o.path,
                "source": o.value.source,
                "series": o.value.series,
                "key": o.value.key,
                "normal": o.normal,
                "rules": o.rules.iter().map(|r| json!({ "state": r.class.name(), "word": r.word, "when": r.describe(&o.value, &o.unit) })).collect::<Vec<_>>(),
                "actions": o.actions.iter().map(|a| json!({ "label": a.label, "source": a.source, "tag": a.tag, "value": a.value })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "dashboards": self.dashboards.iter().map(|d| json!({
                "name": d.name,
                "columns": d.columns,
                "panels": d.panels.iter().map(|p| json!({ "kind": p.kind.name(), "title": p.title, "span": p.span })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })
    }
}

// ---- the file as written -------------------------------------------------------------------------
// Each type's and field's doc comment is the text a form shows for it (core's C-075); a note for
// developers goes in a plain comment.

/// A binding file: the objects a session shows, each bound to a series its portal project carries,
/// its layout drawing, its headline and its dashboards.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawBinding {
    /// The file's format: `veredas-binding`.
    #[allow(dead_code)]
    #[schemars(with = "String")]
    format: toml::Value,
    /// The format's version this file is written in.
    #[allow(dead_code)]
    #[schemars(with = "u32")]
    version: toml::Value,
    /// The session's name on the screen. Absent, the project's name.
    title: Option<String>,
    /// The path of the SVG layout, drawn in Inkscape, against this file's folder. Absent, the session
    /// has dashboards and no layout view.
    #[schemars(length(min = 1))]
    layout: Option<String>,
    /// The objects shown in the top bar, by their id, in order.
    #[serde(default)]
    headline: Vec<String>,
    /// The objects: things on the plant with a value.
    #[serde(default)]
    object: Vec<RawObject>,
    /// The dashboards, each a grid of panels.
    #[serde(default)]
    dashboard: Vec<RawDashboard>,
}

/// A series of the session's project: a source and a series it carries.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawSeries {
    /// A source of the project: a log, an OPC source or a channel.
    source: String,
    /// A series the source carries: a capture rule's group, an OPC tag's or bit's series, or a
    /// message's field.
    series: String,
    /// The one key read, for a numeric series whose samples carry keys. Absent, the latest sample
    /// whatever its key, or, for a marker, one marker per key.
    #[schemars(length(min = 1))]
    key: Option<String>,
}

/// An object: something on the plant with a value, shown on the layout by the element of its id.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawObject {
    /// The object's id, and the id of the layout's element that shows it: an ASCII letter, then
    /// letters, digits, `-`, `_` and `.`; unique whatever the case; never `app` nor beginning `sv-`.
    #[schemars(length(min = 1, max = 64))]
    id: String,
    /// The object's name on the screen. Absent, its id.
    label: Option<String>,
    /// The series the object reads.
    value: RawSeries,
    /// The unit shown after the value.
    #[serde(default)]
    unit: String,
    /// The places a number is shown with. Absent, as it reads, at most three places, trailing zeros
    /// dropped.
    #[schemars(range(max = 6))]
    decimals: Option<u8>,
    /// How the layout shows the object: its state, a level filling its element, its value written
    /// over it, or a marker moving along a path. A level and a marker need a numeric series.
    #[schemars(extend("default" = "state", "enum" = ["state", "level", "value", "move"]))]
    show: Option<String>,
    /// The low and the high of a level or a marker, low below high.
    #[schemars(length(equal = 2), extend("default" = [0.0, 100.0]))]
    range: Option<Vec<f64>>,
    /// The id of the layout element a marker follows. Needed for `move`, refused otherwise.
    path: Option<String>,
    /// The state rules, in order: the first that holds names the state; none holding, it is normal.
    #[serde(default)]
    states: Vec<RawRule>,
    /// The word of the normal state.
    #[schemars(extend("default" = "ok"))]
    normal: Option<String>,
    /// The object is stale when no sample arrived within this many milliseconds. Absent, it is stale
    /// only while its source is away; a marker's key goes after 10000 ms.
    #[schemars(range(min = 1))]
    stale_after_ms: Option<u64>,
    /// The writes the object offers in its side panel, gated by the session's switch.
    #[serde(default)]
    actions: Vec<RawAction>,
}

/// A value a rule compares for equality: a number, or a text compared exactly.
#[derive(JsonSchema)]
#[serde(untagged)]
#[allow(dead_code)]
enum Equals {
    /// A whole number.
    Int(i64),
    /// A number.
    Float(f64),
    /// A text, compared exactly.
    Text(String),
}

/// A state rule: exactly one comparison, the state it names and its word.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawRule {
    /// Holds when the value equals this: a number compared as a number, a text exactly.
    #[schemars(with = "Option<Equals>")]
    equals: Option<toml::Value>,
    /// Holds when the value is above this.
    above: Option<f64>,
    /// Holds when the value is below this.
    below: Option<f64>,
    /// Holds when the value is at least this.
    at_least: Option<f64>,
    /// Holds when the value is at most this.
    at_most: Option<f64>,
    /// The state the rule names.
    #[schemars(extend("enum" = ["near", "warn", "alarm", "disabled"]))]
    state: String,
    /// The word shown with the state's mark. Absent, the state's name.
    word: Option<String>,
    /// Another source whose series the rule compares. Absent, the object's own.
    source: Option<String>,
    /// Another series the rule compares. Absent, the object's own.
    series: Option<String>,
    /// The key of the series compared. Absent, the object's own.
    #[schemars(length(min = 1))]
    key: Option<String>,
}

/// A write the object's side panel offers, posted to portal's write route and refused while the
/// session's switch is off.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawAction {
    /// The button's text.
    #[schemars(length(min = 1))]
    label: String,
    /// An OPC source of the project.
    source: String,
    /// The tag's node id, as the project's OPC rule writes it, a tag the rule marks writable.
    tag: String,
    /// The value written, as text, coerced by portal to the tag's type.
    value: String,
}

/// A dashboard: a grid of panels, laid out in order.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawDashboard {
    /// The dashboard's name on the screen, unique in the file.
    #[schemars(length(min = 1))]
    name: String,
    /// The grid's columns.
    #[schemars(range(min = 1, max = 12), extend("default" = 4))]
    columns: Option<u32>,
    /// The panels, in order.
    #[serde(default)]
    #[schemars(with = "Vec<PanelShape>")]
    panel: Vec<toml::Table>,
}

/// A panel: one of eight kinds, each a table of its own, told apart by its `kind`. (The reader takes
/// a panel by hand on its `kind`; this shape states it for the form, and the description test holds
/// its kinds and the reader's equal.)
#[derive(JsonSchema)]
#[serde(untagged)]
#[allow(dead_code)]
enum PanelShape {
    /// A value tile.
    Value(PValue),
    /// A trend.
    Trend(PTrend),
    /// Bars.
    Bars(PBars),
    /// A timeline of states.
    Timeline(PObjects),
    /// A grid of states.
    Grid(PGrid),
    /// Levels.
    Levels(PLevels),
    /// A table's rows.
    Table(PTable),
    /// Charts in cells.
    Cells(PCells),
}

/// A value tile: the object's value, unit, state and a sparkline.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PValue {
    /// The panel's kind: a value tile.
    #[allow(dead_code)]
    #[schemars(extend("const" = "value"))]
    kind: String,
    /// The panel's title. Absent, the object's label.
    title: Option<String>,
    /// The columns the panel takes, up to the dashboard's.
    #[schemars(range(min = 1), extend("default" = 1))]
    span: Option<u32>,
    /// The object shown, by its id.
    object: String,
    /// The sparkline's window, in minutes.
    #[schemars(range(min = 1), extend("default" = 30))]
    minutes: Option<u32>,
    /// A target the tile says the value's distance from, in percent. Absent, the tile says nothing.
    target: Option<f64>,
}

/// A trend's limit: above a value, or below it.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawLimit {
    /// A point above this is a breach.
    above: Option<f64>,
    /// A point below this is a breach.
    below: Option<f64>,
}

/// A trend: the object's series over a window, with a dashed limit and its breaches marked.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PTrend {
    /// The panel's kind: a trend.
    #[allow(dead_code)]
    #[schemars(extend("const" = "trend"))]
    kind: String,
    /// The panel's title. Absent, the object's label.
    title: Option<String>,
    /// The columns the panel takes, up to the dashboard's.
    #[schemars(range(min = 1), extend("default" = 1))]
    span: Option<u32>,
    /// The object charted, by its id; its series numeric.
    object: String,
    /// The window, in minutes up to now.
    #[schemars(range(min = 1), extend("default" = 60))]
    minutes: Option<u32>,
    /// The limit drawn, exactly one of above or below. Absent, no line.
    limit: Option<RawLimit>,
}

/// Bars: the object's series in buckets aligned on the clock, against a dashed target.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PBars {
    /// The panel's kind: bars.
    #[allow(dead_code)]
    #[schemars(extend("const" = "bars"))]
    kind: String,
    /// The panel's title. Absent, the object's label.
    title: Option<String>,
    /// The columns the panel takes, up to the dashboard's.
    #[schemars(range(min = 1), extend("default" = 1))]
    span: Option<u32>,
    /// The object charted, by its id; its series numeric.
    object: String,
    /// The window, in minutes up to now.
    #[schemars(range(min = 1), extend("default" = 60))]
    minutes: Option<u32>,
    /// A bucket's width, in minutes.
    #[schemars(range(min = 1), extend("default" = 5))]
    bucket_minutes: Option<u32>,
    /// How a bucket's samples make its bar.
    #[schemars(extend("default" = "mean", "enum" = ["mean", "sum", "count", "min", "max", "last"]))]
    aggregate: Option<String>,
    /// A target drawn dashed across the bars. Absent, none.
    target: Option<f64>,
}

/// A timeline: per object one bar of its state over the window.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PObjects {
    /// The panel's kind: a timeline.
    #[allow(dead_code)]
    #[schemars(extend("const" = "timeline"))]
    kind: String,
    /// The panel's title.
    #[schemars(extend("default" = "State over time"))]
    title: Option<String>,
    /// The columns the panel takes, up to the dashboard's.
    #[schemars(range(min = 1), extend("default" = 1))]
    span: Option<u32>,
    /// The objects, by their ids, numeric, their rules reading their own series; an entry ending in
    /// `*` names every object whose id starts with what precedes it.
    #[schemars(length(min = 1))]
    objects: Vec<String>,
    /// The window, in minutes up to now.
    #[schemars(range(min = 1), extend("default" = 60))]
    minutes: Option<u32>,
}

/// A grid: one small cell per object with its value and state.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PGrid {
    /// The panel's kind: a grid.
    #[allow(dead_code)]
    #[schemars(extend("const" = "grid"))]
    kind: String,
    /// The panel's title.
    #[schemars(extend("default" = "States"))]
    title: Option<String>,
    /// The columns the panel takes, up to the dashboard's.
    #[schemars(range(min = 1), extend("default" = 1))]
    span: Option<u32>,
    /// The objects, by their ids; an entry ending in `*` names every object whose id starts with what
    /// precedes it.
    #[schemars(length(min = 1))]
    objects: Vec<String>,
}

/// Levels: one bar per object, its value's place in the object's range.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PLevels {
    /// The panel's kind: levels.
    #[allow(dead_code)]
    #[schemars(extend("const" = "levels"))]
    kind: String,
    /// The panel's title.
    #[schemars(extend("default" = "Levels"))]
    title: Option<String>,
    /// The columns the panel takes, up to the dashboard's.
    #[schemars(range(min = 1), extend("default" = 1))]
    span: Option<u32>,
    /// The objects, by their ids, numeric; an entry ending in `*` names every object whose id starts
    /// with what precedes it.
    #[schemars(length(min = 1))]
    objects: Vec<String>,
    /// The ticks drawn, values in the objects' units.
    #[serde(default)]
    ticks: Vec<f64>,
}

/// A column of a table panel.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawColumn {
    /// The table's column shown.
    #[schemars(length(min = 1))]
    name: String,
    /// The column's heading. Absent, its name.
    label: Option<String>,
    /// Draws the value's magnitude as a bar against the column's largest in the page.
    #[serde(default)]
    bar: bool,
    /// The places a number is shown with. Absent, as it reads.
    #[schemars(range(max = 6))]
    decimals: Option<u8>,
    /// State rules over the column's own value, as an object's (naming no other series).
    #[serde(default)]
    states: Vec<RawRule>,
}

/// The order of a table panel's rows.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawSort {
    /// The column sorted on: one of the panel's, or of the table's when the panel names none.
    column: String,
    /// Sorts from the largest down.
    #[serde(default)]
    descending: bool,
}

/// A table: rows of a table of the session, newest first.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PTable {
    /// The panel's kind: a table.
    #[allow(dead_code)]
    #[schemars(extend("const" = "table"))]
    kind: String,
    /// The panel's title. Absent, the table's name.
    title: Option<String>,
    /// The columns the panel takes, up to the dashboard's.
    #[schemars(range(min = 1), extend("default" = 1))]
    span: Option<u32>,
    /// The table: a capture rule, an OPC rule, a channel message or a view of the project.
    table: String,
    /// The columns shown. None listed, every column.
    #[serde(default)]
    columns: Vec<RawColumn>,
    /// The order of the rows shown. Absent, the store's order.
    sort: Option<RawSort>,
    /// The rows shown at most.
    #[schemars(range(min = 1, max = 1000), extend("default" = 50))]
    limit: Option<usize>,
}

/// Cells: one row per value of a key column, its value's median, sparkline and distribution.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PCells {
    /// The panel's kind: cells.
    #[allow(dead_code)]
    #[schemars(extend("const" = "cells"))]
    kind: String,
    /// The panel's title. Absent, the table's name.
    title: Option<String>,
    /// The columns the panel takes, up to the dashboard's.
    #[schemars(range(min = 1), extend("default" = 1))]
    span: Option<u32>,
    /// The table read; a view carries `index_ms`, `source` and `seq`.
    table: String,
    /// The column whose values make the rows.
    key: String,
    /// The numeric column charted.
    value: String,
    /// The window, in minutes up to now.
    #[schemars(range(min = 1), extend("default" = 60))]
    minutes: Option<u32>,
    /// A sparkline bucket's width, in minutes.
    #[schemars(range(min = 1), extend("default" = 5))]
    bucket_minutes: Option<u32>,
    /// The distribution's half width around the median, above 0.
    spread: f64,
}

/// This format's description, read from its reader's own types (core's C-075): the form a tool such
/// as Oficina builds for the file. What it cannot say (the rules a reader checks after reading, and
/// the references to the project, the layout and other entries) the reader's own refusal judges.
pub fn describe() -> Result<veredas_core::form::Description, veredas_core::describe::Error> {
    veredas_core::describe::of::<RawBinding>(FORMAT, VERSION)
}

// ---- reading and checking ------------------------------------------------------------------------

/// The shape of an object ID: an ASCII letter, then ASCII letters, digits, `-`, `_` and `.`.
pub fn id_shape(id: &str) -> Result<(), String> {
    let mut chars = id.chars();
    match chars.next() {
        None => return Err("the id is empty".into()),
        Some(c) if !c.is_ascii_alphabetic() => return Err(format!("the id `{id}` does not start with an ASCII letter")),
        _ => {}
    }
    if let Some(c) = chars.find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))) {
        return Err(format!("the id `{id}` holds `{c}`: an id is ASCII letters, digits, `-`, `_` and `.`"));
    }
    if id.len() > ID_MAX {
        return Err(format!("the id `{id}` is longer than {ID_MAX}"));
    }
    Ok(())
}

fn de_err(place: &str, e: impl std::fmt::Display) -> String {
    format!("{place}: {}", e.to_string().trim_end())
}

/// Check a series against the universe: the source is the project's, the series one it carries.
fn check_series(place: &str, source: &str, series: &str, key: Option<&str>, u: &Universe) -> Result<(SeriesBind, SeriesType), String> {
    let Some(src) = u.sources.get(source) else {
        let known: Vec<&str> = u.sources.keys().map(String::as_str).collect();
        return Err(format!("{place}: `{source}` is no source of the project (its sources: {})", list(&known)));
    };
    let Some(ty) = src.series.get(series) else {
        let carried: Vec<&str> = src.series.keys().map(String::as_str).collect();
        return Err(format!("{place}: the {} source `{source}` carries no series `{series}` (it carries: {})", src.kind, list(&carried)));
    };
    if key.is_some_and(|k| k.is_empty()) {
        return Err(format!("{place}: the key is empty"));
    }
    // Portal frames numbers alone and its cache holds no value per key: a key of a text or a
    // time series would never light up.
    if key.is_some() && !matches!(ty, SeriesType::Int | SeriesType::Float) {
        return Err(format!("{place}: a `key` reads one key of a numeric series, and `{series}` is {}", type_word(*ty)));
    }
    Ok((SeriesBind { source: source.to_string(), series: series.to_string(), key: key.map(String::from) }, *ty))
}

fn list(items: &[&str]) -> String {
    if items.is_empty() { "none".to_string() } else { items.iter().map(|s| format!("`{s}`")).collect::<Vec<_>>().join(", ") }
}

fn finite(place: &str, what: &str, v: f64) -> Result<f64, String> {
    if v.is_finite() { Ok(v) } else { Err(format!("{place}: {what} is not a finite number")) }
}

/// A state rule as written, `own` the object's series (none for a table column's rule, which
/// compares the column's own value).
fn compile_rule(place: &str, r: RawRule, own: Option<&SeriesBind>, u: &Universe) -> Result<Rule, String> {
    let mut found: Vec<Compare> = Vec::new();
    if let Some(v) = r.equals {
        found.push(Compare::Equals(match v {
            toml::Value::Integer(i) => Comparand::Num(i as f64),
            toml::Value::Float(f) => Comparand::Num(finite(place, "`equals`", f)?),
            toml::Value::String(s) => Comparand::Text(s),
            other => return Err(format!("{place}: `equals` takes a number or a string, not {}", other.type_str())),
        }));
    }
    for (name, v, make) in [
        ("above", r.above, Compare::Above as fn(f64) -> Compare),
        ("below", r.below, Compare::Below),
        ("at_least", r.at_least, Compare::AtLeast),
        ("at_most", r.at_most, Compare::AtMost),
    ] {
        if let Some(v) = v {
            found.push(make(finite(place, &format!("`{name}`"), v)?));
        }
    }
    let compare = match found.len() {
        1 => found.remove(0),
        0 => return Err(format!("{place}: a rule needs one comparison (`equals`, `above`, `below`, `at_least` or `at_most`)")),
        n => return Err(format!("{place}: a rule takes one comparison, this one has {n}")),
    };
    let Some(class) = StateClass::of_rule(r.state.trim()) else {
        return Err(format!("{place}: the state `{}` is none of `near`, `warn`, `alarm`, `disabled`", r.state));
    };
    let word = r.word.unwrap_or_else(|| class.name().to_string());
    let (series, ty) = match (r.source, r.series, r.key, own) {
        (None, None, None, _) => (None, None),
        // Each of the three the rule leaves out is the object's own (the reference's default).
        (source, series, key, Some(own)) => {
            let source = source.unwrap_or_else(|| own.source.clone());
            let series = series.unwrap_or_else(|| own.series.clone());
            let key = key.or_else(|| own.key.clone());
            let (bind, ty) = check_series(place, &source, &series, key.as_deref(), u)?;
            (Some(bind), Some(ty))
        }
        (_, _, _, None) => return Err(format!("{place}: a column's rule compares the column's own value")),
    };
    Ok(Rule { compare, class, word, series, ty })
}

/// The objects an `objects` list names: an entry ending in `*` every object whose ID starts with
/// what precedes it, in the binding's order; each entry naming at least one.
fn resolve_objects(place: &str, entries: &[String], objects: &[Object]) -> Result<Vec<usize>, String> {
    if entries.is_empty() {
        return Err(format!("{place}: `objects` names no object"));
    }
    let mut out = Vec::new();
    for e in entries {
        let found: Vec<usize> = match e.strip_suffix('*') {
            Some(prefix) => objects.iter().enumerate().filter(|(_, o)| o.id.starts_with(prefix)).map(|(i, _)| i).collect(),
            None => objects.iter().position(|o| o.id == *e).into_iter().collect(),
        };
        if found.is_empty() {
            return Err(format!("{place}: `{e}` names no object"));
        }
        out.extend(found);
    }
    Ok(out)
}

fn one_object(place: &str, id: &str, objects: &[Object]) -> Result<usize, String> {
    objects.iter().position(|o| o.id == id).ok_or_else(|| format!("{place}: `{id}` names no object"))
}

/// Read a binding's text, its layout resolved against `base`, everything it names checked
/// against the project's universe. `place` names the file in every refusal.
pub fn load(text: &str, base: &Path, universe: &Universe, project_name: &str) -> Result<Binding, String> {
    veredas_core::schema::check(text, NOUN, FORMAT, VERSION).map_err(|e| e.to_string())?;
    let raw: RawBinding = toml::from_str(text).map_err(|e| format!("not {NOUN}: {}", e.to_string().trim_end()))?;

    // The layout first: the objects' paths are checked against it.
    let layout = match raw.layout {
        None => None,
        Some(p) if p.trim().is_empty() => return Err("`layout` is empty".into()),
        Some(p) => Some(svg::read(&base.join(p.trim())).map_err(|e| format!("the layout: {e}"))?),
    };

    let mut objects: Vec<Object> = Vec::new();
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for (i, o) in raw.object.into_iter().enumerate() {
        id_shape(&o.id).map_err(|e| format!("object {i}: {e}"))?;
        // The page finds an object's element by its id among its own (`svg::the_pages_id`): an
        // object of one of those, which no drawing may hold, would be bound to the page's own.
        if svg::the_pages_id(&o.id) {
            return Err(format!("object {i}: the id `{}` is one the page names its own (`app`, or beginning `sv-`)", o.id));
        }
        let place = format!("object `{}`", o.id);
        if let Some(first) = seen.insert(o.id.to_ascii_lowercase(), o.id.clone()) {
            return Err(format!("{place}: the id is taken by `{first}` (ids differ by more than their case)"));
        }
        let (value, ty) = check_series(&format!("{place}, value"), &o.value.source, &o.value.series, o.value.key.as_deref(), universe)?;
        let show = match o.show.as_deref().map(str::trim) {
            None | Some("state") => Show::State,
            Some("level") => Show::Level,
            Some("value") => Show::Value,
            Some("move") => Show::Move,
            Some(other) => return Err(format!("{place}: `show` is `{other}`, none of `state`, `level`, `value`, `move`")),
        };
        let numeric = matches!(ty, SeriesType::Int | SeriesType::Float);
        if matches!(show, Show::Level | Show::Move) && !numeric {
            return Err(format!("{place}: a {} needs a numeric series, and `{}` is {}", if show == Show::Level { "level" } else { "marker" }, value.series, type_word(ty)));
        }
        let range = match o.range.as_deref() {
            None => (0.0, 100.0),
            Some([lo, hi]) => {
                let (lo, hi) = (finite(&place, "the range's low", *lo)?, finite(&place, "the range's high", *hi)?);
                if lo >= hi {
                    return Err(format!("{place}: the range is empty ({} is not below {})", crate::state::format_number(lo, None), crate::state::format_number(hi, None)));
                }
                (lo, hi)
            }
            Some(other) => return Err(format!("{place}: `range` takes a low and a high, not {} values", other.len())),
        };
        let path = match (show, o.path) {
            (Show::Move, None) => return Err(format!("{place}: a marker needs the `path` it follows")),
            (Show::Move, Some(p)) => {
                let Some(layout) = &layout else {
                    return Err(format!("{place}: a marker follows an element of the layout, and the binding has no `layout`"));
                };
                match layout.ids.get(&p) {
                    None => return Err(format!("{place}: the path `{p}` is no element of the layout")),
                    Some((_, n)) if *n > 1 => return Err(format!("{place}: the path `{p}` is carried by {n} elements of the layout")),
                    Some((name, _)) if !FOLLOWABLE.contains(&name.as_str()) => {
                        return Err(format!("{place}: the path `{p}` is a <{name}>, which no marker can follow (one of {})", FOLLOWABLE.join(", ")));
                    }
                    Some(_) if let Some(a) = layout.placed.get(&p).and_then(|x| x.apart.as_ref()) => {
                        return Err(format!("{place}: the path `{p}` stands inside a <{a}> of the layout, where the page cannot measure it as drawn"));
                    }
                    Some(_) if let Some(h) = layout.placed.get(&p).and_then(|x| x.hidden.as_ref()) => {
                        return Err(format!("{place}: the path `{p}` stands hidden ({h} says `display: none`, as a hidden layer does): show it in Inkscape, or move the path out of it"));
                    }
                    Some(_) => Some(p),
                }
            }
            (_, Some(_)) => return Err(format!("{place}: `path` is for a marker (`show = \"move\"`)")),
            (_, None) => None,
        };
        if let Some(d) = o.decimals
            && d > 6
        {
            return Err(format!("{place}: `decimals` is {d}, past 6"));
        }
        let mut rules = Vec::new();
        for (j, r) in o.states.into_iter().enumerate() {
            rules.push(compile_rule(&format!("{place}, states[{j}]"), r, Some(&value), universe)?);
        }
        let mut actions = Vec::new();
        for (j, a) in o.actions.into_iter().enumerate() {
            let ap = format!("{place}, actions[{j}]");
            if a.label.trim().is_empty() {
                return Err(format!("{ap}: the label is empty"));
            }
            match universe.sources.get(&a.source) {
                Some(s) if s.kind == "opc" => {
                    if !s.writable.contains(a.tag.trim()) {
                        let w: Vec<&str> = s.writable.iter().map(String::as_str).collect();
                        return Err(format!("{ap}: `{}` is no tag of `{}` a rule marks writable (its writable tags: {})", a.tag, a.source, list(&w)));
                    }
                }
                _ => return Err(format!("{ap}: `{}` is no OPC source of the project", a.source)),
            }
            actions.push(Action { label: a.label, source: a.source, tag: a.tag.trim().to_string(), value: a.value });
        }
        if o.stale_after_ms == Some(0) {
            return Err(format!("{place}: `stale_after_ms` is 0"));
        }
        objects.push(Object {
            label: o.label.unwrap_or_else(|| o.id.clone()),
            id: o.id,
            value,
            ty,
            unit: o.unit,
            decimals: o.decimals,
            show,
            range,
            path,
            rules,
            normal: o.normal.unwrap_or_else(|| "ok".to_string()),
            stale_after_ms: o.stale_after_ms,
            actions,
        });
    }

    // Decided (docs/questions.md Q25, the architect, 2026-11-15: layouts drawn in Inkscape): the elements the page draws an object on, where it
    // can measure and paint them as drawn (svg::DRAWN, svg::AROUND).
    if let Some(layout) = &layout {
        let bound: std::collections::BTreeSet<&str> = objects.iter().filter(|o| layout.ids.contains_key(&o.id)).map(|o| o.id.as_str()).collect();
        for o in &objects {
            let Some((name, n)) = layout.ids.get(&o.id) else { continue };
            if *n > 1 {
                return Err(format!("object `{}`: the layout carries the id on {n} elements", o.id));
            }
            if !svg::DRAWN.contains(&name.as_str()) {
                return Err(format!("object `{}`: its element is a <{name}>{}, which the page draws no object on (one of {})", o.id, svg::inkscape_hint(name), svg::DRAWN.join(", ")));
            }
            let Some(p) = layout.placed.get(&o.id) else { continue };
            if let Some(outer) = p.around.iter().find(|a| bound.contains(a.as_str())) {
                return Err(format!("object `{}`: its element stands inside `{outer}`'s, whose state and selection would reach into it", o.id));
            }
            if let Some(a) = &p.apart {
                return Err(format!("object `{}`: its element stands inside a <{a}> of the layout, where the page cannot measure or paint it as drawn", o.id));
            }
            if let Some(h) = &p.hidden {
                return Err(format!("object `{}`: its element stands hidden ({h} says `display: none`, as a hidden layer does): show it in Inkscape, or move the element out of it", o.id));
            }
            if let Some((inner, within)) = &p.holds {
                let place = within.as_ref().map(|w| format!(" inside a <{w}>")).unwrap_or_default();
                return Err(format!("object `{}`: its element holds a <{inner}>{place}{}, which the page does not paint as the object (it holds groups, shapes, texts and their spans alone)", o.id, svg::inkscape_hint(inner)));
            }
            if p.important {
                return Err(format!("object `{}`: a `style` attribute on its element or inside it says `!important`, which would outrank the state's paint", o.id));
            }
        }
    }

    let mut headline = Vec::new();
    for h in &raw.headline {
        headline.push(one_object("headline", h, &objects)?);
    }

    let mut dashboards = Vec::new();
    let mut names = BTreeSet::new();
    for (i, d) in raw.dashboard.into_iter().enumerate() {
        if d.name.trim().is_empty() {
            return Err(format!("dashboard {i}: the name is empty"));
        }
        let place = format!("dashboard `{}`", d.name);
        if !names.insert(d.name.clone()) {
            return Err(format!("{place}: the name is taken"));
        }
        let columns = d.columns.unwrap_or(4);
        if !(1..=12).contains(&columns) {
            return Err(format!("{place}: `columns` is {columns}, not 1 to 12"));
        }
        let mut panels = Vec::new();
        for (j, t) in d.panel.into_iter().enumerate() {
            let kind = t.get("kind").and_then(|k| k.as_str()).map(str::to_string);
            let Some(kind) = kind else {
                return Err(format!("{place}, panel[{j}]: a panel names its `kind`"));
            };
            let pp = format!("{place}, panel[{j}] ({kind})");
            panels.push(compile_panel(&pp, &kind, toml::Value::Table(t), &objects, universe, columns)?);
        }
        dashboards.push(Dashboard { name: d.name, columns, panels });
    }

    let title = raw.title.unwrap_or_else(|| project_name.to_string());
    Ok(Binding { title, layout, headline, objects, dashboards })
}

fn type_word(ty: SeriesType) -> &'static str {
    match ty {
        SeriesType::Int => "an int",
        SeriesType::Float => "a float",
        SeriesType::Text => "text",
        SeriesType::Time => "a time",
    }
}

fn span_of(place: &str, span: Option<u32>, columns: u32) -> Result<u32, String> {
    let s = span.unwrap_or(1);
    if s == 0 || s > columns {
        return Err(format!("{place}: `span` is {s}, not 1 to the dashboard's {columns} columns"));
    }
    Ok(s)
}

fn minutes_of(place: &str, m: Option<u32>, default: u32) -> Result<u32, String> {
    let m = m.unwrap_or(default);
    if m == 0 {
        return Err(format!("{place}: `minutes` is 0"));
    }
    Ok(m)
}

fn numeric_object(place: &str, i: usize, objects: &[Object]) -> Result<(), String> {
    let o = &objects[i];
    if matches!(o.ty, SeriesType::Int | SeriesType::Float) {
        Ok(())
    } else {
        Err(format!("{place}: `{}` reads `{}`, which is {}, and the panel charts numbers", o.id, o.value.series, type_word(o.ty)))
    }
}

fn compile_panel(place: &str, kind: &str, t: toml::Value, objects: &[Object], u: &Universe, columns: u32) -> Result<Panel, String> {
    let de = |e: toml::de::Error| de_err(place, e.message());
    if !PANEL_KINDS.contains(&kind) {
        let kinds: Vec<String> = PANEL_KINDS.iter().map(|k| format!("`{k}`")).collect();
        return Err(format!("{place}: the kind `{kind}` is none of {}", kinds.join(", ")));
    }
    let (title, span, kind) = match kind {
        "value" => {
            let p: PValue = t.try_into().map_err(de)?;
            let object = one_object(place, &p.object, objects)?;
            let target = p.target.map(|v| finite(place, "`target`", v)).transpose()?;
            (p.title, p.span, PanelKind::Value { object, minutes: minutes_of(place, p.minutes, 30)?, target })
        }
        "trend" => {
            let p: PTrend = t.try_into().map_err(de)?;
            let object = one_object(place, &p.object, objects)?;
            numeric_object(place, object, objects)?;
            let limit = match p.limit {
                None => None,
                Some(RawLimit { above: Some(a), below: None }) => Some(Limit::Above(finite(place, "the limit", a)?)),
                Some(RawLimit { above: None, below: Some(b) }) => Some(Limit::Below(finite(place, "the limit", b)?)),
                Some(_) => return Err(format!("{place}: a limit is `{{ above = x }}` or `{{ below = x }}`")),
            };
            (p.title, p.span, PanelKind::Trend { object, minutes: minutes_of(place, p.minutes, 60)?, limit })
        }
        "bars" => {
            let p: PBars = t.try_into().map_err(de)?;
            let object = one_object(place, &p.object, objects)?;
            numeric_object(place, object, objects)?;
            let bucket_minutes = p.bucket_minutes.unwrap_or(5);
            if bucket_minutes == 0 {
                return Err(format!("{place}: `bucket_minutes` is 0"));
            }
            let aggregate = match p.aggregate.as_deref() {
                None => Aggregate::Mean,
                Some(a) => Aggregate::parse(a).ok_or_else(|| format!("{place}: `aggregate` is `{a}`, none of `mean`, `sum`, `count`, `min`, `max`, `last`"))?,
            };
            let target = p.target.map(|v| finite(place, "`target`", v)).transpose()?;
            (p.title, p.span, PanelKind::Bars { object, minutes: minutes_of(place, p.minutes, 60)?, bucket_minutes, aggregate, target })
        }
        "timeline" => {
            let p: PObjects = t.try_into().map_err(de)?;
            let objs = resolve_objects(place, &p.objects, objects)?;
            for i in &objs {
                numeric_object(place, *i, objects)?;
                // Decided (docs/questions.md Q24, the architect, 2026-11-15): a timeline replays an object's own
                // series alone; a rule over another series has no history read here, so such an
                // object is refused on a timeline rather than drawn without that rule's states.
                // A rule naming the object's own series (its source, series and key as the
                // object's) reads what the timeline replays, and stands.
                let own = &objects[*i].value;
                if let Some(s) = objects[*i].rules.iter().filter_map(|r| r.series.as_ref()).find(|s| *s != own) {
                    let key = s.key.as_deref().map(|k| format!(", key `{k}`")).unwrap_or_default();
                    return Err(format!("{place}: `{}` has a rule over another series (`{}` of `{}`{key}), which a timeline does not replay", objects[*i].id, s.series, s.source));
                }
            }
            (p.title, p.span, PanelKind::Timeline { objects: objs, minutes: minutes_of(place, p.minutes, 60)? })
        }
        "grid" => {
            let p: PGrid = t.try_into().map_err(de)?;
            (p.title, p.span, PanelKind::Grid { objects: resolve_objects(place, &p.objects, objects)? })
        }
        "levels" => {
            let p: PLevels = t.try_into().map_err(de)?;
            let objs = resolve_objects(place, &p.objects, objects)?;
            for i in &objs {
                numeric_object(place, *i, objects)?;
            }
            let ticks = p.ticks.iter().map(|v| finite(place, "a tick", *v)).collect::<Result<Vec<_>, _>>()?;
            (p.title, p.span, PanelKind::Levels { objects: objs, ticks })
        }
        "table" => {
            let p: PTable = t.try_into().map_err(de)?;
            if !u.tables.contains_key(&p.table) {
                return Err(format!("{place}: `{}` is no table of the project", p.table));
            }
            let limit = p.limit.unwrap_or(50);
            if !(1..=TABLE_LIMIT_MAX).contains(&limit) {
                return Err(format!("{place}: `limit` is {limit}, not 1 to {TABLE_LIMIT_MAX}"));
            }
            let mut cols = Vec::new();
            for (k, c) in p.columns.into_iter().enumerate() {
                let cp = format!("{place}, columns[{k}]");
                if c.name.trim().is_empty() {
                    return Err(format!("{cp}: the name is empty"));
                }
                if let Some(d) = c.decimals
                    && d > 6
                {
                    return Err(format!("{cp}: `decimals` is {d}, past 6"));
                }
                let mut rules = Vec::new();
                for (j, r) in c.states.into_iter().enumerate() {
                    if r.source.is_some() || r.series.is_some() || r.key.is_some() {
                        return Err(format!("{cp}, states[{j}]: a column's rule compares the column's own value"));
                    }
                    rules.push(compile_rule(&format!("{cp}, states[{j}]"), r, None, u)?);
                }
                cols.push(Column { label: c.label.unwrap_or_else(|| c.name.clone()), name: c.name, bar: c.bar, decimals: c.decimals, rules });
            }
            if let Some(s) = &p.sort
                && !cols.is_empty()
                && !cols.iter().any(|c| c.name == s.column)
            {
                return Err(format!("{place}: the sort column `{}` is none of the panel's columns", s.column));
            }
            if let Some(Some(known)) = u.tables.get(&p.table) {
                let names: Vec<&str> = known.keys().map(String::as_str).collect();
                for (k, c) in cols.iter().enumerate() {
                    if !known.contains_key(&c.name) {
                        return Err(format!("{place}, columns[{k}]: `{}` has no column `{}` (its columns: {})", p.table, c.name, list(&names)));
                    }
                }
                if let Some(s) = &p.sort
                    && cols.is_empty()
                    && !known.contains_key(&s.column)
                {
                    return Err(format!("{place}: the sort column `{}` is no column of `{}` (its columns: {})", s.column, p.table, list(&names)));
                }
            }
            let sort = p.sort.map(|s| (s.column, s.descending));
            (p.title.or(Some(p.table.clone())), p.span, PanelKind::Table { table: p.table, columns: cols, sort, limit })
        }
        "cells" => {
            let p: PCells = t.try_into().map_err(de)?;
            if !u.tables.contains_key(&p.table) {
                return Err(format!("{place}: `{}` is no table of the project", p.table));
            }
            if let Some(Some(known)) = u.tables.get(&p.table) {
                let names: Vec<&str> = known.keys().map(String::as_str).collect();
                for (what, col) in [("key", &p.key), ("value", &p.value)] {
                    if !known.contains_key(col) {
                        return Err(format!("{place}: the {what} `{col}` is no column of `{}` (its columns: {})", p.table, list(&names)));
                    }
                }
                if !matches!(known.get(&p.value), Some(SeriesType::Int | SeriesType::Float)) {
                    return Err(format!("{place}: the value `{}` of `{}` is not numeric", p.value, p.table));
                }
            }
            if !(p.spread.is_finite() && p.spread > 0.0) {
                return Err(format!("{place}: `spread` is not a number above 0"));
            }
            let bucket_minutes = p.bucket_minutes.unwrap_or(5);
            if bucket_minutes == 0 {
                return Err(format!("{place}: `bucket_minutes` is 0"));
            }
            let minutes = minutes_of(place, p.minutes, 60)?;
            (p.title.or(Some(p.table.clone())), p.span, PanelKind::Cells { table: p.table, key: p.key, value: p.value, minutes, bucket_minutes, spread: p.spread })
        }
        other => return Err(format!("{place}: the kind `{other}` is read by no panel")),
    };
    let span = span_of(place, span, columns)?;
    let title = title.unwrap_or_else(|| match &kind {
        PanelKind::Value { object, .. } | PanelKind::Trend { object, .. } | PanelKind::Bars { object, .. } => objects[*object].label.clone(),
        PanelKind::Timeline { .. } => "State over time".to_string(),
        PanelKind::Grid { .. } => "States".to_string(),
        PanelKind::Levels { .. } => "Levels".to_string(),
        PanelKind::Table { table, .. } | PanelKind::Cells { table, .. } => table.clone(),
    });
    Ok(Panel { title, span, kind })
}

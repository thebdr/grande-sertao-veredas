//! A test run and its report (C-257), the model with no Qt: what comissionador's executable prints
//! for a program (`docs/comissionador-output.md`), read as that reference states it, and the report
//! a run keeps (`veredas-report` 1, `docs/report-schema.md`), read to show it. The gated writes a
//! run asks the person to confirm (`veredas-gated-writes` 1), the run's events one line at a time
//! (`veredas-run-events` 1) folded into the rows a person follows, a record noted or signed
//! (`veredas-record-change` 1), and a kept report's standing. A format or version this reader does
//! not know is refused; an event it does not know is skipped.

use serde_json::Value;

pub const WRITES: (&str, u64) = ("veredas-gated-writes", 1);
pub const EVENTS: (&str, u64) = ("veredas-run-events", 1);
pub const CHANGE: (&str, u64) = ("veredas-record-change", 1);

/// A problem of a test file, at its place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub file: String,
    pub line: u64,
    pub column: u64,
    pub message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}:{}: {}", self.file, self.line, self.column, self.message)
    }
}

/// A reason a run or a change was refused, with its kind (`confirmation`, `binding`, `signed` ...).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub kind: String,
    pub text: String,
}

/// What `writes --json` printed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Writes {
    Listed {
        test: String,
        session: String,
        writes: Vec<String>,
        replies: Vec<String>,
        /// What a run is given to confirm them; none when the test writes nothing.
        fingerprint: Option<String>,
        /// The project arms the switch itself: no confirmation asked.
        project_arms: bool,
    },
    Problems(Vec<Problem>),
    Refused(Vec<Refusal>),
}

impl Writes {
    /// Whether a run of it asks the person to confirm its writes first.
    pub fn asks(&self) -> bool {
        matches!(self, Writes::Listed { fingerprint: Some(_), project_arms: false, .. })
    }
}

fn text(v: &Value, key: &str) -> Result<String, String> {
    v.get(key).and_then(Value::as_str).map(str::to_string).ok_or_else(|| format!("no text `{key}` in {v}"))
}

fn texts(v: &Value, key: &str) -> Result<Vec<String>, String> {
    let list = v.get(key).and_then(Value::as_array).ok_or_else(|| format!("no list `{key}` in {v}"))?;
    list.iter().map(|t| t.as_str().map(str::to_string).ok_or_else(|| format!("`{key}` holds {t}, no text"))).collect()
}

fn number(v: &Value, key: &str) -> Result<u64, String> {
    v.get(key).and_then(Value::as_u64).ok_or_else(|| format!("no number `{key}` in {v}"))
}

fn truth(v: &Value, key: &str) -> Result<bool, String> {
    v.get(key).and_then(Value::as_bool).ok_or_else(|| format!("no truth `{key}` in {v}"))
}

/// A text or `null`, the key present.
fn text_or_null(v: &Value, key: &str) -> Result<Option<String>, String> {
    match v.get(key) {
        Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        _ => Err(format!("no text or null `{key}` in {v}")),
    }
}

fn object(line: &str) -> Result<Value, String> {
    let v: Value = serde_json::from_str(line).map_err(|e| format!("not a JSON line: {e}"))?;
    if v.is_object() { Ok(v) } else { Err(format!("not an object: {line}")) }
}

/// The format line's own words: refused unless it names `(format, version)` exactly.
fn stamped(v: &Value, (format, version): (&str, u64)) -> Result<(), String> {
    match (v.get("format").and_then(Value::as_str), v.get("version").and_then(Value::as_u64)) {
        (Some(f), Some(n)) if f == format && n == version => Ok(()),
        (Some(f), Some(n)) => Err(format!("`{f}` version {n} is not `{format}` version {version}: this Oficina reads that one alone")),
        _ => Err(format!("no format and version where `{format}` version {version} was expected")),
    }
}

fn problems(v: &Value) -> Result<Vec<Problem>, String> {
    let list = v.get("problems").and_then(Value::as_array).ok_or("no list `problems`")?;
    list.iter().map(|p| Ok(Problem { file: text(p, "file")?, line: number(p, "line")?, column: number(p, "column")?, message: text(p, "message")? })).collect()
}

/// What `writes <test> --project <project> --json` printed.
pub fn read_writes(output: &str) -> Result<Writes, String> {
    let v = object(output.trim())?;
    stamped(&v, WRITES)?;
    if v.get("problems").is_some() {
        return Ok(Writes::Problems(problems(&v)?));
    }
    if let Some(r) = v.get("refused") {
        let kind = text(r, "kind")?;
        return Ok(Writes::Refused(texts(r, "reasons")?.into_iter().map(|t| Refusal { kind: kind.clone(), text: t }).collect()));
    }
    Ok(Writes::Listed {
        test: text(&v, "test")?,
        session: text(&v, "session")?,
        writes: texts(&v, "writes")?,
        replies: texts(&v, "replies")?,
        fingerprint: text_or_null(&v, "fingerprint")?,
        project_arms: truth(&v, "project_arms")?,
    })
}

/// One row of a run as a person follows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// `step`, `write`, `criterion` or `report`.
    pub kind: &'static str,
    pub step: String,
    pub attempt: u64,
    /// A write's, a criterion's or a report's text; empty for a step.
    pub text: String,
    /// A step's outcome (`pass`, `fail`, `error`, `timeout`; `under way` before it ends, `stopped`
    /// when the run stopped inside it); a write's `done`, `not done` or `not sent`; a criterion's
    /// result; a report's `value` or `note`.
    pub state: String,
    /// A step's detail; a write's answer; what a criterion measured.
    pub detail: String,
    /// A step's moments: begun, and ended (`begun – ended`), on the store's axis.
    pub moments: String,
}

/// The run's instance, as it says it joined.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instance {
    pub process: u64,
    pub started_here: bool,
    pub edited: bool,
    pub armed_by_project: bool,
    pub held_by: Vec<String>,
}

/// A run as its lines tell it so far.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    /// The format line read: the file, the project and the mode as the run names them.
    pub started: Option<(String, String, String)>,
    pub instance: Option<Instance>,
    pub rows: Vec<Row>,
    /// The verdict, the step that decided it, and why.
    pub ended: Option<(String, Option<String>, String)>,
    pub kept: Option<String>,
    pub not_kept: Option<String>,
    /// The refusal's reasons, and the writes, replies and fingerprint a confirmation brings.
    pub refused: Option<(Vec<Refusal>, Option<Writes>)>,
    pub problems: Vec<Problem>,
    /// A line this reader could not read (the format refused among them): the run is not followed
    /// past it.
    pub error: Option<String>,
}

impl Run {
    /// Fold one line of the run's standard output in.
    pub fn take(&mut self, line: &str) {
        if self.error.is_some() || line.trim().is_empty() {
            return;
        }
        if let Err(e) = self.read(line) {
            self.error = Some(e);
        }
    }

    /// The run's process ended: a step still under way (a stop or a signal ended the run inside
    /// it, with no line for its end) is stopped.
    pub fn finish(&mut self) {
        for r in self.rows.iter_mut().filter(|r| r.kind == "step" && r.state == "under way") {
            r.state = "stopped".to_string();
        }
    }

    fn read(&mut self, line: &str) -> Result<(), String> {
        let v = object(line.trim())?;
        if self.started.is_none() {
            stamped(&v, EVENTS)?;
            self.started = Some((text(&v, "file")?, text(&v, "project")?, text(&v, "mode")?));
            return Ok(());
        }
        let event = text(&v, "event")?;
        let step = || text(&v, "step");
        let attempt = || number(&v, "attempt");
        match event.as_str() {
            "instance" => {
                self.instance = Some(Instance {
                    process: number(&v, "process")?,
                    started_here: truth(&v, "started_here")?,
                    edited: truth(&v, "edited")?,
                    armed_by_project: truth(&v, "armed_by_project")?,
                    held_by: texts(&v, "held_by")?,
                });
            }
            "step_started" => {
                let at = text(&v, "at")?;
                self.rows.push(Row { kind: "step", step: step()?, attempt: attempt()?, text: String::new(), state: "under way".into(), detail: String::new(), moments: at });
            }
            "step_ended" => {
                let (s, a) = (step()?, attempt()?);
                let outcome = text_or_null(&v, "outcome")?.unwrap_or_else(|| "stopped".to_string());
                let (detail, from, to) = (text(&v, "detail")?, text(&v, "from")?, text(&v, "to")?);
                match self.rows.iter_mut().rev().find(|r| r.kind == "step" && r.step == s && r.attempt == a) {
                    Some(r) => {
                        r.state = outcome;
                        r.detail = detail;
                        r.moments = format!("{from} – {to}");
                    }
                    None => self.rows.push(Row { kind: "step", step: s, attempt: a, text: String::new(), state: outcome, detail, moments: format!("{from} – {to}") }),
                }
            }
            "write" => {
                let (sent, ok) = (truth(&v, "sent")?, truth(&v, "ok")?);
                let state = if ok { "done" } else if sent { "not done" } else { "not sent" };
                self.rows.push(Row { kind: "write", step: step()?, attempt: attempt()?, text: text(&v, "text")?, state: state.into(), detail: text(&v, "answer")?, moments: String::new() });
            }
            "criterion" => {
                self.rows.push(Row { kind: "criterion", step: step()?, attempt: attempt()?, text: text(&v, "text")?, state: text(&v, "result")?, detail: texts(&v, "measured")?.join("; "), moments: String::new() });
            }
            "reported" => {
                let state = if truth(&v, "note")? { "note" } else { "value" };
                self.rows.push(Row { kind: "report", step: step()?, attempt: attempt()?, text: text(&v, "text")?, state: state.into(), detail: String::new(), moments: String::new() });
            }
            "ended" => self.ended = Some((text(&v, "verdict")?, text_or_null(&v, "decided_at")?, text(&v, "reason")?)),
            "kept" => self.kept = Some(text(&v, "folder")?),
            "not_kept" => self.not_kept = Some(text(&v, "reason")?),
            "refused" => {
                let list = v.get("reasons").and_then(Value::as_array).ok_or("no list `reasons`")?;
                let reasons = list.iter().map(|r| Ok(Refusal { kind: text(r, "kind")?, text: text(r, "text")? })).collect::<Result<Vec<_>, String>>()?;
                let confirm = match v.get("writes") {
                    Some(_) => Some(Writes::Listed {
                        test: String::new(),
                        session: String::new(),
                        writes: texts(&v, "writes")?,
                        replies: texts(&v, "replies")?,
                        fingerprint: text_or_null(&v, "fingerprint")?,
                        project_arms: false,
                    }),
                    None => None,
                };
                self.refused = Some((reasons, confirm));
            }
            "problems" => self.problems = problems(&v)?,
            // An event this reader does not know: skipped, as the reference asks.
            _ => {}
        }
        Ok(())
    }
}

/// A report as a note or a signature left it, or the change refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Changed {
        folder: String,
        note: String,
        /// Each signature: its role, the name as typed, its moment.
        signatures: Vec<(String, String, String)>,
        awaiting: Vec<String>,
        standing: String,
    },
    Refused(Vec<Refusal>),
}

/// What `note … --json` or `sign … --json` printed.
pub fn read_change(output: &str) -> Result<Change, String> {
    let v = object(output.trim())?;
    stamped(&v, CHANGE)?;
    if let Some(r) = v.get("refused") {
        let kind = text(r, "kind")?;
        return Ok(Change::Refused(texts(r, "reasons")?.into_iter().map(|t| Refusal { kind: kind.clone(), text: t }).collect()));
    }
    let list = v.get("signatures").and_then(Value::as_array).ok_or("no list `signatures`")?;
    let signatures = list.iter().map(|s| Ok((text(s, "role")?, text(s, "name")?, text(s, "at")?))).collect::<Result<Vec<_>, String>>()?;
    Ok(Change::Changed { folder: text(&v, "folder")?, note: text(&v, "note")?, signatures, awaiting: texts(&v, "awaiting")?, standing: text(&v, "standing")? })
}

/// A kept run's report (`report.toml`, `veredas-report` 1, `docs/report-schema.md`) as it stands:
/// its note, its signatures, the roles its test names that have not signed, and its standing by the
/// report's rule (`awaiting <roles>` while a named role has not signed, `signed` once each has, or
/// once anyone has when none is named, `unsigned` before). Read only to show it: the record, its
/// note and signature and the standing's rule are comissionador's (C-204), every change made by its
/// commands (C-210). Its stamp is read by core's one header reader; another format or version, a
/// key of another type, or signatures the report's rule does not allow (a role not named, one twice,
/// a second when none is named) are refused, never shown.
pub fn read_report(folder: &str, text: &str) -> Result<Change, String> {
    let stamp = veredas_core::schema::stamp(text, "a report").map_err(|e| e.to_string())?;
    if (stamp.format.as_str(), stamp.version) != ("veredas-report", 1) {
        return Err(format!("`{}` version {} is not `veredas-report` version 1: this Oficina reads that one alone", stamp.format, stamp.version));
    }
    let doc: toml_edit::DocumentMut = text.parse().map_err(|e| format!("the report is no TOML: {e}"))?;
    let note = match doc.get("note") {
        None => String::new(),
        Some(v) => v.as_str().ok_or("the report's `note` is no text")?.to_string(),
    };
    let role = |r: &str| -> Result<String, String> {
        match r {
            "tester" | "witness" => Ok(r.to_string()),
            other => Err(format!("`{other}` is no role a report knows (tester, witness)")),
        }
    };
    let mut named: Vec<String> = Vec::new();
    if let Some(v) = doc.get("test").and_then(|t| t.get("sign")) {
        for r in v.as_array().ok_or("the report's `test.sign` is no list")?.iter() {
            let r = role(r.as_str().ok_or("a role of `test.sign` is no text")?)?;
            if named.contains(&r) {
                return Err(format!("`test.sign` names `{r}` twice"));
            }
            named.push(r);
        }
    }
    let mut signatures: Vec<(String, String, String)> = Vec::new();
    // The signatures as tables, written `[[signature]]` or inline (`signature = []` when none, as
    // comissionador's writer leaves an empty list).
    let tables: Vec<Box<dyn toml_edit::TableLike>> = match doc.get("signature") {
        None => Vec::new(),
        Some(toml_edit::Item::ArrayOfTables(a)) => a.iter().map(|t| Box::new(t.clone()) as Box<dyn toml_edit::TableLike>).collect(),
        Some(toml_edit::Item::Value(toml_edit::Value::Array(a))) => a
            .iter()
            .map(|v| v.as_inline_table().map(|t| Box::new(t.clone()) as Box<dyn toml_edit::TableLike>).ok_or("a signature is no table"))
            .collect::<Result<_, _>>()?,
        Some(_) => return Err("the report's `signature` is no list of tables".to_string()),
    };
    if !tables.is_empty() || doc.get("signature").is_some() {
        for t in &tables {
            let field = |k: &str| t.get(k).and_then(|v| v.as_str()).map(str::to_string).ok_or_else(|| format!("a signature without its `{k}` as text"));
            let r = role(&field("role")?)?;
            if !named.is_empty() && !named.contains(&r) {
                return Err(format!("a signature as `{r}`, a role its test does not name"));
            }
            if signatures.iter().any(|(s, _, _)| *s == r) {
                return Err(format!("two signatures as `{r}`"));
            }
            if named.is_empty() && !signatures.is_empty() {
                return Err("a second signature where its test names no role".to_string());
            }
            signatures.push((r, field("name")?, field("at")?));
        }
    }
    let awaiting: Vec<String> = named.iter().filter(|r| !signatures.iter().any(|(s, _, _)| s == *r)).cloned().collect();
    let standing = if !awaiting.is_empty() {
        format!("awaiting {}", awaiting.join(", "))
    } else if !signatures.is_empty() {
        "signed".to_string()
    } else {
        "unsigned".to_string()
    };
    Ok(Change::Changed { folder: folder.to_string(), note, signatures, awaiting, standing })
}

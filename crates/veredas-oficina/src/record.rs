//! The record of a kept run drawn as a document (C-259), the model: comissionador's report
//! (`veredas-report` 1, `docs/report-schema.md`) read in full by a reader of Oficina's own, the
//! run's folder read whole beside it (the test that ran, its function files, the evidence's CSV
//! files), and what the document says, block by block, which the window draws as PDF.
//!
//! The record, its keeping, its note and signatures and the standing's rule are comissionador's
//! (C-204, its commands C-210); Oficina links nothing of comissionador's (L5) and states none of it:
//! the reader refuses what the reference says the engine refuses, a key the format does not know
//! among it, and the document draws what the record holds, its standing by the report's own rule.

use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// The format and version this reader knows.
pub const REPORT: &str = "veredas-report";
pub const REPORT_VERSION: u32 = 1;
/// The report's file in a run's folder, written last.
pub const REPORT_FILE: &str = "report.toml";
/// The copy of the test that ran, in the run's folder.
pub const TEST_FILE: &str = "test.test";
/// The longest test id a page's head names whole: comissionador's bound on a test's id (`MAX_ID`);
/// a report edited by hand past it has its id cut there in the head, whole in the body.
pub const HEAD_ID: usize = 64;
/// The rows of each table's evidence the document draws; how many more its file holds is said.
pub const EVIDENCE_ROWS: usize = 500;
/// The longest text of the run's folder drawn whole (the test that ran, a function file): 1 MiB,
/// the tree's bound on a file it reads (C-251); a longer one is named with its size.
pub const TEXT_DRAWN: u64 = 1 << 20;
/// The longest report read: 16 MiB.
pub const REPORT_READ: u64 = 16 << 20;
/// The columns every evidence file begins with (`docs/report-schema.md`, the evidence).
pub const EVIDENCE_HEAD: [&str; 5] = ["time", "arrival", "source", "key", "seq"];

/// The longest table name kept as its evidence's file name (the reference's plain name).
const PLAIN_NAME: usize = 64;
/// The roles a report knows.
const ROLES: [&str; 2] = ["tester", "witness"];
/// The names Windows keeps for a device, whatever the case and the extension, by their stem: a
/// table of such a name keeps its evidence by its place (the reference's plain name).
const DEVICES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
    "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9", "COM\u{b9}", "COM\u{b2}", "COM\u{b3}", "LPT\u{b9}", "LPT\u{b2}",
    "LPT\u{b3}",
];

/// `O_NONBLOCK`, the same on every Linux architecture the suite builds for: a pipe opened with it
/// does not wait for a writer.
#[cfg(target_os = "linux")]
const OPEN_NOT_WAITING: i32 = 0o4000;

/// A run's report, every key the reference names.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub format: String,
    pub version: u32,
    /// The tester's note, empty when none.
    #[serde(default)]
    pub note: String,
    pub test: TestPart,
    pub run: RunPart,
    #[serde(default, rename = "step")]
    pub steps: Vec<StepPart>,
    #[serde(default, rename = "criterion")]
    pub criteria: Vec<CriterionPart>,
    #[serde(default)]
    pub reported: Vec<ReportedPart>,
    #[serde(default, rename = "write")]
    pub writes: Vec<WritePart>,
    #[serde(default)]
    pub evidence: Vec<EvidencePart>,
    #[serde(default, rename = "signature")]
    pub signatures: Vec<Signature>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestPart {
    pub id: String,
    pub title: String,
    pub file: String,
    #[serde(default)]
    pub functions: Vec<FunctionPart>,
    /// The roles the test names to sign, each once.
    #[serde(default)]
    pub sign: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FunctionPart {
    pub used_as: String,
    pub file: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunPart {
    pub number: u32,
    pub mode: String,
    pub session: String,
    pub from: String,
    pub to: String,
    pub verdict: String,
    #[serde(default)]
    pub decided_at: Option<String>,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepPart {
    pub step: String,
    pub attempt: u32,
    /// Absent for a step the run stopped inside.
    #[serde(default)]
    pub outcome: Option<String>,
    pub detail: String,
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CriterionPart {
    pub step: String,
    pub attempt: u32,
    pub text: String,
    #[serde(default)]
    pub measured: Vec<String>,
    pub result: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportedPart {
    pub step: String,
    pub attempt: u32,
    pub text: String,
    pub note: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WritePart {
    pub step: String,
    pub attempt: u32,
    pub text: String,
    pub sent: bool,
    pub answer: String,
    pub ok: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidencePart {
    pub table: String,
    pub file: String,
    pub rows: u64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signature {
    pub role: String,
    pub name: String,
    pub at: String,
}

impl Report {
    /// The roles the test names that have not signed, in the test's order.
    pub fn awaiting(&self) -> Vec<String> {
        self.test.sign.iter().filter(|r| !self.signatures.iter().any(|g| g.role == **r)).cloned().collect()
    }

    /// The report's standing by its own rule: `awaiting <roles>` while a role the test names has
    /// not signed, `signed` once each has (or anyone has, when it names none), `unsigned` before.
    pub fn standing(&self) -> String {
        let awaiting = self.awaiting();
        if !awaiting.is_empty() {
            format!("awaiting {}", awaiting.join(", "))
        } else if !self.signatures.is_empty() {
            "signed".to_string()
        } else {
            "unsigned".to_string()
        }
    }
}

/// Read a report's text: its stamp by core's one header reader (another format or version refused
/// by name), then the whole file, a key the format does not know or a key of another type refused,
/// then every value the reference gives a set or a form judged ([`judge`]).
pub fn parse(text: &str) -> Result<Report, String> {
    let stamp = veredas_core::schema::stamp(text, "a report").map_err(|e| e.to_string())?;
    if (stamp.format.as_str(), stamp.version) != (REPORT, REPORT_VERSION) {
        return Err(format!("`{}` version {} is not `{REPORT}` version {REPORT_VERSION}: this Oficina reads that one alone", stamp.format, stamp.version));
    }
    let r: Report = toml::from_str(text).map_err(|e| e.to_string().trim_end().to_string())?;
    judge(&r)?;
    Ok(r)
}

/// Whether a text is a moment in the reference's form, `YYYY-MM-DD HH:MM:SS.mmm`: its 23 bytes
/// digits but for the separators in their places, a day the calendar has (the Gregorian calendar,
/// carried back to the year 0), the hours under 24, the minutes and the seconds under 60.
pub fn is_moment(text: &str) -> bool {
    const FORM: &[u8; 23] = b"dddd-dd-dd dd:dd:dd.ddd";
    let b = text.as_bytes();
    if b.len() != 23 || !FORM.iter().zip(b).all(|(f, c)| if *f == b'd' { c.is_ascii_digit() } else { f == c }) {
        return false;
    }
    let n = |from: usize, to: usize| text[from..to].parse::<u32>().unwrap_or(u32::MAX);
    let (year, month, day) = (n(0, 4), n(5, 7), n(8, 10));
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&day) && n(11, 13) < 24 && n(14, 16) < 60 && n(17, 19) < 60
}

/// Whether a table's name is plain (ASCII letters, digits, `_` and `-`, 64 at most, no name Windows
/// keeps for a device): its evidence is then `evidence/<table>.csv`, else `evidence/table.<n>.csv`.
pub fn evidence_file(place: usize, table: &str) -> String {
    let stem = table.split('.').next().unwrap_or(table).trim_end_matches(' ');
    let device = DEVICES.iter().any(|d| d.eq_ignore_ascii_case(stem));
    if !table.is_empty() && table.len() <= PLAIN_NAME && !device && table.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        format!("evidence/{table}.csv")
    } else {
        format!("evidence/table.{place}.csv")
    }
}

/// Every value of a report the reference gives a set or a form: the mode, the verdict, the
/// outcomes, the roles, the moments, the attempts and the run's number from 1, the files where the
/// run's folder keeps them, each table's evidence once whatever its ASCII case, and the signatures
/// the report's rule allows (a role the test names, each once; one alone when it names none; a name
/// holding a letter or a digit).
pub fn judge(r: &Report) -> Result<(), String> {
    let one_of = |key: &str, value: &str, set: &[&str]| -> Result<(), String> {
        if set.contains(&value) { Ok(()) } else { Err(format!("`{key}` is `{value}`: {}", set.iter().map(|s| format!("`{s}`")).collect::<Vec<_>>().join(", "))) }
    };
    let moment = |key: &str, value: &str| -> Result<(), String> {
        if is_moment(value) { Ok(()) } else { Err(format!("`{key}` is `{value}`: a moment is `YYYY-MM-DD HH:MM:SS.mmm`")) }
    };
    let from_one = |key: &str, n: u32| -> Result<(), String> { if n >= 1 { Ok(()) } else { Err(format!("`{key}` is 0: it counts from 1")) } };
    one_of("run.mode", &r.run.mode, &["live", "replay"])?;
    one_of("run.verdict", &r.run.verdict, &["passed", "failed", "aborted"])?;
    from_one("run.number", r.run.number)?;
    moment("run.from", &r.run.from)?;
    moment("run.to", &r.run.to)?;
    one_of("test.file", &r.test.file, &[TEST_FILE])?;
    for (i, f) in r.test.functions.iter().enumerate() {
        one_of("test.functions.file", &f.file, &[&format!("functions/{}.fn", i + 1)])?;
    }
    for s in &r.steps {
        from_one("step.attempt", s.attempt)?;
        if let Some(o) = &s.outcome {
            one_of("step.outcome", o, &["pass", "fail", "timeout", "error"])?;
        }
        moment("step.from", &s.from)?;
        moment("step.to", &s.to)?;
    }
    for c in &r.criteria {
        from_one("criterion.attempt", c.attempt)?;
    }
    for x in &r.reported {
        from_one("reported.attempt", x.attempt)?;
    }
    for w in &r.writes {
        from_one("write.attempt", w.attempt)?;
    }
    let mut tables = std::collections::BTreeSet::new();
    for (i, e) in r.evidence.iter().enumerate() {
        if !tables.insert(e.table.to_ascii_lowercase()) {
            return Err(format!("`evidence.table` `{}` is given twice", e.table));
        }
        let kept = evidence_file(i + 1, &e.table);
        if e.file != kept {
            return Err(format!("`evidence.file` is `{}`: `{kept}`", e.file));
        }
    }
    let mut named = std::collections::BTreeSet::new();
    for role in &r.test.sign {
        one_of("test.sign", role, &ROLES)?;
        if !named.insert(role.as_str()) {
            return Err(format!("`test.sign` names `{role}` twice"));
        }
    }
    let mut signed = std::collections::BTreeSet::new();
    for g in &r.signatures {
        if !ROLES.contains(&g.role.as_str()) {
            return Err(format!("a signature's role is `tester` or `witness`, not `{}`", g.role));
        }
        if !g.name.chars().any(char::is_alphanumeric) {
            return Err(format!("a signature names its signer, a name with a letter or a digit, not `{}`", g.name));
        }
        moment("signature.at", &g.at)?;
        if !named.is_empty() && (!named.contains(g.role.as_str()) || !signed.insert(g.role.as_str())) {
            let roles: Vec<String> = r.test.sign.iter().map(|x| format!("`{x}`")).collect();
            return Err(format!("a signature as `{}`: the test names {} to sign, each once", g.role, roles.join(" and ")));
        }
    }
    if named.is_empty() && r.signatures.len() > 1 {
        return Err("two signatures on a report whose test names no role to sign: the first froze it".to_string());
    }
    Ok(())
}

/// A text of the run's folder: whole, or over [`TEXT_DRAWN`] with its size.
#[derive(Clone, Debug, PartialEq)]
pub enum Text {
    Whole(String),
    Over(u64),
}

/// A table's evidence as its file holds it: its header, its first [`EVIDENCE_ROWS`] rows, and how
/// many rows it holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Evidence {
    pub head: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub count: u64,
}

/// A kept run read whole: its report, the SHA-256 of the report's bytes, the test that ran, its
/// function files and its evidence, in the report's order.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    /// The run's folder, as the document names it.
    pub folder: String,
    pub report: Report,
    pub sha256: String,
    pub test: Text,
    pub functions: Vec<Text>,
    pub evidence: Vec<Evidence>,
}

/// Open a file of the run's folder for reading, only when it is a file of its own: a folder, a
/// pipe or a device refused by name (a pipe's open waits for a writer, a device reads without end),
/// looked at by its name, then opened without waiting and judged by what was opened. Its length.
fn open(path: &Path) -> Result<(std::fs::File, u64), String> {
    let not_a_file = || "not a file (a folder, a pipe or a device)".to_string();
    if !std::fs::metadata(path).map_err(|e| e.to_string())?.is_file() {
        return Err(not_a_file());
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "linux")]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, OPEN_NOT_WAITING);
    let file = options.open(path).map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err(not_a_file());
    }
    Ok((file, meta.len()))
}

/// A file's bytes, read to its length, `bound` at most (longer: none, with its length); one that
/// reads past its length refused.
fn bytes(path: &Path, bound: u64) -> Result<Result<Vec<u8>, u64>, String> {
    let (file, len) = open(path)?;
    if len > bound {
        return Ok(Err(len));
    }
    let mut out = Vec::new();
    file.take(len.saturating_add(1)).read_to_end(&mut out).map_err(|e| e.to_string())?;
    if out.len() as u64 > len {
        return Err("not a file of its own: it reads past its length".to_string());
    }
    Ok(Ok(out))
}

fn text(path: &Path, name: &str) -> Result<Text, String> {
    match bytes(path, TEXT_DRAWN).map_err(|e| format!("{name}: {e}"))? {
        Ok(b) => String::from_utf8(b).map(Text::Whole).map_err(|_| format!("{name}: not UTF-8 text")),
        Err(len) => Ok(Text::Over(len)),
    }
}

/// A table's evidence read as the reference writes it: comma-separated cells, a cell quoted when it
/// holds a comma, a quote or a line end (a carriage return outside one refused), its quotes doubled,
/// each row ending in a line feed (the last one's may be missing); a header beginning with [`EVIDENCE_HEAD`], then rows of as many
/// cells, UTF-8 text.
fn evidence(path: &Path, name: &str) -> Result<Evidence, String> {
    #[derive(Clone, Copy, PartialEq)]
    enum At {
        Start,
        Plain,
        Quoted,
        Closed,
    }
    let fail = |row: u64, why: &str| format!("{name}, line {row}: {why}");
    let (file, _) = open(path).map_err(|e| format!("{name}: {e}"))?;
    let mut input = BufReader::new(file);
    let mut head: Option<Vec<String>> = None;
    let (mut rows, mut count) = (Vec::new(), 0u64);
    let (mut cells, mut cell): (Vec<Vec<u8>>, Vec<u8>) = (Vec::new(), Vec::new());
    let mut at = At::Start;
    // The line a row begins on, as a person counts them in the file.
    let (mut line, mut row_line) = (1u64, 1u64);
    let mut end = |cells: &mut Vec<Vec<u8>>, row_line: u64| -> Result<(), String> {
        let texts = std::mem::take(cells).into_iter().map(String::from_utf8).collect::<Result<Vec<_>, _>>().map_err(|_| fail(row_line, "not UTF-8 text"))?;
        match &head {
            None => {
                if texts.len() < EVIDENCE_HEAD.len() || texts[..EVIDENCE_HEAD.len()] != EVIDENCE_HEAD {
                    return Err(fail(row_line, &format!("its header does not begin `{}`", EVIDENCE_HEAD.join(","))));
                }
                head = Some(texts);
            }
            Some(h) => {
                if texts.len() != h.len() {
                    let n = texts.len();
                    return Err(fail(row_line, &format!("a row of {n} cell{} under a header of {}", if n == 1 { "" } else { "s" }, h.len())));
                }
                count += 1;
                if rows.len() < EVIDENCE_ROWS {
                    rows.push(texts);
                }
            }
        }
        Ok(())
    };
    loop {
        let buf = input.fill_buf().map_err(|e| format!("{name}: {e}"))?;
        if buf.is_empty() {
            break;
        }
        let n = buf.len();
        for &b in buf {
            match (at, b) {
                (At::Start, b'"') => at = At::Quoted,
                (At::Start | At::Plain | At::Closed, b',') => {
                    cells.push(std::mem::take(&mut cell));
                    at = At::Start;
                }
                (At::Start | At::Plain | At::Closed, b'\n') => {
                    cells.push(std::mem::take(&mut cell));
                    end(&mut cells, row_line)?;
                    line += 1;
                    row_line = line;
                    at = At::Start;
                }
                // The reference quotes a cell holding a carriage return: one outside a quoted cell
                // (a file saved with Windows' line ends among them) is not its writing.
                (At::Start | At::Plain | At::Closed, b'\r') => return Err(fail(line, "a carriage return outside a quoted cell")),
                (At::Plain, b'"') => return Err(fail(line, "a quote inside a cell that is not quoted")),
                (At::Start | At::Plain, x) => {
                    cell.push(x);
                    at = At::Plain;
                }
                (At::Quoted, b'"') => at = At::Closed,
                (At::Quoted, x) => {
                    if x == b'\n' {
                        line += 1;
                    }
                    cell.push(x);
                }
                (At::Closed, b'"') => {
                    cell.push(b'"');
                    at = At::Quoted;
                }
                (At::Closed, _) => return Err(fail(line, "a quoted cell followed by more than a comma or a line's end")),
            }
        }
        input.consume(n);
    }
    match at {
        At::Quoted => return Err(fail(row_line, "a quoted cell never closed")),
        At::Start if cells.is_empty() => {}
        _ => {
            cells.push(cell);
            end(&mut cells, row_line)?;
        }
    }
    let head = head.ok_or_else(|| format!("{name}: no header"))?;
    Ok(Evidence { head, rows, count })
}

/// Read the report of the kept run in `dir` ([`REPORT_FILE`], a file of its own read to its length,
/// [`REPORT_READ`] at most) and judge it ([`parse`]): the report, and the SHA-256 of its bytes.
pub fn report(dir: &Path) -> Result<(Report, String), String> {
    let bytes = match bytes(&dir.join(REPORT_FILE), REPORT_READ).map_err(|e| format!("{REPORT_FILE}: {e}"))? {
        Ok(b) => b,
        Err(len) => return Err(format!("{REPORT_FILE}: {len} bytes, over the 16 MiB a report is read to")),
    };
    let sha256 = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
    let text = String::from_utf8(bytes).map_err(|_| format!("{REPORT_FILE}: not UTF-8 text"))?;
    let report = parse(&text).map_err(|e| format!("{REPORT_FILE}: {e}"))?;
    Ok((report, sha256))
}

/// Read the kept run in `dir`, named `folder` in the document: its report ([`report`]), and every
/// file the report names, each a file of its own: the test that ran and its function files as
/// UTF-8 text (one over [`TEXT_DRAWN`] named with its size), and each table's evidence, whose rows
/// must be as many as its report says. A record that is not whole is refused with what is missing
/// or differs.
pub fn read(dir: &Path, folder: &str) -> Result<Record, String> {
    let (report, sha256) = report(dir)?;
    let test = text(&dir.join(&report.test.file), &report.test.file)?;
    let functions = report.test.functions.iter().map(|f| text(&dir.join(&f.file), &f.file)).collect::<Result<Vec<_>, _>>()?;
    let mut tables = Vec::new();
    for e in &report.evidence {
        let read = evidence(&dir.join(&e.file), &e.file)?;
        if read.count != e.rows {
            return Err(format!("{}: {} rows, where its report says {}", e.file, read.count, e.rows));
        }
        tables.push(read);
    }
    Ok(Record { folder: folder.to_string(), report, sha256, test, functions, evidence: tables })
}

/// A record the project keeps, as the Runs pane lists it (C-260): its run's folder (relative to the
/// project's folder, `/` between its parts) and, read by [`report`], its test's id, its run's
/// number, its verdict and its standing, or why its report cannot be read.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub folder: String,
    pub read: Result<(String, u32, String, String), String>,
}

impl Kept {
    /// The record as the list says it: `<id> run <n>: <verdict>, <standing>`, or `<folder>: <why>`.
    pub fn said(&self) -> String {
        match &self.read {
            Ok((id, n, verdict, standing)) => format!("{id} run {n}: {verdict}, {standing}"),
            Err(why) => format!("{}: {why}", self.folder),
        }
    }
}

/// Whether `name` is a run's folder as comissionador names one: its number from 1, in four digits
/// at least (`0001`, `10000`), no other leading zero.
pub fn is_run_folder(name: &str) -> bool {
    name.bytes().all(|b| b.is_ascii_digit()) && name.parse::<u32>().is_ok_and(|n| n >= 1 && format!("{n:04}") == name)
}

/// The records kept under the project's folder `project` (C-260): every `runs/<test's folder>/<run>/`
/// holding a report, wherever a `runs` folder stands (beside each test, as comissionador keeps a
/// test's runs unless told otherwise); hidden folders (a name beginning with `.`) and links not
/// followed, a `runs` folder's own folders not searched for further `runs`, a run's folder with no
/// report (a run being kept, or cut short) passed over. In the order of their test folders' paths,
/// then newest run first. A folder that cannot be read is passed over.
pub fn kept_runs(project: &Path) -> Vec<Kept> {
    fn dirs(dir: &Path) -> Vec<(String, std::path::PathBuf)> {
        let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
        let mut out: Vec<(String, std::path::PathBuf)> = entries
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| e.file_name().into_string().ok().map(|n| (n, e.path())))
            .filter(|(n, _)| !n.starts_with('.'))
            .collect();
        out.sort();
        out
    }
    fn walk(dir: &Path, rel: &str, out: &mut Vec<Kept>) {
        for (name, path) in dirs(dir) {
            let here = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if name != "runs" {
                walk(&path, &here, out);
                continue;
            }
            for (test, test_path) in dirs(&path) {
                let mut runs: Vec<(u32, String, std::path::PathBuf)> = dirs(&test_path)
                    .into_iter()
                    .filter(|(n, p)| is_run_folder(n) && p.join(REPORT_FILE).symlink_metadata().is_ok())
                    .map(|(n, p)| (n.parse().unwrap_or(0), n, p))
                    .collect();
                runs.sort_by(|a, b| b.0.cmp(&a.0));
                for (_, n, run) in runs {
                    let read = report(&run).map(|(r, _)| {
                        let standing = r.standing();
                        (r.test.id, r.run.number, r.run.verdict, standing)
                    });
                    out.push(Kept { folder: format!("{here}/{test}/{n}"), read });
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(project, "", &mut out);
    out
}

/// The default name of a record's document: the test's id and the run's number, `<id>-<nnnn>.pdf`
/// as the run's folder numbers it; a character a file name cannot hold on Windows or Linux (`<>:"/\|?*`
/// or a control) written `_`.
pub fn document_name(r: &Report) -> String {
    let id: String = r.test.id.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    format!("{id}-{:04}.pdf", r.run.number)
}

/// A test's id as a page's head names it: whole up to [`HEAD_ID`] characters, else its first ones
/// and `…`.
pub fn head_id(id: &str) -> String {
    if id.chars().count() <= HEAD_ID { id.to_string() } else { id.chars().take(HEAD_ID).collect::<String>() + "…" }
}

fn yes(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

/// What the document of a record says, block by block, for the window to draw (C-259): a JSON
/// object with its `title` and `creator` (the PDF's own), each page's `header` (left and right) and
/// `footer`, and its `blocks`, each one of `title`, `subtitle`, `heading`, `subheading`, `para`,
/// `code` (a `text`), `fields` (`rows` of a name and its value, and `mono` after them for a value set
/// in the fixed-width type: the report's SHA-256, whose 64 characters then fit one line whatever
/// they are) and `table` (its `head`, its `rows`,
/// the share of the width each column takes in `widths`, none for an evidence's columns, and
/// `small`). Every text is the record's own, drawn as its characters.
pub fn document(r: &Record) -> Value {
    let p = &r.report;
    let mut blocks: Vec<Value> = Vec::new();
    let mut add = |b: Value| blocks.push(b);
    let para = |t: &str| json!({"kind": "para", "text": t});
    let heading = |t: &str| json!({"kind": "heading", "text": t});
    let table = |head: &[&str], rows: Vec<Vec<String>>, widths: &[u32]| json!({"kind": "table", "head": head, "rows": rows, "widths": widths, "small": false});
    let standing = p.standing();
    add(json!({"kind": "title", "text": "Acceptance report"}));
    add(json!({"kind": "subtitle", "text": format!("{}: {}", p.test.id, p.test.title)}));
    let to_sign = if p.test.sign.is_empty() { "anyone, once: the first signature signs it".to_string() } else { p.test.sign.join(", ") };
    add(json!({"kind": "fields", "rows": [
        ["Verdict", p.run.verdict],
        ["Decided at", p.run.decided_at.clone().unwrap_or_else(|| "no step".to_string())],
        ["Reason", p.run.reason],
        ["Standing", standing],
        ["To sign", to_sign],
        ["Run", p.run.number.to_string()],
        ["Mode", p.run.mode],
        ["Session", p.run.session],
        ["Window", format!("{} to {}, on the plant's clock", p.run.from, p.run.to)],
        ["Record", format!("{}/{REPORT_FILE}", r.folder)],
        ["Its SHA-256", r.sha256, "mono"],
    ]}));
    add(heading("Signatures"));
    if p.signatures.is_empty() {
        add(para("No signature."));
    } else {
        add(table(&["Role", "Name", "At"], p.signatures.iter().map(|g| vec![g.role.clone(), g.name.clone(), g.at.clone()]).collect(), &[16, 50, 34]));
    }
    let awaiting = p.awaiting();
    if !awaiting.is_empty() {
        add(para(&format!("Awaiting: {}.", awaiting.join(", "))));
    }
    add(heading("The tester's note"));
    if p.note.is_empty() {
        add(para("No note."));
    } else if p.note.trim().is_empty() {
        // A note of no character but blanks is said, as a text of the run's folder is.
        add(para(&format!("It holds blanks alone: {} bytes.", p.note.len())));
    } else {
        add(para(&p.note));
    }
    add(heading("Steps"));
    if p.steps.is_empty() {
        add(para("No step was taken."));
    } else {
        let rows = p.steps.iter().map(|s| vec![s.step.clone(), s.attempt.to_string(), s.outcome.clone().unwrap_or_else(|| "stopped inside".to_string()), s.from.clone(), s.to.clone(), s.detail.clone()]).collect();
        add(table(&["Step", "Attempt", "Outcome", "From", "To", "Detail"], rows, &[11, 10, 10, 17, 17, 35]));
    }
    add(heading("Criteria"));
    if p.criteria.is_empty() {
        add(para("No criterion was judged."));
    } else {
        let rows = p.criteria.iter().map(|c| vec![c.step.clone(), c.attempt.to_string(), c.text.clone(), c.measured.join("\n"), c.result.clone()]).collect();
        add(table(&["Step", "Attempt", "Criterion", "Measured", "Result"], rows, &[11, 10, 35, 24, 20]));
    }
    add(heading("Values reported"));
    if p.reported.is_empty() {
        add(para("Nothing was reported."));
    } else {
        let rows = p.reported.iter().map(|x| vec![x.step.clone(), x.attempt.to_string(), x.text.clone(), (if x.note { "note" } else { "value" }).to_string()]).collect();
        add(table(&["Step", "Attempt", "Reported", "Kind"], rows, &[11, 10, 67, 12]));
    }
    add(heading("Gated writes"));
    if p.writes.is_empty() {
        add(para("No gated write was made."));
    } else {
        let rows = p.writes.iter().map(|w| vec![w.step.clone(), w.attempt.to_string(), w.text.clone(), yes(w.sent).to_string(), w.answer.clone(), yes(w.ok).to_string()]).collect();
        add(table(&["Step", "Attempt", "Write", "Sent", "Answer", "Done"], rows, &[11, 10, 31, 8, 32, 8]));
    }
    add(heading("Evidence"));
    if p.evidence.is_empty() {
        add(para("The test reads no table."));
    } else {
        add(table(&["Table", "File", "Rows"], p.evidence.iter().map(|e| vec![e.table.clone(), e.file.clone(), e.rows.to_string()]).collect(), &[34, 50, 16]));
        for (e, read) in p.evidence.iter().zip(&r.evidence) {
            add(json!({"kind": "subheading", "text": format!("{}: {}", e.table, e.file)}));
            if read.count == 0 {
                add(para("No row in the run's window."));
                continue;
            }
            add(json!({"kind": "table", "head": read.head, "rows": read.rows, "widths": [], "small": true}));
            if read.count > read.rows.len() as u64 {
                add(para(&format!("The first {} of its {} rows; every one is in {}.", read.rows.len(), read.count, e.file)));
            }
        }
    }
    add(heading("The test that ran"));
    let mut code = |name: String, t: &Text| {
        add(json!({"kind": "subheading", "text": name}));
        match t {
            // A text of no character but blanks is said, not drawn as lines that show nothing.
            Text::Whole(s) if s.is_empty() => add(para("It is empty.")),
            Text::Whole(s) if s.trim().is_empty() => add(para(&format!("It holds blanks alone: {} bytes.", s.len()))),
            Text::Whole(s) => add(json!({"kind": "code", "text": s})),
            Text::Over(len) => add(para(&format!("Not drawn: {len} bytes, over the 1 MiB a text is drawn to."))),
        }
    };
    code(p.test.file.clone(), &r.test);
    for (f, t) in p.test.functions.iter().zip(&r.functions) {
        code(format!("{}, used as {}", f.file, f.used_as), t);
    }
    json!({
        "title": format!("Acceptance report: {}, run {}", p.test.id, p.run.number),
        "creator": format!("Oficina {}", env!("CARGO_PKG_VERSION")),
        "header": [format!("{} · run {}", head_id(&p.test.id), p.run.number), format!("{} · {}", p.run.verdict, standing)],
        "footer": format!("Drawn from {}/{REPORT_FILE} by Oficina {}", r.folder, env!("CARGO_PKG_VERSION")),
        "blocks": blocks,
    })
}

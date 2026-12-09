//! The runs folder (`docs/comissionador-plan.md`, phase 4; `docs/report-schema.md`): every run
//! kept under `runs/<id>/<nnnn>/` with the exact text that ran, its acceptance report and the rows
//! it read; read back, listed, noted and signed.
//!
//! The report is a TOML file, `veredas-report` version 1, the record of the run; a PDF or a page is
//! a drawing of it (`docs/questions.md` Q312, taken: (a) and (d)). A signed report is frozen: the
//! engine refuses a note or a second signature on it, a correction being a new run. That is the
//! engine's refusal alone, nothing sealed in the file, so a later ruling can change it.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::check::Checked;
use crate::eval::{Value, time_text};
use crate::plant::{Plant, Table};
use crate::run::{RunMode, RunResult};

/// The report's format and the one version this reader knows.
pub const REPORT_FORMAT: &str = "veredas-report";
pub const REPORT_VERSION: u32 = 1;
const REPORT_NOUN: &str = "a report";
/// The report's file in a run's folder; written last, so a folder holding it is a whole run.
pub const REPORT_FILE: &str = "report.toml";
/// The copy of the test that ran.
pub const TEST_FILE: &str = "test.test";
/// The file a run's folder holds once its report has been changed, locked while it is: a note or a
/// signature reads the report, judges it and writes it under that lock, one change at a time.
pub const LOCK_FILE: &str = "report.lock";
/// The roles a signer signs as.
pub use crate::model::ROLES;

/// Why a run was not kept, or a report not read or changed.
#[derive(Debug, Error)]
pub enum RecordError {
    #[error("{path}: {source}")]
    Io { path: String, source: std::io::Error },
    #[error("{path}: {reason}")]
    NotAReport { path: String, reason: String },
    #[error("the test has no `id`, so its runs have no folder")]
    NoId,
    #[error("the store did not answer for the evidence of `{table}`: {reason}")]
    Evidence { table: String, reason: String },
    #[error("{path}: the report is signed, so it is frozen: a correction is a new run")]
    Signed { path: String },
    #[error("{0}")]
    BadSignature(String),
    /// The test's folder holds a run numbered as high as a number goes.
    #[error("{path}: no run number is left past {last}")]
    NoNumber { path: String, last: u32 },
    /// A role the test names that has signed already.
    #[error("{path}: `{role}` has signed it already")]
    SignedAs { path: String, role: String },
    /// A moment of the run a report cannot hold (a year past 9999 or before 0000).
    #[error("the run's moment `{0}` is no moment a report holds: a moment is `YYYY-MM-DD HH:MM:SS.mmm`")]
    Moment(String),
}

fn io(path: &Path) -> impl Fn(std::io::Error) -> RecordError + '_ {
    move |source| RecordError::Io { path: path.display().to_string(), source }
}

/// The acceptance report of one run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
    #[serde(default, rename = "reported")]
    pub reported: Vec<ReportedPart>,
    #[serde(default, rename = "write")]
    pub writes: Vec<WritePart>,
    #[serde(default, rename = "evidence")]
    pub evidence: Vec<EvidencePart>,
    #[serde(default, rename = "signature")]
    pub signatures: Vec<Signature>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestPart {
    pub id: String,
    pub title: String,
    /// The copy of the test that ran, in the run's folder.
    pub file: String,
    #[serde(default)]
    pub functions: Vec<FunctionPart>,
    /// The roles the test names to sign the report (Q312 (e)); none when it names none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sign: Vec<String>,
}

/// A function file the test used: as its `use` wrote it, and its copy in the run's folder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FunctionPart {
    pub used_as: String,
    pub file: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunPart {
    pub number: u32,
    /// `live` or `replay`.
    pub mode: String,
    /// The portal session's name.
    pub session: String,
    /// The window the run covered on the store's axis, as the plant's clock reads.
    pub from: String,
    pub to: String,
    /// `passed`, `failed` or `aborted`.
    pub verdict: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_at: Option<String>,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepPart {
    pub step: String,
    pub attempt: u32,
    /// Absent for a step the run stopped inside.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    pub detail: String,
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CriterionPart {
    pub step: String,
    pub attempt: u32,
    pub text: String,
    #[serde(default)]
    pub measured: Vec<String>,
    pub result: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportedPart {
    pub step: String,
    pub attempt: u32,
    pub text: String,
    pub note: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WritePart {
    pub step: String,
    pub attempt: u32,
    pub text: String,
    pub sent: bool,
    pub answer: String,
    pub ok: bool,
}

/// The rows of one table the run read, kept as CSV beside the report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidencePart {
    pub table: String,
    pub file: String,
    pub rows: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Signature {
    /// What the signer signs as: `tester`, `witness`.
    pub role: String,
    pub name: String,
    /// When, as the plant's clock reads.
    pub at: String,
}

impl Report {
    /// Whether anyone has signed it: then it is frozen to notes.
    pub fn is_signed(&self) -> bool {
        !self.signatures.is_empty()
    }

    /// The roles the test names that have not signed yet, in the test's order.
    pub fn awaiting(&self) -> Vec<&str> {
        self.test.sign.iter().map(String::as_str).filter(|r| !self.signatures.iter().any(|g| g.role == *r)).collect()
    }

    /// How the report stands: `awaiting <roles>` while a role the test names has not signed,
    /// `signed` once every one has (or anyone has, when it names none), `unsigned` before.
    pub fn standing(&self) -> String {
        let awaiting = self.awaiting();
        if !awaiting.is_empty() {
            format!("awaiting {}", awaiting.join(", "))
        } else if self.is_signed() {
            "signed".to_string()
        } else {
            "unsigned".to_string()
        }
    }
}

/// A CSV cell: quoted when it holds a comma, a quote or a line end, quotes doubled.
pub fn csv_cell(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text.to_string() }
}

/// The longest plain table name kept as its evidence's file name: portal's own bound on a name,
/// well inside what a file system takes for one.
pub const PLAIN_NAME: usize = 64;

/// The names Windows keeps for a device whatever the case and the extension, by their stem (the
/// suite's list, as the bench's file names judge them, `veredas-maquinar`'s `emit.rs`): a file or
/// a folder of one of them opens the device.
const DEVICES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
    "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9", "COM\u{b9}", "COM\u{b2}", "COM\u{b3}", "LPT\u{b9}", "LPT\u{b2}",
    "LPT\u{b3}",
];

/// Whether a name, by its stem before its first `.` and with the blanks Windows drops from its end,
/// is one Windows keeps for a device.
pub fn device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    DEVICES.iter().any(|d| d.eq_ignore_ascii_case(stem))
}

/// A file name for a table's evidence: its name when it is plain (ASCII letters, digits, `_`, `-`,
/// [`PLAIN_NAME`] at most, no name Windows keeps for a device), else `table.<n>`, its place among
/// the evidence from 1, which no plain name can take.
fn evidence_name(i: usize, table: &str) -> String {
    if !table.is_empty() && table.len() <= PLAIN_NAME && !device_name(table) && table.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        format!("evidence/{table}.csv")
    } else {
        format!("evidence/table.{}.csv", i + 1)
    }
}

/// The folder of a test's runs: `<runs>/<id, lowercased>`.
pub fn test_folder(runs: &Path, c: &Checked) -> Result<PathBuf, RecordError> {
    let id = c.test.id().ok_or(RecordError::NoId)?;
    Ok(runs.join(id.to_ascii_lowercase()))
}

/// A run's folder name: its number in four digits at least (`0001`, `10000`).
fn run_name(n: u32) -> String {
    format!("{n:04}")
}

/// The run numbers kept in a test's folder, as written (`0001`, and past `9999` without a leading
/// zero), from 1, in order; none when the folder is not there, and why when it cannot be read.
fn numbers(dir: &Path) -> Result<Vec<u32>, RecordError> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io(dir)(e)),
    };
    let mut out = Vec::new();
    for entry in entries {
        let name = entry.map_err(io(dir))?.file_name();
        let Some(name) = name.to_str() else { continue };
        if let Some(n) = name.parse::<u32>().ok().filter(|n| *n >= 1 && name.bytes().all(|b| b.is_ascii_digit()) && run_name(*n) == name) {
            out.push(n);
        }
    }
    out.sort_unstable();
    Ok(out)
}

/// Keep a run: the next number in the test's folder, the exact text of the test and of every
/// function file it used, the rows of every table it read over its window as CSV, and its report,
/// written last.
pub fn keep(runs: &Path, c: &Checked, r: &RunResult, mode: &RunMode, plant: &dyn Plant) -> Result<PathBuf, RecordError> {
    let dir = test_folder(runs, c)?;
    // Every moment the report will hold, in its form, before anything is made: a report kept is
    // one `read` reads back.
    for ms in [r.start_ms, r.end_ms].into_iter().chain(r.steps.iter().flat_map(|s| [s.start_ms, s.end_ms])) {
        let t = time_text(ms);
        if !is_moment(&t) {
            return Err(RecordError::Moment(t));
        }
    }
    let functions: Vec<FunctionPart> = c.files.iter().enumerate().map(|(i, u)| FunctionPart { used_as: u.path.clone(), file: format!("functions/{}.fn", i + 1) }).collect();
    // The evidence: every row of every table the run read, stamped in its window; a live run's
    // read once the window's end is far enough past for its last rows to be stored, as every read
    // of a live run is (C-202).
    if let RunMode::Live = mode {
        while plant.now_ms() < r.end_ms + crate::run::SETTLE_MS {
            std::thread::sleep(crate::run::POLL);
        }
    }
    let tables: Vec<Table> = plant.tables().map_err(|e| RecordError::Evidence { table: String::new(), reason: e.to_string() })?;
    // Each file named by the table when its name is plain, else by its place among the evidence
    // written, so no two tables share one.
    let mut evidence = Vec::new();
    let mut csvs = Vec::new();
    for name in &r.tables {
        let Some(t) = tables.iter().find(|t| &t.name == name) else { continue };
        let rows = plant
            .rows(t, r.start_ms.saturating_sub(1), r.end_ms)
            .map_err(|e| RecordError::Evidence { table: name.clone(), reason: e.to_string() })?;
        let mut csv = String::from("time,arrival,source,key,seq");
        for col in &t.columns {
            csv.push(',');
            csv.push_str(&csv_cell(&col.name));
        }
        csv.push('\n');
        for row in &rows {
            // The row's stamp is on the store's axis already; its arrival, on the Unix clock, is put
            // there too, so the two read side by side.
            let mut line = vec![
                time_text(row.time_ms),
                time_text(on_store_axis(row.arrival_ms)),
                csv_cell(&row.source),
                csv_cell(row.key.as_deref().unwrap_or("")),
                row.seq.to_string(),
            ];
            for (_, v) in &row.columns {
                line.push(v.as_ref().map(|v: &Value| csv_cell(&v.to_string())).unwrap_or_default());
            }
            csv.push_str(&line.join(","));
            csv.push('\n');
        }
        let file = evidence_name(evidence.len(), name);
        evidence.push(EvidencePart { table: name.clone(), file, rows: rows.len() as u64 });
        csvs.push(csv);
    }
    let mut report = Report {
        format: REPORT_FORMAT.to_string(),
        version: REPORT_VERSION,
        note: String::new(),
        test: TestPart {
            id: c.test.id().unwrap_or_default().to_string(),
            title: c.test.title.value.clone(),
            file: TEST_FILE.to_string(),
            functions,
            sign: c.test.sign_roles(),
        },
        run: RunPart {
            // Its folder's, once made.
            number: 1,
            mode: mode.mode().to_string(),
            session: plant.name(),
            from: time_text(r.start_ms),
            to: time_text(r.end_ms),
            verdict: r.verdict.to_string(),
            decided_at: r.decided_at.clone(),
            reason: r.reason.clone(),
        },
        steps: r
            .steps
            .iter()
            .map(|s| StepPart {
                step: s.step.clone(),
                attempt: s.attempt,
                outcome: s.outcome.map(|o| o.to_string()),
                detail: s.detail.clone(),
                from: time_text(s.start_ms),
                to: time_text(s.end_ms),
            })
            .collect(),
        criteria: r
            .criteria
            .iter()
            .map(|x| CriterionPart { step: x.step.clone(), attempt: x.attempt, text: x.text.clone(), measured: x.measured.clone(), result: x.result.clone() })
            .collect(),
        reported: r.reported.iter().map(|x| ReportedPart { step: x.step.clone(), attempt: x.attempt, text: x.text.clone(), note: x.note }).collect(),
        writes: r
            .writes
            .iter()
            .map(|w| WritePart { step: w.step.clone(), attempt: w.attempt, text: w.text.clone(), sent: w.sent, answer: w.answer.clone(), ok: w.ok })
            .collect(),
        evidence,
        signatures: Vec::new(),
    };
    // Judged as `read` judges it before any folder is made: a report kept is one `read` reads back.
    judge(&report).map_err(|reason| RecordError::NotAReport { path: dir.display().to_string(), reason })?;
    std::fs::create_dir_all(&dir).map_err(io(&dir))?;
    // The next free number: a folder created, never one another keeper made meanwhile.
    let last = numbers(&dir)?.last().copied().unwrap_or(0);
    let next = |n: u32| n.checked_add(1).ok_or_else(|| RecordError::NoNumber { path: dir.display().to_string(), last: n });
    let mut number = next(last)?;
    let folder = loop {
        let f = dir.join(run_name(number));
        match std::fs::create_dir(&f) {
            Ok(()) => break f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => number = next(number)?,
            Err(e) => return Err(io(&f)(e)),
        }
    };
    report.run.number = number;
    // Every file on the disk, and the folders that name them, before the report names them: the
    // run's own folders, the run's folder, the test's folder that names it and the runs' folder
    // that names that, so a run kept survives a power cut whole or not at all.
    let mut folders = vec![runs.to_path_buf(), dir.clone(), folder.clone()];
    let write = |name: &str, text: &str, folders: &mut Vec<PathBuf>| -> Result<(), RecordError> {
        let p = folder.join(name);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(io(parent))?;
            if !folders.iter().any(|f| f == parent) {
                folders.push(parent.to_path_buf());
            }
        }
        write_synced(&p, text.as_bytes()).map_err(io(&p))
    };
    write(TEST_FILE, &c.text, &mut folders)?;
    for (f, u) in report.test.functions.iter().zip(&c.files) {
        write(&f.file, &u.text, &mut folders)?;
    }
    for (e, csv) in report.evidence.iter().zip(&csvs) {
        write(&e.file, csv, &mut folders)?;
    }
    for f in folders.iter().rev() {
        sync_folder(f).map_err(io(f))?;
    }
    write_report(&folder, &report)?;
    Ok(folder)
}

/// Write a file and wait for the disk to hold it.
fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// Wait for the disk to hold a folder's names. On Unix only: Windows opens no folder as a file,
/// and its file system journals a rename's names itself.
fn sync_folder(path: &Path) -> std::io::Result<()> {
    open_folder(path)?.sync()
}

/// A folder opened to wait on its names later, so a folder that cannot be opened refuses a change
/// before the change is made (C-210's refute round 1).
struct Folder(#[cfg(unix)] std::fs::File);

impl Folder {
    fn sync(&self) -> std::io::Result<()> {
        #[cfg(unix)]
        self.0.sync_all()?;
        Ok(())
    }
}

fn open_folder(path: &Path) -> std::io::Result<Folder> {
    #[cfg(unix)]
    return Ok(Folder(std::fs::File::open(path)?));
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(Folder())
    }
}

/// Write a report into its folder: beside it first, on the disk, then moved into place and the
/// folder's names on the disk, so a reader never meets half a report, nor a report whose files a
/// power cut emptied.
fn write_report(folder: &Path, report: &Report) -> Result<(), RecordError> {
    let names = open_folder(folder).map_err(io(folder))?;
    write_report_into(folder, report, &names)
}

/// The same, the folder opened before: nothing fails past the rename but the wait on its names.
fn write_report_into(folder: &Path, report: &Report, names: &Folder) -> Result<(), RecordError> {
    use std::io::Write;
    let text = toml::to_string(report).map_err(|e| RecordError::NotAReport { path: folder.display().to_string(), reason: e.to_string() })?;
    let tmp = folder.join("report.toml.part");
    // The staging file is this change's own (C-210's refute round 2): one an earlier change left,
    // cut short, is let go; a pipe, a folder, a device or a link in its place is refused, never
    // opened nor followed; it is made only where nothing stands, and taken away again when the
    // write or the move fails, so a failure leaves the report as it was and no staging file.
    match std::fs::symlink_metadata(&tmp) {
        Ok(m) if m.file_type().is_file() => std::fs::remove_file(&tmp).map_err(io(&tmp))?,
        Ok(_) => return Err(RecordError::NotAReport { path: tmp.display().to_string(), reason: "not a file (a folder, a pipe, a device or a link)".to_string() }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(io(&tmp)(e)),
    }
    let written = (|| {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()
    })();
    if let Err(e) = written {
        // Made by this write alone (`create_new`): nothing else's is taken away.
        if !matches!(e.kind(), std::io::ErrorKind::AlreadyExists) {
            let _ = std::fs::remove_file(&tmp);
        }
        return Err(io(&tmp)(e));
    }
    let path = folder.join(REPORT_FILE);
    if let Err(e) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(io(&path)(e));
    }
    names.sync().map_err(io(folder))
}

/// A moment of the Unix clock on the store's axis: the plant's local wall clock at that moment, as
/// portal stamps its rows (`veredas_portal::serve::store_now_ms`).
fn on_store_axis(unix_ms: i64) -> i64 {
    chrono::DateTime::from_timestamp_millis(unix_ms)
        .map(|t| t.with_timezone(&chrono::Local).naive_local().and_utc().timestamp_millis())
        .unwrap_or(unix_ms)
}

/// Change a report under its folder's lock: read, judged by `change`, written; a second change
/// waits for the first to be written. The change is judged once before anything is made, so a
/// change refused, or a folder that holds no report or cannot be opened, leaves the folder as it
/// was, no lock file made (C-210's refute round 1); a lock file that is no file of its own (a pipe
/// opened to write waits for a reader) is refused at once, never waited on.
fn changed(folder: &Path, change: impl Fn(&mut Report) -> Result<(), RecordError>) -> Result<Report, RecordError> {
    change(&mut read(folder)?)?;
    let names = open_folder(folder).map_err(io(folder))?;
    let path = folder.join(LOCK_FILE);
    let mut open = std::fs::OpenOptions::new();
    open.create(true).truncate(false).write(true);
    #[cfg(target_os = "linux")]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut open, 0o4000);
    let lock = open.open(&path).map_err(io(&path))?;
    if !lock.metadata().map_err(io(&path))?.is_file() {
        return Err(RecordError::NotAReport { path: path.display().to_string(), reason: "not a file (a folder, a pipe or a device)".to_string() });
    }
    lock.lock().map_err(io(&path))?;
    // Read and judged again under the lock: another change may have been written meanwhile.
    let mut r = read(folder)?;
    change(&mut r)?;
    write_report_into(folder, &r, &names)?;
    Ok(r)
}

/// Whether a text is a moment in the reference's form, `YYYY-MM-DD HH:MM:SS.mmm`: its 23 bytes
/// digits but for the separators in their places, the seconds under 60, a day the calendar has.
fn is_moment(text: &str) -> bool {
    const FORM: &[u8; 23] = b"dddd-dd-dd dd:dd:dd.ddd";
    let b = text.as_bytes();
    b.len() == 23
        && FORM.iter().zip(b).all(|(f, c)| if *f == b'd' { c.is_ascii_digit() } else { f == c })
        && &text[17..19] < "60"
        && chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S%.3f").is_ok()
}

/// Every value of a report the reference gives a set or a form: the mode, the verdict, the
/// outcomes, the roles, the moments, the attempts and the number from 1, the files where the run's
/// folder keeps them.
fn judge(r: &Report) -> Result<(), String> {
    let one_of = |key: &str, value: &str, set: &[&str]| -> Result<(), String> {
        if set.contains(&value) {
            Ok(())
        } else {
            Err(format!("`{key}` is `{value}`: {}", set.iter().map(|s| format!("`{s}`")).collect::<Vec<_>>().join(", ")))
        }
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
    // Each table once, whatever its ASCII case (the store's names fold it, as some file systems
    // do), its file where the run's folder keeps it: by its name when plain, by its place among
    // the evidence otherwise.
    // A plain name holds no `.` and a place is `table.<n>`, so no two files can be one.
    let mut tables = std::collections::BTreeSet::new();
    for (i, e) in r.evidence.iter().enumerate() {
        if !tables.insert(e.table.to_ascii_lowercase()) {
            return Err(format!("`evidence.table` `{}` is given twice", e.table));
        }
        let kept = evidence_name(i, &e.table);
        if e.file != kept {
            return Err(format!("`evidence.file` is `{}`: `{kept}`", e.file));
        }
    }
    // The roles the test names, each a role and once; a signature then of one of them, once each.
    let mut named = std::collections::BTreeSet::new();
    for role in &r.test.sign {
        one_of("test.sign", role, &ROLES)?;
        if !named.insert(role.as_str()) {
            return Err(format!("`test.sign` names `{role}` twice"));
        }
    }
    let mut signed = std::collections::BTreeSet::new();
    for g in &r.signatures {
        signer(&g.role, &g.name)?;
        moment("signature.at", &g.at)?;
        if !named.is_empty() && (!named.contains(g.role.as_str()) || !signed.insert(g.role.as_str())) {
            return Err(format!("a signature as `{}`: the test names {} to sign, each once", g.role, roles_text(&r.test.sign)));
        }
    }
    if named.is_empty() && r.signatures.len() > 1 {
        return Err("two signatures on a report whose test names no role to sign: the first froze it".to_string());
    }
    Ok(())
}

/// A signature's role and name as the reference states them: the role `tester` or `witness`, the
/// name holding a letter or a digit.
/// Roles as the reference names them: `tester` and `witness`.
fn roles_text(roles: &[String]) -> String {
    let quoted: Vec<String> = roles.iter().map(|r| format!("`{r}`")).collect();
    match quoted.as_slice() {
        [] => "no role".to_string(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

fn signer(role: &str, name: &str) -> Result<(), String> {
    if !ROLES.contains(&role) {
        return Err(format!("a signature's role is `tester` or `witness`, not `{role}`"));
    }
    if !name.chars().any(char::is_alphanumeric) {
        return Err(format!("a signature names its signer, a name with a letter or a digit, not `{name}`"));
    }
    Ok(())
}

/// Read a run's report: its stamp by core's one header reader, then the whole file, a key the
/// format does not know refused, every value judged.
pub fn read(folder: &Path) -> Result<Report, RecordError> {
    let path = folder.join(REPORT_FILE);
    // Read only when it is a file of its own: a pipe in its place never holds the read. A report
    // missing or unreadable is the drive's error, as ever.
    std::fs::metadata(&path).map_err(io(&path))?;
    let text = crate::check::read_file(&path).map_err(|reason| RecordError::NotAReport { path: path.display().to_string(), reason })?;
    parse(&text).map_err(|reason| RecordError::NotAReport { path: path.display().to_string(), reason })
}

/// Read a report's text.
pub fn parse(text: &str) -> Result<Report, String> {
    veredas_core::schema::check(text, REPORT_NOUN, REPORT_FORMAT, REPORT_VERSION).map_err(|e| e.to_string())?;
    let r = toml::from_str::<Report>(text).map_err(|e| e.to_string().trim_end().to_string())?;
    judge(&r)?;
    Ok(r)
}

/// A run's folder with its report, or why the report cannot be read.
pub type Listed = (PathBuf, Result<Report, RecordError>);

/// The runs of a test, newest first: each folder with its report, or why it cannot be read (a
/// folder without one, a run being kept or cut short, is passed over).
pub fn list(runs: &Path, c: &Checked) -> Result<Vec<Listed>, RecordError> {
    let dir = test_folder(runs, c)?;
    let mut out = Vec::new();
    for n in numbers(&dir)?.into_iter().rev() {
        let folder = dir.join(run_name(n));
        let report = folder.join(REPORT_FILE);
        // A folder that cannot be looked into is listed with why, never passed over.
        match report.try_exists() {
            Ok(true) => {
                let read = read(&folder);
                out.push((folder, read));
            }
            Ok(false) => {}
            Err(e) => out.push((folder, Err(io(&report)(e)))),
        }
    }
    Ok(out)
}

/// Set the tester's note; refused once the report is signed.
pub fn note(folder: &Path, text: &str) -> Result<Report, RecordError> {
    changed(folder, |r| {
        if r.is_signed() {
            return Err(RecordError::Signed { path: folder.display().to_string() });
        }
        r.note = text.to_string();
        Ok(())
    })
}

/// Sign the report as `role`, by `name`, now on the plant's clock; refused once anyone has signed
/// (Q312 (d), taken: a second signature, like a note, waits for a new run).
pub fn sign(folder: &Path, role: &str, name: &str) -> Result<Report, RecordError> {
    let (role, name) = (role.trim(), name.trim());
    signer(role, name).map_err(RecordError::BadSignature)?;
    changed(folder, |r| {
        if r.test.sign.is_empty() {
            // No role named: the first signature freezes it (Q312 (d)).
            if r.is_signed() {
                return Err(RecordError::Signed { path: folder.display().to_string() });
            }
        } else {
            // The roles the test names each sign once (Q312 (e)); frozen once all have.
            if !r.test.sign.iter().any(|x| x == role) {
                return Err(RecordError::BadSignature(format!("the test names {} to sign, not `{role}`", roles_text(&r.test.sign))));
            }
            if r.signatures.iter().any(|g| g.role == role) {
                return Err(RecordError::SignedAs { path: folder.display().to_string(), role: role.to_string() });
            }
        }
        r.signatures.push(Signature { role: role.to_string(), name: name.to_string(), at: time_text(veredas_portal::serve::store_now_ms()) });
        Ok(())
    })
}

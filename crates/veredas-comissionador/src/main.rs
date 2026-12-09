//! `veredas-comissionador`: the testing platform from the command line (`docs/comissionador-plan.md`,
//! phase 5), for a commissioning laptop and a pipeline with no Oficina.
//!
//! - `check <file>`: read a test file (or a function file, `.fn`) and the function files a test
//!   uses, check them whole, print what the designer's problems bar counts or every problem.
//! - `run <test> --project <project.toml> [--runs <folder>] [--arm <fingerprint>] [--join-edited]`:
//!   join the project's shared portal instance on this host as the member `comissionador`, or start
//!   it from portal's executable beside this one and join it (C-207; on a host with no shared
//!   instance, Windows, start the plant's portal session in this process), wait for every log's
//!   history to be in the store (C-096), run the test live, its gated writes sent once `--arm`
//!   confirms them (the run's own hold on the instance's switch), print every step as it ends and
//!   the verdict, keep the run under `<folder>/<id>/<nnnn>/` (`runs` beside the test by default),
//!   and leave. An instance running the project as it was before an edit is joined only with
//!   `--join-edited`.
//! - `writes <test> --project <project.toml> [--json]`: the test's gated writes and the session's
//!   replies with the fingerprint that confirms them (`--arm`), nothing run: no session started and
//!   no instance joined (C-208); `--json` gives a program one object, `veredas-gated-writes`
//!   version 1 (`docs/comissionador-output.md`).
//! - `replay <test> --project <project.toml> --from <moment> --to <moment> [--runs <folder>]`: the
//!   same over the window of the store of a session started in this process from the project file
//!   (its switch off), between the two moments (`YYYY-MM-DD HH:MM[:SS[.mmm]]` on the plant's
//!   clock), once portal says the store holds every log's history.
//!
//! Each option is given once, followed by its value, never an empty one. Exit codes: 0 the file is
//! sound or the run passed; 1 the file has problems or the run failed; 2 the command line is wrong;
//! 3 the run was aborted; 4 the run was refused before it started (its folder cannot be made, the
//! project or its session cannot start, its instance cannot be joined or started, an instance
//! running an edited project, a log's history is not in the store, a project whose store
//! keeps only a window, the engine refusing it, a replay's window opening before the store holds a
//! table it reads among its refusals), nothing run, nothing kept and the folders made for it
//! removed; 5 the run ran, its verdict printed, but could not be kept.
//!
//! `VEREDAS_COMISSIONADOR_READ_IN` sets, in seconds, how long a run waits for every log's history
//! to be in the store (600 when unset), so a test can reach the refusal.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use veredas_comissionador::plant::{InstancePlant, LivePlant, MEMBER, Plant};
use veredas_comissionador::run::{Arming, Event, Refused, RunMode, RunOptions, RunVerdict, arming_refusal, gated_writes, run, settings_refusal};
use veredas_comissionador::{Checked, Problem, load_functions, load_test, record};
use veredas_portal::project::{LogKind, Store};
use veredas_portal::session::{HealthState, Session};
use veredas_portal::store::TableKind;

/// A line on stdout: one nobody reads (a pipe closed) never ends the run, whose verdict is its
/// exit code and which is kept all the same.
macro_rules! say {
    ($($t:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), $($t)*);
    }};
}

/// A line on stderr, the same.
macro_rules! tell {
    ($($t:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), $($t)*);
    }};
}

const USAGE: &str = "usage: veredas-comissionador check <file.test | file.fn>
       veredas-comissionador writes <file.test> --project <project.toml> [--json]
       veredas-comissionador run <file.test> --project <project.toml> [--runs <folder>] [--arm <fingerprint>] [--join-edited]
       veredas-comissionador replay <file.test> --project <project.toml> --from <moment> --to <moment> [--runs <folder>]";

/// How long a live run waits for the session's OPC UA sources and channels to read live before it
/// starts anyway (its waits and its binding say what is missing).
const READY: Duration = Duration::from_secs(30);

/// How long a replay waits for every log's start to have read its history into the store before
/// it is refused, unless `VEREDAS_COMISSIONADOR_READ_IN` says otherwise.
const READ_IN: Duration = Duration::from_secs(600);

fn read_in() -> Duration {
    std::env::var("VEREDAS_COMISSIONADOR_READ_IN").ok().and_then(|v| v.parse().ok()).map(Duration::from_secs).unwrap_or(READ_IN)
}

/// A name as the listing shows it: as written when it is a plain word, in quotes otherwise, so a
/// listing reads one way only.
fn word(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')) { s.to_string() } else { format!("{s:?}") }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn usage() -> ExitCode {
    tell!("{USAGE}");
    ExitCode::from(2)
}

fn problems(ps: Vec<Problem>) -> ExitCode {
    for p in ps {
        tell!("{p}");
    }
    ExitCode::from(1)
}

fn main() -> ExitCode {
    // An argument that is not UTF-8 is a command line this executable cannot read.
    let args: Vec<String> = match std::env::args_os().skip(1).map(|a| a.into_string()).collect::<Result<Vec<_>, _>>() {
        Ok(args) => args,
        Err(bad) => {
            tell!("an argument is not UTF-8: {}", bad.to_string_lossy());
            return usage();
        }
    };
    match args.first().map(String::as_str) {
        Some("check") if args.len() == 2 => check(&args[1]),
        Some("run") | Some("replay") => go(&args),
        Some("writes") => writes(&args),
        _ => usage(),
    }
}

fn check(file: &str) -> ExitCode {
    let path = Path::new(file);
    let outcome = if path.extension().is_some_and(|e| e == "fn") {
        load_functions(path).map(|ff| {
            let names: Vec<String> = ff.functions.iter().map(|f| f.signature()).collect();
            format!("{file}: {}: {}", plural(names.len(), "function", "functions"), names.join("; "))
        })
    } else {
        load_test(path).map(|c| {
            format!(
                "{file}: {} · {} · {} · {}",
                plural(c.counts.steps, "step", "steps"),
                plural(c.counts.branches, "branch", "branches"),
                plural(c.counts.functions, "function", "functions"),
                plural(c.counts.gated_writes, "gated write", "gated writes"),
            )
        })
    };
    match outcome {
        Ok(line) => {
            say!("{line}");
            ExitCode::SUCCESS
        }
        Err(ps) => problems(ps),
    }
}

/// A moment on the plant's clock, as the store's axis reads it: `YYYY-MM-DD HH:MM[:SS[.mmm]]`, a
/// year of four digits (a run's report holds no other), its digits ASCII.
fn moment(text: &str) -> Option<i64> {
    let t = text.trim();
    let b = t.as_bytes();
    let form = |pattern: &[u8], at: &[u8]| pattern.len() == at.len() && pattern.iter().zip(at).all(|(p, c)| if *p == b'd' { c.is_ascii_digit() } else { p == c });
    let rest = b.get(16..)?;
    // Seconds of 60 or more are no moment of the plant's clock (chrono reads 60 as the next minute).
    let rest_ok = rest.is_empty() || (rest.len() >= 3 && form(b":dd", &rest[..3]) && rest[1] < b'6' && (rest.len() == 3 || (rest[3] == b'.' && rest.len() > 4 && rest[4..].iter().all(u8::is_ascii_digit))));
    if !form(b"dddd-dd-dd dd:dd", &b[..16]) || !rest_ok {
        return None;
    }
    ["%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M"]
        .iter()
        .find_map(|f| chrono::NaiveDateTime::parse_from_str(t, f).ok())
        .map(|t| t.and_utc().timestamp_millis())
}

/// `run` and `replay`: their options read, the test checked, its folder made, the session started,
/// the test run and kept.
fn go(args: &[String]) -> ExitCode {
    let replay = args[0] == "replay";
    let Some(test) = args.get(1).filter(|t| !t.starts_with("--")) else { return usage() };
    // Each option once, its value the word after it, never another option; `--join-edited` a live
    // run's, alone.
    const OPTIONS: [&str; 5] = ["--project", "--runs", "--from", "--to", "--arm"];
    let mut values: [Option<String>; 5] = Default::default();
    let mut join_edited = false;
    let mut i = 2;
    while i < args.len() {
        if args[i] == "--join-edited" {
            if replay || join_edited {
                return usage();
            }
            join_edited = true;
            i += 1;
            continue;
        }
        let Some(k) = OPTIONS.iter().position(|o| *o == args[i]) else { return usage() };
        // `--from` and `--to` are a replay's, `--arm` a live run's.
        if (k == 2 || k == 3) != replay && k >= 2 || values[k].is_some() {
            return usage();
        }
        let Some(value) = args.get(i + 1).filter(|v| !v.is_empty() && !v.starts_with("--")) else { return usage() };
        values[k] = Some(value.clone());
        i += 2;
    }
    let [project, runs, from, to, arm] = values;
    let Some(project) = project.map(PathBuf::from) else { return usage() };
    let mode = match (replay, from, to) {
        (false, ..) => match arm {
            Some(fp) => RunOptions::live().confirming(fp),
            None => RunOptions::live(),
        },
        (true, Some(f), Some(t)) => match (moment(&f), moment(&t)) {
            (Some(f), Some(t)) => RunOptions::replay(f, t),
            _ => {
                tell!("a moment is `YYYY-MM-DD HH:MM[:SS[.mmm]]` on the plant's clock");
                return ExitCode::from(2);
            }
        },
        _ => return usage(),
    };
    let test_path = Path::new(test);
    let c: Checked = match load_test(test_path) {
        Ok(c) => c,
        Err(ps) => return problems(ps),
    };
    let runs = runs.map(PathBuf::from).unwrap_or_else(|| test_path.parent().map(Path::to_path_buf).unwrap_or_default().join("runs"));
    // The test's folder made before anything runs: a run that could not be kept is refused, the
    // plant untouched. The folders made here are removed again when the run is refused.
    let folder = match record::test_folder(&runs, &c) {
        Ok(d) => d,
        Err(e) => {
            tell!("the run cannot be kept: {e}");
            return ExitCode::from(4);
        }
    };
    let (made, folder_made) = make_folders(&folder);
    let code = match folder_made {
        Err(e) => {
            tell!("the run cannot be kept: {}: {e}", folder.display());
            4
        }
        Ok(()) => with_session(&project, &c, &runs, &mode, join_edited, What::Run),
    };
    if code == 4 {
        // Deepest first; a folder something else has filled meanwhile stays.
        for p in made.iter().rev() {
            if std::fs::remove_dir(p).is_err() {
                break;
            }
        }
    }
    ExitCode::from(code)
}

/// The folders of `path` made one by one, outermost first, and those this call made: a folder
/// already there (a `..` reaching one among them) is never counted as made, so never removed.
fn make_folders(path: &Path) -> (Vec<PathBuf>, std::io::Result<()>) {
    let mut made = Vec::new();
    let chain: Vec<&Path> = path.ancestors().filter(|p| !p.as_os_str().is_empty()).collect();
    for p in chain.into_iter().rev() {
        // A folder already there is not made again: a root a system will not let be made among them.
        if p.is_dir() {
            continue;
        }
        match std::fs::create_dir(p) {
            Ok(()) => made.push(p.to_path_buf()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && p.is_dir() => {}
            Err(e) => return (made, Err(e)),
        }
    }
    (made, Ok(()))
}

/// The session stopped, once the plant that holds its arming is gone.
fn stop(session: std::rc::Rc<Session>, plant: LivePlant) {
    drop(plant);
    if let Ok(s) = std::rc::Rc::try_unwrap(session) {
        s.stop();
    }
}

/// A refused run, told: the refusal, and the writes a confirmation is of with the session's replies,
/// each on its line.
fn tell_refused(refused: &Refused, c: &Checked, replies: &[String]) {
    tell!("{refused}");
    if refused.0.iter().any(|p| p.starts_with("the test writes, and portal's write switch is off:")) {
        for w in gated_writes(c) {
            tell!("  {w}");
        }
        for r in replies {
            tell!("  {r}");
        }
    }
}

/// The format of what `writes --json` prints (`docs/comissionador-output.md`).
const WRITES_FORMAT: &str = "veredas-gated-writes";

/// What a command does with the project it read: run the test, or list its gated writes alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    Run,
    Writes { json: bool },
}

/// `writes <test> --project <project.toml> [--json]`: the test's gated writes and the session's
/// replies with their fingerprint, nothing run (C-208).
fn writes(args: &[String]) -> ExitCode {
    let Some(test) = args.get(1).filter(|t| !t.starts_with("--")) else { return usage() };
    let (mut project, mut json) = (None, false);
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--json" if !json => {
                json = true;
                i += 1;
            }
            "--project" if project.is_none() => {
                let Some(value) = args.get(i + 1).filter(|v| !v.is_empty() && !v.starts_with("--")) else { return usage() };
                project = Some(PathBuf::from(value));
                i += 2;
            }
            _ => return usage(),
        }
    }
    let Some(project) = project else { return usage() };
    let c: Checked = match load_test(Path::new(test)) {
        Ok(c) => c,
        Err(ps) if json => {
            let problems: Vec<serde_json::Value> = ps.iter().map(|p| serde_json::json!({ "file": p.file, "line": p.line, "column": p.column, "message": p.message })).collect();
            say!("{}", serde_json::json!({ "format": WRITES_FORMAT, "version": 1, "problems": problems }));
            return ExitCode::from(1);
        }
        Err(ps) => return problems(ps),
    };
    ExitCode::from(with_session(&project, &c, Path::new(""), &RunOptions::live(), false, What::Writes { json }))
}

/// The test's gated writes and the session's replies, with the fingerprint that confirms them (none
/// when the test writes nothing) and whether the project arms the switch itself: for a person, the
/// lines a refused run prints; for a program, one object (C-208).
fn show_writes(c: &Checked, replies: &[String], project_arms: bool, session: &str, json: bool) -> u8 {
    let writes = gated_writes(c);
    let fingerprint = (!writes.is_empty()).then(|| veredas_comissionador::run::writes_fingerprint(c, replies));
    if json {
        say!(
            "{}",
            serde_json::json!({
                "format": WRITES_FORMAT,
                "version": 1,
                "test": c.test.id().unwrap_or_default(),
                "session": session,
                "writes": writes,
                "replies": replies,
                "fingerprint": fingerprint,
                "project_arms": project_arms,
            })
        );
        return 0;
    }
    match &fingerprint {
        None => say!("the test writes nothing: a run asks for no confirmation"),
        Some(fp) => {
            let mut what = plural(writes.len(), "gated write", "gated writes");
            if !replies.is_empty() {
                what.push_str(&format!(" and the session's {}", plural(replies.len(), "reply", "replies")));
            }
            say!("its {what}, confirmed as `{fp}`");
            for w in &writes {
                say!("  {w}");
            }
            for r in replies {
                say!("  {r}");
            }
            if project_arms {
                say!("the project arms portal's write switch itself: a run asks for no confirmation");
            }
        }
    }
    0
}

/// The plant's session started from its project file, the test run against it and kept: the exit
/// code.
fn with_session(project: &Path, c: &Checked, runs: &Path, mode: &RunOptions, join_edited: bool, what: What) -> u8 {

    // The plant's portal session, started from its project file in this process.
    let loaded = match veredas_portal::project::load_file(project) {
        Ok(p) => p,
        Err(e) => {
            let reason = format!("{}: {e}", project.display());
            if what == (What::Writes { json: true }) {
                say!("{}", serde_json::json!({ "format": WRITES_FORMAT, "version": 1, "refused": { "kind": "project", "reasons": [reason] } }));
            } else {
                tell!("{reason}");
            }
            return 4;
        }
    };
    // The session's own replies, which the armed switch lets reach the plant as well: shown with
    // the test's gated writes and confirmed with them (Q321), each rule in one reading only (a
    // value in quotes, a field it copies after `from`, a name in quotes unless it is a plain
    // word), so two rules that send differently never show, nor fingerprint, alike.
    let replies: Vec<String> = loaded
        .channels
        .iter()
        .flat_map(|ch| {
            ch.replies.iter().map(move |r| {
                let fields: Vec<String> = r
                    .fields
                    .iter()
                    .map(|f| match (&f.from, &f.value) {
                        (Some(from), _) => format!("{}: from {}", word(&f.name), word(from)),
                        (_, Some(v)) => format!("{}: {:?}", word(&f.name), v.text()),
                        _ => word(&f.name),
                    })
                    .collect();
                format!("{}: on {} reply {}({})", word(&ch.source_id), word(&r.on), word(&r.send), fields.join(", "))
            })
        })
        .collect();
    // The gated writes asked for alone: listed with the session's replies, nothing run.
    if let What::Writes { json } = what {
        return show_writes(c, &replies, loaded.writes_armed(), &loaded.name, json);
    }
    let replaying = matches!(mode.mode, RunMode::Replay { .. });
    // What needs no session is refused before one starts, so a refused run makes no store on the
    // drive and lets nothing reach the plant (C-205's refute rounds 16 and 17): a test written for
    // another session than the project's, a mode the test does not run in, a replay's window that
    // ends before it starts, and the confirmation a live run of a test that writes asks for, from
    // the project's switch as it is written and its replies.
    let early: Vec<String> = settings_refusal(c, &mode.mode, &loaded.name)
        .into_iter()
        .chain(match arming_refusal(c, &mode.mode, mode.confirmed.as_deref(), loaded.writes_armed(), true, &replies) {
            Arming::Refused(p) => Some(p),
            Arming::Arm | Arming::None => None,
        })
        .collect();
    if !early.is_empty() {
        tell_refused(&Refused(early), c, &replies);
        return 4;
    }
    // A project that arms portal's write switch at its start lets the session's replies reach the
    // plant from then on (Q320 2 (a)); a replay's session must send nothing (C-203): refused before
    // it starts. DECISION PENDING (docs/questions.md Q323): what a run or a replay does with such a
    // project.
    if replaying && loaded.writes_armed() {
        tell!("the run is refused: the project arms portal's write switch at its start (its `[session]` table), so a replay's session would answer the plant: replay over a project whose switch is off");
        return 4;
    }
    // A store that keeps only a window drops rows a while after they came, the history the start
    // read among them, while a replay reads them and before a run keeps the rows it read as its
    // evidence: refused before a session starts or an instance is joined, live or replayed.
    if let Store::Window { span_s } = loaded.store {
        tell!("the run is refused: the project's store keeps only its last {span_s} s (`[session] store`), so it would drop rows the run reads and keeps: run over a project whose store keeps every row");
        return 4;
    }
    // A live run on a host with portal's shared instance joins it (C-207); a replay, and a live run
    // on a host with none (Windows, portal's P-024), start a session of their own below.
    if !replaying && cfg!(target_os = "linux") {
        let portal = match portal_beside() {
            Ok(p) => p,
            Err(e) => {
                tell!("{}: {e}", project.display());
                return 4;
            }
        };
        let plant = match InstancePlant::join(project, &loaded, &portal, join_edited, replies) {
            Ok(p) => p,
            Err(e) => {
                tell!("{}: the run did not join its project's portal instance: {e}", project.display());
                return 4;
            }
        };
        return with_instance(project, c, runs, mode, plant);
    }
    // A store or a record on the drive is named by its session's start, to the second, and portal
    // refuses a name already taken (docs/questions.md Q16), or the engine the second of two sessions
    // opening it at once, in its own words on each system (`Conflicting lock is held in` on Unix,
    // `File is already open in` on Windows, beside the system's own, translated), or the engine a
    // file another session is still making: the engine makes a missing file, then locks it, so a
    // session that opens it between the two finds no database there yet (`not a valid DuckDB
    // database file`), and as portal refused any file at the path before the engine opened it,
    // that file is another opener's (portal's claim of a name is not atomic: asked of portal on
    // 2026-12-09). A run started in the second another run of the project started, or beside it,
    // takes the next second's name while such a refusal moves with the second, ten seconds at
    // most; a store the project names outright gives the same refusal again and stays refused,
    // and any other refusal of the store (a drive full, a folder not writable) is told at once
    // (C-205's refute rounds 12 to 14).
    let mut refused_before: Option<String> = None;
    let mut tries = 0;
    let (begun_at, begun_ms, ruled, start_ms, session) = loop {
        // The session's start on the store's axis.
        let begun_at = chrono::Local::now().naive_local();
        let config = loaded.session_config(begun_at);
        // A session's store is fresh, so it holds each table's rows whole from the point its sources
        // give them from, as portal reads them: with the project's start in the past, a file read from
        // its first line whole, and a family's backfill from the first row it stored of the table (the
        // value at a moment before it lies in a line the start did not read; a family that stored none
        // of the table's rows taken for none of its sources); a log with no stamps or a live start from
        // the session's start; a rule's table from the latest of the logs it reads; every other table
        // of the session's own (an OPC UA source's, a channel's) from the session's start. A view is
        // not judged: its sources are its SELECT's. A replay's window opening before it is refused.
        let begun_ms = begun_at.and_utc().timestamp_millis();
        let logs: std::collections::BTreeMap<String, Option<i64>> = loaded
            .logs
            .iter()
            .map(|l| {
                let at = match (config.start, l.timestamp.is_some(), &l.kind) {
                    (Some(_), true, LogKind::File { .. }) => Some(i64::MIN),
                    (Some(_), true, LogKind::Family { .. }) => None,
                    _ => Some(begun_ms),
                };
                (l.id.trim().to_string(), at)
            })
            .collect();
        let ruled: std::collections::BTreeMap<String, Vec<(String, Option<i64>)>> = loaded
            .rules
            .iter()
            .map(|rule| {
                let read: Vec<(String, Option<i64>)> = match rule.scope.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(id) => logs.get(id).map(|at| vec![(id.to_string(), *at)]).unwrap_or_default(),
                    None => logs.iter().map(|(id, at)| (id.clone(), *at)).collect(),
                };
                (rule.name.trim().to_ascii_lowercase(), read)
            })
            .collect();
        let start_ms = config.start.map(|t| t.and_utc().timestamp_millis());
        match Session::start(config) {
            Ok(s) => break (begun_at, begun_ms, ruled, start_ms, std::rc::Rc::new(s)),
            Err(e) => {
                let text = e.to_string();
                let refused_by_name = text.starts_with("the store: ")
                    && ["a database already stands there", "Conflicting lock is held in", "File is already open in", "not a valid DuckDB database file"]
                        .iter()
                        .any(|w| text.contains(w));
                tries += 1;
                if refused_by_name && tries < 10 && refused_before.as_deref() != Some(text.as_str()) {
                    refused_before = Some(text);
                    // The next second's name.
                    let now = chrono::Local::now().naive_local();
                    let into = u64::from(now.and_utc().timestamp_subsec_millis());
                    std::thread::sleep(Duration::from_millis(1_000 - into.min(999)));
                    continue;
                }
                tell!("{}: the session did not start: {e}", project.display());
                return 4;
            }
        }
    };
    let live = session.live();
    let health = |id: &str, ok: &dyn Fn(&HealthState) -> bool| live.health.read().map(|h| h.get(id).is_some_and(|h| ok(&h.state))).unwrap_or(false);
    let started = Instant::now();
    {
        // A run reads the store once every log's start has read its history into it, as portal
        // says in the log's health (`history_read`, C-096, Q319 (a)): every line of every file as
        // it stood when the start opened it, stored (at once for a log started at its end). So a
        // live run reads a log's latest line, never the newest of a history half stored (C-205's
        // refute round 11). A log with no stamps indexes its lines on their arrival, none of them
        // in a replay's window that ended before the session started, so such a replay does not
        // wait for it. A history that cannot be whole is never said read: the run is refused at
        // its bound.
        let begun_ms = begun_at.and_utc().timestamp_millis();
        let mut left: Vec<&str> = live
            .sources
            .iter()
            .filter(|s| {
                s.kind == "log"
                    && match &mode.mode {
                        RunMode::Replay { to_ms, .. } => s.has_timestamp || *to_ms >= begun_ms,
                        RunMode::Live => true,
                    }
            })
            .map(|s| s.id.as_str())
            .collect();
        let begun = Instant::now();
        let limit = read_in();
        loop {
            // The logs read in, once and for all; the lines the others have read so far.
            let mut lines = 0;
            if let Ok(h) = live.health.read() {
                left.retain(|id| match h.get(*id) {
                    Some(s) if s.history_read => false,
                    Some(s) => {
                        lines += s.count;
                        true
                    }
                    None => true,
                });
            }
            if left.is_empty() {
                break;
            }
            if begun.elapsed() >= limit {
                let names: Vec<String> = left.iter().map(|id| format!("`{id}`")).collect();
                let what = if replaying { "replay" } else { "run" };
                tell!("the history of {} was not in the store after {} s ({lines} lines read): the {what} is refused", names.join(", "), limit.as_secs());
                return 4;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    if !replaying {
        // A live run: the OPC UA sources and the channels read live first, or READY passes; a log
        // reads when its lines come.
        let sources: Vec<&str> = live.sources.iter().filter(|s| s.kind != "log").map(|s| s.id.as_str()).collect();
        while started.elapsed() < READY && !sources.iter().all(|id| health(id, &|s| *s == HealthState::Live)) {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    // The session's own way to arm its switch, handed to the run: it arms it only for a test whose
    // gated writes `--arm` confirmed, and disarms it at the run's end (Q314 (b)).
    let arming: Box<dyn Fn(bool)> = {
        let s = session.clone();
        Box::new(move |on| s.set_writes_armed(on))
    };
    // A replay's tables read from the store, which refuses the replay when it cannot be read, never
    // loosening it; a live run judges no window.
    let bases: std::collections::BTreeSet<String> = match live.store.list_tables() {
        Ok(t) => t.into_iter().filter(|t| t.kind == TableKind::Base).map(|t| t.name.to_ascii_lowercase()).collect(),
        Err(e) if replaying => {
            tell!("the store could not be read for the replay: {e}");
            return 4;
        }
        Err(_) => Default::default(),
    };
    let plant = match LivePlant::with_arming(live, arming, replies) {
        Ok(p) => p,
        Err(e) => {
            tell!("{e}");
            return 4;
        }
    };
    // A family backfilled from the start holds its rows from the start, and each column's latest
    // value from its first row holding one (a value before it lies in a line the start did not
    // read); a family that gave none of a column, from the start.
    // A replay's alone; a store that cannot be read for it refuses the replay, never loosening it.
    let mut rows_from: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    let mut values_from: std::collections::BTreeMap<(String, String), i64> = std::collections::BTreeMap::new();
    let tables = if replaying {
        match plant.tables() {
            Ok(t) => t,
            Err(e) => {
                tell!("the store could not be read for the replay: {e}");
                return 4;
            }
        }
    } else {
        Vec::new()
    };
    for table in tables {
        let name = table.name.to_ascii_lowercase();
        if !bases.contains(&name) {
            continue;
        }
        let Some(read) = ruled.get(&name) else {
            rows_from.insert(name, begun_ms);
            continue;
        };
        let start = start_ms.unwrap_or(begun_ms);
        let rows = read.iter().map(|(_, at)| at.unwrap_or(start)).max().unwrap_or(i64::MIN);
        rows_from.insert(name.clone(), rows);
        let mut families: Vec<std::collections::BTreeMap<String, i64>> = Vec::new();
        for (id, _) in read.iter().filter(|(_, at)| at.is_none()) {
            match plant.first_values(&table, id) {
                Ok(f) => families.push(f),
                Err(e) => {
                    tell!("the store could not be read for the replay: {e}");
                    return 4;
                }
            }
        }
        if families.is_empty() {
            continue;
        }
        for column in &table.columns {
            let firsts = families.iter().map(|f| f.get(&column.name).copied().unwrap_or(start).max(start));
            let at = read.iter().filter_map(|(_, at)| *at).chain(firsts).max().unwrap_or(start);
            values_from.insert((name.clone(), column.name.clone()), at);
        }
    }
    let plant = plant.with_rows_from(rows_from).with_values_from(values_from);
    run_and_keep(c, plant, runs, mode, |p| stop(session, p))
}

/// Portal's executable of this release, beside this one: a release ships them together.
fn portal_beside() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("this executable's own path cannot be read: {e}"))?;
    let portal = exe.with_file_name("veredas-portal");
    if portal.is_file() {
        Ok(portal)
    } else {
        Err(format!(
            "a live run joins its project's portal instance, which it starts when none runs, and portal's executable is not beside this one ({}): install both of one release",
            portal.display()
        ))
    }
}

/// A live run through the project's shared portal instance on this host (C-207;
/// `docs/comissionador-plan.md`, "A live run joins the project's shared instance"), joined as the
/// member `comissionador` or started from portal's executable beside this one and joined: every
/// log's history waited for in its session, the test run against it, the run kept, the instance
/// left: the exit code.
fn with_instance(project: &Path, c: &Checked, runs: &Path, mode: &RunOptions, plant: InstancePlant) -> u8 {
    let joined = plant.joined();
    let how = if plant.started_here() { "started by this run" } else { "running" };
    let edited = if plant.edited() { ", running the project as it was before its last edit (`--join-edited`)" } else { "" };
    say!("portal instance {} ({how}{edited}), joined as `{MEMBER}`", joined.pid);
    // The switch is armed while the project arms it or a member holds it (C-099).
    let held: Vec<String> = joined.members.iter().filter(|m| m.holds_arm).map(|m| format!("`{}`", m.name)).collect();
    let by = match (joined.base_armed, held.is_empty()) {
        (false, true) => None,
        (true, true) => Some("by the project".to_string()),
        (true, false) => Some(format!("by the project, and held by {}", held.join(", "))),
        (false, false) => Some(format!("held by {}", held.join(", "))),
    };
    if let Some(by) = by {
        say!("portal's write switch is armed ({by}): left so");
    }
    let started = Instant::now();
    // A run reads the store once every log's start has read its history into it, as the instance's
    // session says in each log's health (`history_read`, C-096; read by its key, which portal's
    // client does not type yet), refused at the bound as a session of the run's own is.
    let begun = Instant::now();
    let limit = read_in();
    let mut left: Option<Vec<String>> = None;
    let sources = loop {
        let snapshot = match plant.snapshot() {
            Ok(s) => s,
            Err(e) => {
                tell!("{}: the instance's session did not answer: {e}", project.display());
                return 4;
            }
        };
        let health = &snapshot.as_served["health"];
        let logs = left.get_or_insert_with(|| snapshot.sources.iter().filter(|s| s.kind == "log").map(|s| s.id.clone()).collect());
        let mut lines = 0;
        logs.retain(|id| match health.get(id.as_str()) {
            Some(h) if h["history_read"].as_bool() == Some(true) => false,
            Some(h) => {
                lines += h["count"].as_u64().unwrap_or(0);
                true
            }
            None => true,
        });
        if logs.is_empty() {
            break snapshot.sources.into_iter().filter(|s| s.kind != "log").map(|s| s.id).collect::<Vec<String>>();
        }
        if begun.elapsed() >= limit {
            let names: Vec<String> = logs.iter().map(|id| format!("`{id}`")).collect();
            tell!("the history of {} was not in the store after {} s ({lines} lines read): the run is refused", names.join(", "), limit.as_secs());
            return 4;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    // The OPC UA sources and the channels read live first, or READY passes; a log reads when its
    // lines come.
    while started.elapsed() < READY {
        let live = plant.snapshot().is_ok_and(|s| sources.iter().all(|id| s.as_served["health"][id.as_str()]["state"].as_str() == Some("live")));
        if live {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // The instance left at the end, the run's hold with it.
    run_and_keep(c, plant, runs, mode, drop)
}

/// The test run against `plant`, every step and the verdict printed, the run kept: the exit code.
/// `end` is called once the run is over, before where it was kept is told (the session stopped, or
/// the instance left).
fn run_and_keep<P: Plant>(c: &Checked, plant: P, runs: &Path, mode: &RunOptions, end: impl FnOnce(P)) -> u8 {
    let result = run(c, &plant, mode, &mut |e| match e {
        Event::StepEnded(s) => {
            let outcome = s.outcome.map(|o| o.to_string()).unwrap_or_else(|| "cut short".to_string());
            say!("{} #{} {outcome}: {}", s.step, s.attempt, s.detail);
        }
        Event::Ended { verdict, decided_at, reason } => {
            let at = decided_at.as_deref().map(|s| format!(" at {s}")).unwrap_or_default();
            say!("{verdict}{at}: {reason}");
        }
        _ => {}
    });
    let r = match result {
        Ok(r) => r,
        Err(refused) => {
            tell_refused(&refused, c, &plant.also_armed());
            end(plant);
            return 4;
        }
    };
    let kept = record::keep(runs, c, &r, &mode.mode, &plant);
    end(plant);
    match kept {
        Ok(folder) => say!("kept: {}", folder.display()),
        Err(e) => {
            tell!("the run was not kept: {e}");
            return 5;
        }
    }
    match r.verdict {
        RunVerdict::Passed => 0,
        RunVerdict::Failed => 1,
        RunVerdict::Aborted => 3,
    }
}

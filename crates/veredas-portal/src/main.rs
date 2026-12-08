//! `veredas-portal <project.toml> [--check]`: run a project until stdin closes or the process is
//! asked to end (SIGTERM or SIGINT on Unix, as a service manager or a terminal asks), printing
//! every source's health once a second; `--version` prints the executable's name and version; with
//! `--check`, read and check the file
//! and its referenced files, print the plan, and exit without starting anything. With
//! `--from-v1 <folder>`, read a Veredas 1 project folder into a project file on stdout, the
//! notes on stderr, and exit.
//!
//! The secrets (`docs/questions.md` Q15): `--new-key` prints a fresh key, 64 hexadecimal
//! characters, and nothing else; `--secret <project.toml> <entry>` reads a value from stdin (to
//! its end, the final line break dropped), seals it as `<entry>` in the secrets file the project
//! names, under the key its `key_env` variable holds (a key that does not open the entries already
//! there is refused, nothing written), and exits; the value is never printed.
//!
//! The shared instance (C-099): `--instance <project.toml> [--instances <folder>]` runs the
//! project's one session for every user of it on this host, on the loopback behind its token,
//! until its last member has left (`veredas_portal::instance`); its users start it through
//! `veredas_portal::shared::open`, never by hand. The folder of instances is the user's
//! `~/.local/state/veredas/portal` unless named.
//!
//! Exit codes: 0 when the project ran and stopped, the check passed, the version, a key was printed
//! or an entry sealed; 2
//! when the file, a referenced file or a Veredas 1 folder is refused, the secrets file or the key
//! is refused, or the session or the server could not start, with the reason on stderr; 3 when an
//! instance found another serving its project; 1 on a usage error.

use std::io::{BufRead, Read, Write};
use std::path::PathBuf;
use std::time::Duration;

use veredas_portal::project::{self, LogKind, Project, Start, Store};
use veredas_portal::secrets::{Key256, SecretsFile};
use veredas_portal::serve;
use veredas_portal::session::{HealthState, Session};

const USAGE: &str = "usage: veredas-portal <project.toml> [--check] | veredas-portal --instance <project.toml> [--instances <folder>] | veredas-portal --from-v1 <folder> | veredas-portal --new-key | veredas-portal --secret <project.toml> <entry> | veredas-portal --version";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        println!("veredas-portal {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let mut check = false;
    let mut from_v1: Option<PathBuf> = None;
    let mut new_key = false;
    let mut secret: Option<String> = None;
    let mut file: Option<PathBuf> = None;
    let mut instance = false;
    let mut instances: Option<PathBuf> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--check" => check = true,
            "--instance" if instance || file.is_some() => usage("`--instance` once, with the project file"),
            "--instance" => match it.next() {
                Some(path) if !path.starts_with("--") => {
                    instance = true;
                    file = Some(PathBuf::from(path));
                }
                _ => usage("`--instance` names a project file"),
            },
            "--instances" if instances.is_some() => usage("`--instances` once"),
            "--instances" => match it.next() {
                Some(dir) if !dir.starts_with("--") => instances = Some(PathBuf::from(dir)),
                _ => usage("`--instances` names a folder"),
            },
            "--new-key" if new_key => usage("`--new-key` stands alone"),
            "--new-key" => new_key = true,
            "--secret" if secret.is_some() || file.is_some() => usage("`--secret` once, with the project file and the entry alone"),
            "--secret" => match (it.next(), it.next()) {
                (Some(path), Some(entry)) if !path.starts_with("--") && !entry.starts_with("--") => {
                    file = Some(PathBuf::from(path));
                    secret = Some(entry.clone());
                }
                _ => usage("`--secret` names a project file and an entry"),
            },
            "--from-v1" if from_v1.is_some() => usage("`--from-v1` once"),
            "--from-v1" => match it.next() {
                Some(dir) if !dir.starts_with("--") => from_v1 = Some(PathBuf::from(dir)),
                _ => usage("`--from-v1` names a folder"),
            },
            other if other.starts_with("--") => usage(&format!("unknown option `{other}`")),
            other if file.is_some() => usage(&format!("one project file, not `{other}` as well")),
            other => file = Some(PathBuf::from(other)),
        }
    }
    if new_key {
        if file.is_some() || check || from_v1.is_some() {
            usage("`--new-key` stands alone");
        }
        match Key256::fresh() {
            Ok(key) => {
                println!("{}", key.to_hex());
                std::process::exit(0);
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(2);
            }
        }
    }
    if let Some(dir) = from_v1 {
        if file.is_some() || check {
            usage("`--from-v1` takes the folder alone");
        }
        match project::from_v1(&dir) {
            Ok(migrated) => {
                print!("{}", migrated.toml);
                for note in &migrated.notes {
                    eprintln!("note: {note}");
                }
                std::process::exit(0);
            }
            Err(e) => {
                eprintln!("{}: {e}", dir.display());
                std::process::exit(2);
            }
        }
    }
    if instances.is_some() && !instance {
        usage("`--instances` goes with `--instance`");
    }
    let Some(file) = file else { usage("a project file is needed") };
    if instance {
        if check || secret.is_some() || from_v1.is_some() || new_key {
            usage("`--instance` takes the project file and `--instances` alone");
        }
        run_instance(&file, instances);
    }
    let project = match project::load_file(&file) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{}: {e}", file.display());
            std::process::exit(2);
        }
    };
    if let Some(entry) = secret {
        if check {
            usage("`--secret` takes the project file and the entry alone");
        }
        seal(&project, &entry);
    }
    print!("{}", plan(&project));
    if check {
        std::process::exit(0);
    }
    run(project);
}

fn usage(why: &str) -> ! {
    eprintln!("{why}\n{USAGE}");
    std::process::exit(1)
}

/// Seal the value on stdin as `entry` in the project's secrets file, under the key the project's
/// variable holds. The value is read to the end of stdin, its final line break dropped, and shows
/// nowhere: not on stdout, not in an error.
fn seal(project: &Project, entry: &str) -> ! {
    let entry = entry.trim();
    let Some(source) = &project.secrets else {
        eprintln!("the project has no `[secrets]` table: name the file and the `key_env` variable first");
        std::process::exit(2);
    };
    let key = match Key256::from_env(&source.key_env, &|var| std::env::var(var).ok()) {
        Ok(k) => k,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let mut value = String::new();
    if let Err(e) = std::io::stdin().lock().read_to_string(&mut value) {
        eprintln!("the value on stdin cannot be read: {e}");
        std::process::exit(2);
    }
    // One final line break goes, LF or CRLF; a bare carriage return is part of the value.
    let value = match value.strip_suffix('\n') {
        Some(v) => v.strip_suffix('\r').unwrap_or(v),
        None => value.as_str(),
    };
    let sealed = SecretsFile::load_or_empty(&source.file).and_then(|mut f| {
        // The key must open what is already there: one entry sealed under another key would
        // leave a file no session opens, and the tool would have said nothing.
        if f.names().next().is_some() {
            f.open(&key, &source.key_env)?;
        }
        f.set(&key, entry, value)?;
        f.save()
    });
    match sealed {
        Ok(()) => {
            println!("sealed `{entry}` in {}", source.file.display());
            std::process::exit(0);
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    }
}

/// The plan, one line per part: what the project would start.
fn plan(p: &Project) -> String {
    let mut out = format!("project `{}`\n", p.name);
    let start = match &p.start {
        Start::Live => "live, every log from its end".to_string(),
        Start::Midnight => "from midnight".to_string(),
        Start::LastHours(h) => format!("from {h} hours ago"),
        Start::At(t) => format!("from {t}"),
    };
    let store = match &p.store {
        Store::Ram => "in memory".to_string(),
        Store::Disk { path, memory_limit_mb } => format!("on disk at {} (memory limit {memory_limit_mb} MB)", path.display()),
        Store::PerSession { dir, memory_limit_mb } => format!("on disk, a file of this run's own in {} (memory limit {memory_limit_mb} MB)", dir.display()),
        Store::Window { span_s } => format!("in memory as a window of the last {span_s} s"),
    };
    out.push_str(&format!("  session: {start}; store {store}; writes {}; idle after {} ms\n", if p.writes_armed() { "armed" } else { "off" }, p.idle_after_ms));
    if let Some(r) = &p.recording {
        out.push_str(&format!("  record: to {}, up to {} MB, written every {} s\n", r.dir.display(), r.max_mb, r.every_s));
    }
    match p.server {
        Some(addr) => out.push_str(&format!("  server: {addr}\n")),
        None => out.push_str("  server: none\n"),
    }
    if let Some(s) = &p.secrets {
        out.push_str(&format!("  secrets: {} opened with the key `{}` holds\n", s.file.display(), s.key_env));
    }
    for l in &p.logs {
        let what = match &l.kind {
            LogKind::File { path } => format!("file {path}"),
            LogKind::Family { dir, pattern, .. } => format!("family {pattern} in {dir}"),
        };
        out.push_str(&format!("  log `{}`: {what}{}\n", l.id, if l.timestamp.is_some() { ", stamped" } else { "" }));
    }
    for r in &p.rules {
        out.push_str(&format!("  rule `{}`{}\n", r.name, r.scope.as_deref().map(|s| format!(" on `{s}`")).unwrap_or_default()));
    }
    for o in &p.opc {
        out.push_str(&format!("  opc `{}`: {} every {} ms, {} rule(s)\n", o.source_id, o.endpoint_url, o.poll_ms, o.rules.len()));
    }
    for c in &p.channels {
        out.push_str(&format!("  channel `{}`: {} message(s) in its catalog, {} reply rule(s)\n", c.source_id, c.catalog.messages.len(), c.replies.len()));
    }
    for (name, _) in &p.tables {
        out.push_str(&format!("  table `{name}`\n"));
    }
    out
}

/// Run the session (and the server when the project names one) until stdin closes, or on Unix
/// until a SIGTERM or a SIGINT comes, which ends the run as closing stdin does.
fn run(project: Project) {
    // The handlers are taken before the session starts, so a signal that comes early ends the run
    // as stdin closing does, every worker stopped and joined, never the process killed under them.
    #[cfg(unix)]
    let signals = stop_signals();
    let now = chrono::Local::now().naive_local();
    let session = match Session::start(project.session_config(now)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("the session did not start: {e}");
            std::process::exit(2);
        }
    };
    let live = session.live();
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("the server's runtime did not start: {e}");
            std::process::exit(2);
        }
    };
    if let Some(addr) = project.server {
        let listener = match runtime.block_on(tokio::net::TcpListener::bind(addr)) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("the server cannot bind {addr}: {e}");
                std::process::exit(2);
            }
        };
        // The address bound, not the one asked: a port of 0 is the system's to pick.
        println!("serving on http://{}/", listener.local_addr().unwrap_or(addr));
        runtime.spawn(serve::serve(listener, session.live()));
    }
    println!("running; close stdin to stop");
    // Stdin closing is the stop signal, and on Unix a SIGTERM or a SIGINT; a status line a second
    // meanwhile.
    let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
    #[cfg(unix)]
    if let Some(signals) = signals {
        let stop_tx = stop_tx.clone();
        std::thread::spawn(move || {
            if signals.recv().is_ok() {
                let _ = stop_tx.send(());
            }
        });
    }
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        let mut line = String::new();
        while let Ok(n) = stdin.lock().read_line(&mut line) {
            if n == 0 {
                break;
            }
            line.clear();
        }
        let _ = stop_tx.send(());
    });
    let mut stdout = std::io::stdout();
    loop {
        if stop_rx.recv_timeout(Duration::from_secs(1)).is_ok() {
            break;
        }
        let mut status = String::new();
        if let Ok(health) = live.health.read() {
            for (id, h) in health.iter() {
                let state = match &h.state {
                    HealthState::Waiting => "waiting".to_string(),
                    HealthState::Live => "live".to_string(),
                    HealthState::Idle { silence_ms } => format!("idle {} s", silence_ms / 1000),
                    HealthState::Retrying(why) => format!("retrying: {why}"),
                    HealthState::Ended => "ended".to_string(),
                    HealthState::Failed(why) => format!("failed: {why}"),
                };
                status.push_str(&format!("{id}: {state} ({}) ", h.count));
            }
        }
        if let Ok(v) = live.vitals.read() {
            status.push_str(&format!("| {} values", v.samples));
        }
        let _ = writeln!(stdout, "{status}");
        let _ = stdout.flush();
    }
    for (id, r) in session.stop() {
        if let Err(e) = r {
            eprintln!("{id}: {e}");
        }
    }
}

/// Run the project's shared instance until it stops (C-099), on SIGTERM or SIGINT too.
fn run_instance(file: &std::path::Path, dir: Option<PathBuf>) -> ! {
    use veredas_portal::instance::{self, InstanceConfig, InstanceError};
    let Some(dir) = dir.or_else(veredas_portal::shared::default_dir) else {
        eprintln!("no home folder to keep the instances' files in: name one with `--instances`");
        std::process::exit(2);
    };
    #[cfg(unix)]
    let signals = stop_signals();
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    #[cfg(unix)]
    if let Some(signals) = signals {
        std::thread::spawn(move || {
            if signals.recv().is_ok() {
                let _ = tx.send(());
            }
        });
    }
    #[cfg(not(unix))]
    std::mem::forget(tx);
    let stop = async move {
        // A sender dropped without a signal is no stop.
        if rx.await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    match instance::run(file, &InstanceConfig::new(dir), stop) {
        Ok(_) => std::process::exit(0),
        Err(InstanceError::Held(project)) => {
            eprintln!("another instance serves {}", project.display());
            std::process::exit(veredas_portal::instance::EXIT_HELD);
        }
        Err(e) => {
            eprintln!("{}: {e}", file.display());
            std::process::exit(2);
        }
    }
}

/// A thread that waits for SIGTERM or SIGINT, its handlers installed when this returns; the
/// receiver gets one message when either comes. `None` when they could not be installed.
#[cfg(unix)]
fn stop_signals() -> Option<std::sync::mpsc::Receiver<()>> {
    let (installed_tx, installed_rx) = std::sync::mpsc::channel::<bool>();
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
            let _ = installed_tx.send(false);
            return;
        };
        rt.block_on(async {
            use tokio::signal::unix::{SignalKind, signal};
            let (Ok(mut term), Ok(mut int)) = (signal(SignalKind::terminate()), signal(SignalKind::interrupt())) else {
                let _ = installed_tx.send(false);
                return;
            };
            let _ = installed_tx.send(true);
            tokio::select! {
                _ = term.recv() => {}
                _ = int.recv() => {}
            }
            let _ = tx.send(());
        });
    });
    installed_rx.recv().ok().filter(|ok| *ok).map(|_| rx)
}

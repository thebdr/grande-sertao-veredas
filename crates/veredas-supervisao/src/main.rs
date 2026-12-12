//! `veredas-supervisao <supervisao.toml> [--check | --ready json]`: join a supervisão file's
//! sessions (each its project's shared portal instance, the `veredas-portal` beside this executable
//! starting it when none runs) and serve them until stdin closes, or read and check it and print
//! the plan without starting anything. With `--ready json`, standard output holds one line a
//! program reads, once the host answers: where it serves (C-057).

// The compiler refuses any foreign function, so none reaches a file, a program or a socket (C-054).
#![forbid(unsafe_code)]

use std::io::{BufRead, Write};
use std::path::PathBuf;

use veredas_supervisao::{Host, config};

const USAGE: &str = "usage: veredas-supervisao <supervisao.toml> [--check | --ready json]";

/// The exit status of a host whose standard output cannot be written (its reader gone): sysexits'
/// I/O error, beside the usage error's 64.
const EXIT_OUTPUT: i32 = 74;

/// Writes `text` on standard output and flushes it, the error kept for the caller to answer: an
/// executable's own output is an I/O path like any other.
fn say(text: &str) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    out.write_all(text.as_bytes())?;
    out.flush()
}

/// Writes `text` and a line break on standard error, the write's error dropped: a reason told where
/// nobody reads is lost, and the exit code still says it (`eprintln!` would panic, exit 101).
fn tell(text: &str) {
    let _ = writeln!(std::io::stderr().lock(), "{text}");
}

/// Stops the host: it stops serving and leaves every session's instance (an instance whose last
/// member it was stops on its own, portal's C-099), each source its instance reads as ended in
/// error said on standard error.
fn stop(host: Host) {
    for (name, failed) in host.stop() {
        for (id, reason) in failed {
            tell(&format!("session `{name}`, {id}: {reason}"));
        }
    }
}

/// What the executable was asked for.
enum Mode {
    Serve,
    Check,
    /// Serve, saying where in the ready line alone.
    Ready,
}

fn main() {
    // Read as the system hands them, so a path that is no UTF-8 is read as it stands.
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    // A flag is an argument that starts with `--`, read by its bytes, so one that is no UTF-8 after
    // its dashes is a flag too, never a file's name.
    let flag = |a: &std::ffi::OsString| a.as_encoded_bytes().starts_with(b"--");
    let (path, mode) = match args.as_slice() {
        [p] if !flag(p) => (PathBuf::from(p), Mode::Serve),
        [p, c] if c == "--check" && !flag(p) => (PathBuf::from(p), Mode::Check),
        [c, p] if c == "--check" && !flag(p) => (PathBuf::from(p), Mode::Check),
        [p, r, j] if r == "--ready" && j == "json" && !flag(p) => (PathBuf::from(p), Mode::Ready),
        [r, j, p] if r == "--ready" && j == "json" && !flag(p) => (PathBuf::from(p), Mode::Ready),
        _ => {
            tell(USAGE);
            std::process::exit(64);
        }
    };
    let cfg = match config::load_file(&path) {
        Ok(c) => c,
        Err(e) => {
            tell(&format!("{}: {e}", path.display()));
            std::process::exit(2);
        }
    };
    if let Mode::Check = mode {
        if let Err(e) = say(&config::plan(&cfg)) {
            tell(&format!("standard output: {e}"));
            std::process::exit(EXIT_OUTPUT);
        }
        return;
    }
    let names: Vec<String> = cfg.sessions.iter().map(|s| s.name.clone()).collect();
    let host = match Host::start(cfg) {
        Ok(h) => h,
        Err(e) => {
            tell(&e.to_string());
            std::process::exit(2);
        }
    };
    // The ready line alone, or the lines a person reads, written and flushed: a reader gone before
    // them (its end closed) stops the host, its sessions closed, the reason on standard error.
    let said = if let Mode::Ready = mode {
        say(&format!("{}\n", host.ready_line()))
    } else {
        let mut for_a_person = format!("serving on http://{}/\n", host.addr());
        for n in &names {
            for_a_person.push_str(&format!("session `{n}` at http://{}/s/{n}/\n", host.addr()));
        }
        for_a_person.push_str("running; close stdin to stop\n");
        say(&for_a_person)
    };
    if let Err(e) = said {
        tell(&format!("standard output: {e}: the host stops"));
        stop(host);
        std::process::exit(EXIT_OUTPUT);
    }
    // Read as bytes: a line in any encoding is no close, only the end of stdin is (or a read that
    // fails other than by an interruption, which no later read would mend).
    let stdin = std::io::stdin();
    let mut line = Vec::new();
    loop {
        match stdin.lock().read_until(b'\n', &mut line) {
            Ok(0) => break,
            Ok(_) => line.clear(),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    stop(host);
}

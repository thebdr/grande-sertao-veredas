//! `veredas-supervisao <supervisao.toml> [--check | --ready json]`: run a supervisão file's sessions
//! and serve them until stdin closes, or read and check it and print the plan without starting
//! anything. With `--ready json`, standard output holds one line a program reads, once the host
//! answers: where it serves (C-057).

// The compiler refuses any foreign function, so none reaches a file, a program or a socket (C-054).
#![forbid(unsafe_code)]

use std::io::BufRead;
use std::path::PathBuf;

use veredas_supervisao::{Host, config};

const USAGE: &str = "usage: veredas-supervisao <supervisao.toml> [--check | --ready json]";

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
            eprintln!("{USAGE}");
            std::process::exit(64);
        }
    };
    let cfg = match config::load_file(&path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{}: {e}", path.display());
            std::process::exit(2);
        }
    };
    if let Mode::Check = mode {
        print!("{}", config::plan(&cfg));
        return;
    }
    let names: Vec<String> = cfg.sessions.iter().map(|s| s.name.clone()).collect();
    let host = match Host::start(cfg) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    if let Mode::Ready = mode {
        // Standard output writes a line whole: the program reads it at once.
        println!("{}", host.ready_line());
    } else {
        println!("serving on http://{}/", host.addr());
        for n in &names {
            println!("session `{n}` at http://{}/s/{n}/", host.addr());
        }
        println!("running; close stdin to stop");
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
    for (name, ends) in host.stop() {
        for (id, r) in ends {
            if let Err(e) = r {
                eprintln!("session `{name}`, {id}: {e}");
            }
        }
    }
}

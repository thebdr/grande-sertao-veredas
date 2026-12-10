//! `veredas-maquinar <bench.toml> [--check | --ready json]`: run a bench file until stdin closes or
//! says `stop`, or the process is asked to end (SIGTERM or SIGINT on Unix, as a service manager or a
//! terminal asks), printing every part's status line once at the start and then once a second (a
//! server's line carries the address it got); with `--check`, read and check the file and its
//! referenced files, print the plan, and exit without starting anything. `--version` prints the
//! executable's name and version. With `--ready json`, stdout holds the status lines for a program
//! alone (C-119, [`veredas_maquinar::status`]): the first once every part has started, one a second,
//! the last once every part has stopped. With `--frames <host:port>`, the bench dials that address
//! before any part starts and writes every frame its parts exchange there (C-120,
//! [`veredas_maquinar::frames`]).
//!
//! Exit codes: 0 when the bench ran and stopped, the check passed or the version was printed; 2 when
//! the file or a referenced file is refused, or a part could not start, with the reason on stderr;
//! 1 on a usage error; with `--ready json`, 74 when a line cannot be written (stdout's reader gone),
//! the bench stopped. Without it, a stdout closed or no longer read changes none of them; a stderr
//! closed changes none of them either way.

use std::ffi::OsString;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

const USAGE: &str = "usage: veredas-maquinar <bench.toml> [--check | --ready json] [--frames <host:port>] | --version";

/// The exit status when a status line for a program cannot be written: sysexits' I/O error, as
/// supervisão's host answers its own reader gone (C-057).
const EXIT_OUTPUT: i32 = 74;

/// How long a write that found a non-blocking stdout full waits before it tries again.
const AGAIN: Duration = Duration::from_millis(20);

/// Prints a line whole, or says why it could not: what the bench does does not hang on it, and a
/// caller that does not care drops the error (a person's lines: a stdout closed or failing is
/// ignored). A stdout left non-blocking (a parent's shared terminal leaves its stdout so with its
/// stdin) that is full takes the rest of the line a moment later (round 8: the line was dropped, the
/// start's lines among them, whenever the reader fell behind).
fn say(line: &str) -> std::io::Result<()> {
    use std::io::ErrorKind::{Interrupted, WouldBlock, WriteZero};
    let mut out = std::io::stdout().lock();
    let bytes = format!("{line}\n");
    let mut rest = bytes.as_bytes();
    while !rest.is_empty() {
        match out.write(rest) {
            Ok(0) => return Err(WriteZero.into()),
            Ok(n) => rest = &rest[n..],
            Err(e) if e.kind() == Interrupted => {}
            Err(e) if e.kind() == WouldBlock => std::thread::sleep(AGAIN),
            Err(e) => return Err(e),
        }
    }
    loop {
        match out.flush() {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == Interrupted => {}
            Err(e) if e.kind() == WouldBlock => std::thread::sleep(AGAIN),
            Err(e) => return Err(e),
        }
    }
}

/// The most of a stdin line kept to be judged: a longer line is no `stop`, read to its end and past
/// without being kept (round 8: a line without an end, `/dev/zero`, was kept whole till the
/// process ran out of memory).
const LONGEST_LINE: usize = 4096;

/// Writes a line to stderr, a stderr closed or failing ignored: the exit code stays the one stated.
fn complain(line: &str) {
    let _ = writeln!(std::io::stderr().lock(), "{line}");
}

/// [`complain`], for a thread that owns its line.
fn complain_owned(line: String) {
    complain(&line);
}

/// Lines enough for some seconds of a large bench's status: a status line that finds the writer this
/// far behind is dropped (a second later another says the same).
const BEHIND: usize = 1024;

/// Why the run ends: asked (stdin, `stop`, a signal), or, for a program, a line it could not write.
enum End {
    Asked,
    Output(std::io::Error),
}

/// A run's lines go out through a thread of their own that the run never waits for, so a consumer
/// that has stopped reading never holds the start, a stop, a signal or the end of the run (round 6:
/// a bounded queue held the end once it was full). A write's failure is ignored for a person; for a
/// program it is sent as the run's end, and no line is written after it.
struct Out {
    lines: Sender<String>,
    queued: Arc<AtomicUsize>,
    done: Receiver<()>,
}

impl Out {
    fn start(program: Option<Sender<End>>) -> Out {
        let (lines, rx) = mpsc::channel::<String>();
        let queued = Arc::new(AtomicUsize::new(0));
        let (done_tx, done) = mpsc::channel();
        let written = Arc::clone(&queued);
        std::thread::spawn(move || {
            let mut failed = false;
            for line in rx {
                if !failed
                    && let Err(e) = say(&line)
                    && let Some(end) = &program
                {
                    failed = true;
                    let _ = end.send(End::Output(e));
                }
                written.fetch_sub(1, Ordering::SeqCst);
            }
            let _ = done_tx.send(());
        });
        Out { lines, queued, done }
    }

    /// A line that must go out, the start's and the end's: queued however far behind the writer is.
    fn send(&self, line: String) {
        self.queued.fetch_add(1, Ordering::SeqCst);
        if self.lines.send(line).is_err() {
            self.queued.fetch_sub(1, Ordering::SeqCst);
        }
    }

    /// A status line, dropped while the writer is `BEHIND` lines behind.
    fn offer(&self, line: String) -> bool {
        if self.queued.load(Ordering::SeqCst) >= BEHIND {
            return false;
        }
        self.send(line);
        true
    }

    /// Every line handed over written, or a few seconds past: a reader that never reads again does
    /// not keep the process.
    fn finish(self) {
        drop(self.lines);
        let _ = self.done.recv_timeout(Duration::from_secs(2));
    }
}

use veredas_maquinar::bench::{self, Bench};
use veredas_maquinar::status::{self, Part, State};

/// A usage error: its reason and the usage line on stderr, exit 1.
fn usage_error(reason: &str) -> ! {
    complain(&format!("{reason}\n{USAGE}"));
    std::process::exit(1);
}

fn main() {
    // The host's timer held fine for the whole run: a 20 ms tick on every platform (Q13).
    let _timer = veredas_maquinar::timer::FineTimer::hold();
    // Read as the system gives them: a path need not be UTF-8.
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        let _ = say(&format!("veredas-maquinar {}", env!("CARGO_PKG_VERSION")));
        return;
    }
    let mut check = false;
    // The status lines for a program in place of a person's (C-119).
    let mut program = false;
    // Where the frames go (C-120).
    let mut frames_to: Option<String> = None;
    let mut file: Option<PathBuf> = None;
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        let bytes = a.as_encoded_bytes();
        if a == "--check" {
            check = true;
        } else if a == "--ready" {
            match rest.next() {
                Some(word) if word == "json" && program => usage_error("`--ready json` given twice"),
                Some(word) if word == "json" => program = true,
                Some(word) => usage_error(&format!("`--ready` takes `json`, not `{}`", word.to_string_lossy())),
                None => usage_error("`--ready` takes `json`"),
            }
        } else if a == "--frames" {
            match rest.next() {
                // An option is no address: `--frames --check` is the flag without its word.
                Some(at) if at.as_encoded_bytes().first() == Some(&b'-') => usage_error("`--frames` takes an address, `<host:port>`"),
                Some(_) if frames_to.is_some() => usage_error("`--frames` given twice"),
                Some(at) => frames_to = Some(at.to_string_lossy().into_owned()),
                None => usage_error("`--frames` takes an address, `<host:port>`"),
            }
        } else if bytes.first() == Some(&b'-') && bytes != b"-" {
            // Any argument beginning with a dash is an option (`-` alone is a file's name).
            usage_error(&format!("unknown option `{}`", a.to_string_lossy()));
        } else if file.is_some() {
            usage_error(&format!("a second bench file `{}`", a.to_string_lossy()));
        } else {
            file = Some(PathBuf::from(a));
        }
    }
    if check && program {
        usage_error("`--check` and `--ready json` together");
    }
    if check && frames_to.is_some() {
        usage_error("`--check` and `--frames` together");
    }
    // SIGTERM and SIGINT are taken before the bench starts, so one that comes early ends the run as
    // stdin closing does, every part stopped and joined, never the process killed under them.
    #[cfg(unix)]
    let signals = (!check).then(stop_signals).flatten();
    let Some(file) = file else {
        complain(USAGE);
        std::process::exit(1);
    };
    let spec = match bench::load_file(&file) {
        Ok(spec) => spec,
        Err(e) => {
            complain(&format!("{}: {e}", file.display()));
            std::process::exit(2);
        }
    };
    let plan = spec.plan();
    if check {
        let _ = say(&format!("{}: {} part(s)", file.display(), plan.len()));
        for line in plan {
            let _ = say(&format!("  {line}"));
        }
        return;
    }
    // The program's connection, dialled before any part starts: a dial that fails stops the start.
    let frames = match &frames_to {
        None => None,
        Some(at) => {
            let token = std::env::var_os(veredas_maquinar::frames::TOKEN).map(|t| t.to_string_lossy().into_owned());
            match veredas_maquinar::frames::dial(at, token.as_deref(), complain_owned) {
                Ok(dialled) => Some(dialled),
                Err(e) => {
                    complain(&format!("frames {at}: {e}"));
                    std::process::exit(2);
                }
            }
        }
    };
    let bench = match Bench::start_with(spec, frames.as_ref().map(|(sink, _)| sink)) {
        Ok(b) => b,
        Err(e) => {
            // The parts that started are stopped: the frames' stream closed as at a stop.
            finish_frames(frames);
            complain(&format!("{}: {e}", file.display()));
            std::process::exit(2);
        }
    };
    // Stdin closing is the stop signal: a line "stop" too, and on Unix a SIGTERM or a SIGINT, each
    // heard from before the start's lines go out.
    let (tx, rx) = std::sync::mpsc::channel::<End>();
    #[cfg(unix)]
    if let Some(signals) = signals {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let _ = signals.recv();
            let _ = tx.send(End::Asked);
        });
    }
    let out = Out::start(program.then(|| tx.clone()));
    std::thread::spawn(move || {
        // Read as bytes: a line that is not UTF-8 is a line like any other, not an end. A stdin
        // left non-blocking (a parent's shared terminal) has nothing yet, not its end: it is read
        // again a moment later, the part of a line already read kept (round 7: it ended the run).
        // A line's first `LONGEST_LINE` bytes are kept, the rest read past.
        let mut stdin = std::io::stdin().lock();
        let mut line = Vec::new();
        let mut cut = false;
        loop {
            let buf = match stdin.fill_buf() {
                Ok(buf) => buf,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                }
                Err(_) => break,
            };
            if buf.is_empty() {
                break;
            }
            let (taken, ends) = match buf.iter().position(|b| *b == b'\n') {
                Some(i) => (i + 1, true),
                None => (buf.len(), false),
            };
            let keep = taken.min(LONGEST_LINE.saturating_sub(line.len()));
            cut |= keep < taken;
            line.extend_from_slice(&buf[..keep]);
            stdin.consume(taken);
            if ends {
                if !cut && String::from_utf8_lossy(&line).trim() == "stop" {
                    break;
                }
                line.clear();
                cut = false;
            }
        }
        let _ = tx.send(End::Asked);
    });
    if program {
        // Every part started: the first line, every address in it answering.
        out.send(status::line(State::Running, &bench.status_parts()));
    } else {
        out.send(format!("{}: {} part(s) running; close stdin or end the process to stop", file.display(), plan.len()));
        for line in &plan {
            out.send(format!("  {line}"));
        }
        // Every part's status at once, with the addresses the servers got: a consumer that started the
        // bench on port 0 reads its port here rather than a second later.
        for line in bench.lines() {
            out.send(line);
        }
    }
    let end = loop {
        if let Ok(end) = rx.recv_timeout(Duration::from_secs(1)) {
            break end;
        }
        if program {
            out.offer(status::line(State::Running, &bench.status_parts()));
        } else {
            for line in bench.lines() {
                if !out.offer(line) {
                    break;
                }
            }
        }
    };
    // The last line names the parts as they were, every state then stopped.
    let last: Vec<Part> = if program { bench.status_parts().into_iter().map(Part::stopped).collect() } else { Vec::new() };
    bench.stop();
    if let End::Output(e) = end {
        // The frames' connection is another reader's: its stream ends as at any stop.
        finish_frames(frames);
        stopped_by_output(e);
    }
    out.send(if program { status::line(State::Stopped, &last) } else { "stopped".into() });
    // Every part stopped: the frames still queued written for two seconds at most, then the closing
    // line and the end of the connection (the last status line goes out meanwhile, on its own
    // thread).
    finish_frames(frames);
    out.finish();
    // The last line could not be written either: the program's reader is gone.
    if let Some(e) = rx.try_iter().find_map(|end| match end {
        End::Output(e) => Some(e),
        End::Asked => None,
    }) {
        stopped_by_output(e);
    }
}

/// The frames' stream ended, every part stopped: what is queued written for two seconds at most,
/// then the closing line and the end of the connection.
fn finish_frames(frames: Option<(veredas_maquinar::frames::Sink, veredas_maquinar::frames::Writer)>) {
    if let Some((sink, writer)) = frames {
        drop(sink);
        writer.finish(Duration::from_secs(2));
    }
}

/// A program's reader gone (a status line could not be written), the bench stopped: why, and 74.
fn stopped_by_output(e: std::io::Error) -> ! {
    complain(&format!("standard output: {e}: the bench stops"));
    std::process::exit(EXIT_OUTPUT);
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

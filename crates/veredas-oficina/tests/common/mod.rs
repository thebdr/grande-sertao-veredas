//! The driver every test of the window uses: Oficina's executable (built with the `driver` feature)
//! started on Qt's `offscreen` platform, or the one `OFICINA_TEST_PLATFORM` names, serving Spix's
//! commands on 127.0.0.1 at a port the system chose for it and the window said (cpp/test_server.cpp),
//! and a small XML-RPC client that speaks to it. The port is the window's from its start, so no
//! other process, another test's window among them, can take it between a choice and a bind.
//!
//! Spix answers an action (a click, typed text) before the action has landed in the interface: a
//! read straight after it can see the state before. So a test never reads once; it waits for the
//! value it expects ([`Shell::wait_for`]), and a value that never comes fails with the last one
//! read.

#![allow(dead_code)]

// The build script links the window's generated C++ into every target of the package, a test's
// included, and that code calls cxx-qt's initialisers and the bridge's Rust side: the test links
// those crates too.
extern crate cxx_qt;
extern crate cxx_qt_lib;
extern crate veredas_oficina;

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// A value as XML-RPC carries it.
#[derive(Clone, Debug, PartialEq)]
pub enum X {
    Str(String),
    Int(i64),
    Bool(bool),
    Double(f64),
    Array(Vec<X>),
    Nil,
}

impl X {
    pub fn str(&self) -> &str {
        match self {
            X::Str(s) => s,
            other => panic!("not a string: {other:?}"),
        }
    }
}

fn escape(s: &str) -> String {
    // A carriage return as a reference: an XML reader turns a raw one into a line feed.
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\r', "&#13;")
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let Some(j) = rest[i..].find(';') else {
            out.push_str(&rest[i..]);
            return out;
        };
        let entity = &rest[i + 1..i + j];
        match entity {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            e if e.starts_with("#x") => out.extend(u32::from_str_radix(&e[2..], 16).ok().and_then(char::from_u32)),
            e if e.starts_with('#') => out.extend(e[1..].parse().ok().and_then(char::from_u32)),
            e => {
                out.push('&');
                out.push_str(e);
                out.push(';');
            }
        }
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    out
}

fn encode(v: &X) -> String {
    match v {
        X::Str(s) => format!("<value><string>{}</string></value>", escape(s)),
        X::Int(n) => format!("<value><int>{n}</int></value>"),
        X::Bool(b) => format!("<value><boolean>{}</boolean></value>", u8::from(*b)),
        X::Double(d) => format!("<value><double>{d}</double></value>"),
        X::Array(a) => format!("<value><array><data>{}</data></array></value>", a.iter().map(encode).collect::<String>()),
        X::Nil => "<value><nil/></value>".to_string(),
    }
}

/// The text between `<tag>` and its `</tag>` at the start of `s` (after spaces), and what follows.
fn element<'a>(s: &'a str, tag: &str) -> Option<(&'a str, &'a str)> {
    let s = s.trim_start();
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let body = s.strip_prefix(&open)?;
    // Values nest only through arrays; a value's closing tag is found by counting.
    let mut depth = 0usize;
    let mut i = 0;
    while i < body.len() {
        if body[i..].starts_with(&open) {
            depth += 1;
            i += open.len();
        } else if body[i..].starts_with(&close) {
            if depth == 0 {
                return Some((&body[..i], &body[i + close.len()..]));
            }
            depth -= 1;
            i += close.len();
        } else {
            i += body[i..].chars().next().map_or(1, char::len_utf8);
        }
    }
    None
}

fn decode(value_body: &str) -> X {
    let b = value_body.trim();
    if b.is_empty() {
        return X::Str(String::new());
    }
    for tag in ["string", "int", "i4", "i8", "boolean", "double", "array"] {
        if let Some((inner, _)) = element(b, tag) {
            return match tag {
                "string" => X::Str(unescape(inner)),
                "int" | "i4" | "i8" => X::Int(inner.trim().parse().expect("an integer")),
                "boolean" => X::Bool(inner.trim() == "1"),
                "double" => X::Double(inner.trim().parse().expect("a double")),
                _ => {
                    let mut items = Vec::new();
                    let (mut data, _) = element(inner, "data").unwrap_or(("", ""));
                    while let Some((v, rest)) = element(data, "value") {
                        items.push(decode(v));
                        data = rest;
                    }
                    X::Array(items)
                }
            };
        }
    }
    if b.starts_with("<nil") {
        return X::Nil;
    }
    // A value with no type is a string, every character of it, its spaces and line ends included.
    X::Str(unescape(value_body))
}

/// Qt's key codes and Spix's modifier for the keys the tests press.
pub const KEY_A: i64 = 0x41;
pub const KEY_RETURN: i64 = 0x0100_0004;
pub const KEY_BACKSPACE: i64 = 0x0100_0003;
pub const KEY_Z: i64 = 0x5A;
pub const CONTROL: i64 = 2;
pub const SHIFT: i64 = 1;

/// The shell, running with no display, and the port its test server listens on.
pub struct Shell {
    child: Child,
    port: u16,
    pub log: std::path::PathBuf,
    /// Closed by the test as a person closes it: its drop waits for its own exit and asks nothing
    /// of the driver, whose request arriving while the window closes is not answered.
    closed: std::cell::Cell<bool>,
}

/// How long the harness waits for a value, a target's readiness or an answer: the one bound of
/// its waits (a caller of `wait_until` names its own where a step takes longer, a run or a search).
pub const WAIT: Duration = Duration::from_secs(10);

/// What the window says on its error output once its test server listens, before the port.
pub const LISTENS: &str = "Oficina's test server listens on 127.0.0.1:";

/// The port the window said it listens on, in its log `text`: its line whole, ended, so that a
/// line read while it is written is not read short.
pub fn said_port(text: &str) -> Option<u16> {
    let rest = &text[text.find(LISTENS)? + LISTENS.len()..];
    rest[..rest.find('\n')?].trim_end_matches('\r').parse().ok()
}

/// Whether `names` (a chain of items' names from the outermost, joined by `/`, as the server says
/// where a click or a key goes) holds the target `path` names last: the item itself or one inside
/// it. A name, not the item: two items of one name, one where the other was, are not told apart.
pub fn holds_name(names: &str, path: &str) -> bool {
    let target = path.rsplit('/').next().unwrap_or(path);
    names.split('/').any(|n| n == target)
}

/// A log's name of its own for each window a test process starts.
fn log_path() -> std::path::PathBuf {
    static STARTED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = STARTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("veredas-oficina-{}-{n}.log", std::process::id()))
}

impl Shell {
    /// Start the shell with `args` on Qt's `offscreen` platform, or on the one
    /// `OFICINA_TEST_PLATFORM` names, and wait until its test server answers.
    pub fn start(args: &[&str], envs: &[(&str, &str)]) -> Shell {
        Shell::start_with(args, envs, &[])
    }

    /// [`Shell::start`], the variables `unset` taken out of the shell's environment last (the
    /// platform's own among them, for a test that names it otherwise or not at all).
    pub fn start_with(args: &[&str], envs: &[(&str, &str)], unset: &[&str]) -> Shell {
        Shell::start_exe(Path::new(env!("CARGO_BIN_EXE_veredas-oficina")), args, envs, unset)
    }

    /// [`Shell::start_with`], the window's executable at `exe` (a copy of it beside stand-ins of
    /// the executables it starts, for a test).
    pub fn start_exe(exe: &Path, args: &[&str], envs: &[(&str, &str)], unset: &[&str]) -> Shell {
        Shell::start_command(Command::new(exe), args, envs, unset)
    }

    /// [`Shell::start_exe`], the command given whole: the window's executable, or a program that
    /// becomes it (`exec`), so that the process the test holds is the window.
    pub fn start_command(mut cmd: Command, args: &[&str], envs: &[(&str, &str)], unset: &[&str]) -> Shell {
        let log = log_path();
        let out = std::fs::File::create(&log).expect("the log");
        // Qt's platform: `offscreen` (no display) unless the run names another, `xcb` for X11.
        let platform = std::env::var("OFICINA_TEST_PLATFORM").unwrap_or_else(|_| "offscreen".to_string());
        // On Windows `offscreen` reads fonts from Qt's own `lib/fonts`, which Qt no longer fills:
        // it is pointed at the system's, so text is laid out with real glyphs as on `windows`.
        if cfg!(windows) && platform == "offscreen" && std::env::var_os("QT_QPA_FONTDIR").is_none() {
            let windir = std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into());
            cmd.env("QT_QPA_FONTDIR", Path::new(&windir).join("Fonts"));
        }
        cmd.args(args)
            .env("QT_QPA_PLATFORM", platform)
            // A port the system chooses, said by the window.
            .env("OFICINA_SPIX_PORT", "0")
            .stdin(Stdio::null())
            .stdout(out.try_clone().expect("the log"))
            .stderr(out);
        // The person's input method (IBus, here) is not the test window's: every key the driver
        // sends would go through it, and its engine and its daemon's pace would decide what is
        // typed (typed capitals arrived as small letters once, under the machine's full load).
        // A test that needs an input method's report sends one itself (`compose`).
        for k in ["QT_IM_MODULE", "QT_IM_MODULES", "XMODIFIERS"] {
            cmd.env_remove(k);
        }
        for (k, v) in envs {
            cmd.env(k, v);
        }
        for k in unset {
            cmd.env_remove(k);
        }
        let mut child = cmd.spawn().expect("the shell starts");
        let until = Instant::now() + Duration::from_secs(30);
        let read = |log: &Path| std::fs::read_to_string(log).unwrap_or_default();
        let port = loop {
            if let Some(port) = said_port(&read(&log)) {
                break port;
            }
            if let Ok(Some(status)) = child.try_wait() {
                panic!("the shell ended ({status}) before its test server listened; its log:\n{}", read(&log));
            }
            if Instant::now() >= until {
                let _ = child.kill();
                let _ = child.wait();
                panic!("the shell's test server never listened; its log:\n{}", read(&log));
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let shell = Shell { child, port, log, closed: std::cell::Cell::new(false) };
        loop {
            if shell.try_call("wait", &[X::Int(1)]).is_ok() {
                return shell;
            }
            assert!(Instant::now() < until, "the shell's test server never answered; its log:\n{}", shell.log_text());
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The window's process id.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// The port its test server listens on.
    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn log_text(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }

    pub fn try_call(&self, method: &str, params: &[X]) -> Result<X, String> {
        let body = format!(
            "<?xml version=\"1.0\"?><methodCall><methodName>{method}</methodName><params>{}</params></methodCall>",
            params.iter().map(|p| format!("<param>{}</param>", encode(p))).collect::<String>()
        );
        let mut s = TcpStream::connect(("127.0.0.1", self.port)).map_err(|e| e.to_string())?;
        s.set_read_timeout(Some(Duration::from_secs(30))).map_err(|e| e.to_string())?;
        write!(
            s,
            "POST /RPC2 HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .map_err(|e| e.to_string())?;
        let mut raw = Vec::new();
        // Read the head, then exactly the body its length announces.
        let mut buf = [0u8; 4096];
        let (head_end, length) = loop {
            let n = s.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                return Err("the server closed before answering".into());
            }
            raw.extend_from_slice(&buf[..n]);
            if let Some(i) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&raw[..i]).to_ascii_lowercase();
                let length = head.lines().find_map(|l| l.strip_prefix("content-length:").map(|v| v.trim().parse::<usize>()));
                break (i + 4, length.and_then(Result::ok));
            }
        };
        loop {
            if length.is_some_and(|len| raw.len() >= head_end + len) {
                break;
            }
            let n = s.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            raw.extend_from_slice(&buf[..n]);
        }
        let text = String::from_utf8_lossy(&raw[head_end..]).into_owned();
        if text.contains("<fault>") {
            return Err(text);
        }
        let start = text.find("<param>").ok_or_else(|| format!("no answer in {text}"))?;
        let (param, _) = element(&text[start..], "param").ok_or_else(|| format!("no param in {text}"))?;
        let (value, _) = element(param, "value").ok_or_else(|| format!("no value in {text}"))?;
        Ok(decode(value))
    }

    pub fn call(&self, method: &str, params: &[X]) -> X {
        self.try_call(method, params).unwrap_or_else(|e| panic!("{method}: {e}\nthe shell's log:\n{}", self.log_text()))
    }

    /// Wait until `path` is ready for a person's click: shown, enabled, still (its place on the
    /// screen the same in two reads, one turn of the window's event loop apart), its middle inside
    /// the window, and the click there predicted to land on it (the server's `hitAt`: the item Qt's
    /// delivery would pick at that point, by the same rule, the target or inside it; a field a
    /// clipping list hides, or a box another item covers, is not ready), up to [`WAIT`]; fails by
    /// name with what it last read. While it is shown and enabled but not ready, the views that hold
    /// it are scrolled toward it as a person scrolls to a control out of sight (the server's
    /// `bringIntoView`: each Flickable among its ancestors, a ScrollView's or a list's, just far
    /// enough to show it, never past the content's ends), at every read, so content laid out after
    /// a scroll that pushes it out again is scrolled past again, as often as it takes within the
    /// bound. A list's row not yet made is no item to scroll to: the test brings it in. Every click
    /// of the harness waits for it first, and a key or typed text for [`Shell::ready_for_keys`]: an
    /// action sent once to a target not yet ready is lost, and no wait after it brings it back. (An
    /// action sent around the harness is refused by the component test, C-250.)
    pub fn ready(&self, path: &str) {
        self.check_ready(path, true, WAIT).unwrap_or_else(|e| self.fail(&e));
    }

    /// Wait until `path` is ready for a key or typed text: shown, enabled and holding the keyboard's
    /// focus (`activeFocus`), up to [`WAIT`]. The window hands keys to the item that has the
    /// focus, whatever path an action names: a key sent while another item holds it goes there.
    pub fn ready_for_keys(&self, path: &str) {
        self.check_ready(path, false, WAIT).unwrap_or_else(|e| self.fail(&e));
    }

    fn fail(&self, why: &str) -> ! {
        panic!("{why}\nthe shell's log:\n{}", self.log_text())
    }

    /// Whether `path` becomes ready for a click (`placed`, as [`Shell::ready`] says) or for keys
    /// (as [`Shell::ready_for_keys`] says) within `within`, read at least once; the error names it
    /// and says what was last read.
    pub fn check_ready(&self, path: &str, placed: bool, within: Duration) -> Result<(), String> {
        let until = Instant::now() + within;
        let window = path.split('/').next().unwrap_or(path).to_string();
        let mut scrolled = 0u32;
        loop {
            // Shown first: a property read of an item that is not there is one of Spix's errors.
            let last = if self.visible(path) {
                let enabled = self.try_call("getStringProperty", &[X::Str(path.into()), X::Str("enabled".into())]);
                let place = self.try_call("getBoundingBox", &[X::Str(path.into())]).ok();
                let frame = self.try_call("getBoundingBox", &[X::Str(window.clone())]).ok();
                let numbers = |b: &Option<X>| match b {
                    Some(X::Array(v)) if v.len() == 4 => v.iter().map(|n| match n { X::Double(d) => Some(*d), X::Int(i) => Some(*i as f64), _ => None }).collect::<Option<Vec<f64>>>(),
                    _ => None,
                };
                let inside = match (numbers(&place), numbers(&frame)) {
                    (Some(p), Some(w)) => {
                        let (cx, cy) = (p[0] + p[2] / 2.0, p[1] + p[3] / 2.0);
                        cx >= w[0] && cx < w[0] + w[2] && cy >= w[1] && cy < w[1] + w[3]
                    }
                    _ => false,
                };
                let enabled_ok = matches!(&enabled, Ok(X::Str(e)) if e == "true");
                // Still: its place read again at once, each read a turn of the window's event
                // loop, a layout between them moving it. A target already ready costs no pause.
                let again = if placed && enabled_ok && inside { self.try_call("getBoundingBox", &[X::Str(path.into())]).ok() } else { None };
                let still = place.is_some() && again == place;
                // Landing: the named items the window would find under the target's middle hold
                // the target's own name.
                let hit = match (numbers(&place), numbers(&frame)) {
                    (Some(p), Some(w)) if placed && enabled_ok && inside && still => {
                        let (x, y) = (p[0] + p[2] / 2.0 - w[0], p[1] + p[3] / 2.0 - w[1]);
                        match self.try_call("hitAt", &[X::Str(window.clone()), X::Double(x), X::Double(y)]) {
                            Ok(X::Str(chain)) => chain,
                            other => format!("{other:?}"),
                        }
                    }
                    _ => String::new(),
                };
                let lands = holds_name(&hit, path);
                let focused = !placed && enabled_ok && matches!(self.try_call("getStringProperty", &[X::Str(path.into()), X::Str("activeFocus".into())]), Ok(X::Str(f)) if f == "true");
                if enabled_ok && if placed { inside && still && lands } else { focused } {
                    return Ok(());
                }
                // Out of sight or under another item: scrolled toward, as a person scrolls to it.
                if placed && enabled_ok && matches!(self.try_call("bringIntoView", &[X::Str(path.into())]), Ok(X::Bool(true))) {
                    scrolled += 1;
                }
                if placed {
                    format!("enabled {enabled:?}, at {place:?} then {again:?}, its middle inside the window {inside}, its views scrolled toward it {scrolled} times, under it {hit:?}")
                } else {
                    format!("enabled {enabled:?}, the keyboard's focus {focused}")
                }
            } else {
                "not shown".to_string()
            };
            if Instant::now() >= until {
                let rule = if placed { "shown, enabled, still, inside the window, the click landing on it" } else { "shown, enabled, holding the focus" };
                return Err(format!("{path}: never ready for an action ({rule}): {last}"));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Click `path` as a person does, once it is ready ([`Shell::ready`]), and check that the press
    /// went to it: the item that held the press when the release reached the window (the server's
    /// `pressesSeen`), it or one of its ancestors named as the target. Fails by name otherwise.
    pub fn click(&self, path: &str) {
        self.try_click(path, WAIT).unwrap_or_else(|e| self.fail(&e));
    }

    /// [`Shell::click`], `path` given `within` to become ready; what went wrong as the error.
    pub fn try_click(&self, path: &str, within: Duration) -> Result<(), String> {
        self.check_ready(path, true, within)?;
        self.delivered(path, "pressesSeen", "the press", || self.try_call("mouseClick", &[X::Str(path.into())]))
    }

    /// Click `path` with Qt's mouse `button` (1 the left) and keyboard `modifiers` held (Spix's: 1
    /// Shift, 2 Control), as [`Shell::click`] does.
    pub fn click_with(&self, path: &str, button: i64, modifiers: i64) {
        self.check_ready(path, true, WAIT)
            .and_then(|()| self.delivered(path, "pressesSeen", "the press", || self.try_call("mouseClickWithButton", &[X::Str(path.into()), X::Int(button), X::Int(modifiers)])))
            .unwrap_or_else(|e| self.fail(&e));
    }

    /// Type `text` into `path` as a person does, once it is ready for keys, and check that the text
    /// went to it: the item holding the keyboard's focus when it reached the window (the server's
    /// `keysSeen`), it or one of its ancestors named as the target. Fails by name otherwise.
    pub fn type_text(&self, path: &str, text: &str) {
        self.try_type(path, text, WAIT).unwrap_or_else(|e| self.fail(&e));
    }

    /// [`Shell::type_text`], `path` given `within` to become ready; what went wrong as the error.
    pub fn try_type(&self, path: &str, text: &str, within: Duration) -> Result<(), String> {
        self.check_ready(path, false, within)?;
        self.delivered(path, "keysSeen", "the text", || self.try_call("inputText", &[X::Str(path.into()), X::Str(text.into())]))
    }

    /// For the test of the delivery check alone (C-250): a click sent to `path` with no wait for its
    /// readiness, its delivery checked as [`Shell::click`] checks it. The component test refuses it
    /// anywhere else.
    pub fn click_unready(&self, path: &str) -> Result<(), String> {
        self.delivered(path, "pressesSeen", "the press", || self.try_call("mouseClick", &[X::Str(path.into())]))
    }

    /// For the test of the delivery check alone (C-250): `text` typed into `path` with no wait for
    /// the keyboard's focus, its delivery checked as [`Shell::type_text`] checks it. The component
    /// test refuses it anywhere else.
    pub fn type_unready(&self, path: &str, text: &str) -> Result<(), String> {
        self.delivered(path, "keysSeen", "the text", || self.try_call("inputText", &[X::Str(path.into()), X::Str(text.into())]))
    }

    /// How many presses (`pressesSeen`) or keys (`keysSeen`) have reached a window, and the names
    /// of the item that held the last.
    fn seen(&self, which: &str) -> Result<(i64, String), String> {
        match self.try_call(which, &[])? {
            X::Array(v) => match v.as_slice() {
                [X::Int(n), X::Str(names)] => Ok((*n, names.clone())),
                other => Err(format!("{which}: {other:?}")),
            },
            other => Err(format!("{which}: {other:?}")),
        }
    }

    /// Send an action with `send`, wait (up to [`WAIT`]) until it has reached the window, and check
    /// that the item it went to (`which` says) is `path` or inside it; `what` names it in the error.
    fn delivered(&self, path: &str, which: &str, what: &str, send: impl FnOnce() -> Result<X, String>) -> Result<(), String> {
        let before = self.seen(which)?.0;
        send()?;
        let until = Instant::now() + WAIT;
        loop {
            let (count, names) = self.seen(which)?;
            if count > before {
                return if holds_name(&names, path) {
                    Ok(())
                } else if names.is_empty() {
                    Err(format!("{path}: {what} went to no named item"))
                } else {
                    Err(format!("{path}: {what} went to {names}"))
                };
            }
            if Instant::now() >= until {
                return Err(format!("{path}: {what} never reached the window; Spix's errors: {:?}", self.try_call("getErrors", &[])));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn property(&self, path: &str, name: &str) -> String {
        self.call("getStringProperty", &[X::Str(path.into()), X::Str(name.into())]).str().to_string()
    }

    pub fn set_property(&self, path: &str, name: &str, value: &str) {
        self.call("setStringProperty", &[X::Str(path.into()), X::Str(name.into()), X::Str(value.into())]);
    }

    /// Call `path`'s QML function `method` with `args`; its answer. A query's answer is asserted
    /// through [`Shell::expect_answer`] (asked again until it comes); a function that acts is
    /// called through [`Shell::act`], whose answer is its own.
    pub fn invoke(&self, path: &str, method: &str, args: &[X]) -> X {
        self.call("invokeMethod", &[X::Str(path.into()), X::Str(method.into()), X::Array(args.to_vec())])
    }

    /// Call `path`'s QML function `method`, one that acts (a composition, a commit, a row shown, an
    /// export started): its answer is what it did, read once as it returns. Asserting it is no
    /// read of the window's state; the component test (C-250) refuses `invoke` inside an
    /// assertion and lets `act` through.
    pub fn act(&self, path: &str, method: &str, args: &[X]) -> X {
        self.invoke(path, method, args)
    }

    pub fn visible(&self, path: &str) -> bool {
        self.call("existsAndVisible", &[X::Str(path.into())]) == X::Bool(true)
    }

    /// Wait until the property reads `expected`, and fail with the last value read if it never does.
    pub fn wait_for(&self, path: &str, name: &str, expected: &str) {
        self.wait_until(path, name, WAIT, |v| v == expected, expected);
    }

    /// Assert that `path`'s property `name` reads `expected`, waiting up to ten seconds for it: the
    /// way a window test asserts a property's value. The driver answers an action (a click, a key,
    /// a pick, an invocation) before its effect has landed, so a single read straight after can see
    /// the value before it; a value already there passes at once. (A read asserted once is refused
    /// by the component test, C-250.)
    pub fn expect(&self, path: &str, name: &str, expected: &str, what: &str) {
        let want = if what.is_empty() { format!("{expected:?}") } else { format!("{expected:?}: {what}") };
        self.wait_until(path, name, WAIT, |v| v == expected, &want);
    }

    /// Assert that `read` (a reading of the window through a test's own helper: rows, a grid, a
    /// form's field) gives `expected`, reading again up to [`WAIT`] until it does; the value last
    /// read. The way a test asserts on what its helpers read, as `expect` is for a property.
    pub fn expect_value<T: PartialEq<U> + std::fmt::Debug, U: std::fmt::Debug + ?Sized>(&self, read: impl Fn() -> T, expected: &U, what: &str) -> T {
        let until = Instant::now() + WAIT;
        loop {
            let got = read();
            if got == *expected {
                return got;
            }
            assert!(Instant::now() < until, "waited for {expected:?}{}{what}, last read {got:?}", if what.is_empty() { "" } else { ": " });
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Assert that `holds` comes true (a condition on what a test's helpers read), asking again up to
    /// [`WAIT`].
    pub fn eventually(&self, mut holds: impl FnMut() -> bool, what: &str) {
        let until = Instant::now() + WAIT;
        while !holds() {
            assert!(Instant::now() < until, "waited for {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Assert that each `(path, name, value)` reads its value, all of them read in one pass, waiting
    /// up to ten seconds for a pass where all hold together.
    pub fn expect_together(&self, expected: &[(&str, &str, &str)], what: &str) {
        let until = Instant::now() + WAIT;
        loop {
            let read: Vec<Result<X, String>> = expected.iter().map(|(p, n, _)| self.try_call("getStringProperty", &[X::Str((*p).into()), X::Str((*n).into())])).collect();
            if read.iter().zip(expected).all(|(r, (_, _, v))| matches!(r, Ok(X::Str(s)) if s == v)) {
                return;
            }
            assert!(Instant::now() < until, "waited for {expected:?} together{}{what}, last read {read:?}", if what.is_empty() { "" } else { ": " });
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Assert that `path`'s QML function `method`, a query that changes nothing, answers `expected`
    /// for `args`, asking again up to ten seconds until it does.
    pub fn expect_answer(&self, path: &str, method: &str, args: &[X], expected: X, what: &str) {
        let until = Instant::now() + WAIT;
        loop {
            let got = self.invoke(path, method, args);
            if got == expected {
                return;
            }
            assert!(Instant::now() < until, "{path}.{method}({args:?}): waited for {expected:?}{}{what}, last answered {got:?}", if what.is_empty() { "" } else { ": " });
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Assert that `path` is shown (it exists and is visible) or is not, waiting up to ten seconds.
    pub fn expect_shown(&self, path: &str, shown: bool, what: &str) {
        let until = Instant::now() + WAIT;
        while self.visible(path) != shown {
            assert!(Instant::now() < until, "{path}: waited to be {}{}{what}", if shown { "shown" } else { "not shown" }, if what.is_empty() { "" } else { ": " });
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn wait_until(&self, path: &str, name: &str, within: Duration, ok: impl Fn(&str) -> bool, what: &str) -> String {
        let until = Instant::now() + within;
        loop {
            let v = self.try_call("getStringProperty", &[X::Str(path.into()), X::Str(name.into())]);
            if let Ok(X::Str(s)) = &v
                && ok(s)
            {
                return s.clone();
            }
            assert!(Instant::now() < until, "{path}.{name}: waited for {what:?}, last read {v:?}\nthe shell's log:\n{}", self.log_text());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn errors(&self) -> Vec<String> {
        match self.call("getErrors", &[]) {
            X::Array(a) => a.into_iter().map(|e| e.str().to_string()).collect(),
            other => panic!("errors: {other:?}"),
        }
    }

    /// The labels of the rows `row0`, `row1`, ... as the tree draws them, up to the first row
    /// not drawn.
    pub fn rows(&self) -> Vec<String> {
        (0..).map_while(|i| {
            let path = format!("oficina/row{i}");
            self.visible(&path).then(|| self.property(&path, "label"))
        }).collect()
    }

    /// Wait until the tree draws exactly `expected`, and fail with the last rows read.
    pub fn wait_for_rows(&self, expected: &[&str]) {
        let until = Instant::now() + WAIT;
        loop {
            let rows = self.rows();
            if rows == expected {
                return;
            }
            assert!(Instant::now() < until, "the tree's rows: waited for {expected:#?}\nlast read {rows:#?}\nthe shell's log:\n{}", self.log_text());
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The path of the tree's first row whose label begins with `prefix`, waiting for it.
    pub fn row_of(&self, prefix: &str) -> String {
        let until = Instant::now() + WAIT;
        loop {
            if let Some(i) = self.rows().iter().position(|r| r.starts_with(prefix)) {
                return format!("oficina/row{i}");
            }
            assert!(Instant::now() < until, "no row begins with {prefix:?}: {:#?}", self.rows());
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Press `key` with `modifiers` (Spix's: 1 Shift, 2 Control, 4 Alt) on `path` as a person does,
    /// once it is ready for keys, checked as [`Shell::type_text`] checks its text.
    pub fn key(&self, path: &str, key: i64, modifiers: i64) {
        self.try_key(path, key, modifiers, WAIT).unwrap_or_else(|e| self.fail(&e));
    }

    /// [`Shell::key`], `path` given `within` to become ready; what went wrong as the error.
    pub fn try_key(&self, path: &str, key: i64, modifiers: i64, within: Duration) -> Result<(), String> {
        self.check_ready(path, false, within)?;
        self.delivered(path, "keysSeen", "the key", || self.try_call("enterKey", &[X::Str(path.into()), X::Int(key), X::Int(modifiers)]))
    }

    /// Replace a text field's whole text as a person does: click it, select all, type, Return.
    pub fn retype(&self, path: &str, text: &str) {
        self.click(path);
        self.wait_for(path, "activeFocus", "true");
        self.key(path, KEY_A, CONTROL);
        self.type_text(path, text);
        self.key(path, KEY_RETURN, 0);
    }

    /// What `expression` gives in the page of the pane at `pane`, read through the pane's hook in a
    /// world of its own (`evaluate`), as JSON.
    pub fn eval(&self, pane: &str, expression: &str) -> String {
        self.eval_with(pane, "evaluate", expression)
    }

    /// `eval` through another of the pane's hooks (`evaluateInPage`, the page's own world).
    pub fn eval_with(&self, pane: &str, hook: &str, expression: &str) -> String {
        static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let n = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let script = format!("JSON.stringify([{n}, (function () {{ try {{ return {expression}; }} catch (e) {{ return 'error: ' + e; }} }})()])");
        self.invoke(pane, hook, &[X::Str(script)]);
        let prefix = format!("[{n},");
        let got = self.wait_until(pane, "probe", WAIT, |v| v.starts_with(&prefix), "the page's answer");
        got[prefix.len()..got.len() - 1].to_string()
    }

    /// Close the window as a person does (its close guard asked first); nothing more is asked of
    /// it after, and its drop waits for its own exit.
    pub fn close_window(&self) {
        self.invoke("oficina", "close", &[]);
        self.closed.set(true);
    }

    pub fn screenshot(&self, path: &str, file: &Path) {
        self.call("takeScreenshot", &[X::Str(path.into()), X::Str(file.display().to_string())]);
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        // A window the test closed ends by itself (a host it started given ten seconds to end);
        // one still open is asked to quit.
        let wait = if self.closed.get() {
            Duration::from_secs(20)
        } else {
            let _ = self.try_call("quit", &[]);
            Duration::from_secs(10)
        };
        let until = Instant::now() + wait;
        while Instant::now() < until {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

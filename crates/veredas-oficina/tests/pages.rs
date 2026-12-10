//! Supervisão's pages as tabs (C-256), driven through the window as a person drives it, over the
//! real executables: supervisão's host (started by the Pages pane with `--ready json`) and the
//! bench's (the plant: an OPC UA server the host's session reads). The pane lists the project's
//! supervisão files, starts the host, says where it serves and its sessions, opens a session's page
//! as a tab at its views, the page read back through Oficina's hook and finding no bridge object;
//! the host stopped, and ended with the window. Stand-ins for the host say a host that does not
//! start, a ready line of another version and a host that ends by itself.
//!
//! The executables must be built in the same build folder as Oficina's: `cargo build -p
//! veredas-supervisao -p veredas-maquinar --bins` (under the engine lock): the test says so if one
//! is not.
#![cfg(target_os = "linux")]

mod common;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use common::{Shell, X};

/// Qt's key code for Escape.
const KEY_ESCAPE: i64 = 0x0100_0000;

fn beside(name: &str) -> PathBuf {
    let exe = Path::new(env!("CARGO_BIN_EXE_veredas-oficina")).with_file_name(name);
    assert!(exe.is_file(), "{name} is not built beside Oficina's ({}): cargo build -p veredas-supervisao -p veredas-maquinar --bins", exe.display());
    exe
}

#[test]
fn a_host_stopped_as_it_starts_hung_or_writing_no_text_is_said_and_stopped() {
    let line = r#"{"format":"veredas-supervisao-ready","version":1,"address":"http://127.0.0.1:1/","sessions":[{"name":"a","title":"A","path":"/s/a/"}]}"#;
    let cases = format!(
        "  slow.toml) sleep 2; echo '{line}'; cat > /dev/null; exit 0 ;;\n  hang.toml) echo '{line}'; exec sleep 40 ;;\n  mute.toml) exec sleep 40 ;;\n  bytes.toml) printf '\\377\\376\\n'; cat > /dev/null; exit 0 ;;\n  many.toml) printf 'one\\ntwo\\n\\nthree\\nfour\\n\\n' >&2; exit 2 ;;\n  quiet.toml) exit 2 ;;\n  mixed.toml) printf 'first\\n\\377\\nthe real reason\\n' >&2; exit 2 ;;\n  flood.toml) printf '\\377\\n' >&2; head -c 200000 /dev/zero | tr '\\000' a >&2; echo >&2; echo why >&2; exit 2 ;;"
    );
    let files: Vec<(&str, &str)> = ["slow.toml", "hang.toml", "mute.toml", "bytes.toml", "many.toml", "quiet.toml", "mixed.toml", "flood.toml"].iter().map(|f| (*f, "127.0.0.1:0")).collect();
    let t = StandIns::new(&cases, &files);
    let shell = &t.shell;
    // Stopped while it starts: its line, arriving after, is no host serving; it stopped.
    start_on(shell, "slow.toml");
    phase(shell, "starting", Duration::from_secs(10));
    shell.click(&item("stopHost"));
    shell.wait_until(&item("hostStatus"), "text", Duration::from_secs(20), |s| s.starts_with("the host stopped") || s.starts_with("the host ended"), "its end");
    assert_eq!((shell.property(PANE, "phase"), shell.property(&item("hostStatus"), "text")), ("stopped".to_string(), "the host stopped (exit 0)".to_string()));
    assert_eq!(shell.property(PANE, "sessionsJson"), "[]");
    // Serving and hung, its output held open: killed ten seconds after its standard input closed.
    for (file, first) in [("hang.toml", "serving"), ("mute.toml", "starting")] {
        start_on(shell, file);
        phase(shell, first, Duration::from_secs(10));
        let pid: u32 = shell.property(PANE, "pid").parse().expect("its process");
        shell.click(&item("stopHost"));
        let asked = Instant::now();
        shell.wait_until(&item("hostStatus"), "text", Duration::from_secs(20), |s| s.contains("killed") || s.starts_with("the host stopped") || s.starts_with("the host ended"), "its end");
        assert_eq!(
            (shell.property(PANE, "phase"), shell.property(&item("hostStatus"), "text")),
            ("stopped".to_string(), "the host did not end within ten seconds of its standard input closing: killed".to_string()),
            "{file}"
        );
        assert!(asked.elapsed() >= Duration::from_secs(10), "{file}: not before its ten seconds, {:?}", asked.elapsed());
        ended(pid);
    }
    // A first line that is no UTF-8 text: refused, the host stopped.
    start_on(shell, "bytes.toml");
    shell.wait_until(&item("hostStatus"), "text", Duration::from_secs(20), |s| s.starts_with("the host's ready line"), "its line refused");
    assert_eq!(shell.property(&item("hostStatus"), "text"), "the host's ready line is not read: the ready line is no UTF-8 text; the host stopped (exit 0)");
    // Its standard error quoted: its last three lines that hold text, or that it said nothing.
    start_on(shell, "many.toml");
    shell.wait_until(&item("hostStatus"), "text", Duration::from_secs(20), |s| s.starts_with("the host did not start") && s.contains("four"), "its refusal");
    assert_eq!(shell.property(&item("hostStatus"), "text"), "the host did not start (exit 2): two / three / four");
    start_on(shell, "quiet.toml");
    shell.wait_until(&item("hostStatus"), "text", Duration::from_secs(20), |s| s.starts_with("the host did not start") && s.contains("nothing"), "its silence");
    assert_eq!(shell.property(&item("hostStatus"), "text"), "the host did not start (exit 2): it said nothing on standard error");
    // A line of standard error that is no UTF-8 text: shown with its bytes replaced, and what
    // follows still read, the host never cut off as it writes.
    start_on(shell, "mixed.toml");
    shell.wait_until(&item("hostStatus"), "text", Duration::from_secs(20), |s| s.starts_with("the host did not start") && s.contains("first"), "its refusal");
    assert_eq!(shell.property(&item("hostStatus"), "text"), "the host did not start (exit 2): first / \u{fffd} / the real reason");
    start_on(shell, "flood.toml");
    shell.wait_until(&item("hostStatus"), "text", Duration::from_secs(20), |s| s.starts_with("the host did not start") && s.ends_with("why"), "its refusal");
    let status = shell.property(&item("hostStatus"), "text");
    assert!(status.starts_with("the host did not start (exit 2): \u{fffd} / aaaa") && status.ends_with("a / why"), "{}", &status[..80.min(status.len())]);
    assert_eq!(shell.errors(), Vec::<String>::new());
    // Serving and hung as the window closes: the window's closing waits, then kills it.
    start_on(shell, "hang.toml");
    phase(shell, "serving", Duration::from_secs(10));
    let pid: u32 = shell.property(PANE, "pid").parse().expect("its process");
    shell.close_window();
    ended(pid);
    drop(t.bin);
    drop(t.dir);
}

#[test]
fn a_found_host_s_sessions_are_left_when_another_start_begins() {
    use std::io::{Read, Write};
    // A host already serving the file's bound port, as the test answers its sessions there.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("its address").port();
    std::thread::spawn(move || {
        for c in listener.incoming() {
            let Ok(mut c) = c else { continue };
            let mut buf = [0u8; 2048];
            let n = c.read(&mut buf).unwrap_or(0);
            let asked = String::from_utf8_lossy(&buf[..n]).into_owned();
            let body = r#"{"sessions":[{"name":"x","title":"X","path":"/s/x/"}]}"#;
            let answer = if asked.starts_with("GET /api/sessions ") { format!("HTTP/1.0 200 OK\r\ncontent-length: {}\r\n\r\n{body}", body.len()) } else { "HTTP/1.0 404 Not Found\r\ncontent-length: 0\r\n\r\n".to_string() };
            let _ = c.write_all(answer.as_bytes());
        }
    });
    let next = r#"{"format":"veredas-supervisao-ready","version":1,"address":"http://127.0.0.1:1/","sessions":[{"name":"a","title":"A","path":"/s/a/"}]}"#;
    let next = next.replace(r#"}]}"#, r#"},{"name":"b","title":"B","path":"/s/b/"}]}"#);
    // The serving host finishes its own stop (a second, then a mark) once its standard input closes.
    let mark = std::env::temp_dir().join(format!("oficina-pages-stopped-{}", std::process::id()));
    let _ = std::fs::remove_file(&mark);
    let cases = format!("  found.toml) echo 'address in use' >&2; exit 2 ;;\n  next.toml) sleep 3; echo '{next}'; cat > /dev/null; sleep 1; touch {}; exit 0 ;;", mark.display());
    let bind = format!("127.0.0.1:{port}");
    let t = StandIns::new(&cases, &[("found.toml", &bind), ("next.toml", "127.0.0.1:0")]);
    let shell = &t.shell;
    // An editor open first: a page opens as a tab beside it.
    shell.invoke("oficina/area", "openEditor", &[X::Str(t.dir.path().join("next.toml").display().to_string())]);
    tab_open(shell, "editor0");
    // A file written after the project opened: listed once the list is opened again, the file
    // picked kept.
    std::fs::write(t.dir.path().join("later.toml"), "format = \"veredas-supervisao\"\nversion = 1\nbind = \"127.0.0.1:0\"\n").expect("a later file");
    assert_eq!(shell.property(PANE, "filesJson"), r#"["found.toml","next.toml"]"#);
    open_list(shell);
    assert_eq!(shell.property(PANE, "filesJson"), r#"["found.toml","later.toml","next.toml"]"#);
    shell.wait_for(&item("filePick"), "currentText", "found.toml");
    start_on(shell, "found.toml");
    phase(shell, "found", Duration::from_secs(30));
    assert_eq!(shell.property(&item("session0/sessionTitle"), "text"), "X (x)");
    // The list opened again: the failure's line kept, the found line too.
    let line = shell.property(&item("hostStatus"), "text");
    assert_eq!(line, "the host did not start (exit 2): address in use");
    open_list(shell);
    assert_eq!((shell.property(&item("hostStatus"), "text"), shell.visible(&item("foundHost"))), (line, true));
    shell.click(&item("session0/openPage"));
    tab_open(shell, "page_x");
    let rect = |name: &str| shell.invoke("oficina/area", "paneRect", &[X::Str(name.into())]);
    assert_eq!(rect("page_x"), rect("editor0"), "the page tabbed with the editor");
    // Another start: the found host's sessions and pages left at once, its tab closed.
    start_on(shell, "next.toml");
    phase(shell, "starting", Duration::from_secs(10));
    assert_eq!(shell.property(PANE, "sessionsJson"), "[]");
    assert_eq!(shell.invoke(PANE, "pageAddress", &[X::Str("x".into()), X::Str(String::new())]), X::Str(String::new()));
    assert!(!shell.visible(&item("session0")) && !shell.visible(&item("foundHost")));
    assert_eq!(shell.invoke("oficina/area", "describeOpen", &[X::Str("page_x".into())]), X::Bool(false));
    phase(shell, "serving", Duration::from_secs(20));
    assert_eq!(shell.property(&item("session0/sessionTitle"), "text"), "A (a)");
    // Two sessions' pages, no editor open: the second opens beside the first.
    assert!(shell.invoke("oficina/area", "closeDock", &[X::Str("editor0".into())]) != X::Bool(false));
    shell.click(&item("session0/openPage"));
    tab_open(shell, "page_a");
    shell.click(&item("session1/openPage"));
    tab_open(shell, "page_b");
    assert_eq!(rect("page_b"), rect("page_a"), "the second page tabbed with the first");
    assert_eq!(shell.errors(), Vec::<String>::new());
    // The window closed while it serves: the host told to stop and its stop waited for, not cut off.
    let pid: u32 = shell.property(PANE, "pid").parse().expect("its process");
    shell.close_window();
    ended(pid);
    assert!(mark.exists(), "the host finished its own stop before the window was gone");
    let _ = std::fs::remove_file(&mark);
}

/// The TOML blocks and the SVG block of a reference in `docs/`, in order.
fn blocks(name: &str, lang: &str) -> Vec<String> {
    let doc = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs").join(name)).expect("the reference");
    doc.split(&format!("```{lang}\n")).skip(1).map(|b| b.split("\n```").next().expect("a block").to_string()).collect()
}

/// The bench of the worked example (`docs/binding-schema.md`): an OPC UA server `plc` holding its
/// tags, the loop's speed at 1.5, run as its executable runs it; stopped when dropped.
struct Bench {
    child: Child,
    endpoint: String,
}

impl Bench {
    fn start(dir: &Path) -> Bench {
        let text = "format = \"veredas-bench\"\nversion = 1\nseed = 5\n\n[[opc]]\nname = \"plc\"\nport = 0\ntags = [\n  { id = \"speed\", type = \"float\", value = \"1.5\" },\n  { id = \"p1\", type = \"float\", value = \"25\" },\n  { id = \"p2\", type = \"float\", value = \"75\" },\n  { id = \"fill1\", type = \"float\", value = \"35\" },\n  { id = \"fill2\", type = \"float\", value = \"85\" },\n  { id = \"fill3\", type = \"float\", value = \"100\" },\n  { id = \"infeed\", type = \"int\", value = \"1\" },\n  { id = \"release3\", type = \"int\", value = \"0\", access = \"read-write\" },\n]\n";
        std::fs::write(dir.join("bench.toml"), text).expect("the bench file");
        let mut child = Command::new(beside("veredas-maquinar")).arg("bench.toml").current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("the bench starts");
        let out = child.stdout.take().expect("its output");
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(rest) = line.strip_prefix("opc plc: ")
                    && let Some(url) = rest.split_whitespace().next()
                {
                    let _ = tx.send(url.to_string());
                }
            }
        });
        let endpoint = rx.recv_timeout(Duration::from_secs(30)).expect("the bench's OPC UA endpoint");
        Bench { child, endpoint }
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let until = Instant::now() + Duration::from_secs(10);
        while self.child.try_wait().ok().flatten().is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The worked example written into `dir` as a project folder: the host's file (on a port the
/// system picks), the loop's project pointed at the bench (its poll at 50 ms), its binding and its
/// layout.
fn site(dir: &Path, bench: &Bench) {
    let t = blocks("binding-schema.md", "toml");
    let svg = blocks("binding-schema.md", "svg");
    std::fs::create_dir_all(dir.join("loop")).expect("a folder");
    std::fs::write(dir.join("supervisao.toml"), t[0].replace("bind = \"127.0.0.1:8902\"", "bind = \"127.0.0.1:0\"")).expect("the host's file");
    std::fs::write(dir.join("loop/project.toml"), t[1].replace("opc.tcp://127.0.0.1:4855/", &bench.endpoint).replace("poll_ms = 200", "poll_ms = 50")).expect("the project");
    std::fs::write(dir.join("loop/binding.toml"), &t[2]).expect("the binding");
    std::fs::write(dir.join("loop/layout.svg"), &svg[0]).expect("the layout");
}

const PANE: &str = "oficina/pagesPane";

/// The session's display, none of the window's: its web view (Chromium) on `offscreen` finds none.
const NO_DISPLAY: &[&str] = &["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "XDG_RUNTIME_DIR"];

fn item(name: &str) -> String {
    format!("{PANE}/{name}")
}

fn phase(shell: &Shell, expected: &str, within: Duration) {
    shell.wait_until(PANE, "phase", within, |p| p == expected, expected);
}

/// Whether the process `pid` still runs (a zombie is ended).
fn runs(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| !s.contains(") Z "))
}

fn ended(pid: u32) {
    let until = Instant::now() + Duration::from_secs(20);
    while runs(pid) {
        assert!(Instant::now() < until, "the host {pid} never ended");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Pick the supervisão file `name` in the pane's list and start the host on it.
fn start_on(shell: &Shell, name: &str) {
    let files: Vec<String> = serde_json::from_str(&shell.property(PANE, "filesJson")).expect("the files");
    let i = files.iter().position(|f| f == name).unwrap_or_else(|| panic!("{name} not in {files:?}"));
    shell.set_property(&item("filePick"), "currentIndex", &i.to_string());
    shell.wait_for(&item("filePick"), "currentText", name);
    shell.click(&item("startHost"));
}

/// Stand-ins for supervisão's host beside a copy of the window, by the name of the file each is
/// started on (the `case` arms of `cases`), every call's arguments logged; the files themselves,
/// stamped, in a project folder.
struct StandIns {
    bin: tempfile::TempDir,
    dir: tempfile::TempDir,
    _home: tempfile::TempDir,
    shell: Shell,
}

impl StandIns {
    fn new(cases: &str, files: &[(&str, &str)]) -> StandIns {
        let bin = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder of executables");
        let window = bin.path().join("veredas-oficina");
        std::fs::copy(env!("CARGO_BIN_EXE_veredas-oficina"), &window).expect("the window copied");
        let stand_in = format!("#!/bin/sh\necho \"$*\" >> {}\ncase \"$(basename \"$1\")\" in\n{cases}\nesac\n", bin.path().join("calls.log").display());
        let exe = bin.path().join("veredas-supervisao");
        std::fs::write(&exe, stand_in).expect("the stand-in");
        std::process::Command::new("chmod").arg("755").arg(&exe).status().expect("made executable");
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
        for (f, bind) in files {
            std::fs::write(dir.path().join(f), format!("format = \"veredas-supervisao\"\nversion = 1\nbind = \"{bind}\"\n")).expect("a host's file");
        }
        let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
        let home_s = home.path().display().to_string();
        let shell = Shell::start_exe(&window, &[dir.path().to_str().expect("a UTF-8 path")], &[("HOME", &home_s)], NO_DISPLAY);
        shell.invoke("oficina/area", "showPages", &[]);
        shell.wait_for(&item("hostStatus"), "text", &format!("{} supervisão file(s)", files.len()));
        StandIns { bin, dir, _home: home, shell }
    }
}

/// Open the pane's list of files and close it again, as a person looks at it.
fn open_list(shell: &Shell) {
    shell.click(&item("filePick"));
    shell.wait_for(PANE, "listOpen", "true");
    shell.key(&item("filePick"), KEY_ESCAPE, 0);
    shell.wait_for(PANE, "listOpen", "false");
}

/// Wait for the dock `name` to be open (its pane made, then shown).
fn tab_open(shell: &Shell, name: &str) {
    let until = Instant::now() + Duration::from_secs(20);
    while shell.invoke("oficina/area", "describeOpen", &[X::Str(name.into())]) != X::Bool(true) {
        assert!(Instant::now() < until, "the tab {name} never opened");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Read `expression` from the page of `session` through Oficina's hook until `ok` holds.
fn read_until(shell: &Shell, session: &str, expression: &str, within: Duration, ok: impl Fn(&str) -> bool) -> String {
    let until = Instant::now() + within;
    loop {
        let got = shell.eval(&format!("oficina/page_{session}"), expression);
        if ok(&got) {
            return got;
        }
        assert!(Instant::now() < until, "the page never showed it: last read {got}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn the_host_started_from_the_pane_serves_its_session_s_page_as_a_tab_and_stops_with_it() {
    let bench_dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a bench folder");
    let bench = Bench::start(bench_dir.path());
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
    site(dir.path(), &bench);
    beside("veredas-supervisao");
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let home_s = home.path().display().to_string();
    let shell = Shell::start_with(&[dir.path().to_str().expect("a UTF-8 path")], &[("HOME", &home_s)], NO_DISPLAY);
    shell.invoke("oficina/area", "showPages", &[]);
    // The project's supervisão files, by path: the host's file alone.
    shell.wait_for(&item("hostStatus"), "text", "1 supervisão file(s)");
    assert_eq!(shell.property(PANE, "filesJson"), r#"["supervisao.toml"]"#);
    assert!(!shell.visible(&item("stopHost")) && !shell.visible(&item("secondSession")));
    // Started: where it serves, its session by title and name, the second session said.
    shell.click(&item("startHost"));
    phase(&shell, "serving", Duration::from_secs(60));
    let status = shell.property(&item("hostStatus"), "text");
    let address = status.strip_prefix("serving on ").and_then(|s| s.strip_suffix(": 1 session(s)")).unwrap_or_else(|| panic!("{status}")).to_string();
    let port: u16 = address.strip_prefix("http://127.0.0.1:").and_then(|p| p.strip_suffix('/')).and_then(|p| p.parse().ok()).unwrap_or_else(|| panic!("{address}"));
    assert!(port > 0 && port != 8902, "the port the system chose: {address}");
    assert_eq!(shell.property(PANE, "address"), address);
    assert_eq!(shell.property(&item("session0/sessionTitle"), "text"), "The loop (loop)");
    assert_eq!(
        shell.property(&item("secondSession"), "text"),
        "Its sessions are a second session on the same plant, with a write switch of its own, unseen by the users of the project's portal instance the Session pane shows, until the host joins that instance."
    );
    let host: u32 = shell.property(PANE, "pid").parse().expect("its process");
    assert!(runs(host));
    // Its page opened as a tab: the session's path on the host's address, a top-level page.
    shell.click(&item("session0/openPage"));
    tab_open(&shell, "page_loop");
    let page = format!("{address}s/loop/");
    shell.wait_until("oficina/page_loop/web", "url", Duration::from_secs(20), |u| u == page, "the session's page");
    shell.wait_for("oficina/page_loop/web", "loading", "false");
    assert_eq!(shell.invoke("oficina/area", "dockTitle", &[X::Str("page_loop".into())]), X::Str("loop".into()), "the tab named by the session's name");
    // Where the editors open: to the right of the project, none being open.
    let rect = |name: &str| -> Vec<f64> {
        let X::Str(r) = shell.invoke("oficina/area", "paneRect", &[X::Str(name.into())]) else { panic!("a rectangle") };
        serde_json::from_str(&r).expect("four numbers")
    };
    let (project, page_rect) = (rect("project"), rect("page_loop"));
    assert!(page_rect[0] >= project[0] + project[2] && page_rect[1] < project[1] + project[3], "the page {page_rect:?} beside the project {project:?}");
    // Drawn in software on `offscreen`, the web view without the GPU.
    assert_eq!(shell.property("oficina", "drawing"), "software: the offscreen platform has no screen");
    // The headline's speed, read through Oficina's hook: what the bench holds.
    let speed = "(function () { const f = document.querySelector('.headline [data-object=\"speed\"]'); return f ? f.textContent : null; })()";
    read_until(&shell, "loop", speed, Duration::from_secs(30), |g| g.contains("1.5"));
    // A view: the same tab at the view's fragment.
    shell.click(&item("session0/view_tables"));
    shell.wait_until("oficina/page_loop/web", "url", Duration::from_secs(20), |u| u == format!("{page}#tables"), "the tables view");
    read_until(&shell, "loop", "location.hash", Duration::from_secs(10), |h| h == "\"#tables\"");
    // The page, in its own world, finds no bridge object; the hook's world is not the page's.
    assert_eq!(shell.eval_with("oficina/page_loop", "evaluateInPage", "typeof qt"), "\"undefined\"", "the served page finds no bridge");
    shell.eval("oficina/page_loop", "(window.oficinaHook = 1)");
    assert_eq!(shell.eval_with("oficina/page_loop", "evaluateInPage", "typeof window.oficinaHook"), "\"undefined\"", "the hook's world is not the page's");
    // Stopped: its standard input closed, the host ends, its page's tab closes.
    shell.click(&item("stopHost"));
    phase(&shell, "stopped", Duration::from_secs(30));
    assert_eq!(shell.property(&item("hostStatus"), "text"), "the host stopped (exit 0)");
    ended(host);
    assert_eq!(shell.invoke("oficina/area", "describeOpen", &[X::Str("page_loop".into())]), X::Bool(false));
    // Started again and its page opened again: the same tab, at the new address.
    shell.click(&item("startHost"));
    phase(&shell, "serving", Duration::from_secs(60));
    let again = shell.property(PANE, "address");
    let host: u32 = shell.property(PANE, "pid").parse().expect("its process");
    shell.click(&item("session0/openPage"));
    tab_open(&shell, "page_loop");
    shell.wait_until("oficina/page_loop/web", "url", Duration::from_secs(20), |u| u == format!("{again}s/loop/"), "the page again");
    assert_eq!(shell.invoke("oficina/area", "describeOpen", &[X::Str("page_loop".into())]), X::Bool(true));
    assert_eq!(shell.errors(), Vec::<String>::new());
    // The window closed: the host ends with it.
    shell.close_window();
    ended(host);
}

#[test]
fn a_host_already_serving_the_file_s_address_is_offered_and_left_alone() {
    let bench_dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a bench folder");
    let bench = Bench::start(bench_dir.path());
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
    site(dir.path(), &bench);
    // The file bound to a port of its own, and a host already serving it, started by the test as
    // the tester machine's service starts one (Q373).
    let port = std::net::TcpListener::bind("127.0.0.1:0").expect("a port").local_addr().expect("its address").port();
    let file = std::fs::read_to_string(dir.path().join("supervisao.toml")).expect("the host's file");
    std::fs::write(dir.path().join("supervisao.toml"), file.replace("bind = \"127.0.0.1:0\"", &format!("bind = \"127.0.0.1:{port}\""))).expect("bound");
    let mut serving = Command::new(beside("veredas-supervisao")).arg("supervisao.toml").arg("--ready").arg("json").current_dir(dir.path()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("a host serving");
    let mut line = String::new();
    BufReader::new(serving.stdout.take().expect("its output")).read_line(&mut line).expect("its ready line");
    assert!(line.contains(&format!("127.0.0.1:{port}")), "{line}");
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let home_s = home.path().display().to_string();
    let shell = Shell::start_with(&[dir.path().to_str().expect("a UTF-8 path")], &[("HOME", &home_s)], NO_DISPLAY);
    shell.invoke("oficina/area", "showPages", &[]);
    shell.wait_for(&item("hostStatus"), "text", "1 supervisão file(s)");
    // Started: the address in use, the host already serving it offered, nothing stopped.
    shell.click(&item("startHost"));
    phase(&shell, "found", Duration::from_secs(60));
    assert!(shell.property(&item("hostStatus"), "text").starts_with("the host did not start (exit "), "{}", shell.property(&item("hostStatus"), "text"));
    let address = format!("http://127.0.0.1:{port}/");
    assert_eq!(
        shell.property(&item("foundHost"), "text"),
        format!("A supervisão host already serves {address}, started outside this window: its 1 session(s) open here; it is not stopped from here, and which version of supervisao.toml it runs is not known here.")
    );
    assert_eq!(shell.property(&item("session0/sessionTitle"), "text"), "The loop (loop)");
    assert!(shell.visible(&item("secondSession")) && !shell.visible(&item("stopHost")) && shell.visible(&item("startHost")));
    // Its page opened, read as the host serves it.
    shell.click(&item("session0/openPage"));
    tab_open(&shell, "page_loop");
    shell.wait_until("oficina/page_loop/web", "url", Duration::from_secs(20), |u| u == format!("{address}s/loop/"), "its page");
    let speed = "(function () { const f = document.querySelector('.headline [data-object=\"speed\"]'); return f ? f.textContent : null; })()";
    read_until(&shell, "loop", speed, Duration::from_secs(30), |g| g.contains("1.5"));
    assert_eq!(shell.errors(), Vec::<String>::new());
    // The window closed: the host it did not start still serves.
    shell.close_window();
    std::thread::sleep(Duration::from_secs(1));
    assert!(runs(serving.id()), "the host serving before is left serving");
    drop(serving.stdin.take());
    ended(serving.id());
    let _ = serving.wait();
}

#[test]
fn a_host_that_does_not_start_a_line_of_another_version_and_a_host_ending_are_said() {
    // Stand-ins for supervisão's host beside a copy of Oficina's, each by its file's name; every
    // call's arguments logged.
    let bin = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder of executables");
    let window = bin.path().join("veredas-oficina");
    std::fs::copy(env!("CARGO_BIN_EXE_veredas-oficina"), &window).expect("the window copied");
    let log = bin.path().join("calls.log");
    let stand_in = format!(
        r#"#!/bin/sh
echo "$*" >> {log}
case "$(basename "$1")" in
  refused.toml) echo "refused.toml: the session <b>loop</b> names no binding file" >&2; exit 2 ;;
  v2.toml) echo '{{"format":"veredas-supervisao-ready","version":2,"address":"http://127.0.0.1:1/","sessions":[]}}'; cat > /dev/null; exit 0 ;;
  lost.toml) echo '{{"format":"veredas-supervisao-ready","version":1,"address":"http://0.0.0.0:1/","sessions":[{{"name":"a","title":"A <b>bold</b> hall","path":"/s/a/"}}]}}'; sleep 5; echo "the session a lost its store" >&2; exit 3 ;;
esac
"#,
        log = log.display()
    );
    let exe = bin.path().join("veredas-supervisao");
    std::fs::write(&exe, stand_in).expect("the stand-in");
    std::process::Command::new("chmod").arg("755").arg(&exe).status().expect("made executable");
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
    for f in ["refused.toml", "v2.toml", "lost.toml", "<b>hall.toml"] {
        std::fs::write(dir.path().join(f), "format = \"veredas-supervisao\"\nversion = 1\nbind = \"127.0.0.1:0\"\n").expect("a host's file");
    }
    let home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home");
    let home_s = home.path().display().to_string();
    let shell = Shell::start_exe(&window, &[dir.path().to_str().expect("a UTF-8 path")], &[("HOME", &home_s)], NO_DISPLAY);
    shell.invoke("oficina/area", "showPages", &[]);
    shell.wait_for(&item("hostStatus"), "text", "4 supervisão file(s)");
    assert_eq!(shell.property(PANE, "filesJson"), r#"["<b>hall.toml","lost.toml","refused.toml","v2.toml"]"#);
    // A file's name that is markup, drawn as its characters (entry 34).
    shell.wait_for(&item("filePick"), "currentText", "<b>hall.toml");
    assert_eq!((shell.property(&item("filePick/filePickText"), "text"), shell.property(&item("filePick/filePickText"), "textFormat")), ("<b>hall.toml".to_string(), "PlainText".to_string()));
    // A host that does not start: its reason, its exit status.
    shell.set_property(&item("filePick"), "currentIndex", "2");
    shell.wait_for(&item("filePick"), "currentText", "refused.toml");
    shell.click(&item("startHost"));
    shell.wait_until(&item("hostStatus"), "text", Duration::from_secs(30), |t| t.starts_with("the host did not start"), "its refusal");
    assert_eq!(shell.property(PANE, "phase"), "failed");
    assert_eq!(shell.property(&item("hostStatus"), "text"), "the host did not start (exit 2): refused.toml: the session <b>loop</b> names no binding file");
    // The list opened again to pick another file: the reason stays said.
    open_list(&shell);
    assert_eq!(shell.property(&item("hostStatus"), "text"), "the host did not start (exit 2): refused.toml: the session <b>loop</b> names no binding file");
    assert_eq!(shell.property(&item("hostStatus"), "textFormat"), "PlainText", "its words drawn as their characters");
    // A ready line of another version: refused, the host stopped.
    shell.set_property(&item("filePick"), "currentIndex", "3");
    shell.wait_for(&item("filePick"), "currentText", "v2.toml");
    shell.click(&item("startHost"));
    shell.wait_until(&item("hostStatus"), "text", Duration::from_secs(30), |t| t.starts_with("the host's ready line"), "its line refused");
    assert_eq!(shell.property(PANE, "phase"), "failed");
    assert_eq!(
        shell.property(&item("hostStatus"), "text"),
        "the host's ready line is not read: `veredas-supervisao-ready` version 2 is not `veredas-supervisao-ready` version 1: this Oficina reads that one alone; the host stopped (exit 0)"
    );
    assert!(!shell.visible(&item("session0")), "no session shown");
    // A host that serves, then ends by itself: its reason, its exit status, its sessions gone.
    shell.set_property(&item("filePick"), "currentIndex", "1");
    shell.wait_for(&item("filePick"), "currentText", "lost.toml");
    shell.click(&item("startHost"));
    phase(&shell, "serving", Duration::from_secs(30));
    // Its title, markup, drawn as its characters; its address, bound unspecified, reached at the
    // loopback.
    assert_eq!(shell.property(&item("session0/sessionTitle"), "text"), "A <b>bold</b> hall (a)");
    assert_eq!(shell.property(&item("session0/sessionTitle"), "textFormat"), "PlainText");
    assert_eq!(shell.property(&item("hostStatus"), "text"), "serving on http://0.0.0.0:1/: 1 session(s)");
    assert_eq!(shell.invoke(PANE, "pageAddress", &[X::Str("a".into()), X::Str("tables".into())]), X::Str("http://127.0.0.1:1/s/a/#tables".into()));
    assert_eq!(shell.invoke(PANE, "pageAddress", &[X::Str("a".into()), X::Str("nothing".into())]), X::Str(String::new()), "a view no page serves");
    // Its page opened: closed with the host when it ends by itself.
    shell.click(&item("session0/openPage"));
    tab_open(&shell, "page_a");
    phase(&shell, "ended", Duration::from_secs(30));
    assert_eq!(shell.property(&item("hostStatus"), "text"), "the host ended (exit 3): the session a lost its store");
    assert_eq!(shell.invoke("oficina/area", "describeOpen", &[X::Str("page_a".into())]), X::Bool(false), "its page's tab closed with it");
    open_list(&shell);
    assert_eq!(shell.property(&item("hostStatus"), "text"), "the host ended (exit 3): the session a lost its store");
    assert_eq!(shell.property(PANE, "sessionsJson"), "[]");
    // Each started on the file's path with the flag.
    let calls = std::fs::read_to_string(&log).expect("the stand-in's calls");
    let want: Vec<String> = ["refused.toml", "v2.toml", "lost.toml"].iter().map(|f| format!("{} --ready json", dir.path().join(f).display())).collect();
    assert_eq!(calls.lines().collect::<Vec<_>>(), want);
}

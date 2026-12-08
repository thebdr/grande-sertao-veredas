//! The platform (C-252): on Linux the window runs on X11 unless the person names a platform
//! (docs/questions.md Q372, ruled 2026-12-08, "X11 itself, Wayland later").
//!
//! Driven with no display. The test is both the X server of `DISPLAY` (a socket in the abstract
//! namespace, where an X client looks first, so no file is made) and the Wayland compositor of
//! `WAYLAND_DISPLAY` (a socket in a runtime folder of its own), on a Wayland session as a KDE
//! desktop declares one, where Qt 6.12 left alone tries Wayland first. Neither answers: each takes
//! the connection, reads what the window sends first and closes, so a window on either stops
//! there. Who was reached, and in which protocol, says which platform the window took.
#![cfg(target_os = "linux")]

mod common;

use std::io::{ErrorKind, Read};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::Shell;

/// A connection one of the fakes took, and the first bytes the window sent on it.
#[derive(Debug)]
enum Reached {
    X11(Vec<u8>),
    Wayland(Vec<u8>),
}

impl Reached {
    /// An X client's first message: the byte order (`l` or `B`), then the protocol's major version,
    /// 11, in that order.
    fn is_x11_setup(&self) -> bool {
        match self {
            Reached::X11(b) if b.len() >= 4 => match b[0] {
                b'l' => u16::from_le_bytes([b[2], b[3]]) == 11,
                b'B' => u16::from_be_bytes([b[2], b[3]]) == 11,
                _ => false,
            },
            _ => false,
        }
    }

    /// A Wayland client's first message: addressed to object 1, the display, in the host's order.
    fn is_wayland_request(&self) -> bool {
        matches!(self, Reached::Wayland(b) if b.len() >= 8 && u32::from_ne_bytes([b[0], b[1], b[2], b[3]]) == 1)
    }
}

/// The fake X server and the fake Wayland compositor, listening.
struct Displays {
    x: UnixListener,
    display: String,
    wayland: UnixListener,
    runtime: tempfile::TempDir,
}

impl Displays {
    fn new() -> Displays {
        // A display number nobody holds here: its abstract name bound (one taken refuses).
        let mut n = 6000 + std::process::id() % 20000;
        let x = loop {
            let name = SocketAddr::from_abstract_name(format!("/tmp/.X11-unix/X{n}")).expect("an abstract name");
            match UnixListener::bind_addr(&name) {
                Ok(l) => break l,
                Err(_) => n += 1,
            }
        };
        // A socket's path is at most 107 bytes: the system's temporary folder, mode 0700 as a
        // runtime folder must be.
        let runtime = tempfile::tempdir().expect("a runtime folder");
        let wayland = UnixListener::bind(runtime.path().join("wl-oficina")).expect("the compositor's socket");
        x.set_nonblocking(true).expect("non-blocking");
        wayland.set_nonblocking(true).expect("non-blocking");
        Displays { x, display: format!(":{n}"), wayland, runtime }
    }

    /// The environment of a Wayland session (KDE's, so Qt's GNOME exception is out of the way)
    /// whose X server and compositor are these.
    fn env(&self) -> Vec<(&'static str, String)> {
        vec![
            ("DISPLAY", self.display.clone()),
            ("WAYLAND_DISPLAY", "wl-oficina".into()),
            ("XDG_RUNTIME_DIR", self.runtime.path().display().to_string()),
            ("XDG_SESSION_TYPE", "wayland".into()),
            ("XDG_CURRENT_DESKTOP", "KDE".into()),
        ]
    }

    /// Every connection waiting on either socket, taken: its first bytes read, then closed.
    fn take(&self, into: &mut Vec<Reached>) {
        fn first_bytes(s: UnixStream) -> Vec<u8> {
            s.set_nonblocking(false).expect("blocking");
            s.set_read_timeout(Some(Duration::from_secs(2))).expect("a timeout");
            let mut buf = Vec::new();
            let _ = s.take(12).read_to_end(&mut buf);
            buf
        }
        loop {
            match self.x.accept() {
                Ok((s, _)) => into.push(Reached::X11(first_bytes(s))),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) => panic!("the X socket: {e}"),
            }
        }
        loop {
            match self.wayland.accept() {
                Ok((s, _)) => into.push(Reached::Wayland(first_bytes(s))),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) => panic!("the Wayland socket: {e}"),
            }
        }
    }
}

/// The window started with `args` and `QT_QPA_PLATFORM` as given (`None`: unset) on a Wayland
/// session whose displays are the fakes; whom it reached until it ended (it stops when the one it
/// reached closes), and what it printed.
fn reach(args: &[&str], platform: Option<&str>) -> (Vec<Reached>, String) {
    let displays = Displays::new();
    let log = tempfile::NamedTempFile::new_in(env!("CARGO_TARGET_TMPDIR")).expect("a log");
    let out = log.reopen().expect("the log");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_veredas-oficina"));
    cmd.args(args)
        .envs(displays.env())
        .env_remove("QT_QPA_PLATFORM")
        .env_remove("WAYLAND_SOCKET")
        .env_remove("OFICINA_SPIX_PORT")
        .stdin(Stdio::null())
        .stdout(out.try_clone().expect("the log"))
        .stderr(out);
    if let Some(p) = platform {
        cmd.env("QT_QPA_PLATFORM", p);
    }
    let mut child = cmd.spawn().expect("the window starts");
    let mut reached = Vec::new();
    let until = Instant::now() + Duration::from_secs(30);
    while child.try_wait().expect("its state").is_none() && Instant::now() < until {
        displays.take(&mut reached);
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = child.kill();
    let _ = child.wait();
    displays.take(&mut reached);
    (reached, std::fs::read_to_string(log.path()).unwrap_or_default())
}

fn reached_x11_alone(args: &[&str], platform: Option<&str>) {
    let (reached, log) = reach(args, platform);
    assert!(
        !reached.is_empty() && reached.iter().all(Reached::is_x11_setup),
        "args {args:?}, QT_QPA_PLATFORM {platform:?}: X11 alone, reached {reached:?}\nthe window's log:\n{log}"
    );
}

fn reached_wayland_alone(args: &[&str], platform: Option<&str>) {
    let (reached, log) = reach(args, platform);
    assert!(
        !reached.is_empty() && reached.iter().all(Reached::is_wayland_request),
        "args {args:?}, QT_QPA_PLATFORM {platform:?}: Wayland alone, reached {reached:?}\nthe window's log:\n{log}"
    );
}

#[test]
fn with_no_platform_named_the_window_takes_x11_on_a_wayland_session() {
    // Nothing named: the variable unset, or empty (which Qt reads as unset), or a `-platform` with
    // no name after it (which Qt reads as nothing).
    reached_x11_alone(&[], None);
    reached_x11_alone(&[], Some(""));
    reached_x11_alone(&["-platform"], None);
}

#[test]
fn a_platform_the_person_names_is_kept() {
    // Wayland named, by the variable or on the command line in either spelling Qt reads.
    reached_wayland_alone(&[], Some("wayland"));
    reached_wayland_alone(&["-platform", "wayland"], None);
    reached_wayland_alone(&["--platform", "wayland"], None);
    // The command line above the variable, as Qt reads them.
    reached_wayland_alone(&["-platform", "wayland"], Some("xcb"));
    reached_x11_alone(&["-platform", "xcb"], Some("wayland"));
}

#[test]
fn a_named_platform_with_no_display_reaches_none_and_the_folder_still_opens() {
    let folder = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
    std::fs::write(folder.path().join("a.txt"), "a").expect("a file");
    let path = folder.path().display().to_string();
    for (args, unset, platform) in [
        (vec![path.as_str()], vec![], Some("offscreen")),
        (vec!["-platform", "offscreen", path.as_str()], vec!["QT_QPA_PLATFORM"], None),
        (vec!["--platform", "offscreen", path.as_str()], vec!["QT_QPA_PLATFORM"], None),
    ] {
        let displays = Displays::new();
        let mut env: Vec<(&str, String)> = displays.env();
        if let Some(p) = platform {
            env.push(("QT_QPA_PLATFORM", p.to_string()));
        }
        let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let shell = Shell::start_with(&args, &env, &unset);
        // Qt took its own option away: the folder is the first argument the tree reads.
        shell.wait_for_rows(&["a.txt"]);
        let mut reached = Vec::new();
        displays.take(&mut reached);
        assert!(reached.is_empty(), "args {args:?}: no display reached, reached {reached:?}");
        assert_eq!(shell.property("oficina", "title"), "Oficina");
    }
}

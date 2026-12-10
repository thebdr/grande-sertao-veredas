//! The platform (C-252): on Linux the window runs on X11 unless the person names a platform
//! (docs/questions.md Q372, ruled 2026-12-08, "X11 itself, Wayland later"); on Windows it takes
//! Qt's own, `windows`, untouched.
//!
//! Driven with no display on Linux. The test is both the X server of `DISPLAY` (a socket in the
//! abstract namespace, where an X client looks first, so no file is made) and every Wayland
//! compositor the window could find: the one `WAYLAND_DISPLAY` names or, with it unset, the default
//! `wayland-0`, in a runtime folder of its own, and the socket `WAYLAND_SOCKET` hands over. Neither
//! answers: each takes the connection, reads what the window sends first and closes, so a window on
//! either stops there. Who was reached, and in which protocol, says which platform the window took.
//! Qt 6.12 left alone tries Wayland when `WAYLAND_DISPLAY` is set or the session says `wayland`, so
//! the cases with no platform named run in each such environment.

mod common;

use common::Shell;

/// Where the platform is put in the window's start: inside the one block compiled for Linux alone,
/// so no other system's window is given one. Every line of code (its comments set aside) that
/// names a platform (`platform"`, the platform's variable, `xcb`) or sets a variable of the
/// process (`qputenv`, `putenv`, `setenv`) lies inside that block, but the one line setting the web
/// view's Chromium flags for every system (C-256). A reading of the source, against accidents; the
/// window on Windows is started below, in the guest.
#[test]
fn the_platform_is_named_for_linux_alone() {
    let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("cpp/shell.cpp")).expect("the window's start");
    let lines: Vec<&str> = source.lines().map(|l| l.split("//").next().unwrap_or("").trim()).collect();
    let opened: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| **l == "#if defined(Q_OS_LINUX)").map(|(i, _)| i).collect();
    assert_eq!(opened.len(), 1, "one block for Linux: {opened:?}");
    // Its end: the `#endif` that closes it, blocks opened inside it counted.
    let start = opened[0];
    let mut depth = 0;
    let mut end = None;
    for (i, l) in lines.iter().enumerate().skip(start) {
        if l.starts_with("#if") {
            depth += 1;
        } else if l.starts_with("#endif") {
            depth -= 1;
            if depth == 0 {
                end = Some(i);
                break;
            }
        } else if depth == 1 && (l.starts_with("#else") || l.starts_with("#elif")) {
            panic!("the Linux block has another branch at line {}: {l}", i + 1);
        }
    }
    let end = end.expect("the Linux block closed");
    let words = ["platform\"", "QT_QPA_PLATFORM", "xcb", "qputenv", "putenv", "setenv"];
    // The one variable set for every system: the web view's Chromium flags, drawing in software
    // (C-256), written whole on its line so nothing else rides on it.
    let chromium = "qputenv(\"QTWEBENGINE_CHROMIUM_FLAGS\", flags.trimmed());";
    assert_eq!(lines.iter().filter(|l| l.contains("QTWEBENGINE_CHROMIUM_FLAGS")).filter(|l| l.contains("putenv") || l.contains("setenv")).count(), 1, "Chromium's flags set once");
    for (i, l) in lines.iter().enumerate() {
        if *l == chromium {
            continue;
        }
        if words.iter().any(|w| l.contains(w)) {
            assert!(i > start && i < end, "line {} names a platform or sets a variable outside the Linux block: {l}", i + 1);
        }
    }
    assert!(lines[start..end].iter().any(|l| l.contains("\"-platform\"") && l.contains("\"xcb\"")), "X11 named inside it");
}

/// On Windows the window comes up on Qt's own platform when none is named, and on the one a person
/// names (run in the `win11` guest).
#[cfg(windows)]
#[test]
fn on_windows_the_window_takes_qt_s_own_platform() {
    let shell = Shell::start_with(&[], &[], &["QT_QPA_PLATFORM"]);
    assert_eq!(shell.property("oficina", "title"), "Oficina");
    assert_eq!(shell.property("oficina", "platform"), "windows");
    drop(shell);
    let shell = Shell::start_with(&["-platform", "offscreen"], &[], &["QT_QPA_PLATFORM"]);
    assert_eq!(shell.property("oficina", "title"), "Oficina");
    assert_eq!(shell.property("oficina", "platform"), "offscreen");
}

#[cfg(target_os = "linux")]
mod linux {
    use std::io::{ErrorKind, Read};
    use std::os::fd::AsRawFd;
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use super::Shell;

    /// A connection one of the fakes took, and the first bytes the window sent on it.
    #[derive(Debug)]
    enum Reached {
        X11(Vec<u8>),
        Wayland(Vec<u8>),
    }

    impl Reached {
        /// An X client's first message: the byte order (`l` or `B`), then the protocol's major
        /// version, 11, in that order.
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

        /// A Wayland client's first message: addressed to object 1, the display, in the host's
        /// order.
        fn is_wayland_request(&self) -> bool {
            matches!(self, Reached::Wayland(b) if b.len() >= 8 && u32::from_ne_bytes([b[0], b[1], b[2], b[3]]) == 1)
        }
    }

    /// Whether the session names an X server.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum X {
        /// `DISPLAY` names the fake one.
        Named,
        /// `DISPLAY` unset: a Wayland desktop with no X server beside it.
        Unset,
        /// `DISPLAY` set and empty.
        Empty,
    }

    /// The session the window starts in: what it says of itself, and how a compositor is named.
    #[derive(Clone, Copy, Debug)]
    struct Session {
        /// Its X server.
        x: X,
        /// `XDG_SESSION_TYPE`, unset when `None`.
        kind: Option<&'static str>,
        /// `XDG_CURRENT_DESKTOP`, unset when `None`.
        desktop: Option<&'static str>,
        /// The compositor named by `WAYLAND_DISPLAY`; unset, it listens as the default `wayland-0`.
        named: bool,
        /// `WAYLAND_DISPLAY` the absolute path of the compositor's socket, in a folder of its own
        /// (libwayland takes such a name as it is, runtime folder or none).
        absolute: bool,
        /// `XDG_RUNTIME_DIR` set (to a folder of the test's; with an absolute name, one that does not
        /// hold the socket).
        runtime: bool,
        /// A connected socket handed over by `WAYLAND_SOCKET` as well.
        handed: bool,
    }

    /// A KDE Wayland session, `WAYLAND_DISPLAY` naming its compositor: where the cases that name a
    /// platform run.
    const KDE: Session = Session { x: X::Named, kind: Some("wayland"), desktop: Some("KDE"), named: true, absolute: false, runtime: true, handed: false };

    /// Every environment in which Qt 6.12 left alone tries a compositor: a Wayland session (KDE's,
    /// GNOME's) with `WAYLAND_DISPLAY` set or unset, `WAYLAND_DISPLAY` set with the session a
    /// terminal's, an X11 one or unsaid, a socket handed over by `WAYLAND_SOCKET`, and
    /// `WAYLAND_DISPLAY` an absolute path with no runtime folder, with one that does not hold it,
    /// and with no session type.
    const SESSIONS: [Session; 10] = [
        KDE,
        Session { desktop: Some("GNOME"), ..KDE },
        Session { named: false, ..KDE },
        Session { kind: Some("tty"), desktop: Some("sway"), ..KDE },
        Session { kind: Some("x11"), desktop: None, ..KDE },
        Session { kind: None, desktop: None, ..KDE },
        Session { named: false, handed: true, ..KDE },
        Session { absolute: true, runtime: false, ..KDE },
        Session { absolute: true, ..KDE },
        Session { kind: None, desktop: None, absolute: true, runtime: false, ..KDE },
    ];

    /// Wayland desktops with no X server named: `DISPLAY` unset or empty, the compositor named by
    /// `WAYLAND_DISPLAY` or listening as the default.
    const NO_X: [Session; 4] = [
        Session { x: X::Unset, ..KDE },
        Session { x: X::Empty, ..KDE },
        Session { x: X::Unset, named: false, ..KDE },
        Session { x: X::Unset, absolute: true, runtime: false, ..KDE },
    ];

    /// The fake X server and the fake Wayland compositors, listening.
    struct Displays {
        x: UnixListener,
        display: String,
        wayland: UnixListener,
        runtime: tempfile::TempDir,
        /// The folder of its own an absolutely named compositor's socket sits in.
        apart: tempfile::TempDir,
        session: Session,
        /// The test's end of the socket handed over by `WAYLAND_SOCKET`, and the window's.
        handed: Option<(UnixStream, UnixStream)>,
    }

    impl Displays {
        fn new(session: Session) -> Displays {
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
            let apart = tempfile::tempdir().expect("a folder apart");
            let socket = match (session.absolute, session.named) {
                (true, _) => apart.path().join("wl-oficina"),
                (false, true) => runtime.path().join("wl-oficina"),
                (false, false) => runtime.path().join("wayland-0"),
            };
            let wayland = UnixListener::bind(socket).expect("the compositor's socket");
            x.set_nonblocking(true).expect("non-blocking");
            wayland.set_nonblocking(true).expect("non-blocking");
            let handed = session.handed.then(|| {
                let (ours, theirs) = UnixStream::pair().expect("a socket pair");
                ours.set_nonblocking(true).expect("non-blocking");
                (ours, theirs)
            });
            Displays { x, display: format!(":{n}"), wayland, runtime, apart, session, handed }
        }

        /// The session's environment, its X server and compositor these.
        fn env(&self) -> Vec<(&'static str, String)> {
            let mut env = Vec::new();
            if self.session.runtime {
                env.push(("XDG_RUNTIME_DIR", self.runtime.path().display().to_string()));
            }
            match self.session.x {
                X::Named => env.push(("DISPLAY", self.display.clone())),
                X::Empty => env.push(("DISPLAY", String::new())),
                X::Unset => {}
            }
            if self.session.absolute {
                env.push(("WAYLAND_DISPLAY", self.apart.path().join("wl-oficina").display().to_string()));
            } else if self.session.named {
                env.push(("WAYLAND_DISPLAY", "wl-oficina".into()));
            }
            if let Some(kind) = self.session.kind {
                env.push(("XDG_SESSION_TYPE", kind.into()));
            }
            if let Some(desktop) = self.session.desktop {
                env.push(("XDG_CURRENT_DESKTOP", desktop.into()));
            }
            if let Some((_, theirs)) = &self.handed {
                env.push(("WAYLAND_SOCKET", theirs.as_raw_fd().to_string()));
            }
            env
        }

        /// What this test's own environment holds that would name another display, taken away.
        const UNSET: [&'static str; 9] = ["DISPLAY", "XDG_RUNTIME_DIR", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "XDG_SESSION_TYPE", "XDG_CURRENT_DESKTOP", "XDG_SESSION_DESKTOP", "DESKTOP_SESSION", "OFICINA_SPIX_PORT"];

        /// Every connection waiting on any of the fakes, taken: its first bytes read, then closed.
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
            if let Some((ours, _)) = &self.handed {
                let mut buf = [0u8; 12];
                if let Ok(n) = (&*ours).read(&mut buf)
                    && n > 0
                {
                    into.push(Reached::Wayland(buf[..n].to_vec()));
                    // Closed, as the other fakes close: the window stops there.
                    let _ = ours.shutdown(std::net::Shutdown::Both);
                }
            }
        }
    }

    /// What a start of the window came to: whom it reached, what it printed, and whether it had
    /// ended by itself when the test stopped looking.
    struct Run {
        reached: Vec<Reached>,
        log: String,
        ended: bool,
    }

    /// The window started with `args` and `QT_QPA_PLATFORM` as given (`None`: unset) in `session`;
    /// whom it reached until it ended (it stops when the one it reached closes), and what it
    /// printed.
    fn reach_in(session: Session, args: &[&str], platform: Option<&str>) -> (Vec<Reached>, String) {
        let run = reach_for(session, args, platform, Duration::from_secs(30));
        assert!(run.ended, "{session:?}, args {args:?}, QT_QPA_PLATFORM {platform:?}: the window still up after 30 s, reached {:?}\nthe window's log:\n{}", run.reached, run.log);
        (run.reached, run.log)
    }

    /// The same, watched for `within` at most, then stopped.
    fn reach_for(session: Session, args: &[&str], platform: Option<&str>, within: Duration) -> Run {
        let displays = Displays::new(session);
        let log = tempfile::NamedTempFile::new_in(env!("CARGO_TARGET_TMPDIR")).expect("a log");
        let out = log.reopen().expect("the log");
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_veredas-oficina"));
        cmd.args(args).env_remove("QT_QPA_PLATFORM");
        for k in Displays::UNSET {
            cmd.env_remove(k);
        }
        cmd.envs(displays.env()).stdin(Stdio::null()).stdout(out.try_clone().expect("the log")).stderr(out);
        if let Some(p) = platform {
            cmd.env("QT_QPA_PLATFORM", p);
        }
        if let Some((_, theirs)) = &displays.handed {
            // The window's end of the pair, kept open across the start (the standard library makes
            // every descriptor close on exec).
            let fd = theirs.as_raw_fd();
            // SAFETY: between fork and exec only `fcntl`, which is async-signal-safe, is called.
            unsafe {
                cmd.pre_exec(move || {
                    if libc::fcntl(fd, libc::F_SETFD, 0) == -1 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
        }
        let mut child = cmd.spawn().expect("the window starts");
        let mut reached = Vec::new();
        let until = Instant::now() + within;
        while child.try_wait().expect("its state").is_none() && Instant::now() < until {
            displays.take(&mut reached);
            std::thread::sleep(Duration::from_millis(10));
        }
        let ended = child.try_wait().expect("its state").is_some();
        let _ = child.kill();
        let _ = child.wait();
        displays.take(&mut reached);
        Run { reached, log: std::fs::read_to_string(log.path()).unwrap_or_default(), ended }
    }

    /// X11 alone, and nothing after it: the window ended once its X server closed (`reach_in`
    /// fails one still up), so no other platform took over.
    fn reached_x11_alone(session: Session, args: &[&str], platform: Option<&str>) {
        let (reached, log) = reach_in(session, args, platform);
        assert!(
            !reached.is_empty() && reached.iter().all(Reached::is_x11_setup),
            "{session:?}, args {args:?}, QT_QPA_PLATFORM {platform:?}: X11 alone, reached {reached:?}\nthe window's log:\n{log}"
        );
    }

    /// With no X server named, the window still takes X11: it reaches nothing, and stops on Qt's
    /// own word that X11's plugin did not load, never having tried Wayland's.
    fn reached_none_and_x11_failed(session: Session) {
        let (reached, log) = reach_in(session, &[], None);
        assert!(reached.is_empty(), "{session:?}: nothing reached, reached {reached:?}\nthe window's log:\n{log}");
        assert!(log.contains("Could not load the Qt platform plugin \"xcb\""), "{session:?}: X11 tried\nthe window's log:\n{log}");
        // Qt's Wayland plugin speaks only when tried (`qt.qpa.wayland`); the list of the plugins
        // available names it either way.
        let tried = log.lines().any(|l| l.starts_with("qt.qpa.wayland") || l.contains("platform plugin \"wayland"));
        assert!(!tried, "{session:?}: Wayland never tried\nthe window's log:\n{log}");
    }

    fn reached_wayland_alone(args: &[&str], platform: Option<&str>) {
        let (reached, log) = reach_in(KDE, args, platform);
        assert!(
            !reached.is_empty() && reached.iter().all(Reached::is_wayland_request),
            "args {args:?}, QT_QPA_PLATFORM {platform:?}: Wayland alone, reached {reached:?}\nthe window's log:\n{log}"
        );
    }

    #[test]
    fn with_no_platform_named_the_window_takes_x11_in_every_session_that_offers_wayland() {
        // Nothing named, in every session where Qt left alone would try a compositor.
        for session in SESSIONS {
            reached_x11_alone(session, &[], None);
        }
        // And with no X server named at all: X11 still, so the window stops; Wayland is the
        // person's to name.
        for session in NO_X {
            reached_none_and_x11_failed(session);
        }
        // Nothing named either: the variable empty (Qt reads it as unset), a `-platform` with no
        // name after it (Qt reads nothing), a project folder, and other options of Qt's whose
        // names begin as the platform's does, each with its value, before a folder.
        let folder = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
        let plugins = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a plugin folder");
        let (folder, plugins) = (folder.path().display().to_string(), plugins.path().display().to_string());
        reached_x11_alone(KDE, &[], Some(""));
        reached_x11_alone(KDE, &["-platform"], None);
        reached_x11_alone(KDE, &[&folder], None);
        reached_x11_alone(KDE, &["-platformtheme", "gtk3", &folder], None);
        reached_x11_alone(KDE, &["-platformpluginpath", &plugins, &folder], None);
        reached_x11_alone(KDE, &["-qwindowgeometry", "100x100", &folder], None);
        // The platform's option with `=`, a spelling Qt does not read: nothing named.
        reached_x11_alone(KDE, &["--platform=xcb"], None);
        reached_x11_alone(KDE, &["-platform=wayland"], None);
    }

    #[test]
    fn a_platform_the_person_names_is_kept() {
        // Wayland named, by the variable or on the command line in either spelling Qt reads, after
        // other options and after the folder too.
        reached_wayland_alone(&[], Some("wayland"));
        reached_wayland_alone(&["-platform", "wayland"], None);
        reached_wayland_alone(&["--platform", "wayland"], None);
        reached_wayland_alone(&["-platformtheme", "gtk3", "-platform", "wayland"], None);
        reached_wayland_alone(&["some-folder", "-platform", "wayland"], None);
        // The command line above the variable, as Qt reads them.
        reached_wayland_alone(&["-platform", "wayland"], Some("xcb"));
        reached_x11_alone(KDE, &["-platform", "xcb"], Some("wayland"));
        // Any name the variable holds is the person's, as Qt reads it: its case aside, another of
        // Wayland's plugins, and Qt's own list, Wayland first (the X server after, once the
        // compositor closed).
        reached_wayland_alone(&[], Some("Wayland"));
        reached_wayland_alone(&[], Some("wayland-egl"));
        // The list in its order: the compositor first (Qt waits on it until it closes), then the
        // X server; by the variable and on the command line alike.
        for (args, platform) in [(&[][..], Some("wayland;xcb")), (&["-platform", "wayland;xcb"][..], None)] {
            let (reached, log) = reach_in(KDE, args, platform);
            let in_order = reached.first().is_some_and(Reached::is_wayland_request) && reached.len() >= 2 && reached.iter().skip(1).all(Reached::is_x11_setup);
            assert!(in_order, "args {args:?}, QT_QPA_PLATFORM {platform:?}: the compositor first, then the X server, reached {reached:?}\nthe window's log:\n{log}");
        }
        // And one that needs no display: nothing reached, the window up.
        let run = reach_for(KDE, &[], Some("minimal"), Duration::from_secs(4));
        assert!(run.reached.is_empty() && !run.ended, "minimal: nothing reached and the window up, reached {:?}, ended {}\nthe window's log:\n{}", run.reached, run.ended, run.log);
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
            let displays = Displays::new(KDE);
            let mut env: Vec<(&str, String)> = displays.env();
            if let Some(p) = platform {
                env.push(("QT_QPA_PLATFORM", p.to_string()));
            }
            let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
            // What would name another display taken away too; the driver's port is the shell's own.
            let mut unset = unset;
            for k in Displays::UNSET {
                if k != "OFICINA_SPIX_PORT" && !env.iter().any(|(e, _)| *e == k) {
                    unset.push(k);
                }
            }
            let shell = Shell::start_with(&args, &env, &unset);
            // Qt took its own option away: the folder is the first argument the tree reads.
            shell.wait_for_rows(&["a.txt"]);
            let mut reached = Vec::new();
            displays.take(&mut reached);
            assert!(reached.is_empty(), "args {args:?}: no display reached, reached {reached:?}");
            assert_eq!(shell.property("oficina", "title"), "Oficina");
            assert_eq!(shell.property("oficina", "platform"), "offscreen");
        }
    }
}

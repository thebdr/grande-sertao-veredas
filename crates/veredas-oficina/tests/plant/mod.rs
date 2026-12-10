//! A plant for the window's tests of a test run (C-257) and of its record drawn (C-259): the real
//! executables built beside Oficina's (comissionador's, portal's, the bench's), a bench serving an
//! OPC UA server, a project reading it and the tests the two clauses run, in a scratch folder.
//!
//! The executables must be built in the same build folder as Oficina's: `cargo build -p
//! veredas-comissionador -p veredas-portal -p veredas-maquinar --bins` (under the engine lock):
//! a test says so if one is not.
#![allow(dead_code)]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::common::Shell;

pub fn beside(name: &str) -> PathBuf {
    let exe = Path::new(env!("CARGO_BIN_EXE_veredas-oficina")).with_file_name(name);
    assert!(exe.is_file(), "{name} is not built beside Oficina's ({}): cargo build -p veredas-comissionador -p veredas-portal -p veredas-maquinar --bins", exe.display());
    exe
}

/// The bench: the OPC UA server `plc` (`speed` set to 2.0 100 ms after `run` is written 1, a level
/// at 0.9), run as its executable runs it; stopped when dropped (its standard input closed).
pub struct Bench {
    child: Child,
    pub endpoint: String,
}

impl Bench {
    pub fn start(dir: &Path) -> Bench {
        let text = "format = \"veredas-bench\"\nversion = 1\nseed = 3\n\n[[opc]]\nname = \"plc\"\nport = 0\ntags = [\n  { id = \"speed\", type = \"float\", value = \"1.5\" },\n  { id = \"run\", type = \"int\", value = \"0\", access = \"read-write\" },\n  { id = \"level\", type = \"float\", value = \"0.9\" },\n]\nreactions = [ { on_write = \"run\", equals = \"1\", tag = \"speed\", then = [ { after_ms = 100, set = \"2.0\" } ] } ]\n";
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

pub fn project(endpoint: &str) -> String {
    format!(
        "format = \"veredas-project\"\nversion = 1\nname = \"the press hall\"\n\n[session]\nwrites_armed = false\n\n[[opc]]\nsource_id = \"plc\"\nendpoint_url = \"{endpoint}\"\npoll_ms = 50\nrules = [ {{ name = \"plc_main\", tags = [\n  {{ node_id = \"ns=2;s=speed\", series = \"speed\", type = \"float\" }},\n  {{ node_id = \"ns=2;s=run\", series = \"run\", type = \"int\", writable = true }},\n  {{ node_id = \"ns=2;s=level\", series = \"level\", type = \"float\" }},\n] }} ]\n"
    )
}

pub const HEAD: &str = "format = \"veredas-test\"\nversion = 1\n\n";

pub fn test_of(id: &str, body: &str) -> String {
    format!("{HEAD}test \"{id}\" {{\n  id {id}\n{body}}}\n")
}

pub const WRITES: &str = "  step w write plc_main.run := 1\n  step c check plc_main.level < 5\n  step r report plc_main.level\n";

pub struct Plant {
    pub dir: tempfile::TempDir,
    pub home: tempfile::TempDir,
    _bench: Bench,
}

impl Plant {
    pub fn new() -> Plant {
        beside("veredas-comissionador");
        beside("veredas-portal");
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a project folder");
        let bench = Bench::start(dir.path());
        std::fs::write(dir.path().join("project.toml"), project(&bench.endpoint)).expect("the project");
        std::fs::write(dir.path().join("w.test"), test_of("W", WRITES)).expect("the writing test");
        std::fs::write(dir.path().join("bad.test"), test_of("B", "  step x check plc_main.level <\n")).expect("a test with a problem");
        std::fs::write(dir.path().join("none.test"), test_of("N", "  sign tester, witness\n  step r report plc_main.level\n")).expect("a test writing nothing, naming its signers");
        std::fs::write(dir.path().join("gone.test"), test_of("G", "  step w write plc_main.nothere := 1\n")).expect("a test writing a tag the session lacks");
        std::fs::write(dir.path().join("long.test"), test_of("L", "  step hold wait plc_main.level > 5 timeout 60s\n")).expect("a test that waits");
        // Listed by path from the project's folder; an unstamped `.test`, a run's kept copy and a
        // hidden folder's not.
        std::fs::create_dir_all(dir.path().join("sub")).expect("a folder");
        std::fs::write(dir.path().join("sub/deep.test"), test_of("D", "  step r report plc_main.level\n")).expect("a test in a folder");
        std::fs::write(dir.path().join("plain.test"), "test \"x\" {\n}\n").expect("an unstamped .test");
        for kept in ["runs/X/0001", ".hidden"] {
            std::fs::create_dir_all(dir.path().join(kept)).expect("a folder");
            std::fs::write(dir.path().join(kept).join("test.test"), test_of("X", "  step r report plc_main.level\n")).expect("a stamped test not listed");
        }
        Plant { dir, home: tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a home"), _bench: bench }
    }

    /// The project's instance joined by another user named `name` (supervisão's host, say), held
    /// until dropped.
    pub fn other(&self, name: &str) -> Other {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().expect("a runtime");
        let mut opts = veredas_portal::shared::OpenOptions::new(name);
        opts.dir = Some(self.home.path().join(".local/state/veredas/portal"));
        let joined = rt.block_on(veredas_portal::shared::open(&self.dir.path().join("project.toml"), &beside("veredas-portal"), &opts)).expect("the other user joins");
        Other { joined: Some(joined), rt }
    }

    pub fn start(&self) -> Shell {
        self.start_with(&[])
    }

    /// The window on the project, its home the plant's, `envs` set besides.
    pub fn start_with(&self, envs: &[(&str, &str)]) -> Shell {
        let home = self.home.path().display().to_string();
        let mut all = vec![("HOME", home.as_str())];
        all.extend_from_slice(envs);
        let shell = Shell::start(&[self.dir.path().to_str().expect("a UTF-8 path")], &all);
        shell.invoke("oficina/area", "showRuns", &[]);
        shell
    }
}

/// Another member of the project's instance, its membership held on a runtime of its own.
pub struct Other {
    joined: Option<veredas_portal::shared::Joined>,
    rt: tokio::runtime::Runtime,
}

impl Other {
    /// Hold the instance's switch armed, as a member may.
    pub fn arm(&self) {
        let j = self.joined.as_ref().expect("joined");
        assert!(self.rt.block_on(j.client.arm(j.membership.id(), true)).expect("armed").armed);
    }

    pub fn pid(&self) -> u32 {
        self.joined.as_ref().expect("joined").instance.pid
    }
}

impl Drop for Other {
    fn drop(&mut self) {
        let joined = self.joined.take();
        self.rt.block_on(async move { drop(joined) });
    }
}

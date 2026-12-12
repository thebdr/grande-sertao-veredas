//! The shared instance (contract C-099): one portal process per project on a host, started by the
//! first user to open the project, found and joined by the others through its rendezvous, its
//! switch armed by its members' holds, stopped when its last member has left. Through the real
//! executable, against the bench's plant.

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::plant::*;
use serde_json::json;
use veredas_core::opc::Variant;
use veredas_maquinar::bench::Bench;
use veredas_portal::instance::{self, InstanceConfig, InstanceError, Stopped};
use veredas_portal::peer::{PeerClient, PeerError, SqlQuery};
use veredas_portal::shared::{self, Joined, OpenOptions, Place, Rendezvous, SharedError};

const EXE: &str = env!("CARGO_BIN_EXE_veredas-portal");

fn exe() -> &'static Path {
    Path::new(EXE)
}

/// A project over a log beside it (and the bench's OPC server, its word writable, when given),
/// written to `project.toml`.
fn project(dir: &Path, bench: Option<&Bench>, armed: bool) -> PathBuf {
    project_with(dir, bench, armed, "")
}

/// The same, with lines of its own in `[session]` (a store on the drive).
fn project_with(dir: &Path, bench: Option<&Bench>, armed: bool, session: &str) -> PathBuf {
    let mut text = format!(
        "format = \"veredas-project\"\nversion = 1\nname = \"the shared hall\"\n\n[session]\nwrites_armed = {armed}\n{session}\n\
         [[log]]\nid = \"log\"\nfile = \"plant.log\"\ntimestamp = {{ pattern = \"^(?P<ts>\\\\d{{4}}-\\\\d{{2}}-\\\\d{{2}} \\\\d{{2}}:\\\\d{{2}}:\\\\d{{2}})\", formats = [\"%Y-%m-%d %H:%M:%S\"] }}\n\n\
         [[rule]]\nname = \"readings\"\npattern = \"temp=(?P<temp>[0-9.]+) item=(?P<item>\\\\w+) state=(?P<state>\\\\w+)\"\ntypes = {{ temp = \"float\" }}\nkey = \"item\"\n"
    );
    if let Some(bench) = bench {
        let url = &bench.server("plc").unwrap().endpoint_url;
        let word = node(bench, "word");
        text.push_str(&format!(
            "\n[[opc]]\nsource_id = \"plc\"\nendpoint_url = \"{url}\"\npoll_ms = 50\nrules = [ {{ name = \"plc_main\", tags = [ {{ node_id = \"{word}\", series = \"word\", type = \"int\" }}, {{ node_id = \"{word}\", series = \"word_cmd\", type = \"int\", writable = true }} ] }} ]\n"
        ));
        // The machine's channel, its files written beside the project by `plant`.
        text.push_str(&format!(
            "\n[[channel]]\nsource_id = \"sorter\"\nrole = \"connect\"\nhost = \"127.0.0.1\"\nport = {}\nchannel = \"channel.toml\"\ncatalog = \"catalog.toml\"\n",
            machine_port(bench)
        ));
    }
    std::fs::write(dir.join("plant.log"), "").unwrap();
    let path = dir.join("project.toml");
    std::fs::write(&path, text).unwrap();
    path
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
}

fn options(name: &str, dir: &Path) -> OpenOptions {
    let mut o = OpenOptions::new(name);
    o.dir = Some(dir.to_path_buf());
    o
}

/// The process is there: running, or ended and not waited for (a zombie of its starter's).
fn alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

fn place(instances: &Path, project: &Path) -> Place {
    Place::new(instances, &std::fs::canonicalize(project).unwrap())
}

fn count(rt: &tokio::runtime::Runtime, j: &Joined, table: &str) -> i64 {
    rt.block_on(j.client.sql(&SqlQuery { sql: &format!("SELECT count(*) FROM {table}"), ..SqlQuery::default() }))
        .ok()
        .and_then(|r| r.rows.first().and_then(|row| row[0].as_i64()))
        .unwrap_or(-1)
}

/// The instance's process ends and is waited for, its rendezvous gone with it.
fn ended(pid: u32, rendezvous: &Path, within: Duration) -> bool {
    wait(within, || !alive(pid) && !rendezvous.exists())
}

#[test]
fn users_of_a_project_share_one_instance_which_stops_when_the_last_leaves() {
    let dir = tempfile::tempdir().unwrap();
    let instances = dir.path().join("instances");
    let project = project(dir.path(), None, false);
    // The clause's numbers, literally.
    assert_eq!((shared::FIRST_MEMBER_WAIT, shared::LAST_LEAVE_GRACE, shared::HEARTBEAT), (Duration::from_secs(30), Duration::from_secs(5), Duration::from_secs(1)));
    // A folder of instances someone else made open to all: made the user's alone.
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(&instances).unwrap();
    std::fs::set_permissions(&instances, std::fs::Permissions::from_mode(0o755)).unwrap();
    // The project reached by another path: through a link to its folder, with a `.` in it.
    std::os::unix::fs::symlink(dir.path(), dir.path().join("alias")).unwrap();
    let elsewhere = dir.path().join("alias").join(".").join("project.toml");
    let rt = rt();

    let opened_at = veredas_portal::now_unix_ms();
    let a = rt.block_on(shared::open(&project, exe(), &options("supervisão", &instances))).unwrap();
    let joined_at = veredas_portal::now_unix_ms();
    let b = rt.block_on(shared::open(&elsewhere, exe(), &options("comissionador", &instances))).unwrap();
    // One instance: the first started it, the second found it by the project's own path.
    assert!(a.started_here && !b.started_here);
    assert_eq!((a.instance.pid, a.client.peer_addr()), (b.instance.pid, b.client.peer_addr()));
    let pid = a.instance.pid;
    assert_ne!(pid, std::process::id());
    // Its own process group, away from the terminal of the user that started it.
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let pgrp: u32 = stat.rsplit_once(") ").unwrap().1.split_whitespace().nth(2).unwrap().parse().unwrap();
    assert_eq!(pgrp, pid);

    // The rendezvous: the user's folder alone, its file 0600, the format and every field.
    let place = place(&instances, &project);
    assert_eq!(std::fs::metadata(&instances).unwrap().permissions().mode() & 0o777, 0o700);
    assert_eq!(std::fs::metadata(place.rendezvous_file()).unwrap().permissions().mode() & 0o777, 0o600);
    let text = std::fs::read_to_string(place.rendezvous_file()).unwrap();
    assert!(text.starts_with("format = \"veredas-portal-instance\"\nversion = 1\n"), "{text}");
    let r: Rendezvous = shared::read_rendezvous(&place.rendezvous_file()).unwrap().unwrap();
    let canonical = std::fs::canonicalize(&project).unwrap();
    let (_, loaded, digest) = shared::read_project(&project).unwrap();
    assert_eq!((r.pid, r.project_file.clone(), r.digest.clone(), r.portal_version.as_str()), (pid, canonical.clone(), digest.clone(), shared::PORTAL_VERSION));
    assert_eq!(digest, shared::project_digest(&canonical, &loaded).unwrap());
    assert_eq!(r.address, a.client.peer_addr());
    assert!(r.address.starts_with("127.0.0.1:"));
    assert!(r.token.len() == 64 && r.token.bytes().all(|c| c.is_ascii_hexdigit()), "{}", r.token);
    assert_eq!(place.id.len(), 32);
    assert!(r.started_ms >= opened_at && r.started_ms <= joined_at, "{} not in {opened_at}..{joined_at}", r.started_ms);

    // The instance lists both, by name; its interface answers its token alone.
    let listed = rt.block_on(a.client.instance()).unwrap();
    assert_eq!(listed.members.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), vec!["supervisão", "comissionador"]);
    assert_eq!((listed.project_file, listed.digest, listed.stopping, listed.started_ms), (canonical.clone(), digest.clone(), false, r.started_ms));
    let stranger = PeerClient::new(r.address.clone());
    assert!(matches!(rt.block_on(stranger.snapshot()), Err(PeerError::Status { code: 401, .. })));

    // One session: what one member reads, the other reads.
    write_lines(&dir.path().join("plant.log"), 0..40);
    assert!(wait(Duration::from_secs(15), || count(&rt, &a, "readings") == 40), "{}", count(&rt, &a, "readings"));
    assert_eq!(count(&rt, &b, "readings"), 40);
    let snap = rt.block_on(b.client.snapshot()).unwrap();
    assert_eq!(snap.session_name, "the shared hall");
    assert!(wait(Duration::from_secs(5), || rt.block_on(b.client.snapshot()).unwrap().as_served["health"]["log"]["count"] == json!(40)));

    // The first leaves: the other stays, the instance runs on.
    drop(a);
    assert!(wait(Duration::from_secs(5), || rt.block_on(b.client.instance()).is_ok_and(|i| i.members.len() == 1)));
    assert!(alive(pid) && b.membership.is_held());
    // The last leaves, and one comes back within the grace: the instance runs on for it, past the
    // grace.
    let watcher = PeerClient::new(r.address.clone()).with_token(r.token.clone());
    drop(b);
    assert!(wait(Duration::from_secs(5), || rt.block_on(watcher.instance()).is_ok_and(|i| i.members.is_empty())));
    let back = rt.block_on(shared::open(&project, exe(), &options("supervisão again", &instances))).unwrap();
    assert_eq!((back.instance.pid, back.started_here), (pid, false));
    std::thread::sleep(Duration::from_secs(7));
    assert!(alive(pid) && back.membership.is_held(), "the instance ran on past its grace for the member who came back");
    // The last leaves for good: after its grace the instance stops, in order, watched a few
    // milliseconds apart: its rendezvous gone before its server stops answering; its lock let go
    // only once its session has stopped (its log says so, and the process holds the plant's log
    // open no more); the lock free 5 s to 8 s after the last member left; the process waited for.
    let left = Instant::now();
    drop(back);
    let lock = std::fs::OpenOptions::new().read(true).write(true).open(place.lock_file()).unwrap();
    let plant_log = std::fs::canonicalize(dir.path().join("plant.log")).unwrap();
    let reads_the_log = |pid: u32| std::fs::read_dir(format!("/proc/{pid}/fd")).is_ok_and(|d| d.flatten().any(|e| std::fs::read_link(e.path()).is_ok_and(|t| t == plant_log)));
    assert!(reads_the_log(pid), "the session reads the plant's log while it runs");
    let address: std::net::SocketAddr = r.address.parse().unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut answering = true;
    let freed = loop {
        assert!(Instant::now() < deadline, "the lock still held 15 s after the last member left");
        if answering && std::net::TcpStream::connect_timeout(&address, Duration::from_millis(100)).is_err() {
            answering = false;
            assert!(!place.rendezvous_file().exists(), "the server stopped answering before the rendezvous was removed");
        }
        if lock.try_lock().is_ok() {
            break left.elapsed();
        }
        std::thread::sleep(Duration::from_millis(3));
    };
    assert!(!reads_the_log(pid), "the lock was free while the session still read the plant's log");
    let log = std::fs::read_to_string(place.log_file()).unwrap();
    assert!(log.contains("stopped: LastLeft"), "the lock was free before the session stopped: {log}");
    assert!(freed >= Duration::from_secs(5) && freed < Duration::from_secs(8), "{freed:?}");
    lock.unlock().unwrap();
    drop(lock);
    assert!(ended(pid, &place.rendezvous_file(), Duration::from_secs(5)), "the instance stopped after its last member left");
    let log = std::fs::read_to_string(place.log_file()).unwrap();
    assert!(log.contains("stopped: LastLeft"), "{log}");
    assert!(!log.contains(&r.token), "the token is in no log");

    // The next user starts the next instance and leaves it at once: a member that joined and
    // left before the instance looked still ends its first wait, and it goes a grace later.
    let c = rt.block_on(shared::open(&project, exe(), &options("oficina", &instances))).unwrap();
    assert!(c.started_here && c.instance.pid != pid);
    let next = c.instance.pid;
    drop(c);
    assert!(ended(next, &place.rendezvous_file(), Duration::from_secs(12)), "the next instance still ran 12 s after its one member left");
}

#[test]
fn members_hold_the_one_switch_armed_and_a_member_that_leaves_releases_its_hold() {
    let dir = tempfile::tempdir().unwrap();
    let instances = dir.path().join("instances");
    let bench = plant(dir.path());
    let plc = bench.server("plc").unwrap();
    let word = node(&bench, "word");
    let project = project(dir.path(), Some(&bench), false);
    let rt = rt();
    let a = rt.block_on(shared::open(&project, exe(), &options("run 1", &instances))).unwrap();
    let b = rt.block_on(shared::open(&project, exe(), &options("run 2", &instances))).unwrap();
    assert!(wait(Duration::from_secs(15), || count(&rt, &a, "plc_main") >= 1 && count(&rt, &a, "announce") >= 1));
    let armed = |j: &Joined| rt.block_on(j.client.snapshot()).unwrap().writes_armed;
    let write = |j: &Joined, v: &str| rt.block_on(j.client.tag_write("plc", &word, v));
    let stop = |j: &Joined| rt.block_on(j.client.send("sorter", None, "command", &stop_command()));
    // The instance's own routes answer its token alone: without it no state, no membership and no
    // hold, the switch as it was.
    let r = shared::read_rendezvous(&place(&instances, &project).rendezvous_file()).unwrap().unwrap();
    let stranger = PeerClient::new(r.address.clone());
    assert!(matches!(rt.block_on(stranger.instance()), Err(PeerError::Status { code: 401, .. })));
    assert!(matches!(rt.block_on(stranger.join_as("stranger")), Err(PeerError::Status { code: 401, .. })));
    assert!(matches!(rt.block_on(stranger.arm(a.membership.id(), true)), Err(PeerError::Status { code: 401, .. })));
    assert!(!armed(&a));
    assert_eq!(rt.block_on(a.client.instance()).unwrap().members.len(), 2);

    // Off, as the project says: a member's write and send are refused by the one switch.
    assert!(!armed(&a) && !armed(&b));
    assert!(matches!(write(&b, "9"), Err(PeerError::Status { code: 403, text }) if text == "writes are turned off for this project"));
    assert!(matches!(stop(&b), Err(PeerError::Status { code: 403, .. })));
    assert_eq!(plc.get("word"), Some(Variant::Int32(5)));
    assert_eq!(machine_status(&bench).stats.commands, 0);
    // A's hold arms it for every member, the answer saying it was off.
    let held = rt.block_on(a.client.arm(a.membership.id(), true)).unwrap();
    assert_eq!((held.armed, held.was_armed, held.held_by), (true, false, vec!["run 1".to_string()]));
    assert!(armed(&b));
    assert!(write(&b, "9").unwrap().good);
    assert!(wait(Duration::from_secs(3), || plc.get("word") == Some(Variant::Int32(9))));
    stop(&b).unwrap();
    assert!(wait(Duration::from_secs(5), || machine_status(&bench).registers["running"] == 0));
    // B finds it armed (Q320 2 (a)), and A's release leaves it so: B holds.
    let held = rt.block_on(b.client.arm(b.membership.id(), true)).unwrap();
    assert_eq!((held.armed, held.was_armed, held.held_by), (true, true, vec!["run 1".to_string(), "run 2".to_string()]));
    let released = rt.block_on(a.client.arm(a.membership.id(), false)).unwrap();
    assert_eq!((released.armed, released.was_armed, released.held_by), (true, true, vec!["run 2".to_string()]));
    assert!(write(&a, "7").unwrap().good);
    assert!(wait(Duration::from_secs(3), || plc.get("word") == Some(Variant::Int32(7))));
    // A hold names a member: one that never joined, or left, is none.
    assert!(matches!(rt.block_on(a.client.arm("m99", true)), Err(PeerError::Status { code: 404, text }) if text == "no member `m99` here: it left, or never joined"));
    // B goes without releasing (its connection closed, as its process's end closes it): its hold
    // goes with it, the switch off for A.
    let instance_pid = b.instance.pid;
    drop(b);
    assert!(wait(Duration::from_secs(5), || !armed(&a)), "the switch off once its holder left");
    assert!(matches!(write(&a, "1"), Err(PeerError::Status { code: 403, .. })));
    assert_eq!(plc.get("word"), Some(Variant::Int32(7)));
    assert_eq!(rt.block_on(a.client.instance()).unwrap().members.len(), 1);
    drop(a);
    assert!(ended(instance_pid, &place(&instances, &project).rendezvous_file(), Duration::from_secs(12)));
}

#[test]
fn a_project_armed_by_its_file_stays_armed_under_the_holds() {
    let dir = tempfile::tempdir().unwrap();
    let instances = dir.path().join("instances");
    let project = project(dir.path(), None, true);
    let rt = rt();
    let a = rt.block_on(shared::open(&project, exe(), &options("run", &instances))).unwrap();
    let i = rt.block_on(a.client.instance()).unwrap();
    assert!(i.base_armed && i.writes_armed);
    let held = rt.block_on(a.client.arm(a.membership.id(), true)).unwrap();
    assert_eq!((held.armed, held.was_armed), (true, true));
    let released = rt.block_on(a.client.arm(a.membership.id(), false)).unwrap();
    assert_eq!((released.armed, released.held_by.len()), (true, 0));
    let pid = a.instance.pid;
    drop(a);
    assert!(ended(pid, &place(&instances, &project).rendezvous_file(), Duration::from_secs(12)));
}

#[test]
fn an_edited_project_is_joined_only_by_choice_and_the_digest_covers_what_it_references() {
    let dir = tempfile::tempdir().unwrap();
    let instances = dir.path().join("instances");
    let project = project(dir.path(), None, false);
    let rt = rt();
    let a = rt.block_on(shared::open(&project, exe(), &options("supervisão", &instances))).unwrap();
    let running = a.instance.digest.clone();
    let text = std::fs::read_to_string(&project).unwrap();
    std::fs::write(&project, format!("{text}\n# edited\n")).unwrap();
    let (_, _, edited) = shared::read_project(&project).unwrap();
    assert_ne!(edited, running);
    match rt.block_on(shared::open(&project, exe(), &options("oficina", &instances))) {
        Err(SharedError::Edited { theirs, ours, .. }) => assert_eq!((theirs, ours), (running.clone(), edited.clone())),
        other => panic!("refused as edited, not {other:?}"),
    }
    let mut choice = options("oficina", &instances);
    choice.join_edited = true;
    let b = rt.block_on(shared::open(&project, exe(), &choice)).unwrap();
    assert_eq!((b.instance.pid, b.started_here, b.instance.digest.clone()), (a.instance.pid, false, running));
    let pid = a.instance.pid;
    drop((a, b));
    assert!(ended(pid, &place(&instances, &project).rendezvous_file(), Duration::from_secs(12)));

    // A channel's file and catalog are in the digest: an edit to either is an edit to the project.
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("channel.toml"), channel_text()).unwrap();
    std::fs::write(other.path().join("catalog.toml"), catalog_text()).unwrap();
    let with_channel = other.path().join("project.toml");
    std::fs::write(
        &with_channel,
        "format = \"veredas-project\"\nversion = 1\nname = \"c\"\n\n[[channel]]\nsource_id = \"sorter\"\nrole = \"connect\"\nhost = \"127.0.0.1\"\nport = 5020\nchannel = \"channel.toml\"\ncatalog = \"catalog.toml\"\n",
    )
    .unwrap();
    let (_, loaded, before) = shared::read_project(&with_channel).unwrap();
    assert_eq!(loaded.referenced_files(), [other.path().join("channel.toml"), other.path().join("catalog.toml")].map(|p| std::fs::canonicalize(p).unwrap()));
    std::fs::write(other.path().join("catalog.toml"), format!("{}\n# edited\n", catalog_text())).unwrap();
    let (_, _, after_catalog) = shared::read_project(&with_channel).unwrap();
    std::fs::write(other.path().join("channel.toml"), format!("{}\n# edited\n", channel_text())).unwrap();
    let (_, _, after_channel) = shared::read_project(&with_channel).unwrap();
    assert!(before != after_catalog && after_catalog != after_channel && before != after_channel);
}

#[test]
fn a_stale_rendezvous_is_replaced_and_two_users_opening_at_once_join_one_instance() {
    let dir = tempfile::tempdir().unwrap();
    let instances = dir.path().join("instances");
    // A store of each run's own: an instance that started a session leaves a file of its own.
    let project = project_with(dir.path(), None, false, "store = { dir = \"sessions\" }\n");
    let sessions = dir.path().join("sessions");
    let stores = || std::fs::read_dir(&sessions).map(|d| d.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "duckdb")).count()).unwrap_or(0);
    let canonical = std::fs::canonicalize(&project).unwrap();
    let place = place(&instances, &project);
    shared::ensure_dir(&instances).unwrap();
    // A rendezvous an instance left as it died: its port answers nobody.
    let dead = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let (_, _, digest) = shared::read_project(&project).unwrap();
    let stale = Rendezvous {
        format: shared::FORMAT.into(),
        format_version: shared::VERSION,
        pid: 999_999,
        address: dead.to_string(),
        token: "00".repeat(32),
        project_file: canonical.clone(),
        digest,
        portal_version: shared::PORTAL_VERSION.into(),
        started_ms: 0,
    };
    shared::write_rendezvous(&place, &stale).unwrap();

    let rt = rt();
    let (one, two) = (options("one", &instances), options("two", &instances));
    let (a, b) = rt.block_on(async { tokio::join!(shared::open(&project, exe(), &one), shared::open(&project, exe(), &two)) });
    let (a, b) = (a.unwrap(), b.unwrap());
    assert_eq!(a.instance.pid, b.instance.pid);
    assert!(a.started_here ^ b.started_here, "exactly one of the two started the one that serves");
    let now = shared::read_rendezvous(&place.rendezvous_file()).unwrap().unwrap();
    assert_eq!(now.pid, a.instance.pid);
    assert_ne!(now.token, stale.token);
    // The other one started found the lock held and went, having started no session.
    let log = std::fs::read_to_string(place.log_file()).unwrap();
    assert!(log.contains("another instance serves") && !log.contains("did not start"), "{log}");
    assert_eq!(stores(), 1, "one session's store");
    // A second instance by hand finds it held too, at once, and starts nothing.
    let started = Instant::now();
    let out = std::process::Command::new(EXE).arg("--instance").arg(&project).arg("--instances").arg(&instances).output().unwrap();
    assert_eq!(out.status.code(), Some(shared::EXIT_HELD));
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(String::from_utf8_lossy(&out.stderr).trim(), format!("another instance serves {}", canonical.display()));
    assert_eq!(stores(), 1, "the second instance started no session");
    let pid = a.instance.pid;
    drop((a, b));
    assert!(ended(pid, &place.rendezvous_file(), Duration::from_secs(12)));
}

#[test]
fn what_cannot_be_joined_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let instances = dir.path().join("instances");
    let project = project(dir.path(), None, false);
    let canonical = std::fs::canonicalize(&project).unwrap();
    let place = place(&instances, &project);
    shared::ensure_dir(&instances).unwrap();
    let rt = rt();

    // A rendezvous of another format, or of another version: refused, never guessed.
    std::fs::write(place.rendezvous_file(), "format = \"veredas-other\"\nversion = 1\n").unwrap();
    match rt.block_on(shared::open(&project, exe(), &options("x", &instances))) {
        Err(e @ SharedError::Rendezvous { version: 1, .. }) => assert!(e.to_string().ends_with("`veredas-other` version 1 is not `veredas-portal-instance` version 1: a portal of another release wrote it"), "{e}"),
        other => panic!("{other:?}"),
    }
    std::fs::write(place.rendezvous_file(), "format = \"veredas-portal-instance\"\nversion = 2\n").unwrap();
    match rt.block_on(shared::open(&project, exe(), &options("x", &instances))) {
        Err(e @ SharedError::Rendezvous { version: 2, .. }) => assert!(e.to_string().contains("version 2 is not `veredas-portal-instance` version 1"), "{e}"),
        other => panic!("{other:?}"),
    }
    // An instance of another release, its answer of another shape: refused by its release, with
    // both named.
    let fake = rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let fake_addr = fake.local_addr().unwrap();
    let body = json!({ "portal_version": "9.9.9", "process": 1, "project": canonical }).to_string();
    rt.spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        loop {
            let Ok((mut s, _)) = fake.accept().await else { return };
            let mut head = [0u8; 4096];
            let _ = s.read(&mut head).await;
            let answer = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len());
            let _ = s.write_all(answer.as_bytes()).await;
        }
    });
    let (_, _, digest) = shared::read_project(&project).unwrap();
    let r = Rendezvous { format: shared::FORMAT.into(), format_version: 1, pid: 1, address: fake_addr.to_string(), token: "ab".repeat(32), project_file: canonical.clone(), digest, portal_version: "9.9.9".into(), started_ms: 0 };
    shared::write_rendezvous(&place, &r).unwrap();
    match rt.block_on(shared::open(&project, exe(), &options("x", &instances))) {
        Err(SharedError::Release { theirs, ours, .. }) => assert_eq!((theirs.as_str(), ours.as_str()), ("9.9.9", shared::PORTAL_VERSION)),
        other => panic!("{other:?}"),
    }
    std::fs::remove_file(place.rendezvous_file()).unwrap();
    // A project the file reader takes and the session cannot start (its secret's key not set):
    // the instance's start fails, said with its status and its log's reason.
    let keyless = dir.path().join("keyless.toml");
    std::fs::write(
        &keyless,
        "format = \"veredas-project\"\nversion = 1\nname = \"k\"\n\n[secrets]\nkey_env = \"VEREDAS_C099_NO_SUCH_KEY\"\n\n[[opc]]\nsource_id = \"plc\"\nendpoint_url = \"opc.tcp://127.0.0.1:1/\"\nuser = \"u\"\nsecret = \"plc\"\nrules = [ { name = \"m\", tags = [ { node_id = \"ns=2;s=x\", series = \"x\", type = \"int\" } ] } ]\n",
    )
    .unwrap();
    let mut quick = options("x", &instances);
    quick.wait = Duration::from_secs(10);
    match rt.block_on(shared::open(&keyless, exe(), &quick)) {
        Err(SharedError::Failed { status, log, .. }) => {
            assert_eq!(status, "exit status: 2");
            assert!(log.contains("the session did not start"), "{log}");
        }
        other => panic!("{other:?}"),
    }
    let missing = dir.path().join("missing.toml");
    assert!(matches!(rt.block_on(shared::open(&missing, exe(), &quick)), Err(SharedError::Io { what: "find the project", .. })));
    let not_a_project = dir.path().join("not.toml");
    std::fs::write(&not_a_project, "format = \"veredas-project\"\nversion = 1\nname = \"n\"\n").unwrap();
    assert!(matches!(rt.block_on(shared::open(&not_a_project, exe(), &quick)), Err(SharedError::Project { .. })));
    // An executable that is no portal: the start fails with its status.
    let mut never = options("x", &instances);
    never.wait = Duration::from_secs(5);
    match rt.block_on(shared::open(&project, Path::new("/bin/false"), &never)) {
        Err(SharedError::Failed { status, .. }) => assert!(status.contains('1'), "{status}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_instance_stops_with_no_member_on_its_signal_and_ends_its_memberships() {
    let dir = tempfile::tempdir().unwrap();
    let instances = dir.path().join("instances");
    let project = project(dir.path(), None, false);
    let place = place(&instances, &project);

    // No member within its first wait: it stops, its rendezvous gone, its lock free for the next.
    let mut cfg = InstanceConfig::new(instances.clone());
    cfg.first_member = Duration::from_millis(500);
    let started = Instant::now();
    let why = instance::run(&project, &cfg, std::future::pending::<()>()).unwrap();
    assert_eq!(why, Stopped::NoMember);
    assert!(started.elapsed() >= Duration::from_millis(500) && started.elapsed() < Duration::from_secs(10));
    assert!(!place.rendezvous_file().exists());
    assert_eq!(instance::run(&project, &cfg, std::future::pending::<()>()).unwrap(), Stopped::NoMember);
    // Held by another (here, in this process), a second finds it so.
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let held = {
        let (project, cfg) = (project.clone(), InstanceConfig::new(instances.clone()));
        std::thread::spawn(move || instance::run(&project, &cfg, async move { let _ = rx.await; }))
    };
    assert!(wait(Duration::from_secs(10), || place.rendezvous_file().exists()));
    assert!(matches!(instance::run(&project, &cfg, std::future::pending::<()>()), Err(InstanceError::Held(_))));
    let _ = tx.send(());
    assert_eq!(held.join().unwrap().unwrap(), Stopped::Asked);
    assert!(!place.rendezvous_file().exists());

    // SIGTERM stops the executable's instance; its members see the end of their membership.
    let rt = rt();
    let a = rt.block_on(shared::open(&project, exe(), &options("run", &instances))).unwrap();
    let pid = a.instance.pid;
    assert!(std::process::Command::new("kill").arg("-TERM").arg(pid.to_string()).status().unwrap().success());
    let seen = rt.block_on(async { tokio::time::timeout(Duration::from_secs(10), a.membership.ended()).await });
    assert!(seen.is_ok() && !a.membership.is_held());
    assert!(ended(pid, &place.rendezvous_file(), Duration::from_secs(10)));
    assert!(std::fs::read_to_string(place.log_file()).unwrap().contains("stopped: Asked"));
}

#[test]
fn the_executable_keeps_its_rendezvous_in_the_home_s_folder_and_waits_30_s_for_a_first_member() {
    let dir = tempfile::tempdir().unwrap();
    let project = project(dir.path(), None, false);
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let (runtime, state) = (dir.path().join("runtime"), dir.path().join("state"));
    let started = Instant::now();
    // No `--instances`: the home's folder, whatever the environment says of a runtime or a state
    // folder.
    let out = dir.path().join("instance.out");
    let mut child = Killed(
        std::process::Command::new(EXE)
            .arg("--instance")
            .arg(&project)
            .env("HOME", &home)
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("XDG_STATE_HOME", &state)
            .stdout(std::fs::File::create(&out).unwrap())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap(),
    );
    let place = Place::new(&home.join(".local/state/veredas/portal"), &std::fs::canonicalize(&project).unwrap());
    assert!(wait(Duration::from_secs(10), || place.rendezvous_file().exists()), "the rendezvous in the home's folder");
    assert!(!runtime.exists() && !state.exists());
    // No member: it stops after 30 s, not sooner, not much later.
    assert!(wait(Duration::from_secs(45), || matches!(child.0.try_wait(), Ok(Some(_)))), "the instance with no member still ran 45 s after its start");
    let took = started.elapsed();
    assert!(child.0.try_wait().unwrap().unwrap().success());
    assert!(took >= Duration::from_secs(30) && took < Duration::from_secs(40), "{took:?}");
    assert!(std::fs::read_to_string(&out).unwrap().contains("stopped: NoMember"));
    assert!(!place.rendezvous_file().exists());
}

#[test]
fn the_rendezvous_is_never_read_half_written() {
    let dir = tempfile::tempdir().unwrap();
    let instances = dir.path().join("instances");
    shared::ensure_dir(&instances).unwrap();
    let place = Place::new(&instances, Path::new("/nowhere/project.toml"));
    let r = Rendezvous {
        format: shared::FORMAT.into(),
        format_version: shared::VERSION,
        pid: 4242,
        address: "127.0.0.1:1".into(),
        token: "ab".repeat(32),
        project_file: PathBuf::from("/nowhere/project.toml"),
        digest: "cd".repeat(32),
        portal_version: shared::PORTAL_VERSION.into(),
        started_ms: 1,
    };
    shared::write_rendezvous(&place, &r).unwrap();
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer = {
        let (place, r, done) = (place.clone(), r.clone(), std::sync::Arc::clone(&done));
        std::thread::spawn(move || {
            for i in 0..1000 {
                // Its length changes from one write to the next.
                let r = Rendezvous { token: "ab".repeat(32 - i % 2), ..r.clone() };
                shared::write_rendezvous(&place, &r).unwrap();
            }
            done.store(true, std::sync::atomic::Ordering::SeqCst);
        })
    };
    let (mut reads, mut torn) = (0usize, 0usize);
    while !done.load(std::sync::atomic::Ordering::SeqCst) {
        reads += 1;
        if !matches!(shared::read_rendezvous(&place.rendezvous_file()), Ok(Some(x)) if x.pid == 4242 && x.digest == r.digest) {
            torn += 1;
        }
    }
    writer.join().unwrap();
    assert!(reads > 0);
    assert_eq!(torn, 0, "{torn} of {reads} reads found no whole rendezvous");
}

/// A user's side in a process of its own, for the test below: when the test names a project, it
/// opens it with no folder named, writes `<pid> <started here>` to the file the test names once it
/// joined, and holds its membership until the test's leave file appears (a minute at most). Run by
/// the suite with no project named, it does nothing. It speaks through files, never its output,
/// which the test harness captures.
#[test]
fn a_user_opening_with_no_folder_named() {
    let Ok(project) = std::env::var("VEREDAS_C099_USER_PROJECT") else { return };
    let says = PathBuf::from(std::env::var("VEREDAS_C099_USER_SAYS").unwrap());
    let leave = PathBuf::from(std::env::var("VEREDAS_C099_USER_LEAVES").unwrap());
    let rt = rt();
    let joined = rt.block_on(shared::open(Path::new(&project), exe(), &OpenOptions::new("a user"))).unwrap();
    std::fs::write(&says, format!("{} {}", joined.instance.pid, joined.started_here)).unwrap();
    assert!(wait(Duration::from_secs(60), || leave.exists()), "the test never said to leave");
    drop(joined);
}

/// A child process killed when the test ends, a failed assertion included: no user outlives its test.
struct Killed(std::process::Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn users_opening_with_no_folder_named_meet_in_the_home_s_folder_whatever_their_environment() {
    let dir = tempfile::tempdir().unwrap();
    let project = project(dir.path(), None, false);
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let leave = dir.path().join("leave");
    // Two users of the one home, each told of a runtime folder of its own, and of a state folder.
    let user = |runtime: &str| {
        let says = dir.path().join(format!("{runtime}.joined"));
        let child = Killed(
            std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "a_user_opening_with_no_folder_named", "--test-threads", "1"])
                .env("VEREDAS_C099_USER_PROJECT", &project)
                .env("VEREDAS_C099_USER_SAYS", &says)
                .env("VEREDAS_C099_USER_LEAVES", &leave)
                .env("HOME", &home)
                .env("XDG_RUNTIME_DIR", dir.path().join(runtime))
                .env("XDG_STATE_HOME", dir.path().join("state"))
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap(),
        );
        assert!(wait(Duration::from_secs(40), || std::fs::read_to_string(&says).is_ok_and(|t| t.contains(' '))), "the user of {runtime} never said it joined");
        let text = std::fs::read_to_string(&says).unwrap();
        let (pid, started) = text.split_once(' ').unwrap();
        (child, pid.parse::<u32>().unwrap(), started == "true")
    };
    let (mut one, pid, one_started) = user("run-1");
    let (mut two, pid_two, two_started) = user("run-2");
    assert_eq!(pid, pid_two, "one instance for both");
    assert!(one_started && !two_started);
    let place = Place::new(&home.join(".local/state/veredas/portal"), &std::fs::canonicalize(&project).unwrap());
    let r = shared::read_rendezvous(&place.rendezvous_file()).unwrap().unwrap();
    assert_eq!(r.pid, pid);
    assert!(!dir.path().join("run-1").exists() && !dir.path().join("run-2").exists() && !dir.path().join("state").exists());
    // Told to leave, both leave and end; the instance stops after its grace.
    std::fs::write(&leave, "").unwrap();
    for (name, user) in [("one", &mut one), ("two", &mut two)] {
        assert!(wait(Duration::from_secs(30), || matches!(user.0.try_wait(), Ok(Some(_)))), "user {name} did not end");
        assert!(user.0.try_wait().unwrap().unwrap().success(), "user {name} failed");
    }
    assert!(wait(Duration::from_secs(15), || !alive(pid) && !place.rendezvous_file().exists()), "the instance did not stop once both users left");
}

/// A join refused as edited never reaches the instance: refused on the joiner's side by the digest,
/// it makes no member and counts for nothing, so a user waiting for an edited project's instance to
/// end, its open retried, restarts no grace (Oficina's wait, 2026-12-12).
#[test]
fn a_join_refused_as_edited_restarts_no_grace() {
    let dir = tempfile::tempdir().unwrap();
    let instances = dir.path().join("instances");
    let project = project(dir.path(), None, false);
    // The member's runtime kept for its life: its membership is a task of it.
    let member_rt = rt();
    let other = member_rt.block_on(shared::open(&project, exe(), &options("comissionador", &instances))).unwrap();
    let pid = other.instance.pid;
    let text = std::fs::read_to_string(&project).unwrap();
    std::fs::write(&project, format!("{text}\n# edited\n")).unwrap();
    // A waiter retrying every 300 ms, each open refused as edited, until told to stop.
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let refused = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let waiter = {
        let (project, instances, stop, refused) = (project.clone(), instances.clone(), std::sync::Arc::clone(&stop), std::sync::Arc::clone(&refused));
        std::thread::spawn(move || {
            let rt = rt();
            let mut o = options("oficina", &instances);
            o.wait = Duration::from_secs(5);
            while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                if let Err(SharedError::Edited { .. }) = rt.block_on(shared::open(&project, exe(), &o)) {
                    refused.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
                std::thread::sleep(Duration::from_millis(300));
            }
        })
    };
    assert!(wait(Duration::from_secs(10), || refused.load(std::sync::atomic::Ordering::SeqCst) >= 2), "the waiter's opens refused as edited");
    // The last member leaves: the instance goes a grace later, the waiter's refused opens counting
    // for nothing.
    let left = Instant::now();
    drop(other);
    assert!(wait(Duration::from_secs(15), || !alive(pid)), "the instance still ran 15 s after its last member left, the refused opens going on");
    let took = left.elapsed();
    let during = refused.load(std::sync::atomic::Ordering::SeqCst);
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    waiter.join().unwrap();
    assert!(took >= Duration::from_secs(5) && took < Duration::from_secs(8), "{took:?}");
    assert!(during >= 10, "refused opens all along the grace: {during}");
}


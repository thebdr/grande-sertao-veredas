//! The shared instance, its users' side (C-099; docs/portal-plan.md "The shared instance"): one
//! portal process per project on a host owns the session, its store and its plant connections,
//! and every user of the project on the host (supervisão's host, comissionador, Oficina) joins it
//! over its HTTP interface on the loopback instead of starting a session of its own.
//!
//! - **The rendezvous**: a file per project in the user's own folder of instances,
//!   `<home>/.local/state/veredas/portal/` (0700), named by the first 32 hexadecimal digits of
//!   SHA-256 over the project file's canonical path: `<id>.toml` (0600, `veredas-portal-instance`
//!   version 1) holds the instance's process, address, token (C-101), project, digest and release;
//!   `<id>.lock` is the lock the one instance holds for its whole life; `<id>.log` its messages.
//!   The folder is the home's, whatever the environment says of a runtime folder, so a desktop
//!   session and a system unit run as the same user find the same file.
//! - **Opening** a project ([`open`]): the rendezvous read, the instance asked who it is (its
//!   release and the digest of the project it runs, both checked against this side's), and joined;
//!   no instance answering, one is started (the executable, detached: a process group of its own,
//!   no terminal) and waited for. Two users opening at once each start one; one takes the lock,
//!   the other exits, and both join the one that runs.
//! - **The membership** is the streamed answer the user holds open ([`crate::peer::Membership`]);
//!   leaving is closing it, which this process's end does too.
//!
//! The instance's side is `crate::instance` (feature `serve`). Linux alone for now; Windows is
//! P-024.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::peer::{Membership, PeerClient, PeerError, PeerInstance};
use crate::project::{self, Project, ProjectError};

/// The rendezvous file's format and version (law L7): a reader refuses any other.
pub const FORMAT: &str = "veredas-portal-instance";
pub const VERSION: u32 = 1;
/// The release of this library, which an instance must share with its users.
pub const PORTAL_VERSION: &str = env!("CARGO_PKG_VERSION");
/// How long a started instance waits for its first member before it stops.
pub const FIRST_MEMBER_WAIT: Duration = Duration::from_secs(30);
/// How long an instance whose last member left waits for another before it stops.
pub const LAST_LEAVE_GRACE: Duration = Duration::from_secs(5);
/// How often an instance beats on each membership.
pub const HEARTBEAT: Duration = Duration::from_secs(1);
/// How long [`open`] waits for an instance to answer, unless told otherwise.
pub const OPEN_WAIT: Duration = Duration::from_secs(30);
/// The exit code of an instance that found its project's lock held: another instance serves it.
pub const EXIT_HELD: i32 = 3;

/// The time [`open`] gives an answering instance for each of its own calls.
const CALL_TIMEOUT: Duration = Duration::from_secs(5);
/// How often [`open`] looks again while it waits.
const LOOK_EVERY: Duration = Duration::from_millis(50);
/// The least time between two instances [`open`] starts, when the first found the lock held.
const RESPAWN_AFTER: Duration = Duration::from_secs(1);

/// What the rendezvous file holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rendezvous {
    pub format: String,
    /// The format's version, `version` in the file.
    #[serde(rename = "version")]
    pub format_version: u32,
    pub pid: u32,
    /// `127.0.0.1:<port>`.
    pub address: String,
    /// The token every request carries (C-101): 32 random bytes in hexadecimal.
    pub token: String,
    /// The project file's canonical path.
    pub project_file: PathBuf,
    /// [`project_digest`] of the project as the instance loaded it.
    pub digest: String,
    pub portal_version: String,
    pub started_ms: i64,
}

#[derive(Debug, Error)]
pub enum SharedError {
    #[error("{}: {source}", path.display())]
    Project { path: PathBuf, source: ProjectError },
    #[error("{what} {}: {source}", path.display())]
    Io { what: &'static str, path: PathBuf, source: std::io::Error },
    #[error("no home folder to keep the instances' files in")]
    NoHome,
    #[error("{}: `{format}` version {version} is not `{FORMAT}` version {VERSION}: a portal of another release wrote it", path.display())]
    Rendezvous { path: PathBuf, format: String, version: u32 },
    #[error("{}: not a rendezvous file: {reason}", path.display())]
    NotRendezvous { path: PathBuf, reason: String },
    #[error("the instance serving {} is portal {theirs}, this side is portal {ours}: one release serves its users", project.display())]
    Release { project: PathBuf, theirs: String, ours: String },
    #[error("{} was edited since its instance started (the instance runs digest {theirs}, the file reads {ours}): stop the instance's members, or join what runs", project.display())]
    Edited { project: PathBuf, theirs: String, ours: String },
    #[error("the instance for {} could not start ({status}): {log}", project.display())]
    Failed { project: PathBuf, status: String, log: String },
    #[error("no instance for {} answered within {ms} ms", project.display())]
    NoInstance { project: PathBuf, ms: u128 },
    #[error("the shared instance runs on Linux alone for now (P-024)")]
    Unsupported,
    #[error(transparent)]
    Peer(#[from] PeerError),
}

/// The folder of a user's instances: `<home>/.local/state/veredas/portal`, none without a home.
pub fn default_dir() -> Option<PathBuf> {
    std::env::home_dir().filter(|h| !h.as_os_str().is_empty()).map(|h| h.join(".local").join("state").join("veredas").join("portal"))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The files of one project's instance in a folder of instances.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub dir: PathBuf,
    /// The first 32 hexadecimal digits of SHA-256 over the project file's canonical path.
    pub id: String,
}

impl Place {
    pub fn new(dir: &Path, canonical_project: &Path) -> Place {
        let digest = Sha256::digest(canonical_project.as_os_str().as_encoded_bytes());
        Place { dir: dir.to_path_buf(), id: hex(&digest)[..32].to_string() }
    }

    pub fn rendezvous_file(&self) -> PathBuf {
        self.dir.join(format!("{}.toml", self.id))
    }

    pub fn lock_file(&self) -> PathBuf {
        self.dir.join(format!("{}.lock", self.id))
    }

    pub fn log_file(&self) -> PathBuf {
        self.dir.join(format!("{}.log", self.id))
    }
}

/// SHA-256 over the project file and every file it references ([`Project::referenced_files`]),
/// each as its path, its length and its bytes, in the order the load read them: two sides that
/// read the same digest run the same configuration.
pub fn project_digest(project_file: &Path, project: &Project) -> Result<String, SharedError> {
    let mut h = Sha256::new();
    for path in std::iter::once(project_file).chain(project.referenced_files().iter().map(PathBuf::as_path)) {
        let bytes = std::fs::read(path).map_err(|source| SharedError::Io { what: "read", path: path.to_path_buf(), source })?;
        h.update(path.as_os_str().as_encoded_bytes());
        h.update([0]);
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(&bytes);
    }
    Ok(hex(&h.finalize()))
}

/// A project file read for an instance: its canonical path, the project and its digest.
pub fn read_project(path: &Path) -> Result<(PathBuf, Project, String), SharedError> {
    let canonical = std::fs::canonicalize(path).map_err(|source| SharedError::Io { what: "find the project", path: path.to_path_buf(), source })?;
    let project = project::load_file(&canonical).map_err(|source| SharedError::Project { path: canonical.clone(), source })?;
    let digest = project_digest(&canonical, &project)?;
    Ok((canonical, project, digest))
}

/// The folder of instances made, readable by its user alone.
pub fn ensure_dir(dir: &Path) -> Result<(), SharedError> {
    let io = |source| SharedError::Io { what: "make the folder of instances", path: dir.to_path_buf(), source };
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        builder.mode(0o700);
        builder.create(dir).map_err(io)?;
        let mode = std::fs::metadata(dir).map_err(io)?.permissions().mode() & 0o777;
        if mode != 0o700 {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(io)?;
        }
    }
    #[cfg(not(unix))]
    builder.create(dir).map_err(io)?;
    Ok(())
}

/// The rendezvous at `path`, none when there is no file; refused when it is not one, or one of
/// another format or version.
pub fn read_rendezvous(path: &Path) -> Result<Option<Rendezvous>, SharedError> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(SharedError::Io { what: "read", path: path.to_path_buf(), source }),
    };
    #[derive(Deserialize)]
    struct Head {
        format: String,
        version: u32,
    }
    let not = |reason: String| SharedError::NotRendezvous { path: path.to_path_buf(), reason };
    let head: Head = toml::from_str(&text).map_err(|e| not(e.to_string()))?;
    if head.format != FORMAT || head.version != VERSION {
        return Err(SharedError::Rendezvous { path: path.to_path_buf(), format: head.format, version: head.version });
    }
    toml::from_str(&text).map(Some).map_err(|e| not(e.to_string()))
}

/// Write the rendezvous whole or not at all: to a name of its own beside it (0600), then renamed
/// over it.
pub fn write_rendezvous(place: &Place, r: &Rendezvous) -> Result<(), SharedError> {
    let path = place.rendezvous_file();
    let temp = place.dir.join(format!("{}.toml.{}.new", place.id, r.pid));
    let io = |what, source| SharedError::Io { what, path: path.clone(), source };
    let text = toml::to_string(r).map_err(|e| io("write", std::io::Error::other(e)))?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temp).map_err(|e| io("write", e))?;
    file.write_all(text.as_bytes()).and_then(|_| file.sync_all()).map_err(|e| io("write", e))?;
    std::fs::rename(&temp, &path).map_err(|e| io("write", e))
}

/// How a user opens a project's shared instance.
#[derive(Debug, Clone)]
pub struct OpenOptions {
    /// The member's name, as the instance lists it and records its writes (supervisão,
    /// comissionador, Oficina).
    pub name: String,
    /// The folder of instances; [`default_dir`] when none.
    pub dir: Option<PathBuf>,
    /// Join an instance whose project's digest differs from the file's: an explicit choice,
    /// never a default.
    pub join_edited: bool,
    /// How long to wait for an instance to answer.
    pub wait: Duration,
}

impl OpenOptions {
    pub fn new(name: impl Into<String>) -> OpenOptions {
        OpenOptions { name: name.into(), dir: None, join_edited: false, wait: OPEN_WAIT }
    }
}

/// A joined instance: the client that reaches it with its token, the membership, the instance as
/// it answered, and whether this side started it.
#[derive(Debug)]
pub struct Joined {
    pub client: PeerClient,
    pub membership: Membership,
    pub instance: PeerInstance,
    pub started_here: bool,
}

/// An instance this side started, its end kept by a thread that waits for it.
struct Spawned {
    pid: u32,
    at: Instant,
    status: std::sync::Arc<std::sync::Mutex<Option<std::process::ExitStatus>>>,
}

impl Spawned {
    fn status(&self) -> Option<std::process::ExitStatus> {
        *self.status.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(unix)]
fn spawn_instance(exe: &Path, project: &Path, place: &Place) -> Result<Spawned, SharedError> {
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::process::CommandExt;
    let log_path = place.log_file();
    let io = |what, source| SharedError::Io { what, path: log_path.clone(), source };
    let log = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(&log_path).map_err(|e| io("open the instance's log", e))?;
    let err_log = log.try_clone().map_err(|e| io("open the instance's log", e))?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--instance").arg(project).arg("--instances").arg(&place.dir);
    cmd.stdin(std::process::Stdio::null()).stdout(log).stderr(err_log);
    // A process group of its own: a terminal's interrupt to the user that started it stops the
    // user, not the instance others share.
    cmd.process_group(0);
    let mut child = cmd.spawn().map_err(|source| SharedError::Io { what: "start", path: exe.to_path_buf(), source })?;
    let pid = child.id();
    let status = std::sync::Arc::new(std::sync::Mutex::new(None));
    let kept = std::sync::Arc::clone(&status);
    // Waited for, so its end is no zombie while this side lives.
    std::thread::spawn(move || {
        if let Ok(s) = child.wait() {
            *kept.lock().unwrap_or_else(|e| e.into_inner()) = Some(s);
        }
    });
    Ok(Spawned { pid, at: Instant::now(), status })
}

#[cfg(not(unix))]
fn spawn_instance(_exe: &Path, _project: &Path, _place: &Place) -> Result<Spawned, SharedError> {
    Err(SharedError::Unsupported)
}

/// The last lines of an instance's log, for a start that failed.
fn log_tail(place: &Place) -> String {
    let text = std::fs::read_to_string(place.log_file()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(10)..].join("\n")
}

/// What one look at the rendezvous found.
enum Look {
    Joined(Box<Joined>),
    /// No instance answers for it: none runs, or one is starting or stopping.
    Nobody,
}

async fn look(r: &Rendezvous, canonical: &Path, digest: &str, opts: &OpenOptions, ours: Option<u32>) -> Result<Look, SharedError> {
    let client = PeerClient::new(r.address.clone()).with_token(r.token.clone()).with_timeout(CALL_TIMEOUT);
    let answer = match client.get_json("/api/instance").await {
        Ok(v) => v,
        // Nothing there, a stranger on the port, or an instance not answering yet.
        Err(_) => return Ok(Look::Nobody),
    };
    // The release first, by itself: another release's answer may have another shape, and it is
    // refused by its release, never taken for nobody there.
    let Some(release) = answer.get("portal_version").and_then(serde_json::Value::as_str) else {
        return Ok(Look::Nobody);
    };
    if release != PORTAL_VERSION {
        return Err(SharedError::Release { project: canonical.to_path_buf(), theirs: release.to_string(), ours: PORTAL_VERSION.into() });
    }
    let Ok(instance) = serde_json::from_value::<PeerInstance>(answer) else {
        return Ok(Look::Nobody);
    };
    if instance.project_file != canonical || instance.stopping {
        return Ok(Look::Nobody);
    }
    if instance.digest != digest && !opts.join_edited {
        return Err(SharedError::Edited { project: canonical.to_path_buf(), theirs: instance.digest, ours: digest.into() });
    }
    let membership = match client.join_as(&opts.name).await {
        Ok(m) => m,
        // A stopping instance takes no member: the next one will.
        Err(PeerError::Status { code: 503, .. }) => return Ok(Look::Nobody),
        Err(e) => return Err(e.into()),
    };
    let started_here = ours == Some(instance.pid);
    Ok(Look::Joined(Box::new(Joined { client: client.with_timeout(crate::peer::DEFAULT_TIMEOUT), membership, instance, started_here })))
}

/// Open `project`'s shared instance as a member named in `opts`: join the one that runs, or start
/// one with `portal_exe` (the `veredas-portal` executable of this release) and join it. Refused:
/// an instance of another release, or one running the project as it was before an edit unless
/// `opts.join_edited`; an instance that could not start, with its log's last lines; none
/// answering within `opts.wait`.
pub async fn open(project: &Path, portal_exe: &Path, opts: &OpenOptions) -> Result<Joined, SharedError> {
    if !cfg!(target_os = "linux") {
        return Err(SharedError::Unsupported);
    }
    let (canonical, _, digest) = read_project(project)?;
    let dir = match &opts.dir {
        Some(d) => d.clone(),
        None => default_dir().ok_or(SharedError::NoHome)?,
    };
    ensure_dir(&dir)?;
    let place = Place::new(&dir, &canonical);
    let deadline = Instant::now() + opts.wait;
    let mut spawned: Option<Spawned> = None;
    loop {
        if let Some(r) = read_rendezvous(&place.rendezvous_file())?
            && let Look::Joined(j) = look(&r, &canonical, &digest, opts, spawned.as_ref().map(|s| s.pid)).await?
        {
            return Ok(*j);
        }
        // No instance answers: start one, unless the one started is still on its way.
        let start = match &spawned {
            None => true,
            Some(s) => match s.status() {
                None => false,
                Some(st) if st.code() == Some(EXIT_HELD) || st.success() => s.at.elapsed() >= RESPAWN_AFTER,
                Some(st) => return Err(SharedError::Failed { project: canonical, status: st.to_string(), log: log_tail(&place) }),
            },
        };
        if start {
            spawned = Some(spawn_instance(portal_exe, &canonical, &place)?);
        }
        if Instant::now() >= deadline {
            return Err(SharedError::NoInstance { project: canonical, ms: opts.wait.as_millis() });
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

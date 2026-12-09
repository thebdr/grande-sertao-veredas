//! The window's one membership of its project's shared portal instance (C-254, C-255): the session
//! pane's Join and the logs pane's Trail both go through it, so the window is one member,
//! `oficina`, however many panes read through it; Leave ends it, and every reading through it ends
//! with it. Its calls run on one runtime the window keeps for its life, so a membership lives as
//! long as it is held, not as long as the pane that made it.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use tokio::sync::{Notify, watch};
use veredas_portal::peer::{PeerClient, PeerInstance};
use veredas_portal::shared::{self, OpenOptions, Place, SharedError};

/// The name the window joins as.
pub const MEMBER: &str = "oficina";

/// How a membership ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gone {
    /// A person left it.
    Left,
    /// The instance went: its membership stream ended, broke, or fell silent.
    Ended,
}

/// The window's membership: the client that reaches the instance with its token, the instance as
/// it answered at joining, whether the window started it, and whether it runs the project's files
/// as they were before an edit (joined so only by a person's choice).
pub struct Link {
    pub project: PathBuf,
    pub client: PeerClient,
    pub instance: PeerInstance,
    pub started_here: bool,
    pub earlier: bool,
    gone: watch::Receiver<Option<Gone>>,
    leave: watch::Sender<bool>,
}

impl Link {
    /// Resolves with how the membership ended, once it has.
    pub async fn gone(&self) -> Gone {
        let mut gone = self.gone.clone();
        match gone.wait_for(Option::is_some).await {
            Ok(g) => g.unwrap_or(Gone::Ended),
            Err(_) => Gone::Ended,
        }
    }
}

/// The runtime every call to portal runs on, made once for the window's life.
pub fn runtime() -> Result<&'static tokio::runtime::Runtime, String> {
    static RUNTIME: OnceLock<Result<tokio::runtime::Runtime, String>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("oficina-portal").enable_all().build().map_err(|e| format!("cannot start the portal client: {e}")))
        .as_ref()
        .map_err(Clone::clone)
}

/// The membership held now, if any.
static HELD: Mutex<Option<Arc<Link>>> = Mutex::new(None);
/// One join at a time: a second asker finds the first's membership.
static JOINING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Told when a membership is taken or ends, so a pane watching looks again at once.
pub fn changed() -> &'static Notify {
    static CHANGED: OnceLock<Notify> = OnceLock::new();
    CHANGED.get_or_init(Notify::new)
}

/// The membership held now, if any.
pub fn held() -> Option<Arc<Link>> {
    HELD.lock().ok().and_then(|h| h.clone())
}

/// Join `project`'s instance as [`MEMBER`], starting it when none runs: the membership held if it
/// is that project's, or a new one. One running an earlier version of the project's files is
/// joined only with `as_it_runs` (portal's refusal otherwise, [`SharedError::Edited`]). A new
/// membership is kept only if `keep` still holds once it is taken: otherwise it is left at once,
/// never shown to a pane, and the answer is none (a wait stopped while its join was under way).
pub async fn join(project: &Path, as_it_runs: bool, keep: impl Fn() -> bool) -> Result<Option<Arc<Link>>, SharedError> {
    let _one = JOINING.lock().await;
    if let Some(l) = held() {
        let leaving = *l.leave.borrow() || l.gone.borrow().is_some();
        if l.project == project && !leaving {
            return Ok(Some(l));
        }
        // One left a moment ago, or another project's (the window's folder is another now): it
        // goes first.
        let _ = l.leave.send(true);
        l.gone().await;
    }
    let mut opts = OpenOptions::new(MEMBER);
    opts.join_edited = as_it_runs;
    let joined = shared::open(project, &portal_exe(), &opts).await?;
    if !keep() {
        // Dropping the membership closes its connection: the instance lets the window go.
        drop(joined);
        return Ok(None);
    }
    let earlier = files(project).is_ok_and(|digest| digest != joined.instance.digest);
    let (gone_tx, gone) = watch::channel(None);
    let (leave, mut leave_rx) = watch::channel(false);
    let link = Arc::new(Link { project: project.to_path_buf(), client: joined.client, instance: joined.instance, started_here: joined.started_here, earlier, gone, leave });
    let membership = joined.membership;
    let mine = Arc::downgrade(&link);
    tokio::spawn(async move {
        let why = tokio::select! {
            () = membership.ended() => Gone::Ended,
            _ = leave_rx.wait_for(|l| *l) => Gone::Left,
        };
        // Closing the membership's connection is leaving: the instance lets the member go.
        drop(membership);
        if let Ok(mut h) = HELD.lock()
            && h.as_ref().is_some_and(|l| std::ptr::eq(Arc::as_ptr(l), mine.as_ptr()))
        {
            *h = None;
        }
        let _ = gone_tx.send(Some(why));
        changed().notify_waiters();
    });
    if let Ok(mut h) = HELD.lock() {
        *h = Some(Arc::clone(&link));
    }
    changed().notify_waiters();
    Ok(Some(link))
}

/// Leave the membership held, if any: the instance lets the window go, and stops after its grace
/// when the window was its last member.
pub fn leave() {
    if let Some(l) = held() {
        let _ = l.leave.send(true);
    }
}

/// The digest of the project's files as they are on disk, by the instance's own rule (the project
/// file and every file it references), or why they do not load.
pub fn files(project: &Path) -> Result<String, String> {
    shared::read_project(project).map(|(_, _, digest)| digest).map_err(|e| e.to_string())
}

/// What one look at a project found: the instance running for it on this host, asked through its
/// rendezvous without joining it (none if no rendezvous names one, none answers for this project,
/// or it is stopping), and the digest of the project's files, or why they do not load. The
/// rendezvous is found from the project file's path alone, so an instance is found while its file
/// does not load, or is gone (renamed away: its folder's canonical path and its name).
pub struct Look {
    pub instance: Option<PeerInstance>,
    pub files: Result<String, String>,
}

pub async fn peek(project: &Path) -> Look {
    let files = files(project);
    let instance = async {
        let canonical = std::fs::canonicalize(project).ok().or_else(|| {
            let folder = project.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
            Some(std::fs::canonicalize(folder).ok()?.join(project.file_name()?))
        })?;
        let place = Place::new(&shared::default_dir()?, &canonical);
        let r = shared::read_rendezvous(&place.rendezvous_file()).ok()??;
        let client = PeerClient::new(r.address).with_token(r.token).with_timeout(Duration::from_secs(2));
        let instance = client.instance().await.ok()?;
        (instance.project_file == canonical && !instance.stopping).then_some(instance)
    }
    .await;
    Look { instance, files }
}

/// The project file in `folder`: the TOML files at its root stamped `veredas-project` by core's
/// one header reader, the first by name; or why there is none.
pub fn project_in(folder: &Path) -> Result<PathBuf, String> {
    let entries = std::fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let mut found: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("toml")) && p.is_file())
        .filter(|p| {
            std::fs::read_to_string(p).ok().and_then(|t| veredas_core::schema::stamp(&t, "a TOML file").ok()).is_some_and(|s| s.format == "veredas-project")
        })
        .collect();
    found.sort();
    found.into_iter().next().ok_or_else(|| format!("no project file (a TOML file stamped veredas-project) in {}", folder.display()))
}

/// Portal's executable: beside Oficina's own, as a release ships them and a build folder holds them.
fn portal_exe() -> PathBuf {
    let name = if cfg!(windows) { "veredas-portal.exe" } else { "veredas-portal" };
    std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(name))).unwrap_or_else(|| PathBuf::from(name))
}

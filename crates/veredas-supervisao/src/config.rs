//! The supervisão file (`veredas-supervisao` v1, `docs/binding-schema.md`): the address the host
//! serves and the sessions it runs, each a name, a portal project file and a binding file. Loading
//! it loads every project as portal does and every binding against its project and its layout, so
//! a file that loads is a host every session of which can start.

use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use veredas_core::schema::HeaderError;
use veredas_portal::project::{self, Project};

use crate::binding::{self, Binding, Universe};

pub const FORMAT: &str = "veredas-supervisao";
pub const VERSION: u32 = 1;
pub const NOUN: &str = "a supervisão file";
/// The address served when the file names none: the loopback (Q20, local, no accounts).
pub const DEFAULT_BIND: &str = "127.0.0.1:8902";
/// The longest session name.
pub const NAME_MAX: usize = 32;

/// Why a supervisão file was refused; every refusal names its place.
#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("{0}")]
    Header(String),
    #[error("not {NOUN}: {0}")]
    NotToml(String),
    #[error("{0}")]
    Invalid(String),
    #[error("cannot read {}: {source}", path.display())]
    Read { path: PathBuf, source: std::io::Error },
    #[error("session `{session}`: the project {}: {reason}", path.display())]
    Project { session: String, path: PathBuf, reason: String },
    #[error("session `{session}`: the binding {}: {reason}", path.display())]
    Binding { session: String, path: PathBuf, reason: String },
}

/// A supervisão file: the address its host serves and the sessions it runs, each a plant's portal
/// project shown through its binding file.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawFile {
    /// The file's format: `veredas-supervisao`.
    #[allow(dead_code)]
    #[schemars(with = "String")]
    format: toml::Value,
    /// The format's version this file is written in.
    #[allow(dead_code)]
    #[schemars(with = "u32")]
    version: toml::Value,
    /// The address and port the host serves its page on. The loopback by default: only this machine
    /// reaches it.
    #[schemars(extend("default" = "127.0.0.1:8902"))]
    bind: Option<String>,
    /// The sessions the host runs, each a plant's project and its binding, at least one.
    // Its absence is refused as a missing field (no `#[serde(default)]`, so the form says it is
    // required, C-055); an empty list by the reader's own words.
    #[schemars(length(min = 1))]
    session: Vec<RawSession>,
}

/// A session: a plant's portal project, shown through a binding file, under a name of its own.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawSession {
    /// The session's name in the page's addresses (`/s/<name>/`): a lowercase letter or a digit, then
    /// lowercase letters, digits and `-`, at most 32, no two sessions alike.
    #[schemars(length(min = 1, max = 32))]
    name: String,
    /// The path of the session's portal project file, against this file's folder.
    #[schemars(length(min = 1))]
    project: String,
    /// The path of the session's binding file, against this file's folder: the objects it shows, its
    /// layout and its dashboards.
    #[schemars(length(min = 1))]
    binding: String,
}

/// This format's description, read from its reader's own types (core's C-075): the form a tool such
/// as Oficina builds for the file. What it cannot say (a session's name's shape, unique names, the
/// paths' files and their databases) the reader's own refusal judges.
pub fn describe() -> Result<veredas_core::form::Description, veredas_core::describe::Error> {
    veredas_core::describe::of::<RawFile>(FORMAT, VERSION)
}

/// One session as loaded: its name, its project and its binding.
#[derive(Clone)]
pub struct SessionSpec {
    pub name: String,
    pub project_path: PathBuf,
    pub project: Project,
    pub binding_path: PathBuf,
    pub binding: Binding,
}

/// A supervisão file as loaded and checked whole, and where the host finds portal.
#[derive(Clone)]
pub struct HostConfig {
    pub bind: SocketAddr,
    pub sessions: Vec<SessionSpec>,
    pub portal: PortalPlace,
}

/// Where the host finds portal (C-049): the executable that starts a project's shared instance when
/// none runs (C-099), and the folder of instances, portal's own for this user when none (a test
/// names one of its own).
#[derive(Clone, Debug)]
pub struct PortalPlace {
    pub exe: PathBuf,
    pub instances: Option<PathBuf>,
}

impl PortalPlace {
    /// Portal's executable beside this one, as a release ships them and a build folder holds them,
    /// and the user's own folder of instances.
    pub fn beside_this_executable() -> PortalPlace {
        let name = if cfg!(windows) { "veredas-portal.exe" } else { "veredas-portal" };
        let exe = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(name))).unwrap_or_else(|| PathBuf::from(name));
        PortalPlace { exe, instances: None }
    }
}

/// The shape of a session name: a lowercase ASCII letter or digit, then lowercase letters, digits
/// and `-`, at most [`NAME_MAX`]: a path segment that needs no escaping.
pub fn name_shape(name: &str) -> Result<(), String> {
    let mut chars = name.chars();
    match chars.next() {
        None => return Err("the name is empty".into()),
        Some(c) if !(c.is_ascii_lowercase() || c.is_ascii_digit()) => {
            return Err(format!("the name `{name}` does not start with a lowercase ASCII letter or a digit"));
        }
        _ => {}
    }
    if let Some(c) = chars.find(|c| !(c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-')) {
        return Err(format!("the name `{name}` holds `{c}`: a name is lowercase ASCII letters, digits and `-`"));
    }
    if name.len() > NAME_MAX {
        return Err(format!("the name `{name}` is longer than {NAME_MAX}"));
    }
    Ok(())
}

/// Read a supervisão file's text, every path resolved against `base`.
pub fn load(text: &str, base: &Path) -> Result<HostConfig, ConfigError> {
    veredas_core::schema::check(text, NOUN, FORMAT, VERSION).map_err(|e| match e {
        HeaderError::NotToml { reason, .. } => ConfigError::NotToml(reason),
        other => ConfigError::Header(other.to_string()),
    })?;
    let raw: RawFile = toml::from_str(text).map_err(|e| ConfigError::NotToml(e.to_string().trim_end().to_string()))?;
    let bind_text = raw.bind.unwrap_or_else(|| DEFAULT_BIND.to_string());
    let bind: SocketAddr = bind_text
        .trim()
        .parse()
        .map_err(|_| ConfigError::Invalid(format!("`bind` is `{bind_text}`, not an address and a port (`127.0.0.1:8902`)")))?;
    if raw.session.is_empty() {
        return Err(ConfigError::Invalid("no session: a supervisão file names at least one `[[session]]`".into()));
    }
    let mut names = BTreeSet::new();
    let mut sessions = Vec::new();
    for (i, s) in raw.session.into_iter().enumerate() {
        name_shape(&s.name).map_err(|e| ConfigError::Invalid(format!("session {i}: {e}")))?;
        if !names.insert(s.name.clone()) {
            return Err(ConfigError::Invalid(format!("session `{}`: the name is taken", s.name)));
        }
        if s.project.trim().is_empty() || s.binding.trim().is_empty() {
            return Err(ConfigError::Invalid(format!("session `{}`: `project` and `binding` name files", s.name)));
        }
        let project_path = base.join(s.project.trim());
        let project = project::load_file(&project_path).map_err(|e| ConfigError::Project { session: s.name.clone(), path: project_path.clone(), reason: e.to_string() })?;
        let binding_path = base.join(s.binding.trim());
        let text = std::fs::read_to_string(&binding_path).map_err(|e| ConfigError::Binding { session: s.name.clone(), path: binding_path.clone(), reason: format!("cannot read it: {e}") })?;
        let binding_base = binding_path.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
        let universe = Universe::of(&project);
        let binding = binding::load(&text, &binding_base, &universe, &project.name).map_err(|reason| ConfigError::Binding { session: s.name.clone(), path: binding_path.clone(), reason })?;
        sessions.push(SessionSpec { name: s.name, project_path, project, binding_path, binding });
    }
    shared_files(&sessions)?;
    Ok(HostConfig { bind, sessions, portal: PortalPlace::beside_this_executable() })
}

/// Two sessions of one host never open one database file: each session is its project's shared
/// instance (C-099), and two projects' instances that would open one file are refused before either
/// starts. Sessions naming one project file are one instance, its store and record opened once, so
/// they are compared as one. The files are the ones portal's instance opens for its project: a store
/// pinned to a file, a store of each run's own in a folder and a record, the last two named from the
/// project's name as portal writes it in a file name (`session_store_file`: two names may come out
/// as one) and the start, read here at one instant alike for every project (two instances started in
/// one second name their files from one instant).
fn shared_files(sessions: &[SessionSpec]) -> Result<(), ConfigError> {
    use veredas_portal::project::{Store, record_file, session_store_file};
    let at = chrono::NaiveDateTime::default();
    let mut projects: Vec<PathBuf> = Vec::new();
    let mut opened: Vec<(PathBuf, &str, String)> = Vec::new();
    // The files the engine keeps beside each database, each named by its suffix on the database's
    // path (the bundled engine's `StorageManager::GetWALPath`: its write-ahead log, the log a
    // checkpoint writes and removes, the log a replay recovers to), each with its place, its session,
    // what it is kept beside, its name and its suffix. Its temporary files are not compared: portal
    // keeps them in the database's own folder, shared by every database there. DECISION PENDING
    // (Q192): a folder of each database's own, asked of portal.
    let mut kept: Vec<(PathBuf, &str, String, &str, &str)> = Vec::new();
    for s in sessions {
        // A project already compared: this session joins the same instance.
        if let Some(place) = same_place(&s.project_path) {
            if projects.contains(&place) {
                continue;
            }
            projects.push(place);
        }
        let name = s.project.name.trim();
        let mut files: Vec<(PathBuf, String)> = Vec::new();
        match &s.project.store {
            Store::Disk { path, .. } => files.push((path.clone(), format!("its store ({})", path.display()))),
            Store::PerSession { dir, .. } => files.push((dir.join(session_store_file(&s.project.name, at)), format!("its store (a file of each run's own in {}, named from the project's name `{name}` and the start)", dir.display()))),
            Store::Ram | Store::Window { .. } => {}
        }
        if let Some(rec) = &s.project.recording {
            files.push((rec.dir.join(record_file(&s.project.name, at)), format!("its record (a file of each run's own in {}, named from the project's name `{name}` and the start)", rec.dir.display())));
        }
        for (file, what) in files {
            // A path the engine may read otherwise than as a file here is refused by name (Q190,
            // ruled 2026-11-26: "Refuse it by name"): the host places plain paths alone.
            if engine_reads_otherwise(&file) {
                return Err(ConfigError::Invalid(format!(
                    "session `{}`: {what} is at {}, a path whose first part holds a colon, which begins with `~` or which holds a `?`, which the database engine may read otherwise than as a file here (a database's type, another file system, a URL or its query, the home folder): give the supervisão file and the project a plain path",
                    s.name,
                    file.display(),
                )));
            }
            // A path through more than forty links opens nowhere (the drive refuses it): no place,
            // so nothing to share.
            let Some(at) = same_place(&file) else { continue };
            let tail = "two sessions of one host open no file alike (give one project another folder, or a name portal writes as another file name)";
            let short = |theirs: &str| theirs.split(" (").next().unwrap_or(theirs).to_string();
            if let Some((_, other, theirs)) = opened.iter().find(|(k, _, _)| *k == at) {
                return Err(ConfigError::Invalid(format!("session `{}`: {what} is the database file session `{other}` opens for {}: {tail}", s.name, short(theirs))));
            }
            if let Some((_, other, theirs, name, suffix)) = kept.iter().find(|(k, ..)| *k == at) {
                return Err(ConfigError::Invalid(format!("session `{}`: {what} is {name} the engine keeps beside the database file session `{other}` opens for {} (`{suffix}`): {tail}", s.name, short(theirs))));
            }
            let mut mine: Vec<(PathBuf, &str, &str)> = Vec::new();
            for (suffix, name) in ENGINE_KEEPS {
                let mut beside = file.clone().into_os_string();
                beside.push(suffix);
                let Some(k) = same_place(Path::new(&beside)) else { continue };
                if let Some((_, other, theirs)) = opened.iter().find(|(o, _, _)| *o == k) {
                    return Err(ConfigError::Invalid(format!("session `{}`: {name} the engine keeps beside {what} (`{suffix}`) is the database file session `{other}` opens for {}: {tail}", s.name, short(theirs))));
                }
                // And one another session's engine keeps (a file made a link to another's): two
                // engines writing, or one removing, one file.
                if let Some((_, other, theirs, their_name, their_suffix)) = kept.iter().find(|(o, ..)| *o == k) {
                    return Err(ConfigError::Invalid(format!("session `{}`: {name} the engine keeps beside {what} (`{suffix}`) is {their_name} the engine keeps beside the database file session `{other}` opens for {} (`{their_suffix}`): {tail}", s.name, short(theirs))));
                }
                mine.push((k, name, suffix));
            }
            kept.extend(mine.into_iter().map(|(k, name, suffix)| (k, s.name.as_str(), what.clone(), name, suffix)));
            opened.push((at, &s.name, what));
        }
    }
    Ok(())
}

/// A file's place, read as one place however its path is written (a plain one: its caller refuses a
/// path the engine may read otherwise, `engine_reads_otherwise`): made absolute, then read part by
/// part as the drive reads it, a part that is a link replaced by where it leads (its target taken
/// from its folder, read part by part in turn), standing or not yet; a `..` the parent of what is
/// read so far, so a `..` after a link, written or in a link's target, is the parent of where the
/// link leads. Forty links at most, the drive's own bound: a path that meets one more opens nowhere,
/// and has no place (`None`). What of it stands is then read by the drive itself (on Windows, its
/// names as the drive keeps them), and on Windows the whole compared without case (Unicode's
/// lowercase).
fn same_place(p: &Path) -> Option<PathBuf> {
    use std::path::Component;
    let abs = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let owned = |q: &Path| q.components().map(|c| PathBuf::from(c.as_os_str())).collect::<std::collections::VecDeque<PathBuf>>();
    let mut pending = owned(&abs);
    let mut out = PathBuf::new();
    let mut hops = 0;
    while let Some(part) = pending.pop_front() {
        match part.components().next() {
            Some(Component::CurDir) | None => {}
            Some(Component::ParentDir) => {
                out.pop();
            }
            Some(Component::Normal(_)) => {
                let next = out.join(&part);
                match std::fs::read_link(&next) {
                    Ok(_) if hops == 40 => return None,
                    Ok(to) => {
                        hops += 1;
                        let mut led = owned(&out.join(to));
                        led.extend(pending.drain(..));
                        pending = led;
                        out = PathBuf::new();
                    }
                    Err(_) => out = next,
                }
            }
            Some(_) => out.push(&part),
        }
    }
    let parts: Vec<Component> = out.components().collect();
    let mut stands = parts.len();
    while stands > 0 {
        if let Ok(read) = std::fs::canonicalize(parts[..stands].iter().collect::<PathBuf>()) {
            out = parts[stands..].iter().fold(read, |o, c| o.join(c));
            break;
        }
        stands -= 1;
    }
    if cfg!(windows) {
        out = PathBuf::from(out.to_string_lossy().to_lowercase());
    }
    Some(out)
}

/// The files the engine keeps beside a database, by the suffix it puts on the database's path, and
/// their names: the bundled engine's (libduckdb-sys 1.10504.0, `StorageManager::GetWALPath` and its
/// two callers with a suffix of their own).
const ENGINE_KEEPS: [(&str, &str); 3] = [(".wal", "the write-ahead log"), (".wal.checkpoint", "the checkpoint's write-ahead log"), (".wal.recovery", "the recovery's write-ahead log")];

/// Whether the database engine may read a file's path otherwise than as a file here (Q190, ruled
/// 2026-11-26: "Refuse it by name"): read as its bytes, a path whose first part holds a colon (DuckDB
/// reads what stands before a path's first colon as a database's type, `duckdb:` its own and any
/// other an extension's, and a `scheme://` as another file system's or a URL's; a one-letter drive on
/// Windows apart), which begins with `~` (the engine's home folder), or which holds a `?` (a URL's
/// query, before which the engine puts the suffix of every file it keeps beside the database,
/// `Path::AddSuffixToPath`: they would stand elsewhere than beside it).
fn engine_reads_otherwise(p: &Path) -> bool {
    #[cfg(unix)]
    let bytes = { use std::os::unix::ffi::OsStrExt; p.as_os_str().as_bytes().to_vec() };
    #[cfg(not(unix))]
    let bytes = p.to_string_lossy().into_owned().into_bytes();
    let first = &bytes[..bytes.iter().position(|&c| c == b'/' || (cfg!(windows) && c == b'\\')).unwrap_or(bytes.len())];
    let drive = cfg!(windows) && first.len() == 2 && first[0].is_ascii_alphabetic() && first[1] == b':';
    bytes.first() == Some(&b'~') || (first.contains(&b':') && !drive) || bytes.contains(&b'?')
}

/// Read a supervisão file from disk; its folder is where its references live.
pub fn load_file(path: &Path) -> Result<HostConfig, ConfigError> {
    let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Read { path: path.to_path_buf(), source })?;
    let base = path.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    load(&text, &base)
}

/// The plan `--check` prints: the address, then per session its path, its project, its binding's
/// objects, layout, headline and dashboards, and what of the project it does not serve.
pub fn plan(cfg: &HostConfig) -> String {
    let mut out = format!("supervisão on http://{}/\n", cfg.bind);
    for s in &cfg.sessions {
        let b = &s.binding;
        out.push_str(&format!("session `{}` at /s/{}/: \"{}\", the project \"{}\"\n", s.name, s.name, b.title, s.project.name));
        out.push_str(&format!(
            "  {} object(s), {} on the layout{}; {} write(s) offered; headline: {}\n",
            b.objects.len(),
            b.objects.iter().filter(|o| b.layout.as_ref().is_some_and(|l| l.ids.contains_key(&o.id))).count(),
            match &b.layout {
                Some(l) => format!(" ({})", l.file.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()),
                None => " (no layout)".to_string(),
            },
            b.objects.iter().map(|o| o.actions.len()).sum::<usize>(),
            if b.headline.is_empty() { "none".to_string() } else { b.headline.iter().map(|i| b.objects[*i].id.clone()).collect::<Vec<_>>().join(", ") },
        ));
        for d in &b.dashboards {
            out.push_str(&format!("  dashboard `{}`: {} panel(s): {}\n", d.name, d.panels.len(), d.panels.iter().map(|p| p.kind.name()).collect::<Vec<_>>().join(", ")));
        }
        out.push_str(&format!("  writes {}; portal's surface at /s/{}/portal/\n", if s.project.writes_armed() { "armed by the project" } else { "off" }, s.name));
        if let Some(addr) = s.project.server {
            out.push_str(&format!("  the project's own server address {addr} is not bound\n"));
        }
    }
    out
}

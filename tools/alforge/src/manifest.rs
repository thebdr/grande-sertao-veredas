//! The suite release's manifest: `veredas-release`, version 1 (docs/alforge-plan.md, "What a
//! release is made of"). A release names the commit it was cut from and pins every component at
//! the version its own manifest states there, with the executables it ships; the manifest is read
//! through core's one header reader, a misspelled key refused, and checked against the
//! repository's history, so a manifest stays checkable at any later commit.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use thiserror::Error;
use veredas_core::schema::{self, HeaderError};

use crate::git::{self, GitError};
use crate::inputs::{self, Inputs};

pub const FORMAT: &str = "veredas-release";
pub const VERSION: u32 = 1;
const NOUN: &str = "a release manifest";

/// A release as its manifest states it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// The release's own SemVer (docs/questions.md Q431).
    pub release: semver::Version,
    /// The full id of the commit the release was built from.
    pub commit: String,
    /// The target triple the executables were built for.
    pub target: String,
    /// What `rustc --version` printed at the cut: stated, not enforced.
    pub toolchain: String,
    /// Every component at the commit but the ones it leaves out, in the file's order.
    pub components: Vec<Component>,
    /// The components the commit leaves out of a release (docs/questions.md Q451, ruled
    /// 2026-12-09 "Leave them out of a release"), as its root manifest states them
    /// ([`left_out_at`]); none when the key is absent.
    pub left_out: Vec<String>,
    pub tested: Tested,
}

/// A component pinned by a release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Component {
    pub name: String,
    pub version: semver::Version,
    /// The executables it ships, exactly the ones it builds at the commit; none for a library.
    pub bins: Vec<String>,
}

/// What was run to call the set tested.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tested {
    /// The command whose green run at the commit tested the components against each other.
    pub suite: String,
    /// What the cut ran from the bundle itself.
    pub together: String,
}

/// Why a manifest was refused when read.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ManifestError {
    #[error(transparent)]
    Header(#[from] HeaderError),
    #[error("{NOUN}: {0}")]
    Invalid(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[allow(dead_code)]
    format: toml::Value,
    #[allow(dead_code)]
    version: toml::Value,
    release: String,
    commit: String,
    target: String,
    toolchain: String,
    #[serde(default, rename = "left-out")]
    left_out: Vec<String>,
    #[serde(default)]
    component: Vec<RawComponent>,
    tested: RawTested,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawComponent {
    name: String,
    version: String,
    #[serde(default)]
    bins: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTested {
    suite: String,
    together: String,
}

fn invalid(what: impl Into<String>) -> ManifestError {
    ManifestError::Invalid(what.into())
}

/// Whether `name` is a suite crate's name: `veredas-<nome>` or `orcl-<nome>`, the nome a lowercase
/// ASCII letter followed by lowercase letters and digits (law L2's rule).
pub fn is_suite_crate(name: &str) -> bool {
    let nome = name.strip_prefix("veredas-").or_else(|| name.strip_prefix("orcl-"));
    match nome {
        Some(n) => {
            let mut c = n.chars();
            c.next().is_some_and(|f| f.is_ascii_lowercase()) && c.all(|x| x.is_ascii_lowercase() || x.is_ascii_digit())
        }
        None => false,
    }
}

fn is_commit_id(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// An executable's name as cargo makes one: letters (any script's, as `ação`), digits, `-` and
/// `_`; never a path, a space or a control character.
fn is_bin_name(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_')
}

fn stated(key: &str, value: &str) -> Result<String, ManifestError> {
    if value.trim().is_empty() {
        Err(invalid(format!("`{key}` is empty")))
    } else if value.trim() != value {
        Err(invalid(format!("`{key}` begins or ends with whitespace")))
    } else {
        Ok(value.to_string())
    }
}

/// Reads a manifest's text: the header first (core's reader), then every key, a misspelled one
/// refused, each value checked for its form. Nothing of the repository is read here: that is
/// [`check`]'s.
pub fn load(text: &str) -> Result<Manifest, ManifestError> {
    schema::check(text, NOUN, FORMAT, VERSION)?;
    let raw: Raw = toml::from_str(text).map_err(|e| invalid(e.message().to_string()))?;
    let release = semver::Version::parse(&raw.release)
        .map_err(|_| invalid(format!("`release` is `{}`, not SemVer", raw.release)))?;
    if !is_commit_id(&raw.commit) {
        return Err(invalid(format!(
            "`commit` is `{}`, not a full commit id (40 lowercase hexadecimal characters)",
            raw.commit
        )));
    }
    let target = stated("target", &raw.target)?;
    if target.chars().any(char::is_whitespace) {
        return Err(invalid(format!("`target` is `{target}`, not a target triple")));
    }
    let toolchain = stated("toolchain", &raw.toolchain)?;
    if raw.component.is_empty() {
        return Err(invalid("no `[[component]]`: a release pins at least one component"));
    }
    let mut seen = BTreeSet::new();
    let mut components = Vec::new();
    for c in raw.component {
        if !is_suite_crate(&c.name) {
            return Err(invalid(format!("component `{}` is not a suite crate (veredas-<nome> or orcl-<nome>)", c.name)));
        }
        if !seen.insert(c.name.clone()) {
            return Err(invalid(format!("component `{}` is listed twice", c.name)));
        }
        let version = semver::Version::parse(&c.version)
            .map_err(|_| invalid(format!("component `{}`: `version` is `{}`, not SemVer", c.name, c.version)))?;
        let mut bins_seen = BTreeSet::new();
        for b in &c.bins {
            if !is_bin_name(b) {
                return Err(invalid(format!("component `{}`: bin `{b}` is not an executable's name", c.name)));
            }
            if !bins_seen.insert(b.clone()) {
                return Err(invalid(format!("component `{}`: bin `{b}` is listed twice", c.name)));
            }
        }
        components.push(Component { name: c.name, version, bins: c.bins });
    }
    let mut out_seen = BTreeSet::new();
    for n in &raw.left_out {
        if !is_suite_crate(n) {
            return Err(invalid(format!("`left-out` names `{n}`, not a suite crate (veredas-<nome> or orcl-<nome>)")));
        }
        if !out_seen.insert(n.clone()) {
            return Err(invalid(format!("`left-out` names `{n}` twice")));
        }
        if seen.contains(n) {
            return Err(invalid(format!("`{n}` is both a `[[component]]` and in `left-out`")));
        }
    }
    let tested = Tested {
        suite: stated("tested.suite", &raw.tested.suite)?,
        together: stated("tested.together", &raw.tested.together)?,
    };
    Ok(Manifest { release, commit: raw.commit, target, toolchain, components, left_out: raw.left_out, tested })
}

/// A component as the repository holds it at a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    /// Its folder, relative to the repository's root (`crates/veredas-portal`).
    pub dir: String,
    pub name: String,
    /// Its version, as cargo reads its manifest.
    pub version: String,
    /// Its executables every release ships: each `bin` target cargo names for it, built with the
    /// features they need (docs/questions.md Q443, ruled 2026-11-26 "With the features its
    /// executables need").
    pub bins: BTreeSet<String>,
    /// The features its executables need, whatever its default features are: the union of its
    /// bins' `required-features` as cargo states them (`shell`, `dep/feature`), turned on in its
    /// one build.
    pub features: BTreeSet<String>,
    /// Its `bin` targets a release does not ship: each with required features in a package whose
    /// folder names a toolchain of its own (`rust-toolchain`), as ORCL's front end's driver needs
    /// its pinned nightly (docs/questions.md Q449, ruled 2026-12-08: not shipped).
    pub unshipped: BTreeSet<String>,
    /// Its `bin` targets cargo never builds, by the required feature the package does not define
    /// (cargo warns and leaves such a bin out of every build): no release ships one.
    pub never: BTreeMap<String, String>,
    /// Its library target's name (`veredas_core`), if it has one: what the cut builds of a
    /// component that ships no executable, to hold that build too to its inputs.
    pub lib: Option<String>,
    /// What its version names: everything a build of it reads but the toolchain
    /// ([`crate::inputs`]), or why that cannot be read at the commit.
    pub inputs: Result<Inputs, String>,
    /// The packages its build compiles (none when its inputs do not read).
    pub packages: inputs::Packages,
    /// Portal's library as its executables' build compiles it: every package named
    /// `veredas-portal` cargo resolves for the builder's build of them, with the features on
    /// there; none for a component that ships no executable. Or why cargo could not say
    /// (docs/alforge-plan.md, "Portal beside the executables that join its instance").
    pub portal: Result<Vec<Linked>, String>,
}

/// Cargo looks for a package's workspace in the folders above it: a package by path the tree's own
/// workspaces pass over would be read in whatever workspace lies above the cache (a manifest outside
/// the history), or none. A workspace of no member written in `scratch`, the folder just above a
/// commit's tree, ends every such search there, the same wherever the cache lies; its path is handed
/// back. The manifest's reading (C-290) and the component list's (C-295) write it before cargo runs.
pub fn fence(scratch: &Path) -> std::io::Result<PathBuf> {
    let sentinel = scratch.join("Cargo.toml");
    std::fs::write(&sentinel, "[workspace]\n")?;
    Ok(sentinel)
}

/// Cargo's reason for a refusal of a commit's reading, its lines as cargo printed them joined by
/// ` / `, the same wherever and whenever the reading runs: the tree's own path taken off its files
/// and said as "the tree's top" where it stands alone, the fence (`sentinel`, [`fence`]) named as
/// what it is, and cargo's notice that it waited for another cargo's lock on the package cache left
/// out. The manifest's reading (C-290) and the component list's (C-295) say cargo's reasons so.
pub fn cargo_reason(stderr: &[u8], tree: &Path, sentinel: &Path) -> String {
    let tree_shown = tree.display().to_string();
    String::from_utf8_lossy(stderr)
        .replace(&sentinel.display().to_string(), "the workspace of no member above the tree")
        .replace(&format!("{tree_shown}/"), "")
        .replace(&tree_shown, "the tree's top")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("Blocking waiting for file lock"))
        .collect::<Vec<_>>()
        .join(" / ")
}

/// Why the whole workspace's resolution of the commit's tree at `tree` would read a package by path
/// in a workspace outside the tree, as the component list's cargo resolves it (every member's
/// dependencies by path of every kind, the dev ones among them, then those packages' own normal and
/// build ones, each package alone and never its own workspace's other members, transitively, and
/// the root's `[patch]` and `[replace]` by path), each package that is
/// no member judged by [`workspace_outside`] before cargo looks: the first reason found, or `None`.
/// Cargo is asked of the members and of each package judged inside the tree with `cargo metadata
/// --no-deps` ([`reading_command`] at `sysroot`): a package it cannot read on its own is a reason
/// too, said as cargo says it ([`cargo_reason`], the fence `sentinel` named), as the manifest's
/// reading refuses such a package for a component that uses it, since what lies below it could not
/// be judged. The members' own reading failing is left to that reading's refusal.
pub fn packages_outside(tree: &Path, tmp: &Path, sysroot: &str, sentinel: &Path) -> std::io::Result<Option<String>> {
    let canonical = tree.canonicalize().unwrap_or_else(|_| tree.to_path_buf());
    let from_tree = |p: &Path| p.strip_prefix(tree).or_else(|_| p.strip_prefix(&canonical)).ok().map(|d| d.display().to_string());
    let metadata = |manifest: &Path| -> std::io::Result<Result<serde_json::Value, String>> {
        let at = manifest.display().to_string();
        let out = reading_command(tree, tmp, sysroot, &["cargo", "metadata", "--no-deps", "--offline", "--format-version", "1", "--manifest-path", &at]).stdin(std::process::Stdio::null()).output()?;
        let read: Option<serde_json::Value> = out.status.success().then(|| serde_json::from_slice(&out.stdout).ok()).flatten();
        Ok(read.ok_or_else(|| cargo_reason(&out.stderr, tree, sentinel)))
    };
    // The dependencies by path of the packages of `meta`, or of the one whose folder is `only`: a
    // package outside the members is loaded alone, never its own workspace's other members, which
    // nothing reaches (as the manifest's reading reads a fork).
    let deps_of = |meta: &serde_json::Value, dev: bool, only: Option<&str>| -> Vec<String> {
        meta["packages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| only.is_none_or(|d| p["manifest_path"].as_str().and_then(|m| Path::new(m).parent().and_then(from_tree)).as_deref() == Some(d)))
            .flat_map(|p| p["dependencies"].as_array().into_iter().flatten())
            .filter(|d| dev || d["kind"].as_str() != Some("dev"))
            .filter_map(|d| d["path"].as_str().and_then(|p| from_tree(Path::new(p))))
            .collect()
    };
    let Ok(root) = metadata(&tree.join("Cargo.toml"))? else { return Ok(None) };
    let members: BTreeSet<String> = root["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["manifest_path"].as_str().and_then(|m| Path::new(m).parent().and_then(from_tree)))
        .collect();
    let mut queue: Vec<String> = deps_of(&root, true, None);
    // The root's patches and replacements by path, which the resolution loads too.
    if let Some(table) = std::fs::read_to_string(tree.join("Cargo.toml")).ok().and_then(|t| toml::from_str::<toml::Table>(&t).ok()) {
        let by_path = |v: &toml::Value| v.as_table().into_iter().flat_map(|t| t.values()).filter_map(|e| e.get("path").and_then(toml::Value::as_str).map(str::to_string)).collect::<Vec<_>>();
        for patch in table.get("patch").and_then(toml::Value::as_table).into_iter().flat_map(|t| t.values()) {
            queue.extend(by_path(patch).into_iter().filter_map(|p| from_tree(&lexical(&tree.join(p)))));
        }
        if let Some(replace) = table.get("replace") {
            queue.extend(by_path(replace).into_iter().filter_map(|p| from_tree(&lexical(&tree.join(p)))));
        }
    }
    let mut seen: BTreeSet<String> = members.clone();
    while let Some(dir) = queue.pop() {
        if !seen.insert(dir.clone()) {
            continue;
        }
        if let Some(why) = workspace_outside(tree, &dir) {
            return Ok(Some(why));
        }
        match metadata(&tree.join(&dir).join("Cargo.toml"))? {
            Ok(meta) => queue.extend(deps_of(&meta, false, Some(dir.as_str()))),
            Err(why) => return Ok(Some(format!("cargo cannot read the package at {dir} on its own, and what lies below it cannot be judged: {why}"))),
        }
    }
    Ok(None)
}

/// The suite's toolchain, as rustup picks it where the repository at `root` lies in the suite's own
/// environment ([`crate::cut::suite_command`], its temporary files in `tmp`): the sysroot rustc
/// names there. Every command of a commit's reading runs that one ([`reading_command`]). Why not,
/// when rustc cannot say.
pub fn suite_sysroot(root: &Path, tmp: &Path) -> std::io::Result<Result<String, String>> {
    let printed = crate::cut::suite_command(root, tmp, &["rustc", "--print", "sysroot"], std::env::vars_os()).stdin(std::process::Stdio::null()).output()?;
    if !printed.status.success() {
        return Ok(Err(format!("rustc cannot say the suite's toolchain where the repository lies: {}", String::from_utf8_lossy(&printed.stderr).trim())));
    }
    Ok(Ok(String::from_utf8_lossy(&printed.stdout).trim().to_string()))
}

/// A cargo or rustc command of a commit's reading, run in `cwd` (the commit's tree, out of git) in
/// the suite's environment ([`crate::cut::suite_command`]), on the suite's toolchain at `sysroot`
/// ([`suite_sysroot`]), whatever toolchain file or override lies above the cache: with that
/// toolchain's own rustc, no wrapper, no flags, on crates.io's sparse index (the one an offline
/// reading has), each given by the environment, which cargo takes over a configuration naming
/// others. The manifest's reading (C-290) and the component list's (C-295) run through it.
pub fn reading_command(cwd: &Path, tmp: &Path, sysroot: &str, argv: &[&str]) -> std::process::Command {
    let mut c = crate::cut::suite_command(cwd, tmp, argv, std::env::vars_os());
    c.env("RUSTUP_TOOLCHAIN", sysroot)
        .env("RUSTC", Path::new(sysroot).join("bin/rustc"))
        .env("RUSTC_WRAPPER", "")
        .env("RUSTC_WORKSPACE_WRAPPER", "")
        .env("CARGO_ENCODED_RUSTFLAGS", "")
        .env("CARGO_REGISTRIES_CRATES_IO_PROTOCOL", "sparse")
        .env("CARGO_TERM_COLOR", "never");
    c
}

/// `path` with its `.` and `..` parts resolved by their names alone, as a path a manifest writes is.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Why cargo's search for the workspace of the package at `dir` (from the top of `tree`) would leave
/// the tree, as cargo searches (`find_workspace_root`): none when the package states a `[workspace]`
/// of its own; the folder its `package.workspace` names, refused outside the tree; else the nearest
/// folder above it in the tree whose manifest states a `[workspace]` that does not pass it over (an
/// `exclude` entry it lies under, unless a `members` entry it lies under names it) or is a package
/// naming its workspace (`package.workspace`, refused outside the tree), or, with none, the search
/// past the tree; the climb ends, the package its own root, at a folder `target/package`, as
/// cargo's does. A manifest that does not read is cargo's to refuse.
pub fn workspace_outside(tree: &Path, dir: &str) -> Option<String> {
    let read = |p: &Path| std::fs::read_to_string(p).ok().and_then(|t| toml::from_str::<toml::Table>(&t).ok());
    let manifest = tree.join(dir).join("Cargo.toml");
    let own = read(&manifest)?;
    if own.contains_key("workspace") {
        return None;
    }
    if let Some(named) = own.get("package").and_then(|p| p.get("workspace")).and_then(toml::Value::as_str) {
        return (!lexical(&tree.join(dir).join(named)).starts_with(tree)).then(|| format!("{dir} names its workspace outside the commit's tree (`package.workspace = \"{named}\"`)"));
    }
    let mut at = tree.join(dir);
    while let Some(up) = at.parent().map(Path::to_path_buf) {
        if !up.starts_with(tree) {
            break;
        }
        // Cargo's climb ends at a packaged crate's folder (`target/package`): the package below is
        // its own root.
        if up.ends_with("target/package") {
            return None;
        }
        if let Some(t) = read(&up.join("Cargo.toml")) {
            if let Some(ws) = t.get("workspace").and_then(toml::Value::as_table) {
                let under = |key: &str| ws.get(key).and_then(toml::Value::as_array).into_iter().flatten().filter_map(toml::Value::as_str).any(|e| manifest.starts_with(lexical(&up.join(e))));
                if !under("exclude") || under("members") {
                    return None;
                }
            } else if let Some(named) = t.get("package").and_then(|p| p.get("workspace")).and_then(toml::Value::as_str) {
                // A package above it that names its workspace: cargo takes that one (a member's
                // pointer to its root), inside the tree or not.
                let from_top = up.strip_prefix(tree).map(|p| p.display().to_string()).unwrap_or_default();
                return (!lexical(&up.join(named)).starts_with(tree)).then(|| format!("{dir} is read in the workspace {from_top} names outside the commit's tree (`package.workspace = \"{named}\"`)"));
            }
        }
        at = up;
    }
    Some(format!("{dir} is in no workspace of the tree (the workspaces above it pass it over and it states none of its own): cargo would look for one above the tree, which the history does not hold"))
}

/// A package named `veredas-portal` a component's executables link, as cargo resolves their build.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Linked {
    pub version: String,
    /// Its folder from the root, for one by path; `None` for a crate of a registry or git.
    pub dir: Option<String>,
    /// Where it comes from, said for a refusal: its folder, or its source as cargo prints it
    /// (`crates.io` for crates.io's, which cargo prints none for).
    pub from: String,
    /// The features on in that build.
    pub features: BTreeSet<String>,
}

/// The packages named `veredas-portal` in what `cargo tree --prefix none --format "{p}|{f}"`
/// printed for one build, the tree it read at `tree`: each once, its folder read from the root.
pub fn portal_nodes(printed: &str, tree: &Path) -> Vec<Linked> {
    let canonical = tree.canonicalize().unwrap_or_else(|_| tree.to_path_buf());
    let mut found = BTreeSet::new();
    for line in printed.lines() {
        // A node printed again is marked ` (*)`; its features follow the last `|`, which no
        // feature's name holds.
        let line = line.strip_suffix(" (*)").unwrap_or(line);
        let Some((package, features)) = line.rsplit_once('|') else { continue };
        let Some(("veredas-portal", rest)) = package.split_once(" v") else { continue };
        let (version, source) = rest.split_once(' ').unwrap_or((rest, ""));
        let source = source.strip_prefix("(proc-macro)").map_or(source, str::trim_start);
        let inner = source.strip_prefix('(').and_then(|s| s.strip_suffix(')')).unwrap_or(source);
        let dir = inner.starts_with('/').then(|| Path::new(inner)).and_then(|p| p.strip_prefix(tree).or_else(|_| p.strip_prefix(&canonical)).ok()).map(|p| p.display().to_string());
        let from = match (&dir, inner) {
            (Some(d), _) => d.clone(),
            (None, "") => "crates.io".to_string(),
            (None, s) => s.to_string(),
        };
        let features = features.split(',').filter(|f| !f.is_empty()).map(str::to_string).collect();
        found.insert(Linked { version: version.to_string(), dir, from, features });
    }
    found.into_iter().collect()
}

/// Why a manifest could not be checked at all.
#[derive(Debug, Error)]
pub enum CheckError {
    #[error(transparent)]
    Git(#[from] GitError),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

/// The components (the workspace's members under `crates/`) the repository holds at `commit`, by
/// name, as cargo itself reads them: the commit's tree taken out of git's objects as stored
/// into a scratch folder of this call's own and asked with `cargo metadata --no-deps --offline`,
/// so a member's spelling and an edition's discovery rules are cargo's, never a model of them;
/// each folder is read against the workspace root cargo names, in cargo's own spelling of paths.
/// What cannot be read is pushed to `refusals`.
/// The scratch folder's parent is the tool's cache (`tmp/` there, on disk), whatever `TMPDIR`
/// says: the verdict must not depend on where the system puts temporary files.
pub fn components_at(root: &Path, commit: &str, refusals: &mut Vec<String>) -> Result<BTreeMap<String, Held>, CheckError> {
    let parent = crate::cache::dir()?.join("tmp");
    std::fs::create_dir_all(&parent)?;
    components_at_in(root, commit, &parent, refusals)
}

/// [`components_at`], its scratch folder made under `parent` (a folder reached through a link
/// included).
pub fn components_at_in(root: &Path, commit: &str, parent: &Path, refusals: &mut Vec<String>) -> Result<BTreeMap<String, Held>, CheckError> {
    use std::process::Stdio;
    let mut held = BTreeMap::new();
    // Cargo reads a workspace's member globs against the root's absolute path unescaped: a glob
    // character in that path (`*`, `?` or `[`; braces are no pattern to it) changes which members
    // it finds. The path is judged absolute, as cargo
    // will see it.
    // Canonical, links and `..` resolved as the kernel resolves them: cargo removes a `..` without
    // following the link before it, and would look elsewhere than where the tree was written.
    let parent = parent.canonicalize()?;
    if parent.to_str().is_none() {
        refusals.push(format!("the scratch folder's parent {} is not UTF-8: cargo takes no such path", parent.display()));
        return Ok(held);
    }
    if parent.to_string_lossy().contains(['*', '?', '[']) {
        refusals.push(format!("the scratch folder's parent {} holds a glob character cargo would read as a pattern", parent.display()));
        return Ok(held);
    }
    let scratch_dir = tempfile::Builder::new().prefix("alforge-tree-").tempdir_in(&parent)?;
    let scratch = scratch_dir.path().to_path_buf();
    let result = (|| -> Result<Option<String>, CheckError> {
        // The tree as git stores it, no attribute or filter applied (git::export_tree).
        let tree = scratch.join("tree");
        std::fs::create_dir_all(&tree)?;
        let sentinel = fence(&scratch)?;
        // The suite's toolchain, as rustup picks it where the repository lies in the suite's own
        // environment (crate::cut::suite_command): every command of the reading runs that one, so
        // no toolchain file or override above the cache (or in a working tree that holds it) picks
        // another.
        let sysroot = match suite_sysroot(root, &scratch)? {
            Ok(s) => s,
            Err(why) => return Ok(Some(format!("commit {commit}: {why}"))),
        };
        match git::export_tree(root, commit, &[], &tree) {
            Ok(_) => {}
            Err(git::ExportError::Refused(why)) => return Ok(Some(format!("commit {commit}: {why}"))),
            Err(git::ExportError::Git(e)) => return Ok(Some(format!("commit {commit}: git cannot give its tree: {}", e.source))),
        }
        if !tree.join("Cargo.toml").is_file() {
            return Ok(Some(format!("commit {commit} holds no Cargo.toml")));
        }
        // A cargo configuration in the tree is refused whole, before cargo reads it: what one may
        // set reaches past what a version names (`paths`, sources, an `include` of another file, a
        // flag naming a linker or a wrapper), and none is tracked.
        for f in [".cargo/config.toml", ".cargo/config"] {
            if tree.join(f).exists() {
                return Ok(Some(format!("commit {commit}: its {f} is a cargo configuration in the tree, which a release's build does not follow: what one sets reaches past what a version names")));
            }
        }
        // Nor one cargo reads for the tree from a folder above it (the cache's, a working tree's that
        // holds it) or from its home, that puts other sources in place of the commit's crates
        // (C-291's finding of such a file, crate::cut::cargo_overrides_of, but a `links` table,
        // which steers a build script alone): the history does not hold it.
        let configured = crate::cut::cargo_overrides_of(&tree, crate::cut::cargo_home().as_deref(), false);
        if !configured.is_empty() {
            return Ok(Some(format!("commit {commit} cannot be read here: cargo's configuration where it is read changes what cargo reads of it:\n{}", configured.join("\n"))));
        }
        // A root that is no workspace sends cargo looking for one above the tree, in folders the
        // history does not hold.
        let Ok(root_manifest) = String::from_utf8(std::fs::read(tree.join("Cargo.toml"))?) else {
            return Ok(Some(format!("commit {commit}: its Cargo.toml is not UTF-8")));
        };
        // A manifest that does not parse goes to cargo, which stops on it with its own reason.
        if toml::from_str::<toml::Table>(&root_manifest).is_ok_and(|t| !t.contains_key("workspace")) {
            return Ok(Some(format!("commit {commit}: its Cargo.toml is no workspace (`[workspace]`): cargo would look for one above the tree")));
        }
        // Cargo and rustc in the suite's own environment (crate::cut::suite_command), as the cut and
        // the list run them: no toolchain variable of the caller's (`RUSTUP_TOOLCHAIN`, `CARGO`,
        // `RUSTC`) reads the commit another way.
        // What a configuration of cargo's could name instead, given by the environment, which cargo
        // takes over a configuration: that toolchain's own rustc, no wrapper, no flags, crates.io's
        // sparse index (the one an offline reading has).
        let run = |argv: &[&str]| reading_command(&tree, &scratch, &sysroot, argv).stdin(Stdio::null()).output();
        // Whether the commit holds a lock, read once, before cargo resolves anything: where it holds
        // none, each `cargo tree` writes one into the tree, which every reading after it (a
        // member's lock walk, the next `cargo tree`) would take for the commit's.
        let lock_path = tree.join("Cargo.lock");
        let commit_locked = lock_path.is_file();
        // Cargo's resolve of the commit, as every reading below asks it: held to the commit's lock
        // (`--locked`) where it holds one, and the lock cargo writes where it holds none taken
        // away again, whatever cargo answered.
        let resolve = |argv: &[&str]| -> std::io::Result<std::process::Output> {
            let mut argv = argv.to_vec();
            if commit_locked {
                argv.push("--locked");
            }
            let out = run(&argv);
            if !commit_locked && lock_path.exists() {
                std::fs::remove_file(&lock_path)?;
            }
            out
        };
        let root_manifest_path = tree.join("Cargo.toml").display().to_string();
        let out = run(&["cargo", "metadata", "--no-deps", "--offline", "--format-version", "1", "--manifest-path", &root_manifest_path])?;
        if !out.status.success() {
            // Cargo's whole reason, its causes included, the scratch folder's path dropped.
            return Ok(Some(format!("commit {commit}: cargo cannot read its workspace: {}", cargo_reason(&out.stderr, &tree, &sentinel))));
        }
        let meta: serde_json::Value = match serde_json::from_slice(&out.stdout) {
            Ok(m) => m,
            Err(e) => return Ok(Some(format!("commit {commit}: cargo's metadata does not read: {e}"))),
        };
        let base = PathBuf::from(meta["workspace_root"].as_str().unwrap_or_default());
        // Everything cargo read must lie in the commit's tree: its workspace root, every package's
        // manifest, every path dependency (a path out of the tree reads a file the history does not
        // hold).
        let inside = |p: &Path| p.canonicalize().ok().zip(tree.canonicalize().ok()).is_some_and(|(p, t)| p.starts_with(t));
        if base.canonicalize().ok() != tree.canonicalize().ok() {
            return Ok(Some(format!("commit {commit}: cargo names a workspace root outside the commit's tree")));
        }
        for pkg in meta["packages"].as_array().into_iter().flatten() {
            let name = pkg["name"].as_str().unwrap_or_default();
            if !inside(Path::new(pkg["manifest_path"].as_str().unwrap_or_default())) {
                return Ok(Some(format!("commit {commit}: the package `{name}` lies outside the commit's tree")));
            }
            for dep in pkg["dependencies"].as_array().into_iter().flatten() {
                if let Some(path) = dep["path"].as_str()
                    && !inside(Path::new(path))
                {
                    let dep_name = dep["name"].as_str().unwrap_or_default();
                    return Ok(Some(format!("commit {commit}: the package `{name}` depends on `{dep_name}` by a path outside the commit's tree")));
                }
            }
        }
        // A folder from the root, in cargo's spelling of the path it gives.
        let from_root = |p: &Path| p.strip_prefix(&base).ok().map(|d| d.to_string_lossy().replace('\\', "/"));
        let packages_of = |meta: &serde_json::Value, workspace: &str| -> Vec<inputs::Member> {
            let mut out = Vec::new();
            for pkg in meta["packages"].as_array().into_iter().flatten() {
                let manifest = PathBuf::from(pkg["manifest_path"].as_str().unwrap_or_default());
                let Some(dir) = manifest.parent().and_then(from_root) else { continue };
                let deps = pkg["dependencies"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|d| d["kind"].as_str() != Some("dev"))
                    .map(|d| inputs::Dep {
                        name: d["name"].as_str().unwrap_or_default().to_string(),
                        dir: d["path"].as_str().map(|p| from_root(Path::new(p)).unwrap_or_else(|| p.to_string())),
                        req: d["req"].as_str().unwrap_or("*").to_string(),
                    })
                    .collect();
                // Each target that goes into what ships starts from a file cargo names; its tests',
                // benches' and examples' do not.
                let sources = pkg["targets"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|t| t["kind"].as_array().is_some_and(|k| k.iter().any(|k| ["lib", "rlib", "dylib", "cdylib", "staticlib", "bin", "custom-build", "proc-macro"].contains(&k.as_str().unwrap_or_default()))))
                    .filter_map(|t| t["src_path"].as_str().map(|p| from_root(Path::new(p)).unwrap_or_else(|| p.to_string())))
                    .collect();
                let build_script = pkg["targets"].as_array().into_iter().flatten().any(|t| t["kind"].as_array().is_some_and(|k| k.iter().any(|k| k == "custom-build")));
                let features = pkg["features"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
                out.push(inputs::Member {
                    name: pkg["name"].as_str().unwrap_or_default().to_string(),
                    version: pkg["version"].as_str().unwrap_or_default().to_string(),
                    dir,
                    workspace: workspace.to_string(),
                    deps,
                    sources,
                    build_script,
                    features,
                });
            }
            out
        };
        let mut members = packages_of(&meta, "");
        // A path dependency outside the workspace's members (a fork kept in the tree, excluded from
        // the workspace) is read by cargo too, in the workspace it belongs to, so its own
        // dependencies and its inherited keys are cargo's; one cargo cannot read is its users'
        // refusal. That package alone, never its workspace's other members: cargo neither locks
        // nor builds one nothing reaches, and one of the same name and version would be taken for
        // the package the lock pins (a `[patch]` to another folder, which is refused).
        let mut unread = BTreeMap::new();
        loop {
            let known: BTreeSet<String> = members.iter().map(|m| m.dir.clone()).chain(unread.keys().cloned()).collect();
            let unknown: BTreeSet<String> = members.iter().flat_map(|m| m.deps.iter().filter_map(|d| d.dir.clone())).filter(|d| !known.contains(d)).collect();
            if unknown.is_empty() {
                break;
            }
            for dir in unknown {
                if let Some(why) = workspace_outside(&tree, &dir) {
                    unread.insert(dir, why);
                    continue;
                }
                let at = tree.join(&dir).join("Cargo.toml").display().to_string();
                let out = run(&["cargo", "metadata", "--no-deps", "--offline", "--format-version", "1", "--manifest-path", &at])?;
                let meta: Option<serde_json::Value> = out.status.success().then(|| serde_json::from_slice(&out.stdout).ok()).flatten();
                let Some(meta) = meta else {
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    // Its search for a workspace left the tree and met the one above it.
                    if stderr.contains(&sentinel.display().to_string()) {
                        unread.insert(
                            dir.clone(),
                            format!("{dir} is in no workspace of the tree (the workspaces above it pass it over and it states none of its own): cargo would look for one above the tree, which the history does not hold"),
                        );
                        continue;
                    }
                    let why = format!("cargo cannot read the package at {dir}: {}", cargo_reason(&out.stderr, &tree, &sentinel));
                    unread.insert(dir, why);
                    continue;
                };
                // What cargo read for it lies in the commit's tree too, as the root's must.
                for pkg in meta["packages"].as_array().into_iter().flatten() {
                    let name = pkg["name"].as_str().unwrap_or_default();
                    if !inside(Path::new(pkg["manifest_path"].as_str().unwrap_or_default())) {
                        return Ok(Some(format!("commit {commit}: the package `{name}` lies outside the commit's tree")));
                    }
                    for dep in pkg["dependencies"].as_array().into_iter().flatten() {
                        if let Some(path) = dep["path"].as_str()
                            && !inside(Path::new(path))
                        {
                            let dep_name = dep["name"].as_str().unwrap_or_default();
                            return Ok(Some(format!("commit {commit}: the package `{name}` depends on `{dep_name}` by a path outside the commit's tree")));
                        }
                    }
                }
                let ws = PathBuf::from(meta["workspace_root"].as_str().unwrap_or_default());
                // Its workspace lies in the tree, or what cargo read of it is no file of the history.
                let Some(workspace) = from_root(&ws).filter(|_| inside(&ws)) else {
                    unread.insert(dir.clone(), format!("cargo reads {dir} in a workspace outside the commit's tree"));
                    continue;
                };
                let found = packages_of(&meta, &workspace);
                if found.iter().all(|m| m.dir != dir) {
                    unread.insert(dir.clone(), format!("cargo names no package at {dir}"));
                }
                for m in found.into_iter().filter(|m| m.dir == dir) {
                    if !members.iter().any(|x| x.dir == m.dir) {
                        members.push(m);
                    }
                }
            }
        }
        let workspace = inputs::Workspace { root, commit, tree: &tree, members, unread };
        // The release's target as rustc configures it (`unix`, `target_os="linux"`), which a
        // dependency's platform (`[target.'cfg(windows)'.dependencies]`) is read against.
        let printed = run(&["rustc", "--print", "cfg", "--target", crate::components::TARGET])?;
        if !printed.status.success() {
            return Ok(Some(format!("commit {commit}: rustc cannot say the configuration of {}: {}", crate::components::TARGET, String::from_utf8_lossy(&printed.stderr).trim())));
        }
        let target_cfg: Vec<(String, Option<String>)> = String::from_utf8_lossy(&printed.stdout)
            .lines()
            .map(|l| match l.split_once('=') {
                Some((n, v)) => (n.to_string(), Some(v.trim_matches('"').to_string())),
                None => (l.to_string(), None),
            })
            .collect();
        for pkg in meta["packages"].as_array().into_iter().flatten() {
            let manifest = PathBuf::from(pkg["manifest_path"].as_str().unwrap_or_default());
            let Some(dir) = manifest.parent().and_then(from_root).filter(|d| d.starts_with("crates/")) else { continue };
            let name = pkg["name"].as_str().unwrap_or_default().to_string();
            let version = pkg["version"].as_str().unwrap_or_default().to_string();
            // Every bin ships, built with what its executables require (Q443), but one whose
            // features only the toolchain its package's folder names builds (Q449, ruled
            // 2026-12-08: "Not shipped"; read by the folder's toolchain file and the bin's
            // features, never by a build).
            let own_toolchain = ["rust-toolchain", "rust-toolchain.toml"].iter().any(|f| tree.join(&dir).join(f).is_file());
            // A required feature cargo can meet for a build of the bins: one cargo's metadata names
            // for the package (an optional dependency's own when no `dep:` hides it), or a
            // feature of one of its normal or build dependencies (`dep/feature`), as that
            // dependency's metadata names it for one by path, as cargo's own resolve answers for
            // one of the registry or git. A dev-dependency is in no build of the bins, nor one of
            // another platform than the release's target alone.
            let defined: BTreeSet<String> = pkg["features"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
            let dependencies: Vec<&serde_json::Value> = pkg["dependencies"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|d| d["kind"].as_str() != Some("dev"))
                .filter(|d| d["target"].as_str().is_none_or(|t| inputs::platform_holds(t, crate::components::TARGET, &target_cfg)))
                .collect();
            let named = |d: &serde_json::Value| d["rename"].as_str().or_else(|| d["name"].as_str()).unwrap_or_default().to_string();
            let defines = |f: &str| -> Result<bool, String> {
                let Some((d, feature)) = f.split_once('/') else { return Ok(defined.contains(f)) };
                let Some(dep) = dependencies.iter().find(|x| named(x) == d.trim_end_matches('?')) else { return Ok(false) };
                if let Some(path) = dep["path"].as_str() {
                    let dir = from_root(Path::new(path)).unwrap_or_default();
                    return Ok(workspace.members.iter().find(|m| m.dir == dir).is_some_and(|m| m.features.contains(feature)));
                }
                // Cargo's own word: its resolve with that feature on, offline, held to the lock.
                let spec = format!("{name}@{version}");
                let argv = ["cargo", "tree", "--offline", "--depth", "0", "-e", "normal", "--prefix", "none", "--manifest-path", root_manifest_path.as_str(), "-p", spec.as_str(), "--features", f];
                let out = resolve(&argv).map_err(|e| format!("commit {commit}: cargo tree does not run: {e}"))?;
                let why = cargo_reason(&out.stderr, &tree, &sentinel);
                match out.status.success() {
                    true => Ok(true),
                    false if why.contains("does not have that feature") || why.contains("does not contain this feature") => Ok(false),
                    false => Err(format!("commit {commit}: whether cargo builds {name}'s bins requiring `{f}` cannot be told offline: {why}")),
                }
            };
            let (mut bins, mut features, mut unshipped, mut never) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new(), BTreeMap::new());
            for t in pkg["targets"].as_array().into_iter().flatten().filter(|t| t["kind"].as_array().is_some_and(|k| k.iter().any(|k| k == "bin"))) {
                let Some(b) = t["name"].as_str() else { continue };
                let required: Vec<String> = t["required-features"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)).collect();
                let mut unmet = None;
                for f in &required {
                    match defines(f) {
                        Ok(true) => {}
                        Ok(false) => {
                            unmet = Some(f.clone());
                            break;
                        }
                        Err(why) => return Ok(Some(why)),
                    }
                }
                if let Some(f) = unmet {
                    never.insert(b.to_string(), f);
                    continue;
                }
                if own_toolchain && !required.is_empty() {
                    unshipped.insert(b.to_string());
                    continue;
                }
                bins.insert(b.to_string());
                features.extend(required);
            }
            let lib = pkg["targets"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|t| t["kind"].as_array().is_some_and(|k| k.iter().any(|k| ["lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"].contains(&k.as_str().unwrap_or_default()))))
                .and_then(|t| t["name"].as_str().map(String::from));
            let (mut inputs, mut packages) = match workspace.inputs_and_packages(&name) {
                Ok((i, p)) => (Ok(i), p),
                Err(e) => (Err(e), inputs::Packages::default()),
            };
            // A dependency's feature its executables need (`--features serde_json/preserve_order`)
            // is no feature of a member, which the lock is resolved with and its edges follow: what
            // it turns on, the lock's edges do not reach, and cargo resolves what the lock pins not
            // outside it, even under `--locked`. The builder's own build of its executables (every
            // feature it passes, crate::builder::feature_args, so a weak feature they make together
            // is on), as cargo trees it: each crate it compiles is the version's input, and one the
            // lock does not pin is refused. Read whatever the lock's walk found, so a refusal says
            // the tree's reasons beside the walk's (C-290's thirty-ninth round); a reason joins any
            // refusal already there.
            let dep_features: Vec<&String> = features.iter().filter(|f| f.contains('/')).collect();
            let refuse = |inputs: &mut Result<inputs::Inputs, String>, reason: String| {
                *inputs = Err(match &*inputs {
                    Err(earlier) => format!("{earlier}; and {reason}"),
                    Ok(_) => reason,
                });
            };
            if !dep_features.is_empty() {
                let spec = format!("{name}@{version}");
                let passed = crate::builder::feature_args(&name, &features.iter().cloned().collect::<Vec<_>>());
                let mut argv = vec!["cargo", "tree", "--offline", "--target", crate::components::TARGET, "-e", "normal,build", "--prefix", "depth", "--format", "{p}", "--manifest-path", root_manifest_path.as_str(), "-p", spec.as_str()];
                argv.extend(passed.iter().map(String::as_str));
                // The commit's own lock, none where it holds none.
                let lock_text = if commit_locked { std::fs::read_to_string(&lock_path).ok() } else { None };
                let locked: Vec<inputs::Locked> = lock_text.as_deref().and_then(|t| inputs::parse_lock(t).ok()).unwrap_or_default();
                let out = resolve(&argv)?;
                if !out.status.success() {
                    refuse(&mut inputs, format!("cargo cannot tree {name}'s executables with what they need offline: {}", cargo_reason(&out.stderr, &tree, &sentinel)));
                } else {
                    let mut unpinned: BTreeSet<String> = BTreeSet::new();
                    let mut unreached: BTreeSet<String> = BTreeSet::new();
                    let mut behind: BTreeSet<String> = BTreeSet::new();
                    let mut charged: Vec<&inputs::Locked> = Vec::new();
                    // Each line's depth first (`--prefix depth`): a node's parent is the last node
                    // one level up, and every edge is printed once, under its parent's first
                    // appearance. Each level's node: its name and version, and whether it is a
                    // package by path.
                    let mut parents: Vec<(String, String, bool)> = Vec::new();
                    for line in String::from_utf8_lossy(&out.stdout).lines() {
                        let line = line.strip_suffix(" (*)").unwrap_or(line);
                        let digits = line.bytes().take_while(u8::is_ascii_digit).count();
                        let Ok(depth) = line[..digits].parse::<usize>() else { continue };
                        let line = &line[digits..];
                        let Some((n, rest)) = line.split_once(" v") else { continue };
                        let (v, rest) = rest.split_once(' ').unwrap_or((rest, ""));
                        let rest = rest.strip_prefix("(proc-macro)").map_or(rest, str::trim_start);
                        // Each node held to a lock entry of its own kind: a package by path to one
                        // without a source (an optional dependency by path of a fork the members
                        // never turn on is in no lock), a crate of crates.io to crates.io's, any
                        // other to one of another source (of every such source, failing safe).
                        let by_path = rest.starts_with("(/");
                        // A package by path's folder from the tree's top, as cargo prints it (the
                        // parentheses around it alone taken off: a folder's own may hold some).
                        let printed: Option<std::path::PathBuf> = by_path.then(|| Path::new(rest.strip_prefix('(').and_then(|r| r.strip_suffix(')')).unwrap_or(rest)).to_path_buf());
                        let canonical = tree.canonicalize().unwrap_or_else(|_| tree.clone());
                        let folder: Option<String> = printed.as_ref().and_then(|p| p.strip_prefix(&tree).or_else(|_| p.strip_prefix(&canonical)).ok().map(|p| p.display().to_string()));
                        let shown: String = folder.clone().or_else(|| printed.as_ref().map(|p| p.display().to_string())).unwrap_or_default();
                        parents.truncate(depth);
                        // A package by path reached behind a crate of the registry or git, as the
                        // lock walk refuses one (C-290's thirty-seventh round: the same build passed
                        // with its feature spelled in a bin's `required-features`): behind a
                        // build-dependency or a proc-macro cargo compiles it a second time, and its
                        // dep-info does not follow it there.
                        if by_path && let Some((pn, pv, false)) = depth.checked_sub(1).and_then(|d| parents.get(d)) {
                            behind.insert(format!("{n} {v} ({shown}) through {pn} {pv}"));
                        }
                        parents.push((n.to_string(), v.to_string(), by_path));
                        let entries: Vec<&inputs::Locked> = locked
                            .iter()
                            .filter(|l| l.name == n && l.version == v)
                            .filter(|l| match (by_path, rest.is_empty(), l.source.as_deref()) {
                                (true, _, source) => source.is_none(),
                                (false, true, source) => source == Some(inputs::CRATES_IO),
                                (false, false, source) => source.is_some_and(|s| s != inputs::CRATES_IO),
                            })
                            .collect();
                        if entries.is_empty() {
                            unpinned.insert(if by_path { format!("{n} {v} ({shown})") } else { format!("{n} {v}") });
                        }
                        // A package by path is charged by its folder, as a package the version
                        // reads by path (its own folder among the inputs, its sources and what they
                        // name read: a fork patched in for a crate the feature reaches behind one
                        // of the registry lies in a folder another covers, its library elsewhere,
                        // or in a folder a package leaves out, its `examples/`, whose key says it is
                        // no input, C-290's thirty-sixth round); a crate by its lock entry.
                        // Judged wherever the version's inputs read, a node the lock pins or not.
                        if by_path {
                            if let (Ok(named), Some(folder)) = (inputs.as_ref(), folder)
                                && !named.0.get(&if folder.is_empty() { String::new() } else { format!("{folder}/") }).is_some_and(|v| v != inputs::LEFT_OUT)
                            {
                                unreached.insert(format!("{n} {v} ({folder})"));
                            }
                        } else {
                            charged.extend(entries);
                        }
                    }
                    // Every reason a node is refused, each said with the packages it names (C-290's
                    // thirty-eighth round: one crate the lock does not pin hid a fork behind a
                    // crate): a node may be unpinned, behind a crate and in no folder the version
                    // reads by path at once.
                    let mut why: Vec<String> = Vec::new();
                    if !unpinned.is_empty() {
                        why.push(format!(
                            "cargo builds {} that its Cargo.lock does not pin: a dependency's feature no member turns on is resolved outside the lock",
                            unpinned.into_iter().collect::<Vec<_>>().join(", ")
                        ));
                    }
                    if !behind.is_empty() {
                        why.push(format!(
                            "cargo builds a package by path through a crate of the registry or git ({}): cargo's dep-info does not follow it there, so its build's reads would go unjudged",
                            behind.into_iter().collect::<Vec<_>>().join(", ")
                        ));
                    }
                    if !unreached.is_empty() {
                        why.push(format!(
                            "cargo builds {} by path, no package its version reads by path (reached behind a crate, or by no edge of the lock from it): its sources go unread",
                            unreached.into_iter().collect::<Vec<_>>().join(", ")
                        ));
                    }
                    if !why.is_empty() {
                        refuse(&mut inputs, format!("its executables need `{}`, under which {}", dep_features.iter().map(|f| f.as_str()).collect::<Vec<_>>().join("`, `"), why.join("; and ")));
                    } else if let Ok(named) = inputs.as_mut() {
                        for l in charged {
                            named.0.entry(l.named()).or_insert_with(|| l.checksum.clone().unwrap_or_default());
                            packages.names.insert(l.name.clone());
                            packages.vendored.insert(format!("{}-{}", l.name, l.version));
                        }
                    }
                }
            }
            // Portal's library as the builder's build of its executables compiles it, cargo's own
            // resolve of that build (its features, crate::builder::feature_args, the release's
            // target, normal edges: what an executable links), held to the lock (docs/alforge-plan.md,
            // "Portal beside the executables that join its instance").
            let portal = if bins.is_empty() {
                Ok(Vec::new())
            } else {
                let spec = format!("{name}@{version}");
                let passed = crate::builder::feature_args(&name, &features.iter().cloned().collect::<Vec<_>>());
                let mut argv = vec!["cargo", "tree", "--offline", "--target", crate::components::TARGET, "-e", "normal", "--prefix", "none", "--format", "{p}|{f}", "--manifest-path", root_manifest_path.as_str(), "-p", spec.as_str()];
                argv.extend(passed.iter().map(String::as_str));
                let out = resolve(&argv)?;
                if out.status.success() {
                    Ok(portal_nodes(&String::from_utf8_lossy(&out.stdout), &tree))
                } else {
                    Err(format!("cargo cannot tree {name}'s executables offline: {}", cargo_reason(&out.stderr, &tree, &sentinel)))
                }
            };
            held.insert(name.clone(), Held { dir, name, version, bins, features, unshipped, never, lib, inputs, packages, portal });
        }
        Ok(None)
    })();
    drop(scratch_dir);
    // Whatever went wrong reading this one commit is its refusal: it never aborts a check and
    // hides the refusals of other commits.
    match result {
        Ok(Some(r)) => refusals.push(r),
        Ok(None) => {}
        Err(e) => {
            held.clear();
            refusals.push(format!("commit {commit}: its tree could not be read: {e}"));
        }
    }
    Ok(held)
}

/// Checks a manifest against the repository at `root`: its commit there and an ancestor of HEAD,
/// every component the commit holds listed at the version it states and with exactly the
/// executables it builds, nothing else listed. Every refusal is returned, in a fixed order.
/// The components a release at `commit` leaves out (docs/questions.md Q451, ruled 2026-12-09
/// "Leave them out of a release"): its root manifest's `[workspace.metadata.veredas] left-out`, a
/// list of components' names. That table is data cargo carries and no build reads, so it charges
/// no component's version ([`crate::inputs`] names the parts of the root manifest a build reads).
/// None when the key is absent; why when it is no list of names.
pub fn left_out_at(root: &Path, commit: &str) -> Result<Result<Vec<String>, String>, CheckError> {
    let Some(text) = git::show(root, commit, "Cargo.toml")? else { return Ok(Ok(Vec::new())) };
    let table: toml::Table = match toml::from_str(&text) {
        Ok(t) => t,
        Err(e) => return Ok(Err(format!("its Cargo.toml does not read: {}", e.message()))),
    };
    let value = table.get("workspace").and_then(|w| w.get("metadata")).and_then(|m| m.get("veredas")).and_then(|v| v.get("left-out"));
    let not_names = || "its `[workspace.metadata.veredas] left-out` is not a list of components' names".to_string();
    Ok(match value {
        None => Ok(Vec::new()),
        Some(toml::Value::Array(a)) => a.iter().map(|v| v.as_str().map(str::to_string).ok_or_else(not_names)).collect(),
        Some(_) => Err(not_names()),
    })
}

/// What a release at a commit lists, by name, and the names it leaves out ([`released_at`]).
pub type Released = (BTreeMap<String, Held>, Vec<String>);

/// The components a release at `commit` lists, by name, and the ones it leaves out
/// ([`left_out_at`]): every component [`components_at`] holds but those. None when the commit's
/// tree does not read (its refusal pushed). Pushed to `refusals` besides: a left-out list that
/// does not read, a name in it twice or of no component at the commit, and a left-out component a
/// listed one's version names (an input of that one's, a folder or a file, under its folder: a
/// dependency, optional or not, as C-290 charges it, or a file compiled by path, as ábaco compiles
/// core's `schema.rs`): a release lists what its components may build, failing safe where cargo
/// would build less (an optional dependency nothing turns on).
pub fn released_at(root: &Path, commit: &str, refusals: &mut Vec<String>) -> Result<Option<Released>, CheckError> {
    let before = refusals.len();
    let mut held = components_at(root, commit, refusals)?;
    if refusals.len() > before {
        return Ok(None);
    }
    let out = match left_out_at(root, commit)? {
        Ok(out) => out,
        Err(why) => {
            refusals.push(format!("commit {commit}: {why}"));
            Vec::new()
        }
    };
    let mut seen = BTreeSet::new();
    for n in &out {
        if !seen.insert(n) {
            refusals.push(format!("commit {commit} leaves `{n}` out of a release twice (`[workspace.metadata.veredas] left-out`)"));
        } else if !held.contains_key(n) {
            refusals.push(format!("commit {commit} leaves `{n}` out of a release, and it is no component there (`[workspace.metadata.veredas] left-out`)"));
        }
    }
    for h in held.values().filter(|h| !out.contains(&h.name)) {
        let Ok(named) = &h.inputs else { continue };
        for l in out.iter().filter_map(|n| held.get(n)) {
            // Every input under its folder, its folder itself said as the folder.
            let under = format!("{}/", l.dir);
            let read: Vec<&str> = named.0.iter().filter(|(k, v)| k.starts_with(&under) && v.as_str() != inputs::LEFT_OUT).map(|(k, _)| if *k == under { l.dir.as_str() } else { k.as_str() }).collect();
            if !read.is_empty() {
                refusals.push(format!(
                    "{} {}'s version names {} ({}: a dependency, optional or not, or a file compiled by path), which commit {commit} leaves out of a release (`[workspace.metadata.veredas] left-out`): a release lists what its components may build",
                    h.name,
                    h.version,
                    l.name,
                    read.join(", ")
                ));
            }
        }
    }
    held.retain(|n, _| !out.contains(n));
    Ok(Some((held, out)))
}

pub fn check(root: &Path, m: &Manifest) -> Result<Vec<String>, CheckError> {
    let mut refusals = Vec::new();
    // A shallow clone's history is cut: ancestry would be judged on what is missing (law L6
    // refuses one likewise).
    if git::text(root, &["rev-parse", "--is-shallow-repository"])?.is_some_and(|t| t.trim() == "true") {
        refusals.push("the repository is a shallow clone: its history is cut, and a release is checked against the whole of it".to_string());
        return Ok(refusals);
    }
    // A release names its commit by SHA-1's 40 characters; in a repository of other ids such a
    // string would be read as a ref or a prefix.
    let format = git::text(root, &["rev-parse", "--show-object-format"])?.map(|t| t.trim().to_string());
    if format.as_deref() != Some("sha1") {
        refusals.push(format!("the repository names its objects by {}, not sha1: a release's commit is a SHA-1 id", format.unwrap_or_else(|| "an unknown format".into())));
        return Ok(refusals);
    }
    let c = &m.commit;
    match git::text(root, &["cat-file", "-t", c])?.map(|t| t.trim().to_string()) {
        None => {
            refusals.push(format!("commit {c} is not in the repository"));
            return Ok(refusals);
        }
        Some(kind) if kind != "commit" => {
            refusals.push(format!("{c} names a {kind}, not a commit: a release names the commit itself"));
            return Ok(refusals);
        }
        Some(_) => {}
    }
    if !git::is_commit_id(root, c)? {
        refusals.push(format!("{c} is not a commit's own id: a release names the commit itself"));
        return Ok(refusals);
    }
    if git::run(root, &["merge-base", "--is-ancestor", c, "HEAD"])?.is_none() {
        refusals.push(format!("commit {c} is not an ancestor of HEAD: a release is cut from the history it is committed in"));
    }
    let Some((held, out)) = released_at(root, c, &mut refusals)? else {
        // The tree did not read: its refusal says why, and no component is judged against it.
        return Ok(refusals);
    };
    // What the manifest leaves out is what its commit states (docs/questions.md Q451); a commit
    // whose list does not read has said so already.
    let said = |l: &[String]| if l.is_empty() { "none".to_string() } else { l.join(", ") };
    let list_reads = left_out_at(root, c)?.is_ok();
    let mut stated = m.left_out.clone();
    stated.sort();
    let mut at = out.clone();
    at.sort();
    at.dedup();
    if list_reads && stated != at {
        refusals.push(format!(
            "the manifest leaves out {}, and commit {c}'s `[workspace.metadata.veredas] left-out` {}: a release leaves out what its commit states",
            said(&stated),
            said(&at)
        ));
    }
    for h in held.values() {
        if !m.components.iter().any(|x| x.name == h.name) {
            refusals.push(format!("{} {} is a component at {c} and the manifest leaves it out", h.name, h.version));
        }
    }
    for x in &m.components {
        if out.contains(&x.name) {
            refusals.push(format!("{} is left out of a release at {c} (`[workspace.metadata.veredas] left-out`) and the manifest lists it", x.name));
            continue;
        }
        let Some(h) = held.get(&x.name) else {
            refusals.push(format!("{} is no component at {c}", x.name));
            continue;
        };
        if h.version != x.version.to_string() {
            refusals.push(format!("{} is {} at {c}, not {}", x.name, h.version, x.version));
        }
        let listed: BTreeSet<String> = x.bins.iter().cloned().collect();
        for b in h.bins.difference(&listed) {
            refusals.push(format!("{} builds `{b}` at {c} and the manifest does not ship it", x.name));
        }
        for b in listed.difference(&h.bins) {
            if let Some(f) = h.never.get(b) {
                refusals.push(format!("{}'s `{b}` requires `{f}`, which the package does not define: cargo builds it never at {c}", x.name));
            } else if h.unshipped.contains(b) {
                refusals.push(format!("{}'s `{b}` needs a feature only the toolchain its folder names builds at {c}: a release does not ship it (docs/questions.md Q449)", x.name));
            } else {
                refusals.push(format!("{} builds no `{b}` at {c}", x.name));
            }
        }
    }
    Ok(refusals)
}

/// Checks manifests against each other: a component's version names its build's inputs
/// ([`crate::inputs`], docs/questions.md Q441), so two releases pinning one version must hold the
/// same inputs for it at their commits; each difference is named.
pub fn check_together(root: &Path, all: &[(PathBuf, Manifest)]) -> Result<Vec<String>, CheckError> {
    let mut refusals = Vec::new();
    // (name, version) -> the first release seen pinning it, with its inputs there.
    let mut first: BTreeMap<(String, String), (String, Result<Inputs, String>)> = BTreeMap::new();
    for (_, m) in all {
        // A manifest whose commit is no commit here is `check`'s to refuse; it pins no tree.
        if !git::is_commit_id(root, &m.commit)? {
            continue;
        }
        let mut unread = Vec::new();
        let held = components_at(root, &m.commit, &mut unread)?;
        if !unread.is_empty() {
            // A tree that did not read pins nothing: `check` says why, and no other release is
            // charged with a difference against it.
            continue;
        }
        for x in &m.components {
            // Only a true pin names a tree: a component absent at the commit, or there at another
            // version, is `check`'s refusal and charges no other release.
            let Some(h) = held.get(&x.name).filter(|h| h.version == x.version.to_string()) else { continue };
            let key = (x.name.clone(), x.version.to_string());
            match first.get(&key) {
                // A first pin whose inputs do not read gives way to the next that does, so it
                // hides no conflict between later ones.
                Some((other, Err(why))) => {
                    let said = format!("{} {} is pinned by releases {other} and {}, and its build inputs at {other}'s commit do not read: {why}", x.name, x.version, m.release);
                    let own = h.inputs.as_ref().err().map(|own| format!("{} {} is pinned by releases {other} and {}, and its build inputs at {}'s commit do not read: {own}", x.name, x.version, m.release, m.release));
                    refusals.push(said);
                    // This one's own reason said too: no unread pin hides another's.
                    match own {
                        Some(own) => refusals.push(own),
                        None => {
                            first.insert(key, (m.release.to_string(), h.inputs.clone()));
                        }
                    }
                }
                None => {
                    first.insert(key, (m.release.to_string(), h.inputs.clone()));
                }
                Some((other, Ok(a))) => match &h.inputs {
                    Ok(b) => {
                        let differ = a.differ(b);
                        if !differ.is_empty() {
                            refusals.push(format!(
                                "{} {} is pinned by releases {other} and {} at different build inputs ({}): a version names everything its build reads",
                                x.name,
                                x.version,
                                m.release,
                                differ.join(", ")
                            ));
                        }
                    }
                    Err(why) => refusals.push(format!("{} {} is pinned by releases {other} and {}, and its build inputs at {}'s commit do not read: {why}", x.name, x.version, m.release, m.release)),
                },
            }
        }
    }
    Ok(refusals)
}

/// Reads every manifest of a releases folder (`<release>.toml`): the manifests that read, and a
/// refusal for every file that does not or is named after another release than its own, so a
/// caller judges the rest and says every refusal. A folder that is not there holds none.
pub fn load_dir(dir: &Path) -> (Vec<(PathBuf, Manifest)>, Vec<String>) {
    let mut out = Vec::new();
    let mut refusals = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (out, refusals),
        Err(e) => return (out, vec![format!("{}: {e}", dir.display())]),
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for p in paths {
        if p.extension().and_then(|e| e.to_str()) != Some("toml") {
            refusals.push(format!("{}: a releases folder holds manifests (`<release>.toml`) alone", p.display()));
            continue;
        }
        match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| load(&t).map_err(|e| e.to_string())) {
            Ok(m) => {
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
                if stem != m.release.to_string() {
                    refusals.push(format!("{}: the file is named `{stem}.toml`, not after its release {}", p.display(), m.release));
                }
                out.push((p, m));
            }
            Err(e) => refusals.push(format!("{}: {e}", p.display())),
        }
    }
    (out, refusals)
}

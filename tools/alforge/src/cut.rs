//! The cut (docs/alforge-plan.md, "How a release is cut"): from HEAD of a clean tree, the whole
//! suite run, the executables built in the builder machine, the bundle assembled and packed, then
//! extracted again, its sums checked and its bench and supervisão run together on its plant; only
//! then is the manifest written, and checked against the repository like any other.

use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use thiserror::Error;

use crate::builder;
use crate::bundle;
use crate::git;
use crate::inputs;
use crate::machine::{Recipe, RecipeError};
use crate::manifest::{self, CheckError, Manifest};
use crate::together::{self, Report};
use crate::vm::{self, VmError};

pub const TOGETHER: &str = "the bundle's bench and supervisão on its plant";
/// The commit's own gate (contract C-300): it builds a selection's tests, runs those the runner's
/// file (`.config/nextest.toml`) puts in no test group with no lock, then the grouped ones behind
/// the suite's lock, both passes always, its exit code the build's or the first failing pass's.
pub const GATE: &str = "tools/gate.sh";
/// The whole suite as a real cut runs it, through the commit's gate.
pub const SUITE: &str = "tools/gate.sh --workspace --profile default";
/// Each component's own tests, built alone as its executables are (docs/questions.md Q444).
pub const ALONE: &str = "tools/gate.sh -p <component>@<version> --profile default --features <what its executables need>, each component alone";
/// What a trial cut states it did not run: a cut whose manifest is never committed.
pub const NOT_RUN: &str = "not run: a trial cut";

#[derive(Debug, Error)]
pub enum CutError {
    #[error("{0}")]
    Refused(String),
    #[error(transparent)]
    Vm(#[from] VmError),
    #[error(transparent)]
    Recipe(#[from] RecipeError),
    #[error(transparent)]
    Check(#[from] CheckError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub struct Options {
    pub release: semver::Version,
    /// Where the manifest is written (`releases/` of the repository for a real cut).
    pub out: PathBuf,
    /// Where the build, the bundle and the run's copies are made.
    pub work: PathBuf,
    /// Run the whole suite at the commit first (a real cut); a trial cut states it did not.
    pub run_suite: bool,
}

pub struct Cut {
    pub manifest: Manifest,
    pub manifest_path: PathBuf,
    pub bundle: PathBuf,
    /// The bundle extracted, as the run used it.
    pub extracted: PathBuf,
    pub report: Report,
}

fn refused(what: impl Into<String>) -> CutError {
    CutError::Refused(what.into())
}

/// Why the ICU a staged Qt loads (`libicuuc.so.<major>` in `lib`) is not the one the recipe names
/// (`[builder.qt] icu`, which the component list names), or none when they agree: a major version
/// apart, one staged and none named, or one named and none staged.
pub fn icu_differs(named: Option<&str>, lib: &Path) -> Option<String> {
    let staged: Option<String> = std::fs::read_dir(lib).ok().and_then(|d| {
        d.filter_map(|e| e.ok()).filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_prefix("libicuuc.so.")).map(|m| m.split('.').next().unwrap_or(m).to_string())).min()
    });
    let major = named.map(|v| v.split('.').next().unwrap_or(v).to_string());
    match (major, staged) {
        (Some(m), Some(s)) if m == s => None,
        (None, None) => None,
        (Some(_), Some(s)) => Some(format!("the staged Qt loads ICU {s} and the recipe names ICU {} (`[builder.qt] icu`): the component list would name another", named.unwrap_or_default())),
        (None, Some(s)) => Some(format!("the staged Qt loads ICU {s}, which the recipe names not (`[builder.qt] icu`): the component list would not name it")),
        (Some(_), None) => Some(format!("the recipe names ICU {} (`[builder.qt] icu`), which the staged Qt does not load", named.unwrap_or_default())),
    }
}

/// The manifest's text for a cut leaving nothing out, keys in the reference's order.
pub fn manifest_text(release: &semver::Version, commit: &str, target: &str, toolchain: &str, components: &[(String, String, Vec<String>)], suite: &str) -> String {
    manifest_text_leaving_out(release, commit, target, toolchain, components, &[], suite)
}

/// The manifest's text for a cut, the components the commit leaves out named (`left-out`, docs/
/// questions.md Q451; no key when none), keys in the reference's order.
pub fn manifest_text_leaving_out(release: &semver::Version, commit: &str, target: &str, toolchain: &str, components: &[(String, String, Vec<String>)], left_out: &[String], suite: &str) -> String {
    let mut t = format!(
        "# A suite release (docs/alforge-plan.md), written by `alforge cut`.\nformat = \"veredas-release\"\nversion = 1\nrelease = \"{release}\"\ncommit = \"{commit}\"\ntarget = \"{target}\"\ntoolchain = \"{toolchain}\"\n"
    );
    if !left_out.is_empty() {
        let list: Vec<String> = left_out.iter().map(|n| format!("\"{n}\"")).collect();
        t.push_str(&format!("left-out = [{}]\n", list.join(", ")));
    }
    for (name, version, bins) in components {
        t.push_str(&format!("\n[[component]]\nname = \"{name}\"\nversion = \"{version}\"\n"));
        if !bins.is_empty() {
            let list: Vec<String> = bins.iter().map(|b| format!("\"{b}\"")).collect();
            t.push_str(&format!("bins = [{}]\n", list.join(", ")));
        }
    }
    t.push_str(&format!("\n[tested]\nsuite = \"{suite}\"\ntogether = \"{TOGETHER}\"\n"));
    t
}

/// The suite's command as the cut runs it: `argv` in `root`, its temporary files in `tmp`, and every
/// variable of `env` that would steer what cargo builds or nextest runs removed (`NEXTEST_*`,
/// `CARGO_*` but `CARGO_HOME`, `RUSTFLAGS`, `RUSTDOCFLAGS`, `RUSTC*`, `RUSTUP_TOOLCHAIN`): the
/// whole suite of the default profile, whatever the caller's shell holds.
pub fn suite_command(root: &Path, tmp: &Path, argv: &[&str], env: impl Iterator<Item = (std::ffi::OsString, std::ffi::OsString)>) -> Command {
    // The child's environment is `env` alone, the steering variables left out: what it runs does not
    // depend on anything else the calling process holds.
    let mut c = Command::new(argv[0]);
    c.args(&argv[1..]).current_dir(root).env_clear();
    for (k, v) in env {
        // A name that is not UTF-8 steers nothing of cargo's: it is passed on as it is.
        let k_text = k.to_string_lossy().into_owned();
        let k = k_text.as_str();
        let steers = k.starts_with("NEXTEST_")
            || (k.starts_with("CARGO_") && k != "CARGO_HOME")
            || k == "RUSTFLAGS"
            || k == "RUSTDOCFLAGS"
            || k.starts_with("RUSTC")
            || k == "RUSTUP_TOOLCHAIN"
            || k == "TMPDIR";
        if !steers {
            c.env(k, v);
        }
    }
    c.env("TMPDIR", tmp);
    c
}

/// What `rustc --version` prints in `root` under the suite's own environment ([`suite_command`]):
/// the toolchain the suite runs with, which the manifest names and the builder installs.
pub fn suite_rustc(root: &Path, tmp: &Path, env: impl Iterator<Item = (std::ffi::OsString, std::ffi::OsString)>) -> Result<String, VmError> {
    let out = suite_command(root, tmp, &["rustc", "--version"], env)
        .output()
        .map_err(|source| VmError::Spawn { program: "rustc --version".into(), source })?;
    if !out.status.success() {
        return Err(VmError::Failed { program: "rustc --version".into(), status: out.status.to_string(), stderr: String::from_utf8_lossy(&out.stderr).into_owned() });
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Why the working tree at `root` is not exactly `commit`, or `None`: HEAD moved, a tracked file
/// changed, an untracked file stands (whatever `status.showUntrackedFiles` says), a file is ignored
/// by a rule the commit does not hold, a file is marked so git does not look at it
/// (`--assume-unchanged`, `--skip-worktree`), or a file's bytes are not the commit's though git's
/// filters read it as the same (a CRLF copy under `text=auto eol=lf`, once added).
pub fn differs_from(root: &Path, commit: &str) -> Result<Option<String>, git::GitError> {
    let head = git::text(root, &["rev-parse", "HEAD"])?.map(|t| t.trim().to_string());
    if head.as_deref() != Some(commit) {
        return Ok(Some(format!("HEAD is {}, not {commit}: a release is cut from one commit", head.unwrap_or_default())));
    }
    // `core.fileMode=true`: a mode the commit does not hold counts, whatever the repository says.
    let dirty = git::text(root, &["-c", "core.fileMode=true", "status", "--porcelain", "--untracked-files=all", "--ignore-submodules=none"])?.unwrap_or_default();
    if !dirty.trim().is_empty() {
        return Ok(Some(format!("the tree differs from HEAD ({commit}); a release is cut from a commit:\n{dirty}")));
    }
    // An ignored file the commit does not ignore (by `.git/info/exclude`, a global excludes file or
    // a `.gitignore` git does not track) is a file of this tree the commit is not.
    let ignored = git::run(root, &["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory"])?.unwrap_or_default();
    let mut stray = Vec::new();
    if !ignored.is_empty() {
        // `--stdin -z`: every path and every rule's source as it is, never quoted, whatever letters or
        // colons it holds; four fields a path: the source, the line, the pattern, the path.
        let rules = git::run_with_input(root, &["check-ignore", "--stdin", "-z", "-v", "--non-matching", "--no-index"], &ignored)?.unwrap_or_default();
        let fields: Vec<String> = rules.split(|b| *b == 0).map(|f| String::from_utf8_lossy(f).into_owned()).collect();
        let mut records: Vec<(String, String)> = Vec::new();
        for rec in fields.chunks(4).filter(|r| r.len() == 4) {
            let (source, path) = (rec[0].clone(), rec[3].clone());
            // A folder no rule names as a folder holds files the rules ignore one by one (`*.user`):
            // each of them is judged instead.
            if source.is_empty() && path.ends_with('/') {
                let inner = git::run(root, &["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--", &path])?.unwrap_or_default();
                if !inner.is_empty() {
                    let more = git::run_with_input(root, &["check-ignore", "--stdin", "-z", "-v", "--non-matching", "--no-index"], &inner)?.unwrap_or_default();
                    let f: Vec<String> = more.split(|b| *b == 0).map(|x| String::from_utf8_lossy(x).into_owned()).collect();
                    records.extend(f.chunks(4).filter(|r| r.len() == 4).map(|r| (r[0].clone(), r[3].clone())));
                    continue;
                }
            }
            records.push((source, path));
        }
        for (source, path) in &records {
            let (source, path) = (source, path);
            let tracked = source.ends_with(".gitignore") && git::run(root, &["ls-files", "--error-unmatch", "--", source])?.is_some();
            if !tracked {
                stray.push(format!("{path} (ignored by {})", if source.is_empty() { "no rule git names" } else { source }));
            }
        }
    }
    if !stray.is_empty() {
        return Ok(Some(format!("files are ignored by rules the commit does not hold, so the tree is not HEAD's:\n{}", stray.join("\n"))));
    }
    let flagged: Vec<String> = git::text(root, &["ls-files", "-v"])?
        .unwrap_or_default()
        .lines()
        .filter(|l| l.chars().next().is_some_and(|t| t.is_ascii_lowercase() || t == 'S'))
        .map(String::from)
        .collect();
    if !flagged.is_empty() {
        return Ok(Some(format!("files are marked for git not to look at them, so the tree is not known to be HEAD's:\n{}", flagged.join("\n"))));
    }
    // Each file the commit holds, read as it lies with no filter of git's (`git status` and the
    // index read a working copy through the repository's `.gitattributes`, and a CRLF copy of an LF
    // file counts as clean once added), hashed as git hashes a blob, held to the commit's: the
    // suite and the tests alone run on these bytes, the builder builds the commit's.
    let sha256 = git::text(root, &["rev-parse", "--show-object-format"])?.is_some_and(|f| f.trim() == "sha256");
    let listing = git::run(root, &["ls-tree", "-r", "-z", "--full-tree", commit])?.unwrap_or_default();
    let mut other = Vec::new();
    for entry in listing.split(|b| *b == 0).filter(|e| !e.is_empty()) {
        let Some(tab) = entry.iter().position(|b| *b == b'\t') else { continue };
        let head = String::from_utf8_lossy(&entry[..tab]).into_owned();
        let path = &entry[tab + 1..];
        let fields: Vec<&str> = head.split(' ').collect();
        // A link or a submodule is no file's bytes (a link is refused at the export).
        let [mode, "blob", id] = fields.as_slice() else { continue };
        if *mode == "120000" {
            continue;
        }
        let file = root.join(std::ffi::OsStr::from_bytes(path));
        let Ok(bytes) = std::fs::read(&file) else { continue };
        let header = format!("blob {}\0", bytes.len());
        let found: String = if sha256 {
            use sha2::Digest;
            let mut h = sha2::Sha256::new();
            h.update(header.as_bytes());
            h.update(&bytes);
            h.finalize().iter().map(|b| format!("{b:02x}")).collect()
        } else {
            use sha1::Digest;
            let mut h = sha1::Sha1::new();
            h.update(header.as_bytes());
            h.update(&bytes);
            h.finalize().iter().map(|b| format!("{b:02x}")).collect()
        };
        if found != *id {
            other.push(String::from_utf8_lossy(path).into_owned());
        }
    }
    if !other.is_empty() {
        return Ok(Some(format!("files hold other bytes than HEAD's though git's filters read them as the same (a line ending `.gitattributes` converts), so the suite would test what the builder does not build:\n{}", other.join("\n"))));
    }
    Ok(None)
}

/// Why cargo, run in `root`, would build other than the commit says by its configuration, one line
/// a finding: every file cargo reads there (`.cargo/config` or else `.cargo/config.toml` in `root`
/// and in each folder above it, then in `cargo_home`: `config` alone where both lie, as cargo reads
/// them), and every file one of them includes, holding a table under `target.<x>` (cargo takes each
/// for a `links` override: what a build script would link, given instead, as portal's engine is in
/// development builds, docs/portal-plan.md C-104), a `[patch]` naming a crate or a non-empty
/// `paths` (a crate's source in place of the one the lock names), or a `[source]` replacing one
/// (`replace-with`) or stating a place of crates.io's own (`[source.crates-io]` with a `registry`,
/// `local-registry`, `directory` or `git`). A file that does not read is named too. Empty when
/// none does.
pub fn cargo_overrides(root: &Path, cargo_home: Option<&Path>) -> Vec<String> {
    cargo_overrides_of(root, cargo_home, true)
}

/// [`cargo_overrides`], the tables under `target.<x>` named only when `links` is set: a reading of a
/// commit (C-290's) runs no build script, which alone such a table steers.
pub fn cargo_overrides_of(root: &Path, cargo_home: Option<&Path>, links: bool) -> Vec<String> {
    let mut out = Vec::new();
    let start = match root.canonicalize() {
        Ok(p) => p,
        Err(e) => return vec![format!("{}: {e}", root.display())],
    };
    // Cargo's own order: the deepest folder first, the home last; in a folder holding both `config`
    // and `config.toml`, cargo reads `config` alone (and warns).
    let pick = |d: &Path| if d.join("config").exists() { d.join("config") } else { d.join("config.toml") };
    let mut files: std::collections::VecDeque<PathBuf> = start.ancestors().map(|d| pick(&d.join(".cargo"))).collect();
    if let Some(home) = cargo_home {
        files.push_back(pick(home));
    }
    let mut seen = std::collections::BTreeSet::new();
    while let Some(file) = files.pop_front() {
        // A file that is there is read, behind a link included; a link to nothing is no file.
        let text = match std::fs::read_to_string(&file) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                out.push(format!("{}: {e}", file.display()));
                continue;
            }
        };
        // The home may be a folder's `.cargo` too, and a file may include itself: each read once.
        if !seen.insert(file.canonicalize().unwrap_or_else(|_| file.clone())) {
            continue;
        }
        let shown = file.display();
        let table: toml::Table = match toml::from_str(&text) {
            Ok(t) => t,
            Err(e) => {
                out.push(format!("{shown} does not read as cargo's configuration: {}", e.message()));
                continue;
            }
        };
        if let Some(targets) = table.get("target").and_then(toml::Value::as_table).filter(|_| links) {
            for (t, v) in targets {
                for (k, kv) in v.as_table().into_iter().flatten() {
                    if kv.is_table() {
                        out.push(format!("{shown}: `[target.{t}.{k}]` gives what the build script linking `{k}` would link (a `links` override)"));
                    }
                }
            }
        }
        // Each where it puts something in place: a `[patch]` naming a crate, `paths` naming a folder,
        // a `[source]` replacing one (`replace-with`) or giving crates.io a place of its own (cargo
        // knows `crates-io` by that name before it reads a configuration, so a location stated
        // under it moves crates.io); a table or a list that names nothing, or a source of another
        // name only defined, puts nothing anywhere.
        if table.get("patch").is_some_and(|p| p.as_table().is_none_or(|t| t.values().any(|v| v.as_table().is_none_or(|c| !c.is_empty())))) {
            out.push(format!("{shown}: `[patch]` puts other sources in place of crates the lock names"));
        }
        if table.get("paths").is_some_and(|p| p.as_array().is_none_or(|a| !a.is_empty())) {
            out.push(format!("{shown}: `paths` puts local folders in place of crates the lock names"));
        }
        let moves_crates_io = |t: &toml::Table| t.get("crates-io").and_then(toml::Value::as_table).is_some_and(|c| ["registry", "local-registry", "directory", "git"].iter().any(|k| c.contains_key(*k)));
        if table.get("source").is_some_and(|s| s.as_table().is_none_or(|t| moves_crates_io(t) || t.values().any(|v| v.as_table().is_none_or(|v| v.contains_key("replace-with"))))) {
            out.push(format!("{shown}: `[source]` puts other sources in place of where crates come from"));
        }
        // An included file is read as the including one is, its path relative to that one's folder
        // (cargo's `include`: a list of paths or of `{ path, optional }` tables), before the rest.
        let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
        let includes: Vec<&toml::Value> = match table.get("include") {
            Some(toml::Value::Array(a)) => a.iter().collect(),
            Some(v) => vec![v],
            None => Vec::new(),
        };
        for i in includes.into_iter().rev() {
            let path = match i {
                toml::Value::String(p) => Some(p.as_str()),
                toml::Value::Table(t) => t.get("path").and_then(toml::Value::as_str),
                _ => None,
            };
            match path {
                Some(p) => files.push_front(dir.join(p)),
                None => out.push(format!("{shown}: an `include` that names no file")),
            }
        }
    }
    out
}

/// The cargo home the suite's cargo reads: `CARGO_HOME` as the suite's environment keeps it
/// ([`suite_command`]), else `.cargo` in the home folder.
pub fn cargo_home() -> Option<PathBuf> {
    std::env::var_os("CARGO_HOME").filter(|h| !h.is_empty()).map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo")))
}

/// The cut once the builder handed its executables back (`built`): the builder's toolchain held to
/// the one the suite ran with (`rustc`), the bundle `name` assembled from the executables (each held
/// to the tester machine's libraries, [`bundle::assemble`]) with the component list `sbom`, packed
/// in `work` with the list beside it, then extracted again and checked against its sums
/// ([`unpack_checked`]). Hands back the archive and the extracted bundle.
#[allow(clippy::too_many_arguments)]
pub fn after_build(
    recipe: &Recipe,
    root: &Path,
    commit: &str,
    rustc: &str,
    built: &builder::Built,
    name: &str,
    held: &std::collections::BTreeMap<String, manifest::Held>,
    text: &str,
    sbom: &str,
    work: &Path,
) -> Result<(PathBuf, PathBuf), CutError> {
    if built.toolchain != rustc {
        return Err(refused(format!("the builder ran `{}`, the suite was tested with `{rustc}`", built.toolchain)));
    }
    // What each executable's compilation read (cargo's dep-info for it, `deps/<bin>.d`) lies in
    // what its component's version names: a file outside would ship a change under the same
    // version (docs/questions.md Q441).
    // A component that ships no executable is held to them by its library's build.
    let mut outside = Vec::new();
    for h in held.values() {
        let built_here: Vec<(String, String)> = if !h.bins.is_empty() {
            h.bins.iter().map(|b| (format!("{b}.d"), format!("`{b}`"))).collect()
        } else {
            h.lib.iter().map(|l| (format!("lib{l}.d"), "the library".to_string())).collect()
        };
        for (file, what) in built_here {
            let d = built.out.join("deps").join(&file);
            let info = std::fs::read_to_string(&d).map_err(|e| refused(format!("the build left no dep-info for {what} of {} ({}: {e})", h.name, d.display())))?;
            let inputs = h.inputs.as_ref().map_err(|why| refused(format!("{}'s build inputs do not read: {why}", h.name)))?;
            for p in inputs::read_outside(&info, builder::SRC, builder::VENDOR, inputs, &h.packages) {
                outside.push(format!("{what} of {} read {p}, which its version does not name", h.name));
            }
        }
    }
    // What every process of each build opened to read, but cargo's own (docs/questions.md Q448):
    // a unit cargo compiled in an earlier component's build and reused is judged in that one's.
    for h in held.values().filter(|h| !h.bins.is_empty() || h.lib.is_some()) {
        let file = built.out.join("trace").join(format!("{}.trace", h.name));
        let log = std::fs::read(&file).map_err(|e| refused(format!("the build left no trace for {} ({}: {e})", h.name, file.display())))?;
        let inputs = h.inputs.as_ref().map_err(|why| refused(format!("{}'s build inputs do not read: {why}", h.name)))?;
        let reads = crate::trace::reads(&String::from_utf8_lossy(&log), builder::SRC);
        for p in crate::trace::outside(&reads, builder::SRC, builder::VENDOR, inputs, &h.packages) {
            outside.push(format!("the build of {}: {p}, which its version does not name", h.name));
        }
    }
    if !outside.is_empty() {
        return Err(refused(outside.join("\n")));
    }
    // What the release carries of its licences (crate::licences, Q35): the component list's every
    // entry, the vendored crates' files the build kept, Qt's and KDDockWidgets' texts.
    let folders = recipe.builder.qt.as_ref().and_then(|q| builder::qt_folders(q).ok());
    let kdd_doc = folders.as_ref().map(|(_, deps)| deps.join("share/doc/KDDockWidgets-qt6"));
    // Qt's own SPDX documents of the modules the staged window loads (docs/questions.md Q450).
    let qt_docs = match &folders {
        Some((qt, _)) if built.out.join("qt").is_dir() => crate::licences::qt_documents(&qt.join("sbom"), &built.out.join("qt"))?,
        _ => Vec::new(),
    };
    // The ICU the staged Qt loads is the one the recipe names, as the component list says
    // (C-295's twelfth round).
    if let Some(q) = recipe.builder.qt.as_ref()
        && built.out.join("qt").is_dir()
        && let Some(why) = icu_differs(q.icu.as_deref(), &built.out.join("qt/lib"))
    {
        return Err(refused(why));
    }
    // And the text of every licence those documents name, from Qt's source archives and ICU's
    // release (Q450, ruled 2026-12-08 "Every licence text"), fetched before the build, or as a
    // document states it itself (Chromium's parts', in Qt WebEngine's).
    let qt_texts = match recipe.builder.qt.as_ref() {
        Some(q) if !qt_docs.is_empty() => {
            let texts = crate::cache::qt_licence_texts(q)?;
            let stated = work.join("qt-stated");
            let _ = std::fs::remove_dir_all(&stated);
            crate::licences::qt_texts(&qt_docs, &texts, &stated).map_err(refused)?
        }
        _ => Vec::new(),
    };
    let _ = std::fs::remove_dir_all(built.out.join("licenses"));
    crate::licences::assemble(sbom, root, commit, &work.join("vendored-licences"), kdd_doc.as_deref(), Path::new("/usr/share/common-licenses"), &qt_docs, &qt_texts, &built.out.join("licenses"))?;
    let bins: Vec<String> = held.values().flat_map(|h| h.bins.iter().cloned()).collect();
    let components: Vec<String> = held.keys().cloned().collect();
    let packed = bundle::assemble(recipe, root, commit, name, &built.out.join("bin"), &bins, &components, text, sbom, work)?;
    // The component list beside the bundle too, read without opening it.
    std::fs::write(work.join(format!("{name}.cdx.json")), sbom)?;
    let extracted = unpack_checked(&packed, &work.join("check"), name)?;
    // Portal's executable beside every executable that joins its instance, in the bundle as it
    // was extracted again (its sums held already).
    let joining: Vec<String> = joiners(held).iter().flat_map(|(h, _)| h.bins.iter().cloned()).collect();
    let missing = bundle::missing_beside(&extracted, &joining);
    if !missing.is_empty() {
        return Err(refused(missing.join("\n")));
    }
    // Qt WebEngine's runtime whole where a window loads WebEngine, and none of it elsewhere.
    let partial = bundle::webengine_faults(&extracted);
    if !partial.is_empty() {
        return Err(refused(partial.join("\n")));
    }
    Ok((packed, extracted))
}

/// The archive `packed` extracted into `check` (emptied first) and its bundle `name` there checked
/// against its own `SHA256SUMS`: every file that does not match, is missing or is not listed refused
/// by name. Hands back the extracted bundle.
pub fn unpack_checked(packed: &Path, check: &Path, name: &str) -> Result<PathBuf, CutError> {
    let _ = std::fs::remove_dir_all(check);
    std::fs::create_dir_all(check)?;
    vm::run("tar", &["-xzf", &packed.display().to_string(), "-C", &check.display().to_string()], None)?;
    let extracted = check.join(name);
    let wrong = bundle::verify_sums(&extracted)?;
    if !wrong.is_empty() {
        return Err(refused(format!("the packed bundle does not match its sums:\n{}", wrong.join("\n"))));
    }
    Ok(extracted)
}

/// The manifest written once the components are built: the one planned before the build, read back
/// and checked against the repository again (a HEAD that left the commit's history meanwhile is
/// refused). Every bin ships, built with the features its executables need (docs/questions.md
/// Q443), or the builder refused the build.
pub fn as_built(root: &Path, release: &semver::Version, text: &str) -> Result<Manifest, CutError> {
    let manifest = manifest::load(text).map_err(|e| refused(format!("the manifest to be written does not read back: {e}")))?;
    let against = manifest::check(root, &manifest)?;
    if !against.is_empty() {
        return Err(refused(format!("release {release} would not check as built:\n{}", against.join("\n"))));
    }
    Ok(manifest)
}

/// Portal's component, and its executable, which serves a project's shared instance.
pub const PORTAL: &str = "veredas-portal";
/// Portal's feature that compiles the shared instance's client (its `shared` module,
/// `shared::open`): an executable whose build has it on can start the instance or join it.
pub const JOINS: &str = "peer";

/// The components of `held` whose executables can join portal's shared instance: every one but
/// portal whose executables' build compiles a `veredas-portal` with [`JOINS`] on, with those
/// packages (docs/alforge-plan.md, "Portal beside the executables that join its instance").
pub fn joiners(held: &std::collections::BTreeMap<String, manifest::Held>) -> Vec<(&manifest::Held, Vec<&manifest::Linked>)> {
    held.values()
        .filter(|h| h.name != PORTAL)
        .filter_map(|h| {
            let linked: Vec<&manifest::Linked> = h.portal.as_ref().ok()?.iter().filter(|l| l.features.contains(JOINS)).collect();
            (!linked.is_empty()).then_some((h, linked))
        })
        .collect()
}

/// `items` said as a list: `a`, `a and b`, `a, b and c`.
fn said(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// A release holds portal's executable of its own release beside every executable that can join
/// portal's shared instance (the plan's decisions log of 2026-12-09, point 5; docs/alforge-plan.md,
/// "Portal beside the executables that join its instance"): what `held` (a release at `commit` of
/// `root`, `left_out` aside) holds of it said in one line, or every refusal at once, each naming
/// the joining component and its executables.
pub fn portal_beside_joiners(root: &Path, commit: &str, held: &std::collections::BTreeMap<String, manifest::Held>, left_out: &[String]) -> Result<String, CutError> {
    // What cargo could not resolve leaves the joiners untold.
    let untold: Vec<String> = held.values().filter_map(|h| h.portal.as_ref().err().map(|why| format!("whether {}'s executables join portal's shared instance cannot be told: {why}", h.name))).collect();
    if !untold.is_empty() {
        return Err(refused(untold.join("\n")));
    }
    let portal = held.get(PORTAL);
    // The release's portal defines the feature that compiles the client, or no joiner can be told.
    if let Some(p) = portal {
        let file = format!("{}/Cargo.toml", p.dir);
        let text = git::show(root, commit, &file).map_err(|e| refused(e.to_string()))?.unwrap_or_default();
        let defined = toml::from_str::<toml::Table>(&text).ok().and_then(|t| t.get("features").and_then(|f| f.as_table()).map(|f| f.contains_key(JOINS))).unwrap_or(false);
        if !defined {
            return Err(refused(format!(
                "{PORTAL} {} at {commit} defines no `{JOINS}` feature, which compiles its shared instance's client (`shared::open`): which executables join the instance cannot be told",
                p.version
            )));
        }
    }
    let joining = joiners(held);
    if joining.is_empty() {
        return Ok("portal's shared instance: no executable of the release can join it".to_string());
    }
    let mut refusals = Vec::new();
    for (h, linked) in &joining {
        let bins: Vec<String> = h.bins.iter().map(|b| format!("`{b}`")).collect();
        let who = format!("{}'s {} can join portal's shared instance (its build compiles {PORTAL} with `{JOINS}`, `shared::open`), started from the `{PORTAL}` beside it", h.name, said(&bins));
        let Some(p) = portal else {
            let why = if left_out.iter().any(|l| l == PORTAL) { "the commit leaves it out" } else { "the commit holds no such component" };
            refusals.push(format!("{who}: the release holds no {PORTAL} ({why})"));
            continue;
        };
        if !p.bins.contains(PORTAL) {
            let why = if p.unshipped.contains(PORTAL) {
                "not shipped: its folder names a toolchain of its own".to_string()
            } else if let Some(f) = p.never.get(PORTAL) {
                format!("cargo never builds it: it requires `{f}`, which the package does not define")
            } else {
                "it has no such executable".to_string()
            };
            refusals.push(format!("{who}: {PORTAL} {} ships no `{PORTAL}` ({why})", p.version));
            continue;
        }
        // The release's portal is the package by path in its folder, whose version cargo reads
        // there: a joiner linking another (a fork kept in the tree, a crate of a registry or git)
        // links a portal the release does not ship, which an instance of another release refuses.
        for l in linked {
            if l.dir.as_deref() != Some(p.dir.as_str()) {
                refusals.push(format!("{who}: it links {PORTAL} {} ({}), not the release's {} ({}), the one it ships beside", l.version, l.from, p.version, p.dir));
            }
        }
    }
    if !refusals.is_empty() {
        return Err(refused(refusals.join("\n")));
    }
    let names: Vec<String> = joining.iter().flat_map(|(h, _)| h.bins.iter().map(move |b| format!("`{b}` ({})", h.name))).collect();
    let version = portal.map(|p| p.version.as_str()).unwrap_or_default();
    Ok(format!("portal's shared instance: {} can join it; `{PORTAL}` of {PORTAL} {version}, built at {commit}, ships beside them in `bin/`", said(&names)))
}

/// The commit's own gate in `root` ([`GATE`]), or the refusal of a real cut from a commit that holds
/// none: its suite runs in no other shape (contract C-300).
pub fn gate(root: &Path, commit: &str) -> Result<String, CutError> {
    let p = root.join(GATE);
    if !p.is_file() {
        return Err(refused(format!("commit {commit} holds no {GATE}: a real cut runs the suite through the commit's own gate")));
    }
    Ok(p.to_string_lossy().into_owned())
}

/// Each component's own tests at `commit` in `root`, built alone with the features its executables
/// need (docs/questions.md Q444, ruled 2026-11-26 "Alone, and tested alone"): the selection `-p
/// <component>@<version> --profile default --features ...` built first behind the engine's lock
/// (`engine`), then run through the commit's gate ([`GATE`]: its grouped tests behind the suite's
/// lock), in the suite's cleaned environment, a component with no test passing. Within one
/// component cargo unifies features as its executables' build does, its tests' own dependencies
/// added, so what ships is tested as it is built. A run that does not build or is not green
/// refuses the cut, naming the component.
pub fn tests_alone(root: &Path, tmp: &Path, commit: &str, held: &std::collections::BTreeMap<String, manifest::Held>, engine: &str) -> Result<(), CutError> {
    let gate = gate(root, commit)?;
    for h in held.values() {
        let features: Vec<String> = h.features.iter().cloned().collect();
        let spec = format!("{}@{}", h.name, h.version);
        let mut selection: Vec<String> = ["-p", spec.as_str(), "--profile", "default"].iter().map(|s| s.to_string()).collect();
        selection.extend(builder::feature_args(&h.name, &features));
        eprintln!("alforge: {}'s own tests, built alone", h.name);
        // A build that may compile the database engine holds the engine's lock, as the builder's
        // does; the gate's own build of the same selection then compiles nothing.
        let mut words: Vec<&str> = vec!["flock", engine, "cargo", "nextest", "run"];
        words.extend(selection.iter().map(String::as_str));
        words.push("--no-run");
        let built = suite_command(root, tmp, &words, std::env::vars_os()).status().map_err(|source| VmError::Spawn { program: "flock cargo nextest --no-run".into(), source })?;
        if !built.success() {
            return Err(refused(format!("{}'s own tests do not build alone at {commit} ({built}): no release is cut from it", h.name)));
        }
        let mut run: Vec<&str> = vec![gate.as_str()];
        run.extend(selection.iter().map(String::as_str));
        let status = suite_command(root, tmp, &run, std::env::vars_os()).status().map_err(|source| VmError::Spawn { program: GATE.into(), source })?;
        if !status.success() {
            return Err(refused(format!("{}'s own tests, built alone, are not green at {commit} ({status}): no release is cut from it", h.name)));
        }
    }
    Ok(())
}

/// Refuses a cut where cargo's configuration, in the tree, above it or in `CARGO_HOME`, gives the
/// suite and the components' tests another build than the commit's (portal's development engine,
/// C-104); `when` opens the refusal.
fn unconfigured(root: &Path, when: &str) -> Result<(), CutError> {
    let found = cargo_overrides(root, cargo_home().as_deref());
    if found.is_empty() {
        return Ok(());
    }
    Err(refused(format!("{when}cargo's configuration where the suite runs changes what it builds, so the suite would test what the builder does not build:\n{}", found.join("\n"))))
}

/// A cut as planned once every check it makes before anything runs has passed.
struct Planned {
    commit: String,
    recipe: Recipe,
    held: std::collections::BTreeMap<String, manifest::Held>,
    tmp: PathBuf,
    rustc: String,
    toolchain: String,
    text: String,
    sbom: String,
    target_file: PathBuf,
    /// The commit's gate, for a real cut, whose suite runs through it.
    gate: Option<String>,
    /// What the check of portal beside its joiners found ([`portal_beside_joiners`]).
    portal: String,
}

/// What a plan answers ([`plan`]): the manifest the cut would write, and what its check of portal
/// beside the executables that join its instance found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub manifest: String,
    pub portal: String,
}

/// Every check a cut makes at HEAD of `root` before anything runs: the tree, cargo's configuration
/// (a real cut's), the recipe, the components and what they leave out, the manifest checked against
/// the repository (and, for a real cut, every release already cut), the component list, the
/// licences, and a real cut's gate.
fn planned(root: &Path, o: &Options) -> Result<Planned, CutError> {
    let git_text = |args: &[&str]| -> Result<String, CutError> {
        git::text(root, args).map_err(|e| refused(e.to_string()))?.ok_or_else(|| refused(format!("git {} answered no", args.join(" "))))
    };
    let commit = git_text(&["rev-parse", "HEAD"])?.trim().to_string();
    if let Some(why) = differs_from(root, &commit).map_err(|e| refused(e.to_string()))? {
        return Err(refused(why));
    }
    // The suite and the components' tests run here: no configuration of cargo's, in the tree or
    // above it, gives them another build than the commit's.
    if o.run_suite {
        unconfigured(root, "")?;
    }
    let releases = root.join("releases");
    if !o.run_suite && o.out.canonicalize().ok().is_some_and(|out| releases.canonicalize().ok() == Some(out)) {
        return Err(refused(format!("a trial's manifest is never committed: it goes elsewhere than {}", releases.display())));
    }
    let target_file = o.out.join(format!("{}.toml", o.release));
    for f in [target_file.clone(), releases.join(format!("{}.toml", o.release))] {
        if f.exists() {
            return Err(refused(format!("{} exists: release {} is cut already", f.display(), o.release)));
        }
    }
    let folder = crate::folder_at(root, &commit)
        .map_err(|e| refused(e.to_string()))?
        .ok_or_else(|| refused(format!("commit {commit} holds no tools/alforge/maquina/maquina.toml")))?;
    let recipe_text = git::show(root, &commit, &format!("{folder}/maquina/maquina.toml"))
        .map_err(|e| refused(e.to_string()))?
        .ok_or_else(|| refused(format!("commit {commit} holds no {folder}/maquina/maquina.toml")))?;
    let recipe = Recipe::load(&recipe_text)?;
    // A recipe naming Qt names where its licences' texts come from (docs/questions.md Q450), or
    // nothing is cut: the bundle would carry Qt without them.
    if let Some(q) = &recipe.builder.qt {
        q.licence_sources().map_err(refused)?;
    }
    // Every component but the ones the commit leaves out of a release (docs/questions.md Q451),
    // none of those a listed one's build uses.
    let mut refusals = Vec::new();
    let released = manifest::released_at(root, &commit, &mut refusals)?;
    let (held, left_out) = match released {
        Some(r) if refusals.is_empty() => r,
        _ => return Err(refused(refusals.join("\n"))),
    };
    // A bundle's `bin/` holds one executable a name, and so does the tester machine's PATH: a name
    // two components build would ship one of them where the manifest names both.
    let mut builders: std::collections::BTreeMap<&str, Vec<&str>> = std::collections::BTreeMap::new();
    for h in held.values() {
        for b in &h.bins {
            builders.entry(b.as_str()).or_default().push(h.name.as_str());
        }
    }
    let shared: Vec<String> = builders
        .iter()
        .filter(|(_, by)| by.len() > 1)
        .map(|(b, by)| format!("`{b}` is an executable of {}: a bundle holds one executable a name", by.join(" and ")))
        .collect();
    if !shared.is_empty() {
        return Err(refused(shared.join("\n")));
    }
    // Each build's reads are judged by the dep-info cargo writes beside what it built
    // (`target/release/<bin>.d`, `lib<library>.d`): a file two of them write would hold only the
    // last one's, and the earlier build's reads would go unjudged.
    let mut writers: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
    for h in held.values() {
        for b in &h.bins {
            writers.entry(format!("{b}.d")).or_default().push(format!("{}'s executable `{b}`", h.name));
        }
        if let Some(l) = &h.lib {
            writers.entry(format!("lib{l}.d")).or_default().push(format!("{}'s library `{l}`", h.name));
        }
    }
    let shared: Vec<String> = writers
        .iter()
        .filter(|(_, by)| by.len() > 1)
        .map(|(f, by)| format!("`target/release/{f}` is the dep-info of {}: each build's reads are judged by a dep-info of its own", by.join(" and ")))
        .collect();
    if !shared.is_empty() {
        return Err(refused(shared.join("\n")));
    }
    // The build's output folder holds no tracked file: the dep-info check takes what lies there as
    // the build's own.
    if let Some(tracked) = git::list(root, &commit, "target").map_err(|e| refused(e.to_string()))? {
        return Err(refused(format!("commit {commit} tracks target/ ({}): the build's own output folder holds no file of the tree", tracked.join(", "))));
    }
    // What each version names must read at the commit: the build is held to it.
    let unread: Vec<String> = held.values().filter_map(|h| h.inputs.as_ref().err().map(|why| format!("{}'s build inputs do not read: {why}", h.name))).collect();
    if !unread.is_empty() {
        return Err(refused(unread.join("\n")));
    }
    // Portal's executable of the release beside every executable that can join its shared
    // instance (docs/alforge-plan.md, "Portal beside the executables that join its instance").
    let portal = portal_beside_joiners(root, &commit, &held, &left_out)?;
    let tmp = crate::cache::dir()?.join("tmp");
    std::fs::create_dir_all(&tmp)?;
    // The toolchain the suite runs with, read as the suite runs: the manifest's and the builder's.
    let rustc = suite_rustc(root, &tmp, std::env::vars_os())?;
    let toolchain = rustc.split_whitespace().nth(1).ok_or_else(|| refused(format!("rustc printed `{rustc}`")))?.to_string();
    let target = crate::components::TARGET;
    for h in held.values() {
        for b in &h.unshipped {
            eprintln!("alforge: {}'s `{b}` needs a feature only the toolchain its folder names builds: not shipped (docs/questions.md Q449)", h.name);
        }
        for (b, f) in &h.never {
            eprintln!("alforge: {}'s `{b}` requires `{f}`, which the package does not define: cargo builds it never, not shipped", h.name);
        }
    }
    // Planned with every bin, each built with the features its executables need (Q443).
    let real = format!("{SUITE}; then {ALONE}");
    let tested = if o.run_suite { real.as_str() } else { NOT_RUN };
    let components: Vec<(String, String, Vec<String>)> = held.values().map(|h| (h.name.clone(), h.version.clone(), h.bins.iter().cloned().collect())).collect();
    let text = manifest_text_leaving_out(&o.release, &commit, target, &rustc, &components, &left_out, tested);
    let manifest = manifest::load(&text).map_err(|e| refused(format!("the manifest to be written does not read back: {e}")))?;
    // Checked as any manifest is, against the repository and, for a real cut, against every
    // release already cut (here and in `--out`), before anything is built: a version names one
    // tree. A trial's manifest is never committed, so it is checked against the repository alone.
    let mut against = manifest::check(root, &manifest)?;
    if o.run_suite {
        let mut all = manifest::load_dir(&releases).0;
        if o.out != releases {
            all.extend(manifest::load_dir(&o.out).0);
        }
        all.push((target_file.clone(), manifest.clone()));
        against.extend(manifest::check_together(root, &all)?);
    }
    if !against.is_empty() {
        return Err(refused(format!("release {} would not check:\n{}", o.release, against.join("\n"))));
    }
    // The component list, from the commit alone (crate::components), before anything runs.
    let sbom = crate::components::list(root, &commit, Some(&o.release.to_string())).map_err(|e| refused(format!("the component list: {e}")))?;
    // Every component and every package their builds may compile states its licence (Q35).
    let unlicensed = crate::licences::unlicensed(&sbom);
    if !unlicensed.is_empty() {
        return Err(refused(unlicensed.iter().map(|r| format!("{r} states no licence (`license` or `license-file`): a release carries every package's licence")).collect::<Vec<_>>().join("\n")));
    }
    // A package by path's `license-file` is a file of the commit, carried in `licenses/`.
    let missing = crate::licences::missing_texts(&sbom, root, &commit).map_err(|e| refused(e.to_string()))?;
    if !missing.is_empty() {
        return Err(refused(missing.join("\n")));
    }
    // A real cut's suite runs through the commit's own gate, which the commit must hold.
    let gate = if o.run_suite { Some(gate(root, &commit)?) } else { None };
    Ok(Planned { commit, recipe, held, tmp, rustc, toolchain, text, sbom, target_file, gate, portal })
}

/// Every check a real cut of `release` makes at HEAD of `root` before its suite runs ([`cut`]),
/// with nothing run but git, `rustc --version` and cargo's reading of the commit, and nothing
/// written: the manifest such a cut would write if its suite, its builds and its run together
/// passed, with what its check of portal beside its joiners found, or the first refusal (a
/// manifest's every refusal at once).
pub fn plan(root: &Path, release: &semver::Version) -> Result<Plan, CutError> {
    let o = Options { release: release.clone(), out: root.join("releases"), work: root.join("target/alforge").join(release.to_string()), run_suite: true };
    let p = planned(root, &o)?;
    Ok(Plan { manifest: p.text, portal: p.portal })
}

pub fn cut(root: &Path, o: &Options) -> Result<Cut, CutError> {
    let Planned { commit, recipe, held, tmp, rustc, toolchain, text, sbom, target_file, gate, portal: _ } = planned(root, o)?;
    if let Some(gate) = gate {
        eprintln!("alforge: the whole suite at {commit}, through its {GATE}");
        // Its temporary files on disk, outside any repository: /tmp is a tmpfs of the machine's
        // memory, and the laws' tests need a folder no git repository holds.
        // Built first behind the engine's lock (one compilation of the database engine at a time on
        // the machine, the builder's included); the gate's own build of the same selection then
        // compiles nothing, and it holds the suite's lock for the grouped tests alone (C-300).
        let built = suite_command(root, &tmp, &["flock", vm::ENGINE_LOCK, "cargo", "nextest", "run", "--workspace", "--profile", "default", "--no-run"], std::env::vars_os())
            .status()
            .map_err(|source| VmError::Spawn { program: "flock cargo nextest --no-run".into(), source })?;
        if !built.success() {
            return Err(refused(format!("the suite does not build at {commit} ({built}): no release is cut from it")));
        }
        let status = suite_command(root, &tmp, &[gate.as_str(), "--workspace", "--profile", "default"], std::env::vars_os())
            .status()
            .map_err(|source| VmError::Spawn { program: GATE.into(), source })?;
        if !status.success() {
            return Err(refused(format!("the suite is not green at {commit} ({status}): no release is cut from it")));
        }
        // The suite tested the tree as it stood while it ran: it must still be the commit.
        if let Some(why) = differs_from(root, &commit).map_err(|e| refused(e.to_string()))? {
            return Err(refused(format!("while the suite ran, {why}")));
        }
        tests_alone(root, &tmp, &commit, &held, vm::ENGINE_LOCK)?;
        if let Some(why) = differs_from(root, &commit).map_err(|e| refused(e.to_string()))? {
            return Err(refused(format!("while the components' tests ran alone, {why}")));
        }
        unconfigured(root, "while the suite and the components' tests ran, ")?;
    }
    // Each component built alone, its executables named.
    let builds: Vec<builder::Build> = held
        .values()
        .map(|h| builder::Build { package: h.name.clone(), version: h.version.clone(), dir: h.dir.clone(), bins: h.bins.iter().cloned().collect(), lib: h.lib.clone(), features: h.features.iter().cloned().collect() })
        .collect();
    std::fs::create_dir_all(&o.work)?;
    let built = builder::build(&recipe, root, &commit, &toolchain, &builds, &o.work)?;
    eprintln!("alforge: built under {} on {}", built.toolchain, built.libc);
    let manifest = as_built(root, &o.release, &text)?;
    let name = format!("veredas-{}-{}", o.release, crate::components::TARGET);
    let (packed, extracted) = after_build(&recipe, root, &commit, &rustc, &built, &name, &held, &text, &sbom, &o.work)?;
    eprintln!("alforge: running the bundle's bench and supervisão together");
    let report = together::run(&extracted, &o.work.join("together"))?;
    let faults = together::faults(&report);
    if !faults.is_empty() {
        return Err(refused(format!("the bundle did not run together:\n{}", faults.join("\n"))));
    }
    std::fs::create_dir_all(&o.out)?;
    std::fs::write(&target_file, &text)?;
    Ok(Cut { manifest, manifest_path: target_file, bundle: packed, extracted, report })
}

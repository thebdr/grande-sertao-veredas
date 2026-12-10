//! The bundle (docs/alforge-plan.md, "What a release is made of"): `bin/` (the executables built in
//! the builder), `planta/` (the tester machine's plant), the suite's README and `docs/` (its plan,
//! every file reference, the shipped components' plans, the design references), `release.toml`
//! (the manifest) and `SHA256SUMS` over every other file; packed as
//! `veredas-<release>-<target>.tar.gz`, its entries in name order, owned by root, dated at the
//! commit, so one commit packs to the same bytes. Every file but the executables comes from git's
//! objects at the commit, never the working tree.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::cache;
use crate::git;
use crate::machine::Recipe;
use crate::vm::{self, VmError};

/// The newest version of each library the executable asks for, by `objdump -p`'s "required from"
/// lines: (`GLIBC`, `2.34`), (`GLIBCXX`, `3.4.29`), (`CXXABI`, `1.3.15`).
pub fn needs(objdump: &str) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    for word in objdump.split_whitespace() {
        let Some((lib, ver)) = word.split_once('_') else { continue };
        if !matches!(lib, "GLIBC" | "GLIBCXX" | "CXXABI") || !ver.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) {
            continue;
        }
        let newer = out.get(lib).is_none_or(|cur| newer_than(ver, cur));
        if newer {
            out.insert(lib.to_string(), ver.to_string());
        }
    }
    out
}

fn parts(v: &str) -> Vec<u32> {
    v.split('.').filter_map(|p| p.parse().ok()).collect()
}

/// Whether dotted version `a` is newer than `b`.
pub fn newer_than(a: &str, b: &str) -> bool {
    parts(a) > parts(b)
}

/// Refusals for an executable whose needs pass what the guest's libraries offer.
pub fn check_needs(bin: &str, needs: &BTreeMap<String, String>, r: &Recipe) -> Vec<String> {
    let limits = [("GLIBC", &r.base.glibc), ("GLIBCXX", &r.base.glibcxx), ("CXXABI", &r.base.cxxabi)];
    let mut out = Vec::new();
    for (lib, limit) in limits {
        if let Some(v) = needs.get(lib)
            && newer_than(v, limit)
        {
            out.push(format!("{bin} needs {lib}_{v}, the tester machine offers {lib}_{limit}: it would not start there"));
        }
    }
    out
}

/// Refusals for a shipped file whose `objdump -p` (`dump`) names a library the tester machine does
/// not have: a `NEEDED` entry that is a path (a library of the machine that built it, as portal's
/// engine is linked in development builds, docs/portal-plan.md C-104), or the database engine, which
/// a release links static.
pub fn check_libraries(bin: &str, dump: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in dump.lines() {
        // `  NEEDED               <entry>`: the entry is the rest of the line, a space in it kept.
        let Some(entry) = line.trim_start().strip_prefix("NEEDED").filter(|r| r.starts_with([' ', '\t'])).map(str::trim) else { continue };
        let name = entry.rsplit('/').next().unwrap_or(entry);
        if name.starts_with("libduckdb") {
            out.push(format!("{bin} links the database engine as a shared library (`NEEDED {entry}`): a release links it static, as shipped"));
        } else if entry.contains('/') {
            out.push(format!("{bin} loads `{entry}` by its path on the machine that built it (`NEEDED`): the tester machine has no such file"));
        }
    }
    out
}

/// Where a bundle holds the process Qt WebEngine runs Chromium's pages in, staged exactly when a
/// window it ships loads WebEngine (crate::builder::QT_STAGE): the mark that the bundle carries
/// WebEngine's runtime, which the tester machine reads (docs/alforge-plan.md, "Qt WebEngine in the
/// bundle").
pub const WEBENGINE_PROCESS: &str = "lib/qt/libexec/QtWebEngineProcess";

/// Qt WebEngine's library, staged when a window it ships loads WebEngine.
pub const WEBENGINE_CORE: &str = "lib/qt/lib/libQt6WebEngineCore.so.6";

/// Qt WebEngine's runtime, where Qt looks for it from its own library's folder: the process, and
/// every resource Qt's deployment of WebEngine on Linux names.
pub const WEBENGINE_RUNTIME: [&str; 7] = [
    WEBENGINE_PROCESS,
    "lib/qt/resources/icudtl.dat",
    "lib/qt/resources/qtwebengine_devtools_resources.pak",
    "lib/qt/resources/qtwebengine_resources.pak",
    "lib/qt/resources/qtwebengine_resources_100p.pak",
    "lib/qt/resources/qtwebengine_resources_200p.pak",
    "lib/qt/resources/v8_context_snapshot.bin",
];

/// Its locales' folder, which holds Chromium's `en-US.pak` at least (its fallback).
pub const WEBENGINE_LOCALES: &str = "lib/qt/translations/qtwebengine_locales";

/// Whether a bundle, by its archive's listing (`tar -tzf`, its folder `bundle_dir`), carries Qt
/// WebEngine's runtime: it holds [`WEBENGINE_PROCESS`].
pub fn carries_webengine(listing: &str, bundle_dir: &str) -> bool {
    let process = format!("{bundle_dir}/{WEBENGINE_PROCESS}");
    listing.lines().any(|l| l == process)
}

/// Whether the bundle archive `bundle` (its folder `bundle_dir`) carries Qt WebEngine's runtime, by
/// its listing as tar gives it with none of the shell's variables that change what tar prints
/// (`TAR_OPTIONS`'s `--verbose` would hide every name): [`carries_webengine`].
pub fn carries_webengine_at(bundle: &Path, bundle_dir: &str) -> Result<bool, VmError> {
    let listing = vm::run_clean("tar", &["-tzf", &bundle.display().to_string()], None)?;
    Ok(carries_webengine(&listing, bundle_dir))
}

/// Refusals for a bundle (the folder `dir`) holding Qt WebEngine's runtime in part: one holding
/// WebEngine's library ([`WEBENGINE_CORE`]) without each file of [`WEBENGINE_RUNTIME`] or without
/// its locales, each named; one without that library holding anything of the folders only its
/// runtime fills (`lib/qt/libexec/`, `lib/qt/resources/`, `lib/qt/translations/`), each named.
pub fn webengine_faults(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if dir.join(WEBENGINE_CORE).is_file() {
        for f in WEBENGINE_RUNTIME {
            if !dir.join(f).is_file() {
                out.push(format!("the bundle holds Qt WebEngine's library and no {f}, which its runtime needs"));
            }
        }
        if !dir.join(WEBENGINE_LOCALES).join("en-US.pak").is_file() {
            out.push(format!("the bundle holds Qt WebEngine's library and no {WEBENGINE_LOCALES}/en-US.pak, its locales' fallback"));
        }
    } else {
        for folder in ["lib/qt/libexec", "lib/qt/resources", "lib/qt/translations"] {
            for f in files(&dir.join(folder)).unwrap_or_default() {
                out.push(format!("the bundle holds {folder}/{f} of Qt WebEngine's runtime, and no window it ships loads WebEngine"));
            }
        }
    }
    out
}

/// The files of the repository at `commit` the bundle's docs are: the README, the suite's plan,
/// every `docs/*-schema.md`, the plans of `components` (where one exists) and `docs/design/`.
pub fn doc_paths(root: &Path, commit: &str, components: &[String]) -> Result<Vec<String>, VmError> {
    // `-z`: a name with a letter outside ASCII is given as it is, not quoted.
    let all = git::text(root, &["ls-tree", "-r", "-z", "--name-only", commit])
        .map_err(|e| VmError::Io(std::io::Error::other(e.to_string())))?
        .unwrap_or_default();
    // A component's plan: `docs/<nome>-plan.md`; the language's crates share `docs/orcl/README.md`
    // (law L6's LANGUAGE_PLAN).
    let mut plans: Vec<String> = components.iter().filter_map(|c| c.strip_prefix("veredas-")).map(|n| format!("docs/{n}-plan.md")).collect();
    if components.iter().any(|c| c.starts_with("orcl-")) {
        plans.push("docs/orcl/README.md".into());
    }
    Ok(all
        .split('\0')
        .filter(|p| !p.is_empty())
        .filter(|p| {
            *p == "README.md"
                || *p == "docs/veredas-plan.md"
                || (p.starts_with("docs/") && p.ends_with("-schema.md") && !p["docs/".len()..].contains('/'))
                || plans.iter().any(|x| x == p)
                || p.starts_with("docs/design/")
        })
        .map(String::from)
        .collect())
}

/// Every file under `dir`, as paths relative to it with `/`, in name order.
pub fn files(dir: &Path) -> Result<Vec<String>, std::io::Error> {
    fn walk(base: &Path, d: &Path, out: &mut Vec<String>) -> Result<(), std::io::Error> {
        for e in std::fs::read_dir(d)? {
            let e = e?;
            let p = e.path();
            if e.file_type()?.is_dir() {
                walk(base, &p, out)?;
            } else {
                out.push(p.strip_prefix(base).unwrap_or(&p).to_string_lossy().replace('\\', "/"));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out)?;
    out.sort();
    Ok(out)
}

/// Refusals for a bundle folder `dir` whose `bin/` lacks, beside each executable of `joining`
/// (those that can join portal's shared instance, crate::cut::joiners), that executable itself or
/// portal's `veredas-portal`, which a joiner starts from the folder of its own executable
/// (docs/alforge-plan.md, "Portal beside the executables that join its instance"). A link is no
/// executable of the bundle's.
pub fn missing_beside(dir: &Path, joining: &[String]) -> Vec<String> {
    let portal = crate::cut::PORTAL;
    let held = |name: &str| std::fs::symlink_metadata(dir.join("bin").join(name)).is_ok_and(|m| m.is_file());
    let mut refusals = Vec::new();
    for j in joining {
        for (name, what) in [(j.as_str(), "itself"), (portal, "portal's executable beside it")] {
            if !held(name) {
                refusals.push(format!("`{j}` can join portal's shared instance and the bundle holds no `bin/{name}` ({what})"));
            }
        }
    }
    refusals
}

/// `SHA256SUMS` over every file of `dir` but itself, in `sha256sum`'s own form.
pub fn write_sums(dir: &Path) -> Result<(), std::io::Error> {
    let mut text = String::new();
    for f in files(dir)? {
        if f == "SHA256SUMS" {
            continue;
        }
        text.push_str(&format!("{}  {f}\n", cache::sha256(&dir.join(&f))?));
    }
    std::fs::write(dir.join("SHA256SUMS"), text)
}

/// Refusals for a bundle folder whose files and `SHA256SUMS` disagree: a file changed, missing
/// or not listed.
pub fn verify_sums(dir: &Path) -> Result<Vec<String>, std::io::Error> {
    let text = std::fs::read_to_string(dir.join("SHA256SUMS"))?;
    let mut listed = BTreeMap::new();
    for line in text.lines() {
        if let Some((h, f)) = line.split_once("  ") {
            listed.insert(f.to_string(), h.to_string());
        }
    }
    let mut out = Vec::new();
    let present = files(dir)?;
    for f in &present {
        if f == "SHA256SUMS" {
            continue;
        }
        match listed.get(f) {
            None => out.push(format!("{f} is not in SHA256SUMS")),
            Some(h) if *h != cache::sha256(&dir.join(f))? => out.push(format!("{f} does not match its sum")),
            Some(_) => {}
        }
    }
    for f in listed.keys() {
        if !present.contains(f) {
            out.push(format!("{f} is in SHA256SUMS and not in the bundle"));
        }
    }
    Ok(out)
}

/// Assembles the bundle folder `work/<name>` and packs it beside as `<name>.tar.gz`; returns the
/// archive's path. Refused, by name, when an executable would not start on the tester machine.
#[allow(clippy::too_many_arguments)]
pub fn assemble(
    r: &Recipe,
    root: &Path,
    commit: &str,
    name: &str,
    built_bins: &Path,
    bins: &[String],
    components: &[String],
    manifest_text: &str,
    sbom: &str,
    work: &Path,
) -> Result<PathBuf, VmError> {
    let dir = work.join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin"))?;
    let mut refusals = Vec::new();
    for b in bins {
        let from = built_bins.join(b);
        let to = dir.join("bin").join(b);
        std::fs::copy(&from, &to)?;
        let dump = vm::run("objdump", &["-p", &to.display().to_string()], None)?;
        refusals.extend(check_needs(b, &needs(&dump), r));
        refusals.extend(check_libraries(b, &dump));
    }
    // What a Qt program loads at run time (crate::builder::QT_STAGE), staged beside the
    // executables (`qt/`, or `lib/qt/` of a bundle extracted again): carried in `lib/qt/`, every
    // library of it, and every program Qt starts from it (`libexec/`: Qt WebEngine's process), held
    // to the tester machine's libraries as the executables are.
    let staged = built_bins.parent().map(|p| [p.join("qt"), p.join("lib/qt")]).into_iter().flatten().find(|q| q.is_dir());
    if let Some(qt) = &staged {
        std::fs::create_dir_all(dir.join("lib"))?;
        vm::run("cp", &["-r", &qt.display().to_string(), &dir.join("lib/qt").display().to_string()], None)?;
        let mut libraries = Vec::new();
        collect_libraries(&dir.join("lib/qt"), &mut libraries)?;
        if let Ok(programs) = std::fs::read_dir(dir.join("lib/qt/libexec")) {
            for e in programs {
                let p = e?.path();
                if p.is_file() && !libraries.contains(&p) {
                    libraries.push(p);
                }
            }
        }
        libraries.sort();
        for l in libraries {
            let dump = vm::run("objdump", &["-p", &l.display().to_string()], None)?;
            let shown = l.strip_prefix(&dir).unwrap_or(&l).display().to_string();
            refusals.extend(check_needs(&shown, &needs(&dump), r));
            refusals.extend(check_libraries(&shown, &dump));
        }
    }
    if !refusals.is_empty() {
        return Err(VmError::Failed { program: "the executables' check".into(), status: "refused".into(), stderr: refusals.join("\n") });
    }
    // The docs and the plant as git stores them at the commit, no attribute or filter applied.
    let folder = crate::folder_at(root, commit)
        .map_err(|e| VmError::Io(std::io::Error::other(e.to_string())))?
        .ok_or_else(|| VmError::Io(std::io::Error::other(format!("commit {commit} holds no tools/alforge/maquina/maquina.toml"))))?;
    let mut paths = doc_paths(root, commit, components)?;
    paths.push(format!("{folder}/planta"));
    let p: Vec<&str> = paths.iter().map(String::as_str).collect();
    crate::git::export_tree(root, commit, &p, &dir).map_err(|e| VmError::Io(std::io::Error::other(e.to_string())))?;
    std::fs::rename(dir.join(folder).join("planta"), dir.join("planta"))?;
    std::fs::remove_dir_all(dir.join("tools"))?;
    std::fs::write(dir.join("release.toml"), manifest_text)?;
    // What the release carries of its licences (crate::licences), made beside the executables
    // (`licenses/`, or that of a bundle extracted again).
    if let Some(l) = built_bins.parent().map(|p| p.join("licenses")).filter(|l| l.is_dir()) {
        vm::run("cp", &["-r", &l.display().to_string(), &dir.join("licenses").display().to_string()], None)?;
    }
    // What the release is made of, as scanners read it (crate::components).
    std::fs::write(dir.join("sbom.cdx.json"), sbom)?;
    write_sums(&dir)?;
    let epoch = git::text(root, &["show", "-s", "--format=%ct", commit])
        .map_err(|e| VmError::Io(std::io::Error::other(e.to_string())))?
        .ok_or_else(|| VmError::Io(std::io::Error::other(format!("git cannot show {commit}"))))?;
    let out = work.join(format!("{name}.tar.gz"));
    pack(work, name, epoch.trim(), &out)?;
    Ok(out)
}

/// Every shared library (`*.so`, `*.so.<n>`) under `dir`, at any depth.
fn collect_libraries(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let p = e.path();
        if e.file_type()?.is_dir() {
            collect_libraries(&p, out)?;
        } else if p.file_name().is_some_and(|n| n.to_string_lossy().ends_with(".so") || n.to_string_lossy().contains(".so.")) {
            out.push(p);
        }
    }
    Ok(())
}

/// Packs `work/<name>` into `out` so that the same files give the same bytes whatever made them:
/// entries in name order, owned by root, dated at `epoch` (seconds), every mode read as `0644`
/// or, for a folder or an executable, `0755` (the umask that made the files plays no part).
pub fn pack(work: &Path, name: &str, epoch: &str, out: &Path) -> Result<(), VmError> {
    vm::run_clean(
        "tar",
        &[
            "--sort=name",
            "--owner=0",
            "--group=0",
            "--numeric-owner",
            "--mode=a+rX,u+w,go-w,ug-s",
            &format!("--mtime=@{epoch}"),
            "--use-compress-program=gzip -n",
            "-cf",
            &out.display().to_string(),
            "-C",
            &work.display().to_string(),
            name,
        ],
        None,
    )?;
    Ok(())
}

//! What a release carries of its licences (docs/alforge-plan.md, "What a release carries of its
//! licences"; docs/questions.md Q35, ruled 2026-11-25): a component or a package its build compiles
//! stating no licence is refused before the build, and the bundle carries `licenses/`. That folder
//! holds every component's licence files and every crate's as they ship them, the texts of Qt and
//! KDDockWidgets with where their sources are, and `THIRD-PARTY.md` listing every package with its
//! licence. All of it is read from the component list (crate::components), so the list and the
//! licences name the same packages.

use std::path::Path;

use serde_json::Value;

use crate::vm::VmError;

/// Whether a file is one of a package's licence files or notices, by the names packages give them
/// (`LICENSE`, `LICENSE-MIT`, `COPYING`, `NOTICE`, `UNLICENSE`, `COPYRIGHT`, `THIRD-PARTY-NOTICES.md`,
/// `3RDPARTY.md`, `ATTRIBUTION.md`, `ACKNOWLEDGMENTS`, `AUTHORS`, which a licence names as its
/// copyright holders, a font's `OFL.txt`, `OFL-Inter.txt` or `UFL.txt`, REUSE's `REUSE.toml`, with
/// any ending but a Rust source's `.rs`; any name holding `LICENSE`, `LICENCE`, `COPYING`, `NOTICE`
/// or `ATTRIBUTION`, as a font's `OFL-LICENSE.txt`).
pub fn is_licence_file(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    // A source of Rust (`licenses.rs`) is code, never a licence's text.
    if upper.ends_with(".RS") {
        return false;
    }
    // A font licence's own word, alone or before a `.`, `-` or `_` (`OFL.txt`, `OFL-Inter.txt`).
    let font = ["OFL", "UFL"].iter().any(|p| upper.strip_prefix(p).is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '-', '_'])));
    font || upper == "REUSE.TOML"
        || ["COPYRIGHT", "THIRD-PARTY", "THIRD_PARTY", "THIRDPARTY", "3RDPARTY", "ACKNOWLEDG", "AUTHORS"].iter().any(|p| upper.starts_with(p))
        || ["LICENSE", "LICENCE", "COPYING", "NOTICE", "ATTRIBUTION"].iter().any(|p| upper.contains(p))
}

/// Whether a path inside a package (`src/x/LICENSE-MIT`, `LICENSES/MIT.txt`) is one of its licence
/// files: a licence file's name at any depth, any file of a folder named `LICENSES` or `LICENCES`,
/// or REUSE's copyright file `.reuse/dep5` (Debian's machine-readable copyright, half's only
/// notice of its holder).
pub fn is_licence_path(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    parts.last().is_some_and(|f| is_licence_file(f))
        || parts[..parts.len().saturating_sub(1)].iter().any(|d| ["LICENSES", "LICENCES"].contains(&d.to_ascii_uppercase().as_str()))
        || parts.ends_with(&[".reuse", "dep5"])
}

/// Every file under `dir` (paths from it, `/` apart, in name order).
fn files_under(dir: &Path) -> std::io::Result<Vec<String>> {
    fn inner(base: &Path, rel: &str, out: &mut Vec<String>) -> std::io::Result<()> {
        let mut entries: Vec<_> = std::fs::read_dir(base.join(rel))?.collect::<Result<_, _>>()?;
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            if e.file_type()?.is_dir() {
                inner(base, &path, out)?;
            } else if e.file_type()?.is_file() {
                out.push(path);
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    if dir.is_dir() {
        inner(dir, "", &mut out)?;
    }
    Ok(out)
}

/// The entries of a component list (`sbom`, as crate::components writes it) that state no licence,
/// by their reference: what the cut refuses before it builds.
pub fn unlicensed(sbom: &str) -> Vec<String> {
    let doc: Value = serde_json::from_str(sbom).unwrap_or_default();
    doc["components"].as_array().into_iter().flatten().filter(|c| !c["licenses"].is_array()).filter_map(|c| c["bom-ref"].as_str().map(str::to_string)).collect()
}

/// A licence as the list states it: an expression, or a package's own file.
fn licence_of(c: &Value) -> String {
    let l = &c["licenses"][0];
    l["expression"].as_str().map(str::to_string).or_else(|| l["license"]["name"].as_str().map(str::to_string)).unwrap_or_else(|| "none stated".to_string())
}

fn property<'a>(c: &'a Value, name: &str) -> Option<&'a str> {
    c["properties"].as_array().into_iter().flatten().find(|p| p["name"] == name).and_then(|p| p["value"].as_str())
}

/// The file an entry's licence is, as its manifest's `license-file` names it (crate::components
/// writes it from the repository's root for a package by path, from the crate's folder for a crate).
fn licence_file(c: &Value) -> Option<&str> {
    c["licenses"][0]["license"]["name"].as_str()?.strip_prefix("the package's own file ")
}

/// A relative path with its `.` and `..` parts read away (`crates/x/../../LICENSE` is `LICENSE`):
/// `None` for an absolute one or one that climbs above where it starts.
fn within(path: &str) -> Option<String> {
    if path.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for p in path.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

/// The entries by path of a component list (`sbom`) whose `license-file` names a file the commit
/// `commit` of the repository at `root` does not hold as a file (or one outside it), each said: what
/// the cut refuses before it builds, as it refuses an entry stating no licence.
pub fn missing_texts(sbom: &str, root: &Path, commit: &str) -> Result<Vec<String>, crate::git::GitError> {
    let doc: Value = serde_json::from_str(sbom).unwrap_or_default();
    let mut out = Vec::new();
    for c in doc["components"].as_array().into_iter().flatten() {
        let (Some(_), Some(file)) = (property(c, "veredas:path"), licence_file(c)) else { continue };
        let r = c["bom-ref"].as_str().unwrap_or_default();
        match within(file) {
            None => out.push(format!("{r} names its licence file {file}, outside the repository: a release carries the text its licence is")),
            Some(p) => {
                if crate::git::run(root, &["cat-file", "blob", &format!("{commit}:{p}")])?.is_none() {
                    out.push(format!("{r} names its licence file {p}, which commit {commit} does not hold: a release carries the text its licence is"));
                }
            }
        }
    }
    Ok(out)
}

/// Each vendored crate's licence files (`vendor/<name>-<version>/`, at any depth, a `LICENSES/`
/// folder whole, and the file its manifest's `license-file` names, whatever its name), copied into
/// `dest/<name>-<version>/` at their own paths, before the vendored sources go. A `license-file`
/// outside the crate's folder is the file of its name at the crate's top, where `cargo package`
/// put it.
pub fn keep_vendored(vendor: &Path, dest: &Path) -> std::io::Result<()> {
    let _ = std::fs::remove_dir_all(dest);
    std::fs::create_dir_all(dest)?;
    let Ok(entries) = std::fs::read_dir(vendor) else { return Ok(()) };
    for e in entries {
        let e = e?;
        if !e.file_type()?.is_dir() {
            continue;
        }
        let mut kept: Vec<String> = files_under(&e.path())?.into_iter().filter(|f| is_licence_path(f)).collect();
        let stated = std::fs::read_to_string(e.path().join("Cargo.toml")).ok().and_then(|t| t.parse::<toml::Table>().ok()).and_then(|m| m.get("package").and_then(|p| p.get("license-file")).and_then(|f| f.as_str()).map(str::to_string));
        if let Some(f) = stated {
            let named = within(&f).filter(|p| e.path().join(p).is_file());
            let at_top = Path::new(&f).file_name().map(|n| n.to_string_lossy().into_owned()).filter(|n| e.path().join(n).is_file());
            if let Some(p) = named.or(at_top).filter(|p| !kept.contains(p)) {
                kept.push(p);
            }
        }
        for f in kept {
            let to = dest.join(e.file_name()).join(&f);
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(e.path().join(&f), to)?;
        }
    }
    Ok(())
}

/// Qt's own SPDX documents (`<module>-<version>.spdx.json` of the install's `sbom/`) of the modules
/// whose files the bundle's `lib/qt/` (`staged`) holds, matched by file name (a library by its
/// name up to `.so`, a plugin or a QML module's file by its path), and of what those modules are
/// made from that another document names: what a taken document's own package (the one it
/// `DESCRIBES`) or a package holding a staged file `DEPENDS_ON` in another document
/// (`DocumentRef-<module>-<id>:…`, read as `<module>-<version>.spdx.json`), as Qt WebEngine's
/// names Chromium's, whose parts its library is built from, and so on from each document taken;
/// in name order. A document so named that the folder does not hold refuses them, naming it.
pub fn qt_documents(sbom_dir: &Path, staged: &Path) -> std::io::Result<Vec<std::path::PathBuf>> {
    let key = |p: &str| -> String {
        let p = p.trim_start_matches("./");
        match p.strip_prefix("lib/") {
            Some(name) => format!("lib/{}", name.split(".so").next().unwrap_or(name)),
            None => p.to_string(),
        }
    };
    let held: std::collections::BTreeSet<String> = files_under(staged)?.iter().map(|f| key(f)).collect();
    let mut names: Vec<_> = std::fs::read_dir(sbom_dir)?.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.to_string_lossy().ends_with(".spdx.json")).collect();
    names.sort();
    let mut docs: std::collections::BTreeMap<std::path::PathBuf, Value> = std::collections::BTreeMap::new();
    for doc in &names {
        docs.insert(doc.clone(), serde_json::from_str(&std::fs::read_to_string(doc)?).unwrap_or_default());
    }
    let strings = |v: &Value| -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(str::to_string).collect() };
    let mut taken: std::collections::BTreeSet<std::path::PathBuf> = std::collections::BTreeSet::new();
    for (doc, v) in &docs {
        if v["files"].as_array().into_iter().flatten().filter_map(|f| f["fileName"].as_str()).any(|f| held.contains(&key(f))) {
            taken.insert(doc.clone());
        }
    }
    let mut queue: Vec<std::path::PathBuf> = taken.iter().cloned().collect();
    while let Some(doc) = queue.pop() {
        let v = &docs[&doc];
        let rels: Vec<(String, String, String)> = v["relationships"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| Some((r["spdxElementId"].as_str()?.to_string(), r["relationshipType"].as_str()?.to_string(), r["relatedSpdxElement"].as_str()?.to_string())))
            .collect();
        let staged_files: std::collections::BTreeSet<&str> = v["files"].as_array().into_iter().flatten().filter(|f| f["fileName"].as_str().is_some_and(|n| held.contains(&key(n)))).filter_map(|f| f["SPDXID"].as_str()).collect();
        let mut from: std::collections::BTreeSet<String> = strings(&v["documentDescribes"]).into_iter().collect();
        for (a, kind, b) in &rels {
            if (kind == "DESCRIBES" && a == "SPDXRef-DOCUMENT") || (kind == "CONTAINS" && staged_files.contains(b.as_str())) {
                from.insert(if kind == "DESCRIBES" { b.clone() } else { a.clone() });
            }
        }
        for (a, kind, b) in &rels {
            if kind != "DEPENDS_ON" || !from.contains(a) {
                continue;
            }
            let Some(reference) = b.split_once(':').and_then(|(r, _)| r.strip_prefix("DocumentRef-")) else { continue };
            let module = reference.rsplit_once('-').map_or(reference, |(m, _)| m);
            let prefix = format!("{module}-");
            let found = names.iter().find(|p| p.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_prefix(&prefix)).is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit())));
            match found {
                Some(p) => {
                    if taken.insert(p.clone()) {
                        queue.push(p.clone());
                    }
                }
                None => {
                    let name = doc.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    return Err(std::io::Error::other(format!("Qt's document {name} names what its module is made from in a document of {module}, which {} does not hold", sbom_dir.display())));
                }
            }
        }
    }
    Ok(taken.into_iter().collect())
}

/// The texts of the licences Qt's own documents `docs` name (docs/questions.md Q450, ruled
/// 2026-12-08 "Every licence text"), from what `texts` holds of Qt's source archives and ICU's
/// release (crate::cache::qt_licence_texts):
/// - every identifier of the documents' packages' and files' licence expressions (`NOASSERTION`
///   and `NONE` aside, `WITH`'s exceptions among them) as the `<id>.txt` of a `LICENSES/` folder,
///   carried as `texts/<id>.txt`;
/// - every third-party part's own licence files, which carry its holders' notices, as the
///   attribution file its package's comment names lists them (`Information extracted from:
///   /src_dir/<module>/<folder>/qt_attribution.json`, its entry by `Id`, else `Entry index`;
///   `LicenseFile` and `LicenseFiles`), carried as `attributions/<module>/<path>`;
/// - every top-level `LICENSE` (ICU's terms) as `<its folder>/LICENSE`;
/// - every licence whose text a document states itself (`hasExtractedLicensingInfos`, as Qt
///   WebEngine's document of Chromium's parts states theirs) and no `LICENSES/` folder holds,
///   written into `stated` and carried as `texts/<id>.txt` (an identifier of letters, digits,
///   `.`, `-` and `+` alone, not starting with `.`; two documents stating one licence's text
///   differently refused, both named).
///
/// A licence named whose text is in no `LICENSES/` folder and that no document states passes only
/// where the packages naming it each carry their own licence files; else it is refused, as a
/// part's attribution file, its entry or a licence file it names not found is.
pub fn qt_texts(docs: &[std::path::PathBuf], texts: &Path, stated: &Path) -> Result<Vec<(String, std::path::PathBuf)>, String> {
    let read_dir = |p: &Path| -> Vec<std::path::PathBuf> {
        let mut v: Vec<_> = std::fs::read_dir(p).into_iter().flatten().filter_map(|e| e.ok().map(|e| e.path())).collect();
        v.sort();
        v
    };
    // Every archive's top folders: `<archive>/<top>/` (`qtbase-everywhere-src-6.12.0`, `icu`).
    let tops: Vec<std::path::PathBuf> = read_dir(texts).into_iter().filter(|p| p.is_dir()).flat_map(|a| read_dir(&a).into_iter().filter(|p| p.is_dir())).collect();
    let mut by_id: std::collections::BTreeMap<String, std::path::PathBuf> = std::collections::BTreeMap::new();
    let mut terms: Vec<(String, std::path::PathBuf)> = Vec::new();
    for top in &tops {
        for f in read_dir(&top.join("LICENSES")) {
            if let Some(id) = f.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".txt")) {
                by_id.entry(id.to_string()).or_insert(f.clone());
            }
        }
        if top.join("LICENSE").is_file()
            && let Some(name) = top.file_name()
        {
            terms.push((format!("{}/LICENSE", name.to_string_lossy()), top.join("LICENSE")));
        }
    }
    let words = |e: &str| -> Vec<String> {
        e.split(|c: char| c.is_whitespace() || c == '(' || c == ')').filter(|w| !w.is_empty() && !["AND", "OR", "WITH", "NOASSERTION", "NONE"].contains(w)).map(str::to_string).collect()
    };
    let mut needed: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut by_part: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut parts: std::collections::BTreeMap<String, std::path::PathBuf> = std::collections::BTreeMap::new();
    let mut missing: Vec<String> = Vec::new();
    // The texts the documents state themselves, by identifier: the text and the document stating it.
    let mut said: std::collections::BTreeMap<String, (String, String)> = std::collections::BTreeMap::new();
    let mut differ: Vec<String> = Vec::new();
    for d in docs {
        let doc: Value = serde_json::from_str(&std::fs::read_to_string(d).map_err(|e| format!("{}: {e}", d.display()))?).map_err(|e| format!("{} does not read: {e}", d.display()))?;
        let name = d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        for x in doc["hasExtractedLicensingInfos"].as_array().into_iter().flatten() {
            let (Some(id), Some(text)) = (x["licenseId"].as_str(), x["extractedText"].as_str()) else { continue };
            if id.starts_with('.') || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-.+".contains(&b)) || by_id.contains_key(id) {
                continue;
            }
            match said.get(id) {
                Some((t, first)) if t != text => differ.push(format!("the text of {id}, which {first} and {name} state differently")),
                Some(_) => {}
                None => {
                    said.insert(id.to_string(), (text.to_string(), name.clone()));
                }
            }
        }
        for p in doc["packages"].as_array().into_iter().flatten() {
            let mut ids: Vec<String> = Vec::new();
            for k in ["licenseConcluded", "licenseDeclared"] {
                ids.extend(p[k].as_str().map(words).unwrap_or_default());
            }
            for x in p["licenseInfoFromFiles"].as_array().into_iter().flatten().filter_map(|x| x.as_str()) {
                ids.extend(words(x));
            }
            // A third-party part: its own licence files, as the attribution file its comment names
            // lists them (`LicenseFile`, `LicenseFiles`: Qt's comment says the first alone), its
            // entry found by the comment's `Id`, else by its `Entry index`.
            let comment = p["comment"].as_str().unwrap_or_default();
            let field = |key: &str| comment.lines().find_map(|l| l.trim().strip_prefix(key)).map(str::trim);
            let folder = comment.split("Information extracted from:").nth(1).and_then(|r| r.split_whitespace().next()).and_then(|f| f.strip_prefix("/src_dir/")).and_then(|f| f.strip_suffix("/qt_attribution.json"));
            let mut carried = false;
            if let Some(folder) = folder {
                let name = p["name"].as_str().unwrap_or_default();
                let (module, rest) = folder.split_once('/').unwrap_or((folder, ""));
                let in_module = |rel: &str| tops.iter().filter(|t| t.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&format!("{module}-")))).map(|t| t.join(rel)).find(|p| p.is_file());
                let attribution = format!("{rest}/qt_attribution.json");
                let entries = in_module(&attribution).and_then(|a| std::fs::read_to_string(a).ok()).and_then(|t| attribution_entries(&t));
                let index = field("Entry index:").and_then(|i| i.parse::<usize>().ok()).unwrap_or(0);
                let entry = match (&entries, field("Id:")) {
                    (None, _) => {
                        missing.push(format!("{name}'s attribution file {module}/{attribution}"));
                        None
                    }
                    (Some(v), Some(id)) => v.iter().find(|e| e["Id"].as_str() == Some(id)).or_else(|| {
                        missing.push(format!("{name}'s entry {id} of {module}/{attribution}"));
                        None
                    }),
                    (Some(v), None) => v.get(index).or_else(|| {
                        missing.push(format!("{name}'s entry {index} of {module}/{attribution}"));
                        None
                    }),
                };
                if let Some(e) = entry {
                    let files = attribution_files(e);
                    carried = !files.is_empty();
                    for f in &files {
                        let rel = crate::inputs::landed(&format!("/{rest}/{f}")).display().to_string();
                        let rel = rel.trim_start_matches('/');
                        match in_module(rel) {
                            Some(path) => {
                                parts.insert(format!("attributions/{module}/{rel}"), path);
                            }
                            None => {
                                carried = false;
                                missing.push(format!("{name}'s licence file {module}/{rel}"));
                            }
                        }
                    }
                }
            }
            for id in ids {
                if carried {
                    by_part.insert(id);
                } else {
                    needed.insert(id);
                }
            }
        }
        for f in doc["files"].as_array().into_iter().flatten() {
            needed.extend(f["licenseConcluded"].as_str().map(words).unwrap_or_default());
            for x in f["licenseInfoInFiles"].as_array().into_iter().flatten().filter_map(|x| x.as_str()) {
                needed.extend(words(x));
            }
        }
    }
    missing.extend(needed.iter().filter(|id| !by_id.contains_key(*id) && !said.contains_key(*id)).map(|id| format!("the text of {id}")));
    missing.extend(differ);
    if !missing.is_empty() {
        return Err(format!("Qt's documents name what its sources hold not: {} (docs/questions.md Q450)", missing.join(", ")));
    }
    let mut out: Vec<(String, std::path::PathBuf)> = Vec::new();
    for id in needed.iter().chain(by_part.iter().filter(|id| by_id.contains_key(*id) || said.contains_key(*id))).collect::<std::collections::BTreeSet<_>>() {
        let from = match (by_id.get(id), said.get(id)) {
            (Some(f), _) => f.clone(),
            (None, Some((text, _))) => {
                std::fs::create_dir_all(stated).map_err(|e| format!("{}: {e}", stated.display()))?;
                let f = stated.join(format!("{id}.txt"));
                std::fs::write(&f, text).map_err(|e| format!("{}: {e}", f.display()))?;
                f
            }
            (None, None) => continue,
        };
        out.push((format!("texts/{id}.txt"), from));
    }
    out.extend(parts);
    out.extend(terms);
    Ok(out)
}

/// The entries of a `qt_attribution.json`, one object or an array of them. Qt's attribution files
/// hold raw tabs and line breaks inside their strings, which its own reader takes and strict JSON
/// does not: every control character is read as a space. None when it does not read.
pub fn attribution_entries(text: &str) -> Option<Vec<Value>> {
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    match serde_json::from_str::<Value>(&text).ok()? {
        Value::Array(v) => Some(v),
        o @ Value::Object(_) => Some(vec![o]),
        _ => None,
    }
}

/// The licence files an attribution entry names, from its own folder: its `LicenseFile`, then
/// every one of its `LicenseFiles`.
pub fn attribution_files(e: &Value) -> Vec<String> {
    e["LicenseFile"].as_str().into_iter().chain(e["LicenseFiles"].as_array().into_iter().flatten().filter_map(|f| f.as_str())).map(str::to_string).collect()
}

/// Where the sources of what the bundle carries beside the crates lie: Qt's and KDDockWidgets'.
pub fn source_of(name: &str, version: &str) -> String {
    let minor = version.rsplit_once('.').map_or(version, |(m, _)| m);
    match name {
        "qt" => format!("https://download.qt.io/official_releases/qt/{minor}/{version}/single/qt-everywhere-src-{version}.tar.xz"),
        "kddockwidgets" => format!("https://github.com/KDAB/KDDockWidgets/releases/tag/v{version}"),
        "icu" => format!("https://github.com/unicode-org/icu/releases/tag/release-{}", version.replace('.', "-")),
        _ => String::new(),
    }
}

/// The bundle's `licenses/` at `dest`, from the component list `sbom` of `commit` in the
/// repository at `root`: each component's and each package by path's licence files of its top
/// folder as git stores them (`components/<name>/`), each crate's from `vendored` (as
/// [`keep_vendored`] kept them, `crates/<name>-<version>/`), Qt's and KDDockWidgets' texts when the
/// list names them (`qt/`: Debian's own copies of the LGPL and GPL, and Qt's own SPDX documents of
/// the modules `qt_docs` names, which name the third-party code inside them and its licences,
/// docs/questions.md Q450; `kddockwidgets/`: its `LICENSE.txt`, every file of its `LICENSES/` and
/// its `3RDPARTY.md` from `kdd_doc`), and `THIRD-PARTY.md` naming every entry, its source, its
/// licence and the files kept for it. A component's or a package by path's licence files are
/// taken at any depth of its folder, a `LICENSES/` folder whole.
#[allow(clippy::too_many_arguments)]
pub fn assemble(sbom: &str, root: &Path, commit: &str, vendored: &Path, kdd_doc: Option<&Path>, licences_dir: &Path, qt_docs: &[std::path::PathBuf], qt_texts: &[(String, std::path::PathBuf)], dest: &Path) -> Result<(), VmError> {
    let io = |e: String| VmError::Io(std::io::Error::other(e));
    let doc: Value = serde_json::from_str(sbom).map_err(|e| io(format!("the component list does not read: {e}")))?;
    std::fs::create_dir_all(dest)?;
    let mut rows: Vec<String> = Vec::new();
    for c in doc["components"].as_array().into_iter().flatten() {
        let (name, version) = (c["name"].as_str().unwrap_or_default(), c["version"].as_str().unwrap_or_default());
        let mut files: Vec<String> = Vec::new();
        let source;
        if let Some(dir) = property(c, "veredas:path") {
            // A component or a package by path: its folder's own files at the commit, a package's
            // nested in it (a folder holding a manifest with `[package]`) left to that package.
            source = if dir.is_empty() { "this repository, its root".to_string() } else { format!("this repository, {dir}") };
            let to = format!("components/{name}");
            let blob = |path: &str| crate::git::run(root, &["cat-file", "blob", &format!("{commit}:{path}")]).map_err(|e| io(e.to_string()));
            let from_root = |f: &str| if dir.is_empty() { f.to_string() } else { format!("{dir}/{f}") };
            // Its files alone (`<mode> blob <id>\t<path>`): a submodule's entry is no file of it.
            let listing = crate::git::run(root, &["ls-tree", "-r", "-z", &format!("{commit}:{dir}")]).map_err(|e| io(e.to_string()))?.unwrap_or_default();
            let all: Vec<String> = listing
                .split(|b| *b == 0)
                .filter_map(|e| {
                    let e = String::from_utf8_lossy(e).into_owned();
                    let (head, path) = e.split_once('\t')?;
                    (head.split(' ').nth(1) == Some("blob")).then(|| path.to_string())
                })
                .collect();
            let mut nested: Vec<String> = Vec::new();
            for m in all.iter().filter_map(|p| p.strip_suffix("/Cargo.toml")) {
                let text = blob(&from_root(&format!("{m}/Cargo.toml")))?.unwrap_or_default();
                let manifest = String::from_utf8_lossy(&text).parse::<toml::Table>().unwrap_or_default();
                if manifest.contains_key("package") || manifest.contains_key("project") {
                    nested.push(format!("{m}/"));
                }
            }
            let mut paths: Vec<String> = all.into_iter().filter(|p| is_licence_path(p) && !nested.iter().any(|n| p.starts_with(n.as_str()))).collect();
            // The file its `license-file` names, wherever it lies in the repository: at its own
            // path inside the folder, by its name at the folder's top outside it (as `cargo
            // package` puts it), under `license-file/` when a file of the folder has that name.
            let mut stated: Option<(String, String)> = None;
            if let Some(file) = licence_file(c) {
                let p = within(file).ok_or_else(|| io(format!("{name} names its licence file {file}, outside the repository")))?;
                let inside = if dir.is_empty() { Some(p.as_str()) } else { p.strip_prefix(&format!("{dir}/")) };
                match inside {
                    Some(rel) => {
                        if !paths.iter().any(|x| x == rel) {
                            paths.push(rel.to_string());
                        }
                    }
                    None => {
                        let base = Path::new(&p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let at = if paths.contains(&base) { format!("license-file/{base}") } else { base };
                        stated = Some((at, p.clone()));
                    }
                }
            }
            let mut carried: Vec<(String, String)> = paths.into_iter().map(|f| (f.clone(), from_root(&f))).collect();
            carried.extend(stated);
            for (f, from) in carried {
                let text = blob(&from)?.ok_or_else(|| io(format!("{name}'s licence file {from} is not a file of commit {commit}")))?;
                let at = dest.join(&to).join(&f);
                if let Some(parent) = at.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(at, text)?;
                files.push(format!("{to}/{f}"));
            }
            files.sort();
        } else if c["purl"].as_str().is_some_and(|p| p.starts_with("pkg:cargo/")) {
            source = c["purl"].as_str().unwrap_or_default().to_string();
            let folder = format!("{name}-{version}");
            let from = vendored.join(&folder);
            for f in files_under(&from)? {
                let at = dest.join("crates").join(&folder).join(&f);
                if let Some(parent) = at.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::copy(from.join(&f), at)?;
                files.push(format!("crates/{folder}/{f}"));
            }
        } else if name == "icu" && c["purl"].as_str().is_some_and(|p| p.starts_with("pkg:generic/")) {
            // The ICU Qt loads (C-295's twelfth round): its terms are among Qt's texts, taken from
            // ICU's own release (Q450), named here where they lie.
            source = source_of(name, version);
            if qt_texts.iter().any(|(rel, _)| rel == "icu/LICENSE") {
                files.push("qt/icu/LICENSE".to_string());
            }
        } else {
            // Qt or KDDockWidgets, which the bundle carries in `lib/qt/`.
            source = source_of(name, version);
            let texts: Vec<(String, std::path::PathBuf)> = match name {
                "qt" => ["LGPL-3", "GPL-2", "GPL-3"]
                    .iter()
                    .map(|t| (t.to_string(), licences_dir.join(t)))
                    .chain(qt_docs.iter().filter_map(|d| d.file_name().map(|n| (format!("sbom/{}", n.to_string_lossy()), d.clone()))))
                    .chain(qt_texts.iter().cloned())
                    .collect(),
                _ => match kdd_doc {
                    Some(d) => {
                        let mut t = vec![("LICENSE.txt".to_string(), d.join("LICENSE.txt"))];
                        if d.join("3RDPARTY.md").is_file() {
                            t.push(("3RDPARTY.md".to_string(), d.join("3RDPARTY.md")));
                        }
                        t.extend(files_under(&d.join("LICENSES"))?.into_iter().map(|f| (format!("LICENSES/{f}"), d.join("LICENSES").join(&f))));
                        t
                    }
                    None => Vec::new(),
                },
            };
            for (f, from) in texts {
                let at = dest.join(name).join(&f);
                if let Some(parent) = at.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::copy(&from, &at).map_err(|e| io(format!("{name}'s licence text {}: {e}", from.display())))?;
                files.push(format!("{name}/{f}"));
            }
        }
        rows.push(format!("| {name} | {version} | {} | {source} | {} |", licence_of(c), if files.is_empty() { "none shipped".to_string() } else { files.join(", ") }));
    }
    let release = doc["metadata"]["component"]["version"].as_str().unwrap_or_default();
    let text = format!(
        "# What this release carries, and under which licences\n\n\
         Release {release}, cut from commit {commit}. Every component of the suite and every package its \
         components' builds may compile, with the licence its own manifest states, where it comes \
         from, and the licence files it ships, kept beside this file. `sbom.cdx.json` at the bundle's \
         root names the same packages for scanners.\n\n\
         Oficina (`veredas-oficina`) is GPL-3.0-or-later: a bundle holding it that is handed out goes \
         with its corresponding source, this repository at the commit above and the vendored crates \
         its build compiled.\n\n\
         | Package | Version | Licence | Source | Files |\n|---|---|---|---|---|\n{}\n",
        rows.join("\n")
    );
    std::fs::write(dest.join("THIRD-PARTY.md"), text)?;
    Ok(())
}

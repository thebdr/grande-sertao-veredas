//! The cache outside the repository (`~/.cache/veredas/alforge/`, or `ALFORGE_CACHE`): the base
//! image, downloaded once and checked against its pinned SHA-512 on every use, and the builder
//! machine's disk, built once per toolchain. Large files are never committed (the plan's rule).

use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256, Sha512};

use crate::machine::Recipe;
use crate::vm::{self, VmError};

/// The cache folder, made if absent.
pub fn dir() -> Result<PathBuf, std::io::Error> {
    let d = match std::env::var_os("ALFORGE_CACHE") {
        Some(d) => PathBuf::from(d),
        None => {
            let home = std::env::var_os("HOME").ok_or_else(|| std::io::Error::other("HOME is not set"))?;
            PathBuf::from(home).join(".cache/veredas/alforge")
        }
    };
    std::fs::create_dir_all(&d)?;
    std::path::absolute(&d)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A file's SHA-512, read in pieces.
pub fn sha512(p: &Path) -> Result<String, std::io::Error> {
    let mut h = Sha512::new();
    let mut f = std::fs::File::open(p)?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok(hex(&h.finalize()));
        }
        h.update(&buf[..n]);
    }
}

/// A file's SHA-256, read in pieces.
pub fn sha256(p: &Path) -> Result<String, std::io::Error> {
    let mut h = Sha256::new();
    let mut f = std::fs::File::open(p)?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok(hex(&h.finalize()));
        }
        h.update(&buf[..n]);
    }
}

/// A text's SHA-256.
pub fn sha256_text(t: &str) -> String {
    hex(&Sha256::digest(t.as_bytes()))
}

/// The base image, downloaded once from its pinned address and checked against its pinned SHA-512
/// every time it is handed out; a file that does not match is refused, never used.
pub fn base_image(r: &Recipe) -> Result<PathBuf, VmError> {
    base_image_in(&dir()?, r)
}

/// [`base_image`] with its cache at `cache`: the base downloaded there once, and refused, both
/// digests named, unless it matches the recipe's pinned SHA-512.
pub fn base_image_in(cache: &Path, r: &Recipe) -> Result<PathBuf, VmError> {
    let path = cache.join(r.base_name());
    if !path.exists() {
        let part = path.with_extension("part");
        eprintln!("alforge: downloading {} once into {}", r.base.url, path.display());
        vm::run("curl", &["-sSfL", "--retry", "3", "-o", &part.display().to_string(), &r.base.url], None)?;
        std::fs::rename(&part, &path)?;
    }
    let got = sha512(&path)?;
    if got != r.base.sha512 {
        return Err(VmError::Failed {
            program: "the base image's check".into(),
            status: "refused".into(),
            stderr: format!("{} has SHA-512 {got}, the recipe pins {}", path.display(), r.base.sha512),
        });
    }
    Ok(path)
}

/// The texts of the licences the Qt a release carries names (docs/questions.md Q450, ruled
/// 2026-12-08 "Every licence text"): each of the recipe's licence sources (Qt's source archives and
/// ICU's release) downloaded once into the cache's `qt-licences/` and refused, both digests named,
/// unless it matches its pinned SHA-256; then the top-level `LICENSES/` and `LICENSE` of each taken
/// out, once, into `qt-licences/<version>/<archive>/`. Hands back `qt-licences/<version>/`.
pub fn qt_licence_texts(q: &crate::machine::Qt) -> Result<PathBuf, VmError> {
    qt_licence_texts_in(&dir()?, q)
}

/// [`qt_licence_texts`] with its cache at `cache`.
pub fn qt_licence_texts_in(cache: &Path, q: &crate::machine::Qt) -> Result<PathBuf, VmError> {
    let folder = cache.join("qt-licences");
    std::fs::create_dir_all(&folder)?;
    let out = folder.join(&q.version);
    let sources = q.licence_sources().map_err(|e| VmError::Failed { program: "the recipe".into(), status: "refused".into(), stderr: e })?;
    for s in sources {
        let file = folder.join(s.file_name());
        if !file.exists() {
            let part = folder.join(format!("{}.part", s.file_name()));
            eprintln!("alforge: downloading {} once into {}", s.url, file.display());
            vm::run("curl", &["-sSfL", "--retry", "3", "-o", &part.display().to_string(), &s.url], None)?;
            std::fs::rename(&part, &file)?;
        }
        let got = sha256(&file)?;
        if got != s.sha256 {
            return Err(VmError::Failed {
                program: "a licence source's check".into(),
                status: "refused".into(),
                stderr: format!("{} has SHA-256 {got}, the recipe pins {}", file.display(), s.sha256),
            });
        }
        let stem = [".tar.xz", ".tar.gz", ".tgz"].iter().find_map(|e| s.file_name().strip_suffix(e)).unwrap_or(s.file_name());
        let to = out.join(stem);
        if to.is_dir() {
            continue;
        }
        // Its members `<top>/LICENSES/<file>` and `<top>/LICENSE`, and every third-party part's
        // licence files its `qt_attribution.json` files name (`LicenseFile`, `LicenseFiles`, from
        // their own folder), taken out into a folder of the call's own, then moved into place whole.
        let taking = out.join(format!("{stem}.part"));
        let _ = std::fs::remove_dir_all(&taking);
        std::fs::create_dir_all(&taking)?;
        let take = |names: &[String]| -> Result<(), VmError> {
            if names.is_empty() {
                return Ok(());
            }
            let mut args: Vec<String> = vec!["-xf".into(), file.display().to_string(), "-C".into(), taking.display().to_string()];
            args.extend(names.iter().cloned());
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            vm::run("tar", &words, None).map(|_| ())
        };
        let members = vm::run("tar", &["-tf", &file.display().to_string()], None)?;
        let member_set: std::collections::BTreeSet<&str> = members.lines().collect();
        let wanted: Vec<String> = members
            .lines()
            .filter(|m| {
                let parts: Vec<&str> = m.split('/').collect();
                match parts.as_slice() {
                    [_, "LICENSE"] => true,
                    [_, "LICENSES", f] => !f.is_empty(),
                    _ => false,
                }
            })
            .map(str::to_string)
            .collect();
        let attributions: Vec<String> = members.lines().filter(|m| m.ends_with("/qt_attribution.json")).map(str::to_string).collect();
        take(&wanted)?;
        take(&attributions)?;
        let mut named: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for a in &attributions {
            // Qt's attribution files hold raw tabs and line breaks inside their strings, which its
            // own reader takes and strict JSON does not: every control character read as a space.
            let text: String = std::fs::read_to_string(taking.join(a)).unwrap_or_default().chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
            let json: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
            let entries: Vec<&serde_json::Value> = match &json {
                serde_json::Value::Array(v) => v.iter().collect(),
                other => vec![other],
            };
            let folder = a.rsplit_once('/').map(|(f, _)| f).unwrap_or_default();
            for e in entries {
                let files = e["LicenseFile"].as_str().into_iter().map(str::to_string).chain(e["LicenseFiles"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)));
                for f in files {
                    let path = crate::inputs::landed(&format!("/{folder}/{f}")).display().to_string();
                    let path = path.trim_start_matches('/').to_string();
                    if member_set.contains(path.as_str()) {
                        named.insert(path);
                    }
                }
            }
        }
        take(&named.into_iter().collect::<Vec<_>>())?;
        std::fs::rename(&taking, &to)?;
    }
    Ok(out)
}

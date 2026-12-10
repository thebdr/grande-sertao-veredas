//! The tester machine's recipe data: `veredas-machine`, version 1
//! (`tools/alforge/maquina/maquina.toml`). The base image and the libraries it offers, the builder
//! machine and the tester machine; every choice the architect rules is a key here, not code.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use thiserror::Error;
use veredas_core::schema::{self, HeaderError};

pub const FORMAT: &str = "veredas-machine";
pub const VERSION: u32 = 1;
const NOUN: &str = "a machine recipe";

#[derive(Debug, Error)]
pub enum RecipeError {
    #[error(transparent)]
    Header(#[from] HeaderError),
    #[error("{NOUN}: {0}")]
    Invalid(String),
    #[error("{}: {source}", path.display())]
    Read { path: PathBuf, source: std::io::Error },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    #[allow(dead_code)]
    format: toml::Value,
    #[allow(dead_code)]
    version: toml::Value,
    pub base: Base,
    pub builder: Builder,
    pub machine: Machine,
    /// What Qt WebEngine's runtime takes from the system, when stated (docs/alforge-plan.md, "Qt
    /// WebEngine in the bundle"). A recipe from before names none and still reads.
    #[serde(default)]
    pub webengine: Option<WebEngine>,
}

/// The distribution's packages holding the libraries Qt WebEngine's runtime loads from the system
/// beside the bundle's own Qt: the builder always holds them (a window that links WebEngine is
/// linked and started against them), the tester machine installs them only when its release's
/// bundle carries WebEngine ([`crate::bundle::carries_webengine`]).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WebEngine {
    pub packages: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Base {
    pub url: String,
    pub sha512: String,
    pub glibc: String,
    pub glibcxx: String,
    pub cxxabi: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Builder {
    pub cpus: u32,
    pub memory_mb: u32,
    pub disk_gb: u32,
    pub packages: Vec<String>,
    /// Qt and KDDockWidgets for Oficina's window (docs/questions.md Q443, Q446), when stated.
    #[serde(default)]
    pub qt: Option<Qt>,
}

/// The Qt a release's window is built with and carries: the development machine's copies, at these
/// versions.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Qt {
    pub version: String,
    pub kddockwidgets: String,
    /// The ICU this Qt loads and the bundle carries beside it in `lib/qt/lib` (its `libicu*.so.<major>`),
    /// which Qt's own documents name as a library of its own: listed with Qt (C-295's twelfth
    /// round), the cut holding the staged libraries to its major version. A recipe from before
    /// names none.
    #[serde(default)]
    pub icu: Option<String>,
    /// Where the texts of the licences Qt's own documents name come from (docs/questions.md Q450,
    /// ruled 2026-12-08 "Every licence text"): Qt's source archives and ICU's release, each
    /// downloaded once into the cache and refused unless it matches its pinned SHA-256; their
    /// top-level `LICENSES/` and `LICENSE` are what a bundle takes of them. A recipe from before
    /// the ruling names none and still reads (a commit's component list reads its recipe); a cut or
    /// a build with Qt refuses it (`licence_sources`).
    #[serde(default)]
    pub licences: Vec<Source>,
}

impl Qt {
    /// The sources of its licences' texts, refused when the recipe names none: a bundle carrying Qt
    /// carries the text of every licence its documents name (docs/questions.md Q450).
    pub fn licence_sources(&self) -> Result<&[Source], String> {
        if self.licences.is_empty() {
            return Err("`builder.qt.licences` names no source of the texts of Qt's licences (docs/questions.md Q450)".into());
        }
        Ok(&self.licences)
    }
}

/// An archive downloaded once: its https address and its SHA-256.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub url: String,
    pub sha256: String,
}

impl Source {
    /// Its file name, the last part of its address.
    pub fn file_name(&self) -> &str {
        self.url.rsplit('/').next().unwrap_or_default()
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Machine {
    pub cpus: u32,
    pub memory_mb: u32,
    pub disk_gb: u32,
    pub hardware_version: u32,
    pub user: String,
    pub password: String,
    pub packages: Vec<String>,
    pub remove: Vec<String>,
    pub supervisao_port: u16,
}

fn is_package(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"+-.".contains(&b))
}

impl Recipe {
    pub fn load(text: &str) -> Result<Recipe, RecipeError> {
        schema::check(text, NOUN, FORMAT, VERSION)?;
        let r: Recipe = toml::from_str(text).map_err(|e| RecipeError::Invalid(e.message().to_string()))?;
        if !r.base.url.starts_with("https://") {
            return Err(RecipeError::Invalid(format!("`base.url` is `{}`, not an https address", r.base.url)));
        }
        if r.base.sha512.len() != 128 || !r.base.sha512.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) {
            return Err(RecipeError::Invalid("`base.sha512` is not 128 lowercase hexadecimal characters".into()));
        }
        for s in r.builder.qt.iter().flat_map(|q| &q.licences) {
            if !s.url.starts_with("https://") || ![".tar.xz", ".tgz", ".tar.gz"].iter().any(|e| s.file_name().ends_with(e)) {
                return Err(RecipeError::Invalid(format!("`builder.qt.licences` holds `{}`, not the https address of a .tar.xz, .tgz or .tar.gz archive", s.url)));
            }
            if s.sha256.len() != 64 || !s.sha256.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) {
                return Err(RecipeError::Invalid(format!("`builder.qt.licences`' {} has no SHA-256 of 64 lowercase hexadecimal characters", s.file_name())));
            }
        }
        let qt = r.builder.qt.iter().flat_map(|q| [("builder.qt.version", &q.version), ("builder.qt.kddockwidgets", &q.kddockwidgets)].into_iter().chain(q.icu.iter().map(|v| ("builder.qt.icu", v))));
        for (key, v) in [("base.glibc", &r.base.glibc), ("base.glibcxx", &r.base.glibcxx), ("base.cxxabi", &r.base.cxxabi)].into_iter().chain(qt) {
            if !v.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) {
                return Err(RecipeError::Invalid(format!("`{key}` is `{v}`, not a version of dotted digits")));
            }
        }
        for p in r.builder.packages.iter().chain(&r.machine.packages).chain(&r.machine.remove).chain(r.webengine.iter().flat_map(|w| &w.packages)) {
            if !is_package(p) {
                return Err(RecipeError::Invalid(format!("`{p}` is not a package's name")));
            }
        }
        if r.machine.user.is_empty() || !r.machine.user.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) {
            return Err(RecipeError::Invalid(format!("`machine.user` is `{}`, not a lowercase login", r.machine.user)));
        }
        if r.machine.password.is_empty() || r.machine.password.contains(['\n', '"', '\'', '\\', ':']) {
            return Err(RecipeError::Invalid("`machine.password` is empty or holds a quote, a backslash, a colon or a line break".into()));
        }
        Ok(r)
    }

    pub fn load_file(path: &Path) -> Result<Recipe, RecipeError> {
        let text = std::fs::read_to_string(path).map_err(|source| RecipeError::Read { path: path.to_path_buf(), source })?;
        Recipe::load(&text)
    }

    /// The packages of Qt WebEngine's runtime, none when the recipe names none.
    pub fn webengine_packages(&self) -> &[String] {
        self.webengine.as_ref().map_or(&[], |w| &w.packages)
    }

    /// The packages the builder machine is provisioned with: its own, then Qt WebEngine's runtime's,
    /// which a window that links WebEngine is linked and started against.
    pub fn builder_packages(&self) -> Vec<String> {
        self.builder.packages.iter().chain(self.webengine_packages()).cloned().collect()
    }

    /// The packages the tester machine installs for a bundle (`carries_webengine`: whether it holds
    /// Qt WebEngine's runtime, [`crate::bundle::carries_webengine`]): the machine's own, and
    /// WebEngine's runtime's when the bundle carries it, refused when the recipe names none of them.
    pub fn machine_packages(&self, carries_webengine: bool) -> Result<Vec<String>, String> {
        if !carries_webengine {
            return Ok(self.machine.packages.clone());
        }
        if self.webengine_packages().is_empty() {
            return Err("the bundle carries Qt WebEngine's runtime and the recipe names none of the packages it takes from the system (`[webengine] packages`)".into());
        }
        Ok(self.machine.packages.iter().chain(self.webengine_packages()).cloned().collect())
    }

    /// The base image's file name, the last part of its address.
    pub fn base_name(&self) -> &str {
        self.base.url.rsplit('/').next().unwrap_or("base.qcow2")
    }
}

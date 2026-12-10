//! C-291, the parts of the cut that need no machine: an executable's needs read from `objdump -p`
//! and held to the tester machine's libraries; `SHA256SUMS` written and every disagreement named;
//! the manifest the cut writes read back by the reader; the recipe file read and refused by key;
//! the cut refusing a tree that differs from HEAD and a release already cut, a cargo configuration
//! that changes the suite's build, and an executable loading a library by path or the engine; the run together
//! refused for every way the plant is not running, each named; a real cut's suite run through the
//! commit's gate, seen through stand-ins for `cargo nextest` and `flock`. The run of a real bundle is `tests/cut.rs` (feature
//! `corte`).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use alforge::builder;
use alforge::bundle;
use alforge::cut::{self, CutError, Options};
use alforge::machine::{Recipe, RecipeError};
use alforge::manifest;
use alforge::together::{self, Answer, Report};
use alforge::vm::{self, VmError};
use serde_json::{Value, json};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn recipe() -> Recipe {
    Recipe::load_file(&repo_root().join("tools/alforge/maquina/maquina.toml")).unwrap()
}

/// What `objdump -p` prints of a dynamic executable's version references (abridged from portal's,
/// built on the development machine).
const OBJDUMP: &str = "\nVersion References:\n  required from libgcc_s.so.1:\n    0x0b792650 0x00 13 GCC_3.0\n    0x09276fd3 0x00 10 GCC_4.2.0\n  required from libstdc++.so.6:\n    0x0bafd179 0x00 14 CXXABI_1.3.15\n    0x08922974 0x00 09 GLIBCXX_3.4\n    0x02297f89 0x00 07 GLIBCXX_3.4.29\n    0x056bafd3 0x00 05 CXXABI_1.3\n    0x08922979 0x00 04 GLIBCXX_3.4.9\n  required from libm.so.6:\n    0x06969194 0x00 12 GLIBC_2.44\n    0x09691a75 0x00 03 GLIBC_2.2.5\n  required from libc.so.6:\n    0x06969188 0x00 16 GLIBC_2.38\n    0x069691b4 0x00 15 GLIBC_2.34\n    0x09691974 0x00 08 GLIBC_2.3.4\n";

#[test]
fn an_executables_needs_are_its_newest_versions_and_held_to_the_machines() {
    let n = bundle::needs(OBJDUMP);
    let got: Vec<(&str, &str)> = n.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    assert_eq!(got, [("CXXABI", "1.3.15"), ("GLIBC", "2.44"), ("GLIBCXX", "3.4.29")]);
    assert!(bundle::newer_than("2.44", "2.41") && bundle::newer_than("3.4.33", "3.4.9") && bundle::newer_than("2.3.4", "2.3"));
    assert!(!bundle::newer_than("2.41", "2.41") && !bundle::newer_than("2.2.5", "2.41") && !bundle::newer_than("1.3.15", "1.3.15"));
    let r = recipe();
    assert_eq!((r.base.glibc.as_str(), r.base.glibcxx.as_str(), r.base.cxxabi.as_str()), ("2.41", "3.4.33", "1.3.15"));
    assert_eq!(
        bundle::check_needs("veredas-portal", &n, &r),
        vec!["veredas-portal needs GLIBC_2.44, the tester machine offers GLIBC_2.41: it would not start there".to_string()]
    );
    let built_there = OBJDUMP.replace("GLIBC_2.44", "GLIBC_2.29");
    assert_eq!(bundle::check_needs("veredas-portal", &bundle::needs(&built_there), &r), Vec::<String>::new());
    let newer_cxx = OBJDUMP.replace("GLIBCXX_3.4.29", "GLIBCXX_3.4.34").replace("CXXABI_1.3.15", "CXXABI_1.3.16").replace("GLIBC_2.44", "GLIBC_2.41");
    assert_eq!(
        bundle::check_needs("x", &bundle::needs(&newer_cxx), &r),
        vec![
            "x needs GLIBCXX_3.4.34, the tester machine offers GLIBCXX_3.4.33: it would not start there".to_string(),
            "x needs CXXABI_1.3.16, the tester machine offers CXXABI_1.3.15: it would not start there".to_string(),
        ]
    );
    // The bench's executable, which links no C++, needs none of the C++ library's versions.
    assert!(!bundle::needs("required from libc.so.6:\n 0x0 0x00 02 GLIBC_2.34\n").contains_key("GLIBCXX"));
}

#[test]
fn a_shipped_file_loading_a_library_by_its_path_or_the_engine_shared_is_refused() {
    // `objdump -p`'s own lines of a dynamic executable.
    let clean = "Dynamic Section:\n  NEEDED               libc.so.6\n  NEEDED               ld-linux-x86-64.so.2\n  SONAME               /opt/x/libself.so\n  RUNPATH              $ORIGIN/../lib/qt/lib\n";
    assert_eq!(bundle::check_libraries("veredas-portal", clean), Vec::<String>::new());
    let dev = "  NEEDED               /home/u/.cache/veredas/duckdb-shared/1.10504.0/libduckdb_1_10504_0.so\n  NEEDED               libc.so.6\n";
    assert_eq!(
        bundle::check_libraries("veredas-portal", dev),
        vec!["veredas-portal links the database engine as a shared library (`NEEDED /home/u/.cache/veredas/duckdb-shared/1.10504.0/libduckdb_1_10504_0.so`): a release links it static, as shipped".to_string()]
    );
    assert_eq!(
        bundle::check_libraries("veredas-portal", "  NEEDED               libduckdb.so\n"),
        vec!["veredas-portal links the database engine as a shared library (`NEEDED libduckdb.so`): a release links it static, as shipped".to_string()]
    );
    assert_eq!(
        bundle::check_libraries("lib/qt/lib/libx.so", "  NEEDED               /opt/my lib/libfoo.so.1\n"),
        vec!["lib/qt/lib/libx.so loads `/opt/my lib/libfoo.so.1` by its path on the machine that built it (`NEEDED`): the tester machine has no such file".to_string()]
    );
    assert_eq!(bundle::check_libraries("x", "  NEEDEDX              /opt/a.so\n"), Vec::<String>::new());
    // Real executables, linked here as portal's are against the development engine (its name its
    // path, docs/portal-plan.md C-104), refused by the bundle by that path; a plain one beside it
    // passes.
    let d = tempfile::tempdir().unwrap();
    let base = d.path().canonicalize().unwrap();
    let lib = base.join("libduckdb_veredas.so");
    std::fs::write(base.join("e.c"), "int engine(void) { return 1; }\n").unwrap();
    std::fs::write(base.join("m.c"), "int engine(void);\nint main(void) { return engine(); }\n").unwrap();
    std::fs::write(base.join("p.c"), "int main(void) { return 0; }\n").unwrap();
    std::fs::create_dir(base.join("bin")).unwrap();
    let cc = |args: &[&str]| assert!(Command::new("cc").args(args).current_dir(&base).status().unwrap().success(), "cc {args:?}");
    cc(&["-shared", "-fPIC", "-o", &lib.display().to_string(), &format!("-Wl,-soname,{}", lib.display()), "e.c"]);
    cc(&["-o", "bin/veredas-portal", "m.c", &lib.display().to_string()]);
    cc(&["-o", "bin/veredas-maquinar", "p.c"]);
    let work = tempfile::tempdir().unwrap();
    let bins = ["veredas-maquinar".to_string(), "veredas-portal".to_string()];
    let e = bundle::assemble(&recipe(), &repo_root(), &"0".repeat(40), "veredas-x", &base.join("bin"), &bins, &[], "", "", work.path()).unwrap_err();
    let VmError::Failed { stderr, .. } = e else { panic!("{e}") };
    assert_eq!(stderr, format!("veredas-portal links the database engine as a shared library (`NEEDED {}`): a release links it static, as shipped", lib.display()));
    // A program Qt starts from the staged folder (Qt WebEngine's process, `libexec/`) held as its
    // libraries are: one loading a library by its path refused by name (C-291's WebEngine round 1).
    let web = base.join("libweb.so");
    cc(&["-shared", "-fPIC", "-o", &web.display().to_string(), &format!("-Wl,-soname,{}", web.display()), "e.c"]);
    std::fs::create_dir_all(base.join("qt/libexec")).unwrap();
    cc(&["-o", "qt/libexec/QtWebEngineProcess", "m.c", &web.display().to_string()]);
    let work = tempfile::tempdir().unwrap();
    let e = bundle::assemble(&recipe(), &repo_root(), &"0".repeat(40), "veredas-x", &base.join("bin"), &bins[..1], &[], "", "", work.path()).unwrap_err();
    let VmError::Failed { stderr, .. } = e else { panic!("{e}") };
    assert_eq!(stderr, format!("lib/qt/libexec/QtWebEngineProcess loads `{}` by its path on the machine that built it (`NEEDED`): the tester machine has no such file", web.display()));
}

#[test]
fn the_suite_runs_only_where_cargos_configuration_changes_nothing_it_builds() {
    // A package linking `veredasguard` whose build script fails when it runs: a build that succeeds
    // ran none, an override given in its place. Built by the real cargo in the suite's environment.
    let tmp = alforge::cache::dir().unwrap().join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let d = tempfile::Builder::new().prefix("alforge-config-").tempdir_in(&tmp).unwrap();
    let base = d.path().canonicalize().unwrap();
    let (up, tree, home) = (base.join("up"), base.join("up/tree"), base.join("home"));
    std::fs::create_dir_all(tree.join("src")).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(tree.join("Cargo.toml"), "[package]\nname = \"guarded\"\nversion = \"0.1.0\"\nedition = \"2024\"\nlinks = \"veredasguard\"\nbuild = \"build.rs\"\n\n[workspace]\n").unwrap();
    std::fs::write(tree.join("build.rs"), "fn main() { panic!(\"the build script ran\"); }\n").unwrap();
    std::fs::write(tree.join("src/lib.rs"), "").unwrap();
    let host = host();
    let table = format!("[target.{host}.veredasguard]\nrustc-link-search = []\n");
    let builds = |home: &Path| {
        cut::suite_command(&tree, &tmp, &["cargo", "build", "--offline", "--quiet"], std::env::vars_os())
            .env("CARGO_HOME", home)
            .env("CARGO_TARGET_DIR", base.join("target"))
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success()
    };
    // What the check finds in the files made here (the machine's own above them aside).
    let found = |home: Option<&Path>| -> Vec<String> { cut::cargo_overrides(&tree, home).into_iter().filter(|l| l.starts_with(&base.display().to_string())).collect() };
    let link = |file: &Path| format!("{}: `[target.{host}.veredasguard]` gives what the build script linking `veredasguard` would link (a `links` override)", file.display());
    assert!(!builds(&home), "no override: the build script runs");
    assert_eq!(found(Some(&home)), Vec::<String>::new());
    // In a folder above the tree.
    std::fs::create_dir_all(up.join(".cargo")).unwrap();
    std::fs::write(up.join(".cargo/config.toml"), &table).unwrap();
    assert!(builds(&home), "cargo reads the override above the tree");
    assert_eq!(found(Some(&home)), vec![link(&up.join(".cargo/config.toml"))]);
    // As portal's development table is put there: a link to a file elsewhere.
    std::fs::write(base.join("shared.toml"), &table).unwrap();
    std::fs::remove_file(up.join(".cargo/config.toml")).unwrap();
    std::os::unix::fs::symlink(base.join("shared.toml"), up.join(".cargo/config.toml")).unwrap();
    assert!(builds(&home), "cargo reads the override through a link");
    assert_eq!(found(Some(&home)), vec![link(&up.join(".cargo/config.toml"))]);
    // Included by a file there, its path relative to that file's folder.
    std::fs::remove_file(up.join(".cargo/config.toml")).unwrap();
    std::fs::write(up.join(".cargo/config.toml"), "include = [{ path = \"engine.toml\", optional = true }]\n").unwrap();
    std::fs::write(up.join(".cargo/engine.toml"), &table).unwrap();
    assert!(builds(&home), "cargo reads the override through an include");
    assert_eq!(found(Some(&home)), vec![link(&up.join(".cargo/engine.toml"))]);
    // In the cargo home, read when the suite's environment names it.
    std::fs::remove_dir_all(up.join(".cargo")).unwrap();
    std::fs::write(home.join("config.toml"), &table).unwrap();
    assert!(builds(&home), "cargo reads the override in its home");
    assert_eq!(found(Some(&home)), vec![link(&home.join("config.toml"))]);
    assert_eq!(found(None), Vec::<String>::new());
    std::fs::remove_file(home.join("config.toml")).unwrap();
    // Another source for a crate the lock names, `config` without its extension read too; an
    // include naming no file; a file that does not read.
    std::fs::create_dir_all(up.join(".cargo")).unwrap();
    std::fs::write(up.join(".cargo/config"), "paths = [\"/x\"]\n\n[patch.crates-io]\nfoo = { path = \"/x\" }\n").unwrap();
    std::fs::create_dir_all(tree.join(".cargo")).unwrap();
    std::fs::write(tree.join(".cargo/config.toml"), "include = [1]\n").unwrap();
    assert_eq!(
        found(Some(&home)),
        vec![
            format!("{}: an `include` that names no file", tree.join(".cargo/config.toml").display()),
            format!("{}: `[patch]` puts other sources in place of crates the lock names", up.join(".cargo/config").display()),
            format!("{}: `paths` puts local folders in place of crates the lock names", up.join(".cargo/config").display()),
        ]
    );
    std::fs::write(tree.join(".cargo/config.toml"), "[target\n").unwrap();
    let got = found(Some(&home));
    assert!(got[0].starts_with(&format!("{} does not read as cargo's configuration: ", tree.join(".cargo/config.toml").display())), "{got:?}");
    assert_eq!(got.len(), 3, "{got:?}");
    // A replacement of where crates come from (`[source]`), in the home: found too.
    std::fs::remove_dir_all(tree.join(".cargo")).unwrap();
    std::fs::remove_dir_all(up.join(".cargo")).unwrap();
    std::fs::write(home.join("config.toml"), "[source.crates-io]\nreplace-with = \"vendored\"\n\n[source.vendored]\ndirectory = \"/x\"\n").unwrap();
    assert_eq!(found(Some(&home)), vec![format!("{}: `[source]` puts other sources in place of where crates come from", home.join("config.toml").display())]);
}

#[test]
fn sums_cover_every_file_and_name_every_disagreement() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("bin")).unwrap();
    std::fs::write(d.path().join("bin/a"), "a").unwrap();
    std::fs::write(d.path().join("release.toml"), "r").unwrap();
    bundle::write_sums(d.path()).unwrap();
    assert_eq!(
        std::fs::read_to_string(d.path().join("SHA256SUMS")).unwrap(),
        "ca978112ca1bbdcafac231b39a23dc4da786eff8147c4e72b9807785afee48bb  bin/a\n\
         454349e422f05297191ead13e21d3db520e5abef52055e4964b82fb213f593a1  release.toml\n"
    );
    assert_eq!(bundle::verify_sums(d.path()).unwrap(), Vec::<String>::new());
    std::fs::write(d.path().join("bin/a"), "b").unwrap();
    std::fs::write(d.path().join("extra"), "x").unwrap();
    std::fs::remove_file(d.path().join("release.toml")).unwrap();
    assert_eq!(
        bundle::verify_sums(d.path()).unwrap(),
        ["bin/a does not match its sum", "extra is not in SHA256SUMS", "release.toml is in SHA256SUMS and not in the bundle"]
    );
}

/// The ICU a staged Qt loads (`libicuuc.so.<major>`) is the one the recipe names, or the cut is
/// refused, the component list naming it (C-295's twelfth round).
#[test]
fn the_staged_qt_loads_the_icu_the_recipe_names() {
    let d = tempfile::tempdir().unwrap();
    let lib = d.path().join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::write(lib.join("libQt6Core.so.6"), "").unwrap();
    std::fs::write(lib.join("libicuuc.so.73"), "").unwrap();
    std::fs::write(lib.join("libicui18n.so.73"), "").unwrap();
    assert_eq!(cut::icu_differs(Some("73.2"), &lib), None);
    assert_eq!(cut::icu_differs(Some("74.1"), &lib), Some("the staged Qt loads ICU 73 and the recipe names ICU 74.1 (`[builder.qt] icu`): the component list would name another".to_string()));
    assert_eq!(cut::icu_differs(None, &lib), Some("the staged Qt loads ICU 73, which the recipe names not (`[builder.qt] icu`): the component list would not name it".to_string()));
    std::fs::remove_file(lib.join("libicuuc.so.73")).unwrap();
    assert_eq!(cut::icu_differs(Some("73.2"), &lib), Some("the recipe names ICU 73.2 (`[builder.qt] icu`), which the staged Qt does not load".to_string()));
    assert_eq!(cut::icu_differs(None, &lib), None);
}

#[test]
fn the_manifest_a_cut_writes_reads_back_as_written() {
    let components = vec![
        ("orcl-std".to_string(), "2.0.0-alpha.1".to_string(), vec![]),
        ("veredas-portal".to_string(), "2.0.0-alpha.1".to_string(), vec!["veredas-portal".to_string()]),
    ];
    let release = semver::Version::parse("2.0.0-alpha.1").unwrap();
    let commit = "0123456789abcdef0123456789abcdef01234567";
    let text = cut::manifest_text(&release, commit, "x86_64-unknown-linux-gnu", "rustc 1.100.0 (0ef1bc386 2026-11-09)", &components, cut::SUITE);
    let m = manifest::load(&text).unwrap();
    assert_eq!(
        (m.release.to_string(), m.commit.as_str(), m.target.as_str(), m.toolchain.as_str()),
        ("2.0.0-alpha.1".to_string(), commit, "x86_64-unknown-linux-gnu", "rustc 1.100.0 (0ef1bc386 2026-11-09)")
    );
    let got: Vec<(String, String, Vec<String>)> = m.components.iter().map(|c| (c.name.clone(), c.version.to_string(), c.bins.clone())).collect();
    assert_eq!(got, components);
    assert_eq!((m.tested.suite.as_str(), m.tested.together.as_str()), ("tools/gate.sh --workspace --profile default", "the bundle's bench and supervisão on its plant"));
    let trial = manifest::load(&cut::manifest_text(&release, commit, "x86_64-unknown-linux-gnu", "rustc 1", &components, cut::NOT_RUN)).unwrap();
    assert_eq!(trial.tested.suite, "not run: a trial cut");
    // The components the commit leaves out (docs/questions.md Q451): named, read back; none, no key.
    assert_eq!(m.left_out, Vec::<String>::new());
    assert!(!text.contains("left-out"));
    let out = vec!["orcl-runtime".to_string(), "veredas-controlador".to_string()];
    let text = cut::manifest_text_leaving_out(&release, commit, "x86_64-unknown-linux-gnu", "rustc 1", &components, &out, cut::SUITE);
    assert!(text.contains("\nleft-out = [\"orcl-runtime\", \"veredas-controlador\"]\n"), "{text}");
    assert_eq!(manifest::load(&text).unwrap().left_out, out);
}

#[test]
fn the_recipe_is_read_through_cores_header_and_refused_by_key() {
    let text = std::fs::read_to_string(repo_root().join("tools/alforge/maquina/maquina.toml")).unwrap();
    let r = Recipe::load(&text).unwrap();
    assert_eq!(r.base_name(), "debian-13-generic-amd64-20261116-2664.qcow2");
    assert_eq!((r.builder.cpus, r.builder.memory_mb), (4, 6144), "one machine at a time takes at most 4 cores and 6 GB here");
    assert_eq!((r.machine.cpus, r.machine.memory_mb), (2, 4096));
    assert_eq!((r.machine.user.as_str(), r.machine.supervisao_port, r.machine.hardware_version), ("veredas", 8902, 14));
    let refused = |from: &str, to: &str| {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        Recipe::load(&text.replacen(from, to, 1)).unwrap_err().to_string()
    };
    assert_eq!(refused("format = \"veredas-machine\"", "format = \"veredas-bench\""), "`format` is `veredas-bench`, not `veredas-machine`");
    assert!(refused("cpus = 4", "cpu = 4").starts_with("a machine recipe: unknown field `cpu`"));
    assert_eq!(refused("url = \"https://cloud", "url = \"http://cloud"), "a machine recipe: `base.url` is `http://cloud.debian.org/images/cloud/trixie/20261116-2664/debian-13-generic-amd64-20261116-2664.qcow2`, not an https address");
    // The sources of Qt's licences' texts (docs/questions.md Q450): each an https archive with its
    // SHA-256, and some there.
    let q = r.builder.qt.as_ref().unwrap();
    // The ICU Qt loads, listed with it (C-295's twelfth round), a version of dotted digits.
    assert_eq!(q.icu.as_deref(), Some("73.2"));
    assert_eq!(refused("icu = \"73.2\"", "icu = \"v73\""), "a machine recipe: `builder.qt.icu` is `v73`, not a version of dotted digits");
    // qtpositioning's for its three bundled parts, which a window loading Qt WebEngine carries.
    assert_eq!(q.licences.iter().map(|s| s.file_name()).collect::<Vec<_>>(), ["qtbase-everywhere-src-6.12.0.tar.xz", "qtdeclarative-everywhere-src-6.12.0.tar.xz", "qtpositioning-everywhere-src-6.12.0.tar.xz", "icu4c-73_2-src.tgz"]);
    assert_eq!(
        refused("{ url = \"https://download.qt.io/official_releases/qt/6.12/6.12.0/submodules/qtbase", "{ url = \"http://download.qt.io/official_releases/qt/6.12/6.12.0/submodules/qtbase"),
        "a machine recipe: `builder.qt.licences` holds `http://download.qt.io/official_releases/qt/6.12/6.12.0/submodules/qtbase-everywhere-src-6.12.0.tar.xz`, not the https address of a .tar.xz, .tgz or .tar.gz archive"
    );
    assert_eq!(refused("icu4c-73_2-src.tgz\"", "icu4c-73_2-src.zip\""), "a machine recipe: `builder.qt.licences` holds `https://github.com/unicode-org/icu/releases/download/release-73-2/icu4c-73_2-src.zip`, not the https address of a .tar.xz, .tgz or .tar.gz archive");
    assert_eq!(refused("sha256 = \"818a", "sha256 = \"818A"), "a machine recipe: `builder.qt.licences`' icu4c-73_2-src.tgz has no SHA-256 of 64 lowercase hexadecimal characters");
    // A recipe from before the ruling, naming none, or an empty list: it reads (a commit's component
    // list reads its recipe), and its Qt's sources are refused, as a cut and a build refuse them.
    for to in ["", "licences = []\n"] {
        let r = Recipe::load(&without_licences(&text, to)).unwrap();
        let q = r.builder.qt.as_ref().unwrap();
        assert!(q.licences.is_empty(), "{to}");
        assert_eq!(q.licence_sources().unwrap_err(), "`builder.qt.licences` names no source of the texts of Qt's licences (docs/questions.md Q450)");
    }
    assert_eq!(q.licence_sources().unwrap().len(), 4);
    // Qt WebEngine's runtime's packages (docs/alforge-plan.md, "Qt WebEngine in the bundle"): the
    // builder always holds them after its own, the machine only for a bundle that carries WebEngine;
    // a recipe from before names none, reads, and refuses such a bundle; a name that is no
    // package's refused.
    let web = ["libnss3", "libnspr4", "libxcomposite1", "libxdamage1", "libxfixes3", "libxext6", "libxrender1", "libxrandr2", "libxtst6", "libxkbfile1", "libxcb-dri3-0", "libgbm1", "libdrm2", "libasound2t64", "libudev1"];
    assert_eq!(r.webengine_packages(), web);
    assert_eq!(r.builder_packages(), r.builder.packages.iter().map(String::as_str).chain(web).collect::<Vec<_>>());
    assert_eq!(r.machine_packages(false).unwrap(), r.machine.packages);
    assert_eq!(r.machine_packages(true).unwrap(), r.machine.packages.iter().map(String::as_str).chain(web).collect::<Vec<_>>());
    let before = Recipe::load(&text[..text.find("\n# What Qt WebEngine's runtime takes").unwrap() + 1]).unwrap();
    assert!(before.webengine.is_none() && before.webengine_packages().is_empty());
    assert_eq!((before.builder_packages(), before.machine_packages(false).unwrap()), (before.builder.packages.clone(), before.machine.packages.clone()));
    assert_eq!(before.machine_packages(true).unwrap_err(), "the bundle carries Qt WebEngine's runtime and the recipe names none of the packages it takes from the system (`[webengine] packages`)");
    assert_eq!(refused("\"libxkbfile1\"", "\"libxkbfile1 && reboot\""), "a machine recipe: `libxkbfile1 && reboot` is not a package's name");
    assert!(refused("[webengine]\npackages", "[webengine]\npackage").starts_with("a machine recipe: unknown field `package`"));
    assert_eq!(refused("sha512 = \"e53a", "sha512 = \"E53a"), "a machine recipe: `base.sha512` is not 128 lowercase hexadecimal characters");
    assert_eq!(refused("\"chromium\"", "\"chromium; rm\""), "a machine recipe: `chromium; rm` is not a package's name");
    assert_eq!(refused("user = \"veredas\"", "user = \"Veredas\""), "a machine recipe: `machine.user` is `Veredas`, not a lowercase login");
    assert_eq!(refused("password = \"veredas\"", "password = \"a\\\"b\""), "a machine recipe: `machine.password` is empty or holds a quote, a backslash, a colon or a line break");
}

/// A throwaway clone of this repository at HEAD, so the cut's refusals are seen without touching
/// the working tree.
fn clone() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let out = Command::new("git").args(["clone", "-q", "--no-local", "--depth", "1"]).arg(format!("file://{}", repo_root().display())).arg(d.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    d
}

#[test]
fn the_cut_refuses_a_tree_that_differs_from_head_and_a_release_already_cut() {
    let c = clone();
    let out = tempfile::tempdir().unwrap();
    let options = |release: &str| Options {
        release: semver::Version::parse(release).unwrap(),
        out: out.path().to_path_buf(),
        work: c.path().join("target/alforge").join(release),
        run_suite: false,
    };
    std::fs::write(out.path().join("2.0.0.toml"), "").unwrap();
    match cut::cut(c.path(), &options("2.0.0")) {
        Err(CutError::Refused(e)) => assert_eq!(e, format!("{} exists: release 2.0.0 is cut already", out.path().join("2.0.0.toml").display())),
        other => panic!("not refused: {:?}", other.map(|c| c.manifest)),
    }
    std::fs::write(c.path().join("README.md"), "changed\n").unwrap();
    match cut::cut(c.path(), &options("2.0.1")) {
        Err(CutError::Refused(e)) => assert!(e.contains("the tree differs from HEAD") && e.contains(" M README.md"), "{e}"),
        other => panic!("not refused: {:?}", other.map(|c| c.manifest)),
    }
}

#[test]
fn a_bundle_packs_to_the_same_bytes_whatever_the_modes_its_files_were_made_with() {
    use std::os::unix::fs::PermissionsExt;
    let work = tempfile::tempdir().unwrap();
    let dir = work.path().join("veredas-x");
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    std::fs::create_dir_all(dir.join("docs")).unwrap();
    std::fs::write(dir.join("bin/tool"), "#!/bin/sh\n").unwrap();
    std::fs::write(dir.join("docs/a.md"), "a\n").unwrap();
    let set = |path: &str, mode: u32| std::fs::set_permissions(dir.join(path), std::fs::Permissions::from_mode(mode)).unwrap();
    // As a umask of 0077 would leave them, then as 0002 would.
    for (p, m) in [("bin/tool", 0o700), ("docs/a.md", 0o600), ("docs", 0o700), ("bin", 0o700)] {
        set(p, m);
    }
    let first = work.path().join("first.tar.gz");
    bundle::pack(work.path(), "veredas-x", "1795300000", &first).unwrap();
    // As a umask of 0002 would leave them, under a folder whose setgid bit its children inherit.
    for (p, m) in [("bin/tool", 0o775), ("docs/a.md", 0o664), ("docs", 0o2775), ("bin", 0o2775)] {
        set(p, m);
    }
    let second = work.path().join("second.tar.gz");
    bundle::pack(work.path(), "veredas-x", "1795300000", &second).unwrap();
    assert_eq!(std::fs::read(&first).unwrap(), std::fs::read(&second).unwrap());
    let listing = Command::new("tar").arg("-tvzf").arg(&first).output().unwrap();
    let modes: Vec<String> = String::from_utf8(listing.stdout).unwrap().lines().map(|l| l.split_whitespace().next().unwrap().to_string()).collect();
    assert_eq!(modes, ["drwxr-xr-x", "drwxr-xr-x", "-rwxr-xr-x", "drwxr-xr-x", "-rw-r--r--"]);
}

#[test]
fn the_recipes_library_limits_are_versions_of_dotted_digits() {
    let text = std::fs::read_to_string(repo_root().join("tools/alforge/maquina/maquina.toml")).unwrap();
    for (from, to, key, value) in [
        ("glibc = \"2.41\"", "glibc = \"v2.41\"", "base.glibc", "v2.41"),
        ("glibcxx = \"3.4.33\"", "glibcxx = \"3.4.\"", "base.glibcxx", "3.4."),
        ("cxxabi = \"1.3.15\"", "cxxabi = \"\"", "base.cxxabi", ""),
    ] {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        assert_eq!(
            Recipe::load(&text.replacen(from, to, 1)).unwrap_err().to_string(),
            format!("a machine recipe: `{key}` is `{value}`, not a version of dotted digits")
        );
    }
}

#[test]
fn the_cut_refuses_an_untracked_file_and_a_release_already_in_releases() {
    let c = clone();
    let out = tempfile::tempdir().unwrap();
    let options = |release: &str| Options {
        release: semver::Version::parse(release).unwrap(),
        out: out.path().to_path_buf(),
        work: c.path().join("target/alforge").join(release),
        run_suite: false,
    };
    match cut::cut(c.path(), &options("2.0.0-alpha.1")) {
        Err(CutError::Refused(e)) => assert_eq!(e, format!("{} exists: release 2.0.0-alpha.1 is cut already", c.path().join("releases/2.0.0-alpha.1.toml").display())),
        other => panic!("not refused: {:?}", other.map(|c| c.manifest)),
    }
    std::fs::write(c.path().join("notes.txt"), "never committed\n").unwrap();
    match cut::cut(c.path(), &options("9.9.9")) {
        Err(CutError::Refused(e)) => assert!(e.contains("the tree differs from HEAD") && e.contains("?? notes.txt"), "{e}"),
        other => panic!("not refused: {:?}", other.map(|c| c.manifest)),
    }
}

/// A throwaway repository holding the recipe and one component, committed on `main`.
struct Repo {
    dir: tempfile::TempDir,
}

impl Repo {
    fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(self.dir.path())
            .args(["-c", "user.name=alforge", "-c", "user.email=alforge@example.invalid", "-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }
    fn write(&self, rel: &str, text: &str) {
        let p = self.dir.path().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    fn commit(&self, msg: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", msg]);
        self.git(&["rev-parse", "HEAD"])
    }
}

#[test]
fn the_cut_refuses_a_version_another_release_pinned_at_other_code_before_building_anything() {
    let r = Repo { dir: tempfile::tempdir().unwrap() };
    r.git(&["init", "-q", "-b", "main"]);
    r.write(".gitignore", "/target/\n");
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-core\"]\n");
    r.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n");
    r.write("crates/veredas-core/src/lib.rs", "\n");
    r.write("tools/alforge/maquina/maquina.toml", &recipe_with("cpus = 4", "cpus = 4"));
    let c1 = r.commit("core 2.0.0");
    let components = vec![("veredas-core".to_string(), "2.0.0".to_string(), vec![])];
    let first = semver::Version::parse("2.0.0").unwrap();
    r.write("releases/2.0.0.toml", &cut::manifest_text(&first, &c1, "x86_64-unknown-linux-gnu", "rustc 1", &components, cut::SUITE));
    r.commit("release 2.0.0");
    r.write("crates/veredas-core/src/lib.rs", "pub fn changed() {}\n");
    r.commit("core changed, its version not bumped");
    // A real cut (the suite is to run, through the stand-ins): the one-tree check comes first, so
    // nothing runs or builds; a cut that let it through would stop at once, its suite "not building".
    let cache = tempfile::tempdir().unwrap();
    let (got, log) = cut_with_suite(&r, cache.path(), 1, "exit 1", &[]);
    assert_eq!(got.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&got.stderr),
        "release 2.0.1 would not check:\nveredas-core 2.0.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs (crates/veredas-core/): a version names everything its build reads\n"
    );
    assert_eq!(log, Vec::<String>::new(), "refused before the suite");
    assert!(!r.dir.path().join("target/alforge/2.0.1").exists(), "refused before anything was run or built");
    assert!(!r.dir.path().join("releases/2.0.1.toml").exists());
    // Its plan is refused alike, each refusal named, nothing run.
    let (planned, log) = cut_with_suite(&r, cache.path(), 1, "exit 1", &["--plan"]);
    assert_eq!(planned.status.code(), Some(2));
    assert_eq!((planned.stdout.as_slice(), planned.stderr), (&b""[..], got.stderr));
    assert_eq!(log, Vec::<String>::new());
}

#[test]
fn the_tree_is_hers_only_when_git_looks_at_every_file() {
    // Untracked files counted whatever `status.showUntrackedFiles` says; a file git is told not to
    // look at, either way, makes the tree unknown; HEAD moved is said as such.
    let c = clone();
    let commit = Command::new("git").arg("-C").arg(c.path()).args(["rev-parse", "HEAD"]).output().unwrap();
    let commit = String::from_utf8(commit.stdout).unwrap().trim().to_string();
    let git = |args: &[&str]| assert!(Command::new("git").arg("-C").arg(c.path()).args(args).status().unwrap().success(), "{args:?}");
    assert_eq!(cut::differs_from(c.path(), &commit).unwrap(), None);
    git(&["config", "status.showUntrackedFiles", "no"]);
    std::fs::write(c.path().join("notes.txt"), "never committed\n").unwrap();
    let why = cut::differs_from(c.path(), &commit).unwrap().unwrap();
    assert!(why.contains("?? notes.txt"), "{why}");
    std::fs::remove_file(c.path().join("notes.txt")).unwrap();
    for flag in ["--skip-worktree", "--assume-unchanged"] {
        git(&["update-index", flag, "README.md"]);
        std::fs::write(c.path().join("README.md"), "changed behind git's back\n").unwrap();
        let why = cut::differs_from(c.path(), &commit).unwrap().unwrap();
        assert!(why.starts_with("files are marked for git not to look at them") && why.contains("README.md"), "{flag}: {why}");
        git(&["update-index", &flag.replace("--", "--no-"), "README.md"]);
        git(&["checkout", "--", "README.md"]);
    }
    assert_eq!(cut::differs_from(c.path(), &commit).unwrap(), None);
    // A CRLF copy of an LF file, added: `git status` reads it through `text=auto eol=lf` as HEAD's,
    // the bytes are not (C-291's round 25: supervisão compiles its page in by `include_str!`).
    assert!(std::fs::read_to_string(c.path().join(".gitattributes")).unwrap().contains("text=auto eol=lf"));
    let lf = std::fs::read_to_string(c.path().join("README.md")).unwrap();
    std::fs::write(c.path().join("README.md"), lf.replace('\n', "\r\n")).unwrap();
    git(&["add", "README.md"]);
    let status = Command::new("git").arg("-C").arg(c.path()).args(["status", "--porcelain"]).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&status.stdout), "", "git reads it as HEAD's");
    let why = cut::differs_from(c.path(), &commit).unwrap().unwrap();
    assert_eq!(why, "files hold other bytes than HEAD's though git's filters read them as the same (a line ending `.gitattributes` converts), so the suite would test what the builder does not build:\nREADME.md");
    std::fs::write(c.path().join("README.md"), &lf).unwrap();
    git(&["add", "README.md"]);
    assert_eq!(cut::differs_from(c.path(), &commit).unwrap(), None);
    std::fs::write(c.path().join("docs/x.md"), "x\n").unwrap();
    git(&["add", "docs/x.md"]);
    git(&["-c", "user.name=e", "-c", "user.email=e@example.invalid", "commit", "-q", "-m", "moved on"]);
    let why = cut::differs_from(c.path(), &commit).unwrap().unwrap();
    assert!(why.starts_with("HEAD is ") && why.ends_with(&format!("not {commit}: a release is cut from one commit")), "{why}");
}

#[test]
fn a_trials_manifest_never_goes_into_releases() {
    let c = clone();
    let options = Options {
        release: semver::Version::parse("9.9.9-trial.1").unwrap(),
        out: c.path().join("releases"),
        work: c.path().join("target/alforge/9.9.9-trial.1"),
        run_suite: false,
    };
    match cut::cut(c.path(), &options) {
        Err(CutError::Refused(e)) => assert_eq!(e, format!("a trial's manifest is never committed: it goes elsewhere than {}", c.path().join("releases").display())),
        other => panic!("not refused: {:?}", other.map(|c| c.manifest)),
    }
}

#[test]
fn a_file_ignored_by_a_rule_the_commit_does_not_hold_makes_the_tree_another() {
    let c = clone();
    let commit = String::from_utf8(Command::new("git").arg("-C").arg(c.path()).args(["rev-parse", "HEAD"]).output().unwrap().stdout).unwrap().trim().to_string();
    // What the commit's own `.gitignore` ignores is no difference (a build folder).
    std::fs::create_dir_all(c.path().join("target/debug")).unwrap();
    std::fs::write(c.path().join("target/debug/x"), "built\n").unwrap();
    assert_eq!(cut::differs_from(c.path(), &commit).unwrap(), None);
    // A file hidden by an untracked `.gitignore` that ignores itself too.
    std::fs::write(c.path().join("crates/veredas-core/build.rs"), "fn main() {}\n").unwrap();
    std::fs::write(c.path().join("crates/veredas-core/.gitignore"), ".gitignore\nbuild.rs\n").unwrap();
    let why = cut::differs_from(c.path(), &commit).unwrap().unwrap();
    assert!(why.starts_with("files are ignored by rules the commit does not hold") && why.contains("crates/veredas-core/build.rs"), "{why}");
    std::fs::remove_file(c.path().join("crates/veredas-core/.gitignore")).unwrap();
    // A file hidden by `.git/info/exclude`.
    std::fs::write(c.path().join(".git/info/exclude"), "/crates/veredas-core/build.rs\n").unwrap();
    let why = cut::differs_from(c.path(), &commit).unwrap().unwrap();
    assert!(why.contains("crates/veredas-core/build.rs (ignored by .git/info/exclude)"), "{why}");
    std::fs::remove_file(c.path().join("crates/veredas-core/build.rs")).unwrap();
    assert_eq!(cut::differs_from(c.path(), &commit).unwrap(), None);
}

#[test]
fn the_suite_runs_the_default_profile_whatever_the_shell_holds() {
    let env = [
        ("NEXTEST_PROFILE", "no-browser"),
        ("NEXTEST_RETRIES", "5"),
        ("CARGO_BUILD_JOBS", "16"),
        ("CARGO_TARGET_DIR", "/elsewhere"),
        ("RUSTFLAGS", "--cfg probe"),
        ("RUSTC_WRAPPER", "sccache"),
        ("RUSTUP_TOOLCHAIN", "nightly"),
        ("CARGO_HOME", "/home/x/.cargo"),
        ("PATH", "/usr/bin"),
    ]
    .map(|(k, v)| (std::ffi::OsString::from(k), std::ffi::OsString::from(v)));
    let c = cut::suite_command(Path::new("/repo"), Path::new("/tmpdir"), &["cargo", "nextest", "run", "--workspace", "--profile", "default"], env.into_iter());
    let args: Vec<String> = c.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
    assert_eq!(args, ["nextest", "run", "--workspace", "--profile", "default"]);
    // The child's environment is the given one alone, the steering variables left out.
    let envs: std::collections::BTreeMap<String, Option<String>> =
        c.get_envs().map(|(k, v)| (k.to_string_lossy().into_owned(), v.map(|v| v.to_string_lossy().into_owned()))).collect();
    let set: Vec<(&str, &str)> = envs.iter().filter_map(|(k, v)| v.as_deref().map(|v| (k.as_str(), v))).collect();
    assert_eq!(set, [("CARGO_HOME", "/home/x/.cargo"), ("PATH", "/usr/bin"), ("TMPDIR", "/tmpdir")]);
    assert_eq!(c.get_current_dir(), Some(Path::new("/repo")));
}

#[test]
fn the_toolchain_named_is_the_one_the_suite_runs_with() {
    let root = repo_root();
    let tmp = tempfile::tempdir().unwrap();
    let env: Vec<(std::ffi::OsString, std::ffi::OsString)> = std::env::vars_os().filter(|(k, _)| k != "RUSTUP_TOOLCHAIN").collect();
    let plain = cut::suite_rustc(&root, tmp.path(), env.clone().into_iter()).unwrap();
    assert!(plain.starts_with("rustc "), "{plain}");
    // A toolchain set in the caller's shell (here one that is not installed, so it would fail)
    // steers neither the suite nor the version the manifest names.
    let mut steered = env.clone();
    steered.push(("RUSTUP_TOOLCHAIN".into(), "no-such-toolchain".into()));
    assert_eq!(cut::suite_rustc(&root, tmp.path(), steered.clone().into_iter()).unwrap(), plain);
    // The variable does steer rustc when it reaches it: the cleaning is what keeps it out.
    let mut raw = Command::new("rustc");
    raw.arg("--version").env_clear().envs(steered).current_dir(&root);
    assert!(!raw.output().unwrap().status.success(), "rustup refuses a toolchain that is not installed");
}

#[test]
fn a_rule_in_a_tracked_gitignore_under_a_folder_with_letters_outside_ascii_is_the_commits() {
    let r = Repo { dir: tempfile::tempdir().unwrap() };
    r.git(&["init", "-q", "-b", "main"]);
    r.write("docs/design/ábaco/.gitignore", "out/\n");
    r.write("docs/design/ábaco/README.md", "x\n");
    let c = r.commit("a tracked .gitignore under an accented folder");
    r.write("docs/design/ábaco/out/f", "built\n");
    assert_eq!(cut::differs_from(r.dir.path(), &c).unwrap(), None);
}

#[test]
fn the_bundles_docs_hold_names_with_letters_outside_ascii() {
    let r = Repo { dir: tempfile::tempdir().unwrap() };
    r.git(&["init", "-q", "-b", "main"]);
    for f in ["README.md", "docs/veredas-plan.md", "docs/visão-schema.md", "docs/design/README.md", "docs/design/ábaco/README.md", "docs/ábaco-plan.md", "docs/other.md"] {
        r.write(f, "x\n");
    }
    let c = r.commit("docs in Portuguese");
    let paths = bundle::doc_paths(r.dir.path(), &c, &["veredas-ábaco".to_string()]).unwrap();
    assert_eq!(paths, ["README.md", "docs/design/README.md", "docs/design/ábaco/README.md", "docs/veredas-plan.md", "docs/visão-schema.md", "docs/ábaco-plan.md"]);
}

#[test]
fn round_five_the_orcl_plan_a_mode_change_ignored_folders_and_the_packers_environment() {
    // The language's crates' plan travels with them.
    let r = Repo { dir: tempfile::tempdir().unwrap() };
    r.git(&["init", "-q", "-b", "main"]);
    for f in ["README.md", "docs/orcl/README.md", "docs/core-plan.md"] {
        r.write(f, "x\n");
    }
    let c = r.commit("plans");
    let paths = bundle::doc_paths(r.dir.path(), &c, &["orcl-std".to_string(), "veredas-core".to_string()]).unwrap();
    assert_eq!(paths, ["README.md", "docs/core-plan.md", "docs/orcl/README.md"]);
    // A mode the commit does not hold counts, whatever `core.fileMode` says.
    let cl = clone();
    let commit = String::from_utf8(Command::new("git").arg("-C").arg(cl.path()).args(["rev-parse", "HEAD"]).output().unwrap().stdout).unwrap().trim().to_string();
    assert!(Command::new("git").arg("-C").arg(cl.path()).args(["config", "core.fileMode", "false"]).status().unwrap().success());
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(cl.path().join("README.md"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let why = cut::differs_from(cl.path(), &commit).unwrap().unwrap();
    assert!(why.contains(" M README.md"), "{why}");
    std::fs::set_permissions(cl.path().join("README.md"), std::fs::Permissions::from_mode(0o644)).unwrap();
    // A folder of files the commit's own rules ignore one by one (`*.user`) is no difference.
    std::fs::create_dir_all(cl.path().join("ide")).unwrap();
    std::fs::write(cl.path().join("ide/proj.user"), "x\n").unwrap();
    assert_eq!(cut::differs_from(cl.path(), &commit).unwrap(), None);
    // tar and gzip run without the variables that change what they write.
    let tar = alforge::vm::clean_command("tar");
    let removed: Vec<String> = tar.get_envs().filter(|(_, v)| v.is_none()).map(|(k, _)| k.to_string_lossy().into_owned()).collect();
    assert_eq!(removed, ["GZIP", "GZIP_OPT", "TAR_OPTIONS"]);
    // A variable that is not UTF-8 is passed on as it is, never a panic.
    use std::os::unix::ffi::OsStringExt;
    let odd = (std::ffi::OsString::from("LANG_X"), std::ffi::OsString::from_vec(b"caf\xe9".to_vec()));
    let cmd = cut::suite_command(Path::new("/repo"), Path::new("/tmpdir"), &["true"], vec![odd.clone()].into_iter());
    assert!(cmd.get_envs().any(|(k, v)| k == odd.0.as_os_str() && v == Some(odd.1.as_os_str())));
}

/// The loop's objects the run together reads (the binding's eight).
/// A component list as the cut hands one to the bundle (crate::components writes the real one).
const SBOM: &str = "{\n  \"bomFormat\": \"CycloneDX\"\n}\n";

const LOOP: [&str; 8] = ["speed", "read-rate", "infeed", "outlet-1", "outlet-2", "outlet-3", "parcel-1", "parcel-2"];

/// A run of the plant as the cut reads one that is right: the page, every object of the loop live,
/// both sources live, both parcels moved between the snapshots, the write refused by the switch,
/// both executables ended with 0.
fn running() -> Report {
    let snapshot = |place: f64| {
        let objects: Vec<Value> = LOOP.iter().map(|id| json!({ "id": id, "value": 1.0, "stale": false, "place": place })).collect();
        json!({ "objects": objects, "session": { "health": { "plc": { "state": "live" }, "sorter": { "state": "live" } } } })
    };
    Report {
        page: Answer { status: 200, body: "<!doctype html><html><body></body></html>".into() },
        first: snapshot(0.1),
        second: snapshot(0.2),
        apart: Duration::from_secs(2),
        write: Answer { status: 403, body: r#"{"error":"writes are turned off for this project"}"#.into() },
        bench_exit: Some(0),
        supervisao_exit: Some(0),
        bench_out: String::new(),
        supervisao_out: String::new(),
    }
}

fn objects(snapshot: &mut Value) -> &mut Vec<Value> {
    snapshot["objects"].as_array_mut().unwrap()
}

fn set(snapshot: &mut Value, id: &str, key: &str, v: Value) {
    objects(snapshot).iter_mut().find(|o| o["id"] == id).unwrap()[key] = v;
}

fn faults_of(change: impl FnOnce(&mut Report)) -> Vec<String> {
    let mut r = running();
    change(&mut r);
    together::faults(&r)
}

#[test]
fn the_run_together_is_refused_for_every_way_the_plant_is_not_running_each_named() {
    assert_eq!(together::faults(&running()), Vec::<String>::new());
    // The page.
    assert_eq!(faults_of(|r| r.page.status = 404), ["the page answered 404 without a page"]);
    assert_eq!(faults_of(|r| r.page.body = "Not Found".into()), ["the page answered 200 without a page"]);
    // Each object of the loop: stale, without a value, absent from the feed.
    for id in LOOP {
        for (key, v) in [("stale", Value::Bool(true)), ("value", Value::Null)] {
            let mut r = running();
            set(&mut r.second, id, key, v);
            let o = together::object(&r.second, id).unwrap().clone();
            assert_eq!(together::faults(&r), [format!("object `{id}` shows no live value: {o}")], "{id} {key}");
        }
        let mut want = vec![format!("object `{id}` is not in the feed")];
        if id.starts_with("parcel-") {
            want.push(format!("`{id}` did not move along the loop in 2000 ms (Some(Number(0.1)) then None)"));
        }
        assert_eq!(faults_of(|r| objects(&mut r.second).retain(|o| o["id"] != id)), want);
    }
    // Each source: in another state, absent from the session's health.
    for source in ["plc", "sorter"] {
        assert_eq!(
            faults_of(|r| r.second["session"]["health"][source]["state"] = "stale".into()),
            [format!(r#"source `{source}` is "stale", not live"#)]
        );
        assert_eq!(
            faults_of(|r| {
                r.second["session"]["health"].as_object_mut().unwrap().remove(source);
            }),
            [format!("source `{source}` is null, not live")]
        );
    }
    // Each parcel: where it was, at no place, not in the first snapshot.
    for id in ["parcel-1", "parcel-2"] {
        let still = format!("`{id}` did not move along the loop in 2000 ms");
        assert_eq!(faults_of(|r| set(&mut r.second, id, "place", 0.1.into())), [format!("{still} (Some(Number(0.1)) then Some(Number(0.1)))")]);
        assert_eq!(faults_of(|r| set(&mut r.second, id, "place", Value::Null)), [format!("{still} (Some(Number(0.1)) then Some(Null))")]);
        assert_eq!(faults_of(|r| objects(&mut r.first).retain(|o| o["id"] != id)), [format!("{still} (None then Some(Number(0.2)))")]);
    }
    // The offered write: carried out, refused by something else than the switch, unanswered.
    assert_eq!(
        faults_of(|r| r.write = Answer { status: 200, body: "{}".into() }),
        ["the offered write was not refused by the switch: 200 {}"]
    );
    assert_eq!(
        faults_of(|r| r.write.body = r#"{"error":"forbidden"}"#.into()),
        [r#"the offered write was not refused by the switch: 403 {"error":"forbidden"}"#]
    );
    assert_eq!(
        faults_of(|r| r.write = Answer { status: 0, body: String::new() }),
        ["the offered write was not refused by the switch: 0 "]
    );
    // Each executable: ended otherwise than with 0, or not ended.
    assert_eq!(
        faults_of(|r| {
            r.bench_exit = Some(1);
            r.bench_out = "panicked".into();
        }),
        ["the bench ended with Some(1): panicked"]
    );
    assert_eq!(faults_of(|r| r.bench_exit = None), ["the bench ended with None: "]);
    assert_eq!(
        faults_of(|r| {
            r.supervisao_exit = Some(101);
            r.supervisao_out = "boom".into();
        }),
        ["supervisão ended with Some(101): boom"]
    );
    assert_eq!(faults_of(|r| r.supervisao_exit = None), ["supervisão ended with None: "]);
    // The machine's check of its plant reads no exit (its services are not stopped to be judged);
    // the cut's reads both.
    let mut r = running();
    r.bench_exit = None;
    r.supervisao_exit = None;
    assert_eq!(together::plant_faults(&r), Vec::<String>::new());
    assert_eq!(together::faults(&r), ["the bench ended with None: ", "supervisão ended with None: "]);
    // A plant that answered nothing: the page, the eight objects, the two sources, the two parcels,
    // the write and the two exits, each named.
    let silent = Report {
        page: Answer { status: 0, body: String::new() },
        first: Value::Null,
        second: Value::Null,
        apart: Duration::from_secs(2),
        write: Answer { status: 0, body: String::new() },
        bench_exit: None,
        supervisao_exit: None,
        bench_out: String::new(),
        supervisao_out: String::new(),
    };
    assert_eq!(together::faults(&silent).len(), 16, "{:#?}", together::faults(&silent));
}

/// A real cut (`alforge cut 2.0.1`) of the repository `r`, its cache `cache`, seen through
/// stand-ins for `cargo nextest` and `flock` first on its `PATH` (every other cargo command goes to
/// the real one): the stand-in's build exits `build_exit`, its suite runs `run`. The caller's shell
/// holds `NEXTEST_PROFILE`, `CARGO_TARGET_DIR` and a `RUSTUP_TOOLCHAIN` naming no toolchain, which
/// the cut, reading its toolchain as the suite runs, never meets. Hands back the cut's output and the stand-ins'
/// log, a line a call: its arguments, and what the suite's environment held.
fn cut_with_suite(r: &Repo, cache: &Path, build_exit: u8, run: &str, args: &[&str]) -> (std::process::Output, Vec<String>) {
    use std::os::unix::fs::PermissionsExt;
    let stub = tempfile::tempdir().unwrap();
    let log = stub.path().join("log");
    let cargo = format!(
        "#!/bin/sh\nif [ \"$1\" = nextest ]; then\n  printf 'cargo %s | TMPDIR=%s NEXTEST_PROFILE=%s CARGO_TARGET_DIR=%s\\n' \"$*\" \"$TMPDIR\" \"${{NEXTEST_PROFILE-unset}}\" \"${{CARGO_TARGET_DIR-unset}}\" >> '{log}'\n  case \" $* \" in *' --no-run '*) exit {build_exit};; esac\n  {run}\nfi\nexec '{real}' \"$@\"\n",
        log = log.display(),
        real = env!("CARGO"),
    );
    let flock = format!("#!/bin/sh\nprintf 'flock %s\\n' \"$*\" >> '{}'\nshift\nexec \"$@\"\n", log.display());
    for (name, text) in [("cargo", cargo), ("flock", flock)] {
        let p = stub.path().join(name);
        std::fs::write(&p, text).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = std::env::join_paths(std::iter::once(stub.path().to_path_buf()).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap()))).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_alforge"))
        .args(["cut", "2.0.1"])
        .args(args)
        .current_dir(r.dir.path())
        .env("PATH", path)
        .env("ALFORGE_CACHE", cache)
        .env("NEXTEST_PROFILE", "no-browser")
        .env("CARGO_TARGET_DIR", stub.path().join("elsewhere"))
        .env("RUSTUP_TOOLCHAIN", "no-such-toolchain")
        .output()
        .unwrap();
    let lines = std::fs::read_to_string(&log).unwrap_or_default().lines().map(String::from).collect();
    (out, lines)
}

/// The repository's own gate (`tools/gate.sh`, contract C-300) written into `r` as it stands here,
/// executable; the suite's lock it takes moved to `lock` when one is given, so a test runs it with
/// the real `flock` without waiting on the machine's.
fn with_gate(r: &Repo, lock: Option<&Path>) {
    use std::os::unix::fs::PermissionsExt;
    let mut text = std::fs::read_to_string(repo_root().join("tools/gate.sh")).unwrap();
    if let Some(l) = lock {
        assert_eq!(text.matches("flock /tmp/veredas-suite.lock ").count(), 1, "the gate takes the suite's lock once");
        text = text.replace("flock /tmp/veredas-suite.lock ", &format!("flock '{}' ", l.display()));
    }
    r.write("tools/gate.sh", &text);
    std::fs::set_permissions(r.dir.path().join("tools/gate.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// What the stand-ins log of a run of the gate on `selection` after its build: its tests in no
/// group with no lock, each with every test run and a selection without tests passing; then the
/// runner asked which of the selection's tests are grouped (C-300), and, where the listing fails or
/// names one (`locked`), those behind the suite's lock. The stand-in cargo answers the listing as
/// it runs a suite: a script that exits 0 printing nothing lists no grouped test.
fn gate_passes(selection: &str, env: &str, locked: bool) -> Vec<String> {
    let list = selection.replacen("cargo nextest run", "cargo nextest list", 1);
    let mut log = vec![format!("{selection} --no-fail-fast --no-tests=pass -E group(@global){env}"), format!("{list} --message-format oneline -E not group(@global){env}")];
    if locked {
        log.push(format!("flock /tmp/veredas-suite.lock {selection} --no-fail-fast --no-tests=pass -E not group(@global)"));
        log.push(format!("{selection} --no-fail-fast --no-tests=pass -E not group(@global){env}"));
    }
    log
}

/// What the stand-ins log of a real cut's run of `selection`: built behind the engine's lock, then
/// through the gate, whose own build of the same selection compiles nothing, and its passes
/// ([`gate_passes`]).
fn gated(selection: &str, env: &str, locked: bool) -> Vec<String> {
    let mut log = vec![format!("flock /tmp/veredas-engine.lock {selection} --no-run"), format!("{selection} --no-run{env}"), format!("{selection} --no-run{env}")];
    log.extend(gate_passes(selection, env, locked));
    log
}

#[test]
fn a_real_cuts_suite_is_the_whole_default_profile_through_the_commits_gate_and_the_tree_judged_after_it() {
    let r = Repo { dir: tempfile::tempdir().unwrap() };
    r.git(&["init", "-q", "-b", "main"]);
    r.write(".gitignore", "/target/\n");
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-core\"]\n");
    r.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT OR Apache-2.0\"\n");
    r.write("crates/veredas-core/src/lib.rs", "\n");
    // The recipe's base at an address nothing answers: a cut whose suite passes stops at the
    // builder's first download, so nothing is built here.
    let recipe = std::fs::read_to_string(repo_root().join("tools/alforge/maquina/maquina.toml")).unwrap();
    assert_eq!(recipe.lines().filter(|l| l.starts_with("url = ")).count(), 1);
    let base = "https://127.0.0.1:9/alforge-stub.qcow2";
    let recipe: String = recipe.lines().map(|l| if l.starts_with("url = ") { format!("url = \"{base}\"\n") } else { format!("{l}\n") }).collect();
    r.write("tools/alforge/maquina/maquina.toml", &recipe);
    let commit = r.commit("core 2.0.0");
    let cache = tempfile::tempdir().unwrap();
    let work = r.dir.path().join("target/alforge/2.0.1");
    let manifest = r.dir.path().join("releases/2.0.1.toml");
    let stderr = |o: &std::process::Output| String::from_utf8_lossy(&o.stderr).into_owned();

    // A commit holding no gate: refused before anything runs, the suite having no other shape; its
    // plan (`--plan`) alike.
    let no_gate = format!("commit {commit} holds no tools/gate.sh: a real cut runs the suite through the commit's own gate\n");
    for args in [&[][..], &["--plan"][..]] {
        let (out, log) = cut_with_suite(&r, cache.path(), 0, "exit 0", args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert_eq!(stderr(&out), no_gate, "{args:?}");
        assert_eq!(log, Vec::<String>::new(), "{args:?}");
        assert!(!work.exists() && !manifest.exists());
    }
    with_gate(&r, None);
    let commit = r.commit("the gate");

    // Its plan: every check a real cut makes before its suite passes, so the manifest it would
    // write is printed, exactly, and nothing is run or written.
    let (out, log) = cut_with_suite(&r, cache.path(), 0, "exit 0", &["--plan"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(stderr(&out), "alforge: portal's shared instance: no executable of the release can join it\n");
    assert_eq!(log, Vec::<String>::new());
    let planned = String::from_utf8(out.stdout).unwrap();
    let m = manifest::load(&planned).unwrap();
    let release = semver::Version::parse("2.0.1").unwrap();
    let components = [("veredas-core".to_string(), "2.0.0".to_string(), Vec::new())];
    assert_eq!(planned, cut::manifest_text_leaving_out(&release, &commit, alforge::components::TARGET, &m.toolchain, &components, &[], &format!("{}; then {}", cut::SUITE, cut::ALONE)));
    assert!(m.toolchain.starts_with("rustc 1."), "{}", m.toolchain);
    assert!(!work.exists() && !manifest.exists() && !r.dir.path().join("target/alforge").exists());
    assert_eq!(r.git(&["status", "--porcelain", "--ignored"]), "");

    // The suite the manifest names is the one run: built first behind the engine's lock, then
    // through the commit's gate (its build compiling nothing, its tests in no group with no lock,
    // the runner asked for its grouped ones, which run behind the suite's lock where it names any
    // or cannot say), the default profile each time, none of the shell's steering, its temporary
    // files in the cache.
    let env = format!(" | TMPDIR={} NEXTEST_PROFILE=unset CARGO_TARGET_DIR=unset", cache.path().join("tmp").display());
    let whole = "cargo nextest run --workspace --profile default";
    let suite = gated(whole, &env, false);
    let start = |at: &str| format!("alforge: the whole suite at {at}, through its tools/gate.sh\n");

    // A suite that does not build: refused, the gate never run, nothing built, no manifest.
    let (out, log) = cut_with_suite(&r, cache.path(), 1, "exit 0", &[]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stderr(&out), format!("{}the suite does not build at {commit} (exit status: 1): no release is cut from it\n", start(&commit)));
    assert_eq!(log, suite[..2]);
    assert!(!work.exists() && !manifest.exists());

    // A red suite: the runner's listing failing too, both of the gate's passes run, and the cut is
    // refused.
    let (out, log) = cut_with_suite(&r, cache.path(), 0, "exit 1", &[]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stderr(&out), format!("{}the suite is not green at {commit} (exit status: 1): no release is cut from it\n", start(&commit)));
    assert_eq!(log, gated(whole, &env, true));
    assert!(!work.exists() && !manifest.exists());

    // A green suite while a file was added: the tree it tested is not the commit's.
    let (out, log) = cut_with_suite(&r, cache.path(), 0, "echo x > stray; exit 0", &[]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        stderr(&out),
        format!("{}while the suite ran, the tree differs from HEAD ({commit}); a release is cut from a commit:\n?? stray\n\n", start(&commit))
    );
    assert_eq!(log, suite);
    assert!(!work.exists() && !manifest.exists());
    std::fs::remove_file(r.dir.path().join("stray")).unwrap();

    // A green suite while a commit was made.
    let (out, log) = cut_with_suite(&r, cache.path(), 0, "git -c user.name=e -c user.email=e@example.invalid -c commit.gpgsign=false commit -q --allow-empty -m moved; exit 0", &[]);
    let moved = r.git(&["rev-parse", "HEAD"]);
    assert_ne!(moved, commit);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stderr(&out), format!("{}while the suite ran, HEAD is {moved}, not {commit}: a release is cut from one commit\n", start(&commit)));
    assert_eq!(log, suite);
    assert!(!work.exists() && !manifest.exists());

    // Each component's own tests, built alone after the suite (docs/questions.md Q444): built
    // first behind the engine's lock, then through the gate, in the suite's environment; a red one
    // refuses.
    let alone_selection = "cargo nextest run -p veredas-core@2.0.0 --profile default";
    let alone = [suite.clone(), gated(alone_selection, &env, true)].concat();
    let (out, log) = cut_with_suite(&r, cache.path(), 0, "case \" $* \" in *' -p '*) exit 1;; esac; exit 0", &[]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        stderr(&out),
        format!("{}alforge: veredas-core's own tests, built alone\nveredas-core's own tests, built alone, are not green at {moved} (exit status: 1): no release is cut from it\n", start(&moved))
    );
    assert_eq!(log, alone);
    assert!(!work.exists() && !manifest.exists());

    // A green suite, the tree untouched: the cut goes on to the builder (whose first download, from
    // an address nothing answers, fails here), still without a manifest.
    let (out, log) = cut_with_suite(&r, cache.path(), 0, "exit 0", &[]);
    assert_eq!(log, [suite.clone(), gated(alone_selection, &env, false)].concat());
    assert_eq!(out.status.code(), Some(2));
    let text = stderr(&out);
    assert!(text.starts_with(&start(&moved)), "{text}");
    assert!(text.contains(&format!("alforge: downloading {base} once into {}\n", cache.path().join("alforge-stub.qcow2").display())), "{text}");
    assert!(work.exists() && !manifest.exists());
}

/// The host's triple, as rustc names it.
fn host() -> String {
    String::from_utf8(Command::new("rustc").arg("-vV").output().unwrap().stdout).unwrap().lines().find_map(|l| l.strip_prefix("host: ")).unwrap().to_string()
}

#[test]
fn a_real_cut_refuses_a_cargo_configuration_that_changes_its_suites_build() {
    let r = Repo { dir: tempfile::tempdir().unwrap() };
    r.git(&["init", "-q", "-b", "main"]);
    // The commit's own rule ignores `.cargo/`, so the tree's check finds no difference: only the
    // configuration's check stands between a link there and the suite.
    r.write(".gitignore", "/target/\n/.cargo/\n");
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-core\"]\n");
    r.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT OR Apache-2.0\"\n");
    r.write("crates/veredas-core/src/lib.rs", "\n");
    let recipe = std::fs::read_to_string(repo_root().join("tools/alforge/maquina/maquina.toml")).unwrap();
    let recipe: String = recipe.lines().map(|l| if l.starts_with("url = ") { "url = \"https://127.0.0.1:9/alforge-stub.qcow2\"\n".to_string() } else { format!("{l}\n") }).collect();
    r.write("tools/alforge/maquina/maquina.toml", &recipe);
    with_gate(&r, None);
    let commit = r.commit("core 2.0.0");
    let cache = tempfile::tempdir().unwrap();
    let root = r.dir.path().canonicalize().unwrap();
    // Portal's development table for the engine (docs/portal-plan.md C-104), linked as it is put.
    let shared = cache.path().join("engine.toml");
    std::fs::write(&shared, format!("[target.{}.duckdb]\nrustc-link-lib = [\"dylib=duckdb_x\"]\n", host())).unwrap();
    std::fs::create_dir(root.join(".cargo")).unwrap();
    std::os::unix::fs::symlink(&shared, root.join(".cargo/config.toml")).unwrap();
    let found = format!("{}: `[target.{}.duckdb]` gives what the build script linking `duckdb` would link (a `links` override)", root.join(".cargo/config.toml").display(), host());
    let why = "cargo's configuration where the suite runs changes what it builds, so the suite would test what the builder does not build:\n";
    let stderr = |o: &std::process::Output| String::from_utf8_lossy(&o.stderr).into_owned();
    let work = r.dir.path().join("target/alforge/2.0.1");

    // Linked before the cut: refused before anything runs, and so is its plan.
    for args in [&[][..], &["--plan"][..]] {
        let (out, log) = cut_with_suite(&r, cache.path(), 0, "exit 0", args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert_eq!(stderr(&out), format!("{why}{found}\n"), "{args:?}");
        assert_eq!(log, Vec::<String>::new(), "{args:?}");
        assert!(!work.exists());
    }

    // Linked while the suite ran: refused once the components' tests ran too, before the builder.
    std::fs::remove_file(root.join(".cargo/config.toml")).unwrap();
    let env = format!(" | TMPDIR={} NEXTEST_PROFILE=unset CARGO_TARGET_DIR=unset", cache.path().join("tmp").display());
    let link = format!("ln -sf '{}' .cargo/config.toml; exit 0", shared.display());
    let (out, log) = cut_with_suite(&r, cache.path(), 0, &link, &[]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        stderr(&out),
        format!(
            "alforge: the whole suite at {commit}, through its tools/gate.sh\nalforge: veredas-core's own tests, built alone\nwhile the suite and the components' tests ran, {why}{found}\n"
        )
    );
    assert_eq!(log, [gated("cargo nextest run --workspace --profile default", &env, false), gated("cargo nextest run -p veredas-core@2.0.0 --profile default", &env, false)].concat());
    assert!(!work.exists());
}

/// A dynamic executable compiled here with the C compiler, standing in for one the builder made:
/// it needs the host's C library at the versions the host's compiler links against.
fn stand_in(dir: &Path, name: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let src = tempfile::tempdir().unwrap();
    let c = src.path().join("main.c");
    std::fs::write(&c, "int main(void) { return 0; }\n").unwrap();
    let exe = dir.join(name);
    let out = Command::new("cc").arg("-o").arg(&exe).arg(&c).output().unwrap();
    assert!(out.status.success(), "cc: {}", String::from_utf8_lossy(&out.stderr));
    exe
}

#[test]
fn after_the_build_the_cut_stops_on_another_toolchain_an_executable_too_new_and_a_bundle_off_its_sums() {
    let c = clone();
    let commit = String::from_utf8(Command::new("git").arg("-C").arg(c.path()).args(["rev-parse", "HEAD"]).output().unwrap().stdout).unwrap().trim().to_string();
    let built_dir = tempfile::tempdir().unwrap();
    let bin = built_dir.path().join("bin");
    stand_in(&bin, "primeiro");
    stand_in(&bin, "segundo");
    let built = |toolchain: &str| builder::Built { out: built_dir.path().to_path_buf(), toolchain: toolchain.into(), libc: "ldd (Debian GLIBC 2.41-12) 2.41".into() };
    let bins = vec!["primeiro".to_string(), "segundo".to_string()];
    // The component that builds them, its version naming its folder and one file outside it.
    let inputs = alforge::inputs::Inputs([("crates/veredas-core/", "1"), ("docs/shared.rs", "2")].into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect());
    // And a component that ships no executable, held to its inputs by its library's build.
    let lib_inputs = alforge::inputs::Inputs([("crates/veredas-aranha/", "3")].into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect());
    let held: std::collections::BTreeMap<String, alforge::manifest::Held> = [
        (
            "veredas-aranha".to_string(),
            alforge::manifest::Held {
                dir: "crates/veredas-aranha".into(),
                name: "veredas-aranha".into(),
                version: "2.0.0".into(),
                bins: Default::default(),
                features: Default::default(),
                unshipped: Default::default(),
                never: Default::default(),
                lib: Some("veredas_aranha".into()),
                inputs: Ok(lib_inputs),
                packages: alforge::inputs::Packages { names: ["veredas-aranha".to_string()].into_iter().collect(), vendored: Default::default() },
                portal: Ok(Vec::new()),
            },
        ),
        (
            "veredas-core".to_string(),
            alforge::manifest::Held {
                dir: "crates/veredas-core".into(),
                name: "veredas-core".into(),
                version: "2.0.0".into(),
                bins: bins.iter().cloned().collect(),
                features: Default::default(),
                unshipped: Default::default(),
                never: Default::default(),
                lib: Some("veredas_core".into()),
                inputs: Ok(inputs),
                packages: alforge::inputs::Packages { names: ["veredas-core".to_string(), "x".to_string()].into_iter().collect(), vendored: Default::default() },
                portal: Ok(Vec::new()),
            },
        ),
    ]
    .into_iter()
    .collect();
    // Cargo's dep-info for each, as the builder hands it back: what each compilation read.
    let deps = built_dir.path().join("deps");
    std::fs::create_dir_all(&deps).unwrap();
    let dep_info = |extra: &str, lib_extra: &str| {
        for b in &bins {
            let more = if b == "segundo" { extra } else { "" };
            std::fs::write(
                deps.join(format!("{b}.d")),
                format!("/build/src/target/release/{b}: /build/src/crates/veredas-core/src/main.rs /build/src/docs/shared.rs /build/src/target/release/build/x-0123456789abcdef/out/gen.rs{more}\n"),
            )
            .unwrap();
        }
        std::fs::write(deps.join("libveredas_aranha.d"), format!("/build/src/target/release/libveredas_aranha.rlib: /build/src/crates/veredas-aranha/src/lib.rs{lib_extra}\n")).unwrap();
        // Each build's trace (docs/questions.md Q448): rustc's reads of the sources.
        let traces = built_dir.path().join("trace");
        std::fs::create_dir_all(&traces).unwrap();
        for (c, file) in [("veredas-core", "crates/veredas-core/src/main.rs"), ("veredas-aranha", "crates/veredas-aranha/src/lib.rs")] {
            std::fs::write(
                traces.join(format!("{c}.trace")),
                format!("1 execve(\"/opt/cargo/bin/cargo\", [\"cargo\"], 0x1 /* 1 vars */) = 0\n1 vfork() = 2\n2 execve(\"/opt/cargo/bin/rustc\", [\"rustc\"], 0x1 /* 1 vars */) = 0\n2 openat(AT_FDCWD</build/src>, \"{file}\", O_RDONLY|O_CLOEXEC) = 3</build/src/{file}>\n"),
            )
            .unwrap();
        }
    };
    let name = "veredas-9.9.9-x86_64-unknown-linux-gnu";
    let rustc = "rustc 1.100.0 (0ef1bc386 2026-11-09)";
    let text = "# the manifest's text\n";
    let work = tempfile::tempdir().unwrap();
    let packed = work.path().join(format!("{name}.tar.gz"));

    // The builder ran another toolchain than the suite: refused before anything is assembled.
    dep_info("", "");
    match cut::after_build(&recipe(), c.path(), &commit, rustc, &built("rustc 1.99.0 (5a1b2c3d4 2026-10-01)"), name, &held, text, SBOM, work.path()) {
        Err(CutError::Refused(e)) => assert_eq!(e, format!("the builder ran `rustc 1.99.0 (5a1b2c3d4 2026-10-01)`, the suite was tested with `{rustc}`")),
        other => panic!("not refused: {other:?}"),
    }
    assert!(!work.path().join(name).exists() && !packed.exists());

    // A compilation that read a file of the tree its version does not name, and one outside the
    // tree: each refused by name before anything is assembled.
    dep_info(" /build/src/docs/fora.rs /etc/fora.conf", " /build/src/crates/veredas-core/src/schema.rs");
    match cut::after_build(&recipe(), c.path(), &commit, rustc, &built(rustc), name, &held, text, SBOM, work.path()) {
        Err(CutError::Refused(e)) => assert_eq!(
            e,
            "the library of veredas-aranha read crates/veredas-core/src/schema.rs, which its version does not name\n\
             `segundo` of veredas-core read /etc/fora.conf, which its version does not name\n`segundo` of veredas-core read docs/fora.rs, which its version does not name"
        ),
        other => panic!("not refused: {other:?}"),
    }
    assert!(!work.path().join(name).exists() && !packed.exists());
    // No dep-info for one, an executable's or a library's: refused, naming where it was looked for.
    for (file, what) in [("primeiro.d", "`primeiro` of veredas-core"), ("libveredas_aranha.d", "the library of veredas-aranha")] {
        dep_info("", "");
        std::fs::remove_file(deps.join(file)).unwrap();
        match cut::after_build(&recipe(), c.path(), &commit, rustc, &built(rustc), name, &held, text, SBOM, work.path()) {
            Err(CutError::Refused(e)) => assert!(e.starts_with(&format!("the build left no dep-info for {what} ({}: ", deps.join(file).display())), "{e}"),
            other => panic!("not refused: {other:?}"),
        }
        assert!(!work.path().join(name).exists() && !packed.exists());
    }
    dep_info("", "");

    // A build whose trace shows a process reading what its version does not name (a build script's
    // undeclared read, docs/questions.md Q448), and a build that left no trace: refused, nothing
    // assembled.
    let traces = built_dir.path().join("trace");
    let core_trace = std::fs::read_to_string(traces.join("veredas-core.trace")).unwrap();
    std::fs::write(
        traces.join("veredas-core.trace"),
        format!("{core_trace}1 vfork() = 3\n3 execve(\"/build/src/target/release/build/veredas-core/0123456789abcdef/out/build_script_build\", [\"build_script_build\"], 0x1 /* 1 vars */) = 0\n3 openat(AT_FDCWD</build/src/crates/veredas-core>, \"../../docs/outro.txt\", O_RDONLY|O_CLOEXEC) = 3</build/src/docs/outro.txt>\n"),
    )
    .unwrap();
    match cut::after_build(&recipe(), c.path(), &commit, rustc, &built(rustc), name, &held, text, SBOM, work.path()) {
        Err(CutError::Refused(e)) => assert_eq!(e, "the build of veredas-core: build_script_build read docs/outro.txt, which its version does not name"),
        other => panic!("not refused: {other:?}"),
    }
    assert!(!work.path().join(name).exists() && !packed.exists());
    dep_info("", "");
    std::fs::remove_file(traces.join("veredas-aranha.trace")).unwrap();
    match cut::after_build(&recipe(), c.path(), &commit, rustc, &built(rustc), name, &held, text, SBOM, work.path()) {
        Err(CutError::Refused(e)) => assert!(e.starts_with(&format!("the build left no trace for veredas-aranha ({}: ", traces.join("veredas-aranha.trace").display())), "{e}"),
        other => panic!("not refused: {other:?}"),
    }
    dep_info("", "");

    // Executables needing more of the C library than the tester machine offers: each refused by
    // name, nothing packed.
    let glibc = bundle::needs(&vm::run("objdump", &["-p", &bin.join("primeiro").display().to_string()], None).unwrap())["GLIBC"].clone();
    let mut old = recipe();
    old.base.glibc = "2.2".into();
    match cut::after_build(&old, c.path(), &commit, rustc, &built(rustc), name, &held, text, SBOM, work.path()) {
        Err(CutError::Vm(VmError::Failed { program, status, stderr })) => {
            assert_eq!((program.as_str(), status.as_str()), ("the executables' check", "refused"));
            assert_eq!(
                stderr,
                format!(
                    "primeiro needs GLIBC_{glibc}, the tester machine offers GLIBC_2.2: it would not start there\nsegundo needs GLIBC_{glibc}, the tester machine offers GLIBC_2.2: it would not start there"
                )
            );
        }
        other => panic!("not refused: {other:?}"),
    }
    assert!(!packed.exists());

    // Right: packed, extracted again into `check`, matching its sums, the executables as built.
    let (p, extracted) = cut::after_build(&recipe(), c.path(), &commit, rustc, &built(rustc), name, &held, text, SBOM, work.path()).unwrap();
    assert_eq!((p, extracted.clone()), (packed.clone(), work.path().join("check").join(name)));
    // The component list in the bundle, under its sums, and beside it.
    assert_eq!(std::fs::read_to_string(extracted.join("sbom.cdx.json")).unwrap(), SBOM);
    assert!(std::fs::read_to_string(extracted.join("SHA256SUMS")).unwrap().lines().any(|l| l.ends_with("  sbom.cdx.json")));
    assert_eq!(std::fs::read_to_string(work.path().join(format!("{name}.cdx.json"))).unwrap(), SBOM);
    let epoch = String::from_utf8(Command::new("git").arg("-C").arg(c.path()).args(["show", "-s", "--format=%ct", &commit]).output().unwrap().stdout).unwrap();
    let entries = listing(&packed);
    assert!(entries.len() > 10, "{entries:?}");
    let want_date = utc(epoch.trim().parse().unwrap());
    for e in &entries {
        assert_eq!((e.owner.as_str(), &e.date), ("0/0", &want_date), "{}", e.name);
    }
    assert_in_name_order(&entries);
    assert_eq!(bundle::verify_sums(&extracted).unwrap(), Vec::<String>::new());
    for b in &bins {
        assert_eq!(std::fs::read(extracted.join("bin").join(b)).unwrap(), std::fs::read(bin.join(b)).unwrap());
    }
    assert_eq!(std::fs::read_to_string(extracted.join("release.toml")).unwrap(), text);
    assert!(extracted.join("planta/bench.toml").is_file());

    // The same executables, and a second component's, able to join portal's shared instance, the
    // bundle holding no `veredas-portal` beside them: refused once extracted again, each named.
    let joins = || {
        Ok(vec![alforge::manifest::Linked {
            version: "2.0.0".into(),
            dir: Some("crates/veredas-portal".into()),
            from: "crates/veredas-portal".into(),
            features: ["peer".to_string()].into_iter().collect(),
        }])
    };
    // A component built as the others are: its executable, its dep-info and its trace.
    let component = |name: &str, bin_name: &str, input: &str, portal: Result<Vec<alforge::manifest::Linked>, String>| {
        stand_in(&bin, bin_name);
        let folder = format!("crates/{name}");
        std::fs::write(deps.join(format!("{bin_name}.d")), format!("/build/src/target/release/{bin_name}: /build/src/{folder}/src/main.rs\n")).unwrap();
        std::fs::write(
            traces.join(format!("{name}.trace")),
            format!("1 execve(\"/opt/cargo/bin/cargo\", [\"cargo\"], 0x1 /* 1 vars */) = 0\n1 vfork() = 2\n2 execve(\"/opt/cargo/bin/rustc\", [\"rustc\"], 0x1 /* 1 vars */) = 0\n2 openat(AT_FDCWD</build/src>, \"{folder}/src/main.rs\", O_RDONLY|O_CLOEXEC) = 3</build/src/{folder}/src/main.rs>\n"),
        )
        .unwrap();
        alforge::manifest::Held {
            dir: folder.clone(),
            name: name.into(),
            version: "2.0.0".into(),
            bins: [bin_name.to_string()].into_iter().collect(),
            features: Default::default(),
            unshipped: Default::default(),
            never: Default::default(),
            lib: None,
            inputs: Ok(alforge::inputs::Inputs([(format!("{folder}/"), input.to_string())].into_iter().collect())),
            packages: alforge::inputs::Packages { names: [name.to_string()].into_iter().collect(), vendored: Default::default() },
            portal,
        }
    };
    let mut joined = held.clone();
    joined.get_mut("veredas-core").unwrap().portal = joins();
    joined.insert("veredas-oficina".into(), component("veredas-oficina", "terceiro", "5", joins()));
    match cut::after_build(&recipe(), c.path(), &commit, rustc, &built(rustc), name, &joined, text, SBOM, work.path()) {
        Err(CutError::Refused(e)) => assert_eq!(
            e,
            "`primeiro` can join portal's shared instance and the bundle holds no `bin/veredas-portal` (portal's executable beside it)\n\
             `segundo` can join portal's shared instance and the bundle holds no `bin/veredas-portal` (portal's executable beside it)\n\
             `terceiro` can join portal's shared instance and the bundle holds no `bin/veredas-portal` (portal's executable beside it)"
        ),
        other => panic!("not refused: {other:?}"),
    }
    // The release holding portal: its executable built with the others and packed beside them, the
    // joiners passed.
    joined.insert("veredas-portal".into(), component("veredas-portal", "veredas-portal", "6", Ok(Vec::new())));
    let (_, extracted) = cut::after_build(&recipe(), c.path(), &commit, rustc, &built(rustc), name, &joined, text, SBOM, work.path()).unwrap();
    for b in ["primeiro", "segundo", "terceiro", "veredas-portal"] {
        let shipped = std::fs::symlink_metadata(extracted.join("bin").join(b)).unwrap();
        assert!(shipped.is_file(), "{b}");
        assert_eq!(std::fs::read(extracted.join("bin").join(b)).unwrap(), std::fs::read(bin.join(b)).unwrap(), "{b}");
    }
    assert_eq!(bundle::verify_sums(&extracted).unwrap(), Vec::<String>::new());

    // The archive changed after it was packed (a file changed, one added, one taken out): its
    // extraction is refused, each file named.
    let again = tempfile::tempdir().unwrap();
    vm::run("tar", &["-xzf", &packed.display().to_string(), "-C", &again.path().display().to_string()], None).unwrap();
    let inner = again.path().join(name);
    std::fs::write(inner.join("release.toml"), "# another text\n").unwrap();
    std::fs::write(inner.join("extra.txt"), "not packed by the cut\n").unwrap();
    std::fs::remove_file(inner.join("bin/segundo")).unwrap();
    let tampered = again.path().join("tampered.tar.gz");
    bundle::pack(again.path(), name, "1", &tampered).unwrap();
    match cut::unpack_checked(&tampered, &work.path().join("check"), name) {
        Err(CutError::Refused(e)) => assert_eq!(
            e,
            "the packed bundle does not match its sums:\nextra.txt is not in SHA256SUMS\nrelease.toml does not match its sum\nbin/segundo is in SHA256SUMS and not in the bundle"
        ),
        other => panic!("not refused: {other:?}"),
    }
    assert!(!work.path().join("check").join(name).join("bin/primeiro").exists() || work.path().join("check").join(name).join("extra.txt").exists(), "the check folder holds the tampered archive alone");
}

#[test]
fn the_builder_builds_locked_offline_on_its_processors_and_refuses_a_bin_cargo_did_not_build() {
    let r = recipe();
    assert_eq!(r.builder.cpus, 4);
    // Each component built alone, so cargo unifies features within its own inputs.
    // A component that ships no executable has its library built alone, for its dep-info.
    let build = |p: &str, bins: &[&str], lib: &str| builder::Build { package: p.into(), version: "2.0.0".into(), dir: format!("crates/{p}"), bins: bins.iter().map(|b| b.to_string()).collect(), lib: Some(lib.into()), features: vec![] };
    // Portal's `porteiro` requires features, which its build turns on whatever its defaults are
    // (docs/questions.md Q443), each quoted for the shell: a dependency's as cargo states it, its
    // own as `<package>/<feature>`, which a root package of the workspace cannot take for its own.
    let mut portal = build("veredas-portal", &["veredas-portal", "porteiro"], "veredas_portal");
    portal.features = vec!["dep/servir".into(), "it's".into()];
    let builds = vec![build("veredas-aranha", &[], "veredas_aranha"), build("veredas-maquinar", &["veredas-bancada"], "veredas_maquinar"), portal];
    // A component with neither an executable nor a library builds nothing.
    let mut nothing = build("veredas-y", &[], "unused");
    nothing.lib = None;
    assert_eq!(builder::script(&r, &[nothing.clone()]), builder::script(&r, &[]));
    let script = builder::script(&r, &builds);
    let control = builder::CONTROL_CHECK;
    assert_eq!(
        script,
        format!("set -eu\nexport RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:/usr/sbin:/usr/bin:/sbin:/bin\n\
         cd /build/src\nmkdir -p /build/out/bin /build/out/deps /build/out/trace\nrustc --version > /build/out/toolchain\nldd --version | head -1 > /build/out/libc\n\
         {qt_env}\n{qt_stage}\n\
         {st} /build/out/trace/veredas-aranha.trace cargo build --release --locked --offline --jobs 4 -p veredas-aranha@2.0.0 --lib\n\
         {st} /build/out/trace/veredas-maquinar.trace cargo build --release --locked --offline --jobs 4 -p veredas-maquinar@2.0.0 --bins\n\
         {st} /build/out/trace/veredas-portal.trace cargo build --release --locked --offline --jobs 4 -p veredas-portal@2.0.0 --bins --features 'dep/servir' --features 'veredas-portal/it'\\''s'\n\
         {control}\nmissing=\n\
         cp target/release/libveredas_aranha.d /build/out/deps/\n\
         if [ -f target/release/veredas-bancada ]; then cp target/release/veredas-bancada /build/out/bin/; cp target/release/veredas-bancada.d /build/out/deps/; else echo \"ALFORGE-MISSING veredas-bancada\"; missing=1; fi\n\
         if [ -f target/release/veredas-portal ]; then cp target/release/veredas-portal /build/out/bin/; cp target/release/veredas-portal.d /build/out/deps/; else echo \"ALFORGE-MISSING veredas-portal\"; missing=1; fi\n\
         if [ -f target/release/porteiro ]; then cp target/release/porteiro /build/out/bin/; cp target/release/porteiro.d /build/out/deps/; else echo \"ALFORGE-MISSING porteiro\"; missing=1; fi\n\
         [ -z \"$missing\" ]\n\
         stage_qt 'veredas-bancada' 'crates/veredas-maquinar'\nstage_qt 'veredas-portal' 'crates/veredas-portal'\nstage_qt 'porteiro' 'crates/veredas-portal'\n\
         echo ALFORGE-BUILD-OK\n", qt_env = builder::QT_ENV, qt_stage = builder::QT_STAGE, st = alforge::trace::STRACE)
    );
    // The script run here as the builder runs it (its `/build` a folder of the test's, stand-ins
    // for `cargo` and `rustc` first on its PATH), once with every bin built and once with one not.
    use std::os::unix::fs::PermissionsExt;
    // Every bin is required, `porteiro` with its features as much as the rest (docs/questions.md
    // Q443): a run without it is refused by its name.
    for built in [vec!["veredas-bancada", "veredas-portal", "porteiro"], vec!["veredas-bancada", "veredas-portal"], vec!["veredas-bancada"]] {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("build");
        let stub = d.path().join("stub");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("out")).unwrap();
        std::fs::create_dir_all(&stub).unwrap();
        let touch: String = built.iter().map(|b| format!(" target/release/{b} target/release/{b}.d")).collect::<String>() + " target/release/libveredas_aranha.d";
        // A stand-in for the tracer too: its log made, the build run.
        for (name, text) in [
            ("cargo", format!("#!/bin/sh\necho \"cargo $*\" >> '{}'\nmkdir -p target/release\ntouch{touch}\n", d.path().join("calls").display())),
            ("rustc", "#!/bin/sh\necho 'rustc 1.100.0 (0ef1bc386 2026-11-09)'\n".to_string()),
            ("strace", "#!/bin/sh\nwhile [ \"$1\" != -o ]; do shift; done\nshift; : > \"$1\"; shift\nexec \"$@\"\n".to_string()),
        ] {
            std::fs::write(stub.join(name), text).unwrap();
            std::fs::set_permissions(stub.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let here = script.replace("/build", &root.display().to_string()).replace("PATH=/opt/cargo/bin:", &format!("PATH={}:", stub.display()));
        assert!(!std::path::Path::new("/opt/qt/qt/lib").exists(), "no Qt where the builder mounts it");
        let log_path = root.join("out/build.log");
        let status = Command::new("sh").arg("-c").arg(format!("sh -c \"$1\" > '{}' 2>&1", log_path.display())).arg("sh").arg(&here).status().unwrap();
        let log = std::fs::read_to_string(&log_path).unwrap();
        assert_eq!(
            std::fs::read_to_string(d.path().join("calls")).unwrap(),
            "cargo build --release --locked --offline --jobs 4 -p veredas-aranha@2.0.0 --lib\ncargo build --release --locked --offline --jobs 4 -p veredas-maquinar@2.0.0 --bins\ncargo build --release --locked --offline --jobs 4 -p veredas-portal@2.0.0 --bins --features dep/servir --features veredas-portal/it's\n"
        );
        assert_eq!(std::fs::read_to_string(root.join("out/toolchain")).unwrap(), "rustc 1.100.0 (0ef1bc386 2026-11-09)\n");
        let mut shipped: Vec<String> = std::fs::read_dir(root.join("out/bin")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        shipped.sort();
        let mut built = built.clone();
        built.sort();
        assert_eq!(shipped, built);
        let mut infos: Vec<String> = std::fs::read_dir(root.join("out/deps")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        infos.sort();
        let mut want: Vec<String> = built.iter().map(|b| format!("{b}.d")).chain(["libveredas_aranha.d".to_string()]).collect();
        want.sort();
        assert_eq!(infos, want, "each executable's dep-info beside it, and the library's of the component that ships none");
        let console = format!("ALFORGE-BUILD-EXIT {}", status.code().unwrap());
        let judged = builder::outcome(&log, &console, true, &log_path);
        let missing: Vec<&str> = ["veredas-portal", "porteiro"].into_iter().filter(|b| !built.contains(b)).collect();
        if missing.is_empty() {
            assert!(status.success() && log.ends_with("ALFORGE-BUILD-OK\n"), "{log}");
            assert!(judged.is_ok(), "{judged:?}");
        } else {
            assert_eq!(status.code(), Some(1), "{log}");
            assert_eq!(log, missing.iter().map(|b| format!("ALFORGE-MISSING {b}\n")).collect::<String>());
            match judged {
                Err(VmError::Failed { program, status, stderr }) => assert_eq!(
                    (program.as_str(), status.as_str(), stderr),
                    (
                        "the build in the builder machine",
                        "refused",
                        missing.iter().map(|b| format!("cargo built no `{b}` with the features its executables need: the release would not ship it")).collect::<Vec<_>>().join("\n")
                    )
                ),
                other => panic!("not refused: {other:?}"),
            }
        }
    }
    // A build that leaves a name holding a control character under `/build` (a build script's
    // `gen\nx.rs`, a tab, DEL), in the tree, the output or the vendored sources: the script fails
    // before copying anything, and the build is refused by that reason. A name without one passes.
    // C1's controls, a backslash and Unicode's whitespace too, which cargo's reading of rustc's
    // dep-info misreads; a space and other non-ASCII letters pass.
    for (made, fails) in [
        ("src/target/release/build/x/0123456789abcdef/out/gen\nx.rs", true),
        ("src/crates/a\tb.rs", true),
        ("vendor/c-1.0.0/d\u{7f}.rs", true),
        ("src/a/gen\u{85}x.rs", true),
        ("src/a/gen\u{9b}x.rs", true),
        ("src/a/gen\u{a0}x.rs", true),
        ("src/a/gen\u{2028}x.rs", true),
        ("src/a/x\u{1680}y", true),
        ("src/a/x\u{2000}y", true),
        ("src/a/x\u{202f}y", true),
        ("src/a/x\u{205f}y", true),
        ("src/a/x\u{3000}y", true),
        ("src/crates/veredas-core/src/a\\", true),
        ("src/crates/veredas-core/src/data ", true),
        ("src/target/release/build/x/0123456789abcdef/out/gen x.rs", false),
        ("src/a/ação€¡.rs", false),
    ]
    .into_iter()
    .map(|(m, f)| (m.to_string(), f))
    // Every C1 control and every whitespace of Unicode's but the space, one by one.
    .chain(('\u{80}'..='\u{9f}').chain(['\u{a0}', '\u{1680}', '\u{2028}', '\u{2029}', '\u{202f}', '\u{205f}', '\u{3000}']).chain('\u{2000}'..='\u{200a}').map(|c| (format!("src/u/x{c}y"), true)))
    .chain(['\u{a1}', '\u{200b}', '\u{2030}', '\u{3001}', '\u{1681}'].into_iter().map(|c| (format!("src/u/x{c}y"), false)))
    // The same in a folder's name, a build script's `OUT_DIR/d<U+00A0>/` among them, and a folder
    // ending in a space.
    .chain(('\u{80}'..='\u{9f}').chain(['\u{a0}', '\u{1680}', '\u{2028}', '\u{2029}', '\u{202f}', '\u{205f}', '\u{3000}', '\\']).chain('\u{2000}'..='\u{200a}').map(|c| (format!("src/u/d{c}/z"), true)))
    .chain([("src/u/data /z".to_string(), true), ("src/u/da ta/z".to_string(), false)])
    {
        let made = made.as_str();
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("build");
        let file = root.join(made);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::create_dir_all(root.join("out")).unwrap();
        std::fs::write(&file, "").unwrap();
        let ran = Command::new("sh").arg("-c").arg(builder::CONTROL_CHECK.replace("/build", &root.display().to_string())).output().unwrap();
        assert_eq!((ran.status.success(), String::from_utf8_lossy(&ran.stdout).into_owned()), (!fails, if fails { "ALFORGE-CONTROL-NAME\n".to_string() } else { String::new() }), "{made:?}");
    }
    // After every build, before anything is copied out (the staging function's own lines are
    // defined before the builds and run after the copies).
    let at = |f: &dyn Fn(&str) -> bool| script.lines().position(f).unwrap();
    assert!(at(&|l| l == builder::CONTROL_CHECK) > at(&|l| l.contains(" cargo build ") && l.contains("-p veredas-portal@2.0.0 --bins")));
    assert!(at(&|l| l == builder::CONTROL_CHECK) < at(&|l| l.starts_with("cp target/release/")));
    assert!(at(&|l| l.starts_with("cp target/release/")) < at(&|l| l.starts_with("stage_qt ")));
    match builder::outcome("ALFORGE-CONTROL-NAME\n", "ALFORGE-BUILD-EXIT 1", true, Path::new("/build/out/build.log")) {
        Err(VmError::Failed { program, status, stderr }) => assert_eq!(
            (program.as_str(), status.as_str(), stderr.as_str()),
            (
                "the build in the builder machine",
                "refused",
                "a name under /build holds a control character, a backslash or a whitespace other than a space, or ends in a space, after the build: cargo's dep-info would misread it and hide reads after it"
            )
        ),
        other => panic!("not refused: {other:?}"),
    }
    // A build that did not finish: no OK in its log, another exit on the console, its disk unread.
    let log_path = Path::new("/build/out/build.log");
    for (log, console, unpacked) in [("cargo: error\n", "ALFORGE-BUILD-EXIT 0", true), ("ALFORGE-BUILD-OK\n", "ALFORGE-BUILD-EXIT 101", true), ("ALFORGE-BUILD-OK\n", "ALFORGE-BUILD-EXIT 0", false)] {
        match builder::outcome(log, console, unpacked, log_path) {
            Err(VmError::Failed { program, status, .. }) => {
                assert_eq!((program.as_str(), status.as_str()), ("the build in the builder machine", "no ALFORGE-BUILD-OK (its log: /build/out/build.log)"))
            }
            other => panic!("not refused: {other:?}"),
        }
    }
}

#[test]
fn a_machine_starts_with_12_gb_available_and_the_engines_lock_is_the_one_flock_takes() {
    assert_eq!(vm::AVAILABLE_BEFORE_A_MACHINE, 12 * 1024 * 1024 * 1024);
    assert_eq!(vm::memory_available_in("MemTotal:       65000000 kB\nMemFree:         9000000 kB\nMemAvailable:   12582912 kB\n"), Some(12 << 30));
    assert_eq!(vm::memory_available_in("MemTotal:       65000000 kB\n"), None);
    // Under the rule a machine is refused once the wait is over, the two amounts named.
    let now = vm::available_memory().unwrap();
    assert!(vm::wait_for_memory(now / 2, std::time::Duration::ZERO).is_ok());
    match vm::wait_for_memory(u64::MAX, std::time::Duration::ZERO) {
        Err(VmError::Failed { program, status, stderr }) => {
            assert_eq!((program.as_str(), status.as_str()), ("the machine's start", "refused"));
            assert!(stderr.starts_with("the host has ") && stderr.ends_with(&format!(" MB available, a machine waits for {} MB", u64::MAX >> 20)), "{stderr}");
        }
        other => panic!("not refused: {other:?}"),
    }
    // The engine's lock is the file `flock` locks, held exclusively until it is dropped.
    assert_eq!(vm::ENGINE_LOCK, "/tmp/veredas-engine.lock");
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("engine.lock");
    let free = || Command::new("flock").arg("-n").arg(&f).arg("true").status().unwrap().success();
    let held = vm::lock(&f).unwrap();
    assert!(!free(), "flock took the lock while alforge held it");
    drop(held);
    assert!(free(), "the lock outlived its holder");
}

/// A throwaway repository a trial cut can read up to its build: one component, `veredas-core`
/// 2.0.0, its root manifest `workspace`, and the recipe `recipe` (none when `None`) committed.
fn repo_for_cut(workspace: &str, recipe: Option<&str>) -> (Repo, String) {
    let r = Repo { dir: tempfile::tempdir().unwrap() };
    r.git(&["init", "-q", "-b", "main"]);
    r.write(".gitignore", "/target/\n");
    r.write("Cargo.toml", workspace);
    r.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT OR Apache-2.0\"\n");
    r.write("crates/veredas-core/src/lib.rs", "\n");
    if let Some(text) = recipe {
        r.write("tools/alforge/maquina/maquina.toml", text);
    }
    let commit = r.commit("core 2.0.0");
    (r, commit)
}

/// The repository's recipe with its base at an address nothing answers (a cut that got as far as
/// its build would stop at the first download) and `from` replaced by `to`.
/// The recipe `text` with its `licences = [ ... ]` list replaced by `to`.
fn without_licences(text: &str, to: &str) -> String {
    let start = text.find("licences = [").unwrap();
    let end = start + text[start..].find("]\n").unwrap() + 2;
    format!("{}{to}{}", &text[..start], &text[end..])
}

fn recipe_with(from: &str, to: &str) -> String {
    let text = std::fs::read_to_string(repo_root().join("tools/alforge/maquina/maquina.toml")).unwrap();
    assert_eq!(text.matches(from).count(), 1, "{from}");
    text.lines()
        .map(|l| if l.starts_with("url = ") { "url = \"https://127.0.0.1:9/alforge-stub.qcow2\"\n".to_string() } else { format!("{l}\n") })
        .collect::<String>()
        .replace(from, to)
}

/// A trial cut of release 9.9.9 of the repository at `root`: its outcome, and whether it left
/// anything (its work folder, a manifest where it writes).
fn trial_cut(root: &Path) -> (Result<cut::Cut, CutError>, bool) {
    let out = tempfile::tempdir().unwrap();
    let work = root.join("target/alforge/9.9.9");
    let o = Options { release: semver::Version::parse("9.9.9").unwrap(), out: out.path().to_path_buf(), work: work.clone(), run_suite: false };
    let got = cut::cut(root, &o);
    let left = work.exists() || out.path().join("9.9.9.toml").exists();
    (got, left)
}

#[test]
fn every_refusal_before_the_build_stops_the_cut_with_nothing_built() {
    let workspace = "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-core\"]\n";
    let message = |got: Result<cut::Cut, CutError>| match got {
        Err(e) => e.to_string(),
        Ok(c) => panic!("cut: {:?}", c.manifest),
    };

    // The commit holds no recipe.
    let (r, c) = repo_for_cut(workspace, None);
    let (got, left) = trial_cut(r.dir.path());
    assert_eq!(message(got), format!("commit {c} holds no tools/alforge/maquina/maquina.toml"));
    assert!(!left);

    // The commit's recipe refused by core's header reader, by a misspelled key and by a value.
    for (from, to, want) in [
        ("\nversion = 1\n", "\nversion = 2\n", None),
        ("glibc = \"2.41\"", "glibcc = \"2.41\"", Some("a machine recipe: unknown field `glibcc`")),
        ("glibc = \"2.41\"", "glibc = \"v2.41\"", Some("a machine recipe: `base.glibc` is `v2.41`, not a version of dotted digits")),
    ] {
        let (r, _) = repo_for_cut(workspace, Some(&recipe_with(from, to)));
        let (got, left) = trial_cut(r.dir.path());
        match (got, want) {
            (Err(CutError::Recipe(RecipeError::Header(e))), None) => assert!(e.to_string().contains("version"), "{e}"),
            (Err(CutError::Recipe(RecipeError::Invalid(e))), Some(w)) => assert!(format!("a machine recipe: {e}").starts_with(w), "{e}"),
            (other, _) => panic!("{to}: {:?}", other.map(|c| c.manifest)),
        }
        assert!(!left, "{to}");
    }

    // A recipe naming Qt and no source of its licences' texts (docs/questions.md Q450), a recipe
    // from before the ruling or an empty list: refused before anything runs.
    for to in ["", "licences = []\n"] {
        let (r, _) = repo_for_cut(workspace, Some(&without_licences(&recipe_with("cpus = 4", "cpus = 4"), to)));
        let (got, left) = trial_cut(r.dir.path());
        assert_eq!(message(got), "`builder.qt.licences` names no source of the texts of Qt's licences (docs/questions.md Q450)", "{to}");
        assert!(!left, "{to}");
    }

    // A commit leaving out of a release a name that is no component (docs/questions.md Q451):
    // refused before anything runs.
    let (r, c) = repo_for_cut(&format!("{workspace}\n[workspace.metadata.veredas]\nleft-out = [\"veredas-nada\"]\n"), Some(&recipe_with("cpus = 4", "cpus = 4")));
    let (got, left) = trial_cut(r.dir.path());
    assert_eq!(message(got), format!("commit {c} leaves `veredas-nada` out of a release, and it is no component there (`[workspace.metadata.veredas] left-out`)"));
    assert!(!left);

    // A component stating no licence (docs/questions.md Q35): refused before anything runs.
    let (r, _) = repo_for_cut(workspace, Some(&recipe_with("cpus = 4", "cpus = 4")));
    r.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n");
    r.commit("core states no licence");
    let (got, left) = trial_cut(r.dir.path());
    assert_eq!(message(got), "veredas-core@2.0.0 states no licence (`license` or `license-file`): a release carries every package's licence");
    assert!(!left);
    // An empty one states none.
    let (r, _) = repo_for_cut(workspace, Some(&recipe_with("cpus = 4", "cpus = 4")));
    r.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"\"\n");
    r.commit("core states an empty licence");
    let (got, left) = trial_cut(r.dir.path());
    assert_eq!(message(got), "veredas-core@2.0.0 states no licence (`license` or `license-file`): a release carries every package's licence");
    assert!(!left);
    // A licence file the commit does not hold: refused before anything runs, naming it.
    let (r, _) = repo_for_cut(workspace, Some(&recipe_with("cpus = 4", "cpus = 4")));
    r.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense-file = \"LICENCA\"\n");
    let c = r.commit("core's licence file is not there");
    let (got, left) = trial_cut(r.dir.path());
    assert_eq!(message(got), format!("veredas-core@2.0.0 names its licence file crates/veredas-core/LICENCA, which commit {c} does not hold: a release carries the text its licence is"));
    assert!(!left);

    // The commit's components refused (its root manifest no workspace).
    let (r, c) = repo_for_cut("[package]\nname = \"veredas-raiz\"\nversion = \"2.0.0\"\nedition = \"2024\"\n", Some(&recipe_with("cpus = 4", "cpus = 4")));
    let (got, left) = trial_cut(r.dir.path());
    assert_eq!(message(got), format!("commit {c}: its Cargo.toml is no workspace (`[workspace]`): cargo would look for one above the tree"));
    assert!(!left);

    // A component whose build inputs do not read (it depends on a crate and the commit holds no
    // lock file to pin it): what its version names cannot be held to its build.
    let (r, _) = repo_for_cut(workspace, Some(&recipe_with("cpus = 4", "cpus = 4")));
    r.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nserde = \"1\"\n");
    r.commit("core uses serde, nothing locked");
    let (got, left) = trial_cut(r.dir.path());
    assert_eq!(message(got), "veredas-core's build inputs do not read: veredas-core depends on `serde` and the commit holds no Cargo.lock to pin it");
    assert!(!left);

    // The manifest it would write refused against the repository (a shallow clone's history is
    // cut), before anything runs.
    let (r, _) = repo_for_cut(workspace, Some(&recipe_with("cpus = 4", "cpus = 4")));
    let shallow = tempfile::tempdir().unwrap();
    let out = Command::new("git").args(["clone", "-q", "--depth", "1"]).arg(format!("file://{}", r.dir.path().display())).arg(shallow.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let (got, left) = trial_cut(shallow.path());
    assert_eq!(message(got), "release 9.9.9 would not check:\nthe repository is a shallow clone: its history is cut, and a release is checked against the whole of it");
    assert!(!left);
}

/// One entry of an archive's listing (`tar --numeric-owner --utc --full-time -tv`).
#[derive(Debug)]
struct Entry {
    mode: String,
    owner: String,
    date: (String, String),
    name: String,
}

/// The entries of a gzipped archive as GNU tar lists them, its owners by number and its dates in
/// UTC, whatever the shell's `TAR_OPTIONS`.
fn listing(archive: &Path) -> Vec<Entry> {
    let out = Command::new("tar").args(["--numeric-owner", "--utc", "--full-time", "--quoting-style=literal", "-tvzf"]).arg(archive).env_remove("TAR_OPTIONS").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| {
            // The mode, the owner, the size, the date, the time, the name (none holds a space).
            let f: Vec<&str> = l.split_whitespace().collect();
            assert_eq!(f.len(), 6, "{l}");
            Entry { mode: f[0].into(), owner: f[1].into(), date: (f[3].into(), f[4].into()), name: f[5].into() }
        })
        .collect()
}

/// `seconds` since the epoch as tar's `--utc --full-time` prints them: the date, the time.
fn utc(seconds: i64) -> (String, String) {
    let out = Command::new("date").args(["-u", "-d"]).arg(format!("@{seconds}")).arg("+%Y-%m-%d %H:%M:%S").output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let (d, t) = text.trim().split_once(' ').unwrap();
    (d.into(), t.into())
}

/// The entries depth first, every folder's children in the byte order of their names (what
/// `--sort=name` gives): each entry's path, read part by part, after the one before it.
fn assert_in_name_order(entries: &[Entry]) {
    let parts = |e: &Entry| e.name.trim_end_matches('/').split('/').map(|s| s.as_bytes().to_vec()).collect::<Vec<_>>();
    for w in entries.windows(2) {
        assert!(parts(&w[0]) < parts(&w[1]), "{} before {}", w[0].name, w[1].name);
    }
}

#[test]
fn a_bundles_entries_are_in_name_order_owned_by_root_by_number_and_dated_at_its_epoch() {
    // Files made out of name order (twenty in a shuffled order, then `b` before `a`), so the order
    // the folder hands them back in is not their names'.
    let work = tempfile::tempdir().unwrap();
    let dir = work.path().join("veredas-y");
    std::fs::create_dir_all(dir.join("many")).unwrap();
    for i in 0..20 {
        std::fs::write(dir.join("many").join(format!("f{:02}", (i * 7) % 20)), format!("{i}\n")).unwrap();
    }
    std::fs::write(dir.join("b"), "b\n").unwrap();
    std::fs::write(dir.join("a"), "a\n").unwrap();
    let out = work.path().join("y.tar.gz");
    bundle::pack(work.path(), "veredas-y", "1795300000", &out).unwrap();
    let entries = listing(&out);
    let mut want = vec!["veredas-y/".to_string(), "veredas-y/a".into(), "veredas-y/b".into(), "veredas-y/many/".into()];
    want.extend((0..20).map(|n| format!("veredas-y/many/f{n:02}")));
    assert_eq!(entries.iter().map(|e| e.name.clone()).collect::<Vec<_>>(), want);
    assert_in_name_order(&entries);
    for e in &entries {
        assert_eq!((e.owner.as_str(), &e.date.0, &e.date.1), ("0/0", &"2026-11-21".to_string(), &"22:26:40".to_string()), "{}", e.name);
        assert!(e.mode == "drwxr-xr-x" || e.mode == "-rw-r--r--", "{e:?}");
    }
}

#[test]
fn an_executable_name_two_components_build_is_refused_before_anything_runs() {
    // Two components each building `ferramenta` (cargo builds one file of that name, warning only),
    // and a third building `outra`.
    let r = Repo { dir: tempfile::tempdir().unwrap() };
    r.git(&["init", "-q", "-b", "main"]);
    r.write(".gitignore", "/target/\n");
    r.write("Cargo.toml", "[workspace]\nmembers = [\"crates/veredas-a\", \"crates/veredas-b\", \"crates/veredas-c\"]\nresolver = \"3\"\n");
    for (c, bins) in [("veredas-a", ["ferramenta", "a"]), ("veredas-b", ["ferramenta", "outra"]), ("veredas-c", ["outra", "c"])] {
        let targets: String = bins.iter().map(|b| format!("\n[[bin]]\nname = \"{b}\"\npath = \"src/{b}.rs\"\n")).collect();
        r.write(&format!("crates/{c}/Cargo.toml"), &format!("[package]\nname = \"{c}\"\nversion = \"2.0.0\"\nedition = \"2024\"\n{targets}"));
        for b in bins {
            r.write(&format!("crates/{c}/src/{b}.rs"), "fn main() {}\n");
        }
    }
    r.write("tools/alforge/maquina/maquina.toml", &recipe_with("cpus = 4", "cpus = 4"));
    r.commit("two executables named alike");
    let (got, left) = trial_cut(r.dir.path());
    match got {
        Err(CutError::Refused(e)) => assert_eq!(
            e,
            "`ferramenta` is an executable of veredas-a and veredas-b: a bundle holds one executable a name\n\
             `outra` is an executable of veredas-b and veredas-c: a bundle holds one executable a name"
        ),
        other => panic!("not refused: {:?}", other.map(|c| c.manifest)),
    }
    assert!(!left, "refused before anything ran or was built");
}

#[test]
fn a_trials_manifest_goes_beside_its_bundle() {
    // `alforge cut <release> --trial` with no `--out`: where its manifest goes is where the cut
    // looks for one already there, the release's own work folder (and where `alforge maquina`
    // looks for it).
    let (r, _) = repo_for_cut("[workspace]\nmembers = [\"crates/veredas-core\"]\n", Some(&recipe_with("cpus = 4", "cpus = 4")));
    let beside = r.dir.path().join("target/alforge/9.9.9/9.9.9.toml");
    std::fs::create_dir_all(beside.parent().unwrap()).unwrap();
    std::fs::write(&beside, "").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_alforge")).args(["cut", "9.9.9", "--trial"]).current_dir(r.dir.path()).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(String::from_utf8_lossy(&out.stderr), format!("{} exists: release 9.9.9 is cut already\n", beside.display()));
}

#[test]
fn a_release_already_cut_where_the_cut_writes_takes_part_in_its_check() {
    // Release 2.0.0, cut into a folder of its own (`--out`) and not committed, pins veredas-core
    // 2.0.0 at its commit; HEAD changes core's code without its version. The cut runs with the
    // stand-ins, so a cut that let this through would stop at once, its suite "not building".
    let r = Repo { dir: tempfile::tempdir().unwrap() };
    r.git(&["init", "-q", "-b", "main"]);
    r.write(".gitignore", "/target/\n");
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-core\"]\n");
    r.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n");
    r.write("crates/veredas-core/src/lib.rs", "\n");
    r.write("tools/alforge/maquina/maquina.toml", &recipe_with("cpus = 4", "cpus = 4"));
    let c1 = r.commit("core 2.0.0");
    let out = tempfile::tempdir().unwrap();
    let components = vec![("veredas-core".to_string(), "2.0.0".to_string(), vec![])];
    let first = semver::Version::parse("2.0.0").unwrap();
    std::fs::write(out.path().join("2.0.0.toml"), cut::manifest_text(&first, &c1, "x86_64-unknown-linux-gnu", "rustc 1", &components, cut::SUITE)).unwrap();
    r.write("crates/veredas-core/src/lib.rs", "pub fn changed() {}\n");
    r.commit("core changed, its version not bumped");
    let cache = tempfile::tempdir().unwrap();
    let (got, log) = cut_with_suite(&r, cache.path(), 1, "exit 1", &["--out", out.path().to_str().unwrap()]);
    assert_eq!(got.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&got.stderr),
        "release 2.0.1 would not check:\nveredas-core 2.0.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs (crates/veredas-core/): a version names everything its build reads\n"
    );
    assert_eq!(log, Vec::<String>::new(), "refused before the suite");
    assert!(!r.dir.path().join("target/alforge/2.0.1").exists() && !out.path().join("2.0.1.toml").exists());
}

/// The name of the test below, which runs its own binary again for it.
const PACK_UNDER_THE_SHELL: &str = "a_bundle_packs_to_the_same_bytes_whatever_the_shells_tar_and_gzip_variables_say";

#[test]
fn a_bundle_packs_to_the_same_bytes_whatever_the_shells_tar_and_gzip_variables_say() {
    // The child: this test run again with the shell's `TAR_OPTIONS`, `GZIP` and `GZIP_OPT` set; it
    // packs the folder it is given and leaves.
    if let Some(dir) = std::env::var_os("ALFORGE_PACK_UNDER_THE_SHELL") {
        let dir = PathBuf::from(dir);
        bundle::pack(&dir, "veredas-z", "1795300000", &dir.join("child.tar.gz")).unwrap();
        return;
    }
    let work = tempfile::tempdir().unwrap();
    let dir = work.path().join("veredas-z");
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    std::fs::write(dir.join("bin/tool"), "#!/bin/sh\n").unwrap();
    std::fs::write(dir.join("README.md"), "z\n".repeat(4096)).unwrap();
    let parent = work.path().join("parent.tar.gz");
    bundle::pack(work.path(), "veredas-z", "1795300000", &parent).unwrap();
    let shell = [("TAR_OPTIONS", "--format=posix"), ("GZIP", "-1"), ("GZIP_OPT", "-1")];
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", PACK_UNDER_THE_SHELL])
        .env("ALFORGE_PACK_UNDER_THE_SHELL", work.path())
        .envs(shell)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let child = work.path().join("child.tar.gz");
    assert_eq!(std::fs::read(&child).unwrap(), std::fs::read(&parent).unwrap(), "the shell's variables reached the packing");
    // Where they do reach tar and gzip, the same files pack to other bytes.
    let reached = work.path().join("reached.tar.gz");
    let status = Command::new("tar")
        .args(["--sort=name", "--owner=0", "--group=0", "--numeric-owner", "--mode=a+rX,u+w,go-w,ug-s", "--mtime=@1795300000", "--use-compress-program=gzip -n", "-cf"])
        .arg(&reached)
        .arg("-C")
        .arg(work.path())
        .arg("veredas-z")
        .envs(shell)
        .status()
        .unwrap();
    assert!(status.success());
    assert_ne!(std::fs::read(&reached).unwrap(), std::fs::read(&parent).unwrap());
}

#[test]
fn a_dep_info_is_read_as_make_reads_it_and_held_to_what_a_version_names() {
    let inputs = alforge::inputs::Inputs(
        [("crates/veredas-portal/", "1"), ("crates/veredas-core/", "2"), ("docs/shared.rs", "3"), ("Cargo.toml", "4")].into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
    );
    // The packages the build compiles: their build output and vendored sources it may read, a
    // locked one's vendored folder at the version the build compiles.
    let packages = alforge::inputs::Packages {
        names: ["veredas-portal", "veredas-core", "x", "y", "serde"].iter().map(|s| s.to_string()).collect(),
        vendored: ["serde-1.0.200".to_string()].into_iter().collect(),
    };
    // Cargo's own form: the rule's target, then what it read; a space in a name escaped, a `$`
    // doubled, a line continued; a rule with no prerequisites; the build's own output and the
    // vendored sources left out.
    let info = "/build/src/target/release/veredas-portal: /build/src/crates/veredas-portal/src/main.rs /build/src/crates/veredas-core/src/lib.rs \\\n \
                /build/src/docs/a\\ b.rs /build/src/docs/shared.rs /build/src/docs/cost$$.txt /build/src/target/release/build/x-0123456789abcdef/out/gen.rs \
                /build/vendor/serde-1.0.200/src/lib.rs /etc/fora.conf /build/src/crates/veredas-portalx/src/lib.rs \
                /build/src/crates/veredas-portal/src/../../../docs/unix.rs /build/src/crates/veredas-core/../../docs/shared.rs \
                /build/src/crates/../../etc/climbed.rs /build/src/crates/veredas-portal/../../target/release/build/y-fedcba9876543210/out/z.rs \
                /build/src/target/release/build/x-0123456789abcdef/h/out/../../../../../../docs/fora.rs /build/vendor/../src/docs/fora2.rs /build/vendor/serde-1/../../src/docs/fora3.rs\n\n\
                /build/src/crates/veredas-portal/src/main.rs:\n";
    // A path that climbs back (as rustc writes a `#[path]` module's) is judged where it lands: in a
    // named file, in another folder, out of the tree, in the build's own output.
    assert_eq!(
        alforge::inputs::read_outside(info, builder::SRC, builder::VENDOR, &inputs, &packages),
        ["/build/src/crates/../../etc/climbed.rs", "/etc/fora.conf", "crates/veredas-portalx/src/lib.rs", "docs/a b.rs", "docs/cost$$.txt", "docs/fora.rs", "docs/fora2.rs", "docs/fora3.rs", "docs/unix.rs"],
        "a path is judged where it lands, out of the build's output and the vendored sources too",
    );
    assert_eq!((builder::SRC, builder::VENDOR), ("/build/src", "/build/vendor"));
    // As cargo 1.100 writes them: only a space escaped (`$` raw), so a name ending in `\` before
    // the space between two paths reads as one word holding ` /`, refused as it stands rather
    // than taken for a file of core's folder; a relative path refused; `/..` resolved as `/`,
    // climbing above the root onto a named file passing and elsewhere refused.
    let cargo_wrote = "/build/src/target/release/x: /build/src/crates/veredas-core/src/zz\\ /build/src/docs/fora.rs docs/r.rs /build/src/../../../etc/x /../../build/src/crates/veredas-core/src/lib.rs build/src/crates/veredas-core/src/lib.rs\n";
    assert_eq!(
        alforge::inputs::read_outside(cargo_wrote, builder::SRC, builder::VENDOR, &inputs, &packages),
        ["/build/src/../../../etc/x", "/build/src/crates/veredas-core/src/zz /build/src/docs/fora.rs", "build/src/crates/veredas-core/src/lib.rs", "docs/r.rs"],
        "a relative path refused even where it would land on a named folder read from the root"
    );
    // The shared output folder and vendored sources: another component's executable, another
    // package's build script output (as cargo 1.100 lays it out, `build/<package>/<hash>/`, and as
    // cargo did before, `build/<package>-<hash>/`), a crate the build does not pin and another
    // version of one it pins, each refused; its own packages' passing.
    let shared = "/build/src/target/release/x: /build/src/target/release/veredas-a /build/src/target/release/build/veredas-a-7777777777777777/out/a.rs /build/vendor/other-1.0.0/src/lib.rs \
                  /build/src/target/release/build/x-0123456789abcdef/out/ok.rs /build/vendor/serde-1.0.200/src/lib.rs /build/vendor/serde-1.0.199/src/lib.rs \
                  /build/src/target/release/build/x/0123456789abcdef/out/ok.rs /build/src/target/release/build/veredas-a/7777777777777777/out/b.rs \
                  /build/src/target/release/build/x/notahash/out/c.rs /build/src/target/release/build/xy/0123456789abcdef/out/d.rs /build/src/target/release/build/x\n";
    assert_eq!(
        alforge::inputs::read_outside(shared, builder::SRC, builder::VENDOR, &inputs, &packages),
        [
            "/build/vendor/other-1.0.0/src/lib.rs",
            "/build/vendor/serde-1.0.199/src/lib.rs",
            "target/release/build/veredas-a-7777777777777777/out/a.rs",
            "target/release/build/veredas-a/7777777777777777/out/b.rs",
            "target/release/build/x",
            "target/release/build/x/notahash/out/c.rs",
            "target/release/build/xy/0123456789abcdef/out/d.rs",
            "target/release/veredas-a",
        ]
    );
    // The vendored sources' stanza, written beside the tree (never over a configuration it holds),
    // names its folder from there.
    assert_eq!(
        builder::vendor_config("[source.crates-io]\nreplace-with = \"vendored-sources\"\n\n[source.vendored-sources]\ndirectory = \"../vendor\"\n"),
        "[source.crates-io]\nreplace-with = \"vendored-sources\"\n\n[source.vendored-sources]\ndirectory = \"vendor\"\n"
    );
    assert_eq!(alforge::inputs::read_outside("/build/src/target/release/x: /build/src/crates/veredas-core/src/lib.rs\n", builder::SRC, builder::VENDOR, &inputs, &packages), Vec::<String>::new());
    // The vendoring lays one folder a crate at its version, the folder the judgement matches.
    assert_eq!(builder::VENDOR_ARGS, ["vendor", "--locked", "--versioned-dirs", "../vendor"]);
}

#[test]
fn a_cached_builder_disk_follows_its_base_where_the_cache_now_holds_it() {
    // A base and the builder's overlay on it, then the cache moved (as the member's rename moved
    // it): the overlay names the old place until it is reused.
    let d = tempfile::tempdir().unwrap();
    let old = d.path().join("entrega");
    std::fs::create_dir_all(&old).unwrap();
    let base = old.join("base.qcow2");
    let disk = old.join("builder.qcow2");
    vm::run("qemu-img", &["create", "-q", "-f", "qcow2", &base.display().to_string(), "64M"], None).unwrap();
    vm::overlay(&base, &disk, 1).unwrap();
    let moved = d.path().join("alforge");
    std::fs::rename(&old, &moved).unwrap();
    let backing = |p: &Path| -> String {
        let info: serde_json::Value = serde_json::from_str(&vm::run("qemu-img", &["info", "--output=json", &p.display().to_string()], None).unwrap()).unwrap();
        info["backing-filename"].as_str().unwrap_or_default().to_string()
    };
    let disk = moved.join("builder.qcow2");
    assert_eq!(backing(&disk), base.display().to_string());
    builder::reuse(&disk, &moved.join("base.qcow2")).unwrap();
    assert_eq!(backing(&disk), moved.join("base.qcow2").display().to_string());
    vm::run("qemu-img", &["check", "-q", &disk.display().to_string()], None).unwrap();
    // Reused again where it already names its base: nothing to rewrite.
    let before = std::fs::read(&disk).unwrap();
    builder::reuse(&disk, &moved.join("base.qcow2")).unwrap();
    assert_eq!(std::fs::read(&disk).unwrap(), before);
}

#[test]
fn a_real_cut_refuses_unread_inputs_and_a_shared_executable_before_its_suite_runs() {
    // Through the real `alforge cut` with the stand-ins: a component whose inputs do not read
    // (a crate and no lock file), and two components building one executable's name: refused
    // with the suite never started.
    for (what, files, want) in [
        (
            "unread inputs",
            vec![("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nserde = \"1\"\n")],
            "veredas-core's build inputs do not read: veredas-core depends on `serde` and the commit holds no Cargo.lock to pin it\n",
        ),
        (
            "a shared executable",
            vec![
                ("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-core\", \"crates/veredas-b\"]\n"),
                ("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[[bin]]\nname = \"ferramenta\"\npath = \"src/f.rs\"\n"),
                ("crates/veredas-core/src/f.rs", "fn main() {}\n"),
                ("crates/veredas-b/Cargo.toml", "[package]\nname = \"veredas-b\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[[bin]]\nname = \"ferramenta\"\npath = \"src/f.rs\"\n"),
                ("crates/veredas-b/src/f.rs", "fn main() {}\n"),
            ],
            "`ferramenta` is an executable of veredas-b and veredas-core: a bundle holds one executable a name\n",
        ),
    ] {
        let (r, _) = repo_for_cut("[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-core\"]\n", Some(&recipe_with("cpus = 4", "cpus = 4")));
        for (f, t) in &files {
            r.write(f, t);
        }
        r.commit(what);
        let cache = tempfile::tempdir().unwrap();
        let (got, log) = cut_with_suite(&r, cache.path(), 1, "exit 1", &[]);
        assert_eq!(got.status.code(), Some(2), "{what}");
        assert_eq!(String::from_utf8_lossy(&got.stderr), want, "{what}");
        assert_eq!(log, Vec::<String>::new(), "{what}: refused before the suite");
    }
}

#[test]
fn a_proc_macro_component_has_its_library_built_for_its_dep_info() {
    let (r, _) = repo_for_cut("[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-core\", \"crates/veredas-macro\"]\n", Some(&recipe_with("cpus = 4", "cpus = 4")));
    r.write("crates/veredas-macro/Cargo.toml", "[package]\nname = \"veredas-macro\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[lib]\nproc-macro = true\n");
    r.write("crates/veredas-macro/src/lib.rs", "\n");
    let c = r.commit("a proc-macro component");
    let held = alforge::manifest::components_at(r.dir.path(), &c, &mut Vec::new()).unwrap();
    assert_eq!(held["veredas-macro"].lib.as_deref(), Some("veredas_macro"));
    let b = builder::Build { package: "veredas-macro".into(), version: "2.0.0".into(), dir: "crates/veredas-macro".into(), bins: vec![], lib: held["veredas-macro"].lib.clone(), features: vec![] };
    let s = builder::script(&recipe(), &[b]);
    assert!(s.lines().any(|l| l == format!("{} /build/out/trace/veredas-macro.trace cargo build --release --locked --offline --jobs 4 -p veredas-macro@2.0.0 --lib", alforge::trace::STRACE)), "{s}");
    assert!(s.lines().any(|l| l == "cp target/release/libveredas_macro.d /build/out/deps/"), "{s}");
}

#[test]
fn round_fifteen_shared_names_with_required_features_crate_types_and_a_tracked_output_folder() {
    let message = |got: Result<cut::Cut, CutError>| match got {
        Err(e) => e.to_string(),
        Ok(c) => panic!("cut: {:?}", c.manifest),
    };
    // Two components each naming `ferramenta`, with required features their defaults turn on.
    let (r, _) = repo_for_cut("[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-a\", \"crates/veredas-b\"]\n", Some(&recipe_with("cpus = 4", "cpus = 4")));
    for c in ["veredas-a", "veredas-b"] {
        r.write(
            &format!("crates/{c}/Cargo.toml"),
            &format!("[package]\nname = \"{c}\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[features]\ndefault = [\"f\"]\nf = []\n\n[[bin]]\nname = \"ferramenta\"\npath = \"src/f.rs\"\nrequired-features = [\"f\"]\n"),
        );
        r.write(&format!("crates/{c}/src/f.rs"), "fn main() {}\n");
    }
    r.commit("one name, required features");
    let (got, left) = trial_cut(r.dir.path());
    assert_eq!(message(got), "`ferramenta` is an executable of veredas-a and veredas-b: a bundle holds one executable a name");
    assert!(!left);
    // A commit tracking a file under target/, where the build's output goes: refused.
    let (r, c) = repo_for_cut("[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-core\"]\n", Some(&recipe_with("cpus = 4", "cpus = 4")));
    let _ = c;
    r.write("target/tracked.txt", "a file of the tree\n");
    r.git(&["add", "-f", "target/tracked.txt"]);
    let c = r.commit("a tracked file under target/");
    let (got, left) = trial_cut(r.dir.path());
    assert_eq!(message(got), format!("commit {c} tracks target/ (tracked.txt): the build's own output folder holds no file of the tree"));
    assert!(!left);
    // A component that ships no executable has a library the cut builds, whatever its crate type.
    let (r, _) = repo_for_cut("[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n", Some(&recipe_with("cpus = 4", "cpus = 4")));
    for (name, lib) in [("veredas-rl", "crate-type = [\"rlib\"]"), ("veredas-dy", "crate-type = [\"dylib\"]"), ("veredas-st", "crate-type = [\"staticlib\"]"), ("veredas-cd", "crate-type = [\"cdylib\"]"), ("veredas-pm", "proc-macro = true")] {
        r.write(&format!("crates/{name}/Cargo.toml"), &format!("[package]\nname = \"{name}\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[lib]\n{lib}\n"));
        r.write(&format!("crates/{name}/src/lib.rs"), "\n");
    }
    let c = r.commit("every crate type");
    let held = alforge::manifest::components_at(r.dir.path(), &c, &mut Vec::new()).unwrap();
    for name in ["veredas-rl", "veredas-dy", "veredas-st", "veredas-cd", "veredas-pm"] {
        assert_eq!(held[name].lib.as_deref(), Some(name.replace('-', "_").as_str()), "{name}");
    }
}

#[test]
fn round_sixteen_a_control_character_in_a_name_and_the_builders_input_beside_the_trees_config() {
    // A name holding a newline, which would cut cargo's reading of rustc's dep-info short.
    let (r, _) = repo_for_cut("[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-core\"]\n", Some(&recipe_with("cpus = 4", "cpus = 4")));
    r.write("crates/veredas-core/src/a\nb.txt", "x\n");
    let c = r.commit("a newline in a name");
    let mut refusals = Vec::new();
    alforge::manifest::components_at(r.dir.path(), &c, &mut refusals).unwrap();
    assert_eq!(refusals, [format!("commit {c}: the path \"crates/veredas-core/src/a\\nb.txt\" holds a control character: a release's tree names its files without one")]);
    // The builder's input: the tree as git holds it, a configuration it tracks left byte for byte,
    // the vendored sources' stanza beside it.
    let (r, _) = repo_for_cut("[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-core\"]\n", Some(&recipe_with("cpus = 4", "cpus = 4")));
    let tracked = "[build]\nrustflags = [\"-Cdebuginfo=0\"]\n";
    r.write(".cargo/config.toml", tracked);
    r.write("Cargo.lock", "version = 4\n\n[[package]]\nname = \"veredas-core\"\nversion = \"2.0.0\"\n");
    let c = r.commit("a tracked configuration");
    let input = tempfile::tempdir().unwrap();
    builder::prepare(r.dir.path(), &c, &input.path().join("in")).unwrap();
    assert_eq!(std::fs::read_to_string(input.path().join("in/src/.cargo/config.toml")).unwrap(), tracked);
    let stanza = std::fs::read_to_string(input.path().join("in/.cargo/config.toml")).unwrap();
    assert!(!stanza.contains("../vendor"), "{stanza}");
}

#[test]
fn every_bin_ships_and_the_manifest_is_checked_again_as_built() {
    let (r, _) = repo_for_cut("[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-core\"]\n", Some(&recipe_with("cpus = 4", "cpus = 4")));
    r.write(
        "crates/veredas-core/Cargo.toml",
        "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[features]\nf = []\ng = []\n\n[[bin]]\nname = \"um\"\npath = \"src/a.rs\"\nrequired-features = [\"f\"]\n\n[[bin]]\nname = \"dois\"\npath = \"src/b.rs\"\nrequired-features = [\"f\", \"g\"]\n",
    );
    r.write("crates/veredas-core/src/a.rs", "fn main() {}\n");
    r.write("crates/veredas-core/src/b.rs", "fn main() {}\n");
    let c = r.commit("two bins with required features");
    let held = alforge::manifest::components_at(r.dir.path(), &c, &mut Vec::new()).unwrap();
    // Both ship, their build turning on the union of what they require (docs/questions.md Q443).
    assert_eq!(held["veredas-core"].bins.iter().collect::<Vec<_>>(), ["dois", "um"]);
    assert_eq!(held["veredas-core"].features.iter().collect::<Vec<_>>(), ["f", "g"]);
    let release = semver::Version::parse("9.9.9").unwrap();
    let text = cut::manifest_text(&release, &c, "x86_64-unknown-linux-gnu", "rustc 1.100.0", &[("veredas-core".into(), "2.0.0".into(), vec!["dois".into(), "um".into()])], cut::NOT_RUN);
    let m = cut::as_built(r.dir.path(), &release, &text).unwrap();
    assert_eq!(m.components[0].bins, ["dois", "um"]);
    // The manifest checked against the repository again as built: HEAD having left the commit's
    // history while the build ran, it is refused, nothing written.
    r.git(&["checkout", "-q", "--orphan", "elsewhere"]);
    r.commit("another history");
    match cut::as_built(r.dir.path(), &release, &text) {
        Err(e) => assert_eq!(
            e.to_string(),
            format!("release 9.9.9 would not check as built:\ncommit {c} is not an ancestor of HEAD: a release is cut from the history it is committed in")
        ),
        Ok(m) => panic!("checked as built: {m:?}"),
    }
}

#[test]
fn round_seventeen_two_builds_writing_one_dep_info_are_refused_before_the_build() {
    let message = |got: Result<cut::Cut, CutError>| match got {
        Err(e) => e.to_string(),
        Ok(c) => panic!("cut: {:?}", c.manifest),
    };
    // Two components shipping no executable, both naming their library `shared`; a third with a
    // bin `libtres` beside a fourth's library `tres`: each pair writes one dep-info file.
    let (r, _) = repo_for_cut(
        "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-a\", \"crates/veredas-b\", \"crates/veredas-c\", \"crates/veredas-d\"]\n",
        Some(&recipe_with("cpus = 4", "cpus = 4")),
    );
    for (c, extra) in [
        ("veredas-a", "\n[lib]\nname = \"shared\"\n"),
        ("veredas-b", "\n[lib]\nname = \"shared\"\n"),
        ("veredas-c", "\n[[bin]]\nname = \"libtres\"\npath = \"src/main.rs\"\n"),
        ("veredas-d", "\n[lib]\nname = \"tres\"\n"),
    ] {
        r.write(&format!("crates/{c}/Cargo.toml"), &format!("[package]\nname = \"{c}\"\nversion = \"2.0.0\"\nedition = \"2024\"\n{extra}"));
        r.write(&format!("crates/{c}/src/lib.rs"), "\n");
        r.write(&format!("crates/{c}/src/main.rs"), "fn main() {}\n");
    }
    r.commit("one dep-info file twice");
    let (got, left) = trial_cut(r.dir.path());
    assert_eq!(
        message(got),
        "`target/release/libshared.d` is the dep-info of veredas-a's library `shared` and veredas-b's library `shared`: each build's reads are judged by a dep-info of its own\n\
         `target/release/libtres.d` is the dep-info of veredas-c's executable `libtres` and veredas-d's library `tres`: each build's reads are judged by a dep-info of its own"
    );
    assert!(!left, "nothing built");
}

#[test]
fn round_seventeen_a_build_scripts_output_is_its_own_as_cargo_writes_it() {
    use std::process::Command;
    // A throwaway workspace built by the cargo the suite runs with: a build script writes
    // `$OUT_DIR/gen.rs`, which the library includes. The dep-info cargo writes names it where the
    // build's own output lies, and it passes as the component's own; held to another package's
    // build, it is refused.
    let scratch = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let ws = scratch.path().join("ws");
    std::fs::create_dir_all(ws.join("crates/veredas-a/src")).unwrap();
    std::fs::write(ws.join("Cargo.toml"), "[workspace]\nmembers = [\"crates/veredas-a\"]\nresolver = \"3\"\n").unwrap();
    std::fs::write(ws.join("crates/veredas-a/Cargo.toml"), "[package]\nname = \"veredas-a\"\nversion = \"2.0.0\"\nedition = \"2024\"\n").unwrap();
    std::fs::write(
        ws.join("crates/veredas-a/build.rs"),
        "fn main() {\n    let out = std::env::var(\"OUT_DIR\").unwrap();\n    std::fs::write(format!(\"{out}/gen.rs\"), \"pub fn g() {}\\n\").unwrap();\n}\n",
    )
    .unwrap();
    std::fs::write(ws.join("crates/veredas-a/src/lib.rs"), "include!(concat!(env!(\"OUT_DIR\"), \"/gen.rs\"));\n").unwrap();
    let built = Command::new("cargo")
        .args(["build", "--release", "--offline", "-p", "veredas-a", "--lib", "--target-dir"])
        .arg(ws.join("target"))
        .current_dir(&ws)
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_BUILD_TARGET_DIR")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .output()
        .unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let info = std::fs::read_to_string(ws.join("target/release/libveredas_a.d")).unwrap();
    let src = ws.display().to_string();
    let out = alforge::inputs::read_outside(&info, &src, &scratch.path().join("vendor").display().to_string(), &alforge::inputs::Inputs::default(), &alforge::inputs::Packages::default());
    // What the build read beyond the component's folder, judged with nothing named: its sources
    // and the build script's output, in cargo's own layout.
    assert_eq!(out.len(), 3, "{out:?}");
    assert_eq!(&out[..2], ["crates/veredas-a/build.rs", "crates/veredas-a/src/lib.rs"]);
    let generated = out[2].clone();
    let parts: Vec<&str> = generated.split('/').collect();
    assert!(
        parts.len() == 7 && parts[..4] == ["target", "release", "build", "veredas-a"] && parts[4].len() == 16 && parts[5..] == ["out", "gen.rs"]
            || parts.len() == 6 && parts[..3] == ["target", "release", "build"] && parts[3].starts_with("veredas-a-") && parts[4..] == ["out", "gen.rs"],
        "cargo's layout of a build script's output: {generated}"
    );
    // Held to the component's folder and its own package: nothing read beyond.
    let inputs = alforge::inputs::Inputs([("crates/veredas-a/".to_string(), "1".to_string())].into_iter().collect());
    let own = alforge::inputs::Packages { names: ["veredas-a".to_string()].into_iter().collect(), vendored: Default::default() };
    assert_eq!(alforge::inputs::read_outside(&info, &src, &scratch.path().join("vendor").display().to_string(), &inputs, &own), Vec::<String>::new());
    // Held to another package's build: its output is not this one's.
    let other = alforge::inputs::Packages { names: ["veredas-b".to_string()].into_iter().collect(), vendored: Default::default() };
    assert_eq!(alforge::inputs::read_outside(&info, &src, &scratch.path().join("vendor").display().to_string(), &inputs, &other), [generated]);
}


#[test]
fn round_eighteen_names_cargos_dep_info_misreads_are_refused_and_its_words_read_as_cargo_writes_them() {
    // A tree's name ending in `\` (it joins the path rustc writes after it, a relative one too),
    // one holding a whitespace other than a space (cargo splits a word at U+00A0), and one named as
    // a build input names a lock file's entry: each commit refused by that path.
    for (name, why) in [
        ("crates/veredas-core/src/a\\", "holds a backslash or a whitespace other than a space, or ends in a space: cargo's dep-info would misread it, and a release's tree names its files without one"),
        ("crates/veredas-core/src/z\u{a0}/x.rs", "holds a backslash or a whitespace other than a space, or ends in a space: cargo's dep-info would misread it, and a release's tree names its files without one"),
        ("Cargo.lock: foo 1.0.0", "is named as a build input names a lock file's entry"),
        // A name ending in a space joins the next path too (rustc writes `data\  next`); a
        // backslash inside a name, and every whitespace of Unicode's but the space, each refused.
        ("crates/veredas-core/src/data ", "holds a backslash or a whitespace other than a space, or ends in a space: cargo's dep-info would misread it, and a release's tree names its files without one"),
        ("crates/veredas-core/src/a\\b.rs", "holds a backslash or a whitespace other than a space, or ends in a space: cargo's dep-info would misread it, and a release's tree names its files without one"),
        // A folder's name ending in a space, as a file's does.
        ("crates/veredas-core/src/data /x.rs", "holds a backslash or a whitespace other than a space, or ends in a space: cargo's dep-info would misread it, and a release's tree names its files without one"),
    ] {
        let (r, _) = repo_for_cut("[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-core\"]\n", None);
        r.write(name, "\n");
        let c = r.commit("an odd name");
        let mut refusals = Vec::new();
        alforge::manifest::components_at(r.dir.path(), &c, &mut refusals).unwrap();
        assert_eq!(refusals, [format!("commit {c}: the path {name:?} {why}")], "{name:?}");
    }
    let unicode_spaces: Vec<char> = ['\u{85}', '\u{a0}', '\u{1680}', '\u{2028}', '\u{2029}', '\u{202f}', '\u{205f}', '\u{3000}'].into_iter().chain('\u{2000}'..='\u{200a}').collect();
    assert!(unicode_spaces.iter().all(|c| c.is_whitespace()));
    for c in &unicode_spaces {
        let (r, _) = repo_for_cut("[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-core\"]\n", None);
        let name = format!("crates/veredas-core/src/x{c}y.rs");
        r.write(&name, "\n");
        let commit = r.commit("a Unicode whitespace");
        let mut refusals = Vec::new();
        alforge::manifest::components_at(r.dir.path(), &commit, &mut refusals).unwrap();
        assert_eq!(refusals.len(), 1, "{c:?}: {refusals:?}");
        // U+0085 is a control character too, refused as one.
        assert!(refusals[0].contains("or ends in a space: cargo's dep-info would misread it") || (*c == '\u{85}' && refusals[0].contains("holds a control character")), "{c:?}: {refusals:?}");
    }
    // Every C1 control at the export too, a control character each.
    for c in '\u{80}'..='\u{9f}' {
        let (r, _) = repo_for_cut("[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-core\"]\n", None);
        let name = format!("crates/veredas-core/src/x{c}y.rs");
        r.write(&name, "\n");
        let commit = r.commit("a C1 control");
        let mut refusals = Vec::new();
        alforge::manifest::components_at(r.dir.path(), &commit, &mut refusals).unwrap();
        assert_eq!(refusals, [format!("commit {commit}: the path {name:?} holds a control character: a release's tree names its files without one")], "{c:?}");
    }
    let inputs = alforge::inputs::Inputs(
        [("crates/veredas-core/", "1"), ("Cargo.lock: foo 1.0.0", "2"), ("Cargo.toml", "3")].into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
    );
    let packages = alforge::inputs::Packages { names: ["veredas-core".to_string(), "x".to_string()].into_iter().collect(), vendored: Default::default() };
    let judged = |info: &str| alforge::inputs::read_outside(info, builder::SRC, builder::VENDOR, &inputs, &packages);
    // Words apart by a space alone, as cargo writes them: a U+00A0 inside one is the name's own.
    assert_eq!(judged("/build/src/target/release/x: /build/src/docs/a\u{a0}b.rs\n"), ["docs/a\u{a0}b.rs"]);
    // A file of the tree named like a lock entry is no lock entry; a folder given by its own path
    // (`rerun-if-changed=.`, as cargo writes it) is that folder; a folder above it is not.
    assert_eq!(judged("/build/src/target/release/x: /build/src/Cargo.lock:\\ foo\\ 1.0.0\n"), ["Cargo.lock: foo 1.0.0"]);
    assert_eq!(judged("/build/src/target/release/x: /build/src/crates/veredas-core/. /build/src/crates/veredas-core\n"), Vec::<String>::new());
    assert_eq!(judged("/build/src/target/release/x: /build/src/crates\n"), ["crates"]);
    // The earlier layout's folder is the package's only with a hash of its own after the name
    // (`foo` never owns `foo-bar-<hash>`).
    assert_eq!(
        judged("/build/src/target/release/x: /build/src/target/release/build/x-y-0123456789abcdef/out/a.rs /build/src/target/release/build/x-0123456789abcdef/out/b.rs\n"),
        ["target/release/build/x-y-0123456789abcdef/out/a.rs"]
    );
    // The earlier layout's hash sixteen digits long: `x-abc` is no folder of `x`'s, whose
    // characters are hexadecimal but too few.
    assert_eq!(judged("/build/src/target/release/x: /build/src/target/release/build/x-abc/0123456789abcdef/out/e.rs\n"), ["target/release/build/x-abc/0123456789abcdef/out/e.rs"]);
    // A hash of sixteen hexadecimal digits, as cargo writes it, in either layout.
    assert_eq!(
        judged("/build/src/target/release/x: /build/src/target/release/build/x/0123456789abcdeg/out/c.rs /build/src/target/release/build/x-0123456789abcdeg/out/d.rs\n"),
        ["target/release/build/x-0123456789abcdeg/out/d.rs", "target/release/build/x/0123456789abcdeg/out/c.rs"]
    );
}

#[test]
fn round_twenty_one_what_rustc_does_not_read_is_in_no_dep_info() {
    use std::process::Command;
    // A throwaway workspace built by the suite's cargo. A build script reads one file it declares
    // and one it does not, generating code from both; a proc-macro by path reads a file while it
    // expands. The dep-info cargo writes names the declared one, which the cut judges (here refused,
    // outside the version), and neither of the others: the limit C-291 states (docs/questions.md
    // Q448).
    let scratch = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let ws = scratch.path().join("ws");
    let w = |rel: &str, text: &str| {
        let p = ws.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    w("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n");
    w("docs/declarado.txt", "um\n");
    w("docs/tabela.txt", "9\n");
    w("docs/objetos.txt", "bomba\n");
    w("crates/veredas-a/Cargo.toml", "[package]\nname = \"veredas-a\"\nversion = \"2.0.0\"\nedition = \"2024\"\n");
    w(
        "crates/veredas-a/build.rs",
        "fn main() {\n    println!(\"cargo::rerun-if-changed=build.rs\");\n    println!(\"cargo::rerun-if-changed=../../docs/declarado.txt\");\n    \
         let a = std::fs::read_to_string(\"../../docs/declarado.txt\").unwrap();\n    let b = std::fs::read_to_string(\"../../docs/tabela.txt\").unwrap();\n    \
         let out = std::env::var(\"OUT_DIR\").unwrap();\n    std::fs::write(format!(\"{out}/tabela.rs\"), format!(\"pub const T: &str = {:?};\\n\", format!(\"{} {}\", a.trim(), b.trim()))).unwrap();\n}\n",
    );
    w("crates/veredas-a/src/main.rs", "include!(concat!(env!(\"OUT_DIR\"), \"/tabela.rs\"));\nfn main() { println!(\"{T}\"); }\n");
    w("crates/veredas-m/Cargo.toml", "[package]\nname = \"veredas-m\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[lib]\nproc-macro = true\n");
    w(
        "crates/veredas-m/src/lib.rs",
        "use proc_macro::TokenStream;\n#[proc_macro]\npub fn objetos(_: TokenStream) -> TokenStream {\n    \
         let t = std::fs::read_to_string(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../../docs/objetos.txt\")).unwrap();\n    format!(\"{:?}\", t.trim()).parse().unwrap()\n}\n",
    );
    w("crates/veredas-b/Cargo.toml", "[package]\nname = \"veredas-b\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nveredas-m = { path = \"../veredas-m\" }\n");
    w("crates/veredas-b/src/main.rs", "fn main() { println!(\"{}\", veredas_m::objetos!()); }\n");
    for p in ["veredas-a", "veredas-b"] {
        let built = Command::new("cargo")
            .args(["build", "--release", "--offline", "-p", p, "--bins", "--target-dir"])
            .arg(ws.join("target"))
            .current_dir(&ws)
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("CARGO_BUILD_TARGET_DIR")
            .env_remove("RUSTFLAGS")
            .env_remove("CARGO_ENCODED_RUSTFLAGS")
            .output()
            .unwrap();
        assert!(built.status.success(), "{p}: {}", String::from_utf8_lossy(&built.stderr));
    }
    let ran = |p: &str| String::from_utf8(Command::new(ws.join("target/release").join(p)).output().unwrap().stdout).unwrap();
    assert_eq!((ran("veredas-a"), ran("veredas-b")), ("um 9\n".to_string(), "bomba\n".to_string()), "each executable holds what was read");
    let src = ws.display().to_string();
    let vendor = scratch.path().join("vendor").display().to_string();
    let info = |p: &str| std::fs::read_to_string(ws.join("target/release").join(format!("{p}.d"))).unwrap();
    let (a, b) = (info("veredas-a"), info("veredas-b"));
    // The declared file is named, and judged: outside the component's version, refused.
    let inputs = alforge::inputs::Inputs(
        [("crates/veredas-a/", "1"), ("crates/veredas-b/", "2"), ("crates/veredas-m/", "3"), ("Cargo.toml", "4")].into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
    );
    let own = |n: &[&str]| alforge::inputs::Packages { names: n.iter().map(|s| s.to_string()).collect(), vendored: Default::default() };
    assert_eq!(alforge::inputs::read_outside(&a, &src, &vendor, &inputs, &own(&["veredas-a"])), ["docs/declarado.txt"]);
    // What the build script read undeclared and what the proc-macro read are in no dep-info.
    assert!(!a.contains("tabela.txt") && !b.contains("objetos.txt"), "{a}\n{b}");
    assert_eq!(alforge::inputs::read_outside(&b, &src, &vendor, &inputs, &own(&["veredas-b", "veredas-m"])), Vec::<String>::new());
}

/// Each component's own tests built alone (docs/questions.md Q444): portal's test holds only when
/// another member turns a feature of core's on, as the whole suite's build does, and fails built
/// alone, as portal ships; the real cargo, nextest, `flock` and the commit's gate run it.
#[test]
fn a_components_tests_are_run_built_alone_and_a_feature_only_another_member_turns_on_is_missed() {
    let r = Repo { dir: tempfile::tempdir().unwrap() };
    r.git(&["init", "-q", "-b", "main"]);
    r.write(".gitignore", "/target/\n");
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n");
    r.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[features]\nloud = []\n");
    r.write("crates/veredas-core/src/lib.rs", "pub fn loud() -> bool { cfg!(feature = \"loud\") }\n");
    r.write("crates/veredas-maquinar/Cargo.toml", "[package]\nname = \"veredas-maquinar\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nveredas-core = { path = \"../veredas-core\", features = [\"loud\"] }\n");
    r.write("crates/veredas-maquinar/src/lib.rs", "\n");
    r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nveredas-core = { path = \"../veredas-core\" }\n");
    r.write("crates/veredas-portal/src/main.rs", "fn main() {}\n#[test]\nfn loud() { assert!(veredas_core::loud()); }\n");
    // Portal's test in a test group of the runner's file, as a test that needs the machine to itself
    // is (C-300): the gate runs it behind its lock, and the others' tests, in no group, never ask.
    r.write(".config/nextest.toml", "[test-groups]\ntimed = { max-threads = 1 }\n\n[[profile.default.overrides]]\nfilter = 'package(veredas-portal) & test(loud)'\ntest-group = 'timed'\n");
    let tmp = tempfile::tempdir().unwrap();
    let lock = tmp.path().join("lock");
    let engine = tmp.path().join("engine.lock");
    // The commit's gate, run by the real `flock` on a lock of the test's own.
    with_gate(&r, Some(&lock));
    let commit = r.commit("a test that holds only with another member's feature");
    // The whole suite: green, the feature turned on by the bench.
    let whole = cut::suite_command(r.dir.path(), tmp.path(), &["cargo", "nextest", "run", "--workspace", "--no-tests=pass"], std::env::vars_os()).output().unwrap();
    assert!(whole.status.success(), "{}", String::from_utf8_lossy(&whole.stderr));
    // Each alone: portal's red.
    let held = alforge::manifest::components_at(r.dir.path(), &commit, &mut Vec::new()).unwrap();
    match cut::tests_alone(r.dir.path(), tmp.path(), &commit, &held, &engine.display().to_string()) {
        Err(CutError::Refused(e)) => assert_eq!(e, format!("veredas-portal's own tests, built alone, are not green at {commit} (exit status: 100): no release is cut from it")),
        other => panic!("not refused: {other:?}"),
    }
    // The gate took its lock for portal's grouped test: the file it locks is there.
    assert!(lock.is_file());
    // Without portal, every other component's tests alone are green, and with no grouped test
    // among them the gate never asks for its lock (the file made again is not).
    std::fs::remove_file(&lock).unwrap();
    let rest: std::collections::BTreeMap<String, alforge::manifest::Held> = held.into_iter().filter(|(n, _)| n != "veredas-portal").collect();
    cut::tests_alone(r.dir.path(), tmp.path(), &commit, &rest, &engine.display().to_string()).unwrap();
    assert!(!lock.exists());
}

/// A repository a cut reads up to its build, for portal beside the executables that join its
/// instance (docs/alforge-plan.md, "Portal beside the executables that join its instance"): portal
/// 2.0.0 as `veredas-portal` gives itself (its client under `peer`, `serve` turning it on, its
/// executable requiring `serve`, on by default), Oficina linking portal with `peer` alone,
/// supervisão with portal's defaults, a `janela` linking portal without features whose executable
/// requires its own feature `join` (`veredas-portal/peer`, built with its second executable), a
/// `ponte` linking portal without `peer`
/// and the bench linking none; each of `change` written over (or beside) those files, then
/// committed with the recipe.
fn repo_with_joiners(change: &[(&str, &str)]) -> (Repo, String) {
    let r = Repo { dir: tempfile::tempdir().unwrap() };
    r.git(&["init", "-q", "-b", "main"]);
    r.write(".gitignore", "/target/\n");
    r.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-janela\", \"crates/veredas-maquinar\", \"crates/veredas-oficina\", \"crates/veredas-ponte\", \"crates/veredas-portal\", \"crates/veredas-supervisao\"]\nexclude = [\"forks\"]\n",
    );
    let package = |name: &str, version: &str, rest: &str| format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\nedition = \"2024\"\nlicense = \"MIT OR Apache-2.0\"\n{rest}");
    r.write(
        "crates/veredas-portal/Cargo.toml",
        &package("veredas-portal", "2.0.0", "\n[features]\ndefault = [\"serve\"]\nserve = [\"peer\"]\npeer = []\n\n[[bin]]\nname = \"veredas-portal\"\npath = \"src/main.rs\"\nrequired-features = [\"serve\"]\n"),
    );
    r.write("crates/veredas-portal/src/lib.rs", "\n");
    r.write("crates/veredas-portal/src/main.rs", "fn main() {}\n");
    for (name, dep) in [
        ("veredas-oficina", "veredas-portal = { path = \"../veredas-portal\", default-features = false, features = [\"peer\"] }\n"),
        ("veredas-supervisao", "veredas-portal = { path = \"../veredas-portal\" }\n"),
        ("veredas-ponte", "veredas-portal = { path = \"../veredas-portal\", default-features = false }\n"),
        ("veredas-maquinar", ""),
    ] {
        r.write(&format!("crates/{name}/Cargo.toml"), &package(name, "2.0.0", &format!("\n[dependencies]\n{dep}")));
        r.write(&format!("crates/{name}/src/main.rs"), "fn main() {}\n");
    }
    // A joiner whose executable alone turns `peer` on, through a feature of its own: cargo resolves
    // it with the features the builder passes.
    r.write(
        "crates/veredas-janela/Cargo.toml",
        &package(
            "veredas-janela",
            "2.0.0",
            "\n[features]\njoin = [\"veredas-portal/peer\"]\n\n[dependencies]\nveredas-portal = { path = \"../veredas-portal\", default-features = false }\n\n[[bin]]\nname = \"veredas-janela\"\npath = \"src/main.rs\"\nrequired-features = [\"join\"]\n\n[[bin]]\nname = \"janela-ferramenta\"\npath = \"src/ferramenta.rs\"\n",
        ),
    );
    r.write("crates/veredas-janela/src/main.rs", "fn main() {}\n");
    r.write("crates/veredas-janela/src/ferramenta.rs", "fn main() {}\n");
    // A portal of another release kept in the tree, its workspace its own, for a joiner to link.
    r.write("forks/veredas-portal/Cargo.toml", &format!("{}\n[workspace]\n", package("veredas-portal", "1.0.0", "\n[features]\npeer = []\n")));
    r.write("forks/veredas-portal/src/lib.rs", "\n");
    r.write("tools/alforge/maquina/maquina.toml", &recipe_with("cpus = 4", "cpus = 4"));
    for (file, text) in change {
        r.write(file, text);
    }
    let commit = r.commit("portal and the executables that join its instance");
    (r, commit)
}

/// The line a refusal gives a joining component `name`, its one executable of its name (janela's
/// two named).
fn joiner(name: &str) -> String {
    let bins = if name == "veredas-janela" { "`janela-ferramenta` and `veredas-janela`".to_string() } else { format!("`{name}`") };
    format!("{name}'s {bins} can join portal's shared instance (its build compiles veredas-portal with `peer`, `shared::open`), started from the `veredas-portal` beside it")
}

#[test]
fn portal_ships_beside_every_executable_that_joins_its_instance_or_the_cut_is_refused_by_name() {
    // Each joiner's refusal for the same reason, one a line.
    let each = |why: &str| ["veredas-janela", "veredas-oficina", "veredas-supervisao"].map(|n| format!("{}: {why}", joiner(n))).join("\n");
    let refusal = |change: &[(&str, &str)]| -> (String, String) {
        let (r, c) = repo_with_joiners(change);
        let (got, left) = trial_cut(r.dir.path());
        assert!(!left, "refused before anything ran or was built: {change:?}");
        match got {
            Err(CutError::Refused(e)) => (e, c),
            other => panic!("not refused: {change:?}: {:?}", other.map(|c| c.manifest)),
        }
    };

    // Its plan: janela (`peer` through its executable's required feature), Oficina (portal with
    // `peer` alone) and supervisão (portal's defaults, `peer` among them) can join; ponte, which links portal without `peer`, the bench, which links none, and
    // portal's own executable, which is the instance, are not named; the manifest printed alone on
    // the standard output, the check's line beside the tool's notes.
    let (r, commit) = repo_with_joiners(&[]);
    with_gate(&r, None);
    let commit_gated = r.commit("the gate");
    assert_ne!(commit, commit_gated);
    let cache = tempfile::tempdir().unwrap();
    let (out, log) = cut_with_suite(&r, cache.path(), 0, "exit 0", &["--plan"]);
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert_eq!(
        stderr,
        format!(
            "alforge: portal's shared instance: `janela-ferramenta` (veredas-janela), `veredas-janela` (veredas-janela), `veredas-oficina` (veredas-oficina) and `veredas-supervisao` (veredas-supervisao) can join it; `veredas-portal` of veredas-portal 2.0.0, built at {commit_gated}, ships beside them in `bin/`\n"
        )
    );
    assert_eq!(log, Vec::<String>::new());
    let planned = manifest::load(&String::from_utf8(out.stdout).unwrap()).unwrap();
    // Refused by the check, a plan and a real cut alike: exit 2, the refusal alone, nothing on the
    // standard output, nothing run.
    let (refusing, _) = repo_with_joiners(&[(
        "crates/veredas-oficina/Cargo.toml",
        "[package]\nname = \"veredas-oficina\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[dependencies]\nveredas-portal = { path = \"../../forks/veredas-portal\", features = [\"peer\"] }\n",
    )]);
    with_gate(&refusing, None);
    refusing.commit("the gate");
    for args in [&["--plan"][..], &[][..]] {
        let (out, log) = cut_with_suite(&refusing, cache.path(), 0, "exit 0", args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            format!("{}: it links veredas-portal 1.0.0 (forks/veredas-portal), not the release's 2.0.0 (crates/veredas-portal), the one it ships beside\n", joiner("veredas-oficina")),
            "{args:?}"
        );
        assert_eq!(out.stdout, b"", "{args:?}");
        assert_eq!(log, Vec::<String>::new(), "{args:?}");
        assert!(!refusing.dir.path().join("target/alforge").exists() && !refusing.dir.path().join("releases").exists(), "{args:?}");
    }
    let portal = planned.components.iter().find(|c| c.name == "veredas-portal").unwrap();
    assert_eq!((portal.version.to_string(), portal.bins.clone()), ("2.0.0".to_string(), vec!["veredas-portal".to_string()]));
    // What the plan reads, in the library: each component's portal as cargo resolves the build of
    // its executables, with the features on there.
    let held = manifest::components_at(r.dir.path(), &commit_gated, &mut Vec::new()).unwrap();
    let linked = |name: &str| -> Vec<(String, Option<String>, Vec<String>)> {
        held[name].portal.as_ref().unwrap().iter().map(|l| (l.version.clone(), l.dir.clone(), l.features.iter().cloned().collect())).collect()
    };
    let crates_portal = Some("crates/veredas-portal".to_string());
    assert_eq!(linked("veredas-janela"), [("2.0.0".to_string(), crates_portal.clone(), vec!["peer".to_string()])]);
    assert_eq!(linked("veredas-oficina"), [("2.0.0".to_string(), crates_portal.clone(), vec!["peer".to_string()])]);
    assert_eq!(linked("veredas-supervisao"), [("2.0.0".to_string(), crates_portal.clone(), vec!["default".to_string(), "peer".to_string(), "serve".to_string()])]);
    assert_eq!(linked("veredas-ponte"), [("2.0.0".to_string(), crates_portal.clone(), Vec::<String>::new())]);
    assert_eq!(linked("veredas-maquinar"), []);
    let joining: Vec<&str> = cut::joiners(&held).iter().map(|(h, _)| h.name.as_str()).collect();
    assert_eq!(joining, ["veredas-janela", "veredas-oficina", "veredas-supervisao"]);
    // A portal of a registry or of git is no package by path: whatever its version, the release's
    // own refuses it beside (one of crates.io at the release's version, and one of git).
    let left_out: Vec<String> = Vec::new();
    for (version, from) in [("2.0.0", "crates.io"), ("3.0.0", "https://example.invalid/portal.git?branch=main#0123abcd")] {
        let mut other = held.clone();
        other.get_mut("veredas-oficina").unwrap().portal = Ok(vec![manifest::Linked { version: version.into(), dir: None, from: from.into(), features: ["peer".to_string()].into_iter().collect() }]);
        match cut::portal_beside_joiners(r.dir.path(), &commit_gated, &other, &left_out) {
            Err(CutError::Refused(e)) => assert_eq!(e, format!("{}: it links veredas-portal {version} ({from}), not the release's 2.0.0 (crates/veredas-portal), the one it ships beside", joiner("veredas-oficina"))),
            got => panic!("{from}: {got:?}"),
        }
    }
    // Read so from what cargo prints: a crate of crates.io with no source, one of git with its
    // source, one by path in the tree with its folder, another package or name passed over.
    let tree = Path::new("/scratch/alforge-tree-x/tree");
    let printed = "veredas-oficina v2.0.0 (/scratch/alforge-tree-x/tree/crates/veredas-oficina)|\n\
                   veredas-portal v3.0.0|peer\n\
                   veredas-portal v3.1.0 (https://example.invalid/portal.git?branch=main#0123abcd)|default,peer (*)\n\
                   veredas-portal v2.0.0 (/scratch/alforge-tree-x/tree/crates/veredas-portal)|peer\n\
                   veredas-portal-extra v1.0.0|peer\n\
                   veredas-portal v3.0.0|peer (*)\n";
    let read: Vec<(String, Option<String>, String, Vec<String>)> =
        manifest::portal_nodes(printed, tree).into_iter().map(|l| (l.version, l.dir, l.from, l.features.into_iter().collect())).collect();
    assert_eq!(
        read,
        [
            ("2.0.0".to_string(), Some("crates/veredas-portal".to_string()), "crates/veredas-portal".to_string(), vec!["peer".to_string()]),
            ("3.0.0".to_string(), None, "crates.io".to_string(), vec!["peer".to_string()]),
            ("3.1.0".to_string(), None, "https://example.invalid/portal.git?branch=main#0123abcd".to_string(), vec!["default".to_string(), "peer".to_string()]),
        ]
    );

    // Portal turned on with `peer` for another platform alone, or in a build script's or a test's
    // dependency alone: no executable of the release links it so, and no joiner is named (a real
    // build compiles the executable's portal without the feature, the build script's with it).
    let (r, c) = repo_with_joiners(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-alvo\", \"crates/veredas-obra\", \"crates/veredas-portal\"]\nexclude = [\"forks\"]\n",
        ),
        (
            "crates/veredas-alvo/Cargo.toml",
            "[package]\nname = \"veredas-alvo\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[target.'cfg(windows)'.dependencies]\nveredas-portal = { path = \"../veredas-portal\", features = [\"peer\"] }\n\n[target.'cfg(unix)'.dependencies]\nveredas-portal = { path = \"../veredas-portal\", default-features = false }\n",
        ),
        ("crates/veredas-alvo/src/main.rs", "fn main() {}\n"),
        (
            "crates/veredas-obra/Cargo.toml",
            "[package]\nname = \"veredas-obra\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[dependencies]\nveredas-portal = { path = \"../veredas-portal\", default-features = false }\n\n[build-dependencies]\nveredas-portal = { path = \"../veredas-portal\", default-features = false, features = [\"peer\"] }\n\n[dev-dependencies]\nveredas-portal = { path = \"../veredas-portal\", default-features = false, features = [\"peer\"] }\n",
        ),
        ("crates/veredas-obra/src/main.rs", "fn main() {}\n"),
        ("crates/veredas-obra/build.rs", "fn main() {}\n"),
    ]);
    let held = manifest::components_at(r.dir.path(), &c, &mut Vec::new()).unwrap();
    for name in ["veredas-alvo", "veredas-obra"] {
        let linked: Vec<(String, Vec<String>)> = held[name].portal.as_ref().unwrap().iter().map(|l| (l.version.clone(), l.features.iter().cloned().collect())).collect();
        assert_eq!(linked, [("2.0.0".to_string(), Vec::<String>::new())], "{name}");
    }
    assert!(cut::joiners(&held).is_empty());
    let (held, left_out) = manifest::released_at(r.dir.path(), &c, &mut Vec::new()).unwrap().unwrap();
    assert_eq!(cut::portal_beside_joiners(r.dir.path(), &c, &held, &left_out).unwrap(), "portal's shared instance: no executable of the release can join it");

    // Portal's executable built never (its required feature undefined): each joiner refused by
    // name, before anything runs, with its first fault alone (Oficina's link to a portal kept in
    // the tree not said beside it).
    let (e, _) = refusal(&[
        (
            "crates/veredas-portal/Cargo.toml",
            "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[features]\ndefault = [\"serve\"]\nserve = [\"peer\"]\npeer = []\n\n[[bin]]\nname = \"veredas-portal\"\npath = \"src/main.rs\"\nrequired-features = [\"servir\"]\n",
        ),
        (
            "crates/veredas-oficina/Cargo.toml",
            "[package]\nname = \"veredas-oficina\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[dependencies]\nveredas-portal = { path = \"../../forks/veredas-portal\", features = [\"peer\"] }\n",
        ),
    ]);
    let why = "veredas-portal 2.0.0 ships no `veredas-portal` (cargo never builds it: it requires `servir`, which the package does not define)";
    assert_eq!(e, each(why));
    // Portal not shipping it: its folder naming a toolchain of its own (docs/questions.md Q449).
    let (e, _) = refusal(&[("crates/veredas-portal/rust-toolchain", "nightly-2026-11-21\n")]);
    let why = "veredas-portal 2.0.0 ships no `veredas-portal` (not shipped: its folder names a toolchain of its own)";
    assert_eq!(e, each(why));
    // Portal's executable named otherwise: no `veredas-portal` for a joiner to start.
    let (e, _) = refusal(&[(
        "crates/veredas-portal/Cargo.toml",
        "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[features]\ndefault = [\"serve\"]\nserve = [\"peer\"]\npeer = []\n\n[[bin]]\nname = \"portal-servidor\"\npath = \"src/main.rs\"\nrequired-features = [\"serve\"]\n",
    )]);
    let why = "veredas-portal 2.0.0 ships no `veredas-portal` (it has no such executable)";
    assert_eq!(e, each(why));

    // A joiner linking a portal of another release (one kept in the tree, by path): the instance
    // the release's portal serves would refuse it.
    let (e, _) = refusal(&[(
        "crates/veredas-oficina/Cargo.toml",
        "[package]\nname = \"veredas-oficina\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[dependencies]\nveredas-portal = { path = \"../../forks/veredas-portal\", features = [\"peer\"] }\n",
    )]);
    assert_eq!(
        e,
        format!("{}: it links veredas-portal 1.0.0 (forks/veredas-portal), not the release's 2.0.0 (crates/veredas-portal), the one it ships beside", joiner("veredas-oficina"))
    );
    // A joiner linking the release's portal and, under another name, a second one of a later
    // release (listed after the release's): the second is refused all the same.
    let (e, _) = refusal(&[
        ("forks/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"3.0.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[features]\npeer = []\n\n[workspace]\n"),
        (
            "crates/veredas-oficina/Cargo.toml",
            "[package]\nname = \"veredas-oficina\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[dependencies]\nveredas-portal = { path = \"../veredas-portal\", default-features = false, features = [\"peer\"] }\nportal_novo = { package = \"veredas-portal\", path = \"../../forks/veredas-portal\", features = [\"peer\"] }\n",
        ),
    ]);
    assert_eq!(
        e,
        format!("{}: it links veredas-portal 3.0.0 (forks/veredas-portal), not the release's 2.0.0 (crates/veredas-portal), the one it ships beside", joiner("veredas-oficina"))
    );
    // A portal kept in the tree at the release's own version: cargo's lock cannot hold it beside
    // the release's, so what the executables link cannot be told, and the cut is refused so, each
    // component cargo cannot resolve named (the folder's comparison is never reached).
    let (e, _) = refusal(&[
        ("forks/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[features]\npeer = []\n\n[workspace]\n"),
        (
            "crates/veredas-oficina/Cargo.toml",
            "[package]\nname = \"veredas-oficina\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[dependencies]\nveredas-portal = { path = \"../../forks/veredas-portal\", features = [\"peer\"] }\n",
        ),
    ]);
    let untold: Vec<&str> = e
        .lines()
        .map(|l| {
            let name = l.strip_prefix("whether ").and_then(|r| r.split_once("'s executables join portal's shared instance cannot be told: cargo cannot tree ")).map(|(n, _)| n);
            assert!(l.contains("package collision in the lockfile"), "{l}");
            name.unwrap_or_else(|| panic!("{l}"))
        })
        .collect();
    assert!(untold.contains(&"veredas-oficina"), "{e}");
    // A joiner where the release holds no portal: the commit holds none, or leaves it out
    // (docs/questions.md Q451; no listed component's version naming it).
    let fork_oficina = (
        "crates/veredas-oficina/Cargo.toml",
        "[package]\nname = \"veredas-oficina\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[dependencies]\nveredas-portal = { path = \"../../forks/veredas-portal\", features = [\"peer\"] }\n",
    );
    let (e, _) = refusal(&[("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-maquinar\", \"crates/veredas-oficina\"]\nexclude = [\"forks\"]\n"), fork_oficina]);
    assert_eq!(e, format!("{}: the release holds no veredas-portal (the commit holds no such component)", joiner("veredas-oficina")));
    let (e, _) = refusal(&[
        (
            "Cargo.toml",
            "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-maquinar\", \"crates/veredas-oficina\", \"crates/veredas-portal\"]\nexclude = [\"forks\"]\n\n[workspace.metadata.veredas]\nleft-out = [\"veredas-portal\"]\n",
        ),
        fork_oficina,
    ]);
    assert_eq!(e, format!("{}: the release holds no veredas-portal (the commit leaves it out)", joiner("veredas-oficina")));

    // The release's portal defining no `peer`, its features without it or none stated at all:
    // which executables join cannot be told.
    for portal in [
        "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[features]\ndefault = [\"serve\"]\nserve = []\n\n[[bin]]\nname = \"veredas-portal\"\npath = \"src/main.rs\"\nrequired-features = [\"serve\"]\n",
        "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[[bin]]\nname = \"veredas-portal\"\npath = \"src/main.rs\"\n",
    ] {
        let (e, c) = refusal(&[
            ("crates/veredas-portal/Cargo.toml", portal),
            ("crates/veredas-oficina/Cargo.toml", "[package]\nname = \"veredas-oficina\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[dependencies]\nveredas-portal = { path = \"../veredas-portal\", default-features = false }\n"),
            ("crates/veredas-janela/Cargo.toml", "[package]\nname = \"veredas-janela\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[dependencies]\nveredas-portal = { path = \"../veredas-portal\", default-features = false }\n"),
        ]);
        assert_eq!(e, format!("veredas-portal 2.0.0 at {c} defines no `peer` feature, which compiles its shared instance's client (`shared::open`): which executables join the instance cannot be told"), "{portal}");
    }
}

#[test]
fn a_bundle_holds_portals_executable_beside_each_joiner_as_a_file() {
    let d = tempfile::tempdir().unwrap();
    let bin = d.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("veredas-oficina"), "x").unwrap();
    let joining = ["veredas-oficina".to_string(), "veredas-supervisao".to_string()];
    assert_eq!(
        bundle::missing_beside(d.path(), &joining),
        [
            "`veredas-oficina` can join portal's shared instance and the bundle holds no `bin/veredas-portal` (portal's executable beside it)",
            "`veredas-supervisao` can join portal's shared instance and the bundle holds no `bin/veredas-supervisao` (itself)",
            "`veredas-supervisao` can join portal's shared instance and the bundle holds no `bin/veredas-portal` (portal's executable beside it)",
        ]
    );
    // A link is no executable of the bundle's.
    std::os::unix::fs::symlink("/usr/bin/true", bin.join("veredas-portal")).unwrap();
    std::fs::write(bin.join("veredas-supervisao"), "x").unwrap();
    assert_eq!(
        bundle::missing_beside(d.path(), &joining),
        [
            "`veredas-oficina` can join portal's shared instance and the bundle holds no `bin/veredas-portal` (portal's executable beside it)",
            "`veredas-supervisao` can join portal's shared instance and the bundle holds no `bin/veredas-portal` (portal's executable beside it)",
        ]
    );
    std::fs::remove_file(bin.join("veredas-portal")).unwrap();
    std::fs::write(bin.join("veredas-portal"), "x").unwrap();
    assert_eq!(bundle::missing_beside(d.path(), &joining), Vec::<String>::new());
    // No joiner, nothing asked of the bundle.
    assert_eq!(bundle::missing_beside(tempfile::tempdir().unwrap().path(), &[]), Vec::<String>::new());
}

#[test]
fn on_this_repository_oficina_joins_portals_instance_and_portal_ships_beside_it() {
    // Portal compiles its shared instance's client, `shared::open`, under `peer` alone: the feature
    // the cut tells a joiner by (a move of the module under another feature turns this red).
    let lib = std::fs::read_to_string(repo_root().join("crates/veredas-portal/src/lib.rs")).unwrap();
    assert!(lib.contains("#[cfg(feature = \"peer\")]\npub mod shared;"), "portal's `shared` is no longer under `peer`");
    let shared = std::fs::read_to_string(repo_root().join("crates/veredas-portal/src/shared.rs")).unwrap();
    assert!(shared.contains("pub async fn open(project: &Path, portal_exe: &Path, opts: &OpenOptions)"), "`shared::open` no longer starts the executable it is given");
    // The check at HEAD of this repository: Oficina among the joiners, portal shipping its
    // executable at its own version.
    let c = clone();
    let commit = String::from_utf8(Command::new("git").arg("-C").arg(c.path()).args(["rev-parse", "HEAD"]).output().unwrap().stdout).unwrap().trim().to_string();
    let mut refusals = Vec::new();
    let (held, left_out) = manifest::released_at(c.path(), &commit, &mut refusals).unwrap().unwrap();
    assert_eq!(refusals, Vec::<String>::new());
    let joining: Vec<&str> = cut::joiners(&held).iter().map(|(h, _)| h.name.as_str()).collect();
    assert!(joining.contains(&"veredas-oficina"), "{joining:?}");
    assert!(held["veredas-portal"].bins.contains("veredas-portal"));
    let line = cut::portal_beside_joiners(c.path(), &commit, &held, &left_out).unwrap();
    assert!(line.contains("`veredas-oficina` (veredas-oficina)"), "{line}");
    assert!(line.ends_with(&format!("`veredas-portal` of veredas-portal {}, built at {commit}, ships beside them in `bin/`", held["veredas-portal"].version)), "{line}");
}

/// A Qt of the test's own, made of real libraries and executables (`cc`) and laid out as Qt lays
/// itself out, at `d/qt`, and KDDockWidgets at `d/deps`: Core, Quick, WebEngine's two libraries and
/// Positioning, which only WebEngine's process loads; the platform plugins and X's OpenGL
/// integration; QtQuick's QML module (and `QtQuick/Controls`, a module of its own no window
/// imports) and QtWebEngine's (its `images/`, a folder that is no module); WebEngine's process
/// beside `qmlimportscanner` in `libexec/`, its resources (and `locales/` beside them, as a run of
/// WebEngine leaves one) and locales, a translation of Qt's own; `qmlimportscanner` a script
/// listing the modules a folder's QML imports, and the folder itself, as Qt's does. Each library
/// finds the others as Qt's do (`$ORIGIN`). Hands back the two folders, canonical.
fn qt_of_our_own(d: &Path) -> (PathBuf, PathBuf) {
    let d = d.canonicalize().unwrap();
    let (qt, deps) = (d.join("qt"), d.join("deps"));
    let c = d.join("c");
    for f in ["qt/lib", "qt/plugins/platforms", "qt/plugins/xcbglintegrations", "qt/qml/QtQuick/Controls", "qt/qml/QtWebEngine/images", "qt/libexec", "qt/resources/locales", "qt/translations/qtwebengine_locales", "deps/lib", "c"] {
        std::fs::create_dir_all(d.join(f)).unwrap();
    }
    std::fs::write(c.join("empty.c"), "int alforge_fixture;\n").unwrap();
    std::fs::write(c.join("main.c"), "int main(void) { return 0; }\n").unwrap();
    let cc = |out: &Path, shared: bool, needs: &[&str], rpath: &str| {
        let mut cmd = Command::new("cc");
        if shared {
            let soname = out.file_name().unwrap().to_string_lossy().into_owned();
            cmd.args(["-shared", "-fPIC"]).arg(format!("-Wl,-soname,{soname}")).arg(c.join("empty.c"));
        } else {
            cmd.arg(c.join("main.c"));
        }
        cmd.arg("-o").arg(out).arg("-Wl,--no-as-needed").arg(format!("-L{}", qt.join("lib").display())).arg(format!("-L{}", deps.join("lib").display()));
        cmd.arg(format!("-Wl,-rpath-link,{}", qt.join("lib").display()));
        for n in needs {
            cmd.arg(format!("-l:{n}"));
        }
        cmd.arg(format!("-Wl,-rpath,{rpath}")).arg("-Wl,--enable-new-dtags");
        let o = cmd.output().unwrap();
        assert!(o.status.success(), "cc {}: {}", out.display(), String::from_utf8_lossy(&o.stderr));
    };
    let lib = |name: &str| qt.join("lib").join(name);
    cc(&lib("libQt6Core.so.6"), true, &[], "$ORIGIN");
    cc(&lib("libQt6Quick.so.6"), true, &["libQt6Core.so.6"], "$ORIGIN");
    cc(&lib("libQt6Positioning.so.6"), true, &["libQt6Core.so.6"], "$ORIGIN");
    cc(&lib("libQt6WebEngineCore.so.6"), true, &["libQt6Quick.so.6"], "$ORIGIN");
    cc(&lib("libQt6WebEngineQuick.so.6"), true, &["libQt6WebEngineCore.so.6", "libQt6Quick.so.6"], "$ORIGIN");
    cc(&deps.join("lib/libkddockwidgets-qt6.so.4"), true, &["libQt6Quick.so.6"], &qt.join("lib").display().to_string());
    for p in ["platforms/libqxcb.so", "platforms/libqoffscreen.so", "xcbglintegrations/libqxcb-glx-integration.so"] {
        cc(&qt.join("plugins").join(p), true, &["libQt6Core.so.6"], "$ORIGIN/../../lib");
    }
    cc(&qt.join("qml/QtQuick/libqtquick2plugin.so"), true, &["libQt6Quick.so.6"], "$ORIGIN/../../lib");
    cc(&qt.join("qml/QtWebEngine/libqtwebenginequickplugin.so"), true, &["libQt6WebEngineQuick.so.6"], "$ORIGIN/../../lib");
    cc(&qt.join("libexec/QtWebEngineProcess"), false, &["libQt6WebEngineCore.so.6", "libQt6Positioning.so.6"], "$ORIGIN/../lib");
    for (f, t) in [
        ("qml/QtQuick/qmldir", "module QtQuick\n"),
        ("qml/QtQuick/Controls/qmldir", "module QtQuick.Controls\n"),
        ("qml/QtWebEngine/qmldir", "module QtWebEngine\n"),
        ("qml/QtWebEngine/images/arrow.png", "png\n"),
        ("resources/icudtl.dat", "icu\n"),
        ("resources/qtwebengine_resources.pak", "pak\n"),
        ("resources/qtwebengine_resources_100p.pak", "pak\n"),
        ("resources/qtwebengine_resources_200p.pak", "pak\n"),
        ("resources/qtwebengine_devtools_resources.pak", "pak\n"),
        ("resources/v8_context_snapshot.bin", "v8\n"),
        ("resources/locales/left-by-a-run", "\n"),
        ("translations/qtwebengine_locales/en-US.pak", "en\n"),
        ("translations/qtwebengine_locales/pt-BR.pak", "pt\n"),
        ("translations/qtbase_pt.qm", "qm\n"),
    ] {
        std::fs::write(qt.join(f), t).unwrap();
    }
    let scanner = qt.join("libexec/qmlimportscanner");
    std::fs::write(
        &scanner,
        "#!/bin/sh\n# -rootPath <folder> -importPath <qml>: the modules its QML imports, and the folder itself.\nroot=$2; qml=$4\necho '['\ngrep -rhoE '^import [A-Za-z.]+' \"$root\" | sed 's/^import //' | sort -u | while read -r m; do echo \"{\\\"name\\\": \\\"$m\\\", \\\"path\\\": \\\"$qml/$(echo \"$m\" | tr . /)\\\", \\\"type\\\": \\\"module\\\"},\"; done\necho \"{\\\"path\\\": \\\"$root\\\", \\\"type\\\": \\\"directory\\\"}\"\necho ']'\n",
    )
    .unwrap();
    Command::new("chmod").arg("755").arg(&scanner).status().unwrap();
    (qt, deps)
}

/// The builder's staging (`builder::QT_STAGE`), run on this machine against [`qt_of_our_own`]:
/// `stage_qt <exe> <its component's folder>` for an executable built against it, with a stand-in
/// `patchelf` logging what it is asked. Hands back the staged folder's files, what the function
/// printed, and what `patchelf` was asked. `first`, when given, is a folder of libraries the
/// executable is linked against and loads from before Qt's.
fn staged_for(d: &Path, qt: &Path, deps: &Path, exe: &str, needs: &[&str], imports: &str, first: Option<&Path>) -> (Vec<String>, String, String, String) {
    let case = d.join(exe);
    let (out, src) = (case.join("out"), case.join("src"));
    std::fs::create_dir_all(out.join("bin")).unwrap();
    std::fs::create_dir_all(src.join("crates/window/qml")).unwrap();
    std::fs::write(src.join("crates/window/qml/Main.qml"), imports).unwrap();
    let mut cmd = Command::new("cc");
    cmd.arg(d.join("c/main.c")).arg("-o").arg(out.join("bin").join(exe)).arg("-Wl,--no-as-needed");
    let first_dirs: Vec<String> = first.iter().map(|f| f.display().to_string()).collect();
    for f in &first_dirs {
        cmd.arg(format!("-L{f}"));
    }
    cmd.arg(format!("-L{}", qt.join("lib").display())).arg(format!("-L{}", deps.join("lib").display()));
    cmd.arg(format!("-Wl,-rpath-link,{}", qt.join("lib").display()));
    for n in needs {
        cmd.arg(format!("-l:{n}"));
    }
    let rpath: Vec<String> = first_dirs.iter().cloned().chain([deps.join("lib").display().to_string(), qt.join("lib").display().to_string()]).collect();
    cmd.arg(format!("-Wl,-rpath,{}", rpath.join(":"))).arg("-Wl,--enable-new-dtags");
    let o = cmd.output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let stub = case.join("stub");
    std::fs::create_dir_all(&stub).unwrap();
    std::fs::write(stub.join("patchelf"), "#!/bin/sh\necho \"$@\" >> \"$PATCHELF_LOG\"\n").unwrap();
    Command::new("chmod").arg("755").arg(stub.join("patchelf")).status().unwrap();
    let log = case.join("patchelf.log");
    let run = Command::new("sh")
        .arg("-c")
        .arg(format!("{}\nstage_qt {exe} crates/window", builder::QT_STAGE))
        .env("ALFORGE_QT", qt)
        .env("ALFORGE_QT_DEPS", deps)
        .env("ALFORGE_OUT", &out)
        .env("ALFORGE_SRC", &src)
        .env("PATCHELF_LOG", &log)
        .env("PATH", format!("{}:{}", stub.display(), std::env::var("PATH").unwrap()))
        .output()
        .unwrap();
    assert!(run.status.success(), "{}{}", String::from_utf8_lossy(&run.stdout), String::from_utf8_lossy(&run.stderr));
    let staged = if out.join("qt").is_dir() { bundle::files(&out.join("qt")).unwrap() } else { Vec::new() };
    let needs_said = std::fs::read_to_string(out.join("qt-system-needs")).unwrap_or_default();
    (staged, String::from_utf8_lossy(&run.stdout).into_owned(), std::fs::read_to_string(&log).unwrap_or_default().replace(&format!("{}/", out.display()), "<out>/"), needs_said)
}

/// Qt WebEngine's runtime in the bundle exactly when a window loads WebEngine (docs/alforge-plan.md,
/// "Qt WebEngine in the bundle"), the builder's staging run on this machine against a Qt of the
/// test's own: a window that links WebEngine gets its process, its resources (not what a run left
/// beside them), its locales (not Qt's own translations), the libraries the process alone loads and
/// the QML module its folder imports (with its folder that is no module); so does a window that
/// links none of WebEngine and imports `QtWebEngine` in its QML alone (C-291's WebEngine round 1);
/// a window that does not gets none of it, a module of its own no window imports neither, nor one
/// whose WebEngine library is found outside Qt's folder; an executable loading no Qt stages nothing.
/// Each said by its run, and the bundle's own check of the runtime holding both.
#[test]
fn a_window_that_loads_webengine_gets_its_runtime_whole_and_one_that_does_not_none_of_it() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let (qt, deps) = qt_of_our_own(d.path());
    let base = d.path().canonicalize().unwrap();
    let common = [
        "lib/libQt6Core.so.6",
        "lib/libQt6Quick.so.6",
        "lib/libkddockwidgets-qt6.so.4",
        "plugins/platforms/libqoffscreen.so",
        "plugins/platforms/libqxcb.so",
        "plugins/xcbglintegrations/libqxcb-glx-integration.so",
        "qml/QtQuick/libqtquick2plugin.so",
        "qml/QtQuick/qmldir",
    ];
    let web_only = [
        "lib/libQt6Positioning.so.6",
        "lib/libQt6WebEngineCore.so.6",
        "lib/libQt6WebEngineQuick.so.6",
        "libexec/QtWebEngineProcess",
        "qml/QtWebEngine/images/arrow.png",
        "qml/QtWebEngine/libqtwebenginequickplugin.so",
        "qml/QtWebEngine/qmldir",
        "resources/icudtl.dat",
        "resources/qtwebengine_devtools_resources.pak",
        "resources/qtwebengine_resources.pak",
        "resources/qtwebengine_resources_100p.pak",
        "resources/qtwebengine_resources_200p.pak",
        "resources/v8_context_snapshot.bin",
        "translations/qtwebengine_locales/en-US.pak",
        "translations/qtwebengine_locales/pt-BR.pak",
    ];
    let sorted = |v: Vec<&str>| {
        let mut v: Vec<String> = v.into_iter().map(str::to_string).collect();
        v.sort();
        v
    };

    let (web, said, patched, needs) = staged_for(&base, &qt, &deps, "janela-web", &["libQt6WebEngineQuick.so.6", "libQt6Quick.so.6", "libQt6Core.so.6", "libkddockwidgets-qt6.so.4"], "import QtQuick\nimport QtWebEngine\n", None);
    assert_eq!(web, sorted(common.iter().chain(&web_only).copied().collect()));
    assert!(said.lines().any(|l| l == "ALFORGE-QT-RUN janela-web 0"), "{said}");
    assert_eq!(patched, "--set-rpath $ORIGIN <out>/qt/lib/libkddockwidgets-qt6.so.4\n--set-rpath $ORIGIN/../lib/qt/lib <out>/bin/janela-web\n");
    assert_eq!(needs, "libc.so.6\n", "what the window, its plugins and modules and WebEngine's process take from the system, Qt's own left out");
    let staged_web = base.join("janela-web/out/qt");
    assert!(std::fs::metadata(staged_web.join("libexec/QtWebEngineProcess")).unwrap().permissions().mode() & 0o111 != 0, "the process stays executable");

    // A window linking WebEngine, its QML importing no module of it (as a view made in C++ would):
    // its own `ldd` decides, and it gets the runtime whole, no WebEngine module (C-291's WebEngine
    // round 2).
    let (linked, said, _, needs) = staged_for(&base, &qt, &deps, "janela-ligada", &["libQt6WebEngineQuick.so.6", "libQt6Quick.so.6", "libQt6Core.so.6", "libkddockwidgets-qt6.so.4"], "import QtQuick\n", None);
    assert_eq!(linked, sorted(common.iter().chain(&web_only).copied().filter(|f| !f.starts_with("qml/QtWebEngine/")).collect()));
    assert!(said.lines().any(|l| l == "ALFORGE-QT-RUN janela-ligada 0"), "{said}");
    assert_eq!(needs, "libc.so.6\n");

    // A window linking none of WebEngine, its QML importing `QtWebEngine`: the module's plugin loads
    // WebEngine, so the window does, and gets the runtime whole.
    let (qml_only, said, _, needs) = staged_for(&base, &qt, &deps, "janela-qml", &["libQt6Quick.so.6", "libQt6Core.so.6", "libkddockwidgets-qt6.so.4"], "import QtQuick\nimport QtWebEngine\n", None);
    assert_eq!(qml_only, sorted(common.iter().chain(&web_only).copied().collect()));
    assert!(said.lines().any(|l| l == "ALFORGE-QT-RUN janela-qml 0"), "{said}");
    assert_eq!(needs, "libc.so.6\n");

    // A window whose WebEngine library lies outside Qt's folder (a system's copy): not Qt's, so none
    // of the runtime, the library said among what it takes from the system.
    let fora = base.join("fora");
    std::fs::create_dir_all(&fora).unwrap();
    let o = Command::new("cc").args(["-shared", "-fPIC", "-Wl,-soname,libQt6WebEngineCore.so.6"]).arg(base.join("c/empty.c")).arg("-o").arg(fora.join("libQt6WebEngineCore.so.6")).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let (outside, said, _, needs) = staged_for(&base, &qt, &deps, "janela-fora", &["libQt6WebEngineCore.so.6", "libQt6Quick.so.6", "libQt6Core.so.6", "libkddockwidgets-qt6.so.4"], "import QtQuick\n", Some(&fora));
    assert_eq!(outside, sorted(common.to_vec()));
    assert!(said.lines().any(|l| l == "ALFORGE-QT-RUN janela-fora 0"), "{said}");
    let mut said_needs: Vec<&str> = needs.lines().collect();
    said_needs.sort();
    assert_eq!(said_needs, ["libQt6WebEngineCore.so.6", "libc.so.6"], "sorted as the machine's locale sorts, here compared as a set");

    let (plain, said, patched, needs) = staged_for(&base, &qt, &deps, "janela", &["libQt6Quick.so.6", "libQt6Core.so.6", "libkddockwidgets-qt6.so.4"], "import QtQuick\n", None);
    assert_eq!(plain, sorted(common.to_vec()));
    assert!(said.lines().any(|l| l == "ALFORGE-QT-RUN janela 0"), "{said}");
    assert_eq!(patched, "--set-rpath $ORIGIN <out>/qt/lib/libkddockwidgets-qt6.so.4\n--set-rpath $ORIGIN/../lib/qt/lib <out>/bin/janela\n");
    assert_eq!(needs, "libc.so.6\n");

    // An executable loading no Qt: nothing staged, nothing run, nothing patched.
    let (none, said, patched, needs) = staged_for(&base, &qt, &deps, "ferramenta", &[], "import QtQuick\n", None);
    assert_eq!((none, said, patched, needs), (Vec::new(), String::new(), String::new(), String::new()));

    // The bundle's own check (the cut's, after packing): each staging, laid out as the bundle holds
    // it, passes; a runtime missing a part, and a part without the library, each refused by name.
    let as_bundle = |staged: &Path, name: &str| -> PathBuf {
        let b = base.join("bundles").join(name);
        std::fs::create_dir_all(b.join("lib")).unwrap();
        assert!(Command::new("cp").arg("-r").arg(staged).arg(b.join("lib/qt")).status().unwrap().success());
        b
    };
    let b_web = as_bundle(&staged_web, "web");
    let b_plain = as_bundle(&base.join("janela/out/qt"), "plain");
    assert_eq!(bundle::webengine_faults(&b_web), Vec::<String>::new());
    assert_eq!(bundle::webengine_faults(&b_plain), Vec::<String>::new());
    std::fs::remove_file(b_web.join("lib/qt/resources/v8_context_snapshot.bin")).unwrap();
    std::fs::remove_file(b_web.join("lib/qt/translations/qtwebengine_locales/en-US.pak")).unwrap();
    assert_eq!(
        bundle::webengine_faults(&b_web),
        [
            "the bundle holds Qt WebEngine's library and no lib/qt/resources/v8_context_snapshot.bin, which its runtime needs",
            "the bundle holds Qt WebEngine's library and no lib/qt/translations/qtwebengine_locales/en-US.pak, its locales' fallback",
        ]
    );
    std::fs::create_dir_all(b_plain.join("lib/qt/libexec")).unwrap();
    std::fs::write(b_plain.join("lib/qt/libexec/QtWebEngineProcess"), "").unwrap();
    std::fs::create_dir_all(b_plain.join("lib/qt/translations/qtwebengine_locales")).unwrap();
    std::fs::write(b_plain.join("lib/qt/translations/qtwebengine_locales/en-US.pak"), "").unwrap();
    assert_eq!(
        bundle::webengine_faults(&b_plain),
        [
            "the bundle holds lib/qt/libexec/QtWebEngineProcess of Qt WebEngine's runtime, and no window it ships loads WebEngine",
            "the bundle holds lib/qt/translations/qtwebengine_locales/en-US.pak of Qt WebEngine's runtime, and no window it ships loads WebEngine",
        ]
    );
    // The tester machine reads whether a bundle carries it from the archive's listing.
    let dir = "veredas-2.0.0-x86_64-unknown-linux-gnu";
    assert!(bundle::carries_webengine(&format!("{dir}/\n{dir}/bin/veredas-oficina\n{dir}/lib/qt/libexec/QtWebEngineProcess\n"), dir));
    for listing in [format!("{dir}/\n{dir}/bin/veredas-oficina\n"), "other/lib/qt/libexec/QtWebEngineProcess\n".to_string(), format!("{dir}/lib/qt/libexec/QtWebEngineProcess.old\n"), format!("{dir}/lib/qt/libexec/\n")] {
        assert!(!bundle::carries_webengine(&listing, dir), "{listing}");
    }
}

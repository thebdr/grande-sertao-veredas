//! Oficina, the component (C-250): what cargo builds of it, with and without its window; that the
//! suite's default build carries the window through Oficina alone and the model needs no Qt; that
//! its members are core alone, without core's plant-facing
//! layers; that the bridge is one private seam; that the window that ships carries no test server;
//! and the window itself, opened and read through the driver.

mod common;

use std::collections::BTreeSet;
#[cfg(not(target_os = "linux"))]
use std::net::SocketAddr;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use common::Shell;
use serde_json::Value;
use sha2::{Digest, Sha256};

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn workspace_manifest() -> PathBuf {
    crate_dir().join("../../Cargo.toml")
}

fn cargo(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO")).args(args).output().expect("cargo runs");
    assert!(out.status.success(), "cargo {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).expect("UTF-8")
}

/// cargo's description of the workspace's own packages (`--no-deps`: its members, every one).
fn workspace() -> Value {
    let text = cargo(&["metadata", "--no-deps", "--format-version", "1", "--offline", "--manifest-path", workspace_manifest().to_str().expect("a UTF-8 path")]);
    serde_json::from_str(&text).expect("cargo's JSON")
}

/// The names of the workspace's members, as cargo states them, whatever they are called.
fn member_names() -> BTreeSet<String> {
    let meta = workspace();
    let ids: BTreeSet<&str> = meta["workspace_members"].as_array().expect("workspace_members").iter().map(|id| id.as_str().expect("an id")).collect();
    let names: BTreeSet<String> = meta["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .filter(|p| ids.contains(p["id"].as_str().expect("an id")))
        .map(|p| p["name"].as_str().expect("a name").to_string())
        .collect();
    assert_eq!(names.len(), ids.len(), "one name per member");
    names
}

fn package() -> Value {
    let meta = workspace();
    let manifest = crate_dir().join("Cargo.toml").canonicalize().expect("the manifest");
    meta["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .find(|p| Path::new(p["manifest_path"].as_str().expect("a path")).canonicalize().expect("a manifest") == manifest)
        .expect("veredas-oficina among the workspace's packages")
        .clone()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().expect("an array").iter().map(|s| s.as_str().expect("a string").to_string()).collect()
}

/// The packages `cargo tree` lists for `args` on every target cargo knows (Windows' dependencies
/// included, whichever host runs the test), by name, once each.
fn tree(args: &[&str]) -> BTreeSet<String> {
    let manifest = workspace_manifest();
    let mut all = vec!["tree", "--offline", "--locked", "--target", "all", "--prefix", "none", "--format", "{p}", "--manifest-path", manifest.to_str().expect("a UTF-8 path")];
    all.extend_from_slice(args);
    cargo(&all).lines().filter_map(|l| l.split_whitespace().next()).map(str::to_string).collect()
}

const QT: [&str; 4] = ["cxx-qt", "cxx-qt-lib", "cxx-qt-build", "cxx"];

#[test]
fn oficina_is_a_library_and_one_executable_its_window_behind_the_shell_feature() {
    let p = package();
    assert_eq!(p["name"], "veredas-oficina");
    assert_eq!(p["version"], "2.0.0-alpha.1");
    // GPL version 3 or later (Q35), the licence's text beside the manifest, unchanged.
    assert_eq!(p["license"], "GPL-3.0-or-later");
    assert!(p["license_file"].is_null(), "a licence file named: {}", p["license_file"]);
    // Unchanged: byte for byte the text the Free Software Foundation publishes (Debian's
    // `/usr/share/common-licenses/GPL-3`, its SHA-256 below), its lines ended LF everywhere
    // (`.gitattributes`); the length and the title say which text it is when it differs. A file of
    // its own: a link to a copy elsewhere (a system's, automake's) is no text a clone carries.
    let kind = std::fs::symlink_metadata(crate_dir().join("COPYING")).expect("COPYING beside the manifest").file_type();
    assert!(kind.is_file(), "COPYING a file of its own, not a link: {kind:?}");
    let copying = std::fs::read(crate_dir().join("COPYING")).expect("COPYING beside the manifest");
    assert_eq!(copying.len(), 35_149, "the GPL version 3 text's length");
    assert!(copying.starts_with(b"                    GNU GENERAL PUBLIC LICENSE\n                       Version 3, 29 June 2007\n"), "the GPL version 3's title");
    let sha256 = |bytes: &[u8]| Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
    const GPL3: &str = "3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986";
    assert_eq!(sha256(&copying), GPL3, "the GPL version 3 text, unchanged");
    // And in what a commit holds (git's index): a regular file, not a link, holding the same text,
    // so a clone and a release built from the tree carry it.
    let git = |args: &[&str]| {
        let out = Command::new("git").arg("-C").arg(crate_dir()).args(args).output().expect("git runs");
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        out.stdout
    };
    let staged = String::from_utf8(git(&["ls-files", "--stage", "--", "COPYING"])).expect("UTF-8");
    assert!(staged.starts_with("100644 ") && staged.trim_end().ends_with("\tCOPYING") && staged.lines().count() == 1, "COPYING kept by git as a regular file: {staged:?}");
    assert_eq!(sha256(&git(&["cat-file", "blob", ":./COPYING"])), GPL3, "the GPL version 3 text as git keeps it");
    assert_eq!(sha256(&git(&["cat-file", "--filters", ":./COPYING"])), GPL3, "the GPL version 3 text as a checkout writes it");
    // And as Git for Windows' default (`core.autocrlf` true) writes it: LF kept.
    assert_eq!(sha256(&git(&["-c", "core.autocrlf=true", "-c", "core.eol=crlf", "cat-file", "--filters", ":./COPYING"])), GPL3, "the GPL version 3 text as a checkout on Windows writes it");
    let mut targets: Vec<(String, String, Vec<String>)> = p["targets"]
        .as_array()
        .expect("targets")
        .iter()
        .map(|t| {
            let kinds = strings(&t["kind"]).join(",");
            let features = t.get("required-features").map(strings).unwrap_or_default();
            (kinds, t["name"].as_str().expect("a name").to_string(), features)
        })
        .collect();
    targets.sort();
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    // The tests: one for each file under `tests/`, and one that starts the window (it declares the
    // driver's module, `mod common;`) requires `driver`, one that does not requires nothing.
    let mut tests = Vec::new();
    for entry in std::fs::read_dir(crate_dir().join("tests")).expect("the tests' folder") {
        let path = entry.expect("an entry").path();
        if path.extension().is_some_and(|e| e == "rs") {
            let source = std::fs::read_to_string(&path).expect("a test's source");
            let drives = source.lines().any(|l| l.trim() == "mod common;");
            let name = path.file_stem().and_then(|n| n.to_str()).expect("a UTF-8 name").to_string();
            tests.push(("test".to_string(), name, if drives { s(&["driver"]) } else { vec![] }));
        }
    }
    assert!(tests.len() >= 3, "the tests' files: {tests:?}");
    let mut expected = vec![
        ("bin".to_string(), "veredas-oficina".to_string(), s(&["shell"])),
        ("custom-build".to_string(), "build-script-build".to_string(), vec![]),
        ("lib".to_string(), "veredas_oficina".to_string(), vec![]),
    ];
    expected.extend(tests);
    expected.sort();
    assert_eq!(targets, expected);
    for (name, drives) in [("component", true), ("tree", true), ("tree_model", false)] {
        assert!(targets.contains(&("test".to_string(), name.to_string(), if drives { s(&["driver"]) } else { vec![] })), "{name}: {targets:?}");
    }
    let features = p["features"].as_object().expect("features");
    let feature = |name: &str| strings(&features[name]);
    assert_eq!(features.len(), 3, "{features:?}");
    assert_eq!(feature("default"), s(&["shell"]), "the window built by default (Q370)");
    assert_eq!(feature("shell"), s(&["dep:cxx", "dep:cxx-qt", "dep:cxx-qt-lib", "dep:cxx-qt-build", "dep:veredas-portal", "dep:tokio"]));
    assert_eq!(feature("driver"), s(&["shell"]));
}

#[test]
fn the_suite_s_default_build_carries_the_window_through_oficina_alone_and_the_model_needs_no_qt() {
    // The suite's default build carries the window (Q370), Oficina's own default build too.
    let everyone = tree(&["--workspace", "-e", "normal,build,dev"]);
    let window = tree(&["-p", "veredas-oficina", "-e", "normal,build"]);
    for qt in QT {
        assert!(everyone.contains(qt), "{qt} missing from the suite's default build: {everyone:?}");
        assert!(window.contains(qt), "{qt} missing from Oficina's default build: {window:?}");
    }
    // Through Oficina alone: every member above a crate of the bridge is Oficina, the members being
    // those cargo names, a tool's of any name among them.
    let members = member_names();
    assert!(members.contains("veredas-oficina") && members.contains("leis"), "{members:?}");
    for qt in QT {
        let above = tree(&["--workspace", "-e", "normal,build,dev", "--invert", qt]);
        let reaching: Vec<&String> = above.iter().filter(|p| members.contains(*p)).collect();
        assert_eq!(reaching, [&"veredas-oficina".to_string()], "{qt} reached by another member: {above:?}");
    }
    // The model alone: no crate of the bridge, dev edges included.
    let model = tree(&["-p", "veredas-oficina", "--no-default-features", "-e", "normal,build,dev"]);
    assert!(model.contains("veredas-core"), "{model:?}");
    for qt in QT {
        assert!(!model.contains(qt), "{qt} in Oficina's model alone");
    }
}

#[test]
fn its_members_are_core_and_with_the_window_portal_s_client() {
    let p = package();
    let deps = p["dependencies"].as_array().expect("dependencies");
    let members: BTreeSet<String> = deps.iter().filter(|d| d["path"].is_string() && d["kind"].as_str() != Some("dev")).map(|d| d["name"].as_str().expect("a name").to_string()).collect();
    assert_eq!(members, BTreeSet::from(["veredas-core".to_string(), "veredas-portal".to_string()]));
    let names: BTreeSet<String> = deps.iter().map(|d| d["name"].as_str().expect("a name").to_string()).collect();
    assert!(!names.iter().any(|n| n.starts_with("veredas-") && n != "veredas-core" && n != "veredas-portal"), "{names:?}");
    let dep = |name: &str| deps.iter().find(|d| d["name"] == name && d["kind"].as_str() != Some("dev")).expect(name);
    // Core: the model's, without its default features (C-073's slim layer).
    assert_eq!((dep("veredas-core")["optional"].as_bool(), dep("veredas-core")["uses_default_features"].as_bool()), (Some(false), Some(false)));
    // Portal: the window's alone, its client and nothing else (no store, no engine, no server).
    let portal = dep("veredas-portal");
    assert_eq!((portal["optional"].as_bool(), portal["uses_default_features"].as_bool()), (Some(true), Some(false)));
    assert_eq!(strings(&portal["features"]), ["peer"]);
}

/// The model and its tests built and linked with the default features off, as a machine without Qt would build
/// them: a fresh build folder (every build script run again), the home folder an empty one (no
/// `~/.local/opt/Qt` to be found), no folder holding a qmake on `PATH`, no `LIBRARY_PATH` or
/// `LD_LIBRARY_PATH`, `QMAKE` naming no qmake and `OFICINA_DEPS` unset; cargo's and rustup's own
/// homes kept, and rustc named, so the toolchain is still found. On Linux the build runs inside
/// bubblewrap with Qt's installation (the one `QMAKE` names, and `~/.local/opt/Qt`) and the C++
/// libraries' folder each under an empty folder, so no path to them, however written, reaches
/// them; a look inside first finds each empty. Elsewhere (Windows) the environment alone.
#[test]
fn the_model_and_its_tests_build_with_no_qt() {
    let scratch = Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-qt");
    let _ = std::fs::remove_dir_all(&scratch);
    let home = scratch.join("home");
    std::fs::create_dir_all(&home).expect("an empty home");
    let user_home = PathBuf::from(std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).expect("a home"));
    let cargo_home = std::env::var_os("CARGO_HOME").map(PathBuf::from).unwrap_or_else(|| user_home.join(".cargo"));
    let rustup_home = std::env::var_os("RUSTUP_HOME").map(PathBuf::from).unwrap_or_else(|| user_home.join(".rustup"));
    let rustc = Path::new(env!("CARGO")).with_file_name(format!("rustc{}", std::env::consts::EXE_SUFFIX));
    let qmake_names = ["qmake", "qmake6", "qmake.exe", "qmake6.exe", "qmake.bat"];
    let path: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).filter(|d| !qmake_names.iter().any(|q| d.join(q).exists())).collect();
    let manifest = workspace_manifest();
    let mut build = if cfg!(target_os = "linux") {
        let qmake = PathBuf::from(std::env::var_os("QMAKE").expect("QMAKE naming Qt's qmake, in cargo's environment"));
        let prefix = qmake.parent().and_then(Path::parent).expect("Qt's installation").to_path_buf();
        let deps = std::env::var_os("OFICINA_DEPS").map(PathBuf::from).unwrap_or_else(|| user_home.join(".local").join("opt").join("oficina-deps"));
        let mut hidden = vec![prefix, deps];
        // The default places too, wherever `QMAKE` and `OFICINA_DEPS` point.
        for default in [user_home.join(".local").join("opt").join("Qt"), user_home.join(".local").join("opt").join("oficina-deps")] {
            if default.is_dir() && !hidden.contains(&default) {
                hidden.push(default);
            }
        }
        for d in &hidden {
            assert!(d.is_dir(), "{} to hide", d.display());
        }
        // A folder inside another hidden one goes with it (an empty folder over the outer).
        let outer: Vec<PathBuf> = hidden.iter().filter(|d| !hidden.iter().any(|o| o != *d && d.starts_with(o))).cloned().collect();
        let hidden = outer;
        let sandbox = || {
            let mut c = Command::new("bwrap");
            c.args(["--dev-bind", "/", "/", "--die-with-parent"]);
            for d in &hidden {
                c.arg("--tmpfs").arg(d);
            }
            c.arg("--");
            c
        };
        let look = sandbox().arg("find").args(&hidden).args(["-mindepth", "1"]).output().expect("bubblewrap (bwrap) runs the no-Qt build on Linux");
        assert!(look.status.success(), "the look inside: {}", String::from_utf8_lossy(&look.stderr));
        assert_eq!(String::from_utf8_lossy(&look.stdout), "", "Qt and the C++ libraries hidden inside");
        let mut c = sandbox();
        c.arg(env!("CARGO"));
        c
    } else {
        Command::new(env!("CARGO"))
    };
    let out = build
        .args(["build", "--offline", "--locked", "-p", "veredas-oficina", "--no-default-features", "--lib", "--tests", "--manifest-path", manifest.to_str().expect("a UTF-8 path")])
        .env("CARGO_TARGET_DIR", scratch.join("target"))
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("CARGO_HOME", &cargo_home)
        .env("RUSTUP_HOME", &rustup_home)
        .env("RUSTC", &rustc)
        .env("PATH", std::env::join_paths(path).expect("a PATH"))
        .env("QMAKE", home.join("no-such-qmake"))
        .env_remove("OFICINA_DEPS")
        .env_remove("LIBRARY_PATH")
        .env_remove("LD_LIBRARY_PATH")
        .output()
        .expect("cargo runs");
    assert!(out.status.success(), "the model's build with no Qt: {}", String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(&scratch);
}

/// Core without its default features (C-073): its header reader, and no crate of a plant's stack in
/// Oficina's own graph, the window's included.
#[test]
fn its_own_graph_holds_no_engine_and_the_model_no_plant_stack() {
    // The model alone: core, and no crate of a plant's stack.
    const PLANT: [&str; 8] = ["veredas-portal", "tokio", "async-opcua-client", "async-opcua-types", "socket2", "regex", "chrono", "duckdb"];
    let model = tree(&["-p", "veredas-oficina", "-e", "normal,build", "--no-default-features"]);
    assert!(model.contains("veredas-core"), "{model:?}");
    for crate_ in PLANT {
        assert!(!model.contains(crate_), "{crate_} in the model's graph: {model:?}");
    }
    // The window, and with the driver: portal's client, never the engine or portal's server. The
    // driver's window is read as the tests build it, its dev edges with it (a dev-dependency's
    // features join the build of the window the tests start).
    const ENGINE: [&str; 4] = ["duckdb", "libduckdb-sys", "axum", "tokio-stream"];
    for (features, edges) in [(&[][..], "normal,build"), (&["--features", "driver"][..], "normal,build"), (&["--features", "driver"][..], "normal,build,dev")] {
        let mut args = vec!["-p", "veredas-oficina", "-e", edges];
        args.extend_from_slice(features);
        let graph = tree(&args);
        assert!(graph.contains("veredas-core") && graph.contains("veredas-portal"), "{graph:?}");
        for crate_ in ENGINE {
            assert!(!graph.contains(crate_), "{crate_} in Oficina's graph with {features:?}, {edges}: {graph:?}");
        }
    }
}

/// One private seam: the bridge (cxx and cxx-qt) is named only in the files under `src/shell/`;
/// the library declares that module without `pub`, and no file outside the seam names it but the
/// library's one `pub use shell::run;`; the seam re-exports nothing (`pub use`) and declares its
/// modules without `pub`, so the library's public items are the model's and `run`. A reading of the
/// sources, against accidents: a name built by a macro is outside it.
#[test]
fn the_bridge_is_one_private_seam() {
    fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                rust_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let src = crate_dir().join("src");
    let seam = src.join("shell");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let mut bridges = BTreeSet::new();
    // Any identifier beginning `cxx` (cxx, cxx_qt, cxx_qt_lib…), its comments set aside.
    fn names_bridge(text: &str) -> bool {
        let code: String = text.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
        let ident = |c: char| c.is_alphanumeric() || c == '_';
        code.match_indices("cxx").any(|(i, _)| !code[..i].chars().next_back().is_some_and(ident))
    }
    for file in &files {
        let text = std::fs::read_to_string(file).expect("a source");
        let names_bridge = names_bridge(&text);
        if file.starts_with(&seam) {
            if text.contains("#[cxx_qt::bridge]") {
                bridges.insert(file.strip_prefix(&seam).expect("inside the seam").display().to_string());
            }
            for line in text.lines().map(str::trim) {
                assert!(!(line.starts_with("pub use") || line.starts_with("pub(crate) use") || line.starts_with("pub(super) use")), "{}: the seam re-exports: {line}", file.display());
            }
        } else {
            assert!(!names_bridge, "{}: the bridge named outside the seam", file.display());
            let naming: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.starts_with("//") && l.contains("shell::")).collect();
            let allowed: &[&str] = if *file == src.join("lib.rs") { &["pub use shell::run;"] } else { &[] };
            assert_eq!(naming, allowed, "{}: the seam named outside it", file.display());
        }
    }
    // The bridges are the seam's: the start's and the tree's among them, and any a surface brings.
    assert!(bridges.contains("glue.rs") && bridges.contains("tree.rs"), "the seam's bridges: {bridges:?}");
    let lib = std::fs::read_to_string(src.join("lib.rs")).expect("lib.rs");
    let declared: Vec<&str> = lib.lines().map(str::trim).filter(|l| l.contains("mod shell")).collect();
    assert_eq!(declared, ["mod shell;"], "the seam declared without `pub`");
    // Every module mod.rs declares, `;` or inline, without `pub`.
    let seam_mod = std::fs::read_to_string(seam.join("mod.rs")).expect("shell/mod.rs");
    for line in seam_mod.lines().map(str::trim).filter(|l| l.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|w| w == "mod")) {
        assert!(!line.starts_with("pub"), "a module of the seam made public: {line}");
    }
    // Nothing the seam writes is public through the model either: no macro exported from the
    // library, and no `impl` in the seam of a type the model declares (an inherent method or a
    // trait's would be public through that type).
    let model_types: BTreeSet<String> = files
        .iter()
        .filter(|f| !f.starts_with(&seam))
        .flat_map(|f| {
            let text = std::fs::read_to_string(f).expect("a source");
            text.lines()
                .map(str::trim)
                .filter_map(|l| ["pub struct ", "pub enum ", "pub type ", "pub trait ", "pub union "].iter().find_map(|k| l.strip_prefix(k)))
                .map(|rest| rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect::<String>())
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(model_types.contains("Tree") && model_types.contains("Entry"), "the model's types read: {model_types:?}");
    for file in &files {
        let code: String = std::fs::read_to_string(file).expect("a source").lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
        assert!(!code.contains("macro_export"), "{}: a macro exported from the library", file.display());
        if !file.starts_with(&seam) {
            continue;
        }
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        for (at, _) in code.match_indices("impl").filter(|(i, _)| !word(code[..*i].chars().next_back()) && !word(code[i + 4..].chars().next())) {
            let head = &code[at..];
            let head = &head[..head.find(['{', ';']).unwrap_or(head.len())];
            let named: Vec<&str> = head.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| model_types.contains(*w)).collect();
            assert!(named.is_empty(), "{}: the seam implements for the model's {named:?}: {}", file.display(), head.trim());
        }
    }
}

/// Whether `bytes` hold `name`.
fn holds(bytes: &[u8], name: &[u8]) -> bool {
    bytes.windows(name.len()).any(|w| w == name)
}

/// What the build script reads of its environment, by name: Qt's qmake, the C++ libraries' place,
/// the home folder for its default, the target's system, and cargo's output folder (where the
/// formats' descriptions are listed for the library, C-258); `driver` bound once, to the
/// compiler's word on the feature, and named elsewhere only by the blocks it opens. A reading,
/// against accidents: a name computed at run time is outside it.
#[test]
fn the_build_script_reads_its_environment_by_name_and_the_driver_from_the_compiler() {
    let text = std::fs::read_to_string(crate_dir().join("build.rs")).expect("build.rs");
    let code: String = text.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
    let allowed = ["QMAKE", "OFICINA_DEPS", "HOME", "USERPROFILE", "CARGO_CFG_TARGET_OS", "OUT_DIR"];
    for call in ["var(", "var_os("] {
        for (at, _) in code.match_indices(call) {
            let rest = &code[at + call.len()..];
            let name = rest.strip_prefix('"').and_then(|r| r.split('"').next()).unwrap_or_else(|| panic!("an environment variable not named by a literal: {}", &code[at..(at + 60).min(code.len())]));
            assert!(allowed.contains(&name), "the build script reads {name}");
        }
    }
    for refused in ["vars()", "vars_os()", "env!(", "option_env!("] {
        assert!(!code.contains(refused), "the build script reads its environment through {refused}");
    }
    let binding = "let driver = cfg!(feature = \"driver\");";
    assert_eq!(code.matches(binding).count(), 1, "driver bound to the compiler's word");
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let words = code.match_indices("driver").filter(|(i, _)| !word(code[..*i].chars().next_back()) && !word(code[i + 6..].chars().next())).count();
    assert_eq!(words, 2 + code.matches("if driver {").count(), "driver named only in its binding and the blocks it opens");
}

/// What ships carries no test server: the window built as the release tool builds it (`--release
/// --locked --offline -p veredas-oficina --bins --features veredas-oficina/shell`, the default
/// features with them: the window without the driver), into a build folder of its own and with the
/// environment set against it (cargo's variable for the driver feature, the driver's port), holds
/// no name of Spix's or AnyRPC's, where the driver's executable does; started with a port named,
/// it stays up and listens on no TCP port (read from `/proc` on Linux; elsewhere the port named
/// refuses). The executable a former run left is removed
/// first, so the one read is this build's. The first build of that folder takes minutes.
#[test]
fn the_window_that_ships_carries_no_test_server() {
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("shipped");
    let exe = target.join("release").join(format!("veredas-oficina{}", std::env::consts::EXE_SUFFIX));
    match std::fs::remove_file(&exe) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => panic!("a former run's executable not removed: {e}"),
    }
    let manifest = workspace_manifest();
    let out = Command::new(env!("CARGO"))
        .args(["build", "--release", "--offline", "--locked", "-p", "veredas-oficina", "--bins", "--features", "veredas-oficina/shell", "--manifest-path", manifest.to_str().expect("a UTF-8 path")])
        .env("CARGO_TARGET_DIR", &target)
        .env("CARGO_FEATURE_DRIVER", "1")
        .env("OFICINA_SPIX_PORT", "1")
        .output()
        .expect("cargo runs");
    assert!(out.status.success(), "the window as it ships: {}", String::from_utf8_lossy(&out.stderr));
    let shipped = std::fs::read(&exe).expect("the executable that ships");
    let driven = std::fs::read(env!("CARGO_BIN_EXE_veredas-oficina")).expect("the driver's executable");
    for name in [&b"spix"[..], b"Spix", b"AnyRpc", b"OFICINA_SPIX_PORT"] {
        assert!(!holds(&shipped, name), "{} in what ships", String::from_utf8_lossy(name));
    }
    assert!(holds(&driven, b"spix") && holds(&driven, b"OFICINA_SPIX_PORT"), "the reading finds Spix where it is");

    let port = TcpListener::bind("127.0.0.1:0").expect("a port").local_addr().expect("its address").port();
    let platform = std::env::var("OFICINA_TEST_PLATFORM").unwrap_or_else(|_| "offscreen".to_string());
    let mut child = Command::new(&exe)
        .env("QT_QPA_PLATFORM", platform)
        .env("OFICINA_SPIX_PORT", port.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the window that ships starts");
    std::thread::sleep(Duration::from_secs(3));
    let running = child.try_wait().expect("its state").is_none();
    // On Linux, read from `/proc`: the window listens on no TCP port at all. (A probe of the port
    // named could meet another process that took it meanwhile, under the suite's load: it did,
    // 2026-12-10.) Elsewhere, the port named refuses.
    #[cfg(target_os = "linux")]
    let listens: Vec<String> = listening(child.id());
    #[cfg(not(target_os = "linux"))]
    let listens: Vec<String> = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_secs(1)).map(|_| port.to_string()).into_iter().collect();
    let _ = child.kill();
    let _ = child.wait();
    assert!(running, "the window that ships stayed up");
    assert!(listens.is_empty(), "the window that ships listens: {listens:?}");
}

/// The TCP sockets `pid` listens on, read from `/proc` (Linux), each with the descriptor that
/// holds it: its sockets' inodes against the listening rows (state `0A`) of `/proc/net/tcp` and
/// `tcp6`.
#[cfg(target_os = "linux")]
fn listening_held(pid: u32) -> Vec<(u32, String)> {
    held(pid, "0A")
}

/// The TCP sockets `pid` holds in `state` (`0A` listening, `01` connected), read from `/proc`
/// (Linux), each with the descriptor that holds it.
#[cfg(target_os = "linux")]
fn held(pid: u32, state: &str) -> Vec<(u32, String)> {
    let sockets: Vec<(u32, String)> = std::fs::read_dir(format!("/proc/{pid}/fd"))
        .expect("the process's descriptors")
        .filter_map(|e| {
            let e = e.ok()?;
            let fd = e.file_name().to_str()?.parse().ok()?;
            let link = std::fs::read_link(e.path()).ok()?;
            Some((fd, link.to_str()?.strip_prefix("socket:[")?.strip_suffix(']')?.to_string()))
        })
        .collect();
    ["/proc/net/tcp", "/proc/net/tcp6"]
        .iter()
        .flat_map(|t| std::fs::read_to_string(t).expect("the TCP table").lines().skip(1).map(str::to_string).collect::<Vec<_>>())
        .filter_map(|row| {
            let f: Vec<&str> = row.split_whitespace().collect();
            let (fd, _) = sockets.iter().find(|(_, inode)| f.len() > 9 && f[3] == state && inode == f[9])?;
            Some((*fd, row.clone()))
        })
        .collect()
}

/// Whether descriptor `fd` of `pid` is closed on exec (`O_CLOEXEC` in its flags, `/proc`'s
/// `fdinfo`, Linux): a process `pid` starts does not get it.
#[cfg(target_os = "linux")]
fn closed_on_exec(pid: u32, fd: u32) -> bool {
    let info = std::fs::read_to_string(format!("/proc/{pid}/fdinfo/{fd}")).expect("the descriptor's flags");
    let flags = info.lines().find_map(|l| l.strip_prefix("flags:")).expect("its flags line").trim();
    u32::from_str_radix(flags, 8).expect("octal flags") & 0o2_000_000 != 0
}

/// [`listening_held`], the rows alone.
#[cfg(target_os = "linux")]
fn listening(pid: u32) -> Vec<String> {
    listening_held(pid).into_iter().map(|(_, row)| row).collect()
}

/// The driver serves only when `OFICINA_SPIX_PORT` names a port, ASCII decimal digits alone from 0
/// (a port the system chooses, the tests' own) to 65535: the driver's own executable started with
/// the variable unset, empty, below 0, above 65535 (which would wrap to a port of the system's
/// choosing or another one), written in hexadecimal, signed, with a blank, in other digits than
/// ASCII's, and not a number stays up and listens on no TCP port (read from `/proc` on Linux;
/// elsewhere Spix's own default port, 9000, and 4321, where the tried values would land, refuse).
#[test]
fn the_driver_listens_only_on_a_port_named() {
    let platform = std::env::var("OFICINA_TEST_PLATFORM").unwrap_or_else(|_| "offscreen".to_string());
    // A port followed by anything (`4321x`, `4321.5`, `4321 x`) names none either: a reader that
    // takes a decimal prefix would open 4321. Nor does a negative number that wraps to 4321 under
    // unsigned negation (strtoul's and stoul's way), on 64 bits and on 32 (Windows' `long`), nor a
    // sign or a blank a number reader skips, nor Arabic-Indic digits a Unicode reader takes.
    let values = [None, Some(""), Some("-1"), Some("65536"), Some("70000"), Some("0x10E1"), Some("4321x"), Some("4321.5"), Some("4321 x"), Some("-18446744073709547295"), Some("-4294962975"), Some("+4321"), Some(" 4321"), Some("4321 "), Some("\u{664}\u{663}\u{662}\u{661}"), Some("not-a-port")];
    for value in values {
        let mut command = Command::new(env!("CARGO_BIN_EXE_veredas-oficina"));
        command.env("QT_QPA_PLATFORM", &platform).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        match value {
            None => command.env_remove("OFICINA_SPIX_PORT"),
            Some(v) => command.env("OFICINA_SPIX_PORT", v),
        };
        let mut child = command.spawn().expect("the driver's executable starts");
        std::thread::sleep(Duration::from_secs(3));
        let running = child.try_wait().expect("its state").is_none();
        #[cfg(target_os = "linux")]
        let listens = listening(child.id());
        #[cfg(not(target_os = "linux"))]
        let listens: Vec<String> = [9000u16, 4321]
            .into_iter()
            .filter(|port| TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], *port)), Duration::from_secs(1)).is_ok())
            .map(|port| port.to_string())
            .collect();
        let _ = child.kill();
        let _ = child.wait();
        assert!(running, "the driver's executable stayed up with OFICINA_SPIX_PORT {value:?}");
        assert!(listens.is_empty(), "the driver listens with OFICINA_SPIX_PORT {value:?}: {listens:?}");
    }
}

/// Started as every test starts it (`OFICINA_SPIX_PORT` 0), the driver listens on a port the
/// system chose, holds it from its start, and says it on its error output; the harness speaks to
/// that port. On Linux, read from `/proc`: the window's one listening socket is bound to 127.0.0.1
/// at the port said, no other interface, and its listening socket and a connection it accepted
/// (held open mid-request) are closed on exec, so no host the window starts holds them. Elsewhere,
/// the port said answers.
#[test]
fn the_driver_listens_on_loopback_alone_at_the_port_it_says() {
    let shell = Shell::start(&[], &[]);
    assert_eq!(common::said_port(&shell.log_text()), Some(shell.port()), "the port said is the one spoken to");
    shell.expect("oficina", "title", &"Oficina", "");
    #[cfg(target_os = "linux")]
    {
        let local: Vec<String> = listening(shell.pid()).iter().filter_map(|row| row.split_whitespace().nth(1).map(str::to_string)).collect();
        assert_eq!(local, [format!("0100007F:{:04X}", shell.port())], "the window listens on 127.0.0.1 at the port it said, alone");
        let (listener, _) = listening_held(shell.pid()).into_iter().next().expect("its listening socket");
        assert!(closed_on_exec(shell.pid(), listener), "the listening socket is closed on exec");
        use std::io::Write;
        // A request's head sent and its body not: the server holds the connection, waiting.
        let mut client = TcpStream::connect(("127.0.0.1", shell.port())).expect("a connection");
        write!(client, "POST /RPC2 HTTP/1.1\r\nContent-Length: 10\r\n\r\n").expect("a head");
        let local = format!("0100007F:{:04X}", shell.port());
        let until = std::time::Instant::now() + Duration::from_secs(10);
        let accepted = loop {
            let found: Vec<u32> = held(shell.pid(), "01").into_iter().filter(|(_, row)| row.split_whitespace().nth(1) == Some(local.as_str())).map(|(fd, _)| fd).collect();
            if let Some(fd) = found.first() {
                break *fd;
            }
            assert!(std::time::Instant::now() < until, "the connection never accepted");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(closed_on_exec(shell.pid(), accepted), "an accepted connection is closed on exec");
        drop(client);
        shell.expect("oficina", "title", &"Oficina", "the window answers after a client gone mid-request");
    }
}

/// A port named that another process holds is refused in words before anything is served: the
/// window ends at once with 69 (EX_UNAVAILABLE), saying it cannot listen there and why, and says
/// no port it listens on. AnyRPC's server, the driver's before, went on with no socket and ended
/// the window by SIGABRT in `select` (glibc's `bit out of range 0 - FD_SETSIZE`): four window tests
/// met it under the suite's load, another test's window having taken the port first.
#[test]
fn a_port_the_driver_cannot_hold_ends_the_window_in_words() {
    let holder = TcpListener::bind("127.0.0.1:0").expect("a port held");
    let port = holder.local_addr().expect("its address").port();
    refused_on(&port.to_string(), port);
    drop(holder);
}

/// The port rule's bound and its zeros: `65535` and a port written with leading zeros are taken as
/// those ports. Each held first (by a listener of the test's, or already by another process), the
/// window ends with 69 naming that port, where a value refused would serve nothing and say nothing.
#[test]
fn the_highest_port_and_a_port_with_leading_zeros_are_ports() {
    // Held by the test, or by another process already: either way the window cannot hold it.
    let top = TcpListener::bind("127.0.0.1:65535");
    if let Err(e) = &top {
        assert_eq!(e.kind(), std::io::ErrorKind::AddrInUse, "port 65535: {e}");
    }
    refused_on("65535", 65535);
    refused_on("065535", 65535);
    drop(top);
    let holder = TcpListener::bind("127.0.0.1:0").expect("a port held");
    let port = holder.local_addr().expect("its address").port();
    refused_on(&format!("000{port}"), port);
    drop(holder);
}

/// The driver's executable started with `OFICINA_SPIX_PORT` set to `value`, `port` held by another
/// process: it ends within 30 s with 69, saying it cannot listen on that port, and says no port it
/// listens on.
fn refused_on(value: &str, port: u16) {
    let log = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("veredas-oficina-held-{}-{value}.log", std::process::id()));
    let out = std::fs::File::create(&log).expect("the log");
    let platform = std::env::var("OFICINA_TEST_PLATFORM").unwrap_or_else(|_| "offscreen".to_string());
    let mut child = Command::new(env!("CARGO_BIN_EXE_veredas-oficina"))
        .env("QT_QPA_PLATFORM", platform)
        .env("OFICINA_SPIX_PORT", value)
        .stdin(Stdio::null())
        .stdout(out.try_clone().expect("the log"))
        .stderr(out)
        .spawn()
        .expect("the driver's executable starts");
    let until = std::time::Instant::now() + Duration::from_secs(30);
    let status = loop {
        if let Some(status) = child.try_wait().expect("its state") {
            break status;
        }
        if std::time::Instant::now() >= until {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the window stayed up on a port it cannot hold ({value:?}); its log:\n{}", std::fs::read_to_string(&log).unwrap_or_default());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let text = std::fs::read_to_string(&log).expect("its log");
    assert_eq!(status.code(), Some(69), "{value:?}: the window's end: {status}; its log:\n{text}");
    let said = format!("Oficina's test server cannot listen on 127.0.0.1:{port}: ");
    assert!(text.contains(&said), "{value:?}: the window says why it ends; its log:\n{text}");
    assert_eq!(common::said_port(&text), None, "{value:?}: no port said to listen on");
}

/// The driver past the bound AnyRPC's `select` had, FD_SETSIZE (1024 descriptors): the window
/// started with its descriptors 3 to 1100 taken (bash opens them, then becomes the window), so its
/// listening socket and every connection it accepts are numbered past 1024. It answers call after
/// call, and its listening socket, read from `/proc`, is held by a descriptor past 1024. Linux.
#[cfg(target_os = "linux")]
#[test]
fn the_driver_answers_with_its_sockets_past_fd_setsize() {
    let mut command = Command::new("bash");
    command.args([
        "-c",
        "if [ \"$(ulimit -n)\" != unlimited ] && [ \"$(ulimit -n)\" -lt 1200 ]; then ulimit -n 1200; fi; \
         for ((i = 3; i <= 1100; i++)); do eval \"exec $i</dev/null\"; done; exec \"$@\"",
        "bash",
        env!("CARGO_BIN_EXE_veredas-oficina"),
    ]);
    let shell = Shell::start_command(command, &[], &[], &[]);
    for _ in 0..20 {
        shell.expect("oficina", "title", &"Oficina", "");
    }
    let held: Vec<u32> = listening_held(shell.pid()).into_iter().map(|(fd, _)| fd).collect();
    assert_eq!(held.len(), 1, "one listening socket: {held:?}");
    assert!(held[0] > 1024, "the listening socket is held past FD_SETSIZE: descriptor {}", held[0]);
    assert!(shell.errors().is_empty(), "Spix's errors: {:?}", shell.errors());
}

/// The window tests assert no value read once: an assertion macro (`assert!`, `assert_eq!`,
/// `assert_ne!`, `debug_assert…` among them) in a test of the window judges nothing read of the
/// window (in its condition, or the values it compares; its message may read for diagnosis): no
/// `.property(`, `.visible(`, `.rows(`, `.invoke(` (a query is asserted through `expect_answer`; a
/// function that acts through `act`), `.call(`, `.try_call(`, `Shell::…(`, and no call to a function
/// or closure of the same file whose body reads the window, itself or through another. The driver
/// answers an action before its effect has landed, so a single read straight after can see the
/// value before it (C-250's evidence, "Read once, the class swept"); the tests wait instead
/// (`Shell::expect`, `expect_shown`, `expect_together`, `expect_answer`, `expect_value`,
/// `eventually`, `wait_until`). A reading of the sources, comments, strings and character literals
/// blanked; a generic's commas held inside its brackets. What it cannot see: a read kept in a
/// variable and asserted after, a macro of the tests' own, `if … { panic!(…) }`.
#[test]
fn the_window_tests_assert_no_value_read_once() {
    const READS: [&str; 7] = [".property(", ".visible(", ".rows(", ".invoke(", ".call(", ".try_call(", "Shell::"];
    let mut found = Vec::new();
    let mut files = 0;
    for (path, text) in window_tests() {
        files += 1;
        let code = blanked(&text, true);
        // The file's helpers that read the window: functions and closures, to a fixed point.
        let helpers = helpers_of(&code);
        let mut reading: BTreeSet<String> = BTreeSet::new();
        loop {
            let before = reading.len();
            for (name, body) in &helpers {
                if READS.iter().any(|r| body.contains(r)) || reading.iter().any(|h| calls(body, h)) {
                    reading.insert(name.clone());
                }
            }
            if reading.len() == before {
                break;
            }
        }
        let mut at = 0;
        while let Some((rel, len, judged)) = ["assert!(", "assert_eq!(", "assert_ne!("].iter().filter_map(|m| code[at..].find(m).map(|i| (i, m.len(), if *m == "assert!(" { 1 } else { 2 }))).min() {
            let open = at + rel + len - 1;
            let args = judged_args(&code, open, judged);
            let named = reading.iter().find(|h| calls(&args, h));
            if READS.iter().any(|r| args.contains(r)) || named.is_some() {
                let line = code[..open].matches('\n').count() + 1;
                let through = named.map(|h| format!(" (through {h})")).unwrap_or_default();
                found.push(format!("{}:{line}{through}: {}", path.file_name().and_then(|n| n.to_str()).unwrap_or("?"), args.split_whitespace().collect::<Vec<_>>().join(" ")));
            }
            at = open + 1;
        }
    }
    assert!(files >= 10, "the window tests read: {files}");
    assert!(found.is_empty(), "assertions on a value read once from the window (wait for it instead):\n{}", found.join("\n"));
}

/// The window tests act through the harness alone: no test of the window sends one of Spix's actions
/// (a click, a key, typed text, a drag or a drop) through `call`, `try_call` or `Shell::…` itself,
/// nor names a method of Spix's there by anything but a plain string (a constant, a variable or a
/// computed name refused, since what it names cannot be read); they use `Shell::click`,
/// `click_with`, `key` and `type_text`, which wait until the target is ready (`Shell::ready`): an
/// action sent once to a target not yet ready is lost and no wait after it brings it back (C-250's
/// evidence, "Sent before ready, the other half"). A reading of the sources, comments blanked, a
/// call read across its lines. What it cannot see: a pane's own QML function called through
/// `invoke` or `act`, which acts on the model and not through the pointer.
#[test]
fn the_window_tests_act_through_the_harness_alone() {
    let actions = ["mouseClick", "mouseClickWithButton", "mouseClickWithOffset", "mouseClickWithProportion", "enterKey", "inputText", "mouseBeginDrag", "mouseEndDrag", "mouseDropUrls"];
    let mut found = Vec::new();
    let mut files = 0;
    for (path, text) in window_tests() {
        files += 1;
        // Calls found where no string is, their names read from the same places of the text with its
        // strings kept.
        let code = blanked(&text, true);
        let named = blanked(&text, false);
        let file = path.file_name().and_then(|f| f.to_str()).unwrap_or("?").to_string();
        for call in [".call(", ".try_call(", "Shell::call(", "Shell::try_call("] {
            let mut at = 0;
            while let Some(rel) = code[at..].find(call) {
                let open = at + rel + call.len();
                let line = code[..open].matches('\n').count() + 1;
                let rest = named[open..].trim_start();
                // `Shell::call(&shell, "…")`: the name is the second argument.
                let rest = if call.starts_with("Shell::") { rest.split_once(',').map_or("", |(_, r)| r.trim_start()) } else { rest };
                let raw = rest.strip_prefix('r').map(|r| r.trim_start_matches('#'));
                match rest.strip_prefix('"').or(raw.and_then(|r| r.strip_prefix('"'))).and_then(|r| r.split('"').next()) {
                    Some(name) if actions.contains(&name) => found.push(format!("{file}:{line}: {name}")),
                    Some(_) => {}
                    None => found.push(format!("{file}:{line}: a method named by no plain string")),
                }
                at = open;
            }
        }
    }
    assert!(files >= 10, "the window tests read: {files}");
    assert!(found.is_empty(), "actions sent around the harness (use Shell::click, click_with, key, type_text):\n{}", found.join("\n"));
}

/// Every test file of the window (those that declare the driver's module), with its text.
fn window_tests() -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(crate_dir().join("tests")).expect("tests/") {
        let path = entry.expect("an entry").path();
        if let Ok(text) = std::fs::read_to_string(&path)
            && path.extension().is_some_and(|x| x == "rs")
            && text.contains("mod common;")
        {
            out.push((path, text));
        }
    }
    out
}

/// Whether `code` calls `name` (a function or a closure of that name, not a method of another).
fn calls(code: &str, name: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(&format!("{name}(")).any(|(i, _)| !code[..i].chars().next_back().is_some_and(|c| word(c) || c == '.' || c == ':'))
}

/// The functions (`fn name(…) { … }`) and the closures (`let name = |…| …;`) of `code`, each with
/// its body.
fn helpers_of(code: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let ident = |s: &str| s.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect::<String>();
    for (i, _) in code.match_indices("fn ") {
        if code[..i].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        let name = ident(&code[i + 3..]);
        if let Some(open) = code[i..].find('{').map(|o| i + o) {
            out.push((name, balanced(code, open)));
        }
    }
    for (i, _) in code.match_indices("let ") {
        let name = ident(&code[i + 4..]);
        let rest = code[i + 4 + name.len()..].trim_start();
        if let Some(after) = rest.strip_prefix('=').map(str::trim_start).filter(|r| r.starts_with('|') || r.starts_with("move |")) {
            let start = code.len() - after.len();
            let end = statement_end(code, start);
            out.push((name, code[start..end].to_string()));
        }
    }
    out
}

/// The text from the bracket at `open` to its match, both included.
fn balanced(code: &str, open: usize) -> String {
    let mut depth = 0usize;
    for (i, c) in code[open..].char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return code[open..=open + i].to_string();
                }
            }
            _ => {}
        }
    }
    code[open..].to_string()
}

/// Where the statement from `start` ends: its `;` outside every bracket.
fn statement_end(code: &str, start: usize) -> usize {
    let mut depth = 0i32;
    for (i, c) in code[start..].char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ';' if depth <= 0 => return start + i,
            _ => {}
        }
        if depth < 0 {
            return start + i;
        }
    }
    code.len()
}

/// What an assertion macro opened at `open` judges: its first argument (`assert!`) or its first two
/// (the others), a generic's commas (`::<A, B>`) held inside its brackets.
fn judged_args(code: &str, open: usize, judged: usize) -> String {
    let b = code.as_bytes();
    let (mut depth, mut angles) = (0usize, 0usize);
    let mut ends = Vec::new();
    let mut i = open;
    while i < b.len() {
        match b[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    ends.push(i);
                    break;
                }
            }
            b'<' if i >= 2 && &b[i - 2..i] == b"::" => angles += 1,
            b'>' if angles > 0 => angles -= 1,
            b',' if depth == 1 && angles == 0 => ends.push(i),
            _ => {}
        }
        i += 1;
    }
    let end = ends.get(judged - 1).or(ends.last()).copied().unwrap_or(open);
    code[open + 1..end.max(open + 1)].to_string()
}

/// `text` with its comments blanked, and its strings, raw strings and character literals too when
/// `strings` (each of their characters a space, line breaks kept), so that what is left is code at
/// the same places.
fn blanked(text: &str, strings: bool) -> String {
    let c: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    // A character blanked as as many spaces as its bytes, so that the text keeps its places.
    let blank = |out: &mut String, ch: char| {
        if ch == '\n' {
            out.push('\n');
        } else {
            out.extend(std::iter::repeat_n(' ', ch.len_utf8()));
        }
    };
    let mut i = 0;
    while i < c.len() {
        let rest = |k: usize| c.get(i + k).copied();
        if c[i] == '/' && rest(1) == Some('/') {
            while i < c.len() && c[i] != '\n' {
                blank(&mut out, c[i]);
                i += 1;
            }
        } else if c[i] == '"' || (c[i] == 'r' && matches!(rest(1), Some('"' | '#')) && (i == 0 || !(c[i - 1].is_alphanumeric() || c[i - 1] == '_'))) {
            let raw = c[i] == 'r';
            let hashes = if raw { c[i + 1..].iter().take_while(|h| **h == '#').count() } else { 0 };
            let mut j = i + if raw { 1 + hashes + 1 } else { 1 };
            loop {
                if j >= c.len() {
                    break;
                }
                if !raw && c[j] == '\\' {
                    j += 2;
                    continue;
                }
                if c[j] == '"' && c[j + 1..].iter().take(hashes).filter(|h| **h == '#').count() == hashes {
                    j += 1 + hashes;
                    break;
                }
                j += 1;
            }
            for ch in &c[i..j.min(c.len())] {
                if strings { blank(&mut out, *ch) } else { out.push(*ch) }
            }
            i = j;
        } else if c[i] == '\'' && (rest(2) == Some('\'') || (rest(1) == Some('\\') && rest(3) == Some('\''))) {
            let j = i + if rest(1) == Some('\\') { 4 } else { 3 };
            for ch in &c[i..j] {
                if strings { blank(&mut out, *ch) } else { out.push(*ch) }
            }
            i = j;
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out
}

/// The whole window as it draws now: Spix's screenshot, written by Qt as a binary PPM (its pixels
/// as plain RGB, by the file's extension) when Spix gets to the request, read once it is whole.
struct Shot {
    rgb: Vec<u8>,
}

impl Shot {
    /// How many of its pixels are exactly `colour` (`#rrggbb`).
    fn count(&self, colour: &str) -> usize {
        let hex = colour.strip_prefix('#').filter(|h| h.len() == 6).unwrap_or_else(|| panic!("a colour #rrggbb: {colour:?}"));
        let c: Vec<u8> = (0..3).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex")).collect();
        self.rgb.chunks_exact(3).filter(|p| *p == &c[..]).count()
    }
}

fn shot(shell: &Shell, name: &str) -> Shot {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("shots");
    std::fs::create_dir_all(&dir).expect("a folder for the screenshots");
    let file = dir.join(format!("{}-{name}.ppm", std::process::id()));
    let _ = std::fs::remove_file(&file);
    shell.screenshot("oficina", &file);
    let until = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(rgb) = std::fs::read(&file).ok().and_then(|b| ppm(&b)) {
            let _ = std::fs::remove_file(&file);
            return Shot { rgb };
        }
        assert!(std::time::Instant::now() < until, "no screenshot {name} within 10 s\nthe shell's log:\n{}", shell.log_text());
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A binary PPM's pixels, once its header and all its width × height pixels are there.
fn ppm(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut fields = Vec::new();
    let mut at = 0;
    while fields.len() < 4 {
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        let start = at;
        while at < bytes.len() && !bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if start == at || at >= bytes.len() {
            return None;
        }
        fields.push(std::str::from_utf8(&bytes[start..at]).ok()?.to_string());
    }
    let (w, h): (usize, usize) = (fields[1].parse().ok()?, fields[2].parse().ok()?);
    if fields[0] != "P6" || fields[3] != "255" || w == 0 || h == 0 {
        return None;
    }
    let data = &bytes[at + 1..];
    (data.len() == w * h * 3).then(|| data.to_vec())
}

#[test]
fn the_window_opens_as_oficina_with_the_project_pane_docked() {
    let shell = Shell::start(&[], &[]);
    shell.expect("oficina", "title", &"Oficina", "");
    shell.expect("oficina", "visible", &"true", "");
    shell.expect_shown("oficina/projectPane", true, "the project pane is drawn");
    // Docked: its dock open and not floating, the pane inside the docking area (its parents reach
    // it) and drawn in the main window.
    shell.expect("oficina/area", "uniqueName", &"workbench", "");
    shell.invoke("oficina/area", "describeDocks", &[]);
    shell.wait_for("oficina/area", "docks", r#"[["project",true,false,true,true]]"#);
    // In its dock: closed, the dock takes the pane with it; opened again, the pane is back.
    let shown_within = |shown: bool, what: &str| {
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while shell.visible("oficina/projectPane") != shown {
            assert!(std::time::Instant::now() < until, "{what}\nthe shell's log:\n{}", shell.log_text());
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    // And by what the window draws, not only by Qt's flag: the pane's own colour covers at least
    // half of the pane's area in the window's pixels with its dock open, none of it with the dock
    // closed, and the window draws the same again when the dock opens.
    let colour = shell.property("oficina/projectPane", "color");
    let size = |name: &str| shell.property("oficina/projectPane", name).parse::<f64>().unwrap_or_else(|e| panic!("the pane's {name}: {e}"));
    let area = size("width") * size("height");
    assert!(area >= 10_000.0, "a pane of some size: {area}");
    let drawn = |s: &Shot| s.count(&colour) as f64;
    let open = shot(&shell, "open");
    assert!(drawn(&open) >= area / 2.0, "the pane drawn: {} of its {area} pixels in its colour {colour}", drawn(&open));
    shell.invoke("oficina/area", "closeDock", &[common::X::Str("project".into())]);
    shown_within(false, "the pane still shown with its dock closed");
    let closed = shot(&shell, "closed");
    assert_eq!(closed.count(&colour), 0, "the pane's colour drawn with its dock closed");
    shell.invoke("oficina/area", "openDock", &[common::X::Str("project".into())]);
    shown_within(true, "the pane not shown again with its dock opened");
    let reopened = shot(&shell, "reopened");
    assert!(open.rgb == reopened.rgb, "the window draws otherwise with the project's dock opened again");
    shell.invoke("oficina/area", "describeDocks", &[]);
    shell.wait_for("oficina/area", "docks", r#"[["project",true,false,true,true]]"#);
    // No folder named: the tree is empty and says nothing went wrong.
    shell.expect("oficina/projectError", "text", &"", "");
    shell.expect_value(|| shell.rows(), &Vec::<String>::new(), "no row");
    assert_eq!(shell.errors(), Vec::<String>::new());
}

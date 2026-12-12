//! Builds Oficina's window when the `shell` feature asks for it: the QML module `Oficina`, the
//! bridge and the C++ side of the seam, linking Qt and KDDockWidgets, and Spix with the window's
//! own test server when the tests' `driver` is on. `shell` is on by default (docs/questions.md
//! Q370); without it (`--no-default-features`) the script builds nothing and the model needs no Qt.
//!
//! `QMAKE` names Qt's qmake, in cargo's environment, since cxx-qt's own build scripts read it too
//! (unset, cxx-qt looks on `PATH`). `OFICINA_DEPS` names where KDDockWidgets and Spix are
//! installed (`~/.local/opt/oficina-deps` by default, the home folder being `USERPROFILE` on
//! Windows).

fn main() {
    descriptions::embed();
    #[cfg(feature = "shell")]
    shell::build();
}

/// The formats' descriptions (C-258): every file of `schemas/` at the repository's root, each named
/// `<format>.v<n>.json` and stating that format and version itself (a file that does not is
/// refused here), embedded in the library, so a release reads nothing of the repository at run time
/// and a description changed by its owner is embedded at the next build.
mod descriptions {
    use std::path::{Path, PathBuf};

    pub fn embed() {
        // A build script runs in its package's folder: the repository's root is two above.
        println!("cargo::rerun-if-changed=../../schemas");
        let dir = Path::new("../../schemas").canonicalize().expect("the repository's schemas/ folder");
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .expect("schemas/ read")
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort();
        let mut out = String::from("/// Every description the build found in `schemas/`: its file's name and its text.\npub const EMBEDDED: &[(&str, &str)] = &[\n");
        for path in &files {
            println!("cargo::rerun-if-changed={}", path.display());
            let name = path.file_name().and_then(|n| n.to_str()).expect("a UTF-8 file name");
            let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("schemas/{name}: {e}"));
            let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("schemas/{name} is no JSON: {e}"));
            let stated = match (v.get("format").and_then(|f| f.as_str()), v.get("version").and_then(|n| n.as_u64())) {
                (Some(format), Some(version)) => format!("{format}.v{version}.json"),
                _ => panic!("schemas/{name} states no format and version"),
            };
            assert_eq!(name, stated, "schemas/{name} is named for another format or version than it states");
            out.push_str(&format!("    ({name:?}, include_str!({:?})),\n", path.display().to_string()));
        }
        out.push_str("];\n");
        let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo's OUT_DIR"));
        std::fs::write(out_dir.join("descriptions.rs"), out).expect("the descriptions written");
    }
}

#[cfg(feature = "shell")]
mod shell {
    use std::path::PathBuf;

    use cxx_qt_build::{CxxQtBuilder, QmlModule};

    fn home() -> PathBuf {
        PathBuf::from(std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).expect("HOME or USERPROFILE is set"))
    }

    pub fn build() {
        println!("cargo::rerun-if-env-changed=QMAKE");
        println!("cargo::rerun-if-env-changed=OFICINA_DEPS");
        // The compiler's word on the feature, not the environment's: a `CARGO_FEATURE_DRIVER` a
        // parent process left set would reach a build script that read it (refute round 2).
        let driver = cfg!(feature = "driver");
        let windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
        let deps = std::env::var_os("OFICINA_DEPS").map(PathBuf::from).unwrap_or_else(|| home().join(".local/opt/oficina-deps"));
        let lib = deps.join("lib");
        let include = deps.join("include");

        let qml = QmlModule::new("Oficina").qml_files(["qml/Main.qml", "qml/ProjectPane.qml", "qml/EditorPane.qml", "qml/TrailPane.qml", "qml/SessionPane.qml", "qml/RunsPane.qml", "qml/PagesPane.qml", "qml/PagePane.qml", "qml/SearchPane.qml", "qml/StorePane.qml", "qml/RulesPane.qml"]);
        let builder = CxxQtBuilder::new_qml_module(qml)
            .qt_module("Gui")
            .qt_module("Quick")
            .qt_module("QuickControls2")
            // Supervisão's pages, shown as top-level pages (C-256).
            .qt_module("WebEngineQuick")
            .files(["src/shell/glue.rs", "src/shell/tree.rs", "src/shell/document.rs", "src/shell/trail.rs", "src/shell/session.rs", "src/shell/runs.rs", "src/shell/pages.rs", "src/shell/search.rs", "src/shell/store.rs", "src/shell/rules.rs"])
            .cpp_file("cpp/shell.cpp")
            // A kept run's record drawn as PDF by QtGui's own writer (C-259).
            .cpp_file("cpp/record.cpp");
        // The tests' server, under Spix's commands (C-250).
        let builder = if driver { builder.cpp_file("cpp/test_server.cpp") } else { builder };
        // SAFETY: the closure only adds include folders, definitions and flags to the C++ build.
        let builder = unsafe {
            builder.cc_builder(move |cc| {
                cc.include(&include);
                cc.include(include.join("kddockwidgets-qt6"));
                // What KDDockWidgets' CMake package passes to its users (its INTERFACE definitions).
                cc.define("KDDW_FRONTEND_QTQUICK", None);
                cc.define("KDDW_FRONTEND_QT", None);
                if driver {
                    cc.define("OFICINA_DRIVER", None);
                }
                cc.flag_if_supported("-std=c++17");
                // MSVC: the standard Qt 6 asks for, and `__cplusplus` telling it.
                cc.flag_if_supported("/std:c++17");
                cc.flag_if_supported("/Zc:__cplusplus");
                cc.flag_if_supported("/permissive-");
            })
        };
        builder.build();

        println!("cargo::rustc-link-search=native={}", lib.display());
        // KDDockWidgets names its Windows library after its major version too (kddockwidgets-qt62),
        // its Linux one by the SONAME alone.
        println!("cargo::rustc-link-lib={}", if windows { "kddockwidgets-qt62" } else { "kddockwidgets-qt6" });
        if driver {
            // Spix's commands alone: its server (over AnyRPC) is not linked, Oficina serves them.
            for l in ["SpixQtQuick", "SpixCore"] {
                println!("cargo::rustc-link-lib={l}");
            }
            if windows {
                println!("cargo::rustc-link-lib=ws2_32");
            }
        }
        if windows {
            // The adapter Direct3D draws on, asked before the first window (cpp/shell.cpp).
            println!("cargo::rustc-link-lib=dxgi");
        }
        if !windows {
            // Oficina runs from its build folder: the libraries are found where they were linked
            // from. Windows finds them on `PATH` (Qt's `bin`, the dependencies' `bin`).
            println!("cargo::rustc-link-arg=-Wl,-rpath,{}", lib.display());
            if let Some(qt_libs) = qmake_query("QT_INSTALL_LIBS") {
                println!("cargo::rustc-link-arg=-Wl,-rpath,{qt_libs}");
            }
        }
    }

    fn qmake_query(var: &str) -> Option<String> {
        let qmake = std::env::var_os("QMAKE")?;
        let out = std::process::Command::new(qmake).args(["-query", var]).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    }
}

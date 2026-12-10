//! C-294: what a release carries of its licences (docs/questions.md Q35): every component and
//! every package its builds may compile stating one, or the cut refuses it before it builds
//! (`tests/bundle.rs` shows the cut stopping); the bundle's `licenses/`, made from the component
//! list (C-295): each component's and each package by path's licence files as git stores them,
//! each crate's as its vendored sources ship them, Qt's and KDDockWidgets' texts with where their
//! sources are, and `THIRD-PARTY.md` naming every entry.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Repo {
    dir: tempfile::TempDir,
}

impl Repo {
    fn new() -> Repo {
        let r = Repo { dir: tempfile::tempdir().unwrap() };
        r.git(&["init", "-q", "-b", "main"]);
        r
    }
    fn path(&self) -> &Path {
        self.dir.path()
    }
    fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(self.path())
            .args(["-c", "user.name=alforge", "-c", "user.email=alforge@example.invalid", "-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }
    fn write(&self, rel: &str, text: &str) {
        let p = self.path().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

#[test]
fn a_packages_licence_files_are_known_by_their_names() {
    for name in ["LICENSE", "LICENSE-MIT", "LICENSE-APACHE", "license.txt", "COPYING", "COPYING.LESSER", "NOTICE", "UNLICENSE", "COPYRIGHT", "Licence.md", "THIRD-PARTY-NOTICES.md", "3RDPARTY.md", "LICENSE-UNICODE", "ThirdPartyNotices.txt", "FiraSans-LICENSE.txt", "SourceSerif4-LICENSE.md", "noto-sans-kr-v13-korean-regular-LICENSE.txt", "OFL-licence.md", "README.COPYING", "ATTRIBUTION.md", "ACKNOWLEDGEMENTS", "Acknowledgments.txt", "OFL.txt", "OFL-Inter.txt", "UFL.txt", "AUTHORS", "AUTHORS.md", "REUSE.toml"] {
        assert!(alforge::licences::is_licence_file(name), "{name}");
    }
    // At any depth, and every file of a `LICENSES/` folder (crc-catalog's, tokio-modbus's).
    for path in ["LICENSES/MIT.txt", "LICENSES/Apache-2.0.txt", "src/polyfill/once_cell/LICENSE-MIT", "src/unicode_tables/LICENSE-UNICODE", "tz/LICENSE", "third_party/fiat/LICENSE", "docs/doc/SourceCodePro-LICENSE.txt", ".reuse/dep5", "assets/fonts/geist/OFL.txt"] {
        assert!(alforge::licences::is_licence_path(path), "{path}");
    }
    for path in ["src/lib.rs", "licenses.rs", "src/licensing/mod.rs", "src/check_license.rs", "src/authors.rs", ".reuse/templates/header.jinja2", "OFFLINE.md", "dep5"] {
        assert!(!alforge::licences::is_licence_path(path), "{path}");
    }
    for name in ["README.md", "Cargo.toml", "src", "build.rs", "notes.md"] {
        assert!(!alforge::licences::is_licence_file(name), "{name}");
    }
}

#[test]
fn an_entry_stating_no_licence_is_named() {
    let sbom = r#"{"components":[{"bom-ref":"a@1","licenses":[{"expression":"MIT"}]},{"bom-ref":"b@2"},{"bom-ref":"c@3","licenses":[{"license":{"name":"the package's own file c/LICENCA"}}]}]}"#;
    assert_eq!(alforge::licences::unlicensed(sbom), ["b@2"]);
}

#[test]
fn a_manifest_stating_an_empty_licence_states_none() {
    // `license = ""`, `license = "  "`, `license-file = ""`: the list states no licence for them,
    // and the cut refuses them as it refuses a package stating none (`tests/bundle.rs`).
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n");
    for (name, field) in [("veredas-um", "license = \"\""), ("veredas-dois", "license = \"   \""), ("veredas-tres", "license-file = \"\""), ("veredas-quatro", "license = \"\"\nlicense-file = \"LICENCA\"")] {
        r.write(&format!("crates/{name}/Cargo.toml"), &format!("[package]\nname = \"{name}\"\nversion = \"2.0.0\"\nedition = \"2024\"\n{field}\n"));
        r.write(&format!("crates/{name}/src/lib.rs"), "\n");
    }
    r.write("crates/veredas-quatro/LICENCA", "the text\n");
    r.git(&["add", "-A"]);
    r.git(&["commit", "-q", "-m", "empty licences"]);
    let c = r.git(&["rev-parse", "HEAD"]);
    let sbom = alforge::components::list(r.path(), &c, None).unwrap();
    let mut none = alforge::licences::unlicensed(&sbom);
    none.sort();
    assert_eq!(none, ["veredas-dois@2.0.0", "veredas-tres@2.0.0", "veredas-um@2.0.0"]);
    // An empty expression beside a licence file: the file is the licence.
    let doc: serde_json::Value = serde_json::from_str(&sbom).unwrap();
    let quatro = doc["components"].as_array().unwrap().iter().find(|e| e["name"] == "veredas-quatro").unwrap();
    assert_eq!(quatro["licenses"], serde_json::json!([{ "license": { "name": "the package's own file crates/veredas-quatro/LICENCA" } }]));
}

#[test]
fn the_file_a_license_file_names_ships_wherever_it_lies() {
    // A component whose licence is a file of a name no licence file has, one whose file lies at the
    // repository's top, and one naming a file the commit does not hold. A package nested in a
    // component's folder keeps its own licence files.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-um\", \"crates/veredas-dois\", \"crates/veredas-dois/interno\"]\n");
    r.write("LICENSE", "the repository's own text\n");
    let pkg = |name: &str, field: &str| format!("[package]\nname = \"{name}\"\nversion = \"2.0.0\"\nedition = \"2024\"\n{field}\n");
    r.write("crates/veredas-um/Cargo.toml", &pkg("veredas-um", "license-file = \"legal/terms.txt\""));
    r.write("crates/veredas-um/src/lib.rs", "\n");
    r.write("crates/veredas-um/legal/terms.txt", "um's terms\n");
    r.write("crates/veredas-dois/Cargo.toml", &pkg("veredas-dois", "license-file = \"../../LICENSE\"\n\n[dependencies]\ninterno = { path = \"interno\" }"));
    r.write("crates/veredas-dois/src/lib.rs", "\n");
    r.write("crates/veredas-dois/interno/Cargo.toml", &pkg("interno", "license = \"BSD-3-Clause\""));
    r.write("crates/veredas-dois/interno/src/lib.rs", "\n");
    r.write("crates/veredas-dois/interno/LICENSE", "interno's BSD text\n");
    // A folder of dois's that holds a manifest of no package is still dois's.
    r.write("crates/veredas-dois/espaco/Cargo.toml", "[workspace]\n");
    r.write("crates/veredas-dois/espaco/NOTICE", "dois's notice\n");
    r.git(&["add", "-A"]);
    r.git(&["commit", "-q", "-m", "licence files"]);
    let c = r.git(&["rev-parse", "HEAD"]);
    let sbom = alforge::components::list(r.path(), &c, Some("2.0.0")).unwrap();
    assert_eq!(alforge::licences::unlicensed(&sbom), Vec::<String>::new());
    assert_eq!(alforge::licences::missing_texts(&sbom, r.path(), &c).unwrap(), Vec::<String>::new());
    let d = tempfile::tempdir().unwrap();
    let dest = d.path().join("licenses");
    alforge::licences::assemble(&sbom, r.path(), &c, &d.path().join("vendored"), None, &d.path().join("common"), &[], &[], &dest).unwrap();
    let read = |f: &str| std::fs::read_to_string(dest.join(f)).unwrap_or_else(|e| panic!("{f}: {e}"));
    assert_eq!(read("components/veredas-um/legal/terms.txt"), "um's terms\n");
    assert_eq!(read("components/veredas-dois/LICENSE"), "the repository's own text\n");
    assert_eq!(read("components/veredas-dois/espaco/NOTICE"), "dois's notice\n");
    assert_eq!(read("components/interno/LICENSE"), "interno's BSD text\n");
    assert!(!dest.join("components/veredas-dois/interno").exists());
    let third = read("THIRD-PARTY.md");
    for row in [
        "| veredas-um | 2.0.0 | the package's own file crates/veredas-um/legal/terms.txt | this repository, crates/veredas-um | components/veredas-um/legal/terms.txt |",
        "| veredas-dois | 2.0.0 | the package's own file crates/veredas-dois/../../LICENSE | this repository, crates/veredas-dois | components/veredas-dois/LICENSE, components/veredas-dois/espaco/NOTICE |",
        "| interno | 2.0.0 | BSD-3-Clause | this repository, crates/veredas-dois/interno | components/interno/LICENSE |",
    ] {
        assert!(third.lines().any(|l| l == row), "{row}\n{third}");
    }

    // A file of that name in the folder already: the stated one beside it, under `license-file/`.
    r.write("crates/veredas-dois/LICENSE", "dois's own text\n");
    r.git(&["add", "-A"]);
    r.git(&["commit", "-q", "-m", "a LICENSE of dois's own"]);
    let c = r.git(&["rev-parse", "HEAD"]);
    let sbom = alforge::components::list(r.path(), &c, Some("2.0.0")).unwrap();
    let dest = d.path().join("again");
    alforge::licences::assemble(&sbom, r.path(), &c, &d.path().join("vendored"), None, &d.path().join("common"), &[], &[], &dest).unwrap();
    assert_eq!(std::fs::read_to_string(dest.join("components/veredas-dois/LICENSE")).unwrap(), "dois's own text\n");
    assert_eq!(std::fs::read_to_string(dest.join("components/veredas-dois/license-file/LICENSE")).unwrap(), "the repository's own text\n");

    // A licence file the commit does not hold, a folder, one outside the repository: each named.
    r.write("crates/veredas-um/Cargo.toml", &pkg("veredas-um", "license-file = \"LICENCA\""));
    r.write("crates/veredas-dois/Cargo.toml", &pkg("veredas-dois", "license-file = \"../../../LICENSE\"\n\n[dependencies]\ninterno = { path = \"interno\" }"));
    r.write("crates/veredas-dois/interno/Cargo.toml", &pkg("interno", "license-file = \"src\""));
    r.git(&["add", "-A"]);
    r.git(&["commit", "-q", "-m", "missing licence files"]);
    let c = r.git(&["rev-parse", "HEAD"]);
    let sbom = alforge::components::list(r.path(), &c, Some("2.0.0")).unwrap();
    let mut missing = alforge::licences::missing_texts(&sbom, r.path(), &c).unwrap();
    missing.sort();
    assert_eq!(
        missing,
        [
            format!("interno@2.0.0 names its licence file crates/veredas-dois/interno/src, which commit {c} does not hold: a release carries the text its licence is"),
            "veredas-dois@2.0.0 names its licence file crates/veredas-dois/../../../LICENSE, outside the repository: a release carries the text its licence is".to_string(),
            format!("veredas-um@2.0.0 names its licence file crates/veredas-um/LICENCA, which commit {c} does not hold: a release carries the text its licence is"),
        ]
    );
}

#[test]
fn the_vendored_crates_licence_files_are_kept_and_nothing_else() {
    let d = tempfile::tempdir().unwrap();
    let vendor = d.path().join("vendor");
    for (f, t) in [
        ("itoa-1.0.19/LICENSE-MIT", "mit"),
        ("itoa-1.0.19/LICENSE-APACHE", "apache"),
        ("itoa-1.0.19/src/lib.rs", "code"),
        ("itoa-1.0.19/Cargo.toml", "toml"),
        ("zlib-rs-0.5.0/COPYING", "zlib"),
        ("crc-catalog-2.5.0/LICENSES/MIT.txt", "mit"),
        ("crc-catalog-2.5.0/src/lib.rs", "code"),
        ("ring-0.17.14/LICENSE", "ring"),
        ("ring-0.17.14/src/polyfill/once_cell/LICENSE-MIT", "once_cell's mit"),
        // A licence file of a name no licence file has, named by the crate's `license-file`.
        ("casket-0.1.3/Cargo.toml", "[package]\nname = \"casket\"\nlicense-file = \"legal/terms.txt\"\n"),
        ("casket-0.1.3/legal/terms.txt", "casket's terms"),
        ("casket-0.1.3/legal/other.txt", "not its licence"),
        // One `cargo package` brought in from outside the crate: at its top, by its name.
        ("cip-0.1.0/Cargo.toml", "[package]\nname = \"cip\"\nlicense-file = \"../TERMOS\"\n"),
        ("cip-0.1.0/TERMOS", "cip's terms"),
        // A font's licence, by its name.
        ("deltae-0.3.2/docs/doc/FiraSans-LICENSE.txt", "OFL"),
    ] {
        std::fs::create_dir_all(vendor.join(f).parent().unwrap()).unwrap();
        std::fs::write(vendor.join(f), t).unwrap();
    }
    std::fs::write(vendor.join("stray.txt"), "a file, no crate").unwrap();
    let kept = d.path().join("kept");
    alforge::licences::keep_vendored(&vendor, &kept).unwrap();
    let mut found: Vec<String> = Vec::new();
    let mut stack = vec![kept.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                found.push(p.strip_prefix(&kept).unwrap().display().to_string());
            }
        }
    }
    found.sort();
    assert_eq!(
        found,
        [
            "casket-0.1.3/legal/terms.txt",
            "cip-0.1.0/TERMOS",
            "crc-catalog-2.5.0/LICENSES/MIT.txt",
            "deltae-0.3.2/docs/doc/FiraSans-LICENSE.txt",
            "itoa-1.0.19/LICENSE-APACHE",
            "itoa-1.0.19/LICENSE-MIT",
            "ring-0.17.14/LICENSE",
            "ring-0.17.14/src/polyfill/once_cell/LICENSE-MIT",
            "zlib-rs-0.5.0/COPYING",
        ]
    );
    // No vendored sources at all: nothing kept, no error.
    alforge::licences::keep_vendored(&d.path().join("none"), &kept).unwrap();
    assert_eq!(std::fs::read_dir(&kept).unwrap().count(), 0);
}

#[test]
fn a_bundles_licences_name_every_entry_of_its_component_list_with_its_files() {
    // A suite of a component by path, a fork by path, a real crate (locked offline by the machine's
    // own cargo), the recipe naming Qt for Oficina's window, and a window component compiling the
    // crates that link Qt (`cxx-qt-lib`), as Oficina's does: Qt is listed only then (C-295's
    // eleventh round).
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-portal\", \"crates/veredas-janela\"]\nexclude = [\"forks/garfo\"]\n");
    r.write("crates/veredas-janela/Cargo.toml", "[package]\nname = \"veredas-janela\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"GPL-3.0-or-later\"\n\n[dependencies]\ncxx-qt-lib = \"=0.10.0\"\n");
    r.write("crates/veredas-janela/src/lib.rs", "\n");
    r.write("crates/veredas-janela/COPYING", "the window's GPL text\n");
    r.write(
        "crates/veredas-portal/Cargo.toml",
        "[package]\nname = \"veredas-portal\"\nversion = \"2.0.3\"\nedition = \"2024\"\nlicense = \"MIT OR Apache-2.0\"\n\n[dependencies]\ngarfo = { path = \"../../forks/garfo\" }\nitoa = \"1\"\n",
    );
    r.write("crates/veredas-portal/src/main.rs", "fn main() {}\n");
    r.write("crates/veredas-portal/LICENSE-MIT", "portal's MIT text\n");
    r.write("crates/veredas-portal/LICENSE-APACHE", "portal's Apache text\n");
    // A font the component compiles in, under Google Fonts' licence name.
    r.write("crates/veredas-portal/assets/fonts/geist/OFL.txt", "Copyright 2024 The Geist Project Authors\nSIL Open Font License, Version 1.1\n");
    r.write("forks/garfo/Cargo.toml", "[workspace]\n\n[package]\nname = \"garfo\"\nversion = \"0.3.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n");
    r.write("forks/garfo/src/lib.rs", "\n");
    r.write("forks/garfo/LICENSE", "the fork's MIT text\n");
    r.write("forks/garfo/THIRD-PARTY-NOTICES.md", "the data's own terms, which must accompany it\n");
    r.write("forks/garfo/LICENSES/Unicode-3.0.txt", "Unicode's terms\n");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    r.write("tools/alforge/maquina/maquina.toml", &std::fs::read_to_string(root.join("tools/alforge/maquina/maquina.toml")).unwrap());
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())).args(["generate-lockfile", "--offline"]).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    r.git(&["add", "-A"]);
    r.git(&["commit", "-q", "-m", "a suite with its licences"]);
    let c = r.git(&["rev-parse", "HEAD"]);
    let sbom = alforge::components::list(r.path(), &c, Some("2.0.0")).unwrap();
    assert_eq!(alforge::licences::unlicensed(&sbom), Vec::<String>::new());
    let doc: serde_json::Value = serde_json::from_str(&sbom).unwrap();
    let itoa = doc["components"].as_array().unwrap().iter().find(|e| e["name"] == "itoa").unwrap()["version"].as_str().unwrap().to_string();

    // The vendored crate's files, as the builder kept them; Debian's licence texts; KDDockWidgets'.
    let d = tempfile::tempdir().unwrap();
    let vendored = d.path().join("vendored");
    std::fs::create_dir_all(vendored.join(format!("itoa-{itoa}"))).unwrap();
    std::fs::write(vendored.join(format!("itoa-{itoa}/LICENSE-MIT")), "itoa's MIT text\n").unwrap();
    let common = d.path().join("common-licenses");
    std::fs::create_dir_all(&common).unwrap();
    for t in ["LGPL-3", "GPL-2", "GPL-3"] {
        std::fs::write(common.join(t), format!("the {t} text\n")).unwrap();
    }
    let kdd = d.path().join("kdd");
    std::fs::create_dir_all(kdd.join("LICENSES")).unwrap();
    std::fs::write(kdd.join("LICENSE.txt"), "KDDockWidgets is GPL-2.0-only or GPL-3.0-only\n").unwrap();
    for t in ["BSD-3-Clause", "GPL-2.0-only", "GPL-3.0-only", "MIT"] {
        std::fs::write(kdd.join(format!("LICENSES/{t}.txt")), format!("{t}\n")).unwrap();
    }
    // Qt's own SPDX documents: the one whose files the staged window loads is carried, the rest
    // not (docs/questions.md Q450).
    let qt_sbom = d.path().join("qt-sbom");
    std::fs::create_dir_all(&qt_sbom).unwrap();
    std::fs::write(qt_sbom.join("qtbase-6.12.0.spdx.json"), r#"{"files":[{"fileName":"./lib/libQt6Core.so.6.12.0"},{"fileName":"./plugins/platforms/libqxcb.so"}]}"#).unwrap();
    std::fs::write(qt_sbom.join("qtwebengine-6.12.0.spdx.json"), r#"{"files":[{"fileName":"./lib/libQt6WebEngineCore.so.6.12.0"}]}"#).unwrap();
    std::fs::write(qt_sbom.join("qtbase-6.12.0.cdx.json"), "{}").unwrap();
    let staged = d.path().join("staged");
    std::fs::create_dir_all(staged.join("lib")).unwrap();
    std::fs::write(staged.join("lib/libQt6Core.so.6"), "").unwrap();
    let docs = alforge::licences::qt_documents(&qt_sbom, &staged).unwrap();
    assert_eq!(docs, [qt_sbom.join("qtbase-6.12.0.spdx.json")]);
    let dest = d.path().join("licenses");
    // A text of a licence Qt's documents name, from its sources (Q450).
    let mit = d.path().join("qt-texts/MIT.txt");
    std::fs::create_dir_all(mit.parent().unwrap()).unwrap();
    std::fs::write(&mit, "the MIT text\n").unwrap();
    let qt_texts = vec![("texts/MIT.txt".to_string(), mit.clone())];
    alforge::licences::assemble(&sbom, r.path(), &c, &vendored, Some(&kdd), &common, &docs, &qt_texts, &dest).unwrap();

    let read = |f: &str| std::fs::read_to_string(dest.join(f)).unwrap_or_else(|e| panic!("{f}: {e}"));
    assert_eq!(read("components/veredas-portal/LICENSE-MIT"), "portal's MIT text\n");
    assert_eq!(read("components/veredas-portal/LICENSE-APACHE"), "portal's Apache text\n");
    assert!(read("components/veredas-portal/assets/fonts/geist/OFL.txt").contains("SIL Open Font License"));
    assert_eq!(read("components/garfo/LICENSE"), "the fork's MIT text\n");
    assert_eq!(read("components/garfo/THIRD-PARTY-NOTICES.md"), "the data's own terms, which must accompany it\n");
    assert_eq!(read("components/garfo/LICENSES/Unicode-3.0.txt"), "Unicode's terms\n");
    assert!(read("qt/sbom/qtbase-6.12.0.spdx.json").contains("libQt6Core"));
    assert_eq!(read(&format!("crates/itoa-{itoa}/LICENSE-MIT")), "itoa's MIT text\n");
    assert_eq!(read("qt/LGPL-3"), "the LGPL-3 text\n");
    assert_eq!(read("qt/texts/MIT.txt"), "the MIT text\n");
    assert_eq!(read("kddockwidgets/LICENSE.txt"), "KDDockWidgets is GPL-2.0-only or GPL-3.0-only\n");
    assert_eq!(read("kddockwidgets/LICENSES/GPL-3.0-only.txt"), "GPL-3.0-only\n");
    assert_eq!(read("kddockwidgets/LICENSES/MIT.txt"), "MIT\n");
    let third = read("THIRD-PARTY.md");
    assert!(third.contains(&format!("Release 2.0.0, cut from commit {c}.")), "{third}");
    assert!(third.contains("Oficina (`veredas-oficina`) is GPL-3.0-or-later"), "{third}");
    for row in [
        "| veredas-portal | 2.0.3 | MIT OR Apache-2.0 | this repository, crates/veredas-portal | components/veredas-portal/LICENSE-APACHE, components/veredas-portal/LICENSE-MIT, components/veredas-portal/assets/fonts/geist/OFL.txt |".to_string(),
        "| garfo | 0.3.0 | MIT | this repository, forks/garfo | components/garfo/LICENSE, components/garfo/LICENSES/Unicode-3.0.txt, components/garfo/THIRD-PARTY-NOTICES.md |".to_string(),
        format!("| itoa | {itoa} | MIT OR Apache-2.0 | pkg:cargo/itoa@{itoa} | crates/itoa-{itoa}/LICENSE-MIT |"),
        "| qt | 6.12.0 | LGPL-3.0-only OR GPL-2.0-only OR GPL-3.0-only | https://download.qt.io/official_releases/qt/6.12/6.12.0/single/qt-everywhere-src-6.12.0.tar.xz | qt/LGPL-3, qt/GPL-2, qt/GPL-3, qt/sbom/qtbase-6.12.0.spdx.json, qt/texts/MIT.txt |".to_string(),
        "| kddockwidgets | 2.5.1 | GPL-2.0-only OR GPL-3.0-only | https://github.com/KDAB/KDDockWidgets/releases/tag/v2.5.1 | kddockwidgets/LICENSE.txt, kddockwidgets/LICENSES/BSD-3-Clause.txt, kddockwidgets/LICENSES/GPL-2.0-only.txt, kddockwidgets/LICENSES/GPL-3.0-only.txt, kddockwidgets/LICENSES/MIT.txt |".to_string(),
    ] {
        assert!(third.lines().any(|l| l == row), "{row}\n{third}");
    }
    // Every entry of the list has its row.
    assert_eq!(third.lines().filter(|l| l.starts_with("| ") && !l.starts_with("| Package")).count(), doc["components"].as_array().unwrap().len());
    // Qt's texts missing where they are looked for: refused, naming the file.
    let none = d.path().join("none");
    let e = alforge::licences::assemble(&sbom, r.path(), &c, &vendored, Some(&kdd), &none, &docs, &[], &d.path().join("again")).unwrap_err();
    assert!(e.to_string().contains(&format!("qt's licence text {}", none.join("LGPL-3").display())), "{e}");
}

#[test]
fn a_vendored_crates_attribution_is_kept_as_cargo_vendor_writes_it() {
    // glam, which veredas-maquinar's physics compiles, ships `ATTRIBUTION.md`: the MIT notices of
    // DirectXMath, Realtime Math and GLM, whose code it carries. half, which portal's database
    // compiles, names its copyright holder in REUSE's `.reuse/dep5` alone; sha1_smol's licence names
    // its holders as its `AUTHORS` file shows them. Vendored from the machine's own cargo as the
    // builder vendors them, then kept.
    let cargo = || Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-um\"]\n");
    r.write("crates/veredas-um/Cargo.toml", "[package]\nname = \"veredas-um\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[dependencies]\nglam = \"=0.33.12\"\nhalf = \"=2.7.1\"\nsha1_smol = \"=1.0.1\"\n# half's zerocopy at this repository's own version, whose sources the machine holds.\nzerocopy = \"=0.8.63\"\n");
    r.write("crates/veredas-um/src/lib.rs", "\n");
    let out = cargo().args(["generate-lockfile", "--offline"]).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let d = tempfile::tempdir().unwrap();
    let vendor = d.path().join("vendor");
    let out = cargo().args(["vendor", "--offline", "--locked", "--versioned-dirs", "--quiet"]).arg(&vendor).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let kept = d.path().join("kept");
    alforge::licences::keep_vendored(&vendor, &kept).unwrap();
    let mut found: Vec<String> = std::fs::read_dir(kept.join("glam-0.33.12")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    found.sort();
    assert_eq!(found, ["ATTRIBUTION.md", "LICENSE-APACHE", "LICENSE-MIT"]);
    assert!(std::fs::read_to_string(kept.join("glam-0.33.12/ATTRIBUTION.md")).unwrap().contains("DirectXMath"));
    assert!(std::fs::read_to_string(kept.join("half-2.7.1/.reuse/dep5")).unwrap().contains("Copyright:"));
    assert!(kept.join("half-2.7.1/LICENSE-MIT").is_file());
    assert!(std::fs::read_to_string(kept.join("sha1_smol-1.0.1/AUTHORS")).unwrap().contains("Armin Ronacher"));
    assert!(std::fs::read_to_string(kept.join("sha1_smol-1.0.1/LICENSE")).unwrap().contains("AUTHORS file"));
}

#[test]
fn a_package_at_the_repositorys_root_names_its_licence_file_from_there() {
    // The root's own package, used by path by a component, its `license-file` at the root.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-um\"]\n\n[package]\nname = \"raiz\"\nversion = \"0.1.0\"\nedition = \"2024\"\nlicense-file = \"LICENSE\"\n");
    r.write("src/lib.rs", "\n");
    r.write("LICENSE", "the root's own terms\n");
    r.write("crates/veredas-um/Cargo.toml", "[package]\nname = \"veredas-um\"\nversion = \"2.0.0\"\nedition = \"2024\"\nlicense = \"MIT\"\n\n[dependencies]\nraiz = { path = \"../..\" }\n");
    r.write("crates/veredas-um/src/lib.rs", "\n");
    r.write("crates/veredas-um/LICENSE-MIT", "um's MIT text\n");
    r.git(&["add", "-A"]);
    r.git(&["commit", "-q", "-m", "a package at the root"]);
    let c = r.git(&["rev-parse", "HEAD"]);
    let sbom = alforge::components::list(r.path(), &c, Some("2.0.0")).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&sbom).unwrap();
    let raiz = doc["components"].as_array().unwrap().iter().find(|e| e["name"] == "raiz").unwrap();
    assert_eq!(raiz["licenses"], serde_json::json!([{ "license": { "name": "the package's own file LICENSE" } }]));
    assert_eq!(alforge::licences::missing_texts(&sbom, r.path(), &c).unwrap(), Vec::<String>::new());
    let d = tempfile::tempdir().unwrap();
    let dest = d.path().join("licenses");
    alforge::licences::assemble(&sbom, r.path(), &c, &d.path().join("vendored"), None, &d.path().join("common"), &[], &[], &dest).unwrap();
    assert_eq!(std::fs::read_to_string(dest.join("components/raiz/LICENSE")).unwrap(), "the root's own terms\n");
    // The component's folder, a package's own, is left to it.
    assert!(!dest.join("components/raiz/crates").exists());
    assert_eq!(std::fs::read_to_string(dest.join("components/veredas-um/LICENSE-MIT")).unwrap(), "um's MIT text\n");
    let third = std::fs::read_to_string(dest.join("THIRD-PARTY.md")).unwrap();
    assert!(third.lines().any(|l| l == "| raiz | 0.1.0 | the package's own file LICENSE | this repository, its root | components/raiz/LICENSE |"), "{third}");
}

/// Qt's licence sources (docs/questions.md Q450, ruled 2026-12-08 "Every licence text"): each
/// archive downloaded once into the cache, held to its pinned SHA-256, and only its top-level
/// `LICENSES/` and `LICENSE` and the licence files its third-party parts' `qt_attribution.json`
/// name (raw tabs inside its strings, as Qt writes them) taken out; then every licence Qt's
/// documents name mapped to a text, a third-party part's own file carried beside, and what has
/// none refused.
#[test]
fn qt_licence_texts_are_fetched_once_held_to_their_digest_and_every_named_licence_carried() {
    let d = tempfile::tempdir().unwrap();
    let make = |dir: &str, files: &[(&str, &str)], archive: &str, flag: &str| -> std::path::PathBuf {
        let src = d.path().join("src").join(archive);
        for (f, t) in files {
            let p = src.join(dir).join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        }
        let out = d.path().join(archive);
        assert!(Command::new("tar").arg(flag).arg(&out).arg("-C").arg(&src).arg(dir).status().unwrap().success());
        out
    };
    let qt = make(
        "qtx-everywhere-src-1.0",
        &[
            ("LICENSES/MIT.txt", "the MIT text\n"),
            ("LICENSES/LGPL-3.0-only.txt", "the LGPL text\n"),
            ("LICENSES/Qt-GPL-exception-1.0.txt", "the exception\n"),
            ("LICENSES/GPL-3.0-only.txt", "the GPL text\n"),
            ("src/3rdparty/foo/qt_attribution.json", "[{\"Id\": \"foo\", \"Comment\": \"a\tb\", \"LicenseFile\": \"LICENSE.FOO\"}]"),
            ("src/3rdparty/foo/LICENSE.FOO", "Copyright 2002 the foo authors, HPND-sell-variant\n"),
            ("src/3rdparty/foo/foo.c", "int x;\n"),
            // A part naming two files (`LicenseFiles`), as libjpeg's does; Qt's comment names none.
            ("src/3rdparty/jpeg/qt_attribution.json", "{\"Id\": \"jpeg\", \"LicenseFiles\": [\"LICENSE\", \"ijg.txt\"]}"),
            ("src/3rdparty/jpeg/LICENSE", "the jpeg holders\n"),
            ("src/3rdparty/jpeg/ijg.txt", "the IJG licence\n"),
            // Two entries in one file, the second's file in the folder above.
            ("src/3rdparty/two/qt_attribution.json", "[{\"Id\": \"two-a\", \"LicenseFile\": \"A.txt\"}, {\"Id\": \"two-b\", \"LicenseFile\": \"../COMMON\"}]"),
            ("src/3rdparty/two/A.txt", "two-a's licence\n"),
            ("src/3rdparty/COMMON", "the common licence\n"),
            // An entry naming a file its sources do not hold.
            ("src/3rdparty/gone/qt_attribution.json", "{\"Id\": \"gone\", \"LicenseFile\": \"LICENSE.GONE\"}"),
            ("src/other.c", "int y;\n"),
        ],
        "qtx-everywhere-src-1.0.tar.xz",
        "-cJf",
    );
    let icu = make("icu", &[("LICENSE", "ICU's terms\n"), ("source/x.c", "int z;\n")], "icu4c-1-src.tgz", "-czf");
    let source = |p: &std::path::Path| alforge::machine::Source { url: format!("file://{}", p.display()), sha256: alforge::cache::sha256(p).unwrap() };
    let q = alforge::machine::Qt { version: "1.0".into(), kddockwidgets: "2.0".into(), icu: None, licences: vec![source(&qt), source(&icu)] };
    let cache = d.path().join("cache");
    let texts = alforge::cache::qt_licence_texts_in(&cache, &q).unwrap();
    let mut taken: Vec<String> = Vec::new();
    let mut stack = vec![texts.clone()];
    while let Some(p) = stack.pop() {
        for e in std::fs::read_dir(&p).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                taken.push(p.strip_prefix(&texts).unwrap().display().to_string());
            }
        }
    }
    taken.sort();
    assert_eq!(
        taken,
        [
            "icu4c-1-src/icu/LICENSE",
            "qtx-everywhere-src-1.0/qtx-everywhere-src-1.0/LICENSES/GPL-3.0-only.txt",
            "qtx-everywhere-src-1.0/qtx-everywhere-src-1.0/LICENSES/LGPL-3.0-only.txt",
            "qtx-everywhere-src-1.0/qtx-everywhere-src-1.0/LICENSES/MIT.txt",
            "qtx-everywhere-src-1.0/qtx-everywhere-src-1.0/LICENSES/Qt-GPL-exception-1.0.txt",
            "qtx-everywhere-src-1.0/qtx-everywhere-src-1.0/src/3rdparty/COMMON",
            "qtx-everywhere-src-1.0/qtx-everywhere-src-1.0/src/3rdparty/foo/LICENSE.FOO",
            "qtx-everywhere-src-1.0/qtx-everywhere-src-1.0/src/3rdparty/foo/qt_attribution.json",
            "qtx-everywhere-src-1.0/qtx-everywhere-src-1.0/src/3rdparty/gone/qt_attribution.json",
            "qtx-everywhere-src-1.0/qtx-everywhere-src-1.0/src/3rdparty/jpeg/LICENSE",
            "qtx-everywhere-src-1.0/qtx-everywhere-src-1.0/src/3rdparty/jpeg/ijg.txt",
            "qtx-everywhere-src-1.0/qtx-everywhere-src-1.0/src/3rdparty/jpeg/qt_attribution.json",
            "qtx-everywhere-src-1.0/qtx-everywhere-src-1.0/src/3rdparty/two/A.txt",
            "qtx-everywhere-src-1.0/qtx-everywhere-src-1.0/src/3rdparty/two/qt_attribution.json",
        ]
    );
    // What an earlier recipe's sources left for this version (another ICU, a half-made folder) is
    // removed when the cache answers.
    std::fs::create_dir_all(texts.join("icu4c-0-src/icu")).unwrap();
    std::fs::write(texts.join("icu4c-0-src/icu/LICENSE"), "older terms\n").unwrap();
    std::fs::create_dir_all(texts.join("qtx-everywhere-src-1.0.part")).unwrap();
    // Downloaded once: the sources gone, the cache answers.
    std::fs::remove_file(&qt).unwrap();
    assert_eq!(alforge::cache::qt_licence_texts_in(&cache, &q).unwrap(), texts);
    let mut left: Vec<String> = std::fs::read_dir(&texts).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(left, ["icu4c-1-src", "qtx-everywhere-src-1.0"]);
    // A download whose digest is not the one pinned is refused and not kept.
    let fresh = d.path().join("fresh");
    let bad = alforge::machine::Qt { licences: vec![alforge::machine::Source { sha256: "0".repeat(64), ..source(&icu) }], ..q.clone() };
    let e = alforge::cache::qt_licence_texts_in(&fresh, &bad).unwrap_err().to_string();
    assert!(e.contains("icu4c-1-src.tgz.part has SHA-256 ") && e.contains(&format!("the recipe pins {}", "0".repeat(64))), "{e}");
    assert_eq!(std::fs::read_dir(fresh.join("qt-licences")).unwrap().count(), 0, "nothing kept");
    // An archive that is not the one pinned is refused, both digests named.
    let mut wrong = q.clone();
    wrong.licences[1].sha256 = "0".repeat(64);
    let e = alforge::cache::qt_licence_texts_in(&cache, &wrong).unwrap_err().to_string();
    assert!(e.contains("icu4c-1-src.tgz has SHA-256 ") && e.contains(&format!("the recipe pins {}", "0".repeat(64))), "{e}");
    // A Qt naming no source: refused, nothing fetched.
    let none = alforge::machine::Qt { licences: Vec::new(), ..q.clone() };
    let e = alforge::cache::qt_licence_texts_in(&cache, &none).unwrap_err().to_string();
    assert!(e.contains("`builder.qt.licences` names no source of the texts of Qt's licences (docs/questions.md Q450)"), "{e}");

    // Qt's documents, their comments as Qt writes them: a module's own licence, a third-party part
    // naming a licence only its own file holds the text of, a part naming two files (no `License
    // file:` line), an entry found by its index alone, a file under MIT.
    let doc = d.path().join("qtx-1.0.spdx.json");
    let write_doc = |extra: &str| {
        std::fs::write(
            &doc,
            format!(
                "{{\"packages\": [{{\"name\": \"qtx\", \"licenseConcluded\": \"LGPL-3.0-only OR (GPL-3.0-only WITH Qt-GPL-exception-1.0)\", \"licenseDeclared\": \"NOASSERTION\"}}, \
                  {{\"name\": \"Gui_Attribution_foo\", \"licenseConcluded\": \"HPND-sell-variant\", \"comment\": \"\\nInformation extracted from:\\n     /src_dir/qtx/src/3rdparty/foo/qt_attribution.json\\n    Entry index: 0\\n    Id: foo\\n    License file: LICENSE.FOO\\n\"}}, \
                  {{\"name\": \"BundledJpeg\", \"licenseConcluded\": \"IJG AND BSD-3-Clause\", \"comment\": \"\\nInformation extracted from:\\n     /src_dir/qtx/src/3rdparty/jpeg/qt_attribution.json\\n    Entry index: 0\\n    Id: jpeg\\n    License: Independent JPEG Group License\\n\"}}, \
                  {{\"name\": \"Gui_Attribution_two-b\", \"licenseConcluded\": \"MIT\", \"comment\": \"Information extracted from: /src_dir/qtx/src/3rdparty/two/qt_attribution.json\\n    Entry index: 1\\n\"}}{extra}], \
                  \"files\": [{{\"fileName\": \"./lib/libQtx.so.1\", \"licenseConcluded\": \"MIT\"}}]}}"
            ),
        )
        .unwrap()
    };
    write_doc("");
    let got: Vec<String> = alforge::licences::qt_texts(std::slice::from_ref(&doc), &texts, &d.path().join("stated")).unwrap().into_iter().map(|(rel, p)| format!("{rel} {}", std::fs::read_to_string(p).unwrap().trim())).collect();
    assert_eq!(
        got,
        [
            "texts/GPL-3.0-only.txt the GPL text",
            "texts/LGPL-3.0-only.txt the LGPL text",
            "texts/MIT.txt the MIT text",
            "texts/Qt-GPL-exception-1.0.txt the exception",
            "attributions/qtx/src/3rdparty/COMMON the common licence",
            "attributions/qtx/src/3rdparty/foo/LICENSE.FOO Copyright 2002 the foo authors, HPND-sell-variant",
            "attributions/qtx/src/3rdparty/jpeg/LICENSE the jpeg holders",
            "attributions/qtx/src/3rdparty/jpeg/ijg.txt the IJG licence",
            "icu/LICENSE ICU's terms",
        ]
    );
    // A licence whose text no source holds; a part whose attribution file is not there (its licence
    // then wanting a text of `LICENSES/` too), one whose licence file is not, one whose entry its file
    // holds by neither its `Id` nor its index: refused, each named.
    write_doc(
        ", {\"name\": \"zl\", \"licenseConcluded\": \"Zlib\"}, \
         {\"name\": \"Gui_Attribution_bar\", \"licenseConcluded\": \"BSD-3-Clause\", \"comment\": \"Information extracted from: /src_dir/qtx/src/3rdparty/bar/qt_attribution.json\\n License file: LICENSE.BAR\"}, \
         {\"name\": \"Gui_Attribution_gone\", \"licenseConcluded\": \"MIT\", \"comment\": \"Information extracted from: /src_dir/qtx/src/3rdparty/gone/qt_attribution.json\\n Entry index: 0\\n Id: gone\"}, \
         {\"name\": \"Gui_Attribution_nope\", \"licenseConcluded\": \"MIT\", \"comment\": \"Information extracted from: /src_dir/qtx/src/3rdparty/two/qt_attribution.json\\n Entry index: 0\\n Id: nope\"}, \
         {\"name\": \"Gui_Attribution_far\", \"licenseConcluded\": \"MIT\", \"comment\": \"Information extracted from: /src_dir/qtx/src/3rdparty/two/qt_attribution.json\\n Entry index: 5\"}",
    );
    assert_eq!(
        alforge::licences::qt_texts(std::slice::from_ref(&doc), &texts, &d.path().join("stated")).unwrap_err(),
        "Qt's documents name what its sources hold not: Gui_Attribution_bar's attribution file qtx/src/3rdparty/bar/qt_attribution.json, \
         Gui_Attribution_gone's licence file qtx/src/3rdparty/gone/LICENSE.GONE, Gui_Attribution_nope's entry nope of qtx/src/3rdparty/two/qt_attribution.json, \
         Gui_Attribution_far's entry 5 of qtx/src/3rdparty/two/qt_attribution.json, the text of BSD-3-Clause, the text of Zlib (docs/questions.md Q450)"
    );
}

/// Qt WebEngine's licences (docs/alforge-plan.md, "Qt WebEngine in the bundle"): Qt's documents of
/// the modules the staged window holds, and of what those modules are made from that another
/// document names (Chromium's, whose parts WebEngine's library is built from and which names no
/// file), followed from the module's own package and from a package holding a staged file, never
/// from a package the bundle does not hold (a plugin of Qt's designer); a document so named that the
/// folder lacks refused. Then the texts a document states itself carried as written, a text of a
/// `LICENSES/` folder winning over one stated, one licence stated two ways and one stated under an
/// identifier that is no file's name each refused.
#[test]
fn qt_webengines_documents_reach_chromiums_and_a_text_a_document_states_is_carried() {
    let d = tempfile::tempdir().unwrap();
    let sbom = d.path().join("sbom");
    std::fs::create_dir_all(&sbom).unwrap();
    let doc = |name: &str, v: serde_json::Value| std::fs::write(sbom.join(name), v.to_string()).unwrap();
    doc("qtx-1.0.spdx.json", serde_json::json!({"files": [{"SPDXID": "F-core", "fileName": "./lib/libQtxCore.so.1.0"}], "relationships": [{"spdxElementId": "SPDXRef-DOCUMENT", "relationshipType": "DESCRIBES", "relatedSpdxElement": "P-qtx"}]}));
    doc(
        "qtweb-1.0.spdx.json",
        serde_json::json!({
            "files": [{"SPDXID": "F-web", "fileName": "./lib/libQtxWeb.so.1.0"}, {"SPDXID": "F-designer", "fileName": "./plugins/designer/libweb.so"}],
            "relationships": [
                {"spdxElementId": "SPDXRef-DOCUMENT", "relationshipType": "DESCRIBES", "relatedSpdxElement": "P-qtweb"},
                {"spdxElementId": "P-qtweb", "relationshipType": "CONTAINS", "relatedSpdxElement": "P-Web"},
                {"spdxElementId": "P-Web", "relationshipType": "CONTAINS", "relatedSpdxElement": "F-web"},
                {"spdxElementId": "P-Designer", "relationshipType": "CONTAINS", "relatedSpdxElement": "F-designer"},
                {"spdxElementId": "P-qtweb", "relationshipType": "DEPENDS_ON", "relatedSpdxElement": "DocumentRef-qtweb-chromium-3c07a79ae1b8:SPDXRef-Internal"},
                {"spdxElementId": "P-Web", "relationshipType": "DEPENDS_ON", "relatedSpdxElement": "DocumentRef-qtpos-26e521b0fc36:SPDXRef-Pos"},
                {"spdxElementId": "P-Designer", "relationshipType": "DEPENDS_ON", "relatedSpdxElement": "DocumentRef-qttools-9d4930dc8774:SPDXRef-Designer"}
            ]
        }),
    );
    doc("qtweb-chromium-1.0.spdx.json", serde_json::json!({"documentDescribes": ["P-Internal"], "relationships": [{"spdxElementId": "P-Internal", "relationshipType": "CONTAINS", "relatedSpdxElement": "P-zlib"}]}));
    doc("qtpos-1.0.spdx.json", serde_json::json!({"files": [{"SPDXID": "F-pos", "fileName": "./lib/libQtxPos.so.1.0"}]}));
    doc("qttools-1.0.spdx.json", serde_json::json!({"files": [{"SPDXID": "F-tools", "fileName": "./lib/libQtxDesigner.so.1.0"}]}));
    let staged = |files: &[&str]| -> PathBuf {
        let s = d.path().join(format!("staged-{}", files.len()));
        for f in files {
            std::fs::create_dir_all(s.join(f).parent().unwrap()).unwrap();
            std::fs::write(s.join(f), "").unwrap();
        }
        s
    };
    let names = |docs: Vec<PathBuf>| -> Vec<String> { docs.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect() };
    // The window that loads the web module: its document, Chromium's by the module's own package,
    // Positioning's by the package holding the staged library (`qtweb-chromium` read as no
    // `qtweb` document), not the designer's tools.
    let web = staged(&["lib/libQtxCore.so.1", "lib/libQtxWeb.so.1"]);
    assert_eq!(names(alforge::licences::qt_documents(&sbom, &web).unwrap()), ["qtpos-1.0.spdx.json", "qtweb-1.0.spdx.json", "qtweb-chromium-1.0.spdx.json", "qtx-1.0.spdx.json"]);
    // The window that does not: none of them.
    let plain = staged(&["lib/libQtxCore.so.1"]);
    assert_eq!(names(alforge::licences::qt_documents(&sbom, &plain).unwrap()), ["qtx-1.0.spdx.json"]);
    // Chromium's document not in the folder: refused, naming it.
    std::fs::rename(sbom.join("qtweb-chromium-1.0.spdx.json"), d.path().join("away.json")).unwrap();
    let e = alforge::licences::qt_documents(&sbom, &web).unwrap_err().to_string();
    assert_eq!(e, format!("Qt's document qtweb-1.0.spdx.json names what its module is made from in a document of qtweb-chromium, which {} does not hold", sbom.display()));
    assert_eq!(names(alforge::licences::qt_documents(&sbom, &plain).unwrap()), ["qtx-1.0.spdx.json"], "and the window without it is not refused");

    // The texts: MIT from a `LICENSES/` folder of Qt's sources, Chromium's zlib terms as its
    // document states them; MIT stated too, the folder's text carried.
    let texts = d.path().join("texts");
    std::fs::create_dir_all(texts.join("qtx-src/qtx-src/LICENSES")).unwrap();
    std::fs::write(texts.join("qtx-src/qtx-src/LICENSES/MIT.txt"), "the MIT text\n").unwrap();
    let chromium = d.path().join("chromium.spdx.json");
    let write = |path: &Path, extracted: serde_json::Value| {
        std::fs::write(
            path,
            serde_json::json!({
                "packages": [{"name": "Chromium-zlib", "licenseConcluded": "LicenseRef-Chromium-zlib"}, {"name": "Chromium-x", "licenseConcluded": "MIT"}],
                "hasExtractedLicensingInfos": extracted
            })
            .to_string(),
        )
        .unwrap()
    };
    write(&chromium, serde_json::json!([{"licenseId": "LicenseRef-Chromium-zlib", "extractedText": "zlib's terms, as Chromium ships them\n"}, {"licenseId": "MIT", "extractedText": "another MIT\n"}]));
    let stated = d.path().join("stated");
    let got: Vec<String> = alforge::licences::qt_texts(std::slice::from_ref(&chromium), &texts, &stated).unwrap().into_iter().map(|(rel, p)| format!("{rel} {}", std::fs::read_to_string(p).unwrap().trim())).collect();
    assert_eq!(got, ["texts/LicenseRef-Chromium-zlib.txt zlib's terms, as Chromium ships them", "texts/MIT.txt the MIT text"]);
    assert_eq!(std::fs::read_to_string(stated.join("LicenseRef-Chromium-zlib.txt")).unwrap(), "zlib's terms, as Chromium ships them\n");
    // One licence stated two ways by two documents; an identifier that is no file's name, stated
    // and named: refused, each named.
    let other = d.path().join("other.spdx.json");
    write(&other, serde_json::json!([{"licenseId": "LicenseRef-Chromium-zlib", "extractedText": "other terms\n"}]));
    let odd = d.path().join("odd.spdx.json");
    std::fs::write(&odd, serde_json::json!({"packages": [{"name": "odd", "licenseConcluded": "../escape"}], "hasExtractedLicensingInfos": [{"licenseId": "../escape", "extractedText": "x\n"}]}).to_string()).unwrap();
    assert_eq!(
        alforge::licences::qt_texts(&[chromium.clone(), other, odd], &texts, &d.path().join("stated-2")).unwrap_err(),
        "Qt's documents name what its sources hold not: the text of ../escape, the text of LicenseRef-Chromium-zlib, which chromium.spdx.json and other.spdx.json state differently (docs/questions.md Q450)"
    );
    assert!(!d.path().join("escape.txt").exists() && !d.path().join("stated-2").exists(), "nothing written for a refusal");
    // A stated identifier that is no file's name and that nothing names: no text taken, nothing
    // written, no refusal (C-294's WebEngine round 1).
    let unnamed = d.path().join("unnamed.spdx.json");
    write(&unnamed, serde_json::json!([{"licenseId": "LicenseRef-Chromium-zlib", "extractedText": "zlib's terms, as Chromium ships them\n"}, {"licenseId": "../unused", "extractedText": "x\n"}, {"licenseId": "with spaces", "extractedText": "y\n"}]));
    let stated_3 = d.path().join("stated-3");
    let got: Vec<String> = alforge::licences::qt_texts(&[unnamed], &texts, &stated_3).unwrap().into_iter().map(|(rel, _)| rel).collect();
    assert_eq!(got, ["texts/LicenseRef-Chromium-zlib.txt", "texts/MIT.txt"]);
    let mut written: Vec<String> = std::fs::read_dir(&stated_3).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    written.sort();
    assert_eq!(written, ["LicenseRef-Chromium-zlib.txt"]);
    assert!(!d.path().join("unused.txt").exists());
}

//! C-290: the suite release's manifest. The plan's worked example read as its keys say; every
//! refusal of the reader by its message; a manifest checked against throwaway repositories'
//! history (a component left out, one too many, a version or an executable that differs, a commit
//! that is not there or not an ancestor, two releases pinning one version at different code, a
//! file named after another release); the executable on both outcomes; and every manifest of this
//! repository checked against its own history.

use std::path::{Path, PathBuf};
use std::process::Command;

use alforge::manifest::{self, Manifest};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The first `toml` block of the plan: the worked example.
fn example() -> String {
    let plan = std::fs::read_to_string(repo_root().join("docs/alforge-plan.md")).unwrap();
    let start = plan.find("```toml\n").expect("the plan holds a toml block") + "```toml\n".len();
    let end = start + plan[start..].find("```").unwrap();
    plan[start..end].to_string()
}

#[test]
fn the_plans_example_reads_as_its_keys_say() {
    let m = manifest::load(&example()).unwrap();
    assert_eq!(m.release, semver::Version::parse("2.0.0-alpha.1").unwrap());
    assert_eq!(m.commit, "0123456789abcdef0123456789abcdef01234567");
    assert_eq!(m.target, "x86_64-unknown-linux-gnu");
    assert_eq!(m.toolchain, "rustc 1.100.0 (0ef1bc386 2026-11-09)");
    let got: Vec<(String, String, Vec<String>)> =
        m.components.iter().map(|c| (c.name.clone(), c.version.to_string(), c.bins.clone())).collect();
    let want = |n: &str, b: &[&str]| (n.to_string(), "2.0.0-alpha.1".to_string(), b.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(
        got,
        vec![
            want("veredas-core", &[]),
            want("veredas-maquinar", &["veredas-maquinar"]),
            want("veredas-portal", &["veredas-portal"]),
            want("veredas-supervisao", &["veredas-supervisao"]),
        ]
    );
    assert_eq!(m.tested.suite, "cargo nextest run --workspace");
    assert_eq!(m.tested.together, "the bundle's bench and supervisão on its plant");
}

/// The example with one line replaced (`from` must occur once).
fn edited(from: &str, to: &str) -> String {
    let ex = example();
    assert_eq!(ex.matches(from).count(), 1, "`{from}` occurs once in the example");
    ex.replacen(from, to, 1)
}

fn refused(text: &str) -> String {
    match manifest::load(text) {
        Ok(m) => panic!("accepted: {m:?}"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn the_header_is_cores_and_refused_by_name() {
    assert_eq!(refused(&edited("format = \"veredas-release\"", "format = \"veredas-bench\"")), "`format` is `veredas-bench`, not `veredas-release`");
    assert_eq!(refused(&edited("version = 1\n", "version = 2\n")), "version 2 of `veredas-release` is not known here (this reader knows 1)");
    assert_eq!(refused(&edited("format = \"veredas-release\"\n", "")), "no `format`: a release manifest states `format` and `version`");
    assert_eq!(refused(&edited("version = 1\n", "")), "no `version`: a release manifest states `format` and `version`");
    assert!(refused("format = \"veredas-release\"\nversion = 1\nrelease = ").starts_with("not a release manifest: "));
}

#[test]
fn a_misspelled_or_missing_key_is_refused_wherever_it_sits() {
    let unknown = |t: &str, key: &str| {
        let e = refused(t);
        assert!(e.starts_with(&format!("a release manifest: unknown field `{key}`")), "{e}");
    };
    unknown(&edited("release = ", "relase = "), "relase");
    unknown(&edited("bins = [\"veredas-portal\"]", "bin = [\"veredas-portal\"]"), "bin");
    unknown(&edited("together = ", "togther = "), "togther");
    unknown(&edited("[tested]\n", "[tested]\nextra = 1\n"), "extra");
    let missing = |t: &str, key: &str| assert_eq!(refused(t), format!("a release manifest: missing field `{key}`"));
    missing(&edited("commit = \"0123456789abcdef0123456789abcdef01234567\"\n", ""), "commit");
    missing(&edited("target = \"x86_64-unknown-linux-gnu\"\n", ""), "target");
    missing(&edited("toolchain = \"rustc 1.100.0 (0ef1bc386 2026-11-09)\"\n", ""), "toolchain");
    let ex = example();
    let no_tested = &ex[..ex.find("[tested]").unwrap()];
    missing(no_tested, "tested");
    missing(&edited("suite = \"cargo nextest run --workspace\"\n", ""), "suite");
}

#[test]
fn every_value_is_checked_for_its_form() {
    let r = |from: &str, to: &str| refused(&edited(from, to));
    let p = "a release manifest: ";
    assert_eq!(r("release = \"2.0.0-alpha.1\"", "release = \"2.0\""), format!("{p}`release` is `2.0`, not SemVer"));
    let c = "0123456789abcdef0123456789abcdef01234567";
    for bad in ["0123456789abcdef", "0123456789ABCDEF0123456789ABCDEF01234567", "0123456789abcdef0123456789abcdef0123456g", "0123456789abcdef0123456789abcdef012345678"] {
        assert_eq!(
            r(&format!("commit = \"{c}\""), &format!("commit = \"{bad}\"")),
            format!("{p}`commit` is `{bad}`, not a full commit id (40 lowercase hexadecimal characters)")
        );
    }
    assert_eq!(r("target = \"x86_64-unknown-linux-gnu\"", "target = \"\""), format!("{p}`target` is empty"));
    assert_eq!(r("target = \"x86_64-unknown-linux-gnu\"", "target = \"x86_64 linux\""), format!("{p}`target` is `x86_64 linux`, not a target triple"));
    assert_eq!(r("toolchain = \"rustc 1.100.0 (0ef1bc386 2026-11-09)\"", "toolchain = \"  \""), format!("{p}`toolchain` is empty"));
    assert_eq!(r("toolchain = \"rustc 1.100.0 (0ef1bc386 2026-11-09)\"", "toolchain = \" rustc\""), format!("{p}`toolchain` begins or ends with whitespace"));
    assert_eq!(r("suite = \"cargo nextest run --workspace\"", "suite = \"\""), format!("{p}`tested.suite` is empty"));
    assert_eq!(r("together = \"the bundle's bench and supervisão on its plant\"", "together = \"x \""), format!("{p}`tested.together` begins or ends with whitespace"));
}

#[test]
fn the_components_are_suite_crates_each_once_with_their_executables_once() {
    let ex = example();
    let p = "a release manifest: ";
    let only_tested = format!("{}{}", &ex[..ex.find("[[component]]").unwrap()], &ex[ex.find("[tested]").unwrap()..]);
    assert_eq!(refused(&only_tested), format!("{p}no `[[component]]`: a release pins at least one component"));
    for bad in ["portal", "veredas-Portal", "veredas_portal", "veredas-", "veredas-2x", "leis", "orcl-"] {
        assert_eq!(
            refused(&edited("name = \"veredas-portal\"", &format!("name = \"{bad}\""))),
            format!("{p}component `{bad}` is not a suite crate (veredas-<nome> or orcl-<nome>)")
        );
    }
    assert!(manifest::load(&edited("name = \"veredas-portal\"", "name = \"orcl-std\"")).is_ok());
    assert_eq!(refused(&edited("name = \"veredas-portal\"", "name = \"veredas-core\"")), format!("{p}component `veredas-core` is listed twice"));
    assert_eq!(
        refused(&edited("name = \"veredas-portal\"\nversion = \"2.0.0-alpha.1\"", "name = \"veredas-portal\"\nversion = \"2\"")),
        format!("{p}component `veredas-portal`: `version` is `2`, not SemVer")
    );
    for bad in ["bin/veredas-portal", "", "a b", "../x"] {
        assert_eq!(
            refused(&edited("bins = [\"veredas-portal\"]", &format!("bins = [\"{bad}\"]"))),
            format!("{p}component `veredas-portal`: bin `{bad}` is not an executable's name")
        );
    }
    assert_eq!(
        refused(&edited("bins = [\"veredas-portal\"]", "bins = [\"veredas-portal\", \"veredas-portal\"]")),
        format!("{p}component `veredas-portal`: bin `veredas-portal` is listed twice")
    );
}

/// A throwaway repository: files written and committed on `main`, removed on drop.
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
    fn commit(&self, msg: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", msg]);
        self.git(&["rev-parse", "HEAD"])
    }
}

const WORKSPACE: &str = "[workspace]\nresolver = \"3\"\nmembers = [\"tools/ferramenta\", \"crates/veredas-core\", \"crates/veredas-maquinar\", \"crates/veredas-portal\"]\n";

/// A suite of three components and a tool: core a library, the bench an executable by
/// `src/main.rs`, portal one by a `[[bin]]` table and one by `src/bin/`.
fn suite() -> Repo {
    let r = Repo::new();
    r.write("Cargo.toml", WORKSPACE);
    r.write("tools/ferramenta/Cargo.toml", "[package]\nname = \"ferramenta\"\nversion = \"0.1.0\"\n");
    r.write("tools/ferramenta/src/main.rs", "fn main() {}\n");
    r.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n");
    r.write("crates/veredas-core/src/lib.rs", "\n");
    r.write("crates/veredas-maquinar/Cargo.toml", "[package]\nname = \"veredas-maquinar\"\nversion = \"2.1.0\"\nedition = \"2024\"\n");
    r.write("crates/veredas-maquinar/src/lib.rs", "\n");
    r.write("crates/veredas-maquinar/src/main.rs", "fn main() {}\n");
    r.write(
        "crates/veredas-portal/Cargo.toml",
        "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0-alpha.3\"\nedition = \"2024\"\n\n[[bin]]\nname = \"veredas-portal\"\npath = \"src/main.rs\"\n",
    );
    r.write("crates/veredas-portal/src/main.rs", "fn main() {}\n");
    r.write("crates/veredas-portal/src/bin/porteiro.rs", "fn main() {}\n");
    r
}

/// The manifest that matches [`suite`] at `commit`, as text.
fn matching(release: &str, commit: &str) -> String {
    format!(
        "format = \"veredas-release\"\nversion = 1\nrelease = \"{release}\"\ncommit = \"{commit}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\n\n\
         [[component]]\nname = \"veredas-core\"\nversion = \"2.0.0\"\n\n\
         [[component]]\nname = \"veredas-maquinar\"\nversion = \"2.1.0\"\nbins = [\"veredas-maquinar\"]\n\n\
         [[component]]\nname = \"veredas-portal\"\nversion = \"2.0.0-alpha.3\"\nbins = [\"porteiro\", \"veredas-portal\"]\n\n\
         [tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
    )
}

fn checked(r: &Repo, text: &str) -> Vec<String> {
    manifest::check(r.path(), &manifest::load(text).unwrap()).unwrap()
}

#[test]
fn a_manifest_that_matches_its_commit_checks() {
    let r = suite();
    let c = r.commit("the suite");
    assert_eq!(checked(&r, &matching("2.0.0", &c)), Vec::<String>::new());
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    let names: Vec<&String> = held.keys().collect();
    assert_eq!(names, ["veredas-core", "veredas-maquinar", "veredas-portal"], "the tool is no component");
    // Later commits do not move it: the manifest is judged at its own commit.
    r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\n");
    r.commit("portal moves on");
    assert_eq!(checked(&r, &matching("2.0.0", &c)), Vec::<String>::new());
}

#[test]
fn a_component_left_out_or_one_too_many_is_refused() {
    let r = suite();
    let c = r.commit("the suite");
    let text = matching("2.0.0", &c);
    let without_portal = format!("{}[tested]{}", &text[..text.find("[[component]]\nname = \"veredas-portal\"").unwrap()], text.split("[tested]").nth(1).unwrap());
    assert_eq!(checked(&r, &without_portal), vec![format!("veredas-portal 2.0.0-alpha.3 is a component at {c} and the manifest leaves it out")]);
    let with_aranha = text.replace("[tested]", "[[component]]\nname = \"veredas-aranha\"\nversion = \"2.0.0\"\n\n[tested]");
    assert_eq!(checked(&r, &with_aranha), vec![format!("veredas-aranha is no component at {c}")]);
}

/// A release leaves out what its commit states (docs/questions.md Q451, ruled 2026-12-09 "Leave
/// them out of a release"): the root manifest's `[workspace.metadata.veredas] left-out`. A manifest
/// stating the same list and leaving those out checks; one stating another list, or listing a
/// left-out component, is refused; and a left-out component a listed one's build uses (portal uses
/// core by path) is refused, named with its folder, as is a name of no component.
#[test]
fn a_commit_leaves_components_out_of_a_release_as_its_root_manifest_states() {
    let r = Repo::new();
    let workspace = |out: &str| format!("[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n\n[workspace.metadata.veredas]\nleft-out = [{out}]\n");
    r.write("Cargo.toml", &workspace("\"veredas-maquinar\""));
    r.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n");
    r.write("crates/veredas-core/src/lib.rs", "\n");
    r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.3\"\nedition = \"2024\"\n\n[dependencies]\nveredas-core = { path = \"../veredas-core\" }\n");
    r.write("crates/veredas-portal/src/main.rs", "fn main() {}\n");
    r.write("crates/veredas-maquinar/Cargo.toml", "[package]\nname = \"veredas-maquinar\"\nversion = \"2.1.0\"\nedition = \"2024\"\n");
    r.write("crates/veredas-maquinar/src/main.rs", "fn main() {}\n");
    let c = r.commit("the bench left out");
    let manifest = |commit: &str, out: &str, extra: &str| {
        format!(
            "format = \"veredas-release\"\nversion = 1\nrelease = \"2.0.0\"\ncommit = \"{commit}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\n{out}\n\
             [[component]]\nname = \"veredas-core\"\nversion = \"2.0.0\"\n\n[[component]]\nname = \"veredas-portal\"\nversion = \"2.0.3\"\nbins = [\"veredas-portal\"]\n{extra}\n\
             [tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
        )
    };
    // Stated and left out: checked; the commit's own list read back.
    assert_eq!(checked(&r, &manifest(&c, "left-out = [\"veredas-maquinar\"]", "")), Vec::<String>::new());
    assert_eq!(manifest::left_out_at(r.path(), &c).unwrap(), Ok(vec!["veredas-maquinar".to_string()]));
    let (held, out) = manifest::released_at(r.path(), &c, &mut Vec::new()).unwrap().unwrap();
    assert_eq!((held.keys().cloned().collect::<Vec<_>>(), out), (vec!["veredas-core".to_string(), "veredas-portal".to_string()], vec!["veredas-maquinar".to_string()]));
    // Not stated: refused, both lists said.
    assert_eq!(
        checked(&r, &manifest(&c, "", "")),
        vec![format!("the manifest leaves out none, and commit {c}'s `[workspace.metadata.veredas] left-out` veredas-maquinar: a release leaves out what its commit states")]
    );
    // Stating more than the commit does, a name of no component among them: refused, both lists
    // said (C-290's forty-second round: the lists held equal both ways).
    assert_eq!(
        checked(&r, &manifest(&c, "left-out = [\"veredas-maquinar\", \"veredas-nada\"]", "")),
        vec![format!("the manifest leaves out veredas-maquinar, veredas-nada, and commit {c}'s `[workspace.metadata.veredas] left-out` veredas-maquinar: a release leaves out what its commit states")]
    );
    // Not stated while listing the component the commit leaves out: both refusals said.
    let listing = manifest(&c, "", "").replace("[tested]", "[[component]]\nname = \"veredas-maquinar\"\nversion = \"2.1.0\"\nbins = [\"veredas-maquinar\"]\n\n[tested]");
    assert_eq!(
        checked(&r, &listing),
        vec![
            format!("the manifest leaves out none, and commit {c}'s `[workspace.metadata.veredas] left-out` veredas-maquinar: a release leaves out what its commit states"),
            format!("veredas-maquinar is left out of a release at {c} (`[workspace.metadata.veredas] left-out`) and the manifest lists it"),
        ]
    );
    // Listed all the same: refused.
    let listed = manifest(&c, "left-out = [\"veredas-maquinar\"]", "");
    let listed = listed.replace("[tested]", "[[component]]\nname = \"veredas-maquinar\"\nversion = \"2.1.0\"\nbins = [\"veredas-maquinar\"]\n\n[tested]");
    assert_eq!(manifest::load(&listed).unwrap_err().to_string(), "a release manifest: `veredas-maquinar` is both a `[[component]]` and in `left-out`");
    // Core left out while portal's build uses it, and a name of no component: refused, each named.
    r.write("Cargo.toml", &workspace("\"veredas-core\", \"veredas-nada\""));
    let c2 = r.commit("core left out, portal using it");
    let mut refusals = Vec::new();
    manifest::released_at(r.path(), &c2, &mut refusals).unwrap().unwrap();
    assert_eq!(
        refusals,
        vec![
            format!("commit {c2} leaves `veredas-nada` out of a release, and it is no component there (`[workspace.metadata.veredas] left-out`)"),
            format!("veredas-portal 2.0.3's version names veredas-core (crates/veredas-core: a dependency, optional or not, or a file compiled by path), which commit {c2} leaves out of a release (`[workspace.metadata.veredas] left-out`): a release lists what its components may build"),
        ]
    );
    // A list that is none: refused, by `check` too, said once.
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n\n[workspace.metadata.veredas]\nleft-out = \"veredas-maquinar\"\n");
    let c3 = r.commit("a text, not a list");
    assert_eq!(manifest::left_out_at(r.path(), &c3).unwrap(), Err("its `[workspace.metadata.veredas] left-out` is not a list of components' names".to_string()));
    let with_maquinar = |commit: &str, out: &str| manifest(commit, out, "").replace("[tested]", "[[component]]\nname = \"veredas-maquinar\"\nversion = \"2.1.0\"\nbins = [\"veredas-maquinar\"]\n\n[tested]");
    assert_eq!(checked(&r, &with_maquinar(&c3, "")), vec![format!("commit {c3}: its `[workspace.metadata.veredas] left-out` is not a list of components' names")]);
    // A name twice in the commit's list: refused by `check`.
    r.write("Cargo.toml", &workspace("\"veredas-maquinar\", \"veredas-maquinar\""));
    let c4 = r.commit("the bench left out twice");
    assert_eq!(
        checked(&r, &manifest(&c4, "left-out = [\"veredas-maquinar\"]", "")),
        vec![format!("commit {c4} leaves `veredas-maquinar` out of a release twice (`[workspace.metadata.veredas] left-out`)")]
    );
    // A listed component compiling a file of a left-out one by path (as ábaco compiles core's
    // `schema.rs`, C-290's fortieth round): its build uses it, the file named.
    let q = Repo::new();
    q.write("Cargo.toml", &workspace("\"veredas-core\""));
    q.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n");
    q.write("crates/veredas-core/src/lib.rs", "pub mod schema;\n");
    q.write("crates/veredas-core/src/schema.rs", "pub const VERSION: u32 = 1;\n");
    q.write("crates/veredas-abaco/Cargo.toml", "[package]\nname = \"veredas-abaco\"\nversion = \"2.0.0\"\nedition = \"2024\"\n");
    q.write("crates/veredas-abaco/src/lib.rs", "#[path = \"../../veredas-core/src/schema.rs\"]\nmod schema;\n");
    let qc = q.commit("core's schema compiled by path");
    let mut refusals = Vec::new();
    manifest::released_at(q.path(), &qc, &mut refusals).unwrap().unwrap();
    assert_eq!(
        refusals,
        vec![format!("veredas-abaco 2.0.0's version names veredas-core (crates/veredas-core/src/schema.rs: a dependency, optional or not, or a file compiled by path), which commit {qc} leaves out of a release (`[workspace.metadata.veredas] left-out`): a release lists what its components may build")]
    );
    // No key, as every commit before the ruling: none left out; the manifest's key read as none.
    let plain = suite();
    let pc = plain.commit("no key");
    assert_eq!(manifest::left_out_at(plain.path(), &pc).unwrap(), Ok(Vec::<String>::new()));
    assert_eq!(checked(&plain, &matching("2.0.0", &pc)), Vec::<String>::new());
    // A manifest at a commit leaving nothing out that states a name: refused.
    let stating = matching("2.0.0", &pc).replace("toolchain = \"rustc 1.100.0\"\n", "toolchain = \"rustc 1.100.0\"\nleft-out = [\"veredas-nada\"]\n");
    assert_eq!(
        checked(&plain, &stating),
        vec![format!("the manifest leaves out veredas-nada, and commit {pc}'s `[workspace.metadata.veredas] left-out` none: a release leaves out what its commit states")]
    );
    assert_eq!(manifest::load(&matching("2.0.0", &pc)).unwrap().left_out, Vec::<String>::new());
    // The key's own forms.
    for (out, why) in [
        ("left-out = [\"maquinar\"]", "`left-out` names `maquinar`, not a suite crate (veredas-<nome> or orcl-<nome>)"),
        ("left-out = [\"veredas-maquinar\", \"veredas-maquinar\"]", "`left-out` names `veredas-maquinar` twice"),
    ] {
        assert_eq!(manifest::load(&manifest(&c, out, "")).unwrap_err().to_string(), format!("a release manifest: {why}"), "{out}");
    }
}

/// Round 41's forms of Q451's rule. Left-out components naming each other, and named by no listed
/// one (as the ORCL crates and controlador do), are accepted: only a listed component's version is
/// judged. And a refusal names the inputs alone: a used package's `tests/`, which its version
/// leaves out, is no input and never named.
#[test]
fn round_forty_one_left_out_components_may_use_each_other_and_a_refusal_names_inputs_alone() {
    let r = Repo::new();
    let workspace = |out: &str| format!("[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n\n[workspace.metadata.veredas]\nleft-out = [{out}]\n");
    r.write("Cargo.toml", &workspace("\"orcl-front\", \"orcl-std\""));
    r.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n");
    r.write("crates/veredas-core/src/lib.rs", "\n");
    r.write("crates/orcl-std/Cargo.toml", "[package]\nname = \"orcl-std\"\nversion = \"2.0.0\"\nedition = \"2024\"\n");
    r.write("crates/orcl-std/src/lib.rs", "\n");
    r.write("crates/orcl-front/Cargo.toml", "[package]\nname = \"orcl-front\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\norcl-std = { path = \"../orcl-std\" }\n");
    r.write("crates/orcl-front/src/lib.rs", "\n");
    r.write("crates/veredas-maquinar/Cargo.toml", "[package]\nname = \"veredas-maquinar\"\nversion = \"2.1.0\"\nedition = \"2024\"\n\n[dependencies]\nveredas-aranha = { path = \"../veredas-aranha\" }\n");
    r.write("crates/veredas-maquinar/src/main.rs", "fn main() {}\n");
    r.write("crates/veredas-aranha/Cargo.toml", "[package]\nname = \"veredas-aranha\"\nversion = \"2.0.0\"\nedition = \"2024\"\n");
    r.write("crates/veredas-aranha/src/lib.rs", "\n");
    r.write("crates/veredas-aranha/tests/escuta.rs", "#[test]\nfn ouve() {}\n");
    let c = r.commit("front uses std, both left out");
    let mut refusals = Vec::new();
    let (held, out) = manifest::released_at(r.path(), &c, &mut refusals).unwrap().unwrap();
    assert_eq!(refusals, Vec::<String>::new(), "left-out components may use each other");
    assert_eq!((held.keys().cloned().collect::<Vec<_>>(), out), (vec!["veredas-aranha".to_string(), "veredas-core".to_string(), "veredas-maquinar".to_string()], vec!["orcl-front".to_string(), "orcl-std".to_string()]));
    let text = format!(
        "format = \"veredas-release\"\nversion = 1\nrelease = \"2.0.0\"\ncommit = \"{c}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\nleft-out = [\"orcl-front\", \"orcl-std\"]\n\n\
         [[component]]\nname = \"veredas-aranha\"\nversion = \"2.0.0\"\n\n[[component]]\nname = \"veredas-core\"\nversion = \"2.0.0\"\n\n\
         [[component]]\nname = \"veredas-maquinar\"\nversion = \"2.1.0\"\nbins = [\"veredas-maquinar\"]\n\n\
         [tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
    );
    assert_eq!(checked(&r, &text), Vec::<String>::new());
    // Aranha left out too while the bench uses it: refused, its folder named alone, never its
    // `tests/`.
    r.write("Cargo.toml", &workspace("\"orcl-front\", \"orcl-std\", \"veredas-aranha\""));
    let c2 = r.commit("aranha left out, the bench using it");
    let mut refusals = Vec::new();
    manifest::released_at(r.path(), &c2, &mut refusals).unwrap().unwrap();
    assert_eq!(
        refusals,
        vec![format!("veredas-maquinar 2.1.0's version names veredas-aranha (crates/veredas-aranha: a dependency, optional or not, or a file compiled by path), which commit {c2} leaves out of a release (`[workspace.metadata.veredas] left-out`): a release lists what its components may build")]
    );
}

#[test]
fn a_version_or_an_executable_that_differs_is_refused() {
    let r = suite();
    let c = r.commit("the suite");
    let text = matching("2.0.0", &c);
    assert_eq!(
        checked(&r, &text.replace("version = \"2.1.0\"", "version = \"2.1.1\"")),
        vec![format!("veredas-maquinar is 2.1.0 at {c}, not 2.1.1")]
    );
    assert_eq!(
        checked(&r, &text.replace("bins = [\"porteiro\", \"veredas-portal\"]", "bins = [\"veredas-portal\"]")),
        vec![format!("veredas-portal builds `porteiro` at {c} and the manifest does not ship it")]
    );
    assert_eq!(
        checked(&r, &text.replace("version = \"2.0.0\"\n\n[[component]]\nname = \"veredas-maquinar\"", "version = \"2.0.0\"\nbins = [\"veredas-core\"]\n\n[[component]]\nname = \"veredas-maquinar\"")),
        vec![format!("veredas-core builds no `veredas-core` at {c}")]
    );
    // `autobins = false` keeps `src/bin/` out, as cargo reads it.
    r.write(
        "crates/veredas-portal/Cargo.toml",
        "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0-alpha.3\"\nedition = \"2024\"\nautobins = false\n\n[[bin]]\nname = \"veredas-portal\"\npath = \"src/main.rs\"\n",
    );
    let c2 = r.commit("no autobins");
    assert_eq!(
        checked(&r, &matching("2.0.0", &c2)),
        vec![format!("veredas-portal builds no `porteiro` at {c2}")]
    );
    // A folder under src/bin/ with a main.rs is an executable named after the folder.
    r.write("crates/veredas-maquinar/src/bin/bancada/main.rs", "fn main() {}\n");
    let c3 = r.commit("a bin folder");
    assert_eq!(
        checked(&r, &matching("2.0.0", &c3)),
        vec![
            format!("veredas-maquinar builds `bancada` at {c3} and the manifest does not ship it"),
            format!("veredas-portal builds no `porteiro` at {c3}"),
        ]
    );
}

#[test]
fn the_executables_are_the_ones_cargo_builds_and_the_members_as_cargo_spells_them() {
    let r = Repo::new();
    // Members spelled with `./` and with a trailing slash, as cargo (and L1) accepts them.
    r.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\nmembers = [\"./crates/veredas-portal\", \"crates/veredas-maquinar/\", \"crates/veredas-core\", \"crates/veredas-velho\"]\n",
    );
    // A bin claiming src/main.rs under another name: cargo builds that name alone.
    r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[[bin]]\nname = \"porteiro\"\npath = \"src/main.rs\"\n");
    r.write("crates/veredas-portal/src/main.rs", "fn main() {}\n");
    // A bin named `a` at src/bin/b.rs: cargo builds `a`, never a `b` beside it.
    r.write("crates/veredas-maquinar/Cargo.toml", "[package]\nname = \"veredas-maquinar\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[[bin]]\nname = \"a\"\npath = \"src/bin/b.rs\"\n");
    r.write("crates/veredas-maquinar/src/lib.rs", "\n");
    r.write("crates/veredas-maquinar/src/bin/b.rs", "fn main() {}\n");
    // A bin with required features (here one the defaults turn on through another feature, and
    // one they leave off) ships, built with what it requires (docs/questions.md Q443, ruled
    // 2026-11-26 "With the features its executables need"): a manifest names every bin, and no
    // bin there is not.
    r.write(
        "crates/veredas-core/Cargo.toml",
        "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[features]\ndefault = [\"full\"]\nfull = [\"serve\"]\nserve = []\nextra = []\n\n\
         [[bin]]\nname = \"servido\"\npath = \"src/bin/servido.rs\"\nrequired-features = [\"serve\"]\n\n\
         [[bin]]\nname = \"extra\"\npath = \"src/bin/extra.rs\"\nrequired-features = [\"extra\"]\n",
    );
    r.write("crates/veredas-core/src/lib.rs", "\n");
    r.write("crates/veredas-core/src/bin/servido.rs", "fn main() {}\n");
    r.write("crates/veredas-core/src/bin/extra.rs", "fn main() {}\n");
    // Edition 2015: an explicit bin turns discovery of src/bin/ off.
    r.write("crates/veredas-velho/Cargo.toml", "[package]\nname = \"veredas-velho\"\nversion = \"2.0.0\"\n\n[[bin]]\nname = \"velho\"\npath = \"src/main.rs\"\n");
    r.write("crates/veredas-velho/src/main.rs", "fn main() {}\n");
    r.write("crates/veredas-velho/src/bin/outro.rs", "fn main() {}\n");
    let c = r.commit("cargo's own rules");
    let mut refusals = Vec::new();
    let held = manifest::components_at(r.path(), &c, &mut refusals).unwrap();
    assert_eq!(refusals, Vec::<String>::new());
    let got: Vec<(String, String, Vec<String>)> =
        held.values().map(|h| (h.name.clone(), h.dir.clone(), h.bins.iter().cloned().collect())).collect();
    let want = |n: &str, b: &[&str]| (n.to_string(), format!("crates/{n}"), b.iter().map(|x| x.to_string()).collect::<Vec<_>>());
    assert_eq!(
        got,
        vec![
            want("veredas-core", &["extra", "servido"]),
            want("veredas-maquinar", &["a"]),
            want("veredas-portal", &["porteiro"]),
            want("veredas-velho", &["velho"]),
        ]
    );
    assert_eq!(held["veredas-core"].features.iter().collect::<Vec<_>>(), ["extra", "serve"]);
    assert!(held.values().filter(|h| h.name != "veredas-core").all(|h| h.features.is_empty()));
    let text = |core_bins: &str| format!(
        "format = \"veredas-release\"\nversion = 1\nrelease = \"2.0.0\"\ncommit = \"{c}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\n\n\
         [[component]]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nbins = [{core_bins}]\n\n\
         [[component]]\nname = \"veredas-maquinar\"\nversion = \"2.0.0\"\nbins = [\"a\"]\n\n\
         [[component]]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nbins = [\"porteiro\"]\n\n\
         [[component]]\nname = \"veredas-velho\"\nversion = \"2.0.0\"\nbins = [\"velho\"]\n\n\
         [tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
    );
    assert_eq!(checked(&r, &text("\"extra\", \"servido\"")), Vec::<String>::new());
    assert_eq!(checked(&r, &text("\"servido\"")), [format!("veredas-core builds `extra` at {c} and the manifest does not ship it")]);
    assert_eq!(
        checked(&r, &text("")),
        [format!("veredas-core builds `extra` at {c} and the manifest does not ship it"), format!("veredas-core builds `servido` at {c} and the manifest does not ship it")]
    );
    assert_eq!(checked(&r, &text("\"extra\", \"servido\", \"outro\"")), [format!("veredas-core builds no `outro` at {c}")]);
    // A workspace cargo cannot read is refused with cargo's reason.
    r.write("crates/veredas-velho/Cargo.toml", "[package]\nname = 3\n");
    let c2 = r.commit("a manifest cargo refuses");
    let mut refusals = Vec::new();
    manifest::components_at(r.path(), &c2, &mut refusals).unwrap();
    assert_eq!(refusals.len(), 1);
    assert!(refusals[0].starts_with(&format!("commit {c2}: cargo cannot read its workspace: error")), "{refusals:?}");
    assert!(refusals[0].contains("invalid type: integer `3`, expected a string"), "cargo's reason: {refusals:?}");
    assert!(!refusals[0].contains("alforge-tree-"), "no scratch path in the reason: {refusals:?}");
    // A member the commit does not hold: cargo's cause, not only its first line.
    std::fs::remove_dir_all(r.path().join("crates/veredas-velho")).unwrap();
    let c3 = r.commit("a member gone");
    let mut refusals = Vec::new();
    manifest::components_at(r.path(), &c3, &mut refusals).unwrap();
    assert_eq!(refusals.len(), 1);
    assert!(refusals[0].contains("crates/veredas-velho") && refusals[0].contains("No such file or directory"), "{refusals:?}");
}

#[test]
fn settings_outside_the_history_change_nothing_that_is_read() {
    let r = suite();
    r.write(".gitattributes", "crates/veredas-maquinar/Cargo.toml filter=muda\n");
    let c = r.commit("the suite, a filter named in the tree");
    let mut refusals = Vec::new();
    let plain = manifest::components_at(r.path(), &c, &mut refusals).unwrap();
    assert_eq!(refusals, Vec::<String>::new());
    let porteiro: Vec<&String> = plain["veredas-portal"].bins.iter().collect();
    assert_eq!(porteiro, ["porteiro", "veredas-portal"]);
    // Export rules in the repository's own attributes, a local attributes file, a smudge filter:
    // none in the history, none changing what is read.
    r.write(".git/info/attributes", "crates/veredas-portal/src/bin/** export-ignore\ncrates/veredas-core export-ignore\n");
    let global = r.path().join(".git/elsewhere-attributes");
    std::fs::write(&global, "*.rs export-ignore\n").unwrap();
    r.git(&["config", "core.attributesFile", &global.display().to_string()]);
    r.git(&["config", "filter.muda.smudge", "sed s/2.1.0/9.9.9/"]);
    let mut refusals = Vec::new();
    assert_eq!(manifest::components_at(r.path(), &c, &mut refusals).unwrap(), plain);
    assert_eq!(refusals, Vec::<String>::new());
    let text = matching("2.0.0", &c);
    assert_eq!(checked(&r, &text), Vec::<String>::new());
    assert_eq!(
        checked(&r, &text.replace("bins = [\"porteiro\", \"veredas-portal\"]", "bins = [\"veredas-portal\"]")),
        vec![format!("veredas-portal builds `porteiro` at {c} and the manifest does not ship it")]
    );
    // The export itself writes the files as stored, an executable's mode kept.
    let out = tempfile::tempdir().unwrap();
    std::fs::set_permissions(r.path().join("crates/veredas-maquinar/src/main.rs"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let c2 = r.commit("an executable file");
    let n = alforge::git::export_tree(r.path(), &c2, &["crates/veredas-maquinar"], out.path()).unwrap();
    assert_eq!(n, 3);
    let m = out.path().join("crates/veredas-maquinar");
    assert_eq!(std::fs::read_to_string(m.join("Cargo.toml")).unwrap(), "[package]\nname = \"veredas-maquinar\"\nversion = \"2.1.0\"\nedition = \"2024\"\n");
    assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(m.join("src/main.rs")).unwrap().permissions()) & 0o777, 0o755);
    assert!(!out.path().join("crates/veredas-portal").exists(), "only the paths asked for");
}

#[test]
fn a_scratch_folder_reached_through_a_link_and_calls_at_once_read_the_same() {
    let r = suite();
    let c = r.commit("the suite");
    let mut refusals = Vec::new();
    let plain = manifest::components_at(r.path(), &c, &mut refusals).unwrap();
    assert_eq!((plain.len(), refusals.len()), (3, 0));
    let real = tempfile::tempdir().unwrap();
    let holder = tempfile::tempdir().unwrap();
    let link = holder.path().join("link");
    std::os::unix::fs::symlink(real.path(), &link).unwrap();
    let mut refusals = Vec::new();
    assert_eq!(manifest::components_at_in(r.path(), &c, &link, &mut refusals).unwrap(), plain);
    assert_eq!(refusals, Vec::<String>::new());
    std::thread::scope(|scope| {
        let calls: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    let mut refusals = Vec::new();
                    let held = manifest::components_at(r.path(), &c, &mut refusals).unwrap();
                    (held, refusals)
                })
            })
            .collect();
        for call in calls {
            let (held, refusals) = call.join().unwrap();
            assert_eq!((held, refusals), (plain.clone(), Vec::<String>::new()));
        }
    });
    assert_eq!(std::fs::read_dir(real.path()).unwrap().count(), 0, "no scratch folder left behind");
}

#[test]
fn replace_refs_and_grafts_change_neither_objects_nor_ancestry() {
    let r = suite();
    let c = r.commit("the suite");
    let text = matching("2.0.0", &c);
    let core_blob = r.git(&["rev-parse", &format!("{c}:crates/veredas-core/Cargo.toml")]);
    r.write("other-core.toml", "[package]\nname = \"veredas-core\"\nversion = \"9.9.9\"\nedition = \"2024\"\n\n[[bin]]\nname = \"intruso\"\npath = \"src/lib.rs\"\n");
    let fake = r.git(&["hash-object", "-w", "other-core.toml"]);
    std::fs::remove_file(r.path().join("other-core.toml")).unwrap();
    r.git(&["replace", &core_blob, &fake]);
    assert!(r.git(&["show", &format!("{c}:crates/veredas-core/Cargo.toml")]).contains("9.9.9"), "git itself reads the replacement");
    assert_eq!(checked(&r, &text), Vec::<String>::new(), "the true manifest still checks");
    assert_eq!(
        checked(&r, &text.replace("name = \"veredas-core\"\nversion = \"2.0.0\"", "name = \"veredas-core\"\nversion = \"9.9.9\"\nbins = [\"intruso\"]")),
        vec![format!("veredas-core is 2.0.0 at {c}, not 9.9.9"), format!("veredas-core builds no `intruso` at {c}")]
    );
    r.git(&["replace", "-d", &core_blob]);
    // A side commit made to look like an ancestor, by a replace graft and by the grafts file.
    r.git(&["checkout", "-q", "-b", "side"]);
    r.write("docs/side.md", "a side branch\n");
    let side = r.commit("on a side branch");
    r.git(&["checkout", "-q", "main"]);
    r.write("docs/later.md", "later\n");
    let later = r.commit("later on main");
    let not_ancestor = vec![format!("commit {side} is not an ancestor of HEAD: a release is cut from the history it is committed in")];
    r.git(&["replace", "--graft", &later, &c, &side]);
    assert_eq!(checked(&r, &matching("2.0.0", &side)), not_ancestor);
    r.git(&["replace", "-d", &later]);
    r.write(".git/info/grafts", &format!("{later} {c} {side}\n"));
    assert_eq!(checked(&r, &matching("2.0.0", &side)), not_ancestor);
}

#[test]
fn a_tree_holding_a_link_or_a_name_that_is_not_utf8_is_refused_by_its_path() {
    let refused_at = |r: &Repo, c: &str| {
        let mut refusals = Vec::new();
        let held = manifest::components_at(r.path(), c, &mut refusals).unwrap();
        assert!(held.is_empty());
        refusals
    };
    let link = |r: &Repo, at: &str, to: &str| {
        let p = r.path().join(at);
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_dir_all(&p);
        std::os::unix::fs::symlink(to, p).unwrap();
    };
    // An absolute link, and one climbing out.
    for to in ["/etc/hostname", "../../../outside/Cargo.toml"] {
        let r = suite();
        link(&r, "crates/veredas-core/Cargo.toml", to);
        let c = r.commit("a link out of the tree");
        assert_eq!(refused_at(&r, &c), vec![format!("commit {c}: the link `crates/veredas-core/Cargo.toml`: a release's tree holds no link, which could lead outside the history")]);
    }
    // A pair of links that, read as text, stays inside and, on disk, reaches out.
    let r = suite();
    link(&r, "crates/veredas-core/r", "../..");
    link(&r, "crates/veredas-core/Cargo.toml", "r/../../outside.toml");
    let c = r.commit("a chained pair of links");
    assert_eq!(refused_at(&r, &c), vec![format!("commit {c}: the link `crates/veredas-core/Cargo.toml`: a release's tree holds no link, which could lead outside the history")]);
    // A member folder that is itself a link.
    let r = suite();
    std::fs::rename(r.path().join("crates/veredas-portal"), r.path().join("fonte")).unwrap();
    link(&r, "crates/veredas-portal", "../fonte");
    let c = r.commit("a member folder as a link");
    assert_eq!(refused_at(&r, &c), vec![format!("commit {c}: the link `crates/veredas-portal`: a release's tree holds no link, which could lead outside the history")]);
    // A file name that is not UTF-8.
    let r = suite();
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::OsStr::from_bytes(b"\xff.rs");
    std::fs::write(r.path().join("crates/veredas-core/src").join(name), "fn main() {}\n").unwrap();
    let c = r.commit("a name that is not UTF-8");
    let refusals = refused_at(&r, &c);
    assert_eq!(refusals.len(), 1);
    assert!(refusals[0].starts_with(&format!("commit {c}: the path `crates/veredas-core/src/")) && refusals[0].ends_with("` is not UTF-8: a release's tree names its files in UTF-8"), "{refusals:?}");
}

#[test]
fn nothing_outside_the_commits_tree_is_read_or_written() {
    // A path dependency reaching out of the tree, refused whether or not the file it names exists.
    let r = suite();
    r.write(
        "crates/veredas-core/Cargo.toml",
        "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nfora = { path = \"../../../../fora\" }\n",
    );
    let c = r.commit("a path dependency out of the tree");
    for planted in [false, true] {
        let parent = tempfile::tempdir().unwrap();
        if planted {
            std::fs::create_dir_all(parent.path().join("fora/src")).unwrap();
            std::fs::write(parent.path().join("fora/Cargo.toml"), "[package]\nname = \"fora\"\nversion = \"1.0.0\"\nedition = \"2024\"\n").unwrap();
            std::fs::write(parent.path().join("fora/src/lib.rs"), "\n").unwrap();
        }
        let mut refusals = Vec::new();
        let held = manifest::components_at_in(r.path(), &c, parent.path(), &mut refusals).unwrap();
        assert!(held.is_empty(), "planted: {planted}");
        assert_eq!(refusals.len(), 1, "planted: {planted}: {refusals:?}");
        if planted {
            assert_eq!(refusals[0], format!("commit {c}: the package `veredas-core` depends on `fora` by a path outside the commit's tree"));
        } else {
            assert!(refusals[0].starts_with(&format!("commit {c}: cargo cannot read its workspace: ")), "{refusals:?}");
        }
    }
    // A root that is no workspace: refused before cargo looks above the tree.
    let r = Repo::new();
    r.write("Cargo.toml", "[package]\nname = \"veredas-raiz\"\nversion = \"2.0.0\"\n");
    r.write("src/lib.rs", "\n");
    let c = r.commit("a package at the root");
    let parent = tempfile::tempdir().unwrap();
    std::fs::write(parent.path().join("Cargo.toml"), "[workspace]\nresolver = \"3\"\nmembers = [\"alforge-tree-*/tree\", \"crates/*\"]\n").unwrap();
    let mut refusals = Vec::new();
    assert!(manifest::components_at_in(r.path(), &c, parent.path(), &mut refusals).unwrap().is_empty());
    assert_eq!(refusals, vec![format!("commit {c}: its Cargo.toml is no workspace (`[workspace]`): cargo would look for one above the tree")]);
    // A tree whose entry is `..` (git mktree makes one): refused, nothing written outside.
    let r = suite();
    let c = r.commit("the suite");
    std::fs::write(r.path().join("planted.txt"), "planted\n").unwrap();
    let blob = r.git(&["hash-object", "-w", "planted.txt"]);
    std::fs::remove_file(r.path().join("planted.txt")).unwrap();
    let mktree = |listing: String| -> String {
        let mut child = Command::new("git").arg("-C").arg(r.path()).arg("mktree").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
        use std::io::Write;
        child.stdin.take().unwrap().write_all(listing.as_bytes()).unwrap();
        String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap().trim().to_string()
    };
    let inner = mktree(format!("100644 blob {blob}\tplanted.txt\n"));
    let up = mktree(format!("040000 tree {inner}\t..\n"));
    let root_listing = r.git(&["ls-tree", &c]);
    let root = mktree(format!("{root_listing}\n040000 tree {up}\t..\n"));
    let escape = r.git(&["commit-tree", &root, "-p", &c, "-m", "a dot-dot entry"]);
    let parent = tempfile::tempdir().unwrap();
    let mut refusals = Vec::new();
    assert!(manifest::components_at_in(r.path(), &escape, parent.path(), &mut refusals).unwrap().is_empty());
    assert_eq!(refusals, vec![format!("commit {escape}: the path `../../planted.txt` has a `..`, `.` or empty part: it would be written outside its place")]);
    assert_eq!(std::fs::read_dir(parent.path()).unwrap().count(), 0, "nothing written, nothing left");
}

#[test]
fn a_release_whose_commit_is_absent_hides_no_other_refusal() {
    let r = suite();
    let c1 = r.commit("the suite");
    r.write("crates/veredas-portal/src/main.rs", "fn main() { println!(\"changed\"); }\n");
    let c2 = r.commit("portal changed, its version not bumped");
    let load = |rel: &str, c: &str| (PathBuf::from(rel), manifest::load(&matching(rel, c)).unwrap());
    let absent = "0123456789abcdef0123456789abcdef01234567";
    let all: Vec<(PathBuf, Manifest)> = vec![load("2.0.0", &c1), load("2.0.1", &c2), load("2.0.2", absent)];
    assert_eq!(
        manifest::check_together(r.path(), &all).unwrap(),
        vec!["veredas-portal 2.0.0-alpha.3 is pinned by releases 2.0.0 and 2.0.1 at different build inputs (crates/veredas-portal/): a version names everything its build reads".to_string()]
    );
    // Through the executable, every refusal said: the absent commit's and the one tree's.
    for (rel, c) in [("2.0.0", c1.as_str()), ("2.0.1", c2.as_str()), ("2.0.2", absent)] {
        r.write(&format!("releases/{rel}.toml"), &matching(rel, c));
    }
    r.commit("three releases");
    let out = Command::new(env!("CARGO_BIN_EXE_alforge")).arg("check").current_dir(r.path()).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains(&format!("commit {absent} is not in the repository")), "{err}");
    assert!(err.contains("veredas-portal 2.0.0-alpha.3 is pinned by releases 2.0.0 and 2.0.1 at different build inputs (crates/veredas-portal/)"), "{err}");
}

#[test]
fn an_executable_named_in_any_script_is_listed_and_a_glob_in_the_scratch_path_is_named() {
    let r = suite();
    r.write("crates/veredas-maquinar/src/bin/ação.rs", "fn main() {}\n");
    let c = r.commit("a bin named in Portuguese");
    let text = matching("2.0.0", &c).replace("bins = [\"veredas-maquinar\"]", "bins = [\"ação\", \"veredas-maquinar\"]");
    assert_eq!(checked(&r, &text), Vec::<String>::new());
    // The scratch folder lies in the tool's cache, whatever TMPDIR says; a parent with a glob
    // character is refused by name, never read by cargo as a pattern.
    let holder = tempfile::tempdir().unwrap();
    let globbed = holder.path().join("t[1]");
    std::fs::create_dir_all(&globbed).unwrap();
    let mut refusals = Vec::new();
    assert!(manifest::components_at_in(r.path(), &c, &globbed, &mut refusals).unwrap().is_empty());
    assert_eq!(refusals, vec![format!("the scratch folder's parent {} holds a glob character cargo would read as a pattern", globbed.display())]);
}

#[test]
fn a_commit_whose_tree_does_not_read_is_its_own_refusal_and_hides_none() {
    let r = suite();
    let c1 = r.commit("the suite");
    r.write("crates/veredas-portal/src/main.rs", "fn main() { println!(\"changed\"); }\n");
    let c2 = r.commit("portal changed, its version not bumped");
    let mut ws = WORKSPACE.as_bytes().to_vec();
    ws.extend_from_slice(b"# caf\xe9\n");
    std::fs::write(r.path().join("Cargo.toml"), ws).unwrap();
    let c3 = r.commit("a root manifest that is not UTF-8");
    for (rel, c) in [("2.0.0", c1.as_str()), ("2.0.1", c2.as_str()), ("2.0.2", c3.as_str())] {
        r.write(&format!("releases/{rel}.toml"), &matching(rel, c));
    }
    r.commit("three releases");
    let mut refusals = Vec::new();
    assert!(manifest::components_at(r.path(), &c3, &mut refusals).unwrap().is_empty());
    assert_eq!(refusals, vec![format!("commit {c3}: its Cargo.toml is not UTF-8")]);
    let out = Command::new(env!("CARGO_BIN_EXE_alforge")).arg("check").current_dir(r.path()).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let releases = r.path().canonicalize().unwrap().join("releases");
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        format!(
            "{}: commit {c3}: its Cargo.toml is not UTF-8\nveredas-portal 2.0.0-alpha.3 is pinned by releases 2.0.0 and 2.0.1 at different build inputs (crates/veredas-portal/): a version names everything its build reads\n",
            releases.join("2.0.2.toml").display()
        ),
        "said line for line, no false one"
    );
    // The unreadable release first: it charges no other release and hides nothing.
    for (rel, c) in [("2.0.0", c3.as_str()), ("2.0.1", c1.as_str()), ("2.0.2", c2.as_str())] {
        r.write(&format!("releases/{rel}.toml"), &matching(rel, c));
    }
    r.commit("the unreadable release first");
    let out = Command::new(env!("CARGO_BIN_EXE_alforge")).arg("check").current_dir(r.path()).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        format!(
            "{}: commit {c3}: its Cargo.toml is not UTF-8\nveredas-portal 2.0.0-alpha.3 is pinned by releases 2.0.1 and 2.0.2 at different build inputs (crates/veredas-portal/): a version names everything its build reads\n",
            releases.join("2.0.0.toml").display()
        )
    );
}

#[test]
fn a_cache_reached_through_a_link_and_a_dot_dot_reads_where_the_tree_was_written() {
    let r = suite();
    let c = r.commit("the suite");
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("far/away")).unwrap();
    std::fs::create_dir_all(d.path().join("home")).unwrap();
    std::os::unix::fs::symlink(d.path().join("far/away"), d.path().join("home/lnk")).unwrap();
    std::fs::create_dir_all(d.path().join("far/cache")).unwrap();
    let odd = d.path().join("home/lnk/../cache");
    let mut refusals = Vec::new();
    let held = manifest::components_at_in(r.path(), &c, &odd, &mut refusals).unwrap();
    assert_eq!((held.len(), refusals), (3, Vec::<String>::new()));
}

#[test]
fn a_relative_cache_holding_a_glob_character_is_judged_where_it_lies() {
    let holder = tempfile::tempdir().unwrap();
    let place = holder.path().join("t[1]");
    std::fs::create_dir_all(&place).unwrap();
    let r = suite();
    let c = r.commit("the suite");
    r.write("releases/2.0.0.toml", &matching("2.0.0", &c));
    r.commit("a release");
    // The repository cloned under `t[1]`, the cache named relative to it.
    let inside = place.join("repo");
    let clone = Command::new("git").args(["clone", "-q"]).arg(r.path()).arg(&inside).output().unwrap();
    assert!(clone.status.success());
    let out = Command::new(env!("CARGO_BIN_EXE_alforge")).arg("check").env("ALFORGE_CACHE", "relcache").current_dir(&inside).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8(out.stderr).unwrap();
    let parent = inside.join("relcache/tmp");
    assert!(err.contains(&format!("the scratch folder's parent {} holds a glob character cargo would read as a pattern", parent.display())), "{err}");
}

#[test]
fn the_folder_is_judged_whole_and_a_shallow_clone_refused() {
    let r = suite();
    let c1 = r.commit("the suite");
    r.write("releases/2.0.0.toml", &matching("2.0.0", &c1));
    r.commit("release 2.0.0");
    r.write("docs/a.md", "a\n");
    r.commit("later");
    // `check` takes no file: a manifest is never judged apart from its folder.
    let named = Command::new(env!("CARGO_BIN_EXE_alforge")).args(["check", "releases/2.0.0.toml"]).current_dir(r.path()).output().unwrap();
    assert_eq!(named.status.code(), Some(1));
    let whole = Command::new(env!("CARGO_BIN_EXE_alforge")).arg("check").current_dir(r.path()).output().unwrap();
    assert_eq!(whole.status.code(), Some(0), "{}", String::from_utf8_lossy(&whole.stderr));
    // A shallow clone holding the release's commit: refused by name, never "not an ancestor".
    let shallow = tempfile::tempdir().unwrap();
    let clone = Command::new("git").args(["clone", "-q", "--depth", "1"]).arg(format!("file://{}", r.path().display())).arg(shallow.path()).output().unwrap();
    assert!(clone.status.success());
    let fetch = Command::new("git").arg("-C").arg(shallow.path()).args(["fetch", "-q", "--depth", "1", "origin", &c1]).output().unwrap();
    assert!(fetch.status.success(), "{}", String::from_utf8_lossy(&fetch.stderr));
    let m = manifest::load(&matching("2.0.0", &c1)).unwrap();
    assert_eq!(
        manifest::check(shallow.path(), &m).unwrap(),
        vec!["the repository is a shallow clone: its history is cut, and a release is checked against the whole of it".to_string()]
    );
}

#[test]
fn a_repository_at_an_odd_path_a_root_that_does_not_parse_and_braces_in_the_scratch_path() {
    // A repository whose path ends in a space: its releases are found and judged.
    let r = suite();
    let c = r.commit("the suite");
    r.write("releases/2.0.0.toml", &matching("2.0.0", &c).replace("version = \"2.1.0\"", "version = \"9.9.9\""));
    r.commit("a false release");
    let holder = tempfile::tempdir().unwrap();
    let odd = holder.path().join("b ");
    let clone = Command::new("git").args(["clone", "-q"]).arg(r.path()).arg(&odd).output().unwrap();
    assert!(clone.status.success());
    let out = Command::new(env!("CARGO_BIN_EXE_alforge")).arg("check").current_dir(&odd).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        format!("{}: veredas-maquinar is 2.1.0 at {c}, not 9.9.9\n", odd.canonicalize().unwrap().join("releases/2.0.0.toml").display())
    );
    // A root manifest that does not parse: cargo's reason, not "no workspace".
    let r = suite();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"tools/ferramenta\", \"crates/*\"\n");
    let c = r.commit("a root manifest that does not parse");
    let mut refusals = Vec::new();
    assert!(manifest::components_at(r.path(), &c, &mut refusals).unwrap().is_empty());
    assert_eq!(refusals.len(), 1);
    assert!(refusals[0].starts_with(&format!("commit {c}: cargo cannot read its workspace: ")), "{refusals:?}");
    assert!(!refusals[0].contains("no workspace"), "{refusals:?}");
    // Braces and `]` in the scratch folder's path are no pattern to cargo: the members are found.
    let r = suite();
    let c = r.commit("the suite");
    for name in ["k{1}", "k]1", "k}1"] {
        let parent = holder.path().join(name);
        std::fs::create_dir_all(&parent).unwrap();
        let mut refusals = Vec::new();
        let held = manifest::components_at_in(r.path(), &c, &parent, &mut refusals).unwrap();
        assert_eq!((held.len(), refusals), (3, Vec::<String>::new()), "{name}");
    }
}

#[test]
fn a_submodule_a_sha256_repository_and_a_parent_that_is_not_utf8_are_refused_by_name() {
    // A gitlink under crates/: refused by its path, never left out without a word.
    let r = suite();
    let c = r.commit("the suite");
    r.git(&["update-index", "--add", "--cacheinfo", &format!("160000,{c},crates/veredas-x")]);
    r.git(&["commit", "-q", "-m", "a submodule"]);
    let with = r.git(&["rev-parse", "HEAD"]);
    let mut refusals = Vec::new();
    assert!(manifest::components_at(r.path(), &with, &mut refusals).unwrap().is_empty());
    assert_eq!(refusals, vec![format!("commit {with}: the submodule `crates/veredas-x`: a release's tree holds no submodule, whose code its history does not hold")]);
    // A repository of SHA-256 ids, a branch named like a SHA-1 id: refused by name.
    let d = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("git").arg("-C").arg(d.path()).args(["-c", "user.name=e", "-c", "user.email=e@example.invalid"]).args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    git(&["init", "-q", "--object-format=sha256", "-b", "main"]);
    std::fs::write(d.path().join("Cargo.toml"), "[workspace]\nresolver = \"3\"\nmembers = []\n").unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "a sha256 repository"]);
    let name = "0123456789abcdef0123456789abcdef01234567";
    git(&["branch", name]);
    let text = matching("2.0.0", name);
    assert_eq!(manifest::check(d.path(), &manifest::load(&text).unwrap()).unwrap(), vec!["the repository names its objects by sha256, not sha1: a release's commit is a SHA-1 id".to_string()]);
    // In a SHA-1 repository, a branch named like an id is no commit's own id.
    let r = suite();
    let c = r.commit("the suite");
    let fake = "0123456789abcdef0123456789abcdef01234567";
    r.git(&["branch", fake, &c]);
    assert!(alforge::git::is_commit_id(r.path(), &c).unwrap());
    assert!(!alforge::git::is_commit_id(r.path(), fake).unwrap());
    assert_eq!(checked(&r, &matching("2.0.0", &c)), Vec::<String>::new());
    // SHA-1 reads a 40-hex string as an id first: the branch is never taken for it.
    assert_eq!(checked(&r, &matching("2.0.0", fake)), vec![format!("commit {fake} is not in the repository")]);
    // A scratch parent that is not UTF-8: named, never handed to cargo.
    use std::os::unix::ffi::OsStrExt;
    let holder = tempfile::tempdir().unwrap();
    let parent = holder.path().join(std::ffi::OsStr::from_bytes(b"caf\xe9"));
    std::fs::create_dir_all(&parent).unwrap();
    let mut refusals = Vec::new();
    assert!(manifest::components_at_in(r.path(), &c, &parent, &mut refusals).unwrap().is_empty());
    assert_eq!(refusals.len(), 1);
    assert!(refusals[0].ends_with("is not UTF-8: cargo takes no such path"), "{refusals:?}");
}

#[test]
fn a_false_pin_charges_no_true_release_and_hides_no_conflict() {
    let run = |r: &Repo| {
        let out = Command::new(env!("CARGO_BIN_EXE_alforge")).arg("check").current_dir(r.path()).output().unwrap();
        (out.status.code(), String::from_utf8(out.stderr).unwrap())
    };
    // Case a: portal absent at the first release's commit, which lists it all the same. The
    // workspace's members by a glob, so its manifest is one at every commit and charges no one.
    let r = suite();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"tools/ferramenta\", \"crates/*\"]\n");
    let portal: Vec<(String, Vec<u8>)> = ["Cargo.toml", "src/main.rs", "src/bin/porteiro.rs"]
        .iter()
        .map(|f| (format!("crates/veredas-portal/{f}"), std::fs::read(r.path().join("crates/veredas-portal").join(f)).unwrap()))
        .collect();
    std::fs::remove_dir_all(r.path().join("crates/veredas-portal")).unwrap();
    let c0 = r.commit("no portal yet");
    for (f, bytes) in &portal {
        r.write(f, std::str::from_utf8(bytes).unwrap());
    }
    let c1 = r.commit("portal joins");
    r.write("crates/veredas-portal/src/main.rs", "fn main() { println!(\"changed\"); }\n");
    let c2 = r.commit("portal changed, its version not bumped");
    for (rel, c) in [("2.0.0", c0.as_str()), ("2.0.1", c1.as_str()), ("2.0.2", c2.as_str())] {
        r.write(&format!("releases/{rel}.toml"), &matching(rel, c));
    }
    r.commit("three releases, the first false");
    let releases = r.path().canonicalize().unwrap().join("releases");
    assert_eq!(
        run(&r),
        (
            Some(2),
            format!(
                "{}: veredas-portal is no component at {c0}\nveredas-portal 2.0.0-alpha.3 is pinned by releases 2.0.1 and 2.0.2 at different build inputs (crates/veredas-portal/): a version names everything its build reads\n",
                releases.join("2.0.0.toml").display()
            )
        )
    );
    // Case b: the first release states a version its commit does not hold; two true releases at
    // one commit after it are charged with nothing.
    let r = suite();
    r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0-alpha.2\"\nedition = \"2024\"\n\n[[bin]]\nname = \"veredas-portal\"\npath = \"src/main.rs\"\n");
    let c0 = r.commit("portal at alpha.2");
    r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0-alpha.3\"\nedition = \"2024\"\n\n[[bin]]\nname = \"veredas-portal\"\npath = \"src/main.rs\"\n");
    let c1 = r.commit("portal at alpha.3");
    for (rel, c) in [("2.0.0", c0.as_str()), ("2.0.1", c1.as_str()), ("2.0.2", c1.as_str())] {
        r.write(&format!("releases/{rel}.toml"), &matching(rel, c));
    }
    r.commit("three releases, the first false");
    let releases = r.path().canonicalize().unwrap().join("releases");
    assert_eq!(
        run(&r),
        (Some(2), format!("{}: veredas-portal is 2.0.0-alpha.2 at {c0}, not 2.0.0-alpha.3\n", releases.join("2.0.0.toml").display()))
    );
}

#[test]
fn an_annotated_tags_id_is_no_commit() {
    let r = suite();
    let c = r.commit("the suite");
    r.git(&["tag", "-a", "suite-2.0.0", "-m", "a tag"]);
    let tag = r.git(&["rev-parse", "suite-2.0.0"]);
    assert_ne!(tag, c);
    assert_eq!(checked(&r, &matching("2.0.0", &tag)), vec![format!("{tag} names a tag, not a commit: a release names the commit itself")]);
    assert_eq!(checked(&r, &matching("2.0.0", &c)), Vec::<String>::new());
}

#[test]
fn a_commit_not_there_or_not_an_ancestor_is_refused() {
    let r = suite();
    let c = r.commit("the suite");
    let absent = "0123456789abcdef0123456789abcdef01234567";
    assert_eq!(checked(&r, &matching("2.0.0", absent)), vec![format!("commit {absent} is not in the repository")]);
    r.git(&["checkout", "-q", "-b", "side"]);
    r.write("docs/side.md", "a side branch\n");
    let side = r.commit("on a side branch");
    r.git(&["checkout", "-q", "main"]);
    assert_eq!(
        checked(&r, &matching("2.0.0", &side)),
        vec![format!("commit {side} is not an ancestor of HEAD: a release is cut from the history it is committed in")]
    );
    assert_eq!(checked(&r, &matching("2.0.0", &c)), Vec::<String>::new());
}

#[test]
fn a_version_names_one_tree_across_releases() {
    let r = suite();
    let c1 = r.commit("the suite");
    r.write("docs/notes.md", "nothing of the components\n");
    let c2 = r.commit("docs alone");
    r.write("crates/veredas-portal/src/main.rs", "fn main() { println!(\"changed\"); }\n");
    let c3 = r.commit("portal changed, its version not bumped");
    let load = |rel: &str, c: &str| (PathBuf::from(rel), manifest::load(&matching(rel, c)).unwrap());
    let same: Vec<(PathBuf, Manifest)> = vec![load("2.0.0", &c1), load("2.0.1", &c2)];
    assert_eq!(manifest::check_together(r.path(), &same).unwrap(), Vec::<String>::new());
    let moved: Vec<(PathBuf, Manifest)> = vec![load("2.0.0", &c1), load("2.0.1", &c2), load("2.0.2", &c3)];
    assert_eq!(
        manifest::check_together(r.path(), &moved).unwrap(),
        vec!["veredas-portal 2.0.0-alpha.3 is pinned by releases 2.0.0 and 2.0.2 at different build inputs (crates/veredas-portal/): a version names everything its build reads".to_string()]
    );
}

#[test]
fn a_releases_folder_holds_manifests_named_after_their_release() {
    let r = suite();
    let c = r.commit("the suite");
    let dir = r.path().join("releases");
    let (none, no_refusal) = manifest::load_dir(&dir);
    assert!(none.is_empty() && no_refusal.is_empty(), "no folder, no release");
    r.write("releases/2.0.0.toml", &matching("2.0.0", &c));
    let (loaded, refusals) = manifest::load_dir(&dir);
    assert_eq!((loaded.len(), refusals.len()), (1, 0));
    assert_eq!(loaded[0].1.release.to_string(), "2.0.0");
    r.write("releases/2.0.1.toml", &matching("2.0.2", &c));
    r.write("releases/notes.md", "not a manifest\n");
    let (loaded, refusals) = manifest::load_dir(&dir);
    let names: Vec<String> = loaded.iter().map(|(_, m)| m.release.to_string()).collect();
    assert_eq!(names, ["2.0.0", "2.0.2"], "what reads is still read beside what is refused");
    assert_eq!(
        refusals,
        vec![
            format!("{}: the file is named `2.0.1.toml`, not after its release 2.0.2", dir.join("2.0.1.toml").display()),
            format!("{}: a releases folder holds manifests (`<release>.toml`) alone", dir.join("notes.md").display()),
        ]
    );
}

#[test]
fn the_executable_checks_a_repositorys_releases_and_says_why_one_is_refused() {
    let r = suite();
    let c = r.commit("the suite");
    r.write("releases/2.0.0.toml", &matching("2.0.0", &c));
    r.commit("release 2.0.0");
    let run = || Command::new(env!("CARGO_BIN_EXE_alforge")).arg("check").current_dir(r.path().join("crates")).output().unwrap();
    let out = run();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("{}: release 2.0.0 at {}, 3 components, checked\n", r.path().canonicalize().unwrap().join("releases/2.0.0.toml").display(), &c[..12])
    );
    r.write("releases/2.0.0.toml", &matching("2.0.0", &c).replace("version = \"2.1.0\"", "version = \"2.1.1\""));
    let out = run();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        format!("{}: veredas-maquinar is 2.1.0 at {c}, not 2.1.1\n", r.path().canonicalize().unwrap().join("releases/2.0.0.toml").display())
    );
    // A file that is no manifest beside one that does not check: both said, the exit 2.
    r.write("releases/notes.md", "not a manifest\n");
    let out = run();
    assert_eq!(out.status.code(), Some(2));
    let releases = r.path().canonicalize().unwrap().join("releases");
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        format!(
            "{}: a releases folder holds manifests (`<release>.toml`) alone\n{}: veredas-maquinar is 2.1.0 at {c}, not 2.1.1\n",
            releases.join("notes.md").display(),
            releases.join("2.0.0.toml").display()
        )
    );
    let text = "usage: alforge check\n       alforge cut <release> [--trial] [--out <dir>]\n       alforge cut <release> --plan\n       alforge components <commit> [--release <release>]\n       alforge maquina <release>\n       alforge prova <release>\n";
    let usage = Command::new(env!("CARGO_BIN_EXE_alforge")).output().unwrap();
    assert_eq!(usage.status.code(), Some(1));
    assert_eq!(String::from_utf8(usage.stderr).unwrap(), text);
    // A plan is a real cut's, against `releases/`: with a trial or another folder, a usage error.
    for args in [&["cut", "2.1.0", "--plan", "--trial"][..], &["cut", "2.1.0", "--out", "elsewhere", "--plan"][..]] {
        let usage = Command::new(env!("CARGO_BIN_EXE_alforge")).args(args).current_dir(r.path()).output().unwrap();
        assert_eq!(usage.status.code(), Some(1), "{args:?}");
        assert_eq!(String::from_utf8(usage.stderr).unwrap(), text, "{args:?}");
    }
}

#[test]
fn every_release_of_this_repository_checks_against_its_history() {
    let root = repo_root().canonicalize().unwrap();
    let (all, refusals) = manifest::load_dir(&root.join("releases"));
    assert_eq!(refusals, Vec::<String>::new());
    let names: Vec<String> = all.iter().map(|(_, m)| m.release.to_string()).collect();
    assert!(names.iter().any(|n| n == "2.0.0-alpha.1"), "the first release is in releases/: {names:?}");
    for (p, m) in &all {
        assert_eq!(manifest::check(&root, m).unwrap(), Vec::<String>::new(), "{}", p.display());
    }
    assert_eq!(manifest::check_together(&root, &all).unwrap(), Vec::<String>::new());
}

const SERDE: &str = "[[package]]\nname = \"serde\"\nversion = \"1.0.200\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = \"aaaa\"\n";
const TEMPFILE: &str = "[[package]]\nname = \"tempfile\"\nversion = \"3.10.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = \"bbbb\"\n";
const ITOA: &str = "[[package]]\nname = \"itoa\"\nversion = \"1.0.11\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = \"cccc\"\n";

/// The lock file of [`wider`], with `serde`, `tempfile` and `itoa` as given.
fn lock(serde: &str, tempfile: &str, itoa: &str) -> String {
    format!(
        "version = 4\n\n[[package]]\nname = \"garfo\"\nversion = \"0.3.0\"\ndependencies = [\n \"itoa\",\n]\n\n{itoa}\n{serde}\n{tempfile}\n\
         [[package]]\nname = \"veredas-core\"\nversion = \"2.0.0\"\n\n\
         [[package]]\nname = \"veredas-maquinar\"\nversion = \"2.1.0\"\ndependencies = [\n \"garfo\",\n]\n\n\
         [[package]]\nname = \"veredas-portal\"\nversion = \"2.0.0-alpha.3\"\ndependencies = [\n \"serde\",\n \"tempfile\",\n \"veredas-core\",\n]\n"
    )
}

/// A suite whose portal uses core by path, `serde` for what it ships and `tempfile` for its tests
/// alone, both pinned by the lock file, and names two files outside its folder (a module by
/// `#[path]`, a text by `include_str!`); whose bench uses `garfo` by path, a fork kept in the tree
/// in a workspace of its own, excluded from the suite's, that uses `itoa`.
fn wider() -> Repo {
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-core\", \"crates/veredas-maquinar\", \"crates/veredas-portal\"]\nexclude = [\"forks/garfo\"]\n");
    r.write("Cargo.lock", &lock(SERDE, TEMPFILE, ITOA));
    r.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n");
    r.write("crates/veredas-core/src/lib.rs", "\n");
    r.write(
        "crates/veredas-portal/Cargo.toml",
        "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0-alpha.3\"\nedition = \"2024\"\n\n[[bin]]\nname = \"veredas-portal\"\npath = \"src/main.rs\"\n\n\
         [dependencies]\nveredas-core = { path = \"../veredas-core\" }\nserde = \"1\"\n\n[dev-dependencies]\ntempfile = \"3\"\n",
    );
    r.write("crates/veredas-portal/src/main.rs", "#[path = \"../../../docs/shared.rs\"]\nmod shared;\n\nfn main() {\n    let _ = include_str!(\"../../../docs/notes.txt\");\n}\n");
    r.write("crates/veredas-portal/src/bin/porteiro.rs", "fn main() {}\n");
    r.write("crates/veredas-portal/tests/reads.rs", "const DOC: &str = include_str!(\"../../../docs/test-only.md\");\n");
    r.write("docs/shared.rs", "pub fn shared() {}\n");
    r.write("docs/notes.txt", "notes\n");
    r.write("docs/test-only.md", "read by a test alone\n");
    r.write("docs/other.md", "named by nothing\n");
    r.write("crates/veredas-maquinar/Cargo.toml", "[package]\nname = \"veredas-maquinar\"\nversion = \"2.1.0\"\nedition = \"2024\"\n\n[dependencies]\ngarfo = { path = \"../../forks/garfo/lib\" }\n");
    r.write("crates/veredas-maquinar/src/main.rs", "fn main() {}\n");
    r.write("forks/garfo/Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"lib\"]\n\n[workspace.package]\nversion = \"0.3.0\"\n");
    r.write("forks/garfo/lib/Cargo.toml", "[package]\nname = \"garfo\"\nversion.workspace = true\nedition = \"2024\"\n\n[dependencies]\nitoa = \"1\"\n");
    r.write("forks/garfo/lib/src/lib.rs", "\n");
    r
}

/// The manifest that pins [`wider`]'s three components at `commit`.
fn pins(release: &str, commit: &str) -> (PathBuf, Manifest) {
    let text = format!(
        "format = \"veredas-release\"\nversion = 1\nrelease = \"{release}\"\ncommit = \"{commit}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\n\n\
         [[component]]\nname = \"veredas-core\"\nversion = \"2.0.0\"\n\n\
         [[component]]\nname = \"veredas-maquinar\"\nversion = \"2.1.0\"\nbins = [\"veredas-maquinar\"]\n\n\
         [[component]]\nname = \"veredas-portal\"\nversion = \"2.0.0-alpha.3\"\nbins = [\"porteiro\", \"veredas-portal\"]\n\n\
         [tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
    );
    (PathBuf::from(format!("{release}.toml")), manifest::load(&text).unwrap())
}

/// `edit` made on top of `base` and committed, the tree then put back at `base`: the commit.
fn changed(r: &Repo, base: &str, msg: &str, edit: impl FnOnce(&Repo)) -> String {
    edit(r);
    let c = r.commit(msg);
    r.git(&["reset", "-q", "--hard", base]);
    c
}

/// What `check_together` says of releases 2.0.0 at `a` and 2.0.1 at `b`.
fn together(r: &Repo, a: &str, b: &str) -> Vec<String> {
    manifest::check_together(r.path(), &[pins("2.0.0", a), pins("2.0.1", b)]).unwrap()
}

fn charged(component: &str, version: &str, inputs: &str) -> String {
    format!("{component} {version} is pinned by releases 2.0.0 and 2.0.1 at different build inputs ({inputs}): a version names everything its build reads")
}

#[test]
fn a_version_names_everything_its_build_reads_but_the_toolchain() {
    let r = wider();
    let c1 = r.commit("the suite");
    let held = manifest::components_at(r.path(), &c1, &mut Vec::new()).unwrap();
    let names = |n: &str| -> Vec<String> { held[n].inputs.as_ref().unwrap().0.keys().cloned().collect() };
    let root = [".cargo/config", ".cargo/config.toml", "Cargo.toml: resolver"];
    let with = |more: &[&str]| -> Vec<String> {
        let mut v: Vec<String> = root.iter().chain(more).map(|s| s.to_string()).collect();
        v.sort();
        v
    };
    // Portal: its folder and core's, the files it names, serde; never tempfile, its tests'
    // dependency alone, nor its tests and what they alone name (docs/questions.md Q445), nor the
    // workspace's manifest, which states nothing cargo reads to build it (Q442).
    assert_eq!(names("veredas-portal"), with(&["Cargo.lock: serde 1.0.200", "crates/veredas-core/", "crates/veredas-portal/", "crates/veredas-portal/tests/", "docs/notes.txt", "docs/shared.rs"]));
    assert_eq!(held["veredas-portal"].inputs.as_ref().unwrap().0["crates/veredas-portal/tests/"], alforge::inputs::LEFT_OUT);
    assert_eq!(held["veredas-portal"].inputs.as_ref().unwrap().0["Cargo.lock: serde 1.0.200"], "aaaa");
    assert_eq!(held["veredas-portal"].inputs.as_ref().unwrap().0[".cargo/config.toml"], "absent");
    // The bench: the fork's folder and its workspace's manifest, read by cargo there, and what the
    // fork uses.
    assert_eq!(names("veredas-maquinar"), with(&["Cargo.lock: itoa 1.0.11", "crates/veredas-maquinar/", "forks/garfo/Cargo.toml", "forks/garfo/lib/"]));
    assert_eq!(names("veredas-core"), with(&["crates/veredas-core/"]));
    assert_eq!(together(&r, &c1, &c1), Vec::<String>::new());

    // Each input changed alone, from the same commit: who is charged, by which input.
    type Case = (&'static str, Box<dyn FnOnce(&Repo)>, Vec<String>);
    let cases: Vec<Case> = vec![
        ("a file nothing names", Box::new(|r: &Repo| r.write("docs/other.md", "changed\n")), vec![]),
        ("a file portal's test alone names (Q445)", Box::new(|r: &Repo| r.write("docs/test-only.md", "changed\n")), vec![]),
        (
            "portal's test (Q445)",
            Box::new(|r: &Repo| r.write("crates/veredas-portal/tests/reads.rs", "const DOC: &str = include_str!(\"../../../docs/test-only.md\");\nconst MORE: u8 = 1;\n")),
            vec![],
        ),
        ("a test added to core (Q445)", Box::new(|r: &Repo| r.write("crates/veredas-core/tests/new.rs", "#[test]\nfn t() {}\n")), vec![]),
        ("a bench added to core (Q445)", Box::new(|r: &Repo| r.write("crates/veredas-core/benches/b.rs", "fn main() {}\n")), vec![]),
        (
            "a file `tests` beside core's sources, no folder of tests",
            Box::new(|r: &Repo| r.write("crates/veredas-core/tests", "a file\n")),
            vec![charged("veredas-core", "2.0.0", "crates/veredas-core/"), charged("veredas-portal", "2.0.0-alpha.3", "crates/veredas-core/")],
        ),
        (
            "a test folder deeper than the top, which goes into the library",
            Box::new(|r: &Repo| r.write("crates/veredas-core/src/tests/mod.rs", "\n")),
            vec![charged("veredas-core", "2.0.0", "crates/veredas-core/"), charged("veredas-portal", "2.0.0-alpha.3", "crates/veredas-core/")],
        ),
        (
            "core's code",
            Box::new(|r: &Repo| r.write("crates/veredas-core/src/lib.rs", "pub fn changed() {}\n")),
            vec![charged("veredas-core", "2.0.0", "crates/veredas-core/"), charged("veredas-portal", "2.0.0-alpha.3", "crates/veredas-core/")],
        ),
        ("the module portal names by #[path]", Box::new(|r: &Repo| r.write("docs/shared.rs", "pub fn changed() {}\n")), vec![charged("veredas-portal", "2.0.0-alpha.3", "docs/shared.rs")]),
        ("the text portal includes", Box::new(|r: &Repo| r.write("docs/notes.txt", "changed\n")), vec![charged("veredas-portal", "2.0.0-alpha.3", "docs/notes.txt")]),
        (
            "serde updated in the lock file",
            Box::new(|r: &Repo| r.write("Cargo.lock", &lock(&SERDE.replace("1.0.200", "1.0.201").replace("aaaa", "abab"), TEMPFILE, ITOA))),
            vec![charged("veredas-portal", "2.0.0-alpha.3", "Cargo.lock: serde 1.0.200, Cargo.lock: serde 1.0.201")],
        ),
        ("tempfile, portal's tests' alone, updated", Box::new(|r: &Repo| r.write("Cargo.lock", &lock(SERDE, &TEMPFILE.replace("3.10.0", "3.11.0"), ITOA))), vec![]),
        (
            "itoa's checksum, under the fork",
            Box::new(|r: &Repo| r.write("Cargo.lock", &lock(SERDE, TEMPFILE, &ITOA.replace("cccc", "cdcd")))),
            vec![charged("veredas-maquinar", "2.1.0", "Cargo.lock: itoa 1.0.11")],
        ),
        ("the fork's code", Box::new(|r: &Repo| r.write("forks/garfo/lib/src/lib.rs", "pub fn changed() {}\n")), vec![charged("veredas-maquinar", "2.1.0", "forks/garfo/lib/")]),
        (
            "the fork's workspace manifest",
            Box::new(|r: &Repo| r.write("forks/garfo/Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"lib\"]\n\n[workspace.package]\nversion = \"0.3.0\"\nedition = \"2024\"\n")),
            vec![charged("veredas-maquinar", "2.1.0", "forks/garfo/Cargo.toml")],
        ),
        (
            "the workspace's manifest",
            Box::new(|r: &Repo| {
                let t = std::fs::read_to_string(r.path().join("Cargo.toml")).unwrap();
                r.write("Cargo.toml", &format!("{t}\n[profile.release]\nlto = true\n"));
            }),
            vec![
                charged("veredas-core", "2.0.0", "Cargo.toml: profile.release"),
                charged("veredas-maquinar", "2.1.0", "Cargo.toml: profile.release"),
                charged("veredas-portal", "2.0.0-alpha.3", "Cargo.toml: profile.release"),
            ],
        ),
        (
            "a comment and a member list in the workspace's manifest (Q442)",
            Box::new(|r: &Repo| {
                let t = std::fs::read_to_string(r.path().join("Cargo.toml")).unwrap();
                r.write("Cargo.toml", &format!("# The suite.\n{}", t.replace("[\"crates/veredas-core\", ", "[\n    # The foundation.\n    \"crates/veredas-core\",\n    ")));
            }),
            vec![],
        ),
    ];
    for (what, edit, want) in cases {
        let c = changed(&r, &c1, what, edit);
        assert_eq!(together(&r, &c1, &c), want, "{what}");
    }
}

#[test]
fn build_inputs_that_do_not_read_are_refused_where_a_version_is_pinned_twice() {
    let r = wider();
    let c1 = r.commit("the suite");
    let unread = |component: &str, why: &str| format!("{component} is pinned by releases 2.0.0 and 2.0.1, and its build inputs at 2.0.1's commit do not read: {why}");
    // No lock file: what depends on a crate it would pin is refused; core, which depends on none,
    // is not.
    let c = changed(&r, &c1, "no lock file", |r| std::fs::remove_file(r.path().join("Cargo.lock")).unwrap());
    assert_eq!(
        together(&r, &c1, &c),
        [
            unread("veredas-maquinar 2.1.0", "garfo depends on `itoa` and the commit holds no Cargo.lock to pin it"),
            unread("veredas-portal 2.0.0-alpha.3", "veredas-portal depends on `serde` and the commit holds no Cargo.lock to pin it"),
        ]
    );
    // A lock file that is not the workspace's: portal not in it.
    let c = changed(&r, &c1, "a lock without portal", |r| {
        let l = lock(SERDE, TEMPFILE, ITOA);
        r.write("Cargo.lock", &l[..l.find("[[package]]\nname = \"veredas-portal\"").unwrap()]);
    });
    assert_eq!(together(&r, &c1, &c), [unread("veredas-portal 2.0.0-alpha.3", "its Cargo.lock does not pin veredas-portal 2.0.0-alpha.3: the lock file is not this workspace's")]);
    // A dependency string the lock answers with no package, and one it answers twice.
    let c = changed(&r, &c1, "a lock naming serde 2", |r| r.write("Cargo.lock", &lock(SERDE, TEMPFILE, ITOA).replace(" \"serde\",", " \"serde 2.0.0\",")));
    assert_eq!(together(&r, &c1, &c), [unread("veredas-portal 2.0.0-alpha.3", "its Cargo.lock names `serde 2.0.0` and pins no such package")]);
    let c = changed(&r, &c1, "two serdes", |r| r.write("Cargo.lock", &lock(&format!("{SERDE}\n{}", SERDE.replace("1.0.200", "1.0.201")), TEMPFILE, ITOA)));
    assert_eq!(together(&r, &c1, &c), [unread("veredas-portal 2.0.0-alpha.3", "its Cargo.lock names `serde`, which more than one of its packages answers")]);
    // A path a source names that climbs out of the tree.
    let c = changed(&r, &c1, "a module outside the tree", |r| r.write("crates/veredas-portal/src/bin/porteiro.rs", "#[path = \"../../../../../fora.rs\"]\nmod fora;\nfn main() {}\n"));
    assert_eq!(
        together(&r, &c1, &c),
        [unread("veredas-portal 2.0.0-alpha.3", "crates/veredas-portal/src/bin/porteiro.rs names `../../../../../fora.rs`, outside the commit's tree")]
    );
    // A target starting from a file out of the tree.
    let c = changed(&r, &c1, "a library out of the tree", |r| {
        let t = std::fs::read_to_string(r.path().join("crates/veredas-core/Cargo.toml")).unwrap();
        r.write("crates/veredas-core/Cargo.toml", &format!("{t}\n[lib]\npath = \"../../../../fora.rs\"\n"));
    });
    let got = together(&r, &c1, &c);
    assert!(
        got.iter().any(|g| g.starts_with(&unread("veredas-core 2.0.0", "veredas-core builds from `")) && g.ends_with("fora.rs`, outside the commit's tree")),
        "{got:?}"
    );
    // A fork's dependency by a path out of the tree, to a package cargo reads there: refused as the
    // commit's, as the workspace's own are (one cargo cannot read is refused with cargo's reason).
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(outside.path().join("src")).unwrap();
    std::fs::write(outside.path().join("Cargo.toml"), "[package]\nname = \"fora\"\nversion = \"0.1.0\"\nedition = \"2024\"\n").unwrap();
    std::fs::write(outside.path().join("src/lib.rs"), "\n").unwrap();
    let c = changed(&r, &c1, "a fork reaching out", |r| {
        let t = std::fs::read_to_string(r.path().join("forks/garfo/lib/Cargo.toml")).unwrap();
        r.write("forks/garfo/lib/Cargo.toml", &format!("{t}fora = {{ path = \"{}\" }}\n", outside.path().display()));
    });
    let mut refusals = Vec::new();
    manifest::components_at(r.path(), &c, &mut refusals).unwrap();
    assert_eq!(refusals, [format!("commit {c}: the package `garfo` depends on `fora` by a path outside the commit's tree")]);
    // A fork cargo cannot read: its users' refusal, with cargo's reason.
    let c = changed(&r, &c1, "a fork that does not parse", |r| r.write("forks/garfo/lib/Cargo.toml", "[package\n"));
    let got = together(&r, &c1, &c);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].starts_with(&unread("veredas-maquinar 2.1.0", "cargo cannot read the package at forks/garfo/lib: ")), "{got:?}");
    // At the first release's commit too, named as that release's.
    let got = manifest::check_together(r.path(), &[pins("2.0.0", &c), pins("2.0.1", &c1)]).unwrap();
    assert!(got[0].starts_with("veredas-maquinar 2.1.0 is pinned by releases 2.0.0 and 2.0.1, and its build inputs at 2.0.0's commit do not read: cargo cannot read the package at forks/garfo/lib: "), "{got:?}");
}

#[test]
fn a_source_names_files_by_literal_paths_alone() {
    // Read from rustc's tokens: what lexes as one literal is one, whatever quotes a char literal or
    // a raw string holds, and comments between tokens are no tokens.
    let src = "#[path = \"a.rs\"]\nmod a;\n#[path=\"b/c.rs\"] mod c;\nconst Q: char = '\"';\nconst R: &str = r#\"say \"hi\"#;\nconst W: &str = r\"C:\\\";\n\
        const C: &str = include_str!(\"c.txt\");\nconst D: &[u8] = include_bytes! ( \"d.bin\" );\ninclude!(r\"e.rs\");\ninclude!(r#\"f \"q\".rs\"#);\n\
        const G: &str = include_str![\"g.txt\"];\nconst H: &str = include_str!(concat!(env!(\"OUT_DIR\"), \"/h.rs\"));\nconst I: &str = include_str!(\"i\\\\j \\\"k\\\".txt\");\n\
        // include_str!(\"in-a-comment.txt\")\n#[cfg_attr(unix, path = \"unix.rs\")]\nmod plat;\n#[cfg_attr(all(windows, feature = \"x)path\"), path = \"win.rs\", allow(dead_code))]\nmod win;\n\
        #[cfg_attr(a, cfg_attr(b, path = \"nested-cfg.rs\"))]\nmod n;\n# [ path = \"spaced.rs\" ]\nmod spaced;\nconst J: &str = include_str!(\"esc\\x2Fape\\u{2E}t\\txt\");\n\
        const K: &str = include_str!(\"line\\\r\n    two.txt\");\n#[path = /* c /* nested */ */ \"commented.rs\"] mod m;\nconst N: &str = include_str ! // a line comment\n    (\"bang-apart.txt\");\n\
        #[doc = include_str!(\"doc.md\")]\nmod documented {}\nconst P: &str = my_include_str!(\"not-rusts.txt\");\n";
    assert_eq!(
        alforge::inputs::literals(src),
        [
            "a.rs", "b/c.rs", "c.txt", "d.bin", "e.rs", "f \"q\".rs", "g.txt", "i\\j \"k\".txt", "unix.rs", "win.rs", "nested-cfg.rs", "spaced.rs", "esc/ape.t\txt", "linetwo.txt",
            "commented.rs", "bang-apart.txt", "doc.md",
        ],
        "a comment, `concat!` and an identifier ending in `include_str` name nothing"
    );
    // Which of them rustc reads as Rust, and so are read in turn: modules and `include!`.
    let rust: Vec<String> = alforge::inputs::named(src).into_iter().filter(|(_, r)| *r).map(|(p, _)| p).collect();
    assert_eq!(rust, ["a.rs", "b/c.rs", "e.rs", "f \"q\".rs", "unix.rs", "win.rs", "nested-cfg.rs", "spaced.rs", "commented.rs"]);
    // A text that does not lex as Rust is read for the same forms as text.
    assert_eq!(alforge::inputs::literals("include_str!(\"x.txt\") ) unbalanced"), ["x.txt"]);
}

#[test]
fn a_bin_with_required_features_ships_built_with_what_its_executables_need() {
    // Required features of every form cargo reads (an optional dependency's implicit feature
    // through `x/f`, a dependency's feature asked by its declaration, one never asked, a weak `?/`
    // on a dependency nothing enables, a feature that is off): each is turned on as cargo states
    // it, whatever the defaults are (docs/questions.md Q443, ruled 2026-11-26 "With the features
    // its executables need"), and every bin ships.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n");
    r.write(".gitignore", "/target/\n");
    for lib in ["veredas-base", "veredas-cx", "veredas-dx"] {
        r.write(&format!("crates/{lib}/Cargo.toml"), &format!("[package]\nname = \"{lib}\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[features]\ndefault = [\"y\"]\nx = []\ny = []\n"));
        r.write(&format!("crates/{lib}/src/lib.rs"), "\n");
    }
    let bins = [("needs-b", "veredas-base"), ("needs-cx", "veredas-cx/x"), ("needs-cy", "veredas-cx/y"), ("needs-dx", "veredas-dx/y"), ("needs-z", "z")];
    let targets: String = bins.iter().map(|(b, f)| format!("\n[[bin]]\nname = \"{b}\"\npath = \"src/{b}.rs\"\nrequired-features = [\"{f}\"]\n")).collect();
    r.write(
        "crates/veredas-core/Cargo.toml",
        &format!(
            "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[features]\ndefault = [\"veredas-base/x\", \"fraco\"]\nfraco = [\"veredas-dx?/y\"]\nz = [\"dep:veredas-dx\"]\n\n\
             [dependencies]\nveredas-base = {{ path = \"../veredas-base\", optional = true }}\nveredas-cx = {{ path = \"../veredas-cx\", features = [\"x\"] }}\nveredas-dx = {{ path = \"../veredas-dx\", optional = true }}\n{targets}\n\
             [[bin]]\nname = \"sempre\"\npath = \"src/sempre.rs\"\n"
        ),
    );
    r.write("crates/veredas-core/src/lib.rs", "\n");
    for (b, _) in bins.iter().chain(&[("sempre", "")]) {
        r.write(&format!("crates/veredas-core/src/{b}.rs"), "fn main() {}\n");
    }
    let c = r.commit("required features of every form");
    let mut refusals = Vec::new();
    let held = manifest::components_at(r.path(), &c, &mut refusals).unwrap();
    assert_eq!(refusals, Vec::<String>::new());
    let core = &held["veredas-core"];
    let names = |s: &std::collections::BTreeSet<String>| s.iter().cloned().collect::<Vec<_>>();
    assert_eq!(names(&core.bins), ["needs-b", "needs-cx", "needs-cy", "needs-dx", "needs-z", "sempre"]);
    assert_eq!(names(&core.features), ["veredas-base", "veredas-cx/x", "veredas-cx/y", "veredas-dx/y", "z"]);
    // Cargo's own build of it alone with those features, as the builder runs it: every bin made.
    let target = tempfile::tempdir().unwrap();
    let mut args: Vec<String> = ["build", "--offline", "-q", "-p", "veredas-core", "--bins"].iter().map(|s| s.to_string()).collect();
    for f in &core.features {
        args.extend(["--features".to_string(), f.clone()]);
    }
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())).args(&args).env("CARGO_TARGET_DIR", target.path()).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let built: Vec<String> = core.bins.iter().filter(|b| target.path().join("debug").join(b).exists()).cloned().collect();
    assert_eq!(built, names(&core.bins));
    // The manifest the cut plans names them all and checks as built.
    let release = semver::Version::parse("9.9.9").unwrap();
    let components: Vec<(String, String, Vec<String>)> = held.values().map(|h| (h.name.clone(), h.version.clone(), h.bins.iter().cloned().collect())).collect();
    let text = alforge::cut::manifest_text(&release, &c, "x86_64-unknown-linux-gnu", "rustc 1.100.0", &components, alforge::cut::NOT_RUN);
    let m = alforge::cut::as_built(r.path(), &release, &text).unwrap();
    assert_eq!(m.components.iter().find(|x| x.name == "veredas-core").unwrap().bins, names(&core.bins));
}

/// A suite for what [`wider`] leaves out: portal uses core, which uses `veredas-base`, by path;
/// portal builds with `pkgbuild` (a build dependency), on unix with `libc`, `json` (serde_json under
/// another name) and `itoa` from crates.io beside a git `itoa` of the same version; core's library
/// starts from a file outside its folder; portal names a module by `cfg_attr`, a module under
/// `src/examples/`, and an outside module that names a file in turn; the bench uses `um`, a fork in
/// a workspace of its own that uses `dois`, in a third.
fn deeper() -> Repo {
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-base\", \"crates/veredas-core\", \"crates/veredas-maquinar\", \"crates/veredas-portal\"]\nexclude = [\"forks\"]\n");
    let reg = "registry+https://github.com/rust-lang/crates.io-index";
    let git = "git+https://example.invalid/itoa#0123456789abcdef0123456789abcdef01234567";
    r.write(
        "Cargo.lock",
        &format!(
            "version = 4\n\n[[package]]\nname = \"dois\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"itoa\"\nversion = \"1.0.11\"\nsource = \"{reg}\"\nchecksum = \"1111\"\n\n\
             [[package]]\nname = \"itoa\"\nversion = \"1.0.11\"\nsource = \"{git}\"\n\n[[package]]\nname = \"libc\"\nversion = \"0.2.170\"\nsource = \"{reg}\"\nchecksum = \"2222\"\n\n\
             [[package]]\nname = \"pkgbuild\"\nversion = \"1.0.0\"\nsource = \"{reg}\"\nchecksum = \"3333\"\n\n[[package]]\nname = \"serde_json\"\nversion = \"1.0.140\"\nsource = \"{reg}\"\nchecksum = \"4444\"\n\n\
             [[package]]\nname = \"um\"\nversion = \"0.1.0\"\ndependencies = [\n \"dois\",\n]\n\n[[package]]\nname = \"veredas-base\"\nversion = \"2.0.0\"\n\n\
             [[package]]\nname = \"veredas-core\"\nversion = \"2.0.0\"\ndependencies = [\n \"veredas-base\",\n]\n\n\
             [[package]]\nname = \"veredas-maquinar\"\nversion = \"2.1.0\"\ndependencies = [\n \"um\",\n]\n\n\
             [[package]]\nname = \"veredas-portal\"\nversion = \"2.0.0-alpha.3\"\ndependencies = [\n \"itoa 1.0.11 ({reg})\",\n \"libc\",\n \"pkgbuild\",\n \"serde_json\",\n \"veredas-core\",\n]\n"
        ),
    );
    r.write("crates/veredas-base/Cargo.toml", "[package]\nname = \"veredas-base\"\nversion = \"2.0.0\"\nedition = \"2024\"\nbuild = \"../../docs/base-build.rs\"\n");
    r.write("crates/veredas-base/src/lib.rs", "\n");
    r.write("docs/base-build.rs", "fn main() {}\n");
    r.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[lib]\npath = \"../../docs/core-lib.rs\"\n\n[dependencies]\nveredas-base = { path = \"../veredas-base\" }\n");
    r.write("docs/core-lib.rs", "pub fn core() {}\n");
    r.write(
        "crates/veredas-portal/Cargo.toml",
        "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0-alpha.3\"\nedition = \"2024\"\n\n[[bin]]\nname = \"veredas-ponte\"\npath = \"../../docs/ponte.rs\"\n\n[dependencies]\nveredas-core = { path = \"../veredas-core\" }\njson = { package = \"serde_json\", version = \"1\" }\nitoa = \"1\"\n\n\
         [build-dependencies]\npkgbuild = \"1\"\n\n[target.'cfg(unix)'.dependencies]\nlibc = \"0.2\"\n",
    );
    r.write(
        "crates/veredas-portal/src/main.rs",
        "#[cfg_attr(unix, path = \"../../../docs/unix.rs\")]\nmod plat;\n#[path = \"../../../docs/outer.rs\"]\nmod outer;\nmod examples;\n#[path = \"../examples/shared.rs\"]\nmod shared;\ninclude!(\"../../../docs/frag.in\");\nfn main() {}\n",
    );
    r.write("crates/veredas-portal/examples/shared.rs", "pub const S: &str = include_str!(\"../../../docs/shared.txt\");\n");
    r.write("docs/frag.in", "const F: &str = include_str!(\"frag.txt\");\n");
    r.write("crates/veredas-portal/src/examples/mod.rs", "pub const E: &str = include_str!(\"../../../../docs/example.txt\");\n");
    for (f, t) in [("docs/ponte.rs", "const P: &str = include_str!(\"ponte.txt\");\nfn main() {}\n"), ("docs/ponte.txt", "ponte\n"), ("docs/shared.txt", "shared\n"), ("docs/frag.txt", "frag\n"), ("docs/helper.txt", "helper\n"), ("docs/dois.txt", "dois\n"), ("docs/bench.txt", "bench\n"), ("docs/unix.rs", "\n"), ("docs/outer.rs", "pub const D: &str = include_str!(\"deep.txt\");\n"), ("docs/deep.txt", "deep\n"), ("docs/example.txt", "example\n")] {
        r.write(f, t);
    }
    // The bench's executable starts from its folder's `examples/`, which the sweep leaves out.
    r.write(
        "crates/veredas-maquinar/Cargo.toml",
        "[package]\nname = \"veredas-maquinar\"\nversion = \"2.1.0\"\nedition = \"2024\"\nautoexamples = false\n\n[[bin]]\nname = \"veredas-maquinar\"\npath = \"examples/bench-main.rs\"\n\n[dependencies]\num = { path = \"../../forks/um/lib\" }\n",
    );
    r.write("crates/veredas-maquinar/examples/bench-main.rs", "const B: &str = include_str!(\"../../../docs/bench.txt\");\nmod helper;\nfn main() {}\n");
    r.write("crates/veredas-maquinar/examples/helper.rs", "pub const H: &str = include_str!(\"../../../docs/helper.txt\");\n");
    r.write("forks/um/Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"lib\"]\n");
    r.write("forks/um/lib/Cargo.toml", "[package]\nname = \"um\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\ndois = { path = \"../../dois/lib\" }\n");
    r.write("forks/um/lib/src/lib.rs", "\n");
    r.write("forks/dois/Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"lib\"]\n");
    r.write("forks/dois/lib/Cargo.toml", "[package]\nname = \"dois\"\nversion = \"0.1.0\"\nedition = \"2024\"\n");
    r.write("forks/dois/lib/src/lib.rs", "pub const D: &str = include_str!(\"../../../../docs/dois.txt\");\n");
    r
}

#[test]
fn every_road_into_a_build_charges_the_components_it_reaches() {
    let r = deeper();
    let c1 = r.commit("the deeper suite");
    let held = manifest::components_at(r.path(), &c1, &mut Vec::new()).unwrap();
    let pins = |release: &str, commit: &str| -> (PathBuf, Manifest) {
        let text = format!(
            "format = \"veredas-release\"\nversion = 1\nrelease = \"{release}\"\ncommit = \"{commit}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\n\n\
             [[component]]\nname = \"veredas-base\"\nversion = \"2.0.0\"\n\n[[component]]\nname = \"veredas-core\"\nversion = \"2.0.0\"\n\n\
             [[component]]\nname = \"veredas-maquinar\"\nversion = \"2.1.0\"\nbins = [\"veredas-maquinar\"]\n\n\
             [[component]]\nname = \"veredas-portal\"\nversion = \"2.0.0-alpha.3\"\nbins = [\"veredas-ponte\", \"veredas-portal\"]\n\n\
             [tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
        );
        (PathBuf::from(format!("{release}.toml")), manifest::load(&text).unwrap())
    };
    assert_eq!(manifest::check(r.path(), &pins("2.0.0", &c1).1).unwrap(), Vec::<String>::new());
    let keys = |n: &str| -> Vec<String> { held[n].inputs.as_ref().unwrap().0.keys().filter(|k| !k.starts_with(".cargo") && *k != "Cargo.toml").cloned().collect() };
    assert_eq!(
        keys("veredas-portal"),
        [
            "Cargo.lock: itoa 1.0.11",
            "Cargo.lock: libc 0.2.170",
            "Cargo.lock: pkgbuild 1.0.0",
            "Cargo.lock: serde_json 1.0.140",
            "Cargo.toml: resolver",
            "crates/veredas-base/",
            "crates/veredas-core/",
            // Its `examples/` is not left out (Q445): `src/` names a module there by `#[path]`, a
            // file rustc reads as a `mod.rs`, whose own modules would lie beside it (round 28).
            "crates/veredas-portal/",
            "docs/base-build.rs",
            "docs/core-lib.rs",
            "docs/deep.txt",
            "docs/example.txt",
            "docs/frag.in",
            "docs/frag.txt",
            "docs/outer.rs",
            "docs/ponte.rs",
            "docs/ponte.txt",
            "docs/shared.txt",
            "docs/unix.rs",
        ]
    );
    assert_eq!(
        keys("veredas-maquinar"),
        ["Cargo.toml: resolver", "crates/veredas-maquinar/", "docs/bench.txt", "docs/dois.txt", "docs/helper.txt", "forks/dois/Cargo.toml", "forks/dois/lib/", "forks/um/Cargo.toml", "forks/um/lib/"]
    );
    let lock = std::fs::read_to_string(r.path().join("Cargo.lock")).unwrap();
    let charged = |component: &str, version: &str, inputs: &str| format!("{component} {version} is pinned by releases 2.0.0 and 2.0.1 at different build inputs ({inputs}): a version names everything its build reads");
    let portal = |i: &str| charged("veredas-portal", "2.0.0-alpha.3", i);
    let edit_lock = |from: &str, to: &str| {
        let l = lock.clone();
        let (from, to) = (from.to_string(), to.to_string());
        move |r: &Repo| {
            assert_eq!(l.matches(&from).count(), 1, "{from}");
            r.write("Cargo.lock", &l.replace(&from, &to));
        }
    };
    type Case = (&'static str, Box<dyn FnOnce(&Repo)>, Vec<String>);
    let cases: Vec<Case> = vec![
        ("a build dependency updated", Box::new(edit_lock("checksum = \"3333\"", "checksum = \"3434\"")), vec![portal("Cargo.lock: pkgbuild 1.0.0")]),
        ("a dependency on unix alone updated", Box::new(edit_lock("checksum = \"2222\"", "checksum = \"2323\"")), vec![portal("Cargo.lock: libc 0.2.170")]),
        ("a renamed dependency updated", Box::new(edit_lock("checksum = \"4444\"", "checksum = \"4545\"")), vec![portal("Cargo.lock: serde_json 1.0.140")]),
        ("the registry's itoa, named with its source", Box::new(edit_lock("checksum = \"1111\"", "checksum = \"1212\"")), vec![portal("Cargo.lock: itoa 1.0.11")]),
        ("the git itoa, which nothing uses", Box::new(edit_lock("#0123456789abcdef0123456789abcdef01234567", "#fedcba9876543210fedcba9876543210fedcba98")), vec![]),
        (
            "a member two paths away",
            Box::new(|r: &Repo| r.write("crates/veredas-base/src/lib.rs", "pub fn changed() {}\n")),
            vec![charged("veredas-base", "2.0.0", "crates/veredas-base/"), charged("veredas-core", "2.0.0", "crates/veredas-base/"), portal("crates/veredas-base/")],
        ),
        ("core's library source, outside its folder", Box::new(|r: &Repo| r.write("docs/core-lib.rs", "pub fn changed() {}\n")), vec![charged("veredas-core", "2.0.0", "docs/core-lib.rs"), portal("docs/core-lib.rs")]),
        ("the module named by cfg_attr", Box::new(|r: &Repo| r.write("docs/unix.rs", "pub fn changed() {}\n")), vec![portal("docs/unix.rs")]),
        ("the file a module under src/examples names", Box::new(|r: &Repo| r.write("docs/example.txt", "changed\n")), vec![portal("docs/example.txt")]),
        ("the file an outside module names", Box::new(|r: &Repo| r.write("docs/deep.txt", "changed\n")), vec![portal("docs/deep.txt")]),
        (
            "a fork a fork uses",
            Box::new(|r: &Repo| r.write("forks/dois/lib/src/lib.rs", "pub const D: &str = include_str!(\"../../../../docs/dois.txt\");\npub fn changed() {}\n")),
            vec![charged("veredas-maquinar", "2.1.0", "forks/dois/lib/")],
        ),
        (
            "an executable's source outside its folder",
            Box::new(|r: &Repo| r.write("docs/ponte.rs", "const P: &str = include_str!(\"ponte.txt\");\nfn main() { let _ = 1; }\n")),
            vec![portal("docs/ponte.rs")],
        ),
        (
            "a build script outside its folder, two paths away",
            Box::new(|r: &Repo| r.write("docs/base-build.rs", "fn main() { let _ = 1; }\n")),
            vec![charged("veredas-base", "2.0.0", "docs/base-build.rs"), charged("veredas-core", "2.0.0", "docs/base-build.rs"), portal("docs/base-build.rs")],
        ),
        ("a file a shipped source in `examples/` names", Box::new(|r: &Repo| r.write("docs/bench.txt", "changed\n")), vec![charged("veredas-maquinar", "2.1.0", "docs/bench.txt")]),
        ("a file a module beside that source names", Box::new(|r: &Repo| r.write("docs/helper.txt", "changed\n")), vec![charged("veredas-maquinar", "2.1.0", "docs/helper.txt")]),
        ("a file a module under `examples/` that `src/` names names", Box::new(|r: &Repo| r.write("docs/shared.txt", "changed\n")), vec![portal("docs/shared.txt")]),
        (
            "the module under `examples/` that `src/` names",
            Box::new(|r: &Repo| r.write("crates/veredas-portal/examples/shared.rs", "pub const S: &str = include_str!(\"../../../docs/shared.txt\");\npub fn changed() {}\n")),
            vec![portal("crates/veredas-portal/")],
        ),
        ("a file beside it in `examples/`, which that module could declare", Box::new(|r: &Repo| r.write("crates/veredas-portal/examples/alone.rs", "fn main() {}\n")), vec![portal("crates/veredas-portal/")]),
        (
            "an example beside the bench's shipped source, whose `examples/` is its own",
            Box::new(|r: &Repo| r.write("crates/veredas-maquinar/examples/other.rs", "fn main() {}\n")),
            vec![charged("veredas-maquinar", "2.1.0", "crates/veredas-maquinar/")],
        ),
        ("a file a Rust file without `.rs` names", Box::new(|r: &Repo| r.write("docs/frag.txt", "changed\n")), vec![portal("docs/frag.txt")]),
        ("a file a source outside the folders names", Box::new(|r: &Repo| r.write("docs/ponte.txt", "changed\n")), vec![portal("docs/ponte.txt")]),
        ("a file a fork's source names", Box::new(|r: &Repo| r.write("docs/dois.txt", "changed\n")), vec![charged("veredas-maquinar", "2.1.0", "docs/dois.txt")]),
    ];
    for (what, edit, want) in cases {
        edit(&r);
        let c = r.commit(what);
        r.git(&["reset", "-q", "--hard", &c1]);
        assert_eq!(manifest::check_together(r.path(), &[pins("2.0.0", &c1), pins("2.0.1", &c)]).unwrap(), want, "{what}");
    }
    // A package the lock file pins by path and no member uses by path (a `[patch]` to a folder):
    // the inputs do not read, by that reason.
    r.write("forks/serde_json/Cargo.toml", "[package]\nname = \"serde_json\"\nversion = \"1.0.140\"\nedition = \"2024\"\n");
    r.write("forks/serde_json/src/lib.rs", "\n");
    let t = std::fs::read_to_string(r.path().join("Cargo.toml")).unwrap();
    r.write("Cargo.toml", &format!("{t}\n[patch.crates-io]\nserde_json = {{ path = \"forks/serde_json\" }}\n"));
    r.write("Cargo.lock", &lock.replace(&format!("name = \"serde_json\"\nversion = \"1.0.140\"\nsource = \"{}\"\nchecksum = \"4444\"\n", "registry+https://github.com/rust-lang/crates.io-index"), "name = \"serde_json\"\nversion = \"1.0.140\"\n"));
    let c = r.commit("a patch to a folder");
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    assert_eq!(held["veredas-portal"].inputs, Err("its Cargo.lock's serde_json 1.0.140 has no source and is no member a release builds from its folder".to_string()));
    // A `[replace]` to a folder, as cargo locks it (the registry's entry naming the package by path
    // in its place): followed to it, and refused by the same reason.
    r.write("Cargo.toml", &format!("{t}\n[replace]\n\"serde_json:1.0.140\" = {{ path = \"forks/serde_json\" }}\n"));
    r.write(
        "Cargo.lock",
        &lock
            .replace("checksum = \"4444\"\n", "checksum = \"4444\"\nreplace = \"serde_json 1.0.140\"\n\n[[package]]\nname = \"serde_json\"\nversion = \"1.0.140\"\n")
            .replace(" \"serde_json\",", " \"serde_json 1.0.140 (registry+https://github.com/rust-lang/crates.io-index)\","),
    );
    let c = r.commit("a replace to a folder");
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    assert_eq!(held["veredas-portal"].inputs, Err("its Cargo.lock's serde_json 1.0.140 has no source and is no member a release builds from its folder".to_string()));
    // A root cargo configuration overriding packages by `paths`: the commit refused.
    r.write("Cargo.toml", &t);
    r.write("Cargo.lock", &lock);
    r.write(".cargo/config.toml", "paths = [\"forks/serde_json\"]\n");
    let c = r.commit("a paths override");
    let mut refusals = Vec::new();
    assert!(manifest::components_at(r.path(), &c, &mut refusals).unwrap().is_empty());
    assert_eq!(refusals, [format!("commit {c}: its .cargo/config.toml is a cargo configuration in the tree, which a release's build does not follow: what one sets reaches past what a version names")]);
}

#[test]
fn other_crate_types_and_a_git_dependency_are_named_as_inputs() {
    // A cdylib and a proc-macro starting outside their folders; a component using a git package,
    // named with its source (its commit), as the lock pins it.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n");
    let git = "git+https://example.invalid/gitdep#0123456789abcdef0123456789abcdef01234567";
    r.write(
        "Cargo.lock",
        &format!(
            "version = 4\n\n[[package]]\nname = \"gitdep\"\nversion = \"0.1.0\"\nsource = \"{git}\"\n\n[[package]]\nname = \"veredas-git\"\nversion = \"2.0.0\"\ndependencies = [\n \"gitdep\",\n]\n\n\
             [[package]]\nname = \"veredas-macro\"\nversion = \"2.0.0\"\n\n[[package]]\nname = \"veredas-plug\"\nversion = \"2.0.0\"\n"
        ),
    );
    r.write("crates/veredas-plug/Cargo.toml", "[package]\nname = \"veredas-plug\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[lib]\ncrate-type = [\"cdylib\"]\npath = \"../../docs/plug.rs\"\n");
    r.write("crates/veredas-macro/Cargo.toml", "[package]\nname = \"veredas-macro\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[lib]\nproc-macro = true\npath = \"../../docs/macro.rs\"\n");
    r.write("crates/veredas-git/Cargo.toml", "[package]\nname = \"veredas-git\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\ngitdep = { git = \"https://example.invalid/gitdep\" }\n");
    r.write("crates/veredas-git/src/lib.rs", "\n");
    for (name, kind) in [("veredas-st", "staticlib"), ("veredas-dy", "dylib"), ("veredas-rl", "rlib")] {
        r.write(&format!("crates/{name}/Cargo.toml"), &format!("[package]\nname = \"{name}\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[lib]\ncrate-type = [\"{kind}\"]\npath = \"../../docs/{kind}.rs\"\n"));
        r.write(&format!("docs/{kind}.rs"), "\n");
    }
    r.write("docs/plug.rs", "\n");
    r.write("docs/macro.rs", "\n");
    let c = r.commit("other crate types, a git dependency");
    let mut refusals = Vec::new();
    let held = manifest::components_at(r.path(), &c, &mut refusals).unwrap();
    assert_eq!(refusals, Vec::<String>::new());
    let has = |n: &str, k: &str| held[n].inputs.as_ref().unwrap().0.contains_key(k);
    assert!(has("veredas-plug", "docs/plug.rs") && has("veredas-macro", "docs/macro.rs"));
    assert!(has("veredas-st", "docs/staticlib.rs") && has("veredas-dy", "docs/dylib.rs") && has("veredas-rl", "docs/rlib.rs"));
    assert_eq!(held["veredas-plug"].lib.as_deref(), Some("veredas_plug"), "a cdylib is the library the cut builds");
    assert!(has("veredas-git", &format!("Cargo.lock: gitdep 0.1.0 ({git})")), "{:?}", held["veredas-git"].inputs);
}

#[test]
fn the_lock_file_is_read_as_cargo_writes_it() {
    // Two git packages of one name and version (cargo's dependency strings name their sources
    // without the commit), a registry package `[replace]`d by a git one, and a fork one component
    // uses by path that a `[patch]` also puts in place of the registry's, for a crate it uses.
    let r = Repo::new();
    r.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\nexclude = [\"forks\"]\n\n[patch.crates-io]\nitoa = { path = \"forks/itoa\" }\n",
    );
    let reg = "registry+https://github.com/rust-lang/crates.io-index";
    let (a, b, ryu) = ("git+https://example.invalid/A", "git+https://example.invalid/B", "git+https://example.invalid/ryu");
    let _ = &ryu;
    let (ca, cb, cr) = ("a".repeat(40), "b".repeat(40), "c".repeat(40));
    let lock = format!(
        "version = 4\n\n[[package]]\nname = \"gitdep\"\nversion = \"0.1.0\"\nsource = \"{a}#{ca}\"\n\n[[package]]\nname = \"gitdep\"\nversion = \"0.1.0\"\nsource = \"{b}#{cb}\"\n\n\
         [[package]]\nname = \"itoa\"\nversion = \"1.0.18\"\n\n[[package]]\nname = \"ryu\"\nversion = \"1.0.0\"\nsource = \"{reg}\"\nchecksum = \"7777\"\nreplace = \"ryu 1.0.0 ({ryu})\"\n\n\
         [[package]]\nname = \"ryu\"\nversion = \"1.0.0\"\nsource = \"{ryu}#{cr}\"\n\n[[package]]\nname = \"serde_json\"\nversion = \"1.0.154\"\nsource = \"{reg}\"\nchecksum = \"8888\"\ndependencies = [\n \"itoa\",\n]\n\n\
         [[package]]\nname = \"veredas-a\"\nversion = \"2.0.0\"\ndependencies = [\n \"gitdep 0.1.0 ({a})\",\n]\n\n[[package]]\nname = \"veredas-b\"\nversion = \"2.0.0\"\ndependencies = [\n \"gitdep 0.1.0 ({b})\",\n]\n\n\
         [[package]]\nname = \"veredas-c\"\nversion = \"2.0.0\"\ndependencies = [\n \"ryu 1.0.0 ({reg})\",\n]\n\n[[package]]\nname = \"veredas-d\"\nversion = \"2.0.0\"\ndependencies = [\n \"itoa\",\n \"serde_json\",\n]\n"
    );
    r.write("Cargo.lock", &lock);
    for (name, deps) in [
        ("veredas-a", "gitdep = { git = \"https://example.invalid/A\" }"),
        ("veredas-b", "gitdep = { git = \"https://example.invalid/B\" }"),
        ("veredas-d", "itoa = { path = \"../../forks/itoa\" }\nserde_json = \"=1.0.154\""),
    ] {
        r.write(&format!("crates/{name}/Cargo.toml"), &format!("[package]\nname = \"{name}\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\n{deps}\n"));
        r.write(&format!("crates/{name}/src/lib.rs"), "\n");
    }
    r.write("forks/itoa/Cargo.toml", "[workspace]\nresolver = \"3\"\n\n[package]\nname = \"itoa\"\nversion = \"1.0.18\"\nedition = \"2024\"\n");
    r.write("forks/itoa/src/lib.rs", "\n");
    let c = r.commit("the lock's spellings");
    let mut refusals = Vec::new();
    let held = manifest::components_at(r.path(), &c, &mut refusals).unwrap();
    assert_eq!(refusals, Vec::<String>::new());
    let keys = |n: &str| -> Vec<String> { held[n].inputs.as_ref().unwrap_or_else(|e| panic!("{n}: {e}")).0.keys().filter(|k| k.starts_with("Cargo.lock") || k.starts_with("forks")).cloned().collect() };
    assert_eq!(keys("veredas-a"), [format!("Cargo.lock: gitdep 0.1.0 ({a}#{ca})")]);
    assert_eq!(keys("veredas-b"), [format!("Cargo.lock: gitdep 0.1.0 ({b}#{cb})")]);
    // The fork it uses by path is also `serde_json`'s, by the patch: behind a crate of the registry,
    // where cargo may compile it a second time and its dep-info does not follow it. Refused.
    assert_eq!(
        held["veredas-d"].inputs,
        Err("its Cargo.lock reaches a package by path through a crate of the registry or git (itoa 1.0.18 through serde_json 1.0.154): cargo's dep-info does not follow it there, so its build's reads would go unjudged".to_string())
    );
    // Cargo takes `[replace]` and `[patch]` apart: the git replacement in a workspace of its own,
    // then one the lock does not pin, refused by its reason.
    let q = Repo::new();
    q.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n\n[replace]\n\"ryu:1.0.0\" = { git = \"https://example.invalid/ryu\" }\n");
    q.write("crates/veredas-c/Cargo.toml", "[package]\nname = \"veredas-c\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nryu = \"1\"\n");
    q.write("crates/veredas-c/src/lib.rs", "\n");
    let qlock = |replace: &str| {
        format!(
            "version = 4\n\n[[package]]\nname = \"ryu\"\nversion = \"1.0.0\"\nsource = \"{reg}\"\nchecksum = \"7777\"\nreplace = \"{replace}\"\n\n\
             [[package]]\nname = \"ryu\"\nversion = \"1.0.0\"\nsource = \"{ryu}#{cr}\"\n\n[[package]]\nname = \"veredas-c\"\nversion = \"2.0.0\"\ndependencies = [\n \"ryu 1.0.0 ({reg})\",\n]\n"
        )
    };
    q.write("Cargo.lock", &qlock(&format!("ryu 1.0.0 ({ryu})")));
    let qc = q.commit("a git replacement");
    let held_q = manifest::components_at(q.path(), &qc, &mut Vec::new()).unwrap();
    let qkeys: Vec<String> = held_q["veredas-c"].inputs.as_ref().unwrap().0.keys().filter(|k| k.starts_with("Cargo.lock")).cloned().collect();
    assert_eq!(qkeys, ["Cargo.lock: ryu 1.0.0".to_string(), format!("Cargo.lock: ryu 1.0.0 ({ryu}#{cr})")]);
    q.write("Cargo.lock", &qlock("ryu 1.0.0 (git+https://example.invalid/nope)"));
    let qc2 = q.commit("a replacement not pinned");
    let held_q = manifest::components_at(q.path(), &qc2, &mut Vec::new()).unwrap();
    assert_eq!(held_q["veredas-c"].inputs, Err("its Cargo.lock replaces ryu 1.0.0 by `ryu 1.0.0 (git+https://example.invalid/nope)`, which it does not pin".to_string()));
    // A cargo configuration without its extension overriding by `paths`: refused by its reason.
    r.write(".cargo/config", "paths = [\"forks/itoa\"]\n");
    let c3 = r.commit("a paths override without its extension");
    let mut refusals = Vec::new();
    assert!(manifest::components_at(r.path(), &c3, &mut refusals).unwrap().is_empty());
    assert_eq!(refusals, [format!("commit {c3}: its .cargo/config is a cargo configuration in the tree, which a release's build does not follow: what one sets reaches past what a version names")]);
}

#[test]
fn a_root_cargo_configuration_is_refused_whatever_it_sets() {
    // Sources, a wrapper, a linker, patches, an `include` of another file, a linker named by a flag,
    // flags alone: a configuration in the tree reaches past what a version names, and is refused
    // whole (with or without its extension).
    for (file, config) in [
        (".cargo/config.toml", "[source.crates-io]\nreplace-with = \"tree\"\n[source.tree]\ndirectory = \"third_party\"\n"),
        (".cargo/config.toml", "[build]\nrustc-wrapper = \"tools/wrap.sh\"\n"),
        (".cargo/config.toml", "[target.x86_64-unknown-linux-gnu]\nlinker = \"tools/ld.sh\"\n"),
        (".cargo/config.toml", "include = [\"../tools/more.toml\"]\n"),
        (".cargo/config.toml", "[build]\nrustflags = [\"-C\", \"linker=tools/enlace.sh\"]\n"),
        (".cargo/config.toml", "[build]\nrustflags = [\"-Cdebuginfo=0\"]\n"),
        (".cargo/config", "[build]\nrustc = \"tools/rustc.sh\"\n"),
        (".cargo/config", "[host]\nlinker = \"tools/ld.sh\"\n"),
    ] {
        let r = wider();
        r.write(file, config);
        let c = r.commit(config);
        let mut refusals = Vec::new();
        assert!(manifest::components_at(r.path(), &c, &mut refusals).unwrap().is_empty(), "{config}");
        assert_eq!(refusals, [format!("commit {c}: its {file} is a cargo configuration in the tree, which a release's build does not follow: what one sets reaches past what a version names")], "{config}");
    }
}


#[test]
fn round_nineteen_raw_identifiers_a_shebang_and_what_a_data_file_names() {
    // A raw identifier is the same macro or attribute; a first line that is a shebang is dropped,
    // as rustc drops it; what a data file (include_str!) holds is never read as Rust.
    let src = "#!/usr/bin/env -S echo \"hi\nconst A: &str = r#include_str!(\"raw.txt\");\n#[r#path = \"raw.rs\"]\nmod m;\n// \"\n";
    assert_eq!(alforge::inputs::literals(src), ["raw.txt", "raw.rs"]);
    assert_eq!(alforge::inputs::literals("#![allow(dead_code)]\ninclude!(\"kept.rs\");\n"), ["kept.rs"], "an inner attribute is no shebang");
    assert_eq!(alforge::inputs::literals("const X: &str = include_str!(\"/etc/hostname\");\n"), ["/etc/hostname"]);
}

#[test]
fn round_nineteen_the_lock_by_requirement_a_package_by_path_through_the_lock_and_a_later_conflict() {
    let reg = "registry+https://github.com/rust-lang/crates.io-index";
    // Portal ships with itoa 1 and tests with itoa 0.4 (under another name); a fork of serde_json's
    // itoa... is not needed: a member reached only through the lock (a [patch] to a member) is
    // named by its folder.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-portal\", \"tools/itoa\"]\n\n[patch.crates-io]\nitoa = { path = \"tools/itoa\" }\n");
    r.write(
        "crates/veredas-portal/Cargo.toml",
        "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nitoa = \"1\"\nserde_json = \"1\"\nryu = \"1\"\n\n[dev-dependencies]\nryu_old = { package = \"ryu\", version = \"0.2\" }\n",
    );
    r.write("crates/veredas-portal/src/lib.rs", "\n");
    r.write("tools/itoa/Cargo.toml", "[package]\nname = \"itoa\"\nversion = \"1.0.18\"\nedition = \"2024\"\n");
    r.write("tools/itoa/src/lib.rs", "\n");
    let lock = |old_ryu: &str| {
        format!(
            "version = 4\n\n[[package]]\nname = \"itoa\"\nversion = \"1.0.18\"\n\n[[package]]\nname = \"ryu\"\nversion = \"0.2.8\"\nsource = \"{reg}\"\nchecksum = \"{old_ryu}\"\n\n\
             [[package]]\nname = \"ryu\"\nversion = \"1.0.20\"\nsource = \"{reg}\"\nchecksum = \"6666\"\n\n[[package]]\nname = \"serde_json\"\nversion = \"1.0.140\"\nsource = \"{reg}\"\nchecksum = \"5555\"\n\n\
             [[package]]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\ndependencies = [\n \"itoa\",\n \"ryu 0.2.8\",\n \"ryu 1.0.20\",\n \"serde_json\",\n]\n"
        )
    };
    r.write("Cargo.lock", &lock("7777"));
    let c1 = r.commit("a test's other ryu, a patched itoa");
    let held = manifest::components_at(r.path(), &c1, &mut Vec::new()).unwrap();
    let keys: Vec<String> = held["veredas-portal"].inputs.as_ref().unwrap().0.keys().filter(|k| k.starts_with("Cargo.lock") || k.starts_with("tools")).cloned().collect();
    assert_eq!(keys, ["Cargo.lock: ryu 1.0.20", "Cargo.lock: serde_json 1.0.140", "tools/itoa/"], "the test's ryu 0.2 not charged; the patched itoa by its folder");
    // The test's ryu updated: no charge.
    r.write("Cargo.lock", &lock("7878"));
    let c2 = r.commit("the test's ryu updated");
    let pin = |release: &str, commit: &str| -> (PathBuf, Manifest) {
        let text = format!(
            "format = \"veredas-release\"\nversion = 1\nrelease = \"{release}\"\ncommit = \"{commit}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\n\n\
             [[component]]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\n\n[tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
        );
        (PathBuf::from(format!("{release}.toml")), manifest::load(&text).unwrap())
    };
    assert_eq!(manifest::check_together(r.path(), &[pin("2.0.0", &c1), pin("2.0.1", &c2)]).unwrap(), Vec::<String>::new());
    // A lock entry of the member at another version: refused as a lock that is not this workspace's.
    r.write("Cargo.lock", &lock("7777").replace("name = \"veredas-portal\"\nversion = \"2.0.0\"", "name = \"veredas-portal\"\nversion = \"1.9.0\""));
    let stale = r.commit("a stale lock");
    let held = manifest::components_at(r.path(), &stale, &mut Vec::new()).unwrap();
    assert_eq!(held["veredas-portal"].inputs, Err("its Cargo.lock does not pin veredas-portal 2.0.0: the lock file is not this workspace's".to_string()));
    // An unreadable first pin hides no conflict between the later ones.
    r.write("Cargo.lock", &lock("7777"));
    r.write("crates/veredas-portal/src/lib.rs", "pub fn changed() {}\n");
    let c4 = r.commit("portal changed");
    let got = manifest::check_together(r.path(), &[pin("2.0.0", &stale), pin("2.0.1", &c1), pin("2.0.2", &c4)]).unwrap();
    assert_eq!(
        got,
        [
            "veredas-portal 2.0.0 is pinned by releases 2.0.0 and 2.0.1, and its build inputs at 2.0.0's commit do not read: its Cargo.lock does not pin veredas-portal 2.0.0: the lock file is not this workspace's".to_string(),
            "veredas-portal 2.0.0 is pinned by releases 2.0.1 and 2.0.2 at different build inputs (crates/veredas-portal/): a version names everything its build reads".to_string(),
        ]
    );
    // A name holding a control character: the commit refused by that path.
    r.write("crates/veredas-portal/src/a\tb.rs", "\n");
    let tab = r.commit("a tab in a name");
    let mut refusals = Vec::new();
    manifest::components_at(r.path(), &tab, &mut refusals).unwrap();
    assert_eq!(refusals, [format!("commit {tab}: the path \"crates/veredas-portal/src/a\\tb.rs\" holds a control character: a release's tree names its files without one")]);
}

#[test]
fn round_nineteen_an_absolute_path_is_refused_and_a_data_file_names_nothing() {
    let r = wider();
    r.write("crates/veredas-portal/src/bin/porteiro.rs", "const H: &str = include_str!(\"/etc/hostname\");\nfn main() {}\n");
    let c = r.commit("an absolute include");
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    assert_eq!(held["veredas-portal"].inputs, Err("crates/veredas-portal/src/bin/porteiro.rs names `/etc/hostname`, outside the commit's tree".to_string()));
    // What a data file holds is not read: a file it names in Rust's form charges nothing.
    let r = wider();
    r.write("docs/notes.txt", "include_str!(\"../named-by-data.txt\")\n");
    r.write("named-by-data.txt", "x\n");
    let c = r.commit("a data file naming a file");
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    assert!(!held["veredas-portal"].inputs.as_ref().unwrap().0.contains_key("named-by-data.txt"));
}

#[test]
fn round_twenty_a_pre_release_git_dependency_is_charged_and_every_unread_pin_says_why() {
    // A git dependency stated without a version: cargo reads its requirement as any version, a
    // pre-release included (a main branch's `0.2.0-dev`), and its lock entry charges the component
    // when `cargo update` moves its commit.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n");
    let src = "git+https://example.invalid/gitdep";
    let lock = |commit: &str| {
        format!(
            "version = 4\n\n[[package]]\nname = \"gitdep\"\nversion = \"0.2.0-dev\"\nsource = \"{src}#{commit}\"\n\n[[package]]\nname = \"veredas-git\"\nversion = \"2.0.0\"\ndependencies = [\n \"gitdep\",\n]\n"
        )
    };
    r.write("crates/veredas-git/Cargo.toml", "[package]\nname = \"veredas-git\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\ngitdep = { git = \"https://example.invalid/gitdep\" }\n");
    r.write("crates/veredas-git/src/lib.rs", "\n");
    let (old, new) = ("3".repeat(40), "5".repeat(40));
    r.write("Cargo.lock", &lock(&old));
    let c1 = r.commit("a pre-release git dependency");
    let held = manifest::components_at(r.path(), &c1, &mut Vec::new()).unwrap();
    let keys: Vec<String> = held["veredas-git"].inputs.as_ref().unwrap().0.keys().filter(|k| k.starts_with("Cargo.lock")).cloned().collect();
    assert_eq!(keys, [format!("Cargo.lock: gitdep 0.2.0-dev ({src}#{old})")]);
    r.write("Cargo.lock", &lock(&new));
    let c2 = r.commit("cargo update -p gitdep");
    let pin = |release: &str, commit: &str| -> (PathBuf, Manifest) {
        let text = format!(
            "format = \"veredas-release\"\nversion = 1\nrelease = \"{release}\"\ncommit = \"{commit}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\n\n\
             [[component]]\nname = \"veredas-git\"\nversion = \"2.0.0\"\n\n[tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
        );
        (PathBuf::from(format!("{release}.toml")), manifest::load(&text).unwrap())
    };
    assert_eq!(
        manifest::check_together(r.path(), &[pin("2.0.0", &c1), pin("2.0.1", &c2)]).unwrap(),
        [format!(
            "veredas-git 2.0.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs (Cargo.lock: gitdep 0.2.0-dev ({src}#{old}), Cargo.lock: gitdep 0.2.0-dev ({src}#{new})): a version names everything its build reads"
        )]
    );
    // Two unreadable pins in a row, then one that reads: each unread one's own reason said.
    r.write("Cargo.lock", &lock(&old).replace("name = \"veredas-git\"\nversion = \"2.0.0\"", "name = \"veredas-git\"\nversion = \"1.9.0\""));
    let stale = r.commit("a stale lock");
    r.git(&["rm", "-q", "Cargo.lock"]);
    let none = r.commit("no lock");
    let got = manifest::check_together(r.path(), &[pin("2.0.0", &stale), pin("2.0.1", &none), pin("2.0.2", &c1)]).unwrap();
    let stale_why = "its Cargo.lock does not pin veredas-git 2.0.0: the lock file is not this workspace's";
    assert_eq!(
        got,
        [
            format!("veredas-git 2.0.0 is pinned by releases 2.0.0 and 2.0.1, and its build inputs at 2.0.0's commit do not read: {stale_why}"),
            "veredas-git 2.0.0 is pinned by releases 2.0.0 and 2.0.1, and its build inputs at 2.0.1's commit do not read: veredas-git depends on `gitdep` and the commit holds no Cargo.lock to pin it".to_string(),
            format!("veredas-git 2.0.0 is pinned by releases 2.0.0 and 2.0.2, and its build inputs at 2.0.0's commit do not read: {stale_why}"),
        ]
    );
    // A `[patch]` of the git source to a fork in the tree at a pre-release, the fork no member a
    // release builds from its folder: refused, as for a fork of a registry crate.
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\nexclude = [\"forks\"]\n\n[patch.\"https://example.invalid/gitdep\"]\ngitdep = { path = \"forks/gitdep\" }\n");
    r.write("forks/gitdep/Cargo.toml", "[workspace]\nresolver = \"3\"\n\n[package]\nname = \"gitdep\"\nversion = \"0.2.0-dev\"\nedition = \"2024\"\n");
    r.write("forks/gitdep/src/lib.rs", "\n");
    r.write("Cargo.lock", "version = 4\n\n[[package]]\nname = \"gitdep\"\nversion = \"0.2.0-dev\"\n\n[[package]]\nname = \"veredas-git\"\nversion = \"2.0.0\"\ndependencies = [\n \"gitdep\",\n]\n");
    let patched = r.commit("the git source patched to a fork");
    let held = manifest::components_at(r.path(), &patched, &mut Vec::new()).unwrap();
    assert_eq!(held["veredas-git"].inputs, Err("its Cargo.lock's gitdep 0.2.0-dev has no source and is no member a release builds from its folder".to_string()));
}

#[test]
fn round_twenty_a_shebang_and_raw_identifiers_as_rustc_reads_them() {
    use alforge::inputs::{is_shebang, literals, named};
    // An inner attribute on the first line is no shebang, whatever whitespace or plain comments
    // stand between `#!` and its `[`, across lines.
    assert_eq!(literals("#![doc = include_str!(\"../README.md\")]\n"), ["../README.md"]);
    assert_eq!(literals("#!/* a comment */[doc = include_str!(\"c.md\")]\n"), ["c.md"]);
    assert_eq!(literals("#! // a comment\n\n[doc = include_str!(\"d.md\")]\n"), ["d.md"]);
    assert!(!is_shebang("#!/* a /* nested */ one */ [x]"));
    // A doc comment is a token of its own: the line is a shebang. `/**/` and `////` are plain.
    assert!(is_shebang("#!/// a doc\n[x]") && is_shebang("#!//! a doc\n[x]") && is_shebang("#!/** a doc */[x]") && is_shebang("#!/*! a doc */[x]"));
    assert!(!is_shebang("#!/**/[x]") && !is_shebang("#!//// plain\n[x]") && !is_shebang("#!/*** plain */[x]"));
    assert!(is_shebang("#!/usr/bin/env run") && is_shebang("#!") && !is_shebang("fn main() {}"));
    // A byte-order mark goes first, then the shebang: what the shebang's line opens (`/*`) hides
    // nothing after it.
    assert_eq!(literals("\u{feff}#!/usr/bin/env run /*\ninclude!(\"h.rs\");\n// */\n"), ["h.rs"]);
    // Raw identifiers: `r#include!` read as Rust in turn, `r#cfg_attr` read for its `path`.
    assert_eq!(named("r#include!(\"sub/inc.rs\");\n"), [("sub/inc.rs".to_string(), true)]);
    assert_eq!(literals("#[r#cfg_attr(all(), path = \"sub/m.rs\")]\nmod m;\n"), ["sub/m.rs"]);
}

#[test]
fn round_twenty_one_a_path_package_the_lock_reaches_is_read_as_one_reached_by_path() {
    // `foo`, a crate of crates.io patched to the member `tools/foo`, which includes a file outside
    // its folder and uses `baz` (and, for its tests alone, `qux`); and `itoa`, patched to a fork
    // in its own workspace that veredas-b uses by path. veredas-a uses both as crates of crates.io,
    // the patch putting the packages by path in their place: read as packages reached by path. Cargo's
    // dep-info follows a package by path from another: the cut holds what they read too. veredas-c
    // reaches `foo` only behind `bar`, a crate of the registry, where cargo's dep-info does not
    // follow it: refused, its build's reads beyond the scan judged by no one.
    let reg = "registry+https://github.com/rust-lang/crates.io-index";
    let r = Repo::new();
    r.write(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\", \"tools/foo\"]\nexclude = [\"forks\"]\n\n[patch.crates-io]\nfoo = { path = \"tools/foo\" }\nitoa = { path = \"forks/itoa\" }\n",
    );
    r.write("crates/veredas-a/Cargo.toml", "[package]\nname = \"veredas-a\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nfoo = \"1\"\nitoa = \"1\"\n");
    r.write("crates/veredas-c/Cargo.toml", "[package]\nname = \"veredas-c\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nbar = \"1\"\nserde_json = \"1\"\n");
    r.write("crates/veredas-c/src/lib.rs", "\n");
    r.write("crates/veredas-a/src/main.rs", "fn main() {}\n");
    r.write("crates/veredas-b/Cargo.toml", "[package]\nname = \"veredas-b\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nitoa = { path = \"../../forks/itoa\" }\n");
    r.write("crates/veredas-b/src/lib.rs", "\n");
    r.write("tools/foo/Cargo.toml", "[package]\nname = \"foo\"\nversion = \"1.0.0\"\nedition = \"2024\"\n\n[dependencies]\nbaz = \"1\"\n\n[dev-dependencies]\nqux = \"1\"\n");
    r.write("tools/foo/src/lib.rs", "pub const T: &str = include_str!(\"../../../docs/foo.txt\");\n");
    r.write("docs/foo.txt", "text one\n");
    r.write("forks/itoa/Cargo.toml", "[workspace]\nresolver = \"3\"\n\n[package]\nname = \"itoa\"\nversion = \"1.0.18\"\nedition = \"2024\"\n");
    r.write("forks/itoa/src/lib.rs", "\n");
    let lock = |baz: &str, qux: &str| {
        format!(
            "version = 4\n\n[[package]]\nname = \"bar\"\nversion = \"1.0.0\"\nsource = \"{reg}\"\nchecksum = \"1111\"\ndependencies = [\n \"foo\",\n]\n\n\
             [[package]]\nname = \"baz\"\nversion = \"{baz}\"\nsource = \"{reg}\"\nchecksum = \"2222{baz}\"\n\n\
             [[package]]\nname = \"foo\"\nversion = \"1.0.0\"\ndependencies = [\n \"baz\",\n \"qux\",\n]\n\n[[package]]\nname = \"itoa\"\nversion = \"1.0.18\"\n\n\
             [[package]]\nname = \"qux\"\nversion = \"{qux}\"\nsource = \"{reg}\"\nchecksum = \"3333{qux}\"\n\n\
             [[package]]\nname = \"serde_json\"\nversion = \"1.0.140\"\nsource = \"{reg}\"\nchecksum = \"5555\"\ndependencies = [\n \"itoa\",\n]\n\n\
             [[package]]\nname = \"veredas-a\"\nversion = \"2.0.0\"\ndependencies = [\n \"foo\",\n \"itoa\",\n]\n\n[[package]]\nname = \"veredas-b\"\nversion = \"2.0.0\"\ndependencies = [\n \"itoa\",\n]\n\n\
             [[package]]\nname = \"veredas-c\"\nversion = \"2.0.0\"\ndependencies = [\n \"bar\",\n \"serde_json\",\n]\n"
        )
    };
    r.write("Cargo.lock", &lock("1.0.0", "1.0.0"));
    let c1 = r.commit("crates patched to a member and to a fork");
    let mut refusals = Vec::new();
    let held = manifest::components_at(r.path(), &c1, &mut refusals).unwrap();
    assert_eq!(refusals, Vec::<String>::new());
    let (inputs, packages) = (held["veredas-a"].inputs.as_ref().unwrap(), &held["veredas-a"].packages);
    let keys: Vec<&String> = inputs.0.keys().filter(|k| ![".cargo/config", ".cargo/config.toml"].contains(&k.as_str())).collect();
    assert_eq!(
        keys,
        [
            "Cargo.lock: baz 1.0.0",
            // The workspace's `[patch]` and its resolver, which cargo reads to build it (Q442).
            "Cargo.toml: patch",
            "Cargo.toml: resolver",
            "crates/veredas-a/",
            "docs/foo.txt",
            "forks/itoa/",
            "forks/itoa/Cargo.toml",
            "tools/foo/",
        ],
        "the patched member's own dependency and outside file, the fork and its workspace's manifest; never the member's test-only `qux`"
    );
    assert_eq!(packages.vendored.iter().collect::<Vec<_>>(), ["baz-1.0.0"]);
    assert_eq!(packages.names.iter().collect::<Vec<_>>(), ["baz", "foo", "itoa", "veredas-a"], "the locked crate among them, never the test-only `qux`");
    assert_eq!(
        held["veredas-c"].inputs,
        Err("its Cargo.lock reaches a package by path through a crate of the registry or git (itoa 1.0.18 through serde_json 1.0.140, foo 1.0.0 through bar 1.0.0): cargo's dep-info does not follow it there, so its build's reads would go unjudged".to_string()),
        "each named"
    );
    let pin = |release: &str, commit: &str| -> (PathBuf, Manifest) {
        let text = format!(
            "format = \"veredas-release\"\nversion = 1\nrelease = \"{release}\"\ncommit = \"{commit}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\n\n\
             [[component]]\nname = \"veredas-a\"\nversion = \"2.0.0\"\nbins = [\"veredas-a\"]\n\n[tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
        );
        (PathBuf::from(format!("{release}.toml")), manifest::load(&text).unwrap())
    };
    let charged = |c2: &str| -> Vec<String> { manifest::check_together(r.path(), &[pin("2.0.0", &c1), pin("2.0.1", c2)]).unwrap() };
    let refusal = |what: &str| format!("veredas-a 2.0.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs ({what}): a version names everything its build reads");
    // The file the patched member includes changed: charged.
    r.write("docs/foo.txt", "text two\n");
    let c2 = r.commit("the patched member's file changed");
    assert_eq!(charged(&c2), [refusal("docs/foo.txt")]);
    // Its own dependency updated: charged. Its test-only dependency updated: not.
    r.write("docs/foo.txt", "text one\n");
    r.write("Cargo.lock", &lock("1.0.1", "1.0.0"));
    let c3 = r.commit("cargo update -p baz");
    assert_eq!(charged(&c3), [refusal("Cargo.lock: baz 1.0.0, Cargo.lock: baz 1.0.1")]);
    r.write("Cargo.lock", &lock("1.0.0", "1.0.1"));
    let c4 = r.commit("cargo update -p qux");
    assert_eq!(charged(&c4), Vec::<String>::new());
    // The fork's workspace manifest changed (its edition, which cargo compiles it with): charged.
    r.write("Cargo.lock", &lock("1.0.0", "1.0.0"));
    r.write("forks/itoa/Cargo.toml", "[workspace]\nresolver = \"3\"\n\n[package]\nname = \"itoa\"\nversion = \"1.0.18\"\nedition = \"2015\"\n");
    let c5 = r.commit("the fork's edition");
    assert_eq!(charged(&c5), [refusal("forks/itoa/, forks/itoa/Cargo.toml")]);
    // The patched member's library at a path outside its folder: that file is named.
    r.write("forks/itoa/Cargo.toml", "[workspace]\nresolver = \"3\"\n\n[package]\nname = \"itoa\"\nversion = \"1.0.18\"\nedition = \"2024\"\n");
    r.write("tools/foo/Cargo.toml", "[package]\nname = \"foo\"\nversion = \"1.0.0\"\nedition = \"2024\"\n\n[lib]\npath = \"../../docs/foo-lib.rs\"\n\n[dependencies]\nbaz = \"1\"\n\n[dev-dependencies]\nqux = \"1\"\n");
    r.write("docs/foo-lib.rs", "pub const L: &str = \"lib one\";\n");
    let c6 = r.commit("the patched member's library outside its folder");
    let held = manifest::components_at(r.path(), &c6, &mut Vec::new()).unwrap();
    assert!(held["veredas-a"].inputs.as_ref().unwrap().0.contains_key("docs/foo-lib.rs"), "{:?}", held["veredas-a"].inputs);
    r.write("docs/foo-lib.rs", "pub const L: &str = \"lib two\";\n");
    let c7 = r.commit("the library changed");
    assert_eq!(manifest::check_together(r.path(), &[pin("2.0.0", &c6), pin("2.0.1", &c7)]).unwrap(), [refusal("docs/foo-lib.rs")]);
}

#[test]
fn round_twenty_one_rustcs_whitespace_its_escapes_and_a_debugger_visualizer() {
    use alforge::inputs::{literals, named};
    // Rust's whitespace between `#!` and `[` (NEL, a vertical tab, a left-to-right mark): an inner
    // attribute, as rustc reads it.
    for ws in ["\u{85}", "\u{b}", "\u{200e}"] {
        assert_eq!(literals(&format!("#!{ws}[doc = include_str!(\"w.md\")]\n")), ["w.md"], "{ws:?}");
    }
    // A `\u{…}` escape with an underscore between its digits; a line continued, rustc skipping
    // only the ASCII whitespace after it.
    assert_eq!(literals("const A: &str = include_str!(\"d\\u{2E_}md\");\n"), ["d.md"]);
    assert_eq!(literals("const A: &str = include_str!(\"a\\\n \\t\u{a0}b.md\");\n"), ["a\t\u{a0}b.md"]);
    assert_eq!(literals("const A: &str = include_str!(\"a\\\n\u{a0}\u{c}b.md\");\n"), ["a\u{a0}\u{c}b.md"], "NBSP and a form feed kept");
    // A debugger visualizer's file, which rustc reads and embeds: named, read as data.
    assert_eq!(
        named("#![debugger_visualizer(gdb_script_file = \"../../docs/pretty.py\")]\n#![debugger_visualizer(natvis_file = \"v.natvis\")]\n"),
        [("../../docs/pretty.py".to_string(), false), ("v.natvis".to_string(), false)]
    );
}

#[test]
fn round_twenty_two_an_empty_required_features_a_blank_continued_line_and_a_lock_of_another_version() {
    use alforge::inputs::literals;
    // U+2028 between `#!` and `[`: an inner attribute, as rustc reads it. A line continued over a
    // blank line: rustc skips the newlines too.
    assert_eq!(literals("#!\u{2028}[doc = include_str!(\"w.md\")]\n"), ["w.md"]);
    assert_eq!(literals("const A: &str = include_str!(\"a\\\n\n  b.md\");\n"), ["ab.md"]);
    // `required-features = []` requires nothing: a bin cargo always builds, never an optional one.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\", \"tools/foo\"]\n\n[patch.crates-io]\nfoo = { path = \"tools/foo\" }\n");
    r.write(
        "crates/veredas-a/Cargo.toml",
        "[package]\nname = \"veredas-a\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[[bin]]\nname = \"sempre\"\npath = \"src/main.rs\"\nrequired-features = []\n",
    );
    r.write("crates/veredas-a/src/main.rs", "fn main() {}\n");
    // A component using `foo`, patched to the member at 1.0.1, where the lock pins a `foo` 1.0.0
    // by path: a stale lock, no package a release builds.
    r.write("crates/veredas-b/Cargo.toml", "[package]\nname = \"veredas-b\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nfoo = \"1\"\n");
    r.write("crates/veredas-b/src/lib.rs", "\n");
    r.write("tools/foo/Cargo.toml", "[package]\nname = \"foo\"\nversion = \"1.0.1\"\nedition = \"2024\"\n");
    r.write("tools/foo/src/lib.rs", "\n");
    r.write(
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"foo\"\nversion = \"1.0.0\"\n\n[[package]]\nname = \"veredas-a\"\nversion = \"2.0.0\"\n\n[[package]]\nname = \"veredas-b\"\nversion = \"2.0.0\"\ndependencies = [\n \"foo\",\n]\n",
    );
    let c = r.commit("an empty required-features, a stale lock");
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    assert_eq!((held["veredas-a"].bins.iter().map(String::as_str).collect::<Vec<_>>(), held["veredas-a"].features.len()), (vec!["sempre"], 0));
    assert_eq!(held["veredas-b"].inputs, Err("its Cargo.lock's foo 1.0.0 has no source and is no member a release builds from its folder".to_string()));
}

#[test]
fn round_twenty_three_a_replaced_or_patched_package_behind_a_git_crate_in_either_order_and_a_path_line_beside_a_registry_one() {
    let reg = "registry+https://github.com/rust-lang/crates.io-index";
    let git = "git+https://example.invalid/mac";
    let refused = |what: &str| format!("its Cargo.lock reaches a package by path through a crate of the registry or git ({what}): cargo's dep-info does not follow it there, so its build's reads would go unjudged");
    // A git proc-macro using `unicode-ident`, which a `[replace]` (or a `[patch]`) puts a member's
    // fork in place of; the component uses both. Cargo compiles the fork a second time for the
    // macro, in no dep-info judged: refused, whichever way the names sort (the macro walked before
    // the crate, or after it).
    for (mac, how) in [("gmac", "replace"), ("zmac", "replace"), ("gmac", "patch"), ("zmac", "patch")] {
        let r = Repo::new();
        let rule = match how {
            "replace" => "[replace]\n\"unicode-ident:1.0.24\" = { path = \"forks/unicode-ident\" }\n".to_string(),
            _ => "[patch.crates-io]\nunicode-ident = { path = \"forks/unicode-ident\" }\n".to_string(),
        };
        r.write("Cargo.toml", &format!("[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\", \"forks/unicode-ident\"]\n\n{rule}"));
        r.write(
            "crates/veredas-a/Cargo.toml",
            &format!("[package]\nname = \"veredas-a\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\n{mac} = {{ git = \"https://example.invalid/mac\" }}\nunicode-ident = \"=1.0.24\"\n"),
        );
        r.write("crates/veredas-a/src/lib.rs", "\n");
        // A component reaching the fork only through the macro.
        r.write("crates/veredas-c/Cargo.toml", &format!("[package]\nname = \"veredas-c\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\n{mac} = {{ git = \"https://example.invalid/mac\" }}\n"));
        r.write("crates/veredas-c/src/lib.rs", "\n");
        r.write("forks/unicode-ident/Cargo.toml", "[package]\nname = \"unicode-ident\"\nversion = \"1.0.24\"\nedition = \"2024\"\n");
        r.write("forks/unicode-ident/src/lib.rs", "\n");
        let (ui, entries) = match how {
            // A replaced crate stays locked from its source, the fork beside it without one: cargo
            // writes the source on the registry's, the two sharing a name and version.
            "replace" => (
                format!("unicode-ident 1.0.24 ({reg})"),
                format!("[[package]]\nname = \"unicode-ident\"\nversion = \"1.0.24\"\n\n[[package]]\nname = \"unicode-ident\"\nversion = \"1.0.24\"\nsource = \"{reg}\"\nchecksum = \"4444\"\nreplace = \"unicode-ident 1.0.24\"\n\n"),
            ),
            _ => ("unicode-ident".to_string(), "[[package]]\nname = \"unicode-ident\"\nversion = \"1.0.24\"\n\n".to_string()),
        };
        let mut deps = [format!("\"{mac}\""), format!("\"{ui}\"")];
        deps.sort();
        r.write(
            "Cargo.lock",
            &format!(
                "version = 4\n\n[[package]]\nname = \"{mac}\"\nversion = \"0.1.0\"\nsource = \"{git}#{c}\"\ndependencies = [\n \"{ui}\",\n]\n\n{entries}\
                 [[package]]\nname = \"veredas-a\"\nversion = \"2.0.0\"\ndependencies = [\n {},\n]\n\n[[package]]\nname = \"veredas-c\"\nversion = \"2.0.0\"\ndependencies = [\n \"{mac}\",\n]\n",
                deps.join(",\n "),
                c = "c".repeat(40)
            ),
        );
        let commit = r.commit("a fork behind a git macro");
        let mut refusals = Vec::new();
        let held = manifest::components_at(r.path(), &commit, &mut refusals).unwrap();
        assert_eq!(refusals, Vec::<String>::new(), "{mac} {how}");
        let what = format!("unicode-ident 1.0.24 through {mac} 0.1.0");
        assert_eq!(held["veredas-a"].inputs, Err(refused(&what)), "{mac} {how}: used directly and through the macro");
        assert_eq!(held["veredas-c"].inputs, Err(refused(&what)), "{mac} {how}: through the macro alone");
    }
    // A fork by path at its upstream's version beside that upstream from the registry: cargo writes
    // the line without a source for the fork, with one for the registry's. Each read, none refused.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\nexclude = [\"forks\"]\n");
    r.write("crates/veredas-a/Cargo.toml", "[package]\nname = \"veredas-a\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nitoa = { path = \"../../forks/itoa\" }\nmemchr = \"2\"\n");
    r.write("crates/veredas-a/src/lib.rs", "\n");
    r.write("crates/veredas-b/Cargo.toml", "[package]\nname = \"veredas-b\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nitoa = \"=1.0.18\"\n");
    r.write("crates/veredas-b/src/lib.rs", "\n");
    r.write("forks/itoa/Cargo.toml", "[workspace]\nresolver = \"3\"\n\n[package]\nname = \"itoa\"\nversion = \"1.0.18\"\nedition = \"2024\"\n");
    r.write("forks/itoa/src/lib.rs", "\n");
    r.write(
        "Cargo.lock",
        &format!(
            "version = 4\n\n[[package]]\nname = \"itoa\"\nversion = \"1.0.18\"\n\n[[package]]\nname = \"itoa\"\nversion = \"1.0.18\"\nsource = \"{reg}\"\nchecksum = \"1818\"\n\n\
             [[package]]\nname = \"memchr\"\nversion = \"2.7.4\"\nsource = \"{reg}\"\nchecksum = \"2747\"\n\n\
             [[package]]\nname = \"veredas-a\"\nversion = \"2.0.0\"\ndependencies = [\n \"itoa 1.0.18\",\n \"memchr\",\n]\n\n\
             [[package]]\nname = \"veredas-b\"\nversion = \"2.0.0\"\ndependencies = [\n \"itoa 1.0.18 ({reg})\",\n]\n"
        ),
    );
    let commit = r.commit("a fork at its upstream's version");
    let held = manifest::components_at(r.path(), &commit, &mut Vec::new()).unwrap();
    let keys = |n: &str| -> Vec<String> { held[n].inputs.as_ref().unwrap_or_else(|e| panic!("{n}: {e}")).0.keys().filter(|k| k.starts_with("Cargo.lock") || k.starts_with("forks")).cloned().collect() };
    assert_eq!(keys("veredas-a"), ["Cargo.lock: memchr 2.7.4", "forks/itoa/", "forks/itoa/Cargo.toml"]);
    assert_eq!(keys("veredas-b"), ["Cargo.lock: itoa 1.0.18"]);
}

#[test]
fn round_twenty_four_a_forks_optional_sibling_nothing_turns_on_is_not_compiled() {
    let reg = "registry+https://github.com/rust-lang/crates.io-index";
    // A fork kept in the tree in a workspace of its own (as the suite keeps IronCalc): its `fa` has
    // an optional `fb`, which uses `itoa`. Nothing turning `extra` on, cargo locks neither `fb` nor
    // `itoa` and builds `--locked`: the component's inputs read, `fb` using nothing of the lock.
    // Turned on, `fb` is locked and compiled, and `itoa` charges the component.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-a\"]\nexclude = [\"forks/f\"]\n");
    r.write("crates/veredas-a/src/lib.rs", "\n");
    r.write("forks/f/Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"fa\", \"fb\"]\n");
    r.write("forks/f/fa/Cargo.toml", "[package]\nname = \"fa\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nfb = { path = \"../fb\", optional = true }\n\n[features]\nextra = [\"dep:fb\"]\n");
    r.write("forks/f/fa/src/lib.rs", "\n");
    r.write("forks/f/fb/Cargo.toml", "[package]\nname = \"fb\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nitoa = \"1\"\n");
    r.write("forks/f/fb/src/lib.rs", "\n");
    for (on, lock, itoa) in [
        (false, "version = 4\n\n[[package]]\nname = \"fa\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"veredas-a\"\nversion = \"2.0.0\"\ndependencies = [\n \"fa\",\n]\n".to_string(), false),
        (
            true,
            format!(
                "version = 4\n\n[[package]]\nname = \"fa\"\nversion = \"0.1.0\"\ndependencies = [\n \"fb\",\n]\n\n[[package]]\nname = \"fb\"\nversion = \"0.1.0\"\ndependencies = [\n \"itoa\",\n]\n\n\
                 [[package]]\nname = \"itoa\"\nversion = \"1.0.15\"\nsource = \"{reg}\"\nchecksum = \"1515\"\n\n[[package]]\nname = \"veredas-a\"\nversion = \"2.0.0\"\ndependencies = [\n \"fa\",\n]\n"
            ),
            true,
        ),
    ] {
        let feature = if on { ", features = [\"extra\"]" } else { "" };
        r.write("crates/veredas-a/Cargo.toml", &format!("[package]\nname = \"veredas-a\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nfa = {{ path = \"../../forks/f/fa\"{feature} }}\n"));
        r.write("Cargo.lock", &lock);
        let commit = r.commit(if on { "the fork's extra on" } else { "the fork's extra off" });
        let mut refusals = Vec::new();
        let held = manifest::components_at(r.path(), &commit, &mut refusals).unwrap();
        assert_eq!(refusals, Vec::<String>::new(), "on: {on}");
        let keys: Vec<String> = held["veredas-a"].inputs.as_ref().unwrap_or_else(|e| panic!("on: {on}: {e}")).0.keys().filter(|k| k.starts_with("Cargo.lock") || k.starts_with("forks")).cloned().collect();
        let mut want = vec!["forks/f/Cargo.toml".to_string(), "forks/f/fa/".to_string(), "forks/f/fb/".to_string()];
        if itoa {
            want.insert(0, "Cargo.lock: itoa 1.0.15".to_string());
        }
        assert_eq!(keys, want, "on: {on}");
    }
    // A member of the workspace missing from its lock still names another workspace's lock.
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-a\", \"crates/veredas-b\"]\nexclude = [\"forks/f\"]\n");
    r.write("crates/veredas-b/Cargo.toml", "[package]\nname = \"veredas-b\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nitoa = \"1\"\n");
    r.write("crates/veredas-b/src/lib.rs", "\n");
    let commit = r.commit("a member the lock leaves out");
    let held = manifest::components_at(r.path(), &commit, &mut Vec::new()).unwrap();
    assert_eq!(held["veredas-b"].inputs, Err("its Cargo.lock does not pin veredas-b 2.0.0: the lock file is not this workspace's".to_string()));
}

/// A version names what cargo reads of the workspace's manifest to build its component, each part
/// by its value (docs/questions.md Q442, ruled 2026-11-26 "Only what cargo reads for it"): the
/// resolver, every profile, and the `[workspace.package]` keys, `[workspace.dependencies]` entries
/// and `[workspace.lints]` the component and the members it uses inherit, in their packages, their
/// normal, build and target dependencies and their lints. A comment, the layout, the member list,
/// the metadata, a test's own inherited dependency and what another member alone inherits charge
/// nothing.
#[test]
fn a_version_names_what_cargo_reads_of_the_workspace_manifest_for_it() {
    let r = Repo::new();
    let reg = "registry+https://github.com/rust-lang/crates.io-index";
    let workspace = "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-a\", \"crates/veredas-b\"]\n\n\
                     [workspace.package]\nedition = \"2024\"\nrust-version = \"1.85\"\nauthors = [\"x\"]\n\n\
                     [workspace.dependencies]\nitoa = \"1\"\nserde = \"1\"\ntempfile = \"3\"\nlibc = \"0.2\"\n\n\
                     [workspace.lints.rust]\nunsafe_code = \"forbid\"\n\n[workspace.metadata.notes]\nx = 1\n\n\
                     [profile.release]\nopt-level = 3\n\n[profile.dev]\ndebug = \"line-tables-only\"\n";
    r.write("Cargo.toml", workspace);
    r.write(
        "crates/veredas-a/Cargo.toml",
        "[package]\nname = \"veredas-a\"\nversion = \"2.0.0\"\nedition.workspace = true\nrust-version = { workspace = true }\n\n\
         [dependencies]\nitoa = { workspace = true }\n\n[target.'cfg(unix)'.dependencies]\nlibc.workspace = true\n\n\
         [dev-dependencies]\ntempfile = { workspace = true }\n\n[lints]\nworkspace = true\n",
    );
    r.write("crates/veredas-a/src/lib.rs", "\n");
    r.write(
        "crates/veredas-b/Cargo.toml",
        "[package]\nname = \"veredas-b\"\nversion = \"2.0.0\"\nedition.workspace = true\nauthors.workspace = true\n\n\
         [dependencies]\nserde.workspace = true\nveredas-a = { path = \"../veredas-a\" }\n",
    );
    r.write("crates/veredas-b/src/lib.rs", "\n");
    r.write(
        "Cargo.lock",
        &format!(
            "version = 4\n\n[[package]]\nname = \"itoa\"\nversion = \"1.0.11\"\nsource = \"{reg}\"\nchecksum = \"1111\"\n\n\
             [[package]]\nname = \"libc\"\nversion = \"0.2.170\"\nsource = \"{reg}\"\nchecksum = \"2222\"\n\n\
             [[package]]\nname = \"serde\"\nversion = \"1.0.200\"\nsource = \"{reg}\"\nchecksum = \"3333\"\n\n\
             [[package]]\nname = \"tempfile\"\nversion = \"3.10.0\"\nsource = \"{reg}\"\nchecksum = \"4444\"\n\n\
             [[package]]\nname = \"veredas-a\"\nversion = \"2.0.0\"\ndependencies = [\n \"itoa\",\n \"libc\",\n \"tempfile\",\n]\n\n\
             [[package]]\nname = \"veredas-b\"\nversion = \"2.0.0\"\ndependencies = [\n \"serde\",\n \"veredas-a\",\n]\n"
        ),
    );
    let c1 = r.commit("a workspace whose members inherit");
    let mut refusals = Vec::new();
    let held = manifest::components_at(r.path(), &c1, &mut refusals).unwrap();
    assert_eq!(refusals, Vec::<String>::new());
    let parts = |n: &str| -> Vec<String> { held[n].inputs.as_ref().unwrap().0.keys().filter(|k| k.starts_with("Cargo.toml")).cloned().collect() };
    let a = [
        "Cargo.toml: profile.dev",
        "Cargo.toml: profile.release",
        "Cargo.toml: resolver",
        "Cargo.toml: workspace.dependencies.itoa",
        "Cargo.toml: workspace.dependencies.libc",
        "Cargo.toml: workspace.lints",
        "Cargo.toml: workspace.package.edition",
        "Cargo.toml: workspace.package.rust-version",
    ];
    assert_eq!(parts("veredas-a"), a);
    // B: its own, and those of the member it uses.
    let mut b: Vec<&str> = a.to_vec();
    b.extend(["Cargo.toml: workspace.dependencies.serde", "Cargo.toml: workspace.package.authors"]);
    b.sort();
    assert_eq!(parts("veredas-b"), b);
    // Each by its value: the TOML read, not its text.
    assert_eq!(held["veredas-a"].inputs.as_ref().unwrap().0["Cargo.toml: profile.release"], "{\"opt-level\":3}");
    assert_eq!(held["veredas-a"].inputs.as_ref().unwrap().0["Cargo.toml: resolver"], "\"3\"");

    let pins = |release: &str, commit: &str| -> (PathBuf, Manifest) {
        let text = format!(
            "format = \"veredas-release\"\nversion = 1\nrelease = \"{release}\"\ncommit = \"{commit}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\n\n\
             [[component]]\nname = \"veredas-a\"\nversion = \"2.0.0\"\n\n[[component]]\nname = \"veredas-b\"\nversion = \"2.0.0\"\n\n\
             [tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
        );
        (PathBuf::from(format!("{release}.toml")), manifest::load(&text).unwrap())
    };
    let charged = |component: &str, inputs: &str| format!("{component} 2.0.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs ({inputs}): a version names everything its build reads");
    let both = |inputs: &str| vec![charged("veredas-a", inputs), charged("veredas-b", inputs)];
    let edit = |from: &'static str, to: &'static str| {
        move |r: &Repo| {
            assert_eq!(workspace.matches(from).count(), 1, "{from}");
            r.write("Cargo.toml", &workspace.replace(from, to));
        }
    };
    type Case = (&'static str, Box<dyn FnOnce(&Repo)>, Vec<String>);
    let cases: Vec<Case> = vec![
        ("a comment", Box::new(edit("[workspace.package]\n", "# Shared by every member.\n[workspace.package]\n")), vec![]),
        ("the metadata", Box::new(edit("x = 1", "x = 2")), vec![]),
        ("the entries' order and spacing", Box::new(edit("itoa = \"1\"\nserde = \"1\"\n", "serde   =   \"1\"\nitoa = \"1\"\n")), vec![]),
        ("a member added to the list", Box::new(|r: &Repo| {
            r.write("Cargo.toml", &workspace.replace("\"crates/veredas-b\"]", "\"crates/veredas-b\", \"crates/veredas-c\"]"));
            r.write("crates/veredas-c/Cargo.toml", "[package]\nname = \"veredas-c\"\nversion = \"2.0.0\"\nedition = \"2024\"\n");
            r.write("crates/veredas-c/src/lib.rs", "\n");
        }), vec![]),
        ("a dependency a test of A's alone inherits", Box::new(edit("tempfile = \"3\"", "tempfile = \"3.1\"")), vec![]),
        ("a dependency B alone inherits", Box::new(edit("serde = \"1\"", "serde = \"1.0.1\"")), vec![charged("veredas-b", "Cargo.toml: workspace.dependencies.serde")]),
        ("a key B alone inherits", Box::new(edit("authors = [\"x\"]", "authors = [\"y\"]")), vec![charged("veredas-b", "Cargo.toml: workspace.package.authors")]),
        ("a key A inherits, which B uses", Box::new(edit("rust-version = \"1.85\"", "rust-version = \"1.86\"")), both("Cargo.toml: workspace.package.rust-version")),
        ("a key no member inherits", Box::new(edit("authors = [\"x\"]\n", "authors = [\"x\"]\nlicense = \"MIT\"\n")), vec![]),
        ("a target's dependency A inherits", Box::new(edit("libc = \"0.2\"", "libc = \"0.2.1\"")), both("Cargo.toml: workspace.dependencies.libc")),
        ("the lints A inherits", Box::new(edit("unsafe_code = \"forbid\"", "unsafe_code = \"deny\"")), both("Cargo.toml: workspace.lints")),
        ("the release profile", Box::new(edit("opt-level = 3", "opt-level = 2")), both("Cargo.toml: profile.release")),
        ("the dev profile, one of the profiles", Box::new(edit("debug = \"line-tables-only\"", "debug = true")), both("Cargo.toml: profile.dev")),
        ("a profile added", Box::new(edit("[profile.dev]", "[profile.bench]\ndebug = true\n\n[profile.dev]")), both("Cargo.toml: profile.bench")),
        ("the resolver", Box::new(edit("resolver = \"3\"", "resolver = \"2\"")), both("Cargo.toml: resolver")),
    ];
    for (what, edit, want) in cases {
        let c = changed(&r, &c1, what, edit);
        assert_eq!(manifest::check_together(r.path(), &[pins("2.0.0", &c1), pins("2.0.1", &c)]).unwrap(), want, "{what}");
    }
}

/// Round 26's real forms (cargo 1.100 accepts each): the resolver cargo builds with, wherever it
/// comes from, named, and resolver 1, under which a test's dependencies and a root package turn
/// features on in what ships, refused; a test folder a module or a package can reach never left
/// out; the legacy `[project]` table's inherited keys read; a root package taking no bare feature.
#[test]
fn round_twenty_six_the_resolver_cargo_uses_and_test_folders_a_module_or_a_package_reaches() {
    let lib = |r: &Repo, name: &str, extra: &str| {
        r.write(&format!("crates/{name}/Cargo.toml"), &format!("[package]\nname = \"{name}\"\nversion = \"2.0.0\"\nedition = \"2024\"\n{extra}"));
        r.write(&format!("crates/{name}/src/lib.rs"), "\n");
    };
    let pins = |names: &[&str], release: &str, commit: &str| -> (PathBuf, Manifest) {
        let comps: String = names.iter().map(|n| format!("[[component]]\nname = \"{n}\"\nversion = \"2.0.0\"\n\n")).collect();
        let text = format!(
            "format = \"veredas-release\"\nversion = 1\nrelease = \"{release}\"\ncommit = \"{commit}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\n\n{comps}\
             [tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
        );
        (PathBuf::from(format!("{release}.toml")), manifest::load(&text).unwrap())
    };
    let resolver_one = "its workspace resolves features with resolver 1 (no `resolver` stated in a virtual workspace, or a root package of edition 2015 or 2018): a test's dependencies and the root package's then turn features on in what ships, which no version names; a release's workspace resolves with 2 or later";

    // A virtual workspace stating no resolver: cargo takes 1, and every pin is refused by it.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nmembers = [\"crates/veredas-core\"]\n");
    lib(&r, "veredas-core", "");
    let c = r.commit("no resolver");
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    assert_eq!(held["veredas-core"].inputs, Err(resolver_one.to_string()));
    assert_eq!(
        manifest::check_together(r.path(), &[pins(&["veredas-core"], "2.0.0", &c), pins(&["veredas-core"], "2.0.1", &c)]).unwrap(),
        [format!("veredas-core 2.0.0 is pinned by releases 2.0.0 and 2.0.1, and its build inputs at 2.0.0's commit do not read: {resolver_one}"), format!("veredas-core 2.0.0 is pinned by releases 2.0.0 and 2.0.1, and its build inputs at 2.0.1's commit do not read: {resolver_one}")]
    );
    // A root package's edition decides it: 2018 refused, 2021 is resolver 2, its own `resolver`
    // wins over its edition; an edition moved charges every component.
    let root_package = |edition: &str, resolver: &str| format!("[workspace]\nmembers = [\"crates/veredas-core\"]\n\n[package]\nname = \"suite\"\nversion = \"0.1.0\"\nedition = \"{edition}\"\n{resolver}");
    r.write("src/lib.rs", "\n");
    let resolver_at = |r: &Repo, root: &str| -> Result<String, String> {
        r.write("Cargo.toml", root);
        let c = r.commit(root);
        manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap()["veredas-core"].inputs.clone().map(|i| i.0["Cargo.toml: resolver"].clone())
    };
    assert_eq!(resolver_at(&r, &root_package("2018", "")), Err(resolver_one.to_string()));
    assert_eq!(resolver_at(&r, &root_package("2021", "")), Ok("\"2\"".to_string()));
    assert_eq!(resolver_at(&r, &root_package("2024", "")), Ok("\"3\"".to_string()));
    assert_eq!(resolver_at(&r, &root_package("2018", "resolver = \"2\"\n")), Ok("\"2\"".to_string()));
    r.write("Cargo.toml", &root_package("2021", ""));
    let a = r.commit("a root package of edition 2021");
    r.write("Cargo.toml", &root_package("2024", ""));
    let b = r.commit("its edition moved");
    assert_eq!(
        manifest::check_together(r.path(), &[pins(&["veredas-core"], "2.0.0", &a), pins(&["veredas-core"], "2.0.1", &b)]).unwrap(),
        ["veredas-core 2.0.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs (Cargo.toml: resolver): a version names everything its build reads"]
    );

    // A crate root at the package's top: its `mod examples;` is `examples/mod.rs`, so `examples/`
    // is the folder's like any other; so is `tests/` beside a file a `#[path]` names at the top,
    // which rustc reads as a `mod.rs` (round 27: its `mod tests;` is `tests/mod.rs`).
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n");
    lib(&r, "veredas-core", "");
    r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\nautoexamples = false\n\n[[bin]]\nname = \"veredas-portal\"\npath = \"main.rs\"\n");
    r.write("crates/veredas-portal/main.rs", "mod examples;\nfn main() { println!(\"{}\", examples::FIRST); }\n");
    r.write("crates/veredas-portal/examples/mod.rs", "pub const FIRST: &str = \"one\";\n");
    lib(&r, "veredas-base", "");
    r.write("crates/veredas-base/src/lib.rs", "#[path = \"../shared.rs\"]\nmod shared;\n");
    r.write("crates/veredas-base/shared.rs", "pub mod tests;\n");
    r.write("crates/veredas-base/tests/mod.rs", "pub const H: u8 = 1;\n");
    let c1 = r.commit("modules at the top");
    let held = manifest::components_at(r.path(), &c1, &mut Vec::new()).unwrap();
    for (n, folder) in [("veredas-portal", "crates/veredas-portal/examples/"), ("veredas-base", "crates/veredas-base/tests/")] {
        assert!(!held[n].inputs.as_ref().unwrap().0.contains_key(folder), "{folder} is not left out");
    }
    let names = ["veredas-base", "veredas-core", "veredas-portal"];
    for (file, text, charged) in [
        ("crates/veredas-portal/examples/mod.rs", "pub const FIRST: &str = \"one, changed\";\n", "veredas-portal 2.0.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs (crates/veredas-portal/): a version names everything its build reads"),
        ("crates/veredas-base/tests/mod.rs", "pub const H: u8 = 2;\n", "veredas-base 2.0.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs (crates/veredas-base/): a version names everything its build reads"),
    ] {
        r.write(file, text);
        let c = r.commit(file);
        assert_eq!(manifest::check_together(r.path(), &[pins(&names, "2.0.0", &c1), pins(&names, "2.0.1", &c)]).unwrap(), [charged], "{file}");
        r.git(&["reset", "-q", "--hard", &c1]);
    }

    // A package a build uses at another's top `examples/` (a fork kept in the tree) keeps its own
    // folder, and the folder holding it is not left out.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-portal\"]\nexclude = [\"forks/garfo\"]\n");
    r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\ngarfo-exemplos = { path = \"../../forks/garfo/examples\" }\n");
    r.write("crates/veredas-portal/src/main.rs", "fn main() {}\n");
    r.write("forks/garfo/Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"examples\"]\n\n[package]\nname = \"garfo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n");
    r.write("forks/garfo/src/lib.rs", "\n");
    r.write("forks/garfo/examples/Cargo.toml", "[package]\nname = \"garfo-exemplos\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\ngarfo = { path = \"..\" }\n");
    r.write("forks/garfo/examples/src/lib.rs", "mod words;\n");
    r.write("forks/garfo/examples/src/words.rs", "pub const W: &str = \"hello world\";\n");
    r.write("Cargo.lock", "version = 4\n\n[[package]]\nname = \"garfo\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"garfo-exemplos\"\nversion = \"0.1.0\"\ndependencies = [\n \"garfo\",\n]\n\n[[package]]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\ndependencies = [\n \"garfo-exemplos\",\n]\n");
    let c1 = r.commit("a fork's package in its examples/");
    let held = manifest::components_at(r.path(), &c1, &mut Vec::new()).unwrap();
    let named = &held["veredas-portal"].inputs.as_ref().unwrap().0;
    assert_ne!(named["forks/garfo/examples/"], alforge::inputs::LEFT_OUT);
    r.write("forks/garfo/examples/src/words.rs", "pub const W: &str = \"hello a changed world\";\n");
    let c = r.commit("a word changed");
    assert_eq!(
        manifest::check_together(r.path(), &[pins(&["veredas-portal"], "2.0.0", &c1), pins(&["veredas-portal"], "2.0.1", &c)]).unwrap(),
        ["veredas-portal 2.0.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs (forks/garfo/examples/): a version names everything its build reads"]
    );

    // `[project]`, cargo's older name for `[package]`: its inherited keys are read as the package's.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-app\"]\n\n[workspace.package]\nedition = \"2018\"\ndescription = \"first\"\n");
    r.write("crates/veredas-app/Cargo.toml", "[project]\nname = \"veredas-app\"\nversion = \"2.0.0\"\nedition.workspace = true\ndescription.workspace = true\n");
    r.write("crates/veredas-app/src/main.rs", "fn main() {}\n");
    let c = r.commit("a [project] table");
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    let parts: Vec<&String> = held["veredas-app"].inputs.as_ref().unwrap().0.keys().filter(|k| k.starts_with("Cargo.toml: workspace.")).collect();
    assert_eq!(parts, ["Cargo.toml: workspace.package.description", "Cargo.toml: workspace.package.edition"]);

    // A root package beside the component (resolver 1, under which cargo took a bare `--features
    // shell` for the root package's own, is refused above): the builder's `<package>/<feature>`
    // builds the component's bin that requires it.
    let r = Repo::new();
    r.write(".gitignore", "/target/\n");
    r.write("Cargo.toml", "[workspace]\nmembers = [\"crates/veredas-portal\"]\n\n[package]\nname = \"suite\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    r.write("src/lib.rs", "\n");
    r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[features]\nshell = []\n\n[[bin]]\nname = \"veredas-portal\"\npath = \"src/main.rs\"\n\n[[bin]]\nname = \"veredas-portal-shell\"\npath = \"src/shell.rs\"\nrequired-features = [\"shell\"]\n");
    r.write("crates/veredas-portal/src/main.rs", "fn main() {}\n");
    r.write("crates/veredas-portal/src/shell.rs", "fn main() {}\n");
    let c = r.commit("a root package");
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    let features: Vec<String> = held["veredas-portal"].features.iter().cloned().collect();
    let target = tempfile::tempdir().unwrap();
    let build = |args: &[String]| Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())).args(["build", "--offline", "-q", "-p", "veredas-portal", "--bins"]).args(args).env("CARGO_TARGET_DIR", target.path()).current_dir(r.path()).output().unwrap();
    let ours = build(&alforge::builder::feature_args("veredas-portal", &features));
    assert!(ours.status.success(), "{}", String::from_utf8_lossy(&ours.stderr));
    for b in ["veredas-portal", "veredas-portal-shell"] {
        assert!(target.path().join("debug").join(b).is_file(), "{b} built");
    }
}

/// Round 27's real forms: a file an `include!` names at a package's top, whose module folder is
/// that top (its `mod benches;` is `benches/mod.rs`), keeps the test folders; a package a build uses
/// nested inside another's folder (a fork's workspace member) is left out of the folder around it,
/// its tests and its sources charging its own folder alone.
#[test]
fn round_twenty_seven_a_module_an_include_puts_at_the_top_and_a_nested_packages_tests() {
    let pins = |names: &[&str], release: &str, commit: &str| -> (PathBuf, Manifest) {
        let comps: String = names.iter().map(|n| format!("[[component]]\nname = \"{n}\"\nversion = \"2.0.0\"\n\n")).collect();
        let text = format!(
            "format = \"veredas-release\"\nversion = 1\nrelease = \"{release}\"\ncommit = \"{commit}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\n\n{comps}\
             [tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
        );
        (PathBuf::from(format!("{release}.toml")), manifest::load(&text).unwrap())
    };
    let charged = |inputs: &str| format!("veredas-portal 2.0.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs ({inputs}): a version names everything its build reads");
    // `include!("../tables.rs")`, and `tables.rs` declaring `pub mod benches;`.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-portal\"]\n");
    r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\nautobenches = false\n");
    r.write("crates/veredas-portal/src/main.rs", "include!(\"../tables.rs\");\nfn main() { println!(\"{}\", benches::LIMIT); }\n");
    r.write("crates/veredas-portal/tables.rs", "pub mod benches;\n");
    r.write("crates/veredas-portal/benches/mod.rs", "pub const LIMIT: u32 = 100;\n");
    let c1 = r.commit("a module an include puts at the top");
    let held = manifest::components_at(r.path(), &c1, &mut Vec::new()).unwrap();
    assert!(!held["veredas-portal"].inputs.as_ref().unwrap().0.contains_key("crates/veredas-portal/benches/"));
    r.write("crates/veredas-portal/benches/mod.rs", "pub const LIMIT: u32 = 999;\n");
    let c2 = r.commit("its limit moved");
    assert_eq!(manifest::check_together(r.path(), &[pins(&["veredas-portal"], "2.0.0", &c1), pins(&["veredas-portal"], "2.0.1", &c2)]).unwrap(), [charged("crates/veredas-portal/")]);

    // A fork whose package `garfo` uses `garfo-impl`, nested in its folder with tests of its own.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-portal\"]\nexclude = [\"forks/garfo\"]\n");
    r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\ngarfo = { path = \"../../forks/garfo\" }\n");
    r.write("crates/veredas-portal/src/main.rs", "fn main() {}\n");
    r.write("forks/garfo/Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"impl\"]\n\n[package]\nname = \"garfo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\ngarfo-impl = { path = \"impl\" }\n");
    r.write("forks/garfo/src/lib.rs", "\n");
    r.write("forks/garfo/impl/Cargo.toml", "[package]\nname = \"garfo-impl\"\nversion = \"0.1.0\"\nedition = \"2024\"\n");
    r.write("forks/garfo/impl/src/lib.rs", "pub fn word() -> &'static str { \"word\" }\n");
    r.write("forks/garfo/impl/tests/word.rs", "#[test]\nfn word() {}\n");
    r.write("Cargo.lock", "version = 4\n\n[[package]]\nname = \"garfo\"\nversion = \"0.1.0\"\ndependencies = [\n \"garfo-impl\",\n]\n\n[[package]]\nname = \"garfo-impl\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\ndependencies = [\n \"garfo\",\n]\n");
    let c1 = r.commit("a nested package with its tests");
    let held = manifest::components_at(r.path(), &c1, &mut Vec::new()).unwrap();
    // Its tests are not left out (round 28): the package around it can reach them, by a module
    // beside its folder (`impl.rs`), an inline `mod impl {}` or its build script; they charge its
    // own folder, never the one around it.
    assert!(!held["veredas-portal"].inputs.as_ref().unwrap().0.contains_key("forks/garfo/impl/tests/"));
    for (file, text, want) in [
        ("forks/garfo/impl/tests/word.rs", "#[test]\nfn word() {}\n#[test]\nfn another() {}\n", vec![charged("forks/garfo/impl/")]),
        ("forks/garfo/impl/src/lib.rs", "pub fn word() -> &'static str { \"another word\" }\n", vec![charged("forks/garfo/impl/")]),
        ("forks/garfo/src/lib.rs", "pub fn outer() {}\n", vec![charged("forks/garfo/")]),
    ] {
        r.write(file, text);
        let c = r.commit(file);
        assert_eq!(manifest::check_together(r.path(), &[pins(&["veredas-portal"], "2.0.0", &c1), pins(&["veredas-portal"], "2.0.1", &c)]).unwrap(), want, "{file}");
        r.git(&["reset", "-q", "--hard", &c1]);
    }
}

/// Round 28's real forms (each building with cargo 1.100, each passing the laws): a package nested
/// in another's folder, whose test folder the outer package reaches by a module beside it
/// (`imp.rs` declaring `pub mod tests;`), an inline `mod imp { pub mod tests; }`, a `#[path]`
/// naming the folder on an inline module, or its build script reading a file there: each charged.
#[test]
fn round_twenty_eight_a_nested_packages_test_folder_its_outer_package_reaches() {
    let pins = |release: &str, commit: &str| -> (PathBuf, Manifest) {
        let text = format!(
            "format = \"veredas-release\"\nversion = 1\nrelease = \"{release}\"\ncommit = \"{commit}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\n\n\
             [[component]]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nbins = [\"veredas-portal\"]\n\n\
             [tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
        );
        (PathBuf::from(format!("{release}.toml")), manifest::load(&text).unwrap())
    };
    // The outer package's library and what else it holds, for each form, and the file it changes.
    type Form = (&'static str, &'static str, Vec<(&'static str, &'static str)>, &'static str);
    let forms: [Form; 4] = [
        ("a module beside the folder", "[lib]\npath = \"lib.rs\"\n", vec![("lib.rs", "pub mod imp;\npub fn word() -> &'static str { imp::tests::WORD }\n"), ("imp.rs", "pub mod tests;\n")], "imp/tests/mod.rs"),
        ("an inline module", "[lib]\npath = \"lib.rs\"\n", vec![("lib.rs", "mod imp {\n    pub mod tests;\n}\npub fn word() -> &'static str { imp::tests::WORD }\n")], "imp/tests/mod.rs"),
        ("a `#[path]` naming the folder", "", vec![("src/lib.rs", "#[path = \"../imp\"]\nmod imp {\n    pub mod tests;\n}\npub fn word() -> &'static str { imp::tests::WORD }\n")], "imp/tests/mod.rs"),
        (
            "its build script",
            "",
            vec![
                ("build.rs", "fn main() {\n    println!(\"cargo::rerun-if-changed=imp/tests/words.txt\");\n    let w = std::fs::read_to_string(\"imp/tests/words.txt\").unwrap();\n    std::fs::write(std::path::Path::new(&std::env::var(\"OUT_DIR\").unwrap()).join(\"word.rs\"), format!(\"pub const WORD: &str = {:?};\", w.trim())).unwrap();\n}\n"),
                ("src/lib.rs", "include!(concat!(env!(\"OUT_DIR\"), \"/word.rs\"));\npub fn word() -> &'static str { WORD }\n"),
            ],
            "imp/tests/words.txt",
        ),
    ];
    for (what, lib, files, changed) in forms {
        let r = Repo::new();
        r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-portal\"]\nexclude = [\"forks/garfo\"]\n");
        r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\ngarfo = { path = \"../../forks/garfo\" }\n");
        r.write("crates/veredas-portal/src/main.rs", "fn main() { println!(\"{}\", garfo::word()); }\n");
        r.write("forks/garfo/Cargo.toml", &format!("[workspace]\nresolver = \"3\"\nmembers = [\"imp\"]\n\n[package]\nname = \"garfo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{lib}\n[dependencies]\ngarfo-imp = {{ path = \"imp\" }}\n"));
        for (f, t) in &files {
            r.write(&format!("forks/garfo/{f}"), t);
        }
        r.write("forks/garfo/imp/Cargo.toml", "[package]\nname = \"garfo-imp\"\nversion = \"0.1.0\"\nedition = \"2024\"\n");
        r.write("forks/garfo/imp/src/lib.rs", "\n");
        r.write("forks/garfo/imp/tests/mod.rs", "pub const WORD: &str = \"one\";\n");
        r.write("forks/garfo/imp/tests/words.txt", "one\n");
        r.write("forks/garfo/imp/tests/words.rs", "#[test]\nfn words() {}\n");
        r.write("Cargo.lock", "version = 4\n\n[[package]]\nname = \"garfo\"\nversion = \"0.1.0\"\ndependencies = [\n \"garfo-imp\",\n]\n\n[[package]]\nname = \"garfo-imp\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\ndependencies = [\n \"garfo\",\n]\n");
        let c1 = r.commit(what);
        r.write(&format!("forks/garfo/{changed}"), if changed.ends_with(".txt") { "two\n" } else { "pub const WORD: &str = \"two\";\n" });
        let c2 = r.commit("the word changed");
        let said = manifest::check_together(r.path(), &[pins("2.0.0", &c1), pins("2.0.1", &c2)]).unwrap();
        assert_eq!(said.len(), 1, "{what}: {said:?}");
        assert!(said[0].starts_with("veredas-portal 2.0.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs (") && said[0].contains("forks/garfo/imp/"), "{what}: {said:?}");
    }
}

/// A bin whose required features only the toolchain its package's folder names builds (ORCL's front
/// end's driver, which needs its pinned nightly and `rustc_private`) is not shipped, and its
/// features are not turned on in the component's build (docs/questions.md Q449, taken meanwhile);
/// a bin without required features beside it ships, and so does every bin of a package naming no
/// toolchain of its own.
#[test]
fn a_bin_only_the_toolchain_its_folder_names_builds_is_not_shipped() {
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n");
    r.write(
        "crates/orcl-front/Cargo.toml",
        "[package]\nname = \"orcl-front\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[features]\ndriver = []\n\n\
         [[bin]]\nname = \"orcl-front-driver\"\npath = \"src/driver.rs\"\nrequired-features = [\"driver\"]\n\n[[bin]]\nname = \"orcl-front-shell\"\npath = \"src/shell.rs\"\n",
    );
    r.write("crates/orcl-front/rust-toolchain", "nightly-2026-11-21\n");
    r.write("crates/orcl-front/src/lib.rs", "\n");
    r.write("crates/orcl-front/src/driver.rs", "fn main() {}\n");
    r.write("crates/orcl-front/src/shell.rs", "fn main() {}\n");
    r.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[features]\nx = []\n\n[[bin]]\nname = \"needs-x\"\npath = \"src/x.rs\"\nrequired-features = [\"x\"]\n");
    r.write("crates/veredas-core/src/lib.rs", "\n");
    r.write("crates/veredas-core/src/x.rs", "fn main() {}\n");
    let c = r.commit("a driver of another toolchain");
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    let front = &held["orcl-front"];
    let names = |s: &std::collections::BTreeSet<String>| s.iter().map(String::as_str).collect::<Vec<_>>().join(" ");
    assert_eq!((names(&front.bins), names(&front.unshipped), front.features.len()), ("orcl-front-shell".to_string(), "orcl-front-driver".to_string(), 0));
    assert_eq!((names(&held["veredas-core"].bins), held["veredas-core"].unshipped.len()), ("needs-x".to_string(), 0));
    let text = |front: &str| {
        format!(
            "format = \"veredas-release\"\nversion = 1\nrelease = \"2.0.0\"\ncommit = \"{c}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\n\n\
             [[component]]\nname = \"orcl-front\"\nversion = \"2.0.0\"\nbins = [{front}]\n\n[[component]]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nbins = [\"needs-x\"]\n\n\
             [tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
        )
    };
    let check = |t: &str| manifest::check(r.path(), &manifest::load(t).unwrap()).unwrap();
    assert_eq!(check(&text("\"orcl-front-shell\"")), Vec::<String>::new());
    assert_eq!(
        check(&text("\"orcl-front-driver\", \"orcl-front-shell\"")),
        [format!("orcl-front's `orcl-front-driver` needs a feature only the toolchain its folder names builds at {c}: a release does not ship it (docs/questions.md Q449)")]
    );
    // This repository's own: ORCL's front end ships its library alone.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let head = String::from_utf8(Command::new("git").arg("-C").arg(&root).args(["rev-parse", "HEAD"]).output().unwrap().stdout).unwrap();
    let ours = manifest::components_at(&root, head.trim(), &mut Vec::new()).unwrap();
    if let Some(h) = ours.get("orcl-front") {
        assert_eq!((h.bins.len(), names(&h.unshipped)), (0, "orcl-front-driver".to_string()));
    }
}

/// Round 29's real forms: a module a kept file reaches by a plain `mod x;` in a test folder, which
/// in turn reaches another (`examples/common/mod.rs` declaring `mod table;`, whose `include!` of a
/// file at the top declares `pub mod tests;`), and a `#[path]` naming a test folder on an inline
/// module inside such a module. What rustc may read is followed through `mod` declarations, both
/// ways it reads a file, until no test folder left out is reached: each charges the package.
#[test]
fn round_twenty_nine_modules_followed_into_test_folders_until_none_is_reached() {
    let pins = |release: &str, commit: &str| -> (PathBuf, Manifest) {
        let text = format!(
            "format = \"veredas-release\"\nversion = 1\nrelease = \"{release}\"\ncommit = \"{commit}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\n\n\
             [[component]]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nbins = [\"veredas-portal\"]\n\n\
             [tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
        );
        (PathBuf::from(format!("{release}.toml")), manifest::load(&text).unwrap())
    };
    type Form = (&'static str, Vec<(&'static str, &'static str)>, &'static str);
    let forms: [Form; 2] = [
        (
            "an include at the top declaring the tests' module",
            vec![
                ("examples/common/mod.rs", "mod table;\npub fn word() -> &'static str { table::tests::WORD }\n"),
                ("examples/common/table.rs", "include!(\"../../table.in\");\n"),
                ("table.in", "pub mod tests;\n"),
                ("tests/mod.rs", "pub const WORD: &str = \"one\";\n"),
            ],
            "tests/mod.rs",
        ),
        (
            "a #[path] naming the tests' folder on an inline module",
            vec![
                ("examples/common/mod.rs", "mod table;\npub fn word() -> &'static str { table::fixtures::common::WORD }\n"),
                ("examples/common/table.rs", "#[path = \"../../tests\"]\npub mod fixtures {\n    pub mod common;\n}\n"),
                ("examples/demo.rs", "mod common;\nfn main() { println!(\"{}\", common::word()); }\n"),
                ("tests/common/mod.rs", "pub const WORD: &str = \"one\";\n"),
                ("tests/words.rs", "mod common;\n#[test]\nfn word() { assert_eq!(common::WORD, \"one\"); }\n"),
            ],
            "tests/common/mod.rs",
        ),
    ];
    for (what, files, changed) in forms {
        let r = Repo::new();
        r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-portal\"]\n");
        r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\n");
        r.write("crates/veredas-portal/src/main.rs", "#[path = \"../examples/common/mod.rs\"]\nmod common;\nfn main() { println!(\"{}\", common::word()); }\n");
        for (f, t) in &files {
            r.write(&format!("crates/veredas-portal/{f}"), t);
        }
        let c1 = r.commit(what);
        let held = manifest::components_at(r.path(), &c1, &mut Vec::new()).unwrap();
        let named = &held["veredas-portal"].inputs.as_ref().unwrap().0;
        assert!(!named.contains_key("crates/veredas-portal/tests/") && !named.contains_key("crates/veredas-portal/examples/"), "{what}: {named:?}");
        r.write(&format!("crates/veredas-portal/{changed}"), "pub const WORD: &str = \"two\";\n");
        let c2 = r.commit("the word changed");
        assert_eq!(
            manifest::check_together(r.path(), &[pins("2.0.0", &c1), pins("2.0.1", &c2)]).unwrap(),
            ["veredas-portal 2.0.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs (crates/veredas-portal/): a version names everything its build reads"],
            "{what}"
        );
    }
    // A module a file outside the folders declares (a `#[path]` file, read as a `mod.rs`): charged
    // as a file of its own, which round 29's answer lets the scan reach.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-portal\"]\n");
    r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\n");
    r.write("crates/veredas-portal/src/main.rs", "#[path = \"../../../docs/outer.rs\"]\nmod outer;\nfn main() { println!(\"{}\", outer::helper::H); }\n");
    r.write("docs/outer.rs", "pub mod helper;\n");
    r.write("docs/helper.rs", "pub const H: u8 = 1;\n");
    let c1 = r.commit("a module beside an outside file");
    let held = manifest::components_at(r.path(), &c1, &mut Vec::new()).unwrap();
    assert!(held["veredas-portal"].inputs.as_ref().unwrap().0.contains_key("docs/helper.rs"));
    r.write("docs/helper.rs", "pub const H: u8 = 2;\n");
    let c2 = r.commit("the helper changed");
    assert_eq!(
        manifest::check_together(r.path(), &[pins("2.0.0", &c1), pins("2.0.1", &c2)]).unwrap(),
        ["veredas-portal 2.0.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs (docs/helper.rs): a version names everything its build reads"]
    );
    // The declarations read from the tokens: inline modules' folders, raw names, a `mod` a comment or
    // a string holds no declaration.
    assert_eq!(
        alforge::inputs::declared("mod a;\npub mod b { mod c; pub(crate) mod d { mod e; } }\nmod r#f;\n// mod g;\nconst S: &str = \"mod h;\";\nmod i {}\n").unwrap(),
        ["a", "b/c", "b/d/e", "f"]
    );
}

/// Round 30's real form: a `#[path]` on an inline module naming a folder outside every package
/// folder (`mod shared { pub mod words; }` from `shared/`): every module file rustc loads there is
/// read in turn, so the data file one includes and the test folder one names are charged.
#[test]
fn round_thirty_a_folder_an_inline_modules_path_names_is_read_whole() {
    let pins = |release: &str, commit: &str| -> (PathBuf, Manifest) {
        let text = format!(
            "format = \"veredas-release\"\nversion = 1\nrelease = \"{release}\"\ncommit = \"{commit}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\n\n\
             [[component]]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nbins = [\"veredas-portal\"]\n\n\
             [tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
        );
        (PathBuf::from(format!("{release}.toml")), manifest::load(&text).unwrap())
    };
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-portal\"]\n");
    r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\n");
    r.write("crates/veredas-portal/src/main.rs", "#[path = \"../../../shared\"]\nmod shared {\n    pub mod words;\n}\nfn main() { println!(\"{} {}\", shared::words::TEXT, shared::words::common::W); }\n");
    r.write("shared/words.rs", "pub const TEXT: &str = include_str!(\"../docs/word.txt\");\n#[path = \"../crates/veredas-portal/tests/common/mod.rs\"]\npub mod common;\n");
    r.write("docs/word.txt", "one");
    r.write("crates/veredas-portal/tests/common/mod.rs", "pub const W: &str = \"one\";\n");
    r.write("crates/veredas-portal/tests/words.rs", "mod common;\n#[test]\nfn w() {}\n");
    let c1 = r.commit("a folder an inline module's path names");
    let held = manifest::components_at(r.path(), &c1, &mut Vec::new()).unwrap();
    let named = &held["veredas-portal"].inputs.as_ref().unwrap().0;
    assert!(named.contains_key("shared") && named.contains_key("docs/word.txt") && !named.contains_key("crates/veredas-portal/tests/"), "{named:?}");
    for (file, text, inputs) in [("docs/word.txt", "two", "docs/word.txt"), ("crates/veredas-portal/tests/common/mod.rs", "pub const W: &str = \"deux\";\n", "crates/veredas-portal/")] {
        r.write(file, text);
        let c = r.commit(file);
        assert_eq!(
            manifest::check_together(r.path(), &[pins("2.0.0", &c1), pins("2.0.1", &c)]).unwrap(),
            [format!("veredas-portal 2.0.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs ({inputs}): a version names everything its build reads")],
            "{file}"
        );
        r.git(&["reset", "-q", "--hard", &c1]);
    }
}

/// Round 31's real forms: a module reached by a plain `mod x;` outside the package folders whose
/// data files (`include_str!`, `include_bytes!` into a left-out test folder) went unread, now read
/// by the one reading that follows modules; and a bin requiring a feature its package does not
/// define, which cargo builds never (it warns), so no release ships it and naming it is refused.
#[test]
fn round_thirty_one_a_modules_data_outside_the_folders_and_a_bin_cargo_never_builds() {
    let pins = |names: &[(&str, &str)], release: &str, commit: &str| -> (PathBuf, Manifest) {
        let comps: String = names.iter().map(|(n, b)| format!("[[component]]\nname = \"{n}\"\nversion = \"2.0.0\"\n{b}\n")).collect();
        let text = format!(
            "format = \"veredas-release\"\nversion = 1\nrelease = \"{release}\"\ncommit = \"{commit}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\n\n{comps}\
             [tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
        );
        (PathBuf::from(format!("{release}.toml")), manifest::load(&text).unwrap())
    };
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n");
    r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nveredas-core = { path = \"../veredas-core\" }\n");
    r.write("crates/veredas-portal/src/main.rs", "#[path = \"../../../shared/outer.rs\"]\nmod outer;\nfn main() { println!(\"{} {}\", outer::inner::TEXT, veredas_core::ROWS.len()); }\n");
    r.write("shared/outer.rs", "pub mod inner;\n");
    r.write("shared/inner.rs", "pub const TEXT: &str = include_str!(\"word.txt\");\n");
    r.write("shared/word.txt", "one");
    r.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[lib]\npath = \"../../shared/core.rs\"\n");
    r.write("shared/core.rs", "pub mod table;\npub use table::ROWS;\n");
    r.write("shared/table.rs", "pub const ROWS: &[u8] = include_bytes!(\"../crates/veredas-core/tests/rows.bin\");\n");
    r.write("crates/veredas-core/tests/rows.bin", "one");
    r.write("crates/veredas-core/tests/rows.rs", "#[test]\nfn rows() {}\n");
    let c1 = r.commit("modules outside the folders reading data");
    let both = [("veredas-core", ""), ("veredas-portal", "bins = [\"veredas-portal\"]")];
    let held = manifest::components_at(r.path(), &c1, &mut Vec::new()).unwrap();
    let named = &held["veredas-portal"].inputs.as_ref().unwrap().0;
    for k in ["shared/inner.rs", "shared/word.txt", "shared/table.rs", "crates/veredas-core/tests/rows.bin"] {
        assert!(named.contains_key(k), "{k}: {named:?}");
    }
    assert_eq!(named["crates/veredas-core/tests/"], alforge::inputs::LEFT_OUT);
    for (file, charged) in [("shared/word.txt", vec!["veredas-portal 2.0.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs (shared/word.txt): a version names everything its build reads"]), (
        "crates/veredas-core/tests/rows.bin",
        vec![
            "veredas-core 2.0.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs (crates/veredas-core/tests/rows.bin): a version names everything its build reads",
            "veredas-portal 2.0.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs (crates/veredas-core/tests/rows.bin): a version names everything its build reads",
        ],
    )] {
        r.write(file, "two");
        let c = r.commit(file);
        assert_eq!(manifest::check_together(r.path(), &[pins(&both, "2.0.0", &c1), pins(&both, "2.0.1", &c)]).unwrap(), charged, "{file}");
        r.git(&["reset", "-q", "--hard", &c1]);
    }

    // A bin requiring a feature its package does not define: never built, never shipped.
    r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nveredas-core = { path = \"../veredas-core\" }\n\n[[bin]]\nname = \"veredas-portal\"\npath = \"src/main.rs\"\n\n[[bin]]\nname = \"dead\"\npath = \"src/dead.rs\"\nrequired-features = [\"nope\"]\n");
    r.write("crates/veredas-portal/src/dead.rs", "fn main() {}\n");
    let c = r.commit("a bin cargo never builds");
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    let portal = &held["veredas-portal"];
    assert_eq!((portal.bins.iter().map(String::as_str).collect::<Vec<_>>(), portal.never.get("dead").map(String::as_str), portal.features.len()), (vec!["veredas-portal"], Some("nope"), 0));
    let check = |bins: &str| manifest::check(r.path(), &pins(&[("veredas-core", ""), ("veredas-portal", bins)], "2.0.0", &c).1).unwrap();
    assert_eq!(check("bins = [\"veredas-portal\"]"), Vec::<String>::new());
    assert_eq!(
        check("bins = [\"dead\", \"veredas-portal\"]"),
        [format!("veredas-portal's `dead` requires `nope`, which the package does not define: cargo builds it never at {c}")]
    );
    // Cargo's own reading: the release build makes no `dead`.
    let target = tempfile::tempdir().unwrap();
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())).args(["build", "--offline", "-q", "-p", "veredas-portal", "--bins"]).env("CARGO_TARGET_DIR", target.path()).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(target.path().join("debug/veredas-portal").is_file() && !target.path().join("debug/dead").exists());
}

/// Round 32's real forms: a `[patch]` target taken for another fork's member of its name and
/// version, which cargo neither locks nor builds; required features cargo can meet for no build of
/// the bins (an optional dependency's name a `dep:` hides, a dependency's feature it does not have,
/// a feature of the package's own written as a dependency's, a dev-dependency's feature, a
/// registry crate's feature it does not have); and a file proc-macro2 does not lex, its modules
/// read all the same.
#[test]
fn round_thirty_two_a_patch_beside_a_forks_namesake_features_cargo_never_meets_and_a_file_that_does_not_lex() {
    let cargo = || Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    let pkg = |name: &str, edition: &str, rest: &str| format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"{edition}\"\n{rest}");

    // A `[patch]` of `util` to `forks/util`, beside a fork whose own workspace holds an unbuilt
    // `util` of the same name and version: the lock's `util` is no package the workspace knows.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\nexclude = [\"forks\"]\n\n[patch.crates-io]\nutil = { path = \"forks/util\" }\n");
    r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nutil = \"0.1\"\ngarfo-a = { path = \"../../forks/garfo/a\" }\n");
    r.write("crates/veredas-portal/src/main.rs", "fn main() { util::word(); garfo_a::f(); }\n");
    r.write("forks/garfo/Cargo.toml", "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"util\"]\n");
    r.write("forks/garfo/a/Cargo.toml", &pkg("garfo-a", "2021", ""));
    r.write("forks/garfo/a/src/lib.rs", "pub fn f() {}\n");
    r.write("forks/garfo/util/Cargo.toml", &pkg("util", "2021", ""));
    r.write("forks/garfo/util/src/lib.rs", "pub fn word() {}\n");
    r.write("forks/util/Cargo.toml", &pkg("util", "2021", "\n[workspace]\n"));
    r.write("forks/util/src/lib.rs", "pub fn word() {}\n");
    let out = cargo().args(["generate-lockfile", "--offline"]).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let c = r.commit("a patch beside a fork's namesake");
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    assert_eq!(held["veredas-portal"].inputs, Err("its Cargo.lock's util 0.1.0 has no source and is no member a release builds from its folder".to_string()));
    // Cargo builds the patch's folder, not the fork's member.
    let out = cargo().args(["metadata", "--offline", "--format-version", "1"]).current_dir(r.path()).output().unwrap();
    let meta: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let util = meta["packages"].as_array().unwrap().iter().find(|p| p["name"] == "util").unwrap();
    assert!(util["manifest_path"].as_str().unwrap().ends_with("forks/util/Cargo.toml"), "{util}");

    // Required features: a bin ships when cargo can meet them for a build of the bins.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n");
    r.write(
        "crates/veredas-portal/Cargo.toml",
        "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n\
         [dependencies]\nveredas-extra = { path = \"../veredas-extra\", optional = true }\nveredas-core = { path = \"../veredas-core\" }\nitoa = \"=1.0.19\"\n\n\
         [dev-dependencies]\nveredas-dev = { path = \"../veredas-dev\" }\n\n\
         [features]\nshell = [\"dep:veredas-extra\"]\n\n\
         [[bin]]\nname = \"veredas-portal\"\npath = \"src/main.rs\"\n\n\
         [[bin]]\nname = \"hidden\"\npath = \"src/main.rs\"\nrequired-features = [\"veredas-extra\"]\n\n\
         [[bin]]\nname = \"missing\"\npath = \"src/main.rs\"\nrequired-features = [\"veredas-core/nope\"]\n\n\
         [[bin]]\nname = \"own\"\npath = \"src/main.rs\"\nrequired-features = [\"shell/x\"]\n\n\
         [[bin]]\nname = \"dev\"\npath = \"src/main.rs\"\nrequired-features = [\"veredas-dev/shout\"]\n\n\
         [[bin]]\nname = \"registry\"\npath = \"src/main.rs\"\nrequired-features = [\"itoa/nope\"]\n\n\
         [[bin]]\nname = \"window\"\npath = \"src/main.rs\"\nrequired-features = [\"shell\", \"veredas-core/yes\"]\n",
    );
    r.write("crates/veredas-portal/src/main.rs", "fn main() {}\n");
    r.write("crates/veredas-core/Cargo.toml", "[package]\nname = \"veredas-core\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[features]\nyes = []\n");
    r.write("crates/veredas-core/src/lib.rs", "\n");
    r.write("crates/veredas-extra/Cargo.toml", "[package]\nname = \"veredas-extra\"\nversion = \"2.0.0\"\nedition = \"2024\"\n");
    r.write("crates/veredas-extra/src/lib.rs", "\n");
    r.write("crates/veredas-dev/Cargo.toml", "[package]\nname = \"veredas-dev\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[features]\nshout = []\n");
    r.write("crates/veredas-dev/src/lib.rs", "\n");
    let out = cargo().args(["generate-lockfile", "--offline"]).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let c = r.commit("required features");
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    let portal = &held["veredas-portal"];
    assert_eq!(portal.bins.iter().map(String::as_str).collect::<Vec<_>>(), ["veredas-portal", "window"]);
    assert_eq!(portal.features.iter().map(String::as_str).collect::<Vec<_>>(), ["shell", "veredas-core/yes"]);
    let never: Vec<(&str, &str)> = portal.never.iter().map(|(b, f)| (b.as_str(), f.as_str())).collect();
    assert_eq!(never, [("dev", "veredas-dev/shout"), ("hidden", "veredas-extra"), ("missing", "veredas-core/nope"), ("own", "shell/x"), ("registry", "itoa/nope")]);
    // Cargo's own reading: the build of the bins with the features they need makes those two alone.
    let target = tempfile::tempdir().unwrap();
    let mut build = cargo();
    build.args(["build", "--offline", "--locked", "-q", "-p", "veredas-portal", "--bins"]).args(alforge::builder::feature_args("veredas-portal", &portal.features.iter().cloned().collect::<Vec<_>>()));
    let out = build.env("CARGO_TARGET_DIR", target.path()).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    for (bin, built) in [("veredas-portal", true), ("window", true), ("hidden", false), ("missing", false), ("own", false), ("dev", false), ("registry", false)] {
        assert_eq!(target.path().join(format!("debug/{bin}")).is_file(), built, "{bin}");
    }

    // A file outside the folders proc-macro2 does not lex (`'a#b`, which rustc's edition 2018
    // takes), declaring a module: the module is read all the same, and a change to it charged.
    let pins = |release: &str, commit: &str| -> (PathBuf, Manifest) {
        let text = format!(
            "format = \"veredas-release\"\nversion = 1\nrelease = \"{release}\"\ncommit = \"{commit}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\n\n\
             [[component]]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nbins = [\"veredas-portal\"]\n\n\
             [tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
        );
        (PathBuf::from(format!("{release}.toml")), manifest::load(&text).unwrap())
    };
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\nexclude = [\"forks\"]\n");
    r.write("crates/veredas-portal/Cargo.toml", "[package]\nname = \"veredas-portal\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nviejo = { path = \"../../forks/viejo\" }\n");
    r.write("crates/veredas-portal/src/main.rs", "fn main() { println!(\"{}\", viejo::word()); }\n");
    r.write("forks/viejo/Cargo.toml", &pkg("viejo", "2018", "\n[workspace]\n"));
    r.write("forks/viejo/src/lib.rs", "macro_rules! eat { ($($t:tt)*) => {}; }\n#[path = \"../../shared/outer.rs\"]\nmod outer;\npub fn word() -> &'static str { outer::inner::WORD }\n");
    r.write("forks/shared/outer.rs", "eat!('a#b);\npub mod inner;\n");
    r.write("forks/shared/inner.rs", "pub const WORD: &str = \"first\";\n");
    let out = cargo().args(["generate-lockfile", "--offline"]).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let c1 = r.commit("a file that does not lex");
    assert_eq!(alforge::inputs::declared("eat!('a#b);\npub mod inner;\n"), None);
    let held = manifest::components_at(r.path(), &c1, &mut Vec::new()).unwrap();
    let named = &held["veredas-portal"].inputs.as_ref().unwrap().0;
    assert!(named.contains_key("forks/shared/inner.rs"), "{named:?}");
    r.write("forks/shared/inner.rs", "pub const WORD: &str = \"CHANGED\";\n");
    let c2 = r.commit("the module changed");
    assert_eq!(
        manifest::check_together(r.path(), &[pins("2.0.0", &c1), pins("2.0.1", &c2)]).unwrap(),
        ["veredas-portal 2.0.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs (forks/shared/inner.rs): a version names everything its build reads"]
    );
    // Cargo builds it, the module's text in the build.
    let target = tempfile::tempdir().unwrap();
    let out = cargo().args(["build", "--offline", "--locked", "-q", "-p", "veredas-portal"]).env("CARGO_TARGET_DIR", target.path()).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

/// Round 33's real forms: a required feature of a dependency of another platform alone (cargo meets
/// it for no build of the release's target); a raw C string (`cr#"…"#`), which proc-macro2 reads in
/// every edition and rustc's 2018 does not, hiding an include and a `#[path]` module; and the text
/// reading of a file that does not lex, a raw `r#path`, one inside `cfg_attr` and a debugger's
/// script among its names.
#[test]
fn round_thirty_three_another_platforms_feature_a_raw_c_string_in_2018_and_what_the_text_reading_names() {
    let cargo = || Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    let pkg = |name: &str, edition: &str, rest: &str| format!("[package]\nname = \"{name}\"\nversion = \"2.0.0\"\nedition = \"{edition}\"\n{rest}");

    // A feature of a dependency for Windows alone, by path and of the registry, beside one for
    // unix: the first two never built on the release's target, the last shipped.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n");
    r.write(
        "crates/veredas-portal/Cargo.toml",
        &pkg(
            "veredas-portal",
            "2024",
            "\n[target.'cfg(windows)'.dependencies]\nveredas-win = { path = \"../veredas-win\" }\nwindows-sys = { version = \"=0.59.0\" }\n\n\
             [target.'cfg(all(unix, target_os = \"linux\", not(target_env = \"musl\")))'.dependencies]\nveredas-unix = { path = \"../veredas-unix\" }\n\n\
             [[bin]]\nname = \"veredas-portal\"\npath = \"src/main.rs\"\n\n\
             [[bin]]\nname = \"servico\"\npath = \"src/main.rs\"\nrequired-features = [\"veredas-win/svc\"]\n\n\
             [[bin]]\nname = \"registo\"\npath = \"src/main.rs\"\nrequired-features = [\"windows-sys/Win32_System_Services\"]\n\n\
             [[bin]]\nname = \"unix\"\npath = \"src/main.rs\"\nrequired-features = [\"veredas-unix/svc\"]\n",
        ),
    );
    r.write("crates/veredas-portal/src/main.rs", "fn main() {}\n");
    for p in ["veredas-win", "veredas-unix"] {
        r.write(&format!("crates/{p}/Cargo.toml"), &pkg(p, "2024", "\n[features]\nsvc = []\n"));
        r.write(&format!("crates/{p}/src/lib.rs"), "\n");
    }
    let out = cargo().args(["generate-lockfile", "--offline"]).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let c = r.commit("features of another platform's dependencies");
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    let portal = &held["veredas-portal"];
    assert_eq!(portal.bins.iter().map(String::as_str).collect::<Vec<_>>(), ["unix", "veredas-portal"]);
    let never: Vec<(&str, &str)> = portal.never.iter().map(|(b, f)| (b.as_str(), f.as_str())).collect();
    assert_eq!(never, [("registo", "windows-sys/Win32_System_Services"), ("servico", "veredas-win/svc")]);
    // Cargo's own build of the bins with the features they need: those two alone.
    let target = tempfile::tempdir().unwrap();
    let out = cargo()
        .args(["build", "--offline", "--locked", "-q", "-p", "veredas-portal@2.0.0", "--bins"])
        .args(alforge::builder::feature_args("veredas-portal", &portal.features.iter().cloned().collect::<Vec<_>>()))
        .env("CARGO_TARGET_DIR", target.path())
        .current_dir(r.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    for (bin, built) in [("veredas-portal", true), ("unix", true), ("servico", false), ("registo", false)] {
        assert_eq!(target.path().join(format!("debug/{bin}")).is_file(), built, "{bin}");
    }
    // Platforms read as cargo reads them.
    let linux = [("unix", None), ("target_os", Some("linux")), ("target_env", Some("gnu")), ("target_pointer_width", Some("64"))].map(|(n, v)| (n.to_string(), v.map(String::from)));
    let t = "x86_64-unknown-linux-gnu";
    for (spec, holds) in [
        ("cfg(windows)", false),
        ("cfg(unix)", true),
        ("cfg(not(windows))", true),
        ("cfg(any(windows, target_os = \"macos\"))", false),
        ("cfg(all(unix, target_pointer_width = \"64\"))", true),
        ("cfg(target_env = \"musl\")", false),
        ("x86_64-pc-windows-gnu", false),
        ("x86_64-unknown-linux-gnu", true),
        ("cfg(true)", true),
    ] {
        assert_eq!(alforge::inputs::platform_holds(spec, t, &linux), holds, "{spec}");
    }

    // Two forks of edition 2018 outside the folders, used by portal: one whose raw C string hides
    // an include and a `#[path]` module from proc-macro2 and not from rustc; one that does not lex
    // (`'a#b`), naming a module by `r#path`, one by `cfg_attr(…, r#path = …)` and a debugger's script.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\nexclude = [\"forks\"]\n");
    r.write("crates/veredas-portal/Cargo.toml", &pkg("veredas-portal", "2024", "\n[dependencies]\nviejo = { path = \"../../forks/viejo\" }\nviejo-dois = { path = \"../../forks/viejo-dois\" }\n"));
    r.write("crates/veredas-portal/src/main.rs", "fn main() { println!(\"{} {}\", viejo::WORD, viejo_dois::word()); }\n");
    r.write("forks/viejo/Cargo.toml", &pkg("viejo", "2018", "\n[workspace]\n"));
    let hiding = "macro_rules! eat { ($($t:tt)*) => {}; }\neat!(cr#\"a\");\npub const WORD: &str = include_str!(\"../../comum/palavras.txt\");\n#[path = \"../../comum/outer.rs\"]\nmod outer;\neat!(\"z\"#);\n";
    r.write("forks/viejo/src/lib.rs", hiding);
    r.write("forks/viejo-dois/Cargo.toml", &pkg("viejo-dois", "2018", "\n[workspace]\n"));
    r.write(
        "forks/viejo-dois/src/lib.rs",
        "#![debugger_visualizer(gdb_script_file = \"../../comum/printers.py\")]\nmacro_rules! eat { ($($t:tt)*) => {}; }\neat!('a#b);\n#[r#path = \"../../comum/regras.rs\"]\nmod regras;\n#[cfg_attr(all(), r#path = \"../../comum/outro.rs\")]\nmod outro;\npub fn word() -> &'static str { regras::W }\n",
    );
    r.write("forks/comum/palavras.txt", "first");
    r.write("forks/comum/outer.rs", "\n");
    r.write("forks/comum/regras.rs", "pub const W: &str = \"rule\";\n");
    r.write("forks/comum/outro.rs", "\n");
    r.write("forks/comum/printers.py", "# a gdb script\n");
    let out = cargo().args(["generate-lockfile", "--offline"]).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let c = r.commit("forks of 2018");
    // Rustc's 2018 builds it, reading each.
    let target = tempfile::tempdir().unwrap();
    let out = cargo().args(["build", "--offline", "--locked", "-q", "-p", "veredas-portal@2.0.0"]).env("CARGO_TARGET_DIR", target.path()).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(alforge::inputs::declared(hiding), None);
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    let named = &held["veredas-portal"].inputs.as_ref().unwrap().0;
    for k in ["forks/comum/palavras.txt", "forks/comum/outer.rs", "forks/comum/regras.rs", "forks/comum/outro.rs", "forks/comum/printers.py"] {
        assert!(named.contains_key(k), "{k}: {named:?}");
    }
}

/// Round 34's real forms: a crate a dependency's feature its executables need turns on, pinned by
/// the lock for another package only (a repository tool's indexmap), charged to the component, so
/// moving its lock entry changes the version's inputs; and a weak feature its plain and dependency
/// features make together (`p` with `r/x`, `q?/f`), treed with every feature the builder passes,
/// so what it builds outside the lock (ryu) is refused.
#[test]
fn round_thirty_four_what_a_dependencys_feature_builds_is_charged_and_treed_with_every_feature() {
    let cargo = || Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    let pins = |release: &str, commit: &str| -> (PathBuf, Manifest) {
        let text = format!(
            "format = \"veredas-release\"\nversion = 1\nrelease = \"{release}\"\ncommit = \"{commit}\"\ntarget = \"x86_64-unknown-linux-gnu\"\ntoolchain = \"rustc 1.100.0\"\n\n\
             [[component]]\nname = \"veredas-core\"\nversion = \"2.1.0\"\nbins = [\"veredas-core\"]\n\n\
             [tested]\nsuite = \"cargo nextest run --workspace\"\ntogether = \"the bundle's bench and supervisão on its plant\"\n"
        );
        (PathBuf::from(format!("{release}.toml")), manifest::load(&text).unwrap())
    };
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\", \"tools/*\"]\n");
    r.write(
        "crates/veredas-core/Cargo.toml",
        "[package]\nname = \"veredas-core\"\nversion = \"2.1.0\"\nedition = \"2024\"\n\n[dependencies]\nserde_json = \"=1.0.154\"\n\n[[bin]]\nname = \"veredas-core\"\npath = \"src/main.rs\"\nrequired-features = [\"serde_json/preserve_order\"]\n",
    );
    r.write("crates/veredas-core/src/main.rs", "fn main() {}\n");
    // A repository tool pinning indexmap and foldhash for itself, never turning `preserve_order` on.
    r.write("tools/ferramenta/Cargo.toml", "[package]\nname = \"ferramenta\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n\n[dependencies]\nindexmap = \"2\"\nfoldhash = \"0.2\"\n");
    r.write("tools/ferramenta/src/lib.rs", "\n");
    let out = cargo().args(["generate-lockfile", "--offline"]).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let out = cargo().args(["update", "--offline", "-p", "indexmap", "--precise", "2.14.2"]).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let c1 = r.commit("serde_json's preserve_order, indexmap pinned by a tool");
    let held = manifest::components_at(r.path(), &c1, &mut Vec::new()).unwrap();
    let named = &held["veredas-core"].inputs.as_ref().unwrap().0;
    for k in ["Cargo.lock: indexmap 2.14.2", "Cargo.lock: hashbrown 0.17.2", "Cargo.lock: equivalent 1.0.3", "Cargo.lock: foldhash 0.2.0"] {
        assert!(named.contains_key(k), "{k}: {named:?}");
    }
    assert!(held["veredas-core"].packages.vendored.contains("indexmap-2.14.2"));
    let out = cargo().args(["update", "--offline", "-p", "indexmap", "--precise", "2.14.0"]).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let c2 = r.commit("indexmap moved in the lock alone");
    assert_eq!(
        manifest::check_together(r.path(), &[pins("2.0.0", &c1), pins("2.0.1", &c2)]).unwrap(),
        ["veredas-core 2.1.0 is pinned by releases 2.0.0 and 2.0.1 at different build inputs (Cargo.lock: indexmap 2.14.0, Cargo.lock: indexmap 2.14.2): a version names everything its build reads"]
    );

    // A weak feature the plain and the dependency feature make together, its crate unpinned.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\nexclude = [\"forks\"]\n");
    r.write("forks/garfo/Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"r\", \"q\"]\n");
    r.write("forks/garfo/r/Cargo.toml", "[package]\nname = \"r\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n\n[dependencies]\nq = { path = \"../q\", optional = true }\n\n[features]\nuseq = [\"dep:q\"]\nx = [\"q?/f\"]\n");
    r.write("forks/garfo/r/src/lib.rs", "\n");
    r.write("forks/garfo/q/Cargo.toml", "[package]\nname = \"q\"\nversion = \"0.1.0\"\nedition = \"2024\"\npublish = false\n\n[dependencies]\nryu = { version = \"1\", optional = true }\n\n[features]\nf = [\"dep:ryu\"]\n");
    r.write("forks/garfo/q/src/lib.rs", "\n");
    r.write(
        "crates/veredas-core/Cargo.toml",
        "[package]\nname = \"veredas-core\"\nversion = \"2.1.0\"\nedition = \"2024\"\n\n[dependencies]\nr = { path = \"../../forks/garfo/r\" }\nq = { path = \"../../forks/garfo/q\", optional = true }\n\n\
         [features]\np = [\"dep:q\", \"r/useq\"]\n\n[[bin]]\nname = \"veredas-core\"\npath = \"src/main.rs\"\nrequired-features = [\"p\", \"r/x\"]\n",
    );
    r.write("crates/veredas-core/src/main.rs", "fn main() {}\n");
    let out = cargo().args(["generate-lockfile", "--offline"]).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(!std::fs::read_to_string(r.path().join("Cargo.lock")).unwrap().contains("name = \"ryu\""));
    let c = r.commit("a weak feature two features make together");
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    let why = held["veredas-core"].inputs.as_ref().unwrap_err();
    assert!(why.contains("cargo builds ") && why.contains("ryu 1.") && why.contains("that its Cargo.lock does not pin"), "{why}");
    // Cargo's own build with the builder's features compiles ryu, held to no lock entry.
    let target = tempfile::tempdir().unwrap();
    let out = cargo()
        .args(["build", "--offline", "--locked", "-q", "-p", "veredas-core@2.1.0", "--bins"])
        .args(alforge::builder::feature_args("veredas-core", &["p".to_string(), "r/x".to_string()]))
        .env("CARGO_TARGET_DIR", target.path())
        .current_dir(r.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

/// Round 35's real form: a fork `[patch]`ed in for a crate a bin's dependency feature reaches behind
/// one of the registry (`hashbrown/default-hasher` reaching foldhash), lying in the folder of another
/// fork the component uses by path, its library starting outside it: no package the version reads
/// by path, its sources unread, so refused.
#[test]
fn round_thirty_five_a_patched_fork_behind_a_crate_of_the_registry_is_refused() {
    let cargo = || Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\nexclude = [\"forks\"]\n\n[patch.crates-io]\nfoldhash = { path = \"forks/garfo/foldhash\" }\n");
    r.write(
        "crates/veredas-core/Cargo.toml",
        "[package]\nname = \"veredas-core\"\nversion = \"2.1.0\"\nedition = \"2024\"\n\n[dependencies]\nhashbrown = { version = \"=0.15.5\", default-features = false }\ngarfo = { path = \"../../forks/garfo\" }\n\n\
         [dev-dependencies]\nfoldhash = \"0.1\"\n\n[[bin]]\nname = \"veredas-core\"\npath = \"src/main.rs\"\nrequired-features = [\"hashbrown/default-hasher\"]\n",
    );
    r.write("crates/veredas-core/src/main.rs", "fn main() {}\n");
    r.write("forks/garfo/Cargo.toml", "[workspace]\n\n[package]\nname = \"garfo\"\nversion = \"0.3.0\"\nedition = \"2024\"\n");
    r.write("forks/garfo/src/lib.rs", "\n");
    r.write("forks/garfo/foldhash/Cargo.toml", "[package]\nname = \"foldhash\"\nversion = \"0.1.5\"\nedition = \"2021\"\n\n[lib]\npath = \"../../../upstream/foldhash/lib.rs\"\n");
    r.write("upstream/foldhash/lib.rs", "\n");
    let out = cargo().args(["generate-lockfile", "--offline"]).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let c = r.commit("a patched fork behind hashbrown");
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    assert_eq!(
        held["veredas-core"].inputs.as_ref().unwrap_err(),
        "its executables need `hashbrown/default-hasher`, under which cargo builds a package by path through a crate of the registry or git (foldhash 0.1.5 (forks/garfo/foldhash) through hashbrown 0.15.5): cargo's dep-info does not follow it there, so its build's reads would go unjudged; \
         and cargo builds foldhash 0.1.5 (forks/garfo/foldhash) by path, no package its version reads by path (reached behind a crate, or by no edge of the lock from it): its sources go unread"
    );
}

/// Round 36's form: the same fork patched in behind hashbrown's `default-hasher`, lying at a used
/// package's own `examples/` (excluded from the workspace, as L1 asks), a folder the package leaves
/// out, which no key names as an input: refused, never read as a package the version reads by path.
#[test]
fn round_thirty_six_a_patched_fork_in_a_folder_a_package_leaves_out_is_refused() {
    let cargo = || Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    for folder in ["examples", "tests", "benches"] {
        let r = Repo::new();
        r.write("Cargo.toml", &format!("[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\nexclude = [\"crates/veredas-core/{folder}\"]\n\n[patch.crates-io]\nfoldhash = {{ path = \"crates/veredas-core/{folder}\" }}\n"));
        r.write(
            "crates/veredas-core/Cargo.toml",
            "[package]\nname = \"veredas-core\"\nversion = \"2.1.0\"\nedition = \"2024\"\n\n[dependencies]\nhashbrown = { version = \"=0.15.5\", default-features = false }\n\n\
             [dev-dependencies]\nfoldhash = \"0.1\"\n\n[[bin]]\nname = \"veredas-core\"\npath = \"src/main.rs\"\nrequired-features = [\"hashbrown/default-hasher\"]\n",
        );
        r.write("crates/veredas-core/src/main.rs", "fn main() {}\n");
        r.write(&format!("crates/veredas-core/{folder}/Cargo.toml"), "[package]\nname = \"foldhash\"\nversion = \"0.1.5\"\nedition = \"2021\"\n");
        r.write(&format!("crates/veredas-core/{folder}/src/lib.rs"), "pub const ARBITRARY0: u64 = 1;\n");
        let out = cargo().args(["generate-lockfile", "--offline"]).current_dir(r.path()).output().unwrap();
        assert!(out.status.success(), "{folder}: {}", String::from_utf8_lossy(&out.stderr));
        let c = r.commit("a patched fork in a folder core leaves out");
        let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
        assert_eq!(
            held["veredas-core"].inputs.as_ref().unwrap_err(),
            &format!(
                "its executables need `hashbrown/default-hasher`, under which cargo builds a package by path through a crate of the registry or git (foldhash 0.1.5 (crates/veredas-core/{folder}) through hashbrown 0.15.5): cargo's dep-info does not follow it there, so its build's reads would go unjudged; \
                 and cargo builds foldhash 0.1.5 (crates/veredas-core/{folder}) by path, no package its version reads by path (reached behind a crate, or by no edge of the lock from it): its sources go unread"
            ),
            "{folder}"
        );
    }
}

/// Round 37's form: a fork a component uses by path, `[patch]`ed in for foldhash, which hashbrown, a
/// build-dependency of the component's, reaches under `default-hasher`. Spelled on the dependency
/// (`features = ["default-hasher"]`), the lock walks to it behind hashbrown and refuses it; spelled
/// as the executable's `required-features = ["hashbrown/default-hasher"]`, the lock has no such
/// edge and the builder's tree reaches it the same way: refused alike, cargo compiling it a second
/// time for the build script, where its dep-info does not follow it.
#[test]
fn round_thirty_seven_a_fork_used_by_path_and_behind_a_crate_of_the_registry_is_refused_however_its_feature_is_spelled() {
    let cargo = || Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    for spelled in ["dependency", "executable"] {
        let r = Repo::new();
        r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\nexclude = [\"forks\"]\n\n[patch.crates-io]\nfoldhash = { path = \"forks/foldhash\" }\n");
        let (feature, required) = match spelled {
            "dependency" => (", features = [\"default-hasher\"]", ""),
            _ => ("", "required-features = [\"hashbrown/default-hasher\"]\n"),
        };
        r.write(
            "crates/veredas-core/Cargo.toml",
            &format!(
                "[package]\nname = \"veredas-core\"\nversion = \"2.1.0\"\nedition = \"2024\"\n\n[dependencies]\nfoldhash = {{ path = \"../../forks/foldhash\" }}\n\n\
                 [build-dependencies]\nhashbrown = {{ version = \"=0.15.5\", default-features = false{feature} }}\n\n[[bin]]\nname = \"veredas-core\"\npath = \"src/main.rs\"\n{required}"
            ),
        );
        r.write("crates/veredas-core/src/main.rs", "fn main() {}\n");
        r.write("crates/veredas-core/build.rs", "fn main() {}\n");
        r.write("forks/foldhash/Cargo.toml", "[package]\nname = \"foldhash\"\nversion = \"0.1.5\"\nedition = \"2021\"\n\n[workspace]\n");
        r.write("forks/foldhash/src/lib.rs", "pub const ARBITRARY0: u64 = 1;\n");
        let out = cargo().args(["generate-lockfile", "--offline"]).current_dir(r.path()).output().unwrap();
        assert!(out.status.success(), "{spelled}: {}", String::from_utf8_lossy(&out.stderr));
        let c = r.commit("a fork used by path and behind hashbrown");
        let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
        let why = held["veredas-core"].inputs.as_ref().unwrap_err();
        match spelled {
            "dependency" => assert!(why.contains("reaches a package by path through a crate of the registry or git (foldhash 0.1.5 through hashbrown 0.15.5)"), "{spelled}: {why}"),
            _ => assert_eq!(
                why,
                "its executables need `hashbrown/default-hasher`, under which cargo builds a package by path through a crate of the registry or git (foldhash 0.1.5 (forks/foldhash) through hashbrown 0.15.5): cargo's dep-info does not follow it there, so its build's reads would go unjudged",
                "{spelled}"
            ),
        }
    }
}

/// Round 38's forms: a refusal says every reason and names every package. Round 37's fork behind
/// hashbrown beside a crate the lock does not pin (`equivalent`, under `hashbrown/equivalent`): both
/// named. And a fork no member uses, `[patch]`ed in and reached behind hashbrown alone, unpinned and
/// behind at once: named with its folder for both.
#[test]
fn round_thirty_eight_every_reason_a_node_is_refused_is_said_an_unpinned_crate_hiding_none() {
    let cargo = || Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    for case in ["beside an unpinned crate", "unpinned itself"] {
        let r = Repo::new();
        r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\nexclude = [\"forks\"]\n\n[patch.crates-io]\nfoldhash = { path = \"forks/foldhash\" }\n");
        let (used, required) = match case {
            "beside an unpinned crate" => ("foldhash = { path = \"../../forks/foldhash\" }\n", "[\"hashbrown/default-hasher\", \"hashbrown/equivalent\"]"),
            _ => ("", "[\"hashbrown/default-hasher\"]"),
        };
        r.write(
            "crates/veredas-core/Cargo.toml",
            &format!(
                "[package]\nname = \"veredas-core\"\nversion = \"2.1.0\"\nedition = \"2024\"\n\n[dependencies]\n{used}\n\
                 [build-dependencies]\nhashbrown = {{ version = \"=0.15.5\", default-features = false }}\n\n[[bin]]\nname = \"veredas-core\"\npath = \"src/main.rs\"\nrequired-features = {required}\n"
            ),
        );
        r.write("crates/veredas-core/src/main.rs", "fn main() {}\n");
        r.write("crates/veredas-core/build.rs", "fn main() {}\n");
        r.write("forks/foldhash/Cargo.toml", "[package]\nname = \"foldhash\"\nversion = \"0.1.5\"\nedition = \"2021\"\n\n[workspace]\n");
        r.write("forks/foldhash/src/lib.rs", "pub const ARBITRARY0: u64 = 1;\n");
        let out = cargo().args(["generate-lockfile", "--offline"]).current_dir(r.path()).output().unwrap();
        assert!(out.status.success(), "{case}: {}", String::from_utf8_lossy(&out.stderr));
        let c = r.commit(case);
        let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
        let why = held["veredas-core"].inputs.as_ref().unwrap_err();
        let behind = "cargo builds a package by path through a crate of the registry or git (foldhash 0.1.5 (forks/foldhash) through hashbrown 0.15.5): cargo's dep-info does not follow it there, so its build's reads would go unjudged";
        match case {
            "beside an unpinned crate" => assert_eq!(
                why,
                &format!("its executables need `hashbrown/default-hasher`, `hashbrown/equivalent`, under which cargo builds equivalent 1.0.3 that its Cargo.lock does not pin: a dependency's feature no member turns on is resolved outside the lock; and {behind}"),
                "{case}"
            ),
            _ => assert_eq!(
                why,
                &format!(
                    "its executables need `hashbrown/default-hasher`, under which cargo builds foldhash 0.1.5 (forks/foldhash) that its Cargo.lock does not pin: a dependency's feature no member turns on is resolved outside the lock; and {behind}; \
                     and cargo builds foldhash 0.1.5 (forks/foldhash) by path, no package its version reads by path (reached behind a crate, or by no edge of the lock from it): its sources go unread"
                ),
                "{case}"
            ),
        }
    }
}

/// Round 39's form: the lock's walk refusing a component (round 37's fork, its feature on the
/// dependency) hid what the builder's tree under its executables' own dependency feature
/// (`hashbrown/equivalent`) builds unpinned: both said, the walk's reason first.
#[test]
fn round_thirty_nine_the_lock_walks_refusal_hides_none_of_the_builders_tree() {
    let cargo = || Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\nexclude = [\"forks\"]\n\n[patch.crates-io]\nfoldhash = { path = \"forks/foldhash\" }\n");
    r.write(
        "crates/veredas-core/Cargo.toml",
        "[package]\nname = \"veredas-core\"\nversion = \"2.1.0\"\nedition = \"2024\"\n\n[dependencies]\nfoldhash = { path = \"../../forks/foldhash\" }\n\n\
         [build-dependencies]\nhashbrown = { version = \"=0.15.5\", default-features = false, features = [\"default-hasher\"] }\n\n\
         [[bin]]\nname = \"veredas-core\"\npath = \"src/main.rs\"\nrequired-features = [\"hashbrown/equivalent\"]\n",
    );
    r.write("crates/veredas-core/src/main.rs", "fn main() {}\n");
    r.write("crates/veredas-core/build.rs", "fn main() {}\n");
    r.write("forks/foldhash/Cargo.toml", "[package]\nname = \"foldhash\"\nversion = \"0.1.5\"\nedition = \"2021\"\n\n[workspace]\n");
    r.write("forks/foldhash/src/lib.rs", "pub const ARBITRARY0: u64 = 1;\n");
    let out = cargo().args(["generate-lockfile", "--offline"]).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let c = r.commit("the walk refuses, the tree builds more");
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    let why = held["veredas-core"].inputs.as_ref().unwrap_err();
    assert_eq!(
        why,
        "its Cargo.lock reaches a package by path through a crate of the registry or git (foldhash 0.1.5 through hashbrown 0.15.5): cargo's dep-info does not follow it there, so its build's reads would go unjudged; \
         and its executables need `hashbrown/equivalent`, under which cargo builds equivalent 1.0.3 that its Cargo.lock does not pin: a dependency's feature no member turns on is resolved outside the lock; \
         and cargo builds a package by path through a crate of the registry or git (foldhash 0.1.5 (forks/foldhash) through hashbrown 0.15.5): cargo's dep-info does not follow it there, so its build's reads would go unjudged"
    );
}

#[test]
fn a_commit_without_a_lock_is_read_without_one_whatever_cargo_resolves_on_the_way() {
    // The bench's executable needs a feature of a crate of crates.io (`serde/std`): reading it, cargo
    // resolves the commit (whether serde has that feature, the builder's tree of the executable,
    // the portal it links), and where the commit holds no lock, cargo writes one into the tree.
    // The member read after it, core, which uses serde too, is still read as the commit holds it:
    // with no lock to pin its crate.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-a\", \"crates/veredas-b\"]\n");
    r.write(
        "crates/veredas-a/Cargo.toml",
        "[package]\nname = \"veredas-a\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nserde = { version = \"1\", default-features = false }\n\n[[bin]]\nname = \"veredas-a\"\npath = \"src/main.rs\"\nrequired-features = [\"serde/std\"]\n",
    );
    r.write("crates/veredas-a/src/main.rs", "fn main() {}\n");
    r.write("crates/veredas-b/Cargo.toml", "[package]\nname = \"veredas-b\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nserde = \"1\"\n");
    r.write("crates/veredas-b/src/lib.rs", "\n");
    let c = r.commit("no lock");
    let mut refusals = Vec::new();
    let held = manifest::components_at(r.path(), &c, &mut refusals).unwrap();
    assert_eq!(refusals, Vec::<String>::new());
    // The bench's executable ships, cargo having said serde has `std`, and its portal was asked of
    // cargo (it links none).
    assert_eq!(held["veredas-a"].bins.iter().collect::<Vec<_>>(), ["veredas-a"]);
    assert_eq!(held["veredas-a"].portal, Ok(Vec::new()));
    let a = held["veredas-a"].inputs.as_ref().unwrap_err();
    assert!(a.starts_with("veredas-a depends on `serde` and the commit holds no Cargo.lock to pin it; and its executables need `serde/std`, under which cargo builds serde "), "{a}");
    assert!(a.contains(" that its Cargo.lock does not pin"), "{a}");
    assert_eq!(held["veredas-b"].inputs, Err("veredas-b depends on `serde` and the commit holds no Cargo.lock to pin it".to_string()));
    // The commit's own tree is left as it was.
    assert_eq!(r.git(&["status", "--porcelain", "--ignored"]), "");

    // A commit whose lock pins no serde, the bench's executable needing a feature of a member by
    // path that turns serde on (no `cargo tree` to ask whether it has it, the builder's tree of the
    // executable asked): cargo is held to the commit's lock, which it would rewrite, so the members
    // read after are read against the lock the commit holds.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-a\", \"crates/veredas-b\", \"crates/veredas-c\"]\n");
    r.write(
        "crates/veredas-a/Cargo.toml",
        "[package]\nname = \"veredas-a\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nveredas-c = { path = \"../veredas-c\" }\n\n[[bin]]\nname = \"veredas-a\"\npath = \"src/main.rs\"\nrequired-features = [\"veredas-c/x\"]\n",
    );
    r.write("crates/veredas-a/src/main.rs", "fn main() {}\n");
    r.write("crates/veredas-b/Cargo.toml", "[package]\nname = \"veredas-b\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nserde = \"1\"\n");
    r.write("crates/veredas-b/src/lib.rs", "\n");
    r.write(
        "crates/veredas-c/Cargo.toml",
        "[package]\nname = \"veredas-c\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[features]\nx = [\"dep:serde\"]\n\n[dependencies]\nserde = { version = \"1\", optional = true }\n",
    );
    r.write("crates/veredas-c/src/lib.rs", "\n");
    r.write(
        "Cargo.lock",
        "# This file is automatically @generated by Cargo.\n# It is not intended for manual editing.\nversion = 4\n\n[[package]]\nname = \"veredas-a\"\nversion = \"2.0.0\"\ndependencies = [\n \"veredas-c\",\n]\n\n[[package]]\nname = \"veredas-b\"\nversion = \"2.0.0\"\ndependencies = [\n \"serde\",\n]\n\n[[package]]\nname = \"veredas-c\"\nversion = \"2.0.0\"\n",
    );
    let c = r.commit("a lock that pins no serde");
    let mut refusals = Vec::new();
    let held = manifest::components_at(r.path(), &c, &mut refusals).unwrap();
    assert_eq!(refusals, Vec::<String>::new());
    let a = held["veredas-a"].inputs.as_ref().unwrap_err();
    // Cargo's reason after the prefix (a busy machine's "Blocking waiting for file lock" line may
    // come first).
    let locked_out = "error: cannot update the lock file Cargo.lock because --locked was passed";
    // The bench's walk reaches c, whose optional serde the lock does not pin either.
    assert!(
        a.starts_with("its Cargo.lock pins no `serde` meeting veredas-c's requirement `^1`: the lock file is not this workspace's; and cargo cannot tree veredas-a's executables with what they need offline: ")
            && a.contains(locked_out),
        "{a}"
    );
    let portal = held["veredas-a"].portal.as_ref().unwrap_err();
    assert!(portal.starts_with("cargo cannot tree veredas-a's executables offline: ") && portal.contains(locked_out), "{portal}");
    // Core read against that lock, as the commit holds it (a lock cargo rewrote would pin serde).
    assert_eq!(held["veredas-b"].inputs, Err("its Cargo.lock names `serde` and pins no such package".to_string()));
    assert_eq!(r.git(&["status", "--porcelain", "--ignored"]), "");
}

#[test]
fn a_members_dependency_its_lock_does_not_pin_at_a_version_it_allows_is_refused() {
    // A lock cargo wrote names every dependency a member states, whatever the features or the
    // platform: an optional one nothing turns on, one of another platform alone and a build one,
    // each charged. A fork kept in the tree (a workspace of its own) is named with what its build
    // resolves alone: its optional `bytes`, which nothing turns on, is in no entry, and refuses
    // nothing.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-b\"]\nexclude = [\"forks\"]\n");
    r.write("forks/garfo/Cargo.toml", "[package]\nname = \"garfo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nbytes = { version = \"1\", optional = true }\nitoa = \"1\"\n\n[workspace]\n");
    r.write("forks/garfo/src/lib.rs", "\n");
    let manifest = |deps: &str| format!("[package]\nname = \"veredas-b\"\nversion = \"2.0.0\"\nedition = \"2024\"\n{deps}");
    let stated = "\n[dependencies]\nserde = { version = \"1\", optional = true }\nbitflags = \"2\"\ngarfo = { path = \"../../forks/garfo\" }\n\n[target.'cfg(windows)'.dependencies]\nitoa = \"1\"\n\n[build-dependencies]\nryu = \"1\"\n";
    r.write("crates/veredas-b/Cargo.toml", &manifest(stated));
    r.write("crates/veredas-b/src/lib.rs", "\n");
    r.write("crates/veredas-b/build.rs", "fn main() {}\n");
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())).args(["generate-lockfile", "--offline"]).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let c = r.commit("a lock cargo wrote");
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    let named = held["veredas-b"].inputs.as_ref().unwrap();
    for name in ["bitflags", "itoa", "ryu", "serde"] {
        assert!(named.0.keys().any(|k| k.starts_with(&format!("Cargo.lock: {name} "))), "{name}: {named:?}");
    }
    assert!(named.0.contains_key("forks/garfo/") && !named.0.keys().any(|k| k.starts_with("Cargo.lock: bytes ")), "{named:?}");
    // A dependency stated after the lock was written, and one whose requirement the version the lock
    // pins does not meet: the lock is not this workspace's, and what the build reads of it would go
    // uncharged. Refused, naming it.
    for (deps, want) in [
        (format!("{stated}half = \"2\"\n"), "its Cargo.lock pins no `half` meeting veredas-b's requirement `^2`: the lock file is not this workspace's"),
        (stated.replace("ryu = \"1\"", "ryu = \"2\""), "its Cargo.lock pins no `ryu` meeting veredas-b's requirement `^2`: the lock file is not this workspace's"),
        // A crate stated twice, at two requirements (its build's at 1, its library's at 2): each is
        // judged, the lock pinning 2 alone.
        (format!("{stated}bitflags = \"1\"\n"), "its Cargo.lock pins no `bitflags` meeting veredas-b's requirement `^1`: the lock file is not this workspace's"),
    ] {
        r.write("crates/veredas-b/Cargo.toml", &manifest(&deps));
        let c = r.commit("stated after the lock");
        let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
        assert_eq!(held["veredas-b"].inputs, Err(want.to_string()), "{deps}");
    }
}

/// `cargo generate-lockfile --offline` in `r`, as cargo itself writes a workspace's lock.
fn lock_by_cargo(r: &Repo) {
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())).args(["generate-lockfile", "--offline"]).current_dir(r.path()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn the_lock_repairs_rounds_a_failing_resolve_git_and_star_a_patched_member_a_raised_minimum_and_packages_by_path() {
    let b_manifest = |deps: &str| format!("[package]\nname = \"veredas-b\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\n{deps}");
    let inputs = |r: &Repo, c: &str, name: &str| manifest::components_at(r.path(), c, &mut Vec::new()).unwrap()[name].inputs.clone();
    let not_pinned = |dep: &str, member: &str, req: &str| Err(format!("its Cargo.lock pins no `{dep}` meeting {member}'s requirement `{req}`: the lock file is not this workspace's"));

    // A lockless commit where cargo fails to resolve (a bin requiring a feature itoa does not
    // have): cargo writes the lock all the same, and it is taken away all the same. Both members are
    // read with no lock to pin itoa.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-a\", \"crates/veredas-b\"]\n");
    r.write(
        "crates/veredas-a/Cargo.toml",
        "[package]\nname = \"veredas-a\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nitoa = \"1\"\n\n[[bin]]\nname = \"veredas-a\"\npath = \"src/main.rs\"\nrequired-features = [\"itoa/std\"]\n",
    );
    r.write("crates/veredas-a/src/main.rs", "fn main() {}\n");
    r.write("crates/veredas-b/Cargo.toml", &b_manifest("itoa = \"1\"\n"));
    r.write("crates/veredas-b/src/lib.rs", "\n");
    let c = r.commit("no lock, a feature itoa lacks");
    let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
    assert_eq!(held["veredas-a"].never.get("veredas-a").map(String::as_str), Some("itoa/std"));
    for name in ["veredas-a", "veredas-b"] {
        assert_eq!(held[name].inputs, Err(format!("{name} depends on `itoa` and the commit holds no Cargo.lock to pin it")), "{name}");
    }

    // A dependency of git, stated without a version (`*`) after the lock was written: refused.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-b\"]\n");
    r.write("crates/veredas-b/Cargo.toml", &b_manifest("gitdep = { git = \"https://example.invalid/gitdep\" }\nitoa = \"1\"\n"));
    r.write("crates/veredas-b/src/lib.rs", "\n");
    r.write(
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"itoa\"\nversion = \"1.0.19\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = \"3bd1574e617a9a6c1f8f8181bd7e841e1f20e4277607ef28945765188d6284d4\"\n\n[[package]]\nname = \"veredas-b\"\nversion = \"2.0.0\"\ndependencies = [\n \"itoa\",\n]\n",
    );
    let c = r.commit("a git dependency after the lock");
    assert_eq!(inputs(&r, &c, "veredas-b"), not_pinned("gitdep", "veredas-b", "*"));

    // One crate stated twice, its library's at `1` and its build's at `1.0.10`, one entry of the
    // lock cargo wrote meeting both: read, the crate charged.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-b\"]\n");
    r.write("crates/veredas-b/Cargo.toml", &b_manifest("itoa = \"1\"\n\n[build-dependencies]\nitoa = \"1.0.10\"\n"));
    r.write("crates/veredas-b/src/lib.rs", "\n");
    r.write("crates/veredas-b/build.rs", "fn main() {}\n");
    lock_by_cargo(&r);
    let c = r.commit("one entry meeting two requirements");
    let read = inputs(&r, &c, "veredas-b").unwrap();
    assert!(read.0.keys().any(|k| k.starts_with("Cargo.lock: itoa 1.0.")), "{read:?}");

    // A member the lock puts in place of a crate (`[patch]`), not reached by path: judged as every
    // member is, its dependency stated after the lock was written refused in the component that
    // reaches it.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-b\", \"crates/itoa\"]\n\n[patch.crates-io]\nitoa = { path = \"crates/itoa\" }\n");
    r.write("crates/veredas-b/Cargo.toml", &b_manifest("itoa = \"1\"\n"));
    r.write("crates/veredas-b/src/lib.rs", "\n");
    r.write("crates/itoa/Cargo.toml", "[package]\nname = \"itoa\"\nversion = \"1.0.99\"\nedition = \"2021\"\n\n[dependencies]\nryu = \"1\"\n");
    r.write("crates/itoa/src/lib.rs", "\n");
    lock_by_cargo(&r);
    let c = r.commit("a member patched in for itoa");
    assert!(inputs(&r, &c, "veredas-b").unwrap().0.keys().any(|k| k.starts_with("Cargo.lock: ryu ")));
    r.write("crates/itoa/Cargo.toml", "[package]\nname = \"itoa\"\nversion = \"1.0.99\"\nedition = \"2021\"\n\n[dependencies]\nryu = \"1\"\nbitflags = \"2\"\n");
    let c = r.commit("the patched member states bitflags after the lock");
    assert_eq!(inputs(&r, &c, "veredas-b"), not_pinned("bitflags", "itoa", "^2"));

    // A minimum raised within one major after the lock was written (the lock pins 1.0.17, the
    // member now asks 1.0.18): refused.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-b\"]\n");
    r.write("crates/veredas-b/Cargo.toml", &b_manifest("itoa = \"=1.0.17\"\n"));
    r.write("crates/veredas-b/src/lib.rs", "\n");
    lock_by_cargo(&r);
    r.commit("itoa 1.0.17 locked");
    r.write("crates/veredas-b/Cargo.toml", &b_manifest("itoa = \"1.0.18\"\n"));
    let c = r.commit("its minimum raised");
    assert_eq!(inputs(&r, &c, "veredas-b"), not_pinned("itoa", "veredas-b", "^1.0.18"));

    // A package by path the workspace excludes, with no workspace of its own: cargo would look for
    // its workspace above the tree, where the history holds nothing. Refused by name in what uses
    // it, the same wherever the cache lies: its own place, a folder under a workspace that would
    // take the package in, a folder inside the repository's working tree.
    let helper = |extra: &str| format!("[package]\nname = \"helper\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nbytes = {{ version = \"1\", optional = true }}\nitoa = \"1\"\n{extra}");
    let with_helper = |exclude: &str| {
        let r = Repo::new();
        r.write("Cargo.toml", &format!("[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-b\"]\n{exclude}"));
        r.write("crates/veredas-b/Cargo.toml", &b_manifest("helper = { path = \"../../libs/helper\" }\n"));
        r.write("crates/veredas-b/src/lib.rs", "\n");
        r.write("libs/helper/Cargo.toml", &helper(""));
        r.write("libs/helper/src/lib.rs", "\n");
        lock_by_cargo(&r);
        r
    };
    let r = with_helper("exclude = [\"libs\"]\n");
    let c = r.commit("an excluded helper with no workspace of its own");
    let outside = Err("libs/helper is in no workspace of the tree (the workspaces above it pass it over and it states none of its own): cargo would look for one above the tree, which the history does not hold".to_string());
    assert_eq!(inputs(&r, &c, "veredas-b"), outside);
    let outer = tempfile::tempdir().unwrap();
    std::fs::write(outer.path().join("Cargo.toml"), "[workspace]\nmembers = [\"**/libs/helper\"]\n").unwrap();
    let in_repo = r.path().join("cache");
    for parent in [outer.path().join("cache"), in_repo.clone()] {
        std::fs::create_dir_all(&parent).unwrap();
        let mut refusals = Vec::new();
        let held = manifest::components_at_in(r.path(), &c, &parent, &mut refusals).unwrap();
        assert_eq!(refusals, Vec::<String>::new(), "{}", parent.display());
        assert_eq!(held["veredas-b"].inputs, outside, "{}", parent.display());
    }
    std::fs::remove_dir_all(&in_repo).unwrap();

    // Not excluded, the same folder is a member cargo adds by itself: read as one, its entry in the
    // lock cargo wrote naming its optional `bytes` too, and a dependency it states after the lock
    // refused.
    let r = with_helper("");
    let c = r.commit("a helper cargo makes a member");
    let read = inputs(&r, &c, "veredas-b").unwrap();
    assert!(["itoa", "bytes"].iter().all(|n| read.0.keys().any(|k| k.starts_with(&format!("Cargo.lock: {n} ")))), "{read:?}");
    r.write("libs/helper/Cargo.toml", &helper("bitflags = \"2\"\n"));
    let c = r.commit("the helper states bitflags after the lock");
    assert_eq!(inputs(&r, &c, "veredas-b"), not_pinned("bitflags", "helper", "^2"));
}

#[test]
fn round_forty_five_what_lies_above_the_cache_steers_no_reading() {
    // A commit cargo 1.100 reads (edition 2024, resolver 3), its lock written by cargo.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-b\"]\n");
    r.write("crates/veredas-b/Cargo.toml", "[package]\nname = \"veredas-b\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nitoa = \"1\"\n");
    r.write("crates/veredas-b/src/lib.rs", "\n");
    lock_by_cargo(&r);
    let c = r.commit("a member using itoa");
    let read_under = |parent: &Path| {
        std::fs::create_dir_all(parent).unwrap();
        let mut refusals = Vec::new();
        let held = manifest::components_at_in(r.path(), &c, parent, &mut refusals).unwrap();
        (held, refusals)
    };
    // A toolchain file naming a toolchain this machine does not hold, above the cache and in a folder
    // of the repository's working tree that holds it: the reading runs the suite's toolchain (as
    // rustup picks it where the repository lies) all the same.
    let above = tempfile::tempdir().unwrap();
    std::fs::write(above.path().join("rust-toolchain.toml"), "[toolchain]\nchannel = \"no-such-toolchain\"\n").unwrap();
    let in_repo = r.path().join("cache-folder");
    std::fs::create_dir_all(&in_repo).unwrap();
    std::fs::write(in_repo.join("rust-toolchain.toml"), "[toolchain]\nchannel = \"no-such-toolchain\"\n").unwrap();
    for parent in [above.path().join("cache"), in_repo.join("cache")] {
        let (held, refusals) = read_under(&parent);
        assert_eq!(refusals, Vec::<String>::new(), "{}", parent.display());
        assert!(held["veredas-b"].inputs.as_ref().unwrap().0.keys().any(|k| k.starts_with("Cargo.lock: itoa ")), "{}", parent.display());
    }
    std::fs::remove_dir_all(&in_repo).unwrap();
    // A cargo configuration above the cache that puts other sources in place of where crates come
    // from, or of a crate the lock names: refused by its file, before cargo reads the commit.
    for (config, finding) in [
        ("[source.crates-io]\nreplace-with = \"elsewhere\"\n\n[source.elsewhere]\ndirectory = \"/nonexistent\"\n", "`[source]` puts other sources in place of where crates come from"),
        // crates.io given a place of its own, with no `replace-with`, by each key that states one:
        // cargo reads crates from there.
        ("[source.crates-io]\ndirectory = \"/nonexistent\"\n", "`[source]` puts other sources in place of where crates come from"),
        ("[source.crates-io]\nregistry = \"sparse+https://example.invalid/index/\"\n", "`[source]` puts other sources in place of where crates come from"),
        ("[source.crates-io]\nlocal-registry = \"/nonexistent\"\n", "`[source]` puts other sources in place of where crates come from"),
        ("[source.crates-io]\ngit = \"https://example.invalid/crates.git\"\n", "`[source]` puts other sources in place of where crates come from"),
        ("[patch.crates-io]\nitoa = { path = \"/nonexistent\" }\n", "`[patch]` puts other sources in place of crates the lock names"),
    ] {
        let above = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(above.path().join(".cargo")).unwrap();
        std::fs::write(above.path().join(".cargo/config.toml"), config).unwrap();
        let (held, refusals) = read_under(&above.path().join("cache"));
        assert!(held.is_empty());
        let file = above.path().canonicalize().unwrap().join(".cargo/config.toml");
        assert_eq!(refusals, [format!("commit {c} cannot be read here: cargo's configuration where it is read changes what cargo reads of it:\n{}: {finding}", file.display())]);
    }

    // A package by path the workspace excludes, which inherits a key from the workspace it has
    // none of (the root defines it), and one naming its workspace beyond the tree: each refused by
    // name in what uses it, decided from the manifests before cargo looks.
    let helper = |extra: &str, dep: &str| format!("[package]\nname = \"helper\"\nversion = \"0.1.0\"\nedition = \"2021\"\n{extra}\n[dependencies]\n{dep}");
    for (manifest_text, want) in [
        (
            helper("", "itoa = { workspace = true }\n"),
            "libs/helper is in no workspace of the tree (the workspaces above it pass it over and it states none of its own): cargo would look for one above the tree, which the history does not hold",
        ),
        (helper("workspace = \"../../..\"\n", ""), "libs/helper names its workspace outside the commit's tree (`package.workspace = \"../../..\"`)"),
        (helper("workspace = \"../../../..\"\n", ""), "libs/helper names its workspace outside the commit's tree (`package.workspace = \"../../../..\"`)"),
    ] {
        let r = Repo::new();
        r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-b\"]\nexclude = [\"libs\"]\n\n[workspace.dependencies]\nitoa = \"1\"\n");
        r.write("crates/veredas-b/Cargo.toml", "[package]\nname = \"veredas-b\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nhelper = { path = \"../../libs/helper\" }\n");
        r.write("crates/veredas-b/src/lib.rs", "\n");
        r.write("libs/helper/Cargo.toml", &manifest_text);
        r.write("libs/helper/src/lib.rs", "\n");
        let c = r.commit("a helper the tree's workspaces do not take in");
        let held = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap();
        assert_eq!(held["veredas-b"].inputs, Err(want.to_string()), "{manifest_text}");
    }

    // A fork's own workspace that excludes a folder and names a package in it as a member all the
    // same: cargo reads the package there, and so does the reading.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-b\"]\nexclude = [\"forks\"]\n");
    r.write("crates/veredas-b/Cargo.toml", "[package]\nname = \"veredas-b\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\npeca = { path = \"../../forks/garfo/libs/peca\" }\n");
    r.write("crates/veredas-b/src/lib.rs", "\n");
    r.write("forks/garfo/Cargo.toml", "[workspace]\nresolver = \"2\"\nmembers = [\"libs/peca\"]\nexclude = [\"libs\"]\n");
    r.write("forks/garfo/libs/peca/Cargo.toml", "[package]\nname = \"peca\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nitoa = \"1\"\n");
    r.write("forks/garfo/libs/peca/src/lib.rs", "\n");
    lock_by_cargo(&r);
    let c = r.commit("a member its fork's workspace names under a folder it excludes");
    let read = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap()["veredas-b"].inputs.clone().unwrap();
    assert!(read.0.contains_key("forks/garfo/libs/peca/") && read.0.keys().any(|k| k.starts_with("Cargo.lock: itoa ")), "{read:?}");
}

#[test]
fn round_forty_six_a_configuration_names_no_compiler_and_a_members_pointer_is_followed() {
    // A commit whose reading asks cargo of a crate of crates.io and of the target (the bench's bin
    // needing `serde/std`), its lock written by cargo.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-a\"]\n");
    r.write(
        "crates/veredas-a/Cargo.toml",
        "[package]\nname = \"veredas-a\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nserde = { version = \"1\", default-features = false }\n\n[[bin]]\nname = \"veredas-a\"\npath = \"src/main.rs\"\nrequired-features = [\"serde/std\"]\n",
    );
    r.write("crates/veredas-a/src/main.rs", "fn main() {}\n");
    lock_by_cargo(&r);
    let c = r.commit("a bin needing serde/std");
    let read_under = |parent: &Path| {
        std::fs::create_dir_all(parent).unwrap();
        let mut refusals = Vec::new();
        let held = manifest::components_at_in(r.path(), &c, parent, &mut refusals).unwrap();
        (held, refusals)
    };
    let (plain, refusals) = read_under(&tempfile::tempdir().unwrap().path().join("cache"));
    assert_eq!(refusals, Vec::<String>::new());
    // A configuration above the cache naming a compiler, wrappers and flags of its own, git for
    // crates.io's index, and what a build script linking `duckdb` would link (a `links` table, as
    // this machine's development engine is linked): the reading runs the suite's own rustc with no
    // wrapper or flag on crates.io's sparse index, and runs no build script, so it reads as with
    // none.
    let above = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(above.path().join(".cargo")).unwrap();
    std::fs::write(
        above.path().join(".cargo/config.toml"),
        "[build]\nrustc = \"/nonexistent/rustc\"\nrustc-wrapper = \"/nonexistent/wrapper\"\nrustc-workspace-wrapper = \"/nonexistent/workspace-wrapper\"\nrustflags = [\"--no-such-flag\"]\n\n[registries.crates-io]\nprotocol = \"git\"\n\n[target.x86_64-unknown-linux-gnu.duckdb]\nrustc-link-lib = [\"duckdb\"]\n",
    )
    .unwrap();
    let (held, refusals) = read_under(&above.path().join("cache"));
    assert_eq!(refusals, Vec::<String>::new());
    assert_eq!(held, plain);
    assert_eq!(held["veredas-a"].bins.iter().collect::<Vec<_>>(), ["veredas-a"]);

    // A package by path whose search meets, above it, a package naming its workspace: cargo takes
    // that workspace. Read there when it lies in the tree; refused, wherever the cache lies, when
    // it lies beyond.
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-b\"]\nexclude = [\"forks\"]\n");
    r.write("crates/veredas-b/Cargo.toml", "[package]\nname = \"veredas-b\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\np = { path = \"../../forks/x/p\" }\n");
    r.write("crates/veredas-b/src/lib.rs", "\n");
    r.write("forks/big/Cargo.toml", "[workspace]\nresolver = \"2\"\nmembers = [\"../x\", \"../x/p\"]\n");
    r.write("forks/x/Cargo.toml", "[package]\nname = \"x\"\nversion = \"0.1.0\"\nedition = \"2021\"\nworkspace = \"../big\"\n");
    r.write("forks/x/src/lib.rs", "\n");
    r.write("forks/x/p/Cargo.toml", "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nitoa = \"1\"\n");
    r.write("forks/x/p/src/lib.rs", "\n");
    lock_by_cargo(&r);
    let c = r.commit("p in the workspace its parent package names");
    let read = manifest::components_at(r.path(), &c, &mut Vec::new()).unwrap()["veredas-b"].inputs.clone().unwrap();
    assert!(read.0.contains_key("forks/x/p/") && read.0.keys().any(|k| k.starts_with("Cargo.lock: itoa ")), "{read:?}");
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-b\"]\nexclude = [\"forks\"]\n");
    r.write("crates/veredas-b/Cargo.toml", "[package]\nname = \"veredas-b\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\np = { path = \"../../forks/big/a/p\" }\n");
    r.write("crates/veredas-b/src/lib.rs", "\n");
    r.write("forks/big/Cargo.toml", "[workspace]\n");
    r.write("forks/big/a/Cargo.toml", "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2021\"\nworkspace = \"../../../../..\"\n");
    r.write("forks/big/a/src/lib.rs", "\n");
    r.write("forks/big/a/p/Cargo.toml", "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    r.write("forks/big/a/p/src/lib.rs", "\n");
    let c = r.commit("p under a package naming its workspace beyond the tree");
    let beyond = Err("forks/big/a/p is read in the workspace forks/big/a names outside the commit's tree (`package.workspace = \"../../../../..\"`)".to_string());
    // Its own place, nothing there; and a cache whose folder, the one the pointer names, holds a
    // workspace that would take it in.
    let outer = tempfile::tempdir().unwrap();
    let parent = outer.path().join("cache");
    std::fs::create_dir_all(&parent).unwrap();
    std::fs::write(parent.join("Cargo.toml"), "[workspace]\nmembers = [\"*/tree/forks/big/a/p\"]\n").unwrap();
    for at in [tempfile::tempdir().unwrap().path().join("cache"), parent] {
        std::fs::create_dir_all(&at).unwrap();
        let held = manifest::components_at_in(r.path(), &c, &at, &mut Vec::new()).unwrap();
        assert_eq!(held["veredas-b"].inputs, beyond, "{}", at.display());
    }
}

#[test]
fn round_forty_seven_a_configuration_that_puts_nothing_in_place_and_a_packaged_crates_folder() {
    let r = Repo::new();
    r.write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/veredas-b\"]\nexclude = [\"vendor\"]\n");
    r.write("crates/veredas-b/Cargo.toml", "[package]\nname = \"veredas-b\"\nversion = \"2.0.0\"\nedition = \"2024\"\n\n[dependencies]\nfoo = { path = \"../../vendor/target/package/foo-0.1.0\" }\n");
    r.write("crates/veredas-b/src/lib.rs", "\n");
    // A packaged crate's folder (`target/package/<crate>`), its package no workspace of its own:
    // cargo's search for its workspace ends there, the package its own root.
    r.write("vendor/target/package/foo-0.1.0/Cargo.toml", "[package]\nname = \"foo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nitoa = \"1\"\n");
    r.write("vendor/target/package/foo-0.1.0/src/lib.rs", "\n");
    lock_by_cargo(&r);
    let c = r.commit("a packaged crate used by path");
    let read_under = |parent: &Path| {
        std::fs::create_dir_all(parent).unwrap();
        let mut refusals = Vec::new();
        let held = manifest::components_at_in(r.path(), &c, parent, &mut refusals).unwrap();
        (held, refusals)
    };
    let (plain, refusals) = read_under(&tempfile::tempdir().unwrap().path().join("cache"));
    assert_eq!(refusals, Vec::<String>::new());
    let read = plain["veredas-b"].inputs.clone().unwrap();
    assert!(read.0.contains_key("vendor/target/package/foo-0.1.0/") && read.0.keys().any(|k| k.starts_with("Cargo.lock: itoa ")), "{read:?}");
    // Configurations above the cache that put nothing in place: a source defined and replacing
    // none, an empty `paths`, a `[patch]` naming no crate, and a `config.toml` beside a `config`,
    // which cargo does not read. The reading the same as with none.
    for (files, what) in [
        (vec![("config.toml", "[source.mirror]\ndirectory = \"/x\"\n")], "a source replacing none"),
        (vec![("config.toml", "paths = []\n")], "an empty paths"),
        (vec![("config.toml", "[patch.crates-io]\n")], "a patch naming no crate"),
        (vec![("config", "\n"), ("config.toml", "[source.crates-io]\nreplace-with = \"mirror\"\n\n[source.mirror]\ndirectory = \"/x\"\n")], "a config.toml beside a config"),
    ] {
        let above = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(above.path().join(".cargo")).unwrap();
        for (name, text) in &files {
            std::fs::write(above.path().join(".cargo").join(name), text).unwrap();
        }
        let (held, refusals) = read_under(&above.path().join("cache"));
        assert_eq!(refusals, Vec::<String>::new(), "{what}");
        assert_eq!(held, plain, "{what}");
    }
}

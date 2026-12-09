//! L5 (C-005): every component's normal and build edges to other members are in the map.

mod common;

use std::path::Path;

use common::*;
use leis::Suite;

/// The nine components, the language and the tooling, wired as the plan draws them.
fn planned() -> Suite {
    planned_where_the_bench_uses(&["veredas-core", "veredas-aranha"])
}

/// The planned suite with the bench's edges as given: one edge added is one law broken.
fn planned_where_the_bench_uses(bench: &[&str]) -> Suite {
    let core = pkg("veredas-core", "2.0.0");
    let portal = with_deps("veredas-portal", &["veredas-core"]);
    let controlador = with_deps("veredas-controlador", &["veredas-core", "veredas-portal", "veredas-aranha", "orcl-std", "orcl-runtime"]);
    let maquinar = with_deps("veredas-maquinar", bench);
    let aranha = with_deps("veredas-aranha", &["veredas-core"]);
    let comissionador = with_deps("veredas-comissionador", &["veredas-core", "veredas-portal"]);
    let abaco = with_deps("veredas-abaco", &["veredas-core", "veredas-portal"]);
    let supervisao = with_deps("veredas-supervisao", &["veredas-core", "veredas-portal"]);
    let oficina = with_deps("veredas-oficina", &["veredas-core", "veredas-portal"]);
    let wms = with_deps("veredas-wms", &["veredas-core", "veredas-portal"]);
    let orcl_std = pkg("orcl-std", "2.0.0");
    let orcl_runtime = with_deps("orcl-runtime", &["orcl-std"]);
    let dirs = [
        "crates/veredas-core", "crates/veredas-portal", "crates/veredas-controlador", "crates/veredas-maquinar",
        "crates/veredas-aranha", "crates/veredas-comissionador", "crates/veredas-abaco", "crates/veredas-supervisao",
        "crates/veredas-oficina", "crates/veredas-wms", "crates/orcl-std", "crates/orcl-runtime", "tools/leis",
    ];
    let plan = "# a plan\n";
    suite(
        &ws(&dirs),
        &[
            ("crates/veredas-core", &core), ("crates/veredas-portal", &portal), ("crates/veredas-controlador", &controlador),
            ("crates/veredas-maquinar", &maquinar), ("crates/veredas-aranha", &aranha),
            ("crates/veredas-comissionador", &comissionador), ("crates/veredas-abaco", &abaco),
            ("crates/veredas-supervisao", &supervisao), ("crates/veredas-oficina", &oficina), ("crates/veredas-wms", &wms),
            ("crates/orcl-std", &orcl_std), ("crates/orcl-runtime", &orcl_runtime), ("tools/leis", LEIS),
        ],
        &[
            ("docs/core-plan.md", plan), ("docs/portal-plan.md", plan), ("docs/controlador-plan.md", plan),
            ("docs/maquinar-plan.md", plan), ("docs/aranha-plan.md", plan), ("docs/comissionador-plan.md", plan),
            ("docs/abaco-plan.md", plan), ("docs/supervisao-plan.md", plan), ("docs/oficina-plan.md", plan), ("docs/wms-plan.md", plan),
            ("docs/orcl/README.md", plan),
        ],
    )
}

#[test]
fn l5_the_planned_suite_breaks_no_law() {
    let s = planned();
    assert_eq!(s.members.len(), 13);
    assert_eq!(strings(leis::all(&s)), NONE);
}

#[test]
fn l5_is_among_the_laws_the_real_tree_is_judged_by() {
    // `real_tree` judges the repository by `leis::all`. The planned suite with portal added to the
    // bench breaks this law and no other, and `all` says so: with L5 taken out of `all`, every test
    // stayed green, the real tree's included (C-005's fourth refute of 2026-12-09).
    let s = planned_where_the_bench_uses(&["veredas-core", "veredas-aranha", "veredas-portal"]);
    assert_eq!(
        strings(leis::all(&s)),
        vec!["L5 crates/veredas-maquinar: depends on veredas-portal in [dependencies]; the map allows veredas-maquinar → veredas-core, veredas-aranha"]
    );
}

#[test]
fn l5_an_app_depending_on_another_app_is_named() {
    let supervisao = with_deps("veredas-supervisao", &["veredas-core", "veredas-portal", "veredas-comissionador"]);
    let comissionador = with_deps("veredas-comissionador", &["veredas-core"]);
    let core = pkg("veredas-core", "2.0.0");
    let portal = with_deps("veredas-portal", &["veredas-core"]);
    let s = suite(
        &ws(&["crates/veredas-core", "crates/veredas-portal", "crates/veredas-supervisao", "crates/veredas-comissionador"]),
        &[
            ("crates/veredas-core", &core), ("crates/veredas-portal", &portal),
            ("crates/veredas-supervisao", &supervisao), ("crates/veredas-comissionador", &comissionador),
        ],
        &[],
    );
    assert_eq!(
        strings(leis::direction(&s)),
        vec!["L5 crates/veredas-supervisao: depends on veredas-comissionador in [dependencies]; the map allows veredas-supervisao → veredas-core, veredas-portal"]
    );
}

#[test]
fn l5_the_bench_never_pulls_portal() {
    let maquinar = with_deps("veredas-maquinar", &["veredas-core", "veredas-portal"]);
    let core = pkg("veredas-core", "2.0.0");
    let portal = with_deps("veredas-portal", &["veredas-core"]);
    let s = suite(
        &ws(&["crates/veredas-core", "crates/veredas-portal", "crates/veredas-maquinar"]),
        &[("crates/veredas-core", &core), ("crates/veredas-portal", &portal), ("crates/veredas-maquinar", &maquinar)],
        &[],
    );
    assert_eq!(
        strings(leis::direction(&s)),
        vec!["L5 crates/veredas-maquinar: depends on veredas-portal in [dependencies]; the map allows veredas-maquinar → veredas-core, veredas-aranha"]
    );
}

#[test]
fn l5_portal_never_depends_on_an_app() {
    let portal = with_deps("veredas-portal", &["veredas-core", "veredas-supervisao"]);
    let core = pkg("veredas-core", "2.0.0");
    let supervisao = with_deps("veredas-supervisao", &["veredas-core"]);
    let s = suite(
        &ws(&["crates/veredas-core", "crates/veredas-portal", "crates/veredas-supervisao"]),
        &[("crates/veredas-core", &core), ("crates/veredas-portal", &portal), ("crates/veredas-supervisao", &supervisao)],
        &[],
    );
    assert_eq!(
        strings(leis::direction(&s)),
        vec!["L5 crates/veredas-portal: depends on veredas-supervisao in [dependencies]; the map allows veredas-portal → veredas-core"]
    );
}

#[test]
fn l5_a_component_outside_the_map_may_use_core_alone() {
    let novo_ok = with_deps("veredas-novo", &["veredas-core"]);
    let novo_bad = with_deps("veredas-outro", &["veredas-core", "veredas-portal"]);
    let core = pkg("veredas-core", "2.0.0");
    let portal = with_deps("veredas-portal", &["veredas-core"]);
    let s = suite(
        &ws(&["crates/veredas-core", "crates/veredas-portal", "crates/veredas-novo", "crates/veredas-outro"]),
        &[
            ("crates/veredas-core", &core), ("crates/veredas-portal", &portal),
            ("crates/veredas-novo", &novo_ok), ("crates/veredas-outro", &novo_bad),
        ],
        &[],
    );
    assert_eq!(
        strings(leis::direction(&s)),
        vec!["L5 crates/veredas-outro: depends on veredas-portal in [dependencies]; the map allows veredas-outro → veredas-core"]
    );
}

#[test]
fn l5_a_build_dependency_counts_and_a_dev_dependency_is_free() {
    let supervisao = "[package]\nname = \"veredas-supervisao\"\nversion = \"2.0.0\"\n\
                      [dev-dependencies]\nveredas-maquinar = { path = \"../veredas-maquinar\" }\n\
                      [build-dependencies]\nveredas-abaco = { path = \"../veredas-abaco\" }\n";
    let maquinar = pkg("veredas-maquinar", "2.0.0");
    let abaco = pkg("veredas-abaco", "2.0.0");
    let s = suite(
        &ws(&["crates/veredas-supervisao", "crates/veredas-maquinar", "crates/veredas-abaco"]),
        &[("crates/veredas-supervisao", supervisao), ("crates/veredas-maquinar", &maquinar), ("crates/veredas-abaco", &abaco)],
        &[],
    );
    assert_eq!(
        strings(leis::direction(&s)),
        vec!["L5 crates/veredas-supervisao: depends on veredas-abaco in [build-dependencies]; the map allows veredas-supervisao → veredas-core, veredas-portal"]
    );
}

#[test]
fn l5_a_tool_may_depend_on_anything() {
    let oracle = "[package]\nname = \"abaco-oracle\"\nversion = \"0.1.0\"\n\
                  [dependencies]\nveredas-abaco = { path = \"../../crates/veredas-abaco\" }\nveredas-portal = { path = \"../../crates/veredas-portal\" }\n";
    let abaco = pkg("veredas-abaco", "2.0.0");
    let portal = pkg("veredas-portal", "2.0.0");
    let s = suite(
        &ws(&["crates/veredas-abaco", "crates/veredas-portal", "tools/abaco-oracle"]),
        &[("crates/veredas-abaco", &abaco), ("crates/veredas-portal", &portal), ("tools/abaco-oracle", oracle)],
        &[],
    );
    assert_eq!(strings(leis::direction(&s)), NONE);
}

#[test]
fn l5_a_dependency_renamed_in_the_workspace_table_is_seen() {
    let workspace = "[workspace]\nmembers = [\"crates/veredas-core\", \"crates/veredas-portal\", \"crates/veredas-maquinar\"]\n\
                     [workspace.package]\nedition = \"2024\"\n\
                     [workspace.dependencies]\ngateway = { package = \"veredas-portal\", path = \"crates/veredas-portal\" }\n";
    let maquinar = "[package]\nname = \"veredas-maquinar\"\nversion = \"2.0.0\"\n\
                    [dependencies]\ngateway = { workspace = true }\n";
    let core = pkg("veredas-core", "2.0.0");
    let portal = with_deps("veredas-portal", &["veredas-core"]);
    let s = suite(
        workspace,
        &[("crates/veredas-core", &core), ("crates/veredas-portal", &portal), ("crates/veredas-maquinar", maquinar)],
        &[],
    );
    assert_eq!(
        strings(leis::direction(&s)),
        vec!["L5 crates/veredas-maquinar: depends on veredas-portal in [dependencies]; the map allows veredas-maquinar → veredas-core, veredas-aranha"]
    );
}

/// C-005's description, as `.zen/contract.md` has it, whole. `CLAUSE` below is its map as rows;
/// the walks hold `MAP` to `CLAUSE`, and
/// `l5_the_clause_s_words_are_the_ones_the_copy_was_made_from` holds these words to the contract, so
/// the description, the copy and the map move together or a test is red.
const DESCRIPTION: &str = "Every edge from a component to another member in its normal or build dependencies, however declared (a path, a `package` rename, a `workspace = true` inheritance), is in `MAP` (`tools/leis/src/lib.rs`): anything may use core; portal uses core alone; maquinar uses core and aranha (its codecs, to emulate the devices aranha scans); aranha uses core; the apps (comissionador, supervisao, abaco, oficina, wms) use portal (oficina through portal's client alone, which its own component clause holds, C-250); controlador uses portal, aranha and the `orcl-*` crates; `orcl-*` use each other. A component absent from the map may use core alone, and adding its row is a contract change. A dev-dependency is free (a bench is a fixture) and a tool may depend on anything. A crate of the repository that the workspace does not list is not judged itself, and gives a component nothing its row refuses: a member a component reaches through such crates, however many of them, by their normal or build dependencies, counts as the component's own edge (docs/questions.md Q50). They are followed by name, like every edge of this law: every crate of the repository that carries the name an entry names, one of their inherited entries read from every workspace table of the repository that has it, so the law names an edge cargo might not build and hides none that runs through the crates the repository's reader finds (what git lists; a crate inside a submodule is not read: docs/questions.md Q51). A name no crate of the repository carries is not the map's business. The tests hold this description word for word, carry their own copy of its map as rows, and walk every pair of the planned suite against the copy, so neither these words nor a row of `MAP` can move alone unnoticed.";

#[test]
fn l5_the_clause_s_words_are_the_ones_the_copy_was_made_from() {
    // The walks hold `MAP` to `CLAUSE`, a copy made by hand: nothing read the contract, so the
    // clause could change (a row narrowed, a component added) and the copy stay as it was (C-005's
    // fourth refute of 2026-12-09). Held from "anything may use core" on, the words before it could
    // still move alone: "normal or build" cut to "normal", "a component" widened to "a member", a
    // sentence added after the last (the fifth refute). So the description is held whole, and the
    // clause is found once: whoever changes a word of it meets this test, and brings `DESCRIPTION`,
    // `CLAUSE` and `MAP` to the new words together.
    let contract = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.zen/contract.md"))
        .expect("the contract reads");
    assert_eq!(contract.lines().filter(|l| l.starts_with("## C-005:")).count(), 1, "the contract has C-005 once");
    let mut clause = contract.lines().skip_while(|l| !l.starts_with("## C-005:")).skip(1).take_while(|l| !l.starts_with("## "));
    let description = clause.find(|l| l.starts_with("- **Description:**")).expect("C-005 has its description");
    assert_eq!(
        description,
        format!("- **Description:** {DESCRIPTION}"),
        "C-005's description is no longer the one CLAUSE was copied from; bring DESCRIPTION, CLAUSE and MAP to it"
    );
    // the description is that one line: the next line is the next field, so no line added under it
    // (a continuation of the list item, indented or not) says more than the words held (C-005's
    // sixth refute of 2026-12-09)
    let next = clause.next().expect("a field follows the description");
    assert!(next.starts_with("- **Verification:**"), "C-005's description runs on past its line: {next}");
    assert_eq!(clause.find(|l| l.starts_with("- **Description:**")), None, "and it has one description");
}

/// The map of the clause's description (`DESCRIPTION`), copied here as rows on purpose and not read
/// from `MAP`:
/// what each component may use besides core. `orcl-*` is the family, as the clause says it.
const CLAUSE: &[(&str, &[&str])] = &[
    ("veredas-core", &[]),
    ("veredas-portal", &[]),
    ("veredas-maquinar", &["veredas-aranha"]),
    ("veredas-aranha", &[]),
    ("veredas-controlador", &["veredas-portal", "veredas-aranha", "orcl-*"]),
    ("veredas-comissionador", &["veredas-portal"]),
    ("veredas-supervisao", &["veredas-portal"]),
    ("veredas-abaco", &["veredas-portal"]),
    ("veredas-oficina", &["veredas-portal"]),
    ("veredas-wms", &["veredas-portal"]),
    ("orcl-std", &["orcl-*"]),
    ("orcl-runtime", &["orcl-*"]),
    // a third language crate, so the family row cannot be narrowed to two names unnoticed
    ("orcl-macros", &["orcl-*"]),
];

fn clause_allows(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => pattern == name,
    }
}

#[test]
fn l5_every_row_of_the_clause_is_pinned() {
    // every (component, member) pair of the planned suite, judged against the clause's copy of the
    // map: a row that drifts in MAP, wider or narrower, fails here
    let names: Vec<&str> = CLAUSE.iter().map(|(n, _)| *n).collect();
    let mut pairs = 0;
    for (a, row) in CLAUSE {
        for b in &names {
            if b == a {
                continue;
            }
            let crates: Vec<(String, String)> = names
                .iter()
                .map(|n| (format!("crates/{n}"), if n == a { with_deps(a, &[b]) } else { pkg(n, "2.0.0") }))
                .collect();
            let refs: Vec<(&str, &str)> = crates.iter().map(|(d, t)| (d.as_str(), t.as_str())).collect();
            let dirs: Vec<&str> = crates.iter().map(|(d, _)| d.as_str()).collect();
            let s = suite(&ws(&dirs), &refs, &[]);
            let got = strings(leis::direction(&s));
            let allowed = *b == "veredas-core" || row.iter().any(|p| clause_allows(p, b));
            if allowed {
                assert_eq!(got, NONE, "{a} → {b} is in the clause");
            } else {
                let mut listed = vec!["veredas-core"];
                listed.extend(row.iter().copied());
                assert_eq!(
                    got,
                    vec![format!(
                        "L5 crates/{a}: depends on {b} in [dependencies]; the map allows {a} → {}",
                        listed.join(", ")
                    )],
                    "{a} → {b} is not in the clause"
                );
            }
            pairs += 1;
        }
    }
    assert_eq!(pairs, 156);
    // A name that extends a row's own name is not on the map: it may use core and nothing else. The
    // pairs above try only the rows' own names, so a row whose key gained a `*` in MAP (every
    // `veredas-oficina…` then using portal with no row and no contract change) passed them (C-005's
    // refute of 2026-12-09). Here each row's name is extended, family rows apart, and tried against
    // every name of the clause.
    let mut strangers = 0;
    for (a, _) in CLAUSE.iter().filter(|(n, _)| !n.starts_with("orcl-")) {
        let stranger = format!("{a}x");
        for b in &names {
            let mut crates: Vec<(String, String)> = names.iter().map(|n| (format!("crates/{n}"), pkg(n, "2.0.0"))).collect();
            crates.push((format!("crates/{stranger}"), with_deps(&stranger, &[*b])));
            let refs: Vec<(&str, &str)> = crates.iter().map(|(d, t)| (d.as_str(), t.as_str())).collect();
            let dirs: Vec<&str> = crates.iter().map(|(d, _)| d.as_str()).collect();
            let s = suite(&ws(&dirs), &refs, &[]);
            let got = strings(leis::direction(&s));
            if *b == "veredas-core" {
                assert_eq!(got, NONE, "{stranger} → {b}: a component off the map may use core");
            } else {
                assert_eq!(
                    got,
                    vec![format!("L5 crates/{stranger}: depends on {b} in [dependencies]; the map allows {stranger} → veredas-core")],
                    "{stranger} → {b}: a name that extends a row's own is not that row"
                );
            }
            strangers += 1;
        }
    }
    assert_eq!(strangers, 130);
    // And the other way round: a row's own component using a member whose name extends its own.
    // The edge is to another member, off its row; a law that took every name beginning with the
    // component's for the component itself let it through (C-005's fourth refute of 2026-12-09).
    let mut longer_names = 0;
    for (a, row) in CLAUSE.iter().filter(|(n, _)| !n.starts_with("orcl-")) {
        let longer = format!("{a}x");
        let mut crates: Vec<(String, String)> = names
            .iter()
            .map(|n| (format!("crates/{n}"), if n == a { with_deps(a, &[longer.as_str()]) } else { pkg(n, "2.0.0") }))
            .collect();
        crates.push((format!("crates/{longer}"), pkg(&longer, "2.0.0")));
        let refs: Vec<(&str, &str)> = crates.iter().map(|(d, t)| (d.as_str(), t.as_str())).collect();
        let dirs: Vec<&str> = crates.iter().map(|(d, _)| d.as_str()).collect();
        let s = suite(&ws(&dirs), &refs, &[]);
        let mut listed = vec!["veredas-core"];
        listed.extend(row.iter().copied());
        assert_eq!(
            strings(leis::direction(&s)),
            vec![format!("L5 crates/{a}: depends on {longer} in [dependencies]; the map allows {a} → {}", listed.join(", "))],
            "{a} → {longer}: a member whose name extends the component's is another member"
        );
        longer_names += 1;
    }
    assert_eq!(longer_names, 10);
}

/// What the law says of a bench whose manifest declares portal as `edge` writes it: an edge its
/// row refuses, in one form of declaration.
fn of_a_bench_with(edge: &str) -> Vec<String> {
    let maquinar = format!("[package]\nname = \"veredas-maquinar\"\nversion = \"2.0.0\"\n{edge}");
    let portal = pkg("veredas-portal", "2.0.0");
    let s = suite(
        &ws(&["crates/veredas-maquinar", "crates/veredas-portal"]),
        &[("crates/veredas-maquinar", &maquinar), ("crates/veredas-portal", &portal)],
        &[],
    );
    strings(leis::direction(&s))
}

#[test]
fn l5_an_edge_counts_however_its_table_and_its_entry_are_written() {
    // "However declared": the forms no earlier case of this file wrote, each letting a refused edge
    // through when the reading of it was taken out of the law (C-005's third refute of 2026-12-09:
    // an optional entry, a target's build table; the member's own rename and a target's tables were
    // held by L4's file alone, which the clause's command does not run).
    let normal = vec![
        "L5 crates/veredas-maquinar: depends on veredas-portal in [dependencies]; the map allows veredas-maquinar → veredas-core, veredas-aranha"
            .to_string(),
    ];
    let build = vec![
        "L5 crates/veredas-maquinar: depends on veredas-portal in [build-dependencies]; the map allows veredas-maquinar → veredas-core, veredas-aranha"
            .to_string(),
    ];
    // an entry that is a version alone, not a table: the key is the member's name, and cargo takes
    // it to the member under a `[patch]` (every case wrote a table or a dotted key, so a law that
    // skipped a plain string passed them and hid the edge in the real tree: C-005's sixth refute of
    // 2026-12-09); and the entry as a table of its own
    assert_eq!(of_a_bench_with("[dependencies]\nveredas-portal = \"2.0.0\"\n"), normal);
    assert_eq!(of_a_bench_with("[build-dependencies]\nveredas-portal = \"2.0.0\"\n"), build);
    assert_eq!(of_a_bench_with("[target.'cfg(unix)'.dependencies]\nveredas-portal = \"2.0.0\"\n"), normal);
    assert_eq!(of_a_bench_with("[dev-dependencies]\nveredas-portal = \"2.0.0\"\n"), NONE);
    assert_eq!(of_a_bench_with("[dependencies.veredas-portal]\npath = \"../veredas-portal\"\n"), normal);
    assert_eq!(of_a_bench_with("[build-dependencies.gateway]\npackage = \"veredas-portal\"\npath = \"../veredas-portal\"\n"), build);
    // an optional entry is an edge, with the feature that turns it on or with none
    assert_eq!(
        of_a_bench_with("[dependencies]\nveredas-portal = { path = \"../veredas-portal\", optional = true }\n[features]\nvia = [\"dep:veredas-portal\"]\n"),
        normal
    );
    assert_eq!(of_a_bench_with("[build-dependencies]\nveredas-portal = { path = \"../veredas-portal\", optional = true }\n"), build);
    // the member's own rename: the key is another name, the package the member's
    assert_eq!(of_a_bench_with("[dependencies]\ngateway = { package = \"veredas-portal\", path = \"../veredas-portal\" }\n"), normal);
    // and the rename with no path beside it, a version or a git source, which cargo takes to the
    // member under a `[patch]`: the package names the edge, not where the entry points (every rename
    // carried a path, so a law that read `package` beside a path alone, or took the path's folder
    // for the name, passed and hid the edge in the real tree: C-005's seventh refute of 2026-12-09)
    assert_eq!(of_a_bench_with("[dependencies]\ngateway = { package = \"veredas-portal\", version = \"2.0.0\" }\n"), normal);
    assert_eq!(of_a_bench_with("[build-dependencies]\ngateway = { package = \"veredas-portal\", version = \"2.0.0\" }\n"), build);
    assert_eq!(
        of_a_bench_with("[dependencies]\ngateway = { package = \"veredas-portal\", git = \"https://example.invalid/veredas.git\" }\n"),
        normal
    );
    // one target's tables count like the plain ones, a `cfg` or a triple, normal and build
    assert_eq!(of_a_bench_with("[target.'cfg(unix)'.dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n"), normal);
    assert_eq!(of_a_bench_with("[target.'cfg(unix)'.build-dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n"), build);
    assert_eq!(of_a_bench_with("[target.x86_64-unknown-linux-gnu.build-dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n"), build);
    // a member with two target tables: an edge counts in whichever it sits, the first by key or the
    // second, and in both (every case above wrote one table, so a law reading the first alone, or
    // the last alone, passed them and hid an edge planted in the bench's real manifest: C-005's
    // fifth refute of 2026-12-09)
    assert_eq!(
        of_a_bench_with(
            "[target.'cfg(unix)'.dev-dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n\
             [target.'cfg(windows)'.dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n"
        ),
        normal
    );
    assert_eq!(
        of_a_bench_with(
            "[target.'cfg(unix)'.dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n\
             [target.'cfg(windows)'.dev-dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n"
        ),
        normal
    );
    // three tables with an edge in each, named in the tables' order by key (a sequence that does
    // not read the same backwards: the seventh refute)
    assert_eq!(
        of_a_bench_with(
            "[target.'cfg(unix)'.dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n\
             [target.'cfg(windows)'.build-dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n\
             [target.x86_64-unknown-linux-gnu.build-dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n"
        ),
        [normal.clone(), build.clone(), build.clone()].concat()
    );
    // cargo's older spelling of the build table
    assert_eq!(of_a_bench_with("[build_dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n"), build);
    // and a dev-dependency stays free in each of its forms
    assert_eq!(of_a_bench_with("[dev-dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n"), NONE);
    assert_eq!(of_a_bench_with("[dev_dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n"), NONE);
    assert_eq!(of_a_bench_with("[target.'cfg(unix)'.dev-dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n"), NONE);
}

/// The same bench with its edge inherited: `root` is the entry of the workspace's own
/// `[workspace.dependencies]`, `edge` what the bench's manifest writes.
fn of_a_bench_inheriting(root: &str, edge: &str) -> Vec<String> {
    let workspace = format!(
        "{}[workspace.dependencies]\n{root}\n",
        ws(&["crates/veredas-core", "crates/veredas-portal", "crates/veredas-maquinar"])
    );
    let maquinar = format!("[package]\nname = \"veredas-maquinar\"\nversion = \"2.0.0\"\n{edge}");
    let core = pkg("veredas-core", "2.0.0");
    let portal = with_deps("veredas-portal", &["veredas-core"]);
    let s = suite(
        &workspace,
        &[("crates/veredas-core", &core), ("crates/veredas-portal", &portal), ("crates/veredas-maquinar", &maquinar)],
        &[],
    );
    strings(leis::direction(&s))
}

#[test]
fn l5_an_inherited_edge_counts_in_every_table_plain_or_renamed() {
    // `workspace = true`: the root's entry names the dependency, by its `package` or else by its key.
    // The one case of this file wrote it renamed and in `[dependencies]`; a plain inherited entry
    // (the common way), one in a build or a target's table, and the member's own `package` beside
    // `workspace = true` (which cargo ignores) were held by L4's file or by none (C-005's fourth
    // refute of 2026-12-09).
    let normal = vec![
        "L5 crates/veredas-maquinar: depends on veredas-portal in [dependencies]; the map allows veredas-maquinar → veredas-core, veredas-aranha"
            .to_string(),
    ];
    let build = vec![
        "L5 crates/veredas-maquinar: depends on veredas-portal in [build-dependencies]; the map allows veredas-maquinar → veredas-core, veredas-aranha"
            .to_string(),
    ];
    // the root's entry under the member's own name: a path, or a version alone
    let plain = "veredas-portal = { path = \"crates/veredas-portal\" }";
    assert_eq!(of_a_bench_inheriting(plain, "[dependencies]\nveredas-portal = { workspace = true }\n"), normal);
    assert_eq!(of_a_bench_inheriting(plain, "[dependencies]\nveredas-portal.workspace = true\n"), normal);
    assert_eq!(of_a_bench_inheriting(plain, "[dependencies]\nveredas-portal = { workspace = true, optional = true }\n"), normal);
    assert_eq!(of_a_bench_inheriting(plain, "[build-dependencies]\nveredas-portal = { workspace = true }\n"), build);
    assert_eq!(of_a_bench_inheriting(plain, "[target.'cfg(unix)'.dependencies]\nveredas-portal = { workspace = true }\n"), normal);
    assert_eq!(of_a_bench_inheriting("veredas-portal = \"2.0.0\"", "[dependencies]\nveredas-portal = { workspace = true }\n"), normal);
    // the root's entry under another key, the package the member's
    let renamed = "gateway = { package = \"veredas-portal\", path = \"crates/veredas-portal\" }";
    assert_eq!(of_a_bench_inheriting(renamed, "[build-dependencies]\ngateway = { workspace = true }\n"), build);
    assert_eq!(of_a_bench_inheriting(renamed, "[target.'cfg(unix)'.dependencies]\ngateway = { workspace = true }\n"), normal);
    assert_eq!(of_a_bench_inheriting(renamed, "[target.'cfg(unix)'.build-dependencies]\ngateway = { workspace = true }\n"), build);
    // the root's rename with no path beside it (a version; cargo takes it to the member under a
    // `[patch]`): the root's `package` names the edge all the same (the seventh refute)
    let renamed_by_version = "gateway = { package = \"veredas-portal\", version = \"2.0.0\" }";
    assert_eq!(of_a_bench_inheriting(renamed_by_version, "[dependencies]\ngateway = { workspace = true }\n"), normal);
    assert_eq!(of_a_bench_inheriting(renamed_by_version, "[build-dependencies]\ngateway.workspace = true\n"), build);
    // beside `workspace = true` the member's own `package` names nothing: the root's entry does,
    // whichever way the two disagree
    assert_eq!(of_a_bench_inheriting(renamed, "[dependencies]\ngateway = { workspace = true, package = \"veredas-core\" }\n"), normal);
    assert_eq!(
        of_a_bench_inheriting(
            "veredas-core = { path = \"crates/veredas-core\" }",
            "[dependencies]\nveredas-core = { workspace = true, package = \"veredas-portal\" }\n"
        ),
        NONE
    );
    // and an inherited dev-dependency is free like any other
    assert_eq!(of_a_bench_inheriting(renamed, "[dev-dependencies]\ngateway = { workspace = true }\n"), NONE);
    assert_eq!(of_a_bench_inheriting(plain, "[target.'cfg(unix)'.dev-dependencies]\nveredas-portal = { workspace = true }\n"), NONE);
}

#[test]
fn l5_every_refused_edge_of_a_member_is_named() {
    // not the first alone: the same member twice, in the order of its tables
    assert_eq!(
        of_a_bench_with(
            "[dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n[build-dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n"
        ),
        vec![
            "L5 crates/veredas-maquinar: depends on veredas-portal in [dependencies]; the map allows veredas-maquinar → veredas-core, veredas-aranha",
            "L5 crates/veredas-maquinar: depends on veredas-portal in [build-dependencies]; the map allows veredas-maquinar → veredas-core, veredas-aranha",
        ]
    );
}

#[test]
fn l5_a_component_depending_on_a_tool_is_named() {
    // A tool may depend on anything, so a component that used one would reach through it what its own
    // row refuses: a tool is a member, the map has no row with it, and the edge is named.
    // The tool's package is `ponte` in the folder `tools/shim`: a member is known by its package's
    // name, not its folder's (with every tool named after its folder, a law that took the members'
    // names from their folders passed, and hid this edge in the real tree: C-005's eighth refute of
    // 2026-12-09).
    let shim = "[package]\nname = \"ponte\"\nversion = \"0.1.0\"\n\
                [dependencies]\nveredas-portal = { path = \"../../crates/veredas-portal\" }\n";
    let maquinar = "[package]\nname = \"veredas-maquinar\"\nversion = \"2.0.0\"\n\
                    [dependencies]\nponte = { path = \"../../tools/shim\" }\n";
    let portal = pkg("veredas-portal", "2.0.0");
    let s = suite(
        &ws(&["crates/veredas-maquinar", "crates/veredas-portal", "tools/shim"]),
        &[("crates/veredas-maquinar", maquinar), ("crates/veredas-portal", &portal), ("tools/shim", shim)],
        &[],
    );
    assert_eq!(
        strings(leis::direction(&s)),
        vec!["L5 crates/veredas-maquinar: depends on ponte in [dependencies]; the map allows veredas-maquinar → veredas-core, veredas-aranha"]
    );
}

/// What the law says of `component` using a tool whose package is named `tool`, in `tools/shim`.
fn of_a_component_using_the_tool(component: &str, tool: &str) -> Vec<String> {
    let shim = pkg(tool, "0.1.0");
    let user = format!("[package]\nname = \"{component}\"\nversion = \"2.0.0\"\n[dependencies]\n{tool} = {{ path = \"../../tools/shim\" }}\n");
    let dir = format!("crates/{component}");
    let s = suite(&ws(&[dir.as_str(), "tools/shim"]), &[(dir.as_str(), &user), ("tools/shim", &shim)], &[]);
    strings(leis::direction(&s))
}

#[test]
fn l5_a_name_is_a_member_s_letter_for_letter() {
    // Cargo matches a dependency's name exactly, and a tool may carry a name that differs from a
    // member's in its capitals alone. It is another member, off every row: not portal to an app, not
    // a language crate to controlador, not portal itself to portal (a law that compared names
    // without their case passed every test, each name in them being lowercase: C-005's eighth refute
    // of 2026-12-09).
    assert_eq!(
        of_a_component_using_the_tool("veredas-supervisao", "Veredas-Portal"),
        vec!["L5 crates/veredas-supervisao: depends on Veredas-Portal in [dependencies]; the map allows veredas-supervisao → veredas-core, veredas-portal"]
    );
    assert_eq!(
        of_a_component_using_the_tool("veredas-controlador", "ORCL-Shim"),
        vec!["L5 crates/veredas-controlador: depends on ORCL-Shim in [dependencies]; the map allows veredas-controlador → veredas-core, veredas-portal, veredas-aranha, orcl-*"]
    );
    assert_eq!(
        of_a_component_using_the_tool("veredas-portal", "Veredas-Portal"),
        vec!["L5 crates/veredas-portal: depends on Veredas-Portal in [dependencies]; the map allows veredas-portal → veredas-core"]
    );
    assert_eq!(
        of_a_component_using_the_tool("veredas-supervisao", "Veredas-Core"),
        vec!["L5 crates/veredas-supervisao: depends on Veredas-Core in [dependencies]; the map allows veredas-supervisao → veredas-core, veredas-portal"]
    );
}

#[test]
fn l5_a_rename_names_whichever_member_it_is() {
    // every rename above is of portal; the package named is the edge whatever its name begins with
    // (the eighth refute: `package` read for `veredas-` names alone passed)
    let maquinar = "[package]\nname = \"veredas-maquinar\"\nversion = \"2.0.0\"\n\
                    [dependencies]\nlang = { package = \"orcl-std\", path = \"../orcl-std\" }\n\
                    [build-dependencies]\nmeter = { package = \"abaco-oracle\", path = \"../../tools/abaco-oracle\" }\n";
    let orcl_std = pkg("orcl-std", "2.0.0");
    let oracle = pkg("abaco-oracle", "0.1.0");
    let s = suite(
        &ws(&["crates/veredas-maquinar", "crates/orcl-std", "tools/abaco-oracle"]),
        &[("crates/veredas-maquinar", maquinar), ("crates/orcl-std", &orcl_std), ("tools/abaco-oracle", &oracle)],
        &[],
    );
    assert_eq!(
        strings(leis::direction(&s)),
        vec![
            "L5 crates/veredas-maquinar: depends on orcl-std in [dependencies]; the map allows veredas-maquinar → veredas-core, veredas-aranha",
            "L5 crates/veredas-maquinar: depends on abaco-oracle in [build-dependencies]; the map allows veredas-maquinar → veredas-core, veredas-aranha",
        ]
    );
}

#[test]
fn l5_the_map_has_the_clause_s_rows_and_no_other() {
    // The walks above try names made from the clause's own. A row of MAP under a key none of them
    // makes (a component the clause never names, a starred family of its own) was matched by no name
    // they tried, so it could give portal to a `veredas-hmi` with no clause and no contract change
    // (C-005's second refute of 2026-12-09). So the keys themselves are compared: the clause's
    // components and the one family, each once.
    let mut keys: Vec<&str> = leis::MAP.iter().map(|(k, _)| *k).collect();
    keys.sort_unstable();
    let mut want: Vec<&str> = CLAUSE.iter().map(|(n, _)| *n).filter(|n| !n.starts_with("orcl-")).collect();
    want.push("orcl-*");
    want.sort_unstable();
    assert_eq!(keys, want, "MAP's keys are the clause's components and the orcl-* family, each once");
}

#[test]
fn l5_a_name_that_extends_a_row_is_not_that_row() {
    // the map matches a name exactly unless the row says `*`: veredas-abaco2 is not abaco, and
    // veredas-portal2 is not portal (refute round 2: a prefix match survived the other tests)
    let abaco2 = with_deps("veredas-abaco2", &["veredas-core", "veredas-portal"]);
    let controlador = with_deps("veredas-controlador", &["veredas-core", "veredas-portal2"]);
    let portal2 = with_deps("veredas-portal2", &["veredas-core"]);
    let core = pkg("veredas-core", "2.0.0");
    let portal = with_deps("veredas-portal", &["veredas-core"]);
    let s = suite(
        &ws(&["crates/veredas-core", "crates/veredas-portal", "crates/veredas-portal2", "crates/veredas-abaco2", "crates/veredas-controlador"]),
        &[
            ("crates/veredas-core", &core), ("crates/veredas-portal", &portal), ("crates/veredas-portal2", &portal2),
            ("crates/veredas-abaco2", &abaco2), ("crates/veredas-controlador", &controlador),
        ],
        &[],
    );
    assert_eq!(
        strings(leis::direction(&s)),
        vec![
            "L5 crates/veredas-abaco2: depends on veredas-portal in [dependencies]; the map allows veredas-abaco2 → veredas-core",
            "L5 crates/veredas-controlador: depends on veredas-portal2 in [dependencies]; the map allows veredas-controlador → veredas-core, veredas-portal, veredas-aranha, orcl-*",
        ]
    );
}

/// The workspace of the bench's cases: core, portal, aranha, the bench and a tool `meter` listed,
/// then `extra` (a `[workspace.dependencies]`).
fn bench_workspace(extra: &str) -> String {
    let list = ws(&["crates/veredas-core", "crates/veredas-portal", "crates/veredas-aranha", "crates/veredas-maquinar", "tools/meter"]);
    format!("{list}{extra}")
}

/// The same workspace excluding `forks/x`, as this one excludes Ábaco's fork.
fn bench_workspace_excluding_x(extra: &str) -> String {
    bench_workspace(extra).replace("[workspace.package]", "exclude = [\"forks/x\"]\n[workspace.package]")
}

/// What the law says of the bench whose manifest adds `edge`, in `workspace`, with the crates the
/// workspace does not list `unlisted` (folder, manifest) found in the repository.
fn of_a_bench_reaching(workspace: &str, edge: &str, unlisted: &[(&str, &str)]) -> Vec<String> {
    let core = pkg("veredas-core", "2.0.0");
    let portal = with_deps("veredas-portal", &["veredas-core"]);
    let aranha = with_deps("veredas-aranha", &["veredas-core"]);
    let maquinar = format!("[package]\nname = \"veredas-maquinar\"\nversion = \"2.0.0\"\n{edge}");
    let meter = pkg("meter", "0.1.0");
    let mut crates: Vec<(&str, &str)> = vec![
        ("crates/veredas-core", &core), ("crates/veredas-portal", &portal), ("crates/veredas-aranha", &aranha),
        ("crates/veredas-maquinar", &maquinar), ("tools/meter", &meter),
    ];
    crates.extend_from_slice(unlisted);
    let s = suite(workspace, &crates, &[]);
    assert_eq!(s.members.len(), 5, "the unlisted crates are found and are no members");
    strings(leis::direction(&s))
}

/// The same, in the workspace that lists the five and says nothing more.
fn of_a_bench_through(edge: &str, unlisted: &[(&str, &str)]) -> Vec<String> {
    of_a_bench_reaching(&bench_workspace(""), edge, unlisted)
}

/// A crate the workspace does not list: its package's name, then its manifest's tables.
fn unlisted(name: &str, tables: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n{tables}")
}

/// The bench's violation for `member` reached through `via`, the bench's own entry in `table`.
fn through(member: &str, via: &str, table: &str) -> String {
    format!(
        "L5 crates/veredas-maquinar: depends on {member} through {via} in [{table}]; the map allows veredas-maquinar → veredas-core, veredas-aranha"
    )
}

const USES_SHIM: &str = "[dependencies]\nshim = { path = \"../../shim\" }\n";
const BUILDS_WITH_SHIM: &str = "[build-dependencies]\nshim = { path = \"../../shim\" }\n";
const PORTAL_ENTRY: &str = "veredas-portal = { path = \"../crates/veredas-portal\" }\n";
const SHIM_USES_PORTAL: &str = "[dependencies]\nveredas-portal = { path = \"../crates/veredas-portal\" }\n";

#[test]
fn l5_a_member_reached_through_an_unlisted_crate_is_the_component_s_edge() {
    // docs/questions.md Q50, ruled 2026-12-09: a crate of the repository the workspace does not list
    // (here `shim`, outside both roots, which cargo takes into the workspace by itself once a member
    // uses it by path) gives the bench nothing its row refuses. Portal reached through it is the
    // bench's own edge, named through the crate the bench names, in the table of the bench's entry.
    let shim = unlisted("shim", SHIM_USES_PORTAL);
    assert_eq!(of_a_bench_through(USES_SHIM, &[("shim", &shim)]), vec![through("veredas-portal", "shim", "dependencies")]);
    assert_eq!(
        of_a_bench_through(BUILDS_WITH_SHIM, &[("shim", &shim)]),
        vec![through("veredas-portal", "shim", "build-dependencies")]
    );
}

#[test]
fn l5_an_unlisted_crate_is_followed_by_its_normal_and_build_edges() {
    // the bench's own dev-dependency is free, whatever it reaches
    let shim = unlisted("shim", SHIM_USES_PORTAL);
    assert_eq!(of_a_bench_through("[dev-dependencies]\nshim = { path = \"../../shim\" }\n", &[("shim", &shim)]), NONE);
    // the shim's dev-dependencies are never built for the bench: not followed
    let shim_dev = unlisted("shim", "[dev-dependencies]\nveredas-portal = { path = \"../crates/veredas-portal\" }\n");
    assert_eq!(of_a_bench_through(USES_SHIM, &[("shim", &shim_dev)]), NONE);
    let shim_target_dev =
        unlisted("shim", "[target.'cfg(unix)'.dev-dependencies]\nveredas-portal = { path = \"../crates/veredas-portal\" }\n");
    assert_eq!(of_a_bench_through(USES_SHIM, &[("shim", &shim_target_dev)]), NONE);
    // its build and target tables are; the table named is the bench's entry's, not the shim's
    let shim_build = unlisted("shim", "[build-dependencies]\nveredas-portal = { path = \"../crates/veredas-portal\" }\n");
    assert_eq!(of_a_bench_through(USES_SHIM, &[("shim", &shim_build)]), vec![through("veredas-portal", "shim", "dependencies")]);
    assert_eq!(
        of_a_bench_through(BUILDS_WITH_SHIM, &[("shim", &shim)]),
        vec![through("veredas-portal", "shim", "build-dependencies")]
    );
    let shim_target = unlisted("shim", "[target.'cfg(unix)'.dependencies]\nveredas-portal = { path = \"../crates/veredas-portal\" }\n");
    assert_eq!(of_a_bench_through(USES_SHIM, &[("shim", &shim_target)]), vec![through("veredas-portal", "shim", "dependencies")]);
}

#[test]
fn l5_unlisted_crates_are_followed_however_many() {
    // two hops and three: named through the first, the crate the bench's manifest names
    let shim = unlisted("shim", "[dependencies]\nshim2 = { path = \"../shim2\" }\n");
    let shim2 = unlisted("shim2", SHIM_USES_PORTAL);
    assert_eq!(
        of_a_bench_through(USES_SHIM, &[("shim", &shim), ("shim2", &shim2)]),
        vec![through("veredas-portal", "shim", "dependencies")]
    );
    let shim2_on = unlisted("shim2", "[build-dependencies]\nshim3 = { path = \"../shim3\" }\n");
    let shim3 = unlisted("shim3", SHIM_USES_PORTAL);
    assert_eq!(
        of_a_bench_through(USES_SHIM, &[("shim", &shim), ("shim2", &shim2_on), ("shim3", &shim3)]),
        vec![through("veredas-portal", "shim", "dependencies")]
    );
    // a cycle between two unlisted crates ends: with no member reached, nothing; with portal
    // reached from both of them, named once
    let back = unlisted("shim2", "[dependencies]\nshim = { path = \"../shim\" }\n");
    assert_eq!(of_a_bench_through(USES_SHIM, &[("shim", &shim), ("shim2", &back)]), NONE);
    let shim_both = unlisted("shim", &format!("[dependencies]\nshim2 = {{ path = \"../shim2\" }}\n{PORTAL_ENTRY}"));
    let back_both = unlisted("shim2", &format!("[dependencies]\nshim = {{ path = \"../shim\" }}\n{PORTAL_ENTRY}"));
    assert_eq!(
        of_a_bench_through(USES_SHIM, &[("shim", &shim_both), ("shim2", &back_both)]),
        vec![through("veredas-portal", "shim", "dependencies")]
    );
}

#[test]
fn l5_through_an_unlisted_crate_the_component_s_own_row_judges() {
    // the members the bench's row allows, reached that way, are fine: aranha, core, and the bench
    // itself (judged by its own edges, not as an edge of its own)
    let fine = unlisted(
        "shim",
        "[dependencies]\nveredas-aranha = { path = \"../crates/veredas-aranha\" }\nveredas-core = { path = \"../crates/veredas-core\" }\n\
         veredas-maquinar = { path = \"../crates/veredas-maquinar\" }\n",
    );
    assert_eq!(of_a_bench_through(USES_SHIM, &[("shim", &fine)]), NONE);
    // one allowed and one refused: the refused one alone
    let mixed = unlisted(
        "shim",
        "[dependencies]\nveredas-aranha = { path = \"../crates/veredas-aranha\" }\nveredas-portal = { path = \"../crates/veredas-portal\" }\n",
    );
    assert_eq!(of_a_bench_through(USES_SHIM, &[("shim", &mixed)]), vec![through("veredas-portal", "shim", "dependencies")]);
    // two refused, each named, in the order of their names and not of the shim's keys (portal's key
    // `a-gateway` comes first, `meter` first by name)
    let two = unlisted(
        "shim",
        "[dependencies]\na-gateway = { package = \"veredas-portal\", path = \"../crates/veredas-portal\" }\nmeter = { path = \"../tools/meter\" }\n",
    );
    assert_eq!(
        of_a_bench_through(USES_SHIM, &[("shim", &two)]),
        vec![through("meter", "shim", "dependencies"), through("veredas-portal", "shim", "dependencies")]
    );
    // and the row is the component's, not the crate's (a crate off the map may use core alone): an
    // app reaching portal through the same crate is fine and controlador reaching aranha too, while
    // the app reaching aranha is named
    let shim = unlisted(
        "shim",
        "[dependencies]\nveredas-aranha = { path = \"../crates/veredas-aranha\" }\nveredas-portal = { path = \"../crates/veredas-portal\" }\n",
    );
    let app = "[package]\nname = \"veredas-supervisao\"\nversion = \"2.0.0\"\n[dependencies]\nshim = { path = \"../../shim\" }\n";
    let controlador = "[package]\nname = \"veredas-controlador\"\nversion = \"2.0.0\"\n[dependencies]\nshim = { path = \"../../shim\" }\n";
    let portal = pkg("veredas-portal", "2.0.0");
    let aranha = pkg("veredas-aranha", "2.0.0");
    let s = suite(
        &ws(&["crates/veredas-portal", "crates/veredas-aranha", "crates/veredas-supervisao", "crates/veredas-controlador"]),
        &[
            ("crates/veredas-portal", &portal), ("crates/veredas-aranha", &aranha), ("crates/veredas-supervisao", app),
            ("crates/veredas-controlador", controlador), ("shim", &shim),
        ],
        &[],
    );
    assert_eq!(
        strings(leis::direction(&s)),
        vec!["L5 crates/veredas-supervisao: depends on veredas-aranha through shim in [dependencies]; the map allows veredas-supervisao → veredas-core, veredas-portal"]
    );
}

#[test]
fn l5_an_excluded_crate_is_followed_like_a_stray_one() {
    // the first route of Q50: a crate the workspace excludes, as it does Ábaco's fork
    let x = unlisted("x", "[dependencies]\nveredas-portal = { path = \"../../crates/veredas-portal\" }\n");
    assert_eq!(
        of_a_bench_reaching(&bench_workspace_excluding_x(""), "[dependencies]\nx = { path = \"../../forks/x\" }\n", &[("forks/x", &x)]),
        vec![through("veredas-portal", "x", "dependencies")]
    );
}

#[test]
fn l5_a_tool_reached_through_an_unlisted_crate_is_named() {
    // a tool is on no row: reached through a crate, as when used directly
    let shim = unlisted("shim", "[dependencies]\nmeter = { path = \"../tools/meter\" }\n");
    assert_eq!(of_a_bench_through(USES_SHIM, &[("shim", &shim)]), vec![through("meter", "shim", "dependencies")]);
}

#[test]
fn l5_an_unlisted_crate_is_known_by_its_package_s_name() {
    // the crate in the folder `shim` is the package `ponte`: the bench names the package, under its
    // key or a rename, and the violation names it so
    let ponte = unlisted("ponte", SHIM_USES_PORTAL);
    let want = vec![through("veredas-portal", "ponte", "dependencies")];
    assert_eq!(of_a_bench_through("[dependencies]\nponte = { path = \"../../shim\" }\n", &[("shim", &ponte)]), want);
    assert_eq!(
        of_a_bench_through("[dependencies]\nbridge = { package = \"ponte\", path = \"../../shim\" }\n", &[("shim", &ponte)]),
        want
    );
    // a name no crate of the repository carries is outside it, whatever folder shares it
    assert_eq!(of_a_bench_through(USES_SHIM, &[("shim", &ponte)]), NONE);
}

#[test]
fn l5_an_unlisted_crate_no_component_uses_may_use_anything() {
    // Oficina's spike: a workspace of its own whose crates use core, the bench and portal, taken by
    // no component. The crate itself is not judged, and with no component reaching through it
    // nothing is named.
    let spike = "[workspace]\nmembers = [\"model\", \"shell\"]\n";
    let model = unlisted("model", "[dependencies]\nveredas-core = { path = \"../../../crates/veredas-core\" }\n");
    let shell = unlisted(
        "shell",
        "[dependencies]\nveredas-maquinar = { path = \"../../../crates/veredas-maquinar\" }\nveredas-portal = { path = \"../../../crates/veredas-portal\" }\n",
    );
    assert_eq!(of_a_bench_through("", &[("spikes/x", spike), ("spikes/x/model", &model), ("spikes/x/shell", &shell)]), NONE);
}

#[test]
fn l5_an_unlisted_crate_s_edge_counts_however_declared() {
    let named = vec![through("veredas-portal", "shim", "dependencies")];
    // a rename with a version alone, which cargo takes to the member under a `[patch]`
    let renamed = unlisted("shim", "[dependencies]\ngateway = { package = \"veredas-portal\", version = \"2.0.0\" }\n");
    assert_eq!(of_a_bench_through(USES_SHIM, &[("shim", &renamed)]), named);
    // inherited by a stray crate, which has no workspace of its own: from this workspace's table
    let this_core = "[workspace.dependencies]\ngateway = { package = \"veredas-core\", path = \"crates/veredas-core\" }\n";
    let this_portal = "[workspace.dependencies]\ngateway = { package = \"veredas-portal\", path = \"crates/veredas-portal\" }\n";
    let inheriting = unlisted("shim", "[dependencies]\ngateway.workspace = true\n");
    assert_eq!(of_a_bench_reaching(&bench_workspace(this_portal), USES_SHIM, &[("shim", &inheriting)]), named);
    assert_eq!(of_a_bench_reaching(&bench_workspace(this_core), USES_SHIM, &[("shim", &inheriting)]), NONE);
    // inherited by a crate under a workspace of its own (`forks/x`, excluded from this one, as
    // Ábaco's fork is): that workspace's table is read
    let own_root = |package: &str| {
        format!("[workspace]\nmembers = [\"base\"]\n[workspace.dependencies]\ngateway = {{ package = \"{package}\", version = \"2.0.0\" }}\n")
    };
    let root_portal = own_root("veredas-portal");
    let root_core = own_root("veredas-core");
    let base = unlisted("base", "[dependencies]\ngateway = { workspace = true }\n");
    let uses_base = "[dependencies]\nbase = { path = \"../../forks/x/base\" }\n";
    let via_base = vec![through("veredas-portal", "base", "dependencies")];
    assert_eq!(
        of_a_bench_reaching(&bench_workspace_excluding_x(""), uses_base, &[("forks/x", &root_portal), ("forks/x/base", &base)]),
        via_base
    );
    // the two tables disagree: both are read, whichever way, and portal is named (the ninth refute
    // of 2026-12-09: which workspace cargo puts the crate in is not worked out, and a nearest-root
    // rule hid an edge cargo builds; the second and fourth cases here said nothing before it)
    assert_eq!(
        of_a_bench_reaching(&bench_workspace_excluding_x(this_core), uses_base, &[("forks/x", &root_portal), ("forks/x/base", &base)]),
        via_base
    );
    assert_eq!(
        of_a_bench_reaching(&bench_workspace_excluding_x(this_portal), uses_base, &[("forks/x", &root_core), ("forks/x/base", &base)]),
        via_base
    );
    // a stray crate beside a workspace of its own elsewhere: both tables read as well
    assert_eq!(
        of_a_bench_reaching(&bench_workspace_excluding_x(this_portal), USES_SHIM, &[("forks/x", &root_core), ("shim", &inheriting)]),
        named
    );
    assert_eq!(
        of_a_bench_reaching(&bench_workspace_excluding_x(this_core), USES_SHIM, &[("forks/x", &root_portal), ("shim", &inheriting)]),
        named
    );
    // a crate that is its own workspace's root, a package and a `[workspace]` in one manifest:
    // its own table is among those read
    let root_and_package = format!(
        "{inheriting}[workspace]\n[workspace.dependencies]\ngateway = {{ package = \"veredas-portal\", version = \"2.0.0\" }}\n"
    );
    assert_eq!(of_a_bench_reaching(&bench_workspace(this_core), USES_SHIM, &[("shim", &root_and_package)]), named);
    // and two roots above a crate, neither the nearest nor the farthest alone: whichever names portal
    let base_root = format!(
        "{base}[workspace]\n[workspace.dependencies]\ngateway = {{ package = \"veredas-portal\", version = \"2.0.0\" }}\n"
    );
    assert_eq!(
        of_a_bench_reaching(&bench_workspace_excluding_x(this_core), uses_base, &[("forks/x", &root_core), ("forks/x/base", &base_root)]),
        via_base
    );
    let base_core_root = format!(
        "{base}[workspace]\n[workspace.dependencies]\ngateway = {{ package = \"veredas-core\", version = \"2.0.0\" }}\n"
    );
    assert_eq!(
        of_a_bench_reaching(&bench_workspace_excluding_x(this_core), uses_base, &[("forks/x", &root_portal), ("forks/x/base", &base_core_root)]),
        via_base
    );
}

/// `gateway` in a `[workspace.dependencies]` table, renamed to `package`.
fn gateway_table(package: &str) -> String {
    format!("[workspace.dependencies]\ngateway = {{ package = \"{package}\", version = \"2.0.0\" }}\n")
}

#[test]
fn l5_a_listed_member_inherits_from_this_workspace_alone() {
    // every table is read for a crate the workspace does not list, never for a member: cargo puts
    // a listed member in this workspace, so a nested root's table (here naming portal for the
    // `gateway` the bench inherits as core) names nothing of the bench's (the ninth refute's
    // answer; no earlier test held a member to its own table beside a nested one)
    let fork = format!("[workspace]\n{}", gateway_table("veredas-portal"));
    let inherits_gateway = "[dependencies]\ngateway.workspace = true\n";
    assert_eq!(
        of_a_bench_reaching(&bench_workspace(&gateway_table("veredas-core")), inherits_gateway, &[("forks/x", &fork)]),
        NONE
    );
    let fork_core = format!("[workspace]\n{}", gateway_table("veredas-core"));
    assert_eq!(
        of_a_bench_reaching(&bench_workspace(&gateway_table("veredas-portal")), inherits_gateway, &[("forks/x", &fork_core)]),
        vec!["L5 crates/veredas-maquinar: depends on veredas-portal in [dependencies]; the map allows veredas-maquinar → veredas-core, veredas-aranha"]
    );
}

#[test]
fn l5_a_nested_root_that_excludes_the_crate_hides_no_edge() {
    // The ninth refute's ws1: the repository's root names portal for `gateway`; `forks/x` is a root
    // of its own that excludes `base` and names core; `base` inherits `gateway`. Cargo skips a root
    // that excludes the crate and walks on up, so `base` inherits from the repository's root and
    // reaches portal. The law read the nearest root (core) and said nothing. It does not emulate
    // cargo's discovery: it reads every table, and portal is among what they name.
    let nested = format!("[workspace]\nexclude = [\"base\"]\n{}", gateway_table("veredas-core"));
    let base = unlisted("base", "[dependencies]\ngateway.workspace = true\n");
    assert_eq!(
        of_a_bench_reaching(
            &bench_workspace(&gateway_table("veredas-portal")),
            "[dependencies]\nbase = { path = \"../../forks/x/base\" }\n",
            &[("forks/x", &nested), ("forks/x/base", &base)]
        ),
        vec!["L5 crates/veredas-maquinar: depends on veredas-portal through base in [dependencies]; the map allows veredas-maquinar → veredas-core, veredas-aranha"]
    );
}

#[test]
fn l5_a_crate_pointing_to_a_root_elsewhere_hides_no_edge() {
    // The ninth refute's ws2: the repository's root excludes `shim` and `forks/x` and names core;
    // `shim` says `package.workspace = "../forks/x"`, whose table names portal. Cargo follows the
    // pointer and `shim` reaches portal. The law never reads `package.workspace`: it reads every
    // table, so portal is named whichever root cargo picks.
    let root = bench_workspace(&gateway_table("veredas-core")).replace("[workspace.package]", "exclude = [\"shim\", \"forks/x\"]\n[workspace.package]");
    let fork = format!("[workspace]\nmembers = [\"../../shim\"]\n{}", gateway_table("veredas-portal"));
    let shim = "[package]\nname = \"shim\"\nversion = \"0.1.0\"\nworkspace = \"../forks/x\"\n[dependencies]\ngateway.workspace = true\n";
    assert_eq!(
        of_a_bench_reaching(&root, USES_SHIM, &[("forks/x", &fork), ("shim", shim)]),
        vec![through("veredas-portal", "shim", "dependencies")]
    );
}

#[test]
fn l5_a_root_whose_folder_prefixes_the_crate_s_is_read_like_any() {
    // a root at `forks/x` naming core, a stray crate at `forks/xy/base` (not under it, though its
    // folder starts with the root's) inheriting `gateway`, this workspace naming portal: portal is
    // named, whatever matching of folders an implementation might try
    let fork = format!("[workspace]\n{}", gateway_table("veredas-core"));
    let base = unlisted("base", "[dependencies]\ngateway.workspace = true\n");
    assert_eq!(
        of_a_bench_reaching(
            &bench_workspace(&gateway_table("veredas-portal")),
            "[dependencies]\nbase = { path = \"../../forks/xy/base\" }\n",
            &[("forks/x", &fork), ("forks/xy/base", &base)]
        ),
        vec![through("veredas-portal", "base", "dependencies")]
    );
}

#[test]
fn l5_every_unlisted_crate_of_a_name_is_followed() {
    // The ninth refute's ws3: two unlisted crates named `shim`, `a/shim` reaching portal and used by
    // nobody, `b/shim` reaching nothing and used by the bench by path. Cargo builds `b/shim` alone,
    // and the law names portal all the same. That is the stated behaviour, not a slip: the law reads
    // names, never paths (a `[patch]` can send a versioned entry to any crate of the repository of
    // that name), so the conservative reading is that the name gives the component what any crate
    // carrying it reaches. Every one is followed, in either found order.
    let reaching = unlisted("shim", SHIM_USES_PORTAL);
    let idle = unlisted("shim", "");
    let by_path = "[dependencies]\nshim = { path = \"../../b/shim\" }\n";
    let want = vec![through("veredas-portal", "shim", "dependencies")];
    assert_eq!(of_a_bench_through(by_path, &[("a/shim", &reaching), ("b/shim", &idle)]), want);
    assert_eq!(of_a_bench_through(by_path, &[("b/shim", &idle), ("a/shim", &reaching)]), want);
}

#[test]
fn l5_every_crate_of_a_name_is_followed_past_the_first_crate() {
    // The bench uses `shim`, which uses `shim2`; two unlisted crates carry that name, one reaching
    // nothing and one portal. Every crate of a name is followed wherever the walk meets the name, in
    // either found order (C-005's tenth refute of 2026-12-09: followed in full at the first crate
    // alone, the law passed every case, each having put the shared name there).
    let shim = unlisted("shim", "[dependencies]\nshim2 = { path = \"../z/shim2\" }\n");
    let idle = unlisted("shim2", "");
    let reaching = unlisted("shim2", SHIM_USES_PORTAL);
    let want = vec![through("veredas-portal", "shim", "dependencies")];
    assert_eq!(of_a_bench_through(USES_SHIM, &[("shim", &shim), ("b/shim2", &idle), ("z/shim2", &reaching)]), want);
    assert_eq!(of_a_bench_through(USES_SHIM, &[("shim", &shim), ("z/shim2", &reaching), ("b/shim2", &idle)]), want);
}

#[test]
fn l5_an_unlisted_crate_inherits_from_every_table_in_each_of_its_tables() {
    // The ninth round's cases wrote the inherited entry in the unlisted crate's `[dependencies]`. In
    // its build table and in a target's tables the entry is read from every workspace table too: a
    // law that read those from this workspace's table alone passed, and hid an inherited edge
    // planted in the build table and in a target's table of Ábaco's fork (the tenth refute). Here
    // this workspace names nothing and a root elsewhere names portal for `gateway`.
    let fork = format!("[workspace]\n{}", gateway_table("veredas-portal"));
    let want = vec![through("veredas-portal", "shim", "dependencies")];
    for tables in [
        "[build-dependencies]\ngateway.workspace = true\n",
        "[target.'cfg(unix)'.dependencies]\ngateway.workspace = true\n",
        "[target.'cfg(unix)'.build-dependencies]\ngateway.workspace = true\n",
    ] {
        let shim = unlisted("shim", tables);
        assert_eq!(of_a_bench_through(USES_SHIM, &[("forks/x", &fork), ("shim", &shim)]), want, "{tables}");
    }
    // and its dev tables are not followed, inherited or not
    for tables in ["[dev-dependencies]\ngateway.workspace = true\n", "[target.'cfg(unix)'.dev-dependencies]\ngateway.workspace = true\n"] {
        let shim = unlisted("shim", tables);
        assert_eq!(of_a_bench_through(USES_SHIM, &[("forks/x", &fork), ("shim", &shim)]), NONE, "{tables}");
    }
}

#[test]
fn l5_the_root_s_own_package_is_followed_like_any_unlisted_crate() {
    // The repository's root manifest may carry a `[package]` beside its `[workspace]`: cargo makes
    // that package a member by itself, the workspace does not list it, and the bench may use it by
    // path. The law read the root for its `[workspace]` alone, so the bench had portal through it
    // with every law silent (C-005's eleventh refute of 2026-12-09).
    let hub = "[package]\nname = \"hub\"\nversion = \"0.1.0\"\n";
    let uses_hub = "[dependencies]\nhub = { path = \"../..\" }\n";
    let want = vec![through("veredas-portal", "hub", "dependencies")];
    let root = format!("{}{hub}[dependencies]\nveredas-portal = {{ path = \"crates/veredas-portal\" }}\n", bench_workspace(""));
    assert_eq!(of_a_bench_reaching(&root, uses_hub, &[]), want);
    // its edge inherited from the table beside it, in its build table
    let inheriting = format!("{}{hub}[build-dependencies]\ngateway.workspace = true\n", bench_workspace(&gateway_table("veredas-portal")));
    assert_eq!(of_a_bench_reaching(&inheriting, uses_hub, &[]), want);
    // its inherited entry read from every workspace table, like any unlisted crate's: this
    // workspace's names core for `gateway`, a root elsewhere names portal, and portal is named
    // (cargo would read the root's own table here; the law errs to naming, and the twelfth refute
    // found nothing holding the root's package to the rule the others follow)
    let fork = format!("[workspace]\n{}", gateway_table("veredas-portal"));
    let two_tables = format!("{}{hub}[dependencies]\ngateway.workspace = true\n", bench_workspace(&gateway_table("veredas-core")));
    assert_eq!(of_a_bench_reaching(&two_tables, uses_hub, &[("forks/x", &fork)]), want);
    // through a crate between them
    let shim = unlisted("shim", "[dependencies]\nhub = { path = \"..\" }\n");
    assert_eq!(of_a_bench_reaching(&root, USES_SHIM, &[("shim", &shim)]), vec![through("veredas-portal", "shim", "dependencies")]);
    // and it is not judged itself: with no component using it, it may use anything
    assert_eq!(of_a_bench_reaching(&root, "", &[]), NONE);
    // a root with no package of its own gives the name nothing to reach, and is no crate: the
    // root is among the crates the workspace does not list only when it carries a package
    assert_eq!(of_a_bench_reaching(&bench_workspace(""), uses_hub, &[]), NONE);
    let none: &[(&str, &str)] = &[];
    let carried = |workspace: &str| suite(workspace, none, &[]).others.iter().map(|o| (o.dir.clone(), o.name.clone())).collect::<Vec<_>>();
    assert_eq!(carried(&root), vec![(".".to_string(), "hub".to_string())]);
    assert_eq!(carried(&bench_workspace("")), vec![]);
}

#[test]
fn l5_through_an_unlisted_crate_a_row_s_family_is_allowed() {
    // A row's star holds through an unlisted crate as it does directly: controlador and a language
    // crate reach `orcl-std` through a stray `shim` and nothing is named; the bench, whose row has no
    // family, is named. (The eleventh refute: the member reached compared to the row's entries
    // letter for letter, the star unread, passed every case, none having reached a language crate
    // that way.)
    let shim = unlisted("shim", "[dependencies]\norcl-std = { path = \"../crates/orcl-std\" }\n");
    let uses = |name: &str| format!("[package]\nname = \"{name}\"\nversion = \"2.0.0\"\n{USES_SHIM}");
    let (controlador, runtime, maquinar) = (uses("veredas-controlador"), uses("orcl-runtime"), uses("veredas-maquinar"));
    let orcl_std = pkg("orcl-std", "2.0.0");
    let s = suite(
        &ws(&["crates/veredas-controlador", "crates/orcl-runtime", "crates/orcl-std", "crates/veredas-maquinar"]),
        &[
            ("crates/veredas-controlador", &controlador), ("crates/orcl-runtime", &runtime), ("crates/orcl-std", &orcl_std),
            ("crates/veredas-maquinar", &maquinar), ("shim", &shim),
        ],
        &[],
    );
    assert_eq!(s.members.len(), 4);
    assert_eq!(strings(leis::direction(&s)), vec![through("orcl-std", "shim", "dependencies")]);
}

#[test]
fn l5_a_member_reached_through_an_unlisted_crate_is_told_from_the_component_by_its_whole_name() {
    // The component itself reached through a crate is not an edge; a member whose name only extends
    // the component's, or matches it but for its capitals, is another member and is named. The
    // fourth and the eighth refute rounds held this for direct edges; on the line that judges what
    // is reached through an unlisted crate the same two slips passed (C-005's twelfth refute of
    // 2026-12-09).
    let maquinar = format!("[package]\nname = \"veredas-maquinar\"\nversion = \"2.0.0\"\n{USES_SHIM}");
    let longer = pkg("veredas-maquinarx", "2.0.0");
    let capitals = pkg("Veredas-Maquinar", "0.1.0");
    let shim = unlisted(
        "shim",
        "[dependencies]\nveredas-maquinar = { path = \"../crates/veredas-maquinar\" }\n\
         veredas-maquinarx = { path = \"../crates/veredas-maquinarx\" }\nVeredas-Maquinar = { path = \"../tools/vm\" }\n",
    );
    let s = suite(
        &ws(&["crates/veredas-maquinar", "crates/veredas-maquinarx", "tools/vm"]),
        &[("crates/veredas-maquinar", &maquinar), ("crates/veredas-maquinarx", &longer), ("tools/vm", &capitals), ("shim", &shim)],
        &[],
    );
    assert_eq!(s.members.len(), 3);
    assert_eq!(
        strings(leis::direction(&s)),
        vec![through("Veredas-Maquinar", "shim", "dependencies"), through("veredas-maquinarx", "shim", "dependencies")]
    );
}

#[test]
fn l5_the_walk_goes_on_past_a_crate_it_has_already_walked() {
    // `shim` uses `p`, `q` and `r`; `r` uses `q` again; `p` uses portal. The walk meets `q` twice
    // while `p` still waits: meeting a crate again skips that crate, it does not end the walk
    // (C-005's thirteenth refute of 2026-12-09: with the skip written as a stop, portal went
    // unnamed and every case passed, none having met a crate twice with another still to walk).
    let dep = |name: &str| format!("{name} = {{ path = \"../{name}\" }}\n");
    let shim = unlisted("shim", &format!("[dependencies]\n{}{}{}", dep("p"), dep("q"), dep("r")));
    let p_crate = unlisted("p", SHIM_USES_PORTAL);
    let q_crate = unlisted("q", "");
    let r_crate = unlisted("r", &format!("[dependencies]\n{}", dep("q")));
    let want = vec![through("veredas-portal", "shim", "dependencies")];
    assert_eq!(of_a_bench_through(USES_SHIM, &[("shim", &shim), ("p", &p_crate), ("q", &q_crate), ("r", &r_crate)]), want);
    // the same with the member behind the crate met twice last by name, so neither order of the walk hides it
    let shim = unlisted("shim", &format!("[dependencies]\n{}{}{}", dep("a"), dep("q"), dep("z")));
    let a_crate = unlisted("a", &format!("[dependencies]\n{}", dep("q")));
    let z_crate = unlisted("z", SHIM_USES_PORTAL);
    assert_eq!(of_a_bench_through(USES_SHIM, &[("shim", &shim), ("a", &a_crate), ("q", &q_crate), ("z", &z_crate)]), want);
}

#[test]
fn l5_a_listed_folder_is_a_member_s_letter_for_letter_and_whole() {
    // Which crates the workspace lists is told by the folder, whole and in its own letters. A crate
    // in a folder that differs from a listed one in its capitals, extends it, or lies beneath it is
    // not listed: it is followed like any other unlisted crate, and it does not stand in for the
    // member. (The thirteenth refute: the folder compared without its case, by prefix, or as
    // `exclude` is read, each hid a crate the bench used to reach portal, on layouts cargo accepts.)
    let bridge = unlisted("bridge", SHIM_USES_PORTAL);
    let want = |via: &str| vec![through("veredas-portal", via, "dependencies")];
    // `Tools/meter` beside the listed tool at `tools/meter`
    let uses_bridge = "[dependencies]\nbridge = { path = \"../../Tools/meter\" }\n";
    assert_eq!(of_a_bench_through(uses_bridge, &[("Tools/meter", &bridge)]), want("bridge"));
    // an excluded crate whose folder extends a listed one, and one beneath a listed one
    let excluding = |folder: &str| bench_workspace("").replace("[workspace.package]", &format!("exclude = [\"{folder}\"]\n[workspace.package]"));
    let old = unlisted("old", SHIM_USES_PORTAL);
    let uses_old = "[dependencies]\nold = { path = \"../../tools/meter-old\" }\n";
    assert_eq!(of_a_bench_reaching(&excluding("tools/meter-old"), uses_old, &[("tools/meter-old", &old)]), want("old"));
    let vendor = unlisted("vendor", SHIM_USES_PORTAL);
    let uses_vendor = "[dependencies]\nvendor = { path = \"../../tools/meter/vendor\" }\n";
    assert_eq!(of_a_bench_reaching(&excluding("tools/meter/vendor"), uses_vendor, &[("tools/meter/vendor", &vendor)]), want("vendor"));
    // and the member at `tools/meter` is read from its own manifest, not from the one in
    // `Tools/meter` that the reader hands over first: the bench using the tool `meter` is named
    let core = pkg("veredas-core", "2.0.0");
    let portal = with_deps("veredas-portal", &["veredas-core"]);
    let aranha = with_deps("veredas-aranha", &["veredas-core"]);
    let maquinar = "[package]\nname = \"veredas-maquinar\"\nversion = \"2.0.0\"\n[dependencies]\nmeter = { path = \"../../tools/meter\" }\n";
    let meter = pkg("meter", "0.1.0");
    let s = suite(
        &bench_workspace(""),
        &[
            ("Tools/meter", &bridge), ("crates/veredas-aranha", &aranha), ("crates/veredas-core", &core),
            ("crates/veredas-maquinar", maquinar), ("crates/veredas-portal", &portal), ("tools/meter", &meter),
        ],
        &[],
    );
    assert_eq!(s.members.len(), 5);
    assert_eq!(
        strings(leis::direction(&s)),
        vec!["L5 crates/veredas-maquinar: depends on meter in [dependencies]; the map allows veredas-maquinar → veredas-core, veredas-aranha"]
    );
}

#[test]
fn l5_an_unlisted_crate_named_like_a_member_is_not_that_member() {
    // unlisted crates whose names only extend a member's (`meterx`) or match it but for their
    // capitals (`Meter`) reach nothing: used by the bench directly or through `shim`, nothing is
    // named (the thirteenth refute: taken for the member, they were refused, which the description
    // does not say)
    let dep = |name: &str| format!("{name} = {{ path = \"../../x/{name}\" }}\n");
    let uses = format!("[dependencies]\n{}{}shim = {{ path = \"../../shim\" }}\n", dep("meterx"), dep("Meter"));
    let shim = unlisted("shim", &format!("[dependencies]\n{}{}", dep("meterx"), dep("Meter")));
    let (meterx, meter_capital) = (unlisted("meterx", ""), unlisted("Meter", ""));
    assert_eq!(of_a_bench_through(&uses, &[("shim", &shim), ("x/meterx", &meterx), ("x/Meter", &meter_capital)]), NONE);
}

#[test]
fn l5_only_an_exact_name_is_followed() {
    // crates whose names only look like `shim` (one longer, one in other capitals) reach portal and
    // no component names them: cargo matches a name exactly, and so does the law
    let shim = unlisted("shim", "");
    let longer = unlisted("shimx", SHIM_USES_PORTAL);
    let capital = unlisted("Shim", SHIM_USES_PORTAL);
    assert_eq!(of_a_bench_through(USES_SHIM, &[("shim", &shim), ("shimx", &longer), ("Shim", &capital)]), NONE);
}

#[test]
fn l5_an_inherited_key_no_table_has_is_read_as_the_key() {
    // cargo would refuse it; the law reads the key as the name, as it reads a listed member's
    let shim = unlisted("shim", "[dependencies]\nveredas-portal.workspace = true\n");
    assert_eq!(of_a_bench_through(USES_SHIM, &[("shim", &shim)]), vec![through("veredas-portal", "shim", "dependencies")]);
    let fork = format!("[workspace]\n{}", gateway_table("veredas-core"));
    assert_eq!(
        of_a_bench_reaching(&bench_workspace(&gateway_table("veredas-core")), USES_SHIM, &[("forks/x", &fork), ("shim", &shim)]),
        vec![through("veredas-portal", "shim", "dependencies")]
    );
}

#[test]
fn l5_tables_that_agree_give_one_edge_and_tables_that_differ_give_each() {
    let shim = unlisted("shim", "[dependencies]\ngateway.workspace = true\n");
    // two tables renaming `gateway` to portal: one edge in the crate, one violation
    let portal_fork = format!("[workspace]\n{}", gateway_table("veredas-portal"));
    let workspace = bench_workspace(&gateway_table("veredas-portal"));
    assert_eq!(
        of_a_bench_reaching(&workspace, USES_SHIM, &[("forks/x", &portal_fork), ("shim", &shim)]),
        vec![through("veredas-portal", "shim", "dependencies")]
    );
    let s = suite(&workspace, &[("forks/x", &portal_fork), ("shim", &shim)], &[]);
    let of_shim = s.others.iter().find(|o| o.name == "shim").expect("the shim is found");
    assert_eq!(of_shim.deps, vec![leis::Dep { name: "veredas-portal".to_string(), table: leis::DepTable::Normal }]);
    // two tables naming two refused members, this workspace's (portal) read before the nested one
    // (the tool `meter`): two violations, in the order of their names
    let meter_fork = "[workspace]\n[workspace.dependencies]\ngateway = { package = \"meter\", path = \"../../tools/meter\" }\n";
    assert_eq!(
        of_a_bench_reaching(&workspace, USES_SHIM, &[("forks/x", meter_fork), ("shim", &shim)]),
        vec![through("meter", "shim", "dependencies"), through("veredas-portal", "shim", "dependencies")]
    );
    // and in the crate, one edge per name, sorted, in the entry's table
    let s = suite(&workspace, &[("forks/x", meter_fork), ("shim", &shim)], &[]);
    let of_shim = s.others.iter().find(|o| o.name == "shim").expect("the shim is found");
    assert_eq!(
        of_shim.deps,
        vec![
            leis::Dep { name: "meter".to_string(), table: leis::DepTable::Normal },
            leis::Dep { name: "veredas-portal".to_string(), table: leis::DepTable::Normal },
        ]
    );
}

#[test]
fn l5_an_external_crate_of_a_member_name_shape_is_not_an_edge() {
    // of the suite's name shape or of the language's: neither is a member (the eighth refute: a
    // law that judged every `orcl-` name, listed or not, refused too much and no test said so)
    let portal = with_deps("veredas-portal", &["veredas-core", "veredas-telemetry", "orcl-telemetry"]);
    let core = pkg("veredas-core", "2.0.0");
    let s = suite(
        &ws(&["crates/veredas-core", "crates/veredas-portal"]),
        &[("crates/veredas-core", &core), ("crates/veredas-portal", &portal)],
        &[],
    );
    assert_eq!(strings(leis::direction(&s)), NONE, "a crate outside the repository is not the map's business");
}

//! L5 (C-005): every component's normal and build edges to other members are in the map.

mod common;

use common::*;
use leis::Suite;

/// The nine components, the language and the tooling, wired as the plan draws them.
fn planned() -> Suite {
    let core = pkg("veredas-core", "2.0.0");
    let portal = with_deps("veredas-portal", &["veredas-core"]);
    let controlador = with_deps("veredas-controlador", &["veredas-core", "veredas-portal", "veredas-aranha", "orcl-std", "orcl-runtime"]);
    let maquinar = with_deps("veredas-maquinar", &["veredas-core", "veredas-aranha"]);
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

/// The clause's own sentence, copied here on purpose and not read from `MAP`: what each component
/// may use besides core. `orcl-*` is the family, as the clause says it.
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
    // an optional entry is an edge, with the feature that turns it on or with none
    assert_eq!(
        of_a_bench_with("[dependencies]\nveredas-portal = { path = \"../veredas-portal\", optional = true }\n[features]\nvia = [\"dep:veredas-portal\"]\n"),
        normal
    );
    assert_eq!(of_a_bench_with("[build-dependencies]\nveredas-portal = { path = \"../veredas-portal\", optional = true }\n"), build);
    // the member's own rename: the key is another name, the package the member's
    assert_eq!(of_a_bench_with("[dependencies]\ngateway = { package = \"veredas-portal\", path = \"../veredas-portal\" }\n"), normal);
    // one target's tables count like the plain ones, a `cfg` or a triple, normal and build
    assert_eq!(of_a_bench_with("[target.'cfg(unix)'.dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n"), normal);
    assert_eq!(of_a_bench_with("[target.'cfg(unix)'.build-dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n"), build);
    assert_eq!(of_a_bench_with("[target.x86_64-unknown-linux-gnu.build-dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n"), build);
    // cargo's older spelling of the build table
    assert_eq!(of_a_bench_with("[build_dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n"), build);
    // and a dev-dependency stays free in each of its forms
    assert_eq!(of_a_bench_with("[dev-dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n"), NONE);
    assert_eq!(of_a_bench_with("[dev_dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n"), NONE);
    assert_eq!(of_a_bench_with("[target.'cfg(unix)'.dev-dependencies]\nveredas-portal = { path = \"../veredas-portal\" }\n"), NONE);
}

#[test]
fn l5_a_component_depending_on_a_tool_is_named() {
    // A tool may depend on anything, so a component that used one would reach through it what its own
    // row refuses: a tool is a member, the map has no row with it, and the edge is named.
    let shim = "[package]\nname = \"shim\"\nversion = \"0.1.0\"\n\
                [dependencies]\nveredas-portal = { path = \"../../crates/veredas-portal\" }\n";
    let maquinar = "[package]\nname = \"veredas-maquinar\"\nversion = \"2.0.0\"\n\
                    [dependencies]\nshim = { path = \"../../tools/shim\" }\n";
    let portal = pkg("veredas-portal", "2.0.0");
    let s = suite(
        &ws(&["crates/veredas-maquinar", "crates/veredas-portal", "tools/shim"]),
        &[("crates/veredas-maquinar", maquinar), ("crates/veredas-portal", &portal), ("tools/shim", shim)],
        &[],
    );
    assert_eq!(
        strings(leis::direction(&s)),
        vec!["L5 crates/veredas-maquinar: depends on shim in [dependencies]; the map allows veredas-maquinar → veredas-core, veredas-aranha"]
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

#[test]
fn l5_an_external_crate_of_a_member_name_shape_is_not_an_edge() {
    let portal = with_deps("veredas-portal", &["veredas-core", "veredas-telemetry"]);
    let core = pkg("veredas-core", "2.0.0");
    let s = suite(
        &ws(&["crates/veredas-core", "crates/veredas-portal"]),
        &[("crates/veredas-core", &core), ("crates/veredas-portal", &portal)],
        &[],
    );
    assert_eq!(strings(leis::direction(&s)), NONE, "a crate that is not a member is not the map's business");
}

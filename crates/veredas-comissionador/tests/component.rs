//! Comissionador's own rules that no suite law checks (contract: C-200, the component clause;
//! the laws in `tools/leis` judge its name, version, dependencies and plan).
//!
//! A library first, one executable on top (`docs/comissionador-plan.md`, "Rules"): cargo is asked
//! what it would build (`cargo metadata --no-deps`, which parses and builds nothing), and the
//! targets are exactly one library, one binary named `veredas-comissionador`, and tests; no build
//! script. Its members among its dependencies are core and portal at most (L5's row). And it arms
//! portal's write switch in one place, for a run whose gated writes the person confirmed
//! (`docs/questions.md` Q314 (b)): its sources, read as the compiler's tokens, name the session's
//! arming once, in the executable, and the plant's in its definitions and the run's arm and
//! disarm alone; they reach the session's store by its two readers alone, and pull in no file
//! from elsewhere.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const BINARY: &str = "veredas-comissionador";

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn metadata(dir: &Path) -> Value {
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--no-deps", "--format-version", "1", "--offline", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

fn package(meta: &Value, dir: &Path) -> Value {
    let manifest = dir.join("Cargo.toml").canonicalize().unwrap();
    meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| Path::new(p["manifest_path"].as_str().unwrap()).canonicalize().unwrap() == manifest)
        .unwrap()
        .clone()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect()
}

/// What breaks the rule: exactly one library, one binary named `binary`, everything else a test.
fn breaches(targets: &[(String, Vec<String>, Vec<String>)], binary: &str) -> Vec<String> {
    let library = |kinds: &[String]| !kinds.is_empty() && kinds.iter().all(|k| k == "lib" || k == "rlib");
    let mut out = Vec::new();
    let (mut libs, mut bins) = (0, 0);
    for (name, kinds, crate_types) in targets {
        if kinds == &["test"] {
            continue;
        }
        if library(kinds) && library(crate_types) {
            libs += 1;
            continue;
        }
        if kinds == &["bin"] && crate_types == &["bin"] && name == binary {
            bins += 1;
            continue;
        }
        out.push(format!("{name}: {kinds:?} {crate_types:?}"));
    }
    if libs != 1 {
        out.push(format!("{libs} library targets"));
    }
    if bins != 1 {
        out.push(format!("{bins} binaries named {binary}"));
    }
    out
}

fn targets(pkg: &Value) -> Vec<(String, Vec<String>, Vec<String>)> {
    pkg["targets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["name"].as_str().unwrap().to_string(), strings(&t["kind"]), strings(&t["crate_types"])))
        .collect()
}

#[test]
fn comissionador_is_one_library_and_one_executable_named_for_it() {
    let dir = crate_dir();
    let pkg = package(&metadata(&dir), &dir);
    let t = targets(&pkg);
    assert_eq!(breaches(&t, BINARY), Vec::<String>::new(), "{t:?}");
    let lib: Vec<_> = t.iter().filter(|(_, k, _)| k == &["lib"]).collect();
    assert_eq!(lib.len(), 1);
    assert_eq!(lib[0].0, "veredas_comissionador");
    assert!(!t.iter().any(|(_, k, _)| k.iter().any(|k| k == "custom-build")), "no build script: {t:?}");
    assert_eq!(pkg["version"], "2.0.0-alpha.2");
}

#[test]
fn the_rule_of_targets_refuses_what_it_should() {
    let lib = ("veredas_comissionador".to_string(), vec!["lib".to_string()], vec!["lib".to_string()]);
    let bin = (BINARY.to_string(), vec!["bin".to_string()], vec!["bin".to_string()]);
    let test = ("grammar".to_string(), vec!["test".to_string()], vec!["bin".to_string()]);
    assert_eq!(breaches(&[lib.clone(), bin.clone(), test.clone()], BINARY), Vec::<String>::new());
    assert_eq!(breaches(&[lib.clone(), test.clone()], BINARY), ["0 binaries named veredas-comissionador"]);
    let other = ("helper".to_string(), vec!["bin".to_string()], vec!["bin".to_string()]);
    assert_eq!(breaches(&[lib.clone(), bin.clone(), other], BINARY), ["helper: [\"bin\"] [\"bin\"]"]);
    let cdylib = ("veredas_comissionador".to_string(), vec!["cdylib".to_string()], vec!["cdylib".to_string()]);
    assert_eq!(
        breaches(&[cdylib, bin.clone()], BINARY),
        ["veredas_comissionador: [\"cdylib\"] [\"cdylib\"]", "0 library targets"]
    );
    let build = ("build-script-build".to_string(), vec!["custom-build".to_string()], vec!["bin".to_string()]);
    assert_eq!(breaches(&[lib, bin, build], BINARY), ["build-script-build: [\"custom-build\"] [\"bin\"]"]);
}

#[test]
fn its_members_are_core_and_portal_at_most() {
    let dir = crate_dir();
    let pkg = package(&metadata(&dir), &dir);
    let mut members: Vec<String> = pkg["dependencies"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["kind"].is_null() || d["kind"] == "build")
        .map(|d| d["name"].as_str().unwrap().to_string())
        .filter(|n| n.starts_with("veredas-") || n.starts_with("orcl-"))
        .collect();
    members.sort();
    assert!(members.iter().all(|m| m == "veredas-core" || m == "veredas-portal"), "{members:?}");
    assert!(members.contains(&"veredas-core".to_string()), "{members:?}");
}

// ---- through portal, never armed ---------------------------------------------------------------

/// The reading of one Rust file: the identifiers as the compiler reads them (a raw identifier read
/// as its name, comments gone, macro bodies and groups walked), the identifiers inside attributes
/// (`#[...]`, `#![...]`, `cfg_attr` within them), the literals' source text (a doc comment's
/// text aside: `///` is a `doc` attribute to the lexer, and a comment is not code), and every
/// `writes_armed` that is not the switch's position read, `.writes_armed()`.
#[derive(Default, Debug)]
struct Reading {
    idents: Vec<String>,
    in_attributes: Vec<String>,
    literals: Vec<String>,
    switch_set: usize,
}

fn read(text: &str) -> Reading {
    fn walk(stream: proc_macro2::TokenStream, attr: bool, doc: bool, out: &mut Reading) {
        let trees: Vec<proc_macro2::TokenTree> = stream.into_iter().collect();
        for (i, tree) in trees.iter().enumerate() {
            match tree {
                proc_macro2::TokenTree::Ident(id) => {
                    let s = id.to_string();
                    let s = s.strip_prefix("r#").map(str::to_string).unwrap_or(s);
                    // A project's OPC UA sources read as its field (`project.opc`), never called
                    // or named in a path: the configuration a run reads, not a layer it reaches.
                    let field = i > 0
                        && matches!(&trees[i - 1], proc_macro2::TokenTree::Punct(p) if p.as_char() == '.')
                        && !matches!(trees.get(i + 1), Some(proc_macro2::TokenTree::Group(g)) if g.delimiter() == proc_macro2::Delimiter::Parenthesis);
                    let s = if s == "opc" && field { ".opc".to_string() } else { s };
                    if s == "writes_armed" {
                        let after_dot = i > 0 && matches!(&trees[i - 1], proc_macro2::TokenTree::Punct(p) if p.as_char() == '.');
                        let called_bare = matches!(trees.get(i + 1), Some(proc_macro2::TokenTree::Group(g))
                            if g.delimiter() == proc_macro2::Delimiter::Parenthesis && g.stream().is_empty());
                        if !(after_dot && called_bare) {
                            out.switch_set += 1;
                        }
                    }
                    if attr {
                        out.in_attributes.push(s.clone());
                    }
                    out.idents.push(s);
                }
                proc_macro2::TokenTree::Group(g) => {
                    // `#` (and `!`) right before a bracket group: an attribute.
                    let is_attr = g.delimiter() == proc_macro2::Delimiter::Bracket
                        && i > 0
                        && match &trees[i - 1] {
                            proc_macro2::TokenTree::Punct(p) if p.as_char() == '#' => true,
                            proc_macro2::TokenTree::Punct(p) if p.as_char() == '!' => {
                                i > 1 && matches!(&trees[i - 2], proc_macro2::TokenTree::Punct(q) if q.as_char() == '#')
                            }
                            _ => false,
                        };
                    // A doc attribute's text is a comment's.
                    let is_doc = is_attr && matches!(g.stream().into_iter().next(), Some(proc_macro2::TokenTree::Ident(d)) if d == "doc");
                    walk(g.stream(), attr || is_attr, doc || is_doc, out);
                }
                proc_macro2::TokenTree::Literal(_) if doc => {}
                proc_macro2::TokenTree::Literal(l) => out.literals.push(l.to_string()),
                proc_macro2::TokenTree::Punct(_) => {}
            }
        }
    }
    let stream: proc_macro2::TokenStream = text.parse().unwrap_or_else(|e| panic!("a source that does not lex: {e:?}"));
    let mut out = Reading::default();
    walk(stream, false, false, &mut out);
    out
}

/// The names a source of comissionador never holds, each with why.
const REFUSED: &[(&str, &str)] = &[
    ("set_writes_armed", "arms portal's switch: once, in `main.rs`, the session's arming handed to the run alone"),
    ("WriteGate", "a gate of its own"),
    ("spawn", "a worker of its own: every one that writes takes a gate"),
    ("opc", "core's or portal's OPC UA layer, past the session"),
    ("telegram", "core's telegram layer, past the session"),
    ("fieldbus", "core's fieldbus masters, past the session"),
    ("net", "a socket of its own"),
    ("tail", "portal's log layer, past the session"),
    ("FileTailSource", "a log read past the session"),
    ("FamilyTailSource", "a family of logs read past the session"),
    ("SourceSet", "portal's sources started past the session"),
    ("Source", "a source started past the session"),
    ("Command", "a process of its own"),
    ("unsafe", "code past the compiler's guarantees: a socket by the system's own calls, among others"),
    ("from_v1", "Veredas 1's project read in, its own spelling of the switch with it"),
    ("include", "tokens from a file the reading does not see"),
    ("include_str", "text from a file the reading does not see"),
    ("include_bytes", "bytes from a file the reading does not see"),
];

/// What the engine takes from portal, each a path an item of which a source may name (a method of
/// an allowed type among them): the session and what it shows, the project's reader and the project
/// as read, the store's queries and the coercion and clock of portal's serving; and for a live run,
/// the project's shared instance joined (`shared::open`, the project's digest read by
/// `shared::read_project`) and reached through the client the join gives (C-207). Anything else of
/// portal (its search of logs at rest, its CSV previews, its tails, its families, a client of its
/// own making) reaches the plant past the session or the instance.
const PORTAL: &[&str] = &[
    "veredas_portal::session::Session",
    "veredas_portal::session::Live",
    "veredas_portal::session::HealthState",
    "veredas_portal::project::load_file",
    "veredas_portal::project::LogKind",
    "veredas_portal::project::Project",
    "veredas_portal::project::Store",
    "veredas_portal::shared::open",
    "veredas_portal::shared::read_project",
    "veredas_portal::shared::OpenOptions",
    "veredas_portal::shared::SharedError",
    "veredas_portal::peer::Membership",
    "veredas_portal::peer::PeerClient",
    "veredas_portal::peer::PeerError",
    "veredas_portal::peer::PeerInstance",
    "veredas_portal::peer::PeerSnapshot",
    "veredas_portal::peer::TablePage",
    "veredas_portal::SeriesType",
    "veredas_portal::store::RowsQuery",
    "veredas_portal::store::TableKind",
    "veredas_portal::store::MAX_PAGE",
    "veredas_portal::serve::store_now_ms",
    "veredas_portal::serve::coerce",
    "veredas_portal::serve::refused_code",
];

/// Every path into portal a source names, in full, a use tree's braces opened (`*` for a glob,
/// the crate's name alone when nothing follows it).
fn portal_paths(stream: proc_macro2::TokenStream, out: &mut Vec<String>) {
    use proc_macro2::TokenTree as T;
    let trees: Vec<T> = stream.into_iter().collect();
    let mut i = 0;
    while i < trees.len() {
        match &trees[i] {
            T::Ident(id) if id.to_string().trim_start_matches("r#") == "veredas_portal" => {
                i = path_from(&trees, i + 1, "veredas_portal".to_string(), out);
            }
            T::Group(g) => {
                portal_paths(g.stream(), out);
                i += 1;
            }
            _ => i += 1,
        }
    }
}

/// The path `prefix` continued by the `::` segments from `j`: kept whole, a use tree's braces
/// opened. Returns where it ends.
fn path_from(trees: &[proc_macro2::TokenTree], mut j: usize, mut path: String, out: &mut Vec<String>) -> usize {
    use proc_macro2::TokenTree as T;
    let colon = |k: usize| matches!(trees.get(k), Some(T::Punct(p)) if p.as_char() == ':');
    while colon(j) && colon(j + 1) {
        match trees.get(j + 2) {
            Some(T::Ident(seg)) => {
                path = format!("{path}::{}", seg.to_string().trim_start_matches("r#"));
                j += 3;
            }
            Some(T::Group(g)) if g.delimiter() == proc_macro2::Delimiter::Brace => {
                use_tree(g.stream(), &path, out);
                return j + 3;
            }
            Some(T::Punct(p)) if p.as_char() == '*' => {
                out.push(format!("{path}::*"));
                return j + 3;
            }
            _ => break,
        }
    }
    out.push(path);
    j
}

/// The items of a use tree's braces under `prefix`: `self` is the module itself.
fn use_tree(stream: proc_macro2::TokenStream, prefix: &str, out: &mut Vec<String>) {
    use proc_macro2::TokenTree as T;
    let trees: Vec<T> = stream.into_iter().collect();
    for item in trees.split(|t| matches!(t, T::Punct(p) if p.as_char() == ',')) {
        match item.first() {
            Some(T::Ident(id)) if id == "self" => out.push(prefix.to_string()),
            Some(T::Ident(id)) => {
                path_from(item, 1, format!("{prefix}::{}", id.to_string().trim_start_matches("r#")), out);
            }
            Some(T::Group(g)) if g.delimiter() == proc_macro2::Delimiter::Brace => use_tree(g.stream(), prefix, out),
            Some(T::Punct(p)) if p.as_char() == '*' => out.push(format!("{prefix}::*")),
            _ => {}
        }
    }
}

/// Every path into portal a source names that does not start with an item of [`PORTAL`].
fn portal_breaches(text: &str) -> Vec<String> {
    let stream: proc_macro2::TokenStream = text.parse().unwrap_or_else(|e| panic!("a source that does not lex: {e:?}"));
    let mut paths = Vec::new();
    portal_paths(stream, &mut paths);
    paths
        .into_iter()
        .filter(|p| !PORTAL.iter().any(|a| p == a || p.starts_with(&format!("{a}::"))))
        .map(|p| format!("{p}: portal past what the engine takes from it"))
        .collect()
}

/// What a source holds that the rule refuses, each as `name: why`.
fn breaches_of(text: &str) -> Vec<String> {
    let r = read(text);
    let mut out = Vec::new();
    for id in &r.idents {
        if let Some((_, why)) = REFUSED.iter().find(|(n, _)| n == id) {
            out.push(format!("{id}: {why}"));
        }
    }
    for _ in 0..r.switch_set {
        out.push("writes_armed: the switch's position set, not read".to_string());
    }
    if r.in_attributes.iter().any(|i| i == "path") {
        out.push("path: a module read from a file of an attribute's choosing".to_string());
    }
    for l in &r.literals {
        if ["writes_armed", "allow_writes", "allow_dashboard_writes"].iter().any(|k| l.contains(k)) {
            out.push(format!("{l}: a project's text that arms the switch"));
        }
    }
    out
}

fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(files_under(&p));
        } else {
            out.push(p);
        }
    }
    out.sort();
    out
}

#[test]
fn its_library_and_executable_are_built_from_its_src_folder_alone() {
    let dir = crate_dir();
    let pkg = package(&metadata(&dir), &dir);
    let src = dir.join("src").canonicalize().unwrap();
    for t in pkg["targets"].as_array().unwrap() {
        if strings(&t["kind"]) == ["test"] {
            continue;
        }
        let path = Path::new(t["src_path"].as_str().unwrap()).canonicalize().unwrap();
        assert!(path.starts_with(&src), "{} is built from {}", t["name"], path.display());
    }
    let files = files_under(&src);
    assert!(files.len() >= 6, "{files:?}");
    for f in &files {
        assert!(f.extension().is_some_and(|x| x == "rs"), "every file under src is Rust: {}", f.display());
    }
}

/// The one file the switch is armed in: the executable's, whose session hands the run its arming,
/// used by a run for a test whose gated writes the person confirmed (Q314 (b)).
const ARMING_FILE: &str = "main.rs";

/// Where the plant's arming (`Plant::set_armed`) is named, and how often: its definitions (the
/// trait's, `LivePlant`'s and `InstancePlant`'s) and the run's arm and disarm, nothing else.
const SET_ARMED: [(&str, usize); 2] = [("plant.rs", 3), ("run.rs", 2)];

/// Where the arming the executable hands the plant is named (the ident `arming`), and how often:
/// in `plant.rs` its field, its making empty, its handing in (twice) and its two reads, `can_arm`'s
/// and `set_armed`'s; in `main.rs` its making and its handing. Nothing else, so no method of the
/// plant and no line of the executable calls it but through `set_armed` (refute round 7).
const ARMING_HANDLE: [(&str, usize); 2] = [("plant.rs", 7), ("main.rs", 2)];

/// The session store's methods the engine reads with: the rows of a table, and the catalog.
const STORE_READERS: [&str; 2] = ["query_rows", "list_tables"];

/// Every reach of the session's store but by its readers: `store` as anything but portal's module
/// in a path or `.store.` followed by one of [`STORE_READERS`] (the store bound to a name, handed
/// on, destructured, or one of its other methods, which take SQL or a path, called).
fn store_breaches(text: &str, project_read_here: bool) -> Vec<String> {
    use proc_macro2::TokenTree as T;
    fn walk(stream: proc_macro2::TokenStream, project_read_here: bool, out: &mut Vec<String>) {
        let trees: Vec<T> = stream.into_iter().collect();
        let punct = |k: usize, c: char| matches!(trees.get(k), Some(T::Punct(p)) if p.as_char() == c);
        for (i, t) in trees.iter().enumerate() {
            match t {
                T::Ident(id) if id.to_string().trim_start_matches("r#") == "store" => {
                    let in_path = i >= 2 && punct(i - 1, ':') && punct(i - 2, ':');
                    // The project's store setting (`loaded`, the executable's project as read, in the
                    // file whose `loaded` the guard holds to `load_file`'s), never a session's store.
                    let setting = project_read_here && i >= 2 && punct(i - 1, '.') && matches!(trees.get(i - 2), Some(T::Ident(l)) if l.to_string() == "loaded") && !punct(i + 1, '.');
                    if setting {
                        continue;
                    }
                    let read = i >= 1 && punct(i - 1, '.') && punct(i + 1, '.') && matches!(trees.get(i + 2), Some(T::Ident(m)) if STORE_READERS.contains(&m.to_string().as_str()));
                    if !in_path && !read {
                        let next = match trees.get(i + 2) {
                            Some(T::Ident(m)) if punct(i + 1, '.') => format!(".{m}"),
                            _ => String::new(),
                        };
                        out.push(format!("store{next}: the session's store reached past its readers ({})", STORE_READERS.join(", ")));
                    }
                }
                T::Group(g) => walk(g.stream(), project_read_here, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(text.parse().unwrap_or_else(|e| panic!("a source that does not lex: {e:?}")), project_read_here, &mut out);
    out
}

/// The calls a run makes of its project's shared instance (C-207): the catalog, a table's page,
/// the session's snapshot and the instance's state, a write, a send, the run's hold, and how long
/// the join's client waits for an answer.
const CLIENT_CALLS: [&str; 8] = ["tables", "table_page", "snapshot", "instance", "tag_write", "send", "arm", "with_timeout"];

/// Portal's client's calls a run never makes, under whatever name a client is held (C-200's round
/// 12): a tag read on demand (past the store), a log's lines and its stream, the event stream,
/// another membership, SQL, a series' window and a table's chart, the series' listing with their
/// last values, and the client's address. Refused as calls (`.name(`), so a field of the same
/// name (a tag's `series`) is not.
const CLIENT_REFUSED: [&str; 10] = ["tag_read", "log_lines", "log_stream", "event_stream", "join_as", "sql", "series_window", "table_chart", "series", "peer_addr"];

/// Every reach of the instance past the run's calls: the client (`client`) anything but a field's
/// name, the join's client taken into the plant's field (`client: joined.client`, its wait set with
/// `with_timeout` there alone), or `.client.` followed by one of [`CLIENT_CALLS`] (the client bound
/// to a name, handed on, cloned, or asked for anything else); any call of [`CLIENT_REFUSED`] on
/// any receiver, so a client held under another name asks nothing past the run's calls; and
/// `PeerClient` named anywhere but in an import, unrenamed, and as the type of the field `client`
/// (a client made of an address however written, `PeerClient::new`, `<PeerClient>::new` or a
/// rename, or a client held in another field or binding).
fn client_breaches(text: &str) -> Vec<String> {
    use proc_macro2::TokenTree as T;
    fn walk(stream: proc_macro2::TokenStream, out: &mut Vec<String>) {
        let trees: Vec<T> = stream.into_iter().collect();
        let punct = |k: usize, c: char| matches!(trees.get(k), Some(T::Punct(p)) if p.as_char() == c);
        let ident = |k: usize| match trees.get(k) {
            Some(T::Ident(id)) => Some(id.to_string().trim_start_matches("r#").to_string()),
            _ => None,
        };
        let called = |k: usize| matches!(trees.get(k), Some(T::Group(g)) if g.delimiter() == proc_macro2::Delimiter::Parenthesis);
        // `client: joined.client` before index `k` (the `.` at `k - 1`): the plant's field taking the
        // join's client.
        let taken = |k: usize| k >= 4 && ident(k - 2).as_deref() == Some("joined") && punct(k - 3, ':') && !punct(k - 4, ':') && ident(k - 4).as_deref() == Some("client");
        for (i, t) in trees.iter().enumerate() {
            match t {
                T::Ident(id) if CLIENT_REFUSED.contains(&id.to_string().trim_start_matches("r#")) && i >= 1 && punct(i - 1, '.') && called(i + 1) => {
                    out.push(format!("{}: the instance asked past the run's calls", id.to_string().trim_start_matches("r#")));
                }
                T::Ident(id) if id.to_string().trim_start_matches("r#") == "PeerClient" => {
                    let next_ends = matches!(trees.get(i + 1), None | Some(T::Punct(_))) && (trees.get(i + 1).is_none() || punct(i + 1, ',') || punct(i + 1, ';'));
                    let imported = next_ends && (i == 0 || punct(i - 1, ',') || (i >= 2 && punct(i - 1, ':') && punct(i - 2, ':')));
                    let field = next_ends && i >= 2 && punct(i - 1, ':') && !punct(i - 2, ':') && ident(i - 2).as_deref() == Some("client");
                    if !(imported || field) {
                        out.push("PeerClient: a client to a portal past the join's, in the plant's field `client`".to_string());
                    }
                }
                T::Ident(id) if id.to_string().trim_start_matches("r#") == "client" => {
                    let dot = i >= 1 && punct(i - 1, '.');
                    let method = if dot && punct(i + 1, '.') { ident(i + 2) } else { None };
                    let call = method.as_deref().is_some_and(|m| CLIENT_CALLS.contains(&m) && (m != "with_timeout" || taken(i)));
                    let name = !dot && punct(i + 1, ':') && !punct(i + 2, ':');
                    let moved = dot && taken(i) && punct(i + 1, ',');
                    if !(call || name || moved) {
                        let next = match ident(i + 2) {
                            Some(m) if punct(i + 1, '.') => format!(".{m}"),
                            _ => String::new(),
                        };
                        out.push(format!("client{next}: the instance reached past the run's calls ({})", CLIENT_CALLS.join(", ")));
                    }
                }
                T::Group(g) => walk(g.stream(), out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(text.parse().unwrap_or_else(|e| panic!("a source that does not lex: {e:?}")), &mut out);
    out
}

/// Each hold placed on the instance's switch (a call of `.arm(`): `true` when it is inside the body
/// of a `fn set_armed(.., armed: bool)` and hands on that `armed` as its last argument, so the run's
/// arming and disarming reach the switch as the run gives them (C-207, Q314 (b)).
fn holds_as_given(text: &str) -> Vec<bool> {
    use proc_macro2::{Delimiter, TokenTree as T};
    fn walk(stream: proc_macro2::TokenStream, inside: bool, out: &mut Vec<bool>) {
        let trees: Vec<T> = stream.into_iter().collect();
        let punct = |k: usize, c: char| matches!(trees.get(k), Some(T::Punct(p)) if p.as_char() == c);
        let ident = |k: usize| match trees.get(k) {
            Some(T::Ident(id)) => Some(id.to_string().trim_start_matches("r#").to_string()),
            _ => None,
        };
        let mut body_of_set_armed: Option<usize> = None;
        // `armed` named once in the body (the hold's argument): rebound, shadowed or assigned, the
        // hold no longer hands on what the run gives (C-200's round 12).
        fn armed_named(stream: proc_macro2::TokenStream) -> usize {
            stream
                .into_iter()
                .map(|t| match t {
                    T::Ident(id) if id.to_string().trim_start_matches("r#") == "armed" => 1,
                    T::Group(g) => armed_named(g.stream()),
                    _ => 0,
                })
                .sum()
        }
        for (i, t) in trees.iter().enumerate() {
            match t {
                T::Ident(id) if id.to_string() == "fn" && ident(i + 1).as_deref() == Some("set_armed") => {
                    // Its parameters name `armed: bool`; its body is the next brace group.
                    let takes = matches!(trees.get(i + 2), Some(T::Group(g)) if g.delimiter() == Delimiter::Parenthesis && g.stream().to_string().replace(' ', "").ends_with("armed:bool"));
                    if takes {
                        body_of_set_armed = trees.iter().enumerate().skip(i + 3).find(|(_, t)| matches!(t, T::Group(g) if g.delimiter() == Delimiter::Brace)).map(|(k, _)| k);
                    }
                }
                T::Ident(id) if id.to_string().trim_start_matches("r#") == "arm" && i >= 1 && punct(i - 1, '.') => {
                    let given = match trees.get(i + 1) {
                        Some(T::Group(g)) if g.delimiter() == Delimiter::Parenthesis => {
                            let args: Vec<String> = g.stream().into_iter().map(|t| t.to_string()).collect();
                            args.len() >= 2 && args[args.len() - 1] == "armed" && args[args.len() - 2] == ","
                        }
                        _ => false,
                    };
                    out.push(inside && given);
                }
                T::Group(g) => {
                    let body = body_of_set_armed == Some(i);
                    if body && armed_named(g.stream()) != 1 {
                        // Every hold in it placed otherwise than given.
                        let mut held = Vec::new();
                        walk(g.stream(), true, &mut held);
                        out.extend(held.into_iter().map(|_| false));
                    } else {
                        walk(g.stream(), inside || body, out);
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(text.parse().unwrap_or_else(|e| panic!("a source that does not lex: {e:?}")), false, &mut out);
    out
}

/// Where the run's hold on the instance's switch is placed (`.arm(`), and how often: in
/// `InstancePlant::set_armed`, once.
const HOLD: [(&str, usize); 1] = [("plant.rs", 1)];

/// How often a source joins a project's shared instance (`veredas_portal::shared::open`) and makes
/// the plant that joins it (`InstancePlant::join`): the plant's join once, in `plant.rs`, called by
/// its whole path, given the join's own `project_file` first, and the path named nowhere else (no
/// import nor rename of it, C-200's round 12); the executable's call of it once, in `main.rs`,
/// given its own `project` and the project it read, `&loaded`, first (the instance of another file
/// never joined). (`shared::open` called, `InstancePlant::join` called, of `project, &loaded`,
/// `shared::open` given `project_file`, the path `veredas_portal::shared::open` named.)
fn joins(text: &str) -> (usize, usize, usize, usize, usize) {
    use proc_macro2::{Delimiter, TokenTree as T};
    fn walk(stream: proc_macro2::TokenStream, n: &mut (usize, usize, usize, usize, usize)) {
        let trees: Vec<T> = stream.into_iter().collect();
        let punct = |k: usize, c: char| matches!(trees.get(k), Some(T::Punct(p)) if p.as_char() == c);
        let ident = |k: usize| match trees.get(k) {
            Some(T::Ident(id)) => Some(id.to_string().trim_start_matches("r#").to_string()),
            _ => None,
        };
        for (i, t) in trees.iter().enumerate() {
            match t {
                T::Ident(id) if id.to_string().trim_start_matches("r#") == "open" && i >= 3 && punct(i - 1, ':') && punct(i - 2, ':') && ident(i - 3).as_deref() == Some("shared") => {
                    if let Some(T::Group(g)) = trees.get(i + 1).filter(|t| matches!(t, T::Group(g) if g.delimiter() == Delimiter::Parenthesis)) {
                        n.0 += 1;
                        let first: Vec<String> = g.stream().into_iter().take(2).map(|t| t.to_string()).collect();
                        if first == ["project_file", ","] {
                            n.3 += 1;
                        }
                    }
                }
                T::Ident(id) if id.to_string().trim_start_matches("r#") == "join" && i >= 3 && punct(i - 1, ':') && punct(i - 2, ':') && ident(i - 3).as_deref() == Some("InstancePlant") => {
                    n.1 += 1;
                    let first: Vec<String> = match trees.get(i + 1) {
                        Some(T::Group(g)) if g.delimiter() == Delimiter::Parenthesis => g.stream().into_iter().take(5).map(|t| t.to_string()).collect(),
                        _ => Vec::new(),
                    };
                    if first == ["project", ",", "&", "loaded", ","] {
                        n.2 += 1;
                    }
                }
                T::Group(g) => walk(g.stream(), n),
                _ => {}
            }
        }
    }
    let mut n = (0, 0, 0, 0, 0);
    let stream: proc_macro2::TokenStream = text.parse().unwrap_or_else(|e| panic!("a source that does not lex: {e:?}"));
    walk(stream.clone(), &mut n);
    let mut paths = Vec::new();
    portal_paths(stream, &mut paths);
    n.4 = paths.iter().filter(|p| *p == "veredas_portal::shared::open").count();
    n
}

#[test]
fn its_sources_reach_the_plant_through_portal_alone_and_arm_the_switch_in_one_place() {
    let mut armings = Vec::new();
    for f in files_under(&crate_dir().join("src")) {
        let text = std::fs::read_to_string(&f).unwrap();
        let mut breaches = breaches_of(&text);
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        let arming = |b: &String| b.starts_with("set_writes_armed:");
        armings.extend(breaches.iter().filter(|b| arming(b)).map(|_| name.clone()));
        if name == ARMING_FILE {
            breaches.retain(|b| !arming(b));
        }
        assert_eq!(breaches, Vec::<String>::new(), "{}", f.display());
        assert_eq!(portal_breaches(&text), Vec::<String>::new(), "{}", f.display());
        assert_eq!(store_breaches(&text, name == ARMING_FILE), Vec::<String>::new(), "{}", f.display());
        assert_eq!(client_breaches(&text), Vec::<String>::new(), "{}", f.display());
        let holds = holds_as_given(&text);
        let allowed = HOLD.iter().find(|(n, _)| *n == name).map_or(0, |(_, k)| *k);
        assert_eq!((holds.len(), holds.iter().all(|h| *h)), (allowed, true), "{}: the run's hold placed {holds:?}, where {allowed} times in `set_armed` as given", f.display());
        let want = match name.as_str() {
            "plant.rs" => (1, 0, 0, 1, 1),
            n if n == ARMING_FILE => (0, 1, 1, 0, 0),
            _ => (0, 0, 0, 0, 0),
        };
        assert_eq!(joins(&text), want, "{}: instances joined, plants that join made, of the executable's project as read", f.display());
        let set_armed = read(&text).idents.iter().filter(|i| *i == "set_armed").count();
        let allowed = SET_ARMED.iter().find(|(n, _)| *n == name).map_or(0, |(_, k)| *k);
        assert_eq!(set_armed, allowed, "{}: the plant's arming named {set_armed} times, where {allowed}", f.display());
        let handle = read(&text).idents.iter().filter(|i| *i == "arming").count();
        let allowed = ARMING_HANDLE.iter().find(|(n, _)| *n == name).map_or(0, |(_, k)| *k);
        assert_eq!(handle, allowed, "{}: the arming handed to the plant named {handle} times, where {allowed}", f.display());
        assert!(!fs_outside(&f, &text), "{} reaches files of its own: `fs` is the engine's own files', in {FS_FILES:?} alone", f.display());
    }
    assert_eq!(armings, [ARMING_FILE], "the switch is armed once, in {ARMING_FILE}");
}

/// The files that read and write the engine's own files (a test and its function files, the runs
/// folder): `fs`, and a path's own reach to the disk, are named there alone, so no other file
/// reads, lists or looks at a plant's file past the session.
const FS_FILES: [&str; 3] = ["check.rs", "main.rs", "record.rs"];

/// The names that reach the disk: `fs` (`std::fs`, `tokio::fs`) and a path's methods that list a
/// folder or look at a file without it.
const DISK: &[&str] = &["fs", "read_dir", "metadata", "symlink_metadata", "exists", "try_exists", "is_file", "is_dir", "is_symlink", "canonicalize", "read_link"];

/// Whether a source file names one of [`DISK`] and is not one of `FS_FILES`.
fn fs_outside(file: &Path, text: &str) -> bool {
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
    !FS_FILES.contains(&name) && read(text).idents.iter().any(|i| DISK.contains(&i.as_str()))
}

#[test]
fn files_are_reached_where_the_engine_keeps_its_own() {
    let at = |name: &str, text: &str| fs_outside(Path::new("src").join(name).as_path(), text);
    assert!(at("plant.rs", "fn f(p: &Path) -> String { std::fs::read_to_string(p).unwrap_or_default() }"));
    assert!(at("run.rs", "use std::fs;"));
    assert!(at("eval.rs", "async fn f(p: &Path) { let _ = tokio::fs::read(p).await; }"));
    assert!(at("plant.rs", "use std::{fs as files};"));
    assert!(!at("plant.rs", "// std::fs, in a comment\nfn f() {}"));
    assert!(!at("record.rs", "fn f(p: &Path) { std::fs::write(p, \"\").unwrap(); }"));
    // A folder listed, a file looked at, without `fs`: the same.
    assert!(at("plant.rs", "fn f(p: &Path) { let _ = p.read_dir(); }"));
    assert!(at("run.rs", "fn f(p: &Path) -> bool { p.exists() || p.metadata().is_ok() }"));
    assert!(at("eval.rs", "fn f(p: &Path) -> bool { p.is_file() }"));
    assert!(!at("main.rs", "fn f(p: &Path) -> bool { p.exists() }"));
    // Where `fs` is named today: those three files.
    let mut named: Vec<String> = files_under(&crate_dir().join("src"))
        .into_iter()
        .filter(|f| read(&std::fs::read_to_string(f).unwrap()).idents.iter().any(|i| DISK.contains(&i.as_str())))
        .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    named.sort();
    assert_eq!(named, FS_FILES);
}

/// Its normal dependencies, each reviewed: no OPC UA stack, no socket or HTTP crate of its own
/// (`sha2` a hash over bytes held in memory, the fingerprint of a run's confirmed writes).
const DEPENDENCIES: &[&str] = &["chrono", "serde", "serde_json", "sha2", "thiserror", "tokio", "toml", "veredas-core", "veredas-portal"];

#[test]
fn its_normal_dependencies_are_the_reviewed_ones() {
    let dir = crate_dir();
    let pkg = package(&metadata(&dir), &dir);
    for d in pkg["dependencies"].as_array().unwrap() {
        if d["kind"].is_null() || d["kind"] == "build" {
            let name = d["name"].as_str().unwrap();
            assert!(DEPENDENCIES.contains(&name), "`{name}` is not among the reviewed dependencies");
        }
    }
}

#[test]
fn the_reading_finds_every_refused_form() {
    let one = |t: &str| breaches_of(t);
    assert_eq!(one("fn f(s: &Session) { s.set_writes_armed(true); }"), ["set_writes_armed: arms portal's switch: once, in `main.rs`, the session's arming handed to the run alone"]);
    assert_eq!(one("fn f(s: &Session) { s.r#set_writes_armed(true); }"), ["set_writes_armed: arms portal's switch: once, in `main.rs`, the session's arming handed to the run alone"]);
    assert_eq!(one("fn f() { let g = WriteGate::new(true); }"), ["WriteGate: a gate of its own"]);
    assert_eq!(one("macro_rules! m { () => { x.set_writes_armed(true) } }"), ["set_writes_armed: arms portal's switch: once, in `main.rs`, the session's arming handed to the run alone"]);
    // A gate made by `Default` is only of use to a worker, and no worker is spawned.
    assert_eq!(
        one("fn f() { let g = Default::default(); let w = veredas_core::opc::spawn(s, t, g); }"),
        ["opc: core's or portal's OPC UA layer, past the session", "spawn: a worker of its own: every one that writes takes a gate"]
    );
    assert_eq!(one("use veredas_core::telegram::Link;"), ["telegram: core's telegram layer, past the session"]);
    assert_eq!(one("use veredas_core::fieldbus;"), ["fieldbus: core's fieldbus masters, past the session"]);
    assert_eq!(one("use std::net::TcpStream;"), ["net: a socket of its own"]);
    assert_eq!(one("use veredas_portal::tail::single;"), ["tail: portal's log layer, past the session"]);
    assert_eq!(
        one("fn f(p: &Path) { let s = veredas_portal::FileTailSource::new(\"plant\", \"plant\", p, Default::default()); }"),
        ["FileTailSource: a log read past the session"]
    );
    assert_eq!(one("use veredas_portal::FamilyTailSource as F;"), ["FamilyTailSource: a family of logs read past the session"]);
    assert_eq!(one("fn f() { let s = veredas_portal::SourceSet::default(); }"), ["SourceSet: portal's sources started past the session"]);
    assert_eq!(one("fn f(s: Box<dyn veredas_portal::Source>) {}"), ["Source: a source started past the session"]);
    assert_eq!(one("fn f() { std::process::Command::new(\"x\"); }"), ["Command: a process of its own"]);
    assert_eq!(one("include!(\"elsewhere.rs\");"), ["include: tokens from a file the reading does not see"]);
    assert_eq!(one("const T: &str = include_str!(\"x\");"), ["include_str: text from a file the reading does not see"]);
    assert_eq!(one("const B: &[u8] = include_bytes!(\"x\");"), ["include_bytes: bytes from a file the reading does not see"]);
    // Every refused name is asserted above, by its own text: none can leave the list unseen.
    let asserted = [
        "set_writes_armed",
        "WriteGate",
        "spawn",
        "opc",
        "telegram",
        "fieldbus",
        "net",
        "tail",
        "FileTailSource",
        "FamilyTailSource",
        "SourceSet",
        "Source",
        "Command",
        "unsafe",
        "from_v1",
        "include",
        "include_str",
        "include_bytes",
    ];
    assert_eq!(REFUSED.iter().map(|(n, _)| *n).collect::<Vec<_>>(), asserted);
    assert_eq!(one("#[path = \"gate.txt\"] mod gate;"), ["path: a module read from a file of an attribute's choosing"]);
    assert_eq!(one("#[cfg_attr(unix, path = \"g.rs\")] mod gate;"), ["path: a module read from a file of an attribute's choosing"]);
    assert_eq!(one("mod m { #![path = \"g\"] }"), ["path: a module read from a file of an attribute's choosing"]);
    assert_eq!(
        one("const P: &str = \"[session]\\nwrites_armed = true\";"),
        ["\"[session]\\nwrites_armed = true\": a project's text that arms the switch"]
    );
    // The switch's position set by a field, a struct literal, an assignment: anything but a read.
    assert_eq!(one("struct S { writes_armed: bool }"), ["writes_armed: the switch's position set, not read"]);
    assert_eq!(one("fn f() { let s = S { store: 1, writes_armed: true }; }"), ["writes_armed: the switch's position set, not read"]);
    assert_eq!(one("fn f(s: &mut S) { s.writes_armed = true; }"), ["writes_armed: the switch's position set, not read"]);
    assert_eq!(one("fn f(l: &Live) -> bool { l.writes_armed(true) }"), ["writes_armed: the switch's position set, not read"]);
    // Veredas 1's project read in, and its spellings of the switch in a literal.
    assert_eq!(one("fn f(d: &Path) { veredas_portal::project::from_v1(d); }"), ["from_v1: Veredas 1's project read in, its own spelling of the switch with it"]);
    assert_eq!(one("const C: &str = r#\"{ \"allow_writes\": true }\"#;"), ["r#\"{ \"allow_writes\": true }\"#: a project's text that arms the switch"]);
    assert_eq!(one("const C: &str = \"allow_dashboard_writes\";"), ["\"allow_dashboard_writes\": a project's text that arms the switch"]);
    // Code past the compiler's guarantees.
    assert_eq!(one("unsafe extern \"C\" { fn socket(a: i32) -> i32; }"), ["unsafe: code past the compiler's guarantees: a socket by the system's own calls, among others"]);
    assert_eq!(one("fn f() { unsafe { g() } }"), ["unsafe: code past the compiler's guarantees: a socket by the system's own calls, among others"]);
    // A comment is not code, a doc comment included; a path outside an attribute is a path;
    // reading the switch is not arming it; the protocol layers' names as parts of other names are
    // other names.
    assert_eq!(one("// set_writes_armed spawn opc\nfn f() {}"), Vec::<String>::new());
    assert_eq!(one("/// reads `Live::writes_armed`, never `writes_armed = true`\n//! allow_writes\nfn f() {}"), Vec::<String>::new());
    assert_eq!(one("fn f(path: &std::path::Path) {}"), Vec::<String>::new());
    assert_eq!(one("fn f(l: &Live) -> bool { l.writes_armed() && l.opc_handle(\"x\").is_some() }"), Vec::<String>::new());
    // A project's OPC UA sources read as its field (C-207): its configuration, not a layer; the
    // same name called, or in a path, is refused.
    assert_eq!(one("fn f(p: &Project) { for s in &p.opc {} }"), Vec::<String>::new());
    assert_eq!(one("fn f(x: &X) { x.opc(); }"), ["opc: core's or portal's OPC UA layer, past the session"]);
    assert_eq!(one("fn f() { let g = veredas_portal::opc::compile(c, s); }"), ["opc: core's or portal's OPC UA layer, past the session"]);
}

#[test]
fn the_instance_is_reached_by_the_run_s_calls_alone() {
    let one = |t: &str| client_breaches(t);
    let held = "PeerClient: a client to a portal past the join's, in the plant's field `client`".to_string();
    let past = |m: &str| vec![format!("client{m}: the instance reached past the run's calls (tables, table_page, snapshot, instance, tag_write, send, arm, with_timeout)")];
    // The run's calls, the field named, the join's client moved into the plant: passed.
    assert_eq!(one("fn f(p: &P) { p.client.tables(); p.client.table_page(&q); p.client.snapshot(); p.client.instance(); p.client.tag_write(s, t, v); p.client.send(c, None, m, &f); p.client.arm(id, on); }"), Vec::<String>::new());
    assert_eq!(one("struct P { client: PeerClient }\nfn g(joined: Joined) -> P { P { client: joined.client, } }"), Vec::<String>::new());
    assert_eq!(one("fn g(joined: Joined) -> P { P { client: joined.client.with_timeout(W), } }"), Vec::<String>::new());
    // SQL, a log's lines, a tag read past the store, another membership; the client bound, cloned
    // or handed on; a client made of an address.
    assert_eq!(one("fn f(p: &P) { p.client.sql(&q); }"), [past(".sql"), vec![format!("sql: the instance asked past the run's calls")]].concat());
    assert_eq!(one("fn f(p: &P) { p.client.log_lines(\"plant\", None, None); }"), [past(".log_lines"), vec![format!("log_lines: the instance asked past the run's calls")]].concat());
    assert_eq!(one("fn f(p: &P) { p.client.tag_read(s, t); }"), [past(".tag_read"), vec![format!("tag_read: the instance asked past the run's calls")]].concat());
    assert_eq!(one("fn f(p: &P) { p.client.join_as(\"x\"); }"), [past(".join_as"), vec![format!("join_as: the instance asked past the run's calls")]].concat());
    assert_eq!(one("fn f(p: &P) { let c = p.client.clone(); }"), past(".clone"));
    assert_eq!(one("fn f(p: &P) { g(&p.client); }"), past(""));
    assert_eq!(one("fn f(joined: Joined) { let c = joined.client; c.sql(&q); }"), [past(""), vec!["sql: the instance asked past the run's calls".to_string()]].concat());
    assert_eq!(one("fn f() { let c = PeerClient::new(\"10.0.0.1:80\"); }"), [held.clone()]);
    assert_eq!(one("fn f() { let c = veredas_portal::peer::PeerClient::new(a).with_token(t); }"), [held.clone()]);
    // C-200's round 12: the client held under another name, its wait set past the plant's field, a
    // rename, a qualified path; and the calls a run never makes, on any receiver.
    assert_eq!(one("struct P { peer: PeerClient, }"), [held.clone()]);
    assert_eq!(one("fn f(c: PeerClient) {}"), [held.clone()]);
    assert_eq!(one("use veredas_portal::peer::PeerClient as Portal;\nfn f() { let c = Portal::new(\"127.0.0.1:8901\"); }"), [held.clone()]);
    assert_eq!(one("fn f() { let c = <PeerClient>::new(\"127.0.0.1:8902\"); }"), [held.clone()]);
    assert_eq!(one("fn f(joined: Joined) { let peer = joined.client.with_timeout(W); }"), past(".with_timeout"));
    assert_eq!(one("fn f(joined: Joined) { let t = (joined.client, 1); }"), past(""));
    for call in ["tag_read(s, t)", "log_lines(\"plant\", None, None)", "log_stream(\"plant\", None)", "event_stream()", "join_as(\"x\")", "sql(&q)", "series_window(&w)", "table_chart(&c)", "series()", "peer_addr()"] {
        let name = call.split('(').next().unwrap();
        assert_eq!(one(&format!("fn f(p: &P) {{ let _ = p.peer.{call}; }}")), [format!("{name}: the instance asked past the run's calls")], "{call}");
    }
    assert_eq!(one("use veredas_portal::peer::{Membership, PeerClient, PeerError};\nstruct P { client: PeerClient, }\nfn f(t: &T) -> bool { t.series == c }"), Vec::<String>::new());
    // A comment and a literal are not code.
    assert_eq!(one("// p.client.sql(q)\nconst S: &str = \"client.sql\";"), Vec::<String>::new());
}

#[test]
fn the_run_s_hold_is_placed_in_set_armed_as_the_run_gives_it() {
    let one = |t: &str| holds_as_given(t);
    assert_eq!(one("impl Plant for I { fn set_armed(&self, armed: bool) { if let Some(m) = &self.membership { let _ = self.runtime.block_on(self.client.arm(m.id(), armed)); } } }"), [true]);
    // Placed for good, inverted, outside `set_armed`, or in a `set_armed` of another parameter.
    assert_eq!(one("impl Plant for I { fn set_armed(&self, armed: bool) { let _ = self.client.arm(m.id(), true); } }"), [false]);
    assert_eq!(one("impl Plant for I { fn set_armed(&self, armed: bool) { let _ = self.client.arm(m.id(), !armed); } }"), [false]);
    assert_eq!(one("impl I { fn join(&self) { let _ = self.client.arm(m.id(), armed); } }"), [false]);
    assert_eq!(one("impl Plant for I { fn set_armed(&self, on: bool) { let _ = self.client.arm(m.id(), armed); } }"), [false]);
    assert_eq!(one("impl Plant for I { fn set_armed(&self, armed: bool) { let _ = self.client.arm(m.id(), armed); let _ = self.client.arm(m.id(), true); } }"), [true, false]);
    // C-200's round 12: `armed` rebound, shadowed or assigned before the hold hands it on.
    assert_eq!(one("impl Plant for I { fn set_armed(&self, armed: bool) { let armed = armed || self.file_armed; let _ = self.client.arm(m.id(), armed); } }"), [false]);
    assert_eq!(one("impl Plant for I { fn set_armed(&self, armed: bool) { if let Some(armed) = Some(true) { let _ = self.client.arm(m.id(), armed); } } }"), [false]);
    // Its one place, the plant's file.
    let at = |name: &str| HOLD.iter().find(|(n, _)| *n == name).map_or(0, |(_, k)| *k);
    assert_eq!((at("main.rs"), at("run.rs"), at("record.rs"), at("plant.rs")), (0, 0, 0, 1));
}

#[test]
fn the_instance_joined_is_the_executable_s_project_s() {
    let one = |t: &str| joins(t);
    assert_eq!(one("fn f() { let j = veredas_portal::shared::open(project_file, e, &o); }"), (1, 0, 0, 1, 1));
    assert_eq!(one("fn f() { let p = InstancePlant::join(project, &loaded, &portal, join_edited, replies); }"), (0, 1, 1, 0, 0));
    // Another file's instance, or a project made past the one read: a plant made, not of it.
    assert_eq!(one("fn f() { let p = InstancePlant::join(Path::new(\"other.toml\"), &loaded, &portal, false, r); }"), (0, 1, 0, 0, 0));
    assert_eq!(one("fn f() { let p = InstancePlant::join(project, &edited, &portal, false, r); }"), (0, 1, 0, 0, 0));
    // C-200's round 12: the join imported or renamed and called by its name, a second join, the join
    // of another file: each counted apart from the one call of the join's own file.
    assert_eq!(one("use veredas_portal::shared::open;\nfn f() { let j = open(project_file, e, &o); }"), (0, 0, 0, 0, 1));
    assert_eq!(one("use veredas_portal::shared::{open as o};\nfn f() { let j = veredas_portal::shared::open(project_file, e, &x); let k = o(other, e, &x); }"), (1, 0, 0, 1, 2));
    assert_eq!(one("fn f() { let j = veredas_portal::shared::open(&project_file.with_file_name(\"other.toml\"), e, &o); }"), (1, 0, 0, 0, 1));
    assert_eq!(one("fn f() { let a = veredas_portal::shared::open(project_file, e, &o); let b = veredas_portal::shared::open(other, e, &o); }"), (2, 0, 0, 1, 2));
}

#[test]
fn portal_is_reached_through_what_the_engine_takes_from_it_alone() {
    let one = |t: &str| portal_breaches(t);
    let past = |p: &str| vec![format!("{p}: portal past what the engine takes from it")];
    // Portal's search of logs at rest, its CSV previews, its families: refused, however written.
    assert_eq!(one("fn f(p: PathBuf) { veredas_portal::grep::search(veredas_portal::grep::GrepScope::Files(vec![p]), q, d); }"), [past("veredas_portal::grep::search"), past("veredas_portal::grep::GrepScope::Files")].concat());
    assert_eq!(one("fn f() { let r = veredas_portal::store::preview_csv(\"x\", 10, &Default::default()); }"), past("veredas_portal::store::preview_csv"));
    assert_eq!(one("use veredas_portal::store::{RowsQuery, sniff_csv_options};"), past("veredas_portal::store::sniff_csv_options"));
    assert_eq!(one("use veredas_portal::{grep::{self, GrepQuery}, SeriesType};"), [past("veredas_portal::grep"), past("veredas_portal::grep::GrepQuery")].concat());
    assert_eq!(one("use veredas_portal::tail::FamilySpec as F;"), past("veredas_portal::tail::FamilySpec"));
    // Portal whole, a glob, a module imported or renamed: every later path past the list.
    assert_eq!(one("use veredas_portal as p;"), past("veredas_portal"));
    assert_eq!(one("extern crate veredas_portal;"), past("veredas_portal"));
    assert_eq!(one("use veredas_portal::*;"), past("veredas_portal::*"));
    assert_eq!(one("use veredas_portal::store::*;"), past("veredas_portal::store::*"));
    assert_eq!(one("use veredas_portal::store;"), past("veredas_portal::store"));
    assert_eq!(one("use veredas_portal::store::{self};"), past("veredas_portal::store"));
    assert_eq!(one("use r#veredas_portal::r#grep::search;"), past("veredas_portal::grep::search"));
    assert_eq!(one("macro_rules! m { () => { veredas_portal::grep::search } }"), past("veredas_portal::grep::search"));
    // What the engine takes: an item, a method of an allowed type, a renamed item.
    assert_eq!(one("use veredas_portal::session::{HealthState, Session};\nuse veredas_portal::store::{RowsQuery, TableKind};"), Vec::<String>::new());
    assert_eq!(one("fn f() { let s = veredas_portal::session::Session::start(c); let t = veredas_portal::serve::store_now_ms(); }"), Vec::<String>::new());
    assert_eq!(one("use veredas_portal::session::Live as L;\n// veredas_portal::grep, in a comment\nconst S: &str = \"veredas_portal::grep\";"), Vec::<String>::new());
    // Every item of the list is one the sources take today: none stands there unused.
    let mut used = Vec::new();
    for f in files_under(&crate_dir().join("src")) {
        let mut paths = Vec::new();
        portal_paths(std::fs::read_to_string(&f).unwrap().parse().unwrap(), &mut paths);
        used.extend(PORTAL.iter().filter(|a| paths.iter().any(|p| p == *a || p.starts_with(&format!("{a}::")))).map(|a| a.to_string()));
    }
    used.sort();
    used.dedup();
    let mut listed: Vec<String> = PORTAL.iter().map(|a| a.to_string()).collect();
    listed.sort();
    assert_eq!(used, listed);
}

#[test]
fn the_session_s_store_is_reached_by_its_readers_alone() {
    let one = |t: &str| store_breaches(t, false);
    let past = |m: &str| vec![format!("store{m}: the session's store reached past its readers (query_rows, list_tables)")];
    // Its readers, and portal's module in a path: passed.
    assert_eq!(one("fn f(l: &Live) { l.store.query_rows(t, q); l.store.list_tables(); }"), Vec::<String>::new());
    assert_eq!(one("use veredas_portal::store::{RowsQuery, TableKind};\nconst P: usize = veredas_portal::store::MAX_PAGE;"), Vec::<String>::new());
    // Its other methods, which take SQL or a path, the store bound, handed on, destructured.
    assert_eq!(one("fn f(l: &Live) { l.store.validate_definition(\"SELECT * FROM read_csv('x')\"); }"), past(".validate_definition"));
    assert_eq!(one("fn f(l: &Live, p: &Path) { l.store.save_to(p); }"), past(".save_to"));
    assert_eq!(one("fn f(l: &Live) { let s = &l.store; s.export_all_csv(p); }"), past(""));
    assert_eq!(one("fn f(l: &Live) { g(&l.store); }"), past(""));
    assert_eq!(one("fn f(l: &Live) { let Live { store, .. } = l; }"), past(""));
    assert_eq!(one("fn f(l: &Live) { l.r#store.checkpoint(); }"), past(".checkpoint"));
    // A comment and a literal are not code.
    assert_eq!(one("// l.store.save_to(p)\nconst S: &str = \"the store\";"), Vec::<String>::new());
    // The project's store setting, `loaded.store`, in the executable's file alone, where `loaded` is
    // held to `load_file`'s project (C-200's round 12: elsewhere, a session's store by that name).
    let setting = "fn f() { if let Store::Window { span_s } = loaded.store {} }";
    assert_eq!(store_breaches(setting, true), Vec::<String>::new());
    assert_eq!(one(setting), past(""));
    assert_eq!(one("fn f(&self) { let loaded = &self.live; let st = &loaded.store; }"), past(""));
}

/// Each call of the session's arming as it is written: `Some(true)` when it is a closure's whole
/// body handing on the closure's one parameter (`|on| s.set_writes_armed(on)`), so the run's arming
/// and disarming reach the switch as the run gives them; `Some(false)` for any other call.
fn armings_as_given(text: &str) -> Vec<bool> {
    use proc_macro2::{Delimiter, TokenTree as T};
    fn walk(stream: proc_macro2::TokenStream, out: &mut Vec<bool>) {
        let trees: Vec<T> = stream.into_iter().collect();
        let punct = |k: usize, c: char| matches!(trees.get(k), Some(T::Punct(p)) if p.as_char() == c);
        let ident = |k: usize| match trees.get(k) {
            Some(T::Ident(id)) => Some(id.to_string()),
            _ => None,
        };
        for (i, t) in trees.iter().enumerate() {
            match t {
                T::Ident(id) if id.to_string().trim_start_matches("r#") == "set_writes_armed" => {
                    let param = if i >= 5 && punct(i - 1, '.') && ident(i - 2).is_some() && punct(i - 3, '|') && punct(i - 5, '|') { ident(i - 4) } else { None };
                    let handed = match trees.get(i + 1) {
                        Some(T::Group(g)) if g.delimiter() == Delimiter::Parenthesis => {
                            let inner: Vec<String> = g.stream().into_iter().map(|t| t.to_string()).collect();
                            param.is_some_and(|p| inner == [p])
                        }
                        _ => false,
                    };
                    let whole = trees.len() == i + 2;
                    out.push(handed && whole);
                }
                T::Group(g) => walk(g.stream(), out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(text.parse().unwrap_or_else(|e| panic!("a source that does not lex: {e:?}")), &mut out);
    out
}

/// What the executable does with the project it read before its session starts from it, anything
/// but handing it on as `load_file` returned it named: the project bound once, with no `mut`, from
/// `load_file`; the session's configuration bound once, with no `mut`, from its `session_config`;
/// `Session::start` given that configuration. So no view of the engine's own SQL (a project's
/// `tables`) reaches the store past its readers (refute round 9).
fn project_breaches(text: &str) -> Vec<String> {
    use proc_macro2::{Delimiter, TokenTree as T};
    #[derive(Default)]
    struct Seen {
        project: usize,
        config: usize,
        start: usize,
    }
    fn walk(stream: proc_macro2::TokenStream, out: &mut Vec<String>, seen: &mut Seen) {
        let trees: Vec<T> = stream.into_iter().collect();
        let ident = |k: usize| match trees.get(k) {
            Some(T::Ident(i)) => Some(i.to_string()),
            _ => None,
        };
        let punct = |k: usize, c: char| matches!(trees.get(k), Some(T::Punct(p)) if p.as_char() == c);
        let paren = |k: usize, inner: &str| matches!(trees.get(k), Some(T::Group(g)) if g.delimiter() == Delimiter::Parenthesis && g.stream().to_string() == inner);
        for (i, t) in trees.iter().enumerate() {
            match t {
                T::Ident(id) => match id.to_string().as_str() {
                    "mut" if matches!(ident(i + 1).as_deref(), Some("loaded" | "config")) => out.push(format!("`mut {}`: the project handed on as it was read", ident(i + 1).unwrap_or_default())),
                    "let" if ident(i + 1).as_deref() == Some("loaded") => {
                        seen.project += 1;
                        let from = punct(i + 2, '=') && ident(i + 3).as_deref() == Some("match") && ident(i + 4).as_deref() == Some("veredas_portal") && ident(i + 7).as_deref() == Some("project") && ident(i + 10).as_deref() == Some("load_file");
                        if !from {
                            out.push("`loaded` bound to anything but `load_file`'s project".to_string());
                        }
                        // The project as `load_file` returned it, from the executable's own
                        // `project`: its arm `Ok(p) => p`, nothing done to it in between (round 10).
                        let as_returned = paren(i + 11, "project")
                            && matches!(trees.get(i + 12), Some(T::Group(g)) if g.delimiter() == Delimiter::Brace && {
                                let arm: Vec<String> = g.stream().into_iter().take(6).map(|t| t.to_string()).collect();
                                arm == ["Ok", "(p)", "=", ">", "p", ","]
                            });
                        if from && !as_returned {
                            out.push("`loaded` is not `load_file(project)`'s project as returned (`Ok(p) => p`)".to_string());
                        }
                    }
                    "let" if ident(i + 1).as_deref() == Some("config") => {
                        seen.config += 1;
                        let from = punct(i + 2, '=') && ident(i + 3).as_deref() == Some("loaded") && punct(i + 4, '.') && ident(i + 5).as_deref() == Some("session_config") && matches!(trees.get(i + 6), Some(T::Group(_))) && punct(i + 7, ';');
                        if !from {
                            out.push("`config` bound to anything but the project's `session_config`".to_string());
                        }
                    }
                    "session_config" if !(i >= 3 && ident(i - 2).as_deref() == Some("loaded") && ident(i - 4).as_deref() == Some("config")) => {
                        out.push("`session_config` called past `let config = loaded.session_config(..)`".to_string());
                    }
                    "start" if i >= 3 && punct(i - 1, ':') && punct(i - 2, ':') && ident(i - 3).as_deref() == Some("Session") => {
                        seen.start += 1;
                        if !paren(i + 1, "config") {
                            out.push("`Session::start` given anything but `config`".to_string());
                        }
                    }
                    _ => {}
                },
                T::Group(g) => walk(g.stream(), out, seen),
                _ => {}
            }
        }
    }
    let (mut out, mut seen) = (Vec::new(), Seen::default());
    walk(text.parse().unwrap_or_else(|e| panic!("a source that does not lex: {e:?}")), &mut out, &mut seen);
    if (seen.project, seen.config, seen.start) != (1, 1, 1) {
        out.push(format!("the project read, configured and started once each, not {}, {} and {}", seen.project, seen.config, seen.start));
    }
    out
}

/// How often a source reads a project (`load_file`), configures a session from it
/// (`session_config`) and starts one (`Session::start`): the executable's once each, every other
/// file's none (refute round 10: the library could start a session of its own with views added).
fn session_makers(text: &str) -> (usize, usize, usize) {
    use proc_macro2::TokenTree as T;
    fn walk(stream: proc_macro2::TokenStream, n: &mut (usize, usize, usize)) {
        let trees: Vec<T> = stream.into_iter().collect();
        let punct = |k: usize, c: char| matches!(trees.get(k), Some(T::Punct(p)) if p.as_char() == c);
        for (i, t) in trees.iter().enumerate() {
            match t {
                T::Ident(id) => match id.to_string().trim_start_matches("r#") {
                    "load_file" => n.0 += 1,
                    "session_config" => n.1 += 1,
                    "start" if i >= 3 && punct(i - 1, ':') && punct(i - 2, ':') && matches!(trees.get(i - 3), Some(T::Ident(s)) if s.to_string() == "Session") => n.2 += 1,
                    _ => {}
                },
                T::Group(g) => walk(g.stream(), n),
                _ => {}
            }
        }
    }
    let mut n = (0, 0, 0);
    walk(text.parse().unwrap_or_else(|e| panic!("a source that does not lex: {e:?}")), &mut n);
    n
}

#[test]
fn the_executable_alone_reads_a_project_and_starts_a_session() {
    for f in files_under(&crate_dir().join("src")) {
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        let want = if name == ARMING_FILE { (1, 1, 1) } else { (0, 0, 0) };
        assert_eq!(session_makers(&std::fs::read_to_string(&f).unwrap()), want, "{}: projects read, configured and sessions started", f.display());
    }
    let library = "pub fn session_of(p: &Path, t: N) -> Option<Session> { let mut p = veredas_portal::project::load_file(p).ok()?; p.tables.push(v); veredas_portal::session::Session::start(p.session_config(t)).ok() }";
    assert_eq!(session_makers(library), (1, 1, 1));
}

#[test]
fn the_executable_starts_its_session_from_the_project_as_it_read_it() {
    // Refute round 9: the executable could push a view of its own SQL into the project it read
    // (`loaded.tables`), which the store makes a view reading any file, every guard green.
    let text = std::fs::read_to_string(crate_dir().join("src").join(ARMING_FILE)).unwrap();
    assert_eq!(project_breaches(&text), Vec::<String>::new(), "{ARMING_FILE}");
    let good = "let loaded = match veredas_portal::project::load_file(project) { Ok(p) => p, Err(_) => return };\nlet config = loaded.session_config(t);\nlet s = Session::start(config);";
    assert_eq!(project_breaches(good), Vec::<String>::new());
    let mutable = good.replace("let loaded", "let mut loaded") + "\nloaded.tables.push(v);";
    assert!(project_breaches(&mutable).contains(&"`mut loaded`: the project handed on as it was read".to_string()));
    assert!(project_breaches(&good.replace("let config", "let mut config")).contains(&"`mut config`: the project handed on as it was read".to_string()));
    let shadowed = good.replace("let s =", "let config = { let mut c = config; c.tables.push(v); c };\nlet s =");
    assert!(project_breaches(&shadowed).iter().any(|b| b.starts_with("`config` bound to anything but")), "{:?}", project_breaches(&shadowed));
    assert!(project_breaches(&good.replace("Session::start(config)", "Session::start(other)")).contains(&"`Session::start` given anything but `config`".to_string()));
    let two = good.to_string() + "\nlet more = loaded.session_config(t);";
    assert!(project_breaches(&two).contains(&"`session_config` called past `let config = loaded.session_config(..)`".to_string()));
    // Refute round 10: the project changed in its `Ok` arm, or on its way out of `load_file`.
    let as_returned = "`loaded` is not `load_file(project)`'s project as returned (`Ok(p) => p`)".to_string();
    let arm = "let loaded = match veredas_portal::project::load_file(project) { Ok(mut p) => { p.tables.push(v); p } Err(_) => return };\nlet config = loaded.session_config(t);\nlet s = Session::start(config);";
    assert_eq!(project_breaches(arm), [as_returned.clone()]);
    let mapped = "let loaded = match veredas_portal::project::load_file(project).map(|mut p| { p.tables.push(v); p }) { Ok(p) => p, Err(_) => return };\nlet config = loaded.session_config(t);\nlet s = Session::start(config);";
    assert_eq!(project_breaches(mapped), [as_returned.clone()]);
    let other = "let loaded = match veredas_portal::project::load_file(&written) { Ok(p) => p, Err(_) => return };\nlet config = loaded.session_config(t);\nlet s = Session::start(config);";
    assert_eq!(project_breaches(other), [as_returned]);
    let good = "let loaded = match veredas_portal::project::load_file(project) { Ok(p) => p, Err(_) => return };\nlet config = loaded.session_config(t);\nlet s = Session::start(config);";
    assert_eq!(project_breaches(good), Vec::<String>::new());
}

#[test]
fn the_executable_hands_the_run_its_arming_as_given() {
    // Refute round 8: the closure the executable hands the plant could arm on every call (the run's
    // disarming arming again, the switch left armed until the session stops) with every count and
    // test unmoved. Its one call of the session's arming is the closure's whole body, handing on
    // what the run gives.
    let text = std::fs::read_to_string(crate_dir().join("src").join(ARMING_FILE)).unwrap();
    assert_eq!(armings_as_given(&text), [true], "{ARMING_FILE}: the session's arming handed to the run as given");
    assert_eq!(armings_as_given("let a = Box::new(move |on| s.set_writes_armed(on));"), [true]);
    assert_eq!(armings_as_given("let a = Box::new(move |_on: bool| s.set_writes_armed(true));"), [false]);
    assert_eq!(armings_as_given("let a = Box::new(move |on| s.set_writes_armed(!on));"), [false]);
    assert_eq!(armings_as_given("let a = Box::new(move |on| s.set_writes_armed(true));"), [false]);
    assert_eq!(armings_as_given("let a = Box::new(move |on| { s.set_writes_armed(on); s.set_writes_armed(true) });"), [false, false]);
    assert_eq!(armings_as_given("let a = Box::new(move |on| s.set_writes_armed(on) || true);"), [false]);
    assert_eq!(armings_as_given("fn f(s: &Session) { s.set_writes_armed(true) }"), [false]);
}

#[test]
fn the_plant_s_arming_is_named_where_the_run_arms_and_disarms_alone() {
    // A call of the plant's arming in any other file, or a third in `run.rs`, is counted.
    let count = |t: &str| read(t).idents.iter().filter(|i| *i == "set_armed").count();
    assert_eq!(count("fn keep(plant: &dyn Plant) { plant.set_armed(true); }"), 1);
    assert_eq!(count("fn f(p: &dyn Plant) { p.r#set_armed(true) }"), 1);
    assert_eq!(count("// p.set_armed(true)\nfn f() {}"), 0);
    let at = |name: &str| SET_ARMED.iter().find(|(n, _)| *n == name).map_or(0, |(_, k)| *k);
    assert_eq!((at("record.rs"), at("eval.rs"), at("main.rs"), at("plant.rs"), at("run.rs")), (0, 0, 0, 3, 2));
    // The arming handed to the plant called past `set_armed` (refute round 7): a method of the
    // plant reaching its field, the executable calling its closure, each one more of its name.
    let handle = |t: &str| read(t).idents.iter().filter(|i| *i == "arming").count();
    assert_eq!(handle("fn now_ms(&self) -> i64 { if let Some(arm) = &self.arming { arm(true); } 0 }"), 1);
    assert_eq!(handle("fn f(arming: Box<dyn Fn(bool)>) { arming(true); }"), 2);
    assert_eq!(handle("fn f(p: &LivePlant) { (p.r#arming.as_ref().unwrap())(true) }"), 1);
    assert_eq!(handle("// self.arming\nfn with_arming() {}"), 0);
    let at = |name: &str| ARMING_HANDLE.iter().find(|(n, _)| *n == name).map_or(0, |(_, k)| *k);
    assert_eq!((at("record.rs"), at("run.rs"), at("main.rs"), at("plant.rs")), (0, 0, 2, 7));
}

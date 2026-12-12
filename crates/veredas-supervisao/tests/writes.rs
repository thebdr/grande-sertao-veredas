//! C-054: writes, gated. The binding offers a write; the page posts it to the session's portal
//! write route through supervisão's address, passed as it came to the project's instance, where
//! portal's switch answers: refused 403 while the switch is off with nothing reaching the plant,
//! landing at the bench once the project arms it (or another member of the instance holds it
//! armed). What the page sends is the binding's action, the one pressed: its value and its source,
//! asked and posted as the binding says, every offered button off while the switch is off.
//! Supervisão has no write path of its own: no route of its own takes a POST but the
//! pass-through's list, its sources name of core and portal only what it reads and joins with (an
//! allow-list), never arm, never write a tag nor send, no socket but its own listener and its
//! instances' client, no file written.

use crate::common;

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use common::browser::Browser;
use common::*;
use serde_json::json;
use veredas_maquinar::bench::Bench;
use veredas_maquinar::opc::render_value;
use veredas_supervisao::{Host, config};

/// The answers said under the selected object, one line per action answered, as [action, words].
const LINES: &str = r#"[...document.querySelectorAll(".side .write-note > [data-action]")].map((s) => [s.dataset.action, s.textContent])"#;

/// The release's own answer line, when one is said.
const RELEASE_SAID: &str = r#"document.querySelector('.side .write-note [data-action="Release"]')?.textContent || null"#;

fn release(bench: &Bench) -> String {
    render_value(&bench.server("plc").unwrap().get("release3"))
}

fn hold(bench: &Bench) -> String {
    render_value(&bench.server("aux").unwrap().get("hold3"))
}

/// A second controller, `aux`, with a tag of its own to write.
const AUX: &str = "\n[[opc]]\nname = \"aux\"\nport = 0\ntags = [\n  { id = \"hold3\", type = \"int\", value = \"0\", access = \"read-write\" },\n]\n";

/// The example with outlet 3 offering two writes no test meets by accident: a release of 7 to the
/// controller it reads, and a hold of 3 to `aux`, a source it does not read; outlet 2 one write to
/// `aux` under outlet 3's first label, and the infeed three; an object the layout does not draw
/// offering one, and a keyed marker offering one.
fn with_aux(mut ex: Example, bench: &Bench) -> Example {
    let aux = bench.server("aux").unwrap();
    ex.project.push_str(&format!(
        "\n[[opc]]\nsource_id = \"aux\"\nendpoint_url = \"{}\"\npoll_ms = 50\nrules = [\n  {{ name = \"aux_main\", tags = [\n    {{ node_id = \"ns={};s=hold3\", series = \"hold3\", type = \"int\", writable = true }},\n  ] }},\n]\n",
        aux.endpoint_url, aux.namespace
    ));
    let plc = bench.server("plc").unwrap().namespace;
    let one = format!("actions = [ {{ label = \"Release\", source = \"plc\", tag = \"ns={plc};s=release3\", value = \"1\" }} ]");
    assert!(ex.binding.contains(&one), "{}", ex.binding);
    let two = format!("actions = [ {{ label = \"Release\", source = \"plc\", tag = \"ns={plc};s=release3\", value = \"7\" }}, {{ label = \"Hold\", source = \"aux\", tag = \"ns={};s=hold3\", value = \"3\" }} ]", aux.namespace);
    ex.binding = ex.binding.replacen(&one, &two, 1);
    // Outlet 2, earlier in the file, offers a write of the same label as outlet 3's first, on
    // another controller with another value: a page that looks an action up by its label anywhere
    // in the binding posts this one for outlet 3's.
    assert!(ex.binding.contains("id = \"outlet-2\"\n"), "{}", ex.binding);
    ex.binding = ex.binding.replacen("id = \"outlet-2\"\n", &format!("id = \"outlet-2\"\nactions = [ {{ label = \"Release\", source = \"aux\", tag = \"ns={};s=hold3\", value = \"5\" }} ]\n", aux.namespace), 1);
    // The infeed offers three, so a button past an object's second is met wherever every button is
    // read (a page gating buttons by their place).
    assert!(ex.binding.contains("id = \"infeed\"\n"), "{}", ex.binding);
    let three = format!(
        "actions = [ {{ label = \"Start\", source = \"plc\", tag = \"ns={plc};s=release3\", value = \"2\" }}, {{ label = \"Stop\", source = \"aux\", tag = \"ns={aux_ns};s=hold3\", value = \"4\" }}, {{ label = \"Reset\", source = \"plc\", tag = \"ns={plc};s=release3\", value = \"6\" }} ]",
        aux_ns = aux.namespace
    );
    ex.binding = ex.binding.replacen("id = \"infeed\"\n", &format!("id = \"infeed\"\n{three}\n"), 1);
    // An object the layout does not draw, offering a write, out of normal (`fill2`, 85, above 50):
    // selected from the attention list alone. And a keyed marker offering one, each key a clone the
    // page draws, selected by its key.
    let more = format!(
        "\n[[object]]\nid = \"aux-only\"\nlabel = \"Aux only\"\nvalue = {{ source = \"plc\", series = \"fill2\" }}\nstates = [ {{ above = 50, state = \"warn\", word = \"high\" }} ]\nactions = [ {{ label = \"Nudge\", source = \"plc\", tag = \"ns={plc};s=release3\", value = \"4\" }} ]\n\n[[object]]\nid = \"tracked\"\nlabel = \"Tracked\"\nvalue = {{ source = \"sorter\", series = \"at\" }}\nshow = \"move\"\npath = \"loop\"\nactions = [ {{ label = \"Mark\", source = \"plc\", tag = \"ns={plc};s=release3\", value = \"8\" }} ]\n\n[[dashboard]]"
    );
    ex.binding = ex.binding.replacen("\n[[dashboard]]", &more, 1);
    ex.project.push_str("\n[[rule]]\nname = \"positions\"\npattern = 'POS item=(?P<item>\\w+) at=(?P<at>[0-9.]+)'\nscope = \"sorter\"\ntypes = { at = \"float\" }\nkey = \"item\"\n");
    assert!(ex.svg.contains("<circle id=\"parcel-2\" r=\"5\"/>"), "{}", ex.svg);
    ex.svg = ex.svg.replace("<circle id=\"parcel-2\" r=\"5\"/>", "<circle id=\"parcel-2\" r=\"5\"/>\n  <circle id=\"tracked\" r=\"4\"/>");
    ex
}

/// What supervisão's sources may name of core and of portal: the reading and serving it does,
/// nothing that writes, dials or parses a project from text. A path is written whole, as from the
/// crate's root. Of portal, since the join: its project's reading, and its peer client and shared
/// instance (`peer`, `shared`), the one way the host reaches a session; what the client's values
/// answer to is judged by name below (`PORTAL_MEMBERS`).
const ALLOWED: &[&str] = &[
    "veredas_core::SeriesType", "veredas_core::now_unix_ms",
    "veredas_core::schema::check", "veredas_core::schema::HeaderError",
    // The two files' descriptions (C-055): core's reading of a reader's own types into a form's
    // description, which writes nothing (the description test writes the files).
    "veredas_core::describe::of", "veredas_core::describe::Error", "veredas_core::form::Description",
    "veredas_portal::CaptureRule", "veredas_portal::project", "veredas_portal::project::Project", "veredas_portal::project::load_file",
    "veredas_portal::opc::parse_type", "veredas_portal::opc::compile", "veredas_portal::opc::table_of", "veredas_portal::channel::check",
    // The session reached through its instance (C-049): the instance opened or started and joined,
    // and the peer client's reads, its stream, its errors and the pass-through's answer.
    "veredas_portal::shared", "veredas_portal::shared::open", "veredas_portal::shared::Joined", "veredas_portal::shared::OpenOptions::new",
    "veredas_portal::peer::PeerClient", "veredas_portal::peer::PeerError", "veredas_portal::peer::PeerForward", "veredas_portal::peer::PeerInstance", "veredas_portal::peer::PeerEvent",
    "veredas_portal::peer::PeerEvents", "veredas_portal::peer::PeerSample", "veredas_portal::peer::PeerSeries", "veredas_portal::peer::PeerSnapshot", "veredas_portal::peer::TablePage",
    "veredas_portal::peer::SeriesWindow",
    // Portal's downsampling of a window and its page's cap, in every build (its C-034).
    "veredas_portal::lttb::downsample", "veredas_portal::MAX_PAGE",
    // The files a session opens, read to compare two sessions' (C-048): a project's kind of store and
    // the names portal gives a session's store and record files.
    "veredas_portal::project::Store", "veredas_portal::project::Store::Ram", "veredas_portal::project::Store::Window", "veredas_portal::project::Store::PerSession", "veredas_portal::project::Store::Disk",
    "veredas_portal::project::session_store_file", "veredas_portal::project::record_file",
    // An enum's variants and a type's functions, each by name: data read, a value built, a
    // session started, a series thinned.
    "veredas_core::SeriesType::Int", "veredas_core::SeriesType::Float", "veredas_core::SeriesType::Text", "veredas_core::SeriesType::Time",
    "veredas_core::schema::HeaderError::NotToml", "veredas_portal::CaptureRule::new",
    "veredas_portal::peer::PeerEvent::Hello", "veredas_portal::peer::PeerEvent::Data", "veredas_portal::peer::PeerEvent::Lag",
    "veredas_portal::peer::PeerError::Status", "veredas_portal::peer::PeerError::Shape",
    // Of std's and tokio's files, programs, sockets and process: reading files, stdin, its one
    // listener, an address, an error, its own exit (and, reading where a session's database file
    // would be, a folder through its links, a link's own target, and a path's bytes as the system
    // keeps them); and its own standard output and standard error, written through `Write` (the ready
    // line and the lines a person reads, a failed write ending the host; its reasons, a failed write
    // dropped: C-057): the trait writes to nothing it cannot open, and every opener of a file, a
    // program or a socket stays outside. Nothing else that writes, runs or dials.
    "std::fs::read_to_string", "std::fs::read_dir", "std::fs::read", "std::fs::canonicalize", "std::fs::read_link", "std::os::unix::ffi::OsStrExt", "std::io", "std::io::Error", "std::io::ErrorKind::Interrupted", "std::io::Result", "std::io::stdin",
    "std::io::BufRead", "std::io::Write", "std::io::stdout", "std::io::stderr", "std::net::SocketAddr", "std::process::exit", "tokio::net::TcpListener::bind",
];

/// What every named path is judged against `ALLOWED` under: core and portal whole, and the modules
/// of std and tokio that reach files, programs, sockets and the process.
const JUDGED: &[&str] = &["veredas_core", "veredas_portal", "std::fs", "std::io", "std::process", "std::net", "std::os", "tokio::fs", "tokio::io", "tokio::process", "tokio::net"];

/// The crate roots whose paths are judged; every other root the sources can name is reviewed whole
/// in `REVIEWED_ROOTS`.
const JUDGED_ROOTS: &[&str] = &["std", "tokio", "veredas_core", "veredas_portal"];

/// The crate roots supervisão's sources may name without a path being judged, each reviewed: the
/// server (`axum`, `tokio_stream`: it serves, it dials nothing), data (`serde`, `serde_json`,
/// `toml`, `chrono`, `roxmltree`, `thiserror`, and `schemars`, whose derive describes the two
/// files' types for their forms, C-055: no file, no socket, no program), and Rust's `core`.
const REVIEWED_ROOTS: &[&str] = &["axum", "chrono", "core", "roxmltree", "schemars", "serde", "serde_json", "thiserror", "tokio_stream", "toml"];

/// Rust's keywords, strict and reserved, every edition's (the Reference's list): none is a path's
/// segment but `crate`, `self`, `Self` and `super`, so `if ::std::fs::write(..)` names `std::fs::write`.
const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "static", "struct", "trait", "true", "type", "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "gen", "macro", "override",
    "priv", "try", "typeof", "unsized", "virtual", "yield",
];

fn judged(p: &str) -> bool {
    JUDGED.iter().any(|j| p == *j || p.strip_prefix(j).is_some_and(|r| r.starts_with("::")))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Word,
    Raw,
    Punct,
    Lit,
}

/// A token of a source as the Rust lexer reads it: comments are none (a doc comment is an
/// attribute's string), a raw identifier is its name (`r#fs` is `fs`, its kind saying it was raw),
/// `::` is one token and a group's delimiters are tokens of their own.
#[derive(Clone, Debug, PartialEq)]
struct Tok {
    kind: Kind,
    text: String,
}

impl Tok {
    /// A path's segment: an identifier, raw or not, that is no keyword (`crate`, `self`, `Self`
    /// and `super` are segments).
    fn segment(&self) -> bool {
        self.kind == Kind::Raw || (self.kind == Kind::Word && !KEYWORDS.contains(&self.text.as_str()))
    }
    fn is(&self, punct: &str) -> bool {
        self.kind == Kind::Punct && self.text == punct
    }
    fn keyword(&self, word: &str) -> bool {
        self.kind == Kind::Word && self.text == word
    }
}

fn lex(text: &str) -> Vec<Tok> {
    fn walk(stream: proc_macro2::TokenStream, out: &mut Vec<Tok>) {
        let trees: Vec<proc_macro2::TokenTree> = stream.into_iter().collect();
        let mut i = 0;
        while i < trees.len() {
            match &trees[i] {
                proc_macro2::TokenTree::Ident(id) => {
                    let s = id.to_string();
                    out.push(match s.strip_prefix("r#") {
                        Some(name) => Tok { kind: Kind::Raw, text: name.to_string() },
                        None => Tok { kind: Kind::Word, text: s },
                    });
                }
                proc_macro2::TokenTree::Punct(p) => {
                    let pair = p.as_char() == ':' && p.spacing() == proc_macro2::Spacing::Joint && matches!(trees.get(i + 1), Some(proc_macro2::TokenTree::Punct(q)) if q.as_char() == ':');
                    out.push(Tok { kind: Kind::Punct, text: if pair { "::".to_string() } else { p.as_char().to_string() } });
                    if pair {
                        i += 1;
                    }
                }
                proc_macro2::TokenTree::Literal(l) => out.push(Tok { kind: Kind::Lit, text: l.to_string() }),
                proc_macro2::TokenTree::Group(g) => {
                    let (open, close) = match g.delimiter() {
                        proc_macro2::Delimiter::Parenthesis => ("(", ")"),
                        proc_macro2::Delimiter::Brace => ("{", "}"),
                        proc_macro2::Delimiter::Bracket => ("[", "]"),
                        proc_macro2::Delimiter::None => ("", ""),
                    };
                    if !open.is_empty() {
                        out.push(Tok { kind: Kind::Punct, text: open.to_string() });
                    }
                    walk(g.stream(), out);
                    if !close.is_empty() {
                        out.push(Tok { kind: Kind::Punct, text: close.to_string() });
                    }
                }
            }
            i += 1;
        }
    }
    let stream: proc_macro2::TokenStream = text.parse().unwrap_or_else(|e| panic!("the Rust lexer refused a source: {e:?}: {}", text.chars().take(80).collect::<String>()));
    let mut out = Vec::new();
    walk(stream, &mut out);
    out
}

/// One name a `use` declaration brings in: the path written whole (`std::io` for
/// `use std::{io::{self}}`), the name it takes here, and whether it was renamed or a glob.
#[derive(Clone, Debug, PartialEq)]
struct Import {
    path: String,
    name: String,
    renamed: bool,
    glob: bool,
}

/// One `use` tree read from `toks[*i]` under `prefix`: a leading `::`, segments joined by `::`, then
/// a group `{..}`, a glob, `self`, or a name with or without `as`; a tree opening with `{` is a group.
fn use_tree(toks: &[Tok], i: &mut usize, prefix: &[String], out: &mut Vec<Import>) -> Result<(), String> {
    let mut path = prefix.to_vec();
    if toks.get(*i).is_some_and(|t| t.is("::")) {
        *i += 1;
    }
    loop {
        let t = toks.get(*i).ok_or("a `use` cut short")?;
        if t.is("{") {
            *i += 1;
            loop {
                if toks.get(*i).is_some_and(|t| t.is("}")) {
                    *i += 1;
                    return Ok(());
                }
                use_tree(toks, i, &path, out)?;
                match toks.get(*i) {
                    Some(t) if t.is(",") => *i += 1,
                    Some(t) if t.is("}") => {}
                    other => return Err(format!("a `use` group read to {other:?}")),
                }
            }
        }
        if t.is("*") {
            *i += 1;
            out.push(Import { path: [path.clone(), vec!["*".to_string()]].concat().join("::"), name: "*".to_string(), renamed: false, glob: true });
            return Ok(());
        }
        if !t.segment() {
            return Err(format!("a `use` tree read to `{}`", t.text));
        }
        *i += 1;
        // `self` inside a group names the group's own path; first, it is the current module.
        if !(t.keyword("self") && !path.is_empty()) {
            path.push(t.text.clone());
        }
        if toks.get(*i).is_some_and(|t| t.is("::")) {
            *i += 1;
            continue;
        }
        let (name, renamed) = if toks.get(*i).is_some_and(|t| t.keyword("as")) {
            let alias = toks.get(*i + 1).filter(|t| t.segment() || t.keyword("_") || t.text == "_").ok_or("a `use` renamed to nothing")?.text.clone();
            *i += 2;
            (alias, true)
        } else {
            (path.last().cloned().unwrap_or_default(), false)
        };
        out.push(Import { path: path.join("::"), name, renamed, glob: false });
        return Ok(());
    }
}

/// A file's imports, and the spans of their tokens.
type Imports = (Vec<Import>, Vec<(usize, usize)>);

/// Every `use` declaration of a source read by its tree, wherever it stands and however it opens
/// (`use ::std::..`, `use {std::..}`), with the span of its tokens so the inline reading passes over
/// them. A `use` this reading cannot follow is an error, not passed over.
fn imports(toks: &[Tok]) -> Result<Imports, String> {
    let (mut out, mut spans) = (Vec::new(), Vec::new());
    for (at, t) in toks.iter().enumerate() {
        if !t.keyword("use") {
            continue;
        }
        let mut i = at + 1;
        use_tree(toks, &mut i, &[], &mut out)?;
        if !toks.get(i).is_some_and(|t| t.is(";")) {
            return Err(format!("a `use` not ended by `;`: {:?}", toks.get(i)));
        }
        spans.push((at, i));
    }
    Ok((out, spans))
}

/// Every path a source writes outside its `use` declarations, by its segments: a segment, then `::`
/// and a segment, as long as they go (a leading `::` dropped, a keyword before it none of the path;
/// a turbofish, a group or a glob ends it).
fn runs(toks: &[Tok], skip: &[(usize, usize)]) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if let Some(&(_, end)) = skip.iter().find(|(a, _)| *a == i) {
            i = end + 1;
            continue;
        }
        if toks[i].segment() {
            let mut path = vec![toks[i].text.clone()];
            let mut j = i + 1;
            while j + 1 < toks.len() && toks[j].is("::") && toks[j + 1].segment() {
                path.push(toks[j + 1].text.clone());
                j += 2;
            }
            out.push(path);
            i = j;
            continue;
        }
        i += 1;
    }
    out
}

/// Every judged crate root a source names that the reading cannot follow: as a path's first segment
/// not followed at once by `::` and a segment or a group (renamed with `as`, passed to a macro
/// whole, spliced by one).
fn unfollowed_roots(toks: &[Tok]) -> Vec<String> {
    let mut out = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        let first = !(i >= 2 && toks[i - 1].is("::") && toks[i - 2].segment());
        if !(t.segment() && first && JUDGED_ROOTS.contains(&t.text.as_str())) {
            continue;
        }
        let follows = toks.get(i + 1).is_some_and(|n| n.is("::")) && toks.get(i + 2).is_some_and(|n| n.segment() || n.is("{"));
        if !follows {
            out.push(toks[i..(i + 3).min(toks.len())].iter().map(|t| t.text.as_str()).collect::<Vec<_>>().join(" "));
        }
    }
    out
}

/// A path read through the names a source imports: its first segment, a name the file imports,
/// read as the imported path; a path through `crate`, `self` or `super` read as well from each of
/// its segments that names, anywhere in the crate, an import of core's, portal's, std's or tokio's
/// (a re-export followed by its name, not by the compiler's resolution). The path itself is kept.
fn expand(path: &str, local: &BTreeMap<String, String>, wide: &BTreeMap<String, BTreeSet<String>>, depth: usize) -> BTreeSet<String> {
    let mut out = BTreeSet::from([path.to_string()]);
    if depth > 8 {
        return out;
    }
    let segs: Vec<&str> = path.split("::").collect();
    if let Some(full) = local.get(segs[0]).filter(|f| f.split("::").next() != Some(segs[0])) {
        let whole = [vec![full.as_str()], segs[1..].to_vec()].concat().join("::");
        out.extend(expand(&whole, local, wide, depth + 1));
    }
    if ["crate", "self", "super"].contains(&segs[0]) {
        for k in 1..segs.len() {
            for t in wide.get(segs[k]).into_iter().flatten() {
                let whole = [vec![t.as_str()], segs[k + 1..].to_vec()].concat().join("::");
                out.extend(expand(&whole, local, wide, depth + 1));
            }
        }
    }
    out
}

/// The reading of a crate's sources, each `(file, text)`: every path of core's, portal's, std's or
/// tokio's they name, imported or written inline, read through the names they import; and what the
/// reading refuses to follow (a glob, a judged path renamed, a root not followed, a `use` it cannot read).
struct Reading {
    named: Vec<(String, String)>,
    refused: Vec<String>,
}

fn read_sources(files: &[(String, String)]) -> Reading {
    let mut refused = Vec::new();
    let mut parsed = Vec::new();
    for (file, text) in files {
        let toks = lex(text);
        let (found, spans) = imports(&toks).unwrap_or_else(|e| {
            refused.push(format!("{file}: {e}"));
            (Vec::new(), Vec::new())
        });
        refused.extend(unfollowed_roots(&toks).into_iter().map(|r| format!("{file}: a root not followed: `{r}`")));
        let local: BTreeMap<String, String> = found.iter().filter(|i| !i.glob).map(|i| (i.name.clone(), i.path.clone())).collect();
        let inline = runs(&toks, &spans);
        parsed.push((file.clone(), found, local, inline));
    }
    // Every name imported anywhere from core, portal, std or tokio, followed until it holds still.
    let mut wide: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    loop {
        let before = wide.clone();
        for (_, found, local, _) in &parsed {
            for i in found.iter().filter(|i| !i.glob) {
                for e in expand(&i.path, local, &wide, 0).into_iter().filter(|e| judged(e)) {
                    wide.entry(i.name.clone()).or_default().insert(e);
                }
            }
        }
        if wide == before {
            break;
        }
    }
    let mut named = Vec::new();
    for (file, found, local, inline) in &parsed {
        for i in found {
            if i.glob {
                refused.push(format!("{file}: `{}` taken whole", i.path));
                continue;
            }
            let all = expand(&i.path, local, &wide, 0);
            if i.renamed && all.iter().any(|e| judged(e)) {
                refused.push(format!("{file}: `{}` renamed `{}`", i.path, i.name));
            }
            named.extend(all.into_iter().map(|e| (file.clone(), e)));
        }
        for r in inline.iter().filter(|r| r.len() >= 2) {
            named.extend(expand(&r.join("::"), local, &wide, 0).into_iter().map(|e| (file.clone(), e)));
        }
    }
    Reading { named, refused }
}

/// Whether a source's tokens hold `word`'s tokens in a row, `word` written with a space between
/// each (a name matched whole, never inside a longer one).
fn holds(toks: &[Tok], word: &str) -> bool {
    let w: Vec<&str> = word.split_whitespace().collect();
    toks.windows(w.len()).any(|win| win.iter().zip(&w).all(|(t, s)| t.kind != Kind::Lit && t.text == *s))
}

/// Every Rust file under `dir`, however deep.
/// The names of portal's members any of supervisão's tokens holds, reviewed: each a read of the
/// peer client (`snapshot`, `series`, `series_window`, `table_page`, `event_stream`, `next_event`,
/// `instance`, a field of their answers: `as_served`, `is_running`, `last_ms`, `downsampled`, ...),
/// the instance opened and joined (`open`, a joined instance's `client`, `instance` and
/// `started_here`, `with_timeout`), the pass-through (`forward`, its answer's `headers` and
/// `next_piece`: the page's own request passed as it came, the one way a write reaches the
/// instance, whose switch alone decides it), a path already judged by the reading above
/// (`load_file`, `compile`, `record_file`, `session_store_file`, ...), or a name portal shares with
/// std, tokio, a crate or supervisão's own code (`send`, `spawn`, `new`, `format`, `list`, `of`,
/// `width`, `start`, `stop`, `live`, `subscribe`, `handles`, `row`, `whole`, ...), which
/// this reading cannot tell apart (the peer client's channel `send` among them: the broadcast
/// channel's `send` is the feed's own, a limit the clause states): portal's search over logs at
/// rest (C-094) named its fields `end`, `errors`, `events` and `matches`, which supervisão holds as a
/// span's end of its own, tokio's `errors` module, its feed's own `events` and std's `matches!`,
/// and calls nothing of that search; the supervisão file's reader reads the files a session would
/// open (C-048), a project's `recording`, and calls std's `path::absolute`, a name portal declares
/// too. The peer client's writers and its switch (`tag_write`, `arm`, `join_as`, its `sql`) are
/// refused by name above.
const PORTAL_MEMBERS: &[&str] = &[
    "absolute", "address", "as_served", "as_str", "bytes", "channels", "check", "client",
    "columns", "compile", "count", "data_type", "dir", "downsample", "downsampled", "end", "error",
    "errors", "event_stream", "events", "extract", "feed", "file", "file_name", "files", "format",
    "forward", "fresh", "from", "from_ms", "get", "handles", "headers", "health", "id", "idx",
    "index_ms", "instance", "is_running", "key", "keyed", "keys", "kind", "last_index_ms", "last_ms",
    "last_value", "len", "limit", "line", "list", "live", "load", "load_file", "logs", "matches",
    "message", "mode", "name", "names", "new", "next_event", "next_piece", "of", "offset", "opc",
    "open", "parse_type", "path", "pattern", "points", "record_file", "recording", "remove", "router",
    "row", "rows", "rules", "samples", "scope", "send", "series", "series_window", "serve", "server",
    "session_store_file", "snapshot", "source", "source_id", "sources", "spawn", "spec", "start",
    "started_here", "state", "status", "stop", "store", "store_now_ms", "subscribe", "table",
    "table_of", "table_page", "tables", "tag", "tags", "text", "to", "to_ms", "toml", "total", "ty",
    "types", "value", "values", "whole", "width", "with_timeout", "writable", "writes_armed", "y",
];

/// Every public function and public field portal declares, by name, read from its own sources as
/// the Rust lexer reads them, however they are spelled across lines: a `pub` (not `pub(..)`), then
/// any of `const`, `async`, `unsafe` and `extern "abi"`, then `fn` NAME; a `pub` NAME `:` (a field);
/// and every `fn` NAME in a `pub trait`'s body (a method its values answer to).
fn portal_members() -> BTreeSet<String> {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../veredas-portal/src");
    let mut out = BTreeSet::new();
    for path in rust_files(&src) {
        out.extend(public_members(&lex(&std::fs::read_to_string(&path).unwrap())));
    }
    out
}

fn public_members(toks: &[Tok]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for i in 0..toks.len() {
        if !toks[i].keyword("pub") || toks.get(i + 1).is_some_and(|t| t.is("(")) {
            continue;
        }
        let mut j = i + 1;
        while toks.get(j).is_some_and(|t| t.keyword("const") || t.keyword("async") || t.keyword("unsafe") || t.keyword("extern") || t.kind == Kind::Lit) {
            j += 1;
        }
        let qualified = j > i + 1;
        match toks.get(j) {
            Some(t) if t.keyword("fn") => out.extend(toks.get(j + 1).filter(|n| n.segment()).map(|n| n.text.clone())),
            Some(t) if !qualified && t.segment() && toks.get(j + 1).is_some_and(|n| n.is(":")) => {
                out.insert(t.text.clone());
            }
            Some(t) if t.keyword("trait") => {
                let Some(open) = (j..toks.len()).find(|k| toks[*k].is("{")) else { continue };
                let mut depth = 0;
                for k in open..toks.len() {
                    if toks[k].is("{") {
                        depth += 1;
                    } else if toks[k].is("}") {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    } else if depth == 1 && toks[k].keyword("fn") {
                        out.extend(toks.get(k + 1).filter(|n| n.segment()).map(|n| n.text.clone()));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Every name a source's tokens hold as a path's segment (a method called or a field read after a
/// `.`, a function through a qualified path, a field in a struct's pattern, a variable): every way
/// a name of portal's could be reached, and supervisão's own names alike, which this reading cannot
/// tell from them.
fn names_held(toks: &[Tok]) -> BTreeSet<String> {
    toks.iter().filter(|t| t.segment()).map(|t| t.text.clone()).collect()
}

fn rust_files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(rust_files(&path));
        } else {
            out.push(path);
        }
    }
    out
}

#[test]
fn a_write_is_refused_on_the_wire_while_the_switch_is_off_and_lands_once_it_is_armed() {
    let dir = tempfile::tempdir().unwrap();
    let bench = plant_with(&dir.path().join("bench"), AUX);
    let ns = bench.server("plc").unwrap().namespace;
    let aux_ns = bench.server("aux").unwrap().namespace;
    let path = write_example(dir.path(), &with_aux(live_example(&bench, false), &bench));
    std::fs::write(dir.path().join("loop/sorts.log"), "").unwrap();
    // The project supervisão loads is portal's reading of the file, every OPC tag and whether a
    // rule marks it writable as the file says: supervisão widens no whitelist on its way in.
    let tags_of = |opc: &[veredas_portal::opc::OpcSourceConfig]| opc.iter().flat_map(|s| s.rules.iter().flat_map(move |r| r.tags.iter().map(move |t| (s.source_id.clone(), t.node_id.clone(), t.writable)))).collect::<Vec<_>>();
    let file_project = veredas_portal::project::load_file(&dir.path().join("loop/project.toml")).unwrap();
    let loaded = config::load_file(&path).unwrap();
    assert_eq!(tags_of(&loaded.sessions[0].project.opc), tags_of(&file_project.opc), "the project as supervisão loads it");
    let unwritable: Vec<(String, String)> = tags_of(&file_project.opc).into_iter().filter(|(_, _, w)| !w).map(|(s, n, _)| (s, n)).collect();
    assert!(unwritable.len() >= 4 && unwritable.iter().all(|(s, _)| s == "plc"), "{unwritable:?}");
    let host = Host::start(joined(&path)).unwrap();
    let mut loop_switch = Switch::of(&host, "loop");
    let addr = host.addr();

    // The writes the binding offers, as the page reads them, and the switch the feed shows.
    let (_, b) = get(addr, "/s/loop/binding");
    let actions = b["objects"].as_array().unwrap().iter().find(|o| o["id"] == "outlet-3").unwrap()["actions"].clone();
    assert_eq!(actions, json!([
        { "label": "Release", "source": "plc", "tag": format!("ns={ns};s=release3"), "value": "7" },
        { "label": "Hold", "source": "aux", "tag": format!("ns={aux_ns};s=hold3"), "value": "3" },
    ]));
    let action = actions[0].clone();
    assert!(wait(Duration::from_secs(20), || {
        let s = get(addr, "/s/loop/objects.json").1;
        s["session"]["writes_armed"] == json!(false) && s["session"]["health"]["plc"]["state"] == json!("live") && s["session"]["health"]["aux"]["state"] == json!("live")
    }));
    let body = json!({ "source": action["source"], "tag": action["tag"], "value": action["value"] });

    // Off: refused by the switch, on the wire, through supervisão's address; nothing at the plant.
    assert_eq!(release(&bench), "0");
    assert_eq!(post(addr, "/s/loop/portal/api/opc/write", &body), (403, json!({ "error": "writes are turned off for this project" })));
    assert_eq!(post(addr, "/s/loop/portal/api/channels/send", &json!({ "source": "plc", "message": "x" })), (403, json!({ "error": "writes are turned off for this project" })));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(release(&bench), "0", "nothing reached the plant");

    // Armed by another member of the instance holding the switch: the same post lands, seen by
    // the plant; the feed shows the switch.
    loop_switch.set(true);
    assert!(wait(Duration::from_secs(10), || get(addr, "/s/loop/objects.json").1["session"]["writes_armed"] == json!(true)));
    let (status, v) = post(addr, "/s/loop/portal/api/opc/write", &body);
    assert_eq!((status, v["ok"].clone()), (200, json!(true)), "{v}");
    assert!(wait(Duration::from_secs(10), || release(&bench) == "7"), "{}", release(&bench));
    // Armed, the whitelist still holds: every tag of every rule the file leaves unwritable (portal's
    // own reading of it, on both sources), and a node no rule names, refused by name.
    let nowhere = ("plc".to_string(), format!("ns={ns};s=nowhere"));
    for (source, tag) in unwritable.iter().chain([&nowhere]) {
        assert_eq!(post(addr, "/s/loop/portal/api/opc/write", &json!({ "source": source, "tag": tag, "value": "9" })), (403, json!({ "error": format!("`{source}` / `{tag}` is not a writable tag in this session") })), "{source} {tag}");
    }
    // Disarmed again: refused again, the plant keeps what it had.
    loop_switch.set(false);
    bench.server("plc").unwrap().set("release3", 0);
    assert!(wait(Duration::from_secs(10), || release(&bench) == "0"));
    assert_eq!(post(addr, "/s/loop/portal/api/opc/write", &body).0, 403);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(release(&bench), "0");

    // Supervisão's code reaches no write handle and no switch: the library and the executable
    // name none of portal's write paths, and the page posts to portal's route alone.
    // Nor does it decide the switch's start position (portal keeps it crate-private), start a
    // worker of its own, or hide code from this reading (no file pulled in by path, no build
    // script).
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    assert!(!root.join("build.rs").exists() && !std::fs::read_to_string(root.join("Cargo.toml")).unwrap().contains("build ="), "no build script writes code this reading cannot see");
    // No foreign function either (the C runtime's `system` and `fopen` name no path this reading
    // judges): both crate roots forbid unsafe code, so the compiler refuses one.
    for crate_root in ["src/lib.rs", "src/main.rs"] {
        let text = std::fs::read_to_string(root.join(crate_root)).unwrap();
        assert!(text.lines().any(|l| l.trim() == "#![forbid(unsafe_code)]"), "{crate_root} forbids unsafe code");
    }
    let files = rust_files(&root.join("src"));
    assert!(files.len() >= 8, "{files:?}");
    // Every source read as the Rust lexer reads it: a raw identifier is its name, a comment is
    // nothing, so no spelling of a word hides it.
    let sources: Vec<(String, String)> = files.iter().map(|p| (p.file_name().unwrap().to_string_lossy().to_string(), std::fs::read_to_string(p).unwrap())).collect();
    let mut listeners = 0;
    for (file, text) in &sources {
        let toks = lex(text);
        for word in [
            "write_tags", "opc_handle", "channel_handle", "set_writes_armed", "WriteGate", ". gate", "live . opc", "live . channels",
            "writes_armed =", "writes_armed | =", "writes_armed :", "channel :: spawn", "worker :: spawn", "include !", "# [ path",
            // No socket but its own listener, no file written, no program run.
            "TcpStream", "TcpSocket", "UdpSocket", "UnixStream", "UnixListener", "UnixDatagram", "fs :: write", "File :: create", "fs :: OpenOptions", "File :: options", "fs :: copy", "fs :: rename", "Command :: new",
            // No crate brought in by `extern`, no macro of its own (it could splice a path), no
            // foreign function and no unsafe code.
            "extern", "macro_rules !", "unsafe",
            // None of the methods of portal's store that write a file (reached as methods of the
            // session's `store`, they name no path this reading judges).
            "save_to", "export_table_csv", "export_all_csv", "append_wide", "append_samples",
            // None of the peer client's writers, its switch, a membership of its own or its SQL:
            // the host joins once, through `shared::open`, and never arms.
            "tag_write", "join_as", ". arm", ". sql",
        ] {
            assert!(!holds(&toks, word), "{file} names `{word}`");
        }
        // An `OpenOptions` named only as portal's (`shared::OpenOptions`, the instance's opening),
        // never std's however it is reached.
        for (i, t) in toks.iter().enumerate() {
            if t.kind != Kind::Lit && t.text == "OpenOptions" {
                assert!(i >= 2 && toks[i - 1].is("::") && toks[i - 2].text == "shared", "{file} names an `OpenOptions` not portal's `shared::OpenOptions`");
            }
        }
        // The write routes named once each, in the pass-through's list (`host::PASSED`): the host
        // names them to pass the page's own requests, never to post one of its own.
        for route in ["/api/opc/write", "/api/channels/send"] {
            let named = toks.iter().filter(|t| t.kind == Kind::Lit && t.text.contains(route)).count();
            assert_eq!(named, usize::from(file == "host.rs"), "{file} names `{route}`");
        }
        if file == "host.rs" {
            let passed = &text[text.find("pub const PASSED").expect("the pass-through's list")..];
            let passed = &passed[..passed.find("];").unwrap()];
            assert!(passed.contains("(\"POST\", \"/api/opc/write\")") && passed.contains("(\"POST\", \"/api/channels/send\")"), "the write routes in the pass-through's list");
        }
        // One request passed to the instance, the pass-through's own: `forward` called once.
        assert_eq!(toks.windows(2).filter(|w| w[0].is(".") && w[1].text == "forward").count(), usize::from(file == "host.rs"), "{file}: a request forwarded other than the pass-through's");
        listeners += toks.iter().filter(|t| t.segment() && t.text == "TcpListener").count();
    }
    assert_eq!(listeners, 1, "one listener, the host's own");
    let reading = read_sources(&sources);
    assert!(reading.refused.is_empty(), "the reading cannot follow: {:?}", reading.refused);
    let named = reading.named;
    // Every crate root the sources can name: the keys of the manifest's dependency tables (a
    // target's included; a dependency renamed is named by its key) and Rust's `std` and `core`
    // (`alloc` and every other would take an `extern crate`, refused above). Each is judged path by
    // path or reviewed whole; a root neither is refused.
    let manifest: toml::Value = toml::from_str(&std::fs::read_to_string(root.join("Cargo.toml")).unwrap()).unwrap();
    let mut roots: BTreeSet<String> = ["std", "core"].map(String::from).into();
    let targets = manifest.get("target").and_then(|t| t.as_table()).into_iter().flat_map(|t| t.values().map(|v| v.get("dependencies")));
    for table in std::iter::once(manifest.get("dependencies")).chain(targets).flatten() {
        roots.extend(table.as_table().unwrap().keys().map(|k| k.replace('-', "_")));
    }
    let known: BTreeSet<String> = JUDGED_ROOTS.iter().chain(REVIEWED_ROOTS).map(|s| s.to_string()).collect();
    assert_eq!(roots, known, "every crate root the sources can name, judged or reviewed");
    // What supervisão reaches of portal through the values it holds (a session, its live state, its
    // store, a project) names no path; it is read by name instead, against portal's own list of
    // public functions and fields (read by the lexer from portal's sources): every name of that
    // list any of supervisão's tokens holds (after a `.`, through a qualified path, in a struct's
    // pattern, or as a name of supervisão's own that this reading cannot tell from it) is one
    // reviewed here, and any other (a writer such as `validate_definition`, `save_to`,
    // `set_writes_armed` or `list_tables` among them) is refused. A name portal shares with a std
    // or tokio member supervisão calls, or with a name of supervisão's own, is judged by its name
    // alone (the clause states the limit).
    let members = portal_members();
    assert!(["validate_definition", "save_to", "set_writes_armed", "query_rows", "store", "list_tables"].iter().all(|m| members.contains(*m)), "portal's list read: {} names", members.len());
    let mut reached = BTreeSet::new();
    for (_, text) in &sources {
        reached.extend(names_held(&lex(text)).into_iter().filter(|n| members.contains(n)));
    }
    let unreviewed: Vec<&String> = reached.iter().filter(|n| !PORTAL_MEMBERS.contains(&n.as_str())).collect();
    assert!(unreviewed.is_empty(), "portal members reached beyond the reviewed ones: {unreviewed:?}");
    let stale: Vec<&&str> = PORTAL_MEMBERS.iter().filter(|n| !reached.contains(**n)).collect();
    assert!(stale.is_empty(), "reviewed names no longer reached: {stale:?}");
    // The reading itself: every way a name is reached, a raw one by its name; portal's list read
    // whatever the spelling (a `pub` alone on its line, a one-line struct, a trait's methods).
    let held = names_held(&lex("live.store.query_rows(t, &q); let n = 1.5; <Live>::opc_spec(&l, \"plc\"); let Live { frames, vitals, .. } = &*l; v.r#list_tables(); w.0"));
    assert!(["store", "query_rows", "opc_spec", "frames", "vitals", "list_tables"].iter().all(|n| held.contains(*n)), "{held:?}");
    let spelled = public_members(&lex("pub\nfn list_tables(&self) {}\npub struct S { pub a: u8, #[serde(default)] pub b: u8 }\npub(crate) fn hidden() {}\npub const K: u8 = 1;\npub trait T { fn start(&self); }\npub async unsafe extern \"C\" fn odd() {}"));
    assert_eq!(spelled, ["a", "b", "list_tables", "odd", "start"].into_iter().map(String::from).collect());
    let outside: Vec<&(String, String)> = named.iter().filter(|(_, p)| judged(p) && !ALLOWED.contains(&p.as_str())).collect();
    assert!(outside.is_empty(), "named outside what supervisão reads with: {outside:?}");
    // The reading itself: what the sources name today, every allowed path seen at least once; a
    // `use` tree, an inline path and a module's item each read whole.
    for p in ALLOWED {
        assert!(named.iter().any(|(_, n)| n == p), "{p} never seen: {named:?}");
    }
    let one = |text: &str| read_sources(&[("probe".to_string(), text.to_string())]);
    let judged_of = |r: Reading| {
        let mut got: Vec<String> = r.named.into_iter().map(|(_, p)| p).filter(|p| judged(p) && !ALLOWED.contains(&p.as_str())).collect();
        got.sort();
        got.dedup();
        got
    };
    let probe = "use veredas_portal::{project::{self, Project}, session::Live};\nlet x = veredas_core::schema::check(t);\nlet p = project::load(t, b);\nuse veredas_core::telegram;";
    let mut got: Vec<String> = one(probe).named.into_iter().map(|(_, p)| p).filter(|p| judged(p)).collect();
    got.sort();
    got.dedup();
    assert_eq!(got, ["veredas_core::schema::check", "veredas_core::telegram", "veredas_portal::project", "veredas_portal::project::Project", "veredas_portal::project::load", "veredas_portal::session::Live"]);
    // A file written or a program run however it is spelled is a path outside: an `OpenOptions`
    // reached through `File::options`, a write through the trait's own path or a qualified one, a
    // module imported whole, a path broken across lines with spaces or a comment inside it, raw
    // identifiers, a path after a keyword, and a module another file imports followed through it.
    let escapes = "let mut f = std::fs::File::options().write(true).open(p)?;\nstd::io::Write::write_all(&mut f, b)?;\nuse std::fs;\nfs::write(p, b);\nlet c = std :: process\n  :: Command::new(\"cmd\");\nstd::r#fs::r#write(p, b);\nlet g = std::/**/fs::rename(a, b);\nif ::std::fs::copy(a, b).is_ok() {}\n<f as std::io::Write>::flush(&mut f);\nuse crate::shared::io;\nio::Write::write_all(&mut f, b);";
    let r = read_sources(&[("probe".to_string(), escapes.to_string()), ("shared".to_string(), "pub(crate) use std::io;".to_string())]);
    assert!(r.refused.is_empty(), "{:?}", r.refused);
    assert_eq!(judged_of(r), ["std::fs", "std::fs::File::options", "std::fs::copy", "std::fs::rename", "std::fs::write", "std::io::Write::write_all", "std::process::Command::new"]);
    // And what the reading cannot follow is refused, not passed over: a root renamed or passed to a
    // macro whole or spliced by one, a judged path renamed in a tree however it opens, a glob; a
    // doc comment naming the runtime is no code.
    let hidden = "use std as sd;\nsd::fs::File::options();\nuse {std::{fs as disk}};\nuse ::std::process::{Command as Run};\nuse super::*;\nmacro_rules! sx { ($($r:tt)*) => { std::$($r)* } }\nm!(tokio);\n/// on the current tokio runtime\nfn f() {}";
    assert_eq!(one(hidden).refused, [
        "probe: a root not followed: `std as sd`", "probe: a root not followed: `std :: $`", "probe: a root not followed: `tokio ) ;`",
        "probe: `std::fs` renamed `disk`", "probe: `std::process::Command` renamed `Run`", "probe: `super::*` taken whole",
    ]);
    assert_eq!(one("fn f() -> impl Sized + use<'a> {}").refused, ["probe: a `use` tree read to `<`"]);
    // The banned words are read as tokens too: a raw identifier is its name, a longer name is not.
    let raw = lex("std::r#fs::r#write(p, b); r#Command::r#new(x); let included = 1;");
    assert!(holds(&raw, "fs :: write") && holds(&raw, "Command :: new") && !holds(&raw, "include !"));
    let bundle = veredas_supervisao::web::APP_JS;
    assert_eq!(bundle.matches("/api/opc/write").count(), 1, "the page posts to one route");
    assert!(bundle.contains("/portal/api/opc/write") && !bundle.contains("/api/channels/send"), "the route is portal's own");
    assert_eq!(bundle.matches("method:\"POST\"").count() + bundle.matches("method: \"POST\"").count(), 1, "one POST in the page");

    // Supervisão's own routes take no write: every one its host declares, read from host.rs's
    // tokens (a literal path, at the root before its loop over the sessions or under a session in
    // it, `{index}` read as 0; the session's page by its name, with and without its slash, the two
    // routes it writes from the session's name).
    let host_toks = lex(&std::fs::read_to_string(root.join("src/host.rs")).unwrap());
    let split = (0..host_toks.len()).find(|i| host_toks[*i].keyword("for") && host_toks.get(i + 1).is_some_and(|t| t.text == "app") && host_toks.get(i + 3).is_some_and(|t| t.text == "apps")).expect("the host's loop over its sessions");
    let mut own_routes: Vec<String> = Vec::new();
    let mut written = 0;
    for i in 0..host_toks.len().saturating_sub(3) {
        if !(host_toks[i].is(".") && host_toks[i + 1].text == "route" && host_toks[i + 2].is("(")) {
            continue;
        }
        let arg = &host_toks[i + 3];
        if arg.kind == Kind::Lit {
            let literal = arg.text.trim_matches('"').replace("{index}", "0");
            own_routes.push(if i < split { literal } else { format!("/s/loop{literal}") });
        } else {
            written += 1;
        }
    }
    assert_eq!(written, 2, "the session's page, by its name with and without its slash");
    // The pass-through's one route, apart: under a session, every method handed to `pass`, which
    // passes the requests of its list alone (`PASSED`, swept below).
    let at = own_routes.iter().position(|r| r == "/s/loop/portal/{*rest}").expect("the pass-through's route");
    own_routes.remove(at);
    let texts: Vec<&str> = host_toks.iter().map(|t| t.text.as_str()).collect();
    let pass_route = [".", "route", "(", "\"/portal/{*rest}\"", ",", "any", "(", "pass", ")", ")"];
    assert_eq!(texts.windows(pass_route.len()).filter(|w| *w == pass_route).count(), 1, "the pass-through's route, every method to `pass`");
    assert_eq!(texts.windows(3).filter(|w| *w == ["any", "(", "pass"]).count(), 1, "`pass` handed to one route");
    own_routes.extend(["/s/loop".to_string(), "/s/loop/".to_string()]);
    own_routes.sort();
    let swept = ["/", "/assets/app.js", "/assets/app.css", "/api/sessions", "/s/loop", "/s/loop/", "/s/loop/binding", "/s/loop/objects", "/s/loop/objects.json", "/s/loop/dashboard/0", "/s/loop/layout.svg"];
    let mut sorted = swept.to_vec();
    sorted.sort();
    assert_eq!(own_routes, sorted, "every route of supervisão's own swept");
    // Nor is a route declared any other way: every method axum's `Router` has (its own source, the
    // version cargo resolves) called anywhere in supervisão's sources, counted, against the calls
    // reviewed here (the routes swept above and the pass-through's, the one nest: a session's own
    // routes under its name, the one 404, the state); a `route_service`, a `merge`, a
    // `nest_service` or a fallback service added is refused until it is reviewed and swept; and the one
    // layer (every answer marked `nosniff`, Q23), its argument and the function it maps answers with
    // held token for token.
    let meta: serde_json::Value = serde_json::from_slice(&std::process::Command::new(env!("CARGO")).args(["metadata", "--format-version", "1", "--manifest-path"]).arg(root.join("Cargo.toml")).output().unwrap().stdout).unwrap();
    let axum_dir = meta["packages"].as_array().unwrap().iter().filter(|p| p["name"] == "axum").map(|p| std::path::PathBuf::from(p["manifest_path"].as_str().unwrap()).parent().unwrap().to_path_buf()).collect::<Vec<_>>();
    assert_eq!(axum_dir.len(), 1, "one axum");
    let router_src = std::fs::read_to_string(axum_dir[0].join("src/routing/mod.rs")).unwrap();
    let router_methods: BTreeSet<String> = public_members(&lex(&router_src));
    assert!(["route", "route_service", "nest", "nest_service", "merge", "fallback", "fallback_service", "method_not_allowed_fallback"].iter().all(|m| router_methods.contains(*m)), "axum's Router read: {router_methods:?}");
    let mut calls: BTreeMap<String, usize> = BTreeMap::new();
    let mut nests: Vec<String> = Vec::new();
    let mut fallbacks: Vec<String> = Vec::new();
    let mut layers: Vec<String> = Vec::new();
    for (_, text) in &sources {
        let toks = lex(text);
        for i in 0..toks.len().saturating_sub(2) {
            // After a `.` or a `::` (a method call, a path call such as `Router::route(r, ..)`, a
            // method taken as a value), whatever follows; `new` alone apart (every type has one).
            if (toks[i].is(".") || toks[i].is("::")) && toks[i + 1].text != "new" && router_methods.contains(&toks[i + 1].text) {
                *calls.entry(toks[i + 1].text.clone()).or_default() += 1;
                if toks[i + 1].text == "nest" {
                    nests.push(toks[i + 3..(i + 8).min(toks.len())].iter().map(|t| t.text.as_str()).collect::<Vec<_>>().join(" "));
                }
                // A fallback's and a layer's whole argument, to its closing parenthesis.
                if (toks[i + 1].text == "fallback" || toks[i + 1].text == "layer") && toks.get(i + 2).is_some_and(|t| t.is("(")) {
                    let mut depth = 0;
                    let mut end = i + 2;
                    for (j, tok) in toks.iter().enumerate().skip(i + 2) {
                        if tok.is("(") {
                            depth += 1;
                        } else if tok.is(")") {
                            depth -= 1;
                            if depth == 0 {
                                end = j;
                                break;
                            }
                        }
                    }
                    let arg = toks[i + 3..end].iter().map(|t| t.text.as_str()).collect::<Vec<_>>().join(" ");
                    if toks[i + 1].text == "fallback" { fallbacks.push(arg) } else { layers.push(arg) }
                }
            }
        }
    }
    let reviewed: BTreeMap<String, usize> = [("fallback", 1), ("layer", 1), ("nest", 1), ("route", own_routes.len() - 2 + written + 1), ("with_state", 1)].into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    assert_eq!(calls, reviewed, "every call of axum's Router methods in supervisão's sources, reviewed");
    assert_eq!(nests, ["& base , session )"], "a session's own routes under its name");
    // The one fallback as reviewed, whole: it takes the path alone and answers that nothing is
    // served there, whatever the method (no write, no other answer).
    let reviewed_fallback = lex(r#"|uri: axum::http::Uri| async move { not_found(format!("nothing is served at {}", uri.path())) }"#).iter().map(|t| t.text.clone()).collect::<Vec<_>>().join(" ");
    assert_eq!(fallbacks, [reviewed_fallback], "the fallback, token for token");
    // The one layer as reviewed: it maps every answer, adding a header alone (no route, no write).
    let tokens = |s: &str| lex(s).iter().map(|t| t.text.clone()).collect::<Vec<_>>().join(" ");
    assert_eq!(layers, [tokens("axum::middleware::map_response(nosniff)")], "the layer, token for token");
    let host_src = &sources.iter().find(|(f, _)| f.ends_with("host.rs")).unwrap().1;
    let at = host_src.find("async fn nosniff(").unwrap();
    let mapper = &host_src[at..at + host_src[at..].find("\n}").unwrap() + 2];
    let reviewed_mapper = r#"async fn nosniff(mut r: Response) -> Response {
    r.headers_mut().insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    r
}"#;
    assert_eq!(tokens(mapper), tokens(reviewed_mapper), "the function the layer maps answers with, token for token");
    for p in swept {
        for method in ["POST", "PUT", "DELETE", "PATCH"] {
            let (status, _, _) = http(addr, method, p, Some(&body.to_string()));
            assert_eq!(status, 405, "{method} {p}");
        }
        // Nor does a read move the switch (the object stream never ends; it is read elsewhere).
        if p != "/s/loop/objects" {
            let _ = http(addr, "GET", p, None);
        }
    }
    // A path no route declares answers 404 to every method: the one fallback takes no write.
    for p in ["/nothing", "/s/loop/nothing", "/api/nothing", "/s/nope/binding"] {
        for method in ["POST", "PUT", "DELETE", "PATCH"] {
            let (status, _, _) = http(addr, method, p, Some(&body.to_string()));
            assert_eq!(status, 404, "{method} {p}");
        }
    }
    // Under the pass-through, what its list does not hold is never passed: the instance's own
    // routes (its members, its switch, its SQL) and any other path, 404 to every method; a read it
    // passes, 405 to every write method, `GET` its one method; a write it passes, 405 to every
    // other, `POST` its one (the instance's switch answers the post itself, above and below).
    for p in ["/s/loop/portal/api/arming", "/s/loop/portal/api/members", "/s/loop/portal/api/instance", "/s/loop/portal/api/sql", "/s/loop/portal/api/nothing", "/s/loop/portal/", "/s/loop/portal/api/opc/write/x"] {
        for method in ["GET", "POST", "PUT", "DELETE", "PATCH"] {
            let (status, _, _) = http(addr, method, p, Some(&body.to_string()));
            assert_eq!(status, 404, "{method} {p}");
        }
    }
    for (passed_method, passed) in veredas_supervisao::host::PASSED {
        let p = format!("/s/loop/portal{passed}");
        for method in ["GET", "POST", "PUT", "DELETE", "PATCH"].into_iter().filter(|m| *m != passed_method) {
            let (status, head, _) = http(addr, method, &p, Some(&body.to_string()));
            assert_eq!(status, 405, "{method} {p}");
            assert!(head.to_ascii_lowercase().contains(&format!("\r\nallow: {}\r\n", passed_method.to_ascii_lowercase())), "{method} {p}: {head}");
        }
    }
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(get(addr, "/s/loop/objects.json").1["session"]["writes_armed"], json!(false), "no route of supervisão's armed the switch");
    assert_eq!(post(addr, "/s/loop/portal/api/opc/write", &body).0, 403);

    // The page itself, run in a headless browser: the offered write is a button, disabled while
    // the switch is off; pressed anyway (the page's own handler, the button re-enabled by hand),
    // its post is refused on the wire and the plant keeps its value; enabled once the switch is
    // armed, pressed and confirmed, it lands at the plant; asked and not confirmed, nothing is
    // sent; the other action pressed, its own value lands at its own controller and the first
    // tag keeps what it had; disarmed, disabled again. Every question asked and every body posted
    // is the binding's action, the one pressed.
    let mut page = Browser::watched(&format!("http://{addr}/s/loop/"));
    page.wait_for(r#"document.getElementById("outlet-3") !== null && document.getElementById("outlet-3").classList.contains("sv-obj")"#, Duration::from_secs(20));
    // Two parcels on the loop, keys of the tracked marker: its clones drawn, each selectable.
    let now = store_now();
    append(&dir.path().join("loop/sorts.log"), &[format!("{} POS item=A1 at=10", stamp(now)), format!("{} POS item=B2 at=50", stamp(now))]);
    page.wait_for(r#"document.querySelectorAll('svg.plant [data-object="tracked"][data-key]').length === 2 || null"#, Duration::from_secs(20));
    page.eval(r#"(() => { window.asked = []; window.answer = true; window.confirm = (m) => { window.asked.push(m); return window.answer; }; return true; })()"#);
    page.eval(r#"document.getElementById("outlet-3").dispatchEvent(new MouseEvent("click", { bubbles: true }))"#);
    const BUTTON: &str = r#"(() => { const b = document.querySelector('.side .actions button[data-action="Release"]'); return b ? { disabled: b.disabled, gate: document.querySelector(".side .gate-note").textContent, note: document.querySelector('.side .write-note [data-action="Release"]')?.textContent ?? "" } : null; })()"#;
    let b = page.wait_for(&format!("(() => {{ const b = {BUTTON}; return b && b.gate !== '' ? b : null; }})()"), Duration::from_secs(20));
    assert_eq!(b, json!({ "disabled": true, "gate": "Writes go through portal. Its write switch is off.", "note": "" }));
    const BUTTONS: &str = r#"[...document.querySelectorAll(".side .actions button")].map((b) => [b.dataset.action, b.disabled, b.classList.contains("gated")])"#;
    assert_eq!(page.eval(BUTTONS), json!([["Release", true, true], ["Hold", true, true]]), "both offered, both off and shown gated while the switch is off");
    page.eval(r#"(() => { window.answer = true; const b = document.querySelector('.side .actions button[data-action="Release"]'); b.click(); return b.disabled; })()"#);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(page.eval(BUTTON)["note"], json!(""), "a disabled button sends nothing");
    page.eval(r#"(() => { const b = document.querySelector('.side .actions button[data-action="Release"]'); window.__freed = []; window.__freedDone = false; const rec = () => window.__freed.push([b.disabled, b.classList.contains("gated")]); const o = new MutationObserver(rec); b.disabled = false; b.click(); o.observe(b, { attributes: true, attributeFilter: ["data-busy", "disabled"] }); setTimeout(() => { o.disconnect(); rec(); window.__freedDone = true; }, 1500); return true; })()"#);
    let b = page.wait_for(&format!("(() => {{ const b = {BUTTON}; return b && b.note !== '' ? b : null; }})()"), Duration::from_secs(10));
    assert_eq!(b["note"], json!("Release: refused, 403: writes are turned off for this project"));
    // Freed by its answer while the switch is off, watched from the press until past the next
    // status (an observer of its `data-busy` and `disabled`, a second and a half): off and shown
    // gated at every change and at the end.
    let freed = page.wait_for("window.__freedDone ? window.__freed : null", Duration::from_secs(10));
    assert!(freed.as_array().is_some_and(|f| f.len() >= 2 && f.iter().all(|r| r == &json!([true, true]))), "the button freed while the switch is off, as it stood at each change: {freed}");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(release(&bench), "0", "nothing reached the plant");
    loop_switch.set(true);
    let b = page.wait_for(&format!("(() => {{ const b = {BUTTON}; return b && !b.disabled ? b : null; }})()"), Duration::from_secs(10));
    assert_eq!(b["gate"], json!("Writes go through portal. Its write switch is on."));
    assert_eq!(page.eval(BUTTONS), json!([["Release", false, true], ["Hold", false, true]]), "both on while it is on, shown gated");
    page.eval(r#"(() => { window.answer = false; document.querySelector('.side .actions button[data-action="Release"]').click(); return true; })()"#);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!((page.eval(BUTTON)["note"].clone(), release(&bench)), (json!("Release: refused, 403: writes are turned off for this project"), "0".to_string()), "not confirmed, nothing sent");
    page.eval(r#"(() => { window.answer = true; document.querySelector('.side .actions button[data-action="Release"]').click(); return true; })()"#);
    let b = page.wait_for(&format!("(() => {{ const b = {BUTTON}; return b && b.note.startsWith('Release: written') ? b : null; }})()"), Duration::from_secs(10));
    assert!(wait(Duration::from_secs(10), || release(&bench) == "7"), "the page's write landed: {b}");
    assert_eq!(hold(&bench), "0", "and nothing else");
    bench.server("plc").unwrap().set("release3", 0);
    assert!(wait(Duration::from_secs(10), || release(&bench) == "0"));
    page.eval(r#"(() => { window.answer = true; document.querySelector('.side .actions button[data-action="Hold"]').click(); return true; })()"#);
    page.wait_for(r#"(document.querySelector('.side .write-note [data-action="Hold"]')?.textContent ?? "").startsWith("Hold: written") || null"#, Duration::from_secs(10));
    // Both answers said under the object, one line each, in its actions' order: the hold's never
    // overtakes the release's.
    let lines = page.eval(LINES);
    assert!(lines[0][0] == json!("Release") && lines[0][1].as_str().unwrap().starts_with("Release: written") && lines[1][0] == json!("Hold") && lines[1][1].as_str().unwrap().starts_with("Hold: written") && lines.as_array().unwrap().len() == 2, "each action's answer in its own line: {lines}");
    assert!(wait(Duration::from_secs(10), || hold(&bench) == "3"), "the hold landed at its own controller: {}", hold(&bench));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(release(&bench), "0", "the hold wrote nothing to the release");
    let (release_asked, hold_asked) = (format!("Write 7 to ns={ns};s=release3 of plc?"), format!("Write 3 to ns={aux_ns};s=hold3 of aux?"));
    assert_eq!(page.eval("window.asked"), json!([release_asked, release_asked, release_asked, hold_asked]), "the refused press, the one not confirmed, the one that landed, the hold");
    let sent: Vec<(String, serde_json::Value)> = page.posts().into_iter().map(|(u, b)| (u, serde_json::from_str(&b).unwrap())).collect();
    let to = format!("http://{addr}/s/loop/portal/api/opc/write");
    let (release_body, hold_body) = (json!({ "source": "plc", "tag": format!("ns={ns};s=release3"), "value": "7" }), json!({ "source": "aux", "tag": format!("ns={aux_ns};s=hold3"), "value": "3" }));
    assert_eq!(sent, vec![(to.clone(), release_body.clone()), (to.clone(), release_body), (to, hold_body)], "the refused post, the release, the hold: each the binding's action");
    loop_switch.set(false);
    page.wait_for(&format!("(() => {{ const b = {BUTTON}; return b && b.disabled && b.gate.endsWith('is off.') ? b : null; }})()"), Duration::from_secs(10));
    assert_eq!(page.eval(BUTTONS), json!([["Release", true, true], ["Hold", true, true]]), "both off again, shown gated");
    // Every object the layout draws, selected in turn while the switch is off: every button it
    // offers off and shown gated, whatever its place among them, the gate note saying so.
    let (_, bound) = get(addr, "/s/loop/binding");
    let mut read_off = 0;
    let mut met = BTreeSet::new();
    for o in bound["objects"].as_array().unwrap() {
        let id = serde_json::to_string(o["id"].as_str().unwrap()).unwrap();
        let want: Vec<serde_json::Value> = o["actions"].as_array().unwrap().iter().map(|a| json!([a["label"], true, true])).collect();
        for (way, select, key) in selections(&mut page, &id) {
            page.eval(&format!("(() => {{ {select}; return true; }})()"));
            page.wait_for(&format!("(() => {{ const t = document.querySelector('.side .sel-title'); return t?.dataset.id === {id} && (t.querySelector('strong')?.textContent ?? '').endsWith({}) || null; }})()", serde_json::to_string(&key.as_ref().map(|k| format!(" · {k}")).unwrap_or_default()).unwrap()), Duration::from_secs(10));
            met.insert(way);
            read_off += want.len();
            assert_eq!(page.eval(BUTTONS), json!(want), "{id} selected by {way}: every button off and shown gated while the switch is off");
            if !want.is_empty() {
                assert_eq!(page.eval(r#"document.querySelector(".side .gate-note").textContent"#), json!("Writes go through portal. Its write switch is off."), "{id} by {way}: the gate note");
            }
        }
    }
    assert_eq!(met, BTreeSet::from(["its element", "the attention list", "a key"]), "every way the page selects an object, met");
    assert!(read_off > 2, "more than outlet 3's two actions read off: {read_off}");
    page.eval(r#"document.getElementById("outlet-3").dispatchEvent(new MouseEvent("click", { bubbles: true }))"#);
    page.wait_for(r#"document.querySelector('.side .sel-title')?.dataset.id === "outlet-3" || null"#, Duration::from_secs(10));
    // Every request the page made for a write went to portal's route under the session.
    let posts = page.eval(r#"performance.getEntriesByType("resource").filter((e) => e.name.includes("/write")).map((e) => new URL(e.name).pathname)"#);
    assert_eq!(posts, json!(["/s/loop/portal/api/opc/write", "/s/loop/portal/api/opc/write", "/s/loop/portal/api/opc/write"]), "the refused post, the release and the hold");
    // Every object the layout draws, selected in turn, armed: its buttons its own actions in their
    // order (none for an object with none); each pressed and confirmed, the question its own, the
    // body posted its own, its value landing at its own tag (outlet 2's "Release" at the aux
    // controller's hold, outlet 3's at the release).
    loop_switch.set(true);
    page.wait_for(&format!("(() => {{ const b = {BUTTON}; return b && !b.disabled ? true : null; }})()"), Duration::from_secs(10));
    let (_, b) = get(addr, "/s/loop/binding");
    let drawn: Vec<serde_json::Value> = b["objects"].as_array().unwrap().iter().filter(|o| page.eval(&format!("document.getElementById({})?.classList.contains('sv-obj') ?? false", serde_json::to_string(o["id"].as_str().unwrap()).unwrap())) == json!(true)).cloned().collect();
    // What each object offers, read from the binding file itself (the served view held to it).
    let file: toml::Table = toml::from_str(&std::fs::read_to_string(dir.path().join("loop/binding.toml")).unwrap()).unwrap();
    let from_file: BTreeMap<String, Vec<serde_json::Value>> = file["object"].as_array().unwrap().iter().map(|o| {
        let actions = o.get("actions").and_then(|a| a.as_array()).map(|a| a.iter().map(|x| serde_json::to_value(x).unwrap()).collect()).unwrap_or_default();
        (o["id"].as_str().unwrap().to_string(), actions)
    }).collect();
    let (mut offering, mut silent) = (0, 0);
    let mut last_said: BTreeMap<String, Vec<serde_json::Value>> = BTreeMap::new();
    for o in &drawn {
        let id = serde_json::to_string(o["id"].as_str().unwrap()).unwrap();
        let own = &from_file[o["id"].as_str().unwrap()];
        assert_eq!(o["actions"].as_array().unwrap(), own, "{id}: the actions served, as the binding file writes them");
        page.eval(&format!("document.getElementById({id}).dispatchEvent(new MouseEvent('click', {{ bubbles: true }}))"));
        page.wait_for(&format!("document.querySelector('.side .sel-title')?.dataset.id === {id} || null"), Duration::from_secs(10));
        let labels: Vec<serde_json::Value> = own.iter().map(|a| json!([a["label"], a["label"]])).collect();
        assert_eq!(page.eval(r#"[...document.querySelectorAll(".side .actions button")].map((b) => [b.dataset.action, b.textContent])"#), json!(labels), "{id}: its own actions, each button saying its own label");
        if own.is_empty() {
            silent += 1;
        } else {
            offering += 1;
        }
        for (i, a) in own.iter().enumerate() {
            bench.server("plc").unwrap().set("release3", 0);
            bench.server("aux").unwrap().set("hold3", 0);
            assert!(wait(Duration::from_secs(10), || release(&bench) == "0" && hold(&bench) == "0"));
            let before = page.posts().len();
            page.eval("window.asked = []; window.answer = true; true");
            page.wait_for(&format!("(() => {{ const b = document.querySelectorAll('.side .actions button')[{i}]; return b && !b.disabled ? true : null; }})()"), Duration::from_secs(10));
            // Shown gated: its class, and the warn colour while it is live (the design's word).
            let gated = page.eval(&format!(r#"(() => {{ const p = document.createElement("span"); p.style.color = "var(--warn)"; document.body.append(p); const warn = getComputedStyle(p).color; p.remove(); const b = document.querySelectorAll('.side .actions button')[{i}]; return [b.classList.contains("gated"), getComputedStyle(b).color === warn]; }})()"#));
            assert_eq!(gated, json!([true, true]), "{id}: its button {i} shown gated, in the warn colour");
            let label = a["label"].as_str().unwrap();
            // Its button read at its answer's own moment (the line said, before any task runs): off,
            // its busy cleared, live again only at the next status the page reads (a later task).
            page.eval(&format!(r#"(() => {{ window.__atAnswer = null; const o = new MutationObserver(() => {{ const t = document.querySelector('.side .write-note [data-action="{label}"]')?.textContent ?? ""; if (window.__atAnswer === null && t.startsWith("{label}: written")) {{ const b = document.querySelectorAll('.side .actions button')[{i}]; window.__atAnswer = [b.disabled, b.dataset.busy ?? null]; o.disconnect(); }} }}); o.observe(document.querySelector(".side"), {{ childList: true, subtree: true, characterData: true }}); return true; }})()"#));
            page.eval(&format!("document.querySelector('.side .write-note').textContent = ''; document.querySelectorAll('.side .actions button')[{i}].click(); true"));
            let note = page.wait_for(&format!("(() => {{ const t = document.querySelector('.side .write-note [data-action=\"{label}\"]')?.textContent ?? ''; return t.startsWith({}) ? t : null; }})()", serde_json::to_string(&format!("{label}: written")).unwrap()), Duration::from_secs(10));
            assert_eq!(page.eval("window.__atAnswer"), json!([true, null]), "{id} {label}: its button off at its answer, its busy cleared, for the next status to free");
            last_said.entry(o["id"].as_str().unwrap().to_string()).or_default().push(json!([label, note]));
            let (source, tag, value) = (a["source"].as_str().unwrap(), a["tag"].as_str().unwrap(), a["value"].as_str().unwrap());
            assert_eq!(page.eval("window.asked"), json!([format!("Write {value} to {tag} of {source}?")]), "{id} {label}: the question its own");
            let sent = page.posts();
            assert_eq!(sent.len(), before + 1, "{id} {label}: one post");
            let (url, body) = sent.last().unwrap();
            assert_eq!((url.clone(), serde_json::from_str::<serde_json::Value>(body).unwrap()), (format!("http://{addr}/s/loop/portal/api/opc/write"), json!({ "source": source, "tag": tag, "value": value })), "{id} {label}: the body its own");
            let landed = || if source == "plc" { release(&bench) == value && hold(&bench) == "0" } else { hold(&bench) == value && release(&bench) == "0" };
            assert!(wait(Duration::from_secs(10), landed), "{id} {label}: its value at its own tag alone: release {} hold {}", release(&bench), hold(&bench));
        }
    }
    assert!(offering >= 2 && silent >= 1, "objects offering writes ({offering}) and offering none ({silent})");
    // Every object of the served binding, selected by every way the page offers other than its
    // element (its line in the attention list, each key of a keyed marker), each of its writes
    // pressed there: the question its own, one post of its own body, its value landing at its own
    // tag, its answer said under that selection and again once selected by every way the page
    // offers (its element, its line, each key) after another object.
    // (The parcels logged again before a key is selected: the feed forgets a key 10 s after its
    // last sample, `KEY_FORGET_MS`, and a marker draws the keys its series holds now.)
    let parcels = |page: &mut Browser| {
        let now = store_now();
        append(&dir.path().join("loop/sorts.log"), &[format!("{} POS item=A1 at=12", stamp(now)), format!("{} POS item=B2 at=52", stamp(now))]);
        page.wait_for(r#"document.querySelectorAll('svg.plant [data-object="tracked"][data-key]').length === 2 || null"#, Duration::from_secs(20));
    };
    // The object `id` shown selected by the way of `key`.
    let chosen = |id: &str, key: &Option<String>| format!("(() => {{ const t = document.querySelector('.side .sel-title'); const s = t?.querySelector('strong')?.textContent ?? ''; const k = {}; return t?.dataset.id === {id} && (k === null ? !s.includes(' · ') : s.endsWith(' · ' + k)) || null; }})()", serde_json::to_string(key).unwrap());
    let mut pressed_by = BTreeSet::new();
    for o in bound["objects"].as_array().unwrap() {
        let id = serde_json::to_string(o["id"].as_str().unwrap()).unwrap();
        let acts = o["actions"].as_array().unwrap().clone();
        parcels(&mut page);
        for (way, select, key) in selections(&mut page, &id).into_iter().filter(|(w, _, _)| *w != "its element") {
            let chosen_here = chosen(&id, &key);
            for (n, a) in acts.iter().enumerate() {
                pressed_by.insert(way);
                let (label, source, tag, value) = (a["label"].as_str().unwrap(), a["source"].as_str().unwrap(), a["tag"].as_str().unwrap(), a["value"].as_str().unwrap());
                bench.server("plc").unwrap().set("release3", 0);
                bench.server("aux").unwrap().set("hold3", 0);
                assert!(wait(Duration::from_secs(10), || release(&bench) == "0" && hold(&bench) == "0"));
                page.eval("window.asked = []; window.answer = true; true");
                if key.is_some() {
                    parcels(&mut page);
                }
                page.eval(&format!("(() => {{ {select}; return true; }})()"));
                page.wait_for(&chosen_here, Duration::from_secs(10));
                page.wait_for(&format!("(() => {{ const b = document.querySelectorAll('.side .actions button')[{n}]; return b && !b.disabled ? true : null; }})()"), Duration::from_secs(10));
                let gated = page.eval(&format!(r#"(() => {{ const p = document.createElement("span"); p.style.color = "var(--warn)"; document.body.append(p); const warn = getComputedStyle(p).color; p.remove(); const b = document.querySelectorAll('.side .actions button')[{n}]; return [b.classList.contains("gated"), getComputedStyle(b).color === warn]; }})()"#));
                assert_eq!(gated, json!([true, true]), "{id} by {way} {label}: its button shown gated, in the warn colour");
                let before = page.posts().len();
                page.eval(&format!("document.querySelector('.side .write-note').textContent = ''; document.querySelectorAll('.side .actions button')[{n}].click(); true"));
                let said = format!(r#"(() => {{ const t = document.querySelector('.side .write-note [data-action="{label}"]')?.textContent ?? ""; return t.startsWith("{label}: written") ? t : null; }})()"#);
                let note = page.wait_for(&said, Duration::from_secs(10));
                assert_eq!(page.eval("window.asked"), json!([format!("Write {value} to {tag} of {source}?")]), "{id} by {way} {label}: the question its own");
                std::thread::sleep(Duration::from_millis(500));
                let sent = page.posts();
                assert_eq!(sent.len(), before + 1, "{id} by {way} {label}: one post");
                assert_eq!(serde_json::from_str::<serde_json::Value>(&sent.last().unwrap().1).unwrap(), json!({ "source": source, "tag": tag, "value": value }), "{id} by {way} {label}: the body its own");
                let landed = || if source == "plc" { release(&bench) == value && hold(&bench) == "0" } else { hold(&bench) == value && release(&bench) == "0" };
                assert!(wait(Duration::from_secs(10), landed), "{id} by {way} {label}: its value at its own tag alone: release {} hold {}", release(&bench), hold(&bench));
                parcels(&mut page);
                for (again, reselect, rekey) in selections(&mut page, &id) {
                    page.eval(r#"document.getElementById("outlet-3").dispatchEvent(new MouseEvent("click", { bubbles: true })); true"#);
                    page.wait_for(r#"document.querySelector('.side .sel-title')?.dataset.id === "outlet-3" || null"#, Duration::from_secs(10));
                    page.eval(&format!("(() => {{ {reselect}; return true; }})()"));
                    page.wait_for(&chosen(&id, &rekey), Duration::from_secs(10));
                    let by = format!("{again}{}", rekey.as_ref().map(|k| format!(" {k}")).unwrap_or_default());
                    assert_eq!(page.wait_for(&said, Duration::from_secs(10)), note, "{id} pressed by {way}, selected again by {by}: its answer said again");
                }
            }
        }
    }
    assert_eq!(pressed_by, BTreeSet::from(["the attention list", "a key"]), "a write pressed by every way the page selects an object but its element");
    // And by each of those ways, a press held out (its post held until the test lets it go) while
    // the object is selected again by every way the page offers (its element, its line, each key),
    // each after another object: its button busy and off there while the post is out, a click
    // forced on it (the button enabled by hand) asking nothing and posting nothing; freed once its
    // answer comes.
    // Its answer comes while another object is selected, by each way in turn (a key, its line, its
    // element): nothing said there; said on the pressed object once it is selected again.
    let mut turn = 0;
    let mut answered_under = BTreeSet::new();
    for (id, label) in [("aux-only", "Nudge"), ("tracked", "Mark")] {
        let id = serde_json::to_string(id).unwrap();
        parcels(&mut page);
        for (way, select, key) in selections(&mut page, &id).into_iter().filter(|(w, _, _)| *w != "its element") {
            page.eval(r#"(() => { window.__plainFetch = window.__plainFetch ?? window.fetch; const f = window.__plainFetch; window.fetch = (...a) => String(a[0]).includes("/api/opc/write") ? new Promise((ok, no) => { window.__letGo = () => f(...a).then(ok, no); }) : f(...a); window.__letGo = null; window.answer = true; window.asked = []; return true; })()"#);
            if key.is_some() {
                parcels(&mut page);
            }
            page.eval(&format!("(() => {{ {select}; return true; }})()"));
            page.wait_for(&chosen(&id, &key), Duration::from_secs(10));
            page.wait_for(&format!(r#"(() => {{ const b = document.querySelector('.side .actions button[data-action="{label}"]'); return b && !b.disabled ? true : null; }})()"#), Duration::from_secs(10));
            page.eval(&format!(r#"(() => {{ document.querySelector('.side .write-note').textContent = ''; document.querySelector('.side .actions button[data-action="{label}"]').click(); return true; }})()"#));
            page.wait_for("window.__letGo ? true : null", Duration::from_secs(10));
            let posted = page.posts().len();
            parcels(&mut page);
            for (again, reselect, rekey) in selections(&mut page, &id) {
                let by = format!("{again}{}", rekey.as_ref().map(|k| format!(" {k}")).unwrap_or_default());
                page.eval(r#"document.getElementById("outlet-3").dispatchEvent(new MouseEvent("click", { bubbles: true })); true"#);
                page.wait_for(r#"document.querySelector('.side .sel-title')?.dataset.id === "outlet-3" || null"#, Duration::from_secs(10));
                page.eval(&format!("(() => {{ {reselect}; return true; }})()"));
                page.wait_for(&chosen(&id, &rekey), Duration::from_secs(10));
                let out = page.eval(&format!(r#"(() => {{ const b = document.querySelector('.side .actions button[data-action="{label}"]'); const read = [b.dataset.busy ?? null, b.disabled]; const asked = window.asked.length; b.disabled = false; b.click(); return [read, window.asked.length - asked]; }})()"#));
                assert_eq!(out, json!([["1", true], 0]), "{id} pressed by {way}, its press out, selected again by {by}: busy and off, a forced click asking nothing");
            }
            std::thread::sleep(Duration::from_millis(500));
            assert_eq!(page.posts().len(), posted, "{id} pressed by {way}: nothing posted while its press is out");
            parcels(&mut page);
            let mut others = Vec::new();
            for o in ["\"tracked\"", "\"aux-only\"", "\"outlet-2\""].into_iter().filter(|o| *o != id) {
                others.extend(selections(&mut page, o).into_iter().map(|(w, s, k)| (w, s, k, o.to_string())));
            }
            let want = ["a key", "the attention list", "its element"][turn % 3];
            turn += 1;
            let (other_way, other_select, other_key, other_id) = others.iter().find(|(w, _, _, _)| *w == want).or(others.first()).cloned().unwrap();
            answered_under.insert(other_way);
            page.eval(&format!("(() => {{ {other_select}; return true; }})()"));
            page.wait_for(&chosen(&other_id, &other_key), Duration::from_secs(10));
            let there = page.eval(LINES);
            page.eval("window.__answered = false; window.__letGo().finally(() => { window.__answered = true; }); true");
            page.wait_for("window.__answered || null", Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(1500));
            assert_eq!(page.eval(LINES), there, "{id} pressed by {way}, answered while {other_id} is selected by {other_way}: nothing said there");
            if key.is_some() {
                parcels(&mut page);
            }
            page.eval(&format!("(() => {{ {select}; return true; }})()"));
            page.wait_for(&chosen(&id, &key), Duration::from_secs(10));
            page.wait_for(&format!(r#"(document.querySelector('.side .write-note [data-action="{label}"]')?.textContent ?? "").startsWith("{label}: written") || null"#), Duration::from_secs(10));
            let freed = page.wait_for(&format!(r#"(() => {{ const b = document.querySelector('.side .actions button[data-action="{label}"]'); return b && b.dataset.busy === undefined && !b.disabled ? true : null; }})()"#), Duration::from_secs(10));
            assert_eq!(freed, json!(true), "{id} pressed by {way}: its button freed once its answer came");
            // And a second press held out the same way, its object selected again by every way, each
            // after another (its panel built anew each time), its answer coming while it is shown:
            // the button there (the panel's own, not the one pressed) read at the answer's own
            // moment, off with its busy cleared, for the next status to free.
            page.eval(r#"(() => { const f = window.__plainFetch; window.fetch = (...a) => String(a[0]).includes("/api/opc/write") ? new Promise((ok, no) => { window.__letGo = () => f(...a).then(ok, no); }) : f(...a); window.__letGo = null; window.answer = true; window.asked = []; return true; })()"#);
            page.eval(&format!(r#"(() => {{ document.querySelector('.side .write-note').textContent = ''; document.querySelector('.side .actions button[data-action="{label}"]').click(); return true; }})()"#));
            page.wait_for("window.__letGo ? true : null", Duration::from_secs(10));
            parcels(&mut page);
            for (_, reselect, rekey) in selections(&mut page, &id) {
                page.eval(r#"document.getElementById("outlet-3").dispatchEvent(new MouseEvent("click", { bubbles: true })); true"#);
                page.wait_for(r#"document.querySelector('.side .sel-title')?.dataset.id === "outlet-3" || null"#, Duration::from_secs(10));
                page.eval(&format!("(() => {{ {reselect}; return true; }})()"));
                page.wait_for(&chosen(&id, &rekey), Duration::from_secs(10));
            }
            // (Its answer's moment: the shown button's busy mark cleared, which the answer alone does;
            // the panel says the object's kept answer from the first press meanwhile.)
            page.eval(&format!(r#"(() => {{ window.__atAnswer = null; const o = new MutationObserver(() => {{ const b = document.querySelector('.side .actions button[data-action="{label}"]'); if (window.__atAnswer === null && b && b.dataset.busy === undefined) {{ window.__atAnswer = [b.disabled, b.dataset.busy ?? null, (document.querySelector('.side .write-note [data-action="{label}"]')?.textContent ?? "").startsWith("{label}: written")]; o.disconnect(); }} }}); o.observe(document.querySelector(".side"), {{ childList: true, subtree: true, attributes: true, attributeFilter: ["data-busy", "disabled"] }}); document.querySelector('.side .write-note').textContent = ''; window.__letGo(); return true; }})()"#));
            page.wait_for("window.__atAnswer || null", Duration::from_secs(10));
            assert_eq!(page.eval("window.__atAnswer"), json!([true, null, true]), "{id} pressed by {way}, its panel built anew while out: the button shown off at its answer, its busy cleared, for the next status to free");
            let freed = page.wait_for(&format!(r#"(() => {{ const b = document.querySelector('.side .actions button[data-action="{label}"]'); return b && b.dataset.busy === undefined && !b.disabled ? true : null; }})()"#), Duration::from_secs(10));
            assert_eq!(freed, json!(true), "{id} pressed by {way}, its panel built anew: freed at the next status");
            page.eval("window.fetch = window.__plainFetch; true");
        }
    }
    assert_eq!(answered_under, BTreeSet::from(["a key", "the attention list", "its element"]), "an answer come while another object is selected by every way the page selects one");
    // Every object of the served binding offering writes, each with how many it offers.
    let offering: Vec<(String, usize)> = bound["objects"].as_array().unwrap().iter().filter(|o| !o["actions"].as_array().unwrap().is_empty()).map(|o| (serde_json::to_string(o["id"].as_str().unwrap()).unwrap(), o["actions"].as_array().unwrap().len())).collect();
    assert!(offering.iter().any(|(_, n)| *n > 2), "an object offering more than two writes: {offering:?}");
    // A press held out on every action of every object offering writes (by its place), its object
    // selected again by every way after another (its panel built anew each time), its answer coming
    // while it is shown: the panel's own button at that place read at the answer's moment, off with
    // its busy cleared, for the next status to free.
    for (id, count) in &offering {
        let other = if id == "\"outlet-3\"" { "outlet-2" } else { "outlet-3" };
        for n in 0..*count {
            parcels(&mut page);
            let (_, select, key) = selections(&mut page, id).into_iter().next().unwrap();
            page.eval(r#"(() => { window.__plainFetch = window.__plainFetch ?? window.fetch; const f = window.__plainFetch; window.fetch = (...a) => String(a[0]).includes("/api/opc/write") ? new Promise((ok, no) => { window.__letGo = () => f(...a).then(ok, no); }) : f(...a); window.__letGo = null; window.answer = true; window.asked = []; return true; })()"#);
            if key.is_some() {
                parcels(&mut page);
            }
            page.eval(&format!("(() => {{ {select}; return true; }})()"));
            page.wait_for(&chosen(id, &key), Duration::from_secs(10));
            let button = format!(r#"document.querySelector('.side .actions button[data-index="{n}"]')"#);
            page.wait_for(&format!("(() => {{ const b = {button}; return b && !b.disabled ? true : null; }})()"), Duration::from_secs(10));
            page.eval(&format!("(() => {{ {button}.click(); return true; }})()"));
            page.wait_for("window.__letGo ? true : null", Duration::from_secs(10));
            parcels(&mut page);
            for (_, reselect, rekey) in selections(&mut page, id) {
                page.eval(&format!(r#"document.getElementById("{other}").dispatchEvent(new MouseEvent("click", {{ bubbles: true }})); true"#));
                page.wait_for(&format!(r#"document.querySelector('.side .sel-title')?.dataset.id === "{other}" || null"#), Duration::from_secs(10));
                if rekey.is_some() {
                    parcels(&mut page);
                }
                page.eval(&format!("(() => {{ {reselect}; return true; }})()"));
                page.wait_for(&chosen(id, &rekey), Duration::from_secs(10));
            }
            // The panel's line cleared before the answer comes, so the line read at its moment is the
            // answer's own, said on the panel built anew under the action's label at that place.
            page.eval(&format!(r#"(() => {{ window.__atAnswer = null; const o = new MutationObserver(() => {{ const b = {button}; if (window.__atAnswer === null && b && b.dataset.busy === undefined) {{ window.__atAnswer = [b.disabled, b.dataset.busy ?? null, document.querySelector('.side .write-note > [data-index="{n}"]')?.textContent ?? ""]; o.disconnect(); }} }}); o.observe(document.querySelector(".side"), {{ childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ["data-busy", "disabled"] }}); document.querySelector('.side .write-note').textContent = ''; window.__letGo(); return true; }})()"#));
            page.wait_for("window.__atAnswer || null", Duration::from_secs(10));
            let label = bound["objects"].as_array().unwrap().iter().find(|o| serde_json::to_string(o["id"].as_str().unwrap()).unwrap() == *id).unwrap()["actions"][n]["label"].as_str().unwrap().to_string();
            let at = page.eval("window.__atAnswer");
            assert!(
                at[0] == json!(true) && at[1].is_null() && at[2].as_str().unwrap().starts_with(&format!("{label}: written")),
                "{id}'s action at place {n} ({label}), its panel built anew while out: its button off at its answer, its busy cleared, for the next status to free, and its answer said on the panel: {at}"
            );
            let freed = page.wait_for(&format!("(() => {{ const b = {button}; return b && b.dataset.busy === undefined && !b.disabled ? true : null; }})()"), Duration::from_secs(10));
            assert_eq!(freed, json!(true), "{id}'s action at place {n}: freed at the next status");
            page.eval("window.fetch = window.__plainFetch; true");
        }
    }
    // The switch turned off while each object offering writes is shown, by every way the page
    // selects it (its element, its line, each key): at the next status the gate note says off and
    // every button is off, each by its place; then on again.
    let mut off_by = BTreeSet::new();
    for (id, count) in &offering {
        let (id, count) = (id.as_str(), *count);
        parcels(&mut page);
        for (way, select, key) in selections(&mut page, id) {
            if key.is_some() {
                parcels(&mut page);
            }
            page.eval(&format!("(() => {{ {select}; return true; }})()"));
            page.wait_for(&chosen(id, &key), Duration::from_secs(10));
            page.wait_for(r#"(() => { const b = [...document.querySelectorAll('.side .actions button')]; return b.length && b.every((x) => !x.disabled) ? true : null; })()"#, Duration::from_secs(10));
            loop_switch.set(false);
            page.wait_for(r#"(document.querySelector('.side .gate-note')?.textContent ?? "").endsWith("is off.") || null"#, Duration::from_secs(10));
            let by = format!("{way}{}", key.as_ref().map(|k| format!(" {k}")).unwrap_or_default());
            assert_eq!(page.eval(r#"[...document.querySelectorAll('.side .actions button')].map((b) => [Number(b.dataset.index), b.disabled])"#), json!((0..count).map(|n| json!([n, true])).collect::<Vec<_>>()), "{id} shown by {by}: every button off once the switch is off, each by its place");
            off_by.insert(way);
            loop_switch.set(true);
            assert!(wait(Duration::from_secs(10), || get(addr, "/s/loop/objects.json").1["session"]["writes_armed"] == json!(true)));
            page.wait_for(r#"(document.querySelector('.side .gate-note')?.textContent ?? "").endsWith("is on.") || null"#, Duration::from_secs(10));
        }
    }
    assert_eq!(off_by, BTreeSet::from(["its element", "the attention list", "a key"]), "the switch turned off under every way the page selects an object");
    // Each object pressed, selected again, says the last answer of each of its actions pressed, one
    // line each in its actions' order, whatever was pressed since.
    for (id, said) in &last_said {
        let id = serde_json::to_string(id).unwrap();
        page.eval(&format!("document.getElementById({id}).dispatchEvent(new MouseEvent('click', {{ bubbles: true }}))"));
        page.wait_for(&format!("document.querySelector('.side .sel-title')?.dataset.id === {id} || null"), Duration::from_secs(10));
        assert_eq!(page.eval(LINES), json!(said), "{id}: each of its actions' last answer, said again");
    }
    // A post with no answer (here the network refused it before it left, which the page cannot tell
    // from an answer lost on the way back) is said as one, the write perhaps landed, and the button
    // is the switch's again.
    page.eval(r#"document.getElementById("outlet-3").dispatchEvent(new MouseEvent("click", { bubbles: true })); true"#);
    page.wait_for(&format!("(() => {{ const b = {BUTTON}; return b && !b.disabled ? true : null; }})()"), Duration::from_secs(10));
    page.eval(r#"(() => { const f = window.fetch; window.fetch = (...a) => { if (String(a[0]).includes("/api/opc/write") && !window.__failedOnce) { window.__failedOnce = true; return Promise.reject(new TypeError("Failed to fetch")); } return f(...a); }; document.querySelector(".side .write-note").textContent = ""; document.querySelector('.side .actions button[data-action="Release"]').click(); return true; })()"#);
    let note = page.wait_for(RELEASE_SAID, Duration::from_secs(10));
    assert_eq!(note, json!("Release: no answer, the write may have reached the plant (TypeError: Failed to fetch)"));
    let freed = page.wait_for("(() => { const b = document.querySelector('.side .actions button[data-action=\"Release\"]'); return b && !b.disabled && b.dataset.busy === undefined ? true : null; })()", Duration::from_secs(10));
    assert_eq!(freed, json!(true), "the button the switch's again");
    // An answer stays with the object pressed: outlet 3's Release pressed, its post held back (refused
    // by the network; then refused by the switch, turned off while it is out) while another object is
    // selected, says nothing there (that object's own answer, or none, as it was), and is said on
    // outlet 3 once it is selected again.
    page.eval(r#"(() => { window.__plainFetch = window.__plainFetch ?? window.fetch; return true; })()"#);
    // What is selected when the answer comes, each of the panel's own cases (`Side.sel`): another
    // object with actions, one with none, and nothing (the drawing's background clicked); outlet 3
    // itself is the loop above. The first refused by the network, the second by the switch turned off
    // while the post is out, the third written.
    for (fail, other, disarm, said) in [
        (true, Some("outlet-1"), false, "Release: no answer, the write may have reached the plant (TypeError: Failed to fetch)"),
        (false, Some("outlet-2"), true, "Release: refused, 403: writes are turned off for this project"),
        (false, None, false, "Release: written"),
    ] {
        loop_switch.set(true);
        assert!(wait(Duration::from_secs(10), || get(addr, "/s/loop/objects.json").1["session"]["writes_armed"] == json!(true)));
        bench.server("plc").unwrap().set("release3", 0);
        assert!(wait(Duration::from_secs(10), || release(&bench) == "0"));
        page.eval(r#"document.getElementById("outlet-3").dispatchEvent(new MouseEvent("click", { bubbles: true })); true"#);
        page.wait_for(&format!("(() => {{ const b = {BUTTON}; return b && !b.disabled ? true : null; }})()"), Duration::from_secs(10));
        page.eval(&format!(r#"(() => {{ const f = window.__plainFetch; window.fetch = (...a) => String(a[0]).includes("/api/opc/write") ? new Promise((ok, no) => setTimeout(() => {} ? no(new TypeError("Failed to fetch")) : f(...a).then(ok, no), 1500)) : f(...a); window.answer = true; document.querySelector('.side .actions button[data-action="Release"]').click(); return true; }})()"#, fail));
        match other {
            Some(o) => {
                page.eval(&format!("document.getElementById({}).dispatchEvent(new MouseEvent('click', {{ bubbles: true }})); true", serde_json::to_string(o).unwrap()));
                page.wait_for(&format!("document.querySelector('.side .sel-title')?.dataset.id === {} || null", serde_json::to_string(o).unwrap()), Duration::from_secs(10));
            }
            None => {
                page.eval(r#"document.querySelector(".plant-wrap > svg").dispatchEvent(new MouseEvent("click", { bubbles: true })); true"#);
                page.wait_for(r#"document.querySelector('.side .sel-title') === null || null"#, Duration::from_secs(10));
            }
        }
        if disarm {
            loop_switch.set(false);
        }
        let before = page.eval(LINES);
        let own = other.and_then(|o| last_said.get(o)).cloned().unwrap_or_default();
        assert_eq!(before, json!(own), "{other:?}: its own answers, or none");
        std::thread::sleep(Duration::from_millis(2200));
        assert_eq!(page.eval(LINES), before, "{other:?}: nothing said there of outlet 3's press");
        assert!(page.eval("document.querySelector('.side').textContent").as_str().unwrap().matches(said).count() == 0 || own.iter().any(|l| l[1].as_str().is_some_and(|b| b.starts_with(said))), "{other:?}: outlet 3's answer said under another object, or with none selected");
        page.eval(r#"document.getElementById("outlet-3").dispatchEvent(new MouseEvent("click", { bubbles: true })); true"#);
        page.wait_for(r#"document.querySelector('.side .sel-title')?.dataset.id === "outlet-3" || null"#, Duration::from_secs(10));
        let back = page.wait_for(RELEASE_SAID, Duration::from_secs(10));
        assert!(back.as_str().unwrap().starts_with(said), "outlet 3's own answer, said again: {back}");
        assert_eq!(release(&bench), if other.is_some() { "0" } else { "7" }, "what reached the plant");
    }
    // Two presses of one object out at once, answered while it is away: the release landing with its
    // answer lost, the hold written later. While both are out, outlet 3 selected again shows both
    // buttons busy (never pressed twice at once), the switch on; selected again once both have come,
    // it says both answers, one line each: the hold's never overtakes the release's.
    loop_switch.set(true);
    assert!(wait(Duration::from_secs(10), || get(addr, "/s/loop/objects.json").1["session"]["writes_armed"] == json!(true)));
    bench.server("plc").unwrap().set("release3", 0);
    bench.server("aux").unwrap().set("hold3", 0);
    assert!(wait(Duration::from_secs(10), || release(&bench) == "0" && hold(&bench) == "0"));
    page.eval(r#"document.getElementById("outlet-3").dispatchEvent(new MouseEvent("click", { bubbles: true })); true"#);
    page.wait_for(&format!("(() => {{ const b = {BUTTON}; return b && !b.disabled ? true : null; }})()"), Duration::from_secs(10));
    page.eval(r#"(() => { const f = window.__plainFetch; window.fetch = (...a) => { const u = String(a[0]), body = String(a[1]?.body ?? ""); if (!u.includes("/api/opc/write")) return f(...a); if (body.includes("release3")) return new Promise((ok, no) => setTimeout(() => f(...a).then(() => no(new TypeError("Failed to fetch")), no), 800)); return new Promise((ok, no) => setTimeout(() => f(...a).then(ok, no), 1600)); }; window.answer = true; document.querySelector('.side .actions button[data-action="Release"]').click(); document.querySelector('.side .actions button[data-action="Hold"]').click(); return true; })()"#);
    page.eval(r#"document.getElementById("outlet-2").dispatchEvent(new MouseEvent("click", { bubbles: true })); true"#);
    page.wait_for(r#"document.querySelector('.side .sel-title')?.dataset.id === "outlet-2" || null"#, Duration::from_secs(10));
    page.eval(r#"document.getElementById("outlet-3").dispatchEvent(new MouseEvent("click", { bubbles: true })); true"#);
    page.wait_for(r#"document.querySelector('.side .sel-title')?.dataset.id === "outlet-3" || null"#, Duration::from_secs(10));
    std::thread::sleep(Duration::from_millis(300));
    // Read, then the release's button forced live and clicked: no question asked, so nothing posted.
    let busy = page.eval(r#"(() => { const read = [...document.querySelectorAll(".side .actions button")].map((b) => [b.dataset.action, b.disabled, b.dataset.busy ?? null]); const asked = window.asked.length; const r = document.querySelector('.side .actions button[data-action="Release"]'); r.disabled = false; r.click(); return [read, window.asked.length - asked]; })()"#);
    assert_eq!(busy, json!([[["Release", true, "1"], ["Hold", true, "1"]], 0]), "both presses out: both buttons busy on the panel built again, the switch on, and the release pressed no second time");
    page.eval(r#"document.getElementById("outlet-2").dispatchEvent(new MouseEvent("click", { bubbles: true })); true"#);
    page.wait_for(r#"document.querySelector('.side .sel-title')?.dataset.id === "outlet-2" || null"#, Duration::from_secs(10));
    std::thread::sleep(Duration::from_millis(2500));
    assert!(wait(Duration::from_secs(10), || release(&bench) == "7" && hold(&bench) == "3"), "both landed: release {} hold {}", release(&bench), hold(&bench));
    page.eval(r#"document.getElementById("outlet-3").dispatchEvent(new MouseEvent("click", { bubbles: true })); true"#);
    page.wait_for(r#"document.querySelector('.side .sel-title')?.dataset.id === "outlet-3" || null"#, Duration::from_secs(10));
    let lines = page.eval(LINES);
    assert!(lines.as_array().unwrap().len() == 2 && lines[0] == json!(["Release", "Release: no answer, the write may have reached the plant (TypeError: Failed to fetch)"]) && lines[1][0] == json!("Hold") && lines[1][1].as_str().unwrap().starts_with("Hold: written"), "both answers said, one line each: {lines}");
    let freed = page.wait_for(r#"(() => { const b = [...document.querySelectorAll(".side .actions button")]; return b.length === 2 && b.every((x) => !x.disabled && x.dataset.busy === undefined) ? true : null; })()"#, Duration::from_secs(10));
    assert_eq!(freed, json!(true), "both buttons the switch's again");
    // The busy guard, keyed by the object and the action's place, on every panel a button stands on:
    // outlet 3's release (its first action) out, read on its own panel after a status: busy and off;
    // outlet 2, whose own release stands at the same place, selected meanwhile: its button live and
    // not busy, its press asked and posted (held longer); outlet 3's answer coming while outlet 2 is
    // shown leaving outlet 2's button busy and off; outlet 2's own answer freeing it.
    bench.server("plc").unwrap().set("release3", 0);
    bench.server("aux").unwrap().set("hold3", 0);
    assert!(wait(Duration::from_secs(10), || release(&bench) == "0" && hold(&bench) == "0"));
    page.eval(r#"document.getElementById("outlet-3").dispatchEvent(new MouseEvent("click", { bubbles: true })); true"#);
    page.wait_for(r#"document.querySelector('.side .sel-title')?.dataset.id === "outlet-3" || null"#, Duration::from_secs(10));
    page.wait_for(&format!("(() => {{ const b = {BUTTON}; return b && !b.disabled ? true : null; }})()"), Duration::from_secs(10));
    page.eval(r#"(() => { const f = window.__plainFetch; window.fetch = (...a) => { const u = String(a[0]), body = String(a[1]?.body ?? ""); if (!u.includes("/api/opc/write")) return f(...a); const ms = body.includes("release3") ? 2500 : 6000; return new Promise((ok, no) => setTimeout(() => f(...a).then(ok, no), ms)); }; window.asked = []; window.answer = true; document.querySelector('.side .actions button[data-action="Release"]').click(); return true; })()"#);
    let release_button = r#"(() => { const b = document.querySelector('.side .actions button[data-action="Release"]'); return [document.querySelector('.side .sel-title').dataset.id, b.disabled, b.dataset.busy ?? null]; })()"#;
    std::thread::sleep(Duration::from_millis(1300));
    assert_eq!(page.eval(release_button), json!(["outlet-3", true, "1"]), "outlet 3's release out, read on the panel it was pressed on after a status: busy and off");
    page.eval(r#"document.getElementById("outlet-2").dispatchEvent(new MouseEvent("click", { bubbles: true })); true"#);
    page.wait_for(r#"document.querySelector('.side .sel-title')?.dataset.id === "outlet-2" || null"#, Duration::from_secs(10));
    let live = page.wait_for(r#"(() => { const b = document.querySelector('.side .actions button[data-action="Release"]'); return b && !b.disabled ? [b.disabled, b.dataset.busy ?? null] : null; })()"#, Duration::from_secs(10));
    assert_eq!(live, json!([false, null]), "outlet 2's release, at outlet 3's place, live and not busy while outlet 3's is out");
    page.eval(r#"(() => { document.querySelector('.side .actions button[data-action="Release"]').click(); return true; })()"#);
    let aux_ns = bench.server("aux").unwrap().namespace;
    let plc_ns = bench.server("plc").unwrap().namespace;
    assert_eq!(page.eval("window.asked"), json!([format!("Write 7 to ns={plc_ns};s=release3 of plc?"), format!("Write 5 to ns={aux_ns};s=hold3 of aux?")]), "outlet 2's release asked as its own while outlet 3's is out");
    assert!(wait(Duration::from_secs(10), || release(&bench) == "7"), "outlet 3's release landed");
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(page.eval(release_button), json!(["outlet-2", true, "1"]), "outlet 3's answer come while outlet 2 is shown: outlet 2's own release, still out, busy and off");
    let said = page.wait_for(r#"(() => { const t = document.querySelector('.side .write-note [data-action="Release"]')?.textContent ?? ""; return t.startsWith("Release: written") ? t : null; })()"#, Duration::from_secs(15));
    assert!(said.as_str().unwrap().starts_with("Release: written"), "outlet 2's own answer, under it: {said}");
    assert!(wait(Duration::from_secs(10), || hold(&bench) == "5"), "outlet 2's release landed: hold {}", hold(&bench));
    page.wait_for(r#"(() => { const b = document.querySelector('.side .actions button[data-action="Release"]'); return b && !b.disabled && b.dataset.busy === undefined ? true : null; })()"#, Duration::from_secs(10));
    page.eval("window.fetch = window.__plainFetch; true");
    loop_switch.set(false);
    drop(page);
    host.stop();

    // Armed by the project: the post lands from the start.
    let dir = tempfile::tempdir().unwrap();
    let bench = plant(&dir.path().join("bench"));
    let path = write_example(dir.path(), &live_example(&bench, true));
    let host = Host::start(joined(&path)).unwrap();
    let addr = host.addr();
    // Written once the source is connected: before that, the plant never saw it (503).
    assert!(wait(Duration::from_secs(20), || { let s = get(addr, "/s/loop/objects.json").1; s["session"]["writes_armed"] == json!(true) && s["session"]["health"]["plc"]["state"] == json!("live") }));
    let ns = bench.server("plc").unwrap().namespace;
    let (status, v) = post(addr, "/s/loop/portal/api/opc/write", &json!({ "source": "plc", "tag": format!("ns={ns};s=release3"), "value": "1" }));
    assert_eq!((status, v["ok"].clone()), (200, json!(true)), "{v}");
    assert!(wait(Duration::from_secs(10), || release(&bench) == "1"));
    host.stop();

    // Two sessions on one host, hall armed and loop not (hall drawn with the loop's own drawing, so
    // its page offers outlet 3's write too): each page posts its own session's route alone, hall's
    // write landing at hall's plant alone, loop's refused with its plant untouched.
    let dir = tempfile::tempdir().unwrap();
    let (loop_bench, hall_bench) = (plant(&dir.path().join("bench-a")), plant(&dir.path().join("bench-b")));
    let path = two_plants(dir.path(), &loop_bench, &hall_bench);
    let hall_binding = dir.path().join("hall/binding.toml");
    let text = std::fs::read_to_string(&hall_binding).unwrap();
    assert!(text.contains("title = \"The hall\"\n"));
    // Hall offers a value of its own (4 where loop's is 1), so a page posting the other session's
    // action is told apart by its body and at the plant.
    assert!(text.contains(";s=release3\", value = \"1\" }"));
    std::fs::write(&hall_binding, text.replacen("title = \"The hall\"\n", "title = \"The hall\"\nlayout = \"layout.svg\"\n", 1).replacen(";s=release3\", value = \"1\" }", ";s=release3\", value = \"4\" }", 1)).unwrap();
    std::fs::copy(dir.path().join("loop/layout.svg"), dir.path().join("hall/layout.svg")).unwrap();
    let host = Host::start(joined(&path)).unwrap();
    let mut hall_switch = Switch::of(&host, "hall");
    let addr = host.addr();
    hall_switch.set(true);
    assert!(wait(Duration::from_secs(20), || ["loop", "hall"].iter().all(|s| get(addr, &format!("/s/{s}/objects.json")).1["session"]["health"]["plc"]["state"] == json!("live")) && get(addr, "/s/hall/objects.json").1["session"]["writes_armed"] == json!(true)));
    for (name, plant_of, armed) in [("loop", &loop_bench, false), ("hall", &hall_bench, true)] {
        let mut page = Browser::watched(&format!("http://{addr}/s/{name}/"));
        page.wait_for(r#"document.getElementById("outlet-3") !== null && document.getElementById("outlet-3").classList.contains("sv-obj")"#, Duration::from_secs(20));
        page.eval(r#"(() => { window.confirm = () => true; document.getElementById("outlet-3").dispatchEvent(new MouseEvent("click", { bubbles: true })); return true; })()"#);
        page.wait_for(&format!("(() => {{ const b = {BUTTON}; return b && b.gate.endsWith({}) ? true : null; }})()", if armed { "'is on.'" } else { "'is off.'" }), Duration::from_secs(20));
        page.eval(r#"(() => { const b = document.querySelector('.side .actions button[data-action="Release"]'); b.disabled = false; b.click(); return true; })()"#);
        let note = page.wait_for(RELEASE_SAID, Duration::from_secs(10));
        if armed {
            assert!(note.as_str().unwrap().starts_with("Release: written"), "{name}: {note}");
            assert!(wait(Duration::from_secs(10), || release(plant_of) == "4"), "{name}'s plant, its own value");
        } else {
            assert_eq!(note, json!("Release: refused, 403: writes are turned off for this project"), "{name}");
            std::thread::sleep(Duration::from_millis(500));
            assert_eq!(release(plant_of), "0", "{name}'s plant untouched");
        }
        let posts = page.posts();
        let urls: Vec<&str> = posts.iter().map(|(u, _)| u.as_str()).collect();
        assert_eq!(urls, [format!("http://{addr}/s/{name}/portal/api/opc/write")], "{name}'s page posts its own session's route");
        let value = serde_json::from_str::<serde_json::Value>(&posts[0].1).unwrap()["value"].clone();
        assert_eq!(value, json!(if armed { "4" } else { "1" }), "{name}'s page posts its own session's action");
        drop(page);
    }
    assert_eq!(release(&loop_bench), "0", "hall's write reached hall's plant alone");
    host.stop();
}

/// A controller reached through a relay the test freezes and closes, with a tag the plant lets be
/// written and one it does not (read-only at the plant, marked writable in the project).
/// The page's posts to the session's write route, counted from the browser's own record of its
/// requests.
/// Every way the page offers to select an object `id` (a JSON string) now: its element in the
/// drawing, its line in the attention list, each key of a keyed marker; each a way's name, the script
/// that selects it, and the key.
fn selections(page: &mut Browser, id: &str) -> Vec<(&'static str, String, Option<String>)> {
    let mut out = Vec::new();
    if page.eval(&format!("document.getElementById({id})?.classList.contains('sv-obj') ?? false")) == json!(true) {
        out.push(("its element", format!("document.getElementById({id}).dispatchEvent(new MouseEvent('click', {{ bubbles: true }}))"), None));
    }
    if page.eval(&format!("document.querySelector('.side li[data-id=' + JSON.stringify({id}) + ']') !== null")) == json!(true) {
        out.push(("the attention list", format!("document.querySelector('.side li[data-id=' + JSON.stringify({id}) + ']').click()"), None));
    }
    let keys = page.eval(&format!("[...document.querySelectorAll('svg.plant [data-object=' + JSON.stringify({id}) + '][data-key]')].map((c) => c.dataset.key)"));
    for k in keys.as_array().unwrap() {
        let k = k.as_str().unwrap().to_string();
        out.push(("a key", format!("document.querySelector('svg.plant [data-object=' + JSON.stringify({id}) + '][data-key=' + JSON.stringify({}) + ']').dispatchEvent(new MouseEvent('click', {{ bubbles: true }}))", serde_json::to_string(&k).unwrap()), Some(k)));
    }
    out
}

fn writes(page: &mut Browser) -> usize {
    page.posts().iter().filter(|(u, _)| u.ends_with("/portal/api/opc/write")).count()
}

const FAR: &str = "\n[[opc]]\nname = \"far\"\nport = 0\ntags = [\n  { id = \"go\", type = \"int\", value = \"0\", access = \"read-write\" },\n  { id = \"ro\", type = \"int\", value = \"0\" },\n]\n";

/// Every answer portal gives a write, said under the object pressed as it means: written (a value
/// written otherwise than in digits, `on`, posted as the binding writes it and landing as the tag
/// takes it); refused for a value the tag cannot take (400), for a body past portal's limit (413),
/// by the plant's own status (200, not good); and, by core's own refusals matched in full and the
/// code portal answers each with, not confirmed while the link is frozen (504: the write then
/// lands once it thaws) and not sent once the link is closed (503: nothing reaches the plant). Every
/// press posts once, whatever its answer: the page's posts counted half a second past it.
#[test]
fn every_answer_portal_gives_a_write_is_said_as_it_means() {
    use veredas_core::opc::{OpcError, WriteError};
    // What the page says of each refusal core gives, by the code portal answers it with; the switch
    // off is the test above's, a tag no rule marks writable the reader's (no page meets it, C-048).
    let said = |e: &WriteError| match e {
        WriteError::Disarmed | WriteError::NotWritable { .. } => "refused",
        WriteError::NotSent(_) => "not sent",
        WriteError::Unconfirmed(_) => "not confirmed",
    };
    let (not_sent, unconfirmed) = (WriteError::NotSent(OpcError::NotConnected), WriteError::Unconfirmed(OpcError::NotConnected));
    // The code portal answers each with, read off its own mapping (`refused_code` in its serve.rs,
    // which the instance runs): the instance is another process, its function out of reach here.
    let code = |e: &WriteError| -> u16 {
        let name = match e {
            WriteError::Disarmed => "Disarmed",
            WriteError::NotWritable { .. } => "NotWritable",
            WriteError::NotSent(_) => "NotSent",
            WriteError::Unconfirmed(_) => "Unconfirmed",
        };
        let text = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../veredas-portal/src/serve.rs")).unwrap();
        let f = text.find("pub fn refused_code").expect("portal's mapping of a write's refusals");
        let body = &text[f..f + text[f..].find("\n}\n").unwrap()];
        let line = body.lines().find(|l| l.contains(&format!("WriteError::{name}"))).unwrap_or_else(|| panic!("{name} in portal's mapping: {body}"));
        line[line.find("=> ").unwrap() + 3..].trim_end_matches(',').trim().parse().unwrap()
    };
    let dir = tempfile::tempdir().unwrap();
    let bench = plant_with(&dir.path().join("bench"), FAR);
    let far = bench.server("far").unwrap();
    let relay = far.relay().unwrap();
    let mut ex = live_example(&bench, true);
    // Polled once a minute (its first poll at once): no poll stands on the wire when the link
    // freezes, so the write is the call left without an answer (a poll stuck there would end the
    // session first, and the write queued behind it be never sent).
    ex.project.push_str(&format!(
        "\n[[opc]]\nsource_id = \"far\"\nendpoint_url = \"{}\"\npoll_ms = 60000\nrules = [\n  {{ name = \"far_main\", tags = [\n    {{ node_id = \"ns={ns};s=go\", series = \"go\", type = \"int\", writable = true }},\n    {{ node_id = \"ns={ns};s=ro\", series = \"ro\", type = \"int\", writable = true }},\n  ] }},\n]\n",
        relay.endpoint_url,
        ns = far.namespace
    ));
    let tag = |t: &str| format!("ns={};s={t}", far.namespace);
    let big = "1".repeat(70_000);
    let actions = format!(
        "actions = [ {{ label = \"Go\", source = \"far\", tag = \"{}\", value = \"on\" }}, {{ label = \"Bad\", source = \"far\", tag = \"{}\", value = \"abc\" }}, {{ label = \"Locked\", source = \"far\", tag = \"{}\", value = \"1\" }}, {{ label = \"Big\", source = \"far\", tag = \"{}\", value = \"{big}\" }}, {{ label = \"Go\", source = \"far\", tag = \"{}\", value = \"abc\" }} ]\n",
        tag("go"),
        tag("go"),
        tag("ro"),
        tag("go"),
        tag("go")
    );
    assert!(ex.binding.contains("id = \"outlet-1\"\n"), "{}", ex.binding);
    ex.binding = ex.binding.replacen("id = \"outlet-1\"\n", &format!("id = \"outlet-1\"\n{actions}"), 1);
    let path = write_example(dir.path(), &ex);
    std::fs::write(dir.path().join("loop/sorts.log"), "").unwrap();
    let host = Host::start(joined(&path)).unwrap();
    let addr = host.addr();
    let at = |t: &str| render_value(&far.get(t));
    // The far controller reached through its link before anything is pressed.
    let inst = Inst::of(&host, "loop");
    let far_state = || inst.snapshot().as_served["health"]["far"]["state"].clone();
    assert!(wait(Duration::from_secs(30), || far_state() == json!("live")), "far reached through its link");
    let mut page = Browser::watched(&format!("http://{addr}/s/loop/"));
    page.wait_for(r#"document.getElementById("outlet-1")?.classList.contains("sv-obj") ? true : null"#, Duration::from_secs(20));
    page.eval(r#"(() => { window.confirm = () => true; document.getElementById("outlet-1").dispatchEvent(new MouseEvent("click", { bubbles: true })); return true; })()"#);
    // One press, one post, whatever the answer: the page's posts to the write route counted before
    // the press and again half a second past its answer (a second post of the same value would read
    // at the plant as one).
    let press = |page: &mut Browser, label: &str| -> String {
        page.wait_for(&format!("(() => {{ const b = document.querySelector('.side .actions button[data-action=\"{label}\"]'); return b && !b.disabled && b.dataset.busy === undefined ? true : null; }})()"), Duration::from_secs(30));
        let before = writes(page);
        page.eval(&format!("document.querySelector('.side .write-note').textContent = ''; document.querySelector('.side .actions button[data-action=\"{label}\"]').click(); true"));
        let note = page.wait_for(&format!("document.querySelector('.side .write-note [data-action=\"{label}\"]')?.textContent || null"), Duration::from_secs(90)).as_str().unwrap().to_string();
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(writes(page), before + 1, "{label}: one press, one post ({note})");
        note
    };
    // Written: `on` posted as written, the tag taking it as 1.
    let note = press(&mut page, "Go");
    assert!(note.starts_with("Go: written (Good"), "{note}");
    assert!(wait(Duration::from_secs(10), || at("go") == "1"), "go {}", at("go"));
    let (url, body) = page.posts().last().unwrap().clone();
    assert_eq!((url, body), (format!("http://{addr}/s/loop/portal/api/opc/write"), format!("{{\"source\":\"far\",\"tag\":\"{}\",\"value\":\"on\"}}", tag("go"))), "the body as the binding writes it, byte for byte");
    far.set("go", 0);
    assert!(wait(Duration::from_secs(10), || at("go") == "0"));
    // Refused: a value the tag cannot take, a body past portal's limit, the plant's own status.
    assert_eq!(press(&mut page, "Bad"), "Bad: refused, 400: `abc` is not a whole number");
    let note = press(&mut page, "Big");
    assert!(note.starts_with("Big: refused, 413: ") && note.ends_with("over 65536 bytes"), "{note}");
    let note = press(&mut page, "Locked");
    assert!(note.starts_with("Locked: refused, Bad"), "{note}");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!((at("go"), at("ro")), ("0".to_string(), "0".to_string()), "nothing of the refused ones at the plant");
    // Two actions of one label (the binding asks only that a label be written), each its own by its
    // place among the object's actions: pressed together, both asked and posted, each its own body;
    // every answer in a line of its own in the actions' order (Big's and Locked's came out of it
    // above), each line drawn below the one before.
    page.wait_for(r#"(() => { const b = document.querySelectorAll('.side .actions button'); return b.length === 5 && [0, 4].every((i) => !b[i].disabled && b[i].dataset.busy === undefined) ? true : null; })()"#, Duration::from_secs(30));
    let before = page.posts().len();
    page.eval("(() => { document.querySelector('.side .write-note').textContent = ''; const b = document.querySelectorAll('.side .actions button'); b[0].click(); b[4].click(); return true; })()");
    let lines = page.wait_for(r#"(() => { const s = [...document.querySelectorAll('.side .write-note > [data-index]')]; return s.length === 5 && document.querySelectorAll('.side .actions button[data-busy]').length === 0 ? s.map((x) => [x.dataset.index, x.dataset.action, x.textContent]) : null; })()"#, Duration::from_secs(30));
    let lines: Vec<(String, String, String)> = lines.as_array().unwrap().iter().map(|l| (l[0].as_str().unwrap().into(), l[1].as_str().unwrap().into(), l[2].as_str().unwrap().into())).collect();
    let order: Vec<(&str, &str)> = lines.iter().map(|(i, a, _)| (i.as_str(), a.as_str())).collect();
    assert_eq!(order, [("0", "Go"), ("1", "Bad"), ("2", "Locked"), ("3", "Big"), ("4", "Go")], "a line per action answered, in the actions' order");
    assert!(lines[0].2.starts_with("Go: written (Good") && lines[4].2 == "Go: refused, 400: `abc` is not a whole number", "each Go its own answer: {lines:?}");
    let sent: Vec<String> = page.posts()[before..].iter().map(|(_, b)| serde_json::from_str::<serde_json::Value>(b).unwrap()["value"].as_str().unwrap().to_string()).collect();
    assert_eq!(sent, ["on", "abc"], "both pressed, each its own body");
    let drawn = page.eval(r#"[...document.querySelectorAll('.side .write-note > [data-index]')].map((s) => { const r = s.getClientRects()[0]; return [r.top, r.bottom]; })"#);
    let boxes: Vec<(f64, f64)> = drawn.as_array().unwrap().iter().map(|b| (b[0].as_f64().unwrap(), b[1].as_f64().unwrap())).collect();
    assert!(boxes.windows(2).all(|w| w[1].0 >= w[0].1 - 0.5), "each answer drawn in a line below the one before: {boxes:?}");
    assert!(wait(Duration::from_secs(10), || at("go") == "1"), "the first Go landed");
    far.set("go", 0);
    assert!(wait(Duration::from_secs(10), || at("go") == "0"));
    // The page reads as portal's refusals exactly the codes portal refuses a write with: a value or a
    // body it cannot read and a body past its limit (both met above), and core's refusals by
    // portal's own code for each.
    let api = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web/src/api.ts")).unwrap();
    let list = api.split_once("const PORTAL_REFUSALS = [").and_then(|(_, r)| r.split_once(']')).map(|(l, _)| l).expect("the page's list of portal's refusals");
    let page_codes: BTreeSet<u16> = list.split(',').map(|c| c.trim().parse().unwrap()).collect();
    let portal_codes: BTreeSet<u16> = [400, 413].into_iter().chain([&WriteError::Disarmed, &not_sent, &unconfirmed].into_iter().map(code)).collect();
    assert_eq!(page_codes, portal_codes, "the page's list of portal's refusal codes, portal's own");
    // Not confirmed: the link frozen, no answer comes; the write lands once it thaws. The instance
    // answers once core's OPC client gives the call up, so the pass-through waits for that answer
    // past it twice over (one call of the link ahead of it), and the page says the instance's own.
    assert!(veredas_supervisao::host::PASS_WAIT > 2 * veredas_core::opc::worker::CALL_TIMEOUT, "the pass-through waits past a write's call");
    relay.freeze();
    let note = press(&mut page, "Go");
    assert!(note.starts_with(&format!("Go: {}, {}: the write may have reached the plant", said(&unconfirmed), code(&unconfirmed))), "{note}");
    assert_eq!(at("go"), "0", "held while frozen");
    relay.thaw();
    assert!(wait(Duration::from_secs(30), || at("go") == "1"), "the write said not confirmed landed once the link thawed: go {}", at("go"));
    far.set("go", 0);
    assert!(wait(Duration::from_secs(10), || at("go") == "0"));
    // Not sent: the link closed, the source retrying; nothing reaches the plant.
    drop(relay);
    assert!(wait(Duration::from_secs(30), || far_state() == json!("retrying")), "far retrying once its link closed");
    let note = press(&mut page, "Go");
    assert!(note.starts_with(&format!("Go: {}, {}: ", said(&not_sent), code(&not_sent))), "{note}");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(at("go"), "0", "nothing reached the plant");
    drop(page);
    host.stop();
}

/// What the page says when portal's answer does not come whole, and what it offers before it knows
/// the switch. Before any status (the feed's stream blocked by the browser from the first), an
/// object's buttons are disabled and shown gated, the switch said nothing of, though the project is
/// armed. A press whose answer the browser's own network loses after portal gave it (the connection
/// reset once the answer is back), and one whose answer comes unreadable (a 200 whose body is no
/// JSON), are each said "no answer", the write perhaps landed, and the write did land: the page
/// cannot tell a post that never left from an answer lost, so it never says such a press was not
/// sent. And the object pressed, left and selected again while its post is out, says the answer
/// when it comes. Every press posts once, whatever became of its answer: the page's posts counted
/// half a second past it, and the stand-in's calls between one press and the next.
/// Before the page holds any status (the object feed refused by the browser), every action an object
/// offers (outlet 3's two, read from the binding) shown off and gated, the switch said nothing of, and
/// each pressed: nothing posted, nothing reaching either controller, though the project is armed.
#[test]
fn before_any_status_every_action_is_off_and_posts_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let bench = plant_with(&dir.path().join("bench"), AUX);
    let path = write_example(dir.path(), &with_aux(live_example(&bench, true), &bench));
    let host = Host::start(joined(&path)).unwrap();
    let addr = host.addr();
    assert!(wait(Duration::from_secs(20), || { let s = get(addr, "/s/loop/objects.json").1; s["session"]["writes_armed"] == json!(true) && s["session"]["health"]["plc"]["state"] == json!("live") && s["session"]["health"]["aux"]["state"] == json!("live") }));
    let (_, view) = get(addr, "/s/loop/binding");
    let labels: Vec<String> = view["objects"].as_array().unwrap().iter().find(|o| o["id"] == "outlet-3").unwrap()["actions"].as_array().unwrap().iter().map(|a| a["label"].as_str().unwrap().to_string()).collect();
    assert!(labels.len() >= 2, "{labels:?}");
    let mut blind = Browser::watched_blocking(&format!("http://{addr}/s/loop/"), &["*/s/loop/objects"]);
    blind.wait_for(r#"document.getElementById("outlet-3")?.classList.contains("sv-obj") ? true : null"#, Duration::from_secs(20));
    blind.eval(r#"(() => { window.confirm = () => true; document.getElementById("outlet-3").dispatchEvent(new MouseEvent("click", { bubbles: true })); return true; })()"#);
    blind.wait_for(&format!("document.querySelectorAll('.side .actions button').length === {} || null", labels.len()), Duration::from_secs(20));
    std::thread::sleep(Duration::from_millis(1500));
    const EVERY: &str = r#"[...document.querySelectorAll(".side .actions button")].map((b) => [b.dataset.action, b.disabled, b.classList.contains("gated")])"#;
    let want: Vec<serde_json::Value> = labels.iter().map(|l| json!([l, true, true])).collect();
    assert_eq!(blind.eval(EVERY), json!(want), "before any status, every action off and gated, armed though the project is");
    assert_eq!(blind.eval(r#"document.querySelector(".side .gate-note").textContent"#), json!(""), "the switch said nothing of");
    blind.eval("document.querySelectorAll('.side .actions button').forEach((b) => b.click()); true");
    // And every object the layout draws, selected in turn before any status: every button it offers
    // off and gated, whatever its place among them, each pressed, none posting.
    let mut read_blind = 0;
    for o in view["objects"].as_array().unwrap() {
        let id = serde_json::to_string(o["id"].as_str().unwrap()).unwrap();
        if blind.eval(&format!("document.getElementById({id})?.classList.contains('sv-obj') ?? false")) != json!(true) {
            continue;
        }
        blind.eval(&format!("document.getElementById({id}).dispatchEvent(new MouseEvent('click', {{ bubbles: true }}))"));
        blind.wait_for(&format!("document.querySelector('.side .sel-title')?.dataset.id === {id} || null"), Duration::from_secs(10));
        let want: Vec<serde_json::Value> = o["actions"].as_array().unwrap().iter().map(|a| json!([a["label"], true, true])).collect();
        read_blind += want.len();
        assert_eq!(blind.eval(EVERY), json!(want), "{id}: before any status, every action off and gated");
        blind.eval("document.querySelectorAll('.side .actions button').forEach((b) => b.click()); true");
    }
    assert!(read_blind > labels.len(), "more than outlet 3's actions read before any status: {read_blind}");
    std::thread::sleep(Duration::from_millis(1500));
    let posted: Vec<(String, String)> = blind.posts().into_iter().filter(|(u, _)| u.contains("/api/opc/write")).collect();
    assert_eq!(posted, Vec::<(String, String)>::new(), "a write posted before any status");
    assert_eq!((release(&bench), hold(&bench)), ("0".to_string(), "0".to_string()), "nothing reached either controller");
    drop(blind);
    host.stop();
}

#[test]
fn a_press_with_no_answer_and_a_page_with_no_status_are_said_as_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let bench = plant(&dir.path().join("bench"));
    let path = write_example(dir.path(), &live_example(&bench, true));
    let host = Host::start(joined(&path)).unwrap();
    let addr = host.addr();
    assert!(wait(Duration::from_secs(20), || { let s = get(addr, "/s/loop/objects.json").1; s["session"]["writes_armed"] == json!(true) && s["session"]["health"]["plc"]["state"] == json!("live") }));
    const PICK: &str = r#"(() => { window.confirm = () => true; document.getElementById("outlet-3").dispatchEvent(new MouseEvent("click", { bubbles: true })); return true; })()"#;
    const DRAWN: &str = r#"document.getElementById("outlet-3")?.classList.contains("sv-obj") ? true : null"#;
    const RELEASE: &str = r#"(() => { const b = document.querySelector('.side .actions button[data-action="Release"]'); return b ? { disabled: b.disabled, gated: b.classList.contains("gated"), gate: document.querySelector(".side .gate-note").textContent } : null; })()"#;

    // No status yet: the buttons off and gated, the switch said nothing of, and still so a while on.
    let mut blind = Browser::watched_blocking(&format!("http://{addr}/s/loop/"), &["*/s/loop/objects"]);
    blind.wait_for(DRAWN, Duration::from_secs(20));
    blind.eval(PICK);
    blind.wait_for(RELEASE, Duration::from_secs(20));
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(blind.eval(RELEASE), json!({ "disabled": true, "gated": true, "gate": "" }), "before any status, armed though the project is");
    assert_eq!(blind.eval(r#"/\d\d:\d\d:\d\d/.test(document.querySelector(".live")?.textContent ?? "")"#), json!(false), "no status held");
    drop(blind);

    let mut page = Browser::watched(&format!("http://{addr}/s/loop/"));
    page.wait_for(DRAWN, Duration::from_secs(20));
    page.eval(PICK);
    page.wait_for(&format!("(() => {{ const b = {RELEASE}; return b && !b.disabled ? true : null; }})()"), Duration::from_secs(20));
    const NOTE: &str = RELEASE_SAID;
    // The write's answer paused by the browser once it is back from the host, then lost or spoiled.
    page.call("Fetch.enable", json!({ "patterns": [{ "urlPattern": "*/api/opc/write*", "requestStage": "Response" }] }));
    let paused = |page: &mut Browser, seen: usize| -> serde_json::Value {
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        loop {
            let all = page.events_of("Fetch.requestPaused");
            if all.len() > seen {
                return all[seen].clone();
            }
            assert!(std::time::Instant::now() < deadline, "no write paused");
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    // A press, and the page's posts to the write route before it: once its answer is said, half a
    // second on, one more (`one_post`), whatever became of the answer.
    let press = |page: &mut Browser| -> usize {
        page.wait_for("(() => { const b = document.querySelector('.side .actions button[data-action=\"Release\"]'); return b && !b.disabled && b.dataset.busy === undefined ? true : null; })()", Duration::from_secs(20));
        let before = writes(page);
        page.eval(r#"(() => { document.querySelector(".side .write-note").textContent = ""; document.querySelector('.side .actions button[data-action="Release"]').click(); return true; })()"#);
        before
    };
    let one_post = |page: &mut Browser, before: usize, what: &str| {
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(writes(page), before + 1, "{what}: one press, one post");
    };
    let zero = |bench: &Bench| {
        bench.server("plc").unwrap().set("release3", 0);
        assert!(wait(Duration::from_secs(10), || release(bench) == "0"));
    };
    // The answer lost: portal answered 200, the connection reset before the page had it.
    zero(&bench);
    let before = press(&mut page);
    let lost = paused(&mut page, 0);
    assert_eq!(lost["params"]["responseStatusCode"], json!(200), "portal answered: {lost}");
    page.call("Fetch.failRequest", json!({ "requestId": lost["params"]["requestId"], "errorReason": "ConnectionReset" }));
    let note = page.wait_for(NOTE, Duration::from_secs(10));
    assert_eq!(note, json!("Release: no answer, the write may have reached the plant (TypeError: Failed to fetch)"));
    one_post(&mut page, before, "the answer lost");
    assert!(wait(Duration::from_secs(10), || release(&bench) == "1"), "the write with no answer landed");
    // The answer unreadable: a 200 whose body is no JSON.
    zero(&bench);
    let before = press(&mut page);
    let spoiled = paused(&mut page, 1);
    page.call("Fetch.fulfillRequest", json!({ "requestId": spoiled["params"]["requestId"], "responseCode": 200, "responseHeaders": [{ "name": "content-type", "value": "application/json" }], "body": "bm90IGpzb24=" }));
    let note = page.wait_for(NOTE, Duration::from_secs(10));
    assert!(note.as_str().unwrap().starts_with("Release: no answer, the write may have reached the plant (200, its answer unreadable: "), "{note}");
    one_post(&mut page, before, "the answer unreadable");
    assert!(wait(Duration::from_secs(10), || release(&bench) == "1"), "the write with an unreadable answer landed");
    // An answer not of portal's shape, after portal has answered and the write landed: a 200 that
    // says no `ok`, and a code portal never answers a write with (a gateway's page), each said as no
    // answer, never as portal's refusal (the gateway's in portal's own form, `{ error }`, its code
    // alone telling it apart).
    for (n, (status, ctype, body, said)) in [(200, "application/json", "e30=", "(200, an answer not portal's)"), (502, "application/json", "eyJlcnJvciI6IkJhZCBHYXRld2F5In0=", "(502, an answer not portal's)")].into_iter().enumerate() {
        zero(&bench);
        let before = press(&mut page);
        let foreign = paused(&mut page, 2 + n);
        page.call("Fetch.fulfillRequest", json!({ "requestId": foreign["params"]["requestId"], "responseCode": status, "responseHeaders": [{ "name": "content-type", "value": ctype }], "body": body }));
        let note = page.wait_for(NOTE, Duration::from_secs(10));
        assert!(note.as_str().unwrap().starts_with(&format!("Release: no answer, the write may have reached the plant {said}")), "{status}: {note}");
        one_post(&mut page, before, &format!("{status}, an answer not portal's"));
        assert!(wait(Duration::from_secs(10), || release(&bench) == "1"), "{status}: the write landed");
    }
    // A redirect in place of portal's answer, after portal has answered and the write landed (as
    // something between the page and portal might give, back to the write's own address): never
    // followed, the browser's own redirect handling met (a 307 or 308 would post the write again,
    // a 301, 302 or 303 turn it into a read whose answer the page would take for the write's), said
    // as no answer, one post.
    for (n, status) in [301, 302, 303, 307, 308].into_iter().enumerate() {
        zero(&bench);
        let before = press(&mut page);
        let moved = paused(&mut page, 4 + n);
        let to = moved["params"]["request"]["url"].as_str().unwrap().to_string();
        page.call("Fetch.fulfillRequest", json!({ "requestId": moved["params"]["requestId"], "responseCode": status, "responseHeaders": [{ "name": "location", "value": to }], "body": "" }));
        let note = page.wait_for(NOTE, Duration::from_secs(10));
        assert_eq!(note, json!("Release: no answer, the write may have reached the plant (TypeError: Failed to fetch)"), "{status}: a redirect");
        one_post(&mut page, before, &format!("{status}, a redirect"));
        assert!(wait(Duration::from_secs(10), || release(&bench) == "1"), "{status}: the write landed");
    }
    page.call("Fetch.disable", json!({}));
    // Every form an answer can come in, each said as it means, through a stand-in for the page's own
    // fetch of the write (nothing reaches the plant): every status a response may carry (200 to 599)
    // with every form of body (portal's refusal, `{ error }`; portal's answer, `{ ok }` true and
    // false; another shape of JSON; a body that is no JSON, a gateway's page; and none), each said as
    // no answer but in portal's own pairs: its refusal under its own refusal codes (the page's list,
    // held to portal's own elsewhere), said as each means, and its answer under a 200, said written
    // or refused. Then each of portal's codes with a body of every other shape (another key, an error
    // no string, a string, a list, `null`) and a 200 saying `ok` as no boolean, said as no answer.
    // A status that may carry no body (204, 205, 304) none at all.
    let api = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web/src/api.ts")).unwrap();
    let codes: Vec<u16> = api.split_once("const PORTAL_REFUSALS = [").and_then(|(_, r)| r.split_once(']')).map(|(l, _)| l).unwrap().split(',').map(|c| c.trim().parse().unwrap()).collect();
    let none = |status: u16| format!("Release: no answer, the write may have reached the plant ({status}, ");
    let mut cases: Vec<(u16, Option<String>, String)> = Vec::new();
    let forms: [(&str, Option<&str>); 6] = [
        ("refusal", Some(r#"{"error":"probe"}"#)),
        ("written", Some(r#"{"ok":true,"status":"Good"}"#)),
        ("refused", Some(r#"{"ok":false,"status":"BadOutOfRange"}"#)),
        ("another shape", Some(r#"{"message":"probe"}"#)),
        ("no JSON", Some("<html><body>Bad Gateway</body></html>")),
        ("none", None),
    ];
    for status in 200..=599u16 {
        for (form, body) in forms {
            if [204, 205, 304].contains(&status) && body.is_some() {
                continue;
            }
            let want = match form {
                "refusal" if codes.contains(&status) => format!("Release: {}, {status}: probe", match status { 503 => "not sent", 504 => "not confirmed", _ => "refused" }),
                "written" if status == 200 => "Release: written (Good)".to_string(),
                "refused" if status == 200 => "Release: refused, BadOutOfRange".to_string(),
                _ => none(status),
            };
            cases.push((status, body.map(String::from), want));
        }
    }
    for status in &codes {
        for body in ["{}", r#"{"message":"probe"}"#, r#"{"error":1}"#, r#"{"error":null}"#, r#""probe""#, "[]", "null"] {
            cases.push((*status, Some(body.to_string()), none(*status)));
        }
    }
    for body in [r#"{"ok":"true"}"#, r#"{"ok":1}"#, r#"{"ok":null}"#, "{}", r#"{"status":"Good"}"#, r#""probe""#, "[]"] {
        cases.push((200, Some(body.to_string()), none(200)));
    }
    zero(&bench);
    let said = page.eval(&format!(
        r#"(async (cases) => {{
  const f = window.fetch, rest = (ms) => new Promise((ok) => setTimeout(ok, ms));
  let answer = null, calls = 0;
  window.fetch = (...a) => String(a[0]).includes("/api/opc/write") ? (calls++, Promise.resolve(answer())) : f(...a);
  const out = [], starts = [];
  for (const [status, body] of cases) {{
    starts.push(calls);
    answer = () => new Response(body, {{ status, headers: {{ "content-type": "application/json" }} }});
    const b = document.querySelector('.side .actions button[data-action="Release"]');
    b.disabled = false;
    document.querySelector(".side .write-note").textContent = "";
    b.click();
    let t = null;
    for (let i = 0; i < 300 && !t; i++) {{ await rest(5); t = document.querySelector('.side .write-note [data-action="Release"]')?.textContent || null; }}
    for (let i = 0; i < 300 && b.dataset.busy !== undefined; i++) await rest(5);
    out.push([status, body, t]);
  }}
  // The stand-in's calls between one press and the next, the last's a second past its answer: one
  // each, a second post (at once or later) counted where it falls.
  await rest(1000);
  starts.push(calls);
  window.fetch = f;
  return out.map((o, i) => o.concat([starts[i + 1] - starts[i]]));
}})({})"#,
        serde_json::to_string(&cases.iter().map(|(s, b, _)| json!([s, b])).collect::<Vec<_>>()).unwrap()
    ));
    let said = said.as_array().unwrap();
    assert_eq!(said.len(), cases.len());
    let wrong: Vec<String> = cases.iter().zip(said).filter(|((_, _, want), got)| !got[2].as_str().is_some_and(|t| t.starts_with(want.as_str()))).map(|((s, b, want), got)| format!("{s} {b:?}: {} against {want}", got[2])).collect();
    assert_eq!(wrong, Vec::<String>::new(), "an answer said otherwise than it means");
    let twice: Vec<String> = cases.iter().zip(said).filter(|(_, got)| got[3] != json!(1)).map(|((s, b, _), got)| format!("{s} {b:?}: {} posts", got[3])).collect();
    assert_eq!(twice, Vec::<String>::new(), "one press, one post, whatever the answer");
    assert_eq!(release(&bench), "0", "the stand-in answered every press: nothing reached the plant");
    // The object pressed, left and selected again while its post is out: the answer said there.
    zero(&bench);
    page.wait_for(&format!("(() => {{ const b = {RELEASE}; return b && !b.disabled ? true : null; }})()"), Duration::from_secs(20));
    let before = writes(&mut page);
    page.eval(r#"(() => { const f = window.fetch; window.fetch = (...a) => String(a[0]).includes("/api/opc/write") ? new Promise((ok, no) => setTimeout(() => f(...a).then(ok, no), 1500)) : f(...a); document.querySelector('.side .actions button[data-action="Release"]').click(); return true; })()"#);
    page.eval(r#"document.getElementById("outlet-2").dispatchEvent(new MouseEvent("click", { bubbles: true })); true"#);
    page.wait_for(r#"document.querySelector('.side .sel-title')?.dataset.id === "outlet-2" || null"#, Duration::from_secs(10));
    page.eval(r#"document.getElementById("outlet-3").dispatchEvent(new MouseEvent("click", { bubbles: true })); true"#);
    page.wait_for(r#"document.querySelector('.side .sel-title')?.dataset.id === "outlet-3" || null"#, Duration::from_secs(10));
    let said = page.wait_for(r#"(() => { const t = document.querySelector('.side .write-note [data-action="Release"]')?.textContent ?? ""; return t.startsWith("Release: written") ? t : null; })()"#, Duration::from_secs(10));
    assert!(said.as_str().unwrap().starts_with("Release: written"), "{said}");
    assert!(wait(Duration::from_secs(10), || release(&bench) == "1"), "the write landed");
    one_post(&mut page, before, "pressed, left and selected again");
    // The button of the panel built again while the post was out, freed once its answer came.
    let freed = page.wait_for(&format!("(() => {{ const b = {RELEASE}; return b && !b.disabled && document.querySelector('.side .actions button[data-action=\"Release\"]').dataset.busy === undefined ? true : null; }})()"), Duration::from_secs(10));
    assert_eq!(freed, json!(true), "the release's button on the panel built again, the switch's again");
    drop(page);
    host.stop();
}

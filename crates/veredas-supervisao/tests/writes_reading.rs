//! C-054, the sources' half (`writes_reading`): supervisão has no write path of its own, read from its sources with
//! no host and no browser, so the gate of every member whose change can move it (a portal member
//! named like one of supervisão's, a path the sources name) runs it. Its library's and
//! executable's sources name of core and portal only what supervisão reads and joins with (an
//! allow-list of paths, `ALLOWED`), reach portal's values by reviewed names alone
//! (`PORTAL_MEMBERS`, against portal's own list of public members read from its sources), never
//! arm, write a tag, send, open a file to write or run a program, and name the write routes only
//! in the pass-through's list; the page posts one route, portal's. The browser half, the wire and
//! the page, is `writes::`.

use std::collections::{BTreeMap, BTreeSet};

/// What supervisão's sources may name of core and of portal: the reading and serving it does,
/// nothing that writes, dials or parses a project from text. A path is written whole, as from the
/// crate's root. Of portal, since the join: its project's reading, and its peer client and shared
/// instance (`peer`, `shared`), the one way the host reaches a session; what the client's values
/// answer to is judged by name below (`PORTAL_MEMBERS`).
pub(crate) const ALLOWED: &[&str] = &[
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
pub(crate) const JUDGED: &[&str] = &["veredas_core", "veredas_portal", "std::fs", "std::io", "std::process", "std::net", "std::os", "tokio::fs", "tokio::io", "tokio::process", "tokio::net"];

/// The crate roots whose paths are judged; every other root the sources can name is reviewed whole
/// in `REVIEWED_ROOTS`.
pub(crate) const JUDGED_ROOTS: &[&str] = &["std", "tokio", "veredas_core", "veredas_portal"];

/// The crate roots supervisão's sources may name without a path being judged, each reviewed: the
/// server (`axum`, `tokio_stream`: it serves, it dials nothing), data (`serde`, `serde_json`,
/// `toml`, `chrono`, `roxmltree`, `thiserror`, and `schemars`, whose derive describes the two
/// files' types for their forms, C-055: no file, no socket, no program), and Rust's `core`.
pub(crate) const REVIEWED_ROOTS: &[&str] = &["axum", "chrono", "core", "roxmltree", "schemars", "serde", "serde_json", "thiserror", "tokio_stream", "toml"];

/// Rust's keywords, strict and reserved, every edition's (the Reference's list): none is a path's
/// segment but `crate`, `self`, `Self` and `super`, so `if ::std::fs::write(..)` names `std::fs::write`.
pub(crate) const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "static", "struct", "trait", "true", "type", "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "gen", "macro", "override",
    "priv", "try", "typeof", "unsized", "virtual", "yield",
];

pub(crate) fn judged(p: &str) -> bool {
    JUDGED.iter().any(|j| p == *j || p.strip_prefix(j).is_some_and(|r| r.starts_with("::")))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    Word,
    Raw,
    Punct,
    Lit,
}

/// A token of a source as the Rust lexer reads it: comments are none (a doc comment is an
/// attribute's string), a raw identifier is its name (`r#fs` is `fs`, its kind saying it was raw),
/// `::` is one token and a group's delimiters are tokens of their own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tok {
    pub(crate) kind: Kind,
    pub(crate) text: String,
}

impl Tok {
    /// A path's segment: an identifier, raw or not, that is no keyword (`crate`, `self`, `Self`
    /// and `super` are segments).
    pub(crate) fn segment(&self) -> bool {
        self.kind == Kind::Raw || (self.kind == Kind::Word && !KEYWORDS.contains(&self.text.as_str()))
    }
    pub(crate) fn is(&self, punct: &str) -> bool {
        self.kind == Kind::Punct && self.text == punct
    }
    pub(crate) fn keyword(&self, word: &str) -> bool {
        self.kind == Kind::Word && self.text == word
    }
}

pub(crate) fn lex(text: &str) -> Vec<Tok> {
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
pub(crate) struct Import {
    pub(crate) path: String,
    pub(crate) name: String,
    pub(crate) renamed: bool,
    pub(crate) glob: bool,
}

/// One `use` tree read from `toks[*i]` under `prefix`: a leading `::`, segments joined by `::`, then
/// a group `{..}`, a glob, `self`, or a name with or without `as`; a tree opening with `{` is a group.
pub(crate) fn use_tree(toks: &[Tok], i: &mut usize, prefix: &[String], out: &mut Vec<Import>) -> Result<(), String> {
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
pub(crate) fn imports(toks: &[Tok]) -> Result<Imports, String> {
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
pub(crate) fn runs(toks: &[Tok], skip: &[(usize, usize)]) -> Vec<Vec<String>> {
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
pub(crate) fn unfollowed_roots(toks: &[Tok]) -> Vec<String> {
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
pub(crate) fn expand(path: &str, local: &BTreeMap<String, String>, wide: &BTreeMap<String, BTreeSet<String>>, depth: usize) -> BTreeSet<String> {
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
pub(crate) struct Reading {
    pub(crate) named: Vec<(String, String)>,
    pub(crate) refused: Vec<String>,
}

pub(crate) fn read_sources(files: &[(String, String)]) -> Reading {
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
pub(crate) fn holds(toks: &[Tok], word: &str) -> bool {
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
pub(crate) const PORTAL_MEMBERS: &[&str] = &[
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
pub(crate) fn portal_members() -> BTreeSet<String> {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../veredas-portal/src");
    let mut out = BTreeSet::new();
    for path in rust_files(&src) {
        out.extend(public_members(&lex(&std::fs::read_to_string(&path).unwrap())));
    }
    out
}

pub(crate) fn public_members(toks: &[Tok]) -> BTreeSet<String> {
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
pub(crate) fn names_held(toks: &[Tok]) -> BTreeSet<String> {
    toks.iter().filter(|t| t.segment()).map(|t| t.text.clone()).collect()
}

pub(crate) fn rust_files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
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
fn supervisao_s_sources_name_no_write_path_and_reach_portal_by_reviewed_names_alone() {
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
}

/// The code portal answers a write's refusal with, by the refusal's name (`Disarmed`,
/// `NotWritable`, `NotSent`, `Unconfirmed`), read off its own mapping (`refused_code` in its
/// `serve.rs`, which the instance runs: another process, its function out of reach of a test).
pub(crate) fn refused_code(name: &str) -> u16 {
    let text = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../veredas-portal/src/serve.rs")).unwrap();
    let f = text.find("pub fn refused_code").expect("portal's mapping of a write's refusals");
    let body = &text[f..f + text[f..].find("\n}\n").unwrap()];
    let line = body.lines().find(|l| l.contains(&format!("WriteError::{name}"))).unwrap_or_else(|| panic!("{name} in portal's mapping: {body}"));
    line[line.find("=> ").unwrap() + 3..].trim_end_matches(',').trim().parse().unwrap()
}

#[test]
fn portal_s_codes_for_a_write_s_refusals_are_read_from_its_source() {
    let codes: Vec<u16> = ["Disarmed", "NotWritable", "NotSent", "Unconfirmed"].iter().map(|n| refused_code(n)).collect();
    assert!(codes.iter().all(|c| (400..600).contains(c)), "{codes:?}");
}

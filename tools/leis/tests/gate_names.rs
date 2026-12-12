//! The names in the runner's file (contract C-300, with `gate.rs`). An override of
//! `.config/nextest.toml` places the tests its filter names: behind the machine's lock, in a group,
//! under a longer limit. A filter that names a test no longer in the tree places nothing and says
//! nothing: Oficina's second timed test was renamed and ran outside its group until 0eb02b1b.
//! Here every package, test binary and test an override names is looked for in the tree's own
//! sources, read as Rust: a test is a function with a `test` attribute, named by its modules from
//! its binary's root file, as the runner names it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// A filter of the runner's, as far as an override of this repository's uses its language.
#[derive(Debug, Clone, PartialEq)]
enum Filter {
    Or(Vec<Filter>),
    And(Vec<Filter>),
    Not(Box<Filter>),
    /// A set by its word and its argument: `test(a_name)`.
    Is(String, String),
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Open,
    Close,
    And,
    Or,
    Not,
    Is(String, String),
}

fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        at += 1;
        match c {
            c if c.is_whitespace() => {}
            '(' => out.push(Token::Open),
            ')' => out.push(Token::Close),
            '&' => out.push(Token::And),
            '|' => out.push(Token::Or),
            '!' => out.push(Token::Not),
            c if c.is_ascii_alphabetic() || c == '_' => {
                let from = at - 1;
                while at < chars.len() && (chars[at].is_ascii_alphanumeric() || chars[at] == '_') {
                    at += 1;
                }
                let word: String = chars[from..at].iter().collect();
                match word.as_str() {
                    "not" => out.push(Token::Not),
                    "and" => out.push(Token::And),
                    "or" => out.push(Token::Or),
                    _ => {
                        if chars.get(at) != Some(&'(') {
                            return Err(format!("`{word}` is not read: a set is a word and its argument in brackets"));
                        }
                        let close = (at + 1..chars.len()).find(|&i| chars[i] == ')').ok_or(format!("`{word}(` is not closed"))?;
                        out.push(Token::Is(word, chars[at + 1..close].iter().collect()));
                        at = close + 1;
                    }
                }
            }
            other => return Err(format!("`{other}` is not read")),
        }
    }
    Ok(out)
}

struct Reader {
    tokens: Vec<Token>,
    at: usize,
}

impl Reader {
    fn take(&mut self, want: &Token) -> bool {
        let there = self.tokens.get(self.at) == Some(want);
        if there {
            self.at += 1;
        }
        there
    }

    fn or(&mut self) -> Result<Filter, String> {
        let mut all = vec![self.and()?];
        while self.take(&Token::Or) {
            all.push(self.and()?);
        }
        Ok(if all.len() == 1 { all.remove(0) } else { Filter::Or(all) })
    }

    fn and(&mut self) -> Result<Filter, String> {
        let mut all = vec![self.unary()?];
        while self.take(&Token::And) {
            all.push(self.unary()?);
        }
        Ok(if all.len() == 1 { all.remove(0) } else { Filter::And(all) })
    }

    fn unary(&mut self) -> Result<Filter, String> {
        let token = self.tokens.get(self.at).cloned();
        self.at += 1;
        match token {
            Some(Token::Not) => Ok(Filter::Not(Box::new(self.unary()?))),
            Some(Token::Open) => {
                let inner = self.or()?;
                if !self.take(&Token::Close) {
                    return Err("a `(` is not closed".to_string());
                }
                Ok(inner)
            }
            Some(Token::Is(word, name)) => Ok(Filter::Is(word, name)),
            Some(other) => Err(format!("{other:?} stands where a set is expected")),
            None => Err("the filter ends where a set is expected".to_string()),
        }
    }
}

fn filter(text: &str) -> Result<Filter, String> {
    let mut reader = Reader { tokens: tokens(text)?, at: 0 };
    let read = reader.or()?;
    if reader.at != reader.tokens.len() {
        return Err(format!("{:?} stands after the filter's end", reader.tokens[reader.at]));
    }
    Ok(read)
}

/// What one way through a filter says is there: tests of these names at once, in this binary, of
/// this package.
#[derive(Debug, Clone, Default, PartialEq)]
struct Claim {
    packages: Vec<String>,
    binaries: Vec<String>,
    tests: Vec<String>,
}

impl Claim {
    fn add(&mut self, word: &str, name: &str) -> Result<(), String> {
        // A name as it is written in the sources and in a manifest. The runner's matchers (`=`,
        // `~`, `/a regex/`, `#a glob`, a glob's own signs in a package's or a binary's name) are
        // refused: this check reads names.
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ':')) {
            return Err(format!("`{word}({name})` is a matcher this check does not read: a plain name alone"));
        }
        match word {
            "package" => self.packages.push(name.to_string()),
            "binary" => self.binaries.push(name.to_string()),
            "test" => self.tests.push(name.to_string()),
            _ => return Err(format!("`{word}({name})` is a set this check does not read: `package`, `binary` and `test` alone")),
        }
        Ok(())
    }
}

/// What a `not` takes out, read like any other part of a filter (its sets and its names held to
/// the same shape) and not looked for: a name there that is no test takes nothing out.
fn read_only(filter: &Filter) -> Result<(), String> {
    match filter {
        Filter::Is(word, name) => Claim::default().add(word, name),
        Filter::And(all) | Filter::Or(all) => all.iter().try_for_each(read_only),
        Filter::Not(inner) => read_only(inner),
    }
}

/// Every way through `filter`, each with the sets that stand beside it in its conjunctions. A
/// `not` is a way of its own: it names what stands beside it, and nothing when it stands alone.
fn claims(filter: &Filter, mut so_far: Claim, out: &mut Vec<Claim>) -> Result<(), String> {
    match filter {
        Filter::Is(word, name) => {
            so_far.add(word, name)?;
            out.push(so_far);
        }
        Filter::And(all) => {
            for one in all {
                if let Filter::Is(word, name) = one {
                    so_far.add(word, name)?;
                }
            }
            let rest: Vec<&Filter> = all.iter().filter(|one| !matches!(one, Filter::Is(..))).collect();
            if rest.is_empty() {
                out.push(so_far);
            } else {
                for one in rest {
                    claims(one, so_far.clone(), out)?;
                }
            }
        }
        Filter::Or(all) => {
            for one in all {
                claims(one, so_far.clone(), out)?;
            }
        }
        Filter::Not(inner) => {
            read_only(inner)?;
            out.push(so_far);
        }
    }
    Ok(())
}

/// A workspace's members and, for each one asked about, its tests as its sources state them.
struct Tree {
    members: BTreeMap<String, PathBuf>,
    /// A package's test binaries, each with its tests' names.
    read: BTreeMap<String, Vec<(String, Vec<String>)>>,
    /// What could not be read, so a test that may be there is never taken as missing in silence.
    unread: Vec<String>,
    /// For each member read, every source file its own test binaries hold: a root and the modules
    /// reached from it. A file another member's binary reaches is not this member's.
    files: BTreeMap<String, BTreeSet<PathBuf>>,
    /// For each member read, the modules its test targets declare in a form this check does not
    /// place: said by name, so a file such a module compiles is never taken as held or as left
    /// out by a guess.
    unplaced: BTreeMap<String, Vec<String>>,
}

impl Tree {
    fn open(root: &Path) -> Tree {
        let manifest: toml::Table = toml::from_str(&fs::read_to_string(root.join("Cargo.toml")).unwrap()).unwrap();
        let mut members = BTreeMap::new();
        for member in manifest["workspace"]["members"].as_array().unwrap() {
            let dir = root.join(member.as_str().unwrap());
            let own: toml::Table = toml::from_str(&fs::read_to_string(dir.join("Cargo.toml")).unwrap()).unwrap();
            members.insert(own["package"]["name"].as_str().unwrap().to_string(), dir);
        }
        Tree { members, read: BTreeMap::new(), unread: Vec::new(), files: BTreeMap::new(), unplaced: BTreeMap::new() }
    }

    /// The test binaries of a member, as cargo finds them: the library, the executables, every
    /// file and every folder with a `main.rs` under `tests/` (under `src/bin/` for an executable),
    /// and a target the manifest names, at its `path` or where cargo looks for one of its name. A
    /// manifest that says `autotests = false` (or `autobins = false`) has only the targets it
    /// names: a file under `tests/` is then a binary of its own no longer, nor `src/main.rs` an
    /// executable. A target the manifest
    /// switches off (`test = false`) is no test binary at all: cargo runs no test of it. One with
    /// `harness = false` is compiled, so its files are held, and is its own program: the runner
    /// lists no `#[test]` of it.
    fn binaries(&mut self, package: &str) -> &[(String, Vec<String>)] {
        if !self.read.contains_key(package) {
            let dir = self.members[package].clone();
            let manifest: toml::Table = toml::from_str(&fs::read_to_string(dir.join("Cargo.toml")).unwrap()).unwrap();
            let named = |table: &str| -> Vec<toml::Value> {
                match manifest.get(table) {
                    Some(toml::Value::Array(all)) => all.clone(),
                    Some(one) => vec![one.clone()],
                    None => Vec::new(),
                }
            };
            let says = |target: &toml::Value, key: &str| target.get(key).and_then(toml::Value::as_bool);
            let library = manifest.get("lib").and_then(|l| l.get("name")).and_then(toml::Value::as_str).map_or(package.replace('-', "_"), str::to_string);
            // Each root with its kind (`lib`, `bin`, `test`), as the manifest's tables name them.
            let mut roots: Vec<(&str, String, PathBuf)> = vec![("lib", library.clone(), dir.join("src/lib.rs"))];
            let found = |key: &str| manifest.get("package").and_then(|p| p.get(key)).and_then(toml::Value::as_bool).unwrap_or(true);
            // `src/main.rs` is the executable of the package's name, found as the others are.
            if found("autobins") {
                roots.push(("bin", package.to_string(), dir.join("src/main.rs")));
            }
            for (kind, folder) in [("bin", "src/bin"), ("test", "tests")] {
                if !found(if kind == "bin" { "autobins" } else { "autotests" }) {
                    continue;
                }
                let mut entries: Vec<PathBuf> = fs::read_dir(dir.join(folder)).map(|all| all.map(|e| e.unwrap().path()).collect()).unwrap_or_default();
                entries.sort();
                for path in entries {
                    let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
                    if path.extension().is_some_and(|e| e == "rs") {
                        roots.push((kind, stem, path));
                    } else {
                        roots.push((kind, stem, path.join("main.rs")));
                    }
                }
            }
            // A target the manifest names: at its `path`, else where cargo looks for one of that
            // name, `<folder>/<name>.rs` or `<folder>/<name>/main.rs`.
            for (kind, folder) in [("bin", "src/bin"), ("test", "tests")] {
                for target in named(kind) {
                    let Some(name) = target.get("name").and_then(toml::Value::as_str) else { continue };
                    let root = match target.get("path").and_then(toml::Value::as_str) {
                        Some(path) => dir.join(path),
                        None => [dir.join(folder).join(format!("{name}.rs")), dir.join(folder).join(name).join("main.rs")]
                            .into_iter()
                            .chain((kind == "bin" && name == package).then(|| dir.join("src/main.rs")))
                            .find(|f| f.is_file())
                            .unwrap_or_default(),
                    };
                    // One target a kind and a name: a target the manifest places takes the
                    // place of the one cargo would have found of that name.
                    roots.retain(|(its, known, _)| !(*its == kind && known == name));
                    roots.push((kind, name.to_string(), root));
                }
            }
            // What the manifest says of a root, by its kind and name: `test = false`, `harness = false`.
            let said = |kind: &str, name: &str, key: &str| named(kind).iter().filter(|t| kind == "lib" || t.get("name").and_then(toml::Value::as_str) == Some(name)).find_map(|t| says(t, key));
            let (mut binaries, mut held, mut unplaced) = (Vec::new(), BTreeSet::new(), Vec::new());
            for (kind, name, root) in roots {
                if root.is_file() && said(kind, &name, "test") != Some(false) {
                    let mut tests = Vec::new();
                    let below = root.parent().unwrap().to_path_buf();
                    // What a library or an executable declares in a form not placed is no matter
                    // of the test files: only a test target's is kept.
                    let mut aside = Vec::new();
                    let mut sinks = Sinks { unread: &mut self.unread, seen: &mut held, unplaced: if kind == "test" { &mut unplaced } else { &mut aside } };
                    read_file(&root, &below, &mut Vec::new(), &mut tests, &mut sinks);
                    if said(kind, &name, "harness") == Some(false) {
                        tests.clear();
                    }
                    binaries.push((name, tests));
                }
            }
            self.read.insert(package.to_string(), binaries);
            self.files.insert(package.to_string(), held);
            self.unplaced.insert(package.to_string(), unplaced);
        }
        &self.read[package]
    }

    /// Why `claim` names nothing of the tree, if it names nothing.
    fn fault(&mut self, claim: &Claim) -> Option<String> {
        let one = |names: &[String]| {
            let mut names = names.to_vec();
            names.sort();
            names.dedup();
            names
        };
        let written = |word: &str, names: &[String]| names.iter().map(|n| format!("`{word}({n})`")).collect::<Vec<_>>().join(" & ");
        let (packages, binaries) = (one(&claim.packages), one(&claim.binaries));
        let package = match packages.as_slice() {
            [] => {
                let named: Vec<String> = [written("binary", &binaries), written("test", &claim.tests)].into_iter().filter(|w| !w.is_empty()).collect();
                if named.is_empty() {
                    return Some("a `not` standing alone names no package: every way through a filter names its package".to_string());
                }
                return Some(format!("{} names no package: a name is looked for in its package's sources", named.join(" & ")));
            }
            [package] => package.clone(),
            _ => return Some(format!("{} are two packages at once", written("package", &packages))),
        };
        if !self.members.contains_key(&package) {
            return Some(format!("`package({package})` is no member of the workspace"));
        }
        if binaries.len() > 1 {
            return Some(format!("{} are two binaries at once", written("binary", &binaries)));
        }
        let binary = binaries.first();
        let there = self.binaries(&package);
        if let Some(binary) = binary
            && !there.iter().any(|(name, _)| name == binary)
        {
            return Some(format!("`binary({binary})` is no test binary of `{package}`"));
        }
        if claim.tests.is_empty() {
            return None;
        }
        let found = there
            .iter()
            .filter(|(name, _)| binary.is_none_or(|b| b == name))
            .flat_map(|(_, tests)| tests)
            .any(|test| claim.tests.iter().all(|part| test.contains(part.as_str())));
        if found {
            return None;
        }
        Some(format!("{} names no test of `{package}`{}", written("test", &claim.tests), binary.map_or(String::new(), |b| format!(" in `binary({b})`"))))
    }
}

/// Where a reading leaves what it meets beside the tests' names.
struct Sinks<'a> {
    /// What could not be read.
    unread: &'a mut Vec<String>,
    /// Every source file read.
    seen: &'a mut BTreeSet<PathBuf>,
    /// The modules declared in a form this check does not place.
    unplaced: &'a mut Vec<String>,
}

/// The tests of one source file and of the modules it declares, each by its modules' names and its
/// own. `below` is the folder where a module this file declares without a body keeps its file.
fn read_file(file: &Path, below: &Path, modules: &mut Vec<String>, out: &mut Vec<String>, sinks: &mut Sinks) {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) => return sinks.unread.push(format!("{} is not read: {e}", file.display())),
    };
    sinks.seen.insert(fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf()));
    match syn::parse_file(&text) {
        Ok(parsed) => read_items(&parsed.items, file, file.parent().unwrap(), below, modules, out, sinks),
        Err(e) => sinks.unread.push(format!("{} is not read as Rust: {e}", file.display())),
    }
}

/// An identifier as rustc names the thing: its raw spelling is its plain one (`r#x` is `x`), for
/// a module's file and folder, a test's name and an attribute's.
fn plain(written: &syn::Ident) -> String {
    syn::ext::IdentExt::unraw(written).to_string()
}

/// Whether `written` is the one word `word`, as rustc reads an attribute's name.
fn is_word(written: &syn::Path, word: &str) -> bool {
    written.get_ident().is_some_and(|name| plain(name) == word)
}

/// Where a module's `#[path]` puts its file, read from `base`.
fn placed(module: &syn::ItemMod, base: &Path) -> Option<PathBuf> {
    module.attrs.iter().find(|a| is_word(a.path(), "path")).and_then(|a| match &a.meta {
        syn::Meta::NameValue(pair) => match &pair.value {
            syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(text), .. }) => Some(base.join(text.value())),
            _ => None,
        },
        _ => None,
    })
}

/// Whether a module carries a `cfg_attr` that gives it a `path`: which file rustc reads then turns
/// on the condition, which this check does not judge.
fn path_by_condition(module: &syn::ItemMod) -> bool {
    // A `cfg_attr` is its condition, then the attributes it gives: one of them `path = …`, or a
    // `cfg_attr` that gives one in turn. The arguments are read as attributes are written, so a
    // string is one piece whatever it holds; arguments that do not read so are taken as giving
    // a path, which says the module and never passes it.
    fn gives_path(list: &syn::MetaList) -> bool {
        let Ok(parts) = list.parse_args_with(syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated) else {
            return true;
        };
        parts.iter().skip(1).any(|given| match given {
            syn::Meta::NameValue(pair) => is_word(&pair.path, "path"),
            syn::Meta::List(inner) => is_word(&inner.path, "cfg_attr") && gives_path(inner),
            syn::Meta::Path(_) => false,
        })
    }
    module.attrs.iter().any(|a| is_word(a.path(), "cfg_attr") && matches!(&a.meta, syn::Meta::List(list) if gives_path(list)))
}

fn unplaced_by_condition(file: &Path, module: &syn::ItemMod) -> String {
    format!(
        "{}: the module `{}` is given its `path` by a `cfg_attr`: this check does not place it; give it a plain `#[path]`",
        file.display(),
        plain(&module.ident)
    )
}

/// A module written in place that carries a `#[path]` of its own: rustc reads what it declares
/// from the folder that `#[path]` names, which this check does not follow.
fn unplaced_in_place(file: &Path, module: &syn::ItemMod) -> String {
    format!(
        "{}: the module `{}` is written in place and carries a `#[path]`: this check does not place what it declares; give the `#[path]` to each module inside it",
        file.display(),
        plain(&module.ident)
    )
}

/// The modules declared inside a body (a function's, a method's, a constant's), where rustc takes
/// a module in a file of its own only by `#[path]`: the file is compiled, so it is held, with what
/// it declares in turn; a `#[test]` there is no test this check names. `base` is the folder a
/// `#[path]` is read from: the declaring file's, and below it a folder for each module written in
/// place around the declaration, as rustc places it. A module declared in a macro's arguments is
/// not placed: whether it is compiled is the macro's to decide, so it is said by name.
struct Within<'a, 'b> {
    file: &'a Path,
    base: PathBuf,
    macro_called: Option<String>,
    sinks: &'a mut Sinks<'b>,
}

impl<'ast> syn::visit::Visit<'ast> for Within<'_, '_> {
    fn visit_item_mod(&mut self, module: &'ast syn::ItemMod) {
        if path_by_condition(module) {
            self.sinks.unplaced.push(unplaced_by_condition(self.file, module));
        } else if let Some(called) = &self.macro_called {
            if module.content.is_none() {
                self.sinks.unplaced.push(format!(
                    "{}: the module `{}` is declared in the arguments of the macro `{called}`: this check does not place it; declare it outside the macro",
                    self.file.display(),
                    plain(&module.ident)
                ));
            } else {
                syn::visit::visit_item_mod(self, module);
            }
        } else if module.content.is_some() {
            if module.attrs.iter().any(|a| is_word(a.path(), "path")) {
                self.sinks.unplaced.push(unplaced_in_place(self.file, module));
            } else {
                self.base.push(plain(&module.ident));
                syn::visit::visit_item_mod(self, module);
                self.base.pop();
            }
        } else if let Some(file) = placed(module, &self.base).filter(|f| f.is_file()) {
            let below = file.parent().unwrap().to_path_buf();
            read_file(&file, &below, &mut Vec::new(), &mut Vec::new(), self.sinks);
        }
    }

    /// A macro's arguments that read as items: a module they declare in a file of its own is
    /// said by name and not followed. Arguments that are no items are not read.
    fn visit_macro(&mut self, called: &'ast syn::Macro) {
        if let Ok(written) = syn::parse2::<syn::File>(called.tokens.clone()) {
            let name = called.path.segments.iter().map(|s| plain(&s.ident)).collect::<Vec<_>>().join("::");
            let outer = self.macro_called.replace(name);
            for item in &written.items {
                self.visit_item(item);
            }
            self.macro_called = outer;
        }
    }
}

/// `file` is the file the items are written in; `beside` the folder a `#[path]` among them is read
/// from; `below` the folder where a module they declare without a body keeps its file.
fn read_items(items: &[syn::Item], file: &Path, beside: &Path, below: &Path, modules: &mut Vec<String>, out: &mut Vec<String>, sinks: &mut Sinks) {
    use syn::visit::Visit;
    for item in items {
        match item {
            syn::Item::Fn(function) => {
                // `#[test]`, and a runtime's own (`#[tokio::test(...)]`): an attribute whose last
                // word is `test`.
                if function.attrs.iter().any(|a| a.path().segments.last().is_some_and(|s| plain(&s.ident) == "test")) {
                    let mut name = modules.clone();
                    name.push(plain(&function.sig.ident));
                    out.push(name.join("::"));
                }
                Within { file, base: beside.to_path_buf(), macro_called: None, sinks: &mut *sinks }.visit_block(&function.block);
            }
            syn::Item::Mod(module) => {
                let name = plain(&module.ident);
                modules.push(name.clone());
                match &module.content {
                    // Its `path` given by a `cfg_attr`: not placed, said by name.
                    _ if path_by_condition(module) => sinks.unplaced.push(unplaced_by_condition(file, module)),
                    // Written in place with a `#[path]` of its own: not placed, said by name.
                    Some(_) if module.attrs.iter().any(|a| is_word(a.path(), "path")) => sinks.unplaced.push(unplaced_in_place(file, module)),
                    // Written in place: what it declares, by name or by `#[path]`, is read from
                    // the folder of its name.
                    Some((_, inner)) => read_items(inner, file, &below.join(&name), &below.join(&name), modules, out, sinks),
                    None => {
                        // A module in a file of its own: where `#[path]` puts it, else `<name>.rs`
                        // or `<name>/mod.rs` below. One that is not there (kept for another
                        // platform, or written by a build) is passed by.
                        let found = match placed(module, beside) {
                            Some(file) => Some((file.clone(), file.parent().unwrap().to_path_buf())),
                            None => [below.join(format!("{name}.rs")), below.join(&name).join("mod.rs")].into_iter().find(|f| f.is_file()).map(|f| (f, below.join(&name))),
                        };
                        if let Some((file, its_below)) = found.filter(|(f, _)| f.is_file()) {
                            read_file(&file, &its_below, modules, out, sinks);
                        }
                    }
                }
                modules.pop();
            }
            other => Within { file, base: beside.to_path_buf(), macro_called: None, sinks: &mut *sinks }.visit_item(other),
        }
    }
}

/// What the overrides of a runner's file name that the tree under `root` does not hold: one
/// finding a line, none when every package, test binary and test named is there.
fn names_missing(root: &Path, runner: &str) -> Vec<String> {
    let file: toml::Table = toml::from_str(runner).unwrap();
    let mut tree = Tree::open(root);
    let mut out = Vec::new();
    for (profile, settings) in file["profile"].as_table().unwrap() {
        let overrides = settings.get("overrides").and_then(toml::Value::as_array).cloned().unwrap_or_default();
        for (at, one) in overrides.iter().enumerate() {
            let here = format!("override {at} of `{profile}`");
            let Some(text) = one.get("filter").and_then(toml::Value::as_str) else {
                out.push(format!("{here} has no filter"));
                continue;
            };
            let mut all = Vec::new();
            match filter(text).and_then(|read| claims(&read, Claim::default(), &mut all)) {
                Ok(()) => out.extend(all.iter().filter_map(|claim| tree.fault(claim)).map(|fault| format!("{here}: {fault}"))),
                Err(e) => out.push(format!("{here}: {e}")),
            }
        }
    }
    out.extend(tree.unread);
    out.dedup();
    out
}

/// Folders under a member's `tests/` whose Rust files are a test's input, not its code: read as
/// text by the tests beside them, compiled by cargo only where a test names one as a module. A
/// folder joins this list on its member's word, with what its files are.
const INPUTS: &[&str] = &[
    // The ORCL front end's conformance programs (C-156): `lowering` reads each as the text it
    // lowers, and compiles some as modules to run them as Rust beside the lowered form.
    "crates/orcl-front/tests/programs",
];

/// The Rust files under a member's `tests/` that none of its test binaries holds, one finding a
/// line; `inputs` are the folders whose files are a test's input. Cargo compiles a file there only
/// as a test target's root or as a module reached from one. In a crate whose tests are one program
/// with its files left in place (`autotests = false`, a `tests/suite.rs` naming each file), a file
/// the program does not name is compiled by nothing and says nothing: its tests are gone and every
/// run is green.
fn test_files_left_out(root: &Path, inputs: &[&str]) -> Vec<String> {
    let mut tree = Tree::open(root);
    let members: Vec<(String, PathBuf)> = tree.members.iter().map(|(name, dir)| (name.clone(), dir.clone())).collect();
    let mut out = Vec::new();
    for (package, dir) in members {
        tree.binaries(&package);
        let (mut folders, mut files) = (vec![dir.join("tests")], Vec::new());
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(&folder).into_iter().flatten() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    files.push(path);
                }
            }
        }
        files.sort();
        for file in files {
            let written = file.strip_prefix(root).unwrap_or(&file);
            if !inputs.iter().any(|folder| written.starts_with(folder)) && !tree.files[&package].contains(&fs::canonicalize(&file).unwrap_or_else(|_| file.clone())) {
                out.push(format!("`{}` is in no test binary of `{package}`", written.display()));
            }
        }
        out.extend(tree.unplaced[&package].iter().cloned());
    }
    out.extend(tree.unread);
    out
}

#[test]
fn every_rust_file_under_a_member_s_tests_is_in_one_of_its_test_binaries() {
    assert_eq!(
        test_files_left_out(&repo(), INPUTS),
        Vec::<String>::new(),
        "a file under `tests/` that no test binary names is compiled by nothing: name it in the crate's test program (`tests/suite.rs`), or remove it"
    );
}

#[test]
fn every_folder_of_inputs_is_there_and_holds_a_rust_file_no_test_binary_compiles() {
    let all = test_files_left_out(&repo(), &[]);
    for folder in INPUTS {
        assert!(repo().join(folder).is_dir(), "`{folder}` is listed as a folder of inputs and is no folder");
        assert!(all.iter().any(|finding| finding.starts_with(&format!("`{folder}/"))), "`{folder}` is listed as a folder of inputs and every Rust file in it is compiled: the exception is spent");
    }
}

/// A member whose tests are one program with its files left in place, as `.zen/practice.md` has
/// the form: `autotests = false`, a `tests/suite.rs` naming the shared module and one test file,
/// which declares a module beside itself. The root also places modules by `#[path]` where rustc
/// reads each from a folder of its own: in a function's body, in a method's and a constant's, in a
/// module written in place (at the file's top and inside a body, read from the folder of that
/// module's name), and in the bodies of a file the root declares by plain `mod`, read from that
/// file's own folder. Beside them what nothing names: a second test
/// file, a file in a folder, a folder with a `main.rs`, a folder of inputs and one whose name only
/// begins like it, and two files at the top that a module written in place would be misread
/// into; the package's executable and one under `src/bin/`; and a second member, earlier by
/// name, whose own test reaches the first's `b.rs`.
fn planted_program(name: &str, manifest: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("program-{name}"));
    let _ = fs::remove_dir_all(&root);
    for (path, text) in [
        ("Cargo.toml", "[workspace]\nmembers = [\"crates/aaa\", \"crates/veredas-tres\"]\n"),
        ("crates/aaa/Cargo.toml", "[package]\nname = \"aaa\"\n"),
        ("crates/aaa/tests/x.rs", "#[path = \"../../veredas-tres/tests/b.rs\"]\nmod b;\n"),
        ("crates/veredas-tres/Cargo.toml", manifest),
        ("crates/veredas-tres/src/lib.rs", "pub fn f() {}\n"),
        ("crates/veredas-tres/src/main.rs", "fn main() {}\n#[test]\nfn in_main() {}\n"),
        ("crates/veredas-tres/src/bin/tool.rs", "fn main() {}\n#[test]\nfn in_tool() {}\n"),
        (
            "crates/veredas-tres/tests/suite.rs",
            "#[path = \"common/mod.rs\"]\nmod common;\n#[path = \"a.rs\"]\nmod a;\nfn helper() {\n    #[path = \"infn.rs\"]\n    mod infn;\n}\n\
             mod m {\n    #[path = \"y.rs\"]\n    mod y;\n}\nfn deeper() {\n    mod n {\n        #[path = \"z.rs\"]\n        mod z;\n    }\n}\n\
             struct S;\nimpl S {\n    fn in_a_method() {\n        #[path = \"inimpl.rs\"]\n        mod inimpl;\n    }\n}\n\
             const C: u8 = {\n    #[path = \"inconst.rs\"]\n    mod inconst;\n    0\n};\nmod plainly;\n\
             macro_rules! k {\n    ($($t:tt)*) => { $($t)* };\n}\nfn after_a_macro() {\n    k! {\n        fn written() {}\n    }\n    #[path = \"aftermacro.rs\"]\n    mod aftermacro;\n}\n\
             #[doc(alias = \"path\")]\nmod documented;\n#[cfg_attr(all(), allow(pathological))]\nmod allowed;\n#[cfg_attr(feature = \"path\", allow(dead_code))]\nmod featured;\n#[custom(first, path = \"nowhere.rs\")]\nmod custom;\n\
             #[r#path = \"rawly/placed.rs\"]\nmod rawly;\n#[cfg_attr(path = \"x\", allow(dead_code))]\nmod conditioned;\n#[cfg_attr(all(), custom(first, path = \"nowhere.rs\"))]\nmod given_a_list;\n\
             mod r#rawmod;\nmod r#rawplace {\n    #[path = \"p.rs\"]\n    mod p;\n    mod q;\n    #[test]\n    fn r#rawtest() {}\n    #[r#test]\n    fn spelled_raw() {}\n}\nfn raw_in_a_body() {\n    mod r#rawbody {\n        #[path = \"z.rs\"]\n        mod z;\n    }\n}\n",
        ),
        ("crates/veredas-tres/tests/rawmod.rs", "#[test]\nfn in_rawmod() {}\n"),
        ("crates/veredas-tres/tests/rawplace/p.rs", "#[test]\nfn in_rawplace_p() {}\n"),
        ("crates/veredas-tres/tests/rawplace/q.rs", "#[test]\nfn in_rawplace_q() {}\n"),
        ("crates/veredas-tres/tests/rawbody/z.rs", "#[test]\nfn in_rawbody_z() {}\n"),
        ("crates/veredas-tres/tests/rawly/placed.rs", "#[test]\nfn in_rawly() {}\n"),
        ("crates/veredas-tres/tests/rawly.rs", "#[test]\nfn not_the_rawly_read() {}\n"),
        ("crates/veredas-tres/tests/conditioned.rs", "#[test]\nfn in_conditioned() {}\n"),
        ("crates/veredas-tres/tests/given_a_list.rs", "#[test]\nfn in_given_a_list() {}\n"),
        ("crates/veredas-tres/tests/custom.rs", "#[test]\nfn in_custom() {}\n"),
        ("crates/veredas-tres/tests/documented.rs", "#[test]\nfn in_documented() {}\n"),
        ("crates/veredas-tres/tests/allowed.rs", "#[test]\nfn in_allowed() {}\n"),
        ("crates/veredas-tres/tests/featured.rs", "#[test]\nfn in_featured() {}\n"),
        ("crates/veredas-tres/tests/aftermacro.rs", "#[test]\nfn after_a_macro_s_call() {}\n"),
        (
            "crates/veredas-tres/tests/plainly.rs",
            "fn body() {\n    #[path = \"w.rs\"]\n    mod w;\n}\nconst K: u8 = {\n    #[path = \"v.rs\"]\n    mod v;\n    0\n};\n",
        ),
        ("crates/veredas-tres/tests/w.rs", "#[test]\nfn in_a_body_of_a_file_declared_plainly() {}\n"),
        ("crates/veredas-tres/tests/v.rs", "#[test]\nfn in_a_constant_of_a_file_declared_plainly() {}\n"),
        ("crates/veredas-tres/src/other.rs", "fn main() {}\n#[test]\nfn in_other() {}\n"),
        ("crates/veredas-tres/tests/m/y.rs", "#[test]\nfn in_m_y() {}\n"),
        ("crates/veredas-tres/tests/n/z.rs", "#[test]\nfn in_n_z() {}\n"),
        ("crates/veredas-tres/tests/y.rs", "#[test]\nfn not_the_y_read() {}\n"),
        ("crates/veredas-tres/tests/z.rs", "#[test]\nfn not_the_z_read() {}\n"),
        ("crates/veredas-tres/tests/inimpl.rs", "#[test]\nfn in_a_method_s_body() {}\n"),
        ("crates/veredas-tres/tests/inconst.rs", "#[test]\nfn in_a_constant_s_body() {}\n"),
        ("crates/veredas-tres/tests/common/mod.rs", "pub fn h() {}\n"),
        ("crates/veredas-tres/tests/a.rs", "use crate::common;\nmod beside;\n#[test]\nfn one() {}\n"),
        ("crates/veredas-tres/tests/beside.rs", "#[test]\nfn two() {}\n"),
        ("crates/veredas-tres/tests/infn.rs", "#[test]\nfn in_a_body() {}\n"),
        ("crates/veredas-tres/tests/b.rs", "#[test]\nfn lost() {}\n"),
        ("crates/veredas-tres/tests/deep/c.rs", "#[test]\nfn deeper() {}\n"),
        ("crates/veredas-tres/tests/folded/main.rs", "#[test]\nfn in_folded() {}\n"),
        ("crates/veredas-tres/tests/given/input.rs", "fn not_ours() {}\n"),
        ("crates/veredas-tres/tests/given_more/also.rs", "fn nor_this() {}\n"),
    ] {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    root
}

const ONE_PROGRAM: &str = "[package]\nname = \"veredas-tres\"\nautotests = false\n\n[[test]]\nname = \"suite\"\npath = \"tests/suite.rs\"\n";
const GIVEN: &[&str] = &["crates/veredas-tres/tests/given"];

fn lost(file: &str) -> String {
    format!("`crates/veredas-tres/tests/{file}` is in no test binary of `veredas-tres`")
}

/// What the runner's names check says of one filter of a single override.
fn named(root: &Path, filter: &str) -> Vec<String> {
    names_missing(root, &format!("[profile.default]\n[[profile.default.overrides]]\nfilter = '{filter}'\ntest-group = 'timed'\n"))
}

fn no_binary(name: &str) -> [String; 1] {
    [format!("override 0 of `default`: `binary({name})` is no test binary of `veredas-tres`")]
}

#[test]
fn a_test_file_the_one_program_does_not_name_is_named_and_its_tests_are_no_longer_found() {
    let root = planted_program("one", ONE_PROGRAM);
    // What the program names, what its files declare beside themselves and what a body places by
    // `#[path]` is held; the rest is named. A folder of inputs is excepted only when it is listed,
    // and a folder whose name only begins like a listed one is not. Another member's test reaching
    // `b.rs` does not make it this member's.
    // A module placed by `#[path]` inside a module written in place is the file in the folder of
    // that module's name (`m/y.rs`, `n/z.rs`), at a file's top and in a body alike: the files of
    // the same name at the top of `tests/` are not the ones read, and are named.
    assert_eq!(test_files_left_out(&root, GIVEN), [lost("b.rs"), lost("deep/c.rs"), lost("folded/main.rs"), lost("given_more/also.rs"), lost("rawly.rs"), lost("y.rs"), lost("z.rs")]);
    assert_eq!(
        test_files_left_out(&root, &[]),
        [lost("b.rs"), lost("deep/c.rs"), lost("folded/main.rs"), lost("given/input.rs"), lost("given_more/also.rs"), lost("rawly.rs"), lost("y.rs"), lost("z.rs")]
    );
    // The runner's names follow: a file is a binary no longer, its tests are the program's by
    // module, and a test in a file left out, or inside a body, is no test of the crate.
    let none = Vec::<String>::new();
    assert_eq!(named(&root, "package(veredas-tres) & binary(suite) & test(a::one)"), none);
    assert_eq!(named(&root, "package(veredas-tres) & test(a::beside::two)"), none);
    assert_eq!(named(&root, "package(veredas-tres) & binary(suite) & test(m::y::in_m_y)"), none);
    // An attribute that only holds the letters of `path` gives no path: an alias, a lint's name,
    // a feature's name in a `cfg_attr`'s condition, a condition that is itself `path = …`, a list
    // a `cfg_attr` gives that is no `cfg_attr`; nor does an attribute that is no `cfg_attr`,
    // whatever it holds. Each module is followed as any other. A `#[path]` in its raw spelling
    // (`r#path`) is a `#[path]`: the file it names is the one held. A module, a test and the
    // `test` attribute written raw are named plainly, as rustc names them: `mod r#rawmod;` is
    // `rawmod.rs`, a module written in place keeps its files under its plain name.
    for held in ["documented::in_documented", "allowed::in_allowed", "featured::in_featured", "custom::in_custom", "rawly::in_rawly", "conditioned::in_conditioned", "given_a_list::in_given_a_list", "rawmod::in_rawmod", "rawplace::p::in_rawplace_p", "rawplace::q::in_rawplace_q", "rawplace::rawtest", "rawplace::spelled_raw"] {
        assert_eq!(named(&root, &format!("package(veredas-tres) & binary(suite) & test({held})")), none, "{held}");
    }
    assert_eq!(named(&root, "package(veredas-tres) & binary(tool) & test(in_tool)"), none);
    assert_eq!(named(&root, "package(veredas-tres) & binary(veredas-tres) & test(in_main)"), none);
    assert_eq!(named(&root, "package(veredas-tres) & binary(a)"), no_binary("a"));
    assert_eq!(named(&root, "package(veredas-tres) & binary(folded)"), no_binary("folded"));
    for gone in ["lost", "in_a_body", "in_folded", "in_n_z", "not_the_y_read", "not_the_z_read", "in_a_method_s_body", "in_a_constant_s_body", "in_a_body_of_a_file_declared_plainly", "in_a_constant_of_a_file_declared_plainly", "after_a_macro_s_call"] {
        assert_eq!(named(&root, &format!("package(veredas-tres) & test({gone})")), [format!("override 0 of `default`: `test({gone})` names no test of `veredas-tres`")], "{gone}");
    }
}

#[test]
fn a_test_target_the_manifest_names_without_a_path_is_the_file_or_the_folder_of_its_name() {
    // `[[test]] name = "b"` with no `path` is `tests/b.rs` to cargo, and `name = "folded"` is
    // `tests/folded/main.rs`, whatever `autotests` says: each is a binary again, held and found.
    let root = planted_program("named", &format!("{ONE_PROGRAM}\n[[test]]\nname = \"b\"\nrequired-features = [\"x\"]\n\n[[test]]\nname = \"folded\"\n"));
    assert_eq!(test_files_left_out(&root, GIVEN), [lost("deep/c.rs"), lost("given_more/also.rs"), lost("rawly.rs"), lost("y.rs"), lost("z.rs")]);
    let none = Vec::<String>::new();
    assert_eq!(named(&root, "package(veredas-tres) & binary(b) & test(lost)"), none);
    assert_eq!(named(&root, "package(veredas-tres) & binary(folded) & test(in_folded)"), none);
    assert_eq!(named(&root, "package(veredas-tres) & binary(a)"), no_binary("a"));
}

#[test]
fn a_target_the_manifest_switches_off_or_gives_a_harness_of_its_own_has_no_test_the_runner_lists() {
    // `test = false`: cargo runs no test of the target, so its file is held by nothing and its
    // binary is none, whether the manifest names the target or cargo found it. `harness = false`:
    // the file is compiled, so it is held, and the runner lists no `#[test]` of it.
    let off = planted_program("off", &format!("{ONE_PROGRAM}\n[[test]]\nname = \"b\"\ntest = false\n\n[[test]]\nname = \"folded\"\nharness = false\n\n[[bin]]\nname = \"tool\"\ntest = false\n"));
    assert_eq!(test_files_left_out(&off, GIVEN), [lost("b.rs"), lost("deep/c.rs"), lost("given_more/also.rs"), lost("rawly.rs"), lost("y.rs"), lost("z.rs")]);
    assert_eq!(named(&off, "package(veredas-tres) & binary(b) & test(lost)"), no_binary("b"));
    assert_eq!(named(&off, "package(veredas-tres) & binary(tool)"), no_binary("tool"));
    assert_eq!(named(&off, "package(veredas-tres) & binary(folded)"), Vec::<String>::new());
    assert_eq!(named(&off, "package(veredas-tres) & binary(folded) & test(in_folded)"), ["override 0 of `default`: `test(in_folded)` names no test of `veredas-tres` in `binary(folded)`"]);
    let found = planted_program("off-found", "[package]\nname = \"veredas-tres\"\n\n[[test]]\nname = \"b\"\ntest = false\n\n[lib]\ntest = false\n");
    assert_eq!(test_files_left_out(&found, GIVEN), [lost("b.rs"), lost("deep/c.rs"), lost("given_more/also.rs")]);
    assert_eq!(named(&found, "package(veredas-tres) & binary(b)"), no_binary("b"));
    assert_eq!(named(&found, "package(veredas-tres) & binary(veredas_tres)"), no_binary("veredas_tres"));
}

#[test]
fn an_executable_cargo_is_told_not_to_find_is_no_binary_and_a_file_not_read_as_rust_is_named() {
    // `autobins = false`: neither `src/main.rs` nor `src/bin/tool.rs` is an executable unless the
    // manifest names it, and one it names is found where cargo looks for it.
    const NO_BINS: &str = "[package]\nname = \"veredas-tres\"\nautotests = false\nautobins = false\n\n[[test]]\nname = \"suite\"\npath = \"tests/suite.rs\"\n";
    let root = planted_program("bins", NO_BINS);
    assert_eq!(named(&root, "package(veredas-tres) & binary(tool)"), no_binary("tool"));
    assert_eq!(named(&root, "package(veredas-tres) & binary(veredas-tres)"), no_binary("veredas-tres"));
    assert_eq!(named(&root, "package(veredas-tres) & binary(suite) & test(a::one)"), Vec::<String>::new());
    let told = planted_program("bins-named", &format!("{NO_BINS}\n[[bin]]\nname = \"veredas-tres\"\n\n[[bin]]\nname = \"tool\"\n"));
    assert_eq!(named(&told, "package(veredas-tres) & binary(veredas-tres) & test(in_main)"), Vec::<String>::new());
    assert_eq!(named(&told, "package(veredas-tres) & binary(tool) & test(in_tool)"), Vec::<String>::new());
    // A `[[bin]]` of the package's name that the manifest places elsewhere is the one executable
    // of that name: `src/main.rs` is its file no longer, though cargo finds executables itself.
    let moved = planted_program("bins-placed", &format!("{ONE_PROGRAM}\n[[bin]]\nname = \"veredas-tres\"\npath = \"src/other.rs\"\n"));
    assert_eq!(named(&moved, "package(veredas-tres) & binary(veredas-tres) & test(in_other)"), Vec::<String>::new());
    assert_eq!(named(&moved, "package(veredas-tres) & binary(veredas-tres) & test(in_main)"), ["override 0 of `default`: `test(in_main)` names no test of `veredas-tres` in `binary(veredas-tres)`"]);
    assert_eq!(named(&moved, "package(veredas-tres) & binary(tool) & test(in_tool)"), Vec::<String>::new());
    // An executable and a test target of one name are two targets: placing one replaces only
    // the target of its own kind.
    let twins = planted_program("bins-twins", &format!("{ONE_PROGRAM}\n[[bin]]\nname = \"suite\"\npath = \"src/other.rs\"\n"));
    assert_eq!(named(&twins, "package(veredas-tres) & binary(suite) & test(a::one)"), Vec::<String>::new());
    assert_eq!(named(&twins, "package(veredas-tres) & binary(suite) & test(in_other)"), Vec::<String>::new());
    assert_eq!(test_files_left_out(&twins, GIVEN), [lost("b.rs"), lost("deep/c.rs"), lost("folded/main.rs"), lost("given_more/also.rs"), lost("rawly.rs"), lost("y.rs"), lost("z.rs")]);
    // A file the program names that is not Rust: said, so what it may hold is never taken as
    // there or as gone in silence.
    fs::write(root.join("crates/veredas-tres/tests/a.rs"), "fn broken( {\n").unwrap();
    let findings = test_files_left_out(&root, GIVEN);
    assert_eq!(findings.len(), 9, "{findings:?}");
    assert_eq!(findings[..8], [lost("b.rs"), lost("beside.rs"), lost("deep/c.rs"), lost("folded/main.rs"), lost("given_more/also.rs"), lost("rawly.rs"), lost("y.rs"), lost("z.rs")]);
    assert!(findings[8].starts_with(&format!("{} is not read as Rust: ", root.join("crates/veredas-tres/tests/a.rs").display())), "{}", findings[8]);
}

#[test]
fn a_module_declared_in_a_form_the_check_does_not_place_is_said_by_name_and_never_taken_as_held() {
    // Three forms rustc compiles or drops by rules this check does not follow: a module in a
    // macro's arguments (by `#[path]` or by name; the macro may use its arguments or drop them),
    // and a module written in place that carries a `#[path]` of its own, at a file's top and in
    // a body. Each is said by name with its file, every one of a macro's, and the files they
    // would compile are named as left out: none is taken as held by a guess.
    let root = planted_program("forms", ONE_PROGRAM);
    let suite = root.join("crates/veredas-tres/tests/suite.rs");
    let mut text = fs::read_to_string(&suite).unwrap();
    text.push_str(
        "macro_rules! k {\n    ($($t:tt)*) => { $($t)* };\n}\nk! {\n    #[path = \"inmacro.rs\"]\n    mod inmacro;\n    mod plainmacro;\n}\n\
         #[path = \"other\"]\nmod inl {\n    #[path = \"p.rs\"]\n    mod p;\n}\n\
         fn body() {\n    #[path = \"elsewhere\"]\n    mod inb {\n        #[path = \"q.rs\"]\n        mod q;\n    }\n}\n\
         #[cfg_attr(all(), path = \"shared/cond.rs\")]\nmod cond;\n\
         fn conditioned() {\n    #[cfg_attr(unix, path = \"shared/inbody.rs\")]\n    mod inbody;\n}\n",
    );
    // A `cfg_attr` that gives a `path` after a string holding a quote, escaped and raw: the
    // string is one piece, and the path after it is still a path.
    text.push_str(r##"#[cfg_attr(all(), doc = "a\"b", path = "shared/quoted.rs")]"##);
    text.push_str("\nmod quoted;\n");
    text.push_str(r###"#[cfg_attr(all(), doc = r#"a"b"#, path = "shared/raw.rs")]"###);
    text.push_str("\nmod raw;\n");
    // The same in the raw spelling of `path` and of `cfg_attr`, through a `cfg_attr` that gives a
    // `cfg_attr`, and with arguments that read as no attributes (taken as giving a path).
    text.push_str("#[cfg_attr(all(), r#path = \"shared/rawpath.rs\")]\nmod rawpath;\n#[r#cfg_attr(all(), path = \"shared/rawattr.rs\")]\nmod rawattr;\n");
    text.push_str("#[cfg_attr(all(), cfg_attr(all(), cfg_attr(all(), path = \"shared/nested.rs\")))]\nmod nested;\n#[cfg_attr(all(), \"no attribute\")]\nmod unreadable;\n");
    // A macro called by its raw name is named plainly in what is said.
    text.push_str("r#k! {\n    mod rawmacro;\n}\n");
    fs::write(&suite, text).unwrap();
    for file in ["inmacro.rs", "plainmacro.rs", "other/p.rs", "inl/p.rs", "elsewhere/q.rs", "cond.rs", "shared/cond.rs", "shared/inbody.rs", "quoted.rs", "raw.rs", "shared/quoted.rs", "shared/raw.rs", "shared/rawpath.rs", "shared/rawattr.rs", "shared/nested.rs", "rawmacro.rs"] {
        let path = root.join("crates/veredas-tres/tests").join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "#[test]\nfn unplaced() {}\n").unwrap();
    }
    // The library declares one too: no matter of the test files, and not said.
    fs::write(root.join("crates/veredas-tres/src/lib.rs"), "pub fn f() {}\nmacro_rules! k {\n    ($($t:tt)*) => {};\n}\nk! {\n    mod never;\n}\n").unwrap();
    let at = suite.display();
    let in_macro = |module: &str| format!("{at}: the module `{module}` is declared in the arguments of the macro `k`: this check does not place it; declare it outside the macro");
    let in_place = |module: &str| format!("{at}: the module `{module}` is written in place and carries a `#[path]`: this check does not place what it declares; give the `#[path]` to each module inside it");
    let by_condition = |module: &str| format!("{at}: the module `{module}` is given its `path` by a `cfg_attr`: this check does not place it; give it a plain `#[path]`");
    assert_eq!(
        test_files_left_out(&root, GIVEN),
        [
            lost("b.rs"),
            lost("cond.rs"),
            lost("deep/c.rs"),
            lost("elsewhere/q.rs"),
            lost("folded/main.rs"),
            lost("given_more/also.rs"),
            lost("inl/p.rs"),
            lost("inmacro.rs"),
            lost("other/p.rs"),
            lost("plainmacro.rs"),
            lost("quoted.rs"),
            lost("raw.rs"),
            lost("rawly.rs"),
            lost("rawmacro.rs"),
            lost("shared/cond.rs"),
            lost("shared/inbody.rs"),
            lost("shared/nested.rs"),
            lost("shared/quoted.rs"),
            lost("shared/raw.rs"),
            lost("shared/rawattr.rs"),
            lost("shared/rawpath.rs"),
            lost("y.rs"),
            lost("z.rs"),
            in_macro("inmacro"),
            in_macro("plainmacro"),
            in_place("inl"),
            in_place("inb"),
            by_condition("cond"),
            by_condition("inbody"),
            by_condition("quoted"),
            by_condition("raw"),
            by_condition("rawpath"),
            by_condition("rawattr"),
            by_condition("nested"),
            by_condition("unreadable"),
            in_macro("rawmacro"),
        ]
    );
    assert_eq!(named(&root, "package(veredas-tres) & test(unplaced)"), ["override 0 of `default`: `test(unplaced)` names no test of `veredas-tres`"]);
}

#[test]
fn where_cargo_finds_the_tests_itself_every_file_at_the_top_is_a_binary_and_only_a_stray_one_below_is_named() {
    // The same files under a manifest that leaves cargo to find them: each file at the top of
    // `tests/` and the folder with a `main.rs` is a binary, `common/` is reached from `suite.rs`,
    // and a file in a folder with no `main.rs` that nothing names is still compiled by nothing.
    let root = planted_program("auto", "[package]\nname = \"veredas-tres\"\n");
    assert_eq!(test_files_left_out(&root, GIVEN), [lost("deep/c.rs"), lost("given_more/also.rs")]);
    let none = Vec::<String>::new();
    assert_eq!(named(&root, "package(veredas-tres) & binary(b) & test(lost)"), none);
    assert_eq!(named(&root, "package(veredas-tres) & binary(folded) & test(in_folded)"), none);
    assert_eq!(named(&root, "package(veredas-tres) & binary(infn) & test(in_a_body)"), none);
    assert_eq!(named(&root, "package(veredas-tres) & binary(veredas_tres)"), none);
}

#[test]
fn every_package_binary_and_test_an_override_names_is_in_the_tree() {
    let text = fs::read_to_string(repo().join(".config/nextest.toml")).unwrap();
    assert_eq!(
        names_missing(&repo(), &text),
        Vec::<String>::new(),
        "a test renamed or removed is renamed or removed in `.config/nextest.toml` in the same commit, by its member"
    );
}

/// A workspace of two members written under the test's own folder: tests at a binary's top, in a
/// module, in modules in files of their own (beside, in a folder, below a module written in
/// place, placed by `#[path]`), in the library and in an executable, in a test target the manifest
/// places; and what is no test.
fn planted(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("names-{name}"));
    let _ = fs::remove_dir_all(&root);
    for (path, text) in [
        ("Cargo.toml", "[workspace]\nmembers = [\"crates/veredas-um\", \"tools/dois\"]\n"),
        ("crates/veredas-um/Cargo.toml", "[package]\nname = \"veredas-um\"\n\n[[test]]\nname = \"wire\"\nrequired-features = [\"x\"]\n\n[[test]]\nname = \"longe\"\npath = \"outros/longe.rs\"\n"),
        ("crates/veredas-um/src/lib.rs", "pub fn f() {}\nmod inner;\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn a_unit_test() {}\n    fn a_helper() {}\n}\n"),
        ("crates/veredas-um/src/inner.rs", "#[cfg(test)]\nmod tests {\n    #[test]\n    fn deep() {}\n}\n"),
        (
            "crates/veredas-um/tests/wire.rs",
            "mod shared;\n#[test]\nfn top() {}\nmod round_1 {\n    #[test]\n    fn the_delay() {}\n    #[tokio::test(flavor = \"multi_thread\")]\n    async fn waits() {}\n    fn not_a_test() {}\n}\nmod nest {\n    mod deep;\n}\n\
             mod round_2 {\n    #[test]\n    fn other() {}\n    // #[test] fn commented_out() {}\n    const TEXT: &str = \"#[test] fn in_a_string() {}\";\n}\n",
        ),
        ("crates/veredas-um/tests/shared/mod.rs", "#[test]\nfn in_shared() {}\n"),
        ("crates/veredas-um/tests/nest/deep.rs", "#[test]\nfn in_deep() {}\n"),
        ("crates/veredas-um/tests/folder/main.rs", "mod part;\n#[path = \"elsewhere.rs\"]\nmod placed;\nmod absent;\n"),
        ("crates/veredas-um/tests/folder/part.rs", "#[test]\nfn in_part() {}\nmod under;\n"),
        ("crates/veredas-um/tests/folder/part/under.rs", "#[test]\nfn in_under() {}\n"),
        ("crates/veredas-um/tests/folder/elsewhere.rs", "#[test]\nfn in_placed() {}\n"),
        ("crates/veredas-um/outros/longe.rs", "#[test]\nfn far() {}\n"),
        ("tools/dois/Cargo.toml", "[package]\nname = \"dois\"\n"),
        ("tools/dois/src/main.rs", "fn main() {}\n#[test]\nfn in_main() {}\n"),
        ("tools/dois/src/bin/outro.rs", "fn main() {}\n#[test]\nfn in_outro() {}\n"),
    ] {
        let file = root.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    root
}

const NAMED: &str = "[profile.default]\n\
    [[profile.default.overrides]]\n\
    filter = 'package(veredas-um) & (test(the_delay) | test(round_1::waits) | (binary(wire) & test(round_2::)) | binary(folder) | (binary(folder) & test(part::) & test(in_part)) | test(placed::in_placed) | test(part::under::in_under) | test(inner::tests::deep) | (binary(veredas_um) & test(a_unit_test)) | (binary(longe) & test(far)) | test(shared::in_shared) | test(nest::deep::in_deep) | test(top))'\n\
    threads-required = 'num-cpus'\ntest-group = 'timed'\n\
    [[profile.default.overrides]]\nfilter = 'package(dois) | (package(dois) and binary(dois) and test(in_main)) or (package(dois) & binary(outro) & !test(gone))'\ntest-group = 'window'\n\
    [[profile.default.overrides]]\nfilter = 'package(veredas-um) & binary(wire) & not test(gone_long_ago) & (test(top) | test(round_1::))'\nslow-timeout = '60s'\n\
    [test-groups]\ntimed = { max-threads = 1 }\nwindow = { max-threads = 2 }\n\
    [profile.other]\ndefault-filter = 'not binary(nowhere)'\n";

#[test]
fn a_name_that_is_in_the_tree_is_found_wherever_its_test_is_written() {
    assert_eq!(names_missing(&planted("found"), NAMED), Vec::<String>::new());
}

#[test]
fn a_name_an_override_gives_that_the_tree_does_not_hold_is_named() {
    let root = planted("missing");
    let faults = |from: &str, to: &str| {
        assert!(NAMED.contains(from), "{from}");
        names_missing(&root, &NAMED.replacen(from, to, 1))
    };
    let none = |test: &str| [format!("override 0 of `default`: `test({test})` names no test of `veredas-um`")];
    // A test renamed, one moved to another module, one that is a module's name alone.
    assert_eq!(faults("test(the_delay)", "test(the_delai)"), none("the_delai"));
    assert_eq!(faults("test(round_1::waits)", "test(round_2::waits)"), none("round_2::waits"));
    assert_eq!(faults("test(placed::in_placed)", "test(part::in_placed)"), none("part::in_placed"));
    assert_eq!(faults("test(part::under::in_under)", "test(under::part::in_under)"), none("under::part::in_under"));
    assert_eq!(faults("binary(wire) & test(round_2::)", "binary(wire) & test(round_3::)"), ["override 0 of `default`: `test(round_3::)` names no test of `veredas-um` in `binary(wire)`"]);
    // What is written like a test and is none: a function with no attribute, a comment, a text.
    for no_test in ["not_a_test", "a_helper", "commented_out", "in_a_string", "round_2::the_delay"] {
        assert_eq!(faults("test(the_delay)", &format!("test({no_test})")), none(no_test), "{no_test}");
    }
    // A test of another binary, a binary that is none, two names no one test holds at once.
    assert_eq!(faults("binary(longe) & test(far)", "binary(wire) & test(far)"), ["override 0 of `default`: `test(far)` names no test of `veredas-um` in `binary(wire)`"]);
    assert_eq!(faults("binary(veredas_um) & test(a_unit_test)", "binary(veredas-um) & test(a_unit_test)"), ["override 0 of `default`: `binary(veredas-um)` is no test binary of `veredas-um`"]);
    assert_eq!(faults("binary(folder) |", "binary(folders) |"), ["override 0 of `default`: `binary(folders)` is no test binary of `veredas-um`"]);
    assert_eq!(faults("binary(folder) |", "binary(shared) |"), ["override 0 of `default`: `binary(shared)` is no test binary of `veredas-um`"]);
    assert_eq!(
        faults("test(part::) & test(in_part)", "test(part::) & test(in_placed)"),
        ["override 0 of `default`: `test(part::)` & `test(in_placed)` names no test of `veredas-um` in `binary(folder)`"]
    );
    assert_eq!(faults("binary(folder) & test(part::)", "binary(folder) & binary(wire) & test(part::)"), ["override 0 of `default`: `binary(folder)` & `binary(wire)` are two binaries at once"]);
    // Another package's test, a package that is none, two at once, none at all.
    assert_eq!(faults("binary(dois) and test(in_main)", "binary(dois) and test(the_delay)"), ["override 1 of `default`: `test(the_delay)` names no test of `dois` in `binary(dois)`"]);
    assert_eq!(faults("binary(outro) & !test(gone)", "binary(outros) & !test(gone)"), ["override 1 of `default`: `binary(outros)` is no test binary of `dois`"]);
    assert_eq!(faults("package(dois) |", "package(tres) |"), ["override 1 of `default`: `package(tres)` is no member of the workspace"]);
    assert_eq!(faults("(package(dois) and binary(dois)", "(package(dois) and package(veredas-um) and binary(dois)"), ["override 1 of `default`: `package(dois)` & `package(veredas-um)` are two packages at once"]);
    assert_eq!(faults("package(dois) |", "test(in_main) |"), ["override 1 of `default`: `test(in_main)` names no package: a name is looked for in its package's sources"]);
    // An override that places nothing behind the lock is read like the others.
    assert_eq!(faults("binary(wire) & not test(gone_long_ago)", "binary(wires) & not test(gone_long_ago)"), ["override 2 of `default`: `binary(wires)` is no test binary of `veredas-um`"]);
    assert_eq!(faults("filter = 'package(veredas-um) & binary(wire) & not test(gone_long_ago) & (test(top) | test(round_1::))'\n", ""), ["override 2 of `default` has no filter"]);
    // Every part of a conjunction is looked for, the one after a `not` too (refute round 4).
    assert_eq!(faults("(test(top) | test(round_1::))'", "(test(top) | test(round_9::))'"), ["override 2 of `default`: `test(round_9::)` names no test of `veredas-um` in `binary(wire)`"]);
    assert_eq!(faults("test(part::under::in_under)", "test(part::under::in_under) | (not test(gone) & (test(top) | test(the_delai)) & (binary(wire) | binary(wires)))"), [
        "override 0 of `default`: `test(the_delai)` names no test of `veredas-um`",
        "override 0 of `default`: `binary(wires)` is no test binary of `veredas-um`",
    ]);
    // A module written in place that keeps a module in a file: the file is below it.
    assert_eq!(faults("test(nest::deep::in_deep)", "test(deep::nest::in_deep)"), none("deep::nest::in_deep"));
    // What a `not` takes out is not looked for; a `not` standing alone names no package (round 4).
    assert_eq!(faults("not test(gone_long_ago)", "!binary(nowhere_at_all)"), Vec::<String>::new());
    let alone = "a `not` standing alone names no package: every way through a filter names its package";
    assert_eq!(faults("package(dois) |", "not package(dois) |"), [format!("override 1 of `default`: {alone}")]);
    assert_eq!(faults("package(dois) |", "not test(the_delay) |"), [format!("override 1 of `default`: {alone}")]);
    assert_eq!(
        faults("filter = 'package(veredas-um) & binary(wire) & not test(gone_long_ago) & (test(top) | test(round_1::))'", "filter = 'not (package(veredas-um) & test(top))'"),
        [format!("override 2 of `default`: {alone}")]
    );
    // An override of another profile too.
    assert_eq!(
        faults("default-filter = 'not binary(nowhere)'\n", "[[profile.other.overrides]]\nfilter = 'package(dois) & test(gone)'\nslow-timeout = '60s'\n"),
        ["override 0 of `other`: `test(gone)` names no test of `dois`"]
    );
}

#[test]
fn a_filter_the_check_cannot_read_is_refused_by_name() {
    let root = planted("unread");
    let faults = |from: &str, to: &str| {
        assert!(NAMED.contains(from), "{from}");
        names_missing(&root, &NAMED.replacen(from, to, 1))
    };
    let matcher = |set: &str| [format!("override 0 of `default`: `{set}` is a matcher this check does not read: a plain name alone")];
    for to in ["test(=the_delay)", "test(~the_delay)", "test(/the_.*/)", "test(#the_*)", "test(the delay)", "test()"] {
        assert_eq!(faults("test(the_delay)", to), matcher(to), "{to}");
    }
    assert_eq!(faults("package(veredas-um) & (", "package(veredas-*) & ("), matcher("package(veredas-*)"));
    assert_eq!(faults("binary(folder) |", "binary(fold?r) |"), matcher("binary(fold?r)"));
    for (to, set) in [("kind(test)", "kind(test)"), ("platform(host)", "platform(host)"), ("group(timed)", "group(timed)"), ("deps(dois)", "deps(dois)"), ("all()", "all()")] {
        let want = if set == "all()" {
            "override 0 of `default`: `all()` is a matcher this check does not read: a plain name alone".to_string()
        } else {
            format!("override 0 of `default`: `{set}` is a set this check does not read: `package`, `binary` and `test` alone")
        };
        assert_eq!(faults("test(the_delay)", to), [want], "{to}");
    }
    // Inside a `not` too (refute round 4): what is taken out is read, though not looked for.
    let set = |set: &str| [format!("override 2 of `default`: `{set}` is a set this check does not read: `package`, `binary` and `test` alone")];
    let matcher_2 = |set: &str| [format!("override 2 of `default`: `{set}` is a matcher this check does not read: a plain name alone")];
    assert_eq!(faults("not test(gone_long_ago)", "not kind(lib)"), set("kind(lib)"));
    assert_eq!(faults("not test(gone_long_ago)", "not test(=gone)"), matcher_2("test(=gone)"));
    assert_eq!(faults("not test(gone_long_ago)", "not (test(top) | platform(host))"), set("platform(host)"));
    assert_eq!(faults("not test(gone_long_ago)", "not (test(top) & not test(/re/))"), matcher_2("test(/re/)"));
    assert_eq!(faults("not test(gone_long_ago)", "!!binary(fold*)"), matcher_2("binary(fold*)"));
    assert_eq!(faults("test(the_delay) |", "test(the_delay) - test(top) |"), ["override 0 of `default`: `-` is not read"]);
    assert_eq!(faults("test(the_delay) |", "test(the_delay) + test(top) |"), ["override 0 of `default`: `+` is not read"]);
    assert_eq!(faults("test(the_delay) |", "the_delay |"), ["override 0 of `default`: `the_delay` is not read: a set is a word and its argument in brackets"]);
    assert_eq!(faults("test(the_delay) |", "test(the_delay |"), ["override 0 of `default`: `test(the_delay | test(round_1::waits)` is a matcher this check does not read: a plain name alone"]);
    assert_eq!(faults("| test(top))'", "| test(top)'"), ["override 0 of `default`: a `(` is not closed"]);
    assert_eq!(faults("| test(top))'", "| test(top)))'"), ["override 0 of `default`: Close stands after the filter's end"]);
    assert_eq!(faults("| test(top))'", "| test(top) | )'"), ["override 0 of `default`: Close stands where a set is expected"]);
    assert_eq!(faults("| test(top))'", "| test(top)) &'"), ["override 0 of `default`: the filter ends where a set is expected"]);
    assert_eq!(faults("| test(top))'", "| test(top'"), ["override 0 of `default`: `test(` is not closed"]);
}

#[test]
fn a_source_file_that_is_not_read_is_named_and_its_tests_are_not_taken_as_missing_in_silence() {
    let root = planted("broken");
    let file = root.join("crates/veredas-um/tests/folder/part.rs");
    fs::write(&file, "#[test]\nfn in_part() {\n").unwrap();
    let faults = names_missing(&root, NAMED);
    assert_eq!(faults.len(), 3, "{faults:?}");
    assert_eq!(faults[0], "override 0 of `default`: `test(part::)` & `test(in_part)` names no test of `veredas-um` in `binary(folder)`");
    assert_eq!(faults[1], "override 0 of `default`: `test(part::under::in_under)` names no test of `veredas-um`");
    assert!(faults[2].starts_with(&format!("{} is not read as Rust: ", file.display())), "{}", faults[2]);
}

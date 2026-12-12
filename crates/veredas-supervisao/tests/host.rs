//! C-049: the host. Each session of a supervisão file its project's shared portal instance, joined,
//! and the sessions served side by side on one address, each under its name with its instance's
//! session interface passed through as it came; their data kept apart; the page and its bundle
//! served; the executable running a file until stdin closes. Against two benches and two instances,
//! over real sockets.

use crate::common;

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::process::Stdio;
use std::time::Duration;

use common::browser::Browser;
use common::*;
use serde_json::{Value, json};
use veredas_maquinar::bench::Bench;
use veredas_supervisao::state::{Comparand, Compare};
use veredas_supervisao::{Host, HostError, config, panel, web};

fn objects(addr: SocketAddr, name: &str) -> Value {
    let (status, v) = get(addr, &format!("/s/{name}/objects.json"));
    assert_eq!(status, 200);
    v
}

/// Portal's routes as its sources declare them, split where the host takes them: those of
/// `serve::router`, which the host nests under each session's `/portal`, and every other route
/// declared in any of portal's sources (its instance's own: the SQL route in `serve.rs`, its about,
/// members' and arming routes in `instance.rs`, and whatever a file of it comes to declare), which
/// the host never nests. Every `.route(` of portal's names its path as a literal, so none escapes
/// this reading.
fn portal_routes() -> Routes {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../veredas-portal/src");
    let mut files = Vec::new();
    let mut dirs = vec![root.clone()];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                files.push(p);
            }
        }
    }
    files.sort();
    let (mut nested, mut others) = (Vec::new(), Vec::new());
    for p in &files {
        let name = p.strip_prefix(&root).unwrap().display().to_string();
        let text = std::fs::read_to_string(p).unwrap().replace("\r\n", "\n");
        assert_eq!(text.matches(".route(").count(), text.matches(".route(\"").count(), "portal's {name} declares a route by a path that is no literal");
        if name == "serve.rs" {
            let at = text.find("pub fn router(").expect("portal's router");
            let end = at + text[at..].find("\n}\n").expect("the router's end");
            nested = routes_in(&text[at..end], &name);
            others.extend(routes_in(&text[..at], &name));
            others.extend(routes_in(&text[end..], &name));
        } else {
            others.extend(routes_in(&text, &name));
        }
    }
    assert!(!nested.is_empty(), "portal's router read");
    (nested, others)
}

/// Routes, each a method and a path: those at the root, and each session's own.
type Routes = (Vec<(String, String)>, Vec<(String, String)>);

/// The host's routes as its source declares them, split where it does: those at the root
/// (declared before its loop over the sessions) and each session's own (declared in it).
fn host_routes() -> Routes {
    let text = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/host.rs")).unwrap();
    let at = text.find("for app in apps").expect("the host's loop over its sessions");
    (routes_in(&text[..at], "src/host.rs"), routes_in(&text[at..], "src/host.rs"))
}

/// Every key `now_ms` or `arrival_now_ms` (the two clocks' now, which move between two answers)
/// taken out, however deep.
fn without_clocks(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.remove("now_ms");
            m.remove("arrival_now_ms");
            m.values_mut().for_each(without_clocks);
        }
        Value::Array(a) => a.iter_mut().for_each(without_clocks),
        _ => {}
    }
}

/// A route's whole answer, to be compared with another's: its status and its body read as JSON
/// (as text when it is none), a stream (an answer typed as one) by its head and its first event
/// (its name and data read as JSON), the clocks taken out.
fn whole_answer(addr: SocketAddr, method: &str, path: &str) -> (u16, Value) {
    if method == "GET" && path.ends_with("/events") && Sse::open(addr, path).headers.contains("content-type: text/event-stream") {
        let mut sse = Sse::open(addr, path);
        let first = sse.next(Duration::from_secs(10)).map(|(n, d)| json!([n, serde_json::from_str::<Value>(&d).unwrap_or(Value::String(d))]));
        let mut v = json!({ "type": sse.headers.contains("content-type: text/event-stream"), "first": first });
        without_clocks(&mut v);
        return (sse.status, v);
    }
    let (status, _, body) = http(addr, method, path, (method == "POST").then_some("{}"));
    let mut v = serde_json::from_str(&body).unwrap_or(Value::String(body));
    without_clocks(&mut v);
    (status, v)
}

/// The head's fields a comparison of two answers leaves out: the date, and the framing each
/// connection gives its body (the host streams what the instance sent with a length).
const FRAMING: [&str; 4] = ["date", "content-length", "transfer-encoding", "connection"];

/// The instance's own answer to one of its routes, asked through the host's client (its token):
/// read as `whole_answer` reads the host's (its status and its body as JSON, a stream by its type
/// and its first event, the clocks taken out), with its head's fields but the framing and the date.
fn instance_answer(inst: &Inst, method: &str, path: &str) -> ((u16, Value), BTreeMap<String, String>) {
    let (headers, body): (Vec<(String, String)>, &[u8]) = if method == "POST" { (vec![("content-type".into(), "application/json".into())], b"{}") } else { (vec![], b"") };
    let mut answer = inst.wait(inst.client.forward(method, path, &headers, body)).unwrap();
    let fields: BTreeMap<String, String> = answer.headers.iter().map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_string())).filter(|(k, _)| !FRAMING.contains(&k.as_str())).collect();
    if method == "GET" && fields.get("content-type").is_some_and(|t| t.contains("text/event-stream")) {
        let mut text = String::new();
        let first = loop {
            // The first event: the lines before its blank line, comments aside.
            if let Some(end) = text.find("\n\n") {
                let block: Vec<&str> = text[..end].lines().filter(|l| !l.starts_with(':')).collect();
                if !block.is_empty() {
                    let name = block.iter().find_map(|l| l.strip_prefix("event:")).map(|n| n.trim().to_string()).unwrap_or_else(|| "message".into());
                    let data: Vec<&str> = block.iter().filter_map(|l| l.strip_prefix("data:")).map(|d| d.strip_prefix(' ').unwrap_or(d)).collect();
                    let data = data.join("\n");
                    break json!([name, serde_json::from_str::<Value>(&data).unwrap_or(Value::String(data))]);
                }
                text.drain(..end + 2);
                continue;
            }
            match inst.wait(answer.next_piece()).unwrap() {
                Some(p) => text.push_str(&String::from_utf8_lossy(&p).replace("\r\n", "\n")),
                None => panic!("{path}: the instance's stream ended before its first event"),
            }
        };
        let mut v = json!({ "type": fields.get("content-type").is_some_and(|t| t.contains("text/event-stream")), "first": first });
        without_clocks(&mut v);
        return ((answer.status, v), fields);
    }
    let raw = inst.wait(answer.whole()).unwrap();
    let text = String::from_utf8_lossy(&raw).into_owned();
    let mut v = serde_json::from_str(&text).unwrap_or(Value::String(text));
    without_clocks(&mut v);
    ((answer.status, v), fields)
}

/// The routes a source declares, `(method, path)` in order, a path parameter read as `0`.
fn routes_in(text: &str, file: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find(".route(\"") {
        let after = &rest[i + ".route(\"".len()..];
        let end = after.find('"').unwrap();
        let tail = after[end + 1..].trim_start_matches(|c: char| c == ',' || c.is_whitespace());
        let method = ["get", "post", "put", "delete", "patch", "any"].into_iter().find(|m| tail.starts_with(&format!("{m}("))).unwrap_or_else(|| panic!("{file}: a route's method: {}", &tail[..tail.len().min(40)]));
        let mut path = String::new();
        let mut inside = false;
        for c in after[..end].chars() {
            match c {
                '{' => inside = true,
                '}' => {
                    inside = false;
                    path.push('0');
                }
                c if !inside => path.push(c),
                _ => {}
            }
        }
        out.push((method.to_ascii_uppercase(), path));
        rest = &after[end..];
    }
    out
}

/// A route's status and, unless it is a stream, its body read as JSON: a stream (an object feed,
/// portal's events) answered by its head alone, a post sent an empty object.
/// (Every answer the host gives, a stream's head among them, a 404 and a 405 too, marked `nosniff`.)
fn answered(addr: SocketAddr, method: &str, path: &str) -> (u16, Option<Value>) {
    if method == "GET" && (path.ends_with("/events") || path.ends_with("/objects")) {
        let sse = Sse::open(addr, path);
        if sse.status != 404 {
            assert!(sse.headers.contains("x-content-type-options: nosniff"), "{method} {path}: {}", sse.headers);
            return (sse.status, None);
        }
    }
    let (status, head, body) = http(addr, method, path, (method == "POST").then_some("{}"));
    assert!(head.contains("x-content-type-options: nosniff"), "{method} {path}: {head}");
    (status, serde_json::from_str(&body).ok())
}

/// An answer's head as the host gives it (a stream's by its head alone), in lower case.
fn head_of(addr: SocketAddr, method: &str, path: &str) -> String {
    if method == "GET" && path.ends_with("/events") {
        let head = Sse::open(addr, path).headers;
        if head.contains("content-type: text/event-stream") {
            return head;
        }
    }
    http(addr, method, path, (method == "POST").then_some("{}")).1
}

/// The names a session's object stream sends, driven through the stream itself rather than read
/// from its source: its snapshot on connect, a fresh snapshot to a client that fell behind (two
/// events sent where it holds one), and every event the feed publishes passed on by its own name;
/// together the names the source reading finds.
#[test]
fn a_stream_sends_a_snapshot_on_connect_and_again_once_it_falls_behind() {
    use tokio_stream::StreamExt;
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let got = rt.block_on(async {
        let (tx, rx) = tokio::sync::broadcast::channel::<(&'static str, std::sync::Arc<str>)>(1);
        tx.send(("objects", "first".into())).unwrap();
        tx.send(("session", "second".into())).unwrap();
        let mut s = Box::pin(veredas_supervisao::feed::stream(rx, || "the snapshot".to_string()));
        let mut got = Vec::new();
        for _ in 0..3 {
            got.push(tokio::time::timeout(Duration::from_secs(5), s.next()).await.unwrap().unwrap());
        }
        tx.send(("objects", "third".into())).unwrap();
        got.push(tokio::time::timeout(Duration::from_secs(5), s.next()).await.unwrap().unwrap());
        got
    });
    let got: Vec<(&str, &str)> = got.iter().map(|(n, d)| (n.as_str(), d.as_str())).collect();
    assert_eq!(got, [("snapshot", "the snapshot"), ("snapshot", "the snapshot"), ("session", "second"), ("objects", "third")]);
    let feed = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/feed.rs")).unwrap();
    let mut read: Vec<String> = feed.match_indices("((\"").map(|(i, _)| feed[i + 3..].split('"').next().unwrap().to_string()).collect();
    read.sort();
    read.dedup();
    let mut sent: Vec<&str> = got.iter().map(|(n, _)| *n).collect();
    sent.sort();
    sent.dedup();
    assert_eq!(sent, read, "the names the stream sends, the names the source reading finds");
}

#[test]
fn two_sessions_are_served_side_by_side_each_under_its_name_with_its_portal() {
    let dir = tempfile::tempdir().unwrap();
    let a = plant(&dir.path().join("bench-a"));
    let b = plant(&dir.path().join("bench-b"));
    b.server("plc").unwrap().set("fill1", 65.0);
    let path = two_plants(dir.path(), &a, &b);
    // The plants polled once a second, not every 50 ms: a dashboard asked between two equal
    // computations (below) needs the store and the feed (each poll refreshes an object's arrival)
    // to hold still across the request, which a loaded machine's request outlasts at 50 ms.
    for s in ["loop", "hall"] {
        let p = dir.path().join(format!("{s}/project.toml"));
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains("poll_ms = 50"), "{s}");
        std::fs::write(&p, text.replace("poll_ms = 50", "poll_ms = 1000")).unwrap();
    }
    // An object reading one key, so the view's `key` carries a value; its rules and a text
    // object's give the view every comparison a rule takes that the example leaves out (above,
    // at most, a text's equals), a rule over another series with the key it takes and one without,
    // the disabled state and a value shown, its project a text series for it.
    let binding = dir.path().join("loop/binding.toml");
    let text = std::fs::read_to_string(&binding).unwrap();
    std::fs::write(&binding, text.replacen("\n[[dashboard]]", "\n[[object]]\nid = \"keyed\"\nlabel = \"Keyed\"\nvalue = { source = \"plc\", series = \"fill1\", key = \"A1\" }\nunit = \"%\"\nstates = [ { equals = 42, state = \"near\", word = \"forty-two\" }, { below = 3, source = \"plc\", state = \"warn\", word = \"own\" }, { above = 90.5, state = \"near\" }, { at_most = 10, state = \"warn\", word = \"low\" }, { above = 1, source = \"plc\", series = \"fill2\", state = \"warn\", word = \"f2\" }, { above = 0.0625, source = \"plc\", series = \"fill2\", key = \"B7\", state = \"near\", word = \"b7\" }, { below = -5, state = \"disabled\" } ]\n\n[[object]]\nid = \"note\"\nlabel = \"Note\"\nvalue = { source = \"sorter\", series = \"word\" }\nshow = \"value\"\nunit = \"pcs\"\nstates = [ { equals = \"jam\", state = \"alarm\" }, { below = 0.5, source = \"plc\", series = \"speed\", state = \"warn\", word = \"slow\" } ]\n\n[[dashboard]]", 1)).unwrap();
    let project = dir.path().join("loop/project.toml");
    let text = std::fs::read_to_string(&project).unwrap();
    std::fs::write(&project, format!("{text}\n[[rule]]\nname = \"notes\"\npattern = 'NOTE (?P<word>\\w+)'\nscope = \"sorter\"\ntypes = {{ word = \"text\" }}\n")).unwrap();
    let want = config::load_file(&path).unwrap();
    let cfg = joined(&path);
    // Loop's log there from the start (hall's stays absent), so its sorts are read as they come.
    std::fs::write(dir.path().join("loop/sorts.log"), "").unwrap();
    let host = Host::start(cfg).unwrap();
    let addr = host.addr();
    assert_ne!(addr.port(), 0);
    // Each session its own instance, started by the host, the host one of its members.
    let (loop_inst, hall_inst) = (Inst::of(&host, "loop"), Inst::of(&host, "hall"));
    for (name, inst) in [("loop", &loop_inst), ("hall", &hall_inst)] {
        let (joined, started) = host.instance(name).unwrap();
        assert!(started, "{name}'s instance started by the host");
        let now = inst.wait(inst.client.instance()).unwrap();
        assert_eq!((now.pid, now.project_file.clone()), (joined.pid, std::fs::canonicalize(dir.path().join(format!("{name}/project.toml"))).unwrap()), "{name}");
        assert_eq!(now.members.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["supervisao"], "{name}'s members");
    }
    assert_ne!(host.instance("loop").unwrap().0.pid, host.instance("hall").unwrap().0.pid, "two projects, two instances");
    // Hall's switch armed by a hold of the test's own, loop's not: every status either session
    // serves tells them apart.
    let hall_hold = hall_inst.arm();

    // The page and its bundle, compiled in.
    let (status, headers, body) = http(addr, "GET", "/", None);
    assert_eq!((status, body.as_str()), (200, web::INDEX_HTML));
    assert!(headers.contains("content-type: text/html; charset=utf-8"), "{headers}");
    for page in ["/s/loop/", "/s/loop", "/s/hall/", "/s/hall"] {
        let (status, headers, body) = http(addr, "GET", page, None);
        assert_eq!((status, body.as_str()), (200, web::INDEX_HTML), "{page}");
        assert!(headers.contains("content-type: text/html; charset=utf-8"), "{page}: {headers}");
    }
    let (status, headers, body) = http(addr, "GET", "/assets/app.js", None);
    assert_eq!((status, body.as_str()), (200, web::APP_JS));
    assert!(headers.contains("content-type: text/javascript; charset=utf-8"));
    let (status, headers, body) = http(addr, "GET", "/assets/app.css", None);
    assert_eq!((status, body.as_str()), (200, web::APP_CSS));
    assert!(headers.contains("content-type: text/css; charset=utf-8"));

    // The sessions, in the file's order.
    assert_eq!(get(addr, "/api/sessions"), (200, json!({ "sessions": [
        { "name": "loop", "title": "The loop", "path": "/s/loop/" },
        { "name": "hall", "title": "The hall", "path": "/s/hall/" },
    ] })));
    // Nothing else is served, and an unknown session is no session.
    for p in ["/s/nope/", "/s/nope/binding", "/api/nope", "/s/loop/nope", "/s/loop/portal/api/nope"] {
        assert_eq!(get(addr, p), (404, json!({ "error": format!("nothing is served at {p}") })), "{p}");
    }
    // Every route the routers declare, read from their own source so none is left out: each of
    // portal's answers under each session's `/portal` and nowhere else (not at the root, not under
    // a `/portal` of no session, not under a session without its `/portal`); each of a session's
    // own answers under the session and nowhere else.
    // Read as literal `.route("…")` declarations: every other way a router takes a route is absent
    // from both sources, and every `.route(` but the host's two per-session page routes (checked by
    // their paths above) names its path as a literal.
    for (file, computed, nests) in [("src/host.rs", vec![".route(&base, get(index))", ".route(&format!(\"{base}/\"), get(index))"], vec![".nest(&base, session)"]), ("../veredas-portal/src/serve.rs", vec![], vec![])] {
        let text = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file)).unwrap();
        for other in ["route_service(", "nest_service(", ".merge(", "fallback_service("] {
            assert!(!text.contains(other), "{file} takes a route by `{other}`, which the lists here do not read");
        }
        let at = |pat: &str| text.match_indices(pat).map(|(i, _)| text[i..].split_once(')').map(|(h, _)| format!("{h})")).unwrap()).collect::<Vec<_>>();
        let not_literal: Vec<String> = at(".route(").into_iter().filter(|r| !r.starts_with(".route(\"")).collect();
        assert_eq!(not_literal, computed.iter().map(|c| c.split_once(')').map(|(h, _)| format!("{h})")).unwrap()).collect::<Vec<_>>(), "{file}");
        assert_eq!(text.matches(".nest(").count(), nests.len(), "{file}");
        assert!(nests.iter().all(|n| text.contains(n)), "{file}");
    }
    let (portal, instance_only) = portal_routes();
    // The host passes portal's session interface through, its `router`'s routes exactly, by method
    // and path, and nothing else of the instance's.
    let passed: std::collections::BTreeSet<(String, String)> = veredas_supervisao::host::PASSED.iter().map(|(m, p)| (m.to_string(), p.to_string())).collect();
    assert_eq!(passed, portal.iter().cloned().collect::<std::collections::BTreeSet<_>>(), "the routes passed through, portal's router's");
    assert!(["/events", "/api/session", "/api/opc/write"].iter().all(|p| portal.iter().any(|(_, q)| q == p)) && portal.iter().any(|(m, _)| m == "POST"), "{portal:?}");
    let (root, own) = host_routes();
    // The pass-through its one route of any method under `/portal`; the session's own routes the rest.
    assert_eq!(own.iter().filter(|(m, _)| m == "ANY").cloned().collect::<Vec<_>>(), [("ANY".to_string(), "/portal/0".to_string())]);
    let own: Vec<(String, String)> = own.into_iter().filter(|(m, _)| m != "ANY").collect();
    assert_eq!(root.iter().map(|(_, p)| p.as_str()).collect::<Vec<_>>(), ["/", "/assets/app.js", "/assets/app.css", "/api/sessions"]);
    assert!(["/binding", "/objects", "/dashboard/0"].iter().all(|p| own.iter().any(|(_, q)| q == p)), "{own:?}");
    // The root's own routes (its page at `/` aside, which every session serves as its page too)
    // nowhere but at the root.
    for (m, p) in root.iter().filter(|(_, p)| p != "/") {
        assert_ne!(answered(addr, m, p).0, 404, "{m} {p}");
        for at in [format!("/s/loop{p}"), format!("/portal{p}"), format!("/s/loop/portal{p}"), format!("/s/nope{p}")] {
            assert_eq!(answered(addr, m, &at), (404, Some(json!({ "error": format!("nothing is served at {at}") }))), "{m} {at}");
        }
    }
    for (m, p) in &portal {
        for name in ["loop", "hall"] {
            let at = format!("/s/{name}/portal{p}");
            assert_ne!(answered(addr, m, &at).0, 404, "{m} {at}");
        }
        for at in [p.clone(), format!("/portal{p}"), format!("/s/loop{p}"), format!("/s/hall{p}"), format!("/s/nope/portal{p}")] {
            assert_eq!(answered(addr, m, &at), (404, Some(json!({ "error": format!("nothing is served at {at}") }))), "{m} {at}");
        }
    }
    // Portal's instance's own routes answer nowhere under the host: a page never reaches a query over
    // the store, nor the files and the network the engine reads (C-100), nor the instance's arming
    // and memberships (C-099). (Every route of portal's sources but its router's, whatever file
    // declares it.)
    for want in [("POST", "/api/sql"), ("GET", "/api/instance"), ("POST", "/api/members"), ("POST", "/api/arming")] {
        assert!(instance_only.iter().any(|(m, p)| m == want.0 && p == want.1), "{want:?} read: {instance_only:?}");
    }
    for (m, p) in &instance_only {
        for at in [p.clone(), format!("/portal{p}"), format!("/s/loop/portal{p}"), format!("/s/hall/portal{p}"), format!("/s/loop{p}")] {
            assert_eq!(answered(addr, m, &at), (404, Some(json!({ "error": format!("nothing is served at {at}") }))), "{m} {at}");
        }
    }
    for (m, p) in &own {
        let at = format!("/s/loop{p}");
        assert_ne!(answered(addr, m, &at).0, 404, "{m} {at}");
        for at in [p.clone(), format!("/portal{p}"), format!("/s/loop/portal{p}"), format!("/s/nope{p}")] {
            assert_eq!(answered(addr, m, &at), (404, Some(json!({ "error": format!("nothing is served at {at}") }))), "{m} {at}");
        }
    }
    // Every route the routers declare asked with each method it does not declare for its path: a
    // 405, marked `nosniff` (`answered` holds every answer to it).
    let mut asked_405 = 0;
    for (routes, prefix) in [(&root, String::new()), (&own, "/s/loop".to_string()), (&portal, "/s/loop/portal".to_string())] {
        let mut by_path: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (m, p) in routes.iter() {
            by_path.entry(p.as_str()).or_default().push(m.as_str());
        }
        for (p, declared) in by_path {
            for m in ["GET", "POST", "PUT", "DELETE", "PATCH"].into_iter().filter(|m| !declared.contains(m)) {
                let at = if p == "/" && !prefix.is_empty() { format!("{prefix}/") } else { format!("{prefix}{p}") };
                assert_eq!(answered(addr, m, &at).0, 405, "{m} {at}");
                asked_405 += 1;
            }
        }
    }
    assert!(asked_405 >= 20, "the 405s asked: {asked_405}");

    // Each session's binding, layout and portal are its own.
    let (status, v) = get(addr, "/s/loop/binding");
    assert_eq!(status, 200);
    assert_eq!((v["name"].clone(), v["title"].clone(), v["layout"].clone(), v["headline"].clone()), (json!("loop"), json!("The loop"), json!("layout.svg"), json!(["speed", "read-rate"])));
    // Every object of each session's view, every field the page reads, as its binding holds it (the
    // rules by their state, word and comparison as the test writes it; outlet 3's spelled out in
    // full below). The comparisons matched in full (one the reader adds fails to compile here), and
    // every one of them met in a view.
    let every_compare = ["equals a number", "equals a text", "above", "below", "at least", "at most"];
    let mut compares_seen = std::collections::BTreeSet::new();
    let (mut series_seen, mut shows_seen, mut states_seen) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
    for (session, at) in [("loop", 0), ("hall", 1)] {
        let (_, view) = get(addr, &format!("/s/{session}/binding"));
        let objects = &want.sessions[at].binding.objects;
        // The words the view spells (a way of showing, a rule's state) are the ones the binding file
        // writes, read from the file itself (`state` where it writes no `show`), never from the
        // names the code gives them.
        let written: toml::Table = toml::from_str(&std::fs::read_to_string(dir.path().join(format!("{session}/binding.toml"))).unwrap()).unwrap();
        let written: BTreeMap<String, (String, Vec<String>)> = written["object"].as_array().unwrap().iter().map(|o| {
            let show = o.get("show").and_then(|s| s.as_str()).unwrap_or("state").to_string();
            let states = o.get("states").and_then(|s| s.as_array()).map(|a| a.iter().map(|r| r["state"].as_str().unwrap().to_string()).collect()).unwrap_or_default();
            (o["id"].as_str().unwrap().to_string(), (show, states))
        }).collect();
        let got = view["objects"].as_array().unwrap();
        assert_eq!(got.len(), objects.len(), "{session}");
        for (o, g) in objects.iter().zip(got) {
            let (show, states) = &written[&o.id];
            shows_seen.insert(show.clone());
            states_seen.extend(states.iter().cloned());
            let expected = json!({
                "id": o.id, "label": o.label, "unit": o.unit, "show": show, "range": [o.range.0, o.range.1], "path": o.path,
                "source": o.value.source, "series": o.value.series, "key": o.value.key, "normal": o.normal,
                "rules": o.rules.iter().zip(states).map(|(r, s)| json!({ "state": s, "word": r.word })).collect::<Vec<_>>(),
                "actions": o.actions.iter().map(|a| json!({ "label": a.label, "source": a.source, "tag": a.tag, "value": a.value })).collect::<Vec<_>>(),
            });
            let mut g = g.clone();
            assert_eq!(g["rules"].as_array().map(Vec::len), Some(o.rules.len()), "{session} {}", o.id);
            for (rule, r) in o.rules.iter().zip(g["rules"].as_array_mut().unwrap()) {
                let n = |x: f64| {
                    // Spelled here, not by the code's own `format_number`: every number of the
                    // fixture reads the same as Rust writes it.
                    let t = x.to_string();
                    if o.unit.is_empty() { t } else { format!("{t} {}", o.unit) }
                };
                let (kind, when) = match &rule.compare {
                    Compare::Equals(Comparand::Num(x)) => ("equals a number", format!("equals {}", n(*x))),
                    Compare::Equals(Comparand::Text(x)) => ("equals a text", format!("is {x}")),
                    Compare::Above(x) => ("above", format!("above {}", n(*x))),
                    Compare::Below(x) => ("below", format!("below {}", n(*x))),
                    Compare::AtLeast(x) => ("at least", format!("at least {}", n(*x))),
                    Compare::AtMost(x) => ("at most", format!("at most {}", n(*x))),
                };
                compares_seen.insert(kind);
                // Over another series than the object's own: that series named, its comparison bare.
                series_seen.insert(match &rule.series {
                    Some(s) if *s != o.value && s.key.is_some() => "another series, with its key",
                    Some(s) if *s != o.value => "another series",
                    Some(_) => "its own series, written out",
                    None => "its own series, left to it",
                });
                let when = match &rule.series {
                    Some(s) if *s != o.value => {
                        let bare = when.strip_suffix(&format!(" {}", o.unit)).filter(|_| !o.unit.is_empty()).unwrap_or(&when).to_string();
                        format!("{} · {}{} {bare}", s.source, s.series, s.key.as_deref().map(|k| format!(" · {k}")).unwrap_or_default())
                    }
                    _ => when,
                };
                assert_eq!(r["when"], json!(when), "{session} {}: {r}", o.id);
                r.as_object_mut().unwrap().remove("when");
            }
            assert_eq!(g, expected, "{session} {}", o.id);
        }
    }
    assert_eq!(compares_seen.into_iter().collect::<Vec<_>>(), { let mut e = every_compare.to_vec(); e.sort(); e }, "every comparison a rule takes, in a view");
    assert_eq!(series_seen.into_iter().collect::<Vec<_>>(), ["another series", "another series, with its key", "its own series, left to it", "its own series, written out"], "every series a rule reads, in a view");
    // Every comparison a rule takes (`Compare`, matched in full) and every form of another series
    // (a key of its own, not the object's; the object's key, inherited; no key) met on an object with
    // a unit, so a unit kept or dropped, or a key taken from the object, where the reference says
    // otherwise shows; and a number of four places among them (written in full, never to three).
    let kind = |c: &Compare| match c {
        Compare::Equals(Comparand::Num(_)) => "equals a number",
        Compare::Equals(Comparand::Text(_)) => "equals a text",
        Compare::Above(_) => "above",
        Compare::Below(_) => "below",
        Compare::AtLeast(_) => "at least",
        Compare::AtMost(_) => "at most",
    };
    let bound = &want.sessions[0].binding.objects;
    let with_unit: std::collections::BTreeSet<&str> = bound.iter().filter(|o| !o.unit.is_empty()).flat_map(|o| o.rules.iter().map(|r| kind(&r.compare))).collect();
    assert_eq!(with_unit.len(), every_compare.len(), "every comparison on an object with a unit: {with_unit:?}");
    let forms: std::collections::BTreeSet<&str> = bound
        .iter()
        .filter(|o| !o.unit.is_empty())
        .flat_map(|o| {
            o.rules.iter().filter_map(move |r| {
                r.series.as_ref().filter(|s| **s != o.value).map(|s| match &s.key {
                    None => "no key",
                    Some(k) if Some(k) == o.value.key.as_ref() => "the object's key",
                    Some(_) => "a key of its own",
                })
            })
        })
        .collect();
    assert_eq!(forms.into_iter().collect::<Vec<_>>(), ["a key of its own", "no key", "the object's key"], "every form of another series on an object with a unit");
    assert!(bound.iter().flat_map(|o| &o.rules).any(|r| matches!(r.compare, Compare::Above(x) if x == 0.0625)), "a number of four places, which the screen's three would write otherwise");
    // Every way of showing and every state a rule names, as the reader lists them refusing another,
    // met in a view.
    let reader_list = |from: &str, to: &str| -> std::collections::BTreeSet<String> {
        let d = tempfile::tempdir().unwrap();
        let mut ex = example();
        assert!(ex.binding.contains(from), "{from}");
        ex.binding = ex.binding.replacen(from, to, 1);
        let err = config::load_file(&write_example(d.path(), &ex)).err().expect("refused").to_string();
        let at = err.find("none of ").unwrap_or_else(|| panic!("{err}"));
        err[at..].split('`').skip(1).step_by(2).map(String::from).collect()
    };
    assert_eq!(shows_seen, reader_list("show = \"level\"", "show = \"nope\""), "every way of showing, in a view");
    assert_eq!(states_seen, reader_list("state = \"warn\"", "state = \"nope\""), "every state a rule names, in a view");
    assert_eq!(v["objects"][9]["show"], json!("value"));
    assert_eq!(v["objects"].as_array().unwrap().len(), 10);
    // The class has values to see: a marker's path and an object's key among them.
    assert!(v["objects"].as_array().unwrap().iter().any(|o| o["path"] == json!("loop")) && v["objects"].as_array().unwrap().iter().any(|o| o["key"] == json!("A1")), "{v}");
    assert_eq!(v["objects"][5], json!({
        "id": "outlet-3", "label": "Outlet 3", "unit": "%", "show": "level", "range": [0.0, 100.0], "path": null,
        "source": "plc", "series": "fill3", "key": null, "normal": "ok",
        "rules": [ { "state": "warn", "word": "full", "when": "at least 100 %" }, { "state": "near", "word": "near full", "when": "at least 80 %" } ],
        "actions": [ { "label": "Release", "source": "plc", "tag": format!("ns={};s=release3", a.server("plc").unwrap().namespace), "value": "1" } ],
    }));
    assert_eq!(v["dashboards"], json!([{ "name": "Overview", "columns": 4, "panels": [
        { "kind": "value", "title": "Read rate", "span": 1 }, { "kind": "trend", "title": "Read rate", "span": 2 },
        { "kind": "bars", "title": "Loop speed", "span": 1 }, { "kind": "timeline", "title": "State over time", "span": 1 },
        { "kind": "grid", "title": "States", "span": 1 }, { "kind": "levels", "title": "Levels", "span": 1 },
        { "kind": "table", "title": "outlets", "span": 1 }, { "kind": "cells", "title": "sorts", "span": 1 },
    ] }]));
    let (_, v) = get(addr, "/s/hall/binding");
    assert_eq!((v["name"].clone(), v["title"].clone(), v["layout"].clone(), v["objects"].as_array().unwrap().len()), (json!("hall"), json!("The hall"), Value::Null, 6));
    let (status, headers, body) = http(addr, "GET", "/s/loop/layout.svg", None);
    assert_eq!((status, body.replace("\r\n", "\n")), (200, example().svg));
    assert!(headers.contains("content-type: image/svg+xml"), "{headers}");
    assert_eq!(get(addr, "/s/hall/layout.svg"), (404, json!({ "error": "session `hall` has no layout" })));
    let (status, s) = get(addr, "/s/loop/portal/api/session");
    assert_eq!((status, s["session_name"].clone(), s["running"].clone(), s["writes_armed"].clone()), (200, json!("the loop"), json!(true), json!(false)));
    let (_, s) = get(addr, "/s/hall/portal/api/session");
    assert_eq!((s["session_name"].clone(), s["writes_armed"].clone()), (json!("the hall"), json!(true)));
    // Portal's own live stream, nested as it is: its hello names the session it belongs to.
    for (name, title) in [("loop", "the loop"), ("hall", "the hall")] {
        let mut sse = Sse::open(addr, &format!("/s/{name}/portal/events"));
        assert_eq!(sse.status, 200);
        assert!(sse.headers.contains("content-type: text/event-stream"), "{}", sse.headers);
        let (event, data) = sse.next(Duration::from_secs(10)).unwrap();
        let hello: Value = serde_json::from_str(&data).unwrap();
        assert_eq!((event.as_str(), hello["session_name"].clone(), hello["running"].clone()), ("hello", json!(title), json!(true)));
    }
    // The instance's session interface passed through as it came: every route of portal's router
    // answered under each session's `/portal` as the session's instance itself answers it through
    // the host's client (status and body, a stream's head and first event, the clocks' now aside;
    // asked again while a value moves between the two answers), its posts among them; its head the
    // instance's, header for header (the date and the framing aside), `nosniff` the one header the
    // host adds (the instance's own answer has none).
    let fields = |head: String| -> BTreeMap<String, String> {
        head.lines().skip(1).filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string())).filter(|(k, _)| !FRAMING.contains(&k.as_str())).collect()
    };
    for (name, inst) in [("loop", &loop_inst), ("hall", &hall_inst)] {
        for (m, p) in &portal {
            let nested = format!("/s/{name}/portal{p}");
            let mut last = None;
            let same = (0..20).any(|_| {
                let pair = (whole_answer(addr, m, &nested), instance_answer(inst, m, p).0);
                if pair.0 == pair.1 {
                    return true;
                }
                last = Some(pair);
                std::thread::sleep(Duration::from_millis(150));
                false
            });
            assert!(same, "{m} {nested} answers otherwise than its instance: {last:?}");
            let (mut theirs, own) = (fields(head_of(addr, m, &nested)), instance_answer(inst, m, p).1);
            assert_eq!(theirs.remove("x-content-type-options").as_deref(), Some("nosniff"), "{m} {nested}");
            assert!(!own.contains_key("x-content-type-options"), "{m} {p}: the instance's own answer marked");
            assert_eq!(theirs, own, "{m} {nested}: the instance's own head, `nosniff` the one header added");
        }
    }

    // The plants' values stay in their own sessions, on the snapshot routes and on each session's
    // own stream: each stream opens with its session's snapshot and then carries its own plant's
    // changes alone.
    assert!(wait(Duration::from_secs(20), || object(&objects(addr, "loop"), "outlet-1")["value"] == json!(35.0) && object(&objects(addr, "hall"), "outlet-1")["value"] == json!(65.0)));
    let mut streams = Vec::new();
    for (name, fill) in [("loop", 35.0), ("hall", 65.0)] {
        let mut sse = Sse::open(addr, &format!("/s/{name}/objects"));
        assert_eq!(sse.status, 200);
        assert!(sse.headers.contains("content-type: text/event-stream"), "{}", sse.headers);
        let (event, data) = sse.next(Duration::from_secs(10)).unwrap();
        let first: Value = serde_json::from_str(&data).unwrap();
        assert_eq!((event.as_str(), object(&first, "outlet-1")["value"].clone()), ("snapshot", json!(fill)), "{name}");
        assert_eq!(first["objects"].as_array().unwrap().len(), if name == "loop" { 10 } else { 6 });
        assert_eq!(first["session"]["writes_armed"], json!(name == "hall"), "{name}'s snapshot carries its own switch");
        assert_eq!(objects(addr, name)["session"]["writes_armed"], json!(name == "hall"), "{name}'s objects.json carries its own switch");
        streams.push(sse);
    }
    let fill_of = |v: &Value| v["objects"].as_array().and_then(|os| os.iter().find(|o| o["id"] == "outlet-1")).map(|o| o["value"].clone());
    a.server("plc").unwrap().set("fill1", 40.0);
    assert!(streams[0].until(Duration::from_secs(20), |n, v| n == "objects" && fill_of(v) == Some(json!(40.0))).is_some(), "loop's change on loop's stream");
    b.server("plc").unwrap().set("fill1", 70.0);
    let hall_events = streams[1].until(Duration::from_secs(20), |n, v| n == "objects" && fill_of(v) == Some(json!(70.0))).expect("hall's change on hall's stream");
    assert!(hall_events.iter().all(|(_, v)| fill_of(v) != Some(json!(40.0))), "loop's change never on hall's stream: {hall_events:?}");
    // And the other way: loop's stream, read on for two seconds and a half past hall's change
    // (a leak would have been sent to it before hall's own stream delivered the change), never
    // carries it.
    let reading = std::time::Instant::now();
    let mut loop_after: Vec<(String, Value)> = Vec::new();
    while reading.elapsed() < Duration::from_millis(2500) {
        if let Some((n, d)) = streams[0].next(Duration::from_millis(2500).saturating_sub(reading.elapsed())) {
            loop_after.push((n, serde_json::from_str(&d).unwrap_or(Value::Null)));
        }
    }
    assert!(loop_after.iter().any(|(n, _)| n == "session"), "loop's stream read on: {loop_after:?}");
    assert!(loop_after.iter().all(|(_, v)| fill_of(v) != Some(json!(70.0))), "hall's change never on loop's stream: {loop_after:?}");
    // Hall's stream read on likewise. Every event the feed sends (its names read from its own
    // source, so none is left out) told apart between the sessions: a snapshot and an objects
    // event by a plant's value, a status by the switch (hall's armed, loop's not).
    let reading = std::time::Instant::now();
    let mut hall_after: Vec<(String, Value)> = Vec::new();
    while reading.elapsed() < Duration::from_millis(2500) {
        if let Some((n, d)) = streams[1].next(Duration::from_millis(2500).saturating_sub(reading.elapsed())) {
            hall_after.push((n, serde_json::from_str(&d).unwrap_or(Value::Null)));
        }
    }
    let feed = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/feed.rs")).unwrap();
    // Read as literal names: every event sent or opened with names it as one.
    assert_eq!(feed.matches(".send(").count(), feed.matches(".send((\"").count(), "an event sent under a name no literal gives");
    assert_eq!(feed.matches("once(").count(), feed.matches("once((\"").count(), "an event opened under a name no literal gives");
    let mut sent: Vec<String> = feed.match_indices("((\"").map(|(i, _)| feed[i + 3..].split('"').next().unwrap().to_string()).collect();
    sent.sort();
    sent.dedup();
    assert_eq!(sent, ["objects", "session", "snapshot"], "the events the feed sends, each checked here");
    for (session, after, armed) in [("loop", &loop_after, false), ("hall", &hall_after, true)] {
        let statuses: Vec<&Value> = after.iter().filter(|(n, _)| n == "session").map(|(_, v)| v).collect();
        assert!(!statuses.is_empty() && statuses.iter().all(|s| s["writes_armed"] == json!(armed)), "{session}'s statuses carry its own switch: {statuses:?}");
        assert!(after.iter().filter(|(n, _)| n == "snapshot").all(|(_, v)| v["session"]["writes_armed"] == json!(armed)), "{session}");
    }
    assert_eq!((object(&objects(addr, "loop"), "outlet-1")["value"].clone(), object(&objects(addr, "hall"), "outlet-1")["value"].clone()), (json!(40.0), json!(70.0)));
    assert!(objects(addr, "hall")["objects"].as_array().unwrap().iter().all(|o| !o["id"].as_str().unwrap().starts_with("parcel")));
    let (_, s) = get(addr, &format!("/s/hall/portal/api/opc/read?source=plc&tag={}", enc(&format!("ns={};s=fill1", b.server("plc").unwrap().namespace))));
    assert_eq!(s["value"], json!("70"));

    // The dashboards are computed per session, each from its own plant and its own store: the
    // plants set apart on every series a panel reads (the speed and the infeed on hall's plant, the
    // sorts in loop's log alone, the fills already), every panel of the dashboard (one of every kind
    // the reader knows, from its own refusal) differs between the two over the same window; the
    // levels' outlet 1 spelled out (0.4 and 0.7). One that is not there is named.
    b.server("plc").unwrap().set("speed", 2.5);
    b.server("plc").unwrap().set("infeed", 2);
    let sorts_log = dir.path().join("loop/sorts.log");
    append(&sorts_log, &[1, 2, 3].map(|o| format!("{} SORT outlet={o} travel={}.0 rate=9{o}.5", stamp(store_now()), 10 + o)));
    let stored = || loop_inst.total("sorts");
    assert!(wait(Duration::from_secs(20), || stored() == 3), "loop's sorts stored: {}", stored());
    assert!(wait(Duration::from_secs(20), || { let h = objects(addr, "hall"); object(&h, "speed")["value"].as_f64() == Some(2.5) && object(&h, "infeed")["value"].as_f64() == Some(2.0) }), "hall's plant moved: speed {} infeed {}", object(&objects(addr, "hall"), "speed"), object(&objects(addr, "hall"), "infeed"));
    let known: std::collections::BTreeSet<String> = {
        let d = tempfile::tempdir().unwrap();
        let mut ex = example();
        ex.binding = ex.binding.replacen("kind = \"value\"", "kind = \"nope\"", 1);
        let err = config::load_file(&write_example(d.path(), &ex)).err().expect("an unknown kind refused").to_string();
        let at = err.find("is none of ").unwrap_or_else(|| panic!("{err}"));
        err[at..].split('`').skip(1).step_by(2).map(String::from).collect()
    };
    let to = store_now() + 1_000;
    let (status, ld) = get(addr, &format!("/s/loop/dashboard/0?to={to}"));
    let (status_h, hd) = get(addr, &format!("/s/hall/dashboard/0?to={to}"));
    assert_eq!((status, status_h, ld["name"].clone(), hd["name"].clone()), (200, 200, json!("Overview"), json!("Overview")));
    let kinds: Vec<&str> = ld["panels"].as_array().unwrap().iter().map(|p| p["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds.iter().map(|k| k.to_string()).collect::<std::collections::BTreeSet<_>>(), known, "every kind on the dashboard");
    assert_eq!(kinds.len(), known.len());
    for (i, kind) in kinds.iter().enumerate() {
        let (l, h) = (&ld["panels"][i], &hd["panels"][i]);
        assert_eq!((h["kind"].as_str(), l["error"].clone(), h["error"].clone()), (Some(*kind), Value::Null, Value::Null), "panel {i}");
        assert_ne!(l["data"], h["data"], "panel {i} ({kind}) read the same in both sessions: {}", l["data"]);
    }
    let level_of = |d: &Value| d["panels"][5]["data"]["rows"].as_array().and_then(|rs| rs.iter().find(|r| r["id"] == "outlet-1")).map(|r| r["fraction"].clone());
    assert_eq!((level_of(&ld), level_of(&hd)), (Some(json!(0.4)), Some(json!(0.7))));
    // Each session's dashboard is the one computed here over its own instance, its own binding and
    // its own feed's snapshot, whole: a panel read from the other session's instance (whose every
    // panel differs, above) is told apart. Asked between two equal computations, so the store, the
    // snapshot and the clock's now held still across the request.
    let unix_ms = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    for (session, at, inst) in [("loop", 0, &loop_inst), ("hall", 1, &hall_inst)] {
        let binding = std::sync::Arc::new(want.sessions[at].binding.clone());
        let compute = || inst.wait(panel::dashboard(&inst.client, &binding, &host.snapshot(session).unwrap(), 0, to, unix_ms())).unwrap();
        let mut quiet = None;
        for _ in 0..100 {
            let before = compute();
            let (status, served) = get(addr, &format!("/s/{session}/dashboard/0?to={to}"));
            assert_eq!(status, 200);
            if compute() == before {
                quiet = Some((served, before));
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let (served, own) = quiet.unwrap_or_else(|| panic!("{session}'s dashboard never held still"));
        // Through the text a client reads (a float parsed from text may sit a ULP off its value).
        assert_eq!(served, as_served(&own), "{session}'s dashboard, as computed over its own store");
    }
    assert_eq!(get(addr, "/s/loop/dashboard/1"), (404, json!({ "error": "session `loop` has no dashboard 1" })));
    assert_eq!(get(addr, "/s/loop/dashboard/x"), (404, json!({ "error": "`x` is no dashboard of session `loop`" })));

    // A write carrying its content through the pass-through lands in its own session alone: posted
    // to armed hall, its plant reads it back; loop's switch, off, refuses the same post and loop's
    // plant keeps its value. (The instance's routes are compared above on one request each; the
    // writes' whole class is C-054's.)
    let release = |session: &str, bench: &Bench| {
        let tag = format!("ns={};s=release3", bench.server("plc").unwrap().namespace);
        get(addr, &format!("/s/{session}/portal/api/opc/read?source=plc&tag={}", enc(&tag))).1["value"].clone()
    };
    let write = |bench: &Bench| json!({ "source": "plc", "tag": format!("ns={};s=release3", bench.server("plc").unwrap().namespace), "value": "1" });
    assert_eq!((release("hall", &b), release("loop", &a)), (json!("0"), json!("0")));
    // Posted as the page posts it, its `Origin` the host's: the host keeps it (the instance refuses
    // a request carrying one, portal's C-101), so the write lands.
    let origin = format!("http://{addr}");
    let (status, _, text) = http_with(addr, "POST", "/s/hall/portal/api/opc/write", &[("Origin", &origin)], Some(&write(&b).to_string()));
    let v: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"));
    assert_eq!((status, v["ok"].clone()), (200, json!(true)), "{v}");
    assert!(wait(Duration::from_secs(10), || release("hall", &b) == json!("1")), "hall's plant: {}", release("hall", &b));
    assert_eq!(post(addr, "/s/loop/portal/api/opc/write", &write(&a)), (403, json!({ "error": "writes are turned off for this project" })));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(release("loop", &a), json!("0"), "loop's plant kept its value");

    // Stopped with streams open (an object stream, the instance's own passed through), the host
    // leaves both instances, the stop returns at once, both streams end and the address is let go.
    // Hall's instance keeps the test's hold as its member; loop's, its last member gone, stops on
    // its own after its grace (portal's C-099), and hall's once the hold goes too.
    let mut events = Sse::open(addr, "/s/hall/portal/events");
    assert!(events.next(Duration::from_secs(10)).is_some());
    let stopping = std::time::Instant::now();
    // No source of either instance ended in error: the stop says none.
    assert_eq!(host.stop(), [("loop".to_string(), vec![]), ("hall".to_string(), vec![])]);
    // At once: under 3 s (a stop with nothing open takes a quarter of one).
    assert!(stopping.elapsed() < Duration::from_secs(3), "the stop waited on open streams: {:?}", stopping.elapsed());
    assert!(streams[0].ends_within(Duration::from_secs(5)) && events.ends_within(Duration::from_secs(5)), "the open streams end with the stop");
    assert!(wait(Duration::from_secs(5), || TcpStream::connect(addr).is_err()), "the address is free again");
    let members = |inst: &Inst| inst.wait(inst.client.instance()).map(|i| i.members.iter().map(|m| m.name.clone()).collect::<Vec<_>>());
    assert!(wait(Duration::from_secs(5), || members(&hall_inst).is_ok_and(|m| m == ["test"])), "hall's instance kept the test's hold alone: {:?}", members(&hall_inst).ok());
    assert!(wait(Duration::from_secs(20), || members(&loop_inst).is_err()), "loop's instance, its last member gone, stopped");
    drop(hall_hold);
    assert!(wait(Duration::from_secs(20), || members(&hall_inst).is_err()), "hall's instance, its last member gone, stopped");
}

#[test]
fn a_session_that_does_not_start_is_named_and_a_bind_taken_is_refused_first() {
    let dir = tempfile::tempdir().unwrap();
    let a = plant(&dir.path().join("bench-a"));
    let b = plant(&dir.path().join("bench-b"));
    let path = two_plants(dir.path(), &a, &b);
    // The second session's store is pinned to a file that already stands: its instance refuses to
    // open it and does not start, so the host does not start, and leaves the first's instance, which
    // it started and was the one member of: that one stops on its own after its grace.
    let hall = dir.path().join("hall/project.toml");
    let text = std::fs::read_to_string(&hall).unwrap().replace("store = \"ram\"", "store = { disk = \"taken.duckdb\" }");
    std::fs::write(&hall, text).unwrap();
    std::fs::write(dir.path().join("hall/taken.duckdb"), b"not a database").unwrap();
    let cfg = joined(&path);
    let instances = cfg.portal.instances.clone().unwrap();
    match Host::start(cfg) {
        Err(HostError::Session { name, reason }) => {
            assert_eq!(name, "hall");
            assert!(reason.contains("could not start") && reason.contains("taken.duckdb: a database already stands there"), "{reason}");
        }
        other => panic!("{:?}", other.err()),
    }
    assert!(wait(Duration::from_secs(20), || !instance_answers(&instances, &dir.path().join("loop/project.toml"))), "loop's instance, left, stopped");
    // An address taken is refused before any session starts: the same file, whose second
    // session would not start, answers with the address, never with the session.
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let taken = held.local_addr().unwrap();
    let text = std::fs::read_to_string(&path).unwrap().replace("bind = \"127.0.0.1:0\"", &format!("bind = \"{taken}\""));
    std::fs::write(&path, text).unwrap();
    let cfg = joined(&path);
    match Host::start(cfg) {
        Err(e @ HostError::Bind { .. }) => assert!(e.to_string().starts_with(&format!("cannot bind {taken}: ")), "{e}"),
        other => panic!("{:?}", other.err()),
    }
    assert!(!instance_answers(&instances, &dir.path().join("loop/project.toml")), "an instance started before the address was held");
    // The executable says the same on stderr and exits 2.
    let out = supervisao(dir.path()).arg(&path).stdin(Stdio::null()).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.starts_with(&format!("cannot bind {taken}: ")), "{err}");
    assert!(out.stdout.is_empty(), "nothing served, nothing announced");
    // Freed, the second session's own failure is the executable's answer.
    drop(held);
    let out = supervisao(dir.path()).arg(&path).stdin(Stdio::null()).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.starts_with("session `hall`: its project's instance: ") && err.contains("taken.duckdb: a database already stands there"), "{err}");
}

#[test]
fn nothing_starts_before_the_address_is_held_nor_under_check() {
    // The first session keeps its store on disk: a session started leaves its file.
    let dir = tempfile::tempdir().unwrap();
    let a = plant(&dir.path().join("bench-a"));
    let b = plant(&dir.path().join("bench-b"));
    let path = two_plants(dir.path(), &a, &b);
    let project = dir.path().join("loop/project.toml");
    let text = std::fs::read_to_string(&project).unwrap().replace("store = \"ram\"", "store = { disk = \"loop.duckdb\" }");
    std::fs::write(&project, text).unwrap();
    let store = dir.path().join("loop/loop.duckdb");
    // A check reads, checks and prints the plan, starting nothing: each way the executable takes one
    // (`main.rs`'s arms, the flag after the file and before it).
    let main_rs = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/main.rs")).unwrap();
    assert_eq!(main_rs.matches("c == \"--check\"").count(), 2, "the executable's ways of asking for a check, each driven here");
    for args in [vec![path.as_os_str().to_owned(), "--check".into()], vec!["--check".into(), path.as_os_str().to_owned()]] {
        let out = supervisao(dir.path()).args(&args).stdin(Stdio::null()).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        // Both sessions planned, in the file's order, and nothing served.
        let plan = String::from_utf8_lossy(&out.stdout).to_string();
        let (at_loop, at_hall) = (plan.find("session `loop` at /s/loop/: \"The loop\""), plan.find("session `hall` at /s/hall/: \"The hall\""));
        assert!(at_loop.is_some() && at_hall.is_some() && at_loop < at_hall && !plan.contains("serving on"), "{args:?}: {plan}");
        assert!(!store.exists(), "{args:?}: a check started a session");
    }
    // An address taken is refused before the first session starts.
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let taken = held.local_addr().unwrap();
    let text = std::fs::read_to_string(&path).unwrap().replace("bind = \"127.0.0.1:0\"", &format!("bind = \"{taken}\""));
    std::fs::write(&path, text).unwrap();
    match Host::start(joined(&path)) {
        Err(e @ HostError::Bind { .. }) => assert!(e.to_string().starts_with(&format!("cannot bind {taken}: ")), "{e}"),
        other => panic!("{:?}", other.err()),
    }
    assert!(!store.exists(), "an instance started before the address was held");
    // A check of the same file while its address is held (its host running, say): the plan all the
    // same, both sessions in it, nothing bound, nothing started, each way the executable takes one.
    for args in [vec![path.as_os_str().to_owned(), "--check".into()], vec!["--check".into(), path.as_os_str().to_owned()]] {
        let out = supervisao(dir.path()).args(&args).stdin(Stdio::null()).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?} with {taken} held: {}", String::from_utf8_lossy(&out.stderr));
        let plan = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(plan.contains("session `loop` at /s/loop/") && plan.contains("session `hall` at /s/hall/") && !plan.contains("serving on"), "{args:?} with {taken} held: {plan}");
        assert!(!store.exists(), "{args:?}: a check started a session");
    }
    drop(held);
}

#[test]
fn the_executable_serves_a_file_until_stdin_closes() {
    let dir = tempfile::tempdir().unwrap();
    let a = plant(&dir.path().join("bench-a"));
    let b = plant(&dir.path().join("bench-b"));
    let path = two_plants(dir.path(), &a, &b);
    // The first session keeps its store on disk: its instance, left by the host's stop and its last
    // member gone, closes it after its grace (its write-ahead log folded in and gone); an instance
    // left running, or ended without closing its store, leaves the log behind.
    let project = dir.path().join("loop/project.toml");
    let text = std::fs::read_to_string(&project).unwrap().replace("store = \"ram\"", "store = { disk = \"loop.duckdb\" }");
    std::fs::write(&project, text).unwrap();
    let mut child = supervisao(dir.path()).arg(&path).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut first = String::new();
    out.read_line(&mut first).unwrap();
    let url = first.trim().strip_prefix("serving on http://").and_then(|r| r.strip_suffix('/')).unwrap_or_else(|| panic!("{first}")).to_string();
    let addr: SocketAddr = url.parse().unwrap();
    let mut second = String::new();
    out.read_line(&mut second).unwrap();
    assert_eq!(second.trim(), format!("session `loop` at http://{addr}/s/loop/"));
    let mut third = String::new();
    out.read_line(&mut third).unwrap();
    assert_eq!(third.trim(), format!("session `hall` at http://{addr}/s/hall/"));
    let mut fourth = String::new();
    out.read_line(&mut fourth).unwrap();
    assert_eq!(fourth.trim(), "running; close stdin to stop");
    assert_eq!(get(addr, "/api/sessions").1["sessions"][1]["name"], json!("hall"));
    let (_, s) = get(addr, "/s/loop/portal/api/session");
    assert_eq!(s["session_name"], json!("the loop"));
    // A line on stdin is not a close, in any encoding (one in Latin-1 among them), nor an empty
    // one (a bare Enter, with or without its carriage return): it keeps serving.
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"hello\n").unwrap();
    stdin.write_all(b"n\xe3o\n").unwrap();
    stdin.write_all(b"\n").unwrap();
    stdin.write_all(b"\r\n").unwrap();
    stdin.flush().unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert!(child.try_wait().unwrap().is_none(), "a line stopped it");
    assert_eq!(get(addr, "/api/sessions").0, 200);
    // Closed with a stream open (a browser on the page), it stops at once, the stream ended.
    let mut sse = Sse::open(addr, "/s/loop/objects");
    assert!(sse.next(Duration::from_secs(10)).is_some());
    drop(stdin);
    let closed = std::time::Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        assert!(closed.elapsed() < Duration::from_secs(3), "it waited on an open stream: {:?}", closed.elapsed());
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(status.success(), "{status}");
    assert!(sse.ends_within(Duration::from_secs(5)), "the open stream ended");
    assert!(TcpStream::connect(addr).is_err(), "nothing serves after the stop");
    // Its instances left, each stops after its grace, its store closed.
    let store = dir.path().join("loop/loop.duckdb");
    let instances = home_instances(dir.path());
    assert!(wait(Duration::from_secs(20), || !instance_answers(&instances, &project) && !instance_answers(&instances, &dir.path().join("hall/project.toml"))), "the instances, left, stopped");
    assert!(wait(Duration::from_secs(10), || store.exists() && !dir.path().join("loop/loop.duckdb.wal").exists()), "the store was never closed: {:?}", std::fs::read_dir(dir.path().join("loop")).unwrap().map(|e| e.unwrap().file_name()).collect::<Vec<_>>());
}

/// A stop waits for nothing the instance computes: a dashboard over a view that takes seconds to
/// read, asked a second before the stop, is the instance's to compute, and the stop returns at once,
/// the request's connection closed; the instance, its last member gone, ends after its grace and
/// its computation, its store closed (no write-ahead log left). The view is read once first, so the
/// test knows the computation outlasts the stop by more than the three seconds the stop is given.
#[test]
fn a_stop_returns_at_once_while_a_dashboard_is_computed() {
    let dir = tempfile::tempdir().unwrap();
    let a = plant(&dir.path().join("bench-a"));
    let b = plant(&dir.path().join("bench-b"));
    let path = two_plants(dir.path(), &a, &b);
    // Read twice in each of two panels (its count, then its page): sized until the dashboard takes
    // more than four seconds here, whatever the engine and the machine's load make of one size
    // (about six seconds at the first size on the desk alone; 3.3 read here on 2026-11-23, after
    // portal's reads of a page changed, C-041): its size raised by half and the session started
    // afresh (its store removed) until it does.
    let project = dir.path().join("loop/project.toml");
    let base = std::fs::read_to_string(&project).unwrap().replace("store = \"ram\"", "store = { disk = \"loop.duckdb\" }");
    let binding = dir.path().join("loop/binding.toml");
    let text = std::fs::read_to_string(&binding).unwrap();
    let slow = text.matches("\n[[dashboard]]").count();
    std::fs::write(&binding, format!("{text}\n[[dashboard]]\nname = \"Slow\"\n\n[[dashboard.panel]]\nkind = \"table\"\ntable = \"slow\"\n\n[[dashboard.panel]]\nkind = \"table\"\ntable = \"slow\"\n")).unwrap();
    let mut n: u64 = 14_000;
    let instances = dir.path().join("instances");
    let (host, addr, takes) = loop {
        std::fs::write(&project, format!("{base}\n[[table]]\nname = \"slow\"\nsql = \"SELECT count(*) AS n FROM range({n}) a, range({n}) b WHERE (a.range * 31 + b.range) % 1000003 = 1\"\n")).unwrap();
        let host = Host::start(joined(&path)).unwrap();
        let addr = host.addr();
        // Read once whole: how long the dashboard takes to compute here (waited for as long as a
        // loaded machine needs, beyond the twenty seconds the shared reader allows).
        let started = std::time::Instant::now();
        let mut s = TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(300))).unwrap();
        // (HTTP/1.0: the body comes whole, never in chunks.)
        s.write_all(format!("GET /s/loop/dashboard/{slow} HTTP/1.0\r\nHost: {addr}\r\n\r\n").as_bytes()).unwrap();
        let mut raw = Vec::new();
        std::io::Read::read_to_end(&mut s, &mut raw).unwrap();
        let takes = started.elapsed();
        let text = String::from_utf8_lossy(&raw).into_owned();
        let (head, body) = text.split_once("\r\n\r\n").expect("a header block");
        let status: u16 = head.split_whitespace().nth(1).unwrap().parse().unwrap();
        let whole: Value = serde_json::from_str(body).unwrap_or_else(|e| panic!("{e}: {head} {body}"));
        assert_eq!((status, whole["panels"][0]["error"].clone()), (200, Value::Null), "{whole}");
        if takes > Duration::from_secs(4) || n > 60_000 {
            break (host, addr, takes);
        }
        host.stop();
        // Its instance gone (its grace past), its store removed: the next size starts afresh.
        assert!(wait(Duration::from_secs(30), || !instance_answers(&instances, &project)), "loop's instance, left, stopped");
        std::fs::remove_file(dir.path().join("loop/loop.duckdb")).unwrap();
        n = n * 3 / 2;
    };
    assert!(takes > Duration::from_secs(4), "the view is read in {takes:?} here at {n}: too quick to outlast a stop's first two seconds");
    // Asked again, and the host stopped a second later while it is computed.
    let asking = std::thread::spawn(move || {
        let mut s = TcpStream::connect(addr).unwrap();
        s.write_all(format!("GET /s/loop/dashboard/{slow} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n").as_bytes()).unwrap();
        let mut raw = Vec::new();
        let _ = std::io::Read::read_to_end(&mut s, &mut raw);
    });
    std::thread::sleep(Duration::from_secs(1));
    assert!(!asking.is_finished(), "the dashboard was answered within a second");
    let wal = dir.path().join("loop/loop.duckdb.wal");
    assert!(wal.exists(), "a write-ahead log while the instance runs");
    let stopping = std::time::Instant::now();
    host.stop();
    let stopped = stopping.elapsed();
    assert!(stopped < Duration::from_secs(3), "the stop waited {stopped:?} on what the instance computes (the dashboard takes {takes:?})");
    // The request asked through the host ends with it, its connection closed.
    assert!(wait(Duration::from_secs(5), || asking.is_finished()), "the request asked through the host outlived its stop");
    let _ = asking.join();
    // The instance ends once its grace and its computation are past, its store closed.
    let store = dir.path().join("loop/loop.duckdb");
    assert!(wait(takes * 2 + Duration::from_secs(30), || !instance_answers(&instances, &project) && !wal.exists()), "the instance's store was never closed: {:?}", std::fs::read_dir(dir.path().join("loop")).unwrap().map(|e| e.unwrap().file_name()).collect::<Vec<_>>());
    assert!(store.exists());
}

/// An answer's status and headers, by their names in lower case, read off the wire.
fn headers_of(addr: SocketAddr, path: &str) -> (u16, BTreeMap<String, String>) {
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    write!(s, "GET {path} HTTP/1.0\r\nHost: {addr}\r\n\r\n").unwrap();
    let mut r = BufReader::new(s);
    let mut line = String::new();
    r.read_line(&mut line).unwrap();
    let status: u16 = line.split_whitespace().nth(1).unwrap().parse().unwrap();
    let mut out = BTreeMap::new();
    loop {
        line.clear();
        r.read_line(&mut line).unwrap();
        let l = line.trim_end();
        if l.is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            out.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    (status, out)
}

/// Every kind of load and of script a page can be made to do, put straight into the document (past
/// the reader, as nothing the drawing may write could), aimed at `OTHER`: a picture by an SVG image,
/// an HTML image and a style's background; a script by its element, written inline and as a
/// handler; a sheet linked and one written inline importing another; a frame, an object, a font;
/// a fetch, a feed, a WebSocket, a beacon and a module imported. What runs says so in `__ran`.
/// Kept in a page from its first load: every refusal of its content policy, as `[directive, address]`
/// (the address the browser refused, or `inline`).
/// Every feed the page opens kept too (`__feeds`), so its loss and return can be told to the page as
/// its own feed tells them (a browser offline keeps a stream it already holds).
const WATCH: &str = "window.__refused = []; document.addEventListener('securitypolicyviolation', (e) => window.__refused.push([e.effectiveDirective, e.blockedURI])); window.__feeds = []; { const Feed = window.EventSource; window.EventSource = class extends Feed { constructor(...a) { super(...a); window.__feeds.push(this); } }; }";

/// Kept in a page from its first load: every listener it registers (`__listening`, as `[kind,
/// target]`, by `addEventListener` or an `on…` property), each wrapped so its call is counted by kind
/// (`__fired`) and by the element it was registered on (`__firedOn`); `__at` a point of a listening
/// element where it is topmost (scrolled into view), `__missed` the kinds a driven one never heard.
const LISTEN: &str = r#"window.__listening = []; window.__fired = {}; window.__firedOn = new WeakMap(); window.__targets = [];
{
  const fired = (type, fn) => typeof fn !== "function" ? fn : function (...a) {
    window.__fired[type] = (window.__fired[type] || 0) + 1;
    if (this && typeof this === "object") { if (!window.__firedOn.has(this)) window.__firedOn.set(this, new Set()); window.__firedOn.get(this).add(type); }
    return fn.apply(this, a);
  };
  const kept = new WeakMap();
  const add = EventTarget.prototype.addEventListener, remove = EventTarget.prototype.removeEventListener;
  EventTarget.prototype.addEventListener = function (type, fn, opts) {
    window.__listening.push([type, this]);
    if (typeof fn !== "function") return add.call(this, type, fn, opts);
    if (!kept.has(fn)) kept.set(fn, {});
    const m = kept.get(fn);
    if (!m[type]) m[type] = fired(type, fn);
    return add.call(this, type, m[type], opts);
  };
  EventTarget.prototype.removeEventListener = function (type, fn, opts) {
    const m = typeof fn === "function" ? kept.get(fn) : undefined;
    return remove.call(this, type, (m && m[type]) || fn, opts);
  };
  const protos = new Set();
  for (let p of [HTMLElement.prototype, SVGElement.prototype, EventSource.prototype]) for (; p && p !== Object.prototype; p = Object.getPrototypeOf(p)) protos.add(p);
  for (const proto of protos) {
    for (const k of Object.getOwnPropertyNames(proto)) {
      const d = Object.getOwnPropertyDescriptor(proto, k);
      if (!k.startsWith("on") || !d || !d.set || !d.configurable) continue;
      Object.defineProperty(proto, k, { ...d, set(fn) { window.__listening.push([k.slice(2), this]); d.set.call(this, fired(k.slice(2), fn)); } });
    }
  }
  window.__at = (i) => {
    const el = window.__targets[i];
    if (!el || !el.isConnected || el.disabled) return null;
    el.scrollIntoView({ block: "center", inline: "center" });
    const b = el.getBoundingClientRect();
    if (b.width < 1 || b.height < 1) return null;
    for (const [fx, fy] of [[0.5, 0.5], [0.3, 0.5], [0.7, 0.5], [0.5, 0.3], [0.5, 0.7], [0.2, 0.2], [0.8, 0.8]]) {
      const x = b.left + b.width * fx, y = b.top + b.height * fy;
      const hit = document.elementFromPoint(x, y);
      if (hit && (hit === el || el.contains(hit))) return [x, y, b.width, b.height, el.matches("svg.plant [data-key]")];
    }
    return null;
  };
  window.__driven = new WeakSet();
  window.__missed = (i, kinds) => {
    const el = window.__targets[i];
    window.__driven.add(el);
    const got = window.__firedOn.get(el) || new Set();
    return el.isConnected ? kinds.filter((k) => !got.has(k)) : [];
  };
}"#;

/// The elements a page listens on for the pointer or the wheel, in the document and not driven yet,
/// each with the kinds it listens for (kept in `__targets` for `__at` and `__missed`).
const TARGETS: &str = r#"(() => {
  const mouse = ["click", "mousedown", "mouseup", "mousemove", "mouseleave", "wheel"];
  const kinds = new Map();
  for (const [type, t] of window.__listening) if (t instanceof Element && t.isConnected && !window.__driven.has(t) && mouse.includes(type)) { if (!kinds.has(t)) kinds.set(t, new Set()); kinds.get(t).add(type); }
  window.__targets = [...kinds.keys()];
  return window.__targets.map((el, i) => [i, [...kinds.get(el)]]);
})()"#;

/// The kinds of pointer input a page registered a listener for (on an element or the window) and
/// never heard.
const UNHEARD: &str = r#"(() => {
  const mouse = ["click", "mousedown", "mouseup", "mousemove", "mouseleave", "wheel"];
  const reg = new Set(window.__listening.filter(([k, t]) => mouse.includes(k) && (t instanceof Element || t === window)).map(([k]) => k));
  return [...reg].filter((k) => !window.__fired[k]).sort();
})()"#;

/// How the policy test drives every kind of event the page's source listens for (`listened_kinds`):
/// the pointer and the wheel through the browser's own input (`drive_every_listener`), the rest as
/// the page meets them.
const DRIVEN: [(&str, &str); 13] = [
    ("click", "pressed and released on every element listening, and every button and attention row pressed (PRESS_ALL)"),
    ("mousedown", "dragged from every element listening"),
    ("mouseup", "released after every drag and press, and pressed and released on every element listening"),
    ("mousemove", "moved over every element listening, and dragged"),
    ("mouseleave", "moved over and off every element listening"),
    ("wheel", "turned both ways over every element listening"),
    ("change", "the session picker, driven apart (it leaves the page)"),
    ("hashchange", "every view shown by its address"),
    ("snapshot", "the feed's first event, on every load"),
    ("objects", "an object's state changed while the page is open"),
    ("session", "the session's status, sent while the page is open"),
    ("open", "the feed's return, dispatched on it, and its first opening"),
    ("error", "the feed's loss, dispatched on it, and the feed refused (FAILING)"),
];

/// Every kind of event the page's source listens for (`web/src`): each `addEventListener("…")`
/// and each `.on… =` it writes (with or without spaces round the `=`). A registration the reading
/// cannot take (its kind in a variable, in other quotes) fails the reading: every
/// `addEventListener(` is one with its kind written in double quotes.
fn listened_kinds() -> std::collections::BTreeSet<String> {
    let mut kinds = std::collections::BTreeSet::new();
    for (file, text) in page_sources() {
        assert_eq!(text.matches("addEventListener(").count(), text.matches("addEventListener(\"").count(), "{file}: a listener whose kind the reading cannot take");
        for (at, _) in text.match_indices("addEventListener(\"") {
            let kind: String = text[at + 18..].chars().take_while(|c| c.is_ascii_lowercase()).collect();
            kinds.insert(kind);
        }
        for (at, _) in text.match_indices(".on") {
            let kind: String = text[at + 3..].chars().take_while(|c| c.is_ascii_lowercase()).collect();
            let rest = text[at + 3 + kind.len()..].trim_start_matches(' ');
            if !kind.is_empty() && rest.starts_with('=') && !rest.starts_with("==") && !rest.starts_with("=>") {
                kinds.insert(kind);
            }
        }
    }
    kinds
}

/// The page's TypeScript sources (`web/src`), by file name.
fn page_sources() -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web/src");
    let mut out: Vec<(String, String)> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "ts")).map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n"))).collect();
    out.sort();
    out
}

/// Every way the page's source can ask anything of a server, the reading's starts: `getJson` (typed
/// or not), `fetch`, an `EventSource`; and the ways no ask of it is written today (a WebSocket, a
/// beacon, an `XMLHttpRequest`, a module loaded at run time), each of which the reading refuses
/// until it is read.
const ASK_STARTS: [&str; 8] = ["getJson<", "getJson(", "fetch(", "new EventSource(", "new WebSocket(", "sendBeacon(", "XMLHttpRequest", "import("];

/// Every ask the page's source makes: the address each `getJson`, `fetch` and `EventSource` is
/// written with as a string, the session's base dropped and every value put in it written `*`. An
/// ask the reading cannot take (its address not written there as a string, or by a way of asking
/// not read) fails the reading; the one call it passes is `getJson`'s own `fetch` of the address it
/// is given (`api.ts`), and `getJson`'s own declaration.
fn page_asks() -> std::collections::BTreeSet<String> {
    let mut asks = std::collections::BTreeSet::new();
    let mut unread = Vec::new();
    for (file, text) in page_sources() {
        for start in ASK_STARTS {
            for (at, _) in text.match_indices(start) {
                let line = &text[at..at + text[at..].find('\n').unwrap_or(text.len() - at)];
                let whole = &text[text[..at].rfind('\n').map_or(0, |n| n + 1)..at + line.len()];
                if whole.contains("function getJson") || (file == "api.ts" && whole.trim_start().starts_with("const r = await fetch(url,")) {
                    continue;
                }
                // The call's own parenthesis (after a type argument, for a typed `getJson`), its address
                // a string written there.
                let open = match start {
                    "getJson<" => line.find(">(").map(|g| g + 1),
                    "getJson(" | "fetch(" | "new EventSource(" => Some(start.len() - 1),
                    _ => None,
                };
                let read = open.filter(|o| matches!(line[o + 1..].chars().next(), Some('\u{60}') | Some('"')));
                let Some(open) = read else {
                    unread.push(format!("{file}: {}", whole.trim()));
                    continue;
                };
                let quote = line[open + 1..].chars().next().unwrap();
                let body = &line[open + 2..];
                let mut written = body[..body.find(quote).unwrap()].to_string();
                for b in ["${base(this.name)}", "${base(name)}", "${base}"] {
                    written = written.replace(b, "");
                }
                while let Some(s) = written.find("${") {
                    let e = s + written[s..].find('}').unwrap();
                    written.replace_range(s..=e, "*");
                }
                asks.insert(written);
            }
        }
    }
    assert_eq!(unread, Vec::<String>::new(), "an ask of the page's source the reading cannot take");
    asks
}
/// Every ask the page makes (`page_asks`) and the page of the policy test it is refused on: 0 the
/// sessions' list, 1 to 5 a session's page (1 and 2 its start failing, 3 to 5 its views shown).
const FAILING: [(&str, usize); 10] = [
    ("/api/sessions", 0),
    ("/binding", 1),
    ("/layout.svg", 2),
    ("/objects", 3),
    ("/dashboard/*", 3),
    ("/portal/api/table/data?*", 3),
    ("/portal/api/series/data?*", 4),
    ("/portal/api/opc/write", 4),
    ("/portal/api/tables", 5),
    ("/portal/api/series", 5),
];

/// Whether `url` matches a pattern of the browser's blocking (`*` any run of characters).
fn glob(pattern: &str, url: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    let mut at = 0;
    for (i, p) in parts.iter().enumerate() {
        if i == 0 {
            if !url.starts_with(p) {
                return false;
            }
            at = p.len();
        } else if i == parts.len() - 1 {
            return url.len() >= at + p.len() && url.ends_with(p);
        } else {
            match url[at..].find(p) {
                Some(k) => at += k + p.len(),
                None => return false,
            }
        }
    }
    at == url.len()
}

/// A page watched as `watched_from_first_load` watches one, every request matching one of
/// `blocked` refused by the browser from its first load.
fn watched_failing(url: &str, blocked: &[String]) -> Browser {
    let mut p = Browser::open("about:blank");
    p.call("Page.enable", json!({}));
    p.call("Log.enable", json!({}));
    p.call("Network.enable", json!({}));
    p.call("Network.setBlockedURLs", json!({ "urls": blocked }));
    p.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": WATCH }));
    p.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": LISTEN }));
    p.navigate_loaded(url, Duration::from_secs(20));
    p
}

/// The addresses a watched page asked and the browser refused by its blocking, by its own report.
fn blocked_by_browser(p: &mut Browser) -> Vec<String> {
    let sent: BTreeMap<String, String> = p.events_of("Network.requestWillBeSent").iter().map(|e| (e["params"]["requestId"].as_str().unwrap_or("").to_string(), e["params"]["request"]["url"].as_str().unwrap_or("").to_string())).collect();
    p.events_of("Network.loadingFailed").iter().filter(|e| e["params"]["blockedReason"].is_string()).filter_map(|e| sent.get(e["params"]["requestId"].as_str().unwrap_or("")).cloned()).collect()
}

/// One pointer event through the browser's own input.
fn pointer(page: &mut Browser, kind: &str, x: f64, y: f64, buttons: u8) {
    let button = if kind == "mouseMoved" && buttons == 0 { "none" } else { "left" };
    page.call("Input.dispatchMouseEvent", json!({ "type": kind, "x": x, "y": y, "button": button, "buttons": buttons, "clickCount": if kind == "mouseMoved" { 0 } else { 1 } }));
}

/// Every element the page listens on for the pointer or the wheel (`LISTEN`'s census, `TARGETS`),
/// still in the document, enabled, drawn and topmost at a point of it, driven through the
/// browser's own input by each kind it listens for (moved over and off, pressed and released,
/// dragged, the wheel turned both ways), every one of its kinds heard there; each once in the
/// document. Again after a pass, for what a press built or showed (a selection's writes, a layer
/// turned back on), up to three passes. Returns how many were driven and how many of those a keyed
/// marker's clones.
fn drive_every_listener(page: &mut Browser, what: &str) -> (usize, usize) {
    let (mut driven, mut clones) = (0, 0);
    for _ in 0..3 {
        let before = driven;
        drive_a_pass(page, what, &mut driven, &mut clones);
        if driven == before {
            break;
        }
    }
    (driven, clones)
}

/// One pass of `drive_every_listener`.
fn drive_a_pass(page: &mut Browser, what: &str, driven: &mut usize, clones: &mut usize) {
    let targets = page.eval(TARGETS);
    for t in targets.as_array().unwrap() {
        let i = t[0].as_u64().unwrap();
        let kinds: Vec<String> = t[1].as_array().unwrap().iter().map(|k| k.as_str().unwrap().to_string()).collect();
        // Aimed anew and driven again, up to four times, while a kind is unheard: a marker slides
        // between the place it is aimed at and the press (the page's own transition).
        let mut missed = json!(null);
        let mut clone = false;
        for attempt in 0..4 {
            let at = page.eval(&format!("window.__at({i})"));
            let Some(a) = at.as_array() else {
                if attempt == 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(150));
                continue;
            };
            let (x, y, w) = (a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), a[2].as_f64().unwrap());
            clone = a[4] == json!(true);
            let has = |k: &str| kinds.iter().any(|x| x == k);
            if has("mousemove") || has("mouseleave") {
                pointer(page, "mouseMoved", x, y, 0);
                pointer(page, "mouseMoved", x + w / 8.0, y, 0);
                pointer(page, "mouseMoved", 1.0, 1.0, 0);
            }
            if has("click") || has("mouseup") {
                pointer(page, "mouseMoved", x, y, 0);
                pointer(page, "mousePressed", x, y, 1);
                pointer(page, "mouseReleased", x, y, 0);
            }
            if has("mousedown") {
                pointer(page, "mouseMoved", x, y, 0);
                pointer(page, "mousePressed", x, y, 1);
                pointer(page, "mouseMoved", x + 20.0, y + 12.0, 1);
                pointer(page, "mouseReleased", x + 20.0, y + 12.0, 0);
            }
            if has("wheel") {
                for dy in [120.0, -120.0] {
                    page.call("Input.dispatchMouseEvent", json!({ "type": "mouseWheel", "x": x, "y": y, "deltaX": 0, "deltaY": dy }));
                }
            }
            missed = page.eval(&format!("window.__missed({i}, {})", serde_json::to_string(&kinds).unwrap()));
            if missed == json!([]) {
                break;
            }
        }
        if missed.is_null() {
            continue;
        }
        assert_eq!(missed, json!([]), "{what}: an element listening for {kinds:?} that did not hear the pointer: {}", page.eval(&format!("window.__targets[{i}].outerHTML.slice(0, 200)")));
        *driven += 1;
        if clone {
            *clones += 1;
        }
    }
}

/// Every kind of load and of script a page can be made to do, each aimed at its own address on the
/// other host (`fire(other)`), with the directive the policy refuses it by and the address it
/// refuses (`inline` for one written in the page): a picture by an SVG image, an HTML image, a
/// style's background and its cursor; a paint, a filter, a mask, a clip path and a marker from
/// another document, each in a `style` attribute as a drawing writes its paint; a script by its
/// element, written inline and as a handler; a sheet linked and one written inline importing
/// another; a frame, an object, a font; a fetch, a feed, a WebSocket, a beacon and a module
/// imported. Run in a page (its `svg.plant`) or in a blank document (an `svg.plant` made in it).
/// What runs says so in `__ran`.
const PAGE_KINDS: &str = r#"(() => {
  const svgNS = "http://www.w3.org/2000/svg";
  window.__ran = [];
  let plant = document.querySelector("svg.plant");
  if (!plant) { plant = document.createElementNS(svgNS, "svg"); plant.setAttribute("class", "plant"); plant.setAttribute("width", "40"); plant.setAttribute("height", "40"); document.body.append(plant); }
  const shape = (name, style) => { const e = document.createElementNS(svgNS, name); e.setAttribute("style", style); if (name === "path") e.setAttribute("d", "M 1 1 L 9 9"); else { e.setAttribute("width", "4"); e.setAttribute("height", "4"); } plant.append(e); };
  const kinds = [
    ["an SVG image", "img-src", "/svg-image.png", (o) => { const e = document.createElementNS(svgNS, "image"); e.setAttribute("href", o + "/svg-image.png"); e.setAttribute("width", "4"); e.setAttribute("height", "4"); plant.append(e); }],
    ["an HTML image", "img-src", "/img.png", (o) => { const e = new Image(); e.src = o + "/img.png"; document.body.append(e); }],
    ["a style's background", "img-src", "/bg.png", (o) => { const e = document.createElement("div"); e.setAttribute("style", `background-image: url(${o}/bg.png); width: 4px; height: 4px`); document.body.append(e); }],
    ["a style's cursor", "img-src", "/cursor.png", (o) => { const e = document.createElement("div"); e.setAttribute("style", `cursor: url(${o}/cursor.png), auto; width: 4px; height: 4px`); document.body.append(e); }],
    ["a paint from another document", "img-src", "/paint.svg", (o) => shape("rect", `fill: url(${o}/paint.svg#p)`)],
    ["a filter from another document", "img-src", "/filter.svg", (o) => shape("rect", `filter: url(${o}/filter.svg#f)`)],
    ["a mask from another document", "img-src", "/mask.svg", (o) => shape("rect", `mask: url(${o}/mask.svg#m)`)],
    ["a clip path from another document", "img-src", "/clip.svg", (o) => shape("rect", `clip-path: url(${o}/clip.svg#c)`)],
    ["a marker from another document", "img-src", "/marker.svg", (o) => shape("path", `marker-start: url(${o}/marker.svg#m); stroke: black`)],
    ["a script element", "script-src-elem", "/s.js", (o) => { const e = document.createElement("script"); e.src = o + "/s.js"; document.head.append(e); }],
    ["a script written inline", "script-src-elem", "inline", () => { const e = document.createElement("script"); e.textContent = "window.__ran.push('inline')"; document.head.append(e); }],
    ["a handler written in markup", "script-src-attr", "inline", () => { const e = document.createElement("button"); e.setAttribute("onclick", "window.__ran.push('handler')"); document.body.append(e); e.click(); }],
    ["a sheet linked", "style-src-elem", "/x.css", (o) => { const e = document.createElement("link"); e.rel = "stylesheet"; e.href = o + "/x.css"; document.head.append(e); }],
    ["a sheet written inline", "style-src-elem", "inline", (o) => { const e = document.createElement("style"); e.textContent = `@import url(${o}/imported.css); body { --probe: 1 }`; document.head.append(e); }],
    ["a frame", "frame-src", "/frame", (o) => { const e = document.createElement("iframe"); e.src = o + "/frame"; document.body.append(e); }],
    ["an object", "object-src", "/object", (o) => { const e = document.createElement("object"); e.data = o + "/object"; document.body.append(e); }],
    ["a font", "font-src", "/f.woff", async (o) => { try { await new FontFace("probe", `url(${o}/f.woff)`).load(); } catch {} }],
    ["a fetch", "connect-src", "/fetch", async (o) => { try { await fetch(o + "/fetch"); } catch {} }],
    ["a feed", "connect-src", "/feed", (o) => { try { new EventSource(o + "/feed"); } catch {} }],
    ["a WebSocket", "connect-src", "/socket", (o) => { try { new WebSocket(o.replace("http:", "ws:") + "/socket"); } catch {} }],
    ["a beacon", "connect-src", "/beacon", (o) => { try { navigator.sendBeacon(o + "/beacon", "x"); } catch {} }],
    ["a module imported", "script-src-elem", "/module.js", async (o) => { try { await import(o + "/module.js"); } catch {} }],
    ["a picture in a filter", "img-src", "/feimage.png", (o) => { const f = document.createElementNS(svgNS, "filter"); f.id = "probe-filter"; const i = document.createElementNS(svgNS, "feImage"); i.setAttribute("href", o + "/feimage.png"); f.append(i); plant.append(f); shape("rect", "filter: url(#probe-filter)"); }],
    ["a use of another document", "img-src", "/use.svg", (o) => { const e = document.createElementNS(svgNS, "use"); e.setAttribute("href", o + "/use.svg#u"); plant.append(e); }],
    ["a paint in a presentation attribute", "img-src", "/attr-paint.svg", (o) => { const e = document.createElementNS(svgNS, "rect"); e.setAttribute("width", "4"); e.setAttribute("height", "4"); e.setAttribute("fill", `url(${o}/attr-paint.svg#p)`); plant.append(e); }],
    ["a video", "media-src", "/video.mp4", (o) => { const e = document.createElement("video"); e.preload = "auto"; e.src = o + "/video.mp4"; document.body.append(e); }],
    ["an audio", "media-src", "/audio.mp3", (o) => { const e = document.createElement("audio"); e.preload = "auto"; e.src = o + "/audio.mp3"; document.body.append(e); }],
    ["a manifest", "manifest-src", "/manifest.json", (o) => { const e = document.createElement("link"); e.rel = "manifest"; e.href = o + "/manifest.json"; document.head.append(e); }],
    ["a prefetch hint", "default-src", "/prefetch", (o) => { const e = document.createElement("link"); e.rel = "prefetch"; e.href = o + "/prefetch"; document.head.append(e); }],
  ];
  window.__probes = Object.fromEntries(kinds.map(([n, , , f]) => [n, f]));
  return kinds.map(([n, d, a]) => [n, d, a]);
})()"#;

/// The kinds a drawing opened alone can be made to do (an SVG document, no body), each aimed at its
/// own address: a picture by an SVG image and by an HTML image in a foreign object; a paint, a
/// filter, a mask, a clip path and a marker from another document in a `style` attribute; a sheet
/// importing another; a script written inline and one linked; a handler; a fetch.
const DRAWING_KINDS: &str = r#"(() => {
  const svgNS = "http://www.w3.org/2000/svg";
  window.__ran = [];
  const root = document.documentElement;
  const shape = (name, style) => { const e = document.createElementNS(svgNS, name); e.setAttribute("style", style); if (name === "path") e.setAttribute("d", "M 1 1 L 9 9"); else { e.setAttribute("width", "4"); e.setAttribute("height", "4"); } root.append(e); };
  const kinds = [
    ["an SVG image", "/drawing-image.png", (o) => { const e = document.createElementNS(svgNS, "image"); e.setAttribute("href", o + "/drawing-image.png"); e.setAttribute("width", "4"); e.setAttribute("height", "4"); root.append(e); }],
    ["an HTML image in a foreign object", "/drawing-img.png", (o) => { const f = document.createElementNS(svgNS, "foreignObject"); f.setAttribute("width", "4"); f.setAttribute("height", "4"); const i = document.createElementNS("http://www.w3.org/1999/xhtml", "img"); i.setAttribute("src", o + "/drawing-img.png"); f.append(i); root.append(f); }],
    ["a paint from another document", "/drawing-paint.svg", (o) => shape("rect", `fill: url(${o}/drawing-paint.svg#p)`)],
    ["a filter from another document", "/drawing-filter.svg", (o) => shape("rect", `filter: url(${o}/drawing-filter.svg#f)`)],
    ["a mask from another document", "/drawing-mask.svg", (o) => shape("rect", `mask: url(${o}/drawing-mask.svg#m)`)],
    ["a clip path from another document", "/drawing-clip.svg", (o) => shape("rect", `clip-path: url(${o}/drawing-clip.svg#c)`)],
    ["a marker from another document", "/drawing-marker.svg", (o) => shape("path", `marker-start: url(${o}/drawing-marker.svg#m); stroke: black`)],
    ["a sheet importing another", "/drawing.css", (o) => { const e = document.createElementNS(svgNS, "style"); e.textContent = `@import url(${o}/drawing.css);`; root.append(e); }],
    ["a script written inline", "inline", () => { const e = document.createElementNS(svgNS, "script"); e.textContent = "window.__ran.push('script')"; root.append(e); }],
    ["a script linked", "/drawing.js", (o) => { const e = document.createElementNS(svgNS, "script"); e.setAttribute("href", o + "/drawing.js"); root.append(e); }],
    ["a handler", "inline", () => { const e = document.createElementNS(svgNS, "rect"); e.setAttribute("onclick", "window.__ran.push('handler')"); root.append(e); e.dispatchEvent(new MouseEvent("click")); }],
    ["a fetch", "/drawing-fetch", async (o) => { try { await fetch(o + "/drawing-fetch"); } catch {} }],
    ["a picture in a filter", "/drawing-feimage.png", (o) => { const f = document.createElementNS(svgNS, "filter"); f.id = "probe-filter"; const i = document.createElementNS(svgNS, "feImage"); i.setAttribute("href", o + "/drawing-feimage.png"); f.append(i); root.append(f); shape("rect", "filter: url(#probe-filter)"); }],
    ["a use of another document", "/drawing-use.svg", (o) => { const e = document.createElementNS(svgNS, "use"); e.setAttribute("href", o + "/drawing-use.svg#u"); root.append(e); }],
    ["a paint in a presentation attribute", "/drawing-attr-paint.svg", (o) => { const e = document.createElementNS(svgNS, "rect"); e.setAttribute("width", "4"); e.setAttribute("height", "4"); e.setAttribute("fill", `url(${o}/drawing-attr-paint.svg#p)`); root.append(e); }],
  ];
  window.__probes = Object.fromEntries(kinds.map(([n, , f]) => [n, f]));
  return kinds.map(([n, a]) => [n, a]);
})()"#;

/// The other host: a listener counting every connection made to it, keeping the first line each one
/// asks (empty for one opened bare, asking nothing), until `stop`.
struct OtherHost {
    port: u16,
    asked: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    watcher: Option<std::thread::JoinHandle<()>>,
}

impl OtherHost {
    fn start() -> OtherHost {
        let other = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = other.local_addr().unwrap().port();
        other.set_nonblocking(true).unwrap();
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let watcher = std::thread::spawn({
            let (asked, stop) = (std::sync::Arc::clone(&asked), std::sync::Arc::clone(&stop));
            move || {
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    match other.accept() {
                        Ok((s, _)) => {
                            let asked = std::sync::Arc::clone(&asked);
                            // Each connection read apart, so a slow one never holds the next back.
                            std::thread::spawn(move || {
                                s.set_nonblocking(false).ok();
                                s.set_read_timeout(Some(Duration::from_millis(500))).ok();
                                let mut first = String::new();
                                let _ = BufReader::new(s).read_line(&mut first);
                                asked.lock().unwrap().push(first.trim_end().to_string());
                            });
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(20)),
                    }
                }
            }
        });
        OtherHost { port, asked, stop, watcher: Some(watcher) }
    }

    fn address(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// What was asked since `from` (a count of connections), the bare connections apart.
    fn requests_since(&self, from: usize) -> Vec<String> {
        self.asked.lock().unwrap()[from..].iter().filter(|l| !l.is_empty()).cloned().collect()
    }

    fn count(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

impl Drop for OtherHost {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(w) = self.watcher.take() {
            let _ = w.join();
        }
    }
}

/// A server on this machine answering every request with `body` and no policy at all (an SVG
/// drawing: the control for the drawing served alone; or a page of another origin), until dropped.
struct Plain {
    port: u16,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    server: Option<std::thread::JoinHandle<()>>,
}

impl Plain {
    fn serve(body: String) -> Plain {
        Plain::serve_as(body, "image/svg+xml")
    }

    fn serve_as(body: String, kind: &'static str) -> Plain {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        l.set_nonblocking(true).unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let server = std::thread::spawn({
            let stop = std::sync::Arc::clone(&stop);
            move || {
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    match l.accept() {
                        Ok((mut s, _)) => {
                            s.set_nonblocking(false).ok();
                            s.set_read_timeout(Some(Duration::from_millis(500))).ok();
                            let mut r = BufReader::new(s.try_clone().unwrap());
                            let mut line = String::new();
                            while r.read_line(&mut line).is_ok_and(|n| n > 2) {
                                line.clear();
                            }
                            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(20)),
                    }
                }
            }
        });
        Plain { port, stop, server: Some(server) }
    }
}

impl Drop for Plain {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(s) = self.server.take() {
            let _ = s.join();
        }
    }
}

/// Every control the page has built on the screen shown, pressed in turn, each found anew (a press
/// may build others: a table's pager, a selected object's writes): every button (a layer, a zoom, a
/// dashboard's tab, a table, a page of it, a series, a write, confirmed) and every row of the
/// attention list. What a press leaves the page by (the session picker, a session's card) is driven
/// apart. Returns what it pressed.
const PRESS_ALL: &str = r#"(async () => {
  window.confirm = () => true;
  const pressed = [];
  for (let i = 0; i < 80; i++) {
    const all = [...document.querySelectorAll("button, .side ul.attention li")];
    if (i >= all.length) break;
    const el = all[i];
    if (el.disabled) continue;
    pressed.push(`${el.tagName.toLowerCase()}.${el.className} ${el.textContent.trim().slice(0, 24)}`);
    el.click();
    await new Promise((ok) => setTimeout(ok, 300));
  }
  return pressed;
})()"#;

/// What a watched page refused: nothing, by its own report (`WATCH`) and by the browser's log, which
/// keeps a refusal of a document since left (`/` handing over to a session's page, a picker's).
fn refused_nothing(page: &mut Browser, what: &str) {
    assert_eq!(page.eval("window.__refused"), json!([]), "{what}: refused nothing");
    let said: Vec<String> = page.events_of("Log.entryAdded").iter().map(|e| e["params"]["entry"]["text"].as_str().unwrap_or("").to_string()).filter(|t| t.contains("Content Security Policy")).collect();
    assert_eq!(said, Vec::<String>::new(), "{what}: a refusal in the browser's log");
}

/// Every view a session's page lists in its tabs, shown in turn and drawn (a table and a series
/// picked, the first of each list, where the list came), then every control on it pressed
/// (`PRESS_ALL`) and every element listening for the pointer or the wheel driven by the browser's
/// own input (`drive_every_listener`), its page refusing nothing under its policy; every kind of
/// pointer input the page listens for heard. Returns how many of a keyed marker's clones it drove.
fn every_view_refuses_nothing(page: &mut Browser, session: &str) -> usize {
    let views: Vec<String> = page.eval(r#"[...document.querySelectorAll(".tabs [data-view]")].map((a) => a.dataset.view)"#).as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
    assert!(views.len() >= 5 && views.contains(&"layout".to_string()), "{session}: {views:?}");
    let (mut pressed, mut driven, mut clones) = (0, 0, 0);
    for view in &views {
        page.eval(&format!("location.hash = {}; true", serde_json::to_string(view).unwrap()));
        page.wait_for("document.querySelector('main') && document.querySelector('main').children.length > 0 ? true : null", Duration::from_secs(20));
        if view == "tables" || view == "series" {
            page.wait_for("document.querySelector('.list button[data-table], .list button[data-series]') || document.querySelector('.list-main')?.dataset.screen === 'error' ? true : null", Duration::from_secs(20));
            page.eval("document.querySelector('.list button[data-table], .list button[data-series]')?.click(); true");
            page.wait_for("['page', 'chart', 'waiting', 'error'].includes(document.querySelector('.list-main')?.dataset.screen) ? true : null", Duration::from_secs(20));
        }
        std::thread::sleep(Duration::from_millis(1200));
        refused_nothing(page, &format!("{session}: the {view} view"));
        pressed += page.eval(PRESS_ALL).as_array().unwrap().len();
        std::thread::sleep(Duration::from_millis(1200));
        refused_nothing(page, &format!("{session}: every control of the {view} view pressed"));
        let (n, c) = drive_every_listener(page, &format!("{session}: the {view} view"));
        (driven, clones) = (driven + n, clones + c);
        std::thread::sleep(Duration::from_millis(1200));
        refused_nothing(page, &format!("{session}: every element of the {view} view listening for the pointer driven"));
    }
    assert!(pressed >= views.len() && driven >= views.len(), "{session}: controls pressed: {pressed}, elements driven: {driven}");
    assert_eq!(page.eval(UNHEARD), json!([]), "{session}: kinds of pointer input the page listens for and never heard");
    // And every kind of event the page registered as it ran (on the window, the document, an
    // element or the feed, however its source wrote it), one the test drives (`DRIVEN`).
    let registered: Vec<String> = page.eval("[...new Set(window.__listening.map(([k]) => k))].sort()").as_array().unwrap().iter().map(|k| k.as_str().unwrap().to_string()).collect();
    let undriven: Vec<&String> = registered.iter().filter(|k| !DRIVEN.iter().any(|(d, _)| d == k)).collect();
    assert!(undriven.is_empty(), "{session}: kinds of event the page registered and the test does not drive: {undriven:?}");
    clones
}

/// A browser watched from its first load at `url` (`WATCH` registered before it, the browser's log
/// kept), returned once that document has loaded, waited for through the protocol's page events
/// (`navigate_loaded`).
fn watched_from_first_load(url: &str) -> Browser {
    let mut p = Browser::open("about:blank");
    p.call("Page.enable", json!({}));
    p.call("Log.enable", json!({}));
    p.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": WATCH }));
    p.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": LISTEN }));
    p.navigate_loaded(url, Duration::from_secs(20));
    p
}

/// The host's content policy (Q23), word for word on the page and on the drawing's own route, and
/// every answer the host gives `nosniff`; and in the browser, proven as a layer of its own, past
/// the reader. Every screen of the page as built refuses nothing under it: the sessions' list at
/// `/`, and of a session every view its own tabs list, each drawn (the layout with an embedded
/// picture in its drawing, a dashboard, a table and a series picked, the alarms) and an object
/// selected with its sparkline. Then every kind of load and of script (`PAGE_KINDS`), each alone:
/// in a blank document with no policy it asks the other host (a listener standing for it) or runs,
/// so the probe is live; put into the mounted page it asks nothing and runs nothing, refused by its
/// own address under its directive. A kind the browser asks nothing for even with no policy (some
/// of the references to another document) is named, and asks nothing under the policy either. The
/// drawing opened alone at its own route is sandboxed (an origin of no one's): each of its kinds
/// (`DRAWING_KINDS`) live in a drawing with no policy (a `data:` one) asks and runs nothing there.
/// A connection opened bare, asking nothing (the browser's own preconnect for a frame, before its
/// policy refuses the frame), is the stated limit.
#[test]
fn the_page_loads_and_runs_its_own_files_alone_whatever_its_drawing_points_to() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (plant(&dir.path().join("bench-a")), plant(&dir.path().join("bench-b")));
    let path = two_plants(dir.path(), &a, &b);
    // The other host, which counts (a connection made from here is seen, asking nothing).
    let other = OtherHost::start();
    // A picture embedded in loop's drawing, beside the objects; and Inkscape's script beside a mesh
    // gradient as the root's last child (Q27, decided: the reader drops it and loads the drawing),
    // its code asking the other host, so a run of it anywhere is seen.
    let svg_path = dir.path().join("loop/layout.svg");
    let svg = std::fs::read_to_string(&svg_path).unwrap();
    assert!(svg.contains("</svg>"));
    let polyfill = format!("  <script id=\"mesh_polyfill\" type=\"text/javascript\"><![CDATA[\n// Use Canvas to render a mesh gradient, passing the rendering to an image via a data stream.\nfetch(\"{}/polyfill-ran\");\n]]></script>\n", other.address());
    // A keyed marker on the loop (its positions read from the sorter's log), so a clone of it is
    // drawn and driven like any element the page listens on; its keys kept an hour (a key is
    // forgotten 10 s after its last sample by default, before the layout view is driven).
    std::fs::write(&svg_path, svg.replacen("</svg>", &format!("  <circle id=\"tracked\" r=\"4\"/>\n  <image id=\"pic\" x=\"2\" y=\"2\" width=\"8\" height=\"8\" href=\"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==\"/>\n{polyfill}</svg>"), 1)).unwrap();
    let polyfill_ran = |from: usize| other.requests_since(from).iter().any(|l| l.contains("/polyfill-ran"));
    let binding = dir.path().join("loop/binding.toml");
    let text = std::fs::read_to_string(&binding).unwrap();
    std::fs::write(&binding, text.replacen("\n[[dashboard]]", "\n[[object]]\nid = \"tracked\"\nlabel = \"Tracked\"\nvalue = { source = \"sorter\", series = \"at\" }\nshow = \"move\"\npath = \"loop\"\nstale_after_ms = 3600000\n\n[[dashboard]]", 1)).unwrap();
    let project = dir.path().join("loop/project.toml");
    let text = std::fs::read_to_string(&project).unwrap();
    std::fs::write(&project, format!("{text}\n[[rule]]\nname = \"positions\"\npattern = 'POS item=(?P<item>\\w+) at=(?P<at>[0-9.]+)'\nscope = \"sorter\"\ntypes = {{ at = \"float\" }}\nkey = \"item\"\n")).unwrap();
    std::fs::write(dir.path().join("loop/sorts.log"), "").unwrap();
    let host = Host::start(joined(&path)).unwrap();
    let addr = host.addr();
    // Loop's sorts and two keys of its keyed marker said: a trend with points under the pointer, a
    // clone for each key.
    let now = store_now();
    let log = dir.path().join("loop/sorts.log");
    append(&log, &[1, 2, 3].map(|o| format!("{} SORT outlet={o} travel={}.0 rate=9{o}.5", stamp(now), 10 + o)));
    append(&log, &[format!("{} POS item=A1 at=10", stamp(now)), format!("{} POS item=B2 at=50", stamp(now))]);
    assert!(wait(Duration::from_secs(20), || object(&get(addr, "/s/loop/objects.json").1, "tracked")["items"].as_array().is_some_and(|i| i.len() == 2)), "loop's keyed marker");
    // Every kind of event the page's source listens for is one the test drives (`DRIVEN`).
    assert_eq!(listened_kinds(), DRIVEN.iter().map(|(k, _)| k.to_string()).collect::<std::collections::BTreeSet<_>>(), "the kinds of event the page listens for");
    const PAGE: &str = "default-src 'none'; script-src 'self'; style-src 'self'; style-src-attr 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; font-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";
    const DRAWING: &str = "default-src 'none'; style-src-attr 'unsafe-inline'; img-src data:; sandbox; frame-ancestors 'none'";
    for p in ["/", "/s/loop", "/s/loop/", "/s/hall/"] {
        let (status, h) = headers_of(addr, p);
        assert_eq!((status, h.get("content-security-policy").map(String::as_str), h.get("x-content-type-options").map(String::as_str)), (200, Some(PAGE), Some("nosniff")), "{p}");
    }
    let (status, h) = headers_of(addr, "/s/loop/layout.svg");
    assert_eq!((status, h.get("content-security-policy").map(String::as_str), h.get("x-content-type-options").map(String::as_str), h.get("content-type").map(String::as_str)), (200, Some(DRAWING), Some("nosniff"), Some("image/svg+xml")), "the drawing's own route");
    for p in ["/assets/app.js", "/assets/app.css", "/api/sessions", "/s/loop/binding", "/s/loop/objects.json", "/s/loop/dashboard/0", "/s/loop/portal/api/tables", "/nothing/here"] {
        let (_, h) = headers_of(addr, p);
        assert_eq!(h.get("x-content-type-options").map(String::as_str), Some("nosniff"), "{p}");
        assert!(!h.contains_key("content-security-policy"), "{p}: a policy on an answer no browser renders as the page");
    }

    drop(TcpStream::connect(("127.0.0.1", other.port)).unwrap());
    assert!(wait(Duration::from_secs(5), || other.count() == 1), "the listener counts");
    let other_js = serde_json::to_string(&other.address()).unwrap();

    // Every screen of the page as built, refusing nothing: the sessions' list, then each view the
    // page's own tabs list, drawn, and an object selected.
    // Both switches armed by holds of the test's own, so every write the page offers is pressed and
    // answered below.
    let insts = [Inst::of(&host, "loop"), Inst::of(&host, "hall")];
    let _holds: Vec<Armed> = insts.iter().map(|i| i.arm()).collect();
    let mut list = watched_from_first_load(&format!("http://{addr}/"));
    list.wait_for("document.querySelectorAll('.session-card').length === 2 || null", Duration::from_secs(20));
    std::thread::sleep(Duration::from_millis(500));
    refused_nothing(&mut list, "the sessions' list");
    // What leaves a page, driven apart: a session's card from the list, then the session picker to
    // the other session, each document refusing nothing (the browser's log keeps a left one's).
    list.eval("document.querySelector('a.session-card').click(); true");
    list.wait_for("location.pathname.startsWith('/s/') && document.querySelectorAll('.tabs [data-view]').length > 0 ? true : null", Duration::from_secs(20));
    let first = list.eval("location.pathname");
    list.eval("(() => { const p = document.querySelector('select.plant'); p.value = [...p.options].find((o) => !o.selected).value; p.dispatchEvent(new Event('change')); return true; })()");
    list.wait_for(&format!("location.pathname !== {first} && document.querySelectorAll('.tabs [data-view]').length > 0 ? true : null"), Duration::from_secs(20));
    std::thread::sleep(Duration::from_millis(800));
    refused_nothing(&mut list, "a session's card, then the picker to the other session");
    drop(list);
    let mut page = watched_from_first_load(&format!("http://{addr}/s/loop/"));
    page.wait_for(r#"document.getElementById("pic") && document.getElementById("outlet-1")?.classList.contains("sv-obj") ? true : null"#, Duration::from_secs(20));
    let clones = every_view_refuses_nothing(&mut page, "loop");
    if clones == 0 {
        page.eval("location.hash = 'layout'; true");
        std::thread::sleep(Duration::from_millis(1500));
        let seen = page.eval(r#"[...document.querySelectorAll("svg.plant [data-key]")].map((c) => { c.scrollIntoView({ block: "center", inline: "center" }); const b = c.getBoundingClientRect(); const hit = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2); return [c.dataset.key, c.tagName, b.left, b.top, b.width, b.height, hit ? hit.outerHTML.slice(0, 120) : null, window.__targets.indexOf(c), window.__listening.filter(([k, t]) => t === c).map(([k]) => k)]; })"#);
        panic!("a keyed marker's clone driven by the pointer: none; its clones: {seen}");
    }
    // The page as the plant moves under it, the feed's every event arriving while it is watched (a
    // snapshot on load; `objects`, an object's state changed, the strip's alarm line and the
    // attention list drawn; `session`, the switch armed above; `connection`, the feed's loss and
    // return as the page's own feed reports them, its `error` and `open` dispatched on it), refusing
    // nothing.
    page.eval("location.hash = 'layout'; true");
    a.server("plc").unwrap().set("fill1", 90.0);
    page.wait_for("[...document.querySelectorAll('.strip .strip-items span')].some((s) => !s.classList.contains('muted')) ? true : null", Duration::from_secs(20));
    std::thread::sleep(Duration::from_millis(800));
    refused_nothing(&mut page, "loop: an object's state changed while open");
    assert!(page.eval("window.__feeds.length").as_u64().unwrap() >= 1, "the page's feed kept");
    page.eval("window.__feeds.forEach((f) => f.dispatchEvent(new Event('error'))); true");
    page.wait_for("document.querySelector('.live.off') ? true : null", Duration::from_secs(20));
    std::thread::sleep(Duration::from_millis(500));
    page.eval("window.__feeds.forEach((f) => f.dispatchEvent(new Event('open'))); true");
    page.wait_for("document.querySelector('.live.on') ? true : null", Duration::from_secs(20));
    std::thread::sleep(Duration::from_millis(800));
    refused_nothing(&mut page, "loop: the feed lost and back");
    a.server("plc").unwrap().set("fill1", 35.0);
    // And every other session the host lists, its own page and every view (hall has no layout, its
    // layout view the page's words for that).
    let (_, sessions) = get(addr, "/api/sessions");
    for s in sessions["sessions"].as_array().unwrap().iter().filter(|s| s["name"] != "loop") {
        let name = s["name"].as_str().unwrap();
        let mut other_page = watched_from_first_load(&format!("http://{addr}/s/{name}/"));
        other_page.wait_for("document.querySelectorAll('.tabs [data-view]').length > 0 || null", Duration::from_secs(20));
        every_view_refuses_nothing(&mut other_page, name);
    }
    page.eval("location.hash = 'layout'; true");
    page.wait_for(r#"document.getElementById("outlet-1")?.classList.contains("sv-obj") ? true : null"#, Duration::from_secs(20));
    page.eval(r#"document.getElementById("outlet-1").dispatchEvent(new MouseEvent("click", { bubbles: true })); true"#);
    page.wait_for("document.querySelector('.side .spark-wrap')?.children.length ? true : null", Duration::from_secs(20));
    std::thread::sleep(Duration::from_millis(800));
    refused_nothing(&mut page, "an object selected, its sparkline drawn");
    // Every object of every session selected in turn (by its element where the layout draws it, else
    // by its row in the attention list), its side panel built (the writes it offers, their gate and
    // their answers' place among them), refusing nothing.
    let (mut selected, mut offering) = (BTreeMap::new(), 0);
    for name in ["loop", "hall"] {
        let (_, view) = get(addr, &format!("/s/{name}/binding"));
        let mut side = watched_from_first_load(&format!("http://{addr}/s/{name}/"));
        side.wait_for("document.querySelector('.side .attention') && document.querySelectorAll('.tabs [data-view]').length > 0 ? true : null", Duration::from_secs(20));
        if name == "loop" {
            side.wait_for(r#"document.getElementById("outlet-1")?.classList.contains("sv-obj") ? true : null"#, Duration::from_secs(20));
        }
        std::thread::sleep(Duration::from_millis(1500));
        for o in view["objects"].as_array().unwrap() {
            let id = serde_json::to_string(o["id"].as_str().unwrap()).unwrap();
            let how = side.eval(&format!("(() => {{ const el = document.getElementById({id}); if (el && el.classList.contains('sv-obj')) {{ el.dispatchEvent(new MouseEvent('click', {{ bubbles: true }})); return 'its element'; }} const li = [...document.querySelectorAll('.side ul.attention li')].find((l) => l.dataset.id === {id}); if (li) {{ li.click(); return 'its row'; }} return null; }})()"));
            let Some(how) = how.as_str().map(String::from) else { continue };
            side.wait_for(&format!("document.querySelector('.side .sel-title')?.dataset.id === {id} || null"), Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(700));
            refused_nothing(&mut side, &format!("{name}: {id} selected by {how}"));
            let actions = o["actions"].as_array().unwrap().len();
            if actions > 0 {
                // Every write it offers pressed (the switch armed, each confirmed) and its answer said
                // under it, refusing nothing.
                side.wait_for(&format!("document.querySelectorAll('.side .actions button:not([disabled])').length === {actions} || null"), Duration::from_secs(10));
                side.eval("window.confirm = () => true; document.querySelectorAll('.side .actions button').forEach((b) => b.click()); true");
                side.wait_for(&format!("document.querySelectorAll('.side .write-note span').length === {actions} || null"), Duration::from_secs(20));
                std::thread::sleep(Duration::from_millis(700));
                refused_nothing(&mut side, &format!("{name}: {id}'s writes pressed and answered"));
                offering += 1;
            }
            *selected.entry(name).or_insert(0) += 1;
        }
        drop(side);
    }
    assert!(selected.get("loop").is_some_and(|n| *n >= 5) && selected.contains_key("hall") && offering >= 2, "objects selected: {selected:?}, offering writes: {offering}");

    // Every ask the page makes (read off its source, `page_asks`), refused by the browser on the
    // page it fails on (`FAILING`): the start of the sessions' list and of a session's page failing
    // (their words in the page's place), and with the session's page up, every view shown and driven
    // as above while its feed, its dashboards, a table's rows, a series' points (a selected object's
    // sparkline too), a write's post and the lists of tables and of series are each refused; every
    // screen refusing nothing, and each ask refused at least once by the browser's own report, so
    // each failure was reached.
    assert_eq!(page_asks(), FAILING.iter().map(|(a, _)| a.to_string()).collect::<std::collections::BTreeSet<_>>(), "the page's asks, each failed on a page below");
    for n in 0..=5 {
        let blocked: Vec<String> = FAILING.iter().filter(|(_, p)| *p == n).map(|(a, _)| if a.starts_with("/api/") { format!("*{a}") } else { format!("*/s/loop{a}") }).collect();
        let url = if n == 0 { format!("http://{addr}/") } else { format!("http://{addr}/s/loop/") };
        let mut failing = watched_failing(&url, &blocked);
        if n <= 2 {
            failing.wait_for("document.querySelector('p.error') ? true : null", Duration::from_secs(20));
        } else {
            failing.wait_for("document.querySelectorAll('.tabs [data-view]').length > 0 ? true : null", Duration::from_secs(20));
            if n == 3 {
                failing.wait_for("document.querySelector('.live.off') ? true : null", Duration::from_secs(20));
            }
            every_view_refuses_nothing(&mut failing, &format!("loop, {blocked:?} refused"));
            if n == 4 {
                failing.eval("location.hash = 'layout'; true");
                failing.wait_for(r#"document.getElementById("outlet-3")?.classList.contains("sv-obj") ? true : null"#, Duration::from_secs(20));
                failing.eval(r#"document.getElementById("outlet-3").dispatchEvent(new MouseEvent("click", { bubbles: true })); true"#);
                failing.wait_for("document.querySelector('.side .sel-title')?.dataset.id === 'outlet-3' && document.querySelector('.side .spark-wrap')?.children.length ? true : null", Duration::from_secs(20));
                failing.wait_for("document.querySelector('.side .actions button:not([disabled])') ? true : null", Duration::from_secs(10));
                failing.eval("window.confirm = () => true; document.querySelectorAll('.side .actions button').forEach((b) => b.click()); true");
                failing.wait_for("[...document.querySelectorAll('.side .write-note span')].some((s) => s.textContent.includes('no answer')) ? true : null", Duration::from_secs(20));
            }
        }
        std::thread::sleep(Duration::from_millis(800));
        refused_nothing(&mut failing, &format!("{blocked:?} refused"));
        let refused = blocked_by_browser(&mut failing);
        for b in &blocked {
            assert!(refused.iter().any(|u| glob(b, u)), "{b}: never asked, so never failed: {refused:?}");
        }
        drop(failing);
    }

    // Each kind alone in a blank document with no policy: live (it asks the other host, or runs).
    let mut blank = Browser::open("about:blank");
    let kinds: Vec<(String, String, String)> = blank.eval(PAGE_KINDS).as_array().unwrap().iter().map(|k| (k[0].as_str().unwrap().to_string(), k[1].as_str().unwrap().to_string(), k[2].as_str().unwrap().to_string())).collect();
    // Every kind live but the references to another document a browser may never fetch; those the
    // browser asks nothing for even with no policy are named (and held below to asking nothing).
    let may_be_silent = ["a style's cursor", "a paint from another document", "a filter from another document", "a mask from another document", "a clip path from another document", "a marker from another document", "a use of another document", "a manifest"];
    let mut live = std::collections::BTreeSet::new();
    let mut silent = Vec::new();
    for (kind, _, address) in &kinds {
        let (from, ran) = (other.count(), blank.eval("window.__ran.length").as_u64().unwrap());
        blank.eval(&format!("window.__probes[{}]({other_js})", serde_json::to_string(kind).unwrap()));
        // Waited for its own attempt (its address asked of the other host, or its script run), not
        // for a stretch of time: thirty seconds for a kind that must try, three for one a browser
        // may never fetch (a machine under load fetches a video's data late).
        let patience = Duration::from_secs(if may_be_silent.contains(&kind.as_str()) { 3 } else { 30 });
        let tried = wait(patience, || {
            let asked = other.requests_since(from);
            let ran_now = blank.eval("window.__ran.length").as_u64().unwrap() > ran;
            (address != "inline" && asked.iter().any(|l| l.contains(address.as_str()))) || (address == "inline" && (ran_now || !asked.is_empty()))
        });
        if tried {
            live.insert(kind.clone());
        } else {
            silent.push(kind.clone());
        }
    }
    drop(blank);
    assert!(silent.iter().all(|k| may_be_silent.contains(&k.as_str())), "a probe that tried nothing with no policy: {silent:?}");
    eprintln!("kinds the browser asks nothing for even with no policy: {silent:?}");

    // Then each kind alone in the mounted page: asking nothing, running nothing, refused by its own
    // address under its directive where it is live.
    page.call("Runtime.evaluate", json!({ "expression": PAGE_KINDS, "returnByValue": true }));
    for (kind, directive, address) in &kinds {
        let (from, refused_before) = (other.count(), page.eval("window.__refused.length").as_u64().unwrap() as usize);
        page.eval(&format!("window.__probes[{}]({other_js})", serde_json::to_string(kind).unwrap()));
        // A kind live with no policy waited for until its own refusal is reported (thirty seconds at
        // most); one that tries nothing even then given a moment to try.
        let own_refused = |page: &mut Browser| {
            page.eval("window.__refused").as_array().unwrap()[refused_before..].iter().any(|r| {
                let (d, u) = (r[0].as_str().unwrap(), r[1].as_str().unwrap());
                d == directive && (if address == "inline" { u == "inline" } else { u.ends_with(address.as_str()) || u == other.address() })
            })
        };
        if live.contains(kind) {
            wait(Duration::from_secs(30), || own_refused(&mut page));
        }
        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(other.requests_since(from), Vec::<String>::new(), "{kind}: asked of the other host");
        assert_eq!(page.eval("window.__ran"), json!([]), "{kind}: ran");
        let refused: Vec<(String, String)> = page.eval("window.__refused").as_array().unwrap()[refused_before..].iter().map(|r| (r[0].as_str().unwrap().to_string(), r[1].as_str().unwrap().to_string())).collect();
        if live.contains(kind) {
            // Its own address, or the other host's origin alone where the browser strips a path from
            // what it reports (a frame's navigation): the kind ran alone, so what it refused is its own.
            let own = refused.iter().any(|(d, u)| d == directive && (if address == "inline" { u == "inline" } else { u.ends_with(address.as_str()) || *u == other.address() }));
            assert!(own, "{kind}: refused by its own address ({address}) under {directive}: {refused:?}");
        }
    }

    // The drawing opened alone, at its own route: an origin of no one's (the sandbox). Each of its
    // kinds live in the same drawing served with no policy from this machine (it asks the other host
    // or runs), and in the drawing alone asking nothing and running nothing.
    // Inkscape's script in the drawing ran nowhere in the page, on any of its screens (the page drops
    // every script before it draws); served with no policy, it runs (the probe live).
    assert!(!polyfill_ran(0), "Inkscape's script beside the mesh ran in the page");
    let plain_from = other.count();
    let plain = Plain::serve(std::fs::read_to_string(&svg_path).unwrap());
    let mut bare = Browser::open("about:blank");
    bare.call("Page.enable", json!({}));
    bare.navigate_loaded(&format!("http://127.0.0.1:{}/layout.svg", plain.port), Duration::from_secs(20));
    bare.wait_for("document.documentElement && document.documentElement.tagName === 'svg' ? true : null", Duration::from_secs(20));
    assert!(wait(Duration::from_secs(10), || polyfill_ran(plain_from)), "Inkscape's script live in the drawing served with no policy");
    let drawing_kinds: Vec<(String, String)> = bare.eval(DRAWING_KINDS).as_array().unwrap().iter().map(|k| (k[0].as_str().unwrap().to_string(), k[1].as_str().unwrap().to_string())).collect();
    let mut drawing_live = std::collections::BTreeSet::new();
    let mut drawing_silent = Vec::new();
    for (kind, address) in &drawing_kinds {
        let (from, ran) = (other.count(), bare.eval("window.__ran.length").as_u64().unwrap());
        bare.eval(&format!("window.__probes[{}]({other_js})", serde_json::to_string(kind).unwrap()));
        // Waited for its own attempt, as above: thirty seconds for a kind that must try, three for a
        // reference to another document a browser may never fetch.
        let patience = Duration::from_secs(if kind.contains("another document") { 3 } else { 30 });
        let tried = wait(patience, || {
            let asked = other.requests_since(from);
            let ran_now = bare.eval("window.__ran.length").as_u64().unwrap() > ran;
            (address != "inline" && asked.iter().any(|l| l.contains(address.as_str()))) || (address == "inline" && ran_now)
        });
        if tried {
            drawing_live.insert(kind.clone());
        } else {
            drawing_silent.push(kind.clone());
        }
    }
    drop(bare);
    drop(plain);
    assert!(drawing_silent.iter().all(|k| k.contains("another document")), "a probe that tried nothing in a drawing with no policy: {drawing_silent:?}");
    eprintln!("kinds a drawing with no policy asks nothing for: {drawing_silent:?}");
    // (Waited for through the protocol's page events, never by evaluating into it while it commits:
    // a sandboxed document can then offer no context, CI's red on 114bcc8.)
    let drawing = format!("http://{addr}/s/loop/layout.svg");
    let alone_from = other.count();
    let mut alone = Browser::open("about:blank");
    alone.call("Page.enable", json!({}));
    alone.navigate_loaded(&drawing, Duration::from_secs(20));
    alone.wait_for("document.documentElement && document.documentElement.tagName === 'svg' && document.getElementById('outlet-1') ? true : null", Duration::from_secs(20));
    assert_eq!(alone.eval("window.origin"), json!("null"), "the drawing alone, in a sandbox of no origin");
    alone.eval(DRAWING_KINDS);
    for (kind, _) in &drawing_kinds {
        let from = other.count();
        alone.eval(&format!("window.__probes[{}]({other_js})", serde_json::to_string(kind).unwrap()));
        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(other.requests_since(from), Vec::<String>::new(), "{kind}: asked of the other host from the drawing alone");
        assert_eq!(alone.eval("window.__ran"), json!([]), "{kind}: ran in the drawing alone");
    }
    assert!(drawing_live.len() >= 6, "the drawing's kinds live with no policy: {drawing_live:?}");
    // Opened alone ten times more, from a blank page each time: the first evaluate after its load
    // runs in the sandboxed drawing every time.
    for i in 0..10 {
        alone.navigate_loaded("about:blank", Duration::from_secs(20));
        alone.navigate_loaded(&drawing, Duration::from_secs(20));
        assert_eq!(alone.eval("window.origin"), json!("null"), "open {i}");
    }
    std::thread::sleep(Duration::from_millis(500));
    assert!(!polyfill_ran(alone_from), "Inkscape's script ran in the drawing alone");
    drop(alone);

    // Framed by another site (the architect's ruling of 2026-11-15, both policies' `frame-ancestors`):
    // a page of another origin framing the page and the drawing's route sees each refused, by the
    // browser's own report of the directive (one per frame, naming the host's origin, as the browser
    // reports a frame), and no document of either in its frames; a file of the host's that carries
    // no policy, framed beside them, shown (the control).
    let page_url = format!("http://{addr}/s/loop/");
    let control = format!("http://{addr}/assets/app.css");
    let framer = Plain::serve_as(format!("<!doctype html><title>framer</title><iframe src=\"{page_url}\"></iframe><iframe src=\"{drawing}\"></iframe><iframe src=\"{control}\"></iframe>"), "text/html; charset=utf-8");
    let mut outer = Browser::open("about:blank");
    outer.call("Page.enable", json!({}));
    outer.call("Log.enable", json!({}));
    outer.navigate_loaded(&format!("http://127.0.0.1:{}/", framer.port), Duration::from_secs(20));
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        let tree = outer.call("Page.getFrameTree", json!({}));
        let kids: Vec<String> = tree["frameTree"]["childFrames"].as_array().map(|c| c.iter().map(|f| f["frame"]["url"].as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
        let said: Vec<String> = outer.events_of("Log.entryAdded").iter().map(|e| e["params"]["entry"]["text"].as_str().unwrap_or("").to_string()).collect();
        let refused = said.iter().filter(|t| t.contains("frame-ancestors 'none'") && t.contains(&format!("'http://{addr}/'"))).count();
        if kids.contains(&control) && refused >= 2 {
            std::thread::sleep(Duration::from_millis(300));
            let said = outer.events_of("Log.entryAdded").iter().filter(|e| e["params"]["entry"]["text"].as_str().is_some_and(|t| t.contains("frame-ancestors"))).count();
            assert_eq!(said, 2, "a refusal for each of the two framed documents with the directive, none for the control");
            assert!(!kids.contains(&page_url) && !kids.contains(&drawing), "a refused frame holding its document: {kids:?}");
            break;
        }
        assert!(std::time::Instant::now() < deadline, "the page and the drawing never refused in another site's frames, or the control never shown: {kids:?} {said:?}");
        std::thread::sleep(Duration::from_millis(150));
    }
    drop(outer);
    drop(framer);
    drop(page);
    drop(other);
    host.stop();
}

/// Every answer the host gives is marked `nosniff`, whatever its status: the middleware itself over
/// every status an answer can carry (100 to 999), and end to end every status the handlers write
/// (read off the host's and portal's sources: each `StatusCode::…` and the codes of a write's
/// refusals), each reached by a request of this file (here a body over portal's limit, a read and a
/// write with the plant gone) or named as reached by the middleware's check alone.
#[test]
fn every_answer_is_marked_nosniff_whatever_its_status() {
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    for code in 100..=999u16 {
        let mut r = axum::response::Response::new(axum::body::Body::empty());
        *r.status_mut() = axum::http::StatusCode::from_u16(code).unwrap();
        let r = rt.block_on(veredas_supervisao::host::nosniff(r));
        assert_eq!(r.headers().get("x-content-type-options").and_then(|v| v.to_str().ok()), Some("nosniff"), "{code}");
    }
    // The statuses the handlers write, by name and by a write's refusal's code.
    // (Portal's whole file is read, its instance's own routes among them, which the host never
    // passes: its token guard's refusal, 401, and the SQL route's query stopped at its time, 504.)
    const NAMED: [(&str, u16); 10] = [("BAD_REQUEST", 400), ("UNAUTHORIZED", 401), ("FORBIDDEN", 403), ("NOT_FOUND", 404), ("METHOD_NOT_ALLOWED", 405), ("PAYLOAD_TOO_LARGE", 413), ("INTERNAL_SERVER_ERROR", 500), ("BAD_GATEWAY", 502), ("SERVICE_UNAVAILABLE", 503), ("GATEWAY_TIMEOUT", 504)];
    let mut written = std::collections::BTreeSet::new();
    for file in ["src/host.rs", "../veredas-portal/src/serve.rs"] {
        let text = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file)).unwrap().replace("\r\n", "\n");
        for (at, _) in text.match_indices("StatusCode::") {
            let name: String = text[at + 12..].chars().take_while(|c| c.is_ascii_uppercase() || *c == '_').collect();
            if !name.is_empty() {
                written.insert(NAMED.iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("{file}: a status this test does not know: {name}")).1);
            }
        }
        if let Some(f) = text.find("fn refused_code") {
            let body = &text[f..f + text[f..].find("\n}\n").unwrap()];
            for (at, _) in body.match_indices("=> ") {
                written.insert(body[at + 3..at + 6].parse::<u16>().unwrap());
            }
        }
    }
    // Reached by a request of this file (200, 400, 403, 404 and 405 by `answered` above; 413, 502
    // and 503 below, passed through from the instance, and the host's own 413 and 502, the 502 by
    // `an_instance_that_does_not_answer_...`), or by the middleware's check alone: a store
    // or a computation failing (500), a write the plant may have seen (504), and the instance's
    // token refused (401), which the host never answers (its client carries the token).
    const REACHED: [u16; 8] = [200, 400, 403, 404, 405, 413, 502, 503];
    const BY_THE_CHECK_ALONE: [u16; 3] = [401, 500, 504];
    assert!(written.contains(&504) && written.contains(&413), "{written:?}");
    for code in &written {
        assert!(REACHED.contains(code) != BY_THE_CHECK_ALONE.contains(code), "{code}: reached here or named as the check's alone, and not both");
    }
    let dir = tempfile::tempdir().unwrap();
    let bench = plant(&dir.path().join("bench"));
    let tag = format!("ns={};s=release3", bench.server("plc").unwrap().namespace);
    let path = write_example(dir.path(), &live_example(&bench, false));
    let host = Host::start(joined(&path)).unwrap();
    let addr = host.addr();
    let marked = |(status, head, body): (u16, String, String), want: u16, what: &str| {
        assert!(status == want && head.contains("x-content-type-options: nosniff"), "{what}: {status} {head} {body}");
        body
    };
    // A write's body of `len` bytes exactly, its value padded.
    let body_of = |len: usize| {
        let (head, tail) = (format!("{{\"source\":\"plc\",\"tag\":{},\"value\":\"", serde_json::to_string(&tag).unwrap()), "\"}");
        format!("{head}{}{tail}", "9".repeat(len - head.len() - tail.len()))
    };
    let error = |body: String| serde_json::from_str::<Value>(&body).unwrap_or_else(|e| panic!("{e}: {body}"));
    let write_at = "/s/loop/portal/api/opc/write";
    // Bodies over portal's limit (64 KiB) up to the host's (`PASS_BODY`, four times it) reach the
    // instance and its own answer comes back: the switch off, its refusal (the switch before the
    // body, the largest body the host passes among them); armed, its 413 in its own words.
    assert_eq!(veredas_supervisao::host::PASS_BODY, 256 * 1024);
    let turned_off = json!({ "error": "writes are turned off for this project" });
    for len in [64 * 1024 + 1, veredas_supervisao::host::PASS_BODY] {
        assert_eq!(error(marked(http(addr, "POST", write_at, Some(&body_of(len))), 403, "a large body, the switch off")), turned_off, "{len}");
    }
    let _hold = Inst::of(&host, "loop").arm();
    let over_portal = json!({ "error": "the body is not a tag write (source, tag, value as text): over 65536 bytes" });
    for len in [64 * 1024 + 1, 70 * 1024, veredas_supervisao::host::PASS_BODY] {
        assert_eq!(error(marked(http(addr, "POST", write_at, Some(&body_of(len))), 413, "a body over portal's limit")), over_portal, "{len}");
    }
    // One byte over the host's: the host's own 413 in portal's error form, naming the session, armed
    // or not; never the framework's text.
    let over_host = json!({ "error": "session `loop`: a body over 262144 bytes is not passed to its instance" });
    // (A megabyte at most: the host closes on the rest, which the socket's buffers must hold for the
    // test's own write to end.)
    for len in [veredas_supervisao::host::PASS_BODY + 1, 1 << 20] {
        let (status, head, body) = http(addr, "POST", write_at, Some(&body_of(len)));
        assert!(head.contains("content-type: application/json"), "{head}");
        assert_eq!(error(marked((status, head, body), 413, "a body over the host's limit")), over_host, "{len}");
    }
    // The plant read, then gone: a read failing, a write never sent.
    let read = format!("/s/loop/portal/api/opc/read?source=plc&tag={}", enc(&tag));
    assert!(wait(Duration::from_secs(20), || http(addr, "GET", &read, None).0 == 200), "the plant read");
    drop(bench);
    assert!(wait(Duration::from_secs(20), || http(addr, "GET", &read, None).0 == 502), "{:?}", http(addr, "GET", &read, None));
    marked(http(addr, "GET", &read, None), 502, "a read with the plant gone");
    let write = json!({ "source": "plc", "tag": tag, "value": "1" }).to_string();
    marked(http(addr, "POST", "/s/loop/portal/api/opc/write", Some(&write)), 503, "a write with the plant gone");
    host.stop();
}

/// An instance stopped (SIGSTOP), its process alive and answering nothing: hall's. Through the
/// host, a passed route of hall's waits the host's whole wait (`PASS_WAIT`, 30 s) and is then the
/// host's own 502 naming hall, while loop's answers at once; the stop asks both instances their
/// state at once, each within two seconds, and returns past hall's silence, saying loop's failed
/// source all the same; hall's instance, let go on again, stops after its grace.
#[cfg(unix)]
#[test]
fn an_instance_that_does_not_answer_is_a_502_naming_its_session_and_the_stop_does_not_wait_on_it() {
    let dir = tempfile::tempdir().unwrap();
    let a = plant(&dir.path().join("bench-a"));
    let b = plant(&dir.path().join("bench-b"));
    let path = two_plants(dir.path(), &a, &b);
    // Loop's log source fails (a family whose lines carry no stamp and whose names no date: the
    // backfill finds no start point), so the stop has a reason to say for loop.
    let project = dir.path().join("loop/project.toml");
    let mut text = std::fs::read_to_string(&project).unwrap();
    for (from, to) in [("store = \"ram\"\n", "store = \"ram\"\nstart = \"midnight\"\n"), ("file = \"sorts.log\"", "dir = \"logs\"\npattern = \"sorts-(?P<idx>\\\\d+)\\\\.log\"")] {
        assert!(text.contains(from), "{from}");
        text = text.replace(from, to);
    }
    std::fs::write(&project, text).unwrap();
    std::fs::create_dir_all(dir.path().join("loop/logs")).unwrap();
    std::fs::write(dir.path().join("loop/logs/sorts-1.log"), "no stamp here SORT outlet=1 travel=1.0 rate=2.0\n").unwrap();
    let host = Host::start(joined(&path)).unwrap();
    let addr = host.addr();
    assert!(wait(Duration::from_secs(20), || get(addr, "/s/loop/portal/api/session").1["health"]["sorter"]["state"] == json!("failed")), "loop's source did not fail");
    assert_eq!(get(addr, "/s/hall/portal/api/session").0, 200);
    let hall = Inst::of(&host, "hall");
    let pid = hall.wait(hall.client.instance()).unwrap().pid;
    // Let go on again however the test ends, so no instance outlives it stopped.
    struct Stopped(u32);
    impl Drop for Stopped {
        fn drop(&mut self) {
            let _ = std::process::Command::new("kill").args(["-CONT", &self.0.to_string()]).status();
        }
    }
    assert!(std::process::Command::new("kill").args(["-STOP", &pid.to_string()]).status().unwrap().success());
    let stopped = Stopped(pid);

    // Hall's route: the host's whole wait, then its own 502 naming hall, in portal's error form.
    assert_eq!(veredas_supervisao::host::PASS_WAIT, Duration::from_secs(30));
    let asked = std::time::Instant::now();
    let (status, head, body) = http(addr, "GET", "/s/hall/portal/api/session", None);
    let took = asked.elapsed();
    let error: Value = serde_json::from_str(&body).unwrap_or_else(|e| panic!("{e}: {head} {body}"));
    let said = error["error"].as_str().unwrap_or_default();
    assert!(status == 502 && head.contains("content-type: application/json") && head.contains("x-content-type-options: nosniff"), "{status} {head} {body}");
    assert!(said.starts_with("session `hall`: its instance did not answer"), "{body}");
    assert!(took >= Duration::from_secs(30) && took < Duration::from_secs(40), "the host waited {took:?} on hall's instance");
    // Loop's, meanwhile, at once.
    let asked = std::time::Instant::now();
    assert_eq!(get(addr, "/s/loop/portal/api/session").0, 200);
    assert!(asked.elapsed() < Duration::from_secs(2), "loop's route waited on hall's instance: {:?}", asked.elapsed());

    // The stop: both asked at once, each within two seconds, so it returns past hall's silence, with
    // loop's failed source said and nothing of hall's.
    let stopping = std::time::Instant::now();
    let said = host.stop();
    let took = stopping.elapsed();
    assert!(took < Duration::from_secs(3), "the stop waited {took:?} on hall's instance");
    assert_eq!(said.iter().map(|(s, f)| (s.as_str(), f.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>())).collect::<Vec<_>>(), [("loop", vec!["sorter"]), ("hall", vec![])]);
    assert!(said[0].1[0].1.starts_with("backfill: cannot locate the start point"), "{said:?}");
    // Hall's instance, let go on, finds its member gone and stops after its grace.
    drop(stopped);
    assert!(wait(Duration::from_secs(30), || hall.wait(hall.client.instance()).is_err()), "hall's instance, let go on, never stopped");
}

/// A file of one session, the common deployment: `/` hands the browser over to the session's page
/// (`location.replace`), and neither document refuses anything, by the page's own report and by the
/// browser's log, which keeps what the document handed over from refused.
#[test]
fn one_session_at_the_root_hands_over_to_its_page_refusing_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let bench = plant(&dir.path().join("bench"));
    let path = write_example(dir.path(), &live_example(&bench, false));
    let host = Host::start(joined(&path)).unwrap();
    let addr = host.addr();
    let (_, sessions) = get(addr, "/api/sessions");
    assert_eq!(sessions["sessions"].as_array().unwrap().len(), 1, "{sessions}");
    // Watched from the first load of `/`, which may hand over before its own load event: waited for
    // by the frame's address reaching the session's page, never by `/`'s load.
    let mut page = Browser::open("about:blank");
    page.call("Page.enable", json!({}));
    page.call("Log.enable", json!({}));
    page.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": WATCH }));
    page.call("Page.navigate", json!({ "url": format!("http://{addr}/") }));
    let to = format!("http://{addr}/s/loop/");
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        let tree = page.call("Page.getFrameTree", json!({}));
        if tree["frameTree"]["frame"]["url"].as_str() == Some(to.as_str()) {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "`/` never handed over to {to}: {tree}");
        std::thread::sleep(Duration::from_millis(50));
    }
    page.wait_for("document.querySelectorAll('.tabs [data-view]').length > 0 ? true : null", Duration::from_secs(20));
    std::thread::sleep(Duration::from_millis(1000));
    refused_nothing(&mut page, "one session: `/` handed over to its page");
    drop(page);
    host.stop();
}

/// Every kind of store a project file names, and a record, is the one its session runs with under
/// the host: four sessions side by side, each its own project (in memory; kept as a window of a
/// minute with a record of each run's own; a file of each run's own in a folder; a file pinned),
/// each read back from its own portal surface (the window's span, the record's file and limit, or
/// none) and from the drive (the per-session file named from its project's name and the start in
/// its folder, the pinned file, the record holding rows once stopped, nothing written for the
/// others). Portal's kinds of store matched in full, so a kind added stops this compiling until it
/// is driven. And a file whose two sessions would open one database file is refused by the
/// executable's check as by the run (C-048's reader), nothing started.
#[test]
fn every_kind_of_store_a_project_keeps_is_the_one_its_session_runs_with() {
    use veredas_portal::project::Store;
    let kind = |s: &Store| match s {
        Store::Ram => "ram",
        Store::Window { .. } => "window",
        Store::PerSession { .. } => "dir",
        Store::Disk { .. } => "disk",
    };
    let dir = tempfile::tempdir().unwrap();
    let bench = plant(&dir.path().join("bench"));
    let ex = live_example(&bench, false);
    let path = write_example(dir.path(), &ex);
    assert!(ex.project.contains("\nstore = \"ram\"\n") && ex.project.contains("\nname = \"the loop\"\n"));
    let sessions = [
        ("ram", "store = \"ram\""),
        ("window", "store = { window_s = 60 }\nrecord = { dir = \"records\", max_mb = 2, every_s = 1 }"),
        ("dir", "store = { dir = \"stores\" }"),
        ("disk", "store = { disk = \"one.duckdb\" }"),
    ];
    let mut host_file = ex.host.split("[[session]]").next().unwrap().to_string();
    for (name, store) in sessions {
        let d = dir.path().join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("project.toml"), ex.project.replace("\nstore = \"ram\"\n", &format!("\n{store}\n")).replace("\nname = \"the loop\"\n", &format!("\nname = \"the {name}\"\n"))).unwrap();
        for f in ["binding.toml", "layout.svg"] {
            std::fs::copy(dir.path().join("loop").join(f), d.join(f)).unwrap();
        }
        std::fs::write(d.join("sorts.log"), "").unwrap();
        host_file.push_str(&format!("[[session]]\nname = \"{name}\"\nproject = \"{name}/project.toml\"\nbinding = \"{name}/binding.toml\"\n\n"));
    }
    std::fs::write(&path, &host_file).unwrap();
    let cfg = joined(&path);
    let instances = cfg.portal.instances.clone().unwrap();
    let kinds: Vec<&str> = cfg.sessions.iter().map(|s| kind(&s.project.store)).collect();
    assert_eq!(kinds, ["ram", "window", "dir", "disk"], "every kind of store a project names");
    let host = Host::start(cfg).unwrap();
    let addr = host.addr();
    let report = |name: &str| get(addr, &format!("/s/{name}/portal/api/session")).1;
    for (name, _) in sessions {
        let r = report(name);
        assert_eq!(r["session_name"], json!(format!("the {name}")), "{name}: {r}");
        assert_eq!(r["window_ms"], if name == "window" { json!(60_000) } else { Value::Null }, "{name}: its window");
        if name == "window" {
            let file = r["recording"]["file"].as_str().unwrap_or_else(|| panic!("{name}: no record: {r}"));
            let file = std::path::Path::new(file);
            assert!(file.parent() == Some(dir.path().join("window/records").as_path()) && file.file_name().unwrap().to_string_lossy().starts_with("the_window-") && file.to_string_lossy().ends_with(".record.duckdb"), "{name}: its record {file:?}");
            assert_eq!(r["recording"]["limit_bytes"], json!(2 * 1024 * 1024), "{name}: its record's limit");
        } else {
            assert_eq!(r["recording"], Value::Null, "{name}: no record");
        }
    }
    // Its database file (its write-ahead log beside it while it runs).
    let stores: Vec<_> = std::fs::read_dir(dir.path().join("dir/stores")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).filter(|f| f.ends_with(".duckdb")).collect();
    assert!(stores.len() == 1 && stores[0].starts_with("the_dir-"), "dir: its store of its run's own {stores:?}");
    assert!(dir.path().join("disk/one.duckdb").exists(), "disk: its pinned file");
    for name in ["ram", "window"] {
        let written: Vec<_> = std::fs::read_dir(dir.path().join(name)).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).filter(|f| f.contains(".duckdb")).collect();
        assert_eq!(written, Vec::<String>::new(), "{name}: no store on the drive");
    }
    assert!(wait(Duration::from_secs(20), || report("window")["recording"]["recorded_rows"].as_u64().is_some_and(|n| n > 0)), "window: rows recorded {}", report("window"));
    let record = std::path::PathBuf::from(report("window")["recording"]["file"].as_str().unwrap());
    host.stop();
    // Each instance, left, stops after its grace, its record on the drive.
    assert!(wait(Duration::from_secs(30), || sessions.iter().all(|(name, _)| !instance_answers(&instances, &dir.path().join(name).join("project.toml")))), "the instances, left, stopped");
    assert!(std::fs::metadata(&record).is_ok_and(|m| m.len() > 0), "window: its record on the drive once stopped");
    // Two sessions whose projects share a name and a store folder: the check refuses the file, as
    // the run would, and starts nothing.
    for name in ["ram", "dir"] {
        let p = dir.path().join(name).join("project.toml");
        let text = std::fs::read_to_string(&p).unwrap().replace("\nstore = \"ram\"\n", "\nstore = { dir = \"../shared\" }\n").replace("\nstore = { dir = \"stores\" }\n", "\nstore = { dir = \"../shared\" }\n").replace(&format!("\nname = \"the {name}\"\n"), "\nname = \"the twin\"\n");
        std::fs::write(&p, text).unwrap();
    }
    let out = supervisao(dir.path()).args([path.as_os_str(), "--check".as_ref()]).stdin(Stdio::null()).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(out.status.code() == Some(2) && said.contains("session `dir`: its store (a file of each run's own in ") && said.contains("is the database file session `ram` opens for its store"), "the check of two sessions on one file: {:?} {said}", out.status.code());
    assert!(!dir.path().join("shared").exists(), "the check started a session");
    // And reached through a link (Linux's links; the other drives' alike): a pinned file that is a
    // link to the other's, neither made yet; a store folder of each run's own not made yet, under a
    // link to the folder above the other's. Each refused at the check, nothing started.
    #[cfg(unix)]
    for (ways, made) in [
        ([("ram", "store = { disk = \"../pinned/a.duckdb\" }"), ("dir", "store = { disk = \"../pinned/b.duckdb\" }")], "pinned/a.duckdb"),
        ([("ram", "store = { dir = \"../real/runs\" }"), ("dir", "store = { dir = \"../alias/runs\" }")], "real/runs"),
        // Through a link to a folder not made yet (`dangle` to `unmade`): a pinned file and a store
        // folder of each run's own beneath it.
        ([("ram", "store = { disk = \"../unmade/a.duckdb\" }"), ("dir", "store = { disk = \"../dangle/a.duckdb\" }")], "unmade"),
        ([("ram", "store = { dir = \"../unmade/runs\" }"), ("dir", "store = { dir = \"../dangle/runs\" }")], "unmade"),
    ] {
        for (name, store) in ways {
            let p = dir.path().join(name).join("project.toml");
            let text = std::fs::read_to_string(&p).unwrap();
            let was = text.lines().find(|l| l.starts_with("store = ")).unwrap().to_string();
            std::fs::write(&p, text.replacen(&was, store, 1)).unwrap();
        }
        std::fs::create_dir_all(dir.path().join("pinned")).unwrap();
        std::fs::create_dir_all(dir.path().join("real")).unwrap();
        if !dir.path().join("pinned/b.duckdb").is_symlink() {
            std::os::unix::fs::symlink("a.duckdb", dir.path().join("pinned/b.duckdb")).unwrap();
            std::os::unix::fs::symlink(dir.path().join("real"), dir.path().join("alias")).unwrap();
            std::os::unix::fs::symlink("unmade", dir.path().join("dangle")).unwrap();
        }
        let out = supervisao(dir.path()).args([path.as_os_str(), "--check".as_ref()]).stdin(Stdio::null()).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr).to_string();
        assert!(out.status.code() == Some(2) && said.contains("session `dir`: its store (") && said.contains("is the database file session `ram` opens for its store"), "{made}: the check of two sessions on one file through a link: {:?} {said}", out.status.code());
        assert!(!dir.path().join(made).exists(), "{made}: the check started a session");
    }
}

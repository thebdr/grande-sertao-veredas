//! A request passed through to a peer as it came, its answer handed back as it came, a stream as a
//! stream (contract C-105): over a real shared instance, started from the executable, through
//! portal's own client.

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::plant::*;
use serde_json::{Value, json};
use veredas_portal::peer::{PeerClient, PeerError, PeerForward};
use veredas_portal::shared::{self, Joined, OpenOptions};

const EXE: &str = env!("CARGO_BIN_EXE_veredas-portal");

/// A project over a log beside it, its writes off.
fn project(dir: &Path) -> PathBuf {
    let text = "format = \"veredas-project\"\nversion = 1\nname = \"the passed hall\"\n\n\
                [[log]]\nid = \"log\"\nfile = \"plant.log\"\ntimestamp = { pattern = \"^(?P<ts>\\\\d{4}-\\\\d{2}-\\\\d{2} \\\\d{2}:\\\\d{2}:\\\\d{2})\", formats = [\"%Y-%m-%d %H:%M:%S\"] }\n\n\
                [[rule]]\nname = \"readings\"\npattern = \"temp=(?P<temp>[0-9.]+) item=(?P<item>\\\\w+) state=(?P<state>\\\\w+)\"\ntypes = { temp = \"float\" }\nkey = \"item\"\n";
    std::fs::write(dir.join("plant.log"), "").unwrap();
    let path = dir.join("project.toml");
    std::fs::write(&path, text).unwrap();
    path
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
}

fn join(rt: &tokio::runtime::Runtime, dir: &Path) -> Joined {
    let mut o = OpenOptions::new("supervisao");
    o.dir = Some(dir.join("instances"));
    rt.block_on(shared::open(&project(dir), Path::new(EXE), &o)).unwrap()
}

fn h(name: &str, value: &str) -> (String, String) {
    (name.to_string(), value.to_string())
}

fn header<'a>(f: &'a PeerForward, name: &str) -> Option<&'a str> {
    f.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
}

/// One request through, its whole answer: the status, the answer, its body.
fn through(rt: &tokio::runtime::Runtime, client: &PeerClient, method: &str, path: &str, headers: &[(String, String)], body: &[u8]) -> (u16, PeerForward, String) {
    rt.block_on(async {
        let mut f = client.forward(method, path, headers, body).await.unwrap();
        let body = f.whole().await.unwrap();
        (f.status, f, String::from_utf8(body).unwrap())
    })
}

fn json_of(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

#[test]
fn a_request_passes_through_as_it_came_and_its_answer_comes_back_as_it_came() {
    let dir = tempfile::tempdir().unwrap();
    let rt = rt();
    let joined = join(&rt, dir.path());
    let client = &joined.client;
    let accept = [h("Accept", "application/json")];

    // A read: its status, its content type, its body, no header of the connection's framing.
    let (status, f, body) = through(&rt, client, "GET", "/api/session", &accept, b"");
    assert_eq!(status, 200);
    assert!(header(&f, "content-type").is_some_and(|t| t.starts_with("application/json")), "{:?}", f.headers);
    assert!(header(&f, "transfer-encoding").is_none() && header(&f, "connection").is_none(), "{:?}", f.headers);
    assert_eq!(json_of(&body)["session_name"], json!("the passed hall"));
    // A query as it was encoded, read by the instance.
    write_lines(&dir.path().join("plant.log"), 0..10);
    assert!(wait(Duration::from_secs(15), || through(&rt, client, "GET", "/api/log/lines?source=log", &accept, b"").2.contains("\"next_seq\":10")));
    let (status, _, body) = through(&rt, client, "GET", "/api/log/lines?source=log&after=2&limit=2", &accept, b"");
    assert_eq!(status, 200);
    let seqs: Vec<Value> = json_of(&body)["lines"].as_array().unwrap().iter().map(|l| l["seq"].clone()).collect();
    assert_eq!(seqs, [json!(3), json!(4)]);
    // A write, its body and its type passed, refused by the instance's switch as the instance says.
    let write = json!({ "source": "plc", "tag": "x", "value": "1" }).to_string();
    let (status, f, body) = through(&rt, client, "POST", "/api/opc/write", &[h("Content-Type", "application/json")], write.as_bytes());
    assert_eq!((status, body.as_str()), (403, "{\"error\":\"writes are turned off for this project\"}"));
    assert!(header(&f, "content-type").is_some_and(|t| t.starts_with("application/json")));
    // A method that carries a body, sent with none: its length written, the instance's own refusal.
    let (status, _, body) = through(&rt, client, "POST", "/api/sql", &[h("Content-Type", "application/json")], b"");
    assert_eq!(status, 400, "{body}");
    assert!(body.contains("the body is not a query"), "{body}");
    // A path the instance does not have: its 404 as it came.
    assert_eq!(through(&rt, client, "GET", "/api/nowhere", &accept, b"").0, 404);
    // The headers the client writes itself are its own: a caller's token, host and length dropped.
    let (status, _, _) = through(&rt, client, "GET", "/api/session", &[h("Authorization", "Bearer wrong"), h("Host", "rebound.example:1"), h("Content-Length", "99")], b"");
    assert_eq!(status, 200);
    // Every other as given: a page's origin, which the instance refuses, its refusal handed back.
    let (status, _, body) = through(&rt, client, "GET", "/api/session", &[h("Origin", "http://example.com")], b"");
    assert_eq!((status, body.as_str()), (403, "{\"error\":\"a request a page makes is refused: the instance serves no page\"}"));
    // No token: the instance's 401 is an answer like any other, its scheme named.
    let stranger = PeerClient::new(client.peer_addr());
    let (status, f, _) = through(&rt, &stranger, "GET", "/api/session", &accept, b"");
    assert_eq!((status, header(&f, "www-authenticate")), (401, Some("Bearer")));

    // What would break the request line or its head is refused before anything is sent.
    for (method, path, headers) in [
        ("GE T", "/api/session", vec![]),
        ("", "/api/session", vec![]),
        ("GET", "api/session", vec![]),
        ("GET", "/api/ses sion", vec![]),
        ("GET", "/api/session\r\nX-Smuggled: 1", vec![]),
        ("GET", "/api/session", vec![h("X Y", "1")]),
        ("GET", "/api/session", vec![h("X-Y", "a\r\nX-Smuggled: 1")]),
        ("GET", "/api/session", vec![h("X-Y", "a\0b")]),
    ] {
        match rt.block_on(client.forward(method, path, &headers, b"")) {
            Err(PeerError::Request(_)) => {}
            other => panic!("{method:?} {path:?} {headers:?}: refused, not {other:?}"),
        }
    }
    drop(joined);
}

/// Reads pieces until their text holds `want`, a deadline on the whole.
fn until(rt: &tokio::runtime::Runtime, f: &mut PeerForward, want: &str, within: Duration) -> String {
    let deadline = Instant::now() + within;
    let mut seen = String::new();
    while !seen.contains(want) {
        let left = deadline.saturating_duration_since(Instant::now());
        assert!(!left.is_zero(), "`{want}` never came through; seen: {seen}");
        match rt.block_on(async { tokio::time::timeout(left, f.next_piece()).await }) {
            Ok(Ok(Some(piece))) => seen.push_str(&String::from_utf8_lossy(&piece)),
            Ok(other) => panic!("the stream ended before `{want}`: {other:?}; seen: {seen}"),
            Err(_) => panic!("`{want}` never came through; seen: {seen}"),
        }
    }
    seen
}

#[test]
fn a_stream_passes_through_as_a_stream() {
    let dir = tempfile::tempdir().unwrap();
    let rt = rt();
    let joined = join(&rt, dir.path());
    let client = &joined.client;
    let stream = [h("Accept", "text/event-stream")];

    // The event stream: its head and its hello handed over while it stays open, its data events
    // handed over as the lines that make them are written, one after the other.
    let mut events = rt.block_on(client.forward("GET", "/events", &stream, b"")).unwrap();
    assert_eq!(events.status, 200);
    assert!(header(&events, "content-type").is_some_and(|t| t.starts_with("text/event-stream")), "{:?}", events.headers);
    until(&rt, &mut events, "event: hello", Duration::from_secs(10));
    let log = dir.path().join("plant.log");
    write_lines(&log, 0..3);
    let seen = until(&rt, &mut events, "event: data", Duration::from_secs(10));
    assert!(!seen.contains("event: hello"));
    // A log's line stream likewise, its lines as they come.
    let mut lines = rt.block_on(client.forward("GET", "/api/log/events?source=log", &stream, b"")).unwrap();
    assert_eq!(lines.status, 200);
    until(&rt, &mut lines, "\"seq\":2", Duration::from_secs(10));
    write_lines(&log, 3..4);
    until(&rt, &mut lines, "\"seq\":3", Duration::from_secs(10));
    // A body silent past the silence given is taken for dead; the event stream comments every
    // five seconds, so a quarter of a second of nothing is silence.
    let mut quiet = rt.block_on(client.forward("GET", "/api/log/events?source=log&after=3", &stream, b"")).unwrap().with_silence(Duration::from_millis(250));
    match rt.block_on(quiet.next_piece()) {
        Err(PeerError::Silent { ms: 250 }) => {}
        other => panic!("silent, not {other:?}"),
    }
    drop(joined);
}

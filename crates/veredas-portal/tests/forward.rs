//! A request passed through to a peer as it came, its answer handed back as it came, a stream as a
//! stream (contract C-105): over a real shared instance, started from the executable, through
//! portal's own client.

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::plant::*;
use serde_json::{Value, json};
use veredas_portal::peer::{ANSWER_LIMIT, HEAD_LIMIT, PeerClient, PeerError, PeerForward, STREAM_SILENCE};
use veredas_portal::shared::{self, Joined, OpenOptions, Place};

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
    // The body's own length kept, and the body that long.
    assert_eq!(header(&f, "content-length"), Some(body.len().to_string().as_str()), "{:?}", f.headers);
    assert_eq!(f.silence(), STREAM_SILENCE);
    assert_eq!(STREAM_SILENCE, Duration::from_secs(15));
    // A HEAD's answer ends at its head, its length announced.
    let (status, f, body) = through(&rt, client, "HEAD", "/api/session", &accept, b"");
    assert_eq!((status, body.as_str()), (200, ""));
    assert!(header(&f, "content-length").is_some_and(|n| n != "0"), "{:?}", f.headers);
    // A query posted with its body, the caller's framing headers among it dropped: its rows.
    let query = json!({ "sql": "SELECT 42 AS x" }).to_string();
    let (status, _, body) = through(&rt, client, "POST", "/api/sql", &[h("Content-Type", "application/json")], query.as_bytes());
    assert_eq!((status, json_of(&body)["rows"].clone()), (200, json!([[42]])), "{body}");
    let framing = [h("Content-Type", "application/json"), h("Transfer-Encoding", "chunked"), h("Content-Length", "1"), h("Connection", "keep-alive"), h("Expect", "100-continue")];
    let (status, _, body) = through(&rt, client, "POST", "/api/sql", &framing, query.as_bytes());
    assert_eq!((status, json_of(&body)["rows"].clone()), (200, json!([[42]])), "{body}");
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
    // No token: the instance's 401 is an answer like any other, its scheme named; the instance's
    // own token in the caller's headers is the caller's, dropped.
    let stranger = PeerClient::new(client.peer_addr());
    let (status, f, _) = through(&rt, &stranger, "GET", "/api/session", &accept, b"");
    assert_eq!((status, header(&f, "www-authenticate")), (401, Some("Bearer")));
    let canonical = std::fs::canonicalize(dir.path().join("project.toml")).unwrap();
    let token = shared::read_rendezvous(&Place::new(&dir.path().join("instances"), &canonical).rendezvous_file()).unwrap().unwrap().token;
    assert_eq!(through(&rt, &stranger, "GET", "/api/session", &[h("Authorization", &format!("Bearer {token}"))], b"").0, 401);
    // A body far past what the instance reads: its refusal heard, though the body is not all sent.
    let big = vec![b'x'; 4 * 1024 * 1024];
    let json_type = [h("Content-Type", "application/json")];
    assert_eq!(through(&rt, &stranger, "POST", "/api/sql", &json_type, &big).0, 401);
    let (status, _, body) = through(&rt, client, "POST", "/api/sql", &json_type, &big);
    assert_eq!(status, 413, "{body}");
    assert!(body.contains("over 65536 bytes"), "{body}");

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
        ("GET", "/api/session", vec![h("X-A\r\nX-Smuggled", "1")]),
        ("GET", "/api/session", vec![h("X-A:", "1")]),
        ("GET\r\nX-Smuggled:", "/api/session", vec![]),
        ("GET", "/api/session", vec![h("X-Y", "a\rX-Smuggled: 1")]),
        ("GET", "/api/session", vec![h("X-Y", "a\nOrigin: http://example.com")]),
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
    // Sent in chunks on its connection: that framing is the connection's, not handed back.
    assert!(header(&events, "transfer-encoding").is_none() && header(&events, "connection").is_none(), "{:?}", events.headers);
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

/// A peer of the test's own on a listener it holds: it reads one request's head and body, hands them
/// over, answers `answer` and holds the connection `hold` before closing it.
fn fake_peer(answer: Vec<u8>, hold: Duration) -> (String, std::sync::mpsc::Receiver<(String, Vec<u8>)>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let Ok((mut s, _)) = listener.accept() else { return };
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut got = Vec::new();
        let mut buf = [0u8; 4096];
        let end = loop {
            if let Some(at) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                break at + 4;
            }
            match s.read(&mut buf) {
                Ok(0) | Err(_) => return,
                Ok(n) => got.extend_from_slice(&buf[..n]),
            }
        };
        let head = String::from_utf8_lossy(&got[..end]).into_owned();
        let length: usize = head.lines().find_map(|l| l.strip_prefix("Content-Length: ")).and_then(|n| n.trim().parse().ok()).unwrap_or(0);
        let mut body = got[end..].to_vec();
        while body.len() < length {
            match s.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => body.extend_from_slice(&buf[..n]),
            }
        }
        let _ = tx.send((head, body));
        let _ = s.write_all(&answer);
        std::thread::sleep(hold);
    });
    (addr, rx)
}

const EMPTY: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n";

#[test]
fn the_wire_carries_the_request_as_given_and_the_answer_s_edges_hold() {
    let rt = rt();
    let deadline = Duration::from_secs(10);
    // The head exactly: the line as given, the host, the close, the token once, then the caller's
    // headers in their order with their values; the eleven names the client writes, given by the
    // caller, dropped.
    let (addr, rx) = fake_peer(EMPTY.to_vec(), Duration::ZERO);
    let own = ["Host", "Authorization", "Content-Length", "Transfer-Encoding", "Connection", "Keep-Alive", "Proxy-Connection", "TE", "Trailer", "Upgrade", "Expect"];
    let mut given: Vec<(String, String)> = vec![h("X-A", "1")];
    given.extend(own.iter().map(|n| h(n, "the caller's")));
    // In lowercase, as a host's header map gives them, and in mixed case.
    given.extend(own.iter().map(|n| h(&n.to_ascii_lowercase(), "the caller's, lowercase")));
    given.extend(own.iter().map(|n| h(&n.chars().enumerate().map(|(i, c)| if i % 2 == 0 { c.to_ascii_lowercase() } else { c.to_ascii_uppercase() }).collect::<String>(), "the caller's, mixed")));
    given.extend([h("Content-Type", "text/plain"), h("Origin", "o")]);
    let client = PeerClient::new(addr.clone()).with_token("t");
    let f = rt.block_on(client.forward("GET", "/p?q=%20a&b=c", &given, b"")).unwrap();
    assert_eq!(f.status, 200);
    let (head, body) = rx.recv_timeout(deadline).unwrap();
    assert_eq!(head, format!("GET /p?q=%20a&b=c HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nAuthorization: Bearer t\r\nX-A: 1\r\nContent-Type: text/plain\r\nOrigin: o\r\n\r\n"));
    assert!(body.is_empty());
    // The body's length: 0 for a bodyless POST and DELETE, none for a GET and a HEAD, the body's
    // own with its bytes.
    for (method, sent, length) in [("POST", &b""[..], Some("0")), ("DELETE", b"", Some("0")), ("GET", b"", None), ("HEAD", b"", None), ("POST", b"abc", Some("3")), ("GET", b"abc", Some("3")), ("HEAD", b"abc", Some("3"))] {
        let (addr, rx) = fake_peer(EMPTY.to_vec(), Duration::ZERO);
        let client = PeerClient::new(addr);
        rt.block_on(client.forward(method, "/p", &[], sent)).unwrap();
        let (head, body) = rx.recv_timeout(deadline).unwrap();
        let named = head.lines().find_map(|l| l.strip_prefix("Content-Length: ")).map(str::to_string);
        assert_eq!((named.as_deref(), body.as_slice()), (length, sent), "{method} {sent:?}: {head}");
    }
    // An answer with no body whatever its head says ends at its head, though the peer holds the
    // connection: a HEAD's and a 304's, each announcing a length.
    for (method, answer) in [("HEAD", &b"HTTP/1.1 200 OK\r\nContent-Length: 621\r\n\r\n"[..]), ("GET", b"HTTP/1.1 304 Not Modified\r\nContent-Length: 10\r\n\r\n")] {
        let (addr, _rx) = fake_peer(answer.to_vec(), Duration::from_secs(5));
        let started = Instant::now();
        let mut f = rt.block_on(PeerClient::new(addr).forward(method, "/p", &[], b"")).unwrap();
        assert_eq!(rt.block_on(f.whole()).unwrap(), Vec::<u8>::new());
        assert!(started.elapsed() < Duration::from_secs(2), "{method}: {:?}", started.elapsed());
    }
    // A method written `head` is no HEAD: its answer's body comes whole.
    let (addr, _rx) = fake_peer(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 9\r\n\r\nnot head!".to_vec(), Duration::ZERO);
    let mut f = rt.block_on(PeerClient::new(addr).forward("head", "/p", &[], b"")).unwrap();
    assert_eq!((f.status, rt.block_on(f.whole()).unwrap()), (405, b"not head!".to_vec()));
    // A 101's switch ends at its head, the switched bytes after it not taken for its body.
    let (addr, _rx) = fake_peer(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: x\r\nX-Kept: 1\r\n\r\nafter".to_vec(), Duration::from_secs(5));
    let started = Instant::now();
    let mut f = rt.block_on(PeerClient::new(addr).forward("GET", "/p", &[], b"")).unwrap();
    assert_eq!((f.status, f.headers.clone()), (101, vec![h("X-Kept", "1")]));
    assert_eq!(rt.block_on(f.whole()).unwrap(), Vec::<u8>::new());
    assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    // A peer that answers on the head and reads no body: its answer heard within the client's time,
    // the 64 MiB body left unsent.
    // A 5xx the same: a refusal, not a success the rest of the body is written for.
    for (answer, status, text) in [(&b"HTTP/1.1 403 Forbidden\r\nContent-Length: 5\r\n\r\nnope!"[..], 403, &b"nope!"[..]), (b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 5\r\n\r\nbusy!", 503, b"busy!")] {
        let addr = early_peer(answer, Duration::from_secs(10));
        let started = Instant::now();
        let mut f = rt.block_on(PeerClient::new(addr).with_timeout(Duration::from_secs(3)).forward("POST", "/p", &[], &vec![b'z'; 64 * 1024 * 1024])).unwrap();
        assert_eq!((f.status, rt.block_on(f.whole()).unwrap()), (status, text.to_vec()));
        assert!(started.elapsed() < Duration::from_secs(3), "{status}: {:?}", started.elapsed());
    }
    // What would break the request line or its head is refused before a connection is made.
    let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    held.set_nonblocking(true).unwrap();
    let client = PeerClient::new(held.local_addr().unwrap().to_string());
    for (method, path, headers) in [("GE T", "/p", vec![]), ("GET", "/p q", vec![]), ("GET", "/p", vec![h("X Y", "1")]), ("GET", "/p", vec![h("X-Y", "a\nb")])] {
        assert!(matches!(rt.block_on(client.forward(method, path, &headers, b"")), Err(PeerError::Request(_))), "{method:?} {path:?} {headers:?}");
    }
    assert!(matches!(held.accept(), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock), "a refused request reached the peer");
    // A peer that answers an interim answer on the head, then reads the whole body and answers
    // with the count it read: the write goes on past a 100 and a 103 with a line of its own, and
    // the final answer comes with every byte read.
    let big = vec![b'z'; 64 * 1024 * 1024];
    // A 103 whose head is cut by the write's end (its status line before, its link and blank
    // line after the whole body is read) is read past to its end too.
    for (interim, rest) in [
        (&b"HTTP/1.1 100 Continue\r\n\r\n"[..], &b""[..]),
        (b"HTTP/1.1 103 Early Hints\r\nLink: </a.css>; rel=preload\r\n\r\n", b""),
        (b"HTTP/1.1 103 Early Hints\r\n", b"Link: </a.css>; rel=preload\r\n\r\n"),
    ] {
        let addr = reading_peer(interim, rest, false, Duration::ZERO, Duration::ZERO);
        let mut f = rt.block_on(PeerClient::new(addr).with_timeout(Duration::from_secs(5)).forward("POST", "/p", &[], &big)).unwrap();
        assert_eq!((f.status, rt.block_on(f.whole()).unwrap()), (200, format!("{:010}", big.len()).into_bytes()), "{}", String::from_utf8_lossy(interim));
    }
    // A peer that answers 200 on the head, then reads the whole body and gives its count as the
    // answer's body: the body is written to its end, every byte read.
    let addr = reading_peer(b"", b"", true, Duration::ZERO, Duration::ZERO);
    let mut f = rt.block_on(PeerClient::new(addr).with_timeout(Duration::from_secs(5)).forward("POST", "/p", &[], &big)).unwrap();
    assert_eq!((f.status, rt.block_on(f.whole()).unwrap()), (200, format!("{:010}", big.len()).into_bytes()));
    // So too when it reads the body 1.5 s after its head and gives the count 300 ms after the
    // body, at a silence of 800 ms: the client's own write is no silence of the peer's, which runs
    // from the request's end at the earliest.
    let addr = reading_peer(b"", b"", true, Duration::from_millis(1500), Duration::from_millis(300));
    let mut f = rt.block_on(PeerClient::new(addr).with_timeout(Duration::from_secs(10)).forward("POST", "/p", &[], &big)).unwrap().with_silence(Duration::from_millis(800));
    assert_eq!((f.status, rt.block_on(f.whole()).unwrap()), (200, format!("{:010}", big.len()).into_bytes()));
    // A 204, with a length announced or without, on a held connection: ends at its head.
    for answer in [&b"HTTP/1.1 204 No Content\r\nContent-Length: 10\r\n\r\n"[..], b"HTTP/1.1 204 No Content\r\n\r\n"] {
        let (addr, _rx) = fake_peer(answer.to_vec(), Duration::from_secs(5));
        let started = Instant::now();
        let mut f = rt.block_on(PeerClient::new(addr).forward("GET", "/p", &[], b"")).unwrap();
        assert_eq!((f.status, rt.block_on(f.whole()).unwrap()), (204, Vec::new()));
        assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    }
    // An interim answer is read past: the answer handed back is the final one, its head and body.
    for interim in [&b"HTTP/1.1 103 Early Hints\r\nLink: </a.css>; rel=preload\r\n\r\n"[..], b"HTTP/1.1 100 Continue\r\n\r\n"] {
        let mut answer = interim.to_vec();
        answer.extend_from_slice(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nX-Final: 1\r\n\r\nok");
        let (addr, _rx) = fake_peer(answer, Duration::ZERO);
        let mut f = rt.block_on(PeerClient::new(addr).forward("GET", "/p", &[], b"")).unwrap();
        assert_eq!((f.status, f.headers.clone()), (200, vec![h("Content-Length", "2"), h("X-Final", "1")]));
        assert_eq!(rt.block_on(f.whole()).unwrap(), b"ok");
    }
    // The connection's framing names, capitalised as a peer may write them, not handed back; the
    // body's own length and every other header handed back as written.
    let framing = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: Keep-Alive\r\nKeep-Alive: timeout=5\r\nProxy-Connection: keep-alive\r\nTE: trailers\r\nTrailer: X-T\r\nUpgrade: h2c\r\nX-Kept: 1\r\n\r\nok";
    let (addr, _rx) = fake_peer(framing.to_vec(), Duration::ZERO);
    let mut f = rt.block_on(PeerClient::new(addr).forward("GET", "/p", &[], b"")).unwrap();
    assert_eq!(f.headers, vec![h("Content-Length", "2"), h("X-Kept", "1")]);
    assert_eq!(rt.block_on(f.whole()).unwrap(), b"ok");
    // A body in chunks beside a length: the length is no length of the body's, not handed back.
    let both = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Length: 100\r\nX-Kept: 1\r\n\r\n3\r\nabc\r\n0\r\n\r\n";
    let (addr, _rx) = fake_peer(both.to_vec(), Duration::ZERO);
    let mut f = rt.block_on(PeerClient::new(addr).forward("GET", "/p", &[], b"")).unwrap();
    assert_eq!(f.headers, vec![h("X-Kept", "1")]);
    assert_eq!(rt.block_on(f.whole()).unwrap(), b"abc");
    // An answer of exactly 32 MiB is taken whole.
    let mut exact = format!("HTTP/1.1 200 OK\r\nContent-Length: {ANSWER_LIMIT}\r\n\r\n").into_bytes();
    exact.extend(std::iter::repeat_n(b'y', ANSWER_LIMIT));
    let (addr, _rx) = fake_peer(exact, Duration::ZERO);
    let mut f = rt.block_on(PeerClient::new(addr).with_timeout(Duration::from_secs(30)).forward("GET", "/p", &[], b"")).unwrap();
    assert_eq!(rt.block_on(f.whole()).unwrap().len(), ANSWER_LIMIT);
    // A head not come within the client's time is a timeout, at that time.
    let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let held_addr = held.local_addr().unwrap().to_string();
    let started = Instant::now();
    let r = rt.block_on(PeerClient::new(held_addr).with_timeout(Duration::from_millis(300)).forward("GET", "/p", &[], b""));
    assert!(matches!(r, Err(PeerError::Timeout { ms: 300, .. })), "{r:?}");
    assert!(started.elapsed() >= Duration::from_millis(300) && started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
    drop(held);
    // An answer past 32 MiB is refused whole.
    let big = ANSWER_LIMIT + 1024 * 1024;
    let mut answer = format!("HTTP/1.1 200 OK\r\nContent-Length: {big}\r\n\r\n").into_bytes();
    answer.extend(std::iter::repeat_n(b'x', big));
    let (addr, _rx) = fake_peer(answer, Duration::ZERO);
    let mut f = rt.block_on(PeerClient::new(addr).with_timeout(Duration::from_secs(30)).forward("GET", "/p", &[], b"")).unwrap();
    assert!(matches!(rt.block_on(f.whole()), Err(PeerError::TooLarge { limit: ANSWER_LIMIT })));
}

/// A peer that answers in pieces, each written after the pause before it, then holds the
/// connection `hold`.
fn scripted_peer(pieces: Vec<(Duration, &'static [u8])>, hold: Duration) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        let Ok((mut s, _)) = listener.accept() else { return };
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut got = Vec::new();
        let mut buf = [0u8; 4096];
        while !got.windows(4).any(|w| w == b"\r\n\r\n") {
            match s.read(&mut buf) {
                Ok(0) | Err(_) => return,
                Ok(n) => got.extend_from_slice(&buf[..n]),
            }
        }
        for (pause, piece) in pieces {
            std::thread::sleep(pause);
            if s.write_all(piece).is_err() {
                return;
            }
        }
        std::thread::sleep(hold);
    });
    addr
}

#[test]
fn a_body_read_through_dropped_calls_loses_no_byte_and_its_silence_runs_from_its_last_byte() {
    let rt = rt();
    let pause = Duration::from_millis(250);
    // A body in chunks, paused inside a size line, inside a chunk, before a chunk's line end and
    // inside the trailers: read through calls dropped every 100 ms, every byte comes once and the
    // body ends clean.
    let addr = scripted_peer(
        vec![
            (Duration::ZERO, b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n"),
            (pause, b"5"),
            (pause, b"\r\n01"),
            (pause, b"234"),
            (pause, b"\r"),
            (pause, b"\n8\r\n56789abc\r\n0\r\nX-T"),
            (pause, b": 1\r\n"),
            (pause, b"\r\n"),
        ],
        Duration::from_secs(5),
    );
    let mut f = rt.block_on(PeerClient::new(addr).forward("GET", "/p", &[], b"")).unwrap();
    let (mut got, mut dropped) = (Vec::new(), 0);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < deadline, "the body never ended: {:?}", String::from_utf8_lossy(&got));
        match rt.block_on(async { tokio::time::timeout(Duration::from_millis(100), f.next_piece()).await }) {
            Err(_) => dropped += 1,
            Ok(Ok(Some(piece))) => got.extend_from_slice(&piece),
            Ok(Ok(None)) => break,
            Ok(Err(e)) => panic!("{e:?} after {:?}", String::from_utf8_lossy(&got)),
        }
    }
    assert_eq!(String::from_utf8(got).unwrap(), "0123456789abc");
    assert!(dropped >= 5, "{dropped} calls dropped");
    // A body that falls silent: read through calls dropped every 300 ms, with a silence of 800 ms,
    // it is silent 800 ms after its last byte, not never.
    let addr = scripted_peer(vec![(Duration::ZERO, b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n")], Duration::from_secs(20));
    let mut f = rt.block_on(PeerClient::new(addr).forward("GET", "/p", &[], b"")).unwrap().with_silence(Duration::from_millis(800));
    let mut last = Instant::now();
    let deadline = Instant::now() + Duration::from_secs(10);
    let silent_after = loop {
        assert!(Instant::now() < deadline, "never silent through dropped calls");
        match rt.block_on(async { tokio::time::timeout(Duration::from_millis(300), f.next_piece()).await }) {
            Err(_) => {}
            Ok(Ok(Some(piece))) => {
                assert_eq!(piece, b"abc");
                last = Instant::now();
            }
            Ok(Err(PeerError::Silent { ms: 800 })) => break last.elapsed(),
            Ok(other) => panic!("{other:?}"),
        }
    };
    assert!(silent_after >= Duration::from_millis(700) && silent_after < Duration::from_millis(1600), "{silent_after:?}");
}

/// A peer that answers `answer` once it has read a request's head, reads none of its body, and
/// holds the connection `hold`.
fn early_peer(answer: &'static [u8], hold: Duration) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        let Ok((mut s, _)) = listener.accept() else { return };
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut got = Vec::new();
        let mut buf = [0u8; 1];
        // Byte by byte, so nothing of the body is read past the head.
        while !got.ends_with(b"\r\n\r\n") {
            match s.read(&mut buf) {
                Ok(0) | Err(_) => return,
                Ok(_) => got.push(buf[0]),
            }
        }
        let _ = s.write_all(answer);
        std::thread::sleep(hold);
    });
    addr
}

#[test]
fn a_flowing_body_is_never_silent_and_its_silence_runs_from_its_last_byte() {
    let rt = rt();
    // Eight pieces 300 ms apart, at a silence of 800 ms: 2.4 s of body, longer than the silence,
    // every piece read, then silent 0.7 s to 1.6 s after the last.
    let piece: &'static [u8] = b"1\r\na\r\n";
    let mut script = vec![(Duration::ZERO, &b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n"[..])];
    script.extend(std::iter::repeat_n((Duration::from_millis(300), piece), 8));
    let addr = scripted_peer(script, Duration::from_secs(20));
    let mut f = rt.block_on(PeerClient::new(addr).forward("GET", "/p", &[], b"")).unwrap().with_silence(Duration::from_millis(800));
    let (mut got, mut last) = (String::new(), Instant::now());
    let deadline = Instant::now() + Duration::from_secs(10);
    let silent_after = loop {
        assert!(Instant::now() < deadline, "never silent");
        match rt.block_on(f.next_piece()) {
            Ok(Some(p)) => {
                got.push_str(&String::from_utf8_lossy(&p));
                last = Instant::now();
            }
            Err(PeerError::Silent { ms: 800 }) => break last.elapsed(),
            other => panic!("{other:?} after {got:?}"),
        }
    };
    assert_eq!(got, "aaaaaaaa");
    assert!(silent_after >= Duration::from_millis(700) && silent_after < Duration::from_millis(1600), "{silent_after:?}");
    // The silence runs from the last byte of any kind: a chunk's line end and the next size line
    // trickling 500 ms apart, and trailers after the last chunk, at a silence of 800 ms, are
    // heard, the body read whole (each pause less than the silence, two of them more).
    let gap = Duration::from_millis(500);
    let head: &'static [u8] = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n";
    for (script, want) in [
        (vec![(Duration::ZERO, head), (Duration::ZERO, &b"3\r\nabc"[..]), (gap, b"\r"), (gap, b"\n"), (gap, b"3\r\n"), (gap, b"def\r\n0\r\n\r\n")], "abcdef"),
        (vec![(Duration::ZERO, head), (Duration::ZERO, &b"3\r\nabc\r\n0\r\n"[..]), (gap, b"X-A: 1\r\n"), (gap, b"X-B: 2\r\n"), (gap, b"X-C: 3\r\n"), (gap, b"\r\n")], "abc"),
    ] {
        let addr = scripted_peer(script, Duration::from_secs(5));
        let mut f = rt.block_on(PeerClient::new(addr).forward("GET", "/p", &[], b"")).unwrap().with_silence(Duration::from_millis(800));
        let started = Instant::now();
        let got = rt.block_on(f.whole()).unwrap_or_else(|e| panic!("{e:?} after {:?}", started.elapsed()));
        assert_eq!(String::from_utf8(got).unwrap(), want);
        assert!(started.elapsed() >= Duration::from_millis(1500) && started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
    }
    // And a body whose last byte is framing, then nothing (a chunk's line end, the last chunk's
    // size line, a trailer, each 200 ms after its data), is silent a silence after that byte: read
    // whole in one call and through calls dropped every 300 ms, `Silent` 0.75 s to 1.2 s after the
    // peer wrote it.
    for (first, late) in [(&b"3\r\nabc"[..], &b"\r\n"[..]), (b"3\r\nabc\r\n", b"0\r\n"), (b"3\r\nabc\r\n0\r\n", b"X-A: 1\r\n")] {
        for dropped in [false, true] {
            let (addr, wrote) = late_peer([head, first].concat(), late.to_vec(), Duration::from_millis(200));
            let mut f = rt.block_on(PeerClient::new(addr).forward("GET", "/p", &[], b"")).unwrap().with_silence(Duration::from_millis(800));
            let end = if dropped {
                let deadline = Instant::now() + Duration::from_secs(5);
                loop {
                    assert!(Instant::now() < deadline, "never silent through dropped calls");
                    match rt.block_on(async { tokio::time::timeout(Duration::from_millis(300), f.next_piece()).await }) {
                        Err(_) => {}
                        Ok(Ok(Some(piece))) => assert_eq!(piece, b"abc"),
                        Ok(other) => break other.map(|_| ()),
                    }
                }
            } else {
                rt.block_on(async { tokio::time::timeout(Duration::from_secs(5), f.whole()).await }).expect("an end within 5 s").map(|_| ())
            };
            let at = Instant::now();
            let late_at = wrote.recv_timeout(Duration::from_secs(1)).expect("the late byte written");
            assert!(matches!(end, Err(PeerError::Silent { ms: 800 })), "{end:?}");
            let after = at - late_at;
            assert!(after >= Duration::from_millis(750) && after < Duration::from_millis(1200), "silent {after:?} after {:?} (dropped calls: {dropped})", String::from_utf8_lossy(late));
        }
    }
    // Trailers that never end, flooded: refused past 64 KiB together, as a head is, not read on.
    let mut flood = vec![(Duration::ZERO, head), (Duration::ZERO, &b"3\r\nabc\r\n0\r\n"[..])];
    let line: &'static [u8] = Box::leak(format!("X-Flood: {}\r\n", "f".repeat(40 * 1024)).into_bytes().into_boxed_slice());
    flood.extend(std::iter::repeat_n((Duration::ZERO, line), 100));
    let addr = scripted_peer(flood, Duration::from_secs(5));
    let mut f = rt.block_on(PeerClient::new(addr).forward("GET", "/p", &[], b"")).unwrap().with_silence(Duration::from_millis(800));
    let started = Instant::now();
    let end = rt.block_on(async { tokio::time::timeout(Duration::from_secs(5), f.whole()).await }).expect("an end within 5 s");
    assert!(matches!(end, Err(PeerError::TooLarge { limit }) if limit == HEAD_LIMIT), "{end:?}");
    assert!(started.elapsed() < Duration::from_millis(700), "refused before any silence: {:?}", started.elapsed());
    // So too trickled, 30 KiB lines 60 ms apart, read through calls dropped every 100 ms: the bound
    // counts across the calls, refused within half a second.
    let mut trickle = vec![(Duration::ZERO, head), (Duration::ZERO, &b"3\r\nabc\r\n0\r\n"[..])];
    let line: &'static [u8] = Box::leak(format!("X-Slow: {}\r\n", "s".repeat(30 * 1024)).into_bytes().into_boxed_slice());
    trickle.extend(std::iter::repeat_n((Duration::from_millis(60), line), 60));
    let addr = scripted_peer(trickle, Duration::from_secs(5));
    let mut f = rt.block_on(PeerClient::new(addr).forward("GET", "/p", &[], b"")).unwrap().with_silence(Duration::from_millis(800));
    let started = Instant::now();
    let end = loop {
        assert!(started.elapsed() < Duration::from_secs(5), "never refused through dropped calls");
        match rt.block_on(async { tokio::time::timeout(Duration::from_millis(100), f.next_piece()).await }) {
            Err(_) => {}
            Ok(Ok(Some(piece))) => assert_eq!(piece, b"abc"),
            Ok(other) => break other,
        }
    };
    assert!(matches!(end, Err(PeerError::TooLarge { limit }) if limit == HEAD_LIMIT), "{end:?}");
    assert!(started.elapsed() < Duration::from_millis(500), "{:?}", started.elapsed());
}

/// A head and trailers as the peer wrote them: their bounds count its bytes (a byte that is no
/// UTF-8 one byte, read as U+FFFD), a head and trailers of exactly 64 KiB read and a byte more
/// refused; a line folded onto the next joined to its field by a space, a fold before any field
/// refused; two lengths that differ refused, equal ones one length.
#[test]
fn a_head_and_trailers_are_read_as_the_peer_wrote_them() {
    let rt = rt();
    let read = |answer: Vec<u8>| -> Result<(PeerForward, Result<Vec<u8>, PeerError>), PeerError> {
        let (addr, _rx) = fake_peer(answer, Duration::from_secs(5));
        let mut f = rt.block_on(PeerClient::new(addr).forward("GET", "/p", &[], b""))?;
        let body = rt.block_on(async { tokio::time::timeout(Duration::from_secs(5), f.whole()).await }).expect("an end within 5 s");
        Ok((f, body))
    };
    // A head of exactly 64 KiB with a value of bytes that are no UTF-8, and one a byte longer.
    for extra in [0, 1] {
        let start = b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nX-Latin: ".to_vec();
        let mut answer = start.clone();
        answer.extend(std::iter::repeat_n(0xE9u8, HEAD_LIMIT - start.len() - 4 + extra));
        answer.extend_from_slice(b"\r\n\r\nabc");
        match (extra, read(answer)) {
            (0, Ok((f, body))) => {
                assert_eq!((f.status, body.unwrap()), (200, b"abc".to_vec()));
                let latin = &f.headers.iter().find(|(n, _)| n == "X-Latin").unwrap().1;
                assert_eq!((latin.chars().count(), latin.chars().all(|c| c == '\u{FFFD}')), (HEAD_LIMIT - start.len() - 4, true));
            }
            (1, Err(PeerError::TooLarge { limit })) => assert_eq!(limit, HEAD_LIMIT),
            (_, other) => panic!("a head of {} bytes: {:?}", HEAD_LIMIT + extra, other.map(|(f, b)| (f.status, b.map(|b| b.len())))),
        }
    }
    // Trailers of exactly 64 KiB, one line of bytes that are no UTF-8, and a byte more.
    for extra in [0, 1] {
        let mut answer = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\nX-T: ".to_vec();
        answer.extend(std::iter::repeat_n(0xE9u8, HEAD_LIMIT - 5 - 2 + extra));
        answer.extend_from_slice(b"\r\n\r\n");
        let (f, body) = read(answer).unwrap();
        match (extra, body) {
            (0, Ok(body)) => assert_eq!((f.status, body), (200, b"abc".to_vec())),
            (1, Err(PeerError::TooLarge { limit })) => assert_eq!(limit, HEAD_LIMIT),
            (_, other) => panic!("trailers of {} bytes: {other:?}", HEAD_LIMIT + extra),
        }
    }
    // A folded line joined to its field; a fold before any field refused.
    let (f, body) = read(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nX-Note: first part,\r\n Set-Cookie: s=1\r\n\t and more\r\n\r\nok".to_vec()).unwrap();
    assert_eq!((f.headers.clone(), body.unwrap()), (vec![("Content-Length".to_string(), "2".to_string()), ("X-Note".to_string(), "first part, Set-Cookie: s=1 and more".to_string())], b"ok".to_vec()));
    match read(b"HTTP/1.1 200 OK\r\n Folded: x\r\nContent-Length: 2\r\n\r\nok".to_vec()) {
        Err(PeerError::Shape(text)) => assert_eq!(text, "a folded line ` Folded: x` before any field"),
        other => panic!("{:?}", other.map(|(f, _)| f.headers)),
    }
    // Two lengths that differ, in both orders, refused; equal ones one length, handed back once.
    for (first, second) in [(2, 10), (10, 2)] {
        match read(format!("HTTP/1.1 200 OK\r\nContent-Length: {first}\r\nContent-Length: {second}\r\n\r\n0123456789").into_bytes()) {
            Err(PeerError::Shape(text)) => assert_eq!(text, format!("two content lengths, {first} and {second}")),
            other => panic!("{:?}", other.map(|(f, b)| (f.headers, b.map(|b| b.len())))),
        }
    }
    let (f, body) = read(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nX-A: 1\r\ncontent-length: 4\r\n\r\n0123".to_vec()).unwrap();
    assert_eq!((f.headers.clone(), body.unwrap()), (vec![("Content-Length".to_string(), "4".to_string()), ("X-A".to_string(), "1".to_string())], b"0123".to_vec()));
}

/// A silence ending at the clock's edge, or within a millisecond of it, set on a body being read:
/// the body waits for its peer, never a panic in the timer (C-095's stream reads the same way).
#[test]
fn a_silence_at_the_clock_s_edge_set_on_a_body_waits() {
    let rt = rt();
    for back in [Duration::ZERO, Duration::from_nanos(1), Duration::from_micros(300), Duration::from_micros(999)] {
        // A body whose head has just come, given the longest silence the clock can add now less
        // `back`: its silence ends within a millisecond of the clock's end.
        let (addr, _rx) = fake_peer(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec(), Duration::from_secs(5));
        let mut f = rt.block_on(PeerClient::new(addr).forward("GET", "/p", &[], b"")).unwrap();
        let now = tokio::time::Instant::now();
        let (mut fits, mut over) = (Duration::ZERO, Duration::MAX);
        while over - fits > Duration::from_nanos(1) {
            let mid = fits + (over - fits) / 2;
            if now.checked_add(mid).is_some() { fits = mid } else { over = mid }
        }
        f = f.with_silence(fits - back);
        let waited = rt.block_on(async { tokio::time::timeout(Duration::from_millis(100), f.next_piece()).await });
        assert!(waited.is_err(), "{back:?} from the edge: {waited:?}");
    }
}

/// A peer that answers `first` once it has read a request's head, then `late` after `after`, then
/// nothing while it holds the connection 5 s; the instant `late` was written is sent back.
fn late_peer(first: Vec<u8>, late: Vec<u8>, after: Duration) -> (String, std::sync::mpsc::Receiver<Instant>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let Ok((mut s, _)) = listener.accept() else { return };
        let _ = s.set_nodelay(true);
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let (mut got, mut buf) = (Vec::new(), [0u8; 4096]);
        while !got.windows(4).any(|w| w == b"\r\n\r\n") {
            match s.read(&mut buf) {
                Ok(0) | Err(_) => return,
                Ok(n) => got.extend_from_slice(&buf[..n]),
            }
        }
        if s.write_all(&first).is_err() {
            return;
        }
        std::thread::sleep(after);
        if s.write_all(&late).is_err() {
            return;
        }
        let _ = tx.send(Instant::now());
        std::thread::sleep(Duration::from_secs(5));
    });
    (addr, rx)
}

/// A peer that reads a request's head, writes `prelude` (an interim answer, or none), then, when
/// `success_first`, a 200's head; reads the whole body its length names, `read_after` later;
/// writes `rest` (the rest of a cut interim answer, or none); and answers its count, ten digits,
/// `answer_after` later, under a 200's head when it has not written one.
fn reading_peer(prelude: &'static [u8], rest: &'static [u8], success_first: bool, read_after: Duration, answer_after: Duration) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        let Ok((mut s, _)) = listener.accept() else { return };
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            match s.read(&mut byte) {
                Ok(0) | Err(_) => return,
                Ok(_) => head.push(byte[0]),
            }
        }
        let head = String::from_utf8_lossy(&head).to_ascii_lowercase();
        let length: usize = head.lines().find_map(|l| l.strip_prefix("content-length: ")).and_then(|n| n.trim().parse().ok()).unwrap_or(0);
        let ok = b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n";
        if s.write_all(prelude).is_err() || (success_first && s.write_all(ok).is_err()) {
            return;
        }
        std::thread::sleep(read_after);
        let (mut read, mut buf) = (0, vec![0u8; 1 << 16]);
        while read < length {
            match s.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => read += n,
            }
        }
        if s.write_all(rest).is_err() {
            return;
        }
        std::thread::sleep(answer_after);
        let count = format!("{read:010}");
        let _ = if success_first { s.write_all(count.as_bytes()) } else { s.write_all(&[&ok[..], count.as_bytes()].concat()) };
        std::thread::sleep(Duration::from_secs(5));
    });
    addr
}

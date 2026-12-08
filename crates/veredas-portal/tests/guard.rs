//! The guard (contract C-101): a request to the shared instance's interface is admitted only with
//! the instance's token, its loopback as the host it names, and no page's origin; over a real
//! socket with raw requests, every header written by hand.

mod common;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use common::plant::*;
use veredas_portal::serve::{Guard, guarded, router, sql_router};
use veredas_portal::session::{Session, SessionConfig};

const TOKEN: &str = "0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0";

struct Server {
    _rt: tokio::runtime::Runtime,
    addr: SocketAddr,
}

fn serve(session: &Session) -> Server {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let listener = rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let addr = listener.local_addr().unwrap();
    let live = session.live();
    let app = guarded(router(Arc::clone(&live)).merge(sql_router(live)), Guard::loopback(TOKEN, addr.port()));
    rt.spawn(async move { axum::serve(listener, app).await });
    Server { _rt: rt, addr }
}

/// One raw request: its head lines as given (none added but the length of a body), the status,
/// the head and the body read back.
fn raw(addr: SocketAddr, first: &str, headers: &[String], body: Option<&str>) -> (u16, String, String) {
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut req = format!("{first}\r\nConnection: close\r\n");
    for h in headers {
        req.push_str(h);
        req.push_str("\r\n");
    }
    if let Some(b) = body {
        req.push_str(&format!("Content-Type: application/json\r\nContent-Length: {}\r\n", b.len()));
    }
    req.push_str("\r\n");
    req.push_str(body.unwrap_or_default());
    s.write_all(req.as_bytes()).unwrap();
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    let text = String::from_utf8_lossy(&out).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let code = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    (code, head.to_ascii_lowercase(), body.to_string())
}

fn host(addr: SocketAddr) -> String {
    format!("Host: {addr}")
}

fn bearer(t: &str) -> String {
    format!("Authorization: Bearer {t}")
}

fn session() -> (tempfile::TempDir, Session) {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("plant.log");
    write_lines(&log, 0..5);
    let mut cfg = SessionConfig::new("guarded");
    cfg.logs.push(log_source("log", &log));
    cfg.rules.push(readings_rule(None));
    let session = Session::start(cfg).unwrap();
    (dir, session)
}

#[test]
fn the_token_is_asked_of_every_request_on_every_route() {
    let (_dir, session) = session();
    let server = serve(&session);
    let addr = server.addr;
    let get = |path: &str, headers: &[String]| raw(addr, &format!("GET {path} HTTP/1.1"), headers, None);

    let (code, head, body) = get("/api/session", &[host(addr), bearer(TOKEN)]);
    assert_eq!(code, 200, "{head}{body}");
    assert!(body.contains("\"session_name\":\"guarded\""));

    // Missing, wrong, one character short, of another scheme, its scheme's case changed: 401, in
    // the error form, the scheme named.
    let wrong = format!("{}1", &TOKEN[..63]);
    for presented in [vec![], vec![bearer(&wrong)], vec![bearer(&TOKEN[..63])], vec![format!("Authorization: Basic {TOKEN}")], vec![format!("Authorization: bearer {TOKEN}")], vec![bearer("")]] {
        let headers: Vec<String> = std::iter::once(host(addr)).chain(presented.clone()).collect();
        let (code, head, body) = get("/api/session", &headers);
        assert_eq!(code, 401, "{presented:?}: {head}{body}");
        assert!(head.contains("www-authenticate: bearer"), "{head}");
        assert_eq!(body, "{\"error\":\"the request carries no token of this instance's\"}");
    }
    // Every route, the event stream, a write and the SQL route among them, asks it; with it each
    // answers as it would.
    for path in ["/events", "/api/series", "/api/tables", "/api/table/data?name=readings", "/api/series/data?source=log&series=temp", "/api/opc/read?source=plc&tag=x", "/nope"] {
        assert_eq!(get(path, &[host(addr)]).0, 401, "{path}");
    }
    for path in ["/api/opc/write", "/api/channels/send", "/api/sql"] {
        let (code, _, _) = raw(addr, &format!("POST {path} HTTP/1.1"), &[host(addr)], Some("{\"sql\":\"SELECT 1\"}"));
        assert_eq!(code, 401, "{path}");
    }
    let (code, _, body) = raw(addr, "POST /api/sql HTTP/1.1", &[host(addr), bearer(TOKEN)], Some("{\"sql\":\"SELECT 1 AS one\"}"));
    assert_eq!((code, body.contains("\"rows\":[[1]]")), (200, true), "{body}");
    assert_eq!(get("/nope", &[host(addr), bearer(TOKEN)]).0, 404);
    // The write surface behind it is the session's: switched off, 403 by its own text.
    let (code, _, body) = raw(addr, "POST /api/opc/write HTTP/1.1", &[host(addr), bearer(TOKEN)], Some("{\"source\":\"plc\",\"tag\":\"x\",\"value\":\"1\"}"));
    assert_eq!(code, 403);
    assert!(body.contains("writes are turned off"), "{body}");
    // The event stream opens with the token.
    let mut s = TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    s.write_all(format!("GET /events HTTP/1.1\r\n{}\r\n{}\r\n\r\n", host(addr), bearer(TOKEN)).as_bytes()).unwrap();
    let mut buf = [0u8; 4096];
    let mut seen = String::new();
    while !seen.contains("event: hello") {
        let n = s.read(&mut buf).unwrap();
        assert!(n > 0, "{seen}");
        seen.push_str(&String::from_utf8_lossy(&buf[..n]));
    }
    assert!(seen.starts_with("HTTP/1.1 200"), "{seen}");
    drop(session);
}

#[test]
fn a_host_not_its_loopback_or_a_page_s_origin_is_refused_with_the_token() {
    let (_dir, session) = session();
    let server = serve(&session);
    let addr = server.addr;
    let port = addr.port();
    let get = |first: &str, headers: Vec<String>| raw(addr, first, &headers, None);
    let ok = "GET /api/session HTTP/1.1";

    for name in [format!("127.0.0.1:{port}"), format!("localhost:{port}"), format!("LOCALHOST:{port}"), format!("[::1]:{port}")] {
        assert_eq!(get(ok, vec![format!("Host: {name}"), bearer(TOKEN)]).0, 200, "{name}");
    }
    // A name re-pointed at the loopback (DNS rebinding), another port, no port, an address that
    // is not the loopback's: refused by the name it gave.
    for name in [format!("rebound.example:{port}"), format!("127.0.0.1:{}", port.wrapping_add(1)), "127.0.0.1".to_string(), "localhost".to_string(), format!("10.0.0.1:{port}")] {
        let (code, _, body) = get(ok, vec![format!("Host: {name}"), bearer(TOKEN)]);
        assert_eq!(code, 403, "{name}");
        assert_eq!(body, format!("{{\"error\":\"the host `{name}` is not this instance's\"}}"));
    }
    // No host at all (HTTP/1.0 allows it), two hosts, and a request line in absolute form naming
    // another authority than its host.
    let (code, _, body) = get("GET /api/session HTTP/1.0", vec![bearer(TOKEN)]);
    assert_eq!((code, body.as_str()), (403, "{\"error\":\"a request names one host, this instance's\"}"));
    let two = get(ok, vec![host(addr), format!("Host: rebound.example:{port}"), bearer(TOKEN)]).0;
    assert!(two == 403 || two == 400, "two hosts: {two}");
    assert_eq!(get("GET http://rebound.example/api/session HTTP/1.1", vec![host(addr), bearer(TOKEN)]).0, 403);
    assert_eq!(get(&format!("GET http://{addr}/api/session HTTP/1.1"), vec![host(addr), bearer(TOKEN)]).0, 200);
    // A page's request, whatever its origin, its own address and `null` among them.
    for origin in [format!("http://{addr}"), "null".to_string(), "http://example.com".to_string()] {
        let (code, _, body) = get(ok, vec![host(addr), bearer(TOKEN), format!("Origin: {origin}")]);
        assert_eq!((code, body.as_str()), (403, "{\"error\":\"a request a page makes is refused: the instance serves no page\"}"), "{origin}");
    }
    // A write a page posts as plain text, the token and all: refused by its origin before its
    // body.
    let (code, _, _) = raw(addr, "POST /api/opc/write HTTP/1.1", &[host(addr), bearer(TOKEN), "Origin: http://example.com".into()], Some("{}"));
    assert_eq!(code, 403);
    // The host is checked before the token: a stranger learns nothing of the token's form.
    assert_eq!(get(ok, vec![format!("Host: rebound.example:{port}")]).0, 403);
    drop(session);
}

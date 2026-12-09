//! A log's lines kept and served, matched or not (contract C-102): the last lines of each log, read
//! after a place or newest first, and streamed as they come, every line once and in its place's
//! order; through portal's own client over a real socket.

mod common;

use std::io::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::plant::*;
use serde_json::json;
use veredas_portal::peer::{PeerClient, PeerError, PeerLine, PeerLineEvent, PeerLineStream, SqlQuery};
use veredas_portal::session::{CaptureRuleConfig, Live, Session, SessionConfig};

struct Server {
    rt: tokio::runtime::Runtime,
    client: PeerClient,
}

fn serve(live: Arc<Live>) -> Server {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let listener = rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let app = veredas_portal::serve::router(Arc::clone(&live)).merge(veredas_portal::serve::sql_router(live));
    rt.spawn(async move { axum::serve(listener, app).await });
    Server { rt, client: PeerClient::new(addr) }
}

/// Two rules: the readings rule, and one reading an item alone.
fn session(log: &std::path::Path, kept: usize, bytes: usize) -> Session {
    session_holding(log, kept, bytes, 256)
}

fn session_holding(log: &std::path::Path, kept: usize, bytes: usize, batches: usize) -> Session {
    let mut cfg = SessionConfig::new("trail");
    cfg.logs.push(log_source("log", log));
    cfg.rules.push(readings_rule(None));
    cfg.rules.push(CaptureRuleConfig { name: "items".into(), pattern: r"item=(?P<item>\w+)".into(), scope: None, types: Default::default(), key: None });
    cfg.lines_kept = kept;
    cfg.line_bytes_kept = bytes;
    cfg.line_batches = batches;
    Session::start(cfg).unwrap()
}

/// Line `i` of the test's log: a reading (both rules), a stamped line no rule reads, or a line
/// with no stamp, in turn.
fn mixed(i: u32) -> String {
    match i % 3 {
        0 => stamped_line(i),
        1 => format!("2026-07-19 10:{:02}:{:02} noise {i}\n", i / 60, i % 60),
        _ => format!("plain {i}\n"),
    }
}

fn append(path: &std::path::Path, lines: impl IntoIterator<Item = String>) {
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
    for l in lines {
        f.write_all(l.as_bytes()).unwrap();
    }
    f.flush().unwrap();
}

fn expected(i: u32) -> (String, Option<i64>, Vec<String>) {
    let text = mixed(i).trim_end().to_string();
    match i % 3 {
        0 => (text, Some(stamp_ms(i)), vec!["readings".into(), "items".into()]),
        1 => (text, Some(stamp_ms(i)), vec![]),
        _ => (text, None, vec![]),
    }
}

fn seqs(lines: &[PeerLine]) -> Vec<u64> {
    lines.iter().map(|l| l.seq).collect()
}

#[test]
fn a_log_s_lines_are_kept_matched_or_not_and_read_after_a_place_or_newest() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("plant.log");
    std::fs::write(&log, "").unwrap();
    let session = session(&log, 50, 1 << 20);
    let live = session.live();
    let server = serve(Arc::clone(&live));
    let (rt, client) = (&server.rt, &server.client);
    // Nothing yet: no line kept, the next place 0.
    let empty = rt.block_on(client.log_lines("log", None, None)).unwrap();
    assert_eq!((empty.lines.len(), empty.first_seq, empty.next_seq, empty.source.as_str()), (0, 0, 0, "log"));

    let before = veredas_portal::now_unix_ms();
    append(&log, (0..30).map(mixed));
    assert!(wait(Duration::from_secs(15), || live.kept_lines("log", None, None).is_some_and(|k| k.next_seq == 30)));
    let after = veredas_portal::now_unix_ms();
    let all = rt.block_on(client.log_lines("log", None, None)).unwrap();
    assert_eq!((all.first_seq, all.next_seq), (0, 30));
    for (i, line) in all.lines.iter().enumerate() {
        let (text, stamp, rules) = expected(i as u32);
        assert_eq!((line.seq, &line.text, line.stamp_ms, &line.rules), (i as u64, &text, stamp, &rules), "line {i}");
        assert!(line.arrival_ms >= before && line.arrival_ms <= after, "{} not in {before}..{after}", line.arrival_ms);
    }
    // Only the matched lines are in the store; the trail holds all of them.
    let stored = rt.block_on(client.sql(&SqlQuery { sql: "SELECT count(*) FROM readings", ..SqlQuery::default() })).unwrap();
    assert_eq!(stored.rows, vec![vec![json!(10)]]);
    // After a place, oldest first and at most the limit; with no place, the newest.
    assert_eq!(seqs(&rt.block_on(client.log_lines("log", Some(3), Some(2))).unwrap().lines), vec![4, 5]);
    assert_eq!(seqs(&rt.block_on(client.log_lines("log", Some(27), None)).unwrap().lines), vec![28, 29]);
    assert!(rt.block_on(client.log_lines("log", Some(29), None)).unwrap().lines.is_empty());
    assert_eq!(seqs(&rt.block_on(client.log_lines("log", None, Some(3))).unwrap().lines), vec![27, 28, 29]);
    // Past its count, the oldest go: 50 kept of 130, the places running on.
    append(&log, (30..130).map(mixed));
    assert!(wait(Duration::from_secs(15), || live.kept_lines("log", None, None).is_some_and(|k| k.next_seq == 130)));
    let kept = rt.block_on(client.log_lines("log", None, None)).unwrap();
    assert_eq!((kept.first_seq, kept.next_seq, seqs(&kept.lines)), (80, 130, (80..130).collect::<Vec<u64>>()));
    assert_eq!(kept.lines[0].text, expected(80).0);
    // A place before the oldest kept gives what is kept.
    assert_eq!(seqs(&rt.block_on(client.log_lines("log", Some(10), Some(2))).unwrap().lines), vec![80, 81]);
    // A log the session does not have is refused by name, in process and on the wire.
    assert!(live.kept_lines("nope", None, None).is_none());
    assert!(matches!(rt.block_on(client.log_lines("nope", None, None)), Err(PeerError::Status { code: 404, text }) if text == "`nope` is no log of this session"));
    drop(session);
}

/// Reads a stream until the line before `end`, checking every line comes once in its place's
/// order, a lost count standing for the places it skips; the count of lines lost.
fn follow(rt: &tokio::runtime::Runtime, stream: &mut PeerLineStream, mut next: u64, end: u64) -> u64 {
    let mut lost = 0;
    let deadline = Instant::now() + Duration::from_secs(60);
    while next < end {
        assert!(Instant::now() < deadline, "the stream stopped at {next} of {end}");
        match rt.block_on(stream.next_lines()).unwrap() {
            PeerLineEvent::Lines(lines) => {
                assert!(!lines.is_empty());
                for l in lines {
                    assert_eq!(l.seq, next, "a line out of its place");
                    assert_eq!(l.text, expected(l.seq as u32).0);
                    next += 1;
                }
            }
            PeerLineEvent::Lost(n) => {
                assert!(n > 0);
                lost += n;
                next += n;
            }
        }
    }
    assert_eq!(next, end);
    lost
}

#[test]
fn a_log_s_line_stream_gives_its_kept_lines_then_every_new_line_once_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("plant.log");
    std::fs::write(&log, "").unwrap();
    let session = session(&log, 50, 1 << 20);
    let live = session.live();
    let server = serve(Arc::clone(&live));
    let (rt, client) = (&server.rt, &server.client);
    append(&log, (0..20).map(mixed));
    assert!(wait(Duration::from_secs(15), || live.kept_lines("log", None, None).is_some_and(|k| k.next_seq == 20)));

    // Opened: the kept lines first, as one event; then each new line once, in order.
    let mut stream = rt.block_on(client.log_stream("log", None)).unwrap();
    match rt.block_on(stream.next_lines()).unwrap() {
        PeerLineEvent::Lines(lines) => assert_eq!(seqs(&lines), (0..20).collect::<Vec<u64>>()),
        other => panic!("{other:?}"),
    }
    for chunk in 0..10 {
        append(&log, (20 + chunk * 4..24 + chunk * 4).map(mixed));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(follow(rt, &mut stream, 20, 60), 0);
    // After a place: the lines after it first.
    let mut from = rt.block_on(client.log_stream("log", Some(55))).unwrap();
    match rt.block_on(from.next_lines()).unwrap() {
        PeerLineEvent::Lines(lines) => assert_eq!(seqs(&lines), vec![56, 57, 58, 59]),
        other => panic!("{other:?}"),
    }
    // After a place the log has let go of (it keeps 10..60): the lines lost first, by count.
    let mut late = rt.block_on(client.log_stream("log", Some(3))).unwrap();
    assert_eq!(rt.block_on(late.next_lines()).unwrap(), PeerLineEvent::Lost(6));
    match rt.block_on(late.next_lines()).unwrap() {
        PeerLineEvent::Lines(lines) => assert_eq!(seqs(&lines), (10..60).collect::<Vec<u64>>()),
        other => panic!("{other:?}"),
    }
    // Every stream goes on with the next line.
    append(&log, [mixed(60)]);
    for s in [&mut stream, &mut from, &mut late] {
        assert_eq!(follow(rt, s, 60, 61), 0);
    }
    // A log the session does not have: the stream refused by name.
    assert!(matches!(rt.block_on(client.log_stream("nope", None)), Err(PeerError::Status { code: 404, .. })));
    drop(session);
}

/// A reader of a log's line stream whose socket holds 64 KiB, so the server's writes stop soon
/// after it stops reading: HTTP/1.0, the event stream's text unchunked to the connection's end.
#[cfg(target_os = "linux")]
fn small_reader(addr: std::net::SocketAddr, path: &str) -> std::net::TcpStream {
    use std::os::fd::FromRawFd;
    let std::net::SocketAddr::V4(v4) = addr else { panic!("{addr}") };
    // SAFETY: a socket made, sized and connected by the C calls themselves, its descriptor handed
    // to the stream that owns it from then on.
    let stream = unsafe {
        let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0);
        assert!(fd >= 0);
        let size: libc::c_int = 64 * 1024;
        assert_eq!(libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_RCVBUF, (&size as *const libc::c_int).cast(), std::mem::size_of::<libc::c_int>() as u32), 0);
        let sa = libc::sockaddr_in {
            sin_family: libc::AF_INET as libc::sa_family_t,
            sin_port: v4.port().to_be(),
            sin_addr: libc::in_addr { s_addr: u32::from(*v4.ip()).to_be() },
            sin_zero: [0; 8],
        };
        assert_eq!(libc::connect(fd, (&sa as *const libc::sockaddr_in).cast(), std::mem::size_of::<libc::sockaddr_in>() as u32), 0);
        std::net::TcpStream::from_raw_fd(fd)
    };
    let mut s = stream;
    s.write_all(format!("GET {path} HTTP/1.0\r\nHost: {addr}\r\n\r\n").as_bytes()).unwrap();
    s
}

#[cfg(target_os = "linux")]
#[test]
fn a_reader_that_falls_behind_is_filled_from_the_kept_lines_and_told_what_was_lost() {
    use std::io::Read;
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("plant.log");
    std::fs::write(&log, "").unwrap();
    // Long lines, few kept, four batches held: a reader that does not read falls past what its
    // socket holds and past the stream's batches, and the log lets go of lines it never read.
    let session = session_holding(&log, 200, 256 * 1024, 4);
    let live = session.live();
    let server = serve(Arc::clone(&live));
    let addr: std::net::SocketAddr = server.client.peer_addr().parse().unwrap();
    let mut reader = small_reader(addr, "/api/log/events?source=log");
    // One line a write, a pause between: many more batches than the stream holds, more text than
    // the sockets between hold.
    let pad = "x".repeat(32 * 1024);
    let long = |i: u32| format!("{} {pad}\n", mixed(i).trim_end());
    let total = 1_000u32;
    for i in 0..total {
        append(&log, [long(i)]);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(wait(Duration::from_secs(60), || live.kept_lines("log", None, None).is_some_and(|k| k.next_seq == total as u64)));
    // Read now: every line once in its place's order, or counted lost where it was.
    reader.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    let (mut text, mut buf) = (Vec::<u8>::new(), vec![0u8; 1 << 16]);
    let (mut next, mut lost, mut head_seen, mut scanned) = (0u64, 0u64, false, 0usize);
    let deadline = Instant::now() + Duration::from_secs(60);
    while next < total as u64 {
        assert!(Instant::now() < deadline, "the stream stopped at {next}");
        let n = reader.read(&mut buf).unwrap();
        assert!(n > 0, "the stream ended at {next}");
        text.extend_from_slice(&buf[..n]);
        if !head_seen {
            let Some(at) = text.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
            assert!(text.starts_with(b"HTTP/1."), "{}", String::from_utf8_lossy(&text[..at]));
            text.drain(..at + 4);
            head_seen = true;
        }
        // Each byte looked at once for the blank line that ends an event.
        while let Some(at) = text[scanned.saturating_sub(1)..].windows(2).position(|w| w == b"\n\n").map(|p| p + scanned.saturating_sub(1)) {
            scanned = 0;
            let block: Vec<u8> = text.drain(..at + 2).collect();
            let block = String::from_utf8(block).unwrap();
            let (mut kind, mut data) = ("", String::new());
            for line in block.lines() {
                if let Some(k) = line.strip_prefix("event: ") {
                    kind = k;
                } else if let Some(d) = line.strip_prefix("data: ") {
                    data.push_str(d);
                }
            }
            match kind {
                "lines" => {
                    let v: serde_json::Value = serde_json::from_str(&data).unwrap();
                    for l in v["lines"].as_array().unwrap() {
                        assert_eq!(l["seq"], json!(next), "a line out of its place");
                        assert_eq!(l["text"], json!(long(next as u32).trim_end()));
                        next += 1;
                    }
                }
                "lost" => {
                    let n: u64 = data.parse().unwrap();
                    assert!(n > 0);
                    lost += n;
                    next += n;
                }
                _ => {}
            }
        }
        scanned = text.len();
    }
    assert_eq!(next, total as u64);
    assert!(lost > 0, "the reader fell behind what the log keeps");
    drop(session);
}

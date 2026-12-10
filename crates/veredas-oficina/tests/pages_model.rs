//! Supervisão's pages as tabs (C-256), the model: the host's ready line read against its reference
//! (`docs/supervisao-plan.md`, "The ready line for a program (C-057)"), each page's address, and the
//! project's supervisão files listed.

use std::path::Path;

use veredas_oficina::pages::{Ready, Session, bound, fetch_sessions, page, reachable, read_ready, read_sessions, supervisao_files};

/// The reference's worked line, as `docs/supervisao-plan.md` writes it.
fn reference_line() -> String {
    let doc = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/supervisao-plan.md")).expect("the reference");
    let section = doc.split("## The ready line for a program (C-057)").nth(1).expect("its section");
    section.split("```json\n").nth(1).and_then(|b| b.split("\n```").next()).expect("its JSON block").to_string()
}

#[test]
fn the_reference_s_line_is_read_whole() {
    assert_eq!(
        read_ready(&reference_line()),
        Ok(Ready { address: "http://127.0.0.1:8902/".into(), sessions: vec![Session { name: "loop".into(), title: "The loop".into(), path: "/s/loop/".into() }] })
    );
}

#[test]
fn another_format_or_version_is_refused_by_name() {
    let line = reference_line();
    assert_eq!(
        read_ready(&line.replace("\"version\":1", "\"version\":2")),
        Err("`veredas-supervisao-ready` version 2 is not `veredas-supervisao-ready` version 1: this Oficina reads that one alone".into())
    );
    assert_eq!(
        read_ready(&line.replace("veredas-supervisao-ready", "veredas-other")),
        Err("`veredas-other` version 1 is not `veredas-supervisao-ready` version 1: this Oficina reads that one alone".into())
    );
    assert_eq!(
        read_ready(r#"{"address":"http://127.0.0.1:1/","sessions":[]}"#),
        Err("the ready line states no `format` and `version` (this Oficina reads `veredas-supervisao-ready` version 1)".into())
    );
    assert_eq!(
        read_ready(r#"{"format":"veredas-supervisao-ready","version":"1","address":"http://127.0.0.1:1/","sessions":[]}"#),
        Err("the ready line states no `format` and `version` (this Oficina reads `veredas-supervisao-ready` version 1)".into())
    );
}

#[test]
fn a_line_out_of_the_reference_s_shape_is_refused_with_its_reason() {
    let head = r#"{"format":"veredas-supervisao-ready","version":1,"#;
    assert!(read_ready("serving on http://127.0.0.1:8902/").unwrap_err().starts_with("the ready line is no JSON: "));
    assert_eq!(read_ready("[1]"), Err("the ready line is no JSON object".into()));
    assert_eq!(read_ready(&format!(r#"{head}"sessions":[]}}"#)), Err("no text `address` in the ready line".into()));
    assert_eq!(read_ready(&format!(r#"{head}"address":"https://127.0.0.1:1/","sessions":[]}}"#)), Err("the address https://127.0.0.1:1/ is not `http://<address>:<port>/`".into()));
    assert_eq!(read_ready(&format!(r#"{head}"address":"http://127.0.0.1:1","sessions":[]}}"#)), Err("the address http://127.0.0.1:1 is not `http://<address>:<port>/`".into()));
    assert_eq!(read_ready(&format!(r#"{head}"address":"http://127.0.0.1:1/s/","sessions":[]}}"#)), Err("the address http://127.0.0.1:1/s/ is not `http://<address>:<port>/`".into()));
    // An address needs its port, a number a port takes, after a name.
    for address in ["http://localhost/", "http://127.0.0.1:99999/", "http://127.0.0.1:x/", "http://:80/", "http://[::1]/"] {
        assert_eq!(read_ready(&format!(r#"{head}"address":"{address}","sessions":[]}}"#)), Err(format!("the address {address} is not `http://<address>:<port>/`")), "{address}");
    }
    assert_eq!(read_ready(&format!(r#"{head}"address":"http://127.0.0.1:1/"}}"#)), Err("no list `sessions` in the ready line".into()));
    assert_eq!(
        read_ready(&format!(r#"{head}"address":"http://127.0.0.1:1/","sessions":[{{"name":"a","title":"A","path":"/s/a/"}},{{"name":"b","path":"/s/b/"}}]}}"#)),
        Err("no text `title` in the ready line's session 2".into())
    );
    assert_eq!(
        read_ready(&format!(r#"{head}"address":"http://127.0.0.1:1/","sessions":[{{"name":"a","title":"A","path":"/s/b/"}}]}}"#)),
        Err("the ready line's session 1: its path /s/b/ is not `/s/a/`".into())
    );
}

#[test]
fn an_ipv6_address_a_title_escaped_no_session_and_keys_unnamed_are_read() {
    let r = read_ready(r#"{"format":"veredas-supervisao-ready","version":1,"address":"http://[::1]:40123/","sessions":[{"name":"q","title":"The \"quoted\"\nloop","path":"/s/q/","extra":1}],"later":true}"#).expect("read");
    assert_eq!(r, Ready { address: "http://[::1]:40123/".into(), sessions: vec![Session { name: "q".into(), title: "The \"quoted\"\nloop".into(), path: "/s/q/".into() }] });
    let none = read_ready(r#"{"format":"veredas-supervisao-ready","version":1,"address":"http://127.0.0.1:1/","sessions":[]}"#).expect("read");
    assert!(none.sessions.is_empty());
}

#[test]
fn a_page_s_address_is_the_host_s_the_session_s_path_and_a_view() {
    assert_eq!(page("http://127.0.0.1:8902/", "/s/loop/", None), "http://127.0.0.1:8902/s/loop/");
    assert_eq!(page("http://127.0.0.1:8902/", "/s/loop/", Some("tables")), "http://127.0.0.1:8902/s/loop/#tables");
    assert_eq!(page("http://[::1]:1/", "/s/q/", Some("alarms")), "http://[::1]:1/s/q/#alarms");
}

#[test]
fn a_host_bound_unspecified_is_reached_at_the_loopback() {
    assert_eq!(reachable("http://0.0.0.0:8902/"), "http://127.0.0.1:8902/");
    assert_eq!(reachable("http://[::]:8902/"), "http://[::1]:8902/");
    assert_eq!(reachable("http://192.168.1.20:8902/"), "http://192.168.1.20:8902/");
    assert_eq!(reachable("http://0.0.0.01:8902/"), "http://0.0.0.01:8902/", "only the unspecified address itself");
    assert_eq!(page("http://0.0.0.0:8902/", "/s/loop/", Some("series")), "http://127.0.0.1:8902/s/loop/#series");
    assert_eq!(page("http://[::]:1/", "/s/q/", None), "http://[::1]:1/s/q/");
}

#[test]
fn the_project_s_supervisao_files_are_listed_by_their_stamp() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder");
    let d = dir.path();
    let stamp = "format = \"veredas-supervisao\"\nversion = 1\n";
    std::fs::write(d.join("supervisao.toml"), format!("{stamp}bind = \"127.0.0.1:0\"\n")).expect("written");
    std::fs::create_dir_all(d.join("site/inner")).expect("folders");
    // Read whole by core's header reader, as the tree reads it: a comment and a byte-order mark
    // before the stamp read past, a file that does not parse naming no stamp (the tree says why).
    std::fs::write(d.join("site/inner/marked.toml"), format!("\u{feff}# the hall's host\n\n{stamp}bind = \"0.0.0.0:8902\"\n")).expect("written");
    std::fs::write(d.join("site/broken.toml"), format!("{stamp}bind = = 1\n")).expect("written");
    std::fs::write(d.join("project.toml"), "format = \"veredas-project\"\nversion = 1\nname = \"p\"\n").expect("written");
    std::fs::write(d.join("supervisao.txt"), stamp).expect("written");
    std::fs::write(d.join("unstamped.toml"), "bind = \"127.0.0.1:0\"\n").expect("written");
    for skipped in ["runs/T/0001", ".hidden"] {
        std::fs::create_dir_all(d.join(skipped)).expect("a folder");
        std::fs::write(d.join(skipped).join("supervisao.toml"), stamp).expect("written");
    }
    assert_eq!(supervisao_files(d), ["site/inner/marked.toml", "supervisao.toml"]);
}

#[test]
fn a_file_s_bound_address_is_read_and_a_port_the_system_chooses_is_none() {
    let file = |bind: &str| format!("format = \"veredas-supervisao\"\nversion = 1\n{bind}\n\n[[session]]\nname = \"loop\"\n");
    assert_eq!(bound(&file("bind = \"127.0.0.1:8902\"")), Some("http://127.0.0.1:8902/".into()));
    assert_eq!(bound(&file("bind = \"0.0.0.0:8902\"")), Some("http://0.0.0.0:8902/".into()));
    assert_eq!(bound(&file("bind = \"[::]:8902\"")), Some("http://[::]:8902/".into()));
    assert_eq!(bound(&file("bind = \"127.0.0.1:0\"")), None, "a port the system chooses");
    assert_eq!(bound(&file("bind = 8902")), None);
    assert_eq!(bound(&file("")), None);
    assert_eq!(bound("bind = = 1"), None);
}

#[test]
fn a_host_s_sessions_answer_is_read_as_its_ready_line_s_list() {
    assert_eq!(
        read_sessions(r#"{"sessions":[{"name":"loop","title":"The loop","path":"/s/loop/"}]}"#),
        Ok(vec![Session { name: "loop".into(), title: "The loop".into(), path: "/s/loop/".into() }])
    );
    assert_eq!(read_sessions(r#"{"list":[]}"#), Err("no list `sessions` in its answer".into()));
    assert_eq!(read_sessions(r#"{"sessions":[{"name":"a","title":"A","path":"/s/b/"}]}"#), Err("its answer's session 1: its path /s/b/ is not `/s/a/`".into()));
    assert!(read_sessions("<html>").unwrap_err().starts_with("its sessions' list is no JSON: "));
}

/// A one-request server on the loopback answering `answer`; its address and what it was asked.
fn serve_once(answer: &'static str) -> (String, std::thread::JoinHandle<String>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = format!("http://{}/", listener.local_addr().expect("its address"));
    let asked = std::thread::spawn(move || {
        let (mut c, _) = listener.accept().expect("a request");
        let mut buf = [0u8; 1024];
        let n = c.read(&mut buf).expect("read");
        c.write_all(answer.as_bytes()).expect("answered");
        String::from_utf8_lossy(&buf[..n]).into_owned()
    });
    (address, asked)
}

#[test]
fn a_host_already_serving_is_asked_for_its_sessions_and_any_other_answer_refused() {
    let (address, asked) = serve_once("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 66\r\n\r\n{\"sessions\":[{\"name\":\"loop\",\"title\":\"The loop\",\"path\":\"/s/loop/\"}]}");
    assert_eq!(fetch_sessions(&address), Ok(vec![Session { name: "loop".into(), title: "The loop".into(), path: "/s/loop/".into() }]));
    let request = asked.join().expect("the server");
    assert!(request.starts_with("GET /api/sessions HTTP/1.0\r\n"), "{request}");
    let (address, _) = serve_once("HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n");
    assert_eq!(fetch_sessions(&address), Err(format!("{address}api/sessions answered `HTTP/1.1 404 Not Found`")));
    let (address, _) = serve_once("SSH-2.0-OpenSSH\r\n");
    assert_eq!(fetch_sessions(&address), Err(format!("{address} answered no HTTP")));
    let gone = std::net::TcpListener::bind("127.0.0.1:0").expect("a port").local_addr().expect("its address");
    let address = format!("http://{gone}/");
    assert!(fetch_sessions(&address).unwrap_err().starts_with(&format!("nothing answers at {address}: ")));
    // An unspecified address is asked at the loopback.
    let (address, asked) = serve_once("HTTP/1.0 200 OK\r\n\r\n{\"sessions\":[]}");
    let unspecified = address.replace("127.0.0.1", "0.0.0.0");
    assert_eq!(fetch_sessions(&unspecified), Ok(vec![]));
    assert!(asked.join().expect("the server").contains("Host: 127.0.0.1:"));
}

#[cfg(unix)]
#[test]
fn no_link_is_followed_as_the_tree_follows_none() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder");
    let outside = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("a folder outside");
    let d = dir.path();
    let stamp = "format = \"veredas-supervisao\"\nversion = 1\nbind = \"127.0.0.1:0\"\n";
    std::fs::write(d.join("supervisao.toml"), stamp).expect("written");
    std::fs::write(outside.path().join("elsewhere.toml"), stamp).expect("written");
    // A link back to the folder itself, one to a folder outside it, one to a file in it.
    std::os::unix::fs::symlink(".", d.join("loop")).expect("a loop");
    std::os::unix::fs::symlink(outside.path(), d.join("out")).expect("a link out");
    std::os::unix::fs::symlink("supervisao.toml", d.join("again.toml")).expect("a link to a file");
    assert_eq!(supervisao_files(d), ["supervisao.toml"]);
}

#[test]
fn a_host_answering_slowly_is_given_two_seconds_for_its_whole_answer() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = format!("http://{}/", listener.local_addr().expect("its address"));
    // A whole answer, a byte every 300 ms: within any one read's two seconds, never within two in all.
    std::thread::spawn(move || {
        let (mut c, _) = listener.accept().expect("a request");
        let mut buf = [0u8; 1024];
        let _ = c.read(&mut buf);
        for b in "HTTP/1.0 200 OK\r\n\r\n{\"sessions\":[]}".bytes() {
            if c.write_all(&[b]).is_err() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    });
    let asked = std::time::Instant::now();
    assert_eq!(fetch_sessions(&address), Err(format!("{address} did not answer within two seconds")));
    assert!(asked.elapsed() < std::time::Duration::from_millis(2600), "{:?}", asked.elapsed());
}

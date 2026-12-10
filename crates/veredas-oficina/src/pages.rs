//! Supervisão's pages as the window's tabs (C-256): the project's supervisão files, the line
//! supervisão's host writes for a program once it serves (`veredas-supervisao-ready` 1,
//! `docs/supervisao-plan.md`, "The ready line for a program (C-057)"), and the address of each
//! session's page and of its views. The host is supervisão's executable; nothing of supervisão's is
//! linked (L5).

use std::path::Path;

use serde_json::Value;

/// The ready line's format and the one version this Oficina reads.
pub const READY: &str = "veredas-supervisao-ready";
pub const READY_VERSION: u64 = 1;

/// The format a supervisão file states.
pub const SUPERVISAO: &str = "veredas-supervisao";

/// A session the host serves: its name, its binding's title, its page's path (`/s/<name>/`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub name: String,
    pub title: String,
    pub path: String,
}

/// What the host's ready line says: where it serves (`http://<address>:<port>/`) and its sessions,
/// in its file's order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ready {
    pub address: String,
    pub sessions: Vec<Session>,
}

/// A session's views as its page serves them, each its fragment and the word the pane shows; its
/// dashboards are listed by the page's own bar (they come from the binding file, supervisão's).
pub const VIEWS: &[(&str, &str)] = &[("layout", "Layout"), ("tables", "Tables"), ("series", "Series"), ("alarms", "Alarms")];

fn text(v: &Value, key: &str, what: &str) -> Result<String, String> {
    v.get(key).and_then(Value::as_str).map(str::to_string).ok_or_else(|| format!("no text `{key}` in {what}"))
}

/// The host's ready line read: refused when it is no JSON object, states another format or
/// version, or holds an address or a session out of the reference's shape. Keys the reference does
/// not name are not read.
pub fn read_ready(line: &str) -> Result<Ready, String> {
    let v: Value = serde_json::from_str(line.trim()).map_err(|e| format!("the ready line is no JSON: {e}"))?;
    if !v.is_object() {
        return Err("the ready line is no JSON object".to_string());
    }
    match (v.get("format").and_then(Value::as_str), v.get("version").and_then(Value::as_u64)) {
        (Some(READY), Some(READY_VERSION)) => {}
        (Some(f), Some(n)) => return Err(format!("`{f}` version {n} is not `{READY}` version {READY_VERSION}: this Oficina reads that one alone")),
        _ => return Err(format!("the ready line states no `format` and `version` (this Oficina reads `{READY}` version {READY_VERSION})")),
    }
    let address = text(&v, "address", "the ready line")?;
    let shape = || format!("the address {address} is not `http://<address>:<port>/`");
    let host = address.strip_prefix("http://").and_then(|r| r.strip_suffix('/')).ok_or_else(shape)?;
    let (name, port) = host.rsplit_once(':').ok_or_else(shape)?;
    if name.is_empty() || name.contains('/') || port.parse::<u16>().is_err() {
        return Err(shape());
    }
    let list = v.get("sessions").and_then(Value::as_array).ok_or("no list `sessions` in the ready line")?;
    Ok(Ready { address, sessions: sessions_of(list, "the ready line")? })
}

/// Each session of a host's list (its ready line's, or its `/api/sessions` answer's): a text
/// `name`, `title` and `path`, the path `/s/<name>/`.
fn sessions_of(list: &[Value], owner: &str) -> Result<Vec<Session>, String> {
    let mut sessions = Vec::with_capacity(list.len());
    for (i, s) in list.iter().enumerate() {
        let what = format!("{owner}'s session {}", i + 1);
        let session = Session { name: text(s, "name", &what)?, title: text(s, "title", &what)?, path: text(s, "path", &what)? };
        if session.path != format!("/s/{}/", session.name) {
            return Err(format!("{what}: its path {} is not `/s/{}/`", session.path, session.name));
        }
        sessions.push(session);
    }
    Ok(sessions)
}

/// Where a supervisão file binds its host (its top-level `bind`, `<address>:<port>`), written as a
/// program reads an address (`http://<address>:<port>/`); none for a file that does not parse,
/// binds no text, or binds a port the system chooses (`0`), which no host already serves.
pub fn bound(file: &str) -> Option<String> {
    let doc: toml_edit::DocumentMut = file.parse().ok()?;
    let bind = doc.get("bind")?.as_str()?.trim().to_string();
    let (_, port) = bind.rsplit_once(':')?;
    match port.parse::<u16>() {
        Ok(p) if p > 0 => Some(format!("http://{bind}/")),
        _ => None,
    }
}

/// The sessions a host answers at `/api/sessions` (`{"sessions": [{"name", "title", "path"}]}`,
/// the list its ready line holds), refused out of that shape.
pub fn read_sessions(body: &str) -> Result<Vec<Session>, String> {
    let v: Value = serde_json::from_str(body.trim()).map_err(|e| format!("its sessions' list is no JSON: {e}"))?;
    let list = v.get("sessions").and_then(Value::as_array).ok_or("no list `sessions` in its answer")?;
    sessions_of(list, "its answer")
}

/// Ask the host at `address` (reached as [`reachable`] says) for its sessions: one HTTP request,
/// `GET /api/sessions`, within two seconds to connect and two more for its whole answer. Why not, when nothing
/// answers there, it answers another status, or its answer is out of shape.
pub fn fetch_sessions(address: &str) -> Result<Vec<Session>, String> {
    use std::io::{Read, Write};
    use std::net::ToSocketAddrs;
    let at = reachable(address);
    let host = at.strip_prefix("http://").and_then(|r| r.strip_suffix('/')).ok_or_else(|| format!("{address} is not `http://<address>:<port>/`"))?;
    let addr = host.to_socket_addrs().map_err(|e| format!("{host}: {e}"))?.next().ok_or_else(|| format!("{host}: no address"))?;
    let limit = std::time::Duration::from_secs(2);
    let mut stream = std::net::TcpStream::connect_timeout(&addr, limit).map_err(|e| format!("nothing answers at {at}: {e}"))?;
    stream.set_write_timeout(Some(limit)).map_err(|e| e.to_string())?;
    stream.write_all(format!("GET /api/sessions HTTP/1.0\r\nHost: {host}\r\nConnection: close\r\n\r\n").as_bytes()).map_err(|e| format!("{at}: {e}"))?;
    // One deadline for the whole answer, each read given what is left of it; a megabyte at most.
    let until = std::time::Instant::now() + limit;
    let mut answer = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let left = until.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return Err(format!("{at} did not answer within two seconds"));
        }
        stream.set_read_timeout(Some(left)).map_err(|e| e.to_string())?;
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) if answer.len() + n <= 1 << 20 => answer.extend_from_slice(&chunk[..n]),
            Ok(_) => return Err(format!("{at} answered more than a megabyte")),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return Err(format!("{at} did not answer within two seconds")),
            Err(e) => return Err(format!("{at}: {e}")),
        }
    }
    let answer = String::from_utf8_lossy(&answer);
    let (head, body) = answer.split_once("\r\n\r\n").ok_or_else(|| format!("{at} answered no HTTP"))?;
    let status = head.lines().next().unwrap_or("");
    if status.split_whitespace().nth(1) != Some("200") {
        return Err(format!("{at}api/sessions answered `{status}`"));
    }
    read_sessions(body)
}

/// Where a program reaches the host: its address as its line writes it, but an address bound
/// unspecified (`0.0.0.0`, `[::]`), written so by the host, reached at the loopback (`127.0.0.1`,
/// `[::1]`), as C-057's reference asks of a program.
pub fn reachable(address: &str) -> String {
    for (unspecified, loopback) in [("http://0.0.0.0:", "http://127.0.0.1:"), ("http://[::]:", "http://[::1]:")] {
        if let Some(rest) = address.strip_prefix(unspecified) {
            return format!("{loopback}{rest}");
        }
    }
    address.to_string()
}

/// The address of a session's page: where the host is reached ([`reachable`]), the session's
/// path, and the view's fragment when one is named.
pub fn page(address: &str, path: &str, view: Option<&str>) -> String {
    let base = format!("{}{}", reachable(address).trim_end_matches('/'), path);
    match view {
        Some(v) => format!("{base}#{v}"),
        None => base,
    }
}

/// The supervisão files under `folder` (TOML files stamped `veredas-supervisao`, read whole by core's
/// one header reader as the tree reads them, C-045), by their paths from it, in name order; a run's
/// folder (`runs/`) and hidden folders are not read, and no link is followed (a folder's or a
/// file's), as the tree follows none. A file that does not parse names no stamp: the tree says why.
pub fn supervisao_files(folder: &Path) -> Vec<String> {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.filter_map(Result::ok) {
            let path = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            // The entry's own kind, a link not followed.
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                if !name.starts_with('.') && name != "runs" {
                    walk(&path, base, out);
                }
            } else if path.extension().is_some_and(|x| x == "toml")
                && std::fs::read_to_string(&path).ok().and_then(|t| veredas_core::schema::stamp(&t, "a TOML file").ok()).is_some_and(|s| s.format == SUPERVISAO)
                && let Ok(rel) = path.strip_prefix(base)
            {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(folder, folder, &mut out);
    out.sort();
    out
}

//! C-049, the sources' half: the host's routes and statuses read against portal's sources, with no
//! host and no browser, so the gate of every member whose change can move them (portal's among
//! them) runs it: portal's `serve::router` exactly the pass-through's list (`host::PASSED`), every
//! route of both sources declared by a literal path, every status either handler writes known and
//! either reached by a request of `host::` or named as the `nosniff` check's alone. The browser
//! half, `host::`, drives the host with what these readings give.

/// Portal's routes as its sources declare them, split where the host takes them: those of
/// `serve::router`, which the host nests under each session's `/portal`, and every other route
/// declared in any of portal's sources (its instance's own: the SQL route in `serve.rs`, its about,
/// members' and arming routes in `instance.rs`, and whatever a file of it comes to declare), which
/// the host never nests. Every `.route(` of portal's names its path as a literal, so none escapes
/// this reading.
pub(crate) fn portal_routes() -> Routes {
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
pub(crate) type Routes = (Vec<(String, String)>, Vec<(String, String)>);

/// The host's routes as its source declares them, split where it does: those at the root
/// (declared before its loop over the sessions) and each session's own (declared in it).
pub(crate) fn host_routes() -> Routes {
    let text = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/host.rs")).unwrap();
    let at = text.find("for app in apps").expect("the host's loop over its sessions");
    (routes_in(&text[..at], "src/host.rs"), routes_in(&text[at..], "src/host.rs"))
}

/// The routes a source declares, `(method, path)` in order, a path parameter read as `0`.
pub(crate) fn routes_in(text: &str, file: &str) -> Vec<(String, String)> {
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

/// Every status the host's and portal's handlers write, by name and by a write's refusal's code.
pub(crate) fn statuses_written() -> std::collections::BTreeSet<u16> {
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
    written
}

#[test]
fn portal_s_router_is_the_pass_through_s_list_and_every_status_written_is_known() {
    // Every route the routers declare, read from their own source so none is left out (`host::`
    // asks each where it answers and where it does not).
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
    let (portal, _) = portal_routes();
    // The host passes portal's session interface through, its `router`'s routes exactly, by method
    // and path, and nothing else of the instance's.
    let passed: std::collections::BTreeSet<(String, String)> = veredas_supervisao::host::PASSED.iter().map(|(m, p)| (m.to_string(), p.to_string())).collect();
    assert_eq!(passed, portal.iter().cloned().collect::<std::collections::BTreeSet<_>>(), "the routes passed through, portal's router's");
    assert!(["/events", "/api/session", "/api/opc/write"].iter().all(|p| portal.iter().any(|(_, q)| q == p)) && portal.iter().any(|(m, _)| m == "POST"), "{portal:?}");
    // Reached by a request of `host::` (200, 400, 403, 404 and 405 by `answered`; 413, 502
    // and 503, passed through from the instance, and the host's own 413 and 502, the 502 by
    // `an_instance_that_does_not_answer_...`), or by the middleware's check alone: a store
    // or a computation failing (500), a write the plant may have seen (504), and the instance's
    // token refused (401), which the host never answers (its client carries the token).
    const REACHED: [u16; 8] = [200, 400, 403, 404, 405, 413, 502, 503];
    const BY_THE_CHECK_ALONE: [u16; 3] = [401, 500, 504];
    let written = statuses_written();
    assert!(written.contains(&504) && written.contains(&413), "{written:?}");
    for code in &written {
        assert!(REACHED.contains(code) != BY_THE_CHECK_ALONE.contains(code), "{code}: reached here or named as the check's alone, and not both");
    }
}

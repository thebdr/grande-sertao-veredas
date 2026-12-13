//! C-053, the sources' half: what the Tables and Series views ask of portal and the statuses a read
//! of theirs is refused with, read from portal's sources with no host and no browser, so the gate
//! of every member whose change can move them (portal's among them) runs it. The browser half,
//! `tables::`, drives the page with what these readings give: each read refused with every status
//! read here, each request's parameters among those portal's query structs read.

use std::collections::BTreeSet;

/// Every status a read of a view is refused with, by the source of what answers it: portal's
/// store's refusals (`store_err` and `query_failed` in its `serve.rs`: an unknown table, a walk asked otherwise than
/// portal takes one, every other)
/// and the host's own fallback (`not_found` in `host.rs`), each its `StatusCode` read.
pub(crate) fn refusal_statuses() -> std::collections::BTreeSet<u16> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let serve = std::fs::read_to_string(root.join("../veredas-portal/src/serve.rs")).unwrap();
    let host = std::fs::read_to_string(root.join("src/host.rs")).unwrap();
    let body = |src: &str, f: &str| src.split_once(&format!("fn {f}(")).and_then(|(_, r)| r.split_once("\n}\n")).map(|(b, _)| b.to_string()).unwrap_or_else(|| panic!("no fn {f}"));
    let mut out = std::collections::BTreeSet::new();
    for b in [body(&serve, "store_err"), body(&serve, "query_failed"), body(&host, "not_found")] {
        for (at, _) in b.match_indices("StatusCode::") {
            let name: String = b[at + "StatusCode::".len()..].chars().take_while(|c| c.is_ascii_uppercase() || *c == '_').collect();
            out.insert(match name.as_str() { "BAD_REQUEST" => 400, "NOT_FOUND" => 404, "INTERNAL_SERVER_ERROR" => 500, other => panic!("a refusal of a status this test has no code for: {other}") });
        }
    }
    out
}

/// The fields of one of portal's query structs (`TableDataParams`, `SeriesDataParams`), read off its
/// `serve.rs`: the parameters its route reads.
pub(crate) fn query_fields(name: &str) -> BTreeSet<String> {
    let serve = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../veredas-portal/src/serve.rs")).unwrap();
    let at = serve.find(&format!("pub struct {name} {{")).unwrap_or_else(|| panic!("{name}"));
    let body = &serve[at..at + serve[at..].find('}').unwrap()];
    body.lines().filter_map(|l| l.trim().strip_prefix("pub ")?.split_once(':').map(|(f, _)| f.trim().to_string())).filter(|f| !f.starts_with("struct")).collect()
}

#[test]
fn the_views_ask_portal_what_its_routes_read_and_know_every_status_a_read_is_refused_with() {
    // A store's refusal: an unknown table (404), a walk asked otherwise than portal takes one (400:
    // a cursor named in part or beside an offset, or over a view or the samples; the views ask
    // none), every other (500); the host's own fallback (404).
    assert_eq!(refusal_statuses(), [400, 404, 500].into_iter().collect(), "the statuses a read is refused with");
    // What the views ask, each a parameter portal's route reads: a page of rows (the table, fifty,
    // an offset, the window's end) and a window (the series whole, its span, 600 points).
    let set = |ks: &[&str]| ks.iter().map(|k| k.to_string()).collect::<BTreeSet<String>>();
    let (rows, windows) = (query_fields("TableDataParams"), query_fields("SeriesDataParams"));
    assert!(set(&["limit", "name", "offset", "to"]).is_subset(&rows), "{rows:?}");
    assert!(set(&["from", "points", "series", "source", "to"]).is_subset(&windows), "{windows:?}");
}

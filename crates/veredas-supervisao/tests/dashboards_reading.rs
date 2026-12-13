//! C-052, the sources' half: the instance's refusal of a query that did not complete, read from
//! portal's sources with no host and no browser, so the gate of every member whose change can move
//! it (portal's among them) runs it. The browser half, `dashboards::`, holds a panel refused by the
//! instance to these words (Q130's time of day, until portal reads it).

/// Portal's refusal of a query that did not complete, word for word as its `serve.rs` writes it
/// (`query_failed`).
pub(crate) fn query_failed() -> String {
    let serve = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../veredas-portal/src/serve.rs")).unwrap();
    let failed = &serve[serve.find("fn query_failed()").expect("portal's refusal of a query that did not complete")..];
    let body = &failed[..failed.find("\n}\n").expect("its end")];
    assert_eq!(body.matches('"').count(), 2, "one literal: {body}");
    body[body.find('"').unwrap() + 1..].split('"').next().unwrap().to_string()
}

#[test]
fn portal_s_refusal_of_a_query_is_read_from_its_source() {
    let failed = query_failed();
    assert!(!failed.is_empty() && !failed.contains('\n'), "{failed:?}");
}

//! The engine a build links is the version the lock names (contract C-104): a development build may
//! link the engine as a shared library built once per machine (`dev/engine-shared.sh`), and one
//! built for another version than the lock's would run the new crate against an old engine. The
//! engine's own version is read and compared with the locked crate's.

use std::path::Path;
use std::time::Duration;

use veredas_portal::store::{DuckStore, Residency};

/// The engine release a `libduckdb-sys` version stands for: `1.MMmmpp.x` is the engine's
/// `vM.m.p` (1.10504.0 is v1.5.4).
fn engine_release(crate_version: &str) -> String {
    let n: u32 = crate_version.split('.').nth(1).and_then(|m| m.parse().ok()).unwrap_or_else(|| panic!("`{crate_version}` is no libduckdb-sys version"));
    format!("v{}.{}.{}", n / 10_000, n / 100 % 100, n % 100)
}

#[test]
fn the_engine_linked_is_the_release_the_lock_names() {
    assert_eq!(engine_release("1.10504.0"), "v1.5.4");
    assert_eq!(engine_release("1.20013.2"), "v2.0.13");
    let lock = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock")).unwrap();
    let mut lines = lock.lines();
    let locked = loop {
        match lines.next() {
            Some("name = \"libduckdb-sys\"") => break lines.next().and_then(|v| v.strip_prefix("version = \"")).and_then(|v| v.strip_suffix('"')).unwrap().to_string(),
            Some(_) => continue,
            None => panic!("no libduckdb-sys in the lock"),
        }
    };
    let store = DuckStore::open(&Residency::Ram, &[], &[]).unwrap();
    let page = store.query_sql("SELECT library_version FROM pragma_version()", 1, 0, Duration::from_secs(10)).unwrap();
    let linked = page.rows[0][0].as_str().unwrap().to_string();
    assert_eq!(linked, engine_release(&locked), "the engine linked is not the release the lock names ({locked}): a shared engine of another version? Run crates/veredas-portal/dev/engine-shared.sh");
}

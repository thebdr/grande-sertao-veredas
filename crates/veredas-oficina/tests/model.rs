//! Oficina's model tests as one program, each file where it always was: a module named as its
//! program was (`tree_model::a_…`). No Qt and no window: built in every build of the crate. The
//! window's tests are the other program, `window`, which needs the driver (`.zen/practice.md`,
//! "Builds", "A crate's tests are one program, its test files left in place").

mod document_model;
mod form_model;
mod formats_model;
mod pages_model;
mod record_model;
mod records_model;
mod rules_model;
mod run_model;
mod search_model;
mod session_model;
mod store_model;
mod trail_model;
mod tree_model;

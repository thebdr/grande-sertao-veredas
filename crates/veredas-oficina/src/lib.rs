//! Oficina, the workshop of Veredas 2 (docs/oficina-plan.md): the one native application through
//! which a person sets up, programs, monitors and commissions every component.
//!
//! What the interface shows is computed here, in Rust, with no Qt: the model builds on any machine
//! the suite builds on.
//! - [`tree`]: a project folder as the tree the workbench shows, read lazily, one folder at a time,
//!   each TOML file named by its stamp through core's one header reader.
//! - [`formats`]: which component reads each `veredas-*` format.
//! - [`document`]: one file as the editor's document, a TOML file's form and text two views of it.
//! - [`form`]: the form shaped by a format's description (core's model, from `schemas/`, embedded).
//! - [`trail`]: log trailing's lines, held in arrival order across sources, followed, filtered,
//!   copied.
//! - [`session`]: how session control and health words what the project's portal instance says.
//! - [`run`]: a test run and its report, as comissionador's executable prints them for a program.
//! - [`pages`]: supervisão's pages as tabs, the host's ready line read and each page's address.
//! - [`record`]: a kept run's record read in full and what its document says, drawn as PDF.
//! - [`search`]: grep over logs at rest: the rows a search finds, its totals and end, its copy.
//! - [`explorer`]: the store's explorer: a cell of portal's rows drawn and written as CSV.
//! - [`rules`]: the capture-rule tester: the lines a rule is tried on and what each yielded, said.
//!
//! The window is behind the `shell` feature: Qt Quick, its logic in Rust through the cxx-qt bridge,
//! and the one seam between them, a private module nothing else names ("One seam for the bridge").
//! [`run`] starts it.

pub mod document;
pub mod explorer;
pub mod form;
pub mod formats;
pub mod pages;
pub mod record;
pub mod rules;
pub mod run;
pub mod search;
pub mod session;
pub mod trail;
pub mod tree;

#[cfg(feature = "shell")]
mod shell;

#[cfg(feature = "shell")]
pub use shell::run;

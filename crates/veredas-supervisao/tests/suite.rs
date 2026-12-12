//! Supervisão's tests as one program (the practice file, "A crate's tests are one program"): cargo
//! finds no test target of its own (`autotests = false`), and this root declares each file directly
//! in `tests/` as a module of its name, one a clause, and the shared helpers once (`common`, which
//! each file reaches by `use crate::common;`). A crate root's `mod x;` reads `tests/x.rs`, so no file
//! moved and no module is read by `path` (C-047). One program links the crate's dependency tree once,
//! where a program a file linked it again for each.

mod common;
mod component;
mod dashboards;
mod description;
mod feed;
mod files;
mod host;
mod layout;
mod long_run;
mod reading;
mod ready;
mod tables;
mod writes;

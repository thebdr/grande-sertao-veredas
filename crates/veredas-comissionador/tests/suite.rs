//! Comissionador's tests as one program, each file where it always was: a module named as its
//! program was (`instance::a_run_…`), the shared helpers once (`.zen/practice.md`, "Builds", "A
//! crate's tests are one program, its test files left in place").

#[path = "common/mod.rs"]
mod common;

#[path = "component.rs"]
mod component;
#[path = "conveyor.rs"]
mod conveyor;
#[path = "events.rs"]
mod events;
#[path = "executable.rs"]
mod executable;
#[path = "grammar.rs"]
mod grammar;
#[path = "instance.rs"]
mod instance;
#[path = "live.rs"]
mod live;
#[path = "record.rs"]
mod record;
#[path = "record_commands.rs"]
mod record_commands;
#[path = "replay.rs"]
mod replay;
#[path = "writes.rs"]
mod writes;

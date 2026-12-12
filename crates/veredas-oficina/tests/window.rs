//! Oficina's window tests as one program, each file where it always was: a module named as its
//! program was (`store::a_…`), the driver's harness and the plant once. Built with the `driver`
//! feature, which cargo asks of a program as a whole; the model's tests are the other program,
//! `model` (`.zen/practice.md`, "Builds", "A crate's tests are one program, its test files left in
//! place").

mod common;
mod plant;

mod component;
mod document;
mod form;
mod pages;
mod platform;
mod record;
mod records;
mod rules;
mod runs;
mod search;
mod session;
mod store;
mod trail;
mod tree;

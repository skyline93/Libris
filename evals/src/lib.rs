//! Evaluation harness for the Libris reading assistant.
//!
//! The harness is a separate crate with its own workspace so it never enters
//! the server binary. Component evaluations run in process against the server
//! library; end-to-end grading drives the public `libris ask` interface.

pub mod components;
pub mod fixture;
pub mod report;
pub mod sets;
pub mod stats;

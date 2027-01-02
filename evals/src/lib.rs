//! Evaluation harness for the Libris reading assistant.
//!
//! The harness is a separate crate with its own workspace so it never enters
//! the server binary. Component evaluations run in process against the server
//! library; end-to-end grading drives the public `libris ask` interface.

pub mod cassette;
pub mod client;
pub mod components;
pub mod endpoint;
pub mod fixture;
pub mod grade;
pub mod packet;
pub mod pipeline;
pub mod report;
pub mod run;
pub mod scripted;
pub mod server;
pub mod sets;
pub mod stats;
pub mod summary;

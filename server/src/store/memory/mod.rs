//! A graph and a vector engine built on plain data structures.
//!
//! This is a real implementation, not a test double: it reads and writes the
//! snapshot files, answers every template and honours the scope. It is the
//! default because it has no native dependencies, and it is what the contract
//! tests run against so that an engine swap has something to be compared with.

mod file;
mod graph;
mod vectors;

pub use graph::MemoryGraph;
pub use vectors::MemoryVectors;

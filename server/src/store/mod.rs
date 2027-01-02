//! Storage behind stable traits.
//!
//! The catalog is SQLite and is not going to be replaced, so it is wrapped,
//! not abstracted. The graph and the vector engines are expected to change:
//! every implementation receives and returns the domain types in [`model`],
//! takes a [`Scope`] on every read, and stores one immutable snapshot per
//! knowledge-base version under `data/kb/<book>/<version>/`.
//!
//! `memory` is a real on-disk implementation built on adjacency lists and a
//! brute-force scan. It is the default: it has no native build step, every
//! contract test runs against it, and a server falls back to it when a native
//! engine is disabled.
//!
//! Native engines are added behind `backend-lbug` (the graph in `Ladybug`) and
//! `backend-lance` (the vectors in `LanceDB`) and pass the same contract tests
//! as `memory`. They are off by default because their build cost (a C++
//! toolchain for `Ladybug`, a very large Rust dependency tree for `LanceDB`) is
//! paid by every build that enables them, not only by deployments that use
//! them. A snapshot names the engine that wrote it by the file it holds, so a
//! server without a feature still reads snapshots built by `memory` and
//! degrades to an empty knowledge layer for snapshots it cannot open.

pub mod catalog;
pub(crate) mod engine;
pub mod graph;
#[cfg(feature = "backend-lance")]
pub mod lance;
#[cfg(feature = "backend-lbug")]
pub mod lbug;
pub mod memory;
pub mod model;
pub mod scope;
pub mod snapshot;
pub mod sqlite;
pub mod vectors;
pub(crate) mod walk;

pub use catalog::Catalog;
pub use graph::{Graph, GraphQuery, Subgraph};
pub use model::{KbVersion, VectorHit};
pub use scope::{BookSet, Scope};
pub use snapshot::{Manifest, SnapshotStore};
pub use vectors::Vectors;

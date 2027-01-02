//! Building a book's knowledge layer.
//!
//! Extraction, resolution and the snapshot build are separate steps so each
//! can be tested and replaced: `extract` turns one passage into entities and
//! relations with quotes, `resolve` decides which names are the same entity,
//! and `build` writes a snapshot and switches the active version.

pub mod build;
pub mod extract;
pub mod jobs;
pub mod resolve;
pub mod similarity;
pub mod storymap;

pub use build::{BuildOptions, BuildReport, Estimate, build, estimate};
pub use resolve::Resolver;
pub use storymap::generate as generate_story_map;
pub use storymap::{Beat, ChapterMap, EntityCardText, MapReport};

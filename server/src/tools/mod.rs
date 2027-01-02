//! Tool registry shared by the built-in assistant, MCP and the CLI.
//!
//! A tool is declared once here: name, description, JSON Schema for its
//! input, the permission it needs, its timeout and whether it spends model
//! budget. Every entry point looks tools up through [`Registry`], so the
//! built-in assistant and an external agent cannot drift into two
//! implementations. Errors are values with stable codes; nothing is allowed to
//! escape as an exception.

mod builtin;
mod error;
mod input;
mod reading;
mod registry;
mod spec;

pub use error::{ToolError, ToolErrorCode};
pub use registry::{Call, Registry};
pub use spec::{Permission, Tool, ToolContext, ToolSpec};

/// Build the registry with the tools this server ships.
#[must_use]
pub fn builtin() -> Registry {
    let mut registry = Registry::default();
    registry.register(Box::new(builtin::ListBooks));
    registry.register(Box::new(builtin::GetBook));
    registry.register(Box::new(builtin::SearchLibrary));
    registry.register(Box::new(reading::ReadSection));
    registry.register(Box::new(reading::SearchInBook));
    registry.register(Box::new(reading::ReadingContext));
    registry.register(Box::new(reading::VerifyQuote));
    registry
}

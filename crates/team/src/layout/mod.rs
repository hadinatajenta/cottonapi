use crate::error::TeamError;
use std::io;
use std::path::Path;

pub mod slug;

mod read;
mod write;

pub use read::read_collection;
pub use slug::{is_safe_slug, slugify};
pub use write::{write_collection, write_collection_over};

pub const LAYOUT_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CollectionManifest {
    pub format_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WriteReport {
    pub requests: usize,
    pub folders: usize,
    pub environments: usize,
}

fn invalid_path(path: &Path) -> TeamError {
    TeamError::InvalidPath(path.display().to_string())
}

fn io_error(path: &Path, error: io::Error) -> TeamError {
    TeamError::Io(format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests;

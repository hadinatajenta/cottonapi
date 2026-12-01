pub mod slug;
mod write;

pub use slug::{is_safe_slug, slugify};
pub use write::write_collection;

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

#[cfg(test)]
mod tests;

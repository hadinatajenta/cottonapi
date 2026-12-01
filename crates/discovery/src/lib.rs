mod comments;
mod express;
mod express_modules;
mod express_syntax;
mod go;
mod go_args;
mod go_infer;
mod go_syntax;
mod go_types;
mod grouping;
mod http_files;
mod laravel;
mod laravel_groups;
mod openapi;
mod openapi_document;
mod scan;
mod scan_rules;
mod util;

use cottonapi_core::{Collection, Folder, ImportError, ImportOutput, Item};
use std::collections::BTreeMap;
use std::path::Path;

pub use grouping::request_identity;

use scan::{FileKind, RepoSource, SourceFile};

#[derive(Debug, Clone)]
pub struct DiscoveryOptions {
    pub max_files: usize,
    pub include_tests: bool,
}

impl Default for DiscoveryOptions {
    fn default() -> Self {
        Self {
            max_files: 20_000,
            include_tests: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DiscoveryStats {
    pub repos: usize,
    pub files_scanned: usize,
    pub limit_hit: bool,
    pub duplicates: usize,
    pub extractor_counts: BTreeMap<String, usize>,
}

pub fn discover(root: &Path) -> Result<ImportOutput, ImportError> {
    discover_with(root, &DiscoveryOptions::default())
}

pub fn discover_with(root: &Path, options: &DiscoveryOptions) -> Result<ImportOutput, ImportError> {
    discover_with_stats(root, options).map(|(output, _)| output)
}

pub fn discover_with_stats(
    root: &Path,
    options: &DiscoveryOptions,
) -> Result<(ImportOutput, DiscoveryStats), ImportError> {
    let outcome = scan::scan(root, options.max_files, options.include_tests)?;
    let mut warnings = outcome.warnings;
    let mut stats = DiscoveryStats {
        repos: outcome.repos.len(),
        files_scanned: outcome.files_scanned,
        limit_hit: outcome.limit_hit,
        ..DiscoveryStats::default()
    };

    let mut folders = Vec::new();
    for repo in &outcome.repos {
        let mut requests = extract_repo(repo, &mut warnings, &mut stats);
        util::sort_requests(&mut requests);
        stats.duplicates += util::merge_duplicate_requests(&mut requests);
        if requests.is_empty() {
            continue;
        }
        let mut folder = Folder::new(repo.name.clone());
        folder.items = grouping::group_by_endpoint_prefix(requests);
        folders.push(folder);
    }

    folders.sort_by(|left, right| left.name.cmp(&right.name));
    if stats.duplicates > 0 {
        warnings.push(format!(
            "merged {} duplicate request(s) with the same method and path",
            stats.duplicates
        ));
    }

    let collection_name = directory_name(root);
    let items = if folders.len() == 1 && folders[0].name == collection_name {
        folders.remove(0).items
    } else {
        folders
            .into_iter()
            .map(|folder| Item::Folder(Box::new(folder)))
            .collect()
    };
    let mut collection = Collection::new(collection_name.clone());
    collection.root.name = collection_name;
    collection.root.items = items;

    Ok((ImportOutput::with_warnings(collection, warnings), stats))
}

fn extract_repo(
    repo: &RepoSource,
    warnings: &mut Vec<String>,
    stats: &mut DiscoveryStats,
) -> Vec<cottonapi_core::Request> {
    let base = repo.base_url.as_deref();
    let mut requests = Vec::new();
    let mut express_files: Vec<SourceFile> = Vec::new();
    let mut go_files: Vec<SourceFile> = Vec::new();

    for file in &repo.files {
        match file.kind {
            FileKind::OpenApi => {
                let (mut extracted, mut messages) =
                    openapi::extract(&file.path, &file.relative, base);
                count(stats, "openapi", extracted.len());
                requests.append(&mut extracted);
                warnings.append(&mut messages);
            }
            FileKind::HttpFile => {
                let (mut extracted, mut messages) =
                    http_files::extract(&file.path, &file.relative, base);
                count(stats, "http", extracted.len());
                requests.append(&mut extracted);
                warnings.append(&mut messages);
            }
            FileKind::Laravel => {
                let (mut extracted, mut messages) =
                    laravel::extract(&file.path, &file.relative, base);
                count(stats, "laravel", extracted.len());
                requests.append(&mut extracted);
                warnings.append(&mut messages);
            }
            FileKind::Go => go_files.push(file.clone()),
            FileKind::Express => express_files.push(file.clone()),
        }
    }

    if !go_files.is_empty() {
        let (mut extracted, mut messages) = go::extract_files(&go_files, base);
        count(stats, "go", extracted.len());
        requests.append(&mut extracted);
        warnings.append(&mut messages);
    }

    if !express_files.is_empty() {
        let (mut extracted, mut messages) = express::extract(&express_files, base);
        count(stats, "express", extracted.len());
        requests.append(&mut extracted);
        warnings.append(&mut messages);
    }

    requests
}

fn count(stats: &mut DiscoveryStats, extractor: &str, amount: usize) {
    let entry = stats
        .extractor_counts
        .entry(extractor.to_string())
        .or_insert(0);
    *entry += amount;
}

fn directory_name(path: &Path) -> String {
    path.file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_else(|| "discovery".to_string())
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;

use cottonapi_core::ImportError;
use std::fs;
use std::path::{Path, PathBuf};

use crate::scan_rules::{
    classify_file, contains_express_marker, find_base_url, has_repo_marker, should_skip_directory,
};

const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    OpenApi,
    HttpFile,
    Laravel,
    Go,
    Express,
}

#[derive(Debug, Clone)]
pub struct SourceFile {
    pub path: PathBuf,
    pub relative: String,
    pub kind: FileKind,
}

#[derive(Debug, Clone)]
pub struct RepoSource {
    pub name: String,
    pub base_url: Option<String>,
    pub files: Vec<SourceFile>,
}

#[derive(Debug)]
pub struct ScanOutcome {
    pub repos: Vec<RepoSource>,
    pub warnings: Vec<String>,
    pub files_scanned: usize,
    pub limit_hit: bool,
}

struct ScanContext {
    files: Vec<SourceFile>,
    warnings: Vec<String>,
    max_files: usize,
    files_scanned: usize,
    limit_hit: bool,
}

pub fn scan(
    root: &Path,
    max_files: usize,
    include_tests: bool,
) -> Result<ScanOutcome, ImportError> {
    let metadata = fs::metadata(root).map_err(|error| ImportError::io(root, error))?;
    if !metadata.is_dir() {
        return Err(ImportError::unsupported(format!(
            "discovery root {} is not a directory",
            root.display()
        )));
    }

    let root_name = directory_name(root);
    let repo_directories = repository_directories(root)?;
    let repos: Vec<(String, PathBuf)> = if repo_directories.len() >= 2 {
        repo_directories
            .into_iter()
            .map(|directory| (directory_name(&directory), directory))
            .collect()
    } else {
        vec![(root_name, root.to_path_buf())]
    };

    let mut warnings = Vec::new();
    let mut sources = Vec::new();
    let mut files_scanned = 0;
    let mut limit_hit = false;

    for (name, directory) in repos {
        let remaining = max_files.saturating_sub(files_scanned);
        let mut context = ScanContext {
            files: Vec::new(),
            warnings: Vec::new(),
            max_files: remaining,
            files_scanned: 0,
            limit_hit: false,
        };
        if !context.limit_hit {
            walk(&directory, &directory, include_tests, 0, &mut context);
        }
        files_scanned += context.files_scanned;
        limit_hit |= context.limit_hit;
        warnings.append(&mut context.warnings);
        sources.push(RepoSource {
            name,
            base_url: find_base_url(&directory),
            files: context.files,
        });
        if limit_hit {
            break;
        }
    }

    if limit_hit {
        warnings.push(format!(
            "stopped discovery after reaching the max_files limit of {max_files}; results are partial"
        ));
    }

    Ok(ScanOutcome {
        repos: sources,
        warnings,
        files_scanned,
        limit_hit,
    })
}

fn repository_directories(root: &Path) -> Result<Vec<PathBuf>, ImportError> {
    let mut directories = Vec::new();
    for entry in sorted_entries(root).map_err(|error| ImportError::io(root, error))? {
        if entry.is_dir() && has_repo_marker(&entry) {
            directories.push(entry);
        }
    }
    directories.sort();
    Ok(directories)
}

fn walk(
    directory: &Path,
    repo_root: &Path,
    include_tests: bool,
    depth: usize,
    context: &mut ScanContext,
) {
    if depth > 64 || context.limit_hit {
        return;
    }

    let entries = match sorted_entries(directory) {
        Ok(entries) => entries,
        Err(error) => {
            context
                .warnings
                .push(format!("cannot read {}: {error}", directory.display()));
            return;
        }
    };

    for entry in entries {
        if context.limit_hit {
            return;
        }
        let name = entry
            .file_name()
            .map(|value| value.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();

        if entry.is_dir() {
            if should_skip_directory(&name, include_tests) {
                continue;
            }
            walk(&entry, repo_root, include_tests, depth + 1, context);
            continue;
        }

        let Some(kind) = classify_file(&entry, &name, include_tests) else {
            continue;
        };

        match fs::metadata(&entry) {
            Ok(metadata) if metadata.len() > MAX_FILE_BYTES => {
                context.warnings.push(format!(
                    "skipped {}: file exceeds the 2 MB size cap",
                    display_relative(repo_root, &entry)
                ));
                continue;
            }
            Err(error) => {
                context.warnings.push(format!(
                    "cannot read {}: {error}",
                    display_relative(repo_root, &entry)
                ));
                continue;
            }
            _ => {}
        }

        if kind == FileKind::Express && !contains_express_marker(&entry) {
            continue;
        }

        if context.files_scanned >= context.max_files {
            context.limit_hit = true;
            return;
        }
        context.files_scanned += 1;
        context.files.push(SourceFile {
            relative: display_relative(repo_root, &entry),
            path: entry,
            kind,
        });
    }
}

fn sorted_entries(directory: &Path) -> Result<Vec<PathBuf>, std::io::Error> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        entries.push(entry.path());
    }
    entries.sort();
    Ok(entries)
}

fn display_relative(base: &Path, path: &Path) -> String {
    path.strip_prefix(base)
        .unwrap_or(path)
        .components()
        .map(|component| component.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/")
}

fn directory_name(path: &Path) -> String {
    path.file_name()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_else(|| "discovery".to_string())
}
#[cfg(test)]
#[path = "scan_tests.rs"]
mod tests;

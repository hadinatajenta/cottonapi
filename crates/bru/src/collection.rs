use crate::auth_map::build_auth;
use crate::lexer::split_blocks;
use crate::pairs::parse_pairs;
use crate::pairs_convert;
use crate::request::build_request;
use cottonapi_core::{
    Collection, Environment, Folder, ImportError, ImportOutput, Item, Request, Variable,
};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_IGNORES: &[&str] = &["node_modules", ".git", ".idea", "environments"];

#[derive(Debug, Default, Deserialize)]
struct Manifest {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    ignore: Vec<String>,
}

pub fn is_collection(path: &Path) -> bool {
    path.is_dir() && (path.join("bruno.json").exists() || has_root_bru_file(path))
}

fn has_root_bru_file(dir: &Path) -> bool {
    fs::read_dir(dir)
        .map(|entries| {
            entries.filter_map(Result::ok).any(|entry| {
                let path = entry.path();
                path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("bru")
            })
        })
        .unwrap_or(false)
}

pub fn parse_collection(dir: &Path) -> Result<ImportOutput, ImportError> {
    let manifest = read_manifest(dir)?;
    let name = manifest.name.clone().unwrap_or_else(|| dir_name(dir));

    let mut ignores: Vec<String> = DEFAULT_IGNORES
        .iter()
        .map(|item| item.to_string())
        .collect();
    ignores.extend(manifest.ignore.iter().cloned());

    let mut collection = Collection::new(name.clone());
    collection.version = manifest.version;
    let mut warnings = Vec::new();
    collection.root = parse_folder(dir, name, &ignores, true, &mut warnings)?;
    collection.environments = parse_environments(dir)?;
    Ok(ImportOutput::with_warnings(collection, warnings))
}

pub fn parse_request_file(path: &Path) -> Result<Request, ImportError> {
    let source = read_file(path)?;
    let blocks = split_blocks(&source, Some(path))?;
    build_request(path, &blocks).map(|parsed| parsed.request)
}

fn parse_folder(
    dir: &Path,
    name: String,
    ignores: &[String],
    is_root: bool,
    warnings: &mut Vec<String>,
) -> Result<Folder, ImportError> {
    let mut folder = Folder::new(name);
    let config_name = if is_root {
        "collection.bru"
    } else {
        "folder.bru"
    };
    let config_path = dir.join(config_name);

    if config_path.exists() {
        let source = read_file(&config_path)?;
        let blocks = split_blocks(&source, Some(&config_path))?;
        apply_config(&mut folder, &blocks);
    }

    let mut items: Vec<(u32, String, Item)> = Vec::new();
    for entry in read_dir(dir)? {
        let entry_path = entry;
        let entry_name = file_name(&entry_path);

        if ignores.iter().any(|ignore| ignore == &entry_name) || entry_name.starts_with('.') {
            continue;
        }

        if entry_path.is_dir() {
            if !contains_bru_file(&entry_path) {
                continue;
            }
            let child = parse_folder(&entry_path, entry_name, ignores, false, warnings)?;
            let seq = child.seq.unwrap_or(u32::MAX);
            items.push((seq, child.name.clone(), Item::Folder(Box::new(child))));
            continue;
        }

        if is_request_file(&entry_path) {
            match read_request(&entry_path) {
                Ok(parsed) => {
                    warnings.extend(
                        parsed
                            .warnings
                            .iter()
                            .map(|warning| format!("{entry_name}: {warning}")),
                    );
                    let request = parsed.request;
                    let seq = request.seq.unwrap_or(u32::MAX);
                    items.push((seq, request.name.clone(), Item::Request(Box::new(request))));
                }
                Err(error) => warnings.push(format!("{error} (skipped)")),
            }
        }
    }

    items.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));
    folder.items = items.into_iter().map(|(_, _, item)| item).collect();
    Ok(folder)
}

fn read_request(path: &Path) -> Result<crate::request::ParsedRequest, ImportError> {
    let source = read_file(path)?;
    let blocks = split_blocks(&source, Some(path))?;
    build_request(path, &blocks)
}

fn apply_config(folder: &mut Folder, blocks: &[crate::lexer::RawBlock]) {
    for block in blocks {
        match block.name.as_str() {
            "headers" => folder.headers = pairs_convert::to_key_values(&block.body),
            "vars:pre-request" => folder.variables = pairs_convert::to_variables(&block.body),
            "script:pre-request" => folder.scripts.pre_request = Some(block.body.clone()),
            "script:post-response" => folder.scripts.post_response = Some(block.body.clone()),
            "tests" => folder.scripts.tests = Some(block.body.clone()),
            "docs" => folder.docs = Some(block.body.clone()),
            "meta" => {
                folder.seq = parse_pairs(&block.body)
                    .iter()
                    .find(|pair| pair.name == "seq")
                    .and_then(|pair| pair.value.parse().ok());
            }
            _ => {}
        }
    }
    folder.auth = build_auth(blocks);
}

fn parse_environments(dir: &Path) -> Result<Vec<Environment>, ImportError> {
    let environments_dir = dir.join("environments");
    if !environments_dir.is_dir() {
        return Ok(Vec::new());
    }

    let mut environments = Vec::new();
    for path in read_dir(&environments_dir)? {
        if path.extension().and_then(|ext| ext.to_str()) != Some("bru") {
            continue;
        }
        let source = read_file(&path)?;
        let blocks = split_blocks(&source, Some(&path))?;
        let variables: Vec<Variable> = blocks
            .iter()
            .filter(|block| block.name == "vars")
            .flat_map(|block| pairs_convert::to_variables(&block.body))
            .collect();
        environments.push(Environment {
            name: path
                .file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_default(),
            variables,
        });
    }

    environments.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(environments)
}

fn read_manifest(dir: &Path) -> Result<Manifest, ImportError> {
    let path = dir.join("bruno.json");
    if !path.exists() {
        return Ok(Manifest::default());
    }
    let source = read_file(&path)?;
    serde_json::from_str(&source).map_err(|error| ImportError::json(&path, error))
}

fn read_file(path: &Path) -> Result<String, ImportError> {
    fs::read_to_string(path).map_err(|error| ImportError::io(path, error))
}

fn read_dir(dir: &Path) -> Result<Vec<PathBuf>, ImportError> {
    let entries = fs::read_dir(dir).map_err(|error| ImportError::io(dir, error))?;
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| ImportError::io(dir, error))?;
        paths.push(entry.path());
    }
    paths.sort();
    Ok(paths)
}

fn is_request_file(path: &Path) -> bool {
    if path.extension().and_then(|ext| ext.to_str()) != Some("bru") {
        return false;
    }
    !matches!(
        path.file_name().and_then(|name| name.to_str()),
        Some("collection.bru") | Some("folder.bru")
    )
}

fn contains_bru_file(dir: &Path) -> bool {
    fs::read_dir(dir)
        .map(|entries| {
            entries.filter_map(Result::ok).any(|entry| {
                let path = entry.path();
                if path.is_dir() {
                    contains_bru_file(&path)
                } else {
                    path.extension().and_then(|ext| ext.to_str()) == Some("bru")
                }
            })
        })
        .unwrap_or(false)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn dir_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "collection".to_string())
}

#[cfg(test)]
#[path = "collection_tests.rs"]
mod tests;

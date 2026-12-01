use super::{invalid_path, io_error, LAYOUT_VERSION};
use crate::error::{TeamError, TeamResult};
use cottonapi_core::{Collection, Environment, Folder, Item, Request};
use serde::Deserialize;
use std::cmp::Ordering;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const MANIFEST_FILE: &str = "cotton.json";
const FOLDER_METADATA_FILE: &str = "folder.json";
const ENVIRONMENTS_DIRECTORY: &str = "environments";
const REQUEST_SUFFIX: &str = ".req.json";
const ENVIRONMENT_SUFFIX: &str = ".env.json";

#[derive(Debug, Deserialize)]
struct StoredManifest {
    #[serde(default)]
    format_version: u32,
    #[serde(default)]
    id: Option<String>,
    name: String,
    #[serde(default)]
    version: Option<String>,
}

pub fn read_collection(target: &Path) -> TeamResult<Collection> {
    validate_target(target)?;

    let manifest = read_manifest(target)?;
    let format_version = supported_format_version(target, &manifest)?;
    let root = read_root(target, &manifest)?;
    let environments = read_environments(target)?;

    Ok(Collection {
        format_version,
        name: manifest.name,
        version: manifest.version,
        root,
        environments,
    })
}

fn validate_target(target: &Path) -> TeamResult<()> {
    match fs::symlink_metadata(target) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return Err(invalid_path(target));
            }

            Ok(())
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(invalid_path(target)),
        Err(error) => Err(io_error(target, error)),
    }
}

fn read_manifest(target: &Path) -> TeamResult<StoredManifest> {
    read_json(&target.join(MANIFEST_FILE))
}

fn supported_format_version(target: &Path, manifest: &StoredManifest) -> TeamResult<u32> {
    if manifest.format_version > LAYOUT_VERSION {
        return Err(TeamError::InvalidPath(format!(
            "{}: format_version {} is newer than supported version {}",
            target.display(),
            manifest.format_version,
            LAYOUT_VERSION
        )));
    }

    if manifest.format_version == 0 {
        return Ok(LAYOUT_VERSION);
    }

    Ok(manifest.format_version)
}

fn read_root(target: &Path, manifest: &StoredManifest) -> TeamResult<Folder> {
    let metadata_path = target.join(FOLDER_METADATA_FILE);
    let metadata = match read_optional_folder_metadata(&metadata_path)? {
        Some(metadata) => metadata,
        None => Folder::new(manifest.name.clone()),
    };

    let mut root = read_folder(target, metadata)?;
    if manifest.id.is_some() {
        root.id = manifest.id.clone();
    }
    Ok(root)
}

fn read_folder(directory: &Path, metadata: Folder) -> TeamResult<Folder> {
    let mut folder = metadata;
    folder.items = read_items(directory)?;
    Ok(folder)
}

fn read_items(directory: &Path) -> TeamResult<Vec<Item>> {
    let mut items = Vec::new();

    for path in sorted_entries(directory)? {
        let metadata = fs::symlink_metadata(&path).map_err(|error| io_error(&path, error))?;

        if metadata.file_type().is_symlink() {
            return Err(invalid_path(&path));
        }

        if metadata.is_dir() {
            if let Some(folder) = read_subfolder(&path)? {
                items.push(Item::Folder(Box::new(folder)));
            }

            continue;
        }

        if is_request_file(&path) {
            let request: Request = read_json(&path)?;
            items.push(Item::Request(Box::new(request)));
        }
    }

    items.sort_by(compare_items);
    Ok(items)
}

fn read_subfolder(directory: &Path) -> TeamResult<Option<Folder>> {
    let metadata_path = directory.join(FOLDER_METADATA_FILE);
    if let Some(metadata) = read_optional_folder_metadata(&metadata_path)? {
        return Ok(Some(read_folder(directory, metadata)?));
    }

    if contains_request_file(directory)? {
        return Err(invalid_path(directory));
    }

    Ok(None)
}

fn read_optional_folder_metadata(path: &Path) -> TeamResult<Option<Folder>> {
    let contents = match read_optional_regular_file(path)? {
        Some(contents) => contents,
        None => return Ok(None),
    };

    let folder: Folder = serde_json::from_slice(&contents)
        .map_err(|error| TeamError::Io(format!("{}: {error}", path.display())))?;

    if !folder.items.is_empty() {
        return Err(TeamError::InvalidPath(format!(
            "{}: folder metadata must not contain items",
            path.display()
        )));
    }

    Ok(Some(folder))
}

fn read_environments(target: &Path) -> TeamResult<Vec<Environment>> {
    let directory = target.join(ENVIRONMENTS_DIRECTORY);
    let metadata = match fs::symlink_metadata(&directory) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(io_error(&directory, error)),
    };

    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(invalid_path(&directory));
    }

    let mut environments = Vec::new();
    for path in sorted_entries(&directory)? {
        if is_environment_file(&path) {
            environments.push(read_json(&path)?);
        }
    }

    Ok(environments)
}

fn sorted_entries(directory: &Path) -> TeamResult<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(directory).map_err(|error| io_error(directory, error))? {
        paths.push(entry.map_err(|error| io_error(directory, error))?.path());
    }

    paths.sort_by(|first, second| first.file_name().cmp(&second.file_name()));
    Ok(paths)
}

fn contains_request_file(directory: &Path) -> TeamResult<bool> {
    for path in sorted_entries(directory)? {
        let metadata = fs::symlink_metadata(&path).map_err(|error| io_error(&path, error))?;
        if metadata.is_file() && is_request_file(&path) {
            return Ok(true);
        }
    }

    Ok(false)
}

fn is_request_file(path: &Path) -> bool {
    file_name(path).ends_with(REQUEST_SUFFIX)
}

fn is_environment_file(path: &Path) -> bool {
    file_name(path).ends_with(ENVIRONMENT_SUFFIX)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn compare_items(first: &Item, second: &Item) -> Ordering {
    item_sort_key(first).cmp(&item_sort_key(second))
}

fn item_sort_key(item: &Item) -> (u32, &str) {
    let (seq, name) = match item {
        Item::Request(request) => (request.seq, request.name.as_str()),
        Item::Folder(folder) => (folder.seq, folder.name.as_str()),
    };

    (seq.unwrap_or(u32::MAX), name)
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> TeamResult<T> {
    let contents = read_regular_file(path)?;
    serde_json::from_slice(&contents)
        .map_err(|error| TeamError::Io(format!("{}: {error}", path.display())))
}

fn read_regular_file(path: &Path) -> TeamResult<Vec<u8>> {
    let metadata = fs::symlink_metadata(path).map_err(|error| io_error(path, error))?;
    ensure_regular_file(path, &metadata)?;
    fs::read(path).map_err(|error| io_error(path, error))
}

fn read_optional_regular_file(path: &Path) -> TeamResult<Option<Vec<u8>>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(io_error(path, error)),
    };

    ensure_regular_file(path, &metadata)?;
    fs::read(path)
        .map(Some)
        .map_err(|error| io_error(path, error))
}

fn ensure_regular_file(path: &Path, metadata: &fs::Metadata) -> TeamResult<()> {
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(invalid_path(path));
    }

    Ok(())
}

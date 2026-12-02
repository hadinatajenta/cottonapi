use super::{invalid_path, io_error, CollectionManifest, WriteReport, LAYOUT_VERSION};
use crate::error::{TeamError, TeamResult};
use crate::id::{ensure_id, new_id};
use crate::layout::slug::slugify;
use crate::secrets::redact_secret_values;
use cottonapi_core::{Collection, Folder, Item};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

const RESERVED_ROOT_DIRECTORIES: [&str; 4] = ["environments", ".git", ".cottonapi", "cotton"];

pub fn write_collection(collection: &mut Collection, target: &Path) -> TeamResult<WriteReport> {
    prepare_target(target)?;

    let root_id = prepare_collection(collection);
    let redacted = redact_secret_values(collection);

    let manifest = CollectionManifest {
        format_version: redacted.format_version,
        id: root_id,
        name: redacted.name.clone(),
        version: redacted.version.clone(),
    };
    write_json(&target.join("cotton.json"), &manifest)?;

    let root_metadata = folder_metadata(&redacted.root);
    write_json(&target.join("folder.json"), &root_metadata)?;

    write_text(&target.join(".gitignore"), ".cottonapi/\n")?;
    write_text(&target.join(".gitattributes"), "*.json text eol=lf\n")?;

    let mut report = WriteReport::default();
    write_environments(&redacted, target, &mut report)?;

    let mut root_folder_names: BTreeSet<String> = RESERVED_ROOT_DIRECTORIES
        .iter()
        .map(|name| (*name).to_string())
        .collect();
    let mut root_request_names = BTreeSet::new();
    write_items(
        &redacted.root,
        target,
        &mut root_folder_names,
        &mut root_request_names,
        &mut report,
    )?;

    Ok(report)
}

pub fn write_collection_over(
    collection: &mut Collection,
    target: &Path,
) -> TeamResult<WriteReport> {
    validate_existing_layout(target)?;

    let temporary = TemporaryLayout::new();
    ensure_temporary_outside_target(temporary.path(), target)?;

    let report = write_collection(collection, temporary.path())?;
    let existing_files = collect_layout_files(target)?;
    let written_files = collect_layout_files(temporary.path())?;

    for relative in &written_files {
        copy_layout_file(temporary.path(), target, relative)?;
    }

    let removed_files = remove_stale_layout_files(target, &existing_files, &written_files)?;
    remove_empty_layout_directories(target, &removed_files)?;

    Ok(report)
}

fn validate_existing_layout(target: &Path) -> TeamResult<()> {
    let metadata = match fs::symlink_metadata(target) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(invalid_path(target)),
        Err(error) => return Err(io_error(target, error)),
    };

    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(invalid_path(target));
    }

    let manifest = target.join("cotton.json");
    match fs::symlink_metadata(&manifest) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => Ok(()),
        Ok(_) => Err(invalid_path(&manifest)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(invalid_path(target)),
        Err(error) => Err(io_error(&manifest, error)),
    }
}

fn ensure_temporary_outside_target(temporary: &Path, target: &Path) -> TeamResult<()> {
    let canonical_target = fs::canonicalize(target).map_err(|error| io_error(target, error))?;
    let parent = temporary.parent().ok_or_else(|| invalid_path(temporary))?;
    let canonical_parent = fs::canonicalize(parent).map_err(|error| io_error(parent, error))?;

    if canonical_parent.starts_with(&canonical_target) {
        return Err(invalid_path(temporary));
    }

    Ok(())
}

fn collect_layout_files(root: &Path) -> TeamResult<BTreeSet<PathBuf>> {
    let mut files = BTreeSet::new();
    collect_layout_directory(root, root, &mut files)?;
    Ok(files)
}

fn collect_layout_directory(
    root: &Path,
    directory: &Path,
    files: &mut BTreeSet<PathBuf>,
) -> TeamResult<()> {
    let is_root = directory == root;

    for entry in fs::read_dir(directory).map_err(|error| io_error(directory, error))? {
        let entry = entry.map_err(|error| io_error(directory, error))?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path).map_err(|error| io_error(&path, error))?;

        if metadata.file_type().is_symlink() {
            continue;
        }

        let name = entry.file_name().to_string_lossy().into_owned();

        if metadata.is_dir() {
            if is_repository_state_directory(&name) {
                continue;
            }
            if is_root && name == "environments" {
                collect_layout_files_from(root, &path, files)?;
                continue;
            }
            if has_folder_metadata(&path)? {
                collect_layout_directory(root, &path, files)?;
            }
            continue;
        }

        if metadata.is_file() && is_layout_file(&name, is_root) {
            insert_relative(root, &path, files);
        }
    }

    Ok(())
}

fn collect_layout_files_from(
    root: &Path,
    directory: &Path,
    files: &mut BTreeSet<PathBuf>,
) -> TeamResult<()> {
    for entry in fs::read_dir(directory).map_err(|error| io_error(directory, error))? {
        let entry = entry.map_err(|error| io_error(directory, error))?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path).map_err(|error| io_error(&path, error))?;

        if metadata.file_type().is_symlink() || !metadata.is_file() {
            continue;
        }

        let name = entry.file_name().to_string_lossy().into_owned();
        if is_layout_file(&name, false) {
            insert_relative(root, &path, files);
        }
    }

    Ok(())
}

fn insert_relative(root: &Path, path: &Path, files: &mut BTreeSet<PathBuf>) {
    if let Ok(relative) = path.strip_prefix(root) {
        files.insert(relative.to_path_buf());
    }
}

fn has_folder_metadata(directory: &Path) -> TeamResult<bool> {
    let metadata_path = directory.join("folder.json");
    match fs::symlink_metadata(&metadata_path) {
        Ok(metadata) => Ok(metadata.is_file() && !metadata.file_type().is_symlink()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(io_error(&metadata_path, error)),
    }
}

fn is_repository_state_directory(name: &str) -> bool {
    name == ".git" || name == ".cottonapi"
}

fn is_layout_file(name: &str, is_root: bool) -> bool {
    if is_root && (name == ".gitignore" || name == ".gitattributes") {
        return true;
    }

    name == "cotton.json"
        || name == "folder.json"
        || name.ends_with(".req.json")
        || name.ends_with(".env.json")
}

fn copy_layout_file(source_root: &Path, target: &Path, relative: &Path) -> TeamResult<()> {
    let source = source_root.join(relative);
    let destination = target.join(relative);

    ensure_no_symlink_components(target, relative)?;
    if let Some(parent) = destination.parent() {
        create_directory(parent)?;
    }

    if relative == Path::new(".gitignore") && destination.is_file() {
        let existing =
            fs::read_to_string(&destination).map_err(|error| io_error(&destination, error))?;
        if !has_cottonapi_ignore_entry(&existing) {
            let mut updated = existing;
            if !updated.is_empty() && !updated.ends_with('\n') {
                updated.push('\n');
            }
            updated.push_str(".cottonapi/\n");
            write_text(&destination, &updated)?;
        }
        return Ok(());
    }

    if relative == Path::new(".gitattributes") && destination.is_file() {
        return Ok(());
    }

    let source_bytes = fs::read(&source).map_err(|error| io_error(&source, error))?;
    if destination.is_file() {
        if let Ok(existing_bytes) = fs::read(&destination) {
            if existing_bytes == source_bytes {
                return Ok(());
            }
        }
    }

    fs::write(&destination, source_bytes).map_err(|error| io_error(&destination, error))
}

fn has_cottonapi_ignore_entry(contents: &str) -> bool {
    contents
        .lines()
        .any(|line| matches!(line.trim(), ".cottonapi/" | ".cottonapi"))
}

fn ensure_no_symlink_components(target: &Path, relative: &Path) -> TeamResult<()> {
    let mut current = target.to_path_buf();

    for component in relative.components() {
        let Component::Normal(name) = component else {
            return Err(invalid_path(relative));
        };
        current.push(name);

        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(invalid_path(&current));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(io_error(&current, error)),
        }
    }

    Ok(())
}

fn remove_stale_layout_files(
    target: &Path,
    existing: &BTreeSet<PathBuf>,
    written: &BTreeSet<PathBuf>,
) -> TeamResult<Vec<PathBuf>> {
    let mut removed = Vec::new();

    for relative in existing.difference(written) {
        let path = target.join(relative);
        match fs::remove_file(&path) {
            Ok(()) => removed.push(relative.clone()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(io_error(&path, error)),
        }
    }

    Ok(removed)
}

fn remove_empty_layout_directories(target: &Path, removed_files: &[PathBuf]) -> TeamResult<()> {
    let mut candidates = BTreeSet::new();

    for relative in removed_files {
        let mut parent = relative.parent();
        while let Some(candidate) = parent {
            if candidate.as_os_str().is_empty() {
                break;
            }
            candidates.insert(candidate.to_path_buf());
            parent = candidate.parent();
        }
    }

    let mut directories: Vec<PathBuf> = candidates.into_iter().collect();
    directories.sort_by_key(|path| std::cmp::Reverse(path.components().count()));

    for relative in directories {
        if is_excluded_layout_directory(&relative) {
            continue;
        }

        let path = target.join(&relative);
        if is_directory(&path)? && is_empty_directory(&path)? {
            fs::remove_dir(&path).map_err(|error| io_error(&path, error))?;
        }
    }

    Ok(())
}

fn is_excluded_layout_directory(relative: &Path) -> bool {
    let Some(Component::Normal(first)) = relative.components().next() else {
        return true;
    };
    let first = first.to_string_lossy();

    first == ".git" || first == ".cottonapi" || first == "environments"
}

fn is_directory(path: &Path) -> TeamResult<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(metadata.is_dir() && !metadata.file_type().is_symlink()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(io_error(path, error)),
    }
}

fn is_empty_directory(path: &Path) -> TeamResult<bool> {
    let mut entries = fs::read_dir(path).map_err(|error| io_error(path, error))?;
    match entries.next() {
        None => Ok(true),
        Some(Ok(_)) => Ok(false),
        Some(Err(error)) => Err(io_error(path, error)),
    }
}

struct TemporaryLayout {
    path: PathBuf,
}

impl TemporaryLayout {
    fn new() -> Self {
        Self {
            path: std::env::temp_dir().join(format!("cottonapi-team-layout-{}", new_id())),
        }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TemporaryLayout {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn prepare_target(target: &Path) -> TeamResult<()> {
    match fs::symlink_metadata(target) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return Err(invalid_path(target));
            }

            let mut entries = fs::read_dir(target).map_err(|error| io_error(target, error))?;
            match entries.next() {
                Some(Ok(_)) => Err(invalid_path(target)),
                Some(Err(error)) => Err(io_error(target, error)),
                None => Ok(()),
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => create_directory(target),
        Err(error) => Err(io_error(target, error)),
    }
}

fn prepare_collection(collection: &mut Collection) -> String {
    if collection.format_version == 0 {
        collection.format_version = LAYOUT_VERSION;
    }

    collection.root.seq = Some(0);
    let root_id = ensure_id(&mut collection.root.id);
    assign_sequences(&mut collection.root);
    root_id
}

fn assign_sequences(folder: &mut Folder) {
    for (position, item) in folder.items.iter_mut().enumerate() {
        let seq = ((position + 1) * 10) as u32;

        match item {
            Item::Request(request) => {
                ensure_id(&mut request.id);
                request.seq = Some(seq);
            }
            Item::Folder(subfolder) => {
                ensure_id(&mut subfolder.id);
                subfolder.seq = Some(seq);
                assign_sequences(subfolder);
            }
        }
    }
}

fn write_environments(
    collection: &Collection,
    target: &Path,
    report: &mut WriteReport,
) -> TeamResult<()> {
    let directory = target.join("environments");
    create_directory(&directory)?;

    for (position, environment) in collection.environments.iter().enumerate() {
        let index = position + 1;
        let name = slugify(&environment.name);
        write_json(
            &directory.join(format!("{index:04}-{name}.env.json")),
            environment,
        )?;
        report.environments += 1;
    }

    Ok(())
}

fn write_items(
    folder: &Folder,
    directory: &Path,
    folder_names: &mut BTreeSet<String>,
    request_names: &mut BTreeSet<String>,
    report: &mut WriteReport,
) -> TeamResult<()> {
    for item in &folder.items {
        match item {
            Item::Folder(subfolder) => {
                let name = unique_name(
                    slugify(&subfolder.name),
                    subfolder.id.as_deref().unwrap_or_default(),
                    folder_names,
                );
                let path = directory.join(&name);
                create_directory(&path)?;
                write_json(&path.join("folder.json"), &folder_metadata(subfolder))?;
                report.folders += 1;

                let mut child_folder_names = BTreeSet::new();
                let mut child_request_names = BTreeSet::new();
                write_items(
                    subfolder,
                    &path,
                    &mut child_folder_names,
                    &mut child_request_names,
                    report,
                )?;
            }
            Item::Request(request) => {
                let name = unique_name(
                    slugify(&request.name),
                    request.id.as_deref().unwrap_or_default(),
                    request_names,
                );
                write_json(&directory.join(format!("{name}.req.json")), request)?;
                report.requests += 1;
            }
        }
    }

    Ok(())
}

fn folder_metadata(folder: &Folder) -> Folder {
    Folder {
        items: Vec::new(),
        ..folder.clone()
    }
}

fn unique_name(base: String, id: &str, used: &mut BTreeSet<String>) -> String {
    if used.insert(base.clone()) {
        return base;
    }

    let candidate = format!("{base}-{}", id_suffix(id));
    if used.insert(candidate.clone()) {
        return candidate;
    }

    let mut index = 2u32;
    loop {
        let numbered = format!("{candidate}-{index}");
        if used.insert(numbered.clone()) {
            return numbered;
        }
        index += 1;
    }
}

fn id_suffix(id: &str) -> String {
    let alphanumeric: Vec<char> = id
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect();
    let start = alphanumeric.len().saturating_sub(6);

    let suffix: String = alphanumeric[start..].iter().collect();
    if suffix.is_empty() {
        String::from("dup")
    } else {
        suffix.to_ascii_lowercase()
    }
}

fn create_directory(path: &Path) -> TeamResult<()> {
    fs::create_dir_all(path).map_err(|error| io_error(path, error))
}

fn write_text(path: &Path, contents: &str) -> TeamResult<()> {
    fs::write(path, contents).map_err(|error| io_error(path, error))
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> TeamResult<()> {
    let mut contents = serde_json::to_string_pretty(value)
        .map_err(|error| TeamError::Io(format!("{}: {error}", path.display())))?;
    contents.push('\n');
    write_text(path, &contents)
}

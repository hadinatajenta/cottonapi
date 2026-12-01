use super::{CollectionManifest, WriteReport, LAYOUT_VERSION};
use crate::error::{TeamError, TeamResult};
use crate::id::ensure_id;
use crate::layout::slug::slugify;
use cottonapi_core::{Collection, Folder, Item};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;

const RESERVED_ROOT_DIRECTORIES: [&str; 4] = ["environments", ".git", ".cottonapi", "cotton"];

pub fn write_collection(collection: &mut Collection, target: &Path) -> TeamResult<WriteReport> {
    prepare_target(target)?;

    let root_id = prepare_collection(collection);

    let manifest = CollectionManifest {
        format_version: collection.format_version,
        id: root_id,
        name: collection.name.clone(),
        version: collection.version.clone(),
    };
    write_json(&target.join("cotton.json"), &manifest)?;

    let root_metadata = folder_metadata(&collection.root);
    write_json(&target.join("folder.json"), &root_metadata)?;

    write_text(&target.join(".gitignore"), ".cottonapi/\n")?;
    write_text(&target.join(".gitattributes"), "*.json text eol=lf\n")?;

    let mut report = WriteReport::default();
    write_environments(collection, target, &mut report)?;

    let mut root_folder_names: BTreeSet<String> = RESERVED_ROOT_DIRECTORIES
        .iter()
        .map(|name| (*name).to_string())
        .collect();
    let mut root_request_names = BTreeSet::new();
    write_items(
        &collection.root,
        target,
        &mut root_folder_names,
        &mut root_request_names,
        &mut report,
    )?;

    Ok(report)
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

    let mut used = BTreeSet::new();
    for environment in &collection.environments {
        let name = unique_numbered_name(slugify(&environment.name), &mut used);
        write_json(&directory.join(format!("{name}.env.json")), environment)?;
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

fn unique_numbered_name(base: String, used: &mut BTreeSet<String>) -> String {
    if used.insert(base.clone()) {
        return base;
    }

    let mut index = 2u32;
    loop {
        let numbered = format!("{base}-{index}");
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

fn invalid_path(path: &Path) -> TeamError {
    TeamError::InvalidPath(path.display().to_string())
}

fn io_error(path: &Path, error: io::Error) -> TeamError {
    TeamError::Io(format!("{}: {error}", path.display()))
}

use crate::error::{TeamError, TeamResult};
use crate::merge::ThreeWayMerge;
use crate::secrets::write_private_file;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub fn merge_state_path(repository: &Path) -> PathBuf {
    repository.join(".cottonapi").join("merge-state.json")
}

pub fn save_merge_state(path: &Path, merge: &ThreeWayMerge) -> TeamResult<()> {
    let mut contents =
        serde_json::to_string_pretty(merge).map_err(|error| store_error(path, error))?;
    contents.push('\n');
    write_private_file(path, contents.as_bytes())
}

pub fn load_merge_state(path: &Path) -> TeamResult<Option<ThreeWayMerge>> {
    let contents = match fs::read(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(store_error(path, error)),
    };

    serde_json::from_slice(&contents)
        .map(Some)
        .map_err(|error| store_error(path, error))
}

pub fn clear_merge_state(path: &Path) -> TeamResult<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(store_error(path, error)),
    }
}

fn store_error(path: &Path, error: impl std::fmt::Display) -> TeamError {
    TeamError::Store(format!("{}: {error}", path.display()))
}

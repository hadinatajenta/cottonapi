use crate::error::{TeamError, TeamResult};
use crate::merge::ThreeWayMerge;
use std::fs;
use std::io::{self, Write};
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

fn write_private_file(path: &Path, contents: &[u8]) -> TeamResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| store_error(parent, error))?;
    }

    let temporary_path = temporary_path(path);
    if let Err(error) = write_temporary_file(&temporary_path, contents) {
        let _ = fs::remove_file(&temporary_path);
        return Err(error);
    }

    fs::rename(&temporary_path, path).map_err(|error| {
        let _ = fs::remove_file(&temporary_path);
        store_error(path, error)
    })
}

fn temporary_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".tmp");
    PathBuf::from(name)
}

fn write_temporary_file(path: &Path, contents: &[u8]) -> TeamResult<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);

    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }

    let mut file = options
        .open(path)
        .map_err(|error| store_error(path, error))?;
    file.write_all(contents)
        .map_err(|error| store_error(path, error))?;
    file.sync_all().map_err(|error| store_error(path, error))?;
    restrict_permissions(path)
}

#[cfg(unix)]
fn restrict_permissions(path: &Path) -> TeamResult<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        .map_err(|error| store_error(path, error))
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) -> TeamResult<()> {
    Ok(())
}

fn store_error(path: &Path, error: impl std::fmt::Display) -> TeamError {
    TeamError::Store(format!("{}: {error}", path.display()))
}

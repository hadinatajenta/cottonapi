use crate::error::{TeamError, TeamResult};
use crate::secrets::store::write_private_file;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LocalOverrides {
    #[serde(default)]
    pub variables: BTreeMap<String, String>,
}

pub fn local_overrides_path(repository: &Path) -> PathBuf {
    repository.join(".cottonapi").join("local-overrides.json")
}

pub fn load_local_overrides(path: &Path) -> TeamResult<LocalOverrides> {
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(LocalOverrides::default())
        }
        Err(error) => return Err(TeamError::Store(format!("{}: {error}", path.display()))),
    };

    serde_json::from_str(&contents)
        .map_err(|error| TeamError::Store(format!("{}: {error}", path.display())))
}

pub fn save_local_overrides(path: &Path, overrides: &LocalOverrides) -> TeamResult<()> {
    let mut contents = serde_json::to_string_pretty(overrides)
        .map_err(|error| TeamError::Store(format!("{}: {error}", path.display())))?;
    contents.push('\n');
    write_private_file(path, contents.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::store::test_support::TempTarget;

    #[test]
    fn local_overrides_round_trip() {
        let target = TempTarget::new("local-overrides");
        let path = local_overrides_path(target.path());

        let mut overrides = LocalOverrides::default();
        overrides.variables.insert(
            String::from("api_url"),
            String::from("https://staging.example.test"),
        );
        overrides
            .variables
            .insert(String::from("token"), String::from("local-token"));

        save_local_overrides(&path, &overrides).expect("save");
        let loaded = load_local_overrides(&path).expect("load");

        assert_eq!(loaded, overrides);
    }

    #[test]
    fn local_overrides_missing_file_is_empty() {
        let target = TempTarget::new("local-overrides-missing");
        let path = local_overrides_path(target.path());

        assert_eq!(
            load_local_overrides(&path).expect("load missing"),
            LocalOverrides::default()
        );
    }

    #[cfg(unix)]
    #[test]
    fn local_overrides_sets_unix_mode_0600() {
        use std::os::unix::fs::PermissionsExt;

        let target = TempTarget::new("local-overrides-mode");
        let path = local_overrides_path(target.path());

        save_local_overrides(&path, &LocalOverrides::default()).expect("save");

        let metadata = fs::metadata(&path).expect("metadata");
        assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
    }
}

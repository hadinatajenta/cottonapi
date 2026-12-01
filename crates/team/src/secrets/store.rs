use crate::error::{TeamError, TeamResult};
use crate::secrets::keychain::KeychainStore;
use crate::secrets::{SecretKey, SecretScope};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const KEYCHAIN_SERVICE: &str = "cottonapi-team";

pub trait SecretStore {
    fn get(&self, collection_id: &str, key: &SecretKey) -> TeamResult<Option<String>>;
    fn set(&self, collection_id: &str, key: &SecretKey, value: &str) -> TeamResult<()>;
    fn delete(&self, collection_id: &str, key: &SecretKey) -> TeamResult<()>;
}

pub fn account_name(collection_id: &str, key: &SecretKey) -> String {
    format!("{collection_id}:{}:{}", scope_label(&key.scope), key.name)
}

fn scope_label(scope: &SecretScope) -> String {
    match scope {
        SecretScope::Collection => String::from("collection"),
        SecretScope::Environment(name) => format!("environment/{name}"),
        SecretScope::Folder(locator) => format!("folder/{locator}"),
        SecretScope::Request(locator) => format!("request/{locator}"),
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct SecretFile {
    version: u32,
    #[serde(default)]
    entries: BTreeMap<String, String>,
}

pub struct FileStore {
    path: PathBuf,
}

impl FileStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn read_entries(&self) -> TeamResult<BTreeMap<String, String>> {
        match fs::read_to_string(&self.path) {
            Ok(contents) => serde_json::from_str::<SecretFile>(&contents)
                .map(|file| file.entries)
                .map_err(|error| store_error(&self.path, error)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(error) => Err(store_error(&self.path, error)),
        }
    }

    fn write_entries(&self, entries: BTreeMap<String, String>) -> TeamResult<()> {
        let file = SecretFile {
            version: 1,
            entries,
        };
        let mut contents =
            serde_json::to_string_pretty(&file).map_err(|error| store_error(&self.path, error))?;
        contents.push('\n');
        write_private_file(&self.path, contents.as_bytes())
    }
}

impl SecretStore for FileStore {
    fn get(&self, collection_id: &str, key: &SecretKey) -> TeamResult<Option<String>> {
        let entries = self.read_entries()?;
        Ok(entries.get(&account_name(collection_id, key)).cloned())
    }

    fn set(&self, collection_id: &str, key: &SecretKey, value: &str) -> TeamResult<()> {
        let mut entries = self.read_entries()?;
        entries.insert(account_name(collection_id, key), value.to_string());
        self.write_entries(entries)
    }

    fn delete(&self, collection_id: &str, key: &SecretKey) -> TeamResult<()> {
        let mut entries = self.read_entries()?;
        if entries.remove(&account_name(collection_id, key)).is_none() {
            return Ok(());
        }
        self.write_entries(entries)
    }
}

pub struct LayeredStore {
    primary: Box<dyn SecretStore>,
    fallback: Box<dyn SecretStore>,
}

impl LayeredStore {
    pub fn new(primary: Box<dyn SecretStore>, fallback: Box<dyn SecretStore>) -> Self {
        Self { primary, fallback }
    }

    pub fn open(repository: &Path) -> Self {
        Self::new(
            Box::new(KeychainStore::new()),
            Box::new(FileStore::new(secrets_file_path(repository))),
        )
    }
}

impl SecretStore for LayeredStore {
    fn get(&self, collection_id: &str, key: &SecretKey) -> TeamResult<Option<String>> {
        match self.primary.get(collection_id, key) {
            Ok(Some(value)) => Ok(Some(value)),
            Ok(None) => self.fallback.get(collection_id, key),
            Err(_) => self.fallback.get(collection_id, key),
        }
    }

    fn set(&self, collection_id: &str, key: &SecretKey, value: &str) -> TeamResult<()> {
        match self.primary.set(collection_id, key, value) {
            Ok(()) => {
                let _ = self.fallback.delete(collection_id, key);
                Ok(())
            }
            Err(_) => self.fallback.set(collection_id, key, value),
        }
    }

    fn delete(&self, collection_id: &str, key: &SecretKey) -> TeamResult<()> {
        let primary_result = self.primary.delete(collection_id, key);
        let fallback_result = self.fallback.delete(collection_id, key);

        match (primary_result, fallback_result) {
            (Ok(()), _) | (_, Ok(())) => Ok(()),
            (Err(_), Err(fallback_error)) => Err(fallback_error),
        }
    }
}

pub fn secrets_file_path(repository: &Path) -> PathBuf {
    repository.join(".cottonapi").join("secrets.local.json")
}

pub(crate) fn write_private_file(path: &Path, contents: &[u8]) -> TeamResult<()> {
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

#[cfg(test)]
pub(crate) mod test_support {
    use crate::new_id;
    use std::fs;
    use std::path::{Path, PathBuf};

    pub(crate) struct TempTarget {
        path: PathBuf,
    }

    impl TempTarget {
        pub(crate) fn new(label: &str) -> Self {
            Self {
                path: std::env::temp_dir().join(format!("cottonapi-team-{label}-{}", new_id())),
            }
        }

        pub(crate) fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempTarget {
        fn drop(&mut self) {
            if self.path.is_dir() {
                let _ = fs::remove_dir_all(&self.path);
            } else {
                let _ = fs::remove_file(&self.path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::TempTarget;
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Clone, Default)]
    struct MemoryStore {
        entries: Rc<RefCell<BTreeMap<String, String>>>,
        is_unavailable: bool,
    }

    impl MemoryStore {
        fn with_entry(collection_id: &str, key: &SecretKey, value: &str) -> Self {
            let store = Self::default();
            store
                .entries
                .borrow_mut()
                .insert(account_name(collection_id, key), value.to_string());
            store
        }

        fn unavailable() -> Self {
            Self {
                entries: Rc::new(RefCell::new(BTreeMap::new())),
                is_unavailable: true,
            }
        }

        fn value(&self, collection_id: &str, key: &SecretKey) -> Option<String> {
            self.entries
                .borrow()
                .get(&account_name(collection_id, key))
                .cloned()
        }

        fn check(&self) -> TeamResult<()> {
            if self.is_unavailable {
                return Err(TeamError::Store(String::from("unavailable")));
            }
            Ok(())
        }
    }

    impl SecretStore for MemoryStore {
        fn get(&self, collection_id: &str, key: &SecretKey) -> TeamResult<Option<String>> {
            self.check()?;
            Ok(self.value(collection_id, key))
        }

        fn set(&self, collection_id: &str, key: &SecretKey, value: &str) -> TeamResult<()> {
            self.check()?;
            self.entries
                .borrow_mut()
                .insert(account_name(collection_id, key), value.to_string());
            Ok(())
        }

        fn delete(&self, collection_id: &str, key: &SecretKey) -> TeamResult<()> {
            self.check()?;
            self.entries
                .borrow_mut()
                .remove(&account_name(collection_id, key));
            Ok(())
        }
    }

    fn collection_key() -> SecretKey {
        SecretKey {
            scope: SecretScope::Collection,
            name: String::from("token"),
        }
    }

    #[test]
    fn file_store_round_trips_and_deletes() {
        let target = TempTarget::new("file-store");
        let store = FileStore::new(target.path().join("secrets.local.json"));
        let key = collection_key();

        assert_eq!(store.get("collection-1", &key).expect("get empty"), None);

        store
            .set("collection-1", &key, "first-value")
            .expect("set first");
        assert_eq!(
            store.get("collection-1", &key).expect("get first"),
            Some(String::from("first-value"))
        );

        store
            .set("collection-1", &key, "second-value")
            .expect("set second");
        assert_eq!(
            store.get("collection-1", &key).expect("get second"),
            Some(String::from("second-value"))
        );

        store.delete("collection-1", &key).expect("delete");
        assert_eq!(store.get("collection-1", &key).expect("get deleted"), None);
    }

    #[test]
    fn file_store_missing_file_returns_none() {
        let target = TempTarget::new("file-store-missing");
        let store = FileStore::new(target.path().join("nested").join("secrets.local.json"));

        assert_eq!(
            store
                .get("collection-1", &collection_key())
                .expect("get missing"),
            None
        );
    }

    #[test]
    fn file_store_rejects_corrupt_json() {
        let target = TempTarget::new("file-store-corrupt");
        fs::create_dir_all(target.path()).expect("create target");
        let path = target.path().join("secrets.local.json");
        fs::write(&path, "not-json").expect("write corrupt file");

        let store = FileStore::new(path);

        assert!(matches!(
            store.get("collection-1", &collection_key()),
            Err(TeamError::Store(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn file_store_sets_unix_mode_0600() {
        use std::os::unix::fs::PermissionsExt;

        let target = TempTarget::new("file-store-mode");
        let store = FileStore::new(target.path().join("secrets.local.json"));
        store
            .set("collection-1", &collection_key(), "value")
            .expect("set");

        let metadata = fs::metadata(store.path()).expect("metadata");
        assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn layered_store_prefers_primary() {
        let key = collection_key();
        let primary = MemoryStore::with_entry("collection-1", &key, "primary-value");
        let fallback = MemoryStore::with_entry("collection-1", &key, "fallback-value");
        let store = LayeredStore::new(Box::new(primary), Box::new(fallback));

        assert_eq!(
            store.get("collection-1", &key).expect("get"),
            Some(String::from("primary-value"))
        );
    }

    #[test]
    fn layered_store_falls_back_on_primary_error() {
        let key = collection_key();
        let primary = MemoryStore::unavailable();
        let fallback = MemoryStore::default();
        let store = LayeredStore::new(Box::new(primary), Box::new(fallback.clone()));

        store
            .set("collection-1", &key, "fallback-value")
            .expect("set");

        assert_eq!(
            fallback.value("collection-1", &key),
            Some(String::from("fallback-value"))
        );
        assert_eq!(
            store.get("collection-1", &key).expect("get"),
            Some(String::from("fallback-value"))
        );
    }

    #[test]
    fn layered_store_removes_fallback_entry_after_primary_set() {
        let key = collection_key();
        let primary = MemoryStore::default();
        let fallback = MemoryStore::with_entry("collection-1", &key, "fallback-value");
        let store = LayeredStore::new(Box::new(primary.clone()), Box::new(fallback.clone()));

        store
            .set("collection-1", &key, "primary-value")
            .expect("set");

        assert_eq!(
            primary.value("collection-1", &key),
            Some(String::from("primary-value"))
        );
        assert_eq!(fallback.value("collection-1", &key), None);
    }

    #[test]
    fn layered_store_delete_tolerates_missing_entries() {
        let key = collection_key();
        let store = LayeredStore::new(
            Box::new(MemoryStore::default()),
            Box::new(MemoryStore::default()),
        );

        assert_eq!(store.delete("collection-1", &key), Ok(()));
    }

    #[test]
    fn account_name_includes_scope_and_name() {
        let collection_key = SecretKey {
            scope: SecretScope::Collection,
            name: String::from("token"),
        };
        let environment_key = SecretKey {
            scope: SecretScope::Environment(String::from("Staging")),
            name: String::from("token"),
        };
        let folder_key = SecretKey {
            scope: SecretScope::Folder(String::from("Auth")),
            name: String::from("token"),
        };
        let request_key = SecretKey {
            scope: SecretScope::Request(String::from("Auth/Login")),
            name: String::from("token"),
        };

        assert_eq!(
            account_name("collection-1", &collection_key),
            "collection-1:collection:token"
        );
        assert_eq!(
            account_name("collection-1", &environment_key),
            "collection-1:environment/Staging:token"
        );
        assert_eq!(
            account_name("collection-1", &folder_key),
            "collection-1:folder/Auth:token"
        );
        assert_eq!(
            account_name("collection-1", &request_key),
            "collection-1:request/Auth/Login:token"
        );
    }
}

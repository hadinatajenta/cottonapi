use crate::error::{TeamError, TeamResult};
use crate::secrets::store::{account_name, SecretStore, KEYCHAIN_SERVICE};
use crate::secrets::SecretKey;
use keyring::Entry;

pub struct KeychainStore;

impl KeychainStore {
    pub fn new() -> Self {
        Self
    }

    fn entry(&self, collection_id: &str, key: &SecretKey) -> TeamResult<Entry> {
        Entry::new(KEYCHAIN_SERVICE, &account_name(collection_id, key))
            .map_err(|error| TeamError::Store(format!("keychain: {error}")))
    }
}

impl Default for KeychainStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretStore for KeychainStore {
    fn get(&self, collection_id: &str, key: &SecretKey) -> TeamResult<Option<String>> {
        let entry = self.entry(collection_id, key)?;

        match entry.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(TeamError::Store(format!("keychain: {error}"))),
        }
    }

    fn set(&self, collection_id: &str, key: &SecretKey, value: &str) -> TeamResult<()> {
        let entry = self.entry(collection_id, key)?;

        entry
            .set_password(value)
            .map_err(|error| TeamError::Store(format!("keychain: {error}")))
    }

    fn delete(&self, collection_id: &str, key: &SecretKey) -> TeamResult<()> {
        let entry = self.entry(collection_id, key)?;

        match entry.delete_credential() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(TeamError::Store(format!("keychain: {error}"))),
        }
    }
}

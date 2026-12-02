mod keychain;
mod local;
mod store;

use cottonapi_core::{Collection, Folder, Item, Variable};
use serde::{Deserialize, Serialize};

use crate::error::TeamResult;

pub use keychain::KeychainStore;
pub use local::{load_local_overrides, local_overrides_path, save_local_overrides, LocalOverrides};
pub(crate) use store::write_private_file;
pub use store::{
    account_name, secrets_file_path, FileStore, LayeredStore, SecretStore, KEYCHAIN_SERVICE,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SecretScope {
    Collection,
    Environment(String),
    Folder(String),
    Request(String),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SecretKey {
    pub scope: SecretScope,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretEntry {
    pub key: SecretKey,
    pub value: String,
}

pub fn collect_secret_entries(collection: &Collection) -> Vec<SecretEntry> {
    collect_entries(collection, false)
}

pub fn collect_secret_requirements(collection: &Collection) -> Vec<SecretEntry> {
    collect_entries(collection, true)
}

fn collect_entries(collection: &Collection, include_empty: bool) -> Vec<SecretEntry> {
    let mut entries = Vec::new();

    collect_variables(
        &collection.root.variables,
        &SecretScope::Collection,
        &mut entries,
        include_empty,
    );

    for environment in &collection.environments {
        collect_variables(
            &environment.variables,
            &SecretScope::Environment(environment.name.clone()),
            &mut entries,
            include_empty,
        );
    }

    collect_folder_entries(&collection.root, "", &mut entries, include_empty);
    collect_request_entries(&collection.root, "", &mut entries, include_empty);

    entries
}

pub fn store_secret_entries(
    collection: &Collection,
    store: &dyn SecretStore,
    collection_id: &str,
) -> TeamResult<usize> {
    let entries = collect_secret_entries(collection);

    for entry in &entries {
        store.set(collection_id, &entry.key, &entry.value)?;
    }

    Ok(entries.len())
}

pub fn clear_secret_values(collection: &mut Collection) {
    clear_folder_secret_values(&mut collection.root);

    for environment in &mut collection.environments {
        clear_variables(&mut environment.variables);
    }
}

pub fn redact_secret_values(collection: &Collection) -> Collection {
    let mut redacted = collection.clone();
    clear_secret_values(&mut redacted);
    redacted
}

pub fn is_secret_value(variable: &Variable) -> bool {
    variable.secret && !variable.value.is_empty()
}

fn collect_variables(
    variables: &[Variable],
    scope: &SecretScope,
    entries: &mut Vec<SecretEntry>,
    include_empty: bool,
) {
    for variable in variables {
        let is_required = if include_empty {
            variable.enabled && variable.secret
        } else {
            variable.enabled && is_secret_value(variable)
        };
        if !is_required {
            continue;
        }

        entries.push(SecretEntry {
            key: SecretKey {
                scope: scope.clone(),
                name: variable.name.clone(),
            },
            value: variable.value.clone(),
        });
    }
}

fn collect_folder_entries(
    folder: &Folder,
    parent_path: &str,
    entries: &mut Vec<SecretEntry>,
    include_empty: bool,
) {
    for item in &folder.items {
        let Item::Folder(subfolder) = item else {
            continue;
        };

        let path = join_path(parent_path, &subfolder.name);
        let scope = SecretScope::Folder(locator(subfolder.id.as_deref(), &path));
        collect_variables(&subfolder.variables, &scope, entries, include_empty);
        collect_folder_entries(subfolder, &path, entries, include_empty);
    }
}

fn collect_request_entries(
    folder: &Folder,
    parent_path: &str,
    entries: &mut Vec<SecretEntry>,
    include_empty: bool,
) {
    for item in &folder.items {
        match item {
            Item::Folder(subfolder) => {
                let path = join_path(parent_path, &subfolder.name);
                collect_request_entries(subfolder, &path, entries, include_empty);
            }
            Item::Request(request) => {
                let path = join_path(parent_path, &request.name);
                let scope = SecretScope::Request(locator(request.id.as_deref(), &path));
                collect_variables(&request.variables, &scope, entries, include_empty);
                collect_variables(
                    &request.post_response_variables,
                    &scope,
                    entries,
                    include_empty,
                );
            }
        }
    }
}

fn clear_folder_secret_values(folder: &mut Folder) {
    clear_variables(&mut folder.variables);

    for item in &mut folder.items {
        match item {
            Item::Folder(subfolder) => clear_folder_secret_values(subfolder),
            Item::Request(request) => {
                clear_variables(&mut request.variables);
                clear_variables(&mut request.post_response_variables);
            }
        }
    }
}

fn clear_variables(variables: &mut [Variable]) {
    for variable in variables {
        if variable.secret {
            variable.value = String::new();
        }
    }
}

pub(crate) fn join_path(parent_path: &str, name: &str) -> String {
    if parent_path.is_empty() {
        name.to_string()
    } else {
        format!("{parent_path}/{name}")
    }
}

pub(crate) fn locator(id: Option<&str>, path: &str) -> String {
    match id {
        Some(id) if !id.is_empty() => id.to_string(),
        _ => path.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cottonapi_core::{Environment, Method, Request};

    fn secret_variable(name: &str, value: &str) -> Variable {
        Variable {
            name: name.to_string(),
            value: value.to_string(),
            enabled: true,
            expression: false,
            secret: true,
        }
    }

    fn disabled_secret(name: &str, value: &str) -> Variable {
        Variable {
            enabled: false,
            ..secret_variable(name, value)
        }
    }

    fn assert_variable(variable: &Variable, name: &str, value: &str, secret: bool) {
        assert_eq!(variable.name, name);
        assert_eq!(variable.value, value);
        assert_eq!(variable.secret, secret);
    }

    #[test]
    fn collect_secret_entries_covers_all_scopes() {
        let mut collection = Collection::new("Secrets");
        collection
            .root
            .variables
            .push(secret_variable("root_token", "root-secret"));
        collection.environments.push(Environment {
            name: String::from("Dev"),
            variables: vec![secret_variable("env_token", "env-secret")],
        });

        let mut folder = Folder::new("Auth");
        folder
            .variables
            .push(secret_variable("folder_token", "folder-secret"));
        let mut request = Request::new(
            "Login",
            Method::new("POST"),
            "https://api.example.test/login",
        );
        request
            .variables
            .push(secret_variable("request_token", "request-secret"));
        folder.items.push(Item::Request(Box::new(request)));
        collection.root.items.push(Item::Folder(Box::new(folder)));

        let entries = collect_secret_entries(&collection);
        let summary: Vec<(SecretScope, String, String)> = entries
            .into_iter()
            .map(|entry| (entry.key.scope, entry.key.name, entry.value))
            .collect();

        assert_eq!(
            summary,
            vec![
                (
                    SecretScope::Collection,
                    String::from("root_token"),
                    String::from("root-secret")
                ),
                (
                    SecretScope::Environment(String::from("Dev")),
                    String::from("env_token"),
                    String::from("env-secret")
                ),
                (
                    SecretScope::Folder(String::from("Auth")),
                    String::from("folder_token"),
                    String::from("folder-secret")
                ),
                (
                    SecretScope::Request(String::from("Auth/Login")),
                    String::from("request_token"),
                    String::from("request-secret")
                ),
            ]
        );
    }

    #[test]
    fn collect_secret_entries_skips_empty_disabled_and_plain() {
        let mut collection = Collection::new("Filtered");
        collection.root.variables.push(secret_variable("empty", ""));
        collection
            .root
            .variables
            .push(disabled_secret("disabled", "hidden"));
        collection
            .root
            .variables
            .push(Variable::new("plain", "visible"));
        collection
            .root
            .variables
            .push(secret_variable("kept", "kept-value"));

        let entries = collect_secret_entries(&collection);

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].key.scope, SecretScope::Collection);
        assert_eq!(entries[0].key.name, "kept");
        assert_eq!(entries[0].value, "kept-value");
    }

    #[test]
    fn collect_secret_requirements_includes_empty_secrets() {
        let mut collection = Collection::new("Requirements");
        collection
            .root
            .variables
            .push(secret_variable("empty_token", ""));
        collection
            .root
            .variables
            .push(secret_variable("filled_token", "filled-secret"));

        let entries = collect_secret_requirements(&collection);
        let summary: Vec<(SecretScope, String, String)> = entries
            .into_iter()
            .map(|entry| (entry.key.scope, entry.key.name, entry.value))
            .collect();

        assert_eq!(
            summary,
            vec![
                (
                    SecretScope::Collection,
                    String::from("empty_token"),
                    String::new()
                ),
                (
                    SecretScope::Collection,
                    String::from("filled_token"),
                    String::from("filled-secret")
                ),
            ]
        );
    }

    #[test]
    fn collect_secret_requirements_skips_disabled_and_plain() {
        let mut collection = Collection::new("FilteredRequirements");
        collection
            .root
            .variables
            .push(disabled_secret("disabled_empty", ""));
        collection
            .root
            .variables
            .push(disabled_secret("disabled_filled", "hidden"));
        collection
            .root
            .variables
            .push(Variable::new("plain", "visible"));
        collection
            .root
            .variables
            .push(secret_variable("required", ""));

        let entries = collect_secret_requirements(&collection);

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].key.scope, SecretScope::Collection);
        assert_eq!(entries[0].key.name, "required");
        assert_eq!(entries[0].value, "");
    }

    #[test]
    fn collect_secret_requirements_matches_entries_order_for_filled_secrets() {
        let mut collection = Collection::new("Ordering");
        collection
            .root
            .variables
            .push(secret_variable("root_token", "root-value"));
        collection.environments.push(Environment {
            name: String::from("Dev"),
            variables: vec![secret_variable("env_token", "env-value")],
        });
        collection.environments.push(Environment {
            name: String::from("Prod"),
            variables: vec![secret_variable("prod_token", "prod-value")],
        });

        let mut folder = Folder::new("Auth");
        folder
            .variables
            .push(secret_variable("folder_token", "folder-value"));
        let mut nested = Folder::new("Nested");
        nested.id = Some(String::from("nested-id"));
        nested
            .variables
            .push(secret_variable("nested_token", "nested-value"));
        let mut request = Request::new(
            "Login",
            Method::new("POST"),
            "https://api.example.test/login",
        );
        request.id = Some(String::from("login-id"));
        request
            .variables
            .push(secret_variable("request_token", "request-value"));
        request
            .post_response_variables
            .push(secret_variable("response_token", "response-value"));
        nested.items.push(Item::Request(Box::new(request)));
        folder.items.push(Item::Folder(Box::new(nested)));
        collection.root.items.push(Item::Folder(Box::new(folder)));

        let entries = collect_secret_entries(&collection);
        let requirements = collect_secret_requirements(&collection);

        let entry_summary: Vec<(SecretScope, String)> = entries
            .into_iter()
            .map(|entry| (entry.key.scope, entry.key.name))
            .collect();
        let requirement_summary: Vec<(SecretScope, String)> = requirements
            .into_iter()
            .map(|entry| (entry.key.scope, entry.key.name))
            .collect();

        assert_eq!(requirement_summary, entry_summary);
        assert_eq!(requirement_summary.len(), 7);
    }

    #[test]
    fn collect_secret_entries_uses_ids_and_falls_back_to_paths() {
        let mut collection = Collection::new("Locators");

        let mut identified = Folder::new("Identified");
        identified.id = Some(String::from("folder-id"));
        identified
            .variables
            .push(secret_variable("identified_folder", "identified-folder"));
        let mut identified_request = Request::new(
            "Identified",
            Method::new("GET"),
            "https://api.example.test/identified",
        );
        identified_request.id = Some(String::from("request-id"));
        identified_request
            .variables
            .push(secret_variable("identified_request", "identified-request"));
        identified
            .items
            .push(Item::Request(Box::new(identified_request)));

        let mut anonymous = Folder::new("Auth");
        anonymous
            .variables
            .push(secret_variable("anonymous_folder", "anonymous-folder"));
        let mut anonymous_request = Request::new(
            "Login",
            Method::new("GET"),
            "https://api.example.test/login",
        );
        anonymous_request
            .variables
            .push(secret_variable("anonymous_request", "anonymous-request"));
        anonymous
            .items
            .push(Item::Request(Box::new(anonymous_request)));

        let mut empty_id = Folder::new("Empty");
        empty_id.id = Some(String::new());
        empty_id
            .variables
            .push(secret_variable("empty_id_folder", "empty-id-folder"));
        let mut empty_id_request =
            Request::new("Ping", Method::new("GET"), "https://api.example.test/ping");
        empty_id_request.id = Some(String::new());
        empty_id_request
            .variables
            .push(secret_variable("empty_id_request", "empty-id-request"));
        empty_id
            .items
            .push(Item::Request(Box::new(empty_id_request)));

        collection
            .root
            .items
            .push(Item::Folder(Box::new(identified)));
        collection
            .root
            .items
            .push(Item::Folder(Box::new(anonymous)));
        collection.root.items.push(Item::Folder(Box::new(empty_id)));

        let scopes: Vec<SecretScope> = collect_secret_entries(&collection)
            .into_iter()
            .map(|entry| entry.key.scope)
            .collect();

        assert_eq!(
            scopes,
            vec![
                SecretScope::Folder(String::from("folder-id")),
                SecretScope::Folder(String::from("Auth")),
                SecretScope::Folder(String::from("Empty")),
                SecretScope::Request(String::from("request-id")),
                SecretScope::Request(String::from("Auth/Login")),
                SecretScope::Request(String::from("Empty/Ping")),
            ]
        );
    }

    #[test]
    fn redact_secret_values_clears_only_secret_values() {
        let mut collection = Collection::new("Redact");
        collection
            .root
            .variables
            .push(secret_variable("root_secret", "root-value"));
        collection
            .root
            .variables
            .push(Variable::new("root_plain", "root-plain"));

        collection.environments.push(Environment {
            name: String::from("Dev"),
            variables: vec![
                secret_variable("env_secret", "env-value"),
                disabled_secret("env_disabled", "env-disabled"),
                Variable::new("env_plain", "env-plain"),
            ],
        });

        let mut folder = Folder::new("Auth");
        folder
            .variables
            .push(secret_variable("folder_secret", "folder-value"));
        folder
            .variables
            .push(Variable::new("folder_plain", "folder-plain"));

        let mut request = Request::new(
            "Login",
            Method::new("GET"),
            "https://api.example.test/login",
        );
        request
            .variables
            .push(secret_variable("request_secret", "request-value"));
        request
            .variables
            .push(Variable::new("request_plain", "request-plain"));
        request
            .post_response_variables
            .push(secret_variable("response_secret", "response-value"));
        folder.items.push(Item::Request(Box::new(request)));
        collection.root.items.push(Item::Folder(Box::new(folder)));

        let redacted = redact_secret_values(&collection);

        assert_variable(&redacted.root.variables[0], "root_secret", "", true);
        assert_variable(
            &redacted.root.variables[1],
            "root_plain",
            "root-plain",
            false,
        );

        let redacted_environment = &redacted.environments[0];
        assert_variable(&redacted_environment.variables[0], "env_secret", "", true);
        assert_variable(&redacted_environment.variables[1], "env_disabled", "", true);
        assert_variable(
            &redacted_environment.variables[2],
            "env_plain",
            "env-plain",
            false,
        );

        let Item::Folder(redacted_folder) = &redacted.root.items[0] else {
            panic!("expected folder");
        };
        assert_variable(&redacted_folder.variables[0], "folder_secret", "", true);
        assert_variable(
            &redacted_folder.variables[1],
            "folder_plain",
            "folder-plain",
            false,
        );

        let Item::Request(redacted_request) = &redacted_folder.items[0] else {
            panic!("expected request");
        };
        assert_variable(&redacted_request.variables[0], "request_secret", "", true);
        assert_variable(
            &redacted_request.variables[1],
            "request_plain",
            "request-plain",
            false,
        );
        assert_variable(
            &redacted_request.post_response_variables[0],
            "response_secret",
            "",
            true,
        );

        assert_variable(
            &collection.root.variables[0],
            "root_secret",
            "root-value",
            true,
        );
        assert_variable(
            &collection.environments[0].variables[0],
            "env_secret",
            "env-value",
            true,
        );
        assert_variable(
            &collection.environments[0].variables[1],
            "env_disabled",
            "env-disabled",
            true,
        );
    }

    #[test]
    fn clear_secret_values_clears_all_scopes() {
        let mut collection = Collection::new("Clear");
        collection
            .root
            .variables
            .push(secret_variable("root_secret", "root-value"));
        collection
            .root
            .variables
            .push(Variable::new("root_plain", "root-plain"));

        collection.environments.push(Environment {
            name: String::from("Dev"),
            variables: vec![
                secret_variable("env_secret", "env-value"),
                disabled_secret("env_disabled", "env-disabled"),
                Variable::new("env_plain", "env-plain"),
            ],
        });

        let mut folder = Folder::new("Auth");
        folder
            .variables
            .push(secret_variable("folder_secret", "folder-value"));
        folder
            .variables
            .push(Variable::new("folder_plain", "folder-plain"));

        let mut request = Request::new(
            "Login",
            Method::new("GET"),
            "https://api.example.test/login",
        );
        request
            .variables
            .push(secret_variable("request_secret", "request-value"));
        request
            .variables
            .push(Variable::new("request_plain", "request-plain"));
        request
            .post_response_variables
            .push(secret_variable("response_secret", "response-value"));
        folder.items.push(Item::Request(Box::new(request)));
        collection.root.items.push(Item::Folder(Box::new(folder)));

        clear_secret_values(&mut collection);

        assert_variable(&collection.root.variables[0], "root_secret", "", true);
        assert_variable(
            &collection.root.variables[1],
            "root_plain",
            "root-plain",
            false,
        );

        let environment = &collection.environments[0];
        assert_variable(&environment.variables[0], "env_secret", "", true);
        assert_variable(&environment.variables[1], "env_disabled", "", true);
        assert_variable(&environment.variables[2], "env_plain", "env-plain", false);

        let Item::Folder(folder) = &collection.root.items[0] else {
            panic!("expected folder");
        };
        assert_variable(&folder.variables[0], "folder_secret", "", true);
        assert_variable(&folder.variables[1], "folder_plain", "folder-plain", false);

        let Item::Request(request) = &folder.items[0] else {
            panic!("expected request");
        };
        assert_variable(&request.variables[0], "request_secret", "", true);
        assert_variable(&request.variables[1], "request_plain", "request-plain", false);
        assert_variable(
            &request.post_response_variables[0],
            "response_secret",
            "",
            true,
        );
    }

    #[derive(Default)]
    struct RecordingStore {
        entries: std::cell::RefCell<std::collections::BTreeMap<String, String>>,
    }

    impl SecretStore for RecordingStore {
        fn get(&self, collection_id: &str, key: &SecretKey) -> TeamResult<Option<String>> {
            Ok(self
                .entries
                .borrow()
                .get(&account_name(collection_id, key))
                .cloned())
        }

        fn set(&self, collection_id: &str, key: &SecretKey, value: &str) -> TeamResult<()> {
            self.entries
                .borrow_mut()
                .insert(account_name(collection_id, key), value.to_string());
            Ok(())
        }

        fn delete(&self, collection_id: &str, key: &SecretKey) -> TeamResult<()> {
            self.entries
                .borrow_mut()
                .remove(&account_name(collection_id, key));
            Ok(())
        }
    }

    #[test]
    fn store_secret_entries_saves_only_filled_values() {
        let mut collection = Collection::new("Store");
        collection
            .root
            .variables
            .push(secret_variable("filled", "filled-secret"));
        collection
            .root
            .variables
            .push(secret_variable("empty", ""));
        collection
            .root
            .variables
            .push(disabled_secret("disabled", "disabled-secret"));
        collection
            .root
            .variables
            .push(Variable::new("plain", "plain-value"));

        let store = RecordingStore::default();
        let saved = store_secret_entries(&collection, &store, "collection-1")
            .expect("store secret entries");

        assert_eq!(saved, 1);

        let entries = store.entries.borrow();
        assert_eq!(entries.len(), 1);
        let filled_key = SecretKey {
            scope: SecretScope::Collection,
            name: String::from("filled"),
        };
        assert_eq!(
            entries.get(&account_name("collection-1", &filled_key)),
            Some(&String::from("filled-secret"))
        );
    }

    #[test]
    fn store_then_clear_then_resolve_restores_values() {
        use crate::resolve::resolve_collection;
        use crate::secrets::store::test_support::TempTarget;

        let target = TempTarget::new("secrets-roundtrip");
        let store = FileStore::new(target.path().join("secrets.local.json"));

        let mut collection = Collection::new("RoundTrip");
        collection
            .root
            .variables
            .push(secret_variable("root_token", "root-secret"));
        collection.environments.push(Environment {
            name: String::from("Dev"),
            variables: vec![secret_variable("env_token", "env-secret")],
        });

        let mut folder = Folder::new("Auth");
        folder
            .variables
            .push(secret_variable("folder_token", "folder-secret"));
        let mut request = Request::new(
            "Login",
            Method::new("POST"),
            "https://api.example.test/login",
        );
        request
            .variables
            .push(secret_variable("request_token", "request-secret"));
        request
            .post_response_variables
            .push(secret_variable("response_token", "response-secret"));
        folder.items.push(Item::Request(Box::new(request)));
        collection.root.items.push(Item::Folder(Box::new(folder)));

        let saved = store_secret_entries(&collection, &store, "collection-1")
            .expect("store secret entries");
        assert_eq!(saved, 5);

        clear_secret_values(&mut collection);
        assert_eq!(collection.root.variables[0].value, "");

        let resolved = resolve_collection(
            &collection,
            Some("Dev"),
            &store,
            &LocalOverrides::default(),
            "collection-1",
        )
        .expect("resolve collection");

        assert_eq!(resolved.collection.root.variables[0].value, "root-secret");
        assert_eq!(
            resolved.collection.environments[0].variables[0].value,
            "env-secret"
        );

        let Item::Folder(resolved_folder) = &resolved.collection.root.items[0] else {
            panic!("expected folder");
        };
        assert_eq!(resolved_folder.variables[0].value, "folder-secret");

        let Item::Request(resolved_request) = &resolved_folder.items[0] else {
            panic!("expected request");
        };
        assert_eq!(resolved_request.variables[0].value, "request-secret");
        assert_eq!(
            resolved_request.post_response_variables[0].value,
            "response-secret"
        );
        assert!(resolved.missing.is_empty());
    }
}

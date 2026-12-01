use crate::error::TeamResult;
use crate::secrets::{
    collect_secret_requirements, LocalOverrides, SecretKey, SecretScope, SecretStore,
};
use cottonapi_core::{Collection, Folder, Item, Variable};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedCollection {
    pub collection: Collection,
    pub missing: Vec<SecretKey>,
}

pub fn resolve_collection(
    collection: &Collection,
    active_env: Option<&str>,
    store: &dyn SecretStore,
    local_overrides: &LocalOverrides,
    collection_id: &str,
) -> TeamResult<ResolvedCollection> {
    let mut resolved = collection.clone();
    let mut missing = BTreeSet::new();
    let mut secret_values = BTreeMap::new();

    for entry in collect_secret_requirements(collection) {
        if !scope_is_active(&entry.key.scope, active_env) {
            continue;
        }

        match store.get(collection_id, &entry.key)? {
            Some(value) => {
                secret_values.insert(entry.key.name.clone(), value);
            }
            None if !entry.value.is_empty() => {
                secret_values.insert(entry.key.name.clone(), entry.value.clone());
            }
            None => {
                missing.insert(entry.key);
            }
        }
    }

    apply_values(&mut resolved, &secret_values);

    let mut additions = Vec::new();
    for (name, value) in &local_overrides.variables {
        if apply_named_value(&mut resolved, name, value) == 0 {
            additions.push(Variable::new(name.clone(), value.clone()));
        }
    }
    resolved.root.variables.extend(additions);

    Ok(ResolvedCollection {
        collection: resolved,
        missing: missing.into_iter().collect(),
    })
}

fn scope_is_active(scope: &SecretScope, active_env: Option<&str>) -> bool {
    match scope {
        SecretScope::Environment(name) => {
            active_env.is_some_and(|active| name.eq_ignore_ascii_case(active))
        }
        _ => true,
    }
}

fn apply_values(collection: &mut Collection, values: &BTreeMap<String, String>) {
    apply_to_folder(&mut collection.root, values);
    for environment in &mut collection.environments {
        apply_to_variables(&mut environment.variables, values);
    }
}

fn apply_to_folder(folder: &mut Folder, values: &BTreeMap<String, String>) {
    apply_to_variables(&mut folder.variables, values);
    for item in &mut folder.items {
        match item {
            Item::Folder(subfolder) => apply_to_folder(subfolder, values),
            Item::Request(request) => {
                apply_to_variables(&mut request.variables, values);
                apply_to_variables(&mut request.post_response_variables, values);
            }
        }
    }
}

fn apply_to_variables(variables: &mut [Variable], values: &BTreeMap<String, String>) {
    for variable in variables {
        if let Some(value) = values.get(&variable.name) {
            variable.value = value.clone();
        }
    }
}

fn apply_named_value(collection: &mut Collection, name: &str, value: &str) -> usize {
    let mut applied = apply_named_to_folder(&mut collection.root, name, value);
    for environment in &mut collection.environments {
        applied += apply_named_to_variables(&mut environment.variables, name, value);
    }
    applied
}

fn apply_named_to_folder(folder: &mut Folder, name: &str, value: &str) -> usize {
    let mut applied = apply_named_to_variables(&mut folder.variables, name, value);
    for item in &mut folder.items {
        match item {
            Item::Folder(subfolder) => {
                applied += apply_named_to_folder(subfolder, name, value);
            }
            Item::Request(request) => {
                applied += apply_named_to_variables(&mut request.variables, name, value);
                applied +=
                    apply_named_to_variables(&mut request.post_response_variables, name, value);
            }
        }
    }
    applied
}

fn apply_named_to_variables(variables: &mut [Variable], name: &str, value: &str) -> usize {
    let mut applied = 0;
    for variable in variables
        .iter_mut()
        .filter(|variable| variable.name == name)
    {
        variable.value = value.to_string();
        applied += 1;
    }
    applied
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::account_name;
    use cottonapi_core::{Environment, Method, Request};

    #[derive(Default)]
    struct FakeStore {
        values: BTreeMap<String, String>,
    }

    impl FakeStore {
        fn insert(&mut self, collection_id: &str, key: SecretKey, value: &str) {
            self.values
                .insert(account_name(collection_id, &key), value.to_string());
        }
    }

    impl SecretStore for FakeStore {
        fn get(&self, collection_id: &str, key: &SecretKey) -> TeamResult<Option<String>> {
            Ok(self.values.get(&account_name(collection_id, key)).cloned())
        }

        fn set(&self, _collection_id: &str, _key: &SecretKey, _value: &str) -> TeamResult<()> {
            Ok(())
        }

        fn delete(&self, _collection_id: &str, _key: &SecretKey) -> TeamResult<()> {
            Ok(())
        }
    }

    fn secret(name: &str, value: &str) -> Variable {
        Variable {
            name: name.to_string(),
            value: value.to_string(),
            enabled: true,
            expression: false,
            secret: true,
        }
    }

    fn key(scope: SecretScope, name: &str) -> SecretKey {
        SecretKey {
            scope,
            name: name.to_string(),
        }
    }

    fn resolve(
        collection: &Collection,
        active_env: Option<&str>,
        store: &FakeStore,
    ) -> ResolvedCollection {
        resolve_collection(
            collection,
            active_env,
            store,
            &LocalOverrides::default(),
            "collection-1",
        )
        .expect("resolve collection")
    }

    #[test]
    fn resolve_fills_secret_from_store() {
        let mut collection = Collection::new("Secrets");
        collection.root.variables.push(secret("root_token", ""));
        collection.environments.push(Environment {
            name: String::from("Dev"),
            variables: vec![secret("env_token", "")],
        });

        let mut folder = Folder::new("Auth");
        folder.variables.push(secret("folder_token", ""));
        let mut request = Request::new(
            "Login",
            Method::new("POST"),
            "https://api.example.test/login",
        );
        request.variables.push(secret("request_token", ""));
        folder.items.push(Item::Request(Box::new(request)));
        collection.root.items.push(Item::Folder(Box::new(folder)));

        let mut store = FakeStore::default();
        store.insert(
            "collection-1",
            key(SecretScope::Collection, "root_token"),
            "root-secret",
        );
        store.insert(
            "collection-1",
            key(SecretScope::Environment(String::from("Dev")), "env_token"),
            "env-secret",
        );
        store.insert(
            "collection-1",
            key(SecretScope::Folder(String::from("Auth")), "folder_token"),
            "folder-secret",
        );
        store.insert(
            "collection-1",
            key(
                SecretScope::Request(String::from("Auth/Login")),
                "request_token",
            ),
            "request-secret",
        );

        let resolved = resolve(&collection, Some("dev"), &store);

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
        assert!(resolved.missing.is_empty());
    }

    #[test]
    fn resolve_ignores_inactive_environment_secrets() {
        let mut collection = Collection::new("Environments");
        collection.environments.push(Environment {
            name: String::from("Dev"),
            variables: vec![secret("dev_token", "")],
        });
        collection.environments.push(Environment {
            name: String::from("Prod"),
            variables: vec![secret("prod_token", "")],
        });

        let mut store = FakeStore::default();
        store.insert(
            "collection-1",
            key(SecretScope::Environment(String::from("Dev")), "dev_token"),
            "dev-secret",
        );
        store.insert(
            "collection-1",
            key(SecretScope::Environment(String::from("Prod")), "prod_token"),
            "prod-secret",
        );

        let resolved = resolve(&collection, Some("PROD"), &store);

        assert_eq!(resolved.collection.environments[0].variables[0].value, "");
        assert_eq!(
            resolved.collection.environments[1].variables[0].value,
            "prod-secret"
        );
        assert!(resolved.missing.is_empty());
    }

    #[test]
    fn resolve_reports_missing_secrets() {
        let mut collection = Collection::new("Missing");
        collection.root.variables.push(secret("zeta_token", ""));
        let mut request = Request::new(
            "Login",
            Method::new("GET"),
            "https://api.example.test/login",
        );
        request.variables.push(secret("alpha_token", ""));
        request
            .post_response_variables
            .push(secret("alpha_token", ""));
        collection.root.items.push(Item::Request(Box::new(request)));

        let resolved = resolve(&collection, None, &FakeStore::default());

        assert_eq!(
            resolved.missing,
            vec![
                key(SecretScope::Collection, "zeta_token"),
                key(SecretScope::Request(String::from("Login")), "alpha_token"),
            ]
        );
    }

    #[test]
    fn resolve_uses_in_memory_secret_when_store_missing() {
        let mut collection = Collection::new("InMemory");
        collection
            .root
            .variables
            .push(secret("in_memory", "in-memory-value"));

        let resolved = resolve(&collection, None, &FakeStore::default());

        assert_eq!(
            resolved.collection.root.variables[0].value,
            "in-memory-value"
        );
        assert!(resolved.missing.is_empty());
    }

    #[test]
    fn resolve_secret_wins_over_file_values_with_same_name() {
        let mut collection = Collection::new("Shared");
        collection.root.variables.push(secret("shared", ""));
        let mut request = Request::new("Ping", Method::new("GET"), "https://api.example.test/ping");
        request
            .variables
            .push(Variable::new("shared", "request-value"));
        collection.root.items.push(Item::Request(Box::new(request)));

        let mut store = FakeStore::default();
        store.insert(
            "collection-1",
            key(SecretScope::Collection, "shared"),
            "secret-value",
        );

        let resolved = resolve(&collection, None, &store);

        assert_eq!(resolved.collection.root.variables[0].value, "secret-value");
        let Item::Request(resolved_request) = &resolved.collection.root.items[0] else {
            panic!("expected request");
        };
        assert_eq!(resolved_request.variables[0].value, "secret-value");
        assert!(!resolved_request.variables[0].secret);
    }

    #[test]
    fn resolve_local_override_wins_over_secret_and_adds_missing_name() {
        let mut collection = Collection::new("Local");
        collection.root.variables.push(secret("token", ""));

        let mut store = FakeStore::default();
        store.insert(
            "collection-1",
            key(SecretScope::Collection, "token"),
            "secret-value",
        );

        let mut overrides = LocalOverrides::default();
        overrides
            .variables
            .insert(String::from("token"), String::from("override-value"));
        overrides
            .variables
            .insert(String::from("added"), String::from("added-value"));

        let resolved = resolve_collection(&collection, None, &store, &overrides, "collection-1")
            .expect("resolve collection");

        assert_eq!(
            resolved.collection.root.variables[0].value,
            "override-value"
        );
        let added = resolved
            .collection
            .root
            .variables
            .iter()
            .find(|variable| variable.name == "added")
            .expect("added variable");
        assert_eq!(added.value, "added-value");
        assert!(added.enabled);
        assert!(!added.secret);
    }

    #[test]
    fn resolve_does_not_mutate_input_collection() {
        let mut collection = Collection::new("Immutable");
        collection.root.variables.push(secret("token", ""));
        let mut request = Request::new("Ping", Method::new("GET"), "https://api.example.test/ping");
        request
            .variables
            .push(Variable::new("token", "request-value"));
        collection.root.items.push(Item::Request(Box::new(request)));

        let mut store = FakeStore::default();
        store.insert(
            "collection-1",
            key(SecretScope::Collection, "token"),
            "secret-value",
        );

        let resolved = resolve(&collection, None, &store);

        assert_eq!(collection.root.variables[0].value, "");
        let Item::Request(original_request) = &collection.root.items[0] else {
            panic!("expected request");
        };
        assert_eq!(original_request.variables[0].value, "request-value");
        assert_eq!(resolved.collection.root.variables[0].value, "secret-value");
    }

    #[test]
    fn resolve_is_deterministic() {
        let mut collection = Collection::new("Deterministic");
        collection.root.variables.push(secret("root_token", ""));
        collection.environments.push(Environment {
            name: String::from("Dev"),
            variables: vec![secret("env_token", "")],
        });
        let mut folder = Folder::new("Auth");
        folder.variables.push(secret("folder_token", ""));
        let mut request = Request::new(
            "Login",
            Method::new("POST"),
            "https://api.example.test/login",
        );
        request.variables.push(secret("request_token", ""));
        folder.items.push(Item::Request(Box::new(request)));
        collection.root.items.push(Item::Folder(Box::new(folder)));

        let mut store = FakeStore::default();
        store.insert(
            "collection-1",
            key(SecretScope::Collection, "root_token"),
            "root-secret",
        );
        store.insert(
            "collection-1",
            key(SecretScope::Environment(String::from("Dev")), "env_token"),
            "env-secret",
        );

        let first = resolve(&collection, Some("dev"), &store);
        let second = resolve(&collection, Some("dev"), &store);

        assert_eq!(first.collection, second.collection);
        assert_eq!(first.missing, second.missing);
        assert_eq!(
            first.missing,
            vec![
                key(SecretScope::Folder(String::from("Auth")), "folder_token"),
                key(
                    SecretScope::Request(String::from("Auth/Login")),
                    "request_token"
                ),
            ]
        );
    }
}

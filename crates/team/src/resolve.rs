use crate::error::TeamResult;
use crate::secrets::{
    join_path, locator, LocalOverrides, SecretKey, SecretScope, SecretStore,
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

    let mut collection_secrets = BTreeMap::new();
    resolve_scope_variables(
        &resolved.root.variables,
        &SecretScope::Collection,
        store,
        collection_id,
        &mut collection_secrets,
        &mut missing,
    )?;

    let active_env_index = active_env.and_then(|active| {
        resolved
            .environments
            .iter()
            .position(|env| env.name.eq_ignore_ascii_case(active))
    });

    let mut base_secrets = collection_secrets.clone();
    if let Some(index) = active_env_index {
        let env = &resolved.environments[index];
        resolve_scope_variables(
            &env.variables,
            &SecretScope::Environment(env.name.clone()),
            store,
            collection_id,
            &mut base_secrets,
            &mut missing,
        )?;
    }

    apply_to_variables(&mut resolved.root.variables, &collection_secrets);
    if let Some(index) = active_env_index {
        apply_to_variables(&mut resolved.environments[index].variables, &base_secrets);
    }

    resolve_folder_children(
        &mut resolved.root,
        "",
        &base_secrets,
        store,
        collection_id,
        &mut missing,
    )?;

    let mut additions = Vec::new();
    for (name, value) in &local_overrides.variables {
        let mut applied_active_base =
            apply_named_to_variables(&mut resolved.root.variables, name, value);
        if let Some(index) = active_env_index {
            applied_active_base +=
                apply_named_to_variables(&mut resolved.environments[index].variables, name, value);
        }
        apply_named_to_descendants(&mut resolved.root, name, value);
        if applied_active_base == 0 {
            additions.push(Variable::new(name.clone(), value.clone()));
        }
    }
    resolved.root.variables.extend(additions);

    Ok(ResolvedCollection {
        collection: resolved,
        missing: missing.into_iter().collect(),
    })
}

fn resolve_scope_variables(
    variables: &[Variable],
    scope: &SecretScope,
    store: &dyn SecretStore,
    collection_id: &str,
    values: &mut BTreeMap<String, String>,
    missing: &mut BTreeSet<SecretKey>,
) -> TeamResult<()> {
    for variable in variables
        .iter()
        .filter(|variable| variable.enabled && variable.secret)
    {
        let key = SecretKey {
            scope: scope.clone(),
            name: variable.name.clone(),
        };
        match store.get(collection_id, &key)? {
            Some(value) => {
                values.insert(variable.name.clone(), value);
            }
            None if !variable.value.is_empty() => {
                values.insert(variable.name.clone(), variable.value.clone());
            }
            None => {
                missing.insert(key);
            }
        }
    }

    Ok(())
}

fn resolve_folder_children(
    folder: &mut Folder,
    parent_path: &str,
    inherited: &BTreeMap<String, String>,
    store: &dyn SecretStore,
    collection_id: &str,
    missing: &mut BTreeSet<SecretKey>,
) -> TeamResult<()> {
    for item in &mut folder.items {
        match item {
            Item::Folder(subfolder) => {
                let path = join_path(parent_path, &subfolder.name);
                let scope = SecretScope::Folder(locator(subfolder.id.as_deref(), &path));
                let mut folder_effective = inherited.clone();
                resolve_scope_variables(
                    &subfolder.variables,
                    &scope,
                    store,
                    collection_id,
                    &mut folder_effective,
                    missing,
                )?;
                apply_to_variables(&mut subfolder.variables, &folder_effective);
                resolve_folder_children(
                    subfolder,
                    &path,
                    &folder_effective,
                    store,
                    collection_id,
                    missing,
                )?;
            }
            Item::Request(request) => {
                let path = join_path(parent_path, &request.name);
                let scope = SecretScope::Request(locator(request.id.as_deref(), &path));
                let mut request_effective = inherited.clone();
                resolve_scope_variables(
                    &request.variables,
                    &scope,
                    store,
                    collection_id,
                    &mut request_effective,
                    missing,
                )?;
                resolve_scope_variables(
                    &request.post_response_variables,
                    &scope,
                    store,
                    collection_id,
                    &mut request_effective,
                    missing,
                )?;
                apply_to_variables(&mut request.variables, &request_effective);
                apply_to_variables(&mut request.post_response_variables, &request_effective);
            }
        }
    }

    Ok(())
}

fn apply_to_variables(variables: &mut [Variable], values: &BTreeMap<String, String>) {
    for variable in variables {
        if let Some(value) = values.get(&variable.name) {
            variable.value = value.clone();
        }
    }
}

fn apply_named_to_descendants(folder: &mut Folder, name: &str, value: &str) {
    for item in &mut folder.items {
        match item {
            Item::Folder(subfolder) => {
                apply_named_to_variables(&mut subfolder.variables, name, value);
                apply_named_to_descendants(subfolder, name, value);
            }
            Item::Request(request) => {
                apply_named_to_variables(&mut request.variables, name, value);
                apply_named_to_variables(&mut request.post_response_variables, name, value);
            }
        }
    }
}

fn apply_named_to_variables(variables: &mut [Variable], name: &str, value: &str) -> usize {
    let mut applied = 0;
    for variable in variables
        .iter_mut()
        .filter(|variable| variable.name == name)
    {
        variable.value = value.to_string();
        if variable.enabled {
            applied += 1;
        }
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

    #[test]
    fn resolve_isolates_same_named_secrets_across_sibling_requests() {
        let mut collection = Collection::new("SiblingSecrets");
        let mut req1 = Request::new("First", Method::new("GET"), "https://api.example.test/one");
        req1.id = Some(String::from("req-1"));
        req1.variables.push(secret("api_key", ""));

        let mut req2 = Request::new("Second", Method::new("GET"), "https://api.example.test/two");
        req2.id = Some(String::from("req-2"));
        req2.variables.push(secret("api_key", ""));

        collection.root.items.push(Item::Request(Box::new(req1)));
        collection.root.items.push(Item::Request(Box::new(req2)));

        let mut store = FakeStore::default();
        store.insert(
            "collection-1",
            key(SecretScope::Request(String::from("req-1")), "api_key"),
            "first-secret",
        );
        store.insert(
            "collection-1",
            key(SecretScope::Request(String::from("req-2")), "api_key"),
            "second-secret",
        );

        let resolved = resolve(&collection, None, &store);

        let Item::Request(resolved_1) = &resolved.collection.root.items[0] else {
            panic!("expected first request");
        };
        let Item::Request(resolved_2) = &resolved.collection.root.items[1] else {
            panic!("expected second request");
        };
        assert_eq!(resolved_1.variables[0].value, "first-secret");
        assert_eq!(resolved_2.variables[0].value, "second-secret");
    }

    #[test]
    fn resolve_does_not_leak_request_secret_to_other_scopes() {
        let mut collection = Collection::new("NoLeak");
        collection
            .root
            .variables
            .push(Variable::new("api_key", "root-plain"));

        let mut req1 = Request::new("WithSecret", Method::new("GET"), "https://api.example.test/1");
        req1.id = Some(String::from("req-secret"));
        req1.variables.push(secret("api_key", ""));

        let mut req2 = Request::new("Plain", Method::new("GET"), "https://api.example.test/2");
        req2.id = Some(String::from("req-plain"));
        req2.variables.push(Variable::new("api_key", "req2-plain"));

        collection.root.items.push(Item::Request(Box::new(req1)));
        collection.root.items.push(Item::Request(Box::new(req2)));

        let mut store = FakeStore::default();
        store.insert(
            "collection-1",
            key(SecretScope::Request(String::from("req-secret")), "api_key"),
            "only-for-req1",
        );

        let resolved = resolve(&collection, None, &store);

        assert_eq!(resolved.collection.root.variables[0].value, "root-plain");
        let Item::Request(resolved_1) = &resolved.collection.root.items[0] else {
            panic!("expected first request");
        };
        let Item::Request(resolved_2) = &resolved.collection.root.items[1] else {
            panic!("expected second request");
        };
        assert_eq!(resolved_1.variables[0].value, "only-for-req1");
        assert_eq!(resolved_2.variables[0].value, "req2-plain");
    }

    #[test]
    fn resolve_local_override_applies_when_name_exists_only_in_inactive_env() {
        let mut collection = Collection::new("InactiveOverride");
        collection.environments.push(Environment {
            name: String::from("Staging"),
            variables: vec![Variable::new("api_url", "https://staging.example.test")],
        });
        collection.environments.push(Environment {
            name: String::from("Prod"),
            variables: vec![Variable::new("other", "value")],
        });

        let mut overrides = LocalOverrides::default();
        overrides
            .variables
            .insert(String::from("api_url"), String::from("https://local.example.test"));

        let resolved = resolve_collection(
            &collection,
            Some("Prod"),
            &FakeStore::default(),
            &overrides,
            "collection-1",
        )
        .expect("resolve collection");

        assert_eq!(
            resolved.collection.environments[0].variables[0].value,
            "https://staging.example.test"
        );
        let root_override = resolved
            .collection
            .root
            .variables
            .iter()
            .find(|variable| variable.name == "api_url")
            .expect("root override");
        assert_eq!(root_override.value, "https://local.example.test");
        assert!(root_override.enabled);
    }
}

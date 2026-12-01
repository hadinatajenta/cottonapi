use std::path::Path;

use cottonapi_core::{Collection, Folder, Item};
use cottonapi_engine::ExecutionContext;
use cottonapi_team::resolve::resolve_collection;
use cottonapi_team::secrets::{
    load_local_overrides, local_overrides_path, LayeredStore, SecretStore,
};

use crate::state::{CollectionEntry, RequestTabState, WorkspaceState};

pub fn resolved_with_store(
    entry: &CollectionEntry,
    active_env: Option<&str>,
    store: &dyn SecretStore,
) -> Result<Collection, String> {
    let Some(repository) = repository(entry) else {
        return Ok(entry.collection.clone());
    };

    let overrides = load_local_overrides(&local_overrides_path(repository))
        .map_err(|error| format!("secret resolution failed: {error}"))?;
    let resolved = resolve_collection(
        &entry.collection,
        active_env,
        store,
        &overrides,
        &collection_id(entry),
    )
    .map_err(|error| format!("secret resolution failed: {error}"))?;

    Ok(resolved.collection)
}

pub fn resolved_for_entry(
    entry: &CollectionEntry,
    active_env: Option<&str>,
) -> Result<Collection, String> {
    match repository(entry) {
        Some(repository) => {
            let store = LayeredStore::open(repository);
            resolved_with_store(entry, active_env, &store)
        }
        None => Ok(entry.collection.clone()),
    }
}

pub fn execution_context_for_tab(
    state: &WorkspaceState,
    tab: &RequestTabState,
) -> Result<ExecutionContext, String> {
    let Some(reference) = &tab.source else {
        return Ok(state.execution_context_for_tab(tab));
    };
    let Some(entry) = state.collections.get(reference.collection_idx) else {
        return Ok(state.execution_context_for_tab(tab));
    };
    if repository(entry).is_none() {
        return Ok(state.execution_context_for_tab(tab));
    }

    let resolved = resolved_for_entry(entry, state.active_env.as_deref())?;
    let ancestor_path = &reference.path[..reference.path.len().saturating_sub(1)];
    let ancestors = collect_folder_ancestors(&resolved.root, ancestor_path);

    Ok(ExecutionContext::from_collection_path(
        &resolved,
        &ancestors,
        state.active_env.as_deref(),
    ))
}

pub fn collection_for_run(
    entry: &CollectionEntry,
    active_env: Option<&str>,
) -> Result<Collection, String> {
    resolved_for_entry(entry, active_env)
}

fn repository(entry: &CollectionEntry) -> Option<&Path> {
    if entry.source_kind != "team" {
        return None;
    }

    entry
        .source_path
        .as_deref()
        .filter(|path| !path.as_os_str().is_empty())
}

fn collection_id(entry: &CollectionEntry) -> String {
    match entry.collection.root.id.as_deref() {
        Some(id) if !id.is_empty() => id.to_string(),
        _ => entry.id.clone(),
    }
}

fn collect_folder_ancestors<'a>(root: &'a Folder, path: &[usize]) -> Vec<&'a Folder> {
    let mut ancestors = Vec::with_capacity(path.len());
    let mut current = root;

    for &index in path {
        let Some(Item::Folder(folder)) = current.items.get(index) else {
            break;
        };
        ancestors.push(folder.as_ref());
        current = folder;
    }

    ancestors
}

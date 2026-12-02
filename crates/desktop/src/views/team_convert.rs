use std::path::Path;

use cottonapi_core::Collection;
use cottonapi_team::convert::{convert_collection, ConvertOptions, GitInit};
use cottonapi_team::git::is_merge_or_rebase_in_progress;
use cottonapi_team::git::runner::GitRunner;
use cottonapi_team::layout::{read_collection, write_collection_over};
use cottonapi_team::merge::merge_state_path;
use cottonapi_team::secrets::{
    clear_secret_values, collect_secret_entries, store_secret_entries, LayeredStore,
};
use cottonapi_team::{save_team_config, team_config_path, TeamConfig, TeamMember};

use crate::state::{CollectionEntry, WorkspaceState};

pub fn pick_and_convert(entry: &mut CollectionEntry) -> Option<Result<String, String>> {
    let target = rfd::FileDialog::new().pick_folder()?;
    Some(convert_entry(entry, &target))
}

fn convert_entry(entry: &mut CollectionEntry, target: &Path) -> Result<String, String> {
    let outcome = convert_collection(&mut entry.collection, target, &ConvertOptions::default())
        .map_err(|error| format!("convert failed: {error}"))?;

    if !team_config_path(target).exists() {
        let creator = crate::views::team_perms::current_user(target);
        let config = TeamConfig {
            members: vec![TeamMember {
                name: creator,
                role: String::from("admin"),
            }],
            ..TeamConfig::default()
        };
        save_team_config(target, &config)
            .map_err(|error| format!("team config failed: {error}"))?;
    }
    crate::views::team_perms::invalidate_cache(target);

    entry.source_path = Some(target.to_path_buf());
    entry.source_kind = String::from("team");

    let git_status = match outcome.git {
        GitInit::Initialized => String::from("git repository initialized"),
        GitInit::Skipped => String::from("git initialization skipped"),
        GitInit::Failed(message) => format!("git setup failed: {message}"),
    };

    let mut message = format!(
        "Converted `{}` to a team collection at {} ({git_status})",
        entry.collection.name,
        target.display()
    );

    if !collect_secret_entries(&entry.collection).is_empty() {
        let store = LayeredStore::open(target);
        match store_secret_entries(&entry.collection, &store, &collection_id(entry)) {
            Ok(saved_count) => {
                clear_secret_values(&mut entry.collection);
                message.push_str(&format!("; {saved_count} secret values saved"));
            }
            Err(error) => {
                message.push_str(&format!("; secret store failed: {error}"));
            }
        }
    }

    Ok(message)
}

fn collection_id(entry: &CollectionEntry) -> String {
    match entry.collection.root.id.as_deref() {
        Some(id) if !id.is_empty() => id.to_string(),
        _ => entry.id.clone(),
    }
}

pub fn refresh_team_collection(path: &Path) -> Result<Collection, String> {
    read_collection(path).map_err(|error| error.to_string())
}

pub fn sync_team_collection(entry: &mut CollectionEntry) -> Result<bool, String> {
    if entry.source_kind != "team" {
        return Ok(false);
    }

    let Some(path) = entry
        .source_path
        .as_deref()
        .filter(|path| !path.as_os_str().is_empty())
    else {
        return Ok(false);
    };

    if !path.is_dir() || !path.join("cotton.json").is_file() {
        return Ok(false);
    }

    if merge_state_path(path).is_file() || is_merge_or_rebase_in_progress(&GitRunner::new(path)) {
        return Ok(false);
    }

    write_collection_over(&mut entry.collection, path).map_err(|error| error.to_string())?;
    Ok(true)
}

pub fn sync_all_team_collections(state: &mut WorkspaceState) {
    for entry in &mut state.collections {
        if sync_team_collection(entry).is_ok_and(|synced| synced) {
            if let Some(path) = entry.source_path.as_deref() {
                crate::views::team_git::refresh_status(path);
            }
        }
    }
}

pub fn reload_team_collections_from_disk(state: &mut WorkspaceState) {
    for entry in &mut state.collections {
        if entry.source_kind != "team" {
            continue;
        }
        let Some(path) = entry
            .source_path
            .as_deref()
            .filter(|path| path.is_dir() && path.join("cotton.json").is_file())
        else {
            continue;
        };
        if merge_state_path(path).is_file() || is_merge_or_rebase_in_progress(&GitRunner::new(path))
        {
            continue;
        }
        if let Ok(loaded) = read_collection(path) {
            entry.collection = loaded;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cottonapi_core::{Item, Method, Request};
    use cottonapi_team::layout::read_collection;
    use cottonapi_team::load_team_config;
    use cottonapi_team::merge::{merge_collections, save_merge_state};
    use std::fs;
    use std::path::PathBuf;

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "cottonapi-team-convert-{label}-{}",
                cottonapi_team::new_id()
            ));
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn convert_entry_creates_admin_team_config() {
        let dir = TempDir::new("admin-config");
        let mut collection = Collection::new("TeamAPI");
        collection.root.items.push(Item::Request(Box::new(
            Request::new("Ping", Method::new("GET"), "https://api.example.test/ping"),
        )));
        let mut entry = CollectionEntry {
            id: String::from("col-admin"),
            collection,
            source_path: None,
            source_kind: String::from("workspace"),
        };

        convert_entry(&mut entry, &dir.path).expect("convert entry");

        let config = load_team_config(&dir.path).expect("load team config");
        let expected_user = crate::views::team_perms::current_user(&dir.path);
        assert_eq!(config.members.len(), 1);
        assert_eq!(config.members[0].name, expected_user);
        assert_eq!(config.members[0].role, "admin");
        let permissions = crate::views::team_perms::for_entry(&entry).expect("permissions");
        assert!(!crate::views::team_perms::folder_is_read_only(
            &entry,
            &permissions,
            "auth"
        ));
    }

    #[test]
    fn sync_team_collection_writes_edits_to_disk() {
        let dir = TempDir::new("sync-disk");
        let mut collection = Collection::new("SyncAPI");
        collection.root.items.push(Item::Request(Box::new(
            Request::new("Ping", Method::new("GET"), "https://api.example.test/v1"),
        )));
        let mut entry = CollectionEntry {
            id: String::from("col-sync"),
            collection,
            source_path: None,
            source_kind: String::from("workspace"),
        };
        convert_entry(&mut entry, &dir.path).expect("convert entry");

        let Item::Request(request) = &mut entry.collection.root.items[0] else {
            panic!("expected request");
        };
        request.url = String::from("https://api.example.test/v2");

        assert!(sync_team_collection(&mut entry).expect("sync team collection"));

        let on_disk = read_collection(&dir.path).expect("read synced collection");
        let Item::Request(disk_request) = &on_disk.root.items[0] else {
            panic!("expected request");
        };
        assert_eq!(disk_request.url, "https://api.example.test/v2");
    }

    #[test]
    fn sync_team_collection_skips_when_merge_state_exists() {
        let dir = TempDir::new("skip-merge");
        let mut collection = Collection::new("MergeGuard");
        collection.root.items.push(Item::Request(Box::new(
            Request::new("Ping", Method::new("GET"), "https://api.example.test/base"),
        )));
        let mut entry = CollectionEntry {
            id: String::from("col-merge"),
            collection,
            source_path: None,
            source_kind: String::from("workspace"),
        };
        convert_entry(&mut entry, &dir.path).expect("convert entry");

        let merge = merge_collections(&entry.collection, &entry.collection, &entry.collection);
        save_merge_state(&merge_state_path(&dir.path), &merge).expect("save merge state");

        let Item::Request(request) = &mut entry.collection.root.items[0] else {
            panic!("expected request");
        };
        request.url = String::from("https://api.example.test/changed-in-memory");

        assert!(!sync_team_collection(&mut entry).expect("skip sync during merge"));

        let on_disk = read_collection(&dir.path).expect("read disk collection");
        let Item::Request(disk_request) = &on_disk.root.items[0] else {
            panic!("expected request");
        };
        assert_eq!(disk_request.url, "https://api.example.test/base");
    }
}

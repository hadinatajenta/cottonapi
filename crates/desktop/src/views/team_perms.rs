use std::env;
use std::fs;
use std::io;
use std::path::{Component, Path};

use cottonapi_core::{Folder, Item};
use cottonapi_team::git::runner::GitRunner;
use cottonapi_team::layout::slugify;
use cottonapi_team::perms::{load_team_config, Permission, PermissionChecker};
use cottonapi_team::scanner::{scan_text, SecretFinding};

use crate::state::CollectionEntry;
use crate::views::team_git::team_path;

const SHARE_SCAN_MAX_BYTES: u64 = 2 * 1024 * 1024;

pub struct EntryPermissions {
    pub user: String,
    pub checker: PermissionChecker,
}

pub fn current_user(repository: &Path) -> String {
    let configured = GitRunner::new(repository)
        .run_checked(&["config", "user.name"])
        .ok()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty());

    if let Some(name) = configured {
        return name;
    }

    for key in ["USER", "USERNAME"] {
        if let Ok(candidate) = env::var(key) {
            let candidate = candidate.trim();
            if !candidate.is_empty() {
                return candidate.to_string();
            }
        }
    }

    String::from("unknown")
}

pub fn for_entry(entry: &CollectionEntry) -> Option<EntryPermissions> {
    let repository = team_path(entry)?;
    let user = current_user(repository);
    for_entry_with_user(entry, &user)
}

fn for_entry_with_user(entry: &CollectionEntry, user: &str) -> Option<EntryPermissions> {
    let repository = team_path(entry)?;
    let config = load_team_config(repository).unwrap_or_default();
    let checker = PermissionChecker::new(config).ok()?;

    Some(EntryPermissions {
        user: user.to_string(),
        checker,
    })
}

pub fn folder_is_read_only(
    _entry: &CollectionEntry,
    permissions: &EntryPermissions,
    folder_path: &str,
) -> bool {
    let normalized = folder_path.trim().trim_matches('/').replace('\\', "/");
    let probe = if normalized.is_empty() {
        String::from("folder.json")
    } else {
        format!("{normalized}/folder.json")
    };

    !permissions
        .checker
        .can(&permissions.user, Permission::Edit, &probe)
}

pub fn folder_relative_path(root: &Folder, path: &[usize]) -> String {
    let mut segments: Vec<String> = Vec::new();
    let mut current = root;

    for index in path {
        let Some(Item::Folder(folder)) = current.items.get(*index) else {
            break;
        };
        segments.push(slugify(&folder.name));
        current = folder;
    }

    segments.join("/")
}

pub fn validate_share_paths(
    _entry: &CollectionEntry,
    permissions: &EntryPermissions,
    paths: &[String],
) -> Result<(), String> {
    permissions
        .checker
        .validate_edit(&permissions.user, paths)
        .map_err(|error| error.to_string())
}

pub fn scan_share_paths(
    entry: &CollectionEntry,
    paths: &[String],
) -> Result<Vec<SecretFinding>, String> {
    let repository =
        team_path(entry).ok_or_else(|| String::from("Team collection source folder not found"))?;
    let mut findings: Vec<SecretFinding> = Vec::new();

    for path in paths {
        let relative = Path::new(path);
        if is_unsafe_path(relative) {
            return Err(format!(
                "Refusing to scan path outside the repository: {path}"
            ));
        }

        let resolved = repository.join(relative);
        let metadata = match fs::symlink_metadata(&resolved) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(format!("{}: {error}", resolved.display())),
        };

        if !metadata.is_file() || metadata.len() > SHARE_SCAN_MAX_BYTES {
            continue;
        }

        let bytes =
            fs::read(&resolved).map_err(|error| format!("{}: {error}", resolved.display()))?;
        let content = String::from_utf8_lossy(&bytes);
        findings.extend(scan_text(path, &content));
    }

    findings.sort();
    findings.dedup();
    Ok(findings)
}

fn is_unsafe_path(path: &Path) -> bool {
    path.is_absolute()
        || path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    use cottonapi_core::Collection;
    use cottonapi_team::perms::{TeamConfig, TeamMember};
    use cottonapi_team::scanner::FindingKind;

    struct TempRepository {
        path: PathBuf,
    }

    impl TempRepository {
        fn new(label: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "cottonapi-team-perms-ui-{label}-{}",
                cottonapi_team::new_id()
            ));
            fs::create_dir_all(&path).expect("create temp repository");
            Self { path }
        }

        fn entry(&self) -> CollectionEntry {
            CollectionEntry {
                id: format!("team-perms-ui-{}", cottonapi_team::new_id()),
                collection: Collection::new("Team"),
                source_path: Some(self.path.clone()),
                source_kind: String::from("team"),
            }
        }

        fn write_config(&self, config: &TeamConfig) {
            cottonapi_team::save_team_config(&self.path, config).expect("save team config");
        }

        fn write_file(&self, relative: &str, content: &str) {
            let path = self.path.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create fixture directory");
            }
            fs::write(path, content).expect("write fixture file");
        }
    }

    impl Drop for TempRepository {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn default_config_blocks_qa_on_auth_folder() {
        let repository = TempRepository::new("default-qa");
        repository.write_config(&TeamConfig::default());
        let entry = repository.entry();
        let permissions = for_entry_with_user(&entry, "qa").expect("permissions");

        assert!(folder_is_read_only(&entry, &permissions, "auth"));
        assert!(!folder_is_read_only(&entry, &permissions, "orders"));
    }

    #[test]
    fn developer_member_can_edit_auth_folder() {
        let repository = TempRepository::new("developer-auth");
        let config = TeamConfig {
            members: vec![TeamMember {
                name: String::from("sari"),
                role: String::from("developer"),
            }],
            ..TeamConfig::default()
        };
        repository.write_config(&config);
        let entry = repository.entry();
        let permissions = for_entry_with_user(&entry, "sari").expect("permissions");

        assert!(!folder_is_read_only(&entry, &permissions, "auth"));
    }

    #[test]
    fn folder_is_read_only_uses_slug_path() {
        let repository = TempRepository::new("slug-path");
        repository.write_config(&TeamConfig::default());
        let entry = repository.entry();
        let permissions = for_entry_with_user(&entry, "qa").expect("permissions");

        let mut root = Folder::default();
        root.items.push(Item::Folder(Box::new(Folder {
            name: String::from("Auth"),
            ..Folder::default()
        })));

        let relative_path = folder_relative_path(&root, &[0]);

        assert_eq!(relative_path, "auth");
        assert!(folder_is_read_only(&entry, &permissions, &relative_path));
        assert!(!folder_is_read_only(&entry, &permissions, "orders"));
    }

    #[test]
    fn validate_share_paths_rejects_protected_path() {
        let repository = TempRepository::new("validate-share");
        repository.write_config(&TeamConfig::default());
        let entry = repository.entry();
        let permissions = for_entry_with_user(&entry, "qa").expect("permissions");
        let paths = vec![String::from("auth/login.req.json")];

        let error =
            validate_share_paths(&entry, &permissions, &paths).expect_err("path must be rejected");

        assert!(error.contains("auth/login.req.json"));
    }

    #[test]
    fn scan_share_paths_detects_bearer_token() {
        let repository = TempRepository::new("scan-bearer");
        repository.write_config(&TeamConfig::default());
        repository.write_file(
            "orders/login.req.json",
            "{\"headers\":[{\"name\":\"Authorization\",\"value\":\"Bearer dummy-token-123456\"}]}",
        );
        let entry = repository.entry();

        let findings = scan_share_paths(&entry, &[String::from("orders/login.req.json")])
            .expect("scan shared paths");

        assert!(findings
            .iter()
            .any(|finding| finding.kind == FindingKind::BearerToken));
    }

    #[test]
    fn scan_share_paths_ignores_missing_files() {
        let repository = TempRepository::new("scan-missing");
        repository.write_config(&TeamConfig::default());
        let entry = repository.entry();

        let findings = scan_share_paths(&entry, &[String::from("orders/missing.req.json")])
            .expect("scan shared paths");

        assert!(findings.is_empty());
    }

    #[test]
    fn scan_share_paths_rejects_parent_traversal() {
        let repository = TempRepository::new("scan-traversal");
        repository.write_config(&TeamConfig::default());
        let entry = repository.entry();

        let error = scan_share_paths(&entry, &[String::from("../outside.txt")])
            .expect_err("traversal must be rejected");

        assert!(error.contains("../outside.txt"));
    }
}

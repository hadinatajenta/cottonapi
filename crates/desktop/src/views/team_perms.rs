use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use cottonapi_core::{Folder, Item};
use cottonapi_team::git::runner::GitRunner;
use cottonapi_team::layout::slugify;
use cottonapi_team::perms::{load_team_config, Permission, PermissionChecker};
use cottonapi_team::scanner::{scan_text, SecretFinding};

use crate::state::CollectionEntry;
use crate::views::team_git::team_path;

const SHARE_SCAN_MAX_BYTES: u64 = 2 * 1024 * 1024;
const PERMS_CACHE_TTL: Duration = Duration::from_secs(5);

#[derive(Clone)]
struct CachedPermissions {
    permissions: Arc<EntryPermissions>,
    loaded_at: Instant,
}

fn cache() -> &'static Mutex<BTreeMap<PathBuf, CachedPermissions>> {
    static CACHE: OnceLock<Mutex<BTreeMap<PathBuf, CachedPermissions>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn lock_cache() -> std::sync::MutexGuard<'static, BTreeMap<PathBuf, CachedPermissions>> {
    match cache().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

pub fn invalidate_cache(repository: &Path) {
    lock_cache().remove(repository);
}

pub struct EntryPermissions {
    pub user: String,
    pub checker: PermissionChecker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShareMode {
    #[default]
    Direct,
    Propose,
    Denied,
}

pub fn share_mode(
    _entry: &CollectionEntry,
    permissions: &EntryPermissions,
    paths: &[String],
) -> ShareMode {
    if paths.is_empty() {
        return if permissions
            .checker
            .can(&permissions.user, Permission::Share, "")
        {
            ShareMode::Direct
        } else {
            ShareMode::Denied
        };
    }

    if paths.iter().all(|path| {
        permissions
            .checker
            .can(&permissions.user, Permission::Share, path)
    }) {
        return ShareMode::Direct;
    }

    if paths.iter().all(|path| {
        permissions
            .checker
            .can(&permissions.user, Permission::Propose, path)
    }) {
        return ShareMode::Propose;
    }

    ShareMode::Denied
}

pub fn validate_paths_for(
    _entry: &CollectionEntry,
    permissions: &EntryPermissions,
    paths: &[String],
    permission: Permission,
) -> Result<(), String> {
    let role = permissions.checker.role_for(&permissions.user);

    for path in paths {
        if !permissions.checker.can(&permissions.user, permission, path) {
            return Err(format!(
                "role {role} cannot {} {path}",
                permission_name(permission)
            ));
        }
    }

    Ok(())
}

pub fn generate_codeowners(entry: &CollectionEntry) -> Result<PathBuf, String> {
    let repository =
        team_path(entry).ok_or_else(|| String::from("Team collection source folder not found"))?;
    let config = load_team_config(repository).unwrap_or_default();
    let checker = PermissionChecker::new(config).map_err(|error| error.to_string())?;

    let repository_metadata = fs::symlink_metadata(repository)
        .map_err(|error| format!("{}: {error}", repository.display()))?;
    if repository_metadata.file_type().is_symlink() || !repository_metadata.is_dir() {
        return Err(symlink_refusal(repository));
    }

    let github = repository.join(".github");
    match fs::symlink_metadata(&github) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
        Ok(_) => return Err(symlink_refusal(&github)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::create_dir(&github).map_err(|error| format!("{}: {error}", github.display()))?;
        }
        Err(error) => return Err(format!("{}: {error}", github.display())),
    }

    let path = github.join("CODEOWNERS");
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {}
        Ok(_) => return Err(symlink_refusal(&path)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(format!("{}: {error}", path.display())),
    }

    fs::write(&path, checker.codeowners_template())
        .map_err(|error| format!("{}: {error}", path.display()))?;

    Ok(path)
}

fn symlink_refusal(path: &Path) -> String {
    format!(
        "refusing to write CODEOWNERS through a symlink: {}",
        path.display()
    )
}

fn permission_name(permission: Permission) -> &'static str {
    match permission {
        Permission::Edit => "edit",
        Permission::Share => "share",
        Permission::Propose => "propose",
        Permission::Manage => "manage",
    }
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

pub fn for_entry(entry: &CollectionEntry) -> Option<Arc<EntryPermissions>> {
    let repository = team_path(entry)?;
    let now = Instant::now();
    {
        let cache = lock_cache();
        if let Some(cached) = cache.get(repository) {
            if now.saturating_duration_since(cached.loaded_at) < PERMS_CACHE_TTL {
                return Some(Arc::clone(&cached.permissions));
            }
        }
    }

    let user = current_user(repository);
    let permissions = Arc::new(for_entry_with_user(entry, &user)?);
    lock_cache().insert(
        repository.to_path_buf(),
        CachedPermissions {
            permissions: Arc::clone(&permissions),
            loaded_at: now,
        },
    );
    Some(permissions)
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

pub fn request_is_read_only(
    _entry: &CollectionEntry,
    permissions: &EntryPermissions,
    folder_path: &str,
    request_name: &str,
) -> bool {
    let normalized = folder_path.trim().trim_matches('/').replace('\\', "/");
    let file_name = format!("{}.req.json", slugify(request_name));
    let probe = if normalized.is_empty() {
        file_name
    } else {
        format!("{normalized}/{file_name}")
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
    entry: &CollectionEntry,
    permissions: &EntryPermissions,
    paths: &[String],
) -> Result<(), String> {
    validate_paths_for(entry, permissions, paths, Permission::Share)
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
    use cottonapi_team::perms::{RoleConfig, TeamConfig, TeamMember};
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
    fn share_mode_direct_for_developer() {
        let repository = TempRepository::new("share-mode-developer");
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

        assert_eq!(
            share_mode(&entry, &permissions, &[String::from("auth/login.req.json")]),
            ShareMode::Direct
        );
    }

    #[test]
    fn share_mode_propose_for_qa_protected() {
        let repository = TempRepository::new("share-mode-qa");
        repository.write_config(&TeamConfig::default());
        let entry = repository.entry();
        let permissions = for_entry_with_user(&entry, "budi").expect("permissions");

        assert_eq!(
            share_mode(&entry, &permissions, &[String::from("auth/login.req.json")]),
            ShareMode::Propose
        );
    }

    #[test]
    fn share_mode_propose_for_qa_unprotected_path() {
        let repository = TempRepository::new("share-mode-qa-unprotected");
        repository.write_config(&TeamConfig::default());
        let entry = repository.entry();
        let permissions = for_entry_with_user(&entry, "budi").expect("permissions");

        assert_eq!(
            share_mode(&entry, &permissions, &[String::from("orders/x.req.json")]),
            ShareMode::Propose
        );
    }

    #[test]
    fn share_mode_denied_for_viewer_protected() {
        let repository = TempRepository::new("share-mode-viewer");
        let config = TeamConfig {
            default_role: String::from("viewer"),
            roles: std::collections::BTreeMap::from([(
                String::from("viewer"),
                RoleConfig {
                    permissions: Vec::new(),
                },
            )]),
            ..TeamConfig::default()
        };
        repository.write_config(&config);
        let entry = repository.entry();
        let permissions = for_entry_with_user(&entry, "budi").expect("permissions");

        assert_eq!(
            share_mode(&entry, &permissions, &[String::from("auth/login.req.json")]),
            ShareMode::Denied
        );
    }

    #[test]
    fn generate_codeowners_writes_template() {
        let repository = TempRepository::new("codeowners");
        repository.write_config(&TeamConfig::default());
        let entry = repository.entry();

        let path = generate_codeowners(&entry).expect("generate CODEOWNERS");
        let contents = fs::read_to_string(&path).expect("read CODEOWNERS");

        assert_eq!(path, repository.path.join(".github").join("CODEOWNERS"));
        assert!(contents.contains("# Generated by CottonAPI"));
        assert!(contents.contains("/auth/**"));
    }

    #[cfg(unix)]
    #[test]
    fn generate_codeowners_rejects_symlinked_directory() {
        use std::os::unix::fs::symlink;

        let repository = TempRepository::new("codeowners-symlink-directory");
        repository.write_config(&TeamConfig::default());
        let outside = TempRepository::new("codeowners-symlink-directory-outside");
        symlink(&outside.path, repository.path.join(".github")).expect("create .github symlink");
        let entry = repository.entry();

        let error = generate_codeowners(&entry).expect_err("symlinked .github must be rejected");

        assert!(error.contains("refusing to write CODEOWNERS through a symlink"));
        assert!(!outside.path.join("CODEOWNERS").exists());
    }

    #[cfg(unix)]
    #[test]
    fn generate_codeowners_rejects_symlinked_file() {
        use std::os::unix::fs::symlink;

        let repository = TempRepository::new("codeowners-symlink-file");
        repository.write_config(&TeamConfig::default());
        let outside = TempRepository::new("codeowners-symlink-file-outside");
        let outside_file = outside.path.join("CODEOWNERS");
        fs::write(&outside_file, "keep me\n").expect("write outside file");
        fs::create_dir(repository.path.join(".github")).expect("create .github directory");
        symlink(
            &outside_file,
            repository.path.join(".github").join("CODEOWNERS"),
        )
        .expect("create CODEOWNERS symlink");
        let entry = repository.entry();

        let error = generate_codeowners(&entry).expect_err("symlinked CODEOWNERS must be rejected");

        assert!(error.contains("refusing to write CODEOWNERS through a symlink"));
        assert_eq!(
            fs::read_to_string(&outside_file).expect("read outside file"),
            "keep me\n"
        );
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

    #[test]
    fn request_is_read_only_blocks_requests_inside_protected_folder() {
        let repository = TempRepository::new("request-read-only");
        repository.write_config(&TeamConfig::default());
        let entry = repository.entry();
        let qa = for_entry_with_user(&entry, "qa").expect("qa permissions");
        let config = TeamConfig {
            members: vec![TeamMember {
                name: String::from("sari"),
                role: String::from("developer"),
            }],
            ..TeamConfig::default()
        };
        repository.write_config(&config);
        let dev = for_entry_with_user(&entry, "sari").expect("dev permissions");

        assert!(request_is_read_only(&entry, &qa, "auth", "Login"));
        assert!(!request_is_read_only(&entry, &qa, "orders", "Create Order"));
        assert!(!request_is_read_only(&entry, &dev, "auth", "Login"));
    }
}

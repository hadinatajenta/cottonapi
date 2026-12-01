use std::fs;
use std::path::{Path, PathBuf};

use cottonapi_core::Environment;
use cottonapi_team::secrets::clear_secret_values;
use serde::{Deserialize, Serialize};

use crate::state::{
    AppTheme, CollectionEntry, HistoryEntry, SplitOrientation, WorkspaceRecord, WorkspaceState,
};

const MAX_HISTORY_ENTRIES: usize = 200;

fn default_split_ratio() -> f32 {
    0.50
}

fn default_sidebar_width() -> f32 {
    276.0
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PersistedWorkspace {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collections: Vec<CollectionEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub standalone_environments: Vec<Environment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_env: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<HistoryEntry>,
    #[serde(default)]
    pub workspaces: Vec<WorkspaceRecord>,
    #[serde(default)]
    pub active_workspace_idx: usize,
    pub theme: AppTheme,
    pub split: SplitOrientation,
    #[serde(default = "default_split_ratio")]
    pub split_ratio: f32,
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: f32,
}

pub fn default_workspace_path() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("CottonAPI")
            .join("workspace.json")
    } else {
        std::env::temp_dir().join("cottonapi-workspace.json")
    }
}

pub fn save_workspace(state: &WorkspaceState, path: &Path) -> Result<(), String> {
    let mut workspaces = state.snapshot_workspaces();
    for workspace in &mut workspaces {
        for entry in &mut workspace.collections {
            if entry.source_kind == "team" {
                clear_secret_values(&mut entry.collection);
            }
        }
    }
    let active_workspace_idx = state.active_workspace_idx.min(workspaces.len().saturating_sub(1));
    let persisted = PersistedWorkspace {
        collections: Vec::new(),
        standalone_environments: Vec::new(),
        active_env: None,
        history: Vec::new(),
        workspaces,
        active_workspace_idx,
        theme: state.theme,
        split: state.split,
        split_ratio: state.split_ratio.clamp(0.22, 0.78),
        sidebar_width: state.sidebar_width.clamp(200.0, 520.0),
    };

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|err| {
                format!(
                    "failed to create workspace directory {}: {err}",
                    parent.display()
                )
            })?;
        }
    }

    let json = serde_json::to_string_pretty(&persisted)
        .map_err(|err| format!("failed to serialize workspace: {err}"))?;
    fs::write(path, json)
        .map_err(|err| format!("failed to write workspace {}: {err}", path.display()))
}

pub fn load_workspace(path: &Path) -> Result<PersistedWorkspace, String> {
    let raw = fs::read_to_string(path)
        .map_err(|err| format!("failed to read workspace {}: {err}", path.display()))?;
    let mut persisted: PersistedWorkspace = serde_json::from_str(&raw)
        .map_err(|err| format!("failed to parse workspace {}: {err}", path.display()))?;
    persisted.history.truncate(MAX_HISTORY_ENTRIES);
    for ws in &mut persisted.workspaces {
        ws.history.truncate(MAX_HISTORY_ENTRIES);
    }
    Ok(persisted)
}

pub fn apply_persisted(state: &mut WorkspaceState, mut persisted: PersistedWorkspace) {
    persisted.history.truncate(MAX_HISTORY_ENTRIES);

    let mut workspaces = if persisted.workspaces.is_empty() {
        vec![WorkspaceRecord {
            id: String::from("ws-1"),
            name: String::from("Default Workspace"),
            collections: std::mem::take(&mut persisted.collections),
            standalone_environments: std::mem::take(&mut persisted.standalone_environments),
            active_env: persisted.active_env.take(),
            history: std::mem::take(&mut persisted.history),
            saved_tabs: Vec::new(),
            saved_active_tab: None,
        }]
    } else {
        persisted.workspaces
    };

    for ws in &mut workspaces {
        ws.history.truncate(MAX_HISTORY_ENTRIES);
    }

    let max_history_id = workspaces
        .iter()
        .flat_map(|ws| ws.history.iter().map(|h| h.id))
        .chain(persisted.history.iter().map(|h| h.id))
        .max()
        .unwrap_or(0);

    let active_idx = persisted
        .active_workspace_idx
        .min(workspaces.len().saturating_sub(1));

    let active_ws = &mut workspaces[active_idx];
    state.collections = std::mem::take(&mut active_ws.collections);
    state.standalone_environments = std::mem::take(&mut active_ws.standalone_environments);
    state.active_env = active_ws.active_env.take();
    state.history = std::mem::take(&mut active_ws.history);
    state.workspaces = workspaces;
    state.active_workspace_idx = active_idx;
    state.theme = persisted.theme;
    state.split = persisted.split;
    state.split_ratio = persisted.split_ratio.clamp(0.22, 0.78);
    state.sidebar_width = persisted.sidebar_width.clamp(200.0, 520.0);
    state.next_id = state.next_id.max(max_history_id + 1);
}

#[cfg(test)]
mod tests {
    use super::{apply_persisted, load_workspace, save_workspace};
    use crate::state::{AppTheme, SplitOrientation, WorkspaceState};
    use cottonapi_core::{Collection, Environment, Method, Request, Variable};
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn secret_variable(name: &str, value: &str) -> Variable {
        Variable {
            name: name.to_string(),
            value: value.to_string(),
            enabled: true,
            expression: false,
            secret: true,
        }
    }

    fn temp_workspace_path(label: &str) -> (PathBuf, PathBuf) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("cottonapi-{label}-{nanos}"));
        let path = dir.join("workspace.json");
        (dir, path)
    }

    #[test]
    fn round_trips_nested_collections_and_environments() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("cottonapi-nested-{nanos}"));
        let path = dir.join("workspace.json");

        let mut ws = WorkspaceState::new();
        let mut col = cottonapi_core::Collection::new("arctic");
        let mut folder = cottonapi_core::Folder::new("v1");
        let mut req = Request::new("Ping", Method::new("POST"), "{{arctic_url}}/ping");
        req.body = cottonapi_core::Body::raw(cottonapi_core::RawLanguage::Json, "{\"ok\":true}");
        req.auth = cottonapi_core::Auth::Bearer {
            token: "tok".into(),
        };
        folder
            .items
            .push(cottonapi_core::Item::Request(Box::new(req)));
        col.root
            .items
            .push(cottonapi_core::Item::Folder(Box::new(folder)));
        ws.add_collection(col, None, "repo_scan");
        ws.add_environment(Environment {
            name: "local".into(),
            variables: vec![Variable::new("arctic_url", "http://localhost:9090")],
        });
        ws.add_environment(Environment {
            name: "development".into(),
            variables: vec![Variable::new("arctic_url", "")],
        });
        ws.active_env = Some("local".into());

        save_workspace(&ws, &path).expect("save");
        let loaded = load_workspace(&path).expect("load");
        assert_eq!(loaded.workspaces.len(), 1);
        assert_eq!(loaded.workspaces[0].collections.len(), 1);
        assert_eq!(loaded.workspaces[0].collections[0].collection.request_count(), 1);
        assert_eq!(loaded.workspaces[0].standalone_environments.len(), 2);
        assert_eq!(loaded.workspaces[0].active_env.as_deref(), Some("local"));

        let mut restored = WorkspaceState::new();
        apply_persisted(&mut restored, loaded);
        assert_eq!(restored.collections.len(), 1);
        assert_eq!(restored.collections[0].collection.request_count(), 1);
        assert_eq!(restored.standalone_environments.len(), 2);
        assert_eq!(restored.active_env.as_deref(), Some("local"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn round_trips_workspace_and_caps_history() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("cottonapi-storage-{nanos}"));
        let path = dir.join("nested").join("workspace.json");

        let mut ws = WorkspaceState::new();
        let col_idx = ws.create_collection("Demo");
        ws.add_request(col_idx, &[], "Ping");
        ws.add_environment(Environment {
            name: "local".into(),
            variables: vec![Variable::new("host", "http://localhost:3000")],
        });
        ws.active_env = Some("local".into());
        ws.theme = AppTheme::Dark;
        ws.split = SplitOrientation::Vertical;

        for i in 0..205 {
            let req = Request::new(format!("Req {i}"), Method::new("GET"), "https://x.dev");
            ws.record_history(&req, None);
        }

        let ws2 = ws.create_workspace("Secondary");
        assert_eq!(ws2, 1);
        ws.create_collection("SecondCol");
        ws.switch_workspace(0);

        save_workspace(&ws, &path).expect("save");
        let loaded = load_workspace(&path).expect("load");
        assert_eq!(loaded.workspaces.len(), 2);
        assert_eq!(loaded.workspaces[0].history.len(), 200);
        assert_eq!(loaded.workspaces[0].collections.len(), 1);
        assert_eq!(loaded.workspaces[0].standalone_environments.len(), 1);
        assert_eq!(loaded.workspaces[0].active_env.as_deref(), Some("local"));
        assert_eq!(loaded.workspaces[1].name, "Secondary");
        assert_eq!(loaded.workspaces[1].collections.len(), 1);
        assert_eq!(loaded.theme, AppTheme::Dark);
        assert_eq!(loaded.split, SplitOrientation::Vertical);

        let mut restored = WorkspaceState::new();
        apply_persisted(&mut restored, loaded);
        assert_eq!(restored.workspaces.len(), 2);
        assert_eq!(restored.collections.len(), 1);
        assert_eq!(restored.history.len(), 200);
        assert_eq!(restored.theme, AppTheme::Dark);
        assert!(restored.next_id > 205);

        restored.switch_workspace(1);
        assert_eq!(restored.active_workspace_name(), "Secondary");
        assert_eq!(restored.collections.len(), 1);
        assert_eq!(restored.collections[0].collection.name, "SecondCol");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrates_legacy_flat_workspace_json() {
        let legacy_json = r#"{
            "collections": [
                {
                    "id": "bri-arctic",
                    "collection": {
                        "name": "arctic",
                        "root": { "name": "arctic", "items": [] }
                    },
                    "source_path": null,
                    "source_kind": "repo_scan"
                }
            ],
            "standalone_environments": [
                { "name": "local", "variables": [] }
            ],
            "active_env": "local",
            "history": [],
            "theme": "Light",
            "split": "Horizontal"
        }"#;
        let persisted: super::PersistedWorkspace =
            serde_json::from_str(legacy_json).expect("parse legacy json");
        let mut restored = WorkspaceState::new();
        apply_persisted(&mut restored, persisted);
        assert_eq!(restored.workspaces.len(), 1);
        assert_eq!(restored.active_workspace_name(), "Default Workspace");
        assert_eq!(restored.collections.len(), 1);
        assert_eq!(restored.collections[0].collection.name, "arctic");
        assert_eq!(restored.standalone_environments.len(), 1);
        assert_eq!(restored.active_env.as_deref(), Some("local"));
    }

    #[test]
    fn save_workspace_redacts_team_collection_secrets() {
        let (dir, path) = temp_workspace_path("redact-team-secrets");

        let mut ws = WorkspaceState::new();
        let mut team = Collection::new("Team");
        team.root
            .variables
            .push(secret_variable("team_token", "team-secret-value"));
        ws.add_collection(team, Some(PathBuf::from("/tmp/team-repo")), "team");

        let mut local = Collection::new("Local");
        local
            .root
            .variables
            .push(Variable::new("local_token", "local-value"));
        ws.add_collection(local, None, "workspace");

        save_workspace(&ws, &path).expect("save workspace");
        let raw = fs::read_to_string(&path).expect("read workspace file");

        assert!(!raw.contains("team-secret-value"));
        assert!(raw.contains("local-value"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_workspace_does_not_mutate_state() {
        let (dir, path) = temp_workspace_path("save-keeps-state");

        let mut ws = WorkspaceState::new();
        let mut team = Collection::new("Team");
        team.root
            .variables
            .push(secret_variable("team_token", "team-secret-value"));
        ws.add_collection(team, Some(PathBuf::from("/tmp/team-repo")), "team");

        save_workspace(&ws, &path).expect("save workspace");

        assert_eq!(
            ws.collections[0].collection.root.variables[0].value,
            "team-secret-value"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}

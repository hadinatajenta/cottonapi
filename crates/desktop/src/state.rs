use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use cottonapi_core::{Collection, Environment, Folder, Item, KeyValue, Method, Request, Variable};
use cottonapi_engine::{CollectionRunReport, ExecutionContext, ResponseData, SseMessage};
use serde::{Deserialize, Serialize};

pub type RequestId = Vec<usize>;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RequestRef {
    pub collection_idx: usize,
    pub path: RequestId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AppTheme {
    #[default]
    Light,
    Dark,
}

impl AppTheme {
    pub fn toggled(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SplitOrientation {
    #[default]
    Horizontal,
    Vertical,
}

impl SplitOrientation {
    pub fn toggled(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SidebarSection {
    #[default]
    Collections,
    Environments,
    History,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScriptSubTab {
    #[default]
    PreRequest,
    PostResponse,
    Tests,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RequestTab {
    #[default]
    Params,
    Headers,
    Body,
    Auth,
    Script,
    Assertions,
    Docs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResponseTab {
    #[default]
    Body,
    Headers,
    Assertions,
    Console,
    Stream,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CollectionSectionTab {
    #[default]
    Script,
    Headers,
    Auth,
    Variables,
    Docs,
    Contracts,
}

#[derive(Debug, Clone)]
pub struct CollectionTabState {
    pub id: u64,
    pub collection_idx: usize,
    pub active_tab: CollectionSectionTab,
    pub active_script_tab: ScriptSubTab,
    pub show_auth_secret: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionEntry {
    pub id: String,
    pub collection: Collection,
    pub source_path: Option<PathBuf>,
    pub source_kind: String,
}

#[derive(Debug, Clone, Default)]
pub struct LiveStreamState {
    pub status: Option<u16>,
    pub status_text: String,
    pub http_version: String,
    pub headers: Vec<KeyValue>,
    pub ttfb_ms: u64,
    pub total_bytes: usize,
    pub body_bytes: Vec<u8>,
    pub is_sse: bool,
    pub sse_events: Vec<SseMessage>,
    pub error: Option<String>,
    pub cancelled: bool,
}

#[derive(Debug, Clone)]
pub struct RequestTabState {
    pub id: u64,
    pub source: Option<RequestRef>,
    pub request: Request,
    pub dirty: bool,
    pub response: Option<ResponseData>,
    pub live_stream: Option<LiveStreamState>,
    pub in_flight_gen: Option<u64>,
    pub active_req_tab: RequestTab,
    pub active_resp_tab: ResponseTab,
    pub active_script_tab: ScriptSubTab,
    pub response_pretty: bool,
    pub response_wrap: bool,
    pub response_search: String,
    pub show_auth_secret: bool,
}

impl RequestTabState {
    pub fn from_request(id: u64, source: Option<RequestRef>, request: Request) -> Self {
        Self {
            id,
            source,
            request,
            dirty: false,
            response: None,
            live_stream: None,
            in_flight_gen: None,
            active_req_tab: RequestTab::Params,
            active_resp_tab: ResponseTab::Body,
            active_script_tab: ScriptSubTab::PreRequest,
            response_pretty: true,
            response_wrap: true,
            response_search: String::new(),
            show_auth_secret: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct EnvTabState {
    pub id: u64,
    pub collection_idx: Option<usize>,
    pub env_name: String,
}

#[derive(Debug, Clone)]
pub enum OpenTab {
    Request(Box<RequestTabState>),
    Environment(EnvTabState),
    Collection(CollectionTabState),
}

impl OpenTab {
    #[allow(dead_code)]
    pub fn id(&self) -> u64 {
        match self {
            Self::Request(tab) => tab.id,
            Self::Environment(tab) => tab.id,
            Self::Collection(tab) => tab.id,
        }
    }

    pub fn title(&self) -> String {
        match self {
            Self::Request(tab) => {
                if tab.request.name.is_empty() {
                    if tab.request.url.is_empty() {
                        String::from("Untitled")
                    } else {
                        tab.request.url.clone()
                    }
                } else {
                    tab.request.name.clone()
                }
            }
            Self::Environment(tab) => format!("Env: {}", tab.env_name),
            Self::Collection(tab) => format!("Collection #{}", tab.collection_idx + 1),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: u64,
    pub timestamp: String,
    pub method: String,
    pub url: String,
    pub status: Option<u16>,
    pub elapsed_ms: u64,
    pub request: Request,
    pub response: Option<ResponseData>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImportTab {
    #[default]
    Files,
    Curl,
    RepoScan,
}

#[derive(Debug, Clone, Default)]
pub struct ImportModalState {
    pub open: bool,
    pub tab: ImportTab,
    pub curl_input: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct RunnerModalState {
    pub open: bool,
    pub collection_idx: usize,
    pub filter: String,
    pub bail_on_error: bool,
    pub is_running: bool,
    pub report: Option<CollectionRunReport>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct CodeModalState {
    pub open: bool,
    pub curl_command: String,
}

#[derive(Debug, Clone, Default)]
pub struct ContractUiState {
    pub schema_paths: Vec<PathBuf>,
    pub mapping_path: Option<PathBuf>,
    pub report_dir: Option<PathBuf>,
    pub binary_path: Option<PathBuf>,
    pub error: Option<String>,
    pub show_setup: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ContractGraphView {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub generated_at: String,
    #[serde(default)]
    pub api: ContractApiInfo,
    #[serde(default)]
    pub databases: Vec<ContractDatabase>,
    #[serde(default)]
    pub summary: ContractSummary,
    #[serde(default)]
    pub contracts: Vec<EndpointContract>,
    #[serde(default)]
    pub unmapped_endpoints: Vec<UnmappedEndpoint>,
    #[serde(default)]
    pub orphan_tables: Vec<ContractTable>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ContractApiInfo {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub endpoints: usize,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ContractDatabase {
    #[serde(default)]
    pub profile: String,
    #[serde(default)]
    pub engine: String,
    #[serde(default)]
    pub server: String,
    #[serde(default)]
    pub database: String,
    #[serde(default)]
    pub tables: usize,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ContractSummary {
    #[serde(default)]
    pub mapped: usize,
    #[serde(default)]
    pub manual: usize,
    #[serde(default)]
    pub unmapped: usize,
    #[serde(default)]
    pub findings: usize,
    #[serde(default)]
    pub high: usize,
    #[serde(default)]
    pub medium: usize,
    #[serde(default)]
    pub low: usize,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct EndpointContract {
    #[serde(default)]
    pub endpoint: EndpointInfo,
    #[serde(default)]
    pub table: ContractTable,
    #[serde(default)]
    pub confidence: f64,
    #[serde(default)]
    pub matched_by: Vec<String>,
    #[serde(default)]
    pub fields: Vec<FieldMapping>,
    #[serde(default)]
    pub findings: Vec<ContractFinding>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct EndpointInfo {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ContractTable {
    #[serde(default)]
    pub profile: String,
    #[serde(default)]
    pub schema: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub qualified_name: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FieldMapping {
    #[serde(default)]
    pub request_field: Option<String>,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub json_type: Option<String>,
    #[serde(default)]
    pub column: Option<String>,
    #[serde(default)]
    pub db_type: Option<String>,
    #[serde(default)]
    pub nullable: Option<bool>,
    #[serde(default)]
    pub status: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ContractFinding {
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub severity: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub request_field: Option<String>,
    #[serde(default)]
    pub column: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct UnmappedEndpoint {
    #[serde(default)]
    pub endpoint: EndpointInfo,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub candidates: Vec<TableCandidate>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TableCandidate {
    #[serde(default)]
    pub table: ContractTable,
    #[serde(default)]
    pub score: f64,
}

#[derive(Debug, Clone)]
pub enum PromptAction {
    NewCollection,
    NewFolder {
        collection_idx: usize,
        parent_path: RequestId,
    },
    RenameItem {
        collection_idx: usize,
        path: RequestId,
    },
    NewEnvironment,
    NewWorkspace,
    RenameWorkspace {
        workspace_idx: usize,
    },
}

#[derive(Debug, Clone)]
pub struct PromptModalState {
    pub action: PromptAction,
    pub title: String,
    pub value: String,
    pub focused_once: bool,
}

impl PromptModalState {
    pub fn new(action: PromptAction, title: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            action,
            title: title.into(),
            value: value.into(),
            focused_once: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastTone {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub tone: ToastTone,
    pub message: String,
    pub created_at: Instant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilteredNode {
    Folder {
        path: RequestId,
        name: String,
        count: usize,
        children: Vec<FilteredNode>,
    },
    Request {
        path: RequestId,
        name: String,
        method: String,
        url: String,
    },
}

const MAX_HISTORY_ENTRIES: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceRecord {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub collections: Vec<CollectionEntry>,
    #[serde(default)]
    pub standalone_environments: Vec<Environment>,
    #[serde(default)]
    pub active_env: Option<String>,
    #[serde(default)]
    pub history: Vec<HistoryEntry>,
    #[serde(skip)]
    pub saved_tabs: Vec<OpenTab>,
    #[serde(skip)]
    pub saved_active_tab: Option<usize>,
}

impl WorkspaceRecord {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            collections: Vec::new(),
            standalone_environments: Vec::new(),
            active_env: None,
            history: Vec::new(),
            saved_tabs: Vec::new(),
            saved_active_tab: None,
        }
    }
}

#[derive(Default)]
pub struct WorkspaceState {
    pub workspaces: Vec<WorkspaceRecord>,
    pub active_workspace_idx: usize,
    pub collections: Vec<CollectionEntry>,
    pub standalone_environments: Vec<Environment>,
    pub active_env: Option<String>,
    pub tabs: Vec<OpenTab>,
    pub active_tab: Option<usize>,
    pub history: Vec<HistoryEntry>,
    pub sidebar_section: SidebarSection,
    pub sidebar_visible: bool,
    pub search_query: String,
    pub history_search: String,
    pub theme: AppTheme,
    pub split: SplitOrientation,
    pub split_ratio: f32,
    pub sidebar_width: f32,
    pub import_modal: ImportModalState,
    pub runner_modal: RunnerModalState,
    pub code_modal: CodeModalState,
    pub prompt_modal: Option<PromptModalState>,
    pub toast: Option<Toast>,
    pub contracts_ui: HashMap<usize, ContractUiState>,
    pub contracts_cache: HashMap<usize, ContractGraphView>,
    pub next_id: u64,
}

impl WorkspaceState {
    pub fn new() -> Self {
        Self {
            workspaces: vec![WorkspaceRecord::new("ws-1", "Default Workspace")],
            active_workspace_idx: 0,
            sidebar_visible: true,
            split_ratio: 0.50,
            sidebar_width: 276.0,
            next_id: 1,
            ..Self::default()
        }
    }

    pub fn ensure_default_workspace(&mut self) {
        if self.workspaces.is_empty() {
            self.workspaces
                .push(WorkspaceRecord::new("ws-1", "Default Workspace"));
            self.active_workspace_idx = 0;
        } else if self.active_workspace_idx >= self.workspaces.len() {
            self.active_workspace_idx = 0;
        }
    }

    pub fn active_workspace_name(&self) -> &str {
        self.workspaces
            .get(self.active_workspace_idx)
            .map(|w| w.name.as_str())
            .unwrap_or("Default Workspace")
    }

    pub fn workspace_collection_count(&self, idx: usize) -> usize {
        if idx == self.active_workspace_idx {
            self.collections.len()
        } else {
            self.workspaces
                .get(idx)
                .map(|w| w.collections.len())
                .unwrap_or(0)
        }
    }

    pub fn snapshot_workspaces(&self) -> Vec<WorkspaceRecord> {
        let mut list = if self.workspaces.is_empty() {
            vec![WorkspaceRecord::new("ws-1", "Default Workspace")]
        } else {
            self.workspaces.clone()
        };
        let active_idx = self.active_workspace_idx.min(list.len() - 1);
        for (idx, ws) in list.iter_mut().enumerate() {
            if idx == active_idx {
                ws.collections = self.collections.clone();
                ws.standalone_environments = self.standalone_environments.clone();
                ws.active_env = self.active_env.clone();
                ws.history = self
                    .history
                    .iter()
                    .take(MAX_HISTORY_ENTRIES)
                    .cloned()
                    .collect();
            } else {
                ws.history.truncate(MAX_HISTORY_ENTRIES);
            }
        }
        list
    }

    pub fn switch_workspace(&mut self, target_idx: usize) {
        self.ensure_default_workspace();
        if target_idx >= self.workspaces.len() || target_idx == self.active_workspace_idx {
            return;
        }

        let old_idx = self.active_workspace_idx;
        let old_ws = &mut self.workspaces[old_idx];
        old_ws.collections = std::mem::take(&mut self.collections);
        old_ws.standalone_environments = std::mem::take(&mut self.standalone_environments);
        old_ws.active_env = self.active_env.take();
        old_ws.history = std::mem::take(&mut self.history);
        old_ws.saved_tabs = std::mem::take(&mut self.tabs);
        old_ws.saved_active_tab = self.active_tab.take();

        let target_ws = &mut self.workspaces[target_idx];
        self.collections = std::mem::take(&mut target_ws.collections);
        self.standalone_environments = std::mem::take(&mut target_ws.standalone_environments);
        self.active_env = target_ws.active_env.take();
        self.history = std::mem::take(&mut target_ws.history);
        self.tabs = std::mem::take(&mut target_ws.saved_tabs);
        self.active_tab = target_ws.saved_active_tab.take();

        self.active_workspace_idx = target_idx;
        self.search_query.clear();
        self.history_search.clear();
        self.runner_modal.collection_idx = 0;
        self.runner_modal.report = None;
        self.runner_modal.error = None;
        self.contracts_ui.clear();
        self.contracts_cache.clear();

        if self.tabs.is_empty() && !self.collections.is_empty() {
            if let Some(first_ref) = self.first_request_ref(0) {
                self.open_request_tab(first_ref);
            }
        }
    }

    pub fn create_workspace(&mut self, name: &str) -> usize {
        self.ensure_default_workspace();
        let id = format!("ws-{}", self.next_id());
        self.workspaces.push(WorkspaceRecord::new(id, name));
        let new_idx = self.workspaces.len() - 1;
        self.switch_workspace(new_idx);
        new_idx
    }

    pub fn rename_workspace(&mut self, idx: usize, new_name: &str) {
        if let Some(ws) = self.workspaces.get_mut(idx) {
            ws.name = new_name.to_string();
        }
    }

    pub fn delete_workspace(&mut self, idx: usize) -> bool {
        self.ensure_default_workspace();
        if self.workspaces.len() <= 1 || idx >= self.workspaces.len() {
            return false;
        }
        if idx == self.active_workspace_idx {
            let fallback = if idx == 0 { 1 } else { idx - 1 };
            self.switch_workspace(fallback);
        }
        self.workspaces.remove(idx);
        if self.active_workspace_idx > idx {
            self.active_workspace_idx -= 1;
        }
        true
    }

    pub fn next_id(&mut self) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        id
    }

    pub fn add_collection(
        &mut self,
        collection: Collection,
        path: Option<PathBuf>,
        source_kind: &str,
    ) -> usize {
        let id = format!("col-{}", self.next_id());
        self.collections.push(CollectionEntry {
            id,
            collection,
            source_path: path,
            source_kind: source_kind.to_string(),
        });
        self.collections.len() - 1
    }

    pub fn create_collection(&mut self, name: &str) -> usize {
        let mut collection = Collection::new(name);
        collection.root.name = name.to_string();
        self.add_collection(collection, None, "workspace")
    }

    pub fn take_collection(&mut self, idx: usize) -> Option<CollectionEntry> {
        if idx >= self.collections.len() {
            return None;
        }
        let removed = self.collections.remove(idx);

        let mut tab_idx = 0usize;
        while tab_idx < self.tabs.len() {
            match &mut self.tabs[tab_idx] {
                OpenTab::Request(tab) => {
                    if let Some(source) = &mut tab.source {
                        match source.collection_idx.cmp(&idx) {
                            std::cmp::Ordering::Equal => tab.source = None,
                            std::cmp::Ordering::Greater => source.collection_idx -= 1,
                            std::cmp::Ordering::Less => {}
                        }
                    }
                    tab_idx += 1;
                }
                OpenTab::Environment(env_tab) => {
                    if env_tab.collection_idx == Some(idx) {
                        self.close_tab(tab_idx);
                    } else {
                        if let Some(col_idx) = &mut env_tab.collection_idx {
                            if *col_idx > idx {
                                *col_idx -= 1;
                            }
                        }
                        tab_idx += 1;
                    }
                }
                OpenTab::Collection(col_tab) => {
                    match col_tab.collection_idx.cmp(&idx) {
                        std::cmp::Ordering::Equal => {
                            self.close_tab(tab_idx);
                        }
                        std::cmp::Ordering::Greater => {
                            col_tab.collection_idx -= 1;
                            tab_idx += 1;
                        }
                        std::cmp::Ordering::Less => {
                            tab_idx += 1;
                        }
                    }
                }
            }
        }

        if self.runner_modal.collection_idx >= self.collections.len() {
            self.runner_modal.collection_idx = self.collections.len().saturating_sub(1);
        }
        self.contracts_ui = shift_map_after_removal(std::mem::take(&mut self.contracts_ui), idx);
        self.contracts_cache = shift_map_after_removal(std::mem::take(&mut self.contracts_cache), idx);
        Some(removed)
    }

    pub fn remove_collection(&mut self, idx: usize) {
        let _ = self.take_collection(idx);
    }

    pub fn move_collection_to_workspace(&mut self, col_idx: usize, target_ws_idx: usize) -> bool {
        self.ensure_default_workspace();
        if col_idx >= self.collections.len()
            || target_ws_idx >= self.workspaces.len()
            || target_ws_idx == self.active_workspace_idx
        {
            return false;
        }
        let Some(entry) = self.take_collection(col_idx) else {
            return false;
        };
        self.workspaces[target_ws_idx].collections.push(entry);
        true
    }

    pub fn duplicate_collection(&mut self, col_idx: usize) -> Option<usize> {
        let orig = self.collections.get(col_idx)?.clone();
        let new_id = format!("col-{}", self.next_id());
        let mut copy = orig;
        copy.id = new_id;
        let next_name = format!("{} (copy)", copy.collection.name);
        copy.collection.name = next_name.clone();
        copy.collection.root.name = next_name;
        copy.source_path = None;
        copy.source_kind = String::from("workspace");

        let insert_idx = col_idx + 1;
        self.collections.insert(insert_idx, copy);
        self.contracts_ui = shift_map_after_insertion(std::mem::take(&mut self.contracts_ui), insert_idx);
        self.contracts_cache =
            shift_map_after_insertion(std::mem::take(&mut self.contracts_cache), insert_idx);

        for tab in &mut self.tabs {
            match tab {
                OpenTab::Request(req_tab) => {
                    if let Some(src) = &mut req_tab.source {
                        if src.collection_idx >= insert_idx {
                            src.collection_idx += 1;
                        }
                    }
                }
                OpenTab::Environment(env_tab) => {
                    if let Some(cidx) = &mut env_tab.collection_idx {
                        if *cidx >= insert_idx {
                            *cidx += 1;
                        }
                    }
                }
                OpenTab::Collection(col_tab) => {
                    if col_tab.collection_idx >= insert_idx {
                        col_tab.collection_idx += 1;
                    }
                }
            }
        }
        if self.runner_modal.collection_idx >= insert_idx {
            self.runner_modal.collection_idx += 1;
        }
        Some(insert_idx)
    }

    pub fn duplicate_folder(&mut self, collection_idx: usize, path: &[usize]) -> Option<Vec<usize>> {
        let (&item_idx, parent_path) = path.split_last()?;
        let parent = self.folder_at_mut(collection_idx, parent_path)?;
        let Item::Folder(orig) = parent.items.get(item_idx)? else {
            return None;
        };
        let mut copy = (**orig).clone();
        copy.name = format!("{} (copy)", copy.name);
        let insert_idx = item_idx + 1;
        parent.items.insert(insert_idx, Item::Folder(Box::new(copy)));

        for tab in &mut self.tabs {
            if let OpenTab::Request(req_tab) = tab {
                if let Some(src) = &mut req_tab.source {
                    if src.collection_idx == collection_idx
                        && src.path.len() > parent_path.len()
                        && src.path.starts_with(parent_path)
                        && src.path[parent_path.len()] >= insert_idx
                    {
                        src.path[parent_path.len()] += 1;
                    }
                }
            }
        }

        let mut new_path = parent_path.to_vec();
        new_path.push(insert_idx);
        Some(new_path)
    }

    pub fn add_folder(&mut self, collection_idx: usize, parent_path: &[usize], name: &str) {
        if let Some(folder) = self.folder_at_mut(collection_idx, parent_path) {
            folder.items.push(Item::Folder(Box::new(Folder::new(name))));
        }
    }

    pub fn add_request(
        &mut self,
        collection_idx: usize,
        parent_path: &[usize],
        name: &str,
    ) -> RequestRef {
        if let Some(folder) = self.folder_at_mut(collection_idx, parent_path) {
            folder.items.push(Item::Request(Box::new(Request::new(
                name,
                Method::new("GET"),
                "https://",
            ))));
            let mut path = parent_path.to_vec();
            path.push(folder.items.len() - 1);
            return RequestRef {
                collection_idx,
                path,
            };
        }
        RequestRef {
            collection_idx: 0,
            path: vec![0],
        }
    }

    pub fn duplicate_request(&mut self, req_ref: &RequestRef) -> Option<RequestRef> {
        let (&item_idx, parent_path) = req_ref.path.split_last()?;
        let parent = self.folder_at_mut(req_ref.collection_idx, parent_path)?;
        let Item::Request(orig) = parent.items.get(item_idx)? else {
            return None;
        };
        let mut copy = (**orig).clone();
        copy.name = if copy.name.is_empty() {
            String::from("Untitled (copy)")
        } else {
            format!("{} (copy)", copy.name)
        };
        let insert_idx = item_idx + 1;
        parent.items.insert(insert_idx, Item::Request(Box::new(copy)));

        for tab in &mut self.tabs {
            if let OpenTab::Request(req_tab) = tab {
                if let Some(src) = &mut req_tab.source {
                    if src.collection_idx == req_ref.collection_idx
                        && src.path.len() > parent_path.len()
                        && src.path.starts_with(parent_path)
                        && src.path[parent_path.len()] >= insert_idx
                    {
                        src.path[parent_path.len()] += 1;
                    }
                }
            }
        }

        let mut new_path = parent_path.to_vec();
        new_path.push(insert_idx);
        Some(RequestRef {
            collection_idx: req_ref.collection_idx,
            path: new_path,
        })
    }

    pub fn delete_item(&mut self, collection_idx: usize, path: &[usize]) {
        let Some((&item_idx, parent_path)) = path.split_last() else {
            return;
        };
        let Some(parent) = self.folder_at_mut(collection_idx, parent_path) else {
            return;
        };
        if item_idx >= parent.items.len() {
            return;
        }
        parent.items.remove(item_idx);

        for tab in &mut self.tabs {
            if let OpenTab::Request(req_tab) = tab {
                if let Some(src) = &mut req_tab.source {
                    if src.collection_idx == collection_idx {
                        if src.path.starts_with(path) {
                            req_tab.source = None;
                        } else if src.path.len() > parent_path.len()
                            && src.path.starts_with(parent_path)
                            && src.path[parent_path.len()] > item_idx
                        {
                            src.path[parent_path.len()] -= 1;
                        }
                    }
                }
            }
        }
    }

    pub fn rename_item(&mut self, collection_idx: usize, path: &[usize], new_name: &str) {
        let Some(entry) = self.collections.get_mut(collection_idx) else {
            return;
        };
        if path.is_empty() {
            entry.collection.name = new_name.to_string();
            entry.collection.root.name = new_name.to_string();
            return;
        }
        let (&item_idx, parent_path) = path.split_last().expect("non-empty path");
        let Some(parent) = folder_from_root_mut(&mut entry.collection.root, parent_path) else {
            return;
        };
        let Some(item) = parent.items.get_mut(item_idx) else {
            return;
        };
        match item {
            Item::Folder(folder) => folder.name = new_name.to_string(),
            Item::Request(request) => {
                request.name = new_name.to_string();
                let target_ref = RequestRef {
                    collection_idx,
                    path: path.to_vec(),
                };
                for tab in &mut self.tabs {
                    if let OpenTab::Request(req_tab) = tab {
                        if req_tab.source.as_ref() == Some(&target_ref) {
                            req_tab.request.name = new_name.to_string();
                        }
                    }
                }
            }
        }
    }

    pub fn sync_active_request_name(&mut self, new_name: &str) {
        let Some(active_idx) = self.active_tab else {
            return;
        };
        let Some(OpenTab::Request(tab)) = self.tabs.get_mut(active_idx) else {
            return;
        };
        tab.request.name = new_name.to_string();
        let source = tab.source.clone();
        if let Some(req_ref) = source {
            if let Some(target) = self.get_request_mut(&req_ref) {
                target.name = new_name.to_string();
            }
        }
    }

    pub fn get_request(&self, req_ref: &RequestRef) -> Option<&Request> {
        let (&item_idx, parent_path) = req_ref.path.split_last()?;
        let parent = self.folder_at(req_ref.collection_idx, parent_path)?;
        match parent.items.get(item_idx)? {
            Item::Request(req) => Some(req),
            Item::Folder(_) => None,
        }
    }

    pub fn get_request_mut(&mut self, req_ref: &RequestRef) -> Option<&mut Request> {
        let (&item_idx, parent_path) = req_ref.path.split_last()?;
        let parent = self.folder_at_mut(req_ref.collection_idx, parent_path)?;
        match parent.items.get_mut(item_idx)? {
            Item::Request(req) => Some(req),
            Item::Folder(_) => None,
        }
    }

    pub fn open_request_tab(&mut self, req_ref: RequestRef) {
        if let Some(existing_idx) = self.tabs.iter().position(|tab| match tab {
            OpenTab::Request(req_tab) => req_tab.source.as_ref() == Some(&req_ref),
            _ => false,
        }) {
            self.active_tab = Some(existing_idx);
            return;
        }

        let Some(request) = self.get_request(&req_ref).cloned() else {
            return;
        };
        let id = self.next_id();
        self.tabs
            .push(OpenTab::Request(Box::new(RequestTabState::from_request(
                id,
                Some(req_ref),
                request,
            ))));
        self.active_tab = Some(self.tabs.len() - 1);
    }

    pub fn open_history_tab(&mut self, entry: &HistoryEntry) {
        let id = self.next_id();
        let mut tab = RequestTabState::from_request(id, None, entry.request.clone());
        tab.response = entry.response.clone();
        self.tabs.push(OpenTab::Request(Box::new(tab)));
        self.active_tab = Some(self.tabs.len() - 1);
    }

    pub fn open_env_tab(&mut self, collection_idx: Option<usize>, env_name: &str) {
        if let Some(existing_idx) = self.tabs.iter().position(|tab| match tab {
            OpenTab::Environment(env_tab) => {
                env_tab.collection_idx == collection_idx
                    && env_tab.env_name.eq_ignore_ascii_case(env_name)
            }
            _ => false,
        }) {
            self.active_tab = Some(existing_idx);
            return;
        }

        let id = self.next_id();
        self.tabs.push(OpenTab::Environment(EnvTabState {
            id,
            collection_idx,
            env_name: env_name.to_string(),
        }));
        self.active_tab = Some(self.tabs.len() - 1);
    }

    pub fn open_collection_tab(
        &mut self,
        collection_idx: usize,
        initial_tab: CollectionSectionTab,
    ) {
        if collection_idx >= self.collections.len() {
            return;
        }
        if let Some(existing_idx) = self.tabs.iter().position(|tab| match tab {
            OpenTab::Collection(col_tab) => col_tab.collection_idx == collection_idx,
            _ => false,
        }) {
            if let Some(OpenTab::Collection(col_tab)) = self.tabs.get_mut(existing_idx) {
                col_tab.active_tab = initial_tab;
            }
            self.active_tab = Some(existing_idx);
            return;
        }

        let id = self.next_id();
        self.tabs.push(OpenTab::Collection(CollectionTabState {
            id,
            collection_idx,
            active_tab: initial_tab,
            active_script_tab: ScriptSubTab::PreRequest,
            show_auth_secret: false,
        }));
        self.active_tab = Some(self.tabs.len() - 1);
    }

    pub fn new_scratch_tab(&mut self) {
        let id = self.next_id();
        let request = Request::new("Untitled", Method::new("GET"), "https://");
        self.tabs
            .push(OpenTab::Request(Box::new(RequestTabState::from_request(
                id, None, request,
            ))));
        self.active_tab = Some(self.tabs.len() - 1);
    }

    pub fn open_imported_request(&mut self, request: Request) {
        let id = self.next_id();
        self.tabs
            .push(OpenTab::Request(Box::new(RequestTabState::from_request(
                id, None, request,
            ))));
        self.active_tab = Some(self.tabs.len() - 1);
    }

    pub fn close_tab(&mut self, idx: usize) {
        if idx >= self.tabs.len() {
            return;
        }
        self.tabs.remove(idx);
        if self.tabs.is_empty() {
            self.active_tab = None;
        } else if let Some(active) = self.active_tab {
            match active.cmp(&idx) {
                std::cmp::Ordering::Equal => {
                    self.active_tab = Some(idx.min(self.tabs.len() - 1));
                }
                std::cmp::Ordering::Greater => {
                    self.active_tab = Some(active - 1);
                }
                std::cmp::Ordering::Less => {}
            }
        }
    }

    pub fn save_active_tab(&mut self) -> bool {
        let Some(active_idx) = self.active_tab else {
            return false;
        };
        let (req, source) = match self.tabs.get(active_idx) {
            Some(OpenTab::Request(tab)) => (tab.request.clone(), tab.source.clone()),
            _ => return false,
        };

        if let Some(req_ref) = source {
            if let Some(target) = self.get_request_mut(&req_ref) {
                *target = req;
                if let Some(OpenTab::Request(tab)) = self.tabs.get_mut(active_idx) {
                    tab.dirty = false;
                }
                return true;
            }
        }

        let col_idx = self
            .collections
            .iter()
            .position(|c| c.collection.name == "Workspace")
            .unwrap_or_else(|| self.create_collection("Workspace"));

        self.collections[col_idx]
            .collection
            .root
            .items
            .push(Item::Request(Box::new(req)));
        let item_idx = self.collections[col_idx].collection.root.items.len() - 1;
        let new_ref = RequestRef {
            collection_idx: col_idx,
            path: vec![item_idx],
        };

        if let Some(OpenTab::Request(tab)) = self.tabs.get_mut(active_idx) {
            tab.source = Some(new_ref);
            tab.dirty = false;
        }
        true
    }

    pub fn active_request_tab(&self) -> Option<&RequestTabState> {
        let idx = self.active_tab?;
        match self.tabs.get(idx)? {
            OpenTab::Request(tab) => Some(tab),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub fn active_request_tab_mut(&mut self) -> Option<&mut RequestTabState> {
        let idx = self.active_tab?;
        match self.tabs.get_mut(idx)? {
            OpenTab::Request(tab) => Some(tab),
            _ => None,
        }
    }

    pub fn apply_env_updates(&mut self, updates: &BTreeMap<String, String>) -> usize {
        if updates.is_empty() {
            return 0;
        }
        let target_name = if let Some(name) = &self.active_env {
            name.clone()
        } else if let Some(first) = self.standalone_environments.first() {
            let name = first.name.clone();
            self.active_env = Some(name.clone());
            name
        } else {
            self.create_environment("local");
            self.active_env = Some(String::from("local"));
            String::from("local")
        };

        let env = if let Some(found) = self
            .standalone_environments
            .iter_mut()
            .find(|e| e.name.eq_ignore_ascii_case(&target_name))
        {
            found
        } else if let Some(found) = self
            .collections
            .iter_mut()
            .flat_map(|c| c.collection.environments.iter_mut())
            .find(|e| e.name.eq_ignore_ascii_case(&target_name))
        {
            found
        } else {
            self.create_environment(&target_name);
            self.standalone_environments
                .iter_mut()
                .find(|e| e.name.eq_ignore_ascii_case(&target_name))
                .expect("created env")
        };

        let mut updated = 0usize;
        for (key, value) in updates {
            if let Some(var) = env.variables.iter_mut().find(|v| v.name == *key) {
                var.value = value.clone();
                var.enabled = true;
            } else {
                env.variables.push(Variable::new(key, value));
            }
            updated += 1;
        }
        updated
    }

    pub fn all_environment_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut push_unique = |name: &str| {
            if !name.is_empty() && !names.iter().any(|existing: &String| existing.eq_ignore_ascii_case(name)) {
                names.push(name.to_string());
            }
        };
        for env in &self.standalone_environments {
            push_unique(&env.name);
        }
        for col in &self.collections {
            for env in &col.collection.environments {
                push_unique(&env.name);
            }
        }
        names
    }

    pub fn find_environment_mut(
        &mut self,
        collection_idx: Option<usize>,
        env_name: &str,
    ) -> Option<&mut Environment> {
        match collection_idx {
            Some(idx) => self
                .collections
                .get_mut(idx)?
                .collection
                .environments
                .iter_mut()
                .find(|env| env.name.eq_ignore_ascii_case(env_name)),
            None => self
                .standalone_environments
                .iter_mut()
                .find(|env| env.name.eq_ignore_ascii_case(env_name)),
        }
    }

    pub fn add_environment(&mut self, env: Environment) {
        if let Some(existing) = self
            .standalone_environments
            .iter_mut()
            .find(|item| item.name.eq_ignore_ascii_case(&env.name))
        {
            *existing = env;
        } else {
            self.standalone_environments.push(env);
        }
    }

    pub fn create_environment(&mut self, name: &str) {
        if !self
            .standalone_environments
            .iter()
            .any(|env| env.name.eq_ignore_ascii_case(name))
        {
            self.standalone_environments.push(Environment {
                name: name.to_string(),
                variables: Vec::new(),
            });
        }
    }

    pub fn delete_environment(&mut self, collection_idx: Option<usize>, env_name: &str) {
        match collection_idx {
            Some(idx) => {
                if let Some(entry) = self.collections.get_mut(idx) {
                    entry
                        .collection
                        .environments
                        .retain(|env| !env.name.eq_ignore_ascii_case(env_name));
                }
            }
            None => {
                self.standalone_environments
                    .retain(|env| !env.name.eq_ignore_ascii_case(env_name));
            }
        }

        let mut tab_idx = 0usize;
        while tab_idx < self.tabs.len() {
            let remove = matches!(
                &self.tabs[tab_idx],
                OpenTab::Environment(tab)
                    if tab.collection_idx == collection_idx
                        && tab.env_name.eq_ignore_ascii_case(env_name)
            );
            if remove {
                self.close_tab(tab_idx);
            } else {
                tab_idx += 1;
            }
        }

        if let Some(active) = &self.active_env {
            if active.eq_ignore_ascii_case(env_name)
                && !self
                    .all_environment_names()
                    .iter()
                    .any(|n| n.eq_ignore_ascii_case(env_name))
            {
                self.active_env = None;
            }
        }
    }

    pub fn active_env_variables(&self) -> Vec<Variable> {
        let Some(active_name) = self.active_env.as_deref() else {
            return Vec::new();
        };
        let mut merged: Vec<Variable> = Vec::new();
        for col in &self.collections {
            if let Some(env) = col
                .collection
                .environments
                .iter()
                .find(|e| e.name.eq_ignore_ascii_case(active_name))
            {
                merge_variables(&env.variables, &mut merged);
            }
        }
        if let Some(env) = self
            .standalone_environments
            .iter()
            .find(|e| e.name.eq_ignore_ascii_case(active_name))
        {
            merge_variables(&env.variables, &mut merged);
        }
        merged
    }

    pub fn variables_for_collection(&self, collection_idx: usize) -> Vec<Variable> {
        let mut merged = Vec::new();
        if let Some(entry) = self.collections.get(collection_idx) {
            merge_effective_variables(&entry.collection.root.variables, &mut merged);
            if let Some(active_name) = self.active_env.as_deref() {
                if let Some(env) = entry
                    .collection
                    .environments
                    .iter()
                    .find(|e| e.name.eq_ignore_ascii_case(active_name))
                {
                    merge_effective_variables(&env.variables, &mut merged);
                }
            }
        }
        if let Some(active_name) = self.active_env.as_deref() {
            if let Some(env) = self
                .standalone_environments
                .iter()
                .find(|e| e.name.eq_ignore_ascii_case(active_name))
            {
                merge_effective_variables(&env.variables, &mut merged);
            }
        }
        merged
    }

    pub fn variables_for_request_tab(&self, tab: &RequestTabState) -> Vec<Variable> {
        let mut merged = Vec::new();
        if let Some(req_ref) = &tab.source {
            if let Some(entry) = self.collections.get(req_ref.collection_idx) {
                merge_effective_variables(&entry.collection.root.variables, &mut merged);
                if let Some(active_name) = self.active_env.as_deref() {
                    if let Some(env) = entry
                        .collection
                        .environments
                        .iter()
                        .find(|e| e.name.eq_ignore_ascii_case(active_name))
                    {
                        merge_effective_variables(&env.variables, &mut merged);
                    }
                }
                let ancestor_indices = &req_ref.path[..req_ref.path.len().saturating_sub(1)];
                for folder in collect_folder_ancestors(&entry.collection.root, ancestor_indices) {
                    merge_effective_variables(&folder.variables, &mut merged);
                }
            }
            if let Some(active_name) = self.active_env.as_deref() {
                if let Some(env) = self
                    .standalone_environments
                    .iter()
                    .find(|e| e.name.eq_ignore_ascii_case(active_name))
                {
                    merge_effective_variables(&env.variables, &mut merged);
                }
            }
        } else {
            merge_effective_variables(&self.active_env_variables(), &mut merged);
        }
        merge_effective_variables(&tab.request.variables, &mut merged);
        merged
    }

    pub fn execution_context_for_tab(&self, tab: &RequestTabState) -> ExecutionContext {
        let mut ctx = if let Some(req_ref) = &tab.source {
            if let Some(entry) = self.collections.get(req_ref.collection_idx) {
                let ancestor_indices = &req_ref.path[..req_ref.path.len().saturating_sub(1)];
                let ancestors = collect_folder_ancestors(&entry.collection.root, ancestor_indices);
                ExecutionContext::from_collection_path(
                    &entry.collection,
                    &ancestors,
                    self.active_env.as_deref(),
                )
            } else {
                ExecutionContext::default()
            }
        } else {
            let mut base = ExecutionContext::default();
            if let Some(active_name) = self.active_env.as_deref() {
                for col in &self.collections {
                    if let Some(env) = col
                        .collection
                        .environments
                        .iter()
                        .find(|e| e.name.eq_ignore_ascii_case(active_name))
                    {
                        for var in env.variables.iter().filter(|v| v.enabled) {
                            base.variables.insert(var.name.clone(), var.value.clone());
                        }
                    }
                }
            }
            base
        };

        if let Some(active_name) = self.active_env.as_deref() {
            if let Some(env) = self
                .standalone_environments
                .iter()
                .find(|e| e.name.eq_ignore_ascii_case(active_name))
            {
                for var in env.variables.iter().filter(|v| v.enabled) {
                    ctx.variables.insert(var.name.clone(), var.value.clone());
                }
            }
        }

        ctx
    }

    pub fn record_history(&mut self, request: &Request, response: Option<&ResponseData>) {
        let id = self.next_id();
        let entry = HistoryEntry {
            id,
            timestamp: format_utc_hms(SystemTime::now()),
            method: request.method.as_str().to_string(),
            url: request.url.clone(),
            status: response.map(|r| r.status),
            elapsed_ms: response.map(|r| r.elapsed_ms).unwrap_or(0),
            request: request.clone(),
            response: response.cloned(),
        };
        self.history.insert(0, entry);
        self.history.truncate(MAX_HISTORY_ENTRIES);
    }

    pub fn set_toast(&mut self, tone: ToastTone, message: impl Into<String>) {
        self.toast = Some(Toast {
            tone,
            message: message.into(),
            created_at: Instant::now(),
        });
    }

    pub fn first_request_ref(&self, collection_idx: usize) -> Option<RequestRef> {
        let entry = self.collections.get(collection_idx)?;
        let mut path = Vec::new();
        if find_first_request_path(&entry.collection.root, &mut path) {
            Some(RequestRef {
                collection_idx,
                path,
            })
        } else {
            None
        }
    }

    pub fn total_request_count(&self) -> usize {
        self.collections
            .iter()
            .map(|c| c.collection.request_count())
            .sum()
    }

    fn folder_at(&self, collection_idx: usize, path: &[usize]) -> Option<&Folder> {
        let entry = self.collections.get(collection_idx)?;
        folder_from_root(&entry.collection.root, path)
    }

    fn folder_at_mut(&mut self, collection_idx: usize, path: &[usize]) -> Option<&mut Folder> {
        let entry = self.collections.get_mut(collection_idx)?;
        folder_from_root_mut(&mut entry.collection.root, path)
    }
}

fn folder_from_root<'a>(mut folder: &'a Folder, path: &[usize]) -> Option<&'a Folder> {
    for &idx in path {
        match folder.items.get(idx)? {
            Item::Folder(sub) => folder = sub,
            Item::Request(_) => return None,
        }
    }
    Some(folder)
}

fn folder_from_root_mut<'a>(mut folder: &'a mut Folder, path: &[usize]) -> Option<&'a mut Folder> {
    for &idx in path {
        match folder.items.get_mut(idx)? {
            Item::Folder(sub) => folder = sub,
            Item::Request(_) => return None,
        }
    }
    Some(folder)
}

fn collect_folder_ancestors<'a>(root: &'a Folder, path: &[usize]) -> Vec<&'a Folder> {
    let mut ancestors = Vec::with_capacity(path.len());
    let mut current = root;
    for &idx in path {
        let Some(Item::Folder(sub)) = current.items.get(idx) else {
            break;
        };
        ancestors.push(sub.as_ref());
        current = sub;
    }
    ancestors
}

fn find_first_request_path(folder: &Folder, path: &mut Vec<usize>) -> bool {
    for (idx, item) in folder.items.iter().enumerate() {
        path.push(idx);
        match item {
            Item::Request(_) => return true,
            Item::Folder(sub) => {
                if find_first_request_path(sub, path) {
                    return true;
                }
            }
        }
        path.pop();
    }
    false
}

fn merge_variables(source: &[Variable], target: &mut Vec<Variable>) {
    for var in source {
        if let Some(existing) = target.iter_mut().find(|item| item.name == var.name) {
            *existing = var.clone();
        } else {
            target.push(var.clone());
        }
    }
}

fn merge_effective_variables(source: &[Variable], target: &mut Vec<Variable>) {
    for var in source {
        if var.name.is_empty() {
            continue;
        }
        if let Some(existing) = target.iter_mut().find(|item| item.name == var.name) {
            if var.enabled || !existing.enabled {
                *existing = var.clone();
            }
        } else {
            target.push(var.clone());
        }
    }
}

fn shift_map_after_removal<T>(
    source: HashMap<usize, T>,
    removed_idx: usize,
) -> HashMap<usize, T> {
    source
        .into_iter()
        .filter_map(|(idx, value)| match idx.cmp(&removed_idx) {
            std::cmp::Ordering::Less => Some((idx, value)),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some((idx - 1, value)),
        })
        .collect()
}

fn shift_map_after_insertion<T>(
    source: HashMap<usize, T>,
    inserted_idx: usize,
) -> HashMap<usize, T> {
    source
        .into_iter()
        .map(|(idx, value)| {
            if idx >= inserted_idx {
                (idx + 1, value)
            } else {
                (idx, value)
            }
        })
        .collect()
}

pub fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    if cleaned.is_empty() {
        String::from("collection")
    } else {
        cleaned
    }
}

fn format_utc_hms(now: SystemTime) -> String {
    let total_secs = now
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let rem = total_secs % 86_400;
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let sec = rem % 60;
    format!("{hour:02}:{min:02}:{sec:02}")
}

pub fn sync_query_to_url(req: &mut Request) {
    let (before_frag, frag) = match req.url.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (req.url.as_str(), None),
    };
    let base = match before_frag.split_once('?') {
        Some((b, _)) => b,
        None => before_frag,
    };

    let enabled_pairs: Vec<String> = req
        .query
        .iter()
        .filter(|q| q.enabled && (!q.name.is_empty() || !q.value.is_empty()))
        .map(|q| {
            let k = encode_query_part(&q.name);
            let v = encode_query_part(&q.value);
            if v.is_empty() && !q.name.is_empty() {
                format!("{k}=")
            } else {
                format!("{k}={v}")
            }
        })
        .collect();

    let mut next_url = base.to_string();
    if !enabled_pairs.is_empty() {
        next_url.push('?');
        next_url.push_str(&enabled_pairs.join("&"));
    }
    if let Some(fragment) = frag {
        next_url.push('#');
        next_url.push_str(fragment);
    }
    req.url = next_url;
}

pub fn sync_url_to_query(req: &mut Request) {
    let before_frag = req.url.split('#').next().unwrap_or(req.url.as_str());
    let existing_meta: HashMap<String, Option<String>> = req
        .query
        .iter()
        .filter(|q| q.enabled)
        .map(|q| (q.name.clone(), q.description.clone()))
        .collect();
    let disabled: Vec<KeyValue> = req.query.iter().filter(|q| !q.enabled).cloned().collect();

    let mut next_query = Vec::new();
    if let Some((_, query_str)) = before_frag.split_once('?') {
        for pair in query_str.split('&').filter(|p| !p.is_empty()) {
            let (raw_k, raw_v) = match pair.split_once('=') {
                Some((k, v)) => (k, v),
                None => (pair, ""),
            };
            let name = percent_decode_query(raw_k);
            let value = percent_decode_query(raw_v);
            let description = existing_meta.get(&name).cloned().flatten();
            next_query.push(KeyValue {
                name,
                value,
                enabled: true,
                description,
            });
        }
    }
    next_query.extend(disabled);
    req.query = next_query;
}

pub fn sync_path_params_from_url(req: &mut Request) {
    let path_start = if let Some(scheme_end) = req.url.find("://") {
        let after = scheme_end + 3;
        req.url[after..]
            .find(['/', '?', '#'])
            .map(|off| after + off)
            .unwrap_or(req.url.len())
    } else {
        0
    };
    let path_end = req.url[path_start..]
        .find(['?', '#'])
        .map(|off| path_start + off)
        .unwrap_or(req.url.len());

    let mut detected = Vec::new();
    if path_start < path_end {
        let path = &req.url[path_start..path_end];
        for segment in path.split('/') {
            let param_name = segment
                .strip_prefix(':')
                .filter(|n| !n.is_empty() && !n.chars().all(|c| c.is_ascii_digit()))
                .or_else(|| {
                    if !segment.starts_with("{{") && !segment.ends_with("}}") {
                        segment
                            .strip_prefix('{')
                            .and_then(|s| s.strip_suffix('}'))
                            .filter(|n| !n.is_empty() && !n.contains('{') && !n.contains('}'))
                    } else {
                        None
                    }
                });

            if let Some(name) = param_name {
                if !detected.iter().any(|existing: &String| existing == name) {
                    detected.push(name.to_string());
                }
            }
        }
    }

    let mut next_params = Vec::with_capacity(detected.len());
    for name in detected {
        if let Some(existing) = req.path_params.iter().find(|p| p.name == name) {
            next_params.push(existing.clone());
        } else {
            next_params.push(KeyValue::new(name, ""));
        }
    }
    req.path_params = next_params;
}

pub fn format_bytes(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

pub fn format_duration(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms} ms")
    } else if ms < 60_000 {
        format!("{:.2} s", ms as f64 / 1000.0)
    } else {
        let mins = ms / 60_000;
        let secs = (ms % 60_000) / 1000;
        format!("{mins}m {secs}s")
    }
}

pub fn pretty_json_if_valid(raw: &str) -> String {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) {
        if let Ok(pretty) = serde_json::to_string_pretty(&value) {
            return pretty;
        }
    }
    raw.to_string()
}

pub fn filter_collection(collection: &Collection, query: &str) -> Option<Vec<FilteredNode>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Some(filter_folder(&collection.root, "", &[]));
    }
    let needle = trimmed.to_ascii_lowercase();
    if collection.name.to_ascii_lowercase().contains(&needle) {
        return Some(filter_folder(&collection.root, "", &[]));
    }
    let nodes = filter_folder(&collection.root, trimmed, &[]);
    if nodes.is_empty() {
        None
    } else {
        Some(nodes)
    }
}

pub fn filter_folder(folder: &Folder, query: &str, prefix: &[usize]) -> Vec<FilteredNode> {
    let q = query.trim().to_ascii_lowercase();
    let mut nodes = Vec::new();

    for (idx, item) in folder.items.iter().enumerate() {
        let mut child_path = prefix.to_vec();
        child_path.push(idx);
        match item {
            Item::Request(req) => {
                let matches = q.is_empty()
                    || req.name.to_ascii_lowercase().contains(&q)
                    || req.url.to_ascii_lowercase().contains(&q)
                    || req.method.as_str().to_ascii_lowercase().contains(&q);
                if matches {
                    nodes.push(FilteredNode::Request {
                        path: child_path,
                        name: req.name.clone(),
                        method: req.method.as_str().to_string(),
                        url: req.url.clone(),
                    });
                }
            }
            Item::Folder(sub) => {
                let name_matches = !q.is_empty() && sub.name.to_ascii_lowercase().contains(&q);
                let children = if name_matches {
                    filter_folder(sub, "", &child_path)
                } else {
                    filter_folder(sub, &q, &child_path)
                };
                if q.is_empty() || name_matches || !children.is_empty() {
                    let count = count_filtered_requests(&children);
                    nodes.push(FilteredNode::Folder {
                        path: child_path,
                        name: sub.name.clone(),
                        count,
                        children,
                    });
                }
            }
        }
    }

    nodes
}

fn count_filtered_requests(nodes: &[FilteredNode]) -> usize {
    nodes
        .iter()
        .map(|node| match node {
            FilteredNode::Request { .. } => 1,
            FilteredNode::Folder { count, .. } => *count,
        })
        .sum()
}

fn encode_query_part(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b' ' => out.push_str("%20"),
            b'%' => out.push_str("%25"),
            b'&' => out.push_str("%26"),
            b'=' => out.push_str("%3D"),
            b'+' => out.push_str("%2B"),
            b'#' => out.push_str("%23"),
            b'?' => out.push_str("%3F"),
            _ if byte.is_ascii_control() => out.push_str(&format!("%{byte:02X}")),
            _ => out.push(byte as char),
        }
    }
    out
}

fn percent_decode_query(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        filter_folder, format_bytes, format_duration, pretty_json_if_valid,
        sync_path_params_from_url, sync_query_to_url, sync_url_to_query, ContractGraphView,
        FilteredNode, OpenTab, RequestRef, WorkspaceState,
    };
    use cottonapi_core::{Collection, Environment, Folder, Item, KeyValue, Method, Request, Variable};
    use cottonapi_engine::ResponseData;

    fn sample_response(status: u16, elapsed_ms: u64) -> ResponseData {
        ResponseData {
            status,
            status_text: "OK".into(),
            http_version: "HTTP/1.1".into(),
            url: "https://api.dev".into(),
            headers: Vec::new(),
            body: Vec::new(),
            content_type: None,
            elapsed_ms,
            ttfb_ms: 10,
            size_bytes: 0,
            truncated: false,
            is_sse: false,
            sse_events: Vec::new(),
            assertions: Vec::new(),
            warnings: Vec::new(),
            script_logs: Vec::new(),
            env_updates: std::collections::BTreeMap::new(),
            var_updates: std::collections::BTreeMap::new(),
        }
    }

    #[test]
    fn collection_folder_and_request_crud_updates_tabs() {
        let mut ws = WorkspaceState::new();
        let c1 = ws.create_collection("API");
        ws.add_folder(c1, &[], "Users");
        let r1 = ws.add_request(c1, &[0], "List Users");
        assert_eq!(r1.path, vec![0, 0]);
        assert_eq!(ws.total_request_count(), 1);

        ws.open_request_tab(r1.clone());
        ws.open_request_tab(r1.clone()); // focuses existing
        assert_eq!(ws.tabs.len(), 1);
        assert_eq!(ws.active_tab, Some(0));

        let r2 = ws.duplicate_request(&r1).expect("duplicate");
        assert_eq!(r2.path, vec![0, 1]);
        assert_eq!(
            ws.get_request(&r2).map(|r| r.name.as_str()),
            Some("List Users (copy)")
        );

        ws.rename_item(c1, &r1.path, "Get Users");
        assert_eq!(
            ws.active_request_tab().map(|t| t.request.name.as_str()),
            Some("Get Users")
        );

        ws.delete_item(c1, &r1.path);
        assert_eq!(ws.total_request_count(), 1);
        assert!(ws.active_request_tab().and_then(|t| t.source.as_ref()).is_none());

        ws.open_request_tab(RequestRef {
            collection_idx: c1,
            path: vec![0, 0],
        });
        assert_eq!(ws.tabs.len(), 2);
        ws.remove_collection(c1);
        assert_eq!(ws.total_request_count(), 0);
        assert!(ws.tabs.iter().all(|t| match t {
            OpenTab::Request(rt) => rt.source.is_none(),
            OpenTab::Environment(_) | OpenTab::Collection(_) => true,
        }));
    }

    #[test]
    fn tab_management_and_save_active_tab_creates_workspace() {
        let mut ws = WorkspaceState::new();
        ws.new_scratch_tab();
        ws.open_imported_request(Request::new("Imported", Method::new("POST"), "https://x.dev"));
        assert_eq!(ws.tabs.len(), 2);
        assert_eq!(ws.active_tab, Some(1));

        if let Some(tab) = ws.active_request_tab_mut() {
            tab.dirty = true;
            tab.request.url = "https://x.dev/saved".into();
        }
        assert!(ws.save_active_tab());
        assert_eq!(ws.collections.len(), 1);
        assert_eq!(ws.collections[0].collection.name, "Workspace");
        assert!(!ws.active_request_tab().expect("tab").dirty);
        let saved_ref = ws
            .active_request_tab()
            .and_then(|t| t.source.clone())
            .expect("linked");
        assert_eq!(
            ws.get_request(&saved_ref).map(|r| r.url.as_str()),
            Some("https://x.dev/saved")
        );

        ws.close_tab(1);
        assert_eq!(ws.tabs.len(), 1);
        assert_eq!(ws.active_tab, Some(0));
        ws.close_tab(0);
        assert_eq!(ws.active_tab, None);
    }

    #[test]
    fn environments_and_execution_context_merge_correctly() {
        let mut ws = WorkspaceState::new();
        let mut col = Collection::new("Col");
        col.root.variables = vec![Variable::new("base", "http://root")];
        col.environments = vec![Environment {
            name: "Prod".into(),
            variables: vec![
                Variable::new("base", "http://col-prod"),
                Variable::new("col_only", "1"),
            ],
        }];
        let mut folder = Folder::new("V1");
        folder.variables = vec![Variable::new("folder_var", "fv")];
        folder.items.push(Item::Request(Box::new(Request::new(
            "Ping",
            Method::new("GET"),
            "{{base}}/ping",
        ))));
        col.root.items.push(Item::Folder(Box::new(folder)));
        let c_idx = ws.add_collection(col, None, "workspace");

        ws.add_environment(Environment {
            name: "prod".into(),
            variables: vec![Variable::new("base", "http://standalone-prod")],
        });
        ws.create_environment("dev");
        ws.active_env = Some("Prod".into());

        assert_eq!(ws.all_environment_names(), vec!["prod", "dev"]);
        let merged = ws.active_env_variables();
        assert!(merged
            .iter()
            .any(|v| v.name == "base" && v.value == "http://standalone-prod"));
        assert!(merged.iter().any(|v| v.name == "col_only" && v.value == "1"));

        let first = ws.first_request_ref(c_idx).expect("first req");
        assert_eq!(first.path, vec![0, 0]);
        ws.open_request_tab(first);
        let tab = ws.active_request_tab().expect("active tab");
        let ctx = ws.execution_context_for_tab(tab);
        assert_eq!(
            ctx.variables.get("base").map(String::as_str),
            Some("http://standalone-prod")
        );
        assert_eq!(ctx.variables.get("col_only").map(String::as_str), Some("1"));
        assert_eq!(
            ctx.variables.get("folder_var").map(String::as_str),
            Some("fv")
        );

        ws.open_env_tab(None, "dev");
        ws.open_env_tab(None, "DEV");
        assert_eq!(ws.tabs.len(), 2);
        ws.delete_environment(None, "dev");
        assert_eq!(ws.tabs.len(), 1);
    }

    #[test]
    fn variables_for_request_tab_merges_all_scopes_in_precedence_order() {
        let mut ws = WorkspaceState::new();
        let mut col = Collection::new("API");
        col.root
            .variables
            .push(Variable::new("arctic", "http://col-root"));
        col.root
            .variables
            .push(Variable::new("shared", "from-root"));
        col.environments.push(Environment {
            name: "local".into(),
            variables: vec![Variable::new("shared", "from-env")],
        });
        let mut folder = Folder::new("v1");
        folder
            .variables
            .push(Variable::new("folder_host", "http://folder"));
        let mut req = Request::new("Get", Method::new("GET"), "{{arctic}}/ping");
        req.variables.push(Variable::new("req_only", "42"));
        req.variables.push(Variable {
            enabled: false,
            ..Variable::new("arctic", "disabled-override")
        });
        folder.items.push(Item::Request(Box::new(req)));
        col.root.items.push(Item::Folder(Box::new(folder)));
        let c_idx = ws.add_collection(col, None, "workspace");
        ws.active_env = Some("local".into());

        let first = ws.first_request_ref(c_idx).expect("first req");
        ws.open_request_tab(first);
        let tab = ws.active_request_tab().expect("active tab");
        let vars = ws.variables_for_request_tab(tab);

        assert!(vars
            .iter()
            .any(|v| v.name == "arctic" && v.enabled && v.value == "http://col-root"));
        assert!(vars
            .iter()
            .any(|v| v.name == "shared" && v.enabled && v.value == "from-env"));
        assert!(vars
            .iter()
            .any(|v| v.name == "folder_host" && v.enabled && v.value == "http://folder"));
        assert!(vars
            .iter()
            .any(|v| v.name == "req_only" && v.enabled && v.value == "42"));
    }

    #[test]
    fn history_caps_at_200_and_opens_tabs() {
        let mut ws = WorkspaceState::new();
        for i in 0..210 {
            let req = Request::new(format!("R{i}"), Method::new("GET"), format!("https://x.dev/{i}"));
            ws.record_history(&req, Some(&sample_response(200, i as u64)));
        }
        assert_eq!(ws.history.len(), 200);
        assert_eq!(ws.history[0].url, "https://x.dev/209");

        let entry = ws.history[0].clone();
        ws.open_history_tab(&entry);
        assert_eq!(
            ws.active_request_tab().and_then(|t| t.response.as_ref()).map(|r| r.status),
            Some(200)
        );
    }

    #[test]
    fn url_query_and_path_param_sync_preserve_variables_and_ports() {
        let mut req = Request::new(
            "Users",
            Method::new("GET"),
            "{{base_url}}:8080/orgs/{org}/users/:id?role={{role}}&q=hello%20world",
        );
        req.path_params = vec![KeyValue {
            name: "id".into(),
            value: "42".into(),
            enabled: true,
            description: Some("user id".into()),
        }];

        sync_url_to_query(&mut req);
        assert_eq!(req.query.len(), 2);
        assert_eq!(req.query[0].name, "role");
        assert_eq!(req.query[0].value, "{{role}}");
        assert_eq!(req.query[1].name, "q");
        assert_eq!(req.query[1].value, "hello world");

        sync_query_to_url(&mut req);
        assert_eq!(
            req.url,
            "{{base_url}}:8080/orgs/{org}/users/:id?role={{role}}&q=hello%20world"
        );

        sync_path_params_from_url(&mut req);
        assert_eq!(req.path_params.len(), 2);
        assert_eq!(req.path_params[0].name, "org");
        assert_eq!(req.path_params[0].value, "");
        assert_eq!(req.path_params[1].name, "id");
        assert_eq!(req.path_params[1].value, "42");
        assert_eq!(req.path_params[1].description.as_deref(), Some("user id"));
    }

    #[test]
    fn formatting_and_folder_filter_helpers_work() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_duration(250), "250 ms");
        assert_eq!(format_duration(1250), "1.25 s");
        assert_eq!(format_duration(65_000), "1m 5s");

        assert_eq!(pretty_json_if_valid("{\"a\":1}"), "{\n  \"a\": 1\n}");
        assert_eq!(pretty_json_if_valid("not json"), "not json");

        let mut root = Folder::new("root");
        let mut users = Folder::new("Users");
        users.items.push(Item::Request(Box::new(Request::new(
            "Create",
            Method::new("POST"),
            "https://api.dev/users",
        ))));
        root.items.push(Item::Folder(Box::new(users)));
        root.items.push(Item::Request(Box::new(Request::new(
            "Health",
            Method::new("GET"),
            "https://api.dev/health",
        ))));

        let filtered = filter_folder(&root, "post", &[]);
        assert_eq!(filtered.len(), 1);
        let FilteredNode::Folder { count, children, .. } = &filtered[0] else {
            panic!("expected folder");
        };
        assert_eq!(*count, 1);
        assert_eq!(children.len(), 1);
    }

    #[test]
    fn multi_workspace_move_duplicate_and_dirty_rename_work() {
        let mut ws = WorkspaceState::new();
        assert_eq!(ws.active_workspace_name(), "Default Workspace");

        let c0 = ws.create_collection("ServiceA");
        ws.add_folder(c0, &[], "Auth");
        let r0 = ws.add_request(c0, &[0], "Login");
        ws.open_request_tab(r0.clone());

        if let Some(tab) = ws.active_request_tab_mut() {
            tab.dirty = true;
        }
        ws.rename_item(c0, &r0.path, "Sign In");
        assert_eq!(
            ws.active_request_tab().map(|t| t.request.name.as_str()),
            Some("Sign In")
        );

        ws.sync_active_request_name("User Login");
        assert_eq!(
            ws.get_request(&r0).map(|r| r.name.as_str()),
            Some("User Login")
        );

        let dup_folder_path = ws.duplicate_folder(c0, &[0]).expect("duplicate folder");
        assert_eq!(dup_folder_path, vec![1]);

        let dup_col_idx = ws.duplicate_collection(c0).expect("duplicate collection");
        assert_eq!(dup_col_idx, 1);
        assert_eq!(ws.collections[dup_col_idx].collection.name, "ServiceA (copy)");

        let ws2_idx = ws.create_workspace("Payments");
        assert_eq!(ws2_idx, 1);
        assert_eq!(ws.collections.len(), 0);

        ws.switch_workspace(0);
        assert_eq!(ws.collections.len(), 2);
        assert!(ws.move_collection_to_workspace(1, 1));
        assert_eq!(ws.collections.len(), 1);

        ws.switch_workspace(1);
        assert_eq!(ws.collections.len(), 1);
        assert_eq!(ws.collections[0].collection.name, "ServiceA (copy)");

        ws.rename_workspace(1, "BRI Core");
        assert_eq!(ws.active_workspace_name(), "BRI Core");
        assert!(ws.delete_workspace(1));
        assert_eq!(ws.workspaces.len(), 1);
        assert_eq!(ws.active_workspace_idx, 0);
        assert!(!ws.delete_workspace(0));
    }

    #[test]
    fn deserializes_contract_graph_view() {
        let raw = r#"{
            "version": 1,
            "generated_at": "2026-11-28T15:54:45+07:00",
            "api": {"name": "demo", "source": "demo.json", "endpoints": 2},
            "databases": [{"profile": "mysql-mms", "engine": "mysql", "server": "db.local", "database": "mms", "tables": 1}],
            "summary": {"mapped": 1, "manual": 0, "unmapped": 1, "findings": 2, "high": 1, "medium": 1, "low": 0},
            "contracts": [{
                "endpoint": {"key": "POST /merchants", "method": "POST", "path": "/merchants", "name": "Create merchant", "source": "routes.go", "tags": ["merchants"]},
                "table": {"profile": "mysql-mms", "schema": "mms", "name": "tbl_merchant", "qualified_name": "tbl_merchant"},
                "confidence": 0.82,
                "matched_by": ["field_overlap:2/4"],
                "fields": [{"request_field": "mid", "location": "body", "json_type": "string", "column": "mid", "db_type": "varchar(32)", "nullable": false, "status": "ok"}],
                "findings": [{"code": "missing_column", "severity": "high", "message": "column is_active is missing", "request_field": null, "column": "is_active"}]
            }],
            "unmapped_endpoints": [{
                "endpoint": {"key": "GET /ping", "method": "GET", "path": "/ping", "name": "Ping", "source": "main.go", "tags": []},
                "reason": "no table reached the confidence threshold",
                "candidates": [{"table": {"profile": "mysql-mms", "schema": "mms", "name": "tbl_merchant", "qualified_name": "tbl_merchant"}, "score": 0.1}]
            }],
            "orphan_tables": [{"profile": "mysql-mms", "schema": "mms", "name": "tbl_unused", "qualified_name": "tbl_unused"}]
        }"#;

        let graph: ContractGraphView = serde_json::from_str(raw).expect("contract graph");
        assert_eq!(graph.api.name, "demo");
        assert_eq!(graph.api.endpoints, 2);
        assert_eq!(graph.summary.high, 1);
        assert_eq!(graph.databases[0].engine, "mysql");
        assert_eq!(graph.contracts[0].table.qualified_name, "tbl_merchant");
        assert_eq!(graph.contracts[0].fields[0].column.as_deref(), Some("mid"));
        assert_eq!(graph.contracts[0].findings[0].column.as_deref(), Some("is_active"));
        assert_eq!(graph.unmapped_endpoints[0].candidates[0].score, 0.1);
        assert_eq!(graph.orphan_tables[0].name, "tbl_unused");
    }

    #[test]
    fn filter_collection_matches_exact_and_partial_collection_name() {
        let mut col = Collection::new("Arctic QRIS API");
        col.root.items.push(Item::Request(Box::new(Request::new(
            "Get Image",
            Method::new("GET"),
            "{{arctic}}/api/v1/image-qris/get-image",
        ))));

        let exact = super::filter_collection(&col, "Arctic QRIS API").expect("exact match");
        assert_eq!(exact.len(), 1);

        let partial = super::filter_collection(&col, "qris api").expect("partial match");
        assert_eq!(partial.len(), 1);

        let req_match = super::filter_collection(&col, "get-image").expect("request match");
        assert_eq!(req_match.len(), 1);

        assert!(super::filter_collection(&col, "nonexistent-service").is_none());

        let empty_col = Collection::new("Empty Billing");
        let empty_match =
            super::filter_collection(&empty_col, "Empty Billing").expect("empty col match");
        assert!(empty_match.is_empty());
    }
}

pub mod collection_editor;
pub mod contracts;
pub mod env_editor;
pub mod modals;
pub mod request_pane;
pub mod response_pane;
pub mod sidebar;
pub mod team_convert;
pub mod team_git;
pub mod team_merge;
pub mod team_perms;
pub mod team_secrets;

use std::path::PathBuf;

use eframe::egui;

use crate::state::ImportTab;

pub fn take_pasted_curl(events: &mut Vec<egui::Event>) -> Option<String> {
    let idx = events.iter().position(|event| match event {
        egui::Event::Paste(raw) => cottonapi_import::looks_like_curl(raw),
        _ => false,
    })?;
    match events.remove(idx) {
        egui::Event::Paste(raw) => Some(raw),
        _ => None,
    }
}

#[derive(Debug, Clone)]
pub enum UiAction {
    SendActiveRequest,
    CancelActiveRequest,
    SaveActiveTab,
    RenameActiveRequest { name: String, persist: bool },
    OpenCodeModal,
    CopyText { text: String, notice: String },
    OpenImportModal(ImportTab),
    ImportPath(PathBuf),
    ImportCurl(String),
    ApplyCurlToActiveTab(String),
    ScanRepo(PathBuf),
    ExportCollectionHar(usize),
    ExportCollectionJson(usize),
    ConvertToTeamCollection(usize),
    GenerateContract {
        collection_idx: usize,
        schema_paths: Vec<PathBuf>,
        mapping_path: Option<PathBuf>,
        report_dir: Option<PathBuf>,
        binary_path: Option<PathBuf>,
    },
    RescanCollection(usize),
    RescanAllCollections,
    RevealInFinder(PathBuf),
    RunCollection(usize),
    StartCollectionRun,
    PersistWorkspace,
}

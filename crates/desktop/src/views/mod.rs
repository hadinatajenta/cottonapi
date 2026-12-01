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

use crate::state::ImportTab;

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

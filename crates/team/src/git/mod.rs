pub mod runner;
pub mod status;
pub mod sync;

pub use runner::{classify_error, git_available, GitError, GitErrorKind, GitOutput, GitRunner};
pub use status::{parse_status, read_status, FileState, FileStatus, RepoStatus};
pub use sync::{
    auto_pull_if_clean, fetch, is_offline_error, latest_backup_tag, pull_updates, share_changes,
    undo_last_update, PullReport, ShareReport, UndoConfirmation, UndoReport, BACKUP_TAG_PREFIX,
    DEFAULT_COMMIT_MESSAGE,
};

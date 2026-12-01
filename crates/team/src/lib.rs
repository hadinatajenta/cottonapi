pub mod convert;
pub mod error;
pub mod git;
pub mod id;
pub mod layout;
pub mod merge;
pub mod resolve;
pub mod scanner;
pub mod secrets;

pub use error::{TeamError, TeamResult};
pub use id::{ensure_id, new_id};
pub use merge::{
    clear_merge_state, load_merge_state, merge_collections, merge_state_path, resolve_conflicts,
    save_merge_state, ConflictKind, ConflictResolution, FieldConflict, MergeItem, MergeItemKind,
    ThreeWayMerge,
};
pub use resolve::{resolve_collection, ResolvedCollection};

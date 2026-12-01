use cottonapi_core::{Collection, Environment};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod apply;
mod fields;
mod state;
mod tree;

#[cfg(test)]
mod tests;

pub use apply::resolve_conflicts;
pub use state::{clear_merge_state, load_merge_state, merge_state_path, save_merge_state};

use fields::{
    entry_mode, field_json, merge_environment_fields, merge_folder_fields, merge_optional,
    merge_request_fields, merge_value, modify_delete_conflict,
};
use tree::{
    append_unplaced_folders, append_unplaced_requests, flatten_collection, folder_identity,
    folder_metadata, rebuild_folder_items, CollectionState, FolderPlan, RequestPlan,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MergeItemKind {
    Collection,
    Folder,
    Request,
    Environment,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeItem {
    pub kind: MergeItemKind,
    pub key: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConflictKind {
    FieldValue,
    ModifyDelete,
    AddAdd,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldConflict {
    pub item: MergeItem,
    pub field: String,
    pub kind: ConflictKind,
    pub base: Option<String>,
    pub ours: Option<String>,
    pub theirs: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThreeWayMerge {
    pub merged: Collection,
    pub conflicts: Vec<FieldConflict>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConflictResolution {
    Ours,
    Theirs,
    Both,
    Custom(String),
}

pub fn merge_collections(
    base: &Collection,
    ours: &Collection,
    theirs: &Collection,
) -> ThreeWayMerge {
    let base_state = flatten_collection(base);
    let our_state = flatten_collection(ours);
    let their_state = flatten_collection(theirs);

    let mut conflicts = Vec::new();
    let collection_item = MergeItem {
        kind: MergeItemKind::Collection,
        key: String::from("collection"),
        name: ours.name.clone(),
    };

    let merged_name = merge_value(
        &collection_item,
        "name",
        fields::MergeMode::ThreeWay,
        Some(&base.name),
        &ours.name,
        &theirs.name,
        &mut conflicts,
    );
    let merged_version = merge_optional(
        &collection_item,
        "version",
        fields::MergeMode::ThreeWay,
        base.version.as_ref(),
        ours.version.as_ref(),
        theirs.version.as_ref(),
        &mut conflicts,
    );
    let merged_format_version = merge_value(
        &collection_item,
        "format_version",
        fields::MergeMode::ThreeWay,
        Some(&base.format_version),
        &ours.format_version,
        &theirs.format_version,
        &mut conflicts,
    );

    let request_plan =
        merge_request_outcomes(&base_state, &our_state, &their_state, &mut conflicts);
    let folder_plan = merge_folder_outcomes(&base_state, &our_state, &their_state, &mut conflicts);
    let merged_environments =
        merge_environments(&base_state, &our_state, &their_state, &mut conflicts);

    let root_key = folder_identity(&ours.root, &[]);
    let mut merged_root = match folder_plan.outcomes.get(&root_key) {
        Some(Some(folder)) => folder.clone(),
        _ => folder_metadata(&ours.root),
    };
    let mut folder_paths = BTreeMap::new();
    folder_paths.insert(root_key, Vec::new());
    let mut placed_requests = BTreeSet::new();
    rebuild_folder_items(
        &ours.root,
        &[],
        &request_plan.outcomes,
        &folder_plan.outcomes,
        &mut merged_root,
        &mut placed_requests,
        &mut folder_paths,
    );

    append_unplaced_folders(&mut merged_root, &folder_plan, &mut folder_paths);
    append_unplaced_requests(
        &mut merged_root,
        &request_plan,
        &folder_paths,
        &placed_requests,
    );

    conflicts.sort_by(|left, right| {
        item_kind_rank(left.item.kind)
            .cmp(&item_kind_rank(right.item.kind))
            .then_with(|| left.item.key.cmp(&right.item.key))
            .then_with(|| left.field.cmp(&right.field))
    });

    ThreeWayMerge {
        merged: Collection {
            format_version: merged_format_version,
            name: merged_name,
            version: merged_version,
            root: merged_root,
            environments: merged_environments,
        },
        conflicts,
    }
}

fn item_kind_rank(kind: MergeItemKind) -> u8 {
    match kind {
        MergeItemKind::Collection => 0,
        MergeItemKind::Folder => 1,
        MergeItemKind::Request => 2,
        MergeItemKind::Environment => 3,
    }
}

fn merge_request_outcomes(
    base: &CollectionState,
    ours: &CollectionState,
    theirs: &CollectionState,
    conflicts: &mut Vec<FieldConflict>,
) -> RequestPlan {
    let keys: BTreeSet<&String> = base
        .requests
        .keys()
        .chain(ours.requests.keys())
        .chain(theirs.requests.keys())
        .collect();
    let mut plan = RequestPlan::default();

    for key in keys {
        let base_entry = base.requests.get(key);
        let our_entry = ours.requests.get(key);
        let their_entry = theirs.requests.get(key);

        let outcome = match (base_entry, our_entry, their_entry) {
            (_, Some(our_entry), Some(their_entry)) => Some(merge_request_fields(
                &our_entry.item,
                entry_mode(base_entry.is_some()),
                base_entry.map(|entry| &entry.request),
                &our_entry.request,
                &their_entry.request,
                conflicts,
            )),
            (Some(base_entry), Some(our_entry), None) => {
                if our_entry.request == base_entry.request {
                    None
                } else {
                    conflicts.push(modify_delete_conflict(
                        &our_entry.item,
                        field_json(&base_entry.request),
                        Some(field_json(&our_entry.request)),
                        None,
                    ));
                    Some(our_entry.request.clone())
                }
            }
            (Some(base_entry), None, Some(their_entry)) => {
                if their_entry.request != base_entry.request {
                    let item = MergeItem {
                        kind: MergeItemKind::Request,
                        key: key.clone(),
                        name: their_entry.item.name.clone(),
                    };
                    conflicts.push(modify_delete_conflict(
                        &item,
                        field_json(&base_entry.request),
                        None,
                        Some(field_json(&their_entry.request)),
                    ));
                }
                None
            }
            (None, Some(our_entry), None) => Some(our_entry.request.clone()),
            (None, None, Some(their_entry)) => Some(their_entry.request.clone()),
            (Some(_), None, None) | (None, None, None) => None,
        };

        let parent_key = our_entry
            .map(|entry| entry.parent_key.clone())
            .or_else(|| their_entry.map(|entry| entry.parent_key.clone()));
        if let Some(parent_key) = parent_key {
            plan.parents.insert(key.clone(), parent_key);
        }
        plan.outcomes.insert(key.clone(), outcome);
    }

    plan
}

fn merge_folder_outcomes(
    base: &CollectionState,
    ours: &CollectionState,
    theirs: &CollectionState,
    conflicts: &mut Vec<FieldConflict>,
) -> FolderPlan {
    let keys: BTreeSet<&String> = base
        .folders
        .keys()
        .chain(ours.folders.keys())
        .chain(theirs.folders.keys())
        .collect();
    let mut plan = FolderPlan::default();

    for key in keys {
        let base_entry = base.folders.get(key);
        let our_entry = ours.folders.get(key);
        let their_entry = theirs.folders.get(key);

        let outcome = match (base_entry, our_entry, their_entry) {
            (_, Some(our_entry), Some(their_entry)) => Some(merge_folder_fields(
                &our_entry.item,
                entry_mode(base_entry.is_some()),
                base_entry.map(|entry| &entry.folder),
                &our_entry.folder,
                &their_entry.folder,
                conflicts,
            )),
            (Some(base_entry), Some(our_entry), None) => {
                if folder_metadata(&our_entry.folder) == folder_metadata(&base_entry.folder) {
                    None
                } else {
                    conflicts.push(modify_delete_conflict(
                        &our_entry.item,
                        field_json(&folder_metadata(&base_entry.folder)),
                        Some(field_json(&folder_metadata(&our_entry.folder))),
                        None,
                    ));
                    Some(folder_metadata(&our_entry.folder))
                }
            }
            (Some(base_entry), None, Some(their_entry)) => {
                if folder_metadata(&their_entry.folder) != folder_metadata(&base_entry.folder) {
                    let item = MergeItem {
                        kind: MergeItemKind::Folder,
                        key: key.clone(),
                        name: their_entry.item.name.clone(),
                    };
                    conflicts.push(modify_delete_conflict(
                        &item,
                        field_json(&folder_metadata(&base_entry.folder)),
                        None,
                        Some(field_json(&folder_metadata(&their_entry.folder))),
                    ));
                }
                None
            }
            (None, Some(our_entry), None) => Some(folder_metadata(&our_entry.folder)),
            (None, None, Some(their_entry)) => Some(folder_metadata(&their_entry.folder)),
            (Some(_), None, None) | (None, None, None) => None,
        };

        let parent_key = our_entry
            .map(|entry| entry.parent_key.clone())
            .or_else(|| their_entry.map(|entry| entry.parent_key.clone()));
        if let Some(parent_key) = parent_key {
            plan.parents.insert(key.clone(), parent_key);
        }
        let depth = our_entry
            .map(|entry| entry.depth)
            .or_else(|| their_entry.map(|entry| entry.depth));
        if let Some(depth) = depth {
            plan.depths.insert(key.clone(), depth);
        }
        plan.outcomes.insert(key.clone(), outcome);
    }

    plan
}

fn merge_environments(
    base: &CollectionState,
    ours: &CollectionState,
    theirs: &CollectionState,
    conflicts: &mut Vec<FieldConflict>,
) -> Vec<Environment> {
    let mut merged = Vec::new();

    for our_environment in &ours.environments {
        let base_environment = find_environment(&base.environments, &our_environment.name);
        let their_environment = find_environment(&theirs.environments, &our_environment.name);
        let item = MergeItem {
            kind: MergeItemKind::Environment,
            key: our_environment.name.clone(),
            name: our_environment.name.clone(),
        };

        match their_environment {
            Some(their_environment) => merged.push(merge_environment_fields(
                &item,
                entry_mode(base_environment.is_some()),
                base_environment,
                our_environment,
                their_environment,
                conflicts,
            )),
            None => match base_environment {
                Some(base_environment) if our_environment == base_environment => {}
                Some(base_environment) => {
                    conflicts.push(modify_delete_conflict(
                        &item,
                        field_json(base_environment),
                        Some(field_json(our_environment)),
                        None,
                    ));
                    merged.push(our_environment.clone());
                }
                None => merged.push(our_environment.clone()),
            },
        }
    }

    for their_environment in &theirs.environments {
        if find_environment(&ours.environments, &their_environment.name).is_some() {
            continue;
        }

        match find_environment(&base.environments, &their_environment.name) {
            None => merged.push(their_environment.clone()),
            Some(base_environment) => {
                if their_environment != base_environment {
                    let item = MergeItem {
                        kind: MergeItemKind::Environment,
                        key: their_environment.name.clone(),
                        name: their_environment.name.clone(),
                    };
                    conflicts.push(modify_delete_conflict(
                        &item,
                        field_json(base_environment),
                        None,
                        Some(field_json(their_environment)),
                    ));
                }
            }
        }
    }

    merged
}

fn find_environment<'a>(environments: &'a [Environment], name: &str) -> Option<&'a Environment> {
    environments
        .iter()
        .find(|environment| environment.name == name)
}

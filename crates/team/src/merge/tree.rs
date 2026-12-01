use super::{MergeItem, MergeItemKind};
use cottonapi_core::{Collection, Environment, Folder, Item, Request};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default)]
pub(super) struct CollectionState {
    pub(super) requests: BTreeMap<String, RequestEntry>,
    pub(super) folders: BTreeMap<String, FolderEntry>,
    pub(super) environments: Vec<Environment>,
}

#[derive(Debug, Clone)]
pub(super) struct RequestEntry {
    pub(super) item: MergeItem,
    pub(super) parent_key: String,
    pub(super) request: Request,
}

#[derive(Debug, Clone)]
pub(super) struct FolderEntry {
    pub(super) item: MergeItem,
    pub(super) parent_key: Option<String>,
    pub(super) depth: usize,
    pub(super) folder: Folder,
}

#[derive(Debug, Clone, Default)]
pub(super) struct RequestPlan {
    pub(super) outcomes: BTreeMap<String, Option<Request>>,
    pub(super) parents: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct FolderPlan {
    pub(super) outcomes: BTreeMap<String, Option<Folder>>,
    pub(super) parents: BTreeMap<String, Option<String>>,
    pub(super) depths: BTreeMap<String, usize>,
}

pub(super) fn flatten_collection(collection: &Collection) -> CollectionState {
    let mut state = CollectionState::default();
    let root_key = folder_identity(&collection.root, &[]);
    register_folder(&collection.root, None, &[], &root_key, &mut state);
    collect_folder_items(&collection.root, &[], &root_key, &mut state);
    state.environments = collection.environments.clone();
    state
}

fn register_folder(
    folder: &Folder,
    parent_key: Option<&str>,
    path: &[String],
    key: &str,
    state: &mut CollectionState,
) {
    state.folders.insert(
        key.to_string(),
        FolderEntry {
            item: MergeItem {
                kind: MergeItemKind::Folder,
                key: key.to_string(),
                name: folder.name.clone(),
            },
            parent_key: parent_key.map(String::from),
            depth: path.len(),
            folder: folder.clone(),
        },
    );
}

fn collect_folder_items(
    folder: &Folder,
    parent_path: &[String],
    folder_key: &str,
    state: &mut CollectionState,
) {
    for item in &folder.items {
        match item {
            Item::Request(request) => {
                let key = request_identity(request, parent_path);
                state.requests.insert(
                    key.clone(),
                    RequestEntry {
                        item: MergeItem {
                            kind: MergeItemKind::Request,
                            key,
                            name: request.name.clone(),
                        },
                        parent_key: folder_key.to_string(),
                        request: request.as_ref().clone(),
                    },
                );
            }
            Item::Folder(child) => {
                let mut path = parent_path.to_vec();
                path.push(child.name.clone());
                let child_key = folder_identity(child, &path);
                register_folder(child, Some(folder_key), &path, &child_key, state);
                collect_folder_items(child, &path, &child_key, state);
            }
        }
    }
}

pub(super) fn folder_identity(folder: &Folder, path: &[String]) -> String {
    match folder.id.as_ref().filter(|id| !id.is_empty()) {
        Some(id) => id.clone(),
        None => format!("path:{}", path.join("/")),
    }
}

pub(super) fn request_identity(request: &Request, folder_path: &[String]) -> String {
    match request.id.as_ref().filter(|id| !id.is_empty()) {
        Some(id) => id.clone(),
        None => {
            let mut segments = folder_path.to_vec();
            segments.push(request.name.clone());
            format!("path:{}", segments.join("/"))
        }
    }
}

pub(super) fn folder_metadata(folder: &Folder) -> Folder {
    let mut metadata = folder.clone();
    metadata.items.clear();
    metadata
}

pub(super) fn rebuild_folder_items(
    source: &Folder,
    parent_path: &[String],
    request_outcomes: &BTreeMap<String, Option<Request>>,
    folder_outcomes: &BTreeMap<String, Option<Folder>>,
    target: &mut Folder,
    placed_requests: &mut BTreeSet<String>,
    folder_paths: &mut BTreeMap<String, Vec<String>>,
) {
    target.items.clear();

    for item in &source.items {
        match item {
            Item::Request(request) => {
                let key = request_identity(request, parent_path);
                if let Some(Some(merged)) = request_outcomes.get(&key) {
                    placed_requests.insert(key);
                    target.items.push(Item::Request(Box::new(merged.clone())));
                }
            }
            Item::Folder(folder) => {
                let mut path = parent_path.to_vec();
                path.push(folder.name.clone());
                let key = folder_identity(folder, &path);
                if let Some(Some(metadata)) = folder_outcomes.get(&key) {
                    folder_paths.insert(key, path.clone());
                    let mut merged = metadata.clone();
                    rebuild_folder_items(
                        folder,
                        &path,
                        request_outcomes,
                        folder_outcomes,
                        &mut merged,
                        placed_requests,
                        folder_paths,
                    );
                    target.items.push(Item::Folder(Box::new(merged)));
                }
            }
        }
    }
}

pub(super) fn append_unplaced_folders(
    root: &mut Folder,
    plan: &FolderPlan,
    folder_paths: &mut BTreeMap<String, Vec<String>>,
) {
    let mut appended: Vec<(&String, usize, &Folder)> = Vec::new();

    for (key, outcome) in &plan.outcomes {
        if folder_paths.contains_key(key) {
            continue;
        }
        let Some(folder) = outcome else {
            continue;
        };
        let depth = plan.depths.get(key).copied().unwrap_or(0);
        appended.push((key, depth, folder));
    }

    appended.sort_by(|left, right| left.1.cmp(&right.1).then_with(|| left.0.cmp(right.0)));

    for (key, _, folder) in appended {
        let parent_path = plan
            .parents
            .get(key)
            .and_then(|parent| parent.as_ref())
            .and_then(|parent| folder_paths.get(parent))
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let mut path = parent_path.to_vec();
        if !insert_folder(root, parent_path, folder.clone()) {
            path.clear();
            root.items.push(Item::Folder(Box::new(folder.clone())));
        }
        path.push(folder.name.clone());
        folder_paths.insert(key.clone(), path);
    }
}

pub(super) fn append_unplaced_requests(
    root: &mut Folder,
    plan: &RequestPlan,
    folder_paths: &BTreeMap<String, Vec<String>>,
    placed_requests: &BTreeSet<String>,
) {
    for (key, outcome) in &plan.outcomes {
        let Some(request) = outcome else {
            continue;
        };
        if placed_requests.contains(key) {
            continue;
        }
        let parent_path = plan
            .parents
            .get(key)
            .and_then(|parent| folder_paths.get(parent))
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        if !insert_request(root, parent_path, request.clone()) {
            root.items.push(Item::Request(Box::new(request.clone())));
        }
    }
}

fn insert_folder(root: &mut Folder, parent_path: &[String], folder: Folder) -> bool {
    match folder_by_path_mut(root, parent_path) {
        Some(parent) => {
            parent.items.push(Item::Folder(Box::new(folder)));
            true
        }
        None => false,
    }
}

fn insert_request(root: &mut Folder, parent_path: &[String], request: Request) -> bool {
    match folder_by_path_mut(root, parent_path) {
        Some(parent) => {
            parent.items.push(Item::Request(Box::new(request)));
            true
        }
        None => false,
    }
}

fn folder_by_path_mut<'a>(root: &'a mut Folder, path: &[String]) -> Option<&'a mut Folder> {
    let mut current = root;
    for segment in path {
        let next = current.items.iter_mut().find_map(|item| match item {
            Item::Folder(folder) if folder.name == *segment => Some(folder.as_mut()),
            _ => None,
        });
        current = next?;
    }
    Some(current)
}

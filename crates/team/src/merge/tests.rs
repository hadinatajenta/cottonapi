use super::{
    clear_merge_state, load_merge_state, merge_collections, merge_state_path, resolve_conflicts,
    save_merge_state, ConflictKind, ConflictResolution, MergeItemKind, ThreeWayMerge,
};
use crate::error::TeamError;
use crate::new_id;
use cottonapi_core::{
    Body, Collection, Environment, Folder, Item, KeyValue, Method, RawLanguage, Request, Variable,
};
use std::fs;
use std::path::{Path, PathBuf};

const RANDOM_SEED_COUNT: u64 = 50;

struct TempTarget {
    path: PathBuf,
}

impl TempTarget {
    fn new(label: &str) -> Self {
        Self {
            path: std::env::temp_dir().join(format!("cottonapi-team-{label}-{}", new_id())),
        }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempTarget {
    fn drop(&mut self) {
        if self.path.is_dir() {
            let _ = fs::remove_dir_all(&self.path);
        } else {
            let _ = fs::remove_file(&self.path);
        }
    }
}

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }

    fn below(&mut self, limit: usize) -> usize {
        if limit == 0 {
            return 0;
        }
        (self.next() % limit as u64) as usize
    }

    fn boolean(&mut self) -> bool {
        self.next() % 2 == 0
    }
}

fn request(id: &str, name: &str, url: &str) -> Request {
    let mut request = Request::new(name, Method::new("GET"), url);
    request.id = Some(String::from(id));
    request
}

fn collection_with(requests: Vec<Request>) -> Collection {
    let mut collection = Collection::new("Team API");
    for request in requests {
        collection.root.items.push(Item::Request(Box::new(request)));
    }
    collection
}

fn folder_with_request(folder_id: &str, name: &str, request: Request) -> Folder {
    let mut folder = Folder::new(name);
    folder.id = Some(String::from(folder_id));
    folder.items.push(Item::Request(Box::new(request)));
    folder
}

fn request_mut<'a>(collection: &'a mut Collection, id: &str) -> &'a mut Request {
    collection
        .root
        .items
        .iter_mut()
        .find_map(|item| match item {
            Item::Request(request) if request.id.as_deref() == Some(id) => Some(request.as_mut()),
            _ => None,
        })
        .expect("request is present")
}

fn request_ref<'a>(collection: &'a Collection, id: &str) -> Option<&'a Request> {
    collection.root.items.iter().find_map(|item| match item {
        Item::Request(request) if request.id.as_deref() == Some(id) => Some(request.as_ref()),
        _ => None,
    })
}

#[test]
fn merges_different_fields() {
    let base = collection_with(vec![request("req-1", "Ping", "/base")]);
    let mut ours = base.clone();
    let mut theirs = base.clone();
    request_mut(&mut ours, "req-1").url = String::from("/ours");
    request_mut(&mut theirs, "req-1")
        .headers
        .push(KeyValue::new("X-Trace", "trace-1"));

    let merge = merge_collections(&base, &ours, &theirs);

    assert!(merge.conflicts.is_empty());
    let merged = request_ref(&merge.merged, "req-1").expect("merged request");
    assert_eq!(merged.url, "/ours");
    assert_eq!(merged.headers, vec![KeyValue::new("X-Trace", "trace-1")]);
}

#[test]
fn merges_same_value_without_conflict() {
    let base = collection_with(vec![request("req-1", "Ping", "/base")]);
    let mut ours = base.clone();
    let mut theirs = base.clone();
    request_mut(&mut ours, "req-1").url = String::from("/shared");
    request_mut(&mut theirs, "req-1").url = String::from("/shared");

    let merge = merge_collections(&base, &ours, &theirs);

    assert!(merge.conflicts.is_empty());
    assert_eq!(
        request_ref(&merge.merged, "req-1")
            .expect("merged request")
            .url,
        "/shared"
    );
}

#[test]
fn reports_conflict_for_same_field_different_value() {
    let base = collection_with(vec![request("req-1", "Ping", "/base")]);
    let mut ours = base.clone();
    let mut theirs = base.clone();
    request_mut(&mut ours, "req-1").url = String::from("/ours");
    request_mut(&mut theirs, "req-1").url = String::from("/theirs");

    let merge = merge_collections(&base, &ours, &theirs);

    assert_eq!(merge.conflicts.len(), 1);
    let conflict = &merge.conflicts[0];
    assert_eq!(conflict.kind, ConflictKind::FieldValue);
    assert_eq!(conflict.item.kind, MergeItemKind::Request);
    assert_eq!(conflict.item.key, "req-1");
    assert_eq!(conflict.field, "url");
    assert_eq!(conflict.base.as_deref(), Some("\"/base\""));
    assert_eq!(conflict.ours.as_deref(), Some("\"/ours\""));
    assert_eq!(conflict.theirs.as_deref(), Some("\"/theirs\""));
    assert_eq!(
        request_ref(&merge.merged, "req-1")
            .expect("merged request")
            .url,
        "/ours"
    );
}

#[test]
fn modify_delete_keeps_ours_and_reports_conflict() {
    let base = collection_with(vec![request("req-1", "Ping", "/base")]);
    let mut ours = base.clone();
    request_mut(&mut ours, "req-1").url = String::from("/ours");
    let theirs = collection_with(Vec::new());

    let merge = merge_collections(&base, &ours, &theirs);

    assert_eq!(merge.merged.request_count(), 1);
    assert!(request_ref(&merge.merged, "req-1").is_some());
    assert_eq!(merge.conflicts.len(), 1);
    let conflict = &merge.conflicts[0];
    assert_eq!(conflict.kind, ConflictKind::ModifyDelete);
    assert_eq!(conflict.item.kind, MergeItemKind::Request);
    assert_eq!(conflict.field, "*");
    assert!(conflict.base.is_some());
    assert!(conflict.ours.is_some());
    assert!(conflict.theirs.is_none());
}

#[test]
fn rename_and_field_change_merge_cleanly() {
    let base = collection_with(vec![request("req-1", "Old", "/base")]);
    let mut ours = base.clone();
    let mut theirs = base.clone();
    request_mut(&mut ours, "req-1").name = String::from("New");
    request_mut(&mut theirs, "req-1").url = String::from("/theirs");

    let merge = merge_collections(&base, &ours, &theirs);

    assert!(merge.conflicts.is_empty());
    let merged = request_ref(&merge.merged, "req-1").expect("merged request");
    assert_eq!(merged.name, "New");
    assert_eq!(merged.url, "/theirs");
}

#[test]
fn add_add_identical_is_clean() {
    let base = collection_with(Vec::new());
    let ours = collection_with(vec![request("req-1", "Ping", "/ping")]);
    let theirs = ours.clone();

    let merge = merge_collections(&base, &ours, &theirs);

    assert!(merge.conflicts.is_empty());
    assert_eq!(merge.merged.request_count(), 1);
    assert_eq!(
        request_ref(&merge.merged, "req-1")
            .expect("merged request")
            .url,
        "/ping"
    );
}

#[test]
fn add_add_different_reports_conflict() {
    let base = collection_with(Vec::new());
    let ours = collection_with(vec![request("req-1", "Ping", "/ours")]);
    let theirs = collection_with(vec![request("req-1", "Ping", "/theirs")]);

    let merge = merge_collections(&base, &ours, &theirs);

    assert_eq!(merge.merged.request_count(), 1);
    assert_eq!(merge.conflicts.len(), 1);
    let conflict = &merge.conflicts[0];
    assert_eq!(conflict.kind, ConflictKind::AddAdd);
    assert_eq!(conflict.field, "url");
    assert_eq!(
        request_ref(&merge.merged, "req-1")
            .expect("merged request")
            .url,
        "/ours"
    );
}

#[test]
fn merges_list_items_per_name() {
    let base = collection_with(vec![request("req-1", "Ping", "/ping")]);
    let mut ours = base.clone();
    let mut theirs = base.clone();
    request_mut(&mut ours, "req-1")
        .headers
        .push(KeyValue::new("X-Ours", "1"));
    request_mut(&mut theirs, "req-1")
        .headers
        .push(KeyValue::new("X-Theirs", "2"));

    let merge = merge_collections(&base, &ours, &theirs);

    assert!(merge.conflicts.is_empty());
    let headers: Vec<&str> = request_ref(&merge.merged, "req-1")
        .expect("merged request")
        .headers
        .iter()
        .map(|header| header.name.as_str())
        .collect();
    assert_eq!(headers, vec!["X-Ours", "X-Theirs"]);
}

#[test]
fn merges_list_item_conflict_on_same_name() {
    let mut base = collection_with(vec![request("req-1", "Ping", "/ping")]);
    request_mut(&mut base, "req-1")
        .headers
        .push(KeyValue::new("X-Trace", "base"));
    let mut ours = base.clone();
    let mut theirs = base.clone();
    request_mut(&mut ours, "req-1").headers[0].value = String::from("ours");
    request_mut(&mut theirs, "req-1").headers[0].value = String::from("theirs");

    let merge = merge_collections(&base, &ours, &theirs);

    assert_eq!(merge.conflicts.len(), 1);
    let conflict = &merge.conflicts[0];
    assert_eq!(conflict.kind, ConflictKind::FieldValue);
    assert_eq!(conflict.field, "headers");
    assert_eq!(conflict.item.kind, MergeItemKind::Request);
    assert!(conflict
        .base
        .as_deref()
        .is_some_and(|value| value.contains("base")));
    assert!(conflict
        .theirs
        .as_deref()
        .is_some_and(|value| value.contains("theirs")));
    assert_eq!(
        request_ref(&merge.merged, "req-1")
            .expect("merged request")
            .headers[0]
            .value,
        "ours"
    );
}

#[test]
fn places_new_requests_inside_renamed_folder() {
    let mut base = collection_with(Vec::new());
    base.root
        .items
        .push(Item::Folder(Box::new(folder_with_request(
            "folder-1",
            "Users",
            request("req-1", "List", "/users"),
        ))));
    let mut ours = base.clone();
    let mut theirs = base.clone();
    let Item::Folder(our_folder) = &mut ours.root.items[0] else {
        panic!("expected folder");
    };
    our_folder.name = String::from("People");
    let Item::Folder(their_folder) = &mut theirs.root.items[0] else {
        panic!("expected folder");
    };
    their_folder
        .items
        .push(Item::Request(Box::new(request("req-2", "Get", "/users/1"))));

    let merge = merge_collections(&base, &ours, &theirs);

    assert!(merge.conflicts.is_empty());
    let Item::Folder(folder) = &merge.merged.root.items[0] else {
        panic!("expected merged folder");
    };
    assert_eq!(folder.name, "People");
    assert_eq!(folder.request_count(), 2);
}

#[test]
fn folder_modify_delete_keeps_ours() {
    let mut base = collection_with(Vec::new());
    let mut folder = Folder::new("Users");
    folder.id = Some(String::from("folder-1"));
    folder.docs = Some(String::from("base"));
    base.root.items.push(Item::Folder(Box::new(folder)));
    let mut ours = base.clone();
    let mut theirs = base.clone();
    let Item::Folder(our_folder) = &mut ours.root.items[0] else {
        panic!("expected folder");
    };
    our_folder.docs = Some(String::from("ours"));
    theirs.root.items.clear();

    let merge = merge_collections(&base, &ours, &theirs);

    assert_eq!(merge.merged.root.folder_count(), 1);
    let Item::Folder(folder) = &merge.merged.root.items[0] else {
        panic!("expected merged folder");
    };
    assert_eq!(folder.docs.as_deref(), Some("ours"));
    assert_eq!(merge.conflicts.len(), 1);
    assert_eq!(merge.conflicts[0].kind, ConflictKind::ModifyDelete);
    assert_eq!(merge.conflicts[0].item.kind, MergeItemKind::Folder);
}

#[test]
fn merges_environments_and_collection_fields() {
    let base = collection_with(Vec::new());
    let mut ours = base.clone();
    let mut theirs = base.clone();
    ours.name = String::from("Renamed API");
    theirs.environments.push(Environment {
        name: String::from("Prod"),
        variables: vec![Variable::new("token", "abc")],
    });

    let merge = merge_collections(&base, &ours, &theirs);

    assert!(merge.conflicts.is_empty());
    assert_eq!(merge.merged.name, "Renamed API");
    assert_eq!(merge.merged.environments.len(), 1);
    assert_eq!(merge.merged.environments[0].name, "Prod");
    assert_eq!(merge.merged.environments[0].variables[0].name, "token");
}

fn random_scenario(seed: u64) -> (Collection, Collection, Collection) {
    let base = random_collection(&mut Lcg(seed
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(1)));
    let mut ours = base.clone();
    let mut theirs = base.clone();
    mutate_collection(
        &mut Lcg(seed.wrapping_mul(0xBF58_476D_1CE4_E5B9).wrapping_add(7)),
        &mut ours,
        "ours",
    );
    mutate_collection(
        &mut Lcg(seed.wrapping_mul(0x94D0_49BB_1331_11EB).wrapping_add(11)),
        &mut theirs,
        "theirs",
    );
    (base, ours, theirs)
}

fn random_collection(random: &mut Lcg) -> Collection {
    let mut collection = Collection::new("Random API");

    for index in 0..random.below(3) {
        collection.environments.push(Environment {
            name: format!("env-{index}"),
            variables: vec![Variable::new(
                "base_url",
                format!("https://api-{index}.example.test"),
            )],
        });
    }

    let folder_count = 1 + random.below(2);
    let mut folders = Vec::new();
    for index in 0..folder_count {
        let mut folder = Folder::new(format!("folder-{index}"));
        folder.id = Some(format!("folder-{index}"));
        folders.push(folder);
    }

    for index in 0..3 {
        let id = format!("req-{index}");
        let request = random_request(random, &id);
        folders[index % folder_count]
            .items
            .push(Item::Request(Box::new(request)));
    }

    for folder in folders {
        collection.root.items.push(Item::Folder(Box::new(folder)));
    }

    collection
}

fn random_request(random: &mut Lcg, id: &str) -> Request {
    let methods = ["GET", "POST", "PUT", "PATCH"];
    let mut request = Request::new(
        format!("Request {id}"),
        Method::new(methods[random.below(methods.len())]),
        format!("/{id}"),
    );
    request.id = Some(String::from(id));

    for index in 0..random.below(3) {
        request.headers.push(KeyValue::new(
            format!("X-Header-{index}"),
            format!("value-{index}"),
        ));
    }

    for index in 0..random.below(3) {
        request.variables.push(Variable::new(
            format!("var-{index}"),
            format!("value-{index}"),
        ));
    }

    request.body = Body::raw(RawLanguage::Json, format!("{{\"id\":\"{id}\"}}"));
    request.docs = Some(format!("docs for {id}"));
    request
}

fn mutate_collection(random: &mut Lcg, collection: &mut Collection, side: &str) {
    let mutation_count = 1 + random.below(8);
    for sequence in 0..mutation_count {
        let request_id = format!("req-{}", random.below(3));
        match random.below(10) {
            0 => set_url(random, collection, &request_id, side),
            1 => set_method(random, collection, &request_id),
            2 => set_docs(collection, &request_id, side),
            3 => set_body(collection, &request_id, side),
            4 => mutate_headers(random, collection, &request_id, side),
            5 => add_variable(collection, &request_id, side, sequence),
            6 => rename_request(collection, &request_id, side),
            7 => move_request(random, collection, &request_id),
            8 => {
                remove_request(&mut collection.root, &request_id);
            }
            _ => add_request(random, collection, side, sequence),
        }
    }
}

fn set_url(random: &mut Lcg, collection: &mut Collection, id: &str, side: &str) {
    if let Some(request) = find_request_mut(&mut collection.root, id) {
        request.url = format!("/{side}/{id}/{}", random.below(100));
    }
}

fn set_method(random: &mut Lcg, collection: &mut Collection, id: &str) {
    let methods = ["GET", "POST", "PUT", "DELETE", "PATCH"];
    if let Some(request) = find_request_mut(&mut collection.root, id) {
        request.method = Method::new(methods[random.below(methods.len())]);
    }
}

fn set_docs(collection: &mut Collection, id: &str, side: &str) {
    if let Some(request) = find_request_mut(&mut collection.root, id) {
        request.docs = Some(format!("docs-{side}-{id}"));
    }
}

fn set_body(collection: &mut Collection, id: &str, side: &str) {
    if let Some(request) = find_request_mut(&mut collection.root, id) {
        request.body = Body::raw(RawLanguage::Text, format!("{side}-body-{id}"));
    }
}

fn mutate_headers(random: &mut Lcg, collection: &mut Collection, id: &str, side: &str) {
    let Some(request) = find_request_mut(&mut collection.root, id) else {
        return;
    };

    match random.below(3) {
        0 => {
            let name = format!("X-{side}-{}", random.below(1000));
            if !request.headers.iter().any(|header| header.name == name) {
                let mut header = KeyValue::new(name, format!("{side}-added"));
                header.enabled = random.boolean();
                request.headers.push(header);
            }
        }
        1 if !request.headers.is_empty() => {
            let index = random.below(request.headers.len());
            request.headers[index].value = format!("{side}-changed");
        }
        2 if !request.headers.is_empty() => {
            let index = random.below(request.headers.len());
            request.headers.remove(index);
        }
        _ => {}
    }
}

fn add_variable(collection: &mut Collection, id: &str, side: &str, sequence: usize) {
    if let Some(request) = find_request_mut(&mut collection.root, id) {
        request
            .variables
            .push(Variable::new(format!("{side}-var-{sequence}"), side));
    }
}

fn rename_request(collection: &mut Collection, id: &str, side: &str) {
    if let Some(request) = find_request_mut(&mut collection.root, id) {
        request.name = format!("{side}-renamed-{id}");
    }
}

fn move_request(random: &mut Lcg, collection: &mut Collection, id: &str) {
    let folder_count = top_level_folder_count(collection);
    if folder_count == 0 {
        return;
    }
    let target_index = random.below(folder_count);
    let Some(request) = remove_request(&mut collection.root, id) else {
        return;
    };
    match nth_folder_mut(&mut collection.root, target_index) {
        Some(folder) => folder.items.push(Item::Request(Box::new(request))),
        None => collection.root.items.push(Item::Request(Box::new(request))),
    }
}

fn add_request(random: &mut Lcg, collection: &mut Collection, side: &str, sequence: usize) {
    let id = format!("new-{side}-{sequence}");
    let request = random_request(random, &id);
    let folder_count = top_level_folder_count(collection);
    if folder_count > 0 {
        let target_index = random.below(folder_count);
        if let Some(folder) = nth_folder_mut(&mut collection.root, target_index) {
            folder.items.push(Item::Request(Box::new(request)));
            return;
        }
    }
    collection.root.items.push(Item::Request(Box::new(request)));
}

fn find_request_mut<'a>(folder: &'a mut Folder, id: &str) -> Option<&'a mut Request> {
    for item in &mut folder.items {
        match item {
            Item::Request(request) if request.id.as_deref() == Some(id) => {
                return Some(request.as_mut());
            }
            Item::Folder(child) => {
                if let Some(found) = find_request_mut(child, id) {
                    return Some(found);
                }
            }
            _ => {}
        }
    }
    None
}

fn remove_request(folder: &mut Folder, id: &str) -> Option<Request> {
    let position = folder.items.iter().position(
        |item| matches!(item, Item::Request(request) if request.id.as_deref() == Some(id)),
    );
    if let Some(position) = position {
        if let Item::Request(request) = folder.items.remove(position) {
            return Some(*request);
        }
    }

    for item in &mut folder.items {
        if let Item::Folder(child) = item {
            if let Some(request) = remove_request(child, id) {
                return Some(request);
            }
        }
    }
    None
}

fn nth_folder_mut(folder: &mut Folder, index: usize) -> Option<&mut Folder> {
    folder
        .items
        .iter_mut()
        .filter_map(|item| match item {
            Item::Folder(child) => Some(child.as_mut()),
            _ => None,
        })
        .nth(index)
}

fn top_level_folder_count(collection: &Collection) -> usize {
    collection
        .root
        .items
        .iter()
        .filter(|item| matches!(item, Item::Folder(_)))
        .count()
}

#[test]
fn merge_is_deterministic_for_random_inputs() {
    for seed in 0..RANDOM_SEED_COUNT {
        let (base, ours, theirs) = random_scenario(seed);
        let first = merge_collections(&base, &ours, &theirs);
        let second = merge_collections(&base, &ours, &theirs);
        assert_eq!(first, second, "seed {seed}");
    }
}

#[test]
fn merge_is_idempotent_for_random_inputs() {
    let mut total_conflicts = 0;
    for seed in 0..RANDOM_SEED_COUNT {
        let (base, ours, theirs) = random_scenario(seed);
        let first = merge_collections(&base, &ours, &theirs);
        total_conflicts += first.conflicts.len();
        let second = merge_collections(&base, &first.merged, &first.merged);
        assert_eq!(second.merged, first.merged, "seed {seed}");
        assert!(
            second.conflicts.is_empty(),
            "seed {seed} produced conflicts: {:?}",
            second.conflicts
        );
    }
    assert!(
        total_conflicts > 0,
        "random scenarios never exercised conflict handling"
    );
}

#[test]
fn merge_does_not_mutate_inputs() {
    for seed in 0..RANDOM_SEED_COUNT {
        let (base, ours, theirs) = random_scenario(seed);
        let base_before = base.clone();
        let ours_before = ours.clone();
        let theirs_before = theirs.clone();

        merge_collections(&base, &ours, &theirs);

        assert_eq!(base, base_before, "seed {seed} mutated base");
        assert_eq!(ours, ours_before, "seed {seed} mutated ours");
        assert_eq!(theirs, theirs_before, "seed {seed} mutated theirs");
    }
}

fn conflicting_merge() -> ThreeWayMerge {
    let base = collection_with(vec![request("req-1", "Ping", "/base")]);
    let mut ours = base.clone();
    let mut theirs = base.clone();
    request_mut(&mut ours, "req-1").url = String::from("/ours");
    request_mut(&mut theirs, "req-1").url = String::from("/theirs");
    merge_collections(&base, &ours, &theirs)
}

#[test]
fn merge_state_round_trips() {
    let target = TempTarget::new("merge-state-roundtrip");
    let path = merge_state_path(target.path());
    let merge = conflicting_merge();
    assert!(!merge.conflicts.is_empty());

    save_merge_state(&path, &merge).expect("save merge state");
    let contents = fs::read_to_string(&path).expect("read merge state");
    assert!(contents.ends_with('\n'));

    let loaded = load_merge_state(&path)
        .expect("load merge state")
        .expect("state is present");

    assert_eq!(loaded, merge);
    assert!(!loaded.conflicts.is_empty());
}

#[test]
fn merge_state_missing_is_none() {
    let target = TempTarget::new("merge-state-missing");
    let path = merge_state_path(target.path());

    let loaded = load_merge_state(&path).expect("load missing merge state");

    assert!(loaded.is_none());
    assert!(!path.exists());
}

#[test]
fn merge_state_clear_removes_file() {
    let target = TempTarget::new("merge-state-clear");
    let path = merge_state_path(target.path());

    save_merge_state(&path, &conflicting_merge()).expect("save merge state");
    assert!(path.is_file());

    clear_merge_state(&path).expect("clear merge state");

    assert!(!path.exists());
    clear_merge_state(&path).expect("clear missing merge state");
}

#[cfg(unix)]
#[test]
fn merge_state_is_private_on_unix() {
    use std::os::unix::fs::PermissionsExt;

    let target = TempTarget::new("merge-state-private");
    let path = merge_state_path(target.path());

    save_merge_state(&path, &conflicting_merge()).expect("save merge state");

    let mode = fs::metadata(&path)
        .expect("read merge state metadata")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn merge_state_resumes_after_interruption() {
    let target = TempTarget::new("merge-state-resume");
    let path = merge_state_path(target.path());

    let interrupted = {
        let merge = conflicting_merge();
        save_merge_state(&path, &merge).expect("save merge state");
        merge
    };

    let resumed = load_merge_state(&path)
        .expect("load merge state")
        .expect("state is present");

    assert_eq!(resumed, interrupted);
    assert_eq!(resumed.conflicts.len(), 1);
    assert_eq!(resumed.conflicts[0].kind, ConflictKind::FieldValue);
    assert_eq!(resumed.conflicts[0].item.key, "req-1");
}

#[test]
fn merge_state_corrupt_is_store_error() {
    let target = TempTarget::new("merge-state-corrupt");
    let path = merge_state_path(target.path());

    fs::create_dir_all(path.parent().expect("state parent")).expect("create state directory");
    fs::write(&path, b"{not json").expect("write corrupt merge state");

    let error = load_merge_state(&path).expect_err("corrupt merge state is an error");

    assert!(matches!(error, TeamError::Store(_)));
}

#[test]
fn resolves_field_conflict_with_theirs() {
    let merge = conflicting_merge();

    let resolved =
        resolve_conflicts(&merge, &[ConflictResolution::Theirs]).expect("resolve theirs");

    assert_eq!(
        request_ref(&resolved, "req-1")
            .expect("resolved request")
            .url,
        "/theirs"
    );
}

#[test]
fn resolves_field_conflict_with_custom() {
    let merge = conflicting_merge();

    let resolved = resolve_conflicts(
        &merge,
        &[ConflictResolution::Custom(String::from("\"/custom\""))],
    )
    .expect("resolve custom");

    assert_eq!(
        request_ref(&resolved, "req-1")
            .expect("resolved request")
            .url,
        "/custom"
    );
}

#[test]
fn resolves_field_conflict_with_ours() {
    let merge = conflicting_merge();

    let resolved = resolve_conflicts(&merge, &[ConflictResolution::Ours]).expect("resolve ours");

    assert_eq!(
        request_ref(&resolved, "req-1")
            .expect("resolved request")
            .url,
        "/ours"
    );
}

#[test]
fn both_unions_list_values() {
    let mut base = collection_with(vec![request("req-1", "Ping", "/ping")]);
    request_mut(&mut base, "req-1")
        .headers
        .push(KeyValue::new("X-Trace", "base"));
    request_mut(&mut base, "req-1")
        .headers
        .push(KeyValue::new("X-Shared", "shared"));
    let mut ours = base.clone();
    let mut theirs = base.clone();
    request_mut(&mut ours, "req-1").headers[0].value = String::from("ours");
    request_mut(&mut theirs, "req-1").headers[0].value = String::from("theirs");

    let merge = merge_collections(&base, &ours, &theirs);
    assert_eq!(merge.conflicts.len(), 1);
    assert_eq!(merge.conflicts[0].field, "headers");

    let resolved = resolve_conflicts(&merge, &[ConflictResolution::Both]).expect("resolve both");
    let headers = &request_ref(&resolved, "req-1")
        .expect("resolved request")
        .headers;

    assert_eq!(headers.len(), 3);
    assert!(headers
        .iter()
        .any(|header| header.name == "X-Trace" && header.value == "ours"));
    assert!(headers
        .iter()
        .any(|header| header.name == "X-Trace" && header.value == "theirs"));
    assert_eq!(
        headers
            .iter()
            .filter(|header| header.name == "X-Shared")
            .count(),
        1
    );
}

#[test]
fn theirs_deletes_request_on_modify_delete() {
    let base = collection_with(vec![request("req-1", "Ping", "/base")]);
    let mut ours = base.clone();
    request_mut(&mut ours, "req-1").url = String::from("/ours");
    let theirs = collection_with(Vec::new());

    let merge = merge_collections(&base, &ours, &theirs);
    assert_eq!(merge.conflicts.len(), 1);
    assert_eq!(merge.conflicts[0].kind, ConflictKind::ModifyDelete);

    let resolved =
        resolve_conflicts(&merge, &[ConflictResolution::Theirs]).expect("resolve delete");

    assert!(request_ref(&resolved, "req-1").is_none());
    assert_eq!(resolved.request_count(), 0);
}

#[test]
fn resolution_count_must_match_conflicts() {
    let merge = conflicting_merge();

    let too_few = resolve_conflicts(&merge, &[]).expect_err("missing resolution is an error");
    assert!(matches!(too_few, TeamError::Merge(_)));

    let too_many = resolve_conflicts(
        &merge,
        &[ConflictResolution::Ours, ConflictResolution::Ours],
    )
    .expect_err("extra resolution is an error");
    assert!(matches!(too_many, TeamError::Merge(_)));
}

#[test]
fn invalid_custom_json_returns_merge_error() {
    let merge = conflicting_merge();

    let error = resolve_conflicts(&merge, &[ConflictResolution::Custom(String::from("{"))])
        .expect_err("invalid custom json is an error");

    assert!(matches!(error, TeamError::Merge(_)));
}

#[test]
fn both_rejects_non_array_field() {
    let merge = conflicting_merge();

    let error =
        resolve_conflicts(&merge, &[ConflictResolution::Both]).expect_err("both on url fails");

    assert!(matches!(error, TeamError::Merge(_)));
}

#[test]
fn resolve_is_deterministic() {
    let merge = conflicting_merge();

    let first = resolve_conflicts(&merge, &[ConflictResolution::Theirs]).expect("first resolution");
    let second =
        resolve_conflicts(&merge, &[ConflictResolution::Theirs]).expect("second resolution");

    assert_eq!(first, second);
}

#[test]
fn resolve_does_not_mutate_merge() {
    let merge = conflicting_merge();
    let before = merge.clone();

    resolve_conflicts(
        &merge,
        &[ConflictResolution::Custom(String::from("\"/custom\""))],
    )
    .expect("resolve custom");

    assert_eq!(merge, before);
}

#[test]
fn resume_saved_state_then_resolve() {
    let target = TempTarget::new("resolve-resume");
    let path = merge_state_path(target.path());
    save_merge_state(&path, &conflicting_merge()).expect("save merge state");

    let resumed = load_merge_state(&path)
        .expect("load merge state")
        .expect("merge state is present");
    let resolved =
        resolve_conflicts(&resumed, &[ConflictResolution::Theirs]).expect("resolve resumed merge");

    assert_eq!(
        request_ref(&resolved, "req-1")
            .expect("resolved request")
            .url,
        "/theirs"
    );
}

#[test]
fn resolves_collection_and_environment_fields() {
    let base = collection_with(Vec::new());
    let mut ours = base.clone();
    let mut theirs = base.clone();
    ours.name = String::from("Ours API");
    theirs.name = String::from("Theirs API");
    let base_environment = Environment {
        name: String::from("Dev"),
        variables: vec![Variable::new("base_url", "https://base.example.test")],
    };
    ours.environments.push(Environment {
        name: String::from("Dev"),
        variables: vec![Variable::new("base_url", "https://ours.example.test")],
    });
    theirs.environments.push(Environment {
        name: String::from("Dev"),
        variables: vec![Variable::new("base_url", "https://theirs.example.test")],
    });
    let base = {
        let mut base = base;
        base.environments.push(base_environment);
        base
    };

    let merge = merge_collections(&base, &ours, &theirs);
    assert_eq!(merge.conflicts.len(), 2);

    let resolved = resolve_conflicts(
        &merge,
        &[ConflictResolution::Theirs, ConflictResolution::Theirs],
    )
    .expect("resolve collection and environment");

    assert_eq!(resolved.name, "Theirs API");
    assert_eq!(resolved.environments.len(), 1);
    assert_eq!(
        resolved.environments[0].variables[0].value,
        "https://theirs.example.test"
    );
}

#[test]
fn resolves_folder_field_by_path() {
    let mut base = collection_with(Vec::new());
    let mut folder = Folder::new("Users");
    folder.docs = Some(String::from("base"));
    base.root.items.push(Item::Folder(Box::new(folder)));
    let mut ours = base.clone();
    let mut theirs = base.clone();
    let Item::Folder(our_folder) = &mut ours.root.items[0] else {
        panic!("expected folder");
    };
    our_folder.docs = Some(String::from("ours"));
    let Item::Folder(their_folder) = &mut theirs.root.items[0] else {
        panic!("expected folder");
    };
    their_folder.docs = Some(String::from("theirs"));

    let merge = merge_collections(&base, &ours, &theirs);
    assert_eq!(merge.conflicts.len(), 1);
    assert_eq!(merge.conflicts[0].item.key, "path:Users");

    let resolved =
        resolve_conflicts(&merge, &[ConflictResolution::Theirs]).expect("resolve folder");

    let Item::Folder(folder) = &resolved.root.items[0] else {
        panic!("expected resolved folder");
    };
    assert_eq!(folder.docs.as_deref(), Some("theirs"));
}

#[test]
fn restores_request_on_modify_delete() {
    let base = collection_with(vec![request("req-1", "Ping", "/base")]);
    let ours = collection_with(Vec::new());
    let mut theirs = base.clone();
    request_mut(&mut theirs, "req-1").url = String::from("/theirs");

    let merge = merge_collections(&base, &ours, &theirs);
    assert_eq!(merge.conflicts.len(), 1);
    assert_eq!(merge.conflicts[0].kind, ConflictKind::ModifyDelete);
    assert!(merge.conflicts[0].theirs.is_some());

    let resolved =
        resolve_conflicts(&merge, &[ConflictResolution::Theirs]).expect("restore request");

    assert_eq!(
        request_ref(&resolved, "req-1")
            .expect("restored request")
            .url,
        "/theirs"
    );
}

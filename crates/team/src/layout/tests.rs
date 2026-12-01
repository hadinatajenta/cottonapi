use super::{is_safe_slug, slugify, write_collection, CollectionManifest};
use crate::error::TeamError;
use crate::new_id;
use cottonapi_core::{Collection, Environment, Folder, Item, KeyValue, Method, Request, Variable};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use ulid::Ulid;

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

fn sample_collection() -> Collection {
    let mut collection = Collection::new("Sample API");
    collection.version = Some(String::from("1.0"));

    let mut auth = Folder::new("Auth");
    auth.items.push(Item::Request(Box::new(Request::new(
        "Login",
        Method::new("POST"),
        "https://api.example.test/login",
    ))));

    collection.root.items.push(Item::Folder(Box::new(auth)));
    collection
        .root
        .items
        .push(Item::Request(Box::new(Request::new(
            "Ping",
            Method::new("GET"),
            "https://api.example.test/ping",
        ))));

    collection.environments.push(Environment {
        name: String::from("Dev"),
        variables: vec![Variable::new("base_url", "https://api.example.test")],
    });

    collection
}

fn write_to(target: &TempTarget, collection: &mut Collection) {
    write_collection(collection, target.path()).expect("write collection");
}

fn collect_files(directory: &Path, files: &mut Vec<PathBuf>) {
    let children = fs::read_dir(directory).expect("read directory");
    for child in children {
        let path = child.expect("read entry").path();
        if path.is_dir() {
            collect_files(&path, files);
        } else {
            files.push(path);
        }
    }
}

fn file_list(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_files(root, &mut files);
    files.sort();
    files
}

fn read_tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    file_list(root)
        .into_iter()
        .map(|path| {
            let relative = path
                .strip_prefix(root)
                .expect("relative path")
                .to_string_lossy()
                .replace('\\', "/");
            (relative, fs::read(&path).expect("read file"))
        })
        .collect()
}

#[test]
fn slugify_sanitizes_path_traversal() {
    let slug = slugify("../../etc/passwd");

    assert!(!slug.contains('/'));
    assert!(!slug.contains('\\'));
    assert!(!slug.contains(".."));
    assert!(is_safe_slug(&slug));
    assert_eq!(slug, "etc-passwd");
}

#[test]
fn slugify_handles_empty_and_symbols() {
    assert_eq!(slugify(""), "untitled");
    assert_eq!(slugify("..."), "untitled");
    assert_eq!(slugify("///"), "untitled");
    assert_eq!(slugify("Hello World!"), "hello-world");
}

#[test]
fn slugify_collapses_and_truncates() {
    assert_eq!(slugify("--A__B..C--"), "a-b-c");

    let slug = slugify(&"a".repeat(200));
    assert!(
        slug.len() <= 60,
        "slug must fit 60 bytes, got {}",
        slug.len()
    );
    assert!(is_safe_slug(&slug));
}

#[test]
fn slugify_avoids_windows_reserved_names() {
    assert_eq!(slugify("con"), "con-item");
    assert_eq!(slugify("NUL"), "nul-item");
    assert_eq!(slugify("Com1"), "com1-item");
}

#[test]
fn is_safe_slug_rejects_unsafe_values() {
    for unsafe_slug in ["../x", "a/b", "a\\b", "-a", "a-", ""] {
        assert!(!is_safe_slug(unsafe_slug), "{unsafe_slug} must be rejected");
    }

    assert!(is_safe_slug("auth"));
    assert!(is_safe_slug("orders-v2"));
}

#[test]
fn write_creates_expected_layout() {
    let target = TempTarget::new("layout");
    let mut collection = sample_collection();

    let report = write_collection(&mut collection, target.path()).expect("write collection");

    assert_eq!(report.requests, 2);
    assert_eq!(report.folders, 1);
    assert_eq!(report.environments, 1);

    for relative in [
        "cotton.json",
        "folder.json",
        "environments/dev.env.json",
        "auth/folder.json",
        "auth/login.req.json",
        ".gitignore",
        ".gitattributes",
    ] {
        assert!(target.path().join(relative).is_file(), "missing {relative}");
    }
}

#[test]
fn write_manifest_contains_identity() {
    let target = TempTarget::new("manifest");
    let mut collection = sample_collection();

    write_to(&target, &mut collection);

    let tree = read_tree(target.path());
    let manifest: CollectionManifest =
        serde_json::from_slice(&tree["cotton.json"]).expect("parse manifest");

    assert_eq!(manifest.format_version, 1);
    assert_eq!(manifest.name, "Sample API");
    assert_eq!(manifest.version.as_deref(), Some("1.0"));
    assert_eq!(
        Some(manifest.id.as_str()),
        collection.root.id.as_deref(),
        "manifest id must match root id"
    );
}

#[test]
fn write_assigns_ids_and_sequences() {
    let target = TempTarget::new("sequences");
    let mut collection = Collection::new("Sequences");

    collection
        .root
        .items
        .push(Item::Request(Box::new(Request::new(
            "First",
            Method::new("GET"),
            "https://api.example.test/first",
        ))));
    collection
        .root
        .items
        .push(Item::Request(Box::new(Request::new(
            "Second",
            Method::new("GET"),
            "https://api.example.test/second",
        ))));
    collection
        .root
        .items
        .push(Item::Folder(Box::new(Folder::new("Nested"))));

    write_to(&target, &mut collection);

    assert_eq!(collection.root.seq, Some(0));
    assert!(collection.root.id.is_some());

    let first = request_from(&collection.root.items[0]);
    assert_eq!(first.seq, Some(10));
    assert_valid_ulid(&first.id);

    let second = request_from(&collection.root.items[1]);
    assert_eq!(second.seq, Some(20));
    assert_valid_ulid(&second.id);

    let nested = folder_from(&collection.root.items[2]);
    assert_eq!(nested.seq, Some(30));
    assert_valid_ulid(&nested.id);
}

#[test]
fn write_is_deterministic() {
    let first = TempTarget::new("deterministic-first");
    let second = TempTarget::new("deterministic-second");
    let mut collection = sample_collection();

    write_to(&first, &mut collection);
    write_to(&second, &mut collection);

    assert_eq!(read_tree(first.path()), read_tree(second.path()));
}

#[test]
fn write_rejects_non_empty_target() {
    let target = TempTarget::new("non-empty");
    fs::create_dir_all(target.path()).expect("create target");
    fs::write(target.path().join("foreign.txt"), "keep").expect("write foreign");
    let mut collection = sample_collection();

    let error = write_collection(&mut collection, target.path()).expect_err("non-empty target");

    assert!(matches!(error, TeamError::InvalidPath(_)));
    assert_eq!(
        fs::read_to_string(target.path().join("foreign.txt")).expect("read foreign"),
        "keep"
    );

    let file_target = TempTarget::new("file-target");
    fs::write(file_target.path(), "not a directory").expect("write file target");

    let error = write_collection(&mut collection, file_target.path()).expect_err("file target");

    assert!(matches!(error, TeamError::InvalidPath(_)));
}

#[test]
fn write_keeps_names_inside_target() {
    let target = TempTarget::new("escape");
    let mut collection = Collection::new("Escape");

    collection
        .root
        .items
        .push(Item::Request(Box::new(Request::new(
            "../../escape",
            Method::new("GET"),
            "https://api.example.test/escape",
        ))));
    collection
        .root
        .items
        .push(Item::Folder(Box::new(Folder::new("../evil"))));

    write_to(&target, &mut collection);

    let tree = read_tree(target.path());
    assert!(tree.contains_key("escape.req.json"));
    assert!(tree.contains_key("evil/folder.json"));

    let canonical_target = target.path().canonicalize().expect("canonical target");
    for path in file_list(target.path()) {
        let canonical = path.canonicalize().expect("canonical file");
        assert!(
            canonical.starts_with(&canonical_target),
            "path escaped target: {}",
            canonical.display()
        );
    }

    for relative in tree.keys() {
        assert!(!relative.contains(".."), "relative path {relative}");
    }
}

#[test]
fn write_disambiguates_duplicate_request_names() {
    let target = TempTarget::new("duplicate-requests");
    let mut collection = Collection::new("Duplicates");

    for _ in 0..2 {
        collection
            .root
            .items
            .push(Item::Request(Box::new(Request::new(
                "Same Name",
                Method::new("GET"),
                "https://api.example.test/same",
            ))));
    }

    write_to(&target, &mut collection);

    let tree = read_tree(target.path());
    let request_files: Vec<&String> = tree
        .keys()
        .filter(|key| key.ends_with(".req.json"))
        .collect();

    assert_eq!(request_files.len(), 2);
    assert_ne!(request_files[0], request_files[1]);
    assert!(request_files.iter().all(|key| key.starts_with("same-name")));
}

#[test]
fn write_gitignore_protects_local_state() {
    let target = TempTarget::new("gitignore");
    let mut collection = sample_collection();

    write_to(&target, &mut collection);

    let contents = fs::read_to_string(target.path().join(".gitignore")).expect("read gitignore");
    assert!(contents.contains(".cottonapi/"));
    assert_eq!(contents, ".cottonapi/\n");

    let attributes =
        fs::read_to_string(target.path().join(".gitattributes")).expect("read gitattributes");
    assert_eq!(attributes, "*.json text eol=lf\n");
}

#[test]
fn write_preserves_root_metadata() {
    let target = TempTarget::new("root-metadata");
    let mut collection = Collection::new("Metadata");
    collection.root.headers.push(KeyValue::new("X-Root", "yes"));
    collection
        .root
        .variables
        .push(Variable::new("root_var", "value"));
    collection.root.docs = Some(String::from("Root docs"));

    write_to(&target, &mut collection);

    let tree = read_tree(target.path());
    let folder: Folder = serde_json::from_slice(&tree["folder.json"]).expect("parse root folder");

    assert!(folder.id.is_some());
    assert_eq!(folder.seq, Some(0));
    assert!(folder.items.is_empty());
    assert_eq!(folder.headers.len(), 1);
    assert_eq!(folder.headers[0].name, "X-Root");
    assert_eq!(folder.headers[0].value, "yes");
    assert_eq!(folder.variables.len(), 1);
    assert_eq!(folder.variables[0].name, "root_var");
    assert_eq!(folder.docs.as_deref(), Some("Root docs"));
}

#[test]
fn write_avoids_reserved_root_directory_names() {
    let target = TempTarget::new("reserved-directories");
    let mut collection = Collection::new("Reserved");

    collection
        .root
        .items
        .push(Item::Folder(Box::new(Folder::new("environments"))));
    collection
        .root
        .items
        .push(Item::Folder(Box::new(Folder::new("cotton"))));

    write_to(&target, &mut collection);

    let tree = read_tree(target.path());
    let directories: Vec<String> = tree
        .keys()
        .filter_map(|key| key.strip_suffix("/folder.json").map(String::from))
        .collect();

    assert_eq!(directories.len(), 2);
    assert!(directories.iter().all(
        |directory| directory.starts_with("environments-") || directory.starts_with("cotton-")
    ));
    assert!(target.path().join("environments").is_dir());
}

#[test]
fn write_disambiguates_duplicate_environment_names() {
    let target = TempTarget::new("duplicate-environments");
    let mut collection = Collection::new("Environment Collisions");

    for _ in 0..2 {
        collection.environments.push(Environment {
            name: String::from("Dev"),
            variables: Vec::new(),
        });
    }

    write_to(&target, &mut collection);

    let tree = read_tree(target.path());
    assert!(tree.contains_key("environments/dev.env.json"));
    assert!(tree.contains_key("environments/dev-2.env.json"));
}

fn request_from(item: &Item) -> &Request {
    match item {
        Item::Request(request) => request,
        Item::Folder(_) => panic!("expected request item"),
    }
}

fn folder_from(item: &Item) -> &Folder {
    match item {
        Item::Folder(folder) => folder,
        Item::Request(_) => panic!("expected folder item"),
    }
}

fn assert_valid_ulid(id: &Option<String>) {
    let id = id.as_deref().expect("id assigned");
    assert!(Ulid::from_string(id).is_ok(), "invalid ULID {id}");
}

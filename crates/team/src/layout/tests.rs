use super::{
    is_safe_slug, read_collection, slugify, write_collection, write_collection_over,
    CollectionManifest,
};
use crate::error::TeamError;
use crate::new_id;
use cottonapi_core::{
    Auth, Collection, Environment, Folder, Item, KeyValue, Method, Request, Scripts, Variable,
};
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
        "environments/0001-dev.env.json",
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
fn write_indexes_duplicate_environment_names() {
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
    assert!(tree.contains_key("environments/0001-dev.env.json"));
    assert!(tree.contains_key("environments/0002-dev.env.json"));
}

fn full_collection() -> Collection {
    let mut collection = Collection::new("Round Trip");
    collection.version = Some(String::from("2.1"));
    collection
        .root
        .headers
        .push(KeyValue::new("X-Root", "root"));
    collection.root.auth = Auth::Bearer {
        token: String::from("root-token"),
    };
    collection
        .root
        .variables
        .push(Variable::new("root_var", "root-value"));
    collection.root.scripts = Scripts {
        pre_request: Some(String::from("console.log(\"root\")")),
        ..Scripts::default()
    };
    collection.root.docs = Some(String::from("Root docs"));

    let mut orders = Folder::new("Orders");
    orders.headers.push(KeyValue::new("X-Folder", "orders"));
    orders.auth = Auth::Basic {
        username: String::from("user"),
        password: String::from("pass"),
    };
    orders
        .variables
        .push(Variable::new("folder_var", "folder-value"));
    orders.scripts = Scripts {
        post_response: Some(String::from("console.log(\"orders\")")),
        ..Scripts::default()
    };
    orders.docs = Some(String::from("Orders docs"));
    orders.items.push(Item::Request(Box::new(Request::new(
        "List Orders",
        Method::new("GET"),
        "https://api.example.test/orders",
    ))));

    let mut history = Folder::new("History");
    history.items.push(Item::Request(Box::new(Request::new(
        "Old Orders",
        Method::new("GET"),
        "https://api.example.test/orders/history",
    ))));
    orders.items.push(Item::Folder(Box::new(history)));

    collection.root.items.push(Item::Folder(Box::new(orders)));
    collection
        .root
        .items
        .push(Item::Request(Box::new(Request::new(
            "Health",
            Method::new("GET"),
            "https://api.example.test/health",
        ))));

    collection.environments.push(Environment {
        name: String::from("Zulu"),
        variables: vec![Variable::new("base_url", "https://zulu.example.test")],
    });
    collection.environments.push(Environment {
        name: String::from("Alpha"),
        variables: vec![Variable::new("base_url", "https://alpha.example.test")],
    });

    collection
}

#[test]
fn read_round_trips_written_collection() {
    let target = TempTarget::new("read-round-trip");
    let mut collection = full_collection();

    write_to(&target, &mut collection);
    let read = read_collection(target.path()).expect("read collection");

    assert_eq!(read, collection);
}

#[test]
fn read_restores_item_order_from_seq() {
    let target = TempTarget::new("read-item-order");
    let mut collection = Collection::new("Item Order");

    collection
        .root
        .items
        .push(Item::Request(Box::new(Request::new(
            "Charlie",
            Method::new("GET"),
            "https://api.example.test/charlie",
        ))));

    let mut alpha = Folder::new("Alpha Folder");
    alpha.items.push(Item::Request(Box::new(Request::new(
        "Inside",
        Method::new("GET"),
        "https://api.example.test/inside",
    ))));
    collection.root.items.push(Item::Folder(Box::new(alpha)));
    collection
        .root
        .items
        .push(Item::Request(Box::new(Request::new(
            "Bravo",
            Method::new("GET"),
            "https://api.example.test/bravo",
        ))));

    write_to(&target, &mut collection);
    let read = read_collection(target.path()).expect("read collection");

    let names: Vec<&str> = read
        .root
        .items
        .iter()
        .map(|item| match item {
            Item::Request(request) => request.name.as_str(),
            Item::Folder(folder) => folder.name.as_str(),
        })
        .collect();

    assert_eq!(names, vec!["Charlie", "Alpha Folder", "Bravo"]);
    assert_eq!(read, collection);
}

#[test]
fn read_restores_environment_order() {
    let target = TempTarget::new("read-environment-order");
    let mut collection = Collection::new("Environment Order");

    collection.environments.push(Environment {
        name: String::from("Zulu"),
        variables: vec![Variable::new("host", "zulu")],
    });
    collection.environments.push(Environment {
        name: String::from("Alpha"),
        variables: vec![Variable::new("host", "alpha")],
    });

    write_to(&target, &mut collection);
    let read = read_collection(target.path()).expect("read collection");

    let names: Vec<&str> = read
        .environments
        .iter()
        .map(|environment| environment.name.as_str())
        .collect();

    assert_eq!(names, vec!["Zulu", "Alpha"]);
    assert!(target
        .path()
        .join("environments/0001-zulu.env.json")
        .is_file());
    assert!(target
        .path()
        .join("environments/0002-alpha.env.json")
        .is_file());
}

#[test]
fn read_restores_root_metadata() {
    let target = TempTarget::new("read-root-metadata");
    let mut collection = Collection::new("Root Metadata");
    collection
        .root
        .headers
        .push(KeyValue::new("X-Root", "root"));
    collection.root.auth = Auth::Bearer {
        token: String::from("root-token"),
    };
    collection
        .root
        .variables
        .push(Variable::new("root_var", "root-value"));
    collection.root.docs = Some(String::from("Root docs"));

    write_to(&target, &mut collection);
    let read = read_collection(target.path()).expect("read collection");
    let manifest: CollectionManifest = serde_json::from_slice(
        &fs::read(target.path().join("cotton.json")).expect("read manifest"),
    )
    .expect("parse manifest");

    assert_eq!(read.root.headers, collection.root.headers);
    assert_eq!(read.root.auth, collection.root.auth);
    assert_eq!(read.root.variables, collection.root.variables);
    assert_eq!(read.root.docs, collection.root.docs);
    assert_eq!(read.root.id.as_deref(), Some(manifest.id.as_str()));
}

#[test]
fn read_rejects_missing_manifest() {
    let target = TempTarget::new("read-missing-manifest");
    fs::create_dir_all(target.path()).expect("create target");

    let error = read_collection(target.path()).expect_err("missing manifest");

    assert!(matches!(error, TeamError::Io(_)));
}

#[test]
fn read_rejects_newer_format_version() {
    let target = TempTarget::new("read-newer-format");
    fs::create_dir_all(target.path()).expect("create target");
    fs::write(
        target.path().join("cotton.json"),
        r#"{"format_version": 2, "id": "01JTEST", "name": "Future"}"#,
    )
    .expect("write manifest");

    let error = read_collection(target.path()).expect_err("newer format version");

    match error {
        TeamError::InvalidPath(message) => assert!(message.contains("format_version")),
        other => panic!("expected InvalidPath, got {other:?}"),
    }
}

#[test]
fn read_rejects_folder_metadata_with_items() {
    let target = TempTarget::new("read-folder-items");
    fs::create_dir_all(target.path()).expect("create target");
    fs::write(
        target.path().join("cotton.json"),
        r#"{"format_version": 1, "id": "01JTEST", "name": "Broken"}"#,
    )
    .expect("write manifest");

    let mut root = Folder::new("Broken");
    root.items.push(Item::Request(Box::new(Request::new(
        "Unexpected",
        Method::new("GET"),
        "https://api.example.test/unexpected",
    ))));
    fs::write(
        target.path().join("folder.json"),
        serde_json::to_vec(&root).expect("serialize folder"),
    )
    .expect("write folder metadata");

    let error = read_collection(target.path()).expect_err("folder metadata with items");

    assert!(matches!(error, TeamError::InvalidPath(_)));
}

#[test]
fn read_ignores_unrelated_repository_files() {
    let target = TempTarget::new("read-unrelated");
    let mut collection = sample_collection();
    write_to(&target, &mut collection);

    fs::write(target.path().join("README.md"), "# Docs\n").expect("write readme");
    fs::create_dir_all(target.path().join("docs")).expect("create docs");
    fs::write(target.path().join("docs/notes.md"), "notes\n").expect("write notes");
    fs::create_dir_all(target.path().join(".github/workflows")).expect("create workflows");
    fs::write(target.path().join(".github/workflows/ci.yml"), "name: ci\n")
        .expect("write workflow");
    fs::write(target.path().join("cotton.team.json"), "{}\n").expect("write team config");

    let read = read_collection(target.path()).expect("read collection");

    assert_eq!(read, collection);
}

#[test]
fn read_rejects_broken_folder_with_requests() {
    let target = TempTarget::new("read-broken-folder");
    let mut collection = sample_collection();
    write_to(&target, &mut collection);

    let broken = target.path().join("broken");
    fs::create_dir_all(&broken).expect("create broken folder");
    fs::write(
        broken.join("x.req.json"),
        serde_json::to_vec(&Request::new(
            "Orphan",
            Method::new("GET"),
            "https://api.example.test/orphan",
        ))
        .expect("serialize request"),
    )
    .expect("write orphan request");

    let error = read_collection(target.path()).expect_err("broken folder");

    assert!(matches!(error, TeamError::InvalidPath(_)));
}

#[cfg(unix)]
#[test]
fn read_rejects_symlink_entry() {
    use std::os::unix::fs::symlink;

    let target = TempTarget::new("read-symlink");
    let mut collection = sample_collection();
    write_to(&target, &mut collection);

    symlink("cotton.json", target.path().join("linked.req.json")).expect("create symlink");

    let error = read_collection(target.path()).expect_err("symlink entry");

    assert!(matches!(error, TeamError::InvalidPath(_)));
}

#[cfg(unix)]
#[test]
fn read_rejects_symlinked_manifest() {
    use std::os::unix::fs::symlink;

    let target = TempTarget::new("read-symlink-manifest");
    let external = TempTarget::new("read-symlink-manifest-external");
    let mut collection = sample_collection();
    write_to(&target, &mut collection);

    fs::create_dir_all(external.path()).expect("create external target");
    fs::write(
        external.path().join("cotton.json"),
        r#"{"format_version": 1, "id": "01JTEST", "name": "External"}"#,
    )
    .expect("write external manifest");

    fs::remove_file(target.path().join("cotton.json")).expect("remove manifest");
    symlink(
        external.path().join("cotton.json"),
        target.path().join("cotton.json"),
    )
    .expect("create manifest symlink");

    let error = read_collection(target.path()).expect_err("symlinked manifest");

    assert!(matches!(error, TeamError::InvalidPath(_)));
}

#[cfg(unix)]
#[test]
fn read_rejects_symlinked_folder_metadata() {
    use std::os::unix::fs::symlink;

    let target = TempTarget::new("read-symlink-folder-metadata");
    let external = TempTarget::new("read-symlink-folder-metadata-external");
    let mut collection = sample_collection();
    write_to(&target, &mut collection);

    fs::create_dir_all(external.path()).expect("create external target");
    fs::write(
        external.path().join("folder.json"),
        r#"{"name": "External"}"#,
    )
    .expect("write external folder metadata");

    let metadata_path = target.path().join("auth/folder.json");
    fs::remove_file(&metadata_path).expect("remove folder metadata");
    symlink(external.path().join("folder.json"), &metadata_path)
        .expect("create folder metadata symlink");

    let error = read_collection(target.path()).expect_err("symlinked folder metadata");

    assert!(matches!(error, TeamError::InvalidPath(_)));
}

#[cfg(unix)]
#[test]
fn read_rejects_symlinked_environment_file() {
    use std::os::unix::fs::symlink;

    let target = TempTarget::new("read-symlink-environment");
    let external = TempTarget::new("read-symlink-environment-external");
    let mut collection = sample_collection();
    write_to(&target, &mut collection);

    fs::create_dir_all(external.path()).expect("create external target");
    fs::write(
        external.path().join("dev.env.json"),
        r#"{"name": "External", "variables": []}"#,
    )
    .expect("write external environment");

    let environment_path = target.path().join("environments/0001-dev.env.json");
    fs::remove_file(&environment_path).expect("remove environment");
    symlink(external.path().join("dev.env.json"), &environment_path)
        .expect("create environment symlink");

    let error = read_collection(target.path()).expect_err("symlinked environment");

    assert!(matches!(error, TeamError::InvalidPath(_)));
}

#[test]
fn read_preserves_metadata_of_nested_folder() {
    let target = TempTarget::new("read-nested-metadata");
    let mut collection = Collection::new("Nested Metadata");

    let mut child = Folder::new("Child");
    child.headers.push(KeyValue::new("X-Child", "child"));
    child.auth = Auth::Basic {
        username: String::from("child-user"),
        password: String::from("child-pass"),
    };
    child
        .variables
        .push(Variable::new("child_var", "child-value"));
    child.scripts = Scripts {
        tests: Some(String::from("assert true")),
        ..Scripts::default()
    };
    child.docs = Some(String::from("Child docs"));
    collection.root.items.push(Item::Folder(Box::new(child)));

    write_to(&target, &mut collection);
    let read = read_collection(target.path()).expect("read collection");

    let written_child = folder_from(&collection.root.items[0]);
    let read_child = folder_from(&read.root.items[0]);

    assert_eq!(read_child, written_child);
    assert_eq!(read_child.seq, Some(10));
    assert_eq!(read_child.headers[0].name, "X-Child");
    assert_eq!(read_child.auth, written_child.auth);
    assert_eq!(read_child.variables[0].name, "child_var");
    assert_eq!(read_child.scripts.tests.as_deref(), Some("assert true"));
    assert_eq!(read_child.docs.as_deref(), Some("Child docs"));
}

#[test]
fn read_missing_environments_directory_yields_empty_list() {
    let target = TempTarget::new("read-no-environments");
    let mut collection = sample_collection();
    write_to(&target, &mut collection);
    fs::remove_dir_all(target.path().join("environments")).expect("remove environments");

    let read = read_collection(target.path()).expect("read collection");

    assert!(read.environments.is_empty());
}

const SECRET_VALUE: &str = "super-secret-token-value";
const PLAIN_VALUE: &str = "visible-plain-value";

fn secret_variable(name: &str, value: &str) -> Variable {
    Variable {
        name: name.to_string(),
        value: value.to_string(),
        enabled: true,
        expression: false,
        secret: true,
    }
}

fn secret_collection() -> Collection {
    let mut collection = Collection::new("Secrets");
    collection
        .root
        .variables
        .push(secret_variable("root_token", SECRET_VALUE));
    collection
        .root
        .variables
        .push(Variable::new("root_plain", PLAIN_VALUE));

    collection.environments.push(Environment {
        name: String::from("Dev"),
        variables: vec![
            secret_variable("env_token", SECRET_VALUE),
            Variable::new("env_plain", PLAIN_VALUE),
        ],
    });

    let mut folder = Folder::new("Auth");
    folder
        .variables
        .push(secret_variable("folder_token", SECRET_VALUE));
    folder
        .variables
        .push(Variable::new("folder_plain", PLAIN_VALUE));

    let mut request = Request::new(
        "Login",
        Method::new("POST"),
        "https://api.example.test/login",
    );
    request
        .variables
        .push(secret_variable("request_token", SECRET_VALUE));
    request
        .variables
        .push(Variable::new("request_plain", PLAIN_VALUE));
    folder.items.push(Item::Request(Box::new(request)));

    collection.root.items.push(Item::Folder(Box::new(folder)));
    collection
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

#[test]
fn write_collection_never_writes_secret_values() {
    let target = TempTarget::new("secret-scan");
    let mut collection = secret_collection();

    write_to(&target, &mut collection);

    let mut files = Vec::new();
    collect_files(target.path(), &mut files);
    assert!(!files.is_empty());

    for path in &files {
        let contents = fs::read(path).expect("read written file");
        assert!(
            !contains_bytes(&contents, SECRET_VALUE.as_bytes()),
            "secret value leaked into {}",
            path.display()
        );
    }

    let tree = read_tree(target.path());
    assert!(
        tree.values()
            .any(|contents| contains_bytes(contents, PLAIN_VALUE.as_bytes())),
        "non-secret value must stay in written files"
    );
}

#[test]
fn write_collection_keeps_secret_values_in_memory() {
    let target = TempTarget::new("secret-memory");
    let mut collection = secret_collection();

    write_to(&target, &mut collection);

    let entries = crate::secrets::collect_secret_entries(&collection);
    assert_eq!(entries.len(), 4);
    for entry in &entries {
        assert_eq!(entry.value, SECRET_VALUE);
    }

    assert_eq!(collection.environments[0].variables[0].value, SECRET_VALUE);
}

#[test]
fn write_collection_round_trip_with_secret_names() {
    let target = TempTarget::new("secret-round-trip");
    let mut collection = secret_collection();

    write_to(&target, &mut collection);
    let read = read_collection(target.path()).expect("read collection");

    let root_secret = read
        .root
        .variables
        .iter()
        .find(|variable| variable.name == "root_token")
        .expect("root secret");
    assert!(root_secret.secret);
    assert_eq!(root_secret.value, "");

    let environment_secret = read.environments[0]
        .variables
        .iter()
        .find(|variable| variable.name == "env_token")
        .expect("environment secret");
    assert!(environment_secret.secret);
    assert_eq!(environment_secret.value, "");

    let Item::Folder(folder) = &read.root.items[0] else {
        panic!("expected folder");
    };
    let folder_secret = folder
        .variables
        .iter()
        .find(|variable| variable.name == "folder_token")
        .expect("folder secret");
    assert!(folder_secret.secret);
    assert_eq!(folder_secret.value, "");

    let Item::Request(request) = &folder.items[0] else {
        panic!("expected request");
    };
    let request_secret = request
        .variables
        .iter()
        .find(|variable| variable.name == "request_token")
        .expect("request secret");
    assert!(request_secret.secret);
    assert_eq!(request_secret.value, "");
}

#[test]
fn overwrite_updates_and_removes_stale_requests() {
    let target = TempTarget::new("overwrite-stale-requests");
    let mut collection = Collection::new("Overwrite");
    collection
        .root
        .items
        .push(Item::Request(Box::new(Request::new(
            "Alpha",
            Method::new("GET"),
            "https://api.example.test/alpha",
        ))));
    collection
        .root
        .items
        .push(Item::Request(Box::new(Request::new(
            "Bravo",
            Method::new("GET"),
            "https://api.example.test/bravo",
        ))));

    write_to(&target, &mut collection);

    let mut updated = collection.clone();
    let Item::Request(alpha) = &mut updated.root.items[0] else {
        panic!("expected request");
    };
    alpha.url = String::from("https://api.example.test/alpha-v2");
    updated.root.items.remove(1);
    updated.root.items.push(Item::Request(Box::new(Request::new(
        "Charlie",
        Method::new("POST"),
        "https://api.example.test/charlie",
    ))));

    write_collection_over(&mut updated, target.path()).expect("overwrite collection");

    assert_eq!(
        read_collection(target.path()).expect("read overwritten collection"),
        updated
    );
    assert!(!target.path().join("bravo.req.json").exists());
    assert!(target.path().join("charlie.req.json").is_file());
}

#[test]
fn overwrite_refuses_non_team_directory() {
    let target = TempTarget::new("overwrite-non-team");
    fs::create_dir_all(target.path()).expect("create target");
    fs::write(target.path().join("foreign.txt"), "keep").expect("write foreign");
    let mut collection = sample_collection();

    let error =
        write_collection_over(&mut collection, target.path()).expect_err("missing manifest");

    assert!(matches!(error, TeamError::InvalidPath(_)));
    assert_eq!(
        fs::read_to_string(target.path().join("foreign.txt")).expect("read foreign"),
        "keep"
    );
}

#[test]
fn overwrite_keeps_git_and_local_state() {
    let target = TempTarget::new("overwrite-local-state");
    let mut collection = sample_collection();
    write_to(&target, &mut collection);

    fs::create_dir_all(target.path().join(".git")).expect("create git");
    fs::write(target.path().join(".git/marker"), "git-data").expect("write git marker");
    fs::create_dir_all(target.path().join(".cottonapi")).expect("create local state");
    fs::write(target.path().join(".cottonapi/secrets.local.json"), "{}\n")
        .expect("write local state");

    let mut updated = collection.clone();
    updated.root.items.clear();
    write_collection_over(&mut updated, target.path()).expect("overwrite collection");

    assert_eq!(
        fs::read_to_string(target.path().join(".git/marker")).expect("read git marker"),
        "git-data"
    );
    assert_eq!(
        fs::read_to_string(target.path().join(".cottonapi/secrets.local.json"))
            .expect("read local state"),
        "{}\n"
    );
}

#[test]
fn overwrite_keeps_unrelated_repository_files() {
    let target = TempTarget::new("overwrite-unrelated");
    let mut collection = sample_collection();
    write_to(&target, &mut collection);

    fs::write(target.path().join("README.md"), "# Docs\n").expect("write readme");
    fs::create_dir_all(target.path().join("docs")).expect("create docs");
    fs::write(target.path().join("docs/notes.md"), "notes\n").expect("write notes");

    let mut updated = collection.clone();
    updated.root.items.clear();
    write_collection_over(&mut updated, target.path()).expect("overwrite collection");

    assert_eq!(
        fs::read_to_string(target.path().join("README.md")).expect("read readme"),
        "# Docs\n"
    );
    assert_eq!(
        fs::read_to_string(target.path().join("docs/notes.md")).expect("read notes"),
        "notes\n"
    );
    assert!(!target.path().join("auth").exists());
    assert!(target.path().join("environments").is_dir());
}

#[test]
fn overwrite_keeps_unrelated_req_json_files() {
    let target = TempTarget::new("overwrite-unrelated-requests");
    let mut collection = sample_collection();
    write_to(&target, &mut collection);

    fs::create_dir_all(target.path().join("docs")).expect("create docs");
    fs::write(
        target.path().join("docs/example.req.json"),
        "{\"name\":\"example\"}\n",
    )
    .expect("write docs request");
    fs::create_dir_all(target.path().join("archive")).expect("create archive");
    fs::write(
        target.path().join("archive/old.req.json"),
        "{\"name\":\"old\"}\n",
    )
    .expect("write archive request");

    write_collection_over(&mut collection, target.path()).expect("overwrite collection");

    assert_eq!(
        fs::read_to_string(target.path().join("docs/example.req.json")).expect("read docs request"),
        "{\"name\":\"example\"}\n"
    );
    assert_eq!(
        fs::read_to_string(target.path().join("archive/old.req.json"))
            .expect("read archive request"),
        "{\"name\":\"old\"}\n"
    );
}

#[test]
fn overwrite_keeps_unrelated_empty_directories() {
    let target = TempTarget::new("overwrite-unrelated-directories");
    let mut collection = sample_collection();
    write_to(&target, &mut collection);

    fs::create_dir_all(target.path().join("scratch")).expect("create scratch");
    fs::create_dir_all(target.path().join("docs/empty")).expect("create docs empty");

    write_collection_over(&mut collection, target.path()).expect("overwrite collection");

    assert!(target.path().join("scratch").is_dir());
    assert!(target.path().join("docs/empty").is_dir());
}

#[test]
fn overwrite_still_removes_stale_layout_folders() {
    let target = TempTarget::new("overwrite-stale-folders");
    let mut collection = sample_collection();
    write_to(&target, &mut collection);

    fs::create_dir_all(target.path().join("docs")).expect("create docs");
    fs::write(target.path().join("docs/notes.md"), "notes\n").expect("write notes");

    let mut updated = collection.clone();
    updated.root.items.clear();
    write_collection_over(&mut updated, target.path()).expect("overwrite collection");

    assert!(!target.path().join("auth").exists());
    assert_eq!(
        fs::read_to_string(target.path().join("docs/notes.md")).expect("read notes"),
        "notes\n"
    );
}

#[test]
fn overwrite_preserves_custom_gitignore_and_ensures_cottonapi_entry() {
    let target = TempTarget::new("overwrite-gitignore");
    let mut collection = sample_collection();
    write_to(&target, &mut collection);

    fs::write(target.path().join(".gitignore"), "*.log\n").expect("write custom gitignore");
    fs::write(target.path().join(".gitattributes"), "* text=auto\n")
        .expect("write custom gitattributes");

    write_collection_over(&mut collection, target.path()).expect("overwrite collection");

    assert_eq!(
        fs::read_to_string(target.path().join(".gitignore")).expect("read gitignore"),
        "*.log\n.cottonapi/\n"
    );
    assert_eq!(
        fs::read_to_string(target.path().join(".gitattributes")).expect("read gitattributes"),
        "* text=auto\n"
    );

    fs::write(
        target.path().join(".gitignore"),
        "*.log\n.cottonapi/\ndist/\n",
    )
    .expect("write gitignore with entry");
    write_collection_over(&mut collection, target.path()).expect("overwrite collection again");

    assert_eq!(
        fs::read_to_string(target.path().join(".gitignore")).expect("read gitignore"),
        "*.log\n.cottonapi/\ndist/\n"
    );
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

use super::{discover, discover_with, discover_with_stats, DiscoveryOptions};
use std::fs;
use std::path::{Path, PathBuf};

fn workspace(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cottonapi-discovery-lib-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    dir
}

fn go_repo(root: &Path, name: &str, routes: &str) {
    let dir = root.join(name);
    fs::create_dir_all(&dir).expect("mkdir");
    fs::write(dir.join("go.mod"), "module example.com/x\n").expect("write");
    fs::write(
        dir.join("main.go"),
        format!("package main\n\nfunc main() {{\n{routes}\n}}\n"),
    )
    .expect("write");
}

#[test]
fn groups_multiple_repositories_into_folders_with_endpoint_prefixes() {
    let root = workspace("multi");
    go_repo(&root, "alpha", "    r.GET(\"/alpha\", handler)");
    go_repo(&root, "beta", "    r.GET(\"/beta\", handler)");

    let output = discover(&root).expect("discover");
    assert_eq!(output.collection.request_count(), 2);
    assert_eq!(output.collection.root.items.len(), 2);
    let names: Vec<String> = output
        .collection
        .root
        .items
        .iter()
        .map(|item| match item {
            cottonapi_core::Item::Folder(folder) => folder.name.clone(),
            _ => String::new(),
        })
        .collect();
    assert_eq!(names, vec!["alpha", "beta"]);
    for (item, expected_prefix) in output.collection.root.items.iter().zip(["alpha", "beta"]) {
        let cottonapi_core::Item::Folder(repo_folder) = item else {
            panic!("expected a repository folder");
        };
        assert_eq!(repo_folder.items.len(), 1);
        let cottonapi_core::Item::Folder(prefix_folder) = &repo_folder.items[0] else {
            panic!("expected a prefix folder");
        };
        assert_eq!(prefix_folder.name, expected_prefix);
        assert_eq!(prefix_folder.request_count(), 1);
    }
}

#[test]
fn omits_the_repository_folder_for_a_single_repository() {
    let root = workspace("single");
    go_repo(&root, "service", "    r.GET(\"/ping\", handler)");

    let output = discover(&root).expect("discover");
    let collection_name = root
        .file_name()
        .expect("name")
        .to_string_lossy()
        .to_string();
    assert_eq!(output.collection.name, collection_name);
    assert!(output.collection.root.items.iter().all(|item| match item {
        cottonapi_core::Item::Folder(folder) => folder.name != collection_name,
        _ => true,
    }));
    assert_eq!(output.collection.root.items.len(), 1);
    match &output.collection.root.items[0] {
        cottonapi_core::Item::Folder(folder) => {
            assert_eq!(folder.name, "ping");
            assert_eq!(folder.request_count(), 1);
        }
        _ => panic!("expected a folder"),
    }
}

#[test]
fn reports_duplicates_and_keeps_one_request() {
    let root = workspace("dedupe");
    go_repo(
        &root,
        "dup",
        "    r.GET(\"/dup\", handler)\n    r.GET(\"/dup\", handler)",
    );

    let (output, stats) =
        discover_with_stats(&root, &DiscoveryOptions::default()).expect("discover");
    assert_eq!(output.collection.request_count(), 1);
    assert_eq!(stats.duplicates, 1);
    assert!(output
        .warnings
        .iter()
        .any(|warning| warning.contains("duplicate")));
}

#[test]
fn converts_malformed_files_into_warnings() {
    let root = workspace("malformed");
    let dir = root.join("broken");
    fs::create_dir_all(&dir).expect("mkdir");
    fs::write(dir.join("package.json"), "{\"name\":\"broken\"}\n").expect("write");
    fs::write(dir.join("swagger.json"), "{ not valid json").expect("write");

    let output = discover(&root).expect("discover");
    assert_eq!(output.collection.request_count(), 0);
    assert!(output
        .warnings
        .iter()
        .any(|warning| warning.contains("invalid API document")));
}

#[test]
fn enforces_max_files_and_reports_the_limit() {
    let root = workspace("limit");
    let dir = root.join("service");
    fs::create_dir_all(&dir).expect("mkdir");
    fs::write(dir.join("go.mod"), "module x\n").expect("write");
    fs::write(
        dir.join("one.go"),
        "package main\nfunc a() { r.GET(\"/one\", h) }\n",
    )
    .expect("write");
    fs::write(
        dir.join("two.go"),
        "package main\nfunc b() { r.GET(\"/two\", h) }\n",
    )
    .expect("write");

    let options = DiscoveryOptions {
        max_files: 1,
        include_tests: false,
    };
    let (_, stats) = discover_with_stats(&root, &options).expect("discover");
    assert!(stats.limit_hit);
    let output = discover_with(&root, &options).expect("discover");
    assert!(output
        .warnings
        .iter()
        .any(|warning| warning.contains("max_files")));
}

#[test]
fn enforces_max_files_across_repositories() {
    let root = workspace("limit-global");
    go_repo(&root, "alpha", "    r.GET(\"/alpha\", handler)");
    go_repo(&root, "beta", "    r.GET(\"/beta\", handler)");

    let options = DiscoveryOptions {
        max_files: 1,
        include_tests: false,
    };
    let (output, stats) = discover_with_stats(&root, &options).expect("discover");
    assert!(stats.limit_hit);
    assert_eq!(stats.files_scanned, 1);
    assert!(output.collection.request_count() <= 1);
}

#[test]
fn survives_malformed_files_without_panicking() {
    let root = workspace("malformed-all");
    let dir = root.join("broken");
    fs::create_dir_all(dir.join("routes")).expect("mkdir");
    fs::write(dir.join("go.mod"), "module broken\n").expect("write");
    fs::write(dir.join("main.go"), "package main\nfunc x() { r.GET(\n").expect("write");
    fs::write(dir.join("routes/api.php"), "<?php\nRoute::get(\n").expect("write");
    fs::write(dir.join("broken.http"), "GET\n").expect("write");
    fs::write(dir.join("swagger.json"), "not json").expect("write");

    let output = discover(&root).expect("discover");
    assert!(output
        .warnings
        .iter()
        .any(|warning| warning.contains("invalid API document")));
    assert!(output
        .warnings
        .iter()
        .any(|warning| warning.contains("missing a URL")));
}

#[test]
fn fails_only_for_a_missing_root() {
    let missing = std::env::temp_dir().join("cottonapi-discovery-definitely-missing");
    let _ = fs::remove_dir_all(&missing);
    assert!(discover(&missing).is_err());
}

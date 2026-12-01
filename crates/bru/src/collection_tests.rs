use super::{is_collection, parse_collection, parse_request_file};
use cottonapi_core::{Item, Protocol};
use std::fs;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cottonapi-bru-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("environments")).expect("mkdir");
    dir
}

#[test]
fn reads_collection_folder_tree() {
    let dir = fixture("tree");
    fs::write(
        dir.join("bruno.json"),
        r#"{"version":"1","name":"Demo API","type":"collection"}"#,
    )
    .expect("write");
    fs::write(
        dir.join("collection.bru"),
        "meta {\n  type: collection\n}\n\nheaders {\n  accept: application/json\n}\n\nvars:pre-request {\n  host: http://localhost:8080\n}\n",
    )
    .expect("write");
    fs::write(
        dir.join("ping.bru"),
        "meta {\n  name: Ping\n  seq: 2\n}\n\nget {\n  url: {{host}}/ping\n}\n",
    )
    .expect("write");
    fs::create_dir_all(dir.join("users")).expect("mkdir");
    fs::write(
        dir.join("users").join("folder.bru"),
        "meta {\n  seq: 1\n}\n\nauth:bearer {\n  token: t\n}\n",
    )
    .expect("write");
    fs::write(
        dir.join("users").join("list.bru"),
        "meta {\n  name: List users\n  seq: 1\n}\n\nget {\n  url: {{host}}/users\n}\n",
    )
    .expect("write");
    fs::write(
        dir.join("environments").join("local.bru"),
        "vars {\n  host: http://localhost:3000\n}\n",
    )
    .expect("write");

    assert!(is_collection(&dir));
    let collection = parse_collection(&dir).expect("collection").collection;
    assert_eq!(collection.name, "Demo API");
    assert_eq!(collection.request_count(), 2);
    assert_eq!(collection.environments.len(), 1);
    assert_eq!(collection.environments[0].variables[0].name, "host");
    assert_eq!(collection.root.headers[0].name, "accept");

    let Item::Folder(users) = &collection.root.items[0] else {
        panic!("expected folder first because seq=1 sorts before seq=2");
    };
    assert_eq!(users.name, "users");
    assert_eq!(users.auth.label(), "bearer");
}

#[test]
fn reads_single_request_file() {
    let dir = fixture("single");
    let path = dir.join("one.bru");
    fs::write(
        &path,
        "meta {\n  name: One\n}\n\nhttp {\n  method: put\n  url: https://x.dev\n}\n",
    )
    .expect("write");
    let request = parse_request_file(&path).expect("request");
    assert_eq!(request.method.as_str(), "PUT");
    assert_eq!(request.protocol, Protocol::Http);
}

#[test]
fn rejects_missing_method_block() {
    let dir = fixture("invalid");
    let path = dir.join("bad.bru");
    fs::write(&path, "meta {\n  name: Bad\n}\n").expect("write");
    let error = parse_request_file(&path).expect_err("must fail");
    assert!(error.to_string().contains("missing request method block"));
}

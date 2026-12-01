use cottonapi_core::{Body, Collection, Folder, Item};
use cottonapi_import::{import_path, parse_curl};
use cottonapi_team::layout::{read_collection, write_collection};
use cottonapi_team::new_id;
use cottonapi_team::secrets::redact_secret_values;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

const HOSTILE_NAMES: [&str; 4] = [
    "../../etc/passwd",
    "..\\..\\windows\\system32",
    "con",
    "a/b",
];

fn temp_target(label: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("cottonapi-team-{label}-{}", new_id()));
    fs::create_dir_all(&path).expect("create temp target");
    path
}

struct TempTarget {
    path: PathBuf,
}

impl TempTarget {
    fn new(label: &str) -> Self {
        Self {
            path: temp_target(label),
        }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempTarget {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn assert_round_trip(mut collection: Collection, label: &str) {
    let first = TempTarget::new(&format!("{label}-first"));
    let second = TempTarget::new(&format!("{label}-repeat"));

    write_collection(&mut collection, first.path()).expect("write collection");
    let mut read = read_collection(first.path()).expect("read collection");
    assert_eq!(
        read,
        redact_secret_values(&collection),
        "round trip mismatch for {label}"
    );

    write_collection(&mut read, second.path()).expect("rewrite collection");
    assert_eq!(
        read_tree(first.path()),
        read_tree(second.path()),
        "second write is not byte identical for {label}"
    );
}

fn read_tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut tree = BTreeMap::new();
    collect_tree(root, root, &mut tree);
    tree
}

fn collect_tree(root: &Path, directory: &Path, tree: &mut BTreeMap<String, Vec<u8>>) {
    for entry in fs::read_dir(directory).expect("read directory") {
        let path = entry.expect("read entry").path();
        if path.is_dir() {
            collect_tree(root, &path, tree);
            continue;
        }

        let relative = path
            .strip_prefix(root)
            .expect("relative path")
            .to_string_lossy()
            .replace('\\', "/");
        tree.insert(relative, fs::read(&path).expect("read file"));
    }
}

fn bruno_collection_fixture(directory: &Path) -> Collection {
    fs::create_dir_all(directory.join("users")).expect("create users fixture");
    fs::create_dir_all(directory.join("environments")).expect("create environments fixture");

    fs::write(
        directory.join("bruno.json"),
        r#"{"version":"1","name":"Demo API","type":"collection"}"#,
    )
    .expect("write bruno manifest");
    fs::write(
        directory.join("collection.bru"),
        "meta {\n  type: collection\n}\n\nheaders {\n  accept: application/json\n  x-demo: collection\n}\n\nvars:pre-request {\n  host: http://localhost:8080\n  token: dummy-token\n}\n",
    )
    .expect("write collection config");
    fs::write(
        directory.join("ping.bru"),
        "meta {\n  name: Ping\n  seq: 2\n}\n\nget {\n  url: {{host}}/ping\n}\n\nheaders {\n  accept: application/json\n}\n",
    )
    .expect("write ping request");
    fs::write(
        directory.join("users").join("folder.bru"),
        "meta {\n  seq: 1\n}\n\nheaders {\n  x-folder: users\n}\n\nvars:pre-request {\n  user_id: 1\n}\n",
    )
    .expect("write users folder config");
    fs::write(
        directory.join("users").join("list.bru"),
        "meta {\n  name: List users\n  seq: 1\n}\n\nget {\n  url: {{host}}/users\n}\n\nparams:query {\n  page: 1\n}\n",
    )
    .expect("write list request");
    fs::write(
        directory.join("environments").join("local.bru"),
        "vars {\n  host: http://localhost:3000\n  token: dummy-token\n}\n",
    )
    .expect("write local environment");

    import_path(directory).expect("import bruno collection").0
}

fn bruno_request_fixture(directory: &Path) -> Collection {
    fs::create_dir_all(directory).expect("create bruno request fixture");
    let path = directory.join("single.bru");
    fs::write(
        &path,
        "meta {\n  name: Single request\n}\n\nhttp {\n  method: patch\n  url: https://api.example.test/items/1\n}\n\nheaders {\n  accept: application/json\n}\n\nauth:bearer {\n  token: dummy-token\n}\n\nbody:json {\n  {\"name\":\"demo\"}\n}\n",
    )
    .expect("write bruno request");

    import_path(&path).expect("import bruno request").0
}

fn postman_collection_fixture(directory: &Path) -> Collection {
    fs::create_dir_all(directory).expect("create postman collection fixture");
    let path = directory.join("demo.postman.json");
    fs::write(
        &path,
        r#"{
          "info": {
            "name": "Demo Postman",
            "version": "1.2",
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
          },
          "variable": [
            { "key": "base_url", "value": "https://api.example.test" },
            { "key": "api_token", "value": "dummy-token", "type": "secret" }
          ],
          "item": [
            {
              "name": "Ping",
              "request": {
                "method": "GET",
                "url": {
                  "raw": "https://api.example.test/ping?verbose=1",
                  "query": [{ "key": "verbose", "value": "1" }]
                },
                "header": [{ "key": "accept", "value": "application/json" }],
                "auth": {
                  "type": "bearer",
                  "bearer": [{ "key": "token", "value": "dummy-token" }]
                }
              },
              "event": [
                {
                  "listen": "test",
                  "script": { "exec": ["pm.test('ok', () => {});"] }
                }
              ]
            },
            {
              "name": "Users",
              "auth": {
                "type": "basic",
                "basic": [
                  { "key": "username", "value": "demo" },
                  { "key": "password", "value": "dummy-pass" }
                ]
              },
              "item": [
                {
                  "name": "Create User",
                  "request": {
                    "method": "POST",
                    "url": "https://api.example.test/users",
                    "header": [{ "key": "content-type", "value": "application/json" }],
                    "body": {
                      "mode": "raw",
                      "raw": "{\"name\":\"Ada\"}",
                      "options": { "raw": { "language": "json" } }
                    }
                  }
                },
                {
                  "name": "Admin",
                  "item": [
                    {
                      "name": "Reset",
                      "request": {
                        "method": "POST",
                        "url": "https://api.example.test/users/:id/reset"
                      }
                    }
                  ]
                }
              ]
            },
            {
              "name": "Health",
              "request": {
                "method": "GET",
                "url": "https://api.example.test/health"
              }
            }
          ]
        }"#,
    )
    .expect("write postman collection");

    import_path(&path).expect("import postman collection").0
}

fn postman_environment_fixture(directory: &Path) -> Collection {
    fs::create_dir_all(directory).expect("create postman environment fixture");
    let path = directory.join("dev.postman_environment.json");
    fs::write(
        &path,
        r#"{
          "name": "dev",
          "values": [
            { "key": "base_url", "value": "https://api.example.test", "enabled": true, "type": "default" },
            { "key": "api_token", "value": "dummy-token", "enabled": true, "type": "secret" },
            { "key": "debug", "value": "true", "enabled": false }
          ]
        }"#,
    )
    .expect("write postman environment");

    import_path(&path).expect("import postman environment").0
}

fn har_collection_fixture(directory: &Path) -> Collection {
    fs::create_dir_all(directory).expect("create har fixture");
    let path = directory.join("session.har");
    fs::write(
        &path,
        r#"{
          "log": {
            "version": "1.2",
            "creator": { "name": "fixture", "version": "1.0" },
            "entries": [
              {
                "startedDateTime": "2026-01-01T00:00:00.000Z",
                "time": 12.5,
                "request": {
                  "method": "POST",
                  "url": "https://api.alpha.test/orders?expand=items",
                  "httpVersion": "HTTP/1.1",
                  "headers": [
                    { "name": "accept", "value": "application/json" },
                    { "name": "content-type", "value": "application/json" },
                    { "name": "content-length", "value": "17" }
                  ],
                  "queryString": [{ "name": "expand", "value": "items" }],
                  "cookies": [],
                  "headersSize": -1,
                  "bodySize": 17,
                  "postData": {
                    "mimeType": "application/json; charset=utf-8",
                    "text": "{\"name\":\"demo\"}"
                  }
                }
              },
              {
                "startedDateTime": "2026-01-01T00:00:01.000Z",
                "time": 8.0,
                "request": {
                  "method": "POST",
                  "url": "https://api.beta.test/uploads",
                  "httpVersion": "HTTP/1.1",
                  "headers": [{ "name": "accept", "value": "application/json" }],
                  "queryString": [],
                  "cookies": [],
                  "headersSize": -1,
                  "bodySize": 0,
                  "postData": {
                    "mimeType": "multipart/form-data",
                    "params": [
                      { "name": "title", "value": "demo" },
                      { "name": "file", "fileName": "a.txt", "contentType": "text/plain" }
                    ]
                  }
                }
              }
            ]
          }
        }"#,
    )
    .expect("write har");

    import_path(&path).expect("import har").0
}

fn curl_collection_fixture() -> Collection {
    let request = parse_curl(
        r#"curl -X POST "https://api.example.test/items?draft=1" -H "accept: application/json" -H "content-type: application/json" -d '{"name":"demo"}'"#,
    )
    .expect("parse curl");

    let mut collection = Collection::new("Curl Import");
    collection.root.name = collection.name.clone();
    collection.root.items.push(Item::Request(Box::new(request)));
    collection
}

fn item_order(folder: &Folder) -> Vec<String> {
    let mut order = Vec::new();
    for item in &folder.items {
        match item {
            Item::Request(request) => order.push(format!("request:{}", request.name)),
            Item::Folder(subfolder) => {
                order.push(format!("folder:{}", subfolder.name));
                order.extend(item_order(subfolder));
            }
        }
    }
    order
}

fn rename_hostile(folder: &mut Folder, index: &mut usize) {
    for item in &mut folder.items {
        match item {
            Item::Request(request) => {
                request.name = HOSTILE_NAMES[*index % HOSTILE_NAMES.len()].to_string();
                *index += 1;
            }
            Item::Folder(subfolder) => {
                subfolder.name = HOSTILE_NAMES[*index % HOSTILE_NAMES.len()].to_string();
                *index += 1;
                rename_hostile(subfolder, index);
            }
        }
    }
}

fn assert_inside_target(root: &Path) {
    let canonical_root = root.canonicalize().expect("canonical target");
    assert_inside_directory(root, root, &canonical_root);
}

fn assert_inside_directory(root: &Path, directory: &Path, canonical_root: &Path) {
    for entry in fs::read_dir(directory).expect("read directory") {
        let path = entry.expect("read entry").path();
        let relative = path.strip_prefix(root).expect("relative path");
        for component in relative.components() {
            assert!(
                !matches!(component, Component::ParentDir),
                "relative path escapes with ..: {}",
                relative.display()
            );
        }

        let canonical = path.canonicalize().expect("canonical entry");
        assert!(
            canonical.starts_with(canonical_root),
            "path escaped target: {}",
            canonical.display()
        );

        if path.is_dir() {
            assert_inside_directory(root, &path, canonical_root);
        }
    }
}

fn remove_json_keys(path: &Path, keys: &[&str]) {
    let contents = fs::read(path).expect("read json");
    let mut value: serde_json::Value = serde_json::from_slice(&contents).expect("parse json");
    let object = value.as_object_mut().expect("json object");
    for key in keys {
        object.remove(*key);
    }
    let encoded = serde_json::to_vec_pretty(&value).expect("serialize json");
    fs::write(path, encoded).expect("write json");
}

fn strip_item_ids(directory: &Path) {
    let metadata_path = directory.join("folder.json");
    if metadata_path.is_file() {
        remove_json_keys(&metadata_path, &["id"]);
    }

    for entry in fs::read_dir(directory).expect("read directory") {
        let path = entry.expect("read entry").path();
        if path.is_dir() {
            strip_item_ids(&path);
            continue;
        }

        if path.to_string_lossy().ends_with(".req.json") {
            remove_json_keys(&path, &["id"]);
        }
    }
}

fn assert_all_ids_none(folder: &Folder) {
    assert!(folder.id.is_none(), "folder {} keeps an id", folder.name);
    for item in &folder.items {
        match item {
            Item::Request(request) => {
                assert!(request.id.is_none(), "request {} keeps an id", request.name);
            }
            Item::Folder(subfolder) => assert_all_ids_none(subfolder),
        }
    }
}

fn assert_all_ids_present(folder: &Folder) {
    assert!(folder.id.is_some(), "folder {} lost its id", folder.name);
    for item in &folder.items {
        match item {
            Item::Request(request) => {
                assert!(request.id.is_some(), "request {} lost its id", request.name);
            }
            Item::Folder(subfolder) => assert_all_ids_present(subfolder),
        }
    }
}

#[test]
fn bruno_collection_round_trips() {
    let source = TempTarget::new("bruno-collection-source");
    let collection = bruno_collection_fixture(source.path());

    assert_eq!(collection.request_count(), 2);
    assert_eq!(collection.environments.len(), 1);
    assert!(!collection.root.headers.is_empty());

    assert_round_trip(collection, "bruno-collection");
}

#[test]
fn bruno_single_request_round_trips() {
    let source = TempTarget::new("bruno-request-source");
    let collection = bruno_request_fixture(source.path());

    let Item::Request(request) = &collection.root.items[0] else {
        panic!("expected a single request item");
    };
    assert_eq!(request.method.as_str(), "PATCH");
    assert!(matches!(request.body, Body::Raw { .. }));

    assert_round_trip(collection, "bruno-request");
}

#[test]
fn postman_collection_round_trips() {
    let source = TempTarget::new("postman-collection-source");
    let collection = postman_collection_fixture(source.path());

    assert_eq!(collection.request_count(), 4);
    assert_eq!(collection.root.folder_count(), 2);
    assert!(!collection.root.variables.is_empty());

    assert_round_trip(collection, "postman-collection");
}

#[test]
fn postman_environment_round_trips() {
    let source = TempTarget::new("postman-environment-source");
    let collection = postman_environment_fixture(source.path());

    assert_eq!(collection.environments.len(), 1);
    assert_eq!(collection.environments[0].name, "dev");
    assert!(collection.environments[0]
        .variables
        .iter()
        .any(|variable| variable.secret));

    assert_round_trip(collection, "postman-environment");
}

#[test]
fn har_collection_round_trips() {
    let source = TempTarget::new("har-source");
    let collection = har_collection_fixture(source.path());

    assert_eq!(collection.root.items.len(), 2);
    let Item::Folder(alpha) = &collection.root.items[0] else {
        panic!("expected a host folder");
    };
    let Item::Folder(beta) = &collection.root.items[1] else {
        panic!("expected a host folder");
    };
    let Item::Request(json_request) = &alpha.items[0] else {
        panic!("expected a json request");
    };
    let Item::Request(multipart_request) = &beta.items[0] else {
        panic!("expected a multipart request");
    };
    assert!(matches!(json_request.body, Body::Raw { .. }));
    assert!(matches!(multipart_request.body, Body::Multipart { .. }));
    assert_eq!(json_request.query[0].name, "expand");

    assert_round_trip(collection, "har");
}

#[test]
fn curl_request_round_trips() {
    let collection = curl_collection_fixture();
    let Item::Request(request) = &collection.root.items[0] else {
        panic!("expected a curl request item");
    };
    assert_eq!(request.method.as_str(), "POST");
    assert!(!request.headers.is_empty());
    assert!(matches!(request.body, Body::Raw { .. }));

    assert_round_trip(collection, "curl");
}

#[test]
fn write_read_write_is_byte_identical() {
    let source = TempTarget::new("byte-identical-source");
    let mut collection = bruno_collection_fixture(source.path());
    let first = TempTarget::new("byte-identical-first");
    let second = TempTarget::new("byte-identical-second");

    write_collection(&mut collection, first.path()).expect("write collection");
    let mut read = read_collection(first.path()).expect("read collection");
    write_collection(&mut read, second.path()).expect("rewrite collection");

    let first_tree = read_tree(first.path());
    let second_tree = read_tree(second.path());

    assert_eq!(first_tree, second_tree);
    for relative in first_tree.keys() {
        let components: Vec<Component> = Path::new(relative).components().collect();
        assert!(
            !components
                .iter()
                .any(|component| matches!(component, Component::ParentDir)),
            "relative path escapes with ..: {relative}"
        );
    }
}

#[test]
fn round_trip_preserves_nested_request_order() {
    let source = TempTarget::new("nested-order-source");
    let mut collection = postman_collection_fixture(source.path());
    let expected_order = item_order(&collection.root);

    assert!(collection.root.items.len() >= 3);
    assert!(matches!(collection.root.items[0], Item::Request(_)));
    assert!(matches!(collection.root.items[1], Item::Folder(_)));
    assert!(matches!(collection.root.items[2], Item::Request(_)));

    let target = TempTarget::new("nested-order-target");
    write_collection(&mut collection, target.path()).expect("write collection");
    let read = read_collection(target.path()).expect("read collection");

    assert_eq!(item_order(&read.root), expected_order);
}

#[test]
fn hostile_names_stay_inside_target() {
    let source = TempTarget::new("hostile-source");
    let mut collection = postman_collection_fixture(source.path());
    let mut renamed = 0usize;
    rename_hostile(&mut collection.root, &mut renamed);
    assert!(renamed >= HOSTILE_NAMES.len());
    assert!(item_order(&collection.root)
        .iter()
        .any(|name| name.contains("..")));

    let target = TempTarget::new("hostile-target");
    write_collection(&mut collection, target.path()).expect("write hostile collection");
    let mut read = read_collection(target.path()).expect("read hostile collection");
    assert_inside_target(target.path());
    assert_eq!(read.request_count(), collection.request_count());
    assert_eq!(read.root.folder_count(), collection.root.folder_count());

    let tree = read_tree(target.path());
    let request_files = tree
        .keys()
        .filter(|relative| relative.ends_with(".req.json"))
        .count();
    let folder_files = tree
        .keys()
        .filter(|relative| relative.ends_with("folder.json"))
        .count();
    assert_eq!(request_files, collection.request_count());
    assert_eq!(folder_files, collection.root.folder_count() + 1);

    let second = TempTarget::new("hostile-second");
    write_collection(&mut read, second.path()).expect("rewrite hostile collection");
    assert_inside_target(second.path());
    assert_eq!(read_tree(second.path()), tree);
}

#[test]
fn legacy_layout_without_ids_reads() {
    let source = TempTarget::new("legacy-source");
    let mut collection = postman_collection_fixture(source.path());
    let target = TempTarget::new("legacy-target");

    write_collection(&mut collection, target.path()).expect("write collection");

    let written = read_collection(target.path()).expect("read written collection");
    assert!(written.root.id.is_some());
    assert_all_ids_present(&written.root);

    let manifest_path = target.path().join("cotton.json");
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest_path).expect("read manifest"))
            .expect("parse manifest");
    assert!(manifest.get("format_version").is_some());
    assert!(manifest.get("id").is_some());

    remove_json_keys(&manifest_path, &["format_version", "id"]);
    strip_item_ids(target.path());

    let read = read_collection(target.path()).expect("read legacy collection");

    assert_eq!(read.format_version, 1);
    assert!(read.root.id.is_none());
    assert_all_ids_none(&read.root);
}

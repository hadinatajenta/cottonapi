use super::{import_environment_str, import_str, is_environment, is_postman};
use cottonapi_core::{Auth, Body, Item, Protocol, RawLanguage};
use std::path::Path;

const SAMPLE: &str = r#"{
  "info": { "name": "Demo", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json" },
  "variable": [{ "key": "host", "value": "https://api.dev" }],
  "item": [
    {
      "name": "Ping",
      "request": {
        "method": "GET",
        "url": { "raw": "https://api.dev/ping?verbose=1", "query": [{ "key": "verbose", "value": "1" }] },
        "header": [{ "key": "accept", "value": "application/json" }],
        "auth": { "type": "bearer", "bearer": [{ "key": "token", "value": "abc" }] }
      },
      "event": [{ "listen": "test", "script": { "exec": ["pm.test('ok', () => {});"] } }]
    },
    {
      "name": "Users",
      "auth": { "type": "basic", "basic": [{ "key": "username", "value": "u" }, { "key": "password", "value": "p" }] },
      "item": [
        {
          "name": "Create",
          "request": {
            "method": "POST",
            "url": "https://api.dev/users",
            "body": { "mode": "raw", "raw": "{\"name\":\"a\"}", "options": { "raw": { "language": "json" } } }
          }
        }
      ]
    }
  ]
}"#;

fn parse() -> super::ImportOutput {
    import_str(SAMPLE, Path::new("demo.postman.json")).expect("import")
}

#[test]
fn detects_collection_and_environment() {
    let value: serde_json::Value = serde_json::from_str(SAMPLE).expect("json");
    assert!(is_postman(&value));
    let environment =
        serde_json::json!({ "name": "dev", "values": [{ "key": "a", "value": "b" }] });
    assert!(is_environment(&environment));
    assert!(!is_postman(&environment));
}

#[test]
fn imports_collection_metadata() {
    let output = parse();
    assert_eq!(output.collection.name, "Demo");
    assert_eq!(output.collection.root.variables[0].name, "host");
    assert_eq!(output.collection.request_count(), 2);
}

#[test]
fn imports_request_details() {
    let output = parse();
    let Item::Request(ping) = &output.collection.root.items[0].clone() else {
        panic!("expected request");
    };
    assert_eq!(ping.method.as_str(), "GET");
    assert_eq!(ping.url, "https://api.dev/ping");
    assert_eq!(ping.query[0].name, "verbose");
    assert_eq!(ping.headers[0].name, "accept");
    assert_eq!(
        ping.auth,
        Auth::Bearer {
            token: "abc".into()
        }
    );
    assert!(ping
        .scripts
        .tests
        .as_deref()
        .unwrap_or_default()
        .contains("pm.test"));
}

#[test]
fn imports_nested_folder_and_json_body() {
    let output = parse();
    let Item::Folder(users) = &output.collection.root.items[1] else {
        panic!("expected folder");
    };
    assert_eq!(users.name, "Users");
    assert_eq!(users.auth.label(), "basic");
    let Item::Request(create) = &users.items[0] else {
        panic!("expected request");
    };
    let Body::Raw { language, .. } = &create.body else {
        panic!("expected raw body");
    };
    assert_eq!(*language, RawLanguage::Json);
    assert_eq!(create.protocol, Protocol::Http);
}

#[test]
fn marks_graphql_requests() {
    let source = r#"{
      "info": { "name": "G" },
      "item": [{
        "name": "Q",
        "request": {
          "method": "POST",
          "url": "https://api.dev/graphql",
          "body": { "mode": "graphql", "graphql": { "query": "query { me { id } }" } }
        }
      }]
    }"#;
    let output = import_str(source, Path::new("g.json")).expect("import");
    let Item::Request(request) = &output.collection.root.items[0] else {
        panic!("expected request");
    };
    assert_eq!(request.protocol, Protocol::Graphql);
}

#[test]
fn rejects_non_collection_json() {
    let error = import_str("{\"name\":\"x\"}", Path::new("x.json")).expect_err("must fail");
    assert!(error.to_string().contains("not a Postman collection"));
}

#[test]
fn imports_postman_environment() {
    let source = r#"{
      "id": "env-1",
      "name": "Production",
      "values": [
        { "key": "base_url", "value": "https://api.example.com", "enabled": true, "type": "default" },
        { "key": "api_key", "value": "s3cr3t", "enabled": true, "type": "secret" },
        { "key": "debug", "value": 1, "enabled": false }
      ]
    }"#;
    let env = import_environment_str(source, Path::new("prod.postman_environment.json"))
        .expect("import env");
    assert_eq!(env.name, "Production");
    assert_eq!(env.variables.len(), 3);
    assert_eq!(env.variables[0].name, "base_url");
    assert_eq!(env.variables[0].value, "https://api.example.com");
    assert!(env.variables[0].enabled);
    assert!(!env.variables[0].secret);
    assert_eq!(env.variables[1].name, "api_key");
    assert!(env.variables[1].secret);
    assert_eq!(env.variables[2].name, "debug");
    assert_eq!(env.variables[2].value, "1");
    assert!(!env.variables[2].enabled);
}

#[test]
fn rejects_invalid_environment_json() {
    let error = import_environment_str("{\"info\":{}}", Path::new("bad.json"))
        .expect_err("must reject collection");
    assert!(error.to_string().contains("not a Postman environment"));
}

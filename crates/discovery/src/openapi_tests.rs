use super::extract;
use std::fs;
use std::path::PathBuf;

fn workspace(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cottonapi-discovery-openapi-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    dir
}

#[test]
fn reads_swagger_two_json() {
    let dir = workspace("swagger2");
    let path = dir.join("swagger.json");
    fs::write(
        &path,
        r#"{
                "swagger": "2.0",
                "host": "api.example.com",
                "basePath": "/v1",
                "schemes": ["https"],
                "paths": {
                    "/users/{id}": {
                        "get": {
                            "summary": "Get user",
                            "parameters": [{"name": "id", "in": "path", "required": true}]
                        },
                        "post": {"operationId": "createUser"}
                    }
                }
            }"#,
    )
    .expect("write");

    let (requests, warnings) = extract(&path, "swagger.json", None);
    assert!(warnings.is_empty());
    assert_eq!(requests.len(), 2);
    let get = requests
        .iter()
        .find(|request| request.method.as_str() == "GET")
        .expect("get");
    assert_eq!(get.url, "https://api.example.com/v1/users/{id}");
    assert_eq!(get.name, "Get user");
    assert_eq!(get.path_params[0].name, "id");
    let post = requests
        .iter()
        .find(|request| request.method.as_str() == "POST")
        .expect("post");
    assert_eq!(post.name, "createUser");
}

#[test]
fn reads_openapi_three_yaml_with_server_variables() {
    let dir = workspace("openapi3");
    let path = dir.join("openapi.yaml");
    fs::write(
            &path,
            "openapi: 3.0.0\nservers:\n  - url: https://{host}/v2\n    variables:\n      host:\n        default: api.example.com\npaths:\n  /orders:\n    get:\n      summary: List orders\n",
        )
        .expect("write");

    let (requests, warnings) = extract(&path, "openapi.yaml", None);
    assert!(warnings.is_empty());
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url, "https://api.example.com/v2/orders");
    assert_eq!(requests[0].name, "List orders");
}

#[test]
fn warns_on_invalid_document() {
    let dir = workspace("invalid");
    let path = dir.join("swagger.json");
    fs::write(&path, "{ not json").expect("write");
    let (requests, warnings) = extract(&path, "swagger.json", None);
    assert!(requests.is_empty());
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("invalid API document"));
}

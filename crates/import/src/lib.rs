mod curl;
mod har;
mod report;

pub use curl::{looks_like_curl, parse_curl, to_curl};
pub use report::{ImportReport, SourceKind};

use cottonapi_core::{Collection, ImportError, ImportOutput, Item, Request};
use std::fs;
use std::path::Path;

pub fn detect(path: &Path) -> SourceKind {
    if path.is_dir() {
        if cottonapi_bru::is_collection(path) {
            return SourceKind::BrunoCollection;
        }
        if has_repo_marker(path) {
            return SourceKind::RepoScan;
        }
        return SourceKind::Unsupported;
    }

    match path.extension().and_then(|ext| ext.to_str()) {
        Some("bru") => SourceKind::BrunoRequest,
        Some("json") | Some("har") => detect_json(path),
        _ => SourceKind::Unsupported,
    }
}

pub fn import_path(path: &Path) -> Result<(Collection, ImportReport), ImportError> {
    let source = detect(path);
    let output = match source {
        SourceKind::BrunoCollection => cottonapi_bru::parse_collection(path)?,
        SourceKind::BrunoRequest => single_request_output(path)?,
        SourceKind::PostmanCollection => cottonapi_postman::import_path(path)?,
        SourceKind::PostmanEnvironment => {
            let env = cottonapi_postman::import_environment_path(path)?;
            let mut collection = Collection::new(env.name.clone());
            collection.root.name = env.name.clone();
            collection.environments = vec![env];
            ImportOutput::new(collection)
        }
        SourceKind::RepoScan => {
            return Err(ImportError::unsupported(
                "this folder is a project, not a collection; run `cottonapi scan` instead",
            ));
        }
        SourceKind::Har => har::import_har_path(path)?,
        SourceKind::Unsupported => {
            return Err(ImportError::unsupported(format!(
                "cannot detect a collection format at {}",
                path.display()
            )));
        }
    };

    Ok((
        output.collection.clone(),
        build_report(path, source, output),
    ))
}

pub fn import_str(
    source_name: &str,
    content: &str,
) -> Result<(Collection, ImportReport), ImportError> {
    let path = Path::new(source_name);
    let output = cottonapi_postman::import_str(content, path)?;
    let kind = SourceKind::PostmanCollection;
    Ok((output.collection.clone(), build_report(path, kind, output)))
}

pub fn import_environment(path: &Path) -> Result<cottonapi_core::Environment, ImportError> {
    cottonapi_postman::import_environment_path(path)
}

pub fn export_har(collection: &Collection) -> Result<String, ImportError> {
    har::export_har(collection)
}

fn single_request_output(path: &Path) -> Result<ImportOutput, ImportError> {
    let request = cottonapi_bru::parse_request_file(path)?;
    let mut collection = Collection::new(display_name(&request));
    collection.root.items.push(Item::Request(Box::new(request)));
    Ok(ImportOutput::new(collection))
}

fn display_name(request: &Request) -> String {
    if request.name.is_empty() {
        path_name(&request.url)
    } else {
        request.name.clone()
    }
}

fn path_name(url: &str) -> String {
    url.split("://")
        .nth(1)
        .unwrap_or(url)
        .split('/')
        .next()
        .unwrap_or("request")
        .to_string()
}

fn build_report(path: &Path, source: SourceKind, output: ImportOutput) -> ImportReport {
    ImportReport {
        path: path.to_path_buf(),
        source,
        name: output.collection.name.clone(),
        requests: output.collection.request_count(),
        folders: output.collection.root.folder_count(),
        environments: output.collection.environments.len(),
        warnings: output.warnings,
    }
}

fn has_repo_marker(dir: &Path) -> bool {
    [
        "go.mod",
        "composer.json",
        "package.json",
        "Cargo.toml",
        "pom.xml",
    ]
    .iter()
    .any(|marker| dir.join(marker).exists())
}

fn detect_json(path: &Path) -> SourceKind {
    let Ok(source) = fs::read_to_string(path) else {
        return SourceKind::Unsupported;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&source) else {
        return SourceKind::Unsupported;
    };

    if cottonapi_postman::is_postman(&value) {
        return SourceKind::PostmanCollection;
    }
    if cottonapi_postman::is_environment(&value) {
        return SourceKind::PostmanEnvironment;
    }
    if is_har(&value) {
        return SourceKind::Har;
    }
    SourceKind::Unsupported
}

fn is_har(value: &serde_json::Value) -> bool {
    value
        .get("log")
        .and_then(|log| log.get("entries"))
        .is_some_and(serde_json::Value::is_array)
}

#[cfg(test)]
mod tests {
    use super::{detect, export_har, har, import_environment, import_path, SourceKind};
    use cottonapi_core::{Body, FormPartKind, Item, RawLanguage};
    use std::fs;
    use std::path::{Path, PathBuf};

    fn workspace(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("cottonapi-import-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn detects_postman_and_har() {
        let dir = workspace("detect");
        let postman = dir.join("collection.json");
        fs::write(&postman, r#"{"info":{"name":"x"},"item":[]}"#).expect("write");
        assert_eq!(detect(&postman), SourceKind::PostmanCollection);
        assert!(detect(&postman).is_supported());

        let har = dir.join("capture.har");
        fs::write(&har, r#"{"log":{"entries":[]}}"#).expect("write");
        assert_eq!(detect(&har), SourceKind::Har);
        assert!(detect(&har).is_supported());

        let env = dir.join("prod.postman_environment.json");
        fs::write(&env, r#"{"name":"prod","values":[]}"#).expect("write");
        assert_eq!(detect(&env), SourceKind::PostmanEnvironment);
        assert!(detect(&env).is_supported());
    }

    #[test]
    fn detects_bruno_directory() {
        let dir = workspace("bruno");
        fs::write(dir.join("bruno.json"), r#"{"name":"Demo","version":"1"}"#).expect("write");
        fs::write(
            dir.join("ping.bru"),
            "meta {\n  name: Ping\n}\n\nget {\n  url: https://x.dev\n}\n",
        )
        .expect("write");
        assert_eq!(detect(&dir), SourceKind::BrunoCollection);
    }

    #[test]
    fn imports_postman_collection_with_report() {
        let dir = workspace("postman");
        let path = dir.join("c.json");
        fs::write(
            &path,
            r#"{"info":{"name":"Demo"},"item":[{"name":"A","request":{"method":"GET","url":"https://x.dev/a"}}]}"#,
        )
        .expect("write");
        let (collection, report) = import_path(&path).expect("import");
        assert_eq!(collection.request_count(), 1);
        assert_eq!(report.requests, 1);
        assert_eq!(report.name, "Demo");
        assert_eq!(report.source, SourceKind::PostmanCollection);
    }

    #[test]
    fn imports_single_bru_request() {
        let dir = workspace("single");
        let path = dir.join("one.bru");
        fs::write(
            &path,
            "meta {\n  name: One\n}\n\nget {\n  url: https://x.dev/one\n}\n",
        )
        .expect("write");
        let (collection, report) = import_path(&path).expect("import");
        assert_eq!(report.source, SourceKind::BrunoRequest);
        assert_eq!(collection.request_count(), 1);
    }

    #[test]
    fn rejects_unknown_files() {
        let dir = workspace("unknown");
        let path = dir.join("notes.txt");
        fs::write(&path, "hello").expect("write");
        assert_eq!(detect(&path), SourceKind::Unsupported);
        assert!(import_path(&path).is_err());
    }

    #[test]
    fn imports_postman_environment_into_collection_and_direct() {
        let dir = workspace("env");
        let path = dir.join("dev.json");
        fs::write(
            &path,
            r#"{"name":"dev","values":[{"key":"token","value":"abc","enabled":true,"type":"secret"}]}"#,
        )
        .expect("write");

        let env = import_environment(&path).expect("env");
        assert_eq!(env.name, "dev");
        assert!(env.variables[0].secret);

        let (collection, report) = import_path(&path).expect("import_path");
        assert_eq!(report.source, SourceKind::PostmanEnvironment);
        assert_eq!(report.environments, 1);
        assert_eq!(collection.environments.len(), 1);
        assert_eq!(collection.environments[0].variables[0].name, "token");
    }

    #[test]
    fn imports_har_groups_multi_host_and_round_trips() {
        let dir = workspace("har-rt");
        let path = dir.join("trace.har");
        let har_json = r#"{
          "log": {
            "version": "1.2",
            "entries": [
              {
                "request": {
                  "method": "POST",
                  "url": "https://api.one.dev/v1/users?role=admin",
                  "headers": [
                    { "name": ":method", "value": "POST" },
                    { "name": ":path", "value": "/v1/users" },
                    { "name": "Content-Length", "value": "13" },
                    { "name": "Authorization", "value": "Bearer xyz" }
                  ],
                  "queryString": [{ "name": "role", "value": "admin" }],
                  "postData": {
                    "mimeType": "application/json; charset=utf-8",
                    "text": "{\"name\":\"ada\"}"
                  }
                }
              },
              {
                "request": {
                  "method": "POST",
                  "url": "https://upload.two.dev/files",
                  "headers": [],
                  "queryString": [],
                  "postData": {
                    "mimeType": "multipart/form-data",
                    "params": [
                      { "name": "title", "value": "doc" },
                      { "name": "file", "fileName": "a.txt", "contentType": "text/plain" }
                    ]
                  }
                }
              }
            ]
          }
        }"#;
        fs::write(&path, har_json).expect("write");

        let (collection, report) = import_path(&path).expect("import har");
        assert_eq!(report.source, SourceKind::Har);
        assert_eq!(report.requests, 2);
        assert_eq!(report.folders, 2);

        let Item::Folder(first_folder) = &collection.root.items[0] else {
            panic!("expected folder");
        };
        assert_eq!(first_folder.name, "api.one.dev");
        let Item::Request(req1) = &first_folder.items[0] else {
            panic!("expected req");
        };
        assert_eq!(req1.headers.len(), 1);
        assert_eq!(req1.headers[0].name, "Authorization");
        assert_eq!(req1.query[0].name, "role");
        assert_eq!(req1.query[0].value, "admin");
        assert!(matches!(
            req1.body,
            Body::Raw {
                language: RawLanguage::Json,
                ..
            }
        ));

        let Item::Folder(second_folder) = &collection.root.items[1] else {
            panic!("expected folder");
        };
        let Item::Request(req2) = &second_folder.items[0] else {
            panic!("expected req2");
        };
        let Body::Multipart { parts } = &req2.body else {
            panic!("expected multipart");
        };
        assert_eq!(parts[0].kind, FormPartKind::Text);
        assert_eq!(parts[1].kind, FormPartKind::File);
        assert_eq!(parts[1].value, "a.txt");

        let exported = export_har(&collection).expect("export har");
        let reimported = har::import_har_str(&exported, Path::new("roundtrip.har"))
            .expect("reimport")
            .collection;
        assert_eq!(reimported.request_count(), 2);
        let parsed: serde_json::Value = serde_json::from_str(&exported).expect("json");
        assert_eq!(parsed["log"]["version"], "1.2");
        assert_eq!(parsed["log"]["creator"]["name"], "CottonAPI");
    }
}

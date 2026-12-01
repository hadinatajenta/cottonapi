use crate::scan::FileKind;
use crate::scan_rules::{
    classify_file, find_base_url, is_openapi_name, is_safe_http_url, parse_env_line,
    should_skip_directory,
};
use std::fs;
use std::path::{Path, PathBuf};

fn workspace(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cottonapi-discovery-scan-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    dir
}

#[test]
fn classifies_known_file_kinds() {
    assert_eq!(
        classify_file(Path::new("docs/swagger.yaml"), "swagger.yaml", false),
        Some(FileKind::OpenApi)
    );
    assert_eq!(
        classify_file(Path::new("test/manual.http"), "manual.http", false),
        Some(FileKind::HttpFile)
    );
    assert_eq!(
        classify_file(Path::new("routes/api.php"), "api.php", false),
        Some(FileKind::Laravel)
    );
    assert_eq!(
        classify_file(Path::new("main.go"), "main.go", false),
        Some(FileKind::Go)
    );
    assert_eq!(
        classify_file(Path::new("app.js"), "app.js", false),
        Some(FileKind::Express)
    );
    assert_eq!(
        classify_file(Path::new("routes/channels.php"), "channels.php", false),
        None
    );
    assert_eq!(
        classify_file(Path::new("main.pb.gw.go"), "main.pb.gw.go", false),
        None
    );
    assert_eq!(
        classify_file(Path::new("thing_test.go"), "thing_test.go", false),
        None
    );
}

#[test]
fn recognizes_openapi_names() {
    assert!(is_openapi_name("swagger.json"));
    assert!(is_openapi_name("openapi.yaml"));
    assert!(is_openapi_name("service-openapi.yaml"));
    assert!(!is_openapi_name("package.json"));
}

#[test]
fn skips_dependency_and_test_directories() {
    assert!(should_skip_directory("node_modules", true));
    assert!(should_skip_directory("vendor", true));
    assert!(should_skip_directory("tests", false));
    assert!(!should_skip_directory("tests", true));
    assert!(!should_skip_directory("test", false));
}

#[test]
fn parses_env_values() {
    assert_eq!(
        parse_env_line("APP_URL=http://localhost:8080/"),
        Some(("APP_URL".to_string(), "http://localhost:8080/".to_string()))
    );
    assert_eq!(
        parse_env_line("export APP_URL=\"https://api.example.com\""),
        Some(("APP_URL".to_string(), "https://api.example.com".to_string()))
    );
    assert_eq!(parse_env_line("# comment"), None);
    assert!(!is_safe_http_url("10.0.0.1"));
    assert!(!is_safe_http_url("http://user:pass@example.com"));
    assert!(is_safe_http_url("https://example.com"));
}

#[test]
fn reads_first_safe_base_url_from_env() {
    let dir = workspace("env");
    fs::write(
        dir.join(".env"),
        "APP_URL=10.0.0.1\nBASE_URL=http://localhost:9000\n",
    )
    .expect("write");
    assert_eq!(
        find_base_url(&dir),
        Some("http://localhost:9000".to_string())
    );
}

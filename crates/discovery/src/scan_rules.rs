use std::fs;
use std::path::Path;

use super::FileKind;

const IGNORED_DIRS: &[&str] = &[
    "node_modules",
    "vendor",
    "dist",
    "build",
    "target",
    "storage",
    "tmp",
    "testdata",
];
const REPO_MARKERS: &[&str] = &["go.mod", "composer.json", "package.json"];
const ENV_FILES: &[&str] = &[".env", ".env.example", ".env.local", ".env.dev"];
const ENV_KEYS: &[&str] = &["APP_URL", "BASE_URL", "API_URL", "SERVER_URL"];

pub fn has_repo_marker(directory: &Path) -> bool {
    REPO_MARKERS
        .iter()
        .any(|marker| directory.join(marker).is_file())
}

pub fn should_skip_directory(name: &str, include_tests: bool) -> bool {
    if name.starts_with('.') || IGNORED_DIRS.contains(&name) {
        return true;
    }
    !include_tests && (name == "tests" || name == "__tests__")
}

pub fn classify_file(path: &Path, name: &str, include_tests: bool) -> Option<FileKind> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    match extension.as_str() {
        "go" => {
            if !include_tests && name.ends_with("_test.go") {
                return None;
            }
            if name.ends_with(".pb.go") || name.ends_with(".pb.gw.go") {
                return None;
            }
            Some(FileKind::Go)
        }
        "php" => {
            let parent = path
                .parent()
                .and_then(Path::file_name)
                .map(|value| value.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if parent != "routes" || name == "channels.php" || name == "console.php" {
                return None;
            }
            Some(FileKind::Laravel)
        }
        "http" | "rest" => Some(FileKind::HttpFile),
        "js" | "cjs" | "mjs" => {
            if !include_tests && (name.contains(".test.") || name.contains(".spec.")) {
                return None;
            }
            Some(FileKind::Express)
        }
        "json" | "yaml" | "yml" => {
            if is_openapi_name(name) {
                Some(FileKind::OpenApi)
            } else {
                None
            }
        }
        _ => None,
    }
}

pub fn is_openapi_name(name: &str) -> bool {
    name.starts_with("swagger")
        || name.starts_with("openapi")
        || name.contains("-openapi.")
        || name.contains("_openapi.")
        || name.contains(".openapi.")
}

pub fn contains_express_marker(path: &Path) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    if bytes.iter().take(2048).any(|byte| *byte == 0) {
        return false;
    }
    let source = String::from_utf8_lossy(&bytes);
    [
        "express()",
        "Router()",
        "from 'express'",
        "from \"express\"",
        "require('express')",
        "require(\"express\")",
    ]
    .iter()
    .any(|marker| source.contains(marker))
}

pub fn find_base_url(repo_root: &Path) -> Option<String> {
    for file in ENV_FILES {
        let Ok(source) = fs::read_to_string(repo_root.join(file)) else {
            continue;
        };
        for key in ENV_KEYS {
            for line in source.lines() {
                let Some((name, value)) = parse_env_line(line) else {
                    continue;
                };
                if name != *key {
                    continue;
                }
                if is_safe_http_url(&value) {
                    return Some(value.trim_end_matches('/').to_string());
                }
            }
        }
    }
    None
}

pub fn parse_env_line(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let trimmed = trimmed.strip_prefix("export ").unwrap_or(trimmed).trim();
    let (name, value) = trimmed.split_once('=')?;
    let name = name.trim();
    if name.is_empty() || name.contains(char::is_whitespace) {
        return None;
    }
    let raw_value = value.trim();
    let decoded = if let Some(inner) = raw_value
        .strip_prefix('"')
        .and_then(|rest| rest.split('"').next())
    {
        inner.to_string()
    } else if let Some(inner) = raw_value
        .strip_prefix('\'')
        .and_then(|rest| rest.split('\'').next())
    {
        inner.to_string()
    } else {
        raw_value
            .split('#')
            .next()
            .unwrap_or(raw_value)
            .trim()
            .to_string()
    };
    Some((name.to_string(), decoded))
}

pub fn is_safe_http_url(value: &str) -> bool {
    let lower = value.trim().to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return false;
    }
    let authority = value
        .split_once("://")
        .map(|(_, rest)| rest.split('/').next().unwrap_or(rest))
        .unwrap_or_default();
    !authority.contains('@')
}

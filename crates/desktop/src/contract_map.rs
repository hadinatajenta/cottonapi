use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::state::{sanitize_filename, CollectionEntry, ContractGraphView};

#[derive(Debug, Clone)]
pub struct ContractPaths {
    pub service: String,
    pub graph_json: PathBuf,
    pub report_dir: PathBuf,
    pub report_md: PathBuf,
}

pub fn paths_for(
    collection_name: &str,
    source_path: Option<&Path>,
    report_dir: Option<&Path>,
) -> ContractPaths {
    let root = project_root(source_path);
    let service = sanitize_filename(collection_name);
    let cotton_dir = root.join(".cotton");
    let report_dir = report_dir
        .map(Path::to_path_buf)
        .unwrap_or_else(|| cotton_dir.join("reports"));
    ContractPaths {
        graph_json: cotton_dir.join("contracts").join(format!("{service}.json")),
        report_md: report_dir.join(format!("{service}.md")),
        service,
        report_dir,
    }
}

pub fn generate(
    entry: &CollectionEntry,
    schema_paths: &[PathBuf],
    mapping_path: Option<&Path>,
    report_dir: Option<&Path>,
    binary_path: Option<&Path>,
) -> Result<ContractGraphView, String> {
    if schema_paths.is_empty() {
        return Err(String::from("Select at least one schema JSON file."));
    }

    let paths = paths_for(
        &entry.collection.name,
        entry.source_path.as_deref(),
        report_dir,
    );
    let collection_json = serde_json::to_string_pretty(&entry.collection)
        .map_err(|err| format!("Could not serialize the collection: {err}"))?;
    let temporary_collection = std::env::temp_dir().join(format!(
        "cottonapi-contract-{}-{}.json",
        paths.service,
        std::process::id()
    ));
    fs::write(&temporary_collection, collection_json).map_err(|err| {
        format!(
            "Could not write {}: {err}",
            temporary_collection.display()
        )
    })?;
    if let Err(err) = fs::create_dir_all(&paths.report_dir) {
        let _ = fs::remove_file(&temporary_collection);
        return Err(format!(
            "Could not create report folder {}: {err}",
            paths.report_dir.display()
        ));
    }
    if let Err(err) = ensure_parent(&paths.graph_json) {
        let _ = fs::remove_file(&temporary_collection);
        return Err(err);
    }

    let binary = binary_path.unwrap_or_else(|| Path::new("cotton"));
    let mut command = Command::new(binary);
    command
        .arg("contract")
        .arg("map")
        .arg("--api")
        .arg(&temporary_collection);
    for schema_path in schema_paths {
        command.arg("--schema").arg(format!(
            "{}={}",
            schema_label(schema_path),
            schema_path.display()
        ));
    }
    if let Some(mapping_path) = mapping_path {
        command.arg("--mapping").arg(mapping_path);
    }
    command
        .arg("--vault")
        .arg(&paths.report_dir)
        .arg("--service")
        .arg(&paths.service)
        .arg("--source")
        .arg(source_label(entry))
        .arg("--out-json")
        .arg(&paths.graph_json)
        .arg("--out-md")
        .arg(format!("{}.md", paths.service));

    let output = command.output();
    let _ = fs::remove_file(&temporary_collection);
    let output = output.map_err(|err| format!("Could not run {}: {err}", binary.display()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = if stderr.trim().is_empty() {
            stdout.trim()
        } else {
            stderr.trim()
        };
        return Err(format!(
            "cotton contract map failed: {}",
            truncate_text(detail, 600)
        ));
    }

    let graph_raw = fs::read_to_string(&paths.graph_json)
        .map_err(|err| format!("The contract graph could not be read: {err}"))?;
    serde_json::from_str(&graph_raw)
        .map_err(|err| format!("The contract graph is not valid JSON: {err}"))
}

fn project_root(source_path: Option<&Path>) -> PathBuf {
    match source_path {
        Some(path) if path.is_dir() => path.to_path_buf(),
        Some(path) => path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(current_dir_or_dot),
        None => current_dir_or_dot(),
    }
}

fn current_dir_or_dot() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn source_label(entry: &CollectionEntry) -> String {
    entry
        .source_path
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| entry.collection.name.clone())
}

fn ensure_parent(path: &Path) -> Result<(), String> {
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    if parent.as_os_str().is_empty() {
        return Ok(());
    }
    fs::create_dir_all(parent)
        .map_err(|err| format!("Could not create {}: {err}", parent.display()))
}

fn clean_profile_label(profile: &str) -> &str {
    let trimmed = profile.trim();
    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some((_, tail)) = rest.split_once(']') {
            return tail.trim();
        }
    }
    trimmed
}

fn schema_label(path: &Path) -> String {
    if let Ok(raw) = fs::read_to_string(path) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(profile) = value.get("profile").and_then(|profile| profile.as_str()) {
                let label = clean_profile_label(profile);
                if !label.is_empty() {
                    let database = value
                        .get("database")
                        .and_then(|database| database.as_str())
                        .unwrap_or("")
                        .trim();
                    if database.is_empty()
                        || label
                            .to_ascii_lowercase()
                            .contains(&database.to_ascii_lowercase())
                    {
                        return label.to_string();
                    }
                    return format!("{label}-{database}");
                }
            }
        }
    }
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("schema")
        .to_string()
}

pub fn truncate_text(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let truncated: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{truncated}...")
    } else {
        truncated
    }
}

#[cfg(test)]
mod tests {
    use super::{schema_label, truncate_text};
    use std::fs;

    fn schema_file(name: &str, content: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(name);
        fs::write(&path, content).expect("write schema");
        path
    }

    #[test]
    fn schema_label_adds_database_when_profile_does_not_include_it() {
        let path = schema_file(
            "cottonapi-schema-label-mssql.json",
            r#"{"profile":"MMS","database":"mms_v2"}"#,
        );
        assert_eq!(schema_label(&path), "MMS-mms_v2");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn schema_label_strips_environment_prefix() {
        let path = schema_file(
            "cottonapi-schema-label-env.json",
            r#"{"profile":"[Dev && Staging] Mocash","database":"db_qrisworo"}"#,
        );
        assert_eq!(schema_label(&path), "Mocash-db_qrisworo");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn schema_label_keeps_profile_when_it_contains_the_database() {
        let path = schema_file(
            "cottonapi-schema-label-mysql.json",
            r#"{"profile":"mysql-mms","database":"mms"}"#,
        );
        assert_eq!(schema_label(&path), "mysql-mms");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn truncate_text_adds_ellipsis_only_when_needed() {
        assert_eq!(truncate_text("short", 10), "short");
        assert_eq!(truncate_text("abcdef", 3), "abc...");
    }
}

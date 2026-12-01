use crate::error::TeamResult;
use crate::layout::{write_collection, WriteReport};
use cottonapi_core::Collection;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvertOptions {
    pub init_git: bool,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        Self { init_git: true }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitInit {
    Initialized,
    Skipped,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvertOutcome {
    pub report: WriteReport,
    pub git: GitInit,
}

pub fn convert_collection(
    collection: &mut Collection,
    target: &Path,
    options: &ConvertOptions,
) -> TeamResult<ConvertOutcome> {
    let report = write_collection(collection, target)?;

    let git = if options.init_git {
        initialize_git(target)
    } else {
        GitInit::Skipped
    };

    Ok(ConvertOutcome { report, git })
}

fn initialize_git(target: &Path) -> GitInit {
    match Command::new("git")
        .args(["init", "-b", "main"])
        .current_dir(target)
        .output()
    {
        Ok(output) if output.status.success() => GitInit::Initialized,
        Ok(output) => GitInit::Failed(failure_message(&output.stderr)),
        Err(error) => GitInit::Failed(error.to_string()),
    }
}

fn failure_message(stderr: &[u8]) -> String {
    let message = String::from_utf8_lossy(stderr).trim().to_string();
    if message.is_empty() {
        String::from("git exited with a non-zero status")
    } else {
        message
    }
}

#[cfg(test)]
mod tests {
    use super::{convert_collection, ConvertOptions, GitInit};
    use crate::error::TeamError;
    use crate::layout::read_collection;
    use crate::new_id;
    use cottonapi_core::{Collection, Item, Method, Request};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    struct TempTarget {
        path: PathBuf,
    }

    impl TempTarget {
        fn new(label: &str) -> Self {
            Self {
                path: std::env::temp_dir().join(format!(
                    "cottonapi-team-convert-{label}-{}",
                    new_id()
                )),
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
        let mut collection = Collection::new("Converted API");
        collection.root.items.push(Item::Request(Box::new(
            Request::new("List", Method::new("GET"), "https://api.example.test/items"),
        )));
        collection.root.items.push(Item::Request(Box::new(
            Request::new(
                "Create",
                Method::new("POST"),
                "https://api.example.test/items",
            ),
        )));
        collection
    }

    #[test]
    fn convert_writes_layout_and_skips_git_when_disabled() {
        let target = TempTarget::new("skip-git");
        let mut collection = sample_collection();
        let options = ConvertOptions { init_git: false };

        let outcome =
            convert_collection(&mut collection, target.path(), &options).expect("convert");

        assert_eq!(outcome.git, GitInit::Skipped);
        assert_eq!(outcome.report.requests, 2);
        assert!(target.path().join("cotton.json").is_file());
        assert!(!target.path().join(".git").exists());

        let read = read_collection(target.path()).expect("read collection");
        assert_eq!(read, collection);
    }

    #[test]
    fn convert_initializes_git_repository() {
        let target = TempTarget::new("init-git");
        let mut collection = sample_collection();

        let outcome = convert_collection(&mut collection, target.path(), &ConvertOptions::default())
            .expect("convert");

        assert_eq!(outcome.git, GitInit::Initialized);
        assert!(target.path().join(".git").is_dir());

        let output = Command::new("git")
            .arg("-C")
            .arg(target.path())
            .args(["rev-parse", "--is-inside-work-tree"])
            .output()
            .expect("run git rev-parse");

        assert!(output.status.success());
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "true");
    }

    #[test]
    fn convert_rejects_non_empty_target_without_git() {
        let target = TempTarget::new("non-empty");
        fs::create_dir_all(target.path()).expect("create target");
        fs::write(target.path().join("foreign.txt"), "keep").expect("write foreign");
        let mut collection = sample_collection();

        let error = convert_collection(&mut collection, target.path(), &ConvertOptions::default())
            .expect_err("non-empty target");

        assert!(matches!(error, TeamError::InvalidPath(_)));
        assert_eq!(
            fs::read_to_string(target.path().join("foreign.txt")).expect("read foreign"),
            "keep"
        );
        assert!(!target.path().join(".git").exists());
    }

    #[test]
    fn convert_keeps_existing_ids_and_assigns_missing() {
        let target = TempTarget::new("ids");
        let mut collection = Collection::new("Identifiers");
        let mut kept = Request::new("Kept", Method::new("GET"), "https://api.example.test/kept");
        kept.id = Some(String::from("kept-id"));
        collection.root.items.push(Item::Request(Box::new(kept)));
        collection.root.items.push(Item::Request(Box::new(
            Request::new(
                "Generated",
                Method::new("GET"),
                "https://api.example.test/generated",
            ),
        )));

        convert_collection(
            &mut collection,
            target.path(),
            &ConvertOptions { init_git: false },
        )
        .expect("convert");

        let ids: Vec<Option<String>> = collection
            .root
            .items
            .iter()
            .map(|item| match item {
                Item::Request(request) => request.id.clone(),
                Item::Folder(_) => None,
            })
            .collect();

        assert_eq!(ids[0].as_deref(), Some("kept-id"));
        assert!(ids[1].as_deref().is_some_and(|id| id.len() == 26));
    }
}

use crate::git::runner::{GitError, GitErrorKind, GitRunner};
use crate::git::status::read_status;
use std::path::{Component, Path};
use std::time::{SystemTime, UNIX_EPOCH};

pub const BACKUP_TAG_PREFIX: &str = "cotton-backup-";
pub const DEFAULT_COMMIT_MESSAGE: &str = "Update from CottonAPI";

const MAX_COMMIT_MESSAGE_CHARS: usize = 200;
const MAX_BACKUP_TAG_ATTEMPTS: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullReport {
    pub backup_tag: Option<String>,
    pub changed_files: usize,
    pub up_to_date: bool,
    pub conflicts: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoReport {
    pub backup_tag: String,
    pub head: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndoConfirmation {
    UserConfirmed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareReport {
    pub committed: bool,
    pub commit: Option<String>,
    pub pushed: bool,
    pub retried: bool,
}

pub fn fetch(runner: &GitRunner) -> Result<(), GitError> {
    runner.run_checked(&["fetch", "--all", "--prune", "--"])?;
    Ok(())
}

pub fn pull_updates(runner: &GitRunner) -> Result<PullReport, GitError> {
    let head = runner.run(&["rev-parse", "HEAD"])?;
    let backup_tag = if head.code == Some(0) {
        Some(create_backup_tag(runner)?)
    } else {
        None
    };

    match runner.run_checked(&["pull", "--rebase", "--autostash"]) {
        Ok(_) => {
            let changed_files = match backup_tag.as_deref() {
                Some(tag) => count_changed_files(runner, tag)?,
                None => 0,
            };
            Ok(PullReport {
                backup_tag,
                changed_files,
                up_to_date: changed_files == 0,
                conflicts: false,
            })
        }
        Err(error) if error.kind == GitErrorKind::Conflict => Ok(PullReport {
            backup_tag,
            changed_files: 0,
            up_to_date: false,
            conflicts: true,
        }),
        Err(error) => Err(error),
    }
}

pub fn auto_pull_if_clean(runner: &GitRunner) -> Result<Option<PullReport>, GitError> {
    let status = read_status(runner)?;
    if !status.is_clean() {
        return Ok(None);
    }
    pull_updates(runner).map(Some)
}

pub fn undo_last_update(
    runner: &GitRunner,
    _confirmation: UndoConfirmation,
) -> Result<UndoReport, GitError> {
    let backup_tag = latest_backup_tag(runner)?.ok_or_else(|| other_error("no backup tag"))?;
    runner.run_checked(&["reset", "--hard", &backup_tag])?;
    let head = runner.run_checked(&["rev-parse", "HEAD"])?;

    Ok(UndoReport { backup_tag, head })
}

pub fn share_changes(
    runner: &GitRunner,
    message: &str,
    paths: &[String],
) -> Result<ShareReport, GitError> {
    let validated_paths = validate_paths(paths)?;

    if !validated_paths.is_empty() {
        let mut add_args: Vec<&str> = Vec::with_capacity(validated_paths.len() + 2);
        add_args.push("add");
        add_args.push("--");
        add_args.extend(validated_paths.iter().map(String::as_str));
        runner.run_checked(&add_args)?;
    }

    let staged_changes = has_staged_changes(runner)?;

    if staged_changes {
        let commit_message = normalize_commit_message(message);
        runner.run_checked(&["commit", "-m", &commit_message])?;
    } else {
        let status = read_status(runner)?;
        if status.ahead == 0 {
            return Ok(ShareReport {
                committed: false,
                commit: None,
                pushed: false,
                retried: false,
            });
        }
    }

    let retried = push_with_retry(runner)?;
    let commit = runner.run_checked(&["rev-parse", "HEAD"])?;

    Ok(ShareReport {
        committed: staged_changes,
        commit: Some(commit),
        pushed: true,
        retried,
    })
}

pub fn latest_backup_tag(runner: &GitRunner) -> Result<Option<String>, GitError> {
    let listing = runner.run_checked(&["tag", "--list", "cotton-backup-*", "--sort=-refname"])?;

    Ok(listing.lines().next().map(String::from))
}

pub fn is_offline_error(error: &GitError) -> bool {
    error.kind == GitErrorKind::Offline
}

pub(crate) fn has_staged_changes(runner: &GitRunner) -> Result<bool, GitError> {
    match runner.run_checked(&["diff", "--cached", "--quiet", "--"]) {
        Ok(_) => Ok(false),
        Err(error) if error.code == Some(1) => Ok(true),
        Err(error) => Err(error),
    }
}

fn push_with_retry(runner: &GitRunner) -> Result<bool, GitError> {
    match runner.run_checked(&["push"]) {
        Ok(_) => Ok(false),
        Err(error) if error.kind == GitErrorKind::Rejected => {
            retry_push_after_rebase(runner)?;
            Ok(true)
        }
        Err(error) => Err(error),
    }
}

fn retry_push_after_rebase(runner: &GitRunner) -> Result<(), GitError> {
    fetch(runner)?;
    runner.run_checked(&["pull", "--rebase", "--autostash"])?;
    runner.run_checked(&["push"])?;
    Ok(())
}

fn create_backup_tag(runner: &GitRunner) -> Result<String, GitError> {
    let epoch_millis = current_epoch_millis();

    for attempt in 1..=MAX_BACKUP_TAG_ATTEMPTS {
        let candidate = backup_tag_name(epoch_millis, attempt);
        if !tag_exists(runner, &candidate)? {
            runner.run_checked(&["tag", &candidate])?;
            return Ok(candidate);
        }
    }

    Err(other_error(format!(
        "cannot allocate backup tag for {epoch_millis}"
    )))
}

fn backup_tag_name(epoch_millis: u128, attempt: usize) -> String {
    if attempt == 1 {
        format!("{BACKUP_TAG_PREFIX}{epoch_millis}")
    } else {
        format!("{BACKUP_TAG_PREFIX}{epoch_millis}-{attempt}")
    }
}

fn tag_exists(runner: &GitRunner, name: &str) -> Result<bool, GitError> {
    let listing = runner.run_checked(&["tag", "--list", name])?;
    Ok(!listing.is_empty())
}

fn count_changed_files(runner: &GitRunner, tag: &str) -> Result<usize, GitError> {
    let range = format!("{tag}..HEAD");
    let listing = runner.run_checked(&["diff", "--name-only", &range])?;
    Ok(listing
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count())
}

pub(crate) fn validate_paths(paths: &[String]) -> Result<Vec<String>, GitError> {
    let mut validated_paths = Vec::with_capacity(paths.len());

    for raw_path in paths {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            return Err(other_error("path must not be empty"));
        }
        if trimmed.starts_with('-') {
            return Err(other_error(format!(
                "path must not start with '-': {trimmed}"
            )));
        }

        let candidate = Path::new(trimmed);
        if candidate.is_absolute() {
            return Err(other_error(format!("path must not be absolute: {trimmed}")));
        }
        if candidate
            .components()
            .any(|component| matches!(component, Component::ParentDir))
        {
            return Err(other_error(format!(
                "path must not contain '..': {trimmed}"
            )));
        }

        validated_paths.push(String::from(trimmed));
    }

    Ok(validated_paths)
}

pub(crate) fn normalize_commit_message(message: &str) -> String {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        return String::from(DEFAULT_COMMIT_MESSAGE);
    }

    trimmed.chars().take(MAX_COMMIT_MESSAGE_CHARS).collect()
}

fn current_epoch_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis())
}

pub(crate) fn other_error(message: impl Into<String>) -> GitError {
    GitError {
        kind: GitErrorKind::Other,
        args: Vec::new(),
        code: None,
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        auto_pull_if_clean, fetch, is_offline_error, latest_backup_tag, pull_updates,
        share_changes, undo_last_update, UndoConfirmation,
    };
    use crate::git::runner::GitRunner;
    use crate::git::status::read_status;
    use crate::new_id;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    struct TempDirectory {
        path: PathBuf,
    }

    impl TempDirectory {
        fn new(label: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("cottonapi-team-sync-{label}-{}", new_id()));
            fs::create_dir_all(&path).unwrap();
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn git(directory: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(directory)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "never")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    struct Repository {
        directory: TempDirectory,
        runner: GitRunner,
    }

    impl Repository {
        fn new(label: &str) -> Self {
            let directory = TempDirectory::new(label);
            let runner = GitRunner::new(directory.path());
            Self { directory, runner }
        }

        fn init(&self) {
            self.runner.run_checked(&["init", "-b", "main"]).unwrap();
            self.configure_user();
        }

        fn configure_user(&self) {
            self.runner
                .run_checked(&["config", "user.name", "Sync Dev"])
                .unwrap();
            self.runner
                .run_checked(&["config", "user.email", "sync@example.test"])
                .unwrap();
        }

        fn path(&self) -> &Path {
            self.directory.path()
        }

        fn runner(&self) -> &GitRunner {
            &self.runner
        }

        fn write(&self, relative: &str, content: &str) {
            let target = self.path().join(relative);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(target, content).unwrap();
        }

        fn read(&self, relative: &str) -> String {
            fs::read_to_string(self.path().join(relative)).unwrap()
        }

        fn commit_all(&self, message: &str) -> String {
            self.runner.run_checked(&["add", "-A"]).unwrap();
            self.runner.run_checked(&["commit", "-m", message]).unwrap();
            self.runner.run_checked(&["rev-parse", "HEAD"]).unwrap()
        }
    }

    struct SyncFixture {
        remote: TempDirectory,
        first: Repository,
        second: Repository,
    }

    impl SyncFixture {
        fn new(label: &str) -> Self {
            let remote = TempDirectory::new(&format!("{label}-remote"));
            git(remote.path(), &["init", "--bare", "-b", "main"]);
            let remote_url = remote.path().to_string_lossy().into_owned();

            let first = Repository::new(&format!("{label}-first"));
            first.init();
            first.write("seed.req.json", "{}\n");
            first.commit_all("seed");
            first
                .runner()
                .run_checked(&["remote", "add", "origin", &remote_url])
                .unwrap();
            first
                .runner()
                .run_checked(&["push", "-u", "origin", "main"])
                .unwrap();

            let second = Repository::new(&format!("{label}-second"));
            let second_path = second.path().to_string_lossy().into_owned();
            git(first.path(), &["clone", &remote_url, &second_path]);
            second.configure_user();

            Self {
                remote,
                first,
                second,
            }
        }

        fn remote_path(&self) -> &Path {
            self.remote.path()
        }

        fn first(&self) -> &Repository {
            &self.first
        }

        fn second(&self) -> &Repository {
            &self.second
        }
    }

    fn commit_and_push(repository: &Repository, relative: &str, content: &str, message: &str) {
        repository.write(relative, content);
        repository.commit_all(message);
        repository
            .runner()
            .run_checked(&["push", "origin", "main"])
            .unwrap();
    }

    fn backup_tags(runner: &GitRunner) -> Vec<String> {
        runner
            .run_checked(&["tag", "--list", "cotton-backup-*"])
            .unwrap()
            .lines()
            .map(String::from)
            .collect()
    }

    #[test]
    fn fetch_then_pull_fast_forward() {
        let fixture = SyncFixture::new("fetch-pull");
        commit_and_push(fixture.first(), "shared.req.json", "{}\n", "add shared");

        fetch(fixture.second().runner()).unwrap();
        let report = pull_updates(fixture.second().runner()).unwrap();

        assert!(fixture.second().path().join("shared.req.json").exists());
        assert!(report.changed_files >= 1);
        assert!(report.backup_tag.is_some());
        assert!(!report.up_to_date);
        assert!(!report.conflicts);
    }

    #[test]
    fn pull_when_up_to_date_reports_no_changes() {
        let fixture = SyncFixture::new("up-to-date");

        let report = pull_updates(fixture.second().runner()).unwrap();

        assert!(report.up_to_date);
        assert_eq!(report.changed_files, 0);
        assert!(report.backup_tag.is_some());
        assert!(!report.conflicts);
    }

    #[test]
    fn push_rejected_then_rebases_and_pushes() {
        let fixture = SyncFixture::new("rejected");
        commit_and_push(fixture.first(), "first.req.json", "{}\n", "first change");

        fixture.second().write("second.req.json", "{}\n");
        let report = share_changes(
            fixture.second().runner(),
            "second change",
            &[String::from("second.req.json")],
        )
        .unwrap();

        assert!(report.committed);
        assert!(report.pushed);
        assert!(report.retried);
        assert!(report.commit.is_some());

        let remote_files = git(fixture.remote_path(), &["ls-tree", "--name-only", "main"]);
        assert!(remote_files.contains("first.req.json"));
        assert!(remote_files.contains("second.req.json"));
    }

    #[test]
    fn offline_push_keeps_local_commit() {
        let fixture = SyncFixture::new("offline");
        fixture
            .second()
            .runner()
            .run_checked(&[
                "remote",
                "set-url",
                "origin",
                "https://127.0.0.1:1/repo.git",
            ])
            .unwrap();

        fixture.second().write("offline.req.json", "{}\n");
        let error = share_changes(
            fixture.second().runner(),
            "offline change",
            &[String::from("offline.req.json")],
        )
        .unwrap_err();

        assert!(is_offline_error(&error), "unexpected error: {error:?}");

        let status = read_status(fixture.second().runner()).unwrap();
        assert!(status.ahead >= 1);
        assert!(fixture.second().path().join("offline.req.json").exists());
    }

    #[test]
    fn undo_restores_previous_head() {
        let fixture = SyncFixture::new("undo");
        let previous_head = fixture
            .second()
            .runner()
            .run_checked(&["rev-parse", "HEAD"])
            .unwrap();

        commit_and_push(fixture.first(), "update.req.json", "{}\n", "update");
        let report = pull_updates(fixture.second().runner()).unwrap();
        let backup_tag = report.backup_tag.clone().unwrap();
        assert!(fixture.second().path().join("update.req.json").exists());

        let undo =
            undo_last_update(fixture.second().runner(), UndoConfirmation::UserConfirmed).unwrap();

        assert_eq!(undo.backup_tag, backup_tag);
        assert_eq!(undo.head, previous_head);
        assert!(!fixture.second().path().join("update.req.json").exists());
    }

    #[test]
    fn auto_pull_skips_dirty_worktree() {
        let fixture = SyncFixture::new("dirty");
        commit_and_push(
            fixture.first(),
            "remote-update.req.json",
            "{}\n",
            "remote update",
        );

        fixture.second().write("draft.req.json", "draft\n");
        let tags_before = backup_tags(fixture.second().runner());

        let report = auto_pull_if_clean(fixture.second().runner()).unwrap();

        assert!(report.is_none());
        assert_eq!(fixture.second().read("draft.req.json"), "draft\n");
        assert!(!fixture
            .second()
            .path()
            .join("remote-update.req.json")
            .exists());
        assert_eq!(backup_tags(fixture.second().runner()), tags_before);
    }

    #[test]
    fn auto_pull_runs_when_clean() {
        let fixture = SyncFixture::new("clean-auto-pull");
        commit_and_push(fixture.first(), "auto.req.json", "{}\n", "auto update");

        let report = auto_pull_if_clean(fixture.second().runner()).unwrap();

        let pull_report = report.expect("expected pull report");
        assert!(!pull_report.up_to_date);
        assert!(pull_report.changed_files >= 1);
        assert!(fixture.second().path().join("auto.req.json").exists());
    }

    #[test]
    fn share_commit_message_is_not_shell_interpreted() {
        let fixture = SyncFixture::new("message");
        fixture.second().write("message.req.json", "{}\n");

        let report = share_changes(
            fixture.second().runner(),
            "msg; touch pwned",
            &[String::from("message.req.json")],
        )
        .unwrap();

        assert!(report.committed);
        assert!(!fixture.second().path().join("pwned").exists());

        let subject = fixture
            .second()
            .runner()
            .run_checked(&["log", "-1", "--format=%s"])
            .unwrap();
        assert_eq!(subject, "msg; touch pwned");
    }

    #[test]
    fn share_stages_only_requested_paths() {
        let fixture = SyncFixture::new("partial-stage");
        fixture.second().write("included.req.json", "{}\n");
        fixture.second().write("excluded.req.json", "{}\n");

        let report = share_changes(
            fixture.second().runner(),
            "include one",
            &[String::from("included.req.json")],
        )
        .unwrap();

        assert!(report.committed);

        let status = read_status(fixture.second().runner()).unwrap();
        assert!(status
            .files
            .iter()
            .any(|file| file.path == "excluded.req.json"));

        let committed_files = fixture
            .second()
            .runner()
            .run_checked(&["show", "--name-only", "--format=", "HEAD"])
            .unwrap();
        assert!(committed_files.contains("included.req.json"));
        assert!(!committed_files.contains("excluded.req.json"));
    }

    #[test]
    fn share_with_no_staged_changes_reports_nothing() {
        let fixture = SyncFixture::new("nothing-to-share");

        let report = share_changes(
            fixture.second().runner(),
            "no changes",
            &[String::from("seed.req.json")],
        )
        .unwrap();

        assert!(!report.committed);
        assert!(report.commit.is_none());
        assert!(!report.pushed);
        assert!(!report.retried);
    }

    #[test]
    fn latest_backup_tag_returns_newest() {
        let fixture = SyncFixture::new("latest-tag");
        let runner = fixture.second().runner();
        runner.run_checked(&["tag", "cotton-backup-1000"]).unwrap();
        runner.run_checked(&["tag", "cotton-backup-2000"]).unwrap();

        let latest = latest_backup_tag(runner).unwrap();

        assert_eq!(latest.as_deref(), Some("cotton-backup-2000"));
    }

    #[test]
    fn empty_paths_push_pending_commits() {
        let fixture = SyncFixture::new("pending-push");
        fixture.second().write("pending.req.json", "{}\n");
        let head = fixture.second().commit_all("local pending");

        let report = share_changes(fixture.second().runner(), "ignored", &[]).unwrap();

        assert!(!report.committed);
        assert_eq!(report.commit.as_deref(), Some(head.as_str()));
        assert!(report.pushed);
        assert!(!report.retried);

        let remote_files = git(fixture.remote_path(), &["ls-tree", "--name-only", "main"]);
        assert!(remote_files.contains("pending.req.json"));
    }

    #[test]
    fn offline_commit_pushes_after_remote_recovers() {
        let fixture = SyncFixture::new("offline-queue");
        let remote_url = fixture.remote_path().to_string_lossy().into_owned();
        fixture
            .second()
            .runner()
            .run_checked(&[
                "remote",
                "set-url",
                "origin",
                "https://127.0.0.1:1/repo.git",
            ])
            .unwrap();

        fixture.second().write("queued.req.json", "{}\n");
        let error = share_changes(
            fixture.second().runner(),
            "queued change",
            &[String::from("queued.req.json")],
        )
        .unwrap_err();
        assert!(is_offline_error(&error), "unexpected error: {error:?}");

        fixture
            .second()
            .runner()
            .run_checked(&["remote", "set-url", "origin", &remote_url])
            .unwrap();

        let report = share_changes(fixture.second().runner(), "queued change", &[]).unwrap();

        assert!(!report.committed);
        assert!(report.pushed);
        assert!(report.commit.is_some());

        let remote_files = git(fixture.remote_path(), &["ls-tree", "--name-only", "main"]);
        assert!(remote_files.contains("queued.req.json"));
    }

    #[test]
    fn share_with_no_changes_and_no_ahead_is_noop() {
        let fixture = SyncFixture::new("noop");

        let report = share_changes(fixture.second().runner(), "nothing", &[]).unwrap();

        assert!(!report.committed);
        assert!(report.commit.is_none());
        assert!(!report.pushed);
        assert!(!report.retried);
    }

    #[test]
    fn share_rejects_unsafe_paths() {
        let fixture = SyncFixture::new("unsafe-paths");
        let runner = fixture.second().runner();

        assert!(share_changes(runner, "unsafe", &[String::from("   ")]).is_err());
        assert!(share_changes(runner, "unsafe", &[String::from("/etc/passwd")]).is_err());
        assert!(share_changes(runner, "unsafe", &[String::from("../escape.req.json")]).is_err());
        assert!(share_changes(runner, "unsafe", &[String::from("--force")]).is_err());
    }
}

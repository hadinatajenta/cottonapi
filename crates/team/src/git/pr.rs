use crate::git::runner::{GitError, GitRunner};
use crate::git::sync::{has_staged_changes, normalize_commit_message, other_error, validate_paths};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_COMPONENT_LENGTH: usize = 40;
const UNKNOWN_COMPONENT: &str = "unknown";
const MAX_BRANCH_ATTEMPTS: usize = 100;
const SECONDS_PER_DAY: u64 = 86_400;
const GITHUB_HTTPS_PREFIX: &str = "https://github.com/";
const GITHUB_SSH_PREFIX: &str = "ssh://git@github.com/";
const GITHUB_SCP_PREFIX: &str = "git@github.com:";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposalReport {
    pub branch: String,
    pub committed: bool,
    pub pushed: bool,
    pub commit: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PullRequestOutcome {
    Created(String),
    CompareUrl(String),
    Unavailable(String),
}

pub fn utc_date_now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let days = (seconds / SECONDS_PER_DAY).min(i64::MAX as u64) as i64;
    let (year, month, day) = civil_from_days(days);

    format!("{year:04}-{month:02}-{day:02}")
}

pub fn branch_name(role: &str, user: &str, date: &str) -> String {
    format!(
        "{}/{}/{}",
        sanitize_component(role),
        sanitize_component(user),
        sanitize_component(date)
    )
}

pub fn is_valid_branch_date(date: &str) -> bool {
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    if !bytes
        .iter()
        .enumerate()
        .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
    {
        return false;
    }

    let month = (bytes[5] - b'0') * 10 + (bytes[6] - b'0');
    let day = (bytes[8] - b'0') * 10 + (bytes[9] - b'0');

    (1..=12).contains(&month) && (1..=31).contains(&day)
}

pub fn propose_changes(
    runner: &GitRunner,
    message: &str,
    paths: &[String],
    role: &str,
    user: &str,
    date: &str,
) -> Result<ProposalReport, GitError> {
    if !is_valid_branch_date(date) {
        return Err(other_error(format!("invalid branch date: {date}")));
    }

    let validated_paths = validate_paths(paths)?;
    let original_branch = runner
        .run_checked(&["symbolic-ref", "--short", "HEAD"])
        .ok()
        .filter(|branch| !branch.is_empty());
    let branch = unique_branch_name(runner, &branch_name(role, user, date))?;

    runner.run_checked(&["switch", "-c", &branch])?;

    let mut committed = false;
    match finish_proposal(
        runner,
        message,
        &validated_paths,
        &branch,
        original_branch.as_deref(),
        &mut committed,
    ) {
        Ok(report) => Ok(report),
        Err(error) => {
            let _ = restore_branch(runner, original_branch.as_deref());
            if !committed {
                let _ = runner.run(&["branch", "-D", &branch]);
            }
            Err(error)
        }
    }
}

fn finish_proposal(
    runner: &GitRunner,
    message: &str,
    validated_paths: &[String],
    branch: &str,
    original_branch: Option<&str>,
    committed: &mut bool,
) -> Result<ProposalReport, GitError> {
    if !validated_paths.is_empty() {
        let mut add_args: Vec<&str> = Vec::with_capacity(validated_paths.len() + 2);
        add_args.push("add");
        add_args.push("--");
        add_args.extend(validated_paths.iter().map(String::as_str));
        runner.run_checked(&add_args)?;
    }

    if !has_staged_changes(runner)? {
        restore_branch(runner, original_branch)?;
        return Ok(ProposalReport {
            branch: branch.to_string(),
            committed: false,
            pushed: false,
            commit: None,
        });
    }

    let commit_message = normalize_commit_message(message);
    runner.run_checked(&["commit", "-m", &commit_message])?;
    *committed = true;
    runner.run_checked(&["push", "-u", "origin", branch])?;
    let commit = runner.run_checked(&["rev-parse", "HEAD"])?;
    restore_branch(runner, original_branch)?;

    Ok(ProposalReport {
        branch: branch.to_string(),
        committed: true,
        pushed: true,
        commit: Some(commit),
    })
}

pub fn create_pull_request(
    runner: &GitRunner,
    branch: &str,
    base: &str,
    title: &str,
    body: &str,
) -> Result<PullRequestOutcome, GitError> {
    let output = Command::new("gh")
        .args([
            "pr", "create", "--head", branch, "--base", base, "--title", title, "--body", body,
        ])
        .current_dir(runner.repository())
        .env("GH_PROMPT_DISABLED", "1")
        .output();

    if let Ok(output) = &output {
        if output.status.success() {
            return Ok(PullRequestOutcome::Created(
                String::from_utf8_lossy(&output.stdout).trim().to_string(),
            ));
        }
    }

    let remote = runner.run_checked(&["remote", "get-url", "origin"])?;
    let Some(url) = compare_url(&remote, base, branch) else {
        return Ok(PullRequestOutcome::Unavailable(format!(
            "origin remote is not a supported GitHub URL: {remote}"
        )));
    };

    Ok(PullRequestOutcome::CompareUrl(url))
}

pub fn compare_url(remote: &str, base: &str, branch: &str) -> Option<String> {
    let repository = github_repository_path(remote)?;
    Some(format!(
        "https://github.com/{repository}/compare/{}...{}?expand=1",
        encode_component(base),
        encode_component(branch)
    ))
}

fn sanitize_component(value: &str) -> String {
    let mut sanitized = String::with_capacity(value.len());

    for character in value.chars() {
        if character.is_ascii_alphanumeric() {
            sanitized.push(character.to_ascii_lowercase());
        } else if !sanitized.ends_with('-') {
            sanitized.push('-');
        }
    }

    let trimmed = sanitized.trim_matches('-');
    let truncated = if trimmed.len() > MAX_COMPONENT_LENGTH {
        trimmed[..MAX_COMPONENT_LENGTH].trim_end_matches('-')
    } else {
        trimmed
    };

    if truncated.is_empty() {
        String::from(UNKNOWN_COMPONENT)
    } else {
        String::from(truncated)
    }
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let shifted = days_since_epoch + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let year = if month <= 2 { year + 1 } else { year };

    (year, month as u32, day as u32)
}

fn unique_branch_name(runner: &GitRunner, base: &str) -> Result<String, GitError> {
    if !branch_exists(runner, base)? {
        return Ok(base.to_string());
    }

    for attempt in 2..=MAX_BRANCH_ATTEMPTS {
        let candidate = format!("{base}-{attempt}");
        if !branch_exists(runner, &candidate)? {
            return Ok(candidate);
        }
    }

    Err(other_error(format!(
        "cannot allocate proposal branch for {base}"
    )))
}

fn branch_exists(runner: &GitRunner, name: &str) -> Result<bool, GitError> {
    let listing = runner.run_checked(&["branch", "--list", name])?;
    Ok(!listing.trim().is_empty())
}

fn restore_branch(runner: &GitRunner, original_branch: Option<&str>) -> Result<(), GitError> {
    match original_branch {
        Some(branch) => {
            runner.run_checked(&["switch", branch])?;
            Ok(())
        }
        None => Ok(()),
    }
}

fn github_repository_path(remote: &str) -> Option<String> {
    let trimmed = remote.trim();
    let path = trimmed
        .strip_prefix(GITHUB_HTTPS_PREFIX)
        .or_else(|| trimmed.strip_prefix(GITHUB_SSH_PREFIX))
        .or_else(|| trimmed.strip_prefix(GITHUB_SCP_PREFIX))?;
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let mut segments = path.split('/');
    let owner = segments.next()?;
    let repository = segments.next()?;

    if !is_valid_repository_component(owner) || !is_valid_repository_component(repository) {
        return None;
    }
    if segments.next().is_some() {
        return None;
    }

    Some(format!("{owner}/{repository}"))
}

fn is_valid_repository_component(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
        })
}

fn encode_component(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());

    for byte in value.bytes() {
        let character = byte as char;
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '/' | '.') {
            encoded.push(character);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }

    encoded
}

#[cfg(test)]
mod tests {
    use super::{
        branch_name, compare_url, is_valid_branch_date, propose_changes, utc_date_now,
        MAX_COMPONENT_LENGTH,
    };
    use crate::git::runner::GitRunner;
    use crate::new_id;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    const DEFAULT_MESSAGE: &str = "Update from CottonAPI";

    struct TempDirectory {
        path: PathBuf,
    }

    impl TempDirectory {
        fn new(label: &str) -> Self {
            let path = std::env::temp_dir().join(format!("cottonapi-team-pr-{label}-{}", new_id()));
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
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    struct ProposalFixture {
        remote: TempDirectory,
        workspace: TempDirectory,
        runner: GitRunner,
    }

    impl ProposalFixture {
        fn new(label: &str) -> Self {
            let remote = TempDirectory::new(&format!("{label}-remote"));
            git(remote.path(), &["init", "--bare", "-b", "main"]);
            let remote_url = remote.path().to_string_lossy().into_owned();

            let workspace = TempDirectory::new(&format!("{label}-workspace"));
            git(
                remote.path(),
                &["clone", &remote_url, &workspace.path().to_string_lossy()],
            );

            let runner = GitRunner::new(workspace.path());
            runner
                .run_checked(&["config", "user.name", "Proposal Dev"])
                .unwrap();
            runner
                .run_checked(&["config", "user.email", "proposal@example.test"])
                .unwrap();
            fs::write(workspace.path().join("seed.req.json"), "{}\n").unwrap();
            runner.run_checked(&["add", "-A"]).unwrap();
            runner.run_checked(&["commit", "-m", "seed"]).unwrap();
            runner
                .run_checked(&["push", "-u", "origin", "main"])
                .unwrap();

            Self {
                remote,
                workspace,
                runner,
            }
        }

        fn path(&self) -> &Path {
            self.workspace.path()
        }

        fn remote_path(&self) -> &Path {
            self.remote.path()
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

        fn current_branch(&self) -> String {
            self.runner
                .run_checked(&["symbolic-ref", "--short", "HEAD"])
                .unwrap()
        }

        fn local_branch_exists(&self, branch: &str) -> bool {
            !self
                .runner
                .run_checked(&["branch", "--list", branch])
                .unwrap()
                .trim()
                .is_empty()
        }

        fn remote_branch_exists(&self, branch: &str) -> bool {
            !self
                .runner
                .run_checked(&["ls-remote", "--heads", "origin", branch])
                .unwrap()
                .trim()
                .is_empty()
        }
    }

    #[test]
    fn branch_name_sanitizes_components() {
        assert_eq!(
            branch_name("QA Lead", "Sari/Dev", "2026-12-01"),
            "qa-lead/sari-dev/2026-12-01"
        );
        assert_eq!(branch_name("", "  ", "///"), "unknown/unknown/unknown");
    }

    #[test]
    fn branch_name_bounds_component_length() {
        let long_role = "a".repeat(100);
        let name = branch_name(&long_role, "user", "2026-12-01");
        let components: Vec<&str> = name.split('/').collect();

        assert_eq!(components.len(), 3);
        assert_eq!(components[0].len(), 40);
        assert!(components
            .iter()
            .all(|component| component.len() <= MAX_COMPONENT_LENGTH));
    }

    #[test]
    fn validates_branch_date() {
        assert!(is_valid_branch_date("2026-12-01"));
        assert!(!is_valid_branch_date("2026-13-01"));
        assert!(!is_valid_branch_date("2026-12-32"));
        assert!(!is_valid_branch_date("01-12-2026"));
        assert!(!is_valid_branch_date("x"));
    }

    #[test]
    fn utc_date_now_has_iso_shape() {
        let date = utc_date_now();

        assert_eq!(date.len(), 10);
        assert_eq!(
            date.chars().filter(|character| *character == '-').count(),
            2
        );
        assert!(date
            .chars()
            .all(|character| character.is_ascii_digit() || character == '-'));
        assert!(is_valid_branch_date(&date));
    }

    #[test]
    fn propose_creates_remote_branch_and_restores_original() {
        let fixture = ProposalFixture::new("create");
        fixture.write("seed.req.json", "{\"changed\":true}\n");

        let report = propose_changes(
            fixture.runner(),
            "QA proposal",
            &[String::from("seed.req.json")],
            "qa",
            "sari",
            "2026-12-01",
        )
        .unwrap();

        assert_eq!(report.branch, "qa/sari/2026-12-01");
        assert!(report.committed);
        assert!(report.pushed);
        assert!(report.commit.is_some());
        assert!(fixture.local_branch_exists(&report.branch));
        assert!(fixture.remote_branch_exists(&report.branch));
        assert_eq!(fixture.current_branch(), "main");

        let remote_ref = git(
            fixture.remote_path(),
            &[
                "rev-parse",
                "--verify",
                &format!("refs/heads/{}", report.branch),
            ],
        );
        assert!(!remote_ref.trim().is_empty());

        let subject = fixture
            .runner()
            .run_checked(&["log", "-1", "--format=%s", &report.branch])
            .unwrap();
        assert_eq!(subject, "QA proposal");
    }

    #[test]
    fn propose_without_changes_restores_branch() {
        let fixture = ProposalFixture::new("unchanged");

        let report = propose_changes(
            fixture.runner(),
            "no changes",
            &[String::from("seed.req.json")],
            "qa",
            "sari",
            "2026-12-01",
        )
        .unwrap();

        assert_eq!(report.branch, "qa/sari/2026-12-01");
        assert!(!report.committed);
        assert!(!report.pushed);
        assert!(report.commit.is_none());
        assert_eq!(fixture.current_branch(), "main");
        assert!(!fixture.remote_branch_exists(&report.branch));
    }

    #[test]
    fn propose_rejects_unsafe_paths() {
        let fixture = ProposalFixture::new("unsafe-paths");

        let error = propose_changes(
            fixture.runner(),
            "unsafe",
            &[String::from("../escape.req.json")],
            "qa",
            "sari",
            "2026-12-01",
        )
        .unwrap_err();

        assert_eq!(error.kind, crate::git::runner::GitErrorKind::Other);
        assert_eq!(fixture.current_branch(), "main");

        assert!(propose_changes(
            fixture.runner(),
            "unsafe",
            &[String::from("/etc/passwd")],
            "qa",
            "sari",
            "2026-12-01",
        )
        .is_err());
        assert!(propose_changes(
            fixture.runner(),
            "unsafe",
            &[String::from("--force")],
            "qa",
            "sari",
            "2026-12-01",
        )
        .is_err());
    }

    #[test]
    fn compare_url_from_https_and_ssh_remotes() {
        let expected = "https://github.com/owner/repo/compare/main...qa/sari/2026-12-01?expand=1";

        assert_eq!(
            compare_url(
                "https://github.com/owner/repo.git",
                "main",
                "qa/sari/2026-12-01"
            )
            .as_deref(),
            Some(expected)
        );
        assert_eq!(
            compare_url(
                "git@github.com:owner/repo.git",
                "main",
                "qa/sari/2026-12-01"
            )
            .as_deref(),
            Some(expected)
        );
        assert_eq!(
            compare_url(
                "ssh://git@github.com/owner/repo.git",
                "main",
                "qa/sari/2026-12-01"
            )
            .as_deref(),
            Some(expected)
        );
    }

    #[test]
    fn compare_url_rejects_non_github() {
        assert_eq!(
            compare_url("https://gitlab.com/owner/repo.git", "main", "qa/sari"),
            None
        );
        assert_eq!(
            compare_url("git@gitlab.com:owner/repo.git", "main", "qa/sari"),
            None
        );
        assert_eq!(
            compare_url("https://example.test/owner", "main", "qa/sari"),
            None
        );
    }

    #[test]
    fn propose_uses_unique_branch_names() {
        let fixture = ProposalFixture::new("unique-branch");
        let date = "2026-12-01";

        fixture.write("seed.req.json", "{\"first\":true}\n");
        let first = propose_changes(
            fixture.runner(),
            "first",
            &[String::from("seed.req.json")],
            "qa",
            "sari",
            date,
        )
        .unwrap();
        assert_eq!(first.branch, "qa/sari/2026-12-01");

        fixture.write("seed.req.json", "{\"second\":true}\n");
        let second = propose_changes(
            fixture.runner(),
            "second",
            &[String::from("seed.req.json")],
            "qa",
            "sari",
            date,
        )
        .unwrap();

        assert_eq!(second.branch, "qa/sari/2026-12-01-2");
        assert!(second.committed);
        assert!(second.pushed);
        assert_eq!(fixture.current_branch(), "main");
    }

    #[test]
    fn propose_uses_default_message() {
        let fixture = ProposalFixture::new("default-message");
        fixture.write("seed.req.json", "{\"default\":true}\n");

        let report = propose_changes(
            fixture.runner(),
            "",
            &[String::from("seed.req.json")],
            "qa",
            "sari",
            "2026-12-01",
        )
        .unwrap();

        assert!(report.committed);

        let subject = fixture
            .runner()
            .run_checked(&["log", "-1", "--format=%s", &report.branch])
            .unwrap();
        assert_eq!(subject, DEFAULT_MESSAGE);
    }

    #[test]
    fn propose_restores_original_branch_when_push_fails() {
        let fixture = ProposalFixture::new("push-fails");
        fixture
            .runner()
            .run_checked(&[
                "remote",
                "set-url",
                "origin",
                "https://127.0.0.1:1/missing.git",
            ])
            .unwrap();
        fixture.write("seed.req.json", "{\"offline\":true}\n");

        let error = propose_changes(
            fixture.runner(),
            "failed push",
            &[String::from("seed.req.json")],
            "qa",
            "sari",
            "2026-12-01",
        )
        .unwrap_err();

        assert_eq!(error.kind, crate::git::runner::GitErrorKind::Offline);
        assert_eq!(fixture.current_branch(), "main");
        assert!(fixture.local_branch_exists("qa/sari/2026-12-01"));
    }
}

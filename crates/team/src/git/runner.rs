use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitErrorKind {
    NotInstalled,
    NotRepository,
    Auth,
    Conflict,
    Rejected,
    Offline,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitError {
    pub kind: GitErrorKind,
    pub args: Vec<String>,
    pub code: Option<i32>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitOutput {
    pub stdout: String,
    pub stderr: String,
    pub code: Option<i32>,
}

pub struct GitRunner {
    repository: PathBuf,
}

impl GitRunner {
    pub fn new(repository: impl Into<PathBuf>) -> Self {
        Self {
            repository: repository.into(),
        }
    }

    pub fn repository(&self) -> &Path {
        &self.repository
    }

    pub fn run(&self, args: &[&str]) -> Result<GitOutput, GitError> {
        self.run_with_env(args, &[])
    }

    pub fn run_with_env(
        &self,
        args: &[&str],
        extra_env: &[(&str, &str)],
    ) -> Result<GitOutput, GitError> {
        let mut command = Command::new("git");
        command
            .args(args)
            .current_dir(&self.repository)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env_remove("GIT_ASKPASS")
            .env("GCM_INTERACTIVE", "never")
            .env("LC_ALL", "C");
        for &(key, value) in extra_env {
            command.env(key, value);
        }
        let output = command
            .output()
            .map_err(|error| self.spawn_error(args, error))?;

        Ok(GitOutput {
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            code: output.status.code(),
        })
    }

    pub fn run_checked(&self, args: &[&str]) -> Result<String, GitError> {
        self.run_checked_with_env(args, &[])
    }

    pub fn run_checked_with_env(
        &self,
        args: &[&str],
        extra_env: &[(&str, &str)],
    ) -> Result<String, GitError> {
        let output = self.run_with_env(args, extra_env)?;
        if output.code == Some(0) {
            return Ok(output.stdout.trim_end().to_string());
        }

        Err(failure(args, output))
    }

    pub fn version(&self) -> Result<String, GitError> {
        self.run_checked(&["--version"])
    }

    pub fn is_repository(&self) -> bool {
        self.run_checked(&["rev-parse", "--is-inside-work-tree"])
            .is_ok_and(|stdout| stdout == "true")
    }

    fn spawn_error(&self, args: &[&str], error: io::Error) -> GitError {
        let kind = if error.kind() == io::ErrorKind::NotFound && self.repository.is_dir() {
            GitErrorKind::NotInstalled
        } else {
            GitErrorKind::Other
        };
        let message = if kind == GitErrorKind::NotInstalled {
            String::from("git executable not found")
        } else {
            format!("{}: {error}", self.repository.display())
        };

        GitError {
            kind,
            args: owned_args(args),
            code: None,
            message,
        }
    }
}

pub fn git_available() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
}

pub fn classify_error(stderr: &str) -> GitErrorKind {
    let message = stderr.to_lowercase();

    if message.contains("not a git repository") {
        return GitErrorKind::NotRepository;
    }
    if contains_any(&message, &AUTH_PATTERNS) {
        return GitErrorKind::Auth;
    }
    if contains_any(&message, &OFFLINE_PATTERNS) {
        return GitErrorKind::Offline;
    }
    if contains_any(&message, &CONFLICT_PATTERNS) {
        return GitErrorKind::Conflict;
    }
    if contains_any(&message, &REJECTED_PATTERNS) {
        return GitErrorKind::Rejected;
    }

    GitErrorKind::Other
}

const OFFLINE_PATTERNS: [&str; 7] = [
    "could not resolve host",
    "unable to access",
    "connection refused",
    "network is unreachable",
    "failed to connect",
    "timed out",
    "does not appear to be a git repository",
];

const AUTH_PATTERNS: [&str; 7] = [
    "authentication failed",
    "could not read username",
    "permission denied (publickey)",
    "terminal prompts disabled",
    "invalid username or password",
    "returned error: 401",
    "returned error: 403",
];

const CONFLICT_PATTERNS: [&str; 4] = ["conflict", "could not apply", "needs merge", "unmerged"];

const REJECTED_PATTERNS: [&str; 4] = [
    "rejected",
    "non-fast-forward",
    "fetch first",
    "failed to push some refs",
];

fn contains_any(message: &str, patterns: &[&str]) -> bool {
    patterns.iter().any(|pattern| message.contains(pattern))
}

fn failure(args: &[&str], output: GitOutput) -> GitError {
    let stderr = output.stderr.trim();
    let message = if stderr.is_empty() {
        output.stdout.trim().to_string()
    } else {
        stderr.to_string()
    };

    GitError {
        kind: classify_error(&output.stderr),
        args: owned_args(args),
        code: output.code,
        message,
    }
}

fn owned_args(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| String::from(*arg)).collect()
}

#[cfg(test)]
mod tests {
    use super::{classify_error, git_available, GitErrorKind, GitRunner};
    use crate::new_id;
    use std::fs;
    use std::path::{Path, PathBuf};

    struct TempRepository {
        path: PathBuf,
    }

    impl TempRepository {
        fn new(label: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("cottonapi-team-git-{label}-{}", new_id()));
            fs::create_dir_all(&path).unwrap();
            Self { path }
        }

        fn runner(&self) -> GitRunner {
            GitRunner::new(&self.path)
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempRepository {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn init_repository(runner: &GitRunner) {
        runner.run_checked(&["init", "-b", "main"]).unwrap();
    }

    #[test]
    fn version_returns_git_version() {
        let repository = TempRepository::new("version");
        let version = repository.runner().version().unwrap();
        assert!(
            version.contains("git version"),
            "unexpected version output: {version}"
        );
    }

    #[test]
    fn is_repository_detects_repo_and_plain_directory() {
        let repository = TempRepository::new("is-repository");
        let runner = repository.runner();

        assert!(!runner.is_repository());

        init_repository(&runner);

        assert!(runner.is_repository());
    }

    #[test]
    fn run_checked_returns_trimmed_stdout() {
        let repository = TempRepository::new("run-checked");
        let runner = repository.runner();

        init_repository(&runner);

        let inside_work_tree = runner
            .run_checked(&["rev-parse", "--is-inside-work-tree"])
            .unwrap();
        assert_eq!(inside_work_tree, "true");
    }

    #[test]
    fn run_reports_non_zero_exit() {
        let repository = TempRepository::new("non-zero");
        let runner = repository.runner();

        let output = runner.run(&["rev-parse", "--is-inside-work-tree"]).unwrap();
        assert_ne!(output.code, Some(0));
        assert!(output.stderr.contains("not a git repository"));

        let failure = runner
            .run_checked(&["rev-parse", "--is-inside-work-tree"])
            .unwrap_err();
        assert_eq!(failure.kind, GitErrorKind::NotRepository);
        assert_eq!(failure.code, output.code);
        let recorded_args: Vec<&str> = failure.args.iter().map(String::as_str).collect();
        assert_eq!(recorded_args, ["rev-parse", "--is-inside-work-tree"]);
        assert!(!failure.message.is_empty());
    }

    #[test]
    fn arguments_are_not_shell_interpreted() {
        let repository = TempRepository::new("no-shell");
        let runner = repository.runner();

        init_repository(&runner);
        runner
            .run_checked(&["config", "user.name", "name; touch pwned"])
            .unwrap();

        let configured_name = runner.run_checked(&["config", "user.name"]).unwrap();
        assert_eq!(configured_name, "name; touch pwned");
        assert!(!repository.path().join("pwned").exists());
    }

    #[test]
    fn classify_error_maps_common_failures() {
        let cases = [
            (
                "fatal: not a git repository (or any of the parent directories): .git",
                GitErrorKind::NotRepository,
            ),
            (
                "fatal: unable to access 'https://example.test/repo.git/': Could not resolve host: example.test",
                GitErrorKind::Offline,
            ),
            (
                "fatal: unable to access 'https://example.test/repo.git/': Failed to connect to example.test port 443: Connection refused",
                GitErrorKind::Offline,
            ),
            (
                "fatal: Authentication failed for 'https://example.test/repo.git/'",
                GitErrorKind::Auth,
            ),
            (
                "git@example.test: Permission denied (publickey).",
                GitErrorKind::Auth,
            ),
            (
                "fatal: could not read Username for 'https://example.test': terminal prompts disabled",
                GitErrorKind::Auth,
            ),
            (
                "fatal: '/missing/repo.git' does not appear to be a git repository",
                GitErrorKind::Offline,
            ),
            (
                "error: could not apply 1a2b3c4... change",
                GitErrorKind::Conflict,
            ),
            (
                "! [rejected]        main -> main (fetch first)",
                GitErrorKind::Rejected,
            ),
            (
                "error: failed to push some refs to 'https://example.test/repo.git'",
                GitErrorKind::Rejected,
            ),
            ("error: something unexpected happened", GitErrorKind::Other),
        ];

        for (stderr, expected) in cases {
            assert_eq!(classify_error(stderr), expected, "stderr: {stderr}");
        }
    }

    #[test]
    fn classify_error_keeps_precedence_order() {
        let auth_with_unable_to_access =
            "fatal: unable to access 'https://example.test/repo.git/': Authentication failed";
        assert_eq!(
            classify_error(auth_with_unable_to_access),
            GitErrorKind::Auth
        );

        let http_401 =
            "fatal: unable to access 'https://example.test/repo.git/': The requested URL returned error: 401";
        assert_eq!(classify_error(http_401), GitErrorKind::Auth);

        let http_403 =
            "fatal: unable to access 'https://example.test/repo.git/': The requested URL returned error: 403";
        assert_eq!(classify_error(http_403), GitErrorKind::Auth);

        let pure_offline =
            "fatal: unable to access 'https://example.test/repo.git/': Could not resolve host: example.test";
        assert_eq!(classify_error(pure_offline), GitErrorKind::Offline);

        let conflict_before_rejected =
            "error: could not apply 1a2b3c4... change\n! [rejected] main -> main";
        assert_eq!(
            classify_error(conflict_before_rejected),
            GitErrorKind::Conflict
        );
    }

    #[test]
    fn git_available_reports_true_in_this_environment() {
        assert!(git_available());
    }
}

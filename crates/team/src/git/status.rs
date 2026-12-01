use crate::git::runner::{GitError, GitRunner};

const BRANCH_OID_PREFIX: &str = "# branch.oid ";
const BRANCH_HEAD_PREFIX: &str = "# branch.head ";
const BRANCH_AB_PREFIX: &str = "# branch.ab ";
const INITIAL_OID: &str = "(initial)";
const DETACHED_HEAD: &str = "(detached)";
const TYPE_ONE_FIELDS: usize = 8;
const TYPE_TWO_FIELDS: usize = 9;
const UNMERGED_FIELDS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum FileState {
    Modified,
    New,
    Deleted,
    Conflict,
    Renamed,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FileStatus {
    pub path: String,
    pub state: FileState,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RepoStatus {
    pub branch: String,
    pub ahead: usize,
    pub behind: usize,
    pub files: Vec<FileStatus>,
    pub has_conflicts: bool,
}

impl RepoStatus {
    pub fn is_clean(&self) -> bool {
        self.files.is_empty()
    }
}

pub fn read_status(runner: &GitRunner) -> Result<RepoStatus, GitError> {
    let output = runner.run_checked(&["status", "--porcelain=v2", "--branch", "-z"])?;
    Ok(parse_status(&output))
}

pub fn parse_status(output: &str) -> RepoStatus {
    let tokens: Vec<&str> = output.split('\0').collect();
    let mut parsed = RepoStatus::default();
    let mut is_unborn = false;
    let mut position = 0;

    while position < tokens.len() {
        let token = tokens[position];
        position += 1;

        if token.is_empty() {
            continue;
        }

        if let Some(head) = token.strip_prefix(BRANCH_HEAD_PREFIX) {
            parsed.branch = if head == DETACHED_HEAD {
                String::new()
            } else {
                head.to_string()
            };
            continue;
        }

        if let Some(oid) = token.strip_prefix(BRANCH_OID_PREFIX) {
            is_unborn = oid == INITIAL_OID;
            continue;
        }

        if let Some(counts) = token.strip_prefix(BRANCH_AB_PREFIX) {
            let (ahead, behind) = parse_ahead_behind(counts);
            parsed.ahead = ahead;
            parsed.behind = behind;
            continue;
        }

        if token.starts_with('#') {
            continue;
        }

        let Some((kind, rest)) = token.split_once(' ') else {
            continue;
        };

        match kind {
            "1" => {
                if let Some(file) = parse_file_record(token, TYPE_ONE_FIELDS) {
                    parsed.files.push(file);
                }
            }
            "2" => {
                if let Some(file) = parse_file_record(token, TYPE_TWO_FIELDS) {
                    parsed.files.push(file);
                    if position < tokens.len() {
                        position += 1;
                    }
                }
            }
            "u" => {
                if let Some((_, path)) = split_record(token, UNMERGED_FIELDS) {
                    parsed.files.push(FileStatus {
                        path: path.to_string(),
                        state: FileState::Conflict,
                    });
                }
            }
            "?" => {
                if !rest.is_empty() {
                    parsed.files.push(FileStatus {
                        path: rest.to_string(),
                        state: FileState::New,
                    });
                }
            }
            "!" | "#" => {}
            _ => {}
        }
    }

    if is_unborn {
        parsed.branch.clear();
    }

    parsed.files.sort_by(|left, right| {
        left.path
            .cmp(&right.path)
            .then_with(|| state_rank(left.state).cmp(&state_rank(right.state)))
    });
    parsed.has_conflicts = parsed
        .files
        .iter()
        .any(|file| file.state == FileState::Conflict);
    parsed
}

fn parse_file_record(token: &str, field_count: usize) -> Option<FileStatus> {
    let (xy, path) = split_record(token, field_count)?;
    Some(FileStatus {
        path: path.to_string(),
        state: file_state(xy),
    })
}

fn split_record(token: &str, field_count: usize) -> Option<(&str, &str)> {
    let mut fields = token.splitn(field_count + 1, ' ');
    fields.next()?;
    let xy = fields.next()?;

    for _ in 2..field_count {
        fields.next()?;
    }

    let path = fields.next()?;

    if xy.len() != 2 || path.is_empty() {
        return None;
    }

    Some((xy, path))
}

fn file_state(xy: &str) -> FileState {
    let bytes = xy.as_bytes();
    let x = bytes.first().copied().unwrap_or(b'.');
    let y = bytes.get(1).copied().unwrap_or(b'.');

    if x == b'U' || y == b'U' || (x == b'A' && y == b'A') || (x == b'D' && y == b'D') {
        return FileState::Conflict;
    }

    if x == b'?' && y == b'?' {
        return FileState::New;
    }

    match x {
        b'A' => FileState::New,
        b'D' => FileState::Deleted,
        b'R' => FileState::Renamed,
        _ => match y {
            b'D' => FileState::Deleted,
            b'M' | b'T' => FileState::Modified,
            _ => FileState::Modified,
        },
    }
}

fn parse_ahead_behind(counts: &str) -> (usize, usize) {
    let mut ahead = 0;
    let mut behind = 0;

    for field in counts.split(' ') {
        if let Some(value) = field.strip_prefix('+') {
            ahead = value.parse().unwrap_or(0);
        } else if let Some(value) = field.strip_prefix('-') {
            behind = value.parse().unwrap_or(0);
        }
    }

    (ahead, behind)
}

fn state_rank(state: FileState) -> u8 {
    match state {
        FileState::Modified => 0,
        FileState::New => 1,
        FileState::Deleted => 2,
        FileState::Conflict => 3,
        FileState::Renamed => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_status, read_status, FileState, FileStatus, RepoStatus};
    use crate::git::runner::GitRunner;
    use crate::new_id;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    struct TempRepository {
        path: PathBuf,
    }

    impl TempRepository {
        fn new(label: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("cottonapi-team-status-{label}-{}", new_id()));
            fs::create_dir_all(&path).unwrap();
            Self { path }
        }

        fn runner(&self) -> GitRunner {
            GitRunner::new(&self.path)
        }

        fn path(&self) -> &Path {
            &self.path
        }

        fn write(&self, relative: &str, content: &str) {
            let target = self.path.join(relative);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(target, content).unwrap();
        }
    }

    impl Drop for TempRepository {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn init_repository(runner: &GitRunner) {
        runner.run_checked(&["init", "-b", "main"]).unwrap();
        runner
            .run_checked(&["config", "user.name", "Team Dev"])
            .unwrap();
        runner
            .run_checked(&["config", "user.email", "dev@example.test"])
            .unwrap();
    }

    fn commit_all(runner: &GitRunner, message: &str) {
        runner.run_checked(&["add", "-A"]).unwrap();
        runner.run_checked(&["commit", "-m", message]).unwrap();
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

    fn nul_output(records: &[&str]) -> String {
        let mut output = records.join("\0");
        output.push('\0');
        output
    }

    fn expected(path: &str, state: FileState) -> FileStatus {
        FileStatus {
            path: path.to_string(),
            state,
        }
    }

    fn state_of(status: &RepoStatus, path: &str) -> Option<FileState> {
        status
            .files
            .iter()
            .find(|file| file.path == path)
            .map(|file| file.state)
    }

    #[test]
    fn parses_clean_branch_ahead_behind() {
        let output = nul_output(&[
            "# branch.oid 0123456789abcdef",
            "# branch.head main",
            "# branch.upstream origin/main",
            "# branch.ab +2 -3",
        ]);

        let status = parse_status(&output);

        assert_eq!(status.branch, "main");
        assert_eq!(status.ahead, 2);
        assert_eq!(status.behind, 3);
        assert!(status.files.is_empty());
        assert!(status.is_clean());
        assert!(!status.has_conflicts);
    }

    #[test]
    fn parses_file_states() {
        let output = nul_output(&[
            "1 .M N... 100644 100644 100644 aaaaaaa bbbbbbb src/modified.rs",
            "1 A. N... 100644 100644 100644 0000000 bbbbbbb src/added.rs",
            "1 D. N... 100644 100644 100644 aaaaaaa 0000000 src/deleted.rs",
            "u UU N... 100644 100644 100644 100644 aaaaaaa bbbbbbb ccccccc src/conflict.rs",
            "2 R. N... 100644 100644 100644 aaaaaaa bbbbbbb R100 src/renamed.rs",
            "src/original.rs",
            "? src/untracked.rs",
        ]);

        let status = parse_status(&output);

        assert_eq!(
            state_of(&status, "src/modified.rs"),
            Some(FileState::Modified)
        );
        assert_eq!(state_of(&status, "src/added.rs"), Some(FileState::New));
        assert_eq!(
            state_of(&status, "src/deleted.rs"),
            Some(FileState::Deleted)
        );
        assert_eq!(
            state_of(&status, "src/conflict.rs"),
            Some(FileState::Conflict)
        );
        assert_eq!(
            state_of(&status, "src/renamed.rs"),
            Some(FileState::Renamed)
        );
        assert_eq!(state_of(&status, "src/untracked.rs"), Some(FileState::New));
        assert_eq!(status.files.len(), 6);
    }

    #[test]
    fn parses_paths_with_spaces() {
        let output = nul_output(&[
            "1 .M N... 100644 100644 100644 aaaaaaa bbbbbbb my requests/modified order.req.json",
            "2 R. N... 100644 100644 100644 aaaaaaa bbbbbbb R100 my requests/create order.req.json",
            "my requests/old order.req.json",
            "? my requests/new order.req.json",
        ]);

        let status = parse_status(&output);

        assert_eq!(
            status.files,
            vec![
                expected("my requests/create order.req.json", FileState::Renamed),
                expected("my requests/modified order.req.json", FileState::Modified),
                expected("my requests/new order.req.json", FileState::New),
            ]
        );
    }

    #[test]
    fn skips_original_path_for_renames() {
        let output = nul_output(&[
            "2 R. N... 100644 100644 100644 aaaaaaa bbbbbbb R100 renamed.rs",
            "original.rs",
            "1 .M N... 100644 100644 100644 aaaaaaa bbbbbbb plain.rs",
        ]);

        let status = parse_status(&output);

        assert_eq!(status.files.len(), 2);
        assert!(status.files.iter().all(|file| file.path != "original.rs"));
        assert_eq!(state_of(&status, "renamed.rs"), Some(FileState::Renamed));
    }

    #[test]
    fn sorts_files_by_path() {
        let output = nul_output(&[
            "? zebra.rs",
            "1 .M N... 100644 100644 100644 aaaaaaa bbbbbbb middle.rs",
            "? alpha.rs",
        ]);

        let status = parse_status(&output);

        let paths: Vec<&str> = status.files.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(paths, vec!["alpha.rs", "middle.rs", "zebra.rs"]);
    }

    #[test]
    fn detects_conflicts_from_unmerged_records() {
        let output = nul_output(&[
            "u UU N... 100644 100644 100644 100644 aaaaaaa bbbbbbb ccccccc conflicted.rs",
            "1 .M N... 100644 100644 100644 aaaaaaa bbbbbbb plain.rs",
        ]);

        let status = parse_status(&output);

        assert!(status.has_conflicts);
        assert_eq!(
            state_of(&status, "conflicted.rs"),
            Some(FileState::Conflict)
        );
        assert!(!status.is_clean());
    }

    #[test]
    fn clears_branch_for_unborn_and_detached_heads() {
        let unborn = parse_status(&nul_output(&[
            "# branch.oid (initial)",
            "# branch.head main",
        ]));
        assert!(unborn.branch.is_empty());

        let detached = parse_status(&nul_output(&[
            "# branch.oid 0123456789abcdef",
            "# branch.head (detached)",
        ]));
        assert!(detached.branch.is_empty());

        let without_counts = parse_status(&nul_output(&["# branch.head main"]));
        assert_eq!(without_counts.ahead, 0);
        assert_eq!(without_counts.behind, 0);
    }

    #[test]
    fn reads_clean_repository() {
        let repository = TempRepository::new("clean");
        let runner = repository.runner();
        init_repository(&runner);
        repository.write("requests/list.req.json", "{}");
        commit_all(&runner, "initial");

        let status = read_status(&runner).unwrap();

        assert_eq!(status.branch, "main");
        assert_eq!(status.ahead, 0);
        assert_eq!(status.behind, 0);
        assert!(status.files.is_empty());
        assert!(status.is_clean());
        assert!(!status.has_conflicts);
    }

    #[test]
    fn reads_modified_new_and_deleted_files() {
        let repository = TempRepository::new("states");
        let runner = repository.runner();
        init_repository(&runner);
        repository.write("modified.req.json", "{}\n");
        repository.write("deleted.req.json", "{}\n");
        commit_all(&runner, "initial");

        repository.write("modified.req.json", "{\"changed\":true}\n");
        repository.write("new.req.json", "{}\n");
        fs::remove_file(repository.path().join("deleted.req.json")).unwrap();

        let status = read_status(&runner).unwrap();

        assert_eq!(
            state_of(&status, "modified.req.json"),
            Some(FileState::Modified)
        );
        assert_eq!(state_of(&status, "new.req.json"), Some(FileState::New));
        assert_eq!(
            state_of(&status, "deleted.req.json"),
            Some(FileState::Deleted)
        );
    }

    #[test]
    fn reads_ahead_and_behind_from_remote() {
        let root = TempRepository::new("remote");
        let remote_path = root.path().join("remote.git");
        fs::create_dir_all(&remote_path).unwrap();
        git(&remote_path, &["init", "--bare", "-b", "main"]);
        let remote_url = remote_path.to_string_lossy().into_owned();

        let first = TempRepository::new("remote-first");
        git(
            root.path(),
            &["clone", &remote_url, &first.path().to_string_lossy()],
        );
        let first_runner = first.runner();
        first_runner
            .run_checked(&["config", "user.name", "First Dev"])
            .unwrap();
        first_runner
            .run_checked(&["config", "user.email", "first@example.test"])
            .unwrap();
        first.write("first.req.json", "{}\n");
        commit_all(&first_runner, "first commit");
        first_runner
            .run_checked(&["push", "-u", "origin", "main"])
            .unwrap();

        let second = TempRepository::new("remote-second");
        git(
            root.path(),
            &["clone", &remote_url, &second.path().to_string_lossy()],
        );
        let second_runner = second.runner();
        second_runner
            .run_checked(&["config", "user.name", "Second Dev"])
            .unwrap();
        second_runner
            .run_checked(&["config", "user.email", "second@example.test"])
            .unwrap();
        second.write("second.req.json", "{}\n");
        commit_all(&second_runner, "second commit");
        second_runner
            .run_checked(&["push", "origin", "main"])
            .unwrap();

        first.write("local.req.json", "{}\n");
        commit_all(&first_runner, "local commit");
        first_runner.run_checked(&["fetch", "origin"]).unwrap();

        let status = read_status(&first_runner).unwrap();

        assert_eq!(status.branch, "main");
        assert_eq!(status.ahead, 1);
        assert_eq!(status.behind, 1);
        assert!(status.is_clean());
    }

    #[test]
    fn reads_conflict_after_failed_merge() {
        let repository = TempRepository::new("conflict");
        let runner = repository.runner();
        init_repository(&runner);
        repository.write("conflict.txt", "base\n");
        commit_all(&runner, "base");

        runner.run_checked(&["checkout", "-b", "feature"]).unwrap();
        repository.write("conflict.txt", "feature\n");
        commit_all(&runner, "feature change");

        runner.run_checked(&["checkout", "main"]).unwrap();
        repository.write("conflict.txt", "main\n");
        commit_all(&runner, "main change");

        let merge = runner.run(&["merge", "feature"]).unwrap();
        assert_ne!(merge.code, Some(0));

        let status = read_status(&runner).unwrap();

        assert!(status.has_conflicts);
        assert_eq!(state_of(&status, "conflict.txt"), Some(FileState::Conflict));
    }
}

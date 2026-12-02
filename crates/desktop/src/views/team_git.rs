use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use cottonapi_team::git::runner::{GitError, GitErrorKind, GitRunner};
use cottonapi_team::git::status::{read_status, RepoStatus};
use cottonapi_team::git::sync::{
    complete_conflict_resolution, fetch, is_offline_error, prepare_conflict_merge, pull_updates,
    share_changes, undo_last_update, UndoConfirmation,
};
use cottonapi_team::git::{create_pull_request, propose_changes, utc_date_now, PullRequestOutcome};
use cottonapi_team::layout::{read_collection, write_collection_over};
use cottonapi_team::merge::{merge_state_path, save_merge_state};
use cottonapi_team::perms::Permission;
use cottonapi_team::scanner::SecretFinding;
use eframe::egui;

use crate::state::{CollectionEntry, ToastTone, WorkspaceState};
use crate::theme::Palette;
use crate::ui_kit::{caption, field_label, icon, primary_button, secondary_button};
use crate::views::team_perms::{EntryPermissions, ShareMode};

const FETCH_INTERVAL: Duration = Duration::from_secs(30);
const FETCH_STALE_AFTER: Duration = Duration::from_secs(120);
const SHARE_PATHS_LIMIT: usize = 12;
const OFFLINE_BADGE: &str = "⊘";
const CONFLICT_BADGE: &str = "⚠";
const SYNCED_BADGE: &str = "⟳";
const ERROR_BADGE: &str = "!";

type GitRegistry = BTreeMap<PathBuf, CachedGit>;

#[derive(Clone, Default)]
struct CachedGit {
    status: Option<RepoStatus>,
    last_fetch: Option<Instant>,
    offline: bool,
    error: Option<String>,
    fetching: bool,
}

#[derive(Clone, Default)]
struct ShareFormState {
    open: bool,
    collection_idx: usize,
    paths: Vec<String>,
    message: String,
    error: Option<String>,
    mode: ShareMode,
}

#[derive(Clone, Default)]
struct UndoFormState {
    open: bool,
    collection_idx: usize,
}

fn registry() -> &'static Mutex<GitRegistry> {
    static REGISTRY: OnceLock<Mutex<GitRegistry>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn lock_registry() -> std::sync::MutexGuard<'static, GitRegistry> {
    match registry().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

pub(crate) fn team_path(entry: &CollectionEntry) -> Option<&Path> {
    if entry.source_kind != "team" {
        return None;
    }

    entry
        .source_path
        .as_deref()
        .filter(|path| !path.as_os_str().is_empty())
}

fn ensure_background_fetch() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        std::thread::spawn(|| loop {
            std::thread::sleep(FETCH_INTERVAL);
            fetch_due_repositories();
        });
    });
}

fn fetch_due_repositories() {
    let now = Instant::now();
    let due_paths: Vec<PathBuf> = {
        let mut registry = lock_registry();
        registry
            .iter_mut()
            .filter(|(_, cached)| !cached.fetching)
            .filter(|(_, cached)| {
                cached.last_fetch.is_none_or(|last_fetch| {
                    now.saturating_duration_since(last_fetch) >= FETCH_STALE_AFTER
                })
            })
            .map(|(path, cached)| {
                cached.fetching = true;
                path.clone()
            })
            .collect()
    };

    for path in due_paths {
        fetch_repository(&path);
    }
}

fn fetch_repository(path: &Path) {
    let runner = GitRunner::new(path);
    let outcome = fetch(&runner).and_then(|_| read_status(&runner));

    let mut registry = lock_registry();
    let Some(cached) = registry.get_mut(path) else {
        return;
    };
    cached.fetching = false;

    match outcome {
        Ok(status) => {
            cached.status = Some(status);
            cached.offline = false;
            cached.error = None;
            cached.last_fetch = Some(Instant::now());
        }
        Err(error) => {
            cached.offline = is_offline_error(&error);
            cached.error = Some(guidance(&error));
        }
    }
}

pub(crate) fn refresh_status(path: &Path) {
    let outcome = read_status(&GitRunner::new(path));
    let mut registry = lock_registry();
    let cached = registry.entry(path.to_path_buf()).or_default();

    match outcome {
        Ok(status) => {
            cached.status = Some(status);
            cached.offline = false;
            cached.error = None;
        }
        Err(error) => {
            cached.offline = is_offline_error(&error);
            cached.error = Some(guidance(&error));
        }
    }
}

pub fn register_all(entries: &[CollectionEntry]) {
    ensure_background_fetch();

    let paths: BTreeSet<PathBuf> = entries
        .iter()
        .filter_map(|entry| team_path(entry).map(Path::to_path_buf))
        .collect();

    let mut registry = lock_registry();
    registry.retain(|path, _| paths.contains(path));
    for path in paths {
        registry.entry(path).or_default();
    }
}

pub fn status_for(entry: &CollectionEntry) -> Option<RepoStatus> {
    let path = team_path(entry)?;

    let cached_status = {
        let registry = lock_registry();
        match registry.get(path) {
            Some(cached) if cached.status.is_some() || cached.error.is_some() => {
                Some(cached.status.clone())
            }
            _ => None,
        }
    };

    if let Some(status) = cached_status {
        return status;
    }

    let outcome = read_status(&GitRunner::new(path));
    let mut registry = lock_registry();
    let cached = registry.entry(path.to_path_buf()).or_default();

    match outcome {
        Ok(status) => {
            cached.status = Some(status.clone());
            cached.error = None;
            Some(status)
        }
        Err(error) => {
            cached.offline = is_offline_error(&error);
            cached.error = Some(guidance(&error));
            None
        }
    }
}

pub fn badge_for(entry: &CollectionEntry) -> Option<String> {
    let path = team_path(entry)?;
    let _ = status_for(entry);

    let registry = lock_registry();
    let cached = registry.get(path)?;

    badge_text(
        cached.status.as_ref(),
        cached.offline,
        cached.last_fetch.is_some(),
        cached.error.is_some(),
    )
}

fn badge_text(
    status: Option<&RepoStatus>,
    is_offline: bool,
    has_fetched: bool,
    has_error: bool,
) -> Option<String> {
    if is_offline {
        return Some(String::from(OFFLINE_BADGE));
    }

    if let Some(status) = status {
        if status.has_conflicts {
            return Some(String::from(CONFLICT_BADGE));
        }
        if status.ahead > 0 || status.behind > 0 {
            let mut parts = Vec::new();
            if status.behind > 0 {
                parts.push(format!("↓{}", status.behind));
            }
            if status.ahead > 0 {
                parts.push(format!("↑{}", status.ahead));
            }
            return Some(parts.join(" "));
        }
        if status.is_clean() && has_fetched {
            return Some(String::from(SYNCED_BADGE));
        }
    }

    if has_error {
        return Some(String::from(ERROR_BADGE));
    }

    None
}

pub fn pull_now(ctx: &egui::Context, state: &mut WorkspaceState, collection_idx: usize) {
    let path = match state.collections.get(collection_idx) {
        Some(entry) => team_path(entry).map(Path::to_path_buf),
        None => {
            state.set_toast(ToastTone::Error, "Collection not found");
            return;
        }
    };

    let Some(path) = path else {
        state.set_toast(
            ToastTone::Error,
            "Get updates is only available for team collections with a source folder",
        );
        return;
    };

    let runner = GitRunner::new(&path);
    match pull_updates(&runner) {
        Ok(report) if report.conflicts => {
            handle_pull_conflict(
                ctx,
                state,
                collection_idx,
                &path,
                &runner,
                report.backup_tag.as_deref(),
                report.upstream_ref.as_deref(),
            );
        }
        Ok(report) if report.changed_files == 0 => {
            state.set_toast(ToastTone::Info, "Already up to date");
        }
        Ok(report) => match read_collection(&path) {
            Ok(collection) => {
                if let Some(entry) = state.collections.get_mut(collection_idx) {
                    entry.collection = collection;
                }
                state.set_toast(
                    ToastTone::Success,
                    format!("{} requests updated", report.changed_files),
                );
            }
            Err(error) => {
                state.set_toast(
                    ToastTone::Error,
                    format!("Could not reload collection: {error}"),
                );
            }
        },
        Err(error) => state.set_toast(ToastTone::Error, guidance(&error)),
    }

    crate::views::team_perms::invalidate_cache(&path);
    refresh_status(&path);
}

fn handle_pull_conflict(
    ctx: &egui::Context,
    state: &mut WorkspaceState,
    collection_idx: usize,
    path: &Path,
    runner: &GitRunner,
    backup_tag: Option<&str>,
    upstream_ref: Option<&str>,
) {
    let (Some(tag), Some(upstream)) = (backup_tag, upstream_ref) else {
        state.set_toast(
            ToastTone::Warning,
            "Conflicts detected. Resolve manually or use Undo last update.",
        );
        return;
    };

    match prepare_conflict_merge(runner, tag, upstream) {
        Ok(Some(merge)) if !merge.conflicts.is_empty() => {
            match save_merge_state(&merge_state_path(path), &merge) {
                Ok(()) => {
                    crate::views::team_merge::open_resolver(ctx, state, collection_idx);
                    state.set_toast(
                        ToastTone::Warning,
                        "Conflicts detected. Resolve in the conflict resolver.",
                    );
                }
                Err(error) => {
                    state.set_toast(
                        ToastTone::Error,
                        format!("Could not save merge state: {error}"),
                    );
                }
            }
        }
        Ok(Some(mut merge)) => {
            let outcome = write_collection_over(&mut merge.merged, path)
                .map_err(|error| error.to_string())
                .and_then(|_| {
                    complete_conflict_resolution(runner).map_err(|error| guidance(&error))
                });
            match outcome {
                Ok(_) => {
                    if let Some(entry) = state.collections.get_mut(collection_idx) {
                        entry.collection = merge.merged;
                    }
                    state.set_toast(ToastTone::Success, "Updates merged cleanly");
                }
                Err(error) => {
                    state.set_toast(ToastTone::Error, format!("Auto-merge failed: {error}"));
                }
            }
        }
        Ok(None) | Err(_) => {
            state.set_toast(
                ToastTone::Warning,
                "Conflicts detected. Resolve manually or use Undo last update.",
            );
        }
    }
}

pub fn open_share_form(ctx: &egui::Context, collection_idx: usize, state: &mut WorkspaceState) {
    if let Some(entry) = state.collections.get_mut(collection_idx) {
        let _ = crate::views::team_convert::sync_team_collection(entry);
    }
    let Some(entry) = state.collections.get(collection_idx) else {
        return;
    };
    let Some(path) = team_path(entry) else {
        return;
    };

    let (paths, error) = match read_status(&GitRunner::new(path)) {
        Ok(status) => (collect_share_paths(&status), None),
        Err(error) => (Vec::new(), Some(guidance(&error))),
    };

    let mode = match crate::views::team_perms::for_entry(entry) {
        Some(permissions) => crate::views::team_perms::share_mode(entry, &permissions, &paths),
        None => ShareMode::Direct,
    };

    let form = ShareFormState {
        open: true,
        collection_idx,
        paths,
        message: String::new(),
        error,
        mode,
    };
    ctx.data_mut(|data| data.insert_temp(share_form_id(), form));
}

pub fn open_undo_confirm(ctx: &egui::Context, collection_idx: usize, state: &WorkspaceState) {
    let Some(entry) = state.collections.get(collection_idx) else {
        return;
    };
    if team_path(entry).is_none() {
        return;
    }

    let form = UndoFormState {
        open: true,
        collection_idx,
    };
    ctx.data_mut(|data| data.insert_temp(undo_form_id(), form));
}

pub fn render(ctx: &egui::Context, palette: Palette, state: &mut WorkspaceState) {
    render_share_form(ctx, palette, state);
    render_undo_form(ctx, palette, state);
}

fn render_share_form(ctx: &egui::Context, palette: Palette, state: &mut WorkspaceState) {
    let Some(mut form) = ctx.data_mut(|data| data.get_temp::<ShareFormState>(share_form_id()))
    else {
        return;
    };
    if !form.open {
        return;
    }

    let mut is_cancelled = false;
    let mut is_share_requested = false;

    egui::Window::new("Share changes")
        .id(egui::Id::new("team_git_share_window"))
        .resizable(false)
        .collapsible(false)
        .default_width(460.0)
        .show(ctx, |ui| {
            caption(ui, palette, share_mode_caption(form.mode));
            ui.add_space(8.0);

            if form.paths.is_empty() {
                caption(
                    ui,
                    palette,
                    "No local changes. Pending commits will be pushed if any.",
                );
            } else {
                for path in form.paths.iter().take(SHARE_PATHS_LIMIT) {
                    ui.label(
                        egui::RichText::new(path)
                            .size(11.5)
                            .color(palette.text_muted),
                    );
                }
            }

            ui.add_space(8.0);
            field_label(ui, palette, "Message");
            ui.add(
                egui::TextEdit::multiline(&mut form.message)
                    .id_salt("team_git_share_message")
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );

            if let Some(error) = &form.error {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(error).size(12.0).color(palette.danger));
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let (label, is_enabled) = share_submit_label(form.mode);
                if primary_button(ui, palette, icon::CHECK, label, is_enabled).clicked() {
                    is_share_requested = true;
                }
                if secondary_button(ui, palette, icon::X, "Cancel", true).clicked() {
                    is_cancelled = true;
                }
            });
        });

    if is_cancelled {
        form.open = false;
    }

    if is_share_requested {
        submit_share(ctx, &mut form, state);
    }

    ctx.data_mut(|data| data.insert_temp(share_form_id(), form));
}

fn submit_share(ctx: &egui::Context, form: &mut ShareFormState, state: &mut WorkspaceState) {
    let path = match state.collections.get(form.collection_idx) {
        Some(entry) => team_path(entry).map(Path::to_path_buf),
        None => None,
    };
    let Some(path) = path else {
        form.open = false;
        state.set_toast(ToastTone::Error, "Collection not found");
        return;
    };

    if form.mode == ShareMode::Denied {
        form.error = Some(String::from("Your role cannot share these changes"));
        return;
    }

    let runner = GitRunner::new(&path);
    let paths = match read_status(&runner) {
        Ok(status) => collect_share_paths(&status),
        Err(error) => {
            form.open = false;
            state.set_toast(ToastTone::Error, guidance(&error));
            return;
        }
    };

    let permissions = match state.collections.get(form.collection_idx) {
        Some(entry) => match crate::views::team_perms::for_entry(entry) {
            Some(permissions) => {
                let validation = if form.mode == ShareMode::Propose {
                    crate::views::team_perms::validate_paths_for(
                        entry,
                        &permissions,
                        &paths,
                        Permission::Propose,
                    )
                } else {
                    crate::views::team_perms::validate_share_paths(entry, &permissions, &paths)
                };
                if let Err(error) = validation {
                    form.error = Some(error);
                    return;
                }

                match crate::views::team_perms::scan_share_paths(entry, &paths) {
                    Ok(findings) if !findings.is_empty() => {
                        form.error = Some(token_warning(&findings));
                        return;
                    }
                    Ok(_) => {}
                    Err(error) => {
                        form.error = Some(error);
                        return;
                    }
                }

                Some(permissions)
            }
            None => None,
        },
        None => None,
    };

    if form.mode == ShareMode::Propose {
        let Some(permissions) = permissions else {
            form.error = Some(String::from("Team permissions are unavailable"));
            return;
        };
        submit_proposal(ctx, form, state, &runner, &path, &paths, &permissions);
        return;
    }

    match share_changes(&runner, &form.message, &paths) {
        Ok(report) if report.pushed && !report.committed => {
            form.open = false;
            form.error = None;
            state.set_toast(ToastTone::Success, "Shared pending changes");
            crate::views::team_perms::invalidate_cache(&path);
            refresh_status(&path);
        }
        Ok(report) if report.pushed => {
            form.open = false;
            form.error = None;
            state.set_toast(ToastTone::Success, "Shared changes");
            crate::views::team_perms::invalidate_cache(&path);
            refresh_status(&path);
        }
        Ok(_) => {
            form.open = false;
            form.error = None;
            state.set_toast(ToastTone::Info, "No changes to share");
        }
        Err(error) => {
            form.error = Some(guidance(&error));
        }
    }
}

fn submit_proposal(
    ctx: &egui::Context,
    form: &mut ShareFormState,
    state: &mut WorkspaceState,
    runner: &GitRunner,
    repository: &Path,
    paths: &[String],
    permissions: &EntryPermissions,
) {
    let base = read_status(runner)
        .ok()
        .map(|status| status.branch)
        .filter(|branch| !branch.is_empty())
        .unwrap_or_else(|| String::from("main"));
    let role = permissions.checker.role_for(&permissions.user);
    let date = utc_date_now();
    let report = match propose_changes(
        runner,
        &form.message,
        paths,
        &role,
        &permissions.user,
        &date,
    ) {
        Ok(report) => report,
        Err(error) => {
            form.error = Some(guidance(&error));
            return;
        }
    };

    if !report.committed {
        form.open = false;
        form.error = None;
        state.set_toast(ToastTone::Info, "No changes to propose");
        return;
    }

    let pull_request = create_pull_request(
        runner,
        &report.branch,
        &base,
        "Team collection changes",
        &form.message,
    );

    match read_collection(repository) {
        Ok(collection) => {
            if let Some(entry) = state.collections.get_mut(form.collection_idx) {
                entry.collection = collection;
            }
        }
        Err(error) => {
            state.set_toast(
                ToastTone::Error,
                format!("Could not reload collection: {error}"),
            );
        }
    }

    match pull_request {
        Ok(PullRequestOutcome::Created(url)) => {
            ctx.copy_text(url.clone());
            form.open = false;
            form.error = None;
            state.set_toast(
                ToastTone::Success,
                format!("Pull request created (URL copied): {url}"),
            );
        }
        Ok(PullRequestOutcome::CompareUrl(url)) => {
            ctx.copy_text(url.clone());
            ctx.open_url(egui::OpenUrl::new_tab(url.clone()));
            form.open = false;
            form.error = None;
            state.set_toast(
                ToastTone::Success,
                format!("Opened pull request URL (also copied): {url}"),
            );
        }
        Ok(PullRequestOutcome::Unavailable(reason)) => {
            form.open = false;
            form.error = None;
            state.set_toast(
                ToastTone::Warning,
                format!("Branch {} pushed. {reason}", report.branch),
            );
        }
        Err(error) => {
            form.error = Some(guidance(&error));
        }
    }

    crate::views::team_perms::invalidate_cache(repository);
    refresh_status(repository);
}

fn share_mode_caption(mode: ShareMode) -> &'static str {
    match mode {
        ShareMode::Direct => "Push directly to the team branch",
        ShareMode::Propose => "Changes will be proposed on a branch and pull request",
        ShareMode::Denied => "Your role cannot share these changes",
    }
}

fn share_submit_label(mode: ShareMode) -> (&'static str, bool) {
    match mode {
        ShareMode::Direct => ("Share", true),
        ShareMode::Propose => ("Propose changes", true),
        ShareMode::Denied => ("Share", false),
    }
}

fn render_undo_form(ctx: &egui::Context, palette: Palette, state: &mut WorkspaceState) {
    let Some(mut form) = ctx.data_mut(|data| data.get_temp::<UndoFormState>(undo_form_id())) else {
        return;
    };
    if !form.open {
        return;
    }

    let mut is_cancelled = false;
    let mut is_undo_requested = false;

    egui::Window::new("Undo last update")
        .id(egui::Id::new("team_git_undo_window"))
        .resizable(false)
        .collapsible(false)
        .default_width(420.0)
        .show(ctx, |ui| {
            caption(
                ui,
                palette,
                "Local changes made after the last update will be lost.",
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if primary_button(ui, palette, icon::ARROW_COUNTER_CLOCKWISE, "Undo", true).clicked()
                {
                    is_undo_requested = true;
                }
                if secondary_button(ui, palette, icon::X, "Cancel", true).clicked() {
                    is_cancelled = true;
                }
            });
        });

    if is_cancelled {
        form.open = false;
    }

    if is_undo_requested {
        submit_undo(&mut form, state);
    }

    ctx.data_mut(|data| data.insert_temp(undo_form_id(), form));
}

fn submit_undo(form: &mut UndoFormState, state: &mut WorkspaceState) {
    let path = match state.collections.get(form.collection_idx) {
        Some(entry) => team_path(entry).map(Path::to_path_buf),
        None => None,
    };
    let Some(path) = path else {
        form.open = false;
        state.set_toast(ToastTone::Error, "Collection not found");
        return;
    };

    let runner = GitRunner::new(&path);
    form.open = false;

    match undo_last_update(&runner, UndoConfirmation::UserConfirmed) {
        Ok(_) => match read_collection(&path) {
            Ok(collection) => {
                if let Some(entry) = state.collections.get_mut(form.collection_idx) {
                    entry.collection = collection;
                }
                state.set_toast(ToastTone::Success, "Update undone");
            }
            Err(error) => {
                state.set_toast(
                    ToastTone::Error,
                    format!("Could not reload collection: {error}"),
                );
            }
        },
        Err(error) => state.set_toast(ToastTone::Error, guidance(&error)),
    }

    crate::views::team_perms::invalidate_cache(&path);
    refresh_status(&path);
}

fn collect_share_paths(status: &RepoStatus) -> Vec<String> {
    let mut paths: Vec<String> = status.files.iter().map(|file| file.path.clone()).collect();
    paths.sort();
    paths
}

fn token_warning(findings: &[SecretFinding]) -> String {
    findings
        .iter()
        .take(3)
        .map(|finding| {
            format!(
                "Possible token detected in {} ({:?})",
                finding.location, finding.kind
            )
        })
        .collect::<Vec<String>>()
        .join("\n")
}

fn guidance(error: &GitError) -> String {
    match error.kind {
        GitErrorKind::NotInstalled => {
            String::from("Git is not installed. Install Git to use team collections.")
        }
        GitErrorKind::NotRepository => String::from("This folder is not a Git repository."),
        GitErrorKind::Auth => String::from(
            "Git authentication failed. Run gh auth login or configure your Git credentials.",
        ),
        GitErrorKind::Offline => {
            String::from("Offline: changes stay on this device and can be shared later.")
        }
        GitErrorKind::Conflict => {
            String::from("Conflicts detected. Resolve them before sharing.")
        }
        GitErrorKind::Rejected => {
            String::from("The remote rejected the push. Try again after getting updates.")
        }
        GitErrorKind::Other => error.message.clone(),
    }
}

fn share_form_id() -> egui::Id {
    egui::Id::new("team_git_share_form")
}

fn undo_form_id() -> egui::Id {
    egui::Id::new("team_git_undo_form")
}

#[cfg(test)]
mod tests {
    use super::*;
    use cottonapi_core::Collection;
    use cottonapi_team::git::status::{FileState, FileStatus};

    fn team_entry(label: &str) -> (CollectionEntry, PathBuf) {
        let path = std::env::temp_dir().join(format!("cottonapi-team-git-ui-{label}"));
        let entry = CollectionEntry {
            id: format!("team-git-ui-{label}"),
            collection: Collection::new("Team"),
            source_path: Some(path.clone()),
            source_kind: String::from("team"),
        };
        (entry, path)
    }

    fn cache_status(
        path: &Path,
        status: RepoStatus,
        offline: bool,
        last_fetch: Option<Instant>,
        error: Option<String>,
    ) {
        let mut registry = lock_registry();
        registry.insert(
            path.to_path_buf(),
            CachedGit {
                status: Some(status),
                last_fetch,
                offline,
                error,
                fetching: false,
            },
        );
    }

    fn status_with(
        ahead: usize,
        behind: usize,
        files: Vec<FileStatus>,
        has_conflicts: bool,
    ) -> RepoStatus {
        RepoStatus {
            branch: String::from("main"),
            ahead,
            behind,
            files,
            has_conflicts,
        }
    }

    fn git_error(kind: GitErrorKind, message: &str) -> GitError {
        GitError {
            kind,
            args: Vec::new(),
            code: None,
            message: String::from(message),
        }
    }

    #[test]
    fn badge_reports_offline_first() {
        let (entry, path) = team_entry("offline");
        cache_status(
            &path,
            status_with(2, 1, Vec::new(), false),
            true,
            None,
            Some(String::from("offline")),
        );

        assert_eq!(badge_for(&entry).as_deref(), Some("⊘"));
    }

    #[test]
    fn badge_reports_conflicts() {
        let (entry, path) = team_entry("conflicts");
        cache_status(
            &path,
            status_with(1, 1, Vec::new(), true),
            false,
            None,
            None,
        );

        assert_eq!(badge_for(&entry).as_deref(), Some("⚠"));
    }

    #[test]
    fn badge_reports_ahead_and_behind() {
        let (entry, path) = team_entry("ahead-behind");
        cache_status(
            &path,
            status_with(1, 2, Vec::new(), false),
            false,
            None,
            None,
        );

        assert_eq!(badge_for(&entry).as_deref(), Some("↓2 ↑1"));
    }

    #[test]
    fn badge_reports_synced() {
        let (entry, path) = team_entry("synced");
        cache_status(
            &path,
            status_with(0, 0, Vec::new(), false),
            false,
            Some(Instant::now()),
            None,
        );

        assert_eq!(badge_for(&entry).as_deref(), Some("⟳"));
    }

    #[test]
    fn guidance_maps_git_errors() {
        let cases = [
            (
                GitErrorKind::NotInstalled,
                "Git is not installed. Install Git to use team collections.",
            ),
            (
                GitErrorKind::NotRepository,
                "This folder is not a Git repository.",
            ),
            (
                GitErrorKind::Auth,
                "Git authentication failed. Run gh auth login or configure your Git credentials.",
            ),
            (
                GitErrorKind::Offline,
                "Offline: changes stay on this device and can be shared later.",
            ),
            (
                GitErrorKind::Conflict,
                "Conflicts detected. Resolve them before sharing.",
            ),
            (
                GitErrorKind::Rejected,
                "The remote rejected the push. Try again after getting updates.",
            ),
        ];

        for (kind, expected) in cases {
            assert_eq!(guidance(&git_error(kind, "ignored")), expected);
        }

        assert_eq!(
            guidance(&git_error(GitErrorKind::Other, "unexpected failure")),
            "unexpected failure"
        );
    }

    #[test]
    fn token_warning_limits_to_three_lines() {
        let findings: Vec<SecretFinding> = (0..5)
            .map(|index| SecretFinding {
                location: format!("file{index}.req.json"),
                kind: cottonapi_team::scanner::FindingKind::BearerToken,
                preview: String::from("dumm…1236"),
            })
            .collect();

        let warning = token_warning(&findings);

        assert_eq!(warning.lines().count(), 3);
        assert!(warning.contains("Possible token detected in file0.req.json (BearerToken)"));
    }

    #[test]
    fn share_paths_include_all_changed_files() {
        let status = status_with(
            0,
            0,
            vec![
                FileStatus {
                    path: String::from("zebra.req.json"),
                    state: FileState::Modified,
                },
                FileStatus {
                    path: String::from("alpha.req.json"),
                    state: FileState::New,
                },
                FileStatus {
                    path: String::from("middle.req.json"),
                    state: FileState::Deleted,
                },
            ],
            false,
        );

        assert_eq!(
            collect_share_paths(&status),
            vec![
                String::from("alpha.req.json"),
                String::from("middle.req.json"),
                String::from("zebra.req.json"),
            ]
        );
    }
}

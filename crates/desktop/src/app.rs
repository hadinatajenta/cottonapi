use std::path::{Path, PathBuf};
use std::time::Duration;

use cottonapi_core::{Collection, Item, Request};
use cottonapi_engine::{RunOptions, StreamEvent};
use cottonapi_import::SourceKind;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
};

use crate::collection_merge::{merge_collection, MergeReport};
use crate::contract_map;
use crate::runner::{EngineRunner, InFlightRequest, InFlightRun};
use crate::state::{
    format_bytes, sanitize_filename, sync_path_params_from_url, sync_query_to_url, AppTheme,
    ImportTab, LiveStreamState, OpenTab, PromptAction, PromptModalState, RequestTab,
    RequestTabState, SplitOrientation, ToastTone, WorkspaceState,
};
use crate::storage::{apply_persisted, default_workspace_path, load_workspace, save_workspace};
use crate::theme::{
    apply_theme, install_fonts, method_color, AppThemeExt, Palette, RADIUS_CARD, RADIUS_CONTROL,
};
use crate::ui_kit::{
    caption, document_tab, ghost_button, icon, icon_button, paint_dot_grid, pill, primary_button,
    secondary_button, short_method_tag, toast_banner, toolbar_divider,
};
use crate::views::{self, UiAction};
use crate::LaunchConfig;

const TOP_BAR_HEIGHT: f32 = 38.0;
const SPLITTER_THICKNESS: f32 = 10.0;
const TOAST_TTL: Duration = Duration::from_secs(4);

pub struct CottonApiApp {
    pub state: WorkspaceState,
    runner: Option<EngineRunner>,
    in_flight_requests: Vec<InFlightRequest>,
    in_flight_run: Option<InFlightRun>,
    request_gen: u64,
    applied_theme: Option<AppTheme>,
    smoke_mode: bool,
    smoke_frames: u8,
    smoke_summary: Option<String>,
    screenshot_path: Option<PathBuf>,
    screenshot_requested: bool,
    screenshot_frames: u8,
    workspace_load_failed: bool,
}

impl CottonApiApp {
    pub fn new(cc: &eframe::CreationContext<'_>, cfg: LaunchConfig) -> Self {
        install_fonts(&cc.egui_ctx);

        let is_headless_exit = cfg.smoke || cfg.screenshot_path.is_some();
        let mut state = WorkspaceState::new();
        let mut workspace_load_failed = false;
        let ws_path = default_workspace_path();
        if (!is_headless_exit || cfg.open_path.is_none()) && ws_path.is_file() {
            match load_workspace(&ws_path) {
                Ok(persisted) => {
                    apply_persisted(&mut state, persisted);
                    views::team_convert::reload_team_collections_from_disk(&mut state);
                }
                Err(err) => {
                    eprintln!("cottonapi-desktop: failed to load workspace: {err}");
                    state.set_toast(ToastTone::Error, format!("Workspace load failed: {err}"));
                    workspace_load_failed = true;
                }
            }
        }

        let mut smoke_summary = None;
        if let Some(path) = cfg.open_path {
            match import_or_discover_path(&mut state, &path) {
                Ok((name, count, source)) => {
                    smoke_summary = Some(format!(
                        "collection={name} requests={count} source={source}"
                    ));
                }
                Err(err) => {
                    state.set_toast(ToastTone::Error, err);
                    smoke_summary = Some(String::from("collection=none requests=0 source=error"));
                }
            }
        } else if cfg.smoke {
            smoke_summary = Some(format!(
                "collections={} requests={} envs={} source=workspace",
                state.collections.len(),
                state.total_request_count(),
                state.all_environment_names().len()
            ));
        }

        if state.tabs.is_empty() && !state.collections.is_empty() {
            if let Some(first_ref) = state.first_request_ref(0) {
                state.open_request_tab(first_ref);
            }
        }

        if let Some(theme_arg) = cfg.initial_theme.as_deref() {
            match theme_arg.to_ascii_lowercase().as_str() {
                "dark" => state.theme = AppTheme::Dark,
                "light" => state.theme = AppTheme::Light,
                _ => {}
            }
        }
        if let Some(split_arg) = cfg.initial_split.as_deref() {
            match split_arg.to_ascii_lowercase().as_str() {
                "bottom" | "vertical" => state.split = SplitOrientation::Vertical,
                "right" | "horizontal" => state.split = SplitOrientation::Horizontal,
                _ => {}
            }
        }
        if let Some(tab_arg) = cfg.initial_tab.as_deref() {
            match tab_arg.to_ascii_lowercase().as_str() {
                "env" => {
                    state.sidebar_section = crate::state::SidebarSection::Environments;
                    if let Some(first_env) = state.all_environment_names().first().cloned() {
                        state.open_env_tab(None, &first_env);
                    }
                }
                "collection-script" => {
                    if !state.collections.is_empty() {
                        state.open_collection_tab(0, crate::state::CollectionSectionTab::Script);
                    }
                }
                "contracts" | "collection-contracts" => {
                    if !state.collections.is_empty() {
                        state.open_collection_tab(0, crate::state::CollectionSectionTab::Contracts);
                    }
                }
                other => {
                    if let Some(req_tab) = state.active_request_tab_mut() {
                        req_tab.active_req_tab = match other {
                            "headers" => RequestTab::Headers,
                            "body" => RequestTab::Body,
                            "auth" => RequestTab::Auth,
                            "script" => RequestTab::Script,
                            "assertions" => RequestTab::Assertions,
                            "docs" => RequestTab::Docs,
                            _ => RequestTab::Params,
                        };
                    }
                }
            }
        }

        if cfg.demo_error {
            if let Some(req_tab) = state.active_request_tab_mut() {
                req_tab.response = None;
                req_tab.live_stream = Some(LiveStreamState {
                    error: Some(String::from(
                        "error sending request for url (http://localhost:9090/public/ping)",
                    )),
                    ..LiveStreamState::default()
                });
            }
        }

        let theme = state.theme;
        apply_theme(theme, &cc.egui_ctx);

        Self {
            state,
            runner: EngineRunner::new().ok(),
            in_flight_requests: Vec::new(),
            in_flight_run: None,
            request_gen: 0,
            applied_theme: Some(theme),
            smoke_mode: cfg.smoke,
            smoke_frames: 0,
            smoke_summary,
            screenshot_path: cfg.screenshot_path,
            screenshot_requested: false,
            screenshot_frames: 0,
            workspace_load_failed,
        }
    }

    #[cfg(test)]
    pub(crate) fn new_for_test(ctx: &egui::Context) -> Self {
        install_fonts(ctx);
        let state = WorkspaceState::new();
        apply_theme(state.theme, ctx);
        Self {
            state,
            runner: None,
            in_flight_requests: Vec::new(),
            in_flight_run: None,
            request_gen: 0,
            applied_theme: Some(AppTheme::Light),
            smoke_mode: false,
            smoke_frames: 0,
            smoke_summary: None,
            screenshot_path: None,
            screenshot_requested: false,
            screenshot_frames: 0,
            workspace_load_failed: false,
        }
    }

    fn sync_theme(&mut self, ctx: &egui::Context) {
        if self.applied_theme != Some(self.state.theme) {
            self.state.theme.apply(ctx);
            self.applied_theme = Some(self.state.theme);
        }
    }

    fn poll_in_flight(&mut self, ctx: &egui::Context) {
        let mut completed_indices = Vec::new();
        let mut recorded_history: Vec<(Request, Option<cottonapi_engine::ResponseData>)> =
            Vec::new();
        let mut collected_env_updates = Vec::new();

        for (idx, inflight) in self.in_flight_requests.iter().enumerate() {
            let mut finished = false;
            while let Ok(event) = inflight.rx.try_recv() {
                let Some(tab) = find_request_tab_mut(&mut self.state, inflight.tab_id) else {
                    continue;
                };
                if tab.in_flight_gen != Some(inflight.gen) {
                    continue;
                }
                match event {
                    StreamEvent::Started { .. } => {
                        tab.live_stream = Some(LiveStreamState::default());
                    }
                    StreamEvent::Headers {
                        status,
                        status_text,
                        http_version,
                        headers,
                        is_sse,
                        ttfb_ms,
                        ..
                    } => {
                        let live = tab.live_stream.get_or_insert_with(Default::default);
                        live.status = Some(status);
                        live.status_text = status_text;
                        live.http_version = http_version;
                        live.headers = headers;
                        live.is_sse = is_sse;
                        live.ttfb_ms = ttfb_ms;
                        if is_sse {
                            tab.active_resp_tab = crate::state::ResponseTab::Stream;
                        }
                    }
                    StreamEvent::Chunk { bytes, total_bytes } => {
                        let live = tab.live_stream.get_or_insert_with(Default::default);
                        live.total_bytes = total_bytes;
                        live.body_bytes.extend_from_slice(&bytes);
                    }
                    StreamEvent::SseEvent(ev) => {
                        let live = tab.live_stream.get_or_insert_with(Default::default);
                        live.is_sse = true;
                        live.sse_events.push(ev);
                    }
                    StreamEvent::Completed(resp) => {
                        let resp_val = *resp;
                        if !resp_val.env_updates.is_empty() {
                            collected_env_updates.push(resp_val.env_updates.clone());
                        }
                        recorded_history.push((tab.request.clone(), Some(resp_val.clone())));
                        tab.response = Some(resp_val);
                        tab.live_stream = None;
                        tab.in_flight_gen = None;
                        finished = true;
                    }
                    StreamEvent::Cancelled => {
                        let live = tab.live_stream.get_or_insert_with(Default::default);
                        live.cancelled = true;
                        tab.in_flight_gen = None;
                        finished = true;
                    }
                    StreamEvent::Error(err) => {
                        recorded_history.push((tab.request.clone(), None));
                        let live = tab.live_stream.get_or_insert_with(Default::default);
                        live.error = Some(err);
                        tab.in_flight_gen = None;
                        finished = true;
                    }
                }
            }
            if finished {
                completed_indices.push(idx);
            }
        }

        for idx in completed_indices.into_iter().rev() {
            self.in_flight_requests.remove(idx);
        }

        let mut total_env_updates = 0usize;
        for updates in collected_env_updates {
            total_env_updates += self.state.apply_env_updates(&updates);
        }
        if total_env_updates > 0 {
            self.state.set_toast(
                ToastTone::Info,
                format!("Updated {total_env_updates} env variable(s) from script"),
            );
            self.persist_workspace();
        }

        for (req, resp) in recorded_history {
            self.state.record_history(&req, resp.as_ref());
            let _ = save_workspace(&self.state, &default_workspace_path());
        }

        if let Some(run) = &self.in_flight_run {
            if let Ok(result) = run.rx.try_recv() {
                self.state.runner_modal.is_running = false;
                match result {
                    Ok(report) => {
                        self.state.runner_modal.report = Some(report);
                        self.state.runner_modal.error = None;
                    }
                    Err(err) => {
                        self.state.runner_modal.error = Some(err);
                    }
                }
                self.in_flight_run = None;
            }
        }

        if !self.in_flight_requests.is_empty() || self.in_flight_run.is_some() {
            ctx.request_repaint_after(Duration::from_millis(32));
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context, actions: &mut Vec<UiAction>) {
        if self.state.prompt_modal.is_some() {
            return;
        }
        if !ctx.wants_keyboard_input()
            && !self.state.import_modal.open
            && !self.state.code_modal.open
        {
            if let Some(pasted_curl) = ctx.input_mut(|i| views::take_pasted_curl(&mut i.events)) {
                let reuse_empty_scratch = self.state.active_request_tab().is_some_and(|tab| {
                    let url = tab.request.url.trim();
                    tab.source.is_none()
                        && (url.is_empty() || url == "https://" || url == "http://")
                        && tab.request.headers.is_empty()
                        && tab.request.body.is_empty()
                });
                if reuse_empty_scratch {
                    actions.push(UiAction::ApplyCurlToActiveTab(pasted_curl));
                } else {
                    actions.push(UiAction::ImportCurl(pasted_curl));
                }
            }
        }
        ctx.input(|i| {
            let cmd = i.modifiers.command;
            if cmd && i.key_pressed(egui::Key::Enter) {
                actions.push(UiAction::SendActiveRequest);
            }
            if cmd && i.key_pressed(egui::Key::S) {
                actions.push(UiAction::SaveActiveTab);
            }
            if cmd && i.key_pressed(egui::Key::N) {
                self.state.new_scratch_tab();
            }
            if cmd && i.key_pressed(egui::Key::W) {
                if let Some(idx) = self.state.active_tab {
                    self.state.close_tab(idx);
                }
            }
            if cmd && i.key_pressed(egui::Key::I) {
                actions.push(UiAction::OpenImportModal(ImportTab::Files));
            }
            if cmd && i.key_pressed(egui::Key::B) {
                self.state.sidebar_visible = !self.state.sidebar_visible;
            }
        });
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context, actions: &mut Vec<UiAction>) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            if let Some(path) = file.path {
                actions.push(UiAction::ImportPath(path));
            }
        }
    }

    fn persist_workspace(&mut self) {
        views::team_convert::sync_all_team_collections(&mut self.state);
        let _ = save_workspace(&self.state, &default_workspace_path());
    }

    fn process_actions(&mut self, ctx: &egui::Context, actions: Vec<UiAction>) {
        for action in actions {
            match action {
                UiAction::SendActiveRequest => self.send_active_request(ctx),
                UiAction::CancelActiveRequest => self.cancel_active_request(),
                UiAction::SaveActiveTab => {
                    if self.state.save_active_tab() {
                        self.state.set_toast(ToastTone::Success, "Saved request");
                        self.persist_workspace();
                    }
                }
                UiAction::RenameActiveRequest { name, persist } => {
                    self.state.sync_active_request_name(&name);
                    if persist {
                        self.persist_workspace();
                    }
                }
                UiAction::OpenCodeModal => {
                    if let Some(tab) = self.state.active_request_tab() {
                        self.state.code_modal.curl_command = cottonapi_import::to_curl(&tab.request);
                        self.state.code_modal.open = true;
                    }
                }
                UiAction::CopyText { text, notice } => {
                    if !text.is_empty() {
                        ctx.copy_text(text);
                    }
                    self.state.set_toast(ToastTone::Info, notice);
                }
                UiAction::OpenImportModal(tab) => {
                    self.state.import_modal.open = true;
                    self.state.import_modal.tab = tab;
                    self.state.import_modal.error = None;
                }
                UiAction::ImportPath(path) => {
                    match import_or_discover_path(&mut self.state, &path) {
                        Ok((name, count, _source)) => {
                            self.state.import_modal.open = false;
                            self.state.import_modal.error = None;
                            self.state.set_toast(
                                ToastTone::Success,
                                format!("Imported `{name}` ({count} requests)"),
                            );
                            let _ = save_workspace(&self.state, &default_workspace_path());
                        }
                        Err(err) => {
                            self.state.import_modal.error = Some(err.clone());
                            self.state.set_toast(ToastTone::Error, err);
                        }
                    }
                }
                UiAction::ImportCurl(raw) => match cottonapi_import::parse_curl(&raw) {
                    Ok(mut req) => {
                        sync_query_to_url(&mut req);
                        sync_path_params_from_url(&mut req);
                        let summary = format!("{} {}", req.method.as_str(), req.url);
                        let has_body = !req.body.is_empty();
                        self.state.open_imported_request(req);
                        if has_body {
                            if let Some(tab) = self.state.active_request_tab_mut() {
                                tab.active_req_tab = RequestTab::Body;
                            }
                        }
                        self.state.import_modal.open = false;
                        self.state.import_modal.error = None;
                        self.state.import_modal.curl_input.clear();
                        self.state.set_toast(
                            ToastTone::Success,
                            format!("Imported cURL ({summary})"),
                        );
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        if self.state.import_modal.open {
                            self.state.import_modal.error = Some(msg);
                        } else {
                            self.state
                                .set_toast(ToastTone::Error, format!("Invalid cURL: {msg}"));
                        }
                    }
                },
                UiAction::ApplyCurlToActiveTab(raw) => match cottonapi_import::parse_curl(&raw) {
                    Ok(mut parsed) => {
                        sync_query_to_url(&mut parsed);
                        sync_path_params_from_url(&mut parsed);
                        let summary = format!("{} {}", parsed.method.as_str(), parsed.url);
                        if let Some(tab) = self.state.active_request_tab_mut() {
                            apply_parsed_curl_to_tab(tab, parsed);
                        } else {
                            let has_body = !parsed.body.is_empty();
                            self.state.open_imported_request(parsed);
                            if has_body {
                                if let Some(tab) = self.state.active_request_tab_mut() {
                                    tab.active_req_tab = RequestTab::Body;
                                }
                            }
                        }
                        self.state.set_toast(
                            ToastTone::Success,
                            format!("Imported cURL ({summary})"),
                        );
                    }
                    Err(err) => {
                        self.state
                            .set_toast(ToastTone::Error, format!("Invalid cURL: {err}"));
                    }
                },
                UiAction::ScanRepo(path) => match cottonapi_discovery::discover(&path) {
                    Ok(output) => {
                        let count = output.collection.request_count();
                        let name = output.collection.name.clone();
                        let col_idx =
                            self.state
                                .add_collection(output.collection, Some(path), "repo_scan");
                        if let Some(first) = self.state.first_request_ref(col_idx) {
                            self.state.open_request_tab(first);
                        }
                        self.state.import_modal.open = false;
                        self.state.import_modal.error = None;
                        self.state.set_toast(
                            ToastTone::Success,
                            format!("Discovered {count} endpoints in `{name}`"),
                        );
                        let _ = save_workspace(&self.state, &default_workspace_path());
                    }
                    Err(err) => {
                        self.state.import_modal.error = Some(err.to_string());
                    }
                },
                UiAction::ExportCollectionHar(col_idx) => {
                    if let Some(entry) = self.state.collections.get(col_idx) {
                        match cottonapi_import::export_har(&entry.collection) {
                            Ok(har_json) => {
                                let filename = format!("{}.har", sanitize_filename(&entry.collection.name));
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_file_name(&filename)
                                    .save_file()
                                {
                                    match std::fs::write(&path, har_json) {
                                        Ok(()) => self.state.set_toast(
                                            ToastTone::Success,
                                            format!("Exported HAR to {}", path.display()),
                                        ),
                                        Err(err) => self
                                            .state
                                            .set_toast(ToastTone::Error, format!("Export failed: {err}")),
                                    }
                                }
                            }
                            Err(err) => self
                                .state
                                .set_toast(ToastTone::Error, format!("HAR export failed: {err}")),
                        }
                    }
                }
                UiAction::ExportCollectionJson(col_idx) => {
                    if let Some(entry) = self.state.collections.get(col_idx) {
                        match serde_json::to_string_pretty(&entry.collection) {
                            Ok(json) => {
                                let filename =
                                    format!("{}.cottonapi.json", sanitize_filename(&entry.collection.name));
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_file_name(&filename)
                                    .save_file()
                                {
                                    match std::fs::write(&path, json) {
                                        Ok(()) => self.state.set_toast(
                                            ToastTone::Success,
                                            format!("Exported JSON to {}", path.display()),
                                        ),
                                        Err(err) => self
                                            .state
                                            .set_toast(ToastTone::Error, format!("Export failed: {err}")),
                                    }
                                }
                            }
                            Err(err) => self
                                .state
                                .set_toast(ToastTone::Error, format!("JSON export failed: {err}")),
                        }
                    }
                }
                UiAction::ConvertToTeamCollection(col_idx) => {
                    let converted = self
                        .state
                        .collections
                        .get_mut(col_idx)
                        .and_then(views::team_convert::pick_and_convert);
                    match converted {
                        Some(Ok(message)) => {
                            self.state.set_toast(ToastTone::Success, message);
                            let _ = save_workspace(&self.state, &default_workspace_path());
                        }
                        Some(Err(message)) => self.state.set_toast(ToastTone::Error, message),
                        None => {}
                    }
                }
                UiAction::GenerateContract {
                    collection_idx,
                    schema_paths,
                    mapping_path,
                    report_dir,
                    binary_path,
                } => {
                    let generated = self.state.collections.get(collection_idx).map(|entry| {
                        contract_map::generate(
                            entry,
                            &schema_paths,
                            mapping_path.as_deref(),
                            report_dir.as_deref(),
                            binary_path.as_deref(),
                        )
                    });
                    match generated {
                        Some(Ok(graph)) => {
                            let summary = &graph.summary;
                            let message = format!(
                                "Generated contract graph: {} mapped, {} unmapped, {} findings",
                                summary.mapped, summary.unmapped, summary.findings
                            );
                            self.state.contracts_cache.insert(collection_idx, graph);
                            if let Some(ui_state) =
                                self.state.contracts_ui.get_mut(&collection_idx)
                            {
                                ui_state.error = None;
                                ui_state.show_setup = false;
                            }
                            self.state.set_toast(ToastTone::Success, message);
                            let _ = save_workspace(&self.state, &default_workspace_path());
                        }
                        Some(Err(err)) => {
                            if let Some(ui_state) =
                                self.state.contracts_ui.get_mut(&collection_idx)
                            {
                                ui_state.error = Some(err.clone());
                                ui_state.show_setup = true;
                            }
                            self.state.set_toast(
                                ToastTone::Error,
                                format!(
                                    "Contract generation failed: {}",
                                    contract_map::truncate_text(&err, 140)
                                ),
                            );
                        }
                        None => self
                            .state
                            .set_toast(ToastTone::Error, "Collection no longer exists"),
                    }
                }
                UiAction::RescanCollection(col_idx) => {
                    let source = self.state.collections.get(col_idx).and_then(|entry| {
                        entry
                            .source_path
                            .clone()
                            .map(|path| (path, entry.source_kind.clone()))
                    });
                    if let Some((path, kind)) = source {
                        match refresh_collection_source(&kind, &path) {
                            Ok(col) => {
                                let (count, report) =
                                    if let Some(slot) = self.state.collections.get_mut(col_idx) {
                                        let (merged, report) =
                                            merge_collection(&slot.collection, col);
                                        let count = merged.request_count();
                                        slot.collection = merged;
                                        (count, report)
                                    } else {
                                        (col.request_count(), MergeReport::default())
                                    };
                                let suffix = preserved_suffix(&report);
                                self.state.set_toast(
                                    ToastTone::Success,
                                    format!("Rescanned collection ({count} requests{suffix})"),
                                );
                                let _ = save_workspace(&self.state, &default_workspace_path());
                            }
                            Err(err) => self
                                .state
                                .set_toast(ToastTone::Error, format!("Rescan failed: {err}")),
                        }
                    }
                }
                UiAction::RescanAllCollections => {
                    let summary = rescan_sourced_collections(&mut self.state);
                    if summary.collections == 0 && summary.failures == 0 {
                        self.state
                            .set_toast(ToastTone::Info, "No sourced collections to rescan");
                    } else {
                        let total = summary.collections + summary.failures;
                        let tone = if summary.failures == 0 {
                            ToastTone::Success
                        } else {
                            ToastTone::Error
                        };
                        let suffix = if summary.preserved > 0 {
                            format!(", {} preserved", summary.preserved)
                        } else {
                            String::new()
                        };
                        self.state.set_toast(
                            tone,
                            format!(
                                "Rescanned {}/{} collection(s) ({} requests{suffix})",
                                summary.collections, total, summary.requests
                            ),
                        );
                        if summary.collections > 0 {
                            let _ = save_workspace(&self.state, &default_workspace_path());
                        }
                    }
                }
                UiAction::RunCollection(col_idx) => {
                    self.state.runner_modal.collection_idx = col_idx;
                    self.state.runner_modal.open = true;
                }
                UiAction::RevealInFinder(path) => {
                    #[cfg(target_os = "macos")]
                    if let Err(err) = std::process::Command::new("open").arg("-R").arg(&path).spawn()
                    {
                        self.state.set_toast(
                            ToastTone::Error,
                            format!("Could not reveal in Finder: {err}"),
                        );
                    }
                    #[cfg(not(target_os = "macos"))]
                    {
                        let _ = path;
                    }
                }
                UiAction::StartCollectionRun => self.start_collection_run(ctx),
                UiAction::PersistWorkspace => {
                    self.persist_workspace();
                }
            }
        }
    }

    fn send_active_request(&mut self, ctx: &egui::Context) {
        let Some(runner) = &self.runner else {
            self.state
                .set_toast(ToastTone::Error, "HTTP engine is not available");
            return;
        };

        let (tab_id, req, exec_ctx) = {
            let Some(tab) = self.state.active_request_tab() else {
                return;
            };
            if tab.request.url.trim().is_empty() {
                self.state
                    .set_toast(ToastTone::Warning, "Enter a request URL before sending");
                return;
            }
            let (req, exec_ctx) =
                match views::team_secrets::request_and_context_for_tab(&self.state, tab) {
                    Ok(result) => result,
                    Err(error) => {
                        self.state.set_toast(ToastTone::Error, error);
                        return;
                    }
                };
            (tab.id, req, exec_ctx)
        };

        self.request_gen += 1;
        let gen = self.request_gen;
        if let Some(tab) = find_request_tab_mut(&mut self.state, tab_id) {
            tab.in_flight_gen = Some(gen);
            tab.live_stream = Some(LiveStreamState::default());
        }

        let inflight = runner.start_request(tab_id, gen, req, exec_ctx, ctx.clone());
        self.in_flight_requests.push(inflight);
    }

    fn cancel_active_request(&mut self) {
        let Some(tab) = self.state.active_request_tab() else {
            return;
        };
        let tab_id = tab.id;
        for inflight in &self.in_flight_requests {
            if inflight.tab_id == tab_id {
                inflight.cancel();
            }
        }
    }

    fn start_collection_run(&mut self, ctx: &egui::Context) {
        let Some(runner) = &self.runner else {
            self.state.runner_modal.error = Some(String::from("HTTP engine unavailable"));
            return;
        };
        let Some(entry) = self
            .state
            .collections
            .get(self.state.runner_modal.collection_idx)
        else {
            return;
        };
        let collection =
            match views::team_secrets::collection_for_run(entry, self.state.active_env.as_deref()) {
                Ok(collection) => collection,
                Err(error) => {
                    self.state.runner_modal.error = Some(error);
                    return;
                }
            };
        let filter = self.state.runner_modal.filter.trim();
        let options = RunOptions {
            filter: (!filter.is_empty()).then(|| filter.to_string()),
            bail_on_error: self.state.runner_modal.bail_on_error,
            timeout_ms: None,
        };
        self.state.runner_modal.is_running = true;
        self.state.runner_modal.report = None;
        self.state.runner_modal.error = None;
        let run = runner.start_collection_run(
            collection,
            self.state.active_env.clone(),
            options,
            ctx.clone(),
        );
        self.in_flight_run = Some(run);
    }

    fn render_top_bar(&mut self, ctx: &egui::Context, palette: Palette, actions: &mut Vec<UiAction>) {
        egui::TopBottomPanel::top("top_toolbar")
            .exact_height(TOP_BAR_HEIGHT)
            .frame(
                egui::Frame::new()
                    .fill(palette.bg_card)
                    .stroke(Stroke::NONE)
                    .inner_margin(Margin::symmetric(10, 5)),
            )
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().hline(
                    rect.x_range(),
                    rect.bottom(),
                    Stroke::new(1.0, palette.divider),
                );

                ui.horizontal_centered(|ui| {
                    if cfg!(target_os = "macos") {
                        ui.add_space(76.0);
                    }

                    if icon_button(
                        ui,
                        palette,
                        icon::SIDEBAR_SIMPLE,
                        "Toggle Sidebar (⌘B)",
                    )
                    .clicked()
                    {
                        self.state.sidebar_visible = !self.state.sidebar_visible;
                    }

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        pill(ui, "CottonAPI", palette.accent);
                    });

                    toolbar_divider(ui, palette);

                    self.render_workspace_switcher(ui, palette, actions);

                    toolbar_divider(ui, palette);

                    if ghost_button(ui, palette, icon::UPLOAD_SIMPLE, "Import", true)
                        .on_hover_text("Import Collection or Request (⌘I)")
                        .clicked()
                    {
                        actions.push(UiAction::OpenImportModal(ImportTab::Files));
                    }

                    if ghost_button(ui, palette, icon::PLUS, "New", true)
                        .on_hover_text("New Request Tab (⌘N)")
                        .clicked()
                    {
                        self.state.new_scratch_tab();
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (theme_glyph, theme_tip) = match self.state.theme {
                            AppTheme::Light => (icon::MOON, "Switch to Dark Theme"),
                            AppTheme::Dark => (icon::SUN, "Switch to Light Theme"),
                        };
                        if icon_button(ui, palette, theme_glyph, theme_tip).clicked() {
                            self.state.theme = self.state.theme.toggled();
                            actions.push(UiAction::PersistWorkspace);
                        }

                        let (split_glyph, split_tip) = match self.state.split {
                            SplitOrientation::Horizontal => {
                                (icon::ROWS, "Switch to Vertical Split")
                            }
                            SplitOrientation::Vertical => {
                                (icon::COLUMNS, "Switch to Horizontal Split")
                            }
                        };
                        if icon_button(ui, palette, split_glyph, split_tip).clicked() {
                            self.state.split = self.state.split.toggled();
                            actions.push(UiAction::PersistWorkspace);
                        }

                        toolbar_divider(ui, palette);

                        let peek_resp = icon_button(
                            ui,
                            palette,
                            icon::EYE,
                            "Inspect Active Environment Variables",
                        );
                        let peek_id = ui.make_persistent_id("env_quick_peek");
                        if peek_resp.clicked() {
                            ui.memory_mut(|m| m.toggle_popup(peek_id));
                        }
                        egui::popup_below_widget(
                            ui,
                            peek_id,
                            &peek_resp,
                            egui::PopupCloseBehavior::CloseOnClickOutside,
                            |ui| {
                                ui.set_min_width(260.0);
                                let vars = self.state.active_env_variables();
                                ui.label(
                                    RichText::new(
                                        self.state
                                            .active_env
                                            .as_deref()
                                            .unwrap_or("No Active Environment"),
                                    )
                                    .size(12.5)
                                    .strong()
                                    .color(palette.text_primary),
                                );
                                ui.add_space(4.0);
                                if vars.is_empty() {
                                    caption(ui, palette, "No variables defined.");
                                } else {
                                    for var in vars.iter().take(12) {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(&var.name)
                                                    .monospace()
                                                    .size(11.5)
                                                    .color(palette.accent),
                                            );
                                            let val = if var.secret {
                                                "••••••••"
                                            } else {
                                                var.value.as_str()
                                            };
                                            caption(ui, palette, val);
                                        });
                                    }
                                }
                            },
                        );

                        let env_names = self.state.all_environment_names();
                        let active_label = self
                            .state
                            .active_env
                            .as_deref()
                            .unwrap_or("No Environment");
                        egui::ComboBox::from_id_salt("top_env_selector")
                            .width(150.0)
                            .selected_text(active_label)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(
                                        self.state.active_env.is_none(),
                                        "No Environment",
                                    )
                                    .clicked()
                                {
                                    self.state.active_env = None;
                                    actions.push(UiAction::PersistWorkspace);
                                }
                                for name in env_names {
                                    let selected =
                                        self.state.active_env.as_deref() == Some(name.as_str());
                                    if ui.selectable_label(selected, &name).clicked() {
                                        self.state.active_env = Some(name);
                                        actions.push(UiAction::PersistWorkspace);
                                    }
                                }
                            });
                    });
                });
            });
    }

    fn render_workspace_switcher(
        &mut self,
        ui: &mut Ui,
        palette: Palette,
        actions: &mut Vec<UiAction>,
    ) {
        self.state.ensure_default_workspace();
        let active_name = self.state.active_workspace_name().to_string();
        let ws_id = ui.make_persistent_id("top_workspace_switcher");
        let is_open = ui.memory(|m| m.is_popup_open(ws_id));

        let btn_resp = egui::Frame::new()
            .fill(if is_open {
                palette.bg_hover
            } else {
                palette.bg_surface
            })
            .stroke(Stroke::new(
                1.0,
                if is_open {
                    palette.accent
                } else {
                    palette.border
                },
            ))
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(Margin::symmetric(8, 3))
            .show(ui, |ui| {
                ui.set_max_width(176.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.label(
                        RichText::new(icon::STACK)
                            .size(13.0)
                            .color(palette.accent),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(&active_name)
                                .size(12.0)
                                .strong()
                                .color(palette.text_primary),
                        )
                        .truncate()
                        .selectable(false),
                    );
                    ui.label(
                        RichText::new(icon::CARET_DOWN)
                            .size(11.0)
                            .color(palette.text_muted),
                    );
                });
            })
            .response
            .interact(Sense::click())
            .on_hover_text("Switch or Manage Workspaces")
            .on_hover_cursor(egui::CursorIcon::PointingHand);

        if btn_resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(ws_id));
        }

        let ws_rows: Vec<(usize, String, usize)> = self
            .state
            .workspaces
            .iter()
            .enumerate()
            .map(|(idx, ws)| (idx, ws.name.clone(), self.state.workspace_collection_count(idx)))
            .collect();
        let ws_total = ws_rows.len();
        let active_ws_idx = self.state.active_workspace_idx;

        let mut switch_to: Option<usize> = None;
        let mut rename_ws: Option<(usize, String)> = None;
        let mut delete_ws: Option<(usize, String)> = None;
        let mut create_new_ws = false;

        egui::popup_below_widget(
            ui,
            ws_id,
            &btn_resp,
            egui::PopupCloseBehavior::CloseOnClickOutside,
            |ui| {
                ui.set_min_width(256.0);
                ui.spacing_mut().item_spacing.y = 3.0;
                caption(ui, palette, "WORKSPACES");

                for (idx, name, col_count) in &ws_rows {
                    let is_active = *idx == active_ws_idx;
                    egui::Sides::new().height(26.0).spacing(6.0).show(
                        ui,
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let check_glyph = if is_active { icon::CHECK } else { " " };
                            let label_resp = ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(format!("{check_glyph}  {name}"))
                                            .size(12.5)
                                            .color(if is_active {
                                                palette.accent
                                            } else {
                                                palette.text_primary
                                            }),
                                    )
                                    .fill(if is_active {
                                        palette.accent_soft
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(4))
                                    .min_size(egui::vec2(142.0, 24.0)),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if label_resp.clicked() {
                                switch_to = Some(*idx);
                                ui.memory_mut(|m| m.close_popup());
                            }
                            pill(ui, &col_count.to_string(), palette.text_muted);
                        },
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if ws_total > 1
                                && icon_button(ui, palette, icon::TRASH, "Delete Workspace")
                                    .clicked()
                            {
                                delete_ws = Some((*idx, name.clone()));
                                ui.memory_mut(|m| m.close_popup());
                            }
                            if icon_button(ui, palette, icon::PENCIL_SIMPLE, "Rename Workspace")
                                .clicked()
                            {
                                rename_ws = Some((*idx, name.clone()));
                                ui.memory_mut(|m| m.close_popup());
                            }
                        },
                    );
                }

                ui.separator();

                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(format!("{}  New Workspace", icon::PLUS))
                                .size(12.5)
                                .strong()
                                .color(palette.accent),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .min_size(egui::vec2(ui.available_width(), 26.0)),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    create_new_ws = true;
                    ui.memory_mut(|m| m.close_popup());
                }
            },
        );

        if let Some(idx) = switch_to {
            self.state.switch_workspace(idx);
            let name = self.state.active_workspace_name().to_string();
            self.state
                .set_toast(ToastTone::Info, format!("Switched to `{name}`"));
            actions.push(UiAction::PersistWorkspace);
        }
        if let Some((idx, name)) = rename_ws {
            self.state.prompt_modal = Some(PromptModalState::new(
                PromptAction::RenameWorkspace { workspace_idx: idx },
                "Rename Workspace",
                name,
            ));
        }
        if let Some((idx, name)) = delete_ws {
            if self.state.delete_workspace(idx) {
                self.state
                    .set_toast(ToastTone::Info, format!("Deleted workspace `{name}`"));
                actions.push(UiAction::PersistWorkspace);
            }
        }
        if create_new_ws {
            self.state.prompt_modal = Some(PromptModalState::new(
                PromptAction::NewWorkspace,
                "New Workspace",
                "",
            ));
        }
    }

    fn render_workspace_body(
        &mut self,
        ctx: &egui::Context,
        palette: Palette,
        actions: &mut Vec<UiAction>,
    ) {
        let is_dark = self.state.theme == AppTheme::Dark;

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(palette.bg_backdrop)
                    .inner_margin(Margin::same(8)),
            )
            .show(ctx, |ui| {
                self.render_document_tab_strip(ui, palette);

                let card_rect = ui.available_rect_before_wrap();
                egui::Frame::new()
                    .fill(palette.bg_card)
                    .stroke(Stroke::new(1.0, palette.border))
                    .corner_radius(CornerRadius {
                        nw: 0,
                        ne: RADIUS_CARD,
                        sw: RADIUS_CARD,
                        se: RADIUS_CARD,
                    })
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_min_size(egui::vec2(
                            (card_rect.width() - 26.0).max(0.0),
                            (card_rect.height() - 26.0).max(0.0),
                        ));

                        let Some(active_idx) = self.state.active_tab else {
                            self.render_welcome_canvas(ui, palette, actions);
                            return;
                        };
                        if active_idx >= self.state.tabs.len() {
                            self.render_welcome_canvas(ui, palette, actions);
                            return;
                        }

                        match self.state.tabs[active_idx].clone() {
                            OpenTab::Environment(env_tab) => {
                                views::env_editor::render(
                                    ui,
                                    palette,
                                    &mut self.state,
                                    &env_tab,
                                    actions,
                                );
                            }
                            OpenTab::Collection(col_tab) => {
                                views::collection_editor::render(
                                    ui,
                                    palette,
                                    &mut self.state,
                                    &col_tab,
                                    actions,
                                );
                            }
                            OpenTab::Request(_) => {
                                let active_vars = match &self.state.tabs[active_idx] {
                                    OpenTab::Request(tab) => {
                                        self.state.variables_for_request_tab(tab)
                                    }
                                    _ => Vec::new(),
                                };
                                let mut split = self.state.split;
                                let mut split_ratio = self.state.split_ratio;
                                let OpenTab::Request(tab) = &mut self.state.tabs[active_idx] else {
                                    return;
                                };
                                render_split_request_response(
                                    ui,
                                    palette,
                                    is_dark,
                                    &mut split,
                                    &mut split_ratio,
                                    tab,
                                    &active_vars,
                                    actions,
                                );
                                self.state.split = split;
                                self.state.split_ratio = split_ratio;
                            }
                        }
                    });
            });
    }

    fn render_document_tab_strip(&mut self, ui: &mut Ui, palette: Palette) {
        let mut switch_to: Option<usize> = None;
        let mut close_idx: Option<usize> = None;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;

            egui::ScrollArea::horizontal()
                .id_salt("document_tabs_scroll")
                .max_width((ui.available_width() - 34.0).max(80.0))
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for (idx, tab) in self.state.tabs.iter().enumerate() {
                            let is_active = self.state.active_tab == Some(idx);
                            let title = tab.title();
                            let resp = match tab {
                                OpenTab::Request(req_tab) => {
                                    let m = req_tab.request.method.as_str();
                                    document_tab(
                                        ui,
                                        palette,
                                        short_method_tag(m),
                                        Some(method_color(palette, m)),
                                        &title,
                                        is_active,
                                        req_tab.dirty,
                                        true,
                                    )
                                }
                                OpenTab::Environment(_) => document_tab(
                                    ui,
                                    palette,
                                    icon::GLOBE,
                                    None,
                                    &title,
                                    is_active,
                                    false,
                                    true,
                                ),
                                OpenTab::Collection(col_tab) => {
                                    let col_title = self
                                        .state
                                        .collections
                                        .get(col_tab.collection_idx)
                                        .map(|c| c.collection.name.as_str())
                                        .unwrap_or("Collection");
                                    document_tab(
                                        ui,
                                        palette,
                                        icon::GEAR,
                                        None,
                                        col_title,
                                        is_active,
                                        false,
                                        true,
                                    )
                                }
                            };
                            if resp.is_clicked {
                                switch_to = Some(idx);
                            }
                            if resp.is_close_clicked {
                                close_idx = Some(idx);
                            }
                        }
                    });
                });

            if icon_button(ui, palette, icon::PLUS, "New Request Tab (⌘N)").clicked() {
                self.state.new_scratch_tab();
            }
        });

        if let Some(idx) = switch_to {
            self.state.active_tab = Some(idx);
        }
        if let Some(idx) = close_idx {
            self.state.close_tab(idx);
        }
    }

    fn render_welcome_canvas(
        &mut self,
        ui: &mut Ui,
        palette: Palette,
        actions: &mut Vec<UiAction>,
    ) {
        let rect = ui.available_rect_before_wrap();
        paint_dot_grid(ui, rect, palette.dot_grid);
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space((rect.height() * 0.34).max(24.0));
                ui.label(
                    RichText::new("CottonAPI")
                        .size(22.0)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.add_space(4.0);
                caption(
                    ui,
                    palette,
                    "Local-first API client & repository route explorer",
                );
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    let group_w = 290.0;
                    ui.add_space(((ui.available_width() - group_w) * 0.5).max(0.0));
                    if primary_button(ui, palette, icon::PLUS, "New Request (⌘N)", true).clicked()
                    {
                        self.state.new_scratch_tab();
                    }
                    if secondary_button(
                        ui,
                        palette,
                        icon::UPLOAD_SIMPLE,
                        "Import Collection (⌘I)",
                        true,
                    )
                    .clicked()
                    {
                        actions.push(UiAction::OpenImportModal(ImportTab::Files));
                    }
                });
                ui.add_space(12.0);
                caption(
                    ui,
                    palette,
                    "Tip: Paste any cURL command (⌘V) directly into the URL bar or workspace",
                );
            });
        });
    }

    fn render_toast(&mut self, ctx: &egui::Context, palette: Palette) {
        let Some(toast) = &self.state.toast else {
            return;
        };
        if toast.created_at.elapsed() > TOAST_TTL {
            self.state.toast = None;
            return;
        }
        let tone = toast.tone;
        let msg = toast.message.clone();
        let mut dismissed = false;
        egui::Area::new(egui::Id::new("toast_overlay"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, egui::vec2(-18.0, -18.0))
            .show(ctx, |ui| {
                dismissed = toast_banner(ui, palette, tone, &msg);
            });
        if dismissed {
            self.state.toast = None;
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_split_request_response(
    ui: &mut Ui,
    palette: Palette,
    is_dark: bool,
    split: &mut SplitOrientation,
    split_ratio: &mut f32,
    tab: &mut RequestTabState,
    active_vars: &[cottonapi_core::Variable],
    actions: &mut Vec<UiAction>,
) {
    let avail = ui.available_rect_before_wrap();
    *split_ratio = split_ratio.clamp(0.22, 0.78);

    match *split {
        SplitOrientation::Horizontal => {
            let total_w = avail.width().max(240.0);
            let left_w = ((total_w - SPLITTER_THICKNESS) * *split_ratio).max(200.0);
            let right_w = (total_w - SPLITTER_THICKNESS - left_w).max(200.0);

            let left_rect = Rect::from_min_size(avail.min, egui::vec2(left_w, avail.height()));
            let splitter_rect = Rect::from_min_size(
                egui::pos2(left_rect.right(), avail.top()),
                egui::vec2(SPLITTER_THICKNESS, avail.height()),
            );
            let right_rect = Rect::from_min_size(
                egui::pos2(splitter_rect.right(), avail.top()),
                egui::vec2(right_w, avail.height()),
            );

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(left_rect), |ui| {
                ui.set_clip_rect(left_rect);
                views::request_pane::render(ui, palette, is_dark, tab, active_vars, actions);
            });

            let drag_resp = ui
                .interact(splitter_rect, ui.make_persistent_id("split_h"), Sense::click_and_drag())
                .on_hover_text("Drag to resize · Double-click to reset")
                .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if drag_resp.double_clicked() {
                *split_ratio = 0.50;
                actions.push(UiAction::PersistWorkspace);
            } else if drag_resp.dragged() {
                *split_ratio =
                    ((left_w + drag_resp.drag_delta().x) / (total_w - SPLITTER_THICKNESS))
                        .clamp(0.22, 0.78);
            } else if drag_resp.drag_stopped() {
                actions.push(UiAction::PersistWorkspace);
            }
            let active_split = drag_resp.hovered() || drag_resp.dragged();
            let line_color = if active_split {
                palette.accent
            } else {
                palette.divider
            };
            ui.painter().vline(
                splitter_rect.center().x,
                splitter_rect.y_range(),
                Stroke::new(if active_split { 2.0 } else { 1.0 }, line_color),
            );
            let grip = Rect::from_center_size(splitter_rect.center(), egui::vec2(4.0, 36.0));
            ui.painter().rect_filled(
                grip,
                CornerRadius::same(2),
                if active_split {
                    palette.accent
                } else {
                    palette.border
                },
            );

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(right_rect), |ui| {
                ui.set_clip_rect(right_rect);
                let inner_rect = right_rect.shrink2(egui::vec2(6.0, 0.0));
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
                    views::response_pane::render(ui, palette, is_dark, split, tab, actions);
                });
            });
        }
        SplitOrientation::Vertical => {
            let total_h = avail.height().max(220.0);
            let top_h = ((total_h - SPLITTER_THICKNESS) * *split_ratio).max(140.0);
            let bot_h = (total_h - SPLITTER_THICKNESS - top_h).max(140.0);

            let top_rect = Rect::from_min_size(avail.min, egui::vec2(avail.width(), top_h));
            let splitter_rect = Rect::from_min_size(
                egui::pos2(avail.left(), top_rect.bottom()),
                egui::vec2(avail.width(), SPLITTER_THICKNESS),
            );
            let bot_rect = Rect::from_min_size(
                egui::pos2(avail.left(), splitter_rect.bottom()),
                egui::vec2(avail.width(), bot_h),
            );

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(top_rect), |ui| {
                ui.set_clip_rect(top_rect);
                views::request_pane::render(ui, palette, is_dark, tab, active_vars, actions);
            });

            let drag_resp = ui
                .interact(splitter_rect, ui.make_persistent_id("split_v"), Sense::click_and_drag())
                .on_hover_text("Drag to resize · Double-click to reset")
                .on_hover_cursor(egui::CursorIcon::ResizeVertical);
            if drag_resp.double_clicked() {
                *split_ratio = 0.50;
                actions.push(UiAction::PersistWorkspace);
            } else if drag_resp.dragged() {
                *split_ratio =
                    ((top_h + drag_resp.drag_delta().y) / (total_h - SPLITTER_THICKNESS))
                        .clamp(0.22, 0.78);
            } else if drag_resp.drag_stopped() {
                actions.push(UiAction::PersistWorkspace);
            }
            let active_split = drag_resp.hovered() || drag_resp.dragged();
            let line_color = if active_split {
                palette.accent
            } else {
                palette.divider
            };
            ui.painter().hline(
                splitter_rect.x_range(),
                splitter_rect.center().y,
                Stroke::new(if active_split { 2.0 } else { 1.0 }, line_color),
            );
            let grip = Rect::from_center_size(splitter_rect.center(), egui::vec2(36.0, 4.0));
            ui.painter().rect_filled(
                grip,
                CornerRadius::same(2),
                if active_split {
                    palette.accent
                } else {
                    palette.border
                },
            );

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(bot_rect), |ui| {
                ui.set_clip_rect(bot_rect);
                let inner_rect = bot_rect.shrink2(egui::vec2(0.0, 6.0));
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
                    views::response_pane::render(ui, palette, is_dark, split, tab, actions);
                });
            });
        }
    }
}

impl eframe::App for CottonApiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.sync_theme(ctx);
        self.poll_in_flight(ctx);

        let palette = self.state.theme.palette();
        let mut actions = Vec::new();

        self.handle_dropped_files(ctx, &mut actions);
        crate::autocomplete::begin_frame(ctx);
        self.handle_shortcuts(ctx, &mut actions);

        self.render_top_bar(ctx, palette, &mut actions);
        views::sidebar::render_activity_rail(ctx, palette, &mut self.state, &mut actions);
        views::sidebar::render_sidebar_panel(ctx, palette, &mut self.state, &mut actions);
        self.render_workspace_body(ctx, palette, &mut actions);
        views::modals::render_all(ctx, palette, &mut self.state, &mut actions);
        views::team_secrets::render_form(ctx, palette, &mut self.state);
        views::team_git::render(ctx, palette, &mut self.state);
        views::team_merge::render(ctx, palette, &mut self.state);
        self.render_toast(ctx, palette);

        self.process_actions(ctx, actions);

        if let Some(shot_path) = self.screenshot_path.clone() {
            let captured = ctx.input(|i| {
                i.events.iter().find_map(|ev| match ev {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = captured {
                if let Some(parent) = shot_path.parent() {
                    if !parent.as_os_str().is_empty() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                }
                match image::save_buffer(
                    &shot_path,
                    img.as_raw(),
                    img.size[0] as u32,
                    img.size[1] as u32,
                    image::ColorType::Rgba8,
                ) {
                    Ok(()) => println!("screenshot={}", shot_path.display()),
                    Err(err) => eprintln!("screenshot error: {err}"),
                }
                self.screenshot_path = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                self.screenshot_frames = self.screenshot_frames.saturating_add(1);
                if self.screenshot_frames >= 4 && !self.screenshot_requested {
                    self.screenshot_requested = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                        egui::UserData::default(),
                    ));
                }
                if self.screenshot_frames >= 30 {
                    eprintln!("screenshot timeout");
                    self.screenshot_path = None;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                } else {
                    ctx.request_repaint();
                }
            }
        }

        if self.smoke_mode {
            self.smoke_frames = self.smoke_frames.saturating_add(1);
            if self.smoke_frames >= 3 {
                if let Some(summary) = self.smoke_summary.take() {
                    println!("{summary}");
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                ctx.request_repaint();
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if !(self.smoke_mode
            || self.screenshot_requested
            || self.screenshot_path.is_some()
            || (self.workspace_load_failed && self.state.collections.is_empty()))
        {
            let _ = save_workspace(&self.state, &default_workspace_path());
        }
    }
}

fn find_request_tab_mut(state: &mut WorkspaceState, tab_id: u64) -> Option<&mut RequestTabState> {
    state.tabs.iter_mut().find_map(|tab| match tab {
        OpenTab::Request(req) if req.id == tab_id => Some(req.as_mut()),
        _ => None,
    })
}

fn refresh_collection_source(kind: &str, path: &Path) -> Result<Collection, String> {
    if kind == "team" {
        views::team_convert::refresh_team_collection(path)
    } else if kind == "repo_scan" {
        cottonapi_discovery::discover(path)
            .map(|output| output.collection)
            .map_err(|error| error.to_string())
    } else {
        cottonapi_import::import_path(path)
            .map(|(collection, _)| collection)
            .map_err(|error| error.to_string())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct RescanSummary {
    collections: usize,
    requests: usize,
    preserved: usize,
    failures: usize,
}

fn rescan_sourced_collections(state: &mut WorkspaceState) -> RescanSummary {
    let targets: Vec<(usize, PathBuf, String)> = state
        .collections
        .iter()
        .enumerate()
        .filter_map(|(idx, entry)| {
            entry
                .source_path
                .clone()
                .map(|path| (idx, path, entry.source_kind.clone()))
        })
        .collect();

    let mut summary = RescanSummary::default();
    for (idx, path, kind) in targets {
        match refresh_collection_source(&kind, &path) {
            Ok(collection) => {
                summary.collections += 1;
                if let Some(slot) = state.collections.get_mut(idx) {
                    let (merged, report) = merge_collection(&slot.collection, collection);
                    summary.requests += merged.request_count();
                    summary.preserved += report.preserved;
                    slot.collection = merged;
                }
            }
            Err(_) => summary.failures += 1,
        }
    }
    summary
}

fn preserved_suffix(report: &MergeReport) -> String {
    if report.preserved > 0 {
        format!(", {} preserved", report.preserved)
    } else {
        String::new()
    }
}

fn import_or_discover_path(
    state: &mut WorkspaceState,
    path: &Path,
) -> Result<(String, usize, String), String> {
    if path.is_dir() && path.join("cotton.json").is_file() {
        let collection = views::team_convert::refresh_team_collection(path)?;
        let count = collection.request_count();
        let name = collection.name.clone();
        let col_idx = state.add_collection(collection, Some(path.to_path_buf()), "team");
        if let Some(first) = state.first_request_ref(col_idx) {
            state.open_request_tab(first);
        }
        return Ok((name, count, String::from("team")));
    }
    let detected = cottonapi_import::detect(path);
    match detected {
        SourceKind::RepoScan => {
            let output = cottonapi_discovery::discover(path).map_err(|e| e.to_string())?;
            let count = output.collection.request_count();
            let name = output.collection.name.clone();
            let col_idx = state.add_collection(output.collection, Some(path.to_path_buf()), "repo_scan");
            if let Some(first) = state.first_request_ref(col_idx) {
                state.open_request_tab(first);
            }
            Ok((name, count, String::from("repo_scan")))
        }
        SourceKind::PostmanEnvironment => {
            let env = cottonapi_import::import_environment(path).map_err(|e| e.to_string())?;
            let name = env.name.clone();
            let count = env.variables.len();
            state.add_environment(env);
            state.active_env = Some(name.clone());
            Ok((name, count, String::from("postman_environment")))
        }
        _ if detected.is_supported() => {
            let (collection, report) =
                cottonapi_import::import_path(path).map_err(|e| e.to_string())?;
            let count = collection.request_count();
            let name = collection.name.clone();
            let source = report.source.label().to_string();
            let col_idx = state.add_collection(collection, Some(path.to_path_buf()), &source);
            if let Some(first) = state.first_request_ref(col_idx) {
                state.open_request_tab(first);
            }
            Ok((name, count, source))
        }
        _ => Err(format!("Unsupported file or folder: {}", path.display())),
    }
}

#[allow(dead_code)]
fn _unused_helpers(_c: &Collection, _i: &Item, _r: &Color32, _s: StrokeKind, _u: &Ui, _f: fn(usize) -> String) {
    let _ = format_bytes(0);
}

fn apply_parsed_curl_to_tab(tab: &mut RequestTabState, parsed: Request) {
    let should_replace_name = tab.source.is_none()
        && matches!(
            tab.request.name.trim(),
            "" | "Untitled" | "New Request" | "Untitled Request"
        );
    if should_replace_name {
        tab.request.name = parsed.name;
    }
    let has_body = !parsed.body.is_empty();
    tab.request.method = parsed.method;
    tab.request.url = parsed.url;
    tab.request.query = parsed.query;
    tab.request.path_params = parsed.path_params;
    tab.request.headers = parsed.headers;
    tab.request.auth = parsed.auth;
    tab.request.body = parsed.body;
    if has_body {
        tab.active_req_tab = RequestTab::Body;
    }
    tab.dirty = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use cottonapi_core::{Assertion, Body, Collection, Environment, Folder, Item, KeyValue, Method, RawLanguage, Request, Variable};
    use cottonapi_engine::{AssertionResult, ResponseData};

    fn sample_workspace(app: &mut CottonApiApp) {
        let mut col = Collection::new("Petstore");
        let mut folder = Folder::new("Pets");
        let mut req = Request::new("List Pets", Method::new("GET"), "https://petstore.dev/pets?limit=10");
        req.query.push(KeyValue::new("limit", "10"));
        req.headers.push(KeyValue::new("Accept", "application/json"));
        req.body = Body::raw(RawLanguage::Json, "{\"ok\":true}");
        req.assertions.push(Assertion::new("res.status", "eq 200"));
        folder.items.push(Item::Request(Box::new(req.clone())));
        col.root.items.push(Item::Folder(Box::new(folder)));
        col.environments.push(Environment {
            name: String::from("staging"),
            variables: vec![Variable::new("baseUrl", "https://petstore.dev")],
        });
        app.state.add_collection(col, None, "test");
        app.state.active_env = Some(String::from("staging"));

        let mut tab = RequestTabState::from_request(app.state.next_id(), None, req);
        tab.response = Some(ResponseData {
            status: 200,
            status_text: String::from("OK"),
            http_version: String::from("HTTP/1.1"),
            url: String::from("https://petstore.dev/pets?limit=10"),
            headers: vec![KeyValue::new("content-type", "application/json")],
            body: br#"[{"id":1,"name":"dog"}]"#.to_vec(),
            content_type: Some(String::from("application/json")),
            elapsed_ms: 42,
            ttfb_ms: 18,
            size_bytes: 23,
            truncated: false,
            is_sse: false,
            sse_events: Vec::new(),
            assertions: vec![AssertionResult {
                expression: String::from("res.status"),
                expected: String::from("eq 200"),
                actual: String::from("200"),
                passed: true,
                message: None,
            }],
            warnings: Vec::new(),
            script_logs: Vec::new(),
            env_updates: std::collections::BTreeMap::new(),
            var_updates: std::collections::BTreeMap::new(),
        });
        app.state.tabs.push(OpenTab::Request(Box::new(tab)));
        app.state.active_tab = Some(0);
    }

    fn run_layout_pass(ctx: &egui::Context, app: &mut CottonApiApp, width: f32, height: f32) {
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, height),
            )),
            ..Default::default()
        };
        for _ in 0..2 {
            let _ = ctx.run(raw.clone(), |ctx| {
                let palette = app.state.theme.palette();
                let mut actions = Vec::new();
                app.sync_theme(ctx);
                app.render_top_bar(ctx, palette, &mut actions);
                views::sidebar::render_activity_rail(ctx, palette, &mut app.state, &mut actions);
                views::sidebar::render_sidebar_panel(ctx, palette, &mut app.state, &mut actions);
                app.render_workspace_body(ctx, palette, &mut actions);
                views::modals::render_all(ctx, palette, &mut app.state, &mut actions);
                views::team_secrets::render_form(ctx, palette, &mut app.state);
                views::team_git::render(ctx, palette, &mut app.state);
                views::team_merge::render(ctx, palette, &mut app.state);
            });
        }
    }

    #[test]
    fn rescans_all_sourced_collections_and_counts_failures() {
        let root = std::env::temp_dir().join(format!(
            "cottonapi-rescan-all-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("mkdir");
        std::fs::write(root.join("go.mod"), "module example.com/x\n").expect("write go.mod");
        std::fs::write(
            root.join("main.go"),
            "package main\nfunc main() { r.GET(\"/ping\", handler) }\n",
        )
        .expect("write main.go");

        let mut state = WorkspaceState::new();
        state.add_collection(Collection::new("stale"), Some(root.clone()), "repo_scan");
        state.add_collection(Collection::new("manual"), None, "workspace");
        state.add_collection(
            Collection::new("missing"),
            Some(root.join("missing")),
            "repo_scan",
        );

        let summary = rescan_sourced_collections(&mut state);

        assert_eq!(summary.collections, 1);
        assert_eq!(summary.failures, 1);
        assert_eq!(summary.requests, 1);
        assert_eq!(state.collections[0].collection.request_count(), 1);
        assert_eq!(state.collections[1].collection.name, "manual");
        assert_eq!(state.collections[2].collection.name, "missing");
        match &state.collections[0].collection.root.items[0] {
            Item::Folder(folder) => assert_eq!(folder.name, "ping"),
            _ => panic!("expected a prefix folder"),
        }

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn renders_light_and_dark_across_window_sizes_without_panics() {
        for theme in [AppTheme::Light, AppTheme::Dark] {
            for (w, h) in [(1000.0, 680.0), (1280.0, 820.0), (1440.0, 900.0)] {
                let ctx = egui::Context::default();
                let mut app = CottonApiApp::new_for_test(&ctx);
                sample_workspace(&mut app);
                app.state.theme = theme;
                app.state.import_modal.open = true;
                run_layout_pass(&ctx, &mut app, w, h);

                app.state.import_modal.open = false;
                app.state.runner_modal.open = true;
                app.state.split = SplitOrientation::Vertical;
                run_layout_pass(&ctx, &mut app, w, h);

                app.state.runner_modal.open = false;
                app.state.sidebar_section = crate::state::SidebarSection::Environments;
                if let Some(tab) = app.state.active_request_tab_mut() {
                    tab.active_req_tab = crate::state::RequestTab::Body;
                    tab.active_resp_tab = crate::state::ResponseTab::Assertions;
                }
                run_layout_pass(&ctx, &mut app, w, h);

                app.state.sidebar_section = crate::state::SidebarSection::History;
                if let Some(tab) = app.state.active_request_tab_mut() {
                    tab.active_req_tab = crate::state::RequestTab::Auth;
                    tab.active_resp_tab = crate::state::ResponseTab::Headers;
                }
                run_layout_pass(&ctx, &mut app, w, h);

                app.state
                    .open_collection_tab(0, crate::state::CollectionSectionTab::Contracts);
                run_layout_pass(&ctx, &mut app, w, h);

                app.state
                    .contracts_cache
                    .insert(0, crate::state::ContractGraphView::default());
                run_layout_pass(&ctx, &mut app, w, h);
            }
        }
    }

    #[test]
    fn global_paste_curl_creates_or_populates_endpoint() {
        let ctx = egui::Context::default();
        let mut app = CottonApiApp::new_for_test(&ctx);
        app.state.new_scratch_tab();

        let curl = "curl -X POST https://api.example.com/v1/orders?dry_run=true \\\n  -H 'Authorization: Bearer tok123' \\\n  --json '{\"amount\":5000}'";
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 820.0),
            )),
            ..Default::default()
        };
        raw.events.push(egui::Event::Paste(curl.to_string()));
        let _ = ctx.run(raw, |ctx| {
            let mut actions = Vec::new();
            app.handle_shortcuts(ctx, &mut actions);
            app.process_actions(ctx, actions);
        });

        assert_eq!(app.state.tabs.len(), 1);
        let tab = app.state.active_request_tab().expect("active tab");
        assert_eq!(tab.request.method.as_str(), "POST");
        assert_eq!(
            tab.request.url,
            "https://api.example.com/v1/orders?dry_run=true"
        );
        assert_eq!(tab.request.query.len(), 1);
        assert_eq!(
            tab.request.auth,
            cottonapi_core::Auth::Bearer {
                token: String::from("tok123")
            }
        );
        assert_eq!(tab.active_req_tab, RequestTab::Body);

        let curl2 = "$ curl https://api.example.com/v1/ping";
        let mut raw2 = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 820.0),
            )),
            ..Default::default()
        };
        raw2.events.push(egui::Event::Paste(curl2.to_string()));
        let _ = ctx.run(raw2, |ctx| {
            let mut actions = Vec::new();
            app.handle_shortcuts(ctx, &mut actions);
            app.process_actions(ctx, actions);
        });

        assert_eq!(app.state.tabs.len(), 2);
        let tab2 = app.state.active_request_tab().expect("second tab");
        assert_eq!(tab2.request.method.as_str(), "GET");
        assert_eq!(tab2.request.url, "https://api.example.com/v1/ping");
    }
}

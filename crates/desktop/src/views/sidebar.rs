use std::path::PathBuf;

use cottonapi_core::{Folder, Item};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Margin, Rect, RichText, Sense, Stroke, Ui,
};

use crate::state::{
    filter_collection, format_duration, CollectionEntry, CollectionSectionTab, FilteredNode,
    ImportTab, PromptAction, PromptModalState, RequestRef, SidebarSection, ToastTone,
    WorkspaceState,
};
use crate::theme::{status_color, Palette, RADIUS_CONTROL};
use crate::ui_kit::{
    caption, ghost_button, icon, icon_button, method_badge, pill, tree_toggle_icon,
};
use crate::views::team_perms::{
    folder_is_read_only, folder_relative_path, request_is_read_only, EntryPermissions,
};
use crate::views::UiAction;

const RAIL_WIDTH: f32 = 44.0;

pub fn render_activity_rail(
    ctx: &egui::Context,
    palette: Palette,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    egui::SidePanel::left("activity_rail")
        .exact_width(RAIL_WIDTH)
        .resizable(false)
        .show_separator_line(false)
        .frame(
            egui::Frame::new()
                .fill(palette.bg_surface)
                .stroke(Stroke::NONE)
                .inner_margin(Margin::symmetric(6, 10)),
        )
        .show(ctx, |ui| {
            let panel_rect = ui.max_rect();
            ui.painter().vline(
                panel_rect.right(),
                panel_rect.y_range(),
                Stroke::new(1.0, palette.divider),
            );

            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;

                if rail_button(
                    ui,
                    palette,
                    icon::FOLDER,
                    "Collections",
                    state.sidebar_visible && state.sidebar_section == SidebarSection::Collections,
                )
                .clicked()
                {
                    toggle_or_select_section(state, SidebarSection::Collections);
                }

                if rail_button(
                    ui,
                    palette,
                    icon::GLOBE,
                    "Environments",
                    state.sidebar_visible && state.sidebar_section == SidebarSection::Environments,
                )
                .clicked()
                {
                    toggle_or_select_section(state, SidebarSection::Environments);
                }

                if rail_button(
                    ui,
                    palette,
                    icon::CLOCK_COUNTER_CLOCKWISE,
                    "History",
                    state.sidebar_visible && state.sidebar_section == SidebarSection::History,
                )
                .clicked()
                {
                    toggle_or_select_section(state, SidebarSection::History);
                }

                ui.add_space(4.0);
                let (div_rect, _) = ui.allocate_exact_size(egui::vec2(24.0, 1.0), Sense::hover());
                ui.painter().hline(
                    div_rect.x_range(),
                    div_rect.center().y,
                    Stroke::new(1.0, palette.divider),
                );
                ui.add_space(4.0);

                if rail_button(ui, palette, icon::PLAY, "Collection Runner", state.runner_modal.open)
                    .clicked()
                {
                    state.runner_modal.open = true;
                }

                if rail_button(
                    ui,
                    palette,
                    icon::UPLOAD_SIMPLE,
                    "Import Collection / Request",
                    state.import_modal.open,
                )
                .clicked()
                {
                    actions.push(UiAction::OpenImportModal(ImportTab::Files));
                }

                if rail_button(ui, palette, icon::EXPORT, "Export Collection as HAR", false)
                    .clicked()
                    && !state.collections.is_empty()
                {
                    actions.push(UiAction::ExportCollectionHar(0));
                }
            });
        });
}

fn toggle_or_select_section(state: &mut WorkspaceState, section: SidebarSection) {
    if state.sidebar_section == section {
        state.sidebar_visible = !state.sidebar_visible;
    } else {
        state.sidebar_section = section;
        state.sidebar_visible = true;
    }
}

fn rail_button(
    ui: &mut Ui,
    palette: Palette,
    glyph: &str,
    tooltip: &str,
    is_active: bool,
) -> egui::Response {
    let size = egui::vec2(32.0, 32.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if is_active {
            painter.rect_filled(rect, CornerRadius::same(8), palette.accent_soft);
        } else if response.hovered() {
            painter.rect_filled(rect, CornerRadius::same(8), palette.bg_hover);
        }
        let color = if is_active {
            palette.accent
        } else if response.hovered() {
            palette.text_primary
        } else {
            palette.text_muted
        };
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(17.0),
            color,
        );
    }
    response
        .on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn render_sidebar_panel(
    ctx: &egui::Context,
    palette: Palette,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    if !state.sidebar_visible {
        return;
    }

    let default_w = state.sidebar_width.clamp(200.0, 520.0);
    let panel_resp = egui::SidePanel::left("workspace_sidebar")
        .resizable(true)
        .show_separator_line(false)
        .default_width(default_w)
        .width_range(200.0..=520.0)
        .frame(
            egui::Frame::new()
                .fill(palette.bg_card)
                .stroke(Stroke::NONE)
                .inner_margin(Margin::symmetric(10, 10)),
        )
        .show(ctx, |ui| {
            let panel_rect = ui.max_rect();
            ui.painter().vline(
                panel_rect.right(),
                panel_rect.y_range(),
                Stroke::new(1.0, palette.divider),
            );
            ui.set_max_width(ui.available_width());

            match state.sidebar_section {
                SidebarSection::Collections => render_collections_section(ui, palette, state, actions),
                SidebarSection::Environments => {
                    render_environments_section(ui, palette, state, actions)
                }
                SidebarSection::History => render_history_section(ui, palette, state),
            }
        });
    let new_w = panel_resp.response.rect.width().clamp(200.0, 520.0);
    if (new_w - state.sidebar_width).abs() > 0.5 {
        state.sidebar_width = new_w;
    }
}

fn render_collections_section(
    ui: &mut Ui,
    palette: Palette,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    crate::views::team_git::register_all(&state.collections);

    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Collections")
                .size(13.5)
                .strong()
                .color(palette.text_primary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, palette, icon::PLUS, "New Collection").clicked() {
                state.prompt_modal = Some(PromptModalState::new(
                    PromptAction::NewCollection,
                    "New Collection",
                    "",
                ));
            }
            if ghost_button(ui, palette, icon::UPLOAD_SIMPLE, "Import", true).clicked() {
                actions.push(UiAction::OpenImportModal(ImportTab::Files));
            }
            if icon_button(ui, palette, icon::ARROW_CLOCKWISE, "Rescan All Sources").clicked() {
                actions.push(UiAction::RescanAllCollections);
            }
        });
    });

    ui.add_space(6.0);
    render_search_box(
        ui,
        palette,
        "sidebar_collection_search",
        &mut state.search_query,
        "Filter collections & requests…",
    );
    ui.add_space(8.0);

    if state.collections.is_empty() {
        render_empty_collections_cta(ui, palette, state, actions);
        return;
    }

    let active_source = state
        .active_request_tab()
        .and_then(|tab| tab.source.clone());

    let col_count = state.collections.len();
    let query = state.search_query.clone();
    let workspace_targets: Vec<(usize, String)> = state
        .workspaces
        .iter()
        .enumerate()
        .filter(|(idx, _)| *idx != state.active_workspace_idx)
        .map(|(idx, ws)| (idx, ws.name.clone()))
        .collect();

    let mut deferred_expand_col: Option<(usize, bool)> = None;

    egui::ScrollArea::vertical()
        .id_salt("collections_tree_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let mut deferred_open: Option<RequestRef> = None;
            let mut deferred_open_col_tab: Option<(usize, CollectionSectionTab)> = None;
            let mut deferred_duplicate: Option<RequestRef> = None;
            let mut deferred_dup_folder: Option<(usize, Vec<usize>)> = None;
            let mut deferred_dup_col: Option<usize> = None;
            let mut deferred_move_col: Option<(usize, usize)> = None;
            let mut deferred_delete: Option<(usize, Vec<usize>)> = None;
            let mut deferred_remove_col: Option<usize> = None;
            let mut deferred_new_req: Option<(usize, Vec<usize>)> = None;
            let mut deferred_copy_curl: Option<RequestRef> = None;
            let mut deferred_reveal: Option<PathBuf> = None;

            let mut shown_collections = 0usize;
            for col_idx in 0..col_count {
                let col_id = state.collections[col_idx].id.clone();
                let col_name = state.collections[col_idx].collection.name.clone();
                let total_reqs = state.collections[col_idx].collection.request_count();
                let col_source_path = state.collections[col_idx].source_path.clone();
                let has_source_path = col_source_path.is_some();
                let is_team_collection = state.collections[col_idx].source_kind == "team";
                let permissions = if is_team_collection {
                    crate::views::team_perms::for_entry(&state.collections[col_idx])
                } else {
                    None
                };
                let Some(nodes) = filter_collection(&state.collections[col_idx].collection, &query)
                else {
                    continue;
                };
                shown_collections += 1;

                let team_badge = crate::views::team_git::badge_for(&state.collections[col_idx]);

                let header_id = ui.make_persistent_id(("col_tree", &col_id));
                let mut collapsing =
                    egui::collapsing_header::CollapsingState::load_with_default_open(
                        ui.ctx(),
                        header_id,
                        !query.trim().is_empty(),
                    );

                let row_w = ui.available_width();
                let (full_rect, _) =
                    ui.allocate_exact_size(egui::vec2(row_w, 28.0), Sense::hover());
                let (main_rect, dots_rect) = split_row_action_rect(full_rect);

                let main_resp = ui
                    .interact(
                        main_rect,
                        ui.make_persistent_id(("col_hit", &col_id)),
                        Sense::click(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let dots_resp = ui
                    .interact(
                        dots_rect,
                        ui.make_persistent_id(("col_dots", &col_id)),
                        Sense::click(),
                    )
                    .on_hover_text("Collection actions")
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let menu_id = ui.make_persistent_id(("col_menu", &col_id));
                let menu_open = ui.memory(|m| m.is_popup_open(menu_id));
                let row_hovered = main_resp.hovered() || dots_resp.hovered() || menu_open;

                if ui.is_rect_visible(full_rect) {
                    if row_hovered {
                        ui.painter().rect_filled(
                            full_rect,
                            CornerRadius::same(RADIUS_CONTROL),
                            palette.bg_hover,
                        );
                    }

                    let openness = collapsing.openness(ui.ctx());
                    let inner_rect = main_rect.shrink2(egui::vec2(4.0, 2.0));
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let caret_resp = ui
                                .allocate_exact_size(egui::vec2(14.0, 20.0), Sense::hover())
                                .1;
                            tree_toggle_icon(ui, openness, &caret_resp);
                            ui.label(
                                RichText::new(icon::FOLDER)
                                    .size(14.0)
                                    .color(palette.accent),
                            );
                            let badge_reserve = if team_badge.is_some() { 30.0 } else { 0.0 };
                            let pill_reserve = 34.0 + badge_reserve;
                            let label_w = (ui.available_width() - pill_reserve).max(40.0);
                            ui.allocate_ui_with_layout(
                                egui::vec2(label_w, 20.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&col_name)
                                                .size(12.5)
                                                .strong()
                                                .color(palette.text_primary),
                                        )
                                        .truncate()
                                        .selectable(false),
                                    );
                                },
                            );
                            if let Some(badge) = team_badge.as_deref() {
                                let color = if matches!(badge, "⚠" | "⊘" | "!") {
                                    palette.warning
                                } else {
                                    palette.text_muted
                                };
                                ui.label(RichText::new(badge).size(10.5).color(color));
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    pill(ui, &total_reqs.to_string(), palette.text_muted);
                                },
                            );
                        });
                    });

                    paint_dots_button(ui, palette, dots_rect, dots_resp.hovered() || menu_open, true);
                }

                if main_resp.clicked() {
                    collapsing.toggle(ui);
                }
                if main_resp.secondary_clicked() || dots_resp.secondary_clicked() {
                    ui.memory_mut(|m| m.open_popup(menu_id));
                }
                if dots_resp.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(menu_id));
                }

                egui::popup_below_widget(
                    ui,
                    menu_id,
                    &dots_resp,
                    egui::PopupCloseBehavior::CloseOnClickOutside,
                    |ui| {
                        ui.set_min_width(214.0);
                        ui.spacing_mut().item_spacing.y = 2.0;

                        if popup_menu_item(
                            ui,
                            palette,
                            icon::FILE_PLUS,
                            "New Request",
                            Some("⌘N"),
                            false,
                        )
                        .clicked()
                        {
                            deferred_new_req = Some((col_idx, Vec::new()));
                            ui.memory_mut(|m| m.close_popup());
                        }
                        if popup_menu_item(
                            ui,
                            palette,
                            icon::FOLDER_PLUS,
                            "New Folder",
                            None,
                            false,
                        )
                        .clicked()
                        {
                            state.prompt_modal = Some(PromptModalState::new(
                                PromptAction::NewFolder {
                                    collection_idx: col_idx,
                                    parent_path: Vec::new(),
                                },
                                "New Folder",
                                "",
                            ));
                            ui.memory_mut(|m| m.close_popup());
                        }

                        ui.separator();

                        if popup_menu_item(ui, palette, icon::PLAY, "Run Collection", None, false)
                            .clicked()
                        {
                            actions.push(UiAction::RunCollection(col_idx));
                            ui.memory_mut(|m| m.close_popup());
                        }
                        if popup_menu_item(
                            ui,
                            palette,
                            icon::TERMINAL_WINDOW,
                            "Scripts",
                            None,
                            false,
                        )
                        .clicked()
                        {
                            deferred_open_col_tab =
                                Some((col_idx, CollectionSectionTab::Script));
                            ui.memory_mut(|m| m.close_popup());
                        }
                        if popup_menu_item(ui, palette, icon::GEAR, "Settings", None, false)
                            .clicked()
                        {
                            deferred_open_col_tab =
                                Some((col_idx, CollectionSectionTab::Headers));
                            ui.memory_mut(|m| m.close_popup());
                        }
                        if popup_menu_item(ui, palette, icon::GRAPH, "Contracts", None, false)
                            .clicked()
                        {
                            deferred_open_col_tab =
                                Some((col_idx, CollectionSectionTab::Contracts));
                            ui.memory_mut(|m| m.close_popup());
                        }
                        if popup_menu_item(ui, palette, icon::COPY, "Clone", Some("⌘D"), false)
                            .clicked()
                        {
                            deferred_dup_col = Some(col_idx);
                            ui.memory_mut(|m| m.close_popup());
                        }
                        if popup_menu_item(
                            ui,
                            palette,
                            icon::PENCIL_SIMPLE,
                            "Rename",
                            Some("⌘R"),
                            false,
                        )
                        .clicked()
                        {
                            state.prompt_modal = Some(PromptModalState::new(
                                PromptAction::RenameItem {
                                    collection_idx: col_idx,
                                    path: Vec::new(),
                                },
                                "Rename Collection",
                                col_name.clone(),
                            ));
                            ui.memory_mut(|m| m.close_popup());
                        }

                        ui.separator();

                        if popup_menu_item(
                            ui,
                            palette,
                            icon::ARROWS_IN_LINE_VERTICAL,
                            "Collapse Folders",
                            None,
                            false,
                        )
                        .clicked()
                        {
                            deferred_expand_col = Some((col_idx, false));
                            ui.memory_mut(|m| m.close_popup());
                        }
                        if popup_menu_item(
                            ui,
                            palette,
                            icon::ARROWS_OUT_LINE_VERTICAL,
                            "Expand All",
                            None,
                            false,
                        )
                        .clicked()
                        {
                            deferred_expand_col = Some((col_idx, true));
                            ui.memory_mut(|m| m.close_popup());
                        }
                        if popup_menu_item(ui, palette, icon::EXPORT, "Export JSON", None, false)
                            .clicked()
                        {
                            actions.push(UiAction::ExportCollectionJson(col_idx));
                            ui.memory_mut(|m| m.close_popup());
                        }
                        if popup_menu_item(ui, palette, icon::EXPORT, "Export HAR", None, false)
                            .clicked()
                        {
                            actions.push(UiAction::ExportCollectionHar(col_idx));
                            ui.memory_mut(|m| m.close_popup());
                        }
                        if popup_menu_item(
                            ui,
                            palette,
                            icon::USERS,
                            "Convert to Team Collection",
                            None,
                            false,
                        )
                        .clicked()
                        {
                            actions.push(UiAction::ConvertToTeamCollection(col_idx));
                            ui.memory_mut(|m| m.close_popup());
                        }
                        if popup_menu_item(
                            ui,
                            palette,
                            icon::KEY,
                            "Fill required secrets",
                            None,
                            false,
                        )
                        .clicked()
                        {
                            crate::views::team_secrets::open_form(ui.ctx(), col_idx, state);
                            ui.memory_mut(|m| m.close_popup());
                        }
                        if is_team_collection && has_source_path {
                            if popup_menu_item(
                                ui,
                                palette,
                                icon::FILE_TEXT,
                                "Generate CODEOWNERS",
                                None,
                                false,
                            )
                            .clicked()
                            {
                                match crate::views::team_perms::generate_codeowners(
                                    &state.collections[col_idx],
                                ) {
                                    Ok(path) => {
                                        if let Some(repo) =
                                            state.collections[col_idx].source_path.as_deref()
                                        {
                                            crate::views::team_git::refresh_status(repo);
                                            crate::views::team_perms::invalidate_cache(repo);
                                        }
                                        state.set_toast(
                                            ToastTone::Success,
                                            format!("CODEOWNERS written to {}", path.display()),
                                        );
                                    }
                                    Err(error) => {
                                        state.set_toast(ToastTone::Error, error);
                                    }
                                }
                                ui.memory_mut(|m| m.close_popup());
                            }
                            if popup_menu_item(
                                ui,
                                palette,
                                icon::COPY,
                                "Copy branch protection guide",
                                None,
                                false,
                            )
                            .clicked()
                            {
                                let guide =
                                    cottonapi_team::perms::branch_protection_guidance().to_string();
                                state.set_toast(ToastTone::Info, guide.clone());
                                ui.ctx().copy_text(guide);
                                ui.memory_mut(|m| m.close_popup());
                            }
                        }
                        if is_team_collection && has_source_path {
                            ui.separator();
                            if popup_menu_item(
                                ui,
                                palette,
                                icon::CLOUD_ARROW_DOWN,
                                "Get updates",
                                None,
                                false,
                            )
                            .clicked()
                            {
                                crate::views::team_git::pull_now(ui.ctx(), state, col_idx);
                                ui.memory_mut(|m| m.close_popup());
                            }
                            if popup_menu_item(
                                ui,
                                palette,
                                icon::CLOUD_ARROW_UP,
                                "Share changes",
                                None,
                                false,
                            )
                            .clicked()
                            {
                                crate::views::team_git::open_share_form(ui.ctx(), col_idx, state);
                                ui.memory_mut(|m| m.close_popup());
                            }
                            if popup_menu_item(
                                ui,
                                palette,
                                icon::ARROW_COUNTER_CLOCKWISE,
                                "Undo last update",
                                None,
                                false,
                            )
                            .clicked()
                            {
                                crate::views::team_git::open_undo_confirm(ui.ctx(), col_idx, state);
                                ui.memory_mut(|m| m.close_popup());
                            }
                            if crate::views::team_merge::has_saved_merge(
                                &state.collections[col_idx],
                            ) && popup_menu_item(
                                ui,
                                palette,
                                icon::WARNING,
                                "Resolve conflicts",
                                None,
                                false,
                            )
                            .clicked()
                            {
                                crate::views::team_merge::open_resolver(ui.ctx(), state, col_idx);
                                ui.memory_mut(|m| m.close_popup());
                            }
                        }
                        if has_source_path
                            && popup_menu_item(
                                ui,
                                palette,
                                icon::ARROW_CLOCKWISE,
                                "Rescan Source",
                                None,
                                false,
                            )
                            .clicked()
                        {
                            actions.push(UiAction::RescanCollection(col_idx));
                            ui.memory_mut(|m| m.close_popup());
                        }
                        if let Some(src_path) = &col_source_path {
                            if popup_menu_item(
                                ui,
                                palette,
                                icon::FOLDER_OPEN,
                                "Reveal in Finder",
                                None,
                                false,
                            )
                            .clicked()
                            {
                                deferred_reveal = Some(src_path.clone());
                                ui.memory_mut(|m| m.close_popup());
                            }
                        }

                        if !workspace_targets.is_empty() {
                            ui.separator();
                            caption(ui, palette, "MOVE TO WORKSPACE");
                            for (ws_idx, ws_name) in &workspace_targets {
                                if popup_menu_item(
                                    ui,
                                    palette,
                                    icon::SWAP,
                                    ws_name,
                                    None,
                                    false,
                                )
                                .clicked()
                                {
                                    deferred_move_col = Some((col_idx, *ws_idx));
                                    ui.memory_mut(|m| m.close_popup());
                                }
                            }
                        }

                        ui.separator();

                        if popup_menu_item(ui, palette, icon::TRASH, "Remove", None, true).clicked()
                        {
                            deferred_remove_col = Some(col_idx);
                            ui.memory_mut(|m| m.close_popup());
                        }
                    },
                );

                collapsing.show_body_indented(&main_resp, ui, |ui| {
                    if nodes.is_empty() {
                        caption(ui, palette, "No requests in this collection");
                    } else {
                        let mut ctx_bundle = TreeRenderCtx {
                            palette,
                            col_idx,
                            col_id: &col_id,
                            active_source: active_source.as_ref(),
                            prompt_modal: &mut state.prompt_modal,
                            deferred_open: &mut deferred_open,
                            deferred_duplicate: &mut deferred_duplicate,
                            deferred_dup_folder: &mut deferred_dup_folder,
                            deferred_delete: &mut deferred_delete,
                            deferred_new_req: &mut deferred_new_req,
                            deferred_copy_curl: &mut deferred_copy_curl,
                            entry: &state.collections[col_idx],
                            collection_root: &state.collections[col_idx].collection.root,
                            permissions: permissions.as_deref(),
                        };
                        render_filtered_nodes(ui, &nodes, &mut ctx_bundle);
                    }
                });

                ui.add_space(4.0);
            }

            if shown_collections == 0 && !query.trim().is_empty() {
                ui.add_space(16.0);
                ui.vertical_centered(|ui| {
                    caption(ui, palette, "No matching collections or requests");
                    ui.add_space(6.0);
                    if ghost_button(ui, palette, icon::X, "Clear search", true).clicked() {
                        state.search_query.clear();
                    }
                });
            }

            if let Some(req_ref) = deferred_open {
                state.open_request_tab(req_ref);
            }
            if let Some((col_idx, section)) = deferred_open_col_tab {
                state.open_collection_tab(col_idx, section);
            }
            if let Some((col_idx, parent_path)) = deferred_new_req {
                let req_ref = state.add_request(col_idx, &parent_path, "New Request");
                state.open_request_tab(req_ref);
                actions.push(UiAction::PersistWorkspace);
            }
            if let Some(req_ref) = deferred_duplicate {
                if let Some(copy_ref) = state.duplicate_request(&req_ref) {
                    state.open_request_tab(copy_ref);
                    state.set_toast(ToastTone::Success, "Duplicated request");
                    actions.push(UiAction::PersistWorkspace);
                }
            }
            if let Some((col_idx, path)) = deferred_dup_folder {
                if state.duplicate_folder(col_idx, &path).is_some() {
                    state.set_toast(ToastTone::Success, "Duplicated folder");
                    actions.push(UiAction::PersistWorkspace);
                }
            }
            if let Some(col_idx) = deferred_dup_col {
                if let Some(new_idx) = state.duplicate_collection(col_idx) {
                    let name = state.collections[new_idx].collection.name.clone();
                    state.set_toast(ToastTone::Success, format!("Cloned `{name}`"));
                    actions.push(UiAction::PersistWorkspace);
                }
            }
            if let Some((col_idx, target_ws_idx)) = deferred_move_col {
                let ws_name = state
                    .workspaces
                    .get(target_ws_idx)
                    .map(|w| w.name.clone())
                    .unwrap_or_else(|| String::from("Workspace"));
                if state.move_collection_to_workspace(col_idx, target_ws_idx) {
                    state.set_toast(ToastTone::Success, format!("Moved collection to `{ws_name}`"));
                    actions.push(UiAction::PersistWorkspace);
                }
            }
            if let Some(req_ref) = deferred_copy_curl {
                if let Some(req) = state.get_request(&req_ref) {
                    let curl = cottonapi_import::to_curl(req);
                    actions.push(UiAction::CopyText {
                        text: curl,
                        notice: String::from("Copied cURL to clipboard"),
                    });
                }
            }
            if let Some(path) = deferred_reveal {
                actions.push(UiAction::RevealInFinder(path));
            }
            if let Some((col_idx, path)) = deferred_delete {
                state.delete_item(col_idx, &path);
                actions.push(UiAction::PersistWorkspace);
            }
            if let Some(col_idx) = deferred_remove_col {
                state.remove_collection(col_idx);
                state.set_toast(ToastTone::Info, "Removed collection");
                actions.push(UiAction::PersistWorkspace);
            }
        });

    if let Some((col_idx, open)) = deferred_expand_col {
        if let Some(entry) = state.collections.get(col_idx) {
            let header_id = ui.make_persistent_id(("col_tree", &entry.id));
            let mut root_state = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                header_id,
                true,
            );
            root_state.set_open(true);
            root_state.store(ui.ctx());
            set_folder_tree_open(
                ui.ctx(),
                col_idx,
                &entry.collection.root,
                &mut Vec::new(),
                open,
            );
        }
    }
}

struct TreeRenderCtx<'a> {
    palette: Palette,
    col_idx: usize,
    #[allow(dead_code)]
    col_id: &'a str,
    active_source: Option<&'a RequestRef>,
    prompt_modal: &'a mut Option<PromptModalState>,
    deferred_open: &'a mut Option<RequestRef>,
    deferred_duplicate: &'a mut Option<RequestRef>,
    deferred_dup_folder: &'a mut Option<(usize, Vec<usize>)>,
    deferred_delete: &'a mut Option<(usize, Vec<usize>)>,
    deferred_new_req: &'a mut Option<(usize, Vec<usize>)>,
    deferred_copy_curl: &'a mut Option<RequestRef>,
    entry: &'a CollectionEntry,
    collection_root: &'a Folder,
    permissions: Option<&'a EntryPermissions>,
}

fn split_row_action_rect(full_rect: Rect) -> (Rect, Rect) {
    let dots_w = 24.0;
    let split_x = (full_rect.right() - dots_w - 2.0).max(full_rect.left() + 36.0);
    let main_rect = Rect::from_min_max(full_rect.min, egui::pos2(split_x, full_rect.bottom()));
    let dots_rect = Rect::from_min_max(egui::pos2(split_x + 2.0, full_rect.top()), full_rect.max);
    (main_rect, dots_rect)
}

fn paint_dots_button(
    ui: &mut Ui,
    palette: Palette,
    dots_rect: Rect,
    active: bool,
    always_visible: bool,
) {
    if !always_visible && !active {
        return;
    }
    if active {
        ui.painter().rect_filled(
            dots_rect.shrink(2.0),
            CornerRadius::same(4),
            palette.bg_surface,
        );
    }
    let color = if active {
        palette.text_primary
    } else {
        palette.text_muted
    };
    ui.painter().text(
        dots_rect.center(),
        Align2::CENTER_CENTER,
        icon::DOTS_THREE,
        FontId::proportional(14.5),
        color,
    );
}

fn popup_menu_item(
    ui: &mut Ui,
    palette: Palette,
    glyph: &str,
    label: &str,
    shortcut: Option<&str>,
    is_danger: bool,
) -> egui::Response {
    let width = ui.available_width().max(198.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 26.0), Sense::click());
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            let bg = if is_danger {
                palette.danger.gamma_multiply(0.12)
            } else {
                palette.bg_hover
            };
            ui.painter()
                .rect_filled(rect, CornerRadius::same(4), bg);
        }
        let icon_color = if is_danger {
            palette.danger
        } else {
            palette.text_muted
        };
        let text_color = if is_danger {
            palette.danger
        } else {
            palette.text_primary
        };
        let inner = rect.shrink2(egui::vec2(8.0, 2.0));
        ui.painter().text(
            egui::pos2(inner.left() + 7.0, inner.center().y),
            Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(14.0),
            icon_color,
        );
        ui.painter().text(
            egui::pos2(inner.left() + 24.0, inner.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.5),
            text_color,
        );
        if let Some(hint) = shortcut {
            ui.painter().text(
                egui::pos2(inner.right(), inner.center().y),
                Align2::RIGHT_CENTER,
                hint,
                FontId::proportional(11.0),
                palette.text_muted,
            );
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn set_folder_tree_open(
    ctx: &egui::Context,
    col_idx: usize,
    folder: &Folder,
    prefix: &mut Vec<usize>,
    open: bool,
) {
    for (idx, item) in folder.items.iter().enumerate() {
        if let Item::Folder(sub) = item {
            prefix.push(idx);
            let folder_id = egui::Id::new(("folder", col_idx, prefix.clone()));
            let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
                ctx,
                folder_id,
                true,
            );
            state.set_open(open);
            state.store(ctx);
            set_folder_tree_open(ctx, col_idx, sub, prefix, open);
            prefix.pop();
        }
    }
}

fn render_filtered_nodes(
    ui: &mut Ui,
    nodes: &[FilteredNode],
    ctx_bundle: &mut TreeRenderCtx<'_>,
) {
    let palette = ctx_bundle.palette;
    for node in nodes {
        match node {
            FilteredNode::Folder {
                path,
                name,
                count,
                children,
            } => {
                let relative_path = folder_relative_path(ctx_bundle.collection_root, path);
                let is_read_only = ctx_bundle.permissions.is_some_and(|permissions| {
                    folder_is_read_only(ctx_bundle.entry, permissions, &relative_path)
                });
                let folder_id = ui.make_persistent_id(("folder", ctx_bundle.col_idx, path));
                let mut collapsing =
                    egui::collapsing_header::CollapsingState::load_with_default_open(
                        ui.ctx(),
                        folder_id,
                        true,
                    );

                let row_w = ui.available_width();
                let (full_rect, _) =
                    ui.allocate_exact_size(egui::vec2(row_w, 26.0), Sense::hover());
                let (main_rect, dots_rect) = split_row_action_rect(full_rect);

                let main_resp = ui
                    .interact(
                        main_rect,
                        ui.make_persistent_id(("folder_hit", ctx_bundle.col_idx, path)),
                        Sense::click(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let dots_resp = ui
                    .interact(
                        dots_rect,
                        ui.make_persistent_id(("folder_dots", ctx_bundle.col_idx, path)),
                        Sense::click(),
                    )
                    .on_hover_text("Folder actions")
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let menu_id =
                    ui.make_persistent_id(("folder_menu", ctx_bundle.col_idx, path));
                let menu_open = ui.memory(|m| m.is_popup_open(menu_id));
                let row_hovered = main_resp.hovered() || dots_resp.hovered() || menu_open;

                if ui.is_rect_visible(full_rect) {
                    if row_hovered {
                        ui.painter().rect_filled(
                            full_rect,
                            CornerRadius::same(RADIUS_CONTROL),
                            palette.bg_hover,
                        );
                    }

                    let openness = collapsing.openness(ui.ctx());
                    let inner_rect = main_rect.shrink2(egui::vec2(4.0, 2.0));
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let caret_resp = ui
                                .allocate_exact_size(egui::vec2(14.0, 20.0), Sense::hover())
                                .1;
                            tree_toggle_icon(ui, openness, &caret_resp);
                            ui.label(
                                RichText::new(icon::FOLDER_OPEN)
                                    .size(13.5)
                                    .color(palette.text_muted),
                            );
                            let count_reserve = if is_read_only { 44.0 } else { 26.0 };
                            let label_w = (ui.available_width() - count_reserve).max(40.0);
                            ui.allocate_ui_with_layout(
                                egui::vec2(label_w, 20.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(name)
                                                .size(12.5)
                                                .color(palette.text_primary),
                                        )
                                        .truncate()
                                        .selectable(false),
                                    );
                                },
                            );
                            if is_read_only {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(icon::LOCK_SIMPLE)
                                            .size(11.5)
                                            .color(palette.warning),
                                    )
                                    .selectable(false),
                                )
                                .on_hover_text("Read-only for your role");
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    caption(ui, palette, count.to_string());
                                },
                            );
                        });
                    });

                    paint_dots_button(ui, palette, dots_rect, row_hovered, false);
                }

                if main_resp.clicked() {
                    collapsing.toggle(ui);
                }
                if main_resp.secondary_clicked() || dots_resp.secondary_clicked() {
                    ui.memory_mut(|m| m.open_popup(menu_id));
                }
                if dots_resp.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(menu_id));
                }

                egui::popup_below_widget(
                    ui,
                    menu_id,
                    &dots_resp,
                    egui::PopupCloseBehavior::CloseOnClickOutside,
                    |ui| {
                        ui.set_min_width(196.0);
                        ui.spacing_mut().item_spacing.y = 2.0;

                        if is_read_only {
                            caption(ui, palette, "Read-only for your role");
                        } else {
                            if popup_menu_item(
                                ui,
                                palette,
                                icon::FILE_PLUS,
                                "New Request",
                                None,
                                false,
                            )
                            .clicked()
                            {
                                *ctx_bundle.deferred_new_req =
                                    Some((ctx_bundle.col_idx, path.clone()));
                                ui.memory_mut(|m| m.close_popup());
                            }
                            if popup_menu_item(
                                ui,
                                palette,
                                icon::FOLDER_PLUS,
                                "New Folder",
                                None,
                                false,
                            )
                            .clicked()
                            {
                                *ctx_bundle.prompt_modal = Some(PromptModalState::new(
                                    PromptAction::NewFolder {
                                        collection_idx: ctx_bundle.col_idx,
                                        parent_path: path.clone(),
                                    },
                                    "New Folder",
                                    "",
                                ));
                                ui.memory_mut(|m| m.close_popup());
                            }
                            ui.separator();
                            if popup_menu_item(ui, palette, icon::COPY, "Duplicate", None, false)
                                .clicked()
                            {
                                *ctx_bundle.deferred_dup_folder =
                                    Some((ctx_bundle.col_idx, path.clone()));
                                ui.memory_mut(|m| m.close_popup());
                            }
                            if popup_menu_item(
                                ui,
                                palette,
                                icon::PENCIL_SIMPLE,
                                "Rename",
                                None,
                                false,
                            )
                            .clicked()
                            {
                                *ctx_bundle.prompt_modal = Some(PromptModalState::new(
                                    PromptAction::RenameItem {
                                        collection_idx: ctx_bundle.col_idx,
                                        path: path.clone(),
                                    },
                                    "Rename Folder",
                                    name.clone(),
                                ));
                                ui.memory_mut(|m| m.close_popup());
                            }
                            ui.separator();
                            if popup_menu_item(ui, palette, icon::TRASH, "Delete", None, true)
                                .clicked()
                            {
                                *ctx_bundle.deferred_delete =
                                    Some((ctx_bundle.col_idx, path.clone()));
                                ui.memory_mut(|m| m.close_popup());
                            }
                        }
                    },
                );

                collapsing.show_body_indented(&main_resp, ui, |ui| {
                    render_filtered_nodes(ui, children, ctx_bundle);
                });
            }
            FilteredNode::Request {
                path,
                name,
                method,
                url,
            } => {
                let parent_path = &path[..path.len().saturating_sub(1)];
                let parent_rel = folder_relative_path(ctx_bundle.collection_root, parent_path);
                let is_read_only = ctx_bundle.permissions.is_some_and(|permissions| {
                    request_is_read_only(ctx_bundle.entry, permissions, &parent_rel, name)
                });
                let req_ref = RequestRef {
                    collection_idx: ctx_bundle.col_idx,
                    path: path.clone(),
                };
                let is_selected = ctx_bundle.active_source == Some(&req_ref);
                let display_name = if name.is_empty() {
                    if url.is_empty() {
                        "Untitled Request"
                    } else {
                        url.as_str()
                    }
                } else {
                    name.as_str()
                };

                let row_w = ui.available_width();
                let (full_rect, _) =
                    ui.allocate_exact_size(egui::vec2(row_w, 26.0), Sense::hover());
                let (main_rect, dots_rect) = split_row_action_rect(full_rect);

                let main_resp = ui
                    .interact(
                        main_rect,
                        ui.make_persistent_id(("req_hit", ctx_bundle.col_idx, path)),
                        Sense::click(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let dots_resp = ui
                    .interact(
                        dots_rect,
                        ui.make_persistent_id(("req_dots", ctx_bundle.col_idx, path)),
                        Sense::click(),
                    )
                    .on_hover_text("Request actions")
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let menu_id =
                    ui.make_persistent_id(("req_menu", ctx_bundle.col_idx, path));
                let menu_open = ui.memory(|m| m.is_popup_open(menu_id));
                let row_hovered = main_resp.hovered() || dots_resp.hovered() || menu_open;

                if ui.is_rect_visible(full_rect) {
                    let painter = ui.painter();
                    if is_selected {
                        painter.rect_filled(
                            full_rect,
                            CornerRadius::same(RADIUS_CONTROL),
                            palette.accent_soft,
                        );
                    } else if row_hovered {
                        painter.rect_filled(
                            full_rect,
                            CornerRadius::same(RADIUS_CONTROL),
                            palette.bg_hover,
                        );
                    }

                    let inner_rect = main_rect.shrink2(egui::vec2(6.0, 2.0));
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            method_badge(ui, palette, method);
                            let lock_reserve = if is_read_only { 18.0 } else { 0.0 };
                            let label_w = (ui.available_width() - lock_reserve).max(24.0);
                            ui.allocate_ui_with_layout(
                                egui::vec2(label_w, 20.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(display_name).size(12.5).color(
                                                if is_selected {
                                                    palette.accent
                                                } else {
                                                    palette.text_primary
                                                },
                                            ),
                                        )
                                        .truncate()
                                        .selectable(false),
                                    );
                                },
                            );
                            if is_read_only {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(icon::LOCK_SIMPLE)
                                            .size(11.5)
                                            .color(palette.warning),
                                    )
                                    .selectable(false),
                                )
                                .on_hover_text("Read-only for your role");
                            }
                        });
                    });

                    paint_dots_button(
                        ui,
                        palette,
                        dots_rect,
                        row_hovered,
                        is_selected,
                    );
                }

                if main_resp.clicked() {
                    *ctx_bundle.deferred_open = Some(req_ref.clone());
                }
                if main_resp.secondary_clicked() || dots_resp.secondary_clicked() {
                    ui.memory_mut(|m| m.open_popup(menu_id));
                }
                if dots_resp.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(menu_id));
                }

                egui::popup_below_widget(
                    ui,
                    menu_id,
                    &dots_resp,
                    egui::PopupCloseBehavior::CloseOnClickOutside,
                    |ui| {
                        ui.set_min_width(196.0);
                        ui.spacing_mut().item_spacing.y = 2.0;

                        if popup_menu_item(
                            ui,
                            palette,
                            icon::ARROW_SQUARE_OUT,
                            "Open",
                            None,
                            false,
                        )
                        .clicked()
                        {
                            *ctx_bundle.deferred_open = Some(req_ref.clone());
                            ui.memory_mut(|m| m.close_popup());
                        }
                        if popup_menu_item(ui, palette, icon::CODE, "Copy as cURL", None, false)
                            .clicked()
                        {
                            *ctx_bundle.deferred_copy_curl = Some(req_ref.clone());
                            ui.memory_mut(|m| m.close_popup());
                        }
                        if is_read_only {
                            ui.separator();
                            caption(ui, palette, "Read-only for your role");
                        } else {
                            if popup_menu_item(ui, palette, icon::COPY, "Duplicate", None, false)
                                .clicked()
                            {
                                *ctx_bundle.deferred_duplicate = Some(req_ref.clone());
                                ui.memory_mut(|m| m.close_popup());
                            }
                            if popup_menu_item(
                                ui,
                                palette,
                                icon::PENCIL_SIMPLE,
                                "Rename",
                                None,
                                false,
                            )
                            .clicked()
                            {
                                *ctx_bundle.prompt_modal = Some(PromptModalState::new(
                                    PromptAction::RenameItem {
                                        collection_idx: ctx_bundle.col_idx,
                                        path: path.clone(),
                                    },
                                    "Rename Request",
                                    display_name.to_string(),
                                ));
                                ui.memory_mut(|m| m.close_popup());
                            }
                            ui.separator();
                            if popup_menu_item(ui, palette, icon::TRASH, "Delete", None, true)
                                .clicked()
                            {
                                *ctx_bundle.deferred_delete =
                                    Some((ctx_bundle.col_idx, path.clone()));
                                ui.memory_mut(|m| m.close_popup());
                            }
                        }
                    },
                );
            }
        }
    }
}

fn render_empty_collections_cta(
    ui: &mut Ui,
    palette: Palette,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    ui.add_space(10.0);
    caption(
        ui,
        palette,
        "No collections yet. Import a Bruno, Postman, HAR, or repo API — or start from scratch.",
    );
    ui.add_space(10.0);

    if cta_card(
        ui,
        palette,
        icon::UPLOAD_SIMPLE,
        palette.accent,
        "Import Collection",
        "Bruno, Postman, HAR, cURL, or Scan Repo",
    )
    .clicked()
    {
        actions.push(UiAction::OpenImportModal(ImportTab::Files));
    }

    ui.add_space(8.0);

    if cta_card(
        ui,
        palette,
        icon::PLUS_CIRCLE,
        palette.success,
        "New Request",
        "Open a scratch HTTP request tab",
    )
    .clicked()
    {
        state.new_scratch_tab();
    }
}

fn cta_card(
    ui: &mut Ui,
    palette: Palette,
    glyph: &str,
    accent: Color32,
    title: &str,
    subtitle: &str,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 62.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let bg = if response.hovered() {
            palette.bg_hover
        } else {
            palette.bg_surface
        };
        let stroke_color = if response.hovered() {
            accent
        } else {
            palette.border
        };
        painter.rect_filled(rect, CornerRadius::same(8), bg);
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0, stroke_color),
            egui::StrokeKind::Inside,
        );
    }

    let inner = rect.shrink2(egui::vec2(10.0, 8.0));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.horizontal_centered(|ui| {
            let (badge, _) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), Sense::hover());
            ui.painter().rect_filled(
                badge,
                CornerRadius::same(7),
                accent.gamma_multiply(0.14),
            );
            ui.painter().text(
                badge.center(),
                Align2::CENTER_CENTER,
                glyph,
                FontId::proportional(16.0),
                accent,
            );
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    RichText::new(title)
                        .size(12.5)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(subtitle)
                            .size(11.0)
                            .color(palette.text_muted),
                    )
                    .truncate(),
                );
            });
        });
    });

    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn render_environments_section(
    ui: &mut Ui,
    palette: Palette,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Environments")
                .size(13.5)
                .strong()
                .color(palette.text_primary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, palette, icon::PLUS, "New Environment").clicked() {
                state.prompt_modal = Some(PromptModalState::new(
                    PromptAction::NewEnvironment,
                    "New Environment",
                    "",
                ));
            }
            if ghost_button(ui, palette, icon::UPLOAD_SIMPLE, "Import", true).clicked() {
                actions.push(UiAction::OpenImportModal(ImportTab::Files));
            }
        });
    });

    ui.add_space(8.0);

    let mut items: Vec<(Option<usize>, Option<String>, String, usize)> = Vec::new();
    for env in &state.standalone_environments {
        items.push((None, None, env.name.clone(), env.variables.len()));
    }
    for (col_idx, entry) in state.collections.iter().enumerate() {
        for env in &entry.collection.environments {
            items.push((
                Some(col_idx),
                Some(entry.collection.name.clone()),
                env.name.clone(),
                env.variables.len(),
            ));
        }
    }

    if items.is_empty() {
        caption(
            ui,
            palette,
            "No environments yet. Create one with + or import a Postman environment JSON.",
        );
        return;
    }

    egui::ScrollArea::vertical()
        .id_salt("env_list_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let mut activate_env: Option<String> = None;
            let mut open_env: Option<(Option<usize>, String)> = None;
            let mut delete_env: Option<(Option<usize>, String)> = None;

            for (col_idx, col_name, env_name, var_count) in &items {
                let is_active = state.active_env.as_deref() == Some(env_name.as_str());
                egui::Frame::new()
                    .fill(if is_active {
                        palette.accent_soft
                    } else {
                        palette.bg_surface
                    })
                    .stroke(Stroke::new(
                        1.0,
                        if is_active {
                            palette.accent.gamma_multiply(0.5)
                        } else {
                            palette.divider
                        },
                    ))
                    .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (dot_rect, dot_resp) = ui
                                .allocate_exact_size(egui::vec2(16.0, 16.0), Sense::click());
                            let painter = ui.painter();
                            if is_active {
                                painter.circle_filled(dot_rect.center(), 5.0, palette.accent);
                            } else {
                                painter.circle_stroke(
                                    dot_rect.center(),
                                    5.0,
                                    Stroke::new(1.5, palette.text_muted),
                                );
                            }
                            if dot_resp
                                .on_hover_text(if is_active {
                                    "Deactivate environment"
                                } else {
                                    "Set as active environment"
                                })
                                .clicked()
                            {
                                activate_env = Some(env_name.clone());
                            }

                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                let lbl = ui.add(
                                    egui::Label::new(
                                        RichText::new(env_name)
                                            .size(12.5)
                                            .strong()
                                            .color(palette.text_primary),
                                    )
                                    .truncate()
                                    .sense(Sense::click()),
                                );
                                if lbl.clicked() {
                                    open_env = Some((*col_idx, env_name.clone()));
                                }
                                let meta = match col_name {
                                    Some(c) => format!("{c} · {var_count} vars"),
                                    None => format!("Global · {var_count} vars"),
                                };
                                caption(ui, palette, meta);
                            });

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if icon_button(
                                        ui,
                                        palette,
                                        icon::TRASH,
                                        "Delete Environment",
                                    )
                                    .clicked()
                                    {
                                        delete_env = Some((*col_idx, env_name.clone()));
                                    }
                                    if icon_button(
                                        ui,
                                        palette,
                                        icon::PENCIL_SIMPLE,
                                        "Edit Variables",
                                    )
                                    .clicked()
                                    {
                                        open_env = Some((*col_idx, env_name.clone()));
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(4.0);
            }

            if let Some(name) = activate_env {
                if state.active_env.as_deref() == Some(name.as_str()) {
                    state.active_env = None;
                } else {
                    state.active_env = Some(name);
                }
                actions.push(UiAction::PersistWorkspace);
            }
            if let Some((col_idx, name)) = open_env {
                state.open_env_tab(col_idx, &name);
            }
            if let Some((col_idx, name)) = delete_env {
                state.delete_environment(col_idx, &name);
                actions.push(UiAction::PersistWorkspace);
            }
        });
}

fn render_history_section(ui: &mut Ui, palette: Palette, state: &mut WorkspaceState) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("History")
                .size(13.5)
                .strong()
                .color(palette.text_primary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !state.history.is_empty()
                && ghost_button(ui, palette, icon::TRASH, "Clear", true).clicked()
            {
                state.history.clear();
            }
        });
    });

    ui.add_space(6.0);
    render_search_box(
        ui,
        palette,
        "sidebar_history_search",
        &mut state.history_search,
        "Filter history…",
    );
    ui.add_space(8.0);

    let needle = state.history_search.trim().to_ascii_lowercase();
    let matching: Vec<usize> = state
        .history
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, entry)| {
            needle.is_empty()
                || entry.url.to_ascii_lowercase().contains(&needle)
                || entry.method.to_ascii_lowercase().contains(&needle)
        })
        .map(|(i, _)| i)
        .collect();

    if matching.is_empty() {
        caption(ui, palette, "No recorded requests yet.");
        return;
    }

    let mut reopen_idx: Option<usize> = None;

    egui::ScrollArea::vertical()
        .id_salt("history_list_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for idx in matching {
                let entry = &state.history[idx];
                let width = ui.available_width();
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(width, 46.0), Sense::click());
                if ui.is_rect_visible(rect) {
                    let bg = if resp.hovered() {
                        palette.bg_hover
                    } else {
                        palette.bg_surface
                    };
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), bg);
                }
                let inner = rect.shrink2(egui::vec2(8.0, 5.0));
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.horizontal(|ui| {
                            method_badge(ui, palette, &entry.method);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    caption(ui, palette, format_duration(entry.elapsed_ms));
                                    if let Some(status) = entry.status {
                                        pill(
                                            ui,
                                            &status.to_string(),
                                            status_color(palette, status),
                                        );
                                    } else {
                                        pill(ui, "ERR", palette.danger);
                                    }
                                },
                            );
                        });
                        ui.add(
                            egui::Label::new(
                                RichText::new(&entry.url)
                                    .size(11.5)
                                    .color(palette.text_primary),
                            )
                            .truncate()
                            .selectable(false),
                        );
                    });
                });

                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    reopen_idx = Some(idx);
                }
                ui.add_space(4.0);
            }
        });

    if let Some(idx) = reopen_idx {
        if let Some(entry) = state.history.get(idx).cloned() {
            state.open_history_tab(&entry);
        }
    }
}

fn render_search_box(
    ui: &mut Ui,
    palette: Palette,
    id_salt: &str,
    query: &mut String,
    hint: &str,
) {
    let outer_w = ui.available_width().max(120.0);
    let inner_w = (outer_w - 18.0).max(80.0);
    egui::Frame::new()
        .fill(palette.bg_surface)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(inner_w, 22.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(
                        RichText::new(icon::MAGNIFYING_GLASS)
                            .size(13.0)
                            .color(palette.text_muted),
                    );
                    let clear_reserve = if query.is_empty() { 0.0 } else { 24.0 };
                    let edit_w = (ui.available_width() - clear_reserve).max(40.0);
                    ui.add_sized(
                        egui::vec2(edit_w, 20.0),
                        egui::TextEdit::singleline(query)
                            .id_salt(id_salt)
                            .frame(false)
                            .clip_text(true)
                            .hint_text(RichText::new(hint).color(palette.text_muted))
                            .desired_width(edit_w),
                    );
                    if !query.is_empty() {
                        let (clear_rect, clear_resp) =
                            ui.allocate_exact_size(egui::vec2(18.0, 18.0), Sense::click());
                        let clear_resp = clear_resp
                            .on_hover_text("Clear search")
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if ui.is_rect_visible(clear_rect) {
                            if clear_resp.hovered() {
                                ui.painter().rect_filled(
                                    clear_rect,
                                    CornerRadius::same(4),
                                    palette.bg_hover,
                                );
                            }
                            ui.painter().text(
                                clear_rect.center(),
                                Align2::CENTER_CENTER,
                                icon::X,
                                FontId::proportional(12.5),
                                if clear_resp.hovered() {
                                    palette.text_primary
                                } else {
                                    palette.text_muted
                                },
                            );
                        }
                        if clear_resp.clicked() {
                            query.clear();
                        }
                    }
                },
            );
        });
}

#[allow(dead_code)]
fn _unused_folder_check(_f: &Folder, _i: &Item) {}

#[cfg(test)]
mod tests {
    use super::*;
    use cottonapi_core::{Collection, Method, Request};

    #[test]
    fn typing_in_collection_search_does_not_auto_expand_sidebar() {
        let ctx = egui::Context::default();
        let palette = crate::theme::palette_for(crate::state::AppTheme::Light);
        let mut state = WorkspaceState::new();
        state.sidebar_width = 260.0;
        let mut col = Collection::new("Arctic QRIS Service");
        col.root.items.push(Item::Request(Box::new(Request::new(
            "Get Image",
            Method::new("GET"),
            "{{arctic}}/api/v1/image-qris/get-image",
        ))));
        state.add_collection(col, None, "memory");

        let queries = [
            "",
            "a",
            "arctic",
            "arctic-qris-service-very-long-search-query-exceeding-sidebar-width-1234567890",
        ];

        for query in queries {
            state.search_query = query.to_string();
            for _ in 0..3 {
                let mut actions = Vec::new();
                let raw = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1280.0, 800.0),
                    )),
                    ..Default::default()
                };
                let _ = ctx.run(raw, |ctx| {
                    render_activity_rail(ctx, palette, &mut state, &mut actions);
                    render_sidebar_panel(ctx, palette, &mut state, &mut actions);
                    egui::CentralPanel::default().show(ctx, |_ui| {});
                });
                assert!(
                    (state.sidebar_width - 260.0).abs() <= 1.0,
                    "sidebar expanded to {} for query `{query}`",
                    state.sidebar_width
                );
            }
        }
    }
}

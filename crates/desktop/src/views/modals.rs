use std::cell::Cell;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Stroke, Ui,
};

use crate::state::{ImportTab, PromptAction, ToastTone, WorkspaceState};
use crate::theme::{status_color, Palette, RADIUS_CONTROL};
use crate::ui_kit::{
    caption, field_label, icon, method_badge, modal_shell, pill, primary_button, secondary_button,
    styled_text_input, underline_tab, ModalConfig,
};
use crate::views::UiAction;

pub fn render_all(
    ctx: &egui::Context,
    palette: Palette,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    if state.import_modal.open {
        render_import_modal(ctx, palette, state, actions);
    }
    if state.runner_modal.open {
        render_runner_modal(ctx, palette, state, actions);
    }
    if state.code_modal.open {
        render_code_modal(ctx, palette, state, actions);
    }
    if state.prompt_modal.is_some() {
        render_prompt_modal(ctx, palette, state, actions);
    }
}

fn render_import_modal(
    ctx: &egui::Context,
    palette: Palette,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    let should_close = Cell::new(false);
    let import_curl_clicked = Cell::new(false);
    let active_tab = state.import_modal.tab;
    let can_import_curl = !state.import_modal.curl_input.trim().is_empty();

    let outcome = modal_shell(
        ctx,
        palette,
        ModalConfig {
            id: "import_modal",
            icon_glyph: icon::UPLOAD_SIMPLE,
            icon_color: palette.accent,
            title: "Import API Collection or Request",
            subtitle: Some("Bruno, Postman, HAR 1.2, cURL, or Repository Discovery"),
            accent_bar: Some(palette.accent),
            width: 580.0,
            max_height: Some(460.0),
            dismiss_on_backdrop: true,
        },
        |ui| {
            ui.horizontal(|ui| {
                if underline_tab(
                    ui,
                    palette,
                    icon::FOLDER_OPEN,
                    "Files & Folders",
                    state.import_modal.tab == ImportTab::Files,
                )
                .clicked()
                {
                    state.import_modal.tab = ImportTab::Files;
                    state.import_modal.error = None;
                }
                if underline_tab(
                    ui,
                    palette,
                    icon::TERMINAL,
                    "Paste cURL",
                    state.import_modal.tab == ImportTab::Curl,
                )
                .clicked()
                {
                    state.import_modal.tab = ImportTab::Curl;
                    state.import_modal.error = None;
                }
                if underline_tab(
                    ui,
                    palette,
                    icon::MAGNIFYING_GLASS,
                    "Scan Repository",
                    state.import_modal.tab == ImportTab::RepoScan,
                )
                .clicked()
                {
                    state.import_modal.tab = ImportTab::RepoScan;
                    state.import_modal.error = None;
                }
            });

            ui.painter().hline(
                ui.available_rect_before_wrap().x_range(),
                ui.cursor().top(),
                Stroke::new(1.0, palette.divider),
            );
            ui.add_space(12.0);

            if let Some(err) = &state.import_modal.error {
                egui::Frame::new()
                    .fill(palette.danger.gamma_multiply(0.1))
                    .stroke(Stroke::new(1.0, palette.danger.gamma_multiply(0.45)))
                    .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.label(RichText::new(err).size(12.0).color(palette.danger));
                    });
                ui.add_space(10.0);
            }

            match state.import_modal.tab {
                ImportTab::Files => {
                    ui.columns(2, |cols| {
                        if import_option_card(
                            &mut cols[0],
                            palette,
                            icon::FOLDER,
                            palette.success,
                            "Bruno Collection Folder",
                            "Folder containing bruno.json & .bru files",
                        )
                        .clicked()
                        {
                            if let Some(path) = rfd::FileDialog::new().pick_folder() {
                                actions.push(UiAction::ImportPath(path));
                            }
                        }

                        if import_option_card(
                            &mut cols[1],
                            palette,
                            icon::FILE_CODE,
                            palette.accent,
                            "Single Bruno Request (.bru)",
                            "Import a standalone .bru request file",
                        )
                        .clicked()
                        {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Bruno Request", &["bru"])
                                .pick_file()
                            {
                                actions.push(UiAction::ImportPath(path));
                            }
                        }
                    });

                    ui.add_space(8.0);

                    ui.columns(2, |cols| {
                        if import_option_card(
                            &mut cols[0],
                            palette,
                            icon::PACKAGE,
                            palette.warning,
                            "Postman Collection JSON",
                            "Collection v2.0 / v2.1 JSON export",
                        )
                        .clicked()
                        {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("JSON", &["json"])
                                .pick_file()
                            {
                                actions.push(UiAction::ImportPath(path));
                            }
                        }

                        if import_option_card(
                            &mut cols[1],
                            palette,
                            icon::GLOBE,
                            palette.violet,
                            "Postman Environment JSON",
                            "Environment variables & secrets JSON",
                        )
                        .clicked()
                        {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("JSON", &["json"])
                                .pick_file()
                            {
                                actions.push(UiAction::ImportPath(path));
                            }
                        }
                    });

                    ui.add_space(8.0);

                    ui.columns(2, |cols| {
                        if import_option_card(
                            &mut cols[0],
                            palette,
                            icon::CLOCK_COUNTER_CLOCKWISE,
                            palette.info,
                            "HAR 1.2 Archive (.har)",
                            "Browser DevTools network capture grouped by host",
                        )
                        .clicked()
                        {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("HAR Archive", &["har", "json"])
                                .pick_file()
                            {
                                actions.push(UiAction::ImportPath(path));
                            }
                        }

                        if import_option_card(
                            &mut cols[1],
                            palette,
                            icon::USERS,
                            palette.accent,
                            "Team Collection Folder",
                            "Git-backed CottonAPI team collection (cotton.json)",
                        )
                        .clicked()
                        {
                            if let Some(path) = rfd::FileDialog::new().pick_folder() {
                                actions.push(UiAction::ImportPath(path));
                            }
                        }
                    });
                }
                ImportTab::Curl => {
                    field_label(ui, palette, "Paste cURL Command");
                    let w = ui.available_width();
                    ui.add_sized(
                        egui::vec2(w, 160.0),
                        egui::TextEdit::multiline(&mut state.import_modal.curl_input)
                            .id_salt("import_curl_editor")
                            .code_editor()
                            .hint_text("curl -X POST https://api.example.com/v1/items -H 'Content-Type: application/json' -d '{\"name\":\"demo\"}'"),
                    );
                }
                ImportTab::RepoScan => {
                    caption(
                        ui,
                        palette,
                        "Scan a backend repository to discover routes from OpenAPI, .http files, Go, Laravel, or Express.",
                    );
                    ui.add_space(10.0);
                    if import_option_card(
                        ui,
                        palette,
                        icon::MAGNIFYING_GLASS,
                        palette.accent,
                        "Choose Repository Folder…",
                        "Extracts endpoints into a new CottonAPI collection",
                    )
                    .clicked()
                    {
                        if let Some(path) = rfd::FileDialog::new().pick_folder() {
                            actions.push(UiAction::ScanRepo(path));
                        }
                    }
                }
            }
        },
        |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if active_tab == ImportTab::Curl
                    && primary_button(
                        ui,
                        palette,
                        icon::CHECK,
                        "Import Request",
                        can_import_curl,
                    )
                    .clicked()
                {
                    import_curl_clicked.set(true);
                }
                if secondary_button(ui, palette, icon::X, "Close", true).clicked() {
                    should_close.set(true);
                }
            });
        },
    );

    if import_curl_clicked.get() {
        actions.push(UiAction::ImportCurl(state.import_modal.curl_input.clone()));
    }

    if outcome.closed || should_close.get() {
        state.import_modal.open = false;
        state.import_modal.error = None;
    }
}

fn import_option_card(
    ui: &mut Ui,
    palette: Palette,
    glyph: &str,
    accent: Color32,
    title: &str,
    subtitle: &str,
) -> egui::Response {
    let w = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(w, 64.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let bg = if response.hovered() {
            palette.bg_hover
        } else {
            palette.bg_surface
        };
        let border = if response.hovered() {
            accent
        } else {
            palette.border
        };
        painter.rect_filled(rect, CornerRadius::same(8), bg);
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
    }

    let inner = rect.shrink2(egui::vec2(10.0, 8.0));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.horizontal_centered(|ui| {
            let (badge, _) =
                ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(badge, CornerRadius::same(8), accent.gamma_multiply(0.14));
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

fn render_runner_modal(
    ctx: &egui::Context,
    palette: Palette,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    let should_close = Cell::new(false);
    let start_clicked = Cell::new(false);
    let collection_count = state.collections.len();
    if state.runner_modal.collection_idx >= collection_count {
        state.runner_modal.collection_idx = 0;
    }

    let env_names = state.all_environment_names();
    let can_run = collection_count > 0 && !state.runner_modal.is_running;
    let dismiss_on_backdrop = !state.runner_modal.is_running;

    let outcome = modal_shell(
        ctx,
        palette,
        ModalConfig {
            id: "runner_modal",
            icon_glyph: icon::PLAY,
            icon_color: palette.success,
            title: "Collection Runner",
            subtitle: Some("Execute requests sequentially with environment interpolation and assertions"),
            accent_bar: Some(palette.success),
            width: 640.0,
            max_height: Some(500.0),
            dismiss_on_backdrop,
        },
        |ui| {
            if collection_count == 0 {
                caption(ui, palette, "Import or create a collection first to run requests.");
                return;
            }

            ui.columns(2, |cols| {
                field_label(&mut cols[0], palette, "Collection");
                let selected_name = state
                    .collections
                    .get(state.runner_modal.collection_idx)
                    .map(|c| c.collection.name.as_str())
                    .unwrap_or("Select…");
                egui::ComboBox::from_id_salt("runner_col_select")
                    .width(cols[0].available_width())
                    .selected_text(selected_name)
                    .show_ui(&mut cols[0], |ui| {
                        for (idx, col) in state.collections.iter().enumerate() {
                            ui.selectable_value(
                                &mut state.runner_modal.collection_idx,
                                idx,
                                &col.collection.name,
                            );
                        }
                    });

                field_label(&mut cols[1], palette, "Environment");
                let active_label = state.active_env.as_deref().unwrap_or("None");
                egui::ComboBox::from_id_salt("runner_env_select")
                    .width(cols[1].available_width())
                    .selected_text(active_label)
                    .show_ui(&mut cols[1], |ui| {
                        if ui
                            .selectable_label(state.active_env.is_none(), "None")
                            .clicked()
                        {
                            state.active_env = None;
                        }
                        for name in &env_names {
                            let selected = state.active_env.as_deref() == Some(name.as_str());
                            if ui.selectable_label(selected, name).clicked() {
                                state.active_env = Some(name.clone());
                            }
                        }
                    });
            });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 140.0).max(120.0);
                styled_text_input(
                    ui,
                    palette,
                    "runner_filter_input",
                    &mut state.runner_modal.filter,
                    "Filter requests by name or URL…",
                    w,
                );
                ui.checkbox(&mut state.runner_modal.bail_on_error, "Bail on error");
            });

            if let Some(err) = &state.runner_modal.error {
                ui.add_space(8.0);
                ui.label(RichText::new(err).size(12.0).color(palette.danger));
            }

            if state.runner_modal.is_running {
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(15.0).color(palette.accent));
                    caption(ui, palette, "Running collection…");
                });
            }

            if let Some(report) = &state.runner_modal.report {
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    pill(ui, &format!("Total: {}", report.total), palette.text_muted);
                    pill(ui, &format!("Passed: {}", report.passed), palette.success);
                    pill(ui, &format!("Failed: {}", report.failed), palette.danger);
                    caption(ui, palette, format!("{} ms", report.elapsed_ms));
                });

                ui.add_space(8.0);
                for res in &report.results {
                    let row_tone = if res.passed {
                        palette.success
                    } else {
                        palette.danger
                    };
                    egui::Frame::new()
                        .fill(palette.bg_surface)
                        .stroke(Stroke::new(1.0, palette.divider))
                        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_width((ui.available_width() - 18.0).max(200.0));
                            ui.horizontal(|ui| {
                                method_badge(ui, palette, &res.method);
                                ui.label(
                                    RichText::new(&res.name)
                                        .size(12.5)
                                        .strong()
                                        .color(palette.text_primary),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        pill(
                                            ui,
                                            if res.passed { "PASS" } else { "FAIL" },
                                            row_tone,
                                        );
                                        if let Some(resp) = &res.response {
                                            pill(
                                                ui,
                                                &resp.status.to_string(),
                                                status_color(palette, resp.status),
                                            );
                                        }
                                    },
                                );
                            });
                            if let Some(err) = &res.error {
                                ui.label(RichText::new(err).size(11.5).color(palette.danger));
                            } else {
                                caption(ui, palette, &res.url);
                            }
                        });
                    ui.add_space(4.0);
                }
            }
        },
        |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if primary_button(ui, palette, icon::PLAY, "Run Collection", can_run).clicked() {
                    start_clicked.set(true);
                }
                if secondary_button(ui, palette, icon::X, "Close", true).clicked() {
                    should_close.set(true);
                }
            });
        },
    );

    if start_clicked.get() {
        actions.push(UiAction::StartCollectionRun);
    }

    if outcome.closed || should_close.get() {
        state.runner_modal.open = false;
    }
}

fn render_code_modal(
    ctx: &egui::Context,
    palette: Palette,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    let should_close = Cell::new(false);
    let copy_clicked = Cell::new(false);
    let outcome = modal_shell(
        ctx,
        palette,
        ModalConfig {
            id: "code_modal",
            icon_glyph: icon::CODE,
            icon_color: palette.info,
            title: "Generated cURL Command",
            subtitle: Some("Ready to paste into your terminal"),
            accent_bar: Some(palette.info),
            width: 600.0,
            max_height: Some(380.0),
            dismiss_on_backdrop: true,
        },
        |ui| {
            let w = ui.available_width();
            ui.add_sized(
                egui::vec2(w, 180.0),
                egui::TextEdit::multiline(&mut state.code_modal.curl_command)
                    .id_salt("code_modal_curl")
                    .font(FontId::new(12.0, FontFamily::Monospace)),
            );
        },
        |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if primary_button(ui, palette, icon::COPY, "Copy to Clipboard", true).clicked() {
                    copy_clicked.set(true);
                    should_close.set(true);
                }
                if secondary_button(ui, palette, icon::X, "Close", true).clicked() {
                    should_close.set(true);
                }
            });
        },
    );

    if copy_clicked.get() {
        actions.push(UiAction::CopyText {
            text: state.code_modal.curl_command.clone(),
            notice: String::from("Copied cURL command"),
        });
    }

    if outcome.closed || should_close.get() {
        state.code_modal.open = false;
    }
}

fn render_prompt_modal(
    ctx: &egui::Context,
    palette: Palette,
    state: &mut WorkspaceState,
    actions: &mut Vec<UiAction>,
) {
    let Some(mut prompt) = state.prompt_modal.take() else {
        return;
    };

    let confirmed = Cell::new(false);
    let cancelled = Cell::new(false);
    let title = prompt.title.clone();
    let can_confirm = !prompt.value.trim().is_empty();

    let outcome = modal_shell(
        ctx,
        palette,
        ModalConfig {
            id: "prompt_modal",
            icon_glyph: icon::PENCIL_SIMPLE,
            icon_color: palette.accent,
            title: &title,
            subtitle: None,
            accent_bar: Some(palette.accent),
            width: 400.0,
            max_height: None,
            dismiss_on_backdrop: true,
        },
        |ui| {
            field_label(ui, palette, "Name");
            let w = ui.available_width();
            let resp = styled_text_input(
                ui,
                palette,
                "prompt_modal_input",
                &mut prompt.value,
                "Enter name…",
                w,
            );
            if !prompt.focused_once {
                prompt.focused_once = true;
                resp.request_focus();
                if let Some(mut text_state) = egui::TextEdit::load_state(ui.ctx(), resp.id) {
                    let chars = prompt.value.chars().count();
                    text_state.cursor.set_char_range(Some(
                        egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(chars),
                        ),
                    ));
                    text_state.store(ui.ctx(), resp.id);
                }
            }
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !prompt.value.trim().is_empty() {
                confirmed.set(true);
            }
        },
        |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if primary_button(ui, palette, icon::CHECK, "Confirm", can_confirm).clicked() {
                    confirmed.set(true);
                }
                if secondary_button(ui, palette, icon::X, "Cancel", true).clicked() {
                    cancelled.set(true);
                }
            });
        },
    );

    if confirmed.get() {
        let trimmed = prompt.value.trim().to_string();
        if !trimmed.is_empty() {
            match prompt.action {
                PromptAction::NewCollection => {
                    state.create_collection(&trimmed);
                }
                PromptAction::NewFolder {
                    collection_idx,
                    parent_path,
                } => {
                    state.add_folder(collection_idx, &parent_path, &trimmed);
                }
                PromptAction::RenameItem {
                    collection_idx,
                    path,
                } => {
                    state.rename_item(collection_idx, &path, &trimmed);
                    state.set_toast(ToastTone::Success, format!("Renamed to `{trimmed}`"));
                }
                PromptAction::NewEnvironment => {
                    state.create_environment(&trimmed);
                    state.active_env = Some(trimmed);
                }
                PromptAction::NewWorkspace => {
                    state.create_workspace(&trimmed);
                    state.set_toast(
                        ToastTone::Success,
                        format!("Switched to new workspace `{trimmed}`"),
                    );
                }
                PromptAction::RenameWorkspace { workspace_idx } => {
                    state.rename_workspace(workspace_idx, &trimmed);
                    state.set_toast(
                        ToastTone::Success,
                        format!("Renamed workspace to `{trimmed}`"),
                    );
                }
            }
            actions.push(UiAction::PersistWorkspace);
        }
    } else if !(outcome.closed || cancelled.get()) {
        state.prompt_modal = Some(prompt);
    }
}

use cottonapi_core::{ApiKeyPlacement, Auth, Variable};
use eframe::egui::{self, CornerRadius, RichText, Stroke, Ui};

use crate::autocomplete::{maybe_var_autocomplete, maybe_var_hover_tooltip};
use crate::state::{CollectionSectionTab, CollectionTabState, OpenTab, WorkspaceState};
use crate::theme::Palette;
use crate::ui_kit::{
    caption, col_rects, draw_table_row_frame, field_label, icon, icon_button, kv_table,
    password_input_output, pill, primary_button, styled_text_input_output, table_cell_text,
    table_cell_text_output, table_container, table_header_cell, underline_tab, KvTableConfig,
};
use crate::views::contracts;
use crate::views::request_pane::render_script_editor_with_vars;
use crate::views::UiAction;

pub fn render(
    ui: &mut Ui,
    palette: Palette,
    state: &mut WorkspaceState,
    col_tab: &CollectionTabState,
    actions: &mut Vec<UiAction>,
) {
    let active_vars = state.variables_for_collection(col_tab.collection_idx);
    let Some(entry) = state.collections.get(col_tab.collection_idx) else {
        caption(ui, palette, "Collection no longer exists.");
        return;
    };

    let col_name = entry.collection.name.clone();
    let req_count = entry.collection.request_count();
    let has_scripts = !entry.collection.root.scripts.is_empty();
    let headers_count = entry
        .collection
        .root
        .headers
        .iter()
        .filter(|h| h.enabled)
        .count();
    let vars_count = entry
        .collection
        .root
        .variables
        .iter()
        .filter(|v| v.enabled)
        .count();

    let mut next_tab = col_tab.active_tab;
    let mut next_script_tab = col_tab.active_script_tab;
    let mut show_secret = col_tab.show_auth_secret;
    let mut changed = false;

    egui::Sides::new().height(34.0).spacing(8.0).show(
        ui,
        |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(
                RichText::new(icon::FOLDER)
                    .size(18.0)
                    .color(palette.accent),
            );
            ui.label(
                RichText::new(&col_name)
                    .size(16.0)
                    .strong()
                    .color(palette.text_primary),
            );
            pill(ui, "Collection Settings", palette.accent);
            caption(ui, palette, format!("{req_count} requests"));
        },
        |ui| {
            if primary_button(ui, palette, icon::PLAY, "Run Collection", true).clicked() {
                actions.push(UiAction::RunCollection(col_tab.collection_idx));
            }
        },
    );

    ui.add_space(6.0);

    let script_label = if has_scripts { "Script •" } else { "Script" };
    let headers_label = if headers_count > 0 {
        format!("Headers ({headers_count})")
    } else {
        String::from("Headers")
    };
    let vars_label = if vars_count > 0 {
        format!("Variables ({vars_count})")
    } else {
        String::from("Variables")
    };

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if underline_tab(
            ui,
            palette,
            icon::TERMINAL_WINDOW,
            script_label,
            next_tab == CollectionSectionTab::Script,
        )
        .clicked()
        {
            next_tab = CollectionSectionTab::Script;
        }
        if underline_tab(
            ui,
            palette,
            icon::LIST,
            &headers_label,
            next_tab == CollectionSectionTab::Headers,
        )
        .clicked()
        {
            next_tab = CollectionSectionTab::Headers;
        }
        if underline_tab(
            ui,
            palette,
            icon::LOCK,
            "Auth",
            next_tab == CollectionSectionTab::Auth,
        )
        .clicked()
        {
            next_tab = CollectionSectionTab::Auth;
        }
        if underline_tab(
            ui,
            palette,
            icon::SLIDERS_HORIZONTAL,
            &vars_label,
            next_tab == CollectionSectionTab::Variables,
        )
        .clicked()
        {
            next_tab = CollectionSectionTab::Variables;
        }
        if underline_tab(
            ui,
            palette,
            icon::NOTE,
            "Docs",
            next_tab == CollectionSectionTab::Docs,
        )
        .clicked()
        {
            next_tab = CollectionSectionTab::Docs;
        }
        if underline_tab(
            ui,
            palette,
            icon::GRAPH,
            "Contracts",
            next_tab == CollectionSectionTab::Contracts,
        )
        .clicked()
        {
            next_tab = CollectionSectionTab::Contracts;
        }
    });

    ui.painter().hline(
        ui.available_rect_before_wrap().x_range(),
        ui.cursor().top(),
        Stroke::new(1.0, palette.divider),
    );
    ui.add_space(10.0);

    egui::ScrollArea::vertical()
        .id_salt(("col_editor_body", col_tab.id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if next_tab == CollectionSectionTab::Contracts {
                contracts::render(ui, palette, state, col_tab.collection_idx, actions);
                return;
            }

            let Some(entry) = state.collections.get_mut(col_tab.collection_idx) else {
                caption(ui, palette, "Collection no longer exists.");
                return;
            };

            match next_tab {
                CollectionSectionTab::Script => {
                    if render_script_editor_with_vars(
                        ui,
                        palette,
                        ("col_script", col_tab.id),
                        &mut next_script_tab,
                        &mut entry.collection.root.scripts,
                        "Collection scripts execute before/after every request in this collection.",
                        &active_vars,
                    ) {
                        changed = true;
                    }
                }
                CollectionSectionTab::Headers => {
                    caption(
                        ui,
                        palette,
                        "Headers inherited by all requests in this collection (overridable per folder/request).",
                    );
                    ui.add_space(6.0);
                    if kv_table(
                        ui,
                        palette,
                        ("col_headers", col_tab.id),
                        &mut entry.collection.root.headers,
                        KvTableConfig::headers(),
                        &active_vars,
                    ) {
                        changed = true;
                    }
                }
                CollectionSectionTab::Auth => {
                    if render_collection_auth(
                        ui,
                        palette,
                        col_tab.id,
                        &mut entry.collection.root.auth,
                        &mut show_secret,
                        &active_vars,
                    ) {
                        changed = true;
                    }
                }
                CollectionSectionTab::Variables => {
                    caption(
                        ui,
                        palette,
                        "Default variables scoped to this collection (overrideable by active environment).",
                    );
                    ui.add_space(8.0);
                    if render_collection_variables_table(
                        ui,
                        palette,
                        col_tab.id,
                        &mut entry.collection.root.variables,
                        &active_vars,
                    ) {
                        changed = true;
                    }
                }
                CollectionSectionTab::Docs => {
                    field_label(ui, palette, "Collection Documentation");
                    let mut docs = entry.collection.root.docs.clone().unwrap_or_default();
                    let avail = ui.available_size();
                    let h = (avail.y - 16.0).max(200.0);
                    if ui
                        .add_sized(
                            egui::vec2(avail.x, h),
                            egui::TextEdit::multiline(&mut docs)
                                .id_salt(("col_docs", col_tab.id))
                                .hint_text("Document collection overview, environments, and conventions…"),
                        )
                        .changed()
                    {
                        entry.collection.root.docs = if docs.is_empty() { None } else { Some(docs) };
                        changed = true;
                    }
                }
                CollectionSectionTab::Contracts => {}
            }
        });

    if let Some(active_idx) = state.active_tab {
        if let Some(OpenTab::Collection(tab)) = state.tabs.get_mut(active_idx) {
            tab.active_tab = next_tab;
            tab.active_script_tab = next_script_tab;
            tab.show_auth_secret = show_secret;
        }
    }

    if changed {
        actions.push(UiAction::PersistWorkspace);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColAuthChoice {
    None,
    Bearer,
    Basic,
    ApiKey,
    Other,
}

impl ColAuthChoice {
    fn from_auth(auth: &Auth) -> Self {
        match auth {
            Auth::None | Auth::Inherit => Self::None,
            Auth::Bearer { .. } => Self::Bearer,
            Auth::Basic { .. } => Self::Basic,
            Auth::ApiKey { .. } => Self::ApiKey,
            _ => Self::Other,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::None => "No Auth",
            Self::Bearer => "Bearer Token",
            Self::Basic => "Basic Auth",
            Self::ApiKey => "API Key",
            Self::Other => "Custom / Imported",
        }
    }
}

fn render_collection_auth(
    ui: &mut Ui,
    palette: Palette,
    tab_id: u64,
    auth: &mut Auth,
    show_secret: &mut bool,
    active_vars: &[Variable],
) -> bool {
    let mut changed = false;
    caption(
        ui,
        palette,
        "Default authentication inherited by folders and requests set to \"Inherit\".",
    );
    ui.add_space(10.0);
    field_label(ui, palette, "Authorization Type");

    let mut choice = ColAuthChoice::from_auth(auth);
    let prev = choice;
    egui::ComboBox::from_id_salt(("col_auth_type", tab_id))
        .width(220.0)
        .selected_text(choice.label())
        .show_ui(ui, |ui| {
            for candidate in [
                ColAuthChoice::None,
                ColAuthChoice::Bearer,
                ColAuthChoice::Basic,
                ColAuthChoice::ApiKey,
            ] {
                ui.selectable_value(&mut choice, candidate, candidate.label());
            }
        });

    if choice != prev {
        *auth = match choice {
            ColAuthChoice::None => Auth::None,
            ColAuthChoice::Bearer => Auth::Bearer {
                token: String::new(),
            },
            ColAuthChoice::Basic => Auth::Basic {
                username: String::new(),
                password: String::new(),
            },
            ColAuthChoice::ApiKey => Auth::ApiKey {
                key: String::from("X-API-Key"),
                value: String::new(),
                placement: ApiKeyPlacement::Header,
            },
            ColAuthChoice::Other => auth.clone(),
        };
        changed = true;
    }

    ui.add_space(12.0);
    let field_w = ui.available_width().min(420.0);

    match auth {
        Auth::None | Auth::Inherit => {
            caption(ui, palette, "No collection-level authentication configured.");
        }
        Auth::Bearer { token } => {
            field_label(ui, palette, "Token");
            let output = password_input_output(
                ui,
                palette,
                ("col_auth_bearer", tab_id),
                token,
                show_secret,
                "{{token}}",
                field_w,
            );
            let resp = &output.response;
            if resp.changed()
                || maybe_var_autocomplete(
                    ui,
                    palette,
                    resp.id,
                    resp.rect,
                    resp.has_focus(),
                    token,
                    active_vars,
                )
            {
                changed = true;
            }
            if *show_secret {
                maybe_var_hover_tooltip(ui, palette, &output, token, active_vars);
            }
        }
        Auth::Basic { username, password } => {
            field_label(ui, palette, "Username");
            let u_output = styled_text_input_output(
                ui,
                palette,
                ("col_auth_user", tab_id),
                username,
                "username",
                field_w,
            );
            let u_resp = &u_output.response;
            if u_resp.changed()
                || maybe_var_autocomplete(
                    ui,
                    palette,
                    u_resp.id,
                    u_resp.rect,
                    u_resp.has_focus(),
                    username,
                    active_vars,
                )
            {
                changed = true;
            }
            maybe_var_hover_tooltip(ui, palette, &u_output, username, active_vars);
            ui.add_space(8.0);
            field_label(ui, palette, "Password");
            let p_output = password_input_output(
                ui,
                palette,
                ("col_auth_pass", tab_id),
                password,
                show_secret,
                "password",
                field_w,
            );
            let p_resp = &p_output.response;
            if p_resp.changed()
                || maybe_var_autocomplete(
                    ui,
                    palette,
                    p_resp.id,
                    p_resp.rect,
                    p_resp.has_focus(),
                    password,
                    active_vars,
                )
            {
                changed = true;
            }
            if *show_secret {
                maybe_var_hover_tooltip(ui, palette, &p_output, password, active_vars);
            }
        }
        Auth::ApiKey {
            key,
            value,
            placement,
        } => {
            field_label(ui, palette, "Key Name");
            let k_output = styled_text_input_output(
                ui,
                palette,
                ("col_auth_apikey_name", tab_id),
                key,
                "X-API-Key",
                field_w,
            );
            let k_resp = &k_output.response;
            if k_resp.changed()
                || maybe_var_autocomplete(
                    ui,
                    palette,
                    k_resp.id,
                    k_resp.rect,
                    k_resp.has_focus(),
                    key,
                    active_vars,
                )
            {
                changed = true;
            }
            maybe_var_hover_tooltip(ui, palette, &k_output, key, active_vars);
            ui.add_space(8.0);
            field_label(ui, palette, "Value");
            let v_output = password_input_output(
                ui,
                palette,
                ("col_auth_apikey_val", tab_id),
                value,
                show_secret,
                "{{api_key}}",
                field_w,
            );
            let v_resp = &v_output.response;
            if v_resp.changed()
                || maybe_var_autocomplete(
                    ui,
                    palette,
                    v_resp.id,
                    v_resp.rect,
                    v_resp.has_focus(),
                    value,
                    active_vars,
                )
            {
                changed = true;
            }
            if *show_secret {
                maybe_var_hover_tooltip(ui, palette, &v_output, value, active_vars);
            }
            ui.add_space(8.0);
            field_label(ui, palette, "Add to");
            egui::ComboBox::from_id_salt(("col_auth_apikey_place", tab_id))
                .width(180.0)
                .selected_text(match placement {
                    ApiKeyPlacement::Header => "Header",
                    ApiKeyPlacement::Query => "Query Params",
                })
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(placement, ApiKeyPlacement::Header, "Header")
                        .changed()
                    {
                        changed = true;
                    }
                    if ui
                        .selectable_value(placement, ApiKeyPlacement::Query, "Query Params")
                        .changed()
                    {
                        changed = true;
                    }
                });
        }
        other => {
            caption(
                ui,
                palette,
                format!("Preserved `{}` auth configuration.", other.label()),
            );
        }
    }

    changed
}

fn render_collection_variables_table(
    ui: &mut Ui,
    palette: Palette,
    tab_id: u64,
    variables: &mut Vec<Variable>,
    active_vars: &[Variable],
) -> bool {
    let mut changed = false;
    let avail = (ui.available_width() - 12.0).max(320.0);
    let inner_w = (avail - 2.0).max(318.0);
    let check_w = 34.0;
    let secret_w = 64.0;
    let del_w = 34.0;
    let text_w = (inner_w - check_w - secret_w - del_w).max(120.0);
    let key_w = (text_w * 0.36).max(80.0);
    let val_w = (text_w - key_w).max(100.0);
    let col_widths = [check_w, key_w, val_w, secret_w, del_w];
    let row_count = variables.len();
    let base_id = ui.make_persistent_id(("col_vars_table", tab_id));

    table_container(ui, palette, avail, |ui| {
        let header_rect = draw_table_row_frame(
            ui,
            palette,
            inner_w,
            30.0,
            &col_widths,
            palette.bg_surface,
            true,
        );
        let hcols = col_rects(header_rect, &col_widths);
        let all_enabled = !variables.is_empty() && variables.iter().all(|v| v.enabled);
        let mut toggle_all = all_enabled;
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(hcols[0]), |ui| {
            ui.centered_and_justified(|ui| {
                if !variables.is_empty() && ui.checkbox(&mut toggle_all, "").changed() {
                    for v in variables.iter_mut() {
                        v.enabled = toggle_all;
                    }
                    changed = true;
                }
            });
        });
        table_header_cell(ui, palette, hcols[1], "VARIABLE");
        table_header_cell(ui, palette, hcols[2], "VALUE");
        table_header_cell(ui, palette, hcols[3], "SECRET");

        let mut remove_idx: Option<usize> = None;
        for (idx, var) in variables.iter_mut().enumerate() {
            let row_bg = if idx % 2 == 1 {
                palette.row_alt
            } else {
                palette.bg_card
            };
            let row_rect =
                draw_table_row_frame(ui, palette, inner_w, 32.0, &col_widths, row_bg, true);
            if ui.rect_contains_pointer(row_rect) {
                ui.painter().rect_filled(
                    row_rect,
                    CornerRadius::ZERO,
                    palette.bg_hover.gamma_multiply(0.35),
                );
            }
            let cols = col_rects(row_rect, &col_widths);

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(cols[0]), |ui| {
                ui.centered_and_justified(|ui| {
                    if ui.checkbox(&mut var.enabled, "").changed() {
                        changed = true;
                    }
                });
            });

            if table_cell_text(
                ui,
                palette,
                cols[1],
                base_id.with(("name", idx)),
                &mut var.name,
                "VARIABLE_NAME",
                true,
                false,
                None,
            )
            .changed()
            {
                changed = true;
            }

            let val_output = table_cell_text_output(
                ui,
                palette,
                cols[2],
                base_id.with(("value", idx)),
                &mut var.value,
                "value",
                true,
                var.secret,
                None,
            );
            let val_resp = &val_output.response;
            if val_resp.changed()
                || maybe_var_autocomplete(
                    ui,
                    palette,
                    val_resp.id,
                    cols[2],
                    val_resp.has_focus(),
                    &mut var.value,
                    active_vars,
                )
            {
                changed = true;
            }
            if !var.secret {
                maybe_var_hover_tooltip(ui, palette, &val_output, &var.value, active_vars);
            }

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(cols[3]), |ui| {
                ui.centered_and_justified(|ui| {
                    if ui.checkbox(&mut var.secret, "").changed() {
                        changed = true;
                    }
                });
            });

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(cols[4]), |ui| {
                ui.centered_and_justified(|ui| {
                    if icon_button(ui, palette, icon::TRASH, "Delete variable").clicked() {
                        remove_idx = Some(idx);
                    }
                });
            });
        }

        if let Some(idx) = remove_idx {
            variables.remove(idx);
            changed = true;
        }

        let ghost_rect = draw_table_row_frame(
            ui,
            palette,
            inner_w,
            32.0,
            &col_widths,
            palette.bg_card,
            false,
        );
        let gcols = col_rects(ghost_rect, &col_widths);
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(gcols[0]), |ui| {
            ui.centered_and_justified(|ui| {
                ui.label(
                    RichText::new(icon::PLUS)
                        .size(12.0)
                        .color(palette.text_muted),
                );
            });
        });

        let mut ghost_name = String::new();
        let mut ghost_val = String::new();
        let mut ghost_secret = false;

        let g_name = table_cell_text(
            ui,
            palette,
            gcols[1],
            base_id.with(("name", row_count)),
            &mut ghost_name,
            "Add variable…",
            true,
            false,
            None,
        );
        let g_val = table_cell_text(
            ui,
            palette,
            gcols[2],
            base_id.with(("value", row_count)),
            &mut ghost_val,
            "Add value…",
            true,
            false,
            None,
        );
        let g_val_ac = maybe_var_autocomplete(
            ui,
            palette,
            g_val.id,
            gcols[2],
            g_val.has_focus(),
            &mut ghost_val,
            active_vars,
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(gcols[3]), |ui| {
            ui.centered_and_justified(|ui| {
                ui.checkbox(&mut ghost_secret, "");
            });
        });

        if (g_name.changed() || g_val.changed() || g_val_ac)
            && (!ghost_name.is_empty() || !ghost_val.is_empty())
        {
            let mut new_var = Variable::new(ghost_name, ghost_val);
            new_var.secret = ghost_secret;
            variables.push(new_var);
            changed = true;
        }
    });

    changed
}

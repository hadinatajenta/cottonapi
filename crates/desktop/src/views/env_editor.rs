use cottonapi_core::Variable;
use eframe::egui::{self, CornerRadius, RichText, Stroke, Ui};

use crate::state::{EnvTabState, WorkspaceState};
use crate::theme::Palette;
use crate::ui_kit::{
    caption, col_rects, draw_table_row_frame, icon, icon_button, pill, primary_button,
    secondary_button, table_cell_text, table_container, table_header_cell,
};
use crate::views::UiAction;

pub fn render(
    ui: &mut Ui,
    palette: Palette,
    state: &mut WorkspaceState,
    env_tab: &EnvTabState,
    actions: &mut Vec<UiAction>,
) {
    let is_active = state.active_env.as_deref() == Some(env_tab.env_name.as_str());
    let collection_label = env_tab
        .collection_idx
        .and_then(|idx| state.collections.get(idx))
        .map(|entry| entry.collection.name.clone())
        .unwrap_or_else(|| String::from("Global Environment"));

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&env_tab.env_name)
                        .size(16.0)
                        .strong()
                        .color(palette.text_primary),
                );
                if is_active {
                    pill(ui, "Active", palette.success);
                }
            });
            caption(ui, palette, collection_label);
        });

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if is_active {
                if secondary_button(ui, palette, icon::CHECK_CIRCLE, "Active Environment", true)
                    .clicked()
                {
                    state.active_env = None;
                    actions.push(UiAction::PersistWorkspace);
                }
            } else if primary_button(
                ui,
                palette,
                icon::CHECK,
                "Set as Active Environment",
                true,
            )
            .clicked()
            {
                state.active_env = Some(env_tab.env_name.clone());
                actions.push(UiAction::PersistWorkspace);
            }
        });
    });

    ui.add_space(10.0);
    ui.painter().hline(
        ui.available_rect_before_wrap().x_range(),
        ui.cursor().top(),
        Stroke::new(1.0, palette.divider),
    );
    ui.add_space(10.0);

    let mut changed = false;
    let Some(env) = state.find_environment_mut(env_tab.collection_idx, &env_tab.env_name) else {
        caption(ui, palette, "Environment no longer exists.");
        return;
    };

    let avail = (ui.available_width() - 12.0).max(320.0);
    let inner_w = (avail - 2.0).max(318.0);
    let check_w = 34.0;
    let secret_w = 64.0;
    let del_w = 34.0;
    let text_w = (inner_w - check_w - secret_w - del_w).max(120.0);
    let key_w = (text_w * 0.36).max(80.0);
    let val_w = (text_w - key_w).max(100.0);
    let col_widths = [check_w, key_w, val_w, secret_w, del_w];
    let row_count = env.variables.len();
    let base_id = ui.make_persistent_id(("env_vars_table", env_tab.id));

    egui::ScrollArea::vertical()
        .id_salt(("env_vars_scroll", env_tab.id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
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

                let all_enabled = !env.variables.is_empty() && env.variables.iter().all(|v| v.enabled);
                let mut toggle_all = all_enabled;
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(hcols[0]), |ui| {
                    ui.centered_and_justified(|ui| {
                        if !env.variables.is_empty() && ui.checkbox(&mut toggle_all, "").changed() {
                            for v in env.variables.iter_mut() {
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
                for (idx, var) in env.variables.iter_mut().enumerate() {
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

                    if table_cell_text(
                        ui,
                        palette,
                        cols[2],
                        base_id.with(("value", idx)),
                        &mut var.value,
                        "value",
                        true,
                        var.secret,
                        None,
                    )
                    .changed()
                    {
                        changed = true;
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
                    env.variables.remove(idx);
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
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(gcols[3]), |ui| {
                    ui.centered_and_justified(|ui| {
                        ui.checkbox(&mut ghost_secret, "");
                    });
                });

                if (g_name.changed() || g_val.changed())
                    && (!ghost_name.is_empty() || !ghost_val.is_empty())
                {
                    let mut new_var = Variable::new(ghost_name, ghost_val);
                    new_var.secret = ghost_secret;
                    env.variables.push(new_var);
                    changed = true;
                }
            });
        });

    if changed {
        actions.push(UiAction::PersistWorkspace);
    }
}

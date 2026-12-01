use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use eframe::egui::{self, Color32, CornerRadius, Margin, Rect, RichText, Sense, Stroke, Ui};

use crate::contract_map::{self, ContractPaths};
use crate::state::{
    ContractDatabase, ContractFinding, ContractGraphView, ContractTable, ContractUiState,
    EndpointContract, EndpointInfo, FieldMapping, ToastTone, UnmappedEndpoint, WorkspaceState,
};
use crate::theme::{Palette, RADIUS_CARD, RADIUS_CONTROL};
use crate::ui_kit::{
    caption, col_rects, draw_table_row_frame, field_label, ghost_button, icon, icon_button,
    method_badge, pill, primary_button, secondary_button, table_container, table_header_cell,
};
use crate::views::UiAction;

const COTTON_DATA_APP: &str = "CottonData";
const COTTON_MD_APP: &str = "CottonMD";
const ORPHAN_TABLE_LIMIT: usize = 50;
const FINDING_GROUP_LIMIT: usize = 50;
const SEVERITY_GROUPS: [(&str, &str); 3] = [("high", "High"), ("medium", "Medium"), ("low", "Low")];

struct SetupContext<'a> {
    collection_idx: usize,
    collection_name: &'a str,
    paths: &'a ContractPaths,
    has_graph: bool,
}

struct GraphContext<'a> {
    collection_idx: usize,
    collection_name: &'a str,
    paths: &'a ContractPaths,
    graph: &'a ContractGraphView,
}

pub fn render(
    ui: &mut Ui,
    palette: Palette,
    state: &mut WorkspaceState,
    collection_idx: usize,
    actions: &mut Vec<UiAction>,
) {
    let Some((collection_name, source_path)) = state
        .collections
        .get(collection_idx)
        .map(|entry| (entry.collection.name.clone(), entry.source_path.clone()))
    else {
        caption(ui, palette, "Collection no longer exists.");
        return;
    };

    let default_paths =
        contract_map::paths_for(&collection_name, source_path.as_deref(), None);
    if !state.contracts_cache.contains_key(&collection_idx)
        && default_paths.graph_json.is_file()
    {
        if let Ok(raw) = fs::read_to_string(&default_paths.graph_json) {
            if let Ok(graph) = serde_json::from_str::<ContractGraphView>(&raw) {
                state.contracts_cache.insert(collection_idx, graph);
            }
        }
    }

    let has_graph = state.contracts_cache.contains_key(&collection_idx);
    let mut toast: Option<(ToastTone, String)> = None;
    let ui_state = state.contracts_ui.entry(collection_idx).or_default();
    let paths = contract_map::paths_for(
        &collection_name,
        source_path.as_deref(),
        ui_state.report_dir.as_deref(),
    );

    if !has_graph || ui_state.show_setup {
        let context = SetupContext {
            collection_idx,
            collection_name: &collection_name,
            paths: &paths,
            has_graph,
        };
        render_setup(ui, palette, &context, ui_state, actions, &mut toast);
    } else if let Some(graph) = state.contracts_cache.get(&collection_idx) {
        let context = GraphContext {
            collection_idx,
            collection_name: &collection_name,
            paths: &paths,
            graph,
        };
        render_graph(ui, palette, &context, ui_state, &mut toast);
    }

    if let Some((tone, message)) = toast {
        state.set_toast(tone, message);
    }
}

fn render_setup(
    ui: &mut Ui,
    palette: Palette,
    context: &SetupContext<'_>,
    ui_state: &mut ContractUiState,
    actions: &mut Vec<UiAction>,
    toast: &mut Option<(ToastTone, String)>,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(icon::GRAPH).size(18.0).color(palette.accent));
        ui.label(
            RichText::new("Contract mapping")
                .size(16.0)
                .strong()
                .color(palette.text_primary),
        );
        if context.has_graph {
            pill(ui, "Regenerate", palette.warning);
        } else {
            pill(ui, "Not generated", palette.text_muted);
        }
    });

    ui.add_space(8.0);
    ui.scope(|ui| {
        ui.set_max_width(720.0);
        ui.label(
            RichText::new(
                format!(
                    "Map the endpoints in `{}` to database tables. CottonAPI writes the collection to disk, runs `cotton contract map` against one or more schema JSON files, and renders the returned graph here.",
                    context.collection_name
                ),
            )
            .size(13.0)
            .color(palette.text_primary),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Minimum to run: CottonAPI + one schema JSON + the cotton CLI. CottonData and CottonMD are optional; output files are named after this collection.",
            )
            .size(12.0)
            .color(palette.text_muted),
        );
    });
    ui.add_space(6.0);

    if context.has_graph
        && ghost_button(ui, palette, icon::ARROW_LEFT, "Back to graph", true).clicked()
    {
        ui_state.show_setup = false;
    }

    let cotton_data = find_app(COTTON_DATA_APP);
    let cotton_md = find_app(COTTON_MD_APP);
    let binary = ui_state
        .binary_path
        .clone()
        .filter(|path| path.is_file())
        .or_else(find_cotton_binary);

    ui.add_space(10.0);
    egui::Frame::new()
        .fill(palette.bg_card)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;

            checklist_row(
                ui,
                palette,
                icon::DATABASE,
                COTTON_DATA_APP,
                if cotton_data.is_some() {
                    "Exports database schema JSON for the contract map."
                } else {
                    "Not installed. Export schema JSON with another tool, or select an existing schema JSON below."
                },
                if cotton_data.is_some() {
                    ("Installed", palette.success)
                } else {
                    ("Optional", palette.text_muted)
                },
                |ui| {
                    if cotton_data.is_some()
                        && secondary_button(
                            ui,
                            palette,
                            icon::ARROW_SQUARE_OUT,
                            "Open CottonData",
                            true,
                        )
                        .clicked()
                    {
                        *toast = Some(toast_from(
                            launch_app(COTTON_DATA_APP, None),
                            "Opening CottonData",
                        ));
                    }
                },
            );

            divider(ui, palette);

            checklist_row(
                ui,
                palette,
                icon::TERMINAL,
                "cotton CLI",
                if let Some(path) = &binary {
                    format!("Detected at {}. Required to generate the graph.", path.display())
                } else {
                    String::from(
                        "Not found. Install the cotton CLI from the Cotton release, or build cotton-rs with `cargo build --release -p cotton-cli`, then locate the binary.",
                    )
                },
                if binary.is_some() {
                    ("Ready", palette.success)
                } else {
                    ("Required", palette.warning)
                },
                |ui| {
                    let label = if binary.is_some() {
                        "Change cotton binary…"
                    } else {
                        "Locate cotton…"
                    };
                    if secondary_button(ui, palette, icon::MAGNIFYING_GLASS, label, true).clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .set_title("Locate the cotton CLI")
                            .pick_file()
                        {
                            ui_state.binary_path = Some(path);
                        }
                    }
                },
            );

            divider(ui, palette);

            checklist_row(
                ui,
                palette,
                icon::NOTE,
                COTTON_MD_APP,
                if cotton_md.is_some() {
                    "Installed. Opens the generated Markdown report as a vault note."
                } else {
                    "Optional. The report is still written as Markdown on disk, and this tab reads the graph JSON directly."
                },
                if cotton_md.is_some() {
                    ("Installed", palette.success)
                } else {
                    ("Optional", palette.text_muted)
                },
                |_ui| {},
            );
        });

    ui.add_space(10.0);
    egui::CollapsingHeader::new(
        RichText::new("Setup guide")
            .size(12.5)
            .strong()
            .color(palette.text_primary),
    )
    .id_salt(("contract_setup_guide", context.collection_idx))
    .show(ui, |ui| {
        caption(
            ui,
            palette,
            "0. Install CottonData if you need to export a schema, and the cotton CLI if it is not detected above.",
        );
        caption(
            ui,
            palette,
            "1. In CottonData, right-click the database the service actually uses and choose Export schema JSON… Check the service config if you are unsure.",
        );
        caption(
            ui,
            palette,
            "2. Select the exported JSON files below. Use one file per database profile.",
        );
        caption(
            ui,
            palette,
            "3. Click Generate contract. CottonAPI runs the cotton CLI and writes the graph next to this collection.",
        );
        caption(
            ui,
            palette,
            "4. Optional: open the Markdown report in CottonMD, or any Markdown editor.",
        );
        caption(
            ui,
            palette,
            "No CottonData? You can still select a schema JSON produced by another tool.",
        );
    });

    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Schema files")
                .size(12.5)
                .strong()
                .color(palette.text_primary),
        );
        pill(ui, &ui_state.schema_paths.len().to_string(), palette.accent);
    });
    ui.add_space(4.0);

    if ui_state.schema_paths.is_empty() {
        caption(
            ui,
            palette,
            "No schema files selected yet. At least one schema JSON is required.",
        );
    }

    let mut remove_schema: Option<usize> = None;
    for (idx, path) in ui_state.schema_paths.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(icon::FILE_TEXT)
                    .size(12.0)
                    .color(palette.text_muted),
            );
            let label_width = (ui.available_width() - 30.0).max(80.0);
            ui.add_sized(
                egui::vec2(label_width, 20.0),
                egui::Label::new(
                    RichText::new(path.display().to_string())
                        .size(12.0)
                        .monospace()
                        .color(palette.text_primary),
                )
                .truncate()
                .selectable(false),
            )
            .on_hover_text(path.display().to_string());
            if icon_button(ui, palette, icon::X, "Remove schema file").clicked() {
                remove_schema = Some(idx);
            }
        });
    }
    if let Some(idx) = remove_schema {
        ui_state.schema_paths.remove(idx);
    }

    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if secondary_button(ui, palette, icon::FILES, "Select schema JSON files…", true).clicked()
        {
            if let Some(paths) = rfd::FileDialog::new()
                .add_filter("JSON", &["json"])
                .pick_files()
            {
                for path in paths {
                    if !ui_state.schema_paths.contains(&path) {
                        ui_state.schema_paths.push(path);
                    }
                }
            }
        }
        if secondary_button(
            ui,
            palette,
            icon::FILE_TEXT,
            "Select mapping (optional)…",
            true,
        )
        .clicked()
        {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("TOML", &["toml"])
                .pick_file()
            {
                ui_state.mapping_path = Some(path);
            }
        }
        if secondary_button(ui, palette, icon::FOLDER, "Report folder…", true).clicked() {
            if let Some(path) = rfd::FileDialog::new().pick_folder() {
                ui_state.report_dir = Some(path);
            }
        }
    });

    ui.add_space(10.0);
    let mapping_path = ui_state.mapping_path.clone();
    ui.horizontal(|ui| {
        field_label(ui, palette, "Mapping");
        match mapping_path {
            Some(path) => {
                let label_width = (ui.available_width() - 30.0).max(80.0);
                ui.add_sized(
                    egui::vec2(label_width, 20.0),
                    egui::Label::new(
                        RichText::new(path.display().to_string())
                            .size(12.0)
                            .monospace()
                            .color(palette.text_primary),
                    )
                    .truncate()
                    .selectable(false),
                )
                .on_hover_text(path.display().to_string());
                if icon_button(ui, palette, icon::X, "Remove mapping file").clicked() {
                    ui_state.mapping_path = None;
                }
            }
            None => {
                caption(
                    ui,
                    palette,
                    "No override file. cotton infers matches from names and fields.",
                );
            }
        }
    });

    ui.add_space(6.0);
    let report_label_width = (ui.available_width() - 170.0).max(120.0);
    ui.horizontal(|ui| {
        field_label(ui, palette, "Report folder");
        ui.add_sized(
            egui::vec2(report_label_width, 20.0),
            egui::Label::new(
                RichText::new(context.paths.report_dir.display().to_string())
                    .size(11.5)
                    .monospace()
                    .color(palette.text_muted),
            )
            .truncate()
            .selectable(false),
        )
        .on_hover_text(context.paths.report_dir.display().to_string());
    });
    caption(
        ui,
        palette,
        if ui_state.report_dir.is_some() {
            format!(
                "Custom folder. Report file: {}",
                context.paths.report_md.display()
            )
        } else {
            format!(
                "Default folder. Report file: {}",
                context.paths.report_md.display()
            )
        },
    );

    if let Some(error) = &ui_state.error {
        ui.add_space(10.0);
        egui::Frame::new()
            .fill(palette.danger.gamma_multiply(0.08))
            .stroke(Stroke::new(1.0, palette.danger.gamma_multiply(0.4)))
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(icon::WARNING_CIRCLE)
                            .size(14.0)
                            .color(palette.danger),
                    );
                    ui.add(
                        egui::Label::new(RichText::new(error).size(12.0).color(palette.danger))
                            .wrap(),
                    );
                });
            });
    }

    ui.add_space(12.0);
    ui.horizontal_wrapped(|ui| {
        let can_generate = !ui_state.schema_paths.is_empty() && binary.is_some();
        if primary_button(
            ui,
            palette,
            icon::MAGIC_WAND,
            "Generate contract",
            can_generate,
        )
        .clicked()
        {
            actions.push(UiAction::GenerateContract {
                collection_idx: context.collection_idx,
                schema_paths: ui_state.schema_paths.clone(),
                mapping_path: ui_state.mapping_path.clone(),
                report_dir: ui_state.report_dir.clone(),
                binary_path: binary.clone(),
            });
        }
        if can_generate {
            caption(
                ui,
                palette,
                format!("Graph output: {}", context.paths.graph_json.display()),
            );
        } else if ui_state.schema_paths.is_empty() {
            caption(ui, palette, "Select at least one schema JSON to generate.");
        } else {
            caption(ui, palette, "Locate the cotton CLI to generate.");
        }
    });
}

fn render_graph(
    ui: &mut Ui,
    palette: Palette,
    context: &GraphContext<'_>,
    ui_state: &mut ContractUiState,
    toast: &mut Option<(ToastTone, String)>,
) {
    let graph = context.graph;
    let api_name = if graph.api.name.is_empty() {
        context.collection_name
    } else {
        graph.api.name.as_str()
    };

    ui.horizontal(|ui| {
        ui.label(RichText::new(icon::GRAPH).size(18.0).color(palette.accent));
        ui.label(
            RichText::new(api_name)
                .size(16.0)
                .strong()
                .color(palette.text_primary),
        );
        pill(ui, "Generated", palette.success);
    });
    let mut meta = Vec::new();
    if !graph.generated_at.is_empty() {
        meta.push(format!("Generated {}", graph.generated_at));
    }
    if !graph.api.source.is_empty() {
        meta.push(format!("Source {}", graph.api.source));
    }
    if graph.version > 0 {
        meta.push(format!("Graph v{}", graph.version));
    }
    if !meta.is_empty() {
        caption(ui, palette, meta.join(" · "));
    }

    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if secondary_button(ui, palette, icon::ARROW_CLOCKWISE, "Regenerate", true).clicked() {
            ui_state.show_setup = true;
        }
        if primary_button(ui, palette, icon::FILE_TEXT, "Open report", true).clicked() {
            *toast = Some(open_report(
                &context.paths.report_md,
                &context.paths.report_dir,
            ));
        }
        if find_app(COTTON_MD_APP).is_some()
            && ghost_button(ui, palette, icon::BOOK_OPEN, "Open in CottonMD", true).clicked()
        {
            *toast = Some(toast_from(
                launch_app(COTTON_MD_APP, Some(&context.paths.report_dir)),
                "Opening CottonMD",
            ));
        }
        if ghost_button(ui, palette, icon::FOLDER_OPEN, "Reveal report folder", true).clicked() {
            *toast = Some(toast_from(
                open_path(&context.paths.report_dir),
                "Opened the report folder",
            ));
        }
    });

    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        let endpoint_count = if graph.api.endpoints > 0 {
            graph.api.endpoints
        } else {
            graph.contracts.len() + graph.unmapped_endpoints.len()
        };
        pill(ui, &format!("{} Endpoints", endpoint_count), palette.accent);
        pill(
            ui,
            &format!("{} Mapped", graph.summary.mapped),
            palette.success,
        );
        pill(
            ui,
            &format!("{} Manual", graph.summary.manual),
            palette.info,
        );
        pill(
            ui,
            &format!("{} Unmapped", graph.summary.unmapped),
            palette.warning,
        );
        pill(
            ui,
            &format!("{} Findings", graph.summary.findings),
            palette.text_primary,
        );
        pill(ui, &format!("{} High", graph.summary.high), palette.danger);
        pill(
            ui,
            &format!("{} Medium", graph.summary.medium),
            palette.warning,
        );
        pill(ui, &format!("{} Low", graph.summary.low), palette.info);
    });

    section_title(
        ui,
        palette,
        "Databases",
        Some(format!("{} profiles", graph.databases.len())),
    );
    render_databases(ui, palette, &graph.databases);

    section_title(
        ui,
        palette,
        "Endpoint map",
        Some(format!("{} mapped", graph.contracts.len())),
    );
    render_endpoint_map(ui, palette, context.collection_idx, &graph.contracts);

    let finding_count: usize = graph
        .contracts
        .iter()
        .map(|contract| contract.findings.len())
        .sum();
    section_title(
        ui,
        palette,
        "Findings by severity",
        Some(format!("{finding_count} endpoint findings")),
    );
    if finding_count == 0 {
        caption(ui, palette, "No findings were reported for this graph.");
    } else {
        render_graph_findings(ui, palette, graph);
    }

    section_title(
        ui,
        palette,
        "Unmapped endpoints",
        Some(format!("{}", graph.unmapped_endpoints.len())),
    );
    render_unmapped_endpoints(ui, palette, &graph.unmapped_endpoints);

    ui.add_space(14.0);
    render_orphan_tables(ui, palette, context.collection_idx, &graph.orphan_tables);
    ui.add_space(20.0);
}

fn render_databases(ui: &mut Ui, palette: Palette, databases: &[ContractDatabase]) {
    if databases.is_empty() {
        caption(
            ui,
            palette,
            "No database profiles were included in the graph.",
        );
        return;
    }

    let avail = (ui.available_width() - 12.0).max(320.0);
    let inner_w = (avail - 2.0).max(318.0);
    let profile_w = inner_w * 0.24;
    let engine_w = inner_w * 0.14;
    let server_w = inner_w * 0.22;
    let database_w = inner_w * 0.20;
    let tables_w = inner_w - profile_w - engine_w - server_w - database_w;
    let col_widths = [profile_w, engine_w, server_w, database_w, tables_w];

    table_container(ui, palette, avail, |ui| {
        let header_rect = draw_table_row_frame(
            ui,
            palette,
            inner_w,
            28.0,
            &col_widths,
            palette.bg_surface,
            true,
        );
        let header_cols = col_rects(header_rect, &col_widths);
        table_header_cell(ui, palette, header_cols[0], "PROFILE");
        table_header_cell(ui, palette, header_cols[1], "ENGINE");
        table_header_cell(ui, palette, header_cols[2], "SERVER");
        table_header_cell(ui, palette, header_cols[3], "DATABASE");
        table_header_cell(ui, palette, header_cols[4], "TABLES");

        for (idx, database) in databases.iter().enumerate() {
            let row_bg = if idx % 2 == 0 {
                palette.bg_card
            } else {
                palette.row_alt
            };
            let row_rect =
                draw_table_row_frame(ui, palette, inner_w, 30.0, &col_widths, row_bg, true);
            let cols = col_rects(row_rect, &col_widths);
            table_cell_label(ui, cols[0], &database.profile, true, palette.text_primary);
            table_cell_label(ui, cols[1], &database.engine, false, palette.text_muted);
            table_cell_label(ui, cols[2], &database.server, true, palette.text_muted);
            table_cell_label(ui, cols[3], &database.database, true, palette.text_primary);
            table_cell_label(
                ui,
                cols[4],
                &database.tables.to_string(),
                true,
                palette.text_muted,
            );
        }
    });
}

fn render_endpoint_map(
    ui: &mut Ui,
    palette: Palette,
    collection_idx: usize,
    contracts: &[EndpointContract],
) {
    if contracts.is_empty() {
        caption(ui, palette, "No endpoints were mapped to a table.");
        return;
    }

    let avail = (ui.available_width() - 12.0).max(320.0);
    let inner_w = (avail - 2.0).max(318.0);
    let method_w = 66.0;
    let confidence_w = 70.0;
    let findings_w = 76.0;
    let caret_w = 22.0;
    let flexible_w = (inner_w - method_w - confidence_w - findings_w - caret_w).max(0.0);
    let table_w = flexible_w * 0.34;
    let endpoint_w = flexible_w - table_w;
    let col_widths = [
        method_w,
        endpoint_w,
        table_w,
        confidence_w,
        findings_w,
        caret_w,
    ];

    table_container(ui, palette, avail, |ui| {
        let header_rect = draw_table_row_frame(
            ui,
            palette,
            inner_w,
            28.0,
            &col_widths,
            palette.bg_surface,
            true,
        );
        let header_cols = col_rects(header_rect, &col_widths);
        table_header_cell(ui, palette, header_cols[0], "METHOD");
        table_header_cell(ui, palette, header_cols[1], "ENDPOINT");
        table_header_cell(ui, palette, header_cols[2], "TABLE");
        table_header_cell(ui, palette, header_cols[3], "CONF");
        table_header_cell(ui, palette, header_cols[4], "FINDINGS");

        for (idx, contract) in contracts.iter().enumerate() {
            let row_id = ui.make_persistent_id(("contract_endpoint", collection_idx, idx));
            let was_expanded = ui
                .data(|data| data.get_temp::<bool>(row_id))
                .unwrap_or(false);
            let row_bg = if idx % 2 == 0 {
                palette.bg_card
            } else {
                palette.row_alt
            };
            let row_rect =
                draw_table_row_frame(ui, palette, inner_w, 38.0, &col_widths, row_bg, true);
            let response = ui.interact(row_rect, row_id.with("toggle"), Sense::click());
            if response.hovered() {
                ui.painter().rect_filled(
                    row_rect,
                    CornerRadius::ZERO,
                    palette.bg_hover.gamma_multiply(0.45),
                );
            }
            response
                .clone()
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!(
                    "{} on {}",
                    endpoint_label(&contract.endpoint),
                    table_label(&contract.table)
                ));
            let is_expanded = if response.clicked() {
                ui.data_mut(|data| data.insert_temp(row_id, !was_expanded));
                !was_expanded
            } else {
                was_expanded
            };

            let cols = col_rects(row_rect, &col_widths);
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(cols[0]), |ui| {
                ui.horizontal_centered(|ui| {
                    method_badge(ui, palette, &contract.endpoint.method);
                });
            });
            table_cell_label(
                ui,
                cols[1],
                &endpoint_label(&contract.endpoint),
                true,
                palette.text_primary,
            );
            table_cell_label(
                ui,
                cols[2],
                &table_label(&contract.table),
                true,
                palette.text_muted,
            );
            table_cell_label(
                ui,
                cols[3],
                &format!("{:.0}%", (contract.confidence * 100.0).clamp(0.0, 100.0)),
                true,
                confidence_color(palette, contract.confidence),
            );
            table_cell_label(
                ui,
                cols[4],
                &contract.findings.len().to_string(),
                true,
                findings_color(palette, &contract.findings),
            );
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(cols[5]), |ui| {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new(if is_expanded {
                            icon::CARET_DOWN
                        } else {
                            icon::CARET_RIGHT
                        })
                        .size(10.0)
                        .color(palette.text_muted),
                    );
                });
            });

            if is_expanded {
                render_contract_details(ui, palette, contract);
            }
        }
    });
}

fn render_contract_details(ui: &mut Ui, palette: Palette, contract: &EndpointContract) {
    egui::Frame::new()
        .fill(palette.bg_surface)
        .stroke(Stroke::new(1.0, palette.divider))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);

            ui.horizontal_wrapped(|ui| {
                for matched in &contract.matched_by {
                    pill(ui, matched, palette.info);
                }
                for tag in &contract.endpoint.tags {
                    pill(ui, tag, palette.violet);
                }
                if !contract.endpoint.name.is_empty()
                    && contract.endpoint.name != contract.endpoint.key
                {
                    caption(ui, palette, format!("Name {}", contract.endpoint.name));
                }
                if !contract.endpoint.source.is_empty() {
                    caption(ui, palette, format!("Source {}", contract.endpoint.source));
                }
            });

            field_label(ui, palette, "Field mappings");
            render_field_mappings(ui, palette, &contract.fields);

            ui.add_space(4.0);
            field_label(
                ui,
                palette,
                &format!("Findings ({})", contract.findings.len()),
            );
            if contract.findings.is_empty() {
                caption(ui, palette, "No findings for this endpoint.");
            } else {
                render_contract_findings(ui, palette, &contract.findings);
            }
        });
    ui.add_space(8.0);
}

fn render_field_mappings(ui: &mut Ui, palette: Palette, fields: &[FieldMapping]) {
    if fields.is_empty() {
        caption(ui, palette, "No request fields were detected.");
        return;
    }

    let inner_w = ui.available_width().max(280.0);
    let field_w = inner_w * 0.20;
    let location_w = inner_w * 0.09;
    let json_w = inner_w * 0.12;
    let column_w = inner_w * 0.20;
    let db_w = inner_w * 0.17;
    let status_w = inner_w - field_w - location_w - json_w - column_w - db_w;
    let col_widths = [field_w, location_w, json_w, column_w, db_w, status_w];

    let header_rect = draw_table_row_frame(
        ui,
        palette,
        inner_w,
        26.0,
        &col_widths,
        palette.bg_card,
        true,
    );
    let header_cols = col_rects(header_rect, &col_widths);
    table_header_cell(ui, palette, header_cols[0], "FIELD");
    table_header_cell(ui, palette, header_cols[1], "LOC");
    table_header_cell(ui, palette, header_cols[2], "TYPE");
    table_header_cell(ui, palette, header_cols[3], "COLUMN");
    table_header_cell(ui, palette, header_cols[4], "DB TYPE");
    table_header_cell(ui, palette, header_cols[5], "STATUS");

    for (idx, field) in fields.iter().enumerate() {
        let row_bg = if idx % 2 == 0 {
            palette.bg_card
        } else {
            palette.row_alt
        };
        let row_rect = draw_table_row_frame(ui, palette, inner_w, 28.0, &col_widths, row_bg, true);
        let cols = col_rects(row_rect, &col_widths);
        table_cell_label(
            ui,
            cols[0],
            field.request_field.as_deref().unwrap_or("-"),
            true,
            palette.text_primary,
        );
        table_cell_label(
            ui,
            cols[1],
            if field.location.is_empty() {
                "-"
            } else {
                &field.location
            },
            false,
            palette.text_muted,
        );
        table_cell_label(
            ui,
            cols[2],
            field.json_type.as_deref().unwrap_or("-"),
            true,
            palette.text_muted,
        );
        table_cell_label(
            ui,
            cols[3],
            field.column.as_deref().unwrap_or("-"),
            true,
            palette.text_primary,
        );
        table_cell_label(
            ui,
            cols[4],
            field.db_type.as_deref().unwrap_or("-"),
            true,
            palette.text_muted,
        );
        let mut status = pretty_status(&field.status);
        if field.nullable.unwrap_or(false) {
            status.push_str(" / null");
        }
        let status_color = field_status_color(palette, &field.status);
        ui.allocate_new_ui(
            egui::UiBuilder::new().max_rect(cols[5].shrink2(egui::vec2(4.0, 0.0))),
            |ui| {
                ui.horizontal_centered(|ui| {
                    pill(ui, &status, status_color);
                });
            },
        );
    }
}

fn render_contract_findings(ui: &mut Ui, palette: Palette, findings: &[ContractFinding]) {
    for (severity_key, severity_label) in SEVERITY_GROUPS {
        let matching: Vec<&ContractFinding> = findings
            .iter()
            .filter(|finding| finding.severity.eq_ignore_ascii_case(severity_key))
            .collect();
        if matching.is_empty() {
            continue;
        }
        pill(
            ui,
            &format!("{severity_label} ({})", matching.len()),
            severity_color(palette, severity_key),
        );
        for finding in matching.iter().take(FINDING_GROUP_LIMIT) {
            render_finding_row(ui, palette, finding, None);
        }
        if matching.len() > FINDING_GROUP_LIMIT {
            caption(
                ui,
                palette,
                format!(
                    "Showing {} of {} {severity_label} findings.",
                    FINDING_GROUP_LIMIT,
                    matching.len()
                ),
            );
        }
    }
}

fn render_graph_findings(ui: &mut Ui, palette: Palette, graph: &ContractGraphView) {
    for (severity_key, severity_label) in SEVERITY_GROUPS {
        let matching: Vec<(&EndpointContract, &ContractFinding)> = graph
            .contracts
            .iter()
            .flat_map(|contract| {
                contract
                    .findings
                    .iter()
                    .filter(|finding| finding.severity.eq_ignore_ascii_case(severity_key))
                    .map(move |finding| (contract, finding))
            })
            .collect();
        if matching.is_empty() {
            continue;
        }
        pill(
            ui,
            &format!("{severity_label} ({})", matching.len()),
            severity_color(palette, severity_key),
        );
        for (contract, finding) in matching.iter().take(FINDING_GROUP_LIMIT) {
            let endpoint = endpoint_label(&contract.endpoint);
            let table = table_label(&contract.table);
            render_finding_row(ui, palette, finding, Some((&endpoint, &table)));
        }
        if matching.len() > FINDING_GROUP_LIMIT {
            caption(
                ui,
                palette,
                format!(
                    "Showing {} of {} {severity_label} findings.",
                    FINDING_GROUP_LIMIT,
                    matching.len()
                ),
            );
        }
    }
}

fn render_finding_row(
    ui: &mut Ui,
    palette: Palette,
    finding: &ContractFinding,
    context: Option<(&str, &str)>,
) {
    let color = severity_color(palette, &finding.severity);
    ui.horizontal(|ui| {
        ui.label(RichText::new(icon::WARNING_CIRCLE).size(11.0).color(color));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.add(
                egui::Label::new(
                    RichText::new(&finding.message)
                        .size(12.0)
                        .color(palette.text_primary),
                )
                .wrap(),
            );
            let mut details = Vec::new();
            if let Some((endpoint, table)) = context {
                details.push(format!("{endpoint} -> {table}"));
            }
            if let Some(column) = &finding.column {
                details.push(format!("column {column}"));
            }
            if let Some(field) = &finding.request_field {
                details.push(format!("field {field}"));
            }
            if !finding.code.is_empty() {
                details.push(finding.code.clone());
            }
            if !details.is_empty() {
                caption(ui, palette, details.join(" · "));
            }
        });
    });
}

fn render_unmapped_endpoints(ui: &mut Ui, palette: Palette, unmapped: &[UnmappedEndpoint]) {
    if unmapped.is_empty() {
        caption(ui, palette, "Every endpoint reached a table.");
        return;
    }

    for endpoint in unmapped {
        egui::Frame::new()
            .fill(palette.bg_card)
            .stroke(Stroke::new(1.0, palette.border))
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    method_badge(ui, palette, &endpoint.endpoint.method);
                    ui.add(
                        egui::Label::new(
                            RichText::new(endpoint_label(&endpoint.endpoint))
                                .size(12.0)
                                .monospace()
                                .color(palette.text_primary),
                        )
                        .truncate()
                        .selectable(false),
                    );
                    for tag in &endpoint.endpoint.tags {
                        pill(ui, tag, palette.violet);
                    }
                });
                if !endpoint.endpoint.name.is_empty()
                    && endpoint.endpoint.name != endpoint.endpoint.key
                {
                    caption(ui, palette, endpoint.endpoint.name.clone());
                }
                if !endpoint.reason.is_empty() {
                    caption(ui, palette, format!("Reason: {}", endpoint.reason));
                }
                if !endpoint.endpoint.source.is_empty() {
                    caption(ui, palette, format!("Source: {}", endpoint.endpoint.source));
                }
                if endpoint.candidates.is_empty() {
                    caption(ui, palette, "No candidate tables were found.");
                } else {
                    ui.horizontal_wrapped(|ui| {
                        for candidate in &endpoint.candidates {
                            pill(
                                ui,
                                &format!(
                                    "{} {:.0}%",
                                    table_label(&candidate.table),
                                    (candidate.score * 100.0).clamp(0.0, 100.0)
                                ),
                                palette.text_muted,
                            );
                        }
                    });
                }
            });
        ui.add_space(8.0);
    }
}

fn render_orphan_tables(
    ui: &mut Ui,
    palette: Palette,
    collection_idx: usize,
    tables: &[ContractTable],
) {
    let title = format!("Orphan tables ({})", tables.len());
    egui::CollapsingHeader::new(
        RichText::new(title)
            .size(12.5)
            .strong()
            .color(palette.text_primary),
    )
    .id_salt(("contract_orphans", collection_idx))
    .show(ui, |ui| {
        if tables.is_empty() {
            caption(
                ui,
                palette,
                "Every discovered table is mapped to at least one endpoint.",
            );
            return;
        }
        for table in tables.iter().take(ORPHAN_TABLE_LIMIT) {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(icon::TABLE)
                        .size(12.0)
                        .color(palette.text_muted),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(table_label(table))
                            .size(12.0)
                            .monospace()
                            .color(palette.text_primary),
                    )
                    .truncate()
                    .selectable(false),
                );
                if !table.schema.is_empty() {
                    caption(ui, palette, format!("schema {}", table.schema));
                }
            });
        }
        if tables.len() > ORPHAN_TABLE_LIMIT {
            caption(
                ui,
                palette,
                format!(
                    "Showing {} of {} orphan tables.",
                    ORPHAN_TABLE_LIMIT,
                    tables.len()
                ),
            );
        }
    });
}

fn checklist_row(
    ui: &mut Ui,
    palette: Palette,
    glyph: &str,
    title: &str,
    detail: impl Into<String>,
    status: (&str, Color32),
    action: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(glyph).size(16.0).color(palette.accent));
        ui.label(
            RichText::new(title)
                .size(13.0)
                .strong()
                .color(palette.text_primary),
        );
        pill(ui, status.0, status.1);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), action);
    });
    ui.add_space(2.0);
    ui.add(
        egui::Label::new(
            RichText::new(detail.into())
                .size(11.5)
                .color(palette.text_muted),
        )
        .wrap(),
    );
    ui.add_space(2.0);
}

fn section_title(ui: &mut Ui, palette: Palette, title: &str, meta: Option<String>) {
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .size(12.5)
                .strong()
                .color(palette.text_primary),
        );
        if let Some(meta) = meta {
            caption(ui, palette, meta);
        }
    });
    ui.add_space(4.0);
}

fn divider(ui: &mut Ui, palette: Palette) {
    ui.add_space(8.0);
    let rect = ui.available_rect_before_wrap();
    ui.painter().hline(
        rect.x_range(),
        ui.cursor().top(),
        Stroke::new(1.0, palette.divider),
    );
    ui.add_space(8.0);
}

fn table_cell_label(ui: &mut Ui, cell_rect: Rect, text: &str, is_mono: bool, color: Color32) {
    let inner = cell_rect.shrink2(egui::vec2(8.0, 0.0));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.horizontal_centered(|ui| {
            let mut content = RichText::new(text).size(11.5).color(color);
            if is_mono {
                content = content.monospace();
            }
            ui.add(egui::Label::new(content).truncate().selectable(false));
        });
    });
}

fn endpoint_label(endpoint: &EndpointInfo) -> String {
    if !endpoint.key.is_empty() {
        endpoint.key.clone()
    } else {
        format!("{} {}", endpoint.method, endpoint.path)
    }
}

fn table_label(table: &ContractTable) -> String {
    if table.qualified_name.is_empty() {
        if table.name.is_empty() {
            return String::from("-");
        }
        format!("{}.{}", table.profile, table.name)
    } else {
        format!("{}.{}", table.profile, table.qualified_name)
    }
}

fn pretty_status(status: &str) -> String {
    if status.is_empty() {
        String::from("unknown")
    } else {
        status.replace('_', " ")
    }
}

fn confidence_color(palette: Palette, confidence: f64) -> Color32 {
    if confidence >= 0.75 {
        palette.success
    } else if confidence >= 0.5 {
        palette.warning
    } else {
        palette.danger
    }
}

fn findings_color(palette: Palette, findings: &[ContractFinding]) -> Color32 {
    if findings
        .iter()
        .any(|finding| finding.severity.eq_ignore_ascii_case("high"))
    {
        palette.danger
    } else if !findings.is_empty() {
        palette.warning
    } else {
        palette.text_muted
    }
}

fn field_status_color(palette: Palette, status: &str) -> Color32 {
    match status {
        "ok" => palette.success,
        "unknown_field" => palette.warning,
        "missing_column" | "type_mismatch" => palette.danger,
        _ => palette.text_muted,
    }
}

fn severity_color(palette: Palette, severity: &str) -> Color32 {
    if severity.eq_ignore_ascii_case("high") {
        palette.danger
    } else if severity.eq_ignore_ascii_case("medium") {
        palette.warning
    } else if severity.eq_ignore_ascii_case("low") {
        palette.info
    } else {
        palette.text_muted
    }
}

fn find_app(name: &str) -> Option<PathBuf> {
    let bundle = format!("{name}.app");
    let mut candidates = vec![PathBuf::from("/Applications").join(&bundle)];
    if let Some(home) = home_dir() {
        candidates.push(home.join("Applications").join(&bundle));
    }
    candidates.into_iter().find(|path| path.is_dir())
}

fn find_cotton_binary() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(path_value) = std::env::var_os("PATH") {
        candidates.extend(std::env::split_paths(&path_value).map(|dir| dir.join("cotton")));
    }
    if let Some(home) = home_dir() {
        candidates.push(home.join(".local").join("bin").join("cotton"));
        candidates.push(home.join(".cargo").join("bin").join("cotton"));
    }
    candidates.push(PathBuf::from("/usr/local/bin/cotton"));
    candidates.push(PathBuf::from("/opt/homebrew/bin/cotton"));
    candidates.into_iter().find(|path| path.is_file())
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn launch_app(app: &str, target: Option<&Path>) -> Result<(), String> {
    let mut command = Command::new("open");
    command.arg("-a").arg(app);
    if let Some(path) = target {
        command.arg(path);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("Could not open {app}: {err}"))
}

fn open_path(path: &Path) -> Result<(), String> {
    Command::new("open")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("Could not open {}: {err}", path.display()))
}

fn open_report(report_md: &Path, report_dir: &Path) -> (ToastTone, String) {
    if report_md.is_file() {
        return toast_from(open_path(report_md), "Opened the contract report");
    }
    if report_dir.is_dir() {
        return toast_from(
            open_path(report_dir),
            "Report file missing, opened the report folder",
        );
    }
    (
        ToastTone::Error,
        format!("Report not found at {}", report_md.display()),
    )
}

fn toast_from(result: Result<(), String>, success: &str) -> (ToastTone, String) {
    match result {
        Ok(()) => (ToastTone::Info, success.to_string()),
        Err(err) => (ToastTone::Error, err),
    }
}

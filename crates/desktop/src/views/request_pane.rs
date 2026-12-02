use cottonapi_core::{
    ApiKeyPlacement, Assertion, Auth, Body, FormPart, FormPartKind, KeyValue, Method, RawLanguage,
    Scripts, Variable,
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Sense, Stroke,
    StrokeKind, Ui,
};

use crate::autocomplete::{
    consumed_enter_for, is_popup_active_for, maybe_assertion_autocomplete, maybe_var_autocomplete,
    maybe_var_hover_tooltip,
};
use crate::highlight::{highlight_json, highlight_plain, highlight_xml};
use crate::state::{
    pretty_json_if_valid, sync_path_params_from_url, sync_query_to_url, sync_url_to_query,
    RequestTab, RequestTabState, ScriptSubTab,
};
use crate::theme::{
    highlight_colors, highlight_template_vars, method_color, Palette, RADIUS_CONTROL,
};
use crate::ui_kit::{
    caption, col_rects, danger_button, draw_table_row_frame, field_label, ghost_button, icon,
    icon_button, kv_table, password_input_output, pill, primary_button, secondary_button,
    show_sized_text_edit, styled_text_input, styled_text_input_output, table_cell_text,
    table_cell_text_output, table_container, table_header_cell, underline_tab, KvTableConfig,
};
use crate::views::UiAction;

const HTTP_METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

pub fn render(
    ui: &mut Ui,
    palette: Palette,
    is_dark: bool,
    tab: &mut RequestTabState,
    active_vars: &[Variable],
    actions: &mut Vec<UiAction>,
) {
    render_request_bar(ui, palette, tab, active_vars, actions);
    ui.add_space(6.0);
    render_request_tabs(ui, palette, tab);
    ui.painter().hline(
        ui.available_rect_before_wrap().x_range(),
        ui.cursor().top(),
        Stroke::new(1.0, palette.divider),
    );
    ui.add_space(8.0);

    egui::ScrollArea::vertical()
        .id_salt(("request_tab_body", tab.id))
        .auto_shrink([false, false])
        .show(ui, |ui| match tab.active_req_tab {
            RequestTab::Params => render_params_tab(ui, palette, tab, active_vars),
            RequestTab::Headers => render_headers_tab(ui, palette, tab, active_vars),
            RequestTab::Body => render_body_tab(ui, palette, is_dark, tab, active_vars),
            RequestTab::Auth => render_auth_tab(ui, palette, tab, active_vars),
            RequestTab::Script => render_script_tab(ui, palette, tab, active_vars),
            RequestTab::Assertions => render_assertions_tab(ui, palette, tab),
            RequestTab::Docs => render_docs_tab(ui, palette, tab),
        });
}

fn render_request_bar(
    ui: &mut Ui,
    palette: Palette,
    tab: &mut RequestTabState,
    active_vars: &[Variable],
    actions: &mut Vec<UiAction>,
) {
    let is_in_flight = tab.in_flight_gen.is_some();

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let actions_w = 152.0;
        let name_w = (ui.available_width() - actions_w).max(100.0);
        let name_id = ui.make_persistent_id(("req_name", tab.id));
        let has_focus = ui.memory(|m| m.has_focus(name_id));
        let cursor_pos = ui.cursor().min;
        let box_rect = egui::Rect::from_min_size(cursor_pos, egui::vec2(name_w, 28.0));
        let hovered = ui.rect_contains_pointer(box_rect);
        let box_fill = if has_focus || hovered {
            palette.bg_surface
        } else {
            Color32::TRANSPARENT
        };
        let box_stroke = if has_focus {
            Stroke::new(1.5, palette.accent)
        } else if hovered {
            Stroke::new(1.0, palette.border)
        } else {
            Stroke::NONE
        };
        if box_fill != Color32::TRANSPARENT || box_stroke != Stroke::NONE {
            ui.painter()
                .rect_filled(box_rect, CornerRadius::same(RADIUS_CONTROL), box_fill);
            ui.painter().rect_stroke(
                box_rect,
                CornerRadius::same(RADIUS_CONTROL),
                box_stroke,
                StrokeKind::Inside,
            );
        }

        ui.allocate_ui_with_layout(
            egui::vec2(name_w, 28.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.add_space(6.0);
                let pencil_w = 24.0;
                let edit_w = (name_w - pencil_w - 14.0).max(60.0);
                let name_resp = ui
                    .add_sized(
                        egui::vec2(edit_w, 24.0),
                        egui::TextEdit::singleline(&mut tab.request.name)
                            .id_salt(("req_name", tab.id))
                            .frame(false)
                            .font(FontId::new(13.5, FontFamily::Proportional))
                            .text_color(palette.text_primary)
                            .hint_text(RichText::new("Untitled Request").color(palette.text_muted)),
                    )
                    .on_hover_text("Click to rename endpoint");
                if name_resp.changed() {
                    if tab.source.is_some() {
                        actions.push(UiAction::RenameActiveRequest {
                            name: tab.request.name.clone(),
                            persist: false,
                        });
                    } else {
                        tab.dirty = true;
                    }
                }
                if name_resp.lost_focus() && tab.source.is_some() {
                    actions.push(UiAction::RenameActiveRequest {
                        name: tab.request.name.clone(),
                        persist: true,
                    });
                }

                if (hovered || has_focus)
                    && icon_button(ui, palette, icon::PENCIL_SIMPLE, "Rename Endpoint").clicked()
                {
                    ui.memory_mut(|m| m.request_focus(name_id));
                }
            },
        );

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if secondary_button(ui, palette, icon::CODE, "cURL", true)
                .on_hover_text("Export as cURL")
                .clicked()
            {
                actions.push(UiAction::OpenCodeModal);
            }
            if secondary_button(ui, palette, icon::FLOPPY_DISK, "Save", tab.dirty)
                .on_hover_text("Save Request (⌘S)")
                .clicked()
            {
                actions.push(UiAction::SaveActiveTab);
            }
        });
    });

    ui.add_space(6.0);

    let avail_w = ui.available_width().max(240.0);
    egui::Frame::new()
        .fill(palette.bg_surface)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(6, 4))
        .show(ui, |ui| {
            ui.set_width((avail_w - 12.0).max(220.0));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                let current_method = tab.request.method.as_str().to_string();
                let m_color = method_color(palette, &current_method);
                egui::ComboBox::from_id_salt(("req_method", tab.id))
                    .width(78.0)
                    .selected_text(
                        RichText::new(&current_method)
                            .monospace()
                            .strong()
                            .color(m_color),
                    )
                    .show_ui(ui, |ui| {
                        for &method in HTTP_METHODS {
                            let mc = method_color(palette, method);
                            let selected = current_method.eq_ignore_ascii_case(method);
                            if ui
                                .selectable_label(
                                    selected,
                                    RichText::new(method).monospace().strong().color(mc),
                                )
                                .clicked()
                            {
                                tab.request.method = Method::new(method);
                                tab.dirty = true;
                            }
                        }
                    });

                let (div_rect, _) =
                    ui.allocate_exact_size(egui::vec2(1.0, 22.0), egui::Sense::hover());
                ui.painter().vline(
                    div_rect.center().x,
                    div_rect.y_range(),
                    Stroke::new(1.0, palette.divider),
                );

                let url_id = ui.make_persistent_id(("req_url", tab.id));
                if ui.memory(|m| m.has_focus(url_id)) {
                    if let Some(pasted_curl) =
                        ui.ctx().input_mut(|i| crate::views::take_pasted_curl(&mut i.events))
                    {
                        actions.push(UiAction::ApplyCurlToActiveTab(pasted_curl));
                    }
                }
                let action_btn_w = if is_in_flight { 82.0 } else { 72.0 };
                let url_w = (ui.available_width() - action_btn_w - 6.0).max(80.0);
                let text_color = palette.text_primary;
                let mut url_layouter = |ui: &Ui, string: &str, _wrap_width: f32| {
                    let font = FontId::new(12.5, FontFamily::Monospace);
                    let job = highlight_template_vars(string, font, palette, text_color);
                    ui.fonts(|f| f.layout_job(job))
                };
                let url_output = show_sized_text_edit(
                    ui,
                    egui::vec2(url_w, 26.0),
                    egui::TextEdit::singleline(&mut tab.request.url)
                        .id(url_id)
                        .frame(false)
                        .clip_text(true)
                        .hint_text(
                            RichText::new(
                                "https://api.example.com/{{version}}/users/:id  (or paste cURL)",
                            )
                            .color(palette.text_muted),
                        )
                        .layouter(&mut url_layouter),
                );
                let url_resp = &url_output.response;
                if url_resp.changed() {
                    sync_url_to_query(&mut tab.request);
                    sync_path_params_from_url(&mut tab.request);
                    tab.dirty = true;
                }
                let url_ac_handled = maybe_var_autocomplete(
                    ui,
                    palette,
                    url_resp.id,
                    url_resp.rect,
                    url_resp.has_focus(),
                    &mut tab.request.url,
                    active_vars,
                );
                if url_ac_handled {
                    sync_url_to_query(&mut tab.request);
                    sync_path_params_from_url(&mut tab.request);
                    tab.dirty = true;
                }
                maybe_var_hover_tooltip(ui, palette, &url_output, &tab.request.url, active_vars);
                if url_resp.lost_focus()
                    && !url_ac_handled
                    && !consumed_enter_for(ui.ctx(), url_resp.id)
                    && !is_popup_active_for(ui.ctx(), url_resp.id)
                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    && !is_in_flight
                    && !tab.request.url.trim().is_empty()
                {
                    actions.push(UiAction::SendActiveRequest);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if is_in_flight {
                        if danger_button(ui, palette, icon::STOP, "Cancel", true).clicked() {
                            actions.push(UiAction::CancelActiveRequest);
                        }
                    } else if primary_button(
                        ui,
                        palette,
                        icon::PAPER_PLANE_TILT,
                        "Send",
                        !tab.request.url.trim().is_empty(),
                    )
                    .on_hover_text("Send Request (⌘↩)")
                    .clicked()
                    {
                        actions.push(UiAction::SendActiveRequest);
                    }
                });
            });
        });
}

fn render_request_tabs(ui: &mut Ui, palette: Palette, tab: &mut RequestTabState) {
    let params_count = tab.request.query.iter().filter(|q| q.enabled).count()
        + tab.request.path_params.iter().filter(|p| p.enabled).count();
    let headers_count = tab.request.headers.iter().filter(|h| h.enabled).count();
    let assertions_count = tab.request.assertions.iter().filter(|a| a.enabled).count();

    let params_label = if params_count > 0 {
        format!("Params ({params_count})")
    } else {
        String::from("Params")
    };
    let headers_label = if headers_count > 0 {
        format!("Headers ({headers_count})")
    } else {
        String::from("Headers")
    };
    let body_label = if tab.request.body.is_empty() {
        String::from("Body")
    } else {
        format!("Body · {}", tab.request.body.label())
    };
    let assertions_label = if assertions_count > 0 {
        format!("Assertions ({assertions_count})")
    } else {
        String::from("Assertions")
    };
    let script_label = if tab.request.scripts.is_empty() {
        String::from("Script")
    } else {
        String::from("Script •")
    };

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if underline_tab(
            ui,
            palette,
            icon::SLIDERS_HORIZONTAL,
            &params_label,
            tab.active_req_tab == RequestTab::Params,
        )
        .clicked()
        {
            tab.active_req_tab = RequestTab::Params;
        }
        if underline_tab(
            ui,
            palette,
            icon::LIST,
            &headers_label,
            tab.active_req_tab == RequestTab::Headers,
        )
        .clicked()
        {
            tab.active_req_tab = RequestTab::Headers;
        }
        if underline_tab(
            ui,
            palette,
            icon::FILE_CODE,
            &body_label,
            tab.active_req_tab == RequestTab::Body,
        )
        .clicked()
        {
            tab.active_req_tab = RequestTab::Body;
        }
        if underline_tab(
            ui,
            palette,
            icon::LOCK,
            "Auth",
            tab.active_req_tab == RequestTab::Auth,
        )
        .clicked()
        {
            tab.active_req_tab = RequestTab::Auth;
        }
        if underline_tab(
            ui,
            palette,
            icon::TERMINAL_WINDOW,
            &script_label,
            tab.active_req_tab == RequestTab::Script,
        )
        .clicked()
        {
            tab.active_req_tab = RequestTab::Script;
        }
        if underline_tab(
            ui,
            palette,
            icon::CHECK_SQUARE,
            &assertions_label,
            tab.active_req_tab == RequestTab::Assertions,
        )
        .clicked()
        {
            tab.active_req_tab = RequestTab::Assertions;
        }
        if underline_tab(
            ui,
            palette,
            icon::NOTE,
            "Docs",
            tab.active_req_tab == RequestTab::Docs,
        )
        .clicked()
        {
            tab.active_req_tab = RequestTab::Docs;
        }
    });
}

fn render_params_tab(
    ui: &mut Ui,
    palette: Palette,
    tab: &mut RequestTabState,
    active_vars: &[Variable],
) {
    field_label(ui, palette, "Query Parameters");
    if kv_table(
        ui,
        palette,
        ("query_params", tab.id),
        &mut tab.request.query,
        KvTableConfig::plain("Parameter name", "Value (type {{ for vars)"),
        active_vars,
    ) {
        sync_query_to_url(&mut tab.request);
        tab.dirty = true;
    }

    if !tab.request.path_params.is_empty() {
        ui.add_space(14.0);
        field_label(ui, palette, "Path Variables");
        if kv_table(
            ui,
            palette,
            ("path_params", tab.id),
            &mut tab.request.path_params,
            KvTableConfig::plain(":param", "Value"),
            active_vars,
        ) {
            tab.dirty = true;
        }
    }
}

fn render_headers_tab(
    ui: &mut Ui,
    palette: Palette,
    tab: &mut RequestTabState,
    active_vars: &[Variable],
) {
    ui.horizontal_wrapped(|ui| {
        caption(ui, palette, "Quick presets:");
        if ghost_button(ui, palette, icon::PLUS, "Accept: JSON", true).clicked() {
            upsert_header(&mut tab.request.headers, "Accept", "application/json");
            tab.dirty = true;
        }
        if ghost_button(ui, palette, icon::PLUS, "Content-Type: JSON", true).clicked() {
            upsert_header(&mut tab.request.headers, "Content-Type", "application/json");
            tab.dirty = true;
        }
        if ghost_button(ui, palette, icon::PLUS, "Authorization: Bearer", true).clicked() {
            upsert_header(&mut tab.request.headers, "Authorization", "Bearer {{token}}");
            tab.dirty = true;
        }
    });
    ui.add_space(6.0);

    if kv_table(
        ui,
        palette,
        ("req_headers", tab.id),
        &mut tab.request.headers,
        KvTableConfig::headers(),
        active_vars,
    ) {
        tab.dirty = true;
    }
}

fn upsert_header(headers: &mut Vec<KeyValue>, name: &str, value: &str) {
    if let Some(existing) = headers
        .iter_mut()
        .find(|h| h.name.eq_ignore_ascii_case(name))
    {
        existing.value = value.to_string();
        existing.enabled = true;
    } else {
        headers.push(KeyValue::new(name, value));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BodyModeChoice {
    None,
    Json,
    Xml,
    Text,
    Html,
    Javascript,
    Graphql,
    FormUrlEncoded,
    Multipart,
    File,
}

impl BodyModeChoice {
    fn from_body(body: &Body) -> Self {
        match body {
            Body::None => Self::None,
            Body::Raw { language, .. } => match language {
                RawLanguage::Json => Self::Json,
                RawLanguage::Xml => Self::Xml,
                RawLanguage::Text => Self::Text,
                RawLanguage::Html => Self::Html,
                RawLanguage::Javascript => Self::Javascript,
                RawLanguage::Sparql => Self::Text,
            },
            Body::Graphql { .. } => Self::Graphql,
            Body::FormUrlEncoded { .. } => Self::FormUrlEncoded,
            Body::Multipart { .. } => Self::Multipart,
            Body::File { .. } => Self::File,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::None => "No Body",
            Self::Json => "JSON",
            Self::Xml => "XML",
            Self::Text => "Plain Text",
            Self::Html => "HTML",
            Self::Javascript => "JavaScript",
            Self::Graphql => "GraphQL",
            Self::FormUrlEncoded => "Form URL-Encoded",
            Self::Multipart => "Multipart Form",
            Self::File => "Binary File",
        }
    }

    fn mime_hint(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Json => "application/json",
            Self::Xml => "application/xml",
            Self::Text => "text/plain",
            Self::Html => "text/html",
            Self::Javascript => "application/javascript",
            Self::Graphql => "application/graphql",
            Self::FormUrlEncoded => "application/x-www-form-urlencoded",
            Self::Multipart => "multipart/form-data",
            Self::File => "application/octet-stream",
        }
    }

    fn icon_glyph(self) -> &'static str {
        match self {
            Self::None => icon::PROHIBIT,
            Self::Json => icon::BRACKETS_CURLY,
            Self::Xml | Self::Html | Self::Javascript => icon::CODE,
            Self::Text => icon::TEXT_T,
            Self::Graphql => icon::GRAPH,
            Self::FormUrlEncoded => icon::LIST,
            Self::Multipart => icon::TABLE,
            Self::File => icon::FILE_ARROW_UP,
        }
    }
}

fn render_body_tab(
    ui: &mut Ui,
    palette: Palette,
    is_dark: bool,
    tab: &mut RequestTabState,
    active_vars: &[Variable],
) {
    let mut next_mode = BodyModeChoice::from_body(&tab.request.body);
    let current_mode = next_mode;
    let popup_id = ui.make_persistent_id(("body_mode_popup", tab.id));
    let is_open = ui.memory(|m| m.is_popup_open(popup_id));

    egui::Sides::new().height(28.0).spacing(8.0).show(
        ui,
        |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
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
                .inner_margin(Margin::symmetric(10, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(
                            RichText::new(current_mode.icon_glyph())
                                .size(13.5)
                                .color(if current_mode == BodyModeChoice::None {
                                    palette.text_muted
                                } else {
                                    palette.accent
                                }),
                        );
                        ui.label(
                            RichText::new(current_mode.label())
                                .size(12.5)
                                .strong()
                                .color(palette.text_primary),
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
                .on_hover_text("Select request body format")
                .on_hover_cursor(egui::CursorIcon::PointingHand);

            if btn_resp.clicked() {
                ui.memory_mut(|m| m.toggle_popup(popup_id));
            }

            if current_mode != BodyModeChoice::None {
                pill(ui, current_mode.mime_hint(), palette.text_muted);
            }

            egui::popup_below_widget(
                ui,
                popup_id,
                &btn_resp,
                egui::PopupCloseBehavior::CloseOnClickOutside,
                |ui| {
                    ui.set_min_width(400.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let groups: &[(&str, &[BodyModeChoice])] = &[
                        ("NONE", &[BodyModeChoice::None]),
                        (
                            "STRUCTURED",
                            &[
                                BodyModeChoice::FormUrlEncoded,
                                BodyModeChoice::Multipart,
                                BodyModeChoice::Graphql,
                            ],
                        ),
                        (
                            "RAW",
                            &[
                                BodyModeChoice::Json,
                                BodyModeChoice::Xml,
                                BodyModeChoice::Text,
                                BodyModeChoice::Html,
                                BodyModeChoice::Javascript,
                            ],
                        ),
                        ("BINARY", &[BodyModeChoice::File]),
                    ];
                    for (g_idx, (heading, items)) in groups.iter().enumerate() {
                        if g_idx > 0 {
                            ui.separator();
                        }
                        caption(ui, palette, *heading);
                        for &mode in *items {
                            let selected = current_mode == mode;
                            let row_w = ui.available_width().max(380.0);
                            let (rect, resp) =
                                ui.allocate_exact_size(egui::vec2(row_w, 28.0), Sense::click());
                            if ui.is_rect_visible(rect) {
                                if selected {
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(4),
                                        palette.accent_soft,
                                    );
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(4),
                                        palette.bg_hover,
                                    );
                                }
                                let inner = rect.shrink2(egui::vec2(8.0, 2.0));
                                ui.painter().text(
                                    egui::pos2(inner.left() + 7.0, inner.center().y),
                                    Align2::CENTER_CENTER,
                                    mode.icon_glyph(),
                                    FontId::proportional(13.5),
                                    if selected {
                                        palette.accent
                                    } else {
                                        palette.text_muted
                                    },
                                );
                                ui.painter().text(
                                    egui::pos2(inner.left() + 24.0, inner.center().y),
                                    Align2::LEFT_CENTER,
                                    mode.label(),
                                    FontId::proportional(12.5),
                                    if selected {
                                        palette.accent
                                    } else {
                                        palette.text_primary
                                    },
                                );
                                ui.painter().text(
                                    egui::pos2(inner.right(), inner.center().y),
                                    Align2::RIGHT_CENTER,
                                    mode.mime_hint(),
                                    FontId::new(10.5, FontFamily::Monospace),
                                    palette.text_muted,
                                );
                            }
                            if resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                next_mode = mode;
                                ui.memory_mut(|m| m.close_popup());
                            }
                        }
                    }
                },
            );
        },
        |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if let Body::Raw {
                language: RawLanguage::Json,
                content,
            } = &mut tab.request.body
            {
                if content.trim().is_empty()
                    && ghost_button(ui, palette, icon::BRACKETS_CURLY, "{ } Sample", true)
                        .clicked()
                {
                    *content = String::from("{\n  \"key\": \"value\"\n}");
                    tab.dirty = true;
                }
                if ghost_button(ui, palette, icon::SPARKLE, "Beautify", !content.trim().is_empty())
                    .clicked()
                {
                    let formatted = pretty_json_if_valid(content);
                    if formatted != *content {
                        *content = formatted;
                        tab.dirty = true;
                    }
                }
                if ghost_button(ui, palette, icon::CODE, "Minify", !content.trim().is_empty())
                    .clicked()
                {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(content) {
                        if let Ok(minified) = serde_json::to_string(&val) {
                            if minified != *content {
                                *content = minified;
                                tab.dirty = true;
                            }
                        }
                    }
                }
            } else if let Body::Raw { content, .. } = &tab.request.body {
                let line_count = content.lines().count().max(1);
                caption(ui, palette, format!("{line_count} ln · {} B", content.len()));
            }
        },
    );

    if next_mode != current_mode {
        switch_body_mode(&mut tab.request.body, next_mode);
        tab.dirty = true;
    }

    ui.add_space(10.0);

    let hl_colors = highlight_colors(palette, is_dark);
    let editor_min_h = (ui.available_height() - 18.0).max(190.0);

    match &mut tab.request.body {
        Body::None => {
            render_empty_body_card(ui, palette, &mut tab.request.body, &mut tab.dirty);
        }
        Body::Raw { language, content } => {
            let lang = *language;
            let mut layouter = |ui: &Ui, string: &str, wrap_width: f32| {
                let font = FontId::new(12.5, FontFamily::Monospace);
                let mut job = match lang {
                    RawLanguage::Json => highlight_json(string, font, hl_colors),
                    RawLanguage::Xml | RawLanguage::Html => highlight_xml(string, font, hl_colors),
                    _ => highlight_plain(string, font, hl_colors.text),
                };
                job.wrap.max_width = wrap_width;
                ui.fonts(|f| f.layout_job(job))
            };
            let avail_w = ui.available_width();
            egui::Frame::new()
                .fill(palette.bg_surface)
                .stroke(Stroke::new(1.0, palette.border))
                .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    let inner_w = (avail_w - 18.0).max(160.0);
                    let output = show_sized_text_edit(
                        ui,
                        egui::vec2(inner_w, editor_min_h),
                        egui::TextEdit::multiline(content)
                            .id_salt(("raw_body", tab.id))
                            .frame(false)
                            .code_editor()
                            .layouter(&mut layouter),
                    );
                    let response = &output.response;
                    if response.changed() {
                        tab.dirty = true;
                    }
                    if maybe_var_autocomplete(
                        ui,
                        palette,
                        response.id,
                        response.rect,
                        response.has_focus(),
                        content,
                        active_vars,
                    ) {
                        tab.dirty = true;
                    }
                    maybe_var_hover_tooltip(ui, palette, &output, content, active_vars);
                });
        }
        Body::Graphql { query, variables } => {
            field_label(ui, palette, "GraphQL Query");
            let avail_w = ui.available_width();
            let q_h = (editor_min_h * 0.56).max(120.0);
            egui::Frame::new()
                .fill(palette.bg_surface)
                .stroke(Stroke::new(1.0, palette.border))
                .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    let output = show_sized_text_edit(
                        ui,
                        egui::vec2((avail_w - 18.0).max(160.0), q_h),
                        egui::TextEdit::multiline(query)
                            .id_salt(("gql_query", tab.id))
                            .frame(false)
                            .code_editor(),
                    );
                    let response = &output.response;
                    if response.changed() {
                        tab.dirty = true;
                    }
                    if maybe_var_autocomplete(
                        ui,
                        palette,
                        response.id,
                        response.rect,
                        response.has_focus(),
                        query,
                        active_vars,
                    ) {
                        tab.dirty = true;
                    }
                    maybe_var_hover_tooltip(ui, palette, &output, query, active_vars);
                });
            ui.add_space(10.0);
            field_label(ui, palette, "Variables (JSON)");
            let mut vars_str = variables.clone().unwrap_or_default();
            let mut layouter = |ui: &Ui, string: &str, wrap_width: f32| {
                let font = FontId::new(12.5, FontFamily::Monospace);
                let mut job = highlight_json(string, font, hl_colors);
                job.wrap.max_width = wrap_width;
                ui.fonts(|f| f.layout_job(job))
            };
            egui::Frame::new()
                .fill(palette.bg_surface)
                .stroke(Stroke::new(1.0, palette.border))
                .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    let output = show_sized_text_edit(
                        ui,
                        egui::vec2((avail_w - 18.0).max(160.0), (editor_min_h * 0.34).max(80.0)),
                        egui::TextEdit::multiline(&mut vars_str)
                            .id_salt(("gql_vars", tab.id))
                            .frame(false)
                            .code_editor()
                            .layouter(&mut layouter),
                    );
                    let response = &output.response;
                    let auto_closed = maybe_var_autocomplete(
                        ui,
                        palette,
                        response.id,
                        response.rect,
                        response.has_focus(),
                        &mut vars_str,
                        active_vars,
                    );
                    maybe_var_hover_tooltip(ui, palette, &output, &vars_str, active_vars);
                    if response.changed() || auto_closed {
                        *variables = if vars_str.trim().is_empty() {
                            None
                        } else {
                            Some(vars_str)
                        };
                        tab.dirty = true;
                    }
                });
        }
        Body::FormUrlEncoded { parts } => {
            if render_urlencoded_table(ui, palette, tab.id, parts, active_vars) {
                tab.dirty = true;
            }
        }
        Body::Multipart { parts } => {
            if render_multipart_table(ui, palette, tab.id, parts, active_vars) {
                tab.dirty = true;
            }
        }
        Body::File { parts } => {
            if parts.is_empty() {
                parts.push(FormPart::file("file", ""));
            }
            let part = &mut parts[0];
            let field_w = (ui.available_width() - 108.0).max(160.0);
            field_label(ui, palette, "Binary File Path");
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if styled_text_input(
                    ui,
                    palette,
                    ("binary_file_path", tab.id),
                    &mut part.value,
                    "/path/to/payload.bin",
                    field_w,
                )
                .changed()
                {
                    tab.dirty = true;
                }
                if secondary_button(ui, palette, icon::FOLDER_OPEN, "Browse…", true).clicked() {
                    if let Some(path) = rfd::FileDialog::new().pick_file() {
                        part.value = path.display().to_string();
                        tab.dirty = true;
                    }
                }
            });
            ui.add_space(10.0);
            field_label(ui, palette, "Content-Type Override (Optional)");
            let mut ct = part.content_type.clone().unwrap_or_default();
            if styled_text_input(
                ui,
                palette,
                ("binary_file_ct", tab.id),
                &mut ct,
                "application/octet-stream",
                ui.available_width().min(360.0),
            )
            .changed()
            {
                part.content_type = if ct.trim().is_empty() {
                    None
                } else {
                    Some(ct)
                };
                tab.dirty = true;
            }
        }
    }
}

fn render_empty_body_card(ui: &mut Ui, palette: Palette, body: &mut Body, dirty: &mut bool) {
    let avail_w = ui.available_width();
    egui::Frame::new()
        .fill(palette.bg_surface)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(16, 26))
        .show(ui, |ui| {
            ui.set_width((avail_w - 34.0).max(200.0));
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(icon::BRACKETS_CURLY)
                        .size(26.0)
                        .color(palette.text_muted),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new("No Request Body")
                        .size(13.5)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.add_space(2.0);
                caption(
                    ui,
                    palette,
                    "Pick a format below or open the selector above to attach a payload.",
                );
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for (glyph, label, mode) in [
                        (icon::BRACKETS_CURLY, "JSON", BodyModeChoice::Json),
                        (icon::LIST, "Form URL", BodyModeChoice::FormUrlEncoded),
                        (icon::TABLE, "Multipart", BodyModeChoice::Multipart),
                        (icon::GRAPH, "GraphQL", BodyModeChoice::Graphql),
                        (icon::FILE_ARROW_UP, "Binary File", BodyModeChoice::File),
                    ] {
                        if secondary_button(ui, palette, glyph, label, true).clicked() {
                            switch_body_mode(body, mode);
                            *dirty = true;
                        }
                    }
                });
            });
        });
}

fn switch_body_mode(body: &mut Body, mode: BodyModeChoice) {
    let existing_raw = match body {
        Body::Raw { content, .. } => content.clone(),
        _ => String::new(),
    };
    *body = match mode {
        BodyModeChoice::None => Body::None,
        BodyModeChoice::Json => Body::raw(RawLanguage::Json, existing_raw),
        BodyModeChoice::Text => Body::raw(RawLanguage::Text, existing_raw),
        BodyModeChoice::Xml => Body::raw(RawLanguage::Xml, existing_raw),
        BodyModeChoice::Html => Body::raw(RawLanguage::Html, existing_raw),
        BodyModeChoice::Javascript => Body::raw(RawLanguage::Javascript, existing_raw),
        BodyModeChoice::Graphql => Body::Graphql {
            query: String::new(),
            variables: None,
        },
        BodyModeChoice::FormUrlEncoded => Body::FormUrlEncoded { parts: Vec::new() },
        BodyModeChoice::Multipart => Body::Multipart { parts: Vec::new() },
        BodyModeChoice::File => Body::File {
            parts: vec![FormPart::file("file", "")],
        },
    };
}

fn render_script_tab(
    ui: &mut Ui,
    palette: Palette,
    tab: &mut RequestTabState,
    active_vars: &[Variable],
) {
    if render_script_editor_with_vars(
        ui,
        palette,
        ("req_script", tab.id),
        &mut tab.active_script_tab,
        &mut tab.request.scripts,
        "Runs after Collection & Folder scripts for this request.",
        active_vars,
    ) {
        tab.dirty = true;
    }
}

pub fn render_script_editor_with_vars(
    ui: &mut Ui,
    palette: Palette,
    id_salt: impl std::hash::Hash + Copy,
    active_sub: &mut ScriptSubTab,
    scripts: &mut Scripts,
    scope_hint: &str,
    active_vars: &[Variable],
) -> bool {
    let mut changed = false;
    let current_sub = *active_sub;
    let mut next_sub = current_sub;
    let has_pre = scripts
        .pre_request
        .as_ref()
        .is_some_and(|s| !s.trim().is_empty());
    let has_post = scripts
        .post_response
        .as_ref()
        .is_some_and(|s| !s.trim().is_empty());
    let has_tests = scripts.tests.as_ref().is_some_and(|s| !s.trim().is_empty());
    let mut snippet_to_insert: Option<&'static str> = None;

    egui::Sides::new().height(28.0).spacing(8.0).show(
        ui,
        |ui| {
            egui::Frame::new()
                .fill(palette.bg_surface)
                .stroke(Stroke::new(1.0, palette.border))
                .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                .inner_margin(Margin::same(2))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let specs = [
                            (ScriptSubTab::PreRequest, "Pre-Request", has_pre),
                            (ScriptSubTab::PostResponse, "Post-Response", has_post),
                            (ScriptSubTab::Tests, "Tests", has_tests),
                        ];
                        for (target, label, has_code) in specs {
                            let active = next_sub == target;
                            let display = if has_code {
                                format!("{label} •")
                            } else {
                                label.to_string()
                            };
                            let fill = if active {
                                palette.accent_soft
                            } else {
                                Color32::TRANSPARENT
                            };
                            let fg = if active {
                                palette.accent
                            } else if has_code {
                                palette.text_primary
                            } else {
                                palette.text_muted
                            };
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(display).size(12.0).color(fg),
                                    )
                                    .fill(fill)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(4))
                                    .min_size(egui::vec2(0.0, 22.0)),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                next_sub = target;
                            }
                        }
                    });
                });
        },
        |ui| {
            let snip_id = ui.make_persistent_id((id_salt, "snippets_popup"));
            let snip_btn = secondary_button(ui, palette, icon::SPARKLE, "Snippets ▾", true)
                .on_hover_text("Insert starter script snippet");
            if snip_btn.clicked() {
                ui.memory_mut(|m| m.toggle_popup(snip_id));
            }

            let snippet_list: &[(&str, &str)] = match current_sub {
                ScriptSubTab::PreRequest => &[
                    (
                        "Set Env Variable (bru.setEnvVar)",
                        "bru.setEnvVar(\"timestamp\", Date.now().toString());\n",
                    ),
                    (
                        "Set Header Dynamically (req.setHeader)",
                        "req.setHeader(\"X-Request-Time\", new Date().toISOString());\n",
                    ),
                    (
                        "HMAC-SHA256 Signature (crypto)",
                        "const crypto = require('crypto');\nconst ts = Date.now().toString();\nconst sig = crypto.createHmac('sha256', bru.getEnvVar('secret') || 'dev').update(ts).digest('hex');\nreq.setHeader('X-Timestamp', ts);\nreq.setHeader('X-Signature', sig);\n",
                    ),
                    (
                        "Log Request URL & Method",
                        "console.log(req.getMethod(), req.getUrl());\n",
                    ),
                ],
                ScriptSubTab::PostResponse => &[
                    (
                        "Save JSON Token to Env (bru)",
                        "const body = res.getBody();\nif (body && body.token) {\n  bru.setEnvVar(\"token\", body.token);\n}\n",
                    ),
                    (
                        "Save JSON Value (pm.environment)",
                        "const data = pm.response.json();\npm.environment.set(\"access_token\", data.access_token || \"\");\n",
                    ),
                    (
                        "Log Response Status & Body",
                        "console.log(\"Status:\", res.getStatus(), res.getBody());\n",
                    ),
                ],
                ScriptSubTab::Tests => &[
                    (
                        "Status Code is 200 (pm.test)",
                        "pm.test(\"Status code is 200\", () => {\n  pm.expect(pm.response.code).to.equal(200);\n});\n",
                    ),
                    (
                        "Assert JSON Property (expect)",
                        "test(\"Response has success payload\", () => {\n  expect(res.body).to.have.property(\"data\");\n});\n",
                    ),
                    (
                        "Latency Under 500ms",
                        "pm.test(\"Response time is fast\", () => {\n  pm.expect(pm.response.responseTime).to.be.below(500);\n});\n",
                    ),
                ],
            };

            egui::popup_below_widget(
                ui,
                snip_id,
                &snip_btn,
                egui::PopupCloseBehavior::CloseOnClickOutside,
                |ui| {
                    ui.set_min_width(240.0);
                    ui.spacing_mut().item_spacing.y = 3.0;
                    caption(ui, palette, "INSERT SNIPPET");
                    for &(title, code_snip) in snippet_list {
                        let w = ui.available_width().max(220.0);
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 26.0), Sense::click());
                        if ui.is_rect_visible(rect) {
                            if resp.hovered() {
                                ui.painter().rect_filled(rect, CornerRadius::same(4), palette.bg_hover);
                            }
                            ui.painter().text(
                                egui::pos2(rect.left() + 8.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                title,
                                FontId::proportional(12.0),
                                palette.text_primary,
                            );
                        }
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            snippet_to_insert = Some(code_snip);
                            ui.memory_mut(|m| m.close_popup());
                        }
                    }
                },
            );
        },
    );

    *active_sub = next_sub;
    if let Some(code_snip) = snippet_to_insert {
        let target = script_slot_mut(scripts, *active_sub);
        let mut next = target.take().unwrap_or_default();
        if !next.is_empty() && !next.ends_with('\n') {
            next.push('\n');
        }
        next.push_str(code_snip);
        *target = Some(next);
        changed = true;
    }

    ui.add_space(6.0);
    caption(
        ui,
        palette,
        format!("{scope_hint} Supports Node.js JS: bru.*, pm.*, req.*, res.*, test(), expect(), require('crypto')."),
    );
    ui.add_space(6.0);

    let slot = script_slot_mut(scripts, *active_sub);
    let mut text = slot.clone().unwrap_or_default();
    let hint = match *active_sub {
        ScriptSubTab::PreRequest => {
            "// Pre-Request JavaScript\n// Example: req.setHeader(\"X-Request-Id\", Date.now().toString());\n//          bru.setEnvVar(\"ts\", Date.now().toString());"
        }
        ScriptSubTab::PostResponse => {
            "// Post-Response JavaScript\n// Example: const data = res.getBody();\n//          if (data?.token) bru.setEnvVar(\"token\", data.token);"
        }
        ScriptSubTab::Tests => {
            "// Test Script (JavaScript)\n// Example: pm.test(\"Status is 200\", () => pm.expect(pm.response.code).to.equal(200));"
        }
    };

    let avail_w = ui.available_width();
    let editor_h = (ui.available_height() - 26.0).max(180.0);
    egui::Frame::new()
        .fill(palette.bg_surface)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            let inner_w = (avail_w - 20.0).max(160.0);
            let output = show_sized_text_edit(
                ui,
                egui::vec2(inner_w, editor_h),
                egui::TextEdit::multiline(&mut text)
                    .id_salt((id_salt, *active_sub as u8))
                    .frame(false)
                    .code_editor()
                    .hint_text(hint),
            );
            let response = &output.response;
            let auto_closed = maybe_var_autocomplete(
                ui,
                palette,
                response.id,
                response.rect,
                response.has_focus(),
                &mut text,
                active_vars,
            );
            maybe_var_hover_tooltip(ui, palette, &output, &text, active_vars);
            if response.changed() || auto_closed {
                *slot = if text.trim().is_empty() {
                    None
                } else {
                    Some(text)
                };
                changed = true;
            }
        });

    changed
}

fn script_slot_mut(scripts: &mut Scripts, sub: ScriptSubTab) -> &mut Option<String> {
    match sub {
        ScriptSubTab::PreRequest => &mut scripts.pre_request,
        ScriptSubTab::PostResponse => &mut scripts.post_response,
        ScriptSubTab::Tests => &mut scripts.tests,
    }
}

fn render_urlencoded_table(
    ui: &mut Ui,
    palette: Palette,
    tab_id: u64,
    parts: &mut Vec<FormPart>,
    active_vars: &[Variable],
) -> bool {
    let mut kv_rows: Vec<KeyValue> = parts
        .iter()
        .map(|p| KeyValue {
            name: p.name.clone(),
            value: p.value.clone(),
            enabled: p.enabled,
            description: p.content_type.clone(),
        })
        .collect();
    let changed = kv_table(
        ui,
        palette,
        ("form_urlencoded", tab_id),
        &mut kv_rows,
        KvTableConfig::plain("Field name", "Value"),
        active_vars,
    );
    if changed {
        *parts = kv_rows
            .into_iter()
            .map(|kv| FormPart {
                name: kv.name,
                value: kv.value,
                enabled: kv.enabled,
                kind: FormPartKind::Text,
                content_type: kv.description,
            })
            .collect();
    }
    changed
}

fn render_multipart_table(
    ui: &mut Ui,
    palette: Palette,
    tab_id: u64,
    parts: &mut Vec<FormPart>,
    active_vars: &[Variable],
) -> bool {
    let mut changed = false;
    let mut remove_idx: Option<usize> = None;
    let avail = (ui.available_width() - 4.0).max(320.0);
    let inner_w = (avail - 2.0).max(318.0);
    let check_w = 34.0;
    let type_w = 82.0;
    let del_w = 34.0;
    let text_cols = (inner_w - check_w - type_w - del_w).max(120.0);
    let key_w = (text_cols * 0.34).max(60.0);
    let val_w = (text_cols - key_w).max(80.0);
    let col_widths = [check_w, key_w, type_w, val_w, del_w];
    let row_count = parts.len();
    let base_id = ui.make_persistent_id(("multipart_table", tab_id));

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
        let all_enabled = !parts.is_empty() && parts.iter().all(|p| p.enabled);
        let mut toggle_all = all_enabled;
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(hcols[0]), |ui| {
            ui.centered_and_justified(|ui| {
                if !parts.is_empty() && ui.checkbox(&mut toggle_all, "").changed() {
                    for p in parts.iter_mut() {
                        p.enabled = toggle_all;
                    }
                    changed = true;
                }
            });
        });
        table_header_cell(ui, palette, hcols[1], "KEY");
        table_header_cell(ui, palette, hcols[2], "TYPE");
        table_header_cell(ui, palette, hcols[3], "VALUE / FILE");

        for (idx, part) in parts.iter_mut().enumerate() {
            let row_bg = if idx % 2 == 1 {
                palette.row_alt
            } else {
                palette.bg_card
            };
            let row_rect = draw_table_row_frame(ui, palette, inner_w, 32.0, &col_widths, row_bg, true);
            let cols = col_rects(row_rect, &col_widths);

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(cols[0]), |ui| {
                ui.centered_and_justified(|ui| {
                    if ui.checkbox(&mut part.enabled, "").changed() {
                        changed = true;
                    }
                });
            });

            if table_cell_text(
                ui,
                palette,
                cols[1],
                base_id.with(("key", idx)),
                &mut part.name,
                "Key",
                true,
                false,
                None,
            )
            .changed()
            {
                changed = true;
            }

            let kind_label = match part.kind {
                FormPartKind::Text => "Text",
                FormPartKind::File => "File",
            };
            ui.allocate_new_ui(
                egui::UiBuilder::new().max_rect(cols[2].shrink2(egui::vec2(4.0, 4.0))),
                |ui| {
                    ui.centered_and_justified(|ui| {
                        egui::ComboBox::from_id_salt(("mp_kind", tab_id, idx))
                            .width((type_w - 10.0).max(56.0))
                            .selected_text(kind_label)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_value(&mut part.kind, FormPartKind::Text, "Text")
                                    .changed()
                                {
                                    changed = true;
                                }
                                if ui
                                    .selectable_value(&mut part.kind, FormPartKind::File, "File")
                                    .changed()
                                {
                                    changed = true;
                                }
                            });
                    });
                },
            );

            if part.kind == FormPartKind::File {
                let browse_w = 68.0;
                let text_rect = egui::Rect::from_min_size(
                    cols[3].min,
                    egui::vec2((cols[3].width() - browse_w - 4.0).max(40.0), cols[3].height()),
                );
                let btn_rect = egui::Rect::from_min_size(
                    egui::pos2(text_rect.right() + 2.0, cols[3].top() + 3.0),
                    egui::vec2(browse_w, cols[3].height() - 6.0),
                );
                if table_cell_text(
                    ui,
                    palette,
                    text_rect,
                    base_id.with(("val", idx)),
                    &mut part.value,
                    "/path/to/file",
                    true,
                    false,
                    None,
                )
                .changed()
                {
                    changed = true;
                }
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(btn_rect), |ui| {
                    if secondary_button(ui, palette, icon::FOLDER_OPEN, "File", true).clicked() {
                        if let Some(path) = rfd::FileDialog::new().pick_file() {
                            part.value = path.display().to_string();
                            changed = true;
                        }
                    }
                });
            } else {
                let val_id = base_id.with(("val", idx));
                let val_output = table_cell_text_output(
                    ui,
                    palette,
                    cols[3],
                    val_id,
                    &mut part.value,
                    "Value",
                    true,
                    false,
                    None,
                );
                let val_resp = &val_output.response;
                if val_resp.changed() {
                    changed = true;
                }
                if maybe_var_autocomplete(
                    ui,
                    palette,
                    val_resp.id,
                    cols[3],
                    val_resp.has_focus(),
                    &mut part.value,
                    active_vars,
                ) {
                    changed = true;
                }
                maybe_var_hover_tooltip(ui, palette, &val_output, &part.value, active_vars);
            }

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(cols[4]), |ui| {
                ui.centered_and_justified(|ui| {
                    if icon_button(ui, palette, icon::TRASH, "Delete part").clicked() {
                        remove_idx = Some(idx);
                    }
                });
            });
        }

        if let Some(idx) = remove_idx {
            parts.remove(idx);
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

        let mut ghost_key = String::new();
        let mut ghost_val = String::new();
        let gk = table_cell_text(
            ui,
            palette,
            gcols[1],
            base_id.with(("key", row_count)),
            &mut ghost_key,
            "Add field…",
            true,
            false,
            None,
        );
        let gv = table_cell_text(
            ui,
            palette,
            gcols[3],
            base_id.with(("val", row_count)),
            &mut ghost_val,
            "Add value…",
            true,
            false,
            None,
        );
        if (gk.changed() || gv.changed()) && (!ghost_key.is_empty() || !ghost_val.is_empty()) {
            parts.push(FormPart::text(ghost_key, ghost_val));
            changed = true;
        }
    });

    changed
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AuthChoice {
    Inherit,
    None,
    Bearer,
    Basic,
    ApiKey,
    Other,
}

impl AuthChoice {
    fn from_auth(auth: &Auth) -> Self {
        match auth {
            Auth::Inherit => Self::Inherit,
            Auth::None => Self::None,
            Auth::Bearer { .. } => Self::Bearer,
            Auth::Basic { .. } => Self::Basic,
            Auth::ApiKey { .. } => Self::ApiKey,
            _ => Self::Other,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Inherit => "Inherit from Collection / Folder",
            Self::None => "No Auth",
            Self::Bearer => "Bearer Token",
            Self::Basic => "Basic Auth",
            Self::ApiKey => "API Key",
            Self::Other => "Advanced (Imported)",
        }
    }
}

fn render_auth_tab(
    ui: &mut Ui,
    palette: Palette,
    tab: &mut RequestTabState,
    active_vars: &[Variable],
) {
    let mut choice = AuthChoice::from_auth(&tab.request.auth);
    let prev_choice = choice;

    field_label(ui, palette, "Authentication Type");
    egui::ComboBox::from_id_salt(("auth_mode", tab.id))
        .width(260.0)
        .selected_text(choice.label())
        .show_ui(ui, |ui| {
            for candidate in [
                AuthChoice::Inherit,
                AuthChoice::None,
                AuthChoice::Bearer,
                AuthChoice::Basic,
                AuthChoice::ApiKey,
            ] {
                ui.selectable_value(&mut choice, candidate, candidate.label());
            }
        });

    if choice != prev_choice {
        tab.request.auth = match choice {
            AuthChoice::Inherit => Auth::Inherit,
            AuthChoice::None => Auth::None,
            AuthChoice::Bearer => Auth::Bearer {
                token: String::new(),
            },
            AuthChoice::Basic => Auth::Basic {
                username: String::new(),
                password: String::new(),
            },
            AuthChoice::ApiKey => Auth::ApiKey {
                key: String::from("X-API-Key"),
                value: String::new(),
                placement: ApiKeyPlacement::Header,
            },
            AuthChoice::Other => tab.request.auth.clone(),
        };
        tab.dirty = true;
    }

    ui.add_space(12.0);
    let field_w = ui.available_width().min(420.0);

    match &mut tab.request.auth {
        Auth::Inherit => {
            caption(
                ui,
                palette,
                "Uses the authentication configured on the parent folder or collection.",
            );
        }
        Auth::None => {
            caption(ui, palette, "No authentication headers will be added.");
        }
        Auth::Bearer { token } => {
            field_label(ui, palette, "Token");
            let output = password_input_output(
                ui,
                palette,
                ("auth_bearer_token", tab.id),
                token,
                &mut tab.show_auth_secret,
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
                tab.dirty = true;
            }
            if tab.show_auth_secret {
                maybe_var_hover_tooltip(ui, palette, &output, token, active_vars);
            }
        }
        Auth::Basic { username, password } => {
            field_label(ui, palette, "Username");
            let u_output = styled_text_input_output(
                ui,
                palette,
                ("auth_basic_user", tab.id),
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
                tab.dirty = true;
            }
            maybe_var_hover_tooltip(ui, palette, &u_output, username, active_vars);
            ui.add_space(8.0);
            field_label(ui, palette, "Password");
            let p_output = password_input_output(
                ui,
                palette,
                ("auth_basic_pass", tab.id),
                password,
                &mut tab.show_auth_secret,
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
                tab.dirty = true;
            }
            if tab.show_auth_secret {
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
                ("auth_apikey_name", tab.id),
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
                tab.dirty = true;
            }
            maybe_var_hover_tooltip(ui, palette, &k_output, key, active_vars);
            ui.add_space(8.0);
            field_label(ui, palette, "Value");
            let v_output = password_input_output(
                ui,
                palette,
                ("auth_apikey_val", tab.id),
                value,
                &mut tab.show_auth_secret,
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
                tab.dirty = true;
            }
            if tab.show_auth_secret {
                maybe_var_hover_tooltip(ui, palette, &v_output, value, active_vars);
            }
            ui.add_space(8.0);
            field_label(ui, palette, "Add to");
            egui::ComboBox::from_id_salt(("auth_apikey_placement", tab.id))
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
                        tab.dirty = true;
                    }
                    if ui
                        .selectable_value(placement, ApiKeyPlacement::Query, "Query Params")
                        .changed()
                    {
                        tab.dirty = true;
                    }
                });
        }
        other => {
            caption(
                ui,
                palette,
                format!(
                    "Imported `{}` auth configuration preserved. Switch dropdown above to replace it.",
                    other.label()
                ),
            );
        }
    }
}

const ASSERTION_OPS: &[(&str, bool)] = &[
    ("eq", true),
    ("neq", true),
    ("gt", true),
    ("gte", true),
    ("lt", true),
    ("lte", true),
    ("contains", true),
    ("notContains", true),
    ("startsWith", true),
    ("endsWith", true),
    ("length", true),
    ("in", true),
    ("isDefined", false),
    ("isNotEmpty", false),
    ("isJson", false),
    ("isArray", false),
    ("isString", false),
    ("isNumber", false),
    ("isNull", false),
    ("custom", true),
];

fn split_assertion_expected(expected: &str) -> (&'static str, String) {
    let trimmed = expected.trim();
    for &(op, takes_arg) in ASSERTION_OPS {
        if op == "custom" {
            continue;
        }
        if !takes_arg && trimmed == op {
            return (op, String::new());
        }
        if takes_arg {
            if let Some(rest) = trimmed.strip_prefix(op) {
                if rest.is_empty() || rest.starts_with(char::is_whitespace) {
                    return (op, rest.trim_start().to_string());
                }
            }
        }
    }
    ("custom", expected.to_string())
}

fn join_assertion_expected(op: &str, operand: &str) -> String {
    if op == "custom" {
        return operand.to_string();
    }
    let takes_arg = ASSERTION_OPS
        .iter()
        .find(|(name, _)| *name == op)
        .is_some_and(|(_, arg)| *arg);
    if !takes_arg || operand.trim().is_empty() {
        op.to_string()
    } else {
        format!("{op} {}", operand.trim())
    }
}

fn render_assertions_tab(ui: &mut Ui, palette: Palette, tab: &mut RequestTabState) {
    ui.horizontal_wrapped(|ui| {
        caption(ui, palette, "Presets:");
        if ghost_button(ui, palette, icon::PLUS, "Status 200", true).clicked() {
            tab.request
                .assertions
                .push(Assertion::new("res.status", "eq 200"));
            tab.dirty = true;
        }
        if ghost_button(ui, palette, icon::PLUS, "Time < 500ms", true).clicked() {
            tab.request
                .assertions
                .push(Assertion::new("res.responseTime", "lt 500"));
            tab.dirty = true;
        }
        if ghost_button(ui, palette, icon::PLUS, "Body is JSON", true).clicked() {
            tab.request
                .assertions
                .push(Assertion::new("res.body", "isJson"));
            tab.dirty = true;
        }
    });

    ui.add_space(8.0);

    let avail = (ui.available_width() - 4.0).max(320.0);
    let inner_w = (avail - 2.0).max(318.0);
    let check_w = 34.0;
    let op_w = 106.0;
    let del_w = 34.0;
    let text_w = (inner_w - check_w - op_w - del_w).max(120.0);
    let expr_w = (text_w * 0.52).max(70.0);
    let val_w = (text_w - expr_w).max(60.0);
    let col_widths = [check_w, expr_w, op_w, val_w, del_w];
    let row_count = tab.request.assertions.len();
    let base_id = ui.make_persistent_id(("assertions_table", tab.id));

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
        let all_enabled =
            !tab.request.assertions.is_empty() && tab.request.assertions.iter().all(|a| a.enabled);
        let mut toggle_all = all_enabled;
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(hcols[0]), |ui| {
            ui.centered_and_justified(|ui| {
                if !tab.request.assertions.is_empty()
                    && ui.checkbox(&mut toggle_all, "").changed()
                {
                    for a in tab.request.assertions.iter_mut() {
                        a.enabled = toggle_all;
                    }
                    tab.dirty = true;
                }
            });
        });
        table_header_cell(ui, palette, hcols[1], "EXPRESSION");
        table_header_cell(ui, palette, hcols[2], "OPERATOR");
        table_header_cell(ui, palette, hcols[3], "EXPECTED");

        let mut remove_idx: Option<usize> = None;
        for (idx, assertion) in tab.request.assertions.iter_mut().enumerate() {
            let row_bg = if idx % 2 == 1 {
                palette.row_alt
            } else {
                palette.bg_card
            };
            let row_rect = draw_table_row_frame(ui, palette, inner_w, 32.0, &col_widths, row_bg, true);
            let cols = col_rects(row_rect, &col_widths);

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(cols[0]), |ui| {
                ui.centered_and_justified(|ui| {
                    if ui.checkbox(&mut assertion.enabled, "").changed() {
                        tab.dirty = true;
                    }
                });
            });

            let expr_id = base_id.with(("expr", idx));
            let expr_resp = table_cell_text(
                ui,
                palette,
                cols[1],
                expr_id,
                &mut assertion.expression,
                "res.status / res.body.id",
                true,
                false,
                None,
            );
            if expr_resp.changed() {
                tab.dirty = true;
            }
            if maybe_assertion_autocomplete(
                ui,
                palette,
                expr_resp.id,
                cols[1],
                expr_resp.has_focus(),
                &mut assertion.expression,
            ) {
                tab.dirty = true;
            }

            let (mut op, mut operand) = split_assertion_expected(&assertion.expected);
            let prev_op = op;
            ui.allocate_new_ui(
                egui::UiBuilder::new().max_rect(cols[2].shrink2(egui::vec2(4.0, 4.0))),
                |ui| {
                    ui.centered_and_justified(|ui| {
                        egui::ComboBox::from_id_salt(("assert_op", tab.id, idx))
                            .width((op_w - 10.0).max(70.0))
                            .selected_text(op)
                            .show_ui(ui, |ui| {
                                for &(candidate, _) in ASSERTION_OPS {
                                    ui.selectable_value(&mut op, candidate, candidate);
                                }
                            });
                    });
                },
            );

            let takes_arg = ASSERTION_OPS
                .iter()
                .find(|(name, _)| *name == op)
                .is_some_and(|(_, arg)| *arg);

            let operand_changed = if takes_arg {
                table_cell_text(
                    ui,
                    palette,
                    cols[3],
                    base_id.with(("exp", idx)),
                    &mut operand,
                    "Expected",
                    true,
                    false,
                    None,
                )
                .changed()
            } else {
                false
            };

            if op != prev_op || operand_changed {
                assertion.expected = join_assertion_expected(op, &operand);
                tab.dirty = true;
            }

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(cols[4]), |ui| {
                ui.centered_and_justified(|ui| {
                    if icon_button(ui, palette, icon::TRASH, "Delete assertion").clicked() {
                        remove_idx = Some(idx);
                    }
                });
            });
        }

        if let Some(idx) = remove_idx {
            tab.request.assertions.remove(idx);
            tab.dirty = true;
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

        let mut ghost_expr = String::new();
        let mut ghost_exp = String::new();
        let ge_id = base_id.with(("expr", row_count));
        let ge = table_cell_text(
            ui,
            palette,
            gcols[1],
            ge_id,
            &mut ghost_expr,
            "res.status",
            true,
            false,
            None,
        );
        maybe_assertion_autocomplete(
            ui,
            palette,
            ge.id,
            gcols[1],
            ge.has_focus(),
            &mut ghost_expr,
        );
        let gx = table_cell_text(
            ui,
            palette,
            gcols[3],
            base_id.with(("exp", row_count)),
            &mut ghost_exp,
            "200",
            true,
            false,
            None,
        );
        if (ge.changed() || gx.changed()) && (!ghost_expr.is_empty() || !ghost_exp.is_empty()) {
            let exp_str = if ghost_exp.is_empty() {
                String::from("eq 200")
            } else {
                format!("eq {ghost_exp}")
            };
            tab.request
                .assertions
                .push(Assertion::new(ghost_expr, exp_str));
            tab.dirty = true;
        }
    });
}

fn render_docs_tab(ui: &mut Ui, palette: Palette, tab: &mut RequestTabState) {
    field_label(ui, palette, "Request Documentation");
    let mut docs = tab.request.docs.clone().unwrap_or_default();
    let avail = ui.available_size();
    let h = (avail.y - 16.0).max(160.0);
    if ui
        .add_sized(
            egui::vec2(avail.x, h),
            egui::TextEdit::multiline(&mut docs)
                .id_salt(("req_docs", tab.id))
                .hint_text("Add notes, endpoint usage examples, or auth details…"),
        )
        .changed()
    {
        tab.request.docs = if docs.is_empty() { None } else { Some(docs) };
        tab.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cottonapi_core::Request;

    #[test]
    fn url_autocomplete_enter_accepts_without_triggering_send() {
        let ctx = egui::Context::default();
        let palette = crate::theme::palette_for(crate::state::AppTheme::Light);
        let vars = vec![Variable::new("arctic", "http://localhost:9090")];
        let mut tab = RequestTabState::from_request(
            1,
            None,
            Request::new("Get Image", Method::new("GET"), "{{"),
        );

        let raw = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(960.0, 640.0),
            )),
            ..Default::default()
        };

        let _ = ctx.run(raw(), |ctx| {
            crate::autocomplete::begin_frame(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut actions = Vec::new();
                render_request_bar(ui, palette, &mut tab, &vars, &mut actions);
            });
        });

        let mut actions = Vec::new();
        let _ = ctx.run(raw(), |ctx| {
            let mut actions = Vec::new();
            egui::CentralPanel::default().show(ctx, |ui| {
                render_request_bar(ui, palette, &mut tab, &[], &mut actions);
            });
        });

        let mut click_url = raw();
        click_url.events.push(egui::Event::PointerButton {
            pos: egui::pos2(160.0, 56.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        click_url.events.push(egui::Event::PointerButton {
            pos: egui::pos2(160.0, 56.0),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        let _ = ctx.run(click_url, |ctx| {
            crate::autocomplete::begin_frame(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                render_request_bar(ui, palette, &mut tab, &vars, &mut actions);
            });
        });

        let _ = ctx.run(raw(), |ctx| {
            crate::autocomplete::begin_frame(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                render_request_bar(ui, palette, &mut tab, &vars, &mut actions);
            });
        });

        let mut key_raw = raw();
        key_raw.events.push(egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: Some(egui::Key::Enter),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        let _ = ctx.run(key_raw, |ctx| {
            crate::autocomplete::begin_frame(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                render_request_bar(ui, palette, &mut tab, &vars, &mut actions);
            });
        });

        assert_eq!(tab.request.url, "{{arctic}}");
        assert!(
            !actions
                .iter()
                .any(|action| matches!(action, UiAction::SendActiveRequest)),
            "pressing Enter to accept autocomplete must not trigger SendActiveRequest"
        );
    }

    #[test]
    fn pasting_curl_into_url_bar_emits_apply_action_without_corrupting_url() {
        let ctx = egui::Context::default();
        let palette = crate::theme::palette_for(crate::state::AppTheme::Light);
        let mut tab = RequestTabState::from_request(
            42,
            None,
            Request::new("New Request", Method::new("GET"), "https://old.example/api"),
        );

        let raw = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(960.0, 640.0),
            )),
            ..Default::default()
        };

        let _ = ctx.run(raw(), |ctx| {
            let mut actions = Vec::new();
            egui::CentralPanel::default().show(ctx, |ui| {
                render_request_bar(ui, palette, &mut tab, &[], &mut actions);
            });
        });

        let mut click_url = raw();
        click_url.events.push(egui::Event::PointerButton {
            pos: egui::pos2(160.0, 56.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        click_url.events.push(egui::Event::PointerButton {
            pos: egui::pos2(160.0, 56.0),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        let _ = ctx.run(click_url, |ctx| {
            let mut actions = Vec::new();
            egui::CentralPanel::default().show(ctx, |ui| {
                render_request_bar(ui, palette, &mut tab, &[], &mut actions);
            });
        });

        let curl_cmd = "curl -X POST https://api.example.com/v1/pay \\\n  -H 'Content-Type: application/json' \\\n  -d '{\"ok\":true}'";
        let mut paste_raw = raw();
        paste_raw.events.push(egui::Event::Paste(curl_cmd.to_string()));
        let mut actions = Vec::new();
        let _ = ctx.run(paste_raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                render_request_bar(ui, palette, &mut tab, &[], &mut actions);
            });
        });

        assert_eq!(tab.request.url, "https://old.example/api");
        assert!(actions.iter().any(|action| matches!(
            action,
            UiAction::ApplyCurlToActiveTab(raw) if raw == curl_cmd
        )));
    }
}

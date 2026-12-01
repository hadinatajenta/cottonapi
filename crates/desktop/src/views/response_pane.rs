use cottonapi_engine::{AssertionResult, ResponseData};
use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Stroke, Ui,
};

use crate::highlight::{highlight_json, highlight_plain, highlight_xml};
use crate::state::{
    format_bytes, format_duration, RequestTabState, ResponseTab, SplitOrientation,
};
use crate::theme::{highlight_colors, status_color, Palette, RADIUS_CONTROL};
use crate::ui_kit::{
    caption, col_rects, draw_table_row_frame, ghost_button, icon, icon_button, paint_dot_grid,
    pill, table_container, table_header_cell, underline_tab,
};
use crate::views::UiAction;

const MAX_HIGHLIGHT_BYTES: usize = 150_000;

pub fn render(
    ui: &mut Ui,
    palette: Palette,
    is_dark: bool,
    split: &mut SplitOrientation,
    tab: &mut RequestTabState,
    actions: &mut Vec<UiAction>,
) {
    let has_content =
        tab.response.is_some() || tab.live_stream.is_some() || tab.in_flight_gen.is_some();

    render_header(ui, palette, split, tab, has_content, actions);
    ui.painter().hline(
        ui.available_rect_before_wrap().x_range(),
        ui.cursor().top(),
        Stroke::new(1.0, palette.divider),
    );
    ui.add_space(6.0);

    if !has_content {
        render_empty_response(ui, palette);
        return;
    }

    match tab.active_resp_tab {
        ResponseTab::Body => render_body_tab(ui, palette, is_dark, tab, actions),
        ResponseTab::Headers => render_headers_tab(ui, palette, tab, actions),
        ResponseTab::Assertions => render_assertions_tab(ui, palette, tab),
        ResponseTab::Console => render_console_tab(ui, palette, tab),
        ResponseTab::Stream => render_stream_tab(ui, palette, tab),
    }
}

fn render_empty_response(ui: &mut Ui, palette: Palette) {
    let rect = ui.available_rect_before_wrap();
    paint_dot_grid(ui, rect, palette.dot_grid);
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space((rect.height() * 0.38).max(20.0));
            ui.label(
                RichText::new(icon::PAPER_PLANE_TILT)
                    .size(28.0)
                    .color(palette.text_muted),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new("Send Request (⌘↩)")
                    .size(13.5)
                    .strong()
                    .color(palette.text_primary),
            );
            ui.add_space(2.0);
            caption(
                ui,
                palette,
                "Response body, headers, assertions, and SSE stream events appear here.",
            );
        });
    });
}

fn render_header(
    ui: &mut Ui,
    palette: Palette,
    split: &mut SplitOrientation,
    tab: &mut RequestTabState,
    has_content: bool,
    actions: &mut Vec<UiAction>,
) {
    let headers_count = if let Some(resp) = &tab.response {
        resp.headers.len()
    } else if let Some(live) = &tab.live_stream {
        live.headers.len()
    } else {
        0
    };

    let (passed, total) = tab
        .response
        .as_ref()
        .map(|r| {
            let p = r.assertions.iter().filter(|a| a.passed).count();
            (p, r.assertions.len())
        })
        .unwrap_or((0, 0));

    let (stream_count, is_sse) = if let Some(resp) = &tab.response {
        (resp.sse_events.len(), resp.is_sse)
    } else if let Some(live) = &tab.live_stream {
        (live.sse_events.len(), live.is_sse)
    } else {
        (0, false)
    };

    egui::Sides::new().height(26.0).spacing(8.0).show(
        ui,
        |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if has_content {
                if let Some(resp) = &tab.response {
                    let status_text = if resp.status_text.is_empty() {
                        resp.status.to_string()
                    } else {
                        format!("{} {}", resp.status, resp.status_text)
                    };
                    pill(ui, &status_text, status_color(palette, resp.status));
                    caption(ui, palette, format_duration(resp.elapsed_ms));
                    caption(ui, palette, format_bytes(resp.size_bytes));
                    caption(ui, palette, &resp.http_version);
                } else if let Some(live) = &tab.live_stream {
                    if live.cancelled {
                        pill(ui, "Cancelled", palette.warning);
                    } else if live.error.is_some() {
                        pill(ui, "Error", palette.danger);
                    } else if tab.in_flight_gen.is_some() {
                        if live.is_sse {
                            pill(ui, "Streaming…", palette.accent);
                        } else if let Some(status) = live.status {
                            let label = format!("{status} {}", live.status_text);
                            pill(ui, label.trim(), status_color(palette, status));
                        } else {
                            ui.add(egui::Spinner::new().size(13.0).color(palette.accent));
                            pill(ui, "Sending…", palette.accent);
                        }
                        if live.total_bytes > 0 {
                            caption(ui, palette, format_bytes(live.total_bytes));
                        }
                    }
                } else if tab.in_flight_gen.is_some() {
                    ui.add(egui::Spinner::new().size(13.0).color(palette.accent));
                    pill(ui, "Sending…", palette.accent);
                }
            } else {
                ui.add_space(2.0);
                ui.label(
                    RichText::new(format!("{}  Response", icon::TERMINAL))
                        .size(12.5)
                        .strong()
                        .color(palette.text_muted),
                );
            }
        },
        |ui| {
            render_dock_toggle(ui, palette, split, actions);
        },
    );

    if !has_content {
        return;
    }

    let headers_label = if headers_count > 0 {
        format!("Headers ({headers_count})")
    } else {
        String::from("Headers")
    };
    let assertions_label = if total > 0 {
        format!("Assertions ({passed}/{total})")
    } else {
        String::from("Assertions")
    };
    let console_count = tab
        .response
        .as_ref()
        .map(|r| r.script_logs.len() + r.env_updates.len() + r.warnings.len())
        .unwrap_or(0);
    let show_console =
        console_count > 0 || tab.active_resp_tab == ResponseTab::Console;
    let console_label = if console_count > 0 {
        format!("Console ({console_count})")
    } else {
        String::from("Console")
    };
    let show_stream =
        stream_count > 0 || is_sse || tab.active_resp_tab == ResponseTab::Stream;
    let stream_label = if stream_count > 0 {
        format!("Stream ({stream_count})")
    } else {
        String::from("Stream")
    };

    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if underline_tab(
            ui,
            palette,
            icon::CODE,
            "Body",
            tab.active_resp_tab == ResponseTab::Body,
        )
        .clicked()
        {
            tab.active_resp_tab = ResponseTab::Body;
        }
        if underline_tab(
            ui,
            palette,
            icon::LIST,
            &headers_label,
            tab.active_resp_tab == ResponseTab::Headers,
        )
        .clicked()
        {
            tab.active_resp_tab = ResponseTab::Headers;
        }
        if underline_tab(
            ui,
            palette,
            icon::CHECK_CIRCLE,
            &assertions_label,
            tab.active_resp_tab == ResponseTab::Assertions,
        )
        .clicked()
        {
            tab.active_resp_tab = ResponseTab::Assertions;
        }
        if show_console
            && underline_tab(
                ui,
                palette,
                icon::TERMINAL,
                &console_label,
                tab.active_resp_tab == ResponseTab::Console,
            )
            .clicked()
        {
            tab.active_resp_tab = ResponseTab::Console;
        }
        if show_stream
            && underline_tab(
                ui,
                palette,
                icon::BROADCAST,
                &stream_label,
                tab.active_resp_tab == ResponseTab::Stream,
            )
            .clicked()
        {
            tab.active_resp_tab = ResponseTab::Stream;
        }
    });
}

fn render_dock_toggle(
    ui: &mut Ui,
    palette: Palette,
    split: &mut SplitOrientation,
    actions: &mut Vec<UiAction>,
) {
    egui::Frame::new()
        .fill(palette.bg_surface)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (target, glyph, label, tip) in [
                    (
                        SplitOrientation::Horizontal,
                        icon::COLUMNS,
                        "Right",
                        "Dock Response on Right",
                    ),
                    (
                        SplitOrientation::Vertical,
                        icon::ROWS,
                        "Bottom",
                        "Dock Response on Bottom",
                    ),
                ] {
                    let active = *split == target;
                    let fill = if active {
                        palette.accent_soft
                    } else {
                        Color32::TRANSPARENT
                    };
                    let fg = if active {
                        palette.accent
                    } else {
                        palette.text_muted
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!("{glyph} {label}")).size(11.0).color(fg),
                            )
                            .fill(fill)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(4))
                            .min_size(egui::vec2(0.0, 20.0)),
                        )
                        .on_hover_text(tip)
                        .clicked()
                        && !active
                    {
                        *split = target;
                        actions.push(UiAction::PersistWorkspace);
                    }
                }
            });
        });
}

fn render_body_tab(
    ui: &mut Ui,
    palette: Palette,
    is_dark: bool,
    tab: &mut RequestTabState,
    actions: &mut Vec<UiAction>,
) {
    if let Some(err) = tab.live_stream.as_ref().and_then(|s| s.error.as_ref()) {
        egui::Frame::new()
            .fill(palette.danger.gamma_multiply(0.1))
            .stroke(Stroke::new(1.0, palette.danger.gamma_multiply(0.45)))
            .corner_radius(CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.label(RichText::new(err).size(12.5).color(palette.danger));
            });
        if tab.response.is_none() {
            return;
        }
        ui.add_space(6.0);
    }

    let (body_text, content_type) = extract_body_display(tab);
    let bar_w = ui.available_width();
    let compact = bar_w < 430.0;
    let right_reserve = if compact { 60.0 } else { 132.0 };
    let search_w = (bar_w - 175.0 - right_reserve).clamp(58.0, 160.0);

    egui::Sides::new().height(26.0).spacing(6.0).show(
        ui,
        |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if toggle_chip(ui, palette, "Pretty", tab.response_pretty).clicked() {
                tab.response_pretty = true;
            }
            if toggle_chip(ui, palette, "Raw", !tab.response_pretty).clicked() {
                tab.response_pretty = false;
            }
            if toggle_chip(ui, palette, "Wrap", tab.response_wrap).clicked() {
                tab.response_wrap = !tab.response_wrap;
            }

            ui.add_space(2.0);
            ui.add_sized(
                egui::vec2(search_w, 24.0),
                egui::TextEdit::singleline(&mut tab.response_search)
                    .id_salt(("resp_search", tab.id))
                    .hint_text("Find…"),
            );
        },
        |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let save_clicked = if compact {
                !body_text.is_empty()
                    && icon_button(ui, palette, icon::FLOPPY_DISK, "Save Response Body…")
                        .clicked()
            } else {
                ghost_button(ui, palette, icon::FLOPPY_DISK, "Save", !body_text.is_empty())
                    .on_hover_text("Save Response Body…")
                    .clicked()
            };
            if save_clicked {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("response.txt")
                    .save_file()
                {
                    if let Err(err) = std::fs::write(&path, body_text.as_bytes()) {
                        actions.push(UiAction::CopyText {
                            text: String::new(),
                            notice: format!("Failed to save body: {err}"),
                        });
                    } else {
                        actions.push(UiAction::CopyText {
                            text: String::new(),
                            notice: format!("Saved body to {}", path.display()),
                        });
                    }
                }
            }

            let copy_clicked = if compact {
                !body_text.is_empty()
                    && icon_button(ui, palette, icon::COPY, "Copy Response Body").clicked()
            } else {
                ghost_button(ui, palette, icon::COPY, "Copy", !body_text.is_empty()).clicked()
            };
            if copy_clicked {
                actions.push(UiAction::CopyText {
                    text: body_text.clone(),
                    notice: String::from("Copied response body"),
                });
            }
        },
    );

    ui.add_space(6.0);

    let hl_colors = highlight_colors(palette, is_dark);
    let search_needle = tab.response_search.trim().to_ascii_lowercase();
    let wrap = tab.response_wrap;

    let lines: Vec<&str> = if body_text.is_empty() {
        Vec::new()
    } else {
        body_text.lines().collect()
    };

    if lines.is_empty() {
        caption(ui, palette, "(empty response body)");
        return;
    }

    let is_json = content_type
        .as_deref()
        .is_some_and(|ct| ct.to_ascii_lowercase().contains("json"))
        || body_text.trim_start().starts_with('{')
        || body_text.trim_start().starts_with('[');
    let is_xml = content_type
        .as_deref()
        .is_some_and(|ct| ct.to_ascii_lowercase().contains("xml") || ct.contains("html"))
        || body_text.trim_start().starts_with('<');

    let mut scroll = egui::ScrollArea::both()
        .id_salt(("resp_body_scroll", tab.id))
        .auto_shrink([false, false]);
    if wrap {
        scroll = egui::ScrollArea::vertical()
            .id_salt(("resp_body_scroll", tab.id))
            .auto_shrink([false, false]);
    }

    let use_syntax = body_text.len() <= MAX_HIGHLIGHT_BYTES;

    scroll.show_rows(ui, 18.0, lines.len(), |ui, row_range| {
        let gutter_w = 42.0;
        let font = FontId::new(12.0, FontFamily::Monospace);

        for row_idx in row_range {
            let line = lines[row_idx];
            let is_match =
                !search_needle.is_empty() && line.to_ascii_lowercase().contains(&search_needle);

            ui.horizontal_top(|ui| {
                if is_match {
                    let row_rect = ui.available_rect_before_wrap();
                    let hl_rect = egui::Rect::from_min_size(
                        row_rect.min,
                        egui::vec2(row_rect.width(), 18.0),
                    );
                    ui.painter()
                        .rect_filled(hl_rect, CornerRadius::ZERO, palette.warning.gamma_multiply(0.16));
                }

                ui.add_sized(
                    egui::vec2(gutter_w, 17.0),
                    egui::Label::new(
                        RichText::new(format!("{:>4}", row_idx + 1))
                            .font(FontId::new(11.0, FontFamily::Monospace))
                            .color(palette.text_muted),
                    )
                    .selectable(false),
                );

                let mut job = if !use_syntax {
                    highlight_plain(line, font.clone(), hl_colors.text)
                } else if is_json {
                    highlight_json(line, font.clone(), hl_colors)
                } else if is_xml {
                    highlight_xml(line, font.clone(), hl_colors)
                } else {
                    highlight_plain(line, font.clone(), hl_colors.text)
                };

                if wrap {
                    job.wrap.max_width = (ui.available_width() - 8.0).max(80.0);
                    ui.add(egui::Label::new(job));
                } else {
                    job.wrap.max_width = f32::INFINITY;
                    ui.add(egui::Label::new(job).extend());
                }
            });
        }
    });
}

fn extract_body_display(tab: &RequestTabState) -> (String, Option<String>) {
    if let Some(resp) = &tab.response {
        let text = if tab.response_pretty {
            resp.pretty_body()
        } else {
            resp.body_text()
        };
        return (text, resp.content_type.clone());
    }
    if let Some(live) = &tab.live_stream {
        let text = String::from_utf8_lossy(&live.body_bytes).into_owned();
        return (text, None);
    }
    (String::new(), None)
}

fn toggle_chip(ui: &mut Ui, palette: Palette, label: &str, active: bool) -> egui::Response {
    let fill = if active {
        palette.accent_soft
    } else {
        palette.bg_surface
    };
    let stroke = if active {
        Stroke::new(1.0, palette.accent)
    } else {
        Stroke::new(1.0, palette.border)
    };
    let color = if active {
        palette.accent
    } else {
        palette.text_muted
    };
    ui.add(
        egui::Button::new(RichText::new(label).size(11.5).color(color))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(255)),
    )
}

fn render_headers_tab(
    ui: &mut Ui,
    palette: Palette,
    tab: &RequestTabState,
    actions: &mut Vec<UiAction>,
) {
    let headers = if let Some(resp) = &tab.response {
        &resp.headers
    } else if let Some(live) = &tab.live_stream {
        &live.headers
    } else {
        return;
    };

    if headers.is_empty() {
        caption(ui, palette, "No response headers.");
        return;
    }

    egui::ScrollArea::vertical()
        .id_salt(("resp_headers_scroll", tab.id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let avail = (ui.available_width() - 4.0).max(260.0);
            let inner_w = (avail - 2.0).max(258.0);
            let copy_w = 34.0;
            let key_w = ((inner_w - copy_w) * 0.36).max(90.0);
            let val_w = (inner_w - copy_w - key_w).max(100.0);
            let col_widths = [key_w, val_w, copy_w];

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
                let hcols = col_rects(header_rect, &col_widths);
                table_header_cell(ui, palette, hcols[0], "HEADER");
                table_header_cell(ui, palette, hcols[1], "VALUE");

                for (idx, kv) in headers.iter().enumerate() {
                    let row_bg = if idx % 2 == 1 {
                        palette.row_alt
                    } else {
                        palette.bg_card
                    };
                    let row_rect = draw_table_row_frame(
                        ui,
                        palette,
                        inner_w,
                        30.0,
                        &col_widths,
                        row_bg,
                        idx + 1 < headers.len(),
                    );
                    let cols = col_rects(row_rect, &col_widths);

                    let k_inner = cols[0].shrink2(egui::vec2(8.0, 2.0));
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(k_inner), |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&kv.name)
                                        .font(FontId::new(12.0, FontFamily::Monospace))
                                        .strong()
                                        .color(palette.text_primary),
                                )
                                .truncate(),
                            );
                        });
                    });

                    let v_inner = cols[1].shrink2(egui::vec2(8.0, 2.0));
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(v_inner), |ui| {
                        ui.horizontal_centered(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&kv.value)
                                        .font(FontId::new(12.0, FontFamily::Monospace))
                                        .color(palette.text_muted),
                                )
                                .truncate(),
                            );
                        });
                    });

                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(cols[2]), |ui| {
                        ui.centered_and_justified(|ui| {
                            if icon_button(ui, palette, icon::COPY, "Copy header").clicked() {
                                actions.push(UiAction::CopyText {
                                    text: format!("{}: {}", kv.name, kv.value),
                                    notice: format!("Copied header `{}`", kv.name),
                                });
                            }
                        });
                    });
                }
            });
        });
}

fn render_assertions_tab(ui: &mut Ui, palette: Palette, tab: &RequestTabState) {
    let Some(resp) = &tab.response else {
        caption(ui, palette, "Assertions are evaluated once the response completes.");
        return;
    };

    if resp.assertions.is_empty() {
        caption(ui, palette, "No assertions configured for this request.");
        return;
    }

    let passed = resp.assertions.iter().filter(|a| a.passed).count();
    let failed = resp.assertions.len().saturating_sub(passed);
    let summary_color = if failed == 0 {
        palette.success
    } else {
        palette.danger
    };

    egui::Frame::new()
        .fill(summary_color.gamma_multiply(0.1))
        .stroke(Stroke::new(1.0, summary_color.gamma_multiply(0.4)))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 20.0).max(160.0));
            ui.horizontal(|ui| {
                pill(ui, &format!("{passed} Passed"), palette.success);
                pill(ui, &format!("{failed} Failed"), palette.danger);
            });
        });

    ui.add_space(8.0);

    egui::ScrollArea::vertical()
        .id_salt(("resp_assertions_scroll", tab.id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for res in &resp.assertions {
                render_assertion_card(ui, palette, res);
                ui.add_space(6.0);
            }
        });
}

fn render_assertion_card(ui: &mut Ui, palette: Palette, res: &AssertionResult) {
    let tone = if res.passed {
        palette.success
    } else {
        palette.danger
    };
    egui::Frame::new()
        .fill(palette.bg_surface)
        .stroke(Stroke::new(1.0, tone.gamma_multiply(0.4)))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 20.0).max(160.0));
            ui.horizontal(|ui| {
                pill(ui, if res.passed { "PASS" } else { "FAIL" }, tone);
                ui.label(
                    RichText::new(&res.expression)
                        .font(FontId::new(12.0, FontFamily::Monospace))
                        .strong()
                        .color(palette.text_primary),
                );
            });
            ui.add_space(3.0);
            caption(
                ui,
                palette,
                format!("Expected: {}   |   Actual: {}", res.expected, res.actual),
            );
            if let Some(msg) = &res.message {
                ui.label(RichText::new(msg).size(11.5).color(palette.danger));
            }
        });
}

fn render_console_tab(ui: &mut Ui, palette: Palette, tab: &RequestTabState) {
    let Some(resp) = &tab.response else {
        caption(
            ui,
            palette,
            "Script logs, environment updates, and runtime warnings appear here.",
        );
        return;
    };

    if resp.script_logs.is_empty() && resp.env_updates.is_empty() && resp.warnings.is_empty() {
        caption(ui, palette, "No console output recorded for this response.");
        return;
    }

    egui::ScrollArea::vertical()
        .id_salt(("resp_console_scroll", tab.id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if !resp.env_updates.is_empty() {
                ui.label(
                    RichText::new("Environment Updates")
                        .size(12.0)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.add_space(4.0);
                for (k, v) in &resp.env_updates {
                    egui::Frame::new()
                        .fill(palette.bg_surface)
                        .stroke(Stroke::new(1.0, palette.divider))
                        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                        .inner_margin(Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.set_width((ui.available_width() - 16.0).max(160.0));
                            ui.horizontal(|ui| {
                                pill(ui, "ENV", palette.success);
                                ui.label(
                                    RichText::new(k)
                                        .font(FontId::new(12.0, FontFamily::Monospace))
                                        .strong()
                                        .color(palette.text_primary),
                                );
                                ui.label(
                                    RichText::new("=")
                                        .font(FontId::new(12.0, FontFamily::Monospace))
                                        .color(palette.text_muted),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(v)
                                            .font(FontId::new(12.0, FontFamily::Monospace))
                                            .color(palette.accent),
                                    )
                                    .truncate(),
                                );
                            });
                        });
                    ui.add_space(4.0);
                }
                ui.add_space(8.0);
            }

            if !resp.script_logs.is_empty() {
                ui.label(
                    RichText::new("Console Output")
                        .size(12.0)
                        .strong()
                        .color(palette.text_primary),
                );
                ui.add_space(4.0);
                for log in &resp.script_logs {
                    let level_color = match log.level.as_str() {
                        "error" => palette.danger,
                        "warn" => palette.warning,
                        _ => palette.info,
                    };
                    egui::Frame::new()
                        .fill(palette.bg_surface)
                        .stroke(Stroke::new(1.0, palette.divider))
                        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_width((ui.available_width() - 16.0).max(160.0));
                            ui.horizontal(|ui| {
                                pill(ui, &log.level.to_ascii_uppercase(), level_color);
                                pill(ui, &log.scope, palette.text_muted);
                            });
                            ui.add_space(3.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&log.message)
                                        .font(FontId::new(12.0, FontFamily::Monospace))
                                        .color(palette.text_primary),
                                )
                                .wrap(),
                            );
                        });
                    ui.add_space(4.0);
                }
                ui.add_space(8.0);
            }

            if !resp.warnings.is_empty() {
                ui.label(
                    RichText::new("Warnings")
                        .size(12.0)
                        .strong()
                        .color(palette.warning),
                );
                ui.add_space(4.0);
                for warn in &resp.warnings {
                    egui::Frame::new()
                        .fill(palette.warning.gamma_multiply(0.1))
                        .stroke(Stroke::new(1.0, palette.warning.gamma_multiply(0.4)))
                        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_width((ui.available_width() - 16.0).max(160.0));
                            ui.label(RichText::new(warn).size(12.0).color(palette.warning));
                        });
                    ui.add_space(4.0);
                }
            }
        });
}

fn render_stream_tab(ui: &mut Ui, palette: Palette, tab: &RequestTabState) {
    let events = if let Some(resp) = &tab.response {
        &resp.sse_events
    } else if let Some(live) = &tab.live_stream {
        &live.sse_events
    } else {
        return;
    };

    if events.is_empty() {
        caption(ui, palette, "No Server-Sent Events received.");
        return;
    }

    egui::ScrollArea::vertical()
        .id_salt(("resp_stream_scroll", tab.id))
        .stick_to_bottom(true)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (idx, ev) in events.iter().enumerate() {
                egui::Frame::new()
                    .fill(palette.bg_surface)
                    .stroke(Stroke::new(1.0, palette.divider))
                    .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                    .inner_margin(Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.set_width((ui.available_width() - 20.0).max(160.0));
                        ui.horizontal(|ui| {
                            pill(ui, &format!("#{}", idx + 1), palette.accent);
                            if let Some(name) = &ev.event {
                                pill(ui, name, palette.violet);
                            }
                            if let Some(id) = &ev.id {
                                caption(ui, palette, format!("id: {id}"));
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    caption(ui, palette, format!("+{} ms", ev.received_ms));
                                },
                            );
                        });
                        ui.add_space(4.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(&ev.data)
                                    .font(FontId::new(12.0, FontFamily::Monospace))
                                    .color(palette.text_primary),
                            )
                            .wrap(),
                        );
                    });
                ui.add_space(5.0);
            }
        });
}

#[allow(dead_code)]
fn _unused_response_data(_r: &ResponseData) {}

use cottonapi_core::Variable;
use eframe::egui::{
    self, epaint::Shadow, Color32, CornerRadius, FontFamily, FontId, Margin, Rect, RichText,
    Sense, Stroke, StrokeKind, Ui,
};

use crate::theme::{Palette, RADIUS_CONTROL};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionKind {
    HeaderName,
    HeaderValue,
    Variable,
    Assertion,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub insert: String,
    pub label: String,
    pub detail: String,
    pub kind: SuggestionKind,
}

const STANDARD_HEADERS: &[(&str, &str)] = &[
    ("Accept", "Response media type"),
    ("Accept-Charset", "Preferred charsets"),
    ("Accept-Encoding", "Compression (gzip, br)"),
    ("Accept-Language", "Preferred locale"),
    ("Authorization", "Credentials / Bearer token"),
    ("Cache-Control", "Caching directives"),
    ("Connection", "keep-alive / close"),
    ("Content-Type", "Request payload MIME type"),
    ("Cookie", "Request cookies"),
    ("Host", "Target host header"),
    ("If-Match", "Conditional ETag match"),
    ("If-None-Match", "Conditional cache ETag"),
    ("Origin", "CORS origin header"),
    ("Pragma", "Legacy cache directive"),
    ("Referer", "Referring URL"),
    ("User-Agent", "Client identifier"),
    ("X-Api-Key", "Custom API key"),
    ("X-Correlation-Id", "Request correlation ID"),
    ("X-Forwarded-For", "Client IP proxy header"),
    ("X-Request-Id", "Unique request ID"),
    ("X-Requested-With", "AJAX / XMLHttpRequest"),
    ("X-Trace-Id", "Distributed trace ID"),
];

const BUILTIN_VARS: &[(&str, &str)] = &[
    ("$timestamp", "Unix seconds"),
    ("$isoTimestamp", "UTC ISO-8601"),
    ("$randomInt", "Random integer"),
    ("$guid", "UUID v4"),
];

const ASSERTION_EXPRS: &[(&str, &str)] = &[
    ("res.status", "HTTP status code"),
    ("res.responseTime", "Duration in ms"),
    ("res.body", "Full body or JSON root"),
    ("res.body.data", "JSON data field"),
    ("res.body.message", "JSON message field"),
    ("res.body.status", "JSON status field"),
    ("res.headers.content-type", "Content-Type header"),
    ("res.headers.authorization", "Authorization header"),
];

pub fn header_name_suggestions(query: &str) -> Vec<Suggestion> {
    let needle = query.trim().to_ascii_lowercase();
    let mut prefix = Vec::new();
    let mut contains = Vec::new();
    for &(name, detail) in STANDARD_HEADERS {
        let lower = name.to_ascii_lowercase();
        if needle.is_empty() || lower.starts_with(&needle) {
            if lower == needle {
                continue;
            }
            prefix.push(Suggestion {
                insert: name.to_string(),
                label: name.to_string(),
                detail: detail.to_string(),
                kind: SuggestionKind::HeaderName,
            });
        } else if lower.contains(&needle) {
            contains.push(Suggestion {
                insert: name.to_string(),
                label: name.to_string(),
                detail: detail.to_string(),
                kind: SuggestionKind::HeaderName,
            });
        }
    }
    prefix.extend(contains);
    prefix
}

pub fn variable_suggestions(
    text: &str,
    active_vars: &[Variable],
) -> Option<(usize, Vec<Suggestion>)> {
    let open_idx = text.rfind("{{")?;
    let after = &text[open_idx + 2..];
    if after.contains("}}") {
        return None;
    }
    let needle = after.to_ascii_lowercase();
    let mut out = Vec::new();

    for var in active_vars.iter().filter(|v| v.enabled && !v.name.is_empty()) {
        if needle.is_empty() || var.name.to_ascii_lowercase().contains(&needle) {
            let detail = if var.secret {
                String::from("••••••")
            } else {
                truncate_detail(&var.value, 28)
            };
            out.push(Suggestion {
                insert: format!("{{{{{}}}}}", var.name),
                label: format!("{{{{{}}}}}", var.name),
                detail,
                kind: SuggestionKind::Variable,
            });
        }
    }

    for &(name, desc) in BUILTIN_VARS {
        if needle.is_empty() || name.to_ascii_lowercase().contains(&needle) {
            out.push(Suggestion {
                insert: format!("{{{{{name}}}}}"),
                label: format!("{{{{{name}}}}}"),
                detail: desc.to_string(),
                kind: SuggestionKind::Variable,
            });
        }
    }

    Some((open_idx, out))
}

pub fn header_value_suggestions(
    header_name: &str,
    query: &str,
    active_vars: &[Variable],
) -> Vec<Suggestion> {
    if let Some((_, vars)) = variable_suggestions(query, active_vars) {
        return vars;
    }

    let key = header_name.trim().to_ascii_lowercase();
    let candidates: &[(&str, &str)] = match key.as_str() {
        "content-type" | "accept" => &[
            ("application/json", "JSON payload"),
            ("application/x-www-form-urlencoded", "Form encoded"),
            ("multipart/form-data", "Multipart form"),
            ("text/plain", "Plain text"),
            ("text/html", "HTML document"),
            ("application/xml", "XML document"),
            ("text/event-stream", "SSE stream"),
            ("*/*", "Any content type"),
        ],
        "authorization" => &[
            ("Bearer {{token}}", "Bearer token variable"),
            ("Bearer ", "Bearer token prefix"),
            ("Basic ", "Basic auth prefix"),
        ],
        "cache-control" => &[
            ("no-cache", "Revalidate before reuse"),
            ("no-store", "Do not cache"),
            ("max-age=0", "Immediate stale"),
            ("max-age=3600", "Cache 1 hour"),
        ],
        "accept-encoding" => &[
            ("gzip, deflate, br", "Standard encodings"),
            ("gzip", "Gzip only"),
            ("identity", "Uncompressed"),
        ],
        "connection" => &[("keep-alive", "Persistent"), ("close", "Close after response")],
        _ => &[],
    };

    let needle = query.trim().to_ascii_lowercase();
    let mut out = Vec::new();
    for &(val, detail) in candidates {
        let lower = val.to_ascii_lowercase();
        if (needle.is_empty() || lower.contains(&needle)) && lower != needle {
            out.push(Suggestion {
                insert: val.to_string(),
                label: val.to_string(),
                detail: detail.to_string(),
                kind: SuggestionKind::HeaderValue,
            });
        }
    }
    out
}

pub fn assertion_expression_suggestions(query: &str) -> Vec<Suggestion> {
    let needle = query.trim().to_ascii_lowercase();
    let mut out = Vec::new();
    for &(expr, detail) in ASSERTION_EXPRS {
        let lower = expr.to_ascii_lowercase();
        if (needle.is_empty() || lower.contains(&needle)) && lower != needle {
            out.push(Suggestion {
                insert: expr.to_string(),
                label: expr.to_string(),
                detail: detail.to_string(),
                kind: SuggestionKind::Assertion,
            });
        }
    }
    out
}

#[derive(Debug, Clone, Default)]
struct PopupState {
    selected: usize,
}

const ACTIVE_POPUP_KEY: &str = "cottonapi_active_autocomplete_id";

pub fn maybe_var_autocomplete(
    ui: &mut Ui,
    palette: Palette,
    id: egui::Id,
    anchor_rect: Rect,
    has_focus: bool,
    text: &mut String,
    active_vars: &[Variable],
) -> bool {
    let Some((replace_from, suggestions)) = variable_suggestions(text, active_vars) else {
        return false;
    };
    show_autocomplete_popup(
        ui,
        palette,
        id,
        anchor_rect,
        has_focus,
        &suggestions,
        text,
        Some(replace_from),
    )
}

pub fn maybe_header_name_autocomplete(
    ui: &mut Ui,
    palette: Palette,
    id: egui::Id,
    anchor_rect: Rect,
    has_focus: bool,
    text: &mut String,
) -> bool {
    let suggestions = header_name_suggestions(text);
    show_autocomplete_popup(
        ui,
        palette,
        id,
        anchor_rect,
        has_focus,
        &suggestions,
        text,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn maybe_header_value_autocomplete(
    ui: &mut Ui,
    palette: Palette,
    id: egui::Id,
    anchor_rect: Rect,
    has_focus: bool,
    header_name: &str,
    text: &mut String,
    active_vars: &[Variable],
) -> bool {
    if let Some((replace_from, suggestions)) = variable_suggestions(text, active_vars) {
        return show_autocomplete_popup(
            ui,
            palette,
            id,
            anchor_rect,
            has_focus,
            &suggestions,
            text,
            Some(replace_from),
        );
    }
    let suggestions = header_value_suggestions(header_name, text, active_vars);
    show_autocomplete_popup(
        ui,
        palette,
        id,
        anchor_rect,
        has_focus,
        &suggestions,
        text,
        None,
    )
}

pub fn maybe_assertion_autocomplete(
    ui: &mut Ui,
    palette: Palette,
    id: egui::Id,
    anchor_rect: Rect,
    has_focus: bool,
    text: &mut String,
) -> bool {
    let suggestions = assertion_expression_suggestions(text);
    show_autocomplete_popup(
        ui,
        palette,
        id,
        anchor_rect,
        has_focus,
        &suggestions,
        text,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn show_autocomplete_popup(
    ui: &mut Ui,
    palette: Palette,
    id: egui::Id,
    anchor_rect: Rect,
    has_focus: bool,
    suggestions: &[Suggestion],
    text: &mut String,
    replace_from: Option<usize>,
) -> bool {
    let ctx = ui.ctx().clone();
    let active_key = egui::Id::new(ACTIVE_POPUP_KEY);
    let current_active: Option<egui::Id> = ctx.data(|d| d.get_temp(active_key));

    if has_focus && !suggestions.is_empty() {
        ctx.data_mut(|d| d.insert_temp(active_key, Some(id)));
    } else if current_active != Some(id) {
        return false;
    }

    if suggestions.is_empty() {
        if current_active == Some(id) {
            ctx.data_mut(|d| d.insert_temp(active_key, Option::<egui::Id>::None));
        }
        return false;
    }

    let state_id = id.with("popup_state");
    let mut popup_state: PopupState = ctx.data(|d| d.get_temp(state_id)).unwrap_or_default();
    if popup_state.selected >= suggestions.len() {
        popup_state.selected = 0;
    }

    let mut accept_idx: Option<usize> = None;
    let mut dismiss = false;

    if has_focus {
        ctx.input(|i| {
            if i.key_pressed(egui::Key::ArrowDown) {
                popup_state.selected = (popup_state.selected + 1) % suggestions.len();
            } else if i.key_pressed(egui::Key::ArrowUp) {
                popup_state.selected = if popup_state.selected == 0 {
                    suggestions.len() - 1
                } else {
                    popup_state.selected - 1
                };
            } else if i.key_pressed(egui::Key::Tab) {
                accept_idx = Some(popup_state.selected);
            } else if i.key_pressed(egui::Key::Escape) {
                dismiss = true;
            }
        });
    }

    if dismiss {
        ctx.data_mut(|d| d.insert_temp(active_key, Option::<egui::Id>::None));
        return false;
    }

    let screen = ctx.screen_rect();
    let popup_w = anchor_rect.width().clamp(240.0, 380.0);
    let max_h: f32 = 200.0;
    let space_below = screen.bottom() - anchor_rect.bottom();
    let pos_y = if space_below >= 140.0 {
        anchor_rect.bottom() + 2.0
    } else {
        (anchor_rect.top() - max_h.min(suggestions.len() as f32 * 26.0 + 12.0) - 2.0)
            .max(screen.top() + 8.0)
    };
    let pos_x = anchor_rect
        .left()
        .min((screen.right() - popup_w - 8.0).max(screen.left() + 8.0));

    let is_dark = palette.bg_card.r() < 128;
    let area_resp = egui::Area::new(id.with("ac_area"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(pos_x, pos_y))
        .show(&ctx, |ui| {
            egui::Frame::new()
                .fill(palette.bg_card)
                .stroke(Stroke::new(1.0, palette.border))
                .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                .shadow(Shadow {
                    offset: [0, 6],
                    blur: 18,
                    spread: 0,
                    color: Color32::from_black_alpha(if is_dark { 140 } else { 36 }),
                })
                .inner_margin(Margin::same(4))
                .show(ui, |ui| {
                    ui.set_width(popup_w);
                    egui::ScrollArea::vertical()
                        .id_salt(id.with("ac_scroll"))
                        .max_height(max_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for (idx, item) in suggestions.iter().enumerate() {
                                let is_sel = idx == popup_state.selected;
                                let row_w = ui.available_width();
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(row_w, 24.0),
                                    Sense::click(),
                                );
                                if ui.is_rect_visible(rect) {
                                    let bg = if is_sel {
                                        palette.accent_soft
                                    } else if resp.hovered() {
                                        palette.bg_hover
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    if bg != Color32::TRANSPARENT {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(4),
                                            bg,
                                        );
                                    }
                                }
                                let inner = rect.shrink2(egui::vec2(8.0, 2.0));
                                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
                                    ui.horizontal_centered(|ui| {
                                        let kind_color = match item.kind {
                                            SuggestionKind::Variable => palette.accent,
                                            SuggestionKind::HeaderName => palette.info,
                                            SuggestionKind::HeaderValue => palette.success,
                                            SuggestionKind::Assertion => palette.violet,
                                        };
                                        ui.label(
                                            RichText::new(&item.label)
                                                .font(FontId::new(12.0, FontFamily::Monospace))
                                                .color(if is_sel {
                                                    palette.accent
                                                } else {
                                                    kind_color
                                                }),
                                        );
                                        if !item.detail.is_empty() {
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&item.detail)
                                                                .size(11.0)
                                                                .color(palette.text_muted),
                                                        )
                                                        .truncate(),
                                                    );
                                                },
                                            );
                                        }
                                    });
                                });

                                if resp.hovered() {
                                    popup_state.selected = idx;
                                }
                                if resp.clicked() {
                                    accept_idx = Some(idx);
                                }
                            }
                        });
                });
        });

    if !has_focus && ctx.input(|i| i.pointer.any_pressed()) && !area_resp.response.hovered() {
        let pointer_in = ctx
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|p| area_resp.response.rect.contains(p) || anchor_rect.contains(p));
        if !pointer_in {
            ctx.data_mut(|d| d.insert_temp(active_key, Option::<egui::Id>::None));
        }
    }

    ctx.data_mut(|d| d.insert_temp(state_id, popup_state));

    if let Some(idx) = accept_idx {
        if let Some(choice) = suggestions.get(idx) {
            match replace_from {
                Some(start) if start <= text.len() && text.is_char_boundary(start) => {
                    text.replace_range(start.., &choice.insert);
                }
                _ => {
                    *text = choice.insert.clone();
                }
            }
            ctx.data_mut(|d| d.insert_temp(active_key, Option::<egui::Id>::None));
            return true;
        }
    }

    let _ = StrokeKind::Inside;
    false
}

fn truncate_detail(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let head: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{head}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_name_suggestions_prioritize_prefix_match() {
        let results = header_name_suggestions("con");
        assert!(!results.is_empty());
        assert!(results[0].label.to_ascii_lowercase().starts_with("con"));
        assert!(results.iter().any(|s| s.label == "Content-Type"));
        assert!(results.iter().any(|s| s.label == "Connection"));
    }

    #[test]
    fn header_value_suggestions_match_content_type_and_auth() {
        let ct = header_value_suggestions("Content-Type", "json", &[]);
        assert_eq!(ct[0].insert, "application/json");

        let auth = header_value_suggestions("Authorization", "", &[]);
        assert!(auth.iter().any(|s| s.insert.starts_with("Bearer")));
    }

    #[test]
    fn variable_suggestions_detect_unclosed_braces_and_mask_secrets() {
        let mut secret = Variable::new("api_secret", "super-secret-value");
        secret.secret = true;
        let vars = vec![
            Variable::new("arctic_url", "http://localhost:9090"),
            secret,
        ];

        let (start, items) = variable_suggestions("https://x/{{arc", &vars).expect("match");
        assert_eq!(start, 10);
        assert_eq!(items[0].insert, "{{arctic_url}}");
        assert_eq!(items[0].detail, "http://localhost:9090");

        let (_, all) = variable_suggestions("{{", &vars).expect("all");
        let sec = all.iter().find(|s| s.label == "{{api_secret}}").unwrap();
        assert_eq!(sec.detail, "••••••");

        assert!(variable_suggestions("{{arctic_url}}/ping", &vars).is_none());
    }

    #[test]
    fn assertion_suggestions_filter_cleanly() {
        let res = assertion_expression_suggestions("res.st");
        assert!(res.iter().any(|s| s.insert == "res.status"));
    }
}

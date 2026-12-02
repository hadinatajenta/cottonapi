use cottonapi_core::Variable;
use eframe::egui::{
    self,
    epaint::Shadow,
    text::{CCursor, CCursorRange},
    Color32, CornerRadius, FontFamily, FontId, Margin, Rect, RichText, Sense, Stroke, StrokeKind,
    Ui,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariableEdit {
    pub start: usize,
    pub end: usize,
    pub suggestions: Vec<Suggestion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariableToken<'a> {
    pub name: &'a str,
    pub start_byte: usize,
    pub end_byte: usize,
    pub start_char: usize,
    pub end_char: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoveredVariableValue {
    Resolved { value: String, secret: bool },
    Builtin { description: String },
    Disabled,
    Undefined,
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
    cursor: usize,
    active_vars: &[Variable],
) -> Option<VariableEdit> {
    let cursor = clamp_cursor(text, cursor);
    let start = text[..cursor].rfind("{{")?;
    if text[start + 2..cursor].contains("}}") {
        return None;
    }
    let end = match token_close(text, cursor) {
        Some(close) => close + 2,
        None => cursor,
    };
    let query = text[start + 2..cursor].to_ascii_lowercase();
    Some(VariableEdit {
        start,
        end,
        suggestions: variable_candidates(&query, active_vars),
    })
}

pub fn variable_suggestions_manual(
    text: &str,
    cursor: usize,
    active_vars: &[Variable],
) -> Option<VariableEdit> {
    let cursor = clamp_cursor(text, cursor);
    let start = text[..cursor].rfind("{{")?;
    let close = start + 2 + text[start + 2..].find("}}")?;
    if cursor > close {
        return None;
    }
    let query = text[start + 2..cursor].to_ascii_lowercase();
    Some(VariableEdit {
        start,
        end: close + 2,
        suggestions: variable_candidates(&query, active_vars),
    })
}

pub fn apply_variable_suggestion(text: &mut String, edit: &VariableEdit, insert: &str) -> usize {
    match apply_replacement(text, edit.start, edit.end, insert) {
        Some(cursor) => cursor,
        None => text.len(),
    }
}

pub fn auto_close_braces(text: &mut String, cursor: usize) -> Option<usize> {
    let cursor = clamp_cursor(text, cursor);
    if !text[..cursor].ends_with("{{") || text[cursor..].starts_with("}}") {
        return None;
    }
    text.insert_str(cursor, "}}");
    Some(cursor)
}

pub fn handle_brace_edit(prev_text: &str, text: &mut String, cursor: usize) -> Option<usize> {
    let cursor = clamp_cursor(text, cursor);
    if text.len() == prev_text.len() + 1
        && cursor >= 2
        && text[..cursor].ends_with("{{")
        && !text[cursor..].starts_with("}}")
        && prev_text == format!("{}{}", &text[..cursor - 1], &text[cursor..])
    {
        return auto_close_braces(text, cursor);
    }

    if prev_text.len() == text.len() + 1
        && cursor >= 1
        && text[..cursor].ends_with('{')
        && text[cursor..].starts_with("}}")
        && prev_text == format!("{}{{{}", &text[..cursor], &text[cursor..])
    {
        text.replace_range((cursor - 1)..(cursor + 2), "");
        return Some(cursor - 1);
    }

    None
}

#[allow(dead_code)]
pub fn undefined_variables(text: &str, active_vars: &[Variable]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut search_from = 0;
    while let Some(open_rel) = text[search_from..].find("{{") {
        let open = search_from + open_rel;
        let name_start = open + 2;
        let Some(close_rel) = text[name_start..].find("}}") else {
            break;
        };
        let close = name_start + close_rel;
        if let Some(nested_rel) = text[name_start..close].find("{{") {
            search_from = name_start + nested_rel;
            continue;
        }
        let name = &text[name_start..close];
        if !name.is_empty()
            && !names.iter().any(|existing| existing == name)
            && !active_vars.iter().any(|var| var.name == name)
            && !BUILTIN_VARS.iter().any(|(builtin, _)| *builtin == name)
        {
            names.push(name.to_string());
        }
        search_from = close + 2;
    }
    names.sort();
    names
}

pub fn variable_tokens(text: &str) -> Vec<VariableToken<'_>> {
    let mut tokens = Vec::new();
    let mut search_from = 0usize;
    let mut char_offset = 0usize;

    while let Some(open_rel) = text[search_from..].find("{{") {
        let open = search_from + open_rel;
        char_offset += text[search_from..open].chars().count();
        let name_start = open + 2;
        let Some(close_rel) = text[name_start..].find("}}") else {
            break;
        };
        let close = name_start + close_rel;
        if let Some(nested_rel) = text[name_start..close].find("{{") {
            let next_open = name_start + nested_rel;
            char_offset += text[open..next_open].chars().count();
            search_from = next_open;
            continue;
        }
        let end_byte = close + 2;
        let token_chars = text[open..end_byte].chars().count();
        let name = text[name_start..close].trim();
        if !name.is_empty() {
            tokens.push(VariableToken {
                name,
                start_byte: open,
                end_byte,
                start_char: char_offset,
                end_char: char_offset + token_chars,
            });
        }
        char_offset += token_chars;
        search_from = end_byte;
    }

    tokens
}

pub fn resolve_hovered_variable(name: &str, active_vars: &[Variable]) -> HoveredVariableValue {
    if let Some(var) = active_vars
        .iter()
        .rev()
        .find(|var| var.enabled && var.name == name)
    {
        let value = if var.secret {
            String::from("••••••")
        } else {
            var.value.clone()
        };
        return HoveredVariableValue::Resolved {
            value,
            secret: var.secret,
        };
    }

    if active_vars.iter().any(|var| var.name == name) {
        return HoveredVariableValue::Disabled;
    }

    if let Some((_, description)) = BUILTIN_VARS.iter().find(|(builtin, _)| *builtin == name) {
        return HoveredVariableValue::Builtin {
            description: (*description).to_string(),
        };
    }

    HoveredVariableValue::Undefined
}

pub fn maybe_var_hover_tooltip(
    ui: &Ui,
    palette: Palette,
    output: &egui::text_edit::TextEditOutput,
    text: &str,
    active_vars: &[Variable],
) {
    if !output.response.hovered() || !text.contains("{{") {
        return;
    }
    let ctx = ui.ctx();
    if ctx.input(|i| i.pointer.any_down()) {
        return;
    }
    if active_popup_id(ctx) == Some(output.response.id) {
        return;
    }
    let Some(pointer_pos) = ctx.pointer_hover_pos() else {
        return;
    };
    let Some((token, token_rect)) = hovered_variable_token(output, text, pointer_pos) else {
        return;
    };

    let resolved = resolve_hovered_variable(token.name, active_vars);
    let screen = ctx.screen_rect();
    let max_w = 360.0_f32.min((screen.width() - 16.0).max(160.0));
    let space_below = screen.bottom() - token_rect.bottom();
    let pos_y = if space_below >= 68.0 {
        token_rect.bottom() + 4.0
    } else {
        (token_rect.top() - 62.0).max(screen.top() + 8.0)
    };
    let pos_x = token_rect.left().clamp(
        screen.left() + 8.0,
        (screen.right() - max_w - 8.0).max(screen.left() + 8.0),
    );
    let is_dark = palette.bg_card.r() < 128;

    egui::Area::new(output.response.id.with("var_hover"))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .fixed_pos(egui::pos2(pos_x, pos_y))
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(palette.bg_card)
                .stroke(Stroke::new(1.0, palette.border))
                .corner_radius(CornerRadius::same(RADIUS_CONTROL))
                .shadow(Shadow {
                    offset: [0, 6],
                    blur: 16,
                    spread: 0,
                    color: Color32::from_black_alpha(if is_dark { 140 } else { 36 }),
                })
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.set_max_width(max_w);
                    let (name_color, tag_text, tag_color) = match &resolved {
                        HoveredVariableValue::Resolved { secret: true, .. } => {
                            (palette.violet, "Secret", palette.text_muted)
                        }
                        HoveredVariableValue::Resolved { secret: false, .. } => {
                            (palette.violet, "Variable", palette.text_muted)
                        }
                        HoveredVariableValue::Builtin { .. } => {
                            (palette.violet, "Built-in", palette.info)
                        }
                        HoveredVariableValue::Disabled => {
                            (palette.warning, "Disabled", palette.warning)
                        }
                        HoveredVariableValue::Undefined => {
                            (palette.warning, "Unresolved", palette.warning)
                        }
                    };

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{{{{{}}}}}", token.name))
                                .font(FontId::new(12.0, FontFamily::Monospace))
                                .strong()
                                .color(name_color),
                        );
                        ui.add_space(8.0);
                        ui.label(RichText::new(tag_text).size(10.5).color(tag_color));
                    });
                    ui.add_space(3.0);

                    match &resolved {
                        HoveredVariableValue::Resolved { secret: true, .. } => {
                            ui.label(
                                RichText::new("•••••• (secret)")
                                    .font(FontId::new(11.5, FontFamily::Monospace))
                                    .color(palette.text_muted),
                            );
                        }
                        HoveredVariableValue::Resolved {
                            value,
                            secret: false,
                        } => {
                            if value.is_empty() {
                                ui.label(
                                    RichText::new("(empty)")
                                        .size(11.5)
                                        .italics()
                                        .color(palette.text_muted),
                                );
                            } else {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(truncate_detail(value, 240))
                                            .font(FontId::new(11.5, FontFamily::Monospace))
                                            .color(palette.text_primary),
                                    )
                                    .wrap(),
                                );
                            }
                        }
                        HoveredVariableValue::Builtin { description } => {
                            ui.label(
                                RichText::new(description)
                                    .size(11.5)
                                    .color(palette.text_muted),
                            );
                        }
                        HoveredVariableValue::Disabled => {
                            ui.label(
                                RichText::new("Variable is disabled in current scope")
                                    .size(11.5)
                                    .color(palette.warning),
                            );
                        }
                        HoveredVariableValue::Undefined => {
                            ui.label(
                                RichText::new(
                                    "Variable not defined in active environment or collection",
                                )
                                .size(11.5)
                                .color(palette.warning),
                            );
                        }
                    }
                });
        });
}

fn hovered_variable_token<'a>(
    output: &egui::text_edit::TextEditOutput,
    text: &'a str,
    pointer_pos: egui::Pos2,
) -> Option<(VariableToken<'a>, Rect)> {
    let galley_offset = output.galley_pos.to_vec2();
    for token in variable_tokens(text) {
        let start_rect = output
            .galley
            .pos_from_ccursor(CCursor::new(token.start_char));
        let end_rect = output
            .galley
            .pos_from_ccursor(CCursor::new(token.end_char));
        if (start_rect.min.y - end_rect.min.y).abs() < 1.0 {
            let token_rect = Rect::from_min_max(start_rect.min, end_rect.max)
                .translate(galley_offset)
                .expand2(egui::vec2(1.0, 2.0))
                .intersect(output.text_clip_rect);
            if token_rect.is_positive() && token_rect.contains(pointer_pos) {
                return Some((token, token_rect));
            }
        } else if output.text_clip_rect.contains(pointer_pos) {
            let min_y = start_rect.min.y + galley_offset.y;
            let max_y = end_rect.max.y + galley_offset.y;
            if pointer_pos.y >= min_y && pointer_pos.y <= max_y {
                let hovered_char = output
                    .galley
                    .cursor_from_pos(pointer_pos - output.galley_pos)
                    .ccursor
                    .index;
                if hovered_char >= token.start_char && hovered_char <= token.end_char {
                    let anchor = Rect::from_center_size(
                        pointer_pos,
                        egui::vec2(16.0, start_rect.height().max(16.0)),
                    );
                    return Some((token, anchor));
                }
            }
        }
    }
    None
}

fn clamp_cursor(text: &str, cursor: usize) -> usize {
    let mut cursor = cursor.min(text.len());
    while !text.is_char_boundary(cursor) {
        cursor -= 1;
    }
    cursor
}

fn token_close(text: &str, cursor: usize) -> Option<usize> {
    let rest = &text[cursor..];
    let close = rest.find("}}")?;
    match rest.find("{{") {
        Some(open) if open < close => None,
        _ => Some(cursor + close),
    }
}

fn apply_replacement(text: &mut String, start: usize, end: usize, insert: &str) -> Option<usize> {
    if start > end
        || end > text.len()
        || !text.is_char_boundary(start)
        || !text.is_char_boundary(end)
    {
        return None;
    }
    text.replace_range(start..end, insert);
    Some(start + insert.len())
}

fn cursor_byte_index(ctx: &egui::Context, text_edit_id: egui::Id, text: &str) -> usize {
    let char_index = egui::text_edit::TextEditState::load(ctx, text_edit_id)
        .and_then(|state| state.cursor.char_range())
        .map_or_else(|| text.chars().count(), |range| range.primary.index);
    match text.char_indices().nth(char_index) {
        Some((byte_index, _)) => byte_index,
        None => text.len(),
    }
}

fn store_cursor(ctx: &egui::Context, text_edit_id: egui::Id, text: &str, byte_index: usize) {
    let byte_index = clamp_cursor(text, byte_index);
    let char_index = text[..byte_index].chars().count();
    if let Some(mut state) = egui::text_edit::TextEditState::load(ctx, text_edit_id) {
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(char_index))));
        state.store(ctx, text_edit_id);
    }
}

fn variable_candidates(query: &str, active_vars: &[Variable]) -> Vec<Suggestion> {
    let mut prefix_matches: Vec<(String, Suggestion)> = Vec::new();
    let mut substring_matches: Vec<(String, Suggestion)> = Vec::new();

    for var in active_vars
        .iter()
        .filter(|var| var.enabled && !var.name.is_empty())
    {
        let detail = if var.secret {
            String::from("••••••")
        } else {
            truncate_detail(&var.value, 28)
        };
        let suggestion = Suggestion {
            insert: format!("{{{{{}}}}}", var.name),
            label: format!("{{{{{}}}}}", var.name),
            detail,
            kind: SuggestionKind::Variable,
        };
        push_variable_candidate(
            &mut prefix_matches,
            &mut substring_matches,
            query,
            &var.name,
            suggestion,
        );
    }

    for &(name, detail) in BUILTIN_VARS {
        let suggestion = Suggestion {
            insert: format!("{{{{{name}}}}}"),
            label: format!("{{{{{name}}}}}"),
            detail: detail.to_string(),
            kind: SuggestionKind::Variable,
        };
        push_variable_candidate(
            &mut prefix_matches,
            &mut substring_matches,
            query,
            name,
            suggestion,
        );
    }

    prefix_matches.sort_by(|left, right| {
        left.0
            .starts_with('$')
            .cmp(&right.0.starts_with('$'))
            .then_with(|| left.0.cmp(&right.0))
    });
    substring_matches.sort_by(|left, right| {
        left.0
            .starts_with('$')
            .cmp(&right.0.starts_with('$'))
            .then_with(|| left.0.cmp(&right.0))
    });
    prefix_matches
        .into_iter()
        .chain(substring_matches)
        .map(|(_, suggestion)| suggestion)
        .collect()
}

fn push_variable_candidate(
    prefix_matches: &mut Vec<(String, Suggestion)>,
    substring_matches: &mut Vec<(String, Suggestion)>,
    query: &str,
    name: &str,
    suggestion: Suggestion,
) {
    let lower = name.to_ascii_lowercase();
    if query.is_empty() || lower.starts_with(query) {
        prefix_matches.push((lower, suggestion));
    } else if lower.contains(query) {
        substring_matches.push((lower, suggestion));
    }
}

pub fn header_value_suggestions(
    header_name: &str,
    query: &str,
    active_vars: &[Variable],
) -> Vec<Suggestion> {
    if let Some(edit) = variable_suggestions(query, query.len(), active_vars) {
        return edit.suggestions;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingPopupKey {
    Accept,
    Dismiss,
    Up,
    Down,
}

#[derive(Debug, Clone, Default)]
struct AutocompleteFrameState {
    active_id: Option<egui::Id>,
    drawn_id: Option<egui::Id>,
    pending_key: Option<(egui::Id, PendingPopupKey)>,
    consumed_enter_id: Option<egui::Id>,
}

const FRAME_STATE_KEY: &str = "cottonapi_autocomplete_frame_state";

fn frame_state(ctx: &egui::Context) -> AutocompleteFrameState {
    ctx.data(|d| d.get_temp(egui::Id::new(FRAME_STATE_KEY)))
        .unwrap_or_default()
}

fn update_frame_state<R>(
    ctx: &egui::Context,
    f: impl FnOnce(&mut AutocompleteFrameState) -> R,
) -> R {
    let key = egui::Id::new(FRAME_STATE_KEY);
    ctx.data_mut(|d| {
        let mut state: AutocompleteFrameState = d.get_temp(key).unwrap_or_default();
        let result = f(&mut state);
        d.insert_temp(key, state);
        result
    })
}

fn active_popup_id(ctx: &egui::Context) -> Option<egui::Id> {
    frame_state(ctx).active_id
}

pub fn is_popup_active_for(ctx: &egui::Context, text_edit_id: egui::Id) -> bool {
    let state = frame_state(ctx);
    state.active_id == Some(text_edit_id) || state.drawn_id == Some(text_edit_id)
}

pub fn consumed_enter_for(ctx: &egui::Context, text_edit_id: egui::Id) -> bool {
    frame_state(ctx).consumed_enter_id == Some(text_edit_id)
}

pub fn begin_frame(ctx: &egui::Context) {
    let (prev_drawn, active_id) = update_frame_state(ctx, |state| {
        let drawn = state.drawn_id.take();
        state.pending_key = None;
        state.consumed_enter_id = None;
        (drawn, state.active_id)
    });

    let (Some(drawn_id), Some(active_id)) = (prev_drawn, active_id) else {
        return;
    };
    if drawn_id != active_id || ctx.memory(|m| m.focused() != Some(active_id)) {
        return;
    }

    let mut consumed_enter = false;
    let pending = ctx.input_mut(|i| {
        if i.modifiers.any() {
            return None;
        }
        if i.consume_key(egui::Modifiers::NONE, egui::Key::Tab) {
            Some(PendingPopupKey::Accept)
        } else if i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) {
            consumed_enter = true;
            Some(PendingPopupKey::Accept)
        } else if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
            Some(PendingPopupKey::Dismiss)
        } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
            Some(PendingPopupKey::Down)
        } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
            Some(PendingPopupKey::Up)
        } else {
            None
        }
    });

    if let Some(key) = pending {
        update_frame_state(ctx, |state| {
            state.pending_key = Some((active_id, key));
            if consumed_enter {
                state.consumed_enter_id = Some(active_id);
            }
        });
    }
}

pub fn maybe_var_autocomplete(
    ui: &mut Ui,
    palette: Palette,
    text_edit_id: egui::Id,
    anchor_rect: Rect,
    has_focus: bool,
    text: &mut String,
    active_vars: &[Variable],
) -> bool {
    let prev_key = text_edit_id.with("ac_prev_text");
    let prev_text: Option<String> = ui.ctx().data(|d| d.get_temp(prev_key));
    let mut cursor = cursor_byte_index(ui.ctx(), text_edit_id, text);
    let is_manual =
        ui.input(|input| input.modifiers.command && input.key_pressed(egui::Key::Space));
    let mut auto_edited = false;
    if !is_manual && has_focus {
        if let Some(prev) = prev_text.as_deref() {
            if let Some(new_cursor) = handle_brace_edit(prev, text, cursor) {
                store_cursor(ui.ctx(), text_edit_id, text, new_cursor);
                cursor = new_cursor;
                auto_edited = true;
            }
        }
    }
    let edit = if is_manual {
        variable_suggestions_manual(text, cursor, active_vars)
    } else {
        variable_suggestions(text, cursor, active_vars)
    };
    let Some(edit) = edit else {
        update_frame_state(ui.ctx(), |state| {
            if state.active_id == Some(text_edit_id) {
                state.active_id = None;
            }
        });
        ui.ctx().data_mut(|d| d.insert_temp(prev_key, text.clone()));
        return auto_edited;
    };
    let accepted = show_autocomplete_popup(
        ui,
        palette,
        text_edit_id,
        anchor_rect,
        has_focus,
        &edit.suggestions,
        text,
        Some((edit.start, edit.end)),
    );
    ui.ctx().data_mut(|d| d.insert_temp(prev_key, text.clone()));
    accepted || auto_edited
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
    text_edit_id: egui::Id,
    anchor_rect: Rect,
    has_focus: bool,
    header_name: &str,
    text: &mut String,
    active_vars: &[Variable],
) -> bool {
    let prev_key = text_edit_id.with("ac_prev_text");
    let prev_text: Option<String> = ui.ctx().data(|d| d.get_temp(prev_key));
    let mut cursor = cursor_byte_index(ui.ctx(), text_edit_id, text);
    let is_manual =
        ui.input(|input| input.modifiers.command && input.key_pressed(egui::Key::Space));
    let mut auto_edited = false;
    if !is_manual && has_focus {
        if let Some(prev) = prev_text.as_deref() {
            if let Some(new_cursor) = handle_brace_edit(prev, text, cursor) {
                store_cursor(ui.ctx(), text_edit_id, text, new_cursor);
                cursor = new_cursor;
                auto_edited = true;
            }
        }
    }
    let edit = if is_manual {
        variable_suggestions_manual(text, cursor, active_vars)
    } else {
        variable_suggestions(text, cursor, active_vars)
    };
    if let Some(edit) = edit {
        let accepted = show_autocomplete_popup(
            ui,
            palette,
            text_edit_id,
            anchor_rect,
            has_focus,
            &edit.suggestions,
            text,
            Some((edit.start, edit.end)),
        );
        ui.ctx().data_mut(|d| d.insert_temp(prev_key, text.clone()));
        return accepted || auto_edited;
    }
    let suggestions = header_value_suggestions(header_name, text, active_vars);
    let accepted = show_autocomplete_popup(
        ui,
        palette,
        text_edit_id,
        anchor_rect,
        has_focus,
        &suggestions,
        text,
        None,
    );
    ui.ctx().data_mut(|d| d.insert_temp(prev_key, text.clone()));
    accepted || auto_edited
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
    text_edit_id: egui::Id,
    anchor_rect: Rect,
    has_focus: bool,
    suggestions: &[Suggestion],
    text: &mut String,
    replace: Option<(usize, usize)>,
) -> bool {
    let ctx = ui.ctx().clone();
    let current_active = active_popup_id(&ctx);

    if has_focus && !suggestions.is_empty() {
        update_frame_state(&ctx, |state| state.active_id = Some(text_edit_id));
    } else if current_active != Some(text_edit_id) {
        return false;
    }

    if suggestions.is_empty() {
        if current_active == Some(text_edit_id) {
            update_frame_state(&ctx, |state| state.active_id = None);
        }
        return false;
    }

    let state_id = text_edit_id.with("popup_state");
    let mut popup_state: PopupState = ctx.data(|d| d.get_temp(state_id)).unwrap_or_default();
    if popup_state.selected >= suggestions.len() {
        popup_state.selected = 0;
    }

    let mut accept_idx: Option<usize> = None;
    let mut dismiss = false;

    let pending: Option<PendingPopupKey> = update_frame_state(&ctx, |state| {
        if let Some((id, key)) = state.pending_key {
            if id == text_edit_id {
                state.pending_key = None;
                return Some(key);
            }
        }
        None
    });

    match pending {
        Some(PendingPopupKey::Down) => {
            popup_state.selected = (popup_state.selected + 1) % suggestions.len();
        }
        Some(PendingPopupKey::Up) => {
            popup_state.selected = if popup_state.selected == 0 {
                suggestions.len() - 1
            } else {
                popup_state.selected - 1
            };
        }
        Some(PendingPopupKey::Accept) => {
            accept_idx = Some(popup_state.selected);
        }
        Some(PendingPopupKey::Dismiss) => {
            dismiss = true;
        }
        None => {
            if has_focus {
                ctx.input(|i| {
                    if i.modifiers.any() {
                        return;
                    }
                    if i.key_pressed(egui::Key::ArrowDown) {
                        popup_state.selected = (popup_state.selected + 1) % suggestions.len();
                    } else if i.key_pressed(egui::Key::ArrowUp) {
                        popup_state.selected = if popup_state.selected == 0 {
                            suggestions.len() - 1
                        } else {
                            popup_state.selected - 1
                        };
                    }
                });
            }

            let is_input_target = has_focus || ctx.memory(|memory| memory.focused().is_none());
            let mut consumed_enter = false;
            let (accept_pressed, escape_pressed) = if is_input_target {
                ctx.input_mut(|i| {
                    if i.modifiers.any() {
                        (false, false)
                    } else if i.consume_key(egui::Modifiers::NONE, egui::Key::Tab) {
                        (true, false)
                    } else if i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) {
                        consumed_enter = true;
                        (true, false)
                    } else if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                        (false, true)
                    } else {
                        (false, false)
                    }
                })
            } else {
                (false, false)
            };
            if consumed_enter {
                update_frame_state(&ctx, |state| {
                    state.consumed_enter_id = Some(text_edit_id);
                });
            }
            if accept_pressed {
                accept_idx = Some(popup_state.selected);
            } else if escape_pressed {
                dismiss = true;
            }
        }
    }

    if dismiss {
        update_frame_state(&ctx, |state| state.active_id = None);
        ctx.memory_mut(|m| m.request_focus(text_edit_id));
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
    let pointer_primary_pressed = ctx.input(|i| i.pointer.primary_pressed());
    let area_resp = egui::Area::new(text_edit_id.with("ac_area"))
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
                        .id_salt(text_edit_id.with("ac_scroll"))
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
                                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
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
                                    paint_suggestion_row(ui, palette, rect, item, is_sel);
                                }

                                if resp.hovered() {
                                    popup_state.selected = idx;
                                }
                                if resp.clicked() || (resp.hovered() && pointer_primary_pressed) {
                                    accept_idx = Some(idx);
                                }
                            }
                        });
                });
        });

    if !has_focus && ctx.input(|i| i.pointer.any_pressed()) {
        let pointer_in = ctx
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|p| area_resp.response.rect.contains(p) || anchor_rect.contains(p));
        if !pointer_in {
            update_frame_state(&ctx, |state| state.active_id = None);
        }
    }

    ctx.data_mut(|d| d.insert_temp(state_id, popup_state));

    if let Some(idx) = accept_idx {
        if let Some(choice) = suggestions.get(idx) {
            let cursor_byte = match replace {
                Some((start, end)) => apply_variable_suggestion(
                    text,
                    &VariableEdit {
                        start,
                        end,
                        suggestions: Vec::new(),
                    },
                    &choice.insert,
                ),
                None => {
                    *text = choice.insert.clone();
                    text.len()
                }
            };
            store_cursor(&ctx, text_edit_id, text, cursor_byte);
            update_frame_state(&ctx, |state| state.active_id = None);
            ctx.memory_mut(|m| m.request_focus(text_edit_id));
            return true;
        }
    }

    if has_focus {
        ctx.memory_mut(|m| {
            m.set_focus_lock_filter(
                text_edit_id,
                egui::EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                },
            );
        });
    }
    update_frame_state(&ctx, |state| state.drawn_id = Some(text_edit_id));
    let _ = StrokeKind::Inside;
    false
}

fn paint_suggestion_row(
    ui: &Ui,
    palette: Palette,
    rect: Rect,
    item: &Suggestion,
    is_sel: bool,
) {
    let inner = rect.shrink2(egui::vec2(8.0, 2.0));
    let kind_color = match item.kind {
        SuggestionKind::Variable => palette.accent,
        SuggestionKind::HeaderName => palette.info,
        SuggestionKind::HeaderValue => palette.success,
        SuggestionKind::Assertion => palette.violet,
    };
    let label_color = if is_sel { palette.accent } else { kind_color };
    let label_galley = ui.fonts(|fonts| {
        fonts.layout_no_wrap(
            item.label.clone(),
            FontId::new(12.0, FontFamily::Monospace),
            label_color,
        )
    });
    let label_y = inner.center().y - label_galley.size().y * 0.5;
    let label_right = inner.left() + label_galley.size().x;
    let painter = ui.painter().with_clip_rect(inner);
    painter.galley(egui::pos2(inner.left(), label_y), label_galley, label_color);

    if !item.detail.is_empty() {
        let avail_detail_w = inner.right() - label_right - 10.0;
        if avail_detail_w > 18.0 {
            let mut detail_job = egui::text::LayoutJob::single_section(
                item.detail.clone(),
                egui::TextFormat {
                    font_id: FontId::new(11.0, FontFamily::Proportional),
                    color: palette.text_muted,
                    ..Default::default()
                },
            );
            detail_job.wrap = egui::text::TextWrapping::truncate_at_width(avail_detail_w);
            let detail_galley = ui.fonts(|fonts| fonts.layout_job(detail_job));
            let detail_x = (inner.right() - detail_galley.size().x).max(label_right + 10.0);
            let detail_y = inner.center().y - detail_galley.size().y * 0.5;
            painter.galley(
                egui::pos2(detail_x, detail_y),
                detail_galley,
                palette.text_muted,
            );
        }
    }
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
    fn suggests_at_cursor_inside_open_braces() {
        let vars = vec![Variable::new("micro_interface", "http://localhost:9090")];
        let text = "https://x/{{mic";
        let edit = variable_suggestions(text, text.len(), &vars).expect("open token");

        assert_eq!(edit.start, 10);
        assert_eq!(edit.end, text.len());
        assert!(edit
            .suggestions
            .iter()
            .any(|suggestion| suggestion.insert == "{{micro_interface}}"));
    }

    #[test]
    fn replaces_only_token_and_keeps_suffix() {
        let vars = vec![Variable::new("micro_interface", "http://localhost:9090")];
        let text = String::from("https://x/{{mic}}/path");
        let cursor = "https://x/{{mic".len();
        let edit = variable_suggestions(&text, cursor, &vars).expect("open token");

        let mut applied = text.clone();
        let new_cursor = apply_variable_suggestion(&mut applied, &edit, "{{micro_interface}}");

        assert_eq!(applied, "https://x/{{micro_interface}}/path");
        assert_eq!(new_cursor, "https://x/{{micro_interface}}".len());
        assert_eq!(&applied[new_cursor..], "/path");
    }

    #[test]
    fn closed_token_before_cursor_is_ignored() {
        let vars = vec![Variable::new("micro_interface", "value")];
        let text = "{{mic}} rest";

        assert!(variable_suggestions(text, text.len(), &vars).is_none());
    }

    #[test]
    fn uses_nearest_open_braces() {
        let vars = vec![Variable::new("micro_interface", "value")];
        let text = "{{alpha {{mi";
        let edit = variable_suggestions(text, text.len(), &vars).expect("open token");

        assert_eq!(edit.start, 8);
        assert_eq!(&text[edit.start..], "{{mi");
    }

    #[test]
    fn manual_replaces_existing_variable() {
        let vars = vec![Variable::new("micro_interface", "value")];
        let text = "{{micro_interface}}";
        let edit = variable_suggestions_manual(text, 5, &vars).expect("manual token");

        assert_eq!(edit.start, 0);
        assert_eq!(edit.end, text.len());

        let mut applied = String::from(text);
        let new_cursor = apply_variable_suggestion(&mut applied, &edit, "{{micro}}");

        assert_eq!(applied, "{{micro}}");
        assert_eq!(new_cursor, "{{micro}}".len());
        assert!(variable_suggestions_manual(text, text.len(), &vars).is_none());
    }

    #[test]
    fn filters_disabled_and_masks_secret() {
        let mut secret = Variable::new("api_secret", "super-secret-value");
        secret.secret = true;
        let mut disabled = Variable::new("disabled_var", "hidden");
        disabled.enabled = false;
        let vars = vec![
            secret,
            disabled,
            Variable::new("micro_interface", "http://localhost:9090"),
        ];

        let edit = variable_suggestions("{{", 2, &vars).expect("open token");

        assert!(!edit
            .suggestions
            .iter()
            .any(|suggestion| suggestion.label == "{{disabled_var}}"));
        let secret_suggestion = edit
            .suggestions
            .iter()
            .find(|suggestion| suggestion.label == "{{api_secret}}")
            .expect("secret suggestion");
        assert_eq!(secret_suggestion.detail, "••••••");
    }

    #[test]
    fn prefix_match_sorts_before_substring() {
        let vars = vec![
            Variable::new("xmicro", "substring"),
            Variable::new("micro_interface", "prefix"),
        ];
        let text = "{{micro";
        let edit = variable_suggestions(text, text.len(), &vars).expect("open token");

        assert_eq!(edit.suggestions[0].label, "{{micro_interface}}");
        assert_eq!(edit.suggestions[0].detail, "prefix");
        assert!(edit
            .suggestions
            .iter()
            .any(|suggestion| suggestion.label == "{{xmicro}}"));
    }

    #[test]
    fn handles_multibyte_text() {
        let vars = vec![Variable::new("micro_interface", "value")];
        let text = "é{{mic}}";
        let cursor = "é{{mic".len();
        let edit = variable_suggestions(text, cursor, &vars).expect("open token");

        assert_eq!(edit.start, 2);

        let mut applied = String::from(text);
        let new_cursor = apply_variable_suggestion(&mut applied, &edit, "{{micro_interface}}");

        assert_eq!(applied, "é{{micro_interface}}");
        assert!(applied.starts_with('é'));
        assert_eq!(new_cursor, "é{{micro_interface}}".len());
    }

    #[test]
    fn undefined_variables_reports_missing_names() {
        let vars = vec![Variable::new("known", "value")];
        let missing = undefined_variables("{{known}} {{missing}} {{$timestamp}}", &vars);

        assert_eq!(missing, vec![String::from("missing")]);
    }

    #[test]
    fn apply_is_identical_for_all_accept_paths() {
        let vars = vec![Variable::new("micro_interface", "value")];
        let text = String::from("https://x/{{mic}}/path");
        let cursor = "https://x/{{mic".len();
        let edit = variable_suggestions(&text, cursor, &vars).expect("open token");

        let mut tab_text = text.clone();
        let tab_cursor = apply_variable_suggestion(&mut tab_text, &edit, "{{micro_interface}}");
        let mut enter_text = text.clone();
        let enter_cursor = apply_variable_suggestion(&mut enter_text, &edit, "{{micro_interface}}");
        let mut click_text = text.clone();
        let click_cursor = apply_variable_suggestion(&mut click_text, &edit, "{{micro_interface}}");

        assert_eq!(tab_text, enter_text);
        assert_eq!(enter_text, click_text);
        assert_eq!(tab_cursor, enter_cursor);
        assert_eq!(enter_cursor, click_cursor);
    }

    #[test]
    fn auto_close_inserts_closing_braces() {
        let mut text = String::from("{{");
        let new_cursor = auto_close_braces(&mut text, 2).expect("auto close");

        assert_eq!(text, "{{}}");
        assert_eq!(new_cursor, 2);
    }

    #[test]
    fn auto_close_ignores_existing_closing() {
        let mut text = String::from("{{}}");

        assert_eq!(auto_close_braces(&mut text, 2), None);
        assert_eq!(text, "{{}}");
    }

    #[test]
    fn auto_close_ignores_non_brace_text() {
        let mut text = String::from("abc");

        assert_eq!(auto_close_braces(&mut text, 3), None);
        assert_eq!(text, "abc");
    }

    #[test]
    fn assertion_suggestions_filter_cleanly() {
        let res = assertion_expression_suggestions("res.st");
        assert!(res.iter().any(|s| s.insert == "res.status"));
    }

    #[test]
    fn handle_brace_edit_auto_closes_only_on_typed_open_brace() {
        let mut text = String::from("https://api/{{");
        let new_cursor = handle_brace_edit("https://api/{", &mut text, "https://api/{{".len())
            .expect("auto close typed open brace");

        assert_eq!(text, "https://api/{{}}");
        assert_eq!(new_cursor, "https://api/{{".len());
    }

    #[test]
    fn handle_brace_edit_does_not_reinsert_when_closing_deleted_or_unchanged() {
        let mut deleted_closing = String::from("https://api/{{");
        let deleted_cursor = deleted_closing.len();
        assert_eq!(
            handle_brace_edit("https://api/{{}", &mut deleted_closing, deleted_cursor),
            None
        );
        assert_eq!(deleted_closing, "https://api/{{");

        let mut unchanged = String::from("https://api/{{");
        let unchanged_cursor = unchanged.len();
        assert_eq!(
            handle_brace_edit("https://api/{{", &mut unchanged, unchanged_cursor),
            None
        );
        assert_eq!(unchanged, "https://api/{{");
    }

    #[test]
    fn handle_brace_edit_backspace_removes_empty_braces() {
        let mut text = String::from("é{}}");
        let cursor = "é{".len();
        let new_cursor =
            handle_brace_edit("é{{}}", &mut text, cursor).expect("remove empty braces");

        assert_eq!(text, "é");
        assert_eq!(new_cursor, "é".len());
    }

    #[test]
    fn variable_tokens_finds_multiple_and_multibyte_spans() {
        let text = "é{{arctic}}/api/{{version}}";
        let tokens = variable_tokens(text);

        assert_eq!(tokens.len(), 2);
        assert_eq!(tokens[0].name, "arctic");
        assert_eq!(&text[tokens[0].start_byte..tokens[0].end_byte], "{{arctic}}");
        assert_eq!(tokens[0].start_char, 1);
        assert_eq!(tokens[0].end_char, 11);

        assert_eq!(tokens[1].name, "version");
        assert_eq!(
            &text[tokens[1].start_byte..tokens[1].end_byte],
            "{{version}}"
        );
        assert_eq!(tokens[1].start_char, 16);
        assert_eq!(tokens[1].end_char, 27);
    }

    #[test]
    fn resolve_hovered_variable_handles_resolved_secret_disabled_builtin_and_undefined() {
        let mut secret = Variable::new("api_key", "super-secret");
        secret.secret = true;
        let mut disabled = Variable::new("off_var", "value");
        disabled.enabled = false;
        let vars = vec![
            Variable::new("arctic", "http://localhost:9090"),
            secret,
            disabled,
        ];

        assert_eq!(
            resolve_hovered_variable("arctic", &vars),
            HoveredVariableValue::Resolved {
                value: String::from("http://localhost:9090"),
                secret: false,
            }
        );
        assert_eq!(
            resolve_hovered_variable("api_key", &vars),
            HoveredVariableValue::Resolved {
                value: String::from("••••••"),
                secret: true,
            }
        );
        assert_eq!(
            resolve_hovered_variable("off_var", &vars),
            HoveredVariableValue::Disabled
        );
        assert_eq!(
            resolve_hovered_variable("$timestamp", &vars),
            HoveredVariableValue::Builtin {
                description: String::from("Unix seconds"),
            }
        );
        assert_eq!(
            resolve_hovered_variable("missing", &vars),
            HoveredVariableValue::Undefined
        );
    }

    #[test]
    fn autocomplete_popup_accepts_on_tab_and_keeps_focus() {
        let ctx = egui::Context::default();
        let palette = crate::theme::palette_for(crate::state::AppTheme::Light);
        let vars = vec![Variable::new("arctic", "http://localhost:9090")];
        let mut text = String::from("{{ar");
        let mut edit_id = egui::Id::NULL;

        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            begin_frame(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                let output = egui::TextEdit::singleline(&mut text)
                    .id_salt("test_url_tab")
                    .show(ui);
                edit_id = output.response.id;
                ctx.memory_mut(|m| m.request_focus(edit_id));
            });
        });

        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            begin_frame(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                let output = egui::TextEdit::singleline(&mut text)
                    .id_salt("test_url_tab")
                    .show(ui);
                maybe_var_autocomplete(
                    ui,
                    palette,
                    output.response.id,
                    output.response.rect,
                    output.response.has_focus(),
                    &mut text,
                    &vars,
                );
            });
        });

        let mut tab_input = egui::RawInput::default();
        tab_input.events.push(egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: Some(egui::Key::Tab),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });

        let mut accepted = false;
        let _ = ctx.run(tab_input, |ctx| {
            begin_frame(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                let output = egui::TextEdit::singleline(&mut text)
                    .id_salt("test_url_tab")
                    .show(ui);
                accepted = maybe_var_autocomplete(
                    ui,
                    palette,
                    output.response.id,
                    output.response.rect,
                    output.response.has_focus(),
                    &mut text,
                    &vars,
                );
            });
        });

        assert!(accepted);
        assert_eq!(text, "{{arctic}}");
        assert!(!consumed_enter_for(&ctx, edit_id));
        assert_eq!(ctx.memory(|m| m.focused()), Some(edit_id));
    }

    #[test]
    fn autocomplete_popup_accepts_on_enter_without_surrendering_send() {
        let ctx = egui::Context::default();
        let palette = crate::theme::palette_for(crate::state::AppTheme::Light);
        let vars = vec![Variable::new("arctic", "http://localhost:9090")];
        let mut text = String::from("{{");
        let mut edit_id = egui::Id::NULL;

        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            begin_frame(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                let output = egui::TextEdit::singleline(&mut text)
                    .id_salt("test_url_enter")
                    .show(ui);
                edit_id = output.response.id;
                ctx.memory_mut(|m| m.request_focus(edit_id));
            });
        });

        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            begin_frame(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                let output = egui::TextEdit::singleline(&mut text)
                    .id_salt("test_url_enter")
                    .show(ui);
                maybe_var_autocomplete(
                    ui,
                    palette,
                    output.response.id,
                    output.response.rect,
                    output.response.has_focus(),
                    &mut text,
                    &vars,
                );
            });
        });

        let mut enter_input = egui::RawInput::default();
        enter_input.events.push(egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: Some(egui::Key::Enter),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });

        let mut accepted = false;
        let mut lost_focus = false;
        let _ = ctx.run(enter_input, |ctx| {
            begin_frame(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                let output = egui::TextEdit::singleline(&mut text)
                    .id_salt("test_url_enter")
                    .show(ui);
                lost_focus = output.response.lost_focus();
                accepted = maybe_var_autocomplete(
                    ui,
                    palette,
                    output.response.id,
                    output.response.rect,
                    output.response.has_focus(),
                    &mut text,
                    &vars,
                );
            });
        });

        assert!(accepted);
        assert!(!lost_focus);
        assert!(consumed_enter_for(&ctx, edit_id));
        assert_eq!(text, "{{arctic}}");
    }

    #[test]
    fn autocomplete_popup_accepts_on_click() {
        let ctx = egui::Context::default();
        let palette = crate::theme::palette_for(crate::state::AppTheme::Light);
        let vars = vec![Variable::new("arctic", "http://localhost:9090")];
        let mut text = String::from("{{ar");
        let mut edit_id = egui::Id::NULL;
        let mut anchor_rect = Rect::NOTHING;

        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            begin_frame(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                let output = egui::TextEdit::singleline(&mut text)
                    .id_salt("test_url_click")
                    .show(ui);
                edit_id = output.response.id;
                anchor_rect = output.response.rect;
                ctx.memory_mut(|m| m.request_focus(edit_id));
            });
        });

        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            begin_frame(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                let output = egui::TextEdit::singleline(&mut text)
                    .id_salt("test_url_click")
                    .show(ui);
                anchor_rect = output.response.rect;
                maybe_var_autocomplete(
                    ui,
                    palette,
                    output.response.id,
                    anchor_rect,
                    output.response.has_focus(),
                    &mut text,
                    &vars,
                );
            });
        });

        let click_pos = egui::pos2(anchor_rect.left() + 24.0, anchor_rect.bottom() + 16.0);
        let mut hover_input = egui::RawInput::default();
        hover_input.events.push(egui::Event::PointerMoved(click_pos));
        let _ = ctx.run(hover_input, |ctx| {
            begin_frame(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                let output = egui::TextEdit::singleline(&mut text)
                    .id_salt("test_url_click")
                    .show(ui);
                maybe_var_autocomplete(
                    ui,
                    palette,
                    output.response.id,
                    output.response.rect,
                    output.response.has_focus(),
                    &mut text,
                    &vars,
                );
            });
        });

        let mut click_input = egui::RawInput::default();
        click_input.events.push(egui::Event::PointerMoved(click_pos));
        click_input.events.push(egui::Event::PointerButton {
            pos: click_pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        let mut accepted = false;
        let _ = ctx.run(click_input, |ctx| {
            begin_frame(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                let output = egui::TextEdit::singleline(&mut text)
                    .id_salt("test_url_click")
                    .show(ui);
                accepted = maybe_var_autocomplete(
                    ui,
                    palette,
                    output.response.id,
                    output.response.rect,
                    output.response.has_focus(),
                    &mut text,
                    &vars,
                );
            });
        });

        assert!(accepted);
        assert_eq!(text, "{{arctic}}");
        assert_eq!(ctx.memory(|m| m.focused()), Some(edit_id));
    }
}

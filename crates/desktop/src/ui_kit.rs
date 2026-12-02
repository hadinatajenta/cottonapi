use std::hash::Hash;

use cottonapi_core::{KeyValue, Variable};
use eframe::egui::{
    self, epaint::Shadow, text::LayoutJob, Align2, Color32, CornerRadius, FontFamily, FontId,
    Margin, Rect, Response, RichText, Sense, Stroke, StrokeKind, TextFormat, Ui,
};

use crate::autocomplete::{
    maybe_header_name_autocomplete, maybe_header_value_autocomplete, maybe_var_autocomplete,
    maybe_var_hover_tooltip,
};
use crate::state::ToastTone;
use crate::theme::{highlight_template_vars, method_color, Palette, RADIUS_CARD, RADIUS_CONTROL};

pub use egui_phosphor::regular as icon;

const CARD_SHADOW: Shadow = Shadow {
    offset: [0, 1],
    blur: 4,
    spread: 0,
    color: Color32::from_black_alpha(18),
};

const TAB_HEIGHT: f32 = 32.0;
const TAB_PADDING_X: f32 = 12.0;
const TAB_CLOSE_SIZE: f32 = 16.0;
const DOT_GRID_SPACING: f32 = 18.0;
const MODAL_RADIUS: u8 = 12;
const ACCENT_BAR_HEIGHT: f32 = 3.0;
const ICON_BADGE_SIZE: f32 = 32.0;
const INPUT_HEIGHT: f32 = 30.0;

#[allow(dead_code)]
pub fn card_frame(palette: Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(palette.bg_card)
        .shadow(CARD_SHADOW)
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(10))
}

#[allow(dead_code)]
pub fn inset_frame(palette: Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(palette.bg_surface)
        .stroke(Stroke::new(1.0, palette.divider))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::same(8))
}

pub fn icon_text(
    glyph: &str,
    glyph_color: Color32,
    label: &str,
    label_color: Color32,
    size: f32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font_id = FontId::new(size, FontFamily::Proportional);
    if !glyph.is_empty() {
        job.append(
            glyph,
            0.0,
            TextFormat {
                font_id: font_id.clone(),
                color: glyph_color,
                valign: egui::Align::Center,
                ..Default::default()
            },
        );
    }
    if !label.is_empty() {
        job.append(
            label,
            if glyph.is_empty() { 0.0 } else { 6.0 },
            TextFormat {
                font_id,
                color: label_color,
                valign: egui::Align::Center,
                ..Default::default()
            },
        );
    }
    job
}

fn with_ghost_visuals<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let widgets = &mut ui.visuals_mut().widgets;
    let prev_inactive_bg = widgets.inactive.weak_bg_fill;
    let prev_inactive_stroke = widgets.inactive.bg_stroke;
    let prev_hovered_stroke = widgets.hovered.bg_stroke;
    widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    widgets.inactive.bg_stroke = Stroke::NONE;
    widgets.hovered.bg_stroke = Stroke::NONE;

    let result = add_contents(ui);

    let widgets = &mut ui.visuals_mut().widgets;
    widgets.inactive.weak_bg_fill = prev_inactive_bg;
    widgets.inactive.bg_stroke = prev_inactive_stroke;
    widgets.hovered.bg_stroke = prev_hovered_stroke;
    result
}

pub fn ghost_button(
    ui: &mut Ui,
    palette: Palette,
    glyph: &str,
    label: &str,
    is_enabled: bool,
) -> Response {
    let text = icon_text(glyph, palette.text_muted, label, palette.text_primary, 13.0);
    with_ghost_visuals(ui, |ui| {
        ui.add_enabled(
            is_enabled,
            egui::Button::new(text).wrap_mode(egui::TextWrapMode::Extend),
        )
    })
}

pub fn icon_button(ui: &mut Ui, palette: Palette, glyph: &str, tooltip: &str) -> Response {
    icon_button_enabled(ui, palette, glyph, tooltip, true)
}

pub fn icon_button_enabled(
    ui: &mut Ui,
    palette: Palette,
    glyph: &str,
    tooltip: &str,
    is_enabled: bool,
) -> Response {
    let text = RichText::new(glyph).size(14.5).color(palette.text_muted);
    with_ghost_visuals(ui, |ui| {
        ui.add_enabled(
            is_enabled,
            egui::Button::new(text).wrap_mode(egui::TextWrapMode::Extend),
        )
    })
    .on_hover_text(tooltip)
}

pub fn primary_button(
    ui: &mut Ui,
    palette: Palette,
    glyph: &str,
    label: &str,
    is_enabled: bool,
) -> Response {
    let text = icon_text(glyph, palette.on_accent, label, palette.on_accent, 13.0);
    let button = egui::Button::new(text)
        .fill(palette.accent)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .min_size(egui::vec2(0.0, 28.0))
        .wrap_mode(egui::TextWrapMode::Extend);
    ui.add_enabled(is_enabled, button)
}

pub fn secondary_button(
    ui: &mut Ui,
    palette: Palette,
    glyph: &str,
    label: &str,
    is_enabled: bool,
) -> Response {
    let text = icon_text(glyph, palette.text_muted, label, palette.text_primary, 13.0);
    let button = egui::Button::new(text)
        .fill(palette.bg_card)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .min_size(egui::vec2(0.0, 28.0))
        .wrap_mode(egui::TextWrapMode::Extend);
    ui.add_enabled(is_enabled, button)
}

pub fn danger_button(
    ui: &mut Ui,
    palette: Palette,
    glyph: &str,
    label: &str,
    is_enabled: bool,
) -> Response {
    let text = icon_text(glyph, palette.on_accent, label, palette.on_accent, 13.0);
    let button = egui::Button::new(text)
        .fill(palette.danger)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .min_size(egui::vec2(0.0, 28.0))
        .wrap_mode(egui::TextWrapMode::Extend);
    ui.add_enabled(is_enabled, button)
}

pub fn toolbar_divider(ui: &mut Ui, palette: Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(9.0, 20.0), Sense::hover());
    ui.painter()
        .vline(rect.center().x, rect.y_range(), Stroke::new(1.0, palette.divider));
}

pub fn caption(ui: &mut Ui, palette: Palette, text: impl Into<String>) -> Response {
    ui.label(RichText::new(text).size(11.5).color(palette.text_muted))
}

pub fn field_label(ui: &mut Ui, palette: Palette, text: &str) {
    ui.label(
        RichText::new(text)
            .size(11.5)
            .strong()
            .color(palette.text_muted),
    );
    ui.add_space(2.0);
}

pub fn pill(ui: &mut Ui, text: &str, color: Color32) {
    let galley = ui.fonts(|fonts| {
        fonts.layout_no_wrap(
            text.to_owned(),
            FontId::new(10.5, FontFamily::Proportional),
            color,
        )
    });
    let size = egui::vec2(galley.size().x + 14.0, galley.size().y + 4.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(255), color.gamma_multiply(0.14));
        let text_pos = egui::pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(text_pos, galley, color);
    }
}

pub fn short_method_tag(method: &str) -> &'static str {
    match method.trim().to_ascii_uppercase().as_str() {
        "GET" => "GET",
        "POST" => "POST",
        "PUT" => "PUT",
        "PATCH" => "PAT",
        "DELETE" => "DEL",
        "HEAD" => "HEAD",
        "OPTIONS" => "OPT",
        _ => "REQ",
    }
}

pub fn method_badge(ui: &mut Ui, palette: Palette, method: &str) {
    let color = method_color(palette, method);
    let tag = short_method_tag(method);
    let size = egui::vec2(38.0, 18.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(4), color.gamma_multiply(0.14));
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            tag,
            FontId::new(10.0, FontFamily::Monospace),
            color,
        );
    }
}

pub fn underline_tab(
    ui: &mut Ui,
    palette: Palette,
    glyph: &str,
    label: &str,
    is_active: bool,
) -> Response {
    let label_color = if is_active {
        palette.text_primary
    } else {
        palette.text_muted
    };
    let glyph_color = if is_active {
        palette.accent
    } else {
        palette.text_muted
    };
    let galley = ui.fonts(|fonts| {
        fonts.layout_job(icon_text(glyph, glyph_color, label, label_color, 12.5))
    });
    let size = egui::vec2(galley.size().x + 12.0, 30.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if response.hovered() && !is_active {
            painter.rect_filled(
                rect.shrink2(egui::vec2(0.0, 4.0)),
                CornerRadius::same(RADIUS_CONTROL),
                palette.bg_hover,
            );
        }
        let text_pos = egui::pos2(rect.left() + 6.0, rect.center().y - galley.size().y / 2.0);
        painter.galley(text_pos, galley, label_color);
        if is_active {
            let underline =
                Rect::from_min_max(egui::pos2(rect.left() + 4.0, rect.bottom() - 2.0), egui::pos2(rect.right() - 4.0, rect.bottom()));
            painter.rect_filled(underline, CornerRadius::same(1), palette.accent);
        }
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub struct DocumentTabResponse {
    pub is_clicked: bool,
    pub is_close_clicked: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn document_tab(
    ui: &mut Ui,
    palette: Palette,
    tag_text: &str,
    tag_color: Option<Color32>,
    label: &str,
    is_active: bool,
    is_dirty: bool,
    is_closable: bool,
) -> DocumentTabResponse {
    let label_color = if is_active {
        palette.text_primary
    } else {
        palette.text_muted
    };
    let mut job = LayoutJob::default();
    if let Some(color) = tag_color {
        job.append(
            tag_text,
            0.0,
            TextFormat {
                font_id: FontId::new(10.5, FontFamily::Monospace),
                color,
                valign: egui::Align::Center,
                ..Default::default()
            },
        );
    } else if !tag_text.is_empty() {
        job.append(
            tag_text,
            0.0,
            TextFormat {
                font_id: FontId::new(12.5, FontFamily::Proportional),
                color: if is_active {
                    palette.accent
                } else {
                    palette.text_muted
                },
                valign: egui::Align::Center,
                ..Default::default()
            },
        );
    }
    let display_label = truncate_middle(label, 24);
    job.append(
        &display_label,
        if tag_text.is_empty() { 0.0 } else { 6.0 },
        TextFormat {
            font_id: FontId::new(12.5, FontFamily::Proportional),
            color: label_color,
            valign: egui::Align::Center,
            ..Default::default()
        },
    );
    let galley = ui.fonts(|fonts| fonts.layout_job(job));
    let dirty_width = if is_dirty { 10.0 } else { 0.0 };
    let close_width = if is_closable { TAB_CLOSE_SIZE + 6.0 } else { 0.0 };
    let tab_size = egui::vec2(
        (galley.size().x + TAB_PADDING_X * 2.0 + dirty_width + close_width).min(220.0),
        TAB_HEIGHT,
    );
    let (tab_rect, tab_response) = ui.allocate_exact_size(tab_size, Sense::click());

    let close_rect = Rect::from_center_size(
        egui::pos2(
            tab_rect.right() - TAB_PADDING_X - TAB_CLOSE_SIZE / 2.0 + 4.0,
            tab_rect.center().y,
        ),
        egui::vec2(TAB_CLOSE_SIZE, TAB_CLOSE_SIZE),
    );
    let close_response =
        is_closable.then(|| ui.interact(close_rect, tab_response.id.with("close"), Sense::click()));

    if ui.is_rect_visible(tab_rect) {
        let painter = ui.painter();
        let top_radius = CornerRadius {
            nw: 8,
            ne: 8,
            sw: 0,
            se: 0,
        };
        if is_active {
            painter.rect_filled(tab_rect, top_radius, palette.bg_card);
            painter.rect_stroke(
                tab_rect,
                top_radius,
                Stroke::new(1.0, palette.border),
                StrokeKind::Inside,
            );
            painter.hline(
                tab_rect.x_range().shrink(1.0),
                tab_rect.bottom() - 0.5,
                Stroke::new(1.5, palette.bg_card),
            );
        } else if tab_response.hovered() {
            painter.rect_filled(
                tab_rect.shrink2(egui::vec2(0.0, 3.0)),
                CornerRadius::same(RADIUS_CONTROL),
                palette.bg_hover,
            );
        }
        let text_pos = egui::pos2(
            tab_rect.left() + TAB_PADDING_X,
            tab_rect.center().y - galley.size().y / 2.0,
        );
        let text_clip = Rect::from_min_max(
            tab_rect.min,
            egui::pos2(
                tab_rect.right() - close_width - dirty_width - 4.0,
                tab_rect.bottom(),
            ),
        );
        painter
            .with_clip_rect(text_clip)
            .galley(text_pos, galley, label_color);

        if is_dirty {
            let dot_x = if is_closable {
                close_rect.left() - 6.0
            } else {
                tab_rect.right() - TAB_PADDING_X
            };
            painter.circle_filled(
                egui::pos2(dot_x, tab_rect.center().y),
                3.0,
                palette.warning,
            );
        }

        if let Some(close) = &close_response {
            if close.hovered() {
                painter.rect_filled(close_rect, CornerRadius::same(4), palette.bg_hover);
            }
            painter.text(
                close_rect.center(),
                Align2::CENTER_CENTER,
                icon::X,
                FontId::proportional(11.0),
                if close.hovered() {
                    palette.text_primary
                } else {
                    palette.text_muted
                },
            );
        }
    }

    let is_close_clicked = close_response.is_some_and(|close| close.clicked());
    DocumentTabResponse {
        is_clicked: tab_response.clicked() && !is_close_clicked,
        is_close_clicked,
    }
}

fn truncate_middle(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let prefix: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{prefix}…")
}

pub fn tree_toggle_icon(ui: &mut Ui, openness: f32, response: &Response) {
    let color = if response.hovered() {
        ui.visuals().strong_text_color()
    } else {
        ui.visuals().weak_text_color()
    };
    let center = response.rect.center();
    let half = 4.0;
    let stroke = Stroke::new(1.3, color);
    let painter = ui.painter();
    painter.hline(center.x - half..=center.x + half, center.y, stroke);
    let vertical_half = half * (1.0 - openness);
    if vertical_half > 0.1 {
        painter.vline(
            center.x,
            center.y - vertical_half..=center.y + vertical_half,
            stroke,
        );
    }
}

pub fn paint_dot_grid(ui: &Ui, rect: Rect, color: Color32) {
    let painter = ui.painter_at(rect);
    let start_x = (rect.left() / DOT_GRID_SPACING).ceil() * DOT_GRID_SPACING;
    let start_y = (rect.top() / DOT_GRID_SPACING).ceil() * DOT_GRID_SPACING;
    let mut y = start_y;
    while y < rect.bottom() {
        let mut x = start_x;
        while x < rect.right() {
            painter.circle_filled(egui::pos2(x, y), 1.0, color);
            x += DOT_GRID_SPACING;
        }
        y += DOT_GRID_SPACING;
    }
}

#[allow(dead_code)]
pub fn empty_state(ui: &mut Ui, palette: Palette, glyph: &str, message: &str) {
    let rect = ui.available_rect_before_wrap();
    paint_dot_grid(ui, rect, palette.dot_grid);
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.centered_and_justified(|ui| {
            ui.label(icon_text(
                glyph,
                palette.text_muted,
                message,
                palette.text_muted,
                13.0,
            ));
        });
    });
}

pub fn toast_banner(
    ui: &mut Ui,
    palette: Palette,
    tone: ToastTone,
    message: &str,
) -> bool {
    let (tone_color, glyph) = match tone {
        ToastTone::Info => (palette.info, icon::INFO),
        ToastTone::Success => (palette.success, icon::CHECK_CIRCLE),
        ToastTone::Warning => (palette.warning, icon::WARNING),
        ToastTone::Error => (palette.danger, icon::WARNING_CIRCLE),
    };
    let mut dismissed = false;
    egui::Frame::new()
        .fill(palette.bg_card)
        .stroke(Stroke::new(1.0, tone_color.gamma_multiply(0.55)))
        .corner_radius(CornerRadius::same(8))
        .shadow(Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: Color32::from_black_alpha(36),
        })
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(icon_text(
                    glyph,
                    tone_color,
                    message,
                    palette.text_primary,
                    12.5,
                ));
                if icon_button(ui, palette, icon::X, "Dismiss").clicked() {
                    dismissed = true;
                }
            });
        });
    dismissed
}

pub fn show_sized_text_edit(
    ui: &mut Ui,
    size: egui::Vec2,
    edit: egui::TextEdit<'_>,
) -> egui::text_edit::TextEditOutput {
    ui.allocate_ui_with_layout(
        size,
        egui::Layout::centered_and_justified(ui.layout().main_dir()),
        |ui| edit.show(ui),
    )
    .inner
}

pub fn styled_text_input(
    ui: &mut Ui,
    palette: Palette,
    id_salt: impl Hash,
    value: &mut String,
    hint: &str,
    width: f32,
) -> Response {
    styled_text_input_output(ui, palette, id_salt, value, hint, width).response
}

pub fn styled_text_input_output(
    ui: &mut Ui,
    palette: Palette,
    id_salt: impl Hash,
    value: &mut String,
    hint: &str,
    width: f32,
) -> egui::text_edit::TextEditOutput {
    let edit_id = ui.make_persistent_id(id_salt);
    let is_focused = ui.memory(|m| m.has_focus(edit_id));
    let stroke = if is_focused {
        Stroke::new(1.5, palette.accent)
    } else {
        Stroke::new(1.0, palette.border)
    };
    let inner_width = (width - 18.0).max(0.0);
    egui::Frame::new()
        .fill(palette.bg_surface)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::symmetric(9, 0))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(inner_width, INPUT_HEIGHT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    egui::TextEdit::singleline(value)
                        .id(edit_id)
                        .frame(false)
                        .clip_text(true)
                        .hint_text(
                            RichText::new(hint).color(palette.text_muted.gamma_multiply(0.75)),
                        )
                        .desired_width(inner_width)
                        .show(ui)
                },
            )
            .inner
        })
        .inner
}

pub fn password_input_output(
    ui: &mut Ui,
    palette: Palette,
    id_salt: impl Hash,
    value: &mut String,
    show_password: &mut bool,
    hint: &str,
    width: f32,
) -> egui::text_edit::TextEditOutput {
    let edit_id = ui.make_persistent_id(id_salt);
    let is_focused = ui.memory(|m| m.has_focus(edit_id));
    let stroke = if is_focused {
        Stroke::new(1.5, palette.accent)
    } else {
        Stroke::new(1.0, palette.border)
    };
    let inner_width = (width - 16.0).max(0.0);
    let edit_width = (inner_width - 28.0).max(0.0);
    egui::Frame::new()
        .fill(palette.bg_surface)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin {
            left: 10,
            right: 6,
            top: 0,
            bottom: 0,
        })
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(inner_width, INPUT_HEIGHT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let edit_output = egui::TextEdit::singleline(value)
                        .id(edit_id)
                        .password(!*show_password)
                        .frame(false)
                        .clip_text(true)
                        .hint_text(
                            RichText::new(hint).color(palette.text_muted.gamma_multiply(0.75)),
                        )
                        .desired_width(edit_width)
                        .show(ui);
                    let (glyph, tooltip) = if *show_password {
                        (icon::EYE_SLASH, "Hide secret")
                    } else {
                        (icon::EYE, "Show secret")
                    };
                    if icon_button(ui, palette, glyph, tooltip).clicked() {
                        *show_password = !*show_password;
                    }
                    edit_output
                },
            )
            .inner
        })
        .inner
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KvTableMode {
    Plain,
    Headers,
}

pub struct KvTableConfig<'a> {
    pub mode: KvTableMode,
    pub key_hint: &'a str,
    pub value_hint: &'a str,
    pub desc_hint: &'a str,
}

impl<'a> KvTableConfig<'a> {
    pub fn plain(key_hint: &'a str, value_hint: &'a str) -> Self {
        Self {
            mode: KvTableMode::Plain,
            key_hint,
            value_hint,
            desc_hint: "Description",
        }
    }

    pub fn headers() -> Self {
        Self {
            mode: KvTableMode::Headers,
            key_hint: "Header name",
            value_hint: "Value",
            desc_hint: "Description",
        }
    }
}

pub fn table_container(ui: &mut Ui, palette: Palette, avail_w: f32, body: impl FnOnce(&mut Ui)) {
    let w = avail_w.max(240.0);
    let resp = egui::Frame::new()
        .fill(palette.bg_card)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(Margin::same(1))
        .show(ui, |ui| {
            ui.set_width((w - 2.0).max(238.0));
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            body(ui);
        });
    ui.painter().rect_stroke(
        resp.response.rect,
        CornerRadius::same(RADIUS_CONTROL),
        Stroke::new(1.0, palette.border),
        StrokeKind::Inside,
    );
}

pub fn draw_table_row_frame(
    ui: &mut Ui,
    palette: Palette,
    row_w: f32,
    row_h: f32,
    col_widths: &[f32],
    bg: Color32,
    draw_bottom_divider: bool,
) -> Rect {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(row_w, row_h), Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if bg != Color32::TRANSPARENT {
            painter.rect_filled(rect, CornerRadius::ZERO, bg);
        }
        let mut x = rect.left();
        for w in col_widths.iter().take(col_widths.len().saturating_sub(1)) {
            x += *w;
            painter.vline(x, rect.y_range(), Stroke::new(1.0, palette.divider));
        }
        if draw_bottom_divider {
            painter.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, palette.divider));
        }
    }
    rect
}

pub fn table_header_cell(ui: &mut Ui, palette: Palette, cell_rect: Rect, title: &str) {
    let inner = cell_rect.shrink2(egui::vec2(8.0, 0.0));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.horizontal_centered(|ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(title)
                        .size(10.5)
                        .strong()
                        .color(palette.text_muted),
                )
                .truncate()
                .selectable(false),
            );
        });
    });
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn table_cell_text(
    ui: &mut Ui,
    palette: Palette,
    cell_rect: Rect,
    id: egui::Id,
    text: &mut String,
    hint: &str,
    mono: bool,
    password: bool,
    layouter: Option<&mut dyn FnMut(&Ui, &str, f32) -> std::sync::Arc<egui::Galley>>,
) -> Response {
    table_cell_text_output(ui, palette, cell_rect, id, text, hint, mono, password, layouter)
        .response
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn table_cell_text_output(
    ui: &mut Ui,
    palette: Palette,
    cell_rect: Rect,
    id: egui::Id,
    text: &mut String,
    hint: &str,
    mono: bool,
    password: bool,
    layouter: Option<&mut dyn FnMut(&Ui, &str, f32) -> std::sync::Arc<egui::Galley>>,
) -> egui::text_edit::TextEditOutput {
    let inner = cell_rect.shrink2(egui::vec2(8.0, 4.0));
    let output = ui
        .allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.horizontal_centered(|ui| {
                let mut edit = egui::TextEdit::singleline(text)
                    .id_salt(id)
                    .frame(false)
                    .password(password)
                    .hint_text(
                        RichText::new(hint).color(palette.text_muted.gamma_multiply(0.7)),
                    )
                    .desired_width(inner.width().max(24.0));
                if let Some(l) = layouter {
                    edit = edit.layouter(l);
                } else if mono {
                    edit = edit.font(FontId::new(12.0, FontFamily::Monospace));
                } else {
                    edit = edit.font(FontId::new(12.0, FontFamily::Proportional));
                }
                show_sized_text_edit(ui, egui::vec2(inner.width().max(24.0), 22.0), edit)
            })
            .inner
        })
        .inner;

    if output.response.has_focus() {
        ui.painter().rect_stroke(
            cell_rect.shrink(0.5),
            CornerRadius::ZERO,
            Stroke::new(1.5, palette.accent),
            StrokeKind::Inside,
        );
    }
    output
}

pub fn col_rects(row_rect: Rect, widths: &[f32]) -> Vec<Rect> {
    let mut out = Vec::with_capacity(widths.len());
    let mut x = row_rect.left();
    for &w in widths {
        out.push(Rect::from_min_size(
            egui::pos2(x, row_rect.top()),
            egui::vec2(w, row_rect.height()),
        ));
        x += w;
    }
    out
}

pub fn kv_table(
    ui: &mut Ui,
    palette: Palette,
    id_salt: impl Hash,
    rows: &mut Vec<KeyValue>,
    cfg: KvTableConfig<'_>,
    active_vars: &[Variable],
) -> bool {
    let mut changed = false;
    let mut remove_idx: Option<usize> = None;
    let base_id = ui.make_persistent_id(id_salt);
    let avail = (ui.available_width() - 4.0).max(260.0);
    let inner_w = (avail - 2.0).max(258.0);
    let check_w = 34.0;
    let del_w = 34.0;
    let body_w = (inner_w - check_w - del_w).max(160.0);
    let key_w = (body_w * 0.30).max(70.0);
    let val_w = (body_w * 0.42).max(90.0);
    let desc_w = (body_w - key_w - val_w).max(50.0);
    let col_widths = [check_w, key_w, val_w, desc_w, del_w];

    let row_count = rows.len();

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

        let all_enabled = !rows.is_empty() && rows.iter().all(|r| r.enabled);
        let mut toggle_all = all_enabled;
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(hcols[0]), |ui| {
            ui.centered_and_justified(|ui| {
                if !rows.is_empty() && ui.checkbox(&mut toggle_all, "").changed() {
                    for r in rows.iter_mut() {
                        r.enabled = toggle_all;
                    }
                    changed = true;
                }
            });
        });

        table_header_cell(ui, palette, hcols[1], "KEY");
        table_header_cell(ui, palette, hcols[2], "VALUE");
        table_header_cell(ui, palette, hcols[3], "DESCRIPTION");

        let text_color = palette.text_primary;

        for (idx, row) in rows.iter_mut().enumerate() {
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
                    if ui.checkbox(&mut row.enabled, "").changed() {
                        changed = true;
                    }
                });
            });

            let key_id = base_id.with(("key", idx));
            let key_resp = table_cell_text(
                ui,
                palette,
                cols[1],
                key_id,
                &mut row.name,
                cfg.key_hint,
                true,
                false,
                None,
            );
            if key_resp.changed() {
                changed = true;
            }
            if cfg.mode == KvTableMode::Headers
                && maybe_header_name_autocomplete(
                    ui,
                    palette,
                    key_resp.id,
                    cols[1],
                    key_resp.has_focus(),
                    &mut row.name,
                )
            {
                changed = true;
            }

            let val_id = base_id.with(("val", idx));
            let mut layouter = |ui: &Ui, string: &str, _wrap_width: f32| {
                let font = FontId::new(12.0, FontFamily::Monospace);
                let job = highlight_template_vars(string, font, palette, text_color);
                ui.fonts(|f| f.layout_job(job))
            };
            let val_output = table_cell_text_output(
                ui,
                palette,
                cols[2],
                val_id,
                &mut row.value,
                cfg.value_hint,
                true,
                false,
                Some(&mut layouter),
            );
            let val_resp = &val_output.response;
            if val_resp.changed() {
                changed = true;
            }
            match cfg.mode {
                KvTableMode::Headers => {
                    if maybe_header_value_autocomplete(
                        ui,
                        palette,
                        val_resp.id,
                        cols[2],
                        val_resp.has_focus(),
                        &row.name,
                        &mut row.value,
                        active_vars,
                    ) {
                        changed = true;
                    }
                }
                KvTableMode::Plain => {
                    if maybe_var_autocomplete(
                        ui,
                        palette,
                        val_resp.id,
                        cols[2],
                        val_resp.has_focus(),
                        &mut row.value,
                        active_vars,
                    ) {
                        changed = true;
                    }
                }
            }
            maybe_var_hover_tooltip(ui, palette, &val_output, &row.value, active_vars);

            let mut desc = row.description.clone().unwrap_or_default();
            let desc_resp = table_cell_text(
                ui,
                palette,
                cols[3],
                base_id.with(("desc", idx)),
                &mut desc,
                cfg.desc_hint,
                false,
                false,
                None,
            );
            if desc_resp.changed() {
                row.description = if desc.is_empty() { None } else { Some(desc) };
                changed = true;
            }

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(cols[4]), |ui| {
                ui.centered_and_justified(|ui| {
                    if icon_button(ui, palette, icon::TRASH, "Delete row").clicked() {
                        remove_idx = Some(idx);
                    }
                });
            });
        }

        // Trailing auto-append ghost row using index `row_count` so focus is preserved seamlessly.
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
        let mut ghost_desc = String::new();

        let g_key_id = base_id.with(("key", row_count));
        let g_key_resp = table_cell_text(
            ui,
            palette,
            gcols[1],
            g_key_id,
            &mut ghost_key,
            cfg.key_hint,
            true,
            false,
            None,
        );
        if cfg.mode == KvTableMode::Headers {
            maybe_header_name_autocomplete(
                ui,
                palette,
                g_key_resp.id,
                gcols[1],
                g_key_resp.has_focus(),
                &mut ghost_key,
            );
        }

        let g_val_id = base_id.with(("val", row_count));
        let g_val_resp = table_cell_text(
            ui,
            palette,
            gcols[2],
            g_val_id,
            &mut ghost_val,
            cfg.value_hint,
            true,
            false,
            None,
        );
        if cfg.mode == KvTableMode::Plain {
            maybe_var_autocomplete(
                ui,
                palette,
                g_val_resp.id,
                gcols[2],
                g_val_resp.has_focus(),
                &mut ghost_val,
                active_vars,
            );
        } else {
            maybe_header_value_autocomplete(
                ui,
                palette,
                g_val_resp.id,
                gcols[2],
                g_val_resp.has_focus(),
                &ghost_key,
                &mut ghost_val,
                active_vars,
            );
        }

        let g_desc_resp = table_cell_text(
            ui,
            palette,
            gcols[3],
            base_id.with(("desc", row_count)),
            &mut ghost_desc,
            cfg.desc_hint,
            false,
            false,
            None,
        );

        let _ = (g_key_resp.changed(), g_val_resp.changed(), g_desc_resp.changed());
        if !ghost_key.is_empty() || !ghost_val.is_empty() || !ghost_desc.is_empty() {
            rows.push(KeyValue {
                name: ghost_key,
                value: ghost_val,
                enabled: true,
                description: if ghost_desc.is_empty() {
                    None
                } else {
                    Some(ghost_desc)
                },
            });
            changed = true;
        }
    });

    if let Some(idx) = remove_idx {
        rows.remove(idx);
        changed = true;
    }

    changed
}

pub struct ModalConfig<'a> {
    pub id: &'a str,
    pub icon_glyph: &'a str,
    pub icon_color: Color32,
    pub title: &'a str,
    pub subtitle: Option<&'a str>,
    pub accent_bar: Option<Color32>,
    pub width: f32,
    pub max_height: Option<f32>,
    pub dismiss_on_backdrop: bool,
}

pub struct ModalOutcome {
    pub closed: bool,
}

pub fn modal_shell(
    ctx: &egui::Context,
    palette: Palette,
    cfg: ModalConfig<'_>,
    body: impl FnOnce(&mut Ui),
    footer: impl FnOnce(&mut Ui),
) -> ModalOutcome {
    let screen = ctx.screen_rect();
    let is_dark = palette.bg_card.r() < 128;
    let mut closed = ctx.input(|i| i.key_pressed(egui::Key::Escape));

    egui::Area::new(egui::Id::new((cfg.id, "backdrop")))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .movable(false)
        .show(ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
            let scrim_alpha = if is_dark { 120 } else { 72 };
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(scrim_alpha));
            if cfg.dismiss_on_backdrop && response.clicked() {
                closed = true;
            }
        });

    let card_width = cfg.width.min((screen.width() - 32.0).max(0.0));
    let shadow_alpha = if is_dark { 140 } else { 52 };

    egui::Area::new(egui::Id::new((cfg.id, "dialog")))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .movable(false)
        .show(ctx, |ui| {
            let frame_response = egui::Frame::new()
                .fill(palette.bg_card)
                .stroke(Stroke::new(1.0, palette.border))
                .corner_radius(CornerRadius::same(MODAL_RADIUS))
                .shadow(Shadow {
                    offset: [0, 14],
                    blur: 36,
                    spread: 0,
                    color: Color32::from_black_alpha(shadow_alpha),
                })
                .inner_margin(Margin::ZERO)
                .show(ui, |ui| {
                    let default_spacing = ui.spacing().item_spacing;
                    ui.set_width(card_width);
                    ui.set_max_width(card_width);
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);

                    if let Some(accent) = cfg.accent_bar {
                        paint_accent_bar(ui, card_width, accent);
                    }

                    if render_modal_header(ui, palette, &cfg, card_width, default_spacing) {
                        closed = true;
                    }

                    paint_modal_divider(ui, card_width, palette.divider);
                    render_modal_body(ui, &cfg, screen, card_width, default_spacing, body);
                    paint_modal_divider(ui, card_width, palette.divider);
                    render_modal_footer(ui, palette, card_width, default_spacing, footer);
                });

            ui.painter().rect_stroke(
                frame_response.response.rect,
                CornerRadius::same(MODAL_RADIUS),
                Stroke::new(1.0, palette.border),
                StrokeKind::Inside,
            );
        });

    ModalOutcome { closed }
}

fn paint_accent_bar(ui: &mut Ui, width: f32, color: Color32) {
    let (bar_rect, _) =
        ui.allocate_exact_size(egui::vec2(width, ACCENT_BAR_HEIGHT), Sense::hover());
    let painter = ui.painter_at(bar_rect);
    let rounded_top = Rect::from_min_size(
        bar_rect.min,
        egui::vec2(bar_rect.width(), f32::from(MODAL_RADIUS) * 2.0),
    );
    painter.rect_filled(
        rounded_top,
        CornerRadius {
            nw: MODAL_RADIUS,
            ne: MODAL_RADIUS,
            sw: 0,
            se: 0,
        },
        color,
    );
}

fn paint_modal_divider(ui: &mut Ui, width: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, color));
}

fn render_modal_header(
    ui: &mut Ui,
    palette: Palette,
    cfg: &ModalConfig<'_>,
    card_width: f32,
    default_spacing: egui::Vec2,
) -> bool {
    let mut close_clicked = false;
    egui::Frame::new()
        .inner_margin(Margin::symmetric(20, 14))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = default_spacing;
            let inner_width = (card_width - 40.0).max(0.0);
            ui.set_width(inner_width);
            ui.horizontal(|ui| {
                let (badge_rect, _) = ui.allocate_exact_size(
                    egui::vec2(ICON_BADGE_SIZE, ICON_BADGE_SIZE),
                    Sense::hover(),
                );
                let painter = ui.painter();
                painter.rect_filled(
                    badge_rect,
                    CornerRadius::same(8),
                    cfg.icon_color.gamma_multiply(0.14),
                );
                painter.text(
                    badge_rect.center(),
                    Align2::CENTER_CENTER,
                    cfg.icon_glyph,
                    FontId::proportional(16.0),
                    cfg.icon_color,
                );

                ui.add_space(4.0);

                let text_width = (ui.available_width() - 36.0).max(0.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(text_width, ICON_BADGE_SIZE),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_max_width(text_width);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if cfg.subtitle.is_none() {
                            ui.add_space(6.0);
                        }
                        ui.add(
                            egui::Label::new(
                                RichText::new(cfg.title)
                                    .size(15.0)
                                    .strong()
                                    .color(palette.text_primary),
                            )
                            .truncate(),
                        );
                        if let Some(subtitle) = cfg.subtitle {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(subtitle)
                                        .size(11.5)
                                        .color(palette.text_muted),
                                )
                                .truncate(),
                            );
                        }
                    },
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(ui, palette, icon::X, "Close (Esc)").clicked() {
                        close_clicked = true;
                    }
                });
            });
        });
    close_clicked
}

fn render_modal_body(
    ui: &mut Ui,
    cfg: &ModalConfig<'_>,
    screen: Rect,
    card_width: f32,
    default_spacing: egui::Vec2,
    body: impl FnOnce(&mut Ui),
) {
    egui::Frame::new()
        .inner_margin(Margin::symmetric(20, 16))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = default_spacing;
            let inner_width = (card_width - 40.0).max(0.0);
            ui.set_width(inner_width);
            ui.set_max_width(inner_width);
            if let Some(max_h) = cfg.max_height {
                let clamped_height = max_h.min((screen.height() - 180.0).max(120.0));
                egui::ScrollArea::vertical()
                    .id_salt((cfg.id, "scroll"))
                    .max_height(clamped_height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        body(ui);
                    });
            } else {
                body(ui);
            }
        });
}

fn render_modal_footer(
    ui: &mut Ui,
    palette: Palette,
    card_width: f32,
    default_spacing: egui::Vec2,
    footer: impl FnOnce(&mut Ui),
) {
    egui::Frame::new()
        .fill(palette.bg_surface)
        .corner_radius(CornerRadius {
            nw: 0,
            ne: 0,
            sw: MODAL_RADIUS,
            se: MODAL_RADIUS,
        })
        .inner_margin(Margin::symmetric(20, 12))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = default_spacing;
            let inner_width = (card_width - 40.0).max(0.0);
            ui.set_width(inner_width);
            ui.horizontal(|ui| {
                ui.set_min_width(ui.available_width());
                footer(ui);
            });
        });
}

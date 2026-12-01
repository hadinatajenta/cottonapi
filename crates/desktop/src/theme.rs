use crate::highlight::HighlightColors;
use crate::state::AppTheme;
use eframe::egui::{
    self, epaint::Shadow, Color32, CornerRadius, FontFamily, FontId, Stroke, TextFormat, TextStyle,
    Visuals,
};

#[allow(dead_code)]
pub const RADIUS_CARD: u8 = 10;
#[allow(dead_code)]
pub const RADIUS_CONTROL: u8 = 6;
#[allow(dead_code)]
pub const GUTTER: i8 = 8;

#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct Palette {
    pub bg_backdrop: Color32,
    pub bg_card: Color32,
    pub bg_surface: Color32,
    pub bg_hover: Color32,
    pub border: Color32,
    pub divider: Color32,
    pub dot_grid: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub on_accent: Color32,
    pub highlight: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub info: Color32,
    pub violet: Color32,
    pub row_alt: Color32,
    pub syntax_key: Color32,
    pub syntax_string: Color32,
    pub syntax_number: Color32,
    pub syntax_keyword: Color32,
    pub syntax_punct: Color32,
    pub syntax_comment: Color32,
    pub syntax_variable: Color32,
}

const LIGHT_PALETTE: Palette = Palette {
    bg_backdrop: Color32::from_rgb(236, 238, 246),
    bg_card: Color32::from_rgb(255, 255, 255),
    bg_surface: Color32::from_rgb(247, 248, 251),
    bg_hover: Color32::from_rgb(239, 241, 248),
    border: Color32::from_rgb(225, 228, 238),
    divider: Color32::from_rgb(233, 235, 242),
    dot_grid: Color32::from_rgb(214, 218, 230),
    text_primary: Color32::from_rgb(28, 32, 48),
    text_muted: Color32::from_rgb(110, 116, 138),
    accent: Color32::from_rgb(64, 70, 226),
    accent_soft: Color32::from_rgb(234, 235, 253),
    on_accent: Color32::from_rgb(255, 255, 255),
    highlight: Color32::from_rgb(238, 120, 138),
    success: Color32::from_rgb(30, 146, 98),
    warning: Color32::from_rgb(184, 120, 14),
    danger: Color32::from_rgb(210, 58, 76),
    info: Color32::from_rgb(48, 108, 224),
    violet: Color32::from_rgb(132, 88, 232),
    row_alt: Color32::from_rgb(250, 251, 253),
    syntax_key: Color32::from_rgb(64, 70, 226),
    syntax_string: Color32::from_rgb(22, 132, 78),
    syntax_number: Color32::from_rgb(176, 102, 12),
    syntax_keyword: Color32::from_rgb(176, 48, 120),
    syntax_punct: Color32::from_rgb(120, 128, 150),
    syntax_comment: Color32::from_rgb(132, 140, 162),
    syntax_variable: Color32::from_rgb(132, 88, 232),
};

const DARK_PALETTE: Palette = Palette {
    bg_backdrop: Color32::from_rgb(14, 16, 23),
    bg_card: Color32::from_rgb(23, 26, 35),
    bg_surface: Color32::from_rgb(29, 33, 44),
    bg_hover: Color32::from_rgb(37, 42, 56),
    border: Color32::from_rgb(44, 49, 64),
    divider: Color32::from_rgb(36, 40, 53),
    dot_grid: Color32::from_rgb(46, 51, 67),
    text_primary: Color32::from_rgb(230, 233, 242),
    text_muted: Color32::from_rgb(144, 151, 172),
    accent: Color32::from_rgb(124, 128, 255),
    accent_soft: Color32::from_rgb(40, 43, 82),
    on_accent: Color32::from_rgb(255, 255, 255),
    highlight: Color32::from_rgb(244, 132, 150),
    success: Color32::from_rgb(82, 206, 156),
    warning: Color32::from_rgb(245, 188, 78),
    danger: Color32::from_rgb(244, 102, 114),
    info: Color32::from_rgb(110, 156, 255),
    violet: Color32::from_rgb(178, 140, 255),
    row_alt: Color32::from_rgb(26, 29, 39),
    syntax_key: Color32::from_rgb(140, 150, 255),
    syntax_string: Color32::from_rgb(122, 218, 168),
    syntax_number: Color32::from_rgb(246, 194, 104),
    syntax_keyword: Color32::from_rgb(244, 132, 176),
    syntax_punct: Color32::from_rgb(138, 146, 170),
    syntax_comment: Color32::from_rgb(118, 126, 150),
    syntax_variable: Color32::from_rgb(198, 156, 255),
};

pub trait AppThemeExt {
    fn palette(self) -> Palette;
    fn apply(self, ctx: &egui::Context);
}

impl AppThemeExt for AppTheme {
    fn palette(self) -> Palette {
        palette_for(self)
    }

    fn apply(self, ctx: &egui::Context) {
        apply_theme(self, ctx);
    }
}

pub fn palette_for(theme: AppTheme) -> Palette {
    match theme {
        AppTheme::Light => LIGHT_PALETTE,
        AppTheme::Dark => DARK_PALETTE,
    }
}

pub fn apply_theme(theme: AppTheme, ctx: &egui::Context) {
    let egui_theme = match theme {
        AppTheme::Light => egui::Theme::Light,
        AppTheme::Dark => egui::Theme::Dark,
    };
    ctx.set_theme(egui_theme);
    ctx.set_visuals(build_visuals(theme));
    ctx.style_mut(apply_spacing_and_typography);
}

fn build_visuals(theme: AppTheme) -> Visuals {
    let palette = palette_for(theme);
    let mut visuals = match theme {
        AppTheme::Light => Visuals::light(),
        AppTheme::Dark => Visuals::dark(),
    };
    let control_radius = CornerRadius::same(RADIUS_CONTROL);
    let border_stroke = Stroke::new(1.0, palette.border);

    visuals.panel_fill = palette.bg_backdrop;
    visuals.window_fill = palette.bg_card;
    visuals.extreme_bg_color = palette.bg_surface;
    visuals.faint_bg_color = palette.row_alt;
    visuals.code_bg_color = palette.bg_surface;
    visuals.window_stroke = border_stroke;
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.window_shadow = Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(40),
    };
    visuals.popup_shadow = Shadow {
        offset: [0, 4],
        blur: 12,
        spread: 0,
        color: Color32::from_black_alpha(28),
    };
    visuals.selection.bg_fill = palette.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, palette.accent);
    visuals.hyperlink_color = palette.accent;

    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_fill = palette.bg_card;
    widgets.noninteractive.weak_bg_fill = palette.bg_card;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.divider);
    widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text_primary);
    widgets.noninteractive.corner_radius = control_radius;

    widgets.inactive.bg_fill = palette.bg_surface;
    widgets.inactive.weak_bg_fill = palette.bg_card;
    widgets.inactive.bg_stroke = border_stroke;
    widgets.inactive.fg_stroke = Stroke::new(1.0, palette.text_primary);
    widgets.inactive.corner_radius = control_radius;

    widgets.hovered.bg_fill = palette.bg_hover;
    widgets.hovered.weak_bg_fill = palette.bg_hover;
    widgets.hovered.bg_stroke = border_stroke;
    widgets.hovered.fg_stroke = Stroke::new(1.0, palette.text_primary);
    widgets.hovered.corner_radius = control_radius;
    widgets.hovered.expansion = 0.0;

    widgets.active.bg_fill = palette.accent_soft;
    widgets.active.weak_bg_fill = palette.accent_soft;
    widgets.active.bg_stroke = Stroke::new(1.0, palette.accent);
    widgets.active.fg_stroke = Stroke::new(1.0, palette.text_primary);
    widgets.active.corner_radius = control_radius;
    widgets.active.expansion = 0.0;

    widgets.open = widgets.active;
    visuals
}

fn apply_spacing_and_typography(style: &mut egui::Style) {
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style.spacing.interact_size.y = 24.0;
    style.spacing.menu_margin = egui::Margin::same(6);
    style.spacing.scroll = egui::style::ScrollStyle {
        foreground_color: true,
        dormant_handle_opacity: 0.35,
        active_handle_opacity: 0.55,
        interact_handle_opacity: 0.75,
        dormant_background_opacity: 0.0,
        ..egui::style::ScrollStyle::solid()
    };
    style.text_styles = [
        (
            TextStyle::Heading,
            FontId::new(15.0, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(13.0, FontFamily::Proportional)),
        (
            TextStyle::Button,
            FontId::new(13.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Small,
            FontId::new(11.0, FontFamily::Proportional),
        ),
        (
            TextStyle::Monospace,
            FontId::new(12.5, FontFamily::Monospace),
        ),
    ]
    .into();
}

const UI_FONT_NAME: &str = "inter";
const UI_FONT_BYTES: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
const CODE_FONT_NAME: &str = "jetbrains_mono";
const CODE_FONT_BYTES: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");

pub fn build_font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::empty();
    fonts.font_data.insert(
        UI_FONT_NAME.to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(UI_FONT_BYTES)),
    );
    fonts.font_data.insert(
        CODE_FONT_NAME.to_owned(),
        std::sync::Arc::new(egui::FontData::from_static(CODE_FONT_BYTES)),
    );
    fonts.families.insert(
        FontFamily::Proportional,
        vec![UI_FONT_NAME.to_owned(), CODE_FONT_NAME.to_owned()],
    );
    fonts.families.insert(
        FontFamily::Monospace,
        vec![CODE_FONT_NAME.to_owned(), UI_FONT_NAME.to_owned()],
    );
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);

    if let Some(phosphor_name) = fonts
        .families
        .get(&FontFamily::Proportional)
        .and_then(|list| list.get(1).cloned())
    {
        if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
            if !mono.contains(&phosphor_name) {
                mono.insert(1, phosphor_name);
            }
        }
    }
    fonts
}

pub fn install_fonts(ctx: &egui::Context) {
    ctx.set_fonts(build_font_definitions());
}

pub fn method_color(palette: Palette, method: &str) -> Color32 {
    match method.trim().to_ascii_uppercase().as_str() {
        "GET" => palette.success,
        "POST" => palette.warning,
        "PUT" => palette.info,
        "PATCH" => palette.violet,
        "DELETE" => palette.danger,
        _ => palette.text_muted,
    }
}

pub fn status_color(palette: Palette, status: u16) -> Color32 {
    match status {
        200..=299 => palette.success,
        300..=399 => palette.info,
        400..=499 => palette.warning,
        500..=599 => palette.danger,
        _ => palette.text_muted,
    }
}

pub fn highlight_colors(palette: Palette, _is_dark: bool) -> HighlightColors {
    HighlightColors {
        key: palette.syntax_key,
        string: palette.syntax_string,
        number: palette.syntax_number,
        keyword: palette.syntax_keyword,
        punct: palette.syntax_punct,
        text: palette.text_primary,
        comment: palette.syntax_comment,
        variable: palette.syntax_variable,
    }
}

pub fn highlight_template_vars(
    text: &str,
    font: FontId,
    palette: Palette,
    base_color: Color32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        if start > 0 {
            job.append(
                &rest[..start],
                0.0,
                TextFormat {
                    font_id: font.clone(),
                    color: base_color,
                    ..Default::default()
                },
            );
        }
        let after_open = &rest[start..];
        if let Some(end) = after_open.find("}}") {
            let token_end = end + 2;
            job.append(
                &after_open[..token_end],
                0.0,
                TextFormat {
                    font_id: font.clone(),
                    color: palette.violet,
                    background: palette.violet.gamma_multiply(0.12),
                    ..Default::default()
                },
            );
            rest = &after_open[token_end..];
        } else {
            job.append(
                after_open,
                0.0,
                TextFormat {
                    font_id: font,
                    color: base_color,
                    ..Default::default()
                },
            );
            return job;
        }
    }
    if !rest.is_empty() {
        job.append(
            rest,
            0.0,
            TextFormat {
                font_id: font,
                color: base_color,
                ..Default::default()
            },
        );
    }
    job
}

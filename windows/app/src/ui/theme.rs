//! The colours of the Android app's `Theme.kt`, and the widgets built from them.

use eframe::egui::{self, Color32, CornerRadius, FontId, Response, RichText, Stroke, TextStyle, Theme, Vec2};
use egui_material_icons::MaterialIcon;
use streamplay_core::store::ThemeMode;

pub struct Palette {
    pub primary: Color32,
    pub on_primary: Color32,
    pub primary_container: Color32,
    pub secondary: Color32,
    pub secondary_container: Color32,
    pub on_secondary_container: Color32,
    pub background: Color32,
    pub surface: Color32,
    pub on_surface: Color32,
    pub surface_variant: Color32,
    pub muted: Color32,
    pub outline: Color32,
    pub error: Color32,
}

const fn rgb(value: u32) -> Color32 {
    Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

pub const DARK: Palette = Palette {
    primary: rgb(0xFF8C2B),
    on_primary: rgb(0x1F1200),
    primary_container: rgb(0x4D2900),
    secondary: rgb(0x38BDF8),
    secondary_container: rgb(0x0B3C58),
    on_secondary_container: rgb(0xC9ECFF),
    background: rgb(0x0B0F17),
    surface: rgb(0x121826),
    on_surface: rgb(0xEAEEF6),
    surface_variant: rgb(0x1C2436),
    muted: rgb(0xAAB4C8),
    outline: rgb(0x33415C),
    error: rgb(0xFF5C77),
};

pub const LIGHT: Palette = Palette {
    primary: rgb(0xD96400),
    on_primary: Color32::WHITE,
    primary_container: rgb(0xFFDFC7),
    secondary: rgb(0x0284C7),
    secondary_container: rgb(0xD6F0FF),
    on_secondary_container: rgb(0x00263D),
    background: rgb(0xF6F8FC),
    surface: Color32::WHITE,
    on_surface: rgb(0x0F172A),
    surface_variant: rgb(0xE9EEF7),
    muted: rgb(0x475569),
    outline: rgb(0xCBD5E1),
    error: rgb(0xDC2626),
};

pub fn palette(ctx: &egui::Context) -> &'static Palette {
    if ctx.theme() == Theme::Dark { &DARK } else { &LIGHT }
}

fn visuals(palette: &Palette, theme: Theme) -> egui::Visuals {
    let mut v = theme.default_visuals();
    v.panel_fill = palette.background;
    v.window_fill = palette.surface;
    v.window_stroke = Stroke::new(1.0, palette.outline);
    v.window_corner_radius = CornerRadius::same(18);
    v.extreme_bg_color = palette.background;
    v.faint_bg_color = palette.surface_variant;
    v.hyperlink_color = palette.secondary;
    v.error_fg_color = palette.error;
    v.weak_text_color = Some(palette.muted);
    v.selection.bg_fill = palette.primary.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0, palette.primary);
    v.slider_trailing_fill = true;
    let states = [
        (&mut v.widgets.noninteractive, palette.surface, palette.outline),
        (&mut v.widgets.inactive, palette.surface_variant, Color32::TRANSPARENT),
        (&mut v.widgets.hovered, palette.outline, palette.primary),
        (&mut v.widgets.active, palette.primary_container, palette.primary),
        (&mut v.widgets.open, palette.surface_variant, palette.outline),
    ];
    for (widget, fill, border) in states {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0, border);
        widget.fg_stroke = Stroke::new(1.0, palette.on_surface);
        widget.corner_radius = CornerRadius::same(10);
    }
    v
}

pub fn apply(ctx: &egui::Context, mode: ThemeMode) {
    ctx.set_theme(match mode {
        ThemeMode::Dark => egui::ThemePreference::Dark,
        ThemeMode::Light => egui::ThemePreference::Light,
        ThemeMode::System => egui::ThemePreference::System,
    });
}

/// Installs the fonts, both colour schemes and the spacing. Call once.
pub fn install(ctx: &egui::Context) {
    egui_material_icons::initialize(ctx);
    for (theme, palette) in [(Theme::Dark, &DARK), (Theme::Light, &LIGHT)] {
        ctx.set_visuals_of(theme, visuals(palette, theme));
    }
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = Vec2::new(8.0, 8.0);
        style.spacing.button_padding = Vec2::new(12.0, 7.0);
        style.spacing.interact_size.y = 30.0;
        for (text_style, size) in
            [(TextStyle::Body, 14.0), (TextStyle::Button, 14.0), (TextStyle::Small, 12.0), (TextStyle::Heading, 20.0)]
        {
            style.text_styles.insert(text_style, FontId::proportional(size));
        }
        style.interaction.selectable_labels = false;
    });
}

pub fn card<R>(ui: &mut egui::Ui, fill: Color32, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(fill)
        .corner_radius(16)
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui)
        })
        .inner
}

pub fn title(ui: &mut egui::Ui, icon: MaterialIcon, tint: Color32, text: &str) {
    ui.horizontal(|ui| {
        ui.label(icon.rich_text().size(20.0).color(tint));
        ui.label(RichText::new(text).size(16.0).strong());
    });
}

fn label(icon: Option<MaterialIcon>, text: &str) -> String {
    match icon {
        Some(icon) if text.is_empty() => icon.codepoint.to_owned(),
        Some(icon) => format!("{} {text}", icon.codepoint),
        None => text.to_owned(),
    }
}

/// A filled button in the accent colour.
pub fn primary_button(ui: &mut egui::Ui, icon: Option<MaterialIcon>, text: &str, min: Vec2) -> Response {
    let colors = palette(ui.ctx());
    ui.add(
        egui::Button::new(RichText::new(label(icon, text)).color(colors.on_primary).strong())
            .fill(colors.primary)
            .min_size(min),
    )
}

pub fn button(ui: &mut egui::Ui, icon: Option<MaterialIcon>, text: &str, min: Vec2) -> Response {
    ui.add(egui::Button::new(label(icon, text)).min_size(min))
}

/// A selectable pill, the counterpart of Material's filter chip.
pub fn chip(ui: &mut egui::Ui, selected: bool, text: &str) -> Response {
    let colors = palette(ui.ctx());
    let button = egui::Button::new(if selected {
        RichText::new(format!("\u{2713} {text}")).color(colors.on_secondary_container)
    } else {
        RichText::new(text)
    })
    .fill(if selected { colors.secondary_container } else { Color32::TRANSPARENT })
    .stroke(Stroke::new(1.0, colors.outline));
    ui.add(button)
}

/// A frameless icon-only button with a tooltip.
pub fn icon_button(ui: &mut egui::Ui, icon: MaterialIcon, size: f32, color: Color32, tip: &str) -> Response {
    let side = size + 16.0;
    ui.add(egui::Button::new(icon.rich_text().size(size).color(color)).frame(false).min_size(Vec2::splat(side)))
        .on_hover_text(tip)
}

/// An on/off switch.
pub fn switch(ui: &mut egui::Ui, on: &mut bool) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(40.0, 22.0), egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let colors = palette(ui.ctx());
    let how_on = ui.ctx().animate_bool(response.id, *on);
    let track = if *on { colors.primary } else { colors.outline };
    ui.painter().rect_filled(rect, rect.height() / 2.0, track);
    let x = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), how_on);
    ui.painter().circle_filled(egui::pos2(x, rect.center().y), 8.0, Color32::WHITE);
    response
}

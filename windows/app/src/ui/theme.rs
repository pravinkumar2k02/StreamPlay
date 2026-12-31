//! The colours, fonts and shapes of the Android app's `Theme.kt`, and the widgets built from them.

use std::sync::Arc;

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Id, Margin, Mesh, Painter, Rect,
    Response, RichText, Role, Sense, Stroke, StrokeKind, TextFormat, TextStyle, TextureHandle, Theme, Vec2, WidgetInfo,
    epaint::RectShape, text::LayoutJob,
};
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::*;
use streamplay_core::store::ThemeMode;

pub struct Palette {
    pub primary: Color32,
    pub primary_container: Color32,
    pub on_primary_container: Color32,
    pub secondary: Color32,
    pub secondary_container: Color32,
    pub on_secondary_container: Color32,
    pub background: Color32,
    /// Cards.
    pub surface: Color32,
    /// The navigation bar and text boxes.
    pub container: Color32,
    /// Dialogs.
    pub container_high: Color32,
    pub surface_variant: Color32,
    pub hover: Color32,
    pub on_surface: Color32,
    pub muted: Color32,
    pub outline: Color32,
    pub outline_variant: Color32,
    pub error: Color32,
}

const fn rgb(value: u32) -> Color32 {
    Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

pub const DARK: Palette = Palette {
    primary: rgb(0xFF5277),
    primary_container: rgb(0x4A1830),
    on_primary_container: rgb(0xFFD9DF),
    secondary: rgb(0xB794FF),
    secondary_container: rgb(0x322360),
    on_secondary_container: rgb(0xE9DEFF),
    background: rgb(0x0B0A12),
    surface: rgb(0x121019),
    container: rgb(0x151321),
    container_high: rgb(0x1B1929),
    surface_variant: rgb(0x211E30),
    hover: rgb(0x2C2840),
    on_surface: rgb(0xF3F1FC),
    muted: rgb(0xACA6C3),
    outline: rgb(0x4A4463),
    outline_variant: rgb(0x2A2639),
    error: rgb(0xFF8A80),
};

pub const LIGHT: Palette = Palette {
    primary: rgb(0xDB1F5B),
    primary_container: rgb(0xFFD9E1),
    on_primary_container: rgb(0x41001A),
    secondary: rgb(0x7331DB),
    secondary_container: rgb(0xEBE0FF),
    on_secondary_container: rgb(0x250059),
    background: rgb(0xF8F6FD),
    surface: Color32::WHITE,
    container: rgb(0xF1EEF9),
    container_high: Color32::WHITE,
    surface_variant: rgb(0xEAE6F4),
    hover: rgb(0xDED8EE),
    on_surface: rgb(0x19152C),
    muted: rgb(0x5F5977),
    outline: rgb(0xBDB6D2),
    outline_variant: rgb(0xE4DFF0),
    error: rgb(0xC62828),
};

/// The logo's colours.
pub const CORAL: Color32 = rgb(0xFF4F6D);
pub const VIOLET: Color32 = rgb(0x8B3DF5);
const SUNSET: [Color32; 3] = [rgb(0xFFA23A), CORAL, VIOLET];
/// A little deeper than the logo, so white text stays readable on it.
const ACTION: [Color32; 3] = [rgb(0xFF7A3D), rgb(0xF4406C), rgb(0x9340E8)];
const DUSK: [Color32; 3] = [rgb(0x2A1E55), rgb(0x7A3D7A), rgb(0x1B1630)];
const TILES: [[Color32; 2]; 4] = [
    [rgb(0xFF8A3D), rgb(0xF4406C)],
    [rgb(0xF4406C), rgb(0x9340E8)],
    [rgb(0x9340E8), rgb(0x4F63F0)],
    [rgb(0x3F74F2), rgb(0x16B4D6)],
];
pub const TILE_COUNT: usize = TILES.len();

pub fn palette(ctx: &egui::Context) -> &'static Palette {
    if ctx.theme() == Theme::Dark { &DARK } else { &LIGHT }
}

/// The palette of this part of the window: what sits on the video is dark whatever the theme.
pub fn of(ui: &egui::Ui) -> &'static Palette {
    if ui.visuals().dark_mode { &DARK } else { &LIGHT }
}

pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn extrabold() -> FontFamily {
    FontFamily::Name("extrabold".into())
}

pub fn heading(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).family(bold()).size(size)
}

/// Plus Jakarta Sans, as on Android, with egui's own fonts and the icons behind every weight.
/// Characters none of them has still come from the system's fonts.
fn fonts() -> FontDefinitions {
    const WEIGHTS: [(&str, &[u8]); 4] = [
        ("regular", include_bytes!("../../assets/fonts/PlusJakartaSans-Regular.ttf")),
        ("semibold", include_bytes!("../../assets/fonts/PlusJakartaSans-SemiBold.ttf")),
        ("bold", include_bytes!("../../assets/fonts/PlusJakartaSans-Bold.ttf")),
        ("extrabold", include_bytes!("../../assets/fonts/PlusJakartaSans-ExtraBold.ttf")),
    ];
    let mut fonts = FontDefinitions::default();
    let fallbacks = fonts.families[&FontFamily::Proportional].clone();
    let icons = egui_material_icons::font_insert();
    fonts.font_data.insert(icons.name.clone(), Arc::new(icons.data));
    for (name, bytes) in WEIGHTS {
        fonts.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
        let mut chain = vec![name.to_owned()];
        chain.extend(fallbacks.iter().cloned());
        chain.push(icons.name.clone());
        let family = if name == "regular" { FontFamily::Proportional } else { FontFamily::Name(name.into()) };
        fonts.families.insert(family, chain);
    }
    if let Some(monospace) = fonts.families.get_mut(&FontFamily::Monospace) {
        monospace.push(icons.name.clone());
    }
    fonts.families.insert(FontFamily::Name(egui_material_icons::FONT_FAMILY.into()), vec![icons.name]);
    fonts
}

fn visuals(palette: &Palette, theme: Theme) -> egui::Visuals {
    let mut v = theme.default_visuals();
    v.panel_fill = palette.background;
    v.window_fill = palette.container_high;
    v.window_stroke = Stroke::new(1.0, palette.outline_variant);
    v.window_corner_radius = CornerRadius::same(24);
    v.menu_corner_radius = CornerRadius::same(12);
    v.extreme_bg_color = palette.container;
    v.faint_bg_color = palette.surface_variant;
    v.hyperlink_color = palette.secondary;
    v.error_fg_color = palette.error;
    v.weak_text_color = Some(palette.muted);
    v.selection.bg_fill = palette.primary.gamma_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0, palette.primary);
    v.slider_trailing_fill = true;
    let states = [
        (&mut v.widgets.noninteractive, palette.surface, palette.outline_variant),
        (&mut v.widgets.inactive, palette.surface_variant, Color32::TRANSPARENT),
        (&mut v.widgets.hovered, palette.hover, palette.outline),
        (&mut v.widgets.active, palette.primary_container, palette.primary),
        (&mut v.widgets.open, palette.surface_variant, palette.outline),
    ];
    for (widget, fill, border) in states {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0, border);
        widget.fg_stroke = Stroke::new(1.0, palette.on_surface);
        widget.corner_radius = CornerRadius::same(16);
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
    ctx.set_fonts(fonts());
    for (theme, palette) in [(Theme::Dark, &DARK), (Theme::Light, &LIGHT)] {
        ctx.set_visuals_of(theme, visuals(palette, theme));
    }
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = Vec2::new(8.0, 8.0);
        style.spacing.button_padding = Vec2::new(16.0, 7.0);
        style.spacing.interact_size.y = 32.0;
        for (text_style, font) in [
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::new(14.0, semibold())),
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Heading, FontId::new(20.0, bold())),
        ] {
            style.text_styles.insert(text_style, font);
        }
        style.interaction.selectable_labels = false;
    });
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Gradient {
    /// The main action, left to right.
    Action,
    /// The same colours from corner to corner, behind an icon.
    Badge,
    /// The logo's sunset, left to right.
    Sunset,
    /// The tiles of the recent streams, corner to corner.
    Tile(usize),
    /// Behind the sample subtitle.
    Dusk,
}

impl Gradient {
    fn stops(self) -> &'static [Color32] {
        match self {
            Self::Action | Self::Badge => &ACTION,
            Self::Sunset => &SUNSET,
            Self::Dusk => &DUSK,
            Self::Tile(index) => &TILES[index % TILE_COUNT],
        }
    }

    fn sample(self, along: f32) -> Color32 {
        let stops = self.stops();
        let at = along.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
        let first = (at as usize).min(stops.len() - 2);
        stops[first].lerp_to_gamma(stops[first + 1], at - first as f32)
    }

    /// The gradient as a small texture, so rounded corners stay smooth. Made once.
    fn texture(self, ctx: &egui::Context) -> egui::TextureId {
        let id = Id::unique(("gradient", self));
        if let Some(texture) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
            return texture.id();
        }
        let size = match self {
            Self::Action | Self::Sunset | Self::Dusk => [256, 1],
            Self::Badge | Self::Tile(_) => [64, 64],
        };
        let span = (size[0] + size[1] - 2) as f32;
        let pixels = (0..size[1]).flat_map(|y| (0..size[0]).map(move |x| self.sample((x + y) as f32 / span))).collect();
        let image = egui::ColorImage::new(size, pixels);
        let texture = ctx.load_texture("gradient", image, egui::TextureOptions::LINEAR);
        let shown = texture.id();
        ctx.data_mut(|d| d.insert_temp(id, texture));
        shown
    }
}

pub fn gradient_rect(painter: &Painter, rect: Rect, radius: impl Into<CornerRadius>, gradient: Gradient) {
    let whole = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
    let texture = gradient.texture(painter.ctx());
    painter.add(RectShape::filled(rect, radius, Color32::WHITE).with_texture(texture, whole));
}

/// Text that runs through the logo's colours, letter by letter.
pub fn gradient_text(job: &mut LayoutJob, text: &str, font: &FontId) {
    let last = text.chars().count().max(2) - 1;
    for (index, letter) in text.chars().enumerate() {
        let color = Gradient::Sunset.sample(index as f32 / last as f32);
        job.append(letter.encode_utf8(&mut [0; 4]), 0.0, TextFormat::simple(font.clone(), color));
    }
}

/// A vertical fade, used to keep controls readable over the picture.
pub fn scrim(rect: Rect, top: Color32, bottom: Color32) -> egui::Shape {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    mesh.into()
}

/// A soft round light, fading to nothing at `radius`.
fn glow(painter: &Painter, center: egui::Pos2, radius: f32, color: Color32) {
    const STEPS: u32 = 48;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for step in 0..=STEPS {
        let angle = step as f32 / STEPS as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(center + radius * Vec2::angled(angle), Color32::TRANSPARENT);
    }
    for step in 1..=STEPS {
        mesh.add_triangle(0, step, step + 1);
    }
    painter.add(mesh);
}

/// The window behind every screen: the background with the Android app's two lights at the top.
pub fn backdrop(painter: &Painter, rect: Rect, dark: bool) {
    let colors = if dark { &DARK } else { &LIGHT };
    painter.rect_filled(rect, 0, colors.background);
    let strength = if dark { 1.0 } else { 0.55 };
    let radius = rect.width().min(rect.height()) * 0.75;
    let left = rect.left_top() + Vec2::new(rect.width() * 0.08, 0.0);
    let right = rect.right_top() - Vec2::new(rect.width() * 0.05, 0.0);
    glow(painter, left, radius, CORAL.gamma_multiply(0.13 * strength));
    glow(painter, right, radius, VIOLET.gamma_multiply(0.20 * strength));
}

pub fn card<R>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let colors = of(ui);
    egui::Frame::new()
        .fill(colors.surface)
        .stroke(Stroke::new(1.0, colors.outline_variant))
        .corner_radius(22)
        .inner_margin(18)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui)
        })
        .inner
}

/// A card ringed with the brand gradient, for something that wants attention.
pub fn accent_card<R>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let ring = ui.painter().add(egui::Shape::Noop);
    let colors = of(ui);
    let shown =
        egui::Frame::new().fill(colors.surface).corner_radius(20).inner_margin(16).outer_margin(2).show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui)
        });
    let whole = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
    let texture = Gradient::Action.texture(ui.ctx());
    ui.painter().set(ring, RectShape::filled(shown.response.rect, 22, Color32::WHITE).with_texture(texture, whole));
    shown.inner
}

/// The well a text box sits in, ringed while it has the keyboard. Its content is one row, centred.
pub fn well<R>(ui: &mut egui::Ui, id: Id, radius: u8, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let colors = of(ui);
    let focused = ui.memory(|m| m.has_focus(id));
    let (width, border) = if focused { (1.5, colors.primary) } else { (1.0, colors.outline_variant) };
    egui::Frame::new()
        .fill(colors.container)
        .stroke(Stroke::new(width, border))
        .corner_radius(radius)
        .inner_margin(Margin::symmetric(12, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                // Set first, so the icons are centred on the taller text box.
                ui.set_height(32.0);
                content(ui)
            })
            .inner
        })
        .inner
}

/// The text box that goes in a [`well`].
pub fn text_box(value: &mut String, id: Id) -> egui::TextEdit<'_> {
    let frame = egui::Frame::new().inner_margin(Margin::symmetric(4, 0));
    egui::TextEdit::singleline(value).id(id).frame(frame).align(egui::Align2::LEFT_CENTER)
}

pub fn title(ui: &mut egui::Ui, icon: MaterialIcon, tint: Color32, text: &str) {
    ui.horizontal(|ui| {
        ui.label(icon.rich_text().size(22.0).color(tint));
        ui.label(heading(text, 17.0));
    });
}

/// An icon and a name, each in its own font.
pub fn label(icon: Option<MaterialIcon>, text: &str, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let format = |font_id: FontId| TextFormat { font_id, color, valign: Align::Center, ..Default::default() };
    if let Some(icon) = icon {
        job.append(icon.codepoint, 0.0, format(FontId::new(18.0, icon.font_family())));
    }
    if !text.is_empty() {
        let gap = if icon.is_some() { 7.0 } else { 0.0 };
        job.append(text, gap, format(FontId::new(14.0, semibold())));
    }
    job
}

/// The main action of a screen: a pill filled with the brand gradient.
pub fn primary_button(ui: &mut egui::Ui, icon: Option<MaterialIcon>, text: &str, min: Vec2) -> Response {
    let colors = of(ui);
    let enabled = ui.is_enabled();
    let ink = if enabled { Color32::WHITE } else { colors.muted };
    let galley = ui.painter().layout_job(label(icon, text, ink));
    let height = (galley.size().y + 14.0).max(ui.spacing().interact_size.y);
    let size = Vec2::new(galley.size().x + 40.0, height).max(min);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text));
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::same((rect.height() / 2.0).min(255.0) as u8);
        if enabled {
            gradient_rect(ui.painter(), rect, radius, Gradient::Action);
        } else {
            ui.painter().rect_filled(rect, radius, colors.surface_variant);
        }
        if response.is_pointer_button_down_on() {
            ui.painter().rect_filled(rect, radius, Color32::from_black_alpha(40));
        } else if response.hovered() {
            ui.painter().rect_filled(rect, radius, Color32::from_white_alpha(28));
        }
        if response.has_focus() {
            ui.painter().rect_stroke(rect, radius, Stroke::new(2.0, colors.on_surface), StrokeKind::Outside);
        }
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ink);
    }
    response
}

/// The second kind of button: a quiet filled pill.
pub fn button(ui: &mut egui::Ui, icon: Option<MaterialIcon>, text: &str, min: Vec2) -> Response {
    let colors = of(ui);
    ui.add(
        egui::Button::new(label(icon, text, colors.on_secondary_container))
            .fill(colors.secondary_container)
            .corner_radius(u8::MAX)
            .min_size(min),
    )
}

/// A button that is only its text, in the accent colour.
pub fn text_button(ui: &mut egui::Ui, text: &str) -> Response {
    let colors = of(ui);
    ui.add(egui::Button::new(label(None, text, colors.primary)).frame_when_inactive(false).corner_radius(u8::MAX))
}

/// A selectable pill, the counterpart of Material's filter chip.
pub fn chip(ui: &mut egui::Ui, selected: bool, text: &str) -> Response {
    let colors = of(ui);
    let ink = if selected { colors.on_secondary_container } else { colors.muted };
    let fill = if selected { colors.secondary_container } else { Color32::TRANSPARENT };
    let button = egui::Button::new(label(selected.then_some(ICON_CHECK), text, ink))
        .fill(fill)
        .corner_radius(10)
        .min_size(Vec2::new(0.0, 32.0));
    let before = ui.visuals().widgets.inactive.bg_stroke;
    ui.visuals_mut().widgets.inactive.bg_stroke =
        Stroke::new(1.0, if selected { Color32::TRANSPARENT } else { colors.outline });
    let response = ui.add(button);
    ui.visuals_mut().widgets.inactive.bg_stroke = before;
    response
}

/// A frameless icon-only button with a tooltip.
pub fn icon_button(ui: &mut egui::Ui, icon: MaterialIcon, size: f32, color: Color32, tip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size + 16.0), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, tip));
    if ui.is_rect_visible(rect) {
        if response.hovered() || response.has_focus() {
            ui.painter().circle_filled(rect.center(), rect.width() / 2.0, color.gamma_multiply(0.14));
        }
        let color = if enabled { color } else { color.gamma_multiply(0.35) };
        let font = FontId::new(size, icon.font_family());
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, icon.codepoint, font, color);
    }
    response.on_hover_text(tip)
}

/// A rounded square holding a white icon on a gradient.
pub fn icon_tile(ui: &mut egui::Ui, icon: MaterialIcon, side: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    gradient_rect(ui.painter(), rect, (side * 0.3) as u8, Gradient::Badge);
    let font = FontId::new(side * 0.55, icon.font_family());
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, icon.codepoint, font, Color32::WHITE);
}

/// An on/off switch.
pub fn switch(ui: &mut egui::Ui, on: &mut bool) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(44.0, 24.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let enabled = ui.is_enabled();
    let checked = *on;
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, checked, ""));
    let colors = of(ui);
    let how_on = ui.ctx().animate_bool(response.id, checked);
    let radius = (rect.height() / 2.0) as u8;
    if checked {
        gradient_rect(ui.painter(), rect, radius, Gradient::Action);
    } else {
        ui.painter().rect_filled(rect, radius, colors.outline);
    }
    let x = egui::lerp((rect.left() + 12.0)..=(rect.right() - 12.0), how_on);
    ui.painter().circle_filled(egui::pos2(x, rect.center().y), 9.0, Color32::WHITE);
    response
}

/// A thin rounded track filled with the sunset gradient up to `value`, with `buffered` shown faintly
/// behind it. Both are fractions of the track.
pub fn draw_track(painter: &Painter, rect: Rect, value: f32, buffered: f32, dark: bool) {
    let shade = |alpha| if dark { Color32::from_white_alpha(alpha) } else { Color32::from_black_alpha(alpha) };
    let radius = (rect.height() / 2.0) as u8;
    painter.rect_filled(rect, radius, shade(if dark { 45 } else { 28 }));
    let upto = |fraction: f32| rect.left() + rect.width() * fraction.clamp(0.0, 1.0);
    if buffered > value {
        let part = Rect::from_min_max(rect.min, egui::pos2(upto(buffered), rect.bottom()));
        painter.rect_filled(part, radius, shade(if dark { 80 } else { 45 }));
    }
    if value > 0.0 {
        // The gradient spans the whole track and is revealed as playback moves along it.
        let part = Rect::from_min_max(rect.min, egui::pos2(upto(value), rect.bottom()));
        gradient_rect(&painter.with_clip_rect(part), rect, radius, Gradient::Sunset);
    }
}

/// A [`draw_track`] with a thumb, for seeking and volume. The second value is where the pointer is
/// while it is pressed or clicking on the track.
pub fn track(ui: &mut egui::Ui, width: f32, value: f32, buffered: f32, name: &str) -> (Response, Option<f32>) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click_and_drag());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::slider(enabled, f64::from(value * 100.0), name));
    // The thumb stays inside the widget at both ends.
    let line = Rect::from_center_size(rect.center(), Vec2::new((rect.width() - 16.0).max(1.0), 5.0));
    let pointed = (enabled && (response.dragged() || response.clicked()))
        .then(|| response.interact_pointer_pos())
        .flatten()
        .map(|p| ((p.x - line.left()) / line.width()).clamp(0.0, 1.0));
    let shown = pointed.unwrap_or(value).clamp(0.0, 1.0);
    if ui.is_rect_visible(rect) {
        draw_track(ui.painter(), line, shown, buffered, ui.visuals().dark_mode);
        if enabled {
            let thumb = egui::pos2(line.left() + line.width() * shown, line.center().y);
            let active = response.hovered() || response.dragged() || response.has_focus();
            let grown = if active { 1.5 } else { 0.0 };
            ui.painter().circle_filled(thumb, 10.0 + grown, CORAL.gamma_multiply(0.35));
            ui.painter().circle_filled(thumb, 6.5 + grown, Color32::WHITE);
        }
    }
    (response, pointed)
}

/// A [`track`] over a range of values, adjustable with the arrow keys once it has the keyboard.
pub fn slider(ui: &mut egui::Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, name: &str) {
    let (low, high) = (*range.start(), *range.end());
    let width = ui.available_width() - 4.0;
    let (response, at) = track(ui, width, (*value - low) / (high - low), 0.0, name);
    if let Some(at) = at {
        *value = low + at * (high - low);
    }
    if response.clicked() {
        response.request_focus();
    }
    if response.has_focus() {
        let keep = egui::EventFilter { horizontal_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, keep));
        let steps =
            ui.input(|i| i.num_presses(egui::Key::ArrowRight) as f32 - i.num_presses(egui::Key::ArrowLeft) as f32);
        *value = (*value + steps * (high - low) / 100.0).clamp(low, high);
    }
}

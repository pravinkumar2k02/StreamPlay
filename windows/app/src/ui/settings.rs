//! The "Settings" tab.

use eframe::egui::{
    self, Align, CornerRadius, FontId, Id, Rect, RichText, Role, Sense, Stroke, StrokeKind, TextFormat, TextureHandle,
    Vec2, WidgetInfo, text::LayoutJob,
};
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::*;
use streamplay_core::store::ThemeMode;
use streamplay_core::text::format_bytes;

use super::theme;

pub enum SettingsAction {
    Theme(ThemeMode),
    PurgeCache,
    ClearHistory,
}

/// Material's segmented button: the three themes in one outlined pill.
fn theme_picker(ui: &mut egui::Ui, current: ThemeMode) -> Option<ThemeMode> {
    let colors = theme::of(ui);
    let options = [
        (ThemeMode::Dark, ICON_DARK_MODE, "Dark"),
        (ThemeMode::Light, ICON_LIGHT_MODE, "Light"),
        (ThemeMode::System, ICON_BRIGHTNESS_AUTO, "System"),
    ];
    let width = ui.available_width().min(440.0);
    let (whole, _) = ui.allocate_exact_size(Vec2::new(width, 40.0), Sense::hover());
    let segment = width / options.len() as f32;
    let mut chosen = None;
    for (index, (mode, icon, name)) in options.into_iter().enumerate() {
        let part = Rect::from_min_size(whole.min + Vec2::new(index as f32 * segment, 0.0), Vec2::new(segment, 40.0));
        let response = ui.interact(part, Id::unique(("theme-mode", name)), Sense::click());
        let selected = current == mode;
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, name));
        let (first, last) = (if index == 0 { 20 } else { 0 }, if index == options.len() - 1 { 20 } else { 0 });
        let corners = CornerRadius { nw: first, sw: first, ne: last, se: last };
        if selected {
            ui.painter().rect_filled(part, corners, colors.secondary_container);
        } else if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(part, corners, colors.surface_variant);
        }
        if index > 0 {
            ui.painter().vline(part.left(), part.y_range(), Stroke::new(1.0, colors.outline));
        }
        let ink = if selected { colors.on_secondary_container } else { colors.on_surface };
        let shown = if selected { ICON_CHECK } else { icon };
        let galley = ui.painter().layout_job(theme::label(Some(shown), name, ink));
        ui.painter().galley(part.center() - galley.size() / 2.0, galley, ink);
        if response.clicked() {
            chosen = Some(mode);
        }
    }
    ui.painter().rect_stroke(whole, 20, Stroke::new(1.0, colors.outline), StrokeKind::Inside);
    chosen
}

fn feature(ui: &mut egui::Ui, icon: MaterialIcon, title: &str, body: &str) {
    let colors = theme::of(ui);
    ui.horizontal_top(|ui| {
        theme::icon_tile(ui, icon, 38.0);
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(title).family(theme::semibold()));
            ui.add(egui::Label::new(RichText::new(body).small().color(colors.muted)).wrap());
        });
    });
}

pub fn ui(ui: &mut egui::Ui, current: ThemeMode, cache_bytes: u64, logo: &TextureHandle) -> Option<SettingsAction> {
    let colors = theme::of(ui);
    let mut action = None;

    theme::card(ui, |ui| {
        ui.label(theme::heading("Appearance", 17.0));
        if let Some(mode) = theme_picker(ui, current) {
            action = Some(SettingsAction::Theme(mode));
        }
    });

    theme::card(ui, |ui| {
        ui.label(theme::heading("Temporary buffer", 17.0));
        let mut used = LayoutJob::default();
        let big = FontId::new(30.0, theme::extrabold());
        used.append(&format_bytes(cache_bytes), 0.0, TextFormat::simple(big, colors.on_surface));
        let small =
            TextFormat { valign: Align::BOTTOM, ..TextFormat::simple(FontId::proportional(14.0), colors.muted) };
        used.append("in use", 8.0, small);
        ui.label(used);
        ui.label(
            RichText::new("StreamPlay never saves videos to Downloads. The buffer lives in data\\stream_cache and is deleted when playback closes.")
                .small()
                .color(colors.muted),
        );
        ui.horizontal(|ui| {
            let half = Vec2::new(((ui.available_width() - 8.0) / 2.0).min(220.0), 40.0);
            if theme::button(ui, Some(ICON_CLEANING_SERVICES), "Purge cache", half).clicked() {
                action = Some(SettingsAction::PurgeCache);
            }
            if theme::button(ui, Some(ICON_DELETE_SWEEP), "Clear recents", half).clicked() {
                action = Some(SettingsAction::ClearHistory);
            }
        });
    });

    theme::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        ui.label(theme::heading("How streaming works", 17.0));
        feature(
            ui,
            ICON_BOLT,
            "Starts at once",
            "Reads the MKV or MP4 itself, even when a server labels it as a file to download.",
        );
        feature(
            ui,
            ICON_SHIELD,
            "Keeps links valid",
            "Never sends HEAD requests, which can break signed download links.",
        );
        feature(
            ui,
            ICON_REPLAY_10,
            "Works without seeking",
            "Servers that can't skip ahead still play, with -10s / +10s inside what has arrived.",
        );
        feature(
            ui,
            ICON_FILE_OPEN,
            "Open from anywhere",
            "Paste a link, drop a file on this window, or pass either one to StreamPlay.exe.",
        );
    });

    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.add(egui::Image::new(logo).fit_to_exact_size(Vec2::splat(48.0)).corner_radius(14));
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(theme::heading("StreamPlay", 16.0));
                let version = concat!("Version ", env!("CARGO_PKG_VERSION"));
                ui.label(RichText::new(version).small().color(colors.muted));
            });
        });
    });
    action
}

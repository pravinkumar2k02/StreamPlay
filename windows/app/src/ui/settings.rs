//! The "Settings" tab.

use eframe::egui::{self, RichText, Vec2};
use egui_material_icons::icons::*;
use streamplay_core::store::ThemeMode;
use streamplay_core::text::format_bytes;

use super::theme;

pub enum SettingsAction {
    Theme(ThemeMode),
    PurgeCache,
    ClearHistory,
}

pub fn ui(ui: &mut egui::Ui, current: ThemeMode, cache_bytes: u64) -> Option<SettingsAction> {
    let colors = theme::palette(ui.ctx());
    let mut action = None;

    theme::card(ui, colors.surface, |ui| {
        theme::title(ui, ICON_DARK_MODE, colors.primary, "Appearance");
        ui.horizontal(|ui| {
            for (mode, label) in [(ThemeMode::Dark, "Dark"), (ThemeMode::Light, "Light"), (ThemeMode::System, "System")]
            {
                if theme::chip(ui, current == mode, label).clicked() {
                    action = Some(SettingsAction::Theme(mode));
                }
            }
        });
    });

    theme::card(ui, colors.surface, |ui| {
        theme::title(ui, ICON_CLEANING_SERVICES, colors.secondary, "Ephemeral Stream Buffer");
        ui.label(
            RichText::new("StreamPlay never saves video files to Downloads. Temporary rolling buffer files live in data\\stream_cache and are deleted automatically when playback closes.")
                .small()
                .color(colors.muted),
        );
        ui.label(RichText::new(format!("Current temporary cache: {}", format_bytes(cache_bytes))).strong());
        ui.horizontal(|ui| {
            let half = Vec2::new(((ui.available_width() - 8.0) / 2.0).min(220.0), 34.0);
            if theme::button(ui, Some(ICON_CLEANING_SERVICES), "Purge Cache", half).clicked() {
                action = Some(SettingsAction::PurgeCache);
            }
            if theme::button(ui, Some(ICON_DELETE_SWEEP), "Clear Recents", half).clicked() {
                action = Some(SettingsAction::ClearHistory);
            }
        });
    });

    theme::card(ui, colors.surface_variant.gamma_multiply(0.5), |ui| {
        theme::title(ui, ICON_INFO, colors.primary, "How It Streams Download Endpoints");
        for line in [
            "Ignores Content-Disposition: attachment and application/octet-stream by sniffing MKV/MP4 magic bytes directly.",
            "Avoids HTTP HEAD requests (uses safe GET Range probes) so signed download URLs stay valid.",
            "Handles HTTP 200 non-Range servers via a bounded rolling buffer so playback starts immediately and -10s / +10s skips work.",
            "Open a link by pasting it, or by passing it to StreamPlay.exe on the command line.",
        ] {
            ui.label(RichText::new(format!("\u{2022} {line}")).small().color(colors.muted));
        }
    });
    action
}

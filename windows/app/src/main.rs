//! StreamPlay for Windows: plays download endpoints without downloading them first.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod mpv;
mod platform;
mod subtitles;
mod ui;

use std::sync::Arc;

use eframe::egui;

pub const MIN_WINDOW: egui::Vec2 = egui::vec2(420.0, 480.0);

fn main() {
    if let Err(error) = run() {
        // A release build has no console, so a failure to open the window would otherwise be silent.
        platform::error_box(&format!("StreamPlay could not start. It needs a graphics driver with OpenGL.\n\n{error}"));
        std::process::exit(1);
    }
}

fn run() -> eframe::Result {
    // A link or a file, as when text is shared to the Android app.
    let incoming = std::env::args().skip(1).find(|a| !a.starts_with("--"));

    let icon = image::load_from_memory(include_bytes!("../assets/icon-256.png"))
        .expect("the built-in icon is a PNG")
        .into_rgba8();
    let icon = egui::IconData { width: icon.width(), height: icon.height(), rgba: icon.into_raw() };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("StreamPlay")
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size(MIN_WINDOW)
            .with_drag_and_drop(true)
            .with_icon(Arc::new(icon)),
        renderer: eframe::Renderer::Glow,
        centered: true,
        ..Default::default()
    };
    eframe::run_native("StreamPlay", options, Box::new(|cc| Ok(Box::new(ui::App::new(cc, incoming)))))
}

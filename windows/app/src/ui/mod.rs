//! The window: the three tabs of the Android app, and the player that covers them.

mod home;
mod player;
mod settings;
mod theme;
mod web;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, FontId, Margin, Rect, RichText, Role, Sense, TextFormat, TextureHandle, Vec2, WidgetInfo,
    text::LayoutJob,
};
use eframe::glow;
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::*;
use streamplay_core::request::StreamRequest;
use streamplay_core::session::{cache_size, purge_stale_cache_files};
use streamplay_core::store::Store;
use streamplay_core::text::extract_first_http_url;

use crate::mpv::Mpv;
use crate::mpv::video::Video;
use crate::platform::{self, Paths};
use home::{Home, HomeAction};
use player::{Engine, Player};
use settings::SettingsAction;
use web::WebCatcher;

const SUBTITLE_EXTENSIONS: [&str; 8] = ["srt", "ass", "ssa", "vtt", "ttml", "xml", "sub", "sup"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Stream,
    Web,
    Settings,
}

const TABS: [(Tab, MaterialIcon, &str); 3] = [
    (Tab::Stream, ICON_PLAY_CIRCLE, "Stream"),
    (Tab::Web, ICON_TRAVEL_EXPLORE, "Web Catcher"),
    (Tab::Settings, ICON_SETTINGS, "Settings"),
];

enum Playback {
    /// Waiting for the first frame, when the video texture can be registered with egui.
    Starting(Mpv, Video, glow::Texture),
    Ready(Engine),
    Broken(String),
}

pub struct App {
    ctx: egui::Context,
    paths: Paths,
    store: Store,
    // Declared before `playback` so a stream is closed before mpv goes.
    player: Option<Player>,
    playback: Option<Playback>,
    home: Home,
    web: WebCatcher,
    tab: Tab,
    logo: TextureHandle,
    cache_bytes: u64,
    cache_checked: Option<Instant>,
    /// Something to open that arrived on the command line.
    incoming: Option<String>,
    notice: Option<String>,
    minimized: bool,
}

/// The link in a Windows internet shortcut.
fn shortcut_target(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines().find_map(|line| line.trim().strip_prefix("URL=")).map(str::to_owned)
}

fn extension_of(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// What the command line or a dropped file asks to have played.
fn request_for(target: &str) -> Option<StreamRequest> {
    let path = PathBuf::from(target);
    let url = if path.is_file() {
        match extension_of(&path).as_str() {
            "url" => shortcut_target(&path)?,
            _ => std::path::absolute(&path).unwrap_or(path).to_string_lossy().into_owned(),
        }
    } else {
        extract_first_http_url(target)?
    };
    Some(StreamRequest { url, ..StreamRequest::default() })
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, incoming: Option<String>) -> Self {
        theme::install(&cc.egui_ctx);
        let paths = Paths::find();
        let store = Store::open(paths.settings());
        theme::apply(&cc.egui_ctx, store.data().theme);
        // Buffers left behind by a crash.
        purge_stale_cache_files(&paths.stream_cache());

        platform::load_vulkan_fallback(&paths.program.join("fallback"));
        let playback = match (&cc.gl, &cc.get_proc_address) {
            (Some(gl), Some(loader)) => Mpv::new(&paths.libmpv(), &cc.egui_ctx).and_then(|mpv| {
                let (video, texture) = Video::new(&mpv, gl, loader.clone(), &cc.egui_ctx)?;
                Ok(Playback::Starting(mpv, video, texture))
            }),
            _ => Err("This computer offers no OpenGL context.".into()),
        }
        .unwrap_or_else(Playback::Broken);

        let icon = image::load_from_memory(include_bytes!("../../assets/icon-256.png"))
            .expect("the built-in icon is a PNG")
            .into_rgba8();
        let size = [icon.width() as usize, icon.height() as usize];
        let logo = cc.egui_ctx.load_texture(
            "logo",
            egui::ColorImage::from_rgba_unmultiplied(size, icon.as_raw()),
            egui::TextureOptions::LINEAR,
        );

        Self {
            ctx: cc.egui_ctx.clone(),
            web: WebCatcher::new(&paths),
            paths,
            store,
            player: None,
            playback: Some(playback),
            home: Home::default(),
            tab: Tab::Stream,
            logo,
            cache_bytes: 0,
            cache_checked: None,
            incoming,
            notice: None,
            minimized: false,
        }
    }

    fn play(&mut self, request: StreamRequest, start_ms: u64) {
        match &mut self.playback {
            Some(Playback::Ready(engine)) => {
                if let Some(mut old) = self.player.take() {
                    old.close(engine, &mut self.store, &self.ctx);
                }
                self.web.hide();
                self.ctx.memory_mut(|m| {
                    if let Some(id) = m.focused() {
                        m.surrender_focus(id);
                    }
                });
                let player = Player::new(engine, &self.paths, &self.store, request, start_ms, &self.ctx);
                self.player = Some(player);
                self.notice = None;
            }
            Some(Playback::Broken(error)) => self.notice = Some(format!("Video playback is unavailable. {error}")),
            _ => {}
        }
    }

    fn pick_local_file(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("Choose a video")
            .add_filter(
                "Video and audio",
                &[
                    "mkv", "mp4", "m4v", "webm", "mov", "avi", "ts", "m2ts", "flv", "wmv", "mpg", "mpeg", "3gp",
                    "m3u8", "mpd", "mp3", "m4a", "aac", "flac", "ogg", "opus", "wav",
                ],
            )
            .add_filter("All files", &["*"])
            .pick_file();
        if let Some(path) = picked {
            let url = path.to_string_lossy().into_owned();
            self.play(StreamRequest { url, ..StreamRequest::default() }, 0);
        }
    }

    /// Files dropped on the window: a subtitle joins the video that is playing, anything else plays.
    fn take_drops(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        for path in dropped {
            if SUBTITLE_EXTENSIONS.contains(&extension_of(&path).as_str()) {
                match (&mut self.player, &mut self.playback) {
                    (Some(player), Some(Playback::Ready(engine))) => player.add_subtitle(&engine.mpv, &path),
                    _ => self.notice = Some("Start a video first, then drop the subtitle file on it.".into()),
                }
            } else if let Some(request) = request_for(&path.to_string_lossy()) {
                self.play(request, 0);
            }
        }
    }

    fn nav_item(&mut self, ui: &mut egui::Ui, tab: Tab, icon: MaterialIcon, label: &str, width: f32) {
        let colors = theme::of(ui);
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 56.0), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
        let selected = self.tab == tab;
        let pill = Rect::from_center_size(rect.center_top() + Vec2::new(0.0, 18.0), Vec2::new(60.0, 30.0));
        if selected {
            ui.painter().rect_filled(pill, 15, colors.secondary_container);
        } else if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(pill, 15, colors.surface_variant);
        }
        let ink = if selected { colors.on_secondary_container } else { colors.muted };
        let font = FontId::new(20.0, icon.font_family());
        ui.painter().text(pill.center(), Align2::CENTER_CENTER, icon.codepoint, font, ink);
        let (family, color) = if selected {
            (theme::semibold(), colors.secondary)
        } else {
            (egui::FontFamily::Proportional, colors.muted)
        };
        ui.painter().text(
            rect.center_bottom() - Vec2::new(0.0, 10.0),
            Align2::CENTER_CENTER,
            label,
            FontId::new(12.0, family),
            color,
        );
        if response.clicked() {
            self.tab = tab;
        }
    }

    /// The logo and the two-colour name.
    fn brand_bar(&self, ui: &mut egui::Ui) {
        let colors = theme::of(ui);
        ui.horizontal(|ui| {
            ui.add(egui::Image::new(&self.logo).fit_to_exact_size(Vec2::splat(32.0)).corner_radius(9));
            ui.add_space(2.0);
            let font = FontId::new(21.0, theme::extrabold());
            let mut name = LayoutJob::default();
            name.append("Stream", 0.0, TextFormat::simple(font.clone(), colors.on_surface));
            theme::gradient_text(&mut name, "Play", &font);
            ui.label(name);
        });
    }

    fn shell(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let colors = theme::of(ui);
        let wide = ui.available_width() >= 600.0;
        theme::backdrop(ui.painter(), ui.max_rect(), ui.visuals().dark_mode);
        let bar = |fill: Color32| egui::Frame::new().fill(fill).inner_margin(Margin::symmetric(10, 6));

        egui::Panel::top("app-bar")
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(Margin::symmetric(16, 10)))
            .show(ui, |ui| self.brand_bar(ui));
        if wide {
            egui::Panel::left("rail")
                .resizable(false)
                .show_separator_line(false)
                .exact_size(96.0)
                .frame(bar(colors.container).corner_radius(egui::CornerRadius { ne: 24, ..Default::default() }))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(8.0);
                        for (tab, icon, label) in TABS {
                            self.nav_item(ui, tab, icon, label, 84.0);
                            ui.add_space(4.0);
                        }
                    });
                });
        } else {
            egui::Panel::bottom("tabs").show_separator_line(false).frame(bar(colors.container)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let width = ui.available_width() / TABS.len() as f32;
                    for (tab, icon, label) in TABS {
                        self.nav_item(ui, tab, icon, label, width);
                    }
                });
            });
        }

        if self.tab != Tab::Web {
            self.web.hide();
        }
        let margin = if self.tab == Tab::Web { 8 } else { 14 };
        egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(margin)).show(ui, |ui| {
            if let Some(notice) = &self.notice {
                let mut dismissed = false;
                ui.horizontal_wrapped(|ui| {
                    ui.label(ICON_ERROR.rich_text().color(colors.error));
                    ui.add(egui::Label::new(RichText::new(notice).color(colors.error)).wrap());
                    dismissed = ui.small_button("Dismiss").clicked();
                });
                if dismissed {
                    self.notice = None;
                }
            }
            match self.tab {
                Tab::Web => {
                    if let Some(request) = self.web.ui(ui, frame) {
                        self.play(request, 0);
                    }
                }
                Tab::Stream => {
                    let action = column(ui, |ui| self.home.ui(ui, &self.store.data().recents));
                    match action {
                        Some(HomeAction::Play(request, start_ms)) => self.play(request, start_ms),
                        Some(HomeAction::PickLocalFile) => self.pick_local_file(),
                        Some(HomeAction::Remove(url)) => {
                            let _ = self.store.remove_stream(&url);
                        }
                        None => {}
                    }
                }
                Tab::Settings => self.settings_tab(ui),
            }
        });
    }

    fn settings_tab(&mut self, ui: &mut egui::Ui) {
        if self.cache_checked.is_none_or(|at| at.elapsed() > Duration::from_secs(2)) {
            self.cache_bytes = cache_size(&self.paths.stream_cache());
            self.cache_checked = Some(Instant::now());
        }
        let action = column(ui, |ui| settings::ui(ui, self.store.data().theme, self.cache_bytes, &self.logo));
        let saved = match action {
            Some(SettingsAction::Theme(mode)) => {
                theme::apply(ui.ctx(), mode);
                self.store.update(|data| data.theme = mode)
            }
            Some(SettingsAction::PurgeCache) => {
                purge_stale_cache_files(&self.paths.stream_cache());
                self.cache_checked = None;
                Ok(())
            }
            Some(SettingsAction::ClearHistory) => self.store.clear_history(),
            None => Ok(()),
        };
        if let Err(error) = saved {
            self.notice = Some(format!("Could not save settings: {error}"));
        }
    }
}

/// A scrolling column of readable width in the middle of the window.
fn column<R>(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            let width = ui.available_width().min(700.0);
            let side = (ui.available_width() - width) / 2.0;
            ui.horizontal_top(|ui| {
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    content(ui)
                })
                .inner
            })
            .inner
        })
        .inner
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let minimized = ctx.input(|i| i.viewport().minimized).unwrap_or(false);
        if minimized
            && !self.minimized
            && let (Some(player), Some(Playback::Ready(engine))) = (&mut self.player, &mut self.playback)
        {
            player.minimized(engine, &mut self.store);
        }
        self.minimized = minimized;
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if let Some(Playback::Starting(mpv, video, texture)) =
            self.playback.take_if(|p| matches!(p, Playback::Starting(..)))
        {
            let texture = frame.register_native_glow_texture(texture);
            self.playback = Some(Playback::Ready(Engine { mpv, video, texture }));
        }
        let ctx = ui.ctx().clone();
        if let Some(target) = self.incoming.take() {
            match request_for(&target) {
                Some(request) => self.play(request, 0),
                None => self.notice = Some(format!("Not a video link or file: {target}")),
            }
        }
        self.take_drops(&ctx);

        if let (Some(player), Some(Playback::Ready(engine))) = (&mut self.player, &mut self.playback) {
            if !player.ui(ui, engine, &mut self.store, &self.paths) {
                self.player = None;
                ctx.request_repaint();
            }
        } else {
            self.shell(ui, frame);
        }
    }

    fn on_exit(&mut self, gl: Option<&glow::Context>) {
        match &mut self.playback {
            Some(Playback::Ready(engine)) => {
                if let Some(mut player) = self.player.take() {
                    player.close(engine, &mut self.store, &self.ctx);
                }
                engine.video.destroy(gl);
            }
            Some(Playback::Starting(_, video, _)) => video.destroy(gl),
            _ => {}
        }
        self.playback = None;
    }
}

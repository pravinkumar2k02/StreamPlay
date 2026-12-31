//! The "Stream" tab: the address box, header fields and recent streams.

use eframe::egui::{self, Key, RichText, TextEdit, TextureHandle, Vec2, ViewportCommand};
use egui_material_icons::icons::*;
use streamplay_core::request::{DEFAULT_USER_AGENT, StreamRequest, VLC_USER_AGENT, is_http_url};
use streamplay_core::store::RecentStream;
use streamplay_core::text::{extract_first_http_url, format_duration_ms};

use super::theme;

#[derive(Default)]
pub struct Home {
    pub url: String,
    show_headers: bool,
    authorization: String,
    cookie: String,
    referer: String,
    user_agent: Option<String>,
    allow_insecure_tls: bool,
    error: Option<String>,
    awaiting_paste: bool,
}

pub enum HomeAction {
    Play(StreamRequest, u64),
    PickLocalFile,
    Remove(String),
}

impl Home {
    fn submit(&mut self) -> Option<HomeAction> {
        let candidate = extract_first_http_url(&self.url).unwrap_or_else(|| self.url.trim().to_owned());
        if !is_http_url(&candidate) {
            self.error = Some("Enter a valid http:// or https:// download/video URL".into());
            return None;
        }
        self.error = None;
        let typed = |value: &str| Some(value.trim().to_owned()).filter(|v| !v.is_empty());
        let request = StreamRequest {
            url: candidate,
            user_agent: self
                .user_agent
                .as_deref()
                .map(str::trim)
                .filter(|a| !a.is_empty())
                .unwrap_or(DEFAULT_USER_AGENT)
                .to_owned(),
            cookie: typed(&self.cookie),
            authorization: typed(&self.authorization),
            referer: typed(&self.referer),
            allow_insecure_tls: self.allow_insecure_tls,
            ..StreamRequest::default()
        };
        Some(HomeAction::Play(request, 0))
    }

    /// Puts pasted text in the address box when the paste button or a stray Ctrl+V asked for it.
    fn take_paste(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        let pasted = ctx.input_mut(|input| {
            let index = input.events.iter().position(|e| matches!(e, egui::Event::Paste(_)))?;
            if !self.awaiting_paste && typing {
                return None;
            }
            match input.events.remove(index) {
                egui::Event::Paste(text) => Some(text),
                _ => None,
            }
        });
        if let Some(text) = pasted {
            self.awaiting_paste = false;
            let link = extract_first_http_url(&text).unwrap_or_else(|| text.trim().to_owned());
            if !link.is_empty() {
                self.url = link;
                self.error = None;
            }
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, logo: &TextureHandle, recents: &[RecentStream]) -> Option<HomeAction> {
        self.take_paste(ui.ctx());
        let colors = theme::palette(ui.ctx());
        let mut action = None;

        theme::card(ui, colors.surface_variant.gamma_multiply(0.55), |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Image::new(logo).fit_to_exact_size(Vec2::splat(44.0)).corner_radius(12));
                ui.vertical(|ui| {
                    ui.label(RichText::new("Stream Download Endpoints").size(16.0).strong());
                    ui.label(
                        RichText::new("Plays MKV & MP4 directly without downloading, even on no-Range endpoints.")
                            .small()
                            .color(colors.muted),
                    );
                });
            });
            ui.add_space(4.0);

            ui.label(RichText::new("Download or Video URL").small().color(colors.muted));
            ui.horizontal(|ui| {
                ui.label(ICON_LINK.rich_text().size(18.0));
                let buttons = if self.url.is_empty() { 40.0 } else { 80.0 };
                let edit = ui.add(
                    TextEdit::singleline(&mut self.url)
                        .hint_text("https://example.com/api/download?id=movie")
                        .desired_width(ui.available_width() - buttons)
                        .margin(Vec2::new(10.0, 9.0)),
                );
                if edit.changed() {
                    self.error = None;
                }
                if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    action = self.submit();
                }
                if !self.url.is_empty()
                    && theme::icon_button(ui, ICON_CLEAR, 16.0, colors.on_surface, "Clear URL").clicked()
                {
                    self.url.clear();
                    self.error = None;
                }
                if theme::icon_button(ui, ICON_CONTENT_PASTE, 16.0, colors.on_surface, "Paste URL").clicked() {
                    self.awaiting_paste = true;
                    ui.ctx().send_viewport_cmd(ViewportCommand::RequestPaste);
                }
            });
            if let Some(error) = &self.error {
                ui.colored_label(colors.error, error);
            }

            ui.horizontal(|ui| {
                let wide = (ui.available_width() - 150.0).max(150.0);
                if theme::primary_button(ui, Some(ICON_PLAY_ARROW), "Stream Now", Vec2::new(wide, 42.0)).clicked() {
                    action = self.submit();
                }
                if theme::button(ui, Some(ICON_FOLDER_OPEN), "Local File", Vec2::new(140.0, 42.0)).clicked() {
                    action = Some(HomeAction::PickLocalFile);
                }
            });

            let arrow = if self.show_headers { ICON_EXPAND_LESS } else { ICON_EXPAND_MORE };
            let toggle = format!("{}  Headers, Cookies & Auth (Optional)  {}", ICON_TUNE.codepoint, arrow.codepoint);
            if ui.add(egui::Button::new(RichText::new(toggle).color(colors.secondary)).frame(false)).clicked() {
                self.show_headers = !self.show_headers;
            }
            if self.show_headers {
                self.header_fields(ui);
            }
        });

        ui.add_space(6.0);
        theme::title(ui, ICON_HISTORY, colors.primary, "Recent Streams");

        if recents.is_empty() {
            theme::card(ui, colors.surface, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No recent streams yet").strong());
                    ui.label(
                        RichText::new("Paste any download link above, drop a video file on this window, or use Web Catcher to click a download button and stream directly.")
                            .small()
                            .color(colors.muted),
                    );
                });
            });
        }
        for item in recents {
            if let Some(chosen) = recent_card(ui, item) {
                action = Some(chosen);
            }
        }
        action
    }

    fn header_fields(&mut self, ui: &mut egui::Ui) {
        let colors = theme::palette(ui.ctx());
        let field = |ui: &mut egui::Ui, name: &str, value: &mut String| {
            ui.label(RichText::new(name).small().color(colors.muted));
            ui.add(TextEdit::singleline(value).desired_width(f32::INFINITY).margin(Vec2::new(10.0, 7.0)));
        };
        field(ui, "Authorization (e.g. Bearer ...)", &mut self.authorization);
        field(ui, "Cookie", &mut self.cookie);
        field(ui, "Referer", &mut self.referer);
        field(ui, "User-Agent", self.user_agent.get_or_insert_with(|| DEFAULT_USER_AGENT.into()));
        ui.horizontal(|ui| {
            if ui.button("Chrome UA").clicked() {
                self.user_agent = Some(DEFAULT_USER_AGENT.into());
            }
            if ui.button("VLC UA").clicked() {
                self.user_agent = Some(VLC_USER_AGENT.into());
            }
        });
        ui.horizontal(|ui| {
            theme::switch(ui, &mut self.allow_insecure_tls);
            ui.vertical(|ui| {
                ui.label("Allow self-signed HTTPS");
                ui.label(RichText::new("Enable only for trusted LAN / home servers").small().color(colors.muted));
            });
        });
    }
}

fn recent_card(ui: &mut egui::Ui, item: &RecentStream) -> Option<HomeAction> {
    let colors = theme::palette(ui.ctx());
    let mut action = None;
    let resume = || HomeAction::Play(item.request.clone(), item.last_position_ms);

    let card = ui.scope_builder(egui::UiBuilder::new().id_salt(&item.request.url).sense(egui::Sense::click()), |ui| {
        theme::card(ui, colors.surface, |ui| {
            ui.horizontal(|ui| {
                egui::Frame::new()
                    .fill(colors.secondary_container)
                    .corner_radius(8)
                    .inner_margin(egui::Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(&item.container_label).small().strong().color(colors.on_secondary_container),
                        );
                    });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::icon_button(ui, ICON_DELETE, 18.0, colors.muted, "Remove").clicked() {
                        action = Some(HomeAction::Remove(item.request.url.clone()));
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(&item.display_title).strong()).truncate());
                    });
                });
            });
            ui.add(
                egui::Label::new(RichText::new(&item.request.url).monospace().small().color(colors.muted)).truncate(),
            );

            if item.last_position_ms > 2_000 && item.duration_ms > 0 {
                let fraction = (item.last_position_ms as f32 / item.duration_ms as f32).clamp(0.0, 1.0);
                ui.add(egui::ProgressBar::new(fraction).desired_height(4.0).fill(colors.primary));
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} / {}",
                            format_duration_ms(item.last_position_ms),
                            format_duration_ms(item.duration_ms)
                        ))
                        .small()
                        .color(colors.muted),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::primary_button(ui, None, "Resume", Vec2::ZERO).clicked() {
                            action = Some(resume());
                        }
                        if ui.button("Start Over").clicked() {
                            action = Some(HomeAction::Play(item.request.clone(), 0));
                        }
                    });
                });
            }
        });
    });
    if card.response.clicked() && action.is_none() {
        action = Some(resume());
    }
    action
}

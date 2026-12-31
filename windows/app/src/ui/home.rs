//! The "Stream" tab: the address box, header fields and recent streams.

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Id, Key, Layout, RichText, Sense, Stroke, StrokeKind, TextFormat, Vec2,
    ViewportCommand, text::LayoutJob,
};
use egui_material_icons::MaterialIcon;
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

/// The large two-line promise at the top, the second half in the logo's colours.
fn hero(ui: &mut egui::Ui, one_line: bool) {
    let colors = theme::of(ui);
    let font = FontId::new(if one_line { 34.0 } else { 30.0 }, theme::extrabold());
    let lead = if one_line { "Play any " } else { "Play any\n" };
    let mut job = LayoutJob::default();
    job.append(lead, 0.0, TextFormat::simple(font.clone(), colors.on_surface));
    theme::gradient_text(&mut job, "download link", &font);
    job.wrap.max_width = ui.available_width();
    ui.label(job);
    ui.label(RichText::new("MKV and MP4 start right away. Nothing stays on your PC.").color(colors.muted));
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

    pub fn ui(&mut self, ui: &mut egui::Ui, recents: &[RecentStream]) -> Option<HomeAction> {
        self.take_paste(ui.ctx());
        let colors = theme::of(ui);
        let wide = ui.available_width() >= 560.0;
        let mut action = None;

        hero(ui, wide);
        ui.add_space(8.0);
        theme::card(ui, |ui| self.link_card(ui, wide, &mut action));

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(theme::heading("Recent streams", 17.0));
            if !recents.is_empty() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(recents.len().to_string()).color(colors.muted));
                });
            }
        });

        if recents.is_empty() {
            theme::card(ui, |ui| {
                ui.label(RichText::new("Nothing here yet").family(theme::semibold()));
                hint(ui, ICON_LINK, "Paste any download link above");
                hint(ui, ICON_FILE_OPEN, "Drop a video or subtitle file on this window");
                hint(ui, ICON_TRAVEL_EXPLORE, "Click a download button in Web Catcher");
            });
        }
        for item in recents {
            if let Some(chosen) = recent_card(ui, item) {
                action = Some(chosen);
            }
        }
        action
    }

    fn link_card(&mut self, ui: &mut egui::Ui, wide: bool, action: &mut Option<HomeAction>) {
        let colors = theme::of(ui);
        ui.label(RichText::new("Download or video URL").small().color(colors.muted));
        let id = Id::unique("url-box");
        theme::well(ui, id, 18, |ui| {
            ui.label(ICON_LINK.rich_text().size(20.0).color(colors.primary));
            let buttons = if self.url.is_empty() { 40.0 } else { 80.0 };
            let edit = ui.add(
                theme::text_box(&mut self.url, id)
                    .hint_text("https://example.com/download?id=movie")
                    .desired_width(ui.available_width() - buttons),
            );
            if edit.changed() {
                self.error = None;
            }
            if edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                *action = self.submit();
            }
            if !self.url.is_empty() && theme::icon_button(ui, ICON_CLOSE, 16.0, colors.muted, "Clear URL").clicked() {
                self.url.clear();
                self.error = None;
            }
            if theme::icon_button(ui, ICON_CONTENT_PASTE, 16.0, colors.muted, "Paste URL").clicked() {
                self.awaiting_paste = true;
                ui.ctx().send_viewport_cmd(ViewportCommand::RequestPaste);
            }
        });
        if let Some(error) = &self.error {
            ui.colored_label(colors.error, error);
        }
        ui.add_space(2.0);

        let arrow = if self.show_headers { ICON_EXPAND_LESS } else { ICON_EXPAND_MORE };
        let headers = format!("Headers  {}", arrow.codepoint);
        let mut stream = |ui: &mut egui::Ui, home: &mut Self, width: f32| {
            if theme::primary_button(ui, Some(ICON_PLAY_ARROW), "Stream now", Vec2::new(width, 46.0)).clicked() {
                *action = home.submit();
            }
        };
        let mut pick = false;
        let mut others = |ui: &mut egui::Ui, home: &mut Self, file: f32, toggle: f32| {
            pick |= theme::button(ui, Some(ICON_FOLDER_OPEN), "Local file", Vec2::new(file, 46.0)).clicked();
            if theme::button(ui, Some(ICON_TUNE), &headers, Vec2::new(toggle, 46.0)).clicked() {
                home.show_headers = !home.show_headers;
            }
        };
        if wide {
            ui.horizontal(|ui| {
                let rest = ui.available_width() - 2.0 * (140.0 + ui.spacing().item_spacing.x);
                stream(ui, self, rest);
                others(ui, self, 140.0, 140.0);
            });
        } else {
            stream(ui, self, ui.available_width());
            ui.horizontal(|ui| {
                let half = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
                others(ui, self, half, half);
            });
        }
        if pick {
            *action = Some(HomeAction::PickLocalFile);
        }
        if self.show_headers {
            self.header_fields(ui);
        }
    }

    fn header_fields(&mut self, ui: &mut egui::Ui) {
        let colors = theme::of(ui);
        ui.add_space(4.0);
        ui.label(
            RichText::new("Headers, cookies and sign-in (optional)").family(theme::semibold()).color(colors.secondary),
        );
        let field = |ui: &mut egui::Ui, name: &str, value: &mut String| {
            ui.label(RichText::new(name).small().color(colors.muted));
            let id = Id::unique(("header-box", name));
            theme::well(ui, id, 14, |ui| {
                ui.add(theme::text_box(value, id).desired_width(f32::INFINITY));
            });
        };
        field(ui, "Authorization (e.g. Bearer ...)", &mut self.authorization);
        field(ui, "Cookie", &mut self.cookie);
        field(ui, "Referer", &mut self.referer);
        field(ui, "User-Agent", self.user_agent.get_or_insert_with(|| DEFAULT_USER_AGENT.into()));
        ui.horizontal(|ui| {
            if theme::text_button(ui, "Chrome UA").clicked() {
                self.user_agent = Some(DEFAULT_USER_AGENT.into());
            }
            if theme::text_button(ui, "VLC UA").clicked() {
                self.user_agent = Some(VLC_USER_AGENT.into());
            }
        });
        ui.horizontal(|ui| {
            theme::switch(ui, &mut self.allow_insecure_tls);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label("Allow self-signed HTTPS");
                ui.label(RichText::new("Enable only for trusted LAN / home servers").small().color(colors.muted));
            });
        });
    }
}

fn hint(ui: &mut egui::Ui, icon: MaterialIcon, text: &str) {
    let colors = theme::of(ui);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 17.0, colors.secondary_container);
        let font = FontId::new(18.0, icon.font_family());
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon.codepoint, font, colors.on_secondary_container);
        ui.add_space(4.0);
        ui.add(egui::Label::new(text).wrap());
    });
}

/// The square at the start of a recent stream, coloured by its address so it stays the same.
fn tile(ui: &mut egui::Ui, url: &str, format: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::hover());
    let index = url.bytes().fold(0usize, |hash, byte| hash.wrapping_mul(31).wrapping_add(byte.into()));
    theme::gradient_rect(ui.painter(), rect, 15, theme::Gradient::Tile(index % theme::TILE_COUNT));
    let icon = FontId::new(22.0, ICON_PLAY_ARROW.font_family());
    let middle = rect.center();
    ui.painter().text(
        middle - Vec2::new(0.0, 7.0),
        Align2::CENTER_CENTER,
        ICON_PLAY_ARROW.codepoint,
        icon,
        Color32::WHITE,
    );
    let name: String = format.chars().take(7).collect();
    let font = FontId::new(10.0, theme::bold());
    ui.painter().text(middle + Vec2::new(0.0, 13.0), Align2::CENTER_CENTER, name, font, Color32::WHITE);
}

fn recent_card(ui: &mut egui::Ui, item: &RecentStream) -> Option<HomeAction> {
    let colors = theme::of(ui);
    let mut action = None;
    let resume = || HomeAction::Play(item.request.clone(), item.last_position_ms);

    let card = ui.scope_builder(egui::UiBuilder::new().id_salt(&item.request.url).sense(Sense::click()), |ui| {
        theme::card(ui, |ui| {
            ui.horizontal(|ui| {
                tile(ui, &item.request.url, &item.container_label);
                ui.add_space(4.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::icon_button(ui, ICON_DELETE, 19.0, colors.muted, "Remove").clicked() {
                        action = Some(HomeAction::Remove(item.request.url.clone()));
                    }
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.add_space(6.0);
                        let name = RichText::new(&item.display_title).family(theme::semibold()).size(15.0);
                        ui.add(egui::Label::new(name).truncate());
                        let address = RichText::new(&item.request.url).small().color(colors.muted);
                        ui.add(egui::Label::new(address).truncate());
                    });
                });
            });

            if item.last_position_ms > 2_000 && item.duration_ms > 0 {
                let fraction = (item.last_position_ms as f32 / item.duration_ms as f32).clamp(0.0, 1.0);
                let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 5.0), Sense::hover());
                theme::draw_track(ui.painter(), bar, fraction, 0.0, ui.visuals().dark_mode);
                ui.horizontal(|ui| {
                    ui.set_height(34.0);
                    let watched = format!(
                        "{} / {}",
                        format_duration_ms(item.last_position_ms),
                        format_duration_ms(item.duration_ms)
                    );
                    ui.label(RichText::new(watched).small().color(colors.muted));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::primary_button(ui, None, "Resume", Vec2::new(100.0, 34.0)).clicked() {
                            action = Some(resume());
                        }
                        if theme::text_button(ui, "Start over").clicked() {
                            action = Some(HomeAction::Play(item.request.clone(), 0));
                        }
                    });
                });
            }
        });
    });
    let response = card.response;
    if response.hovered() || response.has_focus() {
        let ring = if response.has_focus() { colors.primary } else { colors.outline };
        ui.painter().rect_stroke(response.rect, 22, Stroke::new(1.0, ring), StrokeKind::Inside);
    }
    if response.clicked() && action.is_none() {
        action = Some(resume());
    }
    action
}

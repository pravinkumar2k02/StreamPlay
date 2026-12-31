//! What sits on the video: mouse and keyboard, the controls, the indicators and the error screen.

use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, FontId, Id, Key, Layout, Margin, Modifiers, Rect, Response, RichText,
    Role, Sense, Shape, Stroke, Vec2, WidgetInfo,
};
use egui_material_icons::MaterialIcon;
use egui_material_icons::icons::*;
use streamplay_core::store::{Store, SubtitleSettings};
use streamplay_core::text::{format_bytes, format_duration_ms};

use super::{Dialog, Drag, DragAxis, Engine, External, Hud, Player, Stage};
use crate::platform::Paths;
use crate::ui::theme;

/// What a button asked for, carried out once the drawing is done.
#[derive(Default)]
pub(super) struct Requests {
    pub back: bool,
    pub retry: bool,
    pub external: Option<External>,
    pub pick_subtitle: bool,
}

const CONTROLS_TIMEOUT: Duration = Duration::from_secs(4);
const CLICK_DELAY: Duration = Duration::from_millis(300);
const SCRUB_SECONDS: f64 = 90.0;
const TOOLBAR_HEIGHT: f32 = 50.0;
/// Mute and the volume bar.
const VOLUME_WIDTH: f32 = 164.0;

fn time(seconds: f64) -> String {
    format_duration_ms((seconds.max(0.0) * 1000.0) as u64)
}

fn shade() -> egui::Frame {
    egui::Frame::new()
        .fill(Color32::from_black_alpha(180))
        .corner_radius(20)
        .inner_margin(egui::Margin::symmetric(16, 10))
}

/// A see-through round button that stays readable over any picture.
fn round_button(ui: &mut egui::Ui, icon: MaterialIcon, diameter: f32, tip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, tip));
    let alpha = if response.hovered() { 180 } else { 105 };
    let ring = if response.has_focus() { 230 } else { 45 };
    ui.painter().circle(
        rect.center(),
        diameter / 2.0,
        Color32::from_black_alpha(alpha),
        Stroke::new(1.0, Color32::from_white_alpha(ring)),
    );
    let font = FontId::new(diameter * 0.55, icon.font_family());
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon.codepoint, font, Color32::WHITE);
    response.on_hover_text(tip)
}

/// The big play / pause button, filled with the brand gradient.
fn play_button(ui: &mut egui::Ui, icon: MaterialIcon, diameter: f32, tip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, tip));
    theme::gradient_rect(ui.painter(), rect, (diameter / 2.0) as u8, theme::Gradient::Badge);
    if response.hovered() || response.has_focus() {
        ui.painter().circle_filled(rect.center(), diameter / 2.0, Color32::from_white_alpha(30));
    }
    let font = FontId::new(diameter * 0.55, icon.font_family());
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon.codepoint, font, Color32::WHITE);
    response.on_hover_text(tip)
}

fn tool(ui: &mut egui::Ui, icon: MaterialIcon, tip: &str) -> bool {
    theme::icon_button(ui, icon, 20.0, Color32::WHITE, tip).clicked()
}

/// A toolbar entry: the icon over its name.
fn action(ui: &mut egui::Ui, icon: MaterialIcon, name: &str, tip: &str, width: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, TOOLBAR_HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect.shrink(1.0), 14, Color32::from_white_alpha(28));
    }
    let font = FontId::new(21.0, icon.font_family());
    let upper = rect.center() - Vec2::new(0.0, 8.0);
    ui.painter().text(upper, Align2::CENTER_CENTER, icon.codepoint, font, Color32::WHITE);
    let font = FontId::new(11.0, theme::semibold());
    let lower = rect.center() + Vec2::new(0.0, 14.0);
    ui.painter().text(lower, Align2::CENTER_CENTER, name, font, Color32::from_gray(225));
    response.on_hover_text(tip).clicked()
}

/// A layer above the video that only takes the clicks on its own widgets.
fn layer(id: &str, align: Align2, offset: Vec2) -> egui::Area {
    egui::Area::new(Id::unique(id)).anchor(align, offset).order(egui::Order::Middle)
}

/// Controls are drawn over the picture, so they are dark whatever the theme.
fn darken(ui: &mut egui::Ui) {
    let dark = ui.ctx().style_of(egui::Theme::Dark);
    ui.style_mut().visuals = dark.visuals.clone();
    ui.style_mut().visuals.override_text_color = Some(Color32::WHITE);
}

impl Player {
    pub(super) fn draw_overlay(
        &mut self,
        ui: &mut egui::Ui,
        engine: &mut Engine,
        store: &mut Store,
        paths: &Paths,
        area: Rect,
    ) -> bool {
        let ctx = ui.ctx().clone();
        let mut requests = Requests::default();
        self.keyboard(&ctx, engine, &mut requests);
        self.controls_height = 0.0;

        if let Stage::Failed(message) = &self.stage {
            let message = message.clone();
            self.error_screen(&ctx, &message, &mut requests);
        } else if self.placing_subtitles {
            self.place_subtitles(ui, area);
        } else {
            self.gestures(ui, engine, area);
            self.indicators(&ctx, engine);
            if self.locked {
                self.lock_overlay(&ctx);
            } else if self.mini.is_some() {
                self.mini_controls(&ctx, engine, area);
            } else {
                self.controls(&ctx, engine, area, &mut requests);
            }
            self.hud_overlay(&ctx);
        }
        self.dialogs(&ctx, engine, &mut requests);

        if requests.pick_subtitle {
            self.pick_subtitle(&engine.mpv);
        }
        if let Some(choice) = requests.external {
            self.open_external(engine, paths, &ctx, choice);
        }
        if requests.retry {
            self.retry(engine, &ctx);
        }
        if requests.back {
            self.close(engine, store, &ctx);
            return false;
        }
        true
    }

    fn gestures(&mut self, ui: &mut egui::Ui, engine: &Engine, area: Rect) {
        let ctx = ui.ctx().clone();
        let mpv = &engine.mpv;
        let response = ui.interact(area, Id::unique("player-video"), Sense::click_and_drag());

        if self.locked {
            if response.clicked() {
                self.unlock_until = Some(Instant::now() + Duration::from_millis(2500));
            }
            return;
        }

        if ctx.input(|i| i.pointer.delta() != Vec2::ZERO) && response.hovered() {
            self.wake_controls();
        }

        let position = response.interact_pointer_pos();
        let side = position.map(|p| (p.x - area.left()) / area.width().max(1.0));
        if response.double_clicked() {
            self.pending_click = None;
            match side {
                Some(x) if x < 0.4 => self.skip_side(mpv, false),
                Some(x) if x > 0.6 => self.skip_side(mpv, true),
                _ => {
                    let on = !self.fullscreen;
                    self.set_mini(&ctx, false);
                    self.set_fullscreen(&ctx, on);
                }
            }
        } else if response.clicked() {
            // Further quick clicks on a side that is already skipping add to it.
            let adding = self.skip.as_ref().filter(|s| s.until > Instant::now()).map(|s| s.forward);
            match (adding, side) {
                (Some(false), Some(x)) if x < 0.4 => self.skip_side(mpv, false),
                (Some(true), Some(x)) if x > 0.6 => self.skip_side(mpv, true),
                _ => self.pending_click = Some(Instant::now()),
            }
        }
        if let Some(at) = self.pending_click {
            if at.elapsed() >= CLICK_DELAY {
                self.pending_click = None;
                self.controls_visible = !self.controls_visible;
                self.last_activity = Instant::now();
            } else {
                ctx.request_repaint_after(CLICK_DELAY - at.elapsed());
            }
        }

        if response.drag_started() {
            let origin = ctx.input(|i| i.pointer.press_origin()).unwrap_or(area.center());
            self.drag = Some(Drag {
                axis: DragAxis::Undecided,
                left_half: origin.x < area.center().x,
                total: Vec2::ZERO,
                start_time: mpv.state.time,
                target: mpv.state.time,
                start_volume: self.volume,
                start_brightness: self.brightness,
            });
        }
        if response.dragged()
            && let Some(mut drag) = self.drag.take()
        {
            drag.total = response.total_drag_delta().unwrap_or(drag.total);
            if drag.axis == DragAxis::Undecided && drag.total.length() > 14.0 {
                drag.axis = if drag.total.x.abs() > drag.total.y.abs() {
                    DragAxis::Seek
                } else if drag.left_half {
                    DragAxis::Brightness
                } else {
                    DragAxis::Volume
                };
            }
            let up = -drag.total.y / area.height().max(1.0) * 100.0;
            match drag.axis {
                DragAxis::Seek if mpv.state.duration > 0.0 => {
                    let moved = f64::from(drag.total.x / area.width().max(1.0)) * SCRUB_SECONDS;
                    drag.target = (drag.start_time + moved).clamp(0.0, mpv.state.duration);
                    let step = (drag.target - drag.start_time).round() as i64;
                    self.show(Hud::Seek(format!("{}  ({step:+}s)", time(drag.target))));
                }
                DragAxis::Brightness => self.set_brightness(mpv, drag.start_brightness + up),
                DragAxis::Volume => self.set_volume(mpv, drag.start_volume + up),
                _ => {}
            }
            self.drag = Some(drag);
        }
        if response.drag_stopped()
            && let Some(drag) = self.drag.take()
            && drag.axis == DragAxis::Seek
            && mpv.state.duration > 0.0
        {
            self.seek_to(mpv, drag.target, true);
        }

        if response.hovered() {
            let scroll = ctx.input(|i| i.smooth_scroll_delta().y);
            if scroll != 0.0 {
                self.set_volume(mpv, self.volume + scroll / 8.0);
            }
        }
    }

    fn keyboard(&mut self, ctx: &egui::Context, engine: &Engine, requests: &mut Requests) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let mpv = &engine.mpv;
        let pressed = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));

        if pressed(Key::Escape) {
            if self.dialog.is_some() {
                self.dialog = None;
            } else if self.placing_subtitles {
                self.placing_subtitles = false;
            } else if self.fullscreen {
                self.set_fullscreen(ctx, false);
            } else if self.mini.is_some() {
                self.set_mini(ctx, false);
            } else if !self.locked {
                requests.back = true;
            }
            return;
        }
        if pressed(Key::L) {
            self.locked = !self.locked;
            self.unlock_until = self.locked.then(|| Instant::now() + Duration::from_millis(2500));
            self.wake_controls();
        }
        if self.locked || self.dialog.is_some() {
            return;
        }

        if pressed(Key::Space) | pressed(Key::K) {
            self.toggle_play(mpv);
        }
        if pressed(Key::ArrowLeft) {
            self.skip_by(mpv, -10);
            self.wake_controls();
        }
        if pressed(Key::ArrowRight) {
            self.skip_by(mpv, 10);
            self.wake_controls();
        }
        if pressed(Key::ArrowUp) {
            self.set_volume(mpv, self.volume + 5.0);
        }
        if pressed(Key::ArrowDown) {
            self.set_volume(mpv, self.volume - 5.0);
        }
        if pressed(Key::M) {
            self.toggle_mute(engine);
        }
        if pressed(Key::F) | pressed(Key::F11) {
            let on = !self.fullscreen;
            self.set_mini(ctx, false);
            self.set_fullscreen(ctx, on);
        }
        if pressed(Key::P) {
            let on = self.mini.is_none();
            self.set_mini(ctx, on);
        }
        if pressed(Key::R) {
            self.rotate(mpv);
        }
        if pressed(Key::OpenBracket) {
            self.step_speed(mpv, false);
        }
        if pressed(Key::CloseBracket) {
            self.step_speed(mpv, true);
        }
        for (key, dialog) in [
            (Key::A, Dialog::Audio),
            (Key::S, Dialog::Subtitles),
            (Key::V, Dialog::SubtitleSettings),
            (Key::Z, Dialog::Aspect),
            (Key::I, Dialog::Info),
        ] {
            if pressed(key) && self.mini.is_none() {
                self.dialog = Some(dialog);
            }
        }
        if pressed(Key::Backspace) {
            requests.back = true;
        }
    }

    pub(super) fn toggle_mute(&mut self, engine: &Engine) {
        self.muted = !self.muted;
        engine.mpv.set_flag("mute", self.muted);
        let volume = if self.muted { 0 } else { self.volume.round() as u8 };
        self.show(Hud::Volume(volume));
    }

    /// The spinner and what it is waiting for.
    fn indicators(&mut self, ctx: &egui::Context, engine: &Engine) {
        let state = &engine.mpv.state;
        let message = match &self.stage {
            Stage::Probing(_) => Some("Probing download endpoint...".to_owned()),
            Stage::Playing if !state.loaded => Some("Buffering stream...".to_owned()),
            Stage::Playing if state.paused_for_cache || state.seeking => Some(if self.buffering_forward {
                "Buffering forward...".to_owned()
            } else if self.session.is_some() {
                let stats = self.stats();
                format!(
                    "Streaming buffer ({} \u{2022} {}/s)",
                    format_bytes(stats.buffered_bytes),
                    format_bytes(stats.speed_bytes_per_sec)
                )
            } else {
                "Buffering stream...".to_owned()
            }),
            _ => None,
        };
        let Some(message) = message else { return };
        layer("player-busy", Align2::CENTER_CENTER, Vec2::new(0.0, 74.0)).interactable(false).show(ctx, |ui| {
            darken(ui);
            shade().corner_radius(12).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(18.0).color(theme::DARK.primary));
                    ui.label(message);
                });
            });
        });
    }

    fn controls_shown(&mut self, ctx: &egui::Context, engine: &Engine) -> bool {
        let playing = engine.mpv.state.loaded && !engine.mpv.state.paused;
        let busy =
            self.dialog.is_some() || self.drag.is_some() || self.seek_bar.is_some() || self.pointer_over_controls;
        if !playing || busy {
            self.last_activity = Instant::now();
            if !engine.mpv.state.loaded || engine.mpv.state.paused {
                self.controls_visible |= busy;
            }
        } else if self.last_activity.elapsed() >= CONTROLS_TIMEOUT {
            self.controls_visible = false;
        }
        if !self.controls_visible && playing {
            ctx.set_cursor_icon(CursorIcon::None);
        }
        self.controls_visible
    }

    fn controls(&mut self, ctx: &egui::Context, engine: &Engine, area: Rect, requests: &mut Requests) {
        if !self.controls_shown(ctx, engine) {
            self.pointer_over_controls = false;
            return;
        }
        let mpv = &engine.mpv;
        let width = area.width();
        let compact = width < 560.0;
        let pointer = ctx.input(|i| i.pointer.hover_pos());
        let mut over = false;

        let top = layer("player-top", Align2::LEFT_TOP, Vec2::ZERO).show(ctx, |ui| {
            darken(ui);
            let fade = ui.painter().add(Shape::Noop);
            let margin = Margin { left: 12, right: 12, top: 10, bottom: 26 };
            let bar = egui::Frame::new().inner_margin(margin).show(ui, |ui| {
                ui.set_width(width - 24.0);
                let buttons = |player: &mut Self, ui: &mut egui::Ui| {
                    // Right to left, so the lock ends up last in reading order.
                    if tool(ui, ICON_LOCK, "Lock controls (L)") {
                        player.locked = true;
                        player.unlock_until = Some(Instant::now() + Duration::from_millis(2500));
                    }
                    let (icon, tip) = if player.fullscreen {
                        (ICON_FULLSCREEN_EXIT, "Leave full screen (F)")
                    } else {
                        (ICON_FULLSCREEN, "Full screen (F)")
                    };
                    if tool(ui, icon, tip) {
                        let on = !player.fullscreen;
                        player.set_fullscreen(ui.ctx(), on);
                    }
                    if tool(ui, ICON_PICTURE_IN_PICTURE_ALT, "Picture in picture: small window on top (P)") {
                        player.set_mini(ui.ctx(), true);
                    }
                    if tool(ui, ICON_OPEN_IN_NEW, "Open in another player") {
                        player.dialog = Some(Dialog::OpenExternal);
                    }
                    if tool(ui, ICON_INFO, "Stream information (I)") {
                        player.dialog = Some(Dialog::Info);
                    }
                };
                ui.horizontal(|ui| {
                    if tool(ui, ICON_ARROW_BACK, "Back (Esc)") {
                        requests.back = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !compact {
                            buttons(self, ui);
                        }
                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            let title = RichText::new(self.title()).family(theme::semibold()).size(15.0);
                            ui.add(egui::Label::new(title).truncate());
                            ui.add(
                                egui::Label::new(
                                    RichText::new(self.subtitle_line()).small().color(Color32::from_gray(195)),
                                )
                                .truncate(),
                            );
                        });
                    });
                });
                if compact {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| buttons(self, ui));
                }
            });
            let fill = theme::scrim(bar.response.rect, Color32::from_black_alpha(215), Color32::TRANSPARENT);
            ui.painter().set(fade, fill);
        });
        over |= pointer.is_some_and(|p| top.response.rect.contains(p));

        layer("player-centre", Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            ui.horizontal(|ui| {
                // Set first, so the smaller buttons are centred on the big one.
                ui.set_height(76.0);
                ui.spacing_mut().item_spacing.x = if compact { 24.0 } else { 40.0 };
                if round_button(ui, ICON_REPLAY_10, 54.0, "Back 10 seconds").clicked() {
                    self.skip_by(mpv, -10);
                }
                let waiting = !matches!(self.stage, Stage::Playing) || !mpv.state.loaded;
                let icon = if mpv.state.paused || mpv.state.eof_reached { ICON_PLAY_ARROW } else { ICON_PAUSE };
                let button = play_button(ui, icon, 76.0, "Play or pause (Space)");
                if waiting {
                    egui::Spinner::new().color(theme::DARK.primary).paint_at(ui, button.rect.expand(5.0));
                }
                if button.clicked() {
                    self.toggle_play(mpv);
                }
                if round_button(ui, ICON_FORWARD_10, 54.0, "Forward 10 seconds").clicked() {
                    self.skip_by(mpv, 10);
                }
            });
        });

        let bottom = layer("player-bottom", Align2::LEFT_BOTTOM, Vec2::ZERO).show(ctx, |ui| {
            darken(ui);
            let fade = ui.painter().add(Shape::Noop);
            let margin = Margin { left: 14, right: 14, top: 22, bottom: 12 };
            let panel = egui::Frame::new().inner_margin(margin).show(ui, |ui| {
                ui.set_width(width - 28.0);
                self.seek_row(ui, engine);
                self.toolbar(ui, engine);
            });
            let fill = theme::scrim(panel.response.rect, Color32::TRANSPARENT, Color32::from_black_alpha(230));
            ui.painter().set(fade, fill);
        });
        over |= pointer.is_some_and(|p| bottom.response.rect.contains(p));
        // The top of the fade is clear enough for text to show through.
        self.controls_height = bottom.response.rect.height() - 12.0;
        self.pointer_over_controls = over;
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, engine: &Engine) {
        let mpv = &engine.mpv;
        let full = ui.available_width();
        let one_row = full >= 6.0 * 66.0 + VOLUME_WIDTH + 12.0;
        let room = if one_row { full - VOLUME_WIDTH - 12.0 } else { full - 12.0 };
        let item = (room / 6.0).floor().min(84.0);
        let used = 6.0 * item + 12.0 + if one_row { VOLUME_WIDTH } else { 0.0 };
        ui.horizontal(|ui| {
            ui.add_space(((full - used) / 2.0).max(0.0));
            let holder = egui::Frame::new()
                .fill(Color32::from_white_alpha(22))
                .corner_radius(20)
                .inner_margin(Margin::symmetric(6, 3));
            holder.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_height(TOOLBAR_HEIGHT);
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if action(ui, ICON_AUDIOTRACK, "Audio", "Audio track and decoder (A)", item) {
                        self.dialog = Some(Dialog::Audio);
                    }
                    if action(ui, ICON_SUBTITLES, "Subtitles", "Subtitle track (S)", item) {
                        self.dialog = Some(Dialog::Subtitles);
                    }
                    if action(ui, ICON_TUNE, "Sub style", "Subtitle size, place and colours (V)", item) {
                        self.dialog = Some(Dialog::SubtitleSettings);
                    }
                    if action(ui, ICON_ASPECT_RATIO, self.aspect.short_label(), "Aspect ratio (Z)", item) {
                        self.dialog = Some(Dialog::Aspect);
                    }
                    if action(ui, ICON_SPEED, &format!("{}x", self.speed), "Playback speed ([ and ])", item) {
                        self.dialog = Some(Dialog::Speed);
                    }
                    if action(ui, ICON_SCREEN_ROTATION, "Rotate", "Turn the picture (R)", item) {
                        self.rotate(mpv);
                    }
                    if one_row {
                        ui.add_space(8.0);
                        self.volume_control(ui, engine);
                    }
                });
            });
        });
        if !one_row {
            ui.horizontal(|ui| {
                ui.set_height(32.0);
                ui.add_space(((full - VOLUME_WIDTH) / 2.0).max(0.0));
                self.volume_control(ui, engine);
            });
        }
    }

    fn volume_control(&mut self, ui: &mut egui::Ui, engine: &Engine) {
        let icon = if self.muted || self.volume <= 0.0 { ICON_VOLUME_OFF } else { ICON_VOLUME_UP };
        if tool(ui, icon, "Mute (M)") {
            self.toggle_mute(engine);
        }
        ui.add_space(2.0);
        let (_, at) = theme::track(ui, 112.0, self.volume / 100.0, 0.0, "Volume");
        if let Some(at) = at
            && (at * 100.0 - self.volume).abs() >= 0.5
        {
            self.set_volume(&engine.mpv, at * 100.0);
        }
    }

    fn subtitle_line(&self) -> String {
        if self.session.is_none() {
            return "Local Playback".into();
        }
        let stats = self.stats();
        // mpv fetches a playlist's segments itself, so there is no speed to show for those.
        if stats.format.is_adaptive_manifest() {
            return format!("{} \u{2022} Adaptive", stats.format.label());
        }
        let mode = if stats.supports_range { "Stream 206" } else { "Live Buffer 200" };
        format!("{} \u{2022} {mode} \u{2022} {}/s", stats.format.label(), format_bytes(stats.speed_bytes_per_sec))
    }

    fn seek_row(&mut self, ui: &mut egui::Ui, engine: &Engine) {
        let mpv = &engine.mpv;
        let duration = mpv.state.duration;
        let shown = self.seek_bar.unwrap_or_else(|| self.position(mpv));
        ui.horizontal(|ui| {
            ui.set_height(24.0);
            ui.label(RichText::new(time(shown)).monospace());
            let total = if duration > 0.0 { time(duration) } else { "--:--".into() };
            // Room for the total after the bar.
            let text_width = 8.0 * total.len() as f32 + 16.0;
            let width = (ui.available_width() - text_width).max(60.0);
            let part = |seconds: f64| if duration > 0.0 { (seconds / duration) as f32 } else { 0.0 };
            // A local file is all there already, so only a stream shows how far it has got.
            let buffered = if self.session.is_some() { part(mpv.state.cache_time) } else { 0.0 };
            let (bar, at) =
                ui.add_enabled_ui(duration > 0.0, |ui| theme::track(ui, width, part(shown), buffered, "Seek")).inner;
            if let Some(at) = at {
                let value = f64::from(at) * duration;
                let moved_far = (value - self.seek_bar.unwrap_or(mpv.state.time)).abs() > 1.0;
                self.seek_bar = Some(value);
                // Scrubbing through a stream that cannot seek would only download it all.
                if bar.dragged() && moved_far && self.supports_range() {
                    self.seek_to(mpv, value, false);
                }
            }
            if let Some(target) = self.seek_bar
                && !bar.dragged()
            {
                self.seek_to(mpv, target, true);
                self.seek_bar = None;
                self.last_activity = Instant::now();
            }
            ui.label(RichText::new(total).monospace());
        });
    }

    fn mini_controls(&mut self, ctx: &egui::Context, engine: &Engine, area: Rect) {
        self.pointer_over_controls = false;
        if !ctx.input(|i| i.pointer.hover_pos().is_some_and(|p| area.contains(p))) && !engine.mpv.state.paused {
            return;
        }
        self.controls_height = 50.0;
        let mpv = &engine.mpv;
        layer("player-mini", Align2::CENTER_BOTTOM, Vec2::new(0.0, -8.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(42.0);
                if round_button(ui, ICON_REPLAY_10, 34.0, "Back 10 seconds").clicked() {
                    self.skip_by(mpv, -10);
                }
                let icon = if mpv.state.paused { ICON_PLAY_ARROW } else { ICON_PAUSE };
                if play_button(ui, icon, 42.0, "Play or pause").clicked() {
                    self.toggle_play(mpv);
                }
                if round_button(ui, ICON_FORWARD_10, 34.0, "Forward 10 seconds").clicked() {
                    self.skip_by(mpv, 10);
                }
                if round_button(ui, ICON_OPEN_IN_FULL, 34.0, "Back to the full window (P)").clicked() {
                    self.set_mini(ui.ctx(), false);
                }
            });
        });
    }

    fn lock_overlay(&mut self, ctx: &egui::Context) {
        self.pointer_over_controls = false;
        if self.unlock_until.is_none_or(|until| until < Instant::now()) {
            ctx.set_cursor_icon(CursorIcon::Default);
            return;
        }
        layer("player-lock", Align2::CENTER_TOP, Vec2::new(0.0, 24.0)).show(ctx, |ui| {
            darken(ui);
            if theme::primary_button(ui, Some(ICON_LOCK_OPEN), "Unlock controls", Vec2::new(0.0, 40.0)).clicked() {
                self.locked = false;
                self.wake_controls();
            }
        });
    }

    fn hud_overlay(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if let Some(skip) = self.skip.as_ref().filter(|s| s.until > now) {
            let (align, offset, sign) = if skip.forward {
                (Align2::RIGHT_CENTER, Vec2::new(-48.0, 0.0), '+')
            } else {
                (Align2::LEFT_CENTER, Vec2::new(48.0, 0.0), '-')
            };
            let text = format!("{sign}{}s", skip.seconds);
            layer("player-skip", align, offset).interactable(false).show(ctx, |ui| {
                darken(ui);
                shade().corner_radius(24).show(ui, |ui| ui.label(RichText::new(text).size(22.0).strong()));
            });
        }
        let Some((hud, until)) = &self.hud else { return };
        if *until < now {
            self.hud = None;
            return;
        }
        let (icon, text) = match hud {
            Hud::Seek(text) => (ICON_FAST_FORWARD, text.clone()),
            Hud::Brightness(percent) => (ICON_BRIGHTNESS_6, format!("Brightness {percent}%")),
            Hud::Volume(percent) => (ICON_VOLUME_UP, format!("Volume {percent}%")),
            Hud::Toast(text) => (ICON_INFO, text.clone()),
        };
        layer("player-hud", Align2::CENTER_TOP, Vec2::new(0.0, 100.0)).interactable(false).show(ctx, |ui| {
            darken(ui);
            shade().corner_radius(12).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(icon.rich_text().size(20.0));
                    ui.add(egui::Label::new(RichText::new(text).size(15.0)).extend());
                });
            });
        });
    }

    fn error_screen(&mut self, ctx: &egui::Context, message: &str, requests: &mut Requests) {
        let width = (ctx.content_rect().width() - 48.0).min(480.0);
        layer("player-error", Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            darken(ui);
            let card = egui::Frame::new()
                .fill(theme::DARK.container_high)
                .stroke(Stroke::new(1.0, theme::DARK.outline_variant))
                .corner_radius(26)
                .inner_margin(22);
            card.show(ui, |ui| {
                ui.set_width(width);
                theme::title(ui, ICON_ERROR, theme::DARK.error, "Stream Playback Error");
                egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                    ui.add(egui::Label::new(message).wrap().selectable(true));
                });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if theme::primary_button(ui, Some(ICON_REFRESH), "Retry Stream", Vec2::ZERO).clicked() {
                        requests.retry = true;
                    }
                    if self.local_path.is_none()
                        && theme::button(ui, Some(ICON_OPEN_IN_NEW), "External Player", Vec2::ZERO).clicked()
                    {
                        self.dialog = Some(Dialog::OpenExternal);
                    }
                    if theme::button(ui, Some(ICON_ARROW_BACK), "Back", Vec2::ZERO).clicked() {
                        requests.back = true;
                    }
                });
            });
        });
    }

    /// Dragging the subtitle around on top of the video.
    fn place_subtitles(&mut self, ui: &mut egui::Ui, area: Rect) {
        let ctx = ui.ctx().clone();
        ui.painter().rect_filled(area, 0, Color32::from_black_alpha(64));
        let response = ui.interact(area, Id::unique("player-subtitle-place"), Sense::drag());
        let settings = &mut self.subtitles;
        if response.dragged() {
            let delta = response.drag_delta();
            settings.horizontal_position += delta.x / area.width().max(1.0);
            settings.vertical_position += delta.y / area.height().max(1.0);
        }
        if response.hovered() {
            let (scroll, zoom) = ctx.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            settings.text_size_scale *= zoom;
            settings.text_size_scale += scroll / 600.0;
        }
        *settings = settings.clamped();

        let width = area.width();
        layer("subtitle-place-bar", Align2::LEFT_TOP, Vec2::ZERO).show(&ctx, |ui| {
            darken(ui);
            shade().show(ui, |ui| {
                ui.set_width(width - 24.0);
                let settings = &mut self.subtitles;
                ui.label(format!(
                    "Drag subtitles anywhere \u{2022} X:{:.0}% Y:{:.0}% \u{2022} Size:{:.0}%",
                    settings.horizontal_position * 100.0,
                    settings.vertical_position * 100.0,
                    settings.text_size_scale * 100.0
                ));
                ui.horizontal_wrapped(|ui| {
                    if theme::button(ui, None, "Size -", Vec2::ZERO).clicked() {
                        settings.text_size_scale -= 0.12;
                    }
                    if theme::button(ui, None, "Size +", Vec2::ZERO).clicked() {
                        settings.text_size_scale += 0.12;
                    }
                    let opacity = settings.background_opacity;
                    let background = if opacity <= 0.01 {
                        "BG: Transparent".to_owned()
                    } else {
                        format!("BG: {:.0}%", opacity * 100.0)
                    };
                    if theme::button(ui, None, &background, Vec2::ZERO).clicked() {
                        settings.background_opacity = match opacity {
                            o if o <= 0.01 => 0.25,
                            o if o < 0.4 => 0.5,
                            o if o < 0.65 => 0.8,
                            _ => 0.0,
                        };
                    }
                    if theme::button(ui, None, "Reset", Vec2::ZERO).clicked() {
                        *settings = SubtitleSettings::default();
                    }
                    if theme::primary_button(ui, Some(ICON_CHECK), "Done", Vec2::ZERO).clicked() {
                        self.placing_subtitles = false;
                    }
                });
                *settings = settings.clamped();
            });
        });
    }
}

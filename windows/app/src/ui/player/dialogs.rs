//! The player's dialogs: tracks, subtitle appearance, aspect, speed, stream information and
//! opening in another program.

use eframe::egui::{
    self, Align2, Color32, FontId, Id, Rect, RichText, Role, Sense, Stroke, StrokeKind, Vec2, WidgetInfo,
};
use egui_material_icons::icons::*;
use streamplay_core::store::{EdgeStyle, SubtitleSettings, TextColor};
use streamplay_core::text::format_bytes;

use super::overlay::Requests;
use super::{AspectMode, DecoderMode, Dialog, Engine, External, Player, SPEEDS, Stage};
use crate::mpv::{Track, TrackKind};
use crate::platform;
use crate::ui::theme;

const LANGUAGES: &[(&str, &str, &str)] = &[
    ("ar", "ara", "Arabic"),
    ("bn", "ben", "Bengali"),
    ("cs", "ces", "Czech"),
    ("da", "dan", "Danish"),
    ("de", "deu", "German"),
    ("el", "ell", "Greek"),
    ("en", "eng", "English"),
    ("es", "spa", "Spanish"),
    ("fa", "fas", "Persian"),
    ("fi", "fin", "Finnish"),
    ("fr", "fra", "French"),
    ("he", "heb", "Hebrew"),
    ("hi", "hin", "Hindi"),
    ("hu", "hun", "Hungarian"),
    ("id", "ind", "Indonesian"),
    ("it", "ita", "Italian"),
    ("ja", "jpn", "Japanese"),
    ("kn", "kan", "Kannada"),
    ("ko", "kor", "Korean"),
    ("ml", "mal", "Malayalam"),
    ("mr", "mar", "Marathi"),
    ("ms", "msa", "Malay"),
    ("nl", "nld", "Dutch"),
    ("no", "nor", "Norwegian"),
    ("pa", "pan", "Punjabi"),
    ("pl", "pol", "Polish"),
    ("pt", "por", "Portuguese"),
    ("ro", "ron", "Romanian"),
    ("ru", "rus", "Russian"),
    ("sv", "swe", "Swedish"),
    ("ta", "tam", "Tamil"),
    ("te", "tel", "Telugu"),
    ("th", "tha", "Thai"),
    ("tr", "tur", "Turkish"),
    ("uk", "ukr", "Ukrainian"),
    ("ur", "urd", "Urdu"),
    ("vi", "vie", "Vietnamese"),
    ("zh", "zho", "Chinese"),
];

/// ISO 639-2 has a second, older code for some languages; files use both.
const OLDER_CODES: &[(&str, &str)] = &[
    ("chi", "zho"),
    ("cze", "ces"),
    ("dut", "nld"),
    ("fre", "fra"),
    ("ger", "deu"),
    ("gre", "ell"),
    ("may", "msa"),
    ("per", "fas"),
    ("rum", "ron"),
];

fn language_name(code: &str) -> Option<String> {
    let code = code.to_ascii_lowercase();
    let base = code.split(['-', '_']).next().unwrap_or_default();
    if base.is_empty() || base == "und" {
        return None;
    }
    let base = OLDER_CODES.iter().find(|(old, _)| *old == base).map_or(base, |(_, new)| new);
    let known = LANGUAGES.iter().find(|(two, three, _)| *two == base || *three == base);
    Some(known.map_or_else(|| code.clone(), |(_, _, name)| (*name).to_owned()))
}

fn codec_name(codec: &str) -> String {
    match codec {
        "aac" => "AAC",
        "ac3" => "AC-3",
        "eac3" => "E-AC-3",
        "dts" => "DTS",
        "truehd" => "TrueHD",
        "opus" => "Opus",
        "vorbis" => "Vorbis",
        "flac" => "FLAC",
        "mp3" => "MP3",
        "subrip" => "SRT",
        "ass" | "ssa" => "ASS/SSA",
        "webvtt" => "WebVTT",
        "hdmv_pgs_subtitle" => "PGS",
        "dvd_subtitle" => "VobSub",
        "dvb_subtitle" => "DVB",
        "ttml" => "TTML",
        "mov_text" => "MP4 text",
        "h264" => "H.264",
        "hevc" => "HEVC",
        "av1" => "AV1",
        "vp9" => "VP9",
        "vp8" => "VP8",
        "mpeg4" => "MPEG-4",
        "mpeg2video" => "MPEG-2",
        other => return other.to_ascii_uppercase(),
    }
    .to_owned()
}

fn track_label(track: &Track, number: usize) -> String {
    let language = language_name(&track.language);
    let kind = if track.kind == TrackKind::Audio { "Audio" } else { "Subtitle" };
    match (track.title.trim(), language) {
        ("", None) => format!("{kind} Track {number}"),
        ("", Some(language)) => language,
        (title, None) => title.to_owned(),
        (title, Some(language)) if title.eq_ignore_ascii_case(&language) => language,
        (title, Some(language)) => format!("{title} ({language})"),
    }
}

fn track_details(track: &Track) -> String {
    let mut parts = Vec::new();
    if !track.codec.is_empty() {
        parts.push(codec_name(&track.codec));
    }
    match track.channels {
        0 => {}
        1 => parts.push("Mono".into()),
        2 => parts.push("Stereo".into()),
        6 => parts.push("5.1".into()),
        8 => parts.push("7.1".into()),
        other => parts.push(format!("{other}ch")),
    }
    if track.bitrate > 0 {
        parts.push(format!("{} kbps", track.bitrate / 1000));
    }
    if track.external {
        parts.push("External file".into());
    }
    parts.join(" \u{2022} ")
}

/// A full-width row with a name, a line of detail and a tick when it is the one in use.
fn choice(ui: &mut egui::Ui, selected: bool, name: &str, details: &str) -> bool {
    let colors = theme::of(ui);
    let width = ui.available_width();
    let room = (width - 58.0).max(40.0);
    let (ink, family) =
        if selected { (colors.on_primary_container, theme::bold()) } else { (colors.on_surface, theme::semibold()) };
    let title = ui.painter().layout(name.to_owned(), FontId::new(14.0, family), ink, room);
    let detail = (!details.is_empty())
        .then(|| ui.painter().layout(details.to_owned(), FontId::proportional(12.0), colors.muted, room));
    let text = title.size().y + detail.as_ref().map_or(0.0, |d| d.size().y + 1.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, (text + 16.0).max(40.0)), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, name));
    if ui.is_rect_visible(rect) {
        if selected {
            ui.painter().rect_filled(rect, 14, colors.primary_container);
        } else if response.hovered() {
            ui.painter().rect_filled(rect, 14, colors.surface_variant);
        }
        if response.has_focus() {
            ui.painter().rect_stroke(rect, 14, Stroke::new(1.0, colors.primary), StrokeKind::Inside);
        }
        let mut at = egui::pos2(rect.left() + 14.0, rect.center().y - text / 2.0);
        let below = at + Vec2::new(0.0, title.size().y + 1.0);
        ui.painter().galley(at, title, ink);
        if let Some(detail) = detail {
            at = below;
            ui.painter().galley(at, detail, colors.muted);
        }
        if selected {
            let tick = egui::pos2(rect.right() - 22.0, rect.center().y);
            let font = FontId::new(20.0, ICON_CHECK.font_family());
            ui.painter().text(tick, Align2::CENTER_CENTER, ICON_CHECK.codepoint, font, colors.primary);
        }
    }
    response.clicked()
}

fn chips<T: Copy + PartialEq>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for &(option, label) in options {
            if theme::chip(ui, *value == option, label).clicked() {
                *value = option;
                changed = true;
            }
        }
    });
    changed
}

/// A slider with the Android sheet's preset chips under it.
fn setting(
    ui: &mut egui::Ui,
    name: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    shown: String,
    presets: &[(f32, &str)],
) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(name).family(theme::semibold()));
        ui.label(RichText::new(shown).weak());
    });
    theme::slider(ui, value, range, name);
    ui.horizontal_wrapped(|ui| {
        for &(preset, label) in presets {
            if theme::chip(ui, (*value - preset).abs() < 0.005, label).clicked() {
                *value = preset;
            }
        }
    });
}

/// The sample line over a gradient, as the settings would draw it.
fn preview(ui: &mut egui::Ui, settings: &SubtitleSettings) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 92.0), egui::Sense::hover());
    theme::gradient_rect(ui.painter(), rect, 16, theme::Gradient::Dusk);

    let [r, g, b] = settings.text_color.rgb();
    let color = Color32::from_rgb(r, g, b);
    let font = FontId::proportional(15.0 * settings.text_size_scale);
    let text = "Sample subtitle preview";
    let galley = ui.painter().layout_no_wrap(text.into(), font.clone(), color);
    let place = Rect::from_center_size(rect.center(), galley.size());
    let painter = ui.painter().with_clip_rect(rect);
    if settings.background_opacity > 0.01 {
        let alpha = (settings.background_opacity * 255.0) as u8;
        painter.rect_filled(place.expand2(Vec2::new(8.0, 3.0)), 3, Color32::from_black_alpha(alpha));
    }
    let offsets: &[(f32, f32)] = match settings.edge_style {
        EdgeStyle::Outline => {
            &[(-1.2, 0.0), (1.2, 0.0), (0.0, -1.2), (0.0, 1.2), (-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0)]
        }
        EdgeStyle::DropShadow => &[(2.0, 2.0)],
        EdgeStyle::None => &[],
    };
    for &(x, y) in offsets {
        painter.text(rect.center() + Vec2::new(x, y), Align2::CENTER_CENTER, text, font.clone(), Color32::BLACK);
    }
    painter.galley(place.min, galley, color);
}

/// A name in a fixed column and its value wrapping beside it.
fn info_row(ui: &mut egui::Ui, name: &str, value: &str) {
    ui.horizontal_top(|ui| {
        let column = 104.0;
        let used = ui.label(RichText::new(name).weak()).rect.width();
        ui.add_space((column - used).max(0.0));
        ui.vertical(|ui| ui.add(egui::Label::new(value).wrap().selectable(true)));
    });
}

impl Player {
    pub(super) fn dialogs(&mut self, ctx: &egui::Context, engine: &mut Engine, requests: &mut Requests) {
        let Some(dialog) = self.dialog else { return };
        let title = match dialog {
            Dialog::Audio => "Audio Track",
            Dialog::Subtitles => "Subtitles",
            Dialog::SubtitleSettings => "Subtitle Appearance & Position",
            Dialog::Aspect => "Aspect Ratio",
            Dialog::Speed => "Playback Speed",
            Dialog::Info => "Stream Diagnostics",
            Dialog::OpenExternal => "Open in Another Player",
        };
        let screen = ctx.content_rect();
        let width = (screen.width() - 48.0).min(420.0);
        let mut close = false;
        let colors = theme::palette(ctx);
        let frame = egui::Frame::new()
            .fill(colors.container_high)
            .stroke(Stroke::new(1.0, colors.outline_variant))
            .corner_radius(28)
            .inner_margin(22);
        let modal = egui::Modal::new(Id::unique(("player-dialog", title))).frame(frame).show(ctx, |ui| {
            ui.set_width(width);
            ui.label(theme::heading(title, 19.0));
            ui.add_space(4.0);
            egui::ScrollArea::vertical().max_height((screen.height() - 150.0).max(100.0)).show(ui, |ui| match dialog {
                Dialog::Audio => self.audio_dialog(ui, engine),
                Dialog::Subtitles => close |= self.subtitle_dialog(ui, engine, requests),
                Dialog::SubtitleSettings => close |= self.subtitle_settings(ui),
                Dialog::Aspect => {
                    for aspect in AspectMode::ALL {
                        if choice(ui, self.aspect == aspect, aspect.label(), "") {
                            self.set_aspect(&engine.mpv, aspect);
                            close = true;
                        }
                    }
                }
                Dialog::Speed => {
                    for speed in SPEEDS {
                        let label = if speed == 1.0 { "1.0x (Normal)".into() } else { format!("{speed}x") };
                        if choice(ui, self.speed == speed, &label, "") {
                            self.set_speed(&engine.mpv, speed);
                            close = true;
                        }
                    }
                }
                Dialog::Info => self.info_dialog(ui, engine),
                Dialog::OpenExternal => close |= self.external_dialog(ui, requests),
            });
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if dialog != Dialog::SubtitleSettings && theme::text_button(ui, "Close").clicked() {
                    close = true;
                }
            });
        });
        // A choice may have opened another dialog, which must stay.
        if (close || modal.should_close()) && self.dialog == Some(dialog) {
            self.dialog = None;
        }
    }

    fn audio_dialog(&mut self, ui: &mut egui::Ui, engine: &Engine) {
        let tracks: Vec<&Track> = engine.mpv.state.tracks.iter().filter(|t| t.kind == TrackKind::Audio).collect();
        if tracks.is_empty() {
            ui.label("No audio tracks found");
        }
        for (i, track) in tracks.into_iter().enumerate() {
            if choice(ui, track.selected, &track_label(track, i + 1), &track_details(track)) {
                self.select_track(&engine.mpv, TrackKind::Audio, Some(track.id));
            }
        }
        ui.separator();
        ui.label(theme::heading("Audio Decoder", 14.0));
        if chips(ui, &mut self.decoder, &DecoderMode::ALL) {
            engine.mpv.set("hwdec", self.decoder.hwdec());
        }
        ui.label(
            RichText::new("Auto and FFmpeg decode every audio format; the choice also sets how video is decoded.")
                .small()
                .weak(),
        );
    }

    fn subtitle_dialog(&mut self, ui: &mut egui::Ui, engine: &Engine, requests: &mut Requests) -> bool {
        let mpv = &engine.mpv;
        let mut close = false;
        let off = self.selected_subtitle(&mpv.state.tracks).is_none();
        if choice(ui, off, "Off (No Subtitles)", "") {
            self.select_track(mpv, TrackKind::Subtitle, None);
            close = true;
        }
        let tracks: Vec<&Track> = mpv.state.tracks.iter().filter(|t| t.kind == TrackKind::Subtitle).collect();
        for (i, track) in tracks.into_iter().enumerate() {
            let selected = track.selected && !self.subtitles_off;
            if choice(ui, selected, &track_label(track, i + 1), &track_details(track)) {
                self.select_track(mpv, TrackKind::Subtitle, Some(track.id));
                close = true;
            }
        }
        ui.separator();
        let wide = Vec2::new(ui.available_width(), 34.0);
        if theme::button(ui, Some(ICON_UPLOAD_FILE), "Load Subtitle File (.srt / .ass / .vtt)", wide).clicked() {
            requests.pick_subtitle = true;
            close = true;
        }
        if theme::button(ui, Some(ICON_TEXT_FORMAT), "Subtitle Appearance, Size & Position", wide).clicked() {
            self.dialog = Some(Dialog::SubtitleSettings);
        }
        close
    }

    fn subtitle_settings(&mut self, ui: &mut egui::Ui) -> bool {
        let settings = &mut self.subtitles;
        preview(ui, settings);
        let wide = Vec2::new(ui.available_width(), 34.0);
        if theme::primary_button(ui, Some(ICON_OPEN_WITH), "Move / Drag Subtitles on Video", wide).clicked() {
            self.placing_subtitles = true;
            return true;
        }

        let percent = |value: f32| format!("{:.0}%", value * 100.0);
        let shown = percent(settings.background_opacity);
        setting(
            ui,
            "Background Opacity",
            &mut settings.background_opacity,
            0.0..=0.90,
            shown,
            &[(0.0, "Transparent"), (0.25, "25%"), (0.50, "50%"), (0.80, "80%")],
        );
        let shown = percent(settings.text_size_scale);
        setting(
            ui,
            "Size",
            &mut settings.text_size_scale,
            0.60..=2.00,
            shown,
            &[(0.75, "Small"), (1.0, "Normal"), (1.35, "Large"), (1.70, "Huge")],
        );
        let shown = percent(settings.vertical_position);
        setting(
            ui,
            "Vertical Position",
            &mut settings.vertical_position,
            0.06..=0.95,
            shown,
            &[(0.10, "Top"), (0.50, "Center"), (0.78, "Lower"), (0.90, "Bottom")],
        );
        let shown = percent(settings.horizontal_position);
        setting(
            ui,
            "Horizontal Position",
            &mut settings.horizontal_position,
            0.10..=0.90,
            shown,
            &[(0.14, "Left"), (0.50, "Center"), (0.86, "Right")],
        );

        ui.add_space(4.0);
        ui.label(RichText::new("Text Colour").family(theme::semibold()));
        chips(ui, &mut settings.text_color, &TextColor::ALL.map(|c| (c, c.label())));
        ui.label(RichText::new("Text Edge").family(theme::semibold()));
        chips(ui, &mut settings.edge_style, &EdgeStyle::ALL.map(|e| (e, e.label())));

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            theme::switch(ui, &mut settings.original_ass_styling);
            ui.label("Original ASS/SSA styling (libass)");
        });
        ui.label(RichText::new("Off lets you customize background, size, and position on ASS tracks").small().weak());
        ui.add_space(8.0);
        ui.painter().hline(
            ui.available_rect_before_wrap().x_range(),
            ui.cursor().top(),
            Stroke::new(1.0, theme::palette(ui.ctx()).outline),
        );
        ui.add_space(8.0);
        let mut done = false;
        ui.horizontal(|ui| {
            if theme::text_button(ui, "Reset").clicked() {
                *settings = SubtitleSettings::default();
            }
            done = theme::primary_button(ui, Some(ICON_CHECK), "Done", Vec2::ZERO).clicked();
        });
        done
    }

    fn info_dialog(&mut self, ui: &mut egui::Ui, engine: &Engine) {
        let state = &engine.mpv.state;
        let stats = self.stats();
        let video = if state.width > 0 {
            format!("{}\u{d7}{} \u{2022} {}", state.width, state.height, codec_name(&state.video_codec))
        } else {
            "Unknown".into()
        };
        ui.scope(|ui| {
            if self.session.is_none() {
                info_row(ui, "Source", "Local file");
                info_row(ui, "Video", &video);
                info_row(ui, "File", &self.request.url);
                return;
            }
            info_row(ui, "Container", stats.format.label());
            info_row(ui, "Video", &video);
            if stats.format.is_adaptive_manifest() {
                info_row(ui, "Endpoint Mode", "Adaptive playlist (HLS / DASH)");
                info_row(ui, "Resolved URL", &stats.resolved_url);
                return;
            }
            info_row(
                ui,
                "Endpoint Mode",
                if stats.supports_range {
                    "HTTP 206 Partial Content (Seekable)"
                } else {
                    "HTTP 200 Sequential Stream (No-Range Proxy)"
                },
            );
            let total = stats.total_bytes.map_or_else(|| "Chunked / Unknown".into(), format_bytes);
            info_row(ui, "Total Size", &total);
            info_row(
                ui,
                "Temp Buffer",
                &format!("{} (data\\stream_cache \u{2022} auto-deleted)", format_bytes(stats.buffered_bytes)),
            );
            info_row(ui, "Network Speed", &format!("{}/s", format_bytes(stats.speed_bytes_per_sec)));
            info_row(ui, "Resolved URL", &stats.resolved_url);
        });
        if self.session.is_some() && matches!(self.stage, Stage::Playing) {
            ui.add_space(8.0);
            let wide = Vec2::new(ui.available_width(), 34.0);
            if theme::button(ui, Some(ICON_OPEN_IN_NEW), "Open via Local Bridge in External App", wide).clicked() {
                self.dialog = Some(Dialog::OpenExternal);
            }
        }
    }

    fn external_dialog(&mut self, ui: &mut egui::Ui, requests: &mut Requests) -> bool {
        let wide = Vec2::new(ui.available_width(), 36.0);
        if let Some(vlc) = platform::find_vlc()
            && theme::primary_button(ui, Some(ICON_PLAY_ARROW), "VLC media player", wide).clicked()
        {
            requests.external = Some(External::Vlc(vlc));
        }
        if theme::button(ui, Some(ICON_OPEN_IN_NEW), "Default video player", wide).clicked() {
            requests.external = Some(External::Default);
        }
        if theme::button(ui, Some(ICON_CONTENT_COPY), "Copy address", wide).clicked() {
            requests.external = Some(External::Copy);
        }
        if self.session.is_some() {
            ui.label(
                RichText::new(
                    "A stream is passed on through this player, with its cookies and headers. \
                     Keep it open while the other program plays.",
                )
                .small()
                .weak(),
            );
        }
        requests.external.is_some()
    }
}

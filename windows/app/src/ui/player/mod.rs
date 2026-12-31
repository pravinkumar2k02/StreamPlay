//! The player screen, the counterpart of `VideoPlayerActivity`: state and playback logic here,
//! what is drawn over the video in `overlay` and the dialogs in `dialogs`.

mod dialogs;
mod overlay;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use eframe::egui::{self, ViewportCommand};
use streamplay_core::bridge::Bridge;
use streamplay_core::request::StreamRequest;
use streamplay_core::session::{Meta, OpenError, Session, SessionConfig, StreamStats};
use streamplay_core::sniffer::ContainerFormat;
use streamplay_core::store::{RecentStream, Store, SubtitleSettings, now_epoch_ms};

use crate::mpv::video::Video;
use crate::mpv::{Mpv, Track, TrackKind};
use crate::platform::{self, AudioDeviceWatch, Paths};
use crate::subtitles::{self, Renderer};

/// mpv and the texture it draws into, created once for the life of the window.
pub struct Engine {
    pub mpv: Mpv,
    pub video: Video,
    pub texture: egui::TextureId,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AspectMode {
    BestFit,
    FitScreen,
    Fill,
    Ratio16x9,
    Ratio4x3,
    Ratio21x9,
    Ratio18x9,
    Ratio1x1,
}

impl AspectMode {
    pub const ALL: [Self; 8] = [
        Self::BestFit,
        Self::FitScreen,
        Self::Fill,
        Self::Ratio16x9,
        Self::Ratio4x3,
        Self::Ratio21x9,
        Self::Ratio18x9,
        Self::Ratio1x1,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::BestFit => "Best fit (original)",
            Self::FitScreen => "Fit screen (crop)",
            Self::Fill => "Fill / stretch",
            Self::Ratio16x9 => "16:9",
            Self::Ratio4x3 => "4:3",
            Self::Ratio21x9 => "21:9 (Ultrawide)",
            Self::Ratio18x9 => "18:9",
            Self::Ratio1x1 => "1:1",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::BestFit => "Fit",
            Self::FitScreen => "Crop",
            Self::Fill => "Stretch",
            Self::Ratio21x9 => "21:9",
            other => other.label(),
        }
    }

    /// `(keepaspect, panscan, video-aspect-override)`.
    fn mpv_values(self) -> (bool, &'static str, &'static str) {
        match self {
            Self::BestFit => (true, "0", "no"),
            Self::FitScreen => (true, "1", "no"),
            Self::Fill => (false, "0", "no"),
            Self::Ratio16x9 => (true, "0", "16:9"),
            Self::Ratio4x3 => (true, "0", "4:3"),
            Self::Ratio21x9 => (true, "0", "21:9"),
            Self::Ratio18x9 => (true, "0", "18:9"),
            Self::Ratio1x1 => (true, "0", "1:1"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DecoderMode {
    Auto,
    Software,
    Hardware,
}

impl DecoderMode {
    pub const ALL: [(Self, &'static str); 3] =
        [(Self::Auto, "Auto"), (Self::Software, "FFmpeg"), (Self::Hardware, "Hardware")];

    fn hwdec(self) -> &'static str {
        match self {
            Self::Auto => "auto-safe",
            Self::Software => "no",
            Self::Hardware => "auto-copy",
        }
    }
}

pub const SPEEDS: [f32; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    Audio,
    Subtitles,
    SubtitleSettings,
    Aspect,
    Speed,
    Info,
    OpenExternal,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DragAxis {
    Undecided,
    Seek,
    Brightness,
    Volume,
}

struct Drag {
    axis: DragAxis,
    left_half: bool,
    total: egui::Vec2,
    start_time: f64,
    target: f64,
    start_volume: f32,
    start_brightness: f32,
}

#[derive(Clone)]
pub enum Hud {
    Seek(String),
    Brightness(u8),
    Volume(u8),
    Toast(String),
}

/// The running total shown for repeated double-clicks on one side.
struct Skip {
    forward: bool,
    seconds: u32,
    until: Instant,
}

enum Stage {
    Probing(Receiver<Result<Meta, OpenError>>),
    Playing,
    Failed(String),
}

/// The window as it was before the mini player or full screen changed it.
struct MiniPlayer {
    size: egui::Vec2,
    position: Option<egui::Pos2>,
}

pub struct Player {
    request: StreamRequest,
    local_path: Option<PathBuf>,
    session: Option<Arc<Session>>,
    bridge: Option<Bridge>,
    cache_dir: PathBuf,
    stage: Stage,
    /// Position to start from at the next load, in seconds.
    resume_at: f64,
    external_subtitles: Vec<PathBuf>,
    external_added: bool,
    subtitles_off: bool,

    controls_visible: bool,
    last_activity: Instant,
    pointer_over_controls: bool,
    /// How much of the bottom of the picture the controls cover, in points.
    controls_height: f32,
    locked: bool,
    unlock_until: Option<Instant>,
    pending_click: Option<Instant>,
    skip: Option<Skip>,
    drag: Option<Drag>,
    hud: Option<(Hud, Instant)>,
    dialog: Option<Dialog>,
    placing_subtitles: bool,
    seek_bar: Option<f64>,
    buffering_forward: bool,
    /// When the pending skip was asked for; mpv takes a moment to report that it is seeking.
    skipped_at: Instant,
    /// Set when a slow read-ahead has to be abandoned for an earlier position.
    reopen_at: Option<f64>,

    aspect: AspectMode,
    speed: f32,
    decoder: DecoderMode,
    rotation: u16,
    brightness: f32,
    volume: f32,
    muted: bool,
    /// Edited here while a control is held, written to the store when it is let go.
    subtitles: SubtitleSettings,

    mini: Option<MiniPlayer>,
    fullscreen: bool,

    /// What was last sent to mpv for subtitles, so it is only sent again when it changes.
    applied_properties: Vec<(&'static str, String)>,
    applied_overlay: Option<String>,

    saved_entry: bool,
    last_saved: Instant,
    audio_watch: AudioDeviceWatch,
    last_audio_check: Instant,
    awake: bool,
    closed: bool,
}

fn local_path_of(url: &str) -> Option<PathBuf> {
    if let Some(rest) = url.strip_prefix("file://") {
        return url::Url::parse(url).ok().and_then(|u| u.to_file_path().ok()).or_else(|| Some(rest.into()));
    }
    Path::new(url).is_file().then(|| url.into())
}

impl Player {
    pub fn new(
        engine: &mut Engine,
        paths: &Paths,
        store: &Store,
        request: StreamRequest,
        start_ms: u64,
        ctx: &egui::Context,
    ) -> Self {
        let now = Instant::now();
        let mut player = Self {
            local_path: local_path_of(&request.url),
            request,
            session: None,
            bridge: None,
            cache_dir: paths.stream_cache(),
            stage: Stage::Playing,
            resume_at: start_ms as f64 / 1000.0,
            external_subtitles: Vec::new(),
            external_added: false,
            subtitles_off: false,
            controls_visible: true,
            last_activity: now,
            pointer_over_controls: false,
            controls_height: 0.0,
            locked: false,
            unlock_until: None,
            pending_click: None,
            skip: None,
            drag: None,
            hud: None,
            dialog: None,
            placing_subtitles: false,
            seek_bar: None,
            buffering_forward: false,
            skipped_at: now,
            reopen_at: None,
            aspect: AspectMode::BestFit,
            speed: 1.0,
            decoder: DecoderMode::Auto,
            rotation: 0,
            brightness: 50.0,
            volume: f32::from(store.data().volume),
            muted: false,
            subtitles: store.data().subtitles,
            mini: None,
            fullscreen: false,
            applied_properties: Vec::new(),
            applied_overlay: None,
            saved_entry: false,
            last_saved: now,
            audio_watch: AudioDeviceWatch::default(),
            last_audio_check: now,
            awake: false,
            closed: false,
        };

        let mpv = &mut engine.mpv;
        mpv.command(&["stop"]);
        for (name, value) in [
            ("speed", "1"),
            ("hwdec", DecoderMode::Auto.hwdec()),
            ("video-rotate", "0"),
            ("brightness", "0"),
            ("sid", "auto"),
            ("aid", "auto"),
            ("mute", "no"),
        ] {
            mpv.set(name, value);
        }
        mpv.set("volume", &format!("{:.0}", player.volume));
        player.apply_aspect(mpv);
        player.start(engine, ctx);
        player
    }

    /// Opens the source from scratch: a new probe for a link, a plain load for a file.
    fn start(&mut self, engine: &mut Engine, ctx: &egui::Context) {
        self.close_stream(engine);
        engine.mpv.reset_state();
        self.external_added = false;
        self.saved_entry = false;

        if let Some(path) = self.local_path.clone() {
            self.stage = Stage::Playing;
            self.load(&mut engine.mpv, &path.to_string_lossy(), &[]);
            return;
        }

        let session = Arc::new(Session::new(self.request.clone(), SessionConfig::new(&self.cache_dir)));
        self.session = Some(session.clone());
        let (sender, receiver) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = sender.send(session.ensure_initialized().cloned());
            ctx.request_repaint();
        });
        self.stage = Stage::Probing(receiver);
    }

    /// `headers` are sent by mpv itself, for the playlists it fetches without the engine.
    fn load(&mut self, mpv: &mut Mpv, address: &str, headers: &[(String, String)]) {
        mpv.command(&["change-list", "http-header-fields", "clr", ""]);
        for (name, value) in headers {
            match name.to_ascii_lowercase().as_str() {
                "user-agent" => mpv.set("user-agent", value),
                "referer" => mpv.set("referrer", value),
                _ => mpv.command(&["change-list", "http-header-fields", "append", &format!("{name}: {value}")]),
            }
        }
        mpv.set_flag("tls-verify", !self.request.allow_insecure_tls);
        let start = if self.resume_at > 1.0 { format!("{:.3}", self.resume_at) } else { "none".into() };
        mpv.set("start", &start);
        mpv.set_flag("pause", false);
        mpv.command(&["loadfile", address, "replace"]);
    }

    fn close_stream(&mut self, engine: &mut Engine) {
        engine.mpv.command(&["stop"]);
        engine.mpv.streams.clear();
        self.bridge = None;
        if let Some(session) = self.session.take() {
            session.close();
        }
    }

    pub fn close(&mut self, engine: &mut Engine, store: &mut Store, ctx: &egui::Context) {
        if self.closed {
            return;
        }
        self.closed = true;
        self.save_progress(engine, store);
        let _ = store.update(|data| data.volume = self.volume.round() as u8);
        self.close_stream(engine);
        engine.mpv.command(&["osd-overlay", "1", "none", ""]);
        self.set_awake(false);
        self.set_mini(ctx, false);
        self.set_fullscreen(ctx, false);
        ctx.send_viewport_cmd(ViewportCommand::Title("StreamPlay".into()));
    }

    fn save_progress(&mut self, engine: &Engine, store: &mut Store) {
        self.last_saved = Instant::now();
        let state = &engine.mpv.state;
        if self.local_path.is_some() || !state.loaded {
            return;
        }
        let _ =
            store.update_progress(&self.request.url, (state.time * 1000.0) as u64, (state.duration * 1000.0) as u64);
    }

    fn stats(&self) -> StreamStats {
        match &self.session {
            Some(session) => session.stats(),
            None => StreamStats {
                display_title: self.title_of_file(),
                resolved_url: self.request.url.clone(),
                ..StreamStats::default()
            },
        }
    }

    fn title_of_file(&self) -> String {
        self.request
            .title
            .clone()
            .or_else(|| self.local_path.as_ref()?.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "Local Video".into())
    }

    fn title(&self) -> String {
        let title = self.stats().display_title;
        if title.is_empty() { "Stream Video".into() } else { title }
    }

    /// Whether any position can be asked for. Playlists fetch their own segments, so they can.
    fn supports_range(&self) -> bool {
        self.session.as_ref().and_then(|s| s.meta()).is_none_or(|m| m.supports_range || m.format.is_adaptive_manifest())
    }

    /// Moves on from the probe, watches for failures and does the periodic chores.
    fn advance(&mut self, engine: &mut Engine, store: &mut Store, ctx: &egui::Context) {
        engine.mpv.poll();
        if let Some(seconds) = self.reopen_at.take() {
            self.reopen(engine, seconds);
        }

        if let Stage::Probing(receiver) = &self.stage
            && let Ok(result) = receiver.try_recv()
        {
            match result {
                Ok(meta) => self.probed(engine, store, ctx, &meta),
                Err(error) => self.stage = Stage::Failed(error.message),
            }
        }

        if matches!(self.stage, Stage::Playing) {
            if let Some(failure) = engine.mpv.state.failure.take() {
                self.fail(&failure);
            } else if let Some(error) = self.broken_off(engine) {
                self.fail(&format!("Network connection interrupted while streaming.\n({error})"));
            }
        }

        let state = &engine.mpv.state;
        if state.loaded && !self.external_added {
            self.external_added = true;
            for path in &self.external_subtitles {
                engine.mpv.command(&["sub-add", &path.to_string_lossy(), "select"]);
            }
        }
        let playing = state.loaded && !state.paused && !state.eof_reached;
        if !state.seeking && state.loaded && self.skipped_at.elapsed() > Duration::from_millis(500) {
            self.buffering_forward = false;
        }

        if self.last_saved.elapsed() > Duration::from_secs(5) && playing {
            self.save_progress(engine, store);
        }
        self.set_awake(playing);
        if self.last_audio_check.elapsed() > Duration::from_secs(1) {
            self.last_audio_check = Instant::now();
            if self.audio_watch.device_was_removed() && playing {
                engine.mpv.set_flag("pause", true);
                self.show(Hud::Toast("Audio device removed: paused".into()));
            }
        }
    }

    fn probed(&mut self, engine: &mut Engine, store: &mut Store, ctx: &egui::Context, meta: &Meta) {
        self.stage = Stage::Playing;
        ctx.send_viewport_cmd(ViewportCommand::Title(format!("{} - StreamPlay", meta.display_title)));
        if self.request.is_http() {
            let _ = store.save_or_update_stream(RecentStream {
                request: self.request.clone(),
                display_title: meta.display_title.clone(),
                container_label: meta.format.label().into(),
                last_played_epoch_ms: now_epoch_ms(),
                ..RecentStream::default()
            });
            self.saved_entry = true;
        }
        let Some(session) = self.session.clone() else { return };
        if meta.format.is_adaptive_manifest() {
            let headers = self.request.origin_headers();
            self.load(&mut engine.mpv, &meta.resolved_url, &headers);
        } else {
            let address = engine.mpv.streams.publish(session);
            self.load(&mut engine.mpv, &address, &[]);
        }
    }

    /// An error that ended the stream early looks to mpv like the end of the file.
    fn broken_off(&self, engine: &Engine) -> Option<String> {
        let state = &engine.mpv.state;
        let early = state.eof_reached && (state.duration <= 0.0 || state.duration - state.time > 5.0);
        early.then(|| self.session.as_ref()?.stats().error_message).flatten()
    }

    fn fail(&mut self, message: &str) {
        let meta = self.session.as_ref().and_then(|s| s.meta());
        let no_index = meta.is_some_and(|m| !m.supports_range && m.format == ContainerFormat::Mp4);
        self.stage = Stage::Failed(if no_index {
            format!(
                "This download endpoint blocked Range requests and the MP4 index could not be read yet.\n({message})"
            )
        } else {
            message.to_owned()
        });
    }

    fn retry(&mut self, engine: &mut Engine, ctx: &egui::Context) {
        if engine.mpv.state.time > 1.0 {
            self.resume_at = engine.mpv.state.time;
        }
        self.start(engine, ctx);
    }

    /// mpv finishes one seek before it starts the next, so a skip back while a slow stream is still
    /// reading ahead would be ignored until it got there. Opening the stream again drops that read;
    /// what has been downloaded is still in the buffer.
    fn reopen(&mut self, engine: &mut Engine, seconds: f64) {
        let Some(session) = self.session.clone() else { return };
        let paused = engine.mpv.state.paused;
        self.resume_at = seconds;
        self.external_added = false;
        self.skipped_at = Instant::now();
        engine.mpv.reset_state();
        let address = engine.mpv.streams.publish(session);
        self.load(&mut engine.mpv, &address, &[]);
        if paused {
            engine.mpv.set_flag("pause", true);
        }
    }

    fn set_awake(&mut self, on: bool) {
        if on != self.awake {
            self.awake = on;
            platform::keep_awake(on);
        }
    }

    fn show(&mut self, hud: Hud) {
        let seconds = if matches!(hud, Hud::Toast(_)) { 1400 } else { 900 };
        self.hud = Some((hud, Instant::now() + Duration::from_millis(seconds)));
    }

    fn wake_controls(&mut self) {
        self.last_activity = Instant::now();
        self.controls_visible = true;
    }

    fn toggle_play(&mut self, mpv: &Mpv) {
        if mpv.state.eof_reached {
            mpv.command(&["seek", "0", "absolute"]);
            mpv.set_flag("pause", false);
        } else {
            mpv.set_flag("pause", !mpv.state.paused);
        }
        self.last_activity = Instant::now();
    }

    fn skip_by(&mut self, mpv: &Mpv, seconds: i32) {
        self.last_activity = Instant::now();
        if !self.supports_range() {
            if self.abandon_read_ahead(mpv, self.position(mpv) + f64::from(seconds)) {
                return;
            }
            if seconds > 0 {
                self.buffering_forward = true;
                self.skipped_at = Instant::now();
            }
        }
        mpv.command(&["seek", &seconds.to_string(), "relative+exact"]);
    }

    /// Where playback is, or is heading: while mpv seeks it reports the destination, but while a
    /// file is opening at a saved position it has nothing to report yet.
    fn position(&self, mpv: &Mpv) -> f64 {
        let opening = !mpv.state.loaded || (mpv.state.seeking && mpv.state.time <= 0.0);
        if opening { self.resume_at } else { mpv.state.time }
    }

    /// If a forward skip is still downloading and `target` is before it, arranges to go there now.
    fn abandon_read_ahead(&mut self, mpv: &Mpv, target: f64) -> bool {
        let waiting = mpv.state.seeking || !mpv.state.loaded;
        let earlier = self.buffering_forward && waiting && target < self.position(mpv);
        if earlier {
            self.reopen_at = Some(target.max(0.0));
        }
        earlier
    }

    /// A skip from a double-click, adding up while they keep coming.
    fn skip_side(&mut self, mpv: &Mpv, forward: bool) {
        let previous = self.skip.as_ref().filter(|s| s.forward == forward && s.until > Instant::now());
        let seconds = previous.map_or(10, |s| s.seconds + 10);
        self.skip = Some(Skip { forward, seconds, until: Instant::now() + Duration::from_millis(800) });
        self.skip_by(mpv, if forward { 10 } else { -10 });
    }

    fn seek_to(&mut self, mpv: &Mpv, seconds: f64, exact: bool) {
        if !self.supports_range() {
            if self.abandon_read_ahead(mpv, seconds) {
                return;
            }
            if seconds > mpv.state.cache_time {
                self.buffering_forward = true;
                self.skipped_at = Instant::now();
            }
        }
        let precision = if exact { "absolute+exact" } else { "absolute+keyframes" };
        mpv.command(&["seek", &format!("{seconds:.3}"), precision]);
    }

    fn set_volume(&mut self, mpv: &Mpv, volume: f32) {
        self.volume = volume.clamp(0.0, 100.0);
        mpv.set("volume", &format!("{:.0}", self.volume));
        if self.muted {
            self.muted = false;
            mpv.set_flag("mute", false);
        }
        self.show(Hud::Volume(self.volume.round() as u8));
    }

    /// 50% is the picture as it is; mpv's scale runs from -100 to 100.
    fn set_brightness(&mut self, mpv: &Mpv, percent: f32) {
        self.brightness = percent.clamp(1.0, 100.0);
        mpv.set("brightness", &format!("{:.0}", self.brightness - 50.0));
        self.show(Hud::Brightness(self.brightness.round() as u8));
    }

    fn apply_aspect(&self, mpv: &Mpv) {
        let (keep, panscan, ratio) = self.aspect.mpv_values();
        mpv.set_flag("keepaspect", keep);
        mpv.set("panscan", panscan);
        mpv.set("video-aspect-override", ratio);
    }

    fn set_aspect(&mut self, mpv: &Mpv, aspect: AspectMode) {
        self.aspect = aspect;
        self.apply_aspect(mpv);
        self.show(Hud::Toast(format!("Aspect Ratio: {}", aspect.label())));
    }

    fn set_speed(&mut self, mpv: &Mpv, speed: f32) {
        self.speed = speed;
        mpv.set("speed", &speed.to_string());
    }

    fn step_speed(&mut self, mpv: &Mpv, up: bool) {
        let at = SPEEDS.iter().position(|&s| s == self.speed).unwrap_or(2);
        let next = if up { (at + 1).min(SPEEDS.len() - 1) } else { at.saturating_sub(1) };
        self.set_speed(mpv, SPEEDS[next]);
        self.show(Hud::Toast(format!("Speed {}x", self.speed)));
    }

    fn rotate(&mut self, mpv: &Mpv) {
        self.rotation = (self.rotation + 90) % 360;
        mpv.set("video-rotate", &self.rotation.to_string());
    }

    fn select_track(&mut self, mpv: &Mpv, kind: TrackKind, id: Option<i64>) {
        let value = id.map_or_else(|| "no".to_owned(), |id| id.to_string());
        match kind {
            TrackKind::Audio => mpv.set("aid", &value),
            TrackKind::Subtitle => {
                self.subtitles_off = id.is_none();
                mpv.set("sid", &value);
            }
            TrackKind::Video => {}
        }
    }

    pub fn add_subtitle(&mut self, mpv: &Mpv, path: &Path) {
        self.external_subtitles.push(path.to_owned());
        self.subtitles_off = false;
        mpv.command(&["sub-add", &path.to_string_lossy(), "select"]);
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.show(Hud::Toast(format!("Loaded subtitle: {name}")));
    }

    fn pick_subtitle(&mut self, mpv: &Mpv) {
        let picked = rfd::FileDialog::new()
            .set_title("Load Subtitle File")
            .add_filter("Subtitles", &["srt", "ass", "ssa", "vtt", "ttml", "xml", "sub", "sup"])
            .add_filter("All files", &["*"])
            .pick_file();
        if let Some(path) = picked {
            self.add_subtitle(mpv, &path);
        }
    }

    fn selected_subtitle<'a>(&self, tracks: &'a [Track]) -> Option<&'a Track> {
        tracks.iter().find(|t| t.kind == TrackKind::Subtitle && t.selected).filter(|_| !self.subtitles_off)
    }

    /// Sends mpv the subtitle settings and, for text subtitles, the current line.
    fn sync_subtitles(&mut self, mpv: &Mpv, window: egui::Vec2) {
        let mut settings = self.subtitles.clamped();
        // Bottom subtitles move up while the seek bar and toolbar would cover them. They stay in
        // the lower part (above 0.70), where they keep hanging from their bottom edge.
        if self.controls_height > 0.0 && settings.vertical_position > 0.71 {
            let clear = 1.0 - self.controls_height / window.y.max(1.0);
            settings.vertical_position = settings.vertical_position.min(clear.max(0.71));
        }
        let settings = &settings;
        let res_y = subtitles::RES_Y;
        let res_x = (res_y as f32 * window.x / window.y.max(1.0)).round().max(1.0) as u32;

        let properties = subtitles::mpv_properties(settings, res_x);
        if properties != self.applied_properties {
            for (name, value) in &properties {
                mpv.set(name, value);
            }
            self.applied_properties = properties;
            self.applied_overlay = None;
        }

        let codec = self.selected_subtitle(&mpv.state.tracks).map(|t| t.codec.as_str());
        let renderer = codec.map(|c| subtitles::renderer_for(c, settings));
        mpv.set_flag("sub-visibility", renderer == Some(Renderer::Mpv));

        let mut text = match renderer {
            Some(Renderer::Overlay) => mpv.state.subtitle_text.as_str(),
            _ => "",
        };
        if self.placing_subtitles && mpv.state.subtitle_text.trim().is_empty() {
            text = "Drag anywhere to move subtitles\nScroll or click - / + to resize";
        }
        let event =
            if text.trim().is_empty() { String::new() } else { subtitles::overlay_event(settings, text, res_x) };
        let key = format!("{res_x}:{event}");
        if self.applied_overlay.as_ref() != Some(&key) {
            let (x, y) = (res_x.to_string(), res_y.to_string());
            if event.is_empty() {
                mpv.command(&["osd-overlay", "1", "none", ""]);
            } else {
                mpv.command(&["osd-overlay", "1", "ass-events", &event, &x, &y, "0", "no", "no"]);
            }
            self.applied_overlay = Some(key);
        }
    }

    fn set_fullscreen(&mut self, ctx: &egui::Context, on: bool) {
        if on != self.fullscreen {
            self.fullscreen = on;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(on));
        }
    }

    /// The desktop's picture-in-picture: a small window that stays above the others.
    fn set_mini(&mut self, ctx: &egui::Context, on: bool) {
        if on && self.mini.is_none() {
            self.set_fullscreen(ctx, false);
            let (inner, outer, monitor) =
                ctx.input(|i| (i.viewport().inner_rect, i.viewport().outer_rect, i.viewport().monitor_size));
            let small = egui::vec2(480.0, 270.0);
            self.mini = Some(MiniPlayer {
                size: inner.map_or(egui::vec2(1100.0, 720.0), |r| r.size()),
                position: outer.map(|r| r.min),
            });
            self.dialog = None;
            self.placing_subtitles = false;
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(egui::vec2(240.0, 135.0)));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(small));
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
            if let Some(monitor) = monitor {
                let corner = egui::pos2(monitor.x - small.x - 24.0, monitor.y - small.y - 96.0);
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(corner));
            }
        } else if !on && let Some(previous) = self.mini.take() {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::Normal));
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(crate::MIN_WINDOW));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(previous.size));
            if let Some(position) = previous.position {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(position));
            }
        }
    }

    /// Leaving the window pauses, as leaving the Android app does; the mini player keeps going.
    pub fn minimized(&mut self, engine: &mut Engine, store: &mut Store) {
        if self.mini.is_none() && !engine.mpv.state.paused {
            engine.mpv.set_flag("pause", true);
            self.save_progress(engine, store);
        }
    }

    fn open_external(&mut self, engine: &Engine, paths: &Paths, ctx: &egui::Context, choice: External) {
        let address = match (&self.local_path, &self.session) {
            (Some(path), _) => path.to_string_lossy().into_owned(),
            (None, Some(session)) => {
                if self.bridge.is_none() {
                    match Bridge::start(session.clone()) {
                        Ok(bridge) => self.bridge = Some(bridge),
                        Err(e) => {
                            self.show(Hud::Toast(format!("Could not start external bridge: {e}")));
                            return;
                        }
                    }
                }
                self.bridge.as_ref().map(Bridge::url).unwrap_or_default()
            }
            (None, None) => self.request.url.clone(),
        };
        let done = match choice {
            External::Vlc(vlc) => std::process::Command::new(vlc).arg(&address).spawn().is_ok(),
            External::Default => match &self.local_path {
                Some(_) => platform::shell_open(&address, None),
                None => platform::open_in_default_player(&paths.data, &address),
            },
            External::Copy => {
                ctx.copy_text(address);
                self.show(Hud::Toast("Address copied. Keep this player open while it is used.".into()));
                return;
            }
        };
        if done {
            engine.mpv.set_flag("pause", true);
            self.show(Hud::Toast("Keep this player open while the other app plays".into()));
        } else {
            self.show(Hud::Toast("No compatible external player found".into()));
        }
    }

    /// Draws the screen. Returns `false` when the player should close.
    pub fn ui(&mut self, ui: &mut egui::Ui, engine: &mut Engine, store: &mut Store, paths: &Paths) -> bool {
        let ctx = ui.ctx().clone();
        self.advance(engine, store, &ctx);

        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0, egui::Color32::BLACK);
        if engine.mpv.state.loaded {
            engine.video.render(ui.painter(), area);
            ui.painter().image(
                engine.texture,
                area,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }

        self.sync_subtitles(&engine.mpv, area.size());
        let keep = self.draw_overlay(ui, engine, store, paths, area);
        if self.subtitles != store.data().subtitles && !ctx.input(|i| i.pointer.any_down()) {
            self.subtitles = self.subtitles.clamped();
            let chosen = self.subtitles;
            let _ = store.update(|data| data.subtitles = chosen);
        }

        // Timers and the seek bar need frames even when nothing else happens.
        ctx.request_repaint_after(Duration::from_millis(200));
        keep
    }
}

pub enum External {
    Vlc(PathBuf),
    Default,
    Copy,
}

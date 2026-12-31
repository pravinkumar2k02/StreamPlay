//! A small safe wrapper around libmpv: asynchronous commands in, observed properties out.
//!
//! Every call from the UI thread is asynchronous, as mpv's render API requires of the thread that
//! also draws the video.

pub mod ffi;
pub mod stream;
pub mod video;

use std::collections::VecDeque;
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::Path;
use std::sync::Arc;

use eframe::egui;

use ffi::{Api, MpvHandle};

/// Properties that describe the open file, as opposed to the player.
const PER_FILE: [&str; 12] = [
    "time-pos",
    "duration",
    "paused-for-cache",
    "seeking",
    "eof-reached",
    "core-idle",
    "track-list",
    "video-format",
    "width",
    "height",
    "sub-text",
    "demuxer-cache-time",
];

/// Properties copied into [`State`] whenever they change.
const OBSERVED: [&str; 14] = [
    "time-pos",
    "duration",
    "pause",
    "paused-for-cache",
    "seeking",
    "eof-reached",
    "core-idle",
    "track-list",
    "video-format",
    "width",
    "height",
    "sub-text",
    "demuxer-cache-time",
    "idle-active",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub id: i64,
    pub kind: TrackKind,
    pub title: String,
    pub language: String,
    pub codec: String,
    pub channels: i64,
    pub bitrate: i64,
    pub selected: bool,
    pub external: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrackKind {
    #[default]
    Video,
    Audio,
    Subtitle,
}

#[derive(Debug, Default)]
pub struct State {
    pub time: f64,
    pub duration: f64,
    pub paused: bool,
    pub paused_for_cache: bool,
    pub seeking: bool,
    pub eof_reached: bool,
    pub core_idle: bool,
    pub tracks: Vec<Track>,
    pub video_codec: String,
    pub width: i64,
    pub height: i64,
    pub subtitle_text: String,
    pub cache_time: f64,
    pub idle: bool,
    pub loaded: bool,
    /// Set when a file could not be opened or stopped with an error.
    pub failure: Option<String>,
}

pub struct Mpv {
    api: Arc<Api>,
    handle: *mut MpvHandle,
    pub state: State,
    pub streams: Box<stream::Streams>,
    /// The last few error lines mpv logged, to explain a failure.
    errors: VecDeque<String>,
    wakeup: Box<egui::Context>,
    /// True between a reset and the start of the next file, while news of the last one can still
    /// arrive.
    between_files: bool,
}

fn cstring(text: &str) -> CString {
    CString::new(text.replace('\0', "")).expect("no NUL left")
}

/// # Safety
/// `data` must point to the `egui::Context` owned by the [`Mpv`] that registered this.
pub(crate) unsafe extern "C" fn request_repaint(data: *mut c_void) {
    // SAFETY: the context outlives the mpv handle and the render context.
    unsafe { &*data.cast::<egui::Context>() }.request_repaint();
}

impl Mpv {
    pub fn new(library: &Path, ctx: &egui::Context) -> Result<Self, String> {
        let api = Arc::new(Api::load(library).map_err(|e| format!("Could not load {}: {e}", library.display()))?);
        // SAFETY: plain calls on a fresh handle, with NUL-terminated strings that outlive them.
        unsafe {
            let handle = (api.mpv_create)();
            if handle.is_null() {
                return Err("mpv_create failed".into());
            }
            let mpv = Self {
                api,
                handle,
                state: State::default(),
                streams: Box::default(),
                errors: VecDeque::new(),
                wakeup: Box::new(ctx.clone()),
                between_files: true,
            };
            for (name, value) in [
                // Portable: never read the user's mpv configuration or scripts.
                ("config", "no"),
                ("load-scripts", "no"),
                ("ytdl", "no"),
                ("terminal", "no"),
                ("osc", "no"),
                ("input-default-bindings", "no"),
                ("vo", "libmpv"),
                ("idle", "yes"),
                ("keep-open", "yes"),
                ("audio-client-name", "StreamPlay"),
                ("hwdec", "auto-safe"),
                // About the Android app's 45 s / 96 MB load control.
                ("cache", "yes"),
                ("cache-secs", "45"),
                ("demuxer-max-bytes", "96MiB"),
                ("demuxer-max-back-bytes", "48MiB"),
                ("network-timeout", "30"),
                ("sub-auto", "no"),
                ("audio-file-auto", "no"),
                ("sub-font-size", "36"),
                ("sub-margin-y", "0"),
                ("sub-use-margins", "yes"),
            ] {
                (mpv.api.mpv_set_option_string)(mpv.handle, cstring(name).as_ptr(), cstring(value).as_ptr());
            }
            let code = (mpv.api.mpv_initialize)(mpv.handle);
            if code < 0 {
                return Err(format!("mpv_initialize failed: {}", mpv.api.error_text(code)));
            }
            (mpv.api.mpv_request_log_messages)(mpv.handle, c"error".as_ptr());
            for name in OBSERVED {
                (mpv.api.mpv_observe_property)(mpv.handle, 0, cstring(name).as_ptr(), ffi::MPV_FORMAT_STRING);
            }
            let streams: *const stream::Streams = &*mpv.streams;
            (mpv.api.mpv_stream_cb_add_ro)(
                mpv.handle,
                cstring(stream::PROTOCOL).as_ptr(),
                streams.cast_mut().cast(),
                stream::open,
            );
            let context: *const egui::Context = &*mpv.wakeup;
            (mpv.api.mpv_set_wakeup_callback)(mpv.handle, Some(request_repaint), context.cast_mut().cast());
            Ok(mpv)
        }
    }

    pub(crate) fn api(&self) -> Arc<Api> {
        self.api.clone()
    }

    pub(crate) fn handle(&self) -> *mut MpvHandle {
        self.handle
    }

    pub fn command(&self, arguments: &[&str]) {
        let owned: Vec<CString> = arguments.iter().map(|a| cstring(a)).collect();
        let mut pointers: Vec<*const c_char> = owned.iter().map(|a| a.as_ptr()).collect();
        pointers.push(std::ptr::null());
        // SAFETY: a NULL-terminated array of strings; mpv copies them before returning.
        unsafe { (self.api.mpv_command_async)(self.handle, 0, pointers.as_ptr()) };
    }

    pub fn set(&self, name: &str, value: &str) {
        let value = cstring(value);
        let mut pointer = value.as_ptr();
        // SAFETY: for MPV_FORMAT_STRING the data is a `char **`; mpv copies it before returning.
        unsafe {
            (self.api.mpv_set_property_async)(
                self.handle,
                0,
                cstring(name).as_ptr(),
                ffi::MPV_FORMAT_STRING,
                std::ptr::from_mut(&mut pointer).cast(),
            )
        };
    }

    pub fn set_flag(&self, name: &str, value: bool) {
        self.set(name, if value { "yes" } else { "no" });
    }

    /// Forgets the last file's state before loading another. Call it just before the load.
    pub fn reset_state(&mut self) {
        // Whatever is already queued belongs to the old file.
        self.poll();
        self.state = State { paused: self.state.paused, ..State::default() };
        self.errors.clear();
        self.between_files = true;
    }

    pub fn poll(&mut self) {
        loop {
            // SAFETY: with a zero timeout mpv returns at once; the event is valid until the next call.
            let event = unsafe { &*(self.api.mpv_wait_event)(self.handle, 0.0) };
            match event.event_id {
                ffi::MPV_EVENT_NONE | ffi::MPV_EVENT_SHUTDOWN => break,
                ffi::MPV_EVENT_START_FILE => self.between_files = false,
                ffi::MPV_EVENT_FILE_LOADED => self.state.loaded = !self.between_files,
                ffi::MPV_EVENT_PROPERTY_CHANGE => {
                    // SAFETY: the data of this event is an mpv_event_property.
                    let property = unsafe { &*event.data.cast::<ffi::MpvEventProperty>() };
                    // SAFETY: the name is a NUL-terminated string.
                    let name = unsafe { CStr::from_ptr(property.name) }.to_string_lossy().into_owned();
                    let value = (property.format == ffi::MPV_FORMAT_STRING && !property.data.is_null()).then(|| {
                        // SAFETY: for MPV_FORMAT_STRING the data is a `char **`.
                        unsafe { CStr::from_ptr(*property.data.cast::<*const c_char>()) }.to_string_lossy().into_owned()
                    });
                    if !(self.between_files && PER_FILE.contains(&name.as_str())) {
                        self.state.apply(&name, value.as_deref());
                    }
                }
                ffi::MPV_EVENT_LOG_MESSAGE => {
                    // SAFETY: the data of this event is an mpv_event_log_message of C strings.
                    let line = unsafe {
                        let message = &*event.data.cast::<ffi::MpvEventLogMessage>();
                        format!(
                            "{}: {}",
                            CStr::from_ptr(message.prefix).to_string_lossy(),
                            CStr::from_ptr(message.text).to_string_lossy().trim_end()
                        )
                    };
                    self.errors.push_back(line);
                    if self.errors.len() > 4 {
                        self.errors.pop_front();
                    }
                }
                ffi::MPV_EVENT_END_FILE => {
                    // SAFETY: the data of this event starts with the reason and error fields.
                    let end = unsafe { &*event.data.cast::<ffi::MpvEventEndFile>() };
                    if end.reason == ffi::MPV_END_FILE_REASON_ERROR && !self.between_files {
                        let mut text = format!("Could not play stream ({}).", self.api.error_text(end.error));
                        if let Some(last) = self.errors.back() {
                            text.push('\n');
                            text.push_str(last);
                        }
                        self.state.failure = Some(text);
                    }
                }
                _ => {}
            }
        }
    }
}

impl State {
    fn apply(&mut self, name: &str, value: Option<&str>) {
        let number = || value.and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
        let integer = || value.and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
        let flag = || value == Some("yes");
        match name {
            // These two keep their last value when mpv cannot tell, as while it seeks or after an
            // error, so that progress is not saved as zero.
            "time-pos" if value.is_some() => self.time = number().max(0.0),
            "duration" if value.is_some() => self.duration = number().max(0.0),
            "pause" => self.paused = flag(),
            "paused-for-cache" => self.paused_for_cache = flag(),
            "seeking" => self.seeking = flag(),
            "eof-reached" => self.eof_reached = flag(),
            "core-idle" => self.core_idle = flag(),
            "track-list" => self.tracks = parse_tracks(value.unwrap_or("[]")),
            "video-format" => self.video_codec = value.unwrap_or("").to_owned(),
            "width" => self.width = integer(),
            "height" => self.height = integer(),
            "sub-text" => self.subtitle_text = value.unwrap_or("").to_owned(),
            "demuxer-cache-time" => self.cache_time = number().max(0.0),
            "idle-active" => self.idle = flag(),
            _ => {}
        }
    }
}

fn parse_tracks(json: &str) -> Vec<Track> {
    let Ok(serde_json::Value::Array(entries)) = serde_json::from_str(json) else { return Vec::new() };
    entries
        .iter()
        .filter_map(|entry| {
            let text = |key: &str| entry[key].as_str().unwrap_or("").to_owned();
            let number = |key: &str| entry[key].as_i64().unwrap_or(0);
            let kind = match entry["type"].as_str()? {
                "video" => TrackKind::Video,
                "audio" => TrackKind::Audio,
                "sub" => TrackKind::Subtitle,
                _ => return None,
            };
            Some(Track {
                id: entry["id"].as_i64()?,
                kind,
                title: text("title"),
                language: text("lang"),
                codec: text("codec"),
                channels: number("demux-channel-count"),
                bitrate: number("demux-bitrate"),
                selected: entry["selected"].as_bool().unwrap_or(false),
                external: entry["external"].as_bool().unwrap_or(false),
            })
        })
        .collect()
}

impl Drop for Mpv {
    fn drop(&mut self) {
        // SAFETY: the render context has been freed by its owner, which must drop first.
        unsafe {
            (self.api.mpv_set_wakeup_callback)(self.handle, None, std::ptr::null_mut());
            (self.api.mpv_terminate_destroy)(self.handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mpv_track_list_json() {
        let tracks = parse_tracks(
            r#"[{"id":1,"type":"video","codec":"vp9","selected":true},
                {"id":2,"type":"audio","lang":"tam","title":"Mix","codec":"ac3","demux-channel-count":6,"demux-bitrate":448000},
                {"id":1,"type":"sub","codec":"subrip","external":true}]"#,
        );
        assert_eq!(tracks.len(), 3);
        assert_eq!(tracks[1].kind, TrackKind::Audio);
        assert_eq!((tracks[1].channels, tracks[1].bitrate), (6, 448_000));
        assert!(tracks[2].external && tracks[2].kind == TrackKind::Subtitle);
    }
}

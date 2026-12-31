//! Settings and the recent-streams list, kept in one JSON file beside the program.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::request::StreamRequest;

pub const MAX_RECENTS: usize = 30;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum EdgeStyle {
    #[default]
    Outline,
    DropShadow,
    None,
}

impl EdgeStyle {
    pub const ALL: [Self; 3] = [Self::Outline, Self::DropShadow, Self::None];

    pub fn label(self) -> &'static str {
        match self {
            Self::Outline => "Outline",
            Self::DropShadow => "Shadow",
            Self::None => "None",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextColor {
    #[default]
    White,
    Yellow,
    Cyan,
    Green,
}

impl TextColor {
    pub const ALL: [Self; 4] = [Self::White, Self::Yellow, Self::Cyan, Self::Green];

    pub fn label(self) -> &'static str {
        match self {
            Self::White => "White",
            Self::Yellow => "Yellow",
            Self::Cyan => "Cyan",
            Self::Green => "Green",
        }
    }

    pub fn rgb(self) -> [u8; 3] {
        match self {
            Self::White => [0xFF, 0xFF, 0xFF],
            Self::Yellow => [0xFF, 0xEB, 0x3B],
            Self::Cyan => [0x4D, 0xD0, 0xE1],
            Self::Green => [0x81, 0xC7, 0x84],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubtitleSettings {
    pub background_opacity: f32,
    pub text_size_scale: f32,
    /// 0 is the top of the picture, 1 the bottom.
    pub vertical_position: f32,
    /// 0 is the left edge, 1 the right.
    pub horizontal_position: f32,
    pub text_color: TextColor,
    pub edge_style: EdgeStyle,
    /// Keep the styling written into ASS/SSA tracks.
    pub original_ass_styling: bool,
}

impl Default for SubtitleSettings {
    fn default() -> Self {
        Self {
            background_opacity: 0.0,
            text_size_scale: 1.0,
            vertical_position: 0.90,
            horizontal_position: 0.50,
            text_color: TextColor::White,
            edge_style: EdgeStyle::Outline,
            original_ass_styling: false,
        }
    }
}

impl SubtitleSettings {
    pub fn clamped(self) -> Self {
        let clamp = |v: f32, lo: f32, hi: f32, fallback: f32| if v.is_finite() { v.clamp(lo, hi) } else { fallback };
        Self {
            background_opacity: clamp(self.background_opacity, 0.0, 0.95, 0.0),
            text_size_scale: clamp(self.text_size_scale, 0.60, 2.00, 1.0),
            vertical_position: clamp(self.vertical_position, 0.06, 0.95, 0.90),
            horizontal_position: clamp(self.horizontal_position, 0.10, 0.90, 0.50),
            ..self
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecentStream {
    pub request: StreamRequest,
    pub display_title: String,
    pub container_label: String,
    pub last_position_ms: u64,
    pub duration_ms: u64,
    pub last_played_epoch_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    pub theme: ThemeMode,
    pub subtitles: SubtitleSettings,
    pub volume: u8,
    pub recents: Vec<RecentStream>,
}

impl Default for Data {
    fn default() -> Self {
        Self { theme: ThemeMode::Dark, subtitles: SubtitleSettings::default(), volume: 100, recents: Vec::new() }
    }
}

pub fn now_epoch_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

pub struct Store {
    path: PathBuf,
    data: Data,
}

impl Store {
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let data = load(&path).unwrap_or_default();
        Self { path, data }
    }

    pub fn data(&self) -> &Data {
        &self.data
    }

    /// Re-reads the file first, so a second window's changes are not overwritten.
    pub fn update(&mut self, change: impl FnOnce(&mut Data)) -> io::Result<()> {
        if let Some(on_disk) = load(&self.path) {
            self.data = on_disk;
        }
        change(&mut self.data);
        self.data.subtitles = self.data.subtitles.clamped();
        self.data.volume = self.data.volume.min(100);
        self.save()
    }

    fn save(&self) -> io::Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temporary = self.path.with_extension("json.tmp");
        fs::write(&temporary, serde_json::to_vec_pretty(&self.data).map_err(io::Error::other)?)?;
        fs::rename(&temporary, &self.path)
    }

    /// Adds a stream, or refreshes it while keeping the saved position.
    pub fn save_or_update_stream(&mut self, mut entry: RecentStream) -> io::Result<()> {
        self.update(|data| {
            if let Some(index) = data.recents.iter().position(|r| r.request.url == entry.request.url) {
                let existing = data.recents.remove(index);
                if entry.last_position_ms == 0 {
                    entry.last_position_ms = existing.last_position_ms;
                }
                if entry.duration_ms == 0 {
                    entry.duration_ms = existing.duration_ms;
                }
            }
            data.recents.insert(0, entry);
            data.recents.sort_by_key(|r| std::cmp::Reverse(r.last_played_epoch_ms));
            data.recents.truncate(MAX_RECENTS);
        })
    }

    pub fn update_progress(&mut self, url: &str, position_ms: u64, duration_ms: u64) -> io::Result<()> {
        self.update(|data| {
            if let Some(entry) = data.recents.iter_mut().find(|r| r.request.url == url) {
                entry.last_position_ms = position_ms;
                if duration_ms > 0 {
                    entry.duration_ms = duration_ms;
                }
                entry.last_played_epoch_ms = now_epoch_ms();
            }
            data.recents.sort_by_key(|r| std::cmp::Reverse(r.last_played_epoch_ms));
        })
    }

    pub fn remove_stream(&mut self, url: &str) -> io::Result<()> {
        self.update(|data| data.recents.retain(|r| r.request.url != url))
    }

    pub fn clear_history(&mut self) -> io::Result<()> {
        self.update(|data| data.recents.clear())
    }
}

fn load(path: &Path) -> Option<Data> {
    let data: Data = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    Some(Data { subtitles: data.subtitles.clamped(), ..data })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(name: &str) -> Store {
        let path = std::env::temp_dir().join(format!("sp_store_{name}_{}.json", std::process::id()));
        let _ = fs::remove_file(&path);
        Store::open(path)
    }

    fn entry(url: &str, played: u64) -> RecentStream {
        RecentStream {
            request: StreamRequest::new(url),
            display_title: url.into(),
            container_label: "MKV".into(),
            last_played_epoch_ms: played,
            ..RecentStream::default()
        }
    }

    #[test]
    fn subtitle_settings_default_and_clamp() {
        let defaults = SubtitleSettings::default();
        assert_eq!(defaults.background_opacity, 0.0);
        assert_eq!(defaults.vertical_position, 0.90);
        let wild = SubtitleSettings {
            background_opacity: 4.0,
            text_size_scale: 0.1,
            vertical_position: -1.0,
            horizontal_position: f32::NAN,
            ..defaults
        }
        .clamped();
        assert_eq!(wild.background_opacity, 0.95);
        assert_eq!(wild.text_size_scale, 0.60);
        assert_eq!(wild.vertical_position, 0.06);
        assert_eq!(wild.horizontal_position, 0.50);
    }

    #[test]
    fn keeps_position_on_replay_orders_by_time_and_caps_the_list() {
        let mut store = temp_store("recents");
        store.save_or_update_stream(entry("http://a", 1)).unwrap();
        store.update_progress("http://a", 5_000, 60_000).unwrap();
        store.save_or_update_stream(entry("http://a", now_epoch_ms())).unwrap();
        assert_eq!(store.data().recents.len(), 1);
        assert_eq!(store.data().recents[0].last_position_ms, 5_000);
        assert_eq!(store.data().recents[0].duration_ms, 60_000);

        for i in 0..40 {
            store.save_or_update_stream(entry(&format!("http://n{i}"), now_epoch_ms() + i)).unwrap();
        }
        assert_eq!(store.data().recents.len(), MAX_RECENTS);
        assert_eq!(store.data().recents[0].request.url, "http://n39");

        // What was written is what a new start reads.
        let reopened = Store::open(store.path.clone());
        assert_eq!(reopened.data(), store.data());
        store.remove_stream("http://n39").unwrap();
        assert_eq!(store.data().recents[0].request.url, "http://n38");
        store.clear_history().unwrap();
        assert!(store.data().recents.is_empty());
        let _ = fs::remove_file(&store.path);
    }
}

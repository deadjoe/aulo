//! The few choices a person can make in Settings, saved in Aulo's data folder.
//! Everything has a default that is right for most people, so a missing or
//! unreadable file simply means "the defaults".

use crate::Held;
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tauri::Manager;

const FILE: &str = "settings.json";

/// How long the music engine stays loaded after the last song.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum KeepReady {
    /// Give the memory back ten minutes after the last song.
    #[default]
    SaveMemory,
    /// Stay loaded until Aulo quits, so the next song starts sooner.
    Faster,
}

impl KeepReady {
    /// None: never unload while Aulo runs.
    pub fn idle_limit(self) -> Option<Duration> {
        match self {
            Self::SaveMemory => Some(Duration::from_secs(600)),
            Self::Faster => None,
        }
    }
}

/// How lyrics look in song videos (Settings › Lyrics in videos).
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LyricsStyle {
    /// The line being sung, large and centred, with the next one waiting below.
    #[default]
    Focus,
    /// The line lights up as it is sung.
    Sweep,
    /// Three lines that scroll, like a music app's lyrics page.
    Roll,
    /// One small line near the bottom, like film subtitles.
    Caption,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub format: crate::FormatVersion,
    /// A system notification when a song finishes or fails while Aulo is in the background.
    pub notify_when_done: bool,
    pub keep_ready: KeepReady,
    /// Delete songs that have been in Aulo's Trash this many days; None keeps them.
    pub empty_trash_after_days: Option<u32>,
    /// Write each song's title on its cover in downloads, shares and the song page.
    pub cover_titles: bool,
    /// Show a song's lyrics, timed to the singing, in the videos Aulo makes.
    pub video_lyrics: bool,
    pub lyrics_style: LyricsStyle,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            format: crate::FormatVersion::CURRENT,
            notify_when_done: true,
            keep_ready: KeepReady::SaveMemory,
            empty_trash_after_days: None,
            cover_titles: false,
            video_lyrics: false,
            lyrics_style: LyricsStyle::Focus,
        }
    }
}

/// The only Trash periods Settings offers.
pub const TRASH_PERIODS: [u32; 1] = [30];

impl Settings {
    fn valid(&self) -> bool {
        self.empty_trash_after_days
            .is_none_or(|days| TRASH_PERIODS.contains(&days))
    }
}

/// The saved settings. A file Aulo can't use is set aside (see storage); a choice
/// Settings no longer offers goes back to its default, and the rest is kept.
pub fn load(base: &Path) -> Settings {
    let mut settings =
        crate::storage::read::<Settings>(&base.join(FILE), crate::storage::Kind::Settings)
            .unwrap_or_default();
    if !settings.valid() {
        settings.empty_trash_after_days = Settings::default().empty_trash_after_days;
    }
    settings
}

pub fn save(base: &Path, settings: &Settings) -> Result<(), String> {
    crate::storage::save(&base.join(FILE), settings, crate::storage::Kind::Settings)
}

/// The current settings, read once and kept in memory.
#[derive(Default)]
pub struct SettingsStore(Mutex<Option<Settings>>);

fn base(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    crate::data_dir(app)
}

impl SettingsStore {
    pub fn get(&self, app: &tauri::AppHandle) -> Settings {
        let mut current = self.0.held();
        if current.is_none() {
            *current = Some(base(app).map(|b| load(&b)).unwrap_or_default());
        }
        current.clone().unwrap()
    }
}

/// The settings as Aulo uses them now.
pub fn current(app: &tauri::AppHandle) -> Settings {
    app.state::<SettingsStore>().get(app)
}

#[tauri::command]
pub fn get_settings(app: tauri::AppHandle) -> Settings {
    current(&app)
}

/// Save new settings and apply them at once.
#[tauri::command]
pub fn update_settings(app: tauri::AppHandle, settings: Settings) -> Result<Settings, String> {
    if !settings.valid() {
        return Err("That choice isn’t available.".into());
    }
    {
        let store = app.state::<SettingsStore>();
        let mut current = store.0.held();
        save(&base(&app)?, &settings)?;
        *current = Some(settings.clone());
    }
    let songs = app.state::<crate::songs::SongService>();
    songs.apply_settings(&settings);
    songs.empty_expired_trash(&app);
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn missing_or_damaged_settings_mean_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let defaults = load(dir.path());
        assert!(defaults.notify_when_done);
        assert_eq!(defaults.keep_ready, KeepReady::SaveMemory);
        assert_eq!(defaults.empty_trash_after_days, None);
        assert!(!defaults.cover_titles);
        assert!(!defaults.video_lyrics);
        assert_eq!(defaults.lyrics_style, LyricsStyle::Focus);
        // A damaged file is kept aside, and settings can be changed again.
        fs::write(dir.path().join(FILE), b"{not json").unwrap();
        assert_eq!(load(dir.path()), Settings::default());
        let chosen = Settings {
            cover_titles: true,
            ..Settings::default()
        };
        save(dir.path(), &chosen).unwrap();
        assert_eq!(load(dir.path()), chosen);
        let kept: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p != &dir.path().join(FILE))
            .collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(fs::read(&kept[0]).unwrap(), b"{not json");
        // A value Settings never offers goes back to its default; the rest stays,
        // and saving still works.
        fs::write(
            dir.path().join(FILE),
            br#"{"emptyTrashAfterDays":1,"coverTitles":true}"#,
        )
        .unwrap();
        let loaded = load(dir.path());
        assert_eq!(loaded.empty_trash_after_days, None);
        assert!(loaded.cover_titles);
        save(dir.path(), &defaults).unwrap();
        assert_eq!(load(dir.path()), defaults);
    }

    #[test]
    fn settings_round_trip_and_unknown_fields_keep_their_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let chosen = Settings {
            format: crate::FormatVersion::CURRENT,
            notify_when_done: false,
            keep_ready: KeepReady::Faster,
            empty_trash_after_days: Some(30),
            cover_titles: true,
            video_lyrics: true,
            lyrics_style: LyricsStyle::Roll,
        };
        save(dir.path(), &chosen).unwrap();
        assert_eq!(load(dir.path()), chosen);
        let json: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.path().join(FILE)).unwrap()).unwrap();
        assert_eq!(json["keepReady"], "faster");
        assert_eq!(
            (&json["videoLyrics"], &json["lyricsStyle"]),
            (&true.into(), &"roll".into())
        );
        fs::write(
            dir.path().join(FILE),
            br#"{"keepReady":"faster","future":1}"#,
        )
        .unwrap();
        let partial = load(dir.path());
        assert_eq!(partial.keep_ready, KeepReady::Faster);
        assert!(partial.notify_when_done);
    }

    #[test]
    fn keeping_ready_controls_how_long_the_engine_stays_loaded() {
        assert_eq!(
            KeepReady::SaveMemory.idle_limit(),
            Some(Duration::from_secs(600))
        );
        assert_eq!(KeepReady::Faster.idle_limit(), None);
    }
}

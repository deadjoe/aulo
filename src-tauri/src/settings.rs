//! The few choices a person can make in Settings, saved in Aulo's data folder.
//! Everything has a default that is right for most people, so a missing file means
//! "the defaults", and a choice that can't be used goes back to its own default
//! while the others are kept. A file that can't be read at the moment is never
//! replaced by defaults (see `update_settings`).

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
    /// Download new versions of Aulo by themselves and install them when Aulo quits.
    pub auto_update: bool,
    /// Get new versions before everyone else.
    pub beta_updates: bool,
    /// Send a daily report of anonymous usage statistics (`usage`).
    pub usage_stats: bool,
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
            auto_update: true,
            beta_updates: false,
            usage_stats: true,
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

/// The file as it is, before each choice is checked on its own.
#[derive(Default, Deserialize)]
#[serde(transparent)]
struct Saved(serde_json::Map<String, serde_json::Value>);

impl Saved {
    /// Each choice that can be used, the default for any that can't.
    fn settings(&self) -> Settings {
        fn take<T: serde::de::DeserializeOwned>(saved: &Saved, key: &str, into: &mut T) {
            if let Some(value) = saved.0.get(key) {
                if let Ok(chosen) = T::deserialize(value) {
                    *into = chosen;
                }
            }
        }
        let mut settings = Settings::default();
        take(self, "notifyWhenDone", &mut settings.notify_when_done);
        take(self, "keepReady", &mut settings.keep_ready);
        take(
            self,
            "emptyTrashAfterDays",
            &mut settings.empty_trash_after_days,
        );
        take(self, "coverTitles", &mut settings.cover_titles);
        take(self, "videoLyrics", &mut settings.video_lyrics);
        take(self, "lyricsStyle", &mut settings.lyrics_style);
        take(self, "autoUpdate", &mut settings.auto_update);
        take(self, "betaUpdates", &mut settings.beta_updates);
        take(self, "usageStats", &mut settings.usage_stats);
        if !settings.valid() {
            settings.empty_trash_after_days = Settings::default().empty_trash_after_days;
        }
        settings
    }
}

/// The saved settings. A file that isn't settings at all is set aside (see storage);
/// a choice Settings no longer offers goes back to its default, and the rest is kept.
/// An error only when the file can't be read now: then nothing may replace it.
pub fn load(base: &Path) -> Result<Settings, String> {
    crate::storage::read::<Saved>(&base.join(FILE), crate::storage::Kind::Settings)
        .map(|saved| saved.settings())
}

pub fn save(base: &Path, settings: &Settings) -> Result<(), String> {
    crate::storage::save_checked::<Saved, _>(
        &base.join(FILE),
        settings,
        crate::storage::Kind::Settings,
    )
}

/// The current settings, read once and kept in memory. Nothing is kept while the
/// file can't be read, so the next use reads it again.
#[derive(Default)]
pub struct SettingsStore(Mutex<Option<Settings>>);

fn base(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    crate::data_dir(app)
}

impl SettingsStore {
    pub fn get(&self, app: &tauri::AppHandle) -> Settings {
        let mut current = self.0.held();
        if current.is_none() {
            *current = base(app).and_then(|b| load(&b)).ok();
        }
        // Until the file can be read, Aulo behaves as if nothing was chosen.
        current.clone().unwrap_or_default()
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

/// Save `settings` and keep them as the current ones.
fn change(store: &SettingsStore, base: &Path, settings: &Settings) -> Result<(), String> {
    let mut current = store.0.held();
    if current.is_none() {
        // The window showed defaults, not the saved choices; writing them now would
        // replace every other choice. Read the file and let the person see the real
        // settings before changing one.
        *current = Some(load(base)?);
        return Err(RELOADED.into());
    }
    save(base, settings)?;
    *current = Some(settings.clone());
    Ok(())
}

/// Told when settings could only be read again just now.
pub const RELOADED: &str =
    "Aulo has just read your saved settings again. Check them and make that change again.";

/// Save new settings and apply them at once.
#[tauri::command]
pub fn update_settings(app: tauri::AppHandle, settings: Settings) -> Result<Settings, String> {
    if !settings.valid() {
        return Err("That choice isn’t available.".into());
    }
    let sharing = current(&app).usage_stats;
    change(&app.state::<SettingsStore>(), &base(&app)?, &settings)?;
    if sharing != settings.usage_stats {
        crate::usage::sharing_changed(&app);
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
        let defaults = load(dir.path()).unwrap();
        assert!(defaults.notify_when_done);
        assert_eq!(defaults.keep_ready, KeepReady::SaveMemory);
        assert_eq!(defaults.empty_trash_after_days, None);
        assert!(!defaults.cover_titles);
        assert!(!defaults.video_lyrics);
        assert_eq!(defaults.lyrics_style, LyricsStyle::Focus);
        // A damaged file is kept aside, and settings can be changed again.
        fs::write(dir.path().join(FILE), b"{not json").unwrap();
        assert_eq!(load(dir.path()).unwrap(), Settings::default());
        let chosen = Settings {
            cover_titles: true,
            ..Settings::default()
        };
        save(dir.path(), &chosen).unwrap();
        assert_eq!(load(dir.path()).unwrap(), chosen);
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
        let loaded = load(dir.path()).unwrap();
        assert_eq!(loaded.empty_trash_after_days, None);
        assert!(loaded.cover_titles);
        save(dir.path(), &defaults).unwrap();
        assert_eq!(load(dir.path()).unwrap(), defaults);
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
            auto_update: false,
            beta_updates: true,
            usage_stats: false,
        };
        save(dir.path(), &chosen).unwrap();
        assert_eq!(load(dir.path()).unwrap(), chosen);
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
        let partial = load(dir.path()).unwrap();
        assert_eq!(partial.keep_ready, KeepReady::Faster);
        assert!(partial.notify_when_done);
        // Updates install by themselves unless the person turned that off.
        assert!(partial.auto_update);
        assert!(!partial.beta_updates);
        assert!(partial.usage_stats);
    }

    #[test]
    fn one_choice_from_another_version_resets_only_that_choice() {
        let dir = tempfile::tempdir().unwrap();
        for (key, bad) in [
            ("emptyTrashAfterDays", "1"),
            ("emptyTrashAfterDays", "-1"),
            ("emptyTrashAfterDays", "\"30\""),
            ("keepReady", "\"legacy\""),
            ("lyricsStyle", "\"legacy\""),
            ("notifyWhenDone", "\"yes\""),
            ("coverTitles", "null"),
        ] {
            let mut file = serde_json::json!({
                "format": 1,
                "notifyWhenDone": false,
                "keepReady": "faster",
                "emptyTrashAfterDays": 30,
                "coverTitles": true,
                "videoLyrics": true,
                "lyricsStyle": "roll",
            });
            file[key] = serde_json::from_str(bad).unwrap();
            let bytes = serde_json::to_vec(&file).unwrap();
            fs::write(dir.path().join(FILE), &bytes).unwrap();
            let loaded = load(dir.path()).unwrap();
            let mut expected = Settings {
                format: crate::FormatVersion::CURRENT,
                notify_when_done: false,
                keep_ready: KeepReady::Faster,
                empty_trash_after_days: Some(30),
                cover_titles: true,
                video_lyrics: true,
                lyrics_style: LyricsStyle::Roll,
                ..Settings::default()
            };
            let defaults = Settings::default();
            match key {
                "emptyTrashAfterDays" => {
                    expected.empty_trash_after_days = defaults.empty_trash_after_days
                }
                "keepReady" => expected.keep_ready = defaults.keep_ready,
                "lyricsStyle" => expected.lyrics_style = defaults.lyrics_style,
                "notifyWhenDone" => expected.notify_when_done = defaults.notify_when_done,
                "coverTitles" => expected.cover_titles = defaults.cover_titles,
                _ => unreachable!(),
            }
            assert_eq!(loaded, expected, "{key}: {bad}");
            // Not damage: the file stays where it is, and saving doesn't set it aside.
            assert_eq!(fs::read(dir.path().join(FILE)).unwrap(), bytes);
            save(dir.path(), &loaded).unwrap();
            assert_eq!(load(dir.path()).unwrap(), loaded);
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "{key}");
        }
    }

    #[test]
    fn settings_that_cant_be_read_now_are_never_replaced_by_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let chosen = Settings {
            notify_when_done: false,
            keep_ready: KeepReady::Faster,
            cover_titles: true,
            ..Settings::default()
        };
        save(dir.path(), &chosen).unwrap();
        let saved = fs::read(dir.path().join(FILE)).unwrap();
        // Aulo starts while the file can't be read (here: a folder stands in its way).
        let aside = dir.path().join("moved-away");
        fs::rename(dir.path().join(FILE), &aside).unwrap();
        fs::create_dir(dir.path().join(FILE)).unwrap();
        let store = SettingsStore::default();
        assert!(load(dir.path()).is_err());
        *store.0.held() = load(dir.path()).ok();
        let shown = store.0.held().clone().unwrap_or_default();
        assert_eq!(shown, Settings::default());
        // Still unreadable: the change is refused and nothing is written.
        let one_change = Settings {
            video_lyrics: true,
            ..shown.clone()
        };
        assert!(change(&store, dir.path(), &one_change).is_err());
        assert!(dir.path().join(FILE).is_dir());
        // The file can be read again: the defaults shown must not replace it.
        fs::remove_dir(dir.path().join(FILE)).unwrap();
        fs::rename(&aside, dir.path().join(FILE)).unwrap();
        assert_eq!(
            change(&store, dir.path(), &one_change).unwrap_err(),
            RELOADED
        );
        assert_eq!(fs::read(dir.path().join(FILE)).unwrap(), saved);
        assert_eq!(store.0.held().clone(), Some(chosen.clone()));
        // Made again from the real settings, the change is saved with the others.
        let real_change = Settings {
            video_lyrics: true,
            ..chosen
        };
        change(&store, dir.path(), &real_change).unwrap();
        assert_eq!(load(dir.path()).unwrap(), real_change);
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

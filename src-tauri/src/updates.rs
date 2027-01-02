//! New versions of Aulo: looked for at most once a day, two minutes after Aulo opens
//! when the last look was a day ago or more, downloaded in the background, and installed when Aulo quits or the person chooses
//! Restart now. Never while a song is being made, the models download or a video is
//! being made.
//!
//! Each look asks updates.aulo.studio for this version, platform, update channel and a
//! number from 0 to 99 this computer picked once at random (for releasing to part of
//! everyone first); nothing else about the person or the computer is sent. What's
//! downloaded is installed only when its signature matches the key built into Aulo
//! (`plugins.updater.pubkey` in tauri.conf.json).
use crate::Held;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

/// The update service. `{{…}}` is filled in by the updater.
const ENDPOINT: &str =
    "https://updates.aulo.studio/v1/check/{{target}}/{{arch}}/{{current_version}}";
/// The first look after Aulo opens, and how often it looks after that. Opening Aulo
/// again within a day doesn't look again, so the update service hears from each
/// computer about once a day (docs/RELEASING.md counts those looks).
const FIRST_CHECK: Duration = Duration::from_secs(2 * 60);
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// After a look that failed (no connection, say), the next one comes sooner.
const RETRY: Duration = Duration::from_secs(60 * 60);
/// The question to the update service is small: no answer in this long is a failure.
const CHECK_TIMEOUT: Duration = Duration::from_secs(30);
/// A package may take as long as the connection needs, but not stand still this long.
const STALL: Duration = Duration::from_secs(60);
/// This computer's lasting choices for updates, in the data folder.
const STATE: &str = "state.json";

/// What Settings shows about updates.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    /// off (this build doesn't update itself), idle, checking, upToDate, available,
    /// downloading, ready or failed.
    pub state: &'static str,
    /// The new version, once one is known.
    pub version: Option<String>,
    pub downloaded: u64,
    pub total: u64,
    /// What went wrong, or what the person should know, in their words.
    pub message: Option<String>,
    /// When Aulo last heard from the update service (ms since 1970).
    pub checked_at: Option<u64>,
}

impl UpdateStatus {
    fn new(state: &'static str) -> Self {
        Self {
            state,
            version: None,
            downloaded: 0,
            total: 0,
            message: None,
            checked_at: None,
        }
    }
}

/// An update that is downloaded, checked and ready to install.
struct Pending {
    update: Update,
    package: PathBuf,
}

struct Inner {
    status: UpdateStatus,
    pending: Option<Pending>,
    /// A look or a download is running.
    working: bool,
}

#[derive(Clone)]
pub struct Updates(Arc<Mutex<Inner>>);

impl Default for Updates {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Inner {
            status: UpdateStatus::new("idle"),
            pending: None,
            working: false,
        })))
    }
}

/// This computer's lasting choices: its number for staged releases, and when it last
/// heard from the update service.
#[derive(Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    bucket: Option<u8>,
    checked_at: Option<u64>,
}

fn folder(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(crate::data_dir(app)?.join("updates"))
}

fn read_saved(folder: &Path) -> Saved {
    fs::read(folder.join(STATE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_saved(folder: &Path, saved: &Saved) {
    let _ = fs::create_dir_all(folder);
    if let Ok(json) = serde_json::to_vec_pretty(saved) {
        let temp = folder.join("state.json.partial");
        if fs::write(&temp, json).is_ok() {
            let _ = fs::rename(&temp, folder.join(STATE));
        }
    }
}

/// This computer's number from 0 to 99, picked at random the first time.
fn bucket(folder: &Path) -> u8 {
    let mut saved = read_saved(folder);
    if let Some(bucket) = saved.bucket.filter(|b| *b < 100) {
        return bucket;
    }
    let bucket = (uuid::Uuid::new_v4().as_u128() % 100) as u8;
    saved.bucket = Some(bucket);
    write_saved(folder, &saved);
    bucket
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The address asked, with the channel and this computer's number.
fn endpoint(beta: bool, bucket: u8) -> String {
    let channel = if beta { "beta" } else { "stable" };
    format!("{ENDPOINT}?channel={channel}&bucket={bucket}")
}

/// Whether this build can update itself: a release build that carries the update key.
/// Builds made on a developer's computer have no key and never look.
pub fn configured(app: &tauri::AppHandle) -> bool {
    !cfg!(debug_assertions) && has_key(app.config().plugins.0.get("updater"))
}

fn has_key(updater: Option<&serde_json::Value>) -> bool {
    updater
        .and_then(|u| u.get("pubkey"))
        .and_then(|k| k.as_str())
        .is_some_and(|k| !k.trim().is_empty())
}

/// A line in logs/updates.log, for a problem report. No addresses or personal paths.
pub fn note(app: &tauri::AppHandle, line: &str) {
    let Ok(base) = crate::data_dir(app) else {
        return;
    };
    let logs = base.join("logs");
    let _ = fs::create_dir_all(&logs);
    let path = logs.join("updates.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() > 256 * 1024) {
        let _ = fs::rename(&path, logs.join("updates.previous.log"));
    }
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{} {line}", crate::support::utc(now_ms()));
    }
}

impl Updates {
    fn set(&self, app: &tauri::AppHandle, change: impl FnOnce(&mut UpdateStatus)) {
        let status = {
            let mut inner = self.0.held();
            change(&mut inner.status);
            inner.status.clone()
        };
        let _ = app.emit("update-status", status);
    }

    pub fn status(&self) -> UpdateStatus {
        self.0.held().status.clone()
    }

    /// Claim the one look or download that may run at a time.
    fn claim(&self) -> bool {
        let mut inner = self.0.held();
        if inner.working {
            return false;
        }
        inner.working = true;
        true
    }

    fn release(&self) {
        self.0.held().working = false;
    }

    fn ready(&self) -> bool {
        self.0.held().pending.is_some()
    }
}

/// Why Aulo can't restart for an update right now, if it can't.
fn busy(app: &tauri::AppHandle) -> Option<&'static str> {
    if app.state::<crate::songs::SongService>().generating() {
        Some("Aulo will update when the songs being made are finished, or when you quit.")
    } else if crate::models::downloading(&app.state::<crate::models::ModelManager>()) {
        Some("Aulo will update when the music models finish downloading, or when you quit.")
    } else if app.state::<crate::video::VideoJobs>().active() {
        Some("Aulo will update when the video is finished, or when you quit.")
    } else {
        None
    }
}

/// Where a look went wrong, which decides what Settings says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// The update service couldn't be asked, or gave no usable answer.
    Check,
    /// A new version was found but its package or engine files didn't download.
    Download,
    /// The package downloaded but its signature didn't match: it isn't kept.
    Damaged,
    /// Anything else, such as the data folder.
    Other,
}

#[derive(Debug)]
struct Failure {
    stage: Stage,
    version: Option<String>,
    detail: String,
}

impl Failure {
    fn at(stage: Stage, version: Option<&str>) -> impl Fn(String) -> Failure + '_ {
        move |detail| Failure {
            stage,
            version: version.map(str::to_owned),
            detail,
        }
    }
}

/// What Settings says after a look failed.
fn failure_message(stage: Stage, version: Option<&str>) -> String {
    let version = version.map_or("the new version".to_string(), |v| format!("Aulo {v}"));
    match stage {
        Stage::Check => "Aulo couldn’t reach its update service. Check the internet \
            connection and try again; Aulo also tries again by itself."
            .into(),
        Stage::Download => format!(
            "Aulo couldn’t download {version}. Check the internet connection and try \
             again; Aulo also tries again by itself."
        ),
        Stage::Damaged => format!(
            "The download of {version} didn’t pass Aulo’s safety check, so it wasn’t \
             kept. Aulo tries again later by itself."
        ),
        Stage::Other => "Aulo couldn’t update just now. It tries again later by itself.".into(),
    }
}

/// A download error from the updater: a signature that doesn't match is not a network
/// problem, and Settings says so.
fn download_stage(error: &tauri_plugin_updater::Error) -> Stage {
    use tauri_plugin_updater::Error as E;
    match error {
        E::Minisign(_)
        | E::Base64(_)
        | E::SignatureUtf8(_)
        | E::SignedVersionMismatch { .. }
        | E::MissingSignedVersion => Stage::Damaged,
        _ => Stage::Download,
    }
}

/// Look for a new version, and download it when *download* says so (or it is already
/// downloaded). Only one look runs at a time. False when the look failed.
async fn look(app: tauri::AppHandle, download: bool) -> bool {
    let updates = app.state::<Updates>().inner().clone();
    if !updates.claim() {
        return true;
    }
    let result = look_inner(&app, &updates, download).await;
    let ok = result.is_ok();
    if let Err(failure) = result {
        note(
            &app,
            &format!("update failed ({:?}): {}", failure.stage, failure.detail),
        );
        updates.set(&app, |s| {
            *s = UpdateStatus {
                checked_at: s.checked_at,
                version: failure.version.clone(),
                message: Some(failure_message(failure.stage, failure.version.as_deref())),
                ..UpdateStatus::new("failed")
            }
        });
    }
    updates.release();
    ok
}

async fn look_inner(
    app: &tauri::AppHandle,
    updates: &Updates,
    download: bool,
) -> Result<(), Failure> {
    if updates.ready() {
        // Downloaded already; it installs when Aulo quits.
        return Ok(());
    }
    let other = Failure::at(Stage::Other, None);
    let asking = Failure::at(Stage::Check, None);
    let folder = folder(app).map_err(&other)?;
    let settings = crate::settings::current(app);
    updates.set(app, |s| s.state = "checking");
    let url = tauri::Url::parse(&endpoint(settings.beta_updates, bucket(&folder)))
        .map_err(|e| other(e.to_string()))?;
    let handle = app.clone();
    let updater = app
        .updater_builder()
        .endpoints(vec![url])
        .map_err(|e| other(e.to_string()))?
        .timeout(CHECK_TIMEOUT)
        // Windows: the installer replaces the engine's files, so it must not be running.
        .on_before_exit(move || handle.state::<crate::songs::SongService>().shutdown())
        .build()
        .map_err(|e| other(e.to_string()))?;
    let found = updater.check().await.map_err(|e| asking(e.to_string()))?;
    let checked = now_ms();
    let mut saved = read_saved(&folder);
    saved.checked_at = Some(checked);
    write_saved(&folder, &saved);
    let Some(mut update) = found else {
        remove_packages(&folder, None);
        updates.set(app, |s| {
            *s = UpdateStatus {
                checked_at: Some(checked),
                ..UpdateStatus::new("upToDate")
            }
        });
        return Ok(());
    };
    let version = update.version.clone();
    remove_packages(&folder, Some(&version));
    let package = folder.join(&version).join("package");
    let downloaded = fs::read(&package)
        .ok()
        .filter(|bytes| update.verify(bytes).is_ok());
    // A new set of music models is a large download; the person decides when.
    let models_change = update
        .raw_json
        .get("modelsChange")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if (!download || models_change) && downloaded.is_none() {
        updates.set(app, |s| {
            *s = UpdateStatus {
                version: Some(version.clone()),
                checked_at: Some(checked),
                message: models_change.then(|| {
                    "This update comes with new music models, a large download.".to_string()
                }),
                ..UpdateStatus::new("available")
            }
        });
        return Ok(());
    }
    let fetching = Failure::at(Stage::Download, Some(&version));
    let storing = Failure::at(Stage::Other, Some(&version));
    let engine = engine_list(&update).map_err(&asking)?;
    updates.set(app, |s| {
        *s = UpdateStatus {
            version: Some(version.clone()),
            checked_at: Some(checked),
            ..UpdateStatus::new("downloading")
        }
    });
    if downloaded.is_none() {
        // The check's time limit would cut off a package on a slow connection: the
        // download instead fails only when it stands still.
        update.timeout = None;
        let started = Instant::now();
        let moved = std::sync::atomic::AtomicU64::new(0);
        let mut got = 0u64;
        let mut shown = Instant::now();
        let downloading = update.download(
            |chunk, total| {
                got += chunk as u64;
                moved.store(
                    started.elapsed().as_millis() as u64,
                    std::sync::atomic::Ordering::Relaxed,
                );
                if shown.elapsed() >= Duration::from_millis(250) {
                    shown = Instant::now();
                    updates.set(app, |s| {
                        s.downloaded = got;
                        s.total = total.unwrap_or(0);
                    });
                }
            },
            || {},
        );
        let idle = || {
            let last = Duration::from_millis(moved.load(std::sync::atomic::Ordering::Relaxed));
            started.elapsed().saturating_sub(last)
        };
        let bytes = unless_stalled(downloading, idle, STALL, Duration::from_secs(5))
            .await
            .map_err(&fetching)?
            .map_err(|e| Failure {
                stage: download_stage(&e),
                version: Some(version.clone()),
                detail: e.to_string(),
            })?;
        fs::create_dir_all(package.parent().expect("a version folder"))
            .map_err(|e| storing(e.to_string()))?;
        let partial = package.with_extension("partial");
        fs::write(&partial, &bytes).map_err(|e| storing(e.to_string()))?;
        fs::rename(&partial, &package).map_err(|e| storing(e.to_string()))?;
    }
    if let Some(wanted) = engine {
        let handle = app.clone();
        let updates = updates.clone();
        tauri::async_runtime::spawn_blocking(move || prefetch(&handle, &updates, &wanted))
            .await
            .map_err(|e| storing(e.to_string()))?
            .map_err(&fetching)?;
    }
    updates.0.held().pending = Some(Pending { update, package });
    updates.set(app, |s| {
        *s = UpdateStatus {
            version: Some(version.clone()),
            checked_at: Some(checked),
            ..UpdateStatus::new("ready")
        }
    });
    note(app, &format!("update {version} ready"));
    Ok(())
}

/// The engine files the new version lists (Windows), from the update service's answer.
fn engine_list(update: &Update) -> Result<Option<crate::engine_files::List>, String> {
    match update.raw_json.get("engine") {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(value) => {
            let list: crate::engine_files::List =
                serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
            list.validate()?;
            Ok(Some(list))
        }
    }
}

/// *work*, unless *idle* (how long since it last made progress) reaches *stall* first;
/// looked at every *every*.
async fn unless_stalled<F: std::future::Future>(
    work: F,
    idle: impl Fn() -> Duration,
    stall: Duration,
    every: Duration,
) -> Result<F::Output, String> {
    let mut work = std::pin::pin!(work);
    loop {
        match tokio::time::timeout(every, &mut work).await {
            Ok(output) => return Ok(output),
            Err(_) if idle() >= stall => {
                return Err(format!("no progress for {} s", stall.as_secs()))
            }
            Err(_) => {}
        }
    }
}

/// Download the engine files the new version needs and this Aulo lacks.
fn prefetch(
    app: &tauri::AppHandle,
    updates: &Updates,
    wanted: &crate::engine_files::List,
) -> Result<(), String> {
    use crate::engine_files as files;
    let places = files::places(app)?;
    let needed = files::missing(
        &places.dir,
        places.list.as_ref(),
        &places.record,
        wanted,
        &places.staging,
    );
    let total = files::bytes(&needed);
    updates.set(app, |s| {
        s.downloaded = 0;
        s.total = total;
    });
    let done = Mutex::new(0u64);
    let shown = Mutex::new(Instant::now());
    let report = |bytes: u64| {
        let mut shown = shown.held();
        if shown.elapsed() >= Duration::from_millis(250) {
            *shown = Instant::now();
            updates.set(app, |s| s.downloaded = bytes);
        }
    };
    let fetch = |file: &files::EngineFile, target: &Path| {
        let base = *done.held();
        let result = files::download(file, target, base, &report, &|| false);
        *done.held() += file.bytes;
        result
    };
    files::prefetch(
        &places.dir,
        places.list.as_ref(),
        &places.record,
        wanted,
        &places.staging,
        &fetch,
    )
}

/// Remove downloaded packages other than *keep*'s.
fn remove_packages(folder: &Path, keep: Option<&str>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_version = name.chars().next().is_some_and(|c| c.is_ascii_digit());
        if is_version && Some(name.as_str()) != keep && entry.path().is_dir() {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// How long after opening Aulo to look first: a day after the last look that heard
/// back, and never sooner than two minutes.
fn first_look(checked_at: Option<u64>, now: u64) -> Duration {
    // A look "in the future" means the clock was set back: look soon rather than wait.
    let since = checked_at
        .filter(|at| *at <= now)
        .map_or(EVERY, |at| Duration::from_millis(now - at));
    EVERY.saturating_sub(since).max(FIRST_CHECK)
}

/// Look now and then, in the background, while Aulo runs.
pub fn start(app: &tauri::AppHandle) {
    if let Ok(folder) = folder(app) {
        // The version that is running now was the update downloaded before.
        let _ = fs::remove_dir_all(folder.join(app.package_info().version.to_string()));
    }
    if !configured(app) {
        app.state::<Updates>()
            .set(app, |s| *s = UpdateStatus::new("off"));
        return;
    }
    let first = folder(app).map_or(FIRST_CHECK, |folder| {
        // A package downloaded earlier is looked at again soon, so Settings shows it.
        let waiting = fs::read_dir(&folder).is_ok_and(|entries| {
            entries.flatten().any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with(|c: char| c.is_ascii_digit())
            })
        });
        let checked = if waiting {
            None
        } else {
            read_saved(&folder).checked_at
        };
        first_look(checked, now_ms())
    });
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(first);
        loop {
            let auto = crate::settings::current(&handle).auto_update;
            let ok = tauri::async_runtime::block_on(look(handle.clone(), auto));
            std::thread::sleep(if ok { EVERY } else { RETRY });
        }
    });
}

#[tauri::command]
pub fn update_status(updates: tauri::State<'_, Updates>) -> UpdateStatus {
    updates.status()
}

/// Check now (Settings › Check for updates). With *download*, also download what's found,
/// as when the person chooses Update after Aulo found a new version.
#[tauri::command]
pub async fn check_for_updates(app: tauri::AppHandle, download: bool) -> Result<(), String> {
    if !configured(&app) {
        return Err("This copy of Aulo doesn’t update itself.".into());
    }
    let auto = crate::settings::current(&app).auto_update;
    look(app, download || auto).await;
    Ok(())
}

/// Install the downloaded update and open Aulo again.
#[tauri::command]
pub fn restart_to_update(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(reason) = busy(&app) {
        return Err(reason.into());
    }
    let pending = app.state::<Updates>().0.held().pending.take();
    let Some(pending) = pending else {
        return Err("There’s no update ready to install.".into());
    };
    app.state::<crate::songs::SongService>().shutdown();
    match install(&app, pending, true) {
        // Windows never gets here: its installer takes over and Aulo closes.
        Ok(()) => app.restart(),
        Err(error) => Err(error),
    }
}

/// When Aulo quits: install the update that is ready, if there is one. The engine has
/// already been stopped.
pub fn install_on_quit(app: &tauri::AppHandle) {
    let pending = app.state::<Updates>().0.held().pending.take();
    if let Some(pending) = pending {
        let _ = install(app, pending, false);
    }
}

fn install(app: &tauri::AppHandle, pending: Pending, reopen: bool) -> Result<(), String> {
    let bytes = fs::read(&pending.package).map_err(|e| e.to_string())?;
    let result = pending
        .update
        .restart_after_install(reopen)
        .install(bytes)
        .map_err(|e| e.to_string());
    match &result {
        Ok(()) => {
            note(app, "update installed");
            if let Some(folder) = pending.package.parent() {
                let _ = fs::remove_dir_all(folder);
            }
        }
        Err(error) => note(app, &format!("install failed: {error}")),
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_aulo_again_within_a_day_does_not_look_again() {
        let hour = 3_600_000;
        assert_eq!(first_look(None, 100 * hour), FIRST_CHECK);
        assert_eq!(first_look(Some(0), 30 * hour), FIRST_CHECK);
        assert_eq!(first_look(Some(0), 24 * hour), FIRST_CHECK);
        assert_eq!(
            first_look(Some(0), 10 * hour),
            Duration::from_secs(14 * 3600)
        );
        // Just before the day is up: still two minutes, never sooner.
        assert_eq!(first_look(Some(0), 24 * hour - 1000), FIRST_CHECK);
        // A clock set back doesn't hold the look off.
        assert_eq!(first_look(Some(50 * hour), 10 * hour), FIRST_CHECK);
    }

    #[test]
    fn a_failure_says_what_went_wrong() {
        assert!(failure_message(Stage::Check, None).contains("couldn’t reach"));
        let download = failure_message(Stage::Download, Some("0.9.9"));
        assert!(
            download.contains("couldn’t download Aulo 0.9.9"),
            "{download}"
        );
        let damaged = failure_message(Stage::Damaged, Some("0.9.9"));
        assert!(damaged.contains("safety check"), "{damaged}");
        assert!(failure_message(Stage::Download, None).contains("the new version"));
        let signature = tauri_plugin_updater::Error::SignatureUtf8("x".into());
        assert_eq!(download_stage(&signature), Stage::Damaged);
        let network = tauri_plugin_updater::Error::Network("reset".into());
        assert_eq!(download_stage(&network), Stage::Download);
    }

    #[test]
    fn a_download_fails_only_when_it_stands_still() {
        let ms = Duration::from_millis;
        tauri::async_runtime::block_on(async {
            // Slow but moving: it finishes, however long it takes.
            let slow = async {
                tokio::time::sleep(ms(80)).await;
                7
            };
            assert_eq!(unless_stalled(slow, || ms(0), ms(30), ms(10)).await, Ok(7));
            // Standing still: it fails once the stall is reached.
            let stuck = std::future::pending::<()>();
            let started = Instant::now();
            let failed = unless_stalled(stuck, || started.elapsed(), ms(30), ms(10)).await;
            assert!(failed.is_err());
            assert!(started.elapsed() < ms(1000));
        });
    }

    #[test]
    fn the_update_service_hears_only_version_platform_channel_and_a_random_number() {
        let url = endpoint(false, 7);
        assert_eq!(
            url,
            "https://updates.aulo.studio/v1/check/{{target}}/{{arch}}/{{current_version}}?channel=stable&bucket=7"
        );
        assert!(endpoint(true, 99).ends_with("?channel=beta&bucket=99"));
        assert!(tauri::Url::parse(&url).is_ok());
    }

    #[test]
    fn a_computer_keeps_its_number_for_staged_releases() {
        let dir = tempfile::tempdir().unwrap();
        let first = bucket(dir.path());
        assert!(first < 100);
        for _ in 0..5 {
            assert_eq!(bucket(dir.path()), first);
        }
        // A damaged or out-of-range number is picked again.
        fs::write(dir.path().join(STATE), br#"{"bucket": 250}"#).unwrap();
        assert!(bucket(dir.path()) < 100);
        fs::write(dir.path().join(STATE), b"{not json").unwrap();
        assert!(bucket(dir.path()) < 100);
    }

    #[test]
    fn builds_without_the_update_key_never_look() {
        let config = |json: &str| -> serde_json::Value { serde_json::from_str(json).unwrap() };
        assert!(!has_key(None));
        assert!(!has_key(Some(&config("{}"))));
        assert!(!has_key(Some(&config(r#"{"pubkey": ""}"#))));
        assert!(!has_key(Some(&config(r#"{"pubkey": "  "}"#))));
        assert!(has_key(Some(&config(r#"{"pubkey": "dW50cnVzdGVk"}"#))));
    }

    #[test]
    fn only_other_versions_packages_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["0.9.8", "0.9.9", "engine"] {
            fs::create_dir_all(dir.path().join(name)).unwrap();
        }
        fs::write(dir.path().join(STATE), b"{}").unwrap();
        remove_packages(dir.path(), Some("0.9.9"));
        assert!(!dir.path().join("0.9.8").exists());
        assert!(dir.path().join("0.9.9").exists());
        assert!(dir.path().join("engine").exists());
        assert!(dir.path().join(STATE).exists());
        remove_packages(dir.path(), None);
        assert!(!dir.path().join("0.9.9").exists());
        assert!(dir.path().join("engine").exists());
    }

    #[test]
    fn the_config_carries_the_update_service_and_passive_windows_install() {
        let config: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json"))
                .unwrap(),
        )
        .unwrap();
        let updater = &config["plugins"]["updater"];
        // Aulo's updater key, as `tauri signer generate` writes it: base64 of
        // "untrusted comment: minisign public key: …" and the key.
        assert!(updater["pubkey"]
            .as_str()
            .unwrap()
            .starts_with("dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6"));
        assert_eq!(updater["windows"]["installMode"], "passive");
    }
}

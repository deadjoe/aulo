//! Anonymous usage statistics (Settings › Help & About › Share usage statistics).
//!
//! On a day Aulo is used, it sends at most one report to updates.aulo.studio: this
//! version, the kind of computer in rough sizes, whether it can make songs, and counts
//! of what happened since the last report, by the UTC day it happened on. It carries no number or name for the
//! computer or the person: each report says whether it is this computer's first of the
//! week, of the month and ever, so the reports can be counted without telling computers
//! apart. Nothing anyone wrote or made (lyrics, styles, titles, files) is ever in it,
//! and Settings shows the report exactly as it would be sent.
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tauri::Manager;

use crate::{
    songs::{SongState, Work},
    Held,
};

const ENDPOINT: &str = "https://updates.aulo.studio/v1/report";
/// The first report waits a little after Aulo opens, then Aulo looks hourly whether a
/// new day has begun.
const FIRST: Duration = Duration::from_secs(3 * 60);
const EVERY: Duration = Duration::from_secs(60 * 60);
const TIMEOUT: Duration = Duration::from_secs(30);
/// What this computer remembers about its reports, in the data folder.
const STATE: &str = "usage.json";
/// A computer's first report covers at most the day before it.
const FIRST_WINDOW_MS: u64 = 24 * 60 * 60 * 1000;
/// What happened longer ago than this many days is left out of a report.
pub const MOST_DAYS: u64 = 60;
pub const SCHEMA: u32 = 2;

/// Things counted between reports that no record keeps.
pub const COUNTERS: [&str; 7] = [
    "export.m4a",
    "export.mp3",
    "export.wav",
    "export.flac",
    "video",
    "video.lyrics",
    "share",
];

#[derive(Debug, Default, Deserialize, Serialize, PartialEq, Eq, Clone)]
#[serde(rename_all = "camelCase", default)]
struct State {
    /// The UTC day, ISO week and month of the last report sent.
    day: Option<String>,
    week: Option<String>,
    month: Option<String>,
    /// When the last report was sent: the next one counts what happened after it.
    sent_ms: Option<u64>,
    /// `COUNTERS` not yet reported, by UTC day.
    counters: BTreeMap<String, BTreeMap<String, u32>>,
}

/// Keeps reads and writes of the state file one at a time.
#[derive(Default)]
pub struct Usage(Mutex<()>);

fn state_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    crate::data_dir(app).ok().map(|d| d.join(STATE))
}

fn read_state(path: &Path) -> State {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_state(path: &Path, state: &State) {
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let temp = path.with_extension("json.partial");
    if let Ok(json) = serde_json::to_vec_pretty(state) {
        if fs::write(&temp, json).is_ok() {
            let _ = fs::rename(&temp, path);
        }
    }
}

/// Count one of `COUNTERS`, when the person shares usage statistics.
pub fn count(app: &tauri::AppHandle, name: &'static str) {
    debug_assert!(COUNTERS.contains(&name));
    if !crate::settings::current(app).usage_stats {
        return;
    }
    let Some(path) = state_path(app) else { return };
    let usage = app.state::<Usage>();
    let _one = usage.0.held();
    let mut state = read_state(&path);
    let today = periods(now_ms()).0;
    let n = state
        .counters
        .entry(today)
        .or_default()
        .entry(name.to_string())
        .or_default();
    *n = n.saturating_add(1);
    write_state(&path, &state);
}

/// The person turned sharing on or off: forget the counts kept so far, and let the next
/// report count only what happens from now on.
pub fn sharing_changed(app: &tauri::AppHandle) {
    let Some(path) = state_path(app) else { return };
    let usage = app.state::<Usage>();
    let _one = usage.0.held();
    let mut state = read_state(&path);
    state.counters.clear();
    state.sent_ms = Some(now_ms());
    write_state(&path, &state);
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The UTC day ("2027-01-02"), week ("2026-W53" style: days since 1970 counted in weeks
/// from Monday) and month ("2027-01") of a moment.
pub fn periods(ms: u64) -> (String, String, String) {
    let day = crate::support::utc(ms)[..10].to_string();
    let days = ms / 86_400_000;
    // 1 January 1970 was a Thursday: three days after a Monday.
    let week = format!("w{}", (days + 3) / 7);
    let month = day[..7].to_string();
    (day, week, month)
}

/// Memory as it's sold: a "16 GB" machine reports a little less.
fn marketed(gib: f64) -> u32 {
    gib.round().max(0.0) as u32
}

/// "macOS 15.6" → "macOS 15"; "Windows 11 Pro" → "Windows 11".
pub fn os_major(text: &str) -> Option<String> {
    let mut words = Vec::new();
    for word in text.split_whitespace() {
        if word.starts_with(|c: char| c.is_ascii_digit()) {
            let major: String = word.chars().take_while(|c| c.is_ascii_digit()).collect();
            words.push(major);
            break;
        }
        words.push(word.to_string());
        if words.len() > 2 {
            break;
        }
    }
    let joined = words.join(" ");
    plain(&joined, 24)
}

/// A product name kept to letters, digits and spaces, or nothing.
pub fn plain(text: &str, most: usize) -> Option<String> {
    let kept: String = text
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '.')
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let kept: String = kept.chars().take(most).collect();
    (!kept.is_empty()).then_some(kept)
}

/// A reason code as the app writes it (`songs::failure_message`), or "other".
fn code(text: &str) -> String {
    let ok = !text.is_empty()
        && text.len() <= 32
        && text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if ok {
        text.to_string()
    } else {
        "other".into()
    }
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct System {
    pub platform: String,
    pub os: Option<String>,
    /// Apple silicon by name ("Apple M1 Max"); None on Windows.
    pub chip: Option<String>,
    pub memory_gb: u32,
    /// The NVIDIA card by name ("GeForce RTX 2070"); None on a Mac.
    pub gpu: Option<String>,
    pub gpu_memory_gb: Option<u32>,
    pub gpu_compute: Option<String>,
    pub driver_major: Option<u32>,
}

pub fn system(h: &crate::Hardware) -> System {
    let mac = h.platform == "macos";
    System {
        platform: h.platform.clone(),
        os: h.os_version.as_deref().and_then(os_major),
        chip: mac
            .then(|| h.chip.trim())
            .filter(|c| c.starts_with("Apple "))
            .and_then(|c| plain(c, 32)),
        memory_gb: marketed(h.memory_gi_b),
        gpu: h
            .gpu
            .as_deref()
            .map(|g| g.trim().trim_start_matches("NVIDIA ").to_string())
            .and_then(|g| plain(&g, 40)),
        gpu_memory_gb: h.gpu_memory_gi_b.map(marketed),
        gpu_compute: h
            .gpu_compute
            .as_deref()
            .filter(|c| c.len() <= 5 && c.chars().all(|c| c.is_ascii_digit() || c == '.'))
            .map(str::to_string),
        driver_major: h
            .gpu_driver
            .as_deref()
            .and_then(|d| d.split('.').next())
            .and_then(|d| d.parse().ok()),
    }
}

fn zero(n: &u32) -> bool {
    *n == 0
}

/// What happened to songs on one UTC day (only what isn't zero is sent).
#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Songs {
    /// Songs asked for that day.
    #[serde(skip_serializing_if = "zero")]
    pub started: u32,
    /// Songs that ended that day, by how.
    #[serde(skip_serializing_if = "zero")]
    pub completed: u32,
    #[serde(skip_serializing_if = "zero")]
    pub failed: u32,
    #[serde(skip_serializing_if = "zero")]
    pub cancelled: u32,
    #[serde(skip_serializing_if = "zero")]
    pub interrupted: u32,
    /// Failed songs by reason.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub failures: BTreeMap<String, u32>,
    /// Finished songs that were instrumental.
    #[serde(skip_serializing_if = "zero")]
    pub instrumental: u32,
    /// Finished songs by whole minutes of audio ("3" is 3:00 to 3:59, "5" five or more).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub minutes: BTreeMap<String, u32>,
    /// Finished songs by how many seconds each second of audio took to make.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub pace: BTreeMap<String, u32>,
}

impl Songs {
    fn is_empty(&self) -> bool {
        *self == Songs::default()
    }
}

/// One UTC day of a report.
#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    #[serde(skip_serializing_if = "Songs::is_empty")]
    pub songs: Songs,
    /// Downloads, videos and shares (`COUNTERS`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub counts: BTreeMap<String, u32>,
}

/// How many seconds each second of audio took, in steps that tell engines apart.
pub fn pace_band(ratio: f64) -> &'static str {
    match ratio {
        r if r < 1.0 => "<1",
        r if r < 2.0 => "1-2",
        r if r < 3.0 => "2-3",
        r if r < 5.0 => "3-5",
        r if r < 8.0 => "5-8",
        _ => "8+",
    }
}

/// What happened to songs between *from* (exclusive) and *to*, by the UTC day it
/// happened on: a song is asked for on the day it was created and ends on the day it
/// finished, failed or stopped.
pub fn songs(works: &[Work], from: u64, to: u64) -> BTreeMap<String, Songs> {
    let within = |ms: u64| ms > from && ms <= to;
    let mut days: BTreeMap<String, Songs> = BTreeMap::new();
    for work in works {
        if within(work.created_ms) {
            days.entry(periods(work.created_ms).0).or_default().started += 1;
        }
        let Some(ended) = work.finished_ms.filter(|ms| within(*ms)) else {
            continue;
        };
        let out = days.entry(periods(ended).0).or_default();
        match work.state {
            SongState::Completed => {
                out.completed += 1;
                if work.request.instrumental {
                    out.instrumental += 1;
                }
                if let Some(seconds) = work.duration.filter(|d| *d > 0.0) {
                    let minutes = (seconds / 60.0).floor() as u32;
                    let key = if minutes >= 5 {
                        "5".to_string()
                    } else {
                        minutes.to_string()
                    };
                    *out.minutes.entry(key).or_default() += 1;
                    if let Some(started) = work.started_ms.filter(|s| *s < ended) {
                        let ratio = (ended - started) as f64 / 1000.0 / seconds;
                        *out.pace.entry(pace_band(ratio).into()).or_default() += 1;
                    }
                }
            }
            SongState::Failed => {
                out.failed += 1;
                let reason = work.failure.as_deref().map_or("other".into(), code);
                *out.failures.entry(reason).or_default() += 1;
            }
            SongState::Cancelled => out.cancelled += 1,
            SongState::Interrupted => out.interrupted += 1,
            SongState::Queued | SongState::Running => {}
        }
    }
    days
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub schema: u32,
    /// This computer's first report of the week, of the month, and ever.
    pub first_of_week: bool,
    pub first_of_month: bool,
    pub first_ever: bool,
    pub version: String,
    pub channel: &'static str,
    pub auto_update: bool,
    pub system: System,
    /// "full" or "small" (the engine's context), or why this computer can't make songs.
    pub plan: String,
    /// What creating waits on: "ready", "models", "engine", "damaged" or "unsupported".
    pub can_create: String,
    /// Where the music models are: "verified", "not_started", "downloading", "paused"…
    pub models: String,
    /// What happened since the last report, by UTC day ("2027-01-02").
    pub days: BTreeMap<String, Day>,
}

pub struct Inputs<'a> {
    pub now: u64,
    pub version: String,
    pub settings: &'a crate::settings::Settings,
    pub hardware: &'a crate::Hardware,
    pub plan: Result<crate::plan::Plan, &'static str>,
    pub can_create: String,
    pub models: String,
    pub works: &'a [Work],
}

fn build(state: &State, i: Inputs) -> Report {
    let (_, week, month) = periods(i.now);
    let oldest = i.now.saturating_sub(MOST_DAYS * 86_400_000);
    let from = state
        .sent_ms
        .filter(|ms| *ms <= i.now)
        .unwrap_or(i.now.saturating_sub(FIRST_WINDOW_MS))
        .max(oldest);
    let (oldest_day, today) = (periods(oldest).0, periods(i.now).0);
    let mut days: BTreeMap<String, Day> = songs(i.works, from, i.now)
        .into_iter()
        .map(|(day, songs)| {
            (
                day,
                Day {
                    songs,
                    ..Day::default()
                },
            )
        })
        .collect();
    for (day, counters) in &state.counters {
        if *day < oldest_day || *day > today {
            continue;
        }
        let counts: BTreeMap<String, u32> = counters
            .iter()
            .filter(|(k, n)| COUNTERS.contains(&k.as_str()) && **n > 0)
            .map(|(k, n)| (k.clone(), *n))
            .collect();
        if !counts.is_empty() {
            days.entry(day.clone()).or_default().counts = counts;
        }
    }
    Report {
        schema: SCHEMA,
        first_of_week: state.week.as_deref() != Some(week.as_str()),
        first_of_month: state.month.as_deref() != Some(month.as_str()),
        first_ever: state.day.is_none(),
        version: i.version,
        channel: if i.settings.beta_updates {
            "beta"
        } else {
            "stable"
        },
        auto_update: i.settings.auto_update,
        system: system(i.hardware),
        plan: match i.plan {
            Ok(p) if p.context_cap.is_some() => "small".into(),
            Ok(_) => "full".into(),
            Err(reason) => crate::plan::blocker_code(reason).into(),
        },
        can_create: code(&i.can_create),
        models: code(&i.models),
        days,
    }
}

/// Today's report, or None when one was sent today already.
fn due(state: &State, now: u64) -> bool {
    state.day.as_deref() != Some(periods(now).0.as_str())
}

/// The report as it would be sent at *now*, built from this computer's current state.
async fn current_report(app: &tauri::AppHandle, now: u64) -> Result<Report, String> {
    let path = state_path(app).ok_or("no data folder")?;
    let state = {
        let usage = app.state::<Usage>();
        let _one = usage.0.held();
        read_state(&path)
    };
    let base = crate::data_dir(app)?;
    let works = app
        .state::<crate::songs::SongService>()
        .inner()
        .works(app)
        .unwrap_or_default();
    let can_create = crate::songs::creation_status(app.clone())
        .await
        .map_or_else(|_| "unknown".to_string(), |c| c.blocker.to_string());
    let models = crate::models::model_status(app.clone())
        .await
        .map_or_else(|_| "unknown".to_string(), |s| s.phase);
    let settings = crate::settings::current(app);
    let version = app.package_info().version.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let hardware = crate::collect_hardware(base);
        build(
            &state,
            Inputs {
                now,
                version,
                settings: &settings,
                hardware: &hardware,
                plan: crate::plan::current(),
                can_create,
                models,
                works: &works,
            },
        )
    })
    .await
    .map_err(|e| e.to_string())
}

/// Settings › See what's sent: the report exactly as Aulo would send it now.
#[tauri::command]
pub async fn usage_report(app: tauri::AppHandle) -> Result<String, String> {
    let report = current_report(&app, now_ms()).await?;
    serde_json::to_string_pretty(&report).map_err(|e| e.to_string())
}

fn send(report: &Report) -> Result<(), String> {
    let body = serde_json::to_vec(report).map_err(|e| e.to_string())?;
    let response = reqwest::blocking::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .map_err(|e| e.to_string())?
        .post(ENDPOINT)
        .header("content-type", "application/json")
        .body(body)
        .send()
        .map_err(|e| e.to_string())?;
    if response.status().is_success() {
        Ok(())
    } else {
        Err(format!("the service answered {}", response.status()))
    }
}

/// Send today's report if it's due and the person shares usage statistics.
async fn report_if_due(app: &tauri::AppHandle) {
    if !crate::settings::current(app).usage_stats || !crate::updates::configured(app) {
        return;
    }
    let Some(path) = state_path(app) else { return };
    let now = now_ms();
    if !due(&read_state(&path), now) {
        return;
    }
    let Ok(report) = current_report(app, now).await else {
        return;
    };
    let sent = tauri::async_runtime::spawn_blocking(move || send(&report).map(|_| report))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
    if let Ok(report) = sent {
        let usage = app.state::<Usage>();
        let _one = usage.0.held();
        let mut state = read_state(&path);
        let (day, week, month) = periods(now);
        state.day = Some(day);
        state.week = Some(week);
        state.month = Some(month);
        // The report counted songs up to *now*; the next one starts there.
        state.sent_ms = Some(now);
        // Counts made while the report was on its way stay for the next one.
        for (day, sent) in &report.days {
            if let Some(kept) = state.counters.get_mut(day) {
                for (name, n) in &sent.counts {
                    if let Some(k) = kept.get_mut(name) {
                        *k = k.saturating_sub(*n);
                    }
                }
            }
        }
        // Days too old to report are dropped.
        let oldest = periods(now.saturating_sub(MOST_DAYS * 86_400_000)).0;
        state.counters.retain(|day, kept| {
            kept.retain(|_, n| *n > 0);
            !kept.is_empty() && *day >= oldest
        });
        write_state(&path, &state);
    }
}

/// Report now and then, in the background, while Aulo runs.
pub fn start(app: &tauri::AppHandle) {
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(FIRST);
        loop {
            tauri::async_runtime::block_on(report_if_due(&handle));
            std::thread::sleep(EVERY);
        }
    });
}

#[cfg(test)]
mod tests;

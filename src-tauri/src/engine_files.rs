//! The GGUF engine's own files (engine/yue2cpp), which an update brings separately.
//!
//! On Windows those files are about a gigabyte, nearly all of it NVIDIA's CUDA libraries
//! and yue2.cpp's CUDA backend, and most updates leave them as they are. So the update
//! installer carries everything but this folder and keeps it in place; each file is named
//! with its SHA-256 in `engine/yue2cpp.json`, which the installer does carry. Before it
//! installs an update, the running Aulo downloads the files the new version lists and this
//! folder lacks (`prefetch`), each by its SHA-256 into the data folder. When the new
//! version starts, `place` moves them into the folder and removes files it no longer
//! lists. A file that is missing or damaged later is downloaded again the same way, so
//! the folder also repairs itself.
//!
//! The macOS engine is a few megabytes and updates with the rest of Aulo; its build has
//! no list, and nothing here applies to it.
use crate::Held;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::{Condvar, Mutex},
    time::{Duration, Instant, UNIX_EPOCH},
};
use tauri::Manager;

/// The list inside the engine folder, written by scripts/build_engine.py.
pub const LIST: &str = "yue2cpp.json";
/// Where each engine file can be downloaded, by its SHA-256.
pub const FILES_URL: &str = "https://download.aulo.studio/engine/";
/// The record of the files last found whole (see `Record`), in the data folder.
const RECORD: &str = "engine-files.json";
/// What's left free on the disk after downloading, as for the models.
const RESERVE: u64 = 512 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EngineFile {
    pub name: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct List {
    pub schema_version: u32,
    /// The yue2.cpp build, such as "dda3571-g3".
    pub version: String,
    pub files: Vec<EngineFile>,
}

impl List {
    pub fn read(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let list: Self = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        list.validate()?;
        Ok(list)
    }

    /// Plain file names in one folder, each once, with a SHA-256 in lower-case hex.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 || self.files.is_empty() {
            return Err("The engine file list is not supported.".into());
        }
        let mut names = HashSet::new();
        for file in &self.files {
            valid_file(file)?;
            if !names.insert(file.name.to_ascii_lowercase()) {
                return Err(format!("{} is listed twice", file.name));
            }
        }
        Ok(())
    }
}

pub fn valid_file(file: &EngineFile) -> Result<(), String> {
    let name_ok = !file.name.is_empty()
        && file.name != "."
        && file.name != ".."
        && !file.name.starts_with('.')
        && file
            .name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'));
    let hash_ok = file.sha256.len() == 64
        && file
            .sha256
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c));
    if name_ok && hash_ok {
        Ok(())
    } else {
        Err(format!("{} is not a valid engine file", file.name))
    }
}

/// A file as it was when it was last found whole: checking its size and time is enough
/// on later starts, instead of reading a gigabyte each time.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct Stamp {
    name: String,
    sha256: String,
    bytes: u64,
    modified: u128,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    files: Vec<Stamp>,
}

fn stamp(dir: &Path, file: &EngineFile) -> Option<Stamp> {
    let meta = fs::symlink_metadata(dir.join(&file.name)).ok()?;
    if !meta.is_file() {
        return None;
    }
    let modified = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    Some(Stamp {
        name: file.name.clone(),
        sha256: file.sha256.clone(),
        bytes: meta.len(),
        modified,
    })
}

fn read_record(path: &Path) -> Record {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_record(path: &Path, record: &Record) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(record).map_err(|e| e.to_string())?;
    let temp = path.with_extension("json.partial");
    fs::write(&temp, json).map_err(|e| e.to_string())?;
    fs::rename(&temp, path).map_err(|e| e.to_string())
}

/// Whether the file at *path* has exactly these bytes.
pub fn matches(path: &Path, file: &EngineFile) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() != file.bytes {
        return false;
    }
    let Ok(mut reader) = File::open(path) else {
        return false;
    };
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => hash.update(&buffer[..n]),
            Err(_) => return false,
        }
    }
    hex(&hash.finalize()) == file.sha256
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Files the record says are whole and that have not changed since.
fn unchanged(dir: &Path, list: &List, record: &Record) -> HashSet<String> {
    let known: HashMap<&str, &Stamp> = record.files.iter().map(|s| (s.name.as_str(), s)).collect();
    list.files
        .iter()
        .filter(|file| {
            known
                .get(file.name.as_str())
                .is_some_and(|saved| stamp(dir, file).as_ref() == Some(*saved))
        })
        .map(|file| file.name.clone())
        .collect()
}

/// Move *from* to *to*, copying when they are on different disks (Aulo installed on
/// another drive than its data folder).
fn move_file(from: &Path, to: &Path) -> Result<(), String> {
    if fs::symlink_metadata(to).is_ok() {
        fs::remove_file(to).map_err(|e| e.to_string())?;
    }
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    let temp = to.with_extension("partial");
    fs::copy(from, &temp).map_err(|e| e.to_string())?;
    fs::rename(&temp, to).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(from);
    Ok(())
}

/// Downloads one engine file into a path, whole and checked, or says why it could not.
pub type Fetch<'a> = &'a dyn Fn(&EngineFile, &Path) -> Result<(), String>;

/// Make *dir* hold exactly the files of *list*: keep the ones that are whole, move in the
/// ones waiting in *staging*, download the rest, and remove files the list does not name.
pub fn place(
    dir: &Path,
    list: &List,
    staging: &Path,
    record_path: &Path,
    fetch: Fetch,
) -> Result<(), String> {
    let record = read_record(record_path);
    let mut whole = unchanged(dir, list, &record);
    let listed: HashSet<String> = list
        .files
        .iter()
        .map(|f| f.name.to_ascii_lowercase())
        .collect();
    let extra: Vec<PathBuf> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                .filter(|e| !listed.contains(&e.file_name().to_string_lossy().to_ascii_lowercase()))
                .map(|e| e.path())
                .collect()
        })
        .unwrap_or_default();
    if whole.len() == list.files.len() && extra.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for file in &list.files {
        if whole.contains(&file.name) {
            continue;
        }
        let target = dir.join(&file.name);
        if !matches(&target, file) {
            let waiting = staging.join(&file.sha256);
            if !matches(&waiting, file) {
                let _ = fs::remove_file(&waiting);
                fs::create_dir_all(staging).map_err(|e| e.to_string())?;
                fetch(file, &waiting)?;
                if !matches(&waiting, file) {
                    let _ = fs::remove_file(&waiting);
                    return Err(format!("{} arrived damaged", file.name));
                }
            }
            move_file(&waiting, &target)?;
        }
        whole.insert(file.name.clone());
    }
    for path in extra {
        fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    let files = list.files.iter().filter_map(|f| stamp(dir, f)).collect();
    write_record(record_path, &Record { files })
}

/// The files of *wanted* that the update must download: not in *dir* already, whole and
/// under the same name, and not waiting in *staging*.
pub fn missing<'a>(
    dir: &Path,
    current: Option<&List>,
    record_path: &Path,
    wanted: &'a List,
    staging: &Path,
) -> Vec<&'a EngineFile> {
    let in_place: HashSet<(String, String)> = match current {
        Some(list) => {
            let whole = unchanged(dir, list, &read_record(record_path));
            list.files
                .iter()
                .filter(|f| whole.contains(&f.name))
                .map(|f| (f.name.clone(), f.sha256.clone()))
                .collect()
        }
        None => HashSet::new(),
    };
    wanted
        .files
        .iter()
        .filter(|f| !in_place.contains(&(f.name.clone(), f.sha256.clone())))
        .filter(|f| !matches(&staging.join(&f.sha256), f))
        .collect()
}

/// Download what *wanted* needs into *staging* and leave nothing else there. Bytes to
/// download first, so the caller can show how much.
pub fn prefetch(
    dir: &Path,
    current: Option<&List>,
    record_path: &Path,
    wanted: &List,
    staging: &Path,
    fetch: Fetch,
) -> Result<(), String> {
    wanted.validate()?;
    let needed = missing(dir, current, record_path, wanted, staging);
    let keep: HashSet<&str> = wanted.files.iter().map(|f| f.sha256.as_str()).collect();
    if let Ok(entries) = fs::read_dir(staging) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let sha = name.strip_suffix(".partial").unwrap_or(&name);
            if !keep.contains(sha) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
    if needed.is_empty() {
        return Ok(());
    }
    fs::create_dir_all(staging).map_err(|e| e.to_string())?;
    let total: u64 = needed.iter().map(|f| f.bytes).sum();
    let free = fs2::available_space(staging).map_err(|e| e.to_string())?;
    if free < total + RESERVE {
        return Err("There isn’t enough free space for the update.".into());
    }
    for file in needed {
        let target = staging.join(&file.sha256);
        fetch(file, &target)?;
        if !matches(&target, file) {
            let _ = fs::remove_file(&target);
            return Err(format!("{} arrived damaged", file.name));
        }
    }
    Ok(())
}

/// Bytes a download of *files* would bring.
pub fn bytes(files: &[&EngineFile]) -> u64 {
    files.iter().map(|f| f.bytes).sum()
}

/// Where this Aulo keeps its engine files and their list.
pub struct Places {
    pub dir: PathBuf,
    pub list: Option<List>,
    pub staging: PathBuf,
    pub record: PathBuf,
}

pub fn places(app: &tauri::AppHandle) -> Result<Places, String> {
    let resources = crate::engine::resources(app)?;
    let engine = resources.join("engine");
    let base = crate::data_dir(app)?;
    let list_path = engine.join(LIST);
    Ok(Places {
        dir: engine.join("yue2cpp"),
        list: list_path
            .is_file()
            .then(|| List::read(&list_path))
            .transpose()?,
        staging: staging(&base),
        record: base.join(RECORD),
    })
}

/// Where an update's engine files wait to be moved in.
pub fn staging(base: &Path) -> PathBuf {
    base.join("updates").join("engine")
}

/// Download one engine file by its SHA-256, resuming what an earlier try left, and
/// report the bytes on disk (counting from *done*) as they arrive.
pub fn download(
    file: &EngineFile,
    target: &Path,
    done: u64,
    report: &(dyn Fn(u64) + Sync),
    stop: &(dyn Fn() -> bool + Sync),
) -> Result<(), String> {
    struct Sink<'a> {
        report: &'a (dyn Fn(u64) + Sync),
        stop: &'a (dyn Fn() -> bool + Sync),
    }
    impl crate::models::Transfers for Sink<'_> {
        fn stopped(&self) -> bool {
            (self.stop)()
        }
        fn reached(&self, bytes: u64) {
            (self.report)(bytes)
        }
        fn note(&self, _phase: &str, _message: &str) {}
    }
    valid_file(file)?;
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(30))
        .user_agent("Aulo update")
        .build()
        .map_err(|e| e.to_string())?;
    let partial = target.with_extension("partial");
    if fs::metadata(&partial).is_ok_and(|m| m.len() > file.bytes) {
        let _ = fs::remove_file(&partial);
    }
    let source = crate::models::ModelFile {
        path: file.name.clone(),
        url: format!("{FILES_URL}{}", file.sha256),
        bytes: file.bytes,
        sha256: file.sha256.clone(),
    };
    let sink = Sink { report, stop };
    crate::models::transfer(
        &client,
        &source,
        &partial,
        &sink,
        done,
        crate::models::PATIENCE,
    )?;
    if !matches(&partial, file) {
        let _ = fs::remove_file(&partial);
        return Err(format!("{} arrived damaged", file.name));
    }
    fs::rename(&partial, target).map_err(|e| e.to_string())
}

/// Whether the engine folder is ready for the engine to start.
#[derive(Default)]
enum Readiness {
    /// Not looked at yet in this run.
    #[default]
    Unknown,
    Preparing,
    Ready,
    Failed(Instant),
}

/// The engine folder's readiness, for the engine and for the engine's status.
#[derive(Default)]
pub struct EngineFiles {
    state: Mutex<Readiness>,
    changed: Condvar,
}

/// How long after a failure the next look waits.
const RETRY_AFTER: Duration = Duration::from_secs(60);

impl EngineFiles {
    /// Claim the work of preparing the folder, when nobody is doing it and it is not ready.
    fn claim(&self) -> bool {
        let mut state = self.state.held();
        let claim = match *state {
            Readiness::Unknown => true,
            Readiness::Failed(at) => at.elapsed() >= RETRY_AFTER,
            Readiness::Preparing | Readiness::Ready => false,
        };
        if claim {
            *state = Readiness::Preparing;
        }
        claim
    }

    fn finish(&self, ready: bool) {
        *self.state.held() = if ready {
            Readiness::Ready
        } else {
            Readiness::Failed(Instant::now())
        };
        self.changed.notify_all();
    }

    fn is_ready(&self) -> bool {
        matches!(*self.state.held(), Readiness::Ready)
    }
}

/// Look at the engine folder and repair it, once per run, or again a minute after a
/// failure. Blocks; call it off the main thread.
pub fn prepare(app: &tauri::AppHandle) {
    let files = app.state::<EngineFiles>();
    if !files.claim() {
        return;
    }
    let result = places(app).and_then(|places| {
        let Some(list) = places.list.as_ref() else {
            return Ok(());
        };
        let fetch =
            |file: &EngineFile, target: &Path| download(file, target, 0, &|_| {}, &|| false);
        place(&places.dir, list, &places.staging, &places.record, &fetch)
    });
    if let Err(error) = &result {
        crate::updates::note(app, &format!("engine files: {error}"));
    }
    files.finish(result.is_ok());
}

/// Wait until the engine folder is ready, preparing it here when nobody is; an error when
/// it could not be made ready or *cancelled* says to stop waiting.
pub fn wait(app: &tauri::AppHandle, cancelled: impl Fn() -> bool) -> Result<(), &'static str> {
    prepare(app);
    let files = app.state::<EngineFiles>();
    let mut state = files.state.held();
    loop {
        match *state {
            Readiness::Ready => return Ok(()),
            Readiness::Failed(_) | Readiness::Unknown => return Err("engine_files"),
            Readiness::Preparing => {}
        }
        if cancelled() {
            return Err("cancelled");
        }
        state = files
            .changed
            .wait_timeout(state, Duration::from_millis(200))
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .0;
    }
}

/// None when the engine folder is ready; otherwise the engine's state and what to say.
pub fn status(app: &tauri::AppHandle) -> Option<(&'static str, &'static str)> {
    let files = app.state::<EngineFiles>();
    if files.is_ready() {
        return None;
    }
    // A failure is tried again, at most once a minute.
    let handle = app.clone();
    std::thread::spawn(move || prepare(&handle));
    let state = files.state.held();
    Some(match *state {
        Readiness::Ready => return None,
        Readiness::Failed(_) => (
            "not_installed",
            "Part of Aulo’s music engine is missing. Connect to the internet and Aulo gets it again by itself.",
        ),
        Readiness::Unknown | Readiness::Preparing => (
            "unavailable",
            "Aulo is finishing an update. This takes a moment.",
        ),
    })
}

#[cfg(test)]
mod tests;

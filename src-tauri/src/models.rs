//! Model preparation is independent of runtime readiness. Only pinned data files are fetched.
use crate::Held;
use reqwest::{
    blocking::Client,
    header::{CONTENT_RANGE, RANGE},
    StatusCode,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::Manager;

const RESERVE: u64 = 512 * 1024 * 1024;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelFile {
    pub path: String,
    pub url: String,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub schema_version: u32,
    pub id: String,
    pub label: String,
    pub core_version: String,
    pub license: String,
    pub license_url: String,
    pub files: Vec<ModelFile>,
}
impl Manifest {
    fn total(&self) -> u64 {
        self.files.iter().map(|f| f.bytes).sum()
    }
    fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 || self.files.is_empty() {
            return Err("The model catalog is not supported.".into());
        }
        let mut paths = std::collections::HashSet::new();
        for file in &self.files {
            if file.path.is_empty()
                || file.path.contains('\\')
                || file.path.contains(':')
                || Path::new(&file.path)
                    .components()
                    .any(|c| !matches!(c, Component::Normal(_)))
                || !paths.insert(&file.path)
            {
                return Err("The model catalog contains an invalid path.".into());
            }
            if file.sha256.len() != 64
                || !file.sha256.bytes().all(|c| c.is_ascii_hexdigit())
                || file.bytes == 0
            {
                return Err("The model catalog contains an invalid checksum or size.".into());
            }
            // The official checkpoints, or the GGUF files yue2.cpp's author publishes
            // (GROOVE: the local Q8_0 conversion is tensor-for-tensor identical).
            if !file.url.starts_with("https://huggingface.co/m-a-p/")
                && !file
                    .url
                    .starts_with("https://huggingface.co/Serveurperso/YuE2-GGUF/")
            {
                return Err("The model source is not supported.".into());
            }
        }
        Ok(())
    }
}
/// The models the engine runs, and nothing else: the GGUF files with the tokenizer and
/// licences (4.3 GB). A computer without a plan gets none: it could not make songs
/// with them.
pub fn manifest() -> Result<Manifest, String> {
    crate::plan::current().map_err(String::from)?;
    bundled_manifest()
}

pub fn bundled_manifest() -> Result<Manifest, String> {
    let text = include_str!("../../manifests/music-models-gguf.json");
    let m: Manifest = serde_json::from_str(text).map_err(|e| e.to_string())?;
    m.validate()?;
    Ok(m)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupStatus {
    pub phase: String,
    pub operation: Option<String>,
    pub completed_bytes: u64,
    pub total_bytes: u64,
    pub current_file: Option<String>,
    pub message: String,
    pub model_root: Option<String>,
    pub models_verified: bool,
    pub runtime_state: String,
    pub generation_ready: bool,
}
impl SetupStatus {
    fn initial(total: u64) -> Self {
        Self {
            phase: "not_started".into(),
            operation: None,
            completed_bytes: 0,
            total_bytes: total,
            current_file: None,
            message: "Download the music models, or choose a folder that already has them.".into(),
            model_root: None,
            models_verified: false,
            runtime_state: "not_bundled".into(),
            generation_ready: false,
        }
    }
}
#[derive(Default)]
struct Inner {
    status: Mutex<Option<SetupStatus>>,
    busy: AtomicBool,
    pause: AtomicBool,
}
#[derive(Clone, Default)]
pub struct ModelManager(Arc<Inner>);
impl ModelManager {
    fn update(&self, f: impl FnOnce(&mut SetupStatus)) {
        if let Some(s) = self.0.status.held().as_mut() {
            f(s);
        }
    }
    fn phase(&self, phase: &str, message: &str) {
        self.update(|s| {
            s.phase = phase.into();
            s.message = message.into();
        });
    }
    fn begin(&self, root: &Path, total: u64) -> Result<(), String> {
        if self
            .0
            .busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err("The music models are already being prepared.".into());
        }
        self.0.pause.store(false, Ordering::SeqCst);
        let mut status = SetupStatus::initial(total);
        status.phase = "checking".into();
        status.message = "Checking the music models…".into();
        status.model_root = Some(root.to_string_lossy().into_owned());
        *self.0.status.held() = Some(status);
        Ok(())
    }
    fn cancelled(&self) -> bool {
        self.0.pause.load(Ordering::SeqCst)
    }
}
/// Where a download reports how far it got, and learns that it should stop. The
/// models' download and the engine files an update brings both use `transfer`.
pub(crate) trait Transfers {
    fn stopped(&self) -> bool;
    /// Bytes of everything being downloaded that are on disk now.
    fn reached(&self, bytes: u64);
    /// What the download is doing now, in words for the person.
    fn note(&self, phase: &str, message: &str);
}
impl Transfers for ModelManager {
    fn stopped(&self) -> bool {
        self.cancelled()
    }
    fn reached(&self, bytes: u64) {
        self.update(|s| s.completed_bytes = bytes);
    }
    fn note(&self, phase: &str, message: &str) {
        self.phase(phase, message);
    }
}
struct BusyGuard(ModelManager);
impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.0 .0.busy.store(false, Ordering::SeqCst);
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedModels {
    #[serde(default)]
    format: crate::FormatVersion,
    manifest_id: String,
    model_root: PathBuf,
    /// Size and modification time of every file when its checksum last passed.
    #[serde(default)]
    verified_files: Vec<FileStamp>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileStamp {
    path: String,
    bytes: u64,
    modified_nanos: u128,
}
fn stamp(root: &Path, file: &ModelFile) -> Option<FileStamp> {
    let metadata = fs::metadata(root.join(&file.path)).ok()?;
    let modified = metadata.modified().ok()?;
    let nanos = modified
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_nanos();
    (metadata.is_file() && metadata.len() == file.bytes).then(|| FileStamp {
        path: file.path.clone(),
        bytes: metadata.len(),
        modified_nanos: nanos,
    })
}
/// Unchanged files keep a checksum verification across restarts. Any size or
/// modification-time difference requires a full checksum pass again.
fn unchanged_since_verification(root: &Path, m: &Manifest, saved: &[FileStamp]) -> bool {
    saved.len() == m.files.len()
        && m.files
            .iter()
            .zip(saved)
            .all(|(file, recorded)| stamp(root, file).as_ref() == Some(recorded))
}
fn save_verified(base: &Path, root: &Path, m: &Manifest) -> Result<(), String> {
    let stamps = m
        .files
        .iter()
        .map(|file| stamp(root, file))
        .collect::<Option<Vec<_>>>()
        .ok_or("A model file changed during verification. Please verify again.")?;
    write_selection(base, root, &m.id, stamps)
}
#[cfg(test)]
fn save_selection(base: &Path, root: &Path, manifest_id: &str) -> Result<(), String> {
    write_selection(base, root, manifest_id, Vec::new())
}
fn write_selection(
    base: &Path,
    root: &Path,
    manifest_id: &str,
    verified_files: Vec<FileStamp>,
) -> Result<(), String> {
    fs::create_dir_all(base).map_err(io_error)?;
    let saved = SavedModels {
        format: crate::FormatVersion::CURRENT,
        manifest_id: manifest_id.into(),
        model_root: root.to_path_buf(),
        verified_files,
    };
    let mut tmp = tempfile::NamedTempFile::new_in(base).map_err(io_error)?;
    serde_json::to_writer(&mut tmp, &saved).map_err(|e| e.to_string())?;
    tmp.as_file().sync_all().map_err(io_error)?;
    tmp.persist(base.join("models.json"))
        .map_err(|e| io_error(e.error))?;
    Ok(())
}
fn io_error(e: std::io::Error) -> String {
    format!("Aulo couldn’t save the music models here ({e}).")
}
fn managed_root(base: &Path, m: &Manifest) -> PathBuf {
    models_home(base).join(&m.id)
}

/// Where Aulo keeps the music models it downloads: `<data>/models`.
///
/// yue2.cpp opens files through Windows' legacy code page, so on Windows the models need
/// a path in plain ASCII. A Windows account named in Chinese, Japanese, Korean or any
/// other script puts Aulo's data folder outside it; the models then live under
/// `C:\ProgramData\Aulo` instead, in a folder of that account's own.
pub fn models_home(base: &Path) -> PathBuf {
    models_home_for(
        &base.join("models"),
        cfg!(windows),
        std::env::var_os("ProgramData").map(PathBuf::from),
    )
}

fn models_home_for(own: &Path, windows: bool, program_data: Option<PathBuf>) -> PathBuf {
    if !windows || own.to_string_lossy().is_ascii() {
        return own.to_path_buf();
    }
    let shared = program_data
        .filter(|p| p.to_string_lossy().is_ascii())
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    // One folder per account, named after its own data folder so it never changes.
    let digest = Sha256::digest(own.to_string_lossy().as_bytes());
    let account = hex(&digest[..8]);
    shared.join("Aulo").join(account).join("models")
}

/// Where the Windows uninstaller looks for models kept outside Aulo's data folder
/// (`src-tauri/windows/hooks.nsh`).
pub const MODELS_HOME_NOTE: &str = "models-home.txt";

/// Tell the uninstaller where the models live when that is not Aulo's own data folder,
/// which it deletes anyway; the note goes with that folder. Best effort.
pub fn note_models_home(base: &Path) {
    let home = models_home(base);
    let note = base.join(MODELS_HOME_NOTE);
    if home == base.join("models") {
        let _ = fs::remove_file(note);
    } else if fs::create_dir_all(base).is_ok() {
        let _ = fs::write(note, home.to_string_lossy().as_bytes());
    }
}

/// yue2.cpp cannot open a folder like this on Windows (see `models_home`).
fn unreadable_on_windows(folder: &Path) -> bool {
    cfg!(windows) && !folder.to_string_lossy().is_ascii()
}
fn base_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    crate::data_dir(app)
}
/// Lowercase hex, as the manifests write SHA-256 digests.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn ensure_not_symlink(path: &Path) -> Result<(), String> {
    for ancestor in path.ancestors() {
        if fs::symlink_metadata(ancestor).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err("Aulo can’t download into this folder. Choose a folder that already has the music models instead.".into());
        }
    }
    Ok(())
}
fn partial_path(root: &Path, file: &ModelFile) -> PathBuf {
    root.join(format!("{}.part", file.path))
}
fn lock_storage(base: &Path) -> Result<File, String> {
    fs::create_dir_all(base).map_err(io_error)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(base.join("model-preparation.lock"))
        .map_err(io_error)?;
    fs2::FileExt::try_lock_exclusive(&file).map_err(|_| {
        "Another Aulo window is preparing the music models. Wait for it to finish.".to_string()
    })?;
    Ok(file)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelPlan {
    pub label: String,
    pub total_bytes: u64,
    /// What still has to come over the network: the set less what is already here,
    /// whole or in part, and less what an earlier set hands over.
    pub download_bytes: u64,
    /// An earlier set of models is here and this download replaces it.
    pub replaces_older: bool,
    pub required_free_bytes: u64,
    pub free_bytes: Option<u64>,
    pub destination: String,
    pub license: String,
    pub license_url: String,
    pub file_count: usize,
}
#[tauri::command]
pub async fn model_plan(app: tauri::AppHandle) -> Result<ModelPlan, String> {
    let base = base_path(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let m = manifest()?;
        let root = managed_root(&base, &m);
        let space = space_for(&base, &root, &m);
        let download = m.total().saturating_sub(space.present + space.reused);
        let nearest = base.ancestors().find(|p| p.exists());
        Ok(ModelPlan {
            label: m.label.clone(),
            total_bytes: m.total(),
            download_bytes: download,
            replaces_older: space.older,
            // The earlier set goes before the download starts, so its space counts.
            required_free_bytes: download.saturating_sub(space.freed) + RESERVE,
            free_bytes: nearest.and_then(|p| fs2::available_space(p).ok()),
            destination: root.to_string_lossy().into_owned(),
            license: m.license,
            license_url: m.license_url,
            file_count: m.files.len(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}
/// What a download of `m` into `root` finds on disk.
#[derive(Debug, Default, PartialEq)]
struct Space {
    /// Bytes of `m` already in `root`: whole files, and downloads left part way.
    present: u64,
    /// Bytes an earlier set hands over unchanged ([`adopt_previous`]).
    reused: u64,
    /// Bytes of earlier sets deleted before the download starts.
    freed: u64,
    /// Whether there is an earlier set at all.
    older: bool,
}

fn space_for(base: &Path, root: &Path, m: &Manifest) -> Space {
    let previous = previous_sets(base, root);
    let mut space = Space {
        older: !previous.is_empty(),
        ..Space::default()
    };
    for f in &m.files {
        let whole = |folder: &Path| {
            fs::symlink_metadata(folder.join(&f.path))
                .is_ok_and(|x| x.is_file() && x.len() == f.bytes)
        };
        if whole(root) {
            space.present += f.bytes;
        } else if !root.join(&f.path).exists() && previous.iter().any(|old| whole(old)) {
            space.reused += f.bytes;
        } else {
            space.present +=
                fs::metadata(partial_path(root, f)).map_or(0, |x| x.len().min(f.bytes));
        }
    }
    let earlier: u64 = previous
        .iter()
        .map(|p| crate::support::folder_bytes(p))
        .sum();
    space.freed = earlier.saturating_sub(space.reused);
    space
}

/// Earlier model sets in Aulo's own folder: what [`adopt_previous`] takes files from.
fn previous_sets(base: &Path, root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(models_home(base)) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|old| old != root && fs::symlink_metadata(old).is_ok_and(|meta| meta.is_dir()))
        .collect()
}

/// The verified model folder, if model preparation has completed for this manifest.
pub fn verified_root(app: &tauri::AppHandle, manager: &ModelManager) -> Option<PathBuf> {
    let mut state = manager.0.status.held();
    if state.is_none() {
        let m = manifest().ok()?;
        *state = Some(restore_status(&base_path(app).ok()?, &m));
    }
    let status = state.as_ref()?;
    (status.models_verified && status.phase == "verified")
        .then(|| status.model_root.as_ref().map(PathBuf::from))
        .flatten()
}
/// What the problem report says about the music models, as label and value lines.
/// Works on any computer, with or without an engine plan.
pub fn report_lines(app: &tauri::AppHandle, manager: &ModelManager) -> Vec<(String, String)> {
    let Ok(base) = base_path(app) else {
        return vec![("State".into(), "Aulo’s data folder can’t be found".into())];
    };
    let saved = fs::read(base.join("models.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<SavedModels>(&bytes).ok());
    let m = manifest().ok();
    if m.is_some() {
        // Fills in the state on first use, as Settings would.
        let _ = verified_root(app, manager);
    }
    let status = manager.0.status.held().clone();
    let mut lines = Vec::new();
    lines.push((
        "Set for this computer".into(),
        match &m {
            Some(m) => format!(
                "{} ({}), {} files, {:.2} GB",
                m.label,
                m.id,
                m.files.len(),
                m.total() as f64 / 1e9
            ),
            None => "none: this computer has no engine plan".into(),
        },
    ));
    lines.push((
        "State".into(),
        match &status {
            Some(s) => format!("{} ({})", s.phase, s.message),
            None => "not looked at yet".into(),
        },
    ));
    lines.push((
        "Recorded set".into(),
        match &saved {
            Some(saved) => {
                let own = saved.model_root.starts_with(models_home(&base));
                format!(
                    "{}, {} files checked, in {} ({})",
                    saved.manifest_id,
                    saved.verified_files.len(),
                    if own {
                        "Aulo’s own folder"
                    } else {
                        "a folder the person chose"
                    },
                    saved.model_root.display()
                )
            }
            None => "none".into(),
        },
    ));
    let home = models_home(&base);
    let mut kept: Vec<String> = fs::read_dir(&home)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| {
                    let bytes = crate::support::folder_bytes(&e.path());
                    format!(
                        "{} ({:.2} GB)",
                        e.file_name().to_string_lossy(),
                        bytes as f64 / 1e9
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    kept.sort();
    lines.push((
        "Aulo’s models folder".into(),
        format!(
            "{}: {}",
            home.display(),
            if kept.is_empty() {
                "empty".into()
            } else {
                kept.join(", ")
            }
        ),
    ));
    lines
}

/// A song found the music models damaged: they must be checked again before the next
/// song, which Settings › Music models offers.
pub fn needs_checking(app: &tauri::AppHandle) {
    // On disk too: a damaged file can keep its size and modification time (a silent disk
    // error), and Aulo would otherwise call it checked again after a restart.
    if let Ok(base) = base_path(app) {
        forget_verification(&base);
    }
    let manager = app.state::<ModelManager>();
    manager.update(|s| {
        if s.models_verified {
            s.models_verified = false;
            s.phase = "unverified".into();
            s.operation = Some("verify".into());
            s.message = "Aulo needs to check the music models again before using them.".into();
        }
    });
}
/// Polled by setup and Settings. Off the main thread: on a computer that cannot make
/// songs, the plan is looked at again now and then, which runs `nvidia-smi` on Windows.
#[tauri::command]
pub async fn model_status(app: tauri::AppHandle) -> Result<SetupStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let manager = app.state::<ModelManager>();
        let mut state = manager.0.status.held();
        if state.is_none() {
            let m = manifest()?;
            let base = base_path(&app)?;
            *state = Some(restore_status(&base, &m));
        }
        Ok(state.as_ref().unwrap().clone())
    })
    .await
    .map_err(|e| e.to_string())?
}
/// Keep which models were chosen but not that they passed their check.
fn forget_verification(base: &Path) {
    let Ok(bytes) = fs::read(base.join("models.json")) else {
        return;
    };
    let Ok(saved) = serde_json::from_slice::<SavedModels>(&bytes) else {
        return;
    };
    if !saved.verified_files.is_empty() {
        let _ = write_selection(base, &saved.model_root, &saved.manifest_id, Vec::new());
    }
}

fn restore_status(base: &Path, m: &Manifest) -> SetupStatus {
    let mut s = SetupStatus::initial(m.total());
    if let Ok(bytes) = fs::read(base.join("models.json")) {
        if let Ok(saved) = serde_json::from_slice::<SavedModels>(&bytes) {
            if saved.manifest_id == m.id
                && unchanged_since_verification(&saved.model_root, m, &saved.verified_files)
            {
                s.phase = "verified".into();
                s.models_verified = true;
                s.completed_bytes = m.total();
                s.model_root = Some(saved.model_root.to_string_lossy().into_owned());
                s.message = "Music models are ready.".into();
            } else if saved.manifest_id == m.id {
                s.phase = "unverified".into();
                s.operation = Some("verify".into());
                s.model_root = Some(saved.model_root.to_string_lossy().into_owned());
                s.message = "Aulo needs to check the music models again before using them.".into();
            }
        }
    }
    if s.model_root.is_none() && managed_root(base, m).exists() {
        s.phase = "paused".into();
        s.operation = Some("download".into());
        s.message = "Your download was paused. Pick up where you left off.".into();
        s.model_root = Some(managed_root(base, m).to_string_lossy().into_owned());
    }
    s
}

/// YuE2's own terms: CC BY-NC 4.0 and the permission for individual creators.
const MODEL_LICENSE: &str =
    "https://github.com/multimodal-art-projection/YuE/blob/main/MODEL_LICENSE";

#[tauri::command]
pub fn open_model_license(app: tauri::AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener()
        .open_url(MODEL_LICENSE, None::<&str>)
        .map_err(|_| "The license page couldn’t be opened.".to_string())
}

#[tauri::command]
pub fn pause_models(app: tauri::AppHandle, manager: tauri::State<ModelManager>) {
    manager.0.pause.store(true, Ordering::SeqCst);
    // Paused on purpose: it stays paused until the person resumes it.
    if let Ok(base) = base_path(&app) {
        forget_download(&base);
    }
}

/// Present while a download the person started has not finished: Aulo quit, crashed or
/// lost the connection meanwhile. The next start picks it up by itself.
const RESUME: &str = "download-unfinished";

fn remember_download(base: &Path) {
    let _ = fs::create_dir_all(base).and_then(|_| fs::write(base.join(RESUME), b""));
}
fn forget_download(base: &Path) {
    let _ = fs::remove_file(base.join(RESUME));
}
/// Whether the download should pick up by itself on this start: the person started it,
/// did not pause it, and it is neither finished nor replaced by a folder they chose.
fn resumes_by_itself(base: &Path, m: &Manifest) -> bool {
    base.join(RESUME).exists() && restore_status(base, m).phase == "paused"
}

/// At start: continue a download that Aulo's last run did not finish.
pub fn resume_unfinished(app: &tauri::AppHandle) {
    let Ok(base) = base_path(app) else {
        return;
    };
    note_models_home(&base);
    let Ok(m) = manifest() else {
        return;
    };
    if !resumes_by_itself(&base, &m) {
        forget_download(&base);
        return;
    }
    let _ = start_download(app, &app.state::<ModelManager>());
}

/// Whether the music models are being downloaded right now (quitting asks first).
pub fn downloading(manager: &ModelManager) -> bool {
    manager.0.busy.load(Ordering::SeqCst)
        && manager
            .0
            .status
            .held()
            .as_ref()
            .is_some_and(|s| s.operation.as_deref() == Some("download"))
}

fn finish(manager: &ModelManager, result: Result<(), String>) {
    if let Err(error) = result {
        manager.update(|s| {
            s.models_verified = false;
            s.phase = if manager.cancelled() {
                "paused"
            } else {
                "failed"
            }
            .into();
            s.message = if manager.cancelled() {
                "Paused. What’s downloaded so far is kept.".into()
            } else {
                error
            };
        });
    }
}
#[tauri::command]
pub fn download_models(
    app: tauri::AppHandle,
    manager: tauri::State<ModelManager>,
    terms_accepted: bool,
) -> Result<(), String> {
    if !terms_accepted {
        return Err("Agree to the music models’ license first.".into());
    }
    start_download(&app, &manager)?;
    if let Ok(base) = base_path(&app) {
        remember_download(&base);
    }
    Ok(())
}

fn start_download(app: &tauri::AppHandle, manager: &ModelManager) -> Result<(), String> {
    let m = manifest()?;
    let base = base_path(app)?;
    let root = managed_root(&base, &m);
    note_models_home(&base);
    ensure_not_symlink(&base)?;
    ensure_not_symlink(&root)?;
    manager.begin(&root, m.total())?;
    manager.update(|s| s.operation = Some("download".into()));
    let manager = manager.clone();
    std::thread::spawn(move || {
        let _guard = BusyGuard(manager.clone());
        // Hours on a slow connection: the computer must not fall asleep meanwhile.
        let _awake = crate::runner::KeepAwake::start();
        let result = (|| {
            let _lock = lock_storage(&base)?;
            adopt_previous(&base, &root, &m)?;
            fs::create_dir_all(&root).map_err(io_error)?;
            let client = Client::builder()
                .https_only(true)
                .connect_timeout(Duration::from_secs(15))
                .timeout(Duration::from_secs(30))
                .user_agent("Aulo/0.1 model-preparation")
                .build()
                .map_err(|e| e.to_string())?;
            prepare_downloads(&client, &root, &m, &manager)?;
            save_verified(&base, &root, &m)?;
            forget_download(&base);
            manager.phase("verified", "Music models are ready.");
            manager.update(|s| {
                s.models_verified = true;
                s.current_file = None;
            });
            Ok(())
        })();
        finish(&manager, result);
    });
    Ok(())
}
/// Delete Aulo's own copy of the music models: its models folder (downloaded files,
/// partial downloads and converted engine files) and its record of them. A folder the
/// person chose themselves lies outside it and is never touched; Aulo only stops using
/// it. Returns that folder, if there was one.
pub fn remove_model_files(base: &Path) -> Result<Option<PathBuf>, String> {
    let _lock = lock_storage(base)?;
    let models = models_home(base);
    let chosen = fs::read(base.join("models.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<SavedModels>(&bytes).ok())
        .map(|saved| saved.model_root)
        .filter(|root| !root.starts_with(&models));
    match fs::symlink_metadata(&models) {
        // Never follow a link out of Aulo's folder.
        Ok(meta) if meta.file_type().is_symlink() => fs::remove_file(&models),
        Ok(_) => fs::remove_dir_all(&models),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
    .map_err(|_| {
        "Aulo couldn’t remove the music models. Close other apps using them and try again."
            .to_string()
    })?;
    forget_download(base);
    match fs::remove_file(base.join("models.json")) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err("Aulo couldn’t finish removing the music models. Try again.".into())
        }
        _ => {}
    }
    Ok(chosen)
}

/// Every folder in Aulo's own `models` folder except `keep`, any folder holding it and
/// anything inside it: what choosing `keep` replaces. Links are listed, not followed.
fn managed_except(base: &Path, keep: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(models_home(base)) else {
        return Vec::new();
    };
    // Compare real locations too: the same folder can be named through a link.
    let real_keep = fs::canonicalize(keep).unwrap_or_else(|_| keep.to_path_buf());
    let related = |a: &Path, b: &Path| a.starts_with(b) || b.starts_with(a);
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let real = fs::canonicalize(path).unwrap_or_else(|_| path.clone());
            !related(path, keep) && !related(&real, &real_keep)
        })
        .collect()
}

/// Delete what [`managed_except`] lists. One set of weights per computer.
fn remove_managed_except(base: &Path, keep: &Path) -> Result<(), String> {
    for path in managed_except(base, keep) {
        let removed = match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() => fs::remove_file(&path),
            Ok(meta) if meta.is_dir() => fs::remove_dir_all(&path),
            _ => continue,
        };
        removed.map_err(|_| {
            "Aulo couldn’t remove an older copy of the music models. Close other apps using them and try again."
                .to_string()
        })?;
    }
    Ok(())
}

/// How much of Aulo's own download choosing `folder` would delete; 0 when the folder is
/// that download (or nothing was downloaded), so there is nothing to ask about.
#[tauri::command]
pub async fn replaced_bytes(app: tauri::AppHandle, folder: String) -> Result<u64, String> {
    let base = base_path(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let keep = PathBuf::from(&folder);
        let keep = keep.canonicalize().unwrap_or(keep);
        Ok(managed_except(&base, &keep)
            .iter()
            .filter(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()))
            .map(|p| crate::support::folder_bytes(p))
            .sum())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Before downloading `m` into `root`: files an earlier model set left in Aulo's own
/// folder (after an update, say) that `m` lists at the same place and size are moved
/// over, then every earlier folder is deleted. Only what changed is downloaded again,
/// and there is never a second set of weights. Moved files are checked like any other.
fn adopt_previous(base: &Path, root: &Path, m: &Manifest) -> Result<(), String> {
    for old in previous_sets(base, root) {
        for file in &m.files {
            let (from, to) = (old.join(&file.path), root.join(&file.path));
            let same_size = fs::symlink_metadata(&from)
                .is_ok_and(|meta| meta.is_file() && meta.len() == file.bytes);
            if same_size && !to.exists() {
                if let Some(parent) = to.parent() {
                    fs::create_dir_all(parent).map_err(io_error)?;
                }
                // Best effort: a file that cannot be moved is downloaded instead.
                let _ = fs::rename(&from, &to);
            }
        }
    }
    remove_managed_except(base, root)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemovedModels {
    /// A folder of the person's own that Aulo stopped using but did not delete.
    pub kept_folder: Option<String>,
}

/// Settings › Remove music models.
#[tauri::command]
pub async fn remove_models(
    app: tauri::AppHandle,
    manager: tauri::State<'_, ModelManager>,
    songs: tauri::State<'_, crate::songs::SongService>,
) -> Result<RemovedModels, String> {
    // Removing works on any computer, even one that cannot make songs.
    let m = manifest().ok();
    let base = base_path(&app)?;
    if manager
        .0
        .busy
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("The music models are being prepared. Pause or finish that first.".into());
    }
    let _guard = BusyGuard(manager.inner().clone());
    let base_for_status = base.clone();
    // From here on nothing may start a song with these models.
    manager.update(|s| {
        s.models_verified = false;
        s.phase = "removing".into();
        s.message = "Removing the music models…".into();
    });
    let songs = songs.inner().clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        songs.unload_engine()?;
        remove_model_files(&base).map(|kept| (kept, base))
    })
    .await
    .map_err(|e| e.to_string())?;
    // Whatever happened, read the state back from disk: after a partial removal the
    // models must not be considered ready, and after a refusal they still are.
    *manager.0.status.held() = m.map(|m| restore_status(&base_for_status, &m));
    result.map(|(kept, _)| RemovedModels {
        kept_folder: kept.map(|p| p.to_string_lossy().into_owned()),
    })
}

#[tauri::command]
pub async fn verify_models(
    app: tauri::AppHandle,
    manager: tauri::State<'_, ModelManager>,
    songs: tauri::State<'_, crate::songs::SongService>,
    folder: String,
) -> Result<(), String> {
    // A folder that checks out replaces Aulo's own copy, which a song may be reading.
    if songs.making_songs() {
        return Err(
            "Wait until the songs being made are finished, then choose the folder again.".into(),
        );
    }
    let root = PathBuf::from(folder)
        .canonicalize()
        .map_err(|_| "That folder can’t be opened. Choose it again.".to_string())?;
    if !root.is_dir() {
        return Err("Choose the folder that contains the music models.".into());
    }
    if unreadable_on_windows(&root) {
        return Err("Aulo can’t use music models from a folder whose location has letters other than English ones. Move the folder to one like C:\\Aulo Models, then choose it again.".into());
    }
    let m = manifest()?;
    let base = base_path(&app)?;
    manager.begin(&root, m.total())?;
    manager.update(|s| s.operation = Some("verify".into()));
    let manager = manager.inner().clone();
    let songs = songs.inner().clone();
    std::thread::spawn(move || {
        let _guard = BusyGuard(manager.clone());
        let result = (|| {
            let _lock = lock_storage(&base)?;
            verify_existing(&root, &m, &manager)?;
            // From now on these are the models; Aulo's own copy would be a second set.
            // The engine may still hold those files open (Windows cannot delete them then).
            songs.unload_engine()?;
            remove_managed_except(&base, &root)?;
            save_verified(&base, &root, &m)?;
            // Aulo's own download, if one was under way, is no longer wanted.
            forget_download(&base);
            manager.phase("verified", "Your music models are ready.");
            manager.update(|s| {
                s.models_verified = true;
                s.current_file = None;
            });
            Ok(())
        })();
        finish(&manager, result);
    });
    Ok(())
}

fn verify_existing(root: &Path, m: &Manifest, manager: &ModelManager) -> Result<(), String> {
    let mut completed = 0;
    for file in &m.files {
        manager.phase(
            "verifying",
            "Checking the music models. This usually takes less than a minute.",
        );
        manager.update(|s| s.current_file = Some(file.path.clone()));
        if !verify_file(&root.join(&file.path), file, manager, completed)? {
            return Err("Some music model files are missing or aren’t the versions Aulo needs. Download them again, or choose a folder that has them.".into());
        }
        completed += file.bytes;
    }
    manager.update(|s| s.completed_bytes = m.total());
    Ok(())
}
fn verify_file(
    path: &Path,
    expected: &ModelFile,
    manager: &ModelManager,
    base: u64,
) -> Result<bool, String> {
    if manager.cancelled() {
        return Err("Paused".into());
    }
    let metadata = match fs::metadata(path) {
        Ok(m) if m.is_file() && m.len() == expected.bytes => m,
        _ => return Ok(false),
    };
    let mut reader = File::open(path).map_err(io_error)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    let mut read = 0u64;
    loop {
        if manager.cancelled() {
            return Err("Paused".into());
        }
        let n = reader.read(&mut buffer).map_err(io_error)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        read += n as u64;
        manager.update(|s| s.completed_bytes = base + read.min(expected.bytes));
    }
    Ok(read == metadata.len() && hex(&hash.finalize()) == expected.sha256)
}
fn prepare_downloads(
    client: &Client,
    root: &Path,
    m: &Manifest,
    manager: &ModelManager,
) -> Result<(), String> {
    let mut complete = 0u64;
    for file in &m.files {
        if manager.cancelled() {
            return Err("Paused".into());
        }
        let target = root.join(&file.path);
        let partial = partial_path(root, file);
        ensure_not_symlink(&target)?;
        ensure_not_symlink(&partial)?;
        manager.update(|s| {
            s.current_file = Some(file.path.clone());
            s.completed_bytes = complete;
        });
        manager.phase("verifying", "Checking what’s already downloaded…");
        if verify_file(&target, file, manager, complete)? {
            complete += file.bytes;
            continue;
        }
        // Only managed model files may be replaced. Imported folders are read-only.
        if target.exists() {
            fs::remove_file(&target).map_err(io_error)?;
        }
        fs::create_dir_all(target.parent().unwrap()).map_err(io_error)?;
        if fs::metadata(&partial).is_ok_and(|m| m.len() > file.bytes) {
            fs::remove_file(&partial).map_err(io_error)?;
        }
        let offset = fs::metadata(&partial).map_or(0, |m| m.len());
        let free = fs2::available_space(root).map_err(io_error)?;
        if free < file.bytes.saturating_sub(offset) + RESERVE {
            return Err(
                "There isn’t enough free space. Free up some space, then resume the download."
                    .into(),
            );
        }
        // What an earlier download left counts as done, not as this download's speed.
        manager.update(|s| s.completed_bytes = complete + offset);
        if offset < file.bytes {
            transfer(client, file, &partial, manager, complete, PATIENCE)?;
        }
        manager.phase("verifying", "Checking the download…");
        if !verify_file(&partial, file, manager, complete)? {
            fs::remove_file(&partial).map_err(io_error)?;
            return Err(
                "Part of the download was damaged and was removed. Try again to download it fresh."
                    .into(),
            );
        }
        if manager.cancelled() {
            return Err("Paused".into());
        }
        fs::rename(&partial, &target).map_err(io_error)?;
        complete += file.bytes;
        manager.update(|s| s.completed_bytes = complete);
    }
    Ok(())
}

/// How long a download keeps trying while nothing arrives, and the first wait between
/// tries. A computer waking from sleep, or changing Wi-Fi, needs a while to get back
/// online; a few quick tries would give up before it does.
#[derive(Clone, Copy)]
pub(crate) struct Patience {
    window: Duration,
    first_wait: Duration,
}
pub(crate) const PATIENCE: Patience = Patience {
    window: Duration::from_secs(5 * 60),
    first_wait: Duration::from_secs(1),
};
/// The longest wait between two tries.
const LONGEST_WAIT: Duration = Duration::from_secs(30);

/// Why one range did not arrive: the connection, which is worth trying again, or
/// something trying again cannot fix (the disk, a pause).
#[derive(Debug)]
enum RangeError {
    Connection(String),
    Stop(String),
}
fn disk_error(e: std::io::Error) -> RangeError {
    RangeError::Stop(io_error(e))
}

// Bounded ranges keep pause responsive and avoid a multi-hour request timeout.
// A server ignoring Range is handled as a full response after truncating partial data.
pub(crate) fn transfer<P: Transfers>(
    client: &Client,
    file: &ModelFile,
    partial: &Path,
    manager: &P,
    base: u64,
    patience: Patience,
) -> Result<(), String> {
    let mut offset = fs::metadata(partial).map_or(0, |m| m.len());
    let mut failures: u32 = 0;
    // Since when nothing new has arrived, while the connection keeps failing.
    let mut stalled_since: Option<Instant> = None;
    // Hugging Face answers each request with a redirect to its file servers. The address
    // it redirects to is reused for the next ranges, saving a round trip per 8 MiB; it
    // expires, and then the next request goes through Hugging Face again. Every byte is
    // still checked against the pinned SHA-256.
    let mut source: Option<reqwest::Url> = None;
    while offset < file.bytes {
        if manager.stopped() {
            return Err("Paused".into());
        }
        manager.note(
            "downloading",
            "Downloading. You can pause and come back later.",
        );
        let result = transfer_range(client, file, partial, manager, base, offset, &mut source);
        match result {
            Ok(next) if next > offset => {
                offset = next;
                failures = 0;
                stalled_since = None;
            }
            Ok(_) => return Err("The download stopped making progress. Try again.".into()),
            Err(RangeError::Stop(error)) => return Err(error),
            Err(RangeError::Connection(error)) => {
                if manager.stopped() {
                    return Err("Paused".into());
                }
                source = None;
                // A slow or flaky connection that still moves forward is not a failure.
                let reached = fs::metadata(partial).map_or(0, |m| m.len());
                if reached > offset {
                    failures = 0;
                    stalled_since = None;
                }
                let since = *stalled_since.get_or_insert_with(Instant::now);
                if since.elapsed() >= patience.window {
                    return Err(error);
                }
                failures += 1;
                manager.note(
                    "retrying",
                    "Waiting for the internet connection. The download continues by itself.",
                );
                // 1 s, 2 s, 4 s … up to 30 s between tries.
                let wait = patience
                    .first_wait
                    .saturating_mul(1 << (failures - 1).min(5))
                    .min(LONGEST_WAIT);
                let start = Instant::now();
                while start.elapsed() < wait {
                    if manager.stopped() {
                        return Err("Paused".into());
                    }
                    std::thread::sleep(Duration::from_millis(100).min(wait));
                }
                offset = fs::metadata(partial).map_or(0, |m| m.len());
            }
        }
    }
    Ok(())
}
/// Bytes asked for at a time.
const RANGE_BYTES: u64 = 8 * 1024 * 1024;

fn transfer_range<P: Transfers>(
    client: &Client,
    file: &ModelFile,
    partial: &Path,
    manager: &P,
    base: u64,
    offset: u64,
    source: &mut Option<reqwest::Url>,
) -> Result<u64, RangeError> {
    transfer_range_sized(
        client,
        file,
        partial,
        manager,
        base,
        offset,
        source,
        RANGE_BYTES,
    )
}

#[allow(clippy::too_many_arguments)]
fn transfer_range_sized<P: Transfers>(
    client: &Client,
    file: &ModelFile,
    partial: &Path,
    manager: &P,
    base: u64,
    offset: u64,
    source: &mut Option<reqwest::Url>,
    range: u64,
) -> Result<u64, RangeError> {
    use RangeError::{Connection, Stop};
    let end = (offset + range - 1).min(file.bytes - 1);
    let url = source
        .clone()
        .map_or_else(|| file.url.clone(), |u| u.to_string());
    let mut response = client
        .get(&url)
        .header(RANGE, format!("bytes={offset}-{end}"))
        .header("Accept-Encoding", "identity")
        .send()
        .map_err(|_| {
            Connection(
                "Aulo couldn’t reach the download. Check your internet connection and try again."
                    .to_string(),
            )
        })?;
    let append = if response.status() == StatusCode::PARTIAL_CONTENT {
        let expected = format!("bytes {offset}-{end}/{}", file.bytes);
        if response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|h| h.to_str().ok())
            != Some(expected.as_str())
        {
            return Err(Connection(
                "The download was interrupted. Try again.".into(),
            ));
        }
        true
    } else if response.status() == StatusCode::OK {
        false
    } else {
        *source = None;
        return Err(Connection(format!(
            "The download isn’t available right now (error {}). Try again later.",
            response.status().as_u16()
        )));
    };
    if manager.stopped() {
        return Err(Stop("Paused".into()));
    }
    *source = Some(response.url().clone());
    let mut writer = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(!append)
        .append(append)
        .open(partial)
        .map_err(disk_error)?;
    let mut received = if append { offset } else { 0 };
    let limit = if append { end + 1 } else { file.bytes };
    let mut buffer = [0u8; 64 * 1024];
    loop {
        if manager.stopped() {
            writer.sync_all().map_err(disk_error)?;
            return Err(Stop("Paused".into()));
        }
        let n = response.read(&mut buffer).map_err(|_| {
            Connection("The connection dropped. What’s downloaded so far is kept.".to_string())
        })?;
        if n == 0 {
            break;
        }
        if received + n as u64 > limit {
            return Err(Connection(
                "The download was interrupted. Try again.".into(),
            ));
        }
        writer.write_all(&buffer[..n]).map_err(disk_error)?;
        received += n as u64;
        manager.reached(base + received);
    }
    writer.sync_all().map_err(disk_error)?;
    if received != limit {
        return Err(Connection(
            "The download stopped early. What’s downloaded so far is kept.".into(),
        ));
    }
    Ok(received)
}

#[cfg(test)]
mod tests;

mod audio;
mod collections;
mod covers;
mod drafts;
mod engine;
mod engine_files;
#[cfg(any(target_os = "macos", test))]
mod install_place;
mod lame;
mod lyrics;
mod models;
mod plan;
mod playback;
mod runner;
mod settings;
mod share;
mod songs;
mod storage;
mod support;
mod updates;
mod usage;
mod version;
mod video;
use serde::Serialize;
use sysinfo::{Disks, System};
use tauri::Manager;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Hardware {
    pub(crate) platform: String,
    pub(crate) arch: String,
    pub(crate) chip: String,
    /// The operating system's own name for its version, such as "macOS 15.6".
    pub(crate) os_version: Option<String>,
    pub(crate) memory_gi_b: f64,
    pub(crate) free_disk_gi_b: Option<f64>,
    pub(crate) gpu: Option<String>,
    pub(crate) gpu_memory_gi_b: Option<f64>,
    /// The NVIDIA driver's version, when `nvidia-smi` could tell.
    pub(crate) gpu_driver: Option<String>,
    /// The card's CUDA compute capability, such as "8.6", when the driver reports it.
    pub(crate) gpu_compute: Option<String>,
    pub(crate) data_path: String,
    /// Why this computer cannot make songs (`plan::plan`), filled in for setup only, so
    /// the interface never keeps its own copy of the hardware rule.
    pub(crate) blocker: Option<&'static str>,
    /// Setup's heading for `blocker`, when it needs its own.
    pub(crate) blocker_title: Option<&'static str>,
}

/// The format of the files Aulo keeps (song records, collections, settings, saved
/// lyrics and styles, the models record). Files from before this field read as 1.
/// Raise it when a format changes in a way that needs converting old files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub(crate) struct FormatVersion(u32);

impl FormatVersion {
    pub(crate) const CURRENT: Self = Self(1);
}

impl Default for FormatVersion {
    fn default() -> Self {
        Self::CURRENT
    }
}

/// A lock that keeps working after a thread panicked while holding it. Aulo's shared
/// state is plain data that is valid after every statement, so it stays usable; without
/// this, one panic would make every later command panic until Aulo is restarted.
pub(crate) trait Held<T> {
    fn held(&self) -> std::sync::MutexGuard<'_, T>;
}

impl<T> Held<T> for std::sync::Mutex<T> {
    fn held(&self) -> std::sync::MutexGuard<'_, T> {
        self.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Aulo's own data folder: songs, models, settings and logs.
///
/// The local (not roaming) folder: on Windows, Roaming is copied between the computers
/// of a domain account, which several gigabytes of models and songs must not be. On
/// macOS and Linux both are the same folder.
pub(crate) fn data_dir(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    app.path().app_local_data_dir().map_err(|e| e.to_string())
}

/// What `nvidia_gpu` found.
#[derive(Default)]
struct Nvidia {
    name: Option<String>,
    memory_gi_b: Option<f64>,
    driver: Option<String>,
    compute: Option<String>,
}

/// The NVIDIA card and its own memory (VRAM, not the computer's memory). `nvidia-smi`
/// is installed with every NVIDIA driver; DXGI, part of Windows itself, answers when it
/// cannot be found or run.
#[cfg(target_os = "windows")]
fn nvidia_gpu() -> Nvidia {
    let smi = [
        std::path::PathBuf::from("nvidia-smi"),
        std::path::PathBuf::from(r"C:\Program Files\NVIDIA Corporation\NVSMI\nvidia-smi.exe"),
    ];
    // compute_cap is a newer query field; a driver too old to know it fails the whole
    // query, so ask again without it to still learn the card and its driver.
    let found = smi.iter().find_map(|program| {
        nvidia_smi(program, true)
            .and_then(|text| parse_nvidia_smi(&text, true))
            .or_else(|| nvidia_smi(program, false).and_then(|text| parse_nvidia_smi(&text, false)))
    });
    if let Some(found) = found {
        return found;
    }
    dxgi_nvidia()
        .map(|(name, memory)| Nvidia {
            name: Some(name),
            memory_gi_b: Some(memory),
            driver: None,
            compute: None,
        })
        .unwrap_or_default()
}

/// The NVIDIA adapter with the most dedicated memory, from DXGI.
#[cfg(target_os = "windows")]
fn dxgi_nvidia() -> Option<(String, f64)> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    const NVIDIA: u32 = 0x10DE;
    // SAFETY: plain COM calls on a factory owned here.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    let mut best: Option<(String, f64)> = None;
    for index in 0.. {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else {
            break;
        };
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        if desc.VendorId != NVIDIA {
            continue;
        }
        let len = desc
            .Description
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(desc.Description.len());
        let name = String::from_utf16_lossy(&desc.Description[..len]);
        let memory = desc.DedicatedVideoMemory as f64 / 1_073_741_824.0;
        if best.as_ref().is_none_or(|(_, m)| memory > *m) {
            best = Some((name, memory));
        }
    }
    best
}

#[cfg(target_os = "windows")]
fn nvidia_smi(program: &std::path::Path, with_compute: bool) -> Option<String> {
    use std::{
        os::windows::process::CommandExt,
        process::Command,
        time::{Duration, Instant},
    };
    let mut child = match Command::new(program)
        .args([
            if with_compute {
                "--query-gpu=name,memory.total,driver_version,compute_cap"
            } else {
                "--query-gpu=name,memory.total,driver_version"
            },
            "--format=csv,noheader,nounits",
        ])
        .creation_flags(0x08000000)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return None,
    };
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < Duration::from_secs(5) => {
                std::thread::sleep(Duration::from_millis(50))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let output = match child.wait_with_output() {
        Ok(output) if output.status.success() => output,
        _ => return None,
    };
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// `name, memory (MiB), driver` lines from nvidia-smi. Reports one actual device, the
/// one with the most memory; memory is never added across GPUs.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn parse_nvidia_smi(text: &str, with_compute: bool) -> Option<Nvidia> {
    text.lines()
        .filter_map(|line| {
            // Read from the right: a card's name may itself contain commas.
            let (line, compute) = if with_compute {
                let (rest, compute) = line.rsplit_once(',')?;
                let compute = compute.trim();
                // "8.6"; anything else ("[N/A]") is left unknown.
                let valid = compute
                    .split_once('.')
                    .is_some_and(|(a, b)| a.parse::<u32>().is_ok() && b.parse::<u32>().is_ok());
                (rest, valid.then(|| compute.to_string()))
            } else {
                (line, None)
            };
            let (rest, driver) = line.rsplit_once(',')?;
            let (name, memory) = rest.rsplit_once(',')?;
            Some(Nvidia {
                name: Some(name.trim().to_string()),
                memory_gi_b: Some(memory.trim().parse::<f64>().ok()? / 1024.0),
                driver: Some(driver.trim().to_string()).filter(|d| !d.is_empty()),
                compute,
            })
        })
        .max_by(|a, b| {
            a.memory_gi_b
                .unwrap_or(0.0)
                .total_cmp(&b.memory_gi_b.unwrap_or(0.0))
        })
}

#[cfg(not(target_os = "windows"))]
fn nvidia_gpu() -> Nvidia {
    Nvidia::default()
}

/// Why this computer cannot make songs, if it cannot (see `plan`).
pub(crate) fn creation_hardware_blocker() -> Option<&'static str> {
    plan::current().err()
}

#[tauri::command]
async fn inspect_hardware(app: tauri::AppHandle) -> Result<Hardware, String> {
    let path = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut hardware = collect_hardware(path);
        // "Check again" after installing a driver must be able to unblock creating.
        plan::recheck(&hardware);
        hardware.blocker = plan::current().err();
        hardware.blocker_title = hardware.blocker.and_then(plan::blocker_title);
        hardware
    })
    .await
    .map_err(|e| e.to_string())
}

pub(crate) fn collect_hardware(path: std::path::PathBuf) -> Hardware {
    // sysinfo answers every question with a Result; an answer it cannot give stays
    // unknown (no memory reads as too little, so the plan never guesses upward).
    let system = System::new().ok().map(|mut system| {
        system.refresh_memory();
        system.refresh_cpu_all();
        system
    });
    let disks = Disks::new_with_refreshed_list().ok();
    let disk = disks
        .iter()
        .flat_map(|disks| disks.iter())
        .filter(|d| path.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len());
    let nvidia = nvidia_gpu();
    Hardware {
        platform: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        chip: system
            .as_ref()
            .and_then(|s| s.cpus().first())
            .map(|c| c.brand().to_string())
            .unwrap_or_else(|| "Unknown processor".into()),
        os_version: System::long_os_version().ok(),
        memory_gi_b: system
            .as_ref()
            .map_or(0.0, |s| s.total_memory() as f64 / 1_073_741_824.0),
        free_disk_gi_b: disk.map(|d| d.available_space() as f64 / 1_073_741_824.0),
        gpu: nvidia.name,
        gpu_memory_gi_b: nvidia.memory_gi_b,
        gpu_driver: nvidia.driver,
        gpu_compute: nvidia.compute,
        data_path: path.to_string_lossy().into_owned(),
        blocker: None,
        blocker_title: None,
    }
}

/// The person agreed to quit although a song was being made.
static QUIT_CONFIRMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The question is on screen; a second close must not ask twice.
static QUIT_ASKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Quitting stops the song being made and loses it, or pauses the models' download,
/// so ask first. True when Aulo asked and the quit must wait for the answer.
fn ask_before_quitting(app: &tauri::AppHandle) -> bool {
    use std::sync::atomic::Ordering;
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    if QUIT_CONFIRMED.load(Ordering::SeqCst) {
        return false;
    }
    let (title, message, stay) = if app.state::<songs::SongService>().generating() {
        (
            "Quit while a song is being made?",
            "If you quit now, the song being made stops and is lost.",
            "Keep making",
        )
    } else if models::downloading(&app.state::<models::ModelManager>()) {
        (
            "Quit while the music models download?",
            "What’s downloaded so far is kept, and the download picks up where it left off the next time you open Aulo.",
            "Keep downloading",
        )
    } else {
        return false;
    };
    if QUIT_ASKED.swap(true, Ordering::SeqCst) {
        return true;
    }
    let handle = app.clone();
    app.dialog()
        .message(message)
        .title(title)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Quit".into(),
            stay.into(),
        ))
        .show(move |quit| {
            QUIT_ASKED.store(false, Ordering::SeqCst);
            if quit {
                QUIT_CONFIRMED.store(true, Ordering::SeqCst);
                handle.exit(0);
            }
        });
    true
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn run() {
    let builder = tauri::Builder::default()
        // First: a second launch brings this window forward instead of loading a second
        // music engine (and a second copy of the model in memory).
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app)
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build());
    // Windows has no app menu; the macOS one names the build in its About panel.
    #[cfg(target_os = "macos")]
    let builder = builder.menu(version::menu);
    builder
        .register_asynchronous_uri_scheme_protocol("song", |context, request, responder| {
            playback::serve(context.app_handle(), request, responder)
        })
        .manage(models::ModelManager::default())
        .manage(engine::EngineCache::default())
        .manage(songs::SongService::default())
        .manage(songs::LastExport::default())
        .manage(video::VideoJobs::default())
        .manage(settings::SettingsStore::default())
        .manage(drafts::SavedStore::default())
        .manage(updates::Updates::default())
        .manage(usage::Usage::default())
        .manage(engine_files::EngineFiles::default())
        .invoke_handler(tauri::generate_handler![
            inspect_hardware,
            engine::engine_status,
            models::model_plan,
            models::model_status,
            models::download_models,
            models::verify_models,
            models::replaced_bytes,
            models::pause_models,
            models::open_model_license,
            support::open_third_party_notices,
            models::remove_models,
            songs::creation_status,
            songs::list_songs,
            songs::create_song,
            songs::cancel_song,
            songs::update_song,
            songs::trash_songs,
            songs::delete_songs,
            songs::delete_workspace,
            songs::list_collections,
            songs::create_workspace,
            songs::rename_workspace,
            songs::archive_workspace,
            songs::move_songs,
            songs::create_playlist,
            songs::rename_playlist,
            songs::delete_playlist,
            songs::add_to_playlist,
            songs::remove_from_playlist,
            songs::song_waveform,
            songs::song_features,
            lyrics::song_lyrics,
            songs::save_cover,
            songs::export_song,
            video::song_motion,
            video::start_video,
            video::video_frames,
            video::finish_video,
            video::cancel_video,
            songs::reveal_song,
            songs::reveal_export,
            share::share_song,
            settings::get_settings,
            storage::take_data_notices,
            drafts::list_saved,
            drafts::save_text,
            drafts::delete_saved,
            settings::update_settings,
            songs::engine_memory,
            songs::release_engine,
            support::storage_usage,
            version::app_version,
            updates::update_status,
            updates::check_for_updates,
            usage::usage_report,
            updates::restart_to_update,
            support::save_report
        ])
        .setup(|app| {
            storage::attach(app.handle());
            #[cfg(target_os = "macos")]
            install_place::check(app.handle());
            // A download the last run did not finish continues by itself. Off the main
            // thread: finding this computer's plan can take a few seconds on Windows.
            let handle = app.handle().clone();
            std::thread::spawn(move || models::resume_unfinished(&handle));
            // After an update, move in the engine files it brought before the engine
            // is first needed (Windows); elsewhere this finds nothing to do.
            let handle = app.handle().clone();
            std::thread::spawn(move || engine_files::prepare(&handle));
            updates::start(app.handle());
            usage::start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                // On a Mac, closing the window leaves Aulo running, like other music apps:
                // the song keeps playing and a song being made keeps going. The Dock icon
                // brings the window back; ⌘Q quits.
                #[cfg(target_os = "macos")]
                {
                    api.prevent_close();
                    let _ = window.hide();
                }
                #[cfg(not(target_os = "macos"))]
                if ask_before_quitting(window.app_handle()) {
                    api.prevent_close();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("Failed to start Aulo")
        .run(|app, event| match event {
            // ⌘Q and the app menu's Quit arrive here without closing the window first.
            tauri::RunEvent::ExitRequested { api, .. } => {
                if ask_before_quitting(app) {
                    api.prevent_exit();
                    // The question is about this window's work; show it if it was closed.
                    show_main_window(app);
                }
            }
            // A click on the Dock icon after the window was closed.
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } => show_main_window(app),
            // Never leave a music engine running after Aulo quits; then install the
            // update that is ready, if there is one.
            tauri::RunEvent::Exit => {
                app.state::<songs::SongService>().shutdown();
                updates::install_on_quit(app);
            }
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_inspection_returns_real_host_observations() {
        let report = collect_hardware(std::env::temp_dir());
        assert_eq!(report.platform, std::env::consts::OS);
        assert_eq!(report.arch, std::env::consts::ARCH);
        assert!(report.memory_gi_b > 0.0);
        assert!(!report.chip.is_empty());
        assert!(report.os_version.is_some());
        if let Some(free) = report.free_disk_gi_b {
            assert!(free >= 0.0);
        }
    }

    #[test]
    fn report_matches_frontend_contract_without_inventing_unknown_values() {
        let report = Hardware {
            platform: "macos".into(),
            arch: "aarch64".into(),
            chip: "Test chip".into(),
            os_version: None,
            memory_gi_b: 32.0,
            free_disk_gi_b: None,
            gpu: None,
            gpu_memory_gi_b: None,
            gpu_driver: None,
            gpu_compute: None,
            data_path: "/test/models".into(),
            blocker: None,
            blocker_title: None,
        };
        let json = serde_json::to_value(report).unwrap();
        assert_eq!(json["memoryGiB"], 32.0);
        assert!(json["freeDiskGiB"].is_null());
        assert!(json["gpuMemoryGiB"].is_null());
        assert_eq!(json["dataPath"], "/test/models");
        assert!(json.get("ready").is_none());
    }

    #[test]
    fn files_record_their_format_and_older_files_read_as_the_first() {
        let saved = serde_json::to_value(crate::settings::Settings::default()).unwrap();
        assert_eq!(saved["format"], 1);
        let old: crate::collections::Collections =
            serde_json::from_str(r#"{"workspaces": [], "playlists": []}"#).unwrap();
        assert_eq!(old.format, FormatVersion::CURRENT);
    }

    #[test]
    fn the_app_has_one_version_everywhere() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let read = |path: &str| -> serde_json::Value {
            serde_json::from_str(&std::fs::read_to_string(root.join(path)).unwrap()).unwrap()
        };
        let version = env!("CARGO_PKG_VERSION");
        assert_eq!(read("tauri.conf.json")["version"], version);
        assert_eq!(read("../package.json")["version"], version);
        let lock = read("../package-lock.json");
        assert_eq!(lock["version"], version);
        assert_eq!(lock["packages"][""]["version"], version);
    }

    #[test]
    fn a_panic_while_holding_a_lock_does_not_break_aulo() {
        let shared = std::sync::Arc::new(std::sync::Mutex::new(1));
        let held = shared.clone();
        let _ = std::thread::spawn(move || {
            let _guard = held.lock().unwrap();
            panic!("a bug in one command");
        })
        .join();
        assert!(shared.is_poisoned());
        *shared.held() += 1;
        assert_eq!(*shared.held(), 2);
    }

    #[test]
    fn nvidia_smi_reports_the_largest_card_with_its_driver() {
        let found = parse_nvidia_smi(
            "NVIDIA GeForce RTX 4060, 8188, 566.36, 8.9\nNVIDIA RTX A4000, 16376, 566.36, 8.6\nnot a card\n",
            true,
        )
        .unwrap();
        assert_eq!(found.name.as_deref(), Some("NVIDIA RTX A4000"));
        assert!((found.memory_gi_b.unwrap() - 15.99).abs() < 0.01);
        assert_eq!(found.driver.as_deref(), Some("566.36"));
        assert_eq!(found.compute.as_deref(), Some("8.6"));
        // A name with a comma in it still reads.
        let odd = parse_nvidia_smi("NVIDIA, Special, 8192, 551.0, 6.1", true).unwrap();
        assert_eq!(odd.name.as_deref(), Some("NVIDIA, Special"));
        assert_eq!(odd.compute.as_deref(), Some("6.1"));
        assert!(parse_nvidia_smi("", true).is_none());
    }

    #[test]
    fn older_drivers_without_compute_capability_still_report_the_card() {
        // Asked without compute_cap: three fields.
        let found = parse_nvidia_smi("NVIDIA GeForce GTX 1080, 8192, 472.12", false).unwrap();
        assert_eq!(found.name.as_deref(), Some("NVIDIA GeForce GTX 1080"));
        assert_eq!(found.driver.as_deref(), Some("472.12"));
        assert!(found.compute.is_none());
        // A capability the driver cannot tell is unknown, not a number.
        let unknown = parse_nvidia_smi("NVIDIA RTX A4000, 16376, 566.36, [N/A]", true).unwrap();
        assert!(unknown.compute.is_none());
        assert_eq!(unknown.driver.as_deref(), Some("566.36"));
    }
}

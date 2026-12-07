//! A Mac app opened straight from its disk image (or from a download Gatekeeper moved
//! to a temporary place) is not installed: it stops working the moment the disk image is
//! ejected. Aulo says so once, at launch, and leaves the choice to the person.

use std::path::Path;

/// Whether an app bundle at `bundle` runs from somewhere it is not installed: a
/// read-only volume (a mounted disk image), or Gatekeeper's App Translocation copy.
pub fn not_installed(bundle: &Path, read_only: bool) -> bool {
    read_only
        || bundle
            .components()
            .any(|c| c.as_os_str() == "AppTranslocation")
}

/// The `.app` folder that holds this executable (`Aulo.app/Contents/MacOS/aulo`).
pub fn bundle_of(executable: &Path) -> Option<&Path> {
    let bundle = executable.parent()?.parent()?.parent()?;
    bundle
        .extension()
        .is_some_and(|e| e == "app")
        .then_some(bundle)
}

/// Whether the volume holding `path` is mounted read-only.
#[cfg(unix)]
pub fn read_only_volume(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c_path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    let mut stats = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `c_path` is a valid NUL-terminated string and `stats` is written by
    // statvfs before it is read, only when the call succeeds.
    unsafe {
        libc::statvfs(c_path.as_ptr(), stats.as_mut_ptr()) == 0
            && stats.assume_init().f_flag & libc::ST_RDONLY != 0
    }
}

/// At launch on a Mac: if Aulo isn't installed, ask the person to move it first.
#[cfg(target_os = "macos")]
pub fn check(app: &tauri::AppHandle) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    let Ok(executable) = std::env::current_exe() else {
        return;
    };
    let Some(bundle) = bundle_of(&executable) else {
        return;
    };
    if !not_installed(bundle, read_only_volume(bundle)) {
        return;
    }
    let handle = app.clone();
    app.dialog()
        .message(
            "Drag Aulo into the Applications folder, then open it from there. \
             Opened from the disk image, Aulo stops working once the disk image is ejected.",
        )
        .title("Move Aulo to Applications first")
        .kind(MessageDialogKind::Info)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Quit".into(),
            "Keep using it".into(),
        ))
        .show(move |quit| {
            if quit {
                handle.exit(0);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_app_bundle_of_its_executable() {
        let exe = Path::new("/Volumes/Aulo/Aulo.app/Contents/MacOS/aulo");
        assert_eq!(bundle_of(exe), Some(Path::new("/Volumes/Aulo/Aulo.app")));
        // A development build is not in a bundle.
        assert_eq!(bundle_of(Path::new("/repo/target/debug/aulo")), None);
    }

    #[test]
    fn only_a_read_only_volume_or_a_translocated_copy_is_not_installed() {
        let applications = Path::new("/Applications/Aulo.app");
        assert!(!not_installed(applications, false));
        // A disk image is mounted read-only; an external drive with Aulo on it is not.
        assert!(not_installed(Path::new("/Volumes/Aulo/Aulo.app"), true));
        assert!(!not_installed(
            Path::new("/Volumes/Work/Applications/Aulo.app"),
            false
        ));
        let translocated = Path::new("/private/var/folders/xy/T/AppTranslocation/0A1B/d/Aulo.app");
        assert!(not_installed(translocated, false));
    }

    #[cfg(unix)]
    #[test]
    fn a_writable_folder_is_not_a_read_only_volume() {
        let temp = tempfile::tempdir().unwrap();
        assert!(!read_only_volume(temp.path()));
        assert!(!read_only_volume(Path::new("/no/such/folder")));
    }
}

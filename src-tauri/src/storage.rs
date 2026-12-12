//! Aulo's own small JSON files (settings, saved lyrics and styles, workspaces and
//! playlists).
//!
//! A file Aulo cannot use is never overwritten and never a dead end: it is renamed
//! next to the original (`settings.damaged-<time>.json`, or `.newer-<time>` for a
//! file written by a newer Aulo), Aulo continues with a fresh file, and the person
//! is told once. Only a file that cannot be read at all (no access) stays an error,
//! because then it cannot be set aside either.
use serde::{de::DeserializeOwned, Serialize};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};
use tauri::Emitter;

/// What a file holds, as the person knows it ("Your settings").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Settings,
    Saved,
    Collections,
}

impl Kind {
    fn what(self) -> &'static str {
        match self {
            Kind::Settings => "your settings",
            Kind::Saved => "your saved lyrics and styles",
            Kind::Collections => "your workspaces and playlists",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Problem {
    Damaged,
    Newer,
}

fn notice(kind: Kind, problem: Problem) -> String {
    let what = kind.what();
    let mut text = match problem {
        Problem::Damaged => format!("Aulo couldn’t read {what}, so it started them fresh."),
        Problem::Newer => {
            format!("A newer version of Aulo saved {what}, so this version started them fresh.")
        }
    };
    if kind == Kind::Collections {
        text.push_str(" Your songs are safe in My Workspace.");
    }
    text.push_str(" The old file was kept in Aulo’s data folder.");
    text
}

static NOTICES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

/// Lets a set-aside file tell the interface at once (setup calls this).
pub fn attach(app: &tauri::AppHandle) {
    let _ = APP.set(app.clone());
}

fn tell(text: String) {
    NOTICES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(text);
    if let Some(app) = APP.get() {
        let _ = app.emit("data-notices", ());
    }
}

/// Notices not shown yet; each is shown once.
#[tauri::command]
pub fn take_data_notices() -> Vec<String> {
    std::mem::take(
        &mut *NOTICES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

fn aside_path(path: &Path, problem: Problem) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "data".into());
    let label = match problem {
        Problem::Damaged => "damaged",
        Problem::Newer => "newer",
    };
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let mut n = 0;
    loop {
        let suffix = if n == 0 {
            String::new()
        } else {
            format!("-{n}")
        };
        let candidate = path.with_file_name(format!("{stem}.{label}-{ms}{suffix}.json"));
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}

const UNREADABLE: &str =
    "Aulo couldn’t read your saved data. Check that Aulo can access its folder, then reopen Aulo.";

/// Why these bytes can't be used, or None when they can.
fn problem_with<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Problem> {
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| Problem::Damaged)?;
    if !value.is_object() {
        return Err(Problem::Damaged);
    }
    if let Some(format) = value.get("format") {
        match format.as_u64() {
            Some(n) if n == u64::from(crate::FormatVersion::CURRENT.0) => {}
            Some(n) if n > u64::from(crate::FormatVersion::CURRENT.0) => {
                return Err(Problem::Newer)
            }
            _ => return Err(Problem::Damaged),
        }
    }
    serde_json::from_value(value).map_err(|_| Problem::Damaged)
}

/// The file's contents, its defaults when it doesn't exist, or its defaults after a
/// file Aulo can't use has been set aside (with the notice that says so).
fn recover<T: DeserializeOwned + Default>(
    path: &Path,
    kind: Kind,
) -> Result<(T, Option<String>), String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound && !path.is_symlink() => {
            return Ok((T::default(), None))
        }
        Err(_) => return Err(UNREADABLE.into()),
    };
    match problem_with::<T>(&bytes) {
        Ok(value) => Ok((value, None)),
        Err(problem) => {
            // Never lose the original: only a rename, and only to a free name.
            fs::rename(path, aside_path(path, problem)).map_err(|_| UNREADABLE.to_string())?;
            Ok((T::default(), Some(notice(kind, problem))))
        }
    }
}

pub fn read<T: DeserializeOwned + Default>(path: &Path, kind: Kind) -> Result<T, String> {
    let (value, told) = recover(path, kind)?;
    if let Some(text) = told {
        tell(text);
    }
    Ok(value)
}

pub fn save<T: Serialize + DeserializeOwned + Default>(
    path: &Path,
    data: &T,
    kind: Kind,
) -> Result<(), String> {
    save_checked::<T, T>(path, data, kind)
}

/// Save `data`, first checking the file as `R` reads it (settings read each choice
/// on its own, so a choice from another version doesn't count as damage).
pub fn save_checked<R: DeserializeOwned + Default, T: Serialize>(
    path: &Path,
    data: &T,
    kind: Kind,
) -> Result<(), String> {
    // A file that went bad since Aulo read it is set aside, never overwritten; one
    // that can't be read at all is left alone and nothing is written.
    read::<R>(path, kind)?;
    let write = || -> std::io::Result<()> {
        let dir = path.parent().expect("app data file has a parent");
        fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut tmp, data)?;
        tmp.as_file().sync_all()?;
        tmp.persist(path)?;
        Ok(())
    };
    write().map_err(|_| {
        "Aulo couldn’t save that change. Check free space and folder access, then try again.".into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, Default, Deserialize, Serialize, PartialEq)]
    #[serde(default)]
    struct Data {
        format: crate::FormatVersion,
        names: Vec<String>,
    }

    fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let mut all: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                (
                    e.file_name().to_string_lossy().into_owned(),
                    fs::read(e.path()).unwrap(),
                )
            })
            .collect();
        all.sort();
        all
    }

    #[test]
    fn a_missing_file_means_the_defaults_and_no_notice() {
        let dir = tempfile::tempdir().unwrap();
        let (read, told): (Data, _) = recover(&dir.path().join("data.json"), Kind::Saved).unwrap();
        assert_eq!(read, Data::default());
        assert!(told.is_none());
        assert!(files(dir.path()).is_empty());
    }

    #[test]
    fn an_unusable_file_is_kept_aside_and_aulo_carries_on() {
        for (bytes, label, words) in [
            (&b"{broken"[..], "damaged", "couldn’t read"),
            (b"[1, 2]", "damaged", "couldn’t read"),
            (br#"{"names": 3}"#, "damaged", "couldn’t read"),
            (br#"{"format": "x"}"#, "damaged", "couldn’t read"),
            (
                br#"{"format": 2, "future": true}"#,
                "newer",
                "newer version",
            ),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("data.json");
            fs::write(&path, bytes).unwrap();
            let (read, told): (Data, _) = recover(&path, Kind::Collections).unwrap();
            assert_eq!(read, Data::default());
            let told = told.expect("the person is told");
            assert!(told.contains(words), "{told}");
            assert!(told.contains("My Workspace"), "{told}");
            // The original is kept, byte for byte, under a new name.
            let kept = files(dir.path());
            assert_eq!(kept.len(), 1, "{kept:?}");
            assert!(
                kept[0].0.starts_with(&format!("data.{label}-")),
                "{}",
                kept[0].0
            );
            assert!(kept[0].0.ends_with(".json"));
            assert_eq!(kept[0].1, bytes);
            // Saving works again, and the kept copy stays.
            let fresh = Data {
                names: vec!["new".into()],
                ..Data::default()
            };
            save(&path, &fresh, Kind::Collections).unwrap();
            assert_eq!(read_back(&path), fresh);
            assert_eq!(files(dir.path()).len(), 2);
        }
    }

    fn read_back(path: &Path) -> Data {
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    }

    #[test]
    fn a_file_that_goes_bad_after_loading_is_set_aside_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.json");
        save(&path, &Data::default(), Kind::Saved).unwrap();
        fs::write(&path, b"{half").unwrap();
        save(&path, &Data::default(), Kind::Saved).unwrap();
        let kept = files(dir.path());
        assert_eq!(kept.len(), 2);
        assert!(kept.iter().any(|(_, bytes)| bytes == b"{half"));
    }

    #[test]
    fn two_set_asides_in_the_same_moment_keep_both_originals() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.json");
        let first = aside_path(&path, Problem::Damaged);
        fs::write(&first, b"one").unwrap();
        let second = aside_path(&path, Problem::Damaged);
        assert_ne!(first, second);
    }
}

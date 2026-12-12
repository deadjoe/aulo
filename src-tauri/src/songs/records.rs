//! Persist and recover work records independently of engine scheduling.
use super::*;

/// Change a work and save it, or leave it exactly as it was.
pub(super) fn save_change(
    root: &Path,
    work: &mut Work,
    f: impl FnOnce(&mut Work),
) -> Result<(), String> {
    let before = work.clone();
    f(work);
    work.revision = work.revision.saturating_add(1);
    write_record(root, work).map_err(|_| {
        *work = before;
        NOT_SAVED.to_string()
    })
}

pub(super) fn write_record(root: &Path, work: &Work) -> Result<(), String> {
    let folder = root.join(&work.id);
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let mut tmp = tempfile::NamedTempFile::new_in(&folder).map_err(|e| e.to_string())?;
    serde_json::to_writer_pretty(&mut tmp, work).map_err(|e| e.to_string())?;
    tmp.as_file().sync_all().map_err(|e| e.to_string())?;
    tmp.persist(folder.join(RECORD))
        .map_err(|e| e.error.to_string())?;
    Ok(())
}

/// Read every work, reconciling anything a previous session left unfinished.
pub fn load_library(root: &Path) -> Vec<Work> {
    let mut works = Vec::new();
    let Ok(entries) = fs::read_dir(root) else {
        return works;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !valid_id(&name) {
            continue;
        }
        let Ok(bytes) = fs::read(entry.path().join(RECORD)) else {
            continue;
        };
        let Ok(mut work) = serde_json::from_slice::<Work>(&bytes) else {
            continue;
        };
        if work.id != name || work.format != crate::FormatVersion::CURRENT {
            continue;
        }
        if work.active() {
            let audio = entry.path().join("audio.flac");
            // The engine removes pending.json only after the audio is complete and flushed,
            // so a finished song whose record could not be saved is still recognised.
            let finished = (!entry.path().join("pending.json").exists())
                .then(|| crate::audio::flac_duration(&audio))
                .flatten();
            if let Some(duration) = finished {
                work.state = SongState::Completed;
                work.duration = Some(duration);
                work.message = None;
            } else {
                work.state = SongState::Interrupted;
                work.message = Some("Aulo closed before this song was finished.".into());
            }
            work.stage = None;
            work.progress = None;
            let _ = write_record(root, &work);
        }
        if work.state == SongState::Completed {
            let audio = entry.path().join("audio.flac");
            if !entry.path().join("pending.json").exists()
                && crate::audio::flac_duration(&audio).is_some()
            {
                work.audio_path = Some(audio.to_string_lossy().into_owned());
            } else {
                work.state = SongState::Failed;
                work.audio_path = None;
                work.message = Some("This song’s audio is missing or damaged. Restore it from a backup or try making it again.".into());
            }
        }
        works.push(work);
    }
    works.sort_by_key(|w| std::cmp::Reverse(w.created_ms));
    works
}

impl State {
    /// The system trash has already accepted these files; only the index can fail.
    pub(super) fn forget_deleted(&mut self, root: &Path, deleted: &[String]) -> Result<(), String> {
        self.works.retain(|w| !deleted.contains(&w.id));
        self.collections.forget_songs(deleted);
        if let Some(error) = &self.collection_error {
            return Err(error.clone());
        }
        self.collections.save(root)
    }
}

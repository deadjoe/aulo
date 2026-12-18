//! Lyrics in song videos: when each line is sung.
//!
//! GROOVE times a finished song's lyric lines from YuE2's own attention while it sang
//! (`yue2_groove.lyric_timing`, run by the engine's `lyrics` command). The answer is
//! saved beside the song as `lyrics-timing.json` and reused for every later video.
//! The pass runs in PyTorch on the GGUF file's own layers (GROOVE's `gguf_lyric_model`),
//! so Windows, whose PyTorch has no GPU, cannot time lyrics yet.
use crate::songs::{SongRequest, SongService, SongState};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path, time::Duration};

pub const FILE: &str = "lyrics-timing.json";
const FORMAT: u32 = 1;
/// Starting the engine and loading the model, then the timing itself (about half a
/// minute for a long song), with room to wait for a song being made.
const ANSWER_WITHIN: Duration = Duration::from_secs(60 * 60);

/// One line as a video shows it, in seconds from the start of the song.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct LyricLine {
    pub text: String,
    pub start: f64,
    pub end: f64,
}

#[derive(Deserialize)]
struct SavedLine {
    text: String,
    start: Option<f64>,
    end: Option<f64>,
    show: bool,
}

#[derive(Deserialize)]
struct Saved {
    format: u32,
    lines: Vec<SavedLine>,
}

/// The lines a video shows, in order, from a saved `lyrics-timing.json`; None when it
/// is missing, damaged or from another format (it is then timed again).
pub fn shown_lines(bytes: &[u8]) -> Option<Vec<LyricLine>> {
    let saved: Saved = serde_json::from_slice(bytes).ok()?;
    if saved.format != FORMAT {
        return None;
    }
    let mut lines: Vec<LyricLine> = saved
        .lines
        .into_iter()
        .filter(|line| line.show && !line.text.trim().is_empty())
        .filter_map(|line| match (line.start, line.end) {
            (Some(start), Some(end)) if start.is_finite() && end.is_finite() && end > start => {
                Some(LyricLine {
                    text: line.text.trim().to_string(),
                    start: start.max(0.0),
                    end,
                })
            }
            _ => None,
        })
        .collect();
    lines.sort_by(|a, b| a.start.total_cmp(&b.start));
    // Neighbouring lines can overlap by a frame; a line ends when the next one starts.
    for i in 1..lines.len() {
        let next = lines[i].start;
        if lines[i - 1].end > next {
            lines[i - 1].end = next.max(lines[i - 1].start);
        }
    }
    Some(lines)
}

/// Whether a song has words to show: not an instrumental, and at least one line that
/// is not a section label such as `[Chorus]`.
pub fn has_words(request: &SongRequest) -> bool {
    !request.instrumental
        && request.lyrics.lines().any(|line| {
            let line = line.trim();
            !line.is_empty() && !(line.starts_with('[') && line.ends_with(']'))
        })
}

/// Whether this computer's engine can time lyrics.
pub fn available() -> bool {
    crate::plan::current().is_ok_and(|plan| plan.lyric_timing)
}

pub(crate) fn saved(folder: &Path) -> Option<Vec<LyricLine>> {
    shown_lines(&fs::read(folder.join(FILE)).ok()?)
}

/// Settings › Lyrics in videos is offered only where the engine can time them.
#[tauri::command]
pub async fn video_lyrics_available() -> bool {
    tauri::async_runtime::spawn_blocking(available)
        .await
        .unwrap_or(false)
}

/// The timed lines of a finished song, timing them first when they never were. An
/// instrumental, or lyrics made only of section labels, answer no lines.
#[tauri::command]
pub async fn song_lyrics(
    app: tauri::AppHandle,
    service: tauri::State<'_, SongService>,
    id: String,
    job: String,
    wait: bool,
    started: tauri::ipc::Channel<bool>,
) -> Result<Option<Vec<LyricLine>>, String> {
    let audio = crate::songs::finished_audio(&app, &service, &id)?;
    let folder = audio
        .parent()
        .ok_or("This song has no audio yet.")?
        .to_path_buf();
    let request = service
        .works(&app)?
        .into_iter()
        .find(|w| w.id == id && w.state == SongState::Completed)
        .map(|w| w.request)
        .ok_or("This song has no audio yet.")?;
    if !has_words(&request) {
        return Ok(Some(Vec::new()));
    }
    let service = service.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(lines) = saved(&folder) {
            return Ok(Some(lines));
        }
        if !available() {
            return Err("Lyrics in videos aren’t available on this computer yet.".to_string());
        }
        use tauri::Manager;
        let jobs = app.state::<crate::video::VideoJobs>();
        let answer = jobs.while_active(&job, &id, || {
            service.time_lyrics(&app, &id, &job, wait, started)
        })?;
        let Some(answer) = answer else {
            // Nothing was queued. Let the person choose whether to wait.
            return Ok(None);
        };
        let failed = || {
            "Aulo couldn’t line up this song’s lyrics. Try again, or turn off lyrics in videos in Settings."
                .to_string()
        };
        match answer.recv_timeout(ANSWER_WITHIN) {
            Ok(Ok(())) => saved(&folder).map(Some).ok_or_else(failed),
            Ok(Err("models_unverified")) => {
                Err("Aulo needs to check its music model first. Open Create to see why.".into())
            }
            _ => {
                service.stop_waiting(&job);
                Err(failed())
            }
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(lyrics: &str, instrumental: bool) -> SongRequest {
        SongRequest {
            title: String::new(),
            style: "pop".into(),
            lyrics: lyrics.into(),
            instrumental,
            vocal: "auto".into(),
            weirdness: 50,
            style_influence: 50,
        }
    }

    #[test]
    fn only_songs_with_sung_words_have_lyrics_to_show() {
        assert!(has_words(&request("[Verse]\nhello there", false)));
        assert!(has_words(&request("just words", false)));
        assert!(!has_words(&request("[Intro]\n\n[Outro]", false)));
        assert!(!has_words(&request("hello there", true)));
        assert!(!has_words(&request("  \n ", false)));
    }

    #[test]
    fn saved_timing_keeps_shown_lines_in_order() {
        let bytes = br#"{"format":1,"engine":"torch","lines":[
            {"text":"second","start":4.0,"end":7.5,"show":true},
            {"text":"(Guitar solo)","start":null,"end":null,"show":false},
            {"text":"first ","start":1.2,"end":4.04,"show":true},
            {"text":"never sung","start":8.0,"end":8.1,"show":false},
            {"text":"  ","start":9.0,"end":10.0,"show":true},
            {"text":"backwards","start":12.0,"end":11.0,"show":true}]}"#;
        let lines = shown_lines(bytes).unwrap();
        assert_eq!(
            lines,
            vec![
                LyricLine {
                    text: "first".into(),
                    start: 1.2,
                    end: 4.0
                },
                LyricLine {
                    text: "second".into(),
                    start: 4.0,
                    end: 7.5
                },
            ]
        );
    }

    #[test]
    fn damaged_or_other_formats_are_timed_again() {
        assert!(shown_lines(b"{not json").is_none());
        assert!(shown_lines(br#"{"format":2,"lines":[]}"#).is_none());
        assert!(shown_lines(br#"{"format":1}"#).is_none());
        assert_eq!(shown_lines(br#"{"format":1,"lines":[]}"#), Some(vec![]));
    }

    #[test]
    fn groove_and_aulo_name_the_same_file() {
        let bridge = include_str!("../../runtime/bridge.py");
        assert!(bridge.contains("lyric_timing.FILE"));
        assert_eq!(FILE, "lyrics-timing.json");
    }
}

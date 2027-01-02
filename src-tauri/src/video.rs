//! Song videos: Aulo's moving cover over the song, saved as an MP4 to share.
//!
//! The picture is drawn and compressed (H.264) by the interface with the computer's
//! own video encoder; it sends the frames here as they come. The song's sound is
//! compressed (AAC) here with the system's encoder, and the two are put together
//! in one MP4 file.
pub mod aac;
pub mod mp4;

use crate::songs::{finished_audio, saved_cover, saved_folder_name, LastExport, SongService};
use crate::Held;
use mp4::{AudioTrack, VideoSample, VideoTrack};
use serde::Serialize;
use std::{
    collections::HashMap,
    fs::File,
    io::{BufWriter, Write},
    path::PathBuf,
    sync::{Arc, Mutex},
    thread::JoinHandle,
};
use tauri::Manager;

pub const FPS: u32 = 30;
/// A job id is a UUID in its usual 36-character form.
const JOB_ID_LENGTH: usize = 36;
/// The sizes on offer: square, vertical (phones) and wide.
const SIZES: [(u16, u16); 3] = [(1080, 1080), (1080, 1920), (1920, 1080)];
/// Longer than any song Aulo makes, with room to spare.
const MAX_FRAMES: usize = (FPS as usize) * 60 * 15;

struct Job {
    song: String,
    destination: PathBuf,
    title: String,
    cover: Option<Vec<u8>>,
    width: u16,
    height: u16,
    frames: usize,
    media: BufWriter<File>,
    media_path: PathBuf,
    written: u64,
    samples: Vec<VideoSample>,
    audio: Option<JoinHandle<Result<AudioTrack, String>>>,
    // Close media before removing its directory. AAC may outlive cancellation.
    _scratch: Arc<tempfile::TempDir>,
}

#[derive(Default)]
pub struct VideoJobs(Mutex<HashMap<String, Job>>);

/// How loud the song is, and how strongly a beat lands, frame by frame (0..1 each),
/// interleaved: [energy, pulse, energy, pulse, ...].
pub fn motion(pcm: &crate::audio::Pcm, fps: u32) -> Vec<f32> {
    let channels = pcm.channels.max(1) as usize;
    let frames = pcm.samples.len() / channels;
    let count = (frames as u64 * fps as u64).div_ceil(pcm.sample_rate.max(1) as u64) as usize;
    // Four looks per video frame, so short drum hits are caught.
    const STEPS: usize = 4;
    let hop = (pcm.sample_rate as usize / (fps as usize * STEPS)).max(1);
    let level: Vec<f32> = pcm
        .samples
        .chunks(hop * channels)
        .map(|block| {
            let power = block.iter().map(|s| s * s).sum::<f32>() / block.len().max(1) as f32;
            10.0 * (power + 1e-10).log10()
        })
        .collect();
    let percentile = |values: &mut Vec<f32>, p: f32| -> f32 {
        if values.is_empty() {
            return 0.0;
        }
        values.sort_by(f32::total_cmp);
        values[((values.len() - 1) as f32 * p) as usize]
    };
    let loud = percentile(&mut level.clone(), 0.95);
    // Energy: the level against the song's own loud parts, over a 24 dB range.
    let mut energy = Vec::with_capacity(count);
    let mut onsets = Vec::with_capacity(count);
    for f in 0..count {
        let steps = &level[(f * STEPS).min(level.len())..((f + 1) * STEPS).min(level.len())];
        let mean = if steps.is_empty() {
            -100.0
        } else {
            steps.iter().sum::<f32>() / steps.len() as f32
        };
        energy.push(((mean - (loud - 24.0)) / 24.0).clamp(0.0, 1.0));
        let rise = steps
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let before = if f * STEPS + i == 0 {
                    *v
                } else {
                    level[f * STEPS + i - 1]
                };
                // Only rises in the loud part of the song count as beats.
                if *v > loud - 30.0 {
                    (v - before).max(0.0)
                } else {
                    0.0
                }
            })
            .fold(0.0f32, f32::max);
        onsets.push(rise);
    }
    let strong = percentile(
        &mut onsets.iter().copied().filter(|v| *v > 0.0).collect(),
        0.9,
    )
    .max(1.0);
    let decay = (-6.0 / fps as f32).exp();
    let (mut smooth, mut pulse) = (0.0f32, 0.0f32);
    let mut out = Vec::with_capacity(count * 2);
    for (e, o) in energy.into_iter().zip(onsets) {
        // Quick to rise, slow to fall, so the picture breathes instead of flickering.
        smooth += (e - smooth) * if e > smooth { 0.5 } else { 0.08 };
        let hit = (o / strong).clamp(0.0, 1.0);
        pulse = (pulse * decay).max(if hit > 0.3 { hit } else { 0.0 });
        out.push(smooth);
        out.push(pulse);
    }
    out
}

/// A finished song's motion (see `motion`), so the cover on the song page moves with
/// the music while it plays. Little-endian f32 pairs; cached beside the audio.
#[tauri::command]
pub async fn song_motion(
    app: tauri::AppHandle,
    service: tauri::State<'_, SongService>,
    id: String,
) -> Result<tauri::ipc::Response, String> {
    let audio = finished_audio(&app, &service, &id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _turn = crate::songs::WAVEFORM_TURNS.take();
        let cache = audio.with_file_name(format!("motion-{FPS}.bin"));
        if let Ok(bytes) = std::fs::read(&cache) {
            if !bytes.is_empty() && bytes.len() % 8 == 0 {
                return Ok(tauri::ipc::Response::new(bytes));
            }
        }
        let pcm = crate::audio::decode_flac(&audio)
            .map_err(|_| "This song's audio couldn't be read.".to_string())?;
        let bytes = motion_bytes(&motion(&pcm, FPS));
        let _ = std::fs::write(&cache, &bytes);
        Ok(tauri::ipc::Response::new(bytes))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn motion_bytes(motion: &[f32]) -> Vec<u8> {
    motion.iter().flat_map(|v| v.to_le_bytes()).collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoStart {
    job: String,
    fps: u32,
    frames: usize,
    motion: Vec<f32>,
}

/// Ask where to save the video, then get the song's sound ready while the interface
/// draws the picture. Ok(None) when the person cancels the save window.
#[tauri::command]
pub async fn start_video(
    app: tauri::AppHandle,
    service: tauri::State<'_, SongService>,
    jobs: tauri::State<'_, VideoJobs>,
    id: String,
    name: String,
    width: u16,
    height: u16,
) -> Result<Option<VideoStart>, String> {
    if !SIZES.contains(&(width, height)) {
        return Err("That video size isn't available.".into());
    }
    let source = finished_audio(&app, &service, &id)?;
    let Some(destination) =
        crate::songs::choose_save_path(&app, &crate::share::file_name(&name, "mp4"), "mp4")?
    else {
        return Ok(None);
    };
    let cover = saved_cover(&app, &service, &id);
    let scratch = Arc::new(tempfile::tempdir().map_err(|e| e.to_string())?);
    let media_path = scratch.path().join("video.h264");
    let media = BufWriter::new(File::create(&media_path).map_err(|e| e.to_string())?);
    let place = scratch.clone();
    let flac = source.clone();
    let (motion, audio) = tauri::async_runtime::spawn_blocking(move || {
        let pcm = crate::audio::decode_flac(&flac)?;
        let motion = motion(&pcm, FPS);
        // The sound is compressed in the background while the picture is drawn.
        let audio = std::thread::spawn(move || aac::encode(&pcm, &flac, place.path()));
        Ok::<_, String>((motion, audio))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|_| "This song's audio couldn't be read.".to_string())?;
    let frames = motion.len() / 2;
    if frames == 0 || frames > MAX_FRAMES {
        return Err("This song is too long for a video.".into());
    }
    let job = uuid::Uuid::new_v4().to_string();
    jobs.0.held().insert(
        job.clone(),
        Job {
            song: id,
            destination,
            title: name,
            cover,
            width,
            height,
            frames,
            _scratch: scratch,
            media,
            media_path,
            written: 0,
            samples: Vec::new(),
            audio: Some(audio),
        },
    );
    Ok(Some(VideoStart {
        job,
        fps: FPS,
        frames,
        motion,
    }))
}

/// Read a batch of compressed frames: each is its size (u32), its frame number (u32),
/// whether it is a key frame (u8), then its bytes, little-endian.
/// A compressed frame: its number, whether it is a key frame, and its bytes.
type Frame<'a> = (u32, bool, &'a [u8]);

fn read_batch(body: &[u8]) -> Result<Vec<Frame<'_>>, String> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at < body.len() {
        let head = body.get(at..at + 9).ok_or("cut-off video data")?;
        let size = u32::from_le_bytes(head[0..4].try_into().unwrap()) as usize;
        let frame = u32::from_le_bytes(head[4..8].try_into().unwrap());
        let key = head[8] == 1;
        let data = body
            .get(at + 9..at + 9 + size)
            .ok_or("cut-off video data")?;
        out.push((frame, key, data));
        at += 9 + size;
    }
    Ok(out)
}

/// Take the next frames the interface has compressed. The body starts with the
/// video's job id (36 characters), then the frames as `read_batch` reads them.
#[tauri::command]
pub fn video_frames(
    request: tauri::ipc::Request<'_>,
    jobs: tauri::State<'_, VideoJobs>,
) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else {
        return Err("Video frames must be sent as bytes.".into());
    };
    let (id, frames) = body
        .split_at_checked(JOB_ID_LENGTH)
        .ok_or("Unknown video.")?;
    let id = std::str::from_utf8(id).map_err(|_| "Unknown video.")?;
    let mut all = jobs.0.held();
    let job = all.get_mut(id).ok_or("Unknown video.")?;
    for (frame, key, data) in read_batch(frames)? {
        if frame as usize >= job.frames || job.samples.len() >= job.frames {
            return Err("Too many video frames.".into());
        }
        job.media
            .write_all(data)
            .map_err(|_| "The video couldn't be saved. Make sure your disk has free space.")?;
        job.samples.push(VideoSample {
            offset: job.written,
            size: data.len() as u32,
            frame: frame as i64,
            key,
        });
        job.written += data.len() as u64;
    }
    Ok(())
}

/// Put the picture and the sound together into the file the person chose.
#[tauri::command]
pub async fn finish_video(
    app: tauri::AppHandle,
    jobs: tauri::State<'_, VideoJobs>,
    job: String,
    avcc: Vec<u8>,
) -> Result<String, String> {
    let mut taken = jobs.0.held().remove(&job).ok_or("Unknown video.")?;
    let saved = taken.destination.clone();
    tauri::async_runtime::spawn_blocking(move || {
        taken.media.flush().map_err(|e| e.to_string())?;
        if taken.samples.len() != taken.frames {
            return Err("the video is missing frames".to_string());
        }
        let audio = taken
            .audio
            .take()
            .ok_or("no audio")?
            .join()
            .map_err(|_| "the audio could not be encoded".to_string())??;
        let video = VideoTrack {
            width: taken.width,
            height: taken.height,
            fps: FPS,
            avcc,
            samples: std::mem::take(&mut taken.samples),
        };
        let folder = taken.destination.parent().ok_or("no folder")?.to_path_buf();
        let staged = tempfile::Builder::new()
            .prefix(".aulo-video-")
            .suffix(".mp4")
            .tempfile_in(&folder)
            .map_err(|e| e.to_string())?;
        let mut media = File::open(&taken.media_path).map_err(|e| e.to_string())?;
        let mut out = BufWriter::new(staged.as_file());
        mp4::write(
            &mut out,
            &video,
            &mut media,
            &audio,
            &mp4::Tags {
                title: &taken.title,
                tool: "Made with Aulo",
                comment: crate::audio::DISCLOSURE,
                cover: taken.cover.as_deref(),
            },
        )
        .map_err(|e| e.to_string())?;
        drop(out);
        staged
            .persist(&taken.destination)
            .map_err(|e| e.error.to_string())?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|_| {
        "The video couldn't be saved. Make sure your disk has free space, then try again."
            .to_string()
    })?;
    let folder = saved_folder_name(&saved).unwrap_or_default();
    app.state::<LastExport>().remember(saved);
    crate::usage::count(&app, "video");
    if crate::settings::current(&app).video_lyrics {
        // Lyrics were asked for; a song without lyrics still makes a video without them.
        crate::usage::count(&app, "video.lyrics");
    }
    Ok(folder)
}

impl VideoJobs {
    /// A video is being made.
    pub fn active(&self) -> bool {
        !self.0.held().is_empty()
    }

    // Hold the job lock until the waiter is registered so cancellation cannot
    // race a late IPC request into leaving work behind.
    pub(crate) fn while_active<T>(
        &self,
        job: &str,
        song: &str,
        register: impl FnOnce() -> T,
    ) -> Result<T, String> {
        let jobs = self.0.held();
        if jobs.get(job).is_none_or(|v| v.song != song) {
            return Err("This video was cancelled.".into());
        }
        Ok(register())
    }
}

/// Stop making a video and throw away what was made.
#[tauri::command]
pub fn cancel_video(
    service: tauri::State<'_, SongService>,
    jobs: tauri::State<'_, VideoJobs>,
    job: String,
) {
    jobs.0.held().remove(&job);
    service.stop_waiting(&job);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::Pcm;

    fn clicks(rate: u32, seconds: f32, every: f32) -> Pcm {
        let n = (rate as f32 * seconds) as usize;
        let gap = (rate as f32 * every) as usize;
        let samples = (0..n)
            .flat_map(|i| {
                let near = i % gap < rate as usize / 100;
                let v = if near {
                    (i as f32 * 0.3).sin() * 0.8
                } else {
                    (i as f32 * 0.05).sin() * 0.02
                };
                [v, v]
            })
            .collect();
        Pcm {
            sample_rate: rate,
            channels: 2,
            samples,
        }
    }

    #[test]
    fn motion_is_sent_as_little_endian_pairs() {
        let bytes = motion_bytes(&[0.5, 1.0]);
        assert_eq!(bytes.len(), 8);
        assert_eq!(f32::from_le_bytes(bytes[4..8].try_into().unwrap()), 1.0);
    }

    #[test]
    fn has_one_moment_per_video_frame() {
        let pcm = clicks(44100, 3.0, 0.5);
        let m = motion(&pcm, 30);
        assert_eq!(m.len(), 90 * 2);
        assert!(m.iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn pulses_on_the_beat_and_fades_between() {
        let pcm = clicks(44100, 4.0, 0.5);
        let m = motion(&pcm, 30);
        let pulse: Vec<f32> = m.chunks(2).map(|p| p[1]).collect();
        // Each click (every 15 frames) lands as a strong pulse...
        for beat in (15..105).step_by(15) {
            let peak = pulse[beat..beat + 2].iter().copied().fold(0.0, f32::max);
            assert!(peak > 0.8, "beat at {beat}: {peak}");
            // ...that has faded well before the next one.
            assert!(pulse[beat + 12] < 0.35, "{}", pulse[beat + 12]);
        }
    }

    #[test]
    fn silence_stays_still() {
        let pcm = Pcm {
            sample_rate: 44100,
            channels: 2,
            samples: vec![0.0; 44100 * 2],
        };
        let m = motion(&pcm, 30);
        assert!(m.chunks(2).all(|p| p[1] == 0.0));
    }

    #[test]
    fn reads_batches_of_frames() {
        let mut body = Vec::new();
        for (frame, key, data) in [(0u32, true, &b"abc"[..]), (1, false, &b"de"[..])] {
            body.extend_from_slice(&(data.len() as u32).to_le_bytes());
            body.extend_from_slice(&frame.to_le_bytes());
            body.push(key as u8);
            body.extend_from_slice(data);
        }
        assert_eq!(
            read_batch(&body).unwrap(),
            vec![(0, true, &b"abc"[..]), (1, false, &b"de"[..])]
        );
        body.pop();
        assert!(read_batch(&body).is_err());
    }

    /// Muxes frames the interface made in a real browser (saved by a test page into
    /// $AULO_VIDEO_DIR as frames-<shape>.bin and avcc-<shape>.bin) with ffmpeg's AAC,
    /// then checks the movie with ffmpeg. Run by hand: `cargo test --lib browser_frames
    /// -- --ignored`.
    #[test]
    #[ignore]
    fn browser_frames_make_a_playable_movie() {
        use std::process::Command;
        let dir = PathBuf::from(std::env::var("AULO_VIDEO_DIR").unwrap());
        for (shape, width, height) in [
            ("square", 1080u16, 1080u16),
            ("vertical", 1080, 1920),
            ("wide", 1920, 1080),
        ] {
            let body = std::fs::read(dir.join(format!("frames-{shape}.bin"))).unwrap();
            let avcc = std::fs::read(dir.join(format!("avcc-{shape}.bin"))).unwrap();
            let mut media = Vec::new();
            let mut samples = Vec::new();
            for (frame, key, data) in read_batch(&body).unwrap() {
                samples.push(VideoSample {
                    offset: media.len() as u64,
                    size: data.len() as u32,
                    frame: frame as i64,
                    key,
                });
                media.extend_from_slice(data);
            }
            let aac = dir.join("a.aac");
            assert!(Command::new("ffmpeg")
                .args(["-y", "-v", "error", "-f", "lavfi", "-i"])
                .arg("sine=f=330:r=44100:d=5")
                .args(["-ac", "2", "-c:a", "aac", "-b:a", "256k", "-f", "adts"])
                .arg(&aac)
                .status()
                .unwrap()
                .success());
            let audio = AudioTrack {
                sample_rate: 44100,
                channels: 2,
                bitrate: 256_000,
                frames: aac::from_adts(&std::fs::read(&aac).unwrap(), 44100, 2).unwrap(),
            };
            let video = VideoTrack {
                width,
                height,
                fps: FPS,
                avcc,
                samples,
            };
            let out = dir.join(format!("{shape}.mp4"));
            let mut file = File::create(&out).unwrap();
            mp4::write(
                &mut file,
                &video,
                &mut std::io::Cursor::new(media),
                &audio,
                &mp4::Tags {
                    title: "Night Drive",
                    tool: "Made with Aulo",
                    comment: crate::audio::DISCLOSURE,
                    cover: None,
                },
            )
            .unwrap();
            let decode = Command::new("ffmpeg")
                .args(["-v", "error", "-xerror", "-i"])
                .arg(&out)
                .args(["-f", "null", "-"])
                .output()
                .unwrap();
            assert!(
                decode.status.success() && decode.stderr.is_empty(),
                "{shape}: {}",
                String::from_utf8_lossy(&decode.stderr)
            );
        }
    }
}

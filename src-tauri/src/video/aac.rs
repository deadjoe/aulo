//! AAC encoding for song videos, with the encoder every Mac and Windows PC already
//! has: Apple's (through afconvert, as M4A downloads do) and Media Foundation's.
use super::mp4::AudioTrack;
use crate::audio::Pcm;
use std::path::Path;

/// Split an ADTS stream into raw AAC frames, checking that it is the AAC-LC layout the
/// movie will describe.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn from_adts(bytes: &[u8], sample_rate: u32, channels: u16) -> Result<Vec<Vec<u8>>, String> {
    let expected = super::mp4::audio_specific_config(sample_rate, channels)
        .ok_or("unsupported audio layout")?;
    let mut frames = Vec::new();
    let mut at = 0usize;
    while at + 7 <= bytes.len() {
        let h = &bytes[at..at + 7];
        if h[0] != 0xff || h[1] & 0xf0 != 0xf0 {
            return Err("unexpected AAC data".into());
        }
        let protected = h[1] & 1 == 0;
        let profile = (h[2] >> 6) + 1;
        let rate_index = (h[2] >> 2) & 0xf;
        let channel_config = ((h[2] & 1) << 2) | (h[3] >> 6);
        let length = (((h[3] & 3) as usize) << 11) | ((h[4] as usize) << 3) | (h[5] >> 5) as usize;
        let blocks = (h[6] & 3) + 1;
        let header = if protected { 9 } else { 7 };
        let asc = [
            (profile << 3) | (rate_index >> 1),
            ((rate_index & 1) << 7) | (channel_config << 3),
        ];
        if asc != expected || blocks != 1 {
            return Err("unexpected AAC layout".into());
        }
        if length < header || at + length > bytes.len() {
            return Err("cut-off AAC data".into());
        }
        frames.push(bytes[at + header..at + length].to_vec());
        at += length;
    }
    if frames.is_empty() {
        return Err("no AAC audio".into());
    }
    Ok(frames)
}

/// Encode a song's audio (decoded as `pcm`, from the FLAC at `source`) to AAC.
/// `scratch` is a folder for temporary files.
pub fn encode(pcm: &Pcm, source: &Path, scratch: &Path) -> Result<AudioTrack, String> {
    if super::mp4::audio_specific_config(pcm.sample_rate, pcm.channels).is_none() {
        return Err("unsupported audio layout".into());
    }
    platform::encode(pcm, source, scratch)
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use std::process::Command;

    pub const BITRATE: u32 = 320_000;

    pub fn encode(pcm: &Pcm, source: &Path, scratch: &Path) -> Result<AudioTrack, String> {
        let adts = scratch.join("audio.aac");
        let status = Command::new("/usr/bin/afconvert")
            .args(["-f", "adts", "-d", "aac", "-b", &BITRATE.to_string()])
            .arg(source)
            .arg(&adts)
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("the audio could not be encoded".into());
        }
        let bytes = std::fs::read(&adts).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&adts);
        Ok(AudioTrack {
            sample_rate: pcm.sample_rate,
            channels: pcm.channels,
            bitrate: BITRATE,
            frames: from_adts(&bytes, pcm.sample_rate, pcm.channels)?,
        })
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use windows::core::GUID;
    use windows::Win32::Media::MediaFoundation::*;

    /// The highest rate Windows' AAC encoder offers.
    pub const BITRATE: u32 = 192_000;

    struct Started;
    impl Drop for Started {
        fn drop(&mut self) {
            unsafe {
                let _ = MFShutdown();
            }
        }
    }

    fn media_type(
        subtype: &GUID,
        rate: u32,
        channels: u16,
        bytes_per_second: u32,
    ) -> windows::core::Result<IMFMediaType> {
        unsafe {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            t.SetGUID(&MF_MT_SUBTYPE, subtype)?;
            t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
            t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, channels as u32)?;
            t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes_per_second)?;
            if *subtype == MFAudioFormat_PCM {
                t.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, channels as u32 * 2)?;
            } else {
                t.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;
            }
            Ok(t)
        }
    }

    fn sample(data: &[u8]) -> windows::core::Result<IMFSample> {
        unsafe {
            let buffer = MFCreateMemoryBuffer(data.len() as u32)?;
            let mut at = std::ptr::null_mut();
            buffer.Lock(&mut at, None, None)?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), at, data.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(data.len() as u32)?;
            let s = MFCreateSample()?;
            s.AddBuffer(&buffer)?;
            Ok(s)
        }
    }

    /// Collect every frame the encoder has ready.
    fn drain(
        encoder: &IMFTransform,
        size: u32,
        frames: &mut Vec<Vec<u8>>,
    ) -> windows::core::Result<()> {
        loop {
            unsafe {
                let out = MFCreateSample()?;
                let buffer = MFCreateMemoryBuffer(size)?;
                out.AddBuffer(&buffer)?;
                let mut outputs = [MFT_OUTPUT_DATA_BUFFER {
                    dwStreamID: 0,
                    pSample: std::mem::ManuallyDrop::new(Some(out.clone())),
                    dwStatus: 0,
                    pEvents: std::mem::ManuallyDrop::new(None),
                }];
                let mut status = 0u32;
                let result = encoder.ProcessOutput(0, &mut outputs, &mut status);
                std::mem::ManuallyDrop::drop(&mut outputs[0].pSample);
                std::mem::ManuallyDrop::drop(&mut outputs[0].pEvents);
                match result {
                    Ok(()) => {
                        let contiguous = out.ConvertToContiguousBuffer()?;
                        let mut at = std::ptr::null_mut();
                        let mut length = 0u32;
                        contiguous.Lock(&mut at, None, Some(&mut length as *mut u32))?;
                        frames.push(std::slice::from_raw_parts(at, length as usize).to_vec());
                        contiguous.Unlock()?;
                    }
                    Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(()),
                    Err(e) => return Err(e),
                }
            }
        }
    }

    fn run(pcm: &Pcm) -> windows::core::Result<Vec<Vec<u8>>> {
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET)?;
            let _started = Started;
            let encoder: IMFTransform = windows::Win32::System::Com::CoCreateInstance(
                &CLSID_AACMFTEncoder,
                None,
                windows::Win32::System::Com::CLSCTX_INPROC_SERVER,
            )?;
            let rate = pcm.sample_rate;
            let channels = pcm.channels;
            encoder.SetOutputType(
                0,
                &media_type(&MFAudioFormat_AAC, rate, channels, BITRATE / 8)?,
                0,
            )?;
            encoder.SetInputType(
                0,
                &media_type(
                    &MFAudioFormat_PCM,
                    rate,
                    channels,
                    rate * channels as u32 * 2,
                )?,
                0,
            )?;
            let info = encoder.GetOutputStreamInfo(0)?;
            let size = info.cbSize.max(8192);
            encoder.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            encoder.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            let mut frames = Vec::new();
            // About a tenth of a second at a time, as 16-bit samples.
            let step = (rate as usize / 10) * channels as usize;
            let hundred_ns = 10_000_000i64;
            let mut fed = 0usize;
            for block in pcm.samples.chunks(step) {
                let bytes: Vec<u8> = block
                    .iter()
                    .flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes())
                    .collect();
                let input = sample(&bytes)?;
                let frame = fed / channels as usize;
                input.SetSampleTime(frame as i64 * hundred_ns / rate as i64)?;
                input.SetSampleDuration(
                    (block.len() / channels as usize) as i64 * hundred_ns / rate as i64,
                )?;
                fed += block.len();
                loop {
                    match encoder.ProcessInput(0, &input, 0) {
                        Ok(()) => break,
                        Err(e) if e.code() == MF_E_NOTACCEPTING => {
                            drain(&encoder, size, &mut frames)?
                        }
                        Err(e) => return Err(e),
                    }
                }
                drain(&encoder, size, &mut frames)?;
            }
            encoder.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0)?;
            encoder.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0)?;
            drain(&encoder, size, &mut frames)?;
            Ok(frames)
        }
    }

    pub fn encode(pcm: &Pcm, _source: &Path, _scratch: &Path) -> Result<AudioTrack, String> {
        let _com = unsafe {
            windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_MULTITHREADED,
            )
        };
        let frames = run(pcm).map_err(|e| format!("the audio could not be encoded: {e}"))?;
        if frames.is_empty() {
            return Err("the audio could not be encoded".into());
        }
        Ok(AudioTrack {
            sample_rate: pcm.sample_rate,
            channels: pcm.channels,
            bitrate: BITRATE,
            frames,
        })
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod platform {
    use super::*;

    pub fn encode(_pcm: &Pcm, _source: &Path, _scratch: &Path) -> Result<AudioTrack, String> {
        Err("Videos can be made on macOS and Windows.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adts(frames: &[&[u8]], rate_index: u8, channels: u8) -> Vec<u8> {
        let mut out = Vec::new();
        for f in frames {
            let length = f.len() + 7;
            out.extend_from_slice(&[
                0xff,
                0xf1,
                (1 << 6) | (rate_index << 2) | (channels >> 2),
                ((channels & 3) << 6) | ((length >> 11) as u8 & 3),
                (length >> 3) as u8,
                ((length as u8 & 7) << 5) | 0x1f,
                0xfc,
            ]);
            out.extend_from_slice(f);
        }
        out
    }

    #[test]
    fn splits_adts_into_raw_frames() {
        let stream = adts(&[b"abc", b"defgh"], 4, 2);
        assert_eq!(
            from_adts(&stream, 44100, 2).unwrap(),
            vec![b"abc".to_vec(), b"defgh".to_vec()]
        );
    }

    #[test]
    fn refuses_adts_that_does_not_match_the_song() {
        let stream = adts(&[b"abc"], 3, 2);
        assert!(from_adts(&stream, 44100, 2).is_err());
        let mut cut = adts(&[b"abcdef"], 4, 2);
        cut.truncate(9);
        assert!(from_adts(&cut, 44100, 2).is_err());
        assert!(from_adts(b"", 44100, 2).is_err());
        assert!(from_adts(b"not aac at all", 44100, 2).is_err());
    }

    /// Runs on the Mac and Windows CI machines: the system encoder must give about one
    /// AAC frame per 1024 samples.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    #[test]
    fn the_system_encoder_makes_aac() {
        let rate = 44100u32;
        let seconds = 2.0;
        let n = (rate as f32 * seconds) as usize;
        let samples: Vec<f32> = (0..n)
            .flat_map(|i| {
                let v = (i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 0.3;
                [v, v]
            })
            .collect();
        let pcm = Pcm {
            sample_rate: rate,
            channels: 2,
            samples,
        };
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("song.wav");
        crate::audio::write_wav(&pcm, &source).unwrap();
        let track = encode(&pcm, &source, dir.path()).unwrap();
        let expected = n / 1024;
        assert!(
            track.frames.len() >= expected && track.frames.len() <= expected + 4,
            "{} frames for {expected}",
            track.frames.len()
        );
        assert!(track.frames.iter().all(|f| !f.is_empty()));
    }
}

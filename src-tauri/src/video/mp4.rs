//! A small MP4 writer for Aulo's song videos: one H.264 track, one AAC track and a
//! few iTunes-style tags. The movie header goes before the media ("fast start"), so
//! the file starts playing at once when it is opened from a website or a chat.
use std::io::{self, Read, Seek, SeekFrom, Write};

/// One encoded video frame, stored in the scratch file at `offset`.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoSample {
    pub offset: u64,
    pub size: u32,
    /// Presentation time as a frame number.
    pub frame: i64,
    pub key: bool,
}

pub struct VideoTrack {
    pub width: u16,
    pub height: u16,
    pub fps: u32,
    /// The avcC record (AVCDecoderConfigurationRecord) the encoder described.
    pub avcc: Vec<u8>,
    /// In decoding order.
    pub samples: Vec<VideoSample>,
}

pub struct AudioTrack {
    pub sample_rate: u32,
    pub channels: u16,
    pub bitrate: u32,
    /// Raw AAC-LC frames of 1024 samples each.
    pub frames: Vec<Vec<u8>>,
}

pub struct Tags<'a> {
    pub title: &'a str,
    pub tool: &'a str,
    pub comment: &'a str,
    pub cover: Option<&'a [u8]>,
}

const AAC_FRAME: u64 = 1024;
const MOVIE_SCALE: u64 = 1000;

/// The AudioSpecificConfig for AAC-LC at this rate and channel count.
pub fn audio_specific_config(sample_rate: u32, channels: u16) -> Option<[u8; 2]> {
    const RATES: [u32; 12] = [
        96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000,
    ];
    let index = RATES.iter().position(|&r| r == sample_rate)? as u8;
    if !(1..=2).contains(&channels) {
        return None;
    }
    let channels = channels as u8;
    Some([
        (2 << 3) | (index >> 1),
        ((index & 1) << 7) | (channels << 3),
    ])
}

/// MP4 boxes being written; the Mac's player gets songs in them too (`playback`).
pub(crate) struct Boxes(pub(crate) Vec<u8>);

impl Boxes {
    pub(crate) fn new() -> Self {
        Self(Vec::new())
    }
    pub(crate) fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }
    pub(crate) fn u16(&mut self, v: u16) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub(crate) fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub(crate) fn u64(&mut self, v: u64) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub(crate) fn bytes(&mut self, v: &[u8]) -> &mut Self {
        self.0.extend_from_slice(v);
        self
    }
    pub(crate) fn zeros(&mut self, n: usize) -> &mut Self {
        self.0.resize(self.0.len() + n, 0);
        self
    }
    /// A box whose contents `fill` writes.
    pub(crate) fn boxed(&mut self, kind: &[u8; 4], fill: impl FnOnce(&mut Boxes)) -> &mut Self {
        let mut inner = Boxes::new();
        fill(&mut inner);
        self.u32(8 + inner.0.len() as u32)
            .bytes(kind)
            .bytes(&inner.0)
    }
    /// A full box: a box with a version and flags.
    pub(crate) fn full(
        &mut self,
        kind: &[u8; 4],
        version: u8,
        flags: u32,
        fill: impl FnOnce(&mut Boxes),
    ) -> &mut Self {
        self.boxed(kind, |b| {
            b.u32((version as u32) << 24 | (flags & 0xff_ffff));
            fill(b);
        })
    }
    pub(crate) fn matrix(&mut self) -> &mut Self {
        for v in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
            self.u32(v);
        }
        self
    }
}

/// Where each chunk of samples sits in the file.
struct Chunk {
    video: bool,
    first: usize,
    count: usize,
}

/// Interleave about half a second of video with the audio it plays against, so a
/// player reading the file in order never has to jump far.
fn chunks(video: &VideoTrack, audio: &AudioTrack) -> Vec<Chunk> {
    let per_chunk = (video.fps as usize / 2).max(1);
    let mut list = Vec::new();
    let (mut v, mut a) = (0usize, 0usize);
    while v < video.samples.len() || a < audio.frames.len() {
        if v < video.samples.len() {
            let count = per_chunk.min(video.samples.len() - v);
            list.push(Chunk {
                video: true,
                first: v,
                count,
            });
            v += count;
        }
        // Audio up to the time the video has reached (all of it once video ends).
        let until = if v < video.samples.len() {
            ((v as u64 * audio.sample_rate as u64) / (video.fps as u64 * AAC_FRAME)) as usize
        } else {
            audio.frames.len()
        }
        .min(audio.frames.len());
        if until > a {
            list.push(Chunk {
                video: false,
                first: a,
                count: until - a,
            });
            a = until;
        }
    }
    list
}

fn sample_to_chunk(chunks: &[&Chunk]) -> Vec<(u32, u32)> {
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for (i, c) in chunks.iter().enumerate() {
        if runs.last().is_none_or(|&(_, n)| n != c.count as u32) {
            runs.push((i as u32 + 1, c.count as u32));
        }
    }
    runs
}

fn table(b: &mut Boxes, chunks: &[&Chunk], offsets: &[u64]) {
    let runs = sample_to_chunk(chunks);
    b.full(b"stsc", 0, 0, |b| {
        b.u32(runs.len() as u32);
        for (first, count) in &runs {
            b.u32(*first).u32(*count).u32(1);
        }
    });
    b.full(b"co64", 0, 0, |b| {
        b.u32(offsets.len() as u32);
        for o in offsets {
            b.u64(*o);
        }
    });
}

fn ilst_item(b: &mut Boxes, kind: &[u8; 4], data_type: u32, value: &[u8]) {
    b.boxed(kind, |b| {
        b.boxed(b"data", |b| {
            b.u32(data_type).u32(0).bytes(value);
        });
    });
}

fn udta(b: &mut Boxes, tags: &Tags) {
    b.boxed(b"udta", |b| {
        b.full(b"meta", 0, 0, |b| {
            b.full(b"hdlr", 0, 0, |b| {
                b.u32(0).bytes(b"mdir").bytes(b"appl").zeros(8).u8(0);
            });
            b.boxed(b"ilst", |b| {
                if !tags.title.is_empty() {
                    ilst_item(b, b"\xa9nam", 1, tags.title.as_bytes());
                }
                ilst_item(b, b"\xa9too", 1, tags.tool.as_bytes());
                ilst_item(b, b"\xa9cmt", 1, tags.comment.as_bytes());
                if let Some(cover) = tags.cover {
                    let kind = if cover.starts_with(b"\x89PNG") {
                        14
                    } else {
                        13
                    };
                    ilst_item(b, b"covr", kind, cover);
                }
            });
        });
    });
}

/// Video sample timing: decoding steps of one frame, and the offsets that put
/// reordered frames back in presentation order (none when the encoder kept order).
fn composition(video: &VideoTrack) -> (Vec<i64>, i64) {
    let offsets: Vec<i64> = video
        .samples
        .iter()
        .enumerate()
        .map(|(i, s)| s.frame - i as i64)
        .collect();
    let shift = offsets.iter().copied().min().unwrap_or(0).min(0);
    (offsets.into_iter().map(|o| o - shift).collect(), -shift)
}

fn moov(
    video: &VideoTrack,
    audio: &AudioTrack,
    tags: &Tags,
    list: &[Chunk],
    offsets: &[u64],
) -> io::Result<Vec<u8>> {
    let asc = audio_specific_config(audio.sample_rate, audio.channels)
        .ok_or_else(|| io::Error::other("unsupported audio layout"))?;
    let frame_scale = video.fps as u64 * 1000;
    let frames = video.samples.len() as u64;
    let video_media = frames * 1000;
    let video_ms = frames * MOVIE_SCALE / video.fps as u64;
    let audio_media = audio.frames.len() as u64 * AAC_FRAME;
    let audio_ms = audio_media * MOVIE_SCALE / audio.sample_rate as u64;
    let (cts, shift) = composition(video);
    let reordered = cts.iter().any(|&o| o != 0);

    let video_chunks: Vec<&Chunk> = list.iter().filter(|c| c.video).collect();
    let audio_chunks: Vec<&Chunk> = list.iter().filter(|c| !c.video).collect();
    let video_offsets: Vec<u64> = list
        .iter()
        .zip(offsets)
        .filter(|(c, _)| c.video)
        .map(|(_, o)| *o)
        .collect();
    let audio_offsets: Vec<u64> = list
        .iter()
        .zip(offsets)
        .filter(|(c, _)| !c.video)
        .map(|(_, o)| *o)
        .collect();

    let mut b = Boxes::new();
    b.boxed(b"moov", |b| {
        b.full(b"mvhd", 1, 0, |b| {
            b.u64(0)
                .u64(0)
                .u32(MOVIE_SCALE as u32)
                .u64(video_ms.max(audio_ms));
            b.u32(0x0001_0000)
                .u16(0x0100)
                .zeros(10)
                .matrix()
                .zeros(24)
                .u32(3);
        });
        // Video
        b.boxed(b"trak", |b| {
            b.full(b"tkhd", 1, 3, |b| {
                b.u64(0).u64(0).u32(1).u32(0).u64(video_ms);
                b.zeros(8).u16(0).u16(0).u16(0).u16(0).matrix();
                b.u32((video.width as u32) << 16)
                    .u32((video.height as u32) << 16);
            });
            if shift > 0 {
                // Reordered frames start late in media time; the edit list skips that.
                b.boxed(b"edts", |b| {
                    b.full(b"elst", 1, 0, |b| {
                        b.u32(1)
                            .u64(video_ms)
                            .u64(shift as u64 * 1000)
                            .u16(1)
                            .u16(0);
                    });
                });
            }
            b.boxed(b"mdia", |b| {
                b.full(b"mdhd", 1, 0, |b| {
                    b.u64(0).u64(0).u32(frame_scale as u32).u64(video_media);
                    b.u16(0x55c4).u16(0);
                });
                b.full(b"hdlr", 0, 0, |b| {
                    b.u32(0).bytes(b"vide").zeros(12).bytes(b"VideoHandler\0");
                });
                b.boxed(b"minf", |b| {
                    b.full(b"vmhd", 0, 1, |b| {
                        b.zeros(8);
                    });
                    b.boxed(b"dinf", |b| {
                        b.full(b"dref", 0, 0, |b| {
                            b.u32(1).full(b"url ", 0, 1, |_| {});
                        });
                    });
                    b.boxed(b"stbl", |b| {
                        b.full(b"stsd", 0, 0, |b| {
                            b.u32(1).boxed(b"avc1", |b| {
                                b.zeros(6).u16(1).zeros(16);
                                b.u16(video.width).u16(video.height);
                                b.u32(0x0048_0000).u32(0x0048_0000).u32(0).u16(1);
                                let mut name = [0u8; 32];
                                let label = b"Aulo";
                                name[0] = label.len() as u8;
                                name[1..=label.len()].copy_from_slice(label);
                                b.bytes(&name).u16(0x0018).u16(0xffff);
                                b.boxed(b"avcC", |b| {
                                    b.bytes(&video.avcc);
                                });
                            });
                        });
                        b.full(b"stts", 0, 0, |b| {
                            b.u32(1).u32(frames as u32).u32(1000);
                        });
                        if reordered {
                            b.full(b"ctts", 0, 0, |b| {
                                let mut runs: Vec<(u32, i64)> = Vec::new();
                                for &o in &cts {
                                    match runs.last_mut() {
                                        Some((n, v)) if *v == o => *n += 1,
                                        _ => runs.push((1, o)),
                                    }
                                }
                                b.u32(runs.len() as u32);
                                for (n, o) in runs {
                                    b.u32(n).u32((o * 1000) as u32);
                                }
                            });
                        }
                        let keys: Vec<u32> = video
                            .samples
                            .iter()
                            .enumerate()
                            .filter(|(_, s)| s.key)
                            .map(|(i, _)| i as u32 + 1)
                            .collect();
                        if keys.len() < video.samples.len() {
                            b.full(b"stss", 0, 0, |b| {
                                b.u32(keys.len() as u32);
                                for k in &keys {
                                    b.u32(*k);
                                }
                            });
                        }
                        b.full(b"stsz", 0, 0, |b| {
                            b.u32(0).u32(frames as u32);
                            for s in &video.samples {
                                b.u32(s.size);
                            }
                        });
                        table(b, &video_chunks, &video_offsets);
                    });
                });
            });
        });
        // Audio
        b.boxed(b"trak", |b| {
            b.full(b"tkhd", 1, 3, |b| {
                b.u64(0).u64(0).u32(2).u32(0).u64(audio_ms);
                b.zeros(8).u16(0).u16(1).u16(0x0100).u16(0).matrix();
                b.u32(0).u32(0);
            });
            b.boxed(b"mdia", |b| {
                b.full(b"mdhd", 1, 0, |b| {
                    b.u64(0).u64(0).u32(audio.sample_rate).u64(audio_media);
                    b.u16(0x55c4).u16(0);
                });
                b.full(b"hdlr", 0, 0, |b| {
                    b.u32(0).bytes(b"soun").zeros(12).bytes(b"SoundHandler\0");
                });
                b.boxed(b"minf", |b| {
                    b.full(b"smhd", 0, 0, |b| {
                        b.u32(0);
                    });
                    b.boxed(b"dinf", |b| {
                        b.full(b"dref", 0, 0, |b| {
                            b.u32(1).full(b"url ", 0, 1, |_| {});
                        });
                    });
                    b.boxed(b"stbl", |b| {
                        b.full(b"stsd", 0, 0, |b| {
                            b.u32(1).boxed(b"mp4a", |b| {
                                b.zeros(6).u16(1).zeros(8);
                                b.u16(audio.channels).u16(16).u16(0).u16(0);
                                b.u32(audio.sample_rate << 16);
                                b.full(b"esds", 0, 0, |b| {
                                    let largest =
                                        audio.frames.iter().map(Vec::len).max().unwrap_or(0);
                                    // ES descriptor > decoder config > specific info, SL config.
                                    b.u8(0x03).u8(3 + 2 + 15 + 2 + 3).u16(1).u8(0);
                                    b.u8(0x04).u8(13 + 2 + 2).u8(0x40).u8(0x15);
                                    let buffer = largest as u32;
                                    b.u8((buffer >> 16) as u8).u16(buffer as u16);
                                    b.u32(audio.bitrate).u32(audio.bitrate);
                                    b.u8(0x05).u8(2).bytes(&asc);
                                    b.u8(0x06).u8(1).u8(0x02);
                                });
                            });
                        });
                        b.full(b"stts", 0, 0, |b| {
                            b.u32(1)
                                .u32(audio.frames.len() as u32)
                                .u32(AAC_FRAME as u32);
                        });
                        b.full(b"stsz", 0, 0, |b| {
                            b.u32(0).u32(audio.frames.len() as u32);
                            for f in &audio.frames {
                                b.u32(f.len() as u32);
                            }
                        });
                        table(b, &audio_chunks, &audio_offsets);
                    });
                });
            });
        });
        udta(b, tags);
    });
    Ok(b.0)
}

/// Write the finished movie. `media` holds the video samples at their offsets.
pub fn write(
    out: &mut impl Write,
    video: &VideoTrack,
    media: &mut (impl Read + Seek),
    audio: &AudioTrack,
    tags: &Tags,
) -> io::Result<()> {
    if video.samples.is_empty() || audio.frames.is_empty() {
        return Err(io::Error::other("nothing to write"));
    }
    if !video.samples[0].key {
        return Err(io::Error::other("the video must start with a key frame"));
    }
    let list = chunks(video, audio);
    let mut ftyp = Boxes::new();
    ftyp.boxed(b"ftyp", |b| {
        b.bytes(b"isom")
            .u32(0x200)
            .bytes(b"isom")
            .bytes(b"iso2")
            .bytes(b"avc1")
            .bytes(b"mp41");
    });
    // The header's size doesn't depend on the offsets (they are all 64-bit), so measure
    // it with zeros first, then fill in where each chunk lands.
    let draft = moov(video, audio, tags, &list, &vec![0; list.len()])?;
    let sizes: Vec<u64> = list
        .iter()
        .map(|c| {
            if c.video {
                video.samples[c.first..c.first + c.count]
                    .iter()
                    .map(|s| s.size as u64)
                    .sum()
            } else {
                audio.frames[c.first..c.first + c.count]
                    .iter()
                    .map(|f| f.len() as u64)
                    .sum()
            }
        })
        .collect();
    let payload: u64 = sizes.iter().sum();
    let mdat_header = 16u64;
    let mut at = ftyp.0.len() as u64 + draft.len() as u64 + mdat_header;
    let offsets: Vec<u64> = sizes
        .iter()
        .map(|size| {
            let here = at;
            at += size;
            here
        })
        .collect();
    let header = moov(video, audio, tags, &list, &offsets)?;
    debug_assert_eq!(header.len(), draft.len());
    out.write_all(&ftyp.0)?;
    out.write_all(&header)?;
    // A 64-bit mdat, so long songs at high quality never overflow.
    out.write_all(&1u32.to_be_bytes())?;
    out.write_all(b"mdat")?;
    out.write_all(&(payload + mdat_header).to_be_bytes())?;
    let mut buffer = Vec::new();
    for c in &list {
        if c.video {
            for s in &video.samples[c.first..c.first + c.count] {
                buffer.resize(s.size as usize, 0);
                media.seek(SeekFrom::Start(s.offset))?;
                media.read_exact(&mut buffer)?;
                out.write_all(&buffer)?;
            }
        } else {
            for f in &audio.frames[c.first..c.first + c.count] {
                out.write_all(f)?;
            }
        }
    }
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_aac_lc() {
        assert_eq!(audio_specific_config(44100, 2), Some([0x12, 0x10]));
        assert_eq!(audio_specific_config(48000, 2), Some([0x11, 0x90]));
        assert_eq!(audio_specific_config(44100, 1), Some([0x12, 0x08]));
        assert_eq!(audio_specific_config(44000, 2), None);
        assert_eq!(audio_specific_config(44100, 6), None);
    }

    fn track(frames: usize, fps: u32) -> VideoTrack {
        VideoTrack {
            width: 64,
            height: 64,
            fps,
            avcc: vec![1, 0x64, 0, 0x1f, 0xff, 0xe0, 0],
            samples: (0..frames)
                .map(|i| VideoSample {
                    offset: i as u64 * 10,
                    size: 10,
                    frame: i as i64,
                    key: i % 30 == 0,
                })
                .collect(),
        }
    }

    #[test]
    fn interleaves_audio_with_the_video_it_plays_against() {
        let video = track(90, 30);
        let audio = AudioTrack {
            sample_rate: 44100,
            channels: 2,
            bitrate: 320_000,
            frames: vec![vec![0; 4]; 130],
        };
        let list = chunks(&video, &audio);
        assert_eq!(
            list.iter()
                .filter(|c| c.video)
                .map(|c| c.count)
                .sum::<usize>(),
            90
        );
        assert_eq!(
            list.iter()
                .filter(|c| !c.video)
                .map(|c| c.count)
                .sum::<usize>(),
            130
        );
        // Each audio chunk ends close to where the video before it ends.
        let mut video_end = 0usize;
        for c in &list {
            if c.video {
                video_end = c.first + c.count;
            } else if video_end < 90 {
                let audio_end = (c.first + c.count) as f64 * 1024.0 / 44100.0;
                assert!((audio_end - video_end as f64 / 30.0).abs() < 0.03);
            }
        }
    }

    #[test]
    fn keeps_reordered_frames_in_presentation_order() {
        let mut video = track(4, 30);
        for (s, f) in video.samples.iter_mut().zip([0, 2, 1, 3]) {
            s.frame = f;
        }
        assert_eq!(composition(&video), (vec![1, 2, 0, 1], 1));
        for (s, f) in video.samples.iter_mut().zip([1, 3, 0, 2]) {
            s.frame = f;
        }
        let (offsets, shift) = composition(&video);
        assert_eq!(shift, 2);
        assert_eq!(offsets, vec![3, 4, 0, 1]);
    }

    #[test]
    fn refuses_a_video_without_a_key_frame_first() {
        let mut video = track(2, 30);
        video.samples[0].key = false;
        let audio = AudioTrack {
            sample_rate: 44100,
            channels: 2,
            bitrate: 320_000,
            frames: vec![vec![0; 4]],
        };
        let tags = Tags {
            title: "",
            tool: "Aulo",
            comment: "",
            cover: None,
        };
        let mut media = io::Cursor::new(vec![0u8; 20]);
        assert!(write(&mut Vec::new(), &video, &mut media, &audio, &tags).is_err());
    }
}

/// Checks a whole movie with ffprobe and ffmpeg, from frames ffmpeg made, with
/// B-frames so the reordering path is used. Run by hand where ffmpeg is installed:
/// `cargo test --lib ffmpeg_reads -- --ignored`.
#[cfg(test)]
mod ffmpeg_check {
    use super::*;
    use std::process::Command;

    /// Annex-B H.264 to length-prefixed frames plus an avcC record.
    fn annex_b_to_avcc(stream: &[u8]) -> (Vec<u8>, Vec<(Vec<u8>, bool)>) {
        let mut units = Vec::new();
        let mut i = 0;
        let mut start = None;
        while i + 3 <= stream.len() {
            if stream[i..i + 3] == [0, 0, 1] {
                if let Some(s) = start {
                    let mut end = i;
                    while end > s && stream[end - 1] == 0 {
                        end -= 1;
                    }
                    units.push(&stream[s..end]);
                }
                i += 3;
                start = Some(i);
            } else {
                i += 1;
            }
        }
        if let Some(s) = start {
            units.push(&stream[s..]);
        }
        let (mut sps, mut pps) = (None, None);
        let mut frames: Vec<(Vec<u8>, bool)> = Vec::new();
        let mut current: Option<(Vec<u8>, bool)> = None;
        for u in units {
            let kind = u[0] & 0x1f;
            match kind {
                7 => sps = Some(u.to_vec()),
                8 => pps = Some(u.to_vec()),
                1 | 5 => {
                    // first_mb_in_slice == 0 (top bit set in ue(v)) starts a new picture.
                    if u[1] & 0x80 != 0 {
                        if let Some(f) = current.take() {
                            frames.push(f);
                        }
                        current = Some((Vec::new(), kind == 5));
                    }
                    let f = current.as_mut().unwrap();
                    f.0.extend_from_slice(&(u.len() as u32).to_be_bytes());
                    f.0.extend_from_slice(u);
                }
                _ => {}
            }
        }
        frames.extend(current);
        let (sps, pps) = (sps.unwrap(), pps.unwrap());
        let mut avcc = vec![1, sps[1], sps[2], sps[3], 0xff, 0xe1];
        avcc.extend_from_slice(&(sps.len() as u16).to_be_bytes());
        avcc.extend_from_slice(&sps);
        avcc.push(1);
        avcc.extend_from_slice(&(pps.len() as u16).to_be_bytes());
        avcc.extend_from_slice(&pps);
        (avcc, frames)
    }

    #[test]
    #[ignore]
    fn ffmpeg_reads_the_movie() {
        let dir = tempfile::tempdir().unwrap();
        let h264 = dir.path().join("v.h264");
        let aac = dir.path().join("a.aac");
        let ok = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=320x240:r=30:d=4",
            ])
            .args([
                "-c:v", "libx264", "-bf", "0", "-g", "30", "-pix_fmt", "yuv420p",
            ])
            .arg(&h264)
            .status()
            .unwrap()
            .success();
        assert!(ok);
        let ok = Command::new("ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i", "sine=f=440:r=44100:d=4"])
            .args(["-ac", "2", "-c:a", "aac", "-b:a", "256k", "-f", "adts"])
            .arg(&aac)
            .status()
            .unwrap()
            .success();
        assert!(ok);
        let (avcc, frames) = annex_b_to_avcc(&std::fs::read(&h264).unwrap());
        assert_eq!(frames.len(), 120);
        let mut media = Vec::new();
        let mut samples = Vec::new();
        for (i, (bytes, key)) in frames.iter().enumerate() {
            samples.push(VideoSample {
                offset: media.len() as u64,
                size: bytes.len() as u32,
                frame: i as i64,
                key: *key,
            });
            media.extend_from_slice(bytes);
        }
        let video = VideoTrack {
            width: 320,
            height: 240,
            fps: 30,
            avcc,
            samples,
        };
        let audio = AudioTrack {
            sample_rate: 44100,
            channels: 2,
            bitrate: 256_000,
            frames: crate::video::aac::from_adts(&std::fs::read(&aac).unwrap(), 44100, 2).unwrap(),
        };
        let cover = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/icons/32x32.png")).ok();
        let tags = Tags {
            title: "Night Drive 夜路",
            tool: "Made with Aulo",
            comment: crate::audio::DISCLOSURE,
            cover: cover.as_deref(),
        };
        let out = dir.path().join("song.mp4");
        let mut file = std::fs::File::create(&out).unwrap();
        write(
            &mut file,
            &video,
            &mut io::Cursor::new(media),
            &audio,
            &tags,
        )
        .unwrap();
        drop(file);
        let probe = Command::new("ffprobe")
            .args(["-v", "error", "-show_entries"])
            .arg("stream=codec_name,width,height,nb_frames,duration,sample_rate:format_tags=title,encoder,comment")
            .args(["-of", "default=nw=1"])
            .arg(&out)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&probe.stdout).to_string();
        println!("{text}");
        assert!(
            probe.status.success(),
            "{}",
            String::from_utf8_lossy(&probe.stderr)
        );
        for expected in [
            "codec_name=h264",
            "width=320",
            "nb_frames=120",
            "codec_name=aac",
            "sample_rate=44100",
            "TAG:title=Night Drive 夜路",
            "TAG:encoder=Made with Aulo",
            "TAG:comment=AI-generated music. Made with Aulo.",
        ] {
            assert!(text.contains(expected), "missing {expected}");
        }
        let decode = Command::new("ffmpeg")
            .args(["-v", "error", "-xerror", "-i"])
            .arg(&out)
            .args(["-f", "null", "-"])
            .output()
            .unwrap();
        assert!(
            decode.status.success() && decode.stderr.is_empty(),
            "{}",
            String::from_utf8_lossy(&decode.stderr)
        );
        std::fs::copy(&out, "/tmp/aulo-mux-check.mp4").ok();
    }
}

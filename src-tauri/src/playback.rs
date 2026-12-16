//! Songs as the Mac's player needs them.
//!
//! Aulo plays songs in the window's web view. On a Mac that player can't find its place
//! in a FLAC file: it guesses where a moment is from the file's size, ignores the file's
//! own seek table, and after a jump plays a part that can be more than a minute away from
//! the one it shows. MP4 carries an exact index, so `song://localhost/<id>` serves the
//! same FLAC frames with an MP4 header in front. Nothing is converted or written: the
//! header is made in memory, and the rest comes straight from `audio.flac`.
use crate::{video::mp4::Boxes, Held};
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
    sync::{Arc, Mutex},
    time::SystemTime,
};
use tauri::http::{header, Request, Response, StatusCode};

/// The most bytes one answer to a range request carries; the player asks for more.
const MAX_ANSWER: u64 = 1024 * 1024;
/// FLAC frames per MP4 chunk, about one second of music.
const CHUNK_FRAMES: usize = 12;

/// What STREAMINFO says about the audio, and where each frame is.
#[derive(Debug, PartialEq)]
struct Index {
    stream_info: [u8; 34],
    sample_rate: u32,
    channels: u16,
    bits: u16,
    /// Samples in every frame but the last, and in the whole song.
    block: u32,
    total: u64,
    /// Where the first frame starts in the file.
    start: u64,
    sizes: Vec<u32>,
}

fn crc8(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |crc, &byte| {
        (0..8).fold(crc ^ byte, |c, _| {
            if c & 0x80 != 0 {
                (c << 1) ^ 0x07
            } else {
                c << 1
            }
        })
    })
}

/// The number and length in samples of the frame whose header `b` starts with, if it
/// is one. The header's checksum and the caller's check of the number tell real frames
/// from music that happens to look like one.
fn frame_header(b: &[u8]) -> Option<(u64, u32)> {
    // 0xF8: sync code, and frames of one fixed length (what Aulo's engine writes).
    if b.len() < 6 || b[0] != 0xFF || b[1] != 0xF8 {
        return None;
    }
    let extra = match b[4].leading_ones() {
        0 => 0,
        n @ 2..=6 => n as usize - 1,
        _ => return None,
    };
    let mut number = u64::from(b[4]) & (0x7F >> if extra == 0 { 0 } else { extra + 1 });
    for &byte in b.get(5..5 + extra)? {
        if byte & 0xC0 != 0x80 {
            return None;
        }
        number = number << 6 | u64::from(byte & 0x3F);
    }
    let mut at = 5 + extra;
    let samples = match b[2] >> 4 {
        1 => 192,
        n @ 2..=5 => 576 << (n - 2),
        6 => {
            at += 1;
            u32::from(*b.get(at - 1)?) + 1
        }
        7 => {
            at += 2;
            u32::from(u16::from_be_bytes([*b.get(at - 2)?, *b.get(at - 1)?])) + 1
        }
        n @ 8..=15 => 256 << (n - 8),
        _ => return None,
    };
    at += match b[2] & 0x0F {
        12 => 1,
        13 | 14 => 2,
        15 => return None,
        _ => 0,
    };
    (crc8(b.get(..at)?) == *b.get(at)?).then_some((number, samples))
}

/// Find every frame of a FLAC file. None when it isn't laid out as Aulo's songs are.
fn index(flac: &[u8]) -> Option<Index> {
    if flac.get(..4)? != b"fLaC" {
        return None;
    }
    let mut at = 4;
    let mut stream_info = None;
    loop {
        let head = flac.get(at..at + 4)?;
        let length = u32::from_be_bytes([0, head[1], head[2], head[3]]) as usize;
        let block = flac.get(at + 4..at + 4 + length)?;
        if head[0] & 0x7F == 0 {
            stream_info = Some(<[u8; 34]>::try_from(block).ok()?);
        }
        at += 4 + length;
        if head[0] & 0x80 != 0 {
            break;
        }
    }
    let stream_info = stream_info?;
    let block = u32::from(u16::from_be_bytes([stream_info[0], stream_info[1]]));
    let packed = u64::from_be_bytes(stream_info[10..18].try_into().ok()?);
    let total = packed & 0xF_FFFF_FFFF;
    let start = at;
    let mut sizes = Vec::new();
    let (mut begin, mut seen) = (start, 0u64);
    let (number, mut samples) = frame_header(&flac[start..])?;
    if number != 0 || total == 0 {
        return None;
    }
    while seen + u64::from(samples) < total {
        // Only the last frame may be shorter.
        if samples != block {
            return None;
        }
        seen += u64::from(samples);
        let wanted = sizes.len() as u64 + 1;
        let mut from = begin + 6;
        let next = loop {
            from += flac.get(from..)?.iter().position(|&b| b == 0xFF)?;
            match frame_header(&flac[from..]) {
                Some((n, s)) if n == wanted => break s,
                _ => from += 1,
            }
        };
        sizes.push(u32::try_from(from - begin).ok()?);
        (begin, samples) = (from, next);
    }
    sizes.push(u32::try_from(flac.len() - begin).ok()?);
    (seen + u64::from(samples) == total).then_some(Index {
        stream_info,
        sample_rate: (packed >> 44) as u32,
        channels: (packed >> 41 & 7) as u16 + 1,
        bits: (packed >> 36 & 31) as u16 + 1,
        block,
        total,
        start: start as u64,
        sizes,
    })
}

/// The MP4 header for these frames, up to where the first one follows.
fn mp4_header(song: &Index) -> Option<Vec<u8>> {
    let media: u64 = song.sizes.iter().map(|&s| u64::from(s)).sum();
    let media = u32::try_from(media + 8).ok()?;
    // The header's length doesn't depend on the offsets in it.
    let length = header_at(song, 0, media).len() as u32;
    media.checked_add(length)?;
    Some(header_at(song, length, media))
}

fn header_at(song: &Index, first: u32, media: u32) -> Vec<u8> {
    let frames = song.sizes.len() as u32;
    let last = song.total - u64::from(frames - 1) * u64::from(song.block);
    let mut out = Boxes::new();
    out.boxed(b"ftyp", |b| {
        b.bytes(b"isom").u32(0x200).bytes(b"isomiso2mp41");
    });
    out.boxed(b"moov", |b| {
        b.full(b"mvhd", 1, 0, |b| {
            b.u64(0).u64(0).u32(song.sample_rate).u64(song.total);
            b.u32(0x0001_0000).u16(0x0100).zeros(10).matrix();
            b.zeros(24).u32(2);
        });
        b.boxed(b"trak", |b| {
            b.full(b"tkhd", 1, 3, |b| {
                b.u64(0).u64(0).u32(1).u32(0).u64(song.total);
                b.zeros(12).u16(0x0100).zeros(2).matrix().zeros(8);
            });
            b.boxed(b"mdia", |b| {
                b.full(b"mdhd", 1, 0, |b| {
                    b.u64(0).u64(0).u32(song.sample_rate).u64(song.total);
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
                    b.boxed(b"stbl", |b| tables(b, song, first, frames, last as u32));
                });
            });
        });
    });
    out.u32(media).bytes(b"mdat");
    out.0
}

/// Which samples there are, how long and how big each is, and where it is.
fn tables(b: &mut Boxes, song: &Index, first: u32, frames: u32, last: u32) {
    b.full(b"stsd", 0, 0, |b| {
        b.u32(1).boxed(b"fLaC", |b| {
            b.zeros(6).u16(1).zeros(8);
            b.u16(song.channels).u16(song.bits).u32(0);
            b.u32(song.sample_rate << 16);
            b.full(b"dfLa", 0, 0, |b| {
                b.u32(0x8000_0022).bytes(&song.stream_info);
            });
        });
    });
    b.full(b"stts", 0, 0, |b| {
        b.u32(2).u32(frames - 1).u32(song.block).u32(1).u32(last);
    });
    let chunks = song.sizes.chunks(CHUNK_FRAMES);
    b.full(b"stsc", 0, 0, |b| {
        let rest = frames % CHUNK_FRAMES as u32;
        let full = frames / CHUNK_FRAMES as u32;
        let runs = [
            (1, CHUNK_FRAMES as u32, full > 0),
            (full + 1, rest, rest > 0),
        ];
        let runs = runs.iter().filter(|run| run.2);
        b.u32(runs.clone().count() as u32);
        for (chunk, count, _) in runs {
            b.u32(*chunk).u32(*count).u32(1);
        }
    });
    b.full(b"stsz", 0, 0, |b| {
        b.u32(0).u32(frames);
        for &size in &song.sizes {
            b.u32(size);
        }
    });
    b.full(b"stco", 0, 0, |b| {
        b.u32(chunks.len() as u32);
        let mut at = first;
        for chunk in chunks {
            b.u32(at);
            at += chunk.iter().sum::<u32>();
        }
    });
}

/// A song as the player sees it: a header, then the file from `start` on.
#[derive(Debug)]
struct Stream {
    header: Vec<u8>,
    start: u64,
    length: u64,
    kind: &'static str,
}

impl Stream {
    fn of(file: &mut File) -> io::Result<Self> {
        let mut flac = Vec::new();
        file.read_to_end(&mut flac)?;
        let length = flac.len() as u64;
        let framed = index(&flac).and_then(|song| Some((mp4_header(&song)?, song.start)));
        Ok(match framed {
            Some((header, start)) => Self {
                length: header.len() as u64 + length - start,
                header,
                start,
                kind: "audio/mp4",
            },
            // Laid out in a way Aulo doesn't know: play it as it is.
            None => Self {
                header: Vec::new(),
                start: 0,
                length,
                kind: "audio/flac",
            },
        })
    }

    /// The bytes from `from` up to, not including, `to`.
    fn read(&self, file: &mut File, from: u64, to: u64) -> io::Result<Vec<u8>> {
        let header = self.header.len() as u64;
        let mut out = Vec::with_capacity((to - from) as usize);
        if from < header {
            out.extend_from_slice(&self.header[from as usize..to.min(header) as usize]);
        }
        if to > header {
            let begin = from.max(header);
            file.seek(SeekFrom::Start(self.start + begin - header))?;
            file.take(to - begin).read_to_end(&mut out)?;
        }
        Ok(out)
    }
}

type Known = (String, u64, Option<SystemTime>, Arc<Stream>);
/// The last songs played, so the index is made once and not for every request.
static RECENT: Mutex<Vec<Known>> = Mutex::new(Vec::new());

fn stream(id: &str, file: &mut File) -> io::Result<Arc<Stream>> {
    let meta = file.metadata()?;
    let (length, changed) = (meta.len(), meta.modified().ok());
    let mut recent = RECENT.held();
    if let Some(known) = recent
        .iter()
        .find(|k| k.0 == id && k.1 == length && k.2 == changed)
    {
        return Ok(known.3.clone());
    }
    let made = Arc::new(Stream::of(file)?);
    recent.retain(|k| k.0 != id);
    recent.truncate(7);
    recent.insert(0, (id.into(), length, changed, made.clone()));
    Ok(made)
}

/// The first and last byte `range` asks for, of `length`. None when it can't be met.
fn parse_range(range: &str, length: u64) -> Option<(u64, u64)> {
    let (from, to) = range.trim().strip_prefix("bytes=")?.split_once('-')?;
    let end = length.checked_sub(1)?;
    let (from, to) = match (from, to) {
        ("", last) => (length.saturating_sub(last.parse().ok()?), end),
        (from, "") => (from.parse().ok()?, end),
        (from, to) => (from.parse().ok()?, to.parse::<u64>().ok()?.min(end)),
    };
    (from <= to).then_some((from, to))
}

fn answer(library: &Path, request: &Request<Vec<u8>>) -> io::Result<Response<Vec<u8>>> {
    let plain = |status: StatusCode| {
        let mut response = Response::new(Vec::new());
        *response.status_mut() = status;
        response
    };
    let id = request.uri().path().trim_start_matches('/');
    if !crate::songs::valid_id(id) {
        return Ok(plain(StatusCode::FORBIDDEN));
    }
    let mut file = match File::open(library.join(id).join("audio.flac")) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(plain(StatusCode::NOT_FOUND)),
        Err(e) => return Err(e),
    };
    let song = stream(id, &mut file)?;
    let mut response = Response::builder()
        .header(header::CONTENT_TYPE, song.kind)
        .header(header::ACCEPT_RANGES, "bytes");
    let range = request.headers().get(header::RANGE);
    let (from, to) = match range.and_then(|r| r.to_str().ok()) {
        None => (0, song.length),
        Some(range) => {
            let Some((from, last)) = parse_range(range, song.length) else {
                let mut refused = plain(StatusCode::RANGE_NOT_SATISFIABLE);
                if let Ok(value) = format!("bytes */{}", song.length).parse() {
                    refused.headers_mut().insert(header::CONTENT_RANGE, value);
                }
                return Ok(refused);
            };
            let to = (last + 1).min(from + MAX_ANSWER);
            response = response.status(StatusCode::PARTIAL_CONTENT).header(
                header::CONTENT_RANGE,
                format!("bytes {from}-{}/{}", to - 1, song.length),
            );
            (from, to)
        }
    };
    let body = song.read(&mut file, from, to)?;
    response
        .header(header::CONTENT_LENGTH, body.len())
        .body(body)
        .map_err(io::Error::other)
}

/// Answer the player's request for part of a song, off the main thread.
pub fn serve(
    app: &tauri::AppHandle,
    request: Request<Vec<u8>>,
    responder: tauri::UriSchemeResponder,
) {
    let library = crate::data_dir(app).map(|base| base.join("library"));
    tauri::async_runtime::spawn_blocking(move || {
        let response = library
            .map_err(io::Error::other)
            .and_then(|library| answer(&library, &request));
        responder.respond(response.unwrap_or_else(|_| {
            let mut failed = Response::new(Vec::new());
            *failed.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
            failed
        }));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two seconds of 48 kHz stereo 24-bit audio: 23 frames of 4096 and one of 1792.
    const SONG: &[u8] = include_bytes!("songs/two-seconds.flac");
    const ID: &str = "0123456789abcdef0123456789abcdef";

    fn library(flac: &[u8]) -> tempfile::TempDir {
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir(temp.path().join(ID)).unwrap();
        std::fs::write(temp.path().join(ID).join("audio.flac"), flac).unwrap();
        temp
    }

    fn ask(library: &Path, path: &str, range: Option<&str>) -> Response<Vec<u8>> {
        let mut request = Request::builder().uri(format!("song://localhost/{path}"));
        if let Some(range) = range {
            request = request.header(header::RANGE, range);
        }
        answer(library, &request.body(Vec::new()).unwrap()).unwrap()
    }

    #[test]
    fn finds_every_frame() {
        let song = index(SONG).unwrap();
        assert_eq!(
            (song.sample_rate, song.channels, song.bits),
            (48_000, 2, 24)
        );
        assert_eq!((song.block, song.total), (4096, 96_000));
        assert_eq!(song.sizes.len(), 24);
        assert_eq!(
            song.start + song.sizes.iter().map(|&s| u64::from(s)).sum::<u64>(),
            SONG.len() as u64
        );
        // Every frame decodes on its own from where the index says it starts.
        let mut at = song.start as usize;
        for (i, &size) in song.sizes.iter().enumerate() {
            let frame = &SONG[at..at + size as usize];
            let mut reader = claxon::frame::FrameReader::new(std::io::Cursor::new(frame));
            let block = reader.read_next_or_eof(Vec::new()).unwrap().unwrap();
            assert_eq!(block.duration(), if i < 23 { 4096 } else { 1792 });
            at += size as usize;
        }
    }

    #[test]
    fn a_file_it_does_not_know_is_played_as_it_is() {
        for flac in [&SONG[..SONG.len() / 2], b"not a song", b""] {
            assert!(index(flac).is_none());
            let temp = library(flac);
            let response = ask(temp.path(), ID, None);
            assert_eq!(response.headers()[header::CONTENT_TYPE], "audio/flac");
            assert_eq!(response.body(), flac);
        }
    }

    #[test]
    fn the_index_points_at_the_untouched_frames() {
        let temp = library(SONG);
        let all = ask(temp.path(), ID, None);
        assert_eq!(all.status(), StatusCode::OK);
        assert_eq!(all.headers()[header::CONTENT_TYPE], "audio/mp4");
        let movie = all.body();
        let song = index(SONG).unwrap();
        assert!(movie.ends_with(&SONG[song.start as usize..]));
        let stco = movie.windows(4).position(|w| w == b"stco").unwrap() + 8;
        let number = |at: usize| u32::from_be_bytes(movie[at..at + 4].try_into().unwrap());
        assert_eq!(number(stco), 2);
        let mut at = song.start as usize;
        for chunk in 0..2 {
            let offset = number(stco + 4 + chunk * 4) as usize;
            assert_eq!(movie[offset..offset + 64], SONG[at..at + 64]);
            at += song.sizes[..12].iter().sum::<u32>() as usize;
        }
    }

    #[test]
    fn ranges_add_up_to_the_whole() {
        let temp = library(SONG);
        let whole = ask(temp.path(), ID, None).into_body();
        let mut parts = Vec::new();
        while parts.len() < whole.len() {
            let (from, to) = (parts.len(), parts.len() + 999);
            let part = ask(temp.path(), ID, Some(&format!("bytes={from}-{to}")));
            assert_eq!(part.status(), StatusCode::PARTIAL_CONTENT);
            let last = to.min(whole.len() - 1);
            assert_eq!(
                part.headers()[header::CONTENT_RANGE],
                format!("bytes {from}-{last}/{}", whole.len())
            );
            parts.extend(part.into_body());
        }
        assert_eq!(parts, whole);
        let tail = ask(temp.path(), ID, Some("bytes=-10")).into_body();
        assert_eq!(tail, whole[whole.len() - 10..]);
        let beyond = ask(temp.path(), ID, Some("bytes=99999999-"));
        assert_eq!(beyond.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    }

    #[test]
    fn only_songs_are_served() {
        let temp = library(SONG);
        for path in ["", "../secret", "0123", &format!("{ID}/aulo.json")] {
            assert_eq!(ask(temp.path(), path, None).status(), StatusCode::FORBIDDEN);
        }
        let missing = "f".repeat(32);
        assert_eq!(
            ask(temp.path(), &missing, None).status(),
            StatusCode::NOT_FOUND
        );
    }

    /// Write a real song as the player gets it: AULO_FLAC=song AULO_OUT=file.
    #[test]
    #[ignore]
    fn live_wraps_a_real_song() {
        let flac = std::env::var("AULO_FLAC").unwrap();
        let mut file = File::open(flac).unwrap();
        let started = std::time::Instant::now();
        let song = Stream::of(&mut file).unwrap();
        println!("indexed in {:?}, {} bytes", started.elapsed(), song.length);
        assert_eq!(song.kind, "audio/mp4");
        let bytes = song.read(&mut file, 0, song.length).unwrap();
        std::fs::write(std::env::var("AULO_OUT").unwrap(), bytes).unwrap();
    }
}

//! LAME, the MP3 encoder, loaded from its own library file in the app.
//!
//! LAME is LGPL: keeping it out of Aulo's program lets a person replace it with their
//! own build. `build.rs` compiles it from `lame/`.

use std::ffi::{c_float, c_int, c_void};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::OnceLock;

use libloading::Library;

const FILE: &str = env!("AULO_LAME_FILE");

type Flags = *mut c_void;
type Set = unsafe extern "C" fn(Flags, c_int) -> c_int;

/// The part of LAME's interface (`lame/include/lame.h`) Aulo uses.
struct Api {
    init: unsafe extern "C" fn() -> Flags,
    set_num_channels: Set,
    set_in_samplerate: Set,
    set_brate: Set,
    set_quality: Set,
    init_params: unsafe extern "C" fn(Flags) -> c_int,
    encode_interleaved: unsafe extern "C" fn(Flags, *const c_float, c_int, *mut u8, c_int) -> c_int,
    encode:
        unsafe extern "C" fn(Flags, *const c_float, *const c_float, c_int, *mut u8, c_int) -> c_int,
    flush: unsafe extern "C" fn(Flags, *mut u8, c_int) -> c_int,
    close: unsafe extern "C" fn(Flags) -> c_int,
    /// Keeps the functions above valid.
    _library: Library,
}

/// Where the library can be: the app's resources (beside the program on Windows and in
/// development, in Contents/Resources on macOS), or the build folder in tests.
fn candidates() -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Some(dir) = std::env::current_exe()
        .ok()
        .as_deref()
        .and_then(Path::parent)
    {
        if cfg!(target_os = "macos") {
            found.push(dir.join("../Resources/lame").join(FILE));
        }
        found.push(dir.join("lame").join(FILE));
    }
    if cfg!(any(test, debug_assertions)) {
        found.push(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("lame/lib")
                .join(FILE),
        );
    }
    found
}

fn load(path: &Path) -> Result<Api, libloading::Error> {
    // SAFETY: the file is LAME, which runs no code of its own on loading, and the types
    // above are those of lame.h.
    unsafe {
        let library = Library::new(path)?;
        Ok(Api {
            init: *library.get(b"lame_init\0")?,
            set_num_channels: *library.get(b"lame_set_num_channels\0")?,
            set_in_samplerate: *library.get(b"lame_set_in_samplerate\0")?,
            set_brate: *library.get(b"lame_set_brate\0")?,
            set_quality: *library.get(b"lame_set_quality\0")?,
            init_params: *library.get(b"lame_init_params\0")?,
            encode_interleaved: *library.get(b"lame_encode_buffer_interleaved_ieee_float\0")?,
            encode: *library.get(b"lame_encode_buffer_ieee_float\0")?,
            flush: *library.get(b"lame_encode_flush_nogap\0")?,
            close: *library.get(b"lame_close\0")?,
            _library: library,
        })
    }
}

fn api() -> Result<&'static Api, String> {
    static API: OnceLock<Result<Api, String>> = OnceLock::new();
    API.get_or_init(|| {
        let path = candidates()
            .into_iter()
            .find(|path| path.is_file())
            .ok_or("the MP3 encoder is missing")?;
        load(&path).map_err(|e| format!("the MP3 encoder couldn't be loaded: {e}"))
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// One MP3 being written.
pub struct Encoder {
    api: &'static Api,
    flags: NonNull<c_void>,
    channels: usize,
}

impl Encoder {
    /// Constant bit rate *kbps*, with LAME's *quality* (0 best and slowest, 9 worst).
    pub fn new(channels: u16, sample_rate: u32, kbps: i32, quality: i32) -> Result<Self, String> {
        if !matches!(channels, 1 | 2) {
            return Err("MP3 holds one or two channels".into());
        }
        let api = api()?;
        // SAFETY: lame_init returns a new encoder or null.
        let flags = NonNull::new(unsafe { (api.init)() }).ok_or("the MP3 encoder didn't start")?;
        // From here on, dropping the encoder closes it.
        let encoder = Self {
            api,
            flags,
            channels: channels.into(),
        };
        let rate = c_int::try_from(sample_rate).map_err(|e| e.to_string())?;
        let flags = flags.as_ptr();
        // SAFETY: flags is the open encoder.
        unsafe {
            checked((api.set_num_channels)(flags, channels.into()))?;
            checked((api.set_in_samplerate)(flags, rate))?;
            checked((api.set_brate)(flags, kbps))?;
            checked((api.set_quality)(flags, quality))?;
            checked((api.init_params)(flags))?;
        }
        Ok(encoder)
    }

    /// Encodes interleaved samples from -1 to 1 into *out*, replacing what it held.
    pub fn encode(&mut self, samples: &[f32], out: &mut Vec<u8>) -> Result<(), String> {
        let frames = samples.len() / self.channels;
        reserve(out, frames);
        let count = c_int::try_from(frames).map_err(|e| e.to_string())?;
        let (flags, room) = (self.flags.as_ptr(), out.len() as c_int);
        // SAFETY: samples holds count frames, and out holds room bytes.
        let written = unsafe {
            if self.channels == 2 {
                let pcm = samples.as_ptr();
                (self.api.encode_interleaved)(flags, pcm, count, out.as_mut_ptr(), room)
            } else {
                let pcm = samples.as_ptr();
                (self.api.encode)(flags, pcm, std::ptr::null(), count, out.as_mut_ptr(), room)
            }
        };
        out.truncate(checked(written)? as usize);
        Ok(())
    }

    /// The last bytes of the file, into *out*, replacing what it held.
    pub fn finish(self, out: &mut Vec<u8>) -> Result<(), String> {
        reserve(out, 0);
        // SAFETY: out holds out.len() bytes.
        let written =
            unsafe { (self.api.flush)(self.flags.as_ptr(), out.as_mut_ptr(), out.len() as c_int) };
        out.truncate(checked(written)? as usize);
        Ok(())
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: the encoder is open, and nothing uses it after this.
        unsafe { (self.api.close)(self.flags.as_ptr()) };
    }
}

/// The most LAME can write for this many frames, from lame.h: 1.25 bytes a frame + 7200.
fn reserve(out: &mut Vec<u8>, frames: usize) {
    out.clear();
    out.resize(frames + frames.div_ceil(4) + 7200, 0);
}

/// LAME reports problems as negative numbers.
fn checked(code: c_int) -> Result<c_int, String> {
    if code < 0 {
        return Err(format!("the MP3 encoder reported error {code}"));
    }
    Ok(code)
}

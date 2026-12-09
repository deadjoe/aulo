//! Content Credentials (C2PA): a signed, tamper-evident note inside each saved
//! file saying it is AI-generated music made with Aulo. Verification tools such as
//! contentcredentials.org can read it; platforms use it to label AI content.
//!
//! The signing certificate comes from the build when one is provided
//! (AULO_C2PA_CERT_PEM and AULO_C2PA_KEY_PEM, a chain and a PKCS#8 key). Otherwise
//! each computer makes its own the first time, kept in Aulo's data folder. Either way
//! nothing leaves the computer: signing needs no network.
//!
//! FLAC has no place for Content Credentials; its files carry the text disclosure only.
use std::{
    io::Cursor,
    path::{Path, PathBuf},
};

/// IPTC's term for media a trained model made, which C2PA uses.
#[cfg(test)]
const AI_SOURCE_TYPE: &str =
    "http://cv.iptc.org/newscodes/digitalsourcetype/trainedAlgorithmicMedia";

/// The C2PA format name for a file, or None when the format can't carry credentials.
pub fn format_of(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "mp3" => Some("audio/mpeg"),
        "m4a" => Some("audio/mp4"),
        "wav" => Some("audio/wav"),
        "mp4" => Some("video/mp4"),
        _ => None,
    }
}

const CERT_FILE: &str = "signer-chain.pem";
const KEY_FILE: &str = "signer-key.pem";

/// This computer's own signing certificate, made once: a small private root and a
/// signer certificate it issues, as C2PA expects.
fn local_credentials(dir: &Path) -> Result<(Vec<u8>, Vec<u8>), String> {
    let (cert, key) = (dir.join(CERT_FILE), dir.join(KEY_FILE));
    if let (Ok(c), Ok(k)) = (std::fs::read(&cert), std::fs::read(&key)) {
        return Ok((c, k));
    }
    let (chain, private) = make_credentials().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    write_private(&key, private.as_bytes())?;
    replace_file(&cert, chain.as_bytes())?;
    Ok((chain.into_bytes(), private.into_bytes()))
}

/// Write a whole file safely: into a temporary file beside it, then swapped in.
fn replace_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let folder = path.parent().ok_or("no folder")?;
    let mut tmp = tempfile::NamedTempFile::new_in(folder).map_err(|e| e.to_string())?;
    tmp.write_all(bytes).map_err(|e| e.to_string())?;
    tmp.as_file().sync_all().map_err(|e| e.to_string())?;
    tmp.persist(path).map_err(|e| e.error.to_string())?;
    Ok(())
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    replace_file(path, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn this_year() -> i32 {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    1970 + (seconds / 31_556_952) as i32
}

/// A root and a signer certificate (PEM chain, signer first) and the signer's key.
fn make_credentials() -> Result<(String, String), rcgen::Error> {
    use rcgen::{
        BasicConstraints, CertificateParams, DistinguishedName, DnType, ExtendedKeyUsagePurpose,
        IsCa, Issuer, KeyPair, KeyUsagePurpose, PKCS_ECDSA_P256_SHA256,
    };
    let year = this_year();
    let name = |common: &str| {
        let mut dn = DistinguishedName::new();
        dn.push(DnType::CommonName, common);
        dn.push(DnType::OrganizationName, "Aulo");
        dn
    };
    let root_key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)?;
    let mut root = CertificateParams::new(Vec::<String>::new())?;
    root.distinguished_name = name("Aulo Content Credentials");
    root.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    root.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    root.not_before = rcgen::date_time_ymd(year - 1, 1, 1);
    root.not_after = rcgen::date_time_ymd(year + 40, 1, 1);
    let root_cert = root.self_signed(&root_key)?;

    let signer_key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)?;
    let mut signer = CertificateParams::new(Vec::<String>::new())?;
    signer.distinguished_name = name("Aulo");
    signer.is_ca = IsCa::ExplicitNoCa;
    signer.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    // id-kp-documentSigning, the purpose C2PA signers carry.
    signer.extended_key_usages = vec![ExtendedKeyUsagePurpose::Other(vec![
        1, 3, 6, 1, 5, 5, 7, 3, 36,
    ])];
    signer.use_authority_key_identifier_extension = true;
    signer.not_before = rcgen::date_time_ymd(year - 1, 1, 1);
    signer.not_after = rcgen::date_time_ymd(year + 30, 1, 1);
    let issuer = Issuer::new(root, root_key);
    let signer_cert = signer.signed_by(&signer_key, &issuer)?;
    Ok((
        format!("{}{}", signer_cert.pem(), root_cert.pem()),
        signer_key.serialize_pem(),
    ))
}

fn credentials(dir: &Path) -> Result<(Vec<u8>, Vec<u8>), String> {
    match (
        option_env!("AULO_C2PA_CERT_PEM"),
        option_env!("AULO_C2PA_KEY_PEM"),
    ) {
        (Some(cert), Some(key)) if !cert.is_empty() && !key.is_empty() => {
            Ok((cert.as_bytes().to_vec(), key.as_bytes().to_vec()))
        }
        _ => local_credentials(dir),
    }
}

fn manifest(title: &str, format: &str) -> String {
    serde_json::json!({
        "title": title,
        "format": format,
        "claim_generator_info": [{
            "name": "Aulo",
            "version": env!("CARGO_PKG_VERSION"),
        }],
    })
    .to_string()
}

/// Sign `bytes` (a whole file of `format`) and answer the signed file.
pub fn sign_bytes(
    bytes: &[u8],
    format: &str,
    title: &str,
    credentials_dir: &Path,
) -> Result<Vec<u8>, String> {
    use c2pa::{Builder, BuilderIntent, Context, DigitalSourceType};
    let (cert, key) = credentials(credentials_dir)?;
    let signer = c2pa::create_signer::from_keys(&cert, &key, c2pa::SigningAlg::Es256, None)
        .map_err(|e| e.to_string())?;
    let context = Context::new().into_shared();
    let mut builder = Builder::from_shared_context(&context)
        .with_definition(manifest(title, format))
        .map_err(|e| e.to_string())?;
    builder.set_intent(BuilderIntent::Create(
        DigitalSourceType::TrainedAlgorithmicMedia,
    ));
    let mut out = Cursor::new(Vec::with_capacity(bytes.len() + 16 * 1024));
    builder
        .sign(signer.as_ref(), format, &mut Cursor::new(bytes), &mut out)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// Add Content Credentials to a saved file in place, when its format can carry them.
/// A file that can't be signed is left exactly as it was.
pub fn sign_file(path: &Path, title: &str, credentials_dir: &Path) -> Result<(), String> {
    let Some(format) = format_of(path) else {
        return Ok(());
    };
    // A signing library must never take the app down over an unusual file.
    std::panic::catch_unwind(|| {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let signed = sign_bytes(&bytes, format, title, credentials_dir)?;
        replace_file(path, &signed)
    })
    .unwrap_or_else(|_| Err("the file could not be signed".into()))
}

/// Where this computer keeps its signing certificate.
pub fn credentials_dir(app: &tauri::AppHandle) -> Option<PathBuf> {
    use tauri::Manager;
    app.path()
        .app_local_data_dir()
        .ok()
        .map(|d| d.join("content-credentials"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(bytes: &[u8], format: &str) -> c2pa::Reader {
        let context = c2pa::Context::new().into_shared();
        c2pa::Reader::from_shared_context(&context)
            .with_stream(format, Cursor::new(bytes))
            .unwrap()
    }

    fn mp3() -> Vec<u8> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.mp3");
        let samples = (0..48_000)
            .flat_map(|i| {
                let v = (i as f32 * 0.05).sin() * 0.3;
                [v, v]
            })
            .collect();
        let pcm = crate::audio::Pcm {
            sample_rate: 48_000,
            channels: 2,
            samples,
        };
        crate::audio::write_mp3(&pcm, &path).unwrap();
        std::fs::read(path).unwrap()
    }

    #[test]
    fn knows_which_files_can_carry_credentials() {
        assert_eq!(format_of(Path::new("a/Song.MP3")), Some("audio/mpeg"));
        assert_eq!(format_of(Path::new("Song.m4a")), Some("audio/mp4"));
        assert_eq!(format_of(Path::new("Song.wav")), Some("audio/wav"));
        assert_eq!(format_of(Path::new("Song.mp4")), Some("video/mp4"));
        assert_eq!(format_of(Path::new("Song.flac")), None);
        assert_eq!(format_of(Path::new("Song")), None);
    }

    #[test]
    fn signs_a_song_as_ai_generated_and_keeps_its_certificate() {
        let dir = tempfile::tempdir().unwrap();
        let signed = sign_bytes(&mp3(), "audio/mpeg", "Night Drive 夜路", dir.path()).unwrap();
        let reader = read(&signed, "audio/mpeg");
        // Valid and intact; only the signer is unknown to the verifier's trust list.
        assert_ne!(
            reader.validation_state(),
            c2pa::validation_results::ValidationState::Invalid
        );
        let codes: Vec<String> = reader
            .validation_status()
            .unwrap_or_default()
            .iter()
            .map(|s| s.code().to_string())
            .collect();
        assert!(
            codes.iter().all(|c| c == "signingCredential.untrusted"),
            "{codes:?}"
        );
        let manifest = reader.active_manifest().unwrap();
        assert_eq!(manifest.title(), Some("Night Drive 夜路"));
        let json = reader.json();
        assert!(json.contains(AI_SOURCE_TYPE), "{json}");
        assert!(json.contains("c2pa.created"));
        // The certificate is made once and reused.
        let first = std::fs::read(dir.path().join(CERT_FILE)).unwrap();
        sign_bytes(&mp3(), "audio/mpeg", "Again", dir.path()).unwrap();
        assert_eq!(std::fs::read(dir.path().join(CERT_FILE)).unwrap(), first);
    }

    #[test]
    fn tampering_is_detected() {
        let dir = tempfile::tempdir().unwrap();
        let mut signed = sign_bytes(&mp3(), "audio/mpeg", "Song", dir.path()).unwrap();
        let last = signed.len() - 100;
        signed[last] ^= 0xff;
        let reader = read(&signed, "audio/mpeg");
        assert_eq!(
            reader.validation_state(),
            c2pa::validation_results::ValidationState::Invalid
        );
    }

    #[test]
    fn flac_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Song.flac");
        std::fs::write(&path, b"fLaC not really").unwrap();
        sign_file(&path, "Song", dir.path()).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"fLaC not really");
        assert!(!dir.path().join(CERT_FILE).exists());
    }

    /// Tags first, credentials last: both must survive, and the file must stay valid.
    #[test]
    fn tagged_wav_files_are_signed_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Song.wav");
        let pcm = crate::audio::Pcm {
            sample_rate: 44_100,
            channels: 2,
            samples: vec![0.1; 44_100 * 2],
        };
        crate::audio::write_wav(&pcm, &path).unwrap();
        let tags = crate::audio::Tags {
            title: "Song".into(),
            cover: None,
            credentials: Some(dir.path().join("cc")),
        };
        crate::audio::write_tags(&path, &tags).unwrap();
        sign_file(&path, "Song", tags.credentials.as_ref().unwrap()).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let reader = read(&bytes, "audio/wav");
        assert_ne!(
            reader.validation_state(),
            c2pa::validation_results::ValidationState::Invalid
        );
        assert!(reader.json().contains(AI_SOURCE_TYPE));
        let wav = hound::WavReader::open(&path).unwrap();
        assert_eq!(wav.duration(), 44_100);
    }

    #[test]
    fn song_videos_are_signed() {
        use crate::video::mp4;
        let video = mp4::VideoTrack {
            width: 64,
            height: 64,
            fps: 30,
            avcc: vec![
                1, 0x64, 0, 0x1f, 0xff, 0xe1, 0, 4, 0x67, 0x64, 0, 0x1f, 1, 0, 2, 0x68, 0xee,
            ],
            samples: (0..60)
                .map(|i| mp4::VideoSample {
                    offset: i * 16,
                    size: 16,
                    frame: i as i64,
                    key: i % 30 == 0,
                })
                .collect(),
        };
        let audio = mp4::AudioTrack {
            sample_rate: 44_100,
            channels: 2,
            bitrate: 320_000,
            frames: vec![vec![0x21, 0x10, 0x04]; 87],
        };
        let mut movie = Vec::new();
        mp4::write(
            &mut movie,
            &video,
            &mut Cursor::new(vec![0u8; 60 * 16]),
            &audio,
            &mp4::Tags {
                title: "Song",
                tool: "Made with Aulo",
                comment: crate::audio::DISCLOSURE,
                cover: None,
            },
        )
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let signed = sign_bytes(&movie, "video/mp4", "Song", dir.path()).unwrap();
        let reader = read(&signed, "video/mp4");
        assert_ne!(
            reader.validation_state(),
            c2pa::validation_results::ValidationState::Invalid
        );
        assert!(reader.json().contains(AI_SOURCE_TYPE));
    }
}

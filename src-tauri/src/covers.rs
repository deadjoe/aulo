//! Song covers on disk. The interface draws each cover with the graphics card
//! (src/lib/covers) and hands Aulo the picture together with its "recipe": the style,
//! variant, palette and seed it was drawn from. Aulo keeps both in the song's folder,
//! so a cover never changes by itself and downloads can carry it without redrawing.
//!
//! Pictures are named by revision (`cover-3.jpg`, `cover-3-sm.jpg`): a new cover gets a
//! new name, so nothing that showed the old one keeps a stale copy.

use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

/// What a song's cover is made of; mirrors `CoverRecipe` in src/lib/covers/recipe.ts.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CoverRecipe {
    pub version: u32,
    pub style: String,
    pub variant: u8,
    pub palette: String,
    pub seed: f32,
    pub energy: f32,
    pub brightness: f32,
    pub tempo: f32,
    /// Which saved picture is current; Aulo assigns it when the picture is saved.
    #[serde(default)]
    pub rev: u32,
}

/// The largest saved cover and thumbnail Aulo accepts.
pub const MAX_COVER_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_THUMB_BYTES: usize = 512 * 1024;

fn plain_name(name: &str) -> bool {
    (1..=24).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_lowercase())
}

impl CoverRecipe {
    /// Recipes come from the interface: only plain names and sensible numbers are kept.
    pub fn valid(&self) -> bool {
        let unit = |v: f32| v.is_finite() && (0.0..=1.0).contains(&v);
        plain_name(&self.style)
            && plain_name(&self.palette)
            && self.variant < 8
            && (1..1000).contains(&self.version)
            && self.seed.is_finite()
            && (0.0..=1000.0).contains(&self.seed)
            && unit(self.energy)
            && unit(self.brightness)
            && self.tempo.is_finite()
            && (20.0..=300.0).contains(&self.tempo)
    }
}

pub fn is_jpeg(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF])
}

pub fn cover_name(rev: u32, small: bool) -> String {
    if small {
        format!("cover-{rev}-sm.jpg")
    } else {
        format!("cover-{rev}.jpg")
    }
}

fn write_atomic(folder: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    let mut tmp = tempfile::NamedTempFile::new_in(folder).map_err(|e| e.to_string())?;
    tmp.write_all(bytes).map_err(|e| e.to_string())?;
    tmp.as_file().sync_all().map_err(|e| e.to_string())?;
    tmp.persist(folder.join(name))
        .map_err(|e| e.error.to_string())?;
    Ok(())
}

/// Save a cover picture and its thumbnail as revision `rev`.
pub fn store(folder: &Path, rev: u32, image: &[u8], thumb: &[u8]) -> Result<(), String> {
    if !is_jpeg(image) || !is_jpeg(thumb) {
        return Err("not a JPEG picture".into());
    }
    if image.len() > MAX_COVER_BYTES || thumb.len() > MAX_THUMB_BYTES {
        return Err("picture too large".into());
    }
    write_atomic(folder, &cover_name(rev, false), image)?;
    if let Err(e) = write_atomic(folder, &cover_name(rev, true), thumb) {
        let _ = fs::remove_file(folder.join(cover_name(rev, false)));
        return Err(e);
    }
    Ok(())
}

/// Remove every saved cover picture except revision `keep` (None removes all).
pub fn remove_others(folder: &Path, keep: Option<u32>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let kept = keep.map(|rev| [cover_name(rev, false), cover_name(rev, true)]);
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let ours = name.starts_with("cover-") && name.ends_with(".jpg");
        if ours && !kept.as_ref().is_some_and(|k| k.contains(&name)) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The saved cover picture of a song, if it has one.
pub fn saved_picture(folder: &Path, recipe: Option<&CoverRecipe>) -> Option<Vec<u8>> {
    let recipe = recipe.filter(|r| r.rev > 0)?;
    let path: PathBuf = folder.join(cover_name(recipe.rev, false));
    fs::read(path)
        .ok()
        .filter(|b| is_jpeg(b) && b.len() <= MAX_COVER_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe() -> CoverRecipe {
        CoverRecipe {
            version: 1,
            style: "horizon".into(),
            variant: 2,
            palette: "ember".into(),
            seed: 42.5,
            energy: 0.4,
            brightness: 0.7,
            tempo: 96.0,
            rev: 0,
        }
    }

    const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];

    #[test]
    fn only_plain_recipes_are_accepted() {
        assert!(recipe().valid());
        let bad = [
            CoverRecipe {
                style: "../x".into(),
                ..recipe()
            },
            CoverRecipe {
                palette: "".into(),
                ..recipe()
            },
            CoverRecipe {
                variant: 9,
                ..recipe()
            },
            CoverRecipe {
                energy: f32::NAN,
                ..recipe()
            },
            CoverRecipe {
                brightness: 1.5,
                ..recipe()
            },
            CoverRecipe {
                tempo: 0.0,
                ..recipe()
            },
            CoverRecipe {
                version: 0,
                ..recipe()
            },
        ];
        for r in bad {
            assert!(!r.valid(), "{r:?}");
        }
    }

    #[test]
    fn recipes_round_trip_in_camel_case_and_old_ones_default_their_revision() {
        let json = serde_json::to_value(recipe()).unwrap();
        assert_eq!(json["style"], "horizon");
        assert!(json.get("rev").is_some());
        let mut value = json.clone();
        value.as_object_mut().unwrap().remove("rev");
        let back: CoverRecipe = serde_json::from_value(value).unwrap();
        assert_eq!(back, recipe());
    }

    #[test]
    fn pictures_are_stored_by_revision_and_old_ones_removed() {
        let dir = tempfile::tempdir().unwrap();
        store(dir.path(), 1, JPEG, JPEG).unwrap();
        store(dir.path(), 2, JPEG, JPEG).unwrap();
        fs::write(dir.path().join("audio.flac"), b"x").unwrap();
        remove_others(dir.path(), Some(2));
        let mut names: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["audio.flac", "cover-2-sm.jpg", "cover-2.jpg"]);
        let saved = CoverRecipe { rev: 2, ..recipe() };
        assert_eq!(saved_picture(dir.path(), Some(&saved)).unwrap(), JPEG);
        assert!(saved_picture(dir.path(), Some(&recipe())).is_none());
        assert!(saved_picture(dir.path(), None).is_none());
    }

    #[test]
    fn only_jpeg_pictures_of_a_sensible_size_are_stored() {
        let dir = tempfile::tempdir().unwrap();
        assert!(store(dir.path(), 1, b"\x89PNG\r\n\x1a\n", JPEG).is_err());
        assert!(store(dir.path(), 1, JPEG, b"GIF89a").is_err());
        let mut huge = JPEG.to_vec();
        huge.resize(MAX_COVER_BYTES + 1, 0);
        assert!(store(dir.path(), 1, &huge, JPEG).is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}

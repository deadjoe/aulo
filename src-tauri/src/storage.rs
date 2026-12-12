//! Never interpret a read or schema failure as permission to start a new file.
use serde::{de::DeserializeOwned, Serialize};
use std::{fs, io::ErrorKind, path::Path};

pub fn read<T: DeserializeOwned + Default>(path: &Path) -> Result<T, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound && !path.is_symlink() => return Ok(T::default()),
        Err(_) => {
            return Err(
                "Aulo couldn’t read your saved data. Check folder access and reopen Aulo.".into(),
            )
        }
    };
    let invalid = "Aulo couldn’t read your saved data. The original was kept. Restore a backup and reopen Aulo.";
    let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| invalid)?;
    if !value.is_object() {
        return Err(invalid.into());
    }
    if let Some(format) = value.get("format") {
        if format.as_u64() != Some(u64::from(crate::FormatVersion::CURRENT.0)) {
            return Err(
                "This data uses a different format. Open it in a compatible version of Aulo."
                    .into(),
            );
        }
    }
    serde_json::from_slice(&bytes).map_err(|_| invalid.into())
}

pub fn save<T: Serialize + DeserializeOwned + Default>(
    path: &Path,
    data: &T,
) -> Result<(), String> {
    // Check again even when the caller has a cached copy.
    read::<T>(path)?;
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

use super::*;
use std::cell::RefCell;

fn file(name: &str, bytes: &[u8]) -> EngineFile {
    EngineFile {
        name: name.into(),
        bytes: bytes.len() as u64,
        sha256: hex(&Sha256::digest(bytes)),
    }
}

fn list(files: &[(&str, &[u8])]) -> List {
    List {
        schema_version: 1,
        version: "test".into(),
        files: files.iter().map(|(n, b)| file(n, b)).collect(),
    }
}

struct Folders {
    _root: tempfile::TempDir,
    dir: PathBuf,
    staging: PathBuf,
    record: PathBuf,
}

fn folders() -> Folders {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("install/engine/yue2cpp");
    let staging = root.path().join("data/updates/engine");
    let record = root.path().join("data/engine-files.json");
    fs::create_dir_all(&dir).unwrap();
    fs::create_dir_all(record.parent().unwrap()).unwrap();
    Folders {
        _root: root,
        dir,
        staging,
        record,
    }
}

/// A download that serves these contents by SHA-256 and counts what it served.
struct Server {
    contents: HashMap<String, Vec<u8>>,
    served: RefCell<Vec<String>>,
}

impl Server {
    fn new(files: &[&[u8]]) -> Self {
        Self {
            contents: files
                .iter()
                .map(|b| (hex(&Sha256::digest(b)), b.to_vec()))
                .collect(),
            served: RefCell::new(Vec::new()),
        }
    }
    fn fetch(&self, file: &EngineFile, target: &Path) -> Result<(), String> {
        self.served.borrow_mut().push(file.name.clone());
        let bytes = self.contents.get(&file.sha256).ok_or("offline")?;
        fs::write(target, bytes).map_err(|e| e.to_string())
    }
    fn served(&self) -> Vec<String> {
        self.served.borrow().clone()
    }
}

#[test]
fn a_fresh_install_is_checked_once_and_then_trusted_by_its_record() {
    let f = folders();
    let wanted = list(&[("ggml.dll", b"ggml"), ("yue-synth.exe", b"synth")]);
    fs::write(f.dir.join("ggml.dll"), b"ggml").unwrap();
    fs::write(f.dir.join("yue-synth.exe"), b"synth").unwrap();
    let server = Server::new(&[]);
    place(&f.dir, &wanted, &f.staging, &f.record, &|a, b| {
        server.fetch(a, b)
    })
    .unwrap();
    assert!(server.served().is_empty());
    assert!(f.record.is_file());
    let record = read_record(&f.record);
    assert_eq!(unchanged(&f.dir, &wanted, &record).len(), 2);
}

#[test]
fn an_update_moves_in_its_staged_files_and_removes_what_it_no_longer_lists() {
    let f = folders();
    let old = list(&[
        ("cublas.dll", b"cuda"),
        ("ggml-cuda.dll", b"old backend"),
        ("gone.dll", b"x"),
    ]);
    for (name, bytes) in [
        ("cublas.dll", &b"cuda"[..]),
        ("ggml-cuda.dll", b"old backend"),
        ("gone.dll", b"x"),
    ] {
        fs::write(f.dir.join(name), bytes).unwrap();
    }
    let none = Server::new(&[]);
    place(&f.dir, &old, &f.staging, &f.record, &|a, b| {
        none.fetch(a, b)
    })
    .unwrap();

    // The running (old) Aulo downloads only what the new version changed.
    let new = list(&[("cublas.dll", b"cuda"), ("ggml-cuda.dll", b"new backend")]);
    let server = Server::new(&[b"new backend"]);
    prefetch(&f.dir, Some(&old), &f.record, &new, &f.staging, &|a, b| {
        server.fetch(a, b)
    })
    .unwrap();
    assert_eq!(server.served(), ["ggml-cuda.dll"]);
    // Looking again finds nothing more to download.
    assert!(missing(&f.dir, Some(&old), &f.record, &new, &f.staging).is_empty());

    // The new version starts, offline: everything it needs is already here.
    let offline = Server::new(&[]);
    place(&f.dir, &new, &f.staging, &f.record, &|a, b| {
        offline.fetch(a, b)
    })
    .unwrap();
    assert!(offline.served().is_empty());
    assert_eq!(
        fs::read(f.dir.join("ggml-cuda.dll")).unwrap(),
        b"new backend"
    );
    assert_eq!(fs::read(f.dir.join("cublas.dll")).unwrap(), b"cuda");
    assert!(!f.dir.join("gone.dll").exists());
    assert_eq!(fs::read_dir(&f.staging).unwrap().count(), 0);
}

#[test]
fn a_missing_or_damaged_file_is_downloaded_again() {
    let f = folders();
    let wanted = list(&[("a.dll", b"aaaa"), ("b.dll", b"bbbb")]);
    fs::write(f.dir.join("a.dll"), b"aaaa").unwrap();
    fs::write(f.dir.join("b.dll"), b"bbbb").unwrap();
    let none = Server::new(&[]);
    place(&f.dir, &wanted, &f.staging, &f.record, &|a, b| {
        none.fetch(a, b)
    })
    .unwrap();
    fs::remove_file(f.dir.join("a.dll")).unwrap();
    // Same size; a file system with coarse times may even keep the same time, so move it on
    // as any later write would.
    fs::write(f.dir.join("b.dll"), b"bbbX").unwrap();
    let modified = fs::metadata(f.dir.join("b.dll"))
        .unwrap()
        .modified()
        .unwrap();
    fs::File::options()
        .write(true)
        .open(f.dir.join("b.dll"))
        .unwrap()
        .set_modified(modified + std::time::Duration::from_secs(2))
        .unwrap();
    let server = Server::new(&[b"aaaa", b"bbbb"]);
    place(&f.dir, &wanted, &f.staging, &f.record, &|a, b| {
        server.fetch(a, b)
    })
    .unwrap();
    assert_eq!(server.served(), ["a.dll", "b.dll"]);
    assert_eq!(fs::read(f.dir.join("b.dll")).unwrap(), b"bbbb");
}

#[test]
fn nothing_is_claimed_ready_when_a_file_cannot_be_had() {
    let f = folders();
    let wanted = list(&[("a.dll", b"aaaa")]);
    let offline = Server::new(&[]);
    assert!(
        place(&f.dir, &wanted, &f.staging, &f.record, &|a, b| offline
            .fetch(a, b))
        .is_err()
    );
    assert!(!f.record.exists());
    // A download that brings the wrong bytes is thrown away, not moved in.
    let liar =
        |_: &EngineFile, target: &Path| fs::write(target, b"evil").map_err(|e| e.to_string());
    assert!(place(&f.dir, &wanted, &f.staging, &f.record, &liar).is_err());
    assert!(!f.dir.join("a.dll").exists());
    assert!(!f.staging.join(&wanted.files[0].sha256).exists());
}

#[test]
fn staging_keeps_only_what_the_coming_version_needs() {
    let f = folders();
    fs::create_dir_all(&f.staging).unwrap();
    let stale = hex(&Sha256::digest(b"stale"));
    fs::write(f.staging.join(&stale), b"stale").unwrap();
    fs::write(f.staging.join(format!("{stale}.partial")), b"st").unwrap();
    let wanted = list(&[("a.dll", b"aaaa")]);
    let server = Server::new(&[b"aaaa"]);
    prefetch(&f.dir, None, &f.record, &wanted, &f.staging, &|a, b| {
        server.fetch(a, b)
    })
    .unwrap();
    let left: Vec<_> = fs::read_dir(&f.staging)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, [wanted.files[0].sha256.clone()]);
}

#[test]
fn the_list_names_only_plain_files_with_real_hashes() {
    let good = list(&[("ggml-cuda.dll", b"x"), ("yue-synth.exe", b"y")]);
    assert!(good.validate().is_ok());
    for name in [
        "",
        "..",
        ".hidden",
        "../evil.dll",
        "sub/evil.dll",
        "C:evil.dll",
        "a\\b.dll",
    ] {
        let mut bad = good.clone();
        bad.files[0].name = name.into();
        assert!(bad.validate().is_err(), "{name}");
    }
    let mut bad = good.clone();
    bad.files[0].sha256 = "ABC".into();
    assert!(bad.validate().is_err());
    let mut twice = good.clone();
    twice.files[1].name = "GGML-CUDA.dll".into();
    assert!(twice.validate().is_err());
    let empty = List {
        files: vec![],
        ..good
    };
    assert!(empty.validate().is_err());
}

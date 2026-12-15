use std::path::{Path, PathBuf};
use std::process::Command;

/// One line of `git` output, or nothing when git or the repository is not there (a
/// source archive, for example).
fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Records which commit Aulo is built from, so the About panels and problem reports
/// can name it: `AULO_COMMIT` (short hash, may be empty), `AULO_MODIFIED` (uncommitted
/// changes to tracked files) and `AULO_RELEASE` (the commit carries this version's tag).
fn record_build() {
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let commit = git(&["rev-parse", "--short=7", "HEAD"]).unwrap_or_default();
    let modified = git(&["status", "--porcelain", "--untracked-files=no"])
        .is_some_and(|changes| !changes.is_empty());
    let tag = format!("v{version}");
    let tagged = git(&["tag", "--points-at", "HEAD"])
        .is_some_and(|tags| tags.lines().any(|t| t == tag))
        || std::env::var("GITHUB_REF").is_ok_and(|r| r == format!("refs/tags/{tag}"));
    println!("cargo:rustc-env=AULO_COMMIT={commit}");
    println!("cargo:rustc-env=AULO_MODIFIED={modified}");
    println!("cargo:rustc-env=AULO_RELEASE={}", tagged && !modified);

    // Build again when the commit or the tags change. Uncommitted edits are noticed on
    // the next such change; release builds come from a fresh checkout anyway.
    println!("cargo:rerun-if-env-changed=GITHUB_REF");
    if let Some(dir) = git(&["rev-parse", "--absolute-git-dir"]) {
        let dir = Path::new(&dir);
        let mut watched = vec![
            dir.join("HEAD"),
            dir.join("packed-refs"),
            dir.join("refs/tags"),
        ];
        if let Some(branch) = git(&["symbolic-ref", "-q", "HEAD"]) {
            watched.push(dir.join(branch));
        }
        for path in watched.into_iter().filter(|p| p.exists()) {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
}

/// Compiles LAME (LGPL) into a library of its own, `lame/lib/`, which the app ships as a
/// resource and `src/lame.rs` loads, so that a person can replace it.
fn build_lame() {
    let target = std::env::var("TARGET").unwrap();
    let (windows, apple) = (target.contains("windows"), target.contains("apple"));
    let file = match (windows, apple) {
        (true, _) => "mp3lame.dll",
        (_, true) => "libmp3lame.dylib",
        _ => "libmp3lame.so",
    };
    println!("cargo:rustc-env=AULO_LAME_FILE={file}");
    for watched in ["lame/libmp3lame", "lame/include", "lame/config.h"] {
        println!("cargo:rerun-if-changed={watched}");
    }

    let mut sources: Vec<PathBuf> = std::fs::read_dir("lame/libmp3lame")
        .expect("lame/libmp3lame")
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "c"))
        .collect();
    sources.sort();
    let mut build = cc::Build::new();
    build
        .files(sources)
        .include("lame")
        .include("lame/include")
        .include("lame/libmp3lame")
        .define("HAVE_CONFIG_H", None)
        // An encoder is slow without optimization, in development too.
        .opt_level(3)
        // Debug information names build times, so no two builds would be the same.
        .debug(false)
        .pic(true)
        .static_crt(true)
        .warnings(false);
    if target.starts_with("x86_64") {
        build
            .file("lame/libmp3lame/vector/xmm_quantize_sub.c")
            .define("MIN_ARCH_SSE", None);
    }
    let objects = build.compile_intermediates();
    let built = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join(file);
    let mut link = if windows {
        let mut link = cc::windows_registry::find(&target, "link.exe").expect("MSVC's link.exe");
        // LAME's own list of exports, without its decoder, which Aulo doesn't build.
        let exports: String = std::fs::read_to_string("lame/include/lame.def")
            .expect("lame.def")
            .lines()
            .filter(|l| {
                !["LIBRARY", "hip_", "lame_decode"]
                    .iter()
                    .any(|s| l.starts_with(s))
            })
            .map(|l| format!("{l}\n"))
            .collect();
        let definitions = built.with_extension("def");
        std::fs::write(&definitions, exports).unwrap();
        link.args(["/NOLOGO", "/DLL", "/Brepro"])
            .arg(format!("/DEF:{}", definitions.display()))
            .arg(format!("/OUT:{}", built.display()));
        link
    } else {
        let mut link = build.get_compiler().to_command();
        if apple {
            link.args(["-dynamiclib", "-install_name", "@rpath/libmp3lame.dylib"]);
        } else {
            link.arg("-shared");
        }
        link.arg("-lm").arg("-o").arg(&built);
        link
    };
    let status = link.args(objects).status().expect("the linker starts");
    assert!(status.success(), "LAME couldn't be linked");

    // Left alone when nothing changed: Cargo builds again when a resource is newer.
    let shipped = Path::new("lame/lib").join(file);
    let new = std::fs::read(&built).unwrap();
    if std::fs::read(&shipped).ok().as_ref() != Some(&new) {
        std::fs::create_dir_all("lame/lib").unwrap();
        std::fs::write(&shipped, new).unwrap();
    }
}

fn main() {
    record_build();
    // Before tauri_build, which copies the app's resources.
    build_lame();
    tauri_build::build()
}

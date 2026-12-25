#!/usr/bin/env python3
"""Build the music engine that ships inside Aulo.

The result is a self-contained, relocatable directory: a standalone CPython with
YuE2, YUE2 // GROOVE and PyTorch installed, without the web UI, test tools or
anything else inference does not use. Tauri bundles it as an app resource, so a
person who installs Aulo never installs or configures Python.

Usage: python3 scripts/build_engine.py [--out src-tauri/engine]
Requires uv (https://docs.astral.sh/uv/) and network access while building.
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PYTHON = "3.12.13"
GROOVE = "git+https://github.com/deadjoe/yue2_groove@v1.0.24"
# 0.1.6 as relicensed under Apache-2.0. Its runtime files are those of the yue2-v0.1.6 tag,
# which is still under CC BY-NC 4.0.
YUE2 = "git+https://github.com/multimodal-art-projection/YuE@fbd00cca9aaaa2c0601b65b992921367642b8d5e"
GROOVE_VERSION = "1.0.24"
YUE2_VERSION = "0.1.6"

# GROOVE's validated replacements (its overrides/*.txt). macOS needs Torch 2.14.1
# for the MPS attention fix. Transformers 5.24.1 replaces YuE2's 4.57.6 pin (the last
# 4.x, whose advisories are fixed only in 5.x) and accelerate, which YuE2 declares but
# never imports, is left out, as in GROOVE's overrides (deadjoe/yue2_groove#21).
NEVER = "; sys_platform == 'never'"
# YuE2's requirements the Windows engine does without, and the packages that would ship
# with them; check_engine.py fails if one of these turns up in a Windows engine.
WINDOWS_LEAVES_OUT_REQUIREMENTS = ("torch", "transformers", "huggingface-hub", "safetensors",
                                   "accelerate")
WINDOWS_LEAVES_OUT = ("torch", "transformers", "huggingface_hub", "safetensors", "tokenizers",
                      "sympy", "networkx", "gguf")
OVERRIDES = {
    "darwin": ["torch==2.14.1", "transformers==5.24.1", "huggingface-hub==1.33.0",
               f"accelerate{NEVER}", "soundfile==0.14.0", "safetensors==0.8.0"],
    # Windows runs only the GGUF engine: yue2.cpp samples and decodes with its own CUDA,
    # and GROOVE records the run without PyTorch (from 1.0.24, adapter.TextPlan). So the
    # model stack YuE2 declares is left out there; what stays is its tokenizer (tiktoken),
    # numpy and soundfile.
    "other": [f"{name}{NEVER}" for name in WINDOWS_LEAVES_OUT_REQUIREMENTS]
             + ["soundfile==0.14.0"],
}
# Small, pure-Python: the GGUF engine converts checkpoints with it (macOS only: Windows
# downloads ready-made GGUF files and has no PyTorch to convert with).
EXTRAS = {"darwin": ["gguf>=0.10"], "other": []}
# Every package above, resolved and hashed per platform (scripts/lock_engine.py).
LOCKS = ROOT / "scripts" / "engine-locks"

# GROOVE's GGUF engine runs yue2.cpp, built at the commit GROOVE pins and attached to its
# releases. Every Mac and Windows PC uses it. The name is an upstream commit and the set of
# GROOVE's patches on it (engine/yue2cpp there). Each GROOVE release builds it again, so each
# platform's files stay those of the release that last changed its package, tested on real
# computers; describe() checks that the installed GROOVE still wants this version. Windows
# takes 1.0.23's package, which brings the Visual C++ runtime its programs load.
YUE2CPP_VERSION = "dda3571-g1"
YUE2CPP_DOWNLOADS = "https://github.com/deadjoe/yue2_groove/releases/download"
YUE2CPP_ASSETS = {
    "darwin": ("v1.0.21", f"yue2cpp-{YUE2CPP_VERSION}-macos-arm64-metal.tar.gz",
               "1abe32bd9b8d721bc7ec2a2198dcc1fd2442fba6e7fea3276063e2c95c8b3c16"),
    "win32": ("v1.0.23", f"yue2cpp-{YUE2CPP_VERSION}-windows-x64.zip",
              "1722070d83f6947b4f83869979ededce66720d479ecec71583e47942c73b8853"),
}
# What GROOVE's engine runs; the release's server and transcription tools are left out.
YUE2CPP_UNUSED = ("yue-server", "yue-transcribe", "mp3-codec")
# Aulo runs CUDA only on Windows (plan.rs accepts NVIDIA cards of compute capability 7.5+),
# so yue2.cpp's Vulkan backend (41 MB) is never used. Its backends load as plugins, so
# leaving one out is the same as a computer it does not apply to.
YUE2CPP_UNUSED_LIBRARIES = {"win32": ("ggml-vulkan.dll",)}

# Removed after installing: never imported for inference, or only by tooling.
PRUNE_PACKAGES = ["pip", "setuptools", "wheel", "_distutils_hack",
                  "pkg_resources", "ensurepip", "idlelib", "tkinter", "turtledemo",
                  "lib2to3", "pydoc_data", "test", "unittest/test"]
# Test suites shipped inside packages; nothing imports them at run time.
PRUNE_DIRS = ["tests"]
# torch/bin is required: Torch starts torch_shm_manager from it at import.
PRUNE_TORCH = ["include", "share"]
# GROOVE's desktop adapter never imports its Gradio interface. Keep examples and
# vendor/: instrumental generation uses their score helpers and package data.
PRUNE_GROOVE = ["webui", "static"]
# Tk and CPython's own test extensions. tkinter itself is removed above; these are the
# Tcl/Tk libraries and scripts behind it (about 8 MB, and 1,300 files on Windows).
PRUNE_RUNTIME = {
    "darwin": ["lib/libtcl*", "lib/libtk*", "lib/tcl[0-9]*", "lib/tk[0-9]*", "lib/itcl*",
               "lib/thread[0-9]*", "lib/pkgconfig",
               # bin/python3 has the interpreter built in; nothing links this copy (18 MB).
               "lib/libpython*.dylib",
               "lib/python*/lib-dynload/_tkinter*", "lib/python*/lib-dynload/_test*",
               "lib/python*/lib-dynload/_ctypes_test*", "lib/python*/lib-dynload/xxlimited*"],
    "win32": ["tcl", "DLLs/tcl*.dll", "DLLs/tk*.dll", "DLLs/_tkinter.pyd", "DLLs/_test*.pyd",
              "DLLs/_ctypes_test.pyd", "DLLs/xxlimited*.pyd", "libs", "include"],
}


def run(*args: str, env: dict | None = None) -> None:
    print("+", " ".join(args), flush=True)
    subprocess.run(args, check=True, env=env)


def standalone_python(work: Path) -> Path:
    """A relocatable CPython from python-build-standalone, via uv."""
    install = work / "pythons"
    run("uv", "python", "install", PYTHON, "--install-dir", str(install), "--no-bin")
    # uv also adds a minor-version alias link; take the real, fully versioned directory.
    candidates = [p for p in install.iterdir()
                  if p.is_dir() and not p.is_symlink() and p.name.startswith(f"cpython-{PYTHON}-")]
    if len(candidates) != 1:
        raise SystemExit(f"expected one Python install, found {candidates}")
    return candidates[0]


def interpreter(prefix: Path) -> Path:
    return prefix / ("python.exe" if os.name == "nt" else "bin/python3")


def site_packages(prefix: Path) -> Path:
    if os.name == "nt":
        return prefix / "Lib" / "site-packages"
    return prefix / "lib" / f"python{PYTHON.rsplit('.', 1)[0]}" / "site-packages"


def install(prefix: Path) -> None:
    python = str(interpreter(prefix))
    lock = LOCKS / ("darwin.txt" if sys.platform == "darwin" else "windows.txt")
    env = os.environ | {"UV_PYTHON_PREFERENCE": "only-system"}
    common = ["--python", python, "--break-system-packages", "--compile-bytecode"]
    # Exactly the locked files: a changed or substituted download fails the build.
    run("uv", "pip", "install", *common, "--require-hashes", "-r", str(lock), env=env)
    # YuE2 and GROOVE from their pinned sources; their dependencies are in the lock.
    # GROOVE without its web UI: only the adapter and engines are imported.
    run("uv", "pip", "install", *common, "--no-deps", f"yue2-infer @ {YUE2}", env=env)
    run("uv", "pip", "install", *common, "--no-deps", f"yue2-groove @ {GROOVE}", env=env)


def prune(prefix: Path) -> None:
    site = site_packages(prefix)
    stdlib = site.parent
    for name in PRUNE_PACKAGES:
        for base in (site, stdlib):
            target = base / name
            if target.is_dir():
                shutil.rmtree(target)
    # setuptools' path hook would point at the removed _distutils_hack.
    (site / "distutils-precedence.pth").unlink(missing_ok=True)
    torch = site / "torch"
    for name in PRUNE_TORCH:
        target = torch / name
        if target.is_dir():
            shutil.rmtree(target)
    # protoc compiles protobuf source at development time. Keep torch/bin itself:
    # torch_shm_manager is required even when only importing Torch on macOS.
    for path in (torch / "bin").glob("protoc*"):
        if path.is_file() or path.is_symlink():
            path.unlink()
    for name in PRUNE_GROOVE:
        target = site / "yue2_groove" / name
        if target.is_dir():
            shutil.rmtree(target)
    for path in sorted(site.rglob("*"), key=lambda p: len(p.parts)):
        if path.is_dir() and path.name in PRUNE_DIRS:
            shutil.rmtree(path, ignore_errors=True)
    # Console scripts carry the build machine's path; only the interpreter is used.
    bin_dir = prefix / "bin"
    if bin_dir.is_dir():
        # Tauri copies resource symlinks as files. Three Python aliases otherwise
        # become three identical 18 MB executables in the DMG. Materialize the
        # one entry point Aulo uses before removing its versioned target/aliases.
        python = bin_dir / "python3"
        if python.is_symlink():
            target = python.resolve(strict=True)
            python.unlink()
            shutil.copy2(target, python)
        for entry in bin_dir.iterdir():
            if entry.name != "python3":
                entry.unlink()
    if os.name == "nt":
        # Windows wheels ship MSVC link inputs for building native extensions.
        # Aulo runs prebuilt DLLs/GGUF and never compiles extensions on the user's
        # machine. Keep all DLL/PYD files and Python modules; remove link inputs
        # and the unused console wrappers with build-machine interpreter paths.
        shutil.rmtree(prefix / "Scripts", ignore_errors=True)
        for path in prefix.rglob("*.lib"):
            path.unlink()
    for pattern in ("*.a", "*.pyi", "*.h", "*.hpp", "*.cuh"):
        for path in prefix.rglob(pattern):
            path.unlink(missing_ok=True)
    for pattern in PRUNE_RUNTIME.get(runtime_platform(prefix), ()):
        for path in prefix.glob(pattern):
            if path.is_dir() and not path.is_symlink():
                shutil.rmtree(path)
            else:
                path.unlink()


def runtime_platform(prefix: Path) -> str:
    """Which platform's standalone Python *prefix* is (it decides what is unused)."""
    return "win32" if (prefix / "python.exe").exists() or os.name == "nt" else "darwin"


# Imported when the engine starts and makes a song; their bytecode is kept.
WARM_IMPORTS = {
    "darwin": (
        "import torch, transformers, soundfile, numpy, safetensors;"
        "from yue2_groove import adapter, gguf_engine, instrumental; adapter._require();"
        "import yue2, yue2.pipeline, yue2.nar, yue2.modeling_vae, yue2.sampling, yue2.protocol"
    ),
    "win32": (
        "import soundfile, numpy, tiktoken;"
        "from yue2_groove import adapter, gguf_engine, instrumental; adapter._require();"
        "import yue2, yue2.protocol, yue2.storage, yue2.tokenization_yue2"
    ),
}


def trim_bytecode(prefix: Path) -> None:
    """Keep compiled bytecode only for modules the engine imports.

    Bytecode for everything doubles the size of large libraries (most of
    transformers is model code Aulo never loads). Anything not kept is still
    compiled in memory if it is ever imported, so this only affects start-up time.
    """
    python = str(interpreter(prefix))
    listing = subprocess.run(
        [python, "-I", "-c", WARM_IMPORTS[runtime_platform(prefix)] + ";import sys;"
         "print('\\n'.join(sorted({getattr(m, '__file__', None) or '' for m in list(sys.modules.values())})))"],
        check=True, capture_output=True, text=True,
    ).stdout
    used = {Path(line).resolve() for line in listing.splitlines() if line.endswith(".py")}
    for cached in prefix.rglob("*.pyc"):
        if cached.parent.name != "__pycache__":
            continue
        source = cached.parent.parent / (cached.name.split(".", 1)[0] + ".py")
        if source.resolve() not in used:
            cached.unlink()


def yue2cpp(out: Path, work: Path) -> None:
    """Fetch this platform's pinned yue2.cpp binaries, check them, and unpack them to *out*."""
    import hashlib
    import tarfile
    import urllib.request
    import zipfile

    release, name, digest = YUE2CPP_ASSETS[sys.platform]
    archive = work / name
    print(f"+ download {name} from {release}", flush=True)
    urllib.request.urlretrieve(f"{YUE2CPP_DOWNLOADS}/{release}/{name}", archive)
    actual = hashlib.sha256(archive.read_bytes()).hexdigest()
    if actual != digest:
        raise SystemExit(f"{name}: checksum {actual} does not match the pinned {digest}")
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    if name.endswith(".zip"):
        with zipfile.ZipFile(archive) as z:
            z.extractall(out)
    else:
        with tarfile.open(archive) as t:
            t.extractall(out, filter="data")
    # Some archives wrap everything in one folder.
    entries = list(out.iterdir())
    if len(entries) == 1 and entries[0].is_dir():
        for item in entries[0].iterdir():
            item.rename(out / item.name)
        entries[0].rmdir()
    for unused in YUE2CPP_UNUSED:
        for suffix in ("", ".exe"):
            (out / f"{unused}{suffix}").unlink(missing_ok=True)
    for unused in YUE2CPP_UNUSED_LIBRARIES.get(sys.platform, ()):
        (out / unused).unlink(missing_ok=True)
    if sys.platform == "darwin":
        collapse_library_links(out, linked_names(out))
    if not any((out / f"yue-synth{s}").is_file() for s in ("", ".exe")):
        raise SystemExit("the yue2.cpp archive has no yue-synth")


def linked_names(folder: Path) -> set[str]:
    """File names of the libraries the Mach-O files in *folder* load (``otool -L``),
    including each library's own install name."""
    names = set()
    for path in folder.iterdir():
        if path.is_symlink() or not path.is_file():
            continue
        with path.open("rb") as handle:
            magic = handle.read(4)
        if magic not in (b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe"):  # Mach-O 64 / universal
            continue
        listing = subprocess.run(["otool", "-L", str(path)], check=True, capture_output=True,
                                 text=True).stdout
        for line in listing.splitlines()[1:]:
            names.add(Path(line.strip().split(" (", 1)[0]).name)
    return names


def collapse_library_links(folder: Path, linked: set[str]) -> None:
    """Give each library in *folder* one file under the name its users load.

    yue2.cpp's archive names every library three times (libggml.dylib -> libggml.1.dylib ->
    libggml.1.2.0.dylib). Bundling copies links as files, which shipped three identical copies
    (16 MB). Keep the real file, under the name that is loaded, and drop the other names.
    """
    groups: dict[Path, set[str]] = {}
    for path in folder.iterdir():
        if path.is_symlink():
            target = path.resolve(strict=True)
            if target.parent != folder.resolve():
                raise SystemExit(f"{path.name} points outside the yue2.cpp folder")
            groups.setdefault(target, {target.name}).add(path.name)
    for target, names in groups.items():
        wanted = sorted(names & linked) or [target.name]
        if len(wanted) > 1:
            raise SystemExit(f"{target.name} is loaded under several names: {wanted}")
        for name in names:
            if (folder / name).is_symlink():
                (folder / name).unlink()
        target.rename(folder / wanted[0])


def describe(prefix: Path) -> dict:
    python = str(interpreter(prefix))
    probe = (
        "import importlib.metadata as m, importlib.util as u, json;"
        "torch = __import__('torch') if u.find_spec('torch') else None;"
        "print(json.dumps({'groove': m.version('yue2-groove'), 'yue2': m.version('yue2-infer'),"
        "'torch': torch and torch.__version__}))"
    )
    quiet = os.environ | {"PYTHONDONTWRITEBYTECODE": "1"}
    result = subprocess.run([python, "-I", "-B", "-c", probe], capture_output=True, text=True,
                            env=quiet)
    if result.returncode != 0:
        raise SystemExit(f"the built engine does not start:\n{result.stderr}")
    out = result.stdout
    versions = json.loads(out.strip().splitlines()[-1])
    if versions["groove"] != GROOVE_VERSION or versions["yue2"] != YUE2_VERSION:
        raise SystemExit(f"unexpected engine versions: {versions}")
    windows = runtime_platform(prefix) == "win32"
    if windows and versions["torch"] is not None:
        raise SystemExit("the Windows engine must not include PyTorch; it runs only yue2.cpp")
    if not windows and versions["torch"] is None:
        raise SystemExit("the macOS engine needs PyTorch for lyric timing")
    if windows:
        versions.pop("torch")
    # What Aulo repeats from GROOVE: the yue2.cpp version, the small context (plan.rs) and the
    # lyric timing file (lyrics.rs).
    subprocess.run([python, "-I", "-B", "-c", "from yue2_groove import gguf_engine, lyric_timing;"
                    "found = (gguf_engine.YUE2CPP_PIN, gguf_engine.SMALL_CARD_MAX_SEQ,"
                    " lyric_timing.FILE, lyric_timing.FORMAT);"
                    f"assert found == ({YUE2CPP_VERSION!r}, 12288, 'lyrics-timing.json', 1), found"],
                   check=True, env=quiet)
    # The adapter must import without the web UI being installed.
    subprocess.run([python, "-I", "-B", "-c", "from yue2_groove import adapter, gguf_engine, lyric_timing;"
                    "adapter._require()"], check=True, env=quiet)
    # Instrumentals need GROOVE's vendored score helpers (package data): move the vocal
    # line of GROOVE's own example score, as an instrumental song does.
    subprocess.run([python, "-I", "-B", "-c", "import pathlib, yue2_groove;"
                    "from yue2_groove import instrumental;"
                    "score = pathlib.Path(yue2_groove.__file__).with_name('examples');"
                    "moved, record = instrumental.convert((score / 'melody.abc').read_text());"
                    "assert record['vocal_notes_after'] == 0 and record['vocal_notes_before'] > 0;"
                    "style = instrumental.instrumental_style('Instrumental, warm piano, instrumental.');"
                    "assert style.lower().count('instrumental') == 1, style"],
                   check=True, env=quiet)
    # Aulo and Python workers must be able to relaunch the retained interpreter
    # after packaging; a probe alone would not catch a broken executable alias.
    relaunch = ("'import numpy, soundfile, tiktoken; from yue2_groove import adapter, gguf_engine'"
                if windows else
                "'import torch, numpy, soundfile, safetensors; "
                "assert (torch.ones(2) + 1).tolist() == [2, 2]'")
    subprocess.run([python, "-I", "-B", "-c",
                    "import subprocess, sys; subprocess.run([sys.executable, '-I', '-B', '-c', "
                    f"{relaunch}], check=True)"],
                   check=True, env=quiet)
    if windows:
        # A GGUF run records its plan without PyTorch: GROOVE's TextPlan, not upstream's.
        subprocess.run([python, "-I", "-B", "-c",
                        "from yue2_groove import adapter; from yue2.protocol import SongRequest;"
                        "r = SongRequest(style='pop', lyrics='la', cot='full', seed=1);"
                        "assert type(adapter.symbolic_plan(r, 'X:1', [1], [2], {}, False))"
                        ".__name__ == 'TextPlan'"],
                       check=True, env=quiet)
    return {"schemaVersion": 1, "platform": f"{sys.platform}-{platform.machine().lower()}",
            "python": PYTHON, **versions}


def main() -> int:
    parser = argparse.ArgumentParser(description="Build the music engine that ships inside Aulo.")
    parser.add_argument("--out", type=Path, default=ROOT / "src-tauri" / "engine")
    parser.add_argument("--yue2cpp-only", action="store_true",
                        help="only (re)fetch the GGUF engine binaries into an existing engine")
    args = parser.parse_args()
    if args.yue2cpp_only:
        with tempfile.TemporaryDirectory(prefix="aulo-yue2cpp-") as temp:
            yue2cpp(args.out / "yue2cpp", Path(temp))
        print(f"yue2.cpp ready at {args.out / 'yue2cpp'}")
        return 0
    with tempfile.TemporaryDirectory(prefix="aulo-engine-") as temp:
        work = Path(temp)
        prefix = standalone_python(work)
        install(prefix)
        prune(prefix)
        trim_bytecode(prefix)
        info = describe(prefix)
        if args.out.exists():
            shutil.rmtree(args.out)
        args.out.parent.mkdir(parents=True, exist_ok=True)
        shutil.copytree(prefix, args.out / "python", symlinks=True)
        yue2cpp(args.out / "yue2cpp", work)
        (args.out / "engine.json").write_text(json.dumps(info, indent=2) + "\n",
                                              encoding="utf-8")
    size = sum(p.stat().st_size for p in args.out.rglob("*") if p.is_file())
    print(f"engine ready at {args.out} ({size / 1e6:.0f} MB): {info}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

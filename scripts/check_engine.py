"""Audit the engine actually shipped in an app, without loading models.

Usage: python scripts/check_engine.py <installed-engine> --report engine-audit.json
Run after bundling/installing, since resource copying can change links and paths.
"""
from __future__ import annotations

import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import subprocess

import build_engine


# Below this, identical files are normal (package markers, small data files).
DUPLICATE_BYTES = 1_000_000


def duplicated_files(root: Path) -> list[list[str]]:
    """Groups of identical files of 1 MB or more: links that bundling turned into copies."""
    by_size: dict[int, list[Path]] = {}
    for path in root.rglob("*"):
        if path.is_file() and not path.is_symlink() and path.stat().st_size >= DUPLICATE_BYTES:
            by_size.setdefault(path.stat().st_size, []).append(path)
    groups = []
    for paths in by_size.values():
        if len(paths) < 2:
            continue
        by_hash: dict[str, list[str]] = {}
        for path in paths:
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
            by_hash.setdefault(digest, []).append(path.relative_to(root).as_posix())
        groups.extend(sorted(same) for same in by_hash.values() if len(same) > 1)
    return sorted(groups)


def check(root: Path) -> dict:
    root = root.resolve(strict=True)
    prefix = root / "python"
    site = build_engine.site_packages(prefix)
    forbidden = [site / "yue2_groove" / name for name in build_engine.PRUNE_GROOVE]
    forbidden.extend((site / "torch" / "bin").glob("protoc*"))
    if os.name != "nt":
        forbidden.extend(p for p in (prefix / "bin").iterdir() if p.name != "python3")
    else:
        forbidden.append(prefix / "Scripts")
        forbidden.extend(prefix.rglob("*.lib"))
    for pattern in build_engine.PRUNE_RUNTIME[build_engine.runtime_platform(prefix)]:
        forbidden.extend(prefix.glob(pattern))
    platform = "win32" if os.name == "nt" else "darwin"
    forbidden.extend(root / "yue2cpp" / name
                     for name in build_engine.YUE2CPP_UNUSED_LIBRARIES.get(platform, ()))
    leftovers = [str(p.relative_to(root)) for p in forbidden if p.exists() or p.is_symlink()]
    if leftovers:
        raise RuntimeError(f"Unused build resources in the shipped engine: {leftovers}")
    files = []
    packages = Counter()
    for path in sorted(root.rglob("*")):
        relative = path.relative_to(root)
        if any(part in {".git", "node_modules", "__MACOSX"} for part in relative.parts):
            raise RuntimeError(f"Build workspace leaked into the engine: {relative}")
        if path.is_symlink() and not path.exists():
            raise RuntimeError(f"Broken resource link: {relative}")
        if path.is_file():
            size = path.stat().st_size
            files.append({"path": relative.as_posix(), "bytes": size,
                          "symlink": path.is_symlink()})
            if "site-packages" in relative.parts:
                index = relative.parts.index("site-packages")
                packages[relative.parts[index + 1]] += size
    duplicates = duplicated_files(root)
    if duplicates:
        raise RuntimeError(f"Identical copies of large files in the shipped engine: {duplicates}")
    versions = build_engine.describe(prefix)
    recorded = json.loads((root / "engine.json").read_text(encoding="utf-8"))
    if recorded != versions:
        raise RuntimeError(f"Engine manifest does not describe the shipped runtime: {recorded} != {versions}")
    python = str(build_engine.interpreter(prefix))
    bridge = build_engine.ROOT / "runtime" / "bridge.py"
    env = os.environ | {"HF_HUB_OFFLINE": "1", "TRANSFORMERS_OFFLINE": "1",
                        "YUE2_GROOVE_YUE2CPP": str(root / "yue2cpp")}
    result = subprocess.run([python, "-I", "-B", str(bridge)],
                            input=json.dumps({"protocolVersion": 4, "operation": "probe"}) + "\n",
                            capture_output=True, text=True, timeout=180, check=True, env=env)
    probe = json.loads(result.stdout)
    if probe.get("event") != "probe" or probe.get("engineVersion") != build_engine.GROOVE_VERSION:
        raise RuntimeError(f"The packaged bridge did not report its engine: {probe}")
    # --help loads the executable and its shared libraries without loading a model
    # or requiring a GPU, including on the Windows packaging runner.
    synth = root / "yue2cpp" / ("yue-synth.exe" if os.name == "nt" else "yue-synth")
    help_result = subprocess.run([str(synth), "--help"], capture_output=True,
                                 text=True, timeout=60)
    # This pinned yue2.cpp prints usage and returns 1 even for --help.
    if help_result.returncode not in (0, 1) or f"yue2.cpp {build_engine.YUE2CPP_VERSION} " not in (
            help_result.stdout + help_result.stderr):
        raise RuntimeError("The packaged yue-synth executable could not load its libraries")
    result = subprocess.run([python, "-I", "-B", str(bridge)],
                            input=json.dumps({"protocolVersion": 4, "operation": "probe"}) + "\n",
                            capture_output=True, text=True, timeout=180, check=True,
                            env=env | {"AULO_ENGINE": "gguf"})
    gguf_probe = json.loads(result.stdout)
    if gguf_probe.get("backend") != "gguf" or gguf_probe.get("event") != "probe":
        raise RuntimeError(f"The packaged GGUF engine was not found: {gguf_probe}")
    return {"versions": versions, "probe": probe,
            "ggufProbe": gguf_probe,
            "bytes": sum(f["bytes"] for f in files), "fileCount": len(files),
            "packages": dict(packages.most_common()), "files": files}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine", type=Path)
    parser.add_argument("--report", type=Path, required=True)
    args = parser.parse_args()
    report = check(args.engine)
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({k: v for k, v in report.items() if k != "files"}, indent=2))


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Write the third-party notices Aulo ships and opens from Settings > About.

Covers what ends up in the Mac and Windows apps: the Rust crates, the npm packages of the
interface, LAME, and the music engine. The engine's Python packages carry their own license
files inside the app, so the notices say where those are.

Usage: python3 scripts/third_party_notices.py [--check]
Run it after changing a dependency; --check fails when the file is out of date (CI).
Needs `npm ci` and network access for crates that aren't downloaded yet.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_engine  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "src-tauri" / "notices" / "third-party-notices.txt"
TEXTS = ROOT / "scripts" / "notices"
TARGETS = ("aarch64-apple-darwin", "x86_64-pc-windows-msvc")
LICENSE_FILE = re.compile(r"^(licen[cs]e|copying|unlicense|notice|copyright)", re.IGNORECASE)
RULE = "=" * 80

# Crates under MIT alone that leave the license text out, with the copyright line of their
# project. Look it up in the project's repository; never make one up.
MIT_HOLDERS = {
    # https://github.com/wravery/webview2-rs/blob/main/LICENSE
    **dict.fromkeys(("webview2-com", "webview2-com-macros", "webview2-com-sys"),
                    "2021 Bill Avery"),
    # https://github.com/madsmtm/objc2 has no license text or copyright line; this is its author.
    **dict.fromkeys(("block2", "objc2", "objc2-encode", "objc2-foundation"), "Mads Marquart"),
}

MIT = """MIT License

Copyright (c) {holder}

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
"""


def read(path: Path) -> str:
    lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
    return "\n".join(line.rstrip() for line in lines).strip("\n﻿")


def license_texts(folder: Path) -> list[str]:
    files = sorted(p for p in folder.iterdir() if p.is_file() and LICENSE_FILE.match(p.name))
    return [text for text in map(read, files) if text]


def crates() -> list[dict]:
    """Every crate built into the app on either system, without build-only ones."""
    found: dict[str, dict] = {}
    for target in TARGETS:
        data = json.loads(subprocess.run(
            ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target,
             "--manifest-path", str(ROOT / "src-tauri" / "Cargo.toml")],
            check=True, capture_output=True).stdout)
        packages = {p["id"]: p for p in data["packages"]}
        nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
        root = data["resolve"]["root"]
        queue, seen = [root], {root}
        while queue:
            for dep in nodes[queue.pop()]["deps"]:
                shipped = any(kind["kind"] is None for kind in dep["dep_kinds"])
                if shipped and dep["pkg"] not in seen:
                    seen.add(dep["pkg"])
                    queue.append(dep["pkg"])
        found.update({i: packages[i] for i in seen - {root}})
    return sorted(found.values(), key=lambda p: (p["name"], p["version"]))


def npm_packages() -> list[Path]:
    """The interface's own packages and what they need, from package-lock.json."""
    lock = json.loads((ROOT / "package-lock.json").read_text(encoding="utf-8"))["packages"]
    return [ROOT / path for path, info in sorted(lock.items())
            if path and not info.get("dev") and not info.get("devOptional")
            and not info.get("optional") and not info.get("peer")]


class Texts:
    """License texts, each printed once with everything it applies to."""

    def __init__(self) -> None:
        self.users: dict[str, list[str]] = {}

    def add(self, name: str, texts: list[str]) -> None:
        for text in texts:
            self.users.setdefault(text, []).append(name)

    def render(self) -> str:
        return "\n".join(f"{RULE}\n{', '.join(names)}\n{RULE}\n\n{text}\n"
                         for text, names in self.users.items())


def standard(folder_texts: dict[str, list[str]], license_id: str) -> str:
    """The full text of a license that is the same everywhere, from a crate that carries it."""
    marker = {"Apache-2.0": "Apache License", "MPL-2.0": "Mozilla Public License Version 2.0"}
    for texts in folder_texts.values():
        for text in texts:
            if text.lstrip().startswith(marker[license_id]) and len(text) > 9000:
                return text
    raise SystemExit(f"no crate carries the {license_id} text")


def notices() -> str:
    texts = Texts()
    rust = crates()
    carried = {p["id"]: license_texts(Path(p["manifest_path"]).parent) for p in rust}
    apache = standard(carried, "Apache-2.0")
    listing = []
    for p in rust:
        name, license_id = f"{p['name']} {p['version']}", p["license"] or "see its license file"
        found = carried[p["id"]]
        if not found:
            # The crate names its license but leaves the text out.
            if "MPL-2.0" in license_id:
                found = [standard(carried, "MPL-2.0")]
            elif "Apache-2.0" in license_id:
                found = [apache]
            elif license_id == "MIT" and p["name"] in MIT_HOLDERS:
                found = [MIT.format(holder=MIT_HOLDERS[p["name"]]).strip()]
            elif license_id == "BSD-3-Clause" and p["name"] == "alloc-stdlib":
                # Part of the same project as brotli, whose license it shares.
                found = next(carried[q["id"]] for q in rust if q["name"] == "alloc-no-stdlib")
            if not found:
                raise SystemExit(f"{name} ({license_id}) carries no license text: add a rule")
        texts.add(name, found)
        listing.append(f"  {name}: {license_id}\n"
                       f"    https://crates.io/crates/{p['name']}/{p['version']}")
    interface = []
    for folder in npm_packages():
        info = json.loads((folder / "package.json").read_text(encoding="utf-8"))
        name = f"{info['name']} {info['version']}"
        found = license_texts(folder)
        if not found:
            raise SystemExit(f"{name} carries no license text: add a rule")
        texts.add(name, found)
        interface.append(f"  {name}: {info['license']}")

    for name, file in [("yue2.cpp", "yue2.cpp"), ("ggml", "ggml"), ("yyjson", "yyjson"),
                       ("llamafile's sgemm (in ggml)", "llamafile-sgemm"),
                       ("YUE2 // GROOVE (notice)", "groove")]:
        texts.add(name, [read(TEXTS / f"{file}.txt")])
    texts.add("YuE2, YUE2 // GROOVE, tokenizers", [apache])
    texts.add("LAME 4.0", [read(ROOT / "src-tauri" / "lame" / name)
                           for name in ("COPYING.LGPL-2.1", "COPYING")])

    return f"""THIRD-PARTY SOFTWARE IN AULO

Aulo is built with the software below. Each part stays under its own license.
Written by scripts/third_party_notices.py; the license texts follow the lists.


LAME, THE MP3 ENCODER

Aulo uses LAME 4.0 (https://lame.sourceforge.io) to make MP3 files. Most of LAME is under the
GNU Library General Public License, version 2 or later, and its gain analysis under the GNU
Lesser General Public License, version 2.1 or later. Aulo distributes all of it under the
GNU Lesser General Public License, version 2.1. It is unmodified and a library of its own,
which you can replace with your own build of LAME:

  macOS:    Aulo.app/Contents/Resources/lame/libmp3lame.dylib
            (then sign the app again: codesign --force --deep --sign - Aulo.app)
  Windows:  lame\\mp3lame.dll in the folder Aulo is installed in

You may modify Aulo for your own use to work with a changed LAME, and reverse engineer it to
debug such changes.

Source: https://downloads.sourceforge.net/project/lame/lame/4.0/lame-4.0.tar.gz, and with
Aulo's build settings in https://github.com/deadjoe/aulo/tree/main/src-tauri/lame


THE MUSIC ENGINE

  YuE2 {build_engine.YUE2_VERSION}: Apache-2.0
    https://github.com/multimodal-art-projection/YuE
  YUE2 // GROOVE {build_engine.GROOVE_VERSION}: Apache-2.0
    https://github.com/deadjoe/yue2_groove
  yue2.cpp, ggml, yyjson, llamafile's sgemm: MIT
    https://github.com/ServeurpersoCom/yue2.cpp
  Python {build_engine.PYTHON}: PSF-2.0, with the libraries it is built with
    https://github.com/astral-sh/python-build-standalone
  Python packages, PyTorch among them on macOS: the license of each is in the app, in the folder
    engine/python, under site-packages/<package>.dist-info

On Windows the engine includes NVIDIA CUDA runtime libraries (cudart, cublas, cublasLt),
copyright NVIDIA Corporation, redistributed unmodified under the NVIDIA CUDA Toolkit End
User License Agreement. They are for use by Aulo only and are not open source.
  https://docs.nvidia.com/cuda/archive/12.8.1/eula/index.html

On Windows the engine also includes Microsoft Visual C++ runtime libraries (msvcp140,
vcruntime140, concrt140, vcomp140 and their companions), copyright Microsoft Corporation,
redistributed unmodified as Distributable Code under the Microsoft Visual Studio license
terms, so that the engine runs without the Visual C++ Redistributable. They are not open source.
  https://learn.microsoft.com/visualstudio/releases/2022/redistribution

The music models are downloaded separately. They are under CC BY-NC 4.0 with an additional
permission for individual creators:
  https://github.com/multimodal-art-projection/YuE/blob/main/MODEL_LICENSE


THE INTERFACE

{chr(10).join(interface)}


THE APP

Source code for each of these, including the ones under MPL-2.0, is at the address given.

{chr(10).join(listing)}


LICENSE TEXTS

{texts.render()}"""


def main() -> int:
    parser = argparse.ArgumentParser(description="Write Aulo's third-party notices.")
    parser.add_argument("--check", action="store_true", help="fail if the file is out of date")
    args = parser.parse_args()
    text = notices()
    if args.check:
        if not OUT.is_file() or OUT.read_text(encoding="utf-8") != text:
            raise SystemExit(f"{OUT.relative_to(ROOT)} is out of date: "
                             "run python3 scripts/third_party_notices.py")
        print("third-party notices are up to date")
        return 0
    OUT.parent.mkdir(exist_ok=True)
    OUT.write_text(text, encoding="utf-8", newline="\n")
    print(f"{OUT.relative_to(ROOT)}: {len(text) / 1000:.0f} KB")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

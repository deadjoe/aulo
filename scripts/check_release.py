#!/usr/bin/env python3
"""Check a published Aulo release from outside, as installed copies of Aulo see it.

  python3 scripts/check_release.py 0.9.9 [--from 0.9.8]

For each platform it asks updates.aulo.studio what a copy of the older version hears on
each channel. For the release it is offered, it downloads the package from
download.aulo.studio and checks:

- its signature against the public key in src-tauri/tauri.conf.json (with minisign),
  and that the signature names the version;
- on macOS, that the app inside is the version;
- on Windows, every engine file the release lists: present, the right size and SHA-256.

Both full installers must be downloadable too. Nothing here needs a secret, and nothing
is changed. Exits non-zero when any check fails; a channel that offers nothing is
reported, not failed.
"""
from __future__ import annotations

import argparse
import base64
import hashlib
import json
import plistlib
import subprocess
import sys
import tarfile
import tempfile
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
UPDATES = "https://updates.aulo.studio/v1/check"
DOWNLOADS = "https://download.aulo.studio"
PLATFORMS = {"darwin-aarch64": ("darwin", "aarch64"), "windows-x86_64": ("windows", "x86_64")}
INSTALLERS = {"darwin-aarch64": "Aulo_{v}_aarch64.dmg", "windows-x86_64": "Aulo_{v}_x64-setup.exe"}
AGENT = "aulo-release-check"

failures: list[str] = []


def ok(text: str) -> None:
    print(f"ok: {text}")


def fail(text: str) -> None:
    print(f"::error::{text}")
    failures.append(text)


def get(url: str, method: str = "GET") -> tuple[int, dict, bytes]:
    request = urllib.request.Request(url, method=method, headers={"User-Agent": AGENT})
    try:
        with urllib.request.urlopen(request, timeout=600) as response:
            return response.status, dict(response.headers), response.read()
    except urllib.error.HTTPError as error:
        return error.code, dict(error.headers), b""


def download(url: str, target: Path) -> tuple[int, str]:
    """The file's size and SHA-256, saved at *target*."""
    request = urllib.request.Request(url, headers={"User-Agent": AGENT})
    digest, size = hashlib.sha256(), 0
    with urllib.request.urlopen(request, timeout=600) as response, target.open("wb") as out:
        while chunk := response.read(1 << 20):
            digest.update(chunk)
            size += len(chunk)
            out.write(chunk)
    return size, digest.hexdigest()


def offered(platform: str, current: str, channel: str) -> dict | None:
    target, arch = PLATFORMS[platform]
    status, _, body = get(f"{UPDATES}/{target}/{arch}/{current}?channel={channel}&bucket=0")
    if status == 204:
        return None
    if status != 200:
        fail(f"{platform} {channel}: the update service answered {status}")
        return None
    return json.loads(body)


def verify_signature(package: Path, signature: str, version: str, work: Path) -> None:
    public = json.loads((ROOT / "src-tauri/tauri.conf.json").read_text())["plugins"]["updater"]["pubkey"]
    (work / "aulo.pub").write_bytes(base64.b64decode(public))
    (work / "package.minisig").write_bytes(base64.b64decode(signature))
    result = subprocess.run(["minisign", "-V", "-p", str(work / "aulo.pub"), "-m", str(package),
                             "-x", str(work / "package.minisig")], capture_output=True, text=True)
    if result.returncode != 0:
        fail(f"{package.name}: signature does not verify: {result.stderr.strip() or result.stdout.strip()}")
        return
    ok(f"{package.name}: signature matches Aulo's public key")
    # Aulo requires the signature to name the version it was made for (requireSignedVersion
    # in tauri.conf.json), so an answer can't pair a new number with an older package. The
    # trusted comment is covered by the signature minisign just checked.
    comment = next((line.removeprefix("trusted comment: ")
                    for line in (work / "package.minisig").read_text().splitlines()
                    if line.startswith("trusted comment: ")), "")
    signed = next((f.removeprefix("version:") for f in comment.split("\t")
                   if f.startswith("version:")), None)
    if signed == version:
        ok(f"{package.name}: signed for {signed}")
    else:
        fail(f"{package.name}: signed for {signed or 'no version'}, not {version}")


def check_mac_app(package: Path, version: str) -> None:
    with tarfile.open(package) as archive:
        names = [n for n in archive.getnames() if n.endswith(".app/Contents/Info.plist")]
        if not names:
            fail(f"{package.name}: no app inside")
            return
        info = plistlib.loads(archive.extractfile(min(names, key=len)).read())
    found = info.get("CFBundleShortVersionString")
    if found == version:
        ok(f"{package.name}: the app inside is {found}")
    else:
        fail(f"{package.name}: the app inside is {found}, not {version}")


def check_engine(listing: dict, work: Path) -> None:
    files = listing.get("files") or []
    if not files:
        fail("Windows engine list is empty")
        return
    total = 0
    for item in files:
        url = f"{DOWNLOADS}/engine/{item['sha256']}"
        try:
            size, digest = download(url, work / "engine-file")
        except urllib.error.HTTPError as error:
            fail(f"engine file {item['name']}: {error.code} at {url}")
            continue
        if size != item["bytes"] or digest != item["sha256"]:
            fail(f"engine file {item['name']}: {size} bytes, sha256 {digest[:12]}… "
                 f"(listed {item['bytes']}, {item['sha256'][:12]}…)")
        total += size
    if not failures:
        ok(f"Windows engine {listing.get('version')}: all {len(files)} files present and intact "
           f"({total / 1e6:.0f} MB)")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("version")
    parser.add_argument("--from", dest="older", default="0.0.1",
                        help="the version an installed Aulo has (default 0.0.1)")
    args = parser.parse_args()
    version = args.version
    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder)
        for platform in PLATFORMS:
            print(f"--- {platform}")
            checked = False
            for channel in ("stable", "beta"):
                answer = offered(platform, args.older, channel)
                if answer is None:
                    print(f"{channel}: nothing newer than {args.older} offered")
                    continue
                print(f"{channel}: offers {answer['version']} to {args.older}")
                if answer["version"] != version or checked:
                    continue
                checked = True
                package = work / answer["url"].rsplit("/", 1)[-1]
                size, digest = download(answer["url"], package)
                ok(f"downloaded {answer['url']} ({size / 1e6:.1f} MB, sha256 {digest[:12]}…)")
                verify_signature(package, answer["signature"], version, work)
                if platform == "darwin-aarch64":
                    check_mac_app(package, version)
                elif "engine" in answer:
                    check_engine(answer["engine"], work)
                else:
                    fail("the Windows answer has no engine list")
            if not checked:
                print(f"{version} is not offered on any channel to {args.older}; package not checked")
            target, arch = PLATFORMS[platform]
            status, _, _ = get(f"{UPDATES}/{target}/{arch}/{version}?channel=beta&bucket=0")
            if status == 204:
                ok(f"{version} itself hears nothing newer")
            else:
                fail(f"{version} itself hears {status} instead of 204")
            name = INSTALLERS[platform].format(v=version)
            status, headers, _ = get(f"{DOWNLOADS}/releases/{version}/{name}", "HEAD")
            length = int(headers.get("Content-Length", 0)) / 1e6
            if status == 200:
                ok(f"{name} downloadable ({length:.1f} MB)")
            else:
                fail(f"{name}: {status}")
    print(f"\n{len(failures)} problem(s)" if failures else "\nall checks passed")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())

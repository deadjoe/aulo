#!/usr/bin/env python3
"""Publish Aulo releases for its updater, and choose what each update channel offers.

Used by the release workflows (docs/RELEASING.md); needs the repository's Cloudflare
secrets in the environment:

  CLOUDFLARE_API_TOKEN, CLOUDFLARE_ACCOUNT_ID    Workers KV (what updates.aulo.studio offers)
  AWS_ACCESS_KEY_ID, AWS_SECRET_ACCESS_KEY       R2 bucket aulo-releases (the packages), via
                                                 the AWS CLI (R2_ACCESS_KEY_ID / R2_SECRET_ACCESS_KEY)

  releases.py namespace                 the Workers KV namespace's id, created if missing
  releases.py database                  the usage statistics' D1 database id, created if missing
  releases.py publish --platform …      upload one platform's packages and record them (staged:
                                        no channel offers them yet)
  releases.py promote V --channel C --rollout N   offer V on C to N% of computers
  releases.py pull --channel C          stop offering anything new on C
  releases.py status                    what each channel offers

The records are those infra/updates/src/index.js reads.
"""
from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import os
import re
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BUCKET = "aulo-releases"
DOWNLOADS = "https://download.aulo.studio"
NAMESPACE = "aulo-releases"
STATS_DATABASE = "aulo-stats"
CHANNELS = ("stable", "beta")
PLATFORMS = ("darwin-aarch64", "windows-x86_64")
VERSION = re.compile(r"^\d+\.\d+\.\d+$")
# Packages and engine files never change under their names.
FOREVER = "public, max-age=31536000, immutable"


def version_key(version: str) -> tuple[int, ...]:
    return tuple(int(part) for part in version.split("."))


class Kv:
    """Workers KV through Cloudflare's API."""

    def __init__(self, token: str, account: str, namespace: str | None = None):
        self.token, self.account, self.namespace = token, account, namespace

    def _call(self, method: str, path: str, body: bytes | None = None,
              kind: str = "application/json") -> tuple[int, bytes]:
        request = urllib.request.Request(
            f"https://api.cloudflare.com/client/v4/accounts/{self.account}/{path}",
            data=body, method=method,
            headers={"Authorization": f"Bearer {self.token}", "Content-Type": kind})
        try:
            with urllib.request.urlopen(request, timeout=60) as response:
                return response.status, response.read()
        except urllib.error.HTTPError as error:
            return error.code, error.read()

    def ensure_namespace(self) -> str:
        status, body = self._call("GET", "storage/kv/namespaces?per_page=100")
        if status != 200:
            raise SystemExit(f"listing Workers KV failed ({status}): {body[:300]!r}")
        for item in json.loads(body)["result"]:
            if item["title"] == NAMESPACE:
                self.namespace = item["id"]
                return self.namespace
        status, body = self._call("POST", "storage/kv/namespaces",
                                  json.dumps({"title": NAMESPACE}).encode())
        if status != 200:
            raise SystemExit(f"creating Workers KV namespace failed ({status}): {body[:300]!r}")
        self.namespace = json.loads(body)["result"]["id"]
        return self.namespace

    def ensure_database(self) -> str:
        """The D1 database for usage statistics (aulo-stats), created if missing."""
        status, body = self._call("GET", f"d1/database?name={STATS_DATABASE}")
        if status != 200:
            raise SystemExit(f"listing D1 databases failed ({status}): {body[:300]!r}")
        for item in json.loads(body)["result"]:
            if item["name"] == STATS_DATABASE:
                return item["uuid"]
        status, body = self._call("POST", "d1/database",
                                  json.dumps({"name": STATS_DATABASE}).encode())
        if status != 200:
            raise SystemExit(f"creating the D1 database failed ({status}): {body[:300]!r}")
        return json.loads(body)["result"]["uuid"]

    def _value(self, key: str) -> str:
        if not self.namespace:
            self.ensure_namespace()
        return f"storage/kv/namespaces/{self.namespace}/values/{urllib.parse.quote(key, safe='')}"

    def get(self, key: str):
        status, body = self._call("GET", self._value(key))
        if status == 404:
            return None
        if status != 200:
            raise SystemExit(f"reading {key} failed ({status}): {body[:300]!r}")
        return json.loads(body)

    def put(self, key: str, value) -> None:
        status, body = self._call("PUT", self._value(key), json.dumps(value).encode(),
                                  "text/plain")
        if status != 200:
            raise SystemExit(f"writing {key} failed ({status}): {body[:300]!r}")


class Bucket:
    """R2 through the AWS CLI (S3-compatible)."""

    def __init__(self, account: str):
        self.endpoint = f"https://{account}.r2.cloudflarestorage.com"

    def _aws(self, *args: str, check: bool = True) -> subprocess.CompletedProcess:
        return subprocess.run(["aws", "s3api", *args, "--endpoint-url", self.endpoint],
                              capture_output=True, text=True, check=check)

    def has(self, key: str) -> bool:
        return self._aws("head-object", "--bucket", BUCKET, "--key", key,
                         check=False).returncode == 0

    def upload(self, path: Path, key: str, kind: str) -> None:
        # put-object sends the file in one request; R2 accepts up to 5 GB that way.
        self._aws("put-object", "--bucket", BUCKET, "--key", key, "--body", str(path),
                  "--content-type", kind, "--cache-control", FOREVER)
        print(f"uploaded {key} ({path.stat().st_size / 1e6:.1f} MB)")


def app_version() -> str:
    return json.loads((ROOT / "package.json").read_text(encoding="utf-8"))["version"]


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def upload_engine(bucket, engine: Path) -> dict:
    """Upload engine/yue2cpp's files that R2 lacks, by SHA-256; their list for the record."""
    listing = json.loads((engine / "yue2cpp.json").read_text(encoding="utf-8"))
    for item in listing["files"]:
        path = engine / "yue2cpp" / item["name"]
        if path.stat().st_size != item["bytes"] or sha256(path) != item["sha256"]:
            raise SystemExit(f"engine/yue2cpp/{item['name']} does not match engine/yue2cpp.json")
        key = f"engine/{item['sha256']}"
        if bucket.has(key):
            print(f"kept {key} ({item['name']})")
        else:
            bucket.upload(path, key, "application/octet-stream")
    return listing


def publish(kv, bucket, *, platform: str, version: str, package: Path, signature: Path,
            downloads: list[Path], engine: Path | None, now: str) -> dict:
    if platform not in PLATFORMS:
        raise SystemExit(f"unknown platform {platform}")
    if not VERSION.match(version) or version != app_version():
        raise SystemExit(f"{version} is not this Aulo's version ({app_version()})")
    # One build per version and platform: packages are cached as never changing, and a
    # computer that installed a build never takes another one with the same number.
    if kv.get(f"release/{version}/{platform}") is not None:
        raise SystemExit(f"{version} is already published for {platform}; "
                         "release a new version instead of replacing it")
    record: dict = {}
    if engine is not None:
        record["engine"] = upload_engine(bucket, engine)
    for path in downloads:
        bucket.upload(path, f"releases/{version}/{path.name}", "application/octet-stream")
    name = {"darwin-aarch64": f"Aulo_{version}_aarch64.app.tar.gz",
            "windows-x86_64": f"Aulo_{version}_x64-update.exe"}[platform]
    key = f"releases/{version}/{name}"
    bucket.upload(package, key, "application/octet-stream")
    record = {"url": f"{DOWNLOADS}/{key}",
              "signature": signature.read_text(encoding="utf-8").strip(), **record}
    kv.put(f"release/{version}/{platform}", record)
    if kv.get(f"release/{version}") is None:
        kv.put(f"release/{version}", {"version": version, "pubDate": now, "notes": "",
                                      "modelsChange": False})
    print(f"published {version} for {platform}; no channel offers it yet")
    return record


def promote(kv, *, version: str, channel: str, rollout: int) -> dict:
    if channel not in CHANNELS:
        raise SystemExit(f"unknown channel {channel}")
    if not 1 <= rollout <= 100:
        raise SystemExit("rollout is a percentage from 1 to 100")
    if kv.get(f"release/{version}") is None:
        raise SystemExit(f"{version} was never published")
    missing = [p for p in PLATFORMS if kv.get(f"release/{version}/{p}") is None]
    if missing:
        raise SystemExit(f"{version} has no package for {', '.join(missing)} yet")
    current = kv.get(f"channel/{channel}")
    if current and version_key(current["version"]) > version_key(version):
        raise SystemExit(f"{channel} already offers the newer {current['version']}")
    record = {"version": version, "rollout": rollout}
    kv.put(f"channel/{channel}", record)
    print(f"{channel} now offers {version} to {rollout}% of computers")
    return record


def pull(kv, *, channel: str) -> dict | None:
    current = kv.get(f"channel/{channel}")
    if current is None:
        print(f"{channel} offers nothing")
        return None
    record = {**current, "rollout": 0}
    kv.put(f"channel/{channel}", record)
    print(f"{channel} no longer offers {current['version']} to anyone; computers that "
          "already installed it keep it")
    return record


def kv_from_env() -> Kv:
    try:
        return Kv(os.environ["CLOUDFLARE_API_TOKEN"], os.environ["CLOUDFLARE_ACCOUNT_ID"])
    except KeyError as missing:
        raise SystemExit(f"{missing} is not set")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("namespace")
    commands.add_parser("database")
    commands.add_parser("status")
    p = commands.add_parser("publish")
    p.add_argument("--platform", required=True, choices=PLATFORMS)
    p.add_argument("--version", required=True)
    p.add_argument("--package", required=True, type=Path)
    p.add_argument("--signature", required=True, type=Path)
    p.add_argument("--download", action="append", default=[], type=Path)
    p.add_argument("--engine", type=Path, help="the engine folder whose yue2cpp files to upload")
    p = commands.add_parser("promote")
    p.add_argument("version")
    p.add_argument("--channel", required=True, choices=CHANNELS)
    p.add_argument("--rollout", required=True, type=int)
    p = commands.add_parser("pull")
    p.add_argument("--channel", required=True, choices=CHANNELS)
    args = parser.parse_args()
    kv = kv_from_env()
    if args.command == "namespace":
        print(kv.ensure_namespace())
    elif args.command == "database":
        print(kv.ensure_database())
    elif args.command == "status":
        for channel in CHANNELS:
            print(f"{channel}: {kv.get(f'channel/{channel}') or 'nothing'}")
    elif args.command == "publish":
        now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        publish(kv, Bucket(os.environ["CLOUDFLARE_ACCOUNT_ID"]), platform=args.platform,
                version=args.version, package=args.package, signature=args.signature,
                downloads=args.download, engine=args.engine, now=now)
    elif args.command == "promote":
        promote(kv, version=args.version, channel=args.channel, rollout=args.rollout)
    elif args.command == "pull":
        pull(kv, channel=args.channel)
    return 0


if __name__ == "__main__":
    sys.exit(main())

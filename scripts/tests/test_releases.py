import hashlib
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import releases  # noqa: E402


class FakeKv:
    def __init__(self):
        self.data = {}

    def get(self, key):
        return json.loads(self.data[key]) if key in self.data else None

    def put(self, key, value):
        self.data[key] = json.dumps(value)


class FakeBucket:
    def __init__(self, present=()):
        self.keys = set(present)
        self.uploaded = []

    def has(self, key):
        return key in self.keys

    def upload(self, path, key, kind):
        self.keys.add(key)
        self.uploaded.append(key)


VERSION = releases.app_version()


class Publishing(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())
        self.package = self.dir / "Aulo.app.tar.gz"
        self.package.write_bytes(b"app")
        self.signature = self.dir / "Aulo.app.tar.gz.sig"
        self.signature.write_text("c2lnbmF0dXJl\n")

    def engine(self, files):
        engine = self.dir / "engine"
        (engine / "yue2cpp").mkdir(parents=True)
        listing = {"schemaVersion": 1, "version": "test", "files": []}
        for name, data in files.items():
            (engine / "yue2cpp" / name).write_bytes(data)
            listing["files"].append({"name": name, "bytes": len(data),
                                     "sha256": hashlib.sha256(data).hexdigest()})
        (engine / "yue2cpp.json").write_text(json.dumps(listing))
        return engine, listing

    def publish(self, kv, bucket, platform="darwin-aarch64", engine=None, version=VERSION):
        return releases.publish(kv, bucket, platform=platform, version=version,
                                package=self.package, signature=self.signature,
                                downloads=[], engine=engine, now="2027-01-10T08:00:00Z")

    def test_a_published_build_is_recorded_but_offered_on_no_channel(self):
        kv, bucket = FakeKv(), FakeBucket()
        record = self.publish(kv, bucket)
        key = f"releases/{VERSION}/Aulo_{VERSION}_aarch64.app.tar.gz"
        self.assertEqual(bucket.uploaded, [key])
        self.assertEqual(record, {"url": f"https://download.aulo.studio/{key}",
                                  "signature": "c2lnbmF0dXJl"})
        self.assertEqual(kv.get(f"release/{VERSION}")["pubDate"], "2027-01-10T08:00:00Z")
        self.assertIsNone(kv.get("channel/stable"))

    def test_windows_uploads_only_the_engine_files_r2_lacks(self):
        kv = FakeKv()
        engine, listing = self.engine({"cublas.dll": b"cuda", "ggml-cuda.dll": b"new"})
        cuda = listing["files"][0]["sha256"]
        bucket = FakeBucket(present={f"engine/{cuda}"})
        record = self.publish(kv, bucket, platform="windows-x86_64", engine=engine)
        new = listing["files"][1]["sha256"]
        self.assertEqual(bucket.uploaded, [f"engine/{new}",
                                           f"releases/{VERSION}/Aulo_{VERSION}_x64-update.exe"])
        self.assertEqual(record["engine"], listing)

    def test_an_engine_file_that_differs_from_its_list_stops_the_release(self):
        engine, _ = self.engine({"a.dll": b"aaaa"})
        (engine / "yue2cpp" / "a.dll").write_bytes(b"aaab")
        with self.assertRaises(SystemExit):
            self.publish(FakeKv(), FakeBucket(), platform="windows-x86_64", engine=engine)

    def test_another_version_or_one_already_published_is_refused(self):
        with self.assertRaises(SystemExit):
            self.publish(FakeKv(), FakeBucket(), version="0.0.1")
        kv, bucket = FakeKv(), FakeBucket()
        self.publish(kv, bucket)
        # Even pulled or never offered, a published build is never replaced: its package
        # is cached as unchanging, and computers that installed it would not take another.
        kv.put("channel/beta", {"version": VERSION, "rollout": 0})
        with self.assertRaises(SystemExit):
            self.publish(kv, bucket)
        self.assertEqual(len(bucket.uploaded), 1)
        # The other platform is still its own first build.
        self.publish(kv, bucket, platform="windows-x86_64", engine=self.engine({})[0])


class Channels(unittest.TestCase):
    def published(self, version):
        kv = FakeKv()
        kv.put(f"release/{version}", {"version": version})
        for platform in releases.PLATFORMS:
            kv.put(f"release/{version}/{platform}", {"url": "u", "signature": "s"})
        return kv

    def test_promote_needs_every_platform_and_a_sensible_rollout(self):
        kv = self.published("0.9.9")
        del kv.data["release/0.9.9/windows-x86_64"]
        with self.assertRaises(SystemExit):
            releases.promote(kv, version="0.9.9", channel="stable", rollout=100)
        kv = self.published("0.9.9")
        for rollout in (0, 101):
            with self.assertRaises(SystemExit):
                releases.promote(kv, version="0.9.9", channel="stable", rollout=rollout)
        with self.assertRaises(SystemExit):
            releases.promote(kv, version="0.9.10", channel="stable", rollout=100)
        releases.promote(kv, version="0.9.9", channel="beta", rollout=20)
        self.assertEqual(kv.get("channel/beta"), {"version": "0.9.9", "rollout": 20})

    def test_a_channel_never_goes_back_to_an_older_version(self):
        kv = self.published("0.9.9")
        kv.put("channel/stable", {"version": "0.9.10", "rollout": 100})
        with self.assertRaises(SystemExit):
            releases.promote(kv, version="0.9.9", channel="stable", rollout=100)

    def test_pull_stops_offering_but_keeps_the_record(self):
        kv = self.published("0.9.9")
        releases.promote(kv, version="0.9.9", channel="stable", rollout=100)
        releases.pull(kv, channel="stable")
        self.assertEqual(kv.get("channel/stable"), {"version": "0.9.9", "rollout": 0})
        self.assertIsNone(releases.pull(kv, channel="beta"))


if __name__ == "__main__":
    unittest.main()

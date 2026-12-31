"""The engine audit's accepted advisories stay tied to the exact versions they cover."""
import importlib.util
from pathlib import Path
import unittest

SCRIPT = Path(__file__).resolve().parents[2] / "scripts" / "audit_engine.py"
spec = importlib.util.spec_from_file_location("audit_engine", SCRIPT)
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


class EngineAuditTests(unittest.TestCase):
    def test_every_accepted_advisory_matches_a_locked_version(self):
        entries = audit.accepted(audit.IGNORE.read_text(encoding="utf-8"))
        texts = [lock.read_text(encoding="utf-8") for lock in audit.locks()]
        self.assertEqual([lock.name for lock in audit.locks()], ["darwin.txt", "windows.txt"])
        self.assertEqual(audit.stale(entries, texts), [])
        for _, _, _, reason in entries:
            self.assertGreater(len(reason), 20, "each accepted advisory says why")

    def test_an_upgrade_leaves_the_entry_stale(self):
        entries = audit.accepted(
            "# comment\nGHSA-x Transformers==5.24.1 serve only\n")
        self.assertEqual(entries, [("GHSA-x", "transformers", "5.24.1", "serve only")])
        lock = "huggingface-hub==2.4.0 \\\n    --hash=sha256:00\ntransformers==5.27.1 \\\n"
        self.assertEqual(audit.stale(entries, [lock]), ["GHSA-x (transformers==5.24.1)"])
        self.assertEqual(audit.stale(entries, [lock.replace("5.27.1", "5.24.1")]), [])

    def test_a_malformed_entry_is_refused(self):
        with self.assertRaises(ValueError):
            audit.accepted("GHSA-x transformers serve only\n")


if __name__ == "__main__":
    unittest.main()

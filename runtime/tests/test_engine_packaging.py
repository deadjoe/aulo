"""Packaging regressions that would break the real runtime entry point or its data."""
import importlib.util
import os
from pathlib import Path
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[2] / "scripts" / "build_engine.py"
spec = importlib.util.spec_from_file_location("build_engine", SCRIPT)
build = importlib.util.module_from_spec(spec)
spec.loader.exec_module(build)


class PackagingTests(unittest.TestCase):
    def test_pruning_preserves_runtime_helpers_and_instrumental_data(self):
        with tempfile.TemporaryDirectory() as directory:
            prefix = Path(directory)
            site = build.site_packages(prefix)
            keep = ["torch/bin/torch_shm_manager", "torch/lib/torch_cpu.dll",
                    "torch/lib/libtorch_cpu.dylib", "yue2_groove/adapter.py",
                    "yue2_groove/lyric_timing.py", "yue2_groove/examples/melody.abc",
                    "yue2_groove/vendor/instrumental/LICENSE",
                    "yue2_groove/vendor/instrumental/abc_tools.py",
                    "yue2_groove-1.0.18.dist-info/licenses/LICENSE"]
            remove = ["torch/bin/protoc", "torch/bin/protoc-3.21.12.0",
                      "torch/bin/protoc.exe", "torch/include/unused.h",
                      "yue2_groove/webui/layout.py", "yue2_groove/static/abcjs-basic-min.js"]
            if os.name == "nt":
                remove.extend(["torch/lib/torch_cpu.lib", "numpy/_core/lib/npymath.lib"])
            for name in keep + remove:
                path = site / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b"fixture")
            build.prune(prefix)
            for name in keep:
                self.assertEqual((site / name).read_bytes(), b"fixture", name)
            for name in remove:
                self.assertFalse((site / name).exists(), name)

    @unittest.skipUnless(os.name == "nt", "Windows build inputs and console wrappers")
    def test_windows_keeps_native_runtime_but_removes_link_inputs_and_wrappers(self):
        with tempfile.TemporaryDirectory() as directory:
            prefix = Path(directory)
            build.site_packages(prefix).mkdir(parents=True)
            keep = ["python.exe", "python312.dll", "DLLs/_ssl.pyd", "DLLs/libcrypto-3.dll"]
            remove = ["Scripts/hf.exe", "Scripts/torchrun.exe", "libs/python312.lib"]
            for name in keep + remove:
                path = prefix / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b"fixture")
            build.prune(prefix)
            for name in keep:
                self.assertEqual((prefix / name).read_bytes(), b"fixture", name)
            for name in remove:
                self.assertFalse((prefix / name).exists(), name)

    @unittest.skipIf(os.name == "nt", "macOS Python aliases; Windows uses python.exe")
    def test_python_alias_is_materialized_before_its_target_is_removed(self):
        with tempfile.TemporaryDirectory() as directory:
            prefix = Path(directory)
            build.site_packages(prefix).mkdir(parents=True)
            bin_dir = prefix / "bin"
            bin_dir.mkdir()
            target = bin_dir / "python3.12"
            target.write_bytes(b"standalone interpreter")
            target.chmod(0o755)
            (bin_dir / "python3").symlink_to("python3.12")
            (bin_dir / "python").symlink_to("python3")
            (bin_dir / "python3-config").write_text("unused")
            build.prune(prefix)
            python = bin_dir / "python3"
            self.assertEqual(python.read_bytes(), b"standalone interpreter")
            self.assertFalse(python.is_symlink())
            self.assertTrue(os.access(python, os.X_OK))
            self.assertEqual([p.name for p in bin_dir.iterdir()], ["python3"])
            build.prune(prefix)
            self.assertEqual(python.read_bytes(), b"standalone interpreter")


if __name__ == "__main__":
    unittest.main()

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
            keep = ["numpy/_core/_multiarray_umath.cpython-312-darwin.so",
                    "numpy/_core/_multiarray_umath.cp312-win_amd64.pyd",
                    "tiktoken/core.py", "yue2_groove/adapter.py",
                    "yue2_groove/lyric_timing.py", "yue2_groove/examples/melody.abc",
                    "yue2_groove/vendor/instrumental/LICENSE",
                    "yue2_groove/vendor/instrumental/abc_tools.py",
                    "yue2_groove-1.0.25.dist-info/licenses/LICENSE"]
            remove = ["numpy/_core/include/numpy/ndarrayobject.h", "numpy/__init__.pyi",
                      "numpy/tests/test_ctypeslib.py",
                      "yue2_groove/webui/layout.py", "yue2_groove/static/abcjs-basic-min.js"]
            if os.name == "nt":
                remove.append("numpy/_core/lib/npymath.lib")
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
            keep = ["python.exe", "python312.dll", "vcruntime140.dll", "DLLs/_ssl.pyd",
                    "DLLs/_ctypes.pyd", "DLLs/libcrypto-3.dll"]
            remove = ["Scripts/hf.exe", "Scripts/torchrun.exe", "libs/python312.lib",
                      "tcl/tcl8.6/init.tcl", "tcl/tk8.6/tk.tcl", "DLLs/tcl86t.dll",
                      "DLLs/tk86t.dll", "DLLs/_tkinter.pyd", "DLLs/_testcapi.pyd",
                      "DLLs/_ctypes_test.pyd", "include/Python.h"]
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

    @unittest.skipIf(os.name == "nt", "macOS standalone Python layout")
    def test_tk_tests_and_the_unlinked_libpython_are_removed_on_macos(self):
        with tempfile.TemporaryDirectory() as directory:
            prefix = Path(directory)
            site = build.site_packages(prefix)
            site.mkdir(parents=True)
            stdlib = site.parent
            keep = ["bin/python3", "lib/python3.12/lib-dynload/_ssl.cpython-312-darwin.so",
                    "lib/python3.12/lib-dynload/_ctypes.cpython-312-darwin.so",
                    "lib/python3.12/threading.py", "lib/python3.12/encodings/utf_8.py"]
            remove = ["lib/libpython3.12.dylib", "lib/libtcl9.0.dylib", "lib/libtcl9tk9.0.dylib",
                      "lib/tcl9.0/init.tcl", "lib/tcl9/9.0/http-2.10.1.tm", "lib/tk9.0/tk.tcl",
                      "lib/itcl4.3.5/libitcl4.3.5.dylib", "lib/thread3.0.4/libthread3.0.4.dylib",
                      "lib/pkgconfig/python3.pc",
                      "lib/python3.12/lib-dynload/_tkinter.cpython-312-darwin.so",
                      "lib/python3.12/lib-dynload/_testcapi.cpython-312-darwin.so",
                      "lib/python3.12/lib-dynload/_ctypes_test.cpython-312-darwin.so"]
            for name in keep + remove:
                path = prefix / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b"fixture")
            build.prune(prefix)
            for name in keep:
                self.assertEqual((prefix / name).read_bytes(), b"fixture", name)
            for name in remove:
                self.assertFalse((prefix / name).exists(), name)
            self.assertTrue(stdlib.is_dir())

    @unittest.skipIf(os.name == "nt", "symbolic links")
    def test_each_library_keeps_one_file_under_the_name_it_is_loaded_by(self):
        with tempfile.TemporaryDirectory() as directory:
            folder = Path(directory)
            for lib, body in (("libggml-metal", b"metal"), ("libggml", b"ggml")):
                (folder / f"{lib}.1.2.0.dylib").write_bytes(body)
                (folder / f"{lib}.1.dylib").symlink_to(f"{lib}.1.2.0.dylib")
                (folder / f"{lib}.dylib").symlink_to(f"{lib}.1.dylib")
            (folder / "yue-synth").write_bytes(b"program")
            build.collapse_library_links(folder, {"libggml.1.dylib", "libggml-metal.1.dylib",
                                                  "libSystem.B.dylib"})
            self.assertEqual(sorted(p.name for p in folder.iterdir()),
                             ["libggml-metal.1.dylib", "libggml.1.dylib", "yue-synth"])
            self.assertFalse(any(p.is_symlink() for p in folder.iterdir()))
            self.assertEqual((folder / "libggml-metal.1.dylib").read_bytes(), b"metal")

    @unittest.skipIf(os.name == "nt", "symbolic links")
    def test_a_library_loaded_under_two_names_stops_the_build(self):
        with tempfile.TemporaryDirectory() as directory:
            folder = Path(directory)
            (folder / "libggml.1.2.0.dylib").write_bytes(b"ggml")
            (folder / "libggml.1.dylib").symlink_to("libggml.1.2.0.dylib")
            (folder / "libggml.dylib").symlink_to("libggml.1.dylib")
            with self.assertRaises(SystemExit):
                build.collapse_library_links(folder, {"libggml.1.dylib", "libggml.dylib"})

    def test_the_audit_finds_large_identical_copies(self):
        check = load("check_engine")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            big = b"x" * check.DUPLICATE_BYTES
            (root / "a").mkdir()
            (root / "a" / "lib.1.dylib").write_bytes(big)
            (root / "lib.1.2.0.dylib").write_bytes(big)
            (root / "other.dylib").write_bytes(b"y" * check.DUPLICATE_BYTES)
            (root / "small-1").write_bytes(b"z")
            (root / "small-2").write_bytes(b"z")
            self.assertEqual(check.duplicated_files(root),
                             [["a/lib.1.dylib", "lib.1.2.0.dylib"]])

    def test_the_audit_names_windows_libraries_the_package_lacks(self):
        check = load("check_engine")
        with tempfile.TemporaryDirectory() as directory:
            folder = Path(directory)
            (folder / "yue-synth.exe").write_bytes(
                fake_pe(["ggml.dll", "KERNEL32.dll", "MSVCP140.dll", "api-ms-win-crt-heap-l1-1-0.dll"]))
            (folder / "ggml.dll").write_bytes(fake_pe(["VCOMP140.DLL", "nvcuda.dll"]))
            self.assertEqual(check.pe_imports(folder / "ggml.dll"), ["VCOMP140.DLL", "nvcuda.dll"])
            self.assertEqual(check.missing_libraries(folder),
                             ["ggml.dll needs VCOMP140.DLL", "yue-synth.exe needs MSVCP140.dll"])
            (folder / "msvcp140.dll").write_bytes(fake_pe(["KERNEL32.dll"]))
            (folder / "vcomp140.dll").write_bytes(fake_pe([]))
            self.assertEqual(check.missing_libraries(folder), [])

    def test_the_engine_leaves_pytorch_and_its_model_stack_out(self):
        build = load("build_engine")
        self.assertTrue({"torch", "transformers", "safetensors", "gguf"} <= set(build.LEAVES_OUT))
        self.assertTrue({f"{name}; sys_platform == 'never'" for name in ("torch", "transformers")}
                        <= set(build.OVERRIDES))
        self.assertNotIn("torch", build.WARM_IMPORTS)
        self.assertIn("lyric_timing", build.WARM_IMPORTS)
        for platform in ("darwin", "windows"):
            lock = (SCRIPT.parent / "engine-locks" / f"{platform}.txt").read_text(encoding="utf-8")
            for name in ("torch", "transformers", "safetensors", "tokenizers", "sympy",
                         "huggingface-hub", "gguf"):
                self.assertNotIn(f"\n{name}==", lock, platform)
            self.assertIn("\ntiktoken==", lock, platform)

    def test_an_engine_with_pytorch_fails_the_audit(self):
        check = load("check_engine")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            prefix = root / "python"
            python = check.build_engine.interpreter(prefix)
            python.parent.mkdir(parents=True)
            python.write_bytes(b"interpreter")
            site = check.build_engine.site_packages(prefix)
            for package in ("numpy", "tiktoken", "torch"):
                (site / package).mkdir(parents=True)
            (root / "yue2cpp").mkdir()
            with self.assertRaisesRegex(RuntimeError, "torch"):
                check.check(root)


def fake_pe(imports):
    """A 64-bit PE file with one section holding an import table that names *imports*."""
    import struct
    data = bytearray(0x400)
    struct.pack_into("<I", data, 0x3C, 0x40)
    data[0x40:0x44] = b"PE\0\0"
    struct.pack_into("<HH12xH", data, 0x44, 0x8664, 1, 240)
    optional = 0x58
    struct.pack_into("<H", data, optional, 0x20B)
    if imports:
        struct.pack_into("<I", data, optional + 112 + 8, 0x1000)  # import directory
    struct.pack_into("<8sIIII", data, optional + 240, b".idata", 0x200, 0x1000, 0x200, 0x200)
    names = 0x300
    for index, name in enumerate(imports):
        struct.pack_into("<12xI", data, 0x200 + 20 * index, 0x1000 + names - 0x200)
        data[names:names + len(name)] = name.encode()
        names += len(name) + 1
    return bytes(data)


def load(name):
    import sys
    sys.path.insert(0, str(SCRIPT.parent))
    module_spec = importlib.util.spec_from_file_location(name, SCRIPT.parent / f"{name}.py")
    module = importlib.util.module_from_spec(module_spec)
    module_spec.loader.exec_module(module)
    return module


if __name__ == "__main__":
    unittest.main()

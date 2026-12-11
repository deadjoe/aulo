# Desktop package audit — 2026-12-12

## Scope

The baseline is Aulo 0.8.4, commit `b7c385c`, including the macOS DMG and the Windows NSIS installer built from the release tag. This audit concerns distributed files, not user models or library data. The update pins GROOVE 1.0.18 while keeping YuE2 0.1.6, yue2.cpp source `e8b39f7`, the dependency locks, and all model download URLs and hashes unchanged. GGUF release archives are rebuilt upstream, so the 1.0.18 archives have newly verified hashes.

## Conservative removals

- macOS Python aliases: the DMG contains three byte-identical 18,073,984-byte executables (`python`, `python3`, `python3.12`), because bundle resource copying dereferences links. Keep a real `python3`, Aulo's existing entry point; remove the two aliases before bundling. Keep `libpython` and standard-library runtime support.
- Torch protobuf compiler: `protoc` and its versioned alias total 7,959,040 bytes on macOS. They compile protobuf source and are not used by Aulo's inference path. Keep `torch_shm_manager`, Torch's shared libraries, and all Python modules.
- GROOVE's Gradio interface and static assets: Aulo calls the adapter directly and does not import Gradio. Remove only `yue2_groove/webui` and `yue2_groove/static` (863,268 bytes in the macOS baseline). Keep examples and vendored helpers needed by instrumental generation, lyric timing, and the package license notices.

Large inference libraries are not removed based on size alone. In particular, Windows CUDA DLLs required by yue2.cpp, macOS Metal libraries and their loader names, Torch's runtime, and transitive Python dependencies remain. Models, original user songs, and the installed application are not modified by the audit.

## Windows baseline

The 0.8.4 NSIS installer is 691,702,199 bytes; its extracted payload is 1,693,229,862 bytes (including installer support files). The largest files are `cublasLt64_12.dll` (674.67 MB), `ggml-cuda.dll` (121.21 MB), and `cublas64_12.dll` (113.72 MB). These are inference libraries and remain. The Vulkan plugin and CPU backend variants also remain rather than changing backend discovery in this maintenance update.

The payload contains 46,423,180 bytes of `.lib` files, 1,130,496 bytes of console wrappers under Python's `Scripts`, and a 2,809,856-byte `protoc.exe`. `.lib` files are MSVC linker inputs, not dynamically loaded DLLs; Aulo's Windows path uses prebuilt GGUF binaries and never compiles Torch extensions. Remove these link inputs and wrappers, but retain every DLL/PYD and all runtime modules. The final installed Windows runtime must pass the same checks after removal.

## Verification

`runtime/tests/test_engine_packaging.py` exercises preservation of runtime helpers and score data, as well as materializing Python before deleting the alias target. Both packaging workflows audit their final bundle or installed copy with `scripts/check_engine.py`, including isolated imports, a Python child process, instrumental score conversion and style deduplication, runtime metadata and the private bridge probe. Their separate JSON artifacts record every engine file and its size. CPU-only CI probes do not establish Windows GPU generation; that remains a manual test.

The locally built macOS DMG shrank from 218,082,919 to 200,369,356 bytes (17.71 MB, 8.1%). The app's logical file total shrank from 806,070,277 to 761,100,660 bytes (44.97 MB, 5.6%). These are decimal MB and compare the downloaded 0.8.4 release against the local 0.8.5 development build; CI packaging can differ slightly. Compressed savings are measured separately from removed file sizes.

Windows baseline extraction and final installer validation, plus real local generation, are in progress. This draft does not yet claim those checks passed.

# Desktop package audit — 2026-12-12

## Scope

The baseline is Aulo 0.8.4, commit `b7c385c`, including the macOS DMG and the Windows NSIS installer built from the release tag. This audit concerns distributed files, not user models or library data. The update pins GROOVE 1.0.18 while keeping YuE2 0.1.6, yue2.cpp source `e8b39f7`, the dependency locks, and all model download URLs and hashes unchanged. GGUF release archives are rebuilt upstream, so the 1.0.18 archives have newly verified hashes.

## Conservative removals

- macOS Python aliases: the DMG contains three byte-identical 18,073,984-byte executables (`python`, `python3`, `python3.12`), because bundle resource copying dereferences links. Keep a real `python3`, Aulo's existing entry point; remove the two aliases before bundling. Keep `libpython` and standard-library runtime support.
- Torch protobuf compiler: `protoc` and its versioned alias total 7,959,040 bytes on macOS. They compile protobuf source and are not used by Aulo's inference path. Keep `torch_shm_manager`, Torch's shared libraries, and all Python modules.
- GROOVE's Gradio interface and static assets: Aulo calls the adapter directly and does not import Gradio. Remove only `yue2_groove/webui` and `yue2_groove/static` (863,268 bytes in the macOS baseline). Keep examples and vendored helpers needed by instrumental generation, lyric timing, and the package license notices.

Large inference libraries are not removed based on size alone. In particular, Windows CUDA DLLs required by yue2.cpp, macOS Metal libraries and their loader names, Torch's runtime, and transitive Python dependencies remain. Models, original user songs, and the installed application are not modified by the audit.

## Verification

`runtime/tests/test_engine_packaging.py` exercises preservation of runtime helpers and score data, as well as materializing Python before deleting the alias target. Both packaging workflows audit their final bundle or installed copy with `scripts/check_engine.py`, including isolated imports, a Python child process, instrumental score conversion and style deduplication, runtime metadata and the private bridge probe. Their separate JSON artifacts record every engine file and its size. CPU-only CI probes do not establish Windows GPU generation; that remains a manual test.

The locally built macOS DMG shrank from 218,082,919 to 200,369,356 bytes (17.71 MB, 8.1%). The app's logical file total shrank from 806,070,277 to 761,100,660 bytes (44.97 MB, 5.6%). These are decimal MB and compare the downloaded 0.8.4 release against the local 0.8.5 development build; CI packaging can differ slightly. Compressed savings are measured separately from removed file sizes.

Windows baseline extraction and final installer validation, plus real local generation, are in progress. This draft does not yet claim those checks passed.

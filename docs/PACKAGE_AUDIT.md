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

The macOS DMG itself was mounted read-only and passed the final engine audit. The bundled runtime also generated four real 48 kHz stereo FLAC files on an M1 Max:

| Backend       | Ordinary song | Instrumental | Additional checks                                               |
| ------------- | ------------- | ------------ | --------------------------------------------------------------- |
| PyTorch / MPS | 44.919 s      | 84.959 s     | Three lyric lines aligned successfully                          |
| GGUF / Metal  | 48.559 s      | 77.239 s     | Conversion and generation used the packaged Python and binaries |

These are audio durations, not generation times or performance benchmarks. All four files decoded to finite, non-silent samples. Both instrumental requests contained exactly one `Instrumental` marker and completed the score-transfer path without fallback. The evidence establishes functioning generation and helpers after pruning, not perceptual quality or guaranteed absence of vocals.

The Windows baseline was extracted and inventoried; it contains no model checkpoints, generated audio, Git workspace, or `node_modules`. The reviewed removals total 51,235,463 bytes before compression. Both platform workflows publish the final per-file inventory separately from the installer, and the Windows workflow audits the copy installed by NSIS before testing uninstall. Refer to the PR's packaging runs for final CI artifact sizes and outcomes. Windows GPU generation remains a manual test on the owner's RTX 2070 PC.

Local checks: frontend tests and build; Rust tests and Clippy; bridge and packaging tests. No user-interface code changed. The installed 0.8.4 app and user library were left intact; the development engine was rebuilt in the PR worktree.

# Desktop package audit — 2026-12-21

## Baseline

Aulo 0.9.5 (`c260385`), measured read-only on an installed copy on an M1 Max and, for Windows, from the locked wheels and GROOVE 1.0.21's yue2.cpp `dda3571-g1` archive. The macOS app is 774.6 MB in 11,923 files; its DMG is 202,797,289 bytes (UDZO, zlib). Torch is 495.5 MB of it (`libtorch_cpu.dylib` alone 386.0 MB) and stays: lyric timing for videos runs in PyTorch.

## Changes

- Disk image: the same app recompressed as ULMO (LZMA) was 122,025,134 bytes (−39.8%), against 155,748,365 for UDBZ and 166,201,247 for ULFO. Its first mount took 7.6 s instead of 5.1 s; an installed app is unaffected.
- macOS duplicates: yue2.cpp's `libggml`, `libggml-base`, `libggml-cpu`, `libggml-metal` and `libggml-blas` were each three identical files (15,863,696 bytes wasted), because the archive's version links became copies. Only the name the programs load is kept.
- Unlinked or unused runtime files: `libpython3.12.dylib` (18,057,008 bytes; `otool -L` found no file linking it, `bin/python3` is static), Tcl/Tk with `_tkinter` (7,960,550 bytes on macOS; on Windows about 6.6 MB and 1,265 files of `tcl/` plus `tcl86t.dll` and `tk86t.dll`), and CPython's `_test*` extensions.
- Windows: `ggml-vulkan.dll` (41,037,312 bytes, about 4.8 MB compressed). Aulo only accepts NVIDIA cards of compute capability 7.5 or newer, which always use CUDA.
- The app binary is built with link-time optimisation, one codegen unit and stripped symbols.

## Not changed

NVIDIA's `cublasLt64_12.dll` (674.7 MB), `cublas64_12.dll` (113.7 MB) and `ggml-cuda.dll` (165.8 MB) make up most of the Windows installer. They are redistributed unmodified and `cublas64_12.dll` imports `cublasLt64_12.dll`, so they stay. Windows' CPU-only PyTorch (about 500 MB installed) is imported only because `yue2.pipeline`, which the GGUF path uses for its plan object, imports torch at the top; removing it needs a GROOVE change first. Precompiled bytecode (57.4 MB on macOS) stays, since it saves compiling at every start and is already limited to modules the engine imports.

## Windows engine without PyTorch — 2026-12-25

GROOVE 1.0.24 records a GGUF run without importing torch (`adapter.TextPlan`, byte-identical to upstream's `SymbolicPlan` files, checked by GROOVE's contract tests). The Windows engine now leaves out torch, transformers, safetensors, huggingface-hub, tokenizers, sympy, networkx and gguf: its lock went from 47 packages to 12 (numpy, soundfile, tiktoken and their small dependencies). Through Aulo's bridge with stub yue2.cpp binaries and these packages blocked from import, a sung song and an instrumental completed, and every file they wrote matched the same run with PyTorch installed byte for byte, apart from the wall-clock `e2e_seconds` in `result.json`. `scripts/check_engine.py` fails a Windows engine that contains any of the packages above. Installer size: see the PR's packaging run.

## No PyTorch on either platform — 2026-12-31

GROOVE 1.0.25 times lyric lines in yue2.cpp (`yue-attend`), so the macOS engine no longer needs PyTorch, which it carried only for that pass. Both engines now have the same twelve Python packages (macOS lock: 46 packages to 12). Measured on the packaging runners at this branch:

|                          | Before (0.9.6, runs 52239401108 / 52239401111) | After                            |
| ------------------------ | ---------------------------------------------- | -------------------------------- |
| macOS engine             | 709,274,537 bytes, 11,705 files                | 65,826,116 bytes, 1,325 files    |
| macOS disk image (ULMO)  | 112,481,805 bytes                              | 19,760,240 bytes                 |
| Windows installed engine | 1,048 MB                                       | 1,048,486,967 bytes, 1,374 files |
| Windows installer        | 626,215,723 bytes                              | 626,234,847 bytes                |

Windows was already without PyTorch (2026-12-25); its installer grows by the `yue-attend` program. Its size is still mostly NVIDIA's CUDA libraries (see Not changed).

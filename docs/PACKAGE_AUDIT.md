# Desktop package audit

What Aulo's packages hold, what was taken out and why. The checks that keep it so are in
`scripts/check_engine.py` (see [engine](ENGINE.md#package-contents)); each packaging run also
uploads a per-file inventory of the engine.

## Sizes (0.9.10)

| Package                                   | Size     |
| ----------------------------------------- | -------- |
| macOS disk image (ULMO)                   | 20.1 MB  |
| macOS update (`.app.tar.gz`)              | 28.3 MB  |
| Windows installer                         | 626.4 MB |
| Windows update (without `engine/yue2cpp`) | 22.4 MB  |
| Windows engine files, downloaded by hash  | 968 MB   |

From _Check release_ for 0.9.10. The macOS engine is about 66 MB in 1,325 files; the
Windows installed engine about 1,048 MB in 1,374 files.

## Taken out

- **PyTorch and YuE2's model stack** (torch, transformers, safetensors, huggingface-hub,
  tokenizers, sympy, networkx, gguf) on both platforms. GROOVE 1.0.24 records a GGUF run
  without torch (`adapter.TextPlan`, byte-identical to upstream's `SymbolicPlan` files),
  and GROOVE 1.0.25 times lyrics in yue2.cpp (`yue-attend`). Both locks went to the same
  twelve packages (macOS from 46, Windows from 47). The macOS engine went from 709 MB to
  66 MB and its disk image from 112.5 MB to 19.8 MB (2026-12-31).
- **Disk image compression**: ULMO (LZMA) instead of UDZO: −40% for the same app; its
  first mount takes a couple of seconds longer, an installed app is unaffected.
- **Copies made by bundling**: Tauri dereferences links, so Python's aliases and
  yue2.cpp's versioned `libggml*` names became full copies. Only the name that is loaded
  is kept.
- **Files nothing loads**: `libpython3.12.dylib` (`bin/python3` is static), Tcl/Tk and
  `_tkinter`, CPython's `_test*` extensions, GROOVE's Gradio interface and static files,
  packaging tools, test suites, headers, console scripts, and on Windows `.lib` linker
  inputs and `Scripts` wrappers. Bytecode is kept only for modules the engine imports.
- **Windows `ggml-vulkan.dll`** (41 MB): Aulo accepts only NVIDIA cards of compute
  capability 7.5 or newer, which always use CUDA.
- **The app binary** is built with link-time optimisation, one codegen unit and stripped
  symbols.

## Kept

NVIDIA's `cublasLt64_12.dll` (675 MB), `cublas64_12.dll` (114 MB) and `ggml-cuda.dll`
(166 MB) are most of the Windows installer. They are redistributed unmodified and
`cublas64_12.dll` imports `cublasLt64_12.dll`, so they stay. Updates avoid downloading them
again: the update installer leaves out `engine/yue2cpp`, and only files whose hash changed
are fetched (about 170 MB for a new yue2.cpp build, mostly `ggml-cuda.dll`; about 800 MB
for a new CUDA version).

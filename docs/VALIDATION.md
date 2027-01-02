# Validation record

## One-piece long songs on 8 GB graphics cards (GROOVE 1.0.26) — 2027-01-02

- On an 8 GB graphics card GROOVE caps yue2.cpp's context at 12 288 tokens, and yue2.cpp rendered the acoustic stage in chunks that size allows, joined as they were: the join fell about three minutes into a song and could be heard there (GROOVE issue #36). GROOVE 1.0.26 pins yue2.cpp `dda3571-g3`, whose patch 0004 adds `--acoustic-max-seq`: after the semantic stage, which needs two cache sets under guidance, the acoustic stage grows one set to twice the cap (24 576 at most) in the same memory, and renders the song in one chunk as on a large card. GROOVE passes the flag itself whenever it caps the context, so Aulo's bridge is unchanged.
- GROOVE's checks (in its own repository): on CPU with the Q8_0 model, a capped run with the patch is byte-identical to an uncapped run, both generating and replaying; CI builds the three platform packages.
- Nothing else in the engine changes: GROOVE 1.0.26's other changes are in its web UI. Both platforms take yue2.cpp's packages from GROOVE 1.0.26 (macOS `c150076b…`, Windows `cbcae73c…`).
- Not tried yet: a long song on the RTX 2070 (8 GB), which is the case this fixes.

## Lyrics in videos on Windows; no PyTorch on either platform (GROOVE 1.0.25) — 2026-12-31

- GROOVE 1.0.25 times lyric lines in yue2.cpp (`yue-attend`, its patch 0003 to the pinned yue2.cpp, now `dda3571-g2`) instead of PyTorch. PyTorch was in the macOS engine only for that pass, so both engines now leave out torch, transformers, safetensors, huggingface-hub, tokenizers, sympy, networkx and gguf: the macOS lock goes from 46 packages to 12, the same twelve as Windows. The engine-audit advisory for transformers 5.24.1 no longer applies and its entry is removed from `scripts/engine-locks/audit-ignore.txt` (now empty).
- The engine plan has no PyTorch engine and no `lyric_timing` flag any more: Lyrics in videos is offered on every supported computer, Windows included. The bridge's probe reports `metal` or `cuda` with the GGUF engine and nothing else; a missing yue2.cpp is a damaged install. The PyTorch model manifest (`manifests/music-models.json`) and its refresh script are gone, since no plan downloads it.
- GROOVE's checks (in its own repository): yue-attend matches its PyTorch attention pass exactly on a tiny random model and within 1e-4 on weights; on the real Q8_0 model, a generated 40 s song's six line times came out identical to the PyTorch pass. On a 64 GB M1 Max, eight songs (403 lines): 382 line starts identical to GROOVE 1.0.24, no line shown or hidden differently, worst 1.68 s; 46 s for all eight instead of 118 s, 4.7 GB peak instead of 9.2 GB.
- Through Aulo's bridge in an environment with only the engine's twelve packages (no torch, transformers or gguf) and a locally built yue2.cpp at `dda3571-g2`: the `lyrics` command timed that 40 s song with the downloaded GGUF files; all six lines identical to the PyTorch result.
- Rust tests, clippy and rustfmt (Linux), component tests and production build, Prettier, runtime unit tests. Not tried yet: the packaged apps on the M1 Max and on the RTX 2070.

## Engine audit: one accepted advisory — 2026-12-31

- `transformers` 5.24.1 has GHSA-p9cj-vqc4-6qf6 (CVE-2026-145808): the `transformers serve` HTTP server loads any model a client asks for. The engine ships no `transformers` command (the build keeps only `bin/python3`), and neither Aulo's bridge nor GROOVE starts that server, so it is accepted in `scripts/engine-locks/audit-ignore.txt` instead of moving off GROOVE's validated 5.24.1. The fix (5.25) needs huggingface-hub 2.4+, which GROOVE's Gradio 6.17.3 does not allow; it comes with a later GROOVE release.
- `scripts/audit_engine.py` runs pip-audit on both locks with only the listed advisories accepted. An entry names one exact version; when no lock pins it any more the audit fails, so the entry is removed with the upgrade. Checked: passes with the entry; fails with the entry removed (the advisory is reported) and with the entry set to another version (stale). `runtime/tests/test_engine_audit.py` covers the parsing and the stale check offline.

## Polish batch 2 — 2026-12-30

- A failed song's page leads with Try again (it showed a greyed-out Play, with Try again only in the list) and then shows the new attempt; a song being made leads with Stop. The extra "another version" button is gone from a failed song's page, where it repeated Try again.
- An empty library, workspace or playlist shows its welcome without search and filters. A search or filter that matches nothing says so ("No songs match “…”.") instead of "0 songs".
- Selecting the first song no longer moves the list up 8 px (the selection bar matches the toolbar's height); the song page's copy-styles button lines up with the styles text.
- Component tests for Try again from the song page (follows to the new attempt, then Stop cancels it), the empty workspace without search, and the no-match message; `npm run check` and Prettier. Browser-preview screenshots at 1440×900 with temporary fixtures that were not committed. Not tried in the native window.

## Polish batch 1 — 2026-12-30

- Song and collection menus open below, above, or beside their button so they always fit the window, scrolling only in a very short one (`placeFloating`, unit-tested). Before, a song menu from a row in the middle of a 900 px window ran off the bottom.
- The library toolbar keeps its height when it wraps on a narrow window (it was drawn over the first day's songs at 960 px); the song page's left column fits Play and its five buttons on one row at 1440 px; a typed song title reads as text, not as a hint.
- `npm run check` and browser-preview screenshots at 1440×900, 1440×700 and 960×700, with temporary fixtures that were not committed. Not tried in the native window.

## One create panel — 2026-12-30

- Simple mode removed: it sent the same style and lyrics as Advanced and only hid the voice, levels, title and lyrics tools. Create now has one panel, and a song is made with exactly what the panel shows.
- Component tests: no mode tabs; every control visible; Instrumental disables Lyrics; unsent text is remembered; Create sends the voice and levels the panel shows; Reuse settings brings back every choice; an example sets the voice back to Auto so its own voice words apply.
- `npm run check` (tests and production build) and Prettier. Browser-preview screenshots of the empty panel and of an example, with temporary fixtures that were not committed. Not tried in the native window.

## The Windows engine without PyTorch (GROOVE 1.0.24) — 2026-12-25

- GROOVE 1.0.24 records a GGUF run without importing torch. Its plan object came from `yue2.pipeline`, which imports torch at the top; GROOVE now saves it with `adapter.TextPlan` when torch is missing, and its contract tests compare the files with upstream's `SymbolicPlan` byte for byte. Nothing changes where torch is installed, so the macOS engine is the same.
- The Windows engine leaves out torch, transformers, safetensors, huggingface-hub, tokenizers, sympy, networkx and gguf (lock: 47 packages to 12). The bridge's probe reports `torchVersion: null` there and finds the card with `nvidia-smi`; the problem report says "no PyTorch".
- Through the bridge, with stub yue2.cpp binaries and those packages blocked from import: a sung song (score written, checked and rewritten as usual) and an instrumental (GROOVE's score transfer) completed. Every file both wrote matched the same run with PyTorch installed, except the wall-clock `e2e_seconds` in `result.json`.
- Not tried yet: the packaged Windows app on the RTX 2070.

## GROOVE 1.0.23: Windows engine brings its own Visual C++ runtime — 2026-12-22

- yue2.cpp's Windows programs load Microsoft's Visual C++ runtime (`msvcp140.dll`, `vcruntime140.dll`, `vcruntime140_1.dll` and OpenMP's `vcomp140.dll`). The package before 1.0.23 carried only NVIDIA's CUDA runtime, so `yue-synth` started only where the Visual C++ Redistributable happened to be installed (CI runners and most developer PCs, not a fresh Windows). GROOVE 1.0.23's Windows package carries those libraries, and Aulo's Windows engine now takes it. The yue2.cpp build (`dda3571-g1`), the macOS package (still 1.0.21's), the models, the dependency locks and the YuE2 commit do not change, so nothing is downloaded again.
- `scripts/check_engine.py` reads the import table of every program and library in `engine/yue2cpp` and fails if one loads a DLL that is neither in the package nor part of Windows. Against 1.0.21's Windows package it names exactly the four missing libraries above.
- GROOVE 1.0.23 keeps a failed yue2.cpp run's last lines beside its message; the bridge reads them, so a failed allocation that came before a model "cannot load" is reported as memory, not as damaged models.
- Not tried yet: the packaged Windows app on a fresh Windows and on the RTX 2070.

## Style influence 50 renders at guidance 2.25 — 2026-12-21

- The default Style influence now asks for guidance 2.25 instead of 1.5; Strict is 3.0 instead of 2.0. Nothing else changes: same GROOVE 1.0.22, yue2.cpp build, models and locks.
- Chosen from a blind test with the bundled engine: nine detailed styles, guidance 1.5, 2.25, 3, 4.5 and 6, two takes each with the same scores. 2.25 followed the description best (0.753 against 0.713 for 1.5; better in 8 of 9 styles, mostly in instruments). Lyrics heard, variety within a song and loudness range showed no measurable loss. 3.0 was no better and made takes more alike; 6.0 lost about a fifth of the loudness range. A judge model listened (Qwen3-Omni, examined on real clips first); musical quality was not judged.
- Generation time per second of audio is unchanged (paired, within 2%): guidance was already on at 1.5, so the work per song is the same, and so is memory.
- Real songs with the bridge and the macOS engine on a 64 GB M1 Max: a 2:17 sung song at the default in 132 s (133 s before), its request and `config.json` record guidance 2.25. Instrumentals: GROOVE's 12 instrumental styles at the old and the new guidance, same seed per style, judged blind for any voice in four 30-second windows: a voice in 6 of 12 at both, in 18 of 48 windows at both. Style by style it moved both ways (smooth jazz lost its voice, synth pop gained a little), so instrumentals keep the same guidance as sung songs. Render times matched.
- Not tried yet: the packaged apps, and Windows.

## GROOVE 1.0.22 and a check of every link to it — 2026-12-18

- GROOVE 1.0.22 records in a song's `config.json` how each part was rendered, and any fallback from abm3 to midpoint. The yue2.cpp build (`dda3571-g1`), the models, the dependency locks and the YuE2 commit do not change, so nothing is downloaded again.
- Compared with GROOVE's source: versions, yue2.cpp files, YuE2 commit, dependency overrides and locks, sampling defaults (only the score's room differs, 5000 tokens instead of 4096, on purpose), ODE steps, memory guards, the small context, the calls the bridge makes, the files GROOVE leaves with a song, and licence texts.
- Fixed: a cut-off, overwritten or empty model file was reported as an unknown failure, because the patterns did not match what yue2.cpp prints. It now asks for the models to be checked. Seen with a cut-off and an overwritten GGUF file through the bridge and the built engine; the new out-of-memory texts are taken from yue2.cpp and its ggml, not from a real failure.
- Fixed: `YUE2_GROOVE_*` settings of a person's own GROOVE no longer reach Aulo's engine. The engine build now fails if GROOVE wants another yue2.cpp version, small context or lyric timing format than Aulo.
- Real songs with the bridge and the rebuilt macOS engine on a 64 GB M1 Max: a 2:17 song in 133 s and its 24 lyric lines in 16 s, a 3:49 song in 240 s, a 2:30 instrumental in 148 s, and a song stopped while rendering (0.6 s, no process left). With the 8 GB context the 3:49 song was rendered in two parts. No fallback in any of them.
- Not tried yet: the packaged apps, and Windows.

## Scores that finish — 2026-12-16

- YuE2 writes a score before it sings. At GROOVE's 4096-token limit, 6 of 24 scores for a 59-line song were cut off, and none of 48 for three shorter songs. Given more room, all 6 ended by themselves 25 to 129 tokens later. Aulo never checked this for sung songs; instrumentals already did.
- Draft songs (8 ODE steps, one request): of 6 made from cut-off scores, 2 stopped almost abruptly and one of those ran into the six-minute limit; all 4 from finished scores ended properly. The 3 weakest, made again from finished scores, ended properly. Endings were judged by loudness, not by listening.
- The limit is now 5000 tokens, and a score that is still unfinished or empty is written once more with the next seed.
- Checked with the bridge and the bundled macOS engine (GGUF, 8 ODE steps): a song whose score always fitted gets exactly the same 7117 music tokens as the old single call; the long song's score finishes at 4213 tokens; with the old limit forced, the rewrite finishes and is sung; a real library request whose score was cut off runs past 5000 too and is fixed by the rewrite. Lyric timing works on all of them. Writing the score separately loads the model once more, about 0.4 s on an M1 Max.
- With the 8 GB context (simulated on the Mac) the long song gets 285 s instead of 290 s, because its finished score is longer. Scores under 4096 tokens leave more room than before.
- Not tried yet: Windows, and the packaged app.

## Instrumentals through GROOVE 1.0.16 — 2026-12-08

- The engine installs GROOVE 1.0.16 (from 1.0.10) and the yue2.cpp files attached to its release. The yue2.cpp pin is unchanged (e8b39f7); the release workflow rebuilt the files, and the Windows archive holds the same 25 files as 1.0.10's. The engine locks do not change, because GROOVE is installed without its dependencies. The model manifests only record the new version, so installed models stay ready and nothing is downloaded again.
- Instrumentals now go through GROOVE's INSTRUMENTAL, which follows the recipe in upstream's yue2-music skill: YuE2 writes the score, its vocal line moves to the instruments, and that score is rendered. If a score is cut off or cannot be converted, it is written once more with the next seed; if that fails too, GROOVE's plain recipe is used. `instrumental.json` and the planned score are saved with the song.
- GROOVE's two blind listening rounds (deadjoe/yue2_groove#24, 12 styles, same seed): a voice was heard in 5 of 12 songs, against 8 of 12 with the plain recipe that Aulo used before. Ambient, EDM and epic trailer styles still leak. Aulo already renders at CFG 1.5 (the default Style influence), which the second round found slightly better than CFG off (5 against 7 of 10). The Create note says a voice can still slip in, and to create the song again if it does.
- Bridge tests: the score request is made from the style as written, with no words; GROOVE's prepare gets the cancel check, the token reports and one re-plan; the saved files go into the song's folder; the song budget and the render use the prepared score; stopping while the score is written marks the song as stopped. A check with the real GROOVE 1.0.16 module (YuE2's planning and rendering faked) moved all 56 vocal notes of GROOVE's example score and wrote `instrumental.json` and `instrumental/plan.abc` next to the audio.
- The engine build checks that GROOVE's score helpers shipped, by converting GROOVE's example score after pruning.
- Not tried yet: a real instrumental in an installed Aulo on a Mac (both engines) and on Windows.

## Transformers 5 in the engine — 2026-12-07

- The engine locks take Transformers 5.24.1 in place of YuE2's 4.57.6 pin, Hub 1.33.0 and tokenizers 0.23.3, and leave out accelerate, which YuE2 declares but never imports; the same overrides as GROOVE (deadjoe/yue2_groove#21). `pip-audit` finds no known vulnerabilities in either lock, so `security.yml` no longer accepts any.
- Same song on a Mac with the installed engine and with a copy changed only in these packages (official weights, MPS, same request and seed): ABC tokens, semantic tokens, latents and the audio file are byte-identical; only timing metadata differs, and stage times match within noise.
- On CPU, a tiny YuE2 and VAE give bit-identical weights, logits, sampled tokens, latents and audio under 4.57.6 and 5.24.1, with or without accelerate. YuE2 0.1.6's own tests fail only on Hugging Face `StaticCache`/`generate()` interoperability, which GROOVE and Aulo do not use.

## Journey leftovers — 2026-12-07

- Unsupported computers: the sidebar badge no longer says "Check the music models" when there is no engine plan; component test.
- Launch: while the first engine check runs, Create says "Getting the music engine ready…" (text and button tooltip); covered in the slow-first-check App test.
- Try again replaces the failed attempt, which moves to Aulo's Trash with its failure record; Rust test for which songs qualify, App test for the call.
- Downloads say which folder they went to and offer Show in Finder / File Explorer for the saved file (kept on the native side, never passed from the interface); Rust and App tests.
- A song that finds the models damaged clears the recorded verification on disk, so a restart asks for a check; Rust test.
- Settings › Storage says what removing the app leaves behind; component test.
- macOS: closing the window hides it, the Dock icon brings it back; opened from a read-only disk image or an App Translocation path, Aulo asks to be moved to Applications first. Path logic unit-tested; the macOS-only wiring is compiled by CI, not tried by hand.
- Simple mode's description hint is written as comma-separated tags, the form YuE2 learned styles in.

## Problem report, failures, creating time, Windows paths — 2026-10-19

- Native tests: each engine failure reason has its own message and unknown reasons stay unknown; finishing keeps the stage a song stopped in; older records without timing or reason still load; the usual time per song is the middle of the last five finished songs made by the same engine, and another engine's pace never sets the time left; the small context allows about 4:50; nvidia-smi output gives the largest card and its driver; Windows models always get an ASCII path for accounts named in Chinese, Japanese, Korean and accented Latin, and other systems keep theirs; the problem report has its six sections, writes dates in UTC, describes songs without their words, and names neither the home folder nor the account.
- Bridge tests: failures are told apart (too-long lyrics, CUDA and yue2.cpp out of memory, an old driver, a non-ASCII path, a damaged model folder, a model file gone missing) and the reason is sent with the failure.
- Component tests: the clock and time left under a song being made, the note while there is no song to go by, and the lyrics length note.
- Not covered: the reasons against real failures on real hardware (the patterns follow the error texts in GROOVE, PyTorch and yue2.cpp); the ProgramData folder on a real Windows account with a non-ASCII name.

## One set of models, Windows engine — 2026-10-19

- Native tests: a plan once found never changes during a run; a computer without one is looked at again after 30 seconds or at once on Check again. Moving to a new model set reuses files of the same place and size, leaves a changed file to be downloaded, and deletes the earlier folder; clearing old sets keeps the folder in use and removes a link without following it.
- Component tests: setup shows no models step on an unsupported computer, and the models panel offers no download or folder when there is no plan.
- `scripts/build_engine.py` now installs PyPI's CPU-only Torch on Windows and refuses a CUDA build. The Windows engine build itself has not been run yet.

## Engine plan — 2026-10-19

- Native tests cover the plan for Macs of 4, 8, 12, 15.6, 32 and 64 GB, Windows cards of 6 to 32 GB and none, and other computers; the probe reports missing GGUF binaries as a damaged install; the one-time preparation note is required only for GGUF and only for the same models. Bridge tests: the planned engine is used and never swapped, preparation requests and the preparation itself.
- On a 64 GB Apple silicon Mac with the engine forced to GGUF (`AULO_FORCE_ENGINE=gguf`) and GROOVE's pinned macOS yue2.cpp binaries, from locally converted GGUF files: the resident GGUF engine made a song in 107 s (48.6 s of audio), stopped a second one 11 s in, and made a third in 83 s. The PyTorch engine took about 193 s for a song of similar length on the same Mac.
- With only the GGUF model set downloaded and checksum-verified (4.34 GB: the two published GGUF files, tokenizer, configs, licences; no safetensors, no conversion), the forced GGUF engine made songs in 86 s and 82 s and stopped one 11 s in.
- Model sets: a test checks that each engine's manifest holds only its own weights (two safetensors, or two GGUF files plus the tokenizer).
- Not covered: a real 16–24 GB Mac (simulated on a 64 GB Mac: PyTorch ran out of memory under a 16 GB Mac's 8.53 GiB MPS cap and peaked at 9.96 GiB under a 24 GB Mac's 12.8 GiB; the GGUF engine's whole-process footprint peaked at 7.78 GiB with the full context and 5.24 GiB with the small one), Windows, and the small context on a real 8 GB card. 8 GB Macs are not supported.

## Lyrics and styles tools — 2026-10-19

- Native tests: saving the same words moves them up instead of repeating, empty or oversized text is refused, lists stay at 200, deleting and the file round trip.
- Component tests: no style chips in Advanced; Undo/Redo across typing and sections; New draft keeps the old lyrics in Saved lyrics; deleting asks first; picking loads; full-screen editing returns with Escape; Save, Clear, Undo changes and Saved styles; undo grouping.
- Reviewed in a browser preview: the toolbars, the Saved lyrics list and the full-screen editor.

## Covers — 2026-10-19

- `cover.test.ts`: styles map to their compositions (specific genres before broad ones), covers are stable per song and vary between songs and for unknown styles, and nothing a person wrote reaches the SVG markup.
- Tagging tests: MP3 and M4A (macOS) carry the title and cover and keep a single cover when written twice; only PNG covers under 4 MB are accepted; an unusual file is an error, not a crash. On a real 3:57 song, a tagged FLAC decoded sample for sample like the original (`live_flac_tags_carry_title_and_cover`), and `live_exports_every_format` still produced playable files of the full length. lofty 0.22 corrupted the first audio frame of FLAC files without a padding block; 0.25 is used.
- The covers were reviewed in a browser preview (setup, library list) with temporary songs that were removed. The canvas PNG step was measured in Chromium (about 0.1 MB, under 0.1 s per cover); it has not been exercised in the macOS app's own web view by hand.

## Follow-up review — 2026-10-19

- Removing models: the idle engine is now forgotten only after it has exited, so waiting for it (removal, Free up memory now) waits for the real exit; after any removal attempt the model state is read back from disk, so a half-finished removal is never treated as ready (`a_removal_that_stops_halfway_never_leaves_the_models_ready`).
- `create_song` applies the same hardware rule as the creation status, so Create another version cannot bypass it.
- Downloads and problem reports are written only where the person chose in a save window that Aulo opens natively; the interface can no longer name a path, and the webview lost the save-dialog permission. Chosen names always end in the format (`saved_files_always_end_in_their_format`).
- Permanent delete, Empty Trash and restore report exactly which songs succeeded; component tests cover partial failure.
- "Memory freed." appears only after the engine has exited.

## Settings — 2026-10-19

- Native tests: settings defaults, damaged and out-of-range files, round trip; damaged or newer settings, saved lyrics and collections files are kept aside byte for byte and saving works again; the idle-engine decision (keep loaded, unload after 10 minutes, unload now); Trash expiry including a clock set back; model removal deletes only Aulo's folder, keeps a chosen folder and does not follow a link; storage separates songs from the Trash and does not follow links; the problem report removes written lines and states what it leaves out.
- Component tests: every section; saving a choice and putting it back when saving fails; Free up memory only while memory is held and nothing is being made; Empty Trash and Remove only after an in-panel confirmation; the problem report saved where chosen; one notification per finished song and none for songs already done; ⌘, and Escape.
- A read-only check on a real data folder matched song and Trash counts and sizes to the records. The panel was reviewed in a browser preview with temporary fixtures, which were removed. System notifications, the engine unloading in the running app and model removal on a real installation were not exercised by hand.

## Reliability review — 2026-10-19

An outside review's findings were checked against the code; each was reproduced or confirmed by reading the code path before it was fixed.

- Saving: user changes are undone and reported when their record cannot be written (`changes_that_cannot_be_saved_are_undone`); a song whose audio finished but whose record was not saved is restored as completed at startup (`finished_audio_whose_record_was_not_saved_is_recovered`).
- Library refresh after setup: a hook test reproduces a song finishing while setup is open and confirms the library now shows the stored state; the test fails on the previous code.
- Setup: "You’re all set" and Start creating appear only when the creation status (models, engine and computer) is ready.
- Bytecode: with `-I`, `PYTHONDONTWRITEBYTECODE` was ignored and the bundled Python wrote `__pycache__` (reproduced); the engine now runs with `-B`, checked by a test that runs Python.
- Cancel before start: reproduced with the command reader; a pending cancel is now applied when its song begins.
- Waveforms: peaks now stream from the FLAC (equal to the full decode on a real 3:57 song, `live_waveform_streams_a_real_song`), at most two at a time, only for visible songs. Memory was reasoned from the code, not measured under a large library.
- Batch Trash: when only some songs could be saved, the message names what moved and how many could not, instead of reporting all as moved.
- Creation readiness also applies the setup guide's hardware rule (the rule then: Apple silicon with 32 GB of memory; on Windows, 8 GB of NVIDIA graphics memory when it is known; the current rule is in [engine](ENGINE.md)), so a computer below it never shows Start creating or an enabled Create button.
- Accessibility: input placeholders raised from 3.5:1 to 4.8:1 contrast; menus open and move with the arrow keys, Home and End, and return focus to their button.

## Bundled engine — 2026-10-18

- `scripts/build_engine.py` built a 694 MB engine (Python 3.12.9, GROOVE 1.0.10, YuE2 0.1.6, Torch 2.14.1) on Apple silicon.
- With that engine, `live_resident_engine_generates_and_reuses_the_model` made two songs (192.9 s and 264.9 s; 49.8 s and 70.6 s of audio) and stopped a third mid-song.
- The release app bundle is 678 MiB; an LZMA DMG of it is 200 MB. The installed app's engine answered the probe from an empty environment (`env -i`, no other Python), reporting MPS and the PyTorch backend.
- Not yet covered: a different, clean Mac; code signing and notarization of the engine's binaries; Windows.

## Design and code review pass — 2026-10-18

- A screen-by-screen review in a browser preview at 1440×900 and 960×700 (the minimum window) covered the first-run guide, models step, workspace in both modes, song details, menus, download, settings and AI connection dialogs, toasts and empty states, using temporary local fixtures that were not committed. The native window and the native-only model download states were not captured.
- `npm run check`: 31 tests and the production build. `cargo test --locked`: 37 native tests; clippy with warnings denied. `python3 -m unittest discover -s runtime/tests`: 14 tests.

## Download formats — 2026-10-18

- MP3 and WAV are encoded inside Aulo (claxon FLAC decoding, hound WAV writing, LAME through mp3lame-encoder); no Python runtime or installed tool is involved.
- Opt-in live test `live_exports_every_format` (release build) converted a real 3:57 song: M4A 7.5 MB in 2.0 s, MP3 9.5 MB in 4.6 s (320 kbps), WAV 68.2 MB in 0.5 s, FLAC 47.8 MB copied. The WAV matched the original FLAC sample for sample (maximum difference 1.2e-7, float rounding); the MP3 decoded to the same length (236.76 s) and loudness (RMS 0.161) as the original.
- Unit tests cover the FLAC copy, staged replacement and a failed conversion leaving the existing file untouched; a component test covers choosing and remembering a format.
- Windows offers MP3, WAV and FLAC; M4A needs a Windows encoder that is not integrated yet.

## Resident engine and song actions increment — 2026-10-18

- `npm run check`: 24 frontend/component tests and the production build.
- `python3 -m unittest discover -s runtime/tests`: 14 bridge tests (serving protocol, command validation, cancellation routing, model reuse, failure isolation).
- `cargo test --locked`: 29 native tests, including fixture engines that serve commands, never become ready, or crash; clippy with warnings denied.
- Opt-in live test `live_resident_engine_generates_and_reuses_the_model` (64 GiB Apple Silicon, MPS, existing GROOVE development interpreter): one resident engine made a song (185.2 s), stopped a second song 0.15 s after `cancel` was sent in the performing stage, then made a third song whose preparation took under 1 ms because the loaded model was reused (203.9 s). Both songs decoded fully (53.0 s and 47.8 s of audio). The engine shut down cleanly; the log has no fatal error.
- Browser-preview review of the Suno-style progress (cover spinner, "Creating…"), the song menu and the song details, using temporary local fixtures that were not committed.
- Not covered: Download, Show in Finder and Move to Trash through the native window, the 10-minute idle shutdown in real use, and Windows.

## Creation workspace increment — 2026-10-18

- `npm run check`: 23 frontend/component tests and the production build.
- `python3 -m unittest discover -s runtime/tests`: 13 bridge tests with mocked engine modules (control mapping, GROOVE backend delegation, GGUF opening, cancellation, protocol bounds).
- `cargo test --locked`: 27 native tests (song records, startup reconciliation, event handling, process streaming, verified-model persistence), plus opt-in live tests.
- Visual review of the create panel, advanced options, library states and player in a browser preview at 1440×900 and 1000×720, using temporary local fixtures that were not committed. The native window was not exercised by hand.
  - Opt-in live test `live_generation_produces_playable_audio` (64 GiB Apple Silicon, MPS, GROOVE 1.0.10 development interpreter, the existing local model folder): the Rust runner launched the compiled-in bridge, received preparing, writing, performing, all 32 rendering steps, mixing and saving events, and a `completed` event. The song took 274.75 seconds and produced 69.6 seconds of 48 kHz stereo FLAC; full decoding found finite samples (peak 0.999, RMS 0.149). SHA-256 `943019889f56ff94db9ab81ad8e21febf41726a174ebe1821c32cb6c51e819e1`. The engine chose PyTorch on MPS through GROOVE's rule; CFG 1.5 and 32 ODE steps were used. One smoke test, not a benchmark or listening review.
- Opt-in live test `live_cancellation_stops_the_engine`: sending `cancel` when the performing stage began produced a `cancelled` event, a `cancelled` pending marker and no audio; the whole run including model loading took 29.8 seconds.
- Not covered: a clean-machine runtime install, the GGUF path through Aulo, Windows devices, and the full native window flow by hand (create, play, restart recovery).

## Engine bridge increment — 2026-10-18

- `npm run check`: passed; 20 frontend/component tests and the production build.
- `python3 -m unittest discover -s runtime/tests -v`: passed; 7 bridge tests, with explicitly mocked generation/audio fixtures.
- `cargo test --locked --manifest-path src-tauri/Cargo.toml`: passed; 19 native tests on macOS, with 2 explicit integration tests ignored by default.
- The explicit `engine::tests::live_engine_probe` test passed against the existing local development interpreter. The Rust host launched the bridge, imported GROOVE 1.0.10 / YuE2 0.1.6 / PyTorch 2.14.1, detected MPS, and correctly retained `generationReady: false`. No environment dependencies were installed or upgraded.
- Native tests cover incompatible versions, malformed/noisy replies, false readiness, unsuccessful process exit, and timeout cleanup. Shell-process fault fixtures run on Unix; Windows compilation and protocol coverage run in CI.
- Clippy with warnings denied and repository formatting checks passed.
- The updated macOS development bundle built successfully, approximately 45.65 MiB. It was not manually launched or visually verified.
- Read-only comparison of the existing model folder matched all 9 available runtime files to the pinned catalog, including both weight files. Eight license/notice files were absent; this folder does not pass the full 17-file import contract and was not marked prepared.
- A real developer-side generation completed through `runtime/bridge.py` and the existing GROOVE adapter on a 64 GiB MPS host. It used the existing interpreter read-only, the hash-matched runtime files, eager PyTorch, and a separate temporary output directory. No Gradio service or new dependencies were involved. This was not a clean-machine or packaged-runtime test.
- The run took 236.57 seconds and produced 59.2787 seconds of 48 kHz stereo FLAC (2,845,376 frames). Full decoding verified finite, nonzero samples; peak 0.830125 and RMS 0.140516. SHA-256: `ef2ed45a89decf6b63da54e281d59999829b0cb5389b47ffef5b284afbcc7d77`. This is one smoke test, not a performance benchmark or a listening-quality assessment.
- The event stream included loading, composing, all 50 NAR steps, both VAE chunks, saving and completion. Audio and metadata were written and the pending marker removed. Local evidence is retained under ignored `artifacts/engine-smoke-2026-10-18/`; model files and generated audio are not committed.

Desktop generation, cancellation, durable library indexing, playback and private runtime distribution remain unavailable. A successful compatibility probe does not validate a complete installation or a generated song; the separate generation smoke test above validates only that developer-side path.

## Model preparation increment — 2026-10-18

- `npm run check`: passed; 18 frontend/component tests and the TypeScript/Vite production build.
- `cargo test --manifest-path src-tauri/Cargo.toml`: passed; 16 native tests. The explicit network test is ignored by default.
- `cargo test --locked --manifest-path src-tauri/Cargo.toml live_pinned_configuration_download -- --ignored --nocapture`: passed. Downloaded and SHA-256-verified one pinned 959-byte configuration file from the official model repository into temporary storage. No complete model weights were downloaded.
- `cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`: passed.
- `npm run tauri build -- --debug --bundles app`: passed; updated the local macOS development bundle, approximately 45.36 MiB.
- Source/documentation scan: no Chinese text found in repository source, comments, or documentation.
- The existing YUE2 // GROOVE checkout was not modified.

## Interaction and recovery coverage

Component tests exercise the first-run flow, unknown browser hardware, model preparation availability, explicit download consent, native license-link delegation, insufficient storage, existing-folder verification, actionable verification failure, pause/resume state, creation readiness, the create panel controls, library progress, stop, like and delete, and agent-dialog keyboard behavior.

Native tests exercise actual host hardware inspection, the frontend JSON contract, pinned manifest validation, same-size corrupt files, read-only imports, partial-download resume, servers ignoring ranges, invalid range responses, checksum failures, pause preservation, process locking, symlink rejection for managed downloads, atomic saved-location replacement, restart recovery, and revalidation after saved success.

The full model catalog is 17 files totaling 7,794,565,436 bytes. Automated transfer tests use tiny local HTTP fixtures. The real-network smoke test covers a small configuration file, not a complete multi-GB or long-duration transfer.

## Prior remote validation

The foundation commit `3e6e25f` passed frontend, macOS native, and Windows native jobs in [GitHub Actions](https://github.com/deadjoe/aulo/actions/runs/39082529994). That result does not validate this later model-preparation increment; inspect the workflow for its exact commit separately.

## Remaining verification

- Not yet run on real hardware: a 16–23 GB Mac (GGUF engine), any Windows PC with an NVIDIA card (CI installs, probes and uninstalls the Windows package on a runner without a GPU), and the small context on a real 8 GB card.
- Not tried by hand: model downloads through an operating-system proxy, the Windows share sheet, a full-size download through sleep and restrictive networks, and the Mac-only behaviour that CI only compiles (closing the window keeps Aulo running, the Move to Applications question when opened from the disk image).
- Signing, notarization, and update delivery remain future work.

## Manual preview checklist

1. Open the desktop app and compare hardware observations with the host.
2. Confirm the model plan shows size, storage, license information, and the unavailable music engine.
3. Choose a compatible existing folder; verify that checksums are checked and no source files are changed.
4. On a test machine, explicitly start a managed download, pause/resume it, and restart the app during transfer.
5. Confirm partial files recover, unchanged verified models stay ready after a restart, and changed ones need a check.
6. Leave the wizard during preparation and confirm the workspace badge shows current progress and reopens model preparation.
7. Create a song, stop another, like, rename, reuse settings, delete; confirm finished songs survive restart and play.
8. Verify the UI at default/minimum sizes and with keyboard navigation.

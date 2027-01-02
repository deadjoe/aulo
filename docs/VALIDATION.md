# Validation record

## Usage statistics and the stats page — 2027-01-02

- Update checks from 0.9.10 carry `count` marks (first check of the UTC day, week, month, ever), so copies in use are counted without an identifier; a daily report (schema 2) carries songs and downloads by the UTC day they happened on. Checks from 0.9.9 and older are counted only as older-version checks.
- `infra/stats/test/simulation.test.js`: 60 simulated copies over 100 days, checking several times a day; daily, weekly and monthly copies in use, new installs and song totals from the summary match the numbers counted from the copies themselves. Rust tests cover the marks and the per-day report, `infra/updates` tests the counters (18), `infra/stats` the summary, access check and bundle (10).
- After release, 2027-01-02: the M1 Max and the RTX 2070 updated from 0.9.9 to 0.9.10 and the page's JSON showed exactly them: 2 in use that day, week and month, 2 reports, no new installs, 4 older-version checks (two per computer before updating) and 6 checks in all.

## Automatic updates — 2027-01-02

- 0.9.8 was installed by hand on the M1 Max and the RTX 2070. 0.9.9 was then offered on beta: both found it two minutes after opening, downloaded it in the background, showed the dot, installed it on quit and reopened as 0.9.9, up to date. On Windows the passive installer window shows for a few seconds.
- 0.9.10 the same way, on beta and then stable (2027-01-02). _Check release_ passed for both: channels offer the new version to the old one, signatures match the key and name the version, the app inside has that version, the Windows engine files are all present (968 MB), and the full installers download.
- `requireSignedVersion` is on; every signature from Tauri's CLI 2.12 or newer names its version, and _Check release_ checks it.
- A failed check or download is reported by stage (reaching the service, downloading, the safety check) with Try again; a download fails only after 60 s without bytes, so slow connections finish.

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
- Rust tests, clippy and rustfmt (Linux), component tests and production build, Prettier, runtime unit tests.
- Packaged apps (0.9.7), 2027-01-01: on the M1 Max, seven lyric videos timed by the engine without PyTorch; on the RTX 2070, a 2:12 song on CUDA with the small context and abm3 without fallback, all 24 lyric lines timed, a 1080×1920 video.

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
- The packaged Windows app (0.9.6) made songs on the RTX 2070.

## GROOVE 1.0.23: Windows engine brings its own Visual C++ runtime — 2026-12-22

- yue2.cpp's Windows programs load Microsoft's Visual C++ runtime (`msvcp140.dll`, `vcruntime140.dll`, `vcruntime140_1.dll` and OpenMP's `vcomp140.dll`). The package before 1.0.23 carried only NVIDIA's CUDA runtime, so `yue-synth` started only where the Visual C++ Redistributable happened to be installed (CI runners and most developer PCs, not a fresh Windows). GROOVE 1.0.23's Windows package carries those libraries, and Aulo's Windows engine now takes it. The yue2.cpp build (`dda3571-g1`), the macOS package (still 1.0.21's), the models, the dependency locks and the YuE2 commit do not change, so nothing is downloaded again.
- `scripts/check_engine.py` reads the import table of every program and library in `engine/yue2cpp` and fails if one loads a DLL that is neither in the package nor part of Windows. Against 1.0.21's Windows package it names exactly the four missing libraries above.
- GROOVE 1.0.23 keeps a failed yue2.cpp run's last lines beside its message; the bridge reads them, so a failed allocation that came before a model "cannot load" is reported as memory, not as damaged models.
- The packaged app runs on the RTX 2070. Not tried yet: a fresh Windows without the Visual C++ Redistributable.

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

## Download formats — 2026-10-18

- MP3 and WAV are encoded inside Aulo (claxon FLAC decoding, hound WAV writing, LAME through mp3lame-encoder); no Python runtime or installed tool is involved.
- Opt-in live test `live_exports_every_format` (release build) converted a real 3:57 song: M4A 7.5 MB in 2.0 s, MP3 9.5 MB in 4.6 s (320 kbps), WAV 68.2 MB in 0.5 s, FLAC 47.8 MB copied. The WAV matched the original FLAC sample for sample (maximum difference 1.2e-7, float rounding); the MP3 decoded to the same length (236.76 s) and loudness (RMS 0.161) as the original.
- Unit tests cover the FLAC copy, staged replacement and a failed conversion leaving the existing file untouched; a component test covers choosing and remembering a format.
- Windows offers MP3, WAV and FLAC; M4A needs a Windows encoder that is not integrated yet.

## Interaction and recovery coverage

Component tests exercise the first-run flow, unknown browser hardware, model preparation availability, explicit download consent, native license-link delegation, insufficient storage, existing-folder verification, actionable verification failure, pause/resume state, creation readiness, the create panel controls, library progress, stop, like and delete, and agent-dialog keyboard behavior.

Native tests exercise actual host hardware inspection, the frontend JSON contract, pinned manifest validation, same-size corrupt files, read-only imports, partial-download resume, servers ignoring ranges, invalid range responses, checksum failures, pause preservation, process locking, symlink rejection for managed downloads, atomic saved-location replacement, restart recovery, and revalidation after saved success.

## Remaining verification

- Not yet run on real hardware: a 16–23 GB Mac (GGUF engine), and a long song on the RTX 2070 with GROOVE 1.0.26's one-piece render.
- Not tried by hand: model downloads through an operating-system proxy, the Windows uninstaller and share sheet, a full-size download through sleep and restrictive networks, and the Mac-only behaviour that CI only compiles (closing the window, the Dock, the disk-image prompt).

## Manual preview checklist

1. Open the desktop app and compare hardware observations with the host.
2. Confirm the model plan shows size, storage, license information, and the unavailable music engine.
3. Choose a compatible existing folder; verify that checksums are checked and no source files are changed.
4. On a test machine, explicitly start a managed download, pause/resume it, and restart the app during transfer.
5. Confirm partial files recover, unchanged verified models stay ready after a restart, and changed ones need a check.
6. Leave the wizard during preparation and confirm the workspace badge shows current progress and reopens model preparation.
7. Create a song, stop another, like, rename, reuse settings, delete; confirm finished songs survive restart and play.
8. Verify the UI at default/minimum sizes and with keyboard navigation.

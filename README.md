# Aulo

Your music, your space. A local music creation app for macOS and Windows, powered by [YUE2 // GROOVE](https://github.com/deadjoe/yue2_groove).

## Status

**Feature-complete, in validation (0.9.x).** Aulo creates, plays, and keeps songs on the computer. The music engine ships inside the app on both macOS (Apple silicon, macOS 14 or later) and Windows (x86-64 with an NVIDIA RTX 20 series or newer card); after the setup guide prepares the music models, Create works. Version numbers follow `scripts/version.py`; a test on a real 16 GB Mac is still open, 1.0 is the public release.

Implemented:

- Tauri 2 desktop shell with React and TypeScript.
- First-run welcome, automatic hardware inspection, and music-model setup screens.
- Pinned official model downloads with byte-level progress, pause/resume, automatic resume after a restart, patient retries (up to five minutes offline), no idle sleep while downloading, storage checks, and SHA-256 verification. Verified models stay ready across restarts while their files are unchanged.
- A Suno-style creation panel: lyrics with section shortcuts, styles, Instrumental, voice, weirdness, and style influence in one place, with a ready example for a first song. No scores, seeds, engines, or other technical settings are shown.
- A native song service with a resident engine: the model stays loaded between songs and is released after 10 idle minutes; a queue, stop, a hang watchdog, crash recovery, keep-awake, a question before quitting while a song is being made, one Aulo at a time, and durable works under the application data folder.
- Suno-style progress: a spinner on the song's cover and "Creating…", with no technical stage names.
- Workspaces (with Save to when creating, archiving and renaming) and playlists; multi-select with batch Add to playlist, Add to queue, Move to workspace and Move to Trash, with shortcuts; search, filters, sorting, and List, Waveform and Grid layouts.
- A library grouped by day with covers drawn from each song's style (also written, with the title, into downloaded and shared MP3, M4A and FLAC files) and likes; song details with lyrics; a song menu with Create another version, Reuse settings, Rename, Download, Show in Finder, Add to queue, and Move to Trash; and a bottom player.
- The engine is chosen from the hardware: the GGUF engine on every supported Mac and Windows PC; Macs with less than 16 GB, NVIDIA cards older than the RTX 20 series, and drivers too old for the engine are told so during setup. Each computer downloads only its engine's set of models, and never keeps two.
- Download as M4A (macOS), MP3, WAV or FLAC, and song videos (MP4 in three shapes, with the cover and, if chosen, the lyrics in time with the singing), all made inside Aulo.
- Automatic updates from aulo.studio, signed and offered through a stable and a beta channel ([docs/RELEASING.md](docs/RELEASING.md)); on Windows an update leaves out the gigabyte of engine files that rarely change.
- Anonymous usage statistics: every copy's daily update check is counted, and a daily report of rough computer sizes and song outcomes is sent while Share usage statistics is on (the default, shown on setup's first page). No text, address or identifier is kept ([docs/STATS.md](docs/STATS.md)).
- Settings (⌘,): notifications when a song is ready, lyrics in videos, whether Aulo stays ready between songs or frees its memory, storage use with Empty Trash and an optional 30-day automatic empty, the music models (check, download, remove), a placeholder for connecting the user's existing AI assistant, updates, usage statistics with what is sent, and a problem report that leaves out everything the person wrote.

Installers: `package-macos.yml` builds the DMG and `package-windows.yml` the NSIS installer (silently installed, probed and uninstalled on the runner), on a pushed `v*` tag or a manual run; a tag also publishes them and their update packages. Releases and updates are tested on an M1 Max and on an RTX 2070 8 GB PC.

Not implemented: cover/edit integration, agent connection, or signed installers. See the [engine integration boundary](docs/ENGINE.md).

## Development

Use Node.js 24 LTS (or a compatible newer release) and npm. Desktop development additionally needs Rust and the [Tauri platform prerequisites](https://tauri.app/start/prerequisites/).

```sh
npm ci
npm run dev
```

Open `http://127.0.0.1:1420` for the browser preview. This mode cannot inspect real hardware, prepare models, or open native model-folder dialogs.

```sh
npm run desktop
```

This starts the native desktop app with hardware inspection, model preparation, and a folder picker. Downloads start only after an explicit action and model-license acknowledgement. Do not run the standalone Vite server simultaneously: both commands use port 1420.

Dependencies and supply chain: GitHub Actions are pinned by commit, the engine's Python packages install from hash-checked locks (`scripts/lock_engine.py`), and `.github/workflows/security.yml` audits the Rust, npm and engine dependencies on every change and weekly. An advisory is accepted only by an entry in `scripts/engine-locks/audit-ignore.txt` (none at present), with the reason and the exact version it covers; an entry fails the audit once its version leaves the lock. Dependabot (`.github/dependabot.yml`) proposes grouped updates.

```sh
npm run check
npm run format:check
cargo check --locked --manifest-path src-tauri/Cargo.toml
cargo test --locked --manifest-path src-tauri/Cargo.toml
```

For a local macOS development bundle:

```sh
npm run tauri build -- --debug --bundles app
```

Production distribution requires signing, notarization where applicable, and platform testing. The macOS app has an ad hoc signature: it seals the app's files, but names no developer and is not notarized. The Windows installer is not signed. Both systems therefore warn about a download. Publishing a release and offering it to Aulo's updater are described in [docs/RELEASING.md](docs/RELEASING.md).

### Versions

Aulo's number follows `major.minor.patch` and changes only for a release: patch for fixes, minor for new features, 1.0 for the first public release. Every build also records the commit it came from, so the app menu's About panel, Settings › Help & About and problem reports all show the same text, such as `0.8.0 (7db2b63)`. Only a build of the commit tagged with its own version (`v0.8.0`) shows the plain number; every other build says `0.8.0-dev`, with `modified` when it had uncommitted changes. The Windows installer's own version field is the plain number, because Windows accepts digits only there.

```sh
python3 scripts/version.py set 0.9.0   # change the number everywhere, then merge it in a pull request
python3 scripts/version.py tag         # on the merged main: tag v0.9.0 and push it
```

Pushing the tag builds the macOS DMG and the Windows installer in GitHub Actions and publishes them to download.aulo.studio, where no installed Aulo is offered them until a channel is promoted (docs/RELEASING.md).

## Model preparation

Aulo downloads exactly one model set: the ready-made Q8_0 and VAE GGUF files with their tokenizer and config (4.34 GB, `manifests/music-models-gguf.json`). Every file is pinned and SHA-256 verified. Model weights use CC BY-NC 4.0 with YuE2's permission for individual creators, who may publish and sell their songs; companies need a commercial license. The wizard links to the model license before download. Models are stored in Aulo's local data folder, outside the app bundle (on Windows, a location with non-English letters moves them to `C:\ProgramData\Aulo`). A person can instead choose a folder that already holds the same set laid out as the manifest; once it checks out, Aulo deletes its own copy after asking, so a computer never keeps two sets. The GGUF engine may write small checksum notes and a work folder beside the GGUF files of a chosen folder.

Creating needs verified models, a supported computer, and the bundled music engine. Aulo picks the engine from the hardware (`src-tauri/src/plan.rs`): Macs with Apple silicon and 16 GB or more and every Windows PC with an NVIDIA card of 8 GB or more use GROOVE's GGUF engine (yue2.cpp), with a smaller context on 8 GB graphics cards. Macs with less than 16 GB are not supported. Neither app ships PyTorch: yue2.cpp also times the lyrics for videos, on both platforms. Full multi-GB transfer and clean-machine runtime compatibility remain validation gates; automated tests use small local fixtures and an explicit pinned 959-byte live download.

Build the bundled engine once (needs uv and network access), then package the app with it:

```sh
npm run engine
npm run bundle -- --bundles app,dmg
```

Debug builds use `src-tauri/engine` when it exists, or an existing GROOVE 1.0.26 environment via `AULO_DEV_PYTHON=/absolute/path/to/python npm run desktop`. Release builds use only the engine inside the app.

## Product boundaries

Aulo owns the desktop experience, packaging, maintenance, and integration layer. YUE2 // GROOVE remains the source of music-generation capabilities. Aulo consumes pinned, tested GROOVE releases through its private bridge (`runtime/bridge.py`, a versioned protocol) rather than copying the engine or calling Gradio event handlers.

Users should not need to understand inference backends, Python environments, GPU parameters, or model file formats. Existing capabilities do not all need visible controls.

Songs live in `<app-data>/library/<id>/`, each with an `aulo.json` record next to the engine's own artifacts. Unsent text in the create panel is remembered per app profile. Leaving onboarding only records that the workspace was explored, not that setup succeeded.

All repository documentation, comments, commit messages, and pull-request text must be in English.

See [architecture](docs/ARCHITECTURE.md), [setup delivery plan](docs/SETUP.md), and [validation](docs/VALIDATION.md).

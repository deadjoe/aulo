# Architecture

## Current foundation

```text
React interface
  Setup guide / create panel / library / player / settings
        |
        +-- Tauri commands: hardware inspection / model preparation / engine probe
        +-- Song service: queue / progress events / works / cancel
        |       +-- Private Python bridge -- installed GROOVE adapter
        +-- Asset protocol: library/*/audio.flac (playback only)
        +-- song:// (macOS playback): the same FLAC frames behind an exact index
        +-- Native dialog: user-selected folder

Future integration boundary
  Desktop interface      Agent adapter
         |                    |
         +-- Local application service --+
             jobs / events / works        |
                              YUE2 // GROOVE
                              YuE2 / GGUF
```

`src/lib/songs.ts` is the UI's contract with the native song service, and `src/lib/core.ts` covers engine inspection. The service runs one song at a time through the private bridge and emits `song-updated` events. The engine ships inside the app (`scripts/build_engine.py`). See [engine integration](ENGINE.md).

`src/lib/hardware.ts` separates native observations from provisional eligibility. Native inspection performs no downloads, model loading, or environment modification. On Windows, `nvidia-smi` has a five-second timeout; memory from multiple devices is never summed. Failure to detect a GPU means unknown rather than a CPU fallback.

Works are stored in an application-owned library with atomic record writes and startup reconciliation. Backup and migration policies remain future work.

## Organising songs

Each song belongs to one workspace (My Workspace by default, chosen with Save to when creating) and can appear in any number of playlists. Workspaces and playlists live in `<app-data>/library/collections.json`, replaced atomically; `src-tauri/src/collections.rs` owns the rules (My Workspace always exists and is never archived, names are cleaned and unique among workspaces, playlists skip duplicates and drop songs that go to the Trash). Lists share one panel (`LibraryPanel`) with search, filters, sort, List/Waveform/Grid layouts, multi-select with Shift ranges, and batch actions with shortcuts (⌘P playlist, ⌘U queue, ⌘S workspace, ⌘⌫ Trash). Deleting asks first everywhere. Move to Trash puts songs in Aulo's own Trash (a `trashedMs` mark on the record), from where they can be restored or deleted; deleting sends the song folder to the system trash. Deleting a workspace moves its songs to My Workspace. The Library has Songs, Playlists, Workspaces and History (every song created, newest first, including unfinished ones) tabs and a Trash view. The player offers a queue panel (queued songs first, then the library order), the song menu, and a vertical volume control with mute. Waveform peaks are computed natively from the FLAC once, streaming through the file without holding the song in memory and at most two songs at a time, and cached beside it as `waveform.json`; the interface asks only for songs scrolled into view.

## Model preparation

`src-tauri/src/models.rs` owns the pinned catalog, downloads, checksums, and saved locations. UI components use typed commands in `src/lib/models.ts`; they never receive an arbitrary URL-download primitive. Network transfers run on a worker thread. An in-process guard and an OS file lock prevent concurrent preparation of shared storage.

Managed files use `.part` staging and SHA-256 verification before promotion. The downloader accepts a valid matching HTTP range or safely restarts on a full response. Bounded requests and retries allow pause and offline recovery; pausing a pending request can take up to its 30-second timeout. Saved locations are atomically replaced. On restart, a saved success becomes unverified, not ready. User-selected files are only read and hashed.

Each engine has its own manifest, pinned to the files the shipped GROOVE release runs (see [engine integration](ENGINE.md)). Its hashes cover the weights, tokenizer, configuration, and model notices. Preparing models does not install Python or execute model repository code.

## Core integration

Use the existing UI-independent `yue2_groove.adapter` through Aulo's thin process bridge. The Gradio runtime includes UI-facing errors and process-global task state and is not imported. Aulo must not depend on Gradio routes or duplicate inference logic.

The song service (`src-tauri/src/songs.rs`, `runner.rs`) owns model lifetime, the single job queue, cancellation, progress, and artifact persistence. A future agent client must use the same service so it cannot load duplicate models or bypass the queue. Long operations return job identifiers; clients inspect events/status without holding a single blocking tool call open.

Use a pinned engine version and a versioned capability handshake. The service reports readiness only after runtime/model validation. Hardware recommendations alone cannot grant readiness.

## Desktop lifecycle and distribution

Aulo's own files (each song's `aulo.json`, `collections.json`, `settings.json`, `saved.json`, `models.json`) carry a `format` number, 1 today; files written before it existed read as 1. A later format change raises it and converts older files. Only one Aulo runs at a time; opening it again brings the open window forward. Quitting or closing the window while a song is being made asks first.

The Tauri host owns the engine process: it starts it with the first song, starts it again after a crash, and stops it with every process it started when Aulo quits. The packaged runtime does not depend on users having Python, Git, or build tools. macOS and Windows have separate tested installers. An update replaces the app and its engine together; new music models are never downloaded by an update itself.

Models and songs live outside the application bundle, in the data folder.

Updates (`src-tauri/src/updates.rs`) use Tauri's updater. A release build looks two minutes after it opens on a UTC day it hasn't looked yet, then daily and at each new UTC day, asking `updates.aulo.studio` with only its version, platform, channel (stable, or beta with Settings › Get new versions early), a number from 0 to 99 picked once at random for staged releases, and whether this is its first look of the day, week, month or ever, which is how copies in use are counted ([usage statistics](STATS.md)). With Install updates automatically (on by default) it downloads the new version in the background; otherwise it says once that one is available and downloads when asked. A release that needs new music models is never downloaded by itself. The package must match the updater key in `tauri.conf.json` (`plugins.updater.pubkey`; a build without one, such as a development build, never looks). A downloaded update installs when Aulo quits, after the engine has stopped, or at once with Restart now, which is refused while a song is being made, the models download or a video is being made. On macOS the whole app is replaced (about 20 MB). On Windows the update installer leaves out `engine/yue2cpp`, about a gigabyte that rarely changes: `engine/yue2cpp.json` names each of its files with its SHA-256, the running Aulo downloads the files a new version changes from `download.aulo.studio/engine/<sha256>` into `<app-data>/updates/engine` before installing, and the new version moves them into place when it starts, before the engine may run (`src-tauri/src/engine_files.rs`); a missing or damaged file is downloaded again the same way. The installer hooks (`src-tauri/windows/hooks.nsh`) empty the engine folder except `yue2cpp` on updates, empty it entirely on a full install, and remove it on uninstall. Publishing, channels and checks are in [releasing](RELEASING.md).

Usage statistics (`src-tauri/src/usage.rs`): with Settings › Share usage statistics on (the default, also offered on setup's first page), Aulo sends at most one anonymous report a day with its version, the computer in rough sizes, whether it can make songs, and song outcomes and downloads by UTC day. It holds no text, path or identifier; Settings › See what's sent shows it exactly. What the service keeps and how the private stats page works the numbers out is in [usage statistics](STATS.md).

## Lyrics and styles tools

Create has one panel (there is no Simple mode): every choice a song is made with is visible, so Create sends exactly what the panel shows. Free-form "describe a song" input needs a model that writes lyrics and styles, which Aulo does not have locally; it is planned as a separate, online feature.

The Lyrics card has Undo, Redo, New draft, Saved lyrics and a full-screen editor; the Styles card has Saved styles, Undo changes, Save styles and Clear styles, and no suggestion chips. Undo history is per field (`src/lib/useUndo.ts`): typing within 0.8 s is one step, and loading, clearing or adding a section are steps of their own; ⌘Z / ⌘⇧Z (Ctrl+Z / Ctrl+Y) use the same history. Saved lyrics and styles live in `<app-data>/saved.json` (`src-tauri/src/drafts.rs`), newest first, 200 of each at most; saving the same words again moves them up. New draft saves the current lyrics before clearing them, and creating a song saves its lyrics and style under the song title. Deleting a saved entry asks first.

## Settings

`SettingsPanel` has five sections: Creating, Storage, Music models, AI assistant and Help & About (version, updates, usage statistics, the problem report and licences). Choices are saved to `<app-data>/settings.json` (`src-tauri/src/settings.rs`) and applied at once: "Between songs" sets whether the engine is unloaded 10 minutes after the last song or kept until Aulo quits, and "Free up memory now" unloads it when no song is being made. Songs that have been in Aulo's Trash longer than the chosen period are deleted when the library loads and when the setting changes, the same way as deleting by hand. Removing the music models deletes only Aulo's own `models` folder and its record; a folder the person chose is left untouched. The problem report (`src-tauri/src/support.rs`) is plain text in labelled sections: Summary (whether this computer can make songs, and why not; the engine plan), Aulo (version, build, data folder, settings), Computer (system version, processor, memory, graphics card with its own memory and driver version, free space), Music engine (state, versions, device and engine, the built engine's `engine.json`), Music models (the set this computer needs, its state, the recorded set and where it is, what Aulo's models folder holds), Songs (counts by outcome and by failure reason, the usual time per song, and the ten latest songs: when, outcome, reason, stage, time taken against audio length, and the size of the lyrics and style, never their words), with no raw engine log. The report omits song text, and the home folder and account name are replaced wherever they appear. A system notification is shown when a song finishes or fails while Aulo is in the background.

Settings, saved lyrics and styles, and workspaces and playlists are small JSON files read and written through `src-tauri/src/storage.rs`. A file Aulo can't use (damaged, or written by a newer Aulo) is never overwritten and never blocks saving: it is renamed beside the original (`settings.damaged-<ms>.json`, `.newer-<ms>`), Aulo continues with a fresh file, and the interface shows a one-time notice (`take_data_notices`). Only a file Aulo cannot read at all stays an error, since it cannot be set aside either; settings are then not kept in memory, a change is refused rather than written over the file, and once the file can be read again the first change is refused once so the window shows the real settings (`settings::change`). Settings are read choice by choice: a value from another version (an unknown style, a negative Trash period) resets only that choice, and the file is not set aside. A notice taken by a listener that has already stopped (a remounting window) goes to the current listener or waits for the next one.

## AI agent connection

Reserved as an independent integration. A later settings flow may connect an existing compatible local agent through MCP or a CLI adapter. It must use the same job and work contracts as the UI and explicitly disclose any external data transfer. This preview reads no agent configuration and makes no agent requests.

## Visual direction

A night studio: warm graphite surfaces, a peach-to-coral gradient reserved for the things people press, and generated cover art as the one expressive element. Covers are drawn on the computer (`src/lib/cover.ts`): the style picks one of nine compositions and its colours (a synthwave grid for electronic music, hills for folk, mist for lo-fi, a record for jazz and soul, shards for rock, confetti for pop, mountains for cinematic, a sunburst for tropical, blocks for hip hop), and the song id varies the rest, so a song always has the same cover. Downloads (MP3, M4A, FLAC) and shared files carry the song title and the cover as a PNG; WAV stays plain. Display type is Bricolage Grotesque and interface type is Figtree, both SIL Open Font License fonts bundled with the app (no network fonts). Colours, type and controls live as tokens at the top of `src/styles.css`.

The layout follows Suno's logged-in Create page (navigation, create panel, library, bottom player) while excluding social feeds, credits, subscriptions, and public sharing. The first-run guide uses the same surfaces and a cover-art hero. Copy is written for people with no technical background: no model, engine, file or version names appear in normal use, and every error says what to do next.

The workspace starts honestly empty, with no seeded songs or simulated progress. The title bar stays native. Below 1100 px the navigation collapses to icons; below 1000 px the first-run hero is hidden; below 820 px the create panel stacks above the library. Dialogs trap focus, Escape closes them, and reduced motion is respected.

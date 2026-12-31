# First-run setup and delivery plan

## Implemented flow

1. Welcome: explain the local workspace and current limits.
2. Computer check: read processor, architecture, physical memory, destination-volume free space, and Windows NVIDIA device memory. Browser mode reports unknown values.
3. Music essentials: choose existing models or request a managed download. The wizard shows total size, required free storage, the storage location, and model-license information before downloading.
4. Preparation: real transfer or read-only checksum verification, with progress, pause, retry, and restart recovery. No progress simulation remains.
5. Explore: open the creation workspace. The sidebar keeps preparation status visible and reopens the essentials screen directly. Exploring never means the engine is ready; the create panel says what is still missing.

## Implemented model state machine

```text
not_started -> checking -> downloading -> verifying -> verified
                  |            |             |
                  +------------+-------------+--> paused / failed

application restart:
  saved verified location, files unchanged -> verified
  saved verified location, files changed   -> unverified -> explicit verification
  a song found the models damaged          -> unverified -> explicit verification
  partial managed download, paused by the person   -> paused -> explicit resume
  partial managed download, not paused (Aulo quit,
    crashed, or the connection gave up)            -> resumes by itself
```

A download keeps the computer from idle sleep while it runs. When the connection drops it keeps trying, with waits growing from 1 s to 30 s, for up to five minutes without progress; a problem with the disk stops it at once. Quitting during a download asks first; what is downloaded is kept either way.

`modelsVerified` means every file passed its checksum. After a restart, a saved verification stays valid only while every file keeps the size and modification time recorded when it passed; any difference requires a full check again. When a song reports the models damaged, the recorded verification is cleared on disk as well, since a damaged file can keep its size and time. Verification does not load a model or test inference; engine readiness is checked separately (see [engine](ENGINE.md)).

## Catalog and storage

`manifests/music-models-gguf.json` pins immutable revisions: the GGUF files from `Serveurperso/YuE2-GGUF` and the tokenizer, configs and licences from the official YuE2-3B and YuE2-Vae repositories. The catalog contains 13 files totaling 4,343,339,457 bytes. Every file has a size and SHA-256 digest.

Uninstalling: on Windows, ticking "Delete the application data" in the uninstaller (or passing `/DELETEAPPDATA`) deletes Aulo's data folder with its models, and also the `C:\ProgramData\Aulo\<account>\models` folder that accounts with non-English letters use, which Aulo records in `models-home.txt` (`src-tauri/windows/hooks.nsh`). Updates never delete models. On macOS, dragging Aulo to the Trash leaves its data folder; Settings › Music models › Remove deletes the models first. A folder the person chose is never deleted.

Managed downloads use `<app-data>/models/yue2-gguf-q8-v1/`. Existing selections must contain the `YuE2-3B/` and `YuE2-Vae/` subfolders. Imported files may use existing cache symlinks, but are never changed. Managed download paths reject symlinks. Selection is remembered in atomically replaced `models.json` only after successful validation.

The initial space estimate subtracts existing complete/partial byte counts, files an earlier model set hands over unchanged, and the earlier set's remaining bytes (it is deleted before the download starts), and includes a 512 MiB reserve. The download size shown is only what still has to be fetched, and an update to a new model set says so. Existing files are then hashed, and space is rechecked per file before download. This estimate covers model preparation only, not a future packaged runtime, conversion scratch space, or generated audio. Unknown free space does not bypass the native storage check.

HTTPS downloads use immutable URLs and 8 MiB range requests. Valid partial responses must match the requested range and total size. A full response restarts that file safely. Interrupted transfers retain partial files and keep retrying as described above, then offer manual retry. A 30-second request timeout bounds cancellation latency. Corrupt partials are discarded instead of promoted. An OS lock prevents competing application processes from writing the same store.

The model license is shown as CC BY-NC 4.0 with YuE2's [permission for individual creators](https://github.com/multimodal-art-projection/YuE/blob/main/MODEL_LICENSE): people creating on their own behalf may publish and sell their songs, companies need a commercial license. The link is fixed and opened by the native host. No license agreement is accepted automatically.

## Remaining before release

- Real-hardware runs: a 16–23 GB Mac on the GGUF engine, and a Windows PC with an NVIDIA card (first song on an RTX 20 series card, the uninstaller, the share sheet).
- Model downloads through an operating-system proxy and on restrictive networks; full-size endurance tests (disk filling up, abrupt shutdown).
- A way to hear about new versions, and updates that don't download the whole app again.
- Signed installers.

## Initial hardware targets

Targets: Apple Silicon with 16 GB of memory or more (the GGUF engine, with lyrics in videos; 8 GB Macs are not supported), and x86-64 Windows with an NVIDIA RTX 20 series or newer GPU of at least 8 GB and a current driver (GGUF engine only). These do not guarantee performance or compatibility. No AMD, Intel GPU, CPU-only, Intel Mac, or Windows ARM support is promised.

Only a computer the engine plan accepts is offered the music models, and only the set its engine runs. Creating needs verified models and a ready engine. Runtime choices belong to the native plan and the engine, never to settings people see.

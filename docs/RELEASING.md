# Releasing and updates

Aulo updates itself (`src-tauri/src/updates.rs`). The parts outside the app, all under
aulo.studio in Cloudflare:

- **download.aulo.studio**: the R2 bucket `aulo-releases`.
  - `releases/<version>/` holds each release's packages: the updater packages, the DMG and the full Windows installer.
  - `engine/<sha256>` holds the Windows GGUF engine's files, each stored once.
- **updates.aulo.studio**: the Worker in `infra/updates`, which answers Aulo's checks from Workers KV (namespace `aulo-releases`).

## Secrets

These repository secrets are checked by the _Check release setup_ workflow:

- `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: the updater key. Its public half is `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`, key id 69A49BE710A252A7. Without this key, installed copies of Aulo can never be updated again, so its owner keeps an offline backup.
- `R2_ACCESS_KEY_ID`, `R2_SECRET_ACCESS_KEY`: an R2 token with Object Read & Write on `aulo-releases` only.
- `CLOUDFLARE_API_TOKEN`, `CLOUDFLARE_ACCOUNT_ID`: the token deploys the Worker and writes Workers KV. It has Workers Scripts, Workers KV Storage, Account Settings (read), Workers Tail and Observability on the account, Workers Routes on aulo.studio and User Details (read). It has no R2 and no zone security permissions.

## How Aulo finds updates

- Aulo asks `updates.aulo.studio/v1/check/<target>/<arch>/<version>?channel=<stable|beta>&bucket=<0-99>&count=<marks>` two minutes after it opens on a UTC day it hasn't checked yet, then once a day and at each new UTC day while it runs. `count` says whether this is the computer's first check of the day, week and month, and ever, so the stats page counts copies in use without telling computers apart (docs/STATS.md). After a failed check (no connection, say) it asks again an hour later. Settings › Help & About › Check for updates asks at once.
- It sends only its version, platform, channel and its number from 0 to 99, which each computer picks once at random and keeps in `updates/state.json` in its data folder.
- With Settings › Install updates automatically on (the default), Aulo downloads a new version in the background and shows a dot on Settings and on Help & About. The new version installs when Aulo quits or the person chooses Restart now. Restart now is refused while a song, the models download or a video is being made.
- Aulo installs a package only when its signature matches the key built into it and names the version the update service announced (`requireSignedVersion`), so a tampered answer can't pair a new number with an older package. It never installs an older version than its own. The update service's answer itself is not signed: the most it can do is offer nothing or a real, signed Aulo release. On Windows the installer runs in passive mode: a progress window shows for a few seconds and needs no clicks.

## Channels

Workers KV holds what each channel offers: `channel/stable` and `channel/beta`, each a version and a rollout from 0 to 100.

- Computers with Settings › Get new versions early off ask the stable channel. Computers with it on get whichever of stable and beta is newer.
- A channel offers its version to the computers whose number is below its rollout. Rollout 100 is everyone on the channel; 0 is no one.
- A version number is the same kind of number on both channels: a beta is not a separate build. The build tested on beta is the one promoted to stable.
- The package workflows never change a channel. Only _Release channel_ does (Actions › Release channel › Run workflow).

## A release

1. Set the version and tag it (README › Versions). The tag runs both package workflows. Each one builds, checks and signs its packages, then publishes them with `scripts/releases.py publish`:
   - It uploads the packages to `releases/<version>/`, plus any Windows engine files R2 doesn't have yet.
   - It records the release in Workers KV.
   - No channel offers the release yet, so no installed Aulo hears of it.
2. Offer it to beta computers: run _Release channel_ with `promote`, the version, channel `beta` and rollout 100.
3. Run _Check release_ with the version and, in `from`, the version before it. It checks from outside what the update service offers, each package's signature and contents, the Windows engine files and both full installers. Before step 2 no channel offers the release, so only the installers can be checked.
4. Test the update on beta computers: reopen Aulo and wait two minutes, or choose Check for updates.
5. Offer the release to everyone: run _Release channel_ with `promote`, the same version, channel `stable` and a rollout.
   - A rollout below 100 offers the release to that share of computers first. Raise it by promoting the same version again.
   - Running _Check release_ again confirms that stable offers it.
6. If something is wrong, run _Release channel_ with `pull` and the channel. The channel stops offering its version within about two minutes, and computers that installed it keep it.
   - Fix it in a new version, then publish and promote that.
   - There is no downgrade: Aulo only installs versions newer than its own.

_Release channel_ with `status` shows what each channel offers.

### Rules the scripts enforce

- A version is published once per platform. Re-running a package workflow for a tag that already published fails rather than replacing the packages: they are cached as never changing, and computers that installed a build would never take a different one with the same number. Tag each version once.
- A publish fails unless the tag is `v` plus the version in `package.json`.
- A version can be promoted only once both platforms have published it.
- A channel never goes back to an older version than it offers.

## What the updater downloads

- **macOS:** the whole app as `Aulo_<version>_aarch64.app.tar.gz`, about 28 MB.
- **Windows:** `Aulo_<version>_x64-update.exe`, about 22 MB: an installer with everything except `engine/yue2cpp`.
  - Before installing it, the running Aulo downloads the engine files the new `engine/yue2cpp.json` lists and it lacks. It gets them by hash from `download.aulo.studio/engine/`.
  - A release that leaves yue2.cpp unchanged downloads none of those files.
  - A new yue2.cpp build downloads the files that changed, about 170 MB, mostly `ggml-cuda.dll`.
  - A new CUDA version downloads about 800 MB.
- The full installer (`Aulo_<version>_x64-setup.exe`, about 626 MB) and the DMG (about 20 MB) stay whole, for people installing Aulo for the first time.

A release whose record says `modelsChange` is never downloaded by itself: it needs a new set of music models, which the person starts. `releases.py` always records `false`; a release that needs new models must have `release/<version>` changed in Workers KV before it is promoted.

## Protection

Both hostnames sit behind Cloudflare, whose DDoS protection is always on. What else keeps them safe and cheap:

- **Signatures** are what make updates safe, not the servers: even someone who took over R2, Workers KV or the Worker could not get Aulo to install anything the updater key didn't sign. On Windows the engine files an update downloads are checked against the SHA-256 list inside the new, signed installer before they are used.
- **The Worker** answers only `/v1/check/…` and `/health` (GET or HEAD) and `/v1/report` (POST), has no secrets, and writes only counters per day to D1 (docs/STATS.md). It is reachable only at updates.aulo.studio (no workers.dev or preview address). Each copy reads a key from Workers KV at most once a minute, however many requests arrive, and a request may use at most 50 ms of CPU. A promote or pull therefore reaches computers within about two minutes.
- **Zone rules**, set in the Cloudflare dashboard for aulo.studio (the deploy token cannot change them):
  - Security › WAF › Custom rules, _Aulo services: only what Aulo asks_, action Block:

    ```
    (http.host eq "updates.aulo.studio" and not ((http.request.method eq "GET" and (starts_with(http.request.uri.path, "/v1/check/") or http.request.uri.path eq "/health")) or (http.request.method eq "POST" and http.request.uri.path eq "/v1/report")))
    or (http.host eq "download.aulo.studio" and (not http.request.method in {"GET" "HEAD"} or not (starts_with(http.request.uri.path, "/releases/") or starts_with(http.request.uri.path, "/engine/") or starts_with(http.request.uri.path, "/setup-check/"))))
    ```

  - Security › WAF › Rate limiting rules, _Aulo update checks_: URI Path starts with `/v1/`, counted per IP, more than 20 requests in 10 seconds, Block for 10 seconds. One Aulo checks and reports about once a day.
  - Caching › Cache Rules, _Aulo downloads_: hostname equals `download.aulo.studio`, Eligible for cache, Edge TTL "use cache-control header if present, cache with the default TTL if not". Packages never change under a name (`releases.py` uploads them as immutable), so repeated downloads come from Cloudflare's cache instead of R2. Files over 512 MB are not cached on the Free plan.
  - **Leave Bot Fight Mode off** (Security › Bots), and don't use _I'm Under Attack_ or challenges on these hostnames. Aulo is not a browser: a challenge would stop its update checks and downloads, and on the Free plan Bot Fight Mode cannot be switched off for one hostname. Blocking AI crawlers is fine.
- **Billing:** a usage or billing notification (Notifications) warns by email before costs grow. A Workers spending limit would also stop the account's other Workers, so an alert is preferred.

## The Worker

The _Update service_ workflow tests `infra/updates` on pull requests that change it, and deploys it on pushes to main that change it (or when run by hand on main; never from another branch), then checks that `updates.aulo.studio` answers. Deploying never changes what is offered.

_Check release setup_ (run by hand) checks the secrets, R2, the downloads host and the zone rules above.

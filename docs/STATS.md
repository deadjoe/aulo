# Usage statistics

Aulo counts how many copies are in use and how they fare, without knowing whose they
are. Nothing anyone wrote or made, no IP address and no number or name for a computer
or a person is kept anywhere. Everything is a counter per UTC day.

## What is counted

**Every Aulo's update check** (`infra/updates`, `GET /v1/check/…`). Each copy checks
about once a day (docs/RELEASING.md), so a day's checks come close to the copies in use
that day. Each check adds one to: all checks, its version, its platform, its platform
and version, its channel, and the country Cloudflare places the request in. Only checks
from Aulo's own updater (its user agent, a known platform and a version) are counted.
This happens whatever the person chose below; Settings says that checks are counted.

**The daily report** (`src-tauri/src/usage.rs`, `POST /v1/report`), sent only while
Settings › Help & About › Share usage statistics is on (the default; setup shows the
choice on its first page). At most one a day, on a day Aulo is used. It holds:

- this version, the update channel and whether updates install by themselves;
- the computer in rough sizes: platform, system's major version, the Mac's chip
  ("Apple M1 Max") or the PC's NVIDIA card ("GeForce RTX 2070"), memory and graphics
  memory in whole GB, the card's compute capability and the driver's major version;
- whether it can make songs (the engine plan, or why not), what creating waits on, and
  where the music models are;
- since the last report: songs asked for; songs finished, failed (by reason code),
  cancelled or interrupted; how many were instrumental; finished songs by minutes of
  audio and by making time per second of audio; downloads by format, videos, videos
  with lyrics asked for, and shares;
- whether it is this computer's first report of the week, of the month and ever. This
  is how weekly and monthly users and new installs are counted with no number for the
  computer. Removing Aulo's data and installing again counts as new.

Settings › See what's sent shows the report exactly as it would be sent. Turning sharing
off or on forgets what was counted so far.

The Worker checks every value (letters, digits and a few marks, capped lengths and
counts; anything else becomes "other"), turns the report into counters such as
`report.hardware|windows|GeForce RTX 2070` or `songs.failure|engine_hang`, adds them to
the day's row in D1 and keeps nothing else. Reports over 16 KB are refused.

## Where it lives

- **D1 database `aulo-stats`**, table `counts (day, name, n)`. Made and migrated by the
  _Update service_ workflow (`infra/updates/migrations`). D1's included use on the Workers
  Paid plan (50 million rows written a month) is far above what the counters need: an
  update check writes 6 rows, a report about 30.
- **stats.aulo.studio**, the stats page (`infra/stats`), deployed by the _Stats page_
  workflow. It reads `counts` and draws the numbers for the last 7, 30, 90 or 365 days.

## Keeping the page private

Cloudflare Access signs people in before they reach stats.aulo.studio, and the page's
Worker checks Access's signed token on every request itself (`infra/stats/src/access.js`):
without a valid token for the configured application, it shows nothing, even if the
Access application were removed. With `ACCESS_TEAM_DOMAIN` or `ACCESS_AUD` unset it
refuses everyone.

## Setting it up (once, in the Cloudflare dashboard and GitHub)

1. **Deploy token:** My Profile › API Tokens › `aulo-workers-deploy` › Edit, add
   _Account › D1 › Edit_. The workflows make the database and write its table with it.
2. **Let reports through:** Security › WAF › Custom rules › _Aulo services_: replace the
   `updates.aulo.studio` half of the expression with the one in docs/RELEASING.md
   (it now also allows `POST /v1/report`).
3. **Rate limit:** Security › WAF › Rate limiting rules › _Aulo update checks_: URI Path
   starts with `/v1/` (was `/v1/check/`).
4. **Cloudflare Access** (Zero Trust, Free plan for up to 50 people):
   - Zero Trust › Access › Applications › Add an application › Self-hosted. Name
     _Aulo stats_, domain `stats.aulo.studio`, session 24 hours.
   - Policy _Owner_: Action Allow, Include › Emails › the owner's email. Sign-in with
     a one-time PIN by email needs nothing else.
   - From the application's overview, copy the **Application Audience (AUD) Tag**, and
     from Zero Trust › Settings › Custom Pages (or the team name) the **team domain**,
     such as `name.cloudflareaccess.com`.
5. **GitHub:** Settings › Secrets and variables › Actions › Variables: add
   `ACCESS_TEAM_DOMAIN` and `ACCESS_AUD` with those two values. They are not secrets.
6. Run _Update service_ (makes the database, lets reports in), then _Stats page_, from
   main. Both check that their hostname answers as it should.

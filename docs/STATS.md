# Usage statistics

Aulo counts how many copies are in use and how they fare, without knowing whose they
are. Nothing anyone wrote or made, no IP address and no number or name for a computer
or a person is kept anywhere. Everything is a counter per UTC day.

## What is counted

**Every Aulo's update check** (`infra/updates`, `GET /v1/check/…?count=…`). Aulo checks
two minutes after it opens on a UTC day it hasn't checked yet, and at each new UTC day
while it runs. Each check says in `count` whether it is this computer's first of the UTC
day (`d`), week, Monday to Sunday (`w`), and month (`m`), and its first ever (`n`)
(`src-tauri/src/updates.rs`). Only those marks add copies, so checking by hand or
retrying never counts a copy twice:

| Counter                                                          | Added by               |
| ---------------------------------------------------------------- | ---------------------- |
| `copies.day`, `copies.day.{version,platform,channel,country}\|…` | a check marked `d`     |
| `copies.week`                                                    | a check marked `w`     |
| `copies.month`                                                   | a check marked `m`     |
| `copies.new`, `copies.new.{platform,country}\|…`                 | a check marked `n`     |
| `check`                                                          | every check            |
| `check.legacy`, `check.legacy.version\|…`                        | checks without `count` |

Versions 0.9.9 and older send no `count`: their checks are in `check.legacy` only, in no
copy count. Only checks from Aulo's own updater (its user agent, a known platform and a
version) are counted. This happens whatever the person chose below; Settings says that
checks are counted.

**The daily report** (`src-tauri/src/usage.rs`, `POST /v1/report`, schema 2), sent only
while Settings › Help & About › Share usage statistics is on (the default; setup shows
the choice on its first page). At most one a day, on a day Aulo is used. It holds:

- this version, the update channel and whether updates install by themselves;
- the computer in rough sizes: platform, system's major version, the Mac's chip
  ("Apple M1 Max") or the PC's NVIDIA card ("GeForce RTX 2070"), memory and graphics
  memory in whole GB, the card's compute capability and the driver's major version;
- whether it can make songs (the engine plan, or why not), what creating waits on, and
  where the music models are;
- whether it is this computer's first report of the week, of the month and ever;
- `days`: what happened since the last report, by the UTC day it happened on (at most
  60 days back): songs asked for; songs finished, failed (by reason code), cancelled or
  interrupted; how many finished songs were instrumental; finished songs by minutes of
  audio and by making time per second of audio; downloads by format, videos, videos
  with lyrics asked for, and shares.

The computer and its state are counted on the day the report arrives (`report`,
`report.hardware|macos|Apple M1 Max`, …); songs and downloads on their own day
(`songs.completed`, `songs.failure|engine_hang`, `count.export.mp3`, …), kept only if
that day is at most 62 days ago.

Settings › See what's sent shows the report exactly as it would be sent. Turning sharing
off or on forgets what was counted so far.

The Worker checks every value (letters, digits and a few marks, capped lengths and
counts; anything else becomes "other"), adds the counters to their day's rows in D1 and
keeps nothing else. Reports over 64 KB are refused.

## How the page works the numbers out

`infra/stats/src/summary.js` turns the counters into the numbers the page shows and
`/api/summary?days=N` gives as JSON (the page's _Download JSON_ button), each with what
it means in English and Chinese (`infra/stats/src/text.js`). The rules:

- Days are UTC days. One copy is one installation of Aulo; removing Aulo's data and
  installing again makes a new copy.
- **In use** on a day is `copies.day`. **This week** / **last week** add `copies.week`
  from Monday to today / over last Monday to Sunday; **this month** / **last month** add
  `copies.month` the same way. Each copy is in each of these once.
- **Averages and shares** (the daily average, and every "a day on average" breakdown) use
  the full days of the period only: today isn't over.
- **Events** (new installs, songs, downloads) are totals over the period, today included.
- **Song success** is finished ÷ (finished + failed); stopped and interrupted songs are
  neither.
- `infra/stats/test/simulation.test.js` checks all of this end to end: simulated copies
  use Aulo on random days and check several times a day, and the summary must match the
  numbers counted from the copies themselves.

## Where it lives

- **D1 database `aulo-stats`**, table `counts (day, name, n)`. Made and migrated by the
  _Update service_ workflow (`infra/updates/migrations`). D1's included use on the Workers
  Paid plan (50 million rows written a month) is far above what the counters need: an
  update check writes at most 11 rows, a report about 30.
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

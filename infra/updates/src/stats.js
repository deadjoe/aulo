// Aulo's usage statistics, counted per UTC day in D1 (binding STATS, table `counts`).
//
// Two kinds of request are counted, and nothing else is kept about either: no IP
// address, no number or name for a computer, no time finer than the day.
//
// - Every update check (GET /v1/check/…?count=…). Aulo says in `count` whether this is
//   the computer's first check of the UTC day (d), week (w) and month (m), and ever (n)
//   (src-tauri/src/updates.rs). Only those add copies, so a day's `copies.day` is the
//   number of copies of Aulo that checked that day, however often each checked. Older
//   versions (0.9.9 and before) send no `count` and are only counted as checks.
// - The daily report of a copy whose person shares usage statistics (POST /v1/report,
//   src-tauri/src/usage.rs): the computer and its state, counted on the day it
//   arrives, and what happened to songs, by the UTC day it happened on.
//
// A counter's name is its metric and, after "|", what it counts by: "copies.day.version|1.0.0",
// "songs.failure|engine_hang". The stats page (infra/stats, docs/STATS.md) reads them.

/** Text from a request kept to letters, digits and a few marks, or "other". */
export function word(value, most = 40) {
  if (typeof value !== "string") return "other";
  const kept = value.trim().replace(/\s+/g, " ");
  return kept && kept.length <= most && /^[A-Za-z0-9 ._+-]+$/.test(kept)
    ? kept
    : "other";
}

/** A count from a report: a whole number from 0 up to `most`. */
export function amount(value, most = 500) {
  return Number.isInteger(value) && value > 0 ? Math.min(value, most) : 0;
}

/** The two-letter country Cloudflare placed a request in, or "XX". */
export function country(request) {
  const code = request.cf?.country;
  return typeof code === "string" && /^[A-Z]{2}$/.test(code) ? code : "XX";
}

const DAY_MS = 86_400_000;

/** The UTC day of a moment, "2027-01-02". */
export const day = (ms = Date.now()) => new Date(ms).toISOString().slice(0, 10);

/** What Aulo asked to be counted for: null when it didn't say (older versions). */
export function marks(url) {
  const raw = url.searchParams.get("count");
  if (raw === null) return null;
  return new Set([...raw].filter((c) => "dwmn".includes(c)));
}

/** What an update check adds, as [name, n]. */
export function checkCounts({ target, arch, current, channel }, place, asked) {
  const platform = word(`${target}-${arch}`);
  const version = word(current, 20);
  const counts = [["check", 1]];
  if (asked === null) {
    counts.push(["check.legacy", 1], [`check.legacy.version|${version}`, 1]);
    return counts;
  }
  if (asked.has("d")) {
    counts.push(
      ["copies.day", 1],
      [`copies.day.version|${version}`, 1],
      [`copies.day.platform|${platform}`, 1],
      [`copies.day.channel|${word(channel)}`, 1],
      [`copies.day.country|${place}`, 1],
    );
  }
  if (asked.has("w")) counts.push(["copies.week", 1]);
  if (asked.has("m")) counts.push(["copies.month", 1]);
  if (asked.has("n")) {
    counts.push(
      ["copies.new", 1],
      [`copies.new.platform|${platform}`, 1],
      [`copies.new.country|${place}`, 1],
    );
  }
  return counts;
}

const SONG_STATES = [
  "started",
  "completed",
  "failed",
  "cancelled",
  "interrupted",
  "instrumental",
];
const COUNTERS = [
  "export.m4a",
  "export.mp3",
  "export.wav",
  "export.flac",
  "video",
  "video.lyrics",
  "share",
];
/** At most this many keys are read from a report's maps. */
const MOST_KEYS = 20;
/** Songs are kept on their own day back this far; a report reaches back at most 60. */
export const MOST_DAYS = 62;

const entries = (map, most = MOST_KEYS) =>
  map && typeof map === "object" && !Array.isArray(map)
    ? Object.entries(map).slice(0, most)
    : [];

/** The day a report's entry is counted on: its own, if it's a real day not long ago;
 * today if it is later than today (a computer's clock ahead); null if too old. */
export function reportDay(key, today) {
  if (typeof key !== "string" || !/^\d{4}-\d{2}-\d{2}$/.test(key)) return null;
  const ms = Date.parse(key + "T00:00:00Z");
  if (Number.isNaN(ms) || day(ms) !== key) return null;
  if (key > today) return today;
  const oldest = day(Date.parse(today + "T00:00:00Z") - MOST_DAYS * DAY_MS);
  return key < oldest ? null : key;
}

/** What a daily report adds, as [day, name, n], or null when it isn't one. */
export function reportCounts(report, place, today = day()) {
  if (!report || typeof report !== "object" || report.schema !== 2) return null;
  const system = report.system ?? {};
  const platform = word(system.platform);
  // The computer by the part that decides how Aulo runs: the Mac's chip, the PC's card.
  const hardware = word(platform === "macos" ? system.chip : system.gpu);
  // The copy and its computer, on the day the report arrives.
  const copy = [
    "report",
    `report.version|${word(report.version, 20)}`,
    `report.platform|${platform}`,
    `report.channel|${word(report.channel)}`,
    `report.country|${place}`,
    `report.os|${word(system.os)}`,
    `report.hardware|${platform}|${hardware}`,
    `report.plan|${word(report.plan)}`,
    `report.can_create|${word(report.canCreate)}`,
    `report.models|${word(report.models)}`,
    `report.auto_update|${report.autoUpdate === false ? "off" : "on"}`,
  ];
  if (report.firstEver === true) copy.push("report.new");
  if (report.firstOfWeek === true) copy.push("report.week");
  if (report.firstOfMonth === true) copy.push("report.month");
  const memory = amount(system.memoryGb, 1024);
  if (memory) copy.push(`report.memory|${platform}|${memory}`);
  const vram = amount(system.gpuMemoryGb, 256);
  if (vram) copy.push(`report.gpu_memory|${vram}`);
  if (typeof system.driverMajor === "number")
    copy.push(`report.driver|${amount(system.driverMajor, 9999)}`);
  const out = copy.map((name) => [today, name, 1]);

  // What happened, on the day it happened.
  for (const [key, entry] of entries(report.days, MOST_DAYS)) {
    const on = reportDay(key, today);
    if (!on || !entry || typeof entry !== "object") continue;
    const add = (name, n) => {
      if (n) out.push([on, name, n]);
    };
    const songs = entry.songs ?? {};
    for (const state of SONG_STATES)
      add(`songs.${state}`, amount(songs[state]));
    add(`songs.completed_by|${platform}|${hardware}`, amount(songs.completed));
    add(`songs.failed_by|${platform}|${hardware}`, amount(songs.failed));
    for (const [reason, n] of entries(songs.failures))
      add(`songs.failure|${word(reason, 32)}`, amount(n));
    for (const [minutes, n] of entries(songs.minutes))
      add(`songs.minutes|${word(minutes, 2)}`, amount(n));
    for (const [band, n] of entries(songs.pace))
      add(`songs.pace|${platform}|${hardware}|${word(band, 4)}`, amount(n));
    for (const [name, n] of entries(entry.counts)) {
      if (COUNTERS.includes(name)) add(`count.${name}`, amount(n));
    }
  }
  return out;
}

/** Add *counts* ([day, name, n]) to their days' counters, in one go. */
export async function record(db, counts) {
  if (!db || !counts.length) return;
  const add = db.prepare(
    "INSERT INTO counts (day, name, n) VALUES (?1, ?2, ?3) " +
      "ON CONFLICT (day, name) DO UPDATE SET n = n + excluded.n",
  );
  await db.batch(counts.map(([on, name, n]) => add.bind(on, name, n)));
}

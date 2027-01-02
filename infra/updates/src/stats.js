// Aulo's usage statistics, counted per UTC day in D1 (binding STATS, table `counts`).
//
// Two kinds of request are counted, and nothing else is kept about either: no IP
// address, no number or name for a computer, no time finer than the day.
//
// - Every update check (GET /v1/check/…): the version, platform, channel and the
//   country Cloudflare places the request in. Each Aulo checks about once a day, so
//   a day's checks come close to the copies of Aulo in use that day.
// - The daily report of a copy whose person shares usage statistics (POST /v1/report,
//   src-tauri/src/usage.rs): counts of what happened, in rough sizes.
//
// A counter's name is its metric and, after "|", what it counts by: "check.version|0.9.9",
// "songs.failure|engine_hang". The stats page (infra/stats) reads them.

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

/** The UTC day of a moment, "2027-01-02". */
export const day = (ms = Date.now()) => new Date(ms).toISOString().slice(0, 10);

/** What an update check adds. */
export function checkCounts({ target, arch, current, channel }, place) {
  const platform = word(`${target}-${arch}`);
  const version = word(current, 20);
  return [
    ["check", 1],
    [`check.version|${version}`, 1],
    [`check.platform|${platform}`, 1],
    [`check.platform_version|${platform}|${version}`, 1],
    [`check.channel|${word(channel)}`, 1],
    [`check.country|${place}`, 1],
  ];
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

const entries = (map) =>
  map && typeof map === "object" && !Array.isArray(map)
    ? Object.entries(map).slice(0, MOST_KEYS)
    : [];

/** What a daily report adds, or null when it isn't one. */
export function reportCounts(report, place) {
  if (!report || typeof report !== "object" || report.schema !== 1) return null;
  const system = report.system ?? {};
  const platform = word(system.platform);
  // The computer by the part that decides how Aulo runs: the Mac's chip, the PC's card.
  const hardware = word(platform === "macos" ? system.chip : system.gpu);
  const counts = [
    ["report", 1],
    [`report.version|${word(report.version, 20)}`, 1],
    [`report.platform|${platform}`, 1],
    [`report.channel|${word(report.channel)}`, 1],
    [`report.country|${place}`, 1],
    [`report.os|${word(system.os)}`, 1],
    [`report.hardware|${platform}|${hardware}`, 1],
    [`report.plan|${word(report.plan)}`, 1],
    [`report.can_create|${word(report.canCreate)}`, 1],
    [`report.models|${word(report.models)}`, 1],
    [`report.auto_update|${report.autoUpdate === false ? "off" : "on"}`, 1],
  ];
  if (report.firstEver === true) counts.push(["report.new", 1]);
  if (report.firstOfWeek === true) counts.push(["report.week", 1]);
  if (report.firstOfMonth === true) counts.push(["report.month", 1]);
  const memory = amount(system.memoryGb, 1024);
  if (memory) counts.push([`report.memory|${platform}|${memory}`, 1]);
  const vram = amount(system.gpuMemoryGb, 256);
  if (vram) counts.push([`report.gpu_memory|${vram}`, 1]);
  if (typeof system.driverMajor === "number")
    counts.push([`report.driver|${amount(system.driverMajor, 9999)}`, 1]);

  const songs = report.songs ?? {};
  for (const state of SONG_STATES) {
    const n = amount(songs[state]);
    if (n) counts.push([`songs.${state}`, n]);
  }
  const completed = amount(songs.completed);
  const failed = amount(songs.failed);
  if (completed)
    counts.push([`songs.completed_by|${platform}|${hardware}`, completed]);
  if (failed) counts.push([`songs.failed_by|${platform}|${hardware}`, failed]);
  for (const [reason, n] of entries(songs.failures)) {
    if (amount(n))
      counts.push([`songs.failure|${word(reason, 32)}`, amount(n)]);
  }
  for (const [minutes, n] of entries(songs.minutes)) {
    if (amount(n))
      counts.push([`songs.minutes|${word(minutes, 2)}`, amount(n)]);
  }
  for (const [band, n] of entries(songs.pace)) {
    if (amount(n))
      counts.push([
        `songs.pace|${platform}|${hardware}|${word(band, 4)}`,
        amount(n),
      ]);
  }
  for (const [name, n] of entries(report.counts)) {
    if (COUNTERS.includes(name) && amount(n))
      counts.push([`count.${name}`, amount(n)]);
  }
  return counts;
}

/** Add *counts* to the day's counters, in one go. */
export async function record(db, when, counts) {
  if (!db || !counts.length) return;
  const add = db.prepare(
    "INSERT INTO counts (day, name, n) VALUES (?1, ?2, ?3) " +
      "ON CONFLICT (day, name) DO UPDATE SET n = n + excluded.n",
  );
  await db.batch(counts.map(([name, n]) => add.bind(when, name, n)));
}

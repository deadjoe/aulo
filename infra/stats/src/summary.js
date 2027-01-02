// Aulo's usage numbers, worked out from the counters the update service keeps per UTC
// day (infra/updates/src/stats.js). The stats page draws this summary, and the same
// JSON can be downloaded, with what every number means (src/text.js, docs/STATS.md).
//
// Rules, the same everywhere:
// - Days are UTC days. "Today" isn't over, so averages and shares use full days only.
// - A copy is one installation of Aulo; each copy counts once a day in "in use",
//   once a week in "this week", once a month in "this month" (Aulo says which of its
//   checks is its first of each: src-tauri/src/updates.rs).
// - Events (new installs, songs, downloads) are totals over the period, today included,
//   on the day they happened.

import { TEXT } from "./text.js";

const DAY_MS = 86_400_000;

export const day = (ms) => new Date(ms).toISOString().slice(0, 10);
const plus = (d, n) => day(Date.parse(d + "T00:00:00Z") + n * DAY_MS);

/** The first day of a period of *days* days ending today. */
export function since(days, now = Date.now()) {
  return day(now - (days - 1) * DAY_MS);
}

/** Monday of *d*'s week, and the first of *d*'s month and of the month before. */
export function calendar(d) {
  const weekday = (new Date(d + "T00:00:00Z").getUTCDay() + 6) % 7;
  const monday = plus(d, -weekday);
  const first = d.slice(0, 8) + "01";
  const lastMonthEnd = plus(first, -1);
  return {
    monday,
    lastMonday: plus(monday, -7),
    lastSunday: plus(monday, -1),
    first,
    lastFirst: lastMonthEnd.slice(0, 8) + "01",
    lastMonthEnd,
  };
}

/** The oldest day the summary of a *days*-day period needs (last month included). */
export function oldestNeeded(days, now = Date.now()) {
  const from = since(days, now);
  const { lastFirst, lastMonday } = calendar(day(now));
  return [from, lastFirst, lastMonday].sort()[0];
}

const one = (n) => Math.round(n * 10) / 10;
const rate = (part, whole) => (whole ? one((part / whole) * 100) : null);

function daysBetween(a, b) {
  const out = [];
  for (let d = a; d <= b; d = plus(d, 1)) out.push(d);
  return out;
}

/**
 * The summary for the *days* days ending today, from *rows* ([day, name, n]) that
 * reach back to at least `oldestNeeded(days, now)`.
 */
export function summarize(rows, days, now = Date.now()) {
  const today = day(now);
  const yesterday = plus(today, -1);
  const from = since(days, now);
  const period = daysBetween(from, today);
  const full = period.slice(0, -1);
  const cal = calendar(today);

  const byDay = new Map();
  for (const [d, name, n] of rows) {
    let names = byDay.get(d);
    if (!names) byDay.set(d, (names = new Map()));
    names.set(name, (names.get(name) ?? 0) + n);
  }
  const at = (d, name) => byDay.get(d)?.get(name) ?? 0;
  const sum = (name, list) => list.reduce((s, d) => s + at(d, name), 0);
  const range = (name, a, b) => sum(name, daysBetween(a, b));

  /** Counters under *prefix* ("copies.day.version|", "count.") over *list*, as
   * [key, total], largest first. */
  function split(prefix, list) {
    if (!prefix.endsWith(".")) prefix += "|";
    const totals = new Map();
    for (const d of list) {
      for (const [name, n] of byDay.get(d) ?? []) {
        if (name.startsWith(prefix)) {
          const key = name.slice(prefix.length);
          totals.set(key, (totals.get(key) ?? 0) + n);
        }
      }
    }
    return [...totals].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1));
  }

  /** Copies by *prefix*: how many a day on average over the full days, and the share. */
  function perDay(prefix) {
    const items = split(prefix, full);
    const whole = items.reduce((s, [, n]) => s + n, 0);
    return {
      days: full.length,
      items: items.map(([key, n]) => ({
        key,
        perDay: full.length ? one(n / full.length) : 0,
        percent: rate(n, whole),
      })),
    };
  }

  /** Events by *prefix*: totals over the period, today included, and the share. */
  function total(prefix) {
    const items = split(prefix, period);
    const whole = items.reduce((s, [, n]) => s + n, 0);
    return {
      items: items.map(([key, n]) => ({
        key,
        count: n,
        percent: rate(n, whole),
      })),
    };
  }

  const finished = sum("songs.completed", period);
  const failed = sum("songs.failed", period);
  const inUseYesterday = at(yesterday, "copies.day");
  const sharingYesterday = at(yesterday, "report");

  const computers = new Map();
  for (const [key, n] of split("songs.completed_by", period))
    computers.set(key, { finished: n, failed: 0, pace: [] });
  for (const [key, n] of split("songs.failed_by", period)) {
    if (!computers.has(key))
      computers.set(key, { finished: 0, failed: 0, pace: [] });
    computers.get(key).failed = n;
  }
  for (const [key, n] of split("songs.pace", period)) {
    const cut = key.lastIndexOf("|");
    const computer = key.slice(0, cut);
    if (!computers.has(computer))
      computers.set(computer, { finished: 0, failed: 0, pace: [] });
    computers.get(computer).pace.push([key.slice(cut + 1), n]);
  }

  return {
    about: "Aulo usage statistics",
    generatedAt: new Date(now).toISOString(),
    timeZone: "UTC",
    period: {
      days,
      from,
      to: today,
      fullDays: full.length,
      todayIncluded: "events only; averages and shares use full days",
    },
    headline: {
      inUseYesterday: { value: inUseYesterday, day: yesterday },
      inUseAverage: {
        value: full.length ? one(sum("copies.day", full) / full.length) : 0,
        from,
        to: yesterday,
      },
      inUseThisWeek: {
        value: range("copies.week", cal.monday, today),
        from: cal.monday,
        to: today,
      },
      inUseLastWeek: {
        value: range("copies.week", cal.lastMonday, cal.lastSunday),
        from: cal.lastMonday,
        to: cal.lastSunday,
      },
      inUseThisMonth: {
        value: range("copies.month", cal.first, today),
        from: cal.first,
        to: today,
      },
      inUseLastMonth: {
        value: range("copies.month", cal.lastFirst, cal.lastMonthEnd),
        from: cal.lastFirst,
        to: cal.lastMonthEnd,
      },
      newInstalls: { value: sum("copies.new", period), from, to: today },
      sharingYesterday: {
        value: sharingYesterday,
        percentOfInUse: rate(sharingYesterday, inUseYesterday),
        day: yesterday,
      },
      songsFinished: { value: finished, from, to: today },
      successRate: {
        value: rate(finished, finished + failed),
        finished,
        failed,
        from,
        to: today,
      },
    },
    daily: period.map((d) => ({
      day: d,
      inUse: at(d, "copies.day"),
      newInstalls: at(d, "copies.new"),
      sharing: at(d, "report"),
      songsStarted: at(d, "songs.started"),
      songsFinished: at(d, "songs.completed"),
      songsFailed: at(d, "songs.failed"),
      songsCancelled: at(d, "songs.cancelled"),
      songsInterrupted: at(d, "songs.interrupted"),
      checks: at(d, "check"),
      olderVersionChecks: at(d, "check.legacy"),
    })),
    inUseBy: {
      version: perDay("copies.day.version"),
      platform: perDay("copies.day.platform"),
      channel: perDay("copies.day.channel"),
      country: perDay("copies.day.country"),
    },
    sharingBy: {
      hardware: perDay("report.hardware"),
      memory: perDay("report.memory"),
      gpuMemory: perDay("report.gpu_memory"),
      os: perDay("report.os"),
      plan: perDay("report.plan"),
      canCreate: perDay("report.can_create"),
      models: perDay("report.models"),
      autoUpdate: perDay("report.auto_update"),
    },
    newInstallsBy: {
      platform: total("copies.new.platform"),
      country: total("copies.new.country"),
    },
    songs: {
      started: sum("songs.started", period),
      finished,
      failed,
      cancelled: sum("songs.cancelled", period),
      interrupted: sum("songs.interrupted", period),
      instrumental: sum("songs.instrumental", period),
      failures: total("songs.failure"),
      minutes: total("songs.minutes"),
      byComputer: [...computers]
        .map(([computer, c]) => ({
          computer,
          finished: c.finished,
          failed: c.failed,
          failurePercent: rate(c.failed, c.finished + c.failed),
          usualPace: c.pace.sort((a, b) => b[1] - a[1])[0]?.[0] ?? null,
        }))
        .sort((a, b) => b.finished + b.failed - (a.finished + a.failed)),
    },
    actions: total("count."),
    olderVersionChecks: sum("check.legacy", period),
    definitions: definitions(),
  };
}

/** What each number means, in English and Chinese, from the page's own text. */
export function definitions() {
  const out = {};
  for (const key of Object.keys(TEXT.en.defs)) {
    out[key] = { en: TEXT.en.defs[key], zh: TEXT.zh.defs[key] };
  }
  return out;
}

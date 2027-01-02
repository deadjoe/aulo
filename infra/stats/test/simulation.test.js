// Checks the numbers end to end against the truth: copies of Aulo that each know who
// they are (as only this test does) use Aulo on random days, check for updates as
// src-tauri/src/updates.rs does (marks d, w, m, n), send reports as usage.rs does, the
// update service counts them (infra/updates/src/stats.js), and the summary must give
// exactly the numbers counted from the copies themselves.
import assert from "node:assert/strict";
import { test } from "node:test";
import { checkCounts, reportCounts } from "../../updates/src/stats.js";
import { calendar, summarize } from "../src/summary.js";

const DAY = 86_400_000;
const day = (ms) => new Date(ms).toISOString().slice(0, 10);
/** As usage::periods: UTC day, Monday week, month. */
function periods(ms) {
  const d = day(ms);
  return [d, `w${Math.floor((Math.floor(ms / DAY) + 3) / 7)}`, d.slice(0, 7)];
}

let seed = 11;
const random = () => (seed = (seed * 16807) % 2147483647) / 2147483647;

test("the summary's copies, weeks, months, installs and songs match the copies themselves", () => {
  // Today: Wednesday 2027-03-10, noon UTC. 100 days of history.
  const now = Date.parse("2027-03-10T12:00:00Z");
  const start = now - 99 * DAY;
  const copies = Array.from({ length: 60 }, (_, i) => ({
    id: i,
    // Copies install on different days; some use Aulo most days, some rarely.
    installed: start + Math.floor(random() * 95) * DAY,
    often: random(),
    sharing: random() < 0.6,
    platform: random() < 0.5 ? "darwin" : "windows",
    saved: {},
    usedOn: new Set(),
    songs: new Map(),
  }));
  const rows = [];
  const add = (d, name, n) => rows.push([d, name, n]);

  for (let t = start; t <= now; t += DAY) {
    for (const c of copies) {
      if (t < c.installed || random() > c.often) continue;
      // Opened at a random time of the day (before now, on the last day).
      const at =
        t - (t % DAY) + Math.floor(random() * (t === now ? 12 : 24) * 3600_000);
      // Checks 1 to 4 times that day (by hand, retries, long sessions).
      const checks = 1 + Math.floor(random() * 4);
      for (let k = 0; k < checks; k++) {
        const [d, w, m] = periods(at);
        const s = c.saved;
        let marks = "";
        if (s.day !== d) marks += "d";
        if (s.week !== w) marks += "w";
        if (s.month !== m) marks += "m";
        if (!s.checked && !s.day) marks += "n";
        const request = { cf: { country: "JP" } };
        const asked = new Set([...marks]);
        for (const [name, n] of checkCounts(
          {
            target: c.platform,
            arch: c.platform === "darwin" ? "aarch64" : "x86_64",
            current: "1.0.0",
            channel: "stable",
          },
          "JP",
          asked,
        ))
          add(d, name, n);
        void request;
        Object.assign(s, { checked: true, day: d, week: w, month: m });
      }
      c.usedOn.add(day(at));
      if (c.sharing) {
        // One report that day, with the day's songs (some failed).
        const made = Math.floor(random() * 4);
        const failed = random() < 0.2 ? 1 : 0;
        c.songs.set(day(at), [made, failed]);
        const report = {
          schema: 2,
          firstEver: false,
          firstOfWeek: false,
          firstOfMonth: false,
          version: "1.0.0",
          channel: "stable",
          autoUpdate: true,
          system: {
            platform: c.platform === "darwin" ? "macos" : "windows",
            chip: "Apple M2",
            gpu: "GeForce RTX 3060",
            memoryGb: 16,
          },
          plan: "full",
          canCreate: "ready",
          models: "verified",
          days: { [day(at)]: { songs: { completed: made, failed } } },
        };
        for (const [d, name, n] of reportCounts(report, "JP", day(at)))
          add(d, name, n);
      }
    }
  }

  const s = summarize(rows, 30, now);
  const today = day(now);
  const yesterday = day(now - DAY);
  const cal = calendar(today);
  const distinct = (from, to) =>
    copies.filter((c) => [...c.usedOn].some((d) => d >= from && d <= to))
      .length;
  const h = s.headline;

  assert.equal(h.inUseYesterday.value, distinct(yesterday, yesterday));
  assert.equal(h.inUseThisWeek.value, distinct(cal.monday, today));
  assert.equal(h.inUseLastWeek.value, distinct(cal.lastMonday, cal.lastSunday));
  assert.equal(h.inUseThisMonth.value, distinct(cal.first, today));
  assert.equal(
    h.inUseLastMonth.value,
    distinct(cal.lastFirst, cal.lastMonthEnd),
  );
  const from = s.period.from;
  const installed = copies.filter((c) => {
    const first = [...c.usedOn].sort()[0];
    return first && first >= from && first <= today;
  }).length;
  assert.equal(h.newInstalls.value, installed);
  // The daily average over the 29 full days.
  let total = 0;
  for (let t = now - 29 * DAY; t < now - DAY + 1; t += DAY)
    total += distinct(day(t), day(t));
  assert.equal(h.inUseAverage.value, Math.round((total / 29) * 10) / 10);
  // Each day's copies in use.
  for (const row of s.daily)
    assert.equal(row.inUse, distinct(row.day, row.day));
  // Songs, on their own day.
  let finished = 0;
  let failed = 0;
  for (const c of copies)
    for (const [d, [m, f]] of c.songs)
      if (d >= from && d <= today) {
        finished += m;
        failed += f;
      }
  assert.equal(h.songsFinished.value, finished);
  assert.equal(h.successRate.failed, failed);
  // Sharing yesterday: the sharing copies used yesterday.
  assert.equal(
    h.sharingYesterday.value,
    copies.filter((c) => c.sharing && c.usedOn.has(yesterday)).length,
  );
  // The sanity of the test itself: copies checked far more often than they were counted.
  const checks = s.daily.reduce((n, r) => n + r.checks, 0);
  const inUse = s.daily.reduce((n, r) => n + r.inUse, 0);
  assert.ok(checks > inUse * 1.5, `${checks} checks, ${inUse} copy-days`);
});

test("weeks start on Monday and months on the 1st, in UTC", () => {
  assert.deepEqual(calendar("2027-03-10"), {
    monday: "2027-03-08",
    lastMonday: "2027-03-01",
    lastSunday: "2027-03-07",
    first: "2027-03-01",
    lastFirst: "2027-02-01",
    lastMonthEnd: "2027-02-28",
  });
  // A Sunday, and the 1st of January.
  assert.equal(calendar("2027-03-14").monday, "2027-03-08");
  assert.equal(calendar("2027-01-01").lastFirst, "2026-12-01");
  assert.equal(calendar("2027-01-01").lastMonthEnd, "2026-12-31");
});

test("averages and shares leave out today, which isn't over", () => {
  const now = Date.parse("2027-03-10T12:00:00Z");
  const rows = [
    ["2027-03-09", "copies.day", 4],
    ["2027-03-09", "copies.day.version|1.0.0", 3],
    ["2027-03-09", "copies.day.version|1.0.1", 1],
    ["2027-03-10", "copies.day", 9],
    ["2027-03-10", "copies.day.version|1.0.1", 9],
    ["2027-03-10", "copies.new", 2],
  ];
  const s = summarize(rows, 7, now);
  assert.equal(s.headline.inUseAverage.value, Math.round((4 / 6) * 10) / 10);
  assert.deepEqual(s.inUseBy.version.items, [
    { key: "1.0.0", perDay: 0.5, percent: 75 },
    { key: "1.0.1", perDay: 0.2, percent: 25 },
  ]);
  assert.deepEqual(
    summarize(
      [
        ["2027-03-09", "count.export.mp3", 2],
        ["2027-03-10", "count.video", 1],
      ],
      7,
      now,
    ).actions.items,
    [
      { key: "export.mp3", count: 2, percent: 66.7 },
      { key: "video", count: 1, percent: 33.3 },
    ],
  );
  // Events count today too.
  assert.equal(s.headline.newInstalls.value, 2);
  assert.equal(s.daily.at(-1).inUse, 9);
  // Every number says what it is, in both languages.
  for (const key of Object.keys(s.headline)) {
    assert.ok(s.definitions[key]?.en && s.definitions[key]?.zh, key);
  }
});

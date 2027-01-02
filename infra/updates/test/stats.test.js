import assert from "node:assert/strict";
import { test } from "node:test";
import { handle, REPORT_BYTES } from "../src/index.js";
import { record, reportCounts, word } from "../src/stats.js";

/** D1 that keeps counters in a Map, as the upsert would. */
function d1() {
  const counts = new Map();
  return {
    counts,
    prepare(sql) {
      assert.match(
        sql,
        /ON CONFLICT \(day, name\) DO UPDATE SET n = n \+ excluded\.n/,
      );
      return {
        bind: (day, name, n) => ({ day, name, n }),
      };
    },
    async batch(statements) {
      for (const { day, name, n } of statements) {
        const key = `${day} ${name}`;
        counts.set(key, (counts.get(key) ?? 0) + n);
      }
    },
  };
}

const kv = {
  async get() {
    return null;
  },
};

/** Run a request with a context that collects the background work. */
async function run(request, db) {
  const waits = [];
  const response = await handle(
    request,
    { RELEASES: kv, STATS: db },
    {
      waitUntil: (p) => waits.push(p),
    },
  );
  await Promise.all(waits);
  return response;
}

const today = new Date().toISOString().slice(0, 10);
const names = (db) =>
  Object.fromEntries([...db.counts].map(([k, n]) => [k.slice(11), n]));

const REPORT = {
  schema: 1,
  firstOfWeek: true,
  firstOfMonth: false,
  firstEver: false,
  version: "0.9.9",
  channel: "beta",
  autoUpdate: true,
  system: {
    platform: "windows",
    os: "Windows 11",
    chip: null,
    memoryGb: 32,
    gpu: "GeForce RTX 2070",
    gpuMemoryGb: 8,
    gpuCompute: "7.5",
    driverMajor: 566,
  },
  plan: "small",
  canCreate: "ready",
  models: "verified",
  songs: {
    started: 3,
    completed: 2,
    failed: 1,
    cancelled: 0,
    interrupted: 0,
    failures: { engine_hang: 1 },
    instrumental: 1,
    minutes: { 2: 1, 3: 1 },
    pace: { "2-3": 2 },
  },
  counts: { video: 1, "export.mp3": 2 },
};

test("an update check from Aulo is counted by version, platform, channel and country", async () => {
  const db = d1();
  const request = new Request(
    "https://updates.aulo.studio/v1/check/windows/x86_64/0.9.9?channel=beta&bucket=5",
    { headers: { "user-agent": "tauri-plugin-updater/2.14.1" } },
  );
  Object.defineProperty(request, "cf", { value: { country: "CN" } });
  assert.equal((await run(request, db)).status, 204);
  assert.deepEqual(names(db), {
    check: 1,
    "check.version|0.9.9": 1,
    "check.platform|windows-x86_64": 1,
    "check.platform_version|windows-x86_64|0.9.9": 1,
    "check.channel|beta": 1,
    "check.country|CN": 1,
  });
  assert.ok([...db.counts.keys()].every((k) => k.startsWith(today)));
});

test("checks by anything else than Aulo's updater, or for nothing real, aren't counted", async () => {
  const db = d1();
  for (const [path, agent] of [
    ["/v1/check/windows/x86_64/0.9.9", "curl/8"],
    ["/v1/check/windows/x86_64/0.9.9", ""],
    ["/v1/check/linux/x86_64/0.9.9", "tauri-plugin-updater/2.14.1"],
    ["/v1/check/darwin/aarch64/latest", "tauri-plugin-updater/2.14.1"],
  ]) {
    await run(
      new Request(`https://updates.aulo.studio${path}`, {
        headers: { "user-agent": agent },
      }),
      db,
    );
  }
  assert.equal(db.counts.size, 0);
});

test("a daily report adds its counts, with nothing that names a computer", async () => {
  const db = d1();
  const body = JSON.stringify(REPORT);
  const response = await run(
    new Request("https://updates.aulo.studio/v1/report", {
      method: "POST",
      headers: {
        "content-type": "application/json",
        "content-length": String(body.length),
      },
      body,
    }),
    db,
  );
  assert.equal(response.status, 204);
  const counted = names(db);
  assert.equal(counted.report, 1);
  assert.equal(counted["report.week"], 1);
  assert.equal(counted["report.month"], undefined);
  assert.equal(counted["report.hardware|windows|GeForce RTX 2070"], 1);
  assert.equal(counted["report.country|XX"], 1);
  assert.equal(counted["songs.completed"], 2);
  assert.equal(counted["songs.failed_by|windows|GeForce RTX 2070"], 1);
  assert.equal(counted["songs.failure|engine_hang"], 1);
  assert.equal(counted["songs.pace|windows|GeForce RTX 2070|2-3"], 2);
  assert.equal(counted["count.export.mp3"], 2);
  assert.equal(counted["songs.cancelled"], undefined);
});

test("reports that are too large, not JSON or not a report are refused", async () => {
  const db = d1();
  const post = (body, length = String(body.length)) =>
    run(
      new Request("https://updates.aulo.studio/v1/report", {
        method: "POST",
        headers: { "content-length": length },
        body,
      }),
      db,
    );
  assert.equal((await post("x".repeat(REPORT_BYTES + 1))).status, 413);
  assert.equal((await post("{", "1")).status, 400);
  assert.equal((await post(JSON.stringify({ schema: 2 }))).status, 400);
  assert.equal(
    (await run(new Request("https://updates.aulo.studio/v1/report"), db))
      .status,
    405,
  );
  assert.equal(db.counts.size, 0);
});

test("odd values become 'other' and counts are capped, so a report can't write names", () => {
  assert.equal(word("GeForce RTX 2070"), "GeForce RTX 2070");
  for (const odd of ["a|b", "<script>", "x".repeat(41), "", 7, null]) {
    assert.equal(word(odd), "other");
  }
  const counts = reportCounts(
    {
      ...REPORT,
      version: "0.9.9|check",
      songs: {
        completed: 1e9,
        failures: Object.fromEntries(
          Array.from({ length: 50 }, (_, i) => [`r${i}`, 1]),
        ),
      },
      counts: { video: -3, "evil|x": 5 },
    },
    "US",
  );
  const map = Object.fromEntries(counts);
  assert.equal(map["report.version|other"], 1);
  assert.equal(map["songs.completed"], 500);
  assert.equal(
    counts.filter(([n]) => n.startsWith("songs.failure|")).length,
    20,
  );
  assert.ok(!counts.some(([n]) => n.startsWith("count.")));
});

test("without a database nothing is counted and the answer still comes", async () => {
  await record(undefined, today, [["check", 1]]);
  const response = await handle(
    new Request("https://updates.aulo.studio/v1/check/windows/x86_64/0.9.9", {
      headers: { "user-agent": "tauri-plugin-updater/2.14.1" },
    }),
    { RELEASES: kv },
  );
  assert.equal(response.status, 204);
});

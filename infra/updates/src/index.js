// Aulo's update service, updates.aulo.studio (see docs/RELEASING.md).
//
// Aulo asks GET /v1/check/{target}/{arch}/{version}?channel=stable|beta&bucket=0-99 and
// gets 204 (nothing new) or the release Tauri's updater expects. What is offered lives in
// Workers KV (binding RELEASES), written only by the release workflows:
//
//   channel/<stable|beta>        {"version": "0.9.9", "rollout": 100}
//   release/<version>            {"version", "pubDate", "notes", "modelsChange"}
//   release/<version>/<platform> {"url", "signature", "engine"?}   platform: darwin-aarch64, windows-x86_64
//
// A channel offers its version to the computers whose bucket is below `rollout`, so a
// release can reach part of everyone first; rollout 0 stops offering it. The beta channel
// also gets what stable offers, whichever is newer. Nothing is logged or stored per request:
// checks and the daily usage reports (POST /v1/report) only add to counters per day in
// D1 (src/stats.js).

import {
  checkCounts,
  country,
  day,
  marks,
  record,
  reportCounts,
} from "./stats.js";

export const CHANNELS = ["stable", "beta"];
export const PLATFORMS = ["darwin-aarch64", "windows-x86_64"];

const VERSION = /^(\d+)\.(\d+)\.(\d+)$/;

/** x.y.z as numbers, or null. */
export function parseVersion(text) {
  const match = VERSION.exec(text ?? "");
  return match ? match.slice(1).map(Number) : null;
}

/** Negative, zero or positive, as a is older than, the same as, or newer than b. */
export function compareVersions(a, b) {
  const [x, y] = [parseVersion(a), parseVersion(b)];
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] - y[i];
  return 0;
}

const HEADERS = {
  "cache-control": "no-store",
  "x-content-type-options": "nosniff",
};
const none = () => new Response(null, { status: 204, headers: HEADERS });
const json = (body, status = 200) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { ...HEADERS, "content-type": "application/json" },
  });

// What this copy of the Worker read lately, per namespace. However many checks arrive, each
// key is read from KV at most once a minute here, so a flood of requests costs no KV reads;
// a promote or pull reaches every computer within about two minutes (KV's own spread).
export const REMEMBER_MS = 60_000;
const remembered = new WeakMap();

async function read(kv, key, now = Date.now()) {
  let keys = remembered.get(kv);
  if (!keys) remembered.set(kv, (keys = new Map()));
  const kept = keys.get(key);
  if (kept && now - kept.at < REMEMBER_MS) return kept.value;
  const text = await kv.get(key);
  let value = null;
  if (text !== null) {
    try {
      value = JSON.parse(text);
    } catch {
      value = null;
    }
  }
  keys.set(key, { at: now, value });
  return value;
}

/** The release this computer should get, or null. */
export async function offer(kv, { target, arch, current, channel, bucket }) {
  const platform = `${target}-${arch}`;
  if (!PLATFORMS.includes(platform) || !parseVersion(current)) return null;
  const channels = channel === "beta" ? ["stable", "beta"] : ["stable"];
  let best = null;
  for (const name of channels) {
    const record = await read(kv, `channel/${name}`);
    if (!record || !parseVersion(record.version)) continue;
    const rollout = Number(record.rollout);
    if (!(bucket < rollout)) continue;
    if (compareVersions(record.version, current) <= 0) continue;
    if (best && compareVersions(record.version, best) <= 0) continue;
    best = record.version;
  }
  if (!best) return null;
  const [release, build] = await Promise.all([
    read(kv, `release/${best}`),
    read(kv, `release/${best}/${platform}`),
  ]);
  if (!release || !build?.url || !build?.signature) return null;
  const answer = {
    version: best,
    notes: release.notes ?? "",
    pub_date: release.pubDate,
    url: build.url,
    signature: build.signature,
  };
  if (release.modelsChange) answer.modelsChange = true;
  if (build.engine) answer.engine = build.engine;
  return answer;
}

/** The request's question, or null when it isn't one. */
export function question(url) {
  if (url.pathname.length > 80) return null;
  const parts = url.pathname.split("/").filter(Boolean);
  if (parts.length !== 5 || parts[0] !== "v1" || parts[1] !== "check")
    return null;
  // Aulo's own names and numbers need no escapes; anything escaped isn't a check.
  if (!parts.every((part) => /^[A-Za-z0-9._-]+$/.test(part))) return null;
  const [, , target, arch, current] = parts;
  const channel = CHANNELS.includes(url.searchParams.get("channel"))
    ? url.searchParams.get("channel")
    : "stable";
  const raw = url.searchParams.get("bucket");
  const number = /^\d{1,2}$/.test(raw ?? "") ? Number(raw) : NaN;
  // A computer that doesn't say gets a release only once everyone does.
  const bucket = Number.isInteger(number) && number < 100 ? number : 99;
  return { target, arch, current, channel, bucket };
}

/** A check Aulo itself made: its updater's own name, a known platform, a version.
 * Release checks, the deploy's own test and most probes don't count. */
export function fromAulo(request, { target, arch, current }) {
  return (
    (request.headers.get("user-agent") ?? "").startsWith(
      "tauri-plugin-updater/",
    ) &&
    PLATFORMS.includes(`${target}-${arch}`) &&
    parseVersion(current) !== null
  );
}

/** The largest report accepted; one reaching back 60 busy days is about 30 KB. */
export const REPORT_BYTES = 64 * 1024;

/** Count in the background: the answer never waits for it, nor fails with it. */
function count(env, ctx, counts) {
  const work = record(env.STATS, counts).catch(() => undefined);
  if (ctx?.waitUntil) ctx.waitUntil(work);
  return work;
}

async function report(request, env, ctx) {
  const length = Number(request.headers.get("content-length") ?? NaN);
  if (!(length > 0 && length <= REPORT_BYTES))
    return json({ error: "too large" }, 413);
  const text = await request.text();
  if (text.length > REPORT_BYTES) return json({ error: "too large" }, 413);
  let body;
  try {
    body = JSON.parse(text);
  } catch {
    return json({ error: "not a report" }, 400);
  }
  const counts = reportCounts(body, country(request));
  if (!counts) return json({ error: "not a report" }, 400);
  count(env, ctx, counts);
  return none();
}

export async function handle(request, env, ctx) {
  const url = new URL(request.url);
  if (url.pathname === "/v1/report") {
    if (request.method !== "POST") {
      return new Response(null, { status: 405, headers: { allow: "POST" } });
    }
    return report(request, env, ctx);
  }
  if (request.method !== "GET" && request.method !== "HEAD") {
    return new Response(null, { status: 405, headers: { allow: "GET, HEAD" } });
  }
  if (url.pathname === "/health") return json({ ok: true });
  const asked = question(url);
  if (!asked) return json({ error: "not found" }, 404);
  const answer = await offer(env.RELEASES, asked);
  if (request.method === "GET" && fromAulo(request, asked)) {
    const today = day();
    count(
      env,
      ctx,
      checkCounts(asked, country(request), marks(url)).map(([name, n]) => [
        today,
        name,
        n,
      ]),
    );
  }
  return answer ? json(answer) : none();
}

export default { fetch: handle };

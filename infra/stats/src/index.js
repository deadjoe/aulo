// Aulo's usage statistics page, stats.aulo.studio (docs/STATS.md).
//
// It shows the counters the update service keeps in D1 (infra/updates/src/stats.js).
// Every request must carry a valid Cloudflare Access token (src/access.js); the page
// itself writes nothing.

import { signedIn } from "./access.js";
import { PAGE } from "./page.js";
import { APP } from "./app.js";

/** The periods the page offers, in days. */
export const PERIODS = [7, 30, 90, 365];

const SECURITY = {
  "x-content-type-options": "nosniff",
  "referrer-policy": "no-referrer",
  "x-frame-options": "DENY",
  "content-security-policy":
    "default-src 'none'; script-src 'self'; style-src 'unsafe-inline'; " +
    "connect-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'none'; " +
    "frame-ancestors 'none'",
};

const respond = (body, type, status = 200, extra = {}) =>
  new Response(body, {
    status,
    headers: {
      ...SECURITY,
      "content-type": type,
      "cache-control": "no-store",
      ...extra,
    },
  });

/** The UTC day *days* − 1 days before *now*: a period of *days* days ending today. */
export function since(days, now = Date.now()) {
  return new Date(now - (days - 1) * 86_400_000).toISOString().slice(0, 10);
}

export async function counts(db, days, now = Date.now()) {
  const from = since(days, now);
  const { results } = await db
    .prepare("SELECT day, name, n FROM counts WHERE day >= ?1 ORDER BY day")
    .bind(from)
    .all();
  return {
    days,
    from,
    today: new Date(now).toISOString().slice(0, 10),
    rows: results.map((r) => [r.day, r.name, r.n]),
  };
}

export async function handle(request, env, fetcher = fetch) {
  if (request.method !== "GET" && request.method !== "HEAD") {
    return respond("", "text/plain", 405, { allow: "GET, HEAD" });
  }
  const who = await signedIn(request, env, fetcher);
  if (!who) {
    return respond(
      "This page is private. Sign in through Cloudflare Access at stats.aulo.studio.",
      "text/plain; charset=utf-8",
      403,
    );
  }
  const url = new URL(request.url);
  if (url.pathname === "/") return respond(PAGE, "text/html; charset=utf-8");
  if (url.pathname === "/app.js")
    return respond(APP, "text/javascript; charset=utf-8");
  if (url.pathname === "/api/counts") {
    const days = Number(url.searchParams.get("days"));
    if (!PERIODS.includes(days))
      return respond('{"error":"period"}', "application/json", 400);
    if (!env.STATS)
      return respond('{"error":"no database"}', "application/json", 503);
    return respond(
      JSON.stringify(await counts(env.STATS, days)),
      "application/json",
    );
  }
  return respond("Not found", "text/plain", 404);
}

export default { fetch: (request, env) => handle(request, env) };

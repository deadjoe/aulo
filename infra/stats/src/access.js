// Cloudflare Access in front of stats.aulo.studio: Access signs in the person, then
// passes each request on with a signed token (the Cf-Access-Jwt-Assertion header).
// This checks that token itself, so the page stays closed even if the Access
// application were removed or the Worker reached some other way. Nothing configured
// means nothing is let in.

const enc = new TextEncoder();

function base64url(text) {
  const b64 = text.replace(/-/g, "+").replace(/_/g, "/");
  const padded = b64 + "=".repeat((4 - (b64.length % 4)) % 4);
  return Uint8Array.from(atob(padded), (c) => c.charCodeAt(0));
}

const decodeJson = (part) =>
  JSON.parse(new TextDecoder().decode(base64url(part)));

/** The team's signing keys, kept for an hour per Worker copy. */
const cache = new Map();
const KEEP_MS = 60 * 60 * 1000;

async function keys(team, fetcher) {
  const kept = cache.get(team);
  if (kept && Date.now() - kept.at < KEEP_MS) return kept.keys;
  const response = await fetcher(`${team}/cdn-cgi/access/certs`);
  if (!response.ok) throw new Error(`certs answered ${response.status}`);
  const { keys: list } = await response.json();
  cache.set(team, { at: Date.now(), keys: list });
  return list;
}

/** "https://name.cloudflareaccess.com", or null when it isn't one. */
export function teamOrigin(value) {
  const text = (value ?? "").trim().replace(/\/+$/, "");
  const origin = text.startsWith("https://") ? text : `https://${text}`;
  return /^https:\/\/[a-z0-9-]+\.cloudflareaccess\.com$/.test(origin)
    ? origin
    : null;
}

/**
 * The signed-in person's email when the request carries a valid Access token for
 * this application, otherwise null.
 */
export async function signedIn(
  request,
  env,
  fetcher = fetch,
  now = Date.now(),
) {
  const team = teamOrigin(env.ACCESS_TEAM_DOMAIN);
  const audience = (env.ACCESS_AUD ?? "").trim();
  if (!team || !/^[0-9a-f]{64}$/.test(audience)) return null;
  const token = request.headers.get("cf-access-jwt-assertion");
  if (!token) return null;
  const parts = token.split(".");
  if (parts.length !== 3) return null;
  try {
    const header = decodeJson(parts[0]);
    const claims = decodeJson(parts[1]);
    if (header.alg !== "RS256") return null;
    const jwk = (await keys(team, fetcher)).find((k) => k.kid === header.kid);
    if (!jwk) return null;
    const key = await crypto.subtle.importKey(
      "jwk",
      jwk,
      { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" },
      false,
      ["verify"],
    );
    const valid = await crypto.subtle.verify(
      "RSASSA-PKCS1-v1_5",
      key,
      base64url(parts[2]),
      enc.encode(`${parts[0]}.${parts[1]}`),
    );
    if (!valid) return null;
    const audiences = Array.isArray(claims.aud) ? claims.aud : [claims.aud];
    const seconds = now / 1000;
    if (
      claims.iss !== team ||
      !audiences.includes(audience) ||
      !(claims.exp > seconds) ||
      (claims.nbf !== undefined && claims.nbf > seconds + 60)
    ) {
      return null;
    }
    return typeof claims.email === "string" ? claims.email : "signed in";
  } catch {
    return null;
  }
}

/** For tests: forget the signing keys. */
export const forgetKeys = () => cache.clear();

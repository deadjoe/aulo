import assert from "node:assert/strict";
import { test } from "node:test";
import { forgetKeys, signedIn, teamOrigin } from "../src/access.js";
import { counts, handle, since } from "../src/index.js";
import { APP } from "../src/app.js";

const TEAM = "https://aulo.cloudflareaccess.com";
const AUD = "a".repeat(64);
const ENV = { ACCESS_TEAM_DOMAIN: TEAM, ACCESS_AUD: AUD };

const b64url = (bytes) =>
  Buffer.from(bytes)
    .toString("base64")
    .replace(/\+/g, "-")
    .replace(/\//g, "_")
    .replace(/=+$/, "");

const pair = await crypto.subtle.generateKey(
  {
    name: "RSASSA-PKCS1-v1_5",
    modulusLength: 2048,
    publicExponent: new Uint8Array([1, 0, 1]),
    hash: "SHA-256",
  },
  true,
  ["sign", "verify"],
);
const jwk = {
  ...(await crypto.subtle.exportKey("jwk", pair.publicKey)),
  kid: "k1",
};
const certs = async (url) => {
  assert.equal(url, `${TEAM}/cdn-cgi/access/certs`);
  return new Response(JSON.stringify({ keys: [jwk] }));
};

async function token(
  claims,
  header = { alg: "RS256", kid: "k1" },
  key = pair.privateKey,
) {
  const head = b64url(JSON.stringify(header));
  const body = b64url(JSON.stringify(claims));
  const sig = await crypto.subtle.sign(
    "RSASSA-PKCS1-v1_5",
    key,
    new TextEncoder().encode(`${head}.${body}`),
  );
  return `${head}.${body}.${b64url(new Uint8Array(sig))}`;
}

const good = () => ({
  iss: TEAM,
  aud: [AUD],
  email: "owner@example.com",
  exp: Math.floor(Date.now() / 1000) + 600,
});

const request = (path, jwt) =>
  new Request(`https://stats.aulo.studio${path}`, {
    headers: jwt ? { "cf-access-jwt-assertion": jwt } : {},
  });

test("the team domain must be a Cloudflare Access team", () => {
  assert.equal(teamOrigin("aulo.cloudflareaccess.com"), TEAM);
  assert.equal(teamOrigin("https://aulo.cloudflareaccess.com/"), TEAM);
  assert.equal(teamOrigin("https://evil.example.com"), null);
  assert.equal(teamOrigin(""), null);
});

test("a valid Access token for this application lets the person in", async () => {
  forgetKeys();
  assert.equal(
    await signedIn(request("/", await token(good())), ENV, certs),
    "owner@example.com",
  );
});

test("anything else stays out: no setup, no token, wrong key, audience, issuer or time", async () => {
  forgetKeys();
  const other = await crypto.subtle.generateKey(
    {
      name: "RSASSA-PKCS1-v1_5",
      modulusLength: 2048,
      publicExponent: new Uint8Array([1, 0, 1]),
      hash: "SHA-256",
    },
    true,
    ["sign", "verify"],
  );
  const cases = [
    [request("/", await token(good())), {}],
    [
      request("/", await token(good())),
      { ACCESS_TEAM_DOMAIN: TEAM, ACCESS_AUD: "" },
    ],
    [request("/"), ENV],
    [request("/", "not.a.token"), ENV],
    [request("/", await token(good(), undefined, other.privateKey)), ENV],
    [request("/", await token({ ...good(), aud: ["b".repeat(64)] })), ENV],
    [
      request(
        "/",
        await token({ ...good(), iss: "https://other.cloudflareaccess.com" }),
      ),
      ENV,
    ],
    [
      request(
        "/",
        await token({ ...good(), exp: Math.floor(Date.now() / 1000) - 1 }),
      ),
      ENV,
    ],
    [request("/", await token(good(), { alg: "none", kid: "k1" })), ENV],
    [request("/", await token(good(), { alg: "RS256", kid: "k2" })), ENV],
  ];
  for (const [req, env] of cases) {
    assert.equal(await signedIn(req, env, certs), null);
  }
});

test("without sign-in every path is refused; signed in, the page, script and numbers load", async () => {
  forgetKeys();
  const db = {
    prepare(sql) {
      assert.match(sql, /^SELECT day, name, n FROM counts WHERE day >= \?1/);
      return {
        bind: (from) => ({
          all: async () => ({ results: [{ day: from, name: "check", n: 3 }] }),
        }),
      };
    },
  };
  const env = { ...ENV, STATS: db };
  for (const path of ["/", "/app.js", "/api/counts?days=30", "/nope"]) {
    assert.equal((await handle(request(path), env, certs)).status, 403);
  }
  const jwt = await token(good());
  const page = await handle(request("/", jwt), env, certs);
  assert.equal(page.status, 200);
  assert.match(
    page.headers.get("content-security-policy"),
    /script-src 'self'/,
  );
  assert.match(await page.text(), /<script src="\/app.js">/);
  assert.equal((await handle(request("/app.js", jwt), env, certs)).status, 200);
  const api = await handle(request("/api/counts?days=30", jwt), env, certs);
  const body = await api.json();
  assert.equal(body.days, 30);
  assert.deepEqual(body.rows, [[since(30), "check", 3]]);
  assert.equal(
    (await handle(request("/api/counts?days=12", jwt), env, certs)).status,
    400,
  );
  const post = await handle(
    new Request("https://stats.aulo.studio/", { method: "POST" }),
    env,
    certs,
  );
  assert.equal(post.status, 405);
});

test("a period of N days ends today", async () => {
  const now = Date.parse("2027-01-31T10:00:00Z");
  assert.equal(since(1, now), "2027-01-31");
  assert.equal(since(30, now), "2027-01-02");
  const db = {
    prepare: () => ({ bind: () => ({ all: async () => ({ results: [] }) }) }),
  };
  const out = await counts(db, 7, now);
  assert.deepEqual(out, {
    days: 7,
    from: "2027-01-25",
    today: "2027-01-31",
    rows: [],
  });
});

test("the page script parses on its own", () => {
  assert.doesNotThrow(() => new Function(APP));
});

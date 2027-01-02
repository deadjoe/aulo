import assert from "node:assert/strict";
import { test } from "node:test";
import { compareVersions, handle } from "../src/index.js";

/** Workers KV with these entries (values as JSON). */
const kv = (entries) => ({
  async get(key) {
    return key in entries ? JSON.stringify(entries[key]) : null;
  },
});

const release = (version, extra = {}) => ({
  [`release/${version}`]: {
    version,
    pubDate: "2027-01-10T08:00:00Z",
    notes: "",
    ...extra,
  },
  [`release/${version}/darwin-aarch64`]: {
    url: `https://download.aulo.studio/releases/${version}/Aulo_${version}_aarch64.app.tar.gz`,
    signature: "mac-signature",
  },
  [`release/${version}/windows-x86_64`]: {
    url: `https://download.aulo.studio/releases/${version}/Aulo_${version}_x64-update.exe`,
    signature: "windows-signature",
    engine: { schemaVersion: 1, version: "dda3571-g3", files: [] },
  },
});

async function ask(entries, path, query = "channel=stable&bucket=10") {
  const response = await handle(
    new Request(`https://updates.aulo.studio${path}?${query}`),
    { RELEASES: kv(entries) },
  );
  return {
    status: response.status,
    body: response.status === 200 ? await response.json() : null,
  };
}

test("versions compare by number, not by text", () => {
  assert.ok(compareVersions("0.9.10", "0.9.9") > 0);
  assert.ok(compareVersions("1.0.0", "0.99.99") > 0);
  assert.equal(compareVersions("0.9.8", "0.9.8"), 0);
});

test("a newer version on the channel is offered with its platform's package", async () => {
  const entries = {
    "channel/stable": { version: "0.9.9", rollout: 100 },
    ...release("0.9.9"),
  };
  const mac = await ask(entries, "/v1/check/darwin/aarch64/0.9.8");
  assert.equal(mac.status, 200);
  assert.deepEqual(mac.body, {
    version: "0.9.9",
    notes: "",
    pub_date: "2027-01-10T08:00:00Z",
    url: "https://download.aulo.studio/releases/0.9.9/Aulo_0.9.9_aarch64.app.tar.gz",
    signature: "mac-signature",
  });
  const windows = await ask(entries, "/v1/check/windows/x86_64/0.9.8");
  assert.equal(windows.body.signature, "windows-signature");
  assert.equal(windows.body.engine.version, "dda3571-g3");
});

test("the same or a newer app, or an unknown platform, hears nothing new", async () => {
  const entries = {
    "channel/stable": { version: "0.9.9", rollout: 100 },
    ...release("0.9.9"),
  };
  for (const path of [
    "/v1/check/darwin/aarch64/0.9.9",
    "/v1/check/darwin/aarch64/0.9.10",
    "/v1/check/linux/x86_64/0.9.8",
    "/v1/check/darwin/aarch64/not-a-version",
  ]) {
    assert.equal((await ask(entries, path)).status, 204, path);
  }
  // Nothing published yet, or a platform's package missing.
  assert.equal((await ask({}, "/v1/check/darwin/aarch64/0.9.8")).status, 204);
  const half = { ...entries };
  delete half["release/0.9.9/windows-x86_64"];
  assert.equal((await ask(half, "/v1/check/windows/x86_64/0.9.8")).status, 204);
});

test("a staged release reaches only the computers below its rollout, and 0 pulls it", async () => {
  const entries = (rollout) => ({
    "channel/stable": { version: "0.9.9", rollout },
    ...release("0.9.9"),
  });
  const path = "/v1/check/darwin/aarch64/0.9.8";
  assert.equal((await ask(entries(20), path, "bucket=19")).status, 200);
  assert.equal((await ask(entries(20), path, "bucket=20")).status, 204);
  assert.equal((await ask(entries(0), path, "bucket=0")).status, 204);
  // A computer that doesn't say its number waits for everyone.
  assert.equal((await ask(entries(99), path, "")).status, 204);
  assert.equal((await ask(entries(100), path, "bucket=abc")).status, 200);
});

test("beta gets beta or stable, whichever is newer; stable never sees beta", async () => {
  const entries = {
    "channel/stable": { version: "0.9.9", rollout: 100 },
    "channel/beta": { version: "0.9.10", rollout: 100 },
    ...release("0.9.9"),
    ...release("0.9.10"),
  };
  const path = "/v1/check/darwin/aarch64/0.9.8";
  assert.equal(
    (await ask(entries, path, "channel=beta&bucket=5")).body.version,
    "0.9.10",
  );
  assert.equal(
    (await ask(entries, path, "channel=stable&bucket=5")).body.version,
    "0.9.9",
  );
  // After stable passes beta, beta follows stable.
  entries["channel/stable"] = { version: "0.9.11", rollout: 100 };
  Object.assign(entries, release("0.9.11"));
  assert.equal(
    (await ask(entries, path, "channel=beta&bucket=5")).body.version,
    "0.9.11",
  );
});

test("a release that needs new models says so", async () => {
  const entries = {
    "channel/stable": { version: "1.0.0", rollout: 100 },
    ...release("1.0.0", { modelsChange: true }),
  };
  const { body } = await ask(entries, "/v1/check/darwin/aarch64/0.9.9");
  assert.equal(body.modelsChange, true);
});

test("anything else is not found, and only reads are allowed", async () => {
  assert.equal((await ask({}, "/")).status, 404);
  assert.equal((await ask({}, "/v1/check/darwin/aarch64")).status, 404);
  const post = await handle(
    new Request("https://updates.aulo.studio/v1/check/darwin/aarch64/0.9.8", {
      method: "POST",
    }),
    { RELEASES: kv({}) },
  );
  assert.equal(post.status, 405);
  const health = await handle(
    new Request("https://updates.aulo.studio/health"),
    { RELEASES: kv({}) },
  );
  assert.equal(health.status, 200);
});

test("odd or escaped paths are not found, without an error", async () => {
  for (const path of [
    "/v1/check/darwin/aarch64/%E0%A4%A",
    "/v1/check/darwin/aarch64/0.9.8%00",
    `/v1/check/darwin/aarch64/${"9".repeat(100)}`,
    "/v1/check/../../etc/passwd",
  ]) {
    assert.equal((await ask({}, path)).status, 404, path);
  }
});

test("a flood of checks reads each key from KV about once a minute", async () => {
  const entries = {
    "channel/stable": { version: "0.9.9", rollout: 100 },
    "channel/beta": { version: "0.9.10", rollout: 0 },
    ...release("0.9.9"),
  };
  let reads = 0;
  const counted = {
    async get(key) {
      reads++;
      return key in entries ? JSON.stringify(entries[key]) : null;
    },
  };
  for (let i = 0; i < 1000; i++) {
    const response = await handle(
      new Request(
        `https://updates.aulo.studio/v1/check/darwin/aarch64/0.9.8?channel=beta&bucket=${i % 100}`,
      ),
      { RELEASES: counted },
    );
    assert.equal(response.status, 200);
  }
  // channel/stable, channel/beta, release/0.9.9 and its macOS package.
  assert.equal(reads, 4);
});

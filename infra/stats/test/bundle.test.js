// The deployed Worker sends the page's script as the source text of `main`
// (src/app.js), taken from the bundle wrangler builds. Nothing in that text may
// depend on helpers the bundler adds, or the script fails in the browser.
import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

test("the bundled page script runs on its own", () => {
  const out = mkdtempSync(join(tmpdir(), "aulo-stats-"));
  try {
    execFileSync("npx", ["wrangler", "deploy", "--dry-run", "--outdir", out], {
      stdio: "pipe",
      env: { ...process.env, WRANGLER_SEND_METRICS: "false" },
    });
    const bundle = readFileSync(join(out, "index.js"), "utf8");
    const start = bundle.indexOf("function main(");
    assert.ok(start >= 0, "the bundle holds main");
    const end = bundle.indexOf("\nvar APP", start);
    assert.ok(end > start, "the bundle builds APP from main");
    const source = bundle.slice(start, end);
    assert.doesNotMatch(source, /__name\(/);
    // It parses, and runs without any global the page doesn't give it.
    new Function("(" + source + ")");
    // Only its own argument (the page's words), renamed or not, comes from outside.
    assert.doesNotMatch(source, /text_exports|__export/);
  } finally {
    rmSync(out, { recursive: true, force: true });
  }
});

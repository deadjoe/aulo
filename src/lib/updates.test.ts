import { describe, expect, it } from "vitest";
import {
  NO_UPDATES,
  updateLine,
  updateWaiting,
  type UpdateStatus,
} from "./updates";

const status = (change: Partial<UpdateStatus>): UpdateStatus => ({
  ...NO_UPDATES,
  ...change,
});

describe("update status in words", () => {
  it("says what Aulo is doing with a new version", () => {
    expect(updateLine(status({ state: "off" }))).toBeNull();
    expect(updateLine(status({ state: "idle" }))).toBeNull();
    expect(updateLine(status({ state: "checking" }))).toBe(
      "Checking for updates…",
    );
    expect(updateLine(status({ state: "upToDate" }))).toBe(
      "Aulo is up to date.",
    );
    expect(
      updateLine(
        status({
          state: "downloading",
          version: "0.9.9",
          downloaded: 50,
          total: 200,
        }),
      ),
    ).toBe("Downloading Aulo 0.9.9… 25%");
    // A size that isn't known yet shows no number, and never 100% before it's done.
    expect(updateLine(status({ state: "downloading", version: "0.9.9" }))).toBe(
      "Downloading Aulo 0.9.9…",
    );
    expect(
      updateLine(
        status({
          state: "downloading",
          version: "0.9.9",
          downloaded: 200,
          total: 200,
        }),
      ),
    ).toBe("Downloading Aulo 0.9.9… 99%");
    expect(
      updateLine(
        status({
          state: "available",
          version: "1.0.0",
          message: "This update comes with new music models, a large download.",
        }),
      ),
    ).toBe(
      "Aulo 1.0.0 is available. This update comes with new music models, a large download.",
    );
    expect(updateLine(status({ state: "failed", message: "Try later." }))).toBe(
      "Try later.",
    );
  });

  it("marks Settings only while a version waits for the person", () => {
    expect(updateWaiting(status({ state: "available" }))).toBe(true);
    expect(updateWaiting(status({ state: "ready" }))).toBe(true);
    for (const state of [
      "off",
      "idle",
      "checking",
      "upToDate",
      "downloading",
      "failed",
    ] as const) {
      expect(updateWaiting(status({ state }))).toBe(false);
    }
  });
});

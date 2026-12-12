import { afterEach, describe, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({
  waiting: [] as string[],
  listener: null as (() => void) | null,
  order: [] as string[],
}));

vi.mock("@tauri-apps/api/core", () => ({
  isTauri: () => true,
  invoke: vi.fn(async (command: string) => {
    native.order.push(command);
    if (command !== "take_data_notices") throw new Error(command);
    const texts = native.waiting;
    native.waiting = [];
    return texts;
  }),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (_event: string, handler: () => void) => {
    native.order.push("listen");
    native.listener = handler;
    return () => {
      native.listener = null;
    };
  }),
}));

import { onDataNotices } from "./settings";

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

afterEach(() => {
  native.waiting = [];
  native.listener = null;
  native.order = [];
});

describe("notices about data Aulo set aside", () => {
  it("listens before taking what is waiting, and shows each notice once", async () => {
    native.waiting = [
      "Aulo couldn’t read your settings, so it started them fresh.",
    ];
    const shown = vi.fn();
    const stop = onDataNotices(shown);
    await settle();
    expect(native.order).toEqual(["listen", "take_data_notices"]);
    expect(shown).toHaveBeenCalledExactlyOnceWith(
      "Aulo couldn’t read your settings, so it started them fresh.",
    );

    // A file set aside later (saved lyrics are read on first use) is told too.
    native.waiting = ["Aulo couldn’t read your saved lyrics and styles."];
    native.listener?.();
    await settle();
    expect(shown).toHaveBeenLastCalledWith(
      "Aulo couldn’t read your saved lyrics and styles.",
    );
    // Nothing waiting: nothing shown.
    native.listener?.();
    await settle();
    expect(shown).toHaveBeenCalledTimes(2);
    stop();
    await settle();
    expect(native.listener).toBeNull();
  });

  it("shows a notice once when the window remounts while it is being taken", async () => {
    native.waiting = ["Aulo couldn’t read your settings."];
    const first = vi.fn();
    const second = vi.fn();
    // React StrictMode: mount, unmount and mount again before anything resolves.
    onDataNotices(first)();
    const stop = onDataNotices(second);
    await settle();
    expect(first).not.toHaveBeenCalled();
    expect(second).toHaveBeenCalledExactlyOnceWith(
      "Aulo couldn’t read your settings.",
    );
    stop();
  });

  it("keeps a notice taken after every listener stopped for the next one", async () => {
    native.waiting = ["Aulo couldn’t read your saved lyrics and styles."];
    const gone = vi.fn();
    onDataNotices(gone)();
    await settle();
    expect(gone).not.toHaveBeenCalled();
    const next = vi.fn();
    const stop = onDataNotices(next);
    await settle();
    expect(next).toHaveBeenCalledExactlyOnceWith(
      "Aulo couldn’t read your saved lyrics and styles.",
    );
    stop();
  });
});

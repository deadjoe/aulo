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
});

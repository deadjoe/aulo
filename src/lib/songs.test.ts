import { describe, expect, it, vi } from "vitest";
import { creatingText, listSongs, type Song } from "./songs";

const song = (fields: Partial<Song>): Song => ({
  id: "a",
  createdMs: 0,
  request: {
    title: "",
    style: "folk",
    lyrics: "a line",
    instrumental: false,
    vocal: "auto",
    weirdness: 50,
    styleInfluence: 50,
  },
  favorite: false,
  state: "running",
  stage: "performing",
  progress: null,
  startedMs: 1_000_000,
  duration: null,
  audioPath: null,
  message: null,
  workspace: "default",
  trashedMs: null,
  ...fields,
});

describe("the words under a song being made", () => {
  it("shows a moving clock and how long is usually left", () => {
    const making = song({ expectedMs: 240_000 });
    expect(creatingText(making, 1_000_000 + 65_000)).toBe(
      "Creating… 1:05 · About 3 min left",
    );
    expect(creatingText(making, 1_000_000 + 200_000)).toBe(
      "Creating… 3:20 · Almost done",
    );
    expect(creatingText(making, 1_000_000 + 300_000)).toBe(
      "Creating… 5:00 · Taking a little longer than usual",
    );
  });
  it("says the first song takes longer when this computer has made none", () => {
    expect(creatingText(song({}), 1_000_000 + 5_000)).toBe(
      "Creating… 0:05 · The first song takes longer while Aulo gets ready",
    );
  });
  it("keeps the plain words for songs not being made", () => {
    expect(creatingText(song({ state: "queued", startedMs: null }), 0)).toBe(
      "Waiting to start…",
    );
    expect(
      creatingText(song({ state: "failed", message: "Shorten them." }), 0),
    ).toBe("Shorten them.");
  });
});

it("delivers readable songs and the native library warning together", async () => {
  const warning =
    "Some songs couldn’t be read. Check folder access or restore a backup.";
  const songs = [song({ state: "completed" })];
  const invoke = vi.fn(async (_command: string) => ({ songs, warning }));
  vi.stubGlobal("window", { __TAURI_INTERNALS__: { invoke } });
  vi.stubGlobal("isTauri", true);
  try {
    const warn = vi.fn();
    expect(await listSongs(warn)).toEqual(songs);
    expect(invoke.mock.calls[0]?.[0]).toBe("list_songs");
    expect(warn).toHaveBeenCalledExactlyOnceWith(warning);
  } finally {
    vi.unstubAllGlobals();
  }
});

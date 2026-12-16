import { afterEach, describe, expect, it, vi } from "vitest";
import { audioUrl, creatingText, listSongs, type Song } from "./songs";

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
  it("gives no time left before this computer has made a song to go by", () => {
    expect(creatingText(song({}), 1_000_000 + 5_000)).toBe(
      "Creating… 0:05 · This can take several minutes",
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

describe("where the player gets a song", () => {
  afterEach(() => vi.unstubAllGlobals());
  const on = (userAgent: string) => {
    vi.stubGlobal("navigator", { userAgent });
    vi.stubGlobal("window", {
      __TAURI_INTERNALS__: {
        convertFileSrc: (path: string, protocol = "asset") =>
          `${protocol}://localhost/${path}`,
      },
    });
  };

  it("asks for an indexed song on a Mac, where FLAC files can't be searched", () => {
    on("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)");
    expect(audioUrl(song({ audioPath: "/library/a/audio.flac" }))).toBe(
      "song://localhost/a",
    );
    expect(audioUrl(song({}))).toBeNull();
  });

  it("plays the file itself elsewhere", () => {
    on("Mozilla/5.0 (Windows NT 10.0; Win64; x64)");
    expect(audioUrl(song({ audioPath: "audio.flac" }))).toBe(
      "asset://localhost/audio.flac",
    );
  });
});

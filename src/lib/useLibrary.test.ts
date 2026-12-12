// @vitest-environment jsdom
import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import * as songs from "./songs";
import { useLibrary } from "./useLibrary";

const updates: ((song: songs.Song) => void)[] = [];
vi.mock("./songs", async (importOriginal) => {
  const actual = await importOriginal<typeof songs>();
  return {
    ...actual,
    createSong: vi.fn(),
    listSongs: vi.fn(),
    listCollections: vi.fn().mockResolvedValue(actual.EMPTY_COLLECTIONS),
    onSongUpdated: vi.fn((handler: (song: songs.Song) => void) => {
      updates.push(handler);
      return () => undefined;
    }),
    onCollectionsUpdated: vi.fn(() => () => undefined),
  };
});

const song = (state: songs.Song["state"]): songs.Song => ({
  id: "a",
  createdMs: 1,
  request: {
    title: "A",
    style: "folk",
    lyrics: "",
    instrumental: true,
    vocal: "auto",
    weirdness: 50,
    styleInfluence: 50,
  },
  favorite: false,
  state,
  stage: null,
  progress: null,
  startedMs: null,
  duration: null,
  audioPath: null,
  message: null,
  workspace: "default",
  trashedMs: null,
});

describe("useLibrary", () => {
  beforeEach(() => {
    vi.mocked(songs.listSongs).mockReset();
    updates.length = 0;
  });

  it("tells about a finished song once, and never about songs already done", async () => {
    vi.mocked(songs.listSongs).mockResolvedValueOnce([song("running")]);
    const onFinished = vi.fn();
    const { result } = renderHook(() =>
      useLibrary(true, () => undefined, onFinished),
    );
    await waitFor(() => expect(result.current.songs[0]?.state).toBe("running"));
    act(() => updates.at(-1)!(song("completed")));
    act(() => updates.at(-1)!(song("completed")));
    expect(onFinished).toHaveBeenCalledOnce();
    expect(onFinished.mock.calls[0][0].title).toBe("Your song is ready");
  });

  it("shows what the disk says after coming back from setup", async () => {
    vi.mocked(songs.listSongs).mockResolvedValueOnce([song("running")]);
    const { result, rerender } = renderHook(
      ({ enabled }) => useLibrary(enabled, () => undefined),
      { initialProps: { enabled: true } },
    );
    await waitFor(() => expect(result.current.songs[0]?.state).toBe("running"));
    // The song finishes while setup is open, so no update reaches the library.
    rerender({ enabled: false });
    vi.mocked(songs.listSongs).mockResolvedValueOnce([song("completed")]);
    await act(async () => rerender({ enabled: true }));
    await waitFor(() =>
      expect(result.current.songs[0]?.state).toBe("completed"),
    );
  });
});

describe("ordering", () => {
  it("late command response must not undo failure", async () => {
    vi.mocked(songs.listSongs).mockResolvedValue([]);
    let resolve!: (s: songs.Song) => void;
    vi.mocked(songs.createSong).mockReturnValueOnce(
      new Promise((r) => (resolve = r)),
    );
    const { result } = renderHook(() => useLibrary(true, () => {}));
    await act(async () => {});
    const pending = result.current.start(song("queued").request, "default");
    act(() => updates.at(-1)!(song("failed")));
    await act(async () => {
      resolve(song("queued"));
      await pending;
    });
    expect(result.current.songs[0].state).toBe("failed");
  });

  it("rejects older events and a snapshot preceding permanent deletion", async () => {
    let resolve!: (s: songs.Song[]) => void;
    vi.mocked(songs.listSongs).mockReturnValueOnce(
      new Promise((r) => (resolve = r)),
    );
    const { result } = renderHook(() => useLibrary(true, () => {}));
    act(() => updates.at(-1)!({ ...song("completed"), revision: 4 }));
    act(() => updates.at(-1)!({ ...song("running"), revision: 3 }));
    expect(result.current.songs[0].state).toBe("completed");
    act(() => result.current.remove(["a"]));
    await act(async () => resolve([song("running")]));
    expect(result.current.songs).toEqual([]);
  });
});

it("keeps the latest playlist when a pre-deletion snapshot arrives late", async () => {
  let resolve!: (c: songs.Collections) => void;
  vi.mocked(songs.listCollections).mockReturnValueOnce(
    new Promise((r) => (resolve = r)),
  );
  vi.mocked(songs.listSongs).mockResolvedValue([]);
  const { result } = renderHook(() => useLibrary(true, () => {}));
  const update = vi.mocked(songs.onCollectionsUpdated).mock.calls.at(-1)![0];
  const snapshot = (songIds: string[]) => ({
    ...songs.EMPTY_COLLECTIONS,
    playlists: [{ id: "p", name: "list", createdMs: 0, songIds }],
  });
  act(() => {
    result.current.remove(["a"]);
    update(snapshot(["b"]));
  });
  await act(async () => resolve(snapshot(["a"])));
  expect(result.current.collections.playlists[0].songIds).toEqual(["b"]);
});

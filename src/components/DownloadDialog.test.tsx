// @vitest-environment jsdom
import "@testing-library/jest-dom/vitest";
import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type * as video from "../lib/covers/video";
import { chooseCover } from "../lib/covers/recipe";
import type { Song } from "../lib/songs";

// The Video choice only shows where the computer has a video encoder.
vi.stubGlobal("VideoEncoder", function VideoEncoder() {});

const makeVideo = vi.fn();
const songLyrics = vi.hoisted(() => vi.fn());
vi.mock("../lib/covers/lyrics", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/covers/lyrics")>()),
  songLyrics,
}));
vi.mock("../lib/covers/video", async (importOriginal) => ({
  ...(await importOriginal<typeof video>()),
  makeVideo: (...args: unknown[]) => makeVideo(...args),
}));

// The real class, so the dialog recognises a cancelled video.
const { VideoCancelled } = await vi.importActual<typeof video>(
  "../lib/covers/video",
);

let DownloadDialog: typeof import("./DownloadDialog").default;
let CoverContext: typeof import("../lib/covers/useCovers").CoverContext;
beforeAll(async () => {
  DownloadDialog = (await import("./DownloadDialog")).default;
  CoverContext = (await import("../lib/covers/useCovers")).CoverContext;
});
afterEach(() => {
  cleanup();
  songLyrics.mockReset();
  makeVideo.mockReset();
  localStorage.clear();
});

const song = {
  id: "s1",
  request: { title: "Night Drive", style: "synthwave" },
} as unknown as Song;
const recipe = chooseCover("s1", "synthwave", []);

function open(titles = false, lyrics: "focus" | "sweep" | null = null) {
  const props = { onClose: vi.fn(), onDone: vi.fn() };
  render(
    <CoverContext.Provider
      value={{ recipes: new Map([["s1", recipe]]), titles, lyrics }}
    >
      <DownloadDialog song={song} {...props} />
    </CoverContext.Provider>,
  );
  return props;
}

describe("Download › Video", () => {
  it("makes a video in the chosen shape, showing progress", async () => {
    const user = userEvent.setup();
    let progress: (share: number) => void = () => {};
    let finish: (folder: string) => void = () => {};
    makeVideo.mockImplementation(
      (options: { onProgress: (share: number) => void }) => {
        progress = options.onProgress;
        return new Promise((resolve) => (finish = resolve));
      },
    );
    const props = open(true);
    await user.click(screen.getByRole("radio", { name: /Video/ }));
    const shapes = screen.getByRole("radiogroup", { name: "Video shape" });
    expect(
      within(shapes).getByRole("radio", { name: "Vertical" }),
    ).toHaveAttribute("aria-checked", "true");
    await user.click(within(shapes).getByRole("radio", { name: "Square" }));
    expect(screen.getByText("1:1 for feeds")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Download" }));
    expect(makeVideo).toHaveBeenCalledWith(
      expect.objectContaining({
        recipe,
        shape: "square",
        title: "Night Drive",
      }),
    );
    progress(0.42);
    expect(
      await screen.findByRole("progressbar", { name: "Making the video" }),
    ).toHaveAttribute("aria-valuenow", "42");
    expect(screen.getByText(/Making your video… 42%/)).toBeVisible();
    finish("Downloads");
    await vi.waitFor(() =>
      expect(props.onDone).toHaveBeenCalledWith("Downloads"),
    );
  });

  it("leaves the title off unless titles are on, and can be cancelled", async () => {
    const user = userEvent.setup();
    makeVideo.mockImplementation(
      (options: { onProgress: (s: number) => void; signal: AbortSignal }) =>
        new Promise((_, reject) => {
          options.onProgress(0.1);
          options.signal.addEventListener("abort", () =>
            reject(new VideoCancelled()),
          );
        }),
    );
    const props = open(false);
    await user.click(screen.getByRole("radio", { name: /Video/ }));
    await user.click(screen.getByRole("button", { name: "Download" }));
    expect(makeVideo).toHaveBeenCalledWith(
      expect.objectContaining({ title: null }),
    );
    await user.click(await screen.findByRole("button", { name: "Cancel" }));
    expect(
      await screen.findByRole("button", { name: "Download" }),
    ).toBeEnabled();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(props.onDone).not.toHaveBeenCalled();
  });

  it("asks for lyrics in the chosen look only when they are on", async () => {
    const user = userEvent.setup();
    let stage: (s: "lyrics" | "video" | "saving") => void = () => {};
    makeVideo.mockImplementation(
      (options: { onStage: (s: "lyrics" | "video" | "saving") => void }) => {
        stage = options.onStage;
        return new Promise(() => {});
      },
    );
    open(false, "sweep");
    await user.click(screen.getByRole("radio", { name: /Video/ }));
    await user.click(screen.getByRole("button", { name: "Download" }));
    expect(makeVideo).toHaveBeenCalledWith(
      expect.objectContaining({
        lyrics: { load: expect.any(Function), style: "sweep" },
      }),
    );
    stage("lyrics");
    expect(
      await screen.findByText("Checking for synced lyrics…"),
    ).toBeVisible();
    stage("video");
    expect(await screen.findByText(/Making your video… 0%/)).toBeVisible();
    stage("saving");
    expect(await screen.findByText("Saving…")).toBeDisabled();
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Close" })).toBeDisabled();
    expect(screen.queryByText("Cancel")).not.toBeInTheDocument();
    cleanup();
    makeVideo.mockReset();
    makeVideo.mockImplementation(() => new Promise(() => {}));
    open(false, null);
    await user.click(screen.getByRole("radio", { name: /Video/ }));
    await user.click(screen.getByRole("button", { name: "Download" }));
    expect(makeVideo).toHaveBeenCalledWith(
      expect.objectContaining({ lyrics: null }),
    );
  });
});

describe("a video while another song is being made", () => {
  async function busy() {
    const user = userEvent.setup();
    const props = open(false, "focus");
    songLyrics.mockResolvedValueOnce(null);
    const draw = vi.fn();
    makeVideo.mockImplementation(async ({ lyrics, onStage }) => {
      onStage("lyrics");
      const lines = await lyrics.load("export-id");
      draw(lines);
      return "Downloads";
    });
    await user.click(screen.getByRole("radio", { name: /Video/ }));
    await user.click(screen.getByRole("button", { name: "Download" }));
    await screen.findByText("Wait for lyrics");
    return { user, draw, ...props };
  }
  it("exports immediately without queuing lyrics or changing preferences", async () => {
    const { user, draw, onDone } = await busy();
    await user.click(screen.getByText("Download without lyrics"));
    expect(songLyrics).toHaveBeenCalledOnce();
    expect(songLyrics).toHaveBeenCalledWith(
      "s1",
      "export-id",
      false,
      expect.any(Function),
    );
    expect(draw).toHaveBeenCalledWith([]);
    expect(onDone).toHaveBeenCalledWith("Downloads");
  });
  it("waits only by choice and distinguishes queueing from alignment", async () => {
    const { user, draw } = await busy();
    let start!: () => void;
    let done!: (lines: unknown[]) => void;
    songLyrics.mockImplementationOnce((_id, _job, wait, onStart) => {
      expect(wait).toBe(true);
      start = onStart;
      return new Promise((resolve) => {
        done = resolve;
      });
    });
    await user.click(screen.getByText("Wait for lyrics"));
    expect(await screen.findByText(/Waiting for the other song/)).toBeVisible();
    start();
    expect(await screen.findByText(/Lining up the lyrics/)).toBeVisible();
    const lines = [{ text: "Moon", start: 1, end: 2 }];
    done(lines);
    await vi.waitFor(() => expect(draw).toHaveBeenCalledWith(lines));
  });
  it("can dismiss the choice without sending a second request", async () => {
    const { user, draw } = await busy();
    await user.click(screen.getByText("Cancel"));
    expect(
      await screen.findByRole("button", { name: "Download" }),
    ).toBeEnabled();
    expect(songLyrics).toHaveBeenCalledOnce();
    expect(draw).not.toHaveBeenCalled();
  });
});

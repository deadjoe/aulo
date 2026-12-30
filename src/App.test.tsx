// @vitest-environment jsdom
import "@testing-library/jest-dom/vitest";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  cleanup,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import App from "./App";
import SetupWizard from "./components/SetupWizard";
import * as songs from "./lib/songs";
import type { Song } from "./lib/songs";

vi.mock("./lib/hardware", async (importOriginal) => ({
  ...(await importOriginal<typeof import("./lib/hardware")>()),
  detectHardware: vi.fn().mockResolvedValue(null),
  chooseModelFolder: vi.fn().mockResolvedValue("/existing/models"),
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({
  save: vi.fn().mockResolvedValue("/Users/me/Music/Sunday.wav"),
  open: vi.fn(),
}));
vi.mock("./lib/songs", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./lib/songs")>();
  return {
    ...actual,
    creationStatus: vi.fn(actual.creationStatus),
    listSongs: vi.fn(actual.listSongs),
    createSong: vi.fn(),
    cancelSong: vi.fn().mockResolvedValue(undefined),
    updateSong: vi.fn().mockResolvedValue(undefined),
    trashSongs: vi.fn((ids: string[]) => Promise.resolve(ids)),
    deleteSongs: vi.fn((ids: string[]) => Promise.resolve(ids)),
    deleteWorkspace: vi.fn().mockResolvedValue(undefined),
    listCollections: vi.fn(actual.listCollections),
    moveSongs: vi.fn().mockResolvedValue(undefined),
    addToPlaylist: vi.fn().mockResolvedValue(1),
    createWorkspace: vi.fn(),
    createPlaylist: vi.fn(),
    exportSong: vi.fn().mockResolvedValue("Music"),
    revealExport: vi.fn().mockResolvedValue(undefined),
    revealSong: vi.fn().mockResolvedValue(undefined),
    shareSong: vi.fn().mockResolvedValue(undefined),
    audioUrl: vi.fn(() => "blob:audio"),
  };
});

const song = (overrides: Partial<Song> = {}): Song => ({
  id: "0123456789abcdef0123456789abcdef",
  createdMs: Date.now(),
  request: {
    title: "",
    style: "dreamy indie pop",
    lyrics: "[Verse]\nMorning light on the window",
    instrumental: false,
    vocal: "auto",
    weirdness: 50,
    styleInfluence: 50,
  },
  favorite: false,
  state: "completed",
  stage: null,
  progress: null,
  startedMs: null,
  duration: 154,
  audioPath: "/library/x/audio.flac",
  message: null,
  workspace: "default",
  trashedMs: null,
  ...overrides,
});

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem("aulo.explored.v1", "true");
});
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("first-run setup", () => {
  it("keeps browser hardware unknown and does not offer native model actions", async () => {
    localStorage.clear();
    const user = userEvent.setup();
    const explore = vi.fn();
    render(<SetupWizard onExplore={explore} />);
    await user.click(screen.getByRole("button", { name: /Get started/ }));
    expect(
      await screen.findByRole("heading", {
        name: "Aulo checks this in the app",
      }),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: /Continue/ }));
    expect(screen.getByText("Not downloaded")).toBeVisible();
    expect(
      screen.queryByRole("button", { name: /Download music models/ }),
    ).not.toBeInTheDocument();
    expect(screen.queryByText(/YUE2|GROOVE|engine/)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Look around first" }));
    expect(explore).toHaveBeenCalledOnce();
  });
});

describe("create panel", () => {
  it("never offers creation outside the desktop app", async () => {
    render(<App />);
    expect(
      await screen.findByText("Open the Aulo desktop app to create songs."),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "Create song" })).toBeDisabled();
    expect(screen.getByText("Your songs will live here")).toBeVisible();
    // Nothing to search yet, so the empty workspace shows its welcome alone.
    expect(
      screen.queryByRole("searchbox", { name: "Search your songs" }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("textbox", { name: "Search your songs" }),
    ).not.toBeInTheDocument();
  });

  it("shows one create panel with every choice and remembers unsent text", async () => {
    const user = userEvent.setup();
    const view = render(<App />);
    expect(
      screen.queryByRole("tab", { name: "Simple" }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("tab", { name: "Advanced" }),
    ).not.toBeInTheDocument();
    await user.type(screen.getByLabelText("Styles"), "warm piano");
    expect(screen.getByLabelText("Lyrics")).toBeEnabled();
    expect(screen.getByRole("radio", { name: "Female" })).toBeVisible();
    expect(screen.getByLabelText("Song title")).toBeVisible();
    await user.click(screen.getByRole("switch", { name: "Instrumental" }));
    expect(screen.getByLabelText("Lyrics")).toBeDisabled();
    expect(
      screen.getByText(/One can still slip in now and then/),
    ).toBeVisible();
    expect(screen.queryByText(/ABC|seed|CFG/i)).not.toBeInTheDocument();
    view.unmount();
    render(<App />);
    expect(screen.getByLabelText("Styles")).toHaveValue("warm piano");
  });

  it("offers a ready example for a first song, only over an empty form", async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("radio", { name: "Male" }));
    await user.click(screen.getByRole("button", { name: "Try an example" }));
    // The example's style names its own voice, so the voice goes back to Auto.
    expect(screen.getByRole("radio", { name: "Auto" })).toHaveAttribute(
      "aria-checked",
      "true",
    );
    const style = screen.getByLabelText("Styles");
    const lyrics = screen.getByLabelText("Lyrics");
    const first = (style as HTMLTextAreaElement).value;
    expect(first).not.toBe("");
    expect((lyrics as HTMLTextAreaElement).value).toMatch(/\[Chorus\]/);
    await user.click(screen.getByRole("button", { name: "Another example" }));
    expect(style).not.toHaveValue(first);
    await user.type(style, ", extra");
    expect(
      screen.queryByRole("button", { name: "Another example" }),
    ).not.toBeInTheDocument();
  });

  it("keeps styles free of suggestion chips and offers sections and creative controls", async () => {
    const user = userEvent.setup();
    render(<App />);
    expect(
      screen.queryByRole("button", { name: /dreamy indie pop/ }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Show other style ideas" }),
    ).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "+ Chorus" }));
    expect(screen.getByLabelText("Lyrics")).toHaveValue("[Chorus]\n");
    expect(screen.getByRole("radio", { name: "Female" })).toBeVisible();
    expect(screen.getByLabelText("Weirdness")).toHaveValue("50");
    expect(screen.getByLabelText("Style influence")).toHaveValue("50");
  });

  it("gives a fresh Lyrics field after Instrumental, with the words kept", async () => {
    const user = userEvent.setup();
    render(<App />);
    const before = screen.getByLabelText("Lyrics");
    await user.type(before, "City lights");
    const instrumental = screen.getByRole("switch", { name: "Instrumental" });
    await user.click(instrumental);
    expect(screen.getByLabelText("Lyrics")).toBeDisabled();
    await user.click(instrumental);
    // macOS can hide the text cursor in a field that was clicked while off.
    expect(screen.getByLabelText("Lyrics")).not.toBe(before);
    expect(screen.getByLabelText("Lyrics")).toHaveValue("City lights");
    await user.click(screen.getByRole("button", { name: "Undo" }));
    expect(screen.getByLabelText("Lyrics")).toHaveValue("");
  });

  it("undoes, saves, clears and brings back styles", async () => {
    const user = userEvent.setup();
    render(<App />);
    const styles = screen.getByLabelText("Styles");
    await user.type(styles, "warm folk");
    await user.click(screen.getByRole("button", { name: "Save styles" }));
    expect(await screen.findByText("Saved to your styles.")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Clear styles" }));
    expect(styles).toHaveValue("");
    await user.click(screen.getByRole("button", { name: "Undo changes" }));
    expect(styles).toHaveValue("warm folk");
    await user.click(screen.getByRole("button", { name: "Clear styles" }));
    await user.click(screen.getByRole("button", { name: "Saved styles" }));
    const list = screen.getByRole("dialog", { name: "Saved styles" });
    await user.click(within(list).getByRole("button", { name: /^warm folk/ }));
    expect(styles).toHaveValue("warm folk");
    expect(
      screen.queryByRole("dialog", { name: "Saved styles" }),
    ).not.toBeInTheDocument();
  });

  it("undoes lyrics, starts a new draft and edits in full screen", async () => {
    const user = userEvent.setup();
    render(<App />);
    const lyrics = screen.getByLabelText("Lyrics");
    await user.type(lyrics, "City lights");
    await user.click(screen.getByRole("button", { name: "+ Verse" }));
    expect(lyrics).toHaveValue("City lights\n\n[Verse]\n");
    await user.click(screen.getByRole("button", { name: "Undo" }));
    expect(lyrics).toHaveValue("City lights");
    await user.click(screen.getByRole("button", { name: "Redo" }));
    expect(lyrics).toHaveValue("City lights\n\n[Verse]\n");
    // A new draft keeps the old words in Saved lyrics.
    await user.click(screen.getByRole("button", { name: "New draft" }));
    expect(lyrics).toHaveValue("");
    await user.click(screen.getByRole("button", { name: "Saved lyrics" }));
    const saved = screen.getByRole("dialog", { name: "Saved lyrics" });
    expect(within(saved).getAllByText("City lights")[0]).toBeVisible();
    await user.click(
      within(saved).getByRole("button", { name: "Delete City lights" }),
    );
    expect(within(saved).getByText(/Delete “City lights”/)).toBeVisible();
    await user.click(within(saved).getByRole("button", { name: "Cancel" }));
    await user.click(
      within(saved).getByRole("button", { name: /^City lights/ }),
    );
    expect(lyrics).toHaveValue("City lights\n\n[Verse]");

    await user.click(
      screen.getByRole("button", { name: "Open full screen lyrics editor" }),
    );
    const editor = screen.getByRole("dialog", { name: "Lyrics editor" });
    const big = within(editor).getByLabelText("Lyrics");
    expect(big).toHaveFocus();
    await user.type(big, "\nNeon");
    await user.keyboard("{Escape}");
    expect(
      screen.queryByRole("dialog", { name: "Lyrics editor" }),
    ).not.toBeInTheDocument();
    expect(lyrics).toHaveValue("City lights\n\n[Verse]\nNeon");
  });

  it("shows a failed Saved copy without losing the queued song", async () => {
    vi.mocked(songs.creationStatus).mockResolvedValue({
      ready: true,
      blocker: "ready",
      message: "Ready to create.",
    });
    const warning =
      "Song accepted, but its text couldn’t be added to Saved. Check free space.";
    vi.mocked(songs.createSong).mockResolvedValueOnce({
      ...song({ state: "queued", duration: null, audioPath: null }),
      warning,
    });
    const user = userEvent.setup();
    render(<App />);
    await user.type(screen.getByLabelText("Styles"), "lofi");
    await user.type(screen.getByLabelText("Lyrics"), "Morning light");
    await user.click(screen.getByRole("button", { name: "Create song" }));
    expect(await screen.findByText(warning)).toBeVisible();
    expect(
      screen.getByRole("img", { name: "Waiting to start…" }),
    ).toBeVisible();
  });

  it("starts a song only when Aulo is ready", async () => {
    vi.mocked(songs.creationStatus).mockResolvedValue({
      ready: true,
      blocker: "ready",
      message: "Ready to create.",
    });
    vi.mocked(songs.createSong).mockResolvedValue(
      song({ state: "queued", duration: null, audioPath: null }),
    );
    const user = userEvent.setup();
    render(<App />);
    const create = screen.getByRole("button", { name: "Create song" });
    await user.type(screen.getByLabelText("Styles"), "lofi");
    expect(create).toBeDisabled();
    expect(
      screen.getByText("Add lyrics, or switch on Instrumental."),
    ).toBeVisible();
    await user.type(screen.getByLabelText("Lyrics"), "Morning light");
    await user.click(create);
    expect(songs.createSong).toHaveBeenCalledWith(
      expect.objectContaining({ style: "lofi", lyrics: "Morning light" }),
      "default",
      undefined,
    );
    expect(
      await screen.findByRole("img", { name: "Waiting to start…" }),
    ).toBeVisible();
    expect(screen.queryByText(/Creating “/)).not.toBeInTheDocument();
  });

  it("sends the voice and levels the panel shows", async () => {
    localStorage.setItem(
      "aulo.composer.v1",
      JSON.stringify({
        style: "lofi",
        lyrics: "Morning light",
        vocal: "male",
        weirdness: 70,
        styleInfluence: 80,
      }),
    );
    vi.mocked(songs.creationStatus).mockResolvedValue({
      ready: true,
      blocker: "ready",
      message: "Ready to create.",
    });
    vi.mocked(songs.createSong).mockResolvedValue(
      song({ state: "queued", duration: null, audioPath: null }),
    );
    const user = userEvent.setup();
    render(<App />);
    expect(screen.getByRole("radio", { name: "Male" })).toHaveAttribute(
      "aria-checked",
      "true",
    );
    expect(screen.getByLabelText("Weirdness")).toHaveValue("70");
    expect(screen.getByLabelText("Style influence")).toHaveValue("80");
    const create = screen.getByRole("button", { name: "Create song" });
    await waitFor(() => expect(create).toBeEnabled());
    await user.click(create);
    expect(songs.createSong).toHaveBeenLastCalledWith(
      expect.objectContaining({
        vocal: "male",
        weirdness: 70,
        styleInfluence: 80,
      }),
      "default",
      undefined,
    );
  });

  it("brings back every choice of a reused song", async () => {
    vi.mocked(songs.listSongs).mockResolvedValueOnce([
      song({ request: { ...song().request, title: "Sunday", weirdness: 70 } }),
    ]);
    const user = userEvent.setup();
    render(<App />);
    await user.click(
      await screen.findByRole("button", { name: "More for Sunday" }),
    );
    await user.click(screen.getByRole("menuitem", { name: "Reuse settings" }));
    expect(screen.getByLabelText("Weirdness")).toHaveValue("70");
  });
});

describe("readiness", () => {
  it("enables Create once the models finish in the background, without a window switch", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      localStorage.setItem(
        "aulo.composer.v1",
        JSON.stringify({ style: "lofi", lyrics: "Morning light" }),
      );
      vi.mocked(songs.creationStatus).mockResolvedValue({
        ready: false,
        blocker: "models",
        message: "Finish preparing the music models to start creating.",
      });
      render(<App />);
      expect(
        await screen.findByText(
          "Finish preparing the music models to start creating.",
        ),
      ).toBeVisible();
      const create = screen.getByRole("button", { name: "Create song" });
      expect(create).toBeDisabled();
      vi.mocked(songs.creationStatus).mockResolvedValue({
        ready: true,
        blocker: "ready",
        message: "Ready to create.",
      });
      await vi.advanceTimersByTimeAsync(4_500);
      await waitFor(() => expect(create).toBeEnabled());
      expect(
        screen.queryByText(
          "Finish preparing the music models to start creating.",
        ),
      ).not.toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });
  it("keeps one status check at a time while a slow first check runs", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      let finish: (status: songs.CreationStatus) => void = () => undefined;
      vi.mocked(songs.creationStatus).mockReturnValueOnce(
        new Promise((resolve) => {
          finish = resolve;
        }),
      );
      vi.mocked(songs.creationStatus).mockResolvedValue({
        ready: false,
        blocker: "models",
        message: "Finish preparing the music models to start creating.",
      });
      render(<App />);
      await waitFor(() =>
        expect(songs.creationStatus).toHaveBeenCalledTimes(1),
      );
      window.dispatchEvent(new Event("focus"));
      window.dispatchEvent(new Event("focus"));
      await vi.advanceTimersByTimeAsync(1_000);
      expect(songs.creationStatus).toHaveBeenCalledTimes(1);
      // Create is not greyed out without a word while the engine starts.
      expect(
        screen.getByText("Getting the music engine ready…"),
      ).toBeInTheDocument();
      expect(
        screen.getByRole("button", { name: "Create song" }),
      ).toHaveAttribute("title", "Getting the music engine ready…");
      finish({
        ready: false,
        blocker: "models",
        message: "Finish preparing the music models to start creating.",
      });
      // The checks asked for meanwhile run once, after the first one answers.
      await waitFor(() =>
        expect(songs.creationStatus).toHaveBeenCalledTimes(2),
      );
      await vi.advanceTimersByTimeAsync(500);
      expect(songs.creationStatus).toHaveBeenCalledTimes(2);
      expect(screen.queryByText("Getting the music engine ready…")).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("library", () => {
  it("shows plain progress, stops a running song, and offers the song menu", async () => {
    vi.mocked(songs.listSongs).mockResolvedValue([
      song({
        id: "fedcba9876543210fedcba9876543210",
        state: "running",
        stage: "rendering",
        progress: { completed: 8, total: 32 },
        startedMs: Date.now(),
        duration: null,
        audioPath: null,
      }),
      song({ request: { ...song().request, title: "Sunday" } }),
    ]);
    const user = userEvent.setup();
    render(<App />);
    expect(
      await screen.findByText(
        /^Creating… 0:0\d · This can take several minutes/,
      ),
    ).toBeVisible();
    // The song list, not the create panel's levels, which show percentages.
    expect(
      within(screen.getByRole("main", { name: "Songs" })).queryByText(
        /Recording|Performing|%/,
      ),
    ).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Stop" }));
    expect(songs.cancelSong).toHaveBeenCalledWith(
      "fedcba9876543210fedcba9876543210",
    );
    expect(screen.getByText("Today")).toBeVisible();
    expect(screen.getByText("2:34")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Like Sunday" }));
    expect(songs.updateSong).toHaveBeenCalledWith(
      "0123456789abcdef0123456789abcdef",
      { favorite: true },
    );
    await user.click(screen.getByRole("button", { name: "More for Sunday" }));
    const menu = screen.getByRole("menu");
    expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((item) => item.textContent),
    ).toEqual([
      "Create another version",
      "Reuse settings",
      "Rename",
      "Add to playlistCtrl+P",
      "Add to queueCtrl+U",
      "Move to workspaceCtrl+S",
      "Share",
      "Download",
      "Show in Finder",
      "New cover",
      "Move to TrashCtrl+Del",
    ]);
    await user.click(within(menu).getByRole("menuitem", { name: "Share" }));
    // The cover can't be drawn without a real browser canvas, so none is sent.
    await waitFor(() =>
      expect(songs.shareSong).toHaveBeenCalledWith(
        "0123456789abcdef0123456789abcdef",
        "Sunday",
        expect.objectContaining({ x: expect.any(Number) }),
        null,
      ),
    );
    await user.click(screen.getByRole("button", { name: "More for Sunday" }));
    await user.click(
      within(screen.getByRole("menu")).getByRole("menuitem", {
        name: /Move to Trash/,
      }),
    );
    const confirm = screen.getByRole("dialog");
    expect(
      within(confirm).getByText(/restore songs from the Trash/),
    ).toBeVisible();
    await user.click(
      within(confirm).getByRole("button", { name: "Move to Trash" }),
    );
    expect(songs.trashSongs).toHaveBeenCalledWith([
      "0123456789abcdef0123456789abcdef",
    ]);
    expect(
      await screen.findByText("Moved “Sunday” to the Trash."),
    ).toBeVisible();
  });

  it("tries a failed song again in place of the failed attempt", async () => {
    vi.mocked(songs.listSongs).mockResolvedValue([
      song({
        state: "failed",
        duration: null,
        audioPath: null,
        message: "The music engine stopped.",
        request: { ...song().request, title: "Sunday" },
      }),
    ]);
    vi.mocked(songs.createSong).mockResolvedValue(
      song({
        id: "fedcba9876543210fedcba9876543210",
        state: "queued",
        duration: null,
        audioPath: null,
      }),
    );
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Try again" }));
    expect(songs.createSong).toHaveBeenCalledWith(
      expect.objectContaining({ title: "Sunday" }),
      "default",
      "0123456789abcdef0123456789abcdef",
    );
  });

  it("offers Try again on a failed song's page and follows to the new attempt", async () => {
    vi.mocked(songs.listSongs).mockResolvedValue([
      song({
        state: "failed",
        duration: null,
        audioPath: null,
        message: "The music engine stopped.",
        request: { ...song().request, title: "Sunday" },
      }),
    ]);
    vi.mocked(songs.createSong).mockResolvedValue(
      song({
        id: "fedcba9876543210fedcba9876543210",
        state: "queued",
        duration: null,
        audioPath: null,
        request: { ...song().request, title: "Sunday" },
      }),
    );
    const user = userEvent.setup();
    render(<App />);
    const named = await screen.findAllByRole("button", { name: "Sunday" });
    await user.click(named.find((b) => b.classList.contains("song-title"))!);
    const page = screen.getByRole("main", { name: "Sunday" });
    // The failed song can't be played; its page leads with Try again instead,
    // and the second "another version" button would only repeat it.
    expect(
      within(page).queryByRole("button", { name: "Play" }),
    ).not.toBeInTheDocument();
    expect(
      within(page).queryByRole("button", { name: "Create another version" }),
    ).not.toBeInTheDocument();
    await user.click(within(page).getByRole("button", { name: "Try again" }));
    expect(songs.createSong).toHaveBeenCalledWith(
      expect.objectContaining({ title: "Sunday" }),
      "default",
      "0123456789abcdef0123456789abcdef",
    );
    // The page now shows the new attempt, which is being made: Stop leads.
    await user.click(
      await within(screen.getByRole("main", { name: "Sunday" })).findByRole(
        "button",
        { name: "Stop" },
      ),
    );
    expect(songs.cancelSong).toHaveBeenCalledWith(
      "fedcba9876543210fedcba9876543210",
    );
  });

  it("opens a song's details with its lyrics and makes another version", async () => {
    vi.mocked(songs.listSongs).mockResolvedValue([
      song({ request: { ...song().request, title: "Sunday" } }),
    ]);
    vi.mocked(songs.createSong).mockResolvedValue(
      song({
        id: "fedcba9876543210fedcba9876543210",
        state: "queued",
        duration: null,
        audioPath: null,
      }),
    );
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Sunday" }));
    expect(screen.getByRole("heading", { name: "Sunday" })).toBeVisible();
    expect(screen.getByText(/Morning light on the window/)).toBeVisible();
    expect(screen.queryByText(/comment/i)).not.toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Create another version" }),
    );
    expect(songs.createSong).toHaveBeenCalledWith(
      expect.objectContaining({ title: "Sunday", style: "dreamy indie pop" }),
      "default",
      undefined,
    );
    await user.click(screen.getByRole("button", { name: "Back" }));
    expect(screen.getByRole("button", { name: "Workspaces" })).toBeVisible();
  });

  it("downloads in the chosen format and remembers it", async () => {
    vi.mocked(songs.listSongs).mockResolvedValue([
      song({ request: { ...song().request, title: "Sunday" } }),
    ]);
    const user = userEvent.setup();
    render(<App />);
    await user.click(
      await screen.findByRole("button", { name: "More for Sunday" }),
    );
    await user.click(screen.getByRole("menuitem", { name: "Download" }));
    const dialog = screen.getByRole("dialog");
    expect(
      within(dialog)
        .getAllByRole("radio")
        .map((r) => r.querySelector("strong")?.textContent),
    ).toEqual(["MP3", "WAV", "FLAC"]);
    await user.click(within(dialog).getByRole("radio", { name: /WAV/ }));
    await user.click(within(dialog).getByRole("button", { name: "Download" }));
    expect(songs.exportSong).toHaveBeenCalledWith(
      "0123456789abcdef0123456789abcdef",
      "wav",
      "Sunday",
      null,
    );
    // It says where the song went, and can show it there.
    expect(await screen.findByText("Saved to Music.")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Show in Finder" }));
    expect(songs.revealExport).toHaveBeenCalled();
    expect(localStorage.getItem("aulo.download-format.v1")).toBe("wav");
  });

  it("selects several songs and acts on all of them", async () => {
    const two = song({
      id: "fedcba9876543210fedcba9876543210",
      request: { ...song().request, title: "Monday" },
    });
    vi.mocked(songs.listSongs).mockResolvedValue([
      song({ request: { ...song().request, title: "Sunday" } }),
      two,
    ]);
    const user = userEvent.setup();
    render(<App />);
    await user.click(
      await screen.findByRole("checkbox", { name: "Select Sunday" }),
    );
    await user.click(screen.getByRole("checkbox", { name: "Select Monday" }));
    const bar = screen.getByRole("toolbar", { name: "Selected songs" });
    expect(within(bar).getByText("2 selected")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "More for Monday" }));
    expect(screen.getByText("2 songs selected")).toBeVisible();
    expect(
      screen.queryByRole("menuitem", { name: /Rename/ }),
    ).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "More for Monday" }));
    await user.keyboard("{Control>}{Delete}{/Control}");
    expect(songs.trashSongs).not.toHaveBeenCalled();
    await user.click(
      within(screen.getByRole("dialog")).getByRole("button", {
        name: "Move to Trash",
      }),
    );
    expect(songs.trashSongs).toHaveBeenCalledWith([
      "0123456789abcdef0123456789abcdef",
      "fedcba9876543210fedcba9876543210",
    ]);
    expect(
      await screen.findByText("Moved 2 songs to the Trash."),
    ).toBeVisible();
  });

  it("says so when only some songs reach the Trash", async () => {
    vi.mocked(songs.listSongs).mockResolvedValue([
      song({ request: { ...song().request, title: "Sunday" } }),
      song({
        id: "fedcba9876543210fedcba9876543210",
        request: { ...song().request, title: "Monday" },
      }),
    ]);
    vi.mocked(songs.trashSongs).mockResolvedValueOnce([
      "0123456789abcdef0123456789abcdef",
    ]);
    const user = userEvent.setup();
    render(<App />);
    await user.click(
      await screen.findByRole("checkbox", { name: "Select Sunday" }),
    );
    await user.click(screen.getByRole("checkbox", { name: "Select Monday" }));
    await user.click(screen.getByRole("button", { name: "More for Monday" }));
    await user.click(screen.getByRole("menuitem", { name: /Move to Trash/ }));
    await user.click(
      within(screen.getByRole("dialog")).getByRole("button", {
        name: "Move to Trash",
      }),
    );
    expect(
      await screen.findByText(
        "Moved “Sunday” to the Trash. 1 song couldn’t be moved; try again.",
      ),
    ).toBeVisible();
    expect(screen.queryByText("Moved 2 songs to the Trash.")).toBeNull();
  });

  it("moves songs to another workspace and filters the list", async () => {
    vi.mocked(songs.listCollections).mockResolvedValue({
      workspaces: [
        { id: "default", name: "My Workspace", createdMs: 0, archived: false },
        { id: "rock", name: "Rock", createdMs: 1, archived: false },
      ],
      playlists: [],
    });
    vi.mocked(songs.listSongs).mockResolvedValue([
      song({ request: { ...song().request, title: "Sunday" } }),
      song({
        id: "fedcba9876543210fedcba9876543210",
        favorite: true,
        request: { ...song().request, title: "Monday", instrumental: true },
      }),
    ]);
    const user = userEvent.setup();
    render(<App />);
    expect(
      await screen.findByRole("navigation", { name: "Workspace" }),
    ).toHaveTextContent("My Workspace");
    await user.click(screen.getByRole("button", { name: /^Liked$/ }));
    expect(screen.queryByText("Sunday")).not.toBeInTheDocument();
    expect(screen.getByText("1 song")).toBeVisible();
    await user.type(
      screen.getByRole("textbox", { name: "Search your songs" }),
      "zzz",
    );
    expect(screen.getByText("No songs match “zzz”.")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Reset filters" }));
    expect(screen.getByText("2 songs")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "More for Sunday" }));
    await user.click(
      screen.getByRole("menuitem", { name: /Move to workspace/ }),
    );
    await user.click(screen.getByRole("button", { name: /Rock/ }));
    expect(songs.moveSongs).toHaveBeenCalledWith(
      ["0123456789abcdef0123456789abcdef"],
      "rock",
    );
    await user.click(screen.getByRole("button", { name: "Workspaces" }));
    expect(screen.getByText("Create new workspace")).toBeVisible();
    await user.click(screen.getByRole("button", { name: /^Rock/ }));
    expect(screen.getByText("Rock is empty")).toBeVisible();
  });

  it("restores songs from the Trash and asks before deleting them", async () => {
    vi.mocked(songs.listSongs).mockResolvedValue([
      song({ request: { ...song().request, title: "Sunday" } }),
      song({
        id: "fedcba9876543210fedcba9876543210",
        trashedMs: Date.now() - 60_000,
        request: { ...song().request, title: "Gone" },
      }),
    ]);
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole("button", { name: /^Library/ }));
    expect(screen.queryByText("Gone")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Trash \(1\)/ }));
    expect(screen.getByText("Gone")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Restore" }));
    expect(songs.trashSongs).toHaveBeenCalledWith(
      ["fedcba9876543210fedcba9876543210"],
      false,
    );
    await user.click(screen.getByRole("button", { name: "Delete Gone" }));
    expect(songs.deleteSongs).not.toHaveBeenCalled();
    await user.click(
      within(screen.getByRole("dialog")).getByRole("button", {
        name: "Delete",
      }),
    );
    expect(songs.deleteSongs).toHaveBeenCalledWith([
      "fedcba9876543210fedcba9876543210",
    ]);
  });

  it("says exactly what was restored or deleted when something fails", async () => {
    vi.mocked(songs.listSongs).mockResolvedValue([
      song({
        trashedMs: Date.now() - 60_000,
        request: { ...song().request, title: "Kept" },
      }),
      song({
        id: "fedcba9876543210fedcba9876543210",
        trashedMs: Date.now() - 60_000,
        request: { ...song().request, title: "Gone" },
      }),
    ]);
    vi.mocked(songs.trashSongs).mockResolvedValueOnce([]);
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole("button", { name: /^Library/ }));
    await user.click(screen.getByRole("button", { name: /Trash \(2\)/ }));
    await user.click(screen.getByRole("button", { name: "Restore all" }));
    expect(
      await screen.findByText("These songs couldn’t be restored. Try again."),
    ).toBeVisible();
    expect(screen.queryByText(/^Restored/)).toBeNull();

    vi.mocked(songs.deleteSongs).mockResolvedValueOnce([
      "fedcba9876543210fedcba9876543210",
    ]);
    await user.click(screen.getByRole("button", { name: "Empty Trash" }));
    await user.click(
      within(screen.getByRole("dialog")).getByRole("button", {
        name: "Delete",
      }),
    );
    expect(
      await screen.findByText(
        "Deleted “Gone”. 1 song couldn’t be deleted; try again.",
      ),
    ).toBeVisible();
    // The song that could not be deleted is still in the Trash.
    expect(screen.getByText("Kept")).toBeVisible();
    expect(screen.queryByText("Gone")).toBeNull();
  });

  it("asks before deleting a workspace and keeps its songs", async () => {
    vi.mocked(songs.listCollections).mockResolvedValue({
      workspaces: [
        { id: "default", name: "My Workspace", createdMs: 0, archived: false },
        { id: "rock", name: "Rock", createdMs: 1, archived: false },
      ],
      playlists: [],
    });
    vi.mocked(songs.listSongs).mockResolvedValue([
      song({
        workspace: "rock",
        request: { ...song().request, title: "Loud" },
      }),
    ]);
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Workspaces" }));
    await user.click(screen.getByRole("button", { name: "More for Rock" }));
    await user.click(
      screen.getByRole("menuitem", { name: /Delete workspace/ }),
    );
    const dialog = screen.getByRole("dialog");
    expect(
      within(dialog).getByText(/1 song will move to My Workspace/),
    ).toBeVisible();
    await user.click(
      within(dialog).getByRole("button", { name: "Delete workspace" }),
    );
    expect(songs.deleteWorkspace).toHaveBeenCalledWith("rock");
  });

  it("opens the queue and mutes from the player", async () => {
    vi.mocked(songs.listSongs).mockResolvedValue([
      song({ request: { ...song().request, title: "Sunday" } }),
    ]);
    const user = userEvent.setup();
    render(<App />);
    await screen.findByText("Sunday");
    await user.click(screen.getByRole("button", { name: "Queue" }));
    const queue = screen.getByRole("region", { name: "Queue" });
    expect(within(queue).getByText("Nothing is playing.")).toBeVisible();
    expect(within(queue).getByText("Next up")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Mute" }));
    expect(screen.getByRole("button", { name: "Unmute" })).toBeVisible();
    expect(screen.getByRole("slider", { name: "Volume" })).toHaveAttribute(
      "aria-valuenow",
      "0",
    );
  });

  it("shows every created song in History, newest first", async () => {
    vi.mocked(songs.listSongs).mockResolvedValue([
      song({
        createdMs: 1000,
        request: { ...song().request, title: "Oldest" },
      }),
      song({
        id: "fedcba9876543210fedcba9876543210",
        createdMs: 3000,
        state: "failed",
        duration: null,
        audioPath: null,
        message: "This song could not be finished.",
        request: { ...song().request, title: "Newest" },
      }),
    ]);
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole("button", { name: /^Library/ }));
    await user.click(screen.getByRole("tab", { name: "History" }));
    const titles = screen
      .getAllByRole("button")
      .filter((b) => b.className === "song-title")
      .map((b) => b.textContent);
    expect(titles).toEqual(["Newest", "Oldest"]);
  });

  it("titles untitled songs from their first sung line", () => {
    expect(songs.displayTitle(song().request)).toBe(
      "Morning light on the window",
    );
    expect(songs.displayTitle({ ...song().request, instrumental: true })).toBe(
      "Dreamy indie pop",
    );
  });

  it("opens settings from the sidebar or the keyboard, with the AI assistant inside", async () => {
    const user = userEvent.setup();
    render(<App />);
    expect(
      screen.queryByRole("button", { name: /AI connection/ }),
    ).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Settings" }));
    const dialog = screen.getByRole("dialog");
    const sections = within(dialog).getByRole("navigation", {
      name: "Settings sections",
    });
    expect(
      within(sections)
        .getAllByRole("button")
        .map((b) => b.textContent),
    ).toEqual([
      "Creating",
      "Storage",
      "Music models",
      "AI assistant",
      "Help & About",
    ]);
    expect(within(dialog).queryByText(/engine/i)).not.toBeInTheDocument();
    await user.click(
      within(sections).getByRole("button", { name: "AI assistant" }),
    );
    expect(
      within(dialog).getByText(/Nothing is connected to Aulo/),
    ).toBeVisible();
    expect(within(dialog).queryByRole("switch")).not.toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Settings" })).toHaveFocus();
    await user.keyboard("{Control>},{/Control}");
    expect(screen.getByRole("dialog")).toBeVisible();
  });
});

describe("save to", () => {
  it("searches workspaces and creates one by name", async () => {
    vi.mocked(songs.listCollections).mockResolvedValue({
      workspaces: [
        { id: "default", name: "My Workspace", createdMs: 0, archived: false },
        { id: "rock", name: "Rock", createdMs: 1, archived: false },
      ],
      playlists: [],
    });
    vi.mocked(songs.createWorkspace).mockResolvedValue({
      id: "jazz",
      name: "Jazz",
      createdMs: 2,
      archived: false,
    });
    const user = userEvent.setup();
    render(<App />);
    const pill = await screen.findByRole("button", { name: "My Workspace" });
    await user.click(pill);
    const search = screen.getByRole("textbox", {
      name: "Search or create a workspace",
    });
    await user.type(search, "ro");
    expect(screen.getAllByRole("option").map((o) => o.textContent)).toEqual([
      "Rock0 songs",
    ]);
    await user.keyboard("{Enter}");
    expect(screen.getByRole("button", { name: "Rock" })).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Rock" }));
    await user.type(
      screen.getByRole("textbox", { name: "Search or create a workspace" }),
      "Jazz{Enter}",
    );
    expect(songs.createWorkspace).toHaveBeenCalledWith("Jazz");
  });
});

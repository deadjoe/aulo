// @vitest-environment jsdom
import "@testing-library/jest-dom/vitest";
import {
  cleanup,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import SettingsPanel from "./SettingsPanel";
import * as models from "../lib/models";
import * as settingsApi from "../lib/settings";
import * as songs from "../lib/songs";
import * as updates from "../lib/updates";

vi.mock("./ModelsPanel", () => ({ default: () => <p>Download panel</p> }));
vi.mock("../lib/models", async (importOriginal) => ({
  ...(await importOriginal<typeof models>()),
  desktopModelsAvailable: () => true,
  getModelStatus: vi.fn(),
  verifyModels: vi.fn().mockResolvedValue(undefined),
  removeModels: vi.fn().mockResolvedValue({ keptFolder: null }),
  openModelLicense: vi.fn().mockResolvedValue(undefined),
  openThirdPartyNotices: vi.fn().mockResolvedValue(undefined),
}));
vi.mock("../lib/settings", async (importOriginal) => ({
  ...(await importOriginal<typeof settingsApi>()),
  getSettings: vi.fn(),
  updateSettings: vi.fn(),
  storageUsage: vi.fn(),
  engineMemory: vi.fn(),
  releaseEngine: vi.fn().mockResolvedValue(undefined),
  saveReport: vi.fn().mockResolvedValue(true),
  usageReport: vi
    .fn()
    .mockResolvedValue('{\n  "schema": 1,\n  "version": "0.9.9"\n}'),
}));
vi.mock("../lib/songs", async (importOriginal) => ({
  ...(await importOriginal<typeof songs>()),
  appVersion: vi.fn().mockResolvedValue("0.8.0 (7db2b63)"),
  deleteSongs: vi.fn((ids: string[]) => Promise.resolve(ids)),
}));

vi.mock("../lib/updates", async (importOriginal) => ({
  ...(await importOriginal<typeof updates>()),
  useUpdateStatus: vi.fn(),
  checkForUpdates: vi.fn().mockResolvedValue(undefined),
  restartToUpdate: vi.fn().mockResolvedValue(undefined),
}));

const defaults = settingsApi.DEFAULT_SETTINGS;
const updateStatus = (
  state: updates.UpdateStatus["state"],
  version: string | null = null,
): updates.UpdateStatus => ({ ...updates.NO_UPDATES, state, version });
const song = (id: string, trashedMs: number | null) =>
  ({ id, trashedMs, request: { title: id } }) as unknown as songs.Song;

function open(section?: Parameters<typeof SettingsPanel>[0]["initialSection"]) {
  const props = {
    songs: [song("a", null), song("b", 5), song("c", 6)],
    onClose: vi.fn(),
    onDeleted: vi.fn(),
    onSettingsChanged: vi.fn(),
    notify: vi.fn(),
    warn: vi.fn(),
  };
  render(<SettingsPanel {...props} initialSection={section} />);
  return props;
}

beforeEach(() => {
  vi.mocked(updates.useUpdateStatus).mockReturnValue(updates.NO_UPDATES);
  vi.mocked(settingsApi.getSettings).mockResolvedValue(defaults);
  vi.mocked(settingsApi.updateSettings).mockImplementation((s) =>
    Promise.resolve(s),
  );
  vi.mocked(settingsApi.engineMemory).mockResolvedValue({
    loaded: false,
    busy: false,
  });
  vi.mocked(settingsApi.storageUsage).mockResolvedValue({
    songs: 1,
    songsBytes: 48_000_000,
    trash: 2,
    trashBytes: 95_000_000,
    modelsBytes: 7_790_000_000,
    modelsElsewhere: false,
    freeBytes: 5_000_000_000,
  });
  vi.mocked(models.getModelStatus).mockResolvedValue({
    phase: "verified",
    operation: null,
    completedBytes: 1,
    totalBytes: 1,
    currentFile: null,
    message: "Music models are ready.",
    modelRoot: "/data/models/yue2",
    modelsVerified: true,
    runtimeState: "not_bundled",
    generationReady: false,
  });
});
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("Settings › Creating", () => {
  it("saves a choice at once and puts it back if it can’t be saved", async () => {
    const user = userEvent.setup();
    const props = open();
    const toggle = await screen.findByRole("switch", {
      name: "Tell me when a song is ready",
    });
    expect(toggle).toHaveAttribute("aria-checked", "true");
    await user.click(screen.getByRole("radio", { name: "Start faster" }));
    expect(settingsApi.updateSettings).toHaveBeenCalledWith({
      ...defaults,
      keepReady: "faster",
    });
    expect(props.onSettingsChanged).toHaveBeenCalledWith({
      ...defaults,
      keepReady: "faster",
    });
    expect(screen.getByText(/stays ready until you quit/)).toBeVisible();

    vi.mocked(settingsApi.updateSettings).mockRejectedValueOnce(
      "Aulo couldn’t save your settings.",
    );
    await user.click(toggle);
    expect(
      await screen.findByRole("switch", {
        name: "Tell me when a song is ready",
      }),
    ).toHaveAttribute("aria-checked", "true");
    expect(props.warn).toHaveBeenCalledWith(
      "Aulo couldn’t save your settings.",
    );
  });

  it("shows the real saved settings when they could only just be read again", async () => {
    const user = userEvent.setup();
    const props = open();
    const toggle = await screen.findByRole("switch", {
      name: "Tell me when a song is ready",
    });
    // The window opened with defaults while the file couldn't be read.
    const saved = { ...defaults, notifyWhenDone: false, keepReady: "faster" };
    vi.mocked(settingsApi.updateSettings).mockRejectedValueOnce(
      "Aulo has just read your saved settings again. Check them and make that change again.",
    );
    vi.mocked(settingsApi.getSettings).mockResolvedValueOnce(
      saved as settingsApi.Settings,
    );
    await user.click(screen.getByRole("switch", { name: /lyrics in videos/i }));
    await waitFor(() =>
      expect(props.onSettingsChanged).toHaveBeenCalledWith(saved),
    );
    expect(toggle).toHaveAttribute("aria-checked", "false");
    expect(screen.getByRole("radio", { name: "Start faster" })).toHaveAttribute(
      "aria-checked",
      "true",
    );
    expect(props.warn).toHaveBeenCalledWith(
      expect.stringContaining("read your saved settings again"),
    );
  });

  it("turns lyrics in videos on and picks how they look", async () => {
    const user = userEvent.setup();
    open();
    const toggle = await screen.findByRole("switch", {
      name: "Lyrics in videos",
    });
    expect(toggle).toHaveAttribute("aria-checked", "false");
    expect(
      screen.queryByRole("radiogroup", { name: "Lyrics look" }),
    ).not.toBeInTheDocument();
    await user.click(toggle);
    expect(settingsApi.updateSettings).toHaveBeenLastCalledWith({
      ...defaults,
      videoLyrics: true,
    });
    const looks = await screen.findByRole("radiogroup", {
      name: "Lyrics look",
    });
    expect(within(looks).getByRole("radio", { name: "Focus" })).toHaveAttribute(
      "aria-checked",
      "true",
    );
    expect(within(looks).getAllByRole("radio")).toHaveLength(4);
    await user.click(within(looks).getByRole("radio", { name: "Roll" }));
    expect(settingsApi.updateSettings).toHaveBeenLastCalledWith({
      ...defaults,
      videoLyrics: true,
      lyricsStyle: "roll",
    });
    expect(screen.getByText(/scroll up gently/)).toBeVisible();
  });

  it("offers to free memory only while it is held and no song is being made", async () => {
    vi.mocked(settingsApi.engineMemory).mockResolvedValue({
      loaded: true,
      busy: true,
    });
    open();
    await screen.findByRole("switch", { name: "Tell me when a song is ready" });
    expect(
      screen.queryByRole("button", { name: "Free up memory now" }),
    ).not.toBeInTheDocument();
    cleanup();
    vi.mocked(settingsApi.engineMemory).mockResolvedValue({
      loaded: true,
      busy: false,
    });
    const user = userEvent.setup();
    const props = open();
    await user.click(
      await screen.findByRole("button", { name: "Free up memory now" }),
    );
    expect(settingsApi.releaseEngine).toHaveBeenCalledOnce();
    expect(props.notify).toHaveBeenCalledWith("Memory freed.");
  });
});

describe("Settings › Storage", () => {
  it("shows what Aulo uses and empties the Trash only after confirming", async () => {
    const user = userEvent.setup();
    const props = open("storage");
    expect(await screen.findByText("95 MB")).toBeVisible();
    expect(screen.getByText("7.8 GB")).toBeVisible();
    expect(screen.getByText(/Space is running low/)).toBeVisible();
    // Says what removing the app leaves behind.
    expect(
      screen.getByText(/leaves your songs and the music models/),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Empty Trash" }));
    expect(songs.deleteSongs).not.toHaveBeenCalled();
    const confirm = screen.getByRole("alertdialog");
    expect(within(confirm).getByText("Delete 2 songs for good?")).toBeVisible();
    await user.click(
      within(confirm).getByRole("button", { name: "Empty Trash" }),
    );
    expect(songs.deleteSongs).toHaveBeenCalledWith(["b", "c"]);
    expect(props.onDeleted).toHaveBeenCalledWith(["b", "c"]);
  });

  it("removes only the songs that were really deleted", async () => {
    vi.mocked(songs.deleteSongs).mockResolvedValueOnce(["b"]);
    const user = userEvent.setup();
    const props = open("storage");
    await user.click(
      await screen.findByRole("button", { name: "Empty Trash" }),
    );
    await user.click(
      within(screen.getByRole("alertdialog")).getByRole("button", {
        name: "Empty Trash",
      }),
    );
    expect(props.onDeleted).toHaveBeenCalledWith(["b"]);
    expect(props.warn).toHaveBeenCalledWith(
      "1 song couldn’t be deleted. Try again.",
    );
  });

  it("turns on emptying the Trash after 30 days", async () => {
    const user = userEvent.setup();
    open("storage");
    await user.click(
      await screen.findByRole("radio", { name: "After 30 days" }),
    );
    expect(settingsApi.updateSettings).toHaveBeenCalledWith({
      ...defaults,
      emptyTrashAfterDays: 30,
    });
  });
});

describe("Settings › Music models", () => {
  it("checks or removes ready models without leaving Settings", async () => {
    const user = userEvent.setup();
    const props = open("models");
    await user.click(
      await screen.findByRole("button", { name: "Check files" }),
    );
    expect(models.verifyModels).toHaveBeenCalledWith("/data/models/yue2");
    expect(screen.getByText(/publish and sell their songs/)).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Remove" }));
    expect(models.removeModels).not.toHaveBeenCalled();
    const confirm = screen.getByRole("alertdialog");
    await user.click(within(confirm).getByRole("button", { name: "Remove" }));
    expect(models.removeModels).toHaveBeenCalledOnce();
    expect(props.notify).toHaveBeenCalledWith("The music models were removed.");
    expect(props.onClose).not.toHaveBeenCalled();
  });

  it("uses the download panel when the models aren’t ready", async () => {
    vi.mocked(models.getModelStatus).mockResolvedValue({
      phase: "not_started",
      operation: null,
      completedBytes: 0,
      totalBytes: 1,
      currentFile: null,
      message: "",
      modelRoot: null,
      modelsVerified: false,
      runtimeState: "not_bundled",
      generationReady: false,
    });
    open("models");
    expect(await screen.findByText("Download panel")).toBeVisible();
    expect(
      screen.queryByRole("button", { name: "Remove" }),
    ).not.toBeInTheDocument();
  });
});

describe("Settings › Help & About", () => {
  it("saves a problem report where the person chooses", async () => {
    const user = userEvent.setup();
    const props = open("about");
    expect(await screen.findByText("Version 0.8.0 (7db2b63)")).toBeVisible();
    expect(
      screen.getByText(
        /none of your songs, lyrics, styles, titles or your name/,
      ),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Save report…" }));
    expect(settingsApi.saveReport).toHaveBeenCalledOnce();
    expect(props.notify).toHaveBeenCalledWith("Problem report saved.");
    // Cancelling the save window says nothing.
    vi.mocked(settingsApi.saveReport).mockResolvedValueOnce(false);
    props.notify.mockClear();
    await user.click(screen.getByRole("button", { name: "Save report…" }));
    expect(settingsApi.saveReport).toHaveBeenCalledTimes(2);
    expect(props.notify).not.toHaveBeenCalled();
  });

  it("opens the licenses of everything in Aulo", async () => {
    const user = userEvent.setup();
    const props = open("about");
    await user.click(screen.getByText("Credits"));
    await user.click(screen.getByRole("button", { name: "View licenses" }));
    expect(models.openThirdPartyNotices).toHaveBeenCalledOnce();
    expect(props.warn).not.toHaveBeenCalled();
  });

  it("checks for updates and turns automatic updates off or early versions on", async () => {
    const user = userEvent.setup();
    vi.mocked(updates.useUpdateStatus).mockReturnValue(
      updateStatus("upToDate"),
    );
    const props = open("about");
    expect(
      await screen.findByText("Version 0.8.0 (7db2b63) · Aulo is up to date."),
    ).toBeVisible();
    expect(
      screen.getByText(/never your songs or anything about you/),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Check for updates" }));
    expect(updates.checkForUpdates).toHaveBeenCalledWith(false);
    const auto = screen.getByRole("switch", {
      name: "Install updates automatically",
    });
    expect(auto).toHaveAttribute("aria-checked", "true");
    await user.click(auto);
    expect(settingsApi.updateSettings).toHaveBeenLastCalledWith({
      ...defaults,
      autoUpdate: false,
    });
    await user.click(
      screen.getByRole("switch", { name: "Get new versions early" }),
    );
    expect(settingsApi.updateSettings).toHaveBeenLastCalledWith({
      ...defaults,
      autoUpdate: false,
      betaUpdates: true,
    });
    expect(props.warn).not.toHaveBeenCalled();
  });

  it("turns usage statistics off and shows the report exactly as it would be sent", async () => {
    const user = userEvent.setup();
    vi.mocked(updates.useUpdateStatus).mockReturnValue(
      updateStatus("upToDate"),
    );
    const props = open("about");
    expect(screen.getByText(/Checks are counted/)).toBeVisible();
    const sharing = await screen.findByRole("switch", {
      name: "Share usage statistics",
    });
    expect(sharing).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText(/nothing that tells who you are/)).toBeVisible();
    await user.click(screen.getByText("See what’s sent"));
    expect(await screen.findByText(/"schema": 1/)).toBeVisible();
    expect(settingsApi.usageReport).toHaveBeenCalledOnce();
    await user.click(sharing);
    expect(settingsApi.updateSettings).toHaveBeenLastCalledWith({
      ...defaults,
      usageStats: false,
    });
    expect(props.warn).not.toHaveBeenCalled();
  });

  it("downloads a found version when asked and marks Help & About", async () => {
    const user = userEvent.setup();
    vi.mocked(updates.useUpdateStatus).mockReturnValue(
      updateStatus("available", "0.9.9"),
    );
    open("about");
    expect(
      await screen.findByText(/Aulo 0\.9\.9 is available\./),
    ).toBeVisible();
    expect(screen.getByLabelText("Update available")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Update" }));
    expect(updates.checkForUpdates).toHaveBeenCalledWith(true);
  });

  it("says why a look failed, and tries a failed download again", async () => {
    const user = userEvent.setup();
    vi.mocked(updates.useUpdateStatus).mockReturnValue({
      ...updateStatus("failed"),
      message: "Aulo couldn’t reach its update service.",
    });
    open("about");
    expect(
      await screen.findByText(/Aulo couldn’t reach its update service\./),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Check for updates" }));
    expect(updates.checkForUpdates).toHaveBeenLastCalledWith(false);
    cleanup();
    vi.mocked(updates.useUpdateStatus).mockReturnValue({
      ...updateStatus("failed", "0.9.9"),
      message: "Aulo couldn’t download Aulo 0.9.9.",
    });
    open("about");
    await user.click(await screen.findByRole("button", { name: "Try again" }));
    expect(updates.checkForUpdates).toHaveBeenLastCalledWith(true);
  });

  it("restarts into a downloaded update, or says why not now", async () => {
    const user = userEvent.setup();
    vi.mocked(updates.useUpdateStatus).mockReturnValue(
      updateStatus("ready", "0.9.9"),
    );
    vi.mocked(updates.restartToUpdate).mockRejectedValueOnce(
      "Aulo will update when the songs being made are finished, or when you quit.",
    );
    const props = open("about");
    expect(
      await screen.findByText(
        /It installs when you quit Aulo, or restart now\./,
      ),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Restart now" }));
    expect(updates.restartToUpdate).toHaveBeenCalledOnce();
    await waitFor(() =>
      expect(props.warn).toHaveBeenCalledWith(
        "Aulo will update when the songs being made are finished, or when you quit.",
      ),
    );
  });

  it("shows no update controls in a copy that doesn’t update itself", async () => {
    open("about");
    expect(await screen.findByText("Version 0.8.0 (7db2b63)")).toBeVisible();
    expect(
      screen.queryByRole("button", { name: "Check for updates" }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("switch", { name: "Install updates automatically" }),
    ).not.toBeInTheDocument();
  });
});

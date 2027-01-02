import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { displayTitle, type Song } from "./songs";

export type KeepReady = "saveMemory" | "faster";
export type LyricsStyle = "focus" | "sweep" | "roll" | "caption";

export interface Settings {
  notifyWhenDone: boolean;
  keepReady: KeepReady;
  emptyTrashAfterDays: number | null;
  /** Write each song's title on its cover in downloads, shares and the song page. */
  coverTitles: boolean;
  /** Show the lyrics, timed to the singing, in the videos Aulo makes. */
  videoLyrics: boolean;
  lyricsStyle: LyricsStyle;
  /** Download new versions by themselves and install them when Aulo quits. */
  autoUpdate: boolean;
  /** Get new versions before everyone else. */
  betaUpdates: boolean;
  /** Send a daily report of anonymous usage statistics. */
  usageStats: boolean;
}

export const DEFAULT_SETTINGS: Settings = {
  notifyWhenDone: true,
  keepReady: "saveMemory",
  emptyTrashAfterDays: null,
  coverTitles: false,
  videoLyrics: false,
  lyricsStyle: "focus",
  autoUpdate: true,
  betaUpdates: false,
  usageStats: true,
};

export interface StorageUsage {
  songs: number;
  songsBytes: number;
  trash: number;
  trashBytes: number;
  modelsBytes: number;
  modelsElsewhere: boolean;
  freeBytes: number | null;
}

export interface EngineMemory {
  loaded: boolean;
  busy: boolean;
}

export const getSettings = () =>
  isTauri()
    ? invoke<Settings>("get_settings")
    : Promise.resolve(DEFAULT_SETTINGS);
export const updateSettings = (settings: Settings) =>
  invoke<Settings>("update_settings", { settings });
export const storageUsage = () => invoke<StorageUsage>("storage_usage");
export const engineMemory = () => invoke<EngineMemory>("engine_memory");
export const releaseEngine = () => invoke<void>("release_engine");
/** Aulo opens the save window; false when it was cancelled. */
export const saveReport = () => invoke<boolean>("save_report");
/** What Settings and setup say about the usage statistics. */
export const USAGE_DETAIL =
  "Once a day, Aulo sends anonymous counts: its version, the kind of computer in rough sizes, whether it can make songs, and how many songs worked or failed. Never your songs, lyrics, styles or titles, and nothing that tells who you are or which computer this is.";
/** The usage report exactly as Aulo would send it now, as JSON. */
export const usageReport = () => invoke<string>("usage_report");

/** Songs Aulo deleted by itself (Trash emptied after the chosen days). */
export function onSongsRemoved(handler: (ids: string[]) => void) {
  if (!isTauri()) return () => {};
  const stop = listen<string[]>("songs-removed", (e) => handler(e.payload));
  return () => void stop.then((unlisten) => unlisten());
}

/** Notices taken by a listener that had already stopped, kept for the next one. */
const undelivered: string[] = [];
/** The listener that shows notices now, if any. */
let showing: ((texts: string[]) => void) | null = null;

/**
 * Files Aulo couldn't use and set aside (each told once). Listens first, then takes
 * what is already waiting, so a notice raised in between is never missed. Taking
 * empties Aulo's queue, so a notice that arrives after its listener has stopped
 * (a window remounting) is kept here for the next listener.
 */
export function onDataNotices(handler: (text: string) => void) {
  if (!isTauri()) return () => {};
  let active = true;
  const deliver = (texts: string[]) => {
    if (!active) {
      // Taken too late for this listener: hand it to the current one, or keep it.
      if (showing && showing !== deliver) showing(texts);
      else undelivered.push(...texts);
      return;
    }
    const all = [...undelivered.splice(0), ...texts];
    if (all.length > 0) handler(all.join(" "));
  };
  showing = deliver;
  const take = () =>
    invoke<string[]>("take_data_notices").then(deliver, () => undefined);
  const stop = listen("data-notices", () => void take());
  void stop.then(take, () => undefined);
  return () => {
    active = false;
    if (showing === deliver) showing = null;
    void stop.then((unlisten) => unlisten());
  };
}

/** Sizes people read: "1.2 GB", "340 MB". */
export function formatSize(bytes: number): string {
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
  if (bytes >= 1e6) return `${Math.round(bytes / 1e6)} MB`;
  if (bytes > 0) return "Less than 1 MB";
  return "None";
}

/**
 * The notice for a song that just finished or failed, or null. Only a change
 * out of being made counts, so reloading the library never notifies again.
 */
export function finishedNotice(
  before: Song | undefined,
  after: Song,
): { title: string; body: string } | null {
  if (!before || (before.state !== "running" && before.state !== "queued"))
    return null;
  const title = displayTitle(after.request);
  if (after.state === "completed")
    return {
      title: "Your song is ready",
      body: `“${title}” is ready to play.`,
    };
  if (after.state === "failed")
    return {
      title: "A song couldn’t be finished",
      body: after.message ?? `“${title}” couldn’t be finished.`,
    };
  return null;
}

/** Ask once, at a moment that makes sense: when a song is started. */
export async function prepareNotifications(settings: Settings) {
  if (!isTauri() || !settings.notifyWhenDone) return;
  const { isPermissionGranted, requestPermission } =
    await import("@tauri-apps/plugin-notification");
  if (!(await isPermissionGranted())) await requestPermission();
}

/** Show a system notification while Aulo is in the background. */
export async function notifyInBackground(notice: {
  title: string;
  body: string;
}) {
  if (!isTauri()) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  if (await getCurrentWindow().isFocused()) return;
  const { isPermissionGranted, sendNotification } =
    await import("@tauri-apps/plugin-notification");
  if (await isPermissionGranted()) sendNotification(notice);
}

import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** What Aulo knows about new versions of itself (src-tauri/src/updates.rs). */
export interface UpdateStatus {
  state:
    | "off"
    | "idle"
    | "checking"
    | "upToDate"
    | "available"
    | "downloading"
    | "ready"
    | "failed";
  version: string | null;
  downloaded: number;
  total: number;
  message: string | null;
  checkedAt: number | null;
}

export const NO_UPDATES: UpdateStatus = {
  state: "off",
  version: null,
  downloaded: 0,
  total: 0,
  message: null,
  checkedAt: null,
};

export const getUpdateStatus = () =>
  isTauri()
    ? invoke<UpdateStatus>("update_status")
    : Promise.resolve(NO_UPDATES);
/** Look now; with `download`, also download what's found. */
export const checkForUpdates = (download: boolean) =>
  invoke<void>("check_for_updates", { download });
/** Install the downloaded update and open Aulo again. */
export const restartToUpdate = () => invoke<void>("restart_to_update");

/** A new version is waiting for the person: found, or downloaded and ready. */
export const updateWaiting = (status: UpdateStatus) =>
  status.state === "available" || status.state === "ready";

/** The update status, kept current. */
export function useUpdateStatus() {
  const [status, setStatus] = useState<UpdateStatus>(NO_UPDATES);
  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    const stop = listen<UpdateStatus>("update-status", (e) => {
      if (active) setStatus(e.payload);
    });
    // Listening first, so a change in between is not missed.
    void stop.then(() =>
      getUpdateStatus().then(
        (s) => active && setStatus(s),
        () => undefined,
      ),
    );
    return () => {
      active = false;
      void stop.then((unlisten) => unlisten());
    };
  }, []);
  return status;
}

/** One line about updates, for Settings. */
export function updateLine(status: UpdateStatus): string | null {
  const version = status.version ? `Aulo ${status.version}` : "A new version";
  switch (status.state) {
    case "checking":
      return "Checking for updates…";
    case "upToDate":
      return "Aulo is up to date.";
    case "available":
      return status.message
        ? `${version} is available. ${status.message}`
        : `${version} is available.`;
    case "downloading": {
      const percent =
        status.total > 0
          ? ` ${Math.min(99, Math.floor((status.downloaded / status.total) * 100))}%`
          : "";
      return `Downloading ${version}…${percent}`;
    }
    case "ready":
      return `${version} is ready. It installs when you quit Aulo, or restart now.`;
    case "failed":
      return status.message;
    default:
      return null;
  }
}

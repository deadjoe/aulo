import { useCallback, useEffect, useRef, useState } from "react";
import {
  createSong,
  EMPTY_COLLECTIONS,
  listCollections,
  listSongs,
  onCollectionsUpdated,
  onSongUpdated,
  type Collections,
  type Song,
  type SongRequest,
} from "./songs";
import { finishedNotice, onSongsRemoved } from "./settings";

/** Insert or replace one song, keeping the list newest first. */
export function upsert(list: Song[], song: Song): Song[] {
  const index = list.findIndex((s) => s.id === song.id);
  if (index < 0) return [song, ...list];
  if ((list[index].revision ?? 0) > (song.revision ?? 0)) return list;
  const next = [...list];
  next[index] = song;
  return next;
}

/**
 * The stored library plus the updates that arrived while it was loading. Only
 * those updates are newer than the disk; anything kept from an earlier visit
 * is older and is replaced by what was loaded.
 */
export function mergeLoaded(loaded: Song[], arrived: Song[]): Song[] {
  return arrived.reduce(upsert, loaded);
}

/** The person's songs, kept current by the native song service. */
export function useLibrary(
  enabled: boolean,
  onError: (text: string) => void,
  onFinished?: (notice: { title: string; body: string }) => void,
) {
  const [songs, setSongs] = useState<Song[]>([]);
  // The latest list and callback, for event handlers that outlive a render.
  const current = useRef(songs);
  current.current = songs;
  const finished = useRef(onFinished);
  finished.current = onFinished;
  const notified = useRef(new Set<string>());
  const [collections, setCollections] =
    useState<Collections>(EMPTY_COLLECTIONS);
  // Deleted ids are never reused. A delayed snapshot must not resurrect them.
  const removed = useRef(new Set<string>());
  const remove = useCallback((ids: string[]) => {
    for (const id of ids) removed.current.add(id);
    setSongs((list) => list.filter((song) => !removed.current.has(song.id)));
  }, []);
  // Updates received since the current load began, oldest first.
  const arrived = useRef<Song[] | null>(null);
  useEffect(() => {
    if (!enabled) return;
    let active = true;
    let loading = true;
    const received: Song[] = [];
    arrived.current = received;
    // Any update during the initial read supersedes its snapshot.
    let updated = false;
    const stopCollections = onCollectionsUpdated((next) => {
      if (!active) return;
      updated = true;
      setCollections(next);
    });
    listCollections().then(
      (c) => active && !updated && setCollections(c),
      (error) => active && onError(String(error)),
    );
    const stop = onSongUpdated((song) => {
      if (!active || removed.current.has(song.id)) return;
      const notice = finishedNotice(
        current.current.find((s) => s.id === song.id),
        song,
      );
      if (notice && !notified.current.has(song.id)) {
        notified.current.add(song.id);
        finished.current?.(notice);
      }
      if (loading) received.push(song);
      setSongs((list) => upsert(list, song));
    });
    listSongs((message) => active && onError(message)).then(
      (loaded) => {
        if (!active) return;
        loading = false;
        arrived.current = null;
        setSongs(
          mergeLoaded(loaded, received).filter(
            (song) => !removed.current.has(song.id),
          ),
        );
      },
      (error: unknown) => {
        if (!active) return;
        loading = false;
        arrived.current = null;
        onError(
          typeof error === "string"
            ? error
            : "Your songs couldn’t be loaded. Reopen Aulo to try again.",
        );
      },
    );
    const stopRemoved = onSongsRemoved(remove);
    return () => {
      active = false;
      arrived.current = null;
      stopRemoved();
      stop();
      stopCollections();
    };
    // onError is only a notification sink, so it does not restart the subscription.
  }, [enabled, remove]);

  const start = useCallback(
    async (request: SongRequest, workspace: string, retryOf?: string) => {
      const song = await createSong(request, workspace, retryOf);
      if (removed.current.has(song.id)) return song;
      const received = arrived.current;
      if (received && !received.some((s) => s.id === song.id))
        received.push(song);
      setSongs((list) =>
        list.some((s) => s.id === song.id) ? list : [song, ...list],
      );
      return song;
    },
    [],
  );
  return { songs, collections, start, remove };
}

/** A short message that leaves on its own, optionally with one action (Undo, or
 * Show in Finder). */
export type Tone = "done" | "problem";
export interface MessageAction {
  label: string;
  run: () => void;
}

export function useMessage() {
  const [message, setMessage] = useState("");
  const [tone, setTone] = useState<Tone>("done");
  const [action, setAction] = useState<MessageAction | null>(null);
  useEffect(() => {
    if (!message) return;
    const timer = window.setTimeout(
      () => setMessage(""),
      action ? 6000 : tone === "problem" ? 8000 : 4500,
    );
    return () => window.clearTimeout(timer);
  }, [message, action, tone]);
  const notify = useCallback(
    (text: string, run: (() => void) | null = null, label: string = "Undo") => {
      setMessage(text);
      setTone("done");
      setAction(run ? { label, run } : null);
    },
    [],
  );
  /** Shows something that went wrong, with a warning icon. */
  const warn = useCallback((text: string) => {
    setMessage(text);
    setTone("problem");
    setAction(null);
  }, []);
  const dismiss = useCallback(() => setMessage(""), []);
  return {
    message,
    tone,
    action: message ? action : null,
    notify,
    warn,
    dismiss,
  };
}

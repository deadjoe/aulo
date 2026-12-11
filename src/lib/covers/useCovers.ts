/**
 * Covers across the app: the plan of every song's cover, the setting that writes
 * titles on them, saving a cover once a song is finished, and "New cover".
 */
import { createContext, useEffect, useMemo, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { coverPng } from "../cover";
import { displayTitle, saveCover, songFeatures, type Song } from "../songs";
import {
  historyBefore,
  nextCover,
  planCovers,
  type CoverRecipe,
} from "./recipe";
import { canDrawCovers, coverJpeg } from "./render";
import type { LyricsStyle } from "../settings";

export interface Covers {
  /** Every song's cover: the saved one, or the one it will get. */
  recipes: Map<string, CoverRecipe>;
  /** Settings › Song titles on covers. */
  titles: boolean;
  /** Settings › Lyrics in videos: how they look, or null when they are off. */
  lyrics?: LyricsStyle | null;
}

export const CoverContext = createContext<Covers>({
  recipes: new Map(),
  titles: false,
  lyrics: null,
});

/** The cover sizes Aulo saves: the picture, and a small copy for lists. */
export const COVER_SIZE = 1600;
export const THUMB_SIZE = 320;

export function useCoverPlan(songs: Song[]) {
  return useMemo(() => planCovers(songs), [songs]);
}

/** Draw a song's cover with its real sound, and save it. */
async function make(song: Song, recipe: CoverRecipe): Promise<CoverRecipe> {
  const sound = await songFeatures(song.id).catch(() => null);
  const drawn = sound
    ? {
        ...recipe,
        energy: clamp(sound.energy),
        brightness: clamp(sound.brightness),
        tempo: Math.min(300, Math.max(20, sound.tempo)),
      }
    : recipe;
  const image = await coverJpeg(drawn, COVER_SIZE);
  const thumb = await coverJpeg(drawn, THUMB_SIZE);
  if (!image || !thumb)
    throw new Error("Covers can’t be drawn on this computer.");
  return saveCover(song.id, drawn, image, thumb);
}

const clamp = (v: number) => Math.min(1, Math.max(0, v));

const needsCover = (s: Song) =>
  s.state === "completed" && !!s.audioPath && !s.cover;

/**
 * Give every finished song without a saved cover its cover, one at a time: songs
 * that just finished, and songs made before Aulo drew covers this way.
 */
export function useCoverMaker(
  songs: Song[],
  recipes: Map<string, CoverRecipe>,
) {
  const busy = useRef(false);
  const tried = useRef(new Set<string>());
  // Moves on to the next song when one could not be saved (a saved one updates songs).
  const [round, setRound] = useState(0);
  useEffect(() => {
    if (!isTauri() || busy.current) return;
    // Newest first: the song someone just made matters most.
    const next = [...songs]
      .sort((a, b) => b.createdMs - a.createdMs)
      .find((s) => needsCover(s) && !tried.current.has(s.id));
    const recipe = next && recipes.get(next.id);
    if (!next || !recipe) return;
    busy.current = true;
    tried.current.add(next.id);
    let started = false;
    const timer = window.setTimeout(() => {
      started = true;
      if (!canDrawCovers()) {
        // The simple covers stay; nothing to save.
        for (const s of songs) tried.current.add(s.id);
        busy.current = false;
        return;
      }
      void make(next, recipe)
        .catch(() => undefined)
        .finally(() => {
          busy.current = false;
          setRound((r) => r + 1);
        });
    }, 300);
    return () => {
      // A newer list arrived before starting: let the next run pick again.
      if (started) return;
      window.clearTimeout(timer);
      tried.current.delete(next.id);
      busy.current = false;
    };
  }, [songs, recipes, round]);
}

/** Draw and save a different cover for a finished song. */
export async function newCover(
  song: Song,
  songs: Song[],
  recipes: Map<string, CoverRecipe>,
): Promise<CoverRecipe> {
  if (!canDrawCovers())
    throw new Error("New covers can’t be drawn on this computer.");
  const current = recipes.get(song.id);
  if (!current) throw new Error("Unknown song.");
  const next = nextCover(
    song.id,
    song.request.style,
    current,
    historyBefore(song.id, songs, recipes),
  );
  return make(song, next);
}

/**
 * The cover to write into a downloaded or shared file, or null to let Aulo use the
 * saved picture as it is. With titles on, the title is written onto a fresh drawing.
 */
export async function coverForFile(
  song: Song,
  covers: Covers,
): Promise<number[] | null> {
  const recipe = covers.recipes.get(song.id);
  if (!covers.titles && song.cover?.rev) return null;
  const bytes = recipe
    ? await coverJpeg(
        recipe,
        COVER_SIZE,
        covers.titles ? displayTitle(song.request) : undefined,
      )
    : null;
  if (bytes) return Array.from(bytes);
  // No graphics for the new covers: the simple vector cover still goes in.
  return coverPng(song.id, song.request.style).catch(() => null);
}

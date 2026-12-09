import { useEffect, useRef, useState } from "react";
import type { CoverRecipe } from "../lib/covers/recipe";
import { drawCover, STILL_TIME } from "../lib/covers/render";
import { momentAt } from "../lib/covers/video";
import { nowPlaying } from "../lib/nowPlaying";
import { songMotion } from "../lib/songs";

/** Frames per second of the song's motion, as the native side measures it. */
const MOTION_FPS = 30;
/** How fast the picture drifts while the song isn't playing (1 = video speed). */
export const IDLE_SPEED = 0.35;
/** The drawing is only as sharp as a Retina screen needs. */
const MAX_SCALE = 2;

const motions = new Map<string, Promise<Float32Array | null>>();

function motionOf(id: string) {
  let made = motions.get(id);
  if (!made) {
    made = songMotion(id).catch(() => null);
    if (motions.size > 20) motions.clear();
    motions.set(id, made);
  }
  return made;
}

/** Leave the picture still for people who ask their computer for less motion. */
const stillPlease = () =>
  typeof matchMedia === "function" &&
  matchMedia("(prefers-reduced-motion: reduce)").matches;

/**
 * The cover on the song page, moving: it drifts slowly on its own and, while its
 * song plays, breathes with the song's loudness and lands on its beats, as in the
 * song's video. It starts from the still cover's moment, so it fades in on top of
 * the saved picture without a jump.
 */
export default function LiveCover({
  recipe,
  songId,
  live,
}: {
  recipe: CoverRecipe;
  songId: string;
  /** Whether the song can play (and so has motion to follow). */
  live: boolean;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [motion, setMotion] = useState<Float32Array | null>(null);
  const [shown, setShown] = useState(false);

  useEffect(() => {
    setMotion(null);
    if (!live) return;
    let gone = false;
    void motionOf(songId).then((m) => {
      if (!gone) setMotion(m);
    });
    return () => {
      gone = true;
    };
  }, [songId, live]);

  useEffect(() => {
    const element = canvas.current;
    const context = element?.getContext("2d");
    if (!element || !context || stillPlease()) return;
    let frame = 0;
    let last = performance.now();
    let drawnAt = 0;
    let time = STILL_TIME;
    let energy = recipe.energy;
    let pulse = 0;
    const tick = (now: number) => {
      frame = requestAnimationFrame(tick);
      if (now - drawnAt < 1000 / 31) return;
      const step = Math.min(0.1, (now - last) / 1000);
      last = now;
      drawnAt = now;
      const player = nowPlaying();
      const playing =
        !!motion && !!player && player.playing && player.id === songId;
      let aimEnergy = recipe.energy;
      let aimPulse = 0;
      if (playing && motion && player) {
        const at = Math.floor(player.time * MOTION_FPS);
        const moment = momentAt(recipe, motion, at, MOTION_FPS);
        aimEnergy = moment.energy;
        aimPulse = moment.pulse;
      }
      time += step * (playing ? 1 : IDLE_SPEED);
      energy += (aimEnergy - energy) * 0.25;
      pulse = playing ? aimPulse : pulse * 0.9;
      const scale = Math.min(MAX_SCALE, window.devicePixelRatio || 1);
      const size = Math.round(element.clientWidth * scale);
      if (!size) return;
      if (element.width !== size) {
        element.width = size;
        element.height = size;
      }
      const drawn = drawCover(recipe, size, size, { time, energy, pulse });
      if (!drawn) {
        cancelAnimationFrame(frame);
        return;
      }
      context.drawImage(drawn, 0, 0);
      setShown(true);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [recipe, songId, motion]);

  return (
    <canvas
      ref={canvas}
      className={shown ? "cover-live shown" : "cover-live"}
      aria-hidden="true"
    />
  );
}

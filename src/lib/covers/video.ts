/**
 * Song videos: the song's cover, moving with its sound, saved as an MP4 to share.
 *
 * The picture is drawn here with WebGL and compressed with the computer's own H.264
 * encoder (WebCodecs, the same one video calls use). Aulo's native side compresses
 * the sound with the system's AAC encoder and writes the MP4. Nothing needs a
 * permission or a download.
 */
import { invoke } from "@tauri-apps/api/core";
import type { CoverRecipe } from "./recipe";
import type { LyricsStyle } from "../settings";
import { drawLyrics, drawLyricsScrim, type LyricLine } from "./lyrics";
import {
  coverPixels,
  drawTitle,
  STILL_TIME,
  titleFontReady,
  canDrawCovers,
} from "./render";

export type VideoShape = "vertical" | "square" | "wide";

export const VIDEO_SHAPES: {
  id: VideoShape;
  label: string;
  note: string;
  width: number;
  height: number;
}[] = [
  {
    id: "vertical",
    label: "Vertical",
    note: "9:16 for Stories, Reels, TikTok and Shorts",
    width: 1080,
    height: 1920,
  },
  {
    id: "square",
    label: "Square",
    note: "1:1 for feeds",
    width: 1080,
    height: 1080,
  },
  {
    id: "wide",
    label: "Wide",
    note: "16:9 for YouTube and big screens",
    width: 1920,
    height: 1080,
  },
];

/** H.264 profiles to try, best first: High, Main, then Baseline, all at level 4.2. */
const CODECS = ["avc1.64002a", "avc1.4d002a", "avc1.42002a"];
/** A key frame every two seconds, so players can jump around the song quickly. */
const KEY_EVERY_SECONDS = 2;
/** Frames sent to Aulo's native side together, about a second of video. */
const BATCH_BYTES = 1 << 20;
const ACCENT = "#f2b89c";
const UI_FONT = `"Figtree Variable", "PingFang SC", "Microsoft YaHei", sans-serif`;

export interface VideoStart {
  job: string;
  fps: number;
  frames: number;
  /** [energy, pulse] for each frame, 0..1. */
  motion: number[];
}

/** How the frames leave this page. Tests replace it; the app talks to Aulo's native side. */
export interface VideoTransport {
  start(width: number, height: number): Promise<VideoStart | null>;
  send(job: string, batch: Uint8Array): Promise<void>;
  finish(job: string, avcc: Uint8Array): Promise<string>;
  cancel(job: string): Promise<void>;
}

export function tauriTransport(id: string, name: string): VideoTransport {
  return {
    start: (width, height) =>
      invoke<VideoStart | null>("start_video", { id, name, width, height }),
    // Raw bytes, with the job's id (36 characters) in front.
    send: (job, batch) => {
      const body = new Uint8Array(job.length + batch.length);
      body.set(new TextEncoder().encode(job));
      body.set(batch, job.length);
      return invoke<void>("video_frames", body);
    },
    finish: (job, avcc) =>
      invoke<string>("finish_video", { job, avcc: Array.from(avcc) }),
    cancel: (job) => invoke<void>("cancel_video", { job }),
  };
}

/** The bitrate for a size: about 6 Mb/s at 1080 × 1920, generous for moving colour. */
export const bitrateFor = (width: number, height: number) =>
  Math.round(width * height * 30 * 0.1);

function encoderConfig(codec: string, width: number, height: number) {
  return {
    codec,
    width,
    height,
    bitrate: bitrateFor(width, height),
    framerate: 30,
    latencyMode: "quality" as const,
    avc: { format: "avc" as const },
  };
}

/** The first H.264 setup this computer can encode, or null. */
export async function videoConfig(
  width: number,
  height: number,
): Promise<VideoEncoderConfig | null> {
  if (typeof VideoEncoder === "undefined" || !canDrawCovers()) return null;
  for (const codec of CODECS) {
    const config = encoderConfig(codec, width, height);
    try {
      const { supported } = await VideoEncoder.isConfigSupported(config);
      if (supported) return config;
    } catch {
      /* try the next profile */
    }
  }
  return null;
}

/**
 * One frame's drawing: time moves on from the still cover, the song's loudness
 * nudges the scene's energy and beats land as pulses, both held to a gentle range
 * so the cover stays recognisable.
 */
export function momentAt(
  recipe: CoverRecipe,
  motion: ArrayLike<number>,
  frame: number,
  fps: number,
) {
  const energy = motion[frame * 2] ?? 0;
  const pulse = motion[frame * 2 + 1] ?? 0;
  return {
    time: STILL_TIME + frame / fps,
    energy: Math.min(1, recipe.energy * 0.75 + energy * 0.25),
    pulse: pulse * (0.45 + 0.55 * recipe.energy),
  };
}

/** Pack compressed frames for the native side: size, frame number, key flag, bytes. */
export function packFrames(
  frames: { frame: number; key: boolean; data: Uint8Array }[],
): Uint8Array {
  const total = frames.reduce((n, f) => n + 9 + f.data.length, 0);
  const out = new Uint8Array(total);
  const view = new DataView(out.buffer);
  let at = 0;
  for (const f of frames) {
    view.setUint32(at, f.data.length, true);
    view.setUint32(at + 4, f.frame, true);
    out[at + 8] = f.key ? 1 : 0;
    out.set(f.data, at + 9);
    at += 9 + f.data.length;
  }
  return out;
}

/** The parts of the picture that never move: title and "Made with Aulo", and, for a
 * video with lyrics, the soft shade that keeps them readable. */
export function drawOverlay(
  context: CanvasRenderingContext2D,
  width: number,
  height: number,
  title: string | null,
  shaded = false,
) {
  const short = Math.min(width, height);
  const bottom = height - height * 0.09;
  if (shaded) drawLyricsScrim(context, width, height);
  if (title) drawTitle(context, title, width, height, 0.09);
  const size = Math.round(short * 0.024);
  context.save();
  context.font = `500 ${size}px ${UI_FONT}`;
  context.letterSpacing = `${(size * 0.04).toFixed(1)}px`;
  context.textBaseline = "alphabetic";
  context.textAlign = "right";
  context.globalAlpha = 0.78;
  context.fillStyle = "#ffffff";
  context.shadowColor = "rgba(0,0,0,0.35)";
  context.shadowBlur = size * 0.8;
  const label = "Made with Aulo";
  const right = width - width * 0.06;
  context.fillText(label, right, bottom);
  const dot = size * 0.38;
  const textWidth = context.measureText(label).width;
  context.fillStyle = ACCENT;
  context.beginPath();
  context.arc(
    right - textWidth - size * 0.55 - dot,
    bottom - size * 0.34,
    dot,
    0,
    Math.PI * 2,
  );
  context.fill();
  context.restore();
}

/** The thin line along the bottom that shows how far the song has played. */
export function drawProgress(
  context: CanvasRenderingContext2D,
  width: number,
  height: number,
  share: number,
) {
  const left = width * 0.06;
  const span = width - left * 2;
  const thick = Math.max(2, Math.round(Math.min(width, height) * 0.004));
  const top = height - height * 0.032 - thick;
  context.save();
  context.fillStyle = "rgba(255,255,255,0.22)";
  context.fillRect(left, top, span, thick);
  context.fillStyle = "rgba(255,255,255,0.85)";
  context.fillRect(left, top, span * Math.max(0, Math.min(1, share)), thick);
  context.restore();
}

export class VideoCancelled extends Error {
  constructor() {
    super("cancelled");
  }
}

/**
 * Make a song's video. Answers the folder it was saved in, or null when the person
 * cancelled the save window. Throws VideoCancelled when `signal` stops it.
 */
export async function makeVideo({
  recipe,
  shape,
  title,
  transport,
  lyrics,
  onStage,
  onProgress,
  signal,
}: {
  recipe: CoverRecipe;
  shape: VideoShape;
  /** Written on the video when the person has titles on. */
  title: string | null;
  transport: VideoTransport;
  /** The song's timed lyrics, fetched once the save window has been answered, and how
   * they look. Without it the video has no lyrics. */
  lyrics?: {
    load: (job: string) => Promise<LyricLine[]>;
    style: LyricsStyle;
  } | null;
  /** Saving starts when the native writer takes ownership of the job. */
  onStage?: (stage: "lyrics" | "video" | "saving") => void;
  onProgress?: (share: number) => void;
  signal?: AbortSignal;
}): Promise<string | null> {
  const { width, height } = VIDEO_SHAPES.find((s) => s.id === shape)!;
  const config = await videoConfig(width, height);
  if (!config) throw new Error("Videos can’t be made on this computer.");
  await titleFontReady();
  try {
    await document.fonts?.load(`500 40px ${UI_FONT}`);
    if (lyrics) await document.fonts?.load(`650 40px ${UI_FONT}`);
  } catch {
    /* the fallback face is fine */
  }
  const start = await transport.start(width, height);
  if (!start) return null;
  const { job, fps, frames, motion } = start;
  try {
    let lines: LyricLine[] = [];
    if (lyrics) {
      onStage?.("lyrics");
      if (signal?.aborted) throw new VideoCancelled();
      let abort: (() => void) | undefined;
      try {
        const cancelled = new Promise<never>((_, reject) => {
          abort = () => reject(new VideoCancelled());
          signal?.addEventListener("abort", abort, { once: true });
        });
        lines = await Promise.race([lyrics.load(job), cancelled]);
      } finally {
        if (abort) signal?.removeEventListener("abort", abort);
      }
      if (signal?.aborted) throw new VideoCancelled();
    }
    if (signal?.aborted) throw new VideoCancelled();
    onStage?.("video");

    const overlay = document.createElement("canvas");
    overlay.width = width;
    overlay.height = height;
    const overlayContext = overlay.getContext("2d");
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext("2d", { alpha: false });
    if (!overlayContext || !context) throw new Error("No drawing surface.");
    drawOverlay(overlayContext, width, height, title, lines.length > 0);
    const picture = context.createImageData(width, height);

    let failure: unknown = null;
    let avcc: Uint8Array | null = null;
    let pending: { frame: number; key: boolean; data: Uint8Array }[] = [];
    let pendingBytes = 0;
    let sending: Promise<void> = Promise.resolve();
    const flushBatch = () => {
      if (!pending.length) return;
      const batch = packFrames(pending);
      pending = [];
      pendingBytes = 0;
      // Batches go one after another, in order.
      sending = sending.then(() => transport.send(job, batch));
      sending.catch((e: unknown) => {
        failure ??= e;
      });
    };
    const encoder = new VideoEncoder({
      output: (chunk, metadata) => {
        const description = metadata?.decoderConfig?.description;
        if (description && !avcc)
          avcc = ArrayBuffer.isView(description)
            ? new Uint8Array(
                description.buffer,
                description.byteOffset,
                description.byteLength,
              ).slice()
            : new Uint8Array(description).slice();
        const data = new Uint8Array(chunk.byteLength);
        chunk.copyTo(data);
        pending.push({
          frame: Math.round((chunk.timestamp * fps) / 1e6),
          key: chunk.type === "key",
          data,
        });
        pendingBytes += data.length;
        if (pendingBytes >= BATCH_BYTES) flushBatch();
      },
      error: (e) => {
        failure ??= e;
      },
    });
    try {
      encoder.configure(config);
      let shown = -1;
      for (let i = 0; i < frames; i++) {
        if (signal?.aborted) throw new VideoCancelled();
        if (failure) throw failure;
        if (!coverPixels(recipe, picture, momentAt(recipe, motion, i, fps)))
          throw new Error("The video could not be drawn.");
        context.putImageData(picture, 0, 0);
        context.drawImage(overlay, 0, 0);
        if (lines.length)
          drawLyrics(
            context,
            width,
            height,
            lines,
            i / fps,
            lyrics!.style,
            title !== null,
          );
        drawProgress(context, width, height, i / Math.max(1, frames - 1));
        const frame = new VideoFrame(canvas, {
          timestamp: Math.round((i * 1e6) / fps),
          duration: Math.round(1e6 / fps),
        });
        try {
          encoder.encode(frame, {
            keyFrame: i % (fps * KEY_EVERY_SECONDS) === 0,
          });
        } finally {
          frame.close();
        }
        // Let the encoder keep up, and let the window breathe.
        while (encoder.encodeQueueSize > 6) {
          if (signal?.aborted) throw new VideoCancelled();
          if (failure) throw failure;
          await new Promise((resolve) => setTimeout(resolve, 4));
        }
        if (i % 15 === 0)
          await new Promise((resolve) => setTimeout(resolve, 0));
        const share = Math.floor(((i + 1) / frames) * 100);
        if (share !== shown) {
          shown = share;
          onProgress?.((i + 1) / frames);
        }
      }
      if (signal?.aborted) throw new VideoCancelled();
      await encoder.flush();
      if (signal?.aborted) throw new VideoCancelled();
      if (failure) throw failure;
      flushBatch();
      await sending;
      if (signal?.aborted) throw new VideoCancelled();
      if (failure) throw failure;
      if (!avcc) throw new Error("The video encoder gave no description.");
    } finally {
      if (encoder.state !== "closed") encoder.close();
    }
    if (signal?.aborted) throw new VideoCancelled();
    onStage?.("saving");
    return await transport.finish(job, avcc);
  } catch (e) {
    await transport.cancel(job).catch(() => undefined);
    throw e;
  }
}

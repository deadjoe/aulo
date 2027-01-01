/**
 * Lyrics in song videos: the line being sung, drawn over the moving cover.
 *
 * The times come from Aulo's engine (`song_lyrics`), which lines up the lyrics the
 * person wrote with the singing. Four looks, chosen in Settings: Focus (the default),
 * Sweep, Roll and Caption. All use Aulo's UI face, white with a soft shadow, and stay
 * clear of the title, "Made with Aulo" and the progress line.
 */
import { Channel, invoke } from "@tauri-apps/api/core";
import type { LyricsStyle } from "../settings";

export interface LyricLine {
  text: string;
  /** Seconds from the start of the song. */
  start: number;
  end: number;
}

export const LYRICS_STYLES: { id: LyricsStyle; label: string; note: string }[] =
  [
    {
      id: "focus",
      label: "Focus",
      note: "The line being sung, large in the middle, with the next one waiting below.",
    },
    {
      id: "sweep",
      label: "Sweep",
      note: "Each line lights up from left to right as it is sung.",
    },
    {
      id: "roll",
      label: "Roll",
      note: "Three lines that scroll up gently, like a lyrics page.",
    },
    {
      id: "caption",
      label: "Caption",
      note: "One small line near the bottom, like film subtitles.",
    },
  ];

const UI_FONT = `"Figtree Variable", "PingFang SC", "Microsoft YaHei", sans-serif`;
/** A line appears this long before it is sung. */
const LEAD = 0.25;
/** After a gap longer than this, a sung line fades out instead of waiting. */
const LONG_GAP = 3;
/** The next line shows below this long before it is sung (Focus and Sweep). */
const NEXT_AHEAD = 2.5;

/** Null means the engine is occupied and no work has been queued. */
export const songLyrics = (
  id: string,
  job: string,
  wait: boolean,
  onStart: () => void,
) =>
  invoke<LyricLine[] | null>("song_lyrics", {
    id,
    job,
    wait,
    started: new Channel<boolean>(onStart),
  });

export interface Cue {
  /** The line on screen, or -1 for none. */
  index: number;
  /** How visible it is, 0..1, as it fades in and out. */
  alpha: number;
  /** How visible the next line's preview is, 0..1. */
  next: number;
  /** 0..1 over the moment the line arrives. */
  arrival: number;
}

/** Which line is on screen at `time`, and how visible. */
export function cueAt(lines: readonly LyricLine[], time: number): Cue {
  let index = -1;
  for (let k = 0; k < lines.length; k++) {
    if (lines[k].start - LEAD <= time) index = k;
    else break;
  }
  if (index < 0) return { index, alpha: 0, next: 0, arrival: 0 };
  const line = lines[index];
  const following = lines[index + 1];
  const nextStart = following ? following.start : Infinity;
  // In a long instrumental gap the line leaves after it was sung.
  const hold =
    nextStart - line.end > LONG_GAP ? line.end + 1.2 : nextStart - LEAD;
  const shown = time - (line.start - LEAD);
  const fadeIn = Math.min(1, shown / 0.3);
  const fadeOut = time > hold ? Math.max(0, 1 - (time - hold) / 0.4) : 1;
  const ahead = following ? following.start - time : Infinity;
  return {
    index,
    alpha: Math.max(0, Math.min(fadeIn, fadeOut)),
    next:
      ahead < NEXT_AHEAD
        ? Math.max(0, Math.min(1, (NEXT_AHEAD - ahead) / 0.4))
        : 0,
    arrival: Math.max(0, Math.min(1, shown / 0.4)),
  };
}

const CJK = /[぀-ヿ㐀-鿿가-힯]/;

/** Break `text` into lines no wider than `room`; CJK text may break between characters. */
export function wrap(
  context: CanvasRenderingContext2D,
  text: string,
  room: number,
): string[] {
  const pieces = CJK.test(text)
    ? Array.from(text.matchAll(/[A-Za-z0-9'’]+|\s+|./gu), (m) => m[0])
    : text.split(/(\s+)/);
  const rows: string[] = [];
  let row = "";
  for (const piece of pieces) {
    const next = row + piece;
    if (context.measureText(next).width > room && row.trim()) {
      rows.push(row.trim());
      row = piece.trimStart();
    } else row = next;
  }
  if (row.trim()) rows.push(row.trim());
  return rows;
}

/**
 * Where the sung line sits: in the lower part of the picture, where a lyrics page or a
 * subtitle would be, and still clear of the title and "Made with Aulo" at the bottom.
 * A tall video has more room below the middle than a square or wide one.
 */
export function lyricsCentre(width: number, height: number): number {
  return height * (height > width * 1.2 ? 0.75 : 0.66);
}

/**
 * The lowest the lyrics may reach: above a title of up to two lines (see drawTitle in
 * render.ts, last line at 91% of the height), or above "Made with Aulo" when untitled.
 */
export function lyricsFloor(
  width: number,
  height: number,
  titled: boolean,
): number {
  return height * 0.91 - Math.min(width, height) * (titled ? 0.13 : 0.06);
}

/** A soft dark wash over the lower part of the picture, so white lyrics stay readable. */
export function drawLyricsScrim(
  context: CanvasRenderingContext2D,
  width: number,
  height: number,
) {
  const shade = context.createLinearGradient(0, height * 0.35, 0, height);
  shade.addColorStop(0, "rgba(0,0,0,0)");
  shade.addColorStop(1, "rgba(0,0,0,0.5)");
  context.save();
  context.fillStyle = shade;
  context.fillRect(0, 0, width, height);
  context.restore();
}

function shadow(context: CanvasRenderingContext2D, size: number) {
  context.shadowColor = "rgba(0,0,0,0.45)";
  context.shadowBlur = size * 0.6;
  context.shadowOffsetY = size * 0.04;
}

/** The lyrics at `time`, in `style`. `titled` keeps Caption clear of the song title. */
export function drawLyrics(
  context: CanvasRenderingContext2D,
  width: number,
  height: number,
  lines: readonly LyricLine[],
  time: number,
  style: LyricsStyle,
  titled = false,
) {
  const cue = cueAt(lines, time);
  if (cue.index < 0 || (cue.alpha <= 0 && cue.next <= 0)) return;
  const short = Math.min(width, height);
  const wide = width > height;
  const room = width * (wide ? 0.66 : 0.84);
  const middle = width / 2;
  const line = lines[cue.index];
  const following = lines[cue.index + 1];
  context.save();
  context.textAlign = "center";
  context.textBaseline = "middle";
  context.fillStyle = "#ffffff";
  if (style === "focus" || style === "sweep") {
    const size = Math.round(short * (wide ? 0.05 : 0.056));
    context.font = `650 ${size}px ${UI_FONT}`;
    const rows = wrap(context, line.text, room).slice(0, 3);
    const lead = size * 1.22;
    const small = Math.round(size * 0.62);
    context.font = `500 ${small}px ${UI_FONT}`;
    const coming = following
      ? wrap(context, following.text, room).slice(0, 2)
      : [];
    context.font = `650 ${size}px ${UI_FONT}`;
    // Centred on lyricsCentre, lifted only as far as a long line needs to stay clear
    // of the title. The next line counts even before it fades in, so nothing jumps.
    const reach =
      (rows.length - 1) * lead +
      (coming.length
        ? size * 1.15 + (coming.length - 1) * small * 1.25 + small * 0.6
        : size * 0.6);
    const rest = Math.min(
      lyricsCentre(width, height) - ((rows.length - 1) * lead) / 2,
      lyricsFloor(width, height, titled) - reach,
    );
    const rise = (1 - cue.arrival) * size * 0.5;
    const top = rest + rise;
    shadow(context, size);
    if (style === "focus") {
      context.globalAlpha = cue.alpha;
      rows.forEach((row, k) => context.fillText(row, middle, top + k * lead));
    } else {
      // Lit from left to right at an even pace over the time the line is sung.
      const share = Math.max(
        0,
        Math.min(1, (time - line.start) / Math.max(0.6, line.end - line.start)),
      );
      const widths = rows.map((row) => context.measureText(row).width);
      let lit = share * widths.reduce((a, b) => a + b, 0);
      rows.forEach((row, k) => {
        const y = top + k * lead;
        const left = middle - widths[k] / 2;
        context.globalAlpha = cue.alpha * 0.42;
        context.fillText(row, middle, y);
        const part = Math.max(0, Math.min(widths[k], lit));
        lit -= widths[k];
        if (part <= 0) return;
        context.save();
        context.beginPath();
        context.rect(left - size, y - lead, part + size, lead * 2);
        context.clip();
        context.globalAlpha = cue.alpha;
        context.fillText(row, middle, y);
        context.restore();
      });
    }
    if (coming.length && cue.next > 0) {
      context.font = `500 ${small}px ${UI_FONT}`;
      context.globalAlpha = 0.5 * cue.next;
      coming.forEach((row, k) =>
        context.fillText(
          row,
          middle,
          top + (rows.length - 1) * lead + size * 1.15 + k * small * 1.25,
        ),
      );
    }
  } else if (style === "roll") {
    const size = Math.round(short * (wide ? 0.042 : 0.046));
    const step = size * 1.9;
    const base = Math.min(
      lyricsCentre(width, height),
      lyricsFloor(width, height, titled) - step - size * 0.6,
    );
    const ease = 1 - Math.pow(1 - cue.arrival, 3);
    const left = wide ? width * 0.17 : width * 0.08;
    context.textAlign = "left";
    shadow(context, size);
    for (let d = -1; d <= 1; d++) {
      const shown = lines[cue.index + d];
      if (!shown) continue;
      const current = d === 0;
      context.font = `${current ? 650 : 500} ${current ? size : Math.round(size * 0.8)}px ${UI_FONT}`;
      const rows = wrap(context, shown.text, width - left * 2);
      const text = rows[0] + (rows.length > 1 ? " …" : "");
      // The whole block leaves together when the singing pauses.
      context.globalAlpha =
        (current ? 1 : 0.38) * cue.alpha * (d === -1 ? ease * 0.9 + 0.1 : 1);
      context.fillText(text, left, base + (d - (1 - ease)) * step);
    }
  } else {
    const size = Math.round(short * 0.034);
    context.font = `500 ${size}px ${UI_FONT}`;
    const base = height * 0.8 - (titled ? short * 0.1 : 0);
    shadow(context, size);
    context.globalAlpha = cue.alpha;
    wrap(context, line.text, width * 0.82)
      .slice(0, 2)
      .forEach((row, k) =>
        context.fillText(row, middle, base + k * size * 1.3),
      );
  }
  context.restore();
}

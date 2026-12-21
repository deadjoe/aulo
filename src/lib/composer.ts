import type { SongRequest } from "./songs";

export const STYLE_IDEAS = [
  "dreamy indie pop",
  "warm piano",
  "lo-fi hip hop",
  "cinematic strings",
  "acoustic folk",
  "city pop",
  "synthwave",
  "soulful r&b",
  "bossa nova",
  "upbeat funk",
  "ambient pads",
  "gritty garage rock",
  "jazz trio",
  "anthemic rock",
  "chillwave",
  "afrobeat groove",
  "bedroom pop",
  "orchestral ballad",
  "dark techno",
  "country road trip",
  "gospel choir",
  "trip hop",
  "j-pop sparkle",
  "flamenco guitar",
  "reggae sunshine",
  "slow-burning blues",
  "glitchy electronica",
  "punchy drum and bass",
];

/** A stable, varied handful of ideas that skips what the style already says. */
export function styleIdeas(round: number, style: string, count = 6): string[] {
  const used = style.toLowerCase();
  const fresh = STYLE_IDEAS.filter((idea) => !used.includes(idea));
  const offset = (round * count) % Math.max(fresh.length, 1);
  return [...fresh.slice(offset), ...fresh.slice(0, offset)].slice(0, count);
}

export function addStyle(style: string, idea: string): string {
  const trimmed = style.trim().replace(/,\s*$/, "");
  return trimmed ? `${trimmed}, ${idea}` : idea;
}

export const SECTIONS = [
  "Verse",
  "Pre-Chorus",
  "Chorus",
  "Bridge",
  "Solo",
  "Outro",
] as const;
/** A rough time for lyrics: sung lines take about 4.5 s each, with breaks between parts.
 * Aulo's song service estimates the same way (songs.rs, estimated_seconds). */
export function estimatedSeconds(lyrics: string): number {
  const lines = lyrics.split("\n").map((l) => l.trim());
  const sung = lines.filter((l) => l && !l.startsWith("[")).length;
  const parts = lines.filter((l) => l.startsWith("[")).length;
  return sung * 4.5 + parts * 6;
}

/**
 * A note when lyrics may run past what this computer can make in one song: the music
 * engine stops at its limit, so a song would end early. Null when there is no worry.
 */
export function lengthNote(lyrics: string, maxSeconds: number | undefined) {
  if (!maxSeconds || estimatedSeconds(lyrics) < maxSeconds * 0.9) return null;
  const minutes = Math.round(maxSeconds / 60);
  return `Songs can be up to about ${minutes} minutes on this computer. These lyrics may be cut off at the end.`;
}

/** The longest style and lyrics one song takes, as Aulo's engine counts them. */
export const MAX_STYLE_CHARS = 1000;
export const MAX_LYRICS_CHARS = 16000;

/** Characters as Aulo's engine counts them, so an emoji is one, not two. */
const characters = (text: string) => [...text].length;

/** What to shorten before this song can start, or null when it fits. */
export function tooLong(request: SongRequest): string | null {
  const style = characters(request.style);
  if (style > MAX_STYLE_CHARS)
    return `Shorten the style description to ${MAX_STYLE_CHARS.toLocaleString("en-US")} characters (now ${style.toLocaleString("en-US")}).`;
  if (!request.instrumental && characters(request.lyrics) > MAX_LYRICS_CHARS)
    return `Shorten the lyrics to ${MAX_LYRICS_CHARS.toLocaleString("en-US")} characters.`;
  return null;
}

export function addSection(lyrics: string, section: string): string {
  const tag = `[${section}]\n`;
  if (!lyrics.trim()) return tag;
  return `${lyrics.replace(/\s+$/, "")}\n\n${tag}`;
}

export const EMPTY_REQUEST: SongRequest = {
  title: "",
  style: "",
  lyrics: "",
  instrumental: false,
  vocal: "auto",
  weirdness: 50,
  styleInfluence: 50,
};

/** Simple shows the description, Instrumental and the lyrics; Advanced shows every choice. */
export type Mode = "simple" | "advanced";
const MODE_KEY = "aulo.mode.v1";

export function loadMode(): Mode {
  try {
    return localStorage.getItem(MODE_KEY) === "advanced"
      ? "advanced"
      : "simple";
  } catch {
    return "simple";
  }
}
export function saveMode(mode: Mode) {
  try {
    localStorage.setItem(MODE_KEY, mode);
  } catch {
    /* Mode memory is a convenience. */
  }
}

/** The voice and levels of a song nobody adjusted. Simple mode doesn't show them. */
function usualSound(): Pick<
  SongRequest,
  "vocal" | "weirdness" | "styleInfluence"
> {
  const { vocal, weirdness, styleInfluence } = EMPTY_REQUEST;
  return { vocal, weirdness, styleInfluence };
}

/**
 * What Create sends. Simple mode never applies a voice or level the person can't see:
 * it uses the usual ones, and what was set in Advanced waits there.
 */
export function requestFor(mode: Mode, request: SongRequest): SongRequest {
  return mode === "simple" ? { ...request, ...usualSound() } : request;
}

/** Whether a song was made with choices that only Advanced shows. */
export function needsAdvanced(request: SongRequest): boolean {
  const usual = usualSound();
  return (
    request.vocal !== usual.vocal ||
    request.weirdness !== usual.weirdness ||
    request.styleInfluence !== usual.styleInfluence
  );
}

const KEY = "aulo.composer.v1";
export function loadComposer(): SongRequest {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(KEY) ?? "null");
    if (!value || typeof value !== "object") return EMPTY_REQUEST;
    const v = value as Record<string, unknown>;
    const text = (k: string) =>
      typeof v[k] === "string" ? (v[k] as string) : "";
    const level = (k: string) =>
      typeof v[k] === "number" && v[k] >= 0 && v[k] <= 100
        ? (v[k] as number)
        : 50;
    return {
      title: text("title"),
      style: text("style"),
      lyrics: text("lyrics"),
      instrumental: v.instrumental === true,
      vocal: v.vocal === "female" || v.vocal === "male" ? v.vocal : "auto",
      weirdness: level("weirdness"),
      styleInfluence: level("styleInfluence"),
    };
  } catch {
    return EMPTY_REQUEST;
  }
}
export function saveComposer(request: SongRequest) {
  try {
    localStorage.setItem(KEY, JSON.stringify(request));
  } catch {
    /* The composer still works without remembering unsent text. */
  }
}

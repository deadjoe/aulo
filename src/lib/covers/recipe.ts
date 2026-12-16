/**
 * What a song's cover is made of: its "recipe". A recipe names a style, a variant,
 * a palette and a seed, plus what the audio sounded like. Aulo saves each finished
 * song's recipe and picture, so a cover never changes by itself, even when the
 * drawings improve in a later version.
 *
 * New songs favour styles, variants and palettes the last few songs did not use, so
 * someone who makes ten lo-fi songs in a row still gets ten different covers.
 */
import { PALETTES, type Mood } from "./palettes";

/** Saved pictures are named by revision; mirrors src-tauri/src/covers.rs. */
export const coverName = (rev: number, small: boolean) =>
  small ? `cover-${rev}-sm.jpg` : `cover-${rev}.jpg`;

/** Bump when a drawing changes, so saved covers can tell which drawing made them. */
export const COVER_VERSION = 1;

export interface CoverRecipe {
  version: number;
  style: string;
  variant: number;
  palette: string;
  /** Varies everything the style leaves open: layout, shapes, details. */
  seed: number;
  /** 0..1, from the finished audio; 0.5 until it is known. */
  energy: number;
  brightness: number;
  /** Beats per minute, for motion. */
  tempo: number;
  /** Which saved picture is current; 0 while none is saved. */
  rev: number;
}

export interface CoverStyle {
  id: string;
  name: string;
  variants: number;
  /** Styles led by colour look muddy in near-grey palettes. */
  vivid: boolean;
}

export const STYLES: CoverStyle[] = [
  { id: "aura", name: "Aura", variants: 2, vivid: true },
  { id: "chrome", name: "Chrome", variants: 1, vivid: true },
  { id: "horizon", name: "Horizon", variants: 3, vivid: false },
  { id: "halo", name: "Halo", variants: 2, vivid: false },
  { id: "riso", name: "Riso", variants: 3, vivid: false },
  { id: "prism", name: "Prism", variants: 3, vivid: true },
  { id: "ink", name: "Ink", variants: 1, vivid: false },
  { id: "aurora", name: "Aurora", variants: 1, vivid: true },
  { id: "bokeh", name: "Bokeh", variants: 2, vivid: true },
  { id: "dunes", name: "Dunes", variants: 1, vivid: false },
  { id: "contour", name: "Contour", variants: 2, vivid: false },
  { id: "papercut", name: "Paper cut", variants: 1, vivid: false },
];

const STYLE = new Map(STYLES.map((s) => [s.id, s]));
const ALL = STYLES.map((s) => s.id);
const ALL_MOODS: Mood[] = ["warm", "cool", "fresh", "bold", "moody", "bright"];

/**
 * Which styles and moods suit a song, from the words of its style. The first match
 * wins, so more specific families come before broad words like "pop". Words are
 * matched whole: "emotional" is not "emo", "velocity" is not "city".
 */
const GENRES: [RegExp, string[], Mood[]][] = [
  [
    /\b(guzheng|erhu|pipa|chinese|guofeng|oriental|zen)\b|古风|国风|中国风|民乐/,
    ["ink", "horizon", "papercut"],
    ["warm", "moody", "fresh"],
  ],
  [
    /\b(hip ?hop|rap|trap|drill|boom ?bap|grime)\b/,
    ["riso", "bokeh", "contour"],
    ["bold", "moody"],
  ],
  [
    /\b(lo-?fi|chill\w*|ambient|dream\w*|bedroom|new age|downtempo)\b/,
    ["aura", "contour", "bokeh"],
    ["cool", "moody"],
  ],
  [
    /\b(synthwave|retrowave|outrun|vaporwave)\b/,
    ["horizon", "bokeh", "chrome"],
    ["bold", "warm"],
  ],
  [
    /\b(techno|electro\w*|edm|trance|cyber\w*|hyperpop|dubstep|idm|glitch|drum and bass|dnb)\b/,
    ["chrome", "contour", "prism"],
    ["bold", "cool"],
  ],
  [
    /\b(cinematic|orchestral|orchestra|film|score|epic|choir|strings|soundtrack)\b/,
    ["horizon", "aurora", "papercut"],
    ["moody", "cool", "warm"],
  ],
  [
    /\b(latin|reggae\w*|afro\w*|tropical|salsa|samba|cumbia|bossa|dancehall)\b/,
    ["dunes", "riso", "prism"],
    ["warm", "bright"],
  ],
  [
    /\b(folk|acoustic|country|americana|celtic|bluegrass|singer-songwriter)\b/,
    ["horizon", "dunes", "papercut"],
    ["warm", "fresh"],
  ],
  [
    /\b(jazz|piano|blues|lounge|swing|classical|soul|r&b|rnb|neo-soul|gospel)\b/,
    ["halo", "bokeh", "aura"],
    ["warm", "moody"],
  ],
  [
    /\b(metal|punk|rock|grunge|garage|hardcore|emo)\b/,
    ["riso", "chrome", "papercut"],
    ["bold", "warm"],
  ],
  [
    /\b(pop|disco|funk|dance|house|k-?pop|j-?pop|city pop)\b/,
    ["prism", "papercut", "aura"],
    ["bright", "bold"],
  ],
];

export function genre(style: string): { styles: string[]; moods: Mood[] } {
  const lower = style.toLowerCase();
  const found = GENRES.find(([pattern]) => pattern.test(lower));
  return found
    ? { styles: found[1], moods: found[2] }
    : { styles: ALL, moods: ALL_MOODS };
}

export function hash(text: string): number {
  let h = 2166136261;
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

/** Palettes for these moods that suit the style. */
export function palettesFor(moods: Mood[], style: string): string[] {
  const vivid = STYLE.get(style)?.vivid ?? false;
  const fits = PALETTES.filter((p) => p.moods.some((m) => moods.includes(m)));
  const usable = vivid ? fits.filter((p) => !p.grey) : fits;
  return (usable.length ? usable : fits).map((p) => p.id);
}

export const variantsOf = (style: string) => STYLE.get(style)?.variants ?? 1;
export const knownStyle = (style: string) => STYLE.has(style);

/**
 * A cover for a new song. `history` holds the covers of the songs made before it,
 * oldest first. `key` makes the choice repeatable (the song id).
 */
export function chooseCover(
  key: string,
  styleText: string,
  history: CoverRecipe[],
): CoverRecipe {
  const { styles, moods } = genre(styleText);
  const h = hash(key);
  // Recent use counts more the more recent it was.
  const recent = history.slice(-6);
  const used = (id: string) =>
    recent.reduce((sum, r, i) => sum + (r.style === id ? i + 1 : 0), 0);
  const style = [...styles].sort(
    (a, b) => used(a) - used(b) || (hash(key + a) % 97) - (hash(key + b) % 97),
  )[0];
  const variants = variantsOf(style);
  const lastVariants = history
    .filter((r) => r.style === style)
    .map((r) => r.variant)
    .slice(-(variants - 1));
  let variant = h % variants;
  for (let k = 0; k < variants; k++) {
    const v = (h + k) % variants;
    if (!lastVariants.includes(v)) {
      variant = v;
      break;
    }
  }
  const options = palettesFor(moods, style);
  const lastPalettes = history.slice(-10).map((r) => r.palette);
  const fresh = options.filter((id) => !lastPalettes.includes(id));
  const pool = fresh.length ? fresh : options;
  return {
    version: COVER_VERSION,
    style,
    variant,
    palette: pool[h % pool.length],
    seed: (hash(key + "seed") % 9973) / 99.73,
    energy: 0.5,
    brightness: 0.5,
    tempo: 100,
    rev: 0,
  };
}

interface Coverable {
  id: string;
  createdMs: number;
  request: { style: string };
  cover?: CoverRecipe | null;
}

/**
 * The cover of every song: the saved one, or the one it will get. Songs are taken
 * in the order they were made, so each new song sees the covers before it.
 */
export function planCovers(songs: Coverable[]): Map<string, CoverRecipe> {
  const plan = new Map<string, CoverRecipe>();
  const ordered = [...songs].sort(
    (a, b) => a.createdMs - b.createdMs || (a.id < b.id ? -1 : 1),
  );
  const history: CoverRecipe[] = [];
  for (const song of ordered) {
    const saved =
      song.cover && knownStyle(song.cover.style) ? song.cover : null;
    const recipe = saved ?? chooseCover(song.id, song.request.style, history);
    plan.set(song.id, recipe);
    history.push(recipe);
  }
  return plan;
}

/** The order "New cover" shows the styles in: the ones that suit the song, then the rest. */
function coverStyles(id: string, suited: string[]): string[] {
  const shuffled = (styles: string[]) =>
    [...styles].sort((a, b) => hash(`${id}:${a}`) - hash(`${id}:${b}`));
  return [
    ...shuffled(suited),
    ...shuffled(ALL.filter((s) => !suited.includes(s))),
  ];
}

/**
 * A different cover for the same song. Pressing "New cover" again and again shows every
 * style before one comes back, and then in another variant and other colours. The saved
 * revision counts the turns, so this goes on where it was after a restart.
 */
export function nextCover(
  id: string,
  styleText: string,
  current: CoverRecipe,
): CoverRecipe {
  const { styles, moods } = genre(styleText);
  // The first saved picture is revision 1, so the first press is turn 0.
  const turn = Math.max(0, current.rev - 1);
  const order = coverStyles(id, styles);
  const shown = order[turn % order.length] === current.style ? turn + 1 : turn;
  const style = order[shown % order.length];
  const round = Math.floor(shown / order.length);
  const colours = palettesFor(moods, style);
  let colour = (hash(id + style) + round + turn) % colours.length;
  if (colours[colour] === current.palette)
    colour = (colour + 1) % colours.length;
  return {
    ...current,
    version: COVER_VERSION,
    style,
    variant: (hash(id + style) + round) % variantsOf(style),
    palette: colours[colour],
    seed: (hash(`${id}:${turn + 1}seed`) % 9973) / 99.73,
  };
}

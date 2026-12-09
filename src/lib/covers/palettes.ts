/**
 * The cover colour library. Every palette is chosen by hand and none is purple:
 * random hues let blue and pink meet, and mixing those makes purple. Each palette
 * is deep, mid, light, accent and glow, and belongs to one or more moods.
 */
export type Mood = "warm" | "cool" | "fresh" | "bold" | "moody" | "bright";

export interface Palette {
  id: string;
  moods: Mood[];
  colours: [string, string, string, string, string];
  /** Near-grey palettes turn the colour-led styles muddy; those styles skip them. */
  grey?: boolean;
}

const p = (
  id: string,
  moods: string,
  colours: Palette["colours"],
  grey = false,
): Palette => ({ id, moods: moods.split(" ") as Mood[], colours, grey });

export const PALETTES: Palette[] = [
  p("ember", "warm", ["#1a0b06", "#7a2a12", "#ff7a3d", "#ffc15e", "#fff1d6"]),
  p("sunset", "warm bright", [
    "#1c0d0b",
    "#8c3b2f",
    "#ff8a6b",
    "#ffd08a",
    "#fff3e4",
  ]),
  p("desert", "warm", ["#1d130a", "#8a5a2b", "#e8a865", "#f4d29c", "#fff6e6"]),
  p("terracotta", "warm moody", [
    "#160c08",
    "#6e3020",
    "#d9714e",
    "#e9b38a",
    "#fbeee2",
  ]),
  p("amber", "warm", ["#0f0b05", "#5c3d12", "#f2a93b", "#ffe08a", "#fff7dc"]),
  p("golden", "warm bright", [
    "#140d06",
    "#6b3f17",
    "#f5a742",
    "#ffd98e",
    "#fff8e8",
  ]),
  p("peach", "warm", ["#1a1210", "#8a4f42", "#f2b89c", "#e48f84", "#fff2ea"]),
  p("cherry", "bold", ["#150607", "#8e1b24", "#ff4b4b", "#ffb26b", "#ffefe0"]),
  p("tangerine", "bold bright", [
    "#0b1414",
    "#0f5b5b",
    "#ff8c42",
    "#3fd2c7",
    "#fff1e2",
  ]),
  p("red", "bold", ["#120707", "#7a1010", "#e83a2e", "#f6e7c8", "#fffaf0"]),
  p("lemon", "bold bright", [
    "#0b0d10",
    "#2a3440",
    "#ffe14d",
    "#ff6b4a",
    "#fffbe0",
  ]),
  p("coral", "bold bright", [
    "#0a1416",
    "#145e66",
    "#ff6f61",
    "#7ee8e0",
    "#fff4ee",
  ]),
  p("hotpink", "bold bright", [
    "#160809",
    "#8a1f3d",
    "#ff4f8b",
    "#ffa24c",
    "#fff0f3",
  ]),
  p("mint", "bold fresh", [
    "#0d1513",
    "#2f6f5e",
    "#a8f0d0",
    "#ff5a3c",
    "#f7fffb",
  ]),
  p(
    "vermilion",
    "bold moody",
    ["#0b0b0b", "#2b2b2b", "#e9e4da", "#e2412c", "#ffffff"],
    true,
  ),
  p("moss", "fresh", ["#0b120a", "#2f4d26", "#9cc46b", "#e3e58a", "#f6fbe6"]),
  p("jade", "fresh cool", [
    "#06120f",
    "#1d5a4b",
    "#4fc4a0",
    "#c9f0c0",
    "#effff7",
  ]),
  p("lime", "fresh bright", [
    "#0d1406",
    "#3d6b14",
    "#b6e33c",
    "#fff36b",
    "#fbffe4",
  ]),
  p("olive", "fresh warm", [
    "#12110a",
    "#5a5528",
    "#c9b558",
    "#f0d98a",
    "#fffbe8",
  ]),
  p("arctic", "fresh cool", [
    "#061314",
    "#1f5e5a",
    "#6fe0c8",
    "#e7f7a0",
    "#f4fffb",
  ]),
  p("sand", "fresh warm", [
    "#0d1517",
    "#2c6e78",
    "#e9d3a6",
    "#f2a65a",
    "#fffaf0",
  ]),
  p("ocean", "cool", ["#04101a", "#0f4a6e", "#2fa6d9", "#9fe3e0", "#e9fbff"]),
  p(
    "glacier",
    "cool moody",
    ["#0a1318", "#355866", "#8fc7d6", "#d8eef0", "#ffffff"],
    true,
  ),
  p("teal", "cool", ["#031214", "#0c4f55", "#2ec4b6", "#ffd166", "#f1fffd"]),
  p("cobalt", "cool bold", [
    "#050b1a",
    "#12306e",
    "#3a6df0",
    "#7fd1ff",
    "#eaf5ff",
  ]),
  p("midnight", "cool moody", [
    "#070b14",
    "#1d2a48",
    "#4b6ea8",
    "#f2c14e",
    "#fff6dc",
  ]),
  p("deepsea", "cool moody", [
    "#020a10",
    "#0b3047",
    "#1f7a8c",
    "#bfe7e0",
    "#f0fffd",
  ]),
  p(
    "graphite",
    "moody",
    ["#121212", "#3a3a3a", "#c9a19a", "#e8d5c4", "#fafafa"],
    true,
  ),
  p(
    "smoke",
    "moody warm",
    ["#0e0e0e", "#3b3631", "#a39b8b", "#f0a64a", "#f7f3ec"],
    true,
  ),
  p(
    "storm",
    "moody cool",
    ["#0a0d10", "#2d3a44", "#7d93a3", "#d5dde3", "#ffffff"],
    true,
  ),
  p("forest", "moody fresh", [
    "#050c08",
    "#183324",
    "#5f8f6a",
    "#d9c68a",
    "#f6f1de",
  ]),
  p("rosewood", "moody warm", [
    "#1a0a0d",
    "#7d2638",
    "#f0697a",
    "#ffb3a1",
    "#fff0ea",
  ]),
];

const BY_ID = new Map(PALETTES.map((x) => [x.id, x]));

export const palette = (id: string): Palette => BY_ID.get(id) ?? PALETTES[0];

const rgb = (hex: string) =>
  [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255) as [
    number,
    number,
    number,
  ];

/** The palette as shader colours; brighter songs lift every colour but the glow. */
export function shaderColours(id: string, brightness: number): number[][] {
  const lift = 0.78 + 0.44 * brightness;
  return palette(id).colours.map((hex, i) =>
    rgb(hex).map((v) => Math.min(1, i === 4 ? v : v * lift)),
  );
}

/** Hue (0..360) and saturation (0..1) of a colour, for checking the library. */
export function hueOf(hex: string): { hue: number; saturation: number } {
  const [r, g, b] = rgb(hex);
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const d = max - min;
  const l = (max + min) / 2;
  const saturation = d === 0 ? 0 : d / (1 - Math.abs(2 * l - 1));
  let hue = 0;
  if (d !== 0) {
    if (max === r) hue = ((g - b) / d) % 6;
    else if (max === g) hue = (b - r) / d + 2;
    else hue = (r - g) / d + 4;
    hue = (hue * 60 + 360) % 360;
  }
  return { hue, saturation };
}

import { describe, expect, it } from "vitest";
import {
  cueAt,
  drawLyrics,
  LYRICS_STYLES,
  lyricsFloor,
  wrap,
  type LyricLine,
} from "./lyrics";

const lines: LyricLine[] = [
  { text: "first line", start: 2, end: 4 },
  { text: "second line", start: 4.5, end: 6 },
  { text: "after the solo", start: 20, end: 23 },
];

/** A canvas context that records what is written, at what opacity. */
function recorder() {
  const written: { text: string; alpha: number; y: number }[] = [];
  const state = { globalAlpha: 1 };
  const context = new Proxy(state as Record<string | symbol, unknown>, {
    get: (target, key) => {
      if (key === "measureText")
        return (text: string) => ({ width: text.length * 10 });
      if (key === "fillText")
        return (text: string, _x: number, y: number) =>
          written.push({ text, alpha: target.globalAlpha as number, y });
      if (key === "createLinearGradient") return () => ({ addColorStop() {} });
      if (key in target) return target[key];
      return () => undefined;
    },
    set: (target, key, value) => {
      target[key] = value;
      return true;
    },
  });
  return { context: context as unknown as CanvasRenderingContext2D, written };
}

describe("lyrics in videos", () => {
  it("shows a line just before it is sung and keeps it until the next one", () => {
    expect(cueAt(lines, 1).index).toBe(-1);
    expect(cueAt(lines, 1.8).index).toBe(0);
    expect(cueAt(lines, 3).alpha).toBe(1);
    expect(cueAt(lines, 4.3).index).toBe(1);
    // The next line is previewed shortly before it is sung.
    expect(cueAt(lines, 3).next).toBeGreaterThan(0);
    expect(cueAt(lines, 0.5).next).toBe(0);
  });

  it("lets a line go during a long instrumental gap", () => {
    expect(cueAt(lines, 6.5).alpha).toBe(1);
    expect(cueAt(lines, 8).alpha).toBe(0);
    expect(cueAt(lines, 15).alpha).toBe(0);
    expect(cueAt(lines, 19.9).index).toBe(2);
  });

  it("wraps long lines, and Chinese between characters", () => {
    const { context } = recorder();
    expect(wrap(context, "one two three four", 100)).toEqual([
      "one two",
      "three four",
    ]);
    expect(wrap(context, "你我之间的距离", 40)).toEqual(["你我之间", "的距离"]);
  });

  it("draws every look, and nothing before the singing starts", () => {
    for (const { id } of LYRICS_STYLES) {
      const before = recorder();
      drawLyrics(before.context, 1080, 1920, lines, 0.5, id);
      expect(before.written).toEqual([]);
      const during = recorder();
      drawLyrics(during.context, 1080, 1920, lines, 3, id);
      expect(during.written.map((w) => w.text)).toContain("first line");
    }
    // Roll shows the lines around the current one, dimmer.
    const roll = recorder();
    drawLyrics(roll.context, 1920, 1080, lines, 5, "roll");
    const texts = roll.written.map((w) => w.text);
    expect(texts).toEqual(["first line", "second line", "after the solo"]);
    expect(roll.written[1].alpha).toBeGreaterThan(roll.written[2].alpha);
  });

  it("sits in the lower part of the picture and stays clear of the title", () => {
    const shapes = [
      [1080, 1920],
      [1080, 1080],
      [1920, 1080],
    ];
    const long = "word ".repeat(80).trim();
    const crowded: LyricLine[] = [
      { text: long, start: 2, end: 4 },
      { text: long, start: 4, end: 6 },
    ];
    for (const [width, height] of shapes) {
      for (const style of ["focus", "sweep", "roll"] as const) {
        // A short line is below the middle, lower on a tall video.
        const short = recorder();
        drawLyrics(short.context, width, height, lines, 3, style, true);
        const sung = short.written.find((w) => w.text === "first line")!;
        expect(sung.y / height).toBeGreaterThan(height > width ? 0.72 : 0.62);
        // A long line with a long next line is lifted, never drawn over the title.
        const full = recorder();
        drawLyrics(full.context, width, height, crowded, 3.9, style, true);
        const lowest = Math.max(...full.written.map((w) => w.y));
        expect(lowest).toBeLessThanOrEqual(lyricsFloor(width, height, true));
      }
    }
  });
});

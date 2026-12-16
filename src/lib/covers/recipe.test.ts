import { describe, expect, it } from "vitest";
import { hueOf, PALETTES, palette, shaderColours } from "./palettes";
import {
  chooseCover,
  COVER_VERSION,
  coverName,
  genre,
  nextCover,
  planCovers,
  STYLES,
  type CoverRecipe,
} from "./recipe";
import { SHADERS } from "./shaders";

const song = (id: string, style: string, createdMs: number) => ({
  id,
  createdMs,
  request: { style },
  cover: null as CoverRecipe | null,
});

describe("cover styles", () => {
  it("has a shader for every style and twelve styles in all", () => {
    expect(STYLES).toHaveLength(12);
    for (const style of STYLES) expect(SHADERS[style.id]).toBeTruthy();
  });

  it("keeps purple out of every palette", () => {
    for (const { id, colours } of PALETTES)
      for (const colour of colours) {
        const { hue, saturation } = hueOf(colour);
        const purple = hue >= 255 && hue <= 320 && saturation > 0.25;
        expect(purple, `${id} ${colour}`).toBe(false);
      }
  });

  it("lifts colours with brightness but keeps them in range", () => {
    const dark = shaderColours("ember", 0);
    const bright = shaderColours("ember", 1);
    expect(bright[2][0]).toBeGreaterThan(dark[2][0]);
    for (const colour of bright)
      for (const v of colour) expect(v).toBeLessThanOrEqual(1);
    expect(palette("no-such").id).toBe(PALETTES[0].id);
  });
});

describe("genre", () => {
  it("matches whole words only", () => {
    expect(genre("emotional piano ballad").styles).toEqual(
      genre("jazz").styles,
    );
    expect(genre("emo punk").styles).toEqual(genre("rock").styles);
    // "velocity" holds no genre, so every style stays possible.
    expect(genre("velocity").styles).toHaveLength(12);
  });
});

describe("chooseCover", () => {
  it("gives the same song the same cover", () => {
    expect(chooseCover("a", "lo-fi", [])).toEqual(
      chooseCover("a", "lo-fi", []),
    );
    const cover = chooseCover("a", "lo-fi", []);
    expect(cover.version).toBe(COVER_VERSION);
    expect(cover.rev).toBe(0);
  });

  it("rotates through a genre's styles instead of repeating one", () => {
    const history: CoverRecipe[] = [];
    for (let i = 0; i < 9; i++)
      history.push(chooseCover(`song-${i}`, "chill lo-fi beats", history));
    const allowed = genre("lo-fi").styles;
    for (const cover of history) expect(allowed).toContain(cover.style);
    // Each run of styles uses all of them before coming back.
    expect(
      new Set(history.slice(0, allowed.length).map((c) => c.style)).size,
    ).toBe(allowed.length);
    // Neighbours never share a palette.
    for (let i = 1; i < history.length; i++)
      expect(history[i].palette).not.toBe(history[i - 1].palette);
  });

  it("keeps grey palettes away from the colour-led styles", () => {
    const grey = new Set(PALETTES.filter((p) => p.grey).map((p) => p.id));
    const history: CoverRecipe[] = [];
    for (let i = 0; i < 60; i++)
      history.push(chooseCover(`g-${i}`, "", history));
    const vivid = new Set(STYLES.filter((s) => s.vivid).map((s) => s.id));
    for (const cover of history)
      if (vivid.has(cover.style)) expect(grey.has(cover.palette)).toBe(false);
  });
});

describe("planCovers", () => {
  it("keeps saved covers and plans the rest around them", () => {
    const saved: CoverRecipe = {
      ...chooseCover("x", "pop", []),
      style: "ink",
      rev: 3,
    };
    const songs = [
      { ...song("one", "pop", 1), cover: saved },
      song("two", "pop", 2),
    ];
    const plan = planCovers(songs);
    expect(plan.get("one")).toBe(saved);
    expect(plan.get("two")).toEqual(chooseCover("two", "pop", [saved]));
  });

  it("plans again when a saved cover names a style Aulo no longer has", () => {
    const old = { ...chooseCover("one", "pop", []), style: "gone" };
    const plan = planCovers([{ ...song("one", "pop", 1), cover: old }]);
    expect(plan.get("one")?.style).not.toBe("gone");
  });
});

describe("nextCover", () => {
  it("draws something different, keeping the song’s sound", () => {
    const current = { ...chooseCover("a", "rock", []), rev: 1 };
    const next = nextCover("a", "rock", current);
    // Aulo counts up the revision when it saves the picture.
    expect(next.rev).toBe(1);
    expect(next.energy).toBe(current.energy);
    expect(
      next.style !== current.style ||
        next.palette !== current.palette ||
        next.variant !== current.variant,
    ).toBe(true);
  });

  /** The covers someone sees pressing "New cover" `times` times on a new song. */
  const press = (id: string, style: string, times: number) => {
    const seen = [{ ...chooseCover(id, style, []), rev: 1 }];
    for (let i = 0; i < times; i++) {
      const last = seen[seen.length - 1];
      seen.push({ ...nextCover(id, style, last), rev: last.rev + 1 });
    }
    return seen;
  };

  it("shows every style before one comes back", () => {
    for (const style of ["latin pop, salsa", "chill lo-fi", "velocity"])
      for (let n = 0; n < 40; n++) {
        const seen = press(`song-${n}`, style, 60);
        expect(
          new Set(seen.slice(0, STYLES.length + 1).map((c) => c.style)).size,
        ).toBe(STYLES.length);
        for (let i = 1; i < seen.length; i++) {
          expect(seen[i].style).not.toBe(seen[i - 1].style);
          expect(seen[i].palette).not.toBe(seen[i - 1].palette);
        }
      }
  });

  it("starts with the styles that suit the song", () => {
    const suited = genre("salsa").styles;
    const first = press("a", "salsa", suited.length - 1).map((c) => c.style);
    for (const style of first) expect(suited).toContain(style);
  });

  it("comes back to a style in another variant, without repeating a cover", () => {
    const seen = press("a", "salsa", 60);
    const looks = new Set(seen.map((c) => `${c.style} ${c.variant}`));
    expect(looks.size).toBe(STYLES.reduce((sum, s) => sum + s.variants, 0));
    expect(new Set(seen.map((c) => `${c.style} ${c.seed}`)).size).toBe(61);
  });

  it("names saved pictures by revision", () => {
    expect(coverName(2, false)).toBe("cover-2.jpg");
    expect(coverName(2, true)).toBe("cover-2-sm.jpg");
  });
});

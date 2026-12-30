import { describe, expect, it } from "vitest";
import { placeFloating } from "./floating";

const window900 = { width: 1440, height: 900 };
// A song row's "..." button, around the middle of the window.
const middleRow = { top: 437, bottom: 473, left: 1376, right: 1412 };

describe("placeFloating", () => {
  it("opens below when the menu fits there", () => {
    const style = placeFloating(
      { top: 100, bottom: 140, left: 1360, right: 1400 },
      470,
      window900,
    );
    expect(style).toEqual({
      position: "fixed",
      right: 40,
      top: 146,
      bottom: "auto",
    });
  });

  it("opens above when only above has room for the whole menu", () => {
    // 413 px below is not enough for 420; 423 above is.
    expect(placeFloating(middleRow, 420, window900)).toEqual({
      position: "fixed",
      right: 28,
      bottom: 469,
      top: "auto",
    });
  });

  it("opens beside the button, inside the window, when neither side fits", () => {
    const style = placeFloating(middleRow, 480, window900);
    expect(style).toEqual({
      position: "fixed",
      right: 70,
      top: 215,
      bottom: "auto",
    });
  });

  it("moves a side menu up from the bottom edge and scrolls only in a short window", () => {
    const low = { top: 500, bottom: 536, left: 1376, right: 1412 };
    expect(placeFloating(low, 520, { width: 1440, height: 600 })).toMatchObject(
      { top: 72, right: 70 },
    );
    expect(
      placeFloating(middleRow, 700, { width: 1440, height: 600 }),
    ).toMatchObject({ top: 8, maxHeight: 584, overflowY: "auto" });
  });

  it("keeps a margin from the window's right edge", () => {
    expect(
      placeFloating(
        { top: 10, bottom: 40, left: 1409, right: 1439 },
        100,
        window900,
      ).right,
    ).toBe(8);
  });
});

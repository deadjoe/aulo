// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { chooseCover } from "./recipe";

vi.mock("./render", () => ({
  STILL_TIME: 12,
  canDrawCovers: () => true,
  coverPixels: vi.fn(() => true),
  drawTitle: vi.fn(),
  titleFontReady: async () => undefined,
}));

const {
  bitrateFor,
  makeVideo,
  momentAt,
  packFrames,
  VideoCancelled,
  videoConfig,
} = await import("./video");

const recipe = { ...chooseCover("song", "synthwave", []), energy: 0.6 };
const { coverPixels } = await import("./render");

/** A pretend H.264 encoder: one small chunk per frame, a description first. */
class FakeEncoder {
  static supported = true;
  static isConfigSupported = vi.fn(async () => ({
    supported: FakeEncoder.supported,
  }));
  state = "unconfigured";
  encodeQueueSize = 0;
  constructor(
    private init: {
      output: (chunk: unknown, metadata?: unknown) => void;
      error: (e: unknown) => void;
    },
  ) {}
  configure() {
    this.state = "configured";
  }
  encode(frame: { timestamp: number }, options: { keyFrame: boolean }) {
    const first = frame.timestamp === 0;
    this.init.output(
      {
        timestamp: frame.timestamp,
        type: options.keyFrame ? "key" : "delta",
        byteLength: 3,
        copyTo: (into: Uint8Array) => into.set([1, 2, 3]),
      },
      first
        ? { decoderConfig: { description: new Uint8Array([1, 100, 0, 42]) } }
        : undefined,
    );
  }
  async flush() {}
  close() {
    this.state = "closed";
  }
}

class FakeFrame {
  timestamp: number;
  constructor(_: unknown, init: { timestamp: number }) {
    this.timestamp = init.timestamp;
  }
  close() {}
}

function transport(frames = 70, start = true) {
  const sent: Uint8Array[] = [];
  return {
    sent,
    start: vi.fn(async () =>
      start
        ? {
            job: "job",
            fps: 30,
            frames,
            motion: new Array(frames * 2).fill(0.5),
          }
        : null,
    ),
    send: vi.fn(async (_job: string, batch: Uint8Array) => {
      sent.push(batch);
    }),
    finish: vi.fn(async () => "Downloads"),
    cancel: vi.fn(async () => undefined),
  };
}

/** Read packed frames back: [frame number, key] for each. */
function unpack(batches: Uint8Array[]) {
  const out: [number, boolean][] = [];
  for (const b of batches) {
    const view = new DataView(b.buffer, b.byteOffset, b.byteLength);
    let at = 0;
    while (at < b.length) {
      const size = view.getUint32(at, true);
      out.push([view.getUint32(at + 4, true), b[at + 8] === 1]);
      at += 9 + size;
    }
  }
  return out;
}

beforeEach(() => {
  FakeEncoder.supported = true;
  vi.stubGlobal("VideoEncoder", FakeEncoder);
  vi.stubGlobal("VideoFrame", FakeFrame);
  const context = new Proxy(
    {},
    {
      get: (_, key) =>
        key === "measureText" ? () => ({ width: 10 }) : () => undefined,
      set: () => true,
    },
  );
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(
    context as unknown as CanvasRenderingContext2D,
  );
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("song videos", () => {
  it("packs frames the way Aulo's native side reads them", () => {
    const packed = packFrames([
      { frame: 0, key: true, data: new Uint8Array([9, 9]) },
      { frame: 1, key: false, data: new Uint8Array([7]) },
    ]);
    expect(Array.from(packed)).toEqual([
      2, 0, 0, 0, 0, 0, 0, 0, 1, 9, 9, 1, 0, 0, 0, 1, 0, 0, 0, 0, 7,
    ]);
  });

  it("moves on from the still cover and keeps the sound's effect gentle", () => {
    const motion = [1, 1, 0, 0];
    const loud = momentAt(recipe, motion, 0, 30);
    expect(loud.time).toBe(12);
    expect(loud.energy).toBeCloseTo(0.6 * 0.75 + 0.25);
    expect(loud.pulse).toBeCloseTo(0.45 + 0.55 * 0.6);
    const quiet = momentAt(recipe, motion, 1, 30);
    expect(quiet.time).toBeCloseTo(12 + 1 / 30);
    expect(quiet.pulse).toBe(0);
    expect(bitrateFor(1080, 1920)).toBe(6_220_800);
  });

  it("encodes every frame, in order, with a key frame every two seconds", async () => {
    const t = transport(70);
    const progress: number[] = [];
    const folder = await makeVideo({
      recipe,
      shape: "vertical",
      title: "Night Drive",
      transport: t,
      onProgress: (p) => progress.push(p),
    });
    expect(folder).toBe("Downloads");
    expect(t.start).toHaveBeenCalledWith(1080, 1920);
    const frames = unpack(t.sent);
    expect(frames.map(([n]) => n)).toEqual([...Array(70).keys()]);
    expect(frames.filter(([, key]) => key).map(([n]) => n)).toEqual([0, 60]);
    expect(t.finish).toHaveBeenCalledWith(
      "job",
      new Uint8Array([1, 100, 0, 42]),
    );
    expect(progress.at(-1)).toBe(1);
    expect(t.cancel).not.toHaveBeenCalled();
    // Every frame reads freshly drawn pixels, each a moment later than the last.
    const times = vi
      .mocked(coverPixels)
      .mock.calls.map((call) => (call[2] as { time: number }).time);
    expect(times).toHaveLength(70);
    expect(times.every((t, i) => i === 0 || t > times[i - 1])).toBe(true);
  });

  it("lines up the lyrics after the save window, then draws them", async () => {
    const t = transport(30);
    const stages: string[] = [];
    const load = vi.fn(async () => {
      expect(t.start).toHaveBeenCalled();
      return [{ text: "hello moon", start: 0.2, end: 0.8 }];
    });
    const written: string[] = [];
    vi.mocked(HTMLCanvasElement.prototype.getContext).mockReturnValue(
      new Proxy(
        {},
        {
          get: (_, key) =>
            key === "measureText"
              ? () => ({ width: 10 })
              : key === "fillText"
                ? (text: string) => written.push(text)
                : key === "createLinearGradient"
                  ? () => ({ addColorStop: () => undefined })
                  : () => undefined,
          set: () => true,
        },
      ) as unknown as CanvasRenderingContext2D,
    );
    await makeVideo({
      recipe,
      shape: "square",
      title: null,
      transport: t,
      lyrics: { load, style: "focus" },
      onStage: (stage) => stages.push(stage),
    });
    expect(load).toHaveBeenCalledOnce();
    expect(stages).toEqual(["lyrics", "video", "saving"]);
    expect(written).toContain("hello moon");
  });

  it("gives the video up when the lyrics can't be lined up", async () => {
    const t = transport(10);
    await expect(
      makeVideo({
        recipe,
        shape: "square",
        title: null,
        transport: t,
        lyrics: {
          load: () => Promise.reject(new Error("no lyrics")),
          style: "caption",
        },
      }),
    ).rejects.toThrow("no lyrics");
    expect(t.cancel).toHaveBeenCalledWith("job");
    expect(t.send).not.toHaveBeenCalled();
  });

  it("cancels a pending lyrics wait without waiting for the engine", async () => {
    const t = transport(10);
    const stop = new AbortController();
    const load = vi.fn(() => new Promise<never>(() => {}));
    const made = makeVideo({
      recipe,
      shape: "square",
      title: null,
      transport: t,
      lyrics: { load, style: "focus" },
      signal: stop.signal,
    });
    await vi.waitFor(() => expect(load).toHaveBeenCalledWith("job"));
    stop.abort();
    await expect(made).rejects.toBeInstanceOf(VideoCancelled);
    expect(t.cancel).toHaveBeenCalledWith("job");
    expect(t.send).not.toHaveBeenCalled();
  });

  it("does nothing more when the save window is cancelled", async () => {
    const t = transport(10, false);
    expect(
      await makeVideo({ recipe, shape: "square", title: null, transport: t }),
    ).toBeNull();
    expect(t.send).not.toHaveBeenCalled();
  });

  it("stops and throws the work away when asked", async () => {
    const t = transport(400);
    const stop = new AbortController();
    const made = makeVideo({
      recipe,
      shape: "wide",
      title: null,
      transport: t,
      signal: stop.signal,
      onProgress: (p) => {
        if (p > 0.1) stop.abort();
      },
    });
    await expect(made).rejects.toBeInstanceOf(VideoCancelled);
    expect(t.cancel).toHaveBeenCalledWith("job");
    expect(t.finish).not.toHaveBeenCalled();
  });

  it("says so when the computer has no H.264 encoder", async () => {
    FakeEncoder.supported = false;
    expect(await videoConfig(1080, 1080)).toBeNull();
    const t = transport();
    await expect(
      makeVideo({ recipe, shape: "square", title: null, transport: t }),
    ).rejects.toThrow("can’t be made");
    expect(t.start).not.toHaveBeenCalled();
  });
});

it("releases the native job if a drawing surface cannot be allocated", async () => {
  const t = transport(2);
  vi.mocked(HTMLCanvasElement.prototype.getContext).mockReturnValue(null);
  await expect(
    makeVideo({
      recipe,
      shape: "square",
      title: null,
      transport: t,
      lyrics: { load: async () => [], style: "focus" },
    }),
  ).rejects.toThrow("No drawing surface.");
  expect(t.cancel).toHaveBeenCalledExactlyOnceWith("job");
  expect(t.finish).not.toHaveBeenCalled();
});

it.each(["flush", "send"])(
  "honours cancellation during the final %s",
  async (stage) => {
    const t = transport(2);
    const stop = new AbortController();
    const cancel = async () => {
      stop.abort();
    };
    if (stage === "flush")
      vi.spyOn(FakeEncoder.prototype, "flush").mockImplementation(cancel);
    else t.send.mockImplementation(cancel);
    await expect(
      makeVideo({
        recipe,
        shape: "square",
        title: null,
        transport: t,
        signal: stop.signal,
      }),
    ).rejects.toBeInstanceOf(VideoCancelled);
    expect(t.finish).not.toHaveBeenCalled();
    expect(t.cancel).toHaveBeenCalledExactlyOnceWith("job");
  },
);

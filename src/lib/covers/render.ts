/**
 * Drawing covers with the graphics card, through one shared WebGL canvas. Nothing
 * here needs a permission or a download: it is the same WebGL every web page has.
 * Where WebGL is unavailable (an old driver, a virtual machine) every function
 * answers null and Aulo falls back to its simple vector covers.
 */
import { COMMON, MAIN, SHADERS } from "./shaders";
import { shaderColours } from "./palettes";
import type { CoverRecipe } from "./recipe";

/** The moment of the drawing that is the still cover (and a video's first frame). */
export const STILL_TIME = 12;

const UNIFORMS = [
  "R",
  "T",
  "S",
  "E",
  "B",
  "P",
  "V",
  "C0",
  "C1",
  "C2",
  "C3",
  "C4",
];

interface Program {
  program: WebGLProgram;
  uniforms: Record<string, WebGLUniformLocation | null>;
  position: number;
}

interface Renderer {
  canvas: HTMLCanvasElement;
  gl: WebGLRenderingContext;
  programs: Map<string, Program | null>;
  buffer: WebGLBuffer;
  vertex: WebGLShader;
}

let shared: Renderer | null | undefined;

function create(): Renderer | null {
  try {
    const canvas = document.createElement("canvas");
    const gl = canvas.getContext("webgl", {
      preserveDrawingBuffer: true,
      antialias: false,
      premultipliedAlpha: false,
    });
    if (!gl) return null;
    const vertex = gl.createShader(gl.VERTEX_SHADER);
    const buffer = gl.createBuffer();
    if (!vertex || !buffer) return null;
    gl.shaderSource(
      vertex,
      "attribute vec2 a;void main(){gl_Position=vec4(a,0.,1.);}",
    );
    gl.compileShader(vertex);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    // One triangle that covers the whole canvas.
    gl.bufferData(
      gl.ARRAY_BUFFER,
      new Float32Array([-1, -1, 3, -1, -1, 3]),
      gl.STATIC_DRAW,
    );
    canvas.addEventListener("webglcontextlost", () => {
      shared = undefined;
    });
    return { canvas, gl, programs: new Map(), buffer, vertex };
  } catch {
    return null;
  }
}

function renderer(): Renderer | null {
  if (shared === undefined) shared = create();
  return shared;
}

/** Whether this computer can draw the new covers. */
export const canDrawCovers = () => renderer() !== null;

function program(r: Renderer, style: string): Program | null {
  if (r.programs.has(style)) return r.programs.get(style) ?? null;
  const { gl } = r;
  const source = SHADERS[style];
  let made: Program | null = null;
  if (source) {
    const fragment = gl.createShader(gl.FRAGMENT_SHADER);
    const program = gl.createProgram();
    if (fragment && program) {
      gl.shaderSource(fragment, COMMON + source + MAIN);
      gl.compileShader(fragment);
      gl.attachShader(program, r.vertex);
      gl.attachShader(program, fragment);
      gl.linkProgram(program);
      if (gl.getProgramParameter(program, gl.LINK_STATUS)) {
        const uniforms: Program["uniforms"] = {};
        for (const name of UNIFORMS)
          uniforms[name] = gl.getUniformLocation(program, name);
        made = {
          program,
          uniforms,
          position: gl.getAttribLocation(program, "a"),
        };
      }
    }
  }
  r.programs.set(style, made);
  return made;
}

export interface Moment {
  /** Seconds into the drawing; STILL_TIME is the cover. */
  time: number;
  /** 0..1, how strongly the current beat lands. */
  pulse: number;
  /** 0..1, how loud the song is right now; the song's overall energy when absent. */
  energy?: number;
}

const STILL: Moment = { time: STILL_TIME, pulse: 0 };

/**
 * Draw a cover into the shared canvas and return it. The canvas is only good until
 * the next drawing: copy it (drawImage) before drawing again.
 */
export function drawCover(
  recipe: CoverRecipe,
  width: number,
  height: number,
  moment: Moment = STILL,
): HTMLCanvasElement | null {
  const r = renderer();
  if (!r) return null;
  const p = program(r, recipe.style);
  if (!p) return null;
  const { gl, canvas } = r;
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
  }
  gl.viewport(0, 0, width, height);
  gl.useProgram(p.program);
  gl.bindBuffer(gl.ARRAY_BUFFER, r.buffer);
  gl.enableVertexAttribArray(p.position);
  gl.vertexAttribPointer(p.position, 2, gl.FLOAT, false, 0, 0);
  const u = p.uniforms;
  gl.uniform2f(u.R, width, height);
  gl.uniform1f(u.T, moment.time);
  gl.uniform1f(u.S, recipe.seed);
  gl.uniform1f(u.E, moment.energy ?? recipe.energy);
  gl.uniform1f(u.B, recipe.brightness);
  gl.uniform1f(u.P, moment.pulse);
  gl.uniform1f(u.V, recipe.variant);
  shaderColours(recipe.palette, recipe.brightness).forEach((c, i) =>
    gl.uniform3fv(u[`C${i}`], c),
  );
  gl.drawArrays(gl.TRIANGLES, 0, 3);
  return gl.isContextLost() ? null : canvas;
}

let rows: Uint8Array | null = null;

/**
 * Draw a cover and copy its pixels into `into` (same size), top row first. Videos
 * use this rather than drawImage: Safari's WebKit hands drawImage the canvas as it
 * was last shown on screen, which in a tight loop is the same picture for many
 * frames, so the video stutters. Reading the pixels always gets this frame.
 */
export function coverPixels(
  recipe: CoverRecipe,
  into: ImageData,
  moment: Moment = STILL,
): boolean {
  const { width, height } = into;
  const canvas = drawCover(recipe, width, height, moment);
  const r = shared;
  if (!canvas || !r) return false;
  const { gl } = r;
  const size = width * height * 4;
  if (!rows || rows.length !== size) rows = new Uint8Array(size);
  gl.readPixels(0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, rows);
  if (gl.getError() !== gl.NO_ERROR) return false;
  // WebGL counts rows from the bottom.
  const stride = width * 4;
  for (let y = 0; y < height; y++) {
    const from = (height - 1 - y) * stride;
    into.data.set(rows.subarray(from, from + stride), y * stride);
  }
  return true;
}

const urls = new Map<string, string>();

/** A small still cover as an image URL, for lists and players. Cached. */
export function coverUrl(recipe: CoverRecipe, size: number): string | null {
  const key = [
    recipe.version,
    recipe.style,
    recipe.variant,
    recipe.palette,
    recipe.seed,
    recipe.energy,
    recipe.brightness,
    size,
  ].join("|");
  const cached = urls.get(key);
  if (cached) return cached;
  const canvas = drawCover(recipe, size, size);
  if (!canvas) return null;
  const url = canvas.toDataURL("image/jpeg", 0.9);
  if (urls.size > 400) urls.clear();
  urls.set(key, url);
  return url;
}

export const TITLE_FONT = `"Bricolage Grotesque Variable", "PingFang SC", "Microsoft YaHei", sans-serif`;

/**
 * Write a song's title on a cover: small, light and in a corner, readable without
 * taking over the picture. Long titles wrap to two lines and then end in "…".
 */
export function drawTitle(
  context: CanvasRenderingContext2D,
  title: string,
  width: number,
  height: number,
  /** Distance of the last line from the bottom, as a share of the height. */
  bottomShare = 0.06,
) {
  const size = Math.round(Math.min(width, height) * 0.045);
  context.save();
  context.font = `400 ${size}px ${TITLE_FONT}`;
  context.fillStyle = "rgba(255,255,255,0.93)";
  context.shadowColor = "rgba(0,0,0,0.35)";
  context.shadowBlur = size * 0.8;
  context.textBaseline = "alphabetic";
  const left = width * 0.06;
  const room = width * 0.62;
  const words = title.trim().split(/(\s+)/);
  const lines: string[] = [];
  let line = "";
  for (const word of words) {
    const next = line + word;
    if (context.measureText(next).width > room && line.trim()) {
      lines.push(line.trim());
      line = word.trimStart();
    } else line = next;
  }
  if (line.trim()) lines.push(line.trim());
  const shown = lines.slice(0, 2);
  if (
    lines.length > 2 ||
    (shown[1] && context.measureText(shown[1]).width > room)
  ) {
    let last = shown[1] ?? "";
    while (last && context.measureText(`${last}…`).width > room)
      last = last.slice(0, -1);
    shown[1] = `${last.trimEnd()}…`;
  }
  // A single word longer than the room (common in Chinese) is cut, not overflowed.
  if (context.measureText(shown[0] ?? "").width > room) {
    let first = shown[0];
    while (first && context.measureText(`${first}…`).width > room)
      first = first.slice(0, -1);
    shown.splice(0, shown.length, `${first}…`);
  }
  const lineHeight = size * 1.18;
  const bottom = height - height * bottomShare;
  shown.forEach((text, i) =>
    context.fillText(text, left, bottom - (shown.length - 1 - i) * lineHeight),
  );
  context.restore();
}

/** Wait for the title font, so the first export does not use a fallback face. */
export async function titleFontReady() {
  try {
    await document.fonts?.load(`400 40px ${TITLE_FONT}`);
  } catch {
    /* the fallback face is fine */
  }
}

/**
 * A cover as JPEG bytes, optionally with the title written on it. Used to save a
 * song's cover and to put covers into downloaded and shared files.
 */
export async function coverJpeg(
  recipe: CoverRecipe,
  size: number,
  title?: string,
): Promise<Uint8Array | null> {
  if (title) await titleFontReady();
  const drawn = drawCover(recipe, size, size);
  if (!drawn) return null;
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const context = canvas.getContext("2d");
  if (!context) return null;
  context.drawImage(drawn, 0, 0);
  if (title) drawTitle(context, title, size, size);
  const blob = await new Promise<Blob | null>((resolve) =>
    canvas.toBlob(resolve, "image/jpeg", 0.92),
  );
  return blob ? new Uint8Array(await blob.arrayBuffer()) : null;
}

import { useContext, useEffect, useRef, useState } from "react";
import { Check, LoaderCircle, X } from "lucide-react";
import Dialog from "./Dialog";
import { CoverContext, coverForFile } from "../lib/covers/useCovers";
import {
  makeVideo,
  tauriTransport,
  VIDEO_SHAPES,
  VideoCancelled,
  type VideoShape,
} from "../lib/covers/video";
import { songLyrics } from "../lib/covers/lyrics";
import {
  displayTitle,
  exportSong,
  type AudioFormat,
  type Song,
} from "../lib/songs";

const isMac =
  typeof navigator !== "undefined" && /Mac/i.test(navigator.userAgent);

type Choice = AudioFormat | "video";

/** Whether this computer has the video encoder song videos need. */
const canMakeVideos =
  typeof window !== "undefined" && typeof window.VideoEncoder === "function";

const FORMATS: { id: Choice; label: string; note: string }[] = [
  ...(isMac
    ? [
        {
          id: "m4a" as const,
          label: "M4A",
          note: "Small and clear, best for Apple devices",
        },
      ]
    : []),
  { id: "mp3", label: "MP3", note: "Plays everywhere" },
  {
    id: "wav",
    label: "WAV",
    note: "Uncompressed, for video and music editing",
  },
  { id: "flac", label: "FLAC", note: "Lossless, exactly as Aulo made it" },
  ...(canMakeVideos
    ? [
        {
          id: "video" as const,
          label: "Video",
          note: "MP4 with the moving cover, to share anywhere",
        },
      ]
    : []),
];
const KEY = "aulo.download-format.v1";
const SHAPE_KEY = "aulo.video-shape.v1";

function rememberedShape(): VideoShape {
  try {
    const saved = localStorage.getItem(SHAPE_KEY);
    const match = VIDEO_SHAPES.find((s) => s.id === saved);
    if (match) return match.id;
  } catch {
    /* Remembering the shape is a convenience. */
  }
  return VIDEO_SHAPES[0].id;
}

function rememberedFormat(): Choice {
  try {
    const saved = localStorage.getItem(KEY);
    const match = FORMATS.find((f) => f.id === saved);
    if (match) return match.id;
  } catch {
    /* Remembering the format is a convenience. */
  }
  return FORMATS[0].id;
}

export default function DownloadDialog({
  song,
  onClose,
  onDone,
}: {
  song: Song;
  onClose: () => void;
  /** The folder the song went into ("" when it has no name, like a drive's root). */
  onDone: (folder: string) => void;
}) {
  const covers = useContext(CoverContext);
  const [format, setFormat] = useState<Choice>(rememberedFormat);
  const [shape, setShape] = useState<VideoShape>(rememberedShape);
  const [saving, setSaving] = useState(false);
  /** 0..1 while drawing frames, then the native writer takes over. */
  const [progress, setProgress] = useState<number | "saving" | null>(null);
  /** The step before drawing video frames. */
  const [timing, setTiming] = useState<
    "checking" | "choice" | "waiting" | "aligning" | null
  >(null);
  const choose = useRef<((wait: boolean) => void) | null>(null);
  const [error, setError] = useState("");
  const stop = useRef<AbortController | null>(null);
  const title = displayTitle(song.request);
  // Closing the window stops a video that is still being made.
  useEffect(() => () => stop.current?.abort(), []);

  async function video() {
    const recipe = covers.recipes.get(song.id);
    if (!recipe) throw new Error("This song has no cover yet.");
    const controller = new AbortController();
    stop.current = controller;
    const load = async (job: string) => {
      const onStart = () => {
        if (stop.current === controller && !controller.signal.aborted)
          setTiming((stage) => (stage ? "aligning" : null));
      };
      const cached = await songLyrics(song.id, job, false, onStart);
      if (controller.signal.aborted) throw new VideoCancelled();
      if (cached !== null) return cached;
      setTiming("choice");
      const wait = await new Promise<boolean>((resolve, reject) => {
        const abort = () => reject(new VideoCancelled());
        controller.signal.addEventListener("abort", abort, { once: true });
        choose.current = (value) => {
          controller.signal.removeEventListener("abort", abort);
          choose.current = null;
          resolve(value);
        };
      });
      if (!wait) return [];
      setTiming("waiting");
      const lines = await songLyrics(song.id, job, true, onStart);
      if (lines === null)
        throw new Error("Lyrics aren’t ready yet. Try again in a moment.");
      return lines;
    };
    try {
      return await makeVideo({
        recipe,
        shape,
        title: covers.titles ? title : null,
        transport: tauriTransport(song.id, title),
        lyrics: covers.lyrics ? { load, style: covers.lyrics } : null,
        onStage: (stage) => {
          setTiming(stage === "lyrics" ? "checking" : null);
          setProgress(stage === "saving" ? "saving" : 0);
        },
        onProgress: setProgress,
        signal: controller.signal,
      });
    } finally {
      stop.current = null;
      setProgress(null);
      choose.current = null;
      setTiming(null);
    }
  }

  async function download() {
    setError("");
    try {
      localStorage.setItem(KEY, format);
      localStorage.setItem(SHAPE_KEY, shape);
    } catch {
      /* ignore */
    }
    setSaving(true);
    if (format === "video") {
      try {
        // Aulo opens the save window itself; null means it was cancelled.
        const folder = await video();
        if (folder !== null) onDone(folder);
        else setSaving(false);
      } catch (e) {
        if (!(e instanceof VideoCancelled))
          setError(
            typeof e === "string" && e.length < 200
              ? e
              : e instanceof Error && e.message.length < 200
                ? e.message
                : "The video could not be made.",
          );
        setSaving(false);
      }
      return;
    }
    try {
      // Aulo opens the save window itself; null means it was cancelled.
      // The cover goes into the file; the song still saves if it can't be drawn.
      const cover = await coverForFile(song, covers).catch(() => null);
      const folder = await exportSong(song.id, format, title, cover);
      if (folder !== null) onDone(folder);
      else setSaving(false);
    } catch (e) {
      setError(
        typeof e === "string" && e.length < 200
          ? e
          : "The song could not be saved.",
      );
      setSaving(false);
    }
  }

  return (
    <Dialog
      onClose={saving && typeof progress !== "number" ? () => {} : onClose}
    >
      <div className="download-dialog">
        <button
          className="round-button dialog-close"
          aria-label="Close"
          disabled={saving && typeof progress !== "number"}
          onClick={onClose}
        >
          <X size={18} />
        </button>
        <h2 id="modal-title">
          Download
          <span>“{title}”</span>
        </h2>
        {progress === null && (
          <>
            <div className="format-list" role="radiogroup" aria-label="Format">
              {FORMATS.map((f) => (
                <button
                  key={f.id}
                  role="radio"
                  aria-checked={format === f.id}
                  className={format === f.id ? "selected" : ""}
                  disabled={saving}
                  onClick={() => setFormat(f.id)}
                >
                  <span>
                    <strong>{f.label}</strong>
                    <small>{f.note}</small>
                  </span>
                  {format === f.id && <Check size={18} />}
                </button>
              ))}
            </div>
            {format === "video" && (
              <div className="video-shapes">
                <div
                  className="segmented"
                  role="radiogroup"
                  aria-label="Video shape"
                >
                  {VIDEO_SHAPES.map((s) => (
                    <button
                      key={s.id}
                      role="radio"
                      aria-checked={shape === s.id}
                      className={shape === s.id ? "selected" : ""}
                      disabled={saving}
                      onClick={() => setShape(s.id)}
                    >
                      {s.label}
                    </button>
                  ))}
                </div>
                <small>{VIDEO_SHAPES.find((s) => s.id === shape)?.note}</small>
              </div>
            )}
          </>
        )}
        {error && (
          <p className="error" role="alert">
            {error}
          </p>
        )}
        {timing === "choice" ? (
          <div className="lyrics-choice">
            <p role="status">
              Aulo is working on another song. Download now without lyrics, or
              wait for synced lyrics.
            </p>
            <button
              className="download-button"
              onClick={() => choose.current?.(false)}
            >
              Download without lyrics
            </button>
            <button
              className="text-button"
              onClick={() => choose.current?.(true)}
            >
              Wait for lyrics
            </button>
            <button
              className="text-button"
              onClick={() => stop.current?.abort()}
            >
              Cancel
            </button>
          </div>
        ) : typeof progress === "number" ? (
          <div className="video-progress">
            <div
              className="video-progress-bar"
              role="progressbar"
              aria-label="Making the video"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={timing ? undefined : Math.round(progress * 100)}
            >
              <span
                className={timing ? "waiting" : undefined}
                style={timing ? undefined : { width: `${progress * 100}%` }}
              />
            </div>
            <p>
              {timing === "waiting"
                ? "Waiting for the other song to finish…"
                : timing === "checking"
                  ? "Checking for synced lyrics…"
                  : timing === "aligning"
                    ? "Lining up the lyrics with the singing…"
                    : `Making your video… ${Math.round(progress * 100)}%`}
              <button
                className="text-button"
                onClick={() => stop.current?.abort()}
              >
                Cancel
              </button>
            </p>
          </div>
        ) : (
          <button
            className="download-button"
            disabled={saving}
            onClick={() => void download()}
          >
            {saving ? (
              <>
                <LoaderCircle size={18} className="spin" />
                Saving…
              </>
            ) : (
              "Download"
            )}
          </button>
        )}
      </div>
    </Dialog>
  );
}

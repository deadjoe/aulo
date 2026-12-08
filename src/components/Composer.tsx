import { useState } from "react";
import {
  Bookmark,
  ChevronDown,
  Lightbulb,
  Eraser,
  Info,
  Music2,
  LoaderCircle,
  Undo2,
  WandSparkles,
} from "lucide-react";
import { FullScreenLyrics, LyricsToolbar } from "./LyricsTools";
import SavedPopover from "./SavedPopover";
import { saveText } from "../lib/saved";
import { useUndo } from "../lib/useUndo";
import { EXAMPLES, freeForExample, nextExample } from "../lib/examples";
import {
  addSection,
  addStyle,
  lengthNote,
  SECTIONS,
  styleIdeas,
  tooLong,
} from "../lib/composer";
import type { CreationStatus, SongRequest, Vocal } from "../lib/songs";

type Mode = "simple" | "advanced";
function initialMode(): Mode {
  try {
    return localStorage.getItem("aulo.mode.v1") === "advanced"
      ? "advanced"
      : "simple";
  } catch {
    return "simple";
  }
}

function Switch({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange: (value: boolean) => void;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      className="switch-row"
      onClick={() => onChange(!checked)}
    >
      {label}
      <span className={checked ? "switch on" : "switch"} />
    </button>
  );
}

function Level({
  label,
  hint,
  value,
  onChange,
  low,
  high,
}: {
  label: string;
  hint: string;
  value: number;
  onChange: (value: number) => void;
  low: string;
  high: string;
}) {
  const id = `level-${label.toLowerCase().replace(/\s/g, "-")}`;
  return (
    <div className="option-row level">
      <label htmlFor={id} title={hint}>
        {label}
      </label>
      <input
        id={id}
        type="range"
        min={0}
        max={100}
        step={5}
        value={value}
        aria-valuetext={`${value}%`}
        style={{ "--fill": `${value}%` } as React.CSSProperties}
        onChange={(e) => onChange(Number(e.target.value))}
      />
      <output htmlFor={id}>{value}%</output>
      <small>
        <span>{low}</span>
        <span>{high}</span>
      </small>
    </div>
  );
}

const STARTING = "Getting the music engine ready…";

export default function Composer({
  request,
  onChange,
  status,
  creating,
  onCreate,
  onOpenSetup,
  onClear,
  saveTo,
  onNotify,
  onProblem,
}: {
  request: SongRequest;
  onChange: (request: SongRequest) => void;
  status: CreationStatus | null;
  creating: boolean;
  onCreate: () => void;
  onOpenSetup: () => void;
  onClear: () => void;
  /** The "Save to" control, provided by the app. */
  saveTo: React.ReactNode;
  /** Short messages for the person (saved, couldn't save). */
  onNotify: (text: string) => void;
  onProblem: (text: string) => void;
}) {
  const [mode, setModeState] = useState<Mode>(initialMode);
  const [moreOpen, setMoreOpen] = useState(true);
  const [fullScreen, setFullScreen] = useState(false);
  const set = (changes: Partial<SongRequest>) =>
    onChange({ ...request, ...changes });
  const lyricsHistory = useUndo(request.lyrics, (lyrics) => set({ lyrics }));
  const styleHistory = useUndo(request.style, (style) => set({ style }));
  const lyricsTools = {
    lyrics: request.lyrics,
    history: lyricsHistory,
    onError: onProblem,
  };
  function setMode(next: Mode) {
    setModeState(next);
    try {
      localStorage.setItem("aulo.mode.v1", next);
    } catch {
      /* Mode memory is a convenience. */
    }
  }
  const missing = !request.style.trim()
    ? "Describe the sound you want."
    : !request.instrumental && !request.lyrics.trim()
      ? "Add lyrics, or switch on Instrumental."
      : (tooLong(request) ?? "");
  const ready = status?.ready === true;
  const [example, setExample] = useState<number | null>(null);
  const canCreate = ready && !missing && !creating;
  const ideas = styleIdeas(0, request.style);
  const lengthWarning = request.instrumental
    ? null
    : lengthNote(request.lyrics, status?.maxSongSeconds);

  const lyricsCard = (
    <section className="field-card lyrics-card">
      <header>
        <label htmlFor="lyrics">Lyrics</label>
        {mode === "advanced" && !request.instrumental && (
          <LyricsToolbar
            {...lyricsTools}
            onFullScreen={() => setFullScreen(true)}
          />
        )}
      </header>
      <textarea
        id="lyrics"
        value={request.instrumental ? "" : request.lyrics}
        disabled={request.instrumental}
        placeholder={
          request.instrumental
            ? "Instrumental songs have no lyrics."
            : "Write the words you want sung. Aulo sings them as you write them.\n\nTip: label parts like [Verse] and [Chorus] to shape the song."
        }
        onChange={(e) => lyricsHistory.type(e.target.value)}
        onKeyDown={lyricsHistory.onKeyDown}
      />
      {lengthWarning && (
        <p className="helper length-note" role="status">
          <Info size={14} /> {lengthWarning}
        </p>
      )}
      {mode === "advanced" && !request.instrumental && (
        <span className="section-buttons" aria-label="Add a section">
          {SECTIONS.map((section) => (
            <button
              key={section}
              type="button"
              onClick={() =>
                lyricsHistory.replace(addSection(request.lyrics, section))
              }
            >
              + {section}
            </button>
          ))}
        </span>
      )}
    </section>
  );

  return (
    <section className="composer" aria-label="Create a song">
      <div className="composer-top">
        <div className="mode-switch" role="tablist" aria-label="Creation mode">
          {(["simple", "advanced"] as const).map((m) => (
            <button
              key={m}
              role="tab"
              aria-selected={mode === m}
              className={mode === m ? "selected" : ""}
              onClick={() => setMode(m)}
            >
              {m === "simple" ? "Simple" : "Advanced"}
            </button>
          ))}
        </div>
      </div>
      <div className="composer-scroll">
        {status && !status.ready && (
          <div className="readiness" role="status">
            <p>{status.message}</p>
            {(status.blocker === "models" || status.blocker === "engine") && (
              <button className="secondary" onClick={onOpenSetup}>
                Finish setup
              </button>
            )}
          </div>
        )}
        {mode === "simple" ? (
          <>
            <section className="field-card describe-card">
              <header>
                <label htmlFor="style">Song description</label>
                {freeForExample(request) && (
                  <button
                    type="button"
                    className="example-button"
                    onClick={() => {
                      const next = nextExample(example);
                      setExample(next);
                      const { title, style, lyrics } = EXAMPLES[next];
                      set({ title, style, lyrics, instrumental: false });
                    }}
                  >
                    <Lightbulb size={15} />
                    {example === null ? "Try an example" : "Another example"}
                  </button>
                )}
              </header>
              <textarea
                id="style"
                value={request.style}
                // YuE2 learned styles as short comma-separated tags, the way the
                // examples and idea chips write them, so the hint shows that form.
                placeholder="hopeful indie pop, jangly guitars, female vocal, big singalong chorus"
                onChange={(e) => set({ style: e.target.value })}
              />
              <div className="chip-row">
                {ideas.slice(0, 4).map((idea) => (
                  <button
                    key={idea}
                    type="button"
                    className="chip"
                    onClick={() =>
                      set({ style: addStyle(request.style, idea) })
                    }
                  >
                    {idea}
                  </button>
                ))}
              </div>
            </section>
            <Switch
              label="Instrumental"
              checked={request.instrumental}
              onChange={(instrumental) => set({ instrumental })}
            />
            {!request.instrumental && lyricsCard}
          </>
        ) : (
          <>
            {lyricsCard}
            <Switch
              label="Instrumental"
              checked={request.instrumental}
              onChange={(instrumental) => set({ instrumental })}
            />
            <section className="field-card styles-card">
              <header>
                <label htmlFor="style">Styles</label>
                <span
                  className="field-tools"
                  role="toolbar"
                  aria-label="Styles tools"
                >
                  <SavedPopover
                    kind="styles"
                    onPick={(saved) => styleHistory.replace(saved.text)}
                    onError={onProblem}
                  />
                  <button
                    type="button"
                    className="tool-button"
                    aria-label="Undo changes"
                    title="Undo changes"
                    disabled={!styleHistory.canUndo}
                    onClick={styleHistory.undo}
                  >
                    <Undo2 size={17} />
                  </button>
                  <button
                    type="button"
                    className="tool-button"
                    aria-label="Save styles"
                    title="Save styles"
                    disabled={!request.style.trim()}
                    onClick={() =>
                      void saveText(
                        "styles",
                        request.style,
                        request.title,
                      ).then(
                        () => onNotify("Saved to your styles."),
                        (e: unknown) =>
                          onProblem(
                            typeof e === "string"
                              ? e
                              : "These styles couldn’t be saved.",
                          ),
                      )
                    }
                  >
                    <Bookmark size={16} />
                  </button>
                  <button
                    type="button"
                    className="tool-button"
                    aria-label="Clear styles"
                    title="Clear styles"
                    disabled={!request.style}
                    onClick={() => styleHistory.replace("")}
                  >
                    <Eraser size={16} />
                  </button>
                </span>
              </header>
              <textarea
                id="style"
                value={request.style}
                placeholder="dreamy indie pop, warm analog synths, female vocal, 92 bpm"
                onChange={(e) => styleHistory.type(e.target.value)}
                onKeyDown={styleHistory.onKeyDown}
              />
            </section>
            <section className="field-card more-card">
              <button
                type="button"
                className="more-toggle"
                aria-expanded={moreOpen}
                onClick={() => setMoreOpen(!moreOpen)}
              >
                <ChevronDown size={16} />
                More options
              </button>
              {moreOpen && (
                <div className="more-options">
                  {!request.instrumental && (
                    <div className="option-row">
                      <span id="voice-label">Voice</span>
                      <div
                        className="segmented"
                        role="radiogroup"
                        aria-labelledby="voice-label"
                      >
                        {(
                          [
                            ["auto", "Auto"],
                            ["female", "Female"],
                            ["male", "Male"],
                          ] as [Vocal, string][]
                        ).map(([value, label]) => (
                          <button
                            key={value}
                            type="button"
                            role="radio"
                            aria-checked={request.vocal === value}
                            className={
                              request.vocal === value ? "selected" : ""
                            }
                            onClick={() => set({ vocal: value })}
                          >
                            {label}
                          </button>
                        ))}
                      </div>
                    </div>
                  )}
                  <Level
                    label="Weirdness"
                    hint="How adventurous each take is. Higher values surprise you more."
                    low="Safe"
                    high="Wild"
                    value={request.weirdness}
                    onChange={(weirdness) => set({ weirdness })}
                  />
                  <Level
                    label="Style influence"
                    hint="How closely the song follows your styles and lyrics."
                    low="Loose"
                    high="Strict"
                    value={request.styleInfluence}
                    onChange={(styleInfluence) => set({ styleInfluence })}
                  />
                </div>
              )}
            </section>
            <label className="title-field">
              <Music2 size={16} />
              <input
                aria-label="Song title"
                placeholder="Song title (optional)"
                maxLength={120}
                value={request.title}
                onChange={(e) => set({ title: e.target.value })}
              />
            </label>
          </>
        )}
        {request.instrumental && (
          <p className="soft-note">
            Aulo writes the music without a vocal part, so most takes have no
            voice. One can still slip in now and then, most often in ambient,
            EDM and epic styles. If you hear one, create the song again.
          </p>
        )}
      </div>
      {saveTo}
      <footer className="composer-actions">
        <button
          className="clear-button"
          aria-label="Clear the form"
          title="Clear the form"
          disabled={!request.style && !request.lyrics && !request.title}
          onClick={onClear}
        >
          <Eraser size={17} />
        </button>
        <button
          className="create-button"
          aria-label="Create song"
          disabled={!canCreate}
          title={!ready ? (status?.message ?? STARTING) : missing || undefined}
          onClick={onCreate}
        >
          {creating ? (
            <LoaderCircle size={18} className="spin" />
          ) : (
            <WandSparkles size={18} />
          )}
          Create
        </button>
      </footer>
      {ready && missing && <p className="composer-hint">{missing}</p>}
      {status === null && (
        // Every launch starts the music engine once before Create can say yes. It is
        // quick on a warm computer and can take a few minutes the first time.
        <p className="composer-hint starting" role="status">
          <LoaderCircle size={13} className="spin" />
          {STARTING}
        </p>
      )}
      {fullScreen && (
        <FullScreenLyrics
          {...lyricsTools}
          onDone={() => setFullScreen(false)}
        />
      )}
    </section>
  );
}

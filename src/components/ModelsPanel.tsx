import { inspectEngine } from "../lib/core";
import { useEffect, useRef, useState } from "react";
import {
  ArrowRight,
  CheckCircle2,
  CircleHelp,
  Download,
  FolderOpen,
  LoaderCircle,
  Pause,
  ShieldCheck,
} from "lucide-react";
import { chooseModelFolder } from "../lib/hardware";
import {
  desktopModelsAvailable,
  downloadModels,
  downloadPace,
  formatBytes,
  getModelPlan,
  getModelStatus,
  modelOperationActive,
  pauseModels,
  openModelLicense,
  paceText,
  replacedBytes,
  verifyModels,
  type ModelPlan,
  type Sample,
  type ModelStatus,
} from "../lib/models";
import { Mark } from "./Brand";

export default function ModelsPanel() {
  const desktop = desktopModelsAvailable();
  const [plan, setPlan] = useState<ModelPlan | null>(null);
  const [status, setStatus] = useState<ModelStatus | null>(null);
  const [error, setError] = useState("");
  // Why this computer gets no music models, when it cannot make songs.
  const [blocked, setBlocked] = useState("");
  const [pending, setPending] = useState(false);
  const [accepted, setAccepted] = useState(false);
  const [pauseRequested, setPauseRequested] = useState(false);
  // A folder waiting for the person to agree that Aulo's own copy is deleted.
  const [replacing, setReplacing] = useState<{
    folder: string;
    bytes: number;
  } | null>(null);
  const samples = useRef<Sample[]>([]);
  useEffect(() => {
    if (!desktop) return;
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout>;
    async function poll() {
      let busy = false;
      try {
        const [nextPlan, nextStatus] = await Promise.all([
          getModelPlan(),
          getModelStatus(),
        ]);
        if (!cancelled) {
          setBlocked("");
          setPlan(nextPlan);
          setStatus(nextStatus);
          if (nextStatus.phase === "downloading") {
            samples.current = [
              ...samples.current.filter((s) => Date.now() - s.at < 30_000),
              { at: Date.now(), bytes: nextStatus.completedBytes },
            ];
          } else {
            samples.current = [];
          }
          busy = modelOperationActive(nextStatus);
          if (!modelOperationActive(nextStatus)) setPauseRequested(false);
        }
      } catch (e) {
        if (!cancelled) {
          // Never offer a download that may be the wrong set of models.
          setPlan(null);
          setBlocked(e instanceof Error ? e.message : String(e));
        }
      }
      // Live progress while preparing; an occasional check otherwise.
      if (!cancelled) timer = setTimeout(() => void poll(), busy ? 1000 : 4000);
    }
    void poll();
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [desktop]);
  async function action(fn: () => Promise<void>) {
    setPending(true);
    setError("");
    try {
      await fn();
      setStatus(await getModelStatus());
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setPending(false);
    }
  }
  async function choose() {
    await action(async () => {
      const folder = await chooseModelFolder();
      if (!folder) return;
      const bytes = await replacedBytes(folder);
      if (bytes > 0) setReplacing({ folder, bytes });
      else await verifyModels(folder);
    });
  }
  const active = modelOperationActive(status);
  const verified = status?.modelsVerified === true;
  const shortOfSpace =
    plan?.freeBytes != null && plan.freeBytes < plan.requiredFreeBytes;
  const percent = status?.totalBytes
    ? Math.min(
        100,
        Math.floor((status.completedBytes / status.totalBytes) * 100),
      )
    : 0;
  const retryVerify =
    (status?.phase === "paused" ||
      status?.phase === "failed" ||
      status?.phase === "unverified") &&
    status.operation === "verify" &&
    !!status.modelRoot;
  // The models being checked are Aulo's own download, not a folder the person chose.
  const ownDownload = !!plan && status?.modelRoot === plan.destination;
  const downloading = status?.operation === "download";
  const pace =
    status?.phase === "downloading"
      ? downloadPace(samples.current, status.totalBytes)
      : null;
  const label = verified
    ? "Ready"
    : status?.phase === "unverified"
      ? "Needs a check"
      : active
        ? downloading
          ? "Downloading"
          : "Checking"
        : status?.phase === "paused"
          ? "Paused"
          : status?.phase === "failed"
            ? "Needs attention"
            : "Not downloaded";
  return (
    <div className="models-panel">
      <div className="model-card">
        <div className="model-symbol">
          <Mark />
        </div>
        <section>
          <h3>Music models</h3>
          <p>
            {plan
              ? `${formatBytes(plan.totalBytes)} · needed once`
              : "Needed once"}
          </p>
        </section>
        <span className={`pill${verified ? " pill-ready" : ""}`}>{label}</span>
      </div>
      {!desktop ? (
        <div className="notice">
          <CircleHelp size={17} />
          <p>Open the Aulo app to download the music models.</p>
        </div>
      ) : blocked && !active ? (
        <div className="notice">
          <CircleHelp size={17} />
          <p>{blocked}</p>
        </div>
      ) : (
        <>
          {(active ||
            status?.phase === "paused" ||
            status?.phase === "failed") && (
            <div
              className={`download-progress ${status?.phase === "failed" ? "download-failed" : ""}`}
              aria-live="polite"
            >
              <div className="progress-heading">
                <span>
                  {active ? (
                    <LoaderCircle size={17} className="spin" />
                  ) : (
                    <Download size={17} />
                  )}
                  {status?.phase === "verifying" || status?.phase === "checking"
                    ? "Checking the music models"
                    : status?.phase === "retrying"
                      ? "Reconnecting…"
                      : status?.phase === "paused"
                        ? "Paused"
                        : status?.phase === "failed"
                          ? "Something went wrong"
                          : "Downloading the music models"}
                </span>
                <strong>{percent}%</strong>
              </div>
              <progress
                aria-label="Model preparation progress"
                max={100}
                value={percent}
              />
              <p>{pace ? paceText(pace) : status?.message}</p>
              {active && (
                <button
                  className="text-button"
                  disabled={pending || pauseRequested}
                  onClick={() =>
                    void action(async () => {
                      await pauseModels();
                      setPauseRequested(true);
                    })
                  }
                >
                  <Pause size={14} />
                  {pauseRequested ? "Pausing…" : "Pause"}
                </button>
              )}
            </div>
          )}
          {verified && (
            <div className="models-ready" role="status">
              <CheckCircle2 size={18} />
              <p>{status?.message || "Music models are ready."}</p>
            </div>
          )}
          {retryVerify && (
            <button
              className="primary"
              disabled={pending}
              onClick={() =>
                void action(() => verifyModels(status!.modelRoot!))
              }
            >
              <ShieldCheck size={16} />
              Check the music models
            </button>
          )}
          {/* Also after a failed check: downloading again replaces only the files that
              are missing or damaged, and is the way back when a chosen folder is gone. */}
          {!active && !verified && plan && (
            <div className="download-consent">
              {retryVerify && (
                <p className="helper">
                  {ownDownload
                    ? "If checking doesn’t help, download them again. Aulo keeps the files that are fine and replaces the rest."
                    : "If that folder is gone, Aulo can download its own copy instead."}
                </p>
              )}
              {plan.replacesOlder && !retryVerify && (
                <p className="helper">
                  This version of Aulo uses updated music models. Files that
                  haven’t changed are kept and only the rest is downloaded. The
                  older copy, which this version can’t use, is removed when the
                  download starts, so only one set takes up space.
                </p>
              )}
              <dl>
                <div>
                  <dt>Download size</dt>
                  <dd>{formatBytes(plan.downloadBytes)}</dd>
                </div>
                <div>
                  <dt>Free space needed</dt>
                  <dd>{formatBytes(plan.requiredFreeBytes)}</dd>
                </div>
              </dl>
              <label className="license-consent">
                <input
                  type="checkbox"
                  checked={accepted}
                  onChange={(e) => setAccepted(e.target.checked)}
                />
                <span>
                  I agree to the music models’{" "}
                  <a
                    href={plan.licenseUrl}
                    onClick={(event) => {
                      event.preventDefault();
                      void openModelLicense().catch((e) => setError(String(e)));
                    }}
                  >
                    {plan.license} license
                  </a>
                  . The YuE2 team lets individual creators publish and sell
                  their songs, used responsibly. Companies need a commercial
                  license.
                </span>
              </label>
              {shortOfSpace && (
                <p className="error" role="alert">
                  There isn’t enough free space. Free up some space, or choose a
                  folder that already has the music models.
                </p>
              )}
              <button
                className={retryVerify ? "secondary" : "primary"}
                disabled={!accepted || pending || shortOfSpace}
                onClick={() => void action(() => downloadModels(accepted))}
              >
                <Download size={16} />
                {retryVerify
                  ? ownDownload
                    ? "Download them again"
                    : "Download Aulo’s own copy"
                  : status?.phase === "paused" &&
                      status.operation === "download"
                    ? "Resume download"
                    : status?.phase === "failed" &&
                        status.operation === "download"
                      ? "Try again"
                      : "Download music models"}
              </button>
              <details className="storage-details">
                <summary>Where they’re saved</summary>
                <p>{plan.destination}</p>
              </details>
            </div>
          )}
          {!active && (
            <button
              className={verified ? "folder-row" : "folder-row quiet"}
              disabled={pending}
              onClick={() => void choose()}
            >
              <FolderOpen size={verified ? 19 : 15} />
              <span>
                <strong>
                  {verified
                    ? "Use a different folder"
                    : "Already have the music models?"}
                </strong>
                <small>Choose their folder and Aulo checks them first.</small>
              </span>
              {verified && <ArrowRight size={17} />}
            </button>
          )}
          {replacing && (
            <div
              className="settings-confirm"
              role="alertdialog"
              aria-label="Use the music models in this folder?"
            >
              <strong>Use the music models in this folder?</strong>
              <p>
                Once Aulo has checked them, it deletes the copy it downloaded (
                {formatBytes(replacing.bytes)}), so this computer keeps one set.
                If this folder is moved or its drive is unplugged later, Aulo
                needs to download the music models again.
              </p>
              <div className="dialog-actions">
                <button
                  className="secondary"
                  onClick={() => setReplacing(null)}
                >
                  Cancel
                </button>
                <button
                  className="danger-button"
                  onClick={() => {
                    const { folder } = replacing;
                    setReplacing(null);
                    void action(() => verifyModels(folder));
                  }}
                >
                  Use this folder
                </button>
              </div>
            </div>
          )}
          {!status && !error && !blocked && (
            <p className="helper">
              <LoaderCircle size={13} className="spin" /> Looking for the music
              models…
            </p>
          )}
          <EngineNote />
        </>
      )}
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}

/**
 * Only speaks up when part of Aulo is missing, and keeps looking: a note read once
 * would stay on screen after the engine is fine. An engine that is still starting
 * is not mentioned here; the setup step and the create panel already say so.
 */
function EngineNote() {
  const [message, setMessage] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    const look = () =>
      inspectEngine().then(
        (status) => {
          if (!active) return;
          setMessage(status.state === "not_installed" ? status.message : null);
          if (status.generationReady) return;
          timer = setTimeout(look, 10_000);
        },
        () => {
          if (active) timer = setTimeout(look, 10_000);
        },
      );
    void look();
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, []);
  return message ? (
    <div className="notice">
      <CircleHelp size={17} />
      <p>{message}</p>
    </div>
  ) : null;
}

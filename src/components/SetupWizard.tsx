import { useEffect, useState } from "react";
import {
  ArrowLeft,
  ArrowRight,
  Check,
  Cpu,
  HardDrive,
  LoaderCircle,
  MemoryStick,
  MonitorSmartphone,
  ShieldCheck,
} from "lucide-react";
import { assessHardware, detectHardware, type Hardware } from "../lib/hardware";
import { getModelStatus, desktopModelsAvailable } from "../lib/models";
import { creationStatus, type CreationStatus } from "../lib/songs";
import {
  getSettings,
  updateSettings,
  USAGE_DETAIL,
  type Settings,
} from "../lib/settings";
import { Brand } from "./Brand";
import CoverArt from "./CoverArt";
import ModelsPanel from "./ModelsPanel";

const STEPS = ["Welcome", "Your computer", "Music models"];

function graphicsLabel(hardware: Hardware | null) {
  // The card's own memory, which decides what Aulo can run on it.
  if (hardware?.gpu)
    return hardware.gpuMemoryGiB != null
      ? `${hardware.gpu} · ${Math.round(hardware.gpuMemoryGiB)} GB`
      : hardware.gpu;
  if (hardware?.platform === "macos" && hardware.arch === "aarch64")
    return "Built into your Mac";
  return hardware ? "Not found" : null;
}

/** Setup says up front that Aulo shares anonymous counts, and lets the person say no. */
function UsageChoice() {
  const [settings, setSettings] = useState<Settings | null>(null);
  useEffect(() => {
    if (!desktopModelsAvailable()) return;
    let active = true;
    getSettings().then(
      (s) => active && setSettings(s),
      () => undefined,
    );
    return () => {
      active = false;
    };
  }, []);
  if (!settings) return null;
  const toggle = () => {
    const next = { ...settings, usageStats: !settings.usageStats };
    setSettings(next);
    updateSettings(next).then(setSettings, () => setSettings(settings));
  };
  return (
    <div className="welcome-usage">
      <div>
        <strong>Share usage statistics</strong>
        <p>{USAGE_DETAIL} You can change this in Settings.</p>
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={settings.usageStats}
        aria-label="Share usage statistics"
        className={settings.usageStats ? "switch on" : "switch"}
        onClick={toggle}
      />
    </div>
  );
}

export default function SetupWizard({
  onExplore,
  initialStep = 0,
}: {
  onExplore: () => void;
  initialStep?: number;
}) {
  const [step, setStep] = useState(initialStep);
  const [hardware, setHardware] = useState<Hardware | null>(null);
  const [checking, setChecking] = useState(false);
  const [error, setError] = useState("");
  const [modelsReady, setModelsReady] = useState(false);
  // Whether songs can actually be made: models, engine and computer together.
  const [creation, setCreation] = useState<CreationStatus | null>(null);
  const assessment = assessHardware(hardware);

  async function check() {
    setChecking(true);
    setError("");
    try {
      setHardware(await detectHardware());
    } catch {
      setError("The check didn’t finish. Try again.");
    } finally {
      setChecking(false);
    }
  }
  useEffect(() => {
    if (step === 1) void check();
  }, [step]);
  // A download from an earlier visit picks up by itself: open on it, not on Welcome.
  useEffect(() => {
    if (initialStep !== 0 || !desktopModelsAvailable()) return;
    let stopped = false;
    getModelStatus()
      .then((s) => {
        if (!stopped && s.operation === "download" && s.phase !== "not_started")
          setStep((current) => (current === 0 ? 2 : current));
      })
      .catch(() => undefined);
    return () => {
      stopped = true;
    };
  }, [initialStep]);
  // The last step's main action depends on whether the models are ready.
  useEffect(() => {
    if (step !== 2 || !desktopModelsAvailable()) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    const poll = () =>
      getModelStatus()
        .then((s) => {
          if (!stopped) setModelsReady(s.modelsVerified);
        })
        .catch(() => undefined)
        .finally(() => {
          if (!stopped) timer = setTimeout(poll, 2000);
        });
    void poll();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [step]);

  // The one question that matters: can Aulo create here? The computer can rule
  // that out before the models are even downloaded.
  useEffect(() => {
    if (step !== 2 || !desktopModelsAvailable()) {
      setCreation(null);
      return;
    }
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    const poll = () =>
      creationStatus()
        .then((s) => {
          if (stopped) return;
          setCreation(s);
          if (!s.ready) timer = setTimeout(poll, 3000);
        })
        .catch(() => {
          if (!stopped) timer = setTimeout(poll, 3000);
        });
    void poll();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [step, modelsReady]);
  const canCreate = modelsReady && creation?.ready === true;
  const unsupported = creation?.blocker === "unsupported";
  // Part of Aulo is missing: installing it again is the fix, not this computer.
  const damaged = creation?.blocker === "damaged";
  const blocked = unsupported || damaged;
  // The engine is still starting. A first start on a new computer can be slow, and
  // it is tried again on its own; this is never a reason to give up on the computer.
  const starting = modelsReady && creation?.blocker === "engine";
  const finalTitle = canCreate
    ? "You’re all set"
    : damaged
      ? "Part of Aulo is missing"
      : blocked
        ? "Aulo can’t make songs here yet"
        : modelsReady
          ? "Getting ready…"
          : "Get the music models";
  const finalLead = canCreate
    ? "The music models are ready. Time to make your first song."
    : blocked
      ? `${creation?.message} You can still look around.`
      : starting
        ? "The music models are ready. Aulo is starting its music engine, which can take a few minutes the first time on a new computer. This page moves on by itself."
        : modelsReady
          ? "The music models are ready. Aulo is checking that it can make music on this computer."
          : "Aulo needs its music models once to make songs. They stay on this computer.";

  const facts: [React.ReactNode, string, string | null | undefined][] = [
    [<Cpu key="c" size={18} />, "Chip", hardware?.chip],
    [
      <MemoryStick key="m" size={18} />,
      "Memory",
      hardware ? `${Math.round(hardware.memoryGiB)} GB` : null,
    ],
    [
      <HardDrive key="d" size={18} />,
      "Free space",
      hardware?.freeDiskGiB != null
        ? `${Math.floor(hardware.freeDiskGiB)} GB`
        : null,
    ],
    [
      <MonitorSmartphone key="g" size={18} />,
      "Graphics",
      graphicsLabel(hardware),
    ],
  ];

  return (
    <div className="setup">
      <aside className="setup-hero" aria-hidden="true">
        <Brand />
        <div className="hero-covers">
          <CoverArt
            id="aulo-hero-one"
            style="synthwave night drive"
            size="lg"
          />
          <CoverArt id="aulo-hero-two" style="warm acoustic folk" size="lg" />
          <CoverArt id="aulo-hero-three" style="dreamy lo-fi" size="lg" />
        </div>
        <p className="hero-line">
          Your songs,
          <br />
          made on your computer
        </p>
      </aside>
      <main className="setup-panel">
        <div className="setup-brand">
          <Brand />
        </div>
        <ol className="steps" aria-label="Setup progress">
          {STEPS.map((label, i) => (
            <li
              key={label}
              className={i === step ? "current" : i < step ? "done" : ""}
              aria-current={i === step ? "step" : undefined}
            >
              <span className="step-dot">
                {i < step && <Check size={11} strokeWidth={3} />}
              </span>
              {label}
            </li>
          ))}
        </ol>
        <div className="setup-content" key={step}>
          {step === 0 && (
            <>
              <h1>Make music on your own computer</h1>
              <p className="lead">
                Describe a sound, add your words, and Aulo composes and sings
                the song. Your songs never leave this computer.
              </p>
              <ul className="welcome-list">
                <li>
                  <span>
                    <Cpu size={18} />
                  </span>
                  <div>
                    <strong>A quick look at your computer</strong>
                    <p>Aulo checks that it can make music here.</p>
                  </div>
                </li>
                <li>
                  <span>
                    <HardDrive size={18} />
                  </span>
                  <div>
                    <strong>The music models, once</strong>
                    <p>Downloaded a single time, chosen for this computer.</p>
                  </div>
                </li>
                <li>
                  <span>
                    <ShieldCheck size={18} />
                  </span>
                  <div>
                    <strong>Then just create</strong>
                    <p>No account, no settings, nothing to configure.</p>
                  </div>
                </li>
              </ul>
              <UsageChoice />
            </>
          )}
          {step === 1 && (
            <>
              <h1>
                {checking ? "Looking at your computer…" : assessment.title}
              </h1>
              <p className="lead">
                {checking
                  ? "This only takes a moment."
                  : assessment.description}
              </p>
              <div className="hardware-grid">
                {facts.map(([icon, label, value]) => (
                  <div key={label}>
                    {icon}
                    <span>{label}</span>
                    <strong>
                      {checking ? (
                        <LoaderCircle size={15} className="spin" />
                      ) : (
                        value || "Checked in the app"
                      )}
                    </strong>
                  </div>
                ))}
              </div>
              {!checking && (
                <button className="text-button" onClick={() => void check()}>
                  Check again
                </button>
              )}
            </>
          )}
          {step === 2 && (
            <>
              <h1>{finalTitle}</h1>
              <p className="lead">{finalLead}</p>
              {/* No models for a computer that cannot make songs: they could be the wrong set. */}
              {!unsupported && <ModelsPanel />}
            </>
          )}
          {error && (
            <p className="error" role="alert">
              {error}
            </p>
          )}
        </div>
        <footer className="setup-actions">
          {step > 0 ? (
            <button
              className="text-button"
              onClick={() => {
                setError("");
                setStep(step - 1);
              }}
            >
              <ArrowLeft size={16} /> Back
            </button>
          ) : (
            <span />
          )}
          {step < 2 ? (
            <button
              className="primary"
              disabled={checking}
              onClick={() => setStep(step + 1)}
            >
              {step === 0 ? "Get started" : "Continue"}
              <ArrowRight size={17} />
            </button>
          ) : canCreate ? (
            <button className="primary" onClick={onExplore}>
              Start creating
              <ArrowRight size={17} />
            </button>
          ) : (
            <button className="secondary" onClick={onExplore}>
              Look around first
            </button>
          )}
        </footer>
      </main>
    </div>
  );
}

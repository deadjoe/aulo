//! Which music engine this computer uses, decided from its hardware alone.
//!
//! Both engines are YUE2 // GROOVE's: GGUF (yue2.cpp, through Metal on a Mac and
//! CUDA on Windows) makes every song; PyTorch (the reference engine, on Apple
//! silicon through MPS) is kept for development builds (`AULO_FORCE_ENGINE`).
//! People never choose: a computer's hardware does not change, so the plan is the
//! same on every start and nothing about it is shown or adjustable.

use crate::Held;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use serde::Serialize;

use crate::Hardware;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    /// The reference engine: only development builds run it (`AULO_FORCE_ENGINE`).
    #[cfg_attr(not(debug_assertions), allow(dead_code))]
    Torch,
    Gguf,
}

impl Engine {
    pub fn name(self) -> &'static str {
        match self {
            Self::Torch => "torch",
            Self::Gguf => "gguf",
        }
    }

    /// What a song records as its engine, for the time the next one should take. It
    /// changes whenever an engine becomes much faster or slower, so that songs made
    /// before say nothing about it: up to Aulo 0.9.2 the GGUF engine recorded "gguf".
    pub fn pace(self) -> &'static str {
        match self {
            Self::Torch => "torch",
            Self::Gguf => "gguf-abm3",
        }
    }
}

/// The context limit yue2.cpp uses on 8 GB machines (GROOVE's SMALL_CARD_MAX_SEQ):
/// about 5.5 GB at peak instead of 8.2 GB, and songs of up to about 4.9 minutes.
pub const SMALL_CONTEXT: u32 = 12_288;

/// GROOVE's song budget: 9 000 semantic tokens at 25 per second of audio, six minutes.
const MAX_SONG_SECONDS: u32 = 360;
/// With the small context the budget leaves about 4.9 minutes (GROOVE's GGUF_ENGINE.md,
/// measured: a 4:51 song ended by itself one second under it).
const SMALL_CONTEXT_SONG_SECONDS: u32 = 290;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub engine: Engine,
    /// A smaller context for 8 GB machines; None for the full one.
    pub context_cap: Option<u32>,
    /// Whether finished songs' lyric lines can be timed (lyrics in videos).
    pub lyric_timing: bool,
}

impl Plan {
    /// About how long a song can be on this computer; longer lyrics are cut off.
    pub fn max_song_seconds(self) -> u32 {
        if self.context_cap.is_some() {
            SMALL_CONTEXT_SONG_SECONDS
        } else {
            MAX_SONG_SECONDS
        }
    }
}

/// Memory is compared by its marketed size: a "16 GB" machine reports a little less.
fn marketed(gib: f64) -> u32 {
    gib.round().max(0.0) as u32
}

/// The engine for this computer, or why it cannot make songs.
///
/// - Mac with Apple silicon, 16 GB or more: GGUF on Metal. On an M1 Max it wrote 24
///   full songs 2.2× faster per second of music than PyTorch on MPS, and a blind
///   listen of the pairs found no loss. Lyric timing runs in PyTorch on the GGUF
///   file's own AR layers (GROOVE's `gguf_lyric_model`): under a 16 GB Mac's MPS
///   limit (8.53 GiB, simulated) it timed a six-minute song with 3.7 GiB on the GPU.
/// - Mac with Apple silicon, less than 16 GB: not supported. An 8 GB Mac's Metal limit
///   (about 5.33 GiB) leaves about 0.1 GiB above the GGUF engine's measured 5.24 GiB with
///   the small context, before macOS and Aulo itself take their share.
/// - Windows with an NVIDIA card of 8 GB or more: GGUF on CUDA, the small context at 8 GB.
///   Windows uses only the GGUF engine.
pub fn plan(h: &Hardware) -> Result<Plan, &'static str> {
    match (h.platform.as_str(), h.arch.as_str()) {
        ("macos", "aarch64") => match marketed(h.memory_gi_b) {
            16.. => Ok(Plan {
                engine: Engine::Gguf,
                context_cap: None,
                lyric_timing: true,
            }),
            _ => Err(SMALL_MAC),
        },
        ("windows", "x86_64") => {
            let Some(memory) = h.gpu_memory_gi_b.map(marketed) else {
                return Err("Aulo couldn’t find an NVIDIA graphics card. If this PC has one, update its driver, then check again.");
            };
            if too_old_for_the_engine(h) {
                return Err(OLD_CARD);
            }
            if memory < 8 {
                return Err(
                    "Aulo needs an NVIDIA graphics card with at least 8 GB of memory to make music.",
                );
            }
            if driver_too_old(h) {
                return Err(OLD_DRIVER);
            }
            Ok(Plan {
                engine: Engine::Gguf,
                context_cap: (memory <= 8).then_some(SMALL_CONTEXT),
                // The Windows engine has no GPU PyTorch to time lyrics with.
                lyric_timing: false,
            })
        }
        ("macos", _) => Err("Aulo needs a Mac with Apple silicon to make music."),
        _ => Err("Aulo makes music on Macs with Apple silicon and on Windows PCs with an NVIDIA graphics card."),
    }
}

const SMALL_MAC: &str =
    "Aulo needs a Mac with Apple silicon and at least 16 GB of memory to make music.";
const OLD_CARD: &str = "Aulo needs an NVIDIA GeForce RTX 20 series or newer graphics card to make music. This PC’s graphics card is too old for Aulo’s music engine.";
const OLD_DRIVER: &str = "Your NVIDIA graphics driver is too old for Aulo. Update it with the NVIDIA app or from nvidia.com, then check again.";

/// The oldest NVIDIA cards the GGUF engine runs on: Turing (compute capability 7.5).
/// GROOVE's yue2.cpp release carries machine code for 8.0 and newer and Turing PTX
/// (compiled by the driver on first use), so older cards (GTX 10 series and before)
/// have nothing they can run.
const OLDEST_CARD: (u32, u32) = (7, 5);
/// The engine is built with CUDA 12.8. Newer cards run its machine code on any CUDA 12
/// driver (minor version compatibility, Windows 528.33); Turing compiles its PTX, which
/// needs a driver that knows CUDA 12.8 (Windows 570.65).
const OLDEST_DRIVER: (u32, u32) = (528, 33);
const OLDEST_DRIVER_TURING: (u32, u32) = (570, 65);

/// "8.6" or "566.36" as two numbers.
fn pair(text: &str) -> Option<(u32, u32)> {
    let (major, minor) = text.trim().split_once('.')?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// A card the engine has no code for. Without a reported compute capability (an old
/// driver, or a card found only through DXGI), GeForce GTX and TITAN X cards are Pascal
/// or older, except the GTX 16 series (Turing, which has too little memory anyway).
fn too_old_for_the_engine(h: &Hardware) -> bool {
    match h.gpu_compute.as_deref().and_then(pair) {
        Some(compute) => compute < OLDEST_CARD,
        None => h.gpu.as_deref().is_some_and(|name| {
            let name = name.to_uppercase();
            (name.contains("GTX") && !name.contains("GTX 16")) || name.contains("TITAN X")
        }),
    }
}

/// A driver that cannot run the engine on this card. An unknown driver is not judged.
fn driver_too_old(h: &Hardware) -> bool {
    let Some(driver) = h.gpu_driver.as_deref().and_then(pair) else {
        return false;
    };
    let turing = h.gpu_compute.as_deref().and_then(pair) == Some(OLDEST_CARD);
    driver
        < if turing {
            OLDEST_DRIVER_TURING
        } else {
            OLDEST_DRIVER
        }
}

/// Setup's heading for a reason `plan` gives, where the general one would mislead.
pub fn blocker_title(reason: &str) -> Option<&'static str> {
    match reason {
        OLD_CARD => Some("This graphics card is too old for Aulo"),
        OLD_DRIVER => Some("Update your NVIDIA graphics driver"),
        _ => None,
    }
}

/// How often a computer that could not make songs is looked at again on its own.
/// Asking runs `nvidia-smi` on Windows, which can take seconds.
const RETRY_AFTER: Duration = Duration::from_secs(30);

/// The plan worked out so far. A plan, once found, holds for the rest of the run:
/// the engine never changes under a running app. A computer that could not make
/// songs is looked at again, because a driver installed meanwhile changes the answer.
#[derive(Default)]
struct Decision(Option<(Result<Plan, &'static str>, Instant)>);

impl Decision {
    /// The plan to use now; `decide` is called only when there is none worth keeping.
    fn get(
        &mut self,
        now: Instant,
        decide: impl FnOnce() -> Result<Plan, &'static str>,
    ) -> Result<Plan, &'static str> {
        match self.0 {
            Some((Ok(plan), _)) => return Ok(plan),
            Some((Err(reason), at)) if now.duration_since(at) < RETRY_AFTER => return Err(reason),
            _ => {}
        }
        let result = decide();
        self.0 = Some((result, now));
        result
    }

    /// The person asked Aulo to check the computer again (`fresh` is what it found).
    fn recheck(&mut self, now: Instant, fresh: Result<Plan, &'static str>) {
        if !matches!(self.0, Some((Ok(_), _))) {
            self.0 = Some((fresh, now));
        }
    }
}

static DECISION: Mutex<Decision> = Mutex::new(Decision(None));

/// This computer's plan. Once found it holds for the run; until then it is looked
/// at again every `RETRY_AFTER`, and at once when the person checks again.
pub fn current() -> Result<Plan, &'static str> {
    // Development builds can try the other engine on the same computer.
    #[cfg(debug_assertions)]
    if let Ok(forced) = std::env::var("AULO_FORCE_ENGINE") {
        let engine = if forced == "gguf" {
            Engine::Gguf
        } else {
            Engine::Torch
        };
        return Ok(Plan {
            engine,
            context_cap: None,
            lyric_timing: cfg!(target_os = "macos"),
        });
    }
    DECISION.held().get(Instant::now(), || {
        plan(&crate::collect_hardware(std::env::temp_dir()))
    })
}

/// Setup's "Check again": a computer that could not make songs gets a new answer
/// from what was just found. A plan already in use is kept.
pub fn recheck(hardware: &Hardware) {
    DECISION.held().recheck(Instant::now(), plan(hardware));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mac(memory: f64) -> Hardware {
        Hardware {
            platform: "macos".into(),
            arch: "aarch64".into(),
            chip: "Apple M3".into(),
            os_version: None,
            memory_gi_b: memory,
            free_disk_gi_b: None,
            gpu: None,
            gpu_memory_gi_b: None,
            gpu_driver: None,
            gpu_compute: None,
            data_path: "/test".into(),
            blocker: None,
            blocker_title: None,
        }
    }

    fn pc(vram: Option<f64>) -> Hardware {
        Hardware {
            platform: "windows".into(),
            arch: "x86_64".into(),
            gpu: vram.map(|_| "NVIDIA GeForce RTX 4070".into()),
            gpu_memory_gi_b: vram,
            gpu_driver: vram.map(|_| "591.44".into()),
            gpu_compute: vram.map(|_| "8.9".into()),
            ..mac(32.0)
        }
    }

    fn card(name: &str, vram: f64, driver: Option<&str>, compute: Option<&str>) -> Hardware {
        Hardware {
            gpu: Some(name.into()),
            gpu_driver: driver.map(Into::into),
            gpu_compute: compute.map(Into::into),
            ..pc(Some(vram))
        }
    }

    const MAC: Plan = Plan {
        engine: Engine::Gguf,
        context_cap: None,
        lyric_timing: true,
    };
    const GGUF: Plan = Plan {
        engine: Engine::Gguf,
        context_cap: None,
        lyric_timing: false,
    };
    const GGUF_SMALL: Plan = Plan {
        engine: Engine::Gguf,
        context_cap: Some(SMALL_CONTEXT),
        lyric_timing: false,
    };

    #[test]
    fn macs_with_16_gb_or_more_use_gguf_and_time_lyrics() {
        // A 16 GB Mac reports a little under 16 GiB and still counts as 16.
        for memory in [15.6, 16.0, 18.0, 22.4, 23.6, 32.0, 64.0] {
            assert_eq!(plan(&mac(memory)), Ok(MAC), "{memory}");
        }
    }

    #[test]
    fn macs_with_less_than_16_gb_are_not_supported() {
        // 8 GB Macs leave almost no room for the engine: told before any download.
        for memory in [4.0, 7.6, 8.0, 12.0] {
            assert_eq!(plan(&mac(memory)), Err(SMALL_MAC), "{memory}");
        }
        assert!(SMALL_MAC.contains("16 GB"));
    }

    #[test]
    fn windows_only_ever_uses_gguf() {
        for vram in [8.0, 11.8, 12.0, 16.0, 24.0, 32.0] {
            assert_eq!(
                plan(&pc(Some(vram))).unwrap().engine,
                Engine::Gguf,
                "{vram}"
            );
        }
        assert_eq!(plan(&pc(Some(7.9))), Ok(GGUF_SMALL));
        assert_eq!(plan(&pc(Some(12.0))), Ok(GGUF));
        assert!(plan(&pc(Some(6.0))).unwrap_err().contains("8 GB"));
        assert!(plan(&pc(None))
            .unwrap_err()
            .contains("couldn’t find an NVIDIA"));
    }

    #[test]
    fn a_plan_once_found_never_changes_during_the_run() {
        let mut decision = Decision::default();
        let start = Instant::now();
        assert_eq!(decision.get(start, || Ok(GGUF)), Ok(GGUF));
        // Neither time nor a new check replaces it.
        let later = start + Duration::from_secs(86_400);
        assert_eq!(decision.get(later, || unreachable!()), Ok(GGUF));
        decision.recheck(later, Ok(MAC));
        decision.recheck(later, Err("no card"));
        assert_eq!(decision.get(later, || unreachable!()), Ok(GGUF));
    }

    #[test]
    fn a_computer_that_could_not_make_songs_is_looked_at_again() {
        let mut decision = Decision::default();
        let start = Instant::now();
        assert_eq!(decision.get(start, || Err("no card")), Err("no card"));
        // Not asked again straight away: that runs nvidia-smi.
        assert_eq!(
            decision.get(start + Duration::from_secs(5), || unreachable!()),
            Err("no card")
        );
        // Asked again on its own after a while...
        assert_eq!(
            decision.get(start + RETRY_AFTER, || Ok(GGUF_SMALL)),
            Ok(GGUF_SMALL)
        );
        // ...or at once when the person checks again after updating the driver.
        let mut decision = Decision::default();
        assert!(decision.get(start, || Err("no card")).is_err());
        decision.recheck(start, Ok(GGUF));
        assert_eq!(decision.get(start, || unreachable!()), Ok(GGUF));
    }

    #[test]
    fn songs_are_shorter_with_the_small_context() {
        assert_eq!(MAC.max_song_seconds(), 360);
        assert_eq!(GGUF.max_song_seconds(), 360);
        assert_eq!(GGUF_SMALL.max_song_seconds(), 290);
    }

    #[test]
    fn cards_older_than_rtx_20_are_told_plainly_before_any_download() {
        // Pascal: 8 GB and more, but no code the engine can run.
        for (name, vram) in [
            ("NVIDIA GeForce GTX 1080", 8.0),
            ("NVIDIA GeForce GTX 1080 Ti", 11.0),
        ] {
            let pascal = card(name, vram, Some("566.36"), Some("6.1"));
            assert_eq!(plan(&pascal), Err(OLD_CARD), "{name}");
        }
        // Volta has no code either.
        assert_eq!(
            plan(&card("NVIDIA TITAN V", 12.0, Some("566.36"), Some("7.0"))),
            Err(OLD_CARD)
        );
        // Found without a compute capability (old driver, or DXGI only): told by name.
        assert_eq!(
            plan(&card("NVIDIA GeForce GTX 1070", 8.0, None, None)),
            Err(OLD_CARD)
        );
        assert_eq!(
            plan(&card("NVIDIA TITAN Xp", 12.0, None, None)),
            Err(OLD_CARD)
        );
        // Turing and newer are fine, by capability or (unknown) by name.
        assert!(plan(&card(
            "NVIDIA GeForce RTX 2070",
            8.0,
            Some("572.83"),
            Some("7.5")
        ))
        .is_ok());
        assert!(plan(&card("NVIDIA GeForce RTX 3060", 12.0, None, None)).is_ok());
    }

    #[test]
    fn setup_names_an_old_card_or_driver_in_its_heading() {
        assert!(blocker_title(OLD_CARD).unwrap().contains("too old"));
        assert!(blocker_title(OLD_DRIVER).unwrap().contains("driver"));
        assert!(blocker_title(plan(&pc(Some(6.0))).unwrap_err()).is_none());
    }

    #[test]
    fn an_old_driver_asks_for_an_update_and_is_checked_again() {
        // Turing compiles the engine's PTX: it needs a CUDA 12.8 driver.
        let turing = |driver| card("NVIDIA GeForce RTX 2080", 8.0, Some(driver), Some("7.5"));
        assert_eq!(plan(&turing("566.36")), Err(OLD_DRIVER));
        assert_eq!(plan(&turing("570.65")), Ok(GGUF_SMALL));
        // Newer cards run its machine code on any CUDA 12 driver.
        let ampere = |driver| card("NVIDIA GeForce RTX 3060", 12.0, Some(driver), Some("8.6"));
        assert_eq!(plan(&ampere("566.36")), Ok(GGUF));
        assert_eq!(plan(&ampere("528.33")), Ok(GGUF));
        assert_eq!(plan(&ampere("527.56")), Err(OLD_DRIVER));
        // A driver too old to report a capability is too old for CUDA 12 as well.
        assert_eq!(
            plan(&card("NVIDIA GeForce RTX 3070", 8.0, Some("472.12"), None)),
            Err(OLD_DRIVER)
        );
        // Unknown driver (DXGI only): not judged.
        assert!(plan(&card("NVIDIA GeForce RTX 3070", 8.0, None, None)).is_ok());
        // The old-driver answer is one "Check again" can change.
        let mut decision = Decision::default();
        let start = Instant::now();
        assert!(decision.get(start, || plan(&turing("566.36"))).is_err());
        decision.recheck(start, plan(&turing("572.83")));
        assert_eq!(decision.get(start, || unreachable!()), Ok(GGUF_SMALL));
    }

    #[test]
    fn other_computers_are_told_plainly() {
        let intel = Hardware {
            arch: "x86_64".into(),
            ..mac(32.0)
        };
        assert!(plan(&intel).unwrap_err().contains("Apple silicon"));
        let linux = Hardware {
            platform: "linux".into(),
            arch: "x86_64".into(),
            ..mac(32.0)
        };
        assert!(plan(&linux).is_err());
    }
}

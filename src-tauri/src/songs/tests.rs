use super::*;
use crate::collections::DEFAULT_WORKSPACE;

fn request() -> SongRequest {
    SongRequest {
        title: "Sunday".into(),
        style: "warm piano".into(),
        lyrics: "[Verse]\nhello".into(),
        instrumental: false,
        vocal: "auto".into(),
        weirdness: 50,
        style_influence: 50,
    }
}

fn work(id: &str, state: SongState) -> Work {
    Work {
        revision: 0,
        format: crate::FormatVersion::CURRENT,
        id: id.into(),
        created_ms: 1,
        request: request(),
        favorite: false,
        state,
        stage: None,
        progress: None,
        started_ms: None,
        duration: None,
        audio_path: None,
        message: None,
        workspace: DEFAULT_WORKSPACE.into(),
        trashed_ms: None,
        seed: None,
        finished_ms: None,
        failure: None,
        expected_ms: None,
        engine: None,
        cover: None,
    }
}

const ID: &str = "0123456789abcdef0123456789abcdef";

#[test]
fn seeds_are_recorded_and_older_records_have_none() {
    assert!((0..100).all(|_| new_seed() < 1 << 31));
    let mut w = work(ID, SongState::Completed);
    let old = serde_json::to_value(&w).unwrap();
    assert!(old.get("seed").is_none());
    let back: Work = serde_json::from_value(old).unwrap();
    assert_eq!(back.seed, None);
    w.seed = Some(42);
    let json = serde_json::to_value(&w).unwrap();
    assert_eq!(json["seed"], 42);
}

#[test]
fn requests_need_a_sound_and_words_or_an_instrumental() {
    assert!(request().validate().is_ok());
    let mut r = request();
    r.style = " ".into();
    assert!(r.validate().is_err());
    let mut r = request();
    r.lyrics.clear();
    assert!(r.validate().is_err());
    r.instrumental = true;
    assert!(r.validate().is_ok());
    let mut r = request();
    r.vocal = "robot".into();
    assert!(r.validate().is_err());
    let mut r = request();
    r.weirdness = 101;
    assert!(r.validate().is_err());
}

#[test]
fn long_styles_are_accepted_without_truncation() {
    let mut r = request();
    r.style = "warm piano, ".repeat(80);
    assert!(r.validate().is_ok());
    let command = generate_command(ID, &r, 42, Path::new("/models"), Path::new("/output"));
    assert_eq!(command["style"].as_str(), Some(r.style.as_str()));
    r.lyrics = "x".repeat(16_001);
    assert!(r.validate().is_err());
}

#[test]
fn styles_past_the_limit_are_refused_and_counted_in_characters() {
    let mut r = request();
    r.style = "🎸".repeat(MAX_STYLE_CHARS);
    assert!(r.validate().is_ok());
    r.style.push('a');
    assert_eq!(
        r.validate().unwrap_err(),
        "Keep the style description under 1000 characters."
    );
}

#[test]
fn the_longest_request_fits_in_one_engine_line() {
    // Every character at its widest: a control character is six bytes once escaped.
    let mut r = request();
    r.style = "\u{1f}".repeat(MAX_STYLE_CHARS);
    r.lyrics = "\u{1f}".repeat(MAX_LYRICS_CHARS);
    assert!(r.validate().is_ok());
    // A backslash is escaped to two bytes; Windows folders are full of them.
    let long = "\\".repeat(4096);
    let command = generate_command(ID, &r, 42, Path::new(&long), Path::new(&long));
    let line = serde_json::to_string(&command).unwrap();
    let bridge =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../runtime/bridge.py"))
            .unwrap();
    let limit: usize = bridge
        .lines()
        .find_map(|l| l.strip_prefix("MAX_REQUEST_BYTES = "))
        .and_then(|v| v.replace('_', "").parse().ok())
        .expect("bridge.py names MAX_REQUEST_BYTES");
    assert!(
        line.len() < limit,
        "{} bytes and a newline > {limit}",
        line.len()
    );
    assert!(bridge.contains(&format!("MAX_STYLE_CHARS = {MAX_STYLE_CHARS}")));
    assert!(bridge.contains(&format!("MAX_LYRICS_CHARS = {MAX_LYRICS_CHARS}")));
}

#[test]
fn a_failure_without_a_song_belongs_to_the_song_in_the_engine() {
    let event = |json: &str| serde_json::from_str::<EngineEvent>(json).unwrap();
    let ours =
        format!(r#"{{"protocolVersion":4,"event":"progress","workId":"{ID}","stage":"writing"}}"#);
    assert!(concerns(&event(&ours), ID));
    let other =
        r#"{"protocolVersion":4,"event":"failed","workId":"fedcba9876543210fedcba9876543210"}"#;
    assert!(!concerns(&event(other), ID));
    assert!(concerns(
        &event(r#"{"protocolVersion":4,"event":"failed","message":"rejected"}"#),
        ID
    ));
    assert!(!concerns(
        &event(r#"{"protocolVersion":4,"event":"progress"}"#),
        ID
    ));
}

#[test]
fn try_again_replaces_only_attempts_that_did_not_finish() {
    for state in [
        SongState::Failed,
        SongState::Cancelled,
        SongState::Interrupted,
    ] {
        assert!(replaced_by_retry(&work("a", state)));
    }
    for state in [SongState::Queued, SongState::Running, SongState::Completed] {
        assert!(!replaced_by_retry(&work("a", state)));
    }
    let mut trashed = work("a", SongState::Failed);
    trashed.trashed_ms = Some(1);
    assert!(!replaced_by_retry(&trashed));
}

#[test]
fn downloads_say_which_folder_they_went_to() {
    let file = Path::new("/Users/me/Downloads/Sunday.mp3");
    assert_eq!(saved_folder_name(file).as_deref(), Some("Downloads"));
    assert_eq!(saved_folder_name(Path::new("/Sunday.mp3")), None);
}

#[test]
fn ids_are_random_lowercase_hex() {
    let id = new_id();
    assert!(valid_id(&id));
    assert_ne!(id, new_id());
    for bad in ["../etc", "ABCDEF0123456789abcdef0123456789", "abc"] {
        assert!(!valid_id(bad));
    }
}

#[test]
fn unfinished_works_are_interrupted_and_missing_audio_is_not_completed() {
    let temp = tempfile::tempdir().unwrap();
    let other = "fedcba9876543210fedcba9876543210";
    write_record(temp.path(), &work(ID, SongState::Running)).unwrap();
    write_record(temp.path(), &work(other, SongState::Completed)).unwrap();
    fs::create_dir_all(temp.path().join("not-a-work")).unwrap();
    let works = load_library(temp.path()).unwrap().songs;
    assert_eq!(works.len(), 2);
    let interrupted = works.iter().find(|w| w.id == ID).unwrap();
    assert_eq!(interrupted.state, SongState::Interrupted);
    let reloaded: Work =
        serde_json::from_slice(&fs::read(temp.path().join(ID).join(RECORD)).unwrap()).unwrap();
    assert_eq!(reloaded.state, SongState::Interrupted);
    let missing = works.iter().find(|w| w.id == other).unwrap();
    assert_eq!(missing.state, SongState::Failed);
    assert!(missing.audio_path.is_none());
}

const TONE: &[u8] = include_bytes!("tone.flac");

/// A FLAC header for 48 kHz stereo 24-bit audio of `frames` frames.
fn flac_header(frames: u64) -> Vec<u8> {
    let mut bytes = b"fLaC".to_vec();
    bytes.extend([0x80, 0, 0, 34]); // last metadata block, STREAMINFO, 34 bytes
    bytes.extend([0x10, 0x00, 0x10, 0x00, 0, 0, 0, 0, 0, 0]);
    // 20-bit rate, 3-bit channels - 1, 5-bit bits - 1, 36-bit frame count.
    let packed: u64 = (48_000 << 44) | (1 << 41) | (23 << 36) | frames;
    bytes.extend(packed.to_be_bytes());
    bytes.extend([0; 16]);
    bytes
}

#[test]
fn trash_expires_after_the_chosen_days_only() {
    let day = 24 * 60 * 60 * 1000;
    let now = 100 * day;
    let mut old = work(ID, SongState::Completed);
    old.trashed_ms = Some(now - 30 * day);
    let mut recent = work("fedcba9876543210fedcba9876543210", SongState::Completed);
    recent.trashed_ms = Some(now - 29 * day);
    let kept = work("00000000000000000000000000000001", SongState::Completed);
    assert_eq!(
        expired_trash(&[old, recent, kept], now, 30),
        vec![ID.to_string()]
    );
    // A clock set back never deletes anything early.
    let mut future = work(ID, SongState::Completed);
    future.trashed_ms = Some(now + day);
    assert!(expired_trash(&[future], now, 30).is_empty());
}

#[test]
fn the_engine_stays_loaded_only_as_long_as_settings_say() {
    assert_eq!(idle_limit(false), Some(Duration::from_secs(600)));
    assert_eq!(idle_limit(true), None);
    assert_eq!(
        idle_wait(true, false, false),
        IdleWait::For(Duration::from_secs(600))
    );
    assert_eq!(idle_wait(true, false, true), IdleWait::UntilWoken);
    // Free up memory now wins over keeping it loaded.
    assert_eq!(idle_wait(true, true, true), IdleWait::Unload);
    // Nothing loaded: a stale release request is simply dropped.
    assert_eq!(idle_wait(false, true, false), IdleWait::UntilWoken);
}

#[test]
fn changes_that_cannot_be_saved_are_undone() {
    let temp = tempfile::tempdir().unwrap();
    let mut w = work(ID, SongState::Completed);
    save_change(temp.path(), &mut w, |w| w.favorite = true).unwrap();
    assert!(w.favorite);
    // A library folder that cannot hold the record, like a full or read-only disk.
    let blocked = temp.path().join("blocked");
    fs::write(&blocked, b"").unwrap();
    let error = save_change(&blocked, &mut w, |w| w.request.title = "Lost".into()).unwrap_err();
    assert!(error.contains("couldn’t save"));
    assert_eq!(w.request.title, "Sunday");
    assert!(w.favorite);
}

#[test]
fn finished_audio_whose_record_was_not_saved_is_recovered() {
    let temp = tempfile::tempdir().unwrap();
    let other = "fedcba9876543210fedcba9876543210";
    for id in [ID, other] {
        write_record(temp.path(), &work(id, SongState::Running)).unwrap();
        fs::write(temp.path().join(id).join("audio.flac"), TONE).unwrap();
    }
    // The engine was still writing this one.
    fs::write(temp.path().join(other).join("pending.json"), b"{}").unwrap();
    let works = load_library(temp.path()).unwrap().songs;
    let recovered = works.iter().find(|w| w.id == ID).unwrap();
    assert_eq!(recovered.state, SongState::Completed);
    assert_eq!(recovered.duration, Some(0.02));
    assert!(recovered.audio_path.is_some());
    let unfinished = works.iter().find(|w| w.id == other).unwrap();
    assert_eq!(unfinished.state, SongState::Interrupted);
}

#[test]
fn completed_works_with_audio_are_playable() {
    let temp = tempfile::tempdir().unwrap();
    write_record(temp.path(), &work(ID, SongState::Completed)).unwrap();
    fs::write(temp.path().join(ID).join("audio.flac"), TONE).unwrap();
    let works = load_library(temp.path()).unwrap().songs;
    assert!(works[0]
        .audio_path
        .as_deref()
        .unwrap()
        .ends_with("audio.flac"));
}

#[test]
fn events_update_progress_and_completion_requires_real_audio() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path();
    let mut w = work(ID, SongState::Running);
    let progress = parse_event(
        br#"{"protocolVersion":4,"event":"progress","stage":"rendering","completed":3,"total":32}"#,
    )
    .unwrap();
    assert!(apply_event(&mut w, &progress, folder));
    assert_eq!(w.stage.as_deref(), Some("rendering"));
    assert_eq!(
        w.progress,
        Some(Progress {
            completed: 3,
            total: 32
        })
    );
    let unknown =
        parse_event(br#"{"protocolVersion":4,"event":"progress","stage":"hacking"}"#).unwrap();
    assert!(!apply_event(&mut w, &unknown, folder));
    let done = parse_event(
        br#"{"protocolVersion":4,"event":"completed","work":{"audio":"audio.flac","duration":0.02}}"#,
    )
    .unwrap();
    assert!(!apply_event(&mut w, &done, folder));
    assert_eq!(w.state, SongState::Running);
    fs::write(folder.join("audio.flac"), TONE).unwrap();
    fs::write(folder.join("pending.json"), b"{}").unwrap();
    assert!(!apply_event(&mut w, &done, folder));
    fs::remove_file(folder.join("pending.json")).unwrap();
    assert!(apply_event(&mut w, &done, folder));
    assert_eq!(w.state, SongState::Completed);
    assert_eq!(w.duration, Some(0.02));
    assert!(parse_event(br#"{"protocolVersion":2,"event":"failed"}"#).is_none());
}

#[cfg(unix)]
fn fixture_engine(dir: &Path, body: &str) -> std::process::Command {
    use std::os::unix::fs::PermissionsExt;
    let fixture = dir.join("engine");
    fs::write(&fixture, format!("#!/bin/sh\n{body}")).unwrap();
    fs::set_permissions(&fixture, fs::Permissions::from_mode(0o700)).unwrap();
    let mut command = std::process::Command::new(&fixture);
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    command
}

#[cfg(unix)]
#[test]
fn engine_process_serves_commands_and_streams_events() {
    let dir = tempfile::tempdir().unwrap();
    let captured = dir.path().join("commands");
    let command = fixture_engine(
        dir.path(),
        &format!(
            "read first; echo \"$first\" > '{0}'\necho noise\necho '{{\"protocolVersion\":4,\"event\":\"ready\"}}'\nread cmd; echo \"$cmd\" >> '{0}'\necho '{{\"protocolVersion\":4,\"event\":\"progress\",\"stage\":\"writing\",\"workId\":\"{1}\"}}'\nread done; echo \"$done\" >> '{0}'\n",
            captured.display(),
            ID
        ),
    );
    let process =
        EngineProcess::start(command, None, 4, Duration::from_secs(5), || false).expect("ready");
    process
        .send(&generate_command(
            ID,
            &request(),
            7,
            Path::new("/m"),
            Path::new("/o"),
        ))
        .unwrap();
    match process.next(Duration::from_secs(5)).unwrap() {
        Output::Event(event) => {
            assert_eq!(event.stage.as_deref(), Some("writing"));
            assert_eq!(event.work_id.as_deref(), Some(ID));
        }
        Output::Closed => panic!("closed early"),
    }
    process.shutdown(Duration::from_secs(5));
    let lines = fs::read_to_string(captured).unwrap();
    assert!(lines.contains("\"operation\":\"serve\""));
    assert!(lines.contains("\"operation\":\"generate\""));
    assert!(lines.contains("\"seed\":7"));
    assert!(lines.contains("\"operation\":\"shutdown\""));
}

#[cfg(unix)]
#[test]
fn engines_that_never_become_ready_are_stopped() {
    let dir = tempfile::tempdir().unwrap();
    for body in ["exit 1\n", "exec sleep 30\n"] {
        let started = std::time::Instant::now();
        let command = fixture_engine(dir.path(), body);
        assert!(
            EngineProcess::start(command, None, 4, Duration::from_millis(300), || false).is_err()
        );
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}

#[cfg(unix)]
#[test]
fn a_crashed_engine_reports_closed_output() {
    let dir = tempfile::tempdir().unwrap();
    let command = fixture_engine(
        dir.path(),
        "read first\necho '{\"protocolVersion\":4,\"event\":\"ready\"}'\nexit 3\n",
    );
    let process = EngineProcess::start(command, None, 4, Duration::from_secs(5), || false).unwrap();
    assert!(matches!(
        process.next(Duration::from_secs(5)),
        Ok(Output::Closed)
    ));
}

struct Live {
    process: EngineProcess,
    output: PathBuf,
    models: PathBuf,
}

fn live_engine() -> Live {
    let python = PathBuf::from(std::env::var_os("AULO_DEV_PYTHON").expect("Set AULO_DEV_PYTHON"));
    let models = PathBuf::from(std::env::var_os("AULO_DEV_MODELS").expect("Set AULO_DEV_MODELS"));
    let output = PathBuf::from(std::env::var_os("AULO_DEV_OUTPUT").expect("Set AULO_DEV_OUTPUT"));
    fs::create_dir_all(&output).unwrap();
    let script = engine::bridge_script().unwrap();
    let mut command = engine::bridge_command(&python, script.path());
    command.env("YUE2_GROOVE_GGUF", models.join("gguf"));
    command.stderr(File::create(output.join("engine.log")).unwrap());
    let process = EngineProcess::start(
        command,
        Some(script),
        engine::PROTOCOL_VERSION,
        ENGINE_START,
        || false,
    )
    .unwrap();
    Live {
        process,
        output,
        models,
    }
}

fn live_song(live: &Live, cancel_at: Option<&str>) -> (Vec<EngineEvent>, PathBuf, f64) {
    let id = new_id();
    let mut r = request();
    r.style = "warm acoustic folk, gentle guitar, female vocal".into();
    r.lyrics = "[Verse]\nMorning light across the kitchen floor\nCoffee warm and nothing more\n[Chorus]\nSlow down, slow down, Sunday".into();
    let started = std::time::Instant::now();
    live.process
        .send(&generate_command(&id, &r, 11, &live.models, &live.output))
        .unwrap();
    let mut events = Vec::new();
    loop {
        let Output::Event(event) = live.process.next(ENGINE_WATCHDOG).unwrap() else {
            panic!("engine closed");
        };
        if cancel_at.is_some() && event.stage.as_deref() == cancel_at {
            live.process
                .send(&serde_json::json!({"operation": "cancel", "workId": id}))
                .unwrap();
        }
        let terminal = matches!(event.event.as_str(), "completed" | "cancelled" | "failed");
        eprintln!(
            "{:?} {:?} {:?}",
            event.event,
            event.stage,
            started.elapsed()
        );
        events.push(event);
        if terminal {
            break;
        }
    }
    (
        events,
        live.output.join(id),
        started.elapsed().as_secs_f64(),
    )
}

#[test]
#[ignore = "Generates two real songs with one resident development engine"]
fn live_engine_generates_again_after_cancellation() {
    let live = live_engine();
    let (events, folder, first) = live_song(&live, None);
    let mut w = work(
        folder.file_name().unwrap().to_str().unwrap(),
        SongState::Running,
    );
    assert!(apply_event(&mut w, events.last().unwrap(), &folder));
    assert_eq!(w.state, SongState::Completed);
    let (events, _, cancelled) = live_song(&live, Some("performing"));
    assert_eq!(events.last().unwrap().event, "cancelled");
    let (events, folder, second) = live_song(&live, None);
    let mut w = work(
        folder.file_name().unwrap().to_str().unwrap(),
        SongState::Running,
    );
    assert!(apply_event(&mut w, events.last().unwrap(), &folder));
    eprintln!("first {first:.1}s, cancelled after {cancelled:.1}s, second {second:.1}s");
    live.process.shutdown(Duration::from_secs(20));
}

#[test]
fn flac_export_copies_the_original_and_replaces_only_when_done() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("audio.flac");
    fs::write(&source, b"original").unwrap();
    let destination = dir.path().join("Song.flac");
    fs::write(&destination, b"old").unwrap();
    export_audio(
        &source,
        AudioFormat::Flac,
        &destination,
        &Default::default(),
    )
    .unwrap();
    assert_eq!(fs::read(&destination).unwrap(), b"original");
    let leftovers = fs::read_dir(dir.path())
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".aulo-")
        })
        .count();
    assert_eq!(leftovers, 0);
}

#[test]
fn failed_conversions_leave_the_destination_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("audio.flac");
    fs::write(&source, b"not audio").unwrap();
    let destination = dir.path().join("Song.mp3");
    fs::write(&destination, b"keep").unwrap();
    assert!(export_audio(&source, AudioFormat::Mp3, &destination, &Default::default()).is_err());
    assert_eq!(fs::read(&destination).unwrap(), b"keep");
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "Converts a real song produced by the music engine"]
fn live_exports_every_format() {
    let source = PathBuf::from(std::env::var_os("AULO_DEV_FLAC").expect("Set AULO_DEV_FLAC"));
    let dir = tempfile::tempdir().unwrap();
    let dir = std::env::var_os("AULO_DEV_EXPORT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| dir.path().to_path_buf());
    for format in [
        AudioFormat::M4a,
        AudioFormat::Mp3,
        AudioFormat::Wav,
        AudioFormat::Flac,
    ] {
        let destination = dir.join(format!("Song.{}", format.extension()));
        let started = std::time::Instant::now();
        export_audio(&source, format, &destination, &Default::default()).unwrap();
        let size = fs::metadata(&destination).unwrap().len();
        eprintln!("{format:?}: {size} bytes in {:?}", started.elapsed());
        assert!(size > 100_000);
    }
}

#[test]
fn finishing_settles_only_songs_the_engine_left_active() {
    let mut done = work(ID, SongState::Completed);
    finish(&mut done, &Err("engine_stopped"), false);
    assert_eq!(done.state, SongState::Completed);

    let mut stopped = work(ID, SongState::Running);
    stopped.stage = Some("performing".into());
    finish(&mut stopped, &Err("engine_stopped"), true);
    assert_eq!(stopped.state, SongState::Cancelled);
    assert!(stopped.stage.is_none() && stopped.message.is_none());
    assert!(stopped.finished_ms.is_some());

    let mut crashed = work(ID, SongState::Running);
    crashed.stage = Some("performing".into());
    finish(&mut crashed, &Err("engine_stopped"), false);
    assert_eq!(crashed.state, SongState::Failed);
    assert_eq!(crashed.failure.as_deref(), Some("engine_stopped"));
    assert_eq!(
        crashed.message.as_deref(),
        Some("The music engine stopped unexpectedly. Try creating this song again.")
    );
    // Where it stopped stays on record for the problem report.
    assert_eq!(crashed.stage.as_deref(), Some("performing"));

    let mut silent = work(ID, SongState::Running);
    finish(&mut silent, &Ok(()), false);
    assert_eq!(silent.state, SongState::Failed);
    assert_eq!(silent.failure.as_deref(), Some("unknown"));
    assert!(silent
        .message
        .as_deref()
        .unwrap()
        .contains("problem report"));
}

#[test]
fn each_engine_failure_says_what_to_do_and_unknown_reasons_stay_unknown() {
    let event = |reason: &str| {
        parse_event(
            format!(
                r#"{{"protocolVersion":{},"event":"failed","workId":"{ID}","reason":"{reason}"}}"#,
                crate::engine::PROTOCOL_VERSION
            )
            .as_bytes(),
        )
        .unwrap()
    };
    let folder = Path::new("/nowhere");
    let mut messages = std::collections::HashSet::new();
    for reason in ENGINE_FAILURES {
        let mut w = work(ID, SongState::Running);
        assert!(apply_event(&mut w, &event(reason), folder));
        assert_eq!(w.state, SongState::Failed);
        assert_eq!(w.failure.as_deref(), Some(reason));
        messages.insert(w.message.unwrap());
    }
    // Every reason has its own message.
    assert_eq!(messages.len(), ENGINE_FAILURES.len());
    let mut w = work(ID, SongState::Running);
    apply_event(&mut w, &event("rm -rf"), folder);
    assert_eq!(w.failure.as_deref(), Some("unknown"));
}

#[test]
fn older_records_without_timing_or_reason_still_load() {
    let mut value = serde_json::to_value(work(ID, SongState::Failed)).unwrap();
    assert!(value.get("failure").is_none() && value.get("finishedMs").is_none());
    value["failure"] = "out_of_memory".into();
    let w: Work = serde_json::from_value(value).unwrap();
    assert_eq!(w.failure.as_deref(), Some("out_of_memory"));
}

#[test]
fn song_state_keeps_its_lowercase_file_format() {
    let json = serde_json::to_value(work(ID, SongState::Interrupted)).unwrap();
    assert_eq!(json["state"], "interrupted");
    let parsed: Work = serde_json::from_value(json).unwrap();
    assert_eq!(parsed.state, SongState::Interrupted);
}

#[test]
fn records_without_a_workspace_belong_to_my_workspace() {
    let mut json = serde_json::to_value(work(ID, SongState::Completed)).unwrap();
    json.as_object_mut().unwrap().remove("workspace");
    let parsed: Work = serde_json::from_value(json).unwrap();
    assert_eq!(parsed.workspace, DEFAULT_WORKSPACE);
}

#[test]
fn saved_files_always_end_in_their_format() {
    assert_eq!(
        with_extension(PathBuf::from("/Users/me/Music/Sunday.mp3"), "mp3"),
        PathBuf::from("/Users/me/Music/Sunday.mp3")
    );
    assert_eq!(
        with_extension(PathBuf::from("/Users/me/Music/Sunday.MP3"), "mp3"),
        PathBuf::from("/Users/me/Music/Sunday.MP3")
    );
    assert_eq!(
        with_extension(PathBuf::from("/Users/me/Music/Sunday"), "wav"),
        PathBuf::from("/Users/me/Music/Sunday.wav")
    );
    assert_eq!(
        with_extension(PathBuf::from("/Users/me/Music/Sunday.v2"), "flac"),
        PathBuf::from("/Users/me/Music/Sunday.v2.flac")
    );
}

#[test]
fn a_completed_name_never_replaces_a_file_the_save_window_did_not_ask_about() {
    let dir = tempfile::tempdir().unwrap();
    let typed = dir.path().join("foo");
    assert_eq!(
        checked_destination(typed.clone(), "wav").unwrap(),
        dir.path().join("foo.wav")
    );
    fs::write(dir.path().join("foo.wav"), b"keep").unwrap();
    let error = checked_destination(typed, "wav").unwrap_err();
    assert!(error.contains("“foo.wav” is already there"));
    assert_eq!(fs::read(dir.path().join("foo.wav")).unwrap(), b"keep");
    // A name the window showed in full was confirmed there, so it may be replaced.
    assert_eq!(
        checked_destination(dir.path().join("foo.wav"), "wav").unwrap(),
        dir.path().join("foo.wav")
    );
}

#[test]
fn the_usual_time_comes_from_the_last_songs_this_computer_finished() {
    let done = |finished: u64, run: u64| Work {
        started_ms: Some(finished - run),
        finished_ms: Some(finished),
        ..work(ID, SongState::Completed)
    };
    assert_eq!(typical_run_ms(&[], None), None);
    // Failed songs and songs without timing (older records) do not count.
    let failed = Work {
        started_ms: Some(1),
        finished_ms: Some(999_999),
        ..work(ID, SongState::Failed)
    };
    assert_eq!(
        typical_run_ms(&[failed.clone(), work(ID, SongState::Completed)], None),
        None
    );
    let works = [
        done(1_000_000, 900_000), // oldest: left out
        done(2_000_000, 200_000),
        done(3_000_000, 180_000),
        done(4_000_000, 600_000), // first song after a start: slower
        done(5_000_000, 190_000),
        done(6_000_000, 210_000),
        failed,
    ];
    assert_eq!(typical_run_ms(&works, None), Some(200_000));
}

#[test]
fn the_expected_time_follows_the_length_of_the_lyrics() {
    let lyrics = |lines: usize| {
        let mut text = String::from("[Verse]\n");
        for i in 0..lines {
            text.push_str(&format!("line {i}\n"));
        }
        text
    };
    // 20 lines: 96 s estimated; it came out 120 s long and took 600 s (5 s per second).
    let made = |finished: u64, lines: usize, duration: f64, run: u64, instrumental: bool| Work {
        started_ms: Some(finished - run),
        finished_ms: Some(finished),
        duration: Some(duration),
        request: SongRequest {
            lyrics: lyrics(lines),
            instrumental,
            ..request()
        },
        ..work(ID, SongState::Completed)
    };
    let works = [
        made(1_000_000, 20, 120.0, 600_000, false),
        made(2_000_000, 20, 120.0, 600_000, false),
        made(3_000_000, 0, 150.0, 750_000, true),
    ];
    let ask = |lines: usize, instrumental: bool| SongRequest {
        lyrics: lyrics(lines),
        instrumental,
        ..request()
    };
    assert_eq!(estimated_seconds(&lyrics(20)), 96.0);
    // More lines, more music, more time: 40 lines are 186 s estimated, 232.5 s made.
    assert_eq!(
        expected_run_ms(&works, None, &ask(20, false), None),
        Some(600_000)
    );
    assert_eq!(
        expected_run_ms(&works, None, &ask(40, false), None),
        Some(1_162_500)
    );
    // Never longer than this computer makes a song.
    assert_eq!(
        expected_run_ms(&works, None, &ask(200, false), Some(360)),
        Some(1_800_000)
    );
    // Instrumentals are as long as the last ones were.
    assert_eq!(
        expected_run_ms(&works, None, &ask(0, true), None),
        Some(750_000)
    );
    // Without a measure, the usual time; without any song, nothing.
    let older = [Work {
        duration: None,
        ..made(1_000_000, 20, 1.0, 300_000, false)
    }];
    assert_eq!(
        expected_run_ms(&older, None, &ask(40, false), None),
        Some(300_000)
    );
    assert_eq!(expected_run_ms(&[], None, &ask(40, false), None), None);
}

#[test]
fn another_engines_pace_never_sets_the_expected_time() {
    let made = |finished: u64, engine: &str, duration: f64, run: u64| Work {
        started_ms: Some(finished - run),
        finished_ms: Some(finished),
        duration: Some(duration),
        engine: Some(engine.into()),
        request: SongRequest {
            instrumental: true,
            ..request()
        },
        ..work(ID, SongState::Completed)
    };
    let ask = SongRequest {
        instrumental: true,
        ..request()
    };
    // Four songs by the engine Aulo used before, 5 s of work per second of music.
    let mut works: Vec<Work> = (1..=4)
        .map(|n| made(n * 10_000_000, "torch", 200.0, 1_000_000))
        .collect();
    // After the upgrade there is nothing to go by yet, so nothing is promised.
    assert_eq!(expected_run_ms(&works, Some("gguf"), &ask, None), None);
    assert_eq!(typical_run_ms(&works, Some("gguf")), None);
    // One song is enough: its pace, with the length that all the songs had.
    works.push(made(50_000_000, "gguf", 240.0, 600_000));
    assert_eq!(
        expected_run_ms(&works, Some("gguf"), &ask, None),
        Some(500_000)
    );
    assert_eq!(typical_run_ms(&works, Some("gguf")), Some(600_000));
    // The same engine after it became much faster starts over too.
    let faster = crate::plan::Engine::Gguf.pace();
    assert_eq!(expected_run_ms(&works, Some(faster), &ask, None), None);
    works.push(made(60_000_000, faster, 240.0, 180_000));
    assert_eq!(
        expected_run_ms(&works, Some(faster), &ask, None),
        Some(150_000)
    );
}

#[test]
fn songs_from_before_engines_were_recorded_take_it_from_grooves_record() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut w = work(ID, SongState::Failed);
    w.started_ms = Some(1);
    w.finished_ms = Some(2);
    write_record(root, &w).unwrap();
    let engine = || load_library(root).unwrap().songs[0].engine.clone();
    assert_eq!(engine(), None);
    fs::write(root.join(ID).join("config.json"), "not json").unwrap();
    assert_eq!(engine(), None);
    fs::write(root.join(ID).join("config.json"), r#"{"backend":"gguf"}"#).unwrap();
    assert_eq!(engine().as_deref(), Some("gguf"));
}

#[test]
fn bridge_failures_survive_the_wire_and_reach_the_right_song() {
    let python = if cfg!(windows) { "python" } else { "python3" };
    let output = Command::new(python)
        .args(["-B", "../runtime/tests/emit_failures.py"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    let mut lines = text.lines();
    assert_eq!(
        parse_event(lines.next().unwrap().as_bytes()).unwrap().event,
        "ready"
    );
    let expected = [
        "lyrics_too_long",
        "out_of_memory",
        "graphics_driver",
        "models_damaged",
        "engine_damaged",
        "folder_name",
        "unknown",
    ];
    assert_eq!(expected.len(), ENGINE_FAILURES.len());
    for reason in expected {
        let event = parse_event(lines.next().unwrap().as_bytes()).unwrap();
        assert_eq!(event.work_id.as_deref(), Some(ID));
        assert_eq!(event.reason.as_deref(), Some(reason));
        let mut song = work(ID, SongState::Running);
        assert!(apply_event(&mut song, &event, Path::new(".")));
        assert_eq!(song.state, SongState::Failed);
        assert_eq!(song.failure.as_deref(), Some(reason));
        assert_eq!(song.message.as_deref(), Some(failure_message(reason)));
    }
    assert!(lines.next().is_none());
}

#[test]
fn a_slow_engine_start_is_not_a_damaged_install_or_an_unsupported_computer() {
    assert_eq!(creation_blocker("unavailable"), "engine");
    assert_eq!(creation_blocker("not_installed"), "damaged");
    assert_eq!(creation_blocker("unsupported"), "unsupported");
}

#[test]
fn claimed_song_blocks_unload_before_engine_start() {
    let s = SongService::default();
    {
        let mut state = s.0 .0.held();
        state.queue.push_back(ID.into());
        state.works.push(work(ID, SongState::Queued));
        assert!(matches!(state.claim(), Some(Job::Song(_))));
    }
    assert!(s.making_songs());
    assert!(s.unload_engine().is_err());
    s.request_cancel(ID);
    s.request_cancel("stale");
    assert_eq!(s.0 .0.held().cancel_id.as_deref(), Some(ID));
}
#[test]
fn corrupt_file_is_not_a_playable_song() {
    let t = tempfile::tempdir().unwrap();
    write_record(t.path(), &work(ID, SongState::Completed)).unwrap();
    for bytes in [
        b"fixture".as_slice(),
        &[],
        &flac_header(960),
        &TONE[..TONE.len() - 8],
    ] {
        fs::write(t.path().join(ID).join("audio.flac"), bytes).unwrap();
        assert!(load_library(t.path()).unwrap().songs[0]
            .audio_path
            .is_none());
    }
}

#[test]
fn recovery_never_rewrites_a_future_record() {
    let dir = tempfile::tempdir().unwrap();
    let mut song = work(ID, SongState::Running);
    song.format = crate::FormatVersion(2);
    write_record(dir.path(), &song).unwrap();
    let path = dir.path().join(ID).join(RECORD);
    let bytes = fs::read(&path).unwrap();
    let snapshot = load_library(dir.path()).unwrap();
    assert!(snapshot.songs.is_empty());
    assert!(snapshot.warning.unwrap().contains("different version"));
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn failed_index_save_does_not_resurrect_removed_songs() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = State::default();
    state.works.push(work(ID, SongState::Completed));
    let ids = vec![ID.to_owned()];
    state
        .collections
        .create_playlist("p".into(), "List", 1)
        .unwrap();
    state.collections.add_to_playlist("p", &ids).unwrap();
    let bad_root = dir.path().join("file");
    fs::write(&bad_root, b"not a folder").unwrap();
    assert!(state.forget_deleted(&bad_root, &ids).is_err());
    assert!(state.works.is_empty());
    assert!(state.collections.playlists[0].song_ids.is_empty());
}

fn timing_channel() -> tauri::ipc::Channel<bool> {
    tauri::ipc::Channel::new(|_| Ok(()))
}

#[test]
fn busy_export_does_not_queue_without_consent_and_cancel_only_removes_its_waiter() {
    let service = SongService::default();
    let mut s = service.0 .0.held();
    s.current = Some("new".into());
    assert!(s
        .request_timing(ID, "skip", false, timing_channel())
        .is_none());
    assert!(s.lyrics.is_empty());
    let first = s
        .request_timing(ID, "first", true, timing_channel())
        .unwrap();
    let second = s
        .request_timing(ID, "second", true, timing_channel())
        .unwrap();
    drop(s);
    service.stop_waiting("first");
    assert!(first.recv_timeout(Duration::from_millis(100)).is_err());
    let mut s = service.0 .0.held();
    assert_eq!(s.current.as_deref(), Some("new"));
    assert!(s.cancel_id.is_none());
    s.current = None;
    s.queue.push_back("another".into());
    let Some(Job::Lyrics(job)) = s.claim() else {
        panic!("expected export")
    };
    s.finish_timing(job, Ok(()));
    assert_eq!(second.try_recv(), Ok(Ok(())));
    assert!(matches!(s.claim(), Some(Job::Song(_))));
}

#[test]
fn background_timing_yields_to_creation_and_serves_a_joining_export() {
    let mut s = State::default();
    s.works.push(work(ID, SongState::Completed));
    s.prepare_lyrics(ID.into());
    s.queue.push_back("next".into());
    assert!(matches!(s.claim(), Some(Job::Song(_))));
    s.current = None;
    let Some(Job::Lyrics(job)) = s.claim() else {
        panic!("expected background timing")
    };
    let answer = s
        .request_timing(ID, "export", false, timing_channel())
        .unwrap();
    s.finish_timing(job, Err("lyrics_failed"));
    assert_eq!(answer.try_recv(), Ok(Err("lyrics_failed")));
    assert_eq!(s.works[0].state, SongState::Completed);
    assert!(s.claim().is_none());
}

#[test]
fn prefetch_only_runs_for_completed_vocals_still_in_the_library() {
    let mut s = State::default();
    s.works.push(work(ID, SongState::Failed));
    s.prepare_lyrics(ID.into());
    s.works[0].state = SongState::Completed;
    s.works[0].request.instrumental = true;
    s.prepare_lyrics(ID.into());
    assert!(s.prefetch.is_empty());
    s.works[0].request.instrumental = false;
    s.prepare_lyrics(ID.into());
    s.works[0].trashed_ms = Some(42);
    assert!(s.claim().is_none());
}

#[cfg(unix)]
#[test]
fn cancelling_a_silent_start_reaps_the_process_and_spares_the_next_job() {
    let dir = tempfile::tempdir().unwrap();
    let service = SongService::default();
    let mut state = service.0 .0.held();
    state.queue.extend([ID.to_string(), "next".to_string()]);
    assert!(matches!(state.claim(), Some(Job::Song(_))));
    drop(state);
    let pid = dir.path().join("pid");
    let command = fixture_engine(
        dir.path(),
        &format!("echo $$ > '{}'\nexec sleep 15\n", pid.display()),
    );
    let start = std::time::Instant::now();
    let result = EngineProcess::start(command, None, 4, Duration::from_secs(10), || {
        if fs::read_to_string(&pid).is_ok_and(|v| !v.trim().is_empty()) {
            service.request_cancel(ID);
        }
        service.start_cancelled()
    });
    assert!(result.is_err());
    assert!(start.elapsed() < Duration::from_secs(5));
    let pid: i32 = fs::read_to_string(pid).unwrap().trim().parse().unwrap();
    // SAFETY: signal zero only checks for an existing process.
    assert_eq!(unsafe { libc::kill(pid, 0) }, -1);
    let mut state = service.0 .0.held();
    assert_eq!(state.cancel_id.take().as_deref(), Some(ID));
    state.current = None;
    assert!(matches!(state.claim(), Some(Job::Song(id)) if id == "next"));
    drop(state);
    assert!(!service.start_cancelled());
}

#[test]
fn library_distinguishes_first_launch_unavailable_and_partial_reads() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let empty = load_library(&root).unwrap();
    assert!(empty.songs.is_empty() && empty.warning.is_none());
    fs::write(&root, b"blocked").unwrap();
    assert!(load_library(&root).is_err());
    fs::remove_file(&root).unwrap();
    write_record(&root, &work(ID, SongState::Failed)).unwrap();
    let other = root.join(new_id());
    fs::create_dir(&other).unwrap();
    let path = other.join(RECORD);
    fs::write(&path, b"{broken").unwrap();
    let partial = load_library(&root).unwrap();
    assert_eq!(partial.songs[0].id, ID);
    assert!(partial.warning.unwrap().contains("couldn’t be read"));
    assert_eq!(fs::read(&path).unwrap(), b"{broken");
    fs::write(&path, br#"{"format":42,"unknown":true}"#).unwrap();
    assert!(load_library(&root)
        .unwrap()
        .warning
        .unwrap()
        .contains("different version"));
}

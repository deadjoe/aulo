use super::*;

const DAY: u64 = 86_400_000;
/// 2027-01-02 12:00 UTC, a Saturday.
const NOW: u64 = 1_798_891_200_000;

fn work(created: u64, state: &str) -> Work {
    serde_json::from_value(serde_json::json!({
        "id": "0123456789abcdef0123456789abcdef",
        "createdMs": created,
        "request": {
            "title": "Night Drive",
            "style": "dreamy synth pop, female vocal",
            "lyrics": "[Verse]\nCity lights",
            "instrumental": false,
            "vocal": "auto",
            "weirdness": 50,
            "styleInfluence": 50
        },
        "favorite": false,
        "state": state,
    }))
    .unwrap()
}

fn finished(created: u64, started: u64, ended: u64, seconds: f64) -> Work {
    let mut w = work(created, "completed");
    w.started_ms = Some(started);
    w.finished_ms = Some(ended);
    w.duration = Some(seconds);
    w
}

fn windows_pc() -> crate::Hardware {
    crate::Hardware {
        platform: "windows".into(),
        arch: "x86_64".into(),
        chip: "AMD Ryzen 7 7700".into(),
        os_version: Some("Windows 11 Pro 24H2".into()),
        memory_gi_b: 31.8,
        free_disk_gi_b: Some(120.4),
        gpu: Some("NVIDIA GeForce RTX 2070".into()),
        gpu_memory_gi_b: Some(7.8),
        gpu_driver: Some("566.36".into()),
        gpu_compute: Some("7.5".into()),
        data_path: r"C:\Users\张三\AppData\Local\studio.aulo.desktop".into(),
        blocker: None,
        blocker_title: None,
    }
}

fn mac() -> crate::Hardware {
    crate::Hardware {
        platform: "macos".into(),
        arch: "aarch64".into(),
        chip: "Apple M1 Max".into(),
        os_version: Some("macOS 15.6.1".into()),
        memory_gi_b: 64.0,
        free_disk_gi_b: Some(500.0),
        gpu: None,
        gpu_memory_gi_b: None,
        gpu_driver: None,
        gpu_compute: None,
        data_path: "/Users/joe/Library/Application Support/studio.aulo.desktop".into(),
        blocker: None,
        blocker_title: None,
    }
}

fn report(state: &State, hardware: &crate::Hardware, works: &[Work]) -> Report {
    build(
        state,
        Inputs {
            now: NOW,
            version: "0.9.9".into(),
            settings: &crate::settings::Settings::default(),
            hardware,
            plan: Ok(crate::plan::Plan {
                context_cap: Some(crate::plan::SMALL_CONTEXT),
            }),
            can_create: "ready".into(),
            models: "verified".into(),
            works,
        },
    )
}

#[test]
fn periods_are_utc_days_monday_weeks_and_months() {
    assert_eq!(
        periods(NOW),
        ("2027-01-02".into(), "w2974".into(), "2027-01".into())
    );
    // Sunday is the same week; Monday the next.
    assert_eq!(periods(NOW + DAY).1, "w2974");
    assert_eq!(periods(NOW + 2 * DAY).1, "w2975");
}

#[test]
fn the_computer_is_described_in_rough_sizes_and_product_names_only() {
    let pc = system(&windows_pc());
    assert_eq!(
        pc,
        System {
            platform: "windows".into(),
            os: Some("Windows 11".into()),
            chip: None,
            memory_gb: 32,
            gpu: Some("GeForce RTX 2070".into()),
            gpu_memory_gb: Some(8),
            gpu_compute: Some("7.5".into()),
            driver_major: Some(566),
        }
    );
    let m = system(&mac());
    assert_eq!(m.os.as_deref(), Some("macOS 15"));
    assert_eq!(m.chip.as_deref(), Some("Apple M1 Max"));
    assert_eq!(m.memory_gb, 64);
    assert_eq!(
        os_major("Windows 11 (26100)").as_deref(),
        Some("Windows 11")
    );
}

#[test]
fn songs_are_counted_by_outcome_length_and_pace_without_their_words() {
    let from = NOW - DAY;
    let mut failed = work(NOW - 1000, "failed");
    failed.finished_ms = Some(NOW - 500);
    failed.failure = Some("engine_hang".into());
    let mut odd = work(NOW - 1000, "failed");
    odd.finished_ms = Some(NOW - 400);
    odd.failure = Some("Something with Words in it".into());
    let mut instrumental = finished(NOW - 300_000, NOW - 200_000, NOW - 100_000, 50.0);
    instrumental.request.instrumental = true;
    let works = vec![
        // 3:20 of audio made in 400 s: 2 seconds per second.
        finished(NOW - 500_000, NOW - 450_000, NOW - 50_000, 200.0),
        instrumental,
        failed,
        odd,
        // Ended before the last report: counted then, not now.
        finished(from - 10, from - 9, from - 1, 30.0),
        work(NOW - 100, "running"),
    ];
    let days = songs(&works, from, NOW);
    assert_eq!(days.keys().collect::<Vec<_>>(), ["2027-01-02"]);
    let songs = &days["2027-01-02"];
    assert_eq!(songs.started, 5);
    assert_eq!((songs.completed, songs.failed), (2, 2));
    assert_eq!(songs.instrumental, 1);
    assert_eq!(
        songs.failures,
        BTreeMap::from([("engine_hang".into(), 1), ("other".into(), 1)])
    );
    assert_eq!(
        songs.minutes,
        BTreeMap::from([("0".into(), 1), ("3".into(), 1)])
    );
    assert_eq!(songs.pace, BTreeMap::from([("2-3".into(), 2)]));
}

#[test]
fn songs_count_on_the_utc_day_they_were_asked_for_and_ended() {
    let midnight = NOW - DAY / 2;
    // Asked for at 23:50 on 1 January, finished at 00:10 on 2 January.
    let across = finished(
        midnight - 600_000,
        midnight - 590_000,
        midnight + 600_000,
        120.0,
    );
    let mut cancelled = work(midnight - 3_600_000, "cancelled");
    cancelled.finished_ms = Some(midnight - 3_000_000);
    let days = songs(&[across, cancelled], NOW - 2 * DAY, NOW);
    let first = &days["2027-01-01"];
    assert_eq!((first.started, first.completed, first.cancelled), (2, 0, 1));
    let second = &days["2027-01-02"];
    assert_eq!((second.started, second.completed), (0, 1));
    // Only what isn't zero is sent.
    assert_eq!(
        serde_json::to_string(first).unwrap(),
        r#"{"started":2,"cancelled":1}"#
    );
}

#[test]
fn reports_say_which_first_they_are_without_naming_the_computer() {
    let first = report(&State::default(), &windows_pc(), &[]);
    assert!(first.first_ever && first.first_of_month && first.first_of_week);
    assert_eq!(first.plan, "small");
    let (day, week, month) = periods(NOW - DAY);
    let yesterday = State {
        day: Some(day),
        week: Some(week),
        month: Some(month),
        sent_ms: Some(NOW - DAY),
        ..Default::default()
    };
    let next = report(&yesterday, &windows_pc(), &[]);
    assert!(!next.first_ever && !next.first_of_month && !next.first_of_week);
    let json = serde_json::to_string(&next).unwrap();
    for private in [
        "张三",
        "Users",
        "Ryzen",
        "Night Drive",
        "City lights",
        "synth",
    ] {
        assert!(!json.contains(private), "{private} in {json}");
    }
}

#[test]
fn one_report_a_day_and_only_known_counts() {
    let mut state = State::default();
    assert!(due(&state, NOW));
    state.day = Some(periods(NOW).0);
    assert!(!due(&state, NOW + 1000));
    assert!(due(&state, NOW + DAY));
    state.counters.insert(
        "2027-01-01".into(),
        BTreeMap::from([("video".into(), 2), ("something.else".into(), 9)]),
    );
    state.counters.insert(
        "2027-01-02".into(),
        BTreeMap::from([("export.mp3".into(), 1)]),
    );
    // Older than a report reaches back: left out.
    state
        .counters
        .insert("2026-10-01".into(), BTreeMap::from([("share".into(), 4)]));
    let r = report(&state, &mac(), &[]);
    assert_eq!(r.days.len(), 2);
    assert_eq!(
        r.days["2027-01-01"].counts,
        BTreeMap::from([("video".into(), 2)])
    );
    assert_eq!(
        r.days["2027-01-02"].counts,
        BTreeMap::from([("export.mp3".into(), 1)])
    );
}

#[test]
fn a_computer_that_cannot_make_songs_says_why_in_a_word() {
    let blocked = build(
        &State::default(),
        Inputs {
            now: NOW,
            version: "0.9.9".into(),
            settings: &crate::settings::Settings::default(),
            hardware: &windows_pc(),
            plan: crate::plan::plan(&crate::Hardware {
                gpu_compute: Some("6.1".into()),
                gpu: Some("NVIDIA GeForce GTX 1080".into()),
                ..windows_pc()
            }),
            can_create: "unsupported".into(),
            models: "not_started".into(),
            works: &[],
        },
    );
    assert_eq!(blocked.plan, "old_card");
    assert_eq!(blocked.can_create, "unsupported");
}

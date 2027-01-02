//! The worker owns one engine and serializes command, cancellation and shutdown.
use super::*;

impl SongService {
    fn forget_engine(&self) {
        let mut state = self.0 .0.held();
        state.child = None;
    }

    pub(super) fn work_loop(&self, app: tauri::AppHandle) {
        let mut engine: Option<EngineProcess> = None;
        loop {
            let next = {
                let (lock, wake) = &*self.0;
                let mut state = lock.held();
                loop {
                    if state.stopping {
                        return;
                    }
                    if let Some(job) = state.claim() {
                        break Some(job);
                    }
                    let decision = idle_wait(engine.is_some(), state.release, state.keep_loaded);
                    state.release = false;
                    match decision {
                        IdleWait::Unload => break None,
                        IdleWait::UntilWoken => {
                            state = wake
                                .wait(state)
                                .unwrap_or_else(std::sync::PoisonError::into_inner)
                        }
                        IdleWait::For(idle) => {
                            let (guard, waited) = wake
                                .wait_timeout(state, idle)
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            state = guard;
                            if waited.timed_out()
                                && state.queue.is_empty()
                                && state.lyrics.is_empty()
                            {
                                break None;
                            }
                        }
                    }
                }
            };
            let Some(job) = next else {
                // Idle: give the model's memory back to the computer.
                // Forget it only once it has really exited: whoever waits for the
                // engine to go (removing the models) relies on that.
                if let Some(process) = engine.take() {
                    process.shutdown(Duration::from_secs(10));
                    self.forget_engine();
                }
                continue;
            };
            let id = match job {
                Job::Song(id) => id,
                Job::Lyrics(task) => {
                    if let Some(started) = &task.started {
                        let _ = started.send(true);
                    }
                    let result = self.run_lyrics(&app, &task.id, &mut engine);
                    self.0 .0.held().finish_timing(task, result);
                    continue;
                }
            };
            let result = self.run_one(&app, &id, &mut engine);
            let cancelled = {
                let mut state = self.0 .0.held();
                state.current = None;
                state.cancel_id.take().is_some_and(|c| c == id)
            };
            self.update(&app, &id, true, |work| finish(work, &result, cancelled));
            if result.is_ok() {
                let mut state = self.0 .0.held();
                if crate::settings::current(&app).video_lyrics {
                    state.prepare_lyrics(id);
                }
            }
        }
    }

    pub(super) fn start_cancelled(&self) -> bool {
        let state = self.0 .0.held();
        state.stopping || (state.current.is_some() && state.current == state.cancel_id)
    }

    fn start_engine(
        &self,
        base: &Path,
        resources: &Path,
        model_root: &Path,
    ) -> Result<EngineProcess, String> {
        let script = engine::bridge_script().map_err(|e| e.to_string())?;
        let python = engine::interpreter(resources);
        let mut command = engine::bridge_command(&python, script.path());
        // The downloaded GGUF files, which GROOVE's engine uses as they are.
        command.env("YUE2_GROOVE_GGUF", model_root.join("gguf"));
        command.stderr(Stdio::from(engine_log(base)?));
        let process = EngineProcess::start(
            command,
            Some(script),
            engine::PROTOCOL_VERSION,
            ENGINE_START,
            || self.start_cancelled(),
        )?;
        let mut state = self.0 .0.held();
        state.child = Some(process.child.clone());
        Ok(process)
    }

    /// The engine process, started when it is not running.
    fn running_engine<'a>(
        &self,
        app: &tauri::AppHandle,
        base: &Path,
        model_root: &Path,
        engine: &'a mut Option<EngineProcess>,
    ) -> Result<&'a EngineProcess, &'static str> {
        if engine.as_ref().is_none_or(|e| !e.alive()) {
            if let Some(old) = engine.take() {
                old.kill();
                self.forget_engine();
            }
            crate::engine_files::wait(app, || self.start_cancelled()).map_err(|reason| {
                if reason == "cancelled" {
                    "engine_start"
                } else {
                    reason
                }
            })?;
            let resources = engine::resources(app).map_err(|_| "engine_damaged")?;
            *engine = Some(
                self.start_engine(base, &resources, model_root)
                    .map_err(|_| "engine_start")?,
            );
        }
        Ok(engine.as_ref().expect("engine started"))
    }

    /// Time a finished song's lyrics with the engine (lyrics-timing.json in its folder).
    fn run_lyrics(
        &self,
        app: &tauri::AppHandle,
        id: &str,
        engine: &mut Option<EngineProcess>,
    ) -> Result<(), &'static str> {
        let base = crate::data_dir(app).map_err(|_| "unknown")?;
        let root = base.join("library");
        if crate::lyrics::saved(&root.join(id)).is_some() {
            return Ok(());
        }
        if !self.0 .0.held().can_time(id) {
            return Err("lyrics_failed");
        }
        let model_root = models::verified_root(app, &app.state::<models::ModelManager>())
            .ok_or("models_unverified")?;
        let _awake = KeepAwake::start();
        let process = self.running_engine(app, &base, &model_root, engine)?;
        process
            .send(&lyrics_command(id, &model_root, &root))
            .map_err(|_| "engine_stopped")?;
        loop {
            match process.next(ENGINE_WATCHDOG) {
                Ok(Output::Event(event)) if concerns(&event, id) => match event.event.as_str() {
                    "completed" => return Ok(()),
                    "failed" | "cancelled" => {
                        if event.reason.as_deref() == Some("models_damaged") {
                            models::needs_checking(app);
                        }
                        return Err("lyrics_failed");
                    }
                    _ => continue,
                },
                Ok(Output::Event(_)) => continue,
                Ok(Output::Closed) => {
                    if let Some(old) = engine.take() {
                        old.kill();
                    }
                    self.forget_engine();
                    return Err("engine_stopped");
                }
                Err(_) => {
                    if let Some(old) = engine.take() {
                        old.kill();
                    }
                    self.forget_engine();
                    return Err("engine_hang");
                }
            }
        }
    }

    pub(crate) fn time_lyrics(
        &self,
        app: &tauri::AppHandle,
        id: &str,
        job: &str,
        wait: bool,
        started: tauri::ipc::Channel<bool>,
    ) -> Option<mpsc::Receiver<Result<(), &'static str>>> {
        let answer = self.0 .0.held().request_timing(id, job, wait, started)?;
        self.ensure_worker(app);
        self.0 .1.notify_all();
        Some(answer)
    }

    pub(crate) fn stop_waiting(&self, job: &str) {
        self.0
             .0
            .held()
            .lyrics
            .retain(|task| task.export.as_ref().is_none_or(|(key, _)| key != job));
    }

    fn run_one(
        &self,
        app: &tauri::AppHandle,
        id: &str,
        engine: &mut Option<EngineProcess>,
    ) -> Result<(), &'static str> {
        let base = crate::data_dir(app).map_err(|_| "unknown")?;
        let root = base.join("library");
        let model_root = models::verified_root(app, &app.state::<models::ModelManager>())
            .ok_or("models_unverified")?;
        // Looked at before the song list is held: finding the plan may look at the GPU.
        let plan = crate::plan::current().ok();
        let longest = plan.map(|p| p.max_song_seconds());
        let made_by = plan.map(|_| crate::plan::PACE);
        let (request, seed, expected) = {
            let state = self.0 .0.held();
            let work = state.works.iter().find(|w| w.id == id).ok_or("unknown")?;
            if work.state != SongState::Queued {
                return Ok(());
            }
            (
                work.request.clone(),
                work.seed.unwrap_or_else(new_seed),
                expected_run_ms(&state.works, made_by, &work.request, longest),
            )
        };
        self.update(app, id, true, |work| {
            work.expected_ms = expected;
            work.engine = made_by.map(str::to_owned);
            work.seed = Some(seed);
            work.state = SongState::Running;
            work.stage = Some("preparing".into());
            work.started_ms = Some(now_ms());
        });
        let _awake = KeepAwake::start();
        let process = self.running_engine(app, &base, &model_root, engine)?;
        if self.0 .0.held().cancel_id.as_deref() == Some(id) {
            return Ok(());
        }
        process
            .send(&generate_command(id, &request, seed, &model_root, &root))
            .map_err(|_| "engine_stopped")?;
        // Only this worker can stop its process. A cancelled job never leaves
        // behind a timer that could terminate the next job on the same engine.
        let mut cancelled_at = None;
        let mut last_event = std::time::Instant::now();
        let folder = root.join(id);
        loop {
            if cancelled_at.is_none() && self.0 .0.held().cancel_id.as_deref() == Some(id) {
                let _ = process.send(&serde_json::json!({"operation":"cancel","workId":id}));
                cancelled_at = Some(std::time::Instant::now());
            }
            let expired = cancelled_at.is_some_and(|at| at.elapsed() >= CANCEL_GRACE)
                || last_event.elapsed() >= ENGINE_WATCHDOG;
            let output = if expired {
                Err(mpsc::RecvTimeoutError::Timeout)
            } else {
                match process.next(Duration::from_millis(200)) {
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    value => value,
                }
            };
            match output {
                Ok(Output::Event(event)) if concerns(&event, id) => {
                    last_event = std::time::Instant::now();
                    let terminal =
                        matches!(event.event.as_str(), "completed" | "cancelled" | "failed");
                    self.update(app, id, event.event != "progress", |work| {
                        apply_event(work, &event, &folder);
                    });
                    if event.reason.as_deref() == Some("models_damaged") {
                        models::needs_checking(app);
                    }
                    if terminal {
                        return Ok(());
                    }
                }
                Ok(Output::Event(_)) => continue,
                Ok(Output::Closed) => {
                    if let Some(old) = engine.take() {
                        old.kill();
                    }
                    self.forget_engine();
                    return Err("engine_stopped");
                }
                Err(_) => {
                    if let Some(old) = engine.take() {
                        old.kill();
                    }
                    self.forget_engine();
                    return Err("engine_hang");
                }
            }
        }
    }

    pub(super) fn request_cancel(&self, id: &str) {
        let mut state = self.0 .0.held();
        if state.current.as_deref() == Some(id) {
            state.cancel_id = Some(id.to_owned());
        }
    }
}

//! All queue handoffs happen under the service lock, including engine startup.
use super::{mpsc, Job, SongState, State};

pub(super) struct Timing {
    pub id: String,
    pub started: Option<tauri::ipc::Channel<bool>>,
    // No reply is required for work started automatically.
    pub export: Option<(String, mpsc::Sender<Result<(), &'static str>>)>,
}

impl State {
    pub(super) fn busy(&self) -> bool {
        self.current.is_some()
            || !self.queue.is_empty()
            || self.timing.is_some()
            || !self.lyrics.is_empty()
    }

    pub(super) fn request_timing(
        &mut self,
        id: &str,
        job: &str,
        wait: bool,
        started: tauri::ipc::Channel<bool>,
    ) -> Option<mpsc::Receiver<Result<(), &'static str>>> {
        let same = self.timing.as_deref() == Some(id);
        if !same
            && !wait
            && (self.current.is_some() || self.timing.is_some() || !self.lyrics.is_empty())
        {
            return None;
        }
        if same {
            let _ = started.send(true);
        }
        let (reply, answer) = mpsc::channel();
        self.prefetch.retain(|other| other != id);
        self.lyrics.push_back(Timing {
            id: id.to_owned(),
            started: Some(started),
            export: Some((job.to_owned(), reply)),
        });
        Some(answer)
    }

    pub(super) fn finish_timing(&mut self, task: Timing, result: Result<(), &'static str>) {
        self.timing = None;
        if let Some((_, reply)) = task.export {
            let _ = reply.send(result);
        }
        // Exports joining an in-flight pass share its outcome, including failure.
        self.lyrics.retain(|other| {
            if other.id != task.id {
                return true;
            }
            if let Some((_, reply)) = &other.export {
                let _ = reply.send(result);
            }
            false
        });
    }

    pub(super) fn claim(&mut self) -> Option<Job> {
        if let Some(task) = self.lyrics.pop_front() {
            self.timing = Some(task.id.clone());
            return Some(Job::Lyrics(task));
        }
        if let Some(id) = self.queue.pop_front() {
            self.current = Some(id.clone());
            return Some(Job::Song(id));
        }
        while let Some(id) = self.prefetch.pop_front() {
            if self.can_time(&id) {
                self.timing = Some(id.clone());
                return Some(Job::Lyrics(Timing {
                    id,
                    export: None,
                    started: None,
                }));
            }
        }
        None
    }

    pub(super) fn can_time(&self, id: &str) -> bool {
        self.works.iter().any(|w| {
            w.id == id
                && w.state == SongState::Completed
                && w.trashed_ms.is_none()
                && crate::lyrics::has_words(&w.request)
        })
    }

    pub(super) fn prepare_lyrics(&mut self, id: String) {
        if !self.release
            && !self.stopping
            && self.can_time(&id)
            && !self.lyrics.iter().any(|task| task.id == id)
        {
            self.prefetch.push_back(id);
        }
    }
}

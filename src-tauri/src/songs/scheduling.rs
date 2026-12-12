//! All queue handoffs happen under the service lock, including engine startup.
use super::{Job, State};

impl State {
    pub(super) fn busy(&self) -> bool {
        self.current.is_some()
            || !self.queue.is_empty()
            || self.timing.is_some()
            || !self.lyrics.is_empty()
    }

    pub(super) fn claim(&mut self) -> Option<Job> {
        if let Some((id, reply)) = self.lyrics.pop_front() {
            self.timing = Some(id.clone());
            return Some(Job::Lyrics(id, reply));
        }
        let id = self.queue.pop_front()?;
        self.current = Some(id.clone());
        Some(Job::Song(id))
    }
}

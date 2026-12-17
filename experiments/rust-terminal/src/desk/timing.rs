//! One lazy, interruptible timer for session ages and delayed pointer hints.
//! A newer deadline can only bring the next wake-up forward. On wake-up we
//! re-check the live UI state, so cancelled hints never paint a stale target.
use super::*;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Instant;

#[derive(Default)]
pub(super) struct Timer {
    armed: Option<Instant>,
    tx: Option<mpsc::Sender<Instant>>,
}

fn wait(rx: &mpsc::Receiver<Instant>) -> Option<Instant> {
    let mut at = rx.recv().ok()?;
    loop {
        match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
            Ok(earlier) => at = at.min(earlier),
            Err(RecvTimeoutError::Timeout) => return Some(at),
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
}

impl Desk {
    pub(super) fn schedule_ui(&mut self) {
        let age = self.age_due.filter(|_| self.sessions && self.left() > 0);
        let Some(next) = age.into_iter().chain(self.hint.due).min() else {
            return;
        };
        if self.timer.armed.is_some_and(|at| at <= next) {
            return;
        }
        let tx = self.timer.tx.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel();
            let sender = self.jobs.sender.clone();
            thread::spawn(move || {
                while let Some(at) = wait(&rx) {
                    sender.post(move |d, lab| d.tick(at, lab));
                }
            });
            tx
        });
        if tx.send(next).is_ok() {
            self.timer.armed = Some(next)
        }
    }
    fn tick(&mut self, at: Instant, lab: &Lab) {
        if self.timer.armed != Some(at) {
            return;
        }
        self.timer.armed = None;
        let now = Instant::now();
        if self.age_due.is_some_and(|t| t <= now) {
            self.age_due = None;
            self.dirty |= self.sessions && self.left() > 0;
        }
        if self.hint.due.is_some_and(|t| t <= now) {
            self.hint.due = None;
            self.show_hint(lab);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn immediate_hint_preempts_age_and_disconnect_cancels_wait() {
        let (tx, rx) = mpsc::channel();
        let now = Instant::now();
        tx.send(now + Duration::from_secs(60)).unwrap();
        tx.send(now).unwrap();
        assert_eq!(wait(&rx), Some(now));
        tx.send(now + Duration::from_secs(60)).unwrap();
        drop(tx);
        assert_eq!(wait(&rx), None);
    }
}

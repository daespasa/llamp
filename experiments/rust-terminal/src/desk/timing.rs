//! One lazy, interruptible timer for session ages, hints and restore state.
//! A newer deadline can only bring the next wake-up forward. On wake-up we
//! re-check the live UI state, so cancelled hints never paint a stale target.
use super::*;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Surface {
    Sidebar,
    Menu,
}

struct Reveal {
    surface: Surface,
    start: Instant,
    next: Instant,
    remaining: f32,
}
impl Reveal {
    fn new(surface: Surface, now: Instant) -> Self {
        Self {
            surface,
            start: now,
            next: now + Duration::from_millis(16),
            remaining: 1.,
        }
    }
    fn advance(&mut self, now: Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.start).as_secs_f32();
        let duration = if self.surface == Surface::Sidebar {
            0.146
        } else {
            0.112
        };
        // Cubic ease-out. Drop late frames after a slow redraw or suspend.
        let t = (1. - elapsed / duration).max(0.);
        self.remaining = t * t * t;
        self.next = now + Duration::from_millis(16);
        t > 0.
    }
}

#[derive(Default)]
pub(super) struct Timer {
    armed: Option<Instant>,
    reveal: Option<Reveal>,
    checkpoint: Option<Instant>,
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
    pub(super) fn animate(&mut self, surface: Surface) {
        if self
            .timer
            .reveal
            .as_ref()
            .is_some_and(|r| r.surface == Surface::Sidebar)
        {
            self.dirty = true;
        }
        self.timer.reveal =
            (!self.workspace.reduce_motion).then(|| Reveal::new(surface, Instant::now()));
        self.schedule_ui();
    }
    pub(super) fn phase(&self, surface: Surface) -> f32 {
        self.timer
            .reveal
            .as_ref()
            .filter(|r| r.surface == surface)
            .map_or(0., |r| r.remaining)
    }
    /// Collapse bursts of tab navigation into one profile comparison.
    /// Track changes even if the window becomes obscured before the next draw.
    pub fn tabs_changed(&mut self, changed_project: bool) {
        if (changed_project || self.workspace.restore)
            && self.workspace.warning.is_none()
            && !self.workspace.welcome
        {
            self.timer.checkpoint = Some(Instant::now() + std::time::Duration::from_millis(450));
            self.schedule_ui();
        }
    }
    pub(super) fn schedule_ui(&mut self) {
        let age = self.age_due.filter(|_| self.sessions && self.left() > 0);
        let Some(next) = age
            .into_iter()
            .chain(self.quota_due())
            .chain(self.hint.due)
            .chain(self.timer.checkpoint)
            .chain(self.timer.reveal.as_ref().map(|r| r.next))
            .min()
        else {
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
        self.rotate_quotas(now);
        if let Some(frame) = self.timer.reveal.as_mut()
            && frame.next <= now
        {
            let sidebar = frame.surface == Surface::Sidebar;
            self.dirty |= sidebar;
            if self.workspace.reduce_motion
                || !frame.advance(now)
                || !sidebar && self.menu.is_none()
            {
                self.timer.reveal = None;
            }
        }
        if self.timer.checkpoint.is_some_and(|t| t <= now) {
            self.timer.checkpoint = None;
            if self.update_selection(lab) {
                self.persist();
            }
        }
        if self.age_due.is_some_and(|t| t <= now) {
            self.age_due = None;
            self.dirty |= self.sessions && self.left() > 0;
        }
        if self.hint.due.is_some_and(|t| t <= now) {
            self.hint.due = None;
            self.show_hint(lab);
        }
        self.schedule_ui();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn animation_is_monotone_and_stops_after_a_late_wakeup() {
        let now = Instant::now();
        for surface in [Surface::Menu, Surface::Sidebar] {
            let mut r = Reveal::new(surface, now);
            for ms in [16, 32, 55, 80, 96] {
                let previous = r.remaining;
                assert!(r.advance(now + Duration::from_millis(ms)));
                assert!(r.remaining > 0. && r.remaining < previous);
            }
            assert!(!r.advance(now + Duration::from_secs(2)));
            assert_eq!(r.remaining, 0.);
        }
    }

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

//! PTY threads only set flags. Visibility, notification policy and the state
//! exposed in the sidebar belong to the desktop thread.
use super::*;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};
const OUTPUT: u8 = 1;
const BELL: u8 = 2;
const INSPECT: u8 = 4;
#[derive(Clone, Default)]
pub struct Signals(Arc<AtomicU8>);
impl Signals {
    pub fn output(&self) {
        self.0.fetch_or(OUTPUT, Ordering::Relaxed);
    }
    pub fn bell(&self) {
        self.0.fetch_or(BELL, Ordering::Relaxed);
    }
    pub fn inspect(&self) {
        self.0.fetch_or(INSPECT, Ordering::Release);
    }
}
pub struct Session {
    pub signals: Signals,
    pub changed: bool,
    pub notice: bool,
    pub done: bool,
    pub last: Instant,
    waiting: bool,
    emitted: bool,
    notified: Option<Instant>,
}
impl Default for Session {
    fn default() -> Self {
        Self {
            signals: Signals::default(),
            changed: false,
            notice: false,
            done: false,
            last: Instant::now(),
            waiting: false,
            emitted: false,
            notified: None,
        }
    }
}
#[derive(Default, Copy, Clone, PartialEq, Eq, Debug)]
pub enum Filter {
    #[default]
    All,
    Waiting,
    Active,
}
impl Tab {
    pub fn matches_filter(&self, filter: Filter) -> bool {
        match filter {
            Filter::All => true,
            Filter::Waiting => !self.activity.done && !self.active_now(),
            Filter::Active => self.active_now(),
        }
    }
    fn active_now(&self) -> bool {
        !self.activity.done && !self.activity.waiting && self.activity.last.elapsed().as_secs() < 5
    }
    pub fn age(&self) -> String {
        match self.activity.last.elapsed().as_secs() {
            0..5 => "ahora".into(),
            5..60 => "< 1m".into(),
            n => format!("{}m", n / 60),
        }
    }
    pub fn state_label(&self) -> &'static str {
        if self.activity.done {
            if self.status.get() == Some(&0) {
                "Finalizada"
            } else {
                "Finalizada con error"
            }
        } else if self.activity.waiting {
            "Requiere atención"
        } else if self.active_now() {
            "Activa"
        } else {
            "En espera"
        }
    }
    fn wants_input(&self) -> bool {
        let screen = self.screen.lock().unwrap();
        let cursor = screen.history_len() + screen.term.grid().cursor.point.line.0.max(0) as usize;
        let start = cursor.saturating_sub(6);
        let text = screen
            .text(start, cursor - start + 1)
            .join(" ")
            .to_lowercase();
        [
            "would you like to run",
            "would you like to make",
            "press enter to confirm",
            "do you want to proceed",
            "¿quieres permitir",
            "pulsa intro para confirmar",
        ]
        .iter()
        .any(|marker| text.contains(marker))
    }
    pub fn update_activity(&mut self, visible: bool, dirty: &mut bool) -> Option<&'static str> {
        let flags = self.activity.signals.0.swap(0, Ordering::AcqRel);
        self.activity.changed = flags & OUTPUT != 0;
        if self.activity.changed {
            *dirty |= !self.active_now();
            self.activity.emitted = true;
            self.activity.last = Instant::now();
        }
        // The text may remain open for review after the CLI has exited.
        if self.attachment.is_some() && self.status.get().is_some() {
            self.attachment.take();
        }
        if self.retain && !self.agent && self.status.get().is_some() && !self.activity.done {
            self.activity.done = true;
            *dirty = true;
        }
        if !self.agent || self.activity.done {
            return None;
        }
        let mut alert = flags & BELL != 0;
        if flags & INSPECT != 0 {
            let waiting = self.wants_input();
            alert |= waiting && !self.activity.waiting;
            *dirty |= waiting != self.activity.waiting;
            self.activity.waiting = waiting;
        }
        let message = if let Some(&exit) = self.status.get() {
            // Silent, successful launcher stubs disappear like other short
            // commands. Preserve real output and failed processes for review.
            self.activity.done = self.retain || self.activity.emitted || exit != 0 || !visible;
            self.activity.waiting = false;
            *dirty = true;
            "El agente ha terminado."
        } else if alert
            && self
                .activity
                .notified
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(10))
        {
            "El agente solicita tu atención."
        } else {
            return None;
        };
        if visible {
            return None;
        }
        self.activity.notice = true;
        self.activity.notified = Some(Instant::now());
        *dirty = true;
        Some(message)
    }
}

use super::*;
use std::time::{Duration, Instant};
impl Desk {
    pub(super) fn session_row(
        paint: &mut Paint,
        tab: &Tab,
        title: &str,
        fg: u32,
        (glyph, tint): (Icon, u32),
        active: bool,
    ) {
        let color = match tab.activity.state {
            State::Running | State::Thinking | State::Working => MINT,
            State::Attention => 0xffce84,
            State::Failed => ALERT,
            State::Open | State::Ready | State::Done => MUTED,
        };
        if active {
            paint.rect(9, 6, 2, 20, 1, MINT);
        }
        paint.icon(20, 8, glyph, tint);
        paint.text(45, 14, 146, title, fg, 15.5);
        let workload = tab.activity.workload;
        let status = tab.state_label();
        let detail = if workload == Workload::Command
            || title
                .to_ascii_lowercase()
                .starts_with(&workload.label().to_ascii_lowercase())
        {
            std::borrow::Cow::Borrowed(status)
        } else {
            std::borrow::Cow::Owned(format!("{} · {status}", workload.label()))
        };
        paint.text(45, 28, 186, &detail, color, 13.8);
        if tab.activity.notice {
            paint.icon(209, 1, ico!("bell"), 0xf3c575);
        } else {
            paint.text(194, 14, 39, &tab.age(), MUTED, 12.5);
        }
    }
    /// Keep terminal indices stable. Filtering the header never moves the PTY,
    /// its split peer, notifications or the SSH session between projects.
    pub(super) fn tab_ids(
        lab: &Lab,
        all: bool,
    ) -> impl DoubleEndedIterator<Item = usize> + Clone + '_ {
        let project = lab.tabs[lab.active].project;
        lab.tabs
            .iter()
            .enumerate()
            .filter_map(move |(i, t)| (all || t.project == project).then_some(i))
    }
    pub(super) fn adjacent_tab(lab: &Lab, all: bool, backwards: bool) -> usize {
        let mut tabs = Self::tab_ids(lab, all);
        if backwards {
            let last = tabs.clone().next_back();
            tabs.rfind(|i| *i < lab.active).or(last)
        } else {
            let first = tabs.clone().next();
            tabs.find(|i| *i > lab.active).or(first)
        }
        .unwrap_or(lab.active)
    }

    pub fn confirm_close(&mut self, tab: &Tab) {
        let project = self
            .workspace
            .projects
            .get(tab.project)
            .map_or("Dispositivos", |p| p.name.as_str());
        let mut sheet = Sheet::new(
            Page::CloseSession,
            "¿Cerrar la sesión?",
            format!("{} · {}", project, tab.title),
            ico!("caption-close"),
            vec![
                Field::action("Mantener abierta", ico!("go-previous"), A::Back),
                Field::action(
                    "Cerrar y detener el proceso",
                    ico!("window-close"),
                    A::Stop(tab.id),
                ),
            ],
        );
        sheet.cancel = "Cancelar";
        self.show(sheet);
    }
    // A shell may exit on its own while a dialog is open. Never use its old
    // index, which might now refer to another terminal.
    pub fn stop_session(&mut self, lab: &mut Lab, id: u64) -> A {
        if let Some(i) = lab.tabs.iter().position(|t| t.id == id) {
            lab.close(i);
            self.changed();
            self.redraw = true;
        }
        if lab.tabs.is_empty() {
            A::Exit
        } else {
            A::None
        }
    }

    pub fn activity(&mut self, lab: &mut Lab) {
        let mut redraw = false;
        for (i, t) in lab.tabs.iter_mut().enumerate() {
            let visible = self.focused && lab.active == i;
            if let Some(message) = t.update_activity(visible, &mut redraw)
                && self.workspace.notifications
            {
                let name = t
                    .account
                    .map(|idx| self.workspace.profiles[idx].name.clone())
                    .unwrap_or_else(|| t.activity.workload.label().to_string());
                thread::spawn(move || {
                    let _ = std::process::Command::new("notify-send")
                        .args([
                            "--app-name=Llamp",
                            "--icon=llamp",
                            "--",
                            &format!("Llamp · {name}"),
                            message,
                        ])
                        .status();
                });
            }
            if t.activity.changed && t.shell.is_some() {
                t.suggestion = None;
                if visible {
                    self.suggest_later(t);
                }
            }
        }
        if redraw {
            self.dirty = true;
        }
    }
    pub fn clear_notice(&mut self, lab: &mut Lab) {
        if self.focused
            && let Some(t) = lab.tabs.get_mut(lab.active)
            && std::mem::take(&mut t.activity.notice)
        {
            self.dirty = true;
        }
    }
    // A single outstanding timer, and only while a session age is visible.
    // Avoid periodic redraws of the entire desktop when projects are shown.
    pub fn schedule_ages(&mut self, lab: &Lab) {
        if !self.sessions || self.left() == 0 {
            return;
        }
        let now = Instant::now();
        let delay = lab
            .tabs
            .iter()
            .map(|t| {
                let age = t.activity.last.elapsed();
                Duration::from_secs(if age.as_secs() < 5 {
                    5
                } else {
                    (age.as_secs() / 60 + 1) * 60
                }) - age
            })
            .min()
            .unwrap_or(Duration::from_secs(60));
        self.age_due = Some(now + delay);
    }
    pub fn filters(&mut self, c: &impl Connection, win: u32, gc: u32, lab: &Lab) -> Result<()> {
        self.paint.begin(SIDE, 32, PANE);
        self.paint.rect(10, 1, 228, 28, 8, 0x0a0b0d);
        self.paint.rect(SIDE - 1, 0, 1, 32, 0, RULE);
        for (i, (label, filter)) in [
            ("Todas", Filter::All),
            ("Espera", Filter::Waiting),
            ("Activas", Filter::Active),
        ]
        .into_iter()
        .enumerate()
        {
            let n = lab.tabs.iter().filter(|t| t.matches_filter(filter)).count();
            let x = 11 + i as i32 * 76;
            let action = A::Filter(filter);
            if self.filter == filter || self.hover == action {
                self.paint.rect(x, 2, 74, 26, 7, ACTIVE);
            }
            self.paint.text(
                x + 7,
                20,
                65,
                &format!("{label}  {n}"),
                if self.filter == filter { TEXT } else { MUTED },
                14.,
            );
            self.hit(x, HEADER + 89, 74, 28, action);
        }
        self.paint.show(c, win, gc, 0, HEADER + 88)
    }
}

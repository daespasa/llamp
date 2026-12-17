use super::*;
use crate::desk::Action as A;
use crate::selection::Point;
#[derive(Default)]
pub(super) struct TerminalMouse {
    button: u8,
    tab: Option<u64>,
    last: Option<Point>,
    start: Point,
    time: u32,
    clicks: u8,
}
fn point(lab: &Lab, d: &Desk, x: i16, y: i16) -> (usize, Point) {
    let x = (x as i32 - d.left()).max(0) as usize;
    let (cw, ch) = lab.cell();
    let w = lab.pane_width().max(1);
    let side = usize::from(x >= w && lab.divider_ratio().is_some());
    let index = lab.pane(side).unwrap();
    let size = lab.tabs[index].size;
    let row = ((i32::from(y) - 50).max(0) as usize / ch).min(size.rows as usize - 1);
    let col = ((x - side * w).saturating_sub(12) / cw).min(size.cols as usize - 1);
    (index, (row, col))
}
impl TerminalMouse {
    pub fn press(&mut self, lab: &mut Lab, d: &mut Desk, e: &ButtonPressEvent) -> A {
        let (index, at) = point(lab, d, e.event_x, e.event_y);
        let m = Modifiers::from_x11(e.state);
        if index != lab.active && e.detail < 4 {
            lab.focus(index);
            d.dirty = true;
        }
        let tab = &mut lab.tabs[index];
        let mode = tab.mode();
        let prior = self.tab;
        self.tab = Some(tab.id);
        self.button = if e.detail < 4 { e.detail } else { 0 };
        if m.ctrl && matches!(e.detail, 4 | 5) {
            return A::Zoom(if e.detail == 4 { 1 } else { -1 });
        }
        if mode.intersects(TermMode::MOUSE_MODE) && !m.shift {
            tab.send(&mouse_seq(mode, e.detail, m, at, false, false));
            return A::None;
        }
        match e.detail {
            4 | 5 => {
                tab.screen
                    .lock()
                    .unwrap()
                    .scroll_display(Scroll::Delta(if e.detail == 4 { 3 } else { -3 }));
                return A::None;
            }
            3 => {
                d.terminal_menu(lab, e.event_x.into(), e.event_y.into());
                return A::None;
            }
            2 => return A::Paste(Kind::Primary),
            1 => {}
            _ => return A::None,
        }
        let s = tab.screen.lock().unwrap();
        let row = at.0 + s.history_len().saturating_sub(s.offset);
        let col = at.1;
        if m.ctrl {
            if let Some(link) = s.visual(row).link(col).or_else(|| {
                let text = s.text(row, 1).pop()?;
                let (a, b) = word(&text, col, true);
                Some(text.chars().skip(a).take(b - a).collect())
            }) {
                d.link(link);
            }
            self.button = 0;
            return A::None;
        }
        self.clicks =
            if self.last == Some(at) && prior == self.tab && e.time.wrapping_sub(self.time) < 340 {
                self.clicks % 3 + 1
            } else {
                1
            };
        self.time = e.time;
        self.last = Some(at);
        self.start = (row, col);
        let (lo, hi) = match self.clicks {
            2 => word(&s.text(row, 1).pop().unwrap_or_default(), col, false),
            3 => (0, tab.size.cols as usize),
            _ => (col, col),
        };
        tab.selection.set(((row, lo), (row, hi)), s.discarded);
        A::None
    }
    pub fn motion(&mut self, lab: &mut Lab, d: &Desk, e: &MotionNotifyEvent) -> bool {
        if !d.in_terminal(e.event_x.into(), e.event_y.into()) && self.button == 0 {
            return false;
        }
        let (index, at) = point(lab, d, e.event_x, e.event_y);
        let tab = &mut lab.tabs[index];
        if self.button != 0 && self.tab != Some(tab.id) {
            return false;
        }
        let m = Modifiers::from_x11(e.state);
        let mode = tab.mode();
        if self.last == Some(at) {
            return false;
        }
        if mode.intersects(TermMode::MOUSE_MODE) && !m.shift {
            self.last = Some(at);
            tab.send(&mouse_seq(
                mode,
                if self.button == 0 { 6 } else { self.button },
                m,
                at,
                false,
                true,
            ));
            return false;
        }
        if self.button != 1 || self.clicks != 1 {
            return false;
        }
        self.last = Some(at);
        let s = tab.screen.lock().unwrap();
        let end = (at.0 + s.history_len().saturating_sub(s.offset), at.1);
        let (mut a, mut b) = (self.start.min(end), self.start.max(end));
        if a != b {
            b.1 += 1;
        } else {
            a.1 = b.1;
        }
        tab.selection.set((a, b), s.discarded);
        true
    }
    pub fn release(&mut self, lab: &mut Lab, d: &Desk, e: &ButtonReleaseEvent) -> Option<String> {
        let button = std::mem::take(&mut self.button);
        if button == 0 || button != e.detail {
            return None;
        }
        let (index, at) = point(lab, d, e.event_x, e.event_y);
        let tab = &lab.tabs[index];
        if Some(tab.id) != self.tab {
            return None;
        }
        let m = Modifiers::from_x11(e.state);
        let mode = tab.mode();
        if mode.intersects(TermMode::MOUSE_MODE) && !m.shift {
            tab.send(&mouse_seq(mode, button, m, at, true, false));
            return None;
        }
        (button == 1).then(|| tab.selected_text())
    }
}
fn word(text: &str, x: usize, link: bool) -> (usize, usize) {
    let chars: Vec<_> = text.chars().collect();
    let valid = |c: char| {
        !c.is_whitespace()
            && if link {
                !matches!(c, '"' | '\'' | '<' | '>')
            } else {
                c.is_alphanumeric() || "_-./~".contains(c)
            }
    };
    let mut lo = x.min(chars.len());
    let mut hi = lo;
    while lo > 0 && valid(chars[lo - 1]) {
        lo -= 1;
    }
    while hi < chars.len() && valid(chars[hi]) {
        hi += 1;
    }
    (lo, hi)
}

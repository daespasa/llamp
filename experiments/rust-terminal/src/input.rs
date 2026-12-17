//! Terminal input independent of the window system.
use super::*;
use crate::selection::{Point, Range};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::TermMode;

#[derive(Default, Copy, Clone, Debug)]
pub struct Modifiers {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

impl Modifiers {
    pub fn from_x11(state: x11rb::protocol::xproto::KeyButMask) -> Self {
        use x11rb::protocol::xproto::KeyButMask as K;
        Self {
            shift: state.contains(K::SHIFT),
            ctrl: state.contains(K::CONTROL),
            alt: state.contains(K::MOD1),
        }
    }
    fn code(self) -> u8 {
        u8::from(self.shift) + 2 * u8::from(self.alt) + 4 * u8::from(self.ctrl)
    }
}

pub fn sequence(key: &str, m: Modifiers, mode: TermMode) -> Vec<u8> {
    let modifier = m.code() + 1;
    let arrow = match key {
        "up" => "A",
        "down" => "B",
        "right" => "C",
        "left" => "D",
        "home" => "H",
        "end" => "F",
        "f1" => "P",
        "f2" => "Q",
        "f3" => "R",
        "f4" => "S",
        _ => "",
    };
    if !arrow.is_empty() {
        return if modifier != 1 {
            format!("\x1b[1;{modifier}{arrow}")
        } else if key.starts_with('f') || mode.contains(TermMode::APP_CURSOR) {
            format!("\x1bO{arrow}")
        } else {
            format!("\x1b[{arrow}")
        }
        .into_bytes();
    }
    let code = match key {
        "insert" => 2,
        "delete" => 3,
        "pageup" => 5,
        "pagedown" => 6,
        "f5" => 15,
        "f6" => 17,
        "f7" => 18,
        "f8" => 19,
        "f9" => 20,
        "f10" => 21,
        "f11" => 23,
        "f12" => 24,
        _ => 0,
    };
    if code > 0 {
        return if modifier == 1 {
            format!("\x1b[{code}~")
        } else {
            format!("\x1b[{code};{modifier}~")
        }
        .into_bytes();
    }
    let mut bytes = match key {
        "enter" => b"\r".to_vec(),
        "backspace" if m.ctrl => vec![8],
        "backspace" => vec![127],
        "tab" if m.shift => b"\x1b[Z".to_vec(),
        "tab" => vec![9],
        "escape" => vec![27],
        " " | "@" | "2" if m.ctrl => vec![0],
        "?" | "8" if m.ctrl => vec![127],
        "3" | "4" | "5" | "6" | "7" if m.ctrl && key.len() == 1 => {
            vec![key.as_bytes()[0] - b'3' + 27]
        }
        k if m.ctrl && k.len() == 1 => vec![k.as_bytes()[0] & 31],
        k if k.chars().count() == 1 => k.as_bytes().to_vec(),
        _ => return vec![],
    };
    if m.alt {
        bytes.insert(0, 27);
    }
    bytes
}

/// Never allow a clipboard payload to close its own bracketed paste.
pub fn paste_text(value: &str, bracketed: bool) -> String {
    let mut out = String::with_capacity(value.len() + 12);
    if bracketed {
        out.push_str("\x1b[200~");
    }
    let start = out.len();
    let mut cr = false;
    for c in value.chars() {
        match c {
            '\n' if cr => (),
            '\r' => out.push('\n'),
            '\n' | '\t' => out.push(c),
            _ if !c.is_control() => out.push(c),
            _ => (),
        }
        cr = c == '\r';
    }
    if out.len() == start {
        out.clear();
    } else if bracketed {
        out.push_str("\x1b[201~");
    }
    out
}

pub fn mouse_seq(
    mode: TermMode,
    button: u8,
    m: Modifiers,
    (row, col): Point,
    release: bool,
    moving: bool,
) -> Vec<u8> {
    if !mode.intersects(TermMode::MOUSE_MODE)
        || m.shift
        || (moving
            && !(mode.contains(TermMode::MOUSE_MOTION)
                || button < 4 && mode.contains(TermMode::MOUSE_DRAG)))
    {
        return vec![];
    }
    let code = match button {
        1..=3 => button - 1,
        4 | 5 => button + 60,
        _ => 3,
    };
    let flags = 4 * m.code() + if moving { 32 } else { 0 };
    if mode.contains(TermMode::SGR_MOUSE) {
        format!(
            "\x1b[<{};{};{}{}",
            code + flags,
            col + 1,
            row + 1,
            if release { 'm' } else { 'M' }
        )
        .into_bytes()
    } else {
        let mut bytes = b"\x1b[M".to_vec();
        bytes.push(32 + flags + if release { 3 } else { code });
        for v in [col, row] {
            if mode.contains(TermMode::UTF8_MOUSE) {
                let mut buf = [0; 4];
                bytes.extend_from_slice(
                    char::from_u32(33 + v.min(2014) as u32)
                        .unwrap()
                        .encode_utf8(&mut buf)
                        .as_bytes(),
                )
            } else if v <= 222 {
                bytes.push(v as u8 + 33)
            } else {
                return vec![];
            }
        }
        bytes
    }
}

#[derive(Default)]
pub struct Selection {
    pub range: Option<Range>,
    discarded: usize,
}
impl Selection {
    pub fn bounds(&self, discarded: usize) -> Option<Range> {
        let (a, b) = self.range?;
        let delta = discarded.checked_sub(self.discarded)?;
        Some((
            (a.0.checked_sub(delta)?, a.1),
            (b.0.checked_sub(delta)?, b.1),
        ))
    }
    pub fn set(&mut self, range: Range, discarded: usize) {
        self.range = Some(range);
        self.discarded = discarded;
    }
    pub fn span(&self, row: usize, cols: usize, discarded: usize) -> (usize, usize) {
        let Some((a, b)) = self.bounds(discarded) else {
            return (0, 0);
        };
        let (a, b) = (a.min(b), a.max(b));
        if row < a.0 || row > b.0 {
            return (0, 0);
        }
        (
            if row == a.0 { a.1 } else { 0 },
            if row == b.0 { b.1 } else { cols },
        )
    }
}
impl Tab {
    pub fn mode(&self) -> TermMode {
        *self.screen.lock().unwrap().term.mode()
    }
    pub fn send(&self, bytes: &[u8]) {
        if !bytes.is_empty() && self.status.get().is_none() {
            // The child may have exited after the event was queued.
            self.writer.send(bytes);
        }
    }
    pub fn paste(&self, value: &str) {
        if self.status.get().is_none() {
            self.writer.paste(
                paste_text(value, self.mode().contains(TermMode::BRACKETED_PASTE)).into_bytes(),
            )
        }
    }
    pub fn select_all(&mut self) {
        let s = self.screen.lock().unwrap();
        let grid = s.term.grid();
        self.selection.set(
            (
                (0, 0),
                (s.history_len() + grid.screen_lines() - 1, grid.columns()),
            ),
            s.discarded,
        );
    }
    pub fn selected_text(&self) -> String {
        let s = self.screen.lock().unwrap();
        self.selection
            .bounds(s.discarded)
            .map_or_else(String::new, |r| s.copy_range(r))
    }
    pub fn search(&mut self, query: &str, back: bool, repeat: bool) -> bool {
        let mut s = self.screen.lock().unwrap();
        let from = self
            .selection
            .bounds(s.discarded)
            .filter(|_| repeat)
            .map(|p| p.0);
        let Some(range) = s.locate(query, from, back) else {
            self.selection.range = None;
            return false;
        };
        let top = range.0.0.saturating_sub(s.term.grid().screen_lines() / 2);
        s.offset = s.history_len().saturating_sub(top);
        self.selection.set(range, s.discarded);
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readline_application_keys_and_bracketed_paste() {
        let plain = Modifiers::default();
        assert_eq!(sequence("up", plain, TermMode::APP_CURSOR), b"\x1bOA");
        assert_eq!(
            sequence(
                "left",
                Modifiers {
                    ctrl: true,
                    ..plain
                },
                TermMode::empty()
            ),
            b"\x1b[1;5D"
        );
        assert_eq!(sequence("é", plain, TermMode::empty()), "é".as_bytes());
        assert_eq!(
            paste_text("abc\x1b[201~\r\nxyz\0", true),
            "\x1b[200~abc[201~\nxyz\x1b[201~"
        );
    }
    #[test]
    fn selected_rows_follow_scroll_and_expire_on_rotation() {
        let mut sel = Selection::default();
        sel.set(((42, 3), (40, 7)), 100);
        assert_eq!(sel.span(39, 70, 102), (0, 70));
        assert_eq!(sel.span(38, 70, 102), (7, 70));
        assert_eq!(sel.span(40, 70, 102), (0, 3));
        assert_eq!(sel.bounds(141), None);
    }
    #[test]
    fn sgr_mouse_release_and_shift_override() {
        let m = TermMode::MOUSE_REPORT_CLICK | TermMode::SGR_MOUSE;
        assert_eq!(
            mouse_seq(m, 1, Modifiers::default(), (1, 2), true, false),
            b"\x1b[<0;3;2m"
        );
        assert!(
            mouse_seq(
                m,
                1,
                Modifiers {
                    shift: true,
                    ..Default::default()
                },
                (1, 2),
                false,
                false
            )
            .is_empty()
        );
    }
}

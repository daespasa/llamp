//! A wrapped editor for prompts, import roots, command sequences and error
//! review. Coordinates are UTF-8 byte boundaries. Wrapping never edits input.
use super::*;

const LINE: i32 = 19;
const FONT: f32 = 15.5;
const LEFT: i32 = 30;
const TOP: i32 = 34;

#[derive(Default)]
pub(super) struct Lines {
    lines: Vec<Range<usize>>,
    top: usize,
    count: usize,
    width: i32,
}
impl Lines {
    fn wrap(&mut self, paint: &Paint, text: &str, width: i32) {
        self.width = width;
        self.lines.clear();
        let mut start = 0;
        let mut x = 0.;
        for (i, c) in text.char_indices() {
            if c == '\n' {
                self.lines.push(start..i);
                start = i + 1;
                x = 0.;
                continue;
            }
            let w = paint.advance(c, FONT);
            if i > start && x + w > width as f32 {
                self.lines.push(start..i);
                start = i;
                x = 0.;
            }
            x += w;
        }
        self.lines.push(start..text.len());
    }
    fn index(&self, caret: usize) -> usize {
        self.lines
            .partition_point(|r| r.start <= caret)
            .saturating_sub(1)
    }
}

impl Editor {
    pub(super) fn invalidate_wrap(&mut self) {
        if let Some(v) = &mut self.layout {
            v.lines.clear();
        }
    }
    pub fn copy(&self) -> String {
        let selection = self.selection();
        if selection.is_empty() {
            self.text.clone()
        } else {
            self.text[selection].to_owned()
        }
    }
    pub fn cut(&mut self) -> Option<String> {
        if self.selection().is_empty() {
            return None;
        }
        let text = self.copy();
        self.insert("");
        Some(text)
    }
    // Preserve the original end of a selection across repeated Shift motion.
    pub(super) fn select_from(&mut self, start: usize, extend: bool) {
        self.anchor = if extend {
            Some(self.anchor.unwrap_or(start))
        } else {
            None
        };
        self.all = false;
    }
    pub(super) fn vertical(&mut self, key: &str, m: input::Modifiers) -> bool {
        let Some(v) = &self.layout else {
            return false;
        };
        if v.lines.is_empty() {
            return false;
        }
        let row = v.index(self.caret);
        let old = self.caret;
        match key {
            "home" if !m.ctrl => self.caret = v.lines[row].start,
            "end" if !m.ctrl => self.caret = v.lines[row].end,
            "up" | "down" | "pageup" | "pagedown" => {
                let step = if key.starts_with("page") {
                    v.count.max(2) - 1
                } else {
                    1
                };
                let next = if key.ends_with("up") {
                    row.saturating_sub(step)
                } else {
                    (row + step).min(v.lines.len() - 1)
                };
                let col = self.text[v.lines[row].start..self.caret].chars().count();
                let line = &v.lines[next];
                self.caret = self.text[line.clone()]
                    .char_indices()
                    .nth(col)
                    .map_or(line.end, |(i, _)| line.start + i);
            }
            _ => return false,
        }
        self.select_from(old, m.shift);
        true
    }
    pub(super) fn position(&mut self, p: &Paint, x: i32, y: i32) {
        if let Some(lines) = &self.layout {
            let at = lines.top + ((y - TOP).max(0) / LINE) as usize;
            if let Some(line) = lines.lines.get(at) {
                let mut left = LEFT as f32;
                self.caret = line.end;
                for (i, ch) in self.text[line.clone()].char_indices() {
                    let dx = p.advance(ch, FONT);
                    if (x as f32) < left + dx * 0.5 {
                        self.caret = line.start + i;
                        break;
                    }
                    left += dx;
                }
            } else {
                self.caret = self.text.len();
            }
            self.anchor = None;
            self.all = false;
        }
    }
    pub(super) fn draw_multiple(
        &mut self,
        p: &mut Paint,
        w: i32,
        h: i32,
        label: &str,
        focused: bool,
    ) {
        let selection = self.selection();
        let layout = self.layout.get_or_insert_with(Default::default);
        let width = (w - 2 * LEFT - 14).max(1);
        layout.wrap(p, &self.text, width);
        let cur = layout.index(self.caret);
        let total = layout.lines.len();
        let n = ((h - TOP - 7) / LINE).max(1) as usize;
        layout.count = n;
        layout.top = layout
            .top
            .min(cur)
            .max((cur + 1).saturating_sub(n))
            .min(total.saturating_sub(n));
        if !focused || self.all {
            layout.top = 0;
        }
        let start = layout.top;
        p.text(22, 21, w - 160, label, TEXT, 15.6);
        p.text(
            w - 113,
            21,
            98,
            &format!("{} / {}", cur + 1, total),
            MUTED,
            14.,
        );
        p.rect(
            16,
            26,
            w - 32,
            h - 31,
            7,
            if focused { 0x40655d } else { EDGE },
        );
        p.rect(17, 27, w - 34, h - 33, 6, 0x0f1013);
        for (i, line) in layout.lines.iter().enumerate().skip(start).take(n) {
            let top = TOP + (i - start) as i32 * LINE;
            let left = |end: usize| {
                LEFT + self.text[line.start..end]
                    .chars()
                    .map(|ch| p.advance(ch, FONT))
                    .sum::<f32>()
                    .round() as i32
            };
            let a = selection.start.max(line.start);
            let b = selection.end.min(line.end);
            let selected = (focused && a < b).then(|| (left(a), left(b)));
            let cursor = (focused && selection.is_empty() && i == cur).then(|| left(self.caret));
            if let Some((a, b)) = selected {
                p.rect(a, top, b - a, LINE, 1, 0x315350);
            }
            if let Some(x) = cursor {
                p.rect(x, top, 1, LINE, 0, MINT);
            }
            let s = &self.text[line.clone()];
            if s.contains('\t') {
                p.text(
                    LEFT,
                    top + 14,
                    width + 9,
                    &s.replace('\t', "    "),
                    TEXT,
                    FONT,
                );
            } else {
                p.text(LEFT, top + 14, width + 9, s, TEXT, FONT);
            }
        }
        if n < total {
            let track = (h - TOP - 12).max(1) as usize;
            let len = (track * n / total).max(8);
            let pos = (track.saturating_sub(len)) * start / (total - n);
            p.rect(w - 24, TOP + pos as i32, 3, len as i32, 1, 0x747984);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn line_boundaries_are_visual_and_editing_round_trips() {
        let p = Paint::new().unwrap();
        let mut lines = Lines::default();
        let value = "Espai\tÀlex\n\nacció\n";
        lines.wrap(&p, value, 12);
        assert!(lines.lines.len() > 5);
        assert_eq!(lines.lines.last().cloned(), Some(value.len()..value.len()));
        let joined = lines
            .lines
            .iter()
            .map(|r| &value[r.clone()])
            .collect::<String>();
        assert_eq!(joined, value.replace('\n', ""));
        let mut e = Editor::from("màgic\n1\nocéano".into());
        e.multi = true;
        lines.wrap(&p, &e.text, 500);
        e.layout = Some(Box::new(lines));
        let m = input::Modifiers::default();
        assert!(e.vertical("up", m));
        assert_eq!(&e.text[..e.caret], "màgic\n1");
        assert!(e.vertical("up", input::Modifiers { shift: true, ..m }));
        assert_eq!(e.cut().unwrap(), "àgic\n1");
        assert_eq!(e.text, "m\nocéano");
    }
}

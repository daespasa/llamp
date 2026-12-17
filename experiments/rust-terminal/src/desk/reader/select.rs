use super::line::Line;
use super::*;
use std::ops::Range;
use std::time::{Duration, Instant};
use unicode_width::UnicodeWidthChar;

#[derive(Default)]
pub(super) struct Selection {
    pub(super) bytes: Range<usize>,
    anchor: Option<Range<usize>>,
    last: Option<(usize, Instant, u8)>,
    publish: bool,
}
impl Selection {
    pub(super) fn all(&mut self, len: usize) {
        *self = Self {
            bytes: 0..len,
            ..Self::default()
        };
    }
    fn extend(&mut self, to: Range<usize>) {
        if let Some(from) = &self.anchor {
            self.bytes = if from.end <= to.start {
                from.end..to.start
            } else if to.end <= from.start {
                to.end..from.start
            } else {
                0..0
            };
        }
    }
}

fn word(raw: &str, at: usize) -> Range<usize> {
    fn class(c: char) -> u8 {
        if c.is_alphanumeric() || c == '_' || c.width() == Some(0) {
            1
        } else if c.is_whitespace() {
            2
        } else {
            3
        }
    }
    let Some(c) = raw[at..].chars().next() else {
        return at..at;
    };
    let category = class(c);
    let cut = |ch: char| class(ch) != category || ch == '\r' || ch == '\n';
    let a = raw[..at]
        .char_indices()
        .rev()
        .take_while(|(_, ch)| !cut(*ch))
        .last()
        .map_or(at, |(i, _)| i);
    let b = raw[at..].find(cut).map_or(raw.len(), |i| at + i);
    a..b
}

struct Position {
    edge: Range<usize>,
    glyph: usize,
    row: Range<usize>,
}
impl Reader {
    fn position(&self, x: i32, y: i32, width: i32) -> Option<Position> {
        let t = self.text()?;
        let h = self.line_height();
        let top = TOP + if self.find.is_some() { 38 } else { 0 };
        let index = self
            .y
            .saturating_add_signed((y - top).div_euclid(h) as isize);
        let Some(row) = t.rows(index).next() else {
            let at = t.raw.len();
            return Some(Position {
                edge: at..at,
                glyph: at,
                row: at..at,
            });
        };
        let start = t.byte_offset(row);
        let (edge, glyph) = Line::new(t, row, (width, h), self.x, self.raw).hit(x);
        Some(Position {
            edge,
            glyph,
            row: start..start + row.len(),
        })
    }

    pub(super) fn start_selection(&mut self, x: i32, y: i32, width: i32) {
        if y < TOP + if self.find.is_some() { 38 } else { 0 } {
            return;
        }
        let Some(Position { edge, glyph, row }) = self.position(x, y, width) else {
            return;
        };
        let clicks = match self.selection.last {
            Some((previous, at, count))
                if previous == glyph && at.elapsed() < Duration::from_millis(380) =>
            {
                count % 3 + 1
            }
            _ => 1,
        };
        let select_line = x < 66 || clicks == 3;
        let bytes = if select_line {
            row
        } else if clicks == 2 {
            word(&self.text().unwrap().raw, glyph)
        } else {
            0..0
        };
        self.selection = Selection {
            bytes,
            last: Some((glyph, Instant::now(), clicks)),
            publish: true,
            anchor: if clicks == 1 && !select_line {
                Some(edge)
            } else {
                None
            },
        };
    }

    pub(super) fn selected(&self) -> Option<&str> {
        let range = &self.selection.bytes;
        if range.is_empty() {
            return None;
        }
        self.text()?.raw.get(range.clone())
    }
}

impl Desk {
    pub(in crate::desk) fn extend_reader(&mut self, x: i32, y: i32) -> bool {
        let left = self.left();
        let Some(r) = &mut self.reader else {
            return false;
        };
        if r.selection.anchor.is_none() {
            return false;
        }
        if let Some(Position { edge, .. }) = r.position(x - left, y, self.width - left) {
            r.selection.extend(edge);
            self.dirty = true;
        }
        true
    }
    pub fn release_reader(&mut self, x: i32, y: i32) -> Option<String> {
        self.extend_reader(x, y);
        let reader = self.reader.as_mut()?;
        if !std::mem::take(&mut reader.selection.publish) {
            return None;
        }
        reader.selection.anchor = None;
        Some(reader.selected().unwrap_or_default().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visibly_same_boundary_cannot_select_invisible_formatting() {
        let mut s = Selection {
            anchor: Some(2..4),
            ..Selection::default()
        };
        s.extend(2..4);
        assert!(s.bytes.is_empty());
        s.extend(10..12);
        assert_eq!(s.bytes, 4..10);
        s.anchor = Some(10..12);
        s.extend(2..4);
        assert_eq!(s.bytes, 4..10);
    }
    #[test]
    fn words_are_utf8_aligned_and_do_not_cross_line_endings() {
        let raw = "u\ncafe\u{301}_24 ésto\r\n 東京";
        assert_eq!(&raw[word(raw, 4)], "cafe\u{301}_24");
        assert_eq!(&raw[word(raw, raw.find('é').unwrap())], "ésto");
        assert_eq!(&raw[word(raw, raw.find('京').unwrap())], "東京");
    }
}

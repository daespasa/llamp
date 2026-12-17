//! Paint and hit-test the same visible slice. Positions always refer to the
//! original UTF-8 bytes, including CRLFs, tabs and hidden Markdown markup.
use super::*;
use std::ops::Range;
use unicode_width::UnicodeWidthChar;

const INDENT: i32 = 70;
const SELECTION: u32 = 0x263e50;

enum Decoration {
    None,
    Quote,
    Bullet,
}

pub(super) struct Line<'a> {
    text: &'a Text,
    visible: &'a str,
    x: i32,
    end: i32,
    h: i32,
    cw: i32,
    font: u16,
    tint: u32,
    decoration: Decoration,
    md: bool,
}
struct Cell {
    ch: char,
    x: i32,
    width: i32,
    fg: u32,
    at: usize,
}

impl<'a> Line<'a> {
    pub(super) fn new(
        text: &'a Text,
        line: &'a str,
        (width, h): (i32, i32),
        offset: usize,
        raw: bool,
    ) -> Self {
        let cw = (h * 43 / 100).max(5);
        let count = ((width - INDENT) / cw).max(1) as usize;
        let mut chars = line.char_indices();
        let start = if offset == 0 {
            0
        } else {
            chars
                .nth(offset - 1)
                .map_or(line.len(), |(i, c)| i + c.len_utf8())
        };
        // Bound tokenization on minified lines. Leave room for non-printing
        // markup and combining marks, which take no cells.
        let end = chars.nth(count * 2 + 8).map_or(line.len(), |(i, _)| i);
        let mut s = &line[start..end];
        let mut x = INDENT;
        let mut font = (h * 85 / 100) as u16;
        let mut tint = TEXT;
        let md = text.markdown() && !raw;
        let mut decoration = Decoration::None;
        if md && offset == 0 {
            let rest = s.trim_start_matches('#');
            if rest.len() < s.len() && rest.starts_with(' ') {
                s = rest.trim_start();
                tint = MINT;
                font = h as u16;
            } else if let Some(rest) = s.strip_prefix("> ") {
                decoration = Decoration::Quote;
                x += 14;
                s = rest;
                tint = MUTED;
            } else if s.starts_with("- ") || s.starts_with("* ") {
                decoration = Decoration::Bullet;
                s = &s[2..];
                x += 2 * cw;
            }
        }
        if text.ext == "ini" && s.trim_start().starts_with('[') {
            tint = GOLD
        }
        Self {
            text,
            visible: s,
            x,
            end: width - 6,
            h,
            cw,
            font,
            tint,
            decoration,
            md,
        }
    }

    fn cells(&self, mut visit: impl FnMut(Cell)) {
        let mut s = self.visible;
        let mut x = self.x;
        let mut tint = self.tint;
        let code = !self.text.markdown()
            && !matches!(self.text.ext.as_str(), "" | "txt" | "log")
            && tint == TEXT;
        let mut origin = x;
        while !s.is_empty() && x < self.end {
            let (n, fg) = if code {
                token(s, &self.text.ext)
            } else if self.md && s.starts_with("**") {
                tint = if tint == GOLD { self.tint } else { GOLD };
                s = &s[2..];
                continue;
            } else if self.md && s.starts_with('\x60') {
                tint = if tint == BLUE { self.tint } else { BLUE };
                s = &s[1..];
                continue;
            } else {
                (s.chars().next().unwrap().len_utf8(), tint)
            };
            let base = self.text.byte_offset(s);
            for (i, ch) in s[..n].char_indices() {
                let width = if ch == '\t' {
                    4 * self.cw
                } else {
                    ch.width().unwrap_or(0) as i32 * self.cw
                };
                if width > 0 {
                    if x >= self.end {
                        return;
                    }
                    origin = x;
                } else if ch.is_control() {
                    continue;
                }
                visit(Cell {
                    ch,
                    x: origin,
                    width,
                    fg,
                    at: base + i,
                });
                x += width;
            }
            s = &s[n..];
        }
    }

    /// A visible boundary can span hidden Markdown formatting. When the
    /// selection starts here use the right edge, when it ends use the left.
    pub(super) fn hit(&self, px: i32) -> (Range<usize>, usize) {
        let start = self.text.byte_offset(self.visible);
        let mut edge = start..start;
        let mut glyph = start;
        let mut reached = false;
        let mut first = true;
        self.cells(|cell| {
            if reached {
                return;
            }
            let end = cell.at + cell.ch.len_utf8();
            if cell.width == 0 {
                if edge.end == cell.at {
                    edge = end..end
                }
                return;
            }
            if px >= cell.x {
                glyph = cell.at
            }
            if 2 * (px - cell.x) < cell.width {
                reached = true;
                if first {
                    edge.start = cell.at;
                }
                edge.end = cell.at;
            } else {
                edge = end..end;
                first = false;
            }
        });
        (edge, glyph)
    }
    pub(super) fn draw(&self, p: &mut Paint, selected: &Range<usize>) {
        let h = self.h;
        match self.decoration {
            Decoration::None => (),
            Decoration::Quote => p.rect(INDENT, 3, 2, h - 5, 0, LILAC),
            Decoration::Bullet => p.rect(INDENT + 2, h / 2 - 2, 5, 5, 2, MINT),
        }
        self.cells(
            |Cell {
                 ch,
                 x,
                 width,
                 fg,
                 at,
             }| {
                if width > 0 && selected.contains(&at) {
                    p.rect(x, 0, width, h, 0, SELECTION)
                }
                if ch != ' '
                    && ch != '\t'
                    && !crate::raster::mono_glyph(ch, self.font, |dx, dy, a| {
                        p.pixel(x + dx, h * 76 / 100 + dy, fg, a)
                    })
                {
                    crate::glyphs::paint(
                        ch.to_string(),
                        width.max(self.cw) as usize,
                        h as usize,
                        fg,
                        |i, j, color, a| p.pixel(x + i as i32, j as i32, color, a),
                    )
                }
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hit_maps_tabs_wide_characters_and_combining_marks_to_source() {
        let t = Text::new("zero\r\n\t日e\u{301}x\n".into(), "txt".into());
        let row = Line::new(&t, t.rows(1).next().unwrap(), (620, 22), 0, false);
        for (x, expected) in [(0, 6), (4, 7), (6, 10), (7, 13), (8, 14)] {
            let index = row.hit(INDENT + x * 9).0.end;
            assert_eq!(index, expected);
            assert!(t.raw.is_char_boundary(index));
        }
    }

    #[test]
    fn display_markup_and_panning_do_not_shift_the_source() {
        let t = Text::new("- **Títol**\n".into(), "md".into());
        let row = Line::new(&t, t.rows(0).next().unwrap(), (620, 22), 0, false);
        assert_eq!(
            &t.raw[row.hit(INDENT + 18).0.end..row.hit(INDENT + 63).0.start],
            "Títol"
        );
        let panned = Line::new(&t, t.rows(0).next().unwrap(), (620, 22), 5, true);
        assert_eq!(panned.hit(INDENT).0.end, 5);
    }
}

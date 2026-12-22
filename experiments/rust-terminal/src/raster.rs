//! Row rasterizer shared by the standalone X11 and GTK desktops.
use crate::history::Screen;
use ab_glyph::{Font, FontArc, FontRef, ScaleFont, VariableFont};
use alacritty_terminal::{
    event::EventListener,
    grid::Dimensions,
    index::Line,
    term::{
        TermMode,
        cell::{Cell, Flags},
    },
    vte::ansi::{Color, NamedColor},
};
use std::{borrow::Cow, cell::RefCell, collections::HashMap};
pub const BG: u32 = 0x0b0c0e;
pub const FG: u32 = 0xeff2f5;
const SELECTION: u32 = 0x25424b;
const MONO: &[u8] = include_bytes!("../../../public/assets/fonts/JetBrainsMono.ttf");
pub fn rgb(color: Color) -> u32 {
    let i = match color {
        Color::Spec(c) => return u32::from_be_bytes([0, c.r, c.g, c.b]),
        Color::Indexed(i) => i as usize,
        Color::Named(n) => n as usize,
    };
    match i {
        0..=15 => [
            0x343944, 0xff8590, 0x77dfaf, 0xf6cb83, 0x8bb8ff, 0xd0a6f5, 0x79dcec, 0xdce1ea,
            0x9ca6b7, 0xffa4af, 0xa1edc9, 0xffdea6, 0xb1d1ff, 0xe0c2ff, 0xa2eef7, 0xf8fafc,
        ][i],
        16..=231 => {
            let v = i - 16;
            let t = [0, 95, 135, 175, 215, 255];
            t[v / 36] << 16 | t[v / 6 % 6] << 8 | t[v % 6]
        }
        232..=255 => (8 + 10 * (i as u32 - 232)) * 0x10101,
        n if n == NamedColor::Background as usize => BG,
        _ => FG,
    }
}
type Glyph = Vec<(i16, i16, u8)>;
pub(crate) struct Painter {
    font: FontArc,
    bold: Option<FontArc>,
    custom: bool,
    glyphs: HashMap<(u16, u16, char, bool), Glyph>,
}
thread_local! {
    static PAINTER: RefCell<Painter> = RefCell::new(Painter::new(None));
}
#[allow(dead_code)]
pub fn mono_glyph(ch: char, h: u16, put: impl FnMut(i32, i32, u8)) -> bool {
    PAINTER.with_borrow_mut(|painter| painter.draw(ch, h, put))
}
impl Painter {
    pub(crate) fn new(face: Option<FontArc>) -> Self {
        let custom = face.is_some();
        let bold = (!custom).then(|| {
            let mut font = FontRef::try_from_slice(MONO).expect("bundled mono");
            font.set_variation(b"wght", 700.0);
            FontArc::from(font)
        });
        Self {
            font: face.unwrap_or_else(|| FontArc::try_from_slice(MONO).expect("bundled mono")),
            bold,
            custom,
            glyphs: HashMap::new(),
        }
    }
    #[allow(dead_code)]
    pub(crate) fn install(self) {
        PAINTER.with_borrow_mut(|painter| *painter = self)
    }
    pub(crate) fn draw(&mut self, ch: char, h: u16, mut put: impl FnMut(i32, i32, u8)) -> bool {
        if self.font.glyph_id(ch).0 == 0 {
            return false;
        }
        for &(x, y, a) in self.glyph(ch, h, 0, false) {
            put(i32::from(x), i32::from(y), a)
        }
        true
    }
    fn glyph(&mut self, c: char, h: u16, cell_width: u16, bold: bool) -> &Glyph {
        if self.glyphs.len() > 4096 {
            self.glyphs.clear();
        }
        let bold_font = self.bold.as_ref().filter(|_| bold);
        let font = bold_font.unwrap_or(&self.font);
        self.glyphs
            .entry((h, cell_width, c, bold))
            .or_insert_with(|| {
                let mut data = vec![];
                let id = font.glyph_id(c);
                let size = if cell_width != 0 && !self.custom {
                    h + (h / 12).max(1)
                } else {
                    h
                } as f32;
                let mut glyph = id.with_scale(size);
                if cell_width != 0 || self.custom {
                    let width = font.as_scaled(size).h_advance(id);
                    let cell = if cell_width == 0 {
                        h as f32 * 0.5
                    } else {
                        cell_width as f32
                    };
                    glyph.scale.x *= (cell / width.max(1.)).min(1.0);
                    glyph.position.x = ((cell - width).max(0.) / 2.).round();
                }
                if let Some(o) = font.outline_glyph(glyph) {
                    let base = o.px_bounds().min;
                    o.draw(|x, y, a| {
                        // Strengthen partially covered pixels so thin strokes read on black.
                        let coverage = a + 0.45 * a * (1.0 - a);
                        let alpha = (coverage * 255.).round() as u8;
                        data.push((
                            base.x as i16 + x as i16,
                            base.y as i16 + y as i16,
                            if bold && bold_font.is_none() {
                                alpha.saturating_mul(2)
                            } else {
                                alpha
                            },
                        ))
                    });
                }
                data
            })
    }
}
fn box_strokes(ch: char) -> Option<(bool, bool, bool, bool)> {
    // Left, right, up, down. Draw to the cell edges at every zoom level.
    Some(match ch {
        '─' => (true, true, false, false),
        '│' => (false, false, true, true),
        '┌' => (false, true, false, true),
        '┐' => (true, false, false, true),
        '└' => (false, true, true, false),
        '┘' => (true, false, true, false),
        '├' => (false, true, true, true),
        '┤' => (true, false, true, true),
        '┬' => (true, true, false, true),
        '┴' => (true, true, true, false),
        '┼' => (true, true, true, true),
        _ => return None,
    })
}
fn blend(a: u32, b: u32, alpha: u8) -> u32 {
    let n = alpha as u32 + 1;
    let m = 256 - n;
    ((((a & 0xff00ff) * n + (b & 0xff00ff) * m) >> 8) & 0xff00ff)
        | ((((a & 0xff00) * n + (b & 0xff00) * m) >> 8) & 0xff00)
}

#[derive(PartialEq)]
pub struct Row<'a> {
    cells: Cow<'a, [Cell]>,
    pub(crate) cursor: Option<usize>,
    cols: usize,
}
impl<E: EventListener> Screen<E> {
    pub fn visual(&self, row: usize) -> Row<'_> {
        let g = self.term.grid();
        let y = row as i32 - self.history_len() as i32;
        let live = y >= -(g.history_size() as i32) && y < g.screen_lines() as i32;
        let cells = if live {
            Cow::Borrowed(&g[Line(y)][..])
        } else {
            Cow::Owned(self.saved_cells(row))
        };
        let cursor = (live
            && g.cursor.point.line == Line(y)
            && self.term.mode().contains(TermMode::SHOW_CURSOR))
        .then_some(g.cursor.point.column.0);
        Row {
            cells,
            cursor,
            cols: g.columns(),
        }
    }
}
impl Row<'_> {
    /// Suggestions exist in the paint snapshot only. Never let a provisional
    /// suffix leak into selection, history, a copied block or the PTY itself.
    #[allow(dead_code)]
    pub(crate) fn ghost(&mut self, suffix: &str) {
        let Some(col) = self.cursor else { return };
        if col >= self.cells.len() || !self.cells[col..].iter().all(|c| c.c == ' ') {
            return;
        }
        for (c, glyph) in self.cells.to_mut()[col..].iter_mut().zip(suffix.chars()) {
            c.c = glyph;
            c.fg = Color::Indexed(8);
        }
    }

    #[allow(dead_code)]
    pub(crate) fn wraps(&self) -> bool {
        self.cells
            .last()
            .is_some_and(|c| c.flags.contains(Flags::WRAPLINE))
    }
    #[allow(dead_code)] // Only X11 keeps the last visible rows for damage tracking.
    pub fn snapshot(self) -> Row<'static> {
        Row {
            cells: Cow::Owned(self.cells.into_owned()),
            cursor: self.cursor,
            cols: self.cols,
        }
    }
    #[allow(dead_code)]
    pub(crate) fn link(&self, col: usize) -> Option<String> {
        self.cells
            .get(col)?
            .hyperlink()
            .map(|l| l.uri().to_string())
    }
    #[allow(dead_code)]
    pub(crate) fn object(&self) -> Option<(u64, usize)> {
        let cell = self.cells.first()?;
        if cell.c != '\u{fffc}' {
            return None;
        }
        let link = cell.hyperlink()?;
        let (id, idx) = link.uri().strip_prefix("llamp-image:")?.split_once(':')?;
        Some((id.parse().ok()?, idx.parse().ok()?))
    }
    pub fn used(&self, selection_end: usize) -> usize {
        let cells = &self.cells;
        let mut used = cells
            .iter()
            .rposition(|c| {
                c.c != ' '
                    || c.bg != Color::Named(NamedColor::Background)
                    || c.flags
                        .intersects(Flags::INVERSE | Flags::ALL_UNDERLINES | Flags::STRIKEOUT)
            })
            .map_or(0, |i| i + 1);
        if let Some(x) = self.cursor {
            used = used.max(x + 1);
        }

        used.max(selection_end).min(self.cols)
    }
    #[allow(dead_code)]
    pub(crate) fn cluster(&self, col: usize) -> (String, usize) {
        let c = &self.cells[col];
        let mut text = c.c.to_string();
        if let Some(extra) = c.zerowidth() {
            text.extend(extra.iter().take(20));
        }
        (text, 1 + usize::from(c.flags.contains(Flags::WIDE_CHAR)))
    }
    pub fn paint<const CLUSTERS: bool>(
        &self,
        bytes: &mut [u8],
        size: (usize, usize),
        selection: (usize, usize),
        cursor: u32,
        fallback: &mut Vec<(usize, char, u32)>,
    ) {
        let (w, h) = size;
        let width = bytes.len() / 4 / h;
        let cols = width / w;
        let cells = &self.cells;
        PAINTER.with_borrow_mut(|painter| {
            for i in 0..cols {
                let (c, mut fg, mut bg, f) = if let Some(cell) = cells.get(i) {
                    (cell.c, rgb(cell.fg), rgb(cell.bg), cell.flags)
                } else {
                    (' ', FG, BG, Flags::empty())
                };
                if f.contains(Flags::INVERSE) {
                    std::mem::swap(&mut fg, &mut bg);
                }
                if f.contains(Flags::DIM) {
                    fg = blend(fg, bg, 170);
                }
                if (selection.0..selection.1).contains(&i) {
                    bg = SELECTION;
                }
                let draw_cursor = self.cursor == Some(i);
                let under = f.intersects(Flags::ALL_UNDERLINES);
                let strike = f.contains(Flags::STRIKEOUT);
                // Reused X11 scanlines may still contain pixels from the preceding row.
                for j in 0..h {
                    let line = if (under && j == h - 2) || (strike && j == h / 2) {
                        fg
                    } else {
                        bg
                    };
                    let base = (j * width + i * w) * 4;
                    for px in bytes[base..base + 4 * w].as_chunks_mut::<4>().0 {
                        px.copy_from_slice(&line.to_ne_bytes());
                    }
                    if draw_cursor {
                        bytes[base..base + 4].copy_from_slice(&cursor.to_ne_bytes());
                        bytes[base + 4..base + 8].copy_from_slice(&cursor.to_ne_bytes());
                    }
                }
                if c == ' ' || f.contains(Flags::HIDDEN) {
                    continue;
                }
                if let Some((left, right, up, down)) = box_strokes(c) {
                    let x = w / 2;
                    let y = h / 2;
                    let pixel = fg.to_ne_bytes();
                    let from = if left { 0 } else { x };
                    let to = if right { w } else { x + 1 };
                    let at = (y * width + i * w) * 4;
                    for pixel_bytes in bytes[at + from * 4..at + to * 4].as_chunks_mut::<4>().0 {
                        *pixel_bytes = pixel;
                    }
                    for row in (if up { 0 } else { y })..(if down { h } else { y + 1 }) {
                        let at = (row * width + i * w + x) * 4;
                        bytes[at..at + 4].copy_from_slice(&pixel);
                    }
                    continue;
                }
                if (CLUSTERS && cells.get(i).and_then(|cell| cell.zerowidth()).is_some())
                    || painter.font.glyph_id(c).0 == 0
                {
                    fallback.push((i, c, fg));
                    continue;
                }
                for &(x, dy, alpha) in painter.glyph(c, h as u16, w as u16, f.contains(Flags::BOLD))
                {
                    let sy = (h * 78 / 100) as i16 + dy;
                    let sx = x + if f.contains(Flags::ITALIC) {
                        -dy / 6
                    } else {
                        0
                    };
                    if sy < 0 || sy >= h as i16 || sx < 0 || sx >= w as i16 {
                        continue;
                    }
                    let at = (sy as usize * width + i * w + sx as usize) * 4;
                    bytes[at..at + 4].copy_from_slice(&blend(fg, bg, alpha).to_ne_bytes());
                }
                if let Some(marks) = cells.get(i).and_then(|cell| cell.zerowidth()) {
                    for mark in marks {
                        fallback.push((i, *mark, fg));
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::{event::VoidListener, term::test::TermSize, vte::ansi::Processor};

    #[test]
    fn horizontal_rules_join_across_cells_at_each_zoom() {
        let mut screen = Screen::new(TermSize::new(40, 4), VoidListener);
        let mut parser = Processor::new();
        screen.advance(&mut parser, "── ".as_bytes());
        for (w, h) in [(7, 13), (10, 20), (12, 23), (22, 43)] {
            let mut pixels = vec![0; 3 * w * h * 4];
            screen
                .visual(0)
                .paint::<true>(&mut pixels, (w, h), (0, 0), 0, &mut Vec::new());
            let start = (h / 2) * 3 * w * 4;
            assert!(
                pixels[start..start + 8 * w]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|p| *p == FG.to_ne_bytes())
            );
        }
    }

    #[test]
    fn archived_colors_and_black_cells_survive_reused_scanlines() {
        let mut screen = Screen::new(TermSize::new(40, 4), VoidListener);
        let mut parser = Processor::new();
        screen.advance(
            &mut parser,
            b"\x1b[48;2;0;0;0m \x1b[48;2;12;34;56m \x1b[0m\r\n",
        );
        let mut bytes = vec![255; 2 * 10 * 20 * 4];
        for _ in 0..2 {
            let row = screen.visual(0);
            assert_eq!(row.used(0), 2);
            row.paint::<false>(&mut bytes, (10, 20), (0, 0), 0, &mut Vec::new());
            for line in bytes.as_chunks::<80>().0 {
                assert!(line[..40].iter().all(|&b| b == 0));
                assert!(
                    line[40..]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .all(|p| *p == 0x000c2238u32.to_ne_bytes())
                );
            }
            screen.advance(&mut parser, &b"x\r\n".repeat(900));
            screen.trim_cache();
            bytes.fill(255);
        }
    }
}

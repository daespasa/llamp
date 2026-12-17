//! GTK host bindings for the shared CPU terminal. No webview or per-tab renderer process.
#[allow(dead_code)]
#[path = "../../src/history.rs"]
mod history;
mod quota;
mod selection;
mod codec {
    pub fn pack(bytes: &[u8]) -> Vec<u8> {
        zstd::bulk::compress(bytes, 1).expect("in-memory zstd page")
    }
    pub fn unpack(page: &[u8]) -> Vec<u8> {
        let size = zstd::zstd_safe::get_frame_content_size(page)
            .expect("internal frame")
            .expect("known page size");
        zstd::bulk::decompress(page, size as usize).expect("in-memory zstd page")
    }
}
use ab_glyph::{Font, FontRef};
use alacritty_terminal::{
    event::{Event, EventListener},
    grid::{Dimensions, Scroll},
    index::{Column, Line},
    term::{TermMode, cell::Flags, test::TermSize},
    vte::ansi::{Color, NamedColor, Processor, Rgb},
};
use history::Screen;
use pyo3::{prelude::*, types::PyByteArray};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

type PaintedRow<'py> = (Bound<'py, PyByteArray>, Vec<(usize, char, u32)>);

#[derive(Clone, Default)]
struct Signals(Rc<RefCell<Vec<(u8, String)>>>);
impl EventListener for Signals {
    fn send_event(&self, ev: Event) {
        let pair = match ev {
            Event::Title(s) => (1, s),
            Event::ResetTitle => (1, String::new()),
            Event::PtyWrite(s) => (2, s),
            Event::ColorRequest(index, reply) => {
                let value = match index {
                    0..=255 => rgb(Color::Indexed(index as u8)),
                    257 => BG,
                    _ => FG,
                };
                let [_, r, g, b] = value.to_be_bytes();
                (2, reply(Rgb { r, g, b }))
            }
            Event::Bell => (3, String::new()),
            _ => return,
        };
        self.0.borrow_mut().push(pair);
    }
}

const BG: u32 = 0x030303;
const FG: u32 = 0xe3e7ed;
fn rgb(color: Color) -> u32 {
    let i = match color {
        Color::Spec(c) => return u32::from_be_bytes([0, c.r, c.g, c.b]),
        Color::Indexed(i) => i as usize,
        Color::Named(n) => n as usize,
    };
    match i {
        0..=15 => [
            0x343944, 0xff858e, 0x80dec0, 0xf1c784, 0x8eb6ff, 0xc8a6f1, 0x81d6e5, 0xd7dce5,
            0x828c9d, 0xff9fa6, 0x99e8cb, 0xfbd698, 0xa4c7ff, 0xd3baff, 0x91e8f4, 0xf8fafc,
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
struct Painter {
    font: FontRef<'static>,
    glyphs: HashMap<(u16, char), Glyph>,
}
thread_local! {
    static PAINTER: RefCell<Painter> = RefCell::new(Painter {
        font: FontRef::try_from_slice(include_bytes!(
            "../../../../public/assets/fonts/JetBrainsMono.ttf"
        )).expect("bundled mono"),
        glyphs: HashMap::new(),
    });
}
impl Painter {
    fn glyph(&mut self, c: char, h: u16) -> &Glyph {
        if self.glyphs.len() > 4096 {
            self.glyphs.clear();
        }
        self.glyphs.entry((h, c)).or_insert_with(|| {
            let mut data = vec![];
            let glyph = self.font.glyph_id(c).with_scale(h as f32);
            if let Some(o) = self.font.outline_glyph(glyph) {
                let base = o.px_bounds().min;
                o.draw(|x, y, a| {
                    data.push((
                        base.x as i16 + x as i16,
                        base.y as i16 + y as i16,
                        (a * 255.) as u8,
                    ))
                });
            }
            data
        })
    }
}
fn blend(a: u32, b: u32, alpha: u8) -> u32 {
    let n = alpha as u32 + 1;
    let m = 256 - n;
    ((((a & 0xff00ff) * n + (b & 0xff00ff) * m) >> 8) & 0xff00ff)
        | ((((a & 0xff00) * n + (b & 0xff00) * m) >> 8) & 0xff00)
}

#[pyclass(unsendable)]
struct Canvas {
    screen: Screen<Signals>,
    events: Signals,
    parser: Processor,
    has_output: bool,
}
#[pymethods]
impl Canvas {
    #[new]
    fn new() -> Self {
        let events = Signals::default();
        Self {
            screen: Screen::new(TermSize::new(80, 24), events.clone()),
            events,
            parser: Processor::new(),
            has_output: false,
        }
    }
    fn resize(&mut self, cols: usize, rows: usize) {
        let size = TermSize::new(cols.clamp(2, 512), rows.clamp(1, 256));
        // Growing an 80x24 grid allocates up to 1000 spare rows. Before any
        // bytes arrive we can initialize exactly the two visible grids.
        if self.has_output {
            self.screen.resize(size);
        } else {
            self.screen = Screen::new(size, self.events.clone());
        }
    }
    fn feed(&mut self, data: &[u8]) -> Vec<(u8, String)> {
        self.has_output = true;
        self.screen.advance(&mut self.parser, data);
        self.events.0.take()
    }
    fn trim(&mut self) {
        self.screen.trim_cache();
        self.screen.term.grid_mut().truncate();
        {
            #[cfg(all(target_os = "linux", target_env = "gnu"))]
            // SAFETY: this thread-safe glibc operation releases unused heap pages only.
            unsafe {
                libc::malloc_trim(0);
            }
        }
    }
    fn first_row(&self) -> usize {
        self.screen.discarded
    }
    fn state(&self) -> (usize, usize, usize, usize, u32, bool) {
        let s = &self.screen;
        let p = s.term.grid().cursor.point;
        let n = s.history_len();
        (
            p.column.0,
            n + p.line.0 as usize,
            n,
            n - s.offset.min(n),
            s.term.mode().bits(),
            s.has_spare_rows(),
        )
    }
    fn scroll(&mut self, top: usize) {
        self.screen.scroll_display(Scroll::Top);
        self.screen
            .scroll_display(Scroll::Delta(-(top.min(30000) as i32)));
    }
    fn lines(&self, start: usize, count: usize) -> Vec<String> {
        self.screen.text(start, count)
    }
    fn selected_text(&self, bounds: selection::Range) -> String {
        self.copy_range(bounds)
    }
    fn find(
        &self,
        query: &str,
        back: bool,
        previous: Option<selection::Point>,
    ) -> Option<selection::Range> {
        self.locate(query, previous, back)
    }
    fn link(&self, row: usize, col: usize) -> Option<String> {
        let g = self.screen.term.grid();
        let y = row as i32 - self.screen.history_len() as i32;
        if y < -(g.history_size() as i32) {
            return self
                .screen
                .saved_cells(row)
                .get(col)?
                .hyperlink()
                .map(|l| l.uri().to_string());
        }
        if y >= g.screen_lines() as i32 || col >= g.columns() {
            return None;
        }
        g[Line(y)][Column(col)]
            .hyperlink()
            .map(|l| l.uri().to_string())
    }
    fn paint<'py>(
        &self,
        py: Python<'py>,
        row: usize,
        w: u16,
        h: u16,
        selection: (usize, usize),
        cursor: u32,
    ) -> PyResult<PaintedRow<'py>> {
        let g = self.screen.term.grid();
        let y = row as i32 - self.screen.history_len() as i32;
        let w = w.clamp(2, 64) as usize;
        let h = h.clamp(4, 128) as usize;

        let mut fallback = vec![];
        let live = y >= -(g.history_size() as i32) && y < g.screen_lines() as i32;
        let saved;
        let cells = if live {
            &g[Line(y)][..]
        } else {
            saved = self.screen.saved_cells(row);
            &saved[..]
        };
        let mut used = cells
            .iter()
            .rposition(|c| {
                c.c != ' '
                    || c.bg != Color::Named(NamedColor::Background)
                    || c.flags
                        .intersects(Flags::INVERSE | Flags::ALL_UNDERLINES | Flags::STRIKEOUT)
            })
            .map_or(0, |i| i + 1);
        if live && g.cursor.point.line == Line(y) {
            used = used.max(g.cursor.point.column.0 + 1);
        }
        let cols = used.max(selection.1).min(g.columns());
        let width = cols * w;
        let pixels = PyByteArray::new_with(py, width * h * 4, |bytes| {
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
                        fg = blend(fg, bg, 140);
                    }
                    if (selection.0..selection.1).contains(&i) {
                        bg = 0x34585a;
                    }
                    let draw_cursor = live
                        && g.cursor.point.line == Line(y)
                        && g.cursor.point.column == Column(i)
                        && self.screen.term.mode().contains(TermMode::SHOW_CURSOR);
                    let under = f.intersects(Flags::ALL_UNDERLINES);
                    let strike = f.contains(Flags::STRIKEOUT);
                    if bg != 0 || under || strike || draw_cursor {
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
                    }
                    if c == ' ' || f.contains(Flags::HIDDEN) {
                        continue;
                    }
                    if painter.font.glyph_id(c).0 == 0 {
                        fallback.push((i, c, fg));
                        continue;
                    }
                    for &(x, dy, alpha) in painter.glyph(c, h as u16) {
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
                        let a = if f.contains(Flags::BOLD) {
                            alpha.saturating_mul(2)
                        } else {
                            alpha
                        };
                        bytes[at..at + 4].copy_from_slice(&blend(fg, bg, a).to_ne_bytes());
                    }
                    if let Some(marks) = cells.get(i).and_then(|cell| cell.zerowidth()) {
                        for mark in marks {
                            fallback.push((i, *mark, fg));
                        }
                    }
                }
            });
            Ok(())
        })?;
        Ok((pixels, fallback))
    }
}
#[pymodule]
fn llamp_screen(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(quota::quota_ring, m)?)?;
    m.add_class::<Canvas>()
}

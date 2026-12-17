//! GTK host bindings for the shared CPU terminal. No webview or per-tab renderer process.
#[allow(dead_code)]
#[path = "../../src/history.rs"]
mod history;
mod quota;
#[path = "../../src/selection.rs"]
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
#[path = "../../src/raster.rs"]
mod raster;
use alacritty_terminal::{
    event::{Event, EventListener},
    grid::{Dimensions, Scroll},
    index::{Column, Line},
    term::test::TermSize,
    vte::ansi::{Color, Processor, Rgb},
};
use history::Screen;
use pyo3::{prelude::*, types::PyByteArray};
use raster::{BG, FG, rgb};
use std::{cell::RefCell, rc::Rc};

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
        self.screen.copy_range(bounds)
    }
    fn find(
        &self,
        query: &str,
        back: bool,
        previous: Option<selection::Point>,
    ) -> Option<selection::Range> {
        self.screen.locate(query, previous, back)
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
        let visual = self.screen.visual(row);
        let w = w.clamp(2, 64) as usize;
        let h = h.clamp(4, 128) as usize;
        let mut fallback = vec![];
        let width = visual.used(selection.1) * w;
        let pixels = PyByteArray::new_with(py, width * h * 4, |bytes| {
            visual.paint(bytes, (w, h), selection, cursor, &mut fallback);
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

//! Compact scrollback for the lab's plain-text renderers.
//! Keep the live grid and a small reflow window in Alacritty. Older physical
//! rows retain the text they displayed at their original width.
use alacritty_terminal::{
    Term,
    event::EventListener,
    grid::{Dimensions, Scroll},
    index::{Column, Line},
    term::{Config, TermMode, cell::LineLength, test::TermSize},
    vte::ansi::Processor,
};
use lz4_flex::block::{compress_prepend_size, decompress_size_prepended};
use std::collections::VecDeque;

const LIMIT: usize = 30_000;
const PAGE: usize = 256;
const RECENT: usize = 64;

#[derive(Default)]
struct Archive {
    pages: VecDeque<Box<[u8]>>,
    tail: String,
    tail_rows: usize,
    skipped: usize,
}

impl Archive {
    fn len(&self) -> usize {
        self.pages.len() * PAGE + self.tail_rows - self.skipped
    }
    fn append(&mut self, term: &Term<impl EventListener>, y: Line) {
        let row = &term.grid()[y];
        for cell in &row[..row.line_length()] {
            self.tail.push(cell.c);
            if let Some(extra) = cell.zerowidth() {
                self.tail.extend(extra);
            }
        }
        self.tail.push('\n');
        self.tail_rows += 1;
        if self.tail_rows == PAGE {
            self.pages
                .push_back(compress_prepend_size(self.tail.as_bytes()).into_boxed_slice());
            self.tail.clear();
            self.tail_rows = 0;
        }
    }
    fn retain_last(&mut self, count: usize) {
        self.skipped += self.len().saturating_sub(count);
        while self.skipped >= PAGE {
            self.pages.pop_front();
            self.skipped -= PAGE;
        }
    }
    fn read(&self, start: usize, count: usize) -> Vec<String> {
        let mut out = Vec::with_capacity(count);
        let mut index = start + self.skipped;
        while out.len() < count {
            let page = index / PAGE;
            let decoded;
            let text = if page == self.pages.len() {
                self.tail.as_str()
            } else {
                decoded = decompress_size_prepended(&self.pages[page]).expect("in-memory LZ4 page");
                std::str::from_utf8(&decoded).expect("archived UTF-8")
            };
            out.extend(
                text.split_terminator('\n')
                    .skip(index % PAGE)
                    .take(count - out.len())
                    .map(String::from),
            );
            index = (page + 1) * PAGE;
        }
        out
    }
}

pub struct Screen<E> {
    term: Term<E>,
    archive: Archive,
    offset: usize,
    recent: usize,
    spare_rows: bool,
    resized_alt: bool,
}

impl<E: EventListener> Screen<E> {
    pub fn new(size: TermSize, events: E) -> Self {
        Self {
            term: Term::new(
                Config {
                    scrolling_history: LIMIT,
                    ..Default::default()
                },
                &size,
                events,
            ),
            archive: Archive::default(),
            offset: 0,
            recent: 0,
            spare_rows: false,
            resized_alt: false,
        }
    }
    fn alternate(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }
    pub fn advance(&mut self, parser: &mut Processor, bytes: &[u8]) {
        // Check the native history after erases, resets and screen switches, even
        // when the same PTY read also includes the next command's output.
        for chunk in bytes.chunks(512) {
            for part in chunk.split_inclusive(|b| matches!(b, b'J' | b'c' | b'h' | b'l')) {
                parser.advance(&mut self.term, part);
                if !self.alternate() {
                    self.compact(self.resized_alt);
                    self.resized_alt = false;
                }
            }
        }
    }
    fn compact(&mut self, resizing: bool) {
        let n = self.term.grid().history_size();
        if !resizing && n < self.recent {
            self.archive = Archive::default();
            self.offset = 0;
        }
        if self.offset != 0 {
            self.offset = self
                .offset
                .saturating_add(n)
                .saturating_sub(self.recent)
                .min(n + self.archive.len())
                .min(LIMIT);
        }
        self.recent = n;
        if n >= RECENT + PAGE {
            for row in (RECENT + 1..=n).rev() {
                self.archive.append(&self.term, Line(-(row as i32)));
            }
            let grid = self.term.grid_mut();
            grid.update_history(RECENT);
            grid.update_history(LIMIT);
            self.recent = RECENT;
            self.spare_rows = true;
        }
        self.archive.retain_last(LIMIT - self.recent);
    }
    pub fn has_spare_rows(&self) -> bool {
        self.spare_rows && !self.alternate()
    }
    pub fn trim_cache(&mut self) -> bool {
        if self.has_spare_rows() {
            self.spare_rows = false;
            self.term.grid_mut().truncate();
            return true;
        }
        false
    }

    pub fn resize(&mut self, size: TermSize) {
        self.term.resize(size);
        if self.alternate() {
            self.resized_alt = true;
        } else {
            self.compact(true);
        }
    }
    pub fn scroll_display(&mut self, scroll: Scroll) {
        if self.alternate() {
            return;
        }
        let rows = self.term.grid().screen_lines();
        let max = self.archive.len() + self.recent;
        self.offset = match scroll {
            Scroll::PageUp => (self.offset + rows).min(max),
            Scroll::PageDown => self.offset.saturating_sub(rows),
            Scroll::Top => max,
            Scroll::Bottom => 0,
            Scroll::Delta(d) => self.offset.saturating_add_signed(d as isize).min(max),
        };
    }
    pub fn lines(&self) -> Vec<String> {
        let g = self.term.grid();
        let offset = if self.alternate() { 0 } else { self.offset };
        let old = offset.saturating_sub(self.recent);
        let mut lines = self
            .archive
            .read(self.archive.len() - old, old.min(g.screen_lines()));
        for row in lines.len()..g.screen_lines() {
            let y = Line(row as i32 - offset as i32);
            let mut s = String::new();
            for col in 0..g.columns() {
                let cell = &g[y][Column(col)];
                s.push(
                    if offset == 0
                        && g.cursor.point.line == y
                        && g.cursor.point.column == Column(col)
                        && cell.c == ' '
                    {
                        '▏'
                    } else {
                        cell.c
                    },
                );
                if let Some(extra) = cell.zerowidth() {
                    s.extend(extra);
                }
            }
            s.truncate(s.trim_end().len());
            lines.push(s);
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::event::VoidListener;
    fn filled(n: usize) -> Screen<VoidListener> {
        let mut s = Screen::new(TermSize::new(117, 31), VoidListener);
        let mut parser = Processor::new();
        let mut input = String::new();
        for i in 1..=n {
            input.push_str(&format!("{i}\r\n"));
        }
        for chunk in input.as_bytes().chunks(4093) {
            s.advance(&mut parser, chunk);
        }
        s
    }
    #[test]
    fn every_row_survives_rotation_and_paging() {
        let mut s = filled(62_000);
        assert_eq!(s.archive.len() + s.recent, LIMIT);
        assert!(s.term.grid().history_size() < RECENT + PAGE);
        for offset in (1..=LIMIT).rev().step_by(31) {
            s.offset = offset;
            for (i, row) in s.lines().iter().enumerate() {
                assert_eq!(row, &(62002 - 31 - offset + i).to_string());
            }
        }
    }
    #[test]
    fn page_anchor_and_alternate_screen() {
        let mut s = filled(1000);
        let mut p = Processor::new();
        s.scroll_display(Scroll::Top);
        let top = s.lines();
        assert_eq!(top[0], "1");
        s.advance(&mut p, b"next\r\n");
        assert_eq!(s.lines(), top);
        s.advance(&mut p, b"\x1b[?1049h\x1b[Halternate");
        assert!(s.lines()[0].starts_with("alternate"));
        s.advance(&mut p, b"\x1b[?1049l");
        assert_eq!(s.lines(), top);
        s.scroll_display(Scroll::PageDown);
        assert_eq!(s.lines()[0], "32");
        s.scroll_display(Scroll::PageUp);
        assert_eq!(s.lines(), top);
    }
    #[test]
    fn erase_and_reset_remove_archived_pages() {
        for clear in [b"\x1b[3J".as_slice(), b"\x1bc"] {
            let mut s = filled(1000);
            let mut p = Processor::new();
            for b in clear {
                s.advance(&mut p, &[*b]);
            }
            assert_eq!(s.archive.len() + s.recent, 0);
        }
    }
    #[test]
    fn archived_unicode_blank_and_overwritten_lines() {
        let mut s = Screen::new(TermSize::new(80, 10), VoidListener);
        let mut p = Processor::new();
        for b in "Àçò e\u{301}\r\n\r\nold\rnew\r\n".as_bytes() {
            s.advance(&mut p, &[*b]);
        }
        s.advance(&mut p, &b"abc\r\n".repeat(900));
        s.resize(TermSize::new(120, 18));
        s.scroll_display(Scroll::Top);
        assert_eq!(&s.lines()[..3], &["Àçò e\u{301}", "", "new"]);
    }

    #[test]
    fn tab_history_survives_trimming_and_new_output() {
        let mut s = filled(30_500);
        let mut p = Processor::new();
        s.scroll_display(Scroll::PageUp);
        let page = s.lines();
        assert!(s.trim_cache());
        assert!(!s.trim_cache());
        assert_eq!(s.lines(), page);
        s.advance(&mut p, &b"new data\r\n".repeat(900));
        assert_eq!(s.lines(), page);
        s.scroll_display(Scroll::Bottom);
        assert_eq!(s.lines()[29], "new data");
        s.scroll_display(Scroll::Top);
        assert_eq!(s.lines()[0], "1371");
    }

    #[test]
    fn resizing_the_alternate_screen_keeps_primary_history() {
        let mut s = filled(1200);
        let mut p = Processor::new();
        s.advance(&mut p, b"\x1b[?1049h");
        s.resize(TermSize::new(117, 40));
        s.advance(&mut p, b"\x1b[?1049l");
        s.scroll_display(Scroll::Top);
        assert_eq!(s.lines()[0], "1");
    }
}

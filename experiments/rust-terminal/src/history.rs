//! Text and sparse style changes are compressed separately so search never decodes styles.
//! Keep the live grid and a small reflow window in Alacritty. Older physical
//! rows retain the text they displayed at their original width.
#[path = "history/text.rs"]
pub(crate) mod text;
use crate::codec;
use alacritty_terminal::{
    Term,
    event::EventListener,
    grid::{Dimensions, Scroll},
    index::{Column, Line},
    term::{
        Config, TermMode,
        cell::{Cell, LineLength},
        test::TermSize,
    },
    vte::ansi::Processor,
};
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
        text::append(&mut self.tail, &row[..row.line_length()]);
        self.finish_line();
    }
    fn finish_line(&mut self) {
        self.tail.push('\n');
        self.tail_rows += 1;
        if self.tail_rows == PAGE {
            self.pages
                .push_back(codec::pack(self.tail.as_bytes()).into_boxed_slice());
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
    // Remove a suffix that moved back into the live grid. Keep the
    // leading skip count when the first compressed page is only partly live.
    fn pop_rows(&mut self, mut count: usize) {
        debug_assert!(count <= self.len());
        while count > self.tail_rows {
            count -= self.tail_rows;
            self.tail = String::from_utf8(codec::unpack(&self.pages.pop_back().expect("page")))
                .expect("archived UTF-8");
            self.tail_rows = PAGE;
        }
        self.tail_rows -= count;
        if self.tail_rows == 0 {
            self.tail.clear()
        } else if count > 0 {
            self.tail.truncate(
                self.tail
                    .match_indices('\n')
                    .nth(self.tail_rows - 1)
                    .expect("row")
                    .0
                    + 1,
            );
        }
        if self.len() == 0 {
            *self = Self::default();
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
                decoded = codec::unpack(&self.pages[page]);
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
    pub(crate) term: Term<E>,
    archive: Archive,
    styles: Archive,
    pub(crate) offset: usize,
    pub(crate) discarded: usize,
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
            styles: Archive::default(),
            offset: 0,
            discarded: 0,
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
            self.styles = Archive::default();
            self.discarded = 0;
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
        // A reflow (or returning from a resized alternate screen) may have
        // consumed every native history row. Keep an actual saved row so an
        // ED 3 or reset remains observable even in that state.
        if resizing && n == 0 {
            self.restore_recent(1);
        }
        if self.recent >= RECENT + PAGE {
            self.archive_rows(RECENT);
        }
        self.discarded += (self.archive.len() + self.recent).saturating_sub(LIMIT);
        self.archive.retain_last(LIMIT - self.recent);
        self.styles.retain_last(LIMIT - self.recent);
    }
    fn archive_rows(&mut self, keep: usize) {
        for row in (keep + 1..=self.recent).rev() {
            let y = Line(-(row as i32));
            self.archive.append(&self.term, y);
            let mut runs = Vec::new();
            let default = Cell::default();
            let mut prior = &default;
            for (col, cell) in self.term.grid()[y][..].iter().enumerate() {
                if (cell.fg, cell.bg, cell.flags, &cell.extra)
                    != (prior.fg, prior.bg, prior.flags, &prior.extra)
                {
                    runs.push((col, cell));
                    prior = cell;
                }
            }
            if !runs.is_empty() {
                self.styles
                    .tail
                    .push_str(&serde_json::to_string(&runs).expect("cell runs"));
            }
            self.styles.finish_line();
        }
        let grid = self.term.grid_mut();
        grid.update_history(keep);
        grid.update_history(LIMIT);
        self.recent = keep;
        self.spare_rows = true;
    }
    pub fn has_spare_rows(&self) -> bool {
        self.spare_rows && !self.alternate()
    }
    pub fn trim_cache(&mut self) -> bool {
        if self.has_spare_rows() {
            // A short reflow window is sufficient once a burst has settled.
            if self.recent > 16 {
                self.archive_rows(16);
            }
            self.spare_rows = false;
            self.term.grid_mut().truncate();
            return true;
        }
        false
    }

    fn restore_recent(&mut self, want: usize) {
        use alacritty_terminal::term::cell::Flags;
        let need = want.saturating_sub(self.recent).min(self.archive.len());
        if need == 0 {
            return;
        }
        let width = self.term.grid().columns();
        let start = self.archive.len() - need;
        let text = self.archive.read(start, need);
        let style = self.styles.read(start, need);
        let mut rows = Vec::new();
        let mut taken = 0;
        // Read newest first. A row from an older, wider viewport can span
        // several lines here. Do not lose its suffix or split a wide glyph.
        for (mut text, style) in text.into_iter().zip(style).rev() {
            text::physical(&mut text);
            let cells = Self::decode_cells(&text, &style, width.max(text.chars().count()));
            let first = rows.len();
            let mut rest = cells.as_slice();
            while rest.len() > width {
                let wide = width > 1 && rest[width - 1].flags.contains(Flags::WIDE_CHAR);
                let n = width - usize::from(wide);
                let mut line = rest[..n].to_vec();
                if wide {
                    let mut gap = Cell::default();
                    gap.flags.insert(Flags::LEADING_WIDE_CHAR_SPACER);
                    line.push(gap);
                }
                line[width - 1].flags.insert(Flags::WRAPLINE);
                rows.push(line);
                rest = &rest[n..];
            }
            rows.push(rest.to_vec());
            rows[first..].reverse();
            taken += 1;
            if rows.len() >= need {
                break;
            }
        }
        self.archive.pop_rows(taken);
        self.styles.pop_rows(taken);
        let grid = self.term.grid_mut();
        grid.update_history(self.recent + rows.len());
        // initialize_all is bounded by the temporary history limit above.
        grid.initialize_all();
        grid.update_history(LIMIT);
        for cells in rows {
            self.recent += 1;
            let row = &mut grid[Line(-(self.recent as i32))];
            for (col, cell) in cells.into_iter().enumerate() {
                row[Column(col)] = cell;
            }
        }
        self.spare_rows = true;
    }
    pub fn resize(&mut self, size: TermSize) {
        if !self.alternate() {
            let grow = size
                .screen_lines
                .saturating_sub(self.term.grid().screen_lines());
            if grow > 0 {
                self.restore_recent(grow + 1);
            }
        }
        self.term.resize(size);
        // Reflow can reserve extra grid rows even without new PTY output.
        self.spare_rows = true;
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
        let max = self.history_len();
        self.offset = match scroll {
            Scroll::PageUp => (self.offset + rows).min(max),
            Scroll::PageDown => self.offset.saturating_sub(rows),
            Scroll::Top => max,
            Scroll::Bottom => 0,
            Scroll::Delta(d) => self.offset.saturating_add_signed(d as isize).min(max),
        };
    }
    pub fn history_len(&self) -> usize {
        if self.alternate() {
            0
        } else {
            self.archive.len() + self.recent
        }
    }

    /// The public row numbers used by the desktop start at the oldest saved row.
    pub fn text(&self, start: usize, count: usize) -> Vec<String> {
        let mut lines = self.encoded_rows(start, count);
        for row in &mut lines {
            text::physical(row);
        }
        lines
    }
    pub(crate) fn encoded_rows(&self, start: usize, count: usize) -> Vec<String> {
        let grid = self.term.grid();
        let history = self.history_len();
        let end = start
            .saturating_add(count)
            .min(history + grid.screen_lines());
        let archived = if self.alternate() {
            0
        } else {
            self.archive.len()
        };
        let mut lines = self
            .archive
            .read(start, end.min(archived).saturating_sub(start));
        for n in start.max(archived)..end {
            let row = &grid[Line(n as i32 - history as i32)];
            let mut s = String::new();
            text::append(&mut s, &row[..row.line_length()]);
            lines.push(s);
        }
        lines
    }

    /// Only the desktop needs archived color and link information.
    #[allow(dead_code)]
    pub fn saved_cells(&self, row: usize) -> Vec<Cell> {
        if self.alternate() || row >= self.archive.len() {
            return Vec::new();
        }
        let changes = self.styles.read(row, 1).pop().unwrap();
        let text = self.text(row, 1).pop().unwrap();
        Self::decode_cells(&text, &changes, self.term.grid().columns())
    }
    fn decode_cells(text: &str, changes: &str, width: usize) -> Vec<Cell> {
        let runs: Vec<(usize, Cell)> = if changes.is_empty() {
            vec![]
        } else {
            serde_json::from_str(changes).expect("internal style page")
        };
        let mut result = Vec::new();
        let mut chars = text.chars().peekable();
        let mut style = Cell::default();
        let mut changes = runs.into_iter().peekable();
        for col in 0..width {
            if changes.peek().is_some_and(|(x, _)| *x == col) {
                style = changes.next().unwrap().1;
            }
            if chars.peek().is_none() && style.bg == Cell::default().bg && changes.peek().is_none()
            {
                break;
            }
            style.c = chars.next().unwrap_or(' ');
            if let Some(extra) = style.zerowidth() {
                for _ in extra {
                    chars.next();
                }
            }
            result.push(style.clone());
        }
        result
    }

    pub fn lines(&self) -> Vec<String> {
        let g = self.term.grid();
        let offset = if self.alternate() { 0 } else { self.offset };
        let old = offset.saturating_sub(self.recent);
        let mut lines = self.text(self.archive.len() - old, old.min(g.screen_lines()));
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
    fn repeated_idle_trims_keep_absolute_rows_and_style_pages_aligned() {
        let mut s = Screen::new(TermSize::new(60, 10), VoidListener);
        let mut p = Processor::new();
        let mut count = 0;
        for _ in 0..87 {
            let mut input = String::new();
            for _ in 0..393 {
                count += 1;
                input.push_str(&format!("\x1b[34m{count}\x1b[0m\r\n"));
            }
            s.advance(&mut p, input.as_bytes());
            assert!(s.trim_cache());
            assert!(s.recent <= 16);
            assert_eq!(s.discarded + s.history_len() + 9, count);
            for row in [0, 255, 256, s.archive.len() - 1] {
                let cells = s.saved_cells(row);
                assert!(cells.iter().all(|c| c.fg == cells[0].fg));
                assert_ne!(cells[0].fg, Cell::default().fg);
                let text: String = cells.iter().map(|c| c.c).collect();
                assert_eq!(text, (s.discarded + row + 1).to_string());
            }
        }
        s.advance(&mut p, b"\x1b[3J");
        assert_eq!((s.discarded, s.history_len()), (0, 0));
    }

    #[test]
    fn expanding_a_settled_window_recovers_compressed_lines_and_preserves_erase() {
        let mut s = filled(70_000);
        s.trim_cache();
        let before = s.history_len();
        let expected = s.text(before - 83, 114);
        s.resize(TermSize::new(117, 114));
        assert_eq!(s.history_len() + 83, before);
        assert_eq!(s.text(s.history_len(), 114), expected);
        s.advance(&mut Processor::new(), b"\x1b[3J");
        assert_eq!(s.history_len(), 0);
    }
    #[test]
    fn clearing_history_after_a_large_resize_also_expires_the_archive() {
        let mut s = filled(1300);
        s.trim_cache();
        s.resize(TermSize::new(126, 91));
        let mut parser = Processor::new();
        for b in b"\x1b[3J" {
            s.advance(&mut parser, &[*b]);
        }
        assert_eq!(s.history_len(), 0);
    }

    #[test]
    fn large_growth_and_shrink_keeps_links_styles_and_the_page_prefix() {
        let mut s = Screen::new(TermSize::new(80, 8), VoidListener);
        let mut p = Processor::new();
        let data = "\x1b[34m\x1b]8;;https://example.test/test\x1b\\València e\u{301}\x1b]8;;\x1b\\\x1b[0m\r\n";
        s.advance(&mut p, data.repeat(1024).as_bytes());
        for rows in [360, 42, 326, 31, 309, 27] {
            s.trim_cache();
            s.resize(TermSize::new(80, rows));
            assert_eq!(s.history_len() + rows, 1025);
            let first = &s.term.grid()[Line(0)][Column(0)];
            assert_eq!(first.c, 'V');
            assert_ne!(first.fg, Cell::default().fg);
            assert!(first.hyperlink().is_some());
            assert_eq!(s.text(0, 1024), vec!["València e\u{301}"; 1024]);
        }
    }

    #[test]
    fn archive_partial_front_and_back_can_be_consumed_and_reused() {
        let mut a = Archive::default();
        for n in 0..550 {
            a.tail.push_str(&format!("{n}"));
            a.finish_line();
        }
        a.retain_last(310);
        a.pop_rows(300);
        assert_eq!(a.len(), 10);
        assert_eq!(
            a.read(0, 10),
            (240..250).map(|i| i.to_string()).collect::<Vec<_>>()
        );
        a.pop_rows(10);
        assert_eq!(a.len(), 0);
        a.tail.push_str("refilled");
        a.finish_line();
        assert_eq!(a.read(0, 1), ["refilled"]);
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

    #[test]
    fn archived_cells_preserve_sgr_and_osc8() {
        let mut s = Screen::new(TermSize::new(80, 10), VoidListener);
        let mut p = Processor::new();
        s.advance(
            &mut p,
            b"\x1b[31mred\x1b[0m \x1b]8;;https://example.org\x07click\x1b]8;;\x07\r\n",
        );
        let before = s.term.grid()[Line(0)][..Column(9)].to_vec();
        s.advance(&mut p, &b"line\r\n".repeat(900));
        assert_eq!(s.saved_cells(0), before);
        assert_eq!(s.text(0, 1), ["red click"]);
    }
}

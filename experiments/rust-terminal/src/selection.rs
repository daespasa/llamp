//! Selection endpoints are terminal columns. Scan physical rows in page-sized
//! batches, carrying only the current match across soft line breaks.
use crate::history::{Screen, text};
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use std::collections::VecDeque;

pub type Point = (usize, usize);
pub type Range = (Point, Point);

fn fold(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    match c {
        'ς' => 'σ',
        'ſ' => 's',
        'ı' => 'i',
        _ => c.to_lowercase().next().unwrap(),
    }
}

// Prefix lengths let a literal match straddle even the archive/live boundary
// without concatenating (or re-reading) a potentially enormous logical line.
fn prefixes(q: &[char]) -> Vec<usize> {
    let mut prefix = vec![0; q.len()];
    let mut k = 0;
    for i in 1..q.len() {
        while k > 0 && q[k] != q[i] {
            k = prefix[k - 1];
        }
        if q[k] == q[i] {
            k += 1
        }
        prefix[i] = k;
    }
    prefix
}

impl<E: EventListener> Screen<E> {
    pub fn copy_range(&self, (a, b): Range) -> String {
        let ((first, start), (last, stop)) = (a.min(b), a.max(b));
        if a == b {
            return String::new();
        }
        let end = last
            .saturating_add(1)
            .min(self.history_len() + self.term.grid().screen_lines());
        let mut output = String::new();
        let mut join = false;
        for base in (first..end).step_by(256) {
            for (i, s) in self
                .encoded_rows(base, (end - base).min(256))
                .into_iter()
                .enumerate()
            {
                let row = base + i;
                if row != first && !join {
                    output.push('\n');
                }
                join = text::wraps(&s);
                let lo = if row == first { start } else { 0 };
                let hi = if row == last { stop } else { usize::MAX };
                if s.is_ascii() && !s.bytes().any(|b| b <= 3) {
                    output.push_str(&s[lo.min(s.len())..hi.min(s.len())]);
                } else {
                    for (ch, x, y) in text::glyphs(&s) {
                        if x >= hi {
                            break;
                        }
                        if y > lo {
                            output.push(ch);
                        }
                    }
                }
            }
        }
        output
    }

    /// Keep a bounded neighborhood for double click and Ctrl-click. It also
    /// allows a wrapped URL or path to be picked from its continuation.
    pub fn word(&self, point: Point, link: bool) -> Range {
        let (row, col) = point;
        let mut token: Option<Range> = None;
        let mut prev = None;
        let begin = row.saturating_sub(32);
        for (i, s) in self
            .encoded_rows(begin, row - begin + 33)
            .into_iter()
            .enumerate()
        {
            let y = begin + i;
            for (ch, x, end) in text::glyphs(&s) {
                if prev == Some((y, x)) {
                    continue;
                } // combining mark
                prev = Some((y, x));
                let ok = if link {
                    !ch.is_whitespace() && !matches!(ch, '"' | '\'' | '<' | '>')
                } else {
                    ch.is_alphanumeric() || "_-./~".contains(ch)
                };
                if ok {
                    let span = token.get_or_insert(((y, x), (y, end)));
                    span.1 = (y, end);
                } else {
                    if let Some(span) = token.take()
                        && span.0 <= point
                        && point < span.1
                    {
                        return span;
                    }
                    if (y, x) >= (row, col) {
                        break;
                    }
                }
            }
            if !text::wraps(&s) {
                if let Some(span) = token.take()
                    && span.0 <= point
                    && point < span.1
                {
                    return span;
                }
                if y >= row {
                    break;
                }
            }
        }
        token
            .filter(|s| s.0 <= point && point < s.1)
            .unwrap_or((point, point))
    }

    pub fn locate(&self, query: &str, previous: Option<Point>, back: bool) -> Option<Range> {
        if query.is_empty() {
            return None;
        }
        let q = query.chars().map(fold).collect::<Vec<_>>();
        let prefix = prefixes(&q);
        let mut positions = VecDeque::new();
        let mut matched = 0;
        let (mut candidate, mut wrapped) = (None, None);
        let end = self.history_len() + self.term.grid().screen_lines();
        for base in (0..end).step_by(256) {
            for (i, s) in self
                .encoded_rows(base, (end - base).min(256))
                .into_iter()
                .enumerate()
            {
                let row = base + i;
                for (ch, x, y) in text::glyphs(&s) {
                    let c = fold(ch);
                    while matched > 0 && q[matched] != c {
                        matched = prefix[matched - 1];
                    }
                    if q[matched] != c {
                        continue;
                    }
                    while positions.len() > matched {
                        positions.pop_front();
                    }
                    positions.push_back((row, x));
                    matched += 1;
                    if matched == q.len() {
                        let hit = (positions[0], (row, y));
                        if back {
                            wrapped = Some(hit);
                            if previous.is_none_or(|p| hit.0 < p) {
                                candidate = Some(hit);
                            }
                        } else if previous.is_none_or(|p| hit.0 > p) {
                            return Some(hit);
                        } else if wrapped.is_none() {
                            wrapped = Some(hit);
                        }
                        matched = prefix[matched - 1];
                    }
                }
                if !text::wraps(&s) {
                    matched = 0;
                }
            }
        }
        candidate.or(wrapped)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_wraps_both_ways_and_copy_preserves_original_case() {
        use alacritty_terminal::{event::VoidListener, term::test::TermSize, vte::ansi::Processor};
        let mut c = Screen::new(TermSize::new(80, 24), VoidListener);
        let mut parser = Processor::new();
        c.advance(&mut parser, "Àbc ÀBC\r\n".as_bytes());
        c.advance(&mut parser, &b"data\r\n".repeat(900));
        c.advance(&mut parser, "àbc".as_bytes());
        let first = c.locate("àBc", None, false).unwrap();
        let second = c.locate("àBc", Some(first.0), false).unwrap();
        let last = c.locate("àBc", Some(first.0), true).unwrap();
        assert_eq!(c.copy_range(first), "Àbc");
        assert_eq!(c.copy_range((second.1, second.0)), "ÀBC");
        assert_eq!(c.copy_range(last), "àbc");
        assert_eq!(c.locate("Àbc", Some(last.0), false), Some(first));
        assert_eq!(c.locate("Àbc", Some(last.0), true), Some(second));
        assert_eq!(c.copy_range((first.0, last.1)).matches("data").count(), 900);
        assert!(c.locate("missing", None, false).is_none());
    }
    #[test]
    fn wrapped_search_spans_archived_pages_and_soft_wraps_are_not_line_breaks() {
        use alacritty_terminal::{event::VoidListener, term::test::TermSize, vte::ansi::Processor};
        let mut c = Screen::new(TermSize::new(8, 4), VoidListener);
        let mut parser = Processor::new();
        c.advance(&mut parser, &b"x\r\n".repeat(255));
        c.advance(&mut parser, b"hello ABCDE123\r\nline2\r\n");
        c.advance(&mut parser, &b"z\r\n".repeat(800));
        c.trim_cache();
        let range = ((255, 6), (256, 3));
        assert_eq!(c.copy_range(range), "ABCDE");
        assert_eq!(c.locate("abcde", None, true), Some(range));
        assert!(c.locate("123line2", None, false).is_none());
        assert_eq!(c.copy_range(((255, 0), (257, 5))), "hello ABCDE123\nline2");
    }
    #[test]
    fn selection_offsets_follow_wide_cells_and_keep_combining_marks() {
        use alacritty_terminal::{event::VoidListener, term::test::TermSize, vte::ansi::Processor};
        let mut c = Screen::new(TermSize::new(9, 4), VoidListener);
        let mut parser = Processor::new();
        c.advance(&mut parser, "A漢e\u{301}BCDE中\r\n".as_bytes());
        for _ in 0..2 {
            assert_eq!(c.copy_range(((0, 0), (1, 2))), "A漢e\u{301}BCDE中");
            assert_eq!(c.copy_range(((0, 2), (0, 3))), "漢");
            assert_eq!(c.copy_range(((0, 3), (0, 4))), "e\u{301}");
            assert_eq!(c.locate("e\u{301}B", None, true), Some(((0, 3), (0, 5))));
            assert_eq!(c.locate("DE中", None, false), Some(((0, 6), (1, 2))));
            c.advance(&mut parser, &b"z\r\n".repeat(800));
            c.trim_cache();
        }
    }
    #[test]
    fn literal_overlapping_matches_repeat_and_wrap() {
        use alacritty_terminal::{event::VoidListener, term::test::TermSize, vte::ansi::Processor};
        let mut c = Screen::new(TermSize::new(8, 4), VoidListener);
        c.advance(&mut Processor::new(), b"aaaa");
        assert_eq!(c.locate("aaa", Some((0, 0)), false), Some(((0, 1), (0, 4))));
        assert_eq!(c.locate("aaa", Some((0, 1)), true), Some(((0, 0), (0, 3))));
    }
}

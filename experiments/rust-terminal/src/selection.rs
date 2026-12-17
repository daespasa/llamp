//! Literal search and copying on compressed terminal rows.
//! Only one page at a time crosses the archive boundary. Offsets exposed to
//! the GTK adapter are Unicode character indices, never UTF-8 byte positions.
use crate::history::Screen;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;

pub type Point = (usize, usize);
pub type Range = (Point, Point);

fn fold(text: &str) -> String {
    // Preserve a one-to-one mapping to the original character indices.
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    text.chars()
        .map(|c| match c {
            'ς' => 'σ',
            'ſ' => 's',
            'ı' => 'i',
            _ => c.to_lowercase().next().unwrap(),
        })
        .collect()
}

impl<E: EventListener> Screen<E> {
    pub fn copy_range(&self, (a, b): Range) -> String {
        let ((first, start), (last, stop)) = (a.min(b), a.max(b));
        let end = last
            .saturating_add(1)
            .min(self.history_len() + self.term.grid().screen_lines());
        let mut output = String::new();
        for base in (first..end).step_by(256) {
            for (i, text) in self
                .text(base, (end - base).min(256))
                .into_iter()
                .enumerate()
            {
                let row = base + i;
                if row != first {
                    output.push('\n');
                }
                if row != first && row != last {
                    output.push_str(&text);
                } else {
                    let lo = if row == first { start } else { 0 };
                    let hi = if row == last { stop } else { usize::MAX };
                    output.extend(text.chars().take(hi).skip(lo));
                }
            }
        }
        output
    }

    pub fn locate(&self, query: &str, previous: Option<Point>, back: bool) -> Option<Range> {
        if query.is_empty() {
            return None;
        }
        let query = fold(query);
        let width = query.chars().count();
        let end = self.history_len() + self.term.grid().screen_lines();
        let anchor = previous.map_or(if back { end - 1 } else { 0 }, |p| p.0.min(end - 1));
        let ranges = if back {
            [(0, anchor + 1), (anchor, end)]
        } else {
            [(anchor, end), (0, anchor + 1)]
        };
        for (turn, (mut lo, mut hi)) in ranges.into_iter().enumerate() {
            if turn == 1 && previous.is_none() {
                break;
            }
            while lo < hi {
                let count = (hi - lo).min(256);
                let base = if back { hi - count } else { lo };
                let rows = self.text(base, count);
                for i in 0..count {
                    let offset = if back { count - 1 - i } else { i };
                    let row = base + offset;
                    let line = fold(&rows[offset]);
                    let mut hit = None;
                    let (mut bytes, mut column) = (0, 0);
                    for (at, _) in line.match_indices(query.as_str()) {
                        column += line[bytes..at].chars().count();
                        bytes = at;
                        if turn == 0
                            && row == anchor
                            && previous
                                .is_some_and(|(_, x)| if back { column >= x } else { column <= x })
                        {
                            continue;
                        }
                        hit = Some(((row, column), (row, column + width)));
                        if !back {
                            break;
                        }
                    }
                    if hit.is_some() {
                        return hit;
                    }
                }
                if back {
                    hi -= count;
                } else {
                    lo += count;
                }
            }
        }
        None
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
}

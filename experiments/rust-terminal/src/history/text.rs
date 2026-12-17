//! Cell positions for selection without deserializing color runs. These C0
//! controls cannot be printable PTY cells. Only exceptional cells and soft
//! breaks need extra bytes. ASCII logs still store exactly their original text.
use alacritty_terminal::term::cell::{Cell, Flags};

const WRAP: char = '\0';
const WIDE: char = '\x01';
const GAP: char = '\x02';
const EXTRA: char = '\x03';

pub(super) fn append(s: &mut String, row: &[Cell]) {
    for cell in row {
        if cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            s.push(GAP);
            continue;
        }
        if cell.flags.contains(Flags::WIDE_CHAR) {
            s.push(WIDE);
        }
        s.push(cell.c);
        if let Some(extra) = cell.zerowidth() {
            for c in extra {
                s.push(EXTRA);
                s.push(*c);
            }
        }
    }
    if row
        .last()
        .is_some_and(|c| c.flags.contains(Flags::WRAPLINE))
    {
        s.push(WRAP);
    }
}

/// Recover the original physical row, including placeholders for wide
/// characters. Style runs and the renderer use one slot per terminal cell.
pub(super) fn physical(encoded: &mut String) {
    if wraps(encoded) {
        encoded.pop();
    }
    if encoded.bytes().any(|b| b <= EXTRA as u8) {
        *encoded = encoded
            .chars()
            .filter_map(|c| match c {
                WIDE | EXTRA => None,
                GAP => Some(' '),
                _ => Some(c),
            })
            .collect()
    }
}
pub(crate) fn wraps(s: &str) -> bool {
    s.ends_with(WRAP)
}

/// Each scalar and its half-open screen column span. A combining mark shares
/// its parent's span. A wide character can be selected from either half.
pub(crate) fn glyphs(encoded: &str) -> impl Iterator<Item = (char, usize, usize)> + '_ {
    let mut chars = encoded.chars();
    let (mut column, mut span) = (0, (0, 0));
    std::iter::from_fn(move || {
        loop {
            let c = chars.next()?;
            match c {
                WRAP => return None,
                GAP => column += 1,
                EXTRA => return Some((chars.next()?, span.0, span.1)),
                _ => {
                    let (c, width) = if c == WIDE {
                        (chars.next()?, 2)
                    } else {
                        (c, 1)
                    };
                    span = (column, column + width);
                    column += 1;
                    return Some((c, span.0, span.1));
                }
            }
        }
    })
}

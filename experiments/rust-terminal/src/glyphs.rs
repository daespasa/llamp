//! System font fallback is lazy. Request only missing cells, in batches, and
//! keep their masks here. Font lookup, shaping and color emoji never block an
//! input event or keep the font stack in the terminal process.
use anyhow::{Result, ensure};
use std::cell::RefCell;
use std::collections::HashMap;
use std::process::Command;

const MAX_BYTES: usize = 768 * 1024;
const MAX_TILES: usize = 1536;
const BATCH: usize = 128;
pub type Key = (String, u16, u16);
pub enum Tile {
    Mask(Box<[u8]>),
    Color(Box<[u8]>),
}
impl Tile {
    fn new(raw: &[u8]) -> Self {
        let px = raw.as_chunks::<4>().0;
        // White, premultiplied glyphs need just one opacity byte per pixel.
        if px
            .iter()
            .all(|v| v[0] == v[3] && v[1] == v[3] && v[2] == v[3])
        {
            Self::Mask(px.iter().map(|p| p[3]).collect())
        } else {
            // The desktop blends straight colors into an existing scanline.
            let mut out = raw.to_vec();
            for [b, g, r, a] in out.as_chunks_mut::<4>().0 {
                if *a > 0 && *a != 255 {
                    for c in [b, g, r] {
                        *c = (u16::from(*c) * 255 / u16::from(*a)).min(255) as u8;
                    }
                }
            }
            Self::Color(out.into_boxed_slice())
        }
    }
    fn bytes(&self) -> usize {
        match self {
            Self::Mask(a) | Self::Color(a) => a.len(),
        }
    }
    fn draw(&self, w: usize, fg: u32, mut put: impl FnMut(usize, usize, u32, u8)) {
        match self {
            Self::Mask(data) => {
                for (i, &a) in data.iter().enumerate() {
                    if a > 0 {
                        put(i % w, i / w, fg, a)
                    }
                }
            }
            Self::Color(data) => {
                for (i, &[b, g, r, a]) in data.as_chunks::<4>().0.iter().enumerate() {
                    if a > 0 {
                        put(i % w, i / w, u32::from_le_bytes([b, g, r, 0]), a)
                    }
                }
            }
        }
    }
}

struct Entry {
    tile: Option<Tile>,
    used: u64,
}
#[derive(Default)]
struct Cache {
    entries: HashMap<Key, Entry>,
    pending: Vec<Key>,
    bytes: usize,
    frame: u64,
    swept: Option<u64>,
    busy: bool,
    refresh: bool,
    disabled: bool,
}
impl Cache {
    fn request(&mut self, key: Key) -> Option<&Tile> {
        if self.entries.contains_key(&key) {
            let item = self.entries.get_mut(&key).unwrap();
            item.used = self.frame;
            return item.tile.as_ref();
        }
        if self.disabled || self.pending.len() >= BATCH {
            return None;
        }
        if self.entries.len() >= MAX_TILES || self.bytes >= MAX_BYTES {
            // Evict old views only. A single dense viewport must never cause
            // an infinite decode, repaint and eviction loop.
            if self.swept == Some(self.frame) {
                return None;
            }
            self.swept = Some(self.frame);
            self.entries.retain(|_, entry| {
                let stale = entry.used != self.frame && entry.tile.is_some();
                if stale {
                    self.bytes -= entry.tile.as_ref().unwrap().bytes();
                }
                !stale
            });
            if self.entries.len() >= MAX_TILES || self.bytes >= MAX_BYTES {
                return None;
            }
        }
        self.entries.insert(
            key.clone(),
            Entry {
                tile: None,
                used: self.frame,
            },
        );
        self.pending.push(key);
        None
    }
    fn finish(&mut self, keys: Vec<Key>, result: Result<Vec<Tile>>) {
        self.busy = false;
        self.refresh = true;
        let Ok(tiles) = result else {
            self.disabled = true;
            self.pending.clear();
            self.entries.retain(|_, v| v.tile.is_some());
            return;
        };
        for (key, tile) in keys.into_iter().zip(tiles) {
            if let Some(item) = self.entries.get_mut(&key) {
                if self.bytes + tile.bytes() <= MAX_BYTES {
                    self.bytes += tile.bytes();
                    item.tile = Some(tile);
                } else {
                    // Empty masks are cached until the view changes.
                    item.tile = Some(Tile::Mask(Box::default()));
                }
            }
        }
    }
}
thread_local! {static GLYPHS:RefCell<Cache>=RefCell::new(Cache::default());}

pub fn begin_frame() -> bool {
    GLYPHS.with_borrow_mut(|c| {
        if std::mem::take(&mut c.refresh) {
            true
        } else {
            c.frame = c.frame.wrapping_add(1);
            false
        }
    })
}
pub fn paint(
    text: String,
    w: usize,
    h: usize,
    fg: u32,
    mut put: impl FnMut(usize, usize, u32, u8),
) {
    if text.is_empty()
        || text.len() > 96
        || text.chars().any(|c| c.is_control())
        || !(1..=64).contains(&w)
        || !(1..=64).contains(&h)
    {
        return;
    }
    GLYPHS.with_borrow_mut(|c| {
        let missing = if let Some(tile) = c.request((text, w as u16, h as u16)) {
            tile.draw(w, fg, &mut put);
            tile.bytes() == 0
        } else {
            c.disabled || c.swept == Some(c.frame)
        };
        if missing && w > 3 && h > 5 {
            for y in 2..h - 2 {
                for x in 1..w - 1 {
                    if y == 2 || y == h - 3 || x == 1 || x == w - 2 {
                        put(x, y, fg, 155);
                    }
                }
            }
        }
    });
}
pub fn batch() -> Option<Vec<Key>> {
    GLYPHS.with_borrow_mut(|c| {
        if c.busy || c.pending.is_empty() || c.disabled {
            return None;
        }
        c.busy = true;
        Some(std::mem::take(&mut c.pending))
    })
}
pub fn render(keys: &[Key]) -> Result<Vec<Tile>> {
    let n: usize = keys
        .iter()
        .map(|(_, w, h)| *w as usize * *h as usize * 4)
        .sum();
    let mut cmd = Command::new(std::env::current_exe()?.with_file_name("llamp-glyphs"));
    cmd.env_clear();
    for var in [
        "HOME",
        "LANG",
        "XDG_CONFIG_HOME",
        "XDG_CACHE_HOME",
        "XDG_DATA_HOME",
        "XDG_DATA_DIRS",
    ] {
        if let Some(value) = std::env::var_os(var) {
            cmd.env(var, value);
        }
    }
    let raw = crate::preview::convert(cmd, &serde_json::to_vec(keys)?, n as u64, "fuentes")?;
    ensure!(raw.len() == n, "Imagen de fuente incompleta");
    let mut p = 0;
    Ok(keys
        .iter()
        .map(|(_, w, h)| {
            let start = p;
            p += *w as usize * *h as usize * 4;
            Tile::new(&raw[start..p])
        })
        .collect())
}
pub fn accept(keys: Vec<Key>, result: Result<Vec<Tile>>) {
    GLYPHS.with_borrow_mut(|c| c.finish(keys, result));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mono_masks_are_tinted_and_color_tiles_keep_their_rgb() {
        let mask = Tile::new(&[55; 4]);
        assert_eq!(mask.bytes(), 1);
        mask.draw(1, 0xace, |_, _, fg, a| assert_eq!((fg, a), (0xace, 55)));
        let color = Tile::new(&[0, 0, 90, 90]);
        color.draw(1, 0xace, |_, _, fg, a| assert_eq!((fg, a), (0xff0000, 90)));
    }
    #[test]
    fn one_batch_at_a_time_and_bounded_growth_with_a_dense_view() {
        let mut c = Cache::default();
        for n in 0..4000 {
            c.request((n.to_string(), 20, 20));
            if c.pending.len() == BATCH {
                let keys = std::mem::take(&mut c.pending);
                let tiles = keys.iter().map(|_| Tile::new(&[25; 4 * 20 * 20])).collect();
                c.finish(keys, Ok(tiles));
            }
        }
        assert!(c.entries.len() <= MAX_TILES && c.bytes <= MAX_BYTES);
        c.frame += 1;
        c.request(("other".to_string(), 20, 20));
        assert!(c.entries.len() < MAX_TILES);
    }
}

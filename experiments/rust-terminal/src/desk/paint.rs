use ab_glyph::{Font, FontArc, ScaleFont};
use anyhow::Result;
use x11rb::{
    connection::Connection,
    protocol::xproto::{ChangeGCAux, ClipOrdering, ConnectionExt, ImageFormat, Rectangle},
};

pub type Icon = &'static [u8; 256];
pub const TEXT: u32 = 0xe3e6ed;
pub const MUTED: u32 = 0xa2a7b2;
pub const PANE: u32 = 0x101114;
pub const RULE: u32 = 0x26282d;
pub const ACTIVE: u32 = 0x26282d;
pub const HOVER: u32 = 0x202126;
pub const MINT: u32 = 0x79dfbf;
pub const ALERT: u32 = 0xff9088;
pub const POP: u32 = 0x202126;

// Pixel coverage of the edge, evaluated once per scanline.
pub(super) fn round_inset(radius: i32, distance: i32) -> f32 {
    if distance >= radius {
        return 0.;
    }
    let r = radius as f32;
    let dy = r - distance as f32 - 0.5;
    r - (r * r - dy * dy).sqrt()
}

pub struct Paint {
    pub(super) font: FontArc,
    pub(super) preview: Option<crate::raster::Painter>,
    buf: Vec<u8>,
    width: i32,
    height: i32,
}

pub(super) const POPUP_RADIUS: usize = 12;
impl Paint {
    pub(super) fn builtin() -> FontArc {
        FontArc::try_from_slice(include_bytes!("../../../../public/assets/fonts/Inter.ttf"))
            .expect("bundled UI font")
    }

    pub fn new() -> Result<Self> {
        Ok(Self {
            font: Self::builtin(),
            preview: None,
            buf: vec![],
            width: 0,
            height: 0,
        })
    }
    pub fn begin(&mut self, w: i32, h: i32, color: u32) {
        let (w, h) = (w.max(1), h.max(1));
        self.width = w;
        self.height = h;
        self.buf.resize((w * h * 4) as usize, 0);
        for px in self.buf.as_chunks_mut::<4>().0 {
            *px = color.to_le_bytes();
        }
    }
    pub fn show(&self, c: &impl Connection, win: u32, gc: u32, x: i32, y: i32) -> Result<()> {
        // Keep X requests small even on wide displays.
        let stride = self.width as usize * 4;
        let rows = (120 * 1024 / stride).max(1);
        for (i, pixels) in self.buf.chunks(rows * stride).enumerate() {
            c.put_image(
                ImageFormat::Z_PIXMAP,
                win,
                gc,
                self.width as _,
                (pixels.len() / stride) as _,
                x as _,
                (y + (i * rows) as i32) as _,
                0,
                24,
                pixels,
            )?;
        }
        Ok(())
    }
    pub fn rgba(&mut self, x: i32, y: i32, width: usize, image: &[u8]) {
        for (i, &[r, g, b, a]) in image.as_chunks::<4>().0.iter().enumerate() {
            self.pixel(
                x + (i % width) as i32,
                y + (i / width) as i32,
                u32::from_be_bytes([0, r, g, b]),
                a,
            );
        }
    }
    pub fn pixel(&mut self, x: i32, y: i32, rgb: u32, alpha: u8) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height || alpha == 0 {
            return;
        }
        let pos = ((y * self.width + x) * 4) as usize;
        let fg = rgb.to_le_bytes();
        for (dst, src) in self.buf[pos..pos + 3].iter_mut().zip(fg) {
            *dst = ((*dst as u16 * (255 - alpha) as u16 + src as u16 * alpha as u16) / 255) as u8;
        }
    }
    /// Clip rounded corners on the server. A dialog is sent in short bands,
    /// so opening it never allocates a screen-sized background or blur buffer.
    pub fn popup(
        &mut self,
        c: &impl Connection,
        win: u32,
        gc: u32,
        (x, y): (i32, i32),
        (top, bottom): (bool, bool),
    ) -> Result<()> {
        const R: usize = POPUP_RADIUS;
        const OUTLINE: u32 = 0x3c3f47;
        let (w, h) = (self.width, self.height);
        let mut clip = [Rectangle::default(); 2 * R + 1];
        let mut count = 0;
        let radius = (R as i32).min(w / 2).min((h - 1) / 2);
        let first = if top { radius } else { 0 };
        let last = if bottom { radius } else { 0 };
        let mut add = |inset: i32, row: i32, height: i32| {
            clip[count] = Rectangle {
                x: inset as _,
                y: row as _,
                width: (w - 2 * inset) as _,
                height: height as _,
            };
            count += 1;
        };
        let mut curve = |d: i32| {
            let inset = round_inset(radius, d).round() as i32;
            let thickness = if d == 0 {
                w - 2 * inset
            } else {
                (round_inset(radius, d - 1).round() as i32 - inset).max(1)
            };
            for row in [
                if top { d } else { -1 },
                if bottom { h - 1 - d } else { -1 },
            ] {
                if row < 0 {
                    continue;
                }
                self.rect(inset, row, thickness, 1, 0, OUTLINE);
                if d != 0 {
                    self.rect(w - inset - thickness, row, thickness, 1, 0, OUTLINE)
                }
            }
            inset
        };
        for d in 0..first {
            add(curve(d), d, 1)
        }
        add(0, first, h - first - last);
        for d in (0..last).rev() {
            let inset = if top {
                round_inset(radius, d).round() as i32
            } else {
                curve(d)
            };
            add(inset, h - 1 - d, 1)
        }
        self.rect(0, first, 1, h - first - last, 0, OUTLINE);
        self.rect(w - 1, first, 1, h - first - last, 0, OUTLINE);
        if count > 1 {
            c.set_clip_rectangles(ClipOrdering::YX_BANDED, gc, x as _, y as _, &clip[..count])?;
        }
        let result = self.show(c, win, gc, x, y);
        if count > 1 {
            c.change_gc(gc, &ChangeGCAux::new().clip_mask(0u32))?;
        }
        result
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let r = r.clamp(0, w.min(h) / 2);
        let start = y.max(0);
        let end = y.saturating_add(h).min(self.height);
        for row in start..end {
            let dist = (row - y).min(h - 1 - (row - y));
            let exact = round_inset(r, dist);
            let inset = exact.ceil() as i32;
            let a = x.saturating_add(inset);
            let b = x.saturating_add(w - inset);
            if exact.fract() != 0.0 {
                let alpha = ((inset as f32 - exact) * 255.).round() as u8;
                self.pixel(a - 1, row, color, alpha);
                self.pixel(b, row, color, alpha);
            }
            let left = a.max(0);
            let right = b.min(self.width);
            if right <= left {
                continue;
            }
            let base = row as usize * self.width as usize;
            let span = &mut self.buf[(base + left as usize) * 4..(base + right as usize) * 4];
            for px in span.as_chunks_mut::<4>().0 {
                *px = color.to_le_bytes()
            }
        }
    }
    /// Move and fade a narrow band in its existing scratch buffer. The hit
    /// areas are fixed from the first frame and terminal cells never move.
    pub(super) fn reveal(&mut self, amount: f32, dx: i32, range: std::ops::Range<i32>, bg: u32) {
        if amount <= 0. {
            return;
        }
        let shift = (dx as f32 * amount).round() as i32;
        let opacity = (amount * 140.).round() as u16;
        let bg = bg.to_le_bytes();
        let left = range.start.clamp(0, self.width) as usize;
        let right = range.end.clamp(0, self.width) as usize;
        if right <= left {
            return;
        }
        let step = shift.unsigned_abs() as usize;
        for row in self
            .buf
            .as_chunks_mut::<4>()
            .0
            .chunks_exact_mut(self.width as usize)
        {
            let area = &mut row[left..right];
            let end = area.len() - step.min(area.len());
            if shift > 0 && step < area.len() {
                area.copy_within(..end, step);
                area[..step].fill(bg);
            } else if shift < 0 && step < area.len() {
                area.copy_within(step.., 0);
                area[end..].fill(bg);
            }
            for px in area {
                if *px == bg {
                    continue;
                }
                for k in 0..3 {
                    px[k] = ((px[k] as u16 * (256 - opacity) + bg[k] as u16 * opacity) >> 8) as u8;
                }
            }
        }
    }
    pub fn icon(&mut self, x: i32, y: i32, icon: Icon, color: u32) {
        for (i, &v) in icon.iter().enumerate() {
            self.pixel(x + i as i32 % 16, y + i as i32 / 16, color, v)
        }
    }
    pub(super) fn measure(&self, text: &str, size: f32) -> i32 {
        text.chars()
            .map(|ch| self.advance(ch, size))
            .sum::<f32>()
            .ceil() as i32
    }
    pub fn advance(&self, ch: char, size: f32) -> f32 {
        let font = self.font.as_scaled(size);
        if ch == '\t' {
            4. * font.h_advance(font.glyph_id(' '))
        } else if font.glyph_id(ch).0 == 0 {
            size
        } else {
            font.h_advance(font.glyph_id(ch))
        }
    }
    pub fn text(&mut self, x: i32, baseline: i32, max: i32, text: &str, color: u32, size: f32) {
        let font = self.font.clone();
        let scaled = font.as_scaled(size);
        let mut left = x as f32;
        let mut chars = text.chars().peekable();
        while let Some(mut ch) = chars.next() {
            let mut id = scaled.glyph_id(ch);
            let mut step = if id.0 == 0 {
                size
            } else {
                scaled.h_advance(id)
            };
            let clipped =
                left + step + (if chars.peek().is_some() { 5. } else { 0. }) > (x + max) as f32;
            if clipped {
                ch = '…';
                id = scaled.glyph_id(ch);
                step = scaled.h_advance(id);
            }
            if left + step > (x + max) as f32 {
                break;
            }
            if id.0 == 0 {
                let h = size.round() as usize;
                crate::glyphs::paint(ch.to_string(), h, h, color, |x, y, fg, a| {
                    self.pixel(
                        left as i32 + x as i32,
                        baseline - h as i32 * 4 / 5 + y as i32,
                        fg,
                        a,
                    )
                })
            } else if let Some(o) = scaled.outline_glyph(
                id.with_scale_and_position(size, ab_glyph::point(left, baseline as f32)),
            ) {
                let top = o.px_bounds().min;
                o.draw(|i, j, v| {
                    self.pixel(
                        top.x as i32 + i as i32,
                        top.y as i32 + j as i32,
                        color,
                        (v * 255.) as u8,
                    )
                });
            }
            if clipped {
                break;
            }
            left += step;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipped_and_rounded_spans_are_symmetric() {
        let mut p = Paint::new().unwrap();
        p.begin(23, 18, 0);
        p.rect(0, 0, 23, 18, 8, 0xffffff);
        let px = |x: usize, y: usize| p.buf[(y * 23 + x) * 4];
        assert_eq!(px(0, 0), 0);
        assert!(px(5, 0) > 0 && px(5, 0) < 255);
        assert_eq!(px(10, 9), 255);
        for y in 0..18 {
            for x in 0..23 {
                assert_eq!(px(x, y), px(22 - x, 17 - y));
            }
        }
        p.begin(10, 7, 0);
        p.rect(-10, -10, 14, 13, 0, 0xabcdef);
        p.rect(50, 0, 40, 22, 4, 0xffffff);
        assert_eq!(p.buf.chunks(4).filter(|c| c[0] > 0).count(), 12);
    }
}

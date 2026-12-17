use ab_glyph::{Font, FontRef, ScaleFont};
use anyhow::Result;
use x11rb::{
    connection::Connection,
    protocol::xproto::{ConnectionExt, ImageFormat},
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

pub struct Paint {
    font: FontRef<'static>,
    buf: Vec<u8>,
    width: i32,
    height: i32,
}

impl Paint {
    pub fn new() -> Result<Self> {
        Ok(Self {
            font: FontRef::try_from_slice(include_bytes!(
                "../../../../public/assets/fonts/Inter.ttf"
            ))?,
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
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32) {
        for j in 0..h {
            let d = (r - j.min(h - j - 1)).max(0);
            let inset = if d > 0 {
                r - ((r * r - d * d) as f32).sqrt().round() as i32
            } else {
                0
            };
            for i in inset..w - inset {
                self.pixel(x + i, y + j, color, 255);
            }
        }
    }
    pub fn icon(&mut self, x: i32, y: i32, icon: Icon, color: u32) {
        for (i, &v) in icon.iter().enumerate() {
            self.pixel(x + i as i32 % 16, y + i as i32 / 16, color, v)
        }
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

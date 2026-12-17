//! Composite transitions off screen, so no client sees the intermediate clear
//! or the rows behind a popup. Only a quarter-resolution luminance map lives
//! across events. The temporary server pixmap is released after presentation.
use super::*;

const STEP: usize = 4;
const STRIP: usize = 32;

pub(super) struct Backdrop {
    cols: usize,
    gray: Vec<u8>,
}
impl Backdrop {
    // Read only our own rendered pixmap. Never sample other windows or the
    // desktop. Small bands bound the temporary readback, including on 4K.
    pub fn from_frame(c: &impl Connection, frame: u32, w: u16, h: u16) -> Result<Self> {
        let cols = (w as usize).div_ceil(STEP);
        let mut gray = Vec::with_capacity(cols * (h as usize).div_ceil(STEP));
        for y in (0..h as usize).step_by(STRIP) {
            let rows = (h as usize - y).min(STRIP);
            let strip = c
                .get_image(
                    ImageFormat::Z_PIXMAP,
                    frame,
                    0,
                    y as _,
                    w,
                    rows as _,
                    u32::MAX,
                )?
                .reply()?;
            anyhow::ensure!(
                strip.data.len() == rows * w as usize * 4,
                "Unexpected X11 pixel stride"
            );
            Self::reduce(&strip.data, w as usize, &mut gray);
        }
        Ok(Self { cols, gray })
    }
    fn reduce(bytes: &[u8], w: usize, out: &mut Vec<u8>) {
        let stride = w * 4;
        for band in bytes.chunks(stride * STEP) {
            for x in (0..w).step_by(STEP) {
                let n = STEP.min(w - x);
                let mut sum = 0u32;
                for line in band.chunks_exact(stride) {
                    for p in line[x * 4..(x + n) * 4].as_chunks::<4>().0 {
                        sum += p[0] as u32 + 5 * p[1] as u32 + 2 * p[2] as u32;
                    }
                }
                // Cool graphite veil with enough contrast to retain shapes.
                let samples = n * (band.len() / stride);
                out.push((11 + sum / (16 * samples as u32)) as u8);
            }
        }
    }
    fn axis(pos: usize, size: usize) -> (usize, usize, u32) {
        let shifted = pos.saturating_sub(STEP / 2);
        let i = shifted / STEP;
        (i, (i + 1).min(size - 1), (shifted % STEP) as u32)
    }
    fn line(&self, y: usize, pixels: &mut [u8]) {
        // Bilinear reconstruction smooths the edges of the box-filtered
        // samples without retaining a full-size, blurred copy of the window.
        let (a, b, fy) = Self::axis(y, self.gray.len() / self.cols);
        let top = &self.gray[a * self.cols..];
        let bottom = &self.gray[b * self.cols..];
        let vertical = |i: usize| top[i] as u32 * (4 - fy) + bottom[i] as u32 * fy;
        for (x, p) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (l, r, fx) = Self::axis(x, self.cols);
            let tone = ((vertical(l) * (4 - fx) + vertical(r) * fx + 8) >> 4) as u8;
            p.copy_from_slice(&[tone + 5, tone + 2, tone, 0]);
        }
    }
    pub fn paint(&self, c: &impl Connection, frame: u32, gc: u32, w: u16, h: u16) -> Result<()> {
        let stride = w as usize * 4;
        let batch = (120 * 1024 / stride).clamp(1, STRIP);
        let mut buf = vec![0; batch * stride];
        for y in (0..h as usize).step_by(batch) {
            let rows = batch.min(h as usize - y);
            let data = &mut buf[..rows * stride];
            for (offset, line) in data.chunks_exact_mut(stride).enumerate() {
                self.line(y + offset, line);
            }
            c.put_image(
                ImageFormat::Z_PIXMAP,
                frame,
                gc,
                w,
                rows as _,
                0,
                y as _,
                0,
                24,
                data,
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn veil_filters_color_and_smooths_partial_tiles() {
        for w in 1..13 {
            for h in 1..10 {
                let mut pixels = vec![0; w * h * 4];
                for row in pixels.chunks_exact_mut(w * 4) {
                    for p in row.iter_mut().skip(16) {
                        *p = 255
                    }
                }
                let mut gray = vec![];
                Backdrop::reduce(&pixels, w, &mut gray);
                let image = Backdrop {
                    cols: w.div_ceil(STEP),
                    gray,
                };
                let mut out = vec![0; w * 4];
                image.line(h - 1, &mut out);
                assert_eq!(&out[..4], &[16, 13, 11, 0]);
                if w >= 8 {
                    assert!(out[18] > 11 && out[18] < out[30]);
                }
            }
        }
    }
}

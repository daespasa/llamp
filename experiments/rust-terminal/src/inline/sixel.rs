//! DEC SIXEL. The first pass measures and validates before allocating, then
//! repeats the same bounded instructions into the final bitmap. The work
//! limit applies even to invisible or overlapping runs.
use anyhow::{Context, Result, bail, ensure};
use image::{Rgba, RgbaImage};
const MAX: u32 = 4096;
const PIXELS: u32 = 4_000_000;
const WORK: u32 = 10_000_000;

fn number(data: &mut &[u8]) -> Result<u32> {
    let mut result = 0;
    let mut n = 0;
    while let Some(&v @ b'0'..=b'9') = data.first() {
        ensure!(n < 6, "Número SIXEL excesivo");
        *data = &data[1..];
        result = result * 10 + u32::from(v - b'0');
        n += 1
    }
    ensure!(n > 0, "Falta un parámetro SIXEL");
    Ok(result)
}
fn args(data: &mut &[u8]) -> Result<([u32; 5], usize)> {
    let mut values = [0; 5];
    let mut len = 0;
    loop {
        ensure!(len < 5, "Demasiados parámetros SIXEL");
        values[len] = number(data)?;
        len += 1;
        if data.first() != Some(&b';') {
            break;
        }
        *data = &data[1..]
    }
    Ok((values, len))
}
fn color([_, kind, a, b, c]: [u32; 5]) -> Result<Rgba<u8>> {
    ensure!(b <= 100 && c <= 100, "Color SIXEL inválido");
    let rgba = match kind {
        2 if a <= 100 => [a, b, c].map(|v| ((v * 255 + 50) / 100) as u8),
        1 if a <= 360 => {
            // DEC HLS uses blue as zero degrees.
            let h = ((a + 240) % 360) as f32 / 60.;
            let l = b as f32 / 100.;
            let s = c as f32 / 100.;
            let chroma = (1. - (2. * l - 1.).abs()) * s;
            let x = chroma * (1. - (h % 2. - 1.).abs());
            let m = l - chroma / 2.;
            let rgb = match h as usize {
                0 => [chroma, x, 0.],
                1 => [x, chroma, 0.],
                2 => [0., chroma, x],
                3 => [0., x, chroma],
                4 => [x, 0., chroma],
                _ => [chroma, 0., x],
            };
            rgb.map(|v| ((v + m) * 255.).round() as u8)
        }
        _ => bail!("Sistema de color SIXEL no admitido"),
    };
    Ok(Rgba([rgba[0], rgba[1], rgba[2], 255]))
}
fn pass(mut data: &[u8], mut pixels: Option<&mut RgbaImage>) -> Result<(u32, u32)> {
    let mut colors = [Rgba([235, 235, 235, 255]); 256];
    for (i, c) in colors.iter_mut().enumerate().take(16) {
        let [_, r, g, b] =
            crate::raster::rgb(alacritty_terminal::vte::ansi::Color::Indexed(i as u8))
                .to_be_bytes();
        *c = Rgba([r, g, b, 255]);
    }
    let (mut col, mut y, mut index) = (0u32, 0u32, 7usize);
    let (mut w, mut h, mut work) = (0u32, 0u32, 0u32);
    let (mut declared_w, mut declared_h) = (0u32, 0u32);
    while let Some((&ch, rest)) = data.split_first() {
        data = rest;
        let (count, value) = match ch {
            b'"' => {
                let ([_, _, dx, dy, _], n) = args(&mut data)?;
                if n >= 4 {
                    ensure!(dx <= MAX && dy <= MAX, "Lienzo SIXEL excesivo");
                    declared_w = dx;
                    declared_h = dy
                }
                continue;
            }
            b'#' => {
                let (v, n) = args(&mut data)?;
                index = v[0] as usize;
                ensure!(index < 256, "Color SIXEL fuera de rango");
                if n == 5 {
                    colors[index] = color(v)?;
                } else {
                    ensure!(n == 1, "Color SIXEL incompleto")
                }
                continue;
            }
            b'$' => {
                col = 0;
                continue;
            }
            b'-' => {
                y += 6;
                col = 0;
                continue;
            }
            b'!' => {
                let count = number(&mut data)?;
                let (&b, t) = data.split_first().context("Repetición SIXEL incompleta")?;
                data = t;
                (count, b)
            }
            0..=32 => continue,
            b'?'..=b'~' => (1, ch),
            _ => bail!("Instrucción SIXEL no admitida"),
        };
        ensure!(
            (b'?'..=b'~').contains(&value) && count > 0 && col + count <= MAX && y < MAX,
            "Tamaño SIXEL excesivo"
        );
        work += count;
        ensure!(work <= WORK, "Demasiadas operaciones SIXEL");
        let bits = value - b'?';
        w = w.max(col + count);
        h = h.max(y + 6);
        if let Some(buf) = pixels.as_deref_mut() {
            for dy in 0..6 {
                if bits & (1 << dy) != 0 && y + dy < buf.height() {
                    for x in col..col + count {
                        buf.put_pixel(x, y + dy, colors[index]);
                    }
                }
            }
        }
        col += count
    }
    ensure!(w > 0 && h > 0, "SIXEL vacío");
    w = w.max(declared_w);
    h = if declared_h > 0 && declared_h + 5 >= h {
        declared_h
    } else {
        h
    };
    ensure!(h <= MAX && w * h <= PIXELS, "Imagen SIXEL demasiado grande");
    Ok((w, h))
}
pub(super) fn decode(bytes: &[u8]) -> Result<RgbaImage> {
    let (w, h) = pass(bytes, None)?;
    let mut image = RgbaImage::new(w, h);
    pass(bytes, Some(&mut image))?;
    Ok(image)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn raster_repeat_color_overpaint_and_carriage_return() {
        let buf = decode(b"\"1;1;7;10#1;2;100;0;0!7~$#2;2;0;100;0@-#3;1;0;50;100!7~").unwrap();
        assert_eq!(buf.dimensions(), (7, 10));
        assert_eq!(buf.get_pixel(0, 0).0, [0, 255, 0, 255]);
        assert_eq!(buf.get_pixel(0, 1).0, [255, 0, 0, 255]);
        assert_eq!(buf.get_pixel(6, 9).0, [0, 0, 255, 255]);
    }
    #[test]
    fn malformed_streams_do_not_expand() {
        for raw in [
            "#512~",
            "!999999~",
            "!123456789?",
            "\"1;1;4096;4096~",
            "#1;2;2~",
            "!1",
            "#3;1;400;2;3@",
            "!50000!",
        ] {
            assert!(decode(raw.as_bytes()).is_err(), "{raw}");
        }
    }
}

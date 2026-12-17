//! Draw quota rings directly at the two UI sizes, without parsing or scaling SVG.
use pyo3::{prelude::*, types::PyBytes};
use std::f32::consts::TAU;

fn raster(compact: bool, color: u32, remaining: Option<f32>) -> Vec<u8> {
    let side = if compact { 19 } else { 32 };
    let scale = side as f32 / 32.0;
    let left = remaining.unwrap_or(0.0).clamp(0.0, 100.0);
    let sweep = TAU * left / 100.0;
    let stroke = if left < 15.0 { 0xff9178 } else { color };
    let mut pixels = vec![0; side * side * 4];
    for (i, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (i % side) as f32 + 0.5 - side as f32 / 2.0;
        let y = (i / side) as f32 + 0.5 - side as f32 / 2.0;
        let distance = (x.hypot(y) - 12.0 * scale).abs();
        let coverage = (1.5 * scale + 0.5 - distance).clamp(0.0, 1.0);
        if coverage == 0.0 {
            continue;
        }
        let angle = x.atan2(-y).rem_euclid(TAU);
        let rgb = if angle < sweep { stroke } else { 0x39404d };
        pixel[..3].copy_from_slice(&rgb.to_be_bytes()[1..]);
        pixel[3] = (coverage * 255.0).round() as u8;
    }
    pixels
}

#[pyfunction]
#[pyo3(signature = (compact, color, remaining))]
pub fn quota_ring(
    py: Python<'_>,
    compact: bool,
    color: u32,
    remaining: Option<f32>,
) -> Bound<'_, PyBytes> {
    PyBytes::new(py, &raster(compact, color, remaining))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rings_use_account_color_clockwise_and_warn_only_below_15_percent() {
        let ring = |value| raster(false, 0x75dfbf, value);
        let at = |image: &[u8], x: usize, y: usize| {
            let start: usize = (y * 32 + x) * 4;
            image[start..start + 3].to_vec()
        };
        assert_eq!(ring(None), ring(Some(0.0)));
        assert_eq!(ring(Some(120.0)), ring(Some(100.0)));
        assert_eq!(at(&ring(Some(14.9)), 16, 4), [0xff, 0x91, 0x78]);
        assert_eq!(at(&ring(Some(15.0)), 16, 4), [0x75, 0xdf, 0xbf]);
        assert_eq!(at(&ring(Some(50.0)), 4, 16), [0x39, 0x40, 0x4d]);
        assert_eq!(at(&ring(Some(50.0)), 27, 16), [0x75, 0xdf, 0xbf]);
        assert_eq!(raster(true, 0, None).len(), 19 * 19 * 4);
    }
}

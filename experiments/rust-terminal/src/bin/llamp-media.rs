//! Single-use SVG, ICO and TIFF rasterizer. Only stdin is accepted, with no resources from
//! the filesystem, network or embedded subdocuments. The caller limits memory,
//! CPU, encoded output and wall time separately from the interactive terminal.
use anyhow::{Context, Result, ensure};
use resvg::{tiny_skia, usvg};
use std::io::{Read, Write};

const MAX_SVG: u64 = 2 * 1024 * 1024;
const MAX_SIDE: f32 = 1600.0;

fn render(svg: &str) -> Result<tiny_skia::Pixmap> {
    ensure!(svg.len() <= MAX_SVG as usize, "SVG de más de 2 MiB");
    let mut options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        font_family: "Inter".into(),
        ..Default::default()
    };
    let fonts = options.fontdb_mut();
    fonts.load_font_data(include_bytes!("../../../../public/assets/fonts/Inter.ttf").to_vec());
    fonts.set_sans_serif_family("Inter");
    let tree = usvg::Tree::from_str(svg, &options)?;
    let size = tree.size();
    let side = size.width().max(size.height());
    let scale = (MAX_SIDE / side).min(1.0);
    ensure!(scale.is_finite() && scale > 0.0, "Dimensiones no admitidas");
    let w = (size.width() * scale).round().max(1.0) as u32;
    let h = (size.height() * scale).round().max(1.0) as u32;
    let mut pixels = tiny_skia::Pixmap::new(w, h).context("Dimensiones no admitidas")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixels.as_mut(),
    );
    Ok(pixels)
}
#[path = "../pixels.rs"]
mod pixels;
// Multi-resolution ICOs can contain RGB as well as RGBA PNGs. The generic
// ICO decoder accepts only RGBA PNGs. Prefer the largest valid PNG entry
// and let the existing decoder handle legacy DIB icons.
fn icon_png(bytes: &[u8]) -> Option<&[u8]> {
    if !bytes.starts_with(b"\0\0\x01\0") {
        return None;
    }
    let count = u16::from_le_bytes(bytes.get(4..6)?.try_into().ok()?) as usize;
    let end = 6 + count * 16;
    let size = |n: u8| if n == 0 { 256u32 } else { n as u32 };
    bytes
        .get(6..end)?
        .as_chunks::<16>()
        .0
        .iter()
        .filter_map(|entry| {
            let len = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
            let begin = u32::from_le_bytes(entry[12..].try_into().ok()?) as usize;
            if begin < end {
                return None;
            }
            let data = bytes.get(begin..begin.checked_add(len)?)?;
            let w = size(entry[0]);
            let h = size(entry[1]);
            if !data.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
                || data.get(16..20)? != w.to_be_bytes()
                || data.get(20..24)? != h.to_be_bytes()
            {
                return None;
            }
            Some((w * h, data))
        })
        .max_by_key(|e| e.0)
        .map(|p| p.1)
}

fn svg_image(input: &[u8]) -> Result<image::RgbaImage> {
    let p = render(std::str::from_utf8(input)?)?;
    let (w, h) = (p.width(), p.height());
    let mut data = p.take();
    for [r, g, b, a] in data.as_chunks_mut::<4>().0 {
        if *a != 0 && *a != 255 {
            let alpha = u16::from(*a);
            for c in [r, g, b] {
                *c = ((u16::from(*c) * 255 + alpha / 2) / alpha) as u8;
            }
        }
    }
    image::RgbaImage::from_raw(w, h, data).context("Imagen SVG no válida")
}
fn main() -> Result<()> {
    let ext = std::env::args()
        .nth(1)
        .context("Falta el formato de imagen")?;
    let cap = if ext == "svg" {
        MAX_SVG
    } else {
        pixels::IMAGE_BYTES as u64
    };
    let mut input = Vec::new();
    std::io::stdin()
        .lock()
        .take(cap + 1)
        .read_to_end(&mut input)?;
    ensure!(input.len() as u64 <= cap, "Imagen demasiado grande");
    let image = match ext.as_str() {
        "svg" => svg_image(&input)?,
        "tiff" | "tif" => pixels::decode(&input, 2048)?,
        "ico" => pixels::decode(icon_png(&input).unwrap_or(&input), 2048)?,
        _ => anyhow::bail!("Formato de imagen no válido"),
    };
    let mut out = std::io::stdout().lock();
    out.write_all(image.as_raw())?;
    out.write_all(&image.width().to_le_bytes())?;
    out.write_all(&image.height().to_le_bytes())?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_bad_icon_offsets_and_dimensions() {
        let mut bytes=b"\x00\x00\x01\x00\x01\x00\x10\x10\0\0\x01\0\x20\0\x18\0\0\0\x16\0\0\0\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x10\0\0\0\x10".to_vec();
        assert_eq!(icon_png(&bytes), Some(&bytes[22..]));
        for i in 0..bytes.len() {
            assert!(icon_png(&bytes[..i]).is_none());
        }
        bytes[6] = 0;
        assert!(icon_png(&bytes).is_none());
        bytes[6] = 16;
        bytes[18..22].fill(255);
        assert!(icon_png(&bytes).is_none());
    }

    #[test]
    fn fits_dimensions_and_preserves_alpha() {
        let p = render(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100000" height="5000"><rect width="100000" height="5000" fill="red" opacity="0.5"/></svg>"#).unwrap();
        assert_eq!((p.width(), p.height()), (1600, 80));
        assert!(p.pixel(10, 10).unwrap().alpha().abs_diff(128) <= 1);
    }
    #[test]
    fn never_resolves_external_or_embedded_images() {
        let path = tempfile::Builder::new().suffix(".svg").tempfile().unwrap();
        std::fs::write(path.path(),r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="red"/></svg>"#).unwrap();
        for src in [
            path.path().to_str().unwrap(),
            "data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20width='8'%20height='8'%3E%3Crect%20width='8'%20height='8'/%3E%3C/svg%3E",
        ] {
            let pix = render(&format!(r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="8" height="8"><image width="8" height="8" xlink:href="{src}"/></svg>"#)).unwrap();
            assert!(pix.data().iter().all(|v| *v == 0));
        }
    }
    #[test]
    fn output_is_straight_rgba() {
        let p=svg_image(br#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"><rect width="1" height="1" fill="red" opacity=".5"/></svg>"#).unwrap();
        let [r, g, b, a] = p.get_pixel(0, 0).0;
        assert_eq!([r, g, b], [255, 0, 0]);
        assert!(a.abs_diff(128) <= 1);
    }
    #[test]
    fn invalid_documents_fail_closed() {
        assert!(render("<html/>").is_err());
        assert!(render(&" ".repeat(MAX_SVG as usize + 1)).is_err());
    }
}

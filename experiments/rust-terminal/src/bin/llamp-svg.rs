//! Single-use SVG rasterizer. Only stdin is accepted, with no resources from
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
fn main() -> Result<()> {
    let mut input = String::new();
    std::io::stdin()
        .lock()
        .take(MAX_SVG + 1)
        .read_to_string(&mut input)?;
    let png = render(&input)?.encode_png()?;
    std::io::stdout().lock().write_all(&png)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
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
    fn invalid_documents_fail_closed() {
        assert!(render("<html/>").is_err());
        assert!(render(&" ".repeat(MAX_SVG as usize + 1)).is_err());
    }
}

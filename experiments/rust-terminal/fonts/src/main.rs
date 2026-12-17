//! Render one bounded batch of missing glyphs using installed system fonts.
//! No window, display server, network or long-lived font database is required.
use anyhow::{Result, ensure};
use pangocairo::{
    cairo::{Context, Format, ImageSurface},
    functions, pango,
};
use std::io::{Read, Write};

fn tile(s: &str, w: u16, h: u16) -> Result<ImageSurface> {
    ensure!(
        (1..=64).contains(&w)
            && (1..=64).contains(&h)
            && !s.is_empty()
            && s.len() <= 96
            && !s.chars().any(|c| c.is_control()),
        "invalid glyph request"
    );
    let surface = ImageSurface::create(Format::ARgb32, w.into(), h.into())?;
    let ctx = Context::new(&surface)?;
    let layout = functions::create_layout(&ctx);
    let mut font = pango::FontDescription::from_string("sans");
    font.set_absolute_size(f64::from(h) * 0.84 * f64::from(pango::SCALE));
    layout.set_font_description(Some(&font));
    layout.set_text(s);
    let (ink, _) = layout.pixel_extents();
    let (w, h) = (f64::from(w), f64::from(h));
    let scale = ((w - 1.0).max(1.0) / f64::from(ink.width().max(1)))
        .min((h - 1.0).max(1.0) / f64::from(ink.height().max(1)))
        .min(1.0);
    ctx.scale(scale, scale);
    ctx.move_to(
        ((w / scale - f64::from(ink.width())) / 2.0).round() - f64::from(ink.x()),
        ((h / scale - f64::from(ink.height())) / 2.0).round() - f64::from(ink.y()),
    );
    ctx.set_source_rgb(1., 1., 1.);
    functions::show_layout(&ctx, &layout);
    ctx.status()?;
    Ok(surface)
}
fn main() -> Result<()> {
    let cells: Vec<(String, u16, u16)> =
        serde_json::from_reader(std::io::stdin().lock().take(65536))?;
    ensure!(cells.len() <= 256, "oversized batch");
    let mut writer = std::io::stdout().lock();
    for (s, w, h) in cells {
        let mut pixels = tile(&s, w, h)?;
        writer.write_all(&pixels.data()?)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rasterizes_without_display() {
        for s in ["a\u{301}", "漢", "⚡", "🚀"] {
            let mut p = tile(s, 20, 20).unwrap();
            let data = p.data().unwrap();
            assert_eq!(data.len(), 1600);
            assert!(data.iter().any(|&v| v > 0), "{s}");
        }
    }
    #[test]
    fn reject_invalid_dimensions_and_input() {
        assert!(tile("a", 0, 20).is_err());
        assert!(tile("a", 20, 65).is_err());
        assert!(tile("\0", 12, 20).is_err());
        assert!(tile(&"a".repeat(98), 20, 20).is_err());
    }
}

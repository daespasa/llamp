//! Decode raster input only after bounding the source and pixel dimensions.
use anyhow::{Context, Result, ensure};
use image::{ImageReader, Limits, RgbaImage};
use std::io::Cursor;
pub const IMAGE_BYTES: usize = 12 * 1024 * 1024;
pub fn decode(bytes: &[u8], side: u32) -> Result<RgbaImage> {
    ensure!(bytes.len() <= IMAGE_BYTES, "Imagen de más de 12 MiB");
    let inspect = || ImageReader::new(Cursor::new(bytes)).with_guessed_format();
    let (w, h) = inspect()?
        .into_dimensions()
        .context("No se reconoce la imagen")?;
    ensure!(
        w > 0 && h > 0 && w <= 16384 && h <= 16384 && u64::from(w) * u64::from(h) <= 24_000_000,
        "Dimensiones no admitidas"
    );
    let mut limits = Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(128 * 1024 * 1024);
    let mut reader = inspect()?;
    reader.limits(limits);
    let image = reader.decode().context("No se pudo leer la imagen")?;
    if w.max(h) > side {
        Ok(image.thumbnail(side, side).into_rgba8())
    } else {
        Ok(image.into_rgba8())
    }
}

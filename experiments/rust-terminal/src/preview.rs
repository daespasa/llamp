//! Bounded local reads for the desktop tree, file picker and clipboard.
use anyhow::{Context, Result, bail, ensure};
use image::{ImageReader, Limits, RgbaImage};
use std::io::{Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
pub const IMAGE_BYTES: usize = 12 * 1024 * 1024;
#[derive(Clone, Debug)]
pub struct Source {
    pub root: PathBuf,
    pub parts: Vec<String>,
}
impl Source {
    pub fn file(path: &Path) -> Result<Self> {
        ensure!(path.is_absolute(), "Selecciona una ruta absoluta");
        let parent = path.parent().context("Ruta no válida")?;
        let name = path
            .file_name()
            .and_then(|v| v.to_str())
            .context("Nombre no válido")?;
        Ok(Self {
            root: parent.to_path_buf(),
            parts: vec![name.to_string()],
        })
    }
    pub fn path(&self) -> PathBuf {
        self.root.join(self.parts.iter().collect::<PathBuf>())
    }
    pub fn read(&self) -> Result<Vec<u8>> {
        termy_quota::files::preview(&self.root, &self.parts).map_err(anyhow::Error::msg)
    }
}
pub enum Content {
    Text(Text),
    Picture {
        image: std::sync::Arc<RgbaImage>,
        page: u32,
        pages: u32,
    },
}
pub struct Text {
    pub raw: String,
    offsets: Vec<u32>,
    pub lines: usize,
    pub ext: String,
}
impl Text {
    pub fn new(raw: String, ext: String) -> Self {
        let mut offsets = vec![0];
        let mut lines = 1;
        for (i, c) in raw.bytes().enumerate() {
            if c == b'\n' && i + 1 < raw.len() {
                if lines % 64 == 0 {
                    offsets.push((i + 1) as u32);
                }
                lines += 1;
            }
        }
        Self {
            raw,
            offsets,
            lines,
            ext,
        }
    }
    pub fn rows(&self, index: usize) -> impl Iterator<Item = &str> {
        let at = self
            .offsets
            .get(index / 64)
            .map_or(self.raw.len(), |i| *i as usize);
        self.raw[at..].lines().skip(index % 64)
    }
    pub fn markdown(&self) -> bool {
        matches!(self.ext.as_str(), "md" | "markdown" | "mdx")
    }
}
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
pub fn decode(bytes: &[u8], side: u32) -> Result<RgbaImage> {
    ensure!(bytes.len() <= IMAGE_BYTES, "Imagen de más de 12 MiB");
    let bytes = icon_png(bytes).unwrap_or(bytes);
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
fn poppler(name: &str, args: &[&str], input: &[u8], cap: u64) -> Result<Vec<u8>> {
    let mut cmd = Command::new(Path::new("/usr/bin").join(name));
    cmd.args(args).arg("-").env("LC_ALL", "C");
    convert(cmd, input, cap, "PDF (poppler-utils)")
}
fn svg(input: &[u8]) -> Result<RgbaImage> {
    let mut cmd = Command::new(std::env::current_exe()?.with_file_name("llamp-svg"));
    cmd.env_clear();
    decode(&convert(cmd, input, IMAGE_BYTES as u64, "SVG")?, 1600)
}
fn convert(mut cmd: Command, input: &[u8], cap: u64, format: &str) -> Result<Vec<u8>> {
    use std::os::unix::process::CommandExt;
    // Anonymous files avoid blocking pipe writers, and paths never become options.
    let mut data = tempfile::tempfile()?;
    data.write_all(input)?;
    data.rewind()?;
    let mut output = tempfile::tempfile()?;
    cmd.stdin(Stdio::from(data))
        .stdout(Stdio::from(output.try_clone()?))
        .stderr(Stdio::null());
    // SAFETY: the post-fork callback calls only setrlimit and reads errno.
    unsafe {
        cmd.pre_exec(move || {
            for (resource, size) in [
                (libc::RLIMIT_CPU, 10),
                (libc::RLIMIT_FSIZE, cap),
                (libc::RLIMIT_AS, 384 * 1024 * 1024),
            ] {
                let limit = libc::rlimit {
                    rlim_cur: size,
                    rlim_max: size,
                };
                if libc::setrlimit(resource, &limit) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    let mut child = cmd
        .spawn()
        .with_context(|| format!("No se ha encontrado el visor {format}"))?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "No se pudo leer el {format}");
            break;
        }
        if start.elapsed() > Duration::from_secs(12) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("El {format} superó el tiempo de lectura");
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    output.rewind()?;
    let mut bytes = Vec::new();
    output.take(cap).read_to_end(&mut bytes)?;
    Ok(bytes)
}
pub fn open(source: &Source, page: u32) -> Result<Content> {
    let bytes = source.read()?;
    let path = source.path();
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "svg" => Ok(Content::Picture {
            image: svg(&bytes)?.into(),
            page: 1,
            pages: 0,
        }),
        "png" | "gif" | "webp" | "jpeg" | "jpg" | "bmp" | "tiff" | "tif" | "ico" => {
            Ok(Content::Picture {
                image: decode(&bytes, 2048)?.into(),
                page: 1,
                pages: 0,
            })
        }
        "pdf" => {
            let info = poppler("pdfinfo", &[], &bytes, 256 * 1024)?;
            let pages = String::from_utf8_lossy(&info)
                .lines()
                .find_map(|line| line.strip_prefix("Pages:")?.trim().parse::<u32>().ok())
                .context("PDF no válido")?;
            ensure!((1..=pages).contains(&page), "Página no disponible");
            let n = page.to_string();
            let png = poppler(
                "pdftoppm",
                &[
                    "-singlefile",
                    "-f",
                    &n,
                    "-l",
                    &n,
                    "-scale-to",
                    "1280",
                    "-png",
                ],
                &bytes,
                IMAGE_BYTES as u64,
            )?;
            Ok(Content::Picture {
                image: decode(&png, 1280)?.into(),
                page,
                pages,
            })
        }
        _ => {
            ensure!(
                !bytes.contains(&0),
                "No se puede previsualizar este archivo binario"
            );
            let mut raw = String::from_utf8(bytes).context("El visor requiere texto UTF-8")?;
            if raw.starts_with('\u{feff}') {
                raw.drain(..3);
            }
            Ok(Content::Text(Text::new(raw, ext)))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn text_index_scales_with_pages_not_lines() {
        let text = Text::new(
            (0..40000).map(|i| format!("línea {i}\r\n")).collect(),
            "md".into(),
        );
        assert_eq!(text.lines, 40000);
        assert!(text.offsets.len() < 630);
        assert_eq!(text.rows(39998).next(), Some("línea 39998"));
        assert_eq!(text.rows(40000).next(), None);
    }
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
    fn rejects_binary_and_unrecognized_images() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("bad.ini");
        std::fs::write(&file, b"\x00not text").unwrap();
        assert!(open(&Source::file(&file).unwrap(), 1).is_err());
        assert!(decode(b"not an image", 128).is_err());
    }
}

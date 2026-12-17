//! Bounded local reads for the desktop tree, file picker and clipboard.
pub use crate::pixels::{IMAGE_BYTES, decode};
use anyhow::{Context, Result, bail, ensure};
use image::RgbaImage;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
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
    /// Compute the byte position of a slice returned by rows(), including
    /// any original line terminators stripped by str::lines.
    pub fn byte_offset(&self, part: &str) -> usize {
        let start = part.as_ptr().addr() - self.raw.as_ptr().addr();
        debug_assert!(start + part.len() <= self.raw.len());
        start
    }
    pub fn markdown(&self) -> bool {
        matches!(self.ext.as_str(), "md" | "markdown" | "mdx")
    }
}
fn poppler(name: &str, args: &[&str], input: &[u8], cap: u64) -> Result<Vec<u8>> {
    let mut cmd = Command::new(Path::new("/usr/bin").join(name));
    cmd.args(args).arg("-").env("LC_ALL", "C");
    convert(cmd, input, cap, "PDF (poppler-utils)")
}
fn picture(input: &[u8], ext: &str) -> Result<RgbaImage> {
    let mut cmd = Command::new(std::env::current_exe()?.with_file_name("llamp-media"));
    cmd.env_clear().arg(ext);
    const MAX: u64 = 2048 * 2048 * 4 + 8;
    from_frame(convert(cmd, input, MAX, ext)?)
}
fn from_frame(mut frame: Vec<u8>) -> Result<RgbaImage> {
    // Dimensions follow the pixels so the same allocation becomes the image.
    let n = frame
        .len()
        .checked_sub(8)
        .context("Faltan datos de imagen")?;
    let w = u32::from_le_bytes(frame[n..n + 4].try_into().unwrap());
    let h = u32::from_le_bytes(frame[n + 4..].try_into().unwrap());
    ensure!(
        (1..=2048).contains(&w) && (1..=2048).contains(&h) && (w * h * 4) as usize == n,
        "Formato de imagen inválido"
    );
    frame.truncate(n);
    RgbaImage::from_raw(w, h, frame).context("Imagen no válida")
}
pub(crate) fn convert(mut cmd: Command, input: &[u8], cap: u64, format: &str) -> Result<Vec<u8>> {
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
    let len = output.metadata()?.len();
    ensure!(len <= cap, "Resultado demasiado grande");
    let mut bytes = vec![0; len as usize];
    output.read_exact(&mut bytes)?;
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
        "svg" | "tiff" | "tif" | "ico" => Ok(Content::Picture {
            image: picture(&bytes, &ext)?.into(),
            page: 1,
            pages: 0,
        }),
        "png" | "gif" | "webp" | "jpeg" | "jpg" | "bmp" => Ok(Content::Picture {
            image: decode(&bytes, 2048)?.into(),
            page: 1,
            pages: 0,
        }),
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
    fn rejects_malformed_and_oversized_frames() {
        for bytes in [
            vec![0; 3],
            vec![255; 8],
            vec![0; 8],
            vec![1, 0, 0, 0, 1, 0, 0, 0],
        ] {
            assert!(from_frame(bytes).is_err());
        }
        let frame = from_frame(vec![10, 20, 30, 40, 1, 0, 0, 0, 1, 0, 0, 0]).unwrap();
        assert_eq!(frame.get_pixel(0, 0).0, [10, 20, 30, 40]);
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

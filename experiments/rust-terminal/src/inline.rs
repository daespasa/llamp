//! Inline pictures in a PTY. Keep the VT parser on the fast path for text
//! and all unrelated control strings, including OSC titles and shell marks.
//! Only inline image payloads are interpreted. No file transfer or path reads.
mod sixel;
use super::*;
use alacritty_terminal::index::Column;
use alacritty_terminal::term::cell::{Cell, Hyperlink};
use anyhow::{Context, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::RgbaImage;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
const OSC: &[u8] = b"\x1b]1337;File=";
const MAX_STREAM: usize = 16 * 1024 * 1024 + 4096;
const MAX_CACHE: usize = 4 * 1024 * 1024;
static SERIAL: AtomicU64 = AtomicU64::new(1);

#[derive(Default, Copy, Clone, PartialEq, Eq)]
enum Phase {
    #[default]
    Plain,
    Prefix,
    File,
    Sixel,
}
#[derive(Default)]
pub struct Scanner {
    phase: Phase,
    buf: Vec<u8>,
    escaped: bool,
    overflow: bool,
}
pub enum Part<'a> {
    Text(&'a [u8]),
    Image(Picture),
}
impl Scanner {
    pub fn feed(&mut self, mut data: &[u8], mut emit: impl FnMut(Part<'_>)) {
        while !data.is_empty() {
            if self.phase == Phase::Plain {
                let mut n = 0;
                while n < data.len() {
                    let Some(delta) = data[n..].iter().position(|&b| b == 27) else {
                        n = data.len();
                        break;
                    };
                    n += delta;
                    if matches!(data.get(n + 1), None | Some(b']' | b'P')) {
                        break;
                    }
                    n += 1;
                }
                if n > 0 {
                    emit(Part::Text(&data[..n]));
                    data = &data[n..];
                }
                if data.is_empty() {
                    return;
                }
                self.phase = Phase::Prefix;
                self.buf.push(27);
                data = &data[1..];
                continue;
            }
            let byte = data[0];
            data = &data[1..];
            if self.phase == Phase::Prefix {
                self.buf.push(byte);
                if OSC.starts_with(&self.buf) {
                    if self.buf.len() == OSC.len() {
                        self.phase = Phase::File;
                        self.buf.clear();
                    }
                    continue;
                }
                if self.buf.starts_with(b"\x1bP") && self.buf.len() <= 40 {
                    if byte == b'q' {
                        self.phase = Phase::Sixel;
                        self.buf.clear();
                        continue;
                    }
                    if self.buf.len() == 2 || matches!(byte, b'0'..=b'9' | b';') {
                        continue;
                    }
                }
                // Do not swallow a new sequence immediately following ESC.
                if byte == 27 {
                    self.buf.pop();
                    emit(Part::Text(&self.buf));
                    self.buf.clear();
                    self.buf.push(27)
                } else {
                    emit(Part::Text(&self.buf));
                    self.phase = Phase::Plain;
                    self.buf.clear()
                }
                continue;
            }
            if byte == 7 && self.phase == Phase::File
                || self.escaped && byte == b'\\'
                || byte == 0x9c
                || matches!(byte, 24 | 26)
            {
                if self.escaped {
                    self.buf.pop();
                }
                if !self.overflow && !matches!(byte, 24 | 26) {
                    let pic = if self.phase == Phase::File {
                        iterm(&self.buf)
                    } else {
                        sixel::decode(&self.buf).ok().map(Picture::new)
                    };
                    if let Some(pic) = pic {
                        emit(Part::Image(pic))
                    }
                }
                *self = Self::default();
                continue;
            }
            if self.escaped {
                // ESC followed by a new command cancels an unterminated body.
                *self = Self::default();
                self.phase = Phase::Prefix;
                self.buf.push(27);
                if matches!(byte, b']' | b'P') {
                    self.buf.push(byte)
                } else {
                    self.buf.push(byte);
                    emit(Part::Text(&self.buf));
                    self.buf.clear();
                    self.phase = Phase::Plain
                }
                continue;
            }
            self.escaped = byte == 27;
            if self.buf.len() >= MAX_STREAM {
                self.buf = vec![];
                self.overflow = true
            }
            if !self.overflow {
                self.buf.push(byte)
            }
        }
    }
}

#[derive(Copy, Clone)]
enum Measure {
    Cells(u32),
    Pixels(u32),
    Percent(u32),
}
impl Measure {
    fn parse(s: &str) -> Option<Self> {
        let measure = if let Some(px) = s.strip_suffix("px") {
            Self::Pixels(px.parse().ok()?)
        } else if let Some(pct) = s.strip_suffix('%') {
            Self::Percent(pct.parse().ok()?)
        } else {
            Self::Cells(s.parse().ok()?)
        };
        Some(measure)
    }
    fn value(self, dimension: u32, cell: u32) -> u32 {
        match self {
            Self::Cells(n) => n.saturating_mul(cell),
            Self::Pixels(n) => n,
            Self::Percent(n) => n.saturating_mul(dimension) / 100,
        }
        .clamp(1, dimension)
    }
}
pub struct Picture {
    image: RgbaImage,
    w: Option<Measure>,
    h: Option<Measure>,
    preserve: bool,
}
impl Picture {
    fn new(image: RgbaImage) -> Self {
        Self {
            image,
            w: None,
            h: None,
            preserve: true,
        }
    }
    fn size(&self, cols: u32, rows: u32, (cw, ch): (u32, u32)) -> (u32, u32) {
        let max_x = (cols * cw).clamp(1, 1536);
        let max_y = (rows.saturating_sub(2).max(1) * ch).clamp(1, 1024);
        let x = self.w.map_or(max_x, |v| v.value(max_x, cw));
        let y = self.h.map_or(max_y, |v| v.value(max_y, ch));
        if !self.preserve && self.w.is_some() && self.h.is_some() {
            return (x, y);
        }
        let (w, h) = self.image.dimensions();
        let mut scale = (x as f32 / w as f32).min(y as f32 / h as f32);
        if self.w.is_none() && self.h.is_none() {
            scale = scale.min(1.)
        }
        (
            ((w as f32 * scale).round() as u32).max(1),
            ((h as f32 * scale).round() as u32).max(1),
        )
    }
}
fn iterm(data: &[u8]) -> Option<Picture> {
    let end = data.iter().take(4096).position(|&b| b == b':')?;
    let fields = std::str::from_utf8(&data[..end]).ok()?;
    let (mut inline, mut preserve, mut width, mut height, mut size) =
        (false, true, None, None, None);
    for field in fields.split(';') {
        if let Some((k, v)) = field.split_once('=') {
            match k {
                "inline" => inline = v == "1",
                "width" => width = Measure::parse(v),
                "height" => height = Measure::parse(v),
                "preserveAspectRatio" => preserve = v != "0",
                "size" => size = Some(v.parse::<usize>().ok()?),
                _ => {}
            }
        }
    }
    if !inline || size.is_some_and(|n| n > preview::IMAGE_BYTES) {
        return None;
    }
    let bytes = STANDARD.decode(&data[end + 1..]).ok()?;
    if size.is_some_and(|n| n != bytes.len()) {
        return None;
    }
    let image = preview::decode(&bytes, 1536).ok()?;
    Some(Picture {
        image,
        w: width,
        h: height,
        preserve,
    })
}

// Compress each visible cell row separately. Looking at the middle of an old
// picture in scrollback never expands the rest of the picture.
#[derive(Clone)]
pub struct Band {
    width: usize,
    data: Arc<[u8]>,
}
impl Band {
    pub fn draw(&self, dst: &mut [u8], (cw, ch): (usize, usize)) {
        let rgba = crate::codec::unpack(&self.data);
        let source_h = rgba.len() / 4 / self.width;
        let width = dst.len() / 4 / ch;
        let n = (self.width * cw).div_ceil(10).min(width);
        for y in 0..ch {
            let sy = y * 20 / ch;
            if sy >= source_h {
                break;
            }
            for x in 0..n {
                let sx = x * 10 / cw;
                let at = (sy * self.width + sx) * 4;
                let color = &rgba[at..at + 4];
                let alpha = u32::from(color[3]);
                let pos = 4 * (y * width + x);
                for i in 0..3 {
                    dst[pos + i] = ((u32::from(color[2 - i]) * alpha
                        + u32::from(dst[pos + i]) * (255 - alpha))
                        / 255) as u8;
                }
            }
        }
    }
}
pub struct Prepared {
    id: u64,
    bands: Vec<Band>,
    bytes: usize,
}
impl Picture {
    pub fn prepare(self, cols: u32, rows: u32) -> Prepared {
        let (w, h) = self.size(cols, rows, (10, 20));
        let image = if self.image.dimensions() == (w, h) {
            self.image
        } else {
            image::imageops::resize(&self.image, w, h, image::imageops::FilterType::Triangle)
        };
        let width = w as usize;
        let mut bytes = 0;
        let bands = image
            .as_raw()
            .chunks(width * 20 * 4)
            .map(|pixels| {
                let data = crate::codec::pack(pixels);
                bytes += data.len();
                Band {
                    width,
                    data: data.into(),
                }
            })
            .collect();
        Prepared {
            id: SERIAL.fetch_add(1, Ordering::Relaxed),
            bands,
            bytes,
        }
    }
}
#[derive(Default)]
pub struct Gallery {
    images: VecDeque<Prepared>,
    bytes: usize,
}
impl Gallery {
    pub fn place<E: EventListener>(
        &mut self,
        s: &mut Screen<E>,
        parser: &mut Processor,
        pic: Prepared,
    ) {
        if s.term.grid().cursor.point.column.0 != 0 {
            s.advance(parser, b"\r\n")
        }
        for stripe in 0..pic.bands.len() {
            if stripe > 0 {
                s.advance(parser, b"\r\n")
            }
            // The object replacement cell follows the same scroll, reflow,
            // erase, alternate screen and history rules as normal glyphs.
            s.advance(parser, b"\x1b[2K");
            let g = s.term.grid_mut();
            let y = g.cursor.point.line;
            let cell = &mut g[y][Column(0)];
            *cell = Cell::default();
            cell.c = '\u{fffc}';
            cell.set_hyperlink(Some(Hyperlink::new(
                None::<&str>,
                format!("llamp-image:{}:{stripe}", pic.id),
            )));
        }
        while !self.images.is_empty()
            && (self.bytes + pic.bytes > MAX_CACHE || self.images.len() >= 32)
        {
            self.bytes -= self.images.pop_front().unwrap().bytes;
        }
        self.bytes += pic.bytes;
        self.images.push_back(pic);
    }
    pub fn band(&self, row: &crate::raster::Row<'_>) -> Option<Band> {
        if self.images.is_empty() {
            return None;
        }
        let (id, idx) = row.object()?;
        self.images
            .iter()
            .rev()
            .find(|p| p.id == id)?
            .bands
            .get(idx)
            .cloned()
    }
}
pub fn print_image(skip: usize) -> Result<()> {
    use std::path::PathBuf;
    let mut args = std::env::args_os().skip(skip);
    let mut width = 96u32;
    let mut file = None;
    while let Some(arg) = args.next() {
        if arg == "--ancho" || arg == "-w" {
            width = args
                .next()
                .and_then(|a| a.to_str()?.parse().ok())
                .context("Indica el ancho en columnas")?;
        } else {
            ensure!(file.is_none(), "Indica un único archivo");
            file = Some(PathBuf::from(arg))
        }
    }
    let file = file.context("Uso: llamp-img [-w columnas] imagen")?;
    let path = std::env::current_dir()?.join(file);
    let bytes = preview::Source::file(&path)?.read()?;
    ensure!(
        !bytes.is_empty()
            && bytes.len() <= preview::IMAGE_BYTES
            && image::guess_format(&bytes).is_ok(),
        "Imagen no admitida"
    );
    use std::io::IsTerminal;
    ensure!(
        std::io::stdout().is_terminal() && (1..=1000).contains(&width),
        "Se necesita una terminal y un ancho válido"
    );
    let mut out = std::io::stdout().lock();
    write!(
        out,
        "\x1b]1337;File=inline=1;size={};width={width}:",
        bytes.len()
    )?;
    // Multiples of three keep all intermediate chunks padding-free.
    let mut buf = [0; 4096];
    for chunk in bytes.chunks(3072) {
        let n = STANDARD.encode_slice(chunk, &mut buf)?;
        out.write_all(&buf[..n])?;
    }
    writeln!(out, "\x07")?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::event::VoidListener;
    fn collect(data: &[u8], size: usize) -> (Vec<u8>, Vec<Picture>) {
        let mut s = Scanner::default();
        let mut text = vec![];
        let mut images = vec![];
        for chunk in data.chunks(size) {
            s.feed(chunk, |part| match part {
                Part::Text(bytes) => text.extend_from_slice(bytes),
                Part::Image(p) => images.push(p),
            });
        }
        (text, images)
    }
    #[test]
    fn ordinary_escapes_are_transparent_even_when_split() {
        let plain=b"\x1b]2;shell\x07z\x1b[2J\x1bP$qabc\x1b\\\x1b]8;;https://example.test\x1b\\hi\x1b]8;;\x1b\\";
        for n in 1..plain.len() + 1 {
            let (t, p) = collect(plain, n);
            assert_eq!(t, plain);
            assert!(p.is_empty());
        }
    }
    #[test]
    fn both_terminators_and_arbitrary_fragments() {
        let mut png = std::io::Cursor::new(Vec::new());
        RgbaImage::new(8, 4)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let data = png.into_inner();
        let b64 = STANDARD.encode(&data);
        for end in ["\x07", "\x1b\\"] {
            let raw = format!(
                "before\x1b]1337;File=inline=1;width=12;size={}:{}{}after\x1bP0;0;0q!4~\x1b\\end",
                data.len(),
                b64,
                end
            );
            for n in 1..=raw.len() {
                let (t, p) = collect(raw.as_bytes(), n);
                assert_eq!(t, b"beforeafterend");
                assert_eq!(p.len(), 2);
                assert_eq!(p[0].size(80, 24, (10, 20)), (120, 60));
                assert_eq!(p[1].image.dimensions(), (4, 6));
            }
        }
    }
    #[test]
    fn unsupported_or_invalid_uploads_never_reach_the_screen() {
        let (text,images)=collect(b"abc\x1b]1337;File=inline=0:ZGF0YQ==\x07\x1b]1337;File=inline=1:xxx\x07\x1bPq!500000~\x1b\\ok",1);
        assert!(images.is_empty());
        assert_eq!(text, b"abcok");
    }
    #[test]
    fn images_follow_scrollback_and_clear() {
        let mut s = Screen::new(TermSize::new(80, 20), VoidListener);
        let mut g = Gallery::default();
        let mut parser = Processor::new();
        let mut image = RgbaImage::new(60, 40);
        image.fill(255);
        g.place(&mut s, &mut parser, Picture::new(image).prepare(80, 20));
        let mut dst = vec![0; 80 * 10 * 20 * 4];
        g.band(&s.visual(0)).unwrap().draw(&mut dst, (10, 20));
        assert_eq!(&dst[..3], &[255; 3]);
        for _ in 0..500 {
            s.advance(&mut parser, b"\r\nhello")
        }
        assert!(g.band(&s.visual(0)).is_some());
        assert!(g.band(&s.visual(1)).is_some());
        assert!(g.band(&s.visual(2)).is_none());
        s.advance(&mut parser, b"\x1b[3J\x1b[2J\x1b[H");
        assert!(g.band(&s.visual(0)).is_none());
    }
}

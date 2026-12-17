//! A read-only viewer in the terminal area. Retain one decoded page, a
//! sparse text index and a single scanline band, never a bitmap per file.
use super::*;
use crate::preview::{self, Content, Source, Text};
use sheet::Editor;

const BG: u32 = 0x0b0c0f;
const TOP: i32 = HEADER + 44;
const GOLD: u32 = 0xefd495;
const LILAC: u32 = 0xc19bf0;
const BLUE: u32 = 0x8dbaf9;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Obsidian,
    Attach,
    Close,
    Copy,
    Path,
    Zoom(i32),
    Page(i32),
    Scroll(i32),
    Pan(i32),
    Raw,
    Search,
    Next(bool),
}
pub struct Reader {
    pub notes: Option<Sheet>,
    pub id: u64,
    pub request: u64,
    source: Source,
    clipboard: Option<Vec<u8>>,
    page: u32,
    pub result: Option<Result<Content>>,
    y: usize,
    x: usize,
    zoom: i32,
    raw: bool,
    find: Option<Editor>,
    found: Option<usize>,
}
impl Reader {
    fn text(&self) -> Option<&Text> {
        match &self.result {
            Some(Ok(Content::Text(t))) => Some(t),
            _ => None,
        }
    }
    fn pages(&self) -> u32 {
        match &self.result {
            Some(Ok(Content::Picture { pages, .. })) => *pages,
            _ => 0,
        }
    }
    fn line_height(&self) -> i32 {
        (22 + self.zoom * 2).clamp(14, 48)
    }
    fn search(&mut self, back: bool, repeat: bool) {
        let Some(q) = self
            .find
            .as_ref()
            .map(|e| e.text.as_str())
            .filter(|q| !q.is_empty())
        else {
            self.found = None;
            return;
        };
        let Some(text) = self.text() else { return };
        let mut start = self.y;
        if repeat && let Some(n) = self.found {
            start = if back {
                (n + text.lines - 1) % text.lines
            } else {
                (n + 1) % text.lines
            }
        }
        let mut wrap = None;
        let mut hit = None;
        for (i, line) in text.raw.lines().enumerate() {
            if let Some(at) = line.find(q) {
                let item = (i, line[..at].chars().count());
                if !back {
                    if i >= start {
                        hit = Some(item);
                        break;
                    }
                    if wrap.is_none() {
                        wrap = Some(item)
                    }
                } else if i <= start {
                    hit = Some(item)
                } else {
                    wrap = Some(item)
                }
            }
        }
        let item = hit.or(wrap);
        self.found = item.map(|v| v.0);
        if let Some((line, col)) = item {
            self.y = line.saturating_sub(2);
            self.x = col.saturating_sub(12)
        }
    }
}

impl Desk {
    pub fn reading(&self) -> bool {
        self.reader.is_some()
    }
    pub fn close_reader(&mut self) {
        if let Some(reader) = self.reader.take() {
            if reader.notes.is_some() {
                self.library = Default::default();
            }
            drop(reader);
            reclaim();
            self.redraw = true;
            self.dirty = true
        }
    }
    pub fn preview_file(&mut self, lab: &Lab, source: Source, page: u32) {
        self.make_preview(lab, source, page, None)
    }
    pub fn clip_image(&mut self, lab: &Lab, data: Vec<u8>) {
        let source = Source {
            root: Default::default(),
            parts: vec!["Captura del portapapeles".into()],
        };
        self.make_preview(lab, source, 1, Some(data))
    }
    fn make_preview(&mut self, lab: &Lab, source: Source, page: u32, clipboard: Option<Vec<u8>>) {
        self.focus_terminal();
        self.edit = None;
        self.generation += 1;
        self.reader = Some(Reader {
            notes: None,
            id: lab.tabs[lab.active].id,
            request: self.generation,
            source,
            clipboard,
            page,
            result: None,
            x: 0,
            y: 0,
            zoom: 0,
            raw: false,
            find: None,
            found: None,
        });
        self.redraw = true;
        self.dirty = true;
        self.load_preview()
    }
    // A burst of next/previous or clicks must not spawn parallel decoders.
    fn load_preview(&mut self) {
        let Some(reader) = &mut self.reader else {
            return;
        };
        if self.loading || reader.result.is_some() {
            return;
        }
        self.loading = true;
        let clipboard = reader.clipboard.take();
        let (source, page, request) = (reader.source.clone(), reader.page, reader.request);
        let jobs = self.jobs.sender.clone();
        thread::spawn(move || {
            let result = if let Some(data) = clipboard {
                preview::decode(&data, 2048).map(|image| Content::Picture {
                    image: image.into(),
                    page: 1,
                    pages: 0,
                })
            } else {
                preview::open(&source, page)
            };
            reclaim();
            jobs.post(move |d, _| {
                d.loading = false;
                if let Some(r) = &mut d.reader
                    && r.request == request
                {
                    r.result = Some(result);
                    d.dirty = true;
                } else {
                    drop(result);
                    reclaim();
                    d.load_preview()
                }
            });
        });
    }
    pub fn reader_click(&self, a: A, button: u8) -> A {
        match button {
            1 if matches!(a, A::Read(_)) => a,
            4 => A::Read(Op::Scroll(-4)),
            5 => A::Read(Op::Scroll(4)),
            6 => A::Read(Op::Pan(-4)),
            7 => A::Read(Op::Pan(4)),
            _ => A::None,
        }
    }
    pub fn reader_key(&mut self, k: &str, m: input::Modifiers) -> Option<A> {
        let r = self.reader.as_mut()?;
        let ctrl = m.ctrl;
        if ctrl
            && (matches!(k, "tab" | "pageup" | "pagedown" | ",")
                || m.shift && matches!(k.to_ascii_lowercase().as_str(), "t" | "q" | "s"))
        {
            return None;
        }
        let op = match k.to_ascii_lowercase().as_str() {
            "enter" if ctrl && r.notes.is_some() => Op::Obsidian,
            "enter" if ctrl => Op::Attach,
            "escape" if r.find.is_some() => Op::Search,
            "escape" => Op::Close,
            "w" if ctrl => Op::Close,
            "f" if ctrl => Op::Search,
            "c" if ctrl => Op::Copy,
            "=" | "+" if ctrl => Op::Zoom(1),
            "-" if ctrl => Op::Zoom(-1),
            "0" if ctrl => Op::Zoom(0),
            "enter" | "f3" if r.find.is_some() => Op::Next(m.shift),
            "v" if ctrl && r.find.is_some() => return Some(A::Paste(crate::transfer::Kind::Text)),
            _ if r.find.is_some() && !matches!(k, "up" | "down" | "pageup" | "pagedown") => {
                let e = r.find.as_mut().unwrap();
                if e.text.len() < 1024 || k.len() > 1 || m.ctrl {
                    e.key(k, m)
                }
                r.search(false, false);
                return Some(A::None);
            }
            "home" => {
                r.x = 0;
                Op::Scroll(i32::MIN + 1)
            }
            "end" => Op::Scroll(i32::MAX),
            "left" | "pageup" if r.pages() > 0 && !m.shift => Op::Page(-1),
            "right" | "pagedown" if r.pages() > 0 && !m.shift => Op::Page(1),
            "left" => Op::Pan(-4),
            "right" => Op::Pan(4),
            "up" => Op::Scroll(-1),
            "down" => Op::Scroll(1),
            "pageup" | "pagedown" => Op::Scroll(
                ((self.height - TOP) / r.line_height() - 2).max(1)
                    * if k == "pageup" { -1 } else { 1 },
            ),
            "m" if !ctrl => Op::Raw,
            _ => return Some(A::None),
        };
        Some(A::Read(op))
    }
    pub fn paste_reader(&mut self, value: &str) -> bool {
        if let Some(r) = &mut self.reader {
            if let Some(e) = &mut r.find {
                e.insert(&value.chars().take(512).collect::<String>());
                r.search(false, false);
                self.dirty = true;
            }
            return true;
        }
        false
    }
    pub fn read_action(&mut self, lab: &Lab, op: Op) -> A {
        self.dirty = true;
        let Some(r) = &mut self.reader else {
            return A::None;
        };
        let step = if r.text().is_some() { 1 } else { 25 };
        match op {
            Op::Attach => self.review_image(lab),
            Op::Obsidian => {
                let src = r.source.clone();
                self.vault_uri(src)
            }
            Op::Close => {
                let prev = r.notes.take();
                self.close_reader();
                if let Some(page) = prev {
                    self.show(page)
                }
            }
            Op::Copy | Op::Path if r.source.root.as_os_str().is_empty() => return A::None,
            Op::Copy | Op::Path => {
                self.clipboard = if op == Op::Copy {
                    r.text().map(|t| t.raw.clone())
                } else {
                    None
                };
                if self.clipboard.is_none() {
                    self.clipboard = Some(r.source.path().to_string_lossy().to_string());
                }
                return A::Copy;
            }
            Op::Scroll(n) => r.y = r.y.saturating_add_signed(n as isize * step),
            Op::Pan(n) => {
                r.x =
                    r.x.saturating_add_signed(n as isize * step)
                        .min(2 * 1024 * 1024)
            }
            Op::Raw => r.raw = !r.raw,
            Op::Search if r.text().is_some() => {
                r.found = None;
                r.find = if r.find.is_some() {
                    None
                } else {
                    Some(Editor::default())
                };
                self.redraw = true;
            }
            Op::Search => {}
            Op::Next(back) => r.search(back, true),
            Op::Zoom(n) => {
                r.zoom = if n == 0 {
                    0
                } else {
                    (r.zoom + n).clamp(-4, 10)
                };
                if n == 0 {
                    r.x = 0;
                    r.y = 0;
                }
            }
            Op::Page(n) => {
                let page = r.page.saturating_add_signed(n);
                if (1..=r.pages()).contains(&page) {
                    let zoom = r.zoom;
                    let src = r.source.clone();
                    self.preview_file(lab, src, page);
                    self.reader.as_mut().unwrap().zoom = zoom;
                }
            }
        }
        A::None
    }
    pub fn draw_reader(&mut self, c: &impl Connection, win: u32, gc: u32) -> Result<()> {
        let left = self.left();
        let width = (self.width - left).max(1);
        let r = self.reader.as_mut().unwrap();
        let p = &mut self.paint;
        let mut buttons = vec![
            (Op::Close, ico!("caption-close")),
            (Op::Zoom(1), ico!("list-add")),
            (Op::Zoom(-1), ico!("caption-minimize")),
            (Op::Zoom(0), ico!("zoom-original")),
        ];
        if let Some(t) = r.text() {
            buttons.extend([
                (Op::Search, ico!("edit-find")),
                (Op::Copy, ico!("edit-copy")),
            ]);
            if t.markdown() {
                buttons.push((Op::Raw, ico!("code")))
            }
        }
        if r.pages() > 0 {
            buttons.extend([
                (Op::Page(1), ico!("go-next")),
                (Op::Page(-1), ico!("go-previous")),
            ])
        }
        if matches!(r.result, Some(Ok(Content::Picture { .. }))) {
            buttons.insert(1, (Op::Attach, ico!("mail-attachment")));
        }
        if r.notes.is_some() {
            buttons.insert(1, (Op::Obsidian, ico!("accessories-text-editor")));
        }
        if r.source.root.is_absolute() {
            buttons.push((Op::Path, ico!("copy-path")));
        }
        let header = if r.find.is_some() { 82 } else { 44 };
        p.begin(width, header, PANE);
        p.rect(0, header - 1, width, 1, 0, RULE);
        let mut end = width - 5;
        for (op, icon) in buttons {
            if end < 55 && op != Op::Close {
                break;
            }
            end -= 31;
            let a = A::Read(op);
            let active = op == Op::Raw && r.raw || op == Op::Search && r.find.is_some();
            if self.hover == a || active {
                p.rect(end, 8, 28, 28, 7, ACTIVE)
            }
            p.icon(end + 6, 14, icon, if active { MINT } else { TEXT });
            self.hits.push(Hit {
                x: left + end,
                y: HEADER + 6,
                w: 30,
                h: 32,
                action: a,
            });
        }
        let name = r.source.parts.last().map(String::as_str).unwrap_or("");
        let label = match &r.result {
            Some(Ok(Content::Text(t))) => format!(
                "{} · {} líneas",
                if t.markdown() && !r.raw {
                    "Markdown"
                } else {
                    "Solo lectura"
                },
                t.lines
            ),
            Some(Ok(Content::Picture { page, pages, .. })) if *pages > 0 => {
                format!("Página {page} / {pages}")
            }
            Some(Ok(Content::Picture { image, .. })) => {
                format!("{} × {}", image.width(), image.height())
            }
            _ => String::new(),
        };
        if end > 245 {
            let size = (label.chars().count() as i32 * 7 + 6).min(end - 126);
            end -= size;
            p.text(end, 27, size - 3, &label, MUTED, 14.);
        }
        p.icon(16, 14, ico!("file"), MUTED);
        p.text(41, 28, end - 50, name, TEXT, 16.);
        if let Some(e) = &r.find {
            p.rect(12, 40, width - 24, 32, 7, ACTIVE);
            p.icon(21, 48, ico!("edit-find"), MUTED);
            p.text(
                48,
                61,
                width - 212,
                &e.visible(true, width - 212),
                TEXT,
                15.,
            );
            let status = if !e.text.is_empty() && r.found.is_none() {
                "Sin resultados".into()
            } else if let Some(n) = r.found {
                format!("Línea {} · Intro ↓", n + 1)
            } else {
                "Buscar en el archivo".into()
            };
            p.text(width - 154, 61, 140, &status, MUTED, 14.);
        }
        p.show(c, win, gc, left, HEADER)?;
        let top = HEADER + header;
        let h = (self.height - top - if self.remote_bar { 30 } else { 0 }).max(1);
        let line_h = r.line_height();
        let show = |p: &Paint, y: i32| p.show(c, win, gc, left, top + y);
        match &r.result {
            Some(Ok(Content::Text(t))) => {
                let max = (h / line_h).max(1) as usize;
                r.y = r.y.min(t.lines.saturating_sub(max));
                let mut lines = t.rows(r.y);
                let mut longest = 0;
                for y in (0..h).step_by(line_h as usize) {
                    let pos = r.y + (y / line_h) as usize;
                    let hit = r.found == Some(pos);
                    p.begin(width, line_h.min(h - y), if hit { 0x28251c } else { BG });
                    if let Some(line) = lines.next() {
                        longest = longest.max(line.len());
                        p.text(
                            9,
                            line_h * 73 / 100,
                            55,
                            &format!("{:>6}", pos + 1),
                            if hit { GOLD } else { 0x737a88 },
                            line_h as f32 * 0.68,
                        );
                        paint_line(p, t, line, (width, line_h), r.x, r.raw);
                    }
                    if t.lines > max {
                        let track = (h as i64 * max as i64 / t.lines as i64)
                            .max(12)
                            .min(h as i64) as i32;
                        let at =
                            (i64::from(h - track) * r.y as i64 / (t.lines - max) as i64) as i32;
                        p.rect(width - 5, at - y, 3, track, 0, 0x555961);
                    }
                    show(p, y)?;
                }
                r.x = r.x.min(longest.saturating_sub(1));
            }
            Some(Ok(Content::Picture { image, .. })) => {
                let (iw, ih) = (image.width(), image.height());
                let fit = ((width - 24).max(1) as f32 / iw as f32)
                    .min((h - 24).max(1) as f32 / ih as f32)
                    .min(1.);
                let scale = fit * 1.25f32.powi(r.zoom);
                let w = ((iw as f32 * scale).round() as i32).max(1);
                let sh = ((ih as f32 * scale).round() as i32).max(1);
                r.x = r.x.min((w - width).max(0) as usize);
                r.y = r.y.min((sh - h).max(0) as usize);
                let x = (width - w).max(0) / 2 - r.x as i32;
                let y = (h - sh).max(0) / 2 - r.y as i32;
                let map: Vec<_> = (0.max(x)..width.min(x + w))
                    .map(|dx| (dx, ((dx - x) as u32 * iw) / w as u32))
                    .collect();
                for band in (0..h).step_by(16) {
                    let count = (h - band).min(16);
                    p.begin(width, count, BG);
                    for dy in band.max(y)..(band + count).min(y + sh) {
                        let sy = (dy - y) as u32 * ih / sh as u32;
                        for &(dx, sx) in &map {
                            let [r, g, b, a] = image.get_pixel(sx, sy).0;
                            p.pixel(dx, dy - band, u32::from_be_bytes([0, r, g, b]), a);
                        }
                    }
                    show(p, band)?;
                }
            }
            other => {
                let message = match other {
                    Some(Err(e)) => e.to_string(),
                    _ => "Abriendo archivo…".into(),
                };
                for band in (0..h).step_by(32) {
                    p.begin(width, 32.min(h - band), BG);
                    if band == 0 {
                        p.text(
                            24,
                            24,
                            width - 48,
                            &message,
                            if other.is_none() { MUTED } else { ALERT },
                            16.,
                        );
                    }
                    show(p, band)?;
                }
            }
        }
        Ok(())
    }
}

// Tokenize only the visible slice, so a minified file does not create one
// allocation per token or require another syntax engine on startup.
fn token(s: &str, ext: &str) -> (usize, u32) {
    let c = s.chars().next().unwrap();
    if s.starts_with("//") || s.starts_with("--") || s.starts_with('#') || ext == "ini" && c == ';'
    {
        return (s.len(), 0x798692);
    }
    if matches!(c, '\'' | '"' | '\x60') {
        let mut escape = false;
        for (i, q) in s.char_indices().skip(1) {
            if escape {
                escape = false;
                continue;
            }
            if q == c {
                return (i + c.len_utf8(), MINT);
            }
            escape = q == '\\';
        }
        return (s.len(), MINT);
    }
    if c.is_alphanumeric() || c == '_' || c == '$' {
        let at = s
            .find(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
            .unwrap_or(s.len());
        let word = &s[..at];
        let tint = if c == '$'
            || s[at..].starts_with('(')
            || ext == "ini" && s[at..].trim_start().starts_with('=')
        {
            BLUE
        } else if c.is_ascii_digit() {
            GOLD
        } else if matches!(
            word.to_ascii_lowercase().as_str(),
            "fn" | "class"
                | "const"
                | "let"
                | "var"
                | "function"
                | "pub"
                | "def"
                | "export"
                | "import"
                | "use"
                | "require"
                | "echo"
                | "if"
                | "else"
                | "foreach"
                | "return"
                | "for"
                | "while"
                | "match"
                | "true"
                | "false"
                | "null"
                | "enum"
                | "struct"
                | "int"
                | "string"
                | "async"
                | "await"
                | "new"
                | "type"
                | "as"
                | "mut"
                | "impl"
                | "trait"
                | "select"
                | "from"
                | "where"
                | "or"
                | "not"
                | "and"
                | "join"
                | "left"
                | "right"
                | "insert"
                | "update"
                | "into"
                | "union"
                | "on"
                | "group"
                | "order"
                | "by"
                | "limit"
                | "set"
                | "create"
                | "table"
                | "values"
        ) {
            LILAC
        } else {
            TEXT
        };
        (at, tint)
    } else {
        (c.len_utf8(), MUTED)
    }
}
fn paint_line(
    p: &mut Paint,
    text: &Text,
    line: &str,
    (width, h): (i32, i32),
    offset: usize,
    raw: bool,
) {
    let cw = (h * 43 / 100).max(5);
    let count = ((width - 72) / cw).max(1) as usize;
    let mut visible = String::new();
    for c in line.chars().skip(offset).take(count) {
        if c == '\t' {
            visible.push_str("    ")
        } else if !c.is_control() {
            visible.push(c)
        }
    }
    let mut x = 70;
    let mut s = visible.as_str();
    let mut font = (h * 85 / 100) as u16;
    let mut tint = TEXT;
    let md = text.markdown() && !raw;
    if md {
        let rest = s.trim_start_matches('#');
        if rest.len() < s.len() && rest.starts_with(' ') {
            s = rest.trim_start();
            tint = MINT;
            font = h as u16
        } else if let Some(rest) = s.strip_prefix("> ") {
            p.rect(x, 3, 2, h - 5, 0, LILAC);
            x += 14;
            s = rest;
            tint = MUTED
        } else if s.starts_with("- ") || s.starts_with("* ") {
            p.rect(x + 2, h / 2 - 2, 5, 5, 2, MINT);
            s = &s[2..];
            x += 2 * cw
        }
    }
    if text.ext == "ini" && s.trim_start().starts_with('[') {
        tint = GOLD
    }
    let code = !text.markdown() && !matches!(text.ext.as_str(), "" | "txt" | "log") && tint == TEXT;
    while !s.is_empty() && x < width - 6 {
        let (n, fg) = if code {
            token(s, &text.ext)
        } else if md && s.starts_with("**") {
            tint = if tint == GOLD { TEXT } else { GOLD };
            s = &s[2..];
            continue;
        } else if md && s.starts_with('\x60') {
            tint = if tint == BLUE { TEXT } else { BLUE };
            s = &s[1..];
            continue;
        } else {
            (s.chars().next().unwrap().len_utf8(), tint)
        };
        for ch in s[..n].chars() {
            let width = cw * unicode_width::UnicodeWidthChar::width(ch).unwrap_or(1) as i32;
            if ch != ' '
                && !crate::raster::mono_glyph(ch, font, |dx, dy, a| {
                    p.pixel(x + dx, h * 76 / 100 + dy, fg, a)
                })
            {
                crate::glyphs::paint(
                    ch.to_string(),
                    width.max(cw) as usize,
                    h as usize,
                    fg,
                    |i, j, color, a| p.pixel(x + i as i32, j as i32, color, a),
                )
            }
            x += width;
        }
        s = &s[n..];
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn token_spans_are_utf8_aligned_and_language_aware() {
        for (s, ext, style) in [
            ("SELECT *", "sql", LILAC),
            ("const a", "js", LILAC),
            ("$saldo;", "php", BLUE),
            ("modo = 1", "ini", BLUE),
            ("'ó'", "sql", MINT),
            ("π", "rs", TEXT),
        ] {
            let (n, c) = token(s, ext);
            assert_eq!(c, style);
            assert!(n > 0 && s.is_char_boundary(n));
        }
    }
}

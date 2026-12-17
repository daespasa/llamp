use super::*;
use ab_glyph::{Font, FontArc, PxScale};
use std::collections::HashMap;
use x11rb::{
    COPY_FROM_PARENT,
    connection::Connection,
    protocol::{Event as XEvent, xproto::*},
    wrapper::ConnectionExt as _,
};

struct Painter {
    font: FontArc,
    glyphs: HashMap<char, Vec<(i32, i32, u8)>>,
    previous: Vec<String>,
}
impl Painter {
    fn paint(
        &mut self,
        c: &impl Connection,
        win: u32,
        gc: u32,
        width: u16,
        lab: &Lab,
    ) -> Result<()> {
        let mut lines = lab.lines();
        lines.insert(0, lab.header("CPU"));
        for (i, line) in lines.iter().enumerate() {
            if self.previous.get(i) == Some(line) {
                continue;
            }
            let mut pixels = vec![0u8; width as usize * 20 * 4];
            let color = if i == 0 {
                [204, 224, 124]
            } else {
                [239, 232, 224]
            };
            for (j, ch) in line.chars().take(width as usize / 10).enumerate() {
                if ch == ' ' {
                    continue;
                }
                let glyph = self.glyphs.entry(ch).or_insert_with(|| {
                    let mut pixels = vec![];
                    let glyph = self.font.glyph_id(ch).with_scale(PxScale::from(18.6));
                    if let Some(outline) = self.font.outline_glyph(glyph) {
                        let origin = outline.px_bounds().min;
                        outline.draw(|x, y, v| {
                            pixels.push((
                                origin.x as i32 + x as i32,
                                origin.y as i32 + y as i32,
                                (v * 255.) as u8,
                            ))
                        });
                    }
                    pixels
                });
                for &(dx, dy, v) in glyph.iter() {
                    let x = 12 + j as i32 * 10 + dx;
                    let y = 16 + dy;
                    if !(0..width as i32).contains(&x) || !(0..20).contains(&y) {
                        continue;
                    }
                    let pos = 4 * (y as usize * width as usize + x as usize);
                    for k in 0..3 {
                        pixels[pos + k] = (v as u16 * color[k] / 255) as u8;
                    }
                }
            }
            let y = if i == 0 { 12 } else { 44 + (i as i16 - 1) * 20 };
            c.put_image(
                ImageFormat::Z_PIXMAP,
                win,
                gc,
                width,
                20,
                0,
                y,
                0,
                24,
                &pixels,
            )?;
        }
        self.previous = lines;
        c.flush()?;
        Ok(())
    }
}
fn key_name(sym: u32) -> Option<String> {
    Some(
        match sym {
            0xff0d => "enter",
            0xff08 => "backspace",
            0xff09 | 0xfe20 => "tab",
            0xff1b => "escape",
            0xff50 => "home",
            0xff57 => "end",
            0xff51 => "left",
            0xff52 => "up",
            0xff53 => "right",
            0xff54 => "down",
            0xff55 => "pageup",
            0xff56 => "pagedown",
            32..=255 => return char::from_u32(sym).map(|c| c.to_string()),
            _ => return None,
        }
        .into(),
    )
}
pub fn run() -> Result<()> {
    let (conn, index) = x11rb::connect(None)?;
    let c = std::sync::Arc::new(conn);
    let screen = &c.setup().roots[index];
    anyhow::ensure!(screen.root_depth == 24, "requires 24-bit X11");
    let win = c.generate_id()?;
    let gc = c.generate_id()?;
    let mut width = 1300;
    c.create_window(
        COPY_FROM_PARENT as u8,
        win,
        screen.root,
        0,
        0,
        width,
        800,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new()
            .background_pixel(screen.black_pixel)
            .event_mask(EventMask::EXPOSURE | EventMask::KEY_PRESS | EventMask::STRUCTURE_NOTIFY),
    )?;
    c.create_gc(gc, win, &CreateGCAux::new())?;
    let atom = |s: &[u8]| -> Result<u32> { Ok(c.intern_atom(false, s)?.reply()?.atom) };
    let close = atom(b"WM_DELETE_WINDOW")?;
    c.change_property32(
        PropMode::REPLACE,
        win,
        atom(b"WM_PROTOCOLS")?,
        AtomEnum::ATOM,
        &[close],
    )?;
    c.change_property32(
        PropMode::REPLACE,
        win,
        atom(b"_NET_WM_PID")?,
        AtomEnum::CARDINAL,
        &[std::process::id()],
    )?;
    c.change_property8(
        PropMode::REPLACE,
        win,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        b"Llamp Lab CPU",
    )?;
    let first = c.setup().min_keycode;
    let mapping = c
        .get_keyboard_mapping(first, c.setup().max_keycode - first + 1)?
        .reply()?;
    c.map_window(win)?;
    c.flush()?;
    let font = FontArc::try_from_vec(std::fs::read(
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    )?)?;
    let mut paint = Painter {
        font,
        glyphs: HashMap::new(),
        previous: vec![],
    };
    let (send, recv) = async_channel::bounded(1);
    let mut lab = Lab::new(send)?;
    // Keep at most one redraw in flight, even when a command floods the PTY.
    let redraw = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let pending = redraw.clone();
    let conn = c.clone();
    thread::spawn(move || {
        while recv.recv_blocking().is_ok() {
            if pending.swap(true, std::sync::atomic::Ordering::AcqRel) {
                continue;
            }
            let ev = ClientMessageEvent::new(32, win, AtomEnum::WM_NAME, [0u32; 5]);
            if conn
                .send_event(false, win, EventMask::NO_EVENT, ev)
                .is_err()
                || conn.flush().is_err()
            {
                break;
            }
        }
    });
    loop {
        match c.wait_for_event()? {
            XEvent::KeyPress(e) => {
                let shift = e.state.contains(KeyButMask::SHIFT);
                let base = (e.detail - first) as usize * mapping.keysyms_per_keycode as usize;
                let mut sym = mapping.keysyms[base + shift as usize];
                if sym == 0 {
                    sym = mapping.keysyms[base]
                }
                if let Some(key) = key_name(sym)
                    && lab.key(&key, e.state.contains(KeyButMask::CONTROL), shift)?
                {
                    break;
                }
            }
            XEvent::ClientMessage(e) => {
                redraw.store(false, std::sync::atomic::Ordering::Release);
                if e.data.as_data32()[0] == close || lab.reap() {
                    break;
                }
            }
            XEvent::ConfigureNotify(e) => {
                width = e.width.min(5000);
                lab.resize(width as usize, e.height as usize);
                paint.previous.clear();
                c.clear_area(false, win, 0, 0, 0, 0)?;
            }
            XEvent::Expose(_) => paint.previous.clear(),
            _ => continue,
        }
        paint.paint(&*c, win, gc, width, &lab)?;
    }
    Ok(())
}

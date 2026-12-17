use super::*;
use crate::desk::{Action, Desk};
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
#[derive(Default)]
struct Viewport {
    rows: Vec<crate::raster::Row<'static>>,
    pixels: Vec<u8>,
}
impl Viewport {
    fn paint(
        &mut self,
        c: &impl Connection,
        win: u32,
        gc: u32,
        lab: &Lab,
        left: i16,
    ) -> Result<()> {
        let term = lab.tabs[lab.active].screen.lock().unwrap();
        let top = term.history_len().saturating_sub(term.offset);
        let width = lab.size.cols * 10;
        let mut changed = Vec::new();
        self.pixels.resize(width as usize * 20 * 4, 0);
        for i in 0..lab.size.rows as usize {
            let row = term.visual(top + i);
            if self.rows.get(i) == Some(&row) {
                continue;
            }
            if self.rows.len() <= i {
                self.rows.push(row.snapshot());
            } else {
                self.rows[i] = row.snapshot();
            }
            changed.push(i);
        }
        // Never block the PTY parser on rasterization or the X server.
        drop(term);
        let mut fallback = vec![];
        for i in changed {
            let row = &self.rows[i];
            if row.used(0) == 0 {
                for px in self.pixels.as_chunks_mut::<4>().0 {
                    *px = crate::raster::BG.to_ne_bytes();
                }
            } else {
                fallback.clear();
                row.paint(&mut self.pixels, (10, 20), (0, 0), 0x79dfbf, &mut fallback);
                for &(col, ch, fg) in &fallback {
                    if ch == '❯' {
                        for y in 0..11usize {
                            let x = col * 10 + 7 - y.abs_diff(5);
                            let at = ((y + 5) * width as usize + x) * 4;
                            for pos in [at, at + 4] {
                                self.pixels[pos..pos + 4].copy_from_slice(&fg.to_le_bytes());
                            }
                        }
                    }
                }
            }
            c.put_image(
                ImageFormat::Z_PIXMAP,
                win,
                gc,
                width,
                20,
                left + 12,
                50 + i as i16 * 20,
                0,
                24,
                &self.pixels,
            )?;
        }
        Ok(())
    }
}
fn key_name(sym: u32) -> Option<String> {
    Some(
        match sym {
            0xffbf => "f2",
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
pub fn run(native: bool) -> Result<()> {
    let (conn, index) = x11rb::connect(None)?;
    let c = std::sync::Arc::new(conn);
    let screen = &c.setup().roots[index];
    anyhow::ensure!(screen.root_depth == 24, "requires 24-bit X11");
    let win = c.generate_id()?;
    let gc = c.generate_id()?;
    let mut width = 1300;
    let mut height = 800;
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
            .background_pixel(if native {
                crate::raster::BG
            } else {
                screen.black_pixel
            })
            .event_mask(
                EventMask::EXPOSURE
                    | EventMask::KEY_PRESS
                    | EventMask::STRUCTURE_NOTIFY
                    | if native {
                        EventMask::BUTTON_PRESS
                            | EventMask::POINTER_MOTION
                            | EventMask::PROPERTY_CHANGE
                            | EventMask::LEAVE_WINDOW
                    } else {
                        EventMask::NO_EVENT
                    },
            ),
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
        if native {
            b"Llamp Rust"
        } else {
            b"Llamp Lab CPU"
        },
    )?;
    let state = atom(b"_NET_WM_STATE")?;
    let max_x = atom(b"_NET_WM_STATE_MAXIMIZED_HORZ")?;
    let max_y = atom(b"_NET_WM_STATE_MAXIMIZED_VERT")?;
    if native {
        let motif = atom(b"_MOTIF_WM_HINTS")?;
        c.change_property32(PropMode::REPLACE, win, motif, motif, &[2, 0, 0, 0, 0])?;
        let mut hints = [0u32; 18];
        hints[0] = 1 << 4;
        hints[5] = 680;
        hints[6] = 340;
        c.change_property32(
            PropMode::REPLACE,
            win,
            AtomEnum::WM_NORMAL_HINTS,
            AtomEnum::WM_SIZE_HINTS,
            &hints,
        )?;
        c.change_property8(
            PropMode::REPLACE,
            win,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            b"llamp-rust\0LlampRust\0",
        )?;
    }
    let wm = |name: u32, values: [u32; 5]| -> Result<()> {
        c.send_event(
            false,
            screen.root,
            EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT,
            ClientMessageEvent::new(32, win, name, values),
        )?;
        c.flush()?;
        Ok(())
    };
    let first = c.setup().min_keycode;
    let mapping = c
        .get_keyboard_mapping(first, c.setup().max_keycode - first + 1)?
        .reply()?;
    c.map_window(win)?;
    c.flush()?;
    let mut paint = if native {
        None
    } else {
        let font = FontArc::try_from_vec(std::fs::read(
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        )?)?;
        Some(Painter {
            font,
            glyphs: HashMap::new(),
            previous: vec![],
        })
    };
    let mut viewport = Viewport::default();
    let (send, recv) = async_channel::bounded(1);
    let mut lab = if native {
        Lab::empty(send)
    } else {
        Lab::new(send)?
    };
    let mut desk = if native {
        Some(Desk::new(&mut lab)?)
    } else {
        None
    };
    let mut last_click = 0u32;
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
            // Coalesce bursts on the notifier only. Keyboard, mouse and WM
            // events remain immediate, and the last pending update is kept.
            if native {
                thread::sleep(std::time::Duration::from_millis(8));
            }
        }
    });
    loop {
        let mut action = Action::None;
        let mut pointer = (0, 0);
        let old_left = desk.as_ref().map_or(0, Desk::left);
        let overlay = desk.as_ref().is_some_and(Desk::overlay);
        let mut reset = false;
        match c.wait_for_event()? {
            XEvent::KeyPress(e) => {
                let shift = e.state.contains(KeyButMask::SHIFT);
                let ctrl = e.state.contains(KeyButMask::CONTROL);
                let base = (e.detail.saturating_sub(first)) as usize
                    * mapping.keysyms_per_keycode as usize;
                let Some(&plain) = mapping.keysyms.get(base) else {
                    continue;
                };
                let sym = mapping
                    .keysyms
                    .get(base + shift as usize)
                    .copied()
                    .filter(|v| *v != 0)
                    .unwrap_or(plain);
                if let Some(key) = key_name(sym) {
                    if let Some(a) = desk.as_mut().and_then(|d| {
                        d.key(&lab, &key, ctrl, shift, e.state.contains(KeyButMask::MOD1))
                    }) {
                        action = a;
                    } else if lab.key(&key, ctrl, shift)? {
                        break;
                    }
                }
            }
            XEvent::ButtonPress(e) if native => {
                pointer = (e.root_x as i32 as u32, e.root_y as i32 as u32);
                action = desk.as_mut().unwrap().click(
                    &lab,
                    e.event_x.into(),
                    e.event_y.into(),
                    e.detail,
                );
                if action == Action::Move {
                    if last_click != 0 && e.time.wrapping_sub(last_click) < 380 {
                        action = Action::Maximize;
                        last_click = 0;
                    } else {
                        last_click = e.time;
                    }
                }
            }
            XEvent::MotionNotify(e) if native => {
                if !desk
                    .as_mut()
                    .unwrap()
                    .motion(e.event_x.into(), e.event_y.into())
                {
                    continue;
                }
            }
            XEvent::LeaveNotify(_) if native => {
                if !desk.as_mut().unwrap().motion(-1, -1) {
                    continue;
                }
            }
            XEvent::PropertyNotify(e) if native && e.atom == state => {
                let reply = c
                    .get_property(false, win, state, AtomEnum::ATOM, 0, 128)?
                    .reply()?;
                let d = desk.as_mut().unwrap();
                d.maximized = reply.value32().is_some_and(|mut v| v.any(|x| x == max_x));
                d.dirty = true;
            }
            XEvent::ClientMessage(e) => {
                redraw.store(false, std::sync::atomic::Ordering::Release);
                if e.data.as_data32()[0] == close {
                    if !native {
                        break;
                    }
                    action = Action::Quit;
                } else {
                    let n = lab.tabs.len();
                    if lab.reap() {
                        break;
                    }
                    if n != lab.tabs.len()
                        && let Some(d) = desk.as_mut()
                    {
                        d.changed();
                    }
                }
            }
            XEvent::ConfigureNotify(e) => {
                if width == e.width && height == e.height {
                    continue;
                }
                width = e.width.clamp(1, 5000);
                height = e.height.clamp(1, 5000);
                reset = true;
            }
            XEvent::Expose(e) => {
                if e.count > 0 {
                    continue;
                }
                viewport.rows.clear();
                if let Some(p) = paint.as_mut() {
                    p.previous.clear();
                }
                if let Some(d) = desk.as_mut() {
                    d.dirty = true;
                }
            }
            XEvent::DestroyNotify(_) => break,
            _ => continue,
        }
        if let Some(d) = desk.as_mut() {
            match d.act(&mut lab, action) {
                Action::Exit => break,
                Action::Minimize => wm(atom(b"WM_CHANGE_STATE")?, [3, 0, 0, 0, 0])?,
                Action::Maximize => wm(state, [2, max_x, max_y, 1, 0])?,
                a @ (Action::Move | Action::Resize(_)) => {
                    let direction = if let Action::Resize(dir) = a { dir } else { 8 };
                    c.ungrab_pointer(0u32)?;
                    wm(
                        atom(b"_NET_WM_MOVERESIZE")?,
                        [pointer.0, pointer.1, direction, 1, 1],
                    )?;
                }
                _ => {}
            }
            reset |= old_left != d.left();
            if overlay && (!d.overlay() || matches!(action, Action::Rename(_) | Action::Quit)) {
                d.dirty = true;
                viewport.rows.clear();
                c.clear_area(false, win, 0, 0, 0, 0)?;
            }
            if reset {
                d.resize(&mut lab, width, height);
            }
        } else if reset {
            lab.resize(width as usize, height as usize);
        }
        if reset {
            viewport.rows.clear();
            if let Some(p) = paint.as_mut() {
                p.previous.clear();
            }
            c.clear_area(false, win, 0, 0, 0, 0)?;
        }
        if let Some(p) = paint.as_mut() {
            p.paint(&*c, win, gc, width, &lab)?;
        } else {
            viewport.paint(&*c, win, gc, &lab, desk.as_ref().unwrap().left() as i16)?;
        }
        if let Some(d) = desk.as_mut() {
            d.draw(&*c, win, gc, &lab)?;
            c.flush()?;
        }
    }
    Ok(())
}

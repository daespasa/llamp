mod backdrop;
mod keyboard;
mod mouse;
use super::*;
use crate::desk::{Action, Desk};
use crate::{
    input::{Modifiers, mouse_seq},
    transfer::{Clipboard, Kind},
};
use ab_glyph::{Font, FontArc, PxScale};
use alacritty_terminal::term::TermMode;
use keyboard::composed_key;
use mouse::TerminalMouse;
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
    rows: Vec<(crate::raster::Row<'static>, (usize, usize))>,
    pixels: Vec<u8>,
    scroll_thumb: Option<Rectangle>,
}
impl Viewport {
    fn paint(
        &mut self,
        c: &impl Connection,
        win: u32,
        gc: u32,
        lab: &Lab,
        left: i16,
        index: usize,
    ) -> Result<()> {
        let tab = &lab.tabs[index];
        let term = tab.screen.lock().unwrap();
        let history = term.history_len();
        let top = history.saturating_sub(term.offset);
        let (cw, ch) = lab.cell();
        let width = tab.size.cols * cw as u16;
        let repaint = self.rows.is_empty();
        let thumb = (term.offset != 0 && history != 0).then(|| {
            let rows = tab.size.rows as usize;
            let height = rows * ch;
            let size = (height * rows / (history + rows)).clamp(12, height);
            Rectangle {
                x: left + 17 + width as i16,
                y: (50 + (height - size) * top / history) as i16,
                width: 3,
                height: size as u16,
            }
        });
        let mut changed = Vec::new();
        let gallery = tab.gallery.lock().unwrap();
        self.pixels.resize(width as usize * ch * 4, 0);
        for i in 0..tab.size.rows as usize {
            let mut row = term.visual(top + i);
            if index != lab.active {
                row.cursor = None;
            } else if row.cursor.is_some()
                && term.offset == 0
                && let Some((q, value)) = &tab.suggestion
                && let Some(suffix) = value.strip_prefix(q)
            {
                row.ghost(suffix);
            }
            let span = tab
                .selection
                .span(top + i, tab.size.cols as usize, term.discarded);
            if self
                .rows
                .get(i)
                .is_some_and(|(previous, sel)| previous == &row && span == *sel)
            {
                continue;
            }
            if self.rows.len() <= i {
                self.rows.push((row.snapshot(), span));
            } else {
                self.rows[i] = (row.snapshot(), span);
            }
            changed.push((i, gallery.band(&self.rows[i].0)));
        }
        // Never block the PTY parser on rasterization or the X server.
        drop(gallery);
        drop(term);
        let thumb_bounds = |r: Rectangle| (r.x, r.y, r.height);
        if self.scroll_thumb.map(thumb_bounds) != thumb.map(thumb_bounds) || repaint {
            if let Some(previous) = self.scroll_thumb
                && !repaint
            {
                c.poly_fill_rectangle(win, gc, &[previous])?;
            }
            if let Some(current) = thumb {
                c.change_gc(gc, &ChangeGCAux::new().foreground(0x67788b))?;
                c.poly_fill_rectangle(win, gc, &[current])?;
                c.change_gc(gc, &ChangeGCAux::new().foreground(crate::raster::BG))?;
            }
            self.scroll_thumb = thumb;
        }
        let mut fallback = vec![];
        for (i, picture) in changed {
            let (row, span) = &self.rows[i];
            if row.used(span.1) == 0 {
                for px in self.pixels.as_chunks_mut::<4>().0 {
                    *px = crate::raster::BG.to_ne_bytes();
                }
            } else {
                fallback.clear();
                row.paint::<true>(&mut self.pixels, (cw, ch), *span, lab.cursor, &mut fallback);
                for &(col, c, fg) in &fallback {
                    if c != '❯' {
                        let (text, cols) = row.cluster(col);
                        let offset = col * cw;
                        crate::glyphs::paint(text, cw * cols, ch, fg, |x, y, color, alpha| {
                            if offset + x >= width as usize {
                                return;
                            }
                            let at = (y * width as usize + offset + x) * 4;
                            for (dst, src) in
                                self.pixels[at..at + 3].iter_mut().zip(color.to_le_bytes())
                            {
                                *dst = ((*dst as u16 * (255 - alpha) as u16
                                    + src as u16 * alpha as u16)
                                    / 255) as u8;
                            }
                        });
                    } else {
                        let mid = ch / 2;
                        for y in mid / 2..=mid + mid / 2 {
                            let x = col * cw + (cw * 2 / 3).saturating_sub(y.abs_diff(mid));
                            let at = (y * width as usize + x) * 4;
                            for pos in [at, at + 4] {
                                self.pixels[pos..pos + 4].copy_from_slice(&fg.to_le_bytes());
                            }
                        }
                    }
                }
            }
            if let Some(band) = picture {
                band.draw(&mut self.pixels, (cw, ch));
            }
            let stride = width as usize * 4;
            let block = (120 * 1024 / stride).max(1);
            for (j, pixels) in self.pixels.chunks(block * stride).enumerate() {
                c.put_image(
                    ImageFormat::Z_PIXMAP,
                    win,
                    gc,
                    width,
                    (pixels.len() / stride) as u16,
                    left + 12,
                    50 + (i * ch + j * block) as i16,
                    0,
                    24,
                    pixels,
                )?;
            }
        }
        Ok(())
    }
}
fn key_name(sym: u32) -> Option<String> {
    Some(
        match sym {
            0xffbe..=0xffc9 => return Some(format!("f{}", sym - 0xffbd)),
            0xffff | 0xff9f => "delete",
            0xff63 | 0xff9e => "insert",
            0xff8d => "enter",
            0xff80 => " ",
            0xff89 => "tab",
            0xff91..=0xff94 => return Some(format!("f{}", sym - 0xff90)),
            0xffac => ",",
            0xffbd => "=",
            0xffb0..=0xffb9 => return Some((sym - 0xffb0).to_string()),
            0xffae => ".",
            0xffab => "+",
            0xffad => "-",
            0xffaa => "*",
            0xffaf => "/",
            0xff0d => "enter",
            0xff08 => "backspace",
            0xff09 | 0xfe20 => "tab",
            0xff1b => "escape",
            0xff50 | 0xff95 => "home",
            0xff57 | 0xff9c => "end",
            0xff51 | 0xff96 => "left",
            0xff52 | 0xff97 => "up",
            0xff53 | 0xff98 => "right",
            0xff54 | 0xff99 => "down",
            0xff55 | 0xff9a => "pageup",
            0xff56 | 0xff9b => "pagedown",
            32..=255 => return char::from_u32(sym).map(|c| c.to_string()),
            _ => {
                return xkeysym::Keysym::from(sym)
                    .key_char()
                    .filter(|c| !c.is_control())
                    .map(|c| c.to_string());
            }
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
                            | EventMask::BUTTON_RELEASE
                            | EventMask::FOCUS_CHANGE
                            | EventMask::VISIBILITY_CHANGE
                            | EventMask::POINTER_MOTION
                            | EventMask::PROPERTY_CHANGE
                            | EventMask::LEAVE_WINDOW
                    } else {
                        EventMask::NO_EVENT
                    },
            ),
    )?;
    c.create_gc(
        gc,
        win,
        &CreateGCAux::new()
            .graphics_exposures(0)
            .foreground(crate::raster::BG),
    )?;
    let atom = |s: &[u8]| -> Result<u32> { Ok(c.intern_atom(false, s)?.reply()?.atom) };
    if native {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut profile = DefaultHasher::new();
        std::env::var_os("HOME").hash(&mut profile);
        std::env::var_os("XDG_CONFIG_HOME").hash(&mut profile);
        let namespace = if cfg!(feature = "packaged") {
            "_LLAMP_DESKTOP"
        } else {
            "_LLAMP_LAB"
        };
        let owner = atom(format!("{namespace}_{:x}", profile.finish()).as_bytes())?;
        let previous = c.get_selection_owner(owner)?.reply()?.owner;
        if previous != 0 {
            c.map_window(previous)?;
            c.configure_window(
                previous,
                &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
            )?;
            let active = ClientMessageEvent::new(
                32,
                previous,
                atom(b"_NET_ACTIVE_WINDOW")?,
                [1, 0, 0, 0, 0],
            );
            c.send_event(
                false,
                screen.root,
                EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT,
                active,
            )?;
            c.flush()?;
            return Ok(());
        }
        c.set_selection_owner(win, owner, x11rb::CURRENT_TIME)?;
    }
    let close = atom(b"WM_DELETE_WINDOW")?;
    let protocols = atom(b"WM_PROTOCOLS")?;
    c.change_property32(PropMode::REPLACE, win, protocols, AtomEnum::ATOM, &[close])?;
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
        if native && cfg!(feature = "packaged") {
            b"Llamp"
        } else if native {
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
            if cfg!(feature = "packaged") {
                b"llamp\0Llamp\0"
            } else {
                b"llamp-rust\0LlampRust\0"
            },
        )?;
        #[cfg(feature = "packaged")]
        {
            let words = include_bytes!(concat!(env!("OUT_DIR"), "/application-icon.argb"))
                .as_chunks::<4>()
                .0
                .iter()
                .map(|v| u32::from_le_bytes(*v))
                .collect::<Vec<_>>();
            c.change_property32(
                PropMode::REPLACE,
                win,
                atom(b"_NET_WM_ICON")?,
                AtomEnum::CARDINAL,
                &words,
            )?;
            c.change_property8(
                PropMode::REPLACE,
                win,
                atom(b"_NET_WM_NAME")?,
                atom(b"UTF8_STRING")?,
                b"Llamp",
            )?;
        }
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
    let mut mapping = keyboard::Map::new(&*c)?;
    let mut remap = false;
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
    let mut backdrop: Option<backdrop::Backdrop> = None;
    let mut viewport = Viewport::default();
    let mut second = Viewport::default();
    let mut clipboard = if native {
        Some(Clipboard::new(&*c, win, screen.root)?)
    } else {
        None
    };
    let mut mouse = TerminalMouse::default();
    let mut compose = None;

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
    let mut showing = true;
    let mut last_click = 0u32;
    let mut divider_click = 0u32;
    let mut divider_drag = None;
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
        let mut rebuild = false;
        let event = c.wait_for_event()?;
        let previous_tabs = (lab.tabs.len(), lab.tabs[lab.active].project);
        let old_layout = (
            lab.divider_ratio(),
            lab.font,
            lab.cursor,
            lab.tabs[lab.active].device.is_some(),
        );
        if let Some(clip) = &mut clipboard {
            let desk = desk.as_mut().unwrap();
            let received = clip.event(&*c, &event, |x, y| desk.drop_target(&lab, x, y))?;
            if let Some(item) = received {
                if matches!(item.kind, Kind::Files | Kind::Preview) {
                    let success = clip.drop_target().is_some_and(|t| {
                        item.id == t.id
                            && item.kind == t.kind
                            && desk.drop_target(&lab, t.x, t.y) == Some(t)
                            && desk.drop_files(&mut lab, t, &item.data)
                    });
                    clip.finish_drop(&*c, success)?;
                } else if item.id == lab.tabs[lab.active].id {
                    desk.receive(&mut lab, item);
                }
            }
            if matches!(
                event,
                XEvent::SelectionRequest(_)
                    | XEvent::SelectionClear(_)
                    | XEvent::PropertyNotify(_)
                    | XEvent::ClientMessage(_)
            ) {
                c.flush()?;
            }
        }
        match event {
            XEvent::MappingNotify(_)
            | XEvent::XkbNewKeyboardNotify(_)
            | XEvent::XkbMapNotify(_) => {
                // A layout switch can generate several events. Re-read once,
                // immediately before translating the next physical key.
                remap = true;
                compose = None;
                continue;
            }
            XEvent::UnmapNotify(e) if native && e.window == win => {
                showing = false;
                let d = desk.as_mut().unwrap();
                d.focused = false;
                d.cancel_reader_copy();
                d.hide_hint();
                continue;
            }
            XEvent::MapNotify(e) if native && e.window == win && !showing => {
                showing = true;
                desk.as_mut().unwrap().redraw = true;
            }
            XEvent::VisibilityNotify(e) if native && e.window == win => {
                let visible = e.state != Visibility::FULLY_OBSCURED;
                if visible == showing {
                    continue;
                }
                showing = visible;
                if !showing {
                    continue;
                }
                desk.as_mut().unwrap().redraw = true;
            }
            XEvent::FocusIn(_) | XEvent::FocusOut(_) if native => {
                let d = desk.as_mut().unwrap();
                d.focused = matches!(event, XEvent::FocusIn(_));
                if !d.focused {
                    compose = None;
                    d.cancel_reader_copy();
                    d.hide_hint();
                }
                let t = &lab.tabs[lab.active];
                if t.mode().contains(TermMode::FOCUS_IN_OUT) {
                    t.send(if matches!(event, XEvent::FocusIn(_)) {
                        b"\x1b[I"
                    } else {
                        b"\x1b[O"
                    })
                }
                if !d.redraw && (!d.focused || !t.activity.notice) {
                    continue;
                }
            }
            XEvent::SelectionNotify(_)
            | XEvent::PropertyNotify(PropertyNotifyEvent {
                state: Property::NEW_VALUE,
                ..
            }) if native && !matches!(&event,XEvent::PropertyNotify(p) if p.atom==state) => {}

            XEvent::KeyPress(e) => {
                let shift = e.state.contains(KeyButMask::SHIFT);
                let ctrl = e.state.contains(KeyButMask::CONTROL);
                let m = Modifiers::from_x11(e.state);
                if remap {
                    mapping = keyboard::Map::new(&*c)?;
                    remap = false;
                }
                let Some(sym) = mapping.symbol(e.detail, e.state) else {
                    continue;
                };
                if let Some(key) = composed_key(sym, &mut compose) {
                    if let Some(d) = desk.as_mut() {
                        if let Some(a) = d.key(&lab, &key, ctrl, shift, m.alt) {
                            // Focus-only keys leave the PTY, geometry and other
                            // widgets unchanged. Output still has its own wake.
                            if let Action::RedrawFocus(previous) = a {
                                if showing && d.redraw_focus(&*c, win, gc, previous)? {
                                    c.flush()?;
                                    d.request_glyphs();
                                    continue;
                                }
                            } else {
                                action = a;
                            }
                        } else if shift
                            && matches!(key.as_str(), "pageup" | "pagedown" | "home" | "end")
                        {
                            lab.key(&key, ctrl, shift)?;
                        } else {
                            let tab = &mut lab.tabs[lab.active];
                            tab.suggestion = None;
                            tab.selection.range = None;
                            tab.screen.lock().unwrap().scroll_display(Scroll::Bottom);
                            tab.send(&input::sequence(&key, m, tab.mode()));
                        }
                    } else if lab.key(&key, ctrl, shift)? {
                        break;
                    }
                }
            }
            XEvent::ButtonPress(e) if native => {
                pointer = (e.root_x as i32 as u32, e.root_y as i32 as u32);
                let d = desk.as_mut().unwrap();
                d.focus_main(&*c, win, e.time)?;
                let (x, y) = (i32::from(e.event_x), i32::from(e.event_y));
                if e.detail == 1 && d.web_drag_start(x, y, e.time) {
                } else if d.in_terminal(x, y) {
                    d.focus_terminal();
                    let split = lab.divider_ratio().is_some();
                    let grip = d.left() + lab.pane_width() as i32;
                    if split && e.detail == 1 && x.abs_diff(grip) <= 5 {
                        if divider_click != 0 && e.time.wrapping_sub(divider_click) < 380 {
                            lab.set_divider(lab.area.0 as i32 / 2);
                            divider_click = 0;
                        } else {
                            divider_drag = Some(lab.tabs[lab.active].project);
                            divider_click = e.time;
                        }
                        d.dirty = true;
                    } else {
                        action = mouse.press(&mut lab, d, &e);
                    }
                } else {
                    action = d.click(&lab, x, y, e.detail);
                }
                if action == Action::Move {
                    if last_click != 0 && e.time.wrapping_sub(last_click) < 380 {
                        action = Action::Maximize;
                        last_click = 0;
                    } else {
                        last_click = e.time;
                    }
                }
            }
            XEvent::ButtonRelease(e) if native => {
                if e.detail == 1 && desk.as_mut().unwrap().web_drag(e.event_x.into(), true) {
                } else if e.detail == 1
                    && let Some(text) = desk
                        .as_mut()
                        .unwrap()
                        .release_reader(e.event_x.into(), e.event_y.into())
                {
                    let _ = clipboard.as_mut().unwrap().copy(&*c, text, true);
                } else if e.detail == 1 && divider_drag.take().is_some() {
                    desk.as_mut().unwrap().dirty = true;
                } else if e.detail == 1
                    && let Some(a) = desk.as_mut().unwrap().end_file_drag(
                        &mut lab,
                        e.event_x.into(),
                        e.event_y.into(),
                    )
                {
                    action = a;
                } else if e.detail == 1
                    && let Some(a) = desk
                        .as_mut()
                        .unwrap()
                        .end_move(e.event_x.into(), e.event_y.into())
                {
                    action = a;
                } else if let Some(text) = mouse.release(&mut lab, desk.as_ref().unwrap(), &e) {
                    let _ = clipboard.as_mut().unwrap().copy(&*c, text, true);
                }
            }
            XEvent::MotionNotify(e) if native => {
                if showing
                    && desk.as_mut().unwrap().menu_hover(
                        &*c,
                        win,
                        gc,
                        e.event_x.into(),
                        e.event_y.into(),
                    )?
                {
                    continue;
                }
                if desk.as_mut().unwrap().web_drag(e.event_x.into(), false) {
                } else if let Some(project) = divider_drag {
                    if project != lab.tabs[lab.active].project || lab.divider_ratio().is_none() {
                        divider_drag = None;
                    } else {
                        lab.set_divider(i32::from(e.event_x) - desk.as_ref().unwrap().left());
                        divider_click = 0;
                    }
                } else if mouse.motion(&mut lab, desk.as_ref().unwrap(), &e) {
                } else if !desk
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
            XEvent::ClientMessage(e)
                if e.type_ == u32::from(AtomEnum::WM_NAME) || e.type_ == protocols =>
            {
                redraw.store(false, std::sync::atomic::Ordering::Release);
                if e.data.as_data32()[0] == close {
                    if !native {
                        break;
                    }
                    action = Action::Quit;
                } else {
                    if let Some(d) = desk.as_mut() {
                        d.poll(&mut lab);
                        d.record(&lab);
                        d.activity(&mut lab);
                        action = d.deferred_reader_action(&lab);
                    }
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
            XEvent::ClientMessage(e) if native => {
                desk.as_mut().unwrap().web_message(&*c, win, e)?;
                continue;
            }
            XEvent::ConfigureNotify(e) if e.window == win => {
                if width == e.width && height == e.height {
                    continue;
                }
                width = e.width.clamp(1, 5000);
                height = e.height.clamp(1, 5000);
                reset = true;
            }
            XEvent::Expose(e) => {
                rebuild = true;
                if e.count > 0 {
                    continue;
                }
                viewport.rows.clear();
                second.rows.clear();
                if let Some(p) = paint.as_mut() {
                    p.previous.clear();
                }
                if let Some(d) = desk.as_mut() {
                    d.dirty = true;
                }
            }
            XEvent::DestroyNotify(e) if e.window == win => break,
            _ => continue,
        }
        if let Some(d) = desk.as_mut() {
            match d.act(&mut lab, action) {
                Action::Exit => break,
                Action::Copy => {
                    let text = d.copy_text(&lab);
                    if let Err(e) = clipboard.as_mut().unwrap().copy(&*c, text, false) {
                        d.message = e.to_string();
                    }
                }
                Action::Paste(kind) => {
                    clipboard
                        .as_mut()
                        .unwrap()
                        .request(&*c, lab.tabs[lab.active].id, kind)?
                }
                Action::Background => {
                    let _ = d.remember(&lab);
                    c.unmap_window(win)?;
                }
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
            if lab.tabs[lab.active].writer.overflow() {
                d.error("Terminal ocupada. Se descartó la entrada.")
            }
            let (count, project) = previous_tabs;
            let changed = project != lab.tabs[lab.active].project;
            if changed || count != lab.tabs.len() {
                d.tabs_changed(changed);
            }
            d.sync_files(&lab);
            reset |= d.sync_web(&*c, win, width.into(), height.into())?;
            d.clear_notice(&mut lab);
            reset |= old_left != d.left()
                || old_layout
                    != (
                        lab.divider_ratio(),
                        lab.font,
                        lab.cursor,
                        lab.tabs[lab.active].device.is_some(),
                    );
            if std::mem::take(&mut d.redraw)
                || overlay && (!d.overlay() || matches!(action, Action::Rename(_) | Action::Quit))
            {
                d.dirty = true;
                viewport.rows.clear();
                second.rows.clear();
                rebuild = true;
            }
            if reset {
                d.resize(&mut lab, width, height);
            }
        } else if reset {
            lab.resize(width as usize, height as usize);
        }
        if !reset {
            lab.fit_panes();
        }
        if reset {
            viewport.rows.clear();
            second.rows.clear();
            if let Some(p) = paint.as_mut() {
                p.previous.clear();
            }
            if native {
                backdrop = None;
                rebuild = true;
            } else {
                c.clear_area(false, win, 0, 0, 0, 0)?;
            }
        }
        // A minimized or covered window still receives PTY, profile,
        // clipboard and notification events. Repaint the current state once
        // on return instead of rasterizing and sending every hidden frame.
        if !showing {
            c.flush()?;
            continue;
        }
        if let Some(p) = paint.as_mut() {
            p.paint(&*c, win, gc, width, &lab)?;
        } else {
            let d = desk.as_mut().unwrap();
            let modal = d.modal();
            let capture = modal && backdrop.is_none();
            let compose = rebuild || capture || (!modal && backdrop.is_some());
            if !modal {
                backdrop = None;
            }
            // Keep a transition off screen until both the backdrop and the
            // foreground are ready. Ordinary hover never allocates a pixmap.
            let surface = if compose {
                let frame = c.generate_id()?;
                c.create_pixmap(24, frame, win, width, height)?;
                if backdrop.is_none() {
                    viewport.rows.clear();
                    second.rows.clear();
                    d.dirty = true;
                    c.poly_fill_rectangle(
                        frame,
                        gc,
                        &[Rectangle {
                            x: 0,
                            y: 0,
                            width,
                            height,
                        }],
                    )?;
                }
                frame
            } else {
                win
            };
            if backdrop.is_none() {
                if crate::glyphs::begin_frame() {
                    viewport.rows.clear();
                    second.rows.clear();
                }
                if !d.reading() {
                    let left = d.left() as i16;
                    viewport.paint(&*c, surface, gc, &lab, left, lab.pane(0).unwrap())?;
                    if let Some(index) = lab.pane(1) {
                        let x = left + lab.pane_width() as i16;
                        second.paint(&*c, surface, gc, &lab, x, index)?;
                        if d.dirty || reset {
                            d.divider(&*c, surface, gc, x as i32, divider_drag.is_some())?;
                        }
                    } else if !second.pixels.is_empty() {
                        second = Viewport::default();
                    }
                    if (d.dirty || reset)
                        && let Some((edge, dragging)) = d.web_divider()
                    {
                        d.divider(&*c, surface, gc, edge, dragging)?;
                    }
                }
                d.draw_base(&*c, surface, gc, &lab)?;
            }
            if capture {
                backdrop = Some(backdrop::Backdrop::from_frame(&*c, surface, width, height)?);
            }
            if compose && let Some(bg) = &backdrop {
                bg.paint(&*c, surface, gc, width, height)?;
            }
            d.draw_overlay(&*c, surface, gc)?;
            if compose {
                c.copy_area(surface, win, gc, 0, 0, 0, 0, width, height)?;
                c.free_pixmap(surface)?;
            }
            c.flush()?;
            d.request_glyphs();
        }
    }
    if let Some(d) = desk.as_mut()
        && let Err(e) = d.remember(&lab)
    {
        eprintln!("Llamp: {e}");
    }
    Ok(())
}

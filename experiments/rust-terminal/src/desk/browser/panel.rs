//! An XEmbed socket for the optional, isolated WebKit process.
//! The terminal never forwards key bytes to a browser. X11 dispatches them
//! to whichever native window has focus.
use super::*;
use x11rb::protocol::xproto::*;

const DEFAULT_SHARE: i32 = 450;
const EMBEDDED_NOTIFY: u32 = 0;
const WINDOW_ACTIVATE: u32 = 1;
const REQUEST_FOCUS: u32 = 3;
const FOCUS_IN: u32 = 4;
const FOCUS_OUT: u32 = 5;
const FOCUS_NEXT: u32 = 6;
const FOCUS_PREV: u32 = 7;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Geometry {
    x: i32,
    w: i32,
    h: i32,
}
impl Geometry {
    fn new(width: i32, height: i32, left: i32, remote: bool, share: i32) -> Self {
        let room = (width - left).max(0);
        let w = if room >= 600 {
            (room * share / 1000).clamp(330, room - 240)
        } else {
            room
        };
        Self {
            x: width - w,
            w,
            h: (height - HEADER - if remote { 30 } else { 0 }).max(1),
        }
    }
}

pub(in crate::desk) struct Panel {
    socket: Window,
    pub(super) plug: Option<Window>,
    embed: Atom,
    ready: bool,
    visible: bool,
    focused: bool,
    request_focus: bool,
    geometry: Geometry,
    share: i32,
    dragging: bool,
    click: Timestamp,
}
impl Panel {
    fn new(c: &impl Connection, win: Window) -> Result<Box<Self>> {
        let socket = c.generate_id()?;
        let embed = c.intern_atom(false, b"_XEMBED")?.reply()?.atom;
        c.create_window(
            0,
            socket,
            win,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new().background_pixel(PANE),
        )?
        .check()?;
        Ok(Box::new(Self {
            socket,
            embed,
            plug: None,
            ready: false,
            visible: false,
            focused: false,
            request_focus: false,
            geometry: Geometry::default(),
            share: DEFAULT_SHARE,
            dragging: false,
            click: 0,
        }))
    }
    fn notify(&self, c: &impl Connection, code: u32, time: Timestamp) -> Result<()> {
        if let Some(plug) = self.plug {
            let parent = if code == EMBEDDED_NOTIFY {
                self.socket
            } else {
                0
            };
            c.send_event(
                false,
                plug,
                EventMask::NO_EVENT,
                ClientMessageEvent::new(32, plug, self.embed, [time, code, 0, parent, 0]),
            )?;
        }
        Ok(())
    }
    fn focus(
        &mut self,
        c: &impl Connection,
        win: Window,
        inside: bool,
        time: Timestamp,
    ) -> Result<()> {
        if !self.ready || !self.visible || self.focused == inside {
            return Ok(());
        }
        let Some(plug) = self.plug else { return Ok(()) };
        let target = if inside { plug } else { win };
        c.set_input_focus(InputFocus::PARENT, target, time)?;
        self.notify(c, if inside { FOCUS_IN } else { FOCUS_OUT }, time)?;
        self.focused = inside;
        c.flush()?;
        Ok(())
    }
    fn layout(&mut self, c: &impl Connection, win: Window, g: Geometry, show: bool) -> Result<()> {
        let Some(plug) = self.plug else { return Ok(()) };
        if !self.ready {
            // The helper can terminate between sending its window ID and
            // this reply. Never interact with an unrelated top-level window.
            let Ok(reply) = c.query_tree(plug)?.reply() else {
                return Ok(());
            };
            anyhow::ensure!(
                reply.parent == self.socket,
                "El panel no pertenece a esta ventana"
            );
            self.notify(c, EMBEDDED_NOTIFY, x11rb::CURRENT_TIME)?;
            self.notify(c, WINDOW_ACTIVATE, x11rb::CURRENT_TIME)?;
            self.ready = true;
        }
        if self.geometry != g {
            let size = ConfigureWindowAux::new()
                .width(g.w.max(1) as u32)
                .height(g.h as u32);
            c.configure_window(self.socket, &size.x(g.x).y(HEADER))?;
            c.configure_window(plug, &size)?;
            self.geometry = g;
        }
        if self.visible != show {
            if show {
                c.map_window(plug)?;
                c.map_window(self.socket)?;
            } else {
                self.focus(c, win, false, x11rb::CURRENT_TIME)?;
                c.unmap_window(self.socket)?;
            }
            self.visible = show;
        }
        if show && std::mem::take(&mut self.request_focus) {
            self.focus(c, win, true, x11rb::CURRENT_TIME)?;
        }
        Ok(())
    }
}

impl Desk {
    pub(in crate::desk) fn browser_width(&self) -> i32 {
        self.dock.as_ref().map_or(0, |p| p.geometry.w)
    }
    pub(crate) fn web_divider(&self) -> Option<(i32, bool)> {
        self.dock
            .as_ref()
            .filter(|p| p.visible && p.geometry.x > self.left())
            .map(|p| (p.geometry.x - 1, p.dragging))
    }
    pub(crate) fn web_drag_start(&mut self, x: i32, y: i32, time: Timestamp) -> bool {
        let Some((edge, _)) = self.web_divider() else {
            return false;
        };
        let p = self.dock.as_mut().unwrap();
        if !(edge - 7..=edge).contains(&x) || !(HEADER..HEADER + p.geometry.h).contains(&y) {
            return false;
        }
        if p.click != 0 && time.wrapping_sub(p.click) < 380 {
            p.share = DEFAULT_SHARE;
            p.click = 0;
        } else {
            p.dragging = true;
            p.click = time;
        }
        self.dirty = true;
        true
    }
    pub(crate) fn web_drag(&mut self, x: i32, release: bool) -> bool {
        let room = (self.width - self.left()).max(1);
        let Some(p) = self.dock.as_mut().filter(|p| p.dragging) else {
            return false;
        };
        if !release || p.click == 0 {
            p.share = (((self.width - x) * 1000 + room / 2) / room).clamp(1, 999);
            p.click = 0;
        }
        p.dragging = !release;
        self.dirty = true;
        true
    }
    pub(crate) fn focus_main(
        &mut self,
        c: &impl Connection,
        win: Window,
        time: Timestamp,
    ) -> Result<()> {
        if let Some(p) = self.dock.as_mut() {
            p.focus(c, win, false, time)?;
        }
        Ok(())
    }
    pub(crate) fn web_message(
        &mut self,
        c: &impl Connection,
        win: Window,
        e: ClientMessageEvent,
    ) -> Result<()> {
        let Some(p) = self.dock.as_mut() else {
            return Ok(());
        };
        if !p.visible || e.window != p.socket || e.type_ != p.embed || e.format != 32 {
            return Ok(());
        }
        let [time, kind, ..] = e.data.as_data32();
        match kind {
            REQUEST_FOCUS => {
                let pos = c.query_pointer(p.socket)?.reply()?;
                if pos.child != 0 && Some(pos.child) == p.plug {
                    p.focus(c, win, true, time)?;
                }
            }
            FOCUS_NEXT | FOCUS_PREV => p.focus(c, win, false, time)?,
            _ => {}
        }
        Ok(())
    }
    fn start_web(&mut self, c: &impl Connection, win: Window, request: Request) -> Result<()> {
        let socket = if request.target == Target::Panel {
            if self.dock.is_none() {
                self.dock = Some(Panel::new(c, win)?);
            }
            let p = self.dock.as_mut().unwrap();
            p.request_focus = request.uri.is_empty();
            Some(p.socket)
        } else {
            None
        };
        self.send_web(request.uri, socket)?;
        self.dismiss();
        Ok(())
    }
    pub(crate) fn sync_web(
        &mut self,
        c: &impl Connection,
        win: Window,
        width: i32,
        height: i32,
    ) -> Result<bool> {
        if self.web_request.is_none() && self.dock.is_none() {
            return Ok(false);
        }
        let old = self.browser_width();
        if let Some(request) = self.web_request.take()
            && let Err(e) = self.start_web(c, win, request)
        {
            self.error(e)
        }
        if self.browser.as_ref().is_some_and(|b| b.panel) {
            let share = self.dock.as_ref().map_or(DEFAULT_SHARE, |p| p.share);
            let geometry = Geometry::new(width, height, self.left(), self.remote_bar, share);
            let visible = self.sheets.is_empty()
                && self.reader.is_none()
                && self.menu.is_none()
                && self.message.is_empty()
                && self.edit.is_none()
                && geometry.w > 0
                && height > HEADER;
            if let Some(panel) = self.dock.as_mut()
                && let Err(e) = panel.layout(c, win, geometry, visible)
            {
                self.browser = None;
                self.error(e);
            }
        }
        if self.browser.as_ref().is_none_or(|b| !b.panel)
            && let Some(p) = self.dock.take()
        {
            c.destroy_window(p.socket)?;
        }
        Ok(old != self.browser_width())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn panel_uses_remaining_space_and_leaves_remote_status_visible() {
        let g = Geometry::new(1300, 800, 248, false, DEFAULT_SHARE);
        assert_eq!(g.x + g.w, 1300);
        assert_eq!(g.h + HEADER, 800);
        assert!(g.w > 360 && g.x >= 248 + 360);
        let narrow = Geometry::new(760, 470, 248, true, DEFAULT_SHARE);
        assert_eq!(narrow.x, 248);
        assert_eq!(narrow.h, 470 - HEADER - 30);
        assert_eq!(Geometry::new(1150, 600, 0, false, 999).x, 240);
        assert_eq!(Geometry::new(1150, 600, 0, false, 1).w, 330);
    }
}

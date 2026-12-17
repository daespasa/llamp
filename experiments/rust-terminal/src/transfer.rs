//! ICCCM selection exchange. Transfers are initiated by the local UI and
//! associated with the receiving tab. Never interpret terminal OSC as a paste.
use anyhow::Result;
use std::time::{Duration, Instant};
use x11rb::{
    connection::Connection,
    protocol::{Event, xproto::*},
    wrapper::ConnectionExt as _,
};

const CAP: usize = 16 * 1024 * 1024;
const CHUNK: usize = 120 * 1024;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Text,
    Primary,
    Image,
    Files,
    Preview,
}
struct Pending {
    id: u64,
    sel: Atom,
    format: Atom,
    kind: Kind,
    at: Instant,
    chunks: Option<Vec<u8>>,
}
impl Pending {
    fn failed(&self) -> Option<Received> {
        Some(Received {
            id: self.id,
            kind: self.kind,
            data: vec![],
        })
    }
}
pub struct Received {
    pub id: u64,
    pub kind: Kind,
    pub data: Vec<u8>,
}
struct Stream {
    requestor: Window,
    prop: Atom,
    target: Atom,
    selection: Atom,
    pos: usize,
    at: Instant,
}
struct Drag {
    source: Window,
    formats: bool,
    target: Option<DropTarget>,
}
#[derive(Copy, Clone, PartialEq, Eq)]
pub struct DropTarget {
    pub focused: u64,
    pub id: u64,
    pub kind: Kind,
    pub x: i32,
    pub y: i32,
}
pub struct Clipboard {
    root: Window,
    win: Window,
    clip: Atom,
    utf8: Atom,
    targets: Atom,
    prop: Atom,
    incr: Atom,
    primary: Vec<u8>,
    text: Vec<u8>,
    pending: Option<Pending>,
    stream: Option<Stream>,
    uri: Atom,
    image: Atom,
    enter: Atom,
    leave: Atom,
    position: Atom,
    status: Atom,
    drop: Atom,
    finish: Atom,
    copy: Atom,
    types: Atom,
    xdnd: Atom,
    drag: Option<Drag>,
}
impl Clipboard {
    pub fn new(c: &impl Connection, win: Window, root: Window) -> Result<Self> {
        let atom =
            |s: &str| -> Result<u32> { Ok(c.intern_atom(false, s.as_bytes())?.reply()?.atom) };
        c.change_property32(
            PropMode::REPLACE,
            win,
            atom("XdndAware")?,
            AtomEnum::ATOM,
            &[5],
        )?;
        Ok(Self {
            root,
            win,
            clip: atom("CLIPBOARD")?,
            utf8: atom("UTF8_STRING")?,
            targets: atom("TARGETS")?,
            prop: atom("_LLAMP_PASTE")?,
            incr: atom("INCR")?,
            primary: vec![],
            text: vec![],
            pending: None,
            stream: None,
            uri: atom("text/uri-list")?,
            image: atom("image/png")?,
            enter: atom("XdndEnter")?,
            leave: atom("XdndLeave")?,
            position: atom("XdndPosition")?,
            status: atom("XdndStatus")?,
            drop: atom("XdndDrop")?,
            finish: atom("XdndFinished")?,
            copy: atom("XdndActionCopy")?,
            types: atom("XdndTypeList")?,
            xdnd: atom("XdndSelection")?,
            drag: None,
        })
    }
    fn owned(&mut self, atom: Atom) -> Option<&mut Vec<u8>> {
        if atom == self.clip {
            Some(&mut self.text)
        } else if atom == u32::from(AtomEnum::PRIMARY) {
            Some(&mut self.primary)
        } else {
            None
        }
    }
    pub fn copy(&mut self, c: &impl Connection, text: String, primary: bool) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        anyhow::ensure!(text.len() <= CAP, "La selección supera 16 MiB");
        let sel = if primary {
            AtomEnum::PRIMARY.into()
        } else {
            self.clip
        };
        self.stream = None;
        *self.owned(sel).unwrap() = text.into_bytes();
        c.set_selection_owner(self.win, sel, x11rb::CURRENT_TIME)?;
        Ok(())
    }
    pub fn request(&mut self, c: &impl Connection, id: u64, kind: Kind) -> Result<()> {
        if self
            .pending
            .as_ref()
            .is_some_and(|p| p.at.elapsed() < Duration::from_secs(3))
        {
            return Ok(());
        }
        let (sel, format) = match kind {
            Kind::Text => (self.clip, self.utf8),
            Kind::Image => (self.clip, self.image),
            Kind::Primary => (AtomEnum::PRIMARY.into(), self.utf8),
            Kind::Files | Kind::Preview => (self.xdnd, self.uri),
        };
        c.delete_property(self.win, self.prop)?;
        c.convert_selection(self.win, sel, format, self.prop, x11rb::CURRENT_TIME)?;
        self.pending = Some(Pending {
            id,
            sel,
            format,
            kind,
            at: Instant::now(),
            chunks: None,
        });
        Ok(())
    }
    fn serve(&mut self, c: &impl Connection, e: &SelectionRequestEvent) -> Result<()> {
        let prop = if e.property == 0 {
            e.target
        } else {
            e.property
        };
        let utf8 = self.utf8;
        let targets = self.targets;
        let incr = self.incr;
        let mut reply = 0;
        if let Some(data) = self.owned(e.selection) {
            if e.target == targets {
                c.change_property32(
                    PropMode::REPLACE,
                    e.requestor,
                    prop,
                    AtomEnum::ATOM,
                    &[targets, utf8, AtomEnum::STRING.into()],
                )?;
                reply = prop;
            } else if e.target == utf8 || e.target == u32::from(AtomEnum::STRING) {
                if data.len() <= CHUNK {
                    c.change_property8(PropMode::REPLACE, e.requestor, prop, e.target, data)?;
                } else {
                    // Avoid changing the event mask on our own window.
                    let len = data.len() as u32;
                    if e.requestor != self.win {
                        c.change_window_attributes(
                            e.requestor,
                            &ChangeWindowAttributesAux::new()
                                .event_mask(EventMask::PROPERTY_CHANGE),
                        )?;
                    }
                    c.change_property32(PropMode::REPLACE, e.requestor, prop, incr, &[len])?;
                    self.stream = Some(Stream {
                        requestor: e.requestor,
                        prop,
                        target: e.target,
                        selection: e.selection,
                        pos: 0,
                        at: Instant::now(),
                    });
                }
                reply = prop;
            }
        }
        let event = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: e.time,
            requestor: e.requestor,
            selection: e.selection,
            target: e.target,
            property: reply,
        };
        c.send_event(false, e.requestor, EventMask::NO_EVENT, event)?;
        Ok(())
    }
    fn receive(&mut self, c: &impl Connection) -> Result<Option<Received>> {
        let Some(mut pending) = self.pending.take() else {
            return Ok(None);
        };
        if pending.at.elapsed() > Duration::from_secs(10) {
            return Ok(pending.failed());
        }
        let reply = c
            .get_property(
                true,
                self.win,
                self.prop,
                AtomEnum::ANY,
                0,
                (CAP / 4) as u32,
            )?
            .reply()?;
        if reply.bytes_after > 0 {
            c.delete_property(self.win, self.prop)?;
            return Ok(pending.failed());
        }
        if reply.type_ == self.incr && pending.chunks.is_none() {
            pending.chunks = Some(vec![]);
            self.pending = Some(pending);
            return Ok(None);
        }
        if reply.type_ != pending.format || reply.format != 8 {
            return Ok(pending.failed());
        }
        if let Some(chunk) = &mut pending.chunks
            && !reply.value.is_empty()
        {
            if chunk.len() + reply.value.len() <= CAP {
                chunk.extend_from_slice(&reply.value);
                self.pending = Some(pending);
            } else {
                return Ok(pending.failed());
            }
            return Ok(None);
        }
        Ok(Some(Received {
            id: pending.id,
            kind: pending.kind,
            data: pending.chunks.unwrap_or(reply.value),
        }))
    }
    pub fn drop_target(&self) -> Option<DropTarget> {
        self.drag.as_ref()?.target
    }
    pub fn finish_drop(&mut self, c: &impl Connection, success: bool) -> Result<()> {
        if let Some(drag) = self.drag.take() {
            let event = ClientMessageEvent::new(
                32,
                drag.source,
                self.finish,
                [
                    self.win,
                    success as u32,
                    if success { self.copy } else { 0 },
                    0,
                    0,
                ],
            );
            c.send_event(false, drag.source, EventMask::NO_EVENT, event)?;
        }
        Ok(())
    }
    pub fn event(
        &mut self,
        c: &impl Connection,
        event: &Event,
        target: impl Fn(i32, i32) -> Option<DropTarget>,
    ) -> Result<Option<Received>> {
        match event {
            Event::SelectionClear(e) => {
                if let Some(data) = self.owned(e.selection) {
                    *data = vec![]
                }
            }
            Event::SelectionRequest(e) if e.owner == self.win => self.serve(c, e)?,
            Event::SelectionNotify(e)
                if e.requestor == self.win
                    && self.pending.as_ref().is_some_and(|p| {
                        p.sel == e.selection
                            && (p.format == e.target || e.property == 0 || e.target == 0)
                    }) =>
            {
                if e.property == self.prop {
                    return self.receive(c);
                }
                if let Some(p) = self.pending.take() {
                    return Ok(p.failed());
                }
            }
            Event::PropertyNotify(e) if e.state == Property::DELETE => {
                if let Some(mut s) = self.stream.take() {
                    if s.at.elapsed() > Duration::from_secs(10) {
                        return Ok(None);
                    }
                    if e.window == s.requestor && e.atom == s.prop {
                        if let Some(data) = self.owned(s.selection) {
                            let end = data.len().min(s.pos + CHUNK);
                            if let Some(bytes) = data.get(s.pos..end) {
                                c.change_property8(
                                    PropMode::REPLACE,
                                    s.requestor,
                                    s.prop,
                                    s.target,
                                    bytes,
                                )?;
                            }
                            if s.pos < end {
                                s.pos = end;
                                self.stream = Some(s);
                            }
                        }
                    } else {
                        self.stream = Some(s)
                    }
                }
            }
            Event::PropertyNotify(e)
                if e.window == self.win
                    && e.atom == self.prop
                    && self.pending.as_ref().is_some_and(|p| p.chunks.is_some()) =>
            {
                return self.receive(c);
            }
            Event::ClientMessage(e) if e.window == self.win && e.format == 32 => {
                let d = e.data.as_data32();
                if e.type_ == self.enter {
                    let formats = if d[1] & 1 == 0 {
                        d[2..].contains(&self.uri)
                    } else {
                        c.get_property(false, d[0], self.types, AtomEnum::ATOM, 0, 128)?
                            .reply()
                            .ok()
                            .is_some_and(|r| {
                                r.value32().is_some_and(|mut a| a.any(|v| v == self.uri))
                            })
                    };
                    self.drag = Some(Drag {
                        source: d[0],
                        formats,
                        target: None,
                    });
                } else if let Some(drag) = &mut self.drag
                    && drag.source == d[0]
                {
                    if e.type_ == self.leave {
                        self.drag = None
                    } else if e.type_ == self.position {
                        drag.target = if drag.formats {
                            let xy = c
                                .translate_coordinates(
                                    self.root,
                                    self.win,
                                    (d[2] >> 16) as i16,
                                    d[2] as i16,
                                )?
                                .reply()?;
                            target(i32::from(xy.dst_x), i32::from(xy.dst_y))
                        } else {
                            None
                        };
                        let accept = drag.target.is_some();
                        let status = ClientMessageEvent::new(
                            32,
                            d[0],
                            self.status,
                            [
                                self.win,
                                2 + accept as u32,
                                0,
                                0,
                                if accept { self.copy } else { 0 },
                            ],
                        );
                        c.send_event(false, d[0], EventMask::NO_EVENT, status)?;
                    } else if e.type_ == self.drop {
                        if let Some(t) = drag.target
                            && Some(t) == target(t.x, t.y)
                            && self.pending.is_none()
                        {
                            self.request(c, t.id, t.kind)?
                        } else {
                            self.finish_drop(c, false)?
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(None)
    }
}

pub fn dropped_paths(data: &[u8]) -> Option<Vec<std::path::PathBuf>> {
    let mut paths = Vec::new();
    for line in std::str::from_utf8(data)
        .ok()?
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let url = url::Url::parse(line).ok()?;
        if url.scheme() != "file"
            || url.query().is_some()
            || url.fragment().is_some()
            || paths.len() >= 256
        {
            return None;
        }
        let path = url.to_file_path().ok()?;
        if !path.is_absolute() || path.to_str()?.chars().any(char::is_control) || !path.exists() {
            return None;
        }
        paths.push(path);
    }
    (!paths.is_empty()).then_some(paths)
}
pub fn quote(path: &std::path::Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_local_paths_are_inserted_and_never_as_shell_syntax() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("a'b $(echo bad);ñ");
        std::fs::write(&file, b"x").unwrap();
        let u = url::Url::from_file_path(&file).unwrap();
        let paths = dropped_paths(format!("# test\r\n{u}\r\n").as_bytes()).unwrap();
        assert_eq!(paths, std::slice::from_ref(&file));
        assert!(quote(&file).ends_with("a'\\''b $(echo bad);ñ'"));
        assert!(dropped_paths(b"https://example.net/").is_none());
        assert!(dropped_paths(b"file://remote/tmp").is_none());
        assert!(dropped_paths(b"file:///tmp/%0A").is_none());
    }
}

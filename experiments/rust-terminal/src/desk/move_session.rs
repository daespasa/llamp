//! Move the live tab, never start a second connection. A stable tab id is used
//! across an asynchronous exit, menu selection or drag, not a vector index.
use super::*;
use devices::INDEPENDENT;
pub struct Drag {
    pub id: u64,
    source: usize,
    origin: (i32, i32),
    active: bool,
    offset: usize,
}
impl Desk {
    pub fn destinations(&mut self, lab: &Lab, id: u64) {
        let Some(t) = lab.tabs.iter().find(|t| t.id == id && t.device.is_some()) else {
            return;
        };
        let mut rows = Vec::new();
        if t.project != INDEPENDENT {
            rows.push(
                Field::action(
                    "Dispositivos SSH",
                    ico!("server"),
                    A::Attach(id, INDEPENDENT),
                )
                .hint("Sesión independiente"),
            );
        }
        for (i, p) in self
            .workspace
            .projects
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != t.project)
        {
            rows.push(
                Field::action(
                    &p.name,
                    projects::icon(&p.icon, ico!("folder")),
                    A::Attach(id, i),
                )
                .tint(projects::color(&p.color, TEXT))
                .hint(&p.group),
            );
        }
        self.show(
            Sheet::new(Page::Text, "Mover sesión", &t.title, ico!("server"), rows).searchable(),
        );
    }
    pub fn attach(&mut self, lab: &mut Lab, id: u64, dest: usize) {
        self.dismiss();
        let Some(i) = lab
            .tabs
            .iter()
            .position(|t| t.id == id && t.device.is_some())
        else {
            return self.error("La sesión ha terminado");
        };
        if dest != INDEPENDENT && dest >= self.workspace.projects.len() {
            return;
        }
        lab.tabs[i].project = dest;
        lab.focus(i);
        self.sessions = true;
        self.hidden = false;
        self.filter = Filter::All;
        self.query.clear();
        let rows = Self::rows(&self.workspace, true, self.filter, "", lab);
        self.offset = rows
            .iter()
            .position(|(a, _)| *a == A::Select(i))
            .unwrap_or_default()
            .saturating_sub(1);
    }
    pub fn start_move(&mut self, t: &Tab, x: i32, y: i32) {
        self.drag = t.device.as_ref().map(|_| Drag {
            id: t.id,
            source: t.project,
            origin: (x, y),
            active: false,
            offset: 0,
        });
    }
    pub fn dragging(&self) -> bool {
        self.drag.as_ref().is_some_and(|d| d.active)
    }
    pub fn drag_motion(&mut self, x: i32, y: i32) -> bool {
        if x < 0 || y < 0 {
            return false;
        }
        if let Some(d) = &mut self.drag
            && !d.active
            && (x.abs_diff(d.origin.0) + y.abs_diff(d.origin.1)) > 7
        {
            d.active = true;
            self.hover = A::None;
            self.dirty = true;
            return true;
        }
        false
    }
    pub fn end_move(&mut self, x: i32, y: i32) -> Option<A> {
        let drag = self.drag.take()?;
        if !drag.active {
            return None;
        }
        self.dirty = true;
        self.hover = A::None;
        Some(match self.target(x, y) {
            A::Attach(id, p) if id == drag.id => A::Attach(id, p),
            _ => A::None,
        })
    }
    pub fn scroll_move(&mut self, up: bool) {
        if let Some(d) = &mut self.drag {
            d.offset = d.offset.saturating_add_signed(if up { -3 } else { 3 });
            self.dirty = true;
        }
    }
    pub fn drop_targets(&mut self, c: &impl Connection, win: u32, gc: u32) -> Result<()> {
        let drag = self.drag.as_mut().unwrap();
        let n = self.workspace.projects.len();
        let visible = (self.height - HEADER - 52).max(0) as usize / 44;
        drag.offset = drag.offset.min(n.saturating_sub(visible));
        self.paint.begin(SIDE, 52, PANE);
        self.paint.icon(18, 19, ico!("server"), MINT);
        self.paint.text(43, 32, 186, "Mover sesión a…", TEXT, 16.);
        self.paint.show(c, win, gc, 0, HEADER)?;
        let mut y = HEADER + 52;
        for i in std::iter::once(INDEPENDENT)
            .chain(0..n)
            .filter(|i| *i != drag.source)
            .skip(drag.offset)
            .take(visible)
        {
            let action = A::Attach(drag.id, i);
            let (glyph, tint, label, detail) = if i == INDEPENDENT {
                (ico!("server"), MINT, "Dispositivos SSH", "Independiente")
            } else {
                let p = &self.workspace.projects[i];
                (
                    projects::icon(&p.icon, ico!("folder")),
                    projects::color(&p.color, MUTED),
                    p.name.as_str(),
                    p.group.as_str(),
                )
            };
            self.paint.begin(SIDE, 44, PANE);
            self.paint.rect(
                8,
                1,
                232,
                42,
                7,
                if self.hover == action {
                    0x24453c
                } else {
                    HOVER
                },
            );
            self.paint.icon(18, 14, glyph, tint);
            self.paint.text(44, 18, 183, label, TEXT, 15.8);
            self.paint.text(44, 35, 183, detail, MUTED, 13.8);
            self.paint.show(c, win, gc, 0, y)?;
            self.hits.push(Hit {
                x: 8,
                y,
                w: 232,
                h: 44,
                action,
            });
            y += 44;
        }
        while y < self.height {
            let h = (self.height - y).min(60);
            self.paint.begin(SIDE, h, PANE);
            self.paint.show(c, win, gc, 0, y)?;
            y += h;
        }
        Ok(())
    }
}

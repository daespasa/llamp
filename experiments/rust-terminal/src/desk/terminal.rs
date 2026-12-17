use super::*;
use crate::transfer::{DropTarget, Kind, Received, dropped_paths, quote};

impl Desk {
    pub fn divider(
        &mut self,
        c: &impl Connection,
        win: u32,
        gc: u32,
        x: i32,
        dragging: bool,
    ) -> Result<()> {
        self.paint.begin(
            1,
            (self.height - HEADER).max(1),
            if dragging { MINT } else { RULE },
        );
        self.paint.show(c, win, gc, x, HEADER)
    }
    pub fn in_terminal(&self, x: i32, y: i32) -> bool {
        x >= self.left().max(4)
            && y >= HEADER
            && x < self.width - self.browser_width().max(4)
            && y < self.height - if self.remote_bar { 30 } else { 4 }
            && self.sheets.is_empty()
            && self.menu.is_none()
            && self.reader.is_none()
            && self.edit.is_none()
            && self.message.is_empty()
    }
    pub fn drop_target(&self, lab: &Lab, x: i32, y: i32) -> Option<DropTarget> {
        if self.overlay()
            || self.edit.is_some()
            || !(0..self.width).contains(&x)
            || !(0..self.height).contains(&y)
        {
            return None;
        }
        let (id, kind) = if self.in_terminal(x, y) {
            let side = usize::from(
                lab.divider_ratio().is_some() && (x - self.left()) as usize >= lab.pane_width(),
            );
            let tab = &lab.tabs[lab.pane(side)?];
            if !tab.foreground() || !tab.local {
                return None;
            }
            (tab.id, Kind::Files)
        } else if x < self.left() || y < HEADER || self.reading() {
            (lab.tabs[lab.active].id, Kind::Preview)
        } else {
            return None;
        };
        Some(DropTarget {
            focused: lab.tabs[lab.active].id,
            id,
            kind,
            x,
            y,
        })
    }
    pub fn drop_files(&mut self, lab: &mut Lab, target: DropTarget, bytes: &[u8]) -> bool {
        let Some(paths) = dropped_paths(bytes) else {
            return false;
        };
        if target.kind == Kind::Preview {
            if paths.len() != 1 || !paths[0].is_file() {
                self.error("Suelta un único archivo para abrirlo");
                return false;
            }
            let Ok(source) = crate::preview::Source::file(&paths[0]) else {
                return false;
            };
            self.preview_file(lab, source, 1);
            return true;
        }
        let text = paths.iter().map(|p| quote(p)).collect::<Vec<_>>().join(" ");
        self.paste_paths(lab, target, &text)
    }
    pub fn paste_paths(&mut self, lab: &mut Lab, target: DropTarget, value: &str) -> bool {
        let Some(i) = lab
            .tabs
            .iter()
            .position(|t| t.id == target.id && t.local && t.foreground())
        else {
            return false;
        };
        lab.focus(i);
        self.focus_terminal();
        self.dirty = true;
        lab.tabs[i].paste(value);
        true
    }
    pub fn link(&mut self, link: String) {
        if let Ok(url) = url::Url::parse(&link)
            && matches!(url.scheme(), "http" | "https")
            && url.username().is_empty()
            && url.password().is_none()
        {
            thread::spawn(move || {
                let _ = std::process::Command::new("xdg-open")
                    .arg(url.as_str())
                    .status();
            });
        }
    }
    pub fn terminal_menu(&mut self, lab: &Lab, x: i32, y: i32) {
        self.popup(
            x,
            y,
            vec![
                Entry(ico!("edit-copy"), "Copiar".into(), A::Copy),
                Entry(ico!("clipboard"), "Pegar".into(), A::Paste(Kind::Text)),
                Entry(ico!("edit-select"), "Seleccionar todo".into(), A::SelectAll),
                Entry(ico!("edit-find"), "Buscar en la terminal".into(), A::Find),
                Entry(ico!("blocks"), "Bloques de terminal".into(), A::Blocks),
                Entry(
                    ico!("codex"),
                    "Explicar selección…".into(),
                    A::Explain(None),
                ),
                Entry(
                    ico!("list-add"),
                    "Nueva terminal".into(),
                    A::New(self.project(lab)),
                ),
                Entry(
                    ico!("view-dual"),
                    if lab.divider_ratio().is_some() {
                        "Reunir"
                    } else {
                        "Dividir"
                    }
                    .into(),
                    A::Divide,
                ),
            ],
        );
    }
    pub fn receive(&mut self, lab: &mut Lab, item: Received) -> bool {
        if item.kind == Kind::Image {
            if !self.sheets.is_empty() || self.edit.is_some() {
                return false;
            }
            if item.data.is_empty() {
                self.error("El portapapeles no contiene una imagen PNG");
                return false;
            }
            self.clip_image(lab, item.data);
            return true;
        }
        let Ok(value) = String::from_utf8(item.data) else {
            return false;
        };
        if value.is_empty() {
            return false;
        }
        if let Some(sheet) = self.sheets.last_mut() {
            sheet.paste(&value);
            return true;
        }
        if self.paste_filter(&value) || self.paste_reader(&value) {
            return true;
        }
        if let Some(edit) = self.edit.as_ref() {
            let dest = if matches!(edit, Edit::Search) {
                &mut self.query
            } else {
                &mut self.input
            };
            dest.extend(
                value
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(256usize.saturating_sub(dest.len())),
            );
            self.dirty = true;
        } else if self.menu.is_none() {
            lab.tabs[lab.active].paste(&value);
        }
        true
    }
    pub fn copy_text(&mut self, lab: &Lab) -> String {
        if let Some(text) = self.clipboard.take() {
            return text;
        }
        if let Some(sheet) = self.sheets.last_mut() {
            return sheet.editor().map(|e| e.copy()).unwrap_or_default();
        }
        lab.tabs[lab.active].selected_text()
    }
    pub fn find_key(&mut self, key: &str, ctrl: bool, shift: bool) -> A {
        match key {
            "escape" => {
                self.edit = None;
                self.message.clear();
                return A::None;
            }
            "enter" | "f3" => return A::FindNext(shift, true),
            "up" => return A::FindNext(true, true),
            "down" => return A::FindNext(false, true),
            "backspace" => {
                self.input.pop();
            }
            "u" if ctrl => self.input.clear(),
            _ if key.chars().count() == 1 && !ctrl && self.input.len() < 256 => {
                self.input.push_str(key)
            }
            _ => return A::None,
        }
        A::FindNext(false, false)
    }
    pub fn search_bar(&mut self, c: &impl Connection, win: u32, gc: u32) -> Result<()> {
        let w = (self.width - self.left() - 20).clamp(120, 412);
        self.paint.begin(w, 40, POP);
        self.paint.icon(12, 12, ico!("edit-find"), MUTED);
        self.paint
            .text(38, 25, w - 176, &format!("{}▏", self.input), TEXT, 16.);
        self.paint.text(
            w - 126,
            25,
            120,
            if self.missing {
                "Sin resultados"
            } else {
                "↑  ↓    Intro   Esc"
            },
            if self.missing { ALERT } else { MUTED },
            14.,
        );
        self.paint.show(c, win, gc, self.width - w - 12, HEADER + 8)
    }
}

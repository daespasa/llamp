//! The app menu fits beneath its button even at the compact window size.
//! Drawing and hit testing share the same row bounds, including the profile.
use super::*;
use x11rb::protocol::xproto::{ChangeGCAux, ClipOrdering, ConnectionExt, Rectangle};

const WIDTH: i32 = 286;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Context,
    Main,
    Tabs,
    Project,
    Tools,
}

impl Popup {
    fn width(&self) -> i32 {
        if self.section == Section::Context {
            MENU
        } else {
            WIDTH
        }
    }
    fn band(&self, index: usize) -> (i32, i32, i32) {
        if self.section == Section::Context {
            return (0, 34, 0);
        }
        let pad = if self.section == Section::Main && (index == 2 || index == 5 || index == 8) {
            6
        } else if index == self.top {
            5
        } else {
            0
        };
        let h = self.row_height
            + if self.items[index].2 == A::Preferences {
                18
            } else {
                0
            };
        let tail = if index + 1 == self.top + self.visible {
            5
        } else {
            0
        };
        (pad, h, tail)
    }
    pub(super) fn row(&self, x: i32, y: i32) -> Option<usize> {
        if !(self.x..self.x + self.width()).contains(&x) || y < self.y {
            return None;
        }
        let mut at = self.y;
        for i in self.top..self.top + self.visible {
            let (pad, h, tail) = self.band(i);
            if y >= at + pad && y < at + pad + h {
                return Some(i);
            }
            at += pad + h + tail;
        }
        None
    }
}
fn hint(action: A) -> &'static str {
    match action {
        A::New(_) => "Ctrl ⇧ T",
        A::Session(_) => "Alt N",
        A::Palette => "Ctrl P",
        A::Rename(_) => "F2",
        A::Close(_) => "Ctrl ⇧ W",
        A::Help => "F1",
        A::History => "Ctrl R",
        A::Devices => "Ctrl ⇧ S",
        A::Toggle => "Ctrl B",
        A::FindProject => "Ctrl K",
        A::Jira(_) => "Ctrl ⇧ J",
        A::Notes(_) => "Ctrl ⇧ N",
        A::Files => "Ctrl ⇧ L",
        A::PickFile => "Ctrl ⇧ O",
        A::Browser => "Ctrl ⇧ B",
        A::Divide => "Ctrl ⇧ D",
        A::Blocks => "Ctrl ⇧ E",
        A::About => env!("LLAMP_VERSION"),
        A::Preferences => "Ctrl ,",
        _ => "",
    }
}
impl Desk {
    pub(super) fn app_menu(&mut self, lab: &Lab, section: Section) {
        let p = self.project(lab);
        let rows = match section {
            Section::Context => return,
            Section::Main => vec![
                Entry(ico!("list-add"), "Nueva terminal".into(), A::New(p)),
                Entry(ico!("command"), "Paleta de comandos".into(), A::Palette),
                Entry(
                    ico!("view-dual"),
                    "Sesiones y pestañas".into(),
                    A::Section(Section::Tabs),
                ),
                Entry(
                    ico!("folder"),
                    "Proyecto y archivos".into(),
                    A::Section(Section::Project),
                ),
                Entry(
                    ico!("server"),
                    "Herramientas y cuentas".into(),
                    A::Section(Section::Tools),
                ),
                Entry(
                    ico!("llamp-gauge"),
                    "Cuotas de uso".into(),
                    A::Quotas(usize::MAX),
                ),
                Entry(ico!("keyboard"), "Atajos de teclado".into(), A::Help),
                Entry(ico!("llamp-info"), "Acerca de Llamp".into(), A::About),
                Entry(ico!("settings"), self.workspace.username(), A::Preferences),
            ],
            Section::Tabs => vec![
                Entry(ico!("go-previous"), "Sesiones y pestañas".into(), A::More),
                Entry(ico!("document-new"), "Nueva sesión".into(), A::Session(p)),
                Entry(ico!("codex"), "Abrir Codex con…".into(), A::Accounts(p)),
                Entry(
                    ico!("document-edit"),
                    "Renombrar pestaña".into(),
                    A::Rename(lab.active),
                ),
                Entry(
                    ico!("view-dual"),
                    if lab.divider_ratio().is_some() {
                        "Reunir paneles"
                    } else {
                        "Dividir terminal"
                    }
                    .into(),
                    A::Divide,
                ),
                Entry(
                    ico!("sidebar-show"),
                    "Alternar barra lateral".into(),
                    A::Toggle,
                ),
                Entry(
                    ico!("utilities-terminal"),
                    if self.sessions {
                        "Ver proyectos"
                    } else {
                        "Ver sesiones"
                    }
                    .into(),
                    A::Switch,
                ),
                Entry(
                    ico!("document-open-recent"),
                    "Historial del proyecto".into(),
                    A::History,
                ),
                Entry(
                    ico!("window-close"),
                    "Cerrar pestaña".into(),
                    A::Close(lab.active),
                ),
            ],
            Section::Project => {
                let mut entries = vec![
                    Entry(ico!("go-previous"), "Proyecto y archivos".into(), A::More),
                    Entry(ico!("edit-find"), "Buscar proyecto".into(), A::FindProject),
                    Entry(
                        ico!("document-edit"),
                        "Editar proyecto y agentes".into(),
                        A::EditProject(Some(p)),
                    ),
                    Entry(
                        ico!("folder-new"),
                        "Importar proyectos Git".into(),
                        A::Import,
                    ),
                    Entry(ico!("tree"), "Archivos del proyecto".into(), A::Files),
                    Entry(ico!("document-open"), "Abrir archivo…".into(), A::PickFile),
                    Entry(ico!("branch"), "Ramas y worktrees".into(), A::Trees(p)),
                ];
                if lab.tabs[lab.active].device.is_none() {
                    entries.extend(Self::project_commands(p));
                }
                entries
            }
            Section::Tools => vec![
                Entry(
                    ico!("go-previous"),
                    "Herramientas y cuentas".into(),
                    A::More,
                ),
                Entry(
                    ico!("command"),
                    "Gestionar conexiones".into(),
                    A::Tool(tools::Tool::Open),
                ),
                Entry(ico!("server"), "Dispositivos SSH".into(), A::Devices),
                Entry(ico!("web-browser"), "Navegador".into(), A::Browser),
                Entry(
                    ico!("issue"),
                    "Buscar en Jira".into(),
                    A::Jira(jira::Jira::Open),
                ),
                Entry(
                    ico!("accessories-text-editor"),
                    "Notas de Obsidian".into(),
                    A::Notes(notes::Notes::Open),
                ),
            ],
        };
        let available = (self.height - HEADER - 12).max(1);
        let extra = if section == Section::Main { 46 } else { 10 };
        let row_height = ((available - extra) / rows.len() as i32).clamp(27, 35);
        let visible = rows
            .len()
            .min(((available - extra) / row_height).max(1) as usize);
        let x = 72.min((self.width - WIDTH - 6).max(0));
        let y = (HEADER + 3).min((self.height - (visible as i32 * row_height + extra)).max(0));
        let selected = usize::from(section != Section::Main && visible > 1);
        self.menu = Some(Popup {
            x,
            y,
            items: rows,
            top: 0,
            selected,
            visible,
            section,
            row_height,
        });
        self.edit = None;
        self.animate(Surface::Menu);
        self.dirty = true;
        self.hide_hint();
    }
    // Exclude the open popup from background writes, including live PTY
    // output and activity changes. Match the rounded corners of Paint::popup.
    pub fn protect_menu(&self, c: &impl Connection, gc: u32) -> Result<()> {
        let Some(m) = self.menu.as_ref().filter(|_| self.sheets.is_empty()) else {
            return Ok(());
        };
        let h: i32 = (m.top..m.top + m.visible)
            .map(|i| {
                let (a, b, c) = m.band(i);
                a + b + c
            })
            .sum();
        let r = POPUP_RADIUS as i32;
        let mut clips = [Rectangle::default(); 4 * POPUP_RADIUS + 4];
        let mut len = 0;
        let mut add = |x: i32, y: i32, w: i32, h: i32| {
            if w > 0 && h > 0 {
                clips[len] = Rectangle {
                    x: x as _,
                    y: y as _,
                    width: w as _,
                    height: h as _,
                };
                len += 1;
            }
        };
        add(0, 0, self.width, m.y);
        let mut sides = |offset: i32, height: i32, inset: i32| {
            let right = m.x + m.width() - inset;
            add(0, m.y + offset, m.x + inset, height);
            add(right, m.y + offset, self.width - right, height);
        };
        for d in 0..r {
            sides(d, 1, round_inset(r, d).round() as i32);
        }
        sides(r, h - 2 * r, 0);
        for d in (0..r).rev() {
            sides(h - 1 - d, 1, round_inset(r, d).round() as i32);
        }
        add(0, m.y + h, self.width, self.height - m.y - h);
        c.set_clip_rectangles(ClipOrdering::YX_BANDED, gc, 0, 0, &clips[..len])?;
        Ok(())
    }

    // Separators and gaps are inert. Hovering never invalidates the sidebar
    // or the terminal, and keyboard navigation remains the source of focus.
    pub fn menu_hover(
        &mut self,
        c: &impl Connection,
        win: u32,
        gc: u32,
        x: i32,
        y: i32,
    ) -> Result<bool> {
        let Some(menu) = &mut self.menu else {
            return Ok(false);
        };
        if let Some(i) = menu.row(x, y)
            && i != menu.selected
        {
            let previous = std::mem::replace(&mut menu.selected, i);
            self.draw_menu(c, win, gc, Some(previous))?;
            c.flush()?;
        }
        Ok(true)
    }
    pub(super) fn draw_menu(
        &mut self,
        c: &impl Connection,
        win: u32,
        gc: u32,
        previous: Option<usize>,
    ) -> Result<()> {
        if previous.is_none() {
            c.change_gc(gc, &ChangeGCAux::new().clip_mask(0u32))?;
        }
        let menu = self.menu.as_ref().unwrap();
        let width = menu.width();
        let is_app = menu.section != Section::Context;
        let mut y = menu.y;
        let motion = self.phase(Surface::Menu);
        for i in menu.top..menu.top + menu.visible {
            let Entry(icon, title, a) = &menu.items[i];
            let (pad, h, tail) = menu.band(i);
            let band = pad + h + tail;
            if let Some(old) = previous
                && i != old
                && i != menu.selected
            {
                y += band;
                continue;
            }
            let heading = is_app && *a == A::More;
            let fg = if matches!(a, A::Close(_) | A::Exit) {
                ALERT
            } else {
                TEXT
            };
            let selected = menu.selected == i;
            let paint = &mut self.paint;
            paint.begin(width, band, if is_app { 0x1b1c20 } else { POP });
            if pad == 6 && i > menu.top {
                paint.rect(14, 2, width - 28, 1, 0, 0x35373f);
            }
            if selected {
                let margin = if is_app { 6 } else { 4 };
                paint.rect(margin, pad + 1, width - margin * 2, h - 2, 7, 0x31333a);
            }
            let center = pad + h / 2;
            let key = if is_app { hint(*a) } else { "" };
            let key_width = paint.measure(key, 13.8);
            let content = width - 59 - key_width;
            if *a == A::Preferences {
                let color = self.workspace.cursor();
                paint.rect(15, center - 15, 30, 30, 15, 0x2a3335);
                paint.icon(22, center - 8, ico!("profile"), color);
                paint.text(56, center - 3, content - 16, title, TEXT, 16.3);
                paint.text(
                    56,
                    center + 14,
                    content - 16,
                    "Perfil y preferencias",
                    MUTED,
                    14.,
                );
            } else {
                let tint = match a {
                    A::Agent(_, i) => self.workspace.account_color(*i),
                    A::Quotas(_) => self.workspace.cursor(),
                    _ if !selected && fg == TEXT => 0xbfc4cf,
                    _ => fg,
                };
                paint.icon(if is_app { 16 } else { 13 }, center - 8, icon, tint);
                let label_x = if is_app { 43 } else { 40 };
                let max = if matches!(a, A::Section(_)) {
                    content - 24
                } else {
                    content
                };
                paint.text(
                    label_x,
                    center + 5,
                    max,
                    title,
                    fg,
                    if heading { 16.6 } else { 15.8 },
                );
                if matches!(a, A::Section(_)) {
                    paint.icon(width - 30, center - 8, ico!("pan-end"), MUTED);
                }
                if heading {
                    paint.rect(14, band - 1, width - 28, 1, 0, 0x35373f);
                }
            }
            if !key.is_empty() {
                paint.text(
                    width - 17 - key_width,
                    center + 5,
                    key_width + 3,
                    key,
                    MUTED,
                    13.8,
                );
            }
            if menu.items.len() > menu.visible {
                let scale = menu.visible * menu.row_height as usize;
                let top = menu.top * scale / menu.items.len();
                let bottom = (menu.top + menu.visible) * scale / menu.items.len();
                let from = top.saturating_sub((y - menu.y) as usize);
                let to = bottom
                    .saturating_sub((y - menu.y) as usize)
                    .min(band as usize);
                if to > from {
                    paint.rect(width - 4, from as i32, 2, (to - from) as i32, 1, 0x73767f);
                }
            }
            if is_app {
                paint.reveal(
                    motion,
                    if menu.section == Section::Main { -4 } else { 6 },
                    5..width - 5,
                    0x1b1c20,
                );
            }
            paint.popup(
                c,
                win,
                gc,
                (menu.x, y),
                (i == menu.top, i + 1 == menu.top + menu.visible),
            )?;
            y += band;
        }
        Ok(())
    }
}

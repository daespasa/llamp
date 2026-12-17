//! Delayed labels for compact controls, projects and running sessions.
//! Read the current working directory only after a deliberate hover.
use super::*;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Hint {
    pub due: Option<Instant>,
    pub content: Option<(String, String)>,
    x: i32,
    y: i32,
}
impl Desk {
    pub fn hide_hint(&mut self) {
        self.hint.due = None;
        self.redraw |= self.hint.content.take().is_some();
    }
    pub(super) fn arm_hint(&mut self, x: i32, y: i32) {
        self.hide_hint();
        if self.menu.is_some()
            || self.edit.is_some()
            || self.dragging()
            || matches!(
                self.hover,
                A::None | A::Move | A::Resize(_) | A::Quotas(_) | A::Item(_)
            )
        {
            return;
        }
        self.hint.x = x;
        self.hint.y = y;
        self.hint.due = Some(Instant::now() + Duration::from_millis(425));
    }
    pub(super) fn show_hint(&mut self, lab: &Lab) {
        if self.menu.is_some()
            || self.edit.is_some()
            || !self.sheets.is_empty()
            || !self.message.is_empty()
            || self.dragging()
            || self.target(self.hint.x, self.hint.y) != self.hover
        {
            return;
        }
        self.hint.content = self.hint_label(lab);
    }
    fn hint_label(&self, lab: &Lab) -> Option<(String, String)> {
        let pair = match self.hover {
            A::Project(i) => {
                let p = self.workspace.projects.get(i)?;
                return Some((p.name.clone(), p.root().display().to_string()));
            }
            A::Select(i) => {
                let tab = lab.tabs.get(i)?;
                if let Some((device, _)) = &tab.device {
                    let info = device.info();
                    let hint = if info.is_empty() {
                        "Arrastra la sesión para moverla a un proyecto".to_string()
                    } else {
                        format!("{info}  ·  Arrastra para mover")
                    };
                    return Some((format!("{}  ·  {}", tab.title, device.target), hint));
                }
                let description = tab
                    .cwd()
                    .map_or_else(String::new, |p| p.display().to_string());
                return Some((tab.title.clone(), description));
            }
            A::Node(i) => return self.file_hint(i),
            A::Read(op) => {
                use reader::Op::*;
                match op {
                    Close => ("Cerrar visor", "Esc"),
                    Copy => ("Copiar selección o archivo completo", "Ctrl C"),
                    Path => ("Copiar ruta", ""),
                    Zoom(0) => ("Ajustar al panel", "Ctrl 0"),
                    Zoom(1..) => ("Ampliar", "Ctrl +"),
                    Zoom(_) => ("Reducir", "Ctrl −"),
                    Page(1..) => ("Página siguiente", "→"),
                    Page(_) => ("Página anterior", "←"),
                    Raw => ("Alternar vista previa y Markdown", "M"),
                    Search => ("Buscar en el archivo", "Ctrl F"),
                    Obsidian => ("Abrir en Obsidian", "Ctrl Intro"),
                    Attach => ("Revisar imagen para Codex", "Ctrl Intro"),
                    _ => return None,
                }
            }
            A::Pinned(i) => {
                let device = self.workspace.devices.get(i)?;
                (
                    device["name"].as_str()?,
                    device["target"].as_str().unwrap_or("Dispositivo SSH"),
                )
            }
            A::Toggle => ("Mostrar u ocultar la barra lateral", "Ctrl B"),
            A::Session(_) => ("Nueva sesión", "Alt N  ·  Clic derecho para elegir cuenta"),
            A::ProjectMenu => ("Añadir o importar proyectos Git", ""),
            A::New(_) => ("Nueva terminal", "Ctrl ⇧ T"),
            A::More => ("Menú de Llamp", "Perfil y preferencias  ·  Ctrl ,"),
            A::Switch => (
                if self.sessions {
                    "Ver proyectos"
                } else {
                    "Ver sesiones"
                },
                "",
            ),
            A::Files => ("Archivos del proyecto", "Ctrl ⇧ L"),
            A::Palette => ("Paleta de comandos", "Ctrl P"),
            A::Browser => ("Navegador", "Ctrl ⇧ B"),
            A::Divide => (
                if lab.divider_ratio().is_some() {
                    "Reunir paneles"
                } else {
                    "Dividir terminal"
                },
                "Ctrl ⇧ D",
            ),
            A::Close(_) => ("Cerrar sesión", "Ctrl ⇧ W"),
            A::Minimize => ("Minimizar", ""),
            A::Maximize => (
                if self.maximized {
                    "Restaurar ventana"
                } else {
                    "Maximizar"
                },
                "",
            ),
            A::Quit => ("Cerrar ventana", "Ctrl ⇧ Q"),
            A::Prev => ("Pestaña anterior", "Ctrl Re Pág"),
            A::Next => ("Pestaña siguiente", "Ctrl Av Pág"),
            A::Agent(_, i) => (
                self.workspace.profiles.get(i)?.name.as_str(),
                "Clic derecho para elegir cuenta",
            ),
            A::History => ("Historial del proyecto", "Ctrl R"),
            A::Jira(jira::Jira::Open) => ("Jira", "Ctrl ⇧ J"),
            A::Notes(notes::Notes::Open) => ("Notas de Obsidian", "Ctrl ⇧ N"),
            A::PickFile => ("Abrir un archivo", "Ctrl ⇧ O"),
            A::Devices => ("Dispositivos SSH y SFTP", "Ctrl ⇧ S"),
            A::ReloadFiles => ("Actualizar archivos", ""),
            A::HiddenFiles => ("Mostrar u ocultar archivos ocultos", ""),
            _ => return None,
        };
        Some((pair.0.to_owned(), pair.1.to_owned()))
    }
    pub(super) fn draw_hint(&mut self, c: &impl Connection, win: u32, gc: u32) -> Result<()> {
        let Some((title, subtitle)) = &self.hint.content else {
            return Ok(());
        };
        let measure = |s: &str, size| {
            s.chars()
                .take(110)
                .map(|ch| self.paint.advance(ch, size))
                .sum::<f32>()
                .ceil() as i32
        };
        let width = (measure(title, 15.8).max(measure(subtitle, 14.4)) + 32)
            .clamp(72, (self.width - 16).clamp(72, 530));
        let height = if subtitle.is_empty() { 36 } else { 56 };
        let x = if self.hint.y > HEADER && self.hint.x < self.left() {
            self.left() + 6
        } else {
            self.hint.x - width / 3
        }
        .clamp(6, (self.width - width - 6).max(6));
        let y = if self.hint.y <= HEADER {
            HEADER + 4
        } else if self.hint.y + height + 28 > self.height {
            self.hint.y - height - 12
        } else {
            self.hint.y + 16
        };
        self.paint.begin(width, height, POP);
        self.paint.text(13, 23, width - 26, title, TEXT, 15.8);
        if !subtitle.is_empty() {
            self.paint.text(13, 43, width - 26, subtitle, MUTED, 14.4);
        }
        self.paint.popup(c, win, gc, (x, y.max(0)), (true, true))
    }
}

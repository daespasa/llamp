use super::sheet::Control;
use super::workspace::Agent;
use super::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use termy_quota::{discovery::Search, profiles};

pub const COLORS: [(&str, &str, u32); 8] = [
    ("default", "Predeterminado", MUTED),
    ("blue", "Azul", 0x86baff),
    ("mint", "Menta", 0x69debb),
    ("violet", "Violeta", 0xb8a0ff),
    ("pink", "Rosa", 0xff9bcf),
    ("coral", "Coral", 0xff9288),
    ("amber", "Ámbar", 0xf6c471),
    ("green", "Verde", 0xa9da80),
];
pub const ICONS: [(&str, &str, Icon); 11] = [
    ("folder", "Carpeta", ico!("folder")),
    ("utilities-terminal", "Terminal", ico!("utilities-terminal")),
    ("git", "Git", ico!("git")),
    ("web-browser", "Web", ico!("web-browser")),
    ("server", "Servidor", ico!("server")),
    ("blocks", "Aplicación", ico!("blocks")),
    ("workflow", "Flujo", ico!("workflow")),
    ("branch", "Rama", ico!("branch")),
    ("starred", "Estrella", ico!("starred")),
    ("image-x-generic", "Imagen", ico!("image-x-generic")),
    (
        "accessories-text-editor",
        "Notas",
        ico!("accessories-text-editor"),
    ),
];
pub fn color(name: &str, default: u32) -> u32 {
    COLORS
        .iter()
        .skip(1)
        .find(|v| v.0 == name)
        .map_or(default, |v| v.2)
}
pub fn icon(name: &str, fallback: Icon) -> Icon {
    ICONS.iter().find(|v| v.0 == name).map_or(fallback, |v| v.2)
}
pub fn appearance(rows: &mut Vec<Field>, glyph: &str, tint: &str) {
    rows.push(Field::choice(
        "icon",
        "Icono",
        glyph,
        ICONS
            .iter()
            .map(|(id, name, _)| ((*id).into(), (*name).into()))
            .collect(),
    ));
    rows.push(Field::choice(
        "color",
        "Color",
        tint,
        COLORS
            .iter()
            .map(|(id, name, _)| ((*id).into(), (*name).into()))
            .collect(),
    ));
}
pub fn expand(text: &str) -> PathBuf {
    if text == "~" {
        profiles::home()
    } else if let Some(part) = text.strip_prefix("~/") {
        profiles::home().join(part)
    } else {
        PathBuf::from(text)
    }
}
#[derive(Default)]
pub struct Projects {
    draft: Option<Project>,
    dir: PathBuf,
    dirs: Vec<PathBuf>,
    scan: Arc<Search>,
    import: Vec<Project>,
    worktrees: Vec<PathBuf>,
}
fn agent_rows(agents: &[Agent]) -> Vec<Field> {
    let mut rows = vec![Field::action(
        "Nuevo agente",
        ico!("list-add"),
        A::EditAgent(None),
    )];
    for (i, a) in agents.iter().enumerate() {
        rows.push(
            Field::action(&a.name, ico!("codex"), A::EditAgent(Some(i))).hint(format!(
                "{}  ·  {}",
                if a.model.is_empty() {
                    "Modelo predeterminado"
                } else {
                    &a.model
                },
                a.effort
            )),
        );
    }
    rows
}
impl Desk {
    pub fn edit_project(&mut self, idx: Option<usize>) {
        let draft = idx
            .map(|i| self.workspace.projects[i].clone())
            .unwrap_or_default();
        let mut rows = Vec::new();
        if idx.is_none() {
            rows.push(Field::text("path", "Carpeta", ""));
            rows.push(Field::action(
                "Elegir carpeta…",
                ico!("folder"),
                A::Browse("path"),
            ));
        }
        rows.extend([
            Field::text("name", "Nombre", &draft.name),
            Field::text("group", "Grupo", &draft.group),
            Field::text("subtitle", "Descripción", &draft.subtitle),
            Field::text("notes", "Carpeta en Obsidian", &draft.notes_folder),
        ]);
        appearance(&mut rows, &draft.icon, &draft.color);
        rows.extend(agent_rows(&draft.agents));
        let sheet = Sheet::new(
            Page::Project(idx),
            if idx.is_some() {
                "Editar proyecto"
            } else {
                "Añadir proyecto"
            },
            if idx.is_some() {
                draft.path.display().to_string()
            } else {
                "Usa una ruta local. El nombre y el grupo son opcionales.".into()
            },
            ico!("folder-new"),
            rows,
        )
        .form("Guardar");
        self.projects.draft = Some(draft);
        self.show(sheet);
    }
    pub fn edit_agent(&mut self, index: Option<usize>, saved: Option<usize>) {
        let Some(p) = (match saved {
            Some(p) => self.workspace.projects.get(p),
            None => self.projects.draft.as_ref(),
        }) else {
            return;
        };
        let agent = index
            .and_then(|i| p.agents.get(i))
            .cloned()
            .unwrap_or_default();
        let mut rows = vec![
            Field::text("name", "Nombre", agent.name),
            Field::text("model", "Modelo", agent.model),
            Field::choice(
                "effort",
                "Razonamiento",
                &agent.effort,
                preferences::choices(&["minimal", "low", "medium", "high", "xhigh"]),
            ),
            Field::multi("prompt", "Instrucciones", agent.prompt),
        ];
        if saved.is_none()
            && let Some(i) = index
        {
            rows.push(
                Field::action("Eliminar agente…", ico!("user-trash"), A::RemoveAgent(i))
                    .tint(ALERT),
            );
        }
        self.show(
            Sheet::new(
                Page::Agent(index, saved),
                format!("Agente · {}", p.name),
                if saved.is_some() {
                    "El modelo vacío usa el del perfil. ⇧ Intro para otra línea."
                } else {
                    "⇧ Intro para otra línea. Guarda el proyecto para aplicar los cambios."
                },
                ico!("codex"),
                rows,
            )
            .form(if saved.is_some() {
                "Guardar"
            } else {
                "Aceptar"
            }),
        );
    }
    pub fn remove_agent(&mut self, index: usize, saved: Option<usize>) {
        let title = if let Some(p) = saved {
            format!(
                "¿Eliminar «{}» de {}?",
                self.workspace.projects[p].agents[index].name, self.workspace.projects[p].name
            )
        } else {
            "Este cambio queda pendiente hasta guardar el proyecto.".to_owned()
        };
        self.show(
            Sheet::new(
                Page::RemoveAgent(index, saved),
                "Eliminar agente",
                title,
                ico!("user-trash"),
                vec![],
            )
            .form("Eliminar"),
        );
    }
    fn finish_agent(&mut self, idx: Option<usize>, remove: bool, saved: Option<usize>) {
        let Some(sheet) = self.sheets.last() else {
            return;
        };
        let Some(project) = (match saved {
            Some(p) => self.workspace.projects.get_mut(p),
            None => self.projects.draft.as_mut(),
        }) else {
            return;
        };
        if remove {
            if let Some(i) = idx
                && i < project.agents.len()
            {
                project.agents.remove(i);
            }
            if saved.is_none() {
                // In the project editor, the confirmation sits on top of the agent form.
                self.sheets.pop();
            }
        } else {
            let name = sheet.field("name").trim();
            if name.is_empty() {
                self.error("Escribe un nombre");
                return;
            }
            let mut agent = idx
                .and_then(|i| project.agents.get(i))
                .cloned()
                .unwrap_or_default();
            agent.name = name.into();
            agent.model = sheet.field("model").trim().into();
            agent.prompt = sheet.field("prompt").trim().into();
            agent.effort = sheet.field("effort").into();
            if let Some(i) = idx {
                project.agents[i] = agent
            } else {
                project.agents.push(agent)
            }
        }
        self.sheets.pop();
        if let Some(p) = saved {
            // Keep the session override and focus. Rebuild only this popover.
            let index = idx.unwrap_or_else(|| project.agents.len() - 1);
            let account = self.chosen_account();
            self.back();
            self.new_session(p);
            if let Some(form) = self.sheets.last_mut() {
                if let Some(field) = form.rows.iter_mut().find(|r| r.key == "account")
                    && let Control::Choice(_, ref mut value) = field.control
                {
                    *value = account;
                }
                form.selected=form.rows.iter().position(|r| matches!(r.control, Control::Action(A::StartAgent(_,Some(i),false)) if i==index))
                    .or_else(|| form.rows.iter().position(|r| matches!(r.control,Control::Action(A::QuickAgent(_,None)))))
                    .unwrap_or(0);
            }
            self.persist();
            return;
        }
        if let Some(parent) = self.sheets.last_mut()
            && let Some(at) = parent
                .rows
                .iter()
                .position(|f| matches!(f.control, Control::Action(A::EditAgent(_))))
        {
            parent.rows.truncate(at);
            parent.rows.extend(agent_rows(&project.agents));
            parent.filter();
            parent.selected = at;
        }
        self.dirty = true;
        self.redraw = true;
    }
    fn save_project(&mut self, idx: Option<usize>, lab: &mut Lab) -> Result<()> {
        let sheet = self.sheets.last().unwrap();
        let mut draft = self.projects.draft.as_ref().unwrap().clone();
        if idx.is_none() {
            let path = expand(sheet.field("path").trim());
            anyhow::ensure!(path.is_absolute() && path.is_dir(), "Carpeta no disponible");
            draft.path = path.canonicalize()?;
            anyhow::ensure!(
                !self.workspace.projects.iter().any(|p| p
                    .path
                    .canonicalize()
                    .unwrap_or_else(|_| p.path.clone())
                    == draft.path),
                "El proyecto ya existe"
            );
        }
        draft.name = sheet.field("name").trim().into();
        draft.group = sheet.field("group").trim().into();
        if idx.is_none() {
            if draft.name.is_empty() {
                draft.name = Project::from_path(draft.path.clone()).name;
            }
            if draft.group.is_empty() {
                draft.group = "Proyectos".into();
            }
        }
        anyhow::ensure!(
            !draft.name.is_empty() && !draft.group.is_empty(),
            "Faltan nombre o grupo"
        );
        draft.subtitle = sheet.field("subtitle").trim().into();
        draft.notes_folder = sheet.field("notes").trim().into();
        anyhow::ensure!(
            Path::new(&draft.notes_folder)
                .components()
                .all(|c| matches!(
                    c,
                    std::path::Component::Normal(_) | std::path::Component::CurDir
                )),
            "Usa una carpeta relativa"
        );
        draft.icon = sheet.field("icon").into();
        draft.color = sheet.field("color").into();
        if let Some(i) = idx {
            self.workspace.projects[i] = draft;
        } else {
            self.workspace.projects.push(draft);
        }
        self.projects.draft = None;
        self.back();
        self.persist();
        if idx.is_none() {
            self.open_project(lab, self.workspace.projects.len() - 1);
        }
        Ok(())
    }
    pub fn open_project(&mut self, lab: &mut Lab, i: usize) {
        self.sessions = false;
        self.query.clear();
        self.offset = 0;
        self.workspace
            .collapsed
            .retain(|group| group != &self.workspace.projects[i].group);
        self.act(lab, A::Project(i));
    }
    pub fn favorite(&mut self, idx: usize) {
        let fav = &mut self.workspace.favorites;
        if fav.contains(&idx) {
            fav.retain(|i| *i != idx)
        } else {
            fav.push(idx)
        }
        self.persist();
    }
    pub fn fold(&mut self, p: Option<usize>) {
        let group = p
            .map(|i| self.workspace.projects[i].group.clone())
            .unwrap_or_else(|| "Favoritos".into());
        let list = &mut self.workspace.collapsed;
        if list.contains(&group) {
            list.retain(|g| g != &group)
        } else {
            list.push(group)
        }
        self.persist();
    }
    pub fn browse(&mut self, key: &'static str, dir: Option<PathBuf>) {
        let mut folder = dir.unwrap_or_else(|| {
            let s = self.sheets.last().map_or("", |s| s.field(key));
            let path = expand(s.lines().last().unwrap_or(""));
            if path.is_absolute() && path.is_dir() {
                path
            } else {
                profiles::home()
            }
        });
        if let Ok(p) = folder.canonicalize() {
            folder = p;
        }
        let Ok(entries) = folder.read_dir() else {
            self.error("No se puede leer esta carpeta");
            return;
        };
        let mut dirs = entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.path())
            .take(5000)
            .collect::<Vec<_>>();
        dirs.sort_by_cached_key(|p| {
            p.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase()
        });
        if let Some(parent) = folder.parent() {
            dirs.insert(0, parent.into());
        }
        let mut rows = vec![];
        for (i, p) in dirs.iter().enumerate() {
            let parent = folder.parent() == Some(p.as_path());
            let name = if parent {
                "Subir una carpeta".into()
            } else {
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            };
            rows.push(Field::action(
                name,
                if parent {
                    ico!("go-up")
                } else {
                    ico!("folder")
                },
                A::Folder(i),
            ));
        }
        let sheet = Sheet::new(
            Page::Browse(key),
            "Elegir carpeta",
            folder.display().to_string(),
            ico!("folder"),
            rows,
        )
        .searchable()
        .form("Usar carpeta");
        self.projects.dirs = dirs;
        self.projects.dir = folder;
        if self
            .sheets
            .last()
            .is_some_and(|s| s.page == Page::Browse(key))
        {
            self.back();
        }
        self.show(sheet);
    }
    pub fn folder(&mut self, idx: usize) {
        if let Some(Page::Browse(key)) = self.sheets.last().map(|s| s.page) {
            self.browse(key, Some(self.projects.dirs[idx].clone()));
        }
    }
    pub fn import_git(&mut self) {
        self.show(
            Sheet::new(
                Page::Roots,
                "Importar proyectos Git",
                "No se buscará nada hasta que concedas permiso en esta ventana.",
                ico!("git"),
                vec![
                    Field::multi("roots", "Carpetas", ""),
                    Field::action(
                        "Añadir otra carpeta…",
                        ico!("folder-new"),
                        A::Browse("roots"),
                    ),
                    Field::note("Una ruta por línea. Usa ⇧ Intro para separar carpetas.").hint(
                        "Solo se revisan las carpetas indicadas. Puedes cancelar la búsqueda.",
                    ),
                ],
            )
            .form("Permitir y buscar"),
        );
    }
    fn start_scan(&mut self) -> Result<()> {
        let roots = self
            .sheets
            .last()
            .unwrap()
            .field("roots")
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(expand)
            .collect::<Vec<_>>();
        let scan = self.projects.scan.clone();
        let prepared = scan.prepare(&json!(roots)).map_err(anyhow::Error::msg)?;
        let id = prepared["id"].as_u64().unwrap();
        let existing = json!(
            self.workspace
                .projects
                .iter()
                .map(|p| &p.path)
                .collect::<Vec<_>>()
        );
        let sender = self.jobs.sender.clone();
        let mut sheet = Sheet::new(
            Page::Scanning(id),
            "Buscando repositorios…",
            "Esc para cancelar",
            ico!("git"),
            vec![Field::note("Preparando carpetas")],
        );
        sheet.cancel = "Cancelar";
        self.show(sheet);
        thread::spawn(move || {
            let result = scan.scan(id, &existing);
            sender.post(move |d, _| d.scan_result(id, result));
        });
        let sender = self.jobs.sender.clone();
        let scan = self.projects.scan.clone();
        thread::spawn(move || {
            loop {
                thread::sleep(std::time::Duration::from_millis(250));
                let state = scan.status(id, false);
                if state.is_null() {
                    break;
                }
                sender.post(move |d, _| {
                    if let Some(s) = d.sheets.last_mut()
                        && s.page == Page::Scanning(id)
                    {
                        s.rows[0].label = format!(
                            "{} carpetas  ·  {} repositorios",
                            state["folders"], state["found"]
                        );
                    }
                });
            }
        });
        Ok(())
    }
    fn scan_result(&mut self, id: u64, result: std::result::Result<Value, String>) {
        if !self
            .sheets
            .last()
            .is_some_and(|s| s.page == Page::Scanning(id))
        {
            return;
        }
        self.back();
        let found = match result {
            Ok(data) => data,
            Err(e) => {
                self.error(e);
                return;
            }
        };
        self.projects.import.clear();
        let mut known = 0;
        for row in found["rows"].as_array().into_iter().flatten() {
            if row["known"] == true {
                known += 1;
            } else if let Ok(p) = serde_json::from_value(row["project"].clone()) {
                self.projects.import.push(p);
            }
        }
        let rows = self
            .projects
            .import
            .iter()
            .map(|p| Field::toggle("repo", &p.name, false).hint(p.path.display().to_string()))
            .collect::<Vec<_>>();
        let subtitle = format!(
            "{} nuevos  ·  {known} existentes  ·  {} omitidos",
            rows.len(),
            found["skipped"]
        );
        let mut sheet = Sheet::new(
            Page::Results,
            "Selecciona los proyectos",
            subtitle,
            ico!("git"),
            rows,
        )
        .searchable()
        .form("Importar");
        if sheet.rows.is_empty() {
            sheet.ok = "";
            sheet.rows.push(Field::note("No hay proyectos nuevos."));
            sheet.filter();
        }
        self.show(sheet);
    }
    pub fn cancel_scan(&self, id: u64) {
        self.projects.scan.status(id, true);
    }
    pub fn worktrees(&mut self, i: usize) {
        let path = self.workspace.projects[i].path.clone();
        let sender = self.jobs.sender.clone();
        self.show(Sheet::new(
            Page::Trees(i),
            "Ramas y worktrees",
            "Consultando Git…",
            ico!("branch"),
            vec![],
        ));
        thread::spawn(move || {
            let git = |args: &[&str]| {
                let out = std::process::Command::new("git")
                    .arg("-C")
                    .arg(&path)
                    .args(args)
                    .env("GIT_OPTIONAL_LOCKS", "0")
                    .env("GIT_TERMINAL_PROMPT", "0")
                    .output()
                    .ok()?;
                out.status
                    .success()
                    .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
            };
            let branch = git(&["branch", "--show-current"])
                .filter(|s| !s.is_empty())
                .or_else(|| git(&["rev-parse", "--short", "HEAD"]))
                .unwrap_or_else(|| "Sin rama".into());
            let mut dirs = vec![path.clone()];
            if let Some(out) = git(&["worktree", "list", "--porcelain", "-z"]) {
                for p in out
                    .split('\0')
                    .filter_map(|s| s.strip_prefix("worktree "))
                    .map(PathBuf::from)
                {
                    if p.is_dir() && !dirs.contains(&p) {
                        dirs.push(p);
                    }
                }
            }
            sender.post(move |d, _| {
                if d.sheets.last().is_some_and(|s| s.page == Page::Trees(i)) {
                    let rows = dirs
                        .iter()
                        .enumerate()
                        .map(|(j, p)| {
                            Field::action(
                                p.file_name().unwrap_or_default().to_string_lossy(),
                                ico!("folder"),
                                A::Worktree(j),
                            )
                            .hint(p.display().to_string())
                        })
                        .collect();
                    d.projects.worktrees = dirs;
                    d.back();
                    d.show(
                        Sheet::new(
                            Page::Trees(i),
                            "Ramas y worktrees",
                            branch,
                            ico!("branch"),
                            rows,
                        )
                        .searchable(),
                    );
                }
            });
        });
    }
    pub fn open_tree(&mut self, lab: &mut Lab, index: usize) {
        let path = self.projects.worktrees[index].clone();
        self.back();
        if let Some(i) = self.workspace.projects.iter().position(|p| p.path == path) {
            self.open_project(lab, i);
        } else {
            let mut p = Project::from_path(path);
            p.group = "Worktrees".into();
            self.workspace.projects.push(p);
            self.persist();
            self.open_project(lab, self.workspace.projects.len() - 1);
        }
    }
    pub fn submit_projects(&mut self, lab: &mut Lab, page: Page) -> Result<()> {
        match page {
            Page::Project(idx) => self.save_project(idx, lab)?,
            Page::Agent(i, saved) => self.finish_agent(i, false, saved),
            Page::RemoveAgent(i, saved) => self.finish_agent(Some(i), true, saved),
            Page::Browse(key) => {
                let text = self.projects.dir.display().to_string();
                self.back();
                if let Some(parent) = self.sheets.last_mut()
                    && let Some(f) = parent.rows.iter_mut().find(|f| f.key == key)
                    && let Control::Text(edit) = &mut f.control
                {
                    if key == "roots" && !edit.text.is_empty() {
                        edit.caret = edit.text.len();
                        edit.insert("\n");
                    } else {
                        edit.all = true;
                    }
                    edit.insert(&text);
                }
                self.projects.dirs.clear();
            }
            Page::Roots => self.start_scan()?,
            Page::Results => {
                let chosen = self
                    .sheets
                    .last()
                    .unwrap()
                    .rows
                    .iter()
                    .zip(&self.projects.import)
                    .filter(|(row, _)| row.value() == "yes")
                    .map(|(_, project)| project.clone())
                    .collect::<Vec<_>>();
                anyhow::ensure!(!chosen.is_empty(), "Marca algún proyecto");
                self.workspace.projects.extend(chosen);
                self.projects.import.clear();
                self.back();
                self.back();
                self.persist();
                self.sessions = false;
                self.query.clear();
            }
            _ => {}
        }
        Ok(())
    }
}

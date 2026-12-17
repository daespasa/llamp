//! Project actions and history use the same keyboard navigation and matching
//! as the other dialogs. A suggested command is inserted, never submitted.
use super::*;
use serde_json::json;
use std::path::Path;
impl Desk {
    fn actions(&self, lab: &Lab, p: usize) -> Vec<Field> {
        let mut rows = vec![
            Field::action("Nueva sesión", ico!("document-new"), A::Session(p)).hint("Alt N"),
            Field::action("Nueva terminal", ico!("utilities-terminal"), A::New(p)).hint("Ctrl ⇧ T"),
            Field::action(
                "Historial de comandos",
                ico!("document-open-recent"),
                A::History,
            )
            .hint("Ctrl R"),
            Field::action("Bloques de terminal", ico!("blocks"), A::Blocks).hint("Ctrl ⇧ E"),
            Field::action("Dividir o reunir paneles", ico!("view-dual"), A::Divide)
                .hint("Ctrl ⇧ D"),
            Field::action(
                "Explicar selección con Codex…",
                ico!("codex"),
                A::Explain(None),
            ),
            Field::action("Abrir Codex", ico!("codex"), A::Accounts(p)),
            Field::action(
                "Retomar conversación",
                ico!("document-open-recent"),
                A::StartAgent(p, None, true),
            ),
            Field::action(
                "Cuotas de Codex",
                ico!("codex"),
                A::Quotas(self.workspace.account()),
            ),
            Field::action(
                "Editar proyecto y agentes",
                ico!("document-edit"),
                A::EditProject(Some(p)),
            ),
            Field::action(
                "Nuevo flujo de trabajo",
                ico!("workflow"),
                A::EditFlow(p, None),
            ),
            Field::action("Dispositivos SSH y SFTP", ico!("server"), A::Devices).hint("Ctrl ⇧ S"),
            Field::action("Archivos del proyecto", ico!("tree"), A::Files).hint("Ctrl ⇧ L"),
            Field::action("Abrir archivo…", ico!("document-open"), A::PickFile).hint("Ctrl ⇧ O"),
            Field::action(
                "Abrir captura del portapapeles",
                ico!("image-x-generic"),
                A::Paste(crate::transfer::Kind::Image),
            )
            .hint("Ctrl Alt V"),
            Field::action(
                "Herramientas y cuentas",
                ico!("command"),
                A::Tool(tools::Tool::Open),
            )
            .hint("GitHub · GitLab · Jira · IA"),
            Field::action(
                "Notas de Obsidian",
                ico!("accessories-text-editor"),
                A::Notes(notes::Notes::Open),
            )
            .hint("Ctrl ⇧ N"),
            Field::action(
                "Conectar Obsidian",
                ico!("settings"),
                A::Notes(notes::Notes::Setup),
            ),
            Field::action("Navegador", ico!("web-browser"), A::Browser).hint("Ctrl ⇧ B"),
            Field::action("Buscar en Jira", ico!("issue"), A::Jira(jira::Jira::Open))
                .hint("Ctrl ⇧ J"),
            Field::action("Añadir proyecto", ico!("folder-new"), A::EditProject(None)),
            Field::action("Importar proyectos Git", ico!("git"), A::Import),
            Field::action("Ramas y worktrees", ico!("branch"), A::Trees(p)),
            Field::action("Perfil y preferencias", ico!("settings"), A::Preferences).hint("Ctrl ,"),
            Field::action("Acerca de Llamp", ico!("profile"), A::About)
                .hint("Versión, créditos y legal"),
            Field::action("Atajos de teclado", ico!("keyboard"), A::Help).hint("F1"),
            Field::action(
                if self.workspace.notifications {
                    "Desactivar avisos"
                } else {
                    "Activar avisos"
                },
                ico!("bell"),
                A::Alerts,
            ),
            Field::action(
                "Borrar historial del proyecto",
                ico!("user-trash"),
                A::ClearHistory,
            ),
        ];
        rows.extend(
            Self::project_commands(p)
                .into_iter()
                .map(|Entry(icon, label, action)| {
                    Field::action(label, icon, action).hint("Abrir en una terminal local")
                }),
        );
        rows.extend(self.device_actions(p, false));
        for (i, a) in self.workspace.projects[p].agents.iter().enumerate() {
            rows.push(
                Field::action(&a.name, ico!("profile"), A::StartAgent(p, Some(i), false))
                    .hint("Agente del proyecto"),
            );
        }
        for (i, project) in self.workspace.projects.iter().enumerate() {
            rows.push(
                Field::action(
                    &project.name,
                    projects::icon(&project.icon, ico!("folder")),
                    A::Project(i),
                )
                .hint(format!("Proyecto  ·  {}", project.group))
                .tint(projects::color(&project.color, TEXT)),
            );
        }
        for (i, t) in lab.tabs.iter().enumerate() {
            let (glyph, tint) = self.tab_icon(t, TEXT);
            rows.push(
                Field::action(&t.title, glyph, A::FocusSession(t.id))
                    .tint(tint)
                    .hint(format!("Sesión {}   ·   {}", i + 1, t.state_label())),
            );
        }
        rows
    }
    pub fn palette(&mut self, lab: &Lab, history: bool) {
        let t = &lab.tabs[lab.active];
        let p = self.project(lab);
        let id = t.id;
        self.generation += 1;
        let page = Page::Palette(self.generation, id);
        let project = self.workspace.projects[p].path.clone();
        let cwd = t.cwd().unwrap_or_else(|| project.clone());
        let rows = if history {
            vec![]
        } else {
            self.devices = self.inventory(p, true).0;
            self.actions(lab, p)
        };
        self.show(
            Sheet::new(
                page,
                if history {
                    "Historial del proyecto"
                } else {
                    "Paleta de comandos"
                },
                format!(
                    "{}   ·   Intro para elegir",
                    self.workspace.projects[p].name
                ),
                if history {
                    ico!("document-open-recent")
                } else {
                    ico!("command")
                },
                rows,
            )
            .searchable(),
        );
        self.task(move |ctx, sender| {
            let past = ctx.history(&project, if history { 1000 } else { 30 })?;
            let flows: Vec<flows::Flow> = if history {
                vec![]
            } else {
                serde_json::from_value(ctx.query(json!({"op":"flows","project":project}))?)?
            };
            let scripts = if history {
                vec![]
            } else {
                ctx.discover(cwd, true).to_vec()
            };
            sender.post(move |d, _| {
                let Some(sheet) = d.sheets.last_mut().filter(|s| s.page == page) else {
                    return;
                };
                let mut extra = Vec::new();
                d.flows = flows;
                for (i, (name, _)) in d.flows.iter().enumerate() {
                    extra.push(
                        Field::action(name, ico!("workflow"), A::Flow(p, i))
                            .hint("Flujo · Revisar antes de ejecutar"),
                    );
                }
                for label in scripts {
                    extra.push(
                        Field::action(label, ico!("system-run"), A::Insert(id))
                            .hint("Tarea detectada · Insertar sin ejecutar"),
                    );
                }
                for (value, timestamp) in past {
                    if extra.iter().any(|f| f.label == value) {
                        continue;
                    }
                    extra.push(
                        Field::action(value, ico!("document-open-recent"), A::Insert(id))
                            .hint(format!("Historial  ·  {}", quota::date(timestamp))),
                    );
                }
                if history && extra.is_empty() {
                    extra.push(Field::note(
                        "Aún no hay órdenes guardadas para este proyecto.",
                    ));
                }
                if !extra.is_empty() {
                    let at = sheet.rows.len().min(5);
                    sheet.rows.splice(at..at, extra);
                    let selected = sheet.selected;
                    sheet.filter();
                    sheet.selected = selected.min(sheet.visible.len().saturating_sub(1));
                    d.redraw = true;
                }
            });
            Ok(())
        });
    }
    pub fn insert(&mut self, lab: &Lab, id: u64) {
        if let Some(sheet) = self.sheets.last()
            && let Some(&i) = sheet.visible.get(sheet.selected)
        {
            let cmd = sheet.rows[i].label.clone();
            self.insert_command(lab, id, &cmd);
        }
    }
    pub fn insert_command(&mut self, lab: &Lab, id: u64, value: &str) {
        let t = &lab.tabs[lab.active];
        if t.id != id || value.chars().any(char::is_control) {
            return self.error("La sesión de destino ha cambiado");
        }
        let Some(q) = t.prompt_line() else {
            return self.error("Coloca el cursor al final de la orden en Bash");
        };
        if let Some(end) = value.strip_prefix(&q) {
            t.paste(end);
        } else {
            if !q.is_empty() {
                t.send(b"\x15");
            }
            t.paste(value);
        }
        self.dismiss();
    }
    pub fn clear_history(&mut self, p: usize) {
        self.show(
            Sheet::new(
                Page::ClearHistory(p),
                "Borrar historial del proyecto",
                format!(
                    "{}   ·   Se conservarán los flujos y la salida de terminal",
                    self.workspace.projects[p].name
                ),
                ico!("user-trash"),
                vec![],
            )
            .form("Borrar"),
        );
    }
    pub fn forget(&mut self, p: usize) {
        let project = self.workspace.projects[p].path.clone();
        self.task(move |ctx, sender| {
            ctx.query(json!({"op":"clear","project":project}))?;
            sender.post(move |d, _| {
                if d.sheets
                    .last()
                    .is_some_and(|s| s.page == Page::ClearHistory(p))
                {
                    d.dismiss();
                    d.message = "Historial local eliminado".into();
                }
            });
            Ok(())
        });
    }
}
impl engine::Context {
    fn history(&self, project: &Path, limit: i64) -> Result<Vec<(String, i64)>> {
        let mut stmt=self.db.prepare("SELECT cmd, stamp FROM history WHERE project=? ORDER BY stamp DESC,hits DESC,rowid DESC LIMIT ?")?;
        Ok(stmt
            .query_map(rusqlite::params![project.to_string_lossy(), limit], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
}

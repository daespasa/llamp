use super::*;
const VERSION: &str = env!("LLAMP_VERSION");
const LICENSES: [(&str, &str); 4] = [
    (
        "Inter · OFL",
        include_str!("../../../../public/assets/fonts/inter-OFL.txt"),
    ),
    (
        "JetBrains Mono · OFL",
        include_str!("../../../../public/assets/fonts/jetbrainsmono-OFL.txt"),
    ),
    (
        "Lucide · ISC y MIT",
        include_str!("../../../../public/assets/icons/LICENSE"),
    ),
    (
        "LobeHub · MIT",
        include_str!("../../../../public/assets/icons/LICENSE-lobehub"),
    ),
];
pub fn choices(items: &[&str]) -> Vec<(String, String)> {
    items.iter().map(|&s| (s.into(), s.into())).collect()
}
impl Desk {
    pub fn show(&mut self, sheet: Sheet) {
        self.hide_hint();
        self.edit = None;
        self.menu = None;
        self.message.clear();
        self.sheets.push(sheet);
        self.dirty = true;
        self.redraw = true;
    }
    pub fn back(&mut self) {
        if let Some(sheet) = self.sheets.pop() {
            match sheet.page {
                Page::Preferences => self.fonts.apply(&mut self.paint, &self.workspace),
                Page::Welcome if self.workspace.welcome => {
                    self.workspace.welcome = false;
                    self.persist();
                }
                Page::PickFile(_) => self.files.picker.clear(),
                Page::Jira(_) | Page::JiraResults(_) => {
                    self.jira.cancel.cancel();
                    if matches!(sheet.page, Page::Jira(_)) {
                        self.jira = Default::default()
                    }
                }
                Page::Notes(_) => {
                    self.library.cancel.cancel();
                    self.library = Default::default();
                }
                Page::Tools(_) => self.toolbox = Default::default(),
                Page::Provider => self.toolbox.commands.truncate(self.toolbox.initial),
                Page::Blocks => self.blocks.entries.clear(),
                Page::Trees(..) => self.close_trees(),
                Page::Scanning(id) => self.cancel_scan(id),
                _ => {}
            }
        }
        self.redraw = true;
        self.dirty = true;
    }
    pub fn dismiss(&mut self) {
        self.blocks.entries.clear();
        self.fonts.apply(&mut self.paint, &self.workspace);
        self.sheets.clear();
        self.close_trees();
        self.jira.cancel.cancel();
        self.jira = Default::default();
        if self.reader.as_ref().is_none_or(|r| r.notes.is_none()) {
            self.library.cancel.cancel();
            self.library = Default::default();
        }
        self.toolbox = Default::default();
        self.redraw = true;
        self.dirty = true;
    }
    pub fn error(&mut self, error: impl ToString) {
        if let Some(sheet) = self.sheets.last_mut() {
            sheet.error = error.to_string();
        } else {
            self.message = error.to_string();
        }
        self.dirty = true;
    }
    pub fn persist(&mut self) {
        if let Err(e) = self.save_profile() {
            self.error(e);
        }
    }
    pub fn prefs(&mut self, first: bool) {
        let w = &self.workspace;
        let accounts = w
            .profiles
            .iter()
            .map(|p| (p.name.clone(), p.name.clone()))
            .collect();
        let mut rows = vec![
            Field::text("nickname", "Nombre o apodo", &w.user),
            Field::choice("account", "Cuenta de Codex", &w.default_account, accounts),
            Field::choice(
                "font",
                "Tamaño del terminal",
                &w.font.to_string(),
                (8..=26)
                    .map(|i| (i.to_string(), format!("{i} pt")))
                    .collect(),
            ),
            Field::choice(
                "accent",
                "Color del cursor",
                &w.accent,
                choices(&["Menta", "Cielo", "Lavanda", "Melocotón"]),
            ),
            Field::toggle("restore", "Reabrir proyectos al iniciar", w.restore),
            Field::toggle(
                "notifications",
                "Notificaciones del escritorio",
                w.notifications,
            ),
        ];
        if !first {
            rows.push(Field::toggle(
                "all_tabs",
                "Pestañas de todos los proyectos",
                w.all_tabs,
            ));
            rows.push(Field::toggle(
                "reduce_motion",
                "Reducir movimiento",
                w.reduce_motion,
            ));
            rows.insert(
                3,
                Field::choice(
                    "terminal_font",
                    "Fuente del terminal",
                    &w.terminal_font,
                    self.fonts.choices(true, &w.terminal_font),
                ),
            );
            rows.insert(
                4,
                Field::choice(
                    "interface_font",
                    "Fuente de la interfaz",
                    &w.interface_font,
                    self.fonts.choices(false, &w.interface_font),
                ),
            );
        }
        rows.push(
            Field::action(
                "Herramientas y cuentas",
                ico!("command"),
                A::Tool(tools::Tool::Open),
            )
            .hint("GitHub · GitLab · Jira · IA"),
        );
        rows.push(
            Field::action(
                "Conectar Obsidian",
                ico!("accessories-text-editor"),
                A::Notes(notes::Notes::Setup),
            )
            .hint(
                w.vault
                    .as_deref()
                    .map_or_else(|| "Elegir bóveda".into(), |v| v.display().to_string()),
            ),
        );
        if !first {
            rows.push(
                Field::action("Cuotas visibles", ico!("llamp-gauge"), A::QuotaSettings)
                    .hint("Elige las cuentas y periodos que aparecen en la barra lateral"),
            );
        }
        if first {
            rows.push(
                Field::action("Importar proyectos Git…", ico!("git"), A::Import)
                    .hint("Elige las carpetas en las que quieres buscar"),
            );
        }
        let mut sheet = Sheet::new(
            if first {
                Page::Welcome
            } else {
                Page::Preferences
            },
            if first {
                "Te damos la bienvenida a Llamp"
            } else {
                "Perfil y preferencias"
            },
            if first {
                "Elige cómo empezar. Puedes cambiarlo después en tu perfil."
            } else {
                "Los cambios se guardan en este equipo.  ·  Ctrl S para guardar"
            },
            ico!("settings"),
            rows,
        )
        .form(if first { "Empezar" } else { "Guardar" });
        if first {
            sheet.cancel = "Saltar";
        }
        self.show(sheet);
    }
    pub fn about(&mut self) {
        let mut rows = vec![
            Field::note("Daniel Espasa · @daespasa")
                .hint("Rust · Alacritty · X11 · WebKitGTK bajo petición"),
            Field::note("Tus proyectos y preferencias se guardan en este equipo.")
                .hint("Los agentes, Jira y las conexiones remotas usan sus propios servicios."),
            Field::note("Avisos de las fuentes y los iconos")
                .hint("Esta edición no incluye una licencia general de distribución."),
        ];
        for (i, (name, _)) in LICENSES.iter().enumerate() {
            rows.push(Field::action(*name, ico!("file"), A::License(i)));
        }
        self.show(Sheet::new(
            Page::About,
            "Llamp",
            if cfg!(feature = "packaged") {
                format!("Versión {VERSION} · Linux · Rust")
            } else {
                format!("Versión {VERSION} · Linux · Edición experimental")
            },
            ico!("profile"),
            rows,
        ));
    }
    pub fn text_page(&mut self, title: &str, subtitle: &str, content: &str) {
        let mut lines = Vec::new();
        for line in content.lines() {
            let mut rest = line;
            while rest.chars().nth(64).is_some() {
                let at = rest.char_indices().nth(64).unwrap().0;
                let cut = rest[..at].rfind(' ').filter(|&i| i > 0).unwrap_or(at);
                lines.push(Field::note(&rest[..cut]));
                rest = rest[cut..].trim_start();
            }
            lines.push(Field::note(rest));
        }
        self.show(Sheet::new(Page::Text, title, subtitle, ico!("file"), lines).searchable());
    }
    pub fn license(&mut self, i: usize) {
        let (name, text) = LICENSES[i];
        self.text_page(name, "Créditos y legal", text)
    }
    pub fn help(&mut self) {
        let mut rows = vec![];
        for (title, hint) in [
            (
                "Nueva sesión · Nueva terminal · Cerrar pestaña",
                "Alt N   ·   Ctrl ⇧ T   ·   Ctrl ⇧ W",
            ),
            (
                "Cambiar entre todas las sesiones · Renombrar",
                "Ctrl Tab   ·   Ctrl ⇧ Tab   ·   F2",
            ),
            (
                "Cambiar entre las pestañas visibles",
                "Ctrl Av Pág   ·   Ctrl Re Pág",
            ),
            (
                "Paleta de comandos · Historial del proyecto",
                "Ctrl P o Ctrl ⇧ P   ·   Ctrl R",
            ),
            (
                "Bloques de terminal · Agentes del proyecto",
                "Ctrl ⇧ E   ·   Alt 1–3",
            ),
            (
                "Obsidian · Abrir nota en la aplicación",
                "Ctrl ⇧ N   ·   Ctrl Intro",
            ),
            ("Navegador", "Ctrl ⇧ B"),
            ("Buscar en Jira", "Ctrl ⇧ J"),
            ("Dispositivos SSH y SFTP", "Ctrl ⇧ S"),
            (
                "Árbol de archivos · Abrir archivo",
                "Ctrl ⇧ L   ·   Ctrl ⇧ O",
            ),
            (
                "Visor · Buscar, Markdown o texto, volver",
                "Ctrl F   ·   M   ·   Esc",
            ),
            ("Dividir o reunir los paneles", "Ctrl ⇧ D"),
            (
                "Buscar en la terminal · Siguiente o anterior",
                "Ctrl ⇧ F   ·   Intro   ·   ⇧ Intro",
            ),
            (
                "Copiar · Pegar · Seleccionar todo",
                "Ctrl ⇧ C   ·   Ctrl ⇧ V   ·   Ctrl ⇧ A",
            ),
            (
                "Mostrar barra lateral · Buscar proyectos",
                "Ctrl B   ·   Ctrl K",
            ),
            (
                "Aumentar · Reducir · Restablecer tamaño",
                "Ctrl +   ·   Ctrl -   ·   Ctrl 0",
            ),
            ("Principio o final del historial", "⇧ Inicio   ·   ⇧ Fin"),
            ("Perfil y preferencias · Guardar", "Ctrl ,   ·   Ctrl S"),
            (
                "Mover el foco · Cambiar opción · Cerrar",
                "Tab   ·   ← →   ·   Esc",
            ),
            ("Cerrar la aplicación", "Ctrl ⇧ Q"),
        ] {
            rows.push(Field::note(title).hint(hint));
        }
        self.show(
            Sheet::new(
                Page::Help,
                "Atajos de teclado",
                "Busca por acción o combinación",
                ico!("keyboard"),
                rows,
            )
            .searchable(),
        )
    }
    pub fn submit(&mut self, lab: &mut Lab) {
        let Some(sheet) = self.sheets.last() else {
            return;
        };
        match sheet.page {
            Page::QuotaSettings => self.save_quotas(false),
            Page::RemoveTool(i) => {
                if let Err(e) = self.register_tool(Some(i)) {
                    self.error(e)
                }
            }
            Page::RegisterTool => {
                if let Err(e) = self.register_tool(None) {
                    self.error(e)
                }
            }
            Page::SwitchAccount(i) => {
                if let Err(e) = self.tool(lab, tools::Tool::Run(i)) {
                    self.error(e)
                }
            }
            Page::Browser => self.submit_web(browser::Target::Panel),
            Page::Jira(_) => self.jira_search(),
            Page::Vault | Page::DisconnectVault => {
                if let Err(e) = self.save_vault(lab, sheet.page == Page::DisconnectVault) {
                    self.error(e)
                }
            }
            Page::Image(n, p) => self.attach_image(lab, n, p),
            Page::PickFile(_) => self.picked_path(lab),
            Page::Flow(p, i) => self.run_flow(lab, p, i),
            Page::EditFlow(p, index) => self.save_flow(p, index, false),
            Page::DeleteFlow(p, i) => self.save_flow(p, Some(i), true),
            Page::EditDevice(idx) => {
                if let Err(e) = self.store_device(lab, idx) {
                    self.error(e)
                }
            }
            Page::RemoveDevice(i) => {
                if let Some(at) = self.devices[i].saved {
                    self.workspace.devices.remove(at);
                }
                self.reload_devices(lab);
            }
            Page::ClearHistory(p) => self.forget(p),
            Page::Explain(p) => {
                if let Err(e) = self.send_error(lab, p) {
                    self.error(e)
                }
            }
            Page::Preferences | Page::Welcome => {
                let w = &mut self.workspace;
                w.user = sheet.field("nickname").trim().chars().take(36).collect();
                w.default_account = sheet.field("account").into();
                w.font = sheet
                    .field("font")
                    .parse::<u16>()
                    .unwrap_or(12)
                    .clamp(8, 26);
                w.accent = sheet.field("accent").into();
                w.restore = sheet.on("restore");
                w.notifications = sheet.on("notifications");
                if sheet.page == Page::Preferences {
                    w.terminal_font = sheet.field("terminal_font").into();
                    w.interface_font = sheet.field("interface_font").into();
                    w.all_tabs = sheet.on("all_tabs");
                    w.reduce_motion = sheet.on("reduce_motion");
                }
                w.welcome = false;
                lab.font = w.font;
                lab.cursor = w.cursor();
                self.back();
                if let Err(e) = self.remember(lab) {
                    self.error(e);
                }
            }
            page => {
                if let Err(e) = self.submit_projects(lab, page) {
                    self.error(e)
                }
            }
        }
    }
}

//! Optional CLIs. Detection only reads local metadata. Every command, including
//! a provider's login or status check, requires a deliberate UI action.
use super::*;
use anyhow::{Context, ensure};
use serde_json::{Value, json};
use std::path::Path;
use termy_quota::{profiles, tools};
use workspace::Account;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Open,
    GitStatus(usize),
    Cerebro(usize),
    Refresh,
    Register,
    Remove(usize),
    Run(usize),
    Switch(usize),
    Login(usize),
    Provider(Provider),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    GitHub,
    GitLab,
    Jira,
}
use Provider::*;
impl Provider {
    fn details(self) -> (&'static str, &'static str, &'static str, Icon) {
        match self {
            GitHub => ("GitHub", "gh", "github", ico!("git")),
            GitLab => ("GitLab", "glab", "gitlab", ico!("branch")),
            Jira => ("Jira", "acli", "jira", ico!("issue")),
        }
    }
    fn commands(self) -> &'static [(&'static str, &'static [&'static str])] {
        match self {
            GitHub => &[
                ("Estado", &["auth", "status"]),
                ("Iniciar sesión", &["auth", "login", "--web"]),
                ("Cambiar cuenta activa", &["auth", "switch"]),
                ("Repositorios", &["repo", "list", "--limit", "50"]),
                ("Pull requests", &["pr", "status"]),
            ],
            GitLab => &[
                ("Estado", &["auth", "status"]),
                ("Iniciar sesión", &["auth", "login"]),
                ("Repositorios", &["repo", "list"]),
                ("Merge requests", &["mr", "list"]),
            ],
            Jira => &[
                ("Estado", &["jira", "auth", "status"]),
                ("Iniciar sesión", &["jira", "auth", "login", "--web"]),
                (
                    "Mis incidencias pendientes",
                    &[
                        "jira",
                        "workitem",
                        "search",
                        "--jql",
                        "assignee = currentUser() AND resolution = Unresolved ORDER BY updated DESC",
                        "--limit",
                        "50",
                    ],
                ),
            ],
        }
    }
}
#[derive(Default)]
pub struct Inventory {
    pub commands: Vec<Program>,
    pub initial: usize,
    names: [String; 3],
}
impl Inventory {
    fn entry(&mut self, program: Program, name: &str, icon: Icon, hint: &str) -> Field {
        let i = self.commands.len();
        self.commands.push(program);
        Field::action(name, icon, A::Tool(Tool::Run(i))).hint(hint)
    }
}
fn names(info: &Value, key: &str) -> String {
    info[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}
fn binary(name: &str) -> Option<std::path::PathBuf> {
    profiles::paths()
        .into_iter()
        .map(|p| p.join(name))
        .find(|p| tools::executable(p))
}
fn manual_tool(name: &str, path: &str, others: &[Value]) -> Result<Value> {
    let path = projects::expand(path);
    ensure!(
        tools::executable(&path),
        "Indica la ruta absoluta de un ejecutable local"
    );
    ensure!(
        !others
            .iter()
            .any(|m| m["path"].as_str().map(Path::new) == Some(path.as_path())),
        "Ya has añadido esta herramienta"
    );
    let display = if name.trim().is_empty() {
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Herramienta")
    } else {
        name.trim()
    };
    ensure!(
        display.chars().count() <= 64 && !display.chars().any(char::is_control),
        "Usa un nombre de hasta 64 caracteres"
    );
    Ok(json!({"name":display,"path":path}))
}
impl Desk {
    fn open_tools(&mut self, refresh: bool) {
        if refresh
            && self
                .sheets
                .last()
                .is_some_and(|s| matches!(s.page, Page::Tools(_)))
        {
            self.back()
        }
        self.generation += 1;
        let page = Page::Tools(self.generation);
        let title = "Herramientas y cuentas";
        self.show(Sheet::new(
            page,
            title,
            "Buscando clientes locales…",
            ico!("command"),
            vec![],
        ));
        let manual = self.workspace.manual.clone();
        let jobs = self.jobs.sender.clone();
        thread::spawn(move || {
            let info = profiles::scan();
            let programs = tools::detect(
                manual
                    .into_iter()
                    .filter_map(|m| serde_json::from_value(m).ok())
                    .collect(),
            );
            let profiles = Account::discover();
            let clients = [
                "claude",
                "gemini",
                "opencode",
                "copilot",
                "qwen",
                "aider",
                "ollama",
                "kilo",
                "cursor-agent",
                "cn",
                "cline",
                "agy",
            ]
            .into_iter()
            .filter_map(|n| binary(n).map(|p| (n, p)))
            .collect::<Vec<_>>();
            jobs.post(move |d, lab| {
                if d.sheets.last().is_none_or(|s| s.page != page) {
                    return;
                }
                d.back();
                d.rescan_accounts(lab, profiles);
                let mut inv = Inventory::default();
                let mut rows = vec![];
                for service in [GitHub, GitLab, Jira] {
                    let (name, cmd, key, icon) = service.details();
                    let accounts = names(&info, key);
                    let status = if info["tools"][cmd] != true {
                        format!("{cmd} sin instalar")
                    } else if accounts.is_empty() {
                        format!("{cmd} disponible")
                    } else {
                        accounts.clone()
                    };
                    inv.names[service as usize] = accounts;
                    rows.push(
                        Field::action(name, icon, A::Tool(Tool::Provider(service))).hint(status),
                    )
                }
                for (i, p) in d.workspace.profiles.iter().enumerate() {
                    let state = if p.program.is_none() {
                        "Sin ejecutable"
                    } else {
                        "Iniciar sesión"
                    };
                    rows.push(
                        Field::action(
                            format!("Codex · {}", p.name),
                            ico!("codex"),
                            A::Tool(Tool::Login(i)),
                        )
                        .hint(state)
                        .tint(d.workspace.account_color(i)),
                    );
                }
                rows.push(Field::action(
                    "Añadir herramienta local",
                    ico!("list-add"),
                    A::Tool(Tool::Register),
                ));
                rows.push(
                    Field::action(
                        "Actualizar detección",
                        ico!("view-refresh"),
                        A::Tool(Tool::Refresh),
                    )
                    .hint("Solo este equipo"),
                );
                for (alias, path) in clients {
                    let mut agent = Program::new(path, alias);
                    agent.agent = true;
                    rows.push(inv.entry(
                        agent,
                        &format!("Abrir {alias}"),
                        ico!("utilities-terminal"),
                        "Terminal del proyecto",
                    ));
                }
                for (i, m) in d.workspace.manual.iter().enumerate() {
                    if let (Some(name), Some(path)) = (m["name"].as_str(), m["path"].as_str()) {
                        rows.push(inv.entry(
                            Program::new(path, name),
                            &format!("Abrir {name}"),
                            ico!("utilities-terminal"),
                            path,
                        ));
                        rows.push(
                            Field::action(
                                format!("Quitar {name}"),
                                ico!("user-trash"),
                                A::Tool(Tool::Remove(i)),
                            )
                            .hint("Solo el acceso"),
                        );
                    }
                }
                for client in programs.as_array().into_iter().flatten() {
                    if let Some(name) = client["name"].as_str() {
                        let aliases = names(client, "aliases");
                        rows.push(Field::note(name).hint(if aliases.is_empty() {
                            "Detectado".into()
                        } else {
                            aliases
                        }))
                    }
                }
                inv.initial = inv.commands.len();
                d.toolbox = inv;
                d.show(
                    Sheet::new(
                        page,
                        title,
                        "Clientes, perfiles y extensiones locales",
                        ico!("command"),
                        rows,
                    )
                    .searchable(),
                )
            });
        });
    }
    fn rescan_accounts(&mut self, lab: &mut Lab, mut next: Vec<Account>) {
        let w = &mut self.workspace;
        // A running PTY retains the account it was launched with even if the
        // wrapper disappears or another profile is inserted before it.
        for t in &mut lab.tabs {
            if let Some(i) = t.account {
                let old = &w.profiles[i];
                let idx = next
                    .iter()
                    .position(|p| p.name == old.name)
                    .unwrap_or_else(|| {
                        let mut account = old.clone();
                        account.program = None;
                        next.push(account);
                        next.len() - 1
                    });
                t.account = Some(idx)
            }
        }
        let current = w.profiles.get(w.account());
        if next.iter().all(|p| p.name != w.default_account)
            || current.is_some_and(|a| a.program.is_none()) && next[0].name == "codex-work"
        {
            w.default_account = next[0].name.clone()
        }
        w.profiles = next;
        for sheet in &mut self.sheets {
            if let Some(row) = sheet.rows.iter_mut().find(|row| row.key == "account") {
                let selected = row.value();
                let active = if w.profiles.iter().any(|a| a.name == selected) {
                    selected
                } else {
                    &w.default_account
                };
                *row = Field::choice(
                    "account",
                    "Cuenta de Codex",
                    active,
                    w.profiles
                        .iter()
                        .map(|a| (a.name.clone(), a.name.clone()))
                        .collect(),
                );
            }
        }
        self.hover = A::None;
        self.watch_quota();
    }
    fn service(&mut self, service: Provider) {
        let (name, cmd, _, icon) = service.details();
        let mut rows = vec![];
        if let Some(path) = binary(cmd) {
            for &(label, args) in service.commands() {
                let mut program = Program::new(path.clone(), format!("{name} · {label}"));
                program.retain = true;
                for arg in args {
                    program.arg(*arg)
                }
                let hint = if args == ["auth", "switch"] {
                    "Afecta también a gh fuera de Llamp".to_string()
                } else {
                    format!("{cmd} {}", args.join(" "))
                };
                let i = self.toolbox.commands.len();
                let mut entry = self.toolbox.entry(program, label, icon, &hint);
                if args == ["auth", "switch"] {
                    entry.control = sheet::Control::Action(A::Tool(Tool::Switch(i)))
                }
                rows.push(entry)
            }
        } else {
            rows.push(
                Field::note(format!("No se ha encontrado {cmd}"))
                    .hint("Instala el cliente oficial"),
            );
            rows.push(Field::action(
                "Actualizar detección",
                ico!("view-refresh"),
                A::Tool(Tool::Refresh),
            ));
        }
        let names = &self.toolbox.names[service as usize];
        let sub = if names.is_empty() {
            format!("Las credenciales las gestiona {cmd}")
        } else {
            format!("Cuentas locales · {names}")
        };
        self.show(Sheet::new(Page::Provider, name, sub, icon, rows))
    }
    pub(super) fn project_commands(p: usize) -> Vec<Entry> {
        let mut items = vec![Entry(
            ico!("git"),
            "Estado Git".into(),
            A::Tool(Tool::GitStatus(p)),
        )];
        if profiles::program("cerebro").is_some_and(|path| tools::executable(&path)) {
            items.push(Entry(
                ico!("accessories-dictionary"),
                "Cerebro".into(),
                A::Tool(Tool::Cerebro(p)),
            ));
        }
        items
    }
    fn launch_tool(&mut self, lab: &mut Lab, p: usize, mut program: Program) -> Result<()> {
        program.retain = true;
        ensure!(
            tools::executable(&program.executable),
            "El ejecutable ya no está disponible"
        );
        let mut warning = None;
        let mut session_settings = None;
        if self.workspace.claude_usage
            && program.agent
            && program.title == "claude"
            && program.args.is_empty()
            && program
                .executable
                .file_name()
                .is_some_and(|s| s == "claude")
        {
            match quota::for_session(self.workspace.projects[p].root()) {
                Ok(file) => {
                    program.arg("--settings");
                    program.arg(file.path());
                    session_settings = Some(file);
                }
                Err(err) => warning = Some(format!("Claude sin lectura de cuotas · {err}")),
            }
        }
        lab.launch(
            p,
            Some(self.workspace.projects[p].root().to_owned()),
            Some(program),
        )?;
        lab.tabs[lab.active].provider_settings = session_settings;
        self.dismiss();
        if let Some(err) = warning {
            self.message = err;
        }
        Ok(())
    }
    pub fn tool(&mut self, lab: &mut Lab, op: Tool) -> Result<()> {
        match op {
            Tool::Open => self.open_tools(false),
            Tool::GitStatus(p) => {
                let mut cmd = Program::new(
                    profiles::program("git").context("No se encontró Git")?,
                    "Estado Git",
                );
                for part in ["--no-pager", "-c", "core.fsmonitor=false", "status", "-sb"] {
                    cmd.arg(part);
                }
                cmd.env.push(("GIT_OPTIONAL_LOCKS", "0".into()));
                self.launch_tool(lab, p, cmd)?;
            }
            Tool::Cerebro(p) => {
                let mut cmd = Program::new(
                    profiles::program("cerebro").context("No se encontró Cerebro")?,
                    "Cerebro",
                );
                cmd.arg("context");
                self.launch_tool(lab, p, cmd)?;
            }
            Tool::Refresh => {
                if self.sheets.last().is_some_and(|s| s.page == Page::Provider) {
                    self.back()
                }
                self.open_tools(true);
            }
            Tool::Provider(p) => self.service(p),
            Tool::Register => self.show(
                Sheet::new(
                    Page::RegisterTool,
                    "Añadir herramienta local",
                    "Se ejecutará solo cuando la abras.",
                    ico!("utilities-terminal"),
                    vec![
                        Field::text("exe", "Ejecutable", ""),
                        Field::text("name", "Nombre opcional", ""),
                        Field::action("Elegir archivo…", ico!("document-open"), A::PickFile),
                    ],
                )
                .form("Añadir"),
            ),
            Tool::Remove(i) => self.show(
                Sheet::new(
                    Page::RemoveTool(i),
                    "Quitar acceso",
                    "El ejecutable se quedará en el disco.",
                    ico!("user-trash"),
                    vec![Field::note(
                        self.workspace.manual[i]["name"]
                            .as_str()
                            .unwrap_or_default(),
                    )],
                )
                .form("Quitar"),
            ),
            Tool::Switch(i) => self.show(
                Sheet::new(
                    Page::SwitchAccount(i),
                    "Cambiar cuenta de GitHub",
                    "Se abrirá el selector de GitHub CLI.",
                    ico!("git"),
                    vec![Field::note(
                        "La selección cambia la cuenta activa también fuera de Llamp.",
                    )],
                )
                .form("Continuar"),
            ),
            Tool::Run(i) => {
                let program = self
                    .toolbox
                    .commands
                    .get(i)
                    .context("Actualiza la detección")?
                    .clone();
                self.launch_tool(lab, self.project(lab), program)?;
            }
            Tool::Login(i) => {
                let mut program = self.workspace.codex(i, None, false, None)?;
                program.arg("login");
                program.retain = true;
                self.launch_tool(lab, self.project(lab), program)?;
            }
        }
        Ok(())
    }
    pub fn register_tool(&mut self, index: Option<usize>) -> Result<()> {
        if let Some(i) = index {
            self.workspace.manual.remove(i);
        } else {
            let page = self.sheets.last().unwrap();
            let item = manual_tool(
                page.field("name"),
                page.field("exe"),
                &self.workspace.manual,
            )?;
            self.workspace.manual.push(item)
        }
        self.back();
        self.persist();
        self.open_tools(true);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_commands_require_explicit_executables() {
        let bin = std::env::current_exe().unwrap();
        let path = bin.to_str().unwrap();
        let record = manual_tool("Local", path, &[]).unwrap();
        assert_eq!(record["name"], "Local");
        assert!(manual_tool("Other", path, &[record]).is_err());
        assert!(manual_tool("Demo", "relative; echo hello", &[]).is_err());
        assert!(manual_tool("Demo", "/tmp", &[]).is_err());
    }
}

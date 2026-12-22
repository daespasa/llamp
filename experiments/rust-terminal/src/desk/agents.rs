//! Codex launch settings are scoped to one PTY. The selector in New Session
//! never overwrites the preferred profile saved in Preferences.
use super::*;
use std::path::Path;
use workspace::Agent;
impl Workspace {
    pub fn account_color(&self, index: usize) -> u32 {
        Self::profile_color(&self.profiles[index].name, index)
    }
    pub fn profile_color(name: &str, index: usize) -> u32 {
        match name {
            "codex-work" => MINT,
            "codex-personal" => 0xb89afc,
            "codex" => 0x8dbdff,
            _ => [0xffaf84, 0xeb97bf, 0x82d0ff, 0xe7d279][index % 4],
        }
    }
    pub fn codex(
        &self,
        i: usize,
        agent: Option<&Agent>,
        resume: bool,
        image: Option<&Path>,
    ) -> Result<Program> {
        let profile = &self.profiles[i];
        let exe = profile
            .program
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No se ha encontrado Codex en el equipo"))?;
        let title = agent.map_or_else(|| profile.name.clone(), |a| a.name.clone());
        let mut cmd = Program::new(exe, title);
        cmd.account = Some(i);
        // Wrapper scripts own their environment. The bare CLI needs the
        // selected profile root, even if Llamp was started from another CLI.
        if exe.file_name().is_some_and(|n| n == "codex") {
            cmd.env
                .push(("CODEX_HOME", profile.root.clone().into_os_string()));
        }
        if let Some(agent) = agent {
            if !agent.model.is_empty() {
                cmd.arg("--model");
                cmd.arg(&agent.model);
            }
            for (key, value) in [
                ("developer_instructions", &agent.prompt),
                ("model_reasoning_effort", &agent.effort),
            ] {
                if !value.is_empty() {
                    cmd.arg("-c");
                    cmd.arg(format!("{key}={}", serde_json::to_string(value)?));
                }
            }
        }
        if let Some(file) = image {
            cmd.arg("--image");
            cmd.arg(file);
        }
        if resume {
            cmd.arg("resume");
        }
        Ok(cmd)
    }
}
impl Desk {
    pub fn tab_icon(&self, tab: &Tab, base: u32) -> (Icon, u32) {
        if let Some((device, _)) = &tab.device {
            return (
                projects::icon(&device.icon, ico!("server")),
                projects::color(&device.color, base),
            );
        }
        let color = tab
            .account
            .map_or(0x9bc7ff, |i| self.workspace.account_color(i));
        match tab.activity.workload {
            Workload::Codex => (ico!("codex"), color),
            Workload::Claude => (ico!("command"), 0xefab91),
            Workload::Gemini => (ico!("command"), 0xa2b9ff),
            Workload::OpenCode | Workload::Agent => (ico!("command"), MINT),
            Workload::Ssh | Workload::Sftp => (ico!("server"), base),
            Workload::Git => (ico!("git"), base),
            Workload::Node | Workload::Cargo | Workload::Python | Workload::Build => {
                (ico!("system-run"), base)
            }
            Workload::Editor => (ico!("accessories-text-editor"), base),
            Workload::Shell | Workload::Command => (ico!("utilities-terminal"), base),
        }
    }
    pub fn new_session(&mut self, p: usize) {
        self.devices = self.inventory(p, false).0;
        let w = &self.workspace;
        let project = &w.projects[p];
        let accounts = w
            .profiles
            .iter()
            .map(|a| (a.name.clone(), a.name.clone()))
            .collect();
        let mut rows = vec![
            Field::action("Terminal", ico!("utilities-terminal"), A::New(p)).hint("Ctrl ⇧ T"),
            Field::choice("account", "Cuenta de Codex", &w.default_account, accounts),
            Field::action("Codex", ico!("codex"), A::StartAgent(p, None, false))
                .tint(w.account_color(w.account()))
                .hint(self.brief(w.account())),
            Field::action(
                "Retomar conversación",
                ico!("document-open-recent"),
                A::StartAgent(p, None, true),
            ),
        ];
        rows.extend(self.device_actions(p, true));
        for (i, a) in project.agents.iter().enumerate() {
            let model = if a.model.is_empty() {
                "Predeterminado"
            } else {
                &a.model
            };
            let key = if i < 3 {
                format!("  ·  Alt {}", i + 1)
            } else {
                String::new()
            };
            rows.push(
                Field::action(&a.name, ico!("profile"), A::StartAgent(p, Some(i), false))
                    .hint(format!("{model}  ·  {}{key}", a.effort)),
            );
        }
        rows.push(Field::action(
            "Nuevo agente",
            ico!("list-add"),
            A::QuickAgent(p, None),
        ));
        rows.push(Field::action(
            "Editar proyecto y agentes",
            ico!("document-edit"),
            A::EditProject(Some(p)),
        ));
        self.show(Sheet::new(
            Page::Session,
            &project.name,
            project.checkout.as_ref().map_or_else(
                || {
                    "Nueva sesión   ·   Cambiar la cuenta aquí solo afecta a esta sesión"
                        .to_string()
                },
                |c| format!("{}  ·  {}", c.branch, c.path.display()),
            ),
            ico!("document-new"),
            rows,
        ));
    }
    pub fn accounts(&mut self, p: usize) {
        let rows = self
            .workspace
            .profiles
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let label = if i == self.workspace.account() {
                    "Preferida"
                } else {
                    ""
                };
                let mut row = Field::action(&a.name, ico!("codex"), A::Agent(p, i))
                    .tint(self.workspace.account_color(i))
                    .hint(
                        [label, &self.brief(i)]
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join("   ·   "),
                    );
                row.ring = Some(self.account_ring(i));
                row
            })
            .collect();
        self.show(Sheet::new(
            Page::Session,
            "Abrir Codex",
            format!(
                "{}  ·  Solo para esta sesión",
                self.workspace.projects[p].name
            ),
            ico!("codex"),
            rows,
        ));
    }
    pub fn chosen_account(&self) -> usize {
        self.sheets
            .last()
            .and_then(|s| {
                self.workspace
                    .profiles
                    .iter()
                    .position(|a| a.name == s.field("account"))
            })
            .unwrap_or_else(|| self.workspace.account())
    }
    pub fn start_agent(&mut self, lab: &mut Lab, p: usize, j: Option<usize>, resume: bool) {
        let project = &self.workspace.projects[p];
        let agent = j.and_then(|j| project.agents.get(j));
        let result = self
            .workspace
            .codex(self.chosen_account(), agent, resume, None)
            .and_then(|cmd| lab.launch(p, Some(project.root().to_owned()), Some(cmd)));
        match result {
            Ok(()) => self.dismiss(),
            Err(e) => self.error(e),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bare_cli_isolates_account_and_passes_verbatim_args() {
        let w = Workspace {
            profiles: vec![workspace::Account {
                name: "codex-personal".into(),
                root: "/home/test/.codex-personal".into(),
                program: Some("/usr/bin/codex".into()),
            }],
            ..Default::default()
        };
        let a = Agent {
            name: "QA".into(),
            prompt: "line 1\n\"$(echo x)\"".into(),
            model: "test".into(),
            ..Default::default()
        };
        let cmd = w
            .codex(0, Some(&a), true, Some(Path::new("/a b.png")))
            .unwrap();
        assert_eq!(cmd.env[0].0, "CODEX_HOME");
        assert_eq!(cmd.env[0].1, "/home/test/.codex-personal");
        assert_eq!(
            cmd.args,
            [
                "--model",
                "test",
                "-c",
                "developer_instructions=\"line 1\\n\\\"$(echo x)\\\"\"",
                "-c",
                "model_reasoning_effort=\"medium\"",
                "--image",
                "/a b.png",
                "resume"
            ]
        );
    }
}

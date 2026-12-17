//! Jira reader. Make the query visible before crossing the network and never
//! bring tokens from either acli or the optional reviewed reader into Llamp.
use super::*;
use crate::connect::{Cancel, Settings, local_file};
use anyhow::{Context, ensure};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::process::Command;
use termy_quota::{issues, profiles};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Jira {
    Open,
    Entry(usize),
    Copy(usize, bool),
    Visit(usize),
}
#[derive(Default)]
pub struct Issues {
    pub cancel: Cancel,
    rows: Vec<Ticket>,
    settings: Settings,
}
struct Ticket {
    key: String,
    title: String,
    status: String,
    detail: String,
    url: Option<String>,
}
fn branch_key(value: &str) -> Option<String> {
    let branch = value.to_ascii_uppercase().replace('_', "-");
    for word in branch.split(|c: char| !c.is_ascii_alphanumeric() && c != '-') {
        let mut parts = word.split('-').peekable();
        while let Some(project) = parts.next() {
            if let Some(id) = parts.peek() {
                let key = format!("{project}-{id}");
                if issues::key(&key) {
                    return Some(key);
                }
            }
        }
    }
    None
}
fn link(root: &str, ticket: &Value, key: &str) -> Option<String> {
    let url = if !root.is_empty() {
        let mut url = url::Url::parse(root).ok()?;
        if url.path() != "/" {
            return None;
        }
        url.set_path(&format!("/browse/{key}"));
        url
    } else {
        let url = url::Url::parse(ticket["url"].as_str()?).ok()?;
        if url.path() != format!("/browse/{key}") || !url.host_str()?.ends_with(".atlassian.net") {
            return None;
        }
        url
    };
    (url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && url.host().is_some())
    .then(|| url.to_string())
}
fn tickets(value: &Value, root: &str) -> Result<Vec<Ticket>> {
    let mut list = vec![];
    for v in value
        .as_array()
        .context("Respuesta de Jira no válida")?
        .iter()
        .take(50)
    {
        let Some(key) = v["key"].as_str().filter(|s| issues::key(s)) else {
            continue;
        };
        let prop = |k: &str| {
            v[k].as_str()
                .unwrap_or_default()
                .chars()
                .filter(|c| !c.is_control())
                .take(512)
                .collect::<String>()
        };
        list.push(Ticket {
            key: key.into(),
            title: prop("title"),
            status: prop("status"),
            detail: [prop("priority"), prop("person")]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" · "),
            url: link(root, v, key),
        });
    }
    Ok(list)
}
fn reviewed(settings: &Settings, text: &str, sprint: bool) -> Result<(Command, Vec<u8>)> {
    let path = settings
        .reader
        .as_ref()
        .context("No se ha configurado un lector")?;
    ensure!(
        path.is_absolute() && profiles::alias(&settings.host),
        "Revisa el alias y la ruta del lector de Jira"
    );
    let script = local_file(path, 1024 * 1024).context("No se pudo leer el lector de Jira")?;
    ensure!(
        !script.is_empty() && format!("{:x}", Sha256::digest(&script)) == settings.sha256,
        "El lector de Jira ha cambiado. Revisa su huella antes de continuar."
    );
    let input = serde_json::to_vec(&json!({"query":text,"sprint":sprint}))?;
    let mut cmd = Command::new("/usr/bin/ssh");
    cmd.args([
        "-T",
        "-o",
        "BatchMode=yes",
        "-o",
        "ConnectTimeout=5",
        "-o",
        "ClearAllForwardings=yes",
        "-o",
        "ForwardAgent=no",
        &settings.host,
        "python3",
        "-",
        "search",
        &URL_SAFE_NO_PAD.encode(input),
    ]);
    Ok((cmd, script))
}
fn search(settings: &Settings, text: &str, sprint: bool, cancel: &Cancel) -> Result<Vec<Ticket>> {
    let text = text.trim();
    ensure!(
        text.chars().count() <= 120 && !text.chars().any(char::is_control),
        "Usa hasta 120 caracteres"
    );
    let value = if settings.reader.is_some() {
        let (mut cmd, script) = reviewed(settings, text, sprint)?;
        serde_json::from_slice(&cancel.run(&mut cmd, &script, 20)?)
            .context("Respuesta de Jira no válida")?
    } else {
        let path = profiles::program("acli")
            .context("Conecta Jira con acli desde Herramientas y cuentas")?;
        let query = issues::jql(text, sprint).map_err(anyhow::Error::msg)?;
        let mut cmd = Command::new(path);
        cmd.args([
            "jira", "workitem", "search", "--jql", &query, "--json", "--limit", "40",
        ]);
        let raw: Value = serde_json::from_slice(&cancel.run(&mut cmd, &[], 20)?)
            .context("Respuesta de Jira no válida")?;
        issues::project(&raw).map_err(anyhow::Error::msg)?
    };
    tickets(&value, &settings.url)
}
impl Desk {
    fn jira_form(&mut self, lab: &Lab) -> Result<()> {
        let settings = Settings::load(&self.workspace.location)?;
        let project = &self.workspace.projects[self.project(lab)];
        let detect = project.group.starts_with(&settings.group);
        let path = project.root().to_owned();
        let method = if settings.reader.is_some() {
            "Lector SSH configurado"
        } else {
            "Atlassian CLI"
        };
        self.jira = Issues {
            settings,
            ..Default::default()
        };
        self.generation += 1;
        let page = Page::Jira(self.generation);
        self.show(
            Sheet::new(
                page,
                "Buscar en Jira",
                format!("{} · {method} · Solo lectura", project.name),
                ico!("issue"),
                vec![
                    Field::text("ticket", "Clave o título", ""),
                    Field::toggle("sprint", "Solo sprint abierto", false),
                    Field::note("Deja el filtro vacío para ver tus incidencias asignadas."),
                    Field::action(
                        "Cuenta y estado de Jira",
                        ico!("profile"),
                        A::Tool(tools::Tool::Provider(tools::Provider::Jira)),
                    ),
                ],
            )
            .form("Buscar"),
        );
        if detect {
            let cancel = self.jira.cancel.clone();
            let jobs = self.jobs.sender.clone();
            thread::spawn(move || {
                let Some(git) = profiles::program("git") else {
                    return;
                };
                let mut cmd = Command::new(git);
                cmd.arg("-C")
                    .arg(path)
                    .args(["symbolic-ref", "--short", "-q", "HEAD"])
                    .env("GIT_OPTIONAL_LOCKS", "0")
                    .env("GIT_TERMINAL_PROMPT", "0");
                let Ok(bytes) = cancel.run(&mut cmd, &[], 3) else {
                    return;
                };
                let Some(key) = branch_key(&String::from_utf8_lossy(&bytes)) else {
                    return;
                };
                jobs.post(move |d, _| {
                    if let Some(s) = d.sheets.last_mut()
                        && s.page == page
                        && s.field("ticket").is_empty()
                    {
                        s.rows[0] = Field::text("ticket", "Rama Git", key);
                        if let sheet::Control::Text(e) = &mut s.rows[0].control {
                            e.all = true
                        }
                        d.dirty = true;
                    }
                })
            });
        }
        Ok(())
    }
    pub fn jira_search(&mut self) {
        let s = self.sheets.last().unwrap();
        let text = s.field("ticket").to_string();
        let sprint = s.on("sprint");
        self.generation += 1;
        let page = Page::JiraResults(self.generation);
        self.jira.cancel.cancel();
        self.jira.cancel = Cancel::default();
        self.show(Sheet::new(
            page,
            "Jira",
            "Consultando…   ·   Esc para cancelar",
            ico!("issue"),
            vec![],
        ));
        let cancel = self.jira.cancel.clone();
        let settings = self.jira.settings.clone();
        let jobs = self.jobs.sender.clone();
        thread::spawn(move || {
            let result = search(&settings, &text, sprint, &cancel);
            jobs.post(move |d, _| {
                let Some(sheet) = d.sheets.last_mut().filter(|s| s.page == page) else {
                    return;
                };
                match result {
                    Ok(tickets) => {
                        let count = tickets.len();
                        let rows = tickets
                            .iter()
                            .enumerate()
                            .map(|(i, t)| {
                                Field::action(
                                    format!("{}  ·  {}", t.key, t.title),
                                    ico!("issue"),
                                    A::Jira(Jira::Entry(i)),
                                )
                                .hint(format!("{}   {}", t.status, t.detail))
                            })
                            .collect();
                        d.jira.rows = tickets;
                        *sheet = Sheet::new(
                            page,
                            "Jira",
                            format!("{count} incidencias · Filtrar resultados"),
                            ico!("issue"),
                            rows,
                        )
                        .searchable();
                        d.redraw = true;
                        d.dirty = true;
                    }
                    Err(e) => {
                        d.back();
                        d.error(e);
                    }
                }
            });
        });
    }
    pub fn jira(&mut self, lab: &Lab, op: Jira) -> A {
        match op {
            Jira::Open => {
                if let Err(e) = self.jira_form(lab) {
                    self.error(e)
                }
            }
            Jira::Entry(i) => {
                let t = &self.jira.rows[i];
                let mut actions = vec![
                    Field::action(
                        "Copiar clave",
                        ico!("edit-copy"),
                        A::Jira(Jira::Copy(i, false)),
                    )
                    .hint(&t.key),
                    Field::action(
                        "Copiar enlace",
                        ico!("copy-path"),
                        A::Jira(Jira::Copy(i, true)),
                    )
                    .hint(t.url.as_deref().unwrap_or(&t.key)),
                ];
                if t.url.is_some() {
                    actions.push(Field::action(
                        "Abrir en Jira",
                        ico!("web-browser"),
                        A::Jira(Jira::Visit(i)),
                    ))
                }
                let mut s = &*t.title;
                while !s.is_empty() {
                    let n = s.char_indices().nth(64).map_or(s.len(), |x| x.0);
                    actions.push(Field::note(&s[..n]));
                    s = &s[n..];
                }
                self.show(Sheet::new(
                    Page::Ticket,
                    &t.key,
                    format!("{}   {}", t.status, t.detail),
                    ico!("issue"),
                    actions,
                ));
            }
            Jira::Copy(i, url) => {
                let t = &self.jira.rows[i];
                self.clipboard = Some(if url {
                    t.url.clone().unwrap_or_else(|| t.key.clone())
                } else {
                    t.key.clone()
                });
                return A::Copy;
            }
            Jira::Visit(i) => {
                if let Some(link) = self.jira.rows[i].url.clone() {
                    self.link(link)
                }
            }
        }
        A::None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_urls_and_provider_projection() {
        assert_eq!(branch_key("feature/xyz-42-title"), Some("XYZ-42".into()));
        assert!(branch_key("feature/other-0").is_none());
        let rows=tickets(&json!([{"key":"../bad"},{"key":"TEST-2","url":"file:///tmp/test"},{"key":"TEST-3","url":"https://user:pass@example.atlassian.net/browse/TEST-3"}]),"").unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|t| t.url.is_none()));
        assert_eq!(
            link("https://jira.example.test", &Value::Null, "TEST-7").unwrap(),
            "https://jira.example.test/browse/TEST-7"
        );
    }
    #[test]
    fn only_the_reviewed_bytes_are_supplied_to_ssh() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reader");
        std::fs::write(&path, "reviewed").unwrap();
        let mut settings = Settings {
            host: "fixture".into(),
            reader: Some(path.clone()),
            sha256: format!("{:x}", Sha256::digest(b"reviewed")),
            ..Default::default()
        };
        let (cmd, body) = reviewed(&settings, "demo; echo", true).unwrap();
        assert_eq!(body, b"reviewed");
        assert!(
            !cmd.get_args()
                .any(|a| a.to_string_lossy().contains("demo;"))
        );
        std::fs::write(path, "changed").unwrap();
        assert!(reviewed(&settings, "", false).is_err());
        settings.host = "-BadOption".into();
        assert!(reviewed(&settings, "", false).is_err());
    }
}

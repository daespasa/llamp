//! OpenSSH is responsible for host keys and authentication. The inventory reads
//! literal Host declarations and never evaluates Include, Match or ProxyCommand.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use termy_quota::{profiles, remote::destination};

pub const INDEPENDENT: usize = usize::MAX;

#[derive(Default, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub target: String,
    port: String,
    subtitle: String,
    pub icon: String,
    pub color: String,
    group: String,
    #[serde(rename = "type")]
    kind: String,
    pin: bool,
    os: String,
    version: String,
    specs: String,
    tags: String,
    created: String,
    review: String,
    projects: Vec<PathBuf>,
    #[serde(flatten)]
    extra: BTreeMap<String, serde_json::Value>,
    #[serde(skip)]
    pub saved: Option<usize>,
}
impl Device {
    fn alias(&self) -> bool {
        self.id.starts_with("alias:")
    }
    pub(super) fn info(&self) -> String {
        [
            &self.group,
            &self.kind,
            &self.subtitle,
            &self.os,
            &self.version,
            &self.tags,
            &self.specs,
            &self.created,
            &self.review,
        ]
        .into_iter()
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
    }
    fn argv(&self, sftp: bool) -> Result<Vec<String>> {
        let (user, host) = self.target.split_once('@').unwrap_or(("", &self.target));
        anyhow::ensure!(
            !self.target.starts_with('@') && !user.starts_with('.') && !host.starts_with('.'),
            "Destino SSH no válido"
        );
        let mut args = destination(if sftp { "sftp" } else { "ssh" }, host, user, &self.port)
            .map_err(anyhow::Error::msg)?;
        args.insert(args.len() - 1, "--".into());
        Ok(args)
    }
    pub fn title(&self, sftp: bool) -> String {
        format!("{} · {}", if sftp { "SFTP" } else { "SSH" }, self.name)
    }
    fn valid(&self) -> Result<()> {
        self.argv(false)?;
        for date in [&self.created, &self.review] {
            if !date.is_empty() {
                anyhow::ensure!(valid_date(date), "Fecha no válida. Usa AAAA-MM-DD");
            }
        }
        Ok(())
    }
}
fn valid_date(value: &str) -> bool {
    let b = value.as_bytes();
    if b.len() != 10
        || !b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
    {
        return false;
    }
    let year = value[..4].parse().unwrap_or(0);
    let Ok(month) = time::Month::try_from(value[5..7].parse::<u8>().unwrap_or(0)) else {
        return false;
    };
    year >= 1
        && time::Date::from_calendar_date(year, month, value[8..].parse().unwrap_or(0)).is_ok()
}
fn aliases(path: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    if !path.metadata().is_ok_and(|m| m.is_file()) {
        return found;
    }
    let Ok(file) = std::fs::File::open(path) else {
        return found;
    };
    let mut bytes = Vec::new();
    if file.take(1024 * 1024).read_to_end(&mut bytes).is_err() {
        return found;
    }
    for line in String::from_utf8_lossy(&bytes).lines() {
        let line = line.trim_start();
        let Some((kind, rest)) = line.split_once(|c: char| c == '=' || c.is_whitespace()) else {
            continue;
        };
        if !kind.eq_ignore_ascii_case("host") {
            continue;
        }
        let Some(words) = shlex::split(rest.trim_start().trim_start_matches('=')) else {
            continue;
        };
        for name in words {
            if destination("ssh", &name, "", "").is_ok()
                && !name.starts_with('.')
                && seen.insert(name.to_ascii_lowercase())
            {
                found.push(name);
            }
        }
    }
    found
}
impl Desk {
    pub fn inventory(&self, p: usize, include_aliases: bool) -> (Vec<Device>, usize) {
        let mut items = Vec::new();
        let mut invalid = 0;
        for (i, v) in self.workspace.devices.iter().enumerate() {
            let Ok(mut device) = serde_json::from_value::<Device>(v.clone()) else {
                invalid += 1;
                continue;
            };
            if device.id.is_empty() {
                device.id = format!("manual-{i}");
            }
            device.saved = Some(i);
            if device.name.is_empty() {
                device.name.clone_from(&device.target);
            }
            items.push(device);
        }
        if include_aliases {
            for name in aliases(&profiles::home().join(".ssh/config")) {
                let id = format!("alias:{}", name.to_ascii_lowercase());
                if !self
                    .workspace
                    .hidden_hosts
                    .iter()
                    .any(|a| a.eq_ignore_ascii_case(&name))
                    && !items.iter().any(|a| {
                        a.id == id || a.target.eq_ignore_ascii_case(&name) && a.port.is_empty()
                    })
                {
                    items.push(Device {
                        id,
                        name: name.clone(),
                        target: name,
                        icon: "server".into(),
                        ..Default::default()
                    });
                }
            }
        }
        let path = &self.workspace.projects[p].path;
        items.sort_by(|a, b| {
            let priority = |v: &Device| (!v.projects.contains(path), !v.pin, v.saved.is_none());
            priority(a)
                .cmp(&priority(b))
                .then_with(|| a.group.cmp(&b.group))
                .then_with(|| a.name.cmp(&b.name))
        });
        (items, invalid)
    }
    pub fn devices(&mut self, lab: &Lab) {
        let p = self.project(lab);
        let path = &self.workspace.projects[p].path;
        let (items, invalid) = self.inventory(p, true);
        let mut rows = vec![Field::action(
            "Añadir dispositivo",
            ico!("list-add"),
            A::EditDevice(None),
        )];
        for (i, d) in items.iter().enumerate() {
            let port = if d.port.is_empty() {
                String::new()
            } else {
                format!("  ·  {}", d.port)
            };
            let flag = if d.projects.contains(path) {
                "Vinculado"
            } else if d.pin {
                "Fijado"
            } else if d.saved.is_none() {
                "Alias OpenSSH"
            } else {
                "Guardado"
            };
            rows.push(
                Field::action(
                    &d.name,
                    projects::icon(&d.icon, ico!("server")),
                    A::Device(i),
                )
                .tint(projects::color(&d.color, TEXT))
                .hint(format!("{}{}   ·   {flag}   {}", d.target, port, d.info())),
            );
        }
        if !self.workspace.hidden_hosts.is_empty() {
            rows.push(Field::action(
                "Mostrar alias ocultos",
                ico!("view-refresh"),
                A::RevealHosts,
            ));
        }
        if invalid > 0 {
            rows.push(Field::note(format!(
                "No se pudieron leer {invalid} destinos. Se conservan en el perfil."
            )));
        }
        rows.push(Field::action(
            "Volver a leer ~/.ssh/config",
            ico!("view-refresh"),
            A::Devices,
        ));
        self.devices = items;
        self.show(
            Sheet::new(
                Page::Devices,
                "Dispositivos SSH",
                format!(
                    "{} destinos   ·   Busca por nombre, grupo, SO o etiqueta",
                    self.devices.len()
                ),
                ico!("server"),
                rows,
            )
            .searchable(),
        );
    }
    pub fn device(&mut self, lab: &Lab, i: usize) {
        let d = &self.devices[i];
        let p = &self.workspace.projects[self.project(lab)];
        let link = if d.projects.contains(&p.path) {
            "Desvincular de"
        } else {
            "Vincular a"
        };
        let mut rows = vec![
            Field::action(
                "Conectar por SSH",
                ico!("utilities-terminal"),
                A::Connect(i, false),
            )
            .hint("Sesión independiente"),
            Field::action("Transferir por SFTP", ico!("folder"), A::Connect(i, true)),
            Field::action(
                "Editar dispositivo",
                ico!("document-edit"),
                A::EditDevice(Some(i)),
            ),
            Field::action(
                format!("{link} {}", p.name),
                ico!("branch"),
                A::LinkDevice(i),
            )
            .hint("Prioridad en la lista de este proyecto"),
            Field::action(
                if d.pin {
                    "Desfijar dispositivo"
                } else {
                    "Fijar dispositivo"
                },
                ico!("starred"),
                A::PinDevice(i),
            ),
        ];
        for (key, value) in [
            ("Descripción", &d.subtitle),
            ("Grupo", &d.group),
            ("Tipo", &d.kind),
            ("Sistema operativo", &d.os),
            ("Versión", &d.version),
            ("Características", &d.specs),
            ("Etiquetas", &d.tags),
            ("Alta", &d.created),
            ("Próxima revisión", &d.review),
        ] {
            if !value.is_empty() {
                rows.push(Field::note(value).hint(key));
            }
        }
        rows.push(Field::action(
            "Duplicar dispositivo",
            ico!("edit-copy"),
            A::CloneDevice(i),
        ));
        if d.saved.is_some() {
            rows.push(
                Field::action(
                    if d.alias() {
                        "Restablecer alias"
                    } else {
                        "Eliminar dispositivo"
                    },
                    ico!("user-trash"),
                    A::RemoveDevice(i),
                )
                .tint(ALERT),
            );
        } else {
            rows.push(Field::action(
                "Ocultar alias",
                ico!("user-trash"),
                A::HideHost(i),
            ));
        }
        let port = if d.port.is_empty() {
            "OpenSSH".into()
        } else {
            format!("Puerto {}", d.port)
        };
        self.show(Sheet::new(
            Page::Device,
            &d.name,
            format!("{}   ·   {port}", d.target),
            projects::icon(&d.icon, ico!("server")),
            rows,
        ));
    }
    pub fn duplicate_device(&mut self, i: usize) {
        let mut copy = self.devices[i].clone();
        copy.id = format!(
            "device-{}",
            time::OffsetDateTime::now_utc().unix_timestamp_nanos()
        );
        copy.name.push_str(" · Copia");
        copy.saved = None;
        copy.pin = false;
        self.devices.push(copy);
        self.edit_device(Some(self.devices.len() - 1));
    }
    pub fn device_actions(&self, p: usize, linked: bool) -> Vec<Field> {
        let mut rows = Vec::new();
        for (i, d) in self.devices.iter().enumerate() {
            if linked && !d.projects.contains(&self.workspace.projects[p].path) {
                continue;
            }
            for sftp in [false, true] {
                rows.push(
                    Field::action(
                        d.title(sftp),
                        if sftp {
                            ico!("folder")
                        } else {
                            projects::icon(&d.icon, ico!("server"))
                        },
                        A::Connect(i, sftp),
                    )
                    .tint(projects::color(&d.color, TEXT))
                    .hint(format!("{}   ·   Sesión independiente", d.target)),
                );
            }
        }
        rows
    }
    pub fn remote_footer(
        &mut self,
        c: &impl Connection,
        win: u32,
        gc: u32,
        lab: &Lab,
    ) -> Result<()> {
        let t = &lab.tabs[lab.active];
        let Some((device, sftp)) = &t.device else {
            return Ok(());
        };
        let w = self.width - self.left();
        let y = self.height - 30;
        self.paint.begin(w, 30, PANE);
        self.paint.rect(0, 0, w, 1, 0, RULE);
        self.paint.icon(
            12,
            7,
            projects::icon(&device.icon, ico!("server")),
            projects::color(&device.color, MINT),
        );
        let group = self
            .workspace
            .projects
            .get(t.project)
            .map_or("Independiente", |p| p.name.as_str());
        let target = if device.port.is_empty() {
            device.target.clone()
        } else {
            format!("{}  ·  {}", device.target, device.port)
        };
        self.paint.text(
            38,
            20,
            w - 188,
            &format!(
                "{}    {target}    ·    {group}",
                if *sftp { "SFTP" } else { "SSH" }
            ),
            TEXT,
            14.,
        );
        self.paint
            .text(w - 126, 20, 110, "Mover sesión…", MUTED, 14.);
        self.hit(self.left() + w - 136, y, 132, 30, A::MoveSession(t.id));
        self.paint.show(c, win, gc, self.left(), y)
    }
    pub fn edit_device(&mut self, idx: Option<usize>) {
        let d = idx
            .map(|i| self.devices[i].clone())
            .unwrap_or_else(|| Device {
                icon: "server".into(),
                ..Default::default()
            });
        let mut rows = vec![
            Field::text("name", "Nombre", &d.name),
            Field::text("subtitle", "Descripción", &d.subtitle),
        ];
        projects::appearance(&mut rows, &d.icon, &d.color);
        rows.extend([
            if d.alias() {
                Field::note(&d.target).hint("Alias de OpenSSH")
            } else {
                Field::text("target", "Alias o usuario@host", &d.target)
            },
            Field::text("port", "Puerto opcional", &d.port),
            Field::text("group", "Grupo", &d.group),
            Field::text("type", "Tipo de dispositivo", &d.kind),
            Field::toggle("pin", "Fijar dispositivo", d.pin),
            Field::text("os", "Sistema operativo", &d.os),
            Field::text("version", "Versión", &d.version),
            Field::text("specs", "Características", &d.specs),
            Field::text("tags", "Etiquetas", &d.tags),
            Field::text("created", "Alta · AAAA-MM-DD", &d.created),
            Field::text("review", "Revisión · AAAA-MM-DD", &d.review),
        ]);
        self.show(
            Sheet::new(
                Page::EditDevice(idx),
                if idx.is_some() {
                    "Editar dispositivo"
                } else {
                    "Añadir dispositivo"
                },
                "OpenSSH gestiona las claves y la autenticación",
                ico!("server"),
                rows,
            )
            .form("Guardar"),
        );
    }
    fn save_device(&mut self, lab: &mut Lab, d: Device) -> Result<()> {
        d.valid()?;
        let data = serde_json::to_value(&d)?;
        if let Some(i) = d.saved {
            self.workspace.devices[i] = data;
        } else {
            self.workspace.devices.push(data);
        }
        for t in &mut lab.tabs {
            if let Some((prev, sftp)) = &mut t.device
                && prev.id == d.id
            {
                if t.title == prev.title(*sftp) {
                    t.title = d.title(*sftp);
                }
                **prev = d.clone();
            }
        }
        self.reload_devices(lab);
        Ok(())
    }
    pub fn store_device(&mut self, lab: &mut Lab, idx: Option<usize>) -> Result<()> {
        let s = self.sheets.last().unwrap();
        let field = |k: &str| s.field(k).trim().to_owned();
        let mut d = idx
            .map(|i| self.devices[i].clone())
            .unwrap_or_else(|| Device {
                id: format!(
                    "device-{}",
                    time::OffsetDateTime::now_utc().unix_timestamp_nanos()
                ),
                ..Default::default()
            });
        if !d.alias() {
            d.target = field("target");
        }
        d.port = field("port");
        d.name = field("name");
        if d.name.is_empty() {
            d.name.clone_from(&d.target);
        }
        d.subtitle = field("subtitle");
        d.icon = field("icon");
        d.color = field("color");
        d.group = field("group");
        d.kind = field("type");
        d.pin = s.on("pin");
        d.os = field("os");
        d.version = field("version");
        d.specs = field("specs");
        d.tags = field("tags");
        d.created = field("created");
        d.review = field("review");
        self.save_device(lab, d)
    }
    pub fn reload_devices(&mut self, lab: &Lab) {
        self.dismiss();
        self.devices(lab);
        self.persist();
    }
    pub fn update_device(&mut self, lab: &mut Lab, i: usize, pin: bool) {
        let mut d = self.devices[i].clone();
        if pin {
            d.pin = !d.pin;
        } else {
            let path = &self.workspace.projects[self.project(lab)].path;
            if d.projects.contains(path) {
                d.projects.retain(|p| p != path);
            } else {
                d.projects.push(path.clone());
            }
        }
        if let Err(e) = self.save_device(lab, d) {
            self.error(e);
        }
    }
    pub fn confirm_device(&mut self, i: usize) {
        let d = &self.devices[i];
        self.show(
            Sheet::new(
                Page::RemoveDevice(i),
                if d.alias() {
                    "Restablecer alias"
                } else {
                    "Eliminar dispositivo"
                },
                &d.name,
                ico!("server"),
                vec![Field::note(if d.alias() {
                    "Se conservará el alias original de OpenSSH."
                } else {
                    "Se quitará de Llamp y de los proyectos vinculados."
                })],
            )
            .form("Confirmar"),
        );
    }
    pub fn connect_device(&mut self, lab: &mut Lab, i: usize, sftp: bool) -> Result<()> {
        let device = &self.devices[i];
        let args = device.argv(sftp)?;
        let mut program = Program::new(if sftp { "sftp" } else { "ssh" }, device.title(sftp));
        for arg in args {
            program.arg(arg);
        }
        let origin = self.project(lab);
        lab.launch(INDEPENDENT, Some(profiles::home()), Some(program))?;
        lab.tabs[lab.active].device = Some((Box::new(device.clone()), sftp));
        self.workspace.selected = origin;
        self.dismiss();
        self.sessions = true;
        self.filter = Filter::All;
        self.hidden = false;
        self.offset = 0;
        self.query.clear();
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn config_only_imports_literal_aliases() {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        writeln!(f,"Host=lab 'two' LAB # ignored\nHost * !ops bad? '[' -x\nMatch exec echo\nHost \"server\" local\nHostName private\nHost \"unfinished").unwrap();
        assert_eq!(aliases(f.path()), ["lab", "two", "server", "local"]);
    }
    #[test]
    fn validation_and_safe_transport_arguments() {
        let mut d = Device {
            target: "developer@::1".into(),
            port: "2222".into(),
            created: "2024-02-29".into(),
            ..Default::default()
        };
        d.valid().unwrap();
        assert_eq!(
            d.argv(true).unwrap(),
            ["-P", "2222", "--", "developer@[::1]"]
        );
        assert_eq!(
            d.argv(false).unwrap(),
            ["-p", "2222", "--", "developer@::1"]
        );
        d.review = "2025-02-29".into();
        assert!(d.valid().is_err());
        for target in ["-oX", "foo@-v", "@host", "a@@b", "host bad", "x;y"] {
            d.target = target.into();
            assert!(d.argv(false).is_err());
        }
    }
}

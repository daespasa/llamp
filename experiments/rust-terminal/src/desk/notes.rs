//! Project-scoped Markdown notes. No recursive scan at startup, no upload,
//! and no need to have Obsidian running to read a local note.
use super::*;
use crate::{
    connect::{Cancel, Settings},
    preview::Source,
};
use anyhow::{Context, ensure};
use serde_json::Value;
use std::{
    path::{Component, Path, PathBuf},
    process::Command,
};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Notes {
    Open,
    All,
    Project,
    Setup,
    Disconnect,
    Entry(usize),
}
#[derive(Default)]
pub struct Library {
    pub cancel: Cancel,
    vault: PathBuf,
    paths: Vec<PathBuf>,
}
struct Index {
    paths: Vec<PathBuf>,
    scoped: bool,
    truncated: bool,
}
fn checked(root: &Path, rel: &Path) -> Result<PathBuf> {
    let mut at = root.to_owned();
    for c in rel.components() {
        ensure!(
            matches!(c, Component::Normal(_)),
            "Selecciona una carpeta relativa a la bóveda"
        );
        at.push(c);
        if let Ok(meta) = at.symlink_metadata() {
            ensure!(!meta.is_symlink(), "La ruta contiene un enlace simbólico")
        }
    }
    Ok(at)
}
fn project_id(project: &Path, cancel: &Cancel) -> Option<String> {
    let cli = termy_quota::profiles::home().join(".local/bin/cerebro");
    if !termy_quota::tools::executable(&cli) {
        return None;
    }
    let data = cancel.run(Command::new(cli).arg("projects"), &[], 4).ok()?;
    let entries = serde_json::from_slice::<Vec<Value>>(&data).ok()?;
    entries.iter().find_map(|p| {
        let id = p["id"].as_str()?;
        let valid = !id.is_empty()
            && id
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'));
        (valid
            && p["roots"]
                .as_array()?
                .iter()
                .any(|r| r.as_str().map(Path::new) == Some(project)))
        .then(|| id.to_string())
    })
}
fn index(
    root: &Path,
    relative: &str,
    project: &Path,
    project_only: bool,
    cancel: &Cancel,
) -> Result<Index> {
    use std::{cmp::Reverse, collections::VecDeque};
    let root = root.canonicalize().context("No se encuentra la bóveda")?;
    let scope = if !relative.is_empty() {
        checked(&root, Path::new(relative))?
    } else {
        let id = project_id(project, cancel)
            .or_else(|| {
                project
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(str::to_string)
            })
            .unwrap_or_default();
        checked(&root, &Path::new("10-Proyectos").join(id))?
    };
    let scoped = project_only && scope.is_dir();
    let mut queue = VecDeque::from([if scoped { scope.clone() } else { root.clone() }]);
    let mut visited = 0;
    let mut notes = Vec::new();
    let mut truncated = false;
    'dirs: while let Some(dir) = queue.pop_front() {
        cancel.check()?;
        let Ok(entries) = dir.read_dir() else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > 100_000 || notes.len() >= 10_000 {
                truncated = true;
                break 'dirs;
            }
            if visited % 128 == 0 {
                cancel.check()?
            }
            if entry
                .file_name()
                .to_str()
                .is_none_or(|s| s.starts_with('.') || s.chars().any(char::is_control))
            {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                if path.components().count() < root.components().count() + 48 {
                    queue.push_back(path)
                }
            } else if kind.is_file()
                && path
                    .extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.eq_ignore_ascii_case("md"))
            {
                let rank = if path.parent() == Some(&scope)
                    && path.file_name().is_some_and(|s| s == "Estado.md")
                {
                    0
                } else if path.starts_with(&scope) {
                    1
                } else {
                    2
                };
                let time = entry.metadata().ok().and_then(|m| m.modified().ok());
                notes.push((rank, Reverse(time), path.strip_prefix(&root)?.to_owned()));
            }
        }
    }
    notes.sort_unstable();
    Ok(Index {
        paths: notes.into_iter().map(|(_, _, p)| p).collect(),
        scoped,
        truncated,
    })
}
fn note_url(source: &Source) -> Result<url::Url> {
    let rel = source.parts.iter().collect::<PathBuf>();
    let path = checked(&source.root, &rel)?;
    ensure!(
        path.is_file()
            && path
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("md")),
        "Nota no disponible"
    );
    let mut uri = url::Url::parse("obsidian://open")?;
    uri.query_pairs_mut()
        .append_pair("path", path.to_str().context("Ruta no válida")?);
    Ok(uri)
}
impl Desk {
    pub fn vault_uri(&mut self, source: Source) {
        let jobs = self.jobs.sender.clone();
        thread::spawn(move || {
            let result = (|| -> Result<()> {
                let uri = note_url(&source)?;
                let status = Command::new("xdg-open").arg(uri.as_str()).status()?;
                ensure!(status.success(), "No se pudo abrir la nota en Obsidian");
                Ok(())
            })();
            if let Err(e) = result {
                jobs.post(move |d, _| d.error(e))
            }
        });
    }
    fn vault(&self) -> Option<PathBuf> {
        let w = &self.workspace;
        w.vault.clone().or_else(|| {
            if w.extra.get("vaultDisconnected") == Some(&Value::Bool(true)) {
                None
            } else {
                Settings::load(&w.location).ok()?.vault
            }
        })
    }
    fn vault_setup(&mut self) {
        let path = self.vault();
        let text = path
            .as_deref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut rows = vec![
            Field::text("vault", "Carpeta de notas", text),
            Field::action("Elegir carpeta…", ico!("folder"), A::Browse("vault")),
        ];
        if path.is_some() {
            rows.push(Field::action(
                "Desconectar bóveda",
                ico!("window-close"),
                A::Notes(Notes::Disconnect),
            ));
        }
        self.show(
            Sheet::new(
                Page::Vault,
                "Conectar Obsidian",
                "Las notas permanecen en la carpeta que elijas.",
                ico!("accessories-text-editor"),
                rows,
            )
            .form("Conectar"),
        );
    }
    pub fn save_vault(&mut self, lab: &Lab, disconnect: bool) -> Result<()> {
        if disconnect {
            self.workspace.vault = None;
            self.workspace
                .extra
                .insert("vaultDisconnected".into(), Value::Bool(true));
            self.dismiss();
            self.persist();
            return Ok(());
        }
        let path = projects::expand(self.sheets.last().unwrap().field("vault"));
        ensure!(
            path.is_absolute() && path.is_dir(),
            "Selecciona una carpeta existente"
        );
        self.workspace.vault = Some(path.canonicalize()?);
        self.workspace.extra.remove("vaultDisconnected");
        self.dismiss();
        self.persist();
        self.notes(lab, Notes::Open);
        Ok(())
    }
    pub fn notes(&mut self, lab: &Lab, op: Notes) {
        match op {
            Notes::Setup => {
                self.vault_setup();
                return;
            }
            Notes::Disconnect => {
                self.show(
                    Sheet::new(
                        Page::DisconnectVault,
                        "Desconectar Obsidian",
                        "No se borrará ninguna nota.",
                        ico!("accessories-text-editor"),
                        vec![Field::note("Quitar el acceso a la bóveda de Llamp")],
                    )
                    .form("Desconectar"),
                );
                return;
            }
            Notes::Entry(i) => {
                let Some(path) = self.library.paths.get(i) else {
                    return;
                };
                let source = Source {
                    root: self.library.vault.clone(),
                    parts: path
                        .iter()
                        .map(|s| s.to_string_lossy().to_string())
                        .collect(),
                };
                let sheet = self.sheets.pop();
                self.preview_file(lab, source, 1);
                self.reader.as_mut().unwrap().notes = sheet;
                return;
            }
            _ => {}
        }
        let Some(vault) = self.vault().filter(|v| v.is_absolute() && v.is_dir()) else {
            self.vault_setup();
            return;
        };
        if self
            .sheets
            .last()
            .is_some_and(|s| matches!(s.page, Page::Notes(_)))
        {
            self.back()
        }
        let project = &self.workspace.projects[self.project(lab)];
        let relative = project.notes_folder.clone();
        let path = project.path.clone();
        let project_only = op != Notes::All;
        self.generation += 1;
        let page = Page::Notes(self.generation);
        let icon = ico!("accessories-text-editor");
        self.show(Sheet::new(
            page,
            "Obsidian",
            "Buscando notas…",
            icon,
            vec![],
        ));
        self.library = Library::default();
        let cancel = self.library.cancel.clone();
        let jobs = self.jobs.sender.clone();
        thread::spawn(move || {
            let result = index(&vault, &relative, &path, project_only, &cancel);
            jobs.post(move |d, _| {
                let Some(sheet) = d.sheets.last_mut().filter(|s| s.page == page) else {
                    return;
                };
                let mut actions = vec![];
                let subtitle;
                match result {
                    Ok(found) => {
                        let scope = if found.scoped {
                            "Proyecto"
                        } else if project_only {
                            "Sin carpeta de proyecto · Bóveda"
                        } else {
                            "Toda la bóveda"
                        };
                        subtitle = format!(
                            "{scope} · {} notas{}",
                            found.paths.len(),
                            if found.truncated {
                                " · Límite alcanzado"
                            } else {
                                ""
                            }
                        );
                        d.library.vault = vault;
                        d.library.paths = found.paths;
                        actions.push(Field::action(
                            if project_only {
                                "Mostrar toda la bóveda"
                            } else {
                                "Solo el proyecto actual"
                            },
                            ico!("folder"),
                            A::Notes(if project_only {
                                Notes::All
                            } else {
                                Notes::Project
                            }),
                        ));
                    }
                    Err(e) => subtitle = e.to_string(),
                }
                actions.push(Field::action(
                    "Configurar Obsidian",
                    ico!("settings"),
                    A::Notes(Notes::Setup),
                ));
                for (i, p) in d.library.paths.iter().enumerate() {
                    actions.push(
                        Field::action(
                            p.file_stem().unwrap_or_default().to_string_lossy(),
                            ico!("file"),
                            A::Notes(Notes::Entry(i)),
                        )
                        .hint(
                            p.parent()
                                .unwrap_or_else(|| Path::new(""))
                                .to_string_lossy(),
                        ),
                    );
                }
                *sheet = Sheet::new(page, "Obsidian", subtitle, icon, actions).searchable();
                d.redraw = true;
                d.dirty = true;
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scope_priority_url_and_no_symlinks() {
        use std::{fs, os::unix::fs::symlink};
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("docs");
        fs::create_dir(&folder).unwrap();
        for f in ["a # b.md", "Estado.md", ".privacy.md", "txt.doc"] {
            fs::write(folder.join(f), "body").unwrap();
        }
        fs::write(root.path().join("other.md"), "Other").unwrap();
        symlink(root.path(), folder.join("cycle")).unwrap();
        symlink(root.path().join("other.md"), folder.join("link.md")).unwrap();
        let cancel = Cancel::default();
        let a = index(root.path(), "docs", root.path(), true, &cancel).unwrap();
        assert_eq!(
            a.paths,
            [
                PathBuf::from("docs/Estado.md"),
                PathBuf::from("docs/a # b.md")
            ]
        );
        assert_eq!(
            index(root.path(), "docs", root.path(), false, &cancel)
                .unwrap()
                .paths
                .len(),
            3
        );
        assert!(index(root.path(), "../outside", root.path(), true, &cancel).is_err());
        assert!(index(root.path(), "docs/cycle", root.path(), false, &cancel).is_err());
        let src = Source {
            root: root.path().into(),
            parts: vec!["docs".into(), "a # b.md".into()],
        };
        assert_eq!(
            note_url(&src).unwrap().query_pairs().next().unwrap().1,
            src.path().to_str().unwrap()
        );
        assert!(note_url(&Source::file(&folder.join("link.md")).unwrap()).is_err());
    }
}

//! Git checkouts are a runtime choice for new sessions. A project retains
//! its identity, agents, workflows and saved path unless explicitly imported.
use super::*;
use crate::connect::Cancel;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug)]
pub struct Checkout {
    pub path: PathBuf,
    pub branch: String,
}

fn entry(fields: &[&[u8]]) -> Option<Checkout> {
    let path = std::str::from_utf8(fields.first()?.strip_prefix(b"worktree ")?).ok()?;
    if !Path::new(path).is_absolute() || fields.contains(&b"bare".as_slice()) {
        return None;
    }
    let field = |key: &str| {
        fields
            .iter()
            .find_map(|s| std::str::from_utf8(s.strip_prefix(key.as_bytes())?).ok())
    };
    let branch = field("branch refs/heads/")
        .map(str::to_owned)
        .or_else(|| {
            field("HEAD ").map(|s| format!("HEAD · {}", s.chars().take(9).collect::<String>()))
        })
        .unwrap_or_default();
    Some(Checkout {
        path: path.into(),
        branch,
    })
}

fn parse(data: &[u8]) -> Vec<Checkout> {
    // -z keeps spaces, quotes and line breaks unambiguous. Never convert
    // invalid bytes lossily and subsequently launch in a different directory.
    let mut result = Vec::new();
    let mut fields = Vec::new();
    for token in data.split(|b| *b == 0) {
        if token.is_empty() {
            if let Some(tree) = entry(&fields) {
                result.push(tree)
            }
            fields.clear();
        } else {
            fields.push(token)
        }
    }
    result
}

fn list(path: &Path, chosen: &Path, cancel: &Cancel) -> Result<Vec<Checkout>> {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(path)
        .args(["--no-pager", "worktree", "list", "--porcelain", "-z"])
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0");
    let bytes = cancel.run(&mut cmd, &[], 4)?;
    let mut items = parse(&bytes);
    items.retain(|d| d.path.is_dir());
    // A project may refer to a subdirectory or symlink inside a checkout.
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    if let Some(home) = items.iter_mut().find(|t| t.path == canonical) {
        home.path = path.to_owned();
    } else if path.is_dir() {
        items.insert(
            0,
            Checkout {
                path: path.to_owned(),
                branch: "Proyecto".into(),
            },
        );
    }
    items.sort_by_key(|t| (t.path != chosen, t.path != path));
    Ok(items)
}

#[derive(Default)]
pub(super) struct Trees {
    pub cancel: Cancel,
    entries: Vec<Checkout>,
}

impl Desk {
    pub(super) fn close_trees(&mut self) {
        if let Some(trees) = self.trees.take() {
            trees.cancel.cancel();
        }
    }
    pub(super) fn worktrees(&mut self, p: usize) {
        let project = &self.workspace.projects[p];
        let path = project.path.clone();
        let chosen = project.root().to_owned();
        self.generation += 1;
        let page = Page::Trees(p, self.generation);
        self.close_trees();
        let cancel = self
            .trees
            .get_or_insert_with(Default::default)
            .cancel
            .clone();
        let sender = self.jobs.sender.clone();
        self.show(Sheet::new(
            page,
            "Ramas y worktrees",
            "Consultando Git…",
            ico!("branch"),
            vec![],
        ));
        thread::spawn(move || {
            let result = list(&path, &chosen, &cancel);
            sender.post(move |d, _| {
                if !d.sheets.last().is_some_and(|s| s.page == page) {
                    return;
                }
                let Ok(entries) = result else {
                    if let Some(s) = d.sheets.last_mut() {
                        s.subtitle = "No se pudo consultar Git en esta carpeta".into();
                        s.rows.push(Field::note(path.display().to_string()));
                        s.filter();
                    }
                    return;
                };
                let rows = entries
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        let folder = t.path.file_name().unwrap_or_default().to_string_lossy();
                        let title = if t.branch.is_empty() {
                            folder.to_string()
                        } else {
                            format!("{folder}   ·   {}", t.branch)
                        };
                        Field::action(
                            title,
                            if t.path == chosen {
                                ico!("check")
                            } else {
                                ico!("branch")
                            },
                            A::Worktree(i),
                        )
                        .tint(if t.path == chosen { MINT } else { TEXT })
                        .hint(t.path.display().to_string())
                    })
                    .collect();
                d.back();
                d.trees = Some(Trees {
                    entries,
                    ..Default::default()
                });
                let mut sheet = Sheet::new(
                    page,
                    "Ramas y worktrees",
                    "Intro abre una pestaña en el proyecto. Ctrl Intro lo añade por separado.",
                    ico!("branch"),
                    rows,
                )
                .searchable()
                .form("Añadir aparte");
                sheet.cancel = "Cerrar";
                d.show(sheet);
            });
        });
    }

    pub(super) fn save_tree(&mut self, lab: &mut Lab) {
        let Some(sheet) = self.sheets.last() else {
            return;
        };
        if let Some(&row) = sheet.visible.get(sheet.selected)
            && let sheet::Control::Action(A::Worktree(i)) = sheet.rows[row].control
        {
            self.open_tree(lab, i, true)
        }
    }

    pub(super) fn open_tree(&mut self, lab: &mut Lab, index: usize, separate: bool) {
        let Some(Page::Trees(p, _)) = self.sheets.last().map(|s| s.page) else {
            return;
        };
        let Some(tree) = self
            .trees
            .as_ref()
            .and_then(|v| v.entries.get(index))
            .cloned()
        else {
            return;
        };
        if !tree.path.is_dir() {
            return self.error("Este directorio ya no está disponible");
        }
        if separate {
            self.back();
            let canonical = tree
                .path
                .canonicalize()
                .unwrap_or_else(|_| tree.path.clone());
            if let Some(i) = self.workspace.projects.iter().position(|v| {
                v.path == tree.path || v.path.canonicalize().is_ok_and(|path| path == canonical)
            }) {
                self.open_project(lab, i);
            } else {
                let mut next = self.workspace.projects[p].clone();
                let base = Project::from_path(tree.path);
                next.path = base.path;
                next.name = base.name;
                next.checkout = None;
                next.group = "Worktrees".into();
                self.workspace.projects.push(next);
                self.persist();
                self.open_project(lab, self.workspace.projects.len() - 1);
            }
            return;
        }
        if let Err(e) = lab.launch(p, Some(tree.path.clone()), None) {
            return self.error(e);
        }
        let project = &mut self.workspace.projects[p];
        project.checkout = (tree.path != project.path).then(|| Box::new(tree));
        self.dismiss();
        self.close_reader();
        self.focus_terminal();
        self.query.clear();
        self.offset = 0;
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nul_delimited_checkouts_are_lossless_and_bare_repositories_are_excluded() {
        let trees=parse(b"worktree /bare\0bare\0\0worktree /hello \nworld\0HEAD bbb1112aa6633\0detached\0\0worktree /invalid\xff\0\0worktree /my dir \0branch refs/heads/feature/slash\0locked pending edit\0\0");
        assert_eq!(trees.len(), 2);
        assert_eq!(trees[0].path, Path::new("/hello \nworld"));
        assert_eq!(trees[0].branch, "HEAD · bbb1112aa");
        assert_eq!(trees[1].path, Path::new("/my dir "));
        assert_eq!(trees[1].branch, "feature/slash");
    }
    #[test]
    fn runtime_directory_is_never_serialized_over_the_original() {
        let mut p = Project::from_path("/project".into());
        p.checkout = Some(Box::new(Checkout {
            path: "/other".into(),
            branch: "wip".into(),
        }));
        assert_eq!(p.root(), Path::new("/other"));
        let saved = serde_json::to_value(&p).unwrap();
        assert_eq!(saved["path"], "/project");
        assert!(saved.get("checkout").is_none());
    }
}

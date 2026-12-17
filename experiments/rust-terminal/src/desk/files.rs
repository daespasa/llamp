//! Only enumerate a directory after an explicit expansion. Requests carry
//! identities so changing projects, collapsing a branch or cancelling wins.
use super::*;
use crate::preview::Source;
use sheet::Editor;
use std::path::{Path, PathBuf};

struct Node {
    name: String,
    depth: usize,
    dir: bool,
    state: Branch,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Branch {
    Closed,
    Loading(u64),
    Expanded,
}
#[derive(Default)]
pub struct Files {
    next: u64,
    tree: Option<Tree>,
    pub picker: Vec<PathBuf>,
    drag: Option<(usize, Source, u64)>,
}
struct Tree {
    root: PathBuf,
    rows: Vec<Node>,
    visible: Vec<usize>,
    query: Editor,
    focus: bool,
    hidden: bool,
    selected: usize,
    top: usize,
    status: String,
    request: u64,
}
const START: i32 = HEADER + 90;
const STEP: i32 = 28;
const LIMIT: usize = 25_000;

fn entries(source: &Source) -> Result<(Vec<Node>, bool)> {
    let v = termy_quota::files::list(&source.root, &source.parts).map_err(anyhow::Error::msg)?;
    let mut rows: Vec<_> = v["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let name = row["name"].as_str()?;
            if name.chars().any(|c| c.is_control()) {
                return None;
            }
            Some(Node {
                name: name.into(),
                dir: row["dir"].as_bool()?,
                state: Branch::Closed,
                depth: source.parts.len(),
            })
        })
        .collect();
    rows.sort_by_cached_key(|n| (!n.dir, n.name.to_lowercase()));
    Ok((rows, v["truncated"] == true))
}
fn file_icon(name: &str) -> Icon {
    match name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp" | "svg" | "tiff" | "tif" | "ico" => {
            ico!("image-x-generic")
        }
        "js" | "ts" | "py" | "rs" | "sql" | "php" | "html" | "json" | "ini" | "css" | "sh" => {
            ico!("code")
        }
        _ => ico!("file"),
    }
}
impl Tree {
    fn filter(&mut self, reset: bool) {
        let q = self.query.text.to_lowercase();
        let mut skipped = None;
        self.visible.clear();
        for (i, n) in self.rows.iter().enumerate() {
            if skipped.is_some_and(|depth| n.depth > depth) {
                continue;
            }
            skipped = None;
            if !self.hidden && n.name.starts_with('.') {
                skipped = Some(n.depth);
                continue;
            }
            if q.is_empty() || n.name.to_lowercase().contains(&q) {
                self.visible.push(i)
            }
        }
        if reset {
            self.selected = 0;
            self.top = 0;
        }
        self.selected = self.selected.min(self.visible.len().saturating_sub(1));
    }
    fn source(&self, i: usize) -> Option<Source> {
        let mut depth = self.rows.get(i)?.depth + 1;
        let mut parts = Vec::with_capacity(depth);
        for node in self.rows[..=i].iter().rev() {
            if node.depth < depth {
                parts.push(node.name.clone());
                depth = node.depth;
                if depth == 0 {
                    break;
                }
            }
        }
        parts.reverse();
        Some(Source {
            root: self.root.clone(),
            parts,
        })
    }
    fn collapse(&mut self, i: usize) {
        let depth = self.rows[i].depth;
        let end = i
            + 1
            + self.rows[i + 1..]
                .iter()
                .take_while(|n| n.depth > depth)
                .count();
        self.rows.drain(i + 1..end);
        self.rows[i].state = Branch::Closed;
        self.filter(false);
    }
    fn scroll(&mut self, delta: isize, max: usize) {
        self.selected = self
            .selected
            .saturating_add_signed(delta)
            .min(self.visible.len().saturating_sub(1));
        self.top = self
            .top
            .min(self.selected)
            .max((self.selected + 1).saturating_sub(max));
    }
}
impl Desk {
    pub fn has_tree(&self) -> bool {
        self.files.tree.is_some()
    }
    pub fn exit_tree(&mut self) {
        if self.files.tree.take().is_some() {
            self.files.drag = None;
            self.dirty = true;
            self.redraw = true
        }
    }
    pub(super) fn file_hint(&self, i: usize) -> Option<(String, String)> {
        let tree = self.files.tree.as_ref()?;
        let path = tree.source(i)?.path();
        Some((tree.rows.get(i)?.name.clone(), path.display().to_string()))
    }
    pub fn sync_files(&mut self, lab: &Lab) {
        let t = &lab.tabs[lab.active];
        if self.reader.as_ref().is_some_and(|v| v.id != t.id) {
            self.close_reader();
        }
        if let Some(tree) = &self.files.tree
            && tree.root != self.workspace.projects[self.project(lab)].root()
        {
            self.start_tree(lab);
        }
    }
    fn start_tree(&mut self, lab: &Lab) {
        let p = self.project(lab);
        let root = self.workspace.projects[p].root().to_owned();
        let hidden = self.files.tree.as_ref().is_some_and(|tree| tree.hidden);
        self.files.next += 1;
        let request = self.files.next;
        self.files.tree = Some(Tree {
            root: root.clone(),
            rows: vec![],
            visible: vec![],
            focus: true,
            selected: 0,
            top: 0,
            query: Editor::default(),
            hidden,
            status: "Leyendo carpeta…".into(),
            request,
        });
        self.read_branch(
            Source {
                root,
                parts: vec![],
            },
            request,
            true,
        );
        self.dirty = true;
        self.redraw = true;
    }
    fn read_branch(&self, source: Source, request: u64, is_root: bool) {
        let jobs = self.jobs.sender.clone();
        thread::spawn(move || {
            let result = entries(&source);
            jobs.post(move |d, _| {
                let Some(tree) = &mut d.files.tree else {
                    return;
                };
                let start = if is_root {
                    if tree.request != request {
                        return;
                    }
                    0
                } else {
                    let Some(i) = tree
                        .rows
                        .iter()
                        .position(|n| n.state == Branch::Loading(request))
                    else {
                        return;
                    };
                    tree.rows[i].state = if result.is_ok() {
                        Branch::Expanded
                    } else {
                        Branch::Closed
                    };
                    i + 1
                };
                let selected = tree.visible.get(tree.selected).copied();
                match result {
                    Ok((mut rows, cut)) => {
                        let left = LIMIT.saturating_sub(tree.rows.len());
                        tree.status = if left < rows.len() {
                            "Cierra alguna carpeta para ver más".into()
                        } else if cut {
                            "Solo las primeras 5000 entradas".into()
                        } else {
                            String::new()
                        };
                        rows.truncate(left);
                        let added = rows.len();
                        tree.rows.splice(start..start, rows);
                        tree.filter(false);
                        if let Some(i) = selected
                            && i >= start
                            && let Ok(pos) = tree.visible.binary_search(&(i + added))
                        {
                            tree.selected = pos
                        }
                    }
                    Err(e) => tree.status = e.to_string(),
                }
                d.dirty = true;
            });
        });
    }
    fn open_node(&mut self, lab: &Lab, i: usize) {
        let Some(tree) = self.files.tree.as_mut() else {
            return;
        };
        let Some(source) = tree.source(i) else { return };
        if !tree.rows[i].dir {
            tree.focus = false;
            self.preview_file(lab, source, 1);
        } else if tree.rows[i].state != Branch::Closed {
            tree.collapse(i)
        } else if source.parts.len() > 64 || tree.rows.len() >= LIMIT {
            tree.status = "Límite del árbol alcanzado".into();
        } else {
            self.files.next += 1;
            tree.rows[i].state = Branch::Loading(self.files.next);
            self.read_branch(source, self.files.next, false);
        }
    }
    fn tree_size(&self) -> usize {
        ((self.height - START - 38) / STEP).max(1) as usize
    }
    pub fn tree_key(&mut self, k: &str, m: input::Modifiers) -> Option<A> {
        let max = self.tree_size();
        let tree = self.files.tree.as_mut()?;
        if !tree.focus {
            return None;
        }
        let current = tree.visible.get(tree.selected).copied();
        match k {
            "escape" if !tree.query.text.is_empty() => {
                tree.query = Editor::default();
                tree.filter(true)
            }
            "escape" | "tab" => tree.focus = false,
            "up" => tree.scroll(-1, max),
            "down" => tree.scroll(1, max),
            "pageup" => tree.scroll(-(max as isize), max),
            "pagedown" => tree.scroll(max as isize, max),
            "enter" => return Some(current.map_or(A::None, A::Node)),
            "right" | "left" if tree.query.text.is_empty() => {
                if let Some(i) = current {
                    if tree.rows[i].dir
                        && ((k == "right") == (tree.rows[i].state == Branch::Closed))
                    {
                        return Some(A::Node(i));
                    }
                    if k == "left" && tree.rows[i].depth > 0 {
                        if let Some(pos) = tree.visible[..tree.selected]
                            .iter()
                            .rposition(|j| tree.rows[*j].depth < tree.rows[i].depth)
                        {
                            tree.selected = pos;
                            tree.scroll(0, max)
                        }
                    } else if k == "right" {
                        tree.scroll(1, max);
                    }
                }
            }
            "v" if m.ctrl => return Some(A::Paste(crate::transfer::Kind::Text)),
            "h" if m.ctrl => return Some(A::HiddenFiles),
            "f5" => return Some(A::ReloadFiles),
            _ if m.ctrl && !matches!(k, "u" | "a") || m.alt => return None,
            _ => {
                tree.query.key(k, m);
                tree.filter(true)
            }
        }
        Some(A::None)
    }
    pub fn focus_terminal(&mut self) {
        if let Some(tree) = &mut self.files.tree
            && tree.focus
        {
            tree.focus = false;
            self.dirty = true;
        }
    }
    pub fn paste_filter(&mut self, value: &str) -> bool {
        if let Some(tree) = &mut self.files.tree
            && tree.focus
        {
            tree.query.insert(value);
            tree.filter(true);
            self.dirty = true;
            return true;
        }
        false
    }
    pub fn tree_click(&mut self, lab: &Lab, a: A, button: u8) -> A {
        let Some(tree) = &mut self.files.tree else {
            return A::None;
        };
        if button == 4 || button == 5 {
            tree.top = tree
                .top
                .saturating_add_signed(if button == 4 { -4 } else { 4 });
            return A::None;
        }
        if let A::Node(i) = a
            && let Ok(index) = tree.visible.binary_search(&i)
        {
            tree.selected = index;
            tree.focus = true;
            if button == 1
                && let Some(src) = tree.source(i)
            {
                self.files.drag = Some((i, src, lab.tabs[lab.active].id));
            }
            return A::None;
        }
        if button == 1 { a } else { A::None }
    }
    pub fn end_file_drag(&mut self, lab: &mut Lab, x: i32, y: i32) -> Option<A> {
        let (i, source, id) = self.files.drag.take()?;
        self.dirty = true;
        if lab.tabs[lab.active].id != id {
            return Some(A::None);
        }
        if self.in_terminal(x, y) {
            if let Some(t) = self.drop_target(lab, x, y) {
                self.paste_paths(lab, t, &crate::transfer::quote(&source.path()));
            } else {
                self.message = "Suelta la ruta en una terminal local en espera".into()
            }
        } else if self.target(x, y) == A::Node(i)
            && self
                .files
                .tree
                .as_ref()
                .and_then(|t| t.source(i))
                .is_some_and(|s| s.path() == source.path())
        {
            return Some(A::Node(i));
        }
        Some(A::None)
    }
    pub fn tree_sidebar(
        &mut self,
        c: &impl Connection,
        win: u32,
        gc: u32,
        project: usize,
    ) -> Result<()> {
        let max = self.tree_size();
        let tree = self.files.tree.as_mut().unwrap();
        tree.top = tree.top.min(tree.visible.len().saturating_sub(max));
        let paint = &mut self.paint;
        paint.begin(SIDE, START - HEADER, PANE);
        paint.icon(18, 19, ico!("tree"), MINT);
        paint.text(44, 32, 118, "Archivos", TEXT, 17.);
        for (x, a, icon) in [
            (160, A::PickFile, ico!("document-open")),
            (188, A::ReloadFiles, ico!("view-refresh")),
            (216, A::Files, ico!("caption-close")),
        ] {
            if self.hover == a {
                paint.rect(x - 4, 15, 24, 24, 6, ACTIVE)
            }
            paint.icon(x, 19, icon, MUTED);
            self.hits.push(Hit {
                x: x - 4,
                y: HEADER + 14,
                w: 25,
                h: 26,
                action: a,
            });
        }
        paint.rect(
            10,
            48,
            SIDE - 20,
            32,
            8,
            if tree.focus { RULE } else { HOVER },
        );
        paint.icon(20, 56, ico!("edit-find"), MUTED);
        if tree.query.text.is_empty() {
            paint.text(45, 69, SIDE - 60, "Filtrar archivos visibles", MUTED, 15.);
            if tree.focus {
                paint.rect(42, 56, 1, 16, 0, MINT)
            }
        } else {
            paint.text(
                44,
                69,
                SIDE - 60,
                &tree.query.visible(tree.focus, SIDE - 60),
                TEXT,
                15.,
            );
        }
        self.hits.push(Hit {
            x: 10,
            y: HEADER + 48,
            w: SIDE - 20,
            h: 32,
            action: A::FilterFiles,
        });
        paint.rect(SIDE - 1, 0, 1, START - HEADER, 0, RULE);
        paint.show(c, win, gc, 0, HEADER)?;
        for j in 0..max {
            let y = START + j as i32 * STEP;
            paint.begin(SIDE, STEP, PANE);
            if let Some(&i) = tree.visible.get(tree.top + j) {
                let n = &tree.rows[i];
                let a = A::Node(i);
                let x = 14 + (n.depth as i32 * 14).min(100);
                let active = tree.selected == tree.top + j;
                if active || self.hover == a {
                    paint.rect(
                        9,
                        1,
                        SIDE - 18,
                        STEP - 2,
                        6,
                        if active { ACTIVE } else { HOVER },
                    )
                }
                if n.dir {
                    paint.icon(
                        x,
                        6,
                        if n.state == Branch::Closed {
                            ico!("pan-end")
                        } else {
                            ico!("pan-down")
                        },
                        MUTED,
                    )
                }
                paint.icon(
                    x + 18,
                    6,
                    if n.dir {
                        ico!("folder")
                    } else {
                        file_icon(&n.name)
                    },
                    if matches!(n.state, Branch::Loading(_)) {
                        MINT
                    } else if n.dir {
                        0x94b9ed
                    } else {
                        MUTED
                    },
                );
                paint.text(x + 42, 19, SIDE - x - 54, &n.name, TEXT, 15.);
                self.hits.push(Hit {
                    x: 9,
                    y,
                    w: SIDE - 18,
                    h: STEP,
                    action: a,
                });
            } else if j == 0 {
                paint.text(
                    18,
                    20,
                    SIDE - 28,
                    if tree.status.is_empty() {
                        "Sin coincidencias"
                    } else {
                        &tree.status
                    },
                    MUTED,
                    15.,
                );
            }
            paint.rect(SIDE - 1, 0, 1, STEP, 0, RULE);
            paint.show(c, win, gc, 0, y)?;
        }
        let y = START + (max as i32) * STEP;
        let h = (self.height - y).max(1);
        paint.begin(SIDE, h, PANE);
        paint.rect(SIDE - 1, 0, 1, h, 0, RULE);
        paint.rect(12, h - 37, SIDE - 24, 1, 0, RULE);
        paint.text(
            16,
            h - 14,
            140,
            if tree.status.is_empty() {
                &self.workspace.projects[project].name
            } else {
                &tree.status
            },
            MUTED,
            14.,
        );
        paint.text(
            162,
            h - 14,
            78,
            if tree.hidden {
                "✓ Ocultos"
            } else {
                "Ocultos"
            },
            if tree.hidden { MINT } else { MUTED },
            14.,
        );
        self.hits.push(Hit {
            x: 153,
            y: self.height - 36,
            w: SIDE - 154,
            h: 36,
            action: A::HiddenFiles,
        });
        paint.show(c, win, gc, 0, y)
    }
    fn picker(&mut self, root: PathBuf) {
        if self
            .sheets
            .last()
            .is_some_and(|s| matches!(s.page, Page::PickFile(_)))
        {
            self.back()
        }
        self.files.next += 1;
        let page = Page::PickFile(self.files.next);
        let mut path = root.to_string_lossy().to_string();
        if !path.ends_with('/') {
            path.push('/')
        }
        self.show(
            Sheet::new(
                page,
                "Abrir archivo",
                "Ruta local · Solo lectura",
                ico!("document-open"),
                vec![Field::text("open", "Ruta", path)],
            )
            .form("Abrir"),
        );
        self.files.picker.clear();
        let jobs = self.jobs.sender.clone();
        thread::spawn(move || {
            let source = Source {
                root: root.clone(),
                parts: vec![],
            };
            let result = entries(&source);
            jobs.post(move |d, _| {
                let Some(sheet) = d.sheets.last_mut().filter(|s| s.page == page) else {
                    return;
                };
                if let Some(p) = root.parent() {
                    d.files.picker.push(p.to_owned());
                    sheet
                        .rows
                        .push(Field::action("Carpeta superior", ico!("go-up"), A::Pick(0)));
                }
                match result {
                    Ok((rows, cut)) => {
                        for n in rows {
                            let a = A::Pick(d.files.picker.len());
                            d.files.picker.push(root.join(&n.name));
                            let icon = if n.dir {
                                ico!("folder")
                            } else {
                                file_icon(&n.name)
                            };
                            sheet.rows.push(Field::action(n.name, icon, a));
                        }
                        if cut {
                            sheet.error = "Se muestran las primeras 5000 entradas".into()
                        }
                    }
                    Err(e) => sheet.error = e.to_string(),
                }
                sheet.filter();
                d.dirty = true;
                d.redraw = true;
            });
        });
    }
    pub fn pick_path(&mut self, lab: &Lab, path: &Path) {
        if path.is_dir() {
            self.picker(path.to_path_buf());
        } else if self
            .sheets
            .iter()
            .rev()
            .nth(1)
            .is_some_and(|s| s.page == Page::RegisterTool)
        {
            self.back();
            let sheet = self.sheets.last_mut().unwrap();
            sheet.rows[0] = Field::text("exe", "Ejecutable", path.to_string_lossy());
            sheet.selected = 0;
        } else {
            match Source::file(path) {
                Ok(source) => {
                    self.back();
                    self.preview_file(lab, source, 1)
                }
                Err(e) => self.error(e),
            }
        }
    }
    pub fn picked_path(&mut self, lab: &Lab) {
        let text = self.sheets.last().unwrap().field("open");
        let p = self.workspace.projects[self.project(lab)].root().join(text);
        self.pick_path(lab, &p)
    }
    pub fn files_action(&mut self, lab: &Lab, a: A) {
        match a {
            A::Files if self.has_tree() => self.exit_tree(),
            A::Files if self.width < 420 => {
                self.picker(self.workspace.projects[self.project(lab)].root().to_owned())
            }
            A::Files | A::ReloadFiles => self.start_tree(lab),
            A::PickFile => {
                self.picker(self.workspace.projects[self.project(lab)].root().to_owned())
            }
            A::Pick(i) => {
                if let Some(path) = self.files.picker.get(i).cloned() {
                    self.pick_path(lab, &path)
                }
            }
            A::Node(i) => self.open_node(lab, i),
            A::FilterFiles => {
                if let Some(tree) = &mut self.files.tree {
                    tree.focus = true;
                    tree.query.all = true;
                }
            }
            A::HiddenFiles => {
                if let Some(tree) = &mut self.files.tree {
                    tree.hidden = !tree.hidden;
                    tree.filter(true);
                }
            }
            _ => {}
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_level_only_and_no_project_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        std::fs::create_dir(path.join("sub")).unwrap();
        std::fs::write(path.join("sub/inside"), b"a").unwrap();
        std::fs::write(path.join("readme.md"), b"b").unwrap();
        std::os::unix::fs::symlink(path.join("sub"), path.join("link")).unwrap();
        let mut src = Source {
            root: path.into(),
            parts: vec![],
        };
        let (rows, _) = entries(&src).unwrap();
        assert_eq!(
            rows.iter().map(|n| &n.name).collect::<Vec<_>>(),
            ["sub", "readme.md"]
        );
        src.parts.push("link".into());
        assert!(entries(&src).is_err());
    }
}

//! Linux workspace shell. Stable data is imported into a separate preview profile.
mod paint;
use super::*;
use paint::*;

use x11rb::connection::Connection;

macro_rules! ico {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name))
    };
}
mod terminal;
mod tools;
const SIDE: i32 = 248;
const HEADER: i32 = 44;
const MENU: i32 = 244;

mod agents;
mod attachment;
mod blocks;
mod browser;
mod choices;
mod complete;
pub(crate) mod devices;
mod engine;
mod files;
mod flows;
mod hints;
mod jira;
mod jobs;
mod move_session;
mod notes;
mod palette;
mod preferences;
mod projects;
mod quota;
mod reader;
mod sessions;
mod sheet;
mod store;
mod timing;
mod workspace;
mod worktrees;
use sheet::{Field, Page, Sheet};
use workspace::{Project, Workspace};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    RedrawFocus(usize),
    Browser,
    SystemBrowser,
    WindowBrowser,
    CloseBrowser,
    Jira(jira::Jira),
    Notes(notes::Notes),
    Tool(tools::Tool),
    Files,
    PickFile,
    Pick(usize),
    HiddenFiles,
    ReloadFiles,
    FilterFiles,
    Node(usize),
    Read(reader::Op),
    Filter(Filter),
    Quotas(usize),
    RefreshQuotas,
    Session(usize),
    StartAgent(usize, Option<usize>, bool),
    Options(usize),
    Choose(usize),
    QuickAgent(usize, Option<usize>),
    RemoveQuick(usize, usize),
    Accounts(usize),
    Blocks,
    Block(usize),
    CopyBlock(usize, bool),
    Explain(Option<usize>),
    Complete,
    Accept,
    DismissHint,
    Palette,
    History,
    Insert(u64),
    ClearHistory,
    Alerts,
    FocusSession(u64),
    Flow(usize, usize),
    EditFlow(usize, Option<usize>),
    DeleteFlow(usize, usize),
    Devices,
    Pinned(usize),
    CloneDevice(usize),
    Device(usize),
    EditDevice(Option<usize>),
    LinkDevice(usize),
    PinDevice(usize),
    RemoveDevice(usize),
    HideHost(usize),
    RevealHosts,
    Connect(usize, bool),
    MoveSession(u64),
    Attach(u64, usize),
    ProjectMenu,
    EditProject(Option<usize>),
    RemoveProject(usize),
    EditAgent(Option<usize>),
    RemoveAgent(usize),
    Browse(&'static str),
    Folder(usize),
    Import,
    Fold(Option<usize>),
    Favorite(usize),
    Trees(usize),
    Worktree(usize),
    Back,
    Submit,
    Preferences,
    About,
    Help,
    License(usize),
    Background,
    None,
    Toggle,
    Search,
    FindProject,
    Clear,
    Switch,
    New(usize),
    Agent(usize, usize),
    Select(usize),
    Project(usize),
    Rename(usize),
    Close(usize),
    Stop(u64),
    More,
    Copy,
    Paste(crate::transfer::Kind),
    SelectAll,
    Find,
    FindNext(bool, bool),
    Divide,
    SplitAt(u64),
    CopyLocation(u64),
    Zoom(i16),
    Item(usize),
    Minimize,
    Maximize,
    Quit,
    Exit,
    Move,
    Resize(u32),
    Next,
    Prev,
}
use Action as A;
struct Hit {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    action: A,
}
impl Hit {
    fn contains(&self, x: i32, y: i32) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
}
struct Entry(Icon, String, A);
struct Popup {
    x: i32,
    y: i32,
    items: Vec<Entry>,
    selected: usize,
    top: usize,
    visible: usize,
}
impl Popup {
    fn focus(&mut self, n: usize) {
        self.selected = n.min(self.items.len() - 1);
        self.top = self
            .top
            .min(self.selected)
            .max((self.selected + 1).saturating_sub(self.visible));
    }
    fn scroll(&mut self, delta: isize) {
        self.top = self
            .top
            .saturating_add_signed(delta)
            .min(self.items.len() - self.visible);
        self.selected = self.selected.clamp(self.top, self.top + self.visible - 1);
    }
    fn row(&self, x: i32, y: i32) -> Option<usize> {
        if !(self.x..self.x + MENU).contains(&x) || y < self.y {
            return None;
        }
        let n = ((y - self.y) / 34) as usize;
        (n < self.visible).then_some(n + self.top)
    }
}
enum Edit {
    Find,
    Search,
    Rename(usize),
}
pub struct Desk {
    workspace: Workspace,
    store: store::Store,
    browser: Option<browser::Browser>,
    dock: Option<Box<browser::Panel>>,
    web_request: Option<browser::Request>,
    jira: jira::Issues,
    library: notes::Library,
    toolbox: tools::Inventory,
    files: files::Files,
    reader: Option<reader::Reader>,
    loading: bool,
    jobs: jobs::Jobs,
    drag: Option<move_session::Drag>,
    devices: Vec<devices::Device>,
    flows: Vec<flows::Flow>,
    generation: u64,
    engine: engine::Engine,
    completion: complete::Completion,
    clipboard: Option<String>,
    blocks: blocks::Blocks,
    quotas: quota::Quotas,
    projects: projects::Projects,
    trees: Option<worktrees::Trees>,
    sheets: Vec<Sheet>,
    pub redraw: bool,
    paint: Paint,
    width: i32,
    height: i32,
    hidden: bool,
    remote_bar: bool,
    sessions: bool,
    pub focused: bool,
    filter: Filter,
    hint: hints::Hint,
    timer: timing::Timer,
    age_due: Option<std::time::Instant>,
    offset: usize,
    hits: Vec<Hit>,
    hover: A,
    menu: Option<Popup>,
    edit: Option<Edit>,
    input: String,
    query: String,
    pub message: String,
    missing: bool,
    pub dirty: bool,
    pub maximized: bool,
}
impl Desk {
    pub fn new(lab: &mut Lab) -> Result<Self> {
        let workspace = Workspace::load();
        let mut desk = Self {
            workspace,
            store: store::Store::default(),
            browser: None,
            dock: None,
            web_request: None,
            jira: Default::default(),
            library: Default::default(),
            toolbox: Default::default(),
            files: Default::default(),
            reader: None,
            loading: false,
            jobs: jobs::Jobs::new(lab),
            drag: None,
            devices: vec![],
            flows: vec![],
            generation: 0,
            engine: engine::Engine::default(),
            completion: complete::Completion::default(),
            clipboard: None,
            blocks: blocks::Blocks::default(),
            quotas: quota::Quotas::default(),
            projects: projects::Projects::default(),
            trees: None,
            sheets: vec![],
            redraw: false,
            paint: Paint::new()?,
            width: 1300,
            height: 800,
            hidden: false,
            remote_bar: false,
            sessions: false,
            focused: true,
            filter: Filter::All,
            hint: Default::default(),
            timer: Default::default(),
            age_due: None,
            offset: 0,
            hits: vec![],
            hover: A::None,
            menu: None,
            edit: None,
            input: String::new(),
            query: String::new(),
            message: String::new(),
            missing: false,
            dirty: true,
            maximized: false,
        };
        lab.font = desk.workspace.font;
        lab.cursor = desk.workspace.cursor();
        desk.message = desk.workspace.warning.clone().unwrap_or_default();
        desk.resize(lab, 1300, 800);
        if desk
            .workspace
            .select_available(&termy_quota::profiles::home())
            && desk.message.is_empty()
        {
            desk.message = "Carpeta no disponible. Revisa la ruta en Editar proyecto.".into();
        }
        desk.launch(lab, desk.workspace.selected, None)?;
        if desk.workspace.restore {
            for (i, p) in desk.workspace.projects.iter().enumerate() {
                if i != desk.workspace.selected
                    && desk.workspace.open_projects.contains(&p.path)
                    && p.path.is_absolute()
                    && p.path.is_dir()
                    && let Err(e) = desk.launch(lab, i, None)
                {
                    desk.message = e.to_string();
                }
            }
            lab.focus(0);
        }
        desk.watch_quota();
        if desk.workspace.welcome {
            desk.prefs(true);
        }
        Ok(desk)
    }
    fn launch(&self, lab: &mut Lab, p: usize, agent: Option<usize>) -> Result<()> {
        let path = self.workspace.projects[p].root().to_owned();
        anyhow::ensure!(path.is_dir(), "Directorio no disponible");
        let program = agent
            .map(|i| self.workspace.codex(i, None, false, None))
            .transpose()?;
        lab.launch(p, Some(path), program)
    }
    fn project(&self, lab: &Lab) -> usize {
        let p = lab.tabs[lab.active].project;
        if p < self.workspace.projects.len() {
            p
        } else {
            self.workspace.selected
        }
    }
    /// Reopen one local shell per project. A remote tab can be organised
    /// inside a project but is never evidence of a local shell to restart.
    fn update_selection(&mut self, lab: &Lab) -> bool {
        let w = &mut self.workspace;
        let mut changed = false;
        if let Some(t) = lab.tabs.get(lab.active)
            && t.project < w.projects.len()
            && w.selected != t.project
        {
            w.selected = t.project;
            changed = true;
        }
        if !w.restore {
            let removed = !w.open_projects.is_empty();
            w.open_projects.clear();
            return changed || removed;
        }
        let mut ids = lab
            .tabs
            .iter()
            .filter(|t| t.device.is_none() && t.project < w.projects.len())
            .map(|t| t.project)
            .collect::<Vec<_>>();
        ids.sort_unstable();
        ids.dedup();
        let paths = ids.iter().map(|&i| &w.projects[i].path);
        if paths.clone().ne(w.open_projects.iter()) {
            w.open_projects = paths.cloned().collect();
            changed = true;
        }
        changed
    }
    pub fn remember(&mut self, lab: &Lab) -> Result<()> {
        self.update_selection(lab);
        self.save_profile()
    }
    pub fn left(&self) -> i32 {
        if (self.width < 420)
            || (!self.has_tree() && !self.dragging() && (self.hidden || self.width < 680))
        {
            0
        } else {
            SIDE
        }
    }
    pub fn resize(&mut self, lab: &mut Lab, w: u16, h: u16) {
        self.hide_hint();
        self.width = w.into();
        self.height = h.into();
        if self.width < 420 {
            self.exit_tree()
        }
        self.menu = None;
        self.remote_bar = lab.tabs.get(lab.active).is_some_and(|t| t.device.is_some());
        let room = self.width - self.left();
        // Keep a useful PTY width underneath a full-width browser on a
        // narrow display. Reflowing to two columns would break its history.
        let terminal = if self.browser_width() >= room {
            room
        } else {
            room - self.browser_width()
        };
        lab.resize(
            terminal.max(1) as usize,
            (self.height as usize).saturating_sub(if self.remote_bar { 30 } else { 0 }),
        );
        self.dirty = true;
    }
    // Borrow labels so moving over the sidebar never clones the workspace.
    fn rows<'a>(
        workspace: &'a Workspace,
        sessions: bool,
        filter: Filter,
        query: &str,
        lab: &'a Lab,
    ) -> Vec<(A, &'a str)> {
        let projects = &workspace.projects;
        let query = query.to_lowercase();
        let matches = |a: &str, b: &str| {
            query.is_empty() || format!("{a} {b}").to_lowercase().contains(&query)
        };
        let mut rows = Vec::new();
        if sessions {
            let mut independent = false;
            for (i, t) in lab
                .tabs
                .iter()
                .enumerate()
                .filter(|(_, t)| t.project == devices::INDEPENDENT && t.matches_filter(filter))
            {
                if !matches("Dispositivos SSH", &t.title) {
                    continue;
                }
                if !independent {
                    rows.push((A::None, "Dispositivos SSH"));
                    independent = true;
                }
                rows.push((A::Select(i), t.title.as_str()));
            }
            for (p, project) in projects.iter().enumerate() {
                let mut header = false;
                for (i, t) in lab.tabs.iter().enumerate().filter(|(_, t)| t.project == p) {
                    if !t.matches_filter(filter) || !matches(&project.name, &t.title) {
                        continue;
                    }
                    if !header {
                        rows.push((A::None, project.name.as_str()));
                        header = true;
                    }
                    rows.push((A::Select(i), t.title.as_str()));
                }
            }
        } else {
            if query.is_empty()
                && (!workspace.favorites.is_empty()
                    || workspace.devices.iter().any(|d| d["pin"] == true))
            {
                rows.push((A::Fold(None), "Favoritos"));
                if !workspace.collapsed.iter().any(|g| g == "Favoritos") {
                    rows.extend(workspace.favorites.iter().filter_map(|&i| {
                        projects.get(i).map(|p| (A::Project(i), p.name.as_str()))
                    }));
                    rows.extend(
                        workspace
                            .devices
                            .iter()
                            .enumerate()
                            .filter(|(_, d)| d["pin"] == true)
                            .filter_map(|(i, d)| Some((A::Pinned(i), d["name"].as_str()?))),
                    );
                }
            }
            // Preserve first-seen group order and the original project IDs.
            let mut indices = std::collections::HashMap::new();
            let mut groups = Vec::<Vec<usize>>::new();
            for (i, project) in projects.iter().enumerate() {
                let group = *indices.entry(&project.group).or_insert_with(|| {
                    groups.push(Vec::new());
                    groups.len() - 1
                });
                if matches(&project.group, &project.name)
                    || project.subtitle.to_lowercase().contains(&query)
                {
                    groups[group].push(i);
                }
            }
            for group in groups {
                if let Some(&first) = group.first() {
                    rows.push((A::Fold(Some(first)), &projects[first].group));
                    if query.is_empty() && workspace.collapsed.contains(&projects[first].group) {
                        continue;
                    }
                    rows.extend(
                        group
                            .into_iter()
                            .map(|p| (A::Project(p), projects[p].name.as_str())),
                    );
                }
            }
        }
        rows
    }
    fn visible(&self) -> usize {
        (self.height - HEADER - 184 - if self.sessions { 32 } else { 0 }).max(0) as usize / 32
    }
    fn tab_range(&self, active: usize, total: usize) -> (usize, usize, i32) {
        let space = (self.width - self.left().max(120) - 118).max(1);
        let count = total.min((space / 112).max(1) as usize);
        let first = active.saturating_sub(count - 1).min(total - count);
        (first, first + count, (space / count as i32).min(188))
    }
    fn hit(&mut self, x: i32, y: i32, w: i32, h: i32, action: A) {
        self.hits.push(Hit { x, y, w, h, action });
    }
    fn header(&mut self, lab: &Lab) {
        let w = self.width;
        let p = self.project(lab);
        self.paint.begin(w, HEADER, PANE);
        self.paint.rect(0, 43, w, 1, 0, RULE);
        for (i, (icon, action)) in [
            (ico!("sidebar-show"), A::Toggle),
            (ico!("list-add"), A::New(p)),
            (ico!("view-more-horizontal"), A::More),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 10 + i as i32 * 34;
            if self.hover == action {
                self.paint.rect(x, 7, 30, 30, 7, ACTIVE);
            }
            self.paint.icon(x + 7, 14, icon, TEXT);
            self.hit(x, 6, 30, 32, action);
        }
        let tabs = Self::tab_ids(lab, self.workspace.all_tabs);
        let total = tabs.clone().count();
        let pos = tabs
            .clone()
            .position(|i| i == lab.active)
            .unwrap_or_default();
        let (first, end, span) = self.tab_range(pos, total);
        let origin = self.left().max(120);
        if end - first < total && self.left() > 0 {
            self.paint
                .text(158, 27, 46, &format!("{}/{}", pos + 1, total), MUTED, 14.);
            for (x, icon, a) in [
                (122, ico!("go-previous"), A::Prev),
                (204, ico!("go-next"), A::Next),
            ] {
                if self.hover == a {
                    self.paint.rect(x, 7, 30, 30, 7, ACTIVE);
                }
                self.paint.icon(x + 7, 14, icon, TEXT);
                self.hit(x, 6, 30, 32, a);
            }
        }
        if self.left() > 0 && end - first == total {
            for (x, a, icon) in [
                (112, A::Files, ico!("tree")),
                (146, A::Palette, ico!("command")),
                (180, A::Browser, ico!("web-browser")),
                (214, A::Divide, ico!("view-dual")),
            ] {
                if self.hover == a
                    || a == A::Files && self.has_tree()
                    || a == A::Divide && lab.divider_ratio().is_some()
                {
                    self.paint.rect(x, 7, 30, 30, 7, ACTIVE)
                }
                self.paint.icon(
                    x + 7,
                    14,
                    icon,
                    if a == A::Files && self.has_tree() {
                        MINT
                    } else {
                        TEXT
                    },
                );
                self.hit(x, 6, 30, 32, a);
            }
        }
        for (slot, i) in tabs.skip(first).take(end - first).enumerate() {
            let tab = &lab.tabs[i];
            let x = origin + slot as i32 * span;
            let selected = i == lab.active;
            let fg = if selected { TEXT } else { MUTED };
            if selected || self.hover == A::Select(i) || self.hover == A::Close(i) {
                self.paint
                    .rect(x, 6, span - 4, 32, 7, if selected { ACTIVE } else { HOVER });
            }
            let (glyph, tint) = self.tab_icon(tab, fg);
            self.paint.icon(x + 10, 14, glyph, tint);
            if tab.activity.notice {
                self.paint.icon(x + span - 30, 14, ico!("bell"), 0xf3c575);
            }
            let title = if tab.activity.done {
                std::borrow::Cow::Owned(format!("{} · fin", tab.title))
            } else {
                std::borrow::Cow::Borrowed(tab.title.as_str())
            };
            self.paint.text(x + 34, 27, span - 69, &title, fg, 16.);
            self.hit(x, 5, span - 4, 34, A::Select(i));
            if selected || self.hover == A::Select(i) || self.hover == A::Close(i) {
                self.paint.icon(
                    x + span - 30,
                    14,
                    ico!("window-close"),
                    if self.hover == A::Close(i) {
                        ALERT
                    } else {
                        MUTED
                    },
                );
                self.hit(x + span - 36, 7, 32, 30, A::Close(i));
            }
        }
        for (i, (icon, action)) in [
            (ico!("caption-close"), A::Quit),
            (
                if self.maximized {
                    ico!("caption-restore")
                } else {
                    ico!("caption-maximize")
                },
                A::Maximize,
            ),
            (ico!("caption-minimize"), A::Minimize),
        ]
        .into_iter()
        .enumerate()
        {
            let x = w - 40 - 36 * i as i32;
            if self.hover == action {
                self.paint.rect(
                    x,
                    6,
                    34,
                    32,
                    6,
                    if action == A::Quit { 0x9a3842 } else { ACTIVE },
                );
            }
            self.paint.icon(x + 9, 14, icon, TEXT);
            self.hit(x, 5, 34, 34, action);
        }
    }
    fn sidebar(&mut self, c: &impl Connection, win: u32, gc: u32, lab: &Lab) -> Result<()> {
        let p = self.project(lab);
        if self.dragging() {
            return self.drop_targets(c, win, gc);
        }
        if self.has_tree() {
            return self.tree_sidebar(c, win, gc, p);
        }
        self.schedule_ages(lab);
        if self.sessions {
            self.filters(c, win, gc, lab)?;
        }
        self.paint.begin(SIDE, 88, PANE);
        self.paint.rect(
            10,
            9,
            192,
            34,
            8,
            if self.hover == A::Session(p) {
                0x303136
            } else {
                ACTIVE
            },
        );
        self.paint.icon(21, 18, ico!("document-new"), TEXT);
        self.paint.text(46, 31, 145, "Nueva sesión", TEXT, 16.);
        self.paint.text(159, 31, 44, "Alt N", MUTED, 14.);
        self.hit(10, 53, 192, 34, A::Session(p));
        self.paint.rect(
            207,
            9,
            31,
            34,
            7,
            if self.hover == A::ProjectMenu {
                0x33363c
            } else {
                ACTIVE
            },
        );
        self.paint.icon(214, 18, ico!("folder-new"), TEXT);
        self.hit(207, 53, 31, 34, A::ProjectMenu);
        self.paint.rect(10, 51, 228, 30, 7, 0x0a0b0d);
        self.paint.icon(20, 58, ico!("edit-find"), MUTED);
        let editing = matches!(self.edit, Some(Edit::Search));
        let hint = if self.sessions {
            "Buscar sesiones"
        } else {
            "Buscar proyectos"
        };
        let label = if editing {
            format!("{}▏", self.query)
        } else if self.query.is_empty() {
            hint.into()
        } else {
            self.query.clone()
        };
        self.paint.text(
            44,
            71,
            164,
            &label,
            if editing || !self.query.is_empty() {
                TEXT
            } else {
                MUTED
            },
            15.,
        );
        self.hit(10, 95, 228, 30, A::Search);
        if !self.query.is_empty() {
            self.paint.icon(213, 58, ico!("window-close"), MUTED);
            self.hit(209, 95, 28, 30, A::Clear);
        }
        self.paint.rect(SIDE - 1, 0, 1, 88, 0, RULE);
        self.paint.show(c, win, gc, 0, HEADER)?;
        let rows = Self::rows(
            &self.workspace,
            self.sessions,
            self.filter,
            &self.query,
            lab,
        );
        let visible = self.visible();
        self.offset = self.offset.min(rows.len().saturating_sub(visible));
        let mut y = HEADER + 88 + if self.sessions { 32 } else { 0 };
        for (a, text) in rows.iter().skip(self.offset).take(visible) {
            self.paint.begin(SIDE, 32, PANE);
            self.paint.rect(SIDE - 1, 0, 1, 32, 0, RULE);
            if let A::Fold(_) = a {
                let closed =
                    self.query.is_empty() && self.workspace.collapsed.iter().any(|g| g == text);
                self.paint.icon(
                    15,
                    9,
                    if closed {
                        ico!("go-next")
                    } else {
                        ico!("go-down")
                    },
                    MUTED,
                );
                self.paint.text(36, 23, SIDE - 60, text, MUTED, 14.4);
                self.hits.push(Hit {
                    x: 8,
                    y,
                    w: 230,
                    h: 32,
                    action: *a,
                });
            } else if *a == A::None {
                self.paint.text(18, 23, SIDE - 32, text, MUTED, 14.);
            } else {
                let active =
                    *a == A::Project(lab.tabs[lab.active].project) || *a == A::Select(lab.active);
                if active || self.hover == *a {
                    self.paint
                        .rect(9, 1, 229, 30, 6, if active { ACTIVE } else { HOVER });
                }
                let fg = if active { TEXT } else { 0xcbd0da };
                let base = if active { MINT } else { MUTED };
                let (glyph, tint, detail) = if let A::Project(i) = a {
                    let project = &self.workspace.projects[*i];
                    let glyph = if self.workspace.favorites.contains(i) {
                        ico!("starred")
                    } else {
                        projects::icon(&project.icon, ico!("folder"))
                    };
                    (
                        glyph,
                        projects::color(&project.color, base),
                        project
                            .checkout
                            .as_ref()
                            .map_or(project.subtitle.as_str(), |v| v.branch.as_str()),
                    )
                } else if let A::Pinned(i) = a {
                    let d = &self.workspace.devices[*i];
                    (
                        projects::icon(d["icon"].as_str().unwrap_or(""), ico!("server")),
                        projects::color(d["color"].as_str().unwrap_or(""), base),
                        "SSH",
                    )
                } else if let A::Select(i) = a {
                    let (glyph, tint) = self.tab_icon(&lab.tabs[*i], base);
                    (glyph, tint, lab.tabs[*i].state_label())
                } else {
                    (ico!("utilities-terminal"), base, "")
                };
                self.paint.icon(20, 8, glyph, tint);
                if detail.is_empty() {
                    self.paint.text(45, 21, 155, text, fg, 15.8);
                } else {
                    self.paint.text(45, 14, 163, text, fg, 15.5);
                    self.paint.text(45, 28, 163, detail, MUTED, 13.2);
                }
                if let A::Select(i) = a {
                    let t = &lab.tabs[*i];
                    if t.activity.notice {
                        self.paint.icon(209, 8, ico!("bell"), 0xf3c575);
                    } else {
                        self.paint.text(193, 21, 40, &t.age(), MUTED, 13.4);
                    }
                }
                if let A::Project(i) = a {
                    if lab
                        .tabs
                        .iter()
                        .any(|t| t.project == *i && t.activity.notice)
                    {
                        self.paint.icon(189, 8, ico!("bell"), 0xf3c575);
                    }
                    let n = lab.tabs.iter().filter(|t| t.project == *i).count();
                    if n > 0 {
                        self.paint.text(
                            212,
                            21,
                            21,
                            &n.to_string(),
                            if active { MINT } else { MUTED },
                            14.,
                        );
                    }
                }
                self.hits.push(Hit {
                    x: 9,
                    y,
                    w: 229,
                    h: 32,
                    action: *a,
                });
            }
            self.paint.show(c, win, gc, 0, y)?;
            y += 32;
        }
        if rows.is_empty() {
            self.paint.begin(SIDE, 32, PANE);
            self.paint.text(18, 21, 216, "Sin resultados", MUTED, 15.);
            self.paint.show(c, win, gc, 0, y)?;
            y += 32;
        }
        while y < self.height - 96 {
            let h = (self.height - 96 - y).min(72);
            self.paint.begin(SIDE, h, PANE);
            self.paint.rect(SIDE - 1, 0, 1, h, 0, RULE);
            self.paint.show(c, win, gc, 0, y)?;
            y += h;
        }
        self.shortcuts(c, win, gc, p)?;
        self.paint.begin(SIDE, 56, PANE);
        self.paint.rect(0, 0, SIDE, 1, 0, RULE);
        self.paint.icon(
            17,
            20,
            if self.sessions {
                ico!("folder")
            } else {
                ico!("utilities-terminal")
            },
            TEXT,
        );
        let name = if self.sessions {
            format!("Proyectos  {}", self.workspace.projects.len())
        } else {
            format!("Sesiones  {}", lab.tabs.len())
        };
        self.paint.text(41, 33, 81, &name, TEXT, 14.6);
        if self.hover == A::Devices {
            self.paint.rect(115, 11, 54, 34, 8, ACTIVE);
        }
        self.paint.icon(119, 20, ico!("server"), MUTED);
        self.paint.text(139, 33, 30, "SSH", TEXT, 14.);
        self.paint
            .text(175, 33, 41, &self.workspace.username(), MUTED, 14.);
        self.hit(0, self.height - 56, 115, 56, A::Switch);
        self.hit(115, self.height - 56, 56, 56, A::Devices);
        self.hit(171, self.height - 56, SIDE - 171, 56, A::Preferences);
        self.paint.icon(SIDE - 29, 20, ico!("settings"), MUTED);
        self.paint.show(c, win, gc, 0, self.height - 56)
    }
    pub fn overlay(&self) -> bool {
        !self.sheets.is_empty()
            || self.menu.is_some()
            || matches!(self.hover, A::Quotas(_))
            || self.hint.content.is_some()
            || !self.message.is_empty()
            || matches!(self.edit, Some(Edit::Rename(_) | Edit::Find))
    }
    pub fn redraw_focus(
        &mut self,
        c: &impl Connection,
        win: u32,
        gc: u32,
        previous: usize,
    ) -> Result<bool> {
        if self.dirty || self.redraw {
            return Ok(false);
        }
        let Some(sheet) = self.sheets.last_mut() else {
            return Ok(false);
        };
        sheet.draw(
            &mut self.paint,
            c,
            win,
            gc,
            (self.width, self.height),
            Some(previous),
        )?;
        Ok(true)
    }
    pub fn draw(&mut self, c: &impl Connection, win: u32, gc: u32, lab: &Lab) -> Result<()> {
        if self.dirty {
            self.hits.clear();
            self.header(lab);
            self.paint.show(c, win, gc, 0, 0)?;
            if self.left() > 0 {
                self.sidebar(c, win, gc, lab)?;
            }
            if self.reader.is_some() {
                self.draw_reader(c, win, gc)?;
            }
            if self.remote_bar {
                self.remote_footer(c, win, gc, lab)?;
            }
            self.dirty = false;
        }
        self.schedule_ui();
        if self
            .sheets
            .last()
            .is_some_and(|s| s.page == Page::Session && !s.field("account").is_empty())
        {
            let i = self.chosen_account();
            let color = self.workspace.account_color(i);
            let detail = self.brief(i);
            if let Some(row) = self.sheets.last_mut().unwrap().rows.get_mut(2) {
                row.color = color;
                row.hint = detail;
            }
        }
        if let Some(sheet) = self.sheets.last_mut() {
            return sheet.draw(&mut self.paint, c, win, gc, (self.width, self.height), None);
        }
        if let Some(menu) = &self.menu {
            for (i, Entry(icon, title, action)) in menu
                .items
                .iter()
                .enumerate()
                .skip(menu.top)
                .take(menu.visible)
            {
                self.paint.begin(MENU, 34, POP);
                if menu.selected == i {
                    self.paint.rect(4, 2, MENU - 8, 30, 6, 0x35373f);
                }
                let fg = if matches!(action, A::Close(_) | A::Exit) {
                    ALERT
                } else {
                    TEXT
                };
                self.paint.icon(
                    13,
                    9,
                    icon,
                    if let A::Agent(_, i) = action {
                        self.workspace.account_color(*i)
                    } else {
                        fg
                    },
                );
                self.paint.text(40, 22, MENU - 52, title, fg, 15.8);
                let y = (i - menu.top) * 34;
                if menu.items.len() > menu.visible {
                    let scale = menu.visible * 34;
                    let top = menu.top * scale / menu.items.len();
                    let bottom = (menu.top + menu.visible) * scale / menu.items.len();
                    let from = top.saturating_sub(y);
                    let to = bottom.saturating_sub(y).min(34);
                    if to > from {
                        self.paint
                            .rect(MENU - 4, from as i32, 2, (to - from) as i32, 1, 0x73767f);
                    }
                }
                self.paint.popup(
                    c,
                    win,
                    gc,
                    (menu.x, menu.y + y as i32),
                    (
                        i == menu.top,
                        i + 1 == (menu.top + menu.visible).min(menu.items.len()),
                    ),
                )?;
            }
        } else if matches!(self.edit, Some(Edit::Find)) {
            self.search_bar(c, win, gc)?;
        } else if let A::Quotas(i) = self.hover
            && self.message.is_empty()
            && self.edit.is_none()
        {
            self.paint.begin(296, 80, POP);
            self.paint.text(
                14,
                22,
                256,
                &self.workspace.profiles[i].name,
                self.workspace.account_color(i),
                15.8,
            );
            self.paint.text(14, 43, 268, &self.brief(i), TEXT, 15.);
            self.paint
                .text(14, 65, 268, &self.quota_reset(i), MUTED, 14.);
            self.paint
                .show(c, win, gc, self.left() + 6, self.height - 128)?;
        } else if self.hint.content.is_some() && self.message.is_empty() && self.edit.is_none() {
            self.draw_hint(c, win, gc)?;
        } else if self.overlay() {
            let text = if matches!(self.edit, Some(Edit::Rename(_))) {
                format!("Nombre   {}▏", self.input)
            } else {
                self.message.clone()
            };
            self.paint.begin(330, 40, POP);
            self.paint.text(14, 25, 303, &text, TEXT, 16.);
            self.paint.show(c, win, gc, self.left() + 10, HEADER + 4)?;
        }
        Ok(())
    }
    fn popup(&mut self, x: i32, y: i32, items: Vec<Entry>) {
        let x = x.clamp(0, (self.width - MENU).max(0));
        if items.is_empty() {
            return;
        }
        let visible = items.len().min((self.height / 34).max(1) as usize);
        let y = y.clamp(0, (self.height - visible as i32 * 34).max(0));
        self.menu = Some(Popup {
            x,
            y,
            items,
            visible,
            top: 0,
            selected: 0,
        });
        self.edit = None;
        self.dirty = true;
    }
    fn options(&mut self, lab: &Lab, x: i32, y: i32, target: A) {
        let index = match target {
            A::Select(i) | A::Close(i) => Some(i),
            A::Project(_) => None,
            _ => Some(lab.active),
        };
        let p = match target {
            A::Project(i) => i,
            _ => {
                let p = lab.tabs[index.unwrap()].project;
                if p == devices::INDEPENDENT {
                    self.workspace.selected
                } else {
                    p
                }
            }
        };
        let mut items = vec![Entry(ico!("list-add"), "Nueva terminal".into(), A::New(p))];
        for (i, path) in self.workspace.profiles.iter().enumerate() {
            items.push(Entry(ico!("codex"), path.name.clone(), A::Agent(p, i)));
        }
        if let Some(tab) = index {
            if lab.tabs[tab].device.is_some() && target != A::More {
                let t = &lab.tabs[tab];
                items.insert(
                    0,
                    Entry(
                        ico!("folder"),
                        "Mover sesión a…".into(),
                        A::MoveSession(t.id),
                    ),
                );
                if t.project != devices::INDEPENDENT {
                    items.insert(
                        1,
                        Entry(
                            ico!("server"),
                            "Separar del proyecto".into(),
                            A::Attach(t.id, devices::INDEPENDENT),
                        ),
                    );
                }
            }
            items.push(Entry(
                ico!("document-edit"),
                "Renombrar pestaña".into(),
                A::Rename(tab),
            ));
            if target != A::More {
                let t = &lab.tabs[tab];
                let divided = lab.is_split(t.project);
                items.push(Entry(
                    ico!("utilities-terminal"),
                    "Abrir sesión".into(),
                    A::Select(tab),
                ));
                items.push(Entry(
                    ico!("view-dual"),
                    if divided {
                        "Reunir paneles"
                    } else {
                        "Dividir panel"
                    }
                    .into(),
                    A::SplitAt(t.id),
                ));
                items.push(Entry(
                    ico!("copy-path"),
                    if t.device.is_some() {
                        "Copiar destino"
                    } else {
                        "Copiar ruta"
                    }
                    .into(),
                    A::CopyLocation(t.id),
                ));
            }
            items.push(Entry(
                ico!("window-close"),
                "Cerrar pestaña".into(),
                A::Close(tab),
            ));
        }
        if target == A::More {
            items.insert(
                1,
                Entry(ico!("command"), "Paleta de comandos".into(), A::Palette),
            );
            items.push(Entry(
                ico!("sidebar-show"),
                "Alternar barra lateral".into(),
                A::Toggle,
            ));
            items.push(Entry(
                ico!("edit-find"),
                "Buscar proyecto".into(),
                A::FindProject,
            ));
            items.push(Entry(
                ico!("utilities-terminal"),
                "Proyectos y sesiones".into(),
                A::Switch,
            ));
        }
        if target == A::More {
            items.push(Entry(
                ico!("tree"),
                "Archivos del proyecto".into(),
                A::Files,
            ));
            items.push(Entry(
                ico!("document-open"),
                "Abrir archivo…".into(),
                A::PickFile,
            ));
            items.extend([
                Entry(
                    ico!("view-dual"),
                    if lab.divider_ratio().is_some() {
                        "Reunir paneles"
                    } else {
                        "Dividir terminal"
                    }
                    .into(),
                    A::Divide,
                ),
                Entry(ico!("web-browser"), "Navegador".into(), A::Browser),
                Entry(ico!("server"), "Dispositivos SSH".into(), A::Devices),
                Entry(
                    ico!("issue"),
                    "Buscar en Jira".into(),
                    A::Jira(jira::Jira::Open),
                ),
                Entry(
                    ico!("accessories-text-editor"),
                    "Notas de Obsidian".into(),
                    A::Notes(notes::Notes::Open),
                ),
                Entry(ico!("keyboard"), "Atajos de teclado".into(), A::Help),
                Entry(ico!("profile"), "Acerca de Llamp".into(), A::About),
            ]);
            if lab.tabs[lab.active].device.is_none() {
                items.extend(Self::project_commands(p));
            }
            items.push(Entry(
                ico!("command"),
                "Herramientas y cuentas".into(),
                A::Tool(tools::Tool::Open),
            ));
            items.push(Entry(
                ico!("settings"),
                "Perfil y preferencias".into(),
                A::Preferences,
            ));
        }
        if let A::Project(i) = target {
            items.insert(
                0,
                Entry(
                    ico!("document-edit"),
                    "Editar proyecto y agentes".into(),
                    A::EditProject(Some(i)),
                ),
            );
            items.insert(
                1,
                Entry(
                    ico!("starred"),
                    if self.workspace.favorites.contains(&i) {
                        "Quitar de favoritos"
                    } else {
                        "Añadir a favoritos"
                    }
                    .into(),
                    A::Favorite(i),
                ),
            );
            items.insert(
                2,
                Entry(ico!("branch"), "Ramas y worktrees".into(), A::Trees(i)),
            );
            items.extend(Self::project_commands(i));
        }
        self.popup(x, y, items);
    }
    fn target(&self, x: i32, y: i32) -> A {
        if let Some(m) = &self.menu {
            return m.row(x, y).map_or(A::None, A::Item);
        }
        let edge = match (x < 4, x >= self.width - 4, y < 4, y >= self.height - 4) {
            (true, _, true, _) => Some(0),
            (_, true, true, _) => Some(2),
            (_, true, _, true) => Some(4),
            (true, _, _, true) => Some(6),
            (_, _, true, _) => Some(1),
            (_, true, _, _) => Some(3),
            (_, _, _, true) => Some(5),
            (true, _, _, _) => Some(7),
            _ => None,
        };
        if let Some(n) = edge
            && !self.maximized
        {
            return A::Resize(n);
        }
        self.hits
            .iter()
            .rev()
            .find(|h| h.contains(x, y))
            .map(|h| h.action)
            .unwrap_or(if y < HEADER { A::Move } else { A::None })
    }
    pub fn motion(&mut self, x: i32, y: i32) -> bool {
        if self.extend_reader(x, y) || self.drag_motion(x, y) {
            return true;
        }
        let a = if x < 0 || y < 0 {
            A::None
        } else {
            self.target(x, y)
        };
        if a == self.hover {
            return false;
        }
        if !self.sheets.is_empty() {
            return false;
        }
        self.hover = a;
        self.arm_hint(x, y);
        if let A::Item(i) = a
            && let Some(m) = &mut self.menu
        {
            m.selected = i;
        }
        self.dirty = true;
        true
    }
    pub fn changed(&mut self) {
        self.menu = None;
        self.edit = None;
        self.drag = None;
        self.hide_hint();
        self.hover = A::None;
        self.dirty = true;
    }
    pub fn click(&mut self, lab: &Lab, x: i32, y: i32, button: u8) -> A {
        if let Some(sheet) = self.sheets.last_mut() {
            return sheet.click(x, y, button, &self.paint);
        }
        let a = self.target(x, y);
        self.hide_hint();
        self.hover = A::None;
        if let Some(menu) = &mut self.menu {
            self.dirty = true;
            if matches!(button, 4 | 5) {
                menu.scroll(if button == 4 { -3 } else { 3 });
                return A::None;
            }
            let action = match (button, a) {
                (1, A::Item(i)) => menu.items[i].2,
                _ => A::None,
            };
            self.menu = None;
            return action;
        }
        self.edit = None;
        self.message.clear();
        self.dirty = true;
        if y >= HEADER && x < self.left() && self.has_tree() && !self.dragging() {
            return self.tree_click(lab, a, button);
        }
        if self.reader.is_some()
            && x >= self.left()
            && y >= HEADER
            && y < self.height - if self.remote_bar { 30 } else { 0 }
        {
            self.focus_terminal();
            return self.reader_click(a, button, x, y);
        }
        if button == 4 || button == 5 {
            let up = button == 4;
            if self.dragging() {
                self.scroll_move(up);
                return A::None;
            }
            if y < HEADER {
                return if up { A::Prev } else { A::Next };
            }
            if x < self.left() {
                self.offset = self.offset.saturating_add_signed(if up { -3 } else { 3 });
            } else {
                lab.tabs[lab.active]
                    .screen
                    .lock()
                    .unwrap()
                    .scroll_display(Scroll::Delta(if up { 3 } else { -3 }));
            }
            return A::None;
        }
        if button == 3
            && let A::Agent(p, _) | A::Session(p) = a
        {
            return A::Accounts(p);
        }
        if button == 3 && matches!(a, A::Pinned(_)) {
            return a;
        }
        if button == 3 {
            self.options(lab, x, y, a);
            return A::None;
        }
        if button == 2
            && let A::Select(i) | A::Close(i) = a
        {
            return A::Close(i);
        }
        if button == 1
            && let A::Select(i) = a
        {
            self.start_move(&lab.tabs[i], x, y);
        }
        if button == 1 { a } else { A::None }
    }
    pub fn key(&mut self, lab: &Lab, key: &str, ctrl: bool, shift: bool, alt: bool) -> Option<A> {
        self.hide_hint();
        if self.dragging() {
            if key == "escape" {
                self.drag = None;
                self.dirty = true;
            }
            return Some(A::None);
        }
        if let Some(sheet) = self.sheets.last_mut() {
            if ctrl
                && key.eq_ignore_ascii_case("x")
                && let Some(editor) = sheet.editor()
                && editor.multi
            {
                if let Some(text) = editor.cut() {
                    self.clipboard = Some(text);
                    return Some(A::Copy);
                }
                return Some(A::None);
            }
            return Some(sheet.key(key, input::Modifiers { ctrl, alt, shift }));
        }
        self.dirty = true;
        if !self.message.is_empty() {
            self.message.clear();
            if key == "escape" {
                return Some(A::None);
            }
        }
        if let Some(m) = &mut self.menu {
            let n = m.items.len();
            match key {
                "up" => m.focus((m.selected + n - 1) % n),
                "tab" if shift => m.focus((m.selected + n - 1) % n),
                "down" | "tab" => m.focus((m.selected + 1) % n),
                "home" => m.focus(0),
                "end" => m.focus(n - 1),
                "pageup" => m.focus(m.selected.saturating_sub(m.visible)),
                "pagedown" => m.focus(m.selected + m.visible),
                "enter" => {
                    let action = m.items[m.selected].2;
                    self.menu = None;
                    return Some(action);
                }
                "escape" => self.menu = None,
                _ => {}
            }
            return Some(A::None);
        }
        if self.edit.is_none() {
            if ctrl && alt && key.eq_ignore_ascii_case("v") {
                return Some(A::Paste(crate::transfer::Kind::Image));
            }
            if ctrl && shift && key.eq_ignore_ascii_case("l") {
                return Some(A::Files);
            }
            if ctrl && shift && key.eq_ignore_ascii_case("o") {
                return Some(A::PickFile);
            }
            let m = input::Modifiers { ctrl, shift, alt };
            if let Some(a) = self.tree_key(key, m) {
                return Some(a);
            }
            if let Some(a) = self.reader_key(key, m) {
                return Some(a);
            }
        }
        if ctrl && shift && key.eq_ignore_ascii_case("v") {
            return Some(A::Paste(crate::transfer::Kind::Text));
        }
        if ctrl && shift && key.eq_ignore_ascii_case("c") {
            return Some(A::Copy);
        }
        if matches!(self.edit, Some(Edit::Find)) {
            return Some(self.find_key(key, ctrl, shift));
        }
        if let Some(edit) = &self.edit {
            let rename = matches!(edit, Edit::Rename(_));
            let value = if rename {
                &mut self.input
            } else {
                self.offset = 0;
                &mut self.query
            };
            match key {
                "escape" => {
                    if !rename {
                        value.clear();
                    }
                    self.edit = None;
                }
                "enter" => {
                    if let Edit::Rename(i) = edit {
                        return Some(A::Rename(*i));
                    }
                    self.edit = None;
                    return Some(
                        Self::rows(
                            &self.workspace,
                            self.sessions,
                            self.filter,
                            &self.query,
                            lab,
                        )
                        .into_iter()
                        .find(|r| matches!(r.0, A::Project(_) | A::Select(_)))
                        .map_or(A::None, |r| r.0),
                    );
                }
                "backspace" => {
                    value.pop();
                }
                "u" if ctrl => value.clear(),
                _ if key.chars().count() == 1 && !ctrl && value.len() < 128 => value.push_str(key),
                _ => {}
            }
            return Some(A::None);
        }
        match key.to_ascii_lowercase().as_str() {
            "tab" if !ctrl && !shift && !alt && lab.tabs[lab.active].foreground() => {
                Some(A::Complete)
            }
            "right" if !ctrl && !shift && !alt && lab.tabs[lab.active].suggestion.is_some() => {
                Some(A::Accept)
            }
            "escape" if lab.tabs[lab.active].suggestion.is_some() => Some(A::DismissHint),
            "d" if ctrl && shift => Some(A::Divide),
            "f" if ctrl && shift => Some(A::Find),
            "e" if ctrl && shift => Some(A::Blocks),
            "b" if ctrl && shift => Some(A::Browser),
            "j" if ctrl && shift => Some(A::Jira(jira::Jira::Open)),
            "n" if ctrl && shift => Some(A::Notes(notes::Notes::Open)),
            "s" if ctrl && shift => Some(A::Devices),
            "a" if ctrl && shift => Some(A::SelectAll),
            "insert" if shift => Some(A::Paste(crate::transfer::Kind::Primary)),
            "+" | "=" if ctrl => Some(A::Zoom(1)),
            "-" if ctrl => Some(A::Zoom(-1)),
            "0" if ctrl => Some(A::Zoom(0)),
            "p" if ctrl && (shift || lab.tabs[lab.active].foreground()) => Some(A::Palette),
            "r" if ctrl && lab.tabs[lab.active].foreground() => Some(A::History),
            "k" if ctrl && lab.tabs[lab.active].foreground() => Some(A::FindProject),
            "b" if ctrl => Some(A::Toggle),
            "n" if alt => Some(A::Session(self.project(lab))),
            "1" | "2" | "3" if alt && !ctrl => {
                let p = self.project(lab);
                let idx = (key.as_bytes()[0] - b'1') as usize;
                if idx < self.workspace.projects[p].agents.len() {
                    Some(A::StartAgent(p, Some(idx), false))
                } else {
                    Some(A::Session(p))
                }
            }
            "f1" => Some(A::Help),
            "," if ctrl => Some(A::Preferences),
            "q" if ctrl && shift => Some(A::Quit),
            "f2" => Some(A::Rename(lab.active)),
            "t" if ctrl && shift => Some(A::New(self.project(lab))),
            "w" if ctrl && shift => Some(A::Close(lab.active)),
            "tab" if ctrl => Some(A::Select(Self::adjacent_tab(lab, true, shift))),
            "pagedown" if ctrl => Some(A::Next),
            "pageup" if ctrl => Some(A::Prev),
            _ => {
                self.dirty = false;
                None
            }
        }
    }
    pub fn act(&mut self, lab: &mut Lab, a: A) -> A {
        let p = self.project(lab);
        let mut launch = None;
        if self
            .sheets
            .last()
            .is_some_and(|s| matches!(s.page, Page::Palette(..)))
            && !matches!(
                a,
                A::None | A::Back | A::Paste(crate::transfer::Kind::Text) | A::Copy | A::Insert(_)
            )
        {
            self.dismiss();
        }
        match a {
            A::Browser => self.web(),
            A::SystemBrowser => self.submit_web(browser::Target::System),
            A::WindowBrowser => self.submit_web(browser::Target::Window),
            A::CloseBrowser => self.close_web(),
            A::Jira(op) => return self.jira(lab, op),
            A::Notes(op) => self.notes(lab, op),
            A::Tool(op) => {
                if let Err(e) = self.tool(lab, op) {
                    self.error(e)
                }
            }
            A::Files
            | A::HiddenFiles
            | A::FilterFiles
            | A::ReloadFiles
            | A::PickFile
            | A::Pick(_)
            | A::Node(_) => self.files_action(lab, a),
            A::Read(op) => return self.read_action(lab, op),
            A::Complete => {
                self.complete(lab, true);
                return A::None;
            }
            A::Accept => {
                self.accept_suggestion(lab);
                return A::None;
            }
            A::DismissHint => {
                lab.tabs[lab.active].suggestion = None;
                return A::None;
            }
            A::Flow(p, i) => self.flow(p, i),
            A::EditFlow(p, i) => self.edit_flow(p, i),
            A::DeleteFlow(p, i) => self.remove_flow(p, i),
            A::MoveSession(id) => self.destinations(lab, id),
            A::Attach(id, dest) => self.attach(lab, id, dest),
            A::Devices => {
                self.dismiss();
                self.devices(lab);
            }
            A::Pinned(idx) => {
                self.devices = self.inventory(p, false).0;
                if let Some(i) = self.devices.iter().position(|d| d.saved == Some(idx)) {
                    self.device(lab, i);
                }
            }
            A::CloneDevice(i) => self.duplicate_device(i),
            A::Device(i) => self.device(lab, i),
            A::EditDevice(i) => self.edit_device(i),
            A::RemoveDevice(i) => self.confirm_device(i),
            A::HideHost(i) => {
                self.workspace
                    .hidden_hosts
                    .push(self.devices[i].target.clone());
                self.reload_devices(lab);
            }
            A::RevealHosts => {
                self.workspace.hidden_hosts.clear();
                self.reload_devices(lab);
            }
            A::Connect(i, sftp) => {
                if let Err(e) = self.connect_device(lab, i, sftp) {
                    self.error(e)
                }
            }
            A::PinDevice(i) => self.update_device(lab, i, true),
            A::LinkDevice(i) => self.update_device(lab, i, false),
            A::Palette => self.palette(lab, false),
            A::History => self.palette(lab, true),
            A::Insert(id) => self.insert(lab, id),
            A::ClearHistory => self.clear_history(p),
            A::Alerts => {
                self.workspace.notifications = !self.workspace.notifications;
                self.persist();
            }
            A::FocusSession(id) => {
                if let Some(idx) = lab.tabs.iter().position(|t| t.id == id) {
                    lab.focus(idx)
                }
            }
            A::Filter(filter) => {
                self.filter = filter;
                self.offset = 0;
            }
            A::Quotas(i) => self.quota_sheet(i),
            A::RefreshQuotas => self.refresh_quota(),
            A::Session(i) => self.new_session(i),
            A::Accounts(i) => self.accounts(i),
            A::StartAgent(i, j, resume) => self.start_agent(lab, i, j, resume),
            A::Options(i) => self.field_options(i),
            A::Choose(i) => self.choose(i),
            A::QuickAgent(p, i) => self.edit_agent(i, Some(p)),
            A::RemoveQuick(p, i) => self.remove_agent(i, Some(p)),
            A::Blocks => self.list_blocks(lab),
            A::Block(i) => self.block(i),
            A::CopyBlock(i, output) => {
                let b = &self.blocks.entries[i];
                self.clipboard = Some(if output {
                    b.output()
                } else {
                    b.command.clone()
                });
                return A::Copy;
            }
            A::Explain(i) => self.explain(lab, i),
            A::ProjectMenu => self.popup(
                8,
                90,
                vec![
                    Entry(
                        ico!("folder-new"),
                        "Añadir carpeta".into(),
                        A::EditProject(None),
                    ),
                    Entry(ico!("git"), "Importar proyectos Git".into(), A::Import),
                    Entry(ico!("branch"), "Ramas y worktrees".into(), A::Trees(p)),
                    Entry(
                        ico!("document-edit"),
                        "Editar proyecto y agentes".into(),
                        A::EditProject(Some(p)),
                    ),
                ],
            ),
            A::EditProject(i) => {
                self.dismiss();
                self.edit_project(i)
            }
            A::RemoveProject(i) => self.confirm_project(lab, i),
            A::EditAgent(i) => self.edit_agent(i, None),
            A::RemoveAgent(i) => self.remove_agent(i, None),
            A::Browse(key) => self.browse(key, None),
            A::Folder(i) => self.folder(i),
            A::Import => self.import_git(),
            A::Trees(i) => self.worktrees(i),
            A::Worktree(i) => self.open_tree(lab, i, false),
            A::Fold(i) => self.fold(i),
            A::Favorite(i) => self.favorite(i),
            A::Back => self.back(),
            A::Submit => self.submit(lab),
            A::Preferences => self.prefs(false),
            A::About => self.about(),
            A::License(i) => self.license(i),
            A::Help => self.help(),
            A::None => return A::None,
            A::Toggle if self.has_tree() => self.exit_tree(),
            A::Toggle => self.hidden = !self.hidden,
            A::Switch => {
                self.exit_tree();
                self.sessions = !self.sessions;
                self.hidden = false;
                self.query.clear();
                self.offset = 0;
            }
            A::Search | A::FindProject => {
                self.exit_tree();
                if a == A::FindProject && self.sessions {
                    self.sessions = false;
                    self.query.clear();
                }
                self.hidden = false;
                self.edit = Some(Edit::Search);
                self.offset = 0;
            }
            A::Clear => {
                self.query.clear();
                self.offset = 0;
            }
            A::Project(i) => {
                if i != lab.tabs[lab.active].project || lab.tabs[lab.active].device.is_some() {
                    if let Some(idx) = lab
                        .tabs
                        .iter()
                        .enumerate()
                        .filter(|(_, t)| t.project == i && t.device.is_none())
                        .max_by_key(|(_, t)| t.focused)
                        .map(|(i, _)| i)
                    {
                        lab.focus(idx);
                    } else {
                        launch = Some((i, None));
                    }
                }
            }
            A::Select(i) => {
                self.close_reader();
                self.focus_terminal();
                lab.focus(i)
            }
            A::SelectAll => lab.tabs[lab.active].select_all(),
            A::Find => {
                self.input.clear();
                self.edit = Some(Edit::Find);
                self.missing = false;
            }
            A::FindNext(back, repeat) => {
                let found = lab.tabs[lab.active].search(&self.input, back, repeat);
                self.missing = !self.input.is_empty() && !found;
            }
            A::Zoom(delta) => {
                lab.font = if delta == 0 {
                    12
                } else {
                    (lab.font as i16 + delta).clamp(8, 26) as u16
                }
            }
            A::CopyLocation(id) => {
                if let Some(t) = lab.tabs.iter().find(|t| t.id == id) {
                    self.clipboard = if let Some((device, _)) = &t.device {
                        Some(device.target.clone())
                    } else {
                        t.cwd().map(|p| p.to_string_lossy().into_owned())
                    };
                    if self.clipboard.is_some() {
                        return A::Copy;
                    }
                }
                self.error("Ruta no disponible");
            }
            A::SplitAt(id) => {
                if let Some(i) = lab.tabs.iter().position(|t| t.id == id) {
                    self.close_reader();
                    self.focus_terminal();
                    lab.focus(i);
                    return self.act(lab, A::Divide);
                }
            }
            A::Divide => {
                let path = self
                    .workspace
                    .projects
                    .get(lab.tabs[lab.active].project)
                    .map(|p| p.root().to_owned());
                if let Err(e) = lab.divide(path) {
                    self.message = e.to_string()
                }
            }
            A::Next | A::Prev => {
                let i = Self::adjacent_tab(lab, self.workspace.all_tabs, a == A::Prev);
                return self.act(lab, A::Select(i));
            }
            A::Close(i) => {
                let Some(t) = lab.tabs.get(i) else {
                    return A::None;
                };
                if t.status.get().is_none() {
                    self.confirm_close(t);
                } else {
                    return self.stop_session(lab, t.id);
                }
            }
            A::Stop(id) => {
                self.back();
                return self.stop_session(lab, id);
            }
            A::New(i) => launch = Some((i, None)),
            A::Agent(i, j) => launch = Some((i, Some(j))),
            A::More => self.options(lab, 76, 44, A::More),
            A::Rename(i) => {
                if matches!(self.edit, Some(Edit::Rename(_))) {
                    if !self.input.trim().is_empty() {
                        lab.tabs[i].title = self.input.trim().into();
                    }
                    self.edit = None;
                } else {
                    self.input = lab.tabs[i].title.clone();
                    self.edit = Some(Edit::Rename(i));
                }
            }
            A::Quit if !self.sheets.is_empty() => self.back(),
            A::Quit if lab.tabs.iter().all(|t| t.status.get().is_some()) => return A::Exit,
            A::Quit => self.popup(
                self.width - MENU - 6,
                43,
                vec![
                    Entry(ico!("go-previous"), "Cancelar".into(), A::None),
                    Entry(
                        ico!("caption-close"),
                        if lab.tabs.len() == 1 {
                            "Cerrar la sesión".into()
                        } else {
                            format!("Cerrar {} sesiones", lab.tabs.len())
                        },
                        A::Exit,
                    ),
                    Entry(
                        ico!("view-dual"),
                        "Mantener en segundo plano".into(),
                        A::Background,
                    ),
                ],
            ),

            _ => return a,
        }
        if let Some((i, agent)) = launch {
            match self.launch(lab, i, agent) {
                Ok(()) => self.dismiss(),
                Err(e) => self.error(e),
            }
        }
        self.dirty = true;
        A::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_menu_wheel_and_keyboard_hit_the_same_item() {
        let mut menu = Popup {
            x: 7,
            y: 5,
            items: (0..15)
                .map(|i| Entry(ico!("file"), i.to_string(), A::None))
                .collect(),
            selected: 0,
            top: 0,
            visible: 5,
        };
        menu.focus(14);
        assert_eq!(menu.row(8, 5 + 4 * 34), Some(14));
        assert_eq!(menu.row(8, 5 + 5 * 34), None);
        menu.scroll(-3);
        assert_eq!(menu.row(8, 5), Some(7));
        assert_eq!(menu.selected, 11);
        menu.focus(0);
        assert_eq!(menu.top, 0);
        menu.scroll(100);
        assert_eq!(menu.selected, 10);
    }

    #[test]
    fn search_keeps_workspace_ids_and_first_seen_group_order() {
        let projects =
            [("API", "Dev"), ("Notas", "Personal"), ("Móvil", "Dev")].map(|(name, group)| {
                Project {
                    name: name.into(),
                    group: group.into(),
                    path: std::path::PathBuf::new(),
                    ..Default::default()
                }
            });
        let lab = Lab::empty(async_channel::bounded(1).0);
        let workspace = Workspace {
            projects: projects.to_vec(),
            ..Default::default()
        };
        let rows = |query| Desk::rows(&workspace, false, Filter::All, query, &lab);
        assert_eq!(
            rows(""),
            [
                (A::Fold(Some(0)), "Dev"),
                (A::Project(0), "API"),
                (A::Project(2), "Móvil"),
                (A::Fold(Some(1)), "Personal"),
                (A::Project(1), "Notas")
            ]
        );
        assert_eq!(
            rows("MÓV"),
            [(A::Fold(Some(2)), "Dev"), (A::Project(2), "Móvil")]
        );
        assert!(rows("nothing").is_empty());
    }
}

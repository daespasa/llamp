//! Import the previous Linux profile once. Leave the old files intact for rollback.
use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env, fs,
    io::Write,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};
use termy_quota::profiles;

const PROFILE: &str = if cfg!(feature = "packaged") {
    "llamp"
} else {
    "llamp-lab"
};

const MAX_CONFIG: u64 = 16 * 1024 * 1024;

type Extra = BTreeMap<String, Value>;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Agent {
    pub name: String,
    pub model: String,
    pub prompt: String,
    pub effort: String,
    #[serde(flatten)]
    pub extra: Extra,
}
impl Default for Agent {
    fn default() -> Self {
        Self {
            name: "Codex".into(),
            model: String::new(),
            prompt: String::new(),
            effort: "medium".into(),
            extra: Extra::new(),
        }
    }
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub name: String,
    pub path: PathBuf,
    pub group: String,
    pub subtitle: String,
    pub icon: String,
    pub color: String,
    #[serde(rename = "notesFolder")]
    pub notes_folder: String,
    pub agents: Vec<Agent>,
    #[serde(skip)]
    pub checkout: Option<Box<super::worktrees::Checkout>>,
    #[serde(flatten)]
    pub extra: Extra,
}
impl Project {
    pub fn root(&self) -> &Path {
        self.checkout.as_ref().map_or(&self.path, |c| &c.path)
    }
    pub fn from_path(path: PathBuf) -> Self {
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .to_string();
        Self {
            name,
            group: "Local".into(),
            path,
            ..Self::default()
        }
    }
}
#[derive(Clone, Debug)]
pub struct Account {
    pub name: String,
    pub root: PathBuf,
    pub program: Option<PathBuf>,
}
impl Account {
    pub fn discover() -> Vec<Self> {
        let mut available = profiles::profiles();
        if let Some(work) = available.get_mut("codex-work")
            && !work.exists()
            && profiles::home().join(".local/bin/codex-work").is_file()
        {
            *work = profiles::home().join(".codex");
        }
        if available
            .iter()
            .any(|(key, value)| key != "codex" && available.get("codex") == Some(value))
        {
            available.remove("codex");
        }
        let mut profiles: Vec<_> = available
            .into_iter()
            .map(|(name, root)| {
                let wrapper = profiles::home().join(".local/bin").join(&name);
                let program = if termy_quota::tools::executable(&wrapper) {
                    Some(wrapper)
                } else {
                    profiles::program(&name).or_else(|| profiles::program("codex"))
                };
                Self {
                    name,
                    root,
                    program,
                }
            })
            .collect();
        profiles.sort_by_key(|a| match a.name.as_str() {
            "codex-work" => 0,
            "codex-personal" => 1,
            "codex" => 3,
            _ => 2,
        });
        profiles
    }
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Workspace {
    pub projects: Vec<Project>,
    pub selected: usize,
    #[serde(rename = "nickname")]
    pub user: String,
    pub font: u16,
    pub terminal_font: String,
    pub interface_font: String,
    pub accent: String,
    pub default_account: String,
    pub favorites: Vec<usize>,
    pub collapsed: Vec<String>,
    pub open_projects: Vec<PathBuf>,
    pub restore: bool,
    pub all_tabs: bool,
    pub reduce_motion: bool,
    pub visible_quotas: Option<Vec<String>>,
    pub claude_usage: bool,
    pub welcome: bool,
    #[serde(default = "enabled")]
    pub notifications: bool,
    pub devices: Vec<Value>,
    pub hidden_hosts: Vec<String>,
    pub vault: Option<PathBuf>,
    pub manual: Vec<Value>,
    #[serde(flatten)]
    pub extra: Extra,
    #[serde(skip)]
    pub profiles: Vec<Account>,
    #[serde(skip)]
    pub location: PathBuf,
    #[serde(skip)]
    pub warning: Option<String>,
}
fn enabled() -> bool {
    true
}
fn directory(name: &str, default: &str) -> PathBuf {
    env::var_os(name)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| profiles::home().join(default))
}
pub fn data_root() -> PathBuf {
    directory("XDG_DATA_HOME", ".local/share")
}
pub fn data_dir() -> PathBuf {
    data_root().join(PROFILE)
}
pub fn private_dir(path: &Path) -> Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    Ok(())
}
pub fn history_path() -> Result<PathBuf> {
    let dir = data_dir();
    private_dir(&dir)?;
    let dest = dir.join("commands.sqlite3");
    if !dest.exists() {
        let tmp = tempfile::NamedTempFile::new_in(&dir)?;
        for name in ["termy", "io.github.daespasa.termy"] {
            let old = data_root().join(name).join("commands.sqlite3");
            if old.is_file() {
                let db = Connection::open_with_flags(old, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
                db.backup(rusqlite::DatabaseName::Main, tmp.path(), None)?;
                break;
            }
        }
        tmp.persist_noclobber(&dest)?;
    }
    Ok(dest)
}
fn legacy(path: &Path) -> Result<Option<Workspace>> {
    if !path.is_file() {
        return Ok(None);
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let raw: Option<Vec<u8>> = db
        .query_row(
            "SELECT CAST(value AS BLOB) FROM ItemTable WHERE key='termy-v1'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    let Some(raw) = raw else { return Ok(None) };
    let bytes = if raw.get(1) == Some(&0) {
        let (pairs, remainder) = raw.as_chunks::<2>();
        anyhow::ensure!(remainder.is_empty(), "Perfil UTF-16 incompleto");
        let wide: Vec<_> = pairs.iter().copied().map(u16::from_le_bytes).collect();
        String::from_utf16(&wide)?.into_bytes()
    } else {
        raw
    };
    let mut v: Value = serde_json::from_slice(&bytes)?;
    anyhow::ensure!(v.is_object(), "Perfil anterior no válido");
    let selected = v["selected"].clone();
    let mut active = 0;
    let mut favorites = vec![];
    let colors = [
        "Predeterminado",
        "Azul",
        "Menta",
        "Violeta",
        "Rosa",
        "Coral",
        "Ámbar",
        "Verde",
    ];
    let keys = [
        "default", "blue", "mint", "violet", "pink", "coral", "amber", "green",
    ];
    if let Some(projects) = v["projects"].as_array_mut() {
        for (i, p) in projects.iter_mut().enumerate() {
            anyhow::ensure!(p.is_object(), "Proyecto no válido");
            if p["path"] == selected {
                active = i;
            }
            if p["favorite"] == true {
                favorites.push(i)
            }
            if let Some(k) = colors.iter().position(|&s| s == p["color"]) {
                p["color"] = json!(keys[k]);
            }
            if !p["agents"].is_array() {
                p["agents"] = json!([]);
            }
            for agent in p["agents"].as_array_mut().into_iter().flatten() {
                anyhow::ensure!(agent.is_object(), "Agente no válido");
                agent["prompt"] = json!(agent["instruction"].as_str().unwrap_or(""));
            }
        }
    }
    v["selected"] = json!(active);
    v["favorites"] = json!(favorites);
    v["font"] = json!(
        (v["font"].as_f64().unwrap_or(16.) * 0.75)
            .round()
            .clamp(8., 26.) as u16
    );
    for (from, to) in [
        ("name", "nickname"),
        ("account", "default_account"),
        ("alerts", "notifications"),
        ("hiddenHosts", "hidden_hosts"),
        ("openProjects", "open_projects"),
        ("localTools", "manual"),
    ] {
        if !v[from].is_null() {
            v[to] = v[from].take();
        }
    }
    if v["devices"].is_null() {
        v["devices"] = json!(
            v["hosts"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|h| json!({"host":h}))
                .collect::<Vec<_>>()
        );
    }
    for device in v["devices"].as_array_mut().into_iter().flatten() {
        anyhow::ensure!(device.is_object(), "Dispositivo no válido");
        let user = device["user"].as_str().unwrap_or("");
        let host = device["host"].as_str().unwrap_or("");
        let target = if user.is_empty() {
            host.to_owned()
        } else {
            format!("{user}@{host}")
        };
        if device["name"].as_str().unwrap_or("").is_empty() {
            device["name"] = json!(host)
        }
        device["target"] = json!(target);
        if let Some(port) = device["port"].as_u64() {
            device["port"] = json!(port.to_string());
        }
        if let Some(k) = colors.iter().position(|&s| s == device["color"]) {
            device["color"] = json!(keys[k]);
        }
    }
    Ok(Some(serde_json::from_value(v)?))
}

impl Workspace {
    fn read(path: &Path, stable: &Path, webkit: &Path) -> Result<Self> {
        for p in [path, stable] {
            if p.try_exists()? {
                let meta = p.metadata()?;
                if !meta.is_file() || meta.len() > MAX_CONFIG {
                    bail!("Archivo de proyectos no válido")
                }
                return Ok(serde_json::from_slice(&fs::read(p)?)?);
            }
        }
        Ok(legacy(webkit)?.unwrap_or_else(|| Self {
            welcome: true,
            notifications: true,
            ..Self::default()
        }))
    }
    pub fn load() -> Self {
        let config = directory("XDG_CONFIG_HOME", ".config");
        let path = config.join(PROFILE).join("workspace.json");
        let stable = config.join("termy/workspace.json");
        let webkit = data_root()
            .join("io.github.daespasa.termy/localstorage/tauri_localhost_0.localstorage");
        let mut w = Self::read(&path, &stable, &webkit).unwrap_or_else(|_| Self {
            warning: Some("No se pudo leer el perfil. Modo de solo lectura".into()),
            ..Self::default()
        });
        w.location = path;
        w.profiles = Account::discover();
        if !w.profiles.iter().any(|a| a.name == w.default_account) {
            w.default_account = w.profiles[0].name.clone();
        }
        if w.font == 0 {
            w.font = 12
        }
        w.font = w.font.clamp(8, 26);
        if w.accent.is_empty() {
            w.accent = "Menta".into();
        }
        for p in &mut w.projects {
            if p.name.is_empty() {
                p.name = p.path.display().to_string();
            }
            if p.group.is_empty() {
                p.group = "Local".into();
            }
        }
        if w.projects.is_empty() {
            w.projects.push(Project {
                name: "Inicio".into(),
                group: "Local".into(),
                path: profiles::home(),
                ..Project::default()
            });
        }
        w.selected = w.selected.min(w.projects.len() - 1);
        w.favorites.retain(|i| *i < w.projects.len());
        w
    }
    /// Avoid persisting the launcher's arbitrary working directory when a
    /// drive is disconnected or the last repository has moved.
    pub(super) fn select_available(&mut self, home: &Path) -> bool {
        let usable = |p: &Project| p.path.is_absolute() && p.path.is_dir();
        if self.projects.get(self.selected).is_some_and(usable) {
            return false;
        }
        let existing = self
            .projects
            .iter()
            .position(|p| self.restore && self.open_projects.contains(&p.path) && usable(p))
            .or_else(|| {
                self.projects
                    .iter()
                    .position(|p| p.path == home && usable(p))
            })
            .or_else(|| self.projects.iter().position(usable));
        self.selected = existing.unwrap_or_else(|| {
            self.projects.push(Project {
                name: "Inicio".into(),
                group: "Local".into(),
                path: home.into(),
                ..Project::default()
            });
            self.projects.len() - 1
        });
        true
    }
    /// Preserve pinned devices and restore references when a missing
    /// folder is located again. History stays private to its original path.
    pub(super) fn replace_project(&mut self, index: usize, project: Project) {
        let previous = std::mem::replace(&mut self.projects[index], project);
        let path = &self.projects[index].path;
        if previous.path == *path || self.projects.iter().any(|p| p.path == previous.path) {
            return;
        }
        for item in &mut self.open_projects {
            if *item == previous.path {
                item.clone_from(path);
            }
        }
        for device in &mut self.devices {
            if let Some(paths) = device.get_mut("projects").and_then(Value::as_array_mut) {
                for item in paths.iter_mut() {
                    if item.as_str().is_some_and(|s| Path::new(s) == previous.path) {
                        *item = json!(path);
                    }
                }
            }
        }
    }
    /// Only remove entries from the workspace. Project files and the path-keyed
    /// command database are independent of this list.
    pub(super) fn forget_project(&mut self, idx: usize) -> Result<()> {
        anyhow::ensure!(
            self.projects.len() > 1 && idx < self.projects.len(),
            "Proyecto no disponible"
        );
        let project = self.projects.remove(idx);
        self.favorites.retain_mut(|i| {
            if *i == idx {
                return false;
            }
            *i -= usize::from(*i > idx);
            true
        });
        if self.selected > idx || self.selected >= self.projects.len() {
            self.selected -= 1;
        }
        if !self.projects.iter().any(|p| p.group == project.group) {
            self.collapsed.retain(|group| *group != project.group);
        }
        if !self.projects.iter().any(|p| p.path == project.path) {
            self.open_projects.retain(|path| *path != project.path);
            for device in &mut self.devices {
                if let Some(paths) = device.get_mut("projects").and_then(Value::as_array_mut) {
                    paths.retain(|v| v.as_str().is_none_or(|s| Path::new(s) != project.path));
                }
            }
        }
        Ok(())
    }
    pub fn snapshot(&self) -> Result<Snapshot> {
        if self.warning.is_some() {
            bail!("Perfil de solo lectura")
        }
        let mut bytes = serde_json::to_vec_pretty(self)?;
        if bytes.len() as u64 >= MAX_CONFIG {
            bytes = serde_json::to_vec(self)?;
            if bytes.len() as u64 >= MAX_CONFIG {
                bail!("El perfil supera los 16 MiB")
            }
        }
        bytes.push(b'\n');
        Ok(Snapshot {
            location: self.location.clone(),
            bytes,
        })
    }
    pub fn username(&self) -> String {
        if self.user.trim().is_empty() {
            env::var("USER").unwrap_or_else(|_| "Perfil".into())
        } else {
            self.user.clone()
        }
    }
    pub fn account(&self) -> usize {
        self.profiles
            .iter()
            .position(|a| a.name == self.default_account)
            .unwrap_or(0)
    }
    pub fn cursor(&self) -> u32 {
        Self::cursor_color(&self.accent)
    }
    pub fn cursor_color(accent: &str) -> u32 {
        match accent {
            "Cielo" => 0x87bdff,
            "Lavanda" => 0xc3abff,
            "Melocotón" => 0xffa984,
            _ => 0x78dfbf,
        }
    }
}

pub(super) struct Snapshot {
    location: PathBuf,
    bytes: Vec<u8>,
}
impl Snapshot {
    pub(super) fn write(self) -> Result<()> {
        let dir = self
            .location
            .parent()
            .context("Ruta de configuración no válida")?;
        private_dir(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(&self.bytes)?;
        file.as_file().sync_all()?;
        file.persist(&self.location)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    #[test]
    fn forgetting_projects_keeps_favorites_selection_and_unknown_device_fields() {
        let mut w:Workspace = serde_json::from_value(json!({
            "projects":[{"path":"/a","group":"A"},{"path":"/b","group":"B"},{"path":"/c","group":"A"}],
            "favorites":[2,1,0],"selected":2,"collapsed":["B","A"],"open_projects":["/b","/c"],
            "devices":[{"projects":["/b","/c"],"custom":true},{"alias":"server"}]
        })).unwrap();
        assert!(w.forget_project(3).is_err());
        w.forget_project(1).unwrap();
        assert_eq!(w.favorites, [1, 0]);
        assert_eq!(w.selected, 1);
        assert_eq!(w.collapsed, ["A"]);
        assert_eq!(w.open_projects, [PathBuf::from("/c")]);
        assert_eq!(
            w.devices,
            [
                json!({"projects":["/c"],"custom":true}),
                json!({"alias":"server"})
            ]
        );
        w.forget_project(1).unwrap();
        assert_eq!(w.selected, 0);
        assert!(w.forget_project(0).is_err());
        assert_eq!(w.projects[0].path, Path::new("/a"));
    }
    #[test]
    fn migrates_once_preserves_unknown_fields_and_privacy() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("native/workspace.json");
        let stable = folder.path().join("old.json");
        let old = r#"{"nickname":"Nil","projects":[{"name":"C","path":"/tmp","extraKey":7}],"opaque":{"a":1}}"#;
        fs::write(&stable, old).unwrap();
        let mut w = Workspace::read(&file, &stable, Path::new("")).unwrap();
        w.location = file.clone();
        w.user = "Pau".into();
        w.snapshot().unwrap().write().unwrap();
        assert_eq!(fs::read_to_string(&stable).unwrap(), old);
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        let updated = Workspace::read(&file, &stable, Path::new("")).unwrap();
        assert_eq!(updated.user, "Pau");
        assert_eq!(updated.projects[0].extra["extraKey"], 7);
        assert_eq!(updated.extra["opaque"]["a"], 1);
    }
    #[test]
    fn imports_existing_webkit_database_read_only() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let db = Connection::open(tmp.path()).unwrap();
        db.execute_batch("CREATE TABLE ItemTable (key TEXT,value BLOB);")
            .unwrap();
        let v = json!({"name":"A","projects":[{"path":"/a"},{"path":"/b","favorite":true,"agents":[{"instruction":"check"}]}],"selected":"/b","hosts":["lab"]});
        let data = v
            .to_string()
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        db.execute("INSERT INTO ItemTable VALUES ('termy-v1',?1)", [data])
            .unwrap();
        let w = legacy(tmp.path()).unwrap().unwrap();
        assert_eq!(w.user, "A");
        assert_eq!(w.selected, 1);
        assert_eq!(w.favorites, [1]);
        assert_eq!(w.devices[0]["target"], "lab");
        assert_eq!(w.projects[1].agents[0].prompt, "check");
    }
    #[test]
    fn unavailable_selection_restores_an_existing_project_or_home_once() {
        let home = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let missing = home.path().join("moved");
        let mut w = Workspace {
            projects: vec![
                Project::from_path(missing.clone()),
                Project::from_path(other.path().into()),
            ],
            restore: true,
            open_projects: vec![missing.clone(), other.path().into()],
            devices: vec![json!({"projects":[missing]})],
            ..Workspace::default()
        };
        assert!(w.select_available(home.path()));
        assert_eq!((w.selected, w.projects.len()), (1, 2));
        drop(other);
        assert!(w.select_available(home.path()));
        assert_eq!((w.selected, w.projects.len()), (2, 3));
        assert!(!w.select_available(home.path()));
        let new = home.path().join("repo");
        w.replace_project(0, Project::from_path(new.clone()));
        assert_eq!(w.open_projects[0], new);
        assert_eq!(w.devices[0]["projects"], json!([new]));
    }
}

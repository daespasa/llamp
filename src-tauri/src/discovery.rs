//! A selection is single-use. The worker never writes the project catalogue.
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Mutex,
};
use walkdir::WalkDir;

const SKIP: &[&str] = &[
    ".git",
    "node_modules",
    "vendor",
    ".venv",
    "venv",
    "__pycache__",
    "target",
    "dist",
    "build",
    ".tox",
    ".cache",
    ".gradle",
    "site-packages",
    "bower_components",
    ".pnpm-store",
    ".yarn",
];

#[derive(Default)]
pub struct Search(Mutex<Job>);
#[derive(Default)]
struct Job {
    id: u64,
    roots: Option<Vec<PathBuf>>,
    folders: usize,
    found: usize,
}

fn marker(dir: &Path) -> bool {
    let path = dir.join(".git");
    let Ok(meta) = path.symlink_metadata() else {
        return false;
    };
    if meta.is_dir() {
        return true;
    }
    // A worktree's gitdir can be outside the grant. Never resolve or follow it.
    if !meta.is_file() || meta.len() > 4096 {
        return false;
    }
    let mut line = String::new();
    fs::File::open(path)
        .and_then(|f| f.take(4096).read_to_string(&mut line))
        .is_ok()
        && line
            .strip_prefix("gitdir: ")
            .is_some_and(|s| !s.trim().is_empty())
}

fn key(p: &Path) -> PathBuf {
    p.canonicalize().unwrap_or_else(|_| p.to_owned())
}

fn preview(projects: Vec<Value>, existing: &Value, skipped: usize) -> Value {
    let known: HashSet<_> = existing
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|p| key(Path::new(p)))
        .collect();
    let mut seen = HashSet::new();
    let rows: Vec<_> = projects
        .into_iter()
        .filter_map(|project| {
            let path = key(Path::new(project["path"].as_str()?));
            seen.insert(path.clone())
                .then(|| json!({"project":project,"known":known.contains(&path)}))
        })
        .collect();
    json!({"rows":rows,"skipped":skipped})
}

pub fn catalog() -> PathBuf {
    crate::profiles::home().join(".local/share/agentsroom-personal/config.json")
}

pub fn import(path: &Path, existing: &Value) -> Result<Value, String> {
    let data: Value = fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .ok_or("No se pudo leer Agents Room")?;
    let mut projects = vec![];
    for item in data["projects"].as_array().ok_or("Catálogo no válido")? {
        if item["kind"] == "assistant" {
            continue;
        }
        let (Some(name), Some(dir)) = (item["name"].as_str(), item["directoryPath"].as_str())
        else {
            continue;
        };
        if name.trim().is_empty() || !Path::new(dir).is_absolute() {
            continue;
        }
        let agents: Vec<_> = [
            "quickAgentOverride",
            "qaAgentOverride",
            "backlogAgentOverride",
        ]
        .iter()
        .filter_map(|k| {
            let agent = &item[*k];
            Some(json!({
                "name": agent["customName"].as_str()?,
                "instruction": agent["customSystemPrompt"].as_str()?,
                "model": ""
            }))
        })
        .collect();
        projects.push(json!({
            "name": name, "path": dir,
            "group": item["zone"].as_str().unwrap_or("Proyectos"), "agents": agents
        }));
    }
    Ok(preview(projects, existing, 0))
}

impl Search {
    pub fn prepare(&self, roots: &Value) -> Result<Value, String> {
        let paths: Vec<PathBuf> =
            serde_json::from_value(roots.clone()).map_err(|_| "Selección no válida")?;
        let mut selected = vec![];
        for p in paths {
            if !p.is_absolute() || !p.is_dir() {
                return Err("Carpeta no disponible".into());
            }
            let root = p
                .canonicalize()
                .map_err(|_| "No se pudo resolver la ruta")?;
            if root.to_str().is_none() {
                return Err("Ruta no representable".into());
            }
            if !selected.contains(&root) {
                selected.push(root)
            }
        }
        if selected.is_empty() {
            return Err("Elige una carpeta".into());
        }
        let mut job = self.0.lock().unwrap();
        *job = Job {
            id: job.id + 1,
            roots: Some(selected),
            ..Job::default()
        };
        Ok(json!({"id":job.id,"roots":job.roots}))
    }

    pub fn status(&self, id: u64, cancel: bool) -> Value {
        let mut job = self.0.lock().unwrap();
        if job.id != id {
            return Value::Null;
        }
        if cancel {
            job.id += 1;
            job.roots = None;
        }
        json!({"folders":job.folders,"found":job.found})
    }

    pub fn scan(&self, id: u64, existing: &Value) -> Result<Value, String> {
        let roots = {
            let mut job = self.0.lock().unwrap();
            if job.id != id {
                return Ok(Value::Null);
            }
            job.roots.take().ok_or("Vuelve a elegir las carpetas")?
        };
        let mut projects = vec![];
        let mut skipped = 0;
        let mut visited = HashSet::new();
        for root in roots {
            if root.canonicalize().ok().as_ref() != Some(&root) {
                skipped += 1;
                continue;
            }
            let mut walk = WalkDir::new(&root)
                .follow_root_links(false)
                .follow_links(false)
                .into_iter();
            while let Some(entry) = walk.next() {
                if self.0.lock().unwrap().id != id {
                    return Ok(Value::Null);
                }
                let Ok(entry) = entry else {
                    skipped += 1;
                    continue;
                };
                if !entry.file_type().is_dir() {
                    continue;
                }
                if (entry.depth() > 0
                    && SKIP.contains(&entry.file_name().to_string_lossy().as_ref()))
                    || !visited.insert(entry.path().to_owned())
                {
                    walk.skip_current_dir();
                    continue;
                }
                if marker(entry.path()) {
                    if let Some(path) = entry.path().to_str() {
                        projects.push(json!({
                            "name": entry.file_name().to_string_lossy(), "path": path,
                            "group": "Proyectos", "agents": []
                        }));
                    } else {
                        skipped += 1
                    }
                }
                let mut job = self.0.lock().unwrap();
                if job.id != id {
                    return Ok(Value::Null);
                }
                job.folders = visited.len();
                job.found = projects.len();
            }
        }
        Ok(preview(projects, existing, skipped))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_grant_per_walk_and_no_link_traversal() {
        let tmp = std::env::temp_dir().join(format!("llamp-scan-{}", std::process::id()));
        let root = tmp.join("root");
        let work = root.join("work");
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(&work).unwrap();
        fs::write(work.join(".git"), "gitdir: ../../outside").unwrap();
        fs::create_dir_all(tmp.join("outside/.git")).unwrap();
        fs::create_dir_all(root.join("node_modules/pkg/.git")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(tmp.join("outside"), root.join("escape")).unwrap();
        let search = Search::default();
        let roots = json!([root, work]);
        let id = search.prepare(&roots).unwrap()["id"].as_u64().unwrap();
        let results = search.scan(id, &json!([root])).unwrap();
        let rows = results["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["known"], true);
        assert_eq!(rows[1]["known"], false);
        assert_eq!(rows[1]["project"]["name"], "work");
        assert!(search.scan(id, &json!([])).is_err());
        let next = search.prepare(&roots).unwrap()["id"].as_u64().unwrap();
        search.status(next, true);
        assert!(search.scan(next, &json!([])).unwrap().is_null());
        let source = tmp.join("catalog");
        let entry = json!({"name":"Example","directoryPath":root,"zone":"Local","quickAgentOverride":{"customName":"QA","customSystemPrompt":"Review"},"private":"ignored"});
        fs::write(
            &source,
            json!({"projects":[entry,entry,{"kind":"assistant"}]}).to_string(),
        )
        .unwrap();
        let preview = import(&source, &json!([root])).unwrap();
        assert_eq!(preview["rows"].as_array().unwrap().len(), 1);
        assert_eq!(
            preview["rows"][0]["project"]["agents"][0]["instruction"],
            "Review"
        );
        assert!(!preview.to_string().contains("ignored"));
        fs::remove_dir_all(tmp).unwrap();
    }
}

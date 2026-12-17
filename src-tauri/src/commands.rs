//! Local JSON-lines interface. Never execute commands from a project manifest.
use nucleo_matcher::{
    pattern::{CaseMatching, Normalization, Pattern},
    Config, Matcher, Utf32Str,
};
use rusqlite::{params, Connection, Result};
use serde_json::{json, Value};
use std::{collections::HashSet, fs, path::Path};

fn safe(s: &str) -> bool {
    let lower = s.to_lowercase();
    !s.trim().is_empty()
        && !s.starts_with(' ')
        && s.len() <= 1024
        && !s.chars().any(char::is_control)
        && ![
            "password",
            "passwd",
            "token",
            "secret",
            "api_key",
            "api-key",
            "apikey",
            "authorization",
            "bearer ",
            "cookie",
            "private key",
            "sk-",
            "ghp_",
            "xoxb-",
            "github_pat_",
            "private_key",
            "sshpass",
            "auth ",
            "://",
            " -u ",
            "login",
            "--key",
            " -p ",
            "codex ",
            "codex-",
            "export ",
            "https://",
            "http://",
        ]
        .iter()
        .any(|k| lower.contains(k))
        && !s
            .split_whitespace()
            .any(|w| w.contains('=') || w.len() > 64)
}
fn read(root: &Path, file: &str) -> String {
    let p = root.join(file);
    if !fs::symlink_metadata(&p).is_ok_and(|m| m.is_file() && m.len() < 1024 * 1024) {
        return String::new();
    }
    fs::read_to_string(p).unwrap_or_default()
}
fn word(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-.@/:".contains(&c))
}
// Avoid launching Git on each first completion or explicit palette open in
// ordinary directories. A linked checkout uses a .git file, not a directory.
fn local_refs(root: &Path) -> Option<std::process::Output> {
    if !root.ancestors().any(|dir| {
        dir.join(".git").exists()
            || (dir.join("HEAD").is_file()
                && dir.join("objects").is_dir()
                && dir.join("refs").is_dir())
    }) {
        return None;
    }
    std::process::Command::new("git")
        .args([
            "--no-pager",
            "for-each-ref",
            "--count=200",
            "--format=%(refname:short)",
            "refs/heads/",
        ])
        .current_dir(root)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .output()
        .ok()
        .filter(|result| result.status.success())
}
pub fn discover(root: &Path) -> Vec<String> {
    let mut tasks = Vec::new();
    for (file, tool) in [
        ("package.json", "npm run"),
        ("composer.json", "composer run-script"),
    ] {
        if let Ok(doc) = serde_json::from_str::<Value>(&read(root, file)) {
            if let Some(scripts) = doc["scripts"].as_object() {
                let mut tools = vec![tool];
                if file == "package.json" {
                    if root.join("pnpm-lock.yaml").exists()
                        || doc["packageManager"]
                            .as_str()
                            .is_some_and(|p| p.starts_with("pnpm"))
                    {
                        tools.insert(0, "pnpm run")
                    } else {
                        tools.push("pnpm run")
                    }
                }
                for t in tools {
                    for key in scripts.keys().filter(|s| word(s)) {
                        tasks.push(format!("{t} {key}"))
                    }
                }
            }
        }
    }
    for (file,commands) in [
 ("artisan","php artisan serve|php artisan test|php artisan migrate:status|php artisan route:list|php artisan queue:work"),
 ("Cargo.toml","cargo test|cargo run|cargo build|cargo clippy|cargo fmt"),
 ("pyproject.toml","python3 -m pytest|python3 -m unittest|python3 -m pip list"),
 ("requirements.txt","python3 -m pytest|python3 -m pip install -r requirements.txt"),
 ("manage.py","python3 manage.py runserver|python3 manage.py test"),
 ("Dockerfile","docker build ."),(".git","git status|git diff|git log --oneline|git branch|git fetch|git pull|git switch|git checkout")]{
  if root.join(file).exists(){tasks.extend(commands.split('|').map(str::to_owned))}
 }
    for file in [
        "compose.yaml",
        "compose.yml",
        "docker-compose.yml",
        "docker-compose.yaml",
    ] {
        let yaml = read(root, file);
        if yaml.is_empty() {
            continue;
        }
        tasks.extend(
            [
                "docker compose up -d",
                "docker compose ps",
                "docker compose logs -f",
                "docker compose down",
            ]
            .map(String::from),
        );
        let mut services = false;
        let mut indent = None;
        for line in yaml.lines() {
            let s = line.trim();
            if s.is_empty() || s.starts_with('#') {
                continue;
            }
            let n = line.len() - line.trim_start().len();
            if n == 0 {
                services = s.starts_with("services:");
                continue;
            }
            if services && n == *indent.get_or_insert(n) {
                if let Some((name, _)) = s.split_once(':') {
                    if word(name) {
                        for c in ["up -d", "logs -f", "restart", "exec"] {
                            tasks.push(format!("docker compose {c} {name}"))
                        }
                    }
                }
            }
        }
        break;
    }
    for line in read(root, "Makefile").lines() {
        if let Some((name, _)) = line.split_once(':') {
            if word(name) && !name.starts_with('.') {
                tasks.push(format!("make {name}"))
            }
        }
    }
    if let Some(output) = local_refs(root) {
        for name in String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|s| word(s))
        {
            tasks.push(format!("git switch {name}"));
            tasks.push(format!("git checkout {name}"));
        }
    }
    tasks.truncate(500);
    tasks
}
pub fn rank(q: &str, items: &[String], limit: usize) -> Vec<usize> {
    rank_labels(q, items, limit)
}
fn rank_labels(q: &str, items: &[impl AsRef<str>], limit: usize) -> Vec<usize> {
    if q.is_empty() {
        return (0..items.len().min(limit)).collect();
    }
    let pattern = Pattern::parse(q, CaseMatching::Ignore, Normalization::Smart);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buf = Vec::new();
    let mut scores = Vec::new();
    for (i, s) in items.iter().enumerate() {
        if let Some(score) = pattern.score(Utf32Str::new(s.as_ref(), &mut buf), &mut matcher) {
            scores.push((std::cmp::Reverse(score), i))
        }
    }
    scores.sort_unstable();
    scores.into_iter().take(limit).map(|p| p.1).collect()
}
pub fn init(db: &Connection) -> Result<()> {
    db.execute_batch("PRAGMA busy_timeout=1000; PRAGMA secure_delete=ON;
 CREATE TABLE IF NOT EXISTS history(project TEXT,cmd TEXT,hits INTEGER,stamp INTEGER,PRIMARY KEY(project,cmd));
 CREATE TABLE IF NOT EXISTS flows(project TEXT,name TEXT,body TEXT,PRIMARY KEY(project,name));")
}
/// Requests that never need a database can run while SQLite is busy. In
/// particular, walking a worktree and invoking Git must not hold its mutex.
pub fn stateless(v: &Value) -> Option<Value> {
    let get = |key: &str| v[key].as_str().unwrap_or("");
    match get("op") {
        "discover" => Some(json!(discover(Path::new(get("cwd"))))),
        "rank" => {
            let items = v["items"].as_array()?;
            let items = items
                .iter()
                .map(|s| s.as_str().unwrap_or(""))
                .collect::<Vec<_>>();
            Some(json!(rank_labels(get("q"), &items, 80)))
        }
        _ => None,
    }
}

pub fn history_rows(db: &Connection, project: &str, limit: u64) -> Result<Vec<(String, i64)>> {
    let mut stmt = db.prepare(
        "SELECT cmd,stamp FROM history WHERE project=? ORDER BY stamp DESC,hits DESC,rowid DESC LIMIT ?",
    )?;
    let rows = stmt.query_map(params![project, limit.min(1000)], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })?;
    rows.collect()
}

pub fn handle(db: &Connection, v: &Value) -> Result<Value> {
    let text = |k: &str| v[k].as_str().unwrap_or("");
    let (op, project, q) = (text("op"), text("project"), text("q"));
    match op {
        "record" => {
            if safe(q) {
                db.execute("INSERT INTO history VALUES(?1,?2,1,unixepoch()) ON CONFLICT(project,cmd) DO UPDATE SET hits=hits+1,stamp=unixepoch()",params![project,q])?;
                db.execute("DELETE FROM history WHERE rowid IN (SELECT rowid FROM history WHERE project=? ORDER BY stamp DESC,rowid DESC LIMIT -1 OFFSET 1000)",[project])?;
            }
            Ok(json!(safe(q)))
        }
        "clear" => {
            db.execute("DELETE FROM history WHERE project=?", [project])?;
            Ok(json!(true))
        }
        "save" => {
            let name = text("name");
            if name.trim().is_empty()
                || q.trim().is_empty()
                || q.len() > 8192
                || !q.lines().all(|s| s.trim().is_empty() || safe(s.trim()))
            {
                return Ok(json!(false));
            }
            db.execute(
                "INSERT OR REPLACE INTO flows VALUES(?,?,?)",
                params![project, name, q],
            )?;
            Ok(json!(true))
        }
        "delete" => {
            db.execute(
                "DELETE FROM flows WHERE project=? AND name=?",
                params![project, q],
            )?;
            Ok(json!(true))
        }
        "flows" => {
            let mut stmt =
                db.prepare("SELECT name,body FROM flows WHERE project=? ORDER BY name")?;
            let rows = stmt
                .query_map([project], |r| {
                    Ok(json!([r.get::<_, String>(0)?, r.get::<_, String>(1)?]))
                })?
                .collect::<Result<Vec<Value>>>()?;
            Ok(json!(rows))
        }
        "history" | "complete" => {
            let limit = v["limit"].as_u64().unwrap_or(80).min(80) as usize;
            if op == "history" && q.is_empty() {
                return Ok(json!(history_rows(db, project, limit as u64)?));
            }
            let rows = history_rows(db, project, 1000)?;
            if op == "history" {
                let items = rows.iter().map(|r| r.0.as_str()).collect::<Vec<_>>();
                return Ok(json!(rank_labels(q, &items, limit)
                    .iter()
                    .map(|&i| &rows[i])
                    .collect::<Vec<_>>()));
            }
            let mut items: Vec<String> = rows.into_iter().map(|(command, _)| command).collect();
            let mut extra: Vec<String> =
                serde_json::from_value(v["items"].clone()).unwrap_or_default();
            items.append(&mut extra);
            items.extend("git status|git diff|git branch|git checkout|git switch|git log --oneline|docker ps|docker compose up -d|docker compose logs -f|npm install|npm run|pnpm install|pnpm run|composer install|composer update|python3 -m venv .venv|python3 -m pytest|python3 -m pip install|python -m pytest|ls -la|cd ..".split('|').map(str::to_owned));
            let mut seen = HashSet::new();
            Ok(json!(items
                .into_iter()
                .filter(|s| s.starts_with(q) && s != q && seen.insert(s.clone()))
                .take(40)
                .collect::<Vec<_>>()))
        }
        _ => Ok(stateless(v).unwrap_or(Value::Null)),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_history() {
        let db = Connection::open_in_memory().unwrap();
        init(&db).unwrap();
        for s in [
            " echo hidden",
            "TOKEN=one",
            "docker login",
            "curl -H Authorization",
            "codex something",
            "git status",
        ] {
            handle(&db, &json!({"op":"record","project":"a","q":s})).unwrap();
        }
        for (p, n) in [("a", 1), ("b", 0)] {
            assert_eq!(
                handle(&db, &json!({"op":"history","project":p}))
                    .unwrap()
                    .as_array()
                    .unwrap()
                    .len(),
                n
            )
        }
    }
    #[test]
    fn fast_recent_list_still_searches_the_whole_project() {
        let db = Connection::open_in_memory().unwrap();
        init(&db).unwrap();
        for n in 0..120 {
            db.execute(
                "INSERT INTO history VALUES('local',?,1,?)",
                params![format!("echo {n:03}"), n],
            )
            .unwrap();
        }
        let history = |q: &str, limit: usize| {
            handle(
                &db,
                &json!({"op":"history","q":q,"limit":limit,"project":"local"}),
            )
            .unwrap()
        };
        let short = history("", 30);
        assert_eq!(short.as_array().unwrap().len(), 30);
        assert_eq!(short[0], json!(["echo 119", 119]));
        assert_eq!(history("", 500).as_array().unwrap().len(), 80);
        assert_eq!(history("000", 1), json!([["echo 000", 0]]));
        assert_eq!(history_rows(&db, "other", 30).unwrap().len(), 0);
        let labels = json!({"op":"rank","q":"demo","items":["skip","Demo"]});
        assert_eq!(stateless(&labels), Some(json!([1])));
        assert_eq!(handle(&db, &labels).unwrap(), json!([1]));
    }

    #[test]
    fn workflow_isolation_and_clear() {
        let db = Connection::open_in_memory().unwrap();
        init(&db).unwrap();
        for (request, expected) in [
            (
                json!({"op":"save","name":"Dev","q":"npm run build\nnpm test","project":"a"}),
                json!(true),
            ),
            (json!({"op":"flows","project":"b"}), json!([])),
            (
                json!({"op":"flows","project":"a"}),
                json!([["Dev", "npm run build\nnpm test"]]),
            ),
            (json!({"op":"delete","project":"a","q":"Dev"}), json!(true)),
            (json!({"op":"flows","project":"a"}), json!([])),
            (
                json!({"op":"record","project":"b","q":"cargo test"}),
                json!(true),
            ),
            (json!({"op":"clear","project":"b"}), json!(true)),
            (json!({"op":"history","project":"b"}), json!([])),
        ] {
            assert_eq!(handle(&db, &request).unwrap(), expected)
        }
    }
    #[test]
    fn matches() {
        assert_eq!(rank("gts", &["docker".into(), "git status".into()], 4), [1]);
    }
    #[test]
    fn rejects_injection() {
        for s in ["foo;whoami", "$(id)", "--help", "dev && ls"] {
            assert!(!word(s))
        }
    }
}

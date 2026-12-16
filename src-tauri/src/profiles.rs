use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
};

pub fn home() -> PathBuf {
    dirs::home_dir().expect("home directory")
}
pub fn paths() -> Vec<PathBuf> {
    let home = home();
    let mut p: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .collect();
    p.extend([
        home.join(".local/bin"),
        home.join(".cargo/bin"),
        home.join("bin"),
    ]);
    if cfg!(windows) {
        if let Some(roaming) = dirs::config_dir() {
            p.push(roaming.join("npm"))
        }
    } else {
        p.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from));
        let mut versions: Vec<_> = fs::read_dir(home.join(".nvm/versions/node"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|d| d.path().join("bin"))
            .collect();
        versions.sort();
        p.extend(versions.into_iter().rev());
    }
    p
}
pub fn program(name: &str) -> Option<PathBuf> {
    for dir in paths() {
        for ext in if cfg!(windows) {
            &[".exe", ".cmd", ".bat"][..]
        } else {
            &[""][..]
        } {
            let path = dir.join(format!("{name}{ext}"));
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}
pub fn alias(word: &str) -> bool {
    !word.is_empty()
        && word.len() <= 250
        && !word.starts_with('-')
        && word
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
}
fn text(p: &Path) -> String {
    if !p
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() < 1024 * 1024)
    {
        return String::new();
    }
    fs::read_to_string(p).unwrap_or_default()
}
fn hosts(src: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in src.lines() {
        let mut parts = line
            .split('#')
            .next()
            .unwrap_or("")
            .trim()
            .split_whitespace();
        if parts.next().is_some_and(|s| s.eq_ignore_ascii_case("host")) {
            out.extend(parts.filter(|s| alias(s)).map(String::from))
        }
    }
    out
}
fn usernames(source: &str) -> BTreeSet<String> {
    // Return only configured user names. Never pass the config to the UI.
    let mut names = BTreeSet::new();
    let mut users = None;
    for line in source.lines() {
        let key = line.trim();
        let n = line.len() - line.trim_start().len();
        if users.is_some_and(|m| n <= m) {
            users = None
        }
        if key == "users:" {
            users = Some(n);
            continue;
        }
        let value = key
            .strip_prefix("user:")
            .or_else(|| key.strip_prefix("username:"))
            .or_else(|| {
                if users.is_some_and(|m| n == m + 4 || n == m + 2) {
                    key.strip_suffix(':')
                } else {
                    None
                }
            });
        if let Some(raw) = value {
            let name = raw.trim().trim_matches('"');
            if alias(name) && name != "oauth_token" {
                names.insert(name.to_string());
            }
        }
    }
    names
}
pub(crate) fn is_wrapper(name: &str) -> bool {
    name.starts_with("codex-")
        && name.len() > 6
        && alias(name)
        && !matches!(
            name,
            "codex-linux-sandbox" | "codex-exec" | "codex-responses-api-proxy"
        )
}
pub fn profiles() -> BTreeMap<String, PathBuf> {
    let base = home();
    let mut result = BTreeMap::new();
    result.insert(
        "codex".into(),
        env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .unwrap_or(base.join(".codex")),
    );
    for item in fs::read_dir(&base).into_iter().flatten().flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        if name.starts_with(".codex-")
            && alias(&name)
            && item.path().is_dir()
            && (item.path().join("sessions").is_dir()
                || item.path().join("config.toml").exists()
                || item.path().join("auth.json").exists())
        {
            result.insert(name[1..].into(), item.path());
        }
    }
    for dir in [base.join(".local/bin"), base.join("bin")] {
        for item in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = item.file_name().to_string_lossy().to_string();
            let stem = if cfg!(windows) {
                name.split('.').next().unwrap_or("")
            } else {
                &name
            };
            if is_wrapper(stem) && crate::tools::executable(&item.path()) && program(stem).is_some()
            {
                result
                    .entry(stem.to_owned())
                    .or_insert_with(|| base.join(format!(".{stem}")));
            }
        }
    }
    result
}
pub fn scan() -> Value {
    let home = home();
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or(home.join(".config"));
    let gh = env::var_os("GH_CONFIG_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if cfg!(windows) {
                dirs::config_dir().unwrap_or_default().join("GitHub CLI")
            } else {
                config.join("gh")
            }
        });
    let glab = env::var_os("GLAB_CONFIG_DIR")
        .map(PathBuf::from)
        .unwrap_or(config.join("glab-cli"));
    let mut tools = BTreeMap::new();
    for tool in [
        "gh", "glab", "acli", "ssh", "sftp", "codex", "claude", "gemini", "opencode", "copilot",
        "git",
    ] {
        tools.insert(tool, program(tool).is_some());
    }
    let accounts:Vec<Value>=profiles().iter().map(|(key,path)|json!({"key":key,"configured":path.join("auth.json").is_file()|| (key!="codex"&&program(key).is_some())})).collect();
    json!({"agentsRoom":crate::discovery::catalog().is_file(),"home":home,"os":env::consts::OS,"tools":tools,"github":usernames(&text(&gh.join("hosts.yml"))),"gitlab":usernames(&text(&glab.join("config.yml"))),"codex":accounts,
 "ssh":hosts(&text(&home.join(".ssh/config")))})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_only_literal_hosts() {
        assert_eq!(
            hosts(
                "Host prod web # why\n  Hostname example.com\nHost !bad * *.internal -v\nHost dev"
            )
            .into_iter()
            .collect::<Vec<_>>(),
            ["dev", "prod", "web"]
        )
    }
    #[test]
    fn wrappers_exclude_internal_tools() {
        assert!(is_wrapper("codex-demo"));
        assert!(!is_wrapper("codex-linux-sandbox"));
        assert!(!is_wrapper("codex-"));
    }
    #[test]
    fn identities_only() {
        assert_eq!(usernames("example.com:\n    users:\n        jane:\n            oauth_token: ignored\n    user: john").into_iter().collect::<Vec<_>>(),["jane","john"])
    }
}

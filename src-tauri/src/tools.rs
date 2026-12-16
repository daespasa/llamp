//! Only filesystem metadata and explicit quota events. No subprocesses.
use crate::{profiles, quota};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
pub struct Manual {
    name: String,
    path: PathBuf,
}

struct Adapter {
    name: &'static str,
    commands: &'static [&'static str],
    extensions: &'static [&'static str],
    data: &'static [&'static str],
    readings: Option<fn() -> Vec<Value>>,
}

const fn client(
    name: &'static str,
    commands: &'static [&'static str],
    extensions: &'static [&'static str],
) -> Adapter {
    Adapter {
        name,
        commands,
        extensions,
        data: &[],
        readings: None,
    }
}

fn codex() -> Vec<Value> {
    profiles::profiles()
        .into_iter()
        .map(|(key, root)| {
            json!({"provider":"OpenAI", "profile":key, "sample":quota::snapshot(&root)})
        })
        .collect()
}

const REGISTRY: &[Adapter] = &[
    Adapter {
        readings: Some(codex),
        data: &[".codex/sessions"],
        ..client("Codex", &["codex"], &["openai.chatgpt"])
    },
    client("Claude Code", &["claude"], &["anthropic.claude-code"]),
    Adapter {
        data: &[".config/Antigravity"],
        ..client("Antigravity", &["antigravity", "agy"], &[])
    },
    client("OpenCode", &["opencode"], &[]),
    client("Gemini CLI", &["gemini"], &[]),
    client("GitHub Copilot CLI", &["copilot"], &[]),
    Adapter {
        data: &[".config/Cursor"],
        ..client("Cursor", &["cursor", "cursor-agent"], &[])
    },
    Adapter {
        data: &[".config/Windsurf"],
        ..client("Windsurf", &["windsurf"], &[])
    },
    client("Qwen Code", &["qwen"], &[]),
    client(
        "Kilo Code",
        &["kilo", "kilocode"],
        &["kilocode.kilo-code", "kilocode.kilo-code-v2"],
    ),
    client("Cline", &["cline"], &["saoudrizwan.claude-dev"]),
    client("Roo Code", &[], &["rooveterinaryinc.roo-cline"]),
    client("Aider", &["aider"], &[]),
    client("Continue", &["cn"], &["continue.continue"]),
    client("Ollama", &["ollama"], &[]),
    client("GitHub Copilot para VS Code", &[], &["github.copilot"]),
];

pub fn executable(path: &Path) -> bool {
    if !path.is_absolute() || !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| matches!(e.to_lowercase().as_str(), "exe" | "cmd" | "bat"))
    }
}

fn extensions(home: &Path) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    for editor in [
        ".vscode",
        ".vscode-insiders",
        ".vscode-oss",
        ".cursor",
        ".windsurf",
    ] {
        for entry in fs::read_dir(home.join(editor).join("extensions"))
            .into_iter()
            .flatten()
            .flatten()
        {
            if entry.path().join("package.json").is_file() {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                let id = name
                    .match_indices('-')
                    .find(|(i, _)| name[i + 1..].starts_with(|c: char| c.is_ascii_digit()))
                    .map_or(name.as_str(), |(i, _)| &name[..i]);
                ids.insert(id.into());
            }
        }
    }
    ids
}

fn matches(path: &Path, adapter: &Adapter) -> bool {
    let name = if cfg!(windows) {
        path.file_stem()
    } else {
        path.file_name()
    };
    name.and_then(|s| s.to_str()).is_some_and(|s| {
        adapter.commands.contains(&s) || (adapter.name == "Codex" && profiles::is_wrapper(s))
    })
}

pub fn detect(manual: Vec<Manual>) -> Value {
    let home = profiles::home();
    let paths = profiles::paths();
    let ids = extensions(&home);
    let mut result = vec![];
    let manual: Vec<_> = manual
        .into_iter()
        .filter(|m| executable(&m.path) && !m.name.trim().is_empty())
        .collect();
    for adapter in REGISTRY {
        let aliases: Vec<_> = manual
            .iter()
            .filter(|m| matches(&m.path, adapter))
            .map(|m| &m.name)
            .collect();
        let installed = !aliases.is_empty()
            || adapter.extensions.iter().any(|id| ids.contains(*id))
            || adapter.data.iter().any(|dir| home.join(dir).is_dir())
            || adapter.commands.iter().any(|cmd| {
                paths.iter().any(|p| {
                    let suffixes: &[&str] = if cfg!(windows) {
                        &[".exe", ".cmd", ".bat"]
                    } else {
                        &[""]
                    };
                    suffixes
                        .iter()
                        .any(|ext| executable(&p.join(format!("{cmd}{ext}"))))
                })
            })
            || (adapter.name == "Codex"
                && profiles::profiles()
                    .iter()
                    .any(|(key, p)| key != "codex" || p.join("sessions").is_dir()));
        if installed {
            let readings = adapter.readings.map(|f| f()).unwrap_or_default();
            result.push(json!({"name":adapter.name,"aliases":aliases,"readings":readings}));
        }
    }
    for m in manual {
        if !REGISTRY.iter().any(|a| matches(&m.path, a)) {
            result.push(json!({"name":m.name,"aliases":[],"readings":[]}));
        }
    }
    Value::Array(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_require_an_installed_manifest_and_exact_id() {
        let root = std::env::temp_dir().join(format!("llamp-ai-{}", std::process::id()));
        let dir = root.join(".vscode/extensions");
        for id in [
            "RooVeterinaryInc.roo-cline-3.1.0",
            "continue.continue-extra-1.0.0",
        ] {
            fs::create_dir_all(dir.join(id)).unwrap();
            fs::write(dir.join(id).join("package.json"), "{}").unwrap();
        }
        fs::create_dir(dir.join("saoudrizwan.claude-dev-2.0.0")).unwrap();
        let ids = extensions(&root);
        assert!(ids.contains("rooveterinaryinc.roo-cline"));
        assert!(!ids.contains("continue.continue"));
        assert!(!ids.contains("saoudrizwan.claude-dev"));
        assert!(!executable(&dir));
        assert!(matches(Path::new("codex"), &REGISTRY[0]));
        assert!(!matches(Path::new("codex-exec"), &REGISTRY[0]));
        fs::remove_dir_all(root).unwrap();
    }
}

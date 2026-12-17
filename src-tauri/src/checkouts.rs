//! Portable Git worktree metadata. Paths are delimited by NUL, never newlines.
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, serde::Serialize)]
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

pub fn command(git: &Path, path: &Path) -> Command {
    let mut cmd = Command::new(git);
    cmd.arg("-C")
        .arg(path)
        .args(["--no-pager", "worktree", "list", "--porcelain", "-z"])
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0");
    cmd
}

pub fn available(bytes: &[u8], path: &Path) -> Vec<Checkout> {
    let mut items = parse(bytes);
    items.retain(|d| d.path.is_dir());
    // Git uses forward slashes on Windows, whereas a picker may return
    // canonical UNC paths. Keep the saved spelling and the project identity.
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    if let Some(home) = items.iter_mut().find(|t| {
        t.path == path
            || t.path == canonical
            || cfg!(windows) && t.path.canonicalize().is_ok_and(|p| p == canonical)
    }) {
        home.path = path.to_owned();
    } else if path.is_absolute() && path.is_dir() {
        items.insert(
            0,
            Checkout {
                path: path.to_owned(),
                branch: "Proyecto".into(),
            },
        );
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nul_delimited_checkouts_are_lossless_and_bare_repositories_are_excluded() {
        let root = if cfg!(windows) { "C:/" } else { "/" };
        let mut bytes = format!("worktree {root}bare\0bare\0\0worktree {root}hello \nworld\0HEAD bbb1112aa6633\0detached\0\0worktree {root}invalid").into_bytes();
        bytes.extend(b"\xff\0\0");
        bytes.extend(
            format!(
                "worktree {root}my dir \0branch refs/heads/feature/slash\0locked pending edit\0\0"
            )
            .as_bytes(),
        );
        let trees = parse(&bytes);
        assert_eq!(trees.len(), 2);
        assert_eq!(trees[0].path, Path::new(root).join("hello \nworld"));
        assert_eq!(trees[0].branch, "HEAD · bbb1112aa");
        assert_eq!(trees[1].path, Path::new(root).join("my dir "));
        assert_eq!(trees[1].branch, "feature/slash");
    }
}

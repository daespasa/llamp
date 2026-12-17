//! Optional, per-launch Claude Code status line. The user's settings stay
//! untouched. Only numeric rate-limit fields ever reach the local cache.
use super::{now, providers, workspace};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    path::Path,
};
use tempfile::NamedTempFile;

fn report(input: &Value, stamp: i64) -> Option<Value> {
    let mut result = json!({"stamp":stamp});
    let mut populated = false;
    for key in ["five_hour", "seven_day"] {
        let v = &input["rate_limits"][key];
        if let Some(used) = providers::percent(&v["used_percentage"])
            && let Some(reset) = providers::timestamp(&v["resets_at"])
            && reset > stamp
            && reset <= stamp + 8 * 86400
        {
            result[key] = json!({"left":100.-used,"reset":reset});
            populated = true;
        }
    }
    populated.then_some(result)
}
fn save(dir: &Path, value: &Value) -> Result<()> {
    workspace::private_dir(dir)?;
    ensure!(super::safe_dir(dir), "Directorio de cuotas no válido");
    let mut tmp = NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut tmp, value)?;
    tmp.persist(dir.join("claude.json"))?;
    Ok(())
}
pub(crate) fn status(passthrough: bool) -> Result<()> {
    const LIMIT: u64 = 512 * 1024;
    let mut bytes = Vec::new();
    let mut input = std::io::stdin().lock();
    input.by_ref().take(LIMIT + 1).read_to_end(&mut bytes)?;
    let v = (bytes.len() as u64 <= LIMIT)
        .then(|| serde_json::from_slice(&bytes).ok())
        .flatten()
        .and_then(|v| report(&v, now()));
    if let Some(v) = &v {
        let result = save(&workspace::data_dir().join("quotas"), v);
        if !passthrough {
            result?;
        }
    }
    if passthrough {
        let mut out = std::io::stdout().lock();
        // An existing status command can legitimately ignore stdin.
        if out.write_all(&bytes).is_ok() {
            let _ = std::io::copy(&mut input, &mut out);
        }
    } else {
        let mut line = String::from("Claude Code");
        if let Some(v) = v {
            for (key, label) in [("five_hour", "5 h"), ("seven_day", "7 días")] {
                if let Some(pct) = providers::percent(&v[key]["left"]) {
                    line.push_str(&format!("  ·  {label} {pct:.0}% disponible"));
                }
            }
        }
        println!("{line}");
    }
    Ok(())
}
fn overlay(exe: &Path, original: &Value) -> Result<Value> {
    let exe = shlex::try_quote(exe.to_str().context("Ruta de Llamp no válida")?)?;
    let mut status = if original.is_null() {
        json!({"type":"command"})
    } else {
        original.clone()
    };
    let command = if original.is_null() {
        format!("{exe} --claude-status")
    } else {
        let existing = original["command"]
            .as_str()
            .context("Barra de Claude no compatible")?;
        ensure!(
            original["type"] == "command"
                && !existing.trim().is_empty()
                && !existing.contains("--record-claude-usage")
                && !existing.contains("--claude-status"),
            "Ya existe una integración de la barra de Claude"
        );
        // Claude Code itself handles the same user-owned command. The grouping
        // keeps pipes and redirects in that command intact.
        format!("{exe} --record-claude-usage | (\n{existing}\n)")
    };
    status["command"] = command.into();
    Ok(json!({"statusLine":status}))
}

pub(in crate::desk) fn for_session(project: &Path) -> Result<NamedTempFile> {
    // Never import a shell command from a repository or a project setting.
    for name in [".claude/settings.json", ".claude/settings.local.json"] {
        let path = project.join(name);
        if path.try_exists()? {
            let config =
                providers::json(&path).context("No se pudieron leer los ajustes del proyecto")?;
            ensure!(
                config.get("statusLine").is_none(),
                "El proyecto tiene su propia barra de Claude"
            )
        }
    }
    let dir = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| termy_quota::profiles::home().join(".claude"));
    let file = dir.join("settings.json");
    let config = if file.try_exists()? {
        providers::json(&file).context("No se pudo leer la barra de Claude")?
    } else {
        Value::Null
    };
    let json = overlay(&std::env::current_exe()?, &config["statusLine"])?;
    let mut tmp = tempfile::Builder::new()
        .prefix("llamp-claude-")
        .suffix(".json")
        .tempfile()?;
    serde_json::to_writer(&mut tmp, &json)?;
    Ok(tmp)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_keep_fresh_numeric_fields() {
        let v = json!({"workspace":"private","rate_limits":{"five_hour":{"used_percentage":17.5,"resets_at":4500,"unknown":"text"},"seven_day":{"used_percentage":149,"resets_at":6500}}});
        assert_eq!(
            report(&v, 1000),
            Some(json!({"stamp":1000,"five_hour":{"left":82.5,"reset":4500}}))
        );
        assert!(report(&v, 4500).is_none());
        assert!(report(&Value::Null, 1000).is_none());
    }
    #[test]
    fn wrapper_preserves_existing_status_and_quotes_executable() {
        let old = json!({"type":"command","padding":2,"command":"cat | wc -l"});
        let doc = overlay(Path::new("/space dir/llamp"), &old).unwrap();
        assert_eq!(
            doc["statusLine"]["command"],
            "'/space dir/llamp' --record-claude-usage | (\ncat | wc -l\n)"
        );
        assert_eq!(doc["statusLine"]["padding"], 2);
        assert!(overlay(Path::new("/bin/llamp"), &doc["statusLine"]).is_err());
    }
}

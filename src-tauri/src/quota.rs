//! Read only recent quota events. No prompt, response or file path leaves the reader.
use serde_json::{json, Value};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

const BLOCK: usize = 16384;
const LIMIT: usize = 1024 * 1024;

fn event(line: &[u8]) -> Option<Value> {
    if !line.windows(13).any(|s| s == b"\"rate_limits\"") {
        return None;
    }
    let obj: Value = serde_json::from_slice(line).ok()?;
    let payload = &obj["payload"];
    let rates = &payload["rate_limits"];
    if obj["type"] != "event_msg"
        || payload["type"] != "token_count"
        || !(rates["limit_id"].is_null() || rates["limit_id"] == "codex")
    {
        return None;
    }
    let stamp = obj["timestamp"].as_str()?;
    if stamp.len() > 40 || OffsetDateTime::parse(stamp, &Rfc3339).is_err() {
        return None;
    }
    let mut windows = Vec::new();
    for field in ["primary", "secondary"] {
        let w = &rates[field];
        if let (Some(minutes), Some(used), Some(reset)) = (
            w["window_minutes"].as_u64(),
            w["used_percent"].as_f64(),
            w["resets_at"].as_u64(),
        ) {
            if minutes > 0 && reset > 0 && reset < 253402300800 && (0.0..=100.0).contains(&used) {
                windows.push(json!([minutes, 100.0 - used, reset]));
            }
        }
    }
    (!windows.is_empty()).then(|| json!([stamp, windows]))
}

fn latest(mut input: impl Read + Seek) -> io::Result<Option<Value>> {
    let end = input.seek(SeekFrom::End(0))?;
    let start = end.saturating_sub(LIMIT as u64);
    let mut pos = end;
    let mut chunk = [0; BLOCK];
    let mut reversed = Vec::with_capacity(1024);
    while pos > start {
        let n = (pos - start).min(BLOCK as u64) as usize;
        pos -= n as u64;
        input.seek(SeekFrom::Start(pos))?;
        input.read_exact(&mut chunk[..n])?;
        for &byte in chunk[..n].iter().rev() {
            if byte == b'\n' {
                reversed.reverse();
                if let Some(v) = event(&reversed) {
                    return Ok(Some(v));
                }
                reversed.clear();
            } else {
                reversed.push(byte);
            }
        }
    }
    reversed.reverse();
    Ok(if start == 0 { event(&reversed) } else { None })
}

pub fn read(path: &Path) -> Option<Value> {
    if path.extension()? != "jsonl" || !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    latest(File::open(path).ok()?).ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    const ROW: &str = r#"{"type":"event_msg","timestamp":"2026-12-16T12:00:00Z","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":20,"window_minutes":300,"resets_at":42}}}}"#;
    #[test]
    fn crosses_block_and_skips_partial_lines() {
        let data = format!("{}\n{}\n{{", ROW, "x".repeat(BLOCK - 75));
        assert_eq!(latest(Cursor::new(data)).unwrap().unwrap()[1][0][1], 80.0);
    }
    #[test]
    fn ignores_old_and_unrelated_events() {
        let data = format!("{}\n{}", ROW, "x".repeat(LIMIT));
        assert!(latest(Cursor::new(data)).unwrap().is_none());
        assert!(event(ROW.replace("token_count", "message").as_bytes()).is_none());
    }
    #[test]
    fn malformed_limits_are_unknown() {
        for bad in ["-1", "101", "null", "true"] {
            assert!(event(ROW.replace(":20,", &format!(":{bad},")).as_bytes()).is_none());
        }
        assert!(event(ROW.replace("2026-12-16", "invalid").as_bytes()).is_none());
        assert!(event(
            ROW.replace("\"primary\"", "\"limit_id\":\"other\",\"primary\"")
                .as_bytes()
        )
        .is_none());
    }
    #[test]
    fn last_snapshot_wins() {
        let data = format!("{}\n{}", ROW, ROW.replace(":20,", ":34,"));
        assert_eq!(latest(Cursor::new(data)).unwrap().unwrap()[1][0][1], 66.0);
    }
}

pub fn snapshot(root: &Path) -> Option<Value> {
    if root.symlink_metadata().ok()?.is_symlink()
        || root.join("sessions").symlink_metadata().ok()?.is_symlink()
    {
        return None;
    }
    let mut dirs = vec![root.join("sessions")];
    let mut files = vec![];
    for _ in 0..4 {
        let mut next = vec![];
        for dir in dirs {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    next.push(entry.path())
                } else if kind.is_file() && entry.path().extension().is_some_and(|e| e == "jsonl") {
                    files.push((
                        entry.metadata().ok().and_then(|m| m.modified().ok()),
                        entry.path(),
                    ))
                }
            }
        }
        dirs = next;
    }
    files.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
    files
        .iter()
        .take(12)
        .filter_map(|(_, p)| read(p))
        .filter_map(|v| {
            let stamp = OffsetDateTime::parse(v[0].as_str()?, &Rfc3339).ok()?;
            (stamp <= OffsetDateTime::now_utc()).then_some((stamp, v))
        })
        .max_by_key(|(stamp, _)| *stamp)
        .map(|(_, v)| v)
}

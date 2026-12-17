//! Read provider-reported limits only. No tokenizer estimates, credentials,
//! network requests or provider commands in the refresh worker.
use super::{Meter, Stamp, safe_dir, workspace};
use serde_json::Value;
use std::{
    env, fs,
    io::{Read, Seek, SeekFrom},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use termy_quota::profiles;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const DAY: i64 = 86400;
const COPILOT: u32 = 0x78b1ff;
const CLAUDE: u32 = 0xe9a17c;
const COLORS: [u32; 5] = [0x70d1eb, 0xebb6ee, 0xf1ce77, 0x8ddda5, 0xff9cae];

pub(super) fn timestamp(t: &Value) -> Option<i64> {
    t.as_i64()
        .or_else(|| {
            OffsetDateTime::parse(t.as_str()?, &Rfc3339)
                .ok()
                .map(|t| t.unix_timestamp())
        })
        .filter(|v| *v > 0 && *v < 253402300800)
}

pub(super) fn percent(x: &Value) -> Option<f32> {
    x.as_f64()
        .filter(|v| (0.0..=100.0).contains(v))
        .map(|v| v as f32)
}
fn input(path: &Path) -> Option<fs::File> {
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    file.metadata().ok()?.is_file().then_some(file)
}
pub(super) fn json(path: &Path) -> Option<Value> {
    let file = input(path)?;
    if file.metadata().ok()?.len() > 512 * 1024 {
        return None;
    }
    serde_json::from_reader(file.take(512 * 1024)).ok()
}
fn copilot(event: &Value) -> Option<Vec<Meter>> {
    let stamp = timestamp(&event["timestamp"])?;
    if !matches!(
        event["type"].as_str()?,
        "assistant.usage"
            | "model.model_call_failure"
            | "model.model_call"
            | "session.usage_info"
            | "session.quota_info"
            | "account.quota_info"
    ) {
        return None;
    }
    let quotas = event["data"]["quotaSnapshots"].as_object()?;
    let mut list = vec![];
    for (key, label) in [
        ("premium_interactions", "Premium"),
        ("chat", "Chat"),
        ("completions", "Completado"),
    ] {
        let Some(q) = quotas.get(key) else { continue };
        let unlimited = q["isUnlimitedEntitlement"] == true;
        let left = percent(&q["remainingPercentage"]);
        if left.is_none() && !unlimited {
            continue;
        }
        let reset = timestamp(&q["resetDate"]);
        if !q["resetDate"].is_null() && reset.is_none() {
            continue;
        }
        let mut meter = Meter::new(format!("copilot:{key}"), "GitHub Copilot", label, COPILOT);
        meter.stamp = stamp;
        meter.reset = reset.unwrap_or_default();
        meter.unlimited = unlimited;
        meter.left = left.filter(|_| !unlimited);
        list.push(meter);
    }
    (!list.is_empty()).then_some(list)
}
fn last_event(path: &Path, now: i64) -> Option<Vec<Meter>> {
    const LIMIT: u64 = 256 * 1024;
    let mut file = input(path)?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(LIMIT);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::with_capacity(len.min(LIMIT) as usize);
    file.take(LIMIT).read_to_end(&mut buf).ok()?;
    let mut lines = buf.split(|&v| v == b'\n');
    if start != 0 {
        lines.next();
    }
    for line in lines.rev() {
        if line.len() > 128 * 1024
            || !std::str::from_utf8(line).is_ok_and(|s| s.contains("\"quotaSnapshots\""))
        {
            continue;
        }
        if let Ok(value) = serde_json::from_slice(line)
            && let Some(data) = copilot(&value)
            && data[0].stamp <= now
        {
            return Some(data);
        }
    }
    None
}
#[derive(Default)]
pub(super) struct Sources {
    // At most eight bounded tails. Keep numeric results only, never raw lines.
    recent: Vec<(PathBuf, Stamp, Option<Vec<Meter>>)>,
}
impl Sources {
    fn copilot(&mut self, root: &Path, now: i64) -> Vec<Meter> {
        let base = root.join("session-state");
        let mut latest = Vec::new();
        if safe_dir(root) && safe_dir(&base) {
            for entry in fs::read_dir(base).into_iter().flatten().flatten() {
                if !entry.file_type().is_ok_and(|e| e.is_dir()) {
                    continue;
                }
                let path = entry.path().join("events.jsonl");
                let Ok(m) = path.symlink_metadata() else {
                    continue;
                };
                if !m.is_file() || m.mtime() < now - 35 * DAY {
                    continue;
                }
                let stamp = Stamp(m.mtime(), m.mtime_nsec(), m.len(), m.ino());
                let i = latest.partition_point(|(s, _)| *s > stamp);
                if i < 8 {
                    latest.insert(i, (stamp, path));
                    latest.truncate(8)
                }
            }
        }
        let mut next = Vec::with_capacity(latest.len());
        for (stamp, path) in latest {
            let data = self
                .recent
                .iter()
                .find(|(p, s, _)| p == &path && *s == stamp)
                .map(|(_, _, v)| v.clone())
                .unwrap_or_else(|| last_event(&path, now));
            next.push((path, stamp, data))
        }
        self.recent = next;
        self.recent
            .iter()
            .filter_map(|(_, _, v)| v.as_ref())
            .max_by_key(|v| v[0].stamp)
            .cloned()
            .unwrap_or_default()
    }

    pub(super) fn read(&mut self, now: i64) -> Vec<Meter> {
        let home = profiles::home();
        let base = home.join(".copilot");
        let mut rows = self.copilot(&base, now);
        if rows.is_empty() && (safe_dir(&base) || profiles::program("copilot").is_some()) {
            rows.push(Meter::new(
                "copilot:premium_interactions",
                "GitHub Copilot",
                "Premium",
                COPILOT,
            ));
        }
        let dir = workspace::data_dir().join("quotas");
        let claude = safe_dir(&dir)
            .then(|| json(&dir.join("claude.json")))
            .flatten();
        if claude.is_some()
            || safe_dir(&home.join(".claude"))
            || profiles::program("claude").is_some()
        {
            let sample = claude.unwrap_or_default();
            let stamp = timestamp(&sample["stamp"]).unwrap_or(0);
            for (key, label) in [("five_hour", "5 h"), ("seven_day", "7 días")] {
                let mut m = Meter::new(format!("claude:{key}"), "Claude Code", label, CLAUDE);
                if let Some(reset) = timestamp(&sample[key]["reset"])
                    && let Some(value) = percent(&sample[key]["left"])
                {
                    m.left = Some(value);
                    m.reset = reset;
                    m.stamp = stamp;
                }
                rows.push(m);
            }
        }
        let cache = env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".cache"))
            .join("opencode");
        if safe_dir(&cache)
            && let Some(data) = json(&cache.join("quota-export.json"))
        {
            rows.extend(opencode(&data));
        }
        for r in &mut rows {
            r.expire(now)
        }
        rows
    }
}
fn identifier(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 96
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}
fn opencode(sample: &Value) -> Vec<Meter> {
    let Some(providers) = sample["providers"].as_object() else {
        return vec![];
    };
    let mut rows: Vec<Meter> = vec![];
    for (i, (provider, service)) in providers
        .iter()
        .filter(|(k, _)| identifier(k))
        .take(24)
        .enumerate()
    {
        if service["status"] != "ok" {
            continue;
        }
        let Some(stamp) =
            timestamp(&service["fetchedAt"]).or_else(|| timestamp(&sample["exportedAt"]))
        else {
            continue;
        };
        for item in service["entries"].as_array().into_iter().flatten().take(16) {
            if item["renderType"] != "percent" {
                continue;
            }
            let Some(id) = item["id"].as_str().filter(|id| identifier(id)) else {
                continue;
            };
            let Some(value) = percent(&item["percentRemaining"]) else {
                continue;
            };
            let label = item["name"]
                .as_str()
                .filter(|name| name.len() <= 96 && !name.chars().any(char::is_control))
                .unwrap_or(id);
            let name = format!("OpenCode · {provider}");
            let key = format!("opencode:{provider}:{id}");
            if rows.iter().any(|r| r.id == key) {
                continue;
            }
            let mut row = Meter::new(key, &name, label, COLORS[i % COLORS.len()]);
            row.stamp = stamp;
            row.reset = timestamp(&item["resetAt"])
                .or_else(|| timestamp(&item["resetsAt"]))
                .unwrap_or(0);
            row.left = Some(value);
            rows.push(row);
        }
    }
    rows
}

impl Meter {
    fn expire(&mut self, now: i64) {
        let max_age = if self.id.starts_with("opencode:") {
            DAY
        } else if self.reset > 0 {
            35 * DAY
        } else {
            DAY
        };
        if self.stamp > now || self.stamp < now - max_age || self.reset != 0 && self.reset <= now {
            self.left = None;
            self.unlimited = false;
            if self.stamp > now {
                self.stamp = 0
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn copilot_checks_expiry_and_does_not_count_chat_as_premium() {
        let event = json!({"type":"assistant.usage", "timestamp":1000, "data":{"quotaSnapshots":{
            "premium_interactions":{"remainingPercentage":43.5,"resetDate":"1970-01-01T00:20:00Z"},
            "chat":{"isUnlimitedEntitlement":true},"completions":{"remainingPercentage":101}
        }}});
        let mut rows = copilot(&event).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows[1].unlimited);
        rows[0].expire(1100);
        assert_eq!(rows[0].left, Some(43.5));
        rows[0].expire(1200);
        assert_eq!(rows[0].left, None);
        rows[1].expire(999);
        assert!(!rows[1].unlimited);
    }
    #[test]
    fn local_logs_are_bounded_and_symlinks_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let base = root.join("session-state/run");
        fs::create_dir_all(&base).unwrap();
        let event = json!({"type":"model.model_call_failure","timestamp":900,"data":{"quotaSnapshots":{"premium_interactions":{"remainingPercentage":0}}}});
        fs::write(root.join("outside"), format!("{event}\n")).unwrap();
        let file = base.join("events.jsonl");
        std::os::unix::fs::symlink(root.join("outside"), &file).unwrap();
        let mut sources = Sources::default();
        assert!(sources.copilot(root, 1000).is_empty());
        fs::remove_file(&file).unwrap();
        fs::write(&file, format!("{}\n{event}\n{{broken", "a".repeat(300000))).unwrap();
        assert_eq!(sources.copilot(root, 1000)[0].left, Some(0.));
        fs::write(&file, b"broken\n").unwrap();
        assert!(sources.copilot(root, 1000).is_empty());
    }
    #[test]
    fn opencode_takes_percentages_only_and_bounds_freshness() {
        let value = json!({"exportedAt":100,"providers":{"gemini":{"status":"ok","entries":[
            {"id":"gemini.day","renderType":"percent","percentRemaining":78.25},
            {"id":"gemini.day","renderType":"percent","percentRemaining":38.25},
            {"id":"balance","renderType":"money","percentRemaining":8}]},
            "other":{"status":"error","entries":[{"id":"x","renderType":"percent","percentRemaining":90}]}}});
        let mut v = opencode(&value);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].left, Some(78.25));
        v[0].expire(100 + DAY + 1);
        assert_eq!(v[0].left, None);
    }
}

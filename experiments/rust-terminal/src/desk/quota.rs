//! Local quota snapshots. Cache only the latest usage record per recent file.
//! Directory scans run away from the render thread, including on manual refresh.
use super::*;
use std::{
    collections::HashMap,
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::mpsc::{self, RecvTimeoutError, SyncSender},
    time::Duration,
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

#[derive(Default, Clone, PartialEq, Debug)]
struct Sample {
    stamp: i64,
    windows: Vec<(u64, f32, i64)>,
}
impl Sample {
    fn from_record(value: serde_json::Value) -> Option<Self> {
        let stamp = OffsetDateTime::parse(value[0].as_str()?, &Rfc3339)
            .ok()?
            .unix_timestamp();
        let windows = value[1]
            .as_array()?
            .iter()
            .filter_map(|v| Some((v[0].as_u64()?, v[1].as_f64()? as f32, v[2].as_i64()?)))
            .collect();
        Some(Self { stamp, windows })
    }
    fn readings(&self, now: i64) -> Vec<(u64, Option<f32>, i64)> {
        let mut rows: Vec<_> = self
            .windows
            .iter()
            .map(|&(mins, value, reset)| (mins, (reset > now).then_some(value), reset))
            .collect();
        rows.sort_by_key(|r| {
            (
                r.1.is_none(),
                match r.0 {
                    300 => 0,
                    10080 => 1,
                    _ => 2,
                },
            )
        });
        rows
    }
}
fn local(stamp: i64) -> Option<libc::tm> {
    let mut result = std::mem::MaybeUninit::uninit();
    // SAFETY: Linux time_t is i64 on the target. localtime_r writes our
    // exclusive buffer, which is read only after a successful conversion.
    unsafe {
        if libc::localtime_r(&stamp, result.as_mut_ptr()).is_null() {
            return None;
        }
        Some(result.assume_init())
    }
}
pub fn date(stamp: i64) -> String {
    local(stamp).map_or_else(
        || "—".into(),
        |tm| {
            format!(
                "{:02}/{:02} · {:02}:{:02}",
                tm.tm_mday,
                tm.tm_mon + 1,
                tm.tm_hour,
                tm.tm_min
            )
        },
    )
}
fn period(mins: u64) -> String {
    match mins {
        300 => "5 h".into(),
        10080 => "7 días".into(),
        _ => format!("{mins} min"),
    }
}
fn safe_dir(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.is_dir())
}
#[derive(Eq, PartialEq, Clone, Copy, Ord, PartialOrd)]
struct Stamp(i64, i64, u64, u64);
type Cache = HashMap<PathBuf, (Stamp, Option<Sample>)>;
fn snapshot(root: &Path, now: i64, cache: &mut Cache) -> Sample {
    let base = root.join("sessions");
    if !safe_dir(root) || !safe_dir(&base) {
        cache.clear();
        return Sample::default();
    }
    let mut latest = Vec::new();
    for ago in 0..=9 {
        let Some(tm) = local(now - ago * 86400) else {
            continue;
        };
        let year = base.join((tm.tm_year + 1900).to_string());
        let month = year.join(format!("{:02}", tm.tm_mon + 1));
        let dir = month.join(format!("{:02}", tm.tm_mday));
        if !safe_dir(&year) || !safe_dir(&month) || !safe_dir(&dir) {
            continue;
        }
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            if !entry.path().extension().is_some_and(|ext| ext == "jsonl") {
                continue;
            }
            let Ok(m) = entry.metadata() else { continue };
            if !m.is_file() {
                continue;
            }
            let stamp = Stamp(m.mtime(), m.mtime_nsec(), m.len(), m.ino());
            let i = latest.partition_point(|(s, _)| *s > stamp);
            if i < 12 {
                latest.insert(i, (stamp, entry.path()));
                latest.truncate(12);
            }
        }
    }
    let mut newest = None;
    let mut next = Cache::new();
    for (stamp, path) in latest {
        let sample = if let Some((_, record)) = cache.remove(&path).filter(|(s, _)| *s == stamp) {
            record
        } else {
            termy_quota::quota::read(&path).and_then(Sample::from_record)
        };
        if let Some(record) = &sample
            && record.stamp <= now
            && newest
                .as_ref()
                .is_none_or(|old: &Sample| old.stamp < record.stamp)
        {
            newest = sample.clone();
        }
        next.insert(path, (stamp, sample));
    }
    *cache = next;
    newest.unwrap_or_default()
}
#[derive(Default)]
pub struct Quotas {
    series: u64,
    tx: Option<SyncSender<()>>,
    samples: Vec<Sample>,
    icons: Vec<Vec<u8>>,
}
fn now() -> i64 {
    OffsetDateTime::now_utc().unix_timestamp()
}
impl Desk {
    pub fn watch_quota(&mut self) {
        let roots = self
            .workspace
            .profiles
            .iter()
            .map(|a| a.root.clone())
            .collect::<Vec<_>>();
        self.quotas.series += 1;
        let series = self.quotas.series;
        let (tx, rx) = mpsc::sync_channel(1);
        self.quotas.tx = Some(tx);
        self.update_samples(vec![Sample::default(); roots.len()]);
        let sender = self.jobs.sender.clone();
        std::thread::spawn(move || {
            let mut caches = vec![Cache::new(); roots.len()];
            let mut last = None;
            let mut force = false;
            loop {
                let stamp = now();
                let samples = roots
                    .iter()
                    .zip(&mut caches)
                    .map(|(root, c)| snapshot(root, stamp, c))
                    .collect::<Vec<_>>();
                let windows = samples
                    .iter()
                    .map(|s| s.readings(stamp))
                    .collect::<Vec<_>>();
                let state = (samples.clone(), windows);
                if force || last.as_ref() != Some(&state) {
                    sender.post(move |d, _| {
                        if d.quotas.series == series {
                            d.update_samples(samples)
                        }
                    });
                    last = Some(state);
                }
                force = match rx.recv_timeout(Duration::from_secs(60)) {
                    Ok(()) => true,
                    Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => false,
                };
            }
        });
    }
    fn update_samples(&mut self, samples: Vec<Sample>) {
        let stamp = now();
        self.quotas.icons = samples
            .iter()
            .enumerate()
            .map(|(i, s)| {
                crate::rings::raster(
                    true,
                    self.workspace.account_color(i),
                    s.readings(stamp).first().and_then(|r| r.1),
                )
            })
            .collect();
        self.quotas.samples = samples;
        if let Some(sheet) = self.sheets.last_mut()
            && let Page::Quotas(i) = sheet.page
        {
            let selected = sheet.selected;
            self.back();
            self.quota_sheet(i);
            self.sheets.last_mut().unwrap().selected = selected;
        }
        self.dirty = true;
    }
    pub fn refresh_quota(&mut self) {
        if let Some(tx) = &self.quotas.tx {
            let _ = tx.try_send(());
        }
    }
    pub fn quota_reset(&self, i: usize) -> String {
        self.quotas.samples[i]
            .readings(now())
            .into_iter()
            .filter(|(_, v, reset)| v.is_some() && *reset > 0)
            .map(|(_, _, reset)| reset)
            .min()
            .map_or_else(
                || "Sin fecha de reinicio".into(),
                |t| format!("Siguiente reinicio  ·  {}", date(t)),
            )
    }
    pub fn account_ring(&self, i: usize) -> Vec<u8> {
        crate::rings::raster(
            false,
            self.workspace.account_color(i),
            self.quotas.samples[i]
                .readings(now())
                .first()
                .and_then(|r| r.1),
        )
    }
    pub fn brief(&self, i: usize) -> String {
        let parts = self.quotas.samples[i]
            .readings(now())
            .into_iter()
            .filter_map(|(mins, v, _)| v.map(|pc| format!("{}  {pc:.0}%", period(mins))))
            .collect::<Vec<_>>();
        if parts.is_empty() {
            "Sin lectura vigente".into()
        } else {
            parts.join("   ·   ")
        }
    }
    pub fn quota_sheet(&mut self, idx: usize) {
        let mut rows = Vec::new();
        let stamp = now();
        let n = self.workspace.profiles.len();
        for pos in 0..n {
            let i = (idx + pos) % n;
            let account = &self.workspace.profiles[i];
            let sample = &self.quotas.samples[i];
            let tint = self.workspace.account_color(i);
            let name = &account.name;
            let hint = if sample.stamp > 0 {
                format!("Lectura local   {}", date(sample.stamp))
            } else {
                "Sin lecturas recientes de Codex".into()
            };
            rows.push(Field::note(name).tint(tint).hint(hint));
            let readings = sample.readings(stamp);
            let mut periods = vec![300, 10080];
            periods.extend(
                readings
                    .iter()
                    .map(|r| r.0)
                    .filter(|p| !matches!(*p, 300 | 10080)),
            );
            for mins in periods {
                let (_, left, reset) = readings
                    .iter()
                    .find(|r| r.0 == mins)
                    .copied()
                    .unwrap_or((mins, None, 0));
                let label = left.map_or_else(|| "—".into(), |pct| format!("{pct:.0}% disponible"));
                let hint = match (reset, left) {
                    (0, _) => "Sin datos".into(),
                    (_, None) => "Lectura caducada".into(),
                    _ => format!("Reinicio   {}", date(reset)),
                };
                let mut row = Field::note(format!("{}    {label}", period(mins))).hint(hint);
                row.ring = Some(crate::rings::raster(false, tint, left));
                rows.push(row);
            }
        }
        rows.push(Field::action(
            "Actualizar lecturas locales",
            ico!("view-refresh"),
            A::RefreshQuotas,
        ));
        self.show(Sheet::new(
            Page::Quotas(idx),
            "Cuotas de Codex",
            "Disponibilidad según los registros de este equipo",
            ico!("codex"),
            rows,
        ));
    }
    pub fn shortcuts(&mut self, c: &impl Connection, win: u32, gc: u32, p: usize) -> Result<()> {
        let y = self.height - 96;
        let a = self.workspace.account();
        self.paint.begin(SIDE, 40, PANE);
        self.paint.rect(10, 2, 228, 36, 17, 0x1c1d21);
        self.paint.rect(SIDE - 1, 0, 1, 40, 0, RULE);
        for (i, (icon, action, tint)) in [
            (
                ico!("codex"),
                A::Agent(p, a),
                self.workspace.account_color(a),
            ),
            (ico!("document-open-recent"), A::History, MUTED),
            (ico!("issue"), A::Jira(jira::Jira::Open), 0x89b4f7),
            (
                ico!("accessories-text-editor"),
                A::Notes(notes::Notes::Open),
                0xb69ce5,
            ),
            (ico!("image-x-generic"), A::PickFile, MUTED),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 15 + i as i32 * 29;
            if self.hover == action {
                self.paint.rect(x, 6, 28, 28, 12, 0x34363c);
            }
            self.paint.icon(x + 6, 12, icon, tint);
            self.hit(x, y + 6, 28, 28, action);
        }
        let count = self.quotas.icons.len().min(3);
        for i in 0..count {
            let x = 234 - (count - i) as i32 * 26;
            if self.hover == A::Quotas(i) {
                self.paint.rect(x, 7, 26, 26, 13, 0x34363c);
            }
            self.paint.rgba(x + 4, 11, 19, &self.quotas.icons[i]);
            self.hit(x, y + 6, 26, 28, A::Quotas(i));
        }
        self.paint.show(c, win, gc, 0, y)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_recent_local_events_survive_refresh_and_expiry() {
        let dir = tempfile::tempdir().unwrap();
        let now = now();
        let tm = local(now).unwrap();
        let path = dir.path().join(format!(
            "sessions/{}/{:02}/{:02}/run.jsonl",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday
        ));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let line = serde_json::json!({"type":"event_msg","timestamp":"2020-05-01T10:00:00Z","payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":10,"window_minutes":300,"resets_at":now+300},"secondary":{"used_percent":80,"window_minutes":10080,"resets_at":now+500}}}});
        fs::write(&path, format!("{line}\n")).unwrap();
        let mut cache = Cache::new();
        let first = snapshot(dir.path(), now, &mut cache);
        assert_eq!(first.readings(now)[0].1, Some(90.));
        assert_eq!(
            snapshot(dir.path(), now + 350, &mut cache).readings(now + 350)[0].1,
            Some(20.)
        );
        assert!(first.readings(now + 600).iter().all(|v| v.1.is_none()));
        fs::write(&path, b"broken\n").unwrap();
        assert_eq!(snapshot(dir.path(), now, &mut cache), Sample::default());
    }
}

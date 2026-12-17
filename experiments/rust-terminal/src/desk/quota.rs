//! Local quota snapshots. Cache only the latest usage record per recent file.
//! Directory scans run away from the render thread, including on manual refresh.
use super::*;
use std::{
    collections::HashMap,
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::mpsc::{self, RecvTimeoutError, SyncSender},
    time::{Duration, Instant},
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
mod claude;
mod providers;
pub(super) use claude::for_session;
pub(crate) use claude::status;

#[derive(Clone, Debug, PartialEq)]
struct Meter {
    id: String,
    provider: String,
    label: String,
    tint: u32,
    left: Option<f32>,
    unlimited: bool,
    stamp: i64,
    reset: i64,
}
impl Meter {
    fn new(id: impl Into<String>, provider: &str, label: &str, tint: u32) -> Self {
        Self {
            id: id.into(),
            provider: provider.into(),
            label: label.into(),
            tint,
            left: None,
            unlimited: false,
            stamp: 0,
            reset: 0,
        }
    }
    fn title(&self) -> String {
        format!("{} · {}", self.provider, self.label)
    }
    fn remaining(&self) -> String {
        if self.unlimited {
            "Sin límite".into()
        } else if let Some(value) = self.left {
            if value > 0. && value < 1. {
                "<1% disponible".into()
            } else {
                format!("{value:.0}% disponible")
            }
        } else if self.stamp > 0 {
            "Lectura caducada".into()
        } else {
            "Sin lectura".into()
        }
    }
    fn hint(&self) -> String {
        if self.stamp == 0 {
            return if self.id.starts_with("claude:") {
                "Conecta la barra de Claude en «Elegir cuotas visibles»".into()
            } else if self.id.starts_with("copilot:") {
                "Se actualizará cuando Copilot CLI registre una cuota".into()
            } else {
                "Esperando un registro local del proveedor".into()
            };
        }
        let mut hint = format!("Lectura  {}", date(self.stamp));
        if self.reset > 0 {
            hint.push_str(&format!("     ·     Reinicio  {}", date(self.reset)))
        }
        hint
    }
    fn field(&self, selected: Option<bool>) -> Field {
        let label = format!("{}    ·    {}", self.title(), self.remaining());
        let mut f = match selected {
            None => Field::note(label).tint(if self.left.is_some() || self.unlimited {
                self.tint
            } else {
                MUTED
            }),
            Some(on) => Field::toggle("meter", label, on),
        }
        .hint(self.hint());
        f.ring = Some(crate::rings::raster(false, self.tint, self.left));
        f
    }
}
fn automatic(meters: &[Meter]) -> Vec<String> {
    let mut ids: Vec<_> = meters
        .iter()
        .filter(|m| m.left.is_some() || m.unlimited)
        .map(|m| m.id.clone())
        .collect();
    if !ids.iter().any(|id| id.starts_with("codex:"))
        && let Some(m) = meters.iter().find(|m| m.id.starts_with("codex:"))
    {
        ids.push(m.id.clone());
    }
    ids
}

const ROTATION: Duration = Duration::from_secs(5);

struct Ring {
    entries: Vec<usize>,
    current: usize,
    pixels: Vec<u8>,
}
impl Ring {
    fn index(&self) -> usize {
        self.entries[self.current]
    }
    fn render(&mut self, meters: &[Meter]) {
        let m = &meters[self.index()];
        self.pixels = crate::rings::raster(true, m.tint, m.left);
    }
    fn step(&mut self, meters: &[Meter], forward: bool) {
        let n = self.entries.len();
        if n > 1 {
            self.current = (self.current + if forward { 1 } else { n - 1 }) % n;
            self.render(meters);
        }
    }
}

fn provider(m: &Meter) -> &str {
    // Codex profile names identify accounts. OpenCode exports multiple providers.
    if m.id.starts_with("opencode:") {
        &m.provider
    } else {
        m.id.split(':').next().unwrap_or(&m.provider)
    }
}

fn grouped(meters: &[Meter], ids: &[String], preferred: &str) -> Vec<Ring> {
    let mut groups: Vec<Ring> = vec![];
    for (i, m) in meters
        .iter()
        .enumerate()
        .filter(|(_, m)| ids.contains(&m.id))
    {
        if let Some(g) = groups
            .iter_mut()
            .find(|g| provider(&meters[g.index()]) == provider(m))
        {
            g.entries.push(i);
        } else {
            groups.push(Ring {
                entries: vec![i],
                current: 0,
                pixels: vec![],
            });
        }
    }
    for g in &mut groups {
        g.entries.sort_by_key(|&i| meters[i].provider != preferred);
        g.render(meters);
    }
    groups
}

#[derive(Default)]
pub struct Quotas {
    series: u64,
    tx: Option<SyncSender<()>>,
    samples: Vec<Sample>,
    icons: Vec<Ring>,
    due: Option<Instant>,
    pub(super) rotated: bool,
    meters: Vec<Meter>,
    editing: Vec<String>,
    offset: usize,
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
        self.update_samples(vec![Sample::default(); roots.len()], vec![]);
        let sender = self.jobs.sender.clone();
        std::thread::spawn(move || {
            let mut sources = providers::Sources::default();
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
                let others = sources.read(stamp);
                let state = (samples.clone(), windows, others.clone());
                if force || last.as_ref() != Some(&state) {
                    sender.post(move |d, _| {
                        if d.quotas.series == series {
                            d.update_samples(samples, others)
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
    fn update_samples(&mut self, samples: Vec<Sample>, others: Vec<Meter>) {
        self.quotas.samples = samples;
        self.quotas.meters = self.meters(now(), others);
        self.rebuild_rings();
        if let Some(sheet) = self.sheets.last_mut()
            && let Page::Quotas(i) = sheet.page
        {
            let selected = sheet.selected;
            self.back();
            self.quota_sheet(i);
            let sheet = self.sheets.last_mut().unwrap();
            sheet.selected = selected.min(sheet.rows.len().saturating_sub(1));
        }
        self.dirty = true;
    }
    pub fn refresh_quota(&mut self) {
        if let Some(tx) = &self.quotas.tx {
            let _ = tx.try_send(());
        }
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
    fn meters(&self, stamp: i64, others: Vec<Meter>) -> Vec<Meter> {
        let mut meters = vec![];
        for (i, account) in self.workspace.profiles.iter().enumerate() {
            let sample = &self.quotas.samples[i];
            let readings = sample.readings(stamp);
            let mut periods = vec![300, 10080];
            for (p, _, _) in &readings {
                if !periods.contains(p) {
                    periods.push(*p)
                }
            }
            for mins in periods {
                let name = &account.name;
                let mut m = Meter::new(
                    format!("codex:{name}:{mins}"),
                    name,
                    &period(mins),
                    self.workspace.account_color(i),
                );
                if let Some(&(_, left, reset)) = readings.iter().find(|r| r.0 == mins) {
                    m.left = left.filter(|pc| (0.0..=100.0).contains(pc));
                    m.reset = reset;
                    m.stamp = sample.stamp;
                }
                meters.push(m)
            }
        }
        meters.extend(others);
        meters
    }
    fn rebuild_rings(&mut self) {
        let q = &mut self.quotas;
        let ids = self
            .workspace
            .visible_quotas
            .clone()
            .unwrap_or_else(|| automatic(&q.meters));
        q.icons = grouped(&q.meters, &ids, &self.workspace.default_account);
        q.due = None;
        if q.offset >= q.icons.len() || q.icons.len() <= 8 {
            q.offset = 0;
        }
        self.dirty = true;
    }
    pub(super) fn quota_due(&mut self) -> Option<Instant> {
        if self.modal()
            || self.left() == 0
            || self.has_tree()
            || self.dragging()
            || matches!(self.hover, A::Quotas(_))
            || !self.quotas.icons.iter().any(|r| r.entries.len() > 1)
        {
            self.quotas.due = None;
        } else {
            self.quotas
                .due
                .get_or_insert_with(|| Instant::now() + ROTATION);
        }
        self.quotas.due
    }
    pub(super) fn rotate_quotas(&mut self, now: Instant) {
        if self.quota_due().is_some_and(|at| at <= now) {
            let q = &mut self.quotas;
            for ring in &mut q.icons {
                ring.step(&q.meters, true);
            }
            q.due = None;
            q.rotated = true;
        }
    }
    pub(super) fn cycle_quota(&mut self, slot: usize, forward: bool) {
        let q = &mut self.quotas;
        if let Some(r) = q.icons.get_mut(slot) {
            r.step(&q.meters, forward);
            self.hover = A::Quotas(slot);
            self.dirty = true;
        }
    }
    pub(super) fn open_ring(&mut self, slot: usize) {
        self.quota_sheet(self.quotas.icons.get(slot).map_or(usize::MAX, Ring::index));
    }
    pub(super) fn quota_space(&self) -> i32 {
        if self.quotas.icons.len() > 3 { 40 } else { 0 }
    }
    pub(super) fn quota_page(&mut self) {
        let q = &mut self.quotas;
        q.offset = if q.offset + 7 < q.icons.len() {
            q.offset + 7
        } else {
            0
        };
        self.dirty = true;
    }
    pub fn quota_sheet(&mut self, idx: usize) {
        let mut rows = vec![
            Field::action("Elegir cuotas visibles", ico!("settings"), A::QuotaSettings).hint(
                format!(
                    "{}   ·   {} en la barra lateral",
                    if self.workspace.visible_quotas.is_none() {
                        "Automático"
                    } else {
                        "Personalizado"
                    },
                    self.quotas.icons.len()
                ),
            ),
        ];
        if let Some(m) = self.quotas.meters.get(idx) {
            rows.push(m.field(None));
        }
        for (i, m) in self.quotas.meters.iter().enumerate() {
            if i != idx {
                rows.push(m.field(None));
            }
        }
        rows.push(Field::action(
            "Actualizar lecturas locales",
            ico!("view-refresh"),
            A::RefreshQuotas,
        ));
        self.show(Sheet::new(
            Page::Quotas(idx),
            "Cuotas de uso",
            "Disponible por cuenta y periodo  ·  Últimos registros de este equipo",
            ico!("llamp-gauge"),
            rows,
        ));
    }

    pub fn quota_settings(&mut self) {
        let q = &mut self.quotas;
        // Hold the IDs for this particular form even if another provider
        // appears while it is open. An empty selection intentionally hides all.
        q.editing = q.meters.iter().map(|m| m.id.clone()).collect();
        let selection = self
            .workspace
            .visible_quotas
            .clone()
            .unwrap_or_else(|| automatic(&q.meters));
        let mut rows = q
            .meters
            .iter()
            .map(|m| m.field(Some(selection.contains(&m.id))))
            .collect::<Vec<_>>();
        if q.meters.iter().any(|m| m.id.starts_with("claude:")) || self.workspace.claude_usage {
            rows.push(
                Field::toggle(
                    "claude_usage",
                    "Conectar la barra de estado de Claude Code",
                    self.workspace.claude_usage,
                )
                .hint("En sesiones abiertas desde Herramientas · Conserva tu barra actual"),
            );
        }
        rows.push(
            Field::action(
                "Restablecer selección automática",
                ico!("view-refresh"),
                A::AutoQuotas,
            )
            .hint("Un círculo por proveedor · Alterna cada 5 s"),
        );
        self.show(
            Sheet::new(
                Page::QuotaSettings,
                "Cuotas visibles",
                "Un círculo por proveedor · Elige qué cuentas y periodos alternar.",
                ico!("llamp-gauge"),
                rows,
            )
            .form("Guardar"),
        );
    }
    pub fn save_quotas(&mut self, auto: bool) {
        let Some(form) = self.sheets.last().filter(|s| s.page == Page::QuotaSettings) else {
            return;
        };
        self.workspace.visible_quotas = (!auto).then(|| {
            self.quotas
                .editing
                .iter()
                .zip(&form.rows)
                .filter(|(_, f)| matches!(f.control, sheet::Control::Toggle(true)))
                .map(|(id, _)| id.clone())
                .collect()
        });
        if !auto {
            self.workspace.claude_usage = form.on("claude_usage");
        }
        self.quotas.offset = 0;
        self.rebuild_rings();
        self.back();
        if let Some(Page::Quotas(i)) = self.sheets.last().map(|s| s.page) {
            self.back();
            self.quota_sheet(i);
        }
        self.persist();
    }
    pub(super) fn hover_quota(
        &mut self,
        c: &impl Connection,
        win: u32,
        gc: u32,
        i: usize,
    ) -> Result<()> {
        let Some(ring) = self.quotas.icons.get(i) else {
            return Ok(());
        };
        let m = &self.quotas.meters[ring.index()];
        let title = if ring.entries.len() > 1 {
            format!(
                "{} · {}/{} · Rueda ↕",
                m.title(),
                ring.current + 1,
                ring.entries.len()
            )
        } else {
            m.title()
        };
        let width = (self.width - self.left() - 12).clamp(216, 356);
        self.paint.begin(width, 80, POP);
        self.paint.text(14, 22, width - 28, &title, m.tint, 15.8);
        self.paint
            .text(14, 43, width - 28, &m.remaining(), TEXT, 15.);
        self.paint.text(14, 65, width - 28, &m.hint(), MUTED, 13.3);
        self.paint.show(
            c,
            win,
            gc,
            self.left() + 6,
            self.height - 128 - self.quota_space(),
        )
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
        let n = self.quotas.icons.len();
        let extra = self.quota_space();
        if extra > 0 {
            self.paint.show(c, win, gc, 0, y)?;
            self.paint.begin(SIDE, 40, PANE);
            self.paint.rect(SIDE - 1, 0, 1, 40, 0, RULE);
            self.paint.rect(10, 2, 228, 36, 17, 0x1c1d21);
        }
        self.draw_rings(c, win, gc, false)?;
        if n > 8 {
            self.paint.icon(
                209,
                12,
                ico!("view-more-horizontal"),
                if self.hover == A::MoreQuotas {
                    TEXT
                } else {
                    MUTED
                },
            );
            self.hit(204, y + 6, 30, 28, A::MoreQuotas);
        }
        self.paint.show(c, win, gc, 0, y - extra)
    }
    pub(super) fn draw_rings(
        &mut self,
        c: &impl Connection,
        win: u32,
        gc: u32,
        partial: bool,
    ) -> Result<()> {
        let extra = self.quota_space();
        let y = self.height - 96 - extra;
        let n = self.quotas.icons.len();
        let start = self.quotas.offset;
        let count = (n - start).min(if n > 8 { 7 } else { 8 });
        let origin = if extra == 0 {
            234 - count as i32 * 26
        } else {
            (SIDE - if n > 8 { 26 } else { 0 } - count as i32 * 26) / 2
        };
        for j in 0..count {
            let slot = start + j;
            let ring = &self.quotas.icons[slot];
            let action = A::Quotas(slot);
            let x = origin + j as i32 * 26;
            let (dx, dy) = if partial {
                if ring.entries.len() < 2 {
                    continue;
                }
                self.paint.begin(19, 19, 0x1c1d21);
                (0, 0)
            } else {
                if self.hover == action {
                    self.paint.rect(x, 7, 26, 26, 13, 0x34363c);
                }
                (x + 4, 11)
            };
            self.paint.rgba(dx, dy, 19, &ring.pixels);
            let m = &self.quotas.meters[ring.index()];
            let tag = match m.label.as_str() {
                "5 h" => "5h",
                "7 días" => "7d",
                "Diaria" => "1d",
                _ => "",
            };
            if !tag.is_empty() {
                let w = self.paint.measure(tag, 10.);
                self.paint
                    .text(dx + (19 - w) / 2, dy + 13, 14, tag, TEXT, 10.);
            }
            if partial {
                self.paint.show(c, win, gc, x + 4, y + 11)?;
            } else {
                self.hit(x, y + 6, 26, 28, action);
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_ring_per_provider_with_selected_periods_and_preferred_account_first() {
        let mut meters = vec![
            Meter::new("codex:personal:300", "personal", "5 h", 1),
            Meter::new("codex:work:300", "work", "5 h", 2),
            Meter::new("codex:work:10080", "work", "7 días", 2),
            Meter::new("claude:five_hour", "Claude Code", "5 h", 3),
            Meter::new("opencode:a:day", "OpenCode · a", "day", 4),
            Meter::new("opencode:b:day", "OpenCode · b", "day", 5),
        ];
        assert_eq!(automatic(&meters).len(), 1);
        for m in &mut meters {
            m.left = Some(30.);
        }
        let mut rings = grouped(&meters, &automatic(&meters), "work");
        assert_eq!(rings.len(), 4);
        let ring = &mut rings[0];
        assert_eq!(ring.entries, [1, 2, 0]);
        ring.step(&meters, false);
        assert_eq!(ring.index(), 0);
        ring.step(&meters, true);
        assert_eq!(ring.index(), 1);
        meters[1].left = None;
        assert_eq!(
            grouped(&meters, &automatic(&meters), "work")[0].entries,
            [2, 0]
        );
        assert_eq!(
            grouped(&meters, &[meters[2].id.clone()], "work")[0].entries,
            [2]
        );
        assert!(grouped(&meters, &[], "work").is_empty());
    }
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

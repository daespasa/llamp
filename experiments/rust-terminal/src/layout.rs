//! Window-local splits. Tab IDs remain valid when another shell exits or a
//! remote session is moved to another project.
use super::*;

pub(super) struct Split {
    project: usize,
    ids: [u64; 2],
    ratio: u16,
}

impl Lab {
    /// The caller has verified that no tab belongs to the removed project.
    /// Keep the sentinel for independent SSH sessions outside this index space.
    pub(super) fn shift_projects_after(&mut self, removed: usize) {
        fn shift(index: &mut usize, removed: usize) {
            if *index > removed && *index != usize::MAX {
                *index -= 1;
            }
        }
        for tab in &mut self.tabs {
            shift(&mut tab.project, removed);
        }
        for split in &mut self.splits {
            shift(&mut split.project, removed);
        }
    }

    pub(super) fn is_split(&self, project: usize) -> bool {
        self.splits.iter().any(|pair| pair.project == project)
    }
    fn split_index(&self) -> Option<usize> {
        let project = self.tabs.get(self.active)?.project;
        self.splits.iter().position(|pair| pair.project == project)
    }
    pub(super) fn divider_ratio(&self) -> Option<u16> {
        self.split_index().map(|i| self.splits[i].ratio)
    }
    pub(super) fn set_divider(&mut self, x: i32) {
        let Some(i) = self.split_index() else {
            return;
        };
        let w = self.area.0.max(1);
        let edge = 180.min(w / 2);
        let x = (x.max(0) as usize).clamp(edge, w - edge);
        self.splits[i].ratio = ((x * 1000 + w / 2) / w) as u16;
    }
    pub(super) fn focus(&mut self, index: usize) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        let id = tab.id;
        let project = tab.project;
        if let Some(pair) = self.splits.iter_mut().find(|pair| pair.project == project)
            && !pair.ids.contains(&id)
        {
            let previous = self.tabs[self.active].id;
            pair.ids[usize::from(pair.ids[1] == previous)] = id;
        }
        self.active = index;
        self.sequence += 1;
        self.tabs[index].focused = self.sequence;
    }
    pub(super) fn move_to(&mut self, index: usize, project: usize) {
        let tab = &mut self.tabs[index];
        if tab.project != project {
            self.splits.retain(|pair| !pair.ids.contains(&tab.id));
            tab.project = project;
        }
        self.focus(index);
    }
    pub(super) fn divide(&mut self, root: Option<std::path::PathBuf>) -> Result<()> {
        if let Some(i) = self.split_index() {
            self.splits.swap_remove(i);
            return Ok(());
        }
        let current = &self.tabs[self.active];
        let id = current.id;
        let project = current.project;
        let ids = if let Some(other) = self
            .tabs
            .iter()
            .filter(|t| t.project == project && t.id != id)
            .max_by_key(|t| t.focused)
        {
            [other.id, id]
        } else {
            // A standalone device has a local home directory. Never run ssh
            // again or interpret its remote path as the local working path.
            let path = root.or_else(|| current.path.clone());
            self.launch(project, path, None)?;
            [id, self.tabs[self.active].id]
        };
        self.splits.push(Split {
            project,
            ids,
            ratio: 500,
        });
        Ok(())
    }
    pub(super) fn pane(&self, side: usize) -> Option<usize> {
        if let Some(n) = self.split_index() {
            let id = *self.splits[n].ids.get(side)?;
            return self.tabs.iter().position(|t| t.id == id);
        }
        (side == 0 && self.active < self.tabs.len()).then_some(self.active)
    }
    pub(super) fn pane_width(&self) -> usize {
        let w = self.area.0;
        let edge = 180.min(w / 2);
        self.divider_ratio().map_or(w, |ratio| {
            ((w * ratio as usize + 500) / 1000).clamp(edge, w - edge)
        })
    }
    fn columns(&self, w: usize) -> u16 {
        (w.saturating_sub(24) / self.cell().0).clamp(2, 1024) as u16
    }
    pub(super) fn resize(&mut self, w: usize, h: usize) {
        self.area = (w, h);
        let (_, ch) = self.cell();
        self.size.cols = self.columns(self.pane_width());
        self.size.rows = (h.saturating_sub(56) / ch).clamp(2, 400) as u16;
        self.fit_panes();
    }
    // Hidden PTYs retain their own last viewport. Reflow once, when a tab
    // becomes visible, instead of reflowing every hidden grid on drag.
    pub(super) fn fit_panes(&mut self) {
        for side in 0..=usize::from(self.divider_ratio().is_some()) {
            let Some(i) = self.pane(side) else { continue };
            let mut size = self.size;
            if side == 1 {
                size.cols = self.columns(self.area.0 - self.pane_width())
            }
            let t = &mut self.tabs[i];
            if (t.size.cols, t.size.rows) == (size.cols, size.rows) {
                continue;
            }
            t.selection.range = None;
            t.screen
                .lock()
                .unwrap()
                .resize(TermSize::new(size.cols as _, size.rows as _));
            t.writer.trim_later();
            let _ = t.master.resize(size);
            t.size = size;
        }
    }
    pub(super) fn close(&mut self, index: usize) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        let id = tab.id;
        let peer = self
            .splits
            .iter()
            .find(|s| s.ids.contains(&id))
            .map(|pair| {
                if pair.ids[0] == id {
                    pair.ids[1]
                } else {
                    pair.ids[0]
                }
            });
        if let Some(peer) = peer {
            self.splits.retain(|pair| !pair.ids.contains(&id));
            if index == self.active
                && let Some(survivor) = self.tabs.iter().position(|t| t.id == peer)
            {
                self.active = survivor;
            }
        }
        if index == self.active && self.tabs.len() > 1 {
            let project = self.tabs[index].project;
            // Prefer a neighbour in the same project. An agent opened from an
            // inactive tab must instead return to the last focused session.
            let return_to_origin = self.tabs[index].agent;
            self.active = (index + 1..self.tabs.len())
                .chain((0..index).rev())
                .find(|i| !return_to_origin && self.tabs[*i].project == project)
                .or_else(|| {
                    (0..self.tabs.len())
                        .filter(|i| *i != index)
                        .max_by_key(|i| self.tabs[*i].focused)
                })
                .unwrap_or(index);
        }
        self.tabs.remove(index);
        if index < self.active || self.active == self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        if !self.tabs.is_empty() {
            self.focus(self.active)
        }
    }
}

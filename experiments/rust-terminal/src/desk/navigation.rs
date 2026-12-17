//! Sidebar navigation. The label, counter and disclosure affordance occupy
//! separate measured areas, so a change of count never truncates the text.
use super::*;

impl Desk {
    pub(super) fn footer(
        &mut self,
        c: &impl Connection,
        win: u32,
        gc: u32,
        lab: &Lab,
    ) -> Result<()> {
        let (icon, label, n) = if self.sessions {
            (ico!("folder"), "Proyectos", self.workspace.projects.len())
        } else {
            (ico!("utilities-terminal"), "Sesiones", lab.tabs.len())
        };
        let count = if n > 999 {
            "999+".to_owned()
        } else {
            n.to_string()
        };
        let hover = self.hover == A::Switch;
        let active_ssh = self.hover == A::Devices;
        let color = self.workspace.cursor();
        let motion = self.phase(Surface::Sidebar);
        let p = &mut self.paint;
        p.begin(SIDE, 56, PANE);
        p.rect(0, 0, SIDE - 1, 1, 0, RULE);
        p.rect(SIDE - 1, 0, 1, 56, 0, RULE);
        p.rect(9, 10, 151, 36, 9, if hover { 0x303238 } else { 0x1b1c20 });
        p.icon(18, 20, icon, if hover { color } else { TEXT });
        let label_size = if n > 99 { 14.5 } else { 15.8 };
        let count_px = p.measure(&count, 13.3);
        let width = (count_px + 12).max(21);
        let x = (42 + p.measure(label, label_size) + 8).min(136 - width);
        p.text(42, 33, x - 44, label, TEXT, label_size);
        p.rect(
            x,
            18,
            width,
            20,
            10,
            if hover { 0x41444c } else { 0x303238 },
        );
        p.text(
            x + (width - count_px) / 2,
            32,
            count_px + 3,
            &count,
            if hover { color } else { TEXT },
            13.3,
        );
        p.reveal(
            motion,
            if self.sessions { 4 } else { -4 },
            16..137,
            if hover { 0x303238 } else { 0x1b1c20 },
        );
        p.icon(
            138,
            20,
            if self.sessions {
                ico!("pan-up")
            } else {
                ico!("pan-down")
            },
            MUTED,
        );
        if active_ssh {
            p.rect(166, 10, 73, 36, 9, ACTIVE);
        }
        p.icon(
            174,
            20,
            ico!("server"),
            if active_ssh { color } else { MUTED },
        );
        p.text(197, 33, 39, "SSH", TEXT, 15.2);
        self.hit(9, self.height - 46, 151, 36, A::Switch);
        self.hit(166, self.height - 46, 73, 36, A::Devices);
        self.paint.show(c, win, gc, 0, self.height - 56)
    }
}

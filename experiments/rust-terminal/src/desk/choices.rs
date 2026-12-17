//! Use the same values for the searchable list and arrow-key stepping.
//! Only the parent form owns the pending selection.
use super::sheet::Control;
use super::*;

impl Desk {
    pub fn field_options(&mut self, field: usize) {
        let Some(form) = self.sheets.last() else {
            return;
        };
        let Some(row) = form.rows.get(field) else {
            return;
        };
        let Control::Choice(values, current) = &row.control else {
            return;
        };
        let glyph = match row.key {
            "account" | "agent" => ico!("codex") as Icon,
            "icon" | "color" => ico!("folder"),
            _ => form.icon,
        };
        let rows = values
            .iter()
            .enumerate()
            .map(|(i, (key, label))| {
                let action = A::Choose(i);
                match row.key {
                    "account" => {
                        let mut line = Field::action(label, ico!("codex"), action)
                            .tint(self.workspace.account_color(i))
                            .hint(self.brief(i));
                        line.ring = Some(self.account_ring(i));
                        line
                    }
                    "icon" => Field::action(label, projects::icon(key, glyph), action)
                        .tint(projects::color(form.field("color"), TEXT)),
                    "color" => {
                        Field::action(label, projects::icon(form.field("icon"), glyph), action)
                            .tint(projects::color(key, TEXT))
                    }
                    "accent" => Field::action(label, ico!("utilities-terminal"), action)
                        .tint(Workspace::cursor_color(key)),
                    _ => Field::action(label, glyph, action),
                }
            })
            .collect();
        let mut list = Sheet::new(
            Page::Options(field, *current),
            &row.label,
            &form.title,
            glyph,
            rows,
        );
        if values.len() > 7 || matches!(row.key, "terminal_font" | "interface_font") {
            list = list.searchable();
        }
        list.selected = *current;
        self.show(list);
    }

    pub fn choose(&mut self, index: usize) {
        let Some(Page::Options(field, _)) = self.sheets.last().map(|s| s.page) else {
            return;
        };
        self.back();
        if let Some(row) = self.sheets.last_mut().and_then(|s| s.rows.get_mut(field))
            && let Control::Choice(values, current) = &mut row.control
            && index < values.len()
        {
            *current = index;
        }
    }
}

//! Keyboard and pointer driven dialogs. Only a single visible row is rasterized
//! at a time, independently of list length and screen size.
mod multiline;
use super::*;
use std::ops::Range;

const ROW: i32 = 44;
const HEAD: i32 = 62;
const SAMPLE: i32 = 58;
const FOOT: i32 = 56;
const SEARCH: i32 = 44;
const SURFACE: u32 = 0x18191d;
const FOCUS: u32 = 0x282b30;
const EDGE: u32 = 0x34363c;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    CloseSession,
    Browser,
    Image(u64, usize),
    SendingImage(u64),
    PickFile(u64),
    Jira(u64),
    JiraResults(u64),
    Ticket,
    Vault,
    DisconnectVault,
    Notes(u64),
    Tools(u64),
    Provider,
    RegisterTool,
    RemoveTool(usize),
    SwitchAccount(usize),
    Devices,
    Device,
    EditDevice(Option<usize>),
    RemoveDevice(usize),
    Flow(usize, usize),
    EditFlow(usize, Option<usize>),
    DeleteFlow(usize, usize),
    Palette(u64, u64),
    ClearHistory(usize),
    Blocks,
    Explain(usize),
    Session,
    Options(usize, usize),
    Quotas(usize),
    QuotaSettings,
    Project(Option<usize>),
    RemoveProject(usize),
    Agent(Option<usize>, Option<usize>),
    RemoveAgent(usize, Option<usize>),
    Browse(&'static str),
    Roots,
    Scanning(u64),
    Results,
    Trees(usize, u64),
    Welcome,
    Preferences,
    About,
    Help,
    Text,
}

#[derive(Default)]
pub struct Editor {
    pub text: String,
    pub caret: usize,
    pub all: bool,
    pub multi: bool,
    anchor: Option<usize>,
    layout: Option<Box<multiline::Lines>>,
}
impl Editor {
    pub fn from(text: String) -> Self {
        Self {
            caret: text.len(),
            text,
            ..Self::default()
        }
    }
    fn selection(&self) -> Range<usize> {
        if self.all {
            0..self.text.len()
        } else if let Some(a) = self.anchor {
            self.caret.min(a)..self.caret.max(a)
        } else {
            self.caret..self.caret
        }
    }
    pub fn insert(&mut self, raw: &str) {
        let range = self.selection();
        let limit: usize = if self.multi { 16384 } else { 4096 };
        let max = limit.saturating_sub(self.text.len() - range.len());
        let mut s = String::new();
        for c in raw
            .chars()
            .filter(|c| !c.is_control() || self.multi && matches!(c, '\n' | '\t'))
        {
            if s.len() + c.len_utf8() > max {
                break;
            }
            s.push(c);
        }
        self.caret = range.start + s.len();
        self.text.replace_range(range, &s);
        self.all = false;
        self.anchor = None;
        self.invalidate_wrap();
    }
    fn prev(&self) -> usize {
        self.text[..self.caret]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i)
    }
    fn next(&self) -> usize {
        self.caret
            + self.text[self.caret..]
                .chars()
                .next()
                .map_or(0, char::len_utf8)
    }
    pub fn key(&mut self, k: &str, m: input::Modifiers) {
        let old = self.caret;
        if !matches!(k, "left" | "right" | "home" | "end") && !m.ctrl && !m.alt {
            self.invalidate_wrap()
        }

        match k {
            "a" if m.ctrl => {
                self.all = true;
                self.anchor = None;
                return;
            }
            "u" if m.ctrl => {
                self.invalidate_wrap();
                self.text.clear();
                self.caret = 0;
            }
            "home" => self.caret = 0,
            "end" => self.caret = self.text.len(),
            "left" => self.caret = if self.all { 0 } else { self.prev() },
            "right" => {
                self.caret = if self.all {
                    self.text.len()
                } else {
                    self.next()
                }
            }
            "backspace" | "delete" if !self.selection().is_empty() => self.insert(""),
            "backspace" => {
                let i = self.prev();
                self.text.replace_range(i..self.caret, "");
                self.caret = i;
            }
            "delete" => {
                let i = self.next();
                self.text.replace_range(self.caret..i, "");
            }
            "enter" if self.multi => self.insert("\n"),
            _ if k.chars().count() == 1 && !m.ctrl && !m.alt => self.insert(k),
            _ => return,
        }
        self.select_from(
            old,
            m.shift && matches!(k, "left" | "right" | "home" | "end"),
        );
    }
    pub fn visible(&self, focused: bool, width: i32) -> String {
        let mut s = self.text.replace('\n', "↵").replace('\t', " ");
        if focused && !self.all {
            let at = self.text[..self.caret].chars().count();
            let start = at.saturating_sub((width.max(0) as usize / 10).saturating_sub(2));
            s = self
                .text
                .chars()
                .skip(start)
                .take(at - start)
                .chain(['│'])
                .chain(self.text[self.caret..].chars())
                .collect::<String>()
                .replace('\n', "↵")
                .replace('\t', " ");
            if start > 0 {
                s.insert(0, '…');
            }
        }
        s
    }
}
pub enum Control {
    Action(A),
    Text(Editor),
    Toggle(bool),
    Choice(Vec<(String, String)>, usize),
    Note,
}
pub struct Field {
    pub key: &'static str,
    pub label: String,
    pub hint: String,
    pub icon: Option<Icon>,
    pub ring: Option<Vec<u8>>,
    pub color: u32,
    pub control: Control,
}
impl Field {
    fn new(key: &'static str, label: impl Into<String>, control: Control) -> Self {
        Self {
            key,
            label: label.into(),
            hint: String::new(),
            icon: None,
            ring: None,
            color: TEXT,
            control,
        }
    }
    pub fn multi(key: &'static str, label: &str, value: impl Into<String>) -> Self {
        let mut f = Self::text(key, label, value);
        if let Control::Text(e) = &mut f.control {
            e.multi = true;
        }
        f
    }
    pub fn text(key: &'static str, label: &str, value: impl Into<String>) -> Self {
        Self::new(key, label, Control::Text(Editor::from(value.into())))
    }
    pub fn choice(
        key: &'static str,
        label: &str,
        value: &str,
        options: Vec<(String, String)>,
    ) -> Self {
        let i = options.iter().position(|(id, _)| id == value).unwrap_or(0);
        Self::new(key, label, Control::Choice(options, i))
    }
    pub fn toggle(key: &'static str, label: impl Into<String>, value: bool) -> Self {
        Self::new(key, label, Control::Toggle(value))
    }
    pub fn action(label: impl Into<String>, icon: Icon, a: A) -> Self {
        let mut f = Self::new("", label, Control::Action(a));
        f.icon = Some(icon);
        f
    }
    pub fn note(label: impl Into<String>) -> Self {
        Self::new("", label, Control::Note)
    }
    pub fn hint(mut self, value: impl Into<String>) -> Self {
        self.hint = value.into();
        self
    }
    pub fn tint(mut self, color: u32) -> Self {
        self.color = color;
        self
    }
    pub fn value(&self) -> &str {
        match &self.control {
            Control::Text(edit) => &edit.text,
            Control::Choice(items, i) => items.get(*i).map_or("", |v| v.0.as_str()),
            Control::Toggle(on) => {
                if *on {
                    "yes"
                } else {
                    "no"
                }
            }
            _ => "",
        }
    }
}
#[derive(Default, Copy, Clone)]
struct Frame {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    list: i32,
    extra: i32,
    expanded: Option<usize>,
    visible: usize,
}

impl Frame {
    fn row(self, offset: usize, y: i32) -> usize {
        let mut dy = (y - self.list).max(0);
        if let Some(idx) = self.expanded {
            let top = idx.saturating_sub(offset) as i32 * ROW;
            if dy >= top {
                dy -= self.extra.min(dy - top)
            }
        }
        offset + (dy / ROW) as usize
    }
}
pub struct Sheet {
    pub page: Page,
    pub title: String,
    pub subtitle: String,
    pub icon: Icon,
    pub rows: Vec<Field>,
    pub error: String,
    pub ok: &'static str,
    pub cancel: &'static str,
    pub search: Option<Editor>,
    pub selected: usize,
    pub offset: usize,
    pub visible: Vec<usize>,
    frame: Frame,
    filtering: bool,
}
impl Sheet {
    pub fn new(
        page: Page,
        title: impl Into<String>,
        subtitle: impl Into<String>,
        icon: Icon,
        rows: Vec<Field>,
    ) -> Self {
        Self {
            page,
            title: title.into(),
            subtitle: subtitle.into(),
            icon,
            visible: (0..rows.len()).collect(),
            rows,
            error: String::new(),
            ok: "",
            cancel: "Cerrar",
            search: None,
            selected: 0,
            offset: 0,
            frame: Frame::default(),
            filtering: false,
        }
    }
    pub fn form(mut self, title: &'static str) -> Self {
        self.ok = title;
        self.cancel = "Cancelar";
        self
    }
    pub fn searchable(mut self) -> Self {
        self.search = Some(Editor::default());
        self.filtering = true;
        self
    }
    pub fn field(&self, key: &str) -> &str {
        self.rows
            .iter()
            .find(|f| f.key == key)
            .map_or("", |f| f.value())
    }
    pub fn on(&self, key: &str) -> bool {
        self.field(key) == "yes"
    }
    pub fn filter(&mut self) {
        let q = self.search.as_ref().map_or("", |s| s.text.as_str());
        self.visible = if q.is_empty() {
            (0..self.rows.len()).collect()
        } else {
            let items = self
                .rows
                .iter()
                .map(|f| format!("{} {}", f.label, f.hint))
                .collect::<Vec<_>>();
            let mut ranked = termy_quota::rank(q, &items, 5000);
            // Hints stay searchable, but a full name wins over a fuzzy
            // match, e.g. project “Notas” before “Notas de Obsidian”.
            let title = q.trim().to_lowercase();
            if let Some(at) = ranked.iter().position(|&i| {
                self.rows[i]
                    .label
                    .chars()
                    .flat_map(char::to_lowercase)
                    .eq(title.chars())
            }) {
                ranked[..=at].rotate_right(1);
            }
            ranked
        };
        self.selected = 0;
        self.offset = 0;
    }
    pub fn editor(&mut self) -> Option<&mut Editor> {
        if self.filtering {
            return self.search.as_mut();
        }
        let i = *self.visible.get(self.selected)?;
        if let Control::Text(e) = &mut self.rows[i].control {
            Some(e)
        } else {
            None
        }
    }
    pub fn paste(&mut self, text: &str) {
        if let Some(editor) = self.editor() {
            editor.insert(text);
        }
        if self.filtering {
            self.filter();
        }
    }
    fn scroll(&mut self, delta: isize) {
        let count = self.visible.len();
        self.offset = self
            .offset
            .saturating_add_signed(delta)
            .min(count.saturating_sub(self.frame.visible));
        self.selected = self
            .selected
            .clamp(
                self.offset,
                self.offset + self.frame.visible.saturating_sub(1),
            )
            .min(count.saturating_sub(1));
    }
    fn focus(&mut self, index: usize) {
        self.selected = index.min(self.visible.len().saturating_sub(1));
        self.offset = self
            .offset
            .min(self.selected)
            .max((self.selected + 1).saturating_sub(self.frame.visible.max(1)));
    }
    fn step(&mut self, delta: isize) {
        let n = self.visible.len().max(1) as isize;
        self.focus((self.selected as isize + delta).rem_euclid(n) as usize)
    }
    fn agent_action(&self, delete: bool) -> A {
        if self.page == Page::Session
            && let Some(&row) = self.visible.get(self.selected)
            && let Control::Action(A::StartAgent(p, Some(i), false)) = self.rows[row].control
        {
            if delete {
                A::RemoveQuick(p, i)
            } else {
                A::QuickAgent(p, Some(i))
            }
        } else {
            A::None
        }
    }
    fn activate(&mut self, delta: isize) -> A {
        let Some(&i) = self.visible.get(self.selected) else {
            return A::None;
        };
        match &mut self.rows[i].control {
            Control::Action(a) => return *a,
            Control::Toggle(enabled) => *enabled = !*enabled,
            Control::Choice(values, index) if !values.is_empty() => {
                if delta == 0 {
                    return A::Options(i);
                }
                *index = (*index as isize + delta).rem_euclid(values.len() as isize) as usize
            }
            Control::Text(_) => self.filtering = false,
            _ => {}
        }
        A::None
    }
    pub fn key(&mut self, k: &str, m: input::Modifiers) -> A {
        let had_error = !self.error.is_empty();
        self.error.clear();
        if self.page == Page::Results && k == " " {
            return self.activate(1);
        }
        let lower = k.to_ascii_lowercase();
        if let Some(e) = self.editor()
            && e.multi
            && e.vertical(&lower, m)
        {
            return A::None;
        }
        match lower.as_str() {
            "escape" => return A::Back,
            "f2" | "delete" if self.page == Page::Session => {
                return self.agent_action(lower == "delete");
            }
            "s" if m.ctrl && !self.ok.is_empty() => return A::Submit,
            "enter" if m.ctrl && !self.ok.is_empty() => return A::Submit,
            "v" if m.ctrl => return A::Paste(crate::transfer::Kind::Text),
            "c" if m.ctrl => return A::Copy,
            "tab" | "up" | "down" => {
                let reverse = k == "up" || k == "tab" && m.shift;
                let before = self.selected;
                self.step(if reverse { -1 } else { 1 });
                if self.search.is_some() {
                    self.filtering = true;
                } else if !had_error
                    && self.frame.visible != 0
                    && self.frame.visible >= self.visible.len()
                    && self.frame.expanded.is_none()
                {
                    // With no scrolling, filter, error or multi-line editor,
                    // changing focus cannot change the header or footer.
                    return A::RedrawFocus(before);
                }
            }
            "pageup" | "pagedown" => self.scroll(if k == "pageup" {
                -(self.frame.visible as isize)
            } else {
                self.frame.visible as isize
            }),
            "enter"
                if !self.filtering
                    && self.editor().is_some()
                    && !m.shift
                    && !self.ok.is_empty() =>
            {
                return A::Submit;
            }
            "enter" if self.editor().is_none_or(|e| !e.multi) => return self.activate(0),
            " " if self.editor().is_none() => return self.activate(0),
            "right" | "left" if self.editor().is_none() => {
                if let Some(i) = self.visible.get(self.selected)
                    && matches!(
                        self.rows[*i].control,
                        Control::Choice(..) | Control::Toggle(_)
                    )
                {
                    return self.activate(if k == "left" { -1 } else { 1 });
                }
            }
            _ => {
                if let Some(editor) = self.editor() {
                    editor.key(k, m);
                }
                if self.filtering {
                    self.filter();
                }
            }
        }
        A::None
    }
    pub fn click(&mut self, x: i32, y: i32, button: u8, paint: &Paint) -> A {
        let f = self.frame;
        if button == 4 || button == 5 {
            if (f.x..f.x + f.w).contains(&x)
                && (f.list..f.y + f.h - FOOT).contains(&y)
                && f.expanded == Some(f.row(self.offset, y))
                && f.expanded == Some(self.selected)
                && let Some(e) = self.editor()
            {
                for _ in 0..3 {
                    e.vertical(if button == 4 { "up" } else { "down" }, Default::default());
                }
                return A::None;
            }
            self.scroll(if button == 4 { -3 } else { 3 });
            return A::None;
        }
        if button != 1 {
            // A secondary click can cycle choices backwards, never invoke
            // an action, submit a form or dismiss uncommitted changes.
            if button == 3
                && (f.x..f.x + f.w).contains(&x)
                && (f.list..f.y + f.h - FOOT).contains(&y)
            {
                let index = f.row(self.offset, y);
                if self
                    .visible
                    .get(index)
                    .is_some_and(|&i| matches!(self.rows[i].control, Control::Choice(..)))
                {
                    self.focus(index);
                    return self.activate(-1);
                }
            }
            return A::None;
        }
        if x < f.x || x >= f.x + f.w || y < f.y || y >= f.y + f.h {
            return A::Back;
        }
        self.error.clear();
        if y < f.y + HEAD && x > f.x + f.w - 47 {
            return A::Back;
        }
        if y >= f.y + f.h - FOOT {
            if x > f.x + f.w - 160 && !self.ok.is_empty() {
                return A::Submit;
            }
            if x < f.x + 155 {
                return A::Back;
            }
        } else if y >= f.list {
            let index = f.row(self.offset, y);
            if index < self.visible.len() {
                self.focus(index);
                let right = f.x + f.w - x;
                if (13..=85).contains(&right) {
                    let action = self.agent_action(right <= 49);
                    if action != A::None {
                        return action;
                    }
                }
                self.filtering = self.search.is_some();
                if f.expanded == Some(index) {
                    let top = f.list + (index - self.offset) as i32 * ROW;
                    if let Some(e) = self.editor() {
                        e.position(paint, x - f.x, y - top)
                    }
                }
                return self.activate(0);
            }
        } else if self.search.is_some() {
            self.filtering = true;
        }
        A::None
    }
    // Use the same cell geometry, font and cursor as a real terminal without
    // changing the PTYs or saving any of the unconfirmed form values.
    fn prompt_sample(&self, p: &mut Paint, w: i32) {
        p.begin(w, SAMPLE, SURFACE);
        p.rect(14, 2, w - 28, SAMPLE - 6, 8, crate::raster::BG);
        let font = self.field("font").parse::<u16>().unwrap_or(12).clamp(8, 26);
        let (cw, h) = Lab::font_cell(font);
        let top = (SAMPLE - 2 - h as i32) / 2;
        let mut x = 28;
        let mut preview = p.preview.take();
        let name = self.field("nickname").trim();
        let name = if name.is_empty() { "llamp" } else { name };
        let accent = Workspace::cursor_color(self.field("accent"));
        for (text, color) in [(name, TEXT), (" ~ ", MUTED), ("❯ ", accent)] {
            let end = if color == TEXT {
                w - 30 - 5 * cw as i32
            } else {
                w - 30
            };
            for ch in text.chars().take(36) {
                let step = cw * unicode_width::UnicodeWidthChar::width(ch).unwrap_or(1);
                if x + step as i32 > end {
                    break;
                }
                let draw = |i: i32, j: i32, a: u8| {
                    p.pixel(x + i, top + (h * 78 / 100) as i32 + j, color, a)
                };
                if ch != ' '
                    && !match preview.as_mut() {
                        Some(face) => face.draw(ch, h as u16, draw),
                        None => crate::raster::mono_glyph(ch, h as u16, draw),
                    }
                {
                    crate::glyphs::paint(ch.to_string(), step.max(cw), h, color, |i, j, fg, a| {
                        p.pixel(x + i as i32, top + j as i32, fg, a)
                    });
                }
                x += step as i32;
            }
        }
        p.preview = preview;
        p.rect(x, top, 2, h as i32, 0, accent);
    }
    pub fn draw(
        &mut self,
        p: &mut Paint,
        c: &impl Connection,
        win: u32,
        gc: u32,
        (width, height): (i32, i32),
        focus_from: Option<usize>,
    ) -> Result<()> {
        let sample = matches!(self.page, Page::Preferences | Page::Welcome) && height >= 360;
        let head = HEAD
            + if self.search.is_some() {
                SEARCH
            } else if sample {
                SAMPLE
            } else {
                0
            };
        let space = height - 44 - head - FOOT;
        let multi = self
            .rows
            .iter()
            .any(|r| matches!(&r.control,Control::Text(e) if e.multi));
        let extra = if multi {
            (space - ROW * (self.rows.len().min(3) as i32)).clamp(0, 164)
        } else {
            0
        };
        let extra = if extra < 28 { 0 } else { extra };
        // A confirmation without fields goes straight to the action bar.
        // Reserve an empty-state row only for lists with no matches.
        let min_rows = usize::from(self.search.is_some());
        let visible = ((space - extra) / ROW)
            .max(1)
            .min(self.rows.len().max(min_rows) as i32) as usize;
        let h = head + FOOT + visible as i32 * ROW + extra;
        let w = (width - 56).clamp(280, 588);
        let x = (width - w) / 2;
        let mut y = (height - h) / 2;
        self.frame = Frame {
            x,
            y,
            w,
            h,
            list: y + head,
            visible,
            expanded: None,
            extra,
        };
        self.focus(self.selected);
        if extra > 0 {
            self.frame.expanded = (self.offset..self.offset + visible).find(|&pos| {
                self.visible.get(pos).is_some_and(
                    |&idx| matches!(&self.rows[idx].control,Control::Text(e) if e.multi),
                )
            });
        }
        let custom = matches!(self.page, Page::Project(_) | Page::EditDevice(_));
        let glyph = projects::icon(self.field("icon"), self.icon);
        let tint = projects::color(self.field("color"), MINT);
        if focus_from.is_some() {
            y = self.frame.list;
        } else {
            p.begin(w, HEAD, SURFACE);
            p.icon(
                20,
                22,
                if custom { glyph } else { self.icon },
                if custom { tint } else { MINT },
            );
            p.text(49, 26, w - 108, &self.title, TEXT, 19.);
            p.text(49, 47, w - 74, &self.subtitle, MUTED, 14.);
            p.icon(w - 35, 21, ico!("window-close"), MUTED);
            p.popup(c, win, gc, (x, y), (true, false))?;
            y += HEAD;
            if sample {
                self.prompt_sample(p, w);
                p.popup(c, win, gc, (x, y), (false, false))?;
                y += SAMPLE;
            }
            if let Some(filter) = &self.search {
                p.begin(w, SEARCH, SURFACE);
                p.rect(12, 2, w - 24, 35, 7, 0x0d0e11);
                p.icon(24, 12, ico!("edit-find"), MUTED);
                let value = if filter.text.is_empty() {
                    "Buscar…".to_owned()
                } else {
                    filter.visible(self.filtering, w - 90)
                };
                p.text(
                    49,
                    25,
                    w - 83,
                    &value,
                    if filter.text.is_empty() { MUTED } else { TEXT },
                    16.,
                );
                p.popup(c, win, gc, (x, y), (false, false))?;
                y += SEARCH;
            }
        }
        for pos in self.offset..self.offset + visible {
            let expanded = self.frame.expanded == Some(pos);
            let row_height = ROW + if expanded { extra } else { 0 };
            if focus_from.is_some_and(|from| pos != from && pos != self.selected) {
                y += row_height;
                continue;
            }
            p.begin(w, row_height, SURFACE);
            if let Some(&idx) = self.visible.get(pos) {
                let row = &mut self.rows[idx];
                if expanded && let Control::Text(e) = &mut row.control {
                    e.draw_multiple(p, w, row_height, &row.label, pos == self.selected);
                    p.popup(c, win, gc, (x, y), (false, false))?;
                    y += row_height;
                    continue;
                }
                let focused = pos == self.selected;
                if focused && !matches!(row.control, Control::Note) {
                    p.rect(10, 2, w - 20, 40, 7, FOCUS);
                }
                let lx = if let Some(ring) = &row.ring {
                    p.rgba(16, 6, 32, ring);
                    if let Some(icon) = row.icon {
                        p.icon(24, 14, icon, row.color);
                    }
                    56
                } else if let Some(icon) = row.icon {
                    p.icon(
                        22,
                        14,
                        icon,
                        if row.color == TEXT { MUTED } else { row.color },
                    );
                    50
                } else {
                    22
                };
                let right = w - 24;
                match &row.control {
                    Control::Action(_) | Control::Note => {
                        let agent = self.page == Page::Session
                            && matches!(
                                row.control,
                                Control::Action(A::StartAgent(_, Some(_), false))
                            );
                        let max = w - lx - if agent { 92 } else { 45 };
                        if row.hint.is_empty() {
                            p.text(lx, 27, max, &row.label, row.color, 16.)
                        } else {
                            p.text(lx, 19, max, &row.label, row.color, 15.7);
                            p.text(lx, 36, max, &row.hint, MUTED, 13.8);
                        }
                        if agent {
                            p.icon(
                                w - 75,
                                14,
                                ico!("document-edit"),
                                if focused { TEXT } else { MUTED },
                            );
                            p.icon(
                                w - 39,
                                14,
                                ico!("user-trash"),
                                if focused { ALERT } else { MUTED },
                            );
                        } else if matches!(self.page, Page::Options(_, current) if current == idx) {
                            p.icon(w - 38, 14, ico!("check"), MINT);
                        } else if focused && matches!(row.control, Control::Action(_)) {
                            p.icon(w - 35, 14, ico!("corner-down-left"), MUTED);
                        }
                    }
                    ctl => {
                        let start = (w * 42 / 100).min(246);
                        if matches!(ctl, Control::Toggle(_)) && !row.hint.is_empty() {
                            p.text(lx, 19, w - lx - 78, &row.label, TEXT, 15.7);
                            p.text(lx, 36, w - lx - 78, &row.hint, MUTED, 13.8);
                        } else {
                            p.text(
                                lx,
                                26,
                                start - lx - 6,
                                &row.label,
                                if focused { TEXT } else { 0xcad0da },
                                15.5,
                            );
                        }
                        match ctl {
                            Control::Toggle(value) => {
                                p.rect(w - 58, 13, 34, 18, 9, if *value { MINT } else { 0x444750 });
                                p.rect(
                                    w - if *value { 42 } else { 56 },
                                    15,
                                    14,
                                    14,
                                    7,
                                    if *value { PANE } else { TEXT },
                                );
                            }
                            Control::Choice(items, index) => {
                                let (key, label) = items
                                    .get(*index)
                                    .map_or(("", "—"), |(k, v)| (k.as_str(), v.as_str()));
                                let mut left = start + 8;
                                match row.key {
                                    "icon" => {
                                        p.icon(left, 14, glyph, tint);
                                        left += 24;
                                    }
                                    "color" | "accent" => {
                                        let color = if row.key == "accent" {
                                            Workspace::cursor_color(key)
                                        } else {
                                            projects::color(key, MUTED)
                                        };
                                        p.rect(left + 2, 16, 12, 12, 6, color);
                                        left += 24;
                                    }
                                    "account" => {
                                        p.icon(
                                            left,
                                            14,
                                            ico!("codex"),
                                            Workspace::profile_color(key, *index),
                                        );
                                        left += 24;
                                    }
                                    _ => (),
                                }
                                p.text(left, 27, right - left - 22, label, TEXT, 15.7);
                                p.icon(w - 40, 14, ico!("go-down"), MUTED);
                            }
                            Control::Text(e) => {
                                let selected = focused && !self.filtering;
                                p.rect(
                                    start,
                                    6,
                                    right - start + 5,
                                    32,
                                    6,
                                    if selected && e.all {
                                        0x315350
                                    } else {
                                        0x0f1013
                                    },
                                );
                                p.text(
                                    start + 9,
                                    26,
                                    right - start - 10,
                                    &e.visible(selected, right - start - 12),
                                    TEXT,
                                    15.5,
                                );
                            }
                            _ => {}
                        }
                    }
                }
            } else if pos == 0 {
                p.text(24, 26, w - 48, "Sin resultados", MUTED, 16.);
            }
            if self.visible.len() > visible {
                let track = visible * ROW as usize;
                let top = self.offset * track / self.visible.len();
                let bottom = top + (visible * track / self.visible.len()).max(7);
                let here = (pos - self.offset) * ROW as usize;
                let a = top.saturating_sub(here);
                let b = bottom.saturating_sub(here).min(ROW as usize);
                if a < b {
                    p.rect(w - 5, a as i32, 3, (b - a) as i32, 1, 0x636773);
                }
            }
            p.popup(c, win, gc, (x, y), (false, false))?;
            y += ROW;
        }
        if focus_from.is_some() {
            return Ok(());
        }
        if self.frame.expanded.is_none() && extra > 0 {
            p.begin(w, extra, SURFACE);
            p.popup(c, win, gc, (x, y), (false, false))?;
            y += extra;
        }
        p.begin(w, FOOT, SURFACE);
        p.rect(14, 5, w - 28, 1, 0, EDGE);
        p.text(23, 36, 116, self.cancel, MUTED, 15.8);
        if !self.error.is_empty() {
            p.text(112, 35, w - 282, &self.error, ALERT, 14.6);
        } else if self.visible.len() > visible {
            p.text(
                122,
                35,
                158,
                &format!("{} / {}", self.selected + 1, self.visible.len()),
                MUTED,
                14.,
            );
        }
        if !self.ok.is_empty() {
            p.rect(w - 160, 14, 144, 33, 7, MINT);
            p.text(w - 145, 36, 123, self.ok, 0x0e2420, 16.);
        }
        p.popup(c, win, gc, (x, y), (false, true))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_title_beats_a_builtin_action_and_matching_hints() {
        let mut sheet = Sheet::new(
            Page::Palette(1, 1),
            "",
            "",
            ico!("folder"),
            vec![
                Field::action("Notas de Obsidian", ico!("file"), A::More),
                Field::action("Otro", ico!("file"), A::None).hint("Notas"),
                Field::action("Notas", ico!("folder"), A::Project(2)),
            ],
        )
        .searchable();
        sheet.paste("nOtaS");
        assert_eq!(sheet.activate(1), A::Project(2));
        sheet.step(1);
        assert_eq!(sheet.activate(1), A::More);
    }
    #[test]
    fn unicode_edits_and_replacing_selected_text() {
        let mut e = Editor::from("màgic".into());
        let m = input::Modifiers::default();
        for _ in 0..3 {
            e.key("left", m);
        }
        e.key("backspace", m);
        assert_eq!(e.text, "mgic");
        e.key("a", input::Modifiers { ctrl: true, ..m });
        e.insert("codi\nnou");
        assert_eq!(e.text, "codinou");
    }
}

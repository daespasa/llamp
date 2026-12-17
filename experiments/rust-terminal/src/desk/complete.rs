//! Bash keeps ownership of editing. Never inject text unless the original
//! local prompt, cursor position, tab and prefix still match.
use super::*;
use serde_json::json;
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::time::Duration;

#[derive(Default)]
pub struct Completion {
    timer: Option<SyncSender<()>>,
    generation: u64,
}
impl Desk {
    pub fn suggest_later(&mut self, tab: &mut Tab) {
        tab.suggestion = None;
        self.completion.generation += 1;
        if !self.focused || self.overlay() || self.edit.is_some() || !tab.foreground() {
            return;
        }
        if self.completion.timer.is_none() {
            let (tx, rx) = mpsc::sync_channel(1);
            let poster = self.jobs.sender.clone();
            thread::spawn(move || {
                while rx.recv().is_ok() {
                    loop {
                        match rx.recv_timeout(Duration::from_millis(75)) {
                            Ok(()) => continue,
                            Err(RecvTimeoutError::Disconnected) => return,
                            Err(RecvTimeoutError::Timeout) => break,
                        }
                    }
                    poster.post(|d, lab| d.complete(lab, false));
                }
            });
            self.completion.timer = Some(tx);
        }
        let _ = self.completion.timer.as_ref().unwrap().try_send(());
    }
    pub fn complete(&mut self, lab: &Lab, explicit: bool) {
        if !self.focused || self.overlay() || self.edit.is_some() {
            return;
        }
        let tab = &lab.tabs[lab.active];
        let Some(q) = tab
            .prompt_line()
            .filter(|s| !s.trim().is_empty() && !s.starts_with(' ') && s.len() <= 256)
        else {
            if explicit {
                tab.send(b"\t");
            }
            return;
        };
        let id = tab.id;
        let Some(project) = self
            .workspace
            .projects
            .get(tab.project)
            .map(|p| p.path.clone())
        else {
            return;
        };
        let cwd = tab.cwd().unwrap_or_else(|| project.clone());
        self.completion.generation += 1;
        let serial = self.completion.generation;
        self.task(move |ctx, sender| {
            let scripts = ctx.discover(cwd, explicit);
            let request = json!({"op":"complete","project":project,"q":q,"items":scripts});
            let items: Vec<String> = serde_json::from_value(ctx.query(request)?)?;
            sender.post(move |d, lab| {
                let tab = &mut lab.tabs[lab.active];
                if serial != d.completion.generation
                    || tab.id != id
                    || !d.focused
                    || d.overlay()
                    || d.edit.is_some()
                    || tab.prompt_line().as_ref() != Some(&q)
                {
                    return;
                }
                if explicit {
                    match items.len() {
                        0 => tab.send(b"\t"),
                        1 => d.insert_command(lab, id, &items[0]),
                        _ => {
                            let rows = items
                                .into_iter()
                                .map(|name| {
                                    Field::action(name, ico!("corner-down-left"), A::Insert(id))
                                })
                                .collect();
                            d.show(
                                Sheet::new(
                                    Page::Text,
                                    "Completar",
                                    "Intro para insertar sin ejecutar",
                                    ico!("utilities-terminal"),
                                    rows,
                                )
                                .searchable(),
                            );
                        }
                    }
                } else if let Some(first) = items
                    .into_iter()
                    .next()
                    .filter(|s| !s.chars().any(char::is_control))
                {
                    tab.suggestion = Some((q, first));
                }
            });
            Ok(())
        });
    }
    pub fn accept_suggestion(&mut self, lab: &mut Lab) {
        let t = &mut lab.tabs[lab.active];
        if let Some((q, value)) = t.suggestion.take()
            && t.prompt_line().as_ref() == Some(&q)
            && let Some(s) = value.strip_prefix(&q)
        {
            t.paste(s);
        } else {
            t.send(&input::sequence(
                "right",
                input::Modifiers {
                    ctrl: false,
                    shift: false,
                    alt: false,
                },
                t.mode(),
            ));
        }
    }
}

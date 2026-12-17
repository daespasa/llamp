//! Workflows are reviewed and confirmed for a specific directory. Commands
//! from discovered manifests never enter this execution path.
use super::*;
use serde_json::json;
pub type Flow = (String, String);

impl Desk {
    pub fn edit_flow(&mut self, p: usize, index: Option<usize>) {
        let (name, body) = index.map(|i| self.flows[i].clone()).unwrap_or_default();
        let rows = vec![
            Field::text("name", "Nombre", name),
            Field::multi("body", "Órdenes de Bash", body),
        ];
        self.show(
            Sheet::new(
                Page::EditFlow(p, index),
                "Flujo de trabajo",
                "⇧ Intro añade una línea. La ejecución se detiene si falla una orden.",
                ico!("workflow"),
                rows,
            )
            .form("Guardar"),
        );
    }
    pub fn flow(&mut self, p: usize, index: usize) {
        let (name, body) = &self.flows[index];
        let mut rows = vec![
            Field::action("Editar", ico!("document-edit"), A::EditFlow(p, Some(index))),
            Field::action("Eliminar…", ico!("user-trash"), A::DeleteFlow(p, index)).tint(ALERT),
        ];
        for (i, line) in body.lines().enumerate() {
            let mut s = line;
            while s.chars().nth(64).is_some() {
                let at = s.char_indices().nth(64).unwrap().0;
                rows.push(Field::note(&s[..at]));
                s = &s[at..];
            }
            rows.push(Field::note(s).hint(format!("Línea {}", i + 1)));
        }
        let path = self.workspace.projects[p].root().display();
        self.show(
            Sheet::new(
                Page::Flow(p, index),
                name,
                format!("Ejecutar en {path}"),
                ico!("workflow"),
                rows,
            )
            .form("Ejecutar"),
        );
    }
    pub fn remove_flow(&mut self, p: usize, index: usize) {
        self.show(
            Sheet::new(
                Page::DeleteFlow(p, index),
                "Eliminar flujo",
                format!(
                    "{}   ·   {}",
                    self.workspace.projects[p].name, self.flows[index].0
                ),
                ico!("user-trash"),
                vec![],
            )
            .form("Eliminar"),
        );
    }
    pub fn save_flow(&mut self, p: usize, index: Option<usize>, delete: bool) {
        let sheet = self.sheets.last().unwrap();
        let page = sheet.page;
        let old = index.map(|i| self.flows[i].0.clone());
        let project = self.workspace.projects[p].path.clone();
        let name = sheet.field("name").trim().to_owned();
        let body = sheet.field("body").to_owned();
        if !delete
            && (body.trim().is_empty()
                || name.is_empty()
                || name.len() > 120
                || name.chars().any(char::is_control))
        {
            return self.error("Escribe un nombre y una orden como mínimo");
        }
        self.task(move |ctx, sender| {
            let tx = ctx.db.transaction()?;
            let mut error = None;
            if !delete {
                let exists = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM flows WHERE project=? AND name=?)",
                    rusqlite::params![project.to_string_lossy(), name],
                    |r| r.get::<_, bool>(0),
                )?;
                if old.as_deref() != Some(&name) && exists {
                    error = Some("Ya existe un flujo con ese nombre");
                } else if termy_quota::handle(
                    &tx,
                    &json!({"op":"save","name":name,"project":project,"q":body}),
                )? != true
                {
                    error = Some("Evita credenciales, asignaciones y órdenes privadas");
                }
            }
            if error.is_none() {
                if let Some(old) = old
                    && (delete || old != name)
                {
                    termy_quota::handle(&tx, &json!({"op":"delete","project":project,"q":old}))?;
                }
                tx.commit()?;
            }
            sender.post(move |d, _| {
                if d.sheets.last().is_some_and(|s| s.page == page) {
                    if let Some(message) = error {
                        d.error(message);
                    } else {
                        d.dismiss();
                        d.flows.clear();
                    }
                }
            });
            Ok(())
        });
    }
    pub fn run_flow(&mut self, lab: &mut Lab, p: usize, index: usize) {
        let (name, body) = &self.flows[index];
        let mut cmd = Program::new("/bin/bash", name);
        cmd.retain = true;
        cmd.arg("-e");
        cmd.arg("-c");
        cmd.arg(body);
        let path = self.workspace.projects[p].root().to_owned();
        match lab.launch(p, Some(path), Some(cmd)) {
            Ok(()) => {
                self.dismiss();
                self.flows.clear();
            }
            Err(e) => self.error(e),
        }
    }
}

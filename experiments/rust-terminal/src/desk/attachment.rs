//! Clipboard contents stay in memory until the user confirms an attachment.
//! Codex receives an exact PNG of the displayed pixels, without metadata or
//! a path that could have changed since preview. Its lifetime follows the PTY.
use super::*;
use crate::preview::Content;
use tempfile::NamedTempFile;

fn snapshot(image: &image::RgbaImage) -> Result<NamedTempFile> {
    let mut file = tempfile::Builder::new()
        .prefix("llamp-")
        .suffix(".png")
        .tempfile()?;
    use image::ImageEncoder;
    image::codecs::png::PngEncoder::new(&mut file).write_image(
        image.as_raw(),
        image.width(),
        image.height(),
        image::ExtendedColorType::Rgba8,
    )?;
    file.flush()?;
    Ok(file)
}

impl Desk {
    pub fn review_image(&mut self, lab: &Lab) {
        let Some(reader) = &self.reader else { return };
        let Some(Ok(Content::Picture { image, .. })) = &reader.result else {
            return;
        };
        let p = self.project(lab);
        let project = &self.workspace.projects[p];
        let w = &self.workspace;
        let accounts = w
            .profiles
            .iter()
            .map(|a| (a.name.clone(), a.name.clone()))
            .collect();
        let mut agents = vec![("".to_string(), "Codex".to_string())];
        agents.extend(
            project
                .agents
                .iter()
                .enumerate()
                .map(|(i, a)| (i.to_string(), a.name.clone())),
        );
        self.show(
            Sheet::new(
                Page::Image(reader.request, p),
                "Adjuntar imagen a Codex",
                format!(
                    "{}  ·  PNG {} × {}",
                    project.name,
                    image.width(),
                    image.height()
                ),
                ico!("mail-attachment"),
                vec![
                    Field::choice("account", "Cuenta de Codex", &w.default_account, accounts),
                    Field::choice("agent", "Agente", "", agents),
                    Field::note("Revisa la captura antes de compartirla.")
                        .hint("Solo se adjunta la imagen visible"),
                    Field::note("Copia temporal privada").hint("Se borra al terminar el agente"),
                ],
            )
            .form("Abrir sesión"),
        )
    }
    pub fn attach_image(&mut self, lab: &Lab, request: u64, p: usize) {
        let Some(r) = &self.reader else {
            self.back();
            return;
        };
        let Some(Ok(Content::Picture { image, .. })) = &r.result else {
            return;
        };
        if r.request != request || r.id != lab.tabs[lab.active].id || self.project(lab) != p {
            self.back();
            return;
        }
        let image = image.clone();
        let account = self.chosen_account();
        let agent = self
            .sheets
            .last()
            .unwrap()
            .field("agent")
            .parse::<usize>()
            .ok();
        self.generation += 1;
        let page = Page::SendingImage(self.generation);
        self.show(Sheet::new(
            page,
            "Preparando imagen",
            "Puedes cancelarlo con Esc",
            ico!("mail-attachment"),
            vec![Field::note("Codificando PNG…")],
        ));
        let jobs = self.jobs.sender.clone();
        thread::spawn(move || {
            let file = snapshot(&image);
            drop(image);
            jobs.post(move |d, lab| {
                if d.sheets.last().is_none_or(|s| s.page != page) {
                    return;
                }
                d.back();
                if d.reader
                    .as_ref()
                    .is_none_or(|r| r.request != request || r.id != lab.tabs[lab.active].id)
                    || d.project(lab) != p
                {
                    d.back();
                    return;
                }
                let project = &d.workspace.projects[p];
                let result = (|| -> Result<()> {
                    let file = file?;
                    let a = agent.and_then(|i| project.agents.get(i));
                    let cmd = d.workspace.codex(account, a, false, Some(file.path()))?;
                    lab.launch(p, Some(project.root().to_owned()), Some(cmd))?;
                    lab.tabs[lab.active].attachment = Some(file);
                    Ok(())
                })();
                match result {
                    Ok(()) => {
                        d.dismiss();
                        d.close_reader()
                    }
                    Err(e) => d.error(e),
                }
            });
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snapshot_has_private_permissions_and_limited_lifetime() {
        use std::os::unix::fs::PermissionsExt;
        let pixels = image::RgbaImage::from_pixel(100, 50, image::Rgba([1, 2, 3, 200]));
        let file = snapshot(&pixels).unwrap();
        let path = file.path().to_owned();
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
        assert_eq!(
            crate::preview::decode(&std::fs::read(&path).unwrap(), 100).unwrap(),
            pixels
        );
        drop(file);
        assert!(!path.exists());
    }
}

//! Fontconfig is consulted only for a custom family or when opening preferences.
//! Settings contain a family name, never a path to load from a workspace.
use super::*;
use ab_glyph::{Font, FontArc, ScaleFont};
use std::{cell::OnceCell, path::PathBuf, process::Command};

const MAX_BYTES: u64 = 8 * 1024 * 1024;
struct Family {
    name: String,
    path: PathBuf,
    mono: bool,
}
fn families() -> Vec<Family> {
    let Ok(result) = Command::new("/usr/bin/fc-list")
        .args([
            "--format",
            "%{family[0]}\t%{spacing}\t%{file}\n",
            ":slant=0:weight=80:index=0:charset=20-7e",
        ])
        .output()
    else {
        return vec![];
    };
    if !result.status.success() {
        return vec![];
    }
    let mut list = String::from_utf8_lossy(&result.stdout)
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let name = fields.next()?.trim();
            let spacing = fields.next()?;
            let path = PathBuf::from(fields.next()?);
            if fields.next().is_some()
                || !path.is_absolute()
                || name.is_empty()
                || name.len() > 96
                || name.chars().any(char::is_control)
                || !matches!(
                    path.extension()?.to_str()?.to_ascii_lowercase().as_str(),
                    "ttf" | "otf"
                )
                || !path
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.len() <= MAX_BYTES)
            {
                return None;
            }
            Some(Family {
                name: name.into(),
                path,
                mono: spacing == "100",
            })
        })
        .collect::<Vec<_>>();
    list.sort_by(|a, b| {
        a.name
            .cmp(&b.name)
            .then(b.mono.cmp(&a.mono))
            .then(a.path.cmp(&b.path))
    });
    list.dedup_by(|a, b| a.name == b.name);
    list
}
#[derive(Default)]
pub(super) struct Typefaces {
    list: OnceCell<Vec<Family>>,
    ui: String,
    mono: String,
    preview: Option<String>,
}
impl Typefaces {
    pub fn choices(&self, mono: bool, current: &str) -> Vec<(String, String)> {
        let default = if mono { "JetBrains Mono" } else { "Inter" };
        let mut rows = vec![(String::new(), format!("{default} · incluida"))];
        for f in self.list.get_or_init(families) {
            if (!mono || f.mono) && f.name != default {
                rows.push((f.name.clone(), f.name.clone()));
            }
        }
        if !current.is_empty() && !rows.iter().any(|(id, _)| id == current) {
            rows.push((current.into(), format!("{current} · no disponible")));
        }
        rows
    }
    fn custom(&self, name: &str, mono: bool) -> Option<FontArc> {
        use std::io::Read;
        if name.is_empty() {
            return None;
        }
        let file = self
            .list
            .get_or_init(families)
            .iter()
            .find(|f| f.name == name && (!mono || f.mono))?;
        let mut bytes = vec![];
        std::fs::File::open(&file.path)
            .ok()?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() as u64 > MAX_BYTES {
            return None;
        }
        let face = FontArc::try_from_vec(bytes).ok()?;
        let scaled = face.as_scaled(20.);
        let width = scaled.h_advance(face.glyph_id('M'));
        if !(4.0..=28.0).contains(&width) || (mono && width > 12.) {
            return None;
        }
        (' '..='~')
            .all(|c| {
                let id = face.glyph_id(c);
                id.0 != 0 && (!mono || (scaled.h_advance(id) - width).abs() < 0.1)
            })
            .then_some(face)
    }
    fn interface(&mut self, paint: &mut Paint, name: &str) {
        if self.ui != name {
            paint.font = self.custom(name, false).unwrap_or_else(Paint::builtin);
            self.ui = name.into();
        }
    }
    pub fn preview(&mut self, paint: &mut Paint, form: &Sheet) {
        self.interface(paint, form.field("interface_font"));
        let name = form.field("terminal_font");
        if self.preview.as_deref() != Some(name) {
            paint.preview =
                (name != self.mono).then(|| crate::raster::Painter::new(self.custom(name, true)));
            self.preview = Some(name.into());
        }
    }
    pub fn apply(&mut self, paint: &mut Paint, w: &Workspace) {
        self.interface(paint, &w.interface_font);
        if w.terminal_font != self.mono {
            let preview = paint
                .preview
                .take()
                .filter(|_| self.preview.as_ref() == Some(&w.terminal_font));
            let painter = preview.unwrap_or_else(|| {
                crate::raster::Painter::new(self.custom(&w.terminal_font, true))
            });
            painter.install();
            self.mono.clone_from(&w.terminal_font);
        }
        self.preview = None;
        paint.preview = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_listed_families_of_the_right_kind_are_loaded() {
        let fonts = Typefaces::default();
        fonts.list.get_or_init(|| {
            vec![Family {
                name: "Test".into(),
                mono: false,
                path: PathBuf::from("../../public/assets/fonts/Inter.ttf"),
            }]
        });
        assert!(fonts.custom("Test", false).is_some());
        assert!(fonts.custom("Test", true).is_none());
        assert!(
            fonts
                .custom("../../public/assets/fonts/Inter.ttf", false)
                .is_none()
        );
        assert_eq!(fonts.choices(true, "").len(), 1);
        assert!(
            fonts.choices(true, "Missing")[1]
                .1
                .contains("no disponible")
        );
    }
}

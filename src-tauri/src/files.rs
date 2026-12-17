//! Read a single level or a bounded local preview. Never traverse a child symlink.
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

fn resolve(root: &Path, parts: &[String]) -> Result<PathBuf, String> {
    if !root.is_absolute() || !root.is_dir() {
        return Err("Carpeta no disponible".into());
    }
    let base = root
        .canonicalize()
        .map_err(|_| "No se pudo abrir la carpeta")?;
    let mut path = base.clone();
    for part in parts {
        if !matches!(
            Path::new(part).components().next(),
            Some(Component::Normal(_))
        ) || part.contains(['/', '\\', '\0'])
            || (cfg!(windows) && part.contains(':'))
        {
            return Err("Ruta no válida".into());
        }
        path.push(part);
        if path
            .symlink_metadata()
            .map_err(|_| "Archivo no disponible")?
            .is_symlink()
        {
            return Err("No se abren enlaces simbólicos".into());
        }
    }
    let path = path
        .canonicalize()
        .map_err(|_| "No se pudo resolver la ruta")?;
    if !path.starts_with(base) {
        return Err("Ruta fuera del proyecto".into());
    }
    Ok(path)
}

pub fn list(root: &Path, parts: &[String]) -> Result<Value, String> {
    let entries = fs::read_dir(resolve(root, parts)?).map_err(|_| "No se pudo leer la carpeta")?;
    let mut rows = Vec::new();
    let mut truncated = false;
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if !kind.is_file() && !kind.is_dir() {
            continue;
        }
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if rows.len() == 5000 {
            truncated = true;
            break;
        }
        rows.push(json!({"name":name,"dir":kind.is_dir()}));
    }
    Ok(json!({"rows":rows,"truncated":truncated}))
}

pub fn preview(root: &Path, parts: &[String]) -> Result<Vec<u8>, String> {
    let path = resolve(root, parts)?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let limit = match ext.as_str() {
        "pdf" => 32 * 1024 * 1024,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "tif" | "tiff" | "bmp" | "ico" => 12 * 1024 * 1024,
        _ => 2 * 1024 * 1024,
    };
    let meta = path.metadata().map_err(|_| "Archivo no disponible")?;
    if !meta.is_file() {
        return Err("Selecciona un archivo normal".into());
    }
    let too_large = format!(
        "El visor admite hasta {} MiB para este formato.",
        limit / 1024 / 1024
    );
    if meta.len() > limit {
        return Err(too_large);
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(limit + 1).read_to_end(&mut bytes))
        .map_err(|_| "No se pudo leer el archivo")?;
    if bytes.len() as u64 > limit {
        return Err(too_large);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_traversal_and_non_files() {
        let root = std::env::temp_dir();
        for part in ["..", ".", "/", "a/b", "a\\b", ""] {
            assert!(resolve(&root, &[part.into()]).is_err());
        }
        assert!(preview(&root, &[]).is_err());
    }
    #[test]
    fn previews_are_bounded_and_do_not_follow_links() {
        let root = std::env::temp_dir().join(format!("llamp-files-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::write(root.join("a b.sql"), b"SELECT 1").unwrap();
        assert_eq!(preview(&root, &["a b.sql".into()]).unwrap(), b"SELECT 1");
        assert_eq!(list(&root, &[]).unwrap()["rows"][0]["name"], "a b.sql");
        File::create(root.join("big"))
            .unwrap()
            .set_len(2097153)
            .unwrap();
        assert!(preview(&root, &["big".into()]).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&root, root.join("loop")).unwrap();
            assert!(list(&root, &["loop".into()]).is_err());
            assert_eq!(
                list(&root, &[]).unwrap()["rows"].as_array().unwrap().len(),
                2
            );
        }
        fs::remove_dir_all(root).unwrap();
    }
}

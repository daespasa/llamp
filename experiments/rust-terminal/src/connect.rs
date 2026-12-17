//! Shared local configuration and bounded, cancellable read-only commands.
//! Login, account selection and all interactive tools have their own PTY.
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::io::{Read, Seek, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

#[derive(Default, Clone, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub vault: Option<PathBuf>,
    pub host: String,
    pub group: String,
    pub url: String,
    pub reader: Option<PathBuf>,
    pub sha256: String,
}
pub fn local_file(path: &Path, cap: u64) -> Result<Vec<u8>> {
    let meta = path.metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= cap,
        "Archivo de configuración no válido"
    );
    let mut data = vec![];
    std::fs::File::open(path)?
        .take(cap + 1)
        .read_to_end(&mut data)?;
    ensure!(data.len() as u64 <= cap, "El archivo supera el límite");
    Ok(data)
}
impl Settings {
    pub fn load(workspace: &Path) -> Result<Self> {
        let dir = workspace
            .parent()
            .context("No se encuentra la configuración")?;
        let active = dir.join("connections.json");
        let stable = dir
            .parent()
            .context("Carpeta no válida")?
            .join("termy/connections.json");
        let Some(path) = [active, stable].into_iter().find(|p| p.is_file()) else {
            return Ok(Self::default());
        };
        serde_json::from_slice(&local_file(&path, 64 * 1024)?)
            .context("Revisa el formato de connections.json")
    }
}
#[derive(Default, Clone)]
pub struct Cancel(Arc<AtomicBool>);
impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release)
    }
    pub fn check(&self) -> Result<()> {
        ensure!(!self.0.load(Ordering::Acquire), "Consulta cancelada");
        Ok(())
    }
    pub fn run(&self, cmd: &mut Command, stdin: &[u8], seconds: u64) -> Result<Vec<u8>> {
        const LIMIT: u64 = 4 * 1024 * 1024;
        self.check()?;
        let mut output = tempfile::tempfile()?;
        let input = if stdin.is_empty() {
            Stdio::null()
        } else {
            let mut file = tempfile::tempfile()?;
            file.write_all(stdin)?;
            file.rewind()?;
            Stdio::from(file)
        };
        let mut child = cmd
            .process_group(0)
            .stdin(input)
            .stdout(output.try_clone()?)
            .stderr(Stdio::null())
            .spawn()
            .context("No se pudo abrir el cliente")?;
        let start = Instant::now();
        loop {
            if let Some(status) = child.try_wait()? {
                ensure!(
                    status.success(),
                    "No se pudo completar la consulta. Revisa la conexión y la sesión."
                );
                break;
            }
            if self.check().is_err()
                || start.elapsed() > Duration::from_secs(seconds)
                || output.metadata()?.len() > LIMIT
            {
                // SAFETY: this live child was started in its own process
                // group above. Only its workers should be interrupted.
                unsafe {
                    libc::killpg(child.id() as i32, libc::SIGKILL);
                }
                let _ = child.wait();
                self.check()?;
                bail!("La consulta superó el tiempo o tamaño permitido")
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let mut bytes = Vec::new();
        output.rewind()?;
        output.take(LIMIT + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 <= LIMIT,
            "La respuesta es demasiado grande"
        );
        Ok(bytes)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancellation_and_bounded_result() {
        let c = Cancel::default();
        assert_eq!(
            c.run(&mut Command::new("/bin/cat"), b"demo", 1).unwrap(),
            b"demo"
        );
        let other = c.clone();
        let start = Instant::now();
        let work =
            std::thread::spawn(move || other.run(Command::new("/bin/sleep").arg("4"), &[], 8));
        std::thread::sleep(Duration::from_millis(75));
        c.cancel();
        assert!(work.join().unwrap().is_err());
        assert!(start.elapsed() < Duration::from_secs(2));
    }
}

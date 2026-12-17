//! Use one disposable web process. A stalled or closed helper must never block
//! the terminal. URLs are sent through stdin, not argv or the environment.
use super::*;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, TrySendError};

pub struct Browser {
    id: u64,
    tx: mpsc::SyncSender<String>,
}

impl Desk {
    pub fn web(&mut self) {
        self.show(
            Sheet::new(
                Page::Browser,
                "Navegador",
                "Ventana privada · HTTP y HTTPS",
                ico!("web-browser"),
                vec![
                    Field::text("address", "Dirección", ""),
                    Field::action(
                        "Abrir en el navegador del sistema",
                        ico!("web-browser"),
                        A::SystemBrowser,
                    )
                    .hint("Usa tu perfil habitual fuera de Llamp"),
                    Field::note("localhost:3000 o https://…")
                        .hint("Deja el campo en blanco para abrir una ventana vacía."),
                ],
            )
            .form("Abrir"),
        )
    }

    pub fn submit_web(&mut self, external: bool) {
        let input = self.sheets.last().unwrap().field("address").trim();
        let uri: String = if input.is_empty() && !external {
            String::new()
        } else if let Some(url) = crate::address::parse(input) {
            url.into()
        } else {
            return self.error("Usa HTTP o HTTPS sin credenciales");
        };
        if external {
            let jobs = self.jobs.sender.clone();
            std::thread::spawn(move || {
                if !Command::new("xdg-open")
                    .arg(uri)
                    .status()
                    .is_ok_and(|s| s.success())
                {
                    jobs.post(|d, _| d.error("No se pudo abrir el navegador del sistema"))
                }
            });
            self.dismiss()
        } else if let Err(e) = self.send_web(uri) {
            self.error(e)
        } else {
            self.dismiss()
        }
    }

    fn send_web(&mut self, uri: String) -> Result<()> {
        let uri = if let Some(helper) = &self.browser {
            match helper.tx.try_send(uri) {
                Ok(()) => return Ok(()),
                Err(TrySendError::Full(_)) => anyhow::bail!("El navegador está ocupado"),
                Err(TrySendError::Disconnected(uri)) => uri,
            }
        } else {
            uri
        };
        let bin = std::env::current_exe()?.with_file_name("llamp-browser");
        let mut cmd = Command::new(bin);
        cmd.env_clear();
        for name in [
            "DISPLAY",
            "WAYLAND_DISPLAY",
            "XAUTHORITY",
            "GDK_BACKEND",
            "XDG_CURRENT_DESKTOP",
            "DBUS_SESSION_BUS_ADDRESS",
            "XDG_RUNTIME_DIR",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_DATA_DIRS",
            "XDG_CACHE_HOME",
            "LANG",
            "LC_ALL",
            "LC_CTYPE",
            "HOME",
            "TMPDIR",
            "NO_AT_BRIDGE",
        ] {
            if let Some(v) = std::env::var_os(name) {
                cmd.env(name, v);
            }
        }
        let mut child = cmd
            .current_dir("/")
            .env("PATH", "/usr/bin:/bin")
            // Avoid setting up a second GPU renderer for this single software view.
            .env("WEBKIT_DISABLE_DMABUF_RENDERER", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .map_err(|_| anyhow::anyhow!("Falta el navegador de Llamp"))?;
        let mut input = child.stdin.take().unwrap();
        let (tx, rx) = mpsc::sync_channel::<String>(4);
        tx.try_send(uri)?;
        let jobs = self.jobs.sender.clone();
        self.generation += 1;
        let id = self.generation;
        self.browser = Some(Browser { id, tx });
        std::thread::spawn(move || {
            for uri in rx {
                if writeln!(input, "{uri}").is_err() {
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            let ok = child.wait().is_ok_and(|s| s.success());
            jobs.post(move |d, _| {
                if d.browser.as_ref().is_some_and(|b| b.id == id) {
                    d.browser = None;
                    if !ok {
                        d.error("WebKit no está disponible · Ctrl ⇧ B")
                    }
                }
            });
        });
        Ok(())
    }
}

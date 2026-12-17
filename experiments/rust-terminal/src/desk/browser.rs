//! Use one disposable web process. A stalled or closed helper must never block
//! the terminal. URLs are sent through stdin, not argv or the environment.
use super::*;
use std::io::{BufRead, BufReader, Read, Write};
mod panel;
pub(super) use panel::Panel;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, TrySendError};

#[derive(PartialEq, Eq, Clone, Copy)]
pub(super) enum Target {
    Panel,
    Window,
    System,
}
pub(super) struct Request {
    uri: String,
    target: Target,
}
pub struct Browser {
    panel: bool,
    id: u64,
    tx: mpsc::SyncSender<String>,
}

impl Desk {
    pub fn web(&mut self) {
        let mut rows = vec![
            Field::text("address", "Dirección", ""),
            Field::action(
                "Abrir en el navegador del sistema",
                ico!("web-browser"),
                A::SystemBrowser,
            )
            .hint("Usa tu perfil habitual fuera de Llamp"),
            Field::action(
                "Abrir en otra ventana de Llamp",
                ico!("view-dual"),
                A::WindowBrowser,
            )
            .hint("Ventana privada · Ctrl W para cerrar"),
        ];
        if self.browser.is_some() {
            rows.push(Field::action(
                "Cerrar navegador",
                ico!("window-close"),
                A::CloseBrowser,
            ));
        }
        let wide = self.can_dock();
        self.show(
            Sheet::new(
                Page::Browser,
                "Navegador",
                "HTTP o HTTPS · Deja el campo vacío para editar la dirección.",
                ico!("web-browser"),
                rows,
            )
            .form(if wide { "Abrir en panel" } else { "Abrir" }),
        );
    }
    fn can_dock(&self) -> bool {
        self.width - self.left() >= 600 && self.height >= 240
    }
    pub(super) fn close_web(&mut self) {
        self.browser = None;
        self.web_request = None;
        self.dismiss();
    }
    pub(super) fn submit_web(&mut self, target: Target) {
        let external = target == Target::System;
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
        } else {
            let target = if target == Target::Panel && !self.can_dock() {
                Target::Window
            } else {
                target
            };
            self.web_request = Some(Request { uri, target });
        }
    }

    fn send_web(&mut self, uri: String, socket: Option<u32>) -> Result<()> {
        let uri = if let Some(helper) = self
            .browser
            .as_ref()
            .filter(|b| b.panel == socket.is_some())
        {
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
        if let Some(socket) = socket {
            cmd.env("GDK_BACKEND", "x11")
                .env("LLAMP_XEMBED_SOCKET", socket.to_string())
                .stdout(Stdio::piped());
        } else {
            cmd.stdout(Stdio::null());
        }
        let mut child = cmd
            .current_dir("/")
            .env("PATH", "/usr/bin:/bin")
            // Avoid setting up a second GPU renderer for this single software view.
            .env("WEBKIT_DISABLE_DMABUF_RENDERER", "1")
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|_| anyhow::anyhow!("Falta el navegador de Llamp"))?;
        let mut input = child.stdin.take().unwrap();
        let (tx, rx) = mpsc::sync_channel::<String>(4);
        tx.try_send(uri)?;
        let jobs = self.jobs.sender.clone();
        self.generation += 1;
        let id = self.generation;
        self.browser = Some(Browser {
            id,
            tx,
            panel: socket.is_some(),
        });
        std::thread::spawn(move || {
            for uri in rx {
                if writeln!(input, "{uri}").is_err() {
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            if let Some(pipe) = child.stdout.take() {
                let mut line = String::new();
                let ready = BufReader::new(pipe.take(32)).read_line(&mut line).is_ok();
                if let Some(xid) = line.trim().parse::<u32>().ok().filter(|&n| ready && n != 0) {
                    jobs.post(move |d, _| {
                        if d.browser.as_ref().is_some_and(|b| b.id == id)
                            && let Some(panel) = d.dock.as_mut()
                        {
                            panel.plug = Some(xid);
                            d.redraw = true;
                        }
                    });
                } else {
                    drop(child.kill());
                }
            }
            let ok = child.wait().is_ok_and(|s| s.success());
            jobs.post(move |d, _| {
                if d.browser.as_ref().is_some_and(|b| b.id == id) {
                    d.browser = None;
                    d.redraw = true;
                    if !ok {
                        d.error("WebKit no está disponible · Ctrl ⇧ B")
                    }
                }
            });
        });
        Ok(())
    }
}

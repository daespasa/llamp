//! Only the local main WebView may create or control a browser. Its pages
//! run in separate, nonpersistent webviews without application capabilities.
use llamp::address;
use serde::Deserialize;
use tauri::{
    Emitter, EventTarget, LogicalPosition, LogicalSize, Manager, Rect, Webview, WebviewBuilder,
    WebviewUrl, WebviewWindowBuilder,
};
use url::Url;

const PANEL: &str = "llamp-web-panel";

fn web(url: &Url) -> bool {
    address::allowed(url)
        && url.host_str().is_some_and(|host| {
            let host = host.trim_end_matches('.');
            !matches!(host, "tauri.localhost" | "ipc.localhost")
        })
}
fn parse(raw: Option<String>) -> Result<Url, String> {
    raw.as_deref()
        .and_then(address::parse)
        .filter(web)
        .ok_or_else(|| "Usa HTTP o HTTPS sin credenciales.".into())
}

#[derive(Deserialize)]
pub(crate) struct Bounds {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}
impl Bounds {
    fn rect(self) -> Result<Rect, String> {
        if self.width < 1
            || self.height < 1
            || self.x.saturating_add(self.width) > 32768
            || self.y.saturating_add(self.height) > 32768
        {
            return Err("Tamaño del panel no válido".into());
        }
        Ok(Rect {
            position: LogicalPosition::new(self.x, self.y).into(),
            size: LogicalSize::new(self.width, self.height).into(),
        })
    }
}

fn describe(e: tauri::Error) -> String {
    e.to_string()
}

fn separate(main: &Webview, url: Url) -> Result<(), String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let name = format!("browser-{}", NEXT.fetch_add(1, Ordering::Relaxed));
    WebviewWindowBuilder::new(main.app_handle(), name, WebviewUrl::External(url.clone()))
        .title(url.host_str().unwrap_or("Llamp"))
        .incognito(true)
        .on_navigation(web)
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .build()
        .map_err(describe)?;
    Ok(())
}

#[cfg(windows)]
fn system(url: &Url) -> Result<(), String> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let address: Vec<_> = url.as_str().encode_utf16().chain([0]).collect();
    let open: Vec<_> = "open".encode_utf16().chain([0]).collect();
    // SAFETY: Both strings are NUL-terminated and live through this call.
    // No command line is constructed and the URL has passed web().
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            open.as_ptr(),
            address.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize > 32 {
        Ok(())
    } else {
        Err("No se pudo abrir el navegador del sistema".into())
    }
}
#[cfg(not(windows))]
fn system(url: &Url) -> Result<(), String> {
    let program = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else {
        "xdg-open"
    };
    let mut child = std::process::Command::new(program)
        .arg(url.as_str())
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn panel(main: &Webview, url: Url, rect: Rect) -> Result<(), String> {
    if let Some(view) = main.get_webview(PANEL) {
        view.set_bounds(rect).map_err(describe)?;
        view.navigate(url).map_err(describe)?;
        return view.show().map_err(describe);
    }
    let builder = WebviewBuilder::new(PANEL, WebviewUrl::External(url))
        .incognito(true)
        .on_navigation(web)
        .on_download(|_, _| false)
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .on_page_load(|view, payload| {
            if web(payload.url()) {
                let _ = view.emit_to(
                    EventTarget::webview("main"),
                    "llamp-browser-url",
                    payload.url().as_str(),
                );
            }
        });
    main.window()
        .add_child(builder, rect.position, rect.size)
        .map_err(describe)?;
    Ok(())
}

fn control(
    main: &Webview,
    action: &str,
    url: Option<String>,
    bounds: Option<Bounds>,
) -> Result<Option<String>, String> {
    let rect = || {
        bounds
            .ok_or_else(|| "Faltan las dimensiones".to_string())?
            .rect()
    };
    if matches!(action, "window" | "open" | "system" | "validate") {
        let url = parse(url)?;
        match action {
            "window" => separate(main, url.clone())?,
            "open" => panel(main, url.clone(), rect()?)?,
            "system" => system(&url)?,
            _ => {}
        }
        return Ok(Some(url.to_string()));
    }
    if let Some(view) = main.get_webview(PANEL) {
        match action {
            "close" => view.close(),
            "hide" => view.hide(),
            "show" => {
                view.set_bounds(rect()?).map_err(describe)?;
                view.show()
            }
            "resize" => view.set_bounds(rect()?),
            "reload" => view.reload(),
            "back" => view.eval("history.back()"),
            "forward" => view.eval("history.forward()"),
            _ => return Err("Acción desconocida".into()),
        }
        .map_err(describe)?;
    }
    Ok(None)
}

#[tauri::command]
pub(crate) async fn browse(
    window: Webview,
    action: Option<String>,
    url: Option<String>,
    bounds: Option<Bounds>,
) -> Result<Option<String>, String> {
    super::local(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        control(&window, action.as_deref().unwrap_or("window"), url, bounds)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restrict_navigation_and_launch_urls() {
        assert_eq!(
            parse(Some("localhost:9000".into())).unwrap().scheme(),
            "http"
        );
        for bad in [
            "https://tauri.localhost",
            "http://ipc.localhost./",
            "tauri://localhost",
            "file:///tmp/file",
            "https://user@example.test",
        ] {
            assert!(parse(Some(bad.into())).is_err());
        }
    }
    #[test]
    fn validate_geometry_before_converting_to_device_coordinates() {
        assert!(Bounds {
            x: 100,
            y: 45,
            width: 900,
            height: 600
        }
        .rect()
        .is_ok());
        assert!(Bounds {
            x: u32::MAX,
            y: 0,
            width: 900,
            height: 600
        }
        .rect()
        .is_err());
    }
}

//! Optional private web window. Only accepts URLs over its parent's pipe.
//! No terminal, PTY, profile access or script-to-desktop bridge.
#[path = "../../../../src-tauri/src/address.rs"]
mod address;

use gtk::{gdk, glib, prelude::*};
use std::io::BufRead;
use webkit2gtk::{
    DownloadExt, FileChooserRequestExt, NavigationPolicyDecision, NavigationPolicyDecisionExt,
    PermissionRequestExt, PolicyDecisionExt, PolicyDecisionType, URIRequestExt, WebContext,
    WebContextExt, WebView, WebViewExt,
};

pub fn permitted(uri: &str) -> bool {
    (uri.starts_with("https://") || uri.starts_with("http://")) && address::parse(uri).is_some()
}

fn browse(web: &WebView, entry: &gtk::Entry, text: &str) {
    if let Some(url) = address::parse(text) {
        entry.set_text(url.as_str());
        web.load_uri(url.as_str());
        web.grab_focus();
    } else {
        entry.grab_focus();
        entry.select_region(0, -1);
        entry.style_context().add_class("error");
        entry.set_tooltip_text(Some("Usa una dirección HTTP o HTTPS sin credenciales"));
    }
}

fn main() -> Result<(), glib::BoolError> {
    gtk::init()?;
    let socket = std::env::var("LLAMP_XEMBED_SOCKET")
        .ok()
        .and_then(|id| id.parse::<i32>().ok())
        .filter(|id| *id > 0);
    let bar = gtk::HeaderBar::new();
    let window = match socket {
        Some(id) => gtk::Plug::new(id).upcast::<gtk::Window>(),
        None => {
            let window = gtk::Window::new(gtk::WindowType::Toplevel);
            window.set_default_size(1100, 720);
            window.set_position(gtk::WindowPosition::Center);
            window.set_icon_name(Some("llamp"));
            bar.set_show_close_button(true);
            window.set_titlebar(Some(&bar));
            window
        }
    };
    window.set_title("Llamp · Navegador");
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("localhost:3000 o https://…"));
    entry.set_hexpand(true);
    entry.set_max_length(8192);
    entry.connect_changed(|e| {
        e.style_context().remove_class("error");
        e.set_tooltip_text(None);
    });
    let css = gtk::CssProvider::new();
    if css.load_from_data(b"
        window, decoration {background:#131519; box-shadow:0 0 0 1px #34363c; border-radius:8px;}
        headerbar {background: #131519; color:#eceef2; padding: 5px 8px; border-bottom:1px solid #282a30;}
        headerbar button {background:transparent; color:inherit; border:0; box-shadow:none; border-radius:7px; padding:0 6px;}
        headerbar button:hover {background:#292c32;}
        headerbar button:disabled {color:#62646b;}
        headerbar entry {background:#202227; color:#eceef2; border:1px solid #363940; border-radius:8px; min-height:30px; padding:0 11px;}
        headerbar entry:focus {border-color:#7ddfc0;}
        headerbar entry.error {border-color:#f7928a;}
    ").is_ok() {
        gtk::StyleContext::add_provider_for_screen(
            &WidgetExt::screen(&window).expect("GTK display"),
            &css,gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
    let ctx = WebContext::new_ephemeral();
    ctx.set_sandbox_enabled(true);
    ctx.set_cache_model(webkit2gtk::CacheModel::DocumentViewer);
    ctx.connect_download_started(|_, d| d.cancel());
    let web = WebView::with_context(&ctx);
    if let Some(settings) = WebViewExt::settings(&web) {
        use webkit2gtk::{HardwareAccelerationPolicy, SettingsExt};
        settings.set_enable_page_cache(false);
        settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
    }
    web.set_background_color(&gdk::RGBA::new(0.07, 0.08, 0.09, 1.0));
    web.connect_permission_request(|_, request| {
        request.deny();
        true
    });
    web.connect_run_file_chooser(|_, request| {
        request.cancel();
        true
    });
    web.connect_decide_policy(|_, d, kind| {
        if kind == PolicyDecisionType::Response {
            return false;
        }
        if kind == PolicyDecisionType::NavigationAction
            && d.downcast_ref::<NavigationPolicyDecision>()
                .and_then(|n| n.navigation_action())
                .and_then(|a| a.request())
                .and_then(|r| r.uri())
                .is_some_and(|uri| uri == "about:blank" || permitted(&uri))
        {
            return false;
        }
        d.ignore();
        true
    });
    let mut arrows = Vec::new();
    for (n, (icon, label)) in [
        ("go-previous-symbolic", "Atrás · Alt ←"),
        ("go-next-symbolic", "Adelante · Alt →"),
        ("view-refresh-symbolic", "Recargar · Ctrl R"),
    ]
    .into_iter()
    .enumerate()
    {
        let button = gtk::Button::from_icon_name(Some(icon), gtk::IconSize::Menu);
        button.set_tooltip_text(Some(label));
        let weak = web.downgrade();
        button.connect_clicked(move |_| {
            if let Some(web) = weak.upgrade() {
                match n {
                    0 => web.go_back(),
                    1 => web.go_forward(),
                    _ => web.reload(),
                }
            }
        });
        bar.pack_start(&button);
        if n < 2 {
            button.set_sensitive(false);
            arrows.push(button);
        }
    }
    bar.set_custom_title(Some(&entry));
    let e = entry.clone();
    web.connect_uri_notify(move |w| {
        if let Some(url) = w.uri().filter(|url| permitted(url)) {
            e.set_text(&url);
        }
    });
    let e = entry.clone();
    web.connect_estimated_load_progress_notify(move |w| {
        let p = w.estimated_load_progress();
        e.set_progress_fraction(if p >= 1.0 { 0.0 } else { p });
        arrows[0].set_sensitive(w.can_go_back());
        arrows[1].set_sensitive(w.can_go_forward());
    });
    let weak = web.downgrade();
    entry.connect_activate(move |e| {
        if let Some(web) = weak.upgrade() {
            browse(&web, e, &e.text());
        }
    });
    let e = entry.clone();
    let w = web.clone();
    window.connect_key_press_event(move |window, event| {
        use gdk::keys::constants as k;
        let ctrl = event.state().contains(gdk::ModifierType::CONTROL_MASK);
        let alt = event.state().contains(gdk::ModifierType::MOD1_MASK);
        match event.keyval() {
            k::l | k::L if ctrl => {
                e.grab_focus();
                e.select_region(0, -1);
            }
            k::r | k::R if ctrl => w.reload(),
            k::w | k::W if ctrl => window.close(),
            k::Left if alt => w.go_back(),
            k::Right if alt => w.go_forward(),
            k::Escape if e.has_focus() => {
                e.set_text(w.uri().as_deref().unwrap_or(""));
                w.grab_focus();
            }
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    });
    if socket.is_some() {
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let close = gtk::Button::from_icon_name(Some("window-close-symbolic"), gtk::IconSize::Menu);
        close.set_tooltip_text(Some("Cerrar navegador · Ctrl W"));
        let target = window.downgrade();
        close.connect_clicked(move |_| {
            if let Some(window) = target.upgrade() {
                window.close();
            }
        });
        entry.set_width_chars(8);
        bar.pack_end(&close);
        column.pack_start(&bar, false, false, 0);
        column.pack_start(&web, true, true, 0);
        window.add(&column);
    } else {
        window.add(&web);
    }
    window.connect_destroy(|_| gtk::main_quit());
    window.show_all();
    if let Some(plug) = window.downcast_ref::<gtk::Plug>() {
        // Only the child window ID crosses this pipe. The host checks the
        // parent before mapping it or giving it input focus.
        let id = PlugExt::id(plug);
        WidgetExt::display(plug).flush();
        println!("{id}");
    }
    let (tx, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send_blocking(line).is_err() {
                break;
            }
        }
    });
    glib::MainContext::default().spawn_local(async move {
        while let Ok(line) = rx.recv().await {
            if socket.is_none() {
                window.present();
            }
            if line.is_empty() {
                entry.grab_focus();
                entry.select_region(0, -1);
            } else {
                browse(&web, &entry, &line);
            }
        }
        gtk::main_quit();
    });
    gtk::main();
    Ok(())
}

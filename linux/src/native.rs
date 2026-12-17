//! Optional single-project Rust window. The full workspace remains open separately.
use gtk::{gdk, gio, glib, pango};
use rusqlite::Connection;
use serde_json::json;
use std::{
    cell::{Cell, RefCell},
    fs,
    path::PathBuf,
    rc::Rc,
};
use termy_quota::{discover, handle, init, rank};
use vte4::{prelude::*, Terminal};

fn line(t: &Terminal, row: i64) -> String {
    t.text_range_format(vte4::Format::Text, row, 0, row, t.column_count())
        .0
        .unwrap_or_default()
        .to_string()
}
fn prompt(t: &Terminal, mark: &str) -> Option<String> {
    if !t.window_title()?.starts_with(mark) {
        return None;
    }
    let (col, r) = t.cursor_position();
    let full = line(t, r);
    let partial = t.text_range_format(vte4::Format::Text, r, 0, r, col).0?;
    if partial.as_str() != full {
        return None;
    }
    Some(full.split_once("❯ ")?.1.to_owned())
}
fn resources() -> PathBuf {
    std::env::var_os("LLAMP_RESOURCE_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent()?.parent()?.parent().map(PathBuf::from))
        })
        .filter(|root| root.join("shell.rc").is_file())
        .unwrap_or_else(|| PathBuf::from("/usr/lib/llamp"))
}

fn caption_icon(name: &str) -> PathBuf {
    resources().join(format!("assets/icons/caption-{name}.svg"))
}

fn build(app: &gtk::Application, root: &str, db: Rc<Connection>, tasks: Vec<String>) {
    let win = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Llamp")
        .default_width(1030)
        .default_height(655)
        .build();
    let provider = gtk::CssProvider::new();
    provider.load_from_data("window {background:#030303;color:#edf1f3;} headerbar {background:#121316;color:#e3e5ea;min-height:42px;border-bottom:1px solid #25262a;} headerbar button {color:#b4babf;background:transparent;box-shadow:none;border:0;} headerbar button:hover {background:#292c31;}
        window.csd,window.solid-csd {border:1px solid #25262a;box-shadow:none;padding:0;}
        headerbar .caption {min-width:36px;min-height:30px;padding:0;margin:5px 0;border-radius:7px;}
        headerbar .caption.close:hover {background:#a63840;}
        entry,list {background:#16181c;color:#ecedf1;} row {padding:8px 14px;} row:selected {background:#263833;color:#93e5c4;} .hint {color:#80868f;}");
    gtk::style_context_add_provider_for_display(
        &gtk::prelude::WidgetExt::display(&win),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let head = gtk::HeaderBar::new();
    head.set_show_title_buttons(false);
    let controls = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    for (name, action, tip) in [
        ("minimize", "window.minimize", "Minimizar"),
        ("maximize", "window.toggle-maximized", "Maximizar"),
        ("close", "window.close", "Cerrar"),
    ] {
        let image = gtk::Image::from_file(caption_icon(name));
        image.set_pixel_size(16);
        image.set_halign(gtk::Align::Center);
        image.set_valign(gtk::Align::Center);
        let button = gtk::Button::builder()
            .child(&image)
            .action_name(action)
            .tooltip_text(tip)
            .css_classes(["caption", name])
            .build();
        controls.append(&button);
        if name == "maximize" {
            win.connect_maximized_notify(move |window| {
                let (glyph, tip) = if window.is_maximized() {
                    ("restore", "Restaurar")
                } else {
                    ("maximize", "Maximizar")
                };
                image.set_from_file(Some(caption_icon(glyph)));
                button.set_tooltip_text(Some(tip));
            });
        }
    }
    head.pack_end(&controls);
    let name = std::path::Path::new(root)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Llamp");
    let title = gtk::Label::new(Some(name));
    let caption = gtk::Box::new(gtk::Orientation::Horizontal, 7);
    let logo = gtk::Image::from_file(resources().join("llamp.svg"));
    logo.set_pixel_size(23);
    caption.append(&logo);
    caption.append(&title);
    head.set_title_widget(Some(&caption));
    let history = gtk::Button::with_label("Historial   Ctrl R");
    let palette = gtk::Button::with_label("Tareas   Ctrl P");
    head.pack_start(&palette);
    head.pack_start(&history);
    win.set_titlebar(Some(&head));
    let stack = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let entry = gtk::Entry::builder()
        .placeholder_text("Buscar e insertar en la terminal…")
        .build();
    let list = gtk::ListBox::new();
    stack.append(&entry);
    stack.append(&list);
    entry.set_visible(false);
    list.set_visible(false);
    let overlay = gtk::Overlay::new();
    let term = Terminal::new();
    term.set_scrollback_lines(30000);
    term.set_color_background(&gdk::RGBA::BLACK);
    term.set_color_foreground(&gdk::RGBA::new(0.9, 0.92, 0.95, 1.0));
    term.set_color_cursor(Some(&gdk::RGBA::new(0.45, 0.87, 0.74, 1.0)));
    term.set_cursor_shape(vte4::CursorShape::Ibeam);
    term.set_allow_hyperlink(true);
    term.set_font(Some(&pango::FontDescription::from_string("Monospace 12")));
    term.set_vexpand(true);
    overlay.set_margin_top(14);
    overlay.set_margin_start(14);
    overlay.set_margin_end(14);
    overlay.set_margin_bottom(14);
    overlay.set_child(Some(&term));
    let ghost = gtk::Label::builder()
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Start)
        .css_classes(["hint"])
        .build();
    let attrs = pango::AttrList::new();
    attrs.insert(pango::AttrFontDesc::new(
        &pango::FontDescription::from_string("Monospace 12"),
    ));
    ghost.set_attributes(Some(&attrs));
    overlay.add_overlay(&ghost);
    overlay.set_can_target(true);
    ghost.set_can_target(false);
    stack.append(&overlay);
    win.set_child(Some(&stack));
    let mark = glib::uuid_string_random().to_string();
    let project = root.to_owned();
    let request = Rc::new(move |op: &str, q: &str| {
        handle(&db,&json!({"op":op,"project":project,"q":q,"items":if op=="complete"{&tasks[..]}else{&[]}})).unwrap_or_default()
    });
    let ready = Rc::new(Cell::new(false));
    let seq = Cell::new(None::<usize>);
    let previous = Cell::new(0);
    let id = mark.clone();
    let call = request.clone();
    let active = ready.clone();
    term.connect_window_title_changed(move |t| {
        let title = t.window_title().unwrap_or_default();
        active.set(title.starts_with(&id));
        if !active.get() {
            return;
        }
        let now = title
            .split(':')
            .nth(1)
            .and_then(|s| s.parse::<usize>().ok());
        let row = t.cursor_position().1;
        if let Some(old) = seq.get() {
            if Some(old + 1) == now && row > previous.get() {
                if let Some((_, cmd)) = line(t, previous.get()).split_once("❯ ") {
                    call("record", cmd);
                }
            }
        }
        previous.set(row);
        seq.set(now);
    });
    let id = mark.clone();
    let call = request.clone();
    let hint = ghost.clone();
    term.connect_contents_changed(move |t| {
        hint.set_visible(false);
        let Some(q) = prompt(t, &id) else { return };
        if q.is_empty() || q.starts_with(' ') || q.len() > 256 {
            return;
        }
        let res = call("complete", &q);
        if let Some(s) = res[0].as_str().and_then(|s| s.strip_prefix(&q)) {
            let (x, row) = t.cursor_position();
            let offset = t
                .vadjustment()
                .map(|a| a.value() as i64)
                .unwrap_or_default();
            if row < offset || row >= offset + t.row_count() {
                return;
            }
            hint.set_text(s);
            hint.set_margin_start((x * t.char_width()) as i32 + 1);
            hint.set_margin_top(((row - offset) * t.char_height()) as i32 + 1);
            hint.set_visible(true);
        }
    });
    let choices = Rc::new(RefCell::new(Vec::<String>::new()));
    let c = choices.clone();
    let l = list.clone();
    let render = Rc::new(move |q: &str| {
        while let Some(row) = l.first_child() {
            l.remove(&row)
        }
        let items = c.borrow();
        for idx in rank(q, &items, 7) {
            let label = gtk::Label::builder()
                .label(&items[idx])
                .xalign(0.0)
                .ellipsize(pango::EllipsizeMode::End)
                .build();
            l.append(&label);
        }
        l.select_row(l.row_at_index(0).as_ref());
    });
    let draw = render.clone();
    entry.connect_changed(move |e| draw(&e.text()));
    let call = request.clone();
    let e = entry.clone();
    let l = list.clone();
    let t = term.clone();
    let id = mark.clone();
    let open = Rc::new(move |hist: bool| {
        let Some(q) = prompt(&t, &id) else { return };
        let reply = call(if hist { "history" } else { "complete" }, "");
        *choices.borrow_mut() = reply
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| if hist { v[0].as_str() } else { v.as_str() })
            .map(String::from)
            .collect();
        e.set_visible(true);
        l.set_visible(true);
        e.set_text(&q);
        render(&q);
        e.grab_focus();
        e.set_position(-1);
    });
    let f = open.clone();
    history.connect_clicked(move |_| f(true));
    let f = open.clone();
    palette.connect_clicked(move |_| f(false));
    let e = entry.clone();
    let l = list.clone();
    let t = term.clone();
    let id = mark.clone();
    let dismiss = Rc::new(move |chosen: Option<String>| {
        e.set_visible(false);
        l.set_visible(false);
        t.grab_focus();
        if let (Some(s), Some(q)) = (chosen, prompt(&t, &id)) {
            if !q.is_empty() {
                t.feed_child(b"\x15")
            }
            t.paste_text(&s);
        }
    });
    let close = dismiss.clone();
    list.connect_row_activated(move |_, row| {
        close(
            row.child()
                .and_downcast::<gtk::Label>()
                .map(|l| l.text().to_string()),
        )
    });
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let t = term.clone();
    let id = mark.clone();
    keys.connect_key_pressed(move |_, key, _, state| {
        use glib::Propagation::{Proceed, Stop};
        if gtk::prelude::WidgetExt::is_visible(&entry) {
            match key {
                gdk::Key::Escape => dismiss(None),
                gdk::Key::Return => {
                    if let Some(row) = list.selected_row() {
                        row.emit_activate()
                    }
                }
                gdk::Key::Up | gdk::Key::Down => {
                    let i = list.selected_row().map(|r| r.index()).unwrap_or(0);
                    if let Some(row) =
                        list.row_at_index(i + if key == gdk::Key::Up { -1 } else { 1 })
                    {
                        list.select_row(Some(&row))
                    }
                }
                _ => return Proceed,
            }
            return Stop;
        }
        if !ready.get() {
            return Proceed;
        }
        if state.contains(gdk::ModifierType::CONTROL_MASK)
            && matches!(key, gdk::Key::p | gdk::Key::r)
        {
            open(key == gdk::Key::r);
            return Stop;
        }
        if key == gdk::Key::Right && ghost.is_visible() && prompt(&t, &id).is_some() {
            t.paste_text(&ghost.text());
            return Stop;
        }
        Proceed
    });
    win.add_controller(keys);
    let script_path = resources().join("shell.rc");
    let script = script_path.to_str().expect("shell path");
    let token = format!("TERMY_MARK={mark}");
    let mut args = vec!["/usr/bin/env"];
    if std::env::var_os("TERMY_LOCAL_CAIRO").is_some() {
        args.extend(["-u", "GSK_RENDERER", "-u", "TERMY_LOCAL_CAIRO"])
    }
    if std::env::var_os("TERMY_LOCAL_GL").is_some() {
        args.extend(["-u", "GDK_DEBUG", "-u", "TERMY_LOCAL_GL"])
    }
    args.extend(["/bin/bash", "--rcfile", script, "-i"]);
    let fail = title.clone();
    term.spawn_async(
        vte4::PtyFlags::DEFAULT,
        Some(root),
        &args,
        &[&token, "TERM_PROGRAM=Llamp", "COLORTERM=truecolor"],
        glib::SpawnFlags::DEFAULT,
        || {},
        -1,
        None::<&gio::Cancellable>,
        move |r| {
            if r.is_err() {
                fail.set_text("No se pudo iniciar Bash")
            }
        },
    );
    let live = Rc::new(Cell::new(true));
    let running = live.clone();
    term.connect_child_exited(move |_, _| {
        running.set(false);
        title.set_text("Sesión finalizada")
    });
    win.connect_close_request(move |w| {
        if !live.get() {
            return glib::Propagation::Proceed;
        }
        let d = gtk::MessageDialog::builder()
            .transient_for(w)
            .modal(true)
            .text("¿Cerrar esta terminal y detener su proceso?")
            .buttons(gtk::ButtonsType::YesNo)
            .build();
        let weak = w.downgrade();
        let flag = live.clone();
        d.connect_response(move |d, r| {
            d.close();
            if r == gtk::ResponseType::Yes {
                flag.set(false);
                if let Some(w) = weak.upgrade() {
                    w.close()
                }
            }
        });
        d.present();
        glib::Propagation::Stop
    });
    win.present();
    term.grab_focus();
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    // Antes de arrancar GTK. En máquinas sin aceleración evita cargar Mesa dos veces.
    if std::env::var_os("GSK_RENDERER").is_none() {
        std::env::set_var("GSK_RENDERER", "cairo");
        std::env::set_var("TERMY_LOCAL_CAIRO", "1");
    }
    if std::env::var_os("GDK_DEBUG").is_none()
        && std::env::var("GSK_RENDERER").as_deref() == Ok("cairo")
    {
        std::env::set_var("GDK_DEBUG", "gl-disable");
        std::env::set_var("TERMY_LOCAL_GL", "1");
    }
    let root = std::env::current_dir()?.to_string_lossy().to_string();
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or(PathBuf::from(std::env::var_os("HOME").ok_or("HOME")?).join(".local/share"))
        .join("termy");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&data)?;
    let path = data.join("commands.sqlite3");
    let db = Rc::new(Connection::open(&path)?);
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    init(&db)?;
    let tasks = discover(root.as_ref());
    let app = gtk::Application::builder()
        .application_id("es.termy.Native")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(move |a| build(a, &root, db.clone(), tasks.clone()));
    app.run();
    Ok(())
}

"""Prueba de escritorio. Usa una carpeta temporal y un servidor solo en loopback."""

from measure import sample
import http.server
import sys
import tempfile
import threading
import time
from itertools import pairwise
from pathlib import Path
from unittest.mock import Mock, patch

from PIL import Image

from termy import SSH, Gdk, Gtk, Window, activate, load, prefs
from workspace import new_agent


def spin(condition, timeout=6):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        while Gtk.events_pending():
            Gtk.main_iteration_do(False)
        if condition():
            return
        time.sleep(0.025)
    raise RuntimeError(
        "Tiempo agotado al verificar " + str(condition.__code__.co_firstlineno)
    )


def capture(win, path):
    end = time.monotonic() + 0.5
    spin(lambda: time.monotonic() > end)
    gw = win.get_window()
    print("ventana", win.get_size(), "panel", win.split.get_position(), flush=True)
    pix = Gdk.pixbuf_get_from_window(gw, 0, 0, gw.get_width(), gw.get_height())
    pix.savev(str(path), "png", [], [])


class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(b"<title>Llamp OK</title><p>Local</p>")


def check_editors(win):
    def children(node):
        yield node
        if isinstance(node, Gtk.Container):
            for child in node.get_children():
                yield from children(child)

    def find(dialog, name):
        return next(
            w
            for w in children(dialog)
            if w.get_accessible().get_name() == name
            and isinstance(w, (Gtk.Button, Gtk.Entry))
        )

    idx = win.index
    other = win.projects[1 if idx == 0 else 0]
    count = len(other["agents"])

    def customize(dialog):
        find(dialog, "Descripción opcional").set_text("Local demo")
        find(dialog, "Servidor").clicked()
        find(dialog, "Menta").clicked()
        find(dialog, "Nuevo agente").clicked()
        return response

    win.set_mode(False)
    with patch(
        "termy.form", return_value=["Demo", "", "medium", "Review"]
    ), patch.object(Gtk.Dialog, "run", customize):
        response = Gtk.ResponseType.CANCEL
        win.edit_project(project=other)
        assert len(other["agents"]) == count and "subtitle" not in other
        response = Gtk.ResponseType.OK
        win.edit_project(project=other)
    assert win.index == idx and len(other["agents"]) == count + 1
    assert (other["subtitle"], other["color"], other["icon"]) == (
        "Local demo",
        "mint",
        "server",
    )
    win.search.set_text("Local demo")
    win.sidebar()
    assert win.projects[win.first] is other
    win.set_mode(True)

    def devices(dialog):
        if dialog.get_title() == "Editar dispositivo":
            for key, value in [
                ("Nombre", "Test"),
                ("Puerto opcional", "2222"),
                ("Sistema operativo", "Ubuntu"),
                ("Versión", "24.04"),
                ("Alta", "2026-01-02"),
                ("Etiquetas", "demo"),
            ]:
                find(dialog, key).set_text(value)
            find(dialog, "Menta").clicked()
            return Gtk.ResponseType.OK
        find(dialog, "Editar dispositivo").clicked()
        find(dialog, "Conectar a Test").clicked()
        return Gtk.ResponseType.OK

    selected = win.data["selected"]
    with patch("project_ui.aliases", return_value=["lab"]), patch.object(
        Gtk.Dialog, "run", devices
    ), patch.object(win, "run") as run:
        find(win, "SSH").clicked()
        device = win.data["devices"][0]
        run.assert_called_once_with(
            ["/usr/bin/ssh", "-p", "2222", "--", "lab"], "SSH · Test", device=device
        )
        assert device["color"] == "mint" and device["id"] == "alias:lab"
        assert (
            win.index == SSH and win.data["selected"] == selected and not win.count(SSH)
        )
    win.open_device(device, ["/bin/cat"])
    term = win.active()
    spin(lambda: term.pid)
    page = term.get_parent()
    win.update_device(dict(device, name="Demo"))
    assert page.title == "SSH · Demo"
    win.move_device(SSH, page, idx)
    assert win.active() == term and not term.done and win.index == idx
    win.move_device(idx, page, SSH)
    assert win.active() == term and not term.done and win.index == SSH
    with patch.object(win, "warn", return_value=True):
        win.close_tab(win.book, page)
    assert win.index == idx
    print("Editor y SSH OK", flush=True)


def check_quota_rings():
    from widgets import quota_widget

    def compact(windows, summary):
        row = quota_widget("codex-work", (1, windows))
        assert row.get_tooltip_text().splitlines()[0] == "codex-work · " + summary
        (ring,) = row.get_children()
        return ring.get_pixbuf().get_pixels()

    weekly = (10080, 98, 200)
    expired = (300, None, 100)
    assert compact([expired, weekly], "7 días · 98%") == compact(
        [weekly], "7 días · 98%"
    )
    assert compact([weekly, (300, 0, 100)], "5 h · 0%") != compact(
        [weekly], "7 días · 98%"
    )
    compact([(300, 50, 100), weekly], "5 h · 50%")
    compact([expired], "Sin lectura vigente")
    compact([], "Sin lectura vigente")
    full = quota_widget("codex-work", (1, [expired, weekly]), compact=False)
    assert len(full.get_children()) == 4
    assert (
        "5 h · —" in full.get_tooltip_text()
        and "7 días · 98%" in full.get_tooltip_text()
    )


def test(folder):
    prefs()
    check_quota_rings()
    data = load(folder / "data.json")
    data["projects"][0]["name"] = "Llamp"
    data["projects"][0]["agents"] = [new_agent("Demo", "test")]
    while len(data["projects"]) < 2:
        data["projects"].append(
            {
                "name": "Test",
                "group": "Prueba",
                "agents": [new_agent()],
                "path": str(folder),
            }
        )
    for p in data["projects"]:
        p["path"] = str(folder)
    with patch.dict("os.environ", {"XDG_DATA_HOME": str(folder)}):
        win = Window(None, data, lambda _: None)
    try:
        term = win.active()
        spin(lambda: term.pid)
        term.feed_child(b"printf test > check.txt\n")
        spin(lambda: (folder / "check.txt").exists())
        header = win.get_titlebar()
        buttons = header.get_children()[-1].get_children()
        assert [b.get_tooltip_text() for b in buttons] == [
            "Minimizar",
            "Maximizar",
            "Cerrar",
        ]
        positions = [
            w.translate_coordinates(header, 0, 0)[0]
            for w in (win.tools_btn, win.tabs_view, *buttons)
        ]
        assert all(left < right for left, right in pairwise(positions))
        print("Shell y cabecera OK", flush=True)
        sample("shell")
        if len(sys.argv) > 1:
            capture(win, Path(sys.argv[1]) / "desktop.png")
        win.divide()
        second = win.active()
        spin(lambda: second.pid)
        assert second != term
        second.feed_child(b"printf test > other.txt\n")
        spin(lambda: (folder / "other.txt").exists())
        sample("split")
        if len(sys.argv) > 1:
            capture(win, Path(sys.argv[1]) / "columns.png")
        win.select(1)
        win.select(0)
        assert win.count(0) == 2
        win.divide()
        assert win.count(0) == 2 and not win.right
        win.book.set_current_page(0)
        spin(lambda: win.active() == term)
        assert second.pid and term.pid
        win.divide()
        assert win.active() == term and win.count(0) == 2
        win.divide()
        assert win.active() == term and win.count(0) == 2
        with patch("termy.form", return_value=["Sesión de prueba"]):
            win.rename()
        assert win.active().get_parent().title == "Sesión de prueba"
        sample("tabs")
        with patch(
            "connections.issues", return_value=[{"key": "DEMO-1", "title": "Prueba"}]
        ):
            win.library("Jira")
            spin(lambda: len(win.extra.rows.get_children()) == 1)
            sample("jira")
        with (
            patch("connections.notes", return_value=(["demo.md"], True)),
            patch("connections.read_note", return_value="Texto"),
        ):
            win.data["vault"] = str(folder)
            win.library("Obsidian")
            spin(lambda: len(win.extra.rows.get_children()) == 1)
            win.extra.rows.get_children()[0].clicked()
            spin(lambda: len(win.extra.rows.get_children()) == 2)
            assert win.extra.rows.get_children()[-1].get_buffer().get_char_count() == 5
            sample("obsidian")
        win.close_extra()
        win.find()
        entry = win.find_pop.get_child().get_children()[0]
        entry.set_text("printf")
        entry.emit("activate")
        assert term.query == "printf"
        sample("search")
        win.find_pop.popdown()
        with patch("termy.form", return_value=["Demo", "", "medium", "Prueba"]) as fake:
            win.edit_agent()
            assert win.project["agents"][-1]["name"] == "Demo"
            fake.return_value = ["Modificado", "", "high", "Prueba"]
            win.edit_agent(win.project["agents"][-1])
            assert win.project["agents"][-1]["effort"] == "high"
            sample("agent-editor")
        win.agent_menu()
        win.pop.popdown()
        win.agent_menu()
        assert win.profile == "codex-work"
        win.pop.popdown()
        win.tools()
        win.pop.popdown()
        win.select(1)
        win.select(0)
        assert win.active() == term and term.pid
        pid = term.pid
        with patch.object(Gtk.Dialog, "run", return_value=Gtk.ResponseType.CANCEL):
            assert win.request_close() and win.get_visible()
        with patch.object(Gtk.Dialog, "run", return_value=Gtk.ResponseType.ACCEPT):
            assert win.request_close() and not win.get_visible()
        app = Mock()
        app.get_windows.return_value = [win]
        activate(app)
        spin(win.get_visible)
        assert win.active() == term and term.pid == pid and not term.done
        print("Segundo plano OK", flush=True)
        sample("background")
        win.filter_sessions("Activas")
        spin(lambda: win.selector.tick is None and win.selector.position == 2)
        settings = win.get_settings()
        enabled = settings.get_property("gtk-enable-animations")
        try:
            settings.set_property("gtk-enable-animations", False)
            win.filter_sessions("Todas")
            assert win.selector.position == 0 and win.selector.tick is None
        finally:
            settings.set_property("gtk-enable-animations", enabled)
        win.set_mode(False)
        win.search.set_text("Llamp")
        win.sidebar()
        assert win.first is not None
        assert win.new_button.get_visible()
        assert win.tabs.get_children()
        sample("projects")
        assert not win.book.get_show_tabs()
        win.search.set_text("")
        win.resize(1050, 680)
        spin(lambda: win.get_size()[0] < 1150)
        picture = folder / "prueba imagen.png"
        Image.new("RGB", (640, 330), "#247d6b").save(picture)
        win.preview(picture)
        spin(lambda: win.extra.pix is not None)
        win.extra.zoom()
        if len(sys.argv) > 1:
            capture(win, Path(sys.argv[1]) / "compact.png")
        win.show_clip(win.extra.pix)
        spin(lambda: win.extra.pix is not None)
        assert win.extra.path.is_file()
        print("Imagen y pestañas OK", flush=True)
        sample("clipboard-image")
        mock = folder / "codex-work"
        mock.write_text('#!/bin/sh\nprintf "%s\\n" "$@" > args.txt\n')
        mock.chmod(0o700)
        with patch("workspace.HOME", folder):
            (folder / ".local/bin").mkdir(parents=True)
            (folder / ".local/bin/codex-work").symlink_to(mock)
            win.launch(win.project["agents"][0], picture)
            spin(lambda: win.active().done)
            args = (folder / "args.txt").read_text()
            assert "developer_instructions" in args and str(picture) in args
            (folder / ".local/bin/codex-personal").symlink_to(mock)
            win.codex_press(win.codex, Mock(button=3))

            def personal():
                return next(
                    w
                    for w in win.pop.get_child().get_children()
                    if w.get_style_context().has_class("codex-personal")
                )

            personal().clicked()
            spin(lambda: win.active().done and win.pop is None)
            assert win.active().get_parent().account == "codex-personal"
            assert win.profile == "codex-work"
            win.agent_menu()
            personal().clicked()
            assert win.profile == "codex-personal"
            win.pop.popdown()
            win.launch(resume=True)
            spin(lambda: win.active().done)
            assert win.profile == "codex-work"
            assert (folder / "args.txt").read_text().strip() == "resume"
        print("Agente OK", flush=True)
        sample("codex")
        check_editors(win)
        with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
            threading.Thread(target=server.serve_forever, daemon=True).start()
            win.browser()
            win.extra.go(f"http://127.0.0.1:{server.server_port}")
            spin(lambda: win.extra.web.get_title() == "Llamp OK", 12)
            server.shutdown()
        print("Navegador OK", flush=True)
        sample("browser")
    finally:
        with patch.object(Gtk.Dialog, "run", return_value=Gtk.ResponseType.REJECT):
            assert not win.request_close()
        win.destroy()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        test(Path(tmp))

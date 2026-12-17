import re
from pathlib import Path

import gi

from widgets import Gdk, GdkPixbuf, GLib, Gtk, add, box, button, clear, label, scroll
from workspace import address


class Viewer(Gtk.Box):
    def __init__(self, path, attach, close):
        super().__init__(orientation=Gtk.Orientation.VERTICAL)
        self.path = path
        self.pix = None
        self.actual = False
        bar = add(self, box(spacing=4, style="strip", pad=6))
        add(bar, label(path.name, "mono", True), True)
        add(bar, button(None, self.zoom, "zoom-original", "Alternar tamaño real"))
        add(bar, button(None, close, "window-close", "Cerrar visor"))
        self.canvas = Gtk.Image()
        self.frame = add(self, scroll(self.canvas), True)
        self.frame.set_policy(Gtk.PolicyType.AUTOMATIC, Gtk.PolicyType.AUTOMATIC)
        self.frame.connect("size-allocate", self.fit)
        footer = add(self, box(spacing=8, style="viewer-footer", pad=8))
        self.info = add(footer, label("Abriendo imagen…", "muted", True), True)
        self.send = add(
            footer,
            button(
                "Adjuntar a Codex",
                lambda: attach(path),
                "mail-attachment",
                style="accent",
            ),
        )
        self.send.set_sensitive(False)

    def loaded(self, pix):
        if not pix:
            self.info.set_text("No se pudo leer la imagen.")
            return
        self.pix = pix
        self.info.set_text(f"{pix.get_width()} × {pix.get_height()} px")
        self.send.set_sensitive(True)
        self.fit()

    def zoom(self):
        self.actual = not self.actual
        self.fit()

    def fit(self, *_):
        if not self.pix:
            return
        w, h = self.pix.get_width(), self.pix.get_height()
        f = (
            1
            if self.actual
            else min(
                1,
                max(1, self.frame.get_allocated_width() - 12) / w,
                max(1, self.frame.get_allocated_height() - 12) / h,
            )
        )
        size = (max(1, int(w * f)), max(1, int(h * f)))
        if getattr(self, "size", None) != size:
            self.size = size
            self.canvas.set_from_pixbuf(
                self.pix
                if f == 1
                else self.pix.scale_simple(*size, GdkPixbuf.InterpType.BILINEAR)
            )


class Browser(Gtk.Box):
    def __init__(self, close, warn):
        super().__init__(orientation=Gtk.Orientation.VERTICAL)
        gi.require_version("WebKit2", "4.1")
        from gi.repository import WebKit2 as Web

        self.warn = warn
        context = Web.WebContext.new_ephemeral()
        context.connect("download-started", lambda _, d: d.cancel())
        self.web = Web.WebView.new_with_context(context)
        self.web.connect("permission-request", lambda _, req: req.deny() or True)

        def policy(_, decision, kind):
            if kind == Web.PolicyDecisionType.RESPONSE:
                return False
            if kind == Web.PolicyDecisionType.NEW_WINDOW_ACTION:
                decision.ignore()
                return True
            uri = decision.get_navigation_action().get_request().get_uri()
            if not uri.startswith(("http://", "https://", "about:blank")):
                decision.ignore()
                return True
            return False

        self.web.connect("decide-policy", policy)
        bar = add(self, box(spacing=2, style="strip", pad=5))
        for action, glyph, tip in [
            (self.web.go_back, "go-previous", "Atrás"),
            (self.web.go_forward, "go-next", "Adelante"),
            (self.web.reload, "view-refresh", "Recargar"),
        ]:
            add(bar, button(None, action, glyph, tip, "small"))
        self.url = add(
            bar, Gtk.Entry(placeholder_text="localhost:3000 o https://…"), True
        )
        self.url.connect("activate", lambda e: self.go(e.get_text()))
        self.web.connect(
            "notify::uri", lambda w, _: self.url.set_text(w.get_uri() or "")
        )
        add(bar, button(None, close, "window-close", "Cerrar navegador", "small"))
        add(self, self.web, True)
        self.web.set_background_color(Gdk.RGBA(0.07, 0.08, 0.09, 1))

    def go(self, text):
        try:
            self.web.load_uri(address(text))
        except ValueError as ex:
            self.warn(str(ex))


class Library(Gtk.Box):
    """Panel bajo demanda, sin transferir contenidos al terminal."""

    def __init__(self, mode, directory, branch, close, later, folder=""):
        import connections as api

        self.vault = api.VAULT
        self.folder = folder

        super().__init__(orientation=Gtk.Orientation.VERTICAL)
        self.api = api
        self.jira = mode == "Jira"
        self.directory = directory
        self.later = later
        self.serial = 0
        self.connect("destroy", self.invalidate)
        bar = add(self, box(spacing=4, style="strip", pad=8))
        add(bar, label(mode, "project"), True)
        add(bar, button(None, close, "window-close", "Cerrar panel"))
        search = add(self, box(spacing=5, pad=8))
        self.entry = add(
            search,
            Gtk.SearchEntry(
                placeholder_text=(
                    "Clave o título" if self.jira else "Nombre o ruta de nota"
                )
            ),
            True,
        )
        self.entry.connect("activate", self.refresh)
        add(search, button(None, self.refresh, "edit-find", "Buscar"))
        self.toggle = add(
            self,
            Gtk.CheckButton(
                label="Sprint abierto" if self.jira else "Solo el proyecto actual"
            ),
        )
        self.toggle.set_margin_start(10)
        self.toggle.set_active(not self.jira)
        self.toggle.connect("toggled", self.refresh)
        self.message = add(self, label("", "muted"))
        self.message.set_line_wrap(True)
        self.message.set_max_width_chars(32)
        self.message.set_margin_start(12)
        self.message.set_margin_top(7)
        self.message.set_margin_bottom(7)
        self.rows = box(True, 3, pad=7)
        add(self, scroll(self.rows), True)
        if self.jira:
            self.entry.set_text(api.branch_ticket(branch))
        self.refresh()

    def invalidate(self, *_):
        self.serial += 1

    def request(self, fn, done):
        import subprocess

        self.invalidate()
        serial = self.serial
        clear(self.rows)
        self.message.set_text("Consultando…")

        def work():
            try:
                return fn(), None
            except FileNotFoundError:
                return (
                    None,
                    "No se encuentra el lector de Jira o el archivo solicitado.",
                )
            except (OSError, subprocess.SubprocessError):
                return None, "No se pudo completar la lectura. Vuelve a intentarlo."
            except (ValueError, TypeError) as exc:
                return None, str(exc)

        def ready(pair):
            if serial != self.serial:
                return
            result, error = pair
            if error:
                self.message.set_text(error)
            else:
                done(result)
                self.rows.show_all()

        self.later(work, ready)

    def refresh(self, *_):
        text = self.entry.get_text()
        filtered = self.toggle.get_active()
        if self.jira:
            self.request(lambda: self.api.issues(text, filtered), self.tickets)
        else:
            self.request(
                lambda: self.api.notes(
                    self.directory, text, filtered, self.vault, self.folder
                ),
                self.list_notes,
            )

    def link(self, uri):
        try:
            Gtk.show_uri_on_window(
                self.get_toplevel(), uri, Gtk.get_current_event_time()
            )
        except GLib.Error:
            self.message.set_text("No se pudo abrir la aplicación asociada al enlace.")

    def tickets(self, items):
        self.message.set_text(
            f"{len(items)} resultados · Jira"
            if items
            else "No hay tickets con este filtro."
        )
        for item in items:
            key = item["key"]
            link = (
                self.api.URL + "/browse/" + key
                if re.fullmatch(r"https://[A-Za-z0-9.-]+", self.api.URL)
                else item.get("url") or ""
            )
            card = add(self.rows, box(True, 5, style="strip", pad=9))
            row = add(card, box(spacing=4))
            add(
                row,
                button(
                    key,
                    lambda url=link, key=key: (
                        self.link(url)
                        if url
                        else Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).set_text(
                            key, -1
                        )
                    ),
                    "web-browser",
                    "Abrir en Jira" if link else "Copiar clave",
                    "accent small",
                ),
            )
            add(row, label(item.get("status", ""), "mini", True), True)
            add(
                row,
                button(
                    None,
                    lambda url=link or key: Gtk.Clipboard.get(
                        Gdk.SELECTION_CLIPBOARD
                    ).set_text(url, -1),
                    "edit-copy",
                    "Copiar enlace",
                    "small",
                ),
            )
            title = add(card, label(item.get("title", "")))
            title.set_line_wrap(True)
            title.set_max_width_chars(32)
            title.set_selectable(True)
            add(
                card,
                label(
                    " · ".join(
                        filter(None, [item.get("priority"), item.get("person")])
                    ),
                    "muted",
                    True,
                ),
            )

    def list_notes(self, pair):
        paths, scoped = pair
        scope = "Proyecto" if scoped else "Bóveda"
        if not scoped and self.toggle.get_active():
            scope = "Sin carpeta de proyecto · Toda la bóveda"
        self.message.set_text(
            f"{scope} · {len(paths)} notas"
            if paths
            else "No hay notas con este filtro."
        )
        for path in paths:
            w = add(self.rows, button(None, lambda rel=path: self.note(rel), tip=path))
            desc = add(w.get_child(), box(True, 3), True)
            name = Path(path)
            add(desc, label(name.stem, "", True))
            add(desc, label(str(name.parent), "mini", True))

    def note(self, path):
        def show(text):
            self.message.set_text(
                Path(path).stem + (" · Vista parcial" if len(text) > 64000 else "")
            )
            bar = add(self.rows, box(spacing=4))
            add(bar, button("Volver", self.refresh, "go-previous"))
            add(
                bar,
                button(
                    "Abrir en Obsidian",
                    lambda: self.link(self.api.note_url(path, self.vault)),
                    "document-open",
                    style="accent",
                ),
            )
            view = add(
                self.rows,
                Gtk.TextView(
                    editable=False,
                    wrap_mode=Gtk.WrapMode.WORD_CHAR,
                    left_margin=10,
                    right_margin=10,
                    top_margin=10,
                    bottom_margin=10,
                ),
            )
            view.get_buffer().set_text(text[:64000])

        self.request(lambda: self.api.read_note(path, self.vault), show)

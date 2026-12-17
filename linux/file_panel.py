"""Explorador y lectura local. La previsualización no ejecuta el contenido."""

import os
import re
import shlex
import subprocess
from pathlib import Path
from urllib.parse import urlsplit, unquote
from widgets import Gdk, GdkPixbuf, GLib, Gtk, add, box, button, label
from presentation import symbol


def local_files(uris):
    result = []
    for uri in uris or []:
        u = urlsplit(uri)
        path = unquote(u.path)
        if (
            u.scheme != "file"
            or u.netloc not in ("", "localhost")
            or not os.path.isabs(path)
            or re.search(r"[\x00-\x1f\x7f]", path)
        ):
            return []
        result.append(Path(path))
    return result


def paste_files(term, paths):
    line = term.prompt.line() if hasattr(term, "prompt") else None
    if not paths or line is None:
        return False
    term.grab_focus()
    prefix = " " if line and not line.endswith(" ") else ""
    term.paste_text(prefix + " ".join(shlex.quote(str(p)) for p in paths))
    return True


def listing(root, hidden):
    rows = []
    try:
        with os.scandir(root) as files:
            for item in files:
                if (not hidden and item.name.startswith(".")) or item.is_symlink():
                    continue
                folder = item.is_dir(follow_symlinks=False)
                if folder or item.is_file(follow_symlinks=False):
                    rows.append((not folder, item.name))
                if len(rows) >= 5000:
                    break
    except OSError:
        return []
    return sorted(rows, key=lambda x: (x[0], x[1].casefold()))


def read(path, page):
    try:
        pdf = path.suffix.lower() == ".pdf"
        if (
            path.is_symlink()
            or not path.is_file()
            or path.stat().st_size > (32 if pdf else 2) * 1024**2
        ):
            return "Archivo inaccesible o demasiado grande.", 0, []
        if pdf:
            info = subprocess.check_output(
                ["pdfinfo", str(path)],
                env=dict(os.environ, LC_ALL="C"),
                timeout=6,
                stderr=subprocess.DEVNULL,
            )
            count = re.search(rb"^Pages:\s+(\d+)", info, re.M)
            if not count:
                raise ValueError()
            png = subprocess.check_output(
                [
                    "pdftoppm",
                    "-f",
                    str(page),
                    "-l",
                    str(page),
                    "-singlefile",
                    "-scale-to",
                    "1100",
                    "-png",
                    str(path),
                ],
                timeout=12,
                stderr=subprocess.DEVNULL,
            )
            loader = GdkPixbuf.PixbufLoader.new_with_type("png")
            loader.write(png)
            loader.close()
            return loader.get_pixbuf(), int(count[1]), []
        text = path.read_text(encoding="utf-8-sig")
        if "\0" in text:
            raise ValueError()
        tags = []
        if len(text) < 90000 and path.suffix.lower() in (
            ".md",
            ".js",
            ".php",
            ".ini",
            ".sql",
            ".py",
            ".json",
            ".rs",
            ".css",
            ".html",
        ):
            try:
                from pygments.lexers import get_lexer_for_filename
                from pygments.token import (
                    Keyword,
                    String,
                    Comment,
                    Number,
                    Generic,
                    Name,
                )
                from pygments.util import ClassNotFound

                try:
                    lexer = get_lexer_for_filename(path.name)
                except ClassNotFound:
                    return text, 0, []
                for pos, t, s in lexer.get_tokens_unprocessed(text):
                    for kind, color in [
                        (Keyword, "#c4a4ff"),
                        (String, "#88e0bf"),
                        (Comment, "#949aaa"),
                        (Number, "#ffbd79"),
                        (Generic.Heading, "#82baff"),
                        (Name.Function, "#82baff"),
                    ]:
                        if t in kind:
                            tags.append((pos, pos + len(s), color))
                            break
                    if len(tags) >= 3000:
                        break
            except ImportError:
                pass
        return text, 0, tags
    except (OSError, ValueError, GLib.Error, subprocess.SubprocessError):
        return (
            "No se pudo leer el archivo. Usa texto UTF-8 o PDF con poppler-utils.",
            0,
            [],
        )


class Explorer(Gtk.Box):
    def __init__(self, root, win, later):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, spacing=5)
        self.root, self.win, self.later = Path(root), win, later
        self.serial = 0
        tools = add(self, box(spacing=3))
        add(tools, label(self.root.name, "", True), True)
        self.hidden = add(tools, Gtk.CheckButton(label="Ocultos"))
        self.hidden.connect("toggled", lambda *_: self.refresh())
        add(tools, button(None, self.refresh, "view-refresh", "Actualizar"))
        add(tools, button(None, win.image, "document-open", "Abrir archivo"))
        add(tools, button(None, win.close_extra, "window-close", "Cerrar"))
        split = add(self, Gtk.Paned(orientation=Gtk.Orientation.VERTICAL), True)
        top = Gtk.ScrolledWindow()
        split.pack1(top, True, True)
        split.set_position(245)
        self.tree = tree = Gtk.TreeView(headers_visible=False)
        top.add(tree)
        col = Gtk.TreeViewColumn()
        for cell, field, i in [
            (Gtk.CellRendererPixbuf(), "gicon", 0),
            (Gtk.CellRendererText(), "text", 1),
        ]:
            col.pack_start(cell, False)
            col.add_attribute(cell, field, i)
        tree.append_column(col)
        tree.connect("row-expanded", self.expand)
        tree.connect("row-activated", self.activate)
        tree.enable_model_drag_source(
            Gdk.ModifierType.BUTTON1_MASK,
            [Gtk.TargetEntry.new("text/uri-list", 0, 0)],
            Gdk.DragAction.COPY,
        )
        tree.connect("drag-data-get", self.drag)
        bottom = box(True, 4)
        split.pack2(bottom, True, True)
        bar = add(bottom, box())
        self.title = add(bar, label("Doble clic para leer", "", True), True)
        self.prev = add(
            bar,
            button(
                None,
                lambda: self.open(self.file, self.page - 1),
                "go-previous",
                "Anterior",
            ),
        )
        self.next = add(
            bar,
            button(
                None,
                lambda: self.open(self.file, self.page + 1),
                "go-next",
                "Siguiente",
            ),
        )
        self.view = add(bottom, Gtk.ScrolledWindow(), True)
        self.prev.set_sensitive(False)
        self.next.set_sensitive(False)
        self.refresh()

    def refresh(self):
        from gi.repository import Gio

        self.model = Gtk.TreeStore(Gio.Icon, str, object)
        self.tree.set_model(self.model)
        self.populate(None, self.root)

    def populate(self, parent, path):
        model = self.model
        hidden = self.hidden.get_active()

        def show(rows):
            if self.win.extra is not self or self.model != model:
                return
            old = model.iter_children(parent)
            for file, name in rows:
                it = model.append(
                    parent, [symbol("file" if file else "folder"), name, path / name]
                )
                if not file:
                    model.append(it, [None, "…", None])
            if old:
                model.remove(old)

        self.later(lambda: listing(path, hidden), show)

    def expand(self, tree, it, *_):
        child = self.model.iter_children(it)
        if child and self.model[child][2] is None and self.model[child][1] == "…":
            self.model[child][1] = "Cargando…"
            self.populate(it, self.model[it][2])

    def activate(self, tree, row, *_):
        path = self.model[row][2]
        if not path:
            return
        if path.is_dir():
            if tree.row_expanded(row):
                tree.collapse_row(row)
            else:
                tree.expand_row(row, False)
        else:
            self.open(path)

    def drag(self, tree, ctx, data, *_):
        model, it = tree.get_selection().get_selected()
        if it and model[it][2]:
            data.set_uris([model[it][2].as_uri()])

    def open(self, path, page=1):
        if path.suffix.lower() in (".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp"):
            self.win.preview(path)
            return
        self.serial += 1
        serial = self.serial
        self.file, self.page = path, page
        self.title.set_text(path.name + " …")
        self.prev.set_sensitive(False)
        self.next.set_sensitive(False)

        def loaded(result):
            if self.win.extra is not self or serial != self.serial:
                return
            content, total, tags = result
            self.title.set_text(path.name + (f" · {page}/{total}" if total else ""))
            self.prev.set_sensitive(total > 0 and page > 1)
            self.next.set_sensitive(page < total)
            if self.view.get_child():
                self.view.get_child().destroy()
            if total:
                child = Gtk.Image.new_from_pixbuf(content)
            else:
                child = Gtk.TextView(
                    editable=False,
                    monospace=True,
                    left_margin=10,
                    top_margin=8,
                    cursor_visible=False,
                )
                buf = child.get_buffer()
                buf.set_text(content)
                styles = {}
                for start, end, color in tags:
                    if color not in styles:
                        styles[color] = buf.create_tag(None, foreground=color)
                    buf.apply_tag(
                        styles[color],
                        buf.get_iter_at_offset(start),
                        buf.get_iter_at_offset(end),
                    )
            self.view.add(child)
            self.view.show_all()

        self.later(lambda: read(path, page), loaded)

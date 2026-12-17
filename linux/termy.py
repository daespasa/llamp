#!/usr/bin/python3
import os
import re
import sys
import tempfile
import time
import traceback
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from assistant_ui import Palette, Prompt, text_range
from devices import device_key, device_search, device_info
from engine import Engine
from file_panel import Explorer, local_files, paste_files
from panels import Browser, Library, Viewer
from preferences import ACCENTS, Preferences, nickname
from presentation import Selection, fade_in, register_fonts, symbol
from terminal import Terminal
from project_ui import devices_dialog, project_dialog, project_icon
from widgets import (
    ROOT,
    Gdk,
    GdkPixbuf,
    GLib,
    Gtk,
    action,
    add,
    box,
    button,
    clear,
    color,
    context_menu,
    form,
    icon,
    label,
    quota_widget,
    scroll,
    separator,
    styled,
)
from workspace import (
    DEFAULT,
    account_name,
    PROFILES,
    command,
    git_info,
    load,
    new_agent,
    quota,
    save,
)

SSH = "devices"
POOL = ThreadPoolExecutor(max_workers=4)


def later(fn, then):
    def completed(job):
        try:
            result = job.result()
        except (OSError, ValueError, GLib.Error):
            traceback.print_exc()
            return
        GLib.idle_add(lambda: (then(result), False)[1])

    POOL.submit(fn).add_done_callback(completed)


def prefs():
    register_fonts()
    Gtk.Settings.get_default().set_property("gtk-application-prefer-dark-theme", True)
    css = Gtk.CssProvider()
    css.load_from_path(str(ROOT / "style.css"))
    Gtk.StyleContext.add_provider_for_screen(
        Gdk.Screen.get_default(), css, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
    )


SHELL = ["/bin/bash", "--rcfile", str(ROOT / "shell.rc"), "-i"]


class Window(Gtk.ApplicationWindow):
    def __init__(self, app, data, save_fn=save, startup=None):
        self.startup = startup
        super().__init__(application=app, title="Llamp")
        self.data = data
        self.engine = Engine()
        self.palette = Palette(self)
        self.save = lambda: save_fn(data)
        self.projects = data["projects"]
        self.ssh_space = dict(
            name="Dispositivos SSH",
            group="Local",
            icon="server",
            path=str(Path.home()),
            agents=data.setdefault("ssh_agents", []),
        )
        self.dragging_ssh = False
        self.index = -1
        self.pages = {}
        self.right = {}
        self.focused = {}
        self.session_mode = True
        self.filter = "Todas"
        self.last_rows = None
        self.branch_name = ""
        self.paths = {}
        self.locations = {}
        self.extra = None
        self.serial = 0
        self.clips = tempfile.TemporaryDirectory(prefix="termy-")
        self.set_icon(
            GdkPixbuf.Pixbuf.new_from_file_at_scale(
                str(ROOT / "llamp.svg"), 96, 96, True
            )
        )
        self.set_default_size(1420, 890)
        self.set_size_request(980, 610)
        self.connect("delete-event", self.request_close)
        self.connect("key-press-event", self.keys)
        # Una única franja de pestañas hace también de barra de título.
        header = box(style="title-strip")
        self.set_titlebar(header)
        navigation = add(header, box(style="navigation"))
        navigation.set_size_request(264, -1)
        add(
            navigation,
            button(
                None, self.toggle_side, "sidebar-show", "Barra lateral · Ctrl+B", "flat"
            ),
        )
        tools = add(navigation, box(spacing=1, style="rail"))
        add(
            tools,
            button(
                None, self.shell, "list-add", "Nueva terminal · Ctrl+Mayús+T", "flat"
            ),
        )
        add(
            tools,
            button(
                None,
                self.divide,
                "view-dual",
                "Dividir o reunir · Ctrl+Mayús+D",
                "flat",
            ),
        )
        add(
            tools,
            button(
                None, self.browser, "web-browser", "Navegador · Ctrl+Mayús+B", "flat"
            ),
        )
        add(tools, button(None, self.files, "tree", "Archivos · Ctrl+Mayús+L", "flat"))
        self.palette_btn = add(
            tools,
            button(
                None,
                self.palette.open,
                "command",
                "Paleta de comandos · Ctrl+P",
                "flat",
            ),
        )
        self.tools_btn = add(
            tools,
            button(None, self.tools, "view-more-horizontal", "Más acciones", "flat"),
        )
        self.tabs_view = add(header, Gtk.ScrolledWindow(), True)
        self.tabs_view.set_policy(Gtk.PolicyType.EXTERNAL, Gtk.PolicyType.NEVER)
        self.tabs_view.set_propagate_natural_width(False)
        self.tabs = box(style="tabs")
        self.tabs.set_halign(Gtk.Align.START)
        self.tabs_view.add(self.tabs)
        self.tabs.set_homogeneous(True)
        self.tabs_view.connect("scroll-event", self.scroll_tabs)
        self.tabs_view.add_events(Gdk.EventMask.BUTTON_PRESS_MASK)
        self.tabs_view.connect("button-press-event", self.drag_header)
        self.tab_key = None
        controls = add(header, box(style="window-controls"))
        for fn, glyph, tip in [
            (self.iconify, "minimize", "Minimizar"),
            (self.maximize_toggle, "maximize", "Maximizar"),
            (self.close, "close", "Cerrar"),
        ]:
            control = add(
                controls, button(None, fn, "caption-" + glyph, tip, "caption " + glyph)
            )
            image = control.get_child().get_children()[0]
            image.set_pixel_size(16)
            control.get_child().set_halign(Gtk.Align.CENTER)
            if glyph == "maximize":
                self.connect("notify::is-maximized", self.sync_maximize, control, image)
        self.usage = box(spacing=6)
        self.usage_state = None
        self.reading = False
        self.profile = data.get("default_account", DEFAULT)
        if self.profile not in PROFILES:
            self.profile = DEFAULT
        root = box()
        self.add(root)
        self.side = add(root, box(True, spacing=7, style="sidebar", pad=8))
        self.side.set_size_request(264, -1)
        self.side.connect(
            "notify::visible",
            lambda w, _: navigation.set_size_request(
                264 if w.get_visible() else -1, -1
            ),
        )
        controls = add(self.side, box(spacing=5))
        self.new_button = add(
            controls,
            button(
                "Nueva sesión",
                self.agent_menu,
                "document-new",
                "Elegir agente, cuenta o terminal",
                "new-session",
            ),
            True,
        )
        self.account_hint = add(self.new_button.get_child(), label("Alt N", "mini"))
        add(
            controls,
            button(
                None, self.add_project, "folder-new", "Añadir proyecto", "small raised"
            ),
        )
        self.search = add(self.side, Gtk.SearchEntry())
        self.search.set_icon_from_gicon(
            Gtk.EntryIconPosition.PRIMARY, symbol("edit-find")
        )
        self.search.connect("search-changed", lambda *_: self.sidebar())
        self.search.connect("activate", self.search_enter)
        self.filters = box(style="filters")
        self.selector = add(self.side, Selection(self.filters))
        self.selector.set_no_show_all(True)
        self.tree = box(True, 1)
        self.tree_stack = add(self.side, Gtk.Stack(), True)
        self.tree_stack.add_named(scroll(self.tree), "tree")
        self.drop_rows = box(True, 2)
        self.drop_view = scroll(self.drop_rows)
        self.tree_stack.add_named(self.drop_view, "destinations")
        shortcuts = add(self.side, box(spacing=1, style="shortcuts"))
        self.codex = add(
            shortcuts, button(None, self.launch, self.profile, style="shortcut")
        )
        self.choose_account(self.profile)
        self.codex.connect("button-press-event", self.codex_press)
        self.codex.connect("popup-menu", lambda *_: self.codex_press(self.codex, None))
        for handler, glyph, tip, style in [
            (
                lambda: self.launch(resume=True),
                "document-open-recent",
                "Retomar Codex",
                "",
            ),
            (lambda: self.library("Jira"), "issue", "Jira · Ctrl+Mayús+J", "jira"),
            (
                lambda: self.library("Obsidian"),
                "accessories-text-editor",
                "Obsidian · Ctrl+Mayús+N",
                "vault",
            ),
            (self.image, "image-x-generic", "Abrir archivo · Ctrl+Mayús+O", ""),
        ]:
            add(shortcuts, button(None, handler, glyph, tip, "shortcut " + style))
        add(shortcuts, box(), True)
        add(shortcuts, self.usage)
        links = add(self.side, box(spacing=4))
        self.mode_button = add(
            links,
            button(
                None, lambda: self.set_mode(not self.session_mode), style="mode-link"
            ),
        )
        links.set_child_packing(self.mode_button, True, True, 0, Gtk.PackType.START)
        add(
            links,
            button("SSH", self.devices, "server", "Dispositivos SSH", "mode-link"),
        )
        mode_row = self.mode_button.get_child()
        add(mode_row, icon("folder"))
        self.mode_label = add(mode_row, label("Proyectos"), True)
        self.mode_count = add(mode_row, label("", "mini count"))
        add(mode_row, icon("menu"))
        self.user_button = add(
            self.side,
            button(
                None,
                self.preferences,
                "profile",
                "Perfil y preferencias · Ctrl+,",
                "user-link",
            ),
        )
        user = self.user_button.get_child()
        self.user_label = add(user, label(nickname(data), "", True), True)
        add(user, label("Preferencias", "mini"))
        add(user, icon("settings"))
        self.split = add(root, Gtk.Paned(orientation=Gtk.Orientation.HORIZONTAL), True)
        self.holder = box(True)
        self.split.pack1(self.holder, resize=True, shrink=True)
        self.drag_dest_set(Gtk.DestDefaults.ALL, [], Gdk.DragAction.COPY)
        self.drag_dest_add_uri_targets()
        self.connect("drag-data-received", self.drop)
        selected = data["selected"]
        if data.get("restore"):
            for i, project in enumerate(self.projects):
                if (
                    i != selected
                    and project["path"] in data.get("open_projects", [])
                    and Path(project["path"]).is_dir()
                ):
                    self.select(i)
        self.select(selected)
        self.update_usage()
        self.timer = GLib.timeout_add_seconds(45, self.update_usage)
        self.tick = GLib.timeout_add_seconds(5, self.refresh_sessions)
        self.show_all()
        if self.active():
            self.active().grab_focus()

    def update_usage(self):
        if self.reading:
            return True
        self.reading = True

        def draw(items):
            self.reading = False
            if items == self.usage_state:
                return
            self.usage_state = items
            clear(self.usage)
            for name, sample in items:
                ring = add(
                    self.usage, button(None, self.agent_menu, style="ring-button")
                )
                details = quota_widget(name, sample)
                ring.set_tooltip_text(details.get_tooltip_text())
                ring.get_accessible().set_name("Cuota " + name)
                add(ring.get_child(), details)
            self.usage.show_all()
            fade_in(self.usage)

        later(lambda: [(name, quota(path)) for name, path in PROFILES.items()], draw)
        return True

    def warn(self, text, question=False, parent=None):
        d = Gtk.MessageDialog(
            transient_for=parent or self,
            modal=True,
            text=text,
            message_type=Gtk.MessageType.QUESTION if question else Gtk.MessageType.INFO,
            buttons=Gtk.ButtonsType.YES_NO if question else Gtk.ButtonsType.OK,
        )
        ok = d.run() == Gtk.ResponseType.YES
        d.destroy()
        return ok

    def sidebar(self):
        if self.dragging_ssh:
            return
        clear(self.tree)
        self.first = None
        self.first_session = None
        self.search.set_placeholder_text(
            "Buscar sesiones" if self.session_mode else "Buscar proyectos"
        )
        self.mode_label.set_text("Proyectos" if self.session_mode else "Sesiones")
        self.mode_count.set_text(
            str(
                len(self.projects)
                if self.session_mode
                else sum(self.count(i) for i in self.pages)
            )
        )
        self.selector.set_visible(self.session_mode)
        if self.session_mode:
            self.render_sessions()
            return
        add(
            self.tree,
            button("Importar proyectos Git", self.import_git, "git", style="item"),
        )
        query = self.search.get_text().strip().casefold()
        groups = {}
        for i, p in enumerate(self.projects):
            if (
                query
                in (
                    p["name"]
                    + " "
                    + p["group"]
                    + " "
                    + Path(p["path"]).name
                    + " "
                    + p.get("subtitle", "")
                ).casefold()
            ):
                groups.setdefault(p["group"], []).append(i)
        favorites = self.data["favorites"]
        sections = (
            [("Favoritos", favorites)] if favorites and not query else []
        ) + list(groups.items())
        for group, items in sections:
            closed = group in self.data["collapsed"] and not query
            heading = button(
                group,
                lambda g=group: self.fold(g),
                "pan-end" if closed else "pan-down",
                style="group",
            )
            add(heading.get_child(), label(str(len(items)), "mini"))
            add(self.tree, heading)
            if closed:
                continue
            for i in items:
                if self.first is None:
                    self.first = i
                p = self.projects[i]
                w = button(
                    None,
                    lambda n=i: self.pick(n),
                    tip="\n".join(
                        filter(
                            None,
                            [p.get("subtitle"), p["path"], "Clic derecho para editar"],
                        )
                    ),
                    style="item" + (" current" if i == self.index else ""),
                )
                row = w.get_child()
                w.get_accessible().set_name(p["name"])
                w.connect("button-press-event", self.project_options, p)
                w.connect(
                    "popup-menu",
                    lambda anchor, proj=p: self.project_options(anchor, None, proj),
                )
                add(row, project_icon(p))
                titles = add(row, box(True, 2), True)
                add(titles, label(p["name"], clip=True))
                if p.get("subtitle"):
                    add(titles, label(p["subtitle"], "subtitle", True))
                if group == "Favoritos":
                    add(row, icon("starred"))
                if i in self.pages and self.count(i):
                    add(row, label(str(self.count(i)), "accent"))
                add(self.tree, w)
        if not sections:
            add(self.tree, label("Sin coincidencias", "muted"))
        self.tree.show_all()

    def pick(self, index):
        self.session_mode = True
        self.filter = "Todas"
        self.search.set_text("")
        self.select(index)

    def sync_maximize(self, _, prop, control, image):
        restore = self.is_maximized()
        tip = "Restaurar" if restore else "Maximizar"
        image.set_from_gicon(
            symbol("caption-restore" if restore else "caption-maximize"),
            Gtk.IconSize.MENU,
        )
        control.set_tooltip_text(tip)
        control.get_accessible().set_name(tip)

    def maximize_toggle(self):
        if self.is_maximized():
            self.unmaximize()
        else:
            self.maximize()

    def tools(self):
        pop = Gtk.Popover.new(self.tools_btn)
        menu = box(True, 2, pad=8)
        pop.add(menu)
        add(menu, label(self.project["name"], "section"))

        def invoke(fn):
            pop.popdown()
            fn()

        for entry in [
            (self.branch_name or "Worktrees", "branch", self.worktrees, ""),
            (
                (
                    "Quitar de favoritos"
                    if self.index in self.data["favorites"]
                    else "Fijar proyecto"
                ),
                "starred",
                self.favorite,
                "",
            ),
            ("Editar proyecto", "settings", self.edit_project, ""),
            ("Importar proyectos Git", "git", self.import_git, ""),
            ("Herramientas y cuentas", "settings", self.integrations, ""),
            ("Conectar Obsidian", "accessories-text-editor", self.choose_vault, ""),
            None,
            (
                "Estado Git",
                "git",
                lambda: self.run(["/usr/bin/git", "status", "-sb"], "Estado Git"),
                "",
            ),
            (
                "Cerebro",
                "accessories-dictionary",
                lambda: self.run(
                    [str(Path.home() / ".local/bin/cerebro"), "context"], "Cerebro"
                ),
                "",
            ),
            None,
            (
                "Imagen del portapapeles",
                "edit-paste",
                self.clipboard_image,
                "Ctrl Alt V",
            ),
            ("Buscar en terminal", "edit-find", self.find, "Ctrl ⇧ F"),
            ("Renombrar sesión", "document-edit", self.rename, "F2"),
            ("Atajos", "keyboard", self.help, "F1"),
        ]:
            if not entry:
                separator(menu)
                continue
            title, glyph, fn, hint = entry
            if self.index == SSH and (
                glyph in ("git", "branch", "starred", "settings")
            ):
                continue
            add(menu, action(title, lambda f=fn: invoke(f), glyph, hint))
        self.show_menu(pop)

    def show_menu(self, pop):
        def release(menu):
            if self.pop is menu:
                self.pop = None
            GLib.idle_add(menu.destroy)

        self.pop = pop
        pop.connect("hide", release)
        pop.show_all()
        pop.popup()

    def choose_vault(self):
        import connections, integrations

        selected = integrations.choose(self, "Conectar bóveda de Obsidian")
        if selected:
            self.data["vault"] = selected[0]
            connections.VAULT = Path(selected[0])
            self.save()
            return True

    def import_git(self):
        import integrations

        integrations.import_projects(self)

    def integrations(self):
        import integrations

        integrations.tools(self)

    def library(self, mode):
        import connections

        if mode == "Obsidian":
            if self.data.get("vault"):
                connections.VAULT = Path(self.data["vault"])
            if not connections.VAULT or not connections.VAULT.is_dir():
                if not self.choose_vault():
                    return
        self.panel(
            Library(
                mode,
                self.project["path"],
                (
                    self.branch_name
                    if self.project["group"].startswith(
                        connections.settings.get("group", "")
                    )
                    else ""
                ),
                self.close_extra,
                later,
                self.project.get("notesFolder",""),
            )
        )
        self.extra.entry.grab_focus()

    def set_mode(self, sessions):
        self.session_mode = sessions
        self.search.set_text("")
        self.sidebar()
        fade_in(self.tree)

    def search_enter(self, *_):
        if self.first_session:
            self.go_session(*self.first_session)
        elif self.first is not None:
            self.pick(self.first)

    def count(self, i):
        return sum(b.get_n_pages() for b in (self.pages.get(i), self.right.get(i)) if b)

    def session_rows(self):
        for i, book in self.pages.items():
            for b in (book, self.right.get(i)):
                if not b:
                    continue
                for page in b.get_children():
                    elapsed = int(time.monotonic() - page.last_change)
                    state = (
                        "Fin"
                        if page.term.done
                        else ("Activa" if elapsed < 5 else "En espera")
                    )
                    age = (
                        "ahora"
                        if elapsed < 5
                        else ("< 1m" if elapsed < 60 else f"{elapsed // 60}m")
                    )
                    yield i, b, page, state, age

    def refresh_sessions(self):
        if (
            self.session_mode
            and self.side.get_visible()
            and self.last_rows != list(self.session_rows())
        ):
            self.sidebar()
        return True

    def filter_sessions(self, name):
        self.filter = name
        self.sidebar()

    def render_sessions(self):
        rows = self.last_rows = list(self.session_rows())
        for index, (title, state) in enumerate(
            [("Todas", None), ("Espera", "En espera"), ("Activas", "Activa")]
        ):
            total = sum(1 for r in rows if not state or r[3] == state)
            if index >= len(self.filters.get_children()):
                w = add(
                    self.filters,
                    button(
                        None,
                        lambda t=title: self.filter_sessions(t),
                        tip=title,
                        style="mini small",
                    ),
                    True,
                )
                w.get_child().set_halign(Gtk.Align.CENTER)
                add(w.get_child(), label(title))
                w.total = add(w.get_child(), label("", "count"))
                w.show_all()
            w = self.filters.get_children()[index]
            w.total.set_text(str(total))
            ctx = w.get_style_context()
            if self.filter == title:
                ctx.add_class("selected")
                self.selector.choose(index)
            else:
                ctx.remove_class("selected")
        query = self.search.get_text().strip().casefold()
        last = None
        for i, book, page, state, age in rows:
            scope = self.ssh_space if i == SSH else self.projects[i]
            name = scope["name"]
            if (
                self.filter == "Espera"
                and state != "En espera"
                or self.filter == "Activas"
                and state != "Activa"
            ):
                continue
            if query not in (name + " " + page.title).casefold() and not (
                page.device and query in device_search(page.device)
            ):
                continue
            if last != i:
                heading = add(self.tree, label(name, "section", True))
                heading.set_tooltip_text(scope["name"] if i == SSH else scope["path"])
                last = i
            if self.first_session is None:
                self.first_session = (i, book, page)
            chosen = (
                i == self.index
                and book == self.book
                and book.get_current_page() == book.page_num(page)
            )
            w = add(
                self.tree,
                button(
                    None,
                    lambda i=i, b=book, p=page: self.go_session(i, b, p),
                    tip=self.session_tip(page),
                    style="session" + (" current" if chosen else ""),
                ),
            )
            self.draggable(w, i, page)
            w.connect("button-press-event", self.session_press, i, book, page)
            row = w.get_child()
            sigil = add(row, self.session_icon(page))
            styled(sigil, "live" if state == "Activa" else "idle")
            details = add(row, box(True, 3), True)
            add(details, label(page.title, "", True))
            add(
                details,
                label(
                    page.notice or state,
                    "mini" + (" accent" if state == "Activa" else ""),
                    True,
                ),
            )
            add(row, label(age, "mini"))
        if last is None:
            add(self.tree, label("No hay sesiones con este filtro", "muted"))
        self.tree.show_all()

    def session_tip(self, page):
        if not page.device:
            return page.term.path
        return "\n".join(
            filter(
                None,
                [
                    page.ssh_endpoint,
                    device_info(page.device),
                    "Arrastra para mover la sesión",
                ],
            )
        )

    def open_device(self, device, args):
        self.filter = "Todas"
        self.search.set_text("")
        self.session_mode = True
        self.select(SSH)
        self.run(
            args,
            ("SFTP · " if args[0].endswith("sftp") else "SSH · ") + device["name"],
            device=device,
        )

    def update_device(self, device):
        for _, _, page, *_ in self.session_rows():
            if page.device and device_key(page.device) == device_key(device):
                if page.title == "SSH · " + page.device["name"]:
                    page.title = "SSH · " + device["name"]
                page.device = {"icon": "server", **device}
        self.tab_key = None
        self.render_tabs()
        self.sidebar()

    def session_icon(self, page):
        if page.notice:
            return icon("bell", "#ffbc71")
        return (
            project_icon(page.device)
            if page.device
            else icon(page.account or "utilities-terminal")
        )

    def destinations(self, source):
        if source != SSH:
            yield SSH, "Dispositivos SSH", self.ssh_space
        for i, p in enumerate(self.projects):
            if i != source:
                yield i, p["group"] + " · " + p["name"], p

    def choose_destination(self, source, page):
        choices = list(self.destinations(source))
        labels = [str(n + 1) + "  " + title for n, (_, title, _) in enumerate(choices)]
        result = form(
            self, "Mover sesión SSH", [("Destino", labels[0], labels)], "Mover"
        )
        if result:
            self.move_device(source, page, choices[labels.index(result[0])][0])

    def move_device(self, source, page, dest):
        book = page.get_parent()
        if (
            not page.device
            or source == dest
            or not book
            or book not in (self.pages.get(source), self.right.get(source))
        ):
            return
        if source != self.index:
            self.go_session(source, book, page)
        if dest not in self.pages:
            self.pages[dest] = self.make_book()
        target = self.pages[dest]
        self.move_page(book, target, page)
        if not book.get_n_pages() and source in self.right:
            self.divide()
        self.focused[dest] = target
        target.set_current_page(target.page_num(page))
        self.filter = "Todas"
        self.search.set_text("")
        self.session_mode = True
        self.go_session(dest, target, page)

    def draggable(self, widget, source, page):
        if not page.device:
            return
        targets = [
            Gtk.TargetEntry.new(
                "application/x-termy-ssh-session", Gtk.TargetFlags.SAME_APP, 0
            )
        ]
        widget.drag_source_set(
            Gdk.ModifierType.BUTTON1_MASK, targets, Gdk.DragAction.MOVE
        )
        widget.connect(
            "drag-data-get", lambda w, c, d, i, t: d.set(d.get_target(), 8, b"ssh")
        )

        def receive(w, context, x, y, data, info, stamp, dest):
            valid = (
                Gtk.drag_get_source_widget(context) == widget
                and data.get_data() == b"ssh"
            )
            Gtk.drag_finish(context, valid, False, stamp)
            if valid:
                GLib.idle_add(self.move_device, source, page, dest)

        def begin(w, context):
            self.dragging_ssh = True
            self.side.show()
            clear(self.drop_rows)
            add(self.drop_rows, label("Mover sesión a…", "section"))
            for dest, title, p in self.destinations(source):
                row = add(
                    self.drop_rows, button(None, lambda: None, tip=title, style="item")
                )
                add(row.get_child(), project_icon(p))
                col = add(row.get_child(), box(True, 2), True)
                add(col, label(p["name"], clip=True))
                if dest != SSH:
                    add(col, label(p["group"], "subtitle", True))
                row.drag_dest_set(Gtk.DestDefaults.ALL, targets, Gdk.DragAction.MOVE)
                row.connect("drag-data-received", receive, dest)
            self.drop_rows.show_all()
            self.tree_stack.set_visible_child_name("destinations")
            self.drop_view.get_vadjustment().set_value(0)

        def end(*_):
            self.dragging_ssh = False
            self.tree_stack.set_visible_child_name("tree")
            clear(self.drop_rows)

        widget.connect("drag-begin", begin)
        widget.connect("drag-end", end)

    def go_session(self, i, book, page):
        if i != self.index:
            self.select(i)
        book.set_current_page(book.page_num(page))
        self.focus_page(book, page)
        page.term.grab_focus()

    def render_tabs(self):
        pages = [
            page
            for book in (self.pages.get(self.index), self.right.get(self.index))
            if book
            for page in book.get_children()
        ]
        selected = self.active()
        key = (
            self.index,
            selected,
            tuple((p, p.title, p.notice, p.term.done, p.get_parent()) for p in pages),
        )
        if self.tab_key == key:
            return
        self.tab_key = key
        clear(self.tabs)
        for page in pages:
            active = page.term is selected
            holder = add(self.tabs, box(style="tab active" if active else "tab"), True)
            holder.set_size_request(192, -1)
            w = add(
                holder,
                button(
                    None,
                    lambda p=page: self.go_session(self.index, p.get_parent(), p),
                    tip=page.title
                    + " · "
                    + self.session_tip(page)
                    + "\nClic central para cerrar",
                    style="tab-button",
                ),
                True,
            )
            row = w.get_child()
            add(row, self.session_icon(page))
            add(
                row,
                label(
                    page.title + (" · fin" if page.term.done else ""), "tab-name", True
                ),
                True,
            )
            self.draggable(w, self.index, page)
            w.connect("button-press-event", self.tab_press, page)
            if active:
                add(
                    holder,
                    button(
                        None,
                        lambda p=page: self.close_tab(p.get_parent(), p),
                        "window-close",
                        "Cerrar pestaña",
                        "tab-close",
                    ),
                )
        self.tabs.show_all()
        if selected:

            def reveal():
                if key == self.tab_key:
                    adj = self.tabs_view.get_hadjustment()
                    pos = next(i for i, p in enumerate(pages) if p.term == selected)
                    adj.clamp_page(pos * 192, (pos + 1) * 192)
                return False

            GLib.idle_add(reveal)

    def drag_header(self, _, event):
        if event.button != 1 or isinstance(Gtk.get_event_widget(event), Gtk.Button):
            return False
        if event.type == Gdk.EventType.DOUBLE_BUTTON_PRESS:
            self.maximize_toggle()
        elif event.type == Gdk.EventType.BUTTON_PRESS:
            self.begin_move_drag(1, int(event.x_root), int(event.y_root), event.time)
        return True

    def scroll_tabs(self, _, event):
        adj = self.tabs_view.get_hadjustment()
        if event.direction == Gdk.ScrollDirection.SMOOTH:
            _, dx, dy = event.get_scroll_deltas()
            adj.set_value(adj.get_value() + 50 * (dx + dy))
        else:
            adj.set_value(
                adj.get_value()
                + (
                    120
                    if event.direction
                    in (Gdk.ScrollDirection.DOWN, Gdk.ScrollDirection.RIGHT)
                    else -120
                )
            )
        return True

    def session_press(self, anchor, event, index, book, page):
        if event.button != 3:
            return False

        def invoke(fn):
            self.go_session(index, book, page)
            fn()

        context_menu(
            anchor,
            event,
            [
                (
                    "Abrir sesión",
                    "utilities-terminal",
                    "",
                    lambda: self.go_session(index, book, page),
                ),
                ("Renombrar", "document-edit", "F2", lambda: invoke(self.rename)),
                *(
                    [
                        (
                            "Mover sesión a…",
                            "folder",
                            "",
                            lambda: self.choose_destination(index, page),
                        )
                    ]
                    if page.device
                    else []
                ),
                (
                    "Reunir" if index in self.right else "Dividir",
                    "view-dual",
                    "Ctrl ⇧ D",
                    lambda: invoke(self.divide),
                ),
                None,
                (
                    "Copiar ruta",
                    "copy-path",
                    "",
                    lambda: Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).set_text(
                        page.term.path, -1
                    ),
                ),
                (
                    "Cerrar sesión",
                    "window-close",
                    "Ctrl ⇧ W",
                    lambda: invoke(lambda: self.close_tab(book, page)),
                ),
            ],
        )
        return True

    def tab_press(self, anchor, event, page):
        if event.button == 3:
            return self.session_press(
                anchor, event, self.index, page.get_parent(), page
            )
        if event.button == 2:
            self.close_tab(page.get_parent(), page)
            return True
        return False

    def make_book(self):
        book = Gtk.Notebook(show_border=False, show_tabs=False)
        book.connect_after("switch-page", self.switched)
        return book

    def focus_page(self, book, page):
        if not book or book not in (
            self.pages.get(self.index),
            self.right.get(self.index),
        ):
            return
        page.notice = ""
        self.book = self.focused[self.index] = book
        self.render_tabs()
        if self.session_mode:
            self.sidebar()

    def move_page(self, source, target, page):
        source.remove_page(source.page_num(page))
        target.append_page(page, None)

    def divide(self):
        i = self.index
        left = self.pages[i]
        if not left.get_n_pages() and i not in self.right:
            self.shell()
            if not left.get_n_pages():
                return
        if i in self.right:
            other = self.right.pop(i)
            selected = self.active()
            for page in list(other.get_children()):
                self.move_page(other, left, page)
            self.columns.remove(other)
            self.book = self.focused[i] = left
            if selected:
                left.set_current_page(left.page_num(selected.get_parent()))
            if self.active():
                self.active().grab_focus()
        else:
            right = self.right[i] = self.make_book()
            self.columns.pack2(right, True, True)
            self.columns.set_position(self.holder.get_allocated_width() // 2)
            right.show_all()
            if left.get_n_pages() > 1:
                self.move_page(left, right, left.get_nth_page(left.get_current_page()))
                page = right.get_nth_page(0)
                self.focus_page(right, page)
                page.term.grab_focus()
            else:
                self.book = right
                self.shell()
        self.sidebar()

    def rename(self):
        page = self.book.get_nth_page(self.book.get_current_page())
        if not page:
            return
        result = form(self, "Nombre de sesión", [("Nombre", page.title, None)])
        if result and result[0]:
            page.title = result[0][:80]
            self.focus_page(self.book, page)

    def toggle_side(self):
        self.side.set_visible(not self.side.get_visible())
        if self.side.get_visible():
            fade_in(self.side)
        self.sidebar()

    def fold(self, group):
        collapsed = self.data["collapsed"]
        if group in collapsed:
            collapsed.remove(group)
        else:
            collapsed.append(group)
        self.save()
        self.sidebar()

    def favorite(self):
        if self.index == SSH:
            return
        fav = self.data["favorites"]
        if self.index in fav:
            fav.remove(self.index)
        else:
            fav.append(self.index)
        self.save()
        self.refresh_title()
        self.sidebar()

    def refresh_title(self):
        self.new_button.set_tooltip_text(self.project["name"] + " · " + self.path)
        self.branch_name = ""
        self.serial += 1
        serial = self.serial
        if self.index == SSH:
            self.tools_btn.set_tooltip_text(
                "Dispositivos SSH · Las herramientas se ejecutan localmente"
            )
            self.new_button.set_tooltip_text("Nueva sesión local · " + self.path)
            return

        def ready(info):
            if serial == self.serial:
                name, paths = info
                self.branch_name = name
                self.locations[self.index] = paths
                self.tools_btn.set_tooltip_text(
                    self.project["name"] + " · " + name + "\n" + self.path
                )

        later(lambda path=self.path: git_info(path), ready)

    def select(self, i):
        if self.index != i:
            self.close_extra()
        self.index = i
        self.project = self.ssh_space if i == SSH else self.projects[i]
        self.path = self.paths.setdefault(i, self.project["path"])
        if i != SSH:
            self.data["selected"] = i
            self.save()
        self.refresh_title()
        if hasattr(self, "columns"):
            clear(self.columns)
        clear(self.holder)
        if i not in self.pages:
            self.pages[i] = self.make_book()
        self.book = self.focused.get(i, self.pages[i])
        self.columns = add(
            self.holder, Gtk.Paned(orientation=Gtk.Orientation.HORIZONTAL), True
        )
        self.columns.pack1(self.pages[i], True, True)
        if i in self.right:
            self.columns.pack2(self.right[i], True, True)
            self.columns.set_position(max(200, self.holder.get_allocated_width() // 2))
        self.holder.show_all()
        self.render_tabs()
        if i != SSH and not self.book.get_n_pages():
            self.shell()
        self.sidebar()
        if self.active():
            self.active().grab_focus()
            self.switched(self.book, self.active().get_parent(), 0)

    def worktrees(self):
        paths = self.locations.get(self.index, [self.path])
        if len(paths) == 1:
            self.refresh_title()
            self.warn("Solo se ha encontrado este directorio.\n" + self.path)
            return
        options = form(
            self,
            "Directorio para nuevas pestañas",
            [("Worktree de Git", self.path, paths)],
            "Abrir terminal",
        )
        if options and options[0] != self.path:
            self.path = self.paths[self.index] = options[0]
            self.refresh_title()
            self.shell()

    def folder(self, title, mode):
        chooser = Gtk.FileChooserNative.new(title, self, mode, "Abrir", "Cancelar")
        if Path(self.path).is_dir():
            chooser.set_current_folder(self.path)
        path = (
            chooser.get_filename() if chooser.run() == Gtk.ResponseType.ACCEPT else None
        )
        chooser.destroy()
        return path

    def add_project(self):
        path = self.folder("Añadir carpeta", Gtk.FileChooserAction.SELECT_FOLDER)
        if not path:
            return
        for i, p in enumerate(self.projects):
            if p["path"] == path:
                self.search.set_text("")
                self.pick(i)
                return
        self.edit_project(path)

    def devices(self):
        devices_dialog(self)

    def project_options(self, anchor, event, project):
        if event and event.button != 3:
            return False
        context_menu(
            anchor,
            event,
            [
                (
                    "Editar proyecto y agentes",
                    "document-edit",
                    "",
                    lambda: self.edit_project(project=project),
                ),
            ],
        )
        return True

    def edit_project(self, path=None, project=None):
        if self.index == SSH and not path and not project:
            return self.devices()
        p = project or (
            self.project
            if not path
            else {
                "path": path,
                "name": Path(path).name,
                "group": self.project["group"],
                "agents": [
                    new_agent(),
                    new_agent(
                        "QA", "Reproduce y comprueba los criterios de aceptación."
                    ),
                ],
            }
        )
        if project_dialog(self, p):
            if path:
                self.projects.append(p)
                self.search.set_text("")
                self.pick(len(self.projects) - 1)
            else:
                self.save()
                self.sidebar()
                if p is self.project:
                    self.refresh_title()

    def choose_account(self, key):
        self.profile = key
        self.account_hint.set_text("Personal" if key == "codex-personal" else "Alt N")
        self.codex.get_child().get_children()[0].set_from_gicon(
            symbol(key), Gtk.IconSize.MENU
        )
        self.codex.set_tooltip_text(f"Abrir {key} · Clic derecho para elegir cuenta")
        self.codex.get_accessible().set_name("Abrir " + key)

    def codex_press(self, anchor, event):
        if event is not None and event.button != 3:
            return False
        pop = Gtk.Popover.new(anchor)
        body = box(True, 3, pad=8)
        pop.add(body)
        add(body, label("Abrir Codex con…", "section"))

        def start(key):
            pop.popdown()
            self.choose_account(key)
            self.launch()

        self.account_rows(body, start)
        self.show_menu(pop)
        return True

    def account_rows(self, body, select):
        states = dict(self.usage_state or [])
        rows = {}

        def refresh():
            for key, (row, check) in rows.items():
                current = key == self.profile
                ctx = row.get_style_context()
                (ctx.add_class if current else ctx.remove_class)("chosen")
                check.set_opacity(1 if current else 0)
                row.get_accessible().set_name(
                    key + (" · Seleccionada" if current else "")
                )

        def choose(key):
            select(key)
            refresh()

        for key in PROFILES:
            row = add(
                body, button(None, lambda k=key: choose(k), key, style="account " + key)
            )
            content = row.get_child()
            add(content, label(key), True)
            rings = add(
                content, quota_widget(key, states.get(key, (None, [])), compact=False)
            )
            row.set_tooltip_text(rings.get_tooltip_text())
            rows[key] = (row, add(content, icon("check")))
        refresh()

    def agent_menu(self):
        pop = Gtk.Popover.new(
            self.new_button if self.side.get_visible() else self.tools_btn
        )
        body = box(True, 3, pad=9)
        pop.add(body)
        add(body, label(self.project["name"], "section", True))
        header = add(body, box())
        add(header, label("Cuenta para esta sesión", "menu-label"), True)
        add(header, label("Cuota disponible", "menu-label"))

        def change(key):
            self.choose_account(key)
            badge.set_from_gicon(symbol(key), Gtk.IconSize.MENU)
            hint_widget.set_text(account_name(key))

        self.account_rows(body, change)

        def do(fn):
            pop.popdown()
            fn()

        separator(body)
        for name, fn, glyph, hint in [
            ("Terminal", self.shell, "utilities-terminal", "Ctrl ⇧ T"),
            (
                "Codex",
                self.launch,
                self.profile,
                account_name(self.profile),
            ),
            ("Retomar", lambda: self.launch(resume=True), "document-open-recent", ""),
        ]:
            item = add(body, action(name, lambda f=fn: do(f), glyph, hint))
            if name == "Codex":
                badge, _, hint_widget = item.get_child().get_children()
        separator(body)
        add(body, label("Agentes del proyecto", "menu-label"))
        agents = box(True, 2)
        viewport = scroll(agents)
        viewport.set_max_content_height(
            min(156, max(72, self.get_allocated_height() - 478))
        )
        body.set_size_request(372, -1)
        viewport.set_propagate_natural_height(True)
        add(body, viewport, True)
        for index, a in enumerate(self.project["agents"]):
            row = add(agents, box(spacing=2))
            add(
                row,
                action(
                    a["name"],
                    lambda a=a: do(lambda: self.launch(a)),
                    "system-run",
                    f"Alt {index + 1}" if index < 3 else "",
                ),
                True,
            )
            add(
                row,
                button(
                    None,
                    lambda a=a: do(lambda: self.edit_agent(a)),
                    "document-edit",
                    "Editar",
                ),
            )
            add(
                row,
                button(
                    None,
                    lambda a=a: do(lambda: self.remove_agent(a)),
                    "user-trash",
                    "Eliminar",
                ),
            )
        add(
            body,
            button(
                "Nuevo agente", lambda: do(self.edit_agent), "list-add", style="accent"
            ),
        )
        self.show_menu(pop)

    def remove_agent(self, agent):
        if self.warn("¿Eliminar " + agent["name"] + " de este proyecto?", True):
            self.project["agents"].remove(agent)
            self.save()

    def edit_agent(self, agent=None, draft=None, parent=None):
        project = draft if draft is not None else self.project
        a = agent or new_agent("Nuevo agente")
        result = form(
            parent or self,
            "Agente · " + project["name"],
            [
                ("Nombre", a["name"], None),
                ("Modelo opcional · vacío usa el del perfil", a["model"], None),
                ("Razonamiento", a["effort"], ["low", "medium", "high", "xhigh"]),
                ("Instrucciones para Codex", a["prompt"], "long"),
            ],
        )
        if result and result[0]:
            a["name"], a["model"], a["effort"], a["prompt"] = result
            if not agent:
                project["agents"].append(a)
            if draft is None:
                self.save()

    def active(self):
        page = self.book.get_nth_page(self.book.get_current_page())
        return page.term if page is not None else None

    def switched(self, book, page, index):
        if book in (self.pages.get(self.index), self.right.get(self.index)):
            self.focus_page(book, page)

            def focus():
                if (
                    self.book == book
                    and book.page_num(page) == book.get_current_page()
                    and page.get_parent()
                ):
                    page.term.grab_focus()
                return False

            GLib.idle_add(focus)

    def shell(self):
        number = 1
        used = {
            p.title.removeprefix("Local · ")
            for b in (self.pages[self.index], self.right.get(self.index))
            if b
            for p in b.get_children()
        }
        while ("Terminal" if number == 1 else f"Terminal {number}") in used:
            number += 1
        self.run(
            SHELL,
            "Terminal" if number == 1 else f"Terminal {number}",
        )

    def launch(self, agent=None, image=None, resume=False, prompt=None):
        profile = self.profile
        title = agent["name"] if agent else ("Retomar" if resume else "Codex")
        self.run(
            command(profile, agent, image, resume) + ([prompt] if prompt else []),
            title + " · " + profile.split("-")[-1],
        )
        self.choose_account(
            self.data.get("default_account")
            if self.data.get("default_account") in PROFILES
            else DEFAULT
        )

    def notify_agent(self, page, message):
        if not page.account:
            return
        if self.is_active() and self.active() == page.term:
            return
        page.notice = message
        self.render_tabs()
        if self.session_mode:
            self.sidebar()
        if not self.data.get("notifications", True):
            return
        from gi.repository import Gio

        app = self.get_application()
        if app:
            notice = Gio.Notification.new("Llamp · " + page.account)
            notice.set_body(message)
            app.send_notification("agent-" + str(id(page)), notice)

    def run(self, argv, title, path=None, device=None):
        path = path or self.path
        if not Path(path).is_dir():
            self.warn("No se encuentra el directorio " + path)
            return
        if not os.access(argv[0], os.X_OK):
            self.warn("No está disponible " + argv[0])
            return
        book = self.book
        page = Gtk.Overlay()
        page.set_border_width(14)
        page.title = title
        page.device = {"icon": "server", **device} if device else None
        if device:
            page.ssh_endpoint = device["target"] + (
                " · " + device["port"] if device["port"] else ""
            )
        elif self.index == SSH:
            page.title = "Local · " + title
        page.last_change = time.monotonic()
        page.notice = ""
        page.account = (
            self.profile
            if argv[0] == "/usr/bin/env"
            and len(argv) > 1
            and argv[1].startswith("CODEX_HOME=")
            else (Path(argv[0]).name if Path(argv[0]).name in PROFILES else None)
        )

        def finished(status):
            self.notify_agent(page, "La sesión de Codex ha terminado.")
            self.render_tabs()
            self.refresh_sessions()
            if status:
                page.term.feed(
                    (
                        "\r\nProceso finalizado · "
                        + str(
                            os.waitstatus_to_exitcode(status) if status >= 0 else status
                        )
                        + "\r\n"
                    ).encode()
                )

        args = (path, argv, self.data["font"], finished)
        prepared = self.startup and self.startup.take(self.index, path, argv)
        term = page.term = Terminal(*args, prepared=prepared) if prepared else Terminal(*args)
        term.set_color_cursor(
            color(ACCENTS.get(self.data.get("accent"), ACCENTS["Menta"]))
        )
        page.add(term)
        term.set_margin_end(9)
        term.connect(
            "focus-in-event", lambda *_: self.focus_page(page.get_parent(), page)
        )
        term.connect(
            "contents-changed",
            lambda *_: setattr(page, "last_change", time.monotonic()),
        )
        if argv[:2] == ["/bin/bash", "--rcfile"]:
            term.prompt = Prompt(self, term)
        if page.account:
            page.last_alert = 0

            def alert(*_):
                if time.monotonic() - page.last_alert > 10:
                    page.last_alert = time.monotonic()
                    self.notify_agent(page, "Codex solicita tu atención.")

            page.waiting = False
            page.inspection = 0

            def check_tail(t):
                page.inspection = 0
                if t.closed or t.done:
                    return False
                _, row = t.get_cursor_position()
                tail = text_range(t, max(0, row - 6), row).lower()
                waiting = any(
                    marker in tail
                    for marker in (
                        "would you like to run",
                        "would you like to make",
                        "press enter to confirm",
                        "do you want to proceed",
                        "¿quieres permitir",
                        "pulsa intro para confirmar",
                    )
                )
                if waiting and not page.waiting:
                    alert()
                page.waiting = waiting
                return False

            def inspect(t):
                if not page.inspection:
                    page.inspection = GLib.timeout_add(350, check_tail, t)

            term.connect("bell", alert)
            term.connect("contents-changed", inspect)
        term.drag_dest_unset()
        term.drag_dest_set(Gtk.DestDefaults.ALL, [], Gdk.DragAction.COPY)
        term.drag_dest_add_uri_targets()
        term.connect("drag-data-received", self.drop)
        scrollbar = Gtk.Scrollbar(
            orientation=Gtk.Orientation.VERTICAL, adjustment=term.get_vadjustment()
        )
        scrollbar.set_halign(Gtk.Align.END)
        page.add_overlay(scrollbar)
        page.show_all()
        book.append_page(page, None)
        book.set_current_page(book.page_num(page))
        term.grab_focus()
        self.sidebar()

    def close_tab(self, book, page):
        if not page:
            return
        if not page.term.done and not self.warn(
            "¿Cerrar esta sesión y detener su proceso?", True
        ):
            return
        page.term.stop()
        book.remove_page(book.page_num(page))
        page.destroy()
        if not book.get_n_pages() and self.index in self.right:
            self.divide()
        if self.index == SSH and not self.count(SSH):
            self.select(self.data["selected"])
            return
        self.render_tabs()
        self.sidebar()

    def request_close(self, *_):
        count = sum(
            not page.term.done
            for book in [*self.pages.values(), *self.right.values()]
            for page in book.get_children()
        )
        if count:
            dialog = Gtk.Dialog(title="Cerrar Llamp", transient_for=self, modal=True)
            body = add(dialog.get_content_area(), box(True, 9, pad=18), True)
            add(body, label("¿Mantener los proyectos abiertos?", "project"))
            add(
                body,
                label(
                    "En segundo plano, las sesiones siguen funcionando.\nVuelve a abrir Llamp desde el lanzador para recuperarlas.",
                    "muted",
                ),
            )
            dialog.add_button("Cancelar", Gtk.ResponseType.CANCEL)
            dialog.add_button("Salir y detener todo", Gtk.ResponseType.REJECT)
            keep = dialog.add_button(
                "Mantener en segundo plano", Gtk.ResponseType.ACCEPT
            )
            styled(keep, "suggested-action")
            dialog.set_default_response(Gtk.ResponseType.ACCEPT)
            dialog.show_all()
            choice = dialog.run()
            dialog.destroy()
            if choice == Gtk.ResponseType.ACCEPT:
                self.hide()
                return True
            if choice != Gtk.ResponseType.REJECT:
                return True
        return self.shutdown()

    def shutdown(self):
        self.data["open_projects"] = (
            [p["path"] for i, p in enumerate(self.projects) if self.count(i)]
            if self.data.get("restore")
            else []
        )
        self.save()
        live = [
            p.term
            for b in [*self.pages.values(), *self.right.values()]
            for p in b.get_children()
            if not p.term.done
        ]
        self.engine.close()
        GLib.source_remove(self.timer)
        GLib.source_remove(self.tick)
        for t in live:
            t.stop()
        return False

    def close_extra(self):
        if self.extra is not None:
            if getattr(self, "side_before", False):
                self.side.show()
            self.extra.destroy()
            self.extra = None

    def panel(self, widget):
        self.close_extra()
        self.side_before = self.side.get_visible() and self.get_size()[0] < 1330
        if self.side_before:
            self.side.hide()
        self.extra = widget
        self.split.pack2(widget, resize=True, shrink=True)
        width = self.get_size()[0] - (
            self.side.get_allocated_width() if self.side.get_visible() else 0
        )
        self.split.set_position(round(width * 0.55))
        widget.show_all()
        fade_in(widget)

    def browser(self):
        if isinstance(self.extra, Browser):
            self.extra.url.grab_focus()
            return
        self.panel(Browser(self.close_extra, self.warn))
        self.extra.url.grab_focus()

    def find(self):
        term = self.active()
        if not term:
            return
        pop = Gtk.Popover.new(self.book)
        pop.set_position(Gtk.PositionType.BOTTOM)
        body = box(spacing=6, pad=7)
        entry = add(body, Gtk.SearchEntry(placeholder_text="Buscar en la terminal"))

        def search(back):
            text = entry.get_text()
            if not text:
                return
            if text != getattr(term, "query", None):
                term.set_search(text)
                term.query = text
            if back:
                term.search_find_previous()
            else:
                term.search_find_next()

        entry.connect("activate", lambda *_: search(True))
        entry.connect("stop-search", lambda *_: pop.popdown())
        add(body, button(None, lambda: search(True), "go-up", "Anterior"))
        add(body, button(None, lambda: search(False), "go-down", "Siguiente"))
        pop.add(body)
        pop.show_all()
        pop.popup()
        entry.grab_focus()
        self.find_pop = pop

    def clipboard_image(self):
        def received(_, pix, *args):
            if not pix:
                self.warn("El portapapeles no contiene una imagen.")
                return
            self.show_clip(pix)

        Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).request_image(received, None)

    def show_clip(self, pix):
        with tempfile.NamedTemporaryFile(
            dir=self.clips.name, prefix="captura-", suffix=".png", delete=False
        ) as tmp:
            image = Path(tmp.name)
        pix.savev(str(image), "png", [], [])
        self.preview(image)

    def files(self):
        self.panel(Explorer(self.path, self, later))

    def image(self):
        path = self.folder("Abrir archivo", Gtk.FileChooserAction.OPEN)
        if path:
            self.preview(Path(path))

    def drop(self, w, context, x, y, data, info, stamp):
        paths = local_files(data.get_uris())
        if w is self:
            if paths:
                self.preview(paths[0])
        else:
            w.stop_emission_by_name("drag-data-received")
            if not paste_files(w, paths):
                self.warn(
                    "Suelta archivos en una terminal local que espere un comando."
                )

    def preview(self, path):
        if path.suffix.lower() not in (
            ".png",
            ".jpg",
            ".jpeg",
            ".webp",
            ".gif",
            ".bmp",
            ".svg",
            ".tiff",
        ):
            if not isinstance(self.extra, Explorer):
                self.files()
            self.extra.open(path)
            return

        def send(p):
            options = [(a["name"], a) for a in self.project["agents"]]
            names = ["Codex"] + [f"{i + 1} · {a[0]}" for i, a in enumerate(options)]
            result = form(
                self,
                "Adjuntar a " + self.profile,
                [(path.name, names[0], names)],
                "Abrir sesión",
            )
            if result:
                idx = names.index(result[0])
                self.launch(options[idx - 1][1] if idx else None, image=p)

        viewer = Viewer(path, send, self.close_extra)
        self.panel(viewer)

        def decode():
            try:
                if not path.is_file():
                    return None
                info = GdkPixbuf.Pixbuf.get_file_info(str(path))
                if not info or info[1] * info[2] > 50000000:
                    return None
                return GdkPixbuf.Pixbuf.new_from_file(
                    str(path)
                ).apply_embedded_orientation()
            except (GLib.Error, OSError):
                return None

        later(decode, lambda pix: viewer.loaded(pix) if viewer == self.extra else None)

    def zoom(self, delta):
        self.data["font"] = min(26, max(8, self.data["font"] + delta))
        for book in [*self.pages.values(), *self.right.values()]:
            for page in book.get_children():
                page.term.font_size(self.data["font"])
                page.term.set_color_cursor(
                    color(ACCENTS.get(self.data.get("accent"), ACCENTS["Menta"]))
                )
        self.save()

    def preferences(self, about=False, first=False):
        dialog = Preferences(self, about)
        if first:
            dialog.set_title("Te damos la bienvenida a Llamp")
            dialog.get_widget_for_response(Gtk.ResponseType.CANCEL).set_label("Saltar")
            dialog.add_button(
                "Guardar e importar proyectos Git", Gtk.ResponseType.APPLY
            )
        dialog.show_all()
        try:
            response = dialog.run()
            if response in (Gtk.ResponseType.OK, Gtk.ResponseType.APPLY):
                dialog.apply()
        finally:
            dialog.destroy()
        if response == Gtk.ResponseType.APPLY:
            self.import_git()

    def help(self):
        self.warn(
            "Llamp   /   Atajos\n\nCtrl ,     Perfil y preferencias\nCtrl P     Paleta de comandos y flujos\nCtrl R     Historial del proyecto\nCtrl Mayús E     Bloques de la terminal\nTab     Sugerencias  ·  →     Aceptar\nAlt N     Nueva sesión y perfiles\nF2     Renombrar sesión\nCtrl Mayús D     Dividir o reunir terminales\nCtrl Mayús J / N     Jira / Obsidian\nCtrl K     Buscar proyecto\nCtrl B     Mostrar u ocultar proyectos\nAlt 1, 2, 3     Abrir agente\nCtrl Mayús T / W     Abrir o cerrar pestaña\nCtrl AvPág / RePág     Cambiar pestaña\nCtrl Mayús C / V     Copiar o pegar\nCtrl + / −     Tamaño del texto\nCtrl Mayús B     Navegador\nCtrl Mayús L     Archivos del proyecto\nCtrl Mayús O     Abrir archivo\nCtrl Alt V     Abrir captura del portapapeles\nCtrl Mayús F     Buscar en la terminal\n\nTambién puedes soltar una imagen o ejecutar llamp-img archivo.png en la terminal."
        )

    def keys(self, _, e):
        key = Gdk.keyval_name(e.keyval) or ""
        ctrl = e.state & Gdk.ModifierType.CONTROL_MASK
        shift = e.state & Gdk.ModifierType.SHIFT_MASK
        alt = e.state & Gdk.ModifierType.MOD1_MASK
        term = self.active()
        prompt = getattr(term, "prompt", None)
        if getattr(self, "pop", None) and self.pop.get_visible():
            return False
        if ctrl and key == "comma":
            self.preferences()
            return True
        if (
            ctrl
            and key.lower() == "p"
            and (
                shift
                or not term
                or not term.has_focus()
                or (prompt and prompt.foreground())
            )
        ):
            self.palette.open()
        elif (
            ctrl
            and key == "r"
            and term
            and term.has_focus()
            and prompt
            and prompt.foreground()
        ):
            self.palette.open("history")
        elif ctrl and shift and key.lower() == "e":
            self.palette.blocks()
        elif (
            not (ctrl or shift or alt)
            and term
            and term.has_focus()
            and prompt
            and prompt.key(key)
        ):
            return True
        elif key == "F2" and term and term.has_focus():
            self.rename()
        elif key == "F1":
            self.help()
        elif key == "Escape" and self.search.has_focus():
            self.search.set_text("")
            if term:
                term.grab_focus()
        elif alt and key in ("1", "2", "3") and int(key) <= len(self.project["agents"]):
            self.launch(self.project["agents"][int(key) - 1])
        elif ctrl and shift and key.lower() == "d":
            self.divide()
        elif alt and not ctrl and key.lower() == "n":
            self.agent_menu()
        elif ctrl and shift and key.lower() in ("j", "n"):
            self.library("Jira" if key.lower() == "j" else "Obsidian")
        elif ctrl and alt and key.lower() == "v":
            self.clipboard_image()
        elif ctrl and shift and key.lower() == "f":
            self.find()
        elif ctrl and key == "k":
            self.side.show()
            self.set_mode(False)
            self.search.grab_focus()
            self.search.select_region(0, -1)
        elif ctrl and key == "b":
            self.toggle_side()
        elif ctrl and shift and key.lower() in ("b", "o", "l", "t", "w"):
            {
                "b": self.browser,
                "o": self.image,
                "l": self.files,
                "t": self.shell,
                "w": lambda: self.close_tab(
                    self.book, self.book.get_nth_page(self.book.get_current_page())
                ),
            }[key.lower()]()
        elif ctrl and key in ("Page_Down", "Page_Up") and self.book.get_n_pages():
            self.book.set_current_page(
                (self.book.get_current_page() + (1 if key == "Page_Down" else -1))
                % self.book.get_n_pages()
            )
        elif (
            ctrl
            and term
            and term.has_focus()
            and key in ("minus", "plus", "equal", "KP_Add", "KP_Subtract")
        ):
            self.zoom(-1 if key in ("minus", "KP_Subtract") else 1)
        elif ctrl and term and term.has_focus() and shift and key.lower() in ("c", "v"):
            term.copy() if key.lower() == "c" else term.paste_clipboard()
        else:
            return False
        return True


def activate(app):
    window = next((w for w in app.get_windows() if isinstance(w, Window)), None)
    if window:
        window.present()
        return
    data = load()
    first = data.pop("welcome", False)
    startup = None
    if not first and os.getenv("LLAMP_RENDERER") == "compact":
        from compact_terminal import Startup

        startup = Startup(data, SHELL)
    try:
        prefs()
        window = Window(app, data, startup=startup)
        window.startup = None
    finally:
        if startup:
            startup.close()
    if first:
        window.preferences(first=True)


if __name__ == "__main__":
    GLib.set_prgname("termy")
    GLib.set_application_name("Llamp")
    app = Gtk.Application(application_id="es.termy.Desktop")
    app.connect("activate", activate)
    sys.exit(app.run(sys.argv))

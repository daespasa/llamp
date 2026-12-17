"""Preferencias de Llamp y avisos incluidos."""

import getpass
import json
from widgets import (
    ROOT,
    Gtk,
    GdkPixbuf,
    add,
    box,
    label,
    button,
    icon,
    scroll,
    separator,
    styled,
)
from workspace import PROFILES, DEFAULT

ACCENTS = {
    "Menta": "#78dfbf",
    "Cielo": "#87bdff",
    "Lavanda": "#c3abff",
    "Melocotón": "#ffa984",
}

LICENSES = {
    "Inter · OFL": "fonts/inter-OFL.txt",
    "JetBrains Mono · OFL": "fonts/jetbrainsmono-OFL.txt",
    "Lucide · ISC y MIT": "icons/LICENSE",
    "LobeHub · MIT": "icons/LICENSE-lobehub",
}


def nickname(data):
    return data.get("nickname") or getpass.getuser()


def revision():
    version = ROOT / "VERSION"
    if version.is_file():
        return version.read_text().strip()
    return (
        json.loads((ROOT.parent / "package.json").read_text())["version"]
        + " · desarrollo"
    )


def show_license(win, title, path):
    dlg = Gtk.Dialog(title=title, transient_for=win, modal=True)
    dlg.set_default_size(580, 420)
    text = Gtk.TextView(
        editable=False,
        cursor_visible=False,
        wrap_mode=Gtk.WrapMode.WORD_CHAR,
        left_margin=18,
        right_margin=18,
        top_margin=14,
        bottom_margin=14,
    )
    text.get_buffer().set_text((ROOT / "assets" / path).read_text())
    add(dlg.get_content_area(), scroll(text), True)
    dlg.add_button("Cerrar", Gtk.ResponseType.CLOSE)
    dlg.show_all()
    dlg.run()
    dlg.destroy()


class Preferences(Gtk.Dialog):
    def __init__(self, win, about=False):
        super().__init__(
            title="Preferencias de Llamp",
            transient_for=win,
            modal=True,
            resizable=False,
        )
        self.win = win
        data = win.data
        body = add(self.get_content_area(), box(True, 14, pad=20), True)
        body.set_size_request(480, -1)
        header = add(body, box(spacing=12))
        mark = GdkPixbuf.Pixbuf.new_from_file_at_scale(
            str(ROOT / "llamp.svg"), 44, 44, True
        )
        add(header, Gtk.Image.new_from_pixbuf(mark))
        identity = add(header, box(True, 3), True)
        add(identity, label("Llamp", "profile-title"))
        add(identity, label("Linux · GTK   ·   Versión " + revision(), "mini"))
        stack = Gtk.Stack()
        switch = add(body, Gtk.StackSwitcher(stack=stack, homogeneous=True))
        styled(switch, "profile-switch")
        add(body, stack, True)
        settings = box(True, 10)
        stack.add_titled(settings, "profile", "Perfil y preferencias")
        credits = box(True, 9)
        stack.add_titled(credits, "about", "Créditos y legal")

        def row(title, widget):
            line = add(settings, box(spacing=12))
            add(line, label(title), True)
            widget.get_accessible().set_name(title)
            return add(line, widget)

        self.name = row("Nombre o apodo", Gtk.Entry(max_length=36))
        self.name.set_text(data.get("nickname", ""))
        self.name.set_placeholder_text(nickname({}))
        self.name.set_activates_default(True)
        self.account = row("Cuenta de Codex al iniciar", Gtk.ComboBoxText())
        for key in PROFILES:
            self.account.append(key, key)
        self.account.set_active_id(data.get("default_account", DEFAULT))
        self.size = row(
            "Texto del terminal · pt", Gtk.SpinButton.new_with_range(8, 26, 1)
        )
        self.size.set_value(data["font"])
        self.accent = row("Cursor del terminal", Gtk.ComboBoxText())
        for title in ACCENTS:
            self.accent.append(title, title)
        self.accent.set_active_id(data.get("accent", "Menta"))
        self.restore = row(
            "Reabrir proyectos al iniciar",
            Gtk.Switch(active=data.get("restore", False)),
        )
        self.alerts = row(
            "Notificaciones del escritorio",
            Gtk.Switch(active=data.get("notifications", True)),
        )
        separator(settings)
        add(
            settings,
            label("El apodo es local e independiente de tus cuentas de Codex.", "mini"),
        )
        add(credits, label("Creado por Daniel Espasa · @daespasa", "project"))
        add(credits, label("Python · GTK 3 · VTE · WebKitGTK · Rust", "mini"))
        for content in (
            "El perfil y los proyectos se guardan en este equipo. Codex, Jira y las conexiones remotas usan sus propios servicios.",
            "Esta edición no incluye una licencia general de distribución. Consulta los avisos de las fuentes e iconos incluidos.",
        ):
            paragraph = add(credits, label(content))
            paragraph.set_line_wrap(True)
            paragraph.set_max_width_chars(55)
        grid = add(credits, Gtk.Grid(column_spacing=6, row_spacing=6))
        for i, (title, path) in enumerate(LICENSES.items()):
            grid.attach(
                button(title, lambda t=title, p=path: show_license(self, t, p)),
                i % 2,
                i // 2,
                1,
                1,
            )
        self.stack = stack
        stack.show_all()
        stack.set_visible_child_name("about" if about else "profile")
        self.add_button("Cancelar", Gtk.ResponseType.CANCEL)
        styled(
            self.add_button("Guardar cambios", Gtk.ResponseType.OK), "suggested-action"
        )
        self.set_default_response(Gtk.ResponseType.OK)

    def apply(self):
        w = self.win
        account = self.account.get_active_id() or DEFAULT
        if account != w.data.get("default_account", DEFAULT):
            w.choose_account(account)
        w.data.update(
            nickname=self.name.get_text().strip(),
            default_account=account,
            accent=self.accent.get_active_id() or "Menta",
            restore=self.restore.get_active(),
            notifications=self.alerts.get_active(),
        )
        w.user_label.set_text(nickname(w.data))
        w.zoom(self.size.get_value_as_int() - w.data["font"])

import os
import secrets
import signal

from widgets import ROOT, GLib, Pango, Vte, color, context_menu
from workspace import HOME


def environment():
    env = {k: v for k, v in os.environ.items() if not k.startswith("CODEX_")}
    node = sorted(
        (HOME / ".nvm/versions/node").glob("*/bin/codex"),
        key=lambda p: p.stat().st_mtime,
        reverse=True,
    )
    env["PATH"] = os.pathsep.join(
        [
            str(ROOT),
            str(HOME / ".local/bin"),
            *[str(p.parent) for p in node],
            env.get("PATH", "/usr/bin:/bin"),
        ]
    )
    env.update(TERM="xterm-256color", COLORTERM="truecolor", TERM_PROGRAM="Llamp")
    env.pop("VTE_VERSION", None)
    return env


class Terminal(Vte.Terminal):
    def __init__(self, path, argv, font, finished):
        super().__init__()
        self.path = path
        self.pid = None
        self.closed = False
        self.done = False
        self.set_scrollback_lines(30000)
        self.set_cursor_blink_mode(Vte.CursorBlinkMode.OFF)
        self.set_cursor_shape(Vte.CursorShape.IBEAM)
        self.set_allow_hyperlink(True)
        self.set_mouse_autohide(True)
        self.set_cell_height_scale(1.0)
        self.font_size(font)
        self.set_colors(
            color("#e3e7ed"),
            color("#030303"),
            [
                color("#" + v)
                for v in [
                    "343944",
                    "ff858e",
                    "80dec0",
                    "f1c784",
                    "8eb6ff",
                    "c8a6f1",
                    "81d6e5",
                    "d7dce5",
                    "828c9d",
                    "ff9fa6",
                    "99e8cb",
                    "fbd698",
                    "a4c7ff",
                    "d3baff",
                    "91e8f4",
                    "f8fafc",
                ]
            ],
        )
        self.set_color_cursor(color("#88ebcf"))
        self.set_color_highlight(color("#34585a"))
        self.connect("child-exited", lambda _, status: self.finish(finished, status))
        self.connect("button-press-event", self.context)
        self.connect("popup-menu", lambda *_: self.context(self, None))
        env = environment()
        env["PWD"] = path
        self.mark = secrets.token_hex(12)
        if argv[:2] == ["/bin/bash", "--rcfile"]:
            env["TERMY_MARK"] = self.mark
        self.spawn_async(
            Vte.PtyFlags.DEFAULT,
            path,
            argv,
            [k + "=" + v for k, v in env.items()],
            GLib.SpawnFlags.SEARCH_PATH_FROM_ENVP,
            None,
            None,
            -1,
            None,
            self.started,
            finished,
        )

    def font_size(self, size):
        self.set_font(Pango.FontDescription(f"JetBrains Mono {size}"))

    def started(self, term, pid, error, finished):
        if error:
            self.feed(("\r\n" + str(error) + "\r\n").encode())
            self.finish(finished, -1)
        elif not self.done:
            self.pid = pid
            if self.closed:
                self.stop()

    def finish(self, callback, status):
        self.done = True
        self.pid = None
        if not self.closed:
            callback(status)

    def stop(self):
        self.closed = True
        if self.pid:
            try:
                os.kill(self.pid, signal.SIGHUP)
            except ProcessLookupError:
                pass

    def copy(self):
        self.copy_clipboard_format(Vte.Format.TEXT)

    def context(self, _, event):
        if event is not None and event.button != 3:
            return False
        self.grab_focus()
        win = self.get_toplevel()
        context_menu(
            self,
            event,
            [
                (
                    "Copiar",
                    "edit-copy",
                    "Ctrl ⇧ C",
                    self.copy if self.get_has_selection() else None,
                ),
                (
                    "Pegar",
                    "clipboard",
                    "Ctrl ⇧ V",
                    self.paste_clipboard if not self.done else None,
                ),
                ("Seleccionar todo", "edit-select", "", self.select_all),
                None,
                (
                    "Explicar selección con Codex",
                    win.profile,
                    "",
                    win.palette.explain if self.get_has_selection() else None,
                ),
                (
                    "Bloques de terminal",
                    "blocks",
                    "Ctrl ⇧ E",
                    win.palette.blocks if hasattr(self, "prompt") else None,
                ),
                ("Paleta de comandos", "command", "Ctrl P", win.palette.open),
                ("Buscar", "edit-find", "Ctrl ⇧ F", win.find),
                (
                    "Imagen del portapapeles",
                    "edit-paste",
                    "Ctrl Alt V",
                    win.clipboard_image,
                ),
                None,
                ("Nueva terminal", "list-add", "Ctrl ⇧ T", win.shell),
                (
                    "Reunir" if win.index in win.right else "Dividir",
                    "view-dual",
                    "Ctrl ⇧ D",
                    win.divide,
                ),
            ],
        )
        return True

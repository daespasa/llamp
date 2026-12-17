import os
import signal

from widgets import ROOT, context_menu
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


class Session:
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

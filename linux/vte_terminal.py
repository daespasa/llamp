import gi

gi.require_version("Vte", "2.91")
from gi.repository import Vte
from session import Session, environment
from widgets import GLib, Pango, color
import secrets


class Terminal(Session, Vte.Terminal):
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

    def copy(self):
        self.copy_clipboard_format(Vte.Format.TEXT)

    def text_range(self, start, end, col):
        return (
            self.get_text_range_format(
                Vte.Format.TEXT,
                start,
                0,
                end,
                col if col is not None else self.get_column_count(),
            )[0]
            or ""
        )

    def selected_text(self):
        return self.get_text_selected(Vte.Format.TEXT)

    def set_search(self, text):
        import re

        self.search_set_regex(Vte.Regex.new_for_search(re.escape(text), -1, 0x408), 0)
        self.search_set_wrap_around(True)

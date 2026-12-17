"""GTK host for the Llamp CPU renderer. GTK and the PTY share one event loop."""

import importlib.util
import os
import secrets
import signal
import termios
import cairo
from session import Session, environment
from widgets import ROOT, Gtk, Gdk, GLib, Pango
from gi.repository import GObject, PangoCairo

_spec = importlib.util.spec_from_file_location(
    "llamp_screen", ROOT / "target/release/llamp_screen.so"
)
_native = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_native)
quota_pixels = _native.quota_ring

CTRL = Gdk.ModifierType.CONTROL_MASK
SHIFT = Gdk.ModifierType.SHIFT_MASK
ALT = Gdk.ModifierType.MOD1_MASK
KEYS = {
    "Return": "\r",
    "KP_Enter": "\r",
    "Escape": "\x1b",
    "Tab": "\t",
    "ISO_Left_Tab": "\x1b[Z",
    "BackSpace": "\x7f",
    "Delete": "\x1b[3~",
    "Insert": "\x1b[2~",
    "Page_Up": "\x1b[5~",
    "Page_Down": "\x1b[6~",
}
ARROWS = dict(Up="A", Down="B", Right="C", Left="D", Home="H", End="F")
for i, suffix in enumerate(
    [
        "OP",
        "OQ",
        "OR",
        "OS",
        "[15~",
        "[17~",
        "[18~",
        "[19~",
        "[20~",
        "[21~",
        "[23~",
        "[24~",
    ],
    1,
):
    KEYS["F" + str(i)] = "\x1b" + suffix


def open_pty(path, argv, rows, cols, mark):
    env = environment()
    env["PWD"] = path
    env.pop("LLAMP_RENDERER", None)
    for key in ("MALLOC_ARENA_MAX", "MALLOC_TRIM_THRESHOLD_"):
        if "LLAMP_ORIGINAL_" + key in env:
            old = env.pop("LLAMP_ORIGINAL_" + key)
            if old:
                env[key] = old
            else:
                env.pop(key, None)
    if argv[:2] == ["/bin/bash", "--rcfile"]:
        env["TERMY_MARK"] = mark
    master, slave = os.openpty()
    try:
        os.set_blocking(master, False)
        termios.tcsetwinsize(slave, (rows, cols))
        # Reopen the slave after setsid so Bash owns a controlling tty.
        actions = [
            (os.POSIX_SPAWN_OPEN, 0, os.ttyname(slave), os.O_RDWR, 0),
            (os.POSIX_SPAWN_DUP2, 0, 1),
            (os.POSIX_SPAWN_DUP2, 0, 2),
        ]
        pid = os.posix_spawn(
            "/usr/bin/env",
            ["env", "-C", path, "--", *argv],
            env,
            setsid=True,
            file_actions=actions,
            setsigdef=(signal.SIGPIPE,),
        )
    except BaseException:
        os.close(master)
        raise
    finally:
        os.close(slave)
    return master, pid, mark


class Startup:
    """Own the selected project's PTY until its GTK tab takes over."""

    def __init__(self, data, argv):
        self.pty = None
        self.index = data["selected"]
        self.path = data["projects"][self.index]["path"]
        self.argv = argv
        if not os.path.isdir(self.path) or not os.access(argv[0], os.X_OK):
            return
        # Initial estimate for a 1420x890 window. GTK supplies the exact grid.
        font = data["font"]
        rows = max(1, 818 // max(10, round(font * 1.76)))
        cols = max(2, 1119 // max(5, round(font * 0.8)))
        try:
            self.pty = open_pty(self.path, argv, rows, cols, secrets.token_hex(12))
        except OSError:
            pass  # The regular launch path will display the error in the tab.

    def take(self, index, path, argv):
        if (index, path, argv) == (self.index, self.path, self.argv):
            value, self.pty = self.pty, None
            return value

    def close(self):
        if self.pty:
            dispose_pty(self.pty)
            self.pty = None


def dispose_pty(pty):
    fd, pid, _ = pty
    os.close(fd)
    GLib.child_watch_add(GLib.PRIORITY_DEFAULT, pid, lambda *_: None)


class Terminal(Session, Gtk.DrawingArea):
    __gsignals__ = {
        name: (GObject.SignalFlags.RUN_LAST, None, ())
        for name in ("window-title-changed", "cursor-moved", "contents-changed", "bell")
    }

    def __init__(self, path, argv, font, finished, prepared=None):
        super().__init__()
        self.path = path
        self.title = ""
        self.mark = secrets.token_hex(12)
        self.closed = self.done = self.dragging = False
        self.pid = self.selection = None
        self.fd = -1
        self.watch = self.write_watch = self.trim_timer = self.resize_source = 0
        self.modes = 0
        self.pending = bytearray()
        self.cols, self.rows = 80, 24
        self.first_resize = True
        self.cursor = 0x88EBCF
        self.canvas = _native.Canvas()
        self.adjust = Gtk.Adjustment()
        self.adjust.connect("value-changed", self.scroll_to)
        self.set_can_focus(True)
        self.set_hexpand(True)
        self.set_vexpand(True)
        self.font_size(font)
        self.add_events(
            Gdk.EventMask.BUTTON_PRESS_MASK
            | Gdk.EventMask.BUTTON_RELEASE_MASK
            | Gdk.EventMask.BUTTON1_MOTION_MASK
            | Gdk.EventMask.SCROLL_MASK
            | Gdk.EventMask.SMOOTH_SCROLL_MASK
        )
        self.im = Gtk.IMMulticontext()
        self.im.connect("commit", lambda _, s: self.feed_child(s.encode()))
        self.connect("realize", lambda *_: self.im.set_client_window(self.get_window()))
        self.connect("focus-in-event", self.focus_change)
        self.connect("focus-out-event", self.focus_change)
        self.connect("button-press-event", self.press)
        self.connect("motion-notify-event", self.motion)
        self.connect("button-release-event", self.release)
        self.connect("popup-menu", lambda *_: self.context(self, None))
        self.connect("key-press-event", self.key)
        self.connect("scroll-event", self.wheel)
        self.connect("size-allocate", self.allocate)
        self.connect("draw", self.paint)
        self.connect("destroy", lambda *_: self.stop())
        # GTK requests an initial allocation before the next idle callback.
        # Even a hidden restored tab must get a shell, so do not wait for map.
        GLib.idle_add(self.spawn, argv, finished, prepared)

    def spawn(self, argv, finished, prepared=None):
        if self.closed:
            if prepared:
                dispose_pty(prepared)
            return False
        if self.resize_source:
            GLib.source_remove(self.resize_source)
        self.resize_grid()
        try:
            self.fd, self.pid, self.mark = prepared or open_pty(
                self.path, argv, self.rows, self.cols, self.mark
            )
        except OSError as exc:
            self.disconnect_fd()
            self.feed(str(exc).encode())
            GLib.idle_add(self.finish, finished, -1)
            return
        if prepared:
            try:
                termios.tcsetwinsize(self.fd, (self.rows, self.cols))
            except OSError:
                pass  # A child may exit before the window is mapped.
        self.watch = GLib.io_add_watch(
            self.fd,
            GLib.PRIORITY_DEFAULT,
            GLib.IO_IN | GLib.IO_HUP | GLib.IO_ERR,
            self.read,
        )
        if self.pending:
            self.feed_child(b"")
        GLib.child_watch_add(GLib.PRIORITY_DEFAULT, self.pid, self.exited, finished)

    def disconnect_fd(self):
        for name in ("watch", "write_watch", "trim_timer", "resize_source"):
            if getattr(self, name):
                GLib.source_remove(getattr(self, name))
                setattr(self, name, 0)
        if self.fd >= 0:
            os.close(self.fd)
            self.fd = -1

    def stop(self):
        if not self.closed:
            super().stop()
            self.disconnect_fd()

    def exited(self, pid, status, callback):
        if self.fd >= 0:
            if self.watch:
                GLib.source_remove(self.watch)
                self.watch = 0
            self.read(self.fd, GLib.IO_IN)
        self.disconnect_fd()
        self.finish(callback, status)

    def read(self, fd, condition):
        buf = bytearray()
        while len(buf) < 262144:
            try:
                data = os.read(fd, 32768)
            except BlockingIOError:
                break
            except OSError:
                data = b""
            if not data:
                self.watch = 0
                break
            buf.extend(data)
        if buf and not self.closed:
            self.feed(bytes(buf))
        return bool(self.watch)

    def feed(self, data):
        events = self.canvas.feed(data)
        self.sync()
        for kind, s in events:
            if kind == 1:
                self.title = s
                self.emit("window-title-changed")
            elif kind == 2:
                self.feed_child(s.encode())
            else:
                self.emit("bell")
        self.emit("contents-changed")
        self.emit("cursor-moved")

    def sync(self):
        _, _, n, top, self.modes, dirty = self.canvas.state()
        self.adjust.configure(top, 0, n + self.rows, 1, self.rows, self.rows)
        if dirty:
            self.last_feed = GLib.get_monotonic_time()
            if not self.trim_timer:
                self.trim_timer = GLib.timeout_add(350, self.trim)
        if self.get_mapped():
            self.queue_draw()

    def trim(self):
        if GLib.get_monotonic_time() - self.last_feed < 350000:
            return True
        self.canvas.trim()
        self.trim_timer = 0
        return False

    def feed_child(self, data):
        if self.closed or self.done:
            return
        self.pending.extend(data)
        if self.fd < 0:
            return
        if not self.write_watch and self.flush():
            self.write_watch = GLib.io_add_watch(
                self.fd, GLib.PRIORITY_DEFAULT, GLib.IO_OUT, self.flush
            )

    def flush(self, *_):
        try:
            del self.pending[: os.write(self.fd, self.pending)]
        except BlockingIOError:
            return True
        except OSError:
            self.pending.clear()
        if not self.pending:
            self.write_watch = 0
        return bool(self.pending)

    def font_size(self, size):
        self.font = Pango.FontDescription(f"JetBrains Mono {size}")
        self.cw = max(5, round(size * 0.8))
        self.ch = max(10, round(size * 1.76))
        self.queue_resize()
        self.queue_draw()

    def allocate(self, _, rect):
        # GtkOverlay can allocate more than once per frame. Only the final
        # allocation may reach the PTY, otherwise SIGWINCH redraws the prompt.
        if not self.resize_source and not self.closed:
            self.resize_source = GLib.idle_add(self.resize_grid)

    def resize_grid(self):
        self.resize_source = 0
        rect = self.get_allocation()
        if rect.width < 2 * self.cw or rect.height < self.ch:
            return False
        cols = min(512, max(2, rect.width // self.cw))
        rows = min(256, max(1, rect.height // self.ch))
        if (cols, rows) != (self.cols, self.rows):
            self.cols, self.rows = cols, rows
            self.canvas.resize(cols, rows)
            # A hidden restored PTY can produce a prompt before GTK allocates
            # its visible size. Drop the spare rows created by this first resize.
            if self.first_resize:
                self.first_resize = False
                self.canvas.trim()
            self.last_feed = GLib.get_monotonic_time()
            if not self.trim_timer:
                self.trim_timer = GLib.timeout_add(350, self.trim)
            if self.fd >= 0:
                try:
                    termios.tcsetwinsize(self.fd, (rows, cols))
                except OSError:
                    pass
            self.sync()

    def set_color_cursor(self, color):
        self.cursor = (
            int(color.red * 255) << 16
            | int(color.green * 255) << 8
            | int(color.blue * 255)
        )
        self.queue_draw()

    def paint(self, _, cr):
        cr.set_source_rgb(0.012, 0.012, 0.012)
        cr.paint()
        top = int(self.adjust.get_value())
        _, y1, _, y2 = cr.clip_extents()
        for i in range(
            max(0, int(y1) // self.ch), min(self.rows, int(y2) // self.ch + 1)
        ):
            y = i * self.ch
            data, fallback = self.canvas.paint(
                top + i, self.cw, self.ch, self.span(top + i), self.cursor
            )
            if not data:
                continue
            width = len(data) // (4 * self.ch)
            surface = cairo.ImageSurface.create_for_data(
                data, cairo.FORMAT_RGB24, width, self.ch
            )
            cr.set_source_surface(surface, 0, y)
            cr.rectangle(0, y, width, self.ch)
            cr.fill()
            for col, char, fg in fallback:
                cr.set_source_rgb(
                    (fg >> 16) / 255, (fg >> 8 & 255) / 255, (fg & 255) / 255
                )
                layout = self.create_pango_layout(char)
                layout.set_font_description(self.font)
                cr.move_to(col * self.cw, y)
                PangoCairo.show_layout(cr, layout)
        return True

    def scroll_to(self, adj):
        self.canvas.scroll(int(adj.get_value()))
        self.queue_draw()

    def get_vadjustment(self):
        return self.adjust

    def get_cursor_position(self):
        x, y = self.canvas.state()[:2]
        return x, y + self.canvas.first_row()

    def get_window_title(self):
        return self.title

    def get_column_count(self):
        return self.cols

    def get_row_count(self):
        return self.rows

    def get_char_width(self):
        return self.cw

    def get_char_height(self):
        return self.ch

    def get_font(self):
        return self.font

    def get_pty(self):
        return self

    def get_fd(self):
        return self.fd

    def get_has_selection(self):
        return bool(self.selection and self.selection[0] != self.selection[1])

    def text_range(self, start, end, col):
        first = self.canvas.first_row()
        start = max(start, first)
        if end < start:
            return ""
        lines = self.canvas.lines(start - first, end - start + 1)
        x, y = self.get_cursor_position()
        if lines and y == end:
            lines[-1] = lines[-1].ljust(x)
        if lines and col is not None:
            lines[-1] = lines[-1][:col]
        return "\n".join(lines)

    def focus_change(self, _, event):
        if event.in_:
            self.im.focus_in()
        else:
            self.im.focus_out()
        if getattr(self, "modes", 0) & 2048:
            self.feed_child(b"\x1b[I" if event.in_ else b"\x1b[O")
        return False

    def key(self, _, e):
        key = Gdk.keyval_name(e.keyval) or ""
        ctrl, shift, alt = (
            bool(e.state & CTRL),
            bool(e.state & SHIFT),
            bool(e.state & ALT),
        )
        if shift and key in ("Page_Up", "Page_Down", "Home", "End"):
            pos = self.adjust.get_value()
            self.adjust.set_value(
                {
                    "Home": 0,
                    "End": self.adjust.get_upper(),
                    "Page_Up": pos - self.rows,
                    "Page_Down": pos + self.rows,
                }[key]
            )
            return True
        self.selection = None
        self.adjust.set_value(self.adjust.get_upper())
        if key in ARROWS:
            mod = 1 + int(shift) + 2 * int(alt) + 4 * int(ctrl)
            prefix = f"[1;{mod}" if mod != 1 else ("O" if self.modes & 2 else "[")
            text = "\x1b" + prefix + ARROWS[key]
        elif key in KEYS:
            text = KEYS[key]
        elif ctrl and (
            len(key) == 1
            or key
            in ("space", "bracketleft", "backslash", "bracketright", "underscore")
        ):
            text = chr(Gdk.keyval_to_unicode(e.keyval) & 31)
        elif not ctrl and not alt and self.im.filter_keypress(e):
            return True
        else:
            code = Gdk.keyval_to_unicode(e.keyval)
            if not code:
                return False
            text = chr(code)
        if alt and key not in ARROWS:
            text = "\x1b" + text
        self.feed_child(text.encode())
        return True

    def point(self, e):
        return (
            int(self.adjust.get_value())
            + max(0, min(self.rows - 1, int(e.y) // self.ch)),
            max(0, min(self.cols, int(e.x) // self.cw)),
        )

    def mouse_report(self, e, button, release=False):
        if e.state & SHIFT or not self.modes & (8 | 64 | 8192):
            return False
        x, y = int(e.x) // self.cw + 1, int(e.y) // self.ch + 1
        if self.modes & 32:
            self.feed_child(f"\x1b[<{button};{x};{y}{'m' if release else 'M'}".encode())
        elif 0 < x < 224 and 0 < y < 224:
            self.feed_child(
                b"\x1b[M" + bytes((35 if release else button + 32, x + 32, y + 32))
            )
        return True

    def wheel(self, _, e):
        up = e.direction == Gdk.ScrollDirection.UP or (
            e.direction == Gdk.ScrollDirection.SMOOTH and e.delta_y < 0
        )
        if not self.mouse_report(e, 64 if up else 65):
            if self.modes & 4096:
                self.feed_child(b"\x1b[A" if up else b"\x1b[B")
            else:
                self.adjust.set_value(self.adjust.get_value() + (-3 if up else 3))
        return True

    def press(self, _, e):
        self.grab_focus()
        if self.mouse_report(e, e.button - 1):
            return True
        if e.button == 3:
            return self.context(self, e)
        if e.button == 2:
            Gtk.Clipboard.get(Gdk.SELECTION_PRIMARY).request_text(
                lambda _, s: self.paste_text(s) if s else None
            )
            return True
        row, col = self.point(e)
        if e.state & CTRL:
            uri = self.canvas.link(row, col)
            if uri and uri.startswith(("https://", "http://")):
                Gtk.show_uri_on_window(self.get_toplevel(), uri, e.time)
                return True
        self.dragging = True
        self.selection = ((row, col), (row, col))
        if e.type == Gdk.EventType.DOUBLE_BUTTON_PRESS:
            import re

            for m in re.finditer(r"\S+", self.canvas.lines(row, 1)[0]):
                if m.start() <= col < m.end():
                    self.selection = ((row, m.start()), (row, m.end()))
                    break
        if e.type == Gdk.EventType.TRIPLE_BUTTON_PRESS:
            self.selection = ((row, 0), (row, self.cols))
        self.queue_draw()
        return True

    def motion(self, _, e):
        if self.dragging and self.selection:
            self.selection = (self.selection[0], self.point(e))
            self.queue_draw()
        elif self.modes & (64 | 8192):
            self.mouse_report(e, 32)
        return True

    def release(self, _, e):
        if self.mouse_report(e, e.button - 1, True):
            return True
        self.dragging = False
        if self.get_has_selection():
            Gtk.Clipboard.get(Gdk.SELECTION_PRIMARY).set_text(self.selected_text(), -1)
        return True

    def span(self, row):
        if self.selection:
            (a, x), (b, y) = sorted(self.selection)
            if a <= row <= b:
                return (x if row == a else 0, y if row == b else self.cols)
        return (0, 0)

    def selected_text(self):
        if not self.get_has_selection():
            return ""
        return self.canvas.selected_text(self.selection)

    def select_all(self):
        self.selection = ((0, 0), (self.canvas.state()[2] + self.rows - 1, self.cols))
        self.queue_draw()

    def copy(self):
        if self.get_has_selection():
            Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).set_text(
                self.selected_text(), -1
            )

    def paste_clipboard(self):
        Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).request_text(
            lambda _, s: self.paste_text(s) if s else None
        )

    def paste_text(self, value):
        value = value.replace("\x1b", "").replace("\x00", "")
        if self.modes & 16:
            value = "\x1b[200~" + value + "\x1b[201~"
        self.feed_child(value.encode())

    def set_search(self, text):
        self.match = None
        self.pattern = text

    def search_move(self, back):
        found = self.canvas.find(self.pattern, back, self.match)
        if found:
            self.selection = found
            self.match = found[0]
            self.adjust.set_value(self.match[0] - self.rows // 2)
            self.queue_draw()

    def search_find_previous(self):
        self.search_move(True)

    def search_find_next(self):
        self.search_move(False)

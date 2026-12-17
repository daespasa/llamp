"""Recursos de interfaz y transiciones breves. No hay un reloj de animación en reposo."""

import ctypes
from functools import lru_cache
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("PangoCairo", "1.0")
from gi.repository import Gio, GLib, Gtk, PangoCairo

ASSETS = Path(__file__).resolve().parent / "assets"


@lru_cache(maxsize=1)
def register_fonts():
    # Fontconfig solo modifica el proceso actual. No escribe en el perfil del usuario.
    fc = ctypes.CDLL("libfontconfig.so.1")
    fc.FcConfigGetCurrent.restype = ctypes.c_void_p
    fc.FcConfigAppFontAddFile.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
    fc.FcConfigAppFontAddFile.restype = ctypes.c_int
    config = fc.FcConfigGetCurrent()
    for path in (ASSETS / "fonts").glob("*.ttf"):
        if not fc.FcConfigAppFontAddFile(config, bytes(path)):
            raise RuntimeError(f"No se pudo cargar {path.name}")
    PangoCairo.FontMap.get_default().changed()


ACCOUNT_COLORS = {"codex-work": "#75dfbf", "codex-personal": "#b9a2ff"}


from workspace import PROFILES

for i, key in enumerate(PROFILES):
    ACCOUNT_COLORS.setdefault(key, ("#75dfbf", "#b9a2ff", "#86bcff", "#ffc881")[i % 4])


@lru_cache(maxsize=64)
def symbol(name, color=None):
    # GTK repinta los SVG «symbolic» como siluetas y cierra sus trazos.
    # BytesIcon conserva los contornos de Lucide y admite pantallas HiDPI.
    path = ASSETS / "icons" / ("codex.svg" if name in ACCOUNT_COLORS else f"{name}.svg")
    stroke = color or {
        **ACCOUNT_COLORS,
        "issue": "#88b6ff",
        "accessories-text-editor": "#c3a9ff",
        "window-close": "#a8acb6",
        "edit-find": "#a8acb6",
        "document-new": "#eff1f5",
    }.get(name, "#c9ccd4")
    svg = path.read_bytes().replace(b"currentColor", stroke.encode())
    return Gio.BytesIcon.new(GLib.Bytes.new(svg))


def motion(widget):
    return widget.get_settings().get_property("gtk-enable-animations")


def fade_in(widget):
    if not motion(widget):
        return
    start = GLib.get_monotonic_time()
    widget.set_opacity(0.35)

    def step(w, clock):
        t = max(0, min(1, (clock.get_frame_time() - start) / 165000))
        w.set_opacity(1 - 0.65 * (1 - t) ** 3)
        return t < 1

    widget.add_tick_callback(step)


class Selection(Gtk.Overlay):
    """Una lente se desplaza sobre tres botones. No cambia su área de clic."""

    def __init__(self, buttons):
        super().__init__()
        self.add(buttons)
        buttons.set_homogeneous(True)
        self.position = 0.0
        self.target = 0
        self.tick = None
        lens = Gtk.Box()
        lens.get_style_context().add_class("lens")
        self.add_overlay(lens)
        self.set_overlay_pass_through(lens, True)
        self.connect("get-child-position", self.allocate_lens)
        self.show_all()

    def allocate_lens(self, _, child, area):
        width = self.get_allocated_width()
        area.x = round(self.position * width / 3) + 2
        area.y = 2
        area.width = max(1, round(width / 3) - 4)
        area.height = max(1, self.get_allocated_height() - 4)
        return True

    def choose(self, index):
        if index == self.target:
            return
        if self.tick is not None:
            self.remove_tick_callback(self.tick)
            self.tick = None
        self.target = index
        if not self.get_mapped() or not motion(self):
            self.position = index
            self.queue_allocate()
            return
        origin = self.position
        start = GLib.get_monotonic_time()

        def step(_, clock):
            t = max(0, min(1, (clock.get_frame_time() - start) / 210000))
            self.position = origin + (index - origin) * (1 - (1 - t) ** 4)
            self.queue_allocate()
            if t == 1:
                self.tick = None
            return t < 1

        self.tick = self.add_tick_callback(step)

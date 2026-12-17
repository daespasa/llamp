import gi

from presentation import ACCOUNT_COLORS, symbol

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
import math
import os
from datetime import datetime
from pathlib import Path

from gi.repository import Gdk, GdkPixbuf, GLib, Gtk, Pango

__all__ = [
    "ROOT",
    "GLib",
    "Gdk",
    "GdkPixbuf",
    "Gtk",
    "Pango",
    "action",
    "add",
    "box",
    "button",
    "clear",
    "color",
    "context_menu",
    "form",
    "icon",
    "label",
    "quota_widget",
    "scroll",
    "separator",
    "styled",
]

ROOT = Path(__file__).resolve().parent


def styled(w, style):
    for name in style.split():
        w.get_style_context().add_class(name)
    return w


def box(vertical=False, spacing=0, style="", pad=0):
    w = Gtk.Box(
        orientation=(
            Gtk.Orientation.VERTICAL if vertical else Gtk.Orientation.HORIZONTAL
        ),
        spacing=spacing,
    )
    w.set_border_width(pad)
    return styled(w, style)


def add(container, widget, grow=False):
    container.pack_start(widget, grow, grow, 0)
    return widget


def label(text, style="", clip=False):
    w = Gtk.Label(label=text, xalign=0)
    if clip:
        w.set_ellipsize(Pango.EllipsizeMode.END)
        w.set_width_chars(1)
    return styled(w, style)


def icon(name, color=None):
    image = Gtk.Image.new_from_gicon(symbol(name, color), Gtk.IconSize.MENU)
    image.set_pixel_size(17)
    return image


def button(text, fn, glyph=None, tip=None, style=""):
    w = styled(Gtk.Button(), style)
    row = box(spacing=7)
    if glyph:
        add(row, icon(glyph))
    if text:
        add(row, label(text), True)
    w.add(row)
    if tip:
        w.set_tooltip_text(tip)
    if text or tip:
        w.get_accessible().set_name(text or tip)
    w.connect("clicked", lambda *_: fn())
    return w


def action(text, fn, glyph, shortcut="", style=""):
    w = button(None, fn, glyph, text, "action " + style)
    row = w.get_child()
    title = add(row, label(text), True)
    title.set_max_width_chars(32)
    title.set_ellipsize(Pango.EllipsizeMode.END)
    if shortcut:
        add(row, label(shortcut, "key-hint"))
    return w


def separator(container):
    return add(
        container, styled(Gtk.Separator(orientation=Gtk.Orientation.HORIZONTAL), "rule")
    )


def context_menu(anchor, event, items):
    """Los menús de terminal y pestaña comparten navegación nativa de teclado."""
    menu = styled(Gtk.Menu(), "context")
    for item in items:
        if not item:
            menu.append(Gtk.SeparatorMenuItem())
            continue
        name, glyph, shortcut, callback = item
        entry = Gtk.MenuItem()
        row = box(spacing=10)
        add(row, icon(glyph))
        add(row, label(name), True)
        if shortcut:
            add(row, label(shortcut, "key-hint"))
        entry.add(row)
        entry.get_accessible().set_name(name)
        entry.set_sensitive(callback is not None)
        if callback:
            entry.connect("activate", lambda _, fn=callback: fn())
        menu.append(entry)
    menu.attach_to_widget(anchor, None)
    menu.connect("selection-done", lambda m: GLib.idle_add(m.destroy))
    menu.show_all()
    if event:
        menu.popup_at_pointer(event)
    else:
        menu.popup_at_widget(
            anchor, Gdk.Gravity.SOUTH_WEST, Gdk.Gravity.NORTH_WEST, None
        )
    return menu


def clear(w):
    for child in w.get_children():
        w.remove(child)


def scroll(w):
    s = Gtk.ScrolledWindow()
    s.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
    s.add(w)
    return s


def color(code):
    c = Gdk.RGBA()
    c.parse(code)
    return c


def quota_ring(title, left, compact):
    if os.getenv("LLAMP_RENDERER") == "compact":
        from compact_terminal import quota_pixels

        side = 19 if compact else 32
        rgba = quota_pixels(compact, int(ACCOUNT_COLORS[title][1:], 16), left)
        image = GdkPixbuf.Pixbuf.new_from_bytes(
            GLib.Bytes.new(rgba), GdkPixbuf.Colorspace.RGB, True, 8, side, side, side * 4
        )
        return Gtk.Image.new_from_pixbuf(image)

    stroke = ACCOUNT_COLORS[title] if left is None or left >= 15 else "#ff9178"
    length = 2 * math.pi * 12
    arc = length * (left or 0) / 100
    svg = f"""<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32">
      <circle cx="16" cy="16" r="12" fill="none" stroke="#39404d" stroke-width="3"/>
      <circle cx="16" cy="16" r="12" fill="none" stroke="{stroke}" stroke-width="3"
        transform="rotate(-90 16 16)" stroke-dasharray="{arc} {length}"/>
    </svg>"""
    loader = GdkPixbuf.PixbufLoader.new_with_type("svg")
    loader.write(svg.encode())
    loader.close()
    ring = Gtk.Image.new_from_pixbuf(loader.get_pixbuf())
    if compact:
        ring.set_from_pixbuf(
            loader.get_pixbuf().scale_simple(19, 19, GdkPixbuf.InterpType.BILINEAR)
        )
    return ring


def quota_widget(title, sample, compact=True):
    stamp, windows = sample
    row = box(spacing=7)
    if compact:
        priority = {300: 0, 10080: 1}
        windows = sorted(windows, key=lambda w: (w[1] is None, priority.get(w[0], 2)))
    else:
        by_period = {window[0]: window for window in windows}
        windows = [
            by_period.get(period, (period, None, None)) for period in (300, 10080)
        ] + [w for w in windows if w[0] not in (300, 10080)]
    details = [title + " · cuota disponible"]
    if stamp:
        details.append(
            datetime.fromtimestamp(stamp).strftime("Lectura local %d/%m · %H:%M")
        )
    else:
        details.append("Sin lecturas recientes de Codex")
    for idx, (mins, left, reset) in enumerate(windows or [(0, None, None)]):
        period = {300: "5 h", 10080: "7 días", 0: "—"}.get(mins, str(mins) + " min")
        if not compact or idx == 0:
            add(row, quota_ring(title, left, compact))
        value = f"{left:.0f}%" if left is not None else "—"
        if compact and idx == 0:
            summary = (
                f"{period} · {value}" if left is not None else "Sin lectura vigente"
            )
            details[0] = f"{title} · {summary}"
        if not compact:
            desc = add(row, box(True))
            desc.set_size_request(46, -1)
            add(desc, label(value, "mono"))
            add(desc, label(period, "mini"))
        if reset:
            details.append(
                f"{period} · {value} · "
                + datetime.fromtimestamp(reset).strftime("Reinicio %d/%m %H:%M")
            )
    row.set_tooltip_text("\n".join(details))
    return row


def form(parent, title, fields, accept="Guardar"):
    dialog = Gtk.Dialog(title=title, transient_for=parent, modal=True)
    dialog.set_default_size(535, -1)
    dialog.get_style_context().add_class("editor")
    dialog.add_button("Cancelar", Gtk.ResponseType.CANCEL)
    dialog.add_button(accept, Gtk.ResponseType.OK).get_style_context().add_class(
        "suggested-action"
    )
    dialog.set_default_response(Gtk.ResponseType.OK)
    body = add(dialog.get_content_area(), box(True, 8, pad=18), True)
    values = []
    for name, value, kind in fields:
        add(body, label(name, "muted"))
        if kind == "long":
            view = Gtk.TextView(
                wrap_mode=Gtk.WrapMode.WORD_CHAR,
                left_margin=12,
                right_margin=12,
                top_margin=12,
                bottom_margin=12,
            )
            buf = view.get_buffer()
            buf.set_text(value)
            s = add(body, scroll(view), True)
            s.set_size_request(-1, 215)
            values.append(lambda b=buf: b.get_text(*b.get_bounds(), True).strip())
        elif isinstance(kind, list):
            combo = add(body, Gtk.ComboBoxText())
            for option in kind:
                combo.append_text(option)
            combo.set_active(kind.index(value) if value in kind else 0)
            values.append(combo.get_active_text)
        else:
            entry = add(body, Gtk.Entry(text=value, activates_default=True))
            values.append(lambda e=entry: e.get_text().strip())
    dialog.show_all()
    result = [fn() for fn in values] if dialog.run() == Gtk.ResponseType.OK else None
    dialog.destroy()
    return result

"""Verifica preferencias locales con el perfil temporal de Xvfb."""

from measure import sample
import os
import subprocess
import tempfile
from pathlib import Path
from smoke_commands import key, wait, spin, Window, load, prefs
from preferences import Preferences, LICENSES, revision
from widgets import Gtk, GLib, Gdk, ROOT
from workspace import save


def test(root):
    prefs()
    config = root / "settings.json"
    data = load(config)
    for project in data["projects"]:
        project["path"] = str(root)
    win = Window(None, data, lambda d: save(d, config))
    win.present()
    spin(lambda: win.active().has_focus())
    checked = []

    def respond():
        for dlg in Gtk.Window.list_toplevels():
            if isinstance(dlg, Preferences) and dlg.get_visible():
                assert dlg.stack.get_visible_child_name() == (
                    "about" if checked else "profile"
                )
                if os.getenv("SHOTS"):
                    w = dlg.get_window()
                    Gdk.pixbuf_get_from_window(
                        w, 0, 0, w.get_width(), w.get_height()
                    ).savev(
                        os.getenv("SHOTS")
                        + "/checked-settings"
                        + str(len(checked))
                        + ".png",
                        "png",
                        [],
                        [],
                    )
                if not checked:
                    dlg.name.set_text("Alex")
                    dlg.account.set_active_id("codex-personal")
                    dlg.size.set_value(16)
                    dlg.alerts.set_active(False)
                    dlg.response(Gtk.ResponseType.OK)
                else:
                    dlg.name.set_text("Discard")
                    dlg.response(Gtk.ResponseType.CANCEL)
                checked.append(True)
                return False
        return True

    try:
        assert win.profile == "codex-work"
        GLib.timeout_add(450, respond)
        key("ctrl+comma")
        spin(lambda: len(checked) == 1)
        assert win.user_label.get_text() == "Alex"
        sample("profile")
        assert win.profile == "codex-personal"
        assert load(config)["font"] == 16 and not load(config)["notifications"]
        GLib.timeout_add(450, respond)
        win.preferences(True)
        assert len(checked) == 2
        assert load(config)["nickname"] == "Alex"
        assert revision()
        sample("about")
        for path in LICENSES.values():
            assert (ROOT / "assets" / path).stat().st_size > 100
        print("Perfil, guardado, cancelación, créditos y licencias OK")
    finally:
        win.shutdown()
        win.destroy()


if __name__ == "__main__":
    assert (
        os.getenv("TERMY_XVFB_TEST")
        and os.getenv("DISPLAY")
        in subprocess.check_output(
            ["ps", "-C", "Xvfb", "-o", "args="], text=True
        ).split()
    )
    with tempfile.TemporaryDirectory() as d:
        test(Path(d))

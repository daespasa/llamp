"""Fresh Linux installation, Git preview, integrations and local project restore."""

from measure import sample
from pathlib import Path
from unittest.mock import patch
from widgets import Gtk, GLib
from termy import Window, prefs, load
from workspace import PROFILES, save
from smoke import spin
import integrations
import tempfile


def children(widget):
    yield widget
    if isinstance(widget, Gtk.Container):
        for child in widget.get_children():
            yield from children(child)


def test(root):
    prefs()
    config = root / "settings.json"
    data = load(config)
    assert data.pop("welcome") and list(PROFILES) == ["codex"]
    data["projects"][0]["path"] = str(root)
    for name in ("alpha", "beta"):
        (root / name / ".git").mkdir(parents=True)
    win = Window(None, data, lambda d: save(d, config))
    seen = []

    def respond():
        for dlg in Gtk.Window.list_toplevels():
            if not isinstance(dlg, Gtk.Dialog) or not dlg.get_visible():
                continue
            if dlg.get_title() == "Importar proyectos Git":
                choices = [w for w in children(dlg) if isinstance(w, Gtk.CheckButton)]
                seen.append(len(choices))
                for w in choices:
                    if w.get_label() == "alpha":
                        w.set_active(True)
                dlg.response(Gtk.ResponseType.OK)
                return False
            if dlg.get_title() == "Herramientas y cuentas" and any(
                isinstance(w, Gtk.Button)
                and w.get_accessible().get_name() == "Añadir herramienta local"
                for w in children(dlg)
            ):
                seen.append("tools")
                dlg.response(Gtk.ResponseType.CLOSE)
                return False
        return True

    with patch.object(integrations, "choose", return_value=[str(root)]), patch.object(
        win, "warn", return_value=True
    ):
        GLib.timeout_add(60, respond)
        win.import_git()
        assert (
            seen == [2]
            and len(win.projects) == 2
            and win.projects[1]["name"] == "alpha"
        )
        assert win.choose_vault()
        sample("git-vault")
        GLib.timeout_add(60, respond)
        win.integrations()
        assert seen[-1] == "tools"
        sample("providers")
    win.select(1)
    data["restore"] = True
    spin(lambda: win.count(1) == 1)
    win.shutdown()
    win.destroy()
    saved = load(config)
    assert len(saved["open_projects"]) == 2 and saved["vault"] == str(root)
    other = Window(None, saved, lambda _: None)
    assert other.index == 1 and other.count(0) == other.count(1) == 1
    other.present()
    tabs = [other.pages[i].get_nth_page(0).term for i in range(2)]
    spin(lambda: all(t.pid and t.prompt.line() == "" for t in tabs))
    assert tabs[0].pid != tabs[1].pid
    sample("restore")
    other.shutdown()
    other.destroy()
    print("Perfil nuevo, Git selectivo, cuentas, bóveda y restauración OK")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        test(Path(tmp))

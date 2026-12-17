"""Prueba las teclas reales en una pantalla Xvfb aislada con xdotool."""

from measure import sample
import os
import sqlite3
import subprocess
import tempfile
import time
from pathlib import Path
from unittest.mock import patch

from smoke import spin
from termy import SSH, Gtk, Window, load, prefs


def wait(ms=220):
    until = time.monotonic() + ms / 1000
    spin(lambda: time.monotonic() > until)


def key(*keys):
    subprocess.run(["xdotool", "key", *keys], check=True)
    wait()


def drag_device(win):
    win.open_device(dict(name="Test", target="lab", port=""), ["/bin/cat"])
    t = win.active()
    spin(lambda: t.pid)
    wait(400)

    def mouse(*args):
        subprocess.run(["xdotool", *map(str, args)], check=True)
        wait(180)

    def move(w):
        x, y = w.translate_coordinates(win, 10, 10)
        _, x0, y0 = win.get_window().get_origin()
        mouse("mousemove", x0 + x, y0 + y)

    move(win.tree.get_children()[-1])
    mouse("mousedown", 1)
    mouse("mousemove_relative", 30, 10)
    assert win.dragging_ssh and win.index == SSH
    move(win.drop_rows.get_children()[1])
    mouse("mousemove_relative", 5, 0)
    mouse("mouseup", 1)
    wait()
    assert win.index == 0 and win.active() == t and not t.done and not win.dragging_ssh


def test(folder):
    prefs()
    data = load(folder / "data.json")
    project = folder / "sample"
    project.mkdir()
    for item in data["projects"]:
        item["path"] = str(project)
    (project / "package.json").write_text(
        '{"scripts":{"build":"vite build","dev":"vite"}}'
    )
    (project / "compose.yml").write_text("services:\n  api:\n    image: test")
    with patch.dict(os.environ, {"XDG_DATA_HOME": str(folder), "HOME": str(folder)}):
        w = Window(None, data, lambda _: None)
        w.present()
        try:
            t = w.active()
            p = t.prompt
            spin(lambda: p.line() == "" and t.has_focus())

            def type_text(s):
                subprocess.run(["xdotool", "type", "--delay", "4", s], check=True)
                wait()

            type_text("printf termy-test; echo")
            key("Return")
            spin(lambda: len(p.blocks) > 0)
            assert p.blocks[0][3] == "termy-test", p.blocks
            type_text("sleep .2; false")
            key("Return")
            spin(lambda: len(p.blocks) == 2)
            assert p.blocks[0][1] == 1 and p.blocks[0][2] >= 150
            sample("blocks")
            key("ctrl+r")
            spin(lambda: w.pop and w.pop.get_visible())
            type_text("prtf")
            key("Return")
            spin(lambda: p.line() == "printf termy-test; echo")
            sample("history")
            key("ctrl+u")
            type_text("docker compose logs -f a")
            spin(lambda: p.ghost.get_visible())
            key("Right")
            assert p.line() == "docker compose logs -f api", p.line()
            sample("completion")
            key("ctrl+u")
            type_text("npm run ")
            key("Tab")
            spin(lambda: w.pop and w.pop.get_visible())
            key("Down")
            key("Return")
            assert p.line() == "npm run dev", p.line()
            sample("scripts")
            key("ctrl+u")
            key("ctrl+p")
            type_text("npm run build")
            key("Return")
            spin(lambda: p.line() == "npm run build")
            sample("palette")
            key("ctrl+u")
            key("ctrl+shift+e")
            assert w.palette.mode == "blocks" and w.pop.get_visible()
            key("Escape")
            spin(lambda: w.pop is None)
            type_text("vi -u NONE -n")
            key("Return")
            spin(lambda: not p.foreground())
            key("ctrl+p", "ctrl+r", "Tab", "Right", "Escape")
            assert w.pop is None and not p.ghost.get_visible()
            key("Escape")
            type_text(":q!")
            key("Return")
            spin(lambda: p.line() == "")
            print("Bash, sugerencias, historial, paleta y bloques OK", flush=True)
            with patch(
                "assistant_ui.form",
                return_value=["Verificar", "printf uno > log\nprintf dos >> log"],
            ):
                w.palette.flow()
            wait()
            database = folder / "termy/commands.sqlite3"
            assert database.stat().st_mode & 0o077 == 0
            with sqlite3.connect(database) as db:
                flow = db.execute("select name,body from flows").fetchone()
            with patch.object(Gtk.Dialog, "run", return_value=3):
                w.palette.flow(*flow)
            spin(lambda: w.active().done)
            assert (project / "log").read_text() == "unodos"
            sample("workflow")
            with (
                patch.object(w, "launch") as start,
                patch("assistant_ui.form", side_effect=[None, ["failure"]]),
            ):
                w.palette.explain("test")
                start.assert_not_called()
                w.palette.explain("test")
                assert start.call_args.kwargs["prompt"].endswith("failure")
                sample("explain")
            fake = folder / "codex-work"
            fake.write_text("#!/bin/sh\nprintf 'Press enter to confirm\\n'\nsleep 1\n")
            fake.chmod(0o700)
            with patch.object(w, "notify_agent") as notify:
                w.run([str(fake)], "Agente simulado")
                spin(lambda: w.active().done)
                calls = [c.args[1] for c in notify.call_args_list]
                assert any("atención" in msg for msg in calls), calls
                assert any("terminado" in msg for msg in calls)
                sample("alerts")
            drag_device(w)
            print("Arrastre SSH OK", flush=True)
            sample("ssh")
            print("Avisos simulados OK", flush=True)
            print("Flujos y revisión antes de enviar OK", flush=True)
        finally:
            w.shutdown()
            w.destroy()


if __name__ == "__main__":
    displays = subprocess.check_output(
        ["ps", "-C", "Xvfb", "-o", "args="], text=True
    ).split()
    if not os.getenv("TERMY_XVFB_TEST") or os.getenv("DISPLAY") not in displays:
        raise SystemExit("Ejecuta esta prueba en Xvfb.")
    with tempfile.TemporaryDirectory() as d:
        test(Path(d))

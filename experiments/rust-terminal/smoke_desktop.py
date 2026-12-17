"""Drive the real Rust desktop on a private Xvfb with Openbox."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from PIL import ImageGrab
from bench import x, wait_for, sample


def run(home, binary, images):
    env = dict(
        HOME=str(home),
        PATH="/usr/bin:/bin",
        LANG="C.UTF-8",
        DISPLAY=os.environ["DISPLAY"],
        XAUTHORITY=os.environ["XAUTHORITY"],
        XDG_CONFIG_HOME=str(home / ".config"),
    )
    projects = []
    for group, name in [
        ("Desarrollo", "Llamp"),
        ("Desarrollo", "Atlas"),
        ("Infraestructura", "Observabilidad"),
        ("Infraestructura", "Laboratorio"),
        ("Personal", "Notas"),
        ("Personal", "Archivo"),
    ]:
        (home / name).mkdir()
        projects.append(dict(name=name, path=str(home / name), group=group))
    for folder in ("src", "tests", "docs"):
        (home / "Notas" / folder).mkdir()
    for file in ("README.md", "Cargo.toml", "Cargo.lock"):
        (home / "Notas" / file).touch()
    (home / ".sudo_as_admin_successful").touch()
    (home / ".hushlogin").touch()
    config = home / ".config/termy/workspace.json"
    config.parent.mkdir(parents=True)
    config.write_text(
        json.dumps(dict(projects=projects, selected=0, nickname="Alex", all_tabs=True))
    )
    saved = config.read_bytes()
    (home / ".bashrc").write_text(r"""
PS1='\[\e[38;2;122;223;191m\]\W\[\e[0m\] ❯ '
echo "$$" >> "$HOME/start"
probe() { echo "$$ $COLUMNS ${PWD##*/}" > "$HOME/check"; }
""")
    # Only the temporary work and personal wrappers may run.
    tools = home / ".local/bin"
    tools.mkdir(parents=True)
    for name in ("codex-work", "codex-personal"):
        wrapper = tools / name
        wrapper.write_text('#!/bin/sh\necho "${0##*/}" > "$HOME/account"\n')
        wrapper.chmod(0o700)
    wm = subprocess.Popen(
        ["openbox", "--sm-disable", "--startup", "/usr/bin/touch .wm-ready"],
        cwd=home,
        env={
            **env,
            "XDG_DATA_DIRS": os.getenv("XDG_DATA_DIRS", "/usr/share"),
            "PATH": os.environ["PATH"],
            "LD_LIBRARY_PATH": os.getenv("LD_LIBRARY_PATH", ""),
        },
    )
    app = None
    try:
        wait_for(wm, (home / ".wm-ready").exists, 15)
        app = subprocess.Popen([binary, "desktop"], env=env, cwd=home)
        wait_for(app, lambda: (home / "start").exists())
        time.sleep(0.4)
        win = x("search", "--onlyvisible", "--name", "^Llamp( Rust)?$").splitlines()[0]
        x("windowactivate", "--sync", win)

        def geometry():
            return dict(
                line.split("=", 1)
                for line in x("getwindowgeometry", "--shell", win).splitlines()
            )

        def click(px, py, button=1):
            x("mousemove", "--window", win, px, py, "click", button)
            time.sleep(0.12)

        def key(*keys):
            x("key", "--delay", "28", *keys)
            time.sleep(0.08)

        def probe():
            file = home / "check"
            file.unlink(missing_ok=True)
            x("type", "probe")
            key("Return")
            wait_for(app, lambda: file.exists() and file.read_text().strip())
            pid, cols, name = file.read_text().strip().split()
            return int(pid), int(cols), name

        def shot(name):
            if images:
                images.mkdir(parents=True, exist_ok=True)
                g = geometry()
                left, top, w, h = [int(g[k]) for k in ("X", "Y", "WIDTH", "HEIGHT")]
                ImageGrab.grab(xdisplay=env["DISPLAY"]).crop(
                    (left, top, left + w, top + h)
                ).save(images / (name + ".png"))
            print(name, sample(app.pid)[0], "MiB")

        def drag(px, py, dx, dy):
            x("mousemove", "--window", win, px, py, "mousedown", 1)
            time.sleep(0.15)
            try:
                x("mousemove_relative", "--", dx, dy)
                time.sleep(0.15)
            finally:
                x("mouseup", 1)

        first, cols, name = probe()
        assert name == "Llamp"
        shot("workspace")
        original = geometry()
        drag(620, 22, 32, 24)
        wait_for(app, lambda: geometry()["X"] != original["X"])
        drag(1298, 798, 32, 24)
        wait_for(app, lambda: int(geometry()["WIDTH"]) > 1300)
        x("windowsize", "--sync", win, 1300, 800)
        time.sleep(0.4)
        click(60, 211)
        second, _, name = probe()
        assert name == "Atlas" and second != first
        key("F2", "ctrl+u")
        x("type", "Servidor local")
        key("Return")
        click(320, 22)
        assert probe()[0] == first
        click(25, 22)
        assert probe()[1] > cols
        key("ctrl+b")
        assert probe()[1] == cols
        key("ctrl+k")
        x("type", "notas")
        key("Return")
        assert probe()[2] == "Notas"
        click(220, 108)
        click(60, 775)
        shot("sessions")
        click(320, 22, 3)
        shot("context")
        key("Down", "Return")
        wait_for(app, lambda: (home / "account").exists())
        assert (home / "account").read_text().strip() == "codex-work"
        time.sleep(0.25)
        assert probe()[2] == "Notas"
        (home / "account").unlink()
        click(320, 22, 3)
        key("Down", "Down", "Return")
        wait_for(app, lambda: (home / "account").exists())
        assert (home / "account").read_text().strip() == "codex-personal"
        time.sleep(0.25)
        assert probe()[2] == "Notas"
        click(96, 22)
        key("Return")
        assert probe()[2] == "Notas"
        key("ctrl+shift+t")
        fifth, _, name = probe()
        assert name == "Notas"
        key("ctrl+l")
        x("type", "ls --color=always")
        key("Return")
        shot("five")
        key("alt+n")
        shot("five-menu")
        key("Escape")
        click(1250, 22)
        wait_for(app, lambda: geometry()["WIDTH"] == "1700")
        time.sleep(0.7)
        shot("five-maximized")
        click(1644, 22)
        wait_for(app, lambda: geometry()["WIDTH"] == "1300")
        x("windowsize", "--sync", win, 740, 720)
        time.sleep(0.2)
        click(136, 22)
        assert probe()[0] != fifth
        click(218, 22)
        assert probe()[0] == fifth
        x("windowsize", "--sync", win, 1300, 800)
        time.sleep(0.2)
        key("ctrl+shift+w", "Down", "Return")
        click(320, 22, 2)
        key("Down", "Return")
        assert probe()[2] == "Notas"
        key("ctrl+shift+w", "Down", "Return")
        assert probe()[2] == "Notas"
        click(1250, 22)
        wait_for(app, lambda: geometry()["WIDTH"] == "1700")
        shot("maximized")
        click(1644, 22)
        wait_for(app, lambda: geometry()["WIDTH"] == "1300")
        click(1210, 22)
        wait_for(
            app,
            lambda: "Iconic"
            in subprocess.check_output(["xprop", "-id", win, "WM_STATE"], text=True),
        )
        x("windowactivate", win)
        time.sleep(0.3)
        assert probe()[2] == "Notas"
        for width in (740, 1040, 1440):
            x("windowsize", "--sync", win, width, 720)
            time.sleep(0.2)
            shot(f"width-{width}")
        click(1420, 22)
        key("Escape")
        assert probe()[2] == "Notas"
        click(1420, 22)
        key("Down", "Return")
        assert app.wait(timeout=4) == 0
        assert config.read_bytes() == saved
        print("Desktop OK")
    finally:
        for process in (app, wm):
            if process and process.poll() is None:
                process.terminate()
                process.wait(timeout=5)


if __name__ == "__main__":
    if (
        not os.environ.get("DISPLAY")
        or os.environ["DISPLAY"]
        not in subprocess.check_output(
            ["ps", "-C", "Xvfb", "-o", "args="], text=True
        ).split()
    ):
        raise SystemExit("Run under xvfb-run on a private display")
    with tempfile.TemporaryDirectory() as tmp:
        run(
            Path(tmp),
            Path(sys.argv[1]).resolve(),
            Path(sys.argv[2]) if len(sys.argv) > 2 else None,
        )

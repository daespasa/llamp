"""Black-box checks of the Rust desktop. Only runs on a private Xvfb."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import psutil
from PIL import ImageGrab
from bench import x, wait_for, sample

SHOTS = Path("target/parity/screens")
SHELL = r"""
PS1='\W ❯ '
probe_input() { printf 'line=%s' "$READLINE_LINE" > "$HOME/input"; }
bind -x '"\C-g":probe_input'

echo "$$" >> "$HOME/start"
probe() { echo "$$ $COLUMNS ${PWD##*/}" > "$HOME/check"; }
marker() { printf 'HISTORY_NEEDLE\n'; }
"""


class Desktop:
    def __init__(self, home, binary):
        self.home = home
        self.binary = binary
        self.app = None
        self.env = dict(
            HOME=str(home),
            TMPDIR=str(home),
            PATH=str(home / ".local/bin") + ":/usr/bin:/bin",
            LANG="C.UTF-8",
            DISPLAY=os.environ["DISPLAY"],
            XAUTHORITY=os.environ["XAUTHORITY"],
            XDG_CONFIG_HOME=str(home / ".config"),
            XDG_DATA_HOME=str(home / ".local/share"),
            XDG_CACHE_HOME=str(home / ".cache"),
            XDG_RUNTIME_DIR=str(home),
            DBUS_SESSION_BUS_ADDRESS="unix:path=/nonexistent",
            NO_AT_BRIDGE="1",
        )
        self.tools = home / ".local/bin"
        self.tools.mkdir(parents=True)
        for file in [".hushlogin", ".sudo_as_admin_successful"]:
            (home / file).touch()
        self.workspace = home / ".config/termy/workspace.json"
        self.profile = "llamp" if binary.name == "llamp" else "llamp-lab"
        self.settings = home / ".config" / self.profile / "workspace.json"
        self.workspace.parent.mkdir(parents=True)
        self.projects = []
        for name in ("Atlas", "Llamp", "Notas"):
            (home / name).mkdir()
            self.projects.append(
                dict(
                    name=name,
                    group="Personal" if name == "Notas" else "Desarrollo",
                    path=str(home / name),
                    agents=[],
                )
            )
        self.config = dict(projects=self.projects, selected=0, font=12, nickname="Alex")
        (home / ".bashrc").write_text(SHELL)

    def launch(self, existing=False):
        if not existing:
            self.workspace.write_text(json.dumps(self.config))
            self.original = self.workspace.read_bytes()
        self.app = subprocess.Popen(
            [self.binary] if self.profile == "llamp" else [self.binary, "desktop"],
            cwd=self.home,
            env=self.env,
        )

        def window():
            r = subprocess.run(
                ["xdotool", "search", "--onlyvisible", "--name", "^Llamp( Rust)?$"],
                text=True,
                stdout=subprocess.PIPE,
            )
            if r.stdout.strip():
                self.win = r.stdout.splitlines()[0]
                return True
            return False

        self.wait(window, seconds=15)
        x("windowactivate", "--sync", self.win)
        time.sleep(0.45)

    def wait(self, condition, seconds=6):
        wait_for(self.app, condition, seconds)

    def key(self, *keys):
        x("key", "--delay", "22", *keys)
        time.sleep(0.10)

    def type(self, text):
        x("type", "--delay", "6", "--", text)
        time.sleep(0.12)

    def run(self, cmd):
        self.type(cmd)
        self.key("Return")

    def click(self, px, py, button=1, n=1):
        x(
            "mousemove",
            "--window",
            self.win,
            px,
            py,
            "click",
            "--repeat",
            n,
            "--delay",
            75,
            button,
        )
        time.sleep(0.12)

    def drag(self, x1, y1, x2, y2):
        x("mousemove", "--window", self.win, x1, y1, "mousedown", 1)
        time.sleep(0.07)
        try:
            x("mousemove", "--window", self.win, x2, y2)
            time.sleep(0.12)
        finally:
            x("mouseup", 1)
        time.sleep(0.15)

    def read(self, name):
        f = self.home / name
        self.wait(lambda: f.exists() and f.read_text().strip())
        return f.read_text().strip()

    def saved(self, check):
        # The profile is replaced atomically. Wait for the requested revision.
        self.wait(lambda: self.settings.exists() and check(native(self)))

    def probe(self):
        (self.home / "check").unlink(missing_ok=True)
        self.run("probe")
        pid, cols, name = self.read("check").split()
        return int(pid), int(cols), name

    def put(self, value, fmt="UTF8_STRING"):
        cmd = ["xclip", "-selection", "clipboard", "-t", fmt, "-in"]
        subprocess.run(
            cmd, input=value.encode() if isinstance(value, str) else value, check=True
        )
        time.sleep(0.1)

    def get(self, primary=False):
        return subprocess.check_output(
            ["xclip", "-selection", "primary" if primary else "clipboard", "-out"],
            timeout=4,
        ).decode()

    def screenshot(self, name=""):
        g = dict(
            v.split("=", 1)
            for v in x("getwindowgeometry", "--shell", self.win).splitlines()
        )
        a, b, w, h = [int(g[k]) for k in ("X", "Y", "WIDTH", "HEIGHT")]
        pic = ImageGrab.grab(xdisplay=self.env["DISPLAY"]).crop((a, b, a + w, b + h))
        if name:
            pic.save(SHOTS / (name + ".png"))
            print(name, sample(self.app.pid)[0], "MiB", flush=True)
        return pic

    def close_status(self, timeout=4):
        try:
            return self.app.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            proc = psutil.Process(self.app.pid)

            def states():
                return [
                    Path(f"/proc/{proc.pid}/task/{t.id}/wchan").read_text().strip()
                    for t in proc.threads()
                ]

            print(
                "Pending shutdown",
                proc.status(),
                [c.name() for c in proc.children()],
                states(),
                flush=True,
            )
            raise

    def stop(self):
        if self.app and self.app.poll() is None:
            # Some scenarios deliberately leave several tabs open. After
            # SIGTERM the shell still has to handle SIGHUP and write its last
            # history entry. Do not remove the disposable HOME underneath it.
            children = psutil.Process(self.app.pid).children(recursive=True)
            self.app.terminate()
            self.app.wait(timeout=5)
            deadline = time.monotonic() + 5
            while children:
                _, remaining = psutil.wait_procs(children, timeout=0.05)
                children = []
                for process in remaining:
                    try:
                        if process.status() != psutil.STATUS_ZOMBIE:
                            children.append(process)
                    except psutil.NoSuchProcess:
                        pass
                if children and time.monotonic() > deadline:
                    raise RuntimeError(f"Fixture processes still alive: {children}")
        if hasattr(self, "original"):
            assert self.workspace.read_bytes() == self.original


def terminal(d):
    d.launch()
    first, cols, name = d.probe()
    assert name == "Atlas"
    d.run("marker")
    d.key("ctrl+shift+f")
    d.type("history_needle")
    d.key("Return", "ctrl+shift+c")
    assert d.get() == "HISTORY_NEEDLE"
    d.screenshot("search")
    d.key("Escape")
    d.put("printf '%s' 'Espai · València' > \"$HOME/utf\"")
    d.key("ctrl+shift+v")
    assert not (d.home / "utf").exists()
    d.key("Return")
    assert d.read("utf") == "Espai · València"
    d.key("ctrl+shift+d")
    time.sleep(0.3)
    second, half, name = d.probe()
    assert second != first and half < cols * 0.6 and name == "Atlas"
    d.click(450, 120)
    assert d.probe()[0] == first
    d.click(1000, 120)
    assert d.probe()[0] == second
    d.screenshot("split")
    d.key("ctrl+shift+w", "Down", "Return")
    time.sleep(0.3)
    assert d.probe() == (first, cols, "Atlas")
    d.key("ctrl+equal")
    assert d.probe()[1] < cols
    d.key("ctrl+0")
    assert d.probe()[1] == cols
    d.key("ctrl+l")
    d.run("marker")
    d.drag(262, 81, 393, 81)
    assert d.get(True) == "HISTORY_NEEDLE"
    d.click(334, 80, 1, 2)
    d.key("ctrl+shift+c")
    assert d.get() == "HISTORY_NEEDLE"
    d.key("ctrl+shift+a", "ctrl+shift+c")
    assert "HISTORY_NEEDLE" in d.get()
    d.key("ctrl+shift+w", "Down", "Return")
    assert d.close_status() == 0


def preferences(d):
    d.config["welcome"] = True
    d.launch()
    d.screenshot("welcome")
    d.key("Escape")
    assert d.probe()[2] == "Atlas"
    native = d.settings
    d.wait(native.is_file)
    assert not json.loads(native.read_text())["welcome"]
    d.key("ctrl+comma", "ctrl+a")
    d.type("Nova")
    d.key(
        "Tab",
        "Tab",
        "Right",
        "Tab",
        "Tab",
        "Tab",
        "Right",
        "Tab",
        "space",
        "Tab",
        "space",
    )
    d.screenshot("preferences")
    d.key("ctrl+s")
    d.wait(lambda: json.loads(native.read_text())["nickname"] == "Nova")
    saved = json.loads(native.read_text())
    assert (
        saved["nickname"] == "Nova" and saved["restore"] and not saved["notifications"]
    )
    assert saved["font"] == 13 and saved["accent"] == "Cielo"
    d.click(93, 22)
    d.key("End", "Return", "ctrl+a")
    d.type("Descartar")
    d.key("Escape")
    assert json.loads(native.read_text())["nickname"] == "Nova"
    d.key("F1")
    d.screenshot("help")
    d.key("Escape")
    d.click(68, 211)
    assert d.probe()[2] == "Llamp"
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    assert d.close_status() == 0
    assert len(json.loads(native.read_text())["open_projects"]) == 2
    count = len((d.home / "start").read_text().splitlines())
    d.launch(existing=True)
    assert d.probe()[2] == "Llamp"
    assert len((d.home / "start").read_text().splitlines()) == count + 2
    d.key("ctrl+Tab")
    assert d.probe()[2] == "Atlas"
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    assert d.close_status() == 0


def background(d):
    d.launch()
    first = d.probe()
    d.click(1280, 22)
    d.key("Down", "Down", "Return")

    def visible():
        return (
            subprocess.run(
                ["xdotool", "search", "--onlyvisible", "--name", "^Llamp( Rust)?$"],
                stdout=subprocess.DEVNULL,
            ).returncode
            == 0
        )

    d.wait(lambda: not visible())
    assert d.app.poll() is None
    r = subprocess.run([d.binary, "desktop"], cwd=d.home, env=d.env, timeout=4)
    assert r.returncode == 0
    d.wait(visible)
    time.sleep(0.25)
    assert d.probe() == first
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    assert d.close_status() == 0


def native(d):
    return json.loads(d.settings.read_text())


def projects(d):
    d.launch()
    first = d.probe()
    d.click(60, 177, 3)
    d.key("Return", "ctrl+a")
    d.type("Orion")
    d.key("Tab", "Tab")
    d.type("API de pruebas")
    d.key("Tab", "Tab", "Right", "Tab", "Right", "Tab", "Return")
    d.key("ctrl+a")
    d.type("Revisor")
    d.key("Tab")
    d.type("demo-model")
    d.key("Tab", "Right", "Tab")
    d.type("Comprueba los cambios")
    d.key("ctrl+s")
    d.screenshot("project-edit")
    d.key("ctrl+s")
    d.wait(lambda: d.settings.exists() and native(d)["projects"][0]["name"] == "Orion")
    p = native(d)["projects"][0]
    assert (
        p["name"] == "Orion"
        and p["color"] == "blue"
        and p["icon"] == "utilities-terminal"
    ), p
    assert p["agents"][0]["effort"] == "high" and p["agents"][0]["name"] == "Revisor"
    assert d.probe() == first
    d.click(60, 177, 3)
    d.key("Return")
    d.key(*(["Tab"] * 7), "Return", "ctrl+a")
    d.type("No guardar")
    d.key("ctrl+s", "Escape")
    assert native(d)["projects"][0]["agents"][0]["name"] == "Revisor"
    d.click(60, 177, 3)
    d.key("Down", "Return")
    d.wait(lambda: native(d)["favorites"] == [0])
    d.click(51, 146)
    d.wait(lambda: native(d)["collapsed"] == ["Favoritos"])
    d.screenshot("favorites")
    d.key("ctrl+k")
    d.type("pruebas")
    d.key("Return")
    assert d.probe() == first
    d.click(220, 108)
    (d.home / "Site").mkdir()
    d.click(222, 66)
    d.key("Return")
    d.type(str(d.home / "Site"))
    d.key("ctrl+s")
    assert d.probe()[2] == "Site"
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    assert d.app.wait(timeout=5) == 0


def discovery(d):
    repos = d.home / "repos"
    for name in ("uno", "dos", "node_modules/oculto"):
        (repos / name / ".git").mkdir(parents=True)
    (repos / "enlace").symlink_to(repos / "uno")
    d.launch()
    d.click(222, 66)
    d.key("Down", "Return")
    d.type(str(repos))
    d.screenshot("git-consent")
    d.key("Escape")
    assert not d.settings.exists()
    d.click(222, 66)
    d.key("Down", "Return")
    d.type(str(repos))
    d.key("ctrl+s")
    time.sleep(0.6)
    d.screenshot("git-results")
    d.type("dos")
    d.key("space", "ctrl+s")
    d.saved(lambda w: len(w["projects"]) == 4)
    assert [p["name"] for p in native(d)["projects"]] == [
        "Atlas",
        "Llamp",
        "Notas",
        "dos",
    ]
    d.key("ctrl+k")
    d.type("dos")
    d.key("Return")
    assert d.probe()[2] == "dos"
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    assert d.app.wait(timeout=5) == 0


def fixture(d, name, body):
    path = d.tools / name
    path.write_text("#!/bin/sh\nset -eu\n" + body + "\n")
    path.chmod(0o700)


def agents(d):
    body = """exec /usr/bin/python3 -c 'import json,sys,os; json.dump(sys.argv[1:]+[os.getcwd()],open(os.environ["HOME"]+"/args","w"))' "$(basename "$0")" "$@" """
    for name in ("codex-personal", "codex-work"):
        fixture(d, name, body)
    prompt = 'Review "changes" $(touch "$HOME/escaped")\nSecond line'
    d.projects[0]["agents"] = [
        dict(name="Revisor", model="demo", effort="high", prompt=prompt)
    ]
    d.launch()
    prev = d.probe()

    def read_call():
        invocation = json.loads(d.read("args"))
        (d.home / "args").unlink()
        time.sleep(0.25)
        assert invocation[-1] == str(d.home / "Atlas")
        return invocation[:-1]

    d.key("alt+n")
    d.screenshot("new-session")
    d.key("Down", "Right", "Down", "Return")
    assert read_call() == ["codex-personal"]
    d.key("alt+1")
    assert read_call() == [
        "codex-work",
        "--model",
        "demo",
        "-c",
        "developer_instructions=" + json.dumps(prompt),
        "-c",
        'model_reasoning_effort="high"',
    ]
    assert not (d.home / "escaped").exists()
    d.click(64, 68)
    d.key("Down", "Down", "Down", "Return")
    assert read_call() == ["codex-work", "resume"]
    d.click(64, 68, 3)
    d.key("Down", "Return")
    assert read_call() == ["codex-personal"]
    assert prev == d.probe()
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    d.close_status()
    assert native(d)["default_account"] == "codex-work"


def quotas(d):
    from datetime import datetime, timezone

    current = datetime.now(timezone.utc)
    for name in ("codex-personal", "codex-work"):
        fixture(d, name, 'echo "$(basename "$0")" >> "$HOME/selected"')

    def event(folder, pct, expired=False):
        root = d.home / folder / "sessions" / current.strftime("%Y/%m/%d")
        root.mkdir(parents=True, exist_ok=True)
        reset = int(time.time())
        payload = dict(
            type="token_count",
            rate_limits=dict(
                primary=dict(
                    window_minutes=300,
                    used_percent=pct,
                    resets_at=reset + (300 if not expired else -300),
                ),
                secondary=dict(
                    window_minutes=10080, used_percent=18, resets_at=reset + 900
                ),
            ),
        )
        (root / "quota.jsonl").write_text(
            json.dumps(
                dict(timestamp=current.isoformat(), type="event_msg", payload=payload)
            )
            + "\n"
        )

    event(".codex", 90)
    event(".codex-personal", 47, True)
    d.launch()

    def has(pic, color):
        return color in set(pic.crop((180, 710, 234, 746)).getdata())

    pic = d.screenshot("quota-rings")
    work_low, work, personal = (255, 145, 120), (121, 223, 191), (184, 154, 252)
    assert has(pic, work_low) and not has(pic, personal)
    # The work week follows its 5 h window in the same slot.
    time.sleep(4.8)
    d.wait(lambda: has(d.screenshot(), work), seconds=2)
    d.click(221, 725, 5)
    assert has(d.screenshot("quota-personal-week"), personal)
    time.sleep(5.2)
    assert has(d.screenshot(), personal)  # paused while reading the tooltip
    d.click(221, 725, 4)
    assert has(d.screenshot(), work)
    d.click(221, 725)
    d.screenshot("quota-details")
    event(".codex", 56)
    d.key("Up", "Return")
    time.sleep(0.25)
    d.key("Escape")
    assert has(d.screenshot(), (121, 223, 191))
    d.click(28, 726, 3)
    d.key("Down", "Return")
    assert d.read("selected") == "codex-personal"
    time.sleep(0.2)
    d.click(28, 726)
    d.wait(lambda: d.read("selected").splitlines() == ["codex-personal", "codex-work"])
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    d.close_status()


def notices(d):
    fixture(d, "notify-send", 'echo "$*" >> "$HOME/alerts"')
    fixture(
        d,
        "codex-work",
        r"""
printf 'Starting...\n'
while [ ! -f "$HOME/permission" ]; do sleep .04; done
printf 'Would you like to run a task?\n'
while [ ! -f "$HOME/answer" ]; do sleep .04; done
printf '\007\007Done.\n'
""",
    )
    d.launch()
    first = d.probe()
    d.click(28, 726)
    d.key("ctrl+Tab")
    assert d.probe() == first
    d.click(60, 775)
    (d.home / "permission").touch()
    d.wait(lambda: (d.home / "alerts").exists())
    assert "solicita" in d.read("alerts")

    def bell():
        return (243, 197, 117) in set(
            d.screenshot().crop((180, 165, 240, 270)).getdata()
        )

    d.wait(bell)
    d.screenshot("agent-alert")
    d.click(118, 146)
    assert bell()
    d.click(200, 146)
    assert not bell()
    d.click(44, 146)
    (d.home / "answer").touch()
    d.wait(lambda: "terminado" in d.read("alerts"))
    assert len(d.read("alerts").splitlines()) == 2
    d.screenshot("agent-complete")
    assert bell()
    d.key("ctrl+Tab")
    d.wait(lambda: not bell())
    d.key("ctrl+shift+w")
    assert first == d.probe()
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    d.close_status()
    d.config["notifications"] = False
    d.settings.unlink()
    (d.home / "permission").unlink()
    (d.home / "answer").unlink()
    (d.home / "alerts").unlink()
    d.launch()
    d.click(28, 726)
    d.key("ctrl+Tab")
    d.click(60, 775)
    (d.home / "permission").touch()
    d.wait(bell)
    assert not (d.home / "alerts").exists()
    (d.home / "answer").touch()
    time.sleep(0.45)
    assert not (d.home / "alerts").exists() and bell()
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    d.close_status()


def blocks(d):
    fixture(d, "codex-work", r'''printf "%s" "$1" > "$HOME/explained"''')
    d.launch()
    d.run("printf alpha; echo")
    d.run("sleep .16; false")
    time.sleep(0.28)
    d.run(" echo PRIVATE")
    d.key("ctrl+shift+e")
    d.screenshot("command-blocks")
    d.key("Return", "Return")
    assert d.get() == "sleep .16; false", d.get()
    d.key("Escape", "Down", "Return", "Down", "Return")
    assert d.get() == "alpha", repr(d.get())
    d.screenshot("command-output")
    d.key("Down", "Return")
    d.screenshot("review-error")
    assert not (d.home / "explained").exists()
    d.key("Escape")
    assert not (d.home / "explained").exists()
    d.key("Return", "ctrl+a")
    d.type("example")
    d.key("ctrl+s")
    assert d.read("explained").endswith("\nexample")
    assert "alpha" not in d.read("explained")
    time.sleep(0.3)
    d.run("seq 1 40000")
    time.sleep(0.95)
    d.key("ctrl+shift+e", "Return", "Down", "Return")
    lines = d.get().splitlines()
    assert len(lines) == 300 and lines[-1] == "40000", lines[-4:]
    d.key("Escape", "Escape")
    d.run("printf attached")
    d.key("ctrl+shift+e", "Return", "Down", "Return")
    assert d.get() == "attached", d.get()
    d.key("Escape", "Escape", "ctrl+shift+q", "Home", "Down", "Return")
    d.close_status()


def inspect_line(d):
    (d.home / "input").unlink(missing_ok=True)
    d.key("ctrl+g")
    return d.read("input").removeprefix("line=")


def history_db(d):
    return d.home / ".local/share" / d.profile / "commands.sqlite3"


def commands(d):
    import sqlite3

    with (d.home / "Atlas/package.json").open("w") as manifest:
        json.dump(
            {"scripts": {"build": "touch SHOULD_NOT_RUN", "dev": "echo demo"}}, manifest
        )
    d.launch()
    d.run("echo HIDDEN_TOKEN")
    d.run(" echo ignored")
    d.run("printf localA")
    d.wait(lambda: history_db(d).exists())
    with sqlite3.connect(history_db(d)) as db:

        def rows():
            return db.execute("SELECT project,cmd FROM history ORDER BY cmd").fetchall()

        d.wait(lambda: len(rows()) > 0)
        assert rows() == [(str(d.home / "Atlas"), "printf localA")], rows()
        d.key("ctrl+r")
        d.type("prtf")
        d.screenshot("command-history")
        d.key("Return")
        assert inspect_line(d) == "printf localA"
        d.key("ctrl+u", "ctrl+p")
        d.type("npm run build")
        d.screenshot("palette-scripts")
        d.key("Return")
        assert inspect_line(d) == "npm run build"
        assert not (d.home / "Atlas/SHOULD_NOT_RUN").exists()
        d.key("ctrl+u", "ctrl+p")
        d.type("Notas")
        d.key("Return")
        time.sleep(0.25)
        d.run("echo localB")
        d.wait(lambda: len(rows()) == 2)
        assert (str(d.home / "Notas"), "echo localB") in rows(), rows()
        d.key("ctrl+r", "Return")
        assert inspect_line(d) == "echo localB"
        d.key("ctrl+u", "ctrl+p")
        d.type("borrar historial")
        d.key("Return", "Escape")
        assert len(rows()) == 2
        d.key("ctrl+p")
        d.type("borrar historial")
        d.key("Return", "ctrl+s")
        d.wait(lambda: len(rows()) == 1)
        assert rows()[0][1] == "printf localA"
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    d.close_status()


def completion(d):
    (d.home / "Atlas/package.json").write_text(
        json.dumps({"scripts": {"build": "echo", "dev": "echo"}})
    )
    (d.home / "Atlas/compose.yaml").write_text(
        "services:\n  api:\n    image: localhost/test\n"
    )
    d.launch()
    d.type("docker compose logs -f a")
    time.sleep(0.28)
    d.screenshot("ghost")
    d.key("Right")
    assert inspect_line(d) == "docker compose logs -f api"
    d.key("ctrl+u")
    d.type("npm run ")
    d.key("Tab")
    time.sleep(0.2)
    d.screenshot("complete-choices")
    d.key("Down", "Return")
    assert inspect_line(d) == "npm run dev"
    d.key("ctrl+u")
    d.run("echo projecthistory")
    d.type("echo proje")
    time.sleep(0.3)
    d.key("Right")
    assert inspect_line(d) == "echo projecthistory"
    d.key("ctrl+u")
    d.type(" echo proj")
    time.sleep(0.2)
    d.key("Right")
    assert inspect_line(d) == " echo proj"
    d.key("ctrl+u")
    (d.home / "Atlas/simplefile").touch()
    d.type("ls simplef")
    d.key("Tab")
    time.sleep(0.2)
    assert inspect_line(d).startswith("ls simplefile")
    d.key("ctrl+u")
    d.run("vi -u NONE -n")
    time.sleep(0.4)
    d.key("ctrl+p", "ctrl+r", "Tab", "Right", "Escape", "Escape")
    d.type(":q!")
    d.key("Return")
    time.sleep(0.3)
    assert d.probe()[2] == "Atlas"
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    d.close_status()


def palette(d, query):
    d.key("ctrl+shift+p")
    d.type(query)
    time.sleep(0.2)
    d.key("Return")


def workflows(d):
    import sqlite3

    d.launch()
    first = d.probe()
    palette(d, "nuevo flujo")
    d.type("Quickfix")
    d.key("Tab")
    d.put("printf first > result\nfalse\nprintf wrong >> result")
    d.key("ctrl+v", "ctrl+s")
    time.sleep(0.25)
    result = d.home / "Atlas/result"
    with sqlite3.connect(history_db(d)) as db:

        def rows():
            return db.execute("SELECT name, body FROM flows").fetchall()

        assert rows() and rows()[0][0] == "Quickfix", rows()
        palette(d, "Quickfix")
        d.screenshot("workflow-review")
        d.key("Escape")
        assert not result.exists()
        palette(d, "Quickfix")
        d.key("ctrl+Return")
        d.wait(lambda: result.exists())
        time.sleep(0.25)
        assert result.read_text() == "first"
        d.key("ctrl+shift+w")
        assert d.probe() == first
        palette(d, "Quickfix")
        d.key("Return", "ctrl+a")
        d.type("Quickbuild")
        d.key("Tab", "ctrl+a")
        d.type("export TOKEN=bad")
        d.key("ctrl+s")
        time.sleep(0.2)
        assert rows()[0][0] == "Quickfix"
        d.key("ctrl+a")
        d.type("echo test")
        d.key("ctrl+s")
        time.sleep(0.2)
        assert rows() == [("Quickbuild", "echo test")], rows()
        palette(d, "Quickbuild")
        d.key("Down", "Return", "Escape")
        assert rows()
        d.key("Return", "ctrl+s")
        d.wait(lambda: not rows())
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    d.close_status()


def fake_ssh(d):
    (d.home / ".ssh").mkdir()
    (d.home / ".ssh/config").write_text("""
    Host = "lab" lab2 !skip * ?multi -option
    Host LAB
    HostName not-an-alias
    Match exec "touch ran"
    """)
    for cmd in ("ssh", "sftp"):
        fixture(
            d,
            cmd,
            r"""
name=$(basename "$0")
printf '%s\n' "$@" >> "$HOME/$name.args"
printf "%s\n" "$$" >> "$HOME/$name.starts"
printf 'Demo session\n'
while read -r line; do
    if test "$line" = exit; then exit 0; fi
    echo "$$ $line" > "$HOME/reply"
done""",
        )


def devices(d):
    fake_ssh(d)
    d.config["restore"] = True
    d.launch()
    first = d.probe()
    d.click(203, 776)
    d.screenshot("device-list")
    d.key("Down", "Return", "Down", "Down", "Return")
    d.key("ctrl+a")
    d.type("Test host")
    d.key("Tab")
    d.type("QA cluster")
    d.key("Tab", "Right", "Tab", "Right", "Tab", "Tab")
    d.type("2222")
    d.key("Tab")
    d.type("Infra")
    d.key("Tab")
    d.type("Server")
    d.key("Tab", "space", "Tab")
    d.type("Linux")
    d.key("Tab")
    d.type("24.04")
    d.key("Tab")
    d.type("8GB")
    d.key("Tab")
    d.type("staging")
    d.key("Tab")
    d.type("2024-02-29")
    d.key("Tab")
    d.type("2027-02-29")
    d.key("ctrl+s")
    d.screenshot("device-validation")
    d.key("ctrl+a")
    d.type("2028-02-29")
    d.key("ctrl+s")
    d.saved(lambda w: len(w["devices"]) == 1)
    item = native(d)["devices"][0]
    assert item["id"] == "alias:lab" and item["os"] == "Linux", item
    assert item["pin"] and item["name"] == "Test host" and item["port"] == "2222"
    assert (
        item["review"] == "2028-02-29"
        and item["specs"] == "8GB"
        and item["tags"] == "staging"
    )
    d.type("staging")
    d.key("Return", "Down", "Down", "Down", "Return")
    d.saved(lambda w: w["devices"][0]["projects"] == [str(d.home / "Atlas")])
    d.key("Down", "Return")
    d.screenshot("device")
    d.key("Return")
    assert d.read("ssh.args").splitlines() == ["-p", "2222", "--", "lab"]
    d.screenshot("device-independent")
    d.run("hello")
    assert d.read("reply") == d.read("ssh.starts") + " hello"
    assert not (d.home / "ran").exists()
    d.key("ctrl+shift+s", "Down", "Return", "Down", "Return")
    assert d.read("sftp.args").splitlines() == ["-P", "2222", "--", "lab"]
    d.key("ctrl+shift+w", "Down", "Return", "ctrl+shift+w", "Down", "Return")
    assert first == d.probe()
    d.key("ctrl+shift+s", "Return")
    d.type("IPv6")
    d.key("Tab", "Tab", "Tab", "Tab")
    d.type("user@::1")
    d.key("ctrl+s")
    d.saved(lambda w: len(w["devices"]) == 2)
    d.type("IPv6")
    d.key("Return", "Down", "Return")
    d.wait(lambda: len(d.read("sftp.args").splitlines()) == 6)
    assert d.read("sftp.args").splitlines()[-2:] == ["--", "user@[::1]"]
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    d.close_status()
    d.launch(existing=True)
    time.sleep(0.4)
    assert (
        len(d.read("ssh.starts").splitlines()) == 1
        and len(d.read("sftp.starts").splitlines()) == 2
    )
    assert d.probe()[2] == "Atlas"
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    d.close_status()


def move_device(d):
    fake_ssh(d)
    d.launch()
    d.key("ctrl+shift+s", "Down", "Return", "Return")
    pid = d.read("ssh.starts")

    def check(word):
        (d.home / "reply").unlink(missing_ok=True)
        d.run(word)
        assert d.read("reply") == pid + " " + word
        assert d.read("ssh.starts") == pid

    check("first")
    drop(d, [d.workspace], 530, 342, accept=False)
    check("rejected")
    before = d.screenshot()
    d.drag(320, 22, 78, 115)
    moved = d.screenshot("device-moved")
    assert (
        before.crop((12, 166, 200, 193)).tobytes()
        != moved.crop((12, 166, 200, 193)).tobytes()
    )
    check("attached")
    d.click(521, 22, 3)
    d.key("Down", "Return")
    check("detached")
    picture = d.screenshot()
    assert (
        before.crop((12, 166, 200, 193)).tobytes()
        == picture.crop((12, 166, 200, 193)).tobytes()
    )
    d.click(320, 22, 3)
    d.key("Return")
    d.type("Notas")
    d.key("Return")
    check("attached2")
    d.drag(320, 22, 58, 115)
    check("independent")
    picture = d.screenshot()
    assert (
        before.crop((12, 166, 200, 193)).tobytes()
        == picture.crop((12, 166, 200, 193)).tobytes()
    )
    d.drag(66, 215, 120, 157)
    check("fromsession")
    assert (
        before.crop((12, 166, 200, 193)).tobytes()
        != d.screenshot().crop((12, 166, 200, 193)).tobytes()
    )
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    d.close_status()


def device_shortcuts(d):
    fake_ssh(d)
    d.config["devices"] = [
        dict(
            name="Primary",
            target="lab",
            id="alias:lab",
            pin=True,
            projects=[str(d.home / "Atlas")],
        )
    ]
    d.launch()
    d.click(64, 177)
    d.key("Up", "Up", "Return", "ctrl+s")
    d.saved(lambda w: len(w["devices"]) == 2)
    assert (
        len(native(d)["devices"]) == 2 and native(d)["devices"][1]["id"] != "alias:lab"
    )
    d.type("Copia")
    d.key("Return", "Up", "Return")
    d.screenshot("confirm-device")
    d.key("Escape")
    assert len(native(d)["devices"]) == 2
    d.key("Return", "ctrl+s")
    d.wait(lambda: len(native(d)["devices"]) == 1)
    assert native(d)["devices"][0]["id"] == "alias:lab"
    d.key("Escape", "alt+n")
    d.screenshot("linked-devices")
    d.key("Down", "Down", "Down", "Down", "Return")
    assert d.read("ssh.args").splitlines() == ["--", "lab"]
    d.screenshot("remote-footer")
    d.key("ctrl+shift+w", "Down", "Return")
    palette(d, "SFTP Primary")
    assert d.read("sftp.args").splitlines() == ["--", "lab"]
    d.key("ctrl+shift+w", "Down", "Return", "ctrl+shift+s")
    d.type("lab2")
    d.key("Return", "Up", "Return")
    d.saved(lambda w: w["hidden_hosts"] == ["lab2"])
    d.type("alias ocultos")
    d.key("Return")
    d.saved(lambda w: w["hidden_hosts"] == [])
    d.key("Escape", "ctrl+shift+q", "Home", "Down", "Return")
    d.close_status()


def pick(d, name):
    d.key("ctrl+shift+o")
    d.key("ctrl+a")
    d.type(str(name))
    d.key("Return")
    time.sleep(0.13)


def file_view(d):
    root = d.home / "Atlas"
    sub = root / "src"
    sub.mkdir()
    fn = sub / "hello's world.js"
    content = "// Función de prueba\nconst status = 'Listo';\nfunction start() {\n    return status;\n}\n"
    fn.write_text(content)
    (root / "ignore").symlink_to(sub)
    (root / "README.md").write_text(
        "# Proyecto de muestra\n\n- **Uno**\n- Más \x60comandos\x60\n> Nota local"
    )
    (root / ".test").write_text("oculto")
    (root / "query.sql").write_text(
        "SELECT * FROM projects WHERE active = true;\n" * 30000 + "UltimaLinea"
    )
    (root / "other.bin").write_bytes(b"abc\0def")
    (root / "too-big.txt").write_bytes(b"a" * (2 * 1024 * 1024 + 1))
    d.launch()
    original = d.probe()
    d.click(128, 22)
    d.key("Right")
    d.screenshot("file-tree")
    d.click(117, 174)
    d.key("ctrl+c")
    assert d.get() == content
    d.screenshot("file-javascript")
    d.key("Escape")
    d.drag(114, 174, 484, 355)
    assert inspect_line(d) == "'" + str(fn).replace("'", "'\\''") + "'"
    d.key("ctrl+u")
    d.click(94, 105)
    d.type("readme")
    d.key("Return", "ctrl+shift+c")
    assert d.get() == (root / "README.md").read_text()
    md = d.screenshot("file-markdown")
    d.key("m")
    assert md.tobytes() != d.screenshot().tobytes()
    d.key("Escape")
    d.click(95, 105)
    d.key("ctrl+u", "ctrl+h")
    d.type(".test")
    d.key("Return", "ctrl+c")
    assert d.get() == "oculto"
    d.key("Escape", "ctrl+shift+l")
    pick(d, "query.sql")
    d.key("ctrl+f")
    d.type("UltimaLinea")
    d.screenshot("file-find")
    d.key("Escape", "ctrl+c")
    assert d.get() == (root / "query.sql").read_text()
    d.key("Escape")
    for f in ("other.bin", "too-big.txt", "ignore"):
        if f == "ignore":
            (root / "link.txt").symlink_to(fn)
            f = "link.txt"
        pick(d, f)
        d.key("ctrl+c")
        assert d.get() == str(root / f)
        d.key("Escape")
    assert d.probe() == original


def file_graphics(d):
    from PIL import Image

    root = d.home / "Atlas"
    colors = [(220, 56, 40), (30, 176, 77)]
    images = [Image.new("RGB", (500, 300), c) for c in colors]
    formats = ["png", "jpg", "gif", "webp", "bmp", "tiff", "ico"]
    (root / "demo.svg").write_text(
        '<svg xmlns="http://www.w3.org/2000/svg" width="500" height="300"><rect width="500" height="300" fill="#dc3828"/></svg>'
    )
    for ext in formats:
        images[0].save(root / ("demo." + ext))
    images[0].save(root / "demo.pdf", save_all=True, append_images=images[1:])
    d.launch()

    def color_matches(c):
        shot = d.screenshot()
        p = shot.getpixel((shot.width // 2, shot.height // 2))
        return all(abs(a - b) < 10 for a, b in zip(p, c))

    for ext in [*formats, "svg", "pdf"]:
        pick(d, "demo." + ext)
        d.wait(lambda: color_matches(colors[0]))
    d.screenshot("file-pdf")
    d.key("Right")
    d.wait(lambda: color_matches(colors[1]))
    a = d.screenshot()
    d.key("ctrl+equal")
    assert a.tobytes() != d.screenshot().tobytes()
    d.key("Left")
    d.key("ctrl+shift+t")
    assert d.probe()[2] == "Atlas"
    d.key("ctrl+shift+w", "Down", "Return")
    d.probe()
    time.sleep(0.5)
    d.screenshot("file-after-close")
    closed = sample(d.app.pid)[0]
    for _ in range(2):
        pick(d, "demo.pdf")
        d.wait(lambda: color_matches(colors[0]))
        d.key("Escape")
    assert sample(d.app.pid)[0] < closed + 2.5
    print("Cerrado de nuevo", sample(d.app.pid)[0], "MiB")


def drop(d, files, tx, ty, accept=True, after=None):
    """Offer real local file URIs over Xdnd and complete the selection handshake."""
    from Xlib import X, display, protocol
    from select import select

    geometry = dict(
        v.split("=", 1) for v in x("getwindowgeometry", "--shell", d.win).splitlines()
    )
    data = "\r\n".join(f.as_uri() for f in files).encode() + b"\r\n"
    from contextlib import closing

    with closing(display.Display()) as conn:
        target = conn.create_resource_object("window", int(d.win))
        source = conn.screen().root.create_window(1, 1, 1, 1, 0, X.CopyFromParent)
        atom = conn.intern_atom
        uri = atom("text/uri-list")
        selection = atom("XdndSelection")
        source.set_selection_owner(selection, X.CurrentTime)

        def send(name, items):
            target.send_event(
                protocol.event.ClientMessage(
                    window=target,
                    client_type=atom(name),
                    data=(32, [source.id, *items]),
                )
            )
            conn.flush()

        px, py = int(geometry["X"]) + tx, int(geometry["Y"]) + ty
        send("XdndEnter", [5 << 24, uri, 0, 0])
        send("XdndPosition", [0, px << 16 | py, 0, atom("XdndActionCopy")])
        while conn.pending_events() or select([conn], [], [], 3)[0]:
            e = conn.next_event()
            if e.type == X.SelectionRequest:
                assert e.selection == selection and e.target == uri
                if after:
                    after()
                e.requestor.change_property(e.property, uri, 8, data)
                e.requestor.send_event(
                    protocol.event.SelectionNotify(
                        time=e.time,
                        requestor=e.requestor,
                        selection=selection,
                        target=uri,
                        property=e.property,
                    )
                )
                conn.flush()
            elif e.type == X.ClientMessage and e.client_type == atom("XdndStatus"):
                allowed = bool(e.data[1][1] & 1)
                assert allowed == accept, (allowed, accept)
                if not allowed:
                    send("XdndLeave", [0, 0, 0, 0])
                    return
                send("XdndDrop", [0, 0, 0, 0])
            elif e.type == X.ClientMessage and e.client_type == atom("XdndFinished"):
                assert bool(e.data[1][1] & 1) == (after is None)
                time.sleep(0.15)
                return
        raise AssertionError("El arrastre no terminó")


def file_drop(d):
    target = d.home / "Archive '$(touch FLAG)'.txt"
    target.write_text("Texto de la vista previa")
    other = d.home / "demo.md"
    other.write_text("# Llamp")
    d.launch()
    drop(d, [target, other], 450, 118)
    assert (
        inspect_line(d)
        == "'" + str(target).replace("'", "'\\''") + "' '" + str(other) + "'"
    )
    assert not (d.home / "Atlas/FLAG").exists()
    d.key("ctrl+u")
    drop(d, [target], 104, 293)
    d.key("ctrl+c")
    assert d.get() == target.read_text()
    d.key("Escape")
    assert not inspect_line(d)
    d.run("cat >/dev/null")
    drop(d, [other], 841, 351, accept=False)
    d.key("ctrl+c")
    d.key("ctrl+shift+d")
    drop(d, [other], 324, 312)
    assert inspect_line(d) == "'" + str(other) + "'"
    d.key("ctrl+u")
    drop(d, [other], 343, 230, after=lambda: d.key("ctrl+Tab"))
    assert not inspect_line(d)
    d.key("ctrl+Tab")
    assert not inspect_line(d)
    d.screenshot("files-drag")


def image_attach(d):
    from PIL import Image
    from io import BytesIO

    saved = BytesIO()
    original = Image.new("RGB", (367, 203), (41, 172, 198))
    original.save(saved, format="PNG")
    for name in ("codex-work", "codex-personal"):
        fixture(
            d,
            name,
            r"""
        printf '%s\n' "$(basename "$0")" "$PWD" "$@" > "$HOME/attachment"
        read -r stop
        """,
        )
    d.projects[0]["agents"] = [
        dict(name="Diseño", model="vision", effort="low", prompt="Revisa las capturas")
    ]
    d.launch()
    start = d.probe()
    d.put(saved.getvalue(), "image/png")
    d.key("ctrl+alt+v")
    d.screenshot("image-preview")
    call = d.home / "attachment"
    d.key("ctrl+Return")
    d.screenshot("image-review")
    d.key("Escape")
    assert not call.exists()
    d.click(1245, 65)
    d.key("Down", "Right", "ctrl+s")
    args = d.read("attachment").splitlines()
    assert args[:4] == ["codex-work", str(d.home / "Atlas"), "--model", "vision"], args
    assert args[-2] == "--image"
    path = Path(args[-1])
    assert path.is_file() and path.stat().st_mode & 0o077 == 0
    assert Image.open(path).convert("RGB").tobytes() == original.tobytes()
    d.key("Return")
    d.wait(lambda: not path.exists())
    d.key("ctrl+shift+w")
    assert d.probe() == start
    call.unlink()
    src = d.home / "Atlas" / "local.png"
    src.write_bytes(saved.getvalue())
    pick(d, "local.png")
    # Replace the source while the user is viewing the original pixels.
    src.write_bytes(b"lost file")
    d.key("ctrl+Return", "Right", "ctrl+s")
    args = d.read("attachment").splitlines()
    assert args[:3] == ["codex-personal", str(d.home / "Atlas"), "--image"]
    path = Path(args[-1])
    assert Image.open(path).convert("RGB").tobytes() == original.tobytes()
    d.key("ctrl+shift+w", "Down", "Return")
    d.wait(lambda: not path.exists())
    assert src.read_bytes() == b"lost file"
    assert d.probe() == start
    call.unlink()
    d.put("this is not an image")
    d.key("ctrl+alt+v")
    d.screenshot("image-no-data")
    d.key("Escape")
    assert d.probe() == start and not call.exists()


def inline_images(d):
    from PIL import Image

    root = d.home / "Atlas"
    source = Image.new("RGB", (150, 80), (238, 143, 12))
    source.save(root / "probe.png")
    imgcat = Path(__file__).resolve().parents[2] / "scripts/imgcat"
    (root / "imgcat").write_bytes(imgcat.read_bytes())
    # DCS q, palette in percentages, 10 bands of 6 pixels and explicit size.
    (root / "graphic").write_bytes(
        b'\x1bP0;0;0q"1;1;135;60#5;2;0;100;0'
        + b"-".join([b"!135~"] * 10)
        + b"\x1b\\\r\n"
    )
    d.launch()
    orange = (238, 143, 12)
    green = (0, 255, 0)

    def count(color):
        pic = d.screenshot()
        return sum(n for n, v in pic.getcolors(100000) if v[:3] == color)

    d.run("sh imgcat probe.png")
    d.wait(lambda: count(orange) == 150 * 80)
    d.run("cat graphic")
    d.wait(lambda: count(green) == 135 * 60)
    d.run("llamp-img -w 28 probe.png")
    d.wait(lambda: count(orange) > 50000)
    d.screenshot("terminal-inline")
    d.run("seq 1 800")
    d.wait(lambda: count(green) == 0)
    d.key("shift+Home")
    d.wait(lambda: count(green) == 135 * 60)
    d.screenshot("terminal-inline-history")
    d.key("ctrl+shift+t")
    assert count(green) == 0
    d.key("ctrl+shift+w", "Down", "Return")
    d.wait(lambda: count(green) == 135 * 60)
    d.key("shift+End")
    d.run("printf '\\033[3J\\033[2J\\033[H'")
    d.key("shift+Home")
    assert count(orange) == count(green) == 0
    assert d.probe()[2] == "Atlas"


def local_tools(d):
    (d.home / ".config/gh").mkdir()
    (d.home / ".config/glab-cli").mkdir()
    (d.home / ".config/gh/hosts.yml").write_text(
        "github.com:\n    user: octo-local\n    oauth_token: fake-do-not-copy\n"
    )
    (d.home / ".config/glab-cli/config.yml").write_text(
        "hosts:\n  gitlab.com:\n    username: fox-local\n"
    )
    body = r"""printf '%s\n' "$(basename "$0")" "$PWD" "$@" > "$HOME/invoke"
    echo "Demo CLI" """
    for name in ("gh", "glab", "acli", "codex-work", "claude", "my assistant"):
        fixture(d, name, body)
    d.launch()
    start = d.probe()
    call = d.home / "invoke"

    def action(name, *keys):
        palette(d, "Herramientas y cuentas")
        time.sleep(0.25)
        d.type(name)
        d.key("Return", *keys)

    def verify(binary, *args):
        line = d.read("invoke").splitlines()
        assert line == [binary, str(d.home / "Atlas"), *args], line
        call.unlink()
        d.key("ctrl+shift+w")
        assert d.probe() == start

    palette(d, "Herramientas y cuentas")
    time.sleep(0.2)
    d.screenshot("tools-catalog")
    assert not call.exists()
    d.type("GitHub")
    d.key("Return", "Down", "Down", "Return")
    d.screenshot("tools-github-confirm")
    assert not call.exists()
    d.key("Escape", "Return", "ctrl+s")
    verify("gh", "auth", "switch")
    action("GitLab", "Down", "Down", "Down", "Return")
    verify("glab", "mr", "list")
    action("Jira", "Down", "Return")
    verify("acli", "jira", "auth", "login", "--web")
    action("Abrir claude")
    verify("claude")
    action("herramienta local")
    d.type("~/no-such-exe")
    d.key("ctrl+s")
    assert not call.exists()
    d.key("ctrl+a")
    d.type("~/.local/bin/my assistant")
    d.key("Tab")
    d.type("Auxiliar")
    d.key("ctrl+s")
    d.saved(lambda w: len(w["manual"]) == 1)
    assert native(d)["manual"] == [
        dict(path=str(d.tools / "my assistant"), name="Auxiliar")
    ]
    assert "fake-do-not-copy" not in json.dumps(native(d))
    d.type("abrir auxiliar")
    d.key("Return")
    verify("my assistant")
    action("quitar auxiliar", "ctrl+s")
    d.saved(lambda w: not w["manual"])
    assert (d.tools / "my assistant").exists()
    fixture(d, "codex-personal", body)
    d.type("actualizar")
    d.key("Return")
    time.sleep(0.2)
    d.type("codex-personal")
    d.key("Return")
    verify("codex-personal", "login")


def obsidian(d):
    from urllib.parse import parse_qs, urlsplit

    root = d.home / "Vault"
    folder = root / "demo"
    folder.mkdir(parents=True)
    (folder / "Estado.md").write_text("# Estado\nProyecto")
    target = folder / "Nota #1 + á.md"
    content = "## Mis tareas\n- Revisar los cambios"
    target.write_text(content)
    other = root / "outside.md"
    other.write_text("# Otra carpeta")
    (folder / "link.md").symlink_to(other)
    (folder / "ignore.txt").write_text("otra")
    d.projects[0]["notesFolder"] = "demo"
    fixture(d, "xdg-open", 'printf "%s" "$1" > "$HOME/url"')
    d.launch()
    start = d.probe()
    d.key("ctrl+shift+n")
    d.type(str(root))
    d.key("Return")
    time.sleep(0.25)
    d.saved(lambda w: w["vault"] == str(root))
    d.screenshot("obsidian-project")
    d.type("outside")
    d.key("Return", "ctrl+u")
    d.type("Nota")
    d.key("Return", "ctrl+c")
    assert d.get() == content
    assert not (d.home / "url").exists()
    d.screenshot("obsidian-note")
    d.key("ctrl+Return")
    parts = urlsplit(d.read("url"))
    assert (
        parts.scheme == "obsidian"
        and parts.netloc == "open"
        and parse_qs(parts.query) == {"path": [str(target)]}
    )
    d.key("Escape", "ctrl+u", "Return")
    time.sleep(0.25)
    d.type("outside")
    d.key("Return", "ctrl+c")
    assert d.get() == other.read_text()
    d.key("Escape", "Escape")
    assert d.probe() == start
    palette(d, "Conectar Obsidian")
    d.key("Down", "Down", "Return", "ctrl+s")
    d.saved(lambda w: w["vault"] is None)
    assert target.read_text() == content and other.exists()
    assert d.probe() == start


def jira(d):
    root = d.home / "Atlas"
    subprocess.run(
        ["git", "init", "-q", "-b", "feature/ABC-75-review"],
        cwd=root,
        env=d.env,
        check=True,
    )
    fixture(d, "xdg-open", 'echo "$1" > "$HOME/url"')
    fixture(
        d,
        "acli",
        r"""
printf "%s\n" "$@" > "$HOME/jira-query"
case "$*" in *Slow*)
  printf '%s' "$$" > "$HOME/search-pid"
  exec sleep 15
esac
echo '{"issues":[{"key":"ABC-75","self":"https://demo.atlassian.net/rest/test","fields":{"summary":"Probar la interfaz","status":{"name":"En curso"},"priority":{"name":"Alta"},"assignee":{"displayName":"Alex"},"description":"internal fixture"}},{"key":"../unsafe"}]}'
""",
    )
    d.launch()
    start = d.probe()
    call = d.home / "jira-query"
    d.key("ctrl+shift+j")
    time.sleep(0.25)
    assert not call.exists()
    d.screenshot("jira-branch")
    d.key("Tab", "space", "ctrl+s")
    args = d.read("jira-query").splitlines()
    assert args[:5] == [
        "jira",
        "workitem",
        "search",
        "--jql",
        "key = ABC-75 AND sprint in openSprints() ORDER BY updated DESC",
    ], args
    d.screenshot("jira-results")
    d.key("Return", "Return")
    assert d.get() == "ABC-75"
    d.key("Down", "Return")
    url = "https://demo.atlassian.net/browse/ABC-75"
    assert d.get() == url and not (d.home / "url").exists()
    d.screenshot("jira-issue")
    d.key("Down", "Return")
    assert d.read("url") == url
    call.unlink()
    d.key("Escape", "Escape", "Tab", "Tab", "Tab", "ctrl+a")
    d.type('bad" OR title')
    d.key("ctrl+s")
    assert not call.exists()
    d.key("ctrl+a")
    d.type("Slow")
    d.key("ctrl+s")
    pid = int(d.read("search-pid"))
    d.key("Escape", "Escape")
    d.wait(lambda: not Path(f"/proc/{pid}").exists())
    assert d.probe() == start
    # A configured reader must not run when its approved hash is missing.
    call.unlink()
    script = root / "reader"
    script.write_text("demo")
    (d.workspace.parent / "connections.json").write_text(
        json.dumps(dict(host="invalid.test", reader=str(script), sha256="wrong"))
    )
    d.key("ctrl+shift+j", "ctrl+s")
    time.sleep(0.2)
    d.screenshot("jira-rejected")
    assert not call.exists()
    d.key("Escape")
    assert d.probe() == start


def browser(d):
    exercise_browser(d, False)


def browser_panel(d):
    exercise_browser(d, True)


def exercise_browser(d, embedded):
    import http.server
    import threading

    # No automatic D-Bus service activation. In particular, a real portal
    # would try to mount a FUSE filesystem inside the throwaway home.
    config = d.home / "dbus.conf"
    config.write_text(
        """<busconfig><type>session</type><auth>EXTERNAL</auth><listen>unix:tmpdir=/tmp</listen>
        <policy context="default"><allow send_destination="*"/><allow receive_sender="*"/>
        <allow own="*"/><allow user="*"/></policy></busconfig>"""
    )
    bus = subprocess.Popen(
        [
            "dbus-daemon",
            "--config-file=" + str(config),
            "--nofork",
            "--print-address=1",
            "--address=unix:path=" + str(d.home / "session-bus"),
        ],
        env=d.env,
        stdout=subprocess.PIPE,
        text=True,
    )
    d.env["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().strip()
    assert d.env["DBUS_SESSION_BUS_ADDRESS"]
    seen = []

    class Page(http.server.BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_GET(self):
            seen.append(self.path)
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            self.wfile.write(b"""<html><title>Local page</title>
            <body style="background:#13151a;color:#a7e7ce;font:22px sans-serif">
            <h1>Local page</h1><a href="/two">Next</a>
            <script>window.open('/popup','_blank');</script></body></html>""")

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Page)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        base = f"127.0.0.1:{server.server_port}"
        d.env["PRIVATE_TEST_SENTINEL"] = "no-transfer"
        d.launch()

        def browsers():
            return [
                p
                for p in psutil.Process(d.app.pid).children()
                if p.name() == "llamp-browser"
            ]

        def focus():
            return x("getwindowname", x("getactivewindow"))

        def address():
            d.key("ctrl+l", "ctrl+c")
            return d.get()

        assert "libgtk" not in Path(f"/proc/{d.app.pid}/maps").read_text()
        if embedded:
            first = d.probe()
            d.key("ctrl+shift+b")
            d.run(base + "/panel")
            d.wait(lambda: "/panel" in seen, 15)
            d.wait(lambda: len(browsers()) == 1)
            helper = browsers()[0]
            assert "PRIVATE_TEST_SENTINEL" not in helper.environ()
            assert "LLAMP_XEMBED_SOCKET" in helper.environ()
            assert len(helper.cmdline()) == 1
            time.sleep(0.55)
            assert x("getactivewindow") == str(d.win)
            d.screenshot("web-panel")
            d.click(410, 180)
            inside = d.probe()
            assert inside[0] == first[0] and 35 < inside[1] < first[1]
            d.drag(824, 200, 721, 200)
            assert d.probe()[1] < inside[1]
            d.click(718, 200, 1, 2)
            assert d.probe() == inside
            d.click(1060, 65)
            d.wait(lambda: x("getwindowfocus", "-f") != str(d.win))
            assert address() == "http://" + base + "/panel"
            d.run(base + "/next")
            d.wait(lambda: "/next" in seen)
            d.click(340, 140)
            assert d.probe() == inside
            d.key("ctrl+comma")
            d.screenshot("panel-settings")
            d.key("Escape")
            assert d.probe() == inside
            x("windowsize", "--sync", d.win, 980, 600)
            time.sleep(0.4)
            assert d.probe()[1] < inside[1]
            d.screenshot("panel-small")
            x("windowsize", "--sync", d.win, 1300, 800)
            time.sleep(0.35)
            d.click(1060, 65)
            assert address() == "http://" + base + "/next"
            d.key("ctrl+w")
            d.wait(lambda: not browsers())
            time.sleep(0.3)
            assert d.probe() == first
            d.screenshot("panel-closed")
            assert "/popup" not in seen
            d.key("ctrl+shift+b", "Return")
            d.wait(lambda: len(browsers()) == 1)
            time.sleep(0.4)
            browsers()[0].kill()
            d.wait(lambda: not browsers())
            time.sleep(0.4)
            d.key("Escape")
            d.click(450, 130)
            assert d.probe() == first
            d.key("ctrl+shift+q", "Down", "Return")
            assert d.close_status() == 0
            return
        d.key("ctrl+shift+b")
        d.run("file:///etc/hosts")
        assert not browsers()
        d.key("ctrl+a")
        d.type(base + "/one")
        d.key("Tab", "Tab", "Return")
        d.wait(lambda: "/one" in seen, 15)
        d.wait(lambda: "Navegador" in focus())
        assert len(browsers()) == 1
        helper = browsers()[0]
        assert "PRIVATE_TEST_SENTINEL" not in helper.environ()
        assert len(helper.cmdline()) == 1
        assert helper.environ().get("WEBKIT_DISABLE_DMABUF_RENDERER") == "1"
        assert address() == "http://" + base + "/one"
        d.run(base + "/two")
        d.wait(lambda: "/two" in seen)
        d.key("alt+Left")
        time.sleep(0.35)
        assert address() == "http://" + base + "/one"
        count = seen.count("/one")
        d.key("ctrl+r")
        d.wait(lambda: seen.count("/one") > count)
        x("windowactivate", "--sync", d.win)
        d.click(194, 22)
        d.type(base + "/three")
        d.key("Tab", "Tab", "Return")
        d.wait(lambda: "/three" in seen)
        d.wait(lambda: "Navegador" in focus())
        assert browsers() == [helper]
        x("mousemove", 800, 700)
        time.sleep(0.4)
        d.screenshot("browser")
        assert "/popup" not in seen
        d.key("ctrl+w")
        d.wait(lambda: not browsers())
        x("windowactivate", "--sync", d.win)
        assert d.probe()[2] == "Atlas"
        d.screenshot("browser-closed")
        d.key("ctrl+shift+b", "Tab", "Tab", "Return")
        d.wait(lambda: "Navegador" in focus())
        browser = browsers()[0]
        browser.kill()
        d.wait(lambda: not browsers())
        x("windowactivate", "--sync", d.win)
        assert d.probe()[2] == "Atlas"
    finally:
        server.shutdown()
        server.server_close()
        bus.terminate()
        bus.wait(timeout=3)


def external_browser(d):
    import shutil

    # Deliberately separate the desktop executable from any installed WebKit helper.
    tmp = d.home / "isolated"
    tmp.mkdir()
    d.binary = Path(shutil.copy2(d.binary, tmp / "llamp-lab"))
    log = d.home / "browser-url"
    launcher = d.tools / "xdg-open"
    launcher.write_text('#!/bin/sh\nprintf "%s" "$1" >"$HOME/browser-url"\n')
    launcher.chmod(0o755)
    d.launch()
    d.key("ctrl+shift+b")
    d.type("file:///etc/hosts")
    d.key("Tab", "Return")
    assert not log.exists()
    d.key("shift+Tab", "ctrl+a")
    d.run("localhost:6000/test")
    d.screenshot("browser-choice")
    assert not log.exists()
    d.key("Tab", "Return")
    assert d.read("browser-url") == "http://localhost:6000/test"
    assert d.probe()[2] == "Atlas"


def compact_menus(d):
    d.launch()
    x("windowsize", "--sync", d.win, 800, 356)
    time.sleep(0.25)
    d.click(91, 22)
    d.key("End")
    d.screenshot("short-menu")
    d.key("Return", "ctrl+a")
    d.type("Read only")
    d.click(613, 305, 3)
    d.key("ctrl+c")
    assert d.get() == "Read only", "secondary clicks must never submit a form"
    d.key("Escape")
    assert not d.settings.exists()
    d.click(91, 22)
    d.click(128, 130, 5, 8)
    d.click(180, 337)
    d.key("ctrl+a")
    d.type("Ada")
    d.key("ctrl+s")
    d.saved(lambda w: w["nickname"] == "Ada")
    d.click(91, 22)
    d.key("Page_Down", "Home")
    d.key("Return")
    assert len(d.read("start").splitlines()) == 2
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    d.close_status()


def multiline(d):
    import sqlite3

    d.launch()
    palette(d, "nuevo flujo")
    d.type("Entrada")
    d.key("Tab")
    content = "printf 'Llamp'\necho 'codi'\necho 'secret'\necho 'màgic'"
    d.put(content)
    d.key("ctrl+v", "Up", "End", "shift+Home", "ctrl+c")
    assert d.get() == "echo 'secret'", repr(d.get())
    d.screenshot("editor-selection")
    d.key("ctrl+x")
    assert d.get() == "echo 'secret'"
    d.type("echo redacted")
    d.key("ctrl+End", "shift+Return")
    d.type("echo final")
    d.key("ctrl+s")
    time.sleep(0.2)
    with sqlite3.connect(history_db(d)) as db:
        saved = db.execute("select body from flows where name='Entrada'").fetchone()
        assert saved == (
            content.replace("echo 'secret'", "echo redacted") + "\necho final",
        ), saved
    palette(d, "nuevo flujo")
    d.type("Paginado")
    text = "\n".join(f"echo {i}" for i in range(100))
    d.put(text)
    d.key("Tab", "ctrl+v", "ctrl+Home", "shift+End", "ctrl+c")
    assert d.get() == "echo 0"
    d.key("Page_Down", "Page_Down", "ctrl+End", "shift+Home", "ctrl+c")
    assert d.get() == "echo 99"
    d.screenshot("editor-wrapped")
    d.key("Escape")
    assert d.probe()[2] == "Atlas"


def lazy_resize(d):
    import fcntl, struct, termios

    def geometry(pid):
        with open(os.readlink(f"/proc/{pid}/fd/0"), "rb", buffering=0) as tty:
            return struct.unpack(
                "HHHH", fcntl.ioctl(tty, termios.TIOCGWINSZ, b"\0" * 8)
            )[:2]

    d.launch()
    a, aw, _ = d.probe()
    d.key("ctrl+shift+t")
    b, bw, _ = d.probe()
    assert a != b and aw == bw == geometry(a)[1]
    x("windowsize", "--sync", d.win, 930, 640)
    d.wait(lambda: geometry(b)[1] < bw)
    assert geometry(a)[1] == aw
    d.key("ctrl+Tab")
    d.wait(lambda: geometry(a) == geometry(b))
    assert d.probe() == (a, geometry(b)[1], "Atlas")
    d.key("ctrl+shift+b", "Escape")
    x("windowsize", "--sync", d.win, 1600, 970)
    d.wait(lambda: geometry(a)[1] > aw)
    assert geometry(b)[1] < bw
    d.key("ctrl+shift+w", "Down", "Return")
    d.wait(lambda: geometry(b)[1] > bw)
    assert d.probe() == (b, geometry(b)[1], "Atlas")
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    d.close_status()


def split_projects(d):
    d.launch()
    a, full, _ = d.probe()
    d.key("ctrl+shift+t")
    b = d.probe()[0]
    d.key("ctrl+shift+d")
    time.sleep(0.2)
    assert d.probe()[0] == b and len(d.read("start").splitlines()) == 2
    d.click(450, 90)
    left = d.probe()
    assert left[0] == a and left[1] < full * 0.6
    d.drag(774, 350, 648, 374)
    time.sleep(0.25)
    compact = d.probe()
    assert compact[1] < left[1] - 5 and compact[0] == a, (compact, left)
    d.click(1010, 95)
    wide = d.probe()
    assert wide[0] == b and wide[1] > left[1] + 6
    d.screenshot("split-asymmetric")
    d.click(68, 211)
    time.sleep(0.2)
    project = d.probe()
    assert project[2] == "Llamp" and project[1] == full
    d.key("ctrl+shift+d")
    time.sleep(0.2)
    peer = d.probe()
    assert peer[0] != project[0] and peer[2] == "Llamp" and peer[1] == left[1]
    d.click(66, 177)
    time.sleep(0.2)
    assert d.probe() == wide, "the previous project keeps its active pane and width"
    d.click(648, 380, 1, 2)
    assert d.probe()[1] == left[1]
    d.key("ctrl+shift+d")
    assert d.probe() == (b, full, "Atlas")
    d.click(68, 211)
    time.sleep(0.2)
    assert d.probe() == peer
    d.key("ctrl+shift+w", "Down", "Return")
    time.sleep(0.25)
    assert d.probe() == project
    assert len(d.read("start").splitlines()) == 4
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    d.close_status()


def split_remote(d):
    fake_ssh(d)
    d.launch()
    d.key("ctrl+shift+s", "Down", "Return", "Return")
    pid = d.read("ssh.starts")
    d.key("ctrl+shift+d")
    time.sleep(0.25)
    local = d.probe()
    assert local[2] == d.home.name
    assert d.read("ssh.starts") == pid
    d.click(410, 111)
    d.run("left")
    assert d.read("reply") == pid + " left"
    (d.home / "reply").unlink()
    d.drag(320, 22, 78, 115)
    d.run("moved")
    assert d.read("reply") == pid + " moved"
    assert d.read("ssh.starts") == pid
    d.key("ctrl+shift+d")
    time.sleep(0.2)
    d.click(411, 110)
    assert d.probe()[2] == "Atlas"
    d.click(881, 110)
    (d.home / "reply").unlink()
    d.run("right")
    assert d.read("reply") == pid + " right"
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    d.close_status()


def slow_reader(d):
    import hashlib

    payload = "put" * (512 * 1024)
    d.launch()
    a = d.probe()
    (d.home / "slow.py").write_text("""
import sys, tty, termios, time, os, hashlib
from pathlib import Path
fd=0
old=termios.tcgetattr(fd)
tty.setraw(fd)
try:
    (Path.home()/"ready").touch()
    start=time.monotonic()
    while not (Path.home()/"release").exists():
        assert time.monotonic()-start<9
        time.sleep(0.01)
    count=int(sys.argv[1])
    h=hashlib.sha256()
    while count:
        data=os.read(fd,min(count,65536))
        assert data
        count-=len(data)
        h.update(data)
    (Path.home()/"hash").write_text(h.hexdigest())
finally:
    termios.tcsetattr(fd,termios.TCSANOW,old)
""")
    d.run(f'python3 "$HOME/slow.py" {len(payload)+1}')
    d.wait((d.home / "ready").exists)
    d.put(payload)
    d.key("ctrl+shift+v")
    time.sleep(0.25)
    d.key("x")
    start = time.monotonic()
    d.key("ctrl+shift+t")
    b = d.probe()
    elapsed = time.monotonic() - start
    assert b[0] != a[0] and elapsed < 3 and not (d.home / "hash").exists()
    (d.home / "release").touch()
    assert d.read("hash") == hashlib.sha256((payload + "x").encode()).hexdigest()
    d.key("ctrl+Tab")
    assert a == d.probe()
    print("Blocked PTY, second shell probe", round(elapsed, 2), "s")
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    d.close_status()


def history_growth(d):
    d.launch()
    x("windowsize", "--sync", d.win, 900, 360)
    d.run("seq 1 8000")
    time.sleep(0.8)
    x("windowsize", "--sync", d.win, 900, 1050)
    time.sleep(0.6)
    d.screenshot("history-expanded")
    d.key("ctrl+shift+a", "ctrl+shift+c")
    text = d.get()
    assert "\n7999\n8000\n" in text
    assert "\n12\n13\n" in text
    assert len(set(text.splitlines()) & set(map(str, range(1, 8001)))) == 8000
    d.run(r"printf '\033[3J'")
    time.sleep(0.2)
    d.key("ctrl+shift+a", "ctrl+shift+c")
    text = d.get()
    assert "\n12\n13\n" not in text
    assert "\n7999\n8000\n" in text
    d.key("ctrl+shift+q", "Home", "Down", "Return")
    d.close_status()


def confirm_close(d):
    def running(pid):
        return Path("/proc", str(pid)).is_dir()

    d.launch()
    first = d.probe()
    d.key("ctrl+shift+t")
    other = d.probe()
    assert other[0] != first[0]
    d.run("exec sleep 60")
    d.key("ctrl+shift+w")
    d.screenshot("confirm-close")
    d.key("Return")
    assert running(other[0]), "confirming the default action must preserve the PTY"
    d.key("ctrl+shift+q", "Escape")
    assert running(other[0]) and running(first[0])
    d.key("ctrl+shift+w", "Down", "Return")
    d.wait(lambda: not running(other[0]))
    assert d.probe() == first

    # An unrelated terminal can disappear while we are reading a dialog.
    d.key("ctrl+shift+t")
    transient = d.probe()
    d.run("exec sleep 0.8")
    d.key("ctrl+shift+w")
    d.wait(lambda: not running(transient[0]))
    time.sleep(0.25)
    d.key("Down", "Return")
    assert d.probe() == first
    d.click(320, 22, 2)
    d.key("Escape")
    assert d.probe() == first
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.close_status() == 0
    assert not running(first[0])


def unicode_selection(d):
    d.launch()
    _, cols, _ = d.probe()
    text = "A漢e\u0301_token"
    phrase = "WRAPPED_ENTRY"
    data = text + "\n" + " " * (cols - 4) + phrase + "  end\n"
    (d.home / "Atlas" / "unicode.txt").write_text(data)
    d.key("ctrl+l")
    d.run("cat unicode.txt")
    d.click(282, 81, 1, 2)
    d.key("ctrl+shift+c")
    assert d.get() == text
    d.screenshot("unicode-selection")
    d.run("seq 1 800")
    time.sleep(0.35)
    d.key("ctrl+shift+f")
    d.type(phrase.lower())
    d.key("Return", "ctrl+shift+c")
    assert d.get() == phrase
    d.screenshot("wrapped-search")
    d.key("Escape", "ctrl+shift+a", "ctrl+shift+c")
    copied = d.get()
    assert data in copied and "\0" not in copied and "\x01" not in copied
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.close_status() == 0


def font_fallback(d):
    d.launch()
    d.key("ctrl+l")
    data = "漢語 e\u0301 🚀 🌎 😀 ⚡  —  València\n"
    (d.home / "Atlas" / "glyphs").write_text(data)
    d.run("cat glyphs")

    def painted():
        row = d.screenshot().crop((260, 70, 455, 90))
        first = row.crop((0, 0, 20, 20))
        second = row.crop((20, 0, 40, 20))
        return (
            len(first.getcolors(4096)) > 5
            and len(second.getcolors(4096)) > 5
            and first.tobytes() != second.tobytes()
            and any(max(p) - min(p) > 50 for p in row.getdata())
        )

    d.wait(painted)
    d.screenshot("fallback-fonts")
    d.key("ctrl+shift+a", "ctrl+shift+c")
    assert data in d.get()
    d.key("ctrl+equal")
    time.sleep(0.35)
    d.key("ctrl+0")
    d.wait(painted)
    d.run("seq 1 800")
    d.key("shift+Home")
    d.wait(painted)
    d.screenshot("fallback-history")
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.close_status() == 0


def identity(d):
    from Xlib import display, Xatom

    version = subprocess.check_output(
        [d.binary, "--version"], env=d.env, text=True
    ).strip()
    assert version.startswith("Llamp ")
    d.config["nickname"] = "Luz"
    d.config["unknown"] = {"value": "keep"}
    d.launch()
    disp = display.Display()
    try:
        win = disp.create_resource_object("window", int(d.win))
        if d.profile == "llamp":
            assert win.get_wm_name() == "Llamp" and win.get_wm_class() == (
                "llamp",
                "Llamp",
            )
            icon = win.get_full_property(
                disp.intern_atom("_NET_WM_ICON"), Xatom.CARDINAL
            ).value
            assert list(icon[:2]) == [32, 32] and list(icon[1026:1028]) == [64, 64]
            assert len(icon) == 5124 and len(set(icon)) > 35
        else:
            assert win.get_wm_name() == "Llamp Rust"
    finally:
        disp.close()
    d.key("ctrl+comma", "ctrl+a")
    d.type("Iris")
    d.key("ctrl+s")
    d.wait(d.settings.is_file)
    assert native(d)["nickname"] == "Iris"
    assert native(d)["unknown"] == {"value": "keep"}
    assert d.settings.stat().st_mode & 0o077 == 0
    assert d.settings.parent.stat().st_mode & 0o077 == 0
    assert d.workspace.read_bytes() == d.original
    d.screenshot("desktop-identity")
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.close_status() == 0
    d.launch(existing=True)
    assert native(d)["nickname"] == "Iris"
    assert d.workspace.read_bytes() == d.original
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.close_status() == 0


def first_run(d):
    # No settings or previous installation. The setup choice must survive a relaunch.
    for name in ("codex-personal", "codex-work"):
        fixture(d, name, 'echo "$0" > "$HOME/agent-should-not-run"')
    assert not d.workspace.exists() and not d.settings.exists()
    d.launch(existing=True)
    d.screenshot("first-run")
    d.type("Iria")
    d.key("ctrl+s")
    d.wait(lambda: d.settings.exists() and native(d)["nickname"] == "Iria")
    saved = native(d)
    assert saved["default_account"] == "codex-work"
    assert not saved["welcome"] and not saved["restore"]
    assert len(saved["projects"]) == 1 and saved["projects"][0]["path"] == str(d.home)
    assert d.probe()[2] == d.home.name
    assert not (d.home / "agent-should-not-run").exists()
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.app.wait(timeout=5) == 0
    d.launch(existing=True)
    assert d.probe()[2] == d.home.name
    assert native(d)["nickname"] == "Iria"
    assert not d.workspace.exists() and not (d.home / "agent-should-not-run").exists()
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.app.wait(timeout=5) == 0


def first_skip(d):
    d.launch(existing=True)
    d.type("Descartar")
    d.key("Escape")
    d.wait(lambda: d.settings.exists() and not native(d)["welcome"])
    assert not native(d)["nickname"] and not d.workspace.exists()
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.app.wait(timeout=5) == 0
    d.launch(existing=True)
    assert d.probe()[2] == d.home.name
    assert not native(d)["nickname"]
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.app.wait(timeout=5) == 0


def keyboard_layout(d):
    # Physical keycodes on an isolated X server. No clipboard or synthetic Unicode keysyms.
    from Xlib import X, display
    from Xlib.ext import xtest

    server = display.Display()

    def press(*keys):
        for code in keys:
            codes = (code,) if isinstance(code, int) else code
            for key in codes:
                xtest.fake_input(server, X.KeyPress, key)
            for key in reversed(codes):
                xtest.fake_input(server, X.KeyRelease, key)
        server.sync()
        time.sleep(0.06)

    def line(expected):
        path = d.home / "input"
        path.unlink(missing_ok=True)
        press((37, 42))  # Ctrl G, read the current Bash editing buffer
        got = d.read("input")
        assert got == "line=" + expected, (got, expected)
        press((37, 26), (37, 30))  # Ctrl E, Ctrl U (cursor may be mid-line)

    def layout(*args):
        subprocess.run(["setxkbmap", "-option", "", *args], check=True)
        time.sleep(0.18)

    try:
        d.launch()
        layout("-layout", "es,us", "-option", "grp:menu_toggle")
        press(47, 51, 48, 38, 34, 26, (50, 48), 30, (108, 11), (108, 34), (108, 51))
        line("ñçáèü@[}")
        press(66, 47, 51, (50, 47), 66)
        line("ÑÇñ")
        if not server.screen().root.query_pointer().mask & X.Mod2Mask:
            press(77)
        press(90, 87, 88, 89, 83, 84, 85, 79, 80, 81, 91, 106, 63, 86, 82)
        line("0123456789./*+-")
        press(77, 38, 56, 83, 54)
        line("acb")
        press(135, 47, 34, (50, 11))
        line(";[@")
        press(135, 47)
        line("ñ")
        layout("-layout", "us")
        press(47, 34, (50, 11))
        line(";[@")
        d.screenshot("keyboard-layouts")
        d.key("ctrl+shift+q", "Down", "Return")
        assert d.app.wait(timeout=5) == 0
    finally:
        layout("-layout", "us")
        server.close()


def project_tabs(d):
    # Ctrl Tab can cross workspaces, page navigation stays in the active project.
    d.launch()
    a = d.probe()
    d.click(64, 211)
    b = d.probe()
    assert a[2] == "Atlas" and b[2] == "Llamp"
    d.click(320, 22)
    assert d.probe() == b
    d.key("ctrl+Page_Up")
    assert d.probe() == b
    d.key("ctrl+shift+t")
    c = d.probe()
    assert c[2] == "Llamp" and c[0] != b[0]
    d.key("ctrl+Page_Down")
    assert d.probe() == b
    d.key("ctrl+Page_Up")
    assert d.probe() == c
    d.run("mkdir -p code && cd code")
    d.click(530, 22, 3)
    d.screenshot("tab-actions")
    d.key("End", "Up", "Return")
    assert d.get() == str(d.home / "Llamp/code")
    d.click(320, 22, 3)
    d.key("End", "Up", "Up", "Return")
    time.sleep(0.25)
    assert d.probe()[1] < c[1]
    d.key("ctrl+shift+d")
    d.key("ctrl+comma", *(["Tab"] * 8), "space", "ctrl+s")
    d.saved(lambda w: w["all_tabs"])
    d.click(320, 22)
    assert d.probe() == a
    d.screenshot("all-tabs")
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.app.wait(timeout=5) == 0


def choices(d):
    for name in ("codex-personal", "codex-work"):
        fixture(d, name, 'basename "$0" >"$HOME"/picked')
    d.launch()
    active = d.probe()
    d.key("ctrl+comma", "Tab", "Tab", "Return")
    d.type("17")
    d.key("Return", "Tab", "Tab", "Tab", "Return", "Down", "Down", "Return", "ctrl+s")
    d.saved(lambda w: w["font"] == 17 and w["accent"] == "Lavanda")
    d.click(60, 177, 3)
    d.key("Return", *(["Tab"] * 4), "Return")
    d.screenshot("choice-icons")
    d.type("Git")
    d.key("Return", "Down", "Return")
    d.type("Violeta")
    d.key("Return", "ctrl+s")
    d.saved(
        lambda w: w["projects"][0]["icon"] == "git"
        and w["projects"][0]["color"] == "violet"
    )
    d.key("alt+n", "Down", "Return")
    d.screenshot("choice-profiles")
    d.key("Down", "Escape", "Down", "Return")
    assert d.read("picked").strip() == "codex-work"
    (d.home / "picked").unlink()
    time.sleep(0.25)
    d.key("alt+n")
    # Six rows in a 1300 x 800 window.
    d.click(730, 336)
    d.key("Down", "Return", "Down", "Return")
    assert d.read("picked").strip() == "codex-personal"
    assert native(d)["default_account"] == "codex-work"
    time.sleep(0.25)
    pid, cols, path = d.probe()
    assert (pid, path) == (active[0], active[2]) and cols < active[1]


def quick_agents(d):
    body = 'exec /usr/bin/python3 -c \'import json,sys,os; json.dump(sys.argv[1:],open(os.environ["HOME"]+"/args","w"))\' "$(basename "$0")" "$@"'
    for name in ("codex-personal", "codex-work"):
        fixture(d, name, body)
    d.projects[0]["agents"] = [
        dict(name="Docs", model="model-x", effort="low", prompt="Original", unknown=42)
    ]
    d.launch()
    active = d.probe()
    d.key("alt+n", "Down", "Right")
    d.screenshot("agent-actions")
    d.click(877, 447)
    d.key("ctrl+a")
    d.type("Revision")
    d.key("Tab", "Tab", "Return", "Down", "Down", "Return", "Tab", "ctrl+a")
    d.type("Analiza el cambio")
    d.key("ctrl+s")
    d.saved(lambda w: w["projects"][0]["agents"][0]["name"] == "Revision")
    agent = native(d)["projects"][0]["agents"][0]
    assert (
        agent["unknown"] == 42
        and agent["model"] == "model-x"
        and agent["effort"] == "high"
    ), agent
    d.key("F2", "ctrl+a")
    d.type("Descartar")
    d.key("Escape", "Return")
    args = json.loads(d.read("args"))
    assert args == [
        "codex-personal",
        "--model",
        "model-x",
        "-c",
        'developer_instructions="Analiza el cambio"',
        "-c",
        'model_reasoning_effort="high"',
    ], args
    time.sleep(0.25)
    d.key("alt+n")
    d.click(912, 447)
    d.key("Escape")
    assert len(native(d)["projects"][0]["agents"]) == 1
    d.key("Delete", "ctrl+s")
    d.saved(lambda w: not w["projects"][0]["agents"])
    d.key("Return", "ctrl+a")
    d.type("QA")
    d.key("ctrl+s")
    d.saved(lambda w: len(w["projects"][0]["agents"]) == 1)
    assert native(d)["projects"][0]["agents"][0]["name"] == "QA"
    d.key("Escape")
    assert d.probe() == active and native(d)["default_account"] == "codex-work"


def pointer_hints(d):
    d.launch()
    primary, cols, path = d.probe()
    app = psutil.Process(d.app.pid)
    baseline = app.num_threads()

    def move(px, py):
        x("mousemove", "--window", d.win, str(px), str(py))

    def region():
        return d.screenshot().crop((250, 120, 805, 258)).tobytes()

    move(800, 500)
    time.sleep(0.15)
    blank = region()
    move(65, 180)
    time.sleep(0.12)
    assert region() == blank
    d.wait(lambda: region() != blank)
    d.screenshot("hint-project")
    move(810, 503)
    d.wait(lambda: region() == blank)
    for _ in range(24):
        move(65, 180)
        move(65, 211)
        move(810, 503)
    time.sleep(0.55)
    assert region() == blank and app.num_threads() <= baseline + 2
    move(227, 22)
    time.sleep(0.62)
    d.screenshot("hint-split")
    d.click(227, 22)
    time.sleep(0.25)
    other, half, project = d.probe()
    assert primary != other and path == project and half < cols * 0.6
    d.click(227, 22)
    assert d.probe()[1] == cols
    move(60, 180)
    time.sleep(0.65)
    assert region() != blank
    d.key("ctrl+comma", "Escape")
    assert region() == blank


def git_worktrees(d):
    root, other = d.home / "Atlas", d.home / "Studio branch"

    def git(*args):
        return subprocess.check_output(
            ["git", "-C", str(root), *args],
            env={**d.env, "GIT_CONFIG_NOSYSTEM": "1"},
            text=True,
            stderr=subprocess.STDOUT,
        )

    git("init", "-b", "main")
    git(
        "-c",
        "user.name=Sample",
        "-c",
        "user.email=tests@example.invalid",
        "commit",
        "--allow-empty",
        "-m",
        "test: synthetic fixture",
    )
    git("worktree", "add", "-b", "topic/design", str(other))
    fixture(d, "codex-work", 'pwd > "$HOME/agent-root"')
    d.projects[0]["agents"] = [
        dict(name="Docs", model="model-x", effort="low", prompt="Original")
    ]
    d.launch()
    a = d.probe()

    def choose(term, save=False):
        d.click(60, 177, 3)
        d.key("Down", "Down", "Return")
        time.sleep(0.5)
        d.screenshot("git-trees")
        d.type(term)
        d.key("ctrl+Return" if save else "Return")
        time.sleep(0.25)

    choose("Studio")
    d.run('pwd > "$HOME/location"')
    assert d.read("location").strip() == str(other)
    d.key("alt+1")
    assert d.read("agent-root").strip() == str(other)
    time.sleep(0.35)
    d.key("ctrl+shift+t")
    d.run('pwd > "$HOME/next"')
    assert d.read("next").strip() == str(other)
    d.key("ctrl+Page_Down")
    assert d.probe() == a
    d.key("ctrl+comma", "ctrl+s")
    d.saved(lambda w: len(w["projects"]) == 3 and w["selected"] == 0)
    assert native(d)["projects"][0]["path"] == str(root)
    choose("main")
    assert d.probe()[2] == "Atlas"
    choose("topic/design", True)
    d.saved(lambda w: len(w["projects"]) == 4)
    p = native(d)["projects"][-1]
    assert p["path"] == str(other) and p["group"] == "Worktrees"
    d.run('pwd > "$HOME/saved"')
    assert d.read("saved").strip() == str(other)
    assert git("branch", "--show-current").strip() == "main"


def project_commands(d):
    body = r"""printf '%s\n' "$(basename "$0")" "$PWD" "$@" > "$HOME/action"
echo "Local test complete" """
    for name in ("git", "cerebro"):
        fixture(d, name, body)
    d.launch()
    active = d.probe()
    result = d.home / "action"
    d.key("ctrl+p")
    d.type("Estado Git")
    time.sleep(0.25)
    assert not result.exists()
    d.key("Return")
    args = d.read("action").splitlines()
    assert args[:2] == ["git", str(d.home / "Atlas")] and args[-2:] == [
        "status",
        "-sb",
    ], args
    result.unlink()
    time.sleep(0.3)
    d.screenshot("git-status")
    d.key("ctrl+shift+w")
    assert d.probe() == active
    d.click(60, 211, 3)
    d.screenshot("project-shortcuts")
    assert not result.exists()
    d.key("End", "Return")
    assert d.read("action").splitlines() == [
        "cerebro",
        str(d.home / "Llamp"),
        "context",
    ]
    result.unlink()
    time.sleep(0.3)
    d.key("ctrl+shift+w")
    assert d.probe() == active
    palette(d, "Cerebro")
    assert d.read("action").splitlines() == [
        "cerebro",
        str(d.home / "Atlas"),
        "context",
    ]


def forget_project(d):
    # Removing a project drops list metadata. It must leave the repository,
    # open splits of unrelated projects, history and standalone devices intact.
    atlas, llamp, notes = [p["path"] for p in d.projects]
    sentinel = Path(llamp, "KEEP")
    sentinel.write_text("unchanged")
    d.config.update(
        selected=2,
        restore=True,
        open_projects=[atlas, notes],
        devices=[
            dict(
                name="Demo", target="host.test", projects=[llamp, notes], custom="kept"
            )
        ],
    )
    d.launch()
    active = d.probe()
    assert active[2] == "Notas"
    d.key("ctrl+shift+d")
    time.sleep(0.25)
    split = d.probe()
    assert split[2] == "Notas" and split[1] < active[1]
    d.click(64, 177, 3)
    d.key("Return", "shift+Tab", "Return")
    d.screenshot("busy-project")
    d.key("Escape")
    assert d.probe() == split
    d.click(64, 211, 3)
    d.key("Return", "shift+Tab", "Return")
    d.screenshot("forget-project")
    d.key("Escape", "Escape")
    assert sentinel.read_text() == "unchanged"
    assert d.probe() == split
    d.click(64, 211, 3)
    d.key("Return", "shift+Tab", "Return", "ctrl+s")
    d.saved(lambda w: len(w["projects"]) == 2)
    w = native(d)
    assert [p["path"] for p in w["projects"]] == [atlas, notes]
    assert w["devices"] == [
        dict(name="Demo", target="host.test", projects=[notes], custom="kept")
    ]
    assert w["selected"] == 1 and w["open_projects"] == [atlas, notes]
    assert d.probe() == split
    d.key("ctrl+shift+d", "ctrl+Page_Up")
    assert d.probe() == active
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.app.wait(timeout=5) == 0
    d.launch(existing=True)
    assert d.probe()[2] == "Notas" and sentinel.read_text() == "unchanged"
    d.key("ctrl+Tab")
    assert d.probe()[2] == "Atlas"
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.app.wait(timeout=5) == 0


def profile_preview(d):
    # The sample should have the same cell dimensions as the terminal.
    # Editing or cancelling it must not resize a running shell.
    d.launch()
    active = d.probe()
    d.key("ctrl+comma", "ctrl+a")
    d.type("Nova")
    d.key("Tab", "Tab", *["Right"] * 6, "Tab", "Tab", "Tab", "Right")
    picture = d.screenshot("preview-prompt")
    # The preview cursor is the only full height sky blue column in the form.
    # 18pt => 30px, 2 columns. Allow identically coloured text antialiasing.
    area = picture.crop((355, 80, 935, 218))
    sky = (135, 189, 255)
    assert sum(rgb[:3] == sky for rgb in area.getdata()) >= 60
    assert not d.settings.exists()
    d.key("Escape")
    assert d.probe() == active
    d.key("ctrl+comma", "ctrl+s")
    d.saved(
        lambda w: w["font"] == 12 and w["accent"] == "Menta" and w["nickname"] == "Alex"
    )
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.close_status() == 0


def welcome_import(d):
    base = d.home / "repos"
    (base / "origen" / ".git").mkdir(parents=True)
    d.launch(existing=True)
    d.type("Nina")
    d.key("shift+Tab", "Return")
    d.type(str(base))
    d.key("ctrl+s")
    time.sleep(0.7)
    d.key("space", "ctrl+s")
    d.saved(lambda w: len(w["projects"]) == 2)
    assert native(d)["welcome"]
    d.key("ctrl+s")
    d.saved(lambda w: not w["welcome"] and w["nickname"] == "Nina")
    assert native(d)["projects"][1]["name"] == "origen"
    d.key("ctrl+k")
    d.type("origen")
    d.key("Return")
    assert d.probe()[2] == "origen"
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.close_status() == 0


def reader_selection(d):
    root = d.home / "Atlas"
    text = "uno València beta\r\n\t東京 e\u0301 fi\núltima línea\n"
    (root / "note.txt").write_bytes(text.encode())
    (root / "note.md").write_text("# Vista\n- **Título** aquí\n")
    long = "contingut àmbit\n" * 80000
    (root / "large.txt").write_text(long)
    d.launch()
    pick(d, "note.txt")
    # Text starts after the sidebar and the line numbers.
    start = 248 + 70
    d.drag(start + 4 * 9, 97, start + 12 * 9, 97)
    d.key("ctrl+c")
    assert d.get() == "València"
    assert d.get(True) == "València"
    d.screenshot("viewer-selection")
    # Reverse selection includes a CRLF, one real tab, two wide glyphs and
    # a combining accent. The clipboard must preserve the original bytes.
    d.drag(start + 10 * 9, 119, start + 13 * 9, 97)
    d.key("ctrl+shift+c")
    assert d.get() == "beta\r\n\t東京 e\u0301", repr(d.get())
    d.click(start + 6 * 9, 97, n=2)
    d.key("ctrl+c")
    assert d.get() == "València"
    d.key("ctrl+a", "ctrl+c")
    assert d.get() == text
    d.key("ctrl+equal", "ctrl+equal")
    d.drag(start + 4 * 11, 99, start + 12 * 11, 99)
    d.key("ctrl+c")
    assert d.get() == "València"
    d.key("Escape")
    pick(d, "note.md")
    d.drag(start + 18, 119, start + 72, 119)
    d.key("ctrl+c")
    assert d.get() == "Título", repr(d.get())
    d.key("Escape")
    pick(d, "large.txt")
    d.key("ctrl+a", "ctrl+c")
    assert d.get() == long
    d.key("Escape")
    assert d.probe()[2] == "Atlas"


def reader_pending(d):
    # Queue a text preview behind a controlled, slow image decoder. The
    # disposable copy uses only its own sibling helper, even in package tests.
    import shutil

    exe = d.tools / d.binary.name
    shutil.copy2(d.binary, exe)
    d.binary = exe
    gate = d.tools / "reading"
    fixture(
        d,
        "llamp-media",
        'gate="${0%/*}/reading"\n: >"$gate"\nwhile test -e "$gate"; do /bin/sleep .02; done\nexit 1',
    )
    root = d.home / "Atlas"
    (root / "slow.svg").write_text("<svg/>")
    (root / "file.md").write_text("# Nota en espera")
    d.launch()
    for cancel in (False, True):
        pick(d, "slow.svg")
        d.wait(gate.exists)
        try:
            d.key("Escape")
            pick(d, "file.md")
            d.put("clipboard sentinel")
            d.key("ctrl+c")
            assert d.get() == "clipboard sentinel", "Copy must wait for file contents"
            if cancel:
                d.key("Escape")
        finally:
            gate.unlink(missing_ok=True)
        if cancel:
            assert d.probe()[2] == "Atlas"
            assert d.get() == "clipboard sentinel"
        else:
            d.wait(lambda: d.get() == "# Nota en espera")
            d.key("Escape")


def refined_menus(d):
    d.projects[0].update(icon="utilities-terminal", color="blue")
    d.launch()
    active = d.probe()
    before = d.screenshot()
    d.click(60, 177, 3)
    d.key("Return")
    # X11 can deliver a capture midway through a multi-row paint. Find
    # the sheet by its two horizontal edges, independently of shell output,
    # then wait for the real icon pixels in both locations.
    x0 = (before.width - 588) // 2

    def contains(pic, region, color):
        return any(
            all(abs(a - b) < 10 for a, b in zip(px, color))
            for px in pic.crop(region).getdata()
        )

    def frame(color, name):
        matches = []

        def ready():
            pic = d.screenshot()
            edges = [
                y
                for y in range(60, pic.height)
                if pic.getpixel((x0 + 160, y)) == (60, 63, 71)
            ]
            if not edges:
                return False
            top = edges[0]
            if pic.height - top - 1 not in edges:
                return False
            header = (x0 + 17, top + 18, x0 + 40, top + 42)
            thumb = (x0 + 250, top + 62 + 4 * 44 + 9, x0 + 275, top + 62 + 4 * 44 + 36)
            if not all(contains(pic, region, color) for region in [header, thumb]):
                return False
            matches.append((pic, top))
            return True

        d.wait(ready)
        pic, top = matches[0]
        pic.save(SHOTS / (name + ".png"))
        return pic, top

    sheet, top = frame((134, 186, 255), "project-appearance")
    # Rounded corners expose the dimmed backdrop outside the frame.
    assert sheet.getpixel((x0, top)) == sheet.getpixel((x0 - 1, top))
    assert sheet.getpixel((x0, top)) != before.getpixel((x0, top))
    assert sheet.getpixel((x0, top + 40)) != sheet.getpixel((x0 + 5, top + 40))
    d.key(*(["Tab"] * 5), "Right")
    updated, top2 = frame((105, 222, 187), "project-live-color")
    assert top == top2
    # Moving focus between two rows must match a full render byte for
    # byte. Resizing forces both the terminal and sheet to be painted.
    d.key("Tab")
    box = (x0, top, x0 + 588, updated.height - top)
    d.wait(lambda: d.screenshot().crop(box).tobytes() != updated.crop(box).tobytes())
    focus = d.screenshot()
    for delta in (4, 0):
        x("windowsize", "--sync", d.win, before.width - delta, before.height)
        time.sleep(0.18)
    d.wait(lambda: focus.crop(box).tobytes() == d.screenshot().crop(box).tobytes())
    d.key("Escape")
    assert d.probe() == active
    assert not d.settings.exists()
    d.click(91, 22)
    d.screenshot("framed-menu")
    d.key("Escape")
    # New paint must be able to cover former menu bounds, even after resize.
    x("windowsize", "--sync", d.win, 930, 492)
    time.sleep(0.25)
    d.key("ctrl+comma", "Escape")
    assert d.probe()[0] == active[0]
    assert d.screenshot().getpixel((460, 245)) == before.getpixel((460, 245))


def hidden_output(d):
    # A full-screen program is still writing while the window is hidden.
    # The PTY and scrollback must keep up without drawing invisible frames.
    frame = d.tools / "frame-fixture"
    frame.write_text("""#!/usr/bin/python3
from pathlib import Path
import sys,time
root=Path.home()
while not (root/'go').exists():
    time.sleep(.02)
for i in range(150):
    print('\\x1b[2J\\x1b[H' + ('\\x1b[3%dm'% (i % 7 + 1)) + (str(i).zfill(3)+'ABCdef0123'*9+'\\n')*28,end='',flush=True)
    time.sleep(.014)
print('\\x1b[0m\\nLLAMP_BACKGROUND_FINAL_82',flush=True)
(root/'complete').touch()
""")
    frame.chmod(0o700)
    d.launch()
    active = d.probe()
    d.run("frame-fixture")
    d.key("ctrl+shift+q", "Home", "Down", "Down", "Return")

    def visible():
        return (
            subprocess.run(
                ["xdotool", "search", "--onlyvisible", "--name", "^Llamp( Rust)?$"],
                stdout=subprocess.DEVNULL,
            ).returncode
            == 0
        )

    d.wait(lambda: not visible())
    desk = psutil.Process(d.app.pid)
    baseline = sum(desk.cpu_times()[:2])
    (d.home / "go").touch()
    d.wait((d.home / "complete").exists, seconds=15)
    time.sleep(0.3)
    print(
        "Hidden frames CPU ms",
        round((sum(desk.cpu_times()[:2]) - baseline) * 1000),
        flush=True,
    )
    assert not visible()
    subprocess.run([d.binary, "desktop"], cwd=d.home, env=d.env, check=True, timeout=5)
    d.wait(visible)
    x("windowactivate", "--sync", d.win)
    time.sleep(0.28)
    shot = d.screenshot("reopen-with-output")
    assert len(shot.crop((320, 130, 1100, 480)).getcolors(65536) or []) > 4
    d.key("ctrl+shift+f")
    d.type("llamp_background_final_82")
    d.key("Return", "ctrl+shift+c")
    assert d.get() == "LLAMP_BACKGROUND_FINAL_82"
    d.key("Escape")
    assert d.probe() == active


def missing_project(d):
    # A missing mount must not turn the launcher's cwd into a saved repository.
    old, valid, other = (p["path"] for p in d.projects)
    new = d.home / "Reubicado"
    Path(old).rename(new)
    d.projects[0].update(agents=[dict(name="Plan", prompt="local only")], custom="kept")
    d.config.update(
        restore=True,
        open_projects=[old, other],
        devices=[dict(target="host.test", name="Demo", projects=[old, valid])],
    )
    d.launch()
    d.screenshot("no-mount")
    active = d.probe()
    assert active[2] == "Notas", active
    d.click(64, 177, 3)
    d.key("Return")
    d.screenshot("relink")
    d.key("ctrl+a")
    d.type(valid)
    d.key("ctrl+s")
    d.screenshot("relink-duplicate")
    d.key("ctrl+a")
    d.type(str(new))
    d.key("ctrl+s")
    d.saved(lambda w: w["projects"][0]["path"] == str(new))
    w = native(d)
    assert len(w["projects"]) == 3 and w["projects"][0]["agents"][0]["name"] == "Plan"
    assert w["projects"][0]["custom"] == "kept" and w["devices"][0]["projects"] == [
        str(new),
        valid,
    ]
    assert d.probe() == active
    d.click(64, 177)
    assert d.probe()[2] == "Reubicado"
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.app.wait(timeout=5) == 0
    d.launch(existing=True)
    assert d.probe()[2] == "Reubicado"
    assert d.workspace.read_bytes() == d.original


def session_recovery(d):
    # A compositor crash cannot run the final close dialog. Only project
    # paths are recovered. Neither commands nor remote sessions are replayed.
    atlas, llamp, _ = (p["path"] for p in d.projects)
    d.config.update(restore=True, open_projects=[atlas])
    d.launch()
    a = d.probe()
    d.click(64, 211)
    b = d.probe()
    assert a[2] == "Atlas" and b[2] == "Llamp"
    d.run('echo once >> "$HOME/count"')
    d.saved(lambda w: w["selected"] == 1 and w["open_projects"] == [atlas, llamp])
    # Splitting, moving within the same project and changing focus quickly
    # must not trigger a write per key.
    st = d.settings.stat()
    d.key("ctrl+shift+t", "ctrl+Page_Up", "ctrl+Page_Down")
    for _ in range(2):
        d.key("ctrl+Tab", "ctrl+Tab", "ctrl+Tab")
    time.sleep(0.8)
    assert d.settings.stat().st_mtime_ns == st.st_mtime_ns
    d.screenshot("recovery")
    d.stop()
    d.launch(existing=True)
    b2 = d.probe()
    assert b2[2] == "Llamp" and b2[0] != b[0]
    d.key("ctrl+Tab")
    assert d.probe()[2] == "Atlas"
    assert d.read("count") == "once"
    d.key("ctrl+shift+w", "Down", "Return")
    d.saved(lambda w: w["selected"] == 1 and w["open_projects"] == [llamp])
    assert d.workspace.read_bytes() == d.original


def navigation(d):
    # A two-digit counter and a long name used to compete for 81 pixels.
    d.config["nickname"] = "Alex · Estudio de desarrollo"
    for i in range(23):
        folder = d.home / f"Project-{i+1}"
        folder.mkdir()
        d.projects.append(
            dict(path=str(folder), group="Laboratorio", name=folder.name, agents=[])
        )
    d.launch()
    initial = d.probe()

    def change():
        x("mousemove", "--window", d.win, 54, 772, "mousedown", 1, "mouseup", 1)
        time.sleep(0.28)
        x("mousemove", "--window", d.win, 550, 526)
        time.sleep(0.1)

    change()
    frame = d.screenshot("navigation-projects")

    def light(x1, x2):
        return sum(
            1
            for r, g, b, *_ in frame.crop((x1, 760, x2, 784)).getdata()
            if r > 112 and g > 112 and b > 112
        )

    assert light(42, 101) > 80 and light(110, 120) > 4 and light(120, 130) > 4
    # SSH has its own button and the nickname only appears in the main menu.
    d.click(200, 773)
    d.key("Escape")
    assert d.probe() == initial
    d.click(92, 22)
    d.screenshot("navigation-menu")
    d.key("Down", "Down", "Right")
    d.screenshot("navigation-sessions")
    d.key("Left", "End", "Return", "ctrl+a")
    d.type("Iris")
    d.key(*(["Tab"] * 9), "space", "ctrl+s")
    d.saved(lambda w: w.get("reduce_motion") and w["nickname"] == "Iris")
    change()
    d.click(92, 22)
    d.key("Down", "Down", "Down", "Right", "Escape", "End", "Return")
    d.key("ctrl+a", "ctrl+c")
    assert d.get() == "Iris"
    d.key("Escape")
    assert d.probe() == initial
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.close_status() == 0
    d.launch(existing=True)
    change()
    assert native(d)["reduce_motion"]
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.close_status() == 0


def typefaces(d):
    # Both samples and the live shell must use the chosen face. The PTY
    # dimensions must be unchanged if only the family is changed.
    d.launch()
    active = d.probe()

    def prompt():
        return d.screenshot().crop((258, 46, 417, 66)).tobytes()

    old = prompt()

    def pick():
        d.click(93, 22)
        d.key("End", "Return", "Tab", "Tab", "Tab", "Return")
        d.type("DejaVu Sans Mono")
        d.key("Return", "Tab", "Return")
        d.type("DejaVu Sans")
        d.key("Return")

    pick()
    d.screenshot("custom-typefaces")
    d.key("Escape")
    assert not d.settings.exists()
    assert prompt() == old
    pick()
    d.key("ctrl+s")
    d.saved(
        lambda w: w.get("terminal_font") == "DejaVu Sans Mono"
        and w.get("interface_font") == "DejaVu Sans"
    )
    assert prompt() != old
    assert active == d.probe()
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.close_status() == 0
    d.launch(existing=True)
    d.probe()
    assert prompt() != old
    d.key(
        "ctrl+comma",
        "Tab",
        "Tab",
        "Tab",
        "Return",
        "Home",
        "Return",
        "Tab",
        "Return",
        "Home",
        "Return",
        "ctrl+s",
    )
    d.saved(lambda w: not w["terminal_font"] and not w["interface_font"])
    assert prompt() == old
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.close_status() == 0


def quota_selection(d):
    from datetime import datetime, timezone

    now = int(time.time())

    def fake(source, value):
        path = d.home / source
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(value) + "\n")
        return path

    event = {
        "type": "assistant.usage",
        "timestamp": datetime.now(timezone.utc).isoformat(),
        "data": {
            "quotaSnapshots": {
                "premium_interactions": {
                    "remainingPercentage": 61,
                    "resetDate": now + 3000,
                }
            }
        },
    }
    fake(".copilot/session-state/latest/events.jsonl", event)
    fake(
        ".cache/opencode/quota-export.json",
        {
            "version": 3,
            "exportedAt": now,
            "providers": {
                "gemini": {
                    "status": "ok",
                    "entries": [
                        {
                            "id": "gemini.day",
                            "name": "Diaria",
                            "renderType": "percent",
                            "percentRemaining": 84,
                        }
                    ],
                }
            },
        },
    )
    status = fake(
        ".claude/settings.json",
        {"statusLine": {"type": "command", "command": "cat | wc -l"}},
    )
    old = status.read_bytes()
    fixture(d, "claude", 'test "$1" = --settings\ncat "$2" > "$HOME/overlay"')
    payload = json.dumps(
        {
            "transcript_path": "never-store",
            "rate_limits": {
                "five_hour": {"used_percentage": 28, "resets_at": now + 1000},
                "seven_day": {"used_percentage": 15, "resets_at": now + 3000},
            },
        }
    ).encode()
    for flag in ["--claude-status", "--record-claude-usage"]:
        result = subprocess.run(
            [d.binary, flag], env=d.env, input=payload, capture_output=True, check=True
        )
        if flag == "--claude-status":
            assert b"72%" in result.stdout and b"85%" in result.stdout
        else:
            assert result.stdout == payload
    cache = d.home / ".local/share" / d.profile / "quotas/claude.json"
    assert not cache.stat().st_mode & 0o077 and b"never-store" not in cache.read_bytes()
    d.launch()
    active = d.probe()

    def rings():
        return set(d.screenshot().crop((160, 710, 237, 745)).getdata())

    def edit():
        d.click(93, 22)
        d.key(*(["Down"] * 5), "Return")
        d.key("Return")

    blue, orange, cyan = (120, 177, 255), (233, 161, 124), (112, 209, 235)
    auto = d.screenshot("provider-rings")
    assert {blue, orange, cyan} <= set(auto.crop((12, 668, 238, 702)).getdata())
    d.click(112, 684)
    d.screenshot("provider-usage")
    d.key("Return")
    d.screenshot("provider-settings")
    # Keep Claude weekly selected and enable its status line.
    d.key(
        "space",
        "Down",
        "Down",
        "space",
        "Down",
        "space",
        "Down",
        "Down",
        "space",
        "Down",
        "space",
        "ctrl+s",
    )
    wanted = ["claude:seven_day"]
    d.saved(lambda w: w.get("visible_quotas") == wanted and w.get("claude_usage"))
    d.key("Escape")
    assert orange in rings() and not {blue, cyan}.intersection(rings())
    edit()
    d.key("space", "Escape", "Escape")
    assert native(d)["visible_quotas"] == wanted and active == d.probe()
    palette(d, "Herramientas y cuentas")
    time.sleep(0.3)
    d.type("Abrir claude")
    d.key("Return")
    overlay = json.loads(d.read("overlay"))
    assert "--record-claude-usage" in overlay["statusLine"]["command"]
    assert "cat | wc -l" in overlay["statusLine"]["command"]
    assert status.read_bytes() == old
    d.key("ctrl+shift+w")
    assert active == d.probe()
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.close_status() == 0
    d.launch(existing=True)
    assert orange in rings() and blue not in rings()
    edit()
    d.key(*(["Down"] * 4), "space", "ctrl+s")
    d.saved(lambda w: w["visible_quotas"] == [])
    d.key("Escape")
    assert not {blue, orange, cyan}.intersection(rings())
    edit()
    d.key("Up", "Return")
    d.saved(lambda w: w["visible_quotas"] is None)
    d.key("Escape")
    assert {blue, orange, cyan} <= set(
        d.screenshot().crop((12, 668, 238, 702)).getdata()
    )
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.close_status() == 0


def menu_hover(d):
    from Xlib import display, X

    d.launch()
    # A busy PTY must not paint through the right-hand side of the popup.
    d.run(
        r"for i in {1..160}; do printf '\033[5;1H%05d output' $i; sleep .012; done; touch $HOME/printed"
    )
    d.click(93, 22)
    time.sleep(0.25)
    conn = display.Display()
    win = conn.create_resource_object("window", int(d.win))

    # Watch the vertical outline across both the sidebar and the terminal.
    def edges():
        return tuple(
            win.get_image(x, 68, 1, 310, X.ZPixmap, 0xFFFFFFFF).data for x in (72, 357)
        )

    stable = edges()

    def move(y):
        win.warp_pointer(140, y)
        conn.sync()

    bad = 0
    count = 0
    for _ in range(5):
        for y in (95, 111, 135, 174, 215, 235, 255, 288, 322, 346, 375, 411):
            move(y)
            end = time.monotonic() + 0.007
            while time.monotonic() < end:
                bad += edges() != stable
                count += 1
    move(135)
    time.sleep(0.08)
    row = win.get_image(86, 138, 1, 1, X.ZPixmap, 0xFFFFFFFF).data
    move(174)
    time.sleep(0.08)
    assert row != win.get_image(86, 138, 1, 1, X.ZPixmap, 0xFFFFFFFF).data
    conn.close()
    print("Menu outline flashes", bad, "of", count)
    assert not bad
    d.wait((d.home / "printed").is_file)
    d.key("Right")
    d.key("Escape", "Escape")
    assert d.probe()[2] == "Atlas"
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.close_status() == 0


def popup_backdrop(d):
    d.launch()
    active = d.probe()
    d.run(r"printf '\033[5;80H\033[41m              \033[0m\n'")

    def patch(name=None):
        return d.screenshot(name).crop((1000, 116, 1245, 165))

    original = patch()
    assert any(r > 185 and r - g > 70 for r, g, b in original.getdata())
    d.click(93, 22)
    time.sleep(0.2)
    blurred = patch("popup-dim")
    assert all(max(v) - min(v) <= 6 for v in blurred.getdata())
    assert len(set(blurred.getdata())) > 6
    assert max(r for r, g, b in blurred.getdata()) < 140
    d.key("Down", "Down", "Right")
    assert patch().tobytes() == blurred.tobytes()
    d.key("Escape", "End", "Return")
    assert patch("popup-sheet").tobytes() == blurred.tobytes()
    d.key("Tab", "Tab", "Return")
    assert patch().tobytes() == blurred.tobytes()
    d.key("Escape", "Escape")
    assert patch().tobytes() == original.tobytes()
    d.click(60, 177, 3)
    assert patch("popup-context").tobytes() == blurred.tobytes()
    d.key("Escape")
    assert patch().tobytes() == original.tobytes()
    assert active == d.probe()
    d.key("ctrl+shift+q", "Down", "Return")
    assert d.close_status() == 0


SCENARIOS = [
    terminal,
    preferences,
    background,
    projects,
    discovery,
    agents,
    quotas,
    notices,
    blocks,
    commands,
    completion,
    workflows,
    devices,
    move_device,
    device_shortcuts,
    file_view,
    file_graphics,
    file_drop,
    image_attach,
    inline_images,
    local_tools,
    obsidian,
    jira,
    browser,
    browser_panel,
    external_browser,
    compact_menus,
    multiline,
    lazy_resize,
    split_projects,
    split_remote,
    slow_reader,
    history_growth,
    confirm_close,
    unicode_selection,
    font_fallback,
    identity,
    first_run,
    first_skip,
    keyboard_layout,
    project_tabs,
    choices,
    quick_agents,
    pointer_hints,
    git_worktrees,
    project_commands,
    forget_project,
    profile_preview,
    welcome_import,
    reader_selection,
    reader_pending,
    refined_menus,
    hidden_output,
    missing_project,
    session_recovery,
    navigation,
    typefaces,
    quota_selection,
    menu_hover,
    popup_backdrop,
]
if __name__ == "__main__":
    if (
        not os.environ.get("DISPLAY")
        or os.environ["DISPLAY"]
        not in subprocess.check_output(
            ["ps", "-C", "Xvfb", "-o", "args="], text=True
        ).split()
    ):
        raise SystemExit("Use xvfb-run -a on a private X display")
    # Do not let the private Openbox/XTest clients wait for a desktop IBus
    # daemon on the host's session while they are on a different X display.
    os.environ["XMODIFIERS"] = "@im=none"
    os.environ.pop("WAYLAND_DISPLAY", None)
    SHOTS.mkdir(parents=True, exist_ok=True)
    names = sys.argv[2:]
    assert set(names) <= set(test.__name__ for test in SCENARIOS)
    with tempfile.TemporaryDirectory() as work:
        wm = subprocess.Popen(
            ["openbox", "--sm-disable", "--startup", "/usr/bin/touch .wm-ready"],
            cwd=work,
            env=dict(os.environ, HOME=work, XDG_CONFIG_HOME=work),
        )
        try:
            # _NET_SUPPORTING_WM_CHECK is announced before Openbox finishes
            # loading its theme. An earlier MapRequest can be dropped entirely.
            wait_for(wm, (Path(work) / ".wm-ready").exists, 15)
            for test in SCENARIOS:
                if names and test.__name__ not in names:
                    continue
                with tempfile.TemporaryDirectory() as tmp:
                    d = Desktop(Path(tmp), Path(sys.argv[1]).resolve())
                    try:
                        test(d)
                        print(test.__name__, "OK")
                    except Exception:
                        if d.app and d.app.poll() is None and hasattr(d, "win"):
                            d.screenshot("error-" + test.__name__)
                        raise
                    finally:
                        d.stop()
        finally:
            wm.terminate()
            wm.wait(timeout=5)

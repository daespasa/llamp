"""Run under a private Xvfb or nested Xwayland. JSON lines on stdout, diagnostics on stderr."""
import argparse
import json
import os
from pathlib import Path
import signal
import statistics
import subprocess
import tempfile
import time

import psutil
from PIL import ImageGrab

ROOT = Path(__file__).resolve().parent


def x(*args):
    return subprocess.check_output(["xdotool", *map(str, args)], text=True).strip()


def wait_for(proc, fn, seconds=10):
    deadline = time.monotonic() + seconds
    while not fn():
        if proc.poll() is not None or time.monotonic() > deadline:
            raise RuntimeError(f"timeout or early exit ({proc.poll()})")
        time.sleep(0.002)


def sample(pid):
    parent = psutil.Process(pid)
    pss = cpu = 0
    for p in [parent, *parent.children(recursive=True)]:
        try:
            pss += p.memory_full_info().pss
            cpu += sum(p.cpu_times()[:2])
        except psutil.NoSuchProcess:
            continue
    return round(pss / 1048576, 2), cpu


def example_workspace(home, cfg):
    """Populate only this disposable HOME. Neither CLI stubs nor agents should run."""
    from datetime import datetime, timezone
    import sqlite3

    folders = [home / f"Project {i:02}" for i in range(26)]
    for folder in folders:
        folder.mkdir()
    agents = [
        dict(name=name, model="", effort="medium", prompt="Review the working tree. " * 12)
        for name in ("Review", "Tests", "Plan")
    ]
    projects = [
        dict(name=path.name, path=str(path), group=f"Group {i//6 + 1}", agents=agents,
             icon="git", color=("blue", "mint", "violet")[i%3], subtitle="Local checkout")
        for i, path in enumerate(folders)
    ]
    devices = [
        dict(id=f"device-{n}", name=f"Host {n}", target=f"example-{n}.invalid", group="Lab",
             type="Servidor", projects=[str(folders[n % 4])], os="Linux", tags="Test")
        for n in range(8)
    ]
    data = dict(nickname="Alex", projects=projects, selected=0, font=12, favorites=[0, 1, 2],
                devices=devices, default_account="codex-work", collapsed=[], notifications=False)
    (cfg / "workspace.json").write_text(json.dumps(data))
    now = datetime.now(timezone.utc)
    for key, name, used in (("codex-work", ".codex", 16), ("codex-personal", ".codex-personal", 34)):
        wrapper = home / ".local/bin" / key
        wrapper.parent.mkdir(parents=True, exist_ok=True)
        wrapper.write_text("#!/bin/sh\ntouch \"$HOME/unexpected-cli\"\nexit 1\n")
        wrapper.chmod(0o700)
        profile = home / name
        directory = profile / "sessions" / now.strftime("%Y/%m/%d")
        directory.mkdir(parents=True)
        (profile / "config.toml").write_text("")
        quota = dict(primary=dict(window_minutes=300, used_percent=used, resets_at=int(now.timestamp())+3600),
                     secondary=dict(window_minutes=10080, used_percent=12, resets_at=int(now.timestamp())+86400))
        record = dict(timestamp=now.isoformat(), type="event_msg", payload=dict(type="token_count", rate_limits=quota))
        (directory / "sample.jsonl").write_text(json.dumps(record)+"\n")
    folder = home / ".local/share/termy"
    folder.mkdir(parents=True)
    db = sqlite3.connect(folder / "commands.sqlite3")
    with db:
        db.execute("CREATE TABLE history(project TEXT,cmd TEXT,hits INTEGER,stamp INTEGER,PRIMARY KEY(project,cmd))")
        db.execute("CREATE TABLE flows(project TEXT,name TEXT,body TEXT,PRIMARY KEY(project,name))")
        db.executemany("INSERT INTO history VALUES(?,?,1,?)", (
            (str(folders[0]), f"git log -n {idx} --oneline", int(now.timestamp())-idx)
            for idx in range(1,1001)
        ))
        db.execute("INSERT INTO flows VALUES(?,?,?)",(str(folders[0]),"Check","git diff --stat"))
    db.close()


def profile_cost(p):
    rows = [proc.memory_full_info() for proc in [p, *p.children(recursive=True)]]
    return {
        "desktop_pss_mib": round(rows[0].pss/1048576,2),
        "children_pss_mib": round(sum(r.pss for r in rows[1:])/1048576,2),
        "tree_uss_mib": round(sum(r.uss for r in rows)/1048576,2),
        "tree_rss_sum_mib": round(sum(r.rss for r in rows)/1048576,2),
    }


def run(kind, args, home):
    trial = kind
    if kind == "reference":
        kind = "desktop"
    command = [str(args.stable)] if kind == "gtk" else [str(args.lab), kind]
    if trial == "reference":
        command[0] = str(args.reference.resolve())
    if kind == "cpu" and args.cpu_binary:
        command[0] = str(args.cpu_binary.resolve())
    if kind == "gtk4":
        command = [str(args.native)]
    cfg = home / ".config/termy"
    cfg.mkdir(parents=True)
    (cfg / "workspace.json").write_text(json.dumps({
        "projects": [{"name": "Demo", "path": str(home), "group": "Local", "agents": []}],
        "selected": 0, "font": 12, "favorites": [], "collapsed": []
    }))
    if args.workspace:
        example_workspace(home, cfg)
    if args.logs:
        (home / "log.awk").write_text(
            'BEGIN { for (i=first;i<=last;i++) printf '
            '"2026-12-17T12:%02d:%02d INFO worker=%02d id=%08x GET /api/items/%d status=200 elapsed=%dms\\n", '
            'int(i/60)%60,i%60,i%16,(i*31847)%2147483647,i,i%251 }'
        )
    generator = ('generate() { awk -v first="$1" -v last="$2" -f "$HOME/log.awk"; }'
                 if args.logs else 'generate() { seq "$1" "$2"; }')
    (home / ".bashrc").write_text(
        generator + "\n" +
        'echo $$ >> "$HOME/start"\n'
        'stress() { generate 1 30000; echo END_STRESS; echo $$ > "$HOME/check"; }\n'
        'showpid() { echo $$ > "$HOME/check"; }\n'
        'loadtest() { generate 1 10000; echo LLAMP_TEST_DONE; echo $$ > "$HOME/finished"; }\n'
        'filltest() { generate 10001 30000; echo LLAMP_BUFFER_DONE; echo $$ > "$HOME/full"; }\n'
    )
    env = dict(HOME=str(home), PATH="/usr/bin:/bin", LANG="C.UTF-8",
               DISPLAY=os.environ["DISPLAY"], XAUTHORITY=os.environ["XAUTHORITY"],
               GSETTINGS_BACKEND="memory", NO_AT_BRIDGE="1", XDG_RUNTIME_DIR=str(home),
               DBUS_SESSION_BUS_ADDRESS="unix:path=/nonexistent")
    start = time.monotonic()
    p = subprocess.Popen(command, cwd=home, env=env, start_new_session=True,
                         stdout=subprocess.DEVNULL)
    try:
        wait_for(p, lambda: (home / "start").exists())
        result = dict(kind=trial, bash_ms=round((time.monotonic()-start)*1000))
        if args.startup:
            # Bash can signal before the window is mapped. Time an actual
            # keyboard round trip through the selected tab as well.
            # xdotool --sync sleeps for half a second on some builds.
            # Poll explicitly so an early shell is not penalized for that wait.
            windows = []
            def mapped():
                windows.extend(subprocess.run(
                    ["xdotool", "search", "--onlyvisible", "--name", "Llamp"],
                    text=True, stdout=subprocess.PIPE, timeout=2,
                ).stdout.splitlines())
                return windows
            wait_for(p, mapped)
            result["mapped_ms"] = round((time.monotonic() - start) * 1000)
            x("windowfocus", windows[-1])
            x("type", "--delay", "2", "showpid")
            x("key", "--delay", "1", "Return")
            check = home / "check"
            wait_for(p, lambda: check.exists() and check.read_text().strip())
            result["command_ms"] = round((time.monotonic() - start) * 1000)
            assert check.read_text().strip() == (home / "start").read_text().strip()
            return result
        time.sleep(1)
        ids = x("search", "--onlyvisible", "--name", "Llamp").splitlines()
        win = max(ids, key=lambda w: int(x("getwindowgeometry", "--shell", w).split("WIDTH=")[1].splitlines()[0]))
        x("windowmove", win, 0, 0, "windowsize", win, 1200, 680, "windowfocus", win)
        time.sleep(.65)
        geometry = x("getwindowgeometry", "--shell", win)
        assert "WIDTH=1200" in geometry and "HEIGHT=680" in geometry, geometry
        result["one_mib"] = sample(p.pid)[0]
        for n in range(2, args.tabs+1):
            x("key", "ctrl+shift+t")
            wait_for(p, lambda: len((home / "start").read_text().splitlines()) >= n, 4)
            time.sleep(.24)
        time.sleep(.65)
        geometry = x("getwindowgeometry", "--shell", win)
        assert "WIDTH=1200" in geometry and "HEIGHT=680" in geometry, geometry
        if args.tabs == 5:
            result["five_mib"] = sample(p.pid)[0]
        x("type", "--delay", "8", "loadtest")
        time.sleep(.2)
        start = time.monotonic()
        x("key", "--delay", "1", "Return")
        wait_for(p, lambda: (home / "finished").exists())
        result["producer_ms"] = round((time.monotonic()-start)*1000)
        time.sleep(1.6)
        shells = (home / "start").read_text().splitlines()
        assert len(set(shells)) == args.tabs
        assert (home / "finished").read_text().strip() == shells[-1]
        assert all(psutil.pid_exists(int(pid)) for pid in shells)
        result["output_mib"], cpu = sample(p.pid)
        time.sleep(2)
        result["idle_cpu_ms_2s"] = round((sample(p.pid)[1]-cpu)*1000)
        if args.images:
            ImageGrab.grab(xdisplay=env["DISPLAY"]).save(args.images / (trial+".png"))
        x("type", "--delay", "8", "filltest")
        x("key", "Return")
        wait_for(p, lambda: (home / "full").exists())
        time.sleep(1.6)
        assert (home / "full").read_text().strip() == shells[-1]
        result["full_mib"] = sample(p.pid)[0]
        if args.images:
            ImageGrab.grab(xdisplay=env["DISPLAY"]).save(args.images / (trial+"-full.png"))
        if args.tabs == 5 and (kind in ("gpui", "cpu", "desktop") or (kind == "gtk" and args.fill_all)):
            next_tab = "ctrl+Page_Down" if kind == "gtk" else "ctrl+Tab"
            if args.fill_all:
                for expected in shells[:-1]:
                    x("key", next_tab)
                    time.sleep(.15)
                    x("type", "--delay", "8", "stress")
                    x("key", "Return")
                    check = home / "check"
                    wait_for(p, lambda: check.exists() and check.read_text().strip())
                    assert check.read_text().strip() == expected
                    check.unlink()
                time.sleep(1)
                result["all_full_mib"] = sample(p.pid)[0]
                result.update(profile_cost(psutil.Process(p.pid)))
                x("key", next_tab)
                time.sleep(.2)
            if kind == "gtk":
                return result
            if args.check_scroll:
                # The last tab was in the background while all the others filled.
                def viewport():
                    left = 248 if kind == "desktop" else 0
                    return ImageGrab.grab(xdisplay=env["DISPLAY"]).crop((left, 44, 1200, 680))
                bottom = viewport()
                x("key", "shift+Home")
                wait_for(p, lambda: viewport().tobytes() != bottom.tobytes())
                time.sleep(.15)
                top = viewport()
                if args.images:
                    top.save(args.images / (trial+"-oldest.png"))
                x("key", "shift+Page_Down")
                time.sleep(.15)
                assert viewport().tobytes() != top.tobytes()
                x("key", "shift+Page_Up")
                time.sleep(.15)
                assert viewport().tobytes() == top.tobytes()
                x("key", "shift+End")
                time.sleep(.15)
                assert viewport().tobytes() == bottom.tobytes()
                if kind == "desktop":
                    x("key", "alt+n")
                    time.sleep(.25)
                    assert viewport().tobytes() != bottom.tobytes()
                    result["menu_mib"] = sample(p.pid)[0]
                    x("key", "Escape")
                    wait_for(p, lambda: viewport().tobytes() == bottom.tobytes())
                    if args.workspace:
                        # Keep all five original PTYs alive while exercising
                        # previous history, settings, project palette and SSH.
                        for shortcut, key in [("ctrl+shift+p", "palette"), ("ctrl+r", "history"),
                                              ("ctrl+comma", "settings"), ("ctrl+shift+s", "devices")]:
                            x("key", shortcut)
                            time.sleep(.45)
                            assert viewport().tobytes() != bottom.tobytes(), key
                            result[key+"_mib"] = sample(p.pid)[0]
                            x("key","Escape")
                            wait_for(p, lambda: viewport().tobytes() == bottom.tobytes())
                        time.sleep(.45)
                        result["after_tools_mib"] = sample(p.pid)[0]
                        assert not (home / "unexpected-cli").exists()
                    for width, height in [(1680, 1040), (1200, 680)]:
                        x("windowsize", "--sync", win, width, height)
                        time.sleep(.6)
                        result[f"resized_{width}_mib"] = sample(p.pid)[0]
            for action, expected in [("ctrl+Tab", shells[0]), ("ctrl+shift+w", shells[1])]:
                x("key", action)
                time.sleep(.25)
                # Newer desktops confirm before stopping a live shell. Older
                # reference binaries close it immediately.
                if (kind == "desktop" and action == "ctrl+shift+w"
                        and (Path("/proc") / shells[0]).exists()):
                    x("key", "Down", "Return")
                    wait_for(p, lambda: not (Path("/proc") / shells[0]).exists())
                x("type", "--delay", "8", "showpid")
                x("key", "Return")
                check = home / "check"
                wait_for(p, lambda: check.exists() and check.read_text().strip())
                assert check.read_text().strip() == expected
                check.unlink()
        return result
    finally:
        if p.poll() is None:
            os.killpg(p.pid, signal.SIGTERM)
        p.wait(timeout=5)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cpu-binary", type=Path)
    parser.add_argument("--reference", type=Path, help="another Rust desktop binary to compare")
    parser.add_argument("--lab", type=Path, default=ROOT/"target/release/llamp-lab")
    parser.add_argument("--stable", type=Path, default=Path.home()/".local/bin/llamp")
    parser.add_argument("--native", type=Path, default=Path.home()/".local/bin/termy-native")
    parser.add_argument("--tabs", type=int, choices=[1, 5], default=5)
    parser.add_argument("--images", type=Path)
    parser.add_argument("--check-scroll", action="store_true")
    parser.add_argument("--startup", action="store_true")
    parser.add_argument("--logs", action="store_true")
    parser.add_argument("--workspace", action="store_true",
                        help="simulate 26 projects, 78 agents, two Codex profiles, eight devices and 1000 commands")
    parser.add_argument("--fill-all", action="store_true")
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("kinds", nargs="+", choices=["cpu", "gpui", "desktop", "reference", "gtk", "gtk4"])
    args = parser.parse_args()
    if "reference" in args.kinds and not args.reference:
        parser.error("reference requires --reference")
    if args.startup and (set(args.kinds) - {"gtk", "desktop", "reference"} or args.fill_all or args.check_scroll):
        parser.error("--startup requires a desktop without output workloads")
    if args.fill_all and args.tabs != 5:
        parser.error("--fill-all requires five tabs")
    if args.check_scroll and (args.tabs != 5 or "gtk4" in args.kinds
                              or not set(args.kinds).intersection({"cpu", "gpui", "desktop", "reference"})):
        parser.error("--check-scroll requires five tabs in the Rust lab")
    if "gtk4" in args.kinds and args.tabs != 1:
        parser.error("The optional GTK4 shell only supports --tabs 1")
    args.native = args.native.absolute()
    args.lab = args.lab.resolve()
    args.stable = args.stable.absolute()
    # Do not let xdotool touch the real desktop.
    display = os.environ.get("DISPLAY", "")
    nested = os.environ.get("LLAMP_LAB_XWAYLAND")
    if not any((p.info["name"] == "Xvfb" or (p.info["name"] == "Xwayland" and str(p.pid) == nested))
               and display in (p.info["cmdline"] or [])
               for p in psutil.process_iter(["name", "cmdline"])):
        raise SystemExit("Run via xvfb-run -a -s '-screen 0 1700x1100x24'")
    os.environ["XMODIFIERS"] = "@im=none"
    results = {k: [] for k in args.kinds}
    for _ in range(args.rounds):
        for kind in args.kinds:
            with tempfile.TemporaryDirectory() as tmp:
                row = run(kind, args, Path(tmp))
                results[kind].append(row)
                print(json.dumps(row), flush=True)
                # Allow exiting shells to finish writing to the isolated home.
                time.sleep(.35)
        args.kinds.append(args.kinds.pop(0))
    for k, rows in results.items():
        print(json.dumps(dict(median=k, **{
            col: statistics.median(r[col] for r in rows) for col in rows[0] if col != "kind"
        })))


if __name__ == "__main__":
    main()

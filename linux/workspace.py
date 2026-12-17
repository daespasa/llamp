"""Datos locales de Llamp. Sin autenticación propia ni llamadas de red."""

import datetime as dt
import json
import os
import subprocess
import shutil
import tempfile
import time
from pathlib import Path
from urllib.parse import urlsplit

HOME = Path.home()
CONFIG = (
    Path(os.getenv("XDG_CONFIG_HOME", HOME / ".config")) / "termy" / "workspace.json"
)


def detected_profiles():
    from bridge import request

    try:
        found = {k: Path(v) for k, v in request("profiles").items()}
    except (OSError, ValueError, subprocess.SubprocessError):
        found = {"codex": HOME / ".codex"}
    if (
        "codex-work" in found
        and (HOME / ".local/bin/codex-work").is_file()
        and not found["codex-work"].exists()
    ):
        found["codex-work"] = HOME / ".codex"
    if any(v == found.get("codex") for k, v in found.items() if k != "codex"):
        found.pop("codex", None)
    return dict(
        sorted(found.items(), key=lambda item: (item[0] != "codex-work", item[0]))
    )


PROFILES = detected_profiles()
DEFAULT = next(iter(PROFILES))


def account_name(key):
    return {"codex-work": "Trabajo", "codex-personal": "Personal"}.get(key, key)


def save(data, path=CONFIG):
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile("w", dir=path.parent, delete=False) as tmp:
        json.dump(data, tmp, ensure_ascii=False, indent=2)
    os.replace(tmp.name, path)


def new_agent(name="Codex", prompt=""):
    return {"name": name, "prompt": prompt, "model": "", "effort": "medium"}


def previous_workspace(base):
    # Read the previous Linux WebKit profile only on first launch.
    db = base / "localstorage/tauri_localhost_0.localstorage"
    if not db.is_file():
        return None
    import sqlite3

    with sqlite3.connect(db.as_uri() + "?mode=ro", uri=True) as conn:
        row = conn.execute(
            "SELECT value FROM ItemTable WHERE key=?", ("termy-v1",)
        ).fetchone()
    if not row:
        return None
    cfg = json.loads(row[0].decode("utf-16le") if isinstance(row[0], bytes) else row[0])
    projects = cfg.get("projects") or []
    if not projects:
        return None
    colors = dict(
        zip(
            (
                "Predeterminado",
                "Azul",
                "Menta",
                "Violeta",
                "Rosa",
                "Coral",
                "Ámbar",
                "Verde",
            ),
            ("default", "blue", "mint", "violet", "pink", "coral", "amber", "green"),
        )
    )
    for p in projects:
        p["color"] = colors.get(p.get("color"), "default")
        p["group"] = p.get("group") or "Proyectos"
        p["agents"] = [
            {**new_agent(), **a, "prompt": a.get("instruction", "")}
            for a in p.get("agents", [])
        ]
    selection = next(
        (i for i, p in enumerate(projects) if p["path"] == cfg.get("selected")), 0
    )
    devices = []
    for d in cfg.get("devices", [{"host": h} for h in cfg.get("hosts", [])]):
        host = d.get("host", "")
        if host:
            devices.append(
                {
                    **d,
                    "color": colors.get(d.get("color"), "default"),
                    "name": d.get("name") or host,
                    "target": (d["user"] + "@" if d.get("user") else "") + host,
                    "port": str(d.get("port", "")),
                }
            )
    return dict(
        projects=projects,
        selected=selection,
        devices=devices,
        nickname=cfg.get("name", ""),
        default_account=cfg.get("account", DEFAULT),
        font=max(8, min(26, round(cfg.get("font", 16) * 0.75))),
        notifications=cfg.get("alerts", False),
        accent=cfg.get("accent", "Menta"),
        favorites=[i for i, p in enumerate(projects) if p.get("favorite")],
        collapsed=cfg.get("collapsed", []),
        hidden_hosts=cfg.get("hiddenHosts", []),
        vault=cfg.get("vault"),
        restore=bool(cfg.get("restore")),
        open_projects=cfg.get("openProjects", []),
        manual=cfg.get("localTools", []),
    )


def load(path=CONFIG):
    if path.exists():
        return json.loads(path.read_text())
    previous = (
        Path(os.getenv("XDG_DATA_HOME", HOME / ".local/share"))
        / "io.github.daespasa.termy"
    )
    data = previous_workspace(previous) if path == CONFIG else None
    if path == CONFIG:
        old = previous / "commands.sqlite3"
        new = previous.parent / "termy/commands.sqlite3"
        if old.is_file() and not new.exists():
            new.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
            with tempfile.NamedTemporaryFile(dir=new.parent) as tmp:
                from contextlib import closing
                import sqlite3

                with closing(
                    sqlite3.connect(old.as_uri() + "?mode=ro", uri=True)
                ) as src, closing(sqlite3.connect(tmp.name)) as dst:
                    src.backup(dst)
                os.link(tmp.name, new)
    if data is None:
        data = dict(
            projects=[dict(name="Inicio", group="Local", path=str(HOME), agents=[])],
            selected=0,
            font=12,
            favorites=[],
            collapsed=[],
            welcome=True,
        )
    save(data, path)
    return data


def git_info(path):
    def git(*args):
        return subprocess.check_output(
            ["git", "-C", path, *args], timeout=4, stderr=subprocess.DEVNULL, text=True
        )

    try:
        branch = (
            git("branch", "--show-current").strip()
            or git("rev-parse", "--short", "HEAD").strip()
        )
        paths = [
            line[9:]
            for line in git("worktree", "list", "--porcelain", "-z").split("\0")
            if line.startswith("worktree ") and Path(line[9:]).is_dir()
        ]
        return branch, list(dict.fromkeys([path, *paths]))
    except (OSError, subprocess.SubprocessError):
        return "Sin rama", [path]


def address(value):
    value = value.strip()
    if "://" not in value:
        value = (
            "http://"
            if value.startswith(("localhost", "127.", "[::1]"))
            else "https://"
        ) + value
    try:
        parts = urlsplit(value)
        if (
            parts.scheme in ("http", "https")
            and parts.hostname
            and not parts.username
            and not any(c.isspace() for c in value)
        ):
            return value
    except ValueError:
        pass
    raise ValueError("Introduce una dirección HTTP o HTTPS válida.")


def command(profile, agent=None, image=None, resume=False):
    if profile not in PROFILES:
        raise ValueError("Cuenta desconocida")
    wrapper = HOME / ".local/bin" / profile
    search = os.pathsep.join(
        [
            os.environ.get("PATH", "/usr/bin:/bin"),
            str(HOME / "bin"),
            *(
                str(d)
                for d in sorted(
                    (HOME / ".nvm/versions/node").glob("*/bin"), reverse=True
                )
            ),
        ]
    )
    native = shutil.which(profile, path=search) or shutil.which("codex", path=search)
    if wrapper.is_file():
        args = [str(wrapper)]
    elif native and Path(native).name == profile:
        args = [native]
    elif native:
        args = ["/usr/bin/env", "CODEX_HOME=" + str(PROFILES[profile]), native]
    else:
        args = [str(wrapper)]
    if agent:
        if agent["model"]:
            args += ["--model", agent["model"]]
        for key, value in (
            ("developer_instructions", agent["prompt"]),
            ("model_reasoning_effort", agent["effort"]),
        ):
            if value:
                args += ["-c", key + "=" + json.dumps(value, ensure_ascii=False)]
    if image:
        args += ["--image", str(image)]
    if resume:
        args.append("resume")
    return args


def limits(line):
    if b'"rate_limits"' not in line or b'"token_count"' not in line:
        return None
    try:
        obj = json.loads(line)
        if obj["type"] != "event_msg" or obj["payload"]["type"] != "token_count":
            return None
        sample = obj["payload"]["rate_limits"]
        if not sample or sample.get("limit_id") not in (None, "codex"):
            return None
        stamp = dt.datetime.fromisoformat(obj["timestamp"]).timestamp()
        windows = []
        for field in ("primary", "secondary"):
            w = sample.get(field)
            if w and w.get("resets_at") and w.get("window_minutes"):
                windows.append(
                    (
                        int(w["window_minutes"]),
                        max(0, min(100, 100 - float(w["used_percent"]))),
                        int(w["resets_at"]),
                    )
                )
        if windows:
            return stamp, windows
    except (ValueError, KeyError, TypeError, AttributeError, OverflowError):
        return None


READER = Path(__file__).resolve().parent / "target/release/termy-quota"
_CACHE = {}


def snapshots(paths):
    if paths and READER.is_file():
        try:
            raw = subprocess.check_output([READER, *paths], timeout=4)
            items = [json.loads(row) for row in raw.splitlines()]
            if len(items) == len(paths):
                return [
                    (
                        (
                            dt.datetime.fromisoformat(item[0]).timestamp(),
                            list(map(tuple, item[1])),
                        )
                        if item
                        else None
                    )
                    for item in items
                ]
        except (OSError, ValueError, TypeError, IndexError, subprocess.SubprocessError):
            pass
    return [read_snapshot(path) for path in paths]


def read_snapshot(path):
    try:
        with path.open("rb") as stream:
            stream.seek(max(0, path.stat().st_size - 1024 * 1024))
            for line in reversed(stream.readlines()):
                sample = limits(line)
                if sample:
                    return sample
    except OSError:
        pass
    return None


def quota(root):
    """Cache only compact readings. Recompute expiry even for unchanged files."""
    today = dt.date.today()
    files = {}
    for days in range(9):
        folder = (
            root / "sessions" / (today - dt.timedelta(days=days)).strftime("%Y/%m/%d")
        )
        try:
            with os.scandir(folder) as entries:
                for entry in entries:
                    if entry.name.endswith(".jsonl") and entry.is_file(
                        follow_symlinks=False
                    ):
                        st = entry.stat(follow_symlinks=False)
                        files[Path(entry.path)] = (
                            st.st_mtime_ns,
                            st.st_size,
                            st.st_ino,
                        )
        except OSError:
            continue
    recent = sorted(files, key=files.get, reverse=True)[:12]
    cache = _CACHE.get(root, {})
    changed = [p for p in recent if p not in cache or cache[p][0] != files[p]]
    samples = dict(zip(changed, snapshots(changed), strict=True)) if changed else {}
    cache = {p: (files[p], samples[p]) if p in samples else cache[p] for p in recent}
    _CACHE[root] = cache
    newest = max((v for _, v in cache.values() if v), default=None, key=lambda x: x[0])
    if not newest:
        return None, []
    return newest[0], [
        (mins, left if reset > time.time() else None, reset)
        for mins, left, reset in newest[1]
    ]

"""Conectores de lectura. El token de Jira permanece en su servidor."""

import base64
import hashlib
import json
import re
import subprocess
from pathlib import Path
from urllib.parse import quote

HOME = Path.home()
from workspace import CONFIG

path = CONFIG.with_name("connections.json")
settings = json.loads(path.read_text()) if path.is_file() else {}
VAULT = Path(settings["vault"]) if settings.get("vault") else None
READER = Path(settings["reader"]) if settings.get("reader") else None
REVIEWED = settings.get("sha256")
HOST = settings.get("host", "")
URL = settings.get("url", "").rstrip("/")
TICKET = re.compile(r"\b[A-Z][A-Z0-9_]{1,14}-[1-9][0-9]{0,8}\b")


def branch_ticket(branch):
    found = TICKET.search(branch.upper().replace("_", "-"))
    return found[0] if found else ""


def issues(text, sprint=False):
    if not READER:
        from bridge import request

        rows = request("jira_search", text=text, sprint=sprint)
        if isinstance(rows, dict):
            raise ValueError(rows["error"])
        return rows
    if not READER or not re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_.-]*", HOST):
        raise ValueError(
            "Configura el lector de Jira en connections.json o utiliza acli desde Herramientas."
        )
    script = READER.read_bytes()
    if hashlib.sha256(script).hexdigest() != REVIEWED:
        raise ValueError(
            "Ha cambiado el lector de Jira. Revisa la versión antes de conectarte."
        )
    criteria = json.dumps(
        {"query": text.strip()[:120], "sprint": bool(sprint)}
    ).encode()
    encoded = base64.urlsafe_b64encode(criteria).decode().rstrip("=")
    proc = subprocess.run(
        [
            "/usr/bin/ssh",
            "-T",
            "-o",
            "BatchMode=yes",
            "-o",
            "ConnectTimeout=5",
            "-o",
            "ClearAllForwardings=yes",
            "-o",
            "ForwardAgent=no",
            HOST,
            "python3",
            "-",
            "search",
            encoded,
        ],
        input=script,
        capture_output=True,
        check=False,
        timeout=20,
    )
    if proc.returncode:
        raise ValueError(
            "No se pudo consultar Jira. Comprueba el acceso SSH."
            if proc.returncode == 255
            else "Jira no respondió correctamente. Revisa el acceso del preparador y el filtro."
        )
    rows = json.loads(proc.stdout)
    if not isinstance(rows, list):
        raise TypeError("Respuesta de Jira inesperada.")
    return [
        r
        for r in rows
        if isinstance(r, dict) and TICKET.fullmatch(str(r.get("key", "")))
    ]


def project_id(directory):
    try:
        raw = subprocess.check_output(
            [HOME / ".local/bin/cerebro", "projects"],
            timeout=4,
            stderr=subprocess.DEVNULL,
        )
        for project in json.loads(raw):
            if directory in project["roots"] and re.fullmatch(r"[\w-]+", project["id"]):
                return project["id"]
    except (OSError, ValueError, KeyError, subprocess.SubprocessError):
        pass
    return None


def safe_note(vault, path):
    actual = path.resolve(strict=True)
    if (
        not actual.is_relative_to(vault.resolve())
        or actual.suffix.lower() != ".md"
        or not actual.is_file()
    ):
        raise ValueError("La nota debe estar dentro de la bóveda.")
    return actual


def notes(directory, query="", only_project=True, vault=VAULT, relative=""):
    if not vault or not vault.is_dir():
        raise ValueError("No se encuentra la bóveda.")
    pid = None if relative else project_id(directory) or Path(directory).name
    sub = (
        vault / relative if relative else vault / "10-Proyectos" / pid if pid else None
    )
    if sub and not sub.resolve().is_relative_to(vault.resolve()):
        raise ValueError("La carpeta de notas debe estar en la bóveda.")
    scoped = only_project and sub and sub.is_dir()
    folder = sub if scoped else vault
    hits = []
    terms = query.casefold().split()
    for path in folder.rglob("*.md"):
        rel = path.relative_to(vault)
        if any(s.startswith(".") for s in rel.parts) or path.is_symlink():
            continue
        if not all(t in str(rel).casefold() for t in terms):
            continue
        try:
            safe_note(vault, path)
            weight = (
                0
                if sub and path == sub / "Estado.md"
                else 1 if sub and sub in path.parents else 2
            )
            hits.append((weight, -path.stat().st_mtime, str(rel)))
        except (ValueError, OSError):
            continue
    return [x[2] for x in sorted(hits)[:100]], bool(scoped)


def read_note(rel, vault=VAULT):
    file = safe_note(vault, vault / rel)
    with file.open(encoding="utf-8", errors="replace") as stream:
        return stream.read(64001)


def note_url(rel, vault=VAULT):
    return "obsidian://open?path=" + quote(str(safe_note(vault, vault / rel)), safe="")

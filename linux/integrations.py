"""Explicit, cancellable discovery. Detected programs never run during a scan."""

import json
import shutil
import subprocess
from pathlib import Path
from widgets import Gtk, GLib, add, box, button, label, scroll
from bridge import HELPER
from workspace import command


def choose(win, title, multiple=False, file=False):
    dlg = Gtk.FileChooserDialog(
        title=title,
        transient_for=win,
        modal=True,
        action=(
            Gtk.FileChooserAction.OPEN if file else Gtk.FileChooserAction.SELECT_FOLDER
        ),
    )
    dlg.set_select_multiple(multiple)
    dlg.add_buttons("Cancelar", Gtk.ResponseType.CANCEL, "Elegir", Gtk.ResponseType.OK)
    try:
        return dlg.get_filenames() if dlg.run() == Gtk.ResponseType.OK else []
    finally:
        dlg.destroy()


def scan(win, title, **payload):
    dialog = Gtk.Dialog(title=title, transient_for=win, modal=True)
    dialog.add_button("Cancelar", Gtk.ResponseType.CANCEL)
    add(dialog.get_content_area(), label(title + "…"), True)
    dialog.set_default_size(360, 120)
    dialog.show_all()
    try:
        with subprocess.Popen(
            [HELPER],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        ) as proc:
            proc.stdin.write(json.dumps(payload).encode())
            proc.stdin.close()
            # Drain stdout asynchronously, including large project catalogs.
            from concurrent.futures import ThreadPoolExecutor

            with ThreadPoolExecutor(max_workers=1) as pool:
                job = pool.submit(proc.stdout.read)

                def check():
                    if job.done():
                        dialog.response(Gtk.ResponseType.OK)
                        return False
                    return True

                timer = GLib.timeout_add(60, check)
                if dialog.run() != Gtk.ResponseType.OK:
                    if not job.done():
                        GLib.source_remove(timer)
                    proc.kill()
                    return
                return json.loads(job.result())
    except (OSError, ValueError):
        win.warn(
            "No se pudo completar la detección. Comprueba las rutas y la instalación."
        )
    finally:
        dialog.destroy()


def import_projects(win):
    roots = choose(win, "Carpetas que contienen repositorios Git", True)
    if not roots or not win.warn(
        "¿Buscar repositorios Git dentro de estas carpetas?\n" + "\n".join(roots), True
    ):
        return
    result = scan(
        win,
        "Buscando repositorios",
        op="projects",
        roots=roots,
        existing=[p["path"] for p in win.projects],
    )
    if not result:
        return
    dlg = Gtk.Dialog(title="Importar proyectos Git", transient_for=win, modal=True)
    dlg.set_default_size(600, 440)
    dlg.add_buttons(
        "Cancelar", Gtk.ResponseType.CANCEL, "Importar selección", Gtk.ResponseType.OK
    )
    body = add(dlg.get_content_area(), box(True, 8, pad=14), True)
    add(
        body,
        label(f'{len(result["rows"])} repositorios · {result["skipped"]} omitidos'),
    )
    group = add(body, Gtk.Entry(placeholder_text="Grupo · Proyectos"))
    rows = box(True, 4)
    add(body, scroll(rows), True)
    choices = []
    for row in result["rows"]:
        p = row["project"]
        check = add(
            rows,
            Gtk.CheckButton(label=p["name"] + (" · Importado" if row["known"] else "")),
        )
        check.set_sensitive(not row["known"])
        add(rows, label(p["path"], "mini", True))
        if not row["known"]:
            choices.append((check, p))
    dlg.show_all()
    if dlg.run() == Gtk.ResponseType.OK:
        for check, p in choices:
            if check.get_active():
                p["group"] = group.get_text().strip() or "Proyectos"
                win.projects.append(p)
        win.save()
        win.set_mode(False)
    dlg.destroy()


SERVICES = {
    "gh": [
        ("Acceder", ["auth", "login", "--web"]),
        ("Estado", ["auth", "status"]),
        ("Cambiar", ["auth", "switch"]),
        ("Repos", ["repo", "list", "--limit", "50"]),
        ("PR", ["pr", "status"]),
    ],
    "glab": [
        ("Acceder", ["auth", "login"]),
        ("Estado", ["auth", "status"]),
        ("Repos", ["repo", "list"]),
        ("MR", ["mr", "list"]),
    ],
    "acli": [
        ("Acceder", ["jira", "auth", "login", "--web"]),
        ("Estado", ["jira", "auth", "status"]),
        (
            "Jira",
            [
                "jira",
                "workitem",
                "search",
                "--jql",
                "assignee = currentUser() AND resolution = Unresolved ORDER BY updated DESC",
                "--limit",
                "50",
            ],
        ),
    ],
}


def tools(win):
    manual = win.data.setdefault("manual", [])
    info = scan(win, "Herramientas y cuentas", op="clients", manual=manual)
    if not info:
        return
    dlg = Gtk.Dialog(title="Herramientas y cuentas", transient_for=win, modal=True)
    dlg.set_default_size(630, 460)
    dlg.add_button("Cerrar", Gtk.ResponseType.CLOSE)
    body = box(True, 8, pad=14)
    add(dlg.get_content_area(), scroll(body), True)

    def launch(argv, title):
        dlg.response(Gtk.ResponseType.OK)
        win.run(argv, title)

    for service, actions in SERVICES.items():
        row = add(body, box(spacing=5))
        key = {"gh": "github", "glab": "gitlab", "acli": "jira"}[service]
        add(row, label(key.capitalize() + " · " + service), True)
        path = shutil.which(service)
        if path:
            for title, args in actions:
                add(
                    row,
                    button(
                        title,
                        lambda a=[path, *args], t=key + " · " + title: launch(a, t),
                    ),
                )
        else:
            add(row, label("Sin instalar", "mini"))
        if key != "jira" and info["info"].get(key):
            add(body, label(", ".join(info["info"][key]), "mini", True))
    add(
        body,
        button(
            "Iniciar sesión en Codex · " + win.profile,
            lambda: launch(command(win.profile) + ["login"], "Codex"),
        ),
    )
    for name in ("claude", "gemini", "opencode", "copilot"):
        path = shutil.which(name)
        if path:
            add(body, button(name, lambda p=path, n=name: launch([p], n)))
    add(body, label("Clientes detectados", "section"))
    for item in info["clients"]:
        add(body, label(" · ".join([item["name"], *item["aliases"]]), "muted", True))

    def remove(item, row):
        manual.remove(item)
        row.destroy()
        win.save()

    def entry(item):
        row = add(body, box(spacing=5))
        add(row, label(item["path"], "mini", True), True)
        add(row, button("Quitar", lambda: remove(item, row)))
        row.show_all()

    def register():
        selected = choose(dlg, "Registrar ejecutable local", file=True)
        if selected and not any(m["path"] == selected[0] for m in manual):
            item = dict(path=selected[0], name=Path(selected[0]).name)
            manual.append(item)
            entry(item)
            win.save()

    add(body, button("Añadir herramienta local", register))
    for item in manual:
        entry(item)
    dlg.show_all()
    dlg.run()
    dlg.destroy()

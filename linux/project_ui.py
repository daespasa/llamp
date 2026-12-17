from copy import deepcopy

from devices import aliases, ssh_args, device_info, device_key, device_search
from widgets import Gtk, add, box, button, clear, icon, label, scroll

ICONS = {
    "folder": "Carpeta",
    "utilities-terminal": "Terminal",
    "git": "Git",
    "web-browser": "Web",
    "server": "Servidor",
    "blocks": "Aplicación",
    "workflow": "Flujo",
    "branch": "Rama",
    "starred": "Estrella",
    "image-x-generic": "Imagen",
    "accessories-text-editor": "Notas",
}
COLORS = {
    "default": ("Predeterminado", None),
    "blue": ("Azul", "#86baff"),
    "mint": ("Menta", "#69debb"),
    "violet": ("Violeta", "#b8a0ff"),
    "pink": ("Rosa", "#ff9bcf"),
    "coral": ("Coral", "#ff9288"),
    "amber": ("Ámbar", "#f6c471"),
    "green": ("Verde", "#a9da80"),
}


def project_icon(p):
    glyph = p.get("icon")
    return icon(
        glyph if glyph in ICONS else "folder",
        COLORS.get(p.get("color"), COLORS["default"])[1],
    )


def panel(win, title):
    dialog = Gtk.Dialog(title=title, transient_for=win, modal=True)
    dialog.get_style_context().add_class("editor")
    dialog.set_default_size(495, -1)
    return dialog, add(dialog.get_content_area(), box(True, 9, pad=18), True)


def project_dialog(win, project):
    draft = deepcopy(project)
    dialog, body = panel(win, "Editar proyecto")
    dialog.add_button("Cancelar", Gtk.ResponseType.CANCEL)
    save = dialog.add_button("Guardar", Gtk.ResponseType.OK)
    save.get_style_context().add_class("suggested-action")
    dialog.set_default_response(Gtk.ResponseType.OK)
    entries = {}
    top = add(body, box(spacing=10))
    for key, title in [
        ("name", "Nombre"),
        ("group", "Grupo"),
        ("subtitle", "Descripción opcional"),
        ("notesFolder", "Obsidian · carpeta relativa en la bóveda"),
    ]:
        col = add(top, box(True, 4), True) if key in ("name", "group") else body
        add(col, label(title, "muted"))
        field = entries[key] = add(
            col, Gtk.Entry(text=draft.get(key, ""), activates_default=True)
        )
        field.get_accessible().set_name(title)

    def validate(*_):
        save.set_sensitive(
            all(entries[k].get_text().strip() for k in ("name", "group"))
        )

    for entry in entries.values():
        entry.connect("changed", validate)
    validate()
    appearance(body, draft)
    line = add(body, box(spacing=6))
    add(line, label("Agentes del proyecto", "section"), True)
    add(line, button("Nuevo agente", lambda: agent(), "list-add", style="small"))
    rows = box(True, 2)
    add(body, scroll(rows), True).set_size_request(-1, 142)

    def agent(item=None):
        win.edit_agent(item, draft, dialog)
        refresh()

    def remove(item):
        if win.warn("¿Eliminar " + item["name"] + " de este proyecto?", True, dialog):
            draft["agents"].remove(item)
            refresh()

    def refresh():
        clear(rows)
        for item in draft["agents"]:
            row = add(rows, box(spacing=4))
            name = add(row, label(item["name"], clip=True), True)
            name.set_tooltip_text(item["name"])
            add(row, label(item["effort"], "mini"))
            add(
                row,
                button(
                    None,
                    lambda a=item: agent(a),
                    "document-edit",
                    "Editar agente",
                    "small",
                ),
            )
            add(
                row,
                button(
                    None,
                    lambda a=item: remove(a),
                    "user-trash",
                    "Eliminar agente",
                    "small",
                ),
            )
        if not draft["agents"]:
            add(rows, label("Sin agentes en este proyecto", "muted"))
        rows.show_all()

    refresh()
    dialog.show_all()
    accepted = dialog.run() == Gtk.ResponseType.OK
    if accepted:
        draft.update({k: field.get_text().strip() for k, field in entries.items()})
        project.update(draft)
    dialog.destroy()
    return accepted


def appearance(body, draft):
    icons = add(body, box(spacing=3))
    colors = add(body, box(spacing=3))

    def paint():
        clear(icons)
        clear(colors)
        for key, name in ICONS.items():
            w = add(
                icons,
                button(None, lambda k=key: choose("icon", k), tip=name, style="choice"),
            )
            w.get_child().set_halign(Gtk.Align.CENTER)
            add(w.get_child(), project_icon(dict(draft, icon=key)))
            if draft.get("icon", "folder") == key:
                w.get_style_context().add_class("selected")
        for key, (name, color) in COLORS.items():
            w = add(
                colors,
                button(
                    None, lambda k=key: choose("color", k), tip=name, style="choice"
                ),
            )
            w.get_child().set_halign(Gtk.Align.CENTER)
            mark = add(w.get_child(), label(""))
            mark.set_markup(
                '<span foreground="{}" size="large">{}</span>'.format(
                    color or "#c9ccd4", "●" if color else "○"
                )
            )
            if draft.get("color", "default") == key:
                w.get_style_context().add_class("selected")
        icons.show_all()
        colors.show_all()

    def choose(key, value):
        draft[key] = value
        paint()

    paint()


def device_editor(parent, item=None):
    from datetime import date
    from uuid import uuid4

    draft = dict(item or {})
    draft.setdefault("icon", "server")
    dialog, body = panel(parent, "Editar dispositivo" if item else "Añadir dispositivo")
    dialog.add_button("Cancelar", Gtk.ResponseType.CANCEL)
    ok = dialog.add_button("Guardar", Gtk.ResponseType.OK)
    ok.get_style_context().add_class("suggested-action")
    dialog.set_default_response(Gtk.ResponseType.OK)
    fields = {}

    def line(*pairs):
        row = add(body, box(spacing=10))
        for key, title in pairs:
            col = add(row, box(True, 3), True)
            add(col, label(title, "muted"))
            entry = add(col, Gtk.Entry(text=draft.get(key, ""), activates_default=True))
            entry.get_accessible().set_name(title)
            fields[key] = entry

    line(("name", "Nombre"), ("subtitle", "Descripción"))
    appearance(body, draft)
    line(("target", "Alias o usuario@host"), ("port", "Puerto opcional"))
    if item and device_key(item).startswith("alias:"):
        fields["target"].set_editable(False)
    line(("group", "Grupo"), ("type", "Tipo de dispositivo"))
    pin = add(body, Gtk.CheckButton(label="Fijar dispositivo"))
    pin.set_active(draft.get("pin", False))
    line(("os", "Sistema operativo"), ("version", "Versión"))
    line(("specs", "Características"), ("tags", "Etiquetas"))
    fields["specs"].set_placeholder_text("4 CPU · 8 GB RAM")
    fields["tags"].set_placeholder_text("Web, pruebas")
    line(("created", "Alta"), ("review", "Próxima revisión"))
    for key in ["created", "review"]:
        fields[key].set_placeholder_text("AAAA-MM-DD")
    error = add(body, label("", "muted"))
    dialog.show_all()
    while dialog.run() == Gtk.ResponseType.OK:
        draft.update({k: v.get_text().strip() for k, v in fields.items()})
        try:
            ssh_args(draft["target"], draft["port"])
        except ValueError:
            error.set_text("Revisa el destino y el puerto SSH (1–65535).")
            continue
        try:
            for k in ("created", "review"):
                if draft[k] and date.fromisoformat(draft[k]).isoformat() != draft[k]:
                    raise ValueError()
        except ValueError:
            fields[k].grab_focus()
            error.set_text("Usa una fecha válida con formato AAAA-MM-DD.")
            continue
        draft["pin"] = pin.get_active()
        draft["name"] = draft["name"] or draft["target"]
        draft["id"] = device_key(item) if item else str(uuid4())
        dialog.destroy()
        return draft
    dialog.destroy()


def devices_dialog(win):
    from uuid import uuid4

    dialog, body = panel(win, "Dispositivos SSH")
    dialog.add_button("Cerrar", Gtk.ResponseType.CLOSE)
    line = add(body, box(spacing=6))
    query = add(
        line, Gtk.SearchEntry(placeholder_text="Nombre, alias, SO o etiqueta"), True
    )
    add(line, button("Añadir", lambda: edit(), "list-add", style="raised"))
    rows = box(True, 3)
    add(body, scroll(rows), True).set_size_request(-1, 352)
    saved = win.data.setdefault("devices", [])
    for d in saved:
        if "id" not in d:
            d["id"] = str(uuid4())
    try:
        hosts = aliases()
    except OSError:
        hosts = []
        add(body, label("No se pudo leer ~/.ssh/config", "muted"))
    add(body, label("Cada conexión se abre fuera de los proyectos.", "muted"))

    def edit(item=None):
        dest = device_editor(dialog, item)
        if dest:
            if item in saved:
                item.update(dest)
            else:
                saved.append(dest)
            win.save()
            win.update_device(dest)
            query.set_text("")
            refresh()

    def remove(item):
        imported = device_key(item).startswith("alias:")
        if win.warn(
            (
                "¿Restablecer el alias de OpenSSH?"
                if imported
                else "¿Quitar " + item["name"] + " de Llamp?"
            ),
            True,
            dialog,
        ):
            saved.remove(item)
            win.save()
            if imported:
                win.update_device(
                    dict(
                        name=item["target"],
                        target=item["target"],
                        port="",
                        icon="server",
                    )
                )
            refresh()

    def hide(alias):
        win.data.setdefault("hidden_hosts", []).append(alias)
        win.save()
        refresh()

    def reveal():
        win.data["hidden_hosts"] = []
        win.save()
        refresh()

    def link(item):
        if item not in saved:
            item["id"] = device_key(item)
            saved.append(item)
        projects = item.setdefault("projects", [])
        path = win.project["path"]
        if path in projects:
            projects.remove(path)
        else:
            projects.append(path)
        win.save()
        refresh()

    def connect(item, transfer=False):
        try:
            args = ssh_args(item["target"], item["port"])
            if transfer:
                user, sep, host = item["target"].rpartition("@")
                target = user + sep + ("[" + host + "]" if ":" in host else host)
                args = [
                    "/usr/bin/sftp",
                    *(["-P", item["port"]] if item["port"] else []),
                    "--",
                    target,
                ]
        except ValueError:
            win.warn("Destino SSH no válido.", parent=dialog)
            return
        dialog.response(Gtk.ResponseType.OK)
        win.open_device(item, args)

    def refresh(*_):
        clear(rows)
        term = query.get_text().strip().casefold()
        known = {device_key(d) for d in saved}
        imported = [
            dict(name=h, target=h, port="", icon="server")
            for h in hosts
            if "alias:" + h.casefold() not in known
            and h not in win.data.get("hidden_hosts", [])
            and not any(d["target"] == h and not d["port"] for d in saved)
        ]
        for heading, items in [
            ("Guardados", saved),
            ("Alias de ~/.ssh/config", imported),
        ]:
            matches = [d for d in items if term in device_search(d)]
            matches.sort(
                key=lambda d: (
                    win.project["path"] not in d.get("projects", []),
                    not d.get("pin", False),
                    d.get("group", ""),
                )
            )
            if matches:
                add(rows, label(heading, "section"))
            for d in matches:
                row = add(rows, box(spacing=4))
                launch = add(
                    row,
                    button(
                        None,
                        lambda x=d: connect(x),
                        tip="Conectar a " + d["name"],
                        style="item",
                    ),
                    True,
                )
                add(launch.get_child(), project_icon({"icon": "server", **d}))
                col = add(launch.get_child(), box(True, 2), True)
                add(col, label(d["name"], clip=True))
                target = d["target"] + (" · " + d["port"] if d["port"] else "")
                details = device_info(d)
                if details or target != d["name"]:
                    add(col, label(details or target, "subtitle", True))
                if details:
                    launch.set_tooltip_text(target + "\n" + details)
                add(launch.get_child(), icon("go-next"))
                if isinstance(win.index, int) and win.index >= 0:
                    linked = win.project["path"] in d.get("projects", [])
                    add(
                        row,
                        button(
                            None,
                            lambda x=d: link(x),
                            "starred",
                            ("Desvincular de " if linked else "Vincular a ")
                            + win.project["name"],
                            "accent small" if linked else "small",
                        ),
                    )
                add(row, button("SFTP", lambda x=d: connect(x, True)))
                add(
                    row,
                    button(
                        None,
                        lambda x=d: edit(x),
                        "document-edit",
                        "Editar dispositivo",
                        "small",
                    ),
                )
                if items is imported:
                    add(
                        row,
                        button(
                            None,
                            lambda h=d["target"]: hide(h),
                            "window-close",
                            "Ocultar alias",
                            "small",
                        ),
                    )
                if items is saved:
                    reset = device_key(d).startswith("alias:")
                    add(
                        row,
                        button(
                            None,
                            lambda x=d: remove(x),
                            "view-refresh" if reset else "user-trash",
                            "Restablecer" if reset else "Quitar",
                            "small",
                        ),
                    )
        if win.data.get("hidden_hosts"):
            add(rows, button("Mostrar alias ocultos", reveal, "view-refresh"))
        if not rows.get_children():
            add(
                rows,
                label(
                    (
                        "Sin coincidencias"
                        if term
                        else "Añade un destino o define un alias en ~/.ssh/config."
                    ),
                    "muted",
                ),
            )
        rows.show_all()

    query.connect("search-changed", refresh)
    refresh()
    dialog.show_all()
    dialog.run()
    dialog.destroy()

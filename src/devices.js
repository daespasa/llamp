import { appearanceOptions, deviceIcon, deviceColor } from "./projects";
import { btn, tool, el, line, dlg, modal, item, fail } from "./ui";
import { control } from "./profile";

const types = [
  ["Servidor", "Servidor"],
  ["Ordenador", "Ordenador"],
  ["NAS", "NAS"],
  ["Placa", "Placa"],
  ["Red", "Equipo de red"],
  ["Otro", "Otro"],
];
const valid = /^[a-zA-Z0-9_.][a-zA-Z0-9_.-]{0,249}$/;
function validHost(value) {
  if (valid.test(value)) return true;
  if (!/^[a-fA-F0-9:.]+$/.test(value) || !value.includes(":")) return false;
  try {
    return !!new URL("http://[" + value + "]/").hostname;
  } catch {
    return false;
  }
}
const target = (d) =>
  (d.user ? d.user + "@" : "") +
  (d.host.includes(":") ? "[" + d.host + "]" : d.host) +
  (d.port ? ":" + d.port : "");
const device = (host) => ({
  host,
  name: host,
  user: "",
  port: "",
  group: "",
  type: "Servidor",
  pin: false,
});
const key = (d) => JSON.stringify([d.user, d.host, d.port]);

export function devices({ cfg, save, info, render, launch, scan, project }) {
  if (!cfg.devices) {
    cfg.devices = [...new Set(cfg.hosts || [])].map(device);
  }
  cfg.hiddenHosts ??= [];
  const imported = (d) => !cfg.devices.includes(d);
  function entries() {
    const saved = new Set(cfg.devices.map((d) => d.host));
    return [
      ...cfg.devices,
      ...info()
        .ssh.filter((h) => !saved.has(h) && !cfg.hiddenHosts.includes(h))
        .map(device),
    ].sort(
      (a, b) =>
        Number(b.pin) - Number(a.pin) ||
        a.name.localeCompare(b.name, "es", { numeric: true }),
    );
  }
  function details(d) {
    return [d.subtitle, d.os, d.version, d.specs, d.tags, d.created, d.review]
      .filter(Boolean)
      .join(" · ");
  }
  function search(d) {
    return [d.name, target(d), d.group, d.type, details(d)].join(" ");
  }
  function open(d, kind = "ssh") {
    if (info().tools[kind] === false)
      return fail(
        "Instala el cliente " + kind + " de OpenSSH y actualiza la detección.",
      );
    launch({
      kind,
      device: d,
      alias: d.host,
      destination: target(d),
      user: d.user,
      port: d.port,
      title: (kind === "sftp" ? "SFTP · " : "") + d.name,
    });
  }
  function linked(d) {
    return d.projects?.includes(project().path);
  }
  function toggleProject(d) {
    if (imported(d)) cfg.devices.push(d);
    const paths = new Set(d.projects);
    const path = project().path;
    if (paths.has(path)) paths.delete(path);
    else paths.add(path);
    d.projects = [...paths];
    commit();
  }
  function projectMenu() {
    const list = cfg.devices.filter(linked);
    if (!list.length) return;
    dlg.append(el("hr"), el("h3", "", "Dispositivos del proyecto"));
    for (const d of list)
      dlg.append(
        line(
          item(d.name, "utilities-terminal", () => open(d), target(d)),
          item("SFTP", null, () => open(d, "sftp")),
        ),
      );
  }
  function forget(path) {
    for (const d of cfg.devices)
      if (d.projects) d.projects = d.projects.filter((p) => p !== path);
  }
  function commit() {
    cfg.hosts = [
      ...new Set(
        cfg.devices.filter((d) => !d.user && !d.port).map((d) => d.host),
      ),
    ];
    save();
    render();
  }
  function pin(d) {
    if (imported(d)) cfg.devices.push(d);
    d.pin = !d.pin;
    commit();
  }
  function remove(d) {
    const fromFile = info().ssh.includes(d.host);
    modal(fromFile ? "Ocultar acceso" : "Eliminar acceso");
    dlg.append(
      el("p", "", d.name + " · " + target(d)),
      el(
        "p",
        "",
        fromFile
          ? "Se quitarán los ajustes locales y se ocultará el alias de OpenSSH. Puedes volver a mostrarlo en Dispositivos."
          : "Solo se borrará este acceso de Llamp. Las sesiones abiertas seguirán funcionando.",
      ),
    );
    dlg.append(
      line(
        item("Cancelar", null, manager),
        item(fromFile ? "Ocultar" : "Eliminar", "user-trash", () => {
          cfg.devices = cfg.devices.filter((v) => v !== d);
          if (fromFile && !cfg.hiddenHosts.includes(d.host))
            cfg.hiddenHosts.push(d.host);
          commit();
          manager();
        }),
      ),
    );
  }
  function edit(original, duplicate = false) {
    const editing = original && !duplicate;
    const d = original || device("");
    modal(
      editing
        ? "Editar dispositivo"
        : duplicate
          ? "Duplicar dispositivo"
          : "Nuevo dispositivo",
    );
    const form = el("form", "device-form");
    dlg.append(form);
    const name = control(
      form,
      "Nombre",
      "input",
      duplicate ? d.name + " (copia)" : d.name,
    );
    name.placeholder = "Usar el host";
    const type = control(form, "Tipo", "select", d.type, types);
    const host = control(form, "Alias SSH o dirección", "input", d.host);
    host.placeholder = "equipo.local";
    const group = control(form, "Grupo", "input", d.group);
    group.placeholder = "Sin grupo";
    const groups = el("datalist");
    groups.id = "groups";
    for (const g of new Set(
      entries()
        .map((x) => x.group)
        .filter(Boolean),
    ))
      groups.append(new Option(g, g));
    group.setAttribute("list", groups.id);
    form.append(groups);
    const user = control(form, "Usuario SSH", "input", d.user);
    const port = control(form, "Puerto", "input", d.port);
    user.placeholder = port.placeholder = "Según OpenSSH";
    port.inputMode = "numeric";
    name.maxLength = group.maxLength = 60;
    const subtitle = control(form, "Descripción", "input", d.subtitle);
    subtitle.parentElement.classList.add("wide");
    const extra = el("details", "wide");
    extra.append(el("summary", "", "Icono, color y características"));
    const appearance = appearanceOptions(extra, { ...d, icon: deviceIcon(d) });
    const inventory = el("div", "inventory");
    const fields = Object.entries({
      os: "Sistema operativo",
      version: "Versión",
      specs: "Características",
      tags: "Etiquetas",
      created: "Alta",
      review: "Próxima revisión",
    }).map(([key, title]) => {
      const field = control(inventory, title, "input", d[key]);
      if (["created", "review"].includes(key)) {
        field.type = "date";
        field.value = d[key] || "";
      }
      return [key, field];
    });
    extra.append(inventory);
    form.append(extra);
    const preview = el("output", "destination wide");
    const values = () => ({
      ...appearance(),
      subtitle: subtitle.value.trim(),
      ...Object.fromEntries(fields.map(([k, f]) => [k, f.value.trim()])),
      name: name.value.trim() || host.value.trim(),
      type: type.value,
      group: group.value.trim(),
      host: host.value.trim(),
      user: user.value.trim(),
      port: port.value.trim(),
      pin: editing ? d.pin : false,
    });
    form.oninput = () => {
      preview.textContent = host.value.trim()
        ? target(values())
        : "Sin destino";
      form.querySelector(".warning")?.remove();
    };
    form.oninput();
    const actions = el("div", "actions wide");
    const ok = el("button", "ok", "Guardar acceso");
    ok.type = "submit";
    if (editing)
      actions.append(tool("Eliminar acceso", "user-trash", () => remove(d)));
    actions.append(btn("Cancelar", null, manager), ok);
    form.append(preview, actions);
    form.onsubmit = (e) => {
      e.preventDefault();
      const v = values();
      let error;
      if (!validHost(v.host))
        error =
          "Introduce un alias o dirección válida, sin opciones ni contraseñas.";
      else if (v.user && !valid.test(v.user)) error = "Revisa el usuario SSH.";
      else if (
        v.port &&
        (!/^[1-9][0-9]{0,4}$/.test(v.port) || Number(v.port) > 65535)
      )
        error = "El puerto debe estar entre 1 y 65535.";
      else if (
        cfg.devices.some(
          (other) => (!editing || other !== original) && key(other) === key(v),
        )
      )
        error = "Ya existe un acceso con este host, usuario y puerto.";
      if (error) {
        form.querySelector(".warning")?.remove();
        const msg = el("p", "warning wide", error);
        msg.role = "alert";
        actions.before(msg);
        return;
      }
      if (editing && !imported(d)) Object.assign(d, v);
      else cfg.devices.push(v);
      cfg.hiddenHosts = cfg.hiddenHosts.filter((h) => h !== v.host);
      commit();
      manager();
    };
    (duplicate ? host : name).focus();
  }
  function manager(filter = "") {
    if (typeof filter !== "string") filter = "";
    modal("Dispositivos");
    dlg.className = "devices";
    const q = el("input");
    q.placeholder = "Buscar por nombre, grupo, tipo o dirección";
    q.setAttribute("aria-label", "Buscar dispositivos");
    q.value = filter;
    const results = el("div", "device-list");
    const add = btn("Nuevo dispositivo", "list-add", () => edit());
    add.className = "inset";
    const sync = tool("Actualizar detección", "view-refresh", async () => {
      await scan();
      render();
      paint();
    });
    const note = el(
      "p",
      "",
      "Usa el icono de carpeta para vincular un equipo al proyecto actual. Los cambios se guardan en Llamp.",
    );
    dlg.append(line(q, sync, add), results, note);
    function paint() {
      results.replaceChildren();
      const rows = entries().filter((d) =>
        search(d).toLowerCase().includes(q.value.trim().toLowerCase()),
      );
      if (!rows.length)
        results.append(
          el(
            "p",
            "",
            q.value
              ? "Sin coincidencias"
              : "Añade un servidor, ordenador o NAS para abrirlo con SSH o SFTP.",
          ),
        );
      for (const d of rows) {
        const access = item(
          d.name,
          deviceIcon(d),
          () => open(d),
          "",
          deviceColor(d),
        );
        const subtitle = el(
          "small",
          "ellipsis",
          [
            target(d),
            details(d),
            d.group || d.type,
            imported(d) ? "OpenSSH" : "",
          ]
            .filter(Boolean)
            .join(" · "),
        );
        access.querySelector(".ellipsis").append(subtitle);
        access.title = "SSH · " + subtitle.textContent;
        const row = line(
          access,
          tool(
            (d.pin ? "Desfijar " : "Fijar ") + d.name,
            "starred",
            () => {
              pin(d);
              paint();
            },
            deviceColor(d) || (d.pin ? "var(--mint)" : null),
          ),
          tool(
            (linked(d) ? "Desvincular " : "Vincular ") +
              d.name +
              (linked(d) ? " de " : " a ") +
              project().name,
            "folder",
            () => {
              toggleProject(d);
              paint();
            },
            linked(d) ? "var(--mint)" : null,
          ),
          item("SFTP", null, () => open(d, "sftp")),
          tool("Duplicar " + d.name, "edit-copy", () => edit(d, true)),
          tool("Editar " + d.name, "document-edit", () => edit(d)),
          tool("Quitar " + d.name, "user-trash", () => remove(d)),
        );
        results.append(row);
      }
      if (cfg.hiddenHosts.length)
        results.append(
          btn(
            "Mostrar alias ocultos",
            "view-refresh",
            () => {
              cfg.hiddenHosts = [];
              commit();
              paint();
            },
            String(cfg.hiddenHosts.length),
          ),
        );
    }
    q.oninput = paint;
    paint();
    q.focus();
  }
  function sidebar(add) {
    for (const d of entries()) {
      const b = btn(
        d.name,
        deviceIcon(d),
        () => open(d),
        "",
        deviceColor(d) || (d.pin ? "var(--mint)" : null),
      );
      b.querySelector(".ellipsis").append(
        el(
          "small",
          "ellipsis",
          d.subtitle || (target(d) === d.name ? d.type : target(d)),
        ),
      );
      const row = line(
        b,
        tool("Editar " + d.name, "document-edit", () => edit(d)),
      );
      row.classList.add("device-row");
      row.oncontextmenu = (e) => {
        e.preventDefault();
        menu(d);
      };
      add(
        d.pin
          ? "Favoritos"
          : linked(d)
            ? project().name
            : d.group || (imported(d) ? "OpenSSH" : "Dispositivos"),
        search(d),
        row,
      );
    }
  }
  function menu(d) {
    modal(d.name);
    dlg.append(
      el("p", "", target(d)),
      item("Abrir SSH", "utilities-terminal", () => open(d)),
      item("Abrir SFTP", "folder", () => open(d, "sftp")),
      item(
        (linked(d) ? "Desvincular de " : "Vincular a ") + project().name,
        "folder",
        () => toggleProject(d),
      ),
      item(d.pin ? "Desfijar" : "Fijar", "starred", () => pin(d)),
      item("Editar", "document-edit", () => edit(d)),
      item("Duplicar", "edit-copy", () => edit(d, true)),
      item("Quitar", "user-trash", () => remove(d)),
    );
  }
  function commands() {
    return [
      [
        "Dispositivos y servidores SSH",
        "utilities-terminal",
        () => manager(),
        "Ctrl ⇧ S",
      ],
      ["Nuevo dispositivo", "list-add", () => edit()],
      ...entries().flatMap((d) =>
        ["ssh", "sftp"].map((kind) => [
          kind.toUpperCase() + " · " + d.name,
          "utilities-terminal",
          () => open(d, kind),
          target(d),
        ]),
      ),
    ];
  }
  return { manager, sidebar, commands, edit, projectMenu, forget };
}

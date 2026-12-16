import { open } from "@tauri-apps/plugin-dialog";
import { actions, btn, dlg, el, field, item, line, modal } from "./ui";
import { query } from "./terminal";

export function projectDiscovery(cfg, save, showProjects) {
  const existing = () => cfg.projects.map((p) => p.path);

  function preview({ rows, skipped }, importing = false) {
    modal(importing ? "Importar de Agents Room" : "Proyectos encontrados");
    dlg.append(
      el(
        "p",
        "",
        !rows.length
          ? "No se encontraron proyectos."
          : importing
            ? "Elige qué proyectos importar con sus agentes e instrucciones."
            : "Elige qué proyectos añadir. Los archivos no se modificarán.",
      ),
    );
    if (skipped)
      dlg.append(
        el("p", "", "Carpetas que no se pudieron revisar: " + skipped),
      );
    const selected = new Set(),
      list = el("div", "project-results");
    dlg.append(list);
    actions("Añadir seleccionados", () => {
      if (!selected.size) return;
      const previous = cfg.projects;
      cfg.projects = previous.concat([...selected]);
      try {
        save();
      } catch (e) {
        cfg.projects = previous;
        throw e;
      }
      dlg.close();
      showProjects();
    });
    const ok = dlg.querySelector(".ok");
    ok.disabled = true;
    for (const { project, known } of rows) {
      const row = el("label"),
        box = el("input"),
        text = el("span");
      box.type = "checkbox";
      box.disabled = known;
      box.onchange = () => {
        if (box.checked) selected.add(project);
        else selected.delete(project);
        ok.disabled = !selected.size;
      };
      text.append(
        el("strong", "", project.name),
        el("small", "", project.path),
      );
      row.append(box, text);
      if (known) row.append(el("small", "", "Ya añadido"));
      list.append(row);
    }
  }

  async function search() {
    const paths = await open({
      directory: true,
      multiple: true,
      title: "Elegir carpetas raíz",
    });
    if (!paths?.length) return;
    const { roots, id } = await query("prepare_projects", {
      roots: [paths].flat(),
    });
    modal("Permiso para buscar proyectos");
    const scope = el("div", "project-results");
    for (const path of roots) scope.append(el("pre", "", JSON.stringify(path)));
    dlg.append(
      el(
        "p",
        "",
        "Se recorrerán estas carpetas y sus subcarpetas una sola vez. No se seguirán enlaces simbólicos.",
      ),
      scope,
    );
    let active = true,
      timer;
    function cleanup() {
      active = false;
      clearInterval(timer);
      dlg.removeEventListener("close", closed);
    }
    function closed() {
      // close events from a previous use of the shared dialog can arrive late.
      if (dlg.open && scope.isConnected) return;
      cleanup();
      query("cancel_search", { id }).catch(() => {});
    }
    dlg.addEventListener("close", closed);
    actions("Permitir y buscar", async () => {
      const progress = el("p", "", "Buscando proyectos…");
      progress.setAttribute("role", "status");
      scope.replaceChildren(el("progress"), progress);
      dlg.replaceChildren(
        el("h2", "", "Buscando proyectos"),
        scope,
        item("Cancelar", null, () => {}),
      );
      timer = setInterval(async () => {
        const state = await query("search_status", { id }).catch(() => null);
        if (active && state)
          progress.textContent =
            state.folders +
            " carpetas revisadas · " +
            state.found +
            " proyectos";
      }, 200);
      try {
        const result = await query("search_projects", {
          id,
          existing: existing(),
        });
        if (active && dlg.open && scope.isConnected && result) preview(result);
      } finally {
        cleanup();
      }
    });
  }

  async function importRoom() {
    const result = await query("agents_room", { existing: existing() });
    preview(result, true);
  }
  return { search, importRoom };
}

// Repaint only at a reset, including when a dialog stays open across it.
export function showWindows(container, limits, render) {
  function draw() {
    if (!container.isConnected || !dlg.open) return;
    const now = Date.now();
    const remaining = limits
      .map(([, , reset]) => reset * 1000 - now)
      .filter((ms) => ms > 0);
    container.replaceChildren();
    if (!remaining.length)
      container.append(el("small", "dim", "Cuota no disponible"));
    for (const window of limits)
      container.append(render(window, window[2] * 1000 > now));
    if (remaining.length) {
      const timer = setTimeout(
        () => {
          dlg.removeEventListener("close", stop);
          draw();
        },
        Math.min(...remaining, 2147483647),
      );
      function stop() {
        if (dlg.open && container.isConnected) return;
        clearTimeout(timer);
        dlg.removeEventListener("close", stop);
      }
      dlg.addEventListener("close", stop);
    }
  }
  draw();
}

export function aiSettings(cfg, save, refresh) {
  modal("Ajustes · Herramientas de IA");
  const list = el("div", "tool-list");
  dlg.append(
    el(
      "p",
      "",
      "Detección local. No se ejecutan herramientas ni se consultan cuentas.",
    ),
    list,
  );

  async function update() {
    list.replaceChildren(el("p", "", "Buscando herramientas…"));
    const tools = await refresh();
    list.replaceChildren();
    if (!tools.length)
      list.append(el("p", "", "No se detectaron herramientas."));
    for (const { name, aliases, readings } of tools) {
      list.append(el("h3", "", [name, ...aliases].join(" · ")));
      if (!readings.length) list.append(el("p", "", "Cuota no disponible"));
      for (const { provider, profile, sample } of readings) {
        const [stamp, limits] = sample || [null, []];
        const text = el("p");
        text.append(el("strong", "", provider + " · " + profile));
        if (stamp)
          text.append(
            el("small", "", "Muestra " + new Date(stamp).toLocaleString()),
          );
        const windows = el("span");
        text.append(windows);
        list.append(text);
        showWindows(windows, limits, ([minutes, left, reset], valid) => {
          const period =
            minutes === 300
              ? "5 h"
              : minutes === 10080
                ? "7 días"
                : minutes + " min";
          const value = valid ? Math.round(left) + " % restante" : "Caducada";
          return el(
            "span",
            "",
            period +
              " · " +
              value +
              " · Reinicio " +
              new Date(reset * 1000).toLocaleString(),
          );
        });
      }
    }
  }
  dlg.append(
    line(
      item("Cerrar", null, () => {}),
      btn("Añadir herramienta local", "list-add", () => {
        modal("Añadir herramienta local");
        const name = field("Nombre"),
          path = field("Ruta del ejecutable");
        actions("Guardar", async () => {
          const tool = { name: name.value.trim(), path: path.value.trim() };
          if (!tool.name || !(await query("executable", { path: tool.path })))
            throw new Error(
              "Indica un nombre y una ruta absoluta a un ejecutable.",
            );
          if (!dlg.open || !path.isConnected) return;
          cfg.localTools = (cfg.localTools || [])
            .filter((t) => t.path !== tool.path)
            .concat(tool);
          save();
          return aiSettings(cfg, save, refresh);
        });
      }),
    ),
  );
  return update();
}

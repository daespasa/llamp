import { $, el, btn, tool, fail, dlg, line, icon } from "./ui";
import { viewer, glyph } from "./preview";

export function files({
  folder,
  query,
  project,
  windows,
  open,
  panes,
  fit,
  attach,
}) {
  const view = viewer($("#preview"), fit, attach);
  let root = "",
    hidden = false,
    cache = new Map(),
    expanded = new Set(),
    revision = 0;
  const join = (parts) =>
    root.replace(/[\\/]$/, "") +
    (windows() ? "\\" : "/") +
    parts.join(windows() ? "\\" : "/");
  function sync() {
    if (root !== folder()) {
      root = folder();
      cache.clear();
      expanded.clear();
      revision++;
      view.close();
    }
  }
  function level(parts) {
    const key = JSON.stringify(parts);
    if (!cache.has(key))
      cache.set(
        key,
        query("tree", { root, parts }).then((result) => {
          result.rows.sort(
            (a, b) =>
              Number(b.dir) - Number(a.dir) ||
              a.name.localeCompare(b.name, "es", { numeric: true }),
          );
          return result;
        }),
      );
    return cache.get(key);
  }
  async function paint(rows, filter) {
    const seq = ++revision;
    const refresh = tool("Actualizar archivos", "view-refresh", () => {
      cache.clear();
      paint(rows, filter);
    });
    const dots = tool("Mostrar archivos ocultos", "edit-find", () => {
      hidden = !hidden;
      paint(rows, filter);
    });
    dots.classList.toggle("active", hidden);
    dots.setAttribute("aria-pressed", String(hidden));
    const title = el("span", "ellipsis", project().name);
    title.title = root;
    const header = line(
      title,
      dots,
      refresh,
      tool("Abrir archivo", "document-open", pick),
    );
    header.classList.add("file-head");
    const tree = el("div", "file-tree");
    rows.replaceChildren(header, tree);
    const live = () => seq === revision && tree.isConnected;
    async function populate(parent, parts) {
      try {
        const result = await level(parts);
        if (!live()) return;
        for (const entry of result.rows) {
          if (!hidden && entry.name.startsWith(".")) continue;
          const names = [...parts, entry.name],
            path = join(names);
          const dir = entry.dir,
            opened = dir && expanded.has(path);
          if (filter && !entry.name.toLowerCase().includes(filter) && !dir)
            continue;
          const row = btn(
            entry.name,
            dir ? (opened ? "pan-down" : "pan-end") : glyph(entry.name),
            () => {
              if (dir) {
                if (opened) expanded.delete(path);
                else expanded.add(path);
                paint(rows, filter);
              } else {
                tree.querySelector(".active")?.classList.remove("active");
                row.classList.add("active");
                view.show({ root, parts: names, path });
              }
            },
          );
          row.title = path;
          row.style.paddingLeft = 6 + parts.length * 14 + "px";
          if (dir) {
            row.setAttribute("aria-expanded", String(opened));
            row.firstChild.after(icon("folder"));
          } else {
            row.classList.toggle("active", path === view.current?.path);
            bindDrag(row, path);
          }
          parent.append(row);
          if (opened) {
            const children = el("div");
            parent.append(children);
            populate(children, names);
          }
        }
        if (!parent.childElementCount)
          parent.append(
            el("p", "dim", filter ? "Sin coincidencias" : "Carpeta vacía"),
          );
        if (result.truncated)
          parent.append(el("p", "dim", "Se muestran hasta 5000 entradas."));
      } catch (e) {
        if (live()) parent.append(el("p", "dim", String(e)));
      }
    }
    await populate(tree, []);
  }
  function external(path) {
    const pos = Math.max(
      path.lastIndexOf("/"),
      windows() ? path.lastIndexOf("\\") : -1,
    );
    if (pos < 0 || !path.slice(pos + 1))
      return fail("Selecciona un archivo local.");
    view.show({
      root: path.slice(0, pos + 1),
      parts: [path.slice(pos + 1)],
      path,
    });
  }
  async function pick() {
    const path = await open({ directory: false, multiple: false });
    if (path) external(path);
  }
  const at = (x, y) =>
    panes().find((s) => s.node.contains(document.elementFromPoint(x, y)));
  function mark(s) {
    for (const p of panes()) p.node.classList.toggle("drop-here", s === p);
  }
  function insert(s, paths) {
    if (
      !s ||
      s.closed ||
      s.done ||
      !s.ready ||
      s.params.kind !== "shell" ||
      !s.prompt
    ) {
      fail("Suelta la ruta en el prompt de una terminal local.");
      return;
    }
    if (paths.some((p) => /[\x00-\x1f\x7f-\x9f\u2028\u2029]/.test(p)))
      return fail("Ruta con caracteres de control.");
    const quoted = paths
      .map((p) => "'" + p.replaceAll("'", windows() ? "''" : "'\\''") + "'")
      .join(" ");
    s.pastePaths(quoted);
  }
  function drop({ payload }) {
    if (payload.type === "leave" || dlg.open) {
      mark(null);
      return;
    }
    const s = at(
      payload.position.x / devicePixelRatio,
      payload.position.y / devicePixelRatio,
    );
    if (payload.type !== "drop") {
      mark(s);
      return;
    }
    mark(null);
    if (!payload.paths?.length) return;
    if (s) insert(s, payload.paths);
    else external(payload.paths[0]);
  }
  function bindDrag(row, path) {
    row.onpointerdown = (start) => {
      if (start.button !== 0) return;
      const controller = new AbortController();
      const on = (name, fn) =>
        window.addEventListener(name, fn, {
          signal: controller.signal,
          capture: true,
        });
      let ghost;
      function stop() {
        controller.abort();
        ghost?.remove();
        mark(null);
      }
      on("pointermove", (e) => {
        if (!ghost) {
          if (
            Math.hypot(e.clientX - start.clientX, e.clientY - start.clientY) < 7
          )
            return;
          ghost = el("div", "file-drag", row.textContent);
          document.body.append(ghost);
        }
        ghost.style.left = e.clientX + 10 + "px";
        ghost.style.top = e.clientY + 10 + "px";
        mark(at(e.clientX, e.clientY));
      });
      on("pointerup", (e) => {
        const dest = at(e.clientX, e.clientY);
        stop();
        if (ghost && dest) insert(dest, [path]);
      });
      on("keydown", (e) => {
        if (e.key === "Escape") stop();
      });
      on("pointercancel", stop);
      on("blur", (e) => {
        if (e.target === window) stop();
      });
    };
  }
  return { sync, paint, pick, drop, view };
}

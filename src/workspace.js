// Paths in the saved profile are stable project identifiers. A worktree
// choice redirects only new commands, the file panel and branch detection.
import { btn, el, fail, palette, dlg } from "./ui";

export function workspace({
  cfg,
  project,
  query,
  launch,
  choose,
  sessions,
  open,
}) {
  const checkouts = new Map();
  const missing = new Set();
  const available = async (paths) => {
    const flags = await query("available_projects", { paths });
    if (!Array.isArray(flags) || flags.length !== paths.length)
      throw Error("No se pudieron comprobar las carpetas.");
    for (const [i, p] of paths.entries()) {
      if (flags[i]) missing.delete(p);
      else missing.add(p);
    }
    return paths.filter((_, i) => flags[i]);
  };
  const root = () => checkouts.get(project().path)?.path || project().path;

  async function restore(home) {
    const paths = cfg.projects.map((p) => p.path);
    const requested = [
      ...new Set([
        project().path,
        ...(cfg.restore ? cfg.openProjects || [] : []),
      ]),
    ].filter((p) => paths.includes(p));
    const valid = await available(requested);
    let preferred = valid[0];
    if (!preferred) {
      const other = paths.filter((p) => !requested.includes(p));
      preferred = other.length ? (await available(other))[0] : null;
    }
    if (!preferred) {
      if (!paths.includes(home))
        cfg.projects.push({
          name: "Inicio",
          path: home,
          group: "Local",
          agents: [],
        });
      preferred = home;
    }
    // Snapshot the list before launch() updates openProjects. Select the
    // preferred shell last, without replaying agents, workflows or SSH.
    for (const cwd of valid) if (cwd !== preferred) launch({ cwd });
    launch({ cwd: preferred });
    if (missing.size) {
      const hint = document.querySelector("#toast");
      hint.textContent =
        "Falta una carpeta. Puedes localizarla en Editar proyecto.";
      setTimeout(() => {
        if (hint.textContent.startsWith("Falta una carpeta."))
          hint.textContent = "";
      }, 4500);
    }
  }

  function folderEditor(p, fresh) {
    let replacement = p.path;
    const label = el("p", "folder-path", p.path);
    dlg.append(label);
    if (fresh) return () => true;
    const button = btn("Localizar carpeta", "folder", async () => {
      const next = await open({
        directory: true,
        title: "Localizar carpeta del proyecto",
      });
      if (!next || !label.isConnected) return;
      if (cfg.projects.some((other) => other !== p && other.path === next))
        return fail("El proyecto ya existe.");
      if (!(await available([next])).length)
        return fail("Carpeta no disponible.");
      label.textContent = replacement = next;
    });
    button.hidden = !missing.has(p.path);
    dlg.append(button);
    if (button.hidden)
      available([p.path])
        .then((paths) => {
          if (label.isConnected) button.hidden = !!paths.length;
        })
        .catch(fail);
    return () => {
      if (replacement === p.path) return true;
      if (sessions.some((s) => s.owner === p.path)) {
        fail("Cierra las sesiones del proyecto antes de cambiar la ruta.");
        return false;
      }
      const update = (path) => (path === p.path ? replacement : path);
      for (const device of cfg.devices || []) {
        if (Array.isArray(device.projects))
          device.projects = device.projects.map(update);
      }
      cfg.openProjects = (cfg.openProjects || []).map(update);
      cfg.selected = update(cfg.selected);
      checkouts.delete(p.path);
      missing.delete(p.path);
      p.path = replacement;
      return true;
    };
  }
  async function worktrees() {
    const base = project();
    const rows = await query("worktrees", { path: base.path });
    if (project() !== base || dlg.open) return;
    const current = root();
    rows.sort(
      (a, b) => Number(b.path === current) - Number(a.path === current),
    );
    const pick = async (tree, separate) => {
      const { path } = tree;
      if (!(await available([path])).length)
        return fail("Carpeta no disponible.");
      if (project() !== base || dlg.open) return;
      if (separate) {
        const known = cfg.projects.find((p) => p.path === path);
        if (known) return choose(known);
        const next = {
          ...base,
          path,
          agents: base.agents.map((agent) => ({ ...agent })),
          name: path.split(/[\\/]/).pop() || path,
          group: "Worktrees",
          favorite: false,
        };
        cfg.projects.push(next);
        choose(next);
      } else {
        if (path === base.path) checkouts.delete(base.path);
        else checkouts.set(base.path, tree);
        launch({ cwd: path, owner: base.path });
      }
    };
    palette(
      "Ramas y worktrees",
      (q) =>
        rows
          .filter(({ branch, path }) =>
            (branch + " " + path).toLowerCase().includes(q.toLowerCase()),
          )
          .map((row) => [
            row.branch || row.path,
            "branch",
            (e) => pick(row, e.ctrlKey || e.metaKey),
            row.path,
            row.path === current ? "var(--mint)" : undefined,
          ]),
      "",
      "Intro abre una pestaña en el proyecto. Ctrl Intro lo añade por separado.",
    );
  }
  return {
    restore,
    root,
    folderEditor,
    worktrees,
    forget: (path) => checkouts.delete(path),
    branch: () => checkouts.get(project().path)?.branch,
  };
}

import { open } from "@tauri-apps/plugin-dialog";
import { modal, field, item, btn, el, line, dlg, fail, palette } from "./ui";
import { query } from "./terminal";
export function connections(app) {
  const { cfg, save, launch, scan } = app;
  function run(kind, title) {
    return launch({ kind, title });
  }
  function connect() {
    modal("Conexiones");
    const info = app.info();
    const providers = [
      [
        "github",
        "GitHub",
        "gh",
        "git",
        info.github,
        "Repositorios",
        ["github-pr", "Pull requests"],
      ],
      [
        "gitlab",
        "GitLab",
        "glab",
        "branch",
        info.gitlab,
        "Repositorios",
        ["gitlab-mr", "Merge requests"],
      ],
      ["jira", "Jira", "acli", "issue", [], "Mis incidencias"],
    ];
    dlg.append(
      el(
        "p",
        "",
        "Las sesiones se gestionan con los clientes oficiales de cada servicio.",
      ),
    );
    for (const [id, title, cli, glyph, names, action, extra] of providers) {
      const installed = info.tools[cli];
      dlg.append(
        el(
          "h3",
          "",
          title +
            "   ·   " +
            (names.length
              ? names.join(", ")
              : installed
                ? cli + " disponible"
                : "Instala " + cli),
        ),
      );
      if (installed) {
        dlg.append(
          line(
            item(action, glyph, () => run(id, title)),
            item("Estado", null, () => run(id + "-status", title)),
            item("Conectar", null, () => run(id + "-login", title)),
          ),
        );
        if (extra) dlg.append(item(extra[1], null, () => run(extra[0], title)));
        if (id === "github" && names.length > 1)
          dlg.append(
            item("Cambiar cuenta activa", null, () =>
              run("github-switch", title),
            ),
          );
      } else
        dlg.append(
          item("Cómo instalar " + cli, "web-browser", () =>
            app.browse(
              {
                github: "https://cli.github.com/",
                gitlab: "https://docs.gitlab.com/cli/",
                jira: "https://developer.atlassian.com/cloud/acli/guides/install-acli/",
              }[id],
            ),
          ),
        );
    }
    dlg.append(item("Buscar en Jira", "issue", jira));
    dlg.append(el("hr"), el("h3", "", "Agentes locales"));
    for (const profile of info.codex)
      dlg.append(
        line(
          btn(
            profile.key,
            "codex",
            () => {
              cfg.account = profile.key;
              save();
              connect();
            },
            profile.key === cfg.account
              ? "Predeterminado"
              : profile.configured
                ? "Perfil local"
                : "Sin configurar",
            app.color(profile.key),
          ),
          item("Conectar", null, () =>
            launch({
              kind: "codex-login",
              account: profile.key,
              title: "Codex",
            }),
          ),
        ),
      );
    for (const cli of ["claude", "gemini", "opencode", "copilot"])
      if (info.tools[cli])
        dlg.append(
          item(
            cli,
            "system-run",
            () => launch({ kind: "agent", provider: cli, title: cli }),
            "Abrir CLI",
          ),
        );
    dlg.append(
      el("hr"),
      el("h3", "", "Archivos y servidores"),
      item(
        "Obsidian",
        "accessories-text-editor",
        vault,
        cfg.vault ? "Conectado" : "Elegir bóveda",
      ),
      item("Dispositivos y servidores SSH", "utilities-terminal", app.servers),
      btn("Actualizar detección", "view-refresh", async () => {
        await scan();
        connect();
      }),
    );
  }
  async function jira() {
    modal("Buscar en Jira");
    const text = field("Clave o título", "");
    text.maxLength = 120;
    const toggle = el("input");
    toggle.type = "checkbox";
    const label = el("label", "", "Sprint abierto");
    label.prepend(toggle);
    const results = el("div", "jira-results");
    let version = 0;
    async function search() {
      const id = ++version;
      results.textContent = "Consultando…";
      try {
        const rows = await query("jira_search", {
          text: text.value,
          sprint: toggle.checked,
        });
        if (id !== version || !results.isConnected) return;
        results.textContent = rows.length ? "" : "Sin resultados";
        for (const row of rows) {
          const card = el("article");
          card.append(
            line(
              btn(row.key, "issue", () =>
                row.url
                  ? app.browse(row.url)
                  : navigator.clipboard.writeText(row.key),
              ),
              el("small", "dim", row.status),
              btn("Copiar", "edit-copy", () =>
                navigator.clipboard.writeText(row.url || row.key),
              ),
            ),
            el("p", "", row.title),
            el(
              "small",
              "dim",
              [row.person, row.priority].filter(Boolean).join(" · "),
            ),
          );
          results.append(card);
        }
      } catch (e) {
        if (id === version) results.textContent = String(e);
      }
    }
    text.onkeydown = (e) => {
      if (e.key === "Enter") search();
    };
    dlg.append(line(label, btn("Buscar", "edit-find", search)), results);
    text.focus();
    const branch = await query("branch", { path: app.project().path }).catch(
      () => "",
    );
    if (!version && !text.value && typeof branch === "string")
      text.value =
        branch
          .toUpperCase()
          .replaceAll("_", "-")
          .match(/\b[A-Z][A-Z0-9]{1,14}-[1-9][0-9]{0,8}\b/)?.[0] || "";
  }
  async function vault(all = false) {
    if (!cfg.vault) {
      const dir = await open({
        directory: true,
        title: "Seleccionar bóveda de Obsidian",
      });
      if (!dir) return;
      cfg.vault = dir;
      save();
    }
    const folder = cfg.vault;
    const notes = await query("notes", { folder }).catch((e) => {
      fail(e);
      return [];
    });
    const project = app.project();
    const prefix =
      project.notesFolder ||
      "10-Proyectos/" + project.path.split(/[\\/]/).pop() + "/";
    const scoped = notes.filter((n) =>
      n.replaceAll("\\", "/").startsWith(prefix),
    );
    const visible = scoped.length && all !== true ? scoped : notes;
    const lines = visible
      .sort(
        (a, b) =>
          Number(b.endsWith("Estado.md")) - Number(a.endsWith("Estado.md")),
      )
      .map((n) => [
        n,
        "accessories-text-editor",
        () => {
          modal(n);
          dlg.append(
            item("Vincular carpeta de esta nota al proyecto", "folder", () => {
              const normalized = n.replaceAll("\\", "/");
              project.notesFolder = normalized.slice(
                0,
                normalized.lastIndexOf("/") + 1,
              );
              save();
              vault();
            }),
            item("Leer en Llamp", "document-open", () =>
              app.previewNote(folder, n),
            ),
            item("Abrir en Obsidian", "accessories-text-editor", () =>
              query("obsidian", { path: folder + "/" + n }),
            ),
          );
        },
      ]);
    palette("Obsidian", (q) => [
      ...(scoped.length
        ? [
            [
              all === true ? "Solo el proyecto actual" : "Toda la bóveda",
              "folder",
              () => vault(all !== true),
            ],
          ]
        : []),
      ...(project.notesFolder
        ? [
            [
              "Desvincular carpeta del proyecto",
              "folder",
              () => {
                delete project.notesFolder;
                save();
                vault(true);
              },
            ],
          ]
        : []),
      [
        "Desconectar bóveda",
        "window-close",
        () => {
          cfg.vault = null;
          save();
        },
      ],
      ...lines
        .filter(([name]) => name.toLowerCase().includes(q.toLowerCase()))
        .slice(0, 100),
    ]);
  }
  return { connect, vault, jira };
}

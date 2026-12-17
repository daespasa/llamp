import { open } from "@tauri-apps/plugin-dialog";
import { modal, item, btn, el, line, dlg, fail, palette } from "./ui";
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
  async function vault() {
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
    const lines = notes.map((n) => [
      n,
      "accessories-text-editor",
      () => {
        modal(n);
        dlg.append(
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
  return { connect, vault };
}

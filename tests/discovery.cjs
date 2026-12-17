const { chromium } = require("playwright");
const assert = require("node:assert/strict");

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME });
  try {
    const p = await browser.newPage({ viewport: { width: 840, height: 510 } });
    p.setDefaultTimeout(5000);
    p.setDefaultNavigationTimeout(20000);
    const errors = [];
    p.on("pageerror", (e) => errors.push(e.message));
    await p.addInitScript(() => {
      window.calls = [];
      const now = Date.now() / 1000;
      const project = (name) => ({
        name,
        path: "/test/" + name,
        group: "Local",
        agents: [],
      });
      window.__TAURI_INTERNALS__ = {
        metadata: {
          currentWindow: { label: "main" },
          currentWebview: { label: "main" },
        },
        transformCallback() {
          return 1;
        },
        async invoke(c, a) {
          if (c === "plugin:dialog|open") return ["/test", "/second"];
          if (c !== "query") return 1;
          const { op, manual, roots, id } = a.params;
          calls.push(op);
          switch (op) {
            case "available_projects":
              return a.params.paths.map(() => true);
            case "scan":
              return {
                home: "/test/home",
                os: "linux",
                codex: [{ key: "codex" }, { key: "codex-demo" }],
                tools: {},
                ssh: [],
                github: [],
                gitlab: [],
              };
            case "ai_tools":
              return [
                {
                  name: "Codex",
                  aliases: manual.map((m) => m.name),
                  readings: [
                    {
                      provider: "OpenAI",
                      profile: "codex",
                      sample: [
                        new Date().toISOString(),
                        [[300, 32, now + 600]],
                      ],
                    },
                    {
                      provider: "OpenAI",
                      profile: "codex-demo",
                      sample: [new Date().toISOString(), [[300, 91, now - 1]]],
                    },
                  ],
                },
                { name: "Claude Code", aliases: [], readings: [] },
              ];
            case "executable":
              return a.params.path === "/demo/codex";
            case "prepare_projects":
              return { roots, id: calls.length };
            case "search_status":
              return { folders: 72, found: 2 };
            case "cancel_search":
              window.release?.(null);
              return {};
            case "search_projects":
              if (calls.filter((s) => s === op).length === 1)
                return new Promise((r) => (window.release = r));
              return {
                rows: [
                  { project: project("home"), known: true },
                  { project: project("repo") },
                  { project: project("worktree") },
                ],
              };
            default:
              return [];
          }
        },
      };
    });
    await p.goto("http://localhost:49152");
    const dialog = p.locator("dialog");
    const click = (name) =>
      p.getByRole("button", { name, exact: true }).first().click();
    const config = () =>
      p.evaluate(() => JSON.parse(localStorage.getItem("termy-v1")));
    const count = (op) =>
      p.evaluate((op) => calls.filter((v) => v === op).length, op);
    await dialog.getByText("Importar proyectos Git").waitFor();
    assert.equal(await count("search_projects"), 0);
    const before = (await config()).projects;
    await click("Importar proyectos Git");
    await dialog.getByText('"/second"').waitFor();
    await click("Cancelar");
    assert.equal(await count("search_projects"), 0);
    await click("Proyectos");
    await click("Importar proyectos Git");
    await click("Permitir y buscar");
    await dialog.getByText(/72 carpetas/).waitFor();
    await click("Cancelar");
    await p.waitForFunction(
      () => calls.filter((s) => s === "cancel_search").length === 2,
    );
    assert.deepEqual((await config()).projects, before);
    await click("Importar proyectos Git");
    await dialog.getByText("Permiso para buscar proyectos").waitFor();
    assert.equal(await count("search_projects"), 1);
    await click("Permitir y buscar");
    await dialog.getByText("Ya añadido").waitFor();
    assert(await dialog.getByRole("checkbox").first().isDisabled());
    await dialog.getByRole("checkbox").last().check();
    await click("Importar seleccionados");
    assert.deepEqual(
      (await config()).projects.map((p) => p.name),
      ["Inicio", "worktree"],
    );
    await click("Importar proyectos Git");
    await click("Permitir y buscar");
    await dialog.getByText("Repositorios Git encontrados").waitFor();
    await dialog.getByRole("checkbox").nth(1).check();
    await click("Cancelar");
    assert.equal((await config()).projects.length, 2);
    await click("Importar proyectos Git");
    await click("Permitir y buscar");
    await dialog.getByRole("checkbox").nth(1).check();
    await click("Importar seleccionados");
    assert.equal((await config()).projects.at(-1).name, "repo");
    await click("Perfil");
    await click("Herramientas de IA");
    await dialog.getByText("Claude Code").waitFor();
    const content = await dialog.innerText();
    assert.match(content, /32 % restante/);
    assert.match(content, /codex-demo/);
    assert.match(content, /Caducada/);
    assert(!content.includes("91 %"));
    assert.equal((content.match(/Cuota no disponible/g) || []).length, 2);
    await click("Añadir herramienta local");
    await dialog.getByLabel("Nombre").fill("Personalizado");
    await dialog.getByLabel("Ruta del ejecutable").fill("/demo/codex");
    await click("Guardar");
    await dialog.getByText(/Personalizado/).waitFor();
    assert.equal((await config()).localTools[0].path, "/demo/codex");
    await p.reload();
    await click("Nueva sesión");
    await dialog.getByText("32%").waitFor();
    assert.equal(await count("search_projects"), 0);
    assert.equal((await config()).projects.length, 3);
    assert.deepEqual(errors, []);
    console.log(
      "PASS discovery, consent, cancellation, preview, import, profiles and manual registration",
    );
  } finally {
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});

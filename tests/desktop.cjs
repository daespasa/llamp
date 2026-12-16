const { chromium } = require("playwright"),
  assert = require("node:assert");
(async () => {
  const b = await chromium.launch({ executablePath: process.env.CHROME }),
    p = await b.newPage();
  p.setDefaultTimeout(6000);
  let errors = [];
  p.on("pageerror", (e) => errors.push(String(e)));
  p.on("console", (e) => {
    if (e.type() === "error") errors.push(e.text().slice(0, 120));
  });
  await p.addInitScript(() => {
    window.starts = [];
    window.__TAURI_INTERNALS__ = {
      metadata: {
        currentWindow: { label: "main" },
        currentWebview: { label: "main" },
      },
      transformCallback() {
        return 1;
      },
      async invoke(c, a) {
        if (a?.params?.op === "rank") return a.params.items.map((_, i) => i);
        if (c === "query")
          return (
            {
              scan: {
                home: "/mock",
                os: "linux",
                codex: [{ key: "codex" }, { key: "codex-demo" }],
                github: ["sample"],
                gitlab: ["example"],
                tools: { gh: true, glab: true, acli: true },
                ssh: ["stage"],
              },
              notes: ["Test.md"],
              quota: {},
            }[a.params.op] || []
          );
        if (c === "start") starts.push(a.params);
        if (c === "plugin:dialog|open") return "/mock/repo";
        return 1;
      },
    };
  });
  try {
    await p.goto("http://localhost:49152");
    const click = (s) =>
        p.getByRole("button", { name: s, exact: true }).first().click(),
      esc = () => p.keyboard.press("Escape");
    await click("SSH");
    await click("Gestionar alias");
    await p.locator("dialog input").fill("-oBad");
    await click("Guardar acceso");
    await p.waitForSelector(".warning");
    await p.locator("dialog input").fill("demo");
    await click("Guardar acceso");
    await esc();
    await click("Añadir carpeta");
    await p.getByLabel("Grupo").fill("Test");
    await click("Guardar");
    await click("Conexiones");
    await click("codex-demo");
    await esc();
    await click("Obsidian");
    await p.getByText("Test.md").waitFor();
    await esc();
    await click("Paleta de comandos");
    await click("Restaurar proyectos abiertos al iniciar");
    await p.reload();
    await click("SSH");
    await p.getByText("demo", { exact: true }).waitFor();
    await p.getByText("stage", { exact: true }).waitFor();
    await p.waitForFunction(
      () => starts.length === 2 && starts.every((s) => s.kind === "shell"),
    );
    await click("Proyectos");
    await p.getByText("Test", { exact: true }).waitFor();
    await click("Codex · Clic derecho para elegir cuenta");
    await p.waitForFunction(() =>
      starts.some((s) => s.account === "codex-demo" && s.cwd === "/mock/repo"),
    );
    await click("Dividir o reunir");
    await p.waitForFunction(
      () => document.querySelectorAll(".pane:not([hidden])").length === 2,
    );
    await click("Paleta de comandos");
    await click("Conexiones · GitHub, GitLab, Jira y Obsidian");
    for (const x of ["sample", "example", "acli disponible"])
      await p.locator("dialog").getByText(x, { exact: false }).waitFor();
    assert.deepEqual(errors, [
      "Introduce un alias de SSH o un host, sin opciones ni contraseñas.",
    ]);
    console.log("PASS");
  } finally {
    await b.close();
  }
})().catch((e) => {
  console.error(e.message.slice(0, 400));
  process.exit(1);
});

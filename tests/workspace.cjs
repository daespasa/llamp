const { chromium } = require("playwright");
const assert = require("node:assert/strict");
(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME });
  try {
    const p = await browser.newPage();
    p.setDefaultTimeout(5000);
    const errors = [];
    p.on("pageerror", (err) => errors.push(String(err)));
    await p.addInitScript(require("./mock.cjs"));
    await p.addInitScript(() => {
      if (!localStorage.getItem("termy-v1"))
        localStorage.setItem(
          "termy-v1",
          JSON.stringify({
            projects: [
              {
                name: "Atlas",
                path: "/mock/missing",
                group: "Local",
                agents: [{ name: "Plan", instruction: "test", effort: "high" }],
                extra: 57,
              },
              {
                name: "Lumen",
                path: "/mock/Lumen",
                group: "Local",
                agents: [],
              },
            ],
            devices: [
              { target: "stage", host: "stage", projects: ["/mock/missing"] },
            ],
            selected: "/mock/missing",
            restore: true,
            openProjects: ["/mock/missing", "/mock/Lumen"],
            hosts: [],
            account: "codex",
            font: 15,
          }),
        );
    });
    await p.goto("http://localhost:49152");
    await p.waitForFunction(() => window.starts.length > 0);
    const starts = () => p.evaluate(() => window.starts);
    const click = (name) =>
      p.getByRole("button", { name, exact: true }).first().click();
    const config = () =>
      p.evaluate(() => JSON.parse(localStorage.getItem("termy-v1")));
    const key = (k) => p.keyboard.press(k);
    const dlg = p.locator("dialog");
    assert.deepEqual(
      (await starts()).map((s) => s.cwd),
      ["/mock/Lumen"],
    );
    assert.equal((await config()).selected, "/mock/Lumen");
    await click("Proyectos");
    const atlas = p
      .locator("#rows")
      .getByRole("button", { name: "Atlas", exact: true });
    await atlas.click({ button: "right" });
    await click("Localizar carpeta");
    await click("Cancelar");
    assert.equal((await config()).projects[0].path, "/mock/missing");
    await atlas.click({ button: "right" });
    await click("Localizar carpeta");
    await click("Guardar");
    await atlas.click();
    await p.waitForFunction(() => starts.length === 2);
    let cfg = await config();
    assert.equal(cfg.selected, "/mock/repo");
    assert.equal(cfg.projects[0].extra, 57);
    assert.deepEqual(cfg.devices[0].projects, ["/mock/repo"]);
    assert.equal(cfg.projects[0].agents[0].name, "Plan");
    const trees = async () => {
      await click("Nueva sesión");
      await click("Ramas y worktrees");
      await dlg.getByPlaceholder("Buscar…").fill("topic");
      await dlg.getByRole("button", { name: /topic\/linked/ }).waitFor();
    };
    await trees();
    await key("Enter");
    await p.waitForFunction(() => starts.length === 3);
    assert.equal((await starts()).at(-1).cwd, "/mock/linked copy");
    assert.equal((await config()).selected, "/mock/repo");
    assert.equal((await config()).projects.length, 2);
    await key("Alt+1");
    await p.waitForFunction(() => starts.length === 4);
    assert.equal((await starts()).at(-1).cwd, "/mock/linked copy");
    assert.equal((await starts()).at(-1).title, "Plan");
    assert.deepEqual((await config()).openProjects, [
      "/mock/Lumen",
      "/mock/repo",
    ]);
    await trees();
    await key("Control+Enter");
    await p.waitForFunction(() => starts.length === 5);
    cfg = await config();
    assert.equal(cfg.projects.length, 3);
    assert.equal(cfg.selected, "/mock/linked copy");
    assert.equal(cfg.projects[2].group, "Worktrees");
    assert.equal(cfg.projects[2].agents[0].effort, "high");
    await p.reload();
    await p.waitForFunction(() => starts.length === 3);
    assert.deepEqual(
      (await starts()).map((s) => s.cwd),
      ["/mock/Lumen", "/mock/repo", "/mock/linked copy"],
    );
    assert((await starts()).every((s) => s.kind === "shell"));
    assert.deepEqual(errors, []);
    console.log(
      "PASS missing roots, explicit relinking, preserving metadata and temporary and separate worktrees",
    );
  } finally {
    await browser.close();
  }
})().catch((err) => {
  console.error(err);
  process.exitCode = 1;
});

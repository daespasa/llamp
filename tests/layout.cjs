const { chromium } = require("playwright");
const assert = require("node:assert/strict");
(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME });
  try {
    const p = await browser.newPage({ viewport: { width: 1280, height: 800 } });
    p.setDefaultTimeout(4500);
    const errors = [];
    p.on("pageerror", (err) => errors.push(String(err)));
    await p.addInitScript(require("./mock.cjs"));
    await p.addInitScript(() => {
      if (!localStorage.getItem("termy-v1"))
        localStorage.setItem(
          "termy-v1",
          JSON.stringify({
            projects: ["Aster", "Bruma"].map((name) => ({
              name,
              path: "/mock/" + name,
              group: "Proyectos",
              agents: [],
            })),
            selected: "/mock/Aster",
            restore: true,
            openProjects: ["/mock/Bruma"],
            hosts: [],
            account: "codex",
            font: 15,
          }),
        );
    });
    await p.goto("http://localhost:49152");
    await p.waitForFunction(() => window.starts.length === 2);
    const tabs = p.locator("#tabs > div"),
      panes = p.locator(".pane:not([hidden])");
    const key = (k) => p.keyboard.press(k);
    const click = (name) =>
      p.getByRole("button", { name, exact: true }).first().click();
    const paneWidths = () =>
      panes.evaluateAll((nodes) =>
        nodes.map((n) => n.getBoundingClientRect().width),
      );
    const countStarts = () => p.evaluate(() => starts.length);
    const config = () =>
      p.evaluate(() => JSON.parse(localStorage.getItem("termy-v1")));
    const project = async (name) => {
      await click("Proyectos");
      await p
        .locator("#rows")
        .getByRole("button", { name, exact: true })
        .first()
        .click();
      await p.waitForFunction(
        (name) =>
          JSON.parse(localStorage.getItem("termy-v1")).selected.endsWith(
            "/" + name,
          ),
        name,
      );
    };
    assert.equal(await tabs.count(), 1, "project scoped tabs");
    await key("Control+Shift+d");
    await p.waitForFunction(() => starts.length === 3);
    assert.equal(await panes.count(), 2);
    const divider = p.getByRole("separator", { name: "Ancho de los paneles" });
    const pos = await divider.boundingBox();
    const drag = pos.x + pos.width / 2;
    await p.mouse.move(drag, pos.y + 30);
    await p.mouse.down();
    await p.mouse.move(drag + 170, pos.y + 30, { steps: 10 });
    await p.mouse.up();
    const a = await paneWidths();
    assert(a[0] > a[1] + 290);
    await project("Bruma");
    assert.equal(await panes.count(), 1);
    assert.equal(await tabs.count(), 1);
    await key("Control+PageDown");
    assert((await config()).selected.endsWith("/Bruma"));
    await key("Control+Shift+d");
    await p.waitForFunction(() => starts.length === 4);
    let b = await paneWidths();
    assert(Math.abs(b[0] - b[1]) < 2);
    await project("Aster");
    assert.deepEqual(await paneWidths(), a);
    await divider.dblclick();
    assert.deepEqual(await paneWidths(), b);
    await divider.focus();
    await key("ArrowLeft");
    assert((await paneWidths())[0] < b[0]);
    await key("Home");
    assert.deepEqual(await paneWidths(), b);
    await key("Control+Shift+d");
    assert.equal(await panes.count(), 1);
    await key("Control+Tab");
    assert((await config()).selected.endsWith("/Bruma"));
    assert.equal(await panes.count(), 2);
    await key("Control+,");
    await p.getByLabel("Pestañas de terminal").selectOption("all");
    await click("Guardar cambios");
    assert.equal(await tabs.count(), 4);
    await key("Control+PageUp");
    assert((await config()).selected.endsWith("/Aster"));
    assert.equal(await panes.count(), 1);
    await p.reload();
    await p.waitForFunction(() => window.starts.length === 2);
    assert.equal(await countStarts(), 2);
    assert.equal(await tabs.count(), 2);
    assert.equal(await panes.count(), 1);
    assert.equal((await config()).allTabs, true);
    assert.deepEqual(errors, []);
    console.log(
      "PASS project tabs, split resize, keyboard focus, per-project restore",
    );
  } finally {
    await browser.close();
  }
})().catch((err) => {
  console.error(err);
  process.exitCode = 1;
});

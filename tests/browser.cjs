const { chromium } = require("playwright");
const assert = require("node:assert/strict");
(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME });
  try {
    const p = await browser.newPage({ viewport: { width: 1280, height: 800 } });
    p.setDefaultTimeout(4000);
    const errors = [];
    p.on("pageerror", (err) => errors.push(String(err)));
    await p.addInitScript(require("./mock.cjs"));
    await p.goto("http://localhost:49152");
    await p.waitForFunction(() => window.starts.length === 1);
    const click = (name) =>
      p.getByRole("button", { name, exact: true }).first().click();
    await click("Saltar");
    await p.evaluate(() => {
      const original = window.__TAURI_INTERNALS__.invoke;
      window.webCalls = [];
      window.__TAURI_INTERNALS__.invoke = async (cmd, data) => {
        if (cmd !== "browse") return original(cmd, data);
        const { action, url } = data;
        window.webCalls.push(data);
        if (url && !url.startsWith("http://127.0.0.1:"))
          throw Error("Prueba con HTTP o HTTPS");
        if (action === "open")
          await new Promise((resolve) => setTimeout(resolve, 70));
        return url || null;
      };
    });
    const wait = (action) =>
      p.waitForFunction((a) => webCalls.at(-1)?.action === a, action);
    const calls = () => p.evaluate(() => webCalls);
    const input = p.locator("dialog").getByLabel("Dirección HTTP o HTTPS");
    const url = "http://127.0.0.1:9001";
    const pane = p.locator(".pane:not([hidden])");
    const key = (k) => p.keyboard.press(k);
    const full = await pane.boundingBox();
    await key("Control+Shift+b");
    await input.fill("file:///data");
    await key("Enter");
    await p.locator("dialog .warning").waitFor();
    assert.equal((await calls()).length, 1);
    await input.fill(url);
    await key("Enter");
    await wait("open");
    const panel = p.locator("#web-area");
    await panel.waitFor();
    const pos = await panel.boundingBox();
    const open = (await calls()).find((c) => c.action === "open");
    for (const [k, v] of Object.entries(pos))
      assert(Math.abs(open.bounds[k] - v) < 2);
    assert((await pane.boundingBox()).width < full.width - 300);
    const bar = p.getByLabel("Dirección del panel");
    await bar.fill(url + "/cancel");
    await key("Escape");
    assert.equal(await bar.inputValue(), url);
    await bar.fill(url + "/page");
    await key("Enter");
    await p.waitForFunction(
      (next) =>
        webCalls.at(-1)?.action === "open" && webCalls.at(-1).url === next,
      url + "/page",
    );
    assert.equal(await bar.inputValue(), url + "/page");
    await click("Recargar página");
    await wait("reload");
    await click("Atrás");
    await wait("back");
    await click("Adelante");
    await wait("forward");
    await key("Control+,");
    await wait("hide");
    await key("Escape");
    await wait("show");
    const handle = p.getByRole("separator", { name: "Ancho del navegador" });
    const box = await handle.boundingBox();
    await p.mouse.move(box.x + 4, box.y + 55);
    await p.mouse.down();
    await p.mouse.move(box.x - 110, box.y + 55, { steps: 10 });
    await p.mouse.up();
    await p.waitForFunction(
      (w) =>
        ["show", "resize"].includes(webCalls.at(-1).action) &&
        webCalls.at(-1).bounds.width > w + 70,
      pos.width,
    );
    await handle.dblclick();
    await p.waitForFunction(
      (w) => Math.abs(webCalls.at(-1)?.bounds?.width - w) < 2,
      pos.width,
    );
    await p.setViewportSize({ width: 840, height: 510 });
    await p.waitForFunction(
      () =>
        webCalls.at(-1)?.bounds?.height < 510 &&
        webCalls.at(-1)?.bounds?.width < 400,
    );
    await p.evaluate(() => (document.querySelector("#preview").hidden = false));
    await wait("hide");
    await p.evaluate(() => (document.querySelector("#preview").hidden = true));
    await wait("show");
    await click("Cerrar navegador");
    await wait("close");
    await panel.waitFor({ state: "hidden" });
    assert.equal(await bar.inputValue(), "");
    assert.equal(await bar.getAttribute("title"), "");
    assert.equal(await p.evaluate(() => starts.length), 1);
    await click("Navegador");
    await input.fill(url);
    await click("Abrir en otra ventana de Llamp");
    await wait("window");
    await click("Navegador");
    await input.fill(url);
    await click("Abrir en el navegador del sistema");
    await wait("system");
    assert.equal(
      await p.evaluate(() =>
        JSON.stringify(localStorage).includes("127.0.0.1"),
      ),
      false,
    );
    assert.deepEqual(errors, []);
    console.log(
      "PASS lazy browser, bounds, window resize, modals, close, external and separate modes",
    );
  } finally {
    await browser.close();
  }
})().catch((err) => {
  console.error(err);
  process.exitCode = 1;
});

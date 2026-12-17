const { chromium } = require("playwright");
const assert = require("node:assert/strict");

function terminalFixture() {
  const mock = window.__TAURI_INTERNALS__;
  const original = mock.invoke;
  window.dataSent = [];
  window.recentRequests = [];
  window.lastCopy = null;
  Object.defineProperty(navigator, "clipboard", {
    value: {
      writeText: async (text) => {
        window.lastCopy = text;
      },
    },
  });
  mock.invoke = async (name, args) => {
    const params = args?.params;
    if (name === "start") {
      window.output = (text) =>
        args.output.onmessage(new TextEncoder().encode(text));
      output("FIRST\r\nLAST\r\n❯ \x1b]133;B\x07");
    }
    if (name === "io" && args.data) dataSent.push(args.data);
    if (name === "query") {
      if (params.op === "scan") {
        const info = await original(name, args);
        return {
          ...info,
          codex: [
            { key: "codex" },
            { key: "codex-work" },
            { key: "codex-personal" },
          ],
        };
      }
      if (params.op === "discover") return ["npm test"];
      if (params.op === "history") {
        recentRequests.push(params);
        return [
          ["echo safe", 1500000000],
          ["npm test", 1500000000],
        ];
      }
      if (params.op === "rank")
        return params.items
          .map((row, i) => (row.includes(params.q) ? i : -1))
          .filter((i) => i >= 0);
    }
    return original(name, args);
  };
}
(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME });
  try {
    const p = await browser.newPage({ viewport: { width: 1280, height: 800 } });
    p.setDefaultTimeout(4800);
    const errors = [];
    p.on("pageerror", (err) => errors.push(String(err)));
    await p.addInitScript({
      content: "(" + require("./mock.cjs") + ")();(" + terminalFixture + ")();",
    });
    await p.goto("http://localhost:49152");
    await p.waitForFunction(() => window.starts.length === 1);
    const key = (k) => p.keyboard.press(k);
    const config = () =>
      p.evaluate(() => JSON.parse(localStorage.getItem("termy-v1")));
    const dialog = p.locator("dialog");
    const action = (name) => dialog.getByRole("button", { name, exact: true });
    await p.getByRole("button", { name: "Saltar", exact: true }).click();
    await p.waitForFunction(() =>
      document.querySelector(".xterm-rows")?.textContent.includes("LAST"),
    );
    await key("Control+Shift+s");
    await dialog.waitFor();
    assert.equal(await dialog.locator("h2").innerText(), "Dispositivos");
    await key("Escape");
    assert.equal((await config()).account, "codex-work");
    await key("Control+Shift+a");
    await key("Control+Shift+c");
    await p.waitForFunction(() => lastCopy?.includes("LAST"));
    assert((await p.evaluate(() => lastCopy)).includes("FIRST"));
    await key("Control+=");
    await p.waitForFunction(
      () => JSON.parse(localStorage.getItem("termy-v1")).font === 16,
    );
    await key("Control+0");
    await p.waitForFunction(
      () => JSON.parse(localStorage.getItem("termy-v1")).font === 15,
    );
    await key("Control+p");
    await action("echo safe").waitFor();
    assert.equal(await action("npm test").count(), 1);
    assert.equal(await action("Dividir o reunir paneles").count(), 1);
    assert.equal(await action("Retomar Codex").count(), 1);
    assert.equal(await action("Cuotas de Codex").count(), 1);
    const [request] = await p.evaluate(() => recentRequests);
    assert.equal(request.project, (await config()).selected);
    assert.equal(request.limit, 30);
    assert.deepEqual(await p.evaluate(() => dataSent), []);
    await dialog.locator("input").fill("echo safe");
    await dialog.locator(".chosen[aria-label='echo safe']").waitFor();
    await key("Enter");
    await p.waitForFunction(() => dataSent.includes("echo safe"));
    assert.deepEqual(await p.evaluate(() => dataSent), ["echo safe"]);
    await key("Control+Shift+q");
    await p.waitForFunction(() => window.actions?.includes("close"));
    assert(!(await p.evaluate(() => window.actions?.includes("destroy"))));
    assert.deepEqual(errors, []);
    console.log(
      "PASS work default, SSH, select all, zoom reset, prompt history, no execution, confirmed quit request",
    );
  } finally {
    await browser.close();
  }
})().catch((err) => {
  console.error(err);
  process.exitCode = 1;
});

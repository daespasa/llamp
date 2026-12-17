const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const fs = require("node:fs");
function pdf() {
  const parts = [
    "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
    ...Array(2).fill(
      "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] /Contents 5 0 R /Resources << >> >>",
    ),
  ];
  const draw = "0.2 0.6 0.4 rg 30 100 200 200 re f\n";
  parts.push(
    "<< /Length " + draw.length + " >>\nstream\n" + draw + "endstream",
  );
  let data = "%PDF-1.4\n",
    index = "xref\n0 6\n0000000000 65535 f \n";
  parts.forEach((s, i) => {
    index += String(data.length).padStart(10, "0") + " 00000 n \n";
    data += i + 1 + " 0 obj\n" + s + "\nendobj\n";
  });
  return (
    data +
    index +
    "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n" +
    data.length +
    "\n%%EOF"
  );
}
if (process.argv[2]) {
  fs.writeFileSync(process.argv[2], pdf());
  process.exit(0);
}
(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME });
  const p = await browser.newPage({ viewport: { width: 1180, height: 710 } });
  const errors = [];
  p.on("pageerror", (e) => errors.push(String(e)));
  p.setDefaultTimeout(5000);
  await p.addInitScript((doc) => {
    const enc = new TextEncoder(),
      handlers = [],
      listeners = {};
    const examples = {
      "README.md":
        "# Atlas\n\n**Local**\n\n<script>alert(1)</script>\n\n![image](https://example.invalid/a.png)",
      "demo.pdf": doc,
      "notes.txt": "Tareas de revisión",
      "index.js": "const port = 8080;",
      "api.php": "<?php echo 'hello';",
      "app.ini": "[server]\nport = 8080",
      "list.sql": "SELECT * FROM projects;",
      "a b's.txt": "Example",
      ".hidden": "Hidden",
    };
    window.channels = [];
    window.writes = [];
    window.drop = (x, y, paths) =>
      listeners["tauri://drag-drop"]({
        payload: { paths, position: { x, y } },
      });
    window.__TAURI_INTERNALS__ = {
      metadata: {
        currentWindow: { label: "main" },
        currentWebview: { label: "main" },
      },
      transformCallback(f) {
        return handlers.push(f) - 1;
      },
      async invoke(c, a) {
        if (c === "plugin:event|listen") {
          listeners[a.event] = handlers[a.handler];
          return 1;
        }
        if (c === "query") {
          const v = a.params;
          if (v.op === "available_projects") return v.paths.map(() => true);
          if (v.op === "tree")
            return {
              rows: v.parts.length
                ? Object.keys(examples).map((name) => ({ name, dir: false }))
                : [{ dir: true, name: "src" }],
            };
          if (v.op === "scan")
            return {
              home: "/workspace",
              os: "linux",
              codex: [{ key: "codex" }],
              github: [],
              gitlab: [],
              ssh: ["lab"],
              tools: { ssh: true },
            };
          if (v.op === "quota") return {};
          return [];
        }
        if (c === "start") {
          channels.push(a.output);
          if (channels.length === 1) {
            // Simulate ConPTY requesting the initial cursor before start resolves.
            a.output.onmessage(enc.encode("\x1b[6n"));
            await new Promise((resolve) => setTimeout(resolve, 150));
            window.writerReady = true;
          }
          if (a.params.kind === "shell")
            a.output.onmessage(enc.encode("\x1b]133;B\x07"));
          return 1;
        }
        if (c === "io" && a.data) {
          if (a.data === "\x1b[1;1R")
            window.cursorConfirmed = !!window.writerReady;
          else writes.push(a.data);
        }
        if (c === "read_file")
          return enc.encode(examples[a.parts.at(-1)] || "External").buffer;
        return 1;
      },
    };
  }, pdf());
  const click = (name) =>
    p.getByRole("button", { name, exact: true }).first().click();
  const shot = async (label) => {
    if (process.env.SHOTS)
      await p.screenshot({ path: process.env.SHOTS + "/" + label + ".png" });
  };
  try {
    await p.goto("http://localhost:49152");
    await click("Saltar");
    await p.waitForFunction(() => window.cursorConfirmed === true, null, {
      timeout: 3500,
    });
    await click("Archivos");
    await click("src");
    assert.equal(await p.getByText(".hidden", { exact: true }).count(), 0);
    await click("Mostrar archivos ocultos");
    await p.getByText(".hidden", { exact: true }).waitFor();
    await click("README.md");
    await p.locator("article h1").waitFor();
    assert.equal(await p.locator("article script,article img").count(), 0);
    await click("Fuente");
    await p.locator(".source").waitFor();
    await click("Vista");
    for (const name of ["index.js", "app.ini", "list.sql", "api.php"]) {
      await click(name);
      await p.locator(".source span").first().waitFor();
    }
    await click("notes.txt");
    await p.getByText("Tareas de revisión").waitFor();
    await click("demo.pdf");
    await p.locator("canvas[aria-label='Página 1']").waitFor();
    await click("Página siguiente");
    await p.locator("canvas[aria-label='Página 2']").waitFor();
    await shot("pdf");
    await click("Cerrar visor");
    const source = p.getByRole("button", { name: "a b's.txt" });
    await source.dragTo(p.locator(".pane"));
    await p.waitForFunction(() => writes.length);
    assert.equal(
      await p.evaluate(() => writes[0]),
      "'" + "/workspace/src/a b'\\''s.txt'",
    );
    await p.evaluate(() =>
      drop(420, 200, ["/tmp/test file.txt", "/tmp/x.sql"]),
    );
    await p.waitForFunction(() => writes.length === 2);
    assert.equal(
      await p.evaluate(() => writes[1]),
      "'/tmp/test file.txt' '/tmp/x.sql'",
    );
    await p.evaluate(() => drop(150, 200, ["/tmp/sample.txt"]));
    await p.getByText("External").waitFor();
    await click("Cerrar visor");
    await click("Codex · Clic derecho para elegir cuenta");
    await p.waitForFunction(() => channels.length === 2);
    await click("Nueva terminal");
    await p.waitForFunction(() => channels.length === 3);
    await p.evaluate(() =>
      channels[1].onmessage(new TextEncoder().encode("Press enter to confirm")),
    );
    await p.locator("#tabs .unread").waitFor();
    await p.getByText("Requiere atención", { exact: true }).waitFor();
    await shot("alerts");
    await p.locator("#tabs .unread").click();
    assert.equal(await p.locator(".unread").count(), 0);
    await p.locator("#tabs button[aria-label=Terminal]").first().click();
    await p.evaluate(() => channels[1].onmessage(new Uint8Array()));
    await p.getByText("Agente finalizado", { exact: true }).waitFor();
    await click("SSH");
    await click("lab");
    await p.waitForFunction(() => channels.length === 4);
    await p.evaluate(() => drop(420, 200, ["/tmp/book.pdf"]));
    await p
      .locator("#toast")
      .getByText(/terminal local/)
      .waitFor();
    assert.equal(await p.evaluate(() => writes.length), 2);
    assert.deepEqual(errors, []);
    console.log("PASS files, PDF, drops and agent notifications");
  } catch (e) {
    await shot("failure");
    console.log(errors, await p.locator("#preview").innerText());
    throw e;
  } finally {
    await browser.close();
  }
})().catch((e) => {
  console.error(e);
  process.exit(1);
});

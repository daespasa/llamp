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
                os: sessionStorage.testOS || "linux",
                codex: [{ key: "codex" }, { key: "codex-demo" }],
                github: ["sample"],
                gitlab: ["example"],
                tools: { gh: true, glab: true, acli: true },
                ssh: ["stage"],
              },
              notes: ["Test.md"],
              branch: "feat/demo-42",
              jira_search: [
                { key: "DEMO-42", title: "Test issue", status: "Open" },
              ],
              quota: {},
            }[a.params.op] || []
          );
        if (c.startsWith("plugin:window|")) {
          (window.actions ||= []).push(c.split("|")[1]);
          if (c.endsWith("|is_maximized")) return false;
        }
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
    const dialog = p.locator("dialog");
    const field = (name) => dialog.getByLabel(name, { exact: true });
    const config = () =>
      p.evaluate(() => JSON.parse(localStorage.getItem("termy-v1")));
    const shot = async (label) => {
      if (!process.env.SHOTS) return;
      await p.waitForTimeout(200);
      await p.screenshot({ path: process.env.SHOTS + "/" + label + ".png" });
    };
    await field("Nombre o apodo").fill("Alex");
    await field("Texto de terminal").selectOption("17");
    await field("Color de acento").selectOption("Cielo");
    await field("Perfil de Codex").selectOption("codex-demo");
    await field("Al iniciar").selectOption("all");
    for (const [width, height] of [
      [840, 510],
      [1440, 900],
      [1100, 680],
    ]) {
      await p.setViewportSize({ width, height });
      await shot("welcome" + width);
      assert(
        await dialog.evaluate(
          (d) =>
            d.scrollWidth <= d.clientWidth && d.scrollHeight <= d.clientHeight,
        ),
      );
    }
    await click("Empezar");
    await p.reload();
    await click("Alex");
    assert.equal(await field("Texto de terminal").inputValue(), "17");
    assert.equal(await field("Perfil de Codex").inputValue(), "codex-demo");
    assert.equal(await field("Al iniciar").inputValue(), "all");
    assert.equal(await field("Color de acento").inputValue(), "Cielo");
    await field("Nombre o apodo").fill("Sin guardar");
    await click("Créditos y legal");
    await dialog.getByText("v" + require("../package.json").version).waitFor();
    await shot("about");
    for (const summary of await dialog.locator("summary").all()) {
      await summary.click();
      await dialog
        .locator("details[open] pre")
        .filter({ hasText: /copyright/i })
        .waitFor();
      await summary.click();
    }
    await click("Volver al perfil");
    assert.equal(await field("Nombre o apodo").inputValue(), "Sin guardar");
    await esc();
    await p.keyboard.press("Control+,");
    await field("Nombre o apodo").waitFor();
    await esc();
    assert.equal((await config()).name, "Alex");
    await p.evaluate(() => localStorage.clear());
    await p.reload();
    await field("Nombre o apodo").fill("Temporal");
    await esc();
    await p.reload();
    await click("Perfil");
    assert.equal(await field("Nombre o apodo").inputValue(), "");
    await click("Cancelar");
    await p.evaluate(() => localStorage.clear());
    await p.reload();
    await click("Saltar");
    await p.reload();
    await click("Perfil");
    await click("Cancelar");
    await click("SSH");
    await click("Nuevo dispositivo");
    await field("Alias SSH o dirección").fill("-oBad");
    await click("Guardar acceso");
    await p.waitForSelector(".warning");
    await field("Alias SSH o dirección").fill("demo");
    await field("Puerto").fill("65536");
    await click("Guardar acceso");
    await dialog.getByText(/65535/).waitFor();
    await field("Puerto").fill("2222");
    await field("Usuario SSH").fill("dev");
    await field("Grupo").fill("Casa");
    await field("Nombre").fill("Archivos");
    await field("Tipo").selectOption("NAS");
    await field("Descripción").fill("Almacenamiento");
    await dialog.locator("summary").click();
    await dialog.getByRole("button", { name: "Menta", exact: true }).click();
    await field("Sistema operativo").fill("Linux");
    await field("Etiquetas").fill("NAS, local");
    await field("Alta").fill("2025-01-01");
    await shot("edit");
    await click("Guardar acceso");
    await click("Fijar Archivos");
    await click("Vincular Archivos a Inicio");
    await shot("devices");
    await esc();
    await click("Nueva sesión");
    await dialog.getByText("Dispositivos del proyecto").waitFor();
    await dialog
      .getByRole("button", { name: "Archivos", exact: true })
      .waitFor();
    await esc();
    await click("Dispositivos");

    await click("Duplicar Archivos");
    await click("Guardar acceso");
    await dialog.getByText(/Ya existe/).waitFor();
    await field("Usuario SSH").fill("ops");
    await click("Guardar acceso");
    await click("Quitar Archivos (copia)");
    await click("Eliminar");
    await click("Quitar stage");
    await click("Ocultar");
    assert.deepEqual((await config()).hiddenHosts, ["stage"]);
    await click("Mostrar alias ocultos");
    await field("Buscar dispositivos").fill("casa");
    await dialog.getByRole("button", { name: "SFTP", exact: true }).click();
    await p.waitForFunction(() =>
      starts.some(
        (s) =>
          s.kind === "sftp" &&
          s.user === "dev" &&
          s.alias === "demo" &&
          s.port === "2222",
      ),
    );
    await click("SSH");
    await p
      .locator("#rows")
      .getByRole("button", { name: "Archivos", exact: true })
      .click({ button: "right" });
    await dialog.getByText("Desvincular de Inicio").waitFor();
    await esc();
    await click("Editar Archivos");
    await field("Nombre").fill("demo");
    await click("Guardar acceso");
    await esc();
    await p
      .locator("#rows")
      .getByRole("button", { name: "demo", exact: true })
      .click();
    await p.waitForFunction(() =>
      starts.some(
        (s) => s.kind === "ssh" && s.alias === "demo" && s.port === "2222",
      ),
    );
    const deviceRow = p
      .locator("#rows")
      .getByRole("button", { name: "demo", exact: true });
    await p.locator("#rows h3").getByText("Dispositivos SSH").waitFor();
    assert.equal((await config()).devices[0].os, "Linux");
    const count = await p.evaluate(() => starts.length);
    const origin = await deviceRow.boundingBox();
    await p.mouse.move(origin.x + 14, origin.y + 10);
    await p.mouse.down();
    await p.mouse.move(origin.x + 34, origin.y + 10, { steps: 4 });
    const dest = p
      .locator(".move-targets button")
      .filter({ hasText: "Inicio" });
    await dest.hover();
    await p.mouse.up();
    await p.locator("footer").getByRole("button", { name: "Inicio" }).waitFor();
    await deviceRow.click({ button: "right" });
    await click("Mover sesión a…");
    await dialog.getByRole("button", { name: "Dispositivos SSH" }).click();
    await p
      .locator("footer")
      .getByRole("button", { name: "Dispositivos SSH" })
      .waitFor();
    assert.equal(await p.evaluate(() => starts.length), count);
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
    await p
      .locator("#rows")
      .getByRole("button", { name: "demo", exact: true })
      .waitFor();
    await p
      .locator("#rows")
      .getByRole("button", { name: "stage", exact: true })
      .waitFor();
    await p.waitForFunction(
      () => starts.length === 2 && starts.every((s) => s.kind === "shell"),
    );
    assert.equal((await config()).devices[0].pin, true);
    assert.deepEqual((await config()).devices[0].projects, ["/mock"]);
    assert(await p.evaluate(() => starts.every((s) => s.kind === "shell")));
    await click("Proyectos");
    await p.getByText("Test", { exact: true }).waitFor();
    const beforeEdit = await config();
    const first = p.locator("#rows .entry").first();
    await first.getByRole("button", { name: "Editar proyecto" }).click();
    await field("Descripción opcional").fill("Descartar");
    await click("Añadir agente");
    await click("Cancelar");
    assert.deepEqual((await config()).projects, beforeEdit.projects);
    await first.locator("button").first().click({ button: "right" });
    await field("Descripción opcional").fill("Entorno local");
    await click("Servidor");
    await click("Menta");
    await click("Añadir agente");
    await field("Nombre del agente").last().fill("Revisión");
    await field("Razonamiento").last().selectOption("high");
    await field("Instrucciones del proyecto").last().fill("Revisar cambios");
    await shot("project-editor");
    await click("Guardar");
    await first.getByText("Entorno local").waitFor();
    const afterEdit = await config();
    assert.equal(afterEdit.selected, beforeEdit.selected);
    const edited = afterEdit.projects.find(
      (x) => x.subtitle === "Entorno local",
    );
    assert.equal(edited.icon, "server");
    assert.equal(edited.color, "Menta");
    assert.equal(edited.agents.at(-1).instruction, "Revisar cambios");
    assert.equal(edited.agents.at(-1).effort, "high");
    await click("Fijar proyecto");
    await click("★ Favoritos");
    assert((await config()).collapsed.includes("★ Favoritos"));
    await click("★ Favoritos");
    await click("Quitar de favoritos");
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
    await esc();
    await click("Paleta de comandos");
    await click("Buscar en Jira");
    await p.waitForFunction(
      () => document.querySelector("dialog input")?.value === "DEMO-42",
    );
    await click("Buscar");
    await dialog.getByText("Test issue").waitFor();
    await esc();
    await p.keyboard.press("Control+Alt+v");
    await dialog.getByText("Imagen del portapapeles").waitFor();
    await p.evaluate(() => {
      const dt = new DataTransfer();
      dt.items.add(
        new File(
          [
            Uint8Array.from(
              atob(
                "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
              ),
              (c) => c.charCodeAt(0),
            ),
          ],
          "demo.png",
          { type: "image/png" },
        ),
      );
      document
        .querySelector("dialog")
        .dispatchEvent(
          new ClipboardEvent("paste", { clipboardData: dt, bubbles: true }),
        );
    });
    await dialog.locator(".clipboard-preview").waitFor({ state: "attached" });
    await esc();
    assert.equal(await p.locator("#quick .quick-ring").count(), 2);
    await p.keyboard.press("F1");
    await dialog.getByText("Atajos de teclado", { exact: true }).waitFor();
    await esc();
    const previous = await config();
    delete previous.devices;
    previous.hosts = ["existing"];
    await p.evaluate(
      (v) => localStorage.setItem("termy-v1", JSON.stringify(v)),
      previous,
    );
    await p.reload();
    await click("SSH");
    await p.getByRole("button", { name: "existing", exact: true }).waitFor();
    assert.equal((await config()).devices[0].host, "existing");
    await p.setViewportSize({ width: 840, height: 510 });
    for (const os of ["linux", "windows", "macos"]) {
      await p.evaluate((v) => (sessionStorage.testOS = v), os);
      await p.reload();
      const buttons = p.locator("#caption button");
      await buttons.first().waitFor();
      const mac = os === "macos";
      const names = await buttons.evaluateAll((items) =>
        items.map((b) => b.title),
      );
      assert.deepEqual(
        names,
        mac
          ? ["Cerrar", "Minimizar", "Maximizar"]
          : ["Minimizar", "Maximizar", "Cerrar"],
      );
      assert.equal((await buttons.first().boundingBox()).x < 30, mac);
      if (mac) {
        assert.deepEqual(
          await buttons.evaluateAll((items) =>
            items.map((b) => getComputedStyle(b, "::before").backgroundColor),
          ),
          ["rgb(255, 95, 87)", "rgb(254, 188, 46)", "rgb(40, 200, 64)"],
        );
        await p.mouse.move(400, 200);
        await shot("mac-controls");
      }
      for (const name of ["Minimizar", "Maximizar", "Cerrar"])
        await buttons.nth(names.indexOf(name)).click();
      assert.deepEqual(
        await p.evaluate(() =>
          actions.filter((a) =>
            ["minimize", "toggle_maximize", "close"].includes(a),
          ),
        ),
        ["minimize", "toggle_maximize", "close"],
      );
    }
    assert.deepEqual(errors, []);
    console.log("PASS");
  } finally {
    await b.close();
  }
})().catch((e) => {
  console.error(e.stack.slice(0, 600));
  process.exit(1);
});

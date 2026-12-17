// Appended to the entry point exclusively for a disposable native CI run.
let stage = "boot";
const report = (step) => query("ci_progress", { step });
async function exerciseDesktop() {
  const wait = async (test) => {
    for (let i = 0; i < 300; i++) {
      if (test()) return;
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
    throw Error("Timeout");
  };
  await report("webview loaded");
  const root = await query("ci_root");
  cfg.projects = [{ name: "Test", path: root, group: "Local", agents: [] }];
  cfg.selected = root;
  cfg.devices = [];
  cfg.hiddenHosts = [];
  cfg.account = "missing-profile";
  cfg.openProjects = [];
  cfg.alerts = false;
  cfg.collapsed = [];
  cfg.restore = false;
  await boot();
  await report("interface ready");
  if (dlg.open) dlg.close();
  stage = "shell ready";
  await wait(() => active?.ready);
  await report(stage);
  stage = "prompt";
  await wait(() => active.prompt);
  await report(stage);
  await new Promise((resolve) => setTimeout(resolve, 900));
  stage = "echo";
  const first = active;
  const { invoke } = await import("@tauri-apps/api/core");
  await invoke("io", {
    id: first.id,
    data: events.windows
      ? "Write-Output ('LLAMP_NATIVE_' + 'OK')\r"
      : "echo LLAMP_NATIVE_OK\r",
  });
  await wait(() => {
    const buf = first.t.buffer.active;
    for (let i = 0; i < buf.length; i++)
      if (buf.getLine(i)?.translateToString(true).trim() === "LLAMP_NATIVE_OK")
        return true;
  });
  await report(stage);
  const hotkey = async (key, shiftKey = true) => {
    const event = new KeyboardEvent("keydown", {
      key,
      ctrlKey: true,
      shiftKey,
      cancelable: true,
    });
    if (!shortcut(event) || !event.defaultPrevented)
      throw Error("Unhandled shortcut");
    await Promise.resolve();
  };
  const control = (label) => {
    const field =
      dlg.querySelector('[aria-label="' + label + '"]') ||
      [...dlg.querySelectorAll("label")].find(
        (node) => node.textContent === label,
      )?.control;
    if (!field) throw Error("Missing UI control");
    return field;
  };
  const press = async (label) => {
    control(label).click();
    // Buttons dispatch their handlers in a microtask so UI errors reach fail().
    await Promise.resolve();
  };
  const submit = () => dlg.querySelector("button.ok").click();
  const marker = async (session, line) => {
    await wait(() => session.done);
    await report("PTY completed");
    await wait(() => {
      const buf = session.t.buffer.active;
      for (let i = 0; i < buf.length; i++) {
        if (buf.getLine(i)?.translateToString(true).includes(line)) return true;
      }
    });
  };
  stage = "accounts";
  if (
    info.codex[0].key !== "codex-work" ||
    account !== "codex-work" ||
    !info.codex.some((c) => c.key === "codex-personal") ||
    !info.github.includes("dev-gh") ||
    !info.gitlab.includes("dev-gl") ||
    info.ssh.length !== 1 ||
    info.ssh[0] !== "dev-box"
  )
    throw Error("Account detection");
  await report(stage);
  stage = "profile and credits";
  preferences();
  if (!dlg.querySelector("h2 small").textContent.startsWith("v"))
    throw Error("Version");
  await press("Créditos y legal");
  if (dlg.querySelector(".about-llamp").hidden) throw Error("Credits");
  await press("Volver al perfil");
  control("Nombre o apodo").value = "Nova";
  control("Texto de terminal").value = "16";
  control("Color de acento").value = "Cielo";
  control("Perfil de Codex").value = "codex-personal";
  control("Nombre o apodo").dispatchEvent(
    new Event("input", { bubbles: true }),
  );
  if (!dlg.querySelector(".sample").textContent.includes("Nova"))
    throw Error("Profile preview");
  submit();
  if (
    cfg.account !== "codex-personal" ||
    first.t.options.fontSize !== 16 ||
    JSON.parse(localStorage.getItem(storageKey)).name !== "Nova"
  )
    throw Error("Apply preferences");
  preferences();
  control("Perfil de Codex").value = "codex-work";
  submit();
  await report(stage);
  stage = "CLI transport";
  for (const name of ["codex-work", "codex-personal"]) {
    const c = launch({
      kind: "codex",
      account: name,
      title: "Codex",
      model: "local-test",
      effort: "high",
      prompt: "Llamp · revisar $HOME",
    });
    await marker(c, "LLAMP_TEST_." + name);
    await close(c);
  }
  if (active !== first || cfg.account !== "codex-work")
    throw Error("Account override");
  await report(stage);
  stage = "device editor";
  await hotkey("S");
  await wait(
    () => dlg.open && dlg.querySelector("h2")?.textContent === "Dispositivos",
  );
  dlg.close();
  fleet.edit();
  control("Nombre").value = "Sandbox";
  control("Alias SSH o dirección").value = "dev-box";
  control("Puerto").value = "70000";
  control("Usuario SSH").value = "qa";
  control("Sistema operativo").value = "Linux";
  control("Versión").value = "24.04";
  control("Etiquetas").value = "local";
  control("Alta").value = "2026-02-01";
  submit();
  if (!dlg.querySelector(".warning") || cfg.devices.length)
    throw Error("Invalid port");
  control("Puerto").value = "2222";
  submit();
  if (
    cfg.devices[0].tags !== "local" ||
    cfg.devices[0].created !== "2026-02-01"
  )
    throw Error("Inventory");
  await press("Vincular Sandbox a Test");
  if (!cfg.devices[0].projects.includes(root)) throw Error("Link device");
  await report(stage);
  stage = "SSH and SFTP";
  await press("Sandbox");
  const ssh = active;
  if (ssh.owner !== null || ssh.params.cwd !== info.home)
    throw Error("Independent SSH");
  await marker(ssh, "LLAMP_TEST_ssh");
  ssh.move.menu();
  await press("Local · Test");
  if (ssh.owner !== root || active !== ssh) throw Error("Attach SSH");
  ssh.move.menu();
  await press("Dispositivos SSH");
  if (ssh.owner !== null) throw Error("Detach SSH");
  await close(ssh);
  fleet.manager();
  await press("SFTP");
  const sftp = active;
  await marker(sftp, "LLAMP_TEST_sftp");
  await close(sftp);
  if (sessions.length !== 1 || active !== first)
    throw Error("Session ownership");
  await report(stage);
  stage = "agent";
  const p = project();
  editAgent();
  dlg.querySelector("input").value = "Test";
  dlg.querySelector("select").value = "high";
  dlg.querySelector(".ok").click();
  await Promise.resolve();
  dlg.close();
  if (
    JSON.parse(localStorage.getItem(storageKey)).projects[0].agents.at(-1)
      .effort !== "high"
  )
    throw Error("Agent");
  mode = 1;
  render();
  document.querySelector("#rows .entry button:last-child").click();
  await Promise.resolve();
  if (!p.favorite) throw Error("Favorites");
  document.querySelector("#rows .group-heading").click();
  await Promise.resolve();
  if (!cfg.collapsed.length) throw Error("Groups");
  await report(stage);
  stage = "rename";
  rename(first);
  dlg.querySelector("input").value = "Local shell";
  dlg.querySelector(".ok").click();
  await Promise.resolve();
  if (first.params.title !== "Local shell") throw Error("Rename");
  await report(stage);
  stage = "tree";
  const tree = await query("tree", { root, parts: [] });
  if (!tree.rows.some((r) => r.name === "hello.md" && !r.dir))
    throw Error("Directory");
  const data = await invoke("read_file", { root, parts: ["hello.md"] });
  if (new TextDecoder().decode(new Uint8Array(data)) !== "# Llamp · València\n")
    throw Error("Preview");
  await report(stage);
  stage = "project discovery";
  const consent = await query("prepare_projects", { roots: [root] });
  const found = await query("search_projects", {
    id: consent.id,
    existing: [],
  });
  if (found.rows.length !== 1) throw Error("Git discovery");
  const items = await query("discover", { cwd: root });
  if (!items.includes("npm run smoke")) throw Error("Script discovery");
  await report(stage);
  stage = "local worktrees";
  const repo = root + "/sample";
  const branches = await query("worktrees", { path: repo });
  if (
    branches.length !== 2 ||
    !branches.some((t) => t.branch === "review") ||
    !(
      await Promise.all(branches.map(({ path }) => query("branch", { path })))
    ).includes("review") ||
    (await query("branch", { path: repo })) !== "main"
  )
    throw Error("Git branch");
  const notes = await query("notes", { folder: info.home + "/notes" });
  if (notes.length !== 1 || !notes[0].endsWith("Demo.md"))
    throw Error("Vault listing");
  await report(stage);
  stage = "shortcuts";
  await hotkey("A");
  if (!first.t.getSelection().includes("LLAMP_NATIVE_OK"))
    throw Error("Select all");
  first.t.clearSelection();
  await hotkey("=", false);
  await hotkey("0", false);
  if (cfg.font !== 15 || first.t.options.fontSize !== 15)
    throw Error("Zoom reset");
  await report(stage);
  stage = "history";
  const command = "echo llamp-ci-history";
  await query("record", { project: root, q: command });
  const commands = await query("complete", {
    project: root,
    items,
    q: "echo llamp-ci",
  });
  if (commands[0] !== command) throw Error("Completion");
  const unrelated = await query("history", {
    project: root + "-other",
    q: "llamp-ci-history",
  });
  if (unrelated.length) throw Error("Project history isolation");
  await hotkey("P");
  await wait(
    () =>
      dlg.open &&
      dlg.querySelector('[aria-label="echo llamp-ci-history"]') &&
      dlg.querySelector('[aria-label="npm run smoke"]'),
  );
  if (!dlg.querySelector('[aria-label="Retomar Codex"]'))
    throw Error("Agent actions");
  dlg.close();
  await report(stage);
  stage = "workflows";
  await query("save", { project: p.path, name: "Demo", q: "git status" });
  const flows = await query("flows", { project: p.path });
  if (!flows.some(([name, body]) => name === "Demo" && body === "git status"))
    throw Error("Workflow");
  await query("delete", { project: p.path, q: "Demo" });
  const png = await query("clip_png", {
    data: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
  });
  if (!png.endsWith(".png")) throw Error("PNG");
  shortcuts();
  if (!dlg.textContent.includes("F2")) throw Error("Shortcuts");
  dlg.close();
  if (!document.querySelector("#quick .quick-ring")) throw Error("Quota");

  await report(stage);
  stage = "second shell";
  const second = launch();
  await wait(() => second.ready && second.prompt);
  focus(first);
  split();
  if (document.querySelectorAll(".pane:not([hidden])").length !== 2)
    throw Error("Split");
  stage = "project layout";
  const divider = document.querySelector(".pane-divider");
  const widths = () =>
    [...document.querySelectorAll(".pane:not([hidden])")]
      .sort((a, b) => a.offsetLeft - b.offsetLeft)
      .map((node) => node.clientWidth);
  const initialWidths = widths();
  divider.dispatchEvent(
    new KeyboardEvent("keydown", { key: "ArrowRight", shiftKey: true }),
  );
  const adjustedWidths = widths();
  if (adjustedWidths[0] <= initialWidths[0]) throw Error("Resize split");
  cfg.projects.push({ name: "Sample", path: repo, group: "Local", agents: [] });
  const transient = launch({
    kind: "git-status",
    cwd: repo,
    title: "Estado Git",
  });
  await marker(transient, "## main");
  if (widths().length !== 1 || tabScope().length !== 1)
    throw Error("Project tab scope");
  choose(p);
  if (
    active !== first ||
    other !== second ||
    widths().join() !== adjustedWidths.join()
  )
    throw Error("Restore split");
  await close(transient);
  if (tabScope().length !== 2 || widths().length !== 2)
    throw Error("Unrelated close changed split");
  await report(stage);
  split();
  if (!active?.ready) throw Error("Focus");
  preferences();
  if (!dlg.open || sessions.length !== 2) throw Error("Desktop");
  await report(stage);
  dlg.close();
  stage = "browser guard";
  if ((await query("ci_guard")) !== true)
    throw Error("Main WebView lost access");
  for (const url of [
    "https://tauri.localhost/",
    "file:///tmp/no",
    "https://user@example.test",
  ]) {
    const denied = await invoke("browse", { action: "validate", url }).then(
      () => false,
      () => true,
    );
    if (!denied) throw Error("Invalid URL accepted");
  }
  await report(stage);
  stage = "local browser";
  await browser();
  await report("browser form");
  const address = await query("ci_web");
  control("Dirección HTTP o HTTPS").value = address;
  await press("Abrir en el panel");
  await wait(() => document.querySelector("#web-area")?.clientWidth > 80);
  await report("browser rectangle");
  let page;
  for (let n = 0; n < 150; n++) {
    page = await query("ci_panel");
    if (page?.path === "/isolated") break;
    if (page?.path === "/unexpected" || page?.path === "/invalid")
      throw Error("Browser isolation");
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  if (page?.path !== "/isolated" || page.width < 80 || page.height < 80)
    throw Error("Browser page");
  await report("isolated page");
  await wait(() =>
    document.querySelector(".web-panel input").value.endsWith("/isolated"),
  );
  preferences();
  await wait(() => dlg.open);
  dlg.close();
  document
    .querySelector('.web-panel button[aria-label="Cerrar navegador"]')
    .click();
  for (let n = 0; n < 60 && (await query("ci_panel")); n++)
    await new Promise((resolve) => setTimeout(resolve, 50));
  if (await query("ci_panel")) throw Error("Browser survived closing");
  if (active !== first || sessions.length !== 2 || !active.ready)
    throw Error("Panel changed terminal");
  await report(stage);
  stage = "close confirmation";
  await hotkey("Q");
  const exitButton = () =>
    dlg.querySelector('button[title="Salir y detener todo"]');
  await wait(() => dlg.open && exitButton());
  dlg.querySelector('button[title="Cancelar"]').click();
  await wait(() => !dlg.open);
  if (!sessions.every((s) => !s.done)) throw Error("Cancelled close");
  await win.close();
  await wait(() => dlg.open && exitButton());
  await report("closing both sessions");
  exitButton().click();
  await new Promise((resolve) => setTimeout(resolve, 8000));
  throw Error("The confirmed close did not destroy the window");
}
exerciseDesktop().catch(async () => {
  const buf = active?.t?.buffer?.active;
  const lines = buf
    ? Array.from(
        { length: buf.length },
        (_, i) => buf.getLine(i)?.translateToString(true) || "",
      )
    : [];
  await report(
    JSON.stringify({
      stage,
      ready: active?.ready,
      done: active?.done,
      prompt: active?.prompt,
      rows: lines.filter(Boolean).length,
      output: lines.some((l) => l.includes("LLAMP_NATIVE_OK")),
      input: lines.some((l) => l.includes("Write-Output")),
      promptText: lines.some((l) => l.includes("> ")),
      ps: lines.some((l) => l.includes("PS ")),
    }),
  );
  await query("ci_failure");
});

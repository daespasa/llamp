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
  split();
  if (!active?.ready) throw Error("Focus");
  preferences();
  if (!dlg.open || sessions.length !== 2) throw Error("Desktop");
  await report(stage);
  dlg.close();
  stage = "close confirmation";
  await win.close();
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

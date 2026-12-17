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
  cfg.projects = [];
  cfg.collapsed = [];
  cfg.restore = false;
  await boot();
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
  stage = "tree";
  await query("tree", { root: p.path, parts: [] });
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
  await query("ci_result", { ok: true });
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
  await query("ci_result", { ok: false });
});

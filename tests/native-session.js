// Appended to the entry point exclusively for a disposable native CI run.
async function exerciseDesktop() {
  const wait = async (test) => {
    for (let i = 0; i < 300; i++) {
      if (test()) return;
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
    throw Error("Timeout");
  };
  await boot();
  if (dlg.open) dlg.close();
  await wait(() => active?.ready && active.prompt);
  const first = active;
  const { invoke } = await import("@tauri-apps/api/core");
  await invoke("io", { id: first.id, data: "echo LLAMP_NATIVE_OK\r" });
  await wait(() => {
    const buf = first.t.buffer.active;
    for (let i = 0; i < buf.length; i++)
      if (buf.getLine(i)?.translateToString(true).trim() === "LLAMP_NATIVE_OK")
        return true;
  });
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

  const second = launch();
  await wait(() => second.ready);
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
exerciseDesktop().catch(() => query("ci_result", { ok: false }));

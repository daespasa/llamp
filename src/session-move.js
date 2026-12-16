import { btn, el, item, modal } from "./ui";

// Keep the PTY and its original working directory intact during a move.
export function moveControls(session, projects, assign) {
  const targets = () =>
    [{ name: "Dispositivos SSH", path: null }, ...projects].filter(
      (p) => session.owner !== p.path,
    );
  const title = (p) => (p.group ? p.group + " · " + p.name : p.name);
  function menu() {
    const body = modal("Mover sesión a…");
    for (const p of targets())
      body.append(
        item(title(p), p.path ? "folder" : "server", () => assign(p.path)),
      );
  }
  function bind(node) {
    node.onpointerdown = (start) => {
      if (start.button !== 0) return;
      let panel, current;
      const controller = new AbortController();
      const listen = (name, fn) =>
        window.addEventListener(name, fn, {
          capture: true,
          signal: controller.signal,
        });
      function stop() {
        controller.abort();
        panel?.remove();
      }
      function update(e) {
        if (!panel) {
          if (
            Math.hypot(e.clientX - start.clientX, e.clientY - start.clientY) < 7
          )
            return;
          panel = el("div", "move-targets");
          const bounds = document
            .querySelector("#rows")
            .getBoundingClientRect();
          panel.style.top = (bounds.height ? bounds.top : 54) + "px";
          panel.append(el("h3", "", "Mover sesión a…"));
          for (const p of targets()) {
            const row = btn(title(p), p.path ? "folder" : "server", () => {});
            row.destination = p;
            panel.append(row);
          }
          document.body.append(panel);
        }
        current?.classList.remove("active");
        current = document
          .elementFromPoint(e.clientX, e.clientY)
          ?.closest(".move-targets button");
        current?.classList.add("active");
      }
      listen("pointermove", update);
      listen("blur", (e) => {
        if (e.target === window) stop();
      });
      listen("pointercancel", stop);
      listen("keydown", (e) => {
        if (e.key === "Escape") stop();
      });
      listen("pointerup", (e) => {
        if (panel) update(e);
        stop();
        if (current && !session.closed) assign(current.destination.path);
      });
    };
  }
  return { menu, bind };
}

// The page is hosted by a separate native WebView. This document contains
// only its controls and the rectangle in which the platform draws the page.
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { $, el, line, tool, btn, modal, field, actions, dlg, fail } from "./ui";

export function browserPanel({ fit, closePreview, focus }) {
  const parent = $("#workspace");
  const box = el("section", "web-panel");
  box.setAttribute("aria-label", "Navegador de Llamp");
  box.hidden = true;
  const slot = el("div");
  slot.id = "web-area";
  const address = el("input");
  address.setAttribute("aria-label", "Dirección del panel");
  address.spellcheck = false;
  address.autocomplete = "off";
  const handle = el("div", "web-divider");
  handle.tabIndex = 0;
  handle.setAttribute("role", "separator");
  handle.setAttribute("aria-label", "Ancho del navegador");
  handle.setAttribute("aria-orientation", "vertical");
  handle.title = "Arrastra para ajustar · Doble clic para centrar";

  let enabled = false,
    shown = false,
    drag,
    last,
    frame,
    ratio = 0.47;
  let queue = Promise.resolve();
  function send(action, url, bounds) {
    // The Windows and macOS native calls can finish out of order. Serialize
    // them and coalesce resize requests into the next animation frame.
    const result = queue.then(() => invoke("browse", { action, url, bounds }));
    queue = result.catch(() => {});
    return result;
  }
  const bounds = () => {
    const r = slot.getBoundingClientRect();
    return {
      x: Math.round(r.x),
      y: Math.round(r.y),
      width: Math.round(r.width),
      height: Math.round(r.height),
    };
  };
  function arrange() {
    const width = Math.max(1, parent.clientWidth);
    const min = Math.min(294, Math.floor(width / 2));
    const max = Math.max(min, width - 242);
    const value = Math.round(Math.max(min, Math.min(max, width * ratio)));
    box.style.width = value + "px";
    handle.setAttribute(
      "aria-valuenow",
      String(Math.round((value / width) * 100)),
    );
    handle.setAttribute(
      "aria-valuemin",
      String(Math.round((min / width) * 100)),
    );
    handle.setAttribute(
      "aria-valuemax",
      String(Math.round((max / width) * 100)),
    );
  }
  function sync() {
    if (!enabled) return;
    const hidden = !$("#preview").hidden;
    box.hidden = hidden;
    if (hidden || dlg.open || drag != null) {
      if (shown) send("hide").catch(fail);
      shown = false;
      return;
    }
    arrange();
    const rect = bounds();
    if (!rect.width || !rect.height) return;
    const key = JSON.stringify(rect);
    if (!shown || key !== last) {
      send(shown ? "resize" : "show", undefined, rect).catch(fail);
      shown = true;
      last = key;
    }
  }
  function schedule() {
    if (enabled && !frame)
      frame = requestAnimationFrame(() => {
        frame = undefined;
        sync();
        fit();
      });
  }
  const dialogs = new MutationObserver(sync);
  dialogs.observe(dlg, { attributes: true, attributeFilter: ["open"] });
  dialogs.observe($("#preview"), {
    attributes: true,
    attributeFilter: ["hidden"],
  });
  new ResizeObserver(schedule).observe(parent);
  function close() {
    if (!enabled) return;
    enabled = shown = false;
    box.hidden = true;
    update("");
    handle.classList.remove("dragging");
    last = undefined;
    drag = undefined;
    send("close").catch(fail);
    requestAnimationFrame(() => {
      fit();
      focus();
    });
  }
  function update(url) {
    address.title = url;
    if (!url || document.activeElement !== address) address.value = url;
  }
  async function navigate(url) {
    closePreview();
    box.hidden = false;
    arrange();
    const rect = bounds();
    if (!rect.width || !rect.height) {
      box.hidden = true;
      throw Error("Amplía la ventana para abrir el navegador.");
    }
    enabled = shown = true;
    last = JSON.stringify(rect);
    update(url);
    try {
      await send("open", url, rect);
    } catch (error) {
      close();
      throw error;
    }
    schedule();
  }
  address.onfocus = () => address.select();
  address.onblur = () => {
    address.value = address.title;
  };
  address.onkeydown = (e) => {
    if (e.key === "Enter")
      send("validate", address.value)
        .then((url) => {
          if (!enabled) return;
          focus();
          return navigate(url);
        })
        .catch(fail);
    if (e.key === "Escape") focus();
  };
  const nav = (label, glyph, action) => tool(label, glyph, () => send(action));
  box.append(
    handle,
    line(
      nav("Atrás", "go-previous", "back"),
      nav("Adelante", "go-next", "forward"),
      nav("Recargar página", "view-refresh", "reload"),
      address,
      tool("Cerrar navegador", "window-close", close),
    ),
    slot,
  );
  parent.append(box);
  const listener = getCurrentWebview().listen("llamp-browser-url", (e) => {
    if (enabled && typeof e.payload === "string") update(e.payload);
  });
  listener.catch(fail);
  handle.onpointerdown = (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    handle.setPointerCapture(e.pointerId);
    drag = e.pointerId;
    handle.classList.add("dragging");
    sync();
  };
  handle.onpointermove = (e) => {
    if (e.pointerId !== drag) return;
    const r = parent.getBoundingClientRect();
    ratio = Math.max(0, Math.min(1, (r.right - e.clientX) / r.width));
    arrange();
    schedule();
  };
  handle.onlostpointercapture = () => {
    drag = undefined;
    handle.classList.remove("dragging");
    schedule();
  };
  handle.ondblclick = () => {
    ratio = 0.47;
    schedule();
  };
  handle.onkeydown = (e) => {
    if (!["ArrowLeft", "ArrowRight", "Enter", "Home"].includes(e.key)) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "ArrowLeft") ratio += 0.04;
    else if (e.key === "ArrowRight") ratio -= 0.04;
    else ratio = 0.47;
    ratio = Math.max(0.1, Math.min(0.9, ratio));
    schedule();
  };
  return function open() {
    modal("Navegador");
    const q = field(
      "Dirección HTTP o HTTPS",
      enabled ? address.value : "http://localhost:3000",
    );
    q.select();
    const go = async (action) => {
      const url = await send(action, q.value);
      if (!dlg.open || !q.isConnected) return;
      dlg.close();
      if (action === "validate") await navigate(url);
    };
    q.onkeydown = (e) => {
      if (e.key === "Enter") go("validate").catch(fail);
    };
    dlg.append(
      btn("Abrir en el navegador del sistema", "web-browser", () =>
        go("system"),
      ),
      btn("Abrir en otra ventana de Llamp", "view-dual", () => go("window")),
    );
    if (enabled)
      dlg.append(
        btn("Cerrar navegador", "window-close", () => {
          dlg.close();
          close();
        }),
      );
    actions("Abrir en el panel", () => go("validate"));
  };
}

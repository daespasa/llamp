import { el, tool, btn, icon } from "./ui";
import { invoke } from "@tauri-apps/api/core";

const images = {
  png: "png",
  jpg: "jpeg",
  jpeg: "jpeg",
  gif: "gif",
  webp: "webp",
};
const lang = {
  js: "javascript",
  jsx: "javascript",
  mjs: "javascript",
  cjs: "javascript",
  php: "php",
  ini: "ini",
  toml: "ini",
  sql: "sql",
  json: "json",
  ts: "typescript",
  tsx: "typescript",
  sh: "bash",
  css: "css",
  html: "xml",
  xml: "xml",
  py: "python",
  rs: "rust",
};
export function glyph(name) {
  const ext = name.split(".").pop().toLowerCase();
  return Object.hasOwn(images, ext)
    ? "image-x-generic"
    : Object.hasOwn(lang, ext)
      ? "code"
      : "file";
}
export function viewer(panel, refit, attach) {
  let current,
    dispose = () => {};
  function close() {
    current = null;
    dispose();
    dispose = () => {};
    panel.replaceChildren();
    panel.hidden = true;
    refit();
  }
  async function show(file) {
    close();
    current = file;
    const name = file.parts.at(-1),
      ext = name.split(".").pop().toLowerCase();
    const bar = el("div", "line preview-bar"),
      label = el("span", "ellipsis", name),
      body = el("div", "preview-body", "Abriendo…"),
      actions = el("div", "line");
    label.title = file.path;
    const expand = tool("Ampliar visor", "view-dual", () => {
      panel.classList.toggle("wide-view");
      refit();
    });
    bar.append(
      icon(glyph(name)),
      label,
      actions,
      expand,
      tool("Cerrar visor", "window-close", close),
    );
    panel.append(bar, body);
    panel.hidden = false;
    refit();
    const valid = () => current === file && body.isConnected;
    const error = (e) => {
      if (valid()) body.replaceChildren(el("p", "dim", String(e)));
    };
    try {
      const bytes = new Uint8Array(
        await invoke("read_file", { root: file.root, parts: file.parts }),
      );
      if (!valid()) return;
      if (ext === "pdf") {
        const pdf = await import("./pdf");
        if (valid()) dispose = pdf.load(bytes, body, actions, error);
        return;
      }
      if (Object.hasOwn(images, ext)) {
        const img = el("img");
        img.alt = name;
        img.onerror = () => error("Imagen no válida.");
        img.src = URL.createObjectURL(
          new Blob([bytes], { type: "image/" + images[ext] }),
        );
        dispose = () => URL.revokeObjectURL(img.src);
        actions.append(
          tool("Adjuntar a Codex", "codex", () => attach(file.path)),
        );
        img.onclick = () => img.classList.toggle("actual-size");
        body.replaceChildren(img);
        return;
      }
      let text;
      try {
        if (bytes.includes(0)) throw Error();
        text = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
      } catch {
        throw Error(
          "Formato binario o texto no compatible. Usa un archivo UTF-8.",
        );
      }
      const pre = el("pre", "source", text || "Archivo vacío");
      body.replaceChildren(pre);
      if (bytes.length > 250000) return;
      if (["md", "markdown"].includes(ext)) {
        const { default: MarkdownIt } = await import("markdown-it");
        if (!valid()) return;
        // No raw HTML, active links, or remote subresources in project documents.
        const md = new MarkdownIt({ html: false, linkify: false }).disable([
          "image",
          "link",
          "autolink",
        ]);
        const article = el("article", "markdown");
        article.innerHTML = md.render(text);
        const flip = btn("Fuente", null, () => {
          const raw = article.isConnected;
          body.replaceChildren(raw ? pre : article);
          flip.querySelector("span").textContent = raw ? "Vista" : "Fuente";
          flip.setAttribute("aria-label", raw ? "Vista" : "Fuente");
        });
        body.replaceChildren(article);
        actions.append(flip);
      } else if (Object.hasOwn(lang, ext)) {
        const { highlight } = await import("./syntax");
        if (valid()) pre.innerHTML = highlight(text, lang[ext]);
      }
    } catch (e) {
      error(e);
    }
  }
  return {
    show,
    close,
    get current() {
      return current;
    },
  };
}

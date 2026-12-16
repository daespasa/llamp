import {
  getDocument,
  GlobalWorkerOptions,
} from "pdfjs-dist/legacy/build/pdf.mjs";
import worker from "pdfjs-dist/legacy/build/pdf.worker.min.mjs?url";
import { el, tool } from "./ui";
GlobalWorkerOptions.workerSrc = worker;

export function load(data, body, actions, error) {
  const job = getDocument({
    data,
    useWasm: false,
    useWorkerFetch: false,
    disableWorkerRendering: true,
    maxImageSize: 16000000,
    useSystemFonts: true,
  });
  let dead = false,
    render,
    doc,
    page = 1,
    zoom = 1,
    version = 0,
    delay;
  const count = el("small");
  const prev = tool("Página anterior", "go-previous", () => {
    page--;
    draw();
  });
  const next = tool("Página siguiente", "go-next", () => {
    page++;
    draw();
  });
  const more = tool("Acercar", "list-add", () => {
    zoom = Math.min(3, zoom + 0.25);
    draw();
  });
  const less = tool("Alejar", "caption-minimize", () => {
    zoom = Math.max(0.5, zoom - 0.25);
    draw();
  });
  async function draw() {
    if (!doc || dead) return;
    const seq = ++version;
    render?.cancel();
    count.textContent = page + " / " + doc.numPages;
    prev.disabled = page <= 1;
    next.disabled = page >= doc.numPages;
    more.disabled = zoom >= 3;
    less.disabled = zoom <= 0.5;
    try {
      const pdfPage = await doc.getPage(page);
      if (dead || seq !== version) return;
      const base = pdfPage.getViewport({ scale: 1 });
      const scale = (Math.max(50, body.clientWidth - 36) * zoom) / base.width;
      const ratio = Math.min(
        devicePixelRatio,
        2,
        Math.sqrt(10000000 / (base.height * base.width * scale * scale)),
      );
      const viewport = pdfPage.getViewport({ scale: scale * ratio });
      const canvas = el("canvas");
      canvas.width = Math.ceil(viewport.width);
      canvas.height = Math.ceil(viewport.height);
      canvas.style.width = viewport.width / ratio + "px";
      canvas.setAttribute("aria-label", "Página " + page);
      render = pdfPage.render({ canvas, viewport });
      await render.promise;
      if (!dead && seq === version) {
        body.replaceChildren(canvas);
        body.scrollTo(0, 0);
        pdfPage.cleanup();
      }
    } catch (e) {
      if (!dead && seq === version) error("No se pudo mostrar esta página.");
    }
  }
  const resize = new ResizeObserver(() => {
    clearTimeout(delay);
    delay = setTimeout(draw, 120);
  });
  job.promise
    .then((result) => {
      if (dead) return;
      doc = result;
      actions.append(prev, count, next, less, more);
      resize.observe(body);
      draw();
    })
    .catch(() => {
      if (!dead) error("PDF no válido o protegido con contraseña.");
    });
  return () => {
    dead = true;
    clearTimeout(delay);
    resize.disconnect();
    render?.cancel();
    job.destroy().catch(() => {});
  };
}

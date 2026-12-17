import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { SearchAddon } from "@xterm/addon-search";
import { ImageAddon } from "@xterm/addon-image";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { invoke, Channel } from "@tauri-apps/api/core";
import {
  isPermissionGranted,
  sendNotification,
} from "@tauri-apps/plugin-notification";
import { el, fail, palette, dlg } from "./ui";
import "@xterm/xterm/css/xterm.css";
export const query = (op, args = {}) =>
  invoke("query", { params: { op, ...args } });
export const browse = (url) => invoke("browse", { url });
let next = 1;
const dark = {
  background: "#050506",
  foreground: "#e6e8ed",
  cursor: "#82e6c6",
  selectionBackground: "#354d52",
  red: "#f8888c",
  green: "#80ddc1",
  blue: "#8db8ff",
  magenta: "#cab1ff",
};
export function create(params, events) {
  const id = next++,
    node = el("div", "pane"),
    ghost = el("div", "ghost");
  const t = new Terminal({
    fontFamily: "Jet, monospace",
    fontSize: 15,
    theme: dark,
    cursorStyle: "bar",
    cursorWidth: 2,
    scrollback: 12000,
    allowProposedApi: true,
    allowTransparency: false,
    scrollOnUserInput: true,
  });
  const fit = new FitAddon(),
    search = new SearchAddon();
  t.loadAddon(fit);
  t.loadAddon(search);
  t.loadAddon(
    new WebLinksAddon((e, url) => {
      if (e.metaKey || e.ctrlKey) browse(url).catch(fail);
    }),
  );
  const s = {
    id,
    node,
    t,
    fit,
    search,
    params,
    blocks: [],
    ready: false,
    done: false,
    prompt: false,
    at: Date.now(),
    open: false,
  };
  let row = 0,
    col = 0,
    began = 0,
    cmd = "",
    lastAlert = 0,
    revision = 0,
    delay,
    sources = [],
    stamp = 0,
    options = [],
    last = "";
  const project = () => s.owner || params.cwd;
  const send = (data) => {
    if (s.ready && !s.done) invoke("io", { id, data }).catch(fail);
  };
  const io = t.onData(send);
  const buffer = () => t.buffer.active;
  const line = (r, a, b) =>
    buffer().getLine(r)?.translateToString(true, a, b) || "";
  const pos = () => buffer().baseY + buffer().cursorY;
  const content = () =>
    s.prompt &&
    !s.done &&
    pos() === row &&
    buffer().type === "normal" &&
    buffer().cursorX >= col &&
    !line(row, buffer().cursorX).trim()
      ? buffer().getLine(row)?.translateToString(false, col, buffer().cursorX)
      : undefined;
  const reset = () => {
    clearTimeout(delay);
    revision++;
    options = [];
    ghost.textContent = "";
  };
  s.pastePaths = (paths) => {
    const typed = content();
    if (typed === undefined)
      return fail("Vuelve al final de la línea para insertar rutas.");
    reset();
    events.focus(s);
    t.paste((typed && !/\s$/.test(typed) ? " " : "") + paths);
  };
  s.insert = (value) => {
    const typed = content();
    if (typed === undefined || /[\x00-\x1f\x7f]/.test(value))
      return fail(
        "Vuelve al final de la línea en Bash para insertar esta orden.",
      );
    reset();
    t.focus();
    if (value.startsWith(typed)) t.paste(value.slice(typed.length));
    else {
      if (typed) send(events.windows ? "\x1b" : "\x15");
      t.paste(value);
    }
  };
  async function complete(expand = false) {
    const q = content();
    if (!q || q.startsWith(" ")) {
      if (expand) send("\t");
      return;
    }
    const seq = ++revision;
    if (expand || Date.now() - stamp > 15000) {
      sources = await query("discover", { cwd: params.cwd });
      stamp = Date.now();
    }
    const rows = await query("complete", {
      project: project(),
      q,
      items: sources,
    });
    if (seq !== revision || content() !== q) return;
    options = rows;
    last = q;
    if (expand) {
      if (!rows.length) send("\t");
      else if (rows.length === 1) s.insert(rows[0]);
      else
        palette("Completar", (v) =>
          rows
            .filter((r) => r.toLowerCase().includes(v.toLowerCase()))
            .map((r) => [r, "corner-down-left", () => s.insert(r), "Insertar"]),
        );
    } else if (rows.length && buffer().baseY === buffer().viewportY) {
      const rect = node.querySelector(".xterm-screen");
      if (!rect) return;
      const x = rect.clientWidth / t.cols,
        y = rect.clientHeight / t.rows;
      ghost.style.left = 14 + buffer().cursorX * x + "px";
      ghost.style.top = 13 + buffer().cursorY * y + "px";
      ghost.style.lineHeight = y + "px";
      ghost.style.fontSize = t.options.fontSize + "px";
      ghost.textContent = rows[0].slice(
        q.length,
        q.length + t.cols - buffer().cursorX,
      );
    }
  }
  function finish(code) {
    if (cmd && cmd.trim() && !cmd.startsWith(" ")) {
      const output = [];
      for (let i = Math.max(row + 1, pos() - 300); i < pos(); i++)
        output.push(line(i, 0));
      s.blocks.unshift({
        cmd,
        code,
        ms: Date.now() - began,
        output: output.join("\n").slice(-32768),
      });
      s.blocks.length = Math.min(50, s.blocks.length);
      query("record", { project: project(), q: cmd }).catch(fail);
    }
    cmd = "";
    reset();
    s.prompt = false;
  }
  if (params.kind === "shell") {
    t.parser.registerOscHandler(133, (data) => {
      const [op, n] = data.split(";");
      if (op === "B") {
        s.prompt = true;
        row = pos();
        col = buffer().cursorX;
      }
      if (op === "C") {
        began = Date.now();
        if (s.prompt) cmd = line(row, col);
        s.prompt = false;
        reset();
      }
      if (op === "D") finish(Number(n) || 0);
      return true;
    });
    t.onCursorMove(() => {
      reset();
      if (s.prompt) delay = setTimeout(() => complete().catch(fail), 85);
    });
    t.onScroll(reset);
  }
  t.attachCustomKeyEventHandler((e) => {
    if (e.type !== "keydown") return true;
    if (events.shortcut(e)) return false;
    if (e.ctrlKey || e.altKey || e.metaKey || !s.prompt) return true;
    if (e.key === "ArrowRight" && options.length && content() === last) {
      e.preventDefault();
      s.insert(options[0]);
      return false;
    }
    if (e.key === "Tab" && !e.shiftKey && content()) {
      e.preventDefault();
      clearTimeout(delay);
      complete(true).catch(fail);
      return false;
    }
    if (e.key === "Escape" && options.length) {
      reset();
      return false;
    }
    if (e.key === "Enter") {
      began = Date.now();
      cmd = content() || "";
      s.prompt = false;
      reset();
    }
    return true;
  });
  async function notify(msg) {
    if (!["codex", "agent"].includes(params.kind) || s.closed) return;
    const visible =
      document.hasFocus() && node.classList.contains("focused") && !dlg.open;
    if (!visible) {
      s.notice = s.done ? "Agente finalizado" : "Requiere atención";
      events.update();
    }
    if (!events.alerts() || visible) return;
    if (await isPermissionGranted())
      sendNotification({ title: "Llamp · " + params.title, body: msg });
  }
  function attention() {
    if (Date.now() - lastAlert > 10000) {
      lastAlert = Date.now();
      notify("Un agente necesita tu atención.").catch(() => {});
    }
  }
  t.onBell(attention);
  let recent = "";
  // The backend owns the ConPTY startup handshake. Buffer early output
  // until start() resolves so later xterm replies also reach a live writer.
  const pendingOutput = [];
  const channel = new Channel();
  channel.onmessage = (payload) => {
    if (!s.ready) {
      pendingOutput.push(payload);
      return;
    }
    receive(payload);
  };
  function receive(payload) {
    if (s.closed) return;
    const bytes = new Uint8Array(payload);
    if (!bytes.length) {
      s.done = true;
      reset();
      t.writeln("\r\n\x1b[90mSesión finalizada\x1b[0m");
      events.update();
      notify("Un agente ha terminado.").catch(() => {});
      return;
    }
    s.at = Date.now();
    t.write(bytes);
    if (params.kind === "codex" || params.kind === "agent") {
      recent = (recent + new TextDecoder().decode(bytes)).slice(-600);
      if (
        /press enter to confirm|would you like to run|pulsa intro para confirmar|¿quieres permitir/i.test(
          recent,
        )
      ) {
        attention();
        recent = "";
      }
    }
  }
  s.mount = async () => {
    if (s.open) return;
    s.open = true;
    t.open(node);
    node.append(ghost);
    t.loadAddon(new ImageAddon({ enableSizeReports: false, storageLimit: 16 }));
    fit.fit();
    t.focus();
    t.onResize(({ rows, cols }) => {
      if (s.ready && !s.done)
        invoke("io", { id, size: [rows, cols] }).catch(fail);
    });
    try {
      await invoke("start", {
        id,
        params,
        rows: t.rows,
        cols: t.cols,
        output: channel,
      });
      s.ready = true;
      for (const payload of pendingOutput) receive(payload);
      pendingOutput.length = 0;
      if (s.closed) await invoke("io", { id });
    } catch (err) {
      s.done = true;
      t.writeln("\x1b[31m" + String(err) + "\x1b[0m");
      events.update();
    }
  };
  s.close = () => {
    s.closed = true;
    reset();
    io.dispose();
    if (s.ready && !s.done) invoke("io", { id }).catch(fail);
    t.dispose();
    node.remove();
  };
  node.addEventListener("pointerdown", () => events.focus(s));
  node.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    events.menu(s, e);
  });
  s.focus = () => {
    if (!dlg.open && !s.closed) t.focus();
  };
  return s;
}

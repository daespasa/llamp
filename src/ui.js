export const $ = (s) => document.querySelector(s);
export function el(tag, cls = "", text = "") {
  const e = document.createElement(tag);
  e.className = cls;
  e.textContent = text;
  return e;
}
export function icon(name, color) {
  const e = el("span", "icon");
  e.style.setProperty("--src", 'url("/assets/icons/' + name + '.svg")');
  if (color) e.style.backgroundColor = color;
  return e;
}
export function btn(name, glyph, fn, hint = "", color) {
  const e = el("button");
  e.type = "button";
  e.title = name;
  e.setAttribute("aria-label", name);
  if (glyph) e.append(icon(glyph, color));
  e.append(el("span", "ellipsis", name));
  if (hint) e.append(el("kbd", "", hint));
  e.onclick = (event) => {
    event.stopPropagation();
    Promise.resolve()
      .then(() => fn(event))
      .catch(fail);
  };
  return e;
}
export function tool(name, glyph, fn, color) {
  const b = btn(name, glyph, fn, "", color);
  b.querySelector(".ellipsis").remove();
  return b;
}
export function line(...items) {
  const d = el("div", "line");
  d.append(...items);
  return d;
}
export const dlg = $("dialog");
let timer;
export function fail(err) {
  console.error(err);
  if (dlg.open) {
    let p = dlg.querySelector(".warning") || el("p", "warning");
    p.textContent = String(err);
    p.style.color = "#ffada2";
    dlg.append(p);
    return;
  }
  clearTimeout(timer);
  $("#toast").textContent = String(err);
  timer = setTimeout(() => ($("#toast").textContent = ""), 4500);
}
export function modal(title, anchor) {
  dlg.onpaste = null;
  if (dlg.open) dlg.close();
  dlg.replaceChildren(el("h2", "", title));
  dlg.className = anchor ? "pop" : "";
  dlg.removeAttribute("style");
  dlg.showModal();
  dlg.scrollTop = 0;
  if (anchor) {
    const { left, top, bottom } = anchor.getBoundingClientRect();
    dlg.style.left = Math.max(9, Math.min(innerWidth - 395, left)) + "px";
    if (top > innerHeight / 2) dlg.style.bottom = innerHeight - top + 6 + "px";
    else dlg.style.top = bottom + 6 + "px";
  }
  return dlg;
}
dlg.addEventListener("click", (e) => {
  if (e.target !== dlg) return;
  const r = dlg.getBoundingClientRect();
  if (
    e.clientX < r.left ||
    e.clientX > r.right ||
    e.clientY < r.top ||
    e.clientY > r.bottom
  )
    dlg.close();
});
export function item(name, glyph, fn, hint = "", color) {
  return btn(
    name,
    glyph,
    (e) => {
      dlg.close();
      return fn(e);
    },
    hint,
    color,
  );
}
export function field(name, value = "", type = "input") {
  const id = crypto.randomUUID();
  const l = el("label", "", name);
  l.htmlFor = id;
  const f = el(type);
  f.id = id;
  f.value = value;
  dlg.append(l, f);
  return f;
}
export function actions(name, fn, ...more) {
  const box = el("div", "actions");
  const ok = btn(name, null, fn);
  ok.className = "ok";
  box.append(
    ...more,
    item("Cancelar", null, () => {}),
    ok,
  );
  dlg.append(box);
}
export function palette(
  title,
  provider,
  initial = "",
  help = "↑ ↓   Navegar      Intro   Elegir      Esc   Cerrar",
) {
  modal(title);
  const q = el("input");
  q.placeholder = "Buscar…";
  q.value = initial;
  const list = el("div", "results");
  dlg.append(q, list, el("small", "", help));
  let request = 0,
    index = 0;
  function select(i) {
    const rows = list.querySelectorAll("button");
    if (!rows.length) return;
    index = (i + rows.length) % rows.length;
    rows.forEach((b, j) => b.classList.toggle("chosen", j === index));
    rows[index].scrollIntoView({ block: "nearest" });
  }
  async function reload(preserve = false) {
    const n = ++request;
    if (!preserve) list.replaceChildren();
    const rows = await provider(q.value);
    if (request !== n || !q.isConnected || !dlg.open) return;
    const selection =
      preserve && index > 0
        ? list.querySelector(".chosen")?.getAttribute("aria-label")
        : null;
    list.replaceChildren();
    for (const row of rows) list.append(item(...row));
    if (!rows.length) list.append(el("p", "", "Sin resultados"));
    select(
      selection
        ? Math.max(
            0,
            rows.findIndex(([name]) => name === selection),
          )
        : 0,
    );
  }
  q.oninput = () => reload().catch(fail);
  q.onkeydown = (e) => {
    if (["ArrowUp", "ArrowDown", "Enter"].includes(e.key)) {
      e.preventDefault();
      if (e.key === "Enter")
        list
          .querySelector(".chosen")
          ?.dispatchEvent(
            new MouseEvent("click", { ctrlKey: e.ctrlKey, metaKey: e.metaKey }),
          );
      else select(index + (e.key === "ArrowDown" ? 1 : -1));
    }
  };
  q.focus();
  reload().catch(fail);
  let frame;
  return () => {
    if (frame || !dlg.open || !q.isConnected) return;
    frame = requestAnimationFrame(() => {
      frame = undefined;
      if (dlg.open && q.isConnected) reload(true).catch(fail);
    });
  };
}

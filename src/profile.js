import { btn, dlg, el, line, modal } from "./ui";

const accents = {
  Menta: "#78dfbf",
  Cielo: "#87bdff",
  Lavanda: "#c3abff",
  Melocotón: "#ffa984",
};
export const accent = (cfg) => accents[cfg.accent] || accents.Menta;

export function control(
  parent,
  title,
  tag = "input",
  value = "",
  choices = [],
) {
  const label = el("label", "setting", title),
    node = el(tag);
  for (const [key, text] of choices) node.append(new Option(text, key));
  node.setAttribute("aria-label", title);
  node.value = value;
  label.append(node);
  parent.append(label);
  return node;
}

export function profile(cfg, info, apply, first = false) {
  modal(first ? "Te damos la bienvenida a Termy" : "Perfil y preferencias");
  dlg.className = "preferences";
  const mark = el("img");
  mark.src = "/termy.svg";
  mark.alt = "";
  dlg.querySelector("h2").prepend(mark);
  const hint = el(
    "p",
    "",
    first
      ? "Personaliza tu terminal. Puedes cambiarlo todo desde Perfil."
      : "Estos ajustes solo se guardan en este equipo.",
  );
  const sample = el("div", "sample");
  const who = el("span", "ellipsis"),
    cursor = el("i");
  sample.append(who, el("span", "prompt-mark"), cursor);
  const form = el("form", "preferences-form");
  dlg.append(hint, sample, form);
  const name = control(form, "Nombre o apodo", "input", cfg.name);
  name.maxLength = 36;
  name.placeholder = "Opcional";
  name.autocomplete = "off";
  name.parentElement.classList.add("wide");
  const size = control(
    form,
    "Texto de terminal",
    "select",
    cfg.font,
    Array.from({ length: 19 }, (_, i) => [i + 10, i + 10 + " px"]),
  );
  const color = control(
    form,
    "Color de acento",
    "select",
    cfg.accent || "Menta",
    Object.keys(accents).map((k) => [k, k]),
  );
  const account = control(
    form,
    "Perfil de Codex",
    "select",
    cfg.account,
    info.codex.map((c) => [c.key, c.key]),
  );
  const start = control(
    form,
    "Al iniciar",
    "select",
    cfg.restore ? "all" : "last",
    [
      ["last", "Último proyecto"],
      ["all", "Proyectos abiertos"],
    ],
  );
  function preview() {
    who.textContent = (name.value.trim() || "termy") + "  ~";
    sample.style.fontSize = size.value + "px";
    sample.style.setProperty("--mint", accents[color.value]);
  }
  form.oninput = preview;
  preview();
  const skip = btn(first ? "Saltar" : "Cancelar", null, () => dlg.close());
  const ok = el("button", "ok", first ? "Empezar" : "Guardar cambios");
  ok.type = "submit";
  const actions = line(skip, ok);
  actions.className = "actions wide";
  form.append(actions);
  form.onsubmit = (e) => {
    e.preventDefault();
    Object.assign(cfg, {
      name: name.value.trim(),
      font: Number(size.value),
      accent: color.value,
      account: account.value,
      restore: start.value === "all",
    });
    apply();
    dlg.close();
  };
  name.focus();
}

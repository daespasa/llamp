import { version } from "../package.json";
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

export function profile(cfg, info, apply, first, links) {
  modal(first ? "Te damos la bienvenida a Llamp" : "Perfil y preferencias");
  dlg.className = "preferences";
  const mark = el("img");
  mark.src = "/llamp.svg";
  mark.alt = "";
  dlg.querySelector("h2").prepend(mark);
  const sample = el("div", "sample");
  const who = el("span", "ellipsis"),
    cursor = el("i");
  sample.append(who, el("span", "prompt-mark"), cursor);
  const form = el("form", "preferences-form");
  dlg.append(links, sample, form);
  if (!first) {
    const about = el("section", "about-llamp");
    about.hidden = true;
    const toggle = btn("Créditos y legal", "profile", () => {
      about.hidden = !about.hidden;
      form.hidden = sample.hidden = !about.hidden;
      toggle.setAttribute("aria-expanded", String(!about.hidden));
      toggle.querySelector(".ellipsis").textContent = about.hidden
        ? "Créditos y legal"
        : "Volver al perfil";
      toggle.setAttribute("aria-label", toggle.textContent);
      toggle.title = toggle.textContent;
      dlg.scrollTop = 0;
    });
    toggle.setAttribute("aria-expanded", "false");
    links.append(toggle);
    dlg.querySelector("h2").append(el("small", "dim", "v" + version));
    about.append(
      el("h3", "", "Créditos y legal"),
      el("p", "", "Creado por Daniel Espasa · @daespasa"),
      el(
        "p",
        "",
        "Rust · Tauri · xterm.js · PDF.js · Highlight.js · Markdown-it",
      ),
      el(
        "p",
        "",
        "El perfil y los proyectos se guardan en este equipo. Los servicios externos que conectes se rigen por sus propias condiciones.",
      ),
      el(
        "p",
        "",
        "El proyecto no incluye una licencia general de distribución. Consulta los avisos de las fuentes e iconos incluidos.",
      ),
    );
    for (const [title, path] of [
      ["Inter · OFL", "fonts/inter-OFL.txt"],
      ["JetBrains Mono · OFL", "fonts/jetbrainsmono-OFL.txt"],
      ["Lucide · ISC y MIT", "icons/LICENSE"],
      ["LobeHub · MIT", "icons/LICENSE-lobehub"],
    ]) {
      const details = el("details"),
        text = el("pre");
      details.append(el("summary", "", title), text);
      details.ontoggle = async () => {
        if (!details.open || text.textContent) return;
        try {
          const res = await fetch("/assets/" + path);
          if (!res.ok) throw Error();
          text.textContent = await res.text();
        } catch {
          text.textContent = "No se pudo abrir el aviso incluido.";
        }
      };
      about.append(details);
    }
    dlg.append(about);
  }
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
  const tabScope =
    !first &&
    control(
      form,
      "Pestañas de terminal",
      "select",
      cfg.allTabs ? "all" : "project",
      [
        ["project", "Proyecto activo"],
        ["all", "Todos los proyectos"],
      ],
    );
  if (tabScope) tabScope.parentElement.classList.add("wide");
  function preview() {
    who.textContent = (name.value.trim() || "llamp") + "  ~";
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
      allTabs: tabScope?.value === "all",
    });
    apply();
    dlg.close();
  };
  name.focus();
}

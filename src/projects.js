import { btn, el, line, tool } from "./ui";
import { control } from "./profile";

const icons = new Map(
  Object.entries({
    folder: "Carpeta",
    "utilities-terminal": "Terminal",
    git: "Git",
    "web-browser": "Web",
    server: "Servidor",
    blocks: "Aplicación",
    workflow: "Flujo",
    branch: "Rama",
    starred: "Estrella",
    "image-x-generic": "Imagen",
    "accessories-text-editor": "Notas",
  }),
);
const colors = new Map(
  Object.entries({
    Predeterminado: null,
    Azul: "#86baff",
    Menta: "#69debb",
    Violeta: "#b8a0ff",
    Rosa: "#ff9bcf",
    Coral: "#ff9288",
    Ámbar: "#f6c471",
    Verde: "#a9da80",
  }),
);

export function projectButton(p, choose, edit) {
  const b = btn(
    p.name,
    icons.has(p.icon) ? p.icon : "folder",
    choose,
    "",
    colors.get(p.color),
  );
  if (p.subtitle) {
    b.querySelector(".ellipsis").append(el("small", "ellipsis", p.subtitle));
    b.title = p.name + " · " + p.subtitle;
  }
  b.oncontextmenu = (e) => {
    e.preventDefault();
    edit();
  };
  return b;
}

export function effortControl(parent, agent) {
  return control(parent, "Razonamiento", "select", agent?.effort || "medium", [
    ["low", "Bajo"],
    ["medium", "Medio"],
    ["high", "Alto"],
    ["xhigh", "Máximo"],
  ]);
}
export function projectOptions(parent, p) {
  const subtitle = control(parent, "Descripción opcional", "input", p.subtitle);
  const appearance = appearanceOptions(parent, p);
  const list = el("div", "agent-drafts");
  function appendAgent(a = {}) {
    const row = el("details"),
      title = el("summary", "", a.name || "Nuevo agente");
    row.append(title);
    const name = control(row, "Nombre del agente", "input", a.name);
    name.oninput = () => (title.textContent = name.value || "Nuevo agente");
    control(row, "Modelo opcional", "input", a.model);
    control(row, "Instrucciones del proyecto", "textarea", a.instruction);
    effortControl(row, a);
    row.append(btn("Eliminar agente", "user-trash", () => row.remove()));
    list.append(row);
    if (!a.name) {
      row.open = true;
      name.focus();
    }
  }
  parent.append(
    line(
      el("h3", "", "Agentes del proyecto"),
      tool("Añadir agente", "list-add", () => appendAgent()),
    ),
    list,
  );
  for (const a of p.agents) appendAgent(a);
  return () => {
    const agents = [];
    for (const row of list.children) {
      const [name, model, instruction] = row.querySelectorAll("input,textarea");
      if (!name.value.trim()) {
        row.open = true;
        name.focus();
        return null;
      }
      agents.push({
        name: name.value.trim(),
        model: model.value.trim(),
        instruction: instruction.value,
        effort: row.querySelector("select").value,
      });
    }
    return { agents, subtitle: subtitle.value.trim(), ...appearance() };
  };
}

export const deviceIcon = (d) => (icons.has(d.icon) ? d.icon : "server");
export const deviceColor = (d) => colors.get(d.color);
export function appearanceOptions(parent, p) {
  let glyph = icons.has(p.icon) ? p.icon : "folder",
    color = colors.has(p.color) ? p.color : "Predeterminado";
  const shapes = el("div", "choices"),
    swatches = el("div", "choices");
  function draw() {
    shapes.replaceChildren();
    swatches.replaceChildren();
    for (const [key, name] of icons) {
      const b = tool(
        name,
        key,
        () => {
          glyph = key;
          draw();
        },
        colors.get(color),
      );
      b.setAttribute("aria-pressed", String(key === glyph));
      shapes.append(b);
    }
    for (const [name, value] of colors) {
      const b = btn(name, null, () => {
        color = name;
        draw();
      });
      b.replaceChildren(el("span", "", value ? "●" : "○"));
      b.style.color = value || "inherit";
      b.setAttribute("aria-pressed", String(name === color));
      swatches.append(b);
    }
  }
  draw();

  parent.append(shapes, swatches);
  return () => ({ icon: glyph, color });
}

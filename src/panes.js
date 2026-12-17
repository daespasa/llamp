// Splits belong to the project, even when the tab strip shows every session.
// A pane always owns the original terminal node and its running PTY.
export function paneLayout(container, sessions, fit) {
  const splits = new Map();
  const divider = document.createElement("div");
  divider.className = "pane-divider";
  divider.tabIndex = 0;
  divider.setAttribute("role", "separator");
  divider.setAttribute("aria-label", "Ancho de los paneles");
  divider.setAttribute("aria-orientation", "vertical");
  divider.title = "Arrastra para ajustar · Doble clic para centrar";
  divider.hidden = true;
  container.append(divider);
  let current,
    pair,
    drag,
    frame,
    sequence = 0;

  function recent(owner, except) {
    let candidate;
    for (const s of sessions) {
      if (
        s.closed ||
        s === except ||
        (owner !== undefined && s.owner !== owner)
      )
        continue;
      if (!candidate || candidate.focusOrder < s.focusOrder) candidate = s;
    }
    return candidate;
  }
  function forget(s) {
    const split = splits.get(s.owner);
    if (!split?.members.includes(s)) return;
    splits.delete(s.owner);
    return split.members.find((member) => member !== s);
  }
  function show(s) {
    const next = splits.get(s.owner);
    if (next && !next.members.includes(s)) {
      // Opening a third tab replaces the focused half, never its peer.
      next.members[next.focused] = s;
    }
    if (next) next.focused = next.members.indexOf(s);
    if (next !== pair) drag = undefined;
    current = s;
    current.focusOrder = ++sequence;
    pair = next;
    divider.hidden = !pair;
    for (const entry of sessions) {
      const index = pair ? pair.members.indexOf(entry) : entry === s ? 0 : -1;
      entry.node.hidden = index === -1;
      entry.node.classList.toggle("focused", entry === s);
      entry.node.classList.toggle("left-pane", !!pair && index === 0);
      entry.node.classList.toggle("right-pane", index === 1);
    }
    if (pair) resize();
    return pair?.members[1 - pair.focused];
  }
  function toggle(launch, focus) {
    const s = current;
    if (!s) return;
    if (pair) {
      splits.delete(s.owner);
      focus(s);
      return;
    }
    const peer = recent(s.owner, s);
    // Standalone SSH devices get a local home shell as their new peer.
    // Reconnecting or choosing a remote directory would require a user action.
    const members = peer ? [peer, s] : [s, launch(s)];
    splits.set(s.owner, { members, ratio: 0.5, focused: 1 });
    focus(members[1]);
  }
  function resize(ratio = pair?.ratio) {
    if (!pair) return;
    const width = container.clientWidth;
    if (!width) return;
    const min = Math.min(180, width / 2);
    const x = Math.max(min, Math.min(width - min, Math.round(ratio * width)));
    pair.ratio = ratio;
    container.style.setProperty("--split-width", x + "px");
    divider.setAttribute(
      "aria-valuemin",
      String(Math.round((min / width) * 100)),
    );
    divider.setAttribute(
      "aria-valuemax",
      String(Math.round(100 - (min / width) * 100)),
    );
    divider.setAttribute(
      "aria-valuenow",
      String(Math.round((x / width) * 100)),
    );
  }
  function adjust(ratio) {
    if (!pair) return;
    const limit = Math.min(0.5, 180 / Math.max(1, container.clientWidth));
    resize(Math.max(limit, Math.min(1 - limit, ratio)));
    if (!frame)
      frame = requestAnimationFrame(() => {
        frame = undefined;
        fit();
      });
  }
  divider.onpointerdown = (e) => {
    if (e.button !== 0 || !pair) return;
    e.preventDefault();
    divider.setPointerCapture(e.pointerId);
    drag = e.pointerId;
    divider.classList.add("dragging");
  };
  divider.onpointermove = (e) => {
    if (drag !== e.pointerId || !pair) return;
    const bounds = container.getBoundingClientRect();
    adjust((e.clientX - bounds.x) / Math.max(1, bounds.width));
  };
  divider.onlostpointercapture = () => {
    drag = undefined;
    divider.classList.remove("dragging");
  };
  divider.ondblclick = () => adjust(0.5);
  divider.onkeydown = (e) => {
    if (!pair) return;
    const delta = e.shiftKey ? 0.1 : 0.025;
    const to = {
      ArrowLeft: pair.ratio - delta,
      ArrowRight: pair.ratio + delta,
      Home: 0.5,
      Enter: 0.5,
    }[e.key];
    if (typeof to !== "number") return;
    e.preventDefault();
    e.stopPropagation();
    adjust(to);
  };
  new ResizeObserver(() => {
    resize();
    fit();
  }).observe(container);
  return { show, toggle, recent, forget };
}

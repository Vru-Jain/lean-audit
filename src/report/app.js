// lean-audit report behaviour. Text from Lean or the paper is only ever set with textContent.
(() => {
  "use strict";
  const data = JSON.parse(document.getElementById("data").textContent);
  const decls = new Map(data.decls.map((d) => [d.name, d]));
  const flagsOf = new Map();
  for (const f of data.flags) {
    if (!flagsOf.has(f.decl)) flagsOf.set(f.decl, []);
    flagsOf.get(f.decl).push(f);
  }

  const el = (tag, attrs = {}, ...kids) => {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) {
      if (v !== undefined && v !== null) e.setAttribute(k, v);
    }
    for (const k of kids.flat()) e.append(k instanceof Node ? k : document.createTextNode(String(k)));
    return e;
  };
  const declLink = (name) =>
    decls.has(name) ? el("a", { href: "#decl/" + encodeURIComponent(name), "data-decl": name }, name) : el("span", {}, name);

  // Hovering or focusing a declaration name highlights it everywhere on the page.
  let lit = [];
  const highlight = (name) => {
    for (const e of lit) e.classList.remove("is-hl");
    lit = name ? [...document.querySelectorAll(`[data-decl="${CSS.escape(name)}"]`)] : [];
    for (const e of lit) e.classList.add("is-hl");
  };
  const declAt = (t) => t instanceof Element && t.closest("a[data-decl], .dname")?.getAttribute("data-decl");
  document.addEventListener("pointerover", (e) => highlight(declAt(e.target)));
  document.addEventListener("focusin", (e) => highlight(declAt(e.target)));

  // Declaration panel, opened by #decl/<name>.
  const panel = document.getElementById("decl");
  const body = panel.querySelector(".panel-body");
  const section = (title, ...content) => [el("h3", {}, title), ...content];
  const render = (d) => {
    const flags = flagsOf.get(d.name) || [];
    body.replaceChildren(...[
      el("h2", {}, d.name),
      el("p", { class: "where" }, `${d.kind}, ${d.place}`, d.reachable ? "" : ", not used by the main theorems"),
      d.statements.length
        ? el("p", {}, "Paper: ", d.statements.flatMap((s, i) => [i ? ", " : "", el("a", { href: "#st-" + s.replace(/ /g, "-").replace(/[()]/g, "") }, s)]))
        : "",
      el("pre", { "data-source": "lean-source" }, el("code", {}, d.source || d.signature)),
      d.docstring ? el("p", { class: "doc", "data-source": "lean-docstring" }, d.docstring) : "",
      d.binders.length ? section("Binders", el("ol", { class: "binders" }, d.binders.map((b) => el("li", {}, el("code", {}, b))))) : "",
      flags.length
        ? section("Flags", el("ul", {}, flags.map((f) => el("li", {}, el("span", { class: "sev-" + f.severity }, f.severity), " ", f.label, ": ", f.detail))))
        : "",
      section("Uses", d.uses.length ? el("ul", {}, d.uses.map((u) => el("li", {}, declLink(u)))) : el("p", { class: "none" }, "No project declarations.")),
      section("Used by", d.used_by.length ? el("ul", {}, d.used_by.map((u) => el("li", {}, declLink(u)))) : el("p", { class: "none" }, "Nothing in the project.")),
    ].flat());
  };
  let opener = null;
  const sync = () => {
    const m = location.hash.match(/^#decl\/(.+)$/);
    let d = null;
    // A hand-typed or truncated link can hold a malformed escape; treat it as no declaration.
    try {
      d = m && decls.get(decodeURIComponent(m[1]));
    } catch {}
    if (!d) {
      panel.hidden = true;
      return;
    }
    if (panel.hidden) opener = document.activeElement;
    render(d);
    panel.hidden = false;
    panel.scrollTop = 0;
    panel.focus({ preventScroll: true });
  };
  const close = () => {
    panel.hidden = true;
    history.replaceState(null, "", location.pathname + location.search);
    if (opener instanceof HTMLElement) opener.focus({ preventScroll: true });
  };
  panel.querySelector(".close").addEventListener("click", close);
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && !panel.hidden) close();
  });
  window.addEventListener("hashchange", sync);
  sync();

  // Warning groups: the first five show, the rest on request.
  for (const b of document.querySelectorAll(".more-btn")) {
    b.addEventListener("click", () => {
      const open = b.closest(".kind-group").toggleAttribute("data-open");
      b.setAttribute("aria-expanded", String(open));
      b.textContent = open ? "Show fewer" : b.dataset.label;
    });
  }

  // The section list along the top marks the section being read.
  const tocLinks = new Map([...document.querySelectorAll(".toc a")].map((a) => [a.getAttribute("href").slice(1), a]));
  if ("IntersectionObserver" in window) {
    const io = new IntersectionObserver(
      (entries) => {
        for (const en of entries) {
          if (!en.isIntersecting) continue;
          for (const a of tocLinks.values()) a.removeAttribute("aria-current");
          tocLinks.get(en.target.id)?.setAttribute("aria-current", "location");
        }
      },
      { rootMargin: "-20% 0px -75% 0px" },
    );
    for (const s of document.querySelectorAll("main > section")) io.observe(s);
  }

  // The section rail follows the reader's scroll position.
  const railLinks = new Map([...document.querySelectorAll(".rail a")].map((a) => [a.getAttribute("href").slice(1), a]));
  if (railLinks.size && "IntersectionObserver" in window) {
    const io = new IntersectionObserver(
      (entries) => {
        for (const en of entries) {
          if (!en.isIntersecting) continue;
          for (const a of railLinks.values()) a.removeAttribute("aria-current");
          railLinks.get(en.target.id)?.setAttribute("aria-current", "location");
        }
      },
      { rootMargin: "0px 0px -75% 0px" },
    );
    for (const s of document.querySelectorAll(".sec")) io.observe(s);
  }

  // Popups beside their trigger: Mathlib docstrings on library names, notes on terms. The first one eases in;
  // while one is open, the next appears at once.
  const place = (box, anchor) => {
    const r = anchor.getBoundingClientRect();
    const below = r.bottom + 6 + box.offsetHeight <= innerHeight;
    box.style.left = Math.max(8, Math.min(r.left, innerWidth - box.offsetWidth - 8)) + "px";
    box.style.top = (below ? r.bottom + 6 : r.top - box.offsetHeight - 6) + "px";
    box.style.setProperty("--origin", below ? "top left" : "bottom left");
  };
  const tip = document.getElementById("tip");
  const note = document.getElementById("note");
  let lastShown = 0;
  const show = (box, anchor, ...content) => {
    const instant = performance.now() - lastShown < 300;
    for (const b of [tip, note]) if (b !== box) b.hidden = true;
    box.classList.toggle("instant", instant || !box.hidden);
    box.replaceChildren(...content);
    box.hidden = false;
    place(box, anchor);
    lastShown = performance.now();
  };
  const hide = () => {
    if (!tip.hidden || !note.hidden) lastShown = performance.now();
    tip.hidden = true;
    note.hidden = true;
  };
  const popupFor = (t) => {
    if (!(t instanceof Element)) return null;
    const lib = t.closest("a.lib");
    if (lib) {
      const d = data.library[lib.dataset.lib];
      return d && d.docstring
        ? [tip, lib, el("strong", {}, lib.dataset.lib), el("br"), d.docstring, el("br"), el("span", { class: "where" }, d.module)]
        : null;
    }
    // A term, or a link that holds one (the guarantee steps).
    const term = t.closest(".term") || t.closest("a")?.querySelector(".term");
    return term ? [note, term, term.dataset.note] : null;
  };
  const onPoint = (e) => {
    const p = popupFor(e.target);
    if (p) show(...p);
    else hide();
  };
  document.addEventListener("pointerover", onPoint);
  document.addEventListener("focusin", onPoint);
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") hide();
  });

  // Claim map: hovering or focusing a claim draws the claims it uses and dims the rest.
  const svg = document.querySelector(".claimmap");
  if (svg) {
    const edges = svg.querySelector(".edges");
    const NS = "http://www.w3.org/2000/svg";
    const W = 152, H = 30;
    const clear = () => {
      edges.replaceChildren();
      svg.classList.remove("is-focus");
      for (const n of svg.querySelectorAll(".on")) n.classList.remove("on");
    };
    const focus = (node) => {
      clear();
      const key = node.dataset.node;
      const uses = data.map.uses[key] || [];
      const [x, y] = data.map.pos[key];
      svg.classList.add("is-focus");
      node.classList.add("on");
      for (const u of uses) {
        const target = svg.querySelector(`a.node[data-node="${CSS.escape(u)}"]`);
        const to = data.map.pos[u];
        if (!target || !to) continue;
        target.classList.add("on");
        const [x0, y0, x1, y1] = [x + W, y + H / 2, to[0], to[1] + H / 2];
        const p = document.createElementNS(NS, "path");
        p.setAttribute("d", `M${x0},${y0} C${x0 + 24},${y0} ${x1 - 24},${y1} ${x1},${y1}`);
        edges.append(p);
        const len = p.getTotalLength();
        p.style.strokeDasharray = len;
        p.style.strokeDashoffset = len;
        requestAnimationFrame(() => (p.style.strokeDashoffset = "0"));
      }
    };
    svg.addEventListener("pointerover", (e) => {
      const n = e.target instanceof Element && e.target.closest("a.node");
      if (n) focus(n);
    });
    svg.addEventListener("pointerleave", clear);
    svg.addEventListener("focusin", (e) => {
      const n = e.target instanceof Element && e.target.closest("a.node");
      if (n) focus(n);
    });
    svg.addEventListener("focusout", clear);
  }

  // Severity bar: pressing a severity shows only its warnings; pressing it again shows all.
  const flagsView = document.getElementById("flags");
  for (const b of document.querySelectorAll(".sevbar button")) {
    b.addEventListener("click", () => {
      const on = b.getAttribute("aria-pressed") !== "true";
      for (const o of document.querySelectorAll(".sevbar button")) o.setAttribute("aria-pressed", "false");
      b.setAttribute("aria-pressed", String(on));
      if (on) flagsView.dataset.filter = b.dataset.filter;
      else delete flagsView.dataset.filter;
    });
  }
})();

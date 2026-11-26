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
      d.statement ? el("p", {}, "Paper: ", el("a", { href: "#st-" + d.statement.replace(/ /g, "-").replace(/[()]/g, "") }, d.statement)) : "",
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
    const d = m && decls.get(decodeURIComponent(m[1]));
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

  // Flag groups: the first ten show, the rest on request.
  for (const b of document.querySelectorAll(".more-btn")) {
    b.addEventListener("click", () => {
      const open = b.closest(".sev-group").toggleAttribute("data-open");
      b.setAttribute("aria-expanded", String(open));
      b.textContent = open ? "Show fewer" : b.dataset.label;
    });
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

  // Mathlib docstrings on hover or focus of a library name.
  const tip = document.getElementById("tip");
  const showTip = (a) => {
    const lib = data.library[a.dataset.lib];
    if (!lib || !lib.docstring) return;
    tip.replaceChildren(el("strong", {}, a.dataset.lib), el("br"), lib.docstring, el("br"), el("span", { class: "where" }, lib.module));
    tip.hidden = false;
    const r = a.getBoundingClientRect();
    tip.style.left = Math.max(8, Math.min(r.left, innerWidth - tip.offsetWidth - 8)) + "px";
    tip.style.top = (r.bottom + 6 + tip.offsetHeight > innerHeight ? r.top - tip.offsetHeight - 6 : r.bottom + 6) + "px";
  };
  const libAt = (t) => t instanceof Element && t.closest("a.lib");
  document.addEventListener("pointerover", (e) => {
    const a = libAt(e.target);
    if (a) showTip(a);
    else tip.hidden = true;
  });
  document.addEventListener("focusin", (e) => {
    const a = libAt(e.target);
    if (a) showTip(a);
    else tip.hidden = true;
  });
})();

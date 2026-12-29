// How Settings is laid out: a home page with a search box, the switches used
// most and a list of pages, each opening in place. In a wide window the home
// page stays on the left. What is on the pages comes from settings.ts.
import { type Entry, search } from "./settings_search";

export type State = { text: string; bad?: boolean };
export type SettingsPage = {
  id: string; name: string; sub: string;
  /** Leaves a gap above it in the list. */
  gap?: boolean;
  /** Shown on the right of its line in the list. */
  status?: () => State;
  body?: HTMLElement[];
  /** In place of `body`: tabs, with `top` staying in sight above them. */
  top?: HTMLElement;
  tabs?: [name: string, body: HTMLElement[]][];
};
export type Tile = {
  icon: string; name: string; on: () => boolean; text: () => string;
  press?: () => void;
  /** Opens this below the tiles instead. */
  opens?: HTMLElement;
  find?: string;
};
type Options = {
  pages: SettingsPage[]; tiles: Tile[]; banners: HTMLElement[];
  /** Run now and on every state change. */
  onSync: (fn: () => void) => void;
  seg: (options: [string, string][], get: () => string, choose: (k: string) => unknown, full?: boolean) => HTMLElement;
};

const ICONS: Record<string, string> = {
  look: '<rect x="3" y="5" width="18" height="14" rx="3"/><rect x="6" y="8.5" width="5" height="5" rx="1"/><path d="M14 9.5h4M14 13h3M6 16.5h12"/>',
  discord: '<path d="M4 5h16v11H11l-4 3.5V16H4z"/><path d="M8 9.5h8M8 12.5h5"/>',
  lyrics: '<path d="M4 6h11M4 11h16M4 16h9"/><path d="M4 20h5"/>',
  desktop: '<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M9 20.5h6M7 13h10"/>',
  players: '<circle cx="7" cy="17.5" r="2.7"/><circle cx="17" cy="15.5" r="2.7"/><path d="M9.7 17.5V6l10-2v11.5"/>',
  appearance: '<circle cx="12" cy="12" r="8.5"/><path d="M12 3.5v17a8.5 8.5 0 0 0 0-17z" fill="currentColor"/>',
  app: '<rect x="3" y="7" width="18" height="11" rx="2"/><path d="M7 11h.01M10.5 11h.01M14 11h.01M17.3 11h.01M8 14.7h8"/>',
  help: '<path d="M20 12a8 8 0 1 1-2.6-5.9M20 3.5V8h-4.5"/><path d="M12 8v4.2l2.6 1.6"/>',
  moon: '<path d="M19.5 14.5A8 8 0 0 1 9.5 4.5a8 8 0 1 0 10 10z"/>',
  mini: '<rect x="3" y="5" width="18" height="14" rx="2"/><rect x="12" y="12" width="6.5" height="4.5" rx="1" fill="currentColor"/>',
  search: '<circle cx="11" cy="11" r="6.5"/><path d="M16 16l4.5 4.5"/>',
  back: '<path d="M14.5 5.5L8 12l6.5 6.5"/>',
  go: '<path d="M9.5 6l6 6-6 6"/>',
};
function icon(name: string): HTMLElement {
  const s = el("span", "set-ic");
  s.innerHTML = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name]}</svg>`;
  return s;
}
export const arrow = () => icon("go");

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls = "", ...kids: (Node | string)[]): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  e.append(...kids);
  return e;
}

/** Wide enough for the list and a page side by side (settings.css has the same width). */
const WIDE = "(min-width: 760px)";

export function settingsLayout({ pages, tiles, banners, onSync, seg }: Options): HTMLElement {
  const home = el("div", "set-home");
  const detail = el("div", "set-detail");
  const root = el("div", "set-layout", home, detail);
  const sections = new Map<string, HTMLElement>();
  const items = new Map<string, HTMLElement>();
  let open = "";
  let homeTop = 0;

  const go = (id: string) => {
    const scroller = root.closest(".page");
    if (!open && id) homeTop = scroller?.scrollTop ?? 0;
    open = id;
    root.classList.toggle("in", !!id);
    // Side by side there is always a page to show.
    const shown = id || pages[0].id;
    for (const [k, s] of sections) s.hidden = k !== shown;
    for (const [k, b] of items) b.classList.toggle("on", k === shown);
    scroller?.scrollTo(0, id ? 0 : homeTop);
  };

  // ── the pages ──
  type Found = Entry & { show: () => void; hidden: () => boolean };
  const entries: Found[] = [];
  const index = (page: SettingsPage, within: HTMLElement[], where: string, before = () => {}) => {
    for (const row of within.flatMap((b) => [...b.querySelectorAll<HTMLElement>(".set-row, summary")])) {
      const text = (q: string) => row.querySelector(q)?.textContent ?? "";
      entries.push({
        title: text(".set-title, b"), where, text: `${text(".set-desc, small")} ${row.dataset.find ?? ""}`,
        hidden: () => !!row.hidden,
        show: () => {
          go(page.id);
          before();
          const group = row.closest("details");
          if (group) group.open = true;
          row.scrollIntoView({ block: "center" });
          // Start the highlight over, also when the same setting is found twice.
          row.classList.remove("set-found");
          void row.offsetWidth;
          row.classList.add("set-found");
          // Gone afterwards, or it would flash again whenever the page reopens.
          row.addEventListener("animationend", () => row.classList.remove("set-found"), { once: true });
        },
      });
    }
  };
  for (const p of pages) {
    const back = el("button", "set-back", icon("back"), "Settings");
    back.addEventListener("click", () => {
      go("");
      items.get(p.id)?.focus({ preventScroll: true });
    });
    const section = el("section", "set-page", el("header", "", back, el("h1", "", p.name)));
    if (p.tabs) {
      const tabs = p.tabs;
      let tab = tabs[0][0];
      const panes = tabs.map(([, body]) => el("div", "set-pane", ...body));
      const choose = (name: string) => {
        tab = name;
        panes.forEach((x, i) => (x.hidden = tabs[i][0] !== name));
      };
      const bar = seg(tabs.map(([n]) => [n, n]), () => tab, choose, true);
      choose(tab);
      section.append(el("div", "set-stick", ...(p.top ? [p.top] : []), bar), ...panes);
      // Clicked, not called, so the bar moves along.
      tabs.forEach(([name, body], i) => index(p, body, `${p.name} › ${name}`, () => bar.querySelectorAll("button")[i].click()));
    } else {
      section.append(...(p.body ?? []));
      index(p, p.body ?? [], p.name);
    }
    sections.set(p.id, section);
    detail.append(section);
  }

  // ── home: the search box ──
  const input = el("input");
  input.type = "search";
  input.placeholder = "Search settings";
  input.setAttribute("aria-label", "Search settings");
  const results = el("div", "set-results");

  // ── home: the switches ──
  const opened: HTMLElement[] = [];
  const tileBox = el("div", "set-tiles", ...tiles.map((t) => {
    const state = el("small");
    const b = el("button", "set-tile", icon(t.icon), el("b", "", t.name), state);
    const box = t.opens;
    const reveal = (on: boolean) => {
      if (box) box.hidden = !on;
      b.setAttribute("aria-expanded", String(on));
    };
    if (box) {
      opened.push(box);
      reveal(false);
      entries.push({ title: t.name, where: "Settings", text: t.find ?? "", hidden: () => false, show: () => { go(""); reveal(true); } });
    }
    b.addEventListener("click", () => (box ? reveal(!!box.hidden) : t.press?.()));
    onSync(() => {
      b.classList.toggle("on", t.on());
      if (!box) b.setAttribute("aria-pressed", String(t.on()));
      state.textContent = t.text();
    });
    return b;
  }));

  // ── home: the list ──
  const list = el("nav", "set-nav");
  for (const p of pages) {
    if (p.gap || !list.lastElementChild) list.append(el("div", "set-group-box"));
    const state = el("em");
    const b = el("button", "set-item", icon(p.id), el("span", "", el("b", "", p.name), el("small", "", p.sub)), state, arrow());
    b.addEventListener("click", () => go(p.id));
    const status = p.status;
    if (status) onSync(() => {
      const s = status();
      state.textContent = s.text;
      state.classList.toggle("bad", !!s.bad);
    });
    items.set(p.id, b);
    list.lastElementChild!.append(b);
  }
  const usual = el("div", "", tileBox, ...opened, list);
  home.append(el("h1", "", "Settings"), el("label", "set-search", icon("search"), input, el("kbd", "", "/")), ...banners, usual, results);

  const find = () => {
    const typed = input.value.trim();
    usual.hidden = !!typed;
    results.hidden = !typed;
    if (!typed) return results.replaceChildren();
    const found = search(entries.filter((e) => !e.hidden()), typed);
    results.replaceChildren(found.length
      ? el("div", "set-group-box", ...found.map((e) => {
          const b = el("button", "set-item", el("span", "", el("b", "", e.title), el("small", "", e.where)), arrow());
          b.addEventListener("click", () => {
            clear();
            e.show();
          });
          return b;
        }))
      : el("p", "set-none", 'No setting matches that. Try one word, like "font" or "overlay".'));
  };
  const clear = () => {
    input.value = "";
    find();
  };
  input.addEventListener("input", find);
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") results.querySelector("button")?.click();
    if (e.key !== "Escape") return;
    e.preventDefault();
    clear();
    input.blur();
  });

  // "/" searches, Escape goes back (before it would leave fullscreen).
  window.addEventListener("keydown", (e) => {
    if (e.defaultPrevented || document.body.dataset.page !== "settings" || document.querySelector(".set-modal")) return;
    if ((e.target as HTMLElement).closest?.("input, textarea, select")) return;
    if (e.key === "/" && !e.ctrlKey && !e.altKey && !e.metaKey) {
      e.preventDefault();
      go("");
      input.focus();
    } else if (e.key === "Escape" && open && !matchMedia(WIDE).matches) {
      e.preventDefault();
      go("");
    }
  });
  // The Settings tab, pressed while on Settings, goes home. Caught on the way
  // down: by the time the tab itself hears it, every press looks like that.
  document.getElementById("tabs")?.addEventListener("click", (e) => {
    if (document.body.dataset.page === "settings" && (e.target as HTMLElement).closest('.tab[data-page="settings"]')) go("");
  }, true);

  find();
  go("");
  return root;
}

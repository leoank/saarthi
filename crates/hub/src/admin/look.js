// How the page looks, kept in this browser: the theme, whether the Hindi words show and where in the list of pages, the lit
// leaf in the frame and, on a narrow window, the list itself. It runs before the page is drawn, so that no other theme is seen first.
"use strict";

(() => {
  const root = document.documentElement;
  const dark = matchMedia("(prefers-color-scheme: dark)");
  const narrow = matchMedia("(max-width: 759px)");
  const get = (key) => {
    try {
      return localStorage.getItem(key);
    } catch {
      return null; // a browser that keeps nothing: the choice lasts as long as the page
    }
  };
  const keep = (key, value) => {
    try {
      localStorage.setItem(key, value);
    } catch {}
  };
  const THEMES = ["dusk", "soot", "lac", "day"];
  let theme = THEMES.includes(get("saarthi-theme")) ? get("saarthi-theme") : "system";
  const wear = () => (root.dataset.theme = theme === "system" ? (dark.matches ? "dusk" : "day") : theme);
  wear();
  root.classList.toggle("latin", get("saarthi-latin") === "yes");
  root.classList.toggle("here", get("saarthi-list") === "here"); // the Hindi at the open page alone
  let say = () => {}; // the settings, once they are there
  dark.addEventListener("change", () => (wear(), say()));

  // The leaf stands beside the open page while the list stands at the side, else above, at how far one has read.
  function place() {
    const frame = document.querySelector(".frame"), lit = document.getElementById("lit");
    const current = document.querySelector('#nav a[aria-current="page"]');
    const box = frame.getBoundingClientRect();
    lit.toggleAttribute("hidden", !current || document.getElementById("app").hidden);
    if (!narrow.matches && current) {
      const line = current.querySelector(".la").getBoundingClientRect();
      lit.style.translate = `-12px ${line.top + line.height / 2 - box.top - 12}px`;
    } else {
      const count = 7 * Math.round((box.width - 16) / 72), rest = root.scrollHeight - innerHeight;
      const at = rest > 0 ? Math.round((scrollY / rest) * (count - 1)) : 0;
      lit.style.translate = `${8 + ((at + 0.5) * (box.width - 16)) / count - 12}px -12px`;
    }
  }

  document.addEventListener("DOMContentLoaded", () => {
    const $ = (id) => document.getElementById(id);
    const open = (button, on) => button.setAttribute("aria-expanded", on);
    const pages = $("pages"), themes = $("themes"), system = $("theme-system"), words = $("words"), list = $("list");
    const show = (on) => pages.setAttribute("aria-expanded", root.classList.toggle("pages-open", on));
    const set = (row, on, value = on ? "on" : "off") => {
      row.setAttribute("aria-checked", on);
      row.querySelector("b").textContent = value;
    };
    say = () => {
      for (const b of themes.children) b.setAttribute("aria-checked", b.id === `theme-${root.dataset.theme}`);
      const latin = root.classList.contains("latin");
      set(system, theme === "system");
      set(words, !latin);
      list.disabled = latin; // without the Hindi there is one list
      list.querySelector("b").textContent = latin ? "the Hindi is off" : root.classList.contains("here") ? "at the open one" : "at every page";
    };
    const choose = (name) => {
      theme = name;
      keep("saarthi-theme", name);
      wear();
      say();
    };
    say();
    themes.onclick = (e) => {
      const b = e.target.closest("button");
      if (b) choose(b.id.slice("theme-".length));
    };
    system.onclick = () => choose(theme === "system" ? root.dataset.theme : "system");
    words.onclick = () => {
      keep("saarthi-latin", root.classList.toggle("latin") ? "yes" : "no");
      say();
    };
    list.onclick = () => {
      keep("saarthi-list", root.classList.toggle("here") ? "here" : "every");
      say();
    };
    pages.onclick = () => show(true);
    document.addEventListener("click", (e) => {
      if (e.target.closest("#nav :is(a, button)")) show(false);
    });
    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape") show(false);
    });
    // Whatever moves the open page's line: another page, another width, a scroll, the fonts.
    new MutationObserver(place).observe(root, { attributes: true, attributeFilter: ["class"] });
    new MutationObserver(place).observe($("app"), { attributes: true, subtree: true, attributeFilter: ["aria-current", "hidden"] });
    addEventListener("scroll", place, { passive: true });
    addEventListener("resize", place);
    document.fonts.ready.then(place);
  });
})();

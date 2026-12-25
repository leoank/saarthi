// How the page looks, kept in this browser: the theme, whether the Hindi words show, the lit leaf in the frame and, on a
// narrow window, the list of pages. It runs before the page is drawn, so that no other theme is seen first.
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
  dark.addEventListener("change", wear);

  // The leaf stands beside the open page while the list stands at the side, else above, at how far one has read.
  function place() {
    const frame = document.querySelector(".frame"), lit = document.getElementById("lit");
    const current = document.querySelector('#nav a[aria-current="page"]');
    const box = frame.getBoundingClientRect();
    root.style.setProperty("--head", `${document.querySelector("header.top").offsetHeight}px`);
    lit.toggleAttribute("hidden", !current || document.getElementById("app").hidden);
    if (!narrow.matches && current) {
      const line = current.querySelector("span").getBoundingClientRect();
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
    const menu = $("themes"), pages = $("pages"), hindi = $("hindi");
    const show = (on) => {
      menu.style.display = on ? "block" : "none";
      open($("theme"), on);
    };
    const say = () => {
      for (const b of menu.querySelectorAll('[id^="theme-"]')) {
        b.classList.toggle("theme-selected", b.id === `theme-${theme}`);
        b.setAttribute("aria-checked", b.id === `theme-${theme}`);
      }
      hindi.setAttribute("aria-checked", !root.classList.contains("latin"));
    };
    say();
    $("theme").onclick = () => show(menu.style.display !== "block");
    menu.onclick = (e) => {
      const b = e.target.closest("button");
      if (!b) return;
      if (b === hindi) keep("saarthi-latin", root.classList.toggle("latin") ? "yes" : "no");
      else {
        theme = b.id.slice("theme-".length);
        keep("saarthi-theme", theme);
        wear();
      }
      say();
      place();
    };
    pages.onclick = () => open(pages, root.classList.toggle("pages-open"));
    document.addEventListener("click", (e) => {
      if (!e.target.closest(".tools")) show(false);
      if (e.target.closest("#nav a")) open(pages, root.classList.toggle("pages-open", false));
    });
    document.addEventListener("keydown", (e) => {
      if (e.key !== "Escape") return;
      show(false);
      open(pages, root.classList.toggle("pages-open", false));
    });
    // Whatever moves the open page's line: another page, another width, a scroll, the fonts.
    new MutationObserver(place).observe($("app"), { attributes: true, subtree: true, attributeFilter: ["aria-current", "hidden"] });
    addEventListener("scroll", place, { passive: true });
    addEventListener("resize", place);
    document.fonts.ready.then(place);
  });
})();

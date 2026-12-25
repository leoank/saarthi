// The lit leaf: beside the open chapter while the chapters stand at the side; beside the sign that opens them when they are
// folded; on a narrow window in the upper border, a leaf at a time, at how far the page has been read. There is never more than
// one.
(function () {
  const root = document.documentElement;
  const frame = document.querySelector(".frame");
  const lit = document.getElementById("lit");
  const head = document.getElementById("mdbook-menu-bar");
  const chapters = document.querySelector(".sidebar-scrollbox");
  const narrow = window.matchMedia("(max-width: 759px)");

  function place() {
    root.style.setProperty("--head", `${head.offsetHeight}px`);
    const box = frame.getBoundingClientRect();
    const beside = !narrow.matches;
    const active = root.classList.contains("sidebar-visible") && chapters.querySelector("a.active");
    const length = box.width - 16;
    let middle;
    if (beside && !root.classList.contains("sidebar-visible")) {
      const sign = document.getElementById("mdbook-sidebar-toggle").getBoundingClientRect();
      middle = sign.top + sign.height / 2 - box.top;
      lit.removeAttribute("hidden");
    } else if (beside && active) {
      const line = active.getBoundingClientRect();
      const shown = chapters.getBoundingClientRect();
      middle = line.top + 14;
      lit.toggleAttribute("hidden", middle < shown.top || middle > shown.bottom);
      middle -= box.top;
    } else {
      const rest = root.scrollHeight - window.innerHeight;
      lit.toggleAttribute("hidden", beside);
      const count = 7 * Math.round(length / 72);
      const at = rest > 0 ? Math.round((window.scrollY / rest) * (count - 1)) : 0;
      middle = 8 + ((at + 0.5) * length) / count;
    }
    lit.style.translate = beside ? `-12px ${middle - 12}px` : `${middle - 12}px -12px`;
  }

  document.addEventListener("scroll", place, { passive: true, capture: true });
  window.addEventListener("resize", place);
  document.getElementById("mdbook-sidebar-toggle-anchor").addEventListener("change", place);
  document.addEventListener("click", (ev) => {
    const link = ev.target.closest(".chapter a:not(.chapter-fold-toggle)");
    if (!link) return;
    if (link.classList.contains("header-in-summary")) {
      // over a narrow page the chapters make way for the section
      const open = document.getElementById("mdbook-sidebar-toggle-anchor");
      if (narrow.matches && open.checked) open.click();
    } else if (link.classList.contains("active")) {
      // the open chapter's own title folds its sections away, where mdBook would load the page again
      ev.preventDefault();
      link.closest("li").classList.toggle("expanded");
    }
    place();
  });
  place();
  document.fonts.ready.then(place);

  // The Hindi words can be left out; the name stays.
  const hindi = document.getElementById("hindi");
  const say = () => hindi.setAttribute("aria-checked", !root.classList.contains("latin"));
  hindi.addEventListener("click", () => {
    const latin = root.classList.toggle("latin");
    try {
      localStorage.setItem("saarthi-latin", latin ? "yes" : "no");
    } catch {
      // the choice lasts as long as the page
    }
    say();
  });
  say();
})();

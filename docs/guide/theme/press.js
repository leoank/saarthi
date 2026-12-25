// The guide on paper, as it looks here. A browser prints a page's ground, a frame on each page and the space inside it in
// its own way, and WebKit not at all (EXP-20261225-3c7zmq), so the pages are made here: boxes of the paper's size, each with its
// ground, frame and number, filled with the chapter's blocks. `print.html` shows them, with a first page and contents;
// any other chapter becomes such pages while it is printed.
(function () {
  const root = document.documentElement;
  const main = document.querySelector("main");
  const book = document.getElementById("cover") !== null;
  const SIZES = { A4: ["210mm", "297mm"], Letter: ["215.9mm", "279.4mm"] };
  const paper = document.head.appendChild(document.createElement("style"));
  let size = /^(en-(US|CA|PH)|es-(MX|CO|CL|VE)|fr-CA)$/.test(navigator.language) ? "Letter" : "A4";
  try {
    if (localStorage.getItem("saarthi-paper") in SIZES) size = localStorage.getItem("saarthi-paper");
  } catch {
    // the browser keeps nothing
  }

  const make = (tag, name, ...children) => {
    const e = document.createElement(tag);
    if (name) e.className = name;
    e.append(...children);
    return e;
  };

  // The frame of one page as a drawing of its own, once for all pages. The page's frame is masks, which a PDF keeps as a
  // hundred kilobytes a page; these are four paths. Seven leaves at a time, as there.
  function frameOf(width, height) {
    const leaf = document.getElementById("lit").dataset.leaf.match(/[A-Z]|-?[\d.]+/g);
    let middle = 0; // of the leaf being drawn, along its border
    const colours = new Map();
    let ribs = "";
    const band = (x, y, length, down) => {
      const count = 7 * Math.round(length / 72), pitch = length / count;
      const point = (px, py) => (down ? [x - px * 9.4, y + middle + (py - 0.5) * 9.4] : [x + middle + (py - 0.5) * 9.4, y + px * 9.4]).map((v) => v.toFixed(1)).join(" ");
      for (let i = 0; i < count; i++) {
        middle = pitch * (i + 0.5);
        let d = "";
        for (let k = 0; k < leaf.length; ) {
          if (/[A-Z]/.test(leaf[k])) d += leaf[k++];
          else {
            d += `${point(Number(leaf[k]), Number(leaf[k + 1]))} `;
            k += 2;
          }
        }
        const role = `var(--theme-leaf-${(i % 7) + 1})`;
        colours.set(role, (colours.get(role) || "") + d);
        ribs += `M${point(0, 0.02)}L${point(0, 0.72)}`;
      }
    };
    band(8, 0, width - 16, false);
    band(8, height, width - 16, false);
    band(0, 8, height - 16, true);
    band(width, 8, height - 16, true);
    const tile = (x, y) => `<rect x="${x - 5.5}" y="${y - 5.5}" width="11" height="11" fill="var(--theme-ground)" stroke="var(--theme-rule-strong)"/><path fill="var(--theme-corner)" d="M${x} ${y - 3.2}l3.2 3.2l-3.2 3.2l-3.2 -3.2Z"/>`;
    const corners = [[0, 0], [width, 0], [0, height], [width, height]].map(([x, y]) => tile(x, y)).join("");
    const template = document.createElement("template");
    template.innerHTML = `<svg class="border" aria-hidden="true" width="${width}" height="${height}">${[...colours].map(([c, d]) => `<path fill="${c}" d="${d}"/>`).join("")}<path d="${ribs}" stroke="var(--theme-ground)" stroke-width=".75"/>${corners}</svg>`;
    return template.content.firstChild;
  }

  const HEADING = /^H[1-6]$/;
  // What is filled piece by piece; anything else goes whole to the next page, unless a page is too small for it.
  const OPENS = /^(UL|OL|DL|TABLE|TBODY|BLOCKQUOTE|DIV)$/;
  const BLOCK = "p, ul, ol, dl, pre, table, blockquote, div";

  function press(chapters, first) {
    const out = make("main", "sheets"); // the same styles hold as in a chapter
    out.id = "sheets";
    root.classList.add("press");
    main.after(out);
    let sheet, matter, path, name, chapter, frame;

    // A new page. A heading comes `along` with what it belongs to, and what was open goes on: the same list, or the same table
    // with its head again.
    function fresh(along = []) {
      sheet = make("section", "sheet");
      matter = make("div", "matter", ...along);
      if (chapter) matter.dataset.chapter = chapter;
      sheet.append(matter, make("footer", "", make("span", "", name), make("span", "", String(out.children.length + 1))));
      out.append(sheet);
      frame ||= frameOf(sheet.clientWidth - 48, sheet.clientHeight - 48);
      sheet.prepend(frame.cloneNode(true));
      for (const open of path) {
        const inside = open === path[0] ? matter : path[path.indexOf(open) - 1].now;
        const goesOn = !blank(open);
        open.now = open.from.cloneNode(false);
        if (goesOn) open.now.removeAttribute("id");
        if (goesOn && open.from.tagName === "LI") open.now.classList.add("goes-on");
        if (open.from.tagName === "OL") open.now.start = open.next;
        if (open.from.tagName === "TABLE" && open.from.tHead) open.now.append(open.from.tHead.cloneNode(true));
        inside.append(open.now);
      }
    }
    const top = () => (path.length ? path[path.length - 1].now : matter);
    const fits = () => matter.scrollHeight <= matter.clientHeight + 1;
    // Nothing stands in it here yet, but for a table's head and what is open in it.
    const blank = (open) => {
      const next = path[path.indexOf(open) + 1];
      return [...open.now.children].every((c) => c.tagName === "THEAD" || (next && c === next.now && blank(next)));
    };
    const begun = () => (path.length ? matter.children.length > 1 || !blank(path[0]) : matter.children.length > 0);
    const announces = (e) => HEADING.test(e.tagName) || (e.tagName === "P" && /:$/.test(e.textContent.trim()));

    function turn() {
      let last = matter.lastElementChild;
      if (path.length) {
        if (!blank(path[0])) return fresh();
        last = path[0].now.previousElementSibling;
        path[0].now.remove();
      }
      const along = [];
      while (last && last !== matter.firstElementChild && announces(last)) {
        along.unshift(last);
        last = last.previousElementSibling;
      }
      fresh(along);
    }

    function put(node) {
      if (node.nodeType !== Node.ELEMENT_NODE) return;
      top().append(node);
      if (fits()) return count(node);
      const room = matter.clientHeight;
      const height = node.offsetHeight;
      const used = node.getBoundingClientRect().top - matter.getBoundingClientRect().top;
      node.remove();
      if (OPENS.test(node.tagName) || (node.tagName === "LI" && height > room * 0.45 && node.querySelector(BLOCK))) {
        if (node.tagName === "LI") wrap(node);
        const children = [...node.childNodes].filter((c) => c.nodeName !== "THEAD");
        const now = node.cloneNode(false);
        if (node.tagName === "TABLE" && node.tHead) now.append(node.tHead.cloneNode(true));
        top().append(now);
        path.push({ from: node, now, next: node.start || 1 });
        for (const c of children) put(c);
        path.pop();
      } else if (node.tagName === "PRE" && height > room) {
        if (used > room * 0.7) turn();
        lines(node);
      } else {
        if (begun()) turn();
        top().append(node);
      }
      count(node);
    }
    function count(node) {
      const list = path[path.length - 1];
      if (list && node.tagName === "LI") list.next++;
    }
    // The words of an item that also holds blocks become a block, so that the item can be divided between them.
    function wrap(li) {
      let run = null;
      for (const c of [...li.childNodes]) {
        if (c.nodeType === Node.ELEMENT_NODE && c.matches(BLOCK)) run = null;
        else {
          if (!run) c.before((run = make("div", "")));
          run.append(c);
        }
      }
    }
    // Code longer than a page is divided between its lines.
    function lines(pre) {
      const rest = pre.textContent.replace(/\n$/, "").split("\n");
      while (rest.length) {
        const code = make("code", pre.querySelector("code").className);
        const part = make("pre", "", code);
        top().append(part);
        let [low, high] = [1, rest.length];
        while (low < high) {
          const middle = Math.ceil((low + high) / 2);
          code.textContent = rest.slice(0, middle).join("\n");
          if (fits()) low = middle;
          else high = middle - 1;
        }
        code.textContent = rest.splice(0, low).join("\n");
        if (rest.length) fresh();
      }
    }

    path = [];
    if (first) first(out, (title) => ((name = title), fresh()), put, () => sheet);
    for (const one of chapters) {
      path = [];
      ({ name, path: chapter } = one);
      fresh();
      for (const node of one.nodes) put(node);
    }
    return out;
  }

  // Where a link leads can be read without a click: the page in this book, or the address.
  function sayLinks(nodes) {
    for (const node of nodes) {
      if (node.nodeType !== Node.ELEMENT_NODE) continue;
      for (const pre of node.querySelectorAll(".buttons")) pre.remove();
      for (const a of node.querySelectorAll("a[href]:not(.header)")) {
        const href = a.getAttribute("href");
        if (href.startsWith("#") && book) a.append(make("span", "at", " (p. 000)")); // the room for it
        else if (/^https?:/.test(href) && !href.includes(a.textContent.trim())) a.append(make("span", "to", ` ${href.replace(/^https?:\/\//, "").replace(/\/$/, "")}`));
      }
    }
  }
  function sayPages(out) {
    const pages = new Map();
    [...out.children].forEach((sheet, i) => {
      for (const e of sheet.querySelectorAll("[id]")) if (!pages.has(e.id)) pages.set(e.id, i + 1);
    });
    for (const at of out.querySelectorAll(".at")) {
      const page = pages.get(decodeURIComponent(at.closest("a").getAttribute("href").slice(1)));
      if (page) at.textContent = at.textContent.replace("000", page);
      else at.remove();
    }
  }

  // ---- the whole book

  function chaptersOf(source) {
    const chapters = [{ name: "", nodes: [] }];
    for (const node of [...source.childNodes]) {
      if (node.nodeType === Node.ELEMENT_NODE && /page-break-before/.test(node.getAttribute("style") || "")) chapters.push({ name: "", nodes: [] });
      else chapters[chapters.length - 1].nodes.push(node);
    }
    for (const c of chapters) {
      c.title = c.nodes.find((n) => n.nodeName === "H1");
      c.name = c.title ? c.title.textContent : "";
    }
    return chapters.filter((c) => c.title);
  }

  // The contents, from the list of chapters: its parts, and each title with its page.
  function contents(chapters) {
    const list = document.createElement("ul");
    list.className = "contents";
    const items = [...document.querySelectorAll("#mdbook-sidebar .chapter li")].filter((li) => li.matches(".part-title, .chapter-item"));
    let i = 0;
    for (const li of items) {
      if (li.matches(".part-title")) {
        list.append(make("li", "part", li.textContent));
        continue;
      }
      const link = li.querySelector(":scope > .chapter-link-wrapper > a[href]");
      const chapter = link && chapters[i++];
      if (!chapter) continue;
      chapter.path = link.getAttribute("href").replace(/^.*?((design\/decisions|using|setup|reference|building)\/[^/]*|[^/]*)\.html$/, "$1.md");
      const a = make("a", "", make("span", "", link.textContent), make("span", "at", "000"));
      a.href = `#${chapter.title.id}`;
      list.append(make("li", li.parentElement.closest("li") ? "under" : "", a));
    }
    return list;
  }

  let original;
  function pressBook() {
    document.getElementById("sheets")?.remove();
    paper.textContent = `@page { size: ${SIZES[size].join(" ")}; margin: 0 } :root { --paper-width: ${SIZES[size][0]}; --paper-height: ${SIZES[size][1]} }`;
    original ||= main.cloneNode(true);
    const source = original.cloneNode(true);
    const chapters = chaptersOf(source);
    sayLinks(chapters.flatMap((c) => c.nodes));
    const out = press(chapters, (_, page, put, sheet) => {
      page("");
      sheet().classList.add("cover");
      sheet().querySelector(".matter").append(document.getElementById("cover").content.cloneNode(true));
      page("Contents");
      const title = make("h1", "", make("span", "header", "Contents"));
      put(title);
      put(contents(chapters));
    });
    sayPages(out);
    for (const b of document.querySelectorAll("[data-paper]")) b.setAttribute("aria-pressed", String(b.dataset.paper === size));
  }

  if (book) {
    document.fonts.ready.then(pressBook);
    for (const b of document.querySelectorAll("[data-paper]")) {
      b.onclick = () => {
        size = b.dataset.paper;
        try {
          localStorage.setItem("saarthi-paper", size);
        } catch {
          // the choice lasts as long as the page
        }
        pressBook();
      };
    }
    document.getElementById("print").onclick = () => window.print();
    return;
  }

  // ---- one chapter, while it is printed

  window.addEventListener("beforeprint", () => {
    paper.textContent = `@page { size: ${SIZES[size].join(" ")}; margin: 0 } :root { --paper-width: ${SIZES[size][0]}; --paper-height: ${SIZES[size][1]} }`;
    const copy = main.cloneNode(true);
    const nodes = [...copy.childNodes];
    sayLinks(nodes);
    root.classList.add("press");
    press([{ name: copy.querySelector("h1")?.textContent || "", path: main.dataset.chapter, nodes }]);
  });
  window.addEventListener("afterprint", () => {
    document.getElementById("sheets")?.remove();
    root.classList.remove("press");
    paper.textContent = "";
  });
})();

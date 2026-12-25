// Proposed, after crates/hub/src/admin/app.js: the page's own code goes on drawing, and this draws over it what the second
// round proposes. HUB2 has the view, the answers worn (side, btn), what is open, and GIVEN each name's badge.
"use strict";

{
  const root = document.documentElement;
  const svgUse = (id, size, cls = "", label = "") => {
    const small = size < 28 ? "-s" : "";
    return draw("svg", { class: `badge ${cls}`, width: size, height: size, viewBox: "0 0 64 64", ...(label ? { role: "img", "aria-label": label } : { "aria-hidden": "true" }) }, draw("use", { href: `#${id}${small}` }));
  };
  const badge = (kind, name, size = 40, off = false) => {
    const [figure, stone, face] = GIVEN[kind][name] || [];
    if (!figure) return el("span");
    const id = `b-${kind}-${figure}${face && size >= 28 ? "-" + face : ""}`;
    const s = svgUse(id, size, `stone-${stone}${off ? " off" : ""}`);
    if (kind === "machine" && size >= 40) s.append(...STROKES_OF[name].map((k, i) => draw("use", { href: `#stroke-${k}`, x: 9 + i * 9.5, y: 7, width: 6, height: 8 })));
    return s;
  };
  seal = (name, off, size = 40) => badge("machine", name, size, off);

  // A button: `what` is main, less, row or end; `state` one of on, down, focus, works, not, sure.
  const btn = (text, what = "less", state = "", hint = "") => {
    const b = el("button", { type: "button", class: `btn ${what} ${state === "not" ? "" : state}`, disabled: state === "not" });
    if (state === "works") b.append(el("i", { class: "turn" }));
    if (root.dataset.btn === "prompt") b.append(el("i", { class: "sign" }));
    b.append(text);
    if (root.dataset.btn === "prompt" && what === "main") b.append(el("i", { class: "cursor" }), el("small", {}, hint));
    return b;
  };
  window.btn = btn;

  // ---- the list, with the mark over it and who is here at its foot
  const nav = $("nav");
  for (const a of [...nav.querySelectorAll("a")]) {
    if (a.dataset.view === "account") {
      a.remove();
      continue;
    }
    const span = a.querySelector("span");
    span.className = "la";
    span.before(el("span", { class: "hi", "aria-hidden": "true" }, a.dataset.word));
  }
  const mark = el("div", { class: "mark" });
  mark.append(...document.querySelector(".mark").cloneNode(true).childNodes);
  nav.prepend(mark);
  const settings = el("a", { href: "#/account", "data-view": "account", class: "plain" }, el("span", { class: "la" }, "settings"));
  nav.append(
    el("div", { class: "you" },
      el("div", { class: "who" }, badge("person", "maya", 40), el("b", {}, "maya"), el("span", {}, "admin")),
      el("div", { class: "two-words" }, settings, el("button", { type: "button", class: "out" }, "sign out"))));

  // ---- a narrow window's line
  const here = el("button", { type: "button", class: "here", "aria-label": "pages" });
  document.body.append(here);
  here.onclick = () => root.classList.add("pages-open");

  // ---- the page's one act
  const acts = {
    "onboard-open": ["onboard a person", "a name and a role", "dlg-onboard"],
    "client-open": ["add a client", "a name, and whose it is", "dlg-token"],
    "node-open": ["add a machine", "a name, and whose it is", "dlg-token"],
    "claude-open": ["add an account", "a name and a token", "dlg-claude"],
    "policy-new": ["write a policy", "in Cedar", ""],
  };
  for (const [id, [text, hint]] of Object.entries(acts)) {
    const old = $(id), b = btn(text, "main", "", hint);
    b.onclick = old.onclick;
    b.id = id;
    if (root.dataset.btn === "prompt") {
      const section = old.closest("section");
      old.remove();
      (section.querySelector(":scope > .lead") || section.querySelector(".head")).after(b);
    } else old.replaceWith(b);
  }
  for (const d of document.querySelectorAll("dialog")) {
    for (const old of [...d.querySelectorAll(".actions-row button")]) {
      const main = old.classList.contains("primary");
      const b = btn(old.textContent, root.dataset.btn === "prompt" ? (main ? "less" : "row") : main ? "main" : "less");
      if (old.id) b.id = old.id;
      b.onclick = () => d.close();
      b.type = "button";
      old.replaceWith(b);
    }
  }

  // ---- people: a row opens, as a client's does
  const openRows = new Set(HUB2.open || []);
  const opener = (id, name) => el("button", { type: "button", class: "more", "aria-expanded": String(openRows.has(id)), "aria-label": `more about ${name}` });
  const toggles = (tr, rest, id, more) => {
    tr.onclick = (e) => {
      if (e.target.closest(".btn")) return;
      if (!openRows.delete(id)) openRows.add(id);
      rest.hidden = !openRows.has(id);
      more.setAttribute("aria-expanded", String(!rest.hidden));
    };
  };
  const asking = new Set(HUB2.asks || []);
  // What ends something stands apart, and asks in its own place.
  const ends = (id, less, word, question, keep) => {
    const row = el("div", { class: "actions" });
    const show = () => {
      const no = btn(keep, "less"), yes = btn(word, "end", "sure");
      const go = btn(word, "end");
      go.onclick = () => (asking.add(id), show());
      no.onclick = yes.onclick = () => (asking.delete(id), show());
      go.classList.add("apart");
      no.classList.add("apart");
      row.replaceChildren(...(asking.has(id) ? [el("span", { class: "asks" }, question), no, yes] : [...less.map((t) => btn(t, "less")), go]));
    };
    show();
    return row;
  };
  const fact = (label, ...value) => el("div", {}, el("dt", {}, label), el("dd", {}, ...value));

  people = () => {
    const now = seen.now_ms;
    const counts = new Map(seen.people.map((p) => [p.person, p]));
    const table = $("people-rows").closest("table");
    table.className = "people callers";
    table.querySelector("thead tr").replaceChildren(...["", "name", "last sign-in", "clients", "machines", "", ""].map((t, i) => el("th", { class: i === 3 || i === 4 ? "num opt" : i === 5 ? "opt" : "" }, t)));
    const rows = [];
    for (const p of all.people) {
      if (p.offboarded_ms && !$("people-gone").checked) continue;
      const c = counts.get(p.name), id = `person ${p.name}`, more = opener(id, p.name);
      const tr = el("tr", { class: p.offboarded_ms ? "gone" : "" },
        td({ class: "of-badge" }, badge("person", p.name, 40, !!p.offboarded_ms)),
        nameCell(p.name, p.owner ? "owner, you" : p.role),
        c ? timeCell(c.last_signin_ms, now) : td({}, `left ${ago(p.offboarded_ms, now)}`),
        td({ class: "num opt" }, c ? String(c.clients) : "–"),
        td({ class: "num opt" }, c ? String(c.nodes) : "–"),
        td({ class: "num opt" }, p.offboarded_ms ? "" : btn("new link", "row")),
        td({ class: "num" }, more));
      const held = c ? [c.clients && plural(c.clients, "client"), c.nodes && plural(c.nodes, "machine")].filter(Boolean).join(" and ") : "";
      const rest = el("tr", { class: "rest", hidden: !openRows.has(id) }, td({ colspan: 7 },
        el("dl", {}, fact("role", p.owner ? "owner" : p.role), fact("holds", held), fact("passkeys", String(c ? c.passkeys : 0)), fact("since", p.owner ? "the start" : new Date(p.created_ms).toLocaleDateString())),
        p.owner ? el("div", { class: "actions" }, btn("offboard", "end", "not"), el("span", { class: "dim" }, "the owner cannot be offboarded")) : ends(id, [], "offboard", `Offboard ${p.name}? What they hold stops now: ${held}.`, "keep them")));
      toggles(tr, rest, id, more);
      rows.push(tr, rest);
    }
    fill("people-rows", rows, "people-empty", "No one matches.");
  };

  const callers0 = callers;
  callers = (kind) => {
    for (const o of openRows) if (!/^person/.test(o)) opened.add(o);
    const head = document.querySelector(`[data-view="${kind}s"] thead tr`);
    if (kind === "client" && !head.querySelector(".of-badge")) head.prepend(el("th", { class: "of-badge" }));
    callers0(kind);
    for (const tr of $(`${kind}s-rows`).querySelectorAll("tr:not(.rest)")) {
      const name = tr.querySelector(".name").textContent, row = rowsOf(kind).find((r) => r.name === name);
      if (kind === "client") tr.prepend(td({ class: "of-badge" }, badge("client", name, 40)));
      if (!row) continue;
      const sub = tr.querySelector(".sub");
      if (kind === "client" && sub) sub.replaceChildren(el("span", { class: "with" }, badge("person", row.person, 20), row.person));
      const rest = tr.nextElementSibling, id = `${kind} ${name}`;
      const holder = rest.querySelector("dd");
      holder.replaceChildren(el("span", { class: "with" }, badge("person", row.person, 20), row.person));
      if (kind === "client" && row.act) rest.querySelector("dl").children[0].replaceWith(fact("is", { phone: "a phone", terminal: "a terminal", web: "a web page", app: "an app" }[GIVEN.client[name][0]]));
      const less = row.token && row.token.bootstrap ? [] : ["rotate the token"];
      rest.querySelector(".actions").replaceWith(ends(id, less, "revoke", `Revoke ${name}? ${row.act && row.act.open ? `What it has open closes: ${plural(row.act.open, "stream")}.` : "Its token stops working now."}`, "keep it"));
    }
  };

  const claude0 = claude;
  claude = () => {
    claude0();
    const head = document.querySelector('[data-view="claude"] thead tr');
    head.closest("table").classList.add("people", "callers");
    if (!head.querySelector(".of-badge")) head.prepend(el("th", { class: "of-badge" }));
    for (const tr of [...$("claude-rows").children]) {
      const name = tr.querySelector(".name").textContent, gone = tr.classList.contains("gone"), id = `account ${name}`;
      tr.prepend(td({ class: "of-badge" }, badge("account", name, 40, gone)));
      const who = tr.children[2], person = who.textContent;
      who.replaceChildren(el("span", { class: "with" }, badge("person", person, 20, gone), person));
      tr.children[1].className = "one";
      if (gone) continue;
      const more = opener(id, name);
      tr.lastChild.replaceChildren(more);
      const rest = el("tr", { class: "rest", hidden: !openRows.has(id) }, td({ colspan: 6 }, ends(id, [], "revoke", `Revoke ${name}? Sessions that run under it stop at their next request.`, "keep it")));
      tr.after(rest);
      toggles(tr, rest, id, more);
    }
  };

  const overview0 = overview;
  overview = () => {
    overview0();
    for (const li of $("o-clients").children) li.prepend(badge("client", li.querySelector("strong").textContent, 40));
    refusals.slice(0, 5).forEach((r, i) => {
      const li = $("o-refusals").children[i], who = /"(.*)"/.exec(r.principal)[1], on = /"([^"/]*)/.exec(r.resource)[1];
      const text = li.children[1];
      text.replaceChildren(el("span", { class: "with" }, badge("client", who, 20), who, el("span", { class: "dim" }, "on"), badge("machine", on, 20), on));
    });
  };

  // ---- settings: how it looks, and what signs one in
  const page = document.querySelector('main [data-view="account"]');
  const keys = page.querySelector("table");
  const settingsPage = () => {
    const now = root.dataset.theme, hindi = !root.classList.contains("latin");
    const look = (name, word) => {
      const b = el("button", { type: "button", class: "look", role: "radio", "aria-checked": String(name === now) });
      b.innerHTML = LOOKS[name];
      b.append(word, el("i"));
      b.onclick = () => ((root.dataset.theme = name), settingsPage());
      return b;
    };
    const line = (text, hint, on, f) => {
      const b = el("button", { type: "button", class: "setting", role: "switch", "aria-checked": String(on) }, text, el("span", {}, hint), el("b", {}, on ? "on" : "off"));
      b.onclick = f;
      return b;
    };
    const wordHead = (word, text, level = "h2") => el("div", { class: "head", ...(word ? { "data-word": word } : {}) }, el(level, {}, text));
    page.replaceChildren(
      wordHead("", "settings", "h1"),
      el("div", { class: "me" }, badge("person", "maya", 80), el("b", {}, "maya"), el("span"), el("span", { class: "dim" }, "owner of this hub, an admin. A sign-in lasts 12 hours."), el("span")),
      el("div", { class: "group" }, wordHead("रूप", "look"),
        el("div", { class: "looks", role: "radiogroup", "aria-label": "theme" }, ...["dusk", "soot", "lac", "day"].map((n) => look(n, n))),
        line("day and night as the system has them", "dusk by night", false, () => {}),
        line("Hindi beside the English", "a page's name in both", hindi, () => (root.classList.toggle("latin"), settingsPage()))),
      el("div", { class: "group" }, wordHead("मुद्रा", "passkeys"),
        keys,
        el("p", { class: "hint" }, "They sign you in to this hub. For another device an admin makes you a new link, under people. Your last passkey cannot be removed.")));
  };

  const passkeys0 = passkeys;
  passkeys = () => {
    passkeys0();
    for (const [i, tr] of [...$("passkeys").children].entries()) {
      const id = `passkey ${i}`, more = opener(id, "this passkey");
      tr.lastChild.replaceChildren(more);
      const rest = el("tr", { class: "rest", hidden: !openRows.has(id) }, td({ colspan: 3 }, ends(id, [], "remove", "Remove this passkey? It no longer signs in to this hub.", "keep it")));
      tr.after(rest);
      toggles(tr, rest, id, more);
    }
  };

  const route0 = route;
  route = () => {
    route0();
    const v = HUB2.shown;
    const a = nav.querySelector(`a[data-view="${v}"]`);
    here.replaceChildren(a.querySelector(".la").textContent, el("b", {}, (a.querySelector("b") || {}).textContent || ""), el("i"));
  };
  if (HUB2.gone) $("people-gone").checked = true;
  const render0 = render;
  render = () => {
    render0();
    settingsPage();
    if (HUB2.pages) root.classList.add("pages-open");
    if (HUB2.focus) document.querySelector(HUB2.focus).classList.add("focus");
    if (HUB2.dialog) $(HUB2.dialog).showModal();
    document.body.dataset.ready = "yes";
  };
}

// ---- sheets, for the gallery: the states of a button, the sets of badges, a sheet of the app
{
  const states = [["at rest", ""], ["pointed at", "on"], ["pressed", "down"], ["by the keyboard", "focus"], ["working", "works"], ["not allowed", "not"]];
  const symbols = (kind, names, size, stones) =>
    el("div", { class: "set" }, ...names.map((n, i) =>
      draw("svg", { class: `badge stone-${stones[i % stones.length]}`, width: size, height: size, viewBox: "0 0 64 64", "aria-hidden": "true" }, draw("use", { href: `#b-${kind}-${n}` }))));
  const SHEETS = {
    states: () => {
      const row = (label, text, what, during, extra = "") =>
        el("tr", {}, td({}, label), ...states.map(([, s]) => td({}, extra && s === "not" ? "" : btn(s === "works" ? during : text, `${what} ${extra}`, s))));
      return [
        el("table", { class: "states" },
          el("thead", {}, el("tr", {}, el("th", {}), ...states.map(([t]) => el("th", {}, t)))),
          el("tbody", {},
            row("the page's one act", "add a client", "main", "adding"),
            row("another act", "rotate the token", "less", "rotating"),
            row("an act in a row", "new link", "row", "making"),
            row("it cannot be undone", "revoke", "end", "revoking"),
            row("asked, and sure", "revoke", "end", "revoking", "sure"))),
        el("div", { class: "beside" },
          el("div", {}, el("p", { class: "dim" }, "a button"), btn("add a client", "less")),
          el("div", {}, el("p", { class: "dim" }, "a link leads"), el("a", { class: "link", href: "#" }, "all clients")),
          el("div", {}, el("p", { class: "dim" }, "your place has the leaf"), el("b", { class: "place" }, "clients")),
          el("div", {}, el("p", { class: "dim" }, "a filter is a field or a tick"), el("label", { class: "toggle" }, el("input", { type: "checkbox", checked: true }), "show revoked")),
          el("div", {}, el("p", { class: "dim" }, "in the guide"), el("span", { class: "guide" }, el("code", {}, "saarthi pair"), btn("copy", "row")))),
      ];
    },
    badges: () => {
      const group = (name, kind, names, stones) => el("div", { class: "group-of" }, el("p", {}, name),
        ...(names.length ? [symbols(kind, names, 80, stones), symbols(kind, names, 40, stones), symbols(kind, names.map((n) => n.replace(/^(phone|terminal|web|app)-.*/, "$1") + "-s"), 20, stones)] : []));
      return SETS.map(([name, kind, names, stones]) => group(name, kind, names, stones));
    },
    kinds: () => {
      const line = (cls) => el("div", { class: `set tight ${cls}` }, ...KINDS.map(([kind, name, stone]) =>
        draw("svg", { class: `badge stone-${stone}`, width: 20, height: 20, viewBox: "0 0 64 64" }, draw("use", { href: `#b-${kind}-${name}-s` }))));
      return [line(""), line("grey"), line("grey blur")];
    },
    app: () => {
      const wide = HUB2.btn === "prompt";
      const fact = (a, b) => el("div", { class: "opt-line" }, el("span", {}, a), el("b", {}, b));
      return [el("div", { class: "phone" },
        el("div", { class: "in" },
          el("p", { class: "ttl" }, "Retry failed uploads"), el("p", { class: "dim" }, "parcel:retry-queue on heron"),
          fact("model", "opus-5.6"), fact("effort", "high"), fact("permission", "accept edits"),
          el("div", { class: "acts" }, btn("fork", "less"), btn("interrupt", "less"), btn("end it", "end")),
          el("div", { class: "head" }, el("h2", {}, "end this session?")),
          el("p", { class: "dim" }, "Its last turn has not finished. What it wrote stays."),
          el("div", { class: "acts" }, btn("keep it", "less"), btn("end it", "end", "sure")),
          el("div", { class: "head" }, el("h2", {}, "hubs"), wide ? el("span", {}, "2") : btn("add a hub", "main")),
          ...(wide ? [btn("add a hub", "main", "", "or paste a link")] : []),
          fact("home", "connected"), fact("workshop", "10.0.0.4:7700")))];
    },
  };
  if (HUB2.sheet) {
    const frame = HUB2.sheet === "app" ? [document.querySelector(".frame")] : [];
    document.body.replaceChildren(...frame, ...SHEETS[HUB2.sheet](), ...document.querySelectorAll("svg.sprite"));
    document.body.className = `sheet of-${HUB2.sheet}`;
  }
}
document.addEventListener("click", (e) => {
  const a = e.target.closest('a[href^="#"]');
  if (!a) return;
  e.preventDefault();
  if (HUB2.sheet || !a.getAttribute("href").startsWith("#/")) return;
  HUB2.view = a.getAttribute("href").slice(2) || "overview";
  document.documentElement.classList.remove("pages-open");
  route();
});

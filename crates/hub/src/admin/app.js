// The hub's admin page (ADR-0082): enrolment from a one-time link, sign-in with a passkey,
// and, signed in, one view per part of the hub the person may see, chosen from the side
// navigation by the address's hash (#/people, #/nodes, …). WebAuthn's binary fields travel
// as base64url.
"use strict";

const $ = (id) => document.getElementById(id);
const b64 = (buf) => btoa(String.fromCharCode(...new Uint8Array(buf))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
const bytes = (s) => Uint8Array.from(atob(s.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));
const when = (ms) => (ms ? new Date(ms).toLocaleString() : "never");
const DAY = 86400000;
// "3 min ago", with the full time on hover where it is shown.
function ago(ms, now = Date.now()) {
  if (!ms) return "never";
  const s = Math.max(0, Math.round((now - ms) / 1000));
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  if (s < 86400 * 30) return `${Math.floor(s / 86400)} d ago`;
  return new Date(ms).toLocaleDateString();
}
const plural = (n, one, many = one + "s") => `${n} ${n === 1 ? one : many}`;

async function call(method, path, body) {
  const r = await fetch(path, {
    method,
    headers: body === undefined ? {} : { "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const v = await r.json().catch(() => ({}));
  if (!r.ok) throw Object.assign(new Error(v.error || r.statusText), { status: r.status });
  return v;
}

// ---- Building elements ----

function el(tag, attrs = {}, ...children) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === undefined || v === null || v === false) continue;
    if (k === "class") e.className = v;
    else if (k === "text") e.textContent = v;
    else if (k.startsWith("on")) e[k] = v;
    else e.setAttribute(k, v === true ? "" : v);
  }
  e.append(...children.filter((c) => c !== null && c !== undefined && c !== false));
  return e;
}
const td = (attrs, ...children) => el("td", attrs, ...children);
const said = (text, kind = "", title) => el("span", { class: kind, title }, text);
function nameCell(name, sub, title) {
  return td({}, el("span", { class: "name", title }, name), sub ? el("span", { class: "sub" }, sub) : null);
}
function timeCell(ms, now, extra = {}) {
  return td({ title: ms ? when(ms) : undefined, ...extra }, ago(ms, now));
}
// A button: `during` is its word while `f` works. Its form is its class: a ground of its own in a table, the prompt's
// chevron everywhere else (docs/design/README.md, *Buttons*).
function button(text, during, f, cls = "") {
  const b = el("button", { type: "button", class: `btn ${cls}` }, text);
  b.onclick = (e) => {
    e.stopPropagation(); // the row under it opens by a click
    return busy(b, during, f);
  };
  return b;
}
// Runs `f` with the wheel turning in the button and a second press going nowhere.
async function busy(b, during, f) {
  if (b.getAttribute("aria-busy")) return;
  const was = [...b.childNodes];
  b.setAttribute("aria-busy", "true");
  b.replaceChildren(during);
  try {
    return await act(f);
  } finally {
    b.removeAttribute("aria-busy");
    b.replaceChildren(...was);
  }
}

// Asks in the place of what was pressed, before something that cannot be undone: `row` holds the question and two answers
// until one is given. What `f` throws is said, and the question stays.
function askHere(row, question, yes, during, no, f, end = "end") {
  const covered = [...row.children].filter((c) => !c.hidden);
  const back = () => {
    glide(row, () => {
      box.remove();
      for (const c of covered) c.hidden = false;
    });
    covered.find((c) => c.matches("button"))?.focus({ preventScroll: true });
  };
  const keep = button(no, no, back, "prompt");
  const box = el("div", { class: "asks", role: "group", "aria-label": question }, el("span", {}, question), keep,
    button(yes, during, async () => {
      await f();
      if (box.isConnected) back();
    }, `prompt sure ${end}`));
  box.onkeydown = (e) => {
    if (e.key === "Escape") back();
  };
  glide(row, () => {
    for (const c of covered) c.hidden = true;
    row.append(box);
  });
  keep.focus({ preventScroll: true });
}

// ---- Movement ----

// What changes its height does it in one movement, and what lies below goes with it; nothing above moves. The height itself is
// drawn at each step, so two that move at once add up, one that is turned round goes on from where it is, and the last step is
// the page as it stands. For somebody who asked for less motion there are no steps.
const STEP = { duration: 200, easing: "cubic-bezier(0.2, 0, 0, 1)" };
const still = matchMedia("(prefers-reduced-motion: reduce)");
const view = document.querySelector("main.view");
const moving = new Map(); // what moves: its animation
let pin = null; // the row that was pressed, and where on the screen it stays

// From the height `box` has to the one it has after `change`, or to `to`; `done` comes with the last step.
function glide(box, change, to, done) {
  const from = box.getBoundingClientRect().height;
  moving.get(box)?.cancel();
  if (change) change();
  const end = to ?? box.getBoundingClientRect().height;
  if (end < from) keepRoom();
  const finish = () => {
    moving.delete(box);
    box.classList.remove("moving");
    if (done) done();
    settled();
  };
  if (still.matches || !box.isConnected) return finish();
  box.classList.add("moving");
  const steps = box.animate({ height: [`${from}px`, `${end}px`] }, { ...STEP, fill: "forwards" });
  moving.set(box, steps);
  steps.onfinish = () => {
    finish(); // first what it leads to, then the height it was held at goes
    steps.cancel();
  };
  if (moving.size === 1) follow();
}

// While something moves, the row that was pressed stays where it was on the screen, also when one above it is still closing.
function follow() {
  if (!moving.size) return;
  document.documentElement.classList.add("gliding"); // the browser's own keeping of the place would add to this
  if (pin && pin.row.isConnected) {
    const by = pin.row.getBoundingClientRect().top - pin.top;
    if (Math.abs(by) >= 1) scrollBy({ top: by, behavior: "instant" });
  }
  requestAnimationFrame(follow);
}
function settled() {
  if (moving.size) return;
  pin = null;
  document.documentElement.classList.remove("gliding");
  leaveRoom();
}
for (const by of ["wheel", "touchmove"]) addEventListener(by, () => (pin = null), { passive: true }); // the reader's own scroll

// A page that gets shorter than what is scrolled would pull everything down: it keeps the room until one scrolls up from it.
function keepRoom() {
  view.style.minHeight = `${view.getBoundingClientRect().height}px`;
}
function leaveRoom() {
  if (!view.style.minHeight || moving.size) return;
  const section = view.querySelector(":scope > section:not([hidden])");
  const top = view.getBoundingClientRect().top;
  const own = (section ? section.getBoundingClientRect().bottom - top : 0) + parseFloat(getComputedStyle(view).paddingBottom);
  const seen = innerHeight - top;
  view.style.minHeight = seen > own + 0.5 ? `${seen}px` : "";
}
addEventListener("scroll", leaveRoom, { passive: true });

// The page drawn anew: what stands elsewhere after it goes there from where it was.
function drawAnew() {
  const things = () => [...view.querySelectorAll("section:not([hidden]) > :not(table), section:not([hidden]) tr[data-id]")].map((e) => [e.dataset.id || e, e]);
  if (shown === null || still.matches) return render();
  const before = new Map(things().map(([key, e]) => [key, e.getBoundingClientRect().top]));
  for (const steps of moving.values()) steps.cancel();
  moving.clear();
  keepRoom();
  render();
  for (const [key, e] of things()) {
    const by = before.get(key) - e.getBoundingClientRect().top;
    if (Math.abs(by) > 0.5) e.animate({ transform: [`translateY(${by}px)`, "none"] }, STEP);
  }
  settled();
}
function fill(tbody, rows, empty, emptyText) {
  $(tbody).replaceChildren(...rows);
  $(empty).textContent = emptyText;
  $(empty).hidden = rows.length > 0;
}
const matches = (q, ...fields) => !q || fields.some((f) => (f || "").toLowerCase().includes(q));

// ---- Messages ----

function toast(text, bad = false) {
  if ($("app").hidden) {
    $("gate-message").textContent = text;
    $("gate-message").hidden = !text;
    return;
  }
  if (!text) return;
  // Over a modal dialog a toast would sit behind it: the dialog says it instead.
  const d = document.querySelector("dialog[open]");
  if (d && bad) {
    let p = d.querySelector(".dialog-error");
    if (!p) {
      p = el("p", { class: "dialog-error wrong", role: "alert" });
      d.querySelector(".actions-row").before(p);
    }
    p.textContent = text;
    return;
  }
  const t = el("div", { class: "toast", role: bad ? "alert" : "status" }, el("span", { class: bad ? "wrong" : "" }, text));
  const box = el("div", { class: "fold" }, t);
  const close = () => glide(box, null, 0, () => box.remove());
  t.append(el("button", { type: "button", class: "btn prompt row", onclick: close }, "dismiss"));
  $("toasts").append(box);
  box.style.height = "0px";
  glide(box, () => (box.style.height = ""));
  setTimeout(close, bad ? 9000 : 4000);
}

async function act(f) {
  if (!$("gate").hidden) $("gate-message").hidden = true;
  try {
    await f();
  } catch (e) {
    // The browser's own dialog was dismissed or timed out.
    toast(e.name === "NotAllowedError" ? "The passkey request was cancelled." : e.message, true);
  }
}

// ---- Dialogs ----

function wireDialogs() {
  for (const d of document.querySelectorAll("dialog")) {
    for (const c of d.querySelectorAll("[data-close]")) c.onclick = () => d.close();
    // A click on the backdrop closes it, as Escape does.
    d.addEventListener("click", (e) => {
      if (e.target === d) d.close();
    });
  }
}

function open(id) {
  const d = $(id);
  d.querySelector(".dialog-error")?.remove();
  d.querySelector("form")?.reset();
  d.showModal();
  d.querySelector("input:not([type=hidden]):not([type=radio]), select")?.focus();
  return d;
}

// A form in a dialog: its data to `f`, the dialog closed once `f` succeeds.
function dialogForm(id, f) {
  const d = $(id);
  const form = d.querySelector("form");
  form.onsubmit = (e) => {
    e.preventDefault();
    const data = Object.fromEntries(new FormData(form));
    busy(form.querySelector(".does"), "a moment", async () => {
      await f(data);
      d.close();
    });
  };
}

// A secret shown once: a new token, or an enrolment link.
function showOnce(title, what, value, hint) {
  $("secret-title").textContent = title;
  $("secret-what").textContent = what;
  $("secret-value").textContent = value;
  $("secret-hint").textContent = hint;
  $("dlg-secret").showModal();
  $("secret-copy").focus();
}

// ---- Passkeys ----

async function register(code) {
  const { ceremony, options } = await call("POST", "/api/enrol/start", { code });
  const pk = options.publicKey;
  pk.challenge = bytes(pk.challenge);
  pk.user.id = bytes(pk.user.id);
  (pk.excludeCredentials || []).forEach((c) => (c.id = bytes(c.id)));
  const c = await navigator.credentials.create({ publicKey: pk });
  await call("POST", "/api/enrol/finish", {
    ceremony,
    credential: {
      id: c.id, rawId: b64(c.rawId), type: c.type,
      response: {
        clientDataJSON: b64(c.response.clientDataJSON),
        attestationObject: b64(c.response.attestationObject),
        transports: c.response.getTransports ? c.response.getTransports() : undefined,
      },
      extensions: c.getClientExtensionResults(),
    },
  });
}

async function signIn() {
  const { ceremony, options } = await call("POST", "/api/signin/start", {});
  const pk = options.publicKey;
  pk.challenge = bytes(pk.challenge);
  (pk.allowCredentials || []).forEach((c) => (c.id = bytes(c.id)));
  const c = await navigator.credentials.get({ publicKey: pk });
  await call("POST", "/api/signin/finish", {
    ceremony,
    credential: {
      id: c.id, rawId: b64(c.rawId), type: c.type,
      response: {
        clientDataJSON: b64(c.response.clientDataJSON),
        authenticatorData: b64(c.response.authenticatorData),
        signature: b64(c.response.signature),
        userHandle: c.response.userHandle ? b64(c.response.userHandle) : null,
      },
      extensions: c.getClientExtensionResults(),
    },
  });
}

// ---- What the page knows ----

// me: /api/me; all: /api/people (people, tokens, Claude accounts, what may be changed);
// seen: /api/activity; refusals; pol: /api/policies. Fetched together, drawn by view.
let me = null, all = null, seen = null, refusals = [], pol = null;
// invites: /api/invites, null for somebody who may make none.
// stands: /api/now, the accounts' windows and what runs; used: /api/used, what was used in thirty days, null until it is there.
let stands = null, used = null, invites = null;
let editing = null; // the stored policy open in the editor, by id

// The views and who sees them.
const VIEWS = {
  overview: (m) => m.audit,
  projects: () => true,
  people: () => true, // oneself at least
  clients: (m) => m.tokens || m.own_clients || m.audit,
  nodes: (m) => mayInvite(m) || m.audit || (all && all.tokens.some((t) => t.kind === "node")),
  claude: (m) => m.tokens || (all && all.accounts.length > 0),
  policies: (m) => m.audit || m.policies,
  refusals: (m) => m.audit,
  settings: () => true,
};
const mayInvite = (may) => may.tokens || may.own_clients;
const allowed = (v) => me && VIEWS[v] && VIEWS[v](me.may);

function signedIn(is) {
  $("app").hidden = !is;
  $("gate").hidden = is;
}

function gate(section) {
  signedIn(false);
  for (const s of ["enrol", "signin"]) $(s).hidden = s !== section;
}

async function load() {
  try {
    me = await call("GET", "/api/me");
  } catch (e) {
    me = null;
    gate("signin");
    if (e.status !== 401) toast(e.message, true);
    return;
  }
  const may = me.may;
  [all, invites, stands, seen, refusals, pol] = await Promise.all([
    call("GET", "/api/people"),
    mayInvite(may) ? call("GET", "/api/invites") : null,
    call("GET", "/api/now"),
    may.audit ? call("GET", "/api/activity") : null,
    may.audit ? call("GET", "/api/refusals").then((r) => r.refusals) : [],
    may.audit || may.policies ? call("GET", "/api/policies") : null,
  ]);
  signedIn(true);
  await giveBadges();
  drawAnew();
  await loadWork();
  if (!used) countUsed();
}

// What was used is the dearest thing the page asks for: once it stands, and every ten minutes. Its places are kept for it.
async function countUsed() {
  used = await call("GET", "/api/used").catch(() => used);
  if (me) drawAnew();
}

// The activity and refusals again, every half minute while the page is in view.
async function refresh() {
  if (!me) return;
  stands = await call("GET", "/api/now");
  if (mayInvite(me.may)) invites = await call("GET", "/api/invites");
  if (me.may.audit) [seen, refusals] = await Promise.all([call("GET", "/api/activity"), call("GET", "/api/refusals").then((r) => r.refusals)]);
  if (used && Date.now() - used.now_ms > 600000) return countUsed();
  if (where().view === "projects") await loadWork();
  await giveBadges();
  drawAnew();
}

function render() {
  const may = me.may;
  const mine = all.people.find((p) => p.name === me.person);
  const role = mine ? (mine.owner ? "admin" : mine.role) : "";
  $("who-badge").replaceChildren(badge("person", me.person));
  $("who-name").textContent = $("me-name").textContent = me.person;
  $("who-role").textContent = role;
  $("me-badge").replaceChildren(badge("person", me.person, 80));
  $("me-role").textContent = mine && mine.owner ? "owner of this hub, an admin" : role;
  for (const a of document.querySelectorAll("#nav a")) a.hidden = !allowed(a.dataset.view);
  const can = {
    people: may.people,
    clients: may.tokens || may.own_clients,
    tokens: may.tokens,
    policies: pol && pol.may_edit,
  };
  for (const b of document.querySelectorAll("[data-may]")) b.hidden = !can[b.dataset.may];
  for (const th of document.querySelectorAll("th[data-audit]")) th.hidden = !seen;
  counts();
  if (may.audit) overview();
  people();
  callers("client");
  callers("node");
  invited("clients", "client");
  invited("nodes", "machine");
  projects();
  project();
  claude();
  if (pol) policies();
  refusalList();
  passkeys();
  span();
  route();
}

let shown = null; // the view on screen

function route() {
  if (!me) return;
  let { view: v, of } = where();
  if (v === "account") v = "settings"; // its address until the settings came
  if (!allowed(v)) v = ["overview", "clients", "settings"].find(allowed);
  for (const s of document.querySelectorAll("main.view > section")) s.hidden = s.dataset.view !== v;
  const page = of ? location.hash : v;
  if (page !== shown) {
    view.style.minHeight = "";
    if (shown !== null) window.scrollTo(0, 0); // a new view starts at its top
    shown = page;
    if (v === "projects") {
      picked.clear();
      $("sessions-filter").value = "";
      project();
      act(() => countSessions());
    }
  }
  for (const a of document.querySelectorAll("#nav a")) {
    if (a.dataset.view === v) a.setAttribute("aria-current", "page");
    else a.removeAttribute("aria-current");
  }
  const [name, count] = ["span.la", "b"].map((e) => (document.querySelector(`#nav a[data-view="${v}"] ${e}`) || {}).textContent || "");
  $("pages").firstChild.textContent = name;
  $("pages").lastChild.textContent = count;
  document.title = `${v !== "projects" || !of ? name : of.none ? "no project" : plainly(of.name)}, saarthi hub`;
}

function counts() {
  const set = (k, v) => (document.querySelector(`[data-count="${k}"]`).textContent = v || "");
  const now = seen ? seen.now_ms : Date.now();
  set("people", (seen ? seen.people : all.people.filter((p) => !p.offboarded_ms)).length);
  set("clients", rowsOf("client").filter((r) => r.active).length);
  const nodes = rowsOf("node").filter((r) => r.active);
  set("nodes", seen ? `${nodes.filter((r) => r.act && r.act.connected).length}/${nodes.length}` : nodes.length);
  set("claude", all.accounts.filter((c) => !c.revoked_ms).length);
  set("refusals", refusals.filter((r) => r.time_ms > now - DAY).length);
}

// ---- Overview ----

function overview() {
  const now = seen.now_ms;
  const nodes = seen.nodes, clients = seen.clients;
  const up = nodes.filter((n) => n.connected);
  const down = nodes.filter((n) => !n.connected).map((n) => n.name);
  $("t-nodes").textContent = `${up.length}/${nodes.length}`;
  $("t-nodes-sub").textContent = !nodes.length ? "none yet" : !down.length ? "all of them" : down.length > 2 ? `${down.length} are off` : `${down.join(" and ")} ${down.length > 1 ? "are" : "is"} off`;
  const openC = clients.reduce((a, c) => a + c.open, 0), openN = nodes.reduce((a, n) => a + n.open, 0);
  $("t-open").textContent = openC + openN;
  $("t-open-sub").textContent = `${plural(openC, "client")}, ${plural(openN, "machine")}`;
  $("t-people").textContent = seen.people.length;
  const today = seen.people.filter((p) => p.last_signin_ms && p.last_signin_ms > now - DAY).length;
  $("t-people-sub").textContent = `${today} in today`;
  const recent = refusals.filter((r) => r.time_ms > now - DAY);
  $("t-refusals").textContent = recent.length;
  $("t-refusals-sub").textContent = refusals.length ? `latest ${ago(refusals[0].time_ms, now)}` : "none recorded";

  const keyless = me.may.tokens && !all.secrets_key;
  $("attention").replaceChildren(...(keyless ? [el("p", { class: "needs" }, "The hub has no secrets key, so Claude accounts can be added only to its token file.")] : []));

  const byState = [...nodes].sort((a, b) => b.connected - a.connected || a.name.localeCompare(b.name));
  $("o-nodes").replaceChildren(
    ...byState.map((n) =>
      el("li", { class: n.connected ? "" : "off" },
        badge("machine", n.name, 40, !n.connected),
        el("strong", {}, n.name),
        el("span", { class: "dim" }, n.app ? `in ${n.app}` : n.version || ""),
        el("span", { class: "dim end", title: when(n.last_ms) }, n.connected ? "now" : `off, ${ago(n.last_ms, now)}`))),
    ...(nodes.length ? [] : [el("li", { class: "empty" }, "No machines yet.")]),
  );
  const total = (c) => c.calls.reduce((a, b) => a + b, 0);
  const busy = [...clients].sort((a, b) => total(b) - total(a)).slice(0, 5);
  const top = Math.max(1, ...busy.flatMap((c) => c.calls)); // one scale, so that the lines can be compared
  $("o-clients").replaceChildren(
    ...busy.map((c) =>
      el("li", { title: `${c.name} is ${c.person}'s` },
        badge("client", c.name),
        el("strong", {}, c.name),
        week(c.calls, seen.first_hour_ms, top),
        el("span", { class: "end" }, String(total(c))))),
    ...(clients.length ? [] : [el("li", { class: "empty" }, "No clients yet.")]),
  );
  $("o-refusals").replaceChildren(
    ...refusals.slice(0, 5).map((r) =>
      el("li", { title: r.reason },
        el("strong", {}, r.action),
        el("span", {}, named(r.principal), " on ", named(r.resource)),
        el("span", { class: "dim end", title: when(r.time_ms) }, ago(r.time_ms, now)))),
    ...(refusals.length ? [] : [el("li", { class: "empty" }, "The policies have refused nothing.")]),
  );
}

// `Saarthi::Client::"pixel"` as `Client pixel`.
const short = (uid) => (uid || "").replace(/^Saarthi::/, "").replace(/::"(.*)"$/, " $1");

// The same with the badge of what it names, where that has one; its kind is then the badge's to say.
function named(uid) {
  const [, kind, id] = /^Saarthi::(\w+)::"(.*)"$/.exec(uid) || [];
  const of = { Client: "client", Node: "machine", Person: "person", Account: "account" }[kind];
  return of && Object.hasOwn(badges[of], id) ? el("span", { class: "with" }, badge(of, id, 20), id) : short(uid);
}

// ---- Drawings ----

function draw(tag, attrs, ...children) {
  const e = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  e.append(...children);
  return e;
}

// A line over its axis with dots under it, as every chart of the design; `top` is the value at its upper edge.
function chart(values, w, h, top, kind = "") {
  const x = (i) => (i * w) / Math.max(1, values.length - 1);
  const y = (v) => h - 1 - (Math.min(v, top) / top) * (h - 3);
  let dots = "";
  const columns = Math.floor(w / 8.4);
  for (let i = 0; i < columns && values.length; i++) {
    const at = ((i + 0.5) * w) / columns;
    const v = values[Math.min(values.length - 1, Math.round((at / w) * (values.length - 1)))];
    for (let dy = h - 4; dy > y(v) + 3; dy -= 5) dots += `M${at.toFixed(1)} ${dy}h0`;
  }
  return draw("svg", { class: `chart ${kind}`, width: w, height: h, viewBox: `0 0 ${w} ${h}`, preserveAspectRatio: "none", "aria-hidden": "true" },
    draw("path", { class: "dots", d: dots }),
    draw("polyline", { class: "values", points: values.map((v, i) => `${x(i).toFixed(1)},${y(v).toFixed(1)}`).join(" ") }),
    draw("path", { class: "axis", d: `M0 ${h - 0.5}H${w}` }));
}

// Calls per hour over a week; each hour says its count when pointed at.
function week(counts, firstHourMs, top = Math.max(1, ...counts)) {
  const w = 240, h = 32, step = w / counts.length;
  const svg = chart(counts, w, h, top);
  counts.forEach((n, i) => {
    if (n) svg.append(draw("rect", { class: "hour", x: i * step, y: 0, width: step, height: h }, draw("title", {}, document.createTextNode(`${plural(n, "call")}, hour from ${new Date(firstHourMs + i * 3600000).toLocaleString()}`))));
  });
  return svg;
}

// ---- Badges ----

// Everything has a seal by its name (design/tools/seals.py, `from_name`): the name's SHA-256 picks object, stone and strokes,
// and what one before it has goes to the next free one. What stands on it says the kind: an animal is a machine, a figure a
// person, a coin an account, and what carries word a client. The order is the hub's, and a seal once given is kept in this
// browser, so that a new name never changes another's.
const OBJECTS = {
  machine: ["bull", "elephant", "antelope", "fish", "crane", "gharial", "hare", "rhinoceros"],
  person: ["waves", "runs", "leaps", "rests", "throws", "tumbles", "kite", "climbs"],
  account: ["sun", "hills", "river", "tank", "well", "pools", "field", "flower"],
  client: ["boat", "cart", "drum", "jar", "flag", "letter", "satchel", "lantern"],
};
const DEVICES = { phone: "a phone", terminal: "a terminal", web: "a web page", app: "an app" };
const STONES = ["ash", "clay", "lilac", "moss", "plum", "sand", "sea", "slate"];
const STROKES = 7;
let badges = { machine: {}, person: {}, account: {}, client: {} };
try {
  Object.assign(badges, JSON.parse(localStorage.getItem("saarthi-badges")));
} catch {}

async function badgeFrom(kind, name, taken) {
  const d = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(name)));
  const free = (all, at, used) => {
    const turn = all.map((_, i) => all[(at + i) % all.length]);
    return turn.find((x) => !used.includes(x)) || turn[0];
  };
  return {
    object: free(OBJECTS[kind], d[0], taken.map((t) => t.object)),
    stone: kind === "account" ? "ash" : free(STONES, d[1], taken.map((t) => t.stone)), // an account has no colour
    strokes: [...new Set([...d.slice(2)].map((b) => b % STROKES))].slice(0, 3),
  };
}

async function giveBadges() {
  const inOrder = (rows) => [...rows].sort((a, b) => a.created_ms - b.created_ms).map((r) => r.name);
  const names = {
    machine: seen ? seen.known : inOrder(all.tokens.filter((t) => t.kind === "node")),
    person: [...inOrder(all.people), me.person, ...(seen ? seen.people.map((p) => p.person) : [])],
    account: inOrder(all.accounts),
    client: [...inOrder(all.tokens.filter((t) => t.kind === "client")), ...(seen ? seen.clients.map((c) => c.name) : [])],
  };
  let fresh = false;
  for (const [kind, list] of Object.entries(names)) {
    for (const n of list) {
      if (Object.hasOwn(badges[kind], n)) continue;
      badges[kind][n] = await badgeFrom(kind, n, Object.values(badges[kind]));
      fresh = true;
    }
  }
  if (!fresh) return;
  try {
    localStorage.setItem("saarthi-badges", JSON.stringify(badges));
  } catch {}
}

// Under 28 px the strokes go and the object takes the tile. What has no badge yet, a machine never connected, is an empty tile.
function badge(kind, name, size = 40, off = false) {
  const s = Object.hasOwn(badges[kind], name) ? badges[kind][name] : null;
  const small = size < 28;
  return draw("svg", { class: `badge${small ? " small" : ""}${s ? " stone-" + s.stone : ""}${off || !s ? " off" : ""}`, width: size, height: size, viewBox: "0 0 64 64", ...(small ? { role: "img", "aria-label": kind } : { "aria-hidden": "true" }) },
    draw("rect", { class: "tile", x: 1, y: 1, width: 62, height: 62, rx: small ? 4 : 2.5 }),
    ...(s ? [draw("use", { href: `#${kind}-${s.object}${small ? "-s" : ""}` })] : []),
    ...(s && !small ? s.strokes.map((k, i) => draw("use", { href: `#stroke-${k}`, x: 9 + i * 9.5, y: 7, width: 6, height: 8 })) : []));
}
const badgeCell = (...of) => td({ class: "of-badge" }, badge(...of));
const personOf = (name, more = "") => el("span", { class: "with" }, badge("person", name, 20), name + more);

// ---- Rows that open: under a row is the rest, and what can be done ----

const opened = new Set(); // the rows that are open, by kind and name, over the half minute's drawing
function opens(id, tr, ...rest) {
  const fold = el("div", { class: "fold" }, el("div", { class: "under" }, ...rest));
  const under = el("tr", { class: "rest", "data-id": `${id}, opened`, hidden: !opened.has(id) }, td({ "data-but": 0 }, fold));
  tr.dataset.id = id;
  const more = el("button", { type: "button", class: "more", "aria-expanded": String(opened.has(id)), "aria-label": `more about ${id}` });
  tr.append(td({ class: "of-more" }, more));
  if (opened.has(id)) queueMicrotask(() => tr.dispatchEvent(new Event("opened")));
  tr.onclick = () => {
    const open = !opened.delete(id);
    if (open) opened.add(id);
    if (open) tr.dispatchEvent(new Event("opened"));
    more.setAttribute("aria-expanded", String(open));
    pin = { row: tr, top: tr.getBoundingClientRect().top };
    if (open) glide(fold, () => (under.hidden = false));
    else glide(fold, null, 0, () => (under.hidden = true));
  };
  return [tr, under];
}
// A cell over all columns but so many spans those that are shown at this width, and no more: one more is one that takes room.
function span() {
  for (const table of document.querySelectorAll("table.opens")) {
    const columns = [...table.tHead.rows[0].cells].filter((th) => getComputedStyle(th).display !== "none").length;
    for (const cell of table.querySelectorAll("td[data-but]")) cell.colSpan = columns - cell.dataset.but;
  }
}
addEventListener("resize", span);
const fact = (label, ...value) => el("div", {}, el("dt", {}, label), el("dd", {}, ...value));
// ---- Numbers: what was used, of an account, a person, a machine or a client ----

const dollars = (x) => (!x ? "–" : x < 1 ? "<$1" : `$${Math.round(x).toLocaleString("en")}`);
function amount(n) {
  if (!n) return "–";
  const [by, unit] = [[1e9, "G"], [1e6, "M"], [1e3, "k"], [1, ""]].find(([by]) => n >= by);
  return `${n / by < 10 && by > 1 ? (n / by).toFixed(1) : Math.round(n / by)}${unit}`;
}
const worked = (ms) => (!ms ? "–" : ms < 3600000 ? `${Math.max(1, Math.round(ms / 60000))} min` : `${Math.round(ms / 3600000)} h`);
// From now to a time, short, in the two units that say it.
function until(ms, now = Date.now()) {
  const m = Math.round((ms - now) / 60000);
  return m < 60 ? `${Math.max(1, m)}m` : m < 1440 ? `${Math.floor(m / 60)}h ${m % 60}m` : m < 14400 ? `${Math.floor(m / 1440)}d ${Math.floor((m % 1440) / 60)}h` : `${Math.floor(m / 1440)}d`;
}
const usedOf = (kind, name) => used && used.used[kind] && (Object.hasOwn(used.used[kind], name) ? used.used[kind][name] : undefined);
const runs = (kind, name) => (stands && stands.running[kind] && stands.running[kind][name]) || 0;

// Dollars a day, each day saying its own when pointed at.
function daysOf(days, w, h) {
  const svg = chart(days, w, h, Math.max(0.01, ...days)), step = w / Math.max(1, days.length);
  days.forEach((d, i) => {
    const back = days.length - 1 - i;
    svg.append(draw("rect", { class: "hour", x: i * step, y: 0, width: step, height: h }, draw("title", {}, document.createTextNode(`${dollars(d)} ${back ? `in the 24 hours that ended ${back} d ago` : "in the last 24 hours"}`))));
  });
  return svg;
}
// A row's cell: the wave of a week and what it comes to. Until it is counted its place is empty.
const worthCell = (u) => td({ class: "opt of-worth" }, u ? daysOf(u.days.slice(-7), 84, 32) : "", said(used ? dollars(u && u.week.cost) : "", "sum"));

// What a row says when it is open: a week and a month beside each other, the days, and who or what it was by. Four of each
// have their place, whether they are there yet or not.
const OF = { model: "models", person: "people", node: "machines", account: "accounts", project: "projects" };
function useOf(kind, name, by) {
  const u = usedOf(kind, name);
  if (used && !u) return [el("p", { class: "dim" }, "Nothing was used in the last 30 days.")];
  const sums = u ? [u.week, u.month] : [{}, {}];
  const column = (label, f) => [el("span", { class: "dim" }, label), ...sums.map((s) => el("span", {}, u ? f(s) : "\u00a0"))];
  const table = el("div", { class: "sums" },
    ...["\u00a0", "7 days", "30 days"].map((t) => el("span", { class: "dim" }, t)),
    ...column("sessions", (s) => String(s.sessions || "–")),
    ...column("turns", (s) => (s.turns || "–").toLocaleString("en")),
    ...column("worked", (s) => worked(s.active_ms)),
    ...column("written", (s) => amount(s.output)),
    ...column("read", (s) => amount(s.input + s.cache_write)),
    ...column("cached", (s) => amount(s.cache_read)),
    ...column("worth", (s) => dollars(s.cost)));
  const list = (what) => {
    const of = Object.entries((u && u.by[what]) || {}).sort((a, b) => b[1][1] - a[1][1]);
    const total = of.reduce((n, [, c]) => n + c[1], 0) || 1;
    const shown = of.length > 4 ? [...of.slice(0, 3), [`${of.length - 3} more`, [0, of.slice(3).reduce((n, [, c]) => n + c[1], 0)]]] : of;
    return el("div", { class: "shares" }, el("span", { class: "dim" }, OF[what]),
      ...shown.map(([key, c]) => el("div", { title: `${dollars(c[1])} in 30 days` }, el("span", {}, what === "model" ? key.replace(/^claude-/, "") : key || "no project"), said(dollars(c[1])),
        draw("svg", { width: "100%", height: 2, "aria-hidden": "true" }, draw("path", { class: "axis", d: "M0 1H9999" }), draw("rect", { class: "share", width: `${((100 * c[1]) / total).toFixed(1)}%`, height: 2 })))));
  };
  const wave = el("div", { class: "wave" }, el("span", { class: "dim" }, "worth a day"), u ? daysOf(u.days, 190, 64) : draw("svg", { width: 190, height: 64 }),
    el("span", { class: "ends dim" }, el("span", {}, "30 days ago"), el("span", {}, "now")));
  return [table, el("div", { class: "whose" }, wave, ...by.map(list))];
}
// The calls the policies refused of these, as `Saarthi::Client::"phone"`, in thirty days.
function refusedOf(...who) {
  const of = who.map((w) => used && used.refused[w]).filter(Boolean);
  if (!of.length) return used ? "none" : "\u00a0";
  return `${of.reduce((n, r) => n + r.count, 0)}, ${ago(Math.max(...of.map((r) => r.last_ms)))}`;
}

const doing = (...buttons) => el("div", { class: "actions" }, ...buttons);
// What ends something: apart from the rest, and it asks in its own row.
function ending(text, question, during, no, f) {
  const b = button(text, text, () => askHere(b.parentElement, question, text, during, no, f), "end");
  return b;
}

// ---- People ----

// Whom a new token or account may be for: anyone, to one who manages; else oneself.
function forWhom(select) {
  const active = all.people.filter((p) => !p.offboarded_ms).map((p) => p.name);
  const names = all.may.people || all.may.tokens ? active : [me.person];
  select.replaceChildren(...names.map((n) => new Option(n, n, n === me.person, n === me.person)));
}

function people() {
  const now = seen ? seen.now_ms : Date.now();
  const q = $("people-filter").value.trim().toLowerCase();
  const gone = $("people-gone").checked;
  const counts = new Map((seen ? seen.people : []).map((p) => [p.person, p]));
  // One who may only read the audit sees everyone from the activity, without roles.
  const list = all.may.people ? all.people : seen ? seen.people.map((p) => all.people.find((x) => x.name === p.person) || { name: p.person }) : all.people;
  const rows = [];
  for (const p of list) {
    if (p.offboarded_ms && !gone) continue;
    if (!matches(q, p.name)) continue;
    const c = counts.get(p.name);
    const id = `person ${p.name}`, path = `/api/people/${encodeURIComponent(p.name)}`;
    const role = p.owner ? "owner" : p.role || "";
    const invite = (cls) => button("new link", "making one", async () => {
      const r = await call("POST", `${path}/link`, {});
      showOnce("A one-time link", `It registers a passkey for ${p.name} on the device they open it on:`, r.link, `It works once, until ${when(r.expires_ms)}.`);
    }, cls);
    const tr = el("tr", { class: p.offboarded_ms ? "gone" : "" },
      badgeCell("person", p.name, 40, !!p.offboarded_ms),
      nameCell(p.name, [role, p.name === me.person && "you"].filter(Boolean).join(", ")),
      p.offboarded_ms ? td({ title: when(p.offboarded_ms) }, `left ${ago(p.offboarded_ms, now)}`) : timeCell((c || p).last_signin_ms, now),
      td({ class: "num opt" }, used ? worked((usedOf("person", p.name) || { week: {} }).week.active_ms) : ""),
      worthCell(usedOf("person", p.name)),
      td({ class: "opt of-act" }, all.may.people && !p.offboarded_ms ? invite("row") : ""));
    const acts = doing();
    if (all.may.people && p.offboarded_ms) {
      acts.append(button("onboard again", "onboarding", async () => {
        const r = await call("POST", "/api/people", { name: p.name, role: p.role });
        await load();
        showOnce(`${p.name} is back`, "Send them this one-time link to register a passkey:", r.link, `It works once, until ${when(r.expires_ms)}.`);
      }));
    } else if (all.may.people) {
      acts.append(invite("narrow")); // its column is gone there
      if (p.owner || p.name === me.person) {
        const no = el("button", { type: "button", class: "btn end", disabled: true }, "offboard");
        acts.append(no, el("span", { class: "dim" }, p.owner ? "the owner cannot be offboarded" : "you cannot offboard yourself"));
      } else {
        const apps = all.tokens.filter((t) => t.kind === "app" && t.person === p.name && !t.revoked_ms).length, runs_ = runs("person", p.name);
        const held = c ? ` They hold ${plural(c.clients, "client")}, ${plural(c.nodes, "machine")} and ${plural(apps, "app")}. ${runs_ ? `${plural(runs_, "session")} of theirs ${runs_ === 1 ? "runs" : "run"} now: on their own machines they run on, and here they are over.` : "No session of theirs runs."}` : "";
        acts.append(ending("offboard", `Offboard ${p.name}? Their tokens, passkeys, sign-ins, apps and Claude accounts stop now.${held}`, "offboarding", "keep them", async () => {
          await call("POST", `${path}/offboard`, {});
          await load();
          toast(`${p.name} is offboarded.`);
        }));
      }
    }
    rows.push(...opens(id, tr,
      el("dl", {},
        fact("role", role || "–"),
        fact("passkeys", String(c ? c.passkeys : p.name === me.person ? me.passkeys.length : "–")),
        fact("holds", (c && [c.clients && plural(c.clients, "client"), c.nodes && plural(c.nodes, "machine")].filter(Boolean).join(", ")) || "–"),
        fact("since", p.owner ? "the start" : p.created_ms ? el("span", { title: p.created_by || "" }, new Date(p.created_ms).toLocaleDateString()) : "–"),
        fact("running now", String(runs("person", p.name) || "nothing")),
        me.may.audit ? fact("refused, 30 days", refusedOf(`Saarthi::Person::"${p.name}"`, ...all.tokens.filter((t) => t.kind === "client" && t.person === p.name).map((t) => `Saarthi::Client::"${t.name}"`))) : null),
      ...useOf("person", p.name, ["project", "node", "account"]),
      acts));
  }
  fill("people-rows", rows, "people-empty", q ? "No one matches." : "No one yet.");
}

// ---- Clients and nodes ----

// One row per name: its live token (from /api/people, as far as this person may see) and
// its activity (with ViewAudit). A name whose tokens are all revoked has no activity.
function rowsOf(kind) {
  const by = new Map(), live = all.tokens.filter((t) => t.kind === kind && !t.revoked_ms);
  // What a machine calls by stands with the machine, and one that waits for its first use beside the one there is.
  const machines = new Set(kind === "client" ? live.filter((t) => t.machine).map((t) => t.name) : []);
  for (const a of seen ? (kind === "client" ? seen.clients : seen.nodes) : []) if (!machines.has(a.name)) by.set(a.name, { name: a.name, person: a.person, act: a, token: null });
  for (const t of live.filter((t) => !machines.has(t.name)).sort((a, b) => b.waits - a.waits)) {
    const r = by.get(t.name) || { name: t.name, person: t.person, act: null, token: null };
    r.token = t;
    r.person = t.person;
    by.set(t.name, r);
  }
  return [...by.values()].map((r) => ({ ...r, active: true })).sort((a, b) => a.name.localeCompare(b.name));
}

function mayChange(t) {
  return t.kind === "node" ? all.may.tokens : mayRevoke(t);
}
const mayRevoke = (t) => all.may.tokens || (all.may.own_clients && t.person === me.person);

function tokenSaid(t, now) {
  if (!t) return "–";
  if (t.revoked_ms) return said(`revoked ${ago(t.revoked_ms, now)}`, "", t.revoked_by || "");
  if (t.bootstrap) return said("from the file", "", "a line of the token file");
  if (t.invite) return said(`by an invite, ${ago(t.created_ms, now)}`, "", `${when(t.created_ms)}${t.created_by ? " by " + short(t.created_by) : ""}`);
  return said(`added ${ago(t.created_ms, now)}`, "", `${when(t.created_ms)}${t.created_by ? " by " + short(t.created_by) : ""}`);
}

function tokenActions(t) {
  const acts = doing();
  if (!t || t.revoked_ms || !mayRevoke(t)) return acts;
  const what = `${t.kind === "node" ? "machine" : "client"} ${t.name}`;
  if (t.kind === "node" && t.invite) acts.append(button("invite it anew", "", () => invite("machine", { name: t.name, person: t.person, replace: true })));
  if (!t.bootstrap && !t.invite && mayChange(t)) {
    const rotate = button("rotate the token", "", () => askHere(acts, `Rotate the token of ${t.name}? The one it holds stops working now.`, "rotate", "rotating", "keep it", async () => {
      const r = await call("POST", `/api/tokens/${encodeURIComponent(t.id)}/rotate`, {});
      await load();
      showOnce(`The new token for ${what}`, "Copy it now: the hub keeps only its hash. The old one no longer works.", r.token, t.kind === "node" ? "Give it to saarthi-node serve --token-file." : "Give it to ctl (token_file in ctl.toml) or the app.");
    }, "does"));
    acts.append(rotate);
  }
  const file = t.bootstrap ? " It stays revoked while its line is in the token file; only editing the file replaces it." : "";
  const its = t.kind === "node" ? waysOf(t) : [t];
  acts.append(ending(t.kind === "node" && its.length > 1 ? "revoke the machine" : "revoke", `Revoke ${t.name}? It can no longer reach the hub, at once. Its sessions go on where they run, and their history stays.${file}`, "revoking", "keep it", async () => {
    await revoke(its, acts);
    await load();
    toast(`${what} is revoked.`);
  }));
  return acts;
}

// Revokes credentials, and then asks in their place about what these had invited and is still good: a laptop that was
// stolen may have let others in.
async function revoke(tokens, place) {
  const left = new Set();
  for (const t of tokens) (await call("POST", `/api/tokens/${encodeURIComponent(t.id)}/revoke`, {})).left.forEach((id) => left.add(id));
  tokens.forEach((t) => left.delete(t.id));
  if (!left.size) return;
  const names = [...new Set([...left].map((id) => (all.tokens.find((t) => t.id === id) || {}).name || "one that you do not see"))];
  const [keep, those] = names.length === 1 ? ["keep it", "revoke it"] : ["keep them", "revoke all"];
  const both = await new Promise((say) => {
    const no = button(keep, keep, () => say(false), "prompt");
    place.replaceChildren(el("div", { class: "asks", role: "group" },
      el("span", {}, el("strong", { class: "block" }, `${tokens[0].name} is revoked.`), `It had invited ${plural(names.length, "other", "others")}, still with a way in: `, el("strong", {}, names.join(", ")), ". Revoke what it invited too, and whatever that invited?"),
      no, button(those, those, () => say(true), "prompt sure end")));
    no.focus({ preventScroll: true });
  });
  if (both) for (const id of left) await call("POST", `/api/tokens/${encodeURIComponent(id)}/revoke?invited=true`, {}).catch((e) => { if (e.status !== 404) throw e; });
}

// What gets a machine in: its node, `saarthi` there, and a new identity that waits for its first use.
const waysOf = (t) => all.tokens.filter((x) => x.name === t.name && !x.revoked_ms && !x.waits && (x.id === t.id || x.machine));
function waysIn(t, now) {
  const waits = all.tokens.filter((x) => t && x.name === t.name && !x.revoked_ms && x.waits);
  if (!t || (waysOf(t).length < 2 && !waits.length)) return null;
  const line = (t, what, more) => el("div", { class: "way" }, el("strong", {}, what), el("span", {}, tokenSaid(t, now), more ? `, ${more}` : ""), mayRevoke(t) ? ending("revoke", `Revoke it? It can no longer reach the hub, at once.`, "revoking", "keep it", async () => {
    await revoke([t], el("div"));
    await load();
  }) : el("span"));
  const rest = waysOf(t).filter((x) => x.kind !== "node");
  return el("div", { class: "ways-in" }, el("p", { class: "dim" }, "ways in"), line(t, "its node"), ...rest.map((x) => line(x, "saarthi there", "no admin work")),
    waits.length ? el("div", { class: "way" }, el("strong", {}, "a new identity"), el("span", {}, "waits for its first use; until then the others go on"), mayRevoke(t) ? button("withdraw", "withdrawing", async () => {
      await revoke(waits, el("div"));
      await load();
    }) : el("span")) : null);
}

// What a client did, by the protocol's name for the call: two words, as its column has room for. A test holds this to have them all.
const CALLS = {
  AddAccount: "account added", AnswerQuestion: "answered", Activity: "activity seen", Apps: "apps seen", Ask: "question put", AwaitTurn: "turn awaited",
  Commands: "commands seen", Credentials: "tokens seen", Count: "sessions counted", Delete: "a deletion", DeleteLabelRule: "rule deleted", DeletePolicy: "policy deleted", DeleteRule: "rule deleted",
  DeleteSession: "a deletion", EnrolAdmin: "link made", Events: "session read", Exec: "command run", Fork: "fork made", Get: "session seen",
  GetDraft: "draft read", GetHealth: "machine seen", Health: "machine seen", Hello: "connected", History: "history read", Interrupt: "interrupted",
  Invite: "invite made", Invited: "invite seen", Invites: "invites seen", Kill: "session ended", KillShell: "shell ended", List: "list seen",
  ListClaudeTokens: "accounts seen", ListLabelRules: "rules seen", ListModels: "models seen", ListNodes: "machines seen", ListPending: "requests seen",
  ListPolicies: "policies seen", ListRefusals: "refusals seen", ListSessions: "sessions seen", ListShells: "shells seen", LookAtFolder: "folder seen",
  Models: "models seen", Notifications: "notices heard", Offboard: "offboarding", Onboard: "person added", People: "people seen",
  Policies: "policies seen", Prompt: "prompt sent", Query: "numbers seen", Redeem: "joined", Refusals: "refusals seen", RegisterPush: "notices set up",
  Remove: "quota removed", Resolve: "answered", Resume: "resumed", RevokeAccount: "one revoked", RevokeCredential: "token revoked", Rules: "rules seen",
  Search: "searched", Send: "prompt sent", Service: "app used", ServiceRequest: "app used", SessionAbout: "session seen", Set: "a change",
  SetAccount: "account set", SetClaudeTokenExpiry: "account set", SetClaudeTokenModel: "account set", SetDefaultClaudeToken: "account set",
  SetDraft: "draft saved", SetGrant: "rights changed", SetKeepAwake: "machine set", SetLabelRule: "rule changed", SetLabels: "labels set",
  SetMode: "mode changed", SetModel: "model changed", SetPermissionMode: "mode changed", SetPolicy: "policy saved", SetRule: "rule changed",
  Share: "account shared", Shells: "shells seen", Spawn: "new session", Start: "new session", Stats: "numbers seen", StopTask: "shell stopped",
  StreamSession: "session read", Subscribe: "notices heard", SwitchAccount: "account set", TaskOutput: "shell read", Tasks: "shells looked at", Terminal: "shell opened",
  TrustFolder: "trust changed", TryPolicy: "policy tried", Unqueue: "prompt undone", Values: "projects seen", Wait: "turn awaited",
  Watch: "list watched", Withdraw: "invite undone",
};
const saysCall = (name) => CALLS[name] || name;

// What a client is, as somebody said; who may change its token may say it here.
function deviceOf(t) {
  if (!t || !mayChange(t)) return (t && DEVICES[t.device]) || "not said";
  const pick = el("select", { "aria-label": `what ${t.name} is` }, ...Object.entries({ "": "not said", ...DEVICES }).map(([v, text]) => el("option", { value: v, selected: v === t.device }, text)));
  pick.onchange = () => act(async () => {
    await call("PUT", `/api/tokens/${encodeURIComponent(t.id)}/device`, { device: pick.value });
    await load();
  });
  return pick;
}

function callers(kind) {
  const plural_ = kind + "s";
  const now = seen ? seen.now_ms : Date.now();
  const q = $(`${plural_}-filter`).value.trim().toLowerCase();
  const node = kind === "node";
  const list = rowsOf(kind);
  const top = Math.max(1, ...list.flatMap((r) => (r.act ? r.act.calls : [])));
  const rows = [];
  for (const r of list) {
    if (!matches(q, r.name, r.person, r.token && r.token.app, r.act && r.act.app)) continue;
    const a = r.act, id = `${kind} ${r.name}`;
    const app = (a && a.app) || (r.token && r.token.app);
    const off = node && !(a ? a.connected : stands.linked.includes(r.name));
    const calls = a ? a.calls.reduce((x, y) => x + y, 0) : 0;
    const tr = el("tr", { class: off ? "off" : "" });
    tr.append(node ? badgeCell("machine", r.name, 56, off) : badgeCell("client", r.name));
    tr.append(nameCell(r.name, personOf(r.person, off ? ", off" : node && !seen ? ", connected" : "")));
    if (seen && node) {
      tr.append(td({ class: "opt dim" }, (a && a.version) || ""), ...["cpu", "mem", "disk"].map((k) => td({ class: "load" }, ...loadOf(a && !off ? a.load[k] : [], k))));
      const run = runs("node", r.name);
      tr.append(td({ class: "num", title: a && a.last_ms ? when(a.last_ms) : undefined }, a && a.connected ? "now" : ago(a && a.last_ms, now), run ? el("span", { class: "sub" }, `${run} running`) : null));
    } else if (seen) {
      tr.append(
        a && a.last_ms ? td({ title: `${a.last_call}, ${when(a.last_ms)}` }, saysCall(a.last_call), el("span", { class: "sub" }, ago(a.last_ms, now))) : td({ class: "dim" }, "never"),
        td({ class: "opt" }, a ? week(a.calls, seen.first_hour_ms, top) : ""),
        td({ class: "num opt" }, String(calls)),
        td({ class: "num" }, a ? String(a.open) : "–"),
      );
    }
    const day = node ? dayOf(r.name) : null;
    if (day) tr.addEventListener("opened", day.ask);
    rows.push(...opens(id, tr, day && day.waves,
        el("dl", {},
          node ? null : fact("is", deviceOf(r.token)),
          ...(day ? day.facts : []),
          app ? fact("in the app", app) : null,
          a ? fact("from", a.address || "–") : null,
          a && !node ? fact("sessions started", String(a.launched)) : null,
          fact("token", tokenSaid(r.token, now)),
          node ? null : fact("answered, 30 days", used ? plural(used.answered[r.name] || 0, "request") : "\u00a0"),
          node || !me.may.audit ? null : fact("refused, 30 days", refusedOf(`Saarthi::Client::"${r.name}"`))),
        node ? waysIn(r.token, now) : null,
        ...useOf(kind, r.name, node ? ["account", "project", "person"] : ["project", "node", "account"]),
        tokenActions(r.token)));
  }
  if ($(`${plural_}-revoked`).checked) {
    for (const t of all.tokens.filter((t) => t.kind === kind && t.revoked_ms)) {
      if (!matches(q, t.name, t.person, t.app)) continue;
      const tr = el("tr", { class: "gone" });
      tr.append(badgeCell(node ? "machine" : "client", t.name, node ? 56 : 40, true));
      tr.append(nameCell(t.name, personOf(t.person, t.app ? `, in ${t.app}` : "")), td({ class: "num", "data-but": 2 }, tokenSaid(t, now)));
      rows.push(tr);
    }
  }
  fill(`${plural_}-rows`, rows, `${plural_}-empty`, q ? "Nothing matches." : node ? "No machines yet." : "No clients yet.");
}

// A machine's last day, asked for when its row opens and kept a minute: the waves and facts have their places before it comes.
const daysSeen = new Map();
function dayOf(name) {
  const box = el("div", { class: "whose day" }), places = ["load", "free disk", "swap", "kept awake", "sessions run under", "here since"].map((t) => fact(t, "\u00a0"));
  const show = () => {
    const { day } = daysSeen.get(name) || {};
    const last = day ? day.last : {}, share = (a, b) => (last[a] === undefined || !last[b] ? "–" : `${Math.round((100 * last[a]) / last[b])}%`);
    const say = (v) => (day ? v : "\u00a0");
    const wave = (label, values, now_, top) => el("div", { class: "wave" }, el("span", {}, el("span", { class: "dim" }, label), said(say(now_))), gaps(day ? values : [], 190, 48, top));
    const pct = (k) => (last[k] === undefined ? "–" : `${Math.round(last[k])}%`);
    const battery = day && last["battery.charge_pct"] !== undefined;
    box.replaceChildren(
      wave("cpu, a day", day && day.cpu, pct("cpu.util_pct")),
      wave("memory, a day", day && day.mem, share("mem.used_bytes", "mem.total_bytes")),
      battery ? wave("battery, a day", day.battery, pct("battery.charge_pct")) : wave("disk, a day", day && day.disk, share("disk.used_bytes", "disk.total_bytes")),
      wave("claudes, a day", day && day.claudes, String(last["claude.processes"] ?? "–"), day && Math.max(1, ...day.claudes)));
    const gb = (v) => (v === undefined ? "–" : `${(v / 2 ** 30).toFixed(v < 2 ** 33 ? 1 : 0)} GB`);
    if (!day) return;
    [
      last["cpu.load_1m"] === undefined ? "–" : last["cpu.load_1m"].toFixed(1),
      gb(last["disk.total_bytes"] - last["disk.used_bytes"] || undefined),
      gb(last["swap.used_bytes"]),
      (last["node.keep_awake"] ? "yes" : "no") + (!battery ? "" : last["battery.charging"] ? ", charging" : last["battery.on_power"] ? ", on power" : ", on battery"),
      day.account || "its own login",
      new Date(day.first_seen_ms).toLocaleDateString(),
    ].forEach((v, i) => (places[i].lastChild.textContent = v));
  };
  const ask = async () => {
    const had = daysSeen.get(name);
    if (had && Date.now() - had.at < 60000) return;
    try {
      daysSeen.set(name, { at: Date.now(), day: await call("GET", `/api/nodes/${encodeURIComponent(name)}/day`) });
      show();
    } catch {} // one that never sent any, or whose health one may not read: the places stay empty
  };
  show();
  return { waves: box, facts: places, ask };
}
// A line over a day, of shares of a hundred if nothing else is said, that is broken where there is nothing.
function gaps(values, w, h, top = 100) {
  const svg = chart([], w, h, top), at = (v, i) => `${((i * w) / Math.max(1, values.length - 1)).toFixed(1)} ${(h - 1 - (Math.min(v, top) / top) * (h - 3)).toFixed(1)}`;
  let d = "", on = false;
  values.forEach((v, i) => {
    if (v !== null) d += `${on ? "L" : "M"}${at(v, i)}${on ? "" : "h.1"}`;
    on = v !== null;
  });
  svg.querySelector(".values").replaceWith(draw("path", { class: "values", d }));
  return svg;
}

// The last hour of one part of a machine's load, and what it is now. A disk nearly full is a failure on its way.
function loadOf(values, kind) {
  if (!values.length) return [];
  const last = Math.round(values[values.length - 1]);
  const bad = kind === "disk" && last >= 90 ? "bad" : "";
  return [chart(values, 84, 32, 100, bad), said(`${last}%`, bad)];
}

function openToken(kind) {
  const d = open("dlg-token");
  const f = d.querySelector("form").elements;
  f.kind.value = kind;
  forWhom(f.person);
  $("token-title").textContent = kind === "node" ? "add a machine" : "add a client";
  $("token-app").hidden = kind !== "node";
  $("token-device").hidden = kind === "node";
  $("token-hint").textContent =
    kind === "node"
      ? "The node runs sessions for this person. Its token is shown once, for saarthi-node serve --token-file."
      : "The client acts as this person. Its token is shown once, for ctl or the app.";
}

// ---- Invites (ADR-0109): a link that is good once. Whoever joins makes their own secret, so none is ever on this page ----

const LONG = { 10: "10 minutes", 60: "an hour", 1440: "a day" };
let inviting = null; // the open form: what it asks for, `made` of it, and what became of that

// Opens the form. A device's code stands there at once; a machine's name has to be known first.
function invite(kind, of = {}) {
  inviting = { kind, person: me.person, name: "", minutes: 10, tailnet: false, replace: false, address: "", why: "", made: null, state: "open", ...of };
  $("dlg-invite").showModal();
  if (kind === "client" && invites.address) return makeCode();
  drawInvite();
}

// Makes the code of what the form asks for, and withdraws the one before it: two that are good at once are one too many.
async function makeCode() {
  const now = inviting;
  if (now.making) return void (now.again = true);
  now.making = true;
  now.why = "";
  drawInvite();
  let made = null;
  try {
    do {
      now.again = false;
      const { kind, person, name, minutes, tailnet, replace, address } = now;
      if (made) await withdraw(made.id);
      made = await call("POST", "/api/invites", { kind, person, name, minutes, tailnet, replace, address });
    } while (now.again && inviting === now);
  } catch (e) {
    now.why = e.message;
  }
  now.making = false;
  if (now.made) await withdraw(now.made.id);
  now.made = made;
  // Closed in the meantime.
  if (inviting !== now) return void (made && withdraw(made.id));
  if (made) {
    now.state = "open";
    now.ahead = made.now_ms - Date.now(); // the hub's clock counts
    now.long = made.expires_ms - made.now_ms;
  }
  drawInvite();
}
const withdraw = (id) => call("POST", `/api/invites/${encodeURIComponent(id)}/withdraw`, {}).catch(() => {});
const isOpen = (i) => i && i.made && i.state === "open";

// Every second while a code is there: how long it is still good; and every other one whether somebody took it.
async function tickInvite() {
  const now = inviting;
  const left = now.made.expires_ms - Date.now() - now.ahead;
  showLeft(left);
  if (left <= 0) {
    now.state = "over";
    return drawInvite();
  }
  now.tick = !now.tick;
  if (now.tick || now.asking) return;
  now.asking = true;
  const got = await call("GET", "/api/invites").catch(() => null);
  now.asking = false;
  const it = got && got.invites.find((i) => i.id === (now.made || {}).id);
  if (inviting !== now || !it || it.state === "open") return;
  now.state = it.state;
  now.taken = it;
  if (it.state === "taken") await load(); // with the seal and the credentials of who came
  drawInvite();
}
function showLeft(left) {
  const s = Math.max(0, Math.ceil(left / 1000)), late = s < 60;
  const text = s < 60 ? `${s} s` : s < 600 ? `${Math.floor(s / 60)} min ${s % 60} s` : s < 5400 ? `${Math.floor(s / 60)} min` : `${Math.floor(s / 3600)} h ${Math.floor((s % 3600) / 60)} min`;
  $("invite-left").textContent = text;
  $("invite-run").style.width = `${Math.min(100, (100 * left) / inviting.long)}%`;
  $("invite-run").parentElement.classList.toggle("late", late);
  $("invite-left").parentElement.classList.toggle("late", late);
}

function drawInvite() {
  const now = inviting, at = document.activeElement && document.activeElement.name;
  if (!now) return;
  const d = $("dlg-invite"), machine = now.kind === "machine";
  const set = (key, redo) => (e) => {
    now[key] = e.target.type === "checkbox" ? e.target.checked : key === "minutes" ? Number(e.target.value) : e.target.value.trim();
    if (redo) makeCode();
  };
  const plate = (...of) => el("div", { class: "plate none" }, ...of);
  const foot = (...of) => el("div", { class: "actions-row" }, ...of);
  const done = (word = "done") => button(word, word, () => d.close(), "prompt does");
  const again = (word) => button(word, word, () => {
    Object.assign(now, { made: null, state: "open", taken: null });
    return makeCode();
  }, "prompt");
  const pick = (key, of, redo) => {
    const s = el("select", { name: key }, ...Object.entries(of).map(([v, text]) => el("option", { value: v, selected: String(now[key]) === v }, text)));
    s.onchange = set(key, redo);
    return s;
  };
  const type = (key, more, redo) => {
    const i = el("input", { name: key, autocomplete: "off", value: now[key], ...more });
    i.onchange = set(key, redo);
    if (!redo) i.oninput = set(key);
    return i;
  };
  const people = Object.fromEntries(all.people.filter((p) => !p.offboarded_ms).map((p) => [p.name, p.name]));
  const line = (word, of) => el("label", {}, el("span", {}, word), of);
  // For whom, how long, and with which key: in lines, as they are changed seldom.
  const settings = (redo) => el("div", { class: "set" },
    all.may.tokens ? line("for", pick("person", people, redo)) : null,
    machine ? null : line("name", type("name", { placeholder: "whoever joins says it", pattern: "[A-Za-z0-9_\\-]*" }, redo)),
    line("how long", pick("minutes", LONG, redo)),
    invites.tailnet && all.may.tokens ? line("tailnet's key", el("span", { class: "switch" }, now.tailnet ? "in the link" : "not in the link", Object.assign(el("input", { type: "checkbox", name: "tailnet", checked: now.tailnet }), { onchange: set("tailnet", redo) }))) : null);
  const key = now.tailnet ? el("p", { class: "dim" }, "For whoever is on no network that has the hub. This key goes on after the invite is over.") : null;
  const words = now.why.replace("there is a node", "there is a machine");
  const why = now.why ? el("p", { class: "wrong", role: "alert" }, `${words[0].toUpperCase()}${words.slice(1)}.`) : null;
  const kinds = el("div", { class: "kinds", role: "radiogroup", "aria-label": "whom to invite" }, ...[["client", "a phone, a laptop"], ["machine", "a machine"], ...(me.may.people ? [["person", "a person"]] : [])].map(([k, word]) =>
    Object.assign(el("button", { type: "button", role: "radio", "aria-checked": String(k === now.kind) }, word), { onclick: () => {
      if (k === now.kind) return;
      d.close();
      if (k === "person") open("dlg-onboard");
      else invite(k);
    } })));
  const where = invites.address ? null : el("label", { class: "field" }, el("span", {}, "where is this hub reached?"), type("address", { placeholder: "http://hub:7700", inputmode: "url" }), el("p", { class: "dim" }, `The hub does not know its own address: as that ${machine ? "machine" : "device"} reaches it.`));

  let left, right, end, title = "invite", tabs = kinds;
  if (now.state === "taken") {
    const it = now.taken, its = all.tokens.filter((t) => it.credentials.includes(t.id));
    left = plate(badge(machine ? "machine" : "client", it.taken_as, 96), el("strong", {}, it.taken_as));
    right = [
      el("p", { class: "got" }, "taken, just now"),
      el("dl", {}, fact("as", it.taken_as), fact("whose", it.person), fact("from", it.taken_from || "–")),
      el("p", {}, "The link is worth nothing now."),
      el("p", {}, "Not the one you meant? Revoke it: it can no longer reach the hub, at once."),
    ];
    end = foot(its.length ? button(`revoke ${it.taken_as}`, "revoking", async () => {
      for (const t of its) await call("POST", `/api/tokens/${encodeURIComponent(t.id)}/revoke`, {});
      d.close();
      toast(`${it.taken_as} is revoked.`);
    }, "end") : null, el("span", { class: "spacer" }), machine ? null : again("another"), done());
    tabs = null;
  } else if (now.state !== "open") {
    left = plate(el("strong", {}, now.state === "over" ? "it ran out" : "withdrawn"), el("span", {}, "nobody took it"));
    right = [el("p", {}, "This link lets nobody in any more.")];
    end = foot(el("span", { class: "spacer" }), again("another, the same"), done());
    tabs = null;
  } else if (now.made) {
    const { side, path } = now.made.qr;
    const link = el("code", {}, now.made.link);
    const copy = button("copy", "copied", () => navigator.clipboard.writeText(now.made.link).then(() => new Promise((r) => setTimeout(r, 1200)), () => {
      getSelection().selectAllChildren(link);
      throw new Error("Copy the marked link.");
    }), "prompt row");
    left = el("div", { class: "plate" }, draw("svg", { class: "qr", role: "img", "aria-label": "the link as a QR code", viewBox: `-4 -4 ${side + 8} ${side + 8}`, "shape-rendering": "crispEdges" }, draw("path", { d: path })));
    right = [
      el("div", { class: "clock" }, el("span", {}, "good for"), el("b", { id: "invite-left" })),
      el("div", { class: "run" }, el("i", { id: "invite-run" })),
      el("div", { class: "secret" }, link, copy),
      machine ? el("p", {}, "On that machine: ", el("code", {}, "saarthi join"), ", and paste the link when it asks. As an argument, everybody on that machine could read it.")
        : el("p", {}, "Scan it with the phone's camera: the app there has to be 0.31 or newer. On a computer: ", el("code", {}, "saarthi join"), ", and paste the link."),
      el("p", { class: "dim" }, "Whoever has this link first is in. It is shown this once."),
      machine ? null : settings(true), machine ? key : key || el("p", { class: "dim" }, "A change makes a new code, and this one ends."), why,
    ];
    title = machine ? `invite the machine ${now.name}` : "invite";
    if (machine) tabs = null;
    end = foot(button("leave it open", "one moment", () => {
      now.keep = true;
      d.close();
    }, "prompt"), el("span", { class: "spacer" }), el("span", { class: "dim" }, "closed, it is withdrawn"), done("close"));
  } else {
    const waits = now.making, first = machine ? "its name first" : "its address first";
    left = plate(waits ? el("span", { class: "making", "aria-hidden": "true" }) : null, el("strong", {}, waits ? "making the code" : now.why && !machine ? "no code" : first), el("span", {}, waits ? "one moment" : "then the code stands here"));
    const taken = now.why.includes("already");
    right = machine ? [
      el("p", {}, "It runs sessions. ", el("code", {}, "saarthi"), ` there acts for ${now.person}, but does no admin work.`),
      el("label", { class: "field" }, el("span", {}, "the machine's name"), type("name", { placeholder: "box", required: true, pattern: "[A-Za-z0-9_\\-]+" }), why),
      taken || now.replace ? el("div", { class: "place" }, el("label", { class: "toggle" }, Object.assign(el("input", { type: "checkbox", name: "replace", checked: now.replace }), { onchange: set("replace") }), ` in place of the ${now.name} there is`),
        el("p", { class: "dim" }, "Its sessions and history stay. Its old credentials end when the new ones are first used.")) : null,
      where, settings(false), key,
    ] : [el("p", {}, "It may do what its person may."), where, settings(false), key, why];
    end = foot(el("span", { class: "spacer" }), button("cancel", "cancel", () => d.close(), "prompt"), button("make the code", "one moment", () => {
      if (machine && !now.name) throw new Error("Name the machine first.");
      return makeCode();
    }, "prompt does"));
  }
  d.replaceChildren(...[el("div", { class: "head" }, el("h2", {}, title)), tabs, el("div", { class: "beside" }, left, el("div", {}, ...right.filter(Boolean))), end].filter(Boolean));
  if (isOpen(now)) showLeft(now.made.expires_ms - Date.now() - now.ahead);
  const back = at && d.querySelector(`[name="${at}"]`);
  (back || d.querySelector("input:not([type=checkbox])") || d.querySelector(".does")).focus({ preventScroll: true });
}

function wireInvites() {
  setInterval(() => isOpen(inviting) && act(tickInvite), 1000);
  $("dlg-invite").addEventListener("close", () => {
    const now = inviting;
    inviting = null;
    act(async () => {
      if (isOpen(now) && !now.keep) await withdraw(now.made.id);
      await load();
    });
  });
  // The page that goes away takes its code with it.
  addEventListener("pagehide", () => {
    if (isOpen(inviting)) fetch(`/api/invites/${encodeURIComponent(inviting.made.id)}/withdraw`, { method: "POST", headers: { "content-type": "application/json" }, body: "{}", keepalive: true });
  });
}

// The invites under the act that makes them: the open ones, and those that were used or are over behind one line. Nothing
// where there never was one.
function invited(view, kind) {
  const box = $(`${view}-invites`), its = invites ? invites.invites.filter((i) => i.kind === kind) : [], now = invites ? invites.now_ms : 0;
  const open_ = its.filter((i) => i.state === "open"), past = its.filter((i) => i.state !== "open"), id = `past ${view}`;
  box.hidden = !its.length;
  if (!its.length) return;
  const thing = kind === "machine" ? "a machine" : "a device";
  const by = (i) => (i.by === "hub:socket" ? "on the hub's own machine" : i.by === `Saarthi::Person::"${me.person}"` ? "by you, on this page" : i.by.startsWith("Saarthi::Person") ? `by ${short(i.by).replace("Person ", "")}, on this page` : `by ${short(i.by).replace("Client ", "client:")}`);
  const row = (cls, sign, name, more, what, sub, time, end) => el("div", { class: `invite ${cls}` }, sign, el("strong", {}, name, more ? el("small", {}, more) : null), el("span", {}, what, sub ? el("small", {}, sub) : null), el("span", { class: "time" }, time), end || el("span"));
  const lines = open_.map((i) => {
    const ring = el("i", { class: "ring", "aria-hidden": "true" }), left = i.expires_ms - now;
    ring.style.setProperty("--part", `${Math.min(100, (100 * left) / (i.expires_ms - i.created_ms))}%`);
    return row("", ring, i.name || thing, `for ${i.person}`, i.name ? (i.replaces ? "in place of the one there is" : thing) : "its name is for whoever joins", by(i), left < 60000 ? "under a minute left" : `${until(i.expires_ms, now)} left`,
      button("withdraw", "withdrawing", async () => {
        await call("POST", `/api/invites/${encodeURIComponent(i.id)}/withdraw`, {});
        await load();
      }, "prompt row"));
  });
  const over = past.map((i) => i.state === "taken"
    ? row("past", el("i", { class: "sign ok" }), i.taken_as, null, `taken as ${thing} of ${i.person}'s, from ${i.taken_from || "an address not known"}`, null, ago(i.taken_ms, now))
    : row("past gone", el("i", { class: "sign" }), i.name || thing, null, `${i.state === "withdrawn" ? "withdrawn" : "ran out"}, nobody took it`, null, ago(i.created_ms, now)));
  const more = past.length ? el("button", { type: "button", class: "past-line", "aria-expanded": String(opened.has(id)) }, `${past.length} that ${past.length === 1 ? "was used, or is" : "were used, or are"} over`) : null;
  if (more) more.onclick = () => {
    if (!opened.delete(id)) opened.add(id);
    glide(box, () => invited(view, kind));
  };
  box.replaceChildren(...[el("div", { class: "head" }, el("h2", {}, "invites"), el("span", {}, `${open_.length} open`)), ...lines, more, ...(opened.has(id) ? over : [])].filter(Boolean));
}

// ---- Claude accounts ----

// How a window stands: what is used of it, when it starts anew, and where it will be then if it goes on as it has. Before a
// tenth of it is over nothing is said of that.
function windowOf(w, name, hours) {
  const pct = w && w[`${name}_pct`], resets = w && w[`${name}_resets_s`] * 1000, now = Date.now();
  if (pct === null || pct === undefined) return { pct: null, line: "not heard yet", kind: "" };
  if (!resets) return { pct, line: "", kind: "" };
  if (resets < now) return { pct: 0, line: `began anew ${ago(resets, now)}`, kind: "" };
  const long = hours * 3600000, over = w.time_ms - (resets - long), left = until(resets, now);
  if (pct >= 100) return { pct, line: `back in ${left}`, kind: "bad" };
  const then = over > long / 10 ? (pct * long) / over : null;
  if (then >= 100) {
    const full = w.time_ms + ((100 - pct) * over) / pct;
    return { pct, then, line: full > now ? `full in ${until(full, now)}` : "full about now", kind: "attention", left };
  }
  return { pct, then, line: `${left} left`, kind: "", left };
}
// The rim of the wheel, filled as far as the five hours are used: it says that and nothing else.
function dial(w) {
  const part = Math.min(w.pct || 0, 100) / 100, round = 2 * Math.PI * 47;
  return draw("svg", { class: `dial ${w.kind}`, width: 40, height: 40, viewBox: "-50 -50 100 100", "aria-hidden": "true" },
    draw("use", { href: "#spokes", x: -50, y: -50, width: 100, height: 100 }), draw("circle", { r: 47, class: "rim" }),
    draw("circle", { r: 47, class: "gone", transform: "rotate(-90)", "stroke-dasharray": `${(part * round).toFixed(1)} ${round.toFixed(1)}` }));
}
const windowText = (w) => el("span", {}, said(w.pct === null ? "–" : `${Math.round(w.pct)}%`, w.kind), el("span", { class: `sub ${w.kind}` }, w.line || "\u00a0"));

function claude() {
  const now = Date.now();
  $("no-key").hidden = !!all.secrets_key;
  $("claude-open").disabled = !all.secrets_key;
  $("claude-open").title = all.secrets_key ? "" : "The hub has no secrets key";
  const live = all.accounts.filter((c) => !c.revoked_ms);
  const of = new Map(live.map((c) => {
    const s = (stands && stands.accounts[c.name]) || {};
    return [c.name, { ...s, five: windowOf(s.windows, "five_hour", 5), seven: windowOf(s.windows, "seven_day", 168) }];
  }));
  sums(live, of);
  const rows = all.accounts.flatMap((c) => {
    const tr = el("tr", { class: c.revoked_ms ? "gone" : "" }, badgeCell("account", c.name, 40, !!c.revoked_ms), nameCell(c.name, whoseAccount(c)));
    if (c.revoked_ms) {
      tr.append(td({ "data-but": 2, title: c.revoked_by || "" }, `revoked ${ago(c.revoked_ms, now)}`));
      return [tr];
    }
    const s = of.get(c.name), file = c.bootstrap ? " It stays revoked until the token file has another token under this name." : "";
    // A key has no windows, and one that never comes is not "not heard yet".
    if (c.kind === "api-key") s.five = s.seven = { pct: null, line: "has no window", kind: "" };
    tr.append(td({}, el("div", { class: "of-window" }, dial(s.five), windowText(s.five))), td({ class: "wide" }, windowText(s.seven)), worthCell(usedOf("account", c.name)));
    const then = (w) => (w.then ? `${Math.round(w.then)}% at this pace` : "too early to say");
    const key = c.kind === "api-key";
    const expires = s.expires_ms ? said(`in ${until(s.expires_ms, now)}`, s.expires_ms - now < 30 * DAY ? "attention" : "", when(s.expires_ms)) : "–";
    return opens(`account ${c.name}`, tr,
      el("dl", {},
        el("div", { class: "phone" }, el("dt", {}, "7 days"), el("dd", {}, windowText(s.seven))),
        ...(key ? [fact("at", c.provider)] : [
          fact("5 h at its reset", then(s.five)),
          fact("7 d at its reset", then(s.seven)),
          fact("heard", s.windows ? ago(s.windows.time_ms, now) : "never"),
        ]),
        fact("running now", String(runs("account", c.name) || "nothing")),
        fact("usual on", (s.usual_on || []).join(", ") || "no machine"),
        fact("starts on", s.model || (key ? "its first model" : "Claude's own choice")),
        fact(key ? "key expires" : "token expires", expires),
        fact("added", c.bootstrap ? said("from the file", "", "from the accounts file") : ago(c.created_ms, now))),
      ...quotasOf(c.name, s.may_set_quotas),
      ...useOf("account", c.name, s.shared ? ["model", "node"] : ["model", "person", "node"]),
      doing(s.may_share ? button("share it", "one moment", () => askShare(c.name)) : null, s.may_set_quotas ? button("set a quota", "one moment", () => askQuota(c.name)) : null, me.may.tokens ? ending("revoke", `Revoke ${c.name}? The hub stops relaying under this account now.${file}`, "revoking", "keep it", async () => {
        await call("POST", `/api/accounts/${encodeURIComponent(c.name)}/revoke`, {});
        await load();
        toast(`${c.name} is revoked.`);
      }) : null));
  });
  fill("claude-rows", rows, "claude-empty", "No Claude accounts.");
}

// ---- Quotas (ADR-0111): whose an account's week was, and how far each quota is ----

// What a quota runs over: what it is called over its lines, in the form, and in a sentence.
const PERIODS = {
  seven_day: ["7 days", "% of its 7 days", "7 days"],
  five_hour: ["5 hours", "% of its 5 hours", "5 hours"],
  day: ["tokens today", "million fresh tokens a day", "fresh tokens a day"],
  week: ["tokens this week", "million fresh tokens a week", "fresh tokens a week"],
  month: ["tokens this month", "million fresh tokens a month", "fresh tokens a month"],
};
const ofWindow = (q) => q.period === "seven_day" || q.period === "five_hour";
const anew = (ms) => (ms ? `anew ${new Date(ms).toLocaleString("en-GB", ms - Date.now() < 6 * DAY ? { weekday: "short", hour: "2-digit", minute: "2-digit" } : { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" }).replace(",", "")}` : "");
// So much of what it measures; a part of a percent is left out, as the account says none.
const much = (q, n) => (ofWindow(q) ? `${Math.floor(n)}%` : n ? amount(n) : "0");
const whom = (q) => (q.person ? (q.person === me.person ? ["you", ""] : [q.person, "person"]) : q.client ? [q.client, "client"] : q.value === null ? [`no ${q.label}`, ""] : [q.value, q.label]);

// The same in a sentence, where "no project may use 8%" would say that none may.
const subject = (q) => (q.label && q.value === null ? `sessions without a ${q.label}` : whom(q)[0]);

// How it stands: in a word and its colour.
function stateOf(q) {
  if (ofWindow(q) && !q.until_ms) return ["not heard yet", ""];
  if (q.used >= q.most) return q.warns ? ["used up, only warns", "attention"] : ["used up, refuses", "bad"];
  if (q.used >= 0.8 * q.most) return ["nearly used up", "attention"];
  return [q.warns ? "only warns" : "", ""];
}

// Full at the quota's own end; what went over is past the mark.
function quotaBar(q) {
  const [, kind] = stateOf(q), full = Math.max(q.most, q.used), x = (v) => `${((100 * v) / full).toFixed(2)}%`;
  return draw("svg", { "aria-hidden": "true" },
    draw("line", { x1: 0, x2: "100%", y1: 15.5, y2: 15.5, stroke: "var(--theme-text-soft)" }),
    draw("rect", { x: 0, y: 8, height: 7, width: x(q.used), fill: `var(--theme-${kind || "run"})` }),
    draw("line", { x1: x(q.most), x2: x(q.most), y1: 4, y2: 16, stroke: "var(--theme-text)", "stroke-width": 2 }));
}

function quotaLine(q, may) {
  const [word, kind] = stateOf(q), [who, what] = whom(q);
  return el("div", { class: "quota" },
    el("span", { class: "whom", title: who }, who, what ? el("small", {}, what) : null), quotaBar(q),
    el("span", { class: "much" }, el("b", {}, much(q, q.used)), `, may use ${much(q, q.most)}`),
    el("span", { class: `state ${kind}` }, kind === "bad" ? el("i", {}) : null, word || "\u00a0"),
    may ? button("change", "one moment", () => askQuota(q.account, q)) : el("span", {}));
}

// The week in the order of who used most of it. What is no project's is named as what it is, and stands at the end.
function weekOf(w) {
  const colours = ["text", "run-dot", "run-mid", "run-bright", "text-soft"];
  const of = w.projects.map((p) => [p.name ?? "no project", p.used]);
  const rest = of.splice(colours.length).reduce((a, [, n]) => a + n, 0);
  const parts = [
    ...of.map(([name, n], i) => [name, n, colours[i]]),
    [`${w.projects.length - colours.length} more projects`, rest, "text-dim"],
    ["others", w.others, "rule-strong"],
    ["no session the hub knows", w.unknown, "rule-strong"],
    ["elsewhere", w.elsewhere, "rule-strong"],
  ].filter(([, n]) => n >= 0.05);
  // By its properties, as the page's policy lets no element have a style in its text.
  const part = (colour, width = "") => {
    const i = el("i");
    i.style.background = `var(--theme-${colour})`;
    i.style.width = width;
    return i;
  };
  const says = (n) => (n < 1 ? "<1%" : `${Math.floor(n)}%`); // as the quotas say it
  return [
    el("div", { class: "mix", "aria-hidden": "true" }, ...parts.map(([, n, c]) => part(c, `${n}%`))),
    el("div", { class: "key" }, ...parts.map(([name, n, c]) => el("span", {}, part(c), name, el("b", {}, says(n))))),
  ];
}

const cap = (a, b = "", c = "") => el("div", { class: "cap" }, el("b", {}, a), el("span", {}, b), el("span", {}, c));

function quotasOf(name, may) {
  const its = ((stands && stands.quotas) || []).filter((q) => q.account === name), with_ = sharedWith(name);
  if (!its.length && !with_.length) return [];
  const out = el("div", { class: "quotas" });
  const week = stands.windows.find((w) => w.account === name && w.week), { shared, may_share } = stands.accounts[name] || {};
  if (week) out.append(cap("7 days", `${Math.round(week.used)}% used, ${shared ? "and by whom" : "by project"}`, anew((its.find((q) => q.period === "seven_day") || {}).until_ms)), ...weekOf(week));
  if (with_.length) out.append(cap("shared with", with_.every((p) => !p.quota || p.quota.period === "seven_day") ? "of the 7 days, each to their own end" : "each to their own end"), ...with_.map((p) => shareLine(name, p, may_share)));
  for (const [period, [title]] of Object.entries(PERIODS)) {
    const of = its.filter((q) => q.period === period && !with_.some((p) => p.quota === q)).sort((a, b) => b.used / b.most - a.used / a.most);
    if (!of.length) continue;
    const token = !ofWindow(of[0]);
    out.append(cap(token ? "tokens" : "quotas", token ? title.replace("tokens ", "") : period === "seven_day" ? "of the 7 days, each to its own end" : "of the 5 hours, each to its own end", token || period === "five_hour" || !week ? anew(of[0].until_ms) : ""),
      ...of.map((q) => quotaLine(q, may)));
  }
  const unread = stands.unread[name];
  if (unread) out.append(el("p", {}, `${plural(unread, "answer")} of the last 32 days could not be read and ${unread === 1 ? "is" : "are"} not counted.`));
  if (its.some((q) => ofWindow(q) && q.most < 5)) out.append(el("p", {}, "The account says whole percents, so a quota under 5% is held only roughly."));
  return [out];
}

// How many of an account's quotas hold something up, beside whose it is.
function spentOf(name) {
  const n = ((stands && stands.quotas) || []).filter((q) => q.account === name && stateOf(q)[1] === "bad").length;
  return n ? el("b", { class: "bad" }, `${plural(n, "quota")} used up`) : null;
}

// Whose an account is; to somebody that it is only shared with, how much of it is theirs beside that.
function whoseAccount(c) {
  const mine = stands && stands.quotas.find((q) => q.account === c.name && q.person === me.person);
  if (((stands && stands.accounts[c.name]) || {}).shared) return `${c.person}'s${mine ? `, you ${much(mine, mine.used)} of ${much(mine, mine.most)}` : ", shared with you"}`;
  const n = (c.shared_with || []).length, more = spentOf(c.name) || (n && !c.revoked_ms ? `shared with ${n}` : null);
  return more ? el("span", {}, personOf(c.person, ","), " ", more) : personOf(c.person);
}

// ---- Sharing (ADR-0113): one line for each person, with how much of it they have ----

// With whom an account is shared: each with the quota that holds them, what they used of the week where that is counted, and
// how many of their sessions run under it now.
function sharedWith(name) {
  const c = all.accounts.find((c) => c.name === name), now = (stands && stands.accounts[name]) || {};
  if (!c || now.shared) return [];
  const week = stands.windows.find((w) => w.account === name && w.week);
  return (c.shared_with || []).map((person) => ({
    person, now: (now.under || {})[person] || 0,
    quota: Object.keys(PERIODS).map((p) => stands.quotas.find((q) => q.account === name && q.person === person && q.period === p)).find(Boolean),
    used: week ? (week.people.find((p) => p.name === person) || { used: 0 }).used : null,
  }));
}

function shareLine(account, { person, now, quota: q, used }, may) {
  const [word, kind] = q ? stateOf(q) : ["", ""];
  // Who may use all of it has no end of their own: the line is the whole week.
  const open = () => draw("svg", { "aria-hidden": "true" },
    draw("line", { x1: 0, x2: "100%", y1: 15.5, y2: 15.5, stroke: "var(--theme-text-soft)", "stroke-dasharray": "2 4" }),
    draw("rect", { x: 0, y: 8, height: 7, width: `${Math.min(100, used || 0)}%`, fill: "var(--theme-run)" }));
  return el("div", { class: "quota" },
    el("span", { class: "whom", title: person }, badge("person", person, 20), person), q ? quotaBar(q) : open(),
    el("span", { class: "much" }, ...(q ? [el("b", {}, much(q, q.used)), `, may use ${much(q, q.most)}`] : used === null ? ["may use all"] : [el("b", {}, `${Math.floor(used)}%`), ", may use all"])),
    el("span", { class: `state ${kind}` }, kind === "bad" ? el("i", {}) : null, word || (now ? `${plural(now, "session")} now` : "nothing now")),
    may ? button("change", "one moment", () => askShare(account, person, q)) : el("span", {}));
}

// The form that shares an account, or changes how much somebody has of it. An admin picks from the people; anybody else
// writes a name, as they are told of nobody.
function askShare(account, person = "", q = null) {
  const d = open("dlg-share"), f = d.querySelector("form").elements, c = all.accounts.find((c) => c.name === account);
  const names = me.may.people ? all.people.filter((p) => !p.offboarded_ms && p.name !== c.person && !(c.shared_with || []).includes(p.name)).map((p) => p.name) : null;
  $("share-people").replaceChildren(names ? el("select", { name: "person", required: true }, ...names.map((n) => new Option(n, n))) : el("input", { name: "person", required: true, autocomplete: "off", placeholder: "their name on this hub" }));
  $("share-whom").hidden = !!person;
  if (person) $("share-people").replaceChildren(el("input", { type: "hidden", name: "person", value: person }));
  f.period.replaceChildren(...Object.entries(PERIODS).map(([k, [, text]]) => new Option(text, k)));
  f.account.value = account;
  f.id.value = q ? q.id : "";
  f.is.value = person ? "shared" : "";
  // An API key has no windows.
  f.period.value = q ? q.period : c.kind === "api_key" ? "month" : "seven_day";
  f.most.value = q ? (ofWindow(q) ? q.most : q.most / 1e6) : c.kind === "api_key" ? 2 : 20;
  f.much.value = person && !q ? "all" : "most";
  $("share-title").textContent = person ? `${account}, shared with ${person}` : `share ${account}`;
  $("share-does").textContent = person ? "change it" : "share it";
  $("share-does").disabled = !!names && !person && !names.length;
  $("share-ends").hidden = !person;
  shareSays();
}

function shareAsked() {
  const f = $("dlg-share").querySelector("form").elements;
  const q = { id: f.id.value, account: f.account.value, client: "", label: "", value: null, person: f.person.value.trim(), period: f.period.value, warns: false };
  q.most = Number(f.most.value) * (ofWindow(q) ? 1 : 1e6);
  q.zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  return { q, all: f.much.value === "all", is: !!f.is.value };
}

function shareSays() {
  const d = $("dlg-share"), { q, all: whole, is } = shareAsked(), who = q.person || "They";
  for (const l of d.querySelectorAll(".line")) l.classList.toggle("on", l.querySelector("[type=radio]").checked);
  const good = whole || (q.most > 0 && (!ofWindow(q) || q.most <= 100));
  const n = ofWindow(q) ? `${+q.most.toFixed(1)}% of the ${PERIODS[q.period][2]}` : `${amount(q.most)} ${PERIODS[q.period][2]}`;
  const may = !good ? "Say how much." : whole ? `${who} may use all of it, and what you run under it stops with it.` : `At ${n} ${q.person || "they"} get${q.person ? "s" : ""} no more answers until that starts anew, or you raise it.`;
  const now = sharedWith(q.account).find((p) => p.person === q.person);
  if ($("share-does").disabled) return $("share-says").replaceChildren(el("p", {}, `Everybody on this hub has ${q.account} already.`));
  $("share-says").replaceChildren(...(is
    ? [el("p", {}, `${who} has ${now && now.now ? plural(now.now, "session") : "no session"} under ${q.account} now. ${may}`)]
    : [el("p", {}, `${who} can run sessions under ${q.account} from now, on machines of their own. ${may}`), el("p", {}, `${who} see${q.person ? "s" : ""} how full ${q.account} is, and nothing of what you use it for.`)]));
}

// The form for a new quota on an account, or for one that there is.
async function askQuota(account, q = null) {
  const { projects } = await call("GET", "/api/projects");
  const d = open("dlg-quota"), f = d.querySelector("form").elements;
  const names = [...new Set([...(q && q.label === "project" && q.value !== null ? [q.value] : []), ...projects])];
  const clients = [...new Set([...(q && q.client ? [q.client] : []), ...all.tokens.filter((t) => t.kind === "client" && !t.revoked_ms).map((t) => t.name)])];
  f.project.replaceChildren(...names.map((n) => new Option(n, n)));
  f.client.replaceChildren(...clients.map((n) => new Option(n, n)));
  f.period.replaceChildren(...Object.entries(PERIODS).map(([k, [, text]]) => new Option(text, k)));
  const people = [...new Set([...(q && q.person ? [q.person] : []), ...(me.may.people ? all.people.filter((p) => !p.offboarded_ms).map((p) => p.name) : [me.person, ...((all.accounts.find((c) => c.name === account) || {}).shared_with || [])])])];
  f.person.replaceChildren(...people.map((n) => new Option(n, n)));
  for (const [kind, of] of [["project", names], ["client", clients]]) d.querySelector(`[name=whom][value=${kind}]`).disabled = !of.length;
  f.account.value = account;
  f.id.value = q ? q.id : "";
  f.whom.value = !q ? (names.length ? "project" : "without") : q.person ? "person" : q.client ? "client" : q.label !== "project" ? "label" : q.value === null ? "without" : "project";
  if (q && q.person) f.person.value = q.person;
  else if (q && q.client) f.client.value = q.client;
  else if (q && q.label === "project" && q.value !== null) f.project.value = q.value;
  else if (q && q.label !== "project") f.label.value = q.value === null ? q.label : `${q.label}=${q.value}`;
  if (q) f.period.value = q.period;
  f.most.value = q ? (ofWindow(q) ? q.most : q.most / 1e6) : 30;
  f.then.value = q && q.warns ? "warn" : "refuse";
  $("quota-title").textContent = q ? `the quota of ${subject(q)} on ${account}` : `a quota on ${account}`;
  $("quota-does").textContent = q ? "change it" : "set it";
  $("quota-remove").hidden = !q;
  quotaSays();
}

// What the form asks for, or what is wrong with it.
function quotaAsked() {
  const f = $("dlg-quota").querySelector("form").elements;
  const [key, ...value] = f.label.value.trim().split("=");
  const of = {
    project: { label: "project", value: f.project.value }, without: { label: "project", value: null }, client: { client: f.client.value },
    person: { person: f.person.value },
    label: { label: key, value: value.length ? value.join("=") : null },
  }[f.whom.value];
  const q = { id: f.id.value, account: f.account.value, client: "", person: "", label: "", value: null, ...of, period: f.period.value, warns: f.then.value === "warn" };
  q.most = Number(f.most.value) * (ofWindow(q) ? 1 : 1e6);
  q.zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  return q;
}
function quotaSays() {
  const d = $("dlg-quota"), q = quotaAsked(), who = subject(q);
  for (const l of d.querySelectorAll(".line")) l.classList.toggle("on", l.querySelector("[type=radio]").checked);
  const [, , of] = PERIODS[q.period], n = (x) => (ofWindow(q) ? `${+x.toFixed(1)}%` : amount(x));
  const good = q.most > 0 && (!ofWindow(q) || q.most <= 100) && (q.person || q.client || q.label);
  $("quota-says").textContent = !good ? "Say whom it counts, and how much." :
    `${q.person === me.person ? "You" : who} may use ${n(q.most)} ${ofWindow(q) ? `of ${q.account}'s` : "of its"} ${of}. At ${n(q.most * 0.8)} you are told. ${q.warns ? "Used up, you are told again, and it goes on." : "Used up, nothing more of it is answered until that starts anew, or you raise it."}${q.person ? ` It counts all that is for ${q.person === me.person ? "you" : q.person}: by phone and terminal, by an app, and by what their agents start, on every machine.` : ""}`;
}

// Over the accounts: the window that is nearest its end, and what all of them did.
function sums(live, of) {
  const windows = live.flatMap((c) => [["5 h", of.get(c.name).five], ["7 d", of.get(c.name).seven]].filter(([, w]) => w.pct !== null).map(([long, w]) => ({ ...w, long, name: c.name })));
  const worst = windows.sort((a, b) => Math.max(b.pct, b.then || 0) - Math.max(a.pct, a.then || 0))[0];
  const everyone = used && used.used.all && used.used.all[""], { week = {}, month = {} } = everyone || {};
  const running = live.map((c) => [c.name, runs("account", c.name)]).filter(([, n]) => n);
  const figure = (label, value, line, kind = "") => el("div", {}, el("span", {}, label), el("b", { class: kind }, value || "\u00a0"), el("span", { class: kind }, line || "\u00a0"));
  $("claude-sum").replaceChildren(
    figure("nearest its end", worst ? `${Math.round(worst.pct)}%` : "–", worst ? `${worst.name}, ${worst.long}: ${worst.line}` : "no window heard yet", worst && worst.kind),
    figure("worth, 7 days", used && dollars(week.cost), used && `${dollars(month.cost)} in 30 days`),
    figure("worked, 7 days", used && worked(week.active_ms), used && `${plural(week.turns || 0, "turn")} in ${plural(week.sessions || 0, "session")}`),
    figure("running now", String(running.reduce((n, [, r]) => n + r, 0)), running.map(([name, n]) => `${name} ${n}`).join(", ") || "nothing"));
}

// ---- Policies ----

function policies() {
  const p = pol;
  $("bootstrap-what").textContent = p.bootstrap_source;
  $("bootstrap-source").textContent = `Read from ${p.bootstrap_source}.`;
  $("bootstrap-text").textContent = p.bootstrap;
  $("always-text").textContent = p.always;
  $("stored-list").replaceChildren(
    ...p.stored.map((s) =>
      el("li", {},
        el("button", { type: "button", "aria-current": s.id === editing ? "true" : undefined, onclick: () => editPolicy(s) },
          el("strong", {}, s.id), el("span", {}, `${ago(s.updated_ms)}, ${short(s.updated_by)}`)))),
  );
  $("no-stored").hidden = p.stored.length > 0;
  // Nothing open yet: a new one for an editor, else the editor stays shut.
  if (editing === null && $("policy-edit").hidden && p.may_edit) editPolicy(null, false);
  const t = $("try");
  t.elements.draft.disabled = !p.may_edit || $("policy-edit").hidden;
  const action = t.elements.action;
  const picked = action.value;
  action.replaceChildren(...p.actions.map((a) => new Option(a, a)));
  if (picked) action.value = picked;
  suggest("try-pids", t.elements.ptype.value);
  suggest("try-rids", t.elements.rtype.value);
}

// Opens a stored policy, or a new one with null, in the editor.
function editPolicy(s, focus = true) {
  const f = $("policy-edit");
  const edit = pol.may_edit;
  editing = s ? s.id : null;
  f.hidden = false;
  f.elements.id.value = s ? s.id : "";
  f.elements.id.readOnly = !!s || !edit;
  f.elements.text.value = s ? s.text : "";
  f.elements.text.readOnly = !edit;
  $("policy-edit-what").textContent = s ? s.id : "a new stored policy";
  $("policy-meta").textContent = s ? `set ${ago(s.updated_ms)} by ${short(s.updated_by)}` : "";
  $("policy-status").hidden = true;
  $("policy-delete").hidden = !(s && edit);
  for (const b of f.querySelectorAll("#policy-check, #policy-save")) b.hidden = !edit;
  $("try").elements.draft.disabled = !edit;
  $("bootstrap-card").hidden = $("always-card").hidden = true;
  for (const b of document.querySelectorAll("#stored-list button")) {
    if (s && b.querySelector("strong").textContent === s.id) b.setAttribute("aria-current", "true");
    else b.removeAttribute("aria-current");
  }
  if (focus) (s ? f.elements.text : f.elements.id).focus({ preventScroll: true });
}

function policyStatus(ok, text) {
  const s = $("policy-status");
  s.className = `status ${ok ? "passed" : "wrong"}`;
  s.textContent = text;
  s.hidden = false;
}

function draft() {
  const f = $("policy-edit");
  const id = f.elements.id.value.trim();
  return id ? { id, text: f.elements.text.value } : null;
}

function suggest(list, kind) {
  const ids = kind === "Hub" ? ["hub"] : (pol && pol.entities[kind]) || [];
  $(list).replaceChildren(...ids.map((i) => new Option(i, i)));
}

function verdict(label, r) {
  const by = r.reasons.map((x) => ({ always: `the hub's own ${x.policy}`, bootstrap: `bootstrap ${x.policy}` })[x.part] || `stored ${x.part} (${x.policy})`);
  const why = r.reasons.length ? `by ${by.join(", ")}` : r.allowed ? "" : "no policy permits it";
  return el("div", { class: `status ${r.allowed ? "passed" : "wrong"}` },
    el("strong", {}, r.allowed ? "allowed" : "refused"), ` ${label}${why ? ", " + why : ""}`,
    ...r.errors.map((e) => el("div", {}, e)));
}

function wirePolicies() {
  const t = $("try");
  t.elements.ptype.onchange = (e) => suggest("try-pids", e.target.value);
  t.elements.rtype.onchange = (e) => {
    suggest("try-rids", e.target.value);
    if (e.target.value === "Hub") t.elements.rid.value = "hub";
  };
  t.onsubmit = (e) => {
    e.preventDefault();
    act(async () => {
      const f = t.elements;
      const body = {
        principal: { type: f.ptype.value, id: f.pid.value.trim() },
        action: f.action.value,
        resource: { type: f.rtype.value, id: f.rid.value.trim() },
      };
      const ctx = f.context.value.trim();
      if (ctx) {
        try {
          body.context = JSON.parse(ctx);
        } catch {
          throw new Error("The context is not JSON.");
        }
      }
      if (f.draft.checked) {
        const d = draft();
        if (!d) throw new Error("Give the policy being edited an id first.");
        body.draft = d;
      }
      const r = await call("POST", "/api/policies/try", body);
      const out = $("try-result");
      out.replaceChildren(verdict("as it is now", r.now));
      if (r.draft) out.append(verdict("with the policy being edited", r.draft));
      out.hidden = false;
      out.scrollIntoView({ block: "nearest", behavior: "smooth" });
    });
  };
  $("policy-check").onclick = () => act(async () => {
    const d = draft();
    if (!d) throw new Error("Give the policy an id first.");
    const r = await call("POST", "/api/policies/check", d);
    policyStatus(r.fits, r.fits ? "It fits the schema, with every other policy." : r.error);
  });
  $("policy-new").onclick = () => editPolicy(null);
  $("policy-delete").onclick = () => {
    const id = editing;
    askHere($("policy-delete").parentElement, `Delete ${id}? It stops applying now, for every client and this page.`, "delete", "deleting", "keep it", async () => {
      await call("DELETE", `/api/policies/${encodeURIComponent(id)}`);
      editing = null;
      pol = await call("GET", "/api/policies");
      policies();
      toast(`${id} is deleted.`);
    });
  };
  $("policy-edit").onsubmit = (e) => {
    e.preventDefault();
    act(async () => {
      const d = draft();
      await call("PUT", `/api/policies/${encodeURIComponent(d.id)}`, { text: d.text });
      pol = await call("GET", "/api/policies");
      editPolicy(pol.stored.find((s) => s.id === d.id));
      policies();
      policyStatus(true, `Saved: ${d.id} is in force.`);
    });
  };
  $("bootstrap-show").onclick = () => {
    $("bootstrap-card").hidden = false;
    $("bootstrap-card").scrollIntoView({ block: "nearest" });
  };
  $("always-show").onclick = () => {
    $("always-card").hidden = false;
    $("always-card").scrollIntoView({ block: "nearest" });
  };
  $("always-hide").onclick = () => ($("always-card").hidden = true);
  $("bootstrap-hide").onclick = () => ($("bootstrap-card").hidden = true);
}

// ---- Refusals ----

function refusalList() {
  const now = seen ? seen.now_ms : Date.now();
  const q = $("refusals-filter").value.trim().toLowerCase();
  const rows = refusals
    .filter((r) => matches(q, r.principal, r.action, r.resource))
    .map((r) => el("tr", {}, timeCell(r.time_ms, now), td({}, named(r.principal)), td({}, el("strong", {}, r.action)), nameCell(named(r.resource), r.reason)));
  fill("refusals-rows", rows, "refusals-empty", q ? "Nothing matches." : "The policies have refused nothing.");
}

// ---- Projects (ADR-0117): what the work was for ----

// work: /api/work, the projects, what is of none and the rules; part: the sessions of the project that is open.
let work = null, part = null;
const picked = new Set(); // the sessions chosen on a project's page, by id
const NONE = "?none"; // the page of the sessions without one has no name

// Where the address says one is: the view, and on projects the project, null for the list of them.
function where() {
  const [, view, rest] = location.hash.match(/^#?\/?([^/?]*)(.*)$/s);
  if (view !== "projects" || !rest || rest === "/") return { view, of: null };
  if (rest === NONE) return { view, of: { none: true, name: "" } };
  try {
    return { view, of: { none: false, name: decodeURIComponent(rest.slice(1)) } };
  } catch {
    return { view, of: null }; // no address that this page made
  }
}
const toProject = (name) => `#/projects/${encodeURIComponent(name)}`;

// A name or a title is anybody's. What cannot be seen in it is said by its number, so that no two look alike by it and nothing
// turns the words round it; one that would look like nothing has marks round it. `whole` for a place that takes text alone.
// What joins two letters of a script that has such joins, or two signs into one, is a part of what is seen, and stays.
const JOINS = "\\p{Script=Devanagari}\\p{Script=Bengali}\\p{Script=Gurmukhi}\\p{Script=Gujarati}\\p{Script=Oriya}\\p{Script=Tamil}\\p{Script=Telugu}\\p{Script=Kannada}\\p{Script=Malayalam}\\p{Script=Sinhala}\\p{Script=Arabic}";
const SIGN = "\\p{Extended_Pictographic}[\\ufe0f\\u{1f3fb}-\\u{1f3ff}]?";
const UNSEEN = new RegExp([
  // With what stands before it, as Safari looks back wrongly at a sign of two halves.
  `[${JOINS}][\\u200c\\u200d](?=[${JOINS}])`, `${SIGN}(?:\\u200d${SIGN})*`,
  "(?<gone>[\\p{C}\\p{Zl}\\p{Zp}\\p{Default_Ignorable_Code_Point}\\u2800]|[^\\S ])",
].join("|"), "gu");
const plainly = (text) => {
  const seen = text.replace(UNSEEN, (c, ...more) => (more.at(-1).gone === undefined ? c : `‹${c.codePointAt(0).toString(16).toUpperCase().padStart(4, "0")}›`));
  return !seen.trim() || seen !== seen.trim() ? `"${seen}"` : seen;
};
const name_ = (text, attrs = {}) => el("bdi", { title: plainly(text), ...attrs }, plainly(text));

const since = (ms) => ago(ms, work.now_ms).replace(" ago", "");
const placeOf = (r) => r.remote || r.cwd;
const ruleOf = (r) => (!r.person ? "everybody's" : r.person === me.person ? "your sessions" : `${r.person}'s sessions`);
const signOf = (state) => (state === "ended" ? el("span") : el("i", { class: `state-sign is-${state}`, role: "img", "aria-label": { needs: "needs you", works: "works", ready: "ready" }[state] }));

// A line of a list that is laid out by itself: each part in a cell, with the part's class.
const line = (cls, ...parts) => el("tr", { class: `line ${cls}` }, ...parts.filter(Boolean).map((p) => td({ class: [...p.classList].filter((c) => ["wide", "mid", "end", "dim", "under-it"].includes(c)).join(" ") }, p)));
const lines = (...all) => el("table", { class: "lines" }, el("tbody", {}, ...all));

function nowSaid(p) {
  if (!p || (!p.needs && !p.works)) return el("span", { class: "dim" }, "–");
  const [state, n, word] = p.needs ? ["needs", p.needs, p.needs === 1 ? "needs you" : "need you"] : ["works", p.works, p.works === 1 ? "works" : "work"];
  return el("span", { class: `now ${p.needs ? "attention" : ""}` }, el("i", { class: `state-sign is-${state}`, "aria-hidden": "true" }), ` ${n} ${word}`);
}

function ruleLine(r, whole) {
  const others = Object.entries(r.others).map(([k, v]) => `${k}=${plainly(v)}`).join(" ");
  const gives = r.project === null ? el("span", { class: "dim" }, others) : el("span", {}, name_(r.project), others ? ` ${others}` : "");
  return line(`by-rule${whole ? " whole" : ""}`, el("b", {}, name_(placeOf(r)), r.node ? el("span", { class: "dim" }, `  on ${r.node}`) : null), whole ? gives : null,
    el("span", { title: r.set_by && !r.may ? `${r.set_by} set it for you` : undefined }, r.set_by && !r.may ? `by ${r.set_by}` : ruleOf(r)), el("span", { class: "dim end" }, plural(r.sessions, "session")), r.may ? button("change", "one moment", () => askRule({ was: r })) : el("span"));
}

// The first page: every project with a month on one scale, what is of none, and all the rules.
let older = false, everywhere = false;
function projects() {
  if (!work) return;
  const recent = work.projects.filter((p) => work.now_ms - p.last_ms < 30 * DAY), rest = work.projects.length - recent.length;
  document.querySelector('[data-count="projects"]').textContent = recent.length || "";
  $("rule-open").hidden = $("project-rule").hidden = !work.may.own && !work.may.everyone;
  const list = older ? work.projects : recent;
  const top = Math.max(0.01, ...list.flatMap((p) => (usedOf("project", p.name) || { days: [] }).days));
  const row = (p) => {
    const u = usedOf("project", p.name);
    return el("li", {}, el("a", { href: toProject(p.name) }, el("strong", {}, name_(p.name)), el("span", { class: "wide" }, chart(u ? u.days : [], 420, 40, top)), nowSaid(p),
      el("span", { class: "end wide" }, since(p.last_ms)), el("span", { class: "end" }, used ? dollars(u && u.week.cost) : "")));
  };
  $("project-list").replaceChildren(...list.map(row));
  $("project-head").hidden = !list.length;
  $("project-none").hidden = !!work.projects.length;
  $("project-older").hidden = !rest;
  $("project-older").textContent = older ? "hide those of before" : `${rest} more, not used in 30 days`;
  // What is of none, by where it began.
  const few = everywhere ? work.places : work.places.slice(0, 8), cost = usedOf("project", "");
  $("places-head").hidden = $("places").hidden = !work.places.length;
  $("places-all").textContent = `${plural(work.none, "session")}${cost ? `, ${dollars(cost.week.cost)} in 7 days` : ""}`;
  $("places").replaceChildren(lines(...few.map((g) => line("of-place", el("b", {}, name_(g.name)), el("span", { class: "wide" }, g.on.join(", ")), el("span", { class: "end" }, plural(g.sessions, "session")),
    el("span", { class: "dim end wide" }, since(g.last_ms)), (work.may.own || work.may.everyone) && g.name && g.name !== "/" ? button("make a rule", "one moment", () => askRule({ place: g })) : el("span")))));
  $("places-more").hidden = work.places.length <= 8;
  $("places-more").textContent = everywhere ? "fewer" : `${work.places.length - 8} more places`;
  $("rules-head").hidden = $("rules").hidden = !work.rules.length;
  $("rules-whose").textContent = work.rules.some((r) => r.person !== me.person) ? "everybody's and people's own" : "yours";
  $("rules").replaceChildren(lines(...work.rules.map((r) => ruleLine(r, true))));
}

// Who filed a session there.
function filedBy(by) {
  if (!by) return "";
  if ("rule" in by) return by.rule ? `rule ${plainly(by.rule)}` : "a rule";
  if ("app" in by) return `app ${by.app}`;
  if ("session" in by) return "an agent";
  return !("person" in by) ? "by hand" : by.person === me.person ? "by you" : `by ${by.person}`;
}
// The project that a session counts for as well, where that has a quota: said, as it may be refused for it.
function countsToo(s) {
  if (!s.held) return null;
  const q = stands.quotas.find((q) => q.label === "project" && q.value === s.held.project && (all.accounts.find((a) => a.name === q.account) || {}).person !== s.person);
  return q ? el("span", { class: "dim under-it" }, "counts for the quota of ", s.held.project === null ? "sessions without a project" : name_(s.held.project), " too: a rule or an admin has it there") : null;
}

// The conversation is the app's: on a phone the title of one that runs opens it there, and any other gives the line for a
// terminal.
const onPhone = /Android/.test(navigator.userAgent);
function titleOf(s) {
  const text = s.title || "without a title", shown = plainly(text);
  if (onPhone && s.state !== "ended") return el("a", { href: `saarthi://session?${new URLSearchParams({ node: s.node_id, session: s.id })}`, title: shown }, el("bdi", {}, shown));
  const b = el("button", { type: "button", class: "title", title: shown }, el("bdi", {}, shown));
  // A line for a terminal is made of nothing but an id, whoever said it.
  if (/^[A-Za-z0-9_][A-Za-z0-9_-]*$/.test(s.id)) b.onclick = () => navigator.clipboard.writeText(`saarthi show ${s.id}`).then(() => toast(`Copied, for a terminal: saarthi show ${s.id}`), () => toast(`In a terminal: saarthi show ${s.id}`));
  return b;
}

// That its model does not answer, as the app and the terminal say it. It works still, and this goes by itself.
function noAnswer(s) {
  if (!s.unanswered) return null;
  const min = Math.min(1440, Math.max(1, Math.floor((Date.now() - s.unanswered.since_ms) / 60000)));
  const { why } = s.unanswered;
  return el("span", { class: "dim under-it" }, `no answer from the model for ${min < 60 ? `${min} min` : `${Math.floor(min / 60)} h ${min % 60} min`}${why ? `, it is asked again: ${plainly(why)}` : ""}`);
}

function sessionLine(s) {
  const tick = el("input", { type: "checkbox", "aria-label": `choose ${plainly(s.title)}`, checked: picked.has(s.id) });
  tick.onchange = () => {
    if (tick.checked) picked.add(s.id);
    else picked.delete(s.id);
    chosen();
  };
  return line("session", s.may ? tick : el("span"), signOf(s.state), titleOf(s), el("span", { class: "wide" }, badge("person", s.person, 20), s.person), el("span", { class: "wide mid" }, s.node || ""), el("span", { class: "dim wide mid" }, filedBy(s.by)),
    el("span", { class: "dim end" }, s.state === "ended" ? since(s.last_ms) : "now"), noAnswer(s), countsToo(s));
}

function chosen() {
  $("picked").hidden = !picked.size;
  $("picked-n").textContent = `${picked.size} chosen`;
  $("picked-off").hidden = !part || part.of.none;
}

// A project's own page: drawn from its sessions once they are there.
function project() {
  const { of } = where();
  $("projects-all").hidden = !!of;
  $("project-one").hidden = !of;
  if (!of || !work) return;
  const p = of.none ? null : work.projects.find((p) => p.name === of.name), u = usedOf("project", of.name);
  $("project-name").replaceChildren(of.none ? "no project" : name_(of.name));
  const fig = (title, value, sub) => el("div", {}, el("span", {}, title), el("b", {}, value), el("span", {}, sub));
  $("project-figures").replaceChildren(
    fig("needs you", String(p ? p.needs : of.none ? work.places.length : 0), of.none ? "" : `${p ? p.works : 0} at work`),
    fig("worth, 7 days", used ? dollars(u && u.week.cost) : " ", u ? `${dollars(u.month.cost)} in 30 days` : " "),
    fig("worked, 7 days", used ? worked(u && u.week.active_ms) : " ", u ? plural(u.week.turns, "turn") : " "),
    fig("sessions", String(of.none ? work.none : p ? p.sessions : 0), of.none ? "in 30 days" : p ? `the last ${ago(p.last_ms, work.now_ms)}` : "none is left"));
  if (of.none) $("project-figures").firstChild.replaceWith(fig("places", String(work.places.length), "where they began"));
  $("project-use").replaceChildren(...(used && !u ? [] : useOf("project", of.name, ["person", "account", "node"]).slice(1)));
  // Its quotas, by the account that each is on, and what counts for them that is not in the list.
  const too = part && part.elsewhere.length ? part.elsewhere.map((e) => el("p", {}, `${plural(e.sessions, "session")} of ${e.person === me.person ? "yours" : `${e.person}'s`} count${e.sessions === 1 ? "s" : ""} here too, filed under `, e.project === null ? "no project" : name_(e.project), ".")) : [];
  const quotas = stands.quotas.filter((q) => q.label === "project" && q.value === (of.none ? null : of.name));
  $("project-quotas").hidden = !quotas.length;
  $("project-quotas").replaceChildren(cap(quotas.length === 1 ? "quota" : "quotas", "what it may use of an account"), ...quotas.map((q) => {
    const l = quotaLine(q, (stands.accounts[q.account] || {}).may_set_quotas);
    l.querySelector(".whom").replaceChildren(q.account, el("small", {}, PERIODS[q.period][0]));
    l.querySelector(".btn")?.classList.add("prompt", "row");
    return l;
  }), ...too);
  const rules = of.none ? [] : work.rules.filter((r) => r.project === of.name);
  $("project-rules-head").hidden = $("project-rules").hidden = of.none;
  $("project-rules-table").replaceChildren(...(rules.length ? [lines(...rules.map((r) => ruleLine(r)))] : [el("p", { class: "dim" }, work.may.everyone ? "None: nothing files sessions here by itself." : "None of yours.")]));
  sessionList();
}

function sessionList() {
  const { of } = where(), here = part && of && part.of.none === of.none && part.of.name === of.name;
  $("sessions").replaceChildren(...(here ? [lines(...part.sessions.map(sessionLine))] : []));
  $("sessions-more").hidden = !here || part.sessions.length >= part.total;
  if (here) $("sessions-more").textContent = `${part.total - part.sessions.length} more`;
  $("sessions-empty").hidden = !here || !!part.sessions.length;
  $("sessions-empty").textContent = $("sessions-filter").value ? "Nothing matches." : $("sessions-ended").checked ? "No session of it that you may see." : "None of its sessions runs now.";
  chosen();
}

// The sessions of the project that is open; `more` after those that are there. An answer that comes after another was asked
// for is dropped.
let asking = 0;
async function countSessions(more = false) {
  const { of } = where();
  if (!of || !me) return;
  // As many as are there already: what one has asked for more of stays.
  const same = part && part.of.none === of.none && part.of.name === of.name, most = more || !same ? 0 : part.sessions.length;
  const mine = ++asking, whole = !$("sessions-filter").value.trim() && $("sessions-ended").checked;
  const q = new URLSearchParams({ words: $("sessions-filter").value, ended: $("sessions-ended").checked, from: more ? part.sessions.length : 0, most });
  if (!of.none) q.set("project", of.name);
  const r = await call("GET", `/api/work/sessions?${q}`);
  if (mine !== asking) return;
  const there = more ? part.sessions : [], ids = new Set(there.map((s) => s.id));
  part = { of, total: r.of, elsewhere: more ? part.elsewhere : r.elsewhere, sessions: [...there, ...r.sessions.filter((s) => !ids.has(s.id))] };
  // The chosen ones stay so while a filter hides them. Those that are gone from the project are said to be.
  const gone = whole && part.sessions.length >= part.total ? [...picked].filter((id) => !part.sessions.some((s) => s.id === id)) : [];
  gone.forEach((id) => picked.delete(id));
  if (gone.length) toast(`${plural(gone.length, "session")} that you chose ${gone.length === 1 ? "is" : "are"} not in this project any more.`);
  project();
}

// What stands on the two pages, again.
async function loadWork() {
  work = await call("GET", "/api/work");
  projects();
  project();
  await countSessions();
}
async function afterFiling() {
  used = await call("GET", "/api/used").catch(() => used);
  await loadWork();
}

// ---- A rule: what it would do is asked of the hub as it is written, and nothing is done before that was said ----

let ruling = null; // what the form is for: the rule it is in place of, or the place it was opened from
let rulingN = 0;
const known = (list) => list.replaceChildren(...work.projects.map((p) => el("option", { value: p.name })));

function askRule({ was = null, place = null, project: name = "" }) {
  const d = open("dlg-rule"), f = d.querySelector("form").elements;
  ruling = { was };
  const from = was || (place ? (place.remote ? { remote: place.name, cwd: "" } : { remote: "", cwd: place.name }) : { remote: "", cwd: "" });
  f.by.value = from.cwd ? "cwd" : "remote";
  f.remote.value = from.remote;
  f.cwd.value = from.cwd;
  f.project.value = was ? was.project || "" : name || (place ? place.name.split("/").pop().replace(/^~$/, "") : "");
  known($("rule-projects"));
  const options = (...o) => o.map(([value, text]) => new Option(text, value));
  const nodes = [...new Set([...(was && was.node ? [was.node] : []), ...work.nodes])];
  f.node.replaceChildren(...options(["", "every machine"], ...nodes.map((n) => [n, n])));
  f.node.value = was ? was.node : "";
  const people = me.may.people ? all.people.filter((p) => !p.offboarded_ms && p.name !== me.person).map((p) => p.name) : [];
  const whose = [...(work.may.everyone ? [["", "everybody's sessions"]] : []), [me.person, "your sessions"], ...(work.may.everyone ? people.map((p) => [p, `${p}'s sessions`]) : [])];
  if (was && !whose.some(([v]) => v === was.person)) whose.push([was.person, ruleOf(was)]);
  f.person.replaceChildren(...options(...whose));
  f.person.value = was ? was.person : whose[0][0];
  $("rule-whose").hidden = whose.length < 2;
  $("rule-title").textContent = was ? "change a rule" : "a new rule";
  $("rule-delete").hidden = !was;
  ruleSays();
}

function ruleAsked() {
  const f = $("dlg-rule").querySelector("form").elements, { was } = ruling, by = f.by.value;
  return { of: was && { person: was.person, id: was.id }, person: f.person.value, [by]: f[by].value.trim(), node: f.node.value, project: f.project.value };
}

// What the form would do, once the typing rests for a moment. Until that is there nothing can be set.
function ruleSays() {
  const d = $("dlg-rule"), q = ruleAsked(), n = ++rulingN, does = $("rule-does");
  for (const l of d.querySelectorAll(".choose")) l.classList.toggle("on", l.querySelector("[type=radio]").checked);
  does.disabled = true;
  does.textContent = ruling.was ? "change it" : "make it";
  const says = (...p) => $("rule-says").replaceChildren(...p);
  if (!(q.remote || q.cwd)) return says(el("p", {}, `Name a ${"cwd" in q ? "folder, as ~/work/app or a whole path" : "repository, as github.com/some/app"}.`));
  if (!q.project.trim()) return says(el("p", {}, "Name the project."));
  setTimeout(async () => {
    if (n !== rulingN || !d.open) return;
    try {
      const { gain, lose } = await call("POST", "/api/rules", { ...q, only_say: true });
      if (n !== rulingN) return;
      const others = ruling.was ? Object.entries(ruling.was.others) : [];
      says(el("p", {}, gain ? `${plural(gain, "session")} get${gain === 1 ? "s" : ""} this project, and so does every one that begins there from now on.` : "No session that is there gets it anew. Every one that begins there from now on does."),
        el("p", {}, `${lose ? `${plural(lose, "session")} lose${lose === 1 ? "s" : ""} the one that this rule gave.` : "None loses another."} What somebody filed by hand stays as it is, and so does what a closer rule has.`),
        ...(others.length ? [el("p", {}, `It gives ${others.map(([k, v]) => `${k}=${plainly(v)}`).join(", ")} as before.`)] : []));
      does.textContent = gain && lose ? `file ${gain}, take ${lose} off` : gain ? `file ${plural(gain, "session")}` : lose ? `take ${lose} off` : ruling.was ? "change it" : "make it";
      does.disabled = false;
    } catch (e) {
      if (n === rulingN) says(el("p", { class: "wrong" }, `${e.message[0].toUpperCase()}${e.message.slice(1)}.`));
    }
  }, 250);
}

function wireProjects() {
  $("rule-open").onclick = () => work && askRule({});
  $("project-rule").onclick = () => work && askRule({ project: where().of.name });
  $("project-older").onclick = () => ((older = !older), projects());
  $("places-more").onclick = () => ((everywhere = !everywhere), projects());
  $("sessions-more").onclick = () => act(() => countSessions(true));
  $("sessions-ended").addEventListener("input", () => act(() => countSessions()));
  let typed = 0;
  $("sessions-filter").addEventListener("input", () => {
    clearTimeout(typed);
    typed = setTimeout(() => act(() => countSessions()), 250);
  });
  $("dlg-rule").querySelector("form").addEventListener("input", (e) => {
    const f = $("dlg-rule").querySelector("form").elements;
    if (e.target === f.remote || e.target === f.cwd) f.by.value = e.target.name;
    ruleSays();
  });
  dialogForm("dlg-rule", async () => {
    const q = ruleAsked();
    await call("POST", "/api/rules", { ...q, only_say: false });
    await afterFiling();
    toast(`What begins in ${plainly(q.remote || q.cwd)} is of ${plainly(q.project.trim())}.`);
  });
  $("rule-delete").onclick = () => act(async () => {
    const { was } = ruling, of = { person: was.person, id: was.id };
    const { gain, lose } = await call("POST", "/api/rules/remove", { ...of, only_say: true });
    const does = [lose ? `${plural(lose, "session")} lose${lose === 1 ? "s" : ""} what it gave` : "No session loses anything", gain ? `${gain} get${gain === 1 ? "s" : ""} it from another rule` : ""].filter(Boolean).join(", ");
    askHere($("rule-delete").parentElement, `Delete it? ${does}.`, "delete", "deleting", "keep it", async () => {
      await call("POST", "/api/rules/remove", of);
      $("dlg-rule").close();
      await afterFiling();
      toast("The rule is deleted.");
    });
  });
  // Several sessions at once.
  const move = (project) => call("POST", "/api/work/move", { sessions: [...picked], project });
  $("picked-move").onclick = () => {
    open("dlg-move");
    known($("move-projects"));
    $("move-title").textContent = `move ${plural(picked.size, "session")}`;
  };
  dialogForm("dlg-move", async ({ project }) => {
    const n = picked.size;
    await move(project);
    picked.clear();
    await afterFiling();
    toast(`${plural(n, "session")} ${n === 1 ? "is" : "are"} of ${plainly(project.trim())}.`);
  });
  $("picked-off").onclick = () => busy($("picked-off"), "one moment", async () => {
    const n = picked.size;
    await move(null);
    picked.clear();
    await afterFiling();
    toast(`${plural(n, "session")} ${n === 1 ? "is" : "are"} of no project, and no rule files ${n === 1 ? "it" : "them"} again.`);
  });
  $("picked-none").onclick = () => (picked.clear(), sessionList());
}

// ---- Your passkeys ----

function passkeys() {
  const now = Date.now();
  const last = me.passkeys.length === 1;
  $("passkeys").replaceChildren(
    ...me.passkeys.flatMap((k, i) =>
      opens(`passkey ${i + 1}`, el("tr", {}, timeCell(k.created_ms, now), timeCell(k.last_used_ms, now)),
        last
          ? doing(el("button", { type: "button", class: "btn end", disabled: true }, "remove"), el("span", { class: "dim" }, "your only passkey cannot be removed"))
          : doing(ending("remove", "Remove this passkey? It no longer signs in to this hub.", "removing", "keep it", async () => {
              await call("DELETE", "/api/passkeys/" + encodeURIComponent(k.id));
              await load();
              toast("The passkey is removed.");
            })))),
  );
}

// ---- Start ----

function wire() {
  wireDialogs();
  wirePolicies();
  wireProjects();
  window.addEventListener("hashchange", route);
  $("signin-go").onclick = () => act(async () => {
    await signIn();
    await load();
  });
  $("signout").onclick = () => act(async () => {
    await call("POST", "/api/signout", {});
    me = null;
    gate("signin");
  });
  for (const [input, f] of [
    ["people-filter", people], ["people-gone", people],
    ["clients-filter", () => callers("client")], ["clients-revoked", () => callers("client")],
    ["nodes-filter", () => callers("node")], ["nodes-revoked", () => callers("node")],
    ["refusals-filter", refusalList],
  ]) $(input).addEventListener("input", f);

  $("onboard-open").onclick = () => open("dlg-onboard");
  dialogForm("dlg-onboard", async (d) => {
    const r = await call("POST", "/api/people", d);
    await load();
    showOnce(`${d.name} is onboarded`, "Send them this one-time link to register a passkey:", r.link, `It works once, until ${when(r.expires_ms)}.`);
  });
  $("client-open").onclick = () => invite("client");
  $("node-open").onclick = () => invite("machine");
  $("client-token").onclick = () => openToken("client");
  $("node-token").onclick = () => openToken("node");
  wireInvites();
  dialogForm("dlg-token", async (d) => {
    delete d[d.kind === "node" ? "device" : "app"];
    const r = await call("POST", "/api/tokens", d);
    await load();
    showOnce(`The token for ${d.kind} ${d.name}`, "Copy it now: the hub keeps only its hash and will not show it again.", r.token,
      d.kind === "node" ? "Give it to saarthi-node serve --token-file." : "Give it to ctl (token_file in ctl.toml) or the app.");
  });
  const at = $("account-at").querySelector("select");
  const secretOf = () => $("account-secret").replaceChildren(...(at.value === "anthropic" ? ["token, from ", el("code", {}, "claude setup-token")] : [`the key that ${at.value} asks for`]));
  at.onchange = secretOf;
  $("claude-open").onclick = () => {
    forWhom(open("dlg-claude").querySelector("[name=person]"));
    const servers = all.servers || [];
    at.replaceChildren(el("option", { value: "anthropic" }, "Claude"), ...servers.map((name) => el("option", { value: name }, name)));
    $("account-at").hidden = !servers.length;
    secretOf();
  };
  dialogForm("dlg-claude", async (d) => {
    await call("POST", "/api/accounts", d);
    await load();
    toast(`${d.name} is added.`);
  });
  $("dlg-quota").querySelector("form").addEventListener("input", quotaSays);
  dialogForm("dlg-quota", async () => {
    const q = quotaAsked();
    await call("POST", "/api/quotas", q);
    stands = await call("GET", "/api/now");
    drawAnew();
    toast(`${subject(q)} ${q.person === me.person || (q.label && q.value === null) ? "have" : "has"} a quota on ${q.account}.`);
  });
  $("quota-remove").onclick = () => askHere($("quota-remove").parentElement, "Remove it? What it held up goes on.", "remove", "removing", "keep it", async () => {
    await call("DELETE", `/api/quotas/${encodeURIComponent($("dlg-quota").querySelector("form").elements.id.value)}`);
    stands = await call("GET", "/api/now");
    $("dlg-quota").close();
    drawAnew();
    toast("The quota is removed.");
  });
  $("dlg-share").querySelector("form").addEventListener("input", shareSays);
  // How much goes first: should the second fail, nobody has more than was meant.
  dialogForm("dlg-share", async () => {
    const { q, all: whole, is } = shareAsked();
    if (!whole) await call("POST", "/api/quotas", q);
    else if (q.id) await call("DELETE", `/api/quotas/${encodeURIComponent(q.id)}`);
    if (!is) await call("POST", `/api/accounts/${encodeURIComponent(q.account)}/share`, { person: q.person });
    await load();
    toast(is ? `${q.person} may use ${whole ? "all of" : "so much of"} ${q.account}.` : `${q.account} is shared with ${q.person}.`);
  });
  $("share-ends").onclick = () => {
    const { q } = shareAsked(), now = sharedWith(q.account).find((p) => p.person === q.person), n = now ? now.now : 0;
    const stays = n ? ` The ${n === 1 ? "session stays, and can" : `${n} sessions stay, and can`} go on under another account.` : "";
    askHere($("share-ends").parentElement, `Share ${q.account} no more with ${q.person}? What is just being written is finished, and the next request is refused.${stays}`, "share no more", "ending it", "keep it shared", async () => {
      await call("POST", `/api/accounts/${encodeURIComponent(q.account)}/share`, { person: q.person, ends: true });
      await load();
      $("dlg-share").close();
      toast(`${q.account} is shared with ${q.person} no more.`);
    });
  };
  $("secret-copy").onclick = () =>
    navigator.clipboard.writeText($("secret-value").textContent).then(
      () => {
        $("secret-copy").textContent = "copied";
        setTimeout(() => ($("secret-copy").textContent = "copy"), 2000);
      },
      () => toast("Select the text and copy it.", true),
    );
  $("secret-done").onclick = () => $("dlg-secret").close();
  $("dlg-secret").addEventListener("close", () => ($("secret-value").textContent = ""));

  setInterval(() => {
    if (!document.hidden && !$("app").hidden && !moving.size && !document.querySelector("dialog[open], .asks")) refresh().catch(() => {});
  }, 30000);
}

function start() {
  wire();
  if (!window.PublicKeyCredential) toast("This browser cannot use passkeys here.", true);
  const code = location.pathname === "/enrol" ? location.hash.slice(1) : "";
  if (code) {
    gate("enrol");
    $("enrol-go").disabled = true;
    act(async () => {
      const to = await call("POST", "/api/enrol/whom", { code }).catch((e) => {
        $("enrol-whom").textContent = `${e.message[0].toUpperCase()}${e.message.slice(1)}.`;
        throw e;
      });
      $("enrol-whom").replaceChildren("As ", el("strong", {}, to.person), ", at the hub ", el("strong", {}, to.hub), `, ${location.host}.`);
      $("enrol-go").disabled = false;
    });
    $("enrol-go").onclick = () => act(async () => {
      await register(code);
      // The code is spent: keep it out of the address bar and history.
      history.replaceState(null, "", "/");
      await load();
    });
    return;
  }
  act(load);
}

start();
// For a test driving the page.
window.admin = { register, signIn, home: load, load, refresh };

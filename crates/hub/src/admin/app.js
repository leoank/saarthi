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
let editing = null; // the stored policy open in the editor, by id

// The views and who sees them.
const VIEWS = {
  overview: (m) => m.audit,
  people: (m) => m.people || m.audit,
  clients: (m) => m.tokens || m.own_clients || m.audit,
  nodes: (m) => m.tokens || m.audit,
  claude: (m) => m.tokens,
  policies: (m) => m.audit || m.policies,
  refusals: (m) => m.audit,
  settings: () => true,
};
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
  [all, seen, refusals, pol] = await Promise.all([
    call("GET", "/api/people"),
    may.audit ? call("GET", "/api/activity") : null,
    may.audit ? call("GET", "/api/refusals").then((r) => r.refusals) : [],
    may.audit || may.policies ? call("GET", "/api/policies") : null,
  ]);
  signedIn(true);
  await giveBadges();
  drawAnew();
}

// The activity and refusals again, every half minute while the page is in view.
async function refresh() {
  if (!me || !me.may.audit) return;
  [seen, refusals] = await Promise.all([call("GET", "/api/activity"), call("GET", "/api/refusals").then((r) => r.refusals)]);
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
  let v = location.hash.replace(/^#\/?/, "");
  if (v === "account") v = "settings"; // its address until the settings came
  if (!allowed(v)) v = ["overview", "clients", "settings"].find(allowed);
  for (const s of document.querySelectorAll("main.view > section")) s.hidden = s.dataset.view !== v;
  if (v !== shown) {
    view.style.minHeight = "";
    if (shown !== null) window.scrollTo(0, 0); // a new view starts at its top
    shown = v;
  }
  for (const a of document.querySelectorAll("#nav a")) {
    if (a.dataset.view === v) a.setAttribute("aria-current", "page");
    else a.removeAttribute("aria-current");
  }
  const [name, count] = ["span.la", "b"].map((e) => (document.querySelector(`#nav a[data-view="${v}"] ${e}`) || {}).textContent || "");
  $("pages").firstChild.textContent = name;
  $("pages").lastChild.textContent = count;
  document.title = `${name}, saarthi hub`;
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
  return draw("svg", { class: `chart ${kind}`, width: w, height: h, viewBox: `0 0 ${w} ${h}`, "aria-hidden": "true" },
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
    machine: seen ? seen.known : [],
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
  tr.onclick = () => {
    const open = !opened.delete(id);
    if (open) opened.add(id);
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
      p.offboarded_ms ? td({ title: when(p.offboarded_ms) }, `left ${ago(p.offboarded_ms, now)}`) : c ? timeCell(c.last_signin_ms, now) : td({}, "–"),
      td({ class: "num opt" }, c ? String(c.clients) : "–"),
      td({ class: "num opt" }, c ? String(c.nodes) : "–"),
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
        const held = c ? ` They hold ${plural(c.clients, "client")} and ${plural(c.nodes, "machine")}.` : "";
        acts.append(ending("offboard", `Offboard ${p.name}? Their tokens, passkeys, sign-ins and Claude accounts stop now.${held}`, "offboarding", "keep them", async () => {
          await call("POST", `${path}/offboard`, {});
          await load();
          toast(`${p.name} is offboarded.`);
        }));
      }
    }
    rows.push(...opens(id, tr,
      el("dl", {},
        fact("role", role || "–"),
        fact("passkeys", c ? String(c.passkeys) : "–"),
        el("div", { class: "narrow" }, el("dt", {}, "holds"), el("dd", {}, c ? `${plural(c.clients, "client")}, ${plural(c.nodes, "machine")}` : "–")),
        fact("since", p.owner ? "the start" : p.created_ms ? el("span", { title: p.created_by || "" }, new Date(p.created_ms).toLocaleDateString()) : "–")),
      acts));
  }
  fill("people-rows", rows, "people-empty", q ? "No one matches." : "No one yet.");
}

// ---- Clients and nodes ----

// One row per name: its live token (from /api/people, as far as this person may see) and
// its activity (with ViewAudit). A name whose tokens are all revoked has no activity.
function rowsOf(kind) {
  const by = new Map();
  for (const a of seen ? (kind === "client" ? seen.clients : seen.nodes) : []) by.set(a.name, { name: a.name, person: a.person, act: a, token: null });
  for (const t of all.tokens.filter((t) => t.kind === kind && !t.revoked_ms)) {
    const r = by.get(t.name) || { name: t.name, person: t.person, act: null, token: null };
    r.token = t;
    r.person = t.person;
    by.set(t.name, r);
  }
  return [...by.values()].map((r) => ({ ...r, active: true })).sort((a, b) => a.name.localeCompare(b.name));
}

function mayChange(t) {
  return t.kind === "node" ? all.may.tokens : all.may.tokens || (all.may.own_clients && t.person === me.person);
}

function tokenSaid(t, now) {
  if (!t) return "–";
  if (t.revoked_ms) return said(`revoked ${ago(t.revoked_ms, now)}`, "", t.revoked_by || "");
  if (t.bootstrap) return said("from the file", "", "a line of the token file");
  return said(`added ${ago(t.created_ms, now)}`, "", `${when(t.created_ms)}${t.created_by ? " by " + short(t.created_by) : ""}`);
}

function tokenActions(t) {
  const acts = doing();
  if (!t || t.revoked_ms || !mayChange(t)) return acts;
  const what = `${t.kind === "node" ? "machine" : "client"} ${t.name}`;
  if (!t.bootstrap) {
    const rotate = button("rotate the token", "", () => askHere(acts, `Rotate the token of ${t.name}? The one it holds stops working now.`, "rotate", "rotating", "keep it", async () => {
      const r = await call("POST", `/api/tokens/${encodeURIComponent(t.id)}/rotate`, {});
      await load();
      showOnce(`The new token for ${what}`, "Copy it now: the hub keeps only its hash. The old one no longer works.", r.token, t.kind === "node" ? "Give it to saarthi-node serve --token-file." : "Give it to ctl (token_file in ctl.toml) or the app.");
    }, "does"));
    acts.append(rotate);
  }
  const file = t.bootstrap ? " It stays revoked while its line is in the token file; only editing the file replaces it." : "";
  acts.append(ending("revoke", `Revoke ${t.name}? Its token stops working now, and what it has open closes.${file}`, "revoking", "keep it", async () => {
    await call("POST", `/api/tokens/${encodeURIComponent(t.id)}/revoke`, {});
    await load();
    toast(`${what} is revoked.`);
  }));
  return acts;
}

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
    const off = node && a && !a.connected;
    const calls = a ? a.calls.reduce((x, y) => x + y, 0) : 0;
    const tr = el("tr", { class: off ? "off" : "" });
    tr.append(node ? badgeCell("machine", r.name, 56, off) : badgeCell("client", r.name));
    tr.append(nameCell(r.name, personOf(r.person, off ? ", off" : "")));
    if (seen && node) {
      tr.append(td({ class: "opt dim" }, (a && a.version) || ""), ...["cpu", "mem", "disk"].map((k) => td({ class: "load" }, ...loadOf(a && !off ? a.load[k] : [], k))));
      tr.append(td({ class: "num", title: a && a.last_ms ? when(a.last_ms) : undefined }, a && a.connected ? "now" : ago(a && a.last_ms, now)));
    } else if (seen) {
      tr.append(
        a && a.last_ms ? td({ title: when(a.last_ms) }, a.last_call, el("span", { class: "sub" }, ago(a.last_ms, now))) : td({ class: "dim" }, "never"),
        td({ class: "opt" }, a ? week(a.calls, seen.first_hour_ms, top) : ""),
        td({ class: "num opt" }, String(calls)),
        td({ class: "num" }, a ? String(a.open) : "–"),
      );
    }
    const narrowFact = (label, value) => el("div", { class: "narrow" }, el("dt", {}, label), el("dd", { class: "load" }, ...value));
    rows.push(...opens(id, tr,
        el("dl", {},
          node ? null : fact("is", deviceOf(r.token)),
          app ? fact("in the app", app) : null,
          ...(a && node && !off ? [["cpu", "cpu"], ["memory", "mem"], ["disk", "disk"]].map(([label, k]) => narrowFact(label, loadOf(a.load[k], k))) : []),
          a && node ? fact("last call", a.last_ms ? `${a.last_call}, ${ago(a.last_ms, now)}` : "never") : null,
          a ? fact("from", a.address || "–") : null,
          a && node ? fact("open calls", String(a.open)) : null,
          a ? fact("sessions started", String(a.launched)) : null,
          a && node ? fact("calls, 7 days", week(a.calls, seen.first_hour_ms, top), ` ${calls}`) : null,
          fact("token", tokenSaid(r.token, now))),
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

// ---- Claude accounts ----

function claude() {
  const now = Date.now();
  $("no-key").hidden = !!all.secrets_key;
  $("claude-open").disabled = !all.secrets_key;
  $("claude-open").title = all.secrets_key ? "" : "The hub has no secrets key";
  const rows = all.accounts.flatMap((c) => {
    const tr = el("tr", { class: c.revoked_ms ? "gone" : "" }, badgeCell("account", c.name, 40, !!c.revoked_ms), nameCell(c.name, personOf(c.person)));
    tr.append(c.bootstrap ? td({}, said("from the file", "", "from the accounts file")) : timeCell(c.created_ms, now));
    if (c.revoked_ms) {
      tr.append(td({ colspan: 2, title: c.revoked_by || "" }, `revoked ${ago(c.revoked_ms, now)}`));
      return [tr];
    }
    tr.append(td({}, "active"));
    const file = c.bootstrap ? " It stays revoked until the token file has another token under this name." : "";
    return opens(`account ${c.name}`, tr, doing(ending("revoke", `Revoke ${c.name}? The hub stops relaying under this Claude account now.${file}`, "revoking", "keep it", async () => {
      await call("POST", `/api/accounts/${encodeURIComponent(c.name)}/revoke`, {});
      await load();
      toast(`${c.name} is revoked.`);
    })));
  });
  fill("claude-rows", rows, "claude-empty", "No Claude accounts.");
}

// ---- Policies ----

function policies() {
  const p = pol;
  $("bootstrap-what").textContent = p.bootstrap_source;
  $("bootstrap-source").textContent = `Read from ${p.bootstrap_source}.`;
  $("bootstrap-text").textContent = p.bootstrap;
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
  $("bootstrap-card").hidden = true;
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
  const by = r.reasons.map((x) => (x.part === "bootstrap" ? `bootstrap ${x.policy}` : `stored ${x.part} (${x.policy})`));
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
  $("client-open").onclick = () => openToken("client");
  $("node-open").onclick = () => openToken("node");
  dialogForm("dlg-token", async (d) => {
    delete d[d.kind === "node" ? "device" : "app"];
    const r = await call("POST", "/api/tokens", d);
    await load();
    showOnce(`The token for ${d.kind} ${d.name}`, "Copy it now: the hub keeps only its hash and will not show it again.", r.token,
      d.kind === "node" ? "Give it to saarthi-node serve --token-file." : "Give it to ctl (token_file in ctl.toml) or the app.");
  });
  $("claude-open").onclick = () => forWhom(open("dlg-claude").querySelector("select"));
  dialogForm("dlg-claude", async (d) => {
    await call("POST", "/api/accounts", d);
    await load();
    toast(`${d.name} is added.`);
  });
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

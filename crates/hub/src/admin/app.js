// The hub's admin page (ADR-0082): enrolment from a one-time link, sign-in with a passkey,
// and what the person signed in may see. WebAuthn's binary fields travel as base64url.
"use strict";

const $ = (id) => document.getElementById(id);
const b64 = (buf) => btoa(String.fromCharCode(...new Uint8Array(buf))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
const bytes = (s) => Uint8Array.from(atob(s.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));
const when = (ms) => (ms ? new Date(ms).toLocaleString() : "never");
// "3 min ago", with the full time on hover.
function ago(ms, now) {
  if (!ms) return "never";
  const s = Math.max(0, Math.round((now - ms) / 1000));
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  return `${Math.floor(s / 86400)} d ago`;
}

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

function say(text) {
  $("message").textContent = text;
  $("message").hidden = !text;
}

function show(section) {
  for (const s of ["enrol", "signin", "home"]) $(s).hidden = s !== section;
}

function cell(row, text) {
  const td = row.insertCell();
  td.textContent = text;
  return td;
}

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

async function home() {
  let me;
  try {
    me = await call("GET", "/api/me");
  } catch (e) {
    if (e.status !== 401) say(e.message);
    $("who").hidden = true;
    show("signin");
    return;
  }
  $("person").textContent = me.person;
  $("who").hidden = false;
  show("home");
  const keys = $("passkeys");
  keys.replaceChildren();
  for (const k of me.passkeys) {
    const row = keys.insertRow();
    cell(row, when(k.created_ms));
    cell(row, when(k.last_used_ms));
    const remove = document.createElement("button");
    remove.textContent = "Remove";
    remove.className = "quiet";
    remove.onclick = () => act(async () => {
      if (!confirm("Remove this passkey? It will no longer sign in to this hub.")) return;
      await call("DELETE", "/api/passkeys/" + encodeURIComponent(k.id));
      await home();
    });
    row.insertCell().append(remove);
  }
  $("audit").hidden = !me.may.audit;
  if (me.may.audit) {
    await activity();
    const { refusals } = await call("GET", "/api/refusals");
    const rows = $("refusals");
    rows.replaceChildren();
    for (const r of refusals) {
      const row = rows.insertRow();
      cell(row, when(r.time_ms));
      cell(row, r.principal);
      cell(row, r.action);
      cell(row, r.resource).title = r.reason;
    }
    $("no-refusals").hidden = refusals.length > 0;
  }
}

// Calls per hour as bars, oldest first; a bar's height is its share of the busiest hour.
function sparkline(counts, firstHourMs) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  const w = 2, h = 24, max = Math.max(1, ...counts);
  svg.setAttribute("viewBox", `0 0 ${counts.length * w} ${h}`);
  svg.setAttribute("preserveAspectRatio", "none");
  svg.setAttribute("class", "spark");
  counts.forEach((n, i) => {
    if (!n) return;
    const bar = document.createElementNS("http://www.w3.org/2000/svg", "rect");
    const bh = Math.max(1, (n / max) * h);
    bar.setAttribute("x", i * w);
    bar.setAttribute("y", h - bh);
    bar.setAttribute("width", w - 0.5);
    bar.setAttribute("height", bh);
    const t = document.createElementNS("http://www.w3.org/2000/svg", "title");
    t.textContent = `${n} call${n === 1 ? "" : "s"}, hour from ${new Date(firstHourMs + i * 3600000).toLocaleString()}`;
    bar.append(t);
    svg.append(bar);
  });
  const total = counts.reduce((a, b) => a + b, 0);
  const box = document.createElement("div");
  box.className = "spark-box";
  box.title = `${total} calls in 7 days, busiest hour ${Math.max(...counts)}`;
  box.append(svg);
  return box;
}

function callerCells(row, c, now, first) {
  cell(row, c.last_ms ? `${c.last_call}, ${ago(c.last_ms, now)}` : "never").title = when(c.last_ms);
  cell(row, c.address || "");
  cell(row, String(c.open)).className = c.open ? "num live" : "num";
  cell(row, String(c.launched)).className = "num";
  row.insertCell().append(sparkline(c.calls, first));
}

async function activity() {
  const a = await call("GET", "/api/activity");
  const now = a.now_ms, first = a.first_hour_ms;
  const people = $("people");
  people.replaceChildren();
  for (const p of a.people) {
    const row = people.insertRow();
    cell(row, p.person);
    cell(row, String(p.passkeys)).className = "num";
    cell(row, ago(p.last_signin_ms, now)).title = when(p.last_signin_ms);
    cell(row, String(p.clients)).className = "num";
    cell(row, String(p.nodes)).className = "num";
  }
  const clients = $("clients");
  clients.replaceChildren();
  for (const c of a.clients) {
    const row = clients.insertRow();
    cell(row, c.name);
    callerCells(row, c, now, first);
  }
  const nodes = $("nodes");
  nodes.replaceChildren();
  for (const n of a.nodes) {
    const row = nodes.insertRow();
    cell(row, n.app ? `${n.name} (in ${n.app})` : n.name);
    cell(row, n.connected ? `connected${n.version ? ", " + n.version : ""}` : "offline").className = n.connected ? "live" : "";
    callerCells(row, n, now, first);
  }
}

async function act(f) {
  say("");
  try {
    await f();
  } catch (e) {
    // The browser's own dialog was dismissed or timed out.
    say(e.name === "NotAllowedError" ? "The passkey request was cancelled." : e.message);
  }
}

// The activity again every half minute while it is on screen.
setInterval(() => {
  if (!$("audit").hidden && !document.hidden) activity().catch(() => {});
}, 30000);

function start() {
  if (!window.PublicKeyCredential) say("This browser cannot use passkeys here.");
  $("signin-go").onclick = () => act(async () => {
    await signIn();
    await home();
  });
  $("signout").onclick = () => act(async () => {
    await call("POST", "/api/signout", {});
    await home();
  });
  const code = location.pathname === "/enrol" ? location.hash.slice(1) : "";
  if (code) {
    show("enrol");
    $("enrol-go").onclick = () => act(async () => {
      await register(code);
      // The code is spent: keep it out of the address bar and history.
      history.replaceState(null, "", "/");
      await home();
    });
    return;
  }
  act(home);
}

start();
// For a test driving the page.
window.admin = { register, signIn, home, activity };

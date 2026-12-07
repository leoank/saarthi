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
  $("manage").hidden = !(me.may.people || me.may.tokens || me.may.own_clients);
  if (!$("manage").hidden) await manage(me);
  $("policies").hidden = !(me.may.audit || me.may.policies);
  if (!$("policies").hidden) await policies();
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

// A secret shown once: a new token, or an enrolment link.
function showOnce(what, value, hint) {
  $("shown-what").textContent = what;
  $("shown-value").textContent = value;
  $("shown-hint").textContent = hint;
  $("shown").hidden = false;
  $("shown").scrollIntoView({ block: "nearest" });
}

function button(text, f) {
  const b = document.createElement("button");
  b.textContent = text;
  b.className = "quiet";
  b.type = "button";
  b.onclick = () => act(f);
  return b;
}

function form(id, f) {
  $(id).onsubmit = (e) => {
    e.preventDefault();
    const data = Object.fromEntries(new FormData($(id)));
    act(async () => {
      await f(data);
      $(id).reset();
    });
  };
}

async function manage(me) {
  const all = await call("GET", "/api/people");
  const may = all.may;
  const active = all.people.filter((p) => !p.offboarded_ms).map((p) => p.name);
  // Whom a new token or account may be for: anyone, to one who manages; else oneself.
  for (const sel of document.querySelectorAll('select[name="person"]')) {
    sel.replaceChildren(...(may.people || may.tokens ? active : [me.person]).map((n) => new Option(n, n, n === me.person, n === me.person)));
  }
  const kind = document.querySelector('#add-token select[name="kind"]');
  kind.querySelector('option[value="node"]').disabled = !may.tokens;

  $("people-admin").hidden = !may.people;
  const people = $("people-list");
  people.replaceChildren();
  for (const p of all.people) {
    const row = people.insertRow();
    cell(row, p.name);
    cell(row, p.role);
    cell(row, p.owner ? "the hub's start" : when(p.created_ms));
    const actions = row.insertCell();
    actions.className = "actions";
    if (p.offboarded_ms) {
      row.className = "muted";
      actions.textContent = `offboarded ${when(p.offboarded_ms)}`;
      actions.append(button("Onboard again", async () => {
        const r = await call("POST", "/api/people", { name: p.name, role: p.role });
        showOnce(`${p.name} is back. Send them this one-time link to register a passkey:`, r.link, `It works once, until ${when(r.expires_ms)}.`);
        await home();
      }));
    } else {
      actions.append(button("New link", async () => {
        const r = await call("POST", `/api/people/${encodeURIComponent(p.name)}/link`, {});
        showOnce(`A one-time link that registers a passkey for ${p.name}:`, r.link, `It works once, until ${when(r.expires_ms)}.`);
      }));
      if (!p.owner && p.name !== me.person) {
        actions.append(button("Offboard", async () => {
          if (!confirm(`Offboard ${p.name}? Every token they hold is revoked and their passkeys removed.`)) return;
          await call("POST", `/api/people/${encodeURIComponent(p.name)}/offboard`, {});
          await home();
        }));
      }
    }
  }

  const tokens = $("token-list");
  tokens.replaceChildren();
  for (const t of all.tokens) {
    const row = tokens.insertRow();
    cell(row, t.kind);
    cell(row, t.app ? `${t.name} (in ${t.app})` : t.name);
    cell(row, t.person);
    cell(row, t.bootstrap ? "from the file" : when(t.created_ms)).title = t.created_by;
    const state = cell(row, t.revoked_ms ? `revoked ${when(t.revoked_ms)}` : "active");
    if (t.revoked_ms) {
      row.className = "muted";
      state.title = t.revoked_by || "";
      row.insertCell();
      continue;
    }
    const buttons = row.insertCell();
    buttons.className = "actions";
    if (!t.bootstrap) {
      buttons.append(button("Rotate", async () => {
        if (!confirm(`A new token for ${t.kind} ${t.name}? The one it holds stops working now.`)) return;
        const r = await call("POST", `/api/tokens/${encodeURIComponent(t.id)}/rotate`, {});
        showOnce(`The new token for ${t.kind} ${t.name}:`, r.token, "Copy it now: the hub keeps only its hash. The old one no longer works.");
        await home();
      }));
    }
    buttons.append(button("Revoke", async () => {
      const file = t.bootstrap ? " It stays revoked while its line is in the token file." : "";
      if (!confirm(`Revoke the token of ${t.kind} ${t.name}? It stops working now, and what it has open closes.${file}`)) return;
      await call("POST", `/api/tokens/${encodeURIComponent(t.id)}/revoke`, {});
      await home();
    }));
  }

  $("claude-admin").hidden = !may.tokens;
  const claude = $("claude-list");
  claude.replaceChildren();
  for (const c of all.claude) {
    const row = claude.insertRow();
    cell(row, c.name);
    cell(row, c.person);
    cell(row, c.bootstrap ? "from the file" : when(c.created_ms));
    if (c.revoked_ms) {
      row.className = "muted";
      cell(row, `revoked ${when(c.revoked_ms)}`).title = c.revoked_by || "";
      row.insertCell();
      continue;
    }
    cell(row, "active");
    const buttons = row.insertCell();
    buttons.className = "actions";
    buttons.append(button("Revoke", async () => {
      const file = c.bootstrap ? " It stays revoked until the token file has another token under this name." : "";
      if (!confirm(`Stop relaying under the Claude account ${c.name}?${file}`)) return;
      await call("POST", `/api/claude/${encodeURIComponent(c.name)}/revoke`, {});
      await home();
    }));
  }
  const addClaude = document.querySelector("#add-claude button");
  addClaude.disabled = !all.secrets_key;
  $("claude-hint").textContent = all.secrets_key
    ? "The token is kept encrypted under the hub's secrets key and never shown again."
    : "The hub has no secrets key (--secrets-key-file), so it cannot keep a Claude token added here.";
}

// The policies (phase item 21): what the page knows for trying a request, kept between calls.
let known = { entities: {} };

function editPolicy(id, text, existing) {
  const f = $("policy-edit");
  f.elements.id.value = id;
  f.elements.id.readOnly = existing;
  f.elements.text.value = text;
  $("policy-edit-what").textContent = existing ? `Stored policy ${id}` : "A new stored policy";
  $("policy-status").textContent = "";
}

function draft() {
  const f = $("policy-edit");
  const id = f.elements.id.value.trim();
  return id ? { id, text: f.elements.text.value } : null;
}

function suggest(list, kind) {
  const ids = kind === "Hub" ? ["hub"] : known.entities[kind] || [];
  $(list).replaceChildren(...ids.map((i) => new Option(i, i)));
}

async function policies() {
  const p = await call("GET", "/api/policies");
  known = p;
  $("bootstrap-what").textContent = `Bootstrap policies, ${p.bootstrap_source}`;
  $("bootstrap-text").textContent = p.bootstrap;
  const list = $("stored-list");
  list.replaceChildren();
  for (const s of p.stored) {
    const row = list.insertRow();
    cell(row, s.id);
    cell(row, `${when(s.updated_ms)}, ${s.updated_by}`);
    const actions = row.insertCell();
    actions.className = "actions";
    if (p.may_edit) {
      actions.append(button("Edit", async () => {
        editPolicy(s.id, s.text, true);
        $("policy-edit").scrollIntoView({ block: "nearest" });
      }));
      actions.append(button("Delete", async () => {
        if (!confirm(`Delete the stored policy ${s.id}? It stops applying now.`)) return;
        await call("DELETE", `/api/policies/${encodeURIComponent(s.id)}`);
        await policies();
      }));
    }
  }
  $("no-stored").hidden = p.stored.length > 0;
  $("policy-edit").hidden = !p.may_edit;
  const t = $("try");
  t.elements.draft.disabled = !p.may_edit;
  const action = t.elements.action;
  const picked = action.value;
  action.replaceChildren(...p.actions.map((a) => new Option(a, a)));
  if (picked) action.value = picked;
  suggest("try-pids", t.elements.ptype.value);
  suggest("try-rids", t.elements.rtype.value);
}

function verdict(label, r) {
  const p = document.createElement("p");
  const b = document.createElement("strong");
  b.textContent = r.allowed ? "allowed" : "refused";
  b.className = r.allowed ? "allow" : "deny";
  const by = r.reasons.map((x) => (x.part === "bootstrap" ? `bootstrap ${x.policy}` : `stored ${x.part} (${x.policy})`));
  const why = r.reasons.length ? ` by ${by.join(", ")}` : r.allowed ? "" : ": no policy permits it";
  p.append(`${label}: `, b, why);
  for (const e of r.errors) {
    const err = document.createElement("p");
    err.className = "hint";
    err.textContent = e;
    p.append(err);
  }
  return p;
}

$("try").elements.ptype.onchange = (e) => suggest("try-pids", e.target.value);
$("try").elements.rtype.onchange = (e) => {
  suggest("try-rids", e.target.value);
  if (e.target.value === "Hub") $("try").elements.rid.value = "hub";
};
$("try").onsubmit = (e) => {
  e.preventDefault();
  act(async () => {
    const f = $("try").elements;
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
    out.replaceChildren(verdict("Now", r.now));
    if (r.draft) out.append(verdict("With the policy being edited", r.draft));
    out.hidden = false;
  });
};
$("policy-check").onclick = () => act(async () => {
  const d = draft();
  if (!d) throw new Error("Give the policy an id first.");
  const r = await call("POST", "/api/policies/check", d);
  $("policy-status").textContent = r.fits ? "It fits the schema." : r.error;
});
$("policy-new").onclick = () => editPolicy("", "", false);
$("policy-edit").onsubmit = (e) => {
  e.preventDefault();
  act(async () => {
    const d = draft();
    await call("PUT", `/api/policies/${encodeURIComponent(d.id)}`, { text: d.text });
    editPolicy(d.id, d.text, true);
    $("policy-status").textContent = `Saved; ${d.id} is in force.`;
    await policies();
  });
};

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

form("onboard", async (d) => {
  const r = await call("POST", "/api/people", d);
  showOnce(`${d.name} is onboarded. Send them this one-time link to register a passkey:`, r.link, `It works once, until ${when(r.expires_ms)}.`);
  await home();
});
form("add-token", async (d) => {
  if (d.kind !== "node") delete d.app;
  const r = await call("POST", "/api/tokens", d);
  showOnce(`The token for ${d.kind} ${d.name}:`, r.token, "Copy it now: the hub keeps only its hash and will not show it again.");
  await home();
});
form("add-claude", async (d) => {
  await call("POST", "/api/claude", d);
  await home();
});
$("shown-copy").onclick = () => navigator.clipboard.writeText($("shown-value").textContent).then(() => say("Copied."), () => say("Select the text and copy it."));
$("shown-done").onclick = () => {
  $("shown").hidden = true;
  $("shown-value").textContent = "";
};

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
window.admin = { register, signIn, home, activity, manage, policies };

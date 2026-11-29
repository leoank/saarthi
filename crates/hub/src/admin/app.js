// The hub's admin page (ADR-0082): enrolment from a one-time link, sign-in with a passkey,
// and what the person signed in may see. WebAuthn's binary fields travel as base64url.
"use strict";

const $ = (id) => document.getElementById(id);
const b64 = (buf) => btoa(String.fromCharCode(...new Uint8Array(buf))).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
const bytes = (s) => Uint8Array.from(atob(s.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));
const when = (ms) => (ms ? new Date(ms).toLocaleString() : "never");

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

async function act(f) {
  say("");
  try {
    await f();
  } catch (e) {
    // The browser's own dialog was dismissed or timed out.
    say(e.name === "NotAllowedError" ? "The passkey request was cancelled." : e.message);
  }
}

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
window.admin = { register, signIn, home };

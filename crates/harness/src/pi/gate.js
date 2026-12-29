// What stands between Pi and its tools in a session that saarthi's node started: each call is allowed by the session's mode, or put
// to a person through whoever holds Pi's stdin, and runs on their word alone. Pi has no such modes of its own.
//
// The node writes this file anew at each start, with what the session is given above it (`GIVEN`), and Pi loads no extension but
// this one and its own support for MCP. A handler that throws refuses the call, by Pi; so does everything here that is not sure.
import { request } from "node:http";
import { lstatSync, readdirSync, readlinkSync, realpathSync, statSync } from "node:fs";
import { basename, dirname, isAbsolute, join, relative, resolve, sep } from "node:path";
import { Readable } from "node:stream";

// Under an account of the hub's each request of a model goes over the node's socket, whatever address Pi has for it: by a mark that is
// set for the account's provider alone. The key is the hub's, and what Pi has in its place is no secret (EXP-20261228-058fy4).
const SOCKET = process.env.SAARTHI_PI_API;
delete process.env.SAARTHI_PI_API;
const DUMMY = "saarthi-proxied";
const MARK = "saarthi-account";
const REFUSED = "saarthi-refused";

function throughTheNode(before) {
  return async (input, init) => {
    const asked = new Request(input, init);
    if (asked.headers.has(REFUSED)) throw new Error(asked.headers.get(REFUSED));
    if (!asked.headers.has(MARK)) return before(input, init);
    const headers = { "content-type": "application/json", accept: asked.headers.get("accept") ?? "*/*", authorization: `Bearer ${DUMMY}` };
    const body = Buffer.from(await asked.arrayBuffer());
    // The person's own Pi may have another address for a provider of this name: what is asked for is the end of its path.
    const { pathname } = new URL(asked.url);
    const path = pathname.includes("/v1/") ? pathname.slice(pathname.lastIndexOf("/v1/")) : `/v1/${pathname.split("/").slice(-2).join("/")}`;
    const options = { socketPath: SOCKET, path, method: asked.method, signal: asked.signal };
    return await new Promise((done, failed) => {
      const r = request({ ...options, headers: { ...headers, host: "saarthi", "content-length": String(body.length) } }, (res) => {
        const given = new Headers();
        for (const [name, value] of Object.entries(res.headers)) if (value !== undefined) given.set(name, String(value));
        done(new Response(Readable.toWeb(res), { status: res.statusCode, headers: given }));
      });
      r.on("error", failed).end(body);
    });
  };
}

const READS = { read: ["path"], ls: ["path"], grep: ["path", "glob"], find: ["path", "pattern"] };
const WRITES = ["edit", "write"];

/** The way from `top` to `path`, which lies in it; nothing for one that does not. */
function below(top, path) {
  const way = relative(top, path);
  return way === ".." || way.startsWith(`..${sep}`) || isAbsolute(way) ? undefined : way;
}

/** Whether a name on the way begins with a dot: what git, a shell or an editor runs by itself lies there. */
const dotted = (way) => way.split(sep).some((name) => name.startsWith("."));

/**
 * Where a path that a tool was given leads, by the disk and not by its name: the way there from the real `cwd`, and whether
 * anything is there yet. Nothing when that is elsewhere, or cannot be told.
 *
 * Between this and the deed the way can only be changed by a command or a server's tool, which somebody allowed and which could
 * have done the deed itself: all calls of an answer are judged before the first of them runs.
 */
function place(cwd, given) {
  // Pi takes `~`, `file:` addresses and other spellings of a name for places: only plain names are judged here.
  if (typeof given !== "string" || !/^[\x20-\x7e]+$/.test(given) || /^(~|file:)/i.test(given)) return;
  if (given.split("/").includes("..")) return;
  // The native one gives each name as it is on the disk, on one that takes capitals and small letters for the same too.
  const real = realpathSync.native;
  const missing = [];
  let path = resolve(cwd, given);
  try {
    while (!lstatSync(path, { throwIfNoEntry: false })) {
      missing.unshift(basename(path));
      path = dirname(path);
    }
    // It throws for a link that leads to nothing: a write would make a file there.
    const way = below(real(cwd), join(real(path), ...missing));
    return way === undefined ? undefined : { way, real: join(real(path), ...missing), isNew: missing.length > 0 };
  } catch {
    return;
  }
}

/** A pattern names files too: one that begins elsewhere, or climbs, reaches out. */
const stays = (p) => p === undefined || (typeof p === "string" && !p.includes("..") && !/^[\s!{]*[/~]/.test(p));

function reads(cwd, tool, input) {
  if (!Object.hasOwn(READS, tool)) return false;
  // Of what is not there Pi would try other spellings.
  const there = (given) => place(cwd, given)?.isNew === false;
  return READS[tool].every((key) => (key === "path" ? there(input.path ?? ".") : stays(input[key])));
}

/** The mode, which the node alone changes, and the word that it says beside each answer: it is in no file, no argument and no variable. */
let mode = GIVEN.mode;
let key;
const MODES = ["manual", "acceptEdits", "bypassPermissions"];

function edits(cwd, tool, input) {
  if (!WRITES.includes(tool)) return false;
  const to = place(cwd, input.path);
  if (!to || (to.isNew && tool !== "write")) return false;
  // By the name that it was given, as `.git` may be a link; by the place, as a link may lead into it; and where a link with
  // such a name, beside it at the top, leads to it.
  if (dotted(relative(cwd, resolve(cwd, input.path))) || dotted(to.way)) return false;
  for (const entry of readdirSync(cwd, { withFileTypes: true })) {
    if (!entry.name.startsWith(".") || !entry.isSymbolicLink()) continue;
    // What it leads to may be what is to be made. As on a disk that takes capitals and small letters for the same.
    const led = place(cwd, entry.name)?.real ?? resolve(realpathSync.native(cwd), readlinkSync(join(cwd, entry.name)));
    if (below(led.toLowerCase(), to.real.toLowerCase()) !== undefined) return false;
  }
  // A file with another name is written there too, wherever that is.
  const about = to.isNew ? undefined : statSync(to.real);
  return !about || (about.isFile() && about.nlink === 1);
}

export default function (pi) {
  if (GIVEN.account) {
    const { provider, models } = GIVEN.account;
    globalThis.fetch = throughTheNode(globalThis.fetch);
    pi.registerProvider(provider, { name: provider, api: "openai-completions", baseUrl: "http://saarthi.invalid/v1", apiKey: DUMMY, models });
    pi.on("before_provider_headers", (event, ctx) => {
      const other = ctx.model?.provider;
      // A handler that throws stops nothing: `fetch` does.
      if (other === provider) event.headers[MARK] = "1";
      else event.headers[REFUSED] = `This session is on an account of ${provider}'s, and ${other} is another provider: go on under an account of theirs.`;
    });
  }
  const own = GIVEN.ask && `mcp__${GIVEN.ask.server}__${GIVEN.ask.tool}`;
  /** Whether nobody has to be asked, in the mode that it is now. */
  const free = (cwd, tool, input) =>
    tool === own || mode === "bypassPermissions" || GIVEN.allowed.includes(tool) || reads(cwd, tool, input) || (mode === "acceptEdits" && edits(cwd, tool, input));
  const held = new Map();
  pi.on("tool_call", async (event, ctx) => {
    const { toolName: tool, input } = event;
    if (GIVEN.forbidden.includes(tool)) return { block: true, reason: `This session may not use ${tool}.` };
    if (free(ctx.cwd, tool, input)) return;
    const call = JSON.stringify({ id: event.toolCallId, tool, input });
    const go = new AbortController();
    held.set(event.toolCallId, { free: () => free(ctx.cwd, tool, input), go });
    // With the turn's signal it is over when the turn is: without, an interrupt waits for the answer.
    const signal = AbortSignal.any([ctx.signal, go.signal].filter(Boolean));
    const said = await ctx.ui.input("saarthi:gate", call, { signal }).finally(() => held.delete(event.toolCallId));
    if (go.signal.aborted && !ctx.signal?.aborted) return;
    if (key && said === `${key}:allow`) return;
    const deny = `${key}:deny:`;
    const why = said?.startsWith(deny) ? said.slice(deny.length) : "";
    return { block: true, reason: why || "Nobody decided it, so it was not run." };
  });
  if (GIVEN.ask) {
    const { server, url, bearer, timeout } = GIVEN.ask;
    pi.registerMcpServer(server, { url, headers: { Authorization: `Bearer ${bearer}` }, exposure: "direct", timeout });
  }
  // Not left to Pi's default, by which a tool is there for scripts of a kind that this session cannot run.
  for (const [name, server] of Object.entries(GIVEN.servers)) pi.registerMcpServer(name, { ...server, exposure: "direct" });
  // What was typed for a template or a skill, right before the text that Pi writes down in its place (EXP-20261229-26appq). What is said
  // while it works is taken in its order; one that was let go, or came to nothing, is gone by the next that is said to one at rest.
  let sent = [];
  pi.on("input", ({ text, streamingBehavior }) => {
    if (!streamingBehavior) sent = [];
    sent.push(text);
  });
  function typed({ content, timestamp }) {
    const said = typeof content === "string" ? content : content.map((c) => c.text ?? "").join("");
    const text = sent.shift();
    if (text === undefined || text === said) return;
    if (text.startsWith("/")) pi.appendEntry("saarthi:typed", { text, at: timestamp });
    else sent = [];
  }
  // Its end, for whoever reads the file and did not hear the stream.
  let error;
  pi.on("message_end", ({ message: m }) => {
    if (m.role === "user") typed(m);
    if (m.role === "assistant") error = m.stopReason === "error" ? m.errorMessage || "error" : undefined;
  });
  pi.on("agent_settled", (event) => {
    if (event.aborted === true) sent = [];
    pi.appendEntry("saarthi:turn", { aborted: event.aborted === true, error });
  });
  // The last word, once all of the above holds.
  pi.on("session_start", (_, ctx) => void hears(ctx));

  /**
   * A question that stays open for whoever holds Pi's stdin (EXP-20261228-2d5kb5). Its first answer is the word, before any turn; each
   * one after it is the word and a mode, from the next call on. A prompt is no answer, and what is not understood changes nothing.
   */
  async function hears(ctx) {
    ctx.ui.setStatus("saarthi:gate", GIVEN.word);
    ctx.ui.setStatus("saarthi:mode", mode);
    for (;;) {
      const said = await ctx.ui.input("saarthi:mode", mode);
      if (said === undefined) return;
      if (key === undefined) {
        key = said;
        continue;
      }
      const to = said.startsWith(`${key}:`) ? said.slice(key.length + 1) : "";
      if (MODES.includes(to)) mode = to;
      ctx.ui.setStatus("saarthi:mode", mode);
      // A call that is held goes on being held, unless this mode would have asked nobody.
      for (const [id, call] of held) {
        let let_go = false;
        try {
          let_go = call.free();
        } catch {}
        if (!let_go) continue;
        ctx.ui.setStatus("saarthi:over", id);
        call.go.abort();
      }
    }
  }
}

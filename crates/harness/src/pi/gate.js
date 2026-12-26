// What stands between Pi and its tools in a session that saarthi's node started: each call is allowed by the session's mode, or put
// to a person through whoever holds Pi's stdin, and runs on their word alone. Pi has no such modes of its own.
//
// The node writes this file anew at each start, with what the session is given above it (`GIVEN`), and Pi loads no extension but
// this one and its own support for MCP. A handler that throws refuses the call, by Pi; so does everything here that is not sure.
import { realpathSync } from "node:fs";
import { dirname, isAbsolute, relative, resolve, sep } from "node:path";

const READS = { read: ["path"], ls: ["path"], grep: ["path", "glob"], find: ["path", "pattern"] };
const WRITES = ["edit", "write"];

/** Whether a path that a tool was given lies in `cwd`, whatever links it goes by. */
function inside(cwd, given, isNew) {
  // Pi takes `~`, `file:` addresses and other spellings of a name for places: only plain names are judged here.
  if (typeof given !== "string" || !/^[\x20-\x7e]+$/.test(given) || /^(~|file:)/i.test(given)) return false;
  if (given.split("/").includes("..")) return false;
  const top = realpathSync(cwd);
  const within = (path) => {
    const way = relative(top, path);
    return way === "" || (way !== ".." && !way.startsWith(`..${sep}`) && !isAbsolute(way));
  };
  const path = resolve(cwd, given);
  try {
    return within(realpathSync(path));
  } catch {
    // It is not there, or leads nowhere. To read it Pi would try other spellings; a new file goes into a directory that is there.
    if (!isNew) return false;
  }
  try {
    return within(realpathSync(dirname(path)));
  } catch {
    return false;
  }
}

/** A pattern names files too: one that begins elsewhere, or climbs, reaches out. */
const stays = (p) => p === undefined || (typeof p === "string" && !p.includes("..") && !/^[\s!{]*[/~]/.test(p));

function reads(cwd, tool, input) {
  if (!Object.hasOwn(READS, tool)) return false;
  return READS[tool].every((key) => (key === "path" ? inside(cwd, input.path ?? ".", false) : stays(input[key])));
}

function edits(cwd, tool, input) {
  if (!WRITES.includes(tool) || !inside(cwd, input.path, tool === "write")) return false;
  // What git, a shell or an editor runs by itself lies in such places: `.git/hooks`, `.envrc`, `.vscode`.
  return !input.path.split("/").some((part) => part.startsWith(".") && part !== ".");
}

export default function (pi) {
  const own = GIVEN.ask && `mcp__${GIVEN.ask.server}__${GIVEN.ask.tool}`;
  pi.on("tool_call", async (event, ctx) => {
    const { toolName: tool, input } = event;
    if (GIVEN.forbidden.includes(tool)) return { block: true, reason: `This session may not use ${tool}.` };
    if (tool === own || GIVEN.mode === "bypassPermissions" || GIVEN.allowed.includes(tool)) return;
    if (reads(ctx.cwd, tool, input)) return;
    if (GIVEN.mode === "acceptEdits" && edits(ctx.cwd, tool, input)) return;
    const call = JSON.stringify({ id: event.toolCallId, tool, input });
    // With the turn's signal it is over when the turn is: without, an interrupt waits for the answer.
    const said = await ctx.ui.input("saarthi:gate", call, { signal: ctx.signal });
    if (said === `${GIVEN.word}:allow`) return;
    const deny = `${GIVEN.word}:deny:`;
    const why = said?.startsWith(deny) ? said.slice(deny.length) : "";
    return { block: true, reason: why || "Nobody decided it, so it was not run." };
  });
  if (GIVEN.ask) {
    const { server, url, bearer, timeout } = GIVEN.ask;
    pi.registerMcpServer(server, { url, headers: { Authorization: `Bearer ${bearer}` }, exposure: "direct", timeout });
  }
  // Not left to Pi's default, by which a tool is there for scripts of a kind that this session cannot run.
  for (const [name, server] of Object.entries(GIVEN.servers)) pi.registerMcpServer(name, { ...server, exposure: "direct" });
  // Its end, for whoever reads the file and did not hear the stream.
  let error;
  pi.on("message_end", ({ message: m }) => {
    if (m.role === "assistant") error = m.stopReason === "error" ? m.errorMessage || "error" : undefined;
  });
  pi.on("agent_settled", (event) => pi.appendEntry("saarthi:turn", { aborted: event.aborted === true, error }));
  // The last word, once all of the above holds.
  pi.on("session_start", (_, ctx) => ctx.ui.setStatus("saarthi:gate", GIVEN.word));
}

// What a hook of the node's could be for a Pi that a person started: an extension in the person's own directory. It tells of
// each event over the node's unix socket, asks there before a tool runs, and takes what is said back: a prompt or a stop.
import { request } from "node:http";
import type { ExtensionAPI, ExtensionContext } from "@earendil-works/pi-coding-agent";

const socketPath = process.env.OBSERVER_SOCK;
const post = (path: string, body: unknown): Promise<any> =>
  new Promise((done, failed) => {
    const r = request({ socketPath, path, method: "POST", headers: { "content-type": "application/json" } }, (res) => {
      let text = "";
      res.on("data", (d) => (text += d)).on("end", () => done(text ? JSON.parse(text) : {}));
    });
    r.on("error", failed).end(JSON.stringify(body));
  });

export default function (pi: ExtensionAPI) {
  const who = (ctx: ExtensionContext) => ({ session: ctx.sessionManager.getSessionId(), file: ctx.sessionManager.getSessionFile(), cwd: ctx.cwd, mode: ctx.mode, pid: process.pid });
  const tell = (name: string) => (event: any, ctx: ExtensionContext) => void post("/hook", { name, ...who(ctx), aborted: event.aborted }).catch(() => {});
  let over = false;
  pi.on("session_start", (event, ctx) => {
    tell("session_start")(event, ctx);
    void (async () => {
      while (!over) {
        const word = await post("/next", who(ctx)).catch(() => undefined);
        if (word === undefined) return;
        if (word.prompt) pi.sendUserMessage(word.prompt, ctx.isIdle() ? {} : { deliverAs: "steer" });
        if (word.abort) ctx.abort();
      }
    })();
  });
  for (const name of ["agent_start", "agent_settled", "ui_prompt_start"] as const) pi.on(name as any, tell(name));
  pi.on("session_shutdown", async (event, ctx) => {
    over = true;
    await post("/hook", { name: "session_shutdown", ...who(ctx) }).catch(() => {});
  });
  pi.on("tool_call", async (event, ctx) => {
    const said = await post("/gate", { ...who(ctx), id: event.toolCallId, tool: event.toolName, input: event.input }).catch(() => ({}));
    if (said.refused) return { block: true, reason: said.refused };
  });
}

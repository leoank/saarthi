// The one way that is tried: a question that stays open, whose answers are a word that is in no file and a mode.
export default function (pi) {
  let mode = "manual", key;
  const held = new Map();
  const free = (tool) => mode === "bypassPermissions" || (mode === "acceptEdits" && tool === "write");
  pi.on("tool_call", async (event, ctx) => {
    if (free(event.toolName)) return;
    const stop = new AbortController();
    held.set(event.toolCallId, { tool: event.toolName, stop });
    const said = await ctx.ui.input("saarthi:gate", event.toolCallId, { signal: AbortSignal.any([ctx.signal, stop.signal].filter(Boolean)) });
    held.delete(event.toolCallId);
    if (stop.signal.aborted || said === `${key}:allow`) return;
    return { block: true, reason: "not allowed" };
  });
  pi.on("session_start", (_, ctx) => {
    void (async () => {
      for (;;) {
        const said = await ctx.ui.input("saarthi:mode", mode);
        if (said === undefined) return;
        if (key === undefined) { key = said; continue; }
        const to = said.startsWith(`${key}:`) ? said.slice(key.length + 1) : "";
        if (["manual", "acceptEdits", "bypassPermissions"].includes(to)) {
          mode = to;
          for (const [id, h] of held) if (free(h.tool)) { ctx.ui.setStatus("saarthi:over", id); h.stop.abort(); }
        }
        ctx.ui.setStatus("saarthi:mode", mode);
      }
    })();
  });
}

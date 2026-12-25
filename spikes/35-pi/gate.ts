// The gate as the node might write it: each tool call is put to whoever holds Pi's stdin, and runs only on their word.
// GATE is `confirm`, whose answer is yes or no; `input`, whose answer is a text, so a refusal can say why; or `deaf`, a
// confirm that does not end with the turn.
import type { ExtensionAPI } from "@earendil-works/pi-coding-agent";

export default function (pi: ExtensionAPI) {
  const how = process.env.GATE ?? "confirm";
  pi.on("tool_call", async (event, ctx) => {
    const call = JSON.stringify({ id: event.toolCallId, tool: event.toolName, input: event.input });
    const until = how === "deaf" ? {} : { signal: ctx.signal };
    if (how === "input") {
      const said = await ctx.ui.input("saarthi:gate", call, until);
      const answer = said === undefined ? { refused: "Nobody decided." } : JSON.parse(said);
      if (answer.refused !== undefined) return { block: true, reason: answer.refused };
      return;
    }
    if (!(await ctx.ui.confirm("saarthi:gate", call, until))) return { block: true, reason: "The user said no." };
  });
}

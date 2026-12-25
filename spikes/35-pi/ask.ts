// The node's question tool, given to one session with its bearer in the environment and in no file.
import type { ExtensionAPI } from "@earendil-works/pi-coding-agent";

export default function (pi: ExtensionAPI) {
  const { ASK_URL, ASK_BEARER, ASK_TIMEOUT } = process.env;
  delete process.env.ASK_BEARER;
  pi.registerMcpServer("saarthi", { url: ASK_URL!, headers: { Authorization: `Bearer ${ASK_BEARER}` }, exposure: "direct", timeout: Number(ASK_TIMEOUT) });
}

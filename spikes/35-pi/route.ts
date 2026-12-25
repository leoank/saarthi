// Where one session's requests go, from its environment: nothing is written to the person's own ~/.pi. KEYED gives the dummy as
// the provider's key too.
import type { ExtensionAPI } from "@earendil-works/pi-coding-agent";

export default function (pi: ExtensionAPI) {
  const base = process.env.SAARTHI_API!;
  delete process.env.SAARTHI_API;
  const key = process.env.KEYED ? { apiKey: "saarthi-proxied" } : {};
  pi.registerProvider("anthropic", { baseUrl: `${base}/anthropic`, ...key });
  pi.registerProvider("openai", { baseUrl: `${base}/openai/v1`, ...key });
}

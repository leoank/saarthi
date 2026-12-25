// Where one session's requests go, from its environment: nothing is written to the person's own ~/.pi. KEYED gives the dummy as
// the provider's key too; DROP puts it in the place of whatever credential a request has, before it leaves Pi.
import type { ExtensionAPI } from "@earendil-works/pi-coding-agent";

export default function (pi: ExtensionAPI) {
  const base = process.env.SAARTHI_API!;
  delete process.env.SAARTHI_API;
  const key = process.env.KEYED ? { apiKey: "saarthi-proxied" } : {};
  pi.registerProvider("anthropic", { baseUrl: `${base}/anthropic`, ...key });
  pi.registerProvider("openai", { baseUrl: `${base}/openai/v1`, ...key });
  if (process.env.DROP)
    // The credential is not among these headers: Pi's clients add it, unless it is given here.
    pi.on("before_provider_headers", (event, ctx) => {
      if (ctx.model?.provider === "anthropic") event.headers["x-api-key"] = "saarthi-proxied";
      else event.headers["Authorization"] = "Bearer saarthi-proxied";
    });
}

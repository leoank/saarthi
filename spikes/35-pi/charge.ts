// The id of the request that gave an answer, kept beside it: Pi's own records have none, and the hub's relay knows by it which
// account paid (ADR-0092).
import type { ExtensionAPI } from "@earendil-works/pi-coding-agent";

export default function (pi: ExtensionAPI) {
  let request: string | undefined;
  pi.on("after_provider_response", (event) => {
    request = event.headers["request-id"] ?? event.headers["x-request-id"];
  });
  pi.on("message_end", (event: any) => {
    if (event.message.role !== "assistant" || !request) return;
    pi.appendEntry("saarthi:request", { request, message: event.message.responseId });
    request = undefined;
  });
}

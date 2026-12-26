// Loaded before the one that is tried: whatever would leave the machine is written down and refused.
import { appendFileSync } from "node:fs";
const log = process.env.GUARD_LOG;
globalThis.fetch = async (input, init) => {
  const r = new Request(input, init);
  const had = ["authorization", "x-api-key", "x-goog-api-key"].filter((h) => r.headers.get(h)).map((h) => [h, r.headers.get(h)]);
  appendFileSync(log, JSON.stringify({ url: r.url, had }) + "\n");
  throw new Error("nothing leaves this machine");
};
export default function () {}

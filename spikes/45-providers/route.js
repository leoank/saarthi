// What `gate.js` would get beside the gate: a session under an account of the hub's sends what goes to the account's provider over the node's
// socket, with a dummy in the place of any credential, and nothing to any other provider. Pi's addresses stay as they are, as what Pi sends goes by
// them: Anthropic's threads, OpenAI's cache.
import { request } from "node:http";
import { Readable } from "node:stream";

const ACCOUNT = { provider: process.env.ACCOUNT_PROVIDER, socket: process.env.ACCOUNT_SOCKET };
delete process.env.ACCOUNT_SOCKET;
const PROVIDERS = {
  anthropic: { host: "api.anthropic.com", header: "x-api-key", dummy: "saarthi-proxied" },
  // One that does not begin so Pi takes for a ChatGPT login.
  openai: { host: "api.openai.com", header: "Authorization", dummy: "Bearer sk-saarthi-proxied" },
  google: { host: "generativelanguage.googleapis.com", header: "x-goog-api-key", dummy: "saarthi-proxied" },
};
const own = PROVIDERS[ACCOUNT.provider];
const REFUSED = "saarthi-refused";
const before = globalThis.fetch;
globalThis.fetch = async (input, init) => {
  const asked = new Request(input, init);
  const url = new URL(asked.url);
  if (asked.headers.has(REFUSED)) throw new Error(asked.headers.get(REFUSED));
  if (url.hostname !== own.host) return before(input, init);
  const body = Buffer.from(await asked.arrayBuffer());
  return await new Promise((done, failed) => {
    const headers = { ...Object.fromEntries(asked.headers), host: url.host, "content-length": String(body.length) };
    const r = request({ socketPath: ACCOUNT.socket, path: url.pathname + url.search, method: asked.method, headers, signal: asked.signal }, (res) => {
      const given = new Headers();
      for (const [k, v] of Object.entries(res.headers)) if (v !== undefined) given.set(k, String(v));
      done(new Response(Readable.toWeb(res), { status: res.statusCode, headers: given }));
    });
    r.on("error", failed).end(body);
  });
};

export default function (pi) {
  if (process.env.WITHOUT_REFUSAL) return void pi.on("before_provider_headers", (e, ctx) => {
    if (ctx.model?.provider === ACCOUNT.provider) e.headers[own.header] = own.dummy;
  });
  pi.on("before_provider_headers", (event, ctx) => {
    // A handler that throws stops nothing: Pi says so and sends the request all the same. `fetch` stops it.
    if (ctx.model?.provider !== ACCOUNT.provider)
      event.headers[REFUSED] = `this session is on an account of ${ACCOUNT.provider}'s, and ${ctx.model?.provider} is another provider: go on under an account of theirs`;
    else event.headers[own.header] = own.dummy;
  });
}

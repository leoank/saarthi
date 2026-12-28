// What `gate.js` would get beside the gate for an account at a server that Pi does not know: the server's name and models are told to Pi, and
// each request of a model goes over the node's socket, by a mark that is set for this provider alone and not by its host.
import { request } from "node:http";
import { Readable } from "node:stream";

const OWN = JSON.parse(process.env.ACCOUNT_OWN); // { provider, socket, dummy, models }
delete process.env.ACCOUNT_OWN;
const MARK = "saarthi-account", REFUSED = "saarthi-refused";
const before = globalThis.fetch;
globalThis.fetch = async (input, init) => {
  const asked = new Request(input, init);
  if (asked.headers.has(REFUSED)) throw new Error(asked.headers.get(REFUSED));
  if (!asked.headers.has(MARK)) return before(input, init);
  const headers = Object.fromEntries(asked.headers);
  delete headers[MARK];
  const body = Buffer.from(await asked.arrayBuffer());
  const url = new URL(asked.url);
  // The person's own configuration may have another address for this name: what is asked for is the end of its path.
  const path = `/v1${url.pathname.slice(url.pathname.lastIndexOf("/v1/") + 3)}`;
  return await new Promise((done, failed) => {
    const r = request({ socketPath: OWN.socket, path, method: asked.method, headers: { ...headers, host: "saarthi", "content-length": String(body.length) }, signal: asked.signal }, (res) => {
      const given = new Headers();
      for (const [k, v] of Object.entries(res.headers)) if (v !== undefined) given.set(k, String(v));
      done(new Response(Readable.toWeb(res), { status: res.statusCode, headers: given }));
    });
    r.on("error", failed).end(body);
  });
};

export default function (pi) {
  pi.registerProvider(OWN.provider, { name: OWN.provider, api: "openai-completions", baseUrl: "http://saarthi.invalid/v1", apiKey: OWN.dummy, models: OWN.models });
  pi.on("before_provider_headers", (event, ctx) => {
    if (ctx.model?.provider !== OWN.provider)
      event.headers[REFUSED] = `this session is on an account of ${OWN.provider}'s, and ${ctx.model?.provider} is another provider: go on under an account of theirs`;
    else Object.assign(event.headers, { [MARK]: "1", Authorization: `Bearer ${OWN.dummy}` });
  });
}

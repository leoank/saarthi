// Pi's requests to `http://saarthi.invalid/...` carried over a unix socket, which Pi has no setting for: the process's `fetch` is
// replaced, as Pi's clients call it for each request. Everything else goes where it went.
import { request } from "node:http";
import { Readable } from "node:stream";

const socketPath = process.env.SAARTHI_API_SOCK!;
const before = globalThis.fetch;
globalThis.fetch = async (input: any, init?: any) => {
  const asked = new Request(input, init);
  const url = new URL(asked.url);
  if (url.hostname !== "saarthi.invalid") return before(input, init);
  const body = Buffer.from(await asked.arrayBuffer());
  return await new Promise<Response>((done, failed) => {
    const headers = { ...Object.fromEntries(asked.headers), "content-length": String(body.length) };
    const r = request({ socketPath, path: url.pathname + url.search, method: asked.method, headers, signal: asked.signal }, (res) => {
      const given = new Headers();
      for (const [k, v] of Object.entries(res.headers)) if (v !== undefined) given.set(k, String(v));
      done(new Response(Readable.toWeb(res) as any, { status: res.statusCode, headers: given }));
    });
    r.on("error", failed).end(body);
  });
};

export default function () {}

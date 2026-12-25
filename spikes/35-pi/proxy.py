#!/usr/bin/env python3
"""The node's API proxy as `crates/node/src/claude_api.rs` is, grown by a provider: it lets through a provider's list of paths,
takes the session's credential out, puts the account's in, and streams the answer.

    proxy.py <port|socket path> <secret> <the model's port> <log.jsonl> <state file>

A request's path is `/<secret>/<provider>/v1/...`. The state file says what else to do: `403` or `502` answers so by itself."""
import http.client, http.server, json, os, socketserver, sys, urllib.parse

where, secret, up, log, state = sys.argv[1], sys.argv[2], int(sys.argv[3]), open(sys.argv[4], "a", buffering=1), sys.argv[5]
REAL = {"anthropic": ("x-api-key", "real-anthropic"), "openai": ("authorization", "Bearer real-openai"), "gemini": ("x-goog-api-key", "real-gemini")}
PATHS = {"anthropic": ["/v1/messages", "/v1/models"], "openai": ["/v1/responses", "/v1/chat/completions", "/v1/models"], "gemini": ["/v1beta/models/"]}
MINE = {"host", "authorization", "x-api-key", "x-goog-api-key", "connection", "keep-alive", "proxy-connection", "proxy-authorization", "te", "trailer", "transfer-encoding", "upgrade", "content-length"}


class H(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    log_message = lambda *_: None
    address_string = lambda self: "unix"

    def body(self):
        if "chunked" not in self.headers.get("transfer-encoding", ""):
            return self.rfile.read(int(self.headers.get("content-length") or 0))
        out = b""
        while size := int(self.rfile.readline(), 16):
            out += self.rfile.read(size)
            self.rfile.readline()
        self.rfile.readline()
        return out

    def say(self, code, why):
        data = json.dumps({"type": "error", "error": {"type": "saarthi", "message": why}}).encode()
        self.send_response(code), self.send_header("content-type", "application/json"), self.send_header("content-length", str(len(data))), self.end_headers()
        self.wfile.write(data)

    def do_CONNECT(self):
        log.write(json.dumps({"connect": self.path}) + "\n")
        self.say(403, "not on the list")

    def any(self):
        body = self.body()
        u = urllib.parse.urlsplit(self.path)  # whole when it was sent to a proxy
        parts = u.path.split("/", 3)
        provider, path = (parts[2], "/" + parts[3]) if len(parts) == 4 else ("", u.path)
        entry = {"path": u.path.replace(secret, "SECRET"), "as_a_proxy": bool(u.scheme), "had": {h: v for h in ("authorization", "x-api-key", "x-goog-api-key", "proxy-authorization") if (v := self.headers.get(h))}}
        told = open(state).read().strip() if os.path.exists(state) else ""
        ok = len(parts) == 4 and parts[1] == secret and any(path.startswith(p) for p in PATHS.get(provider, []))
        log.write(json.dumps(entry | {"let": ok and not told}) + "\n")
        if told:
            return self.say(int(told), {"403": "saarthi: the hub has no account named work", "502": "saarthi: the hub did not relay the request: it is away"}[told])
        if not ok:
            return self.say(403, f"saarthi does not relay {path}")
        c = http.client.HTTPConnection("127.0.0.1", up)
        name, value = REAL[provider]
        c.request(self.command, path + (f"?{u.query}" if u.query else ""), body, {k: v for k, v in self.headers.items() if k.lower() not in MINE} | {name: value})
        r = c.getresponse()
        self.send_response(r.status)
        for k, v in r.getheaders():
            if k.lower() not in MINE | {"server", "date"}:
                self.send_header(k, v)
        self.send_header("connection", "close"), self.end_headers()
        self.close_connection = True
        try:
            while data := r.read1(65536):
                self.wfile.write(data), self.wfile.flush()
        except OSError:
            c.close()

    do_GET = do_POST = any


class Unix(socketserver.ThreadingUnixStreamServer):
    daemon_threads = True


(http.server.ThreadingHTTPServer(("127.0.0.1", int(where)), H) if where.isdigit() else Unix(where, H)).serve_forever()

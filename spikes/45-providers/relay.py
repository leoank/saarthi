"""The node's proxy and the hub's relay in one, by the table of ADR-0108 as this experiment amends it: exact calls, the account's key in the place
of every credential that came, the hub's own words where a provider's answer is about the key, which is covered wherever else it stands, and a count of what each answer
used, read from a copy as it passes. `careful = False` passes everything on as it is, for the other half of the comparison."""
import http.client, http.server, json, os, re, socketserver, threading, urllib.parse

CALLS = {
    "anthropic": [("POST", r"/v1/messages"), ("POST", r"/v1/messages/count_tokens"), ("GET", r"/v1/models")],
    "openai": [("POST", r"/v1/responses"), ("GET", r"/v1/models")],
    "google": [("POST", r"/v1beta/models/[A-Za-z0-9._-]+:(streamGenerateContent|generateContent|countTokens)"), ("GET", r"/v1beta/models")],
}
QUERY = {"beta", "alt", "limit", "pageSize"}  # never Google's `key`
HEADER = {"anthropic": lambda k: ("x-api-key", k), "openai": lambda k: ("Authorization", f"Bearer {k}"), "google": lambda k: ("x-goog-api-key", k)}
OFF = {"host", "authorization", "x-api-key", "x-goog-api-key", "cookie", "connection", "keep-alive", "proxy-connection", "proxy-authorization", "te", "trailer", "transfer-encoding", "upgrade", "content-length", "accept-encoding"}
# What of an answer's head goes back: by name, as a header that nobody knows could have anything in it.
BACK = re.compile(r"content-type|retry-after|x-should-retry|request-id|x-request-id|(anthropic|x)-ratelimit-[a-z0-9-]+")


class Reader:
    """What an answer used: [fresh input, read from the cache, written to it, output with its thinking], and the letters since."""

    def __init__(self, provider):
        self.provider, self.part, self.used, self.letters, self.whole = provider, b"", None, 0, False

    def take(self, piece):
        self.part += piece
        *lines, self.part = self.part.split(b"\n")
        for l in lines:
            if l.startswith(b"data:"):
                try:
                    getattr(self, self.provider)(json.loads(l[5:]))
                except ValueError:
                    pass

    def anthropic(self, v):
        if v["type"] == "message_start":
            u = v["message"]["usage"]
        elif v["type"] == "message_delta":
            u, self.whole = v["usage"], True
        else:
            self.letters += len(v.get("delta", {}).get("text", ""))
            return
        self.used = [u["input_tokens"], u.get("cache_read_input_tokens", 0), u.get("cache_creation_input_tokens", 0), u["output_tokens"]]

    def openai(self, v):
        if v["type"] in ("response.completed", "response.incomplete", "response.failed") and (u := v["response"].get("usage")):
            d = u.get("input_tokens_details", {})
            read, wrote = d.get("cached_tokens", 0), d.get("cache_write_tokens", 0)
            self.used, self.whole = [u["input_tokens"] - read - wrote, read, wrote, u["output_tokens"]], True
        elif v["type"].endswith(".delta"):
            self.letters += len(v.get("delta", ""))

    def google(self, v):
        if u := v.get("usageMetadata"):
            read = u.get("cachedContentTokenCount", 0)
            self.used = [u.get("promptTokenCount", 0) - read, read, 0, u.get("candidatesTokenCount", 0) + u.get("thoughtsTokenCount", 0)]
        self.whole = any(c.get("finishReason") for c in v.get("candidates", []))


def words(provider, code, text, kind):
    """The hub's own refusal in the provider's shape of an error."""
    if provider == "google":
        return {"error": {"code": code, "message": text, "status": kind.upper()}}
    if provider == "openai":
        return {"error": {"message": text, "type": kind, "param": None, "code": kind}}
    return {"type": "error", "error": {"type": kind, "message": text}}


class Relay:
    def __init__(self, sock, provider, key, up):
        self.provider, self.key, self.up, self.careful, self.refuse, self.log = provider, key, up, True, None, []
        me = self

        class H(http.server.BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"
            log_message = lambda *_: None
            address_string = lambda self: "unix"

            def say(self, code, body, **headers):
                data = json.dumps(body).encode()
                self.send_response(code)
                for k, v in {"content-type": "application/json", "content-length": str(len(data)), **headers}.items():
                    self.send_header(k.replace("_", "-"), v)
                self.end_headers(); self.wfile.write(data)

            def any(self):
                body = self.rfile.read(int(self.headers.get("content-length") or 0))
                u = urllib.parse.urlsplit(self.path)
                e = {"call": f"{self.command} {u.path}", "had": {h: v for h in ("authorization", "x-api-key", "x-goog-api-key") if (v := self.headers.get(h))}, "for": self.headers.get("host"), "query": u.query}
                me.log.append(e)
                if me.refuse:
                    return self.say(me.refuse[0], words(me.provider, *me.refuse, "billing_error"), x_should_retry="false")
                if not any(self.command == m and re.fullmatch(p, u.path) for m, p in CALLS[me.provider]):
                    e["let"] = False
                    return self.say(403, words(me.provider, 403, f"saarthi does not relay {self.command} {u.path}", "permission_error"))
                query = urllib.parse.urlencode([(k, v) for k, v in urllib.parse.parse_qsl(u.query) if k in QUERY])
                c = http.client.HTTPConnection("127.0.0.1", me.up[me.provider])
                name, value = HEADER[me.provider](me.key)
                c.request(self.command, u.path + (f"?{query}" if query else ""), body, {k: v for k, v in self.headers.items() if k.lower() not in OFF} | {name: value, "accept-encoding": "identity"})
                r = c.getresponse()
                e["status"] = r.status
                if me.careful and (r.status in (401, 403) or 300 <= r.status < 400):
                    r.read()
                    about = "does not take the account's key: whoever added it has to look at it" if r.status < 300 or r.status > 399 else "answered with another address, which saarthi does not follow"
                    return self.say(403, words(me.provider, 403, f"saarthi: {me.provider} {about}", "permission_error"), x_should_retry="false")
                self.send_response(r.status)
                for k, v in r.getheaders():
                    if (BACK.fullmatch(k.lower()) and me.key not in v) if me.careful else k.lower() not in OFF:
                        self.send_header(k, v)
                self.send_header("connection", "close"); self.end_headers(); self.close_connection = True
                reader = e["read"] = Reader(me.provider)
                held, key = b"", me.key.encode()
                try:
                    while data := r.read1(65536):
                        reader.take(data)
                        if me.careful:
                            held += data
                            if key in held:
                                # As many letters, so that what is around it stays what it was.
                                e["covered"], held = True, held.replace(key, b"*" * len(key))
                            # As much is kept back as could be the beginning of the key.
                            keep = next((n for n in range(min(len(key) - 1, len(held)), 0, -1) if held.endswith(key[:n])), 0)
                            data, held = held[: len(held) - keep], held[len(held) - keep:]
                        self.wfile.write(data); self.wfile.flush()
                    self.wfile.write(held)
                except (OSError, http.client.HTTPException):
                    e["cut"] = True
                finally:
                    c.close()

            do_GET = do_POST = do_DELETE = any

        class Unix(socketserver.ThreadingUnixStreamServer):
            daemon_threads = True

        self.server = Unix(sock, H)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

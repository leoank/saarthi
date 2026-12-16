"""EXP-20261216-jz81e0 (second run: the request-id header too): a local forwarder between Claude Code and Anthropic's API that logs
what the hub's relay would see: each request's path, accept-encoding and stream flag, each
answer's status, content-type, content-encoding, and the message ids and usage in it. Only
metadata is logged; the conversation's text is not. Usage: forward.py <port> <log>. With
UPSTREAM_SOCKET set it forwards over that Unix socket (a node's proxy, on to the hub's relay)
instead of to Anthropic directly."""
import gzip, http.client, http.server, json, os, socket, sys, zlib

class UnixConnection(http.client.HTTPConnection):
    def __init__(self, path, timeout=120):
        super().__init__("localhost", timeout=timeout)
        self.unix_path = path
    def connect(self):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.settimeout(self.timeout)
        self.sock.connect(self.unix_path)

UP = "api.anthropic.com"
port, log = int(sys.argv[1]), open(sys.argv[2], "a")

def note(**k):
    log.write(json.dumps(k) + "\n"); log.flush()

def decode(body, enc):
    if enc == "gzip": return gzip.decompress(body)
    if enc == "deflate": return zlib.decompress(body)
    if enc == "br":
        try:
            import brotli
            return brotli.decompress(body)
        except ImportError:
            return None
    return body

def found(text):
    """Message ids and usage in an SSE stream or a JSON body."""
    out = []
    for line in text.splitlines():
        if line.startswith("data:"):
            try: d = json.loads(line[5:])
            except Exception: continue
            if d.get("type") == "message_start":
                m = d.get("message", {}); out.append({"event": "message_start", "id": m.get("id"), "usage": m.get("usage")})
            elif d.get("type") == "message_delta":
                out.append({"event": "message_delta", "usage": d.get("usage")})
    if not out:
        try:
            d = json.loads(text)
            if isinstance(d, dict) and d.get("type") == "message":
                out.append({"event": "json", "id": d.get("id"), "usage": d.get("usage")})
        except Exception: pass
    return out

class H(http.server.BaseHTTPRequestHandler):
    def do_POST(self): self.relay("POST")
    def do_GET(self): self.relay("GET")
    def log_message(self, *a): pass
    def relay(self, method):
        n = int(self.headers.get("content-length") or 0)
        body = self.rfile.read(n) if n else b""
        stream = None
        try: stream = json.loads(body).get("stream")
        except Exception: pass
        heads = {k: v for k, v in self.headers.items() if k.lower() not in ("host", "content-length", "connection")}
        via = os.environ.get("UPSTREAM_SOCKET")
        c = UnixConnection(via) if via else http.client.HTTPSConnection(UP, timeout=120)
        c.request(method, self.path, body=body, headers=heads)
        r = c.getresponse()
        raw = r.read()
        enc = r.getheader("content-encoding", "")
        plain = decode(raw, enc)
        note(path=self.path.split("?")[0], request_id=r.getheader("request-id"), accept_encoding=self.headers.get("accept-encoding"), stream=stream,
             status=r.status, content_type=r.getheader("content-type"), content_encoding=enc,
             readable=plain is not None, messages=found(plain.decode("utf-8", "replace")) if plain is not None else None)
        self.send_response(r.status)
        for k, v in r.getheaders():
            if k.lower() not in ("transfer-encoding", "connection", "content-length"):
                self.send_header(k, v)
        self.send_header("content-length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

http.server.ThreadingHTTPServer(("127.0.0.1", port), H).serve_forever()

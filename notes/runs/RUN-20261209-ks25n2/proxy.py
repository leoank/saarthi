"""A Unix-socket proxy in front of the node's per-session Claude API socket (ADR-0051).

Usage: proxy.py <listen socket> <file naming the upstream socket> <out.jsonl>

Forwards each request as it came and writes one line per request: its path, model, field
names, system prompt (cut), last two turns (cut), max_tokens and the answer's text (cut).
Never a header's value. The upstream socket is read from the file at each request, as the
session's shim writes it when it starts.
"""

import http.client
import json
import os
import socket
import socketserver
import sys
from http.server import BaseHTTPRequestHandler

listen, upstream_file, out_path = sys.argv[1:4]
out = open(out_path, "a")


def cut(s, n):
    return s if len(s) <= n else s[:n] + f"…(+{len(s) - n})"


def text_of(content):
    if isinstance(content, str):
        return content
    return " ".join(b.get("text", f"<{b.get('type')}>") for b in content if isinstance(b, dict))


class Conn(http.client.HTTPConnection):
    def __init__(self, path):
        super().__init__("localhost")
        self.unix = path

    def connect(self):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.connect(self.unix)


class Handler(BaseHTTPRequestHandler):
    def address_string(self):
        return "unix"

    def log_message(self, *a):
        pass

    def forward(self, method):
        n = int(self.headers.get("content-length", 0))
        body = self.rfile.read(n) if n else None
        rec = {"method": method, "path": self.path, "headers": sorted(k.lower() for k in self.headers.keys())}
        try:
            j = json.loads(body) if body else {}
            rec["model"] = j.get("model")
            rec["fields"] = sorted(j.keys())
            sysp = j.get("system")
            rec["system"] = cut(sysp if isinstance(sysp, str) else text_of(sysp or []), 1500)
            msgs = j.get("messages") or []
            rec["messages"] = len(msgs)
            rec["last_messages"] = [
                {"role": m.get("role"), "text": cut(text_of(m.get("content", "")), 3000)} for m in msgs[-2:]
            ]
            rec["max_tokens"] = j.get("max_tokens")
            rec["stream"] = j.get("stream")
        except Exception as e:  # noqa: BLE001 - a record of what could not be read
            rec["unparsed"] = str(e)
        conn = Conn(open(upstream_file).read().strip())
        headers = {k: v for k, v in self.headers.items() if k.lower() not in ("content-length", "accept-encoding")}
        conn.request(method, self.path, body=body, headers=headers)
        r = conn.getresponse()
        data = r.read()
        ctype = r.getheader("content-type", "")
        answer = []
        if "event-stream" in ctype:
            for line in data.decode(errors="replace").splitlines():
                if line.startswith("data:"):
                    try:
                        ev = json.loads(line[5:])
                    except ValueError:
                        continue
                    d = ev.get("delta") or {}
                    if d.get("type") == "text_delta":
                        answer.append(d.get("text", ""))
        else:
            try:
                j = json.loads(data)
                if isinstance(j, dict):
                    answer = [text_of(j.get("content", []))]
            except ValueError:
                pass
        rec["status"] = r.status
        rec["answer"] = cut("".join(answer), 3000)
        out.write(json.dumps(rec) + "\n")
        out.flush()
        self.send_response(r.status)
        for k, v in r.getheaders():
            if k.lower() not in ("content-length", "transfer-encoding", "content-encoding", "connection"):
                self.send_header(k, v)
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self):
        self.forward("POST")

    def do_GET(self):
        self.forward("GET")


class Server(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
    daemon_threads = True


if os.path.exists(listen):
    os.unlink(listen)
Server(listen, Handler).serve_forever()

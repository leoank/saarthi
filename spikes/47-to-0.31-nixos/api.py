#!/usr/bin/env python3
"""What stands in for the Claude API: it answers all, says how much of the account is used, and writes down whose token each
request had."""
import http.server, os, time


class Api(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *a):
        pass

    def answer(self, body, kind):
        self.send_response(200); self.send_header("content-type", kind); self.send_header("content-length", str(len(body)))
        self.send_header("anthropic-ratelimit-unified-7d-utilization", "0.2"); self.send_header("anthropic-ratelimit-unified-7d-reset", str(int(time.time()) + 86400))
        self.end_headers(); self.wfile.write(body)

    def do_GET(self):
        self.answer(b'{"data":[]}', "application/json")

    def do_POST(self):
        self.rfile.read(int(self.headers.get("content-length", 0)))
        with open("/run/asked", "a") as f:
            f.write(self.headers.get("authorization", "none") + "\n")
        self.answer(b'event: x\ndata: {"type":"message_start","message":{"model":"claude-opus-5-6","usage":{"input_tokens":3,"output_tokens":0}}}\n\nevent: x\ndata: {"type":"message_delta","usage":{"output_tokens":5}}\n\n', "text/event-stream")


http.server.ThreadingHTTPServer(("127.0.0.1", 8080), Api).serve_forever()

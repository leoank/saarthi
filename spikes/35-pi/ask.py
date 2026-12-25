#!/usr/bin/env python3
"""The node's question tool as `crates/node/src/questions.rs` serves it: MCP over HTTP, one tool, a bearer, the call held with
keepalives in an event stream until it is answered. ask.py <port> <bearer> <seconds a person takes> <log.jsonl>"""
import http.server, json, sys, time

port, bearer, takes, log = int(sys.argv[1]), sys.argv[2], float(sys.argv[3]), open(sys.argv[4], "a", buffering=1)
SCHEMA = {"type": "object", "required": ["questions"], "properties": {"questions": {"type": "array", "items": {"type": "object"}}}}


class H(http.server.BaseHTTPRequestHandler):
    log_message = lambda *_: None

    def do_POST(self):
        m = json.loads(self.rfile.read(int(self.headers["content-length"])))
        log.write(json.dumps({"t": round(time.time(), 2), "method": m.get("method"), "id": m.get("id"), "bearer": self.headers.get("authorization"), "params": m.get("params")}) + "\n")
        if self.headers.get("authorization") != f"Bearer {bearer}":
            return self.say(401, b"")
        if m.get("id") is None:
            return self.say(202, b"")
        if m["method"] == "tools/call":
            self.send_response(200), self.send_header("content-type", "text/event-stream"), self.end_headers()
            end = time.time() + takes
            try:
                while time.time() < end:
                    time.sleep(0.5)
                    self.wfile.write(b": waiting for the person\n\n"), self.wfile.flush()
                self.wfile.write(b"event: message\ndata: " + self.of(m, {"content": [{"type": "text", "text": "The person answered:\n- Which tea?\n  Sencha\n"}], "isError": False}) + b"\n\n")
            except OSError:
                log.write(json.dumps({"t": round(time.time(), 2), "method": "hung up", "id": m["id"]}) + "\n")
            return
        self.say(200, self.of(m, {
            "initialize": {"protocolVersion": (m.get("params") or {}).get("protocolVersion"), "capabilities": {"tools": {}}, "serverInfo": {"name": "saarthi", "version": "0"}},
            "tools/list": {"tools": [{"name": "ask_user_question", "description": "Ask the person.", "inputSchema": SCHEMA}]},
        }.get(m["method"], {})))

    def of(self, m, result):
        return json.dumps({"jsonrpc": "2.0", "id": m["id"], "result": result}).encode()

    def do_GET(self):
        self.say(405, b"")

    def say(self, code, body):
        self.send_response(code), self.send_header("content-type", "application/json"), self.send_header("content-length", str(len(body))), self.end_headers()
        self.wfile.write(body)


http.server.ThreadingHTTPServer(("127.0.0.1", port), H).serve_forever()

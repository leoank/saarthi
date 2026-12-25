#!/usr/bin/env python3
"""EXP-20261225-e3a6d1: whether a session begun at a terminal hears of the node's question tool when it is resumed
headless, and whether it asks through it. OUT=<a scratch directory>; a line of JSON for each turn."""
import http.server, json, os, re, shutil, subprocess, sys, threading, time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = f"{HERE}/../.."
OUT = os.path.realpath(os.environ["OUT"]) + f"/ask-{int(time.time())}"
sys.argv[1:] = [OUT]
os.makedirs(OUT)
sys.path[:0] = [f"{HERE}/../31-agents", f"{HERE}/../19-fork"]
import fork as f19
from session import Session

TOOL = "mcp__saarthi__ask_user_question"
# As the node says them: read out of its source, so that what is tried is what it has.
unquoted = lambda s: re.sub(r"\\\n\s*", "", s).replace('\\"', '"')
asks = open(f"{REPO}/crates/harness/src/claude/mod.rs").read().split("fn ask_prompt")[1]
PROMPT = unquoted(re.search(r'format!\(\s*"(.*?)"\s*\)', asks, re.S)[1]).format(tool=TOOL)
SAYS = re.search(r'"name": NAME,\s*"description": "(.*?)",', open(f"{REPO}/crates/node/src/questions.rs").read(), re.S)[1]
CODEWORD = " The codeword is KESTREL."
WANT = ("I want to paint my garden shed one colour. Before you do or suggest anything, let me choose between red, green and "
        "blue. When I have chosen, reply with the single word of my choice.")
text = {"type": "string"}
option = {"type": "object", "required": ["label", "description"], "properties": {"label": text, "description": text}}
question = {"type": "object", "required": ["question", "header", "options", "multiSelect"],
            "properties": {"question": text, "header": text, "multiSelect": {"type": "boolean"},
                           "options": {"type": "array", "minItems": 2, "maxItems": 4, "items": option}}}
SCHEMA = {"type": "object", "required": ["questions"],
          "properties": {"questions": {"type": "array", "minItems": 1, "maxItems": 4, "items": question}}}
asked = []


class Mcp(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        m = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        r = {}
        if m["method"] == "initialize":
            r = {"protocolVersion": m["params"]["protocolVersion"], "capabilities": {"tools": {}},
                 "serverInfo": {"name": "saarthi", "version": "0"}}
        elif m["method"] == "tools/list":
            r = {"tools": [{"name": "ask_user_question", "description": SAYS, "inputSchema": SCHEMA}]}
        elif m["method"] == "tools/call":
            asked.append(m["params"]["arguments"])
            q = m["params"]["arguments"]["questions"][0]["question"]
            r = {"content": [{"type": "text", "text": json.dumps({"answers": {q: "Blue"}})}]}
        body = json.dumps({"jsonrpc": "2.0", "id": m.get("id"), "result": r}).encode() if "id" in m else b""
        self.send_response(200 if body else 202)
        self.send_header("Content-Type", "application/json"), self.send_header("Content-Length", str(len(body)))
        self.end_headers(), self.wfile.write(body)

    def do_GET(self):
        self.send_response(405), self.end_headers()

    def log_message(self, *_):
        pass


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Mcp)
threading.Thread(target=server.serve_forever, daemon=True).start()
CONFIG = json.dumps({"mcpServers": {"saarthi": {"type": "http", "url": f"http://127.0.0.1:{server.server_port}/mcp"}}})
ASKS = ["--mcp-config", CONFIG, "--allowedTools", TOOL]


def resume(case, n, sid, drop=(), told=True):
    cfg, new = f"{OUT}/{case}-{n}", f19.new_id()
    shutil.copytree(first.cfg, cfg, ignore=shutil.ignore_patterns("sessions"))
    at = lambda s: f"{cfg}/projects/{f19.enc(first.cwd)}/{s}.jsonl"
    raw = open(at(sid)).read()
    open(at(new), "w").write(f19.fork(raw, [], new, paths="none", ids="new", drop=drop))
    del asked[:]
    args = ["-p", "--output-format", "stream-json", "--verbose", "--model", "haiku", "--resume", new, *ASKS]
    args += ["--append-system-prompt", PROMPT + CODEWORD] if told else []
    r = subprocess.run([f"{HERE}/../19-fork/turn.sh", cfg, first.cwd, *args, "--", WANT], stdin=subprocess.DEVNULL,
                       capture_output=True, text=True, timeout=240)
    said = [json.loads(l) for l in r.stdout.replace("\r", "").splitlines() if l.startswith("{")]
    calls = [b["name"] for d in said if d["type"] == "assistant" for b in d["message"]["content"] if b["type"] == "tool_use"]
    init = next((d for d in said if d.get("subtype") == "init"), {})
    end = next((d for d in said if d["type"] == "result"), {})
    lines = [json.loads(l) for l in open(at(end.get("session_id", new)))]
    shape = [d for d in lines if d["type"] == "api-request-shape"][-1:]
    print(json.dumps({"case": case, "n": n, "snapshots": raw.count("prompt_snapshot"), "shapes": len(shape),
                      "told": "KESTREL" in json.dumps(shape), "offered": TOOL in init.get("tools", []),
                      "asked": len(asked), "calls": calls, "error": end.get("is_error", r.stderr[-300:]),
                      "end": str(end.get("result"))[-160:]}), flush=True)


first = Session("terminal", kind="wrapped")
first.turn("Reply with the single word: ok", quiet=4, secs=60)
first.stop()
for n in range(3):
    resume("today", n, first.sid)
    resume("dropped", n, first.sid, drop=("prompt_snapshot",))
    resume("tool alone".replace(" ", "-"), n, first.sid, told=False)

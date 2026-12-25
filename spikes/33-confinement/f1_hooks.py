#!/usr/bin/env python3
"""EXP-20261225-bey1k7, P5 and P6: two sessions of one profile, with one settings file whose command hooks name their
socket by a variable that each session is started with. Two haiku turns."""
import json, os, socketserver, threading

from sandbox import ROOT, account, built, claude, policy, profile, result

box, state = built("box"), profile("one")
events = ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "Stop", "SessionEnd"]
hook = {"type": "command", "timeout": 10,
        "command": "/usr/bin/curl -s --max-time 5 --unix-socket \"$SAARTHI_HOOK_SOCK\" -X POST --data-binary @- http://hook/hook"}
json.dump({"hooks": {e: [{"hooks": [hook]}] for e in events}}, open(f"{state}/claude/settings.json", "w"))
came = {"a": [], "b": []}


def listen(name):
    class H(socketserver.StreamRequestHandler):
        def handle(self):
            size = 0
            while (h := self.rfile.readline()) not in (b"\r\n", b""):
                if h.lower().startswith(b"content-length:"):
                    size = int(h.split(b":")[1])
                if h.lower().startswith(b"expect:"):
                    self.wfile.write(b"HTTP/1.1 100 Continue\r\n\r\n")
            v = json.loads(self.rfile.read(size))
            came[name].append((v["hook_event_name"], v["session_id"]))
            self.wfile.write(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}")

    os.makedirs(f"{state}/sessions/{name}")
    srv = socketserver.ThreadingUnixStreamServer(f"{state}/sessions/{name}/hook.sock", H)
    threading.Thread(target=srv.serve_forever, daemon=True).start()


def session(name, said):
    sock = f"{state}/sessions/{name}/hook.sock"
    p = policy(state, SAARTHI_HOOK_SOCK=sock)
    ask = "With Bash, run exactly: echo \"$SAARTHI_HOOK_SOCK\" . Then answer with the single word done."
    out, err = account(name, [f"{box}/bin/box", p, "--", claude(), "-p", "--output-format", "stream-json", "--verbose",
                              "--model", "haiku", "--allowedTools", "Bash", "--", ask], p)
    tool = [str(b.get("content")) for d in out if d["type"] == "user" for b in d["message"]["content"] if isinstance(b, dict)]
    last = out[-1] if out else {}
    said[name] = {"session": next((d["session_id"] for d in out if d.get("subtype") == "init"), None),
                  "error": last.get("is_error"), "sees_own": any(sock in t for t in tool), "err": err if last.get("is_error", True) else ""}


said = {}
for n in came:
    listen(n)
both = [threading.Thread(target=session, args=(n, said)) for n in came]
[t.start() for t in both], [t.join() for t in both]
for n in came:
    s = said[n]
    s["hooks"] = [e for e, _ in came[n]]
    s["only_its_own"] = {i for _, i in came[n]} == {s["session"]}
    print(n, s)
result(**{n: {k: v for k, v in said[n].items() if k != "session"} for n in said}, turns=2)

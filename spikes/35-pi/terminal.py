#!/usr/bin/env python3
"""EXP-20261225-eza01j, P9: a Pi at a terminal that a person started. Followed from its file alone; then with observer.ts in the
person's own directory. And what the keys do that `saarthi run` would type."""
import glob, http.server, json, os, pty, queue, select, shutil, socketserver, subprocess, sys, termios, threading, time

from agent import HERE, HOME, OUT, ROOT, WORK, check, confined, model, note, result
from pi import AGENT, PI, models

n, log = model()
models(f"http://127.0.0.1:{n}")
files = lambda: sorted(glob.glob(f"{AGENT}/sessions/*/*.jsonl"), key=os.path.getmtime)
lines = lambda f: [json.loads(l) for l in open(f)]


class Terminal:
    def __init__(self, *more, env={}):
        self.fd, inner = pty.openpty()
        termios.tcsetwinsize(inner, (40, 120))
        self.p = confined([f"{PI}/bin/pi", "--model", "anthropic/claude-sonnet-5", *more], {"PI_OFFLINE": "1", "TERM": "xterm-256color", **env}, stdin=inner, stdout=inner, stderr=inner)
        os.close(inner)
        self.screen = b""
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        while True:
            try:
                got = os.read(self.fd, 65536)
            except OSError:
                return
            if not got:
                return
            self.screen += got

    def type(self, text, enter=True):
        os.write(self.fd, text.encode())
        time.sleep(0.3)
        if enter:
            os.write(self.fd, b"\r")


def wait(what, secs=15):
    end = time.time() + secs
    while time.time() < end:
        if r := what():
            return r
        time.sleep(0.02)


# ---- from the file alone
t = Terminal()
time.sleep(4)
note("a session with nothing asked has a file", files())
t.type("do: slow 2 a first answer")
asked = wait(lambda: len(log()) or None) or time.time()
there = wait(lambda: files() and any(e.get("message", {}).get("role") == "user" for e in lines(files()[-1])) and time.time(), 6)
answered = wait(lambda: files() and [e for e in lines(files()[-1]) if e.get("message", {}).get("role") == "assistant"] and time.time())
now = time.time()
r = log()[-1]
f = files()[-1]
stamp = [e for e in lines(f) if e.get("message", {}).get("role") == "assistant"][-1]
note("the prompt's line is there while the model answers", bool(there and answered and there < answered - 1), "the answer's line, after it was said", f"{(answered or 0) - r['t']:.2f}s after the request")
note("the file", os.path.basename(f), [e["type"] for e in lines(f)])
at = len(lines(f))
t.type('do: tool bash {"command": "sleep 1; echo hi"} ;; say done')
wait(lambda: any(e.get("message", {}).get("role") == "toolResult" for e in lines(f)[at:]))
wait(lambda: lines(f)[-1].get("message", {}).get("stopReason") == "stop" and len(lines(f)) > at + 2)
new = lines(f)[at:]
check("P9 its turns can be read from the file", [e["message"]["role"] for e in new] == ["user", "assistant", "toolResult", "assistant"] and new[-1]["message"]["stopReason"] == "stop", [(e["message"]["role"], e["message"].get("stopReason")) for e in new])
note("nothing in the file marks the turn's end but the last answer's stopReason", new[-1]["type"])
check("P9 its tools ran with no question", new[2]["message"]["isError"] is False)
at = len(lines(f))
t.type("do: slow 20 a long one")
wait(lambda: any(e.get("message", {}).get("role") == "user" for e in lines(f)[at:]))
note("a later prompt's line, against its request", f"{time.time() - log()[-1]['t']:.2f}s", "answers since", len(lines(f)) - at - 1)
time.sleep(1.5)
os.write(t.fd, b"\x1b")
end = wait(lambda: len(lines(f)) > at + 1 and lines(f)[-1])
note("Escape typed in a turn", {k: end["message"].get(k) for k in ("role", "stopReason", "errorMessage")} if end else None)
check("Escape interrupts, and the file says so", end and end["message"].get("stopReason") == "aborted")
at = len(lines(f))
t.type("/model anthropic/claude-opus-5")  # the first Enter takes the list that opened, the second sends it
time.sleep(0.5)
os.write(t.fd, b"\r")
m = wait(lambda: next((e for e in lines(f)[at:] if e["type"] == "model_change"), None), 5)
note("/model typed", {k: m[k] for k in ("provider", "modelId")} if m else None, "saved as the default", open(f"{AGENT}/settings.json").read() if os.path.exists(f"{AGENT}/settings.json") else None)
open(f"{OUT}/screen.txt", "wb").write(t.screen[-6000:].replace(ROOT.encode(), b"ROOT"))
note("other traces of a running session", subprocess.run("ls -A " + AGENT + "; ls -A " + f"{ROOT}/tmp", shell=True, capture_output=True, text=True).stdout.split())
os.write(t.fd, b"\x04")
note("ctrl-d: exit", wait(lambda: t.p.poll() is not None and [t.p.returncode], 8), "the file's last line", lines(f)[-1]["type"])

# ---- with an extension of ours in the person's directory
sock, seen, words, gates = f"{ROOT}/node.sock", [], queue.Queue(), []


class H(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        b = json.loads(self.rfile.read(int(self.headers.get("content-length") or 0)) if self.headers.get("content-length") else self.chunk())
        seen.append((self.path, b))
        out = {}
        if self.path == "/next":
            out = words.get()
        elif self.path == "/gate":
            time.sleep(2)
            out = {"refused": "Not from the phone."} if "no" in json.dumps(b["input"]) else {}
        data = json.dumps(out).encode()
        self.send_response(200), self.send_header("content-length", str(len(data))), self.end_headers()
        self.wfile.write(data)

    def chunk(self):
        out = b""
        while size := int(self.rfile.readline(), 16):
            out += self.rfile.read(size)
            self.rfile.readline()
        self.rfile.readline()
        return out

    address_string = lambda self: "unix"
    log_message = lambda *_: None


server = socketserver.ThreadingUnixStreamServer(sock, H)
server.daemon_threads = True
threading.Thread(target=server.serve_forever, daemon=True).start()
shutil.copy(f"{HERE}/observer.ts", f"{AGENT}/extensions/observer.ts")
t = Terminal(env={"OBSERVER_SOCK": sock})
first = wait(lambda: next((b for p, b in seen if p == "/hook"), None))
note("the first word", {k: str(v).replace(ROOT, "ROOT") for k, v in (first or {}).items()})
names = lambda: [b["name"] for p, b in seen if p == "/hook"]
t.type('do: tool bash {"command": "echo no"} ;; echo')
wait(lambda: "agent_settled" in names())
check("an extension in the person's directory gates a session of theirs, with our words", log()[-1]["said"][-1] == ["tool", "error: Not from the phone."], log()[-1]["said"][-1])
k = len(names())
words.put({"prompt": "do: slow 15 from the phone"})
wait(lambda: "agent_start" in names()[k:])
time.sleep(1.5)
words.put({"prompt": "do: say steered from the phone"})
time.sleep(0.5)
words.put({"abort": True})
wait(lambda: "agent_settled" in names()[k:])
time.sleep(1)
tail = [(e["message"]["role"], e["message"].get("stopReason"), str(e["message"].get("content"))[:60]) for e in lines(first["file"])[-4:] if e["type"] == "message"]
check("it takes a prompt and a stop from us", names()[k:].count("agent_settled") >= 1 and any("from the phone" in x[2] for x in tail), names()[k:], tail)
os.write(t.fd, b"\x04")
wait(lambda: t.p.poll() is not None, 8) or os.write(t.fd, b"\x03\x03\x04")
time.sleep(1)
note("its last word", names()[-1])
result()

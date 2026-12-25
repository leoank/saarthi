#!/usr/bin/env python3
"""EXP-20261225-8eskt4, run 2: sessions of haiku with agents in them, through the deployed `saarthi run`, in a scratch config
directory; hooks, the stream and the registry's word logged beside the transcripts. session.py <scratch dir>"""
import fcntl, glob, http.server, json, os, pty, signal, struct, subprocess, sys, termios, threading, time, uuid

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.realpath(sys.argv[1])
ALLOW = ["Bash", "Agent", "Task", "SendMessage", "TaskStop", "Read"]


class Session:
    def __init__(self, name, kind="spawned", args=(), sid=None, share=None):
        self.root, self.kind = f"{OUT}/{name}", kind
        self.cfg = share.cfg if share else f"{self.root}/cfg"
        self.cwd = share.cwd if share else f"{self.root}/work"
        self.sid = sid or str(uuid.uuid4())
        for d in (self.root, self.cfg, self.cwd):
            os.makedirs(d, exist_ok=True)
        self.log, self.lock, self.seen = open(f"{self.root}/log.jsonl", "w"), threading.Lock(), []
        put, me = self.put, self

        class Hook(http.server.BaseHTTPRequestHandler):
            def do_POST(self):
                put("hook", json.loads(self.rfile.read(int(self.headers["Content-Length"]))))
                self.send_response(200), self.send_header("Content-Type", "application/json"), self.send_header("Content-Length", "2")
                self.end_headers(), self.wfile.write(b"{}")

            def log_message(self, *_):
                pass

        srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Hook)
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        events = "SessionStart UserPromptSubmit PreToolUse PostToolUse Notification Stop SubagentStart SubagentStop SessionEnd StopFailure TaskCreated TaskCompleted".split()
        hook = [{"hooks": [{"type": "http", "url": f"http://127.0.0.1:{srv.server_port}/hook", "timeout": 60}]}]
        settings = {"hooks": {e: hook for e in events}, "permissions": {"allow": ALLOW}}
        trust = {"hasCompletedOnboarding": True, "theme": "dark", "projects": {self.cwd: {"hasTrustDialogAccepted": True, "hasCompletedProjectOnboarding": True}}}
        if not os.path.exists(f"{self.cfg}/.claude.json"):
            json.dump(trust, open(f"{self.cfg}/.claude.json", "w"))
        args = [*(args or ["--session-id", self.sid]), "--model", "haiku"]
        if kind == "spawned":
            args = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", *args, "--settings", json.dumps(settings)]
            os.mkfifo(f"{self.root}/in"), open(f"{self.root}/out", "w").close()
        else:
            json.dump(settings, open(f"{self.cfg}/settings.json", "w"))
        env = {k: os.environ[k] for k in ("HOME", "USER", "PATH")} | {"TERM": "xterm-256color", "LANG": "C.UTF-8",
              "EXP_CFG": self.cfg, "EXP_KIND": kind, "EXP_ROOT": self.root}
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            os.chdir(self.cwd)
            os.execvpe("saarthi", ["saarthi", "run", "--command", f"{HERE}/shim.sh", "--", *args], env)
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", 50, 160, 0, 0))
        for f in (self.drain, self.registry) + ((self.stream,) if kind == "spawned" else ()):
            threading.Thread(target=f, daemon=True).start()
        if kind == "spawned":
            self.stdin = open(f"{self.root}/in", "w")
        else:
            time.sleep(8)

    def put(self, ev, body):
        with self.lock:
            self.seen.append((time.time(), ev, body))
            self.log.write(json.dumps({"t": time.time(), "ev": ev, "body": body}) + "\n"), self.log.flush()

    def drain(self):
        with open(f"{self.root}/screen", "wb") as f:
            while True:
                try:
                    f.write(os.read(self.fd, 65536)), f.flush()
                except OSError:
                    return

    def registry(self):
        was = None
        while True:
            for f in glob.glob(f"{self.cfg}/sessions/*.json"):
                try:
                    d = json.load(open(f))
                except (OSError, ValueError):
                    continue
                now = {k: d.get(k) for k in d if "tatus" in k or "ait" in k}
                if now != was:
                    was = now
                    self.put("status", now)
            time.sleep(0.02)

    def stream(self):
        with open(f"{self.root}/out") as f:
            part = ""
            while True:
                part += f.readline()
                if part.endswith("\n"):
                    self.put("stream", json.loads(part))
                    part = ""
                else:
                    time.sleep(0.01)

    def say(self, text):
        self.put("say", text)
        if self.kind == "spawned":
            self.stdin.write(json.dumps({"type": "user", "message": {"role": "user", "content": text}}) + "\n"), self.stdin.flush()
        else:
            os.write(self.fd, text.encode()), time.sleep(0.4), os.write(self.fd, b"\r")

    def ends(self):
        return sum(1 for _, ev, b in self.seen if (ev == "stream" and b.get("type") == "result") or (self.kind != "spawned" and ev == "hook" and b.get("hook_event_name") in ("Stop", "StopFailure")))

    def until(self, f, secs):
        end = time.time() + secs
        while time.time() < end and not f():
            time.sleep(0.05)
        return f()

    def turn(self, text, more=0, quiet=6, secs=100):
        """Says it; waits for its end and `more` after it, and then for quiet."""
        n = self.ends()
        self.say(text)
        ok = self.until(lambda: self.ends() > n + more, secs)
        self.until(lambda: time.time() - self.seen[-1][0] > quiet, 40)
        print(os.path.basename(self.root), "ends", self.ends() - n, "" if ok else "not all came", flush=True)

    def stop(self, kill=False):
        self.put("leave", kill)
        if kill:
            kids = subprocess.run(["pgrep", "-P", str(self.pid)], capture_output=True, text=True).stdout.split()
            for p in kids:
                subprocess.run(["pkill", "-9", "-P", p])
            os.kill(self.pid, signal.SIGTERM)
        elif self.kind == "spawned":
            self.stdin.close()
        else:
            self.say("/exit")
        end = time.time() + 12
        while time.time() < end and os.waitpid(self.pid, os.WNOHANG)[0] == 0:
            time.sleep(0.1)
        if time.time() >= end:
            os.kill(self.pid, signal.SIGTERM)
        time.sleep(1)


AGENT = "Use the Agent tool once, subagent_type general-purpose, description \"{}\", with a prompt telling it: {} Then end your turn at once with one short sentence; do not wait for it and do no work yourself."
if __name__ == "__main__":
    a = Session("a")
    a.turn(AGENT.format("echo hi", "run `echo hi` with Bash once and report its output in one sentence."), more=1)
    a.turn("Use SendMessage to that same agent with the message: run `echo two` with Bash once and report its output in one sentence. Then end your turn at once with one short sentence.", more=1)
    a.turn(AGENT.format("long sleep", "run `sleep 90` with Bash in the foreground, then report done."), quiet=5)
    a.turn("Stop that agent with TaskStop now, then reply with one short sentence.")
    a.turn(AGENT.format("outer", "use the Agent tool once to have another general-purpose agent, description \\\"inner\\\", run `echo deep` with Bash and report it; then report in one sentence what that one said."), more=2, quiet=12, secs=120)
    a.turn(AGENT.format("cut off", "run `sleep 120` with Bash in the foreground, then report done."), quiet=5)
    a.stop(kill=True)
    r = Session("a-resumed", args=["--resume", a.sid], sid=a.sid, share=a)
    r.turn("Reply with just: ok", quiet=8)
    r.stop()
    f = Session("a-forked", args=["--resume", a.sid, "--fork-session"], share=a)
    f.turn("Reply with just: ok", quiet=5)
    f.stop()

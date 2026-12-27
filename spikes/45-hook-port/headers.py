"""EXP-20261226-sazn08, H7: what the installed Claude Code sends to an HTTP hook. No account, no login: a home and a config directory of
its own, a token that is none, a model that stands in; macOS's sandbox leaves it this machine alone, and no keychain."""
import json, os, pathlib, re, select, shutil, socket, subprocess, sys, tempfile, threading, time, uuid

here = pathlib.Path(__file__).resolve().parent
CLAUDE = re.search(r"exec (/nix/store/\S+/bin/claude) \"\$@\"", open(shutil.which("claude")).read())[1]
BOX = """(version 1)(allow default)(deny network-outbound (remote ip "*:*"))(allow network-outbound (remote ip "localhost:*"))
(deny process-exec (literal "/usr/bin/security"))
(deny mach-lookup (global-name "com.apple.SecurityServer") (global-name "com.apple.securityd.xpc") (global-name "com.apple.secd"))"""
root = pathlib.Path(tempfile.mkdtemp(prefix="hook.")).resolve()
work, cfg, home = root / "work", root / "cfg", root / "home"
for d in (work, cfg, home):
    d.mkdir()
(cfg / ".claude.json").write_text(json.dumps({"hasCompletedOnboarding": True}))
l = socket.create_server(("127.0.0.1", 0))
seen, start = [], time.time()


def one(c, n):
    data = b""
    while True:
        while b"\r\n\r\n" not in data:
            more = c.recv(65536)
            if not more:
                return
            data += more
        head, data = data.split(b"\r\n\r\n", 1)
        head = head.decode()
        size = int(re.search(r"(?i)content-length: (\d+)", head)[1])
        while len(data) < size:
            data += c.recv(65536)
        body, data = json.loads(data[:size]), data[size:]
        # Whether it goes before it has its answer.
        gone = bool(select.select([c], [], [], 2)[0])
        seen.append({"hook": body["hook_event_name"], "connection": n, "head": head.split("\r\n"), "gone while it waits": gone})
        c.sendall(b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 2\r\n\r\n{}")


def serve():
    n = 0
    while True:
        c, _ = l.accept()
        n += 1
        threading.Thread(target=one, args=(c, n), daemon=True).start()


threading.Thread(target=serve, daemon=True).start()
log = root / "model.jsonl"
model = subprocess.Popen([sys.executable, here.parent / "35-pi/model.py", "0", log])
while not (port := root / "model.jsonl.port").exists():
    time.sleep(0.05)
hooks = {"hooks": {e: [{"hooks": [{"type": "http", "url": f"http://127.0.0.1:{l.getsockname()[1]}/hook", "timeout": 60}]}] for e in ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "Stop"]}}
(cfg / "settings.json").write_text(json.dumps(hooks))
env = {"HOME": str(home), "USER": "nobody", "PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "SHELL": "/bin/sh", "TERM": "dumb", "LANG": "C.UTF-8", "CLAUDE_CONFIG_DIR": str(cfg), "CLAUDE_CODE_OAUTH_TOKEN": "a-token-that-is-none",
       "ANTHROPIC_BASE_URL": f"http://127.0.0.1:{port.read_text()}", "DISABLE_AUTOUPDATER": "1", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1"}
try:
    ask = f'do: tool Bash {json.dumps({"command": "true", "description": "x"})} ;; echo'
    subprocess.run(["/usr/bin/sandbox-exec", "-p", BOX, CLAUDE, "-p", "--allowedTools", "Bash", "--session-id", str(uuid.uuid4()), "--", ask], env=env, cwd=work, timeout=90, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
finally:
    model.terminate()
    model.wait()
for s in seen:
    print(json.dumps(s))
print(json.dumps({"program": os.path.basename(os.path.dirname(os.path.dirname(CLAUDE))), "hooks": len(seen)}))
shutil.rmtree(root)

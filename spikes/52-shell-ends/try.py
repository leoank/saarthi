#!/usr/bin/env python3
"""EXP-20261228-39sbs7: six shells of Claude Code's in the background, headless and at a terminal: what its stream, its transcript, its Stop
hook and their files say as they end. The model is the stand-in of 35-pi."""
import fcntl, glob, json, os, pty, re, struct, subprocess, sys, termios, threading, time, uuid

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, f"{HERE}/../35-pi")
import agent
from agent import HOME, OUT, ROOT, WORK, Lines, check, note, result, model

way = "".join(f'(literal "{ROOT[:i]}")' for i, c in enumerate(ROOT) if c == "/" and i)
port, asked = model()
open(f"{ROOT}/confine.sb", "w").write(open(f"{HERE}/../35-pi/confine.sb").read() + f"(allow file-read-metadata {way})\n")
agent.HERE = ROOT
CLAUDE = os.environ["CLAUDE"]
SHELLS = {
    "well": "echo fine",
    "three": "echo about to fail; exit 3",
    "killed by itself": "echo bye; kill -9 $$",
    "slow": "for i in 1 2 3 4; do echo tick $i; sleep 1; done",
    "no end": "printf 'half a line'",
    "stopped": "echo waiting; sleep 300",
}
note("version", subprocess.run([CLAUDE, "--version"], capture_output=True, text=True).stdout.strip())


def home():
    at = f"{HOME}/claude-{uuid.uuid4().hex[:6]}"
    os.makedirs(at)
    json.dump({"hasCompletedOnboarding": True, "bypassPermissionsModeAccepted": True, "theme": "dark", "projects": {WORK: {"hasTrustDialogAccepted": True, "hasCompletedProjectOnboarding": True}}}, open(f"{at}/.claude.json", "w"))
    json.dump({"skipDangerousModePermissionPrompt": True, "hooks": {"Stop": [{"hooks": [{"type": "command", "command": f"cat >> {at}/stop.jsonl; echo >> {at}/stop.jsonl"}]}]}}, open(f"{at}/settings.json", "w"))
    return at, {"CLAUDE_CONFIG_DIR": at, "CLAUDE_CODE_OAUTH_TOKEN": "a-token-that-is-none", "ANTHROPIC_BASE_URL": f"http://127.0.0.1:{port}", "DISABLE_AUTOUPDATER": "1",
                "CLAUDE_CODE_TMPDIR": f"{ROOT}/tmp", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1"}


def start(command):
    return "do: tool Bash " + json.dumps({"command": command, "description": "x", "run_in_background": True}) + " ;; echo"


def lines(at):
    out = []
    for f in glob.glob(f"{at}/projects/*/*.jsonl"):
        out += [json.loads(l) for l in open(f) if l.strip()]
    return out


def ids(at):
    """The shells by their command: the id and the file."""
    calls, out = {}, {}
    for v in lines(at):
        for b in (v.get("message") or {}).get("content") or []:
            if isinstance(b, dict) and b.get("type") == "tool_use" and b["name"] == "Bash":
                calls[b["id"]] = b["input"]["command"]
            if isinstance(b, dict) and b.get("type") == "tool_result" and isinstance(v.get("toolUseResult"), dict) and v["toolUseResult"].get("backgroundTaskId"):
                name = next((n for n, c in SHELLS.items() if c == calls.get(b["tool_use_id"])), None)
                out[name] = (v["toolUseResult"]["backgroundTaskId"], v["toolUseResult"].get("backgroundOutputPath"), v["toolUseResult"])
    return out


def tell(where, at, stream):
    known = ids(at)
    check(f"{where}: each has an id", set(known) == set(SHELLS), sorted(map(str, known)))
    for name in SHELLS:
        if name not in known:
            continue
        id_, path, whole = known[name]
        print(f"\n-- {where}: {name}")
        if name == "well":
            note("the result of its start", whole)
        for v in stream:
            if v.get("task_id") == id_ and v.get("subtype") in ("task_updated", "task_notification"):
                note("stream", {k: x for k, x in v.items() if k not in ("session_id", "uuid", "type")})
        for v in lines(at):
            s = json.dumps(v)
            if "task-notification" in s and id_ in s:
                for m in re.findall(r"<task-notification>.*?</task-notification>", s, re.S):
                    if id_ in m:
                        note("transcript", v["type"], v.get("subtype") or v.get("operation") or "", m)
            elif id_ in s and "Successfully stopped" in s:
                note("transcript", "stopped", json.dumps(v.get("toolUseResult"))[:300])
        if path and os.path.exists(path):
            note("its file", open(path, "rb").read()[-120:].decode(errors="replace"), "last written", round(time.time() - os.path.getmtime(path), 1), "s ago")
        else:
            note("its file is gone", path)
    hooks = [json.loads(l) for l in open(f"{at}/stop.jsonl") if l.strip()] if os.path.exists(f"{at}/stop.jsonl") else []
    over = [t for h in hooks for t in h.get("background_tasks") or [] if t.get("status") != "running"]
    note("Stop hook", len(hooks), "an entry", next((t for h in hooks for t in h.get("background_tasks") or []), None), "of one that is over", over[:2])


# ---- as the node starts one
only = os.environ.get("ONLY", "both")
flags = ["--session-id", str(uuid.uuid4()), "--model", "claude-sonnet-5-6", "--dangerously-skip-permissions"]
if only != "terminal":
    at, env = home()
    p = Lines("headless", [CLAUDE, "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", *flags], env)


    def turn(text):
        n = len(p.seen)
        p.say({"type": "user", "message": {"role": "user", "content": text}})
        p.until(lambda v: v.get("type") == "result", 60, n)


    for c in SHELLS.values():
        turn(start(c))
    time.sleep(6)
    turn("do: tool TaskStop " + json.dumps({"task_id": ids(at).get("stopped", ("none",))[0]}) + " ;; echo")
    time.sleep(3)
    tell("headless", at, p.seen)
    kinds = sorted({v.get("subtype") for v in p.seen if "task" in str(v.get("subtype"))})
    note("kinds of messages about them", kinds)
    quiet = time.time()
    p.close()

# ---- at a terminal
at, env = home()
given = {"HOME": HOME, "PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "TMPDIR": f"{ROOT}/tmp", "LANG": "en_US.UTF-8", "TERM": "xterm-256color", "USER": "tester", "SHELL": "/bin/bash", **env}
pid, fd = pty.fork()
if pid == 0:
    os.chdir(WORK)
    flags[1] = str(uuid.uuid4())
    os.execve("/usr/bin/sandbox-exec", ["/usr/bin/sandbox-exec", "-D", f"ROOT={ROOT}", "-f", f"{ROOT}/confine.sb", CLAUDE, *flags], given)
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 50, 160, 0, 0))
screen = bytearray()


def drain():
    while True:
        try:
            screen.extend(os.read(fd, 65536))
        except OSError:
            return


threading.Thread(target=drain, daemon=True).start()
time.sleep(3)
if os.waitpid(pid, os.WNOHANG)[0]:
    sys.exit("it did not start: " + bytes(screen).decode(errors="replace")[-900:])
stops = lambda: sum(1 for _ in open(f"{at}/stop.jsonl")) if os.path.exists(f"{at}/stop.jsonl") else 0
time.sleep(5)


def typed(text):
    n = stops()
    os.write(fd, text.encode())
    time.sleep(0.6)
    os.write(fd, b"\r")
    for _ in range(150):
        if stops() > n:
            return
        time.sleep(0.2)
    note("no end of the turn after", text[:60], bytes(screen[-600:]).decode(errors="replace"))


for c in SHELLS.values():
    typed(start(c))
time.sleep(6)
typed("do: tool TaskStop " + json.dumps({"task_id": ids(at).get("stopped", ("none",))[0]}) + " ;; echo")
time.sleep(4)
tell("at a terminal", at, [])
os.kill(pid, 9)
os.waitpid(pid, 0)
result()

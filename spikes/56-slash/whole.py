#!/usr/bin/env python3
"""EXP-20261229-26appq: the same through a hub and a node of our own, as a client sees it. BIN has saarthi, saarthi-node, saarthi-hub.
    whole.py pi|headless|terminal|bare [<command>|!<verb of saarthi> ...]"""
import json, os, pty, subprocess, sys, termios, threading, time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../35-pi"))
from agent import HERE, HOME, ROOT, WORK, built, listening, model, note, port, start

BIN, CLAUDE, WAY = os.environ["BIN"], os.environ["CLAUDE"], sys.argv[1]
n, log = model()


def put(path, text, mode=0o644):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w").write(text)
    os.chmod(path, mode)


C, A = f"{HOME}/.claude", f"{HOME}/.pi/agent"
SKILL = "---\nname: mine\ndescription: Says mine\n---\ndo: say the skill mine was read\n"
for at in (C, A):
    put(f"{at}/skills/mine/SKILL.md", SKILL)
put(f"{A}/prompts/greet.md", "do: say greeted\n")
put(f"{C}/commands/greet.md", "do: say greeted\n")
put(f"{A}/models.json", json.dumps({"providers": {"anthropic": {"baseUrl": f"http://127.0.0.1:{n}", "apiKey": "k"}}}))
put(f"{A}/settings.json", json.dumps({"compaction": {"enabled": True, "keepRecentTokens": 20, "reserveTokens": 100}}))
put(f"{HOME}/.claude.json", json.dumps({"hasCompletedOnboarding": True, "projects": {WORK: {"hasTrustDialogAccepted": True}}}))
# The two programs, confined; the environment is the login shell's, as a person has it.
box = f'exec /usr/bin/sandbox-exec -D ROOT={ROOT} -f {HERE}/confine.sb'
put(f"{HOME}/bin/pi", f'#!/bin/sh\n{box} {built("pi")}/bin/pi "$@"\n', 0o755)
exports = {"BROWSER": "/usr/bin/false", "PATH": f"{HOME}/bin:/usr/bin:/bin:/usr/sbin:/sbin", "TMPDIR": f"{ROOT}/tmp", "CLAUDE_CODE_TMPDIR": f"{ROOT}/tmp", "CLAUDE_CODE_OAUTH_TOKEN": "a-token-that-is-none",
           "ANTHROPIC_BASE_URL": f"http://127.0.0.1:{n}", "DISABLE_AUTOUPDATER": "1", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1"}
SAID = "".join(f"export {k}='{v}'\n" for k, v in exports.items())
put(f"{HOME}/.profile", SAID)
# `saarthi run` takes these out of what claude gets.
put(f"{HOME}/bin/claude", f'#!/bin/sh\n{SAID}{box} {CLAUDE} "$@"\n', 0o755)
AT, HOOK = port(), port()
put(f"{C}/settings.json", json.dumps({"theme": "dark", **json.loads(subprocess.run([f"{BIN}/saarthi-node", "hooks", "--hook-addr", f"127.0.0.1:{HOOK}"], capture_output=True, text=True).stdout)}))
put(f"{ROOT}/nodes", "box t-box\n")
put(f"{ROOT}/clients", "ctl t-ctl\n")
put(f"{HOME}/token", "t-box")
put(f"{HOME}/client", "t-ctl")
put(f"{HOME}/.config/saarthi/ctl.toml", f'hub = "http://127.0.0.1:{AT}"\ndirect = true\ntoken_file = "{HOME}/client"\n')
env = {"HOME": HOME, "USER": "tester", "LOGNAME": "tester", "SHELL": "/bin/bash", "LANG": "en_US.UTF-8", "TERM": "xterm-256color", "XDG_RUNTIME_DIR": f"{HOME}/run", "TMPDIR": f"{ROOT}/tmp", "PATH": exports["PATH"]}
os.makedirs(f"{HOME}/run")
out = open(f"{ROOT}/log", "w")
start(f"{BIN}/saarthi-hub", "--listen", f"127.0.0.1:{AT}", "--db", f"{ROOT}/hub.db", "--node-tokens", f"{ROOT}/nodes", "--client-tokens", f"{ROOT}/clients", env=env, cwd=WORK, stdout=out, stderr=out)
listening(AT)
start(f"{BIN}/saarthi-node", "serve", "--hook-addr", f"127.0.0.1:{HOOK}", "--hub", f"http://127.0.0.1:{AT}", "--token-file", f"{HOME}/token", "--name", "box", "--state-dir", f"{HOME}/state",
      "--spawn-root", WORK, "--registry-secs", "1", "--shells-socket", f"{HOME}/shells.sock", "--wrapper-socket", f"{HOME}/w.sock", "--no-prompt-suggestions", env=env, cwd=WORK, stdout=out, stderr=out)


def cli(*args, secs=40):
    r = subprocess.run([f"{BIN}/saarthi", *args], env=env, capture_output=True, text=True, timeout=secs, cwd=WORK)
    return r.returncode, (r.stdout or r.stderr).strip()


def lines(text):
    return [json.loads(l) for l in text.split("\n") if l.startswith("{")]


for _ in range(60):
    if "connected" in cli("ls", "nodes")[1]:
        break
    time.sleep(0.5)
time.sleep(4)
if WAY in ("terminal", "bare"):
    fd, inner = pty.openpty()
    termios.tcsetwinsize(inner, (45, 130))
    program = [f"{BIN}/saarthi", "run", "--wrapper-socket", f"{HOME}/w.sock", "--"] if WAY == "terminal" else [f"{HOME}/bin/claude"]
    start(*program, "--model", "claude-sonnet-5-6", env={**env, **exports}, cwd=WORK, stdin=inner, stdout=inner, stderr=inner)
    os.close(inner)
    screen = [b""]

    def read():
        try:
            while got := os.read(fd, 65536):
                screen[0] += got
        except OSError:
            pass
    threading.Thread(target=read, daemon=True).start()
    time.sleep(8)
    said = cli("ls", "--json")
    assert lines(said[1]), (said, screen[0][-1500:], open(f"{ROOT}/log").read()[-1500:])
    sid = lines(said[1])[0]["id"]
else:
    how = ["--harness", "pi", "--model", "anthropic/claude-sonnet-5"] if WAY == "pi" else ["--model", "claude-sonnet-5-6"]
    code, sid = cli("start", "box", WORK, "--own-login", *how)
    assert code == 0, sid
note("session", sid)
LONG = "do: say " + "a long answer about nothing " * 40


def tries(text, *more, secs=8):
    had, asked = lines(cli("show", sid, "--json")[1]), len(log())
    t = time.time()
    code, said = cli("send", sid, text, "--wait", "--timeout", str(secs), "--json", *more)
    took = round(time.time() - t, 1)
    time.sleep(1)
    now = lines(cli("show", sid, "--json")[1])
    a = json.loads(cli("about", sid, "--json")[1])
    print(f"\n== {text[:60]!r} {' '.join(more)}")
    note("send --wait", {0: "ends", 2: "NEVER ENDS"}.get(code, f"code {code}"), f"{took} s", said[-300:])
    note("the model was asked", [e["said"][-1][1][-120:] for e in log()[asked:] if e.get("said")] or "nothing")
    for i in now[len(had):]:
        note("shown", json.dumps(i)[:420])
    note("about", {k: a[k] for k in ("state", "status", "waits", "last_reply") if a.get(k)} or list(a), "the hub has", [(s["id"][-6:], s.get("state") or s.get("status")) for s in lines(cli("ls", "--json")[1])])


if len(sys.argv) > 2:
    for text in sys.argv[2:]:
        if text == "!work":
            cli("send", sid, "do: slow 6 an answer that takes long")
            time.sleep(2)
        elif text == "!look":
            for _ in range(8):
                note("the hub has", [s.get("state") or s.get("status") for s in lines(cli("ls", "--json")[1])])
                time.sleep(1)
        elif text.startswith("!"):
            note(text, cli(text[1:], sid)[1][-300:])
            time.sleep(2)
        else:
            tries(text.removesuffix(" --queue"), *(["--queue"] if text.endswith(" --queue") else []))
else:
    for text in [f"{LONG} 1", f"{LONG} 2", "/compact", "do: say after it", f"{LONG} 3", "/compact keep the numbers", "/compact", "/model", "/config" if WAY != "pi" else "/settings", "/mine" if WAY != "pi" else "/skill:mine", "/greet", "/nosuchthing",
                 "/etc/hosts is wrong", "/tmp is full", "/mcp", "/context"]:
        tries(text)
    print("\n=== at work")
    tries(f"{LONG} 4")
    code, said = cli("send", sid, "do: slow 6 an answer that takes long")
    time.sleep(2)
    tries("/compact", secs=14)
    tries("do: say after that")
    code, said = cli("send", sid, "do: slow 6 an answer that takes long")
    time.sleep(2)
    time.sleep(6)
    tries("/clear")
    tries("do: say the last")
if os.environ.get("KEEP"):
    print(open(f"{ROOT}/log").read()[-3000:])

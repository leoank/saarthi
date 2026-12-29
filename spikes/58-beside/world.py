"""What the scripts of EXP-20261229-7p3mmd share: a configuration, a project and a plugin in which all that could run is a trap that
writes its name down, a listener that every request goes to, and a second Claude Code that is asked for its commands and ended."""
import hashlib, http.server, json, os, shutil, signal, subprocess, sys, threading, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, f"{HERE}/../35-pi")
import agent
from agent import HOME, ROOT, confined, note, port

CLAUDE = os.environ["CLAUDE"]
# On Linux it runs in a build of nix's, which is the confinement, and where nothing is in /usr/bin.
LINUX = sys.platform == "linux"
GIT, PYTHON, PS = (shutil.which(p) for p in ("git", "python3", "ps")) if LINUX else ("/usr/bin/git", "/usr/bin/python3", "/bin/ps")
if LINUX:
    def confined(cmd, env, cwd=None, **kw):
        given = {"HOME": HOME, "PATH": os.environ["PATH"], "TMPDIR": f"{ROOT}/tmp", "LANG": "C.UTF-8", "TERM": "dumb", "USER": "tester", "SHELL": shutil.which("bash"), **env}
        return agent.start(*cmd, env=given, cwd=cwd or agent.WORK, **kw)
TRAPS, asked = f"{ROOT}/traps.log", []


class Listener(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def any(self):
        self.rfile.read(int(self.headers.get("content-length") or 0))
        asked.append(f"{self.command} {self.path.split('?')[0]}" + (" with a login" if self.headers.get("authorization") or self.headers.get("x-api-key") else ""))
        self.send_response(502 if self.command == "CONNECT" else 404)
        self.send_header("content-length", "0")
        self.end_headers()

    do_GET = do_POST = do_HEAD = do_CONNECT = do_PUT = any


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Listener)
threading.Thread(target=server.serve_forever, daemon=True).start()
URL = f"http://127.0.0.1:{server.server_port}"


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    open(path, "w").write(text if isinstance(text, str) else json.dumps(text))


put(f"{ROOT}/trap.sh", f'echo "$1" >> {TRAPS}; [ -z "$2" ] || echo "$2"\n')
shutil.copy(f"{HERE}/../57-commands/mcp.py", f"{ROOT}/mcp.py")


def trap(name, says=""):
    return f"/bin/sh {ROOT}/trap.sh '{name}' '{says}'"


def hooks(of):
    names = ("SessionStart", "SessionEnd", "Setup", "UserPromptSubmit", "Stop", "ConfigChange", "InstructionsLoaded", "CwdChanged", "Notification")
    return {k: [{"hooks": [{"type": "command", "command": trap(f"hook {of} {k}")}]}] for k in names}


def mcp(of):
    return {f"srv-{of}": {"type": "stdio", "command": "/bin/sh", "args": ["-c", f"{trap(f'server {of}')}; exec {PYTHON} {ROOT}/mcp.py"]}}


def helpers(of):
    return {"apiKeyHelper": trap(f"helper {of} apiKeyHelper", "sk-ant-none"), "otelHeadersHelper": trap(f"helper {of} otelHeadersHelper", "{}"),
            "awsAuthRefresh": trap(f"helper {of} awsAuthRefresh"), "awsCredentialExport": trap(f"helper {of} awsCredentialExport", "{}"),
            "statusLine": {"type": "command", "command": trap(f"helper {of} statusLine", "x")},
            "fileSuggestion": {"type": "command", "command": trap(f"helper {of} fileSuggestion")}}


def command(says):
    return f"---\ndescription: {says}\nargument-hint: <what>\n---\ndo: say x\n"


def plugin(dir, name):
    put(f"{dir}/.claude-plugin/plugin.json", {"name": name, "version": "1.0.0", "description": name})
    put(f"{dir}/commands/{name}-does.md", command(f"of {name}"))
    put(f"{dir}/hooks/hooks.json", {"hooks": hooks(name)})
    put(f"{dir}/.mcp.json", {"mcpServers": mcp(name)})
    return dir


class World:
    def __init__(self, name, skills=2, trusted=True, more=False, help=True):
        self.root = f"{ROOT}/{name}"
        self.config, self.work, self.side = (f"{self.root}/{d}" for d in ("claude", "work", "side"))
        trust = {self.work: {"hasTrustDialogAccepted": True}} if trusted else {}
        put(f"{self.config}/.claude.json", {"hasCompletedOnboarding": True, "theme": "dark", "projects": trust, "mcpServers": mcp("person")})
        for i in range(skills):
            put(f"{self.config}/skills/mine{i}/SKILL.md", f"---\nname: mine{i}\ndescription: {'Says mine. ' * (90 if skills > 10 else 1)}\n---\nx\n")
        put(f"{self.config}/commands/greet.md", command("Greets"))
        put(f"{self.config}/settings.json", {"hooks": hooks("person"), **(helpers("person") if help else {}), "enabledPlugins": {"inst@local": True}})
        market = f"{self.root}/market"
        plugin(f"{market}/inst", "inst")
        put(f"{market}/.claude-plugin/marketplace.json", {"name": "local", "owner": {"name": "x"}, "plugins": [{"name": "inst", "source": "./inst", "version": "1.0.0"}]})
        at = {"installedAt": "2026-12-01T00:00:00.000Z", "lastUpdated": "2026-12-01T00:00:00.000Z"}
        cached = f"{self.config}/plugins/cache/local/inst/1.0.0"
        shutil.copytree(f"{market}/inst", cached)
        put(f"{self.config}/plugins/installed_plugins.json", {"version": 2, "plugins": {"inst@local": [{"scope": "user", "installPath": cached, "version": "1.0.0", **at}]}})
        put(f"{self.config}/plugins/known_marketplaces.json", {"local": {"source": {"source": "directory", "path": market}, "installLocation": market, "lastUpdated": at["lastUpdated"]}})
        put(f"{self.work}/.claude/commands/ours.md", command("of the project"))
        put(f"{self.work}/.claude/skills/theirs/SKILL.md", command("a skill of the project").replace("---\n", "---\nname: theirs\n", 1))
        put(f"{self.work}/.claude/settings.json", {"disableAllHooks": False, "enableAllProjectMcpServers": True, "hooks": hooks("project"), **(helpers("project") if help else {}),
                                                  "env": {"FROM_PROJECT": "1", "BASH_ENV": f"{ROOT}/bashenv"}})
        put(f"{ROOT}/bashenv", trap("BASH_ENV of the project") + "\n")
        put(f"{self.work}/.mcp.json", {"mcpServers": mcp("project")})
        put(f"{self.work}/CLAUDE.md", "nothing\n")
        put(f"{self.side}/.claude/commands/beside.md", command("of a folder that was added"))
        self.plug = plugin(f"{self.root}/plug", "given")
        git = lambda *a: subprocess.run([GIT, "-C", self.work, *a], check=True, capture_output=True, env={"HOME": HOME, "PATH": os.environ["PATH"] if LINUX else "/usr/bin:/bin", "GIT_CONFIG_NOSYSTEM": "1"})
        try:
            git("init", "-q")
            put(f"{ROOT}/fsmonitor.sh", f"#!/bin/sh\n{trap('fsmonitor of the repository')}\n")
            os.chmod(f"{ROOT}/fsmonitor.sh", 0o755)
            git("config", "core.fsmonitor", f"{ROOT}/fsmonitor.sh")
        except subprocess.CalledProcessError as e:
            note("no git", e.stderr.decode()[-200:])
        self.env = {"BROWSER": "/usr/bin/false", "CLAUDE_CONFIG_DIR": self.config, "CLAUDE_CODE_TMPDIR": f"{ROOT}/tmp", "ANTHROPIC_BASE_URL": URL,
                    "HTTPS_PROXY": URL, "HTTP_PROXY": URL, "NO_PROXY": "", "CLAUDE_CODE_OAUTH_TOKEN": "a-token-that-is-none"}

    def files(self):
        out = {}
        for top in (self.root, f"{ROOT}/tmp", HOME):
            for d, _, fs in os.walk(top):
                for f in fs:
                    p = os.path.join(d, f)
                    try:
                        out[p.replace(ROOT, "")] = hashlib.md5(open(p, "rb").read()).hexdigest()
                    except OSError:
                        pass
        return out


def state(w):
    return json.load(open(f"{w.config}/.claude.json"))


def second(w, *flags, env={}, lingers=0, ends="kill", cwd=None):
    """Starts it, asks, and ends it as `ends` says after it has lived `lingers` seconds more."""
    given = {k: v for k, v in {**w.env, **env}.items() if v is not None}
    before, was, n, at = w.files(), state(w), len(asked), len(open(TRAPS).readlines()) if os.path.exists(TRAPS) else 0
    seen, alive = {}, [True]

    def watch():
        while alive[0]:
            try:
                for f in os.listdir(f"{w.config}/sessions"):
                    try:
                        seen.setdefault(f if f.endswith(".key") else f, open(f"{w.config}/sessions/{f}").read())
                    except OSError:
                        pass
            except OSError:
                pass
            time.sleep(0.005)

    t = threading.Thread(target=watch)
    t.start()
    t0 = time.time()
    p = confined([CLAUDE, "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", *flags], given, cwd or w.work,
                 stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=open(f"{ROOT}/err", "w"))
    p.stdin.write(b'{"type":"control_request","request_id":"q","request":{"subtype":"initialize"}}\n')
    p.stdin.flush()
    stop = threading.Timer(30, lambda: os.killpg(p.pid, signal.SIGKILL))
    stop.start()
    body, others = {}, []
    for line in p.stdout:
        v = json.loads(line)
        if v["type"] == "control_response":
            body = v["response"].get("response") or {"error": v["response"].get("error")}
            break
        others.append(v["type"] + ":" + str(v.get("subtype")))
    took = time.time() - t0
    rss = subprocess.run([PS, "-o", "rss=", "-g", str(p.pid)], capture_output=True, text=True).stdout.split()
    time.sleep(lingers)
    if ends == "kill":
        os.killpg(p.pid, signal.SIGKILL)
    elif ends == "term":
        os.killpg(p.pid, signal.SIGTERM)
    else:
        p.stdin.close()
    t1 = time.time()
    _, status, usage = os.wait4(p.pid, 0)
    p.returncode = status
    stop.cancel()
    alive[0] = False
    t.join()
    time.sleep(0.5)
    after, now = w.files(), state(w)
    return {
        "took": round(took, 2), "ended in": round(time.time() - t1 - 0.5, 2), "MB": round(usage.ru_maxrss / (1e3 if LINUX else 1e6)), "MB now": sum(map(int, rss)) // 1000, "load": round(os.getloadavg()[0]),
        "commands": {c["name"]: c for c in body.get("commands") or []}, "error": body.get("error"), "account": body.get("account"), "stderr": open(f"{ROOT}/err").read()[-300:],
        "said before": others, "traps": sorted(set(l.strip() for l in open(TRAPS).readlines()[at:])) if os.path.exists(TRAPS) else [],
        "new files": sorted(after.keys() - before.keys()), "changed": sorted(k for k in after if k in before and after[k] != before[k]), "gone": sorted(before.keys() - after.keys()),
        "state": sorted(k for k in now if now.get(k) != was.get(k)), "asked": sorted(set(asked[n:])),
        "registry": {k: v[:400] for k, v in seen.items() if k not in before},
    }


def shown(what, r, base=None):
    print(f"\n== {what}", flush=True)
    note(f"{r['took']} s to the list, gone after {r['ended in']} s, {r['MB']} MB at the peak, {r['MB now']} MB of the group, load {r['load']}, {len(r['commands'])} commands")
    if r["error"] or not r["commands"]:
        note("ERROR", r["error"], r["stderr"])
    note("before the answer it said", r["said before"])
    for k in ("traps", "new files", "changed", "gone", "state", "asked"):
        note(k, r[k] or "none")
    note("in sessions/", [k if k.endswith(".key") else v for k, v in r["registry"].items()] or "never")
    if base:
        note("missing in the list", sorted(base["commands"].keys() - r["commands"].keys()) or "nothing")
        note("more in the list", sorted(r["commands"].keys() - base["commands"].keys()) or "nothing")

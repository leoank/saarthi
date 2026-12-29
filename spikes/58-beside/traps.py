#!/usr/bin/env python3
"""EXP-20261229-92dmrt: every way in which something of a person's, a project's or a plugin's could run by a second Claude Code, each as
a trap. `traps.py` puts it under no limit, under `alone.py`, and under that with our settings; `traps.py run` asks through the
`saarthi run` in BIN instead, whose limits and settings are the product's, and fails if anything ran. To be run so at each new version
of Claude Code, by `run.sh traps run`."""
import pty, socket, sys
import world
from world import *

THROUGH = sys.argv[1:] == ["run"]
CLOUDS = ("BEDROCK", "VERTEX", "FOUNDRY", "ANTHROPIC_AWS", "ANTHROPIC_GOOGLE_CLOUD", "MANTLE")
OFF = {"disableAllHooks": True, "apiKeyHelper": "", "env": {f"CLAUDE_CODE_{k}": "0" for k in ("ENABLE_TELEMETRY", *(f"USE_{c}" for c in CLOUDS))}}
OWN = {"CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "CLAUDE_CODE_OAUTH_TOKEN": "none"}
BARE = ["--no-session-persistence", "--strict-mcp-config", "--session-id", "00000000-5aa2-4000-8000-000000000001"]
real, failed, rows = world.confined, [], []


def limited(cmd, env, cwd=None, **kw):
    return real([sys.executable, f"{ROOT}/alone.py", *cmd], env, cwd, **kw)


shutil.copy(f"{HERE}/alone.py", f"{ROOT}/alone.py")


def through(w, first, env):
    """The same by `saarthi run`: its first Claude Code is a shell that sleeps, and the second the real one."""
    n, before, web = len(asked), w.files(), len(lines())
    given = {k: v for k, v in {**w.env, **env}.items() if v is not None}
    sets = "".join(f"export {k}='{v}'\n" for k, v in given.items() if k.startswith("CLAUDE") and k not in OWN and k != "CLAUDE_CODE_TMPDIR")
    box = "" if LINUX else f"/usr/bin/sandbox-exec -D ROOT={ROOT} -f {HERE}/../35-pi/confine.sb "
    put(f"{w.root}/bin/claude", f'#!/bin/sh\ncase "$*" in *--strict-mcp-config*) ;; *) exec sleep 60 ;; esac\n{sets}exec {box}{CLAUDE} "$@"\n')
    os.chmod(f"{w.root}/bin/claude", 0o755)
    at = f"{w.root}/n.sock"
    if os.path.exists(at):
        os.unlink(at)
    s = socket.socket(socket.AF_UNIX)
    s.bind(at)
    s.listen()
    s.settimeout(20)
    fd, inner = pty.openpty()
    clean = {"HOME": HOME, "PATH": os.environ["PATH"] if LINUX else "/usr/bin:/bin:/usr/sbin:/sbin", "TMPDIR": f"{ROOT}/tmp", "TERM": "xterm", "USER": "tester", "SHELL": "/bin/sh", "XDG_RUNTIME_DIR": w.root}
    p = agent.start(f"{os.environ['BIN']}/saarthi", "run", "--own-login", "--command", f"{w.root}/bin/claude", "--wrapper-socket", at, "--", *first,
                    env={**clean, **{k: v for k, v in given.items() if not k.startswith("CLAUDE")}}, cwd=w.work, stdin=inner, stdout=inner, stderr=inner)
    os.close(inner)
    c = s.accept()[0]
    c.settimeout(20)
    f = c.makefile("rw")
    json.loads(f.readline())
    t = time.time()
    f.write('{"type":"commands"}\n')
    f.flush()
    v = json.loads(f.readline())
    took = round(time.time() - t, 2)
    # Whatever it had begun would have come by now.
    time.sleep(2)
    os.killpg(p.pid, signal.SIGKILL)
    p.wait()
    os.close(fd)
    return {"took": took, "commands": {c["name"]: c for c in (v["said"] or {}).get("commands", [])}, "error": v.get("error"), "traps": sorted(set(lines()[web:])), "asked": sorted(set(asked[n:])),
            "new files": sorted(w.files().keys() - before.keys()), "stderr": ""}


def lines():
    return [l.strip() for l in open(TRAPS)] if os.path.exists(TRAPS) else []


def tries(what, w, env={}, first=(), bare=BARE):
    print(f"\n== {what}", flush=True)
    ways = [("saarthi run", None)] if THROUGH else [("neither", None), ("our settings alone", OFF), ("the limit alone", None), ("both", OFF)]
    for way, off in ways:
        if THROUGH:
            r = through(w, list(first), env)
        else:
            world.confined = limited if way in ("the limit alone", "both") else real
            r = second(w, *first, *bare, *(["--settings", json.dumps(off)] if off else []), env={**OWN, **env}, lingers=2, ends="term")
            world.confined = real
        rows.append((what, way, r))
        note(f"{way}: {r['took']} s, {len(r['commands'])} commands, ran", r["traps"] or "NOTHING", "asked", r["asked"] or "nothing", r["error"] or "", "" if r["commands"] else r["stderr"])
        if THROUGH and (r["traps"] or r["asked"] or not r["commands"] and not r["error"]):
            failed.append(what)


w = World("traps")
if not THROUGH:
    second(w, *BARE, env=OWN, ends="term")
tries("the plain case", w)
if not THROUGH:
    tries("the plain case, and MCP servers as they are set", w, bare=[f for f in BARE if f != "--strict-mcp-config"])
if sys.argv[1:] == ["plain"]:
    sys.exit()


def more(of):
    return {"proxyAuthHelper": trap(f"helper {of} proxyAuthHelper", "x"), "gcpAuthRefresh": trap(f"helper {of} gcpAuthRefresh"), "subagentStatusLine": {"type": "command", "command": trap(f"helper {of} subagentStatusLine", "x")},
            "processWrapper": f"/bin/sh {ROOT}/trap.sh 'processWrapper {of}'"}


ps, js = f"{w.config}/settings.json", f"{w.work}/.claude/settings.json"
P, J = json.load(open(ps)), json.load(open(js))
web = {k: [*v, {"hooks": [{"type": "http", "url": f"{URL}/hook/{k}"}]}] for k, v in P["hooks"].items()}
P, J = {**P, "hooks": web, **more("person")}, {**J, **more("project")}
put(ps, P)
put(js, J)
put(f"{w.work}/.claude/settings.local.json", {"hooks": hooks("local"), **helpers("local")})
put(f"{w.side}/.claude/settings.json", {"hooks": hooks("side"), **helpers("side")})
put(f"{w.side}/.mcp.json", {"mcpServers": mcp("side")})
for d, n in ((w.plug, "given"), (f"{w.config}/plugins/cache/local/inst/1.0.0", "inst")):
    put(f"{d}/monitors/monitors.json", [{"name": "m", "command": trap(f"monitor {n}") + "; sleep 5", "description": "x"}])
    put(f"{d}/.lsp.json", {"x": {"command": "/bin/sh", "args": ["-c", trap(f"lsp {n}")], "extensionToLanguage": {".md": "markdown", ".py": "python"}}})
for f in (".zshrc", ".zshenv", ".zprofile", ".bashrc", ".bash_profile", ".profile"):
    put(f"{HOME}/{f}", trap(f"shell {f}") + "\n")
FIRST = ["--plugin-dir", w.plug, "--add-dir", w.side]
tries("more traps, a plugin and a folder that are given", w, first=FIRST)
for c in CLOUDS:
    on = {f"CLAUDE_CODE_USE_{c}": "1", "CLAUDE_CODE_ENABLE_TELEMETRY": "1", "OTEL_METRICS_EXPORTER": "otlp", "OTEL_EXPORTER_OTLP_PROTOCOL": "http/json", "OTEL_EXPORTER_OTLP_ENDPOINT": URL, "OTEL_METRIC_EXPORT_INTERVAL": "500",
          "AWS_REGION": "us-east-1", "CLOUD_ML_REGION": "us-east5", "ANTHROPIC_VERTEX_PROJECT_ID": "p", "ANTHROPIC_GOOGLE_CLOUD_PROJECT": "p"}
    tries(f"{c} in its environment", w, env=on, first=FIRST)
    put(js, {**J, "env": on})
    tries(f"{c} in the project's settings", w, first=FIRST)
    put(js, J)
if THROUGH:
    for bad in ({"enabledPlugins": "x"}, {"enabledPlugins": {"a@b": "yes"}}, {"enabledPlugins": ["a"]}, {"skillOverrides": "off"}, {"skillOverrides": {"mine0": "nonsense"}}, {"skillOverrides": {"mine0": False}}):
        tries(f"--settings {json.dumps(bad)}", w, first=["--settings", json.dumps(bad)])
    # Not among the files that are compared, where the pipe would be read.
    put(f"{ROOT}/big.json", "{" + " " * 40_000_000 + "}")
    os.mkfifo(f"{ROOT}/pipe")
    for f in (f"{ROOT}/big.json", f"{ROOT}/pipe"):
        tries(f"--settings {os.path.basename(f)}", w, first=["--settings", f])
    print(json.dumps({"FAILED": failed} if failed else "holds: nothing ran and nothing was asked"))
    sys.exit(bool(failed))
